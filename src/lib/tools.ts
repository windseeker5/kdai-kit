import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import catalog from "../../catalog.json" with { type: "json" };
import { BIN_DIR, ENV_SH, HOME, IS_MAC, IS_WINDOWS, KIT_DIR, STATE_DIR } from "./paths.ts";
import { addUserPath, has, refreshPath, run } from "./sh.ts";
import { ok } from "./ui.ts";

/** One way to install a tool, tried in catalog order until the tool is found. */
export type Method =
  | { winget: string }
  | { brew: string }
  | { cask: string }
  | { npm: string }
  | { bun: string }
  | { flatpak: string }
  /** Vendor installer: a .ps1 run with `irm | iex` on Windows, a .sh piped to bash elsewhere. */
  | { script: string }
  /** A bash command line (Mac, Linux). */
  | { sh: string }
  /** Download a program built by the kit's GitHub workflow into ~/.kdai/bin: this address plus `-<os>-<cpu>` (`.exe` on Windows). */
  | { release: string }
  /** Build a Rust program from this folder of the kit into ~/.kdai/bin (needs Rust). */
  | { cargo: string };

interface OsBlock {
  command?: string;
  /** Files or apps that also count as installed. `%VAR%` and a leading `~` expand; a trailing `*` matches a file-name prefix. */
  paths?: string[];
  /** PATH folders whose copy of the command doesn't count (Windows' Store stub for python, Apple's old python3). */
  ignore?: string[];
  /** Folder the installer puts the command in; added to the user PATH when it exists. */
  bin?: string;
  install: Method[];
  note?: string;
}

export interface Tool {
  id: string;
  name: string;
  group: string;
  about: string;
  default?: boolean;
  required?: boolean;
  requires?: string[];
  command?: string;
  /** Command that updates the tool, used instead of its install method's own update. */
  update?: string[];
  /** Commands run after every install and update (e.g. installing the tool's own skill). */
  after?: string[][];
  /** Where this agent reads its global rules, under the home folder. */
  rulesFile?: string[];
  /** The kit's own skill (a `skills/` folder) that comes only with this tool. */
  skill?: string;
  windows: OsBlock;
  macos: OsBlock;
  linux: OsBlock;
}

export const TOOLS = catalog.tools as Tool[];
export const methodKind = (m: Method): string => Object.keys(m)[0]!;
const os = (tool: Tool): OsBlock => (IS_WINDOWS ? tool.windows : IS_MAC ? tool.macos : tool.linux);
/** True when the tool installs through Homebrew on this computer. */
export const usesBrew = (tool: Tool): boolean => os(tool).install.some((m) => "brew" in m || "cask" in m);

/** Expand `%VAR%` and a leading `~`. */
export function expand(path: string): string {
  const withVars = path.replace(/%([^%]+)%/g, (_, name: string) => process.env[name] ?? "");
  return withVars.replace(/^~(?=$|[\\/])/, HOME);
}

function pathExists(pattern: string): boolean {
  const path = expand(pattern);
  if (!path.endsWith("*")) return existsSync(path);
  const dir = dirname(path);
  const prefix = basename(path).slice(0, -1).toLowerCase();
  return existsSync(dir) && readdirSync(dir).some((f) => f.toLowerCase().startsWith(prefix));
}

/** The tool's command on the PATH, skipping folders the catalog says don't count. */
function findCommand(command: string, ignore: string[]): boolean {
  if (ignore.length === 0) return has(command);
  const sep = IS_WINDOWS ? ";" : ":";
  const norm = (p: string) => p.replace(/[\\/]+$/, "").toLowerCase();
  const skip = ignore.map((p) => norm(expand(p)));
  const PATH = (process.env.PATH ?? "").split(sep).filter((d) => !skip.includes(norm(d))).join(sep);
  return Bun.which(command, { PATH }) !== null;
}

function flatpakInstalled(id: string): boolean {
  return has("flatpak") && Bun.spawnSync(["flatpak", "info", id], { stdout: "ignore", stderr: "ignore", env: { ...process.env } }).exitCode === 0;
}

export function isInstalled(tool: Tool): boolean {
  const block = os(tool);
  const command = block.command ?? tool.command;
  if (command && findCommand(command, block.ignore ?? [])) return true;
  if ((block.paths ?? []).some(pathExists)) return true;
  return block.install.some((m) => "flatpak" in m && flatpakInstalled(m.flatpak));
}

/** Homebrew's program, or "" when it isn't installed (Apple silicon, Intel Mac, Linux). */
export function brewPath(): string {
  return Bun.which("brew", { PATH: process.env.PATH ?? "" }) ?? ["/opt/homebrew/bin/brew", "/usr/local/bin/brew", "/home/linuxbrew/.linuxbrew/bin/brew"].find(existsSync) ?? "";
}

