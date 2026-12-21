import { join } from "node:path";
import { CLAUDE_RULES, HOME } from "../lib/paths.ts";
import { loadRules, writeBlock } from "../lib/rules.ts";
import { ensureHook } from "../lib/settings.ts";
import { syncBundledSkills } from "../lib/skills.ts";
import { loadState, saveState } from "../lib/state.ts";
import { agentsHere } from "../lib/tools.ts";
import { ok } from "../lib/ui.ts";

/** Apply the kit to this computer: rules, bundled skills, the daily-update hook. Safe to run again and again. */
export function sync(args: string[] = []): void {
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
  saveState(state);
}
