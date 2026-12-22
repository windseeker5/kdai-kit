import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { BIN_DIR, CLI, ENV_SH, HOME, IS_MAC, IS_WINDOWS } from "./paths.ts";

export interface Result {
  code: number;
  out: string;
}

/**
 * Run a program. Bun runs Windows .cmd shims (npm, bun x) directly. `inherit` shows its output live;
 * `interactive` also hands it the keyboard (installers that ask for a password).
 */
export async function run(cmd: string[], opts: { cwd?: string; inherit?: boolean; interactive?: boolean } = {}): Promise<Result> {
  const live = opts.inherit || opts.interactive;
  try {
    const p = Bun.spawn(cmd, {
      cwd: opts.cwd,
      // Pass the PATH as it is now: Bun otherwise keeps the one it started with, and can't find a program
      // installed a moment ago in this same run (npm right after Node.js, on Windows).
      env: { ...process.env },
      stdin: opts.interactive ? "inherit" : "ignore",
      stdout: live ? "inherit" : "pipe",
      stderr: live ? "inherit" : "pipe",
    });
    if (live) return { code: await p.exited, out: "" };
    const [out, err] = await Promise.all([new Response(p.stdout).text(), new Response(p.stderr).text()]);
    return { code: await p.exited, out: `${out}${err}`.trim() };
  } catch (e) {
    return { code: 127, out: String(e) };
  }
}

export const has = (command: string): boolean => Bun.which(command, { PATH: process.env.PATH ?? "" }) !== null;

/** Windows: add the folders installers just put on the user or machine PATH to this process's PATH. */
export async function refreshPath(): Promise<void> {
  if (!IS_WINDOWS) return;
  const r = await run(["powershell", "-NoProfile", "-Command", "[Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')"]);
  if (r.code !== 0) return;
  const current = (process.env.PATH ?? "").split(";");
  const known = new Set(current.map((d) => d.toLowerCase()));
  const added = r.out.split(";").filter((d) => d && !known.has(d.toLowerCase()));
  if (added.length > 0) process.env.PATH = [...current, ...added].join(";");
}

const SOURCE_LINE = '[ -f "$HOME/.kdai/env.sh" ] && . "$HOME/.kdai/env.sh"';

/** Shell start-up files that should load ~/.kdai/env.sh. */
function rcFiles(): string[] {
  const names = IS_MAC ? [".zshrc", ".bash_profile"] : [".bashrc", ".zshrc"];
  const existing = names.map((n) => join(HOME, n)).filter(existsSync);
  return existing.length > 0 ? existing : [join(HOME, names[0]!)];
}

/** Put `dir` on the user's PATH for new terminals, and for this process. No admin needed. Returns "" or an error. */
export async function addUserPath(dir: string): Promise<string> {
  const sep = IS_WINDOWS ? ";" : ":";
  if (!(process.env.PATH ?? "").split(sep).includes(dir)) process.env.PATH = `${dir}${sep}${process.env.PATH ?? ""}`;
  // Lets a test or a locked-down machine keep its real PATH untouched.
  if (process.env.KDAI_NO_PATH) return "";
  if (IS_WINDOWS) {
    const script =
      "$p = [Environment]::GetEnvironmentVariable('Path','User'); $parts = @($p -split ';' | Where-Object { $_ }); " +
      "if ($parts -notcontains $env:KDAI_DIR) { [Environment]::SetEnvironmentVariable('Path', (($parts + $env:KDAI_DIR) -join ';'), 'User') }";
    const r = await Bun.spawn(["powershell", "-NoProfile", "-Command", script], {
      env: { ...process.env, KDAI_DIR: dir },
      stdout: "pipe",
      stderr: "pipe",
    });
    return (await r.exited) === 0 ? "" : `could not add ${dir} to your PATH`;
  }
  mkdirSync(dirname(ENV_SH), { recursive: true });
  const line = `export PATH="${dir}:$PATH"`;
  const current = existsSync(ENV_SH) ? readFileSync(ENV_SH, "utf8") : "";
  if (!current.split("\n").includes(line)) writeFileSync(ENV_SH, `${current}${line}\n`);
  for (const rc of rcFiles()) {
    const text = existsSync(rc) ? readFileSync(rc, "utf8") : "";
    if (!text.includes(SOURCE_LINE)) appendFileSync(rc, `\n# kdai-kit\n${SOURCE_LINE}\n`);
  }
  return "";
}

/** Where `kit new` leaves the new folder, for the `kit` shell function to `cd` into (Mac, Linux). */
export const CD_FILE = join(dirname(ENV_SH), "cd-to");

const KIT_FUNCTION = `# kdai-kit: lets \`kit new\` leave your terminal inside the new project folder
kit() {
  KDAI_CD_FILE="$HOME/.kdai/cd-to" command kit "$@"
  local kdai_status=$?
  if [ -f "$HOME/.kdai/cd-to" ]; then
    cd "$(cat "$HOME/.kdai/cd-to")"
    rm -f "$HOME/.kdai/cd-to"
  fi
  return $kdai_status
}
`;

/** Mac, Linux: add the `kit` shell function to ~/.kdai/env.sh, which new terminals load. Returns true if it was added. */
export function ensureKitFunction(): boolean {
  if (IS_WINDOWS || process.env.KDAI_NO_PATH) return false;
  mkdirSync(dirname(ENV_SH), { recursive: true });
  const current = existsSync(ENV_SH) ? readFileSync(ENV_SH, "utf8") : "";
  if (current.includes("kit() {")) return false;
  writeFileSync(ENV_SH, `${current}${current && !current.endsWith("\n") ? "\n" : ""}${KIT_FUNCTION}`);
  for (const rc of rcFiles()) {
    const text = existsSync(rc) ? readFileSync(rc, "utf8") : "";
    if (!text.includes(SOURCE_LINE)) appendFileSync(rc, `\n# kdai-kit\n${SOURCE_LINE}\n`);
  }
  return true;
}

/** Write the `kit` launcher into ~/.kdai/bin and put that folder on the PATH. */
export async function writeLauncher(): Promise<string> {
  mkdirSync(BIN_DIR, { recursive: true });
  if (IS_WINDOWS) {
    writeFileSync(join(BIN_DIR, "kit.cmd"), `@echo off\r\n"${process.execPath}" "${CLI}" %*\r\n`);
  } else {
    const file = join(BIN_DIR, "kit");
    writeFileSync(file, `#!/bin/sh\nexec "${process.execPath}" "${CLI}" "$@"\n`, { mode: 0o755 });
  }
  return addUserPath(BIN_DIR);
}