/** Install Homebrew (Mac, Linux): it asks for the computer's password once. Returns true when brew works. */
export async function ensureBrew(): Promise<boolean> {
  // Not piped into bash: the installer needs the keyboard for the password and its "press RETURN".
  const install = '/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"';
  if (!brewPath()) await run(["bash", "-c", install], { interactive: true });
  const brew = brewPath();
  if (!brew) return false;
  const prefix = dirname(dirname(brew));
  await addUserPath(join(prefix, "sbin"));
  await addUserPath(join(prefix, "bin"));
  return true;
}

/** Can this method run on this computer right now? */
function available(m: Method): boolean {
  if ("winget" in m) return has("winget");
  if ("brew" in m || "cask" in m) return brewPath() !== "";
  if ("npm" in m) return has("npm");
  if ("bun" in m) return has("bun");
  if ("flatpak" in m) return has("flatpak");
  if ("sh" in m) return has("bash") && has("curl");
  if ("release" in m) return true;
  if ("cargo" in m) return has("cargo");
  return IS_WINDOWS || has("curl");
}

/** Download the program for this computer into ~/.kdai/bin, replacing any copy there. Returns an error or null. */
async function downloadRelease(base: string, name: string): Promise<string | null> {
  const os = IS_WINDOWS ? "windows" : IS_MAC ? "macos" : "linux";
  const cpu = process.arch === "arm64" ? "arm64" : "x64";
  const exe = IS_WINDOWS ? ".exe" : "";
  const url = `${base}-${os}-${cpu}${exe}`;
  let res: Response;
  try {
    res = await fetch(url);
  } catch (e) {
    return `could not download ${url}: ${(e as Error).message}`;
  }
  if (!res.ok) return `could not download ${url} (${res.status})`;
  mkdirSync(BIN_DIR, { recursive: true });
  const dest = join(BIN_DIR, `${name}${exe}`);
  const tmp = `${dest}.new`;
  writeFileSync(tmp, new Uint8Array(await res.arrayBuffer()), { mode: 0o755 });
  // Windows can't overwrite a program that is running, but it can rename it.
  if (IS_WINDOWS && existsSync(dest)) {
    rmSync(`${dest}.old`, { force: true });
    renameSync(dest, `${dest}.old`);
  }
  renameSync(tmp, dest);
  return null;
}

