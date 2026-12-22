import { join } from "node:path";
import { CLAUDE_RULES, HOME } from "../lib/paths.ts";
import { loadRules, writeBlock } from "../lib/rules.ts";
import { ensureOmpStatusLine } from "../lib/omp.ts";
import { ensureHook, ensureStatusLine } from "../lib/settings.ts";
import { ensureKitFunction } from "../lib/sh.ts";
import { syncBundledSkills } from "../lib/skills.ts";
import { loadState, saveState } from "../lib/state.ts";
import { agentsHere, repairPaths } from "../lib/tools.ts";
import { ok, warn } from "../lib/ui.ts";

/** Apply the kit to this computer: rules, bundled skills, the daily-update hook, status bars, tool folders on the PATH. Safe to run again and again. */
export async function sync(args: string[] = []): Promise<void> {
  const quiet = args.includes("--quiet");
  const say = (s: string) => {
    if (!quiet) ok(s);
  };
  const state = loadState();

  const rules = loadRules();
  const body = rules.join("\n\n");
  const files = [CLAUDE_RULES, ...agentsHere().map((a) => join(HOME, ...a.rulesFile!))];
  for (const file of files) say(`${rules.length} rules in ${file}${writeBlock(file, body) ? "" : " (unchanged)"}`);

  say(`skills: ${syncBundledSkills(state).join(", ")}`);
  say(`daily update hook${ensureHook() ? " added to Claude Code" : " already in place"}`);
  const bar = ensureStatusLine();
  say(bar === "added" ? "status bar added to Claude Code (open a new session to see it)" : bar === "yours" ? "Claude Code status bar: kept yours" : "Claude Code status bar already in place");
  const ompBar = await ensureOmpStatusLine();
  if (ompBar === "added") say("status bar added to omp");
  else if (ompBar === "yours") say("omp status bar already set up");
  else if (ompBar !== "no-omp") warn(`omp status bar: ${ompBar}`);
  if (ensureKitFunction()) say("`kit new` now leaves you inside the new folder (open a new terminal first)");
  const fixed = await repairPaths();
  if (fixed.length > 0) say(`put back on your PATH: ${fixed.join(", ")} (open a new terminal to use them)`);
  saveState(state);
}
