import { CLI, IS_WINDOWS, KIT_DIR } from "../lib/paths.ts";
import { run } from "../lib/sh.ts";
import { CATALOG_SKILLS } from "../lib/skills.ts";
import { loadState, saveState } from "../lib/state.ts";
import { brewPath, installTool, isInstalled, TOOLS, toolsHere, updateTool } from "../lib/tools.ts";
import { fail, ok, step, warn } from "../lib/ui.ts";

const DAY_MS = 20 * 60 * 60 * 1000;
/** Updated by `kit update` even when the kit didn't install them: they update themselves, whatever installed them. */
const ALWAYS_UPDATED: Record<string, true> = { claude: true, bun: true };

/**
 * Update the tools the kit installed (each the way it was installed), plus Claude Code and Bun however they got
 * there, then the skills. Not run by the daily check: it must stay fast.
 */
async function updateTools(): Promise<void> {
  const state = loadState();
  step("Tools");
  const tools = TOOLS.filter((t) => (state.installed[t.id] || ALWAYS_UPDATED[t.id]) && isInstalled(t));
  // One catalog refresh up front, instead of one per `brew upgrade`.
  const brew = !IS_WINDOWS && tools.some((t) => ["brew", "cask"].includes(state.installed[t.id] ?? "")) ? brewPath() : "";
  if (brew) {
    await run([brew, "update"]);
    process.env.HOMEBREW_NO_AUTO_UPDATE = "1";
  }
  for (const tool of tools) {
    const error = await updateTool(tool, state.installed[tool.id] ?? "");
    if (error) warn(`${tool.name}: ${error}`);
    else ok(tool.name);
  }
  // Tools the kit now always installs (or that failed before) get installed here, so every computer catches up.
  const missing = toolsHere().filter((t) => (t.required || (t.default && !state.declined.includes(t.id))) && !isInstalled(t));
  for (const tool of missing) {
    step(`${tool.name} (missing: installing it)`);
    const result = await installTool(tool);
    if ("kind" in result) {
      state.installed[tool.id] = result.kind;
      saveState(state);
      ok(`${tool.name} installed`);
    } else fail(`${tool.name}: ${result.error}`);
  }

  step("Skills");
  const commands = CATALOG_SKILLS.filter((s) => state.skills.includes(s.name)).map((s) => ({ name: s.name, cmds: s.update }));
  if (state.sources.length > 0) commands.push({ name: "added skills", cmds: [["bun", "x", "skills", "update", "-g", "-y"]] });
  const done = new Set<string>();
  for (const { name, cmds } of commands) {
    let failed = "";
    for (const cmd of cmds) {
      const key = cmd.join(" ");
      if (done.has(key)) continue;
      done.add(key);
      const r = await run(cmd);
      if (r.code !== 0) failed = r.out.split(/\r?\n/).slice(-1)[0] ?? "failed";
    }
    if (failed) fail(`${name}: ${failed}`);
    else ok(name);
  }
}

/** Get the latest kit from GitHub, apply it, and (unless --quiet) update the tools. */
export async function update(args: string[]): Promise<number> {
  const quiet = args.includes("--quiet");
  const head = () => run(["git", "-C", KIT_DIR, "rev-parse", "HEAD"]).then((r) => r.out);
  const before = await head();
  const pull = await run(["git", "-C", KIT_DIR, "pull", "--ff-only"]);
  if (pull.code !== 0) {
    if (!quiet) fail(`Could not update the kit (offline, or you edited files in ${KIT_DIR}): ${pull.out.split(/\r?\n/)[0]}`);
    return 1;
  }
  const changed = before !== (await head());
  if (!quiet) ok(changed ? "Got the latest kit" : "Kit already up to date");
  if (changed) await run([process.execPath, "install"], { cwd: KIT_DIR });
  // New code may have arrived: apply it with a fresh process, not the old code running here.
  const applied = await run([process.execPath, CLI, "sync", ...(quiet ? ["--quiet"] : [])], { inherit: !quiet });
  if (!quiet) await updateTools();
  return applied.code;
}

/** Runs at the start of every Claude Code session (a hook). Silent, and does real work at most once a day. */
export async function daily(): Promise<void> {
  const state = loadState();
  if (Date.now() - state.lastDaily < DAY_MS) return;
  // Stamped first: when offline, the check waits until tomorrow instead of slowing every session.
  state.lastDaily = Date.now();
  saveState(state);
  await update(["--quiet"]);
}