const WINGET_FLAGS = ["-e", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"];
/** winget's "already installed / no newer version" (0x8A15002B); Bun may report only its last byte. */
const wingetNothingToDo = (code: number) => code === -1978335189 || code === 43;

function installCommand(m: Method): string[] {
  if ("winget" in m) return ["winget", "install", "--id", m.winget, ...WINGET_FLAGS];
  if ("brew" in m) return [brewPath(), "install", m.brew];
  if ("cask" in m) return [brewPath(), "install", "--cask", m.cask];
  if ("npm" in m) return ["npm", "install", "-g", `${m.npm}@latest`];
  if ("bun" in m) return ["bun", "add", "-g", `${m.bun}@latest`];
  if ("flatpak" in m) {
    const remote = "flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo";
    return ["bash", "-c", `${remote} && flatpak install --user -y --noninteractive flathub ${m.flatpak}`];
  }
  if ("sh" in m) return ["bash", "-c", m.sh];
  if ("cargo" in m) return ["cargo", "install", "--locked", "--force", "--path", join(KIT_DIR, m.cargo), "--root", STATE_DIR];
  if ("release" in m) throw new Error("release is a download, not a command");
  return IS_WINDOWS
    ? ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", `irm ${m.script} | iex`]
    : ["bash", "-c", `curl -fsSL ${m.script} | bash`];
}

/** True when the tool's program sits in its own folder (the catalog's `bin`), on the PATH or not. */
export function inOwnFolder(tool: Tool): boolean {
  const block = os(tool);
  const command = (block.command ?? tool.command ?? "").toLowerCase();
  if (!command || !block.bin) return false;
  const dir = expand(block.bin);
  return existsSync(dir) && readdirSync(dir).some((f) => f.toLowerCase() === command || f.toLowerCase().startsWith(`${command}.`));
}

/** A PATH folder written one way, so the same folder always compares equal. */
function sameDir(dir: string): string {
  const d = expand(dir.trim()).replace(/[\\/]+$/, "");
  return IS_WINDOWS ? d.replace(/\//g, "\\").toLowerCase() : d;
}

/** The folders a new terminal will have on its PATH. */
async function savedPath(): Promise<string[]> {
  if (IS_WINDOWS) {
    const r = await run(["powershell", "-NoProfile", "-Command", "[Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')"]);
    return r.code === 0 ? r.out.split(";") : [];
  }
  const fromEnvSh = existsSync(ENV_SH)
    ? [...readFileSync(ENV_SH, "utf8").matchAll(/^export PATH="(.+):\$PATH"$/gm)].map((m) => m[1]!)
    : [];
  return [...(process.env.PATH ?? "").split(":"), ...fromEnvSh];
}

/**
 * Put back on the PATH the folders of tools that are installed but fell off it (an installer that only warns,
 * a PATH edited by hand). Safe to run every day. Returns the names of the tools it fixed.
 */
export async function repairPaths(): Promise<string[]> {
  const saved = new Set((await savedPath()).filter(Boolean).map(sameDir));
  const fixed: string[] = [];
  for (const tool of toolsHere().filter(inOwnFolder)) {
    const dir = expand(os(tool).bin!);
    if (saved.has(sameDir(dir))) continue;
    if ((await addUserPath(dir)) === "") fixed.push(tool.name);
    saved.add(sameDir(dir));
  }
  return fixed;
}

/** Put the tool's folders on the PATH, for new terminals and for this process. */
async function linkBins(tool: Tool): Promise<void> {
  await refreshPath();
  const bin = os(tool).bin;
  if (bin && existsSync(expand(bin))) await addUserPath(expand(bin));
}

export async function runAfter(tool: Tool): Promise<string | null> {
  for (const cmd of tool.after ?? []) {
    const r = await run(cmd);
    if (r.code !== 0) return `${cmd.join(" ")}: ${r.out.split(/\r?\n/).slice(-1)[0]}`;
  }
  return null;
}

/**
 * Install a tool: each method in turn (live output, so password prompts show) until the tool is found.
 * Returns the method kind that worked, or why nothing did.
 */
export async function installTool(tool: Tool): Promise<{ kind: string } | { error: string }> {
  const methods = os(tool).install.filter(available);
  for (const m of methods) {
    if ("release" in m) {
      const error = await downloadRelease(m.release, tool.command ?? tool.id);
      if (error) console.log(`  ${error}`);
    } else await run(installCommand(m), { interactive: true });
    await linkBins(tool);
    if (isInstalled(tool)) {
      // Some installers (Claude Code's) warn that their folder is not on the PATH: the kit just fixed that.
      if (inOwnFolder(tool)) ok(`${expand(os(tool).bin!)} is on your PATH (ignore any PATH warning above)`);
      const after = await runAfter(tool);
      return after ? { error: `installed, but ${after}` } : { kind: methodKind(m) };
    }
  }
  const tried = methods.length > 0 ? `tried ${methods.map(methodKind).join(", ")}` : "no way to install it on this computer";
  const note = os(tool).note;
  return { error: note ? `${tried}. ${note}` : `${tried}; see the messages above` };
}

/** Update a tool the kit installed, with the method that installed it. Returns an error or null. */
export async function updateTool(tool: Tool, kind: string): Promise<string | null> {
  const last = (out: string) => out.split(/\r?\n/).filter(Boolean).slice(-1)[0] ?? "failed";
  if (tool.update) {
    const r = await run(tool.update);
    return r.code === 0 ? null : last(r.out);
  }
  const m = os(tool).install.find((x) => methodKind(x) === kind);
  if (!m || !available(m)) return null;
  let cmd: string[] | null = null;
  if ("winget" in m) cmd = ["winget", "upgrade", "--id", m.winget, ...WINGET_FLAGS];
  else if ("brew" in m) cmd = [brewPath(), "upgrade", m.brew];
  else if ("cask" in m) cmd = [brewPath(), "upgrade", "--cask", m.cask];
  else if ("flatpak" in m) cmd = ["flatpak", "update", "--user", "-y", "--noninteractive", m.flatpak];
  else if ("npm" in m || "bun" in m || "cargo" in m) cmd = installCommand(m);
  else if ("release" in m) return (await downloadRelease(m.release, tool.command ?? tool.id)) ?? runAfter(tool);
  // Vendor scripts and shell lines have no update step of their own: the tool updates itself, or `update` says how.
  if (!cmd) return runAfter(tool);
  const r = await run(cmd);
  if (r.code !== 0 && !("winget" in m && wingetNothingToDo(r.code))) return last(r.out);
  return runAfter(tool);
}

/** Tools offered on this computer, in catalog order (requirements come first). */
export const toolsHere = (): Tool[] => TOOLS.filter((t) => os(t).install.length > 0);

/** The chosen ids plus everything they need, in catalog order. */
export function withRequirements(ids: string[]): Tool[] {
  const wanted = new Set(ids);
  for (const tool of [...TOOLS].reverse()) if (wanted.has(tool.id)) for (const r of tool.requires ?? []) wanted.add(r);
  return toolsHere().filter((t) => wanted.has(t.id) || t.required);
}

/** Coding agents found on this computer that read a global rules file (omp, OpenCode). */
export const agentsHere = (): Tool[] => TOOLS.filter((t) => t.rulesFile && isInstalled(t));
