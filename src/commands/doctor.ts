import { existsSync } from "node:fs";
import { join } from "node:path";
import { BIN_DIR, CLAUDE_RULES, CLAUDE_SKILLS, HOME } from "../lib/paths.ts";
import { hasBlock } from "../lib/rules.ts";
import { currentProvider, hasHook, hasStatusLine } from "../lib/settings.ts";
import { bundledNames } from "../lib/skills.ts";
import { loadState } from "../lib/state.ts";
import { agentsHere, inOwnFolder, isInstalled, toolsHere } from "../lib/tools.ts";
import { fail, ok, warn } from "../lib/ui.ts";

/** Print what works and what doesn't. Exit code 1 if something essential is broken. */
export function doctor(): number {
  const state = loadState();
  let broken = 0;
  const check = (good: boolean, label: string, hint: string, essential = true) => {
    if (good) ok(label);
    else if (essential) {
      fail(`${label}: ${hint}`);
      broken++;
    } else warn(`${label}: ${hint}`);
  };

  for (const tool of toolsHere()) {
    const wanted = tool.required || tool.id in state.installed || (tool.default && !state.declined.includes(tool.id));
    if (isInstalled(tool)) ok(tool.name);
    else if (inOwnFolder(tool)) check(false, `${tool.name} is installed but not on your PATH`, "run `kit update`, then open a new terminal", Boolean(tool.required));
    else if (wanted) check(false, tool.name, "run `kit setup`", Boolean(tool.required));
  }
  // Must be our launcher, not another program that happens to be called `kit`.
  const kitOnPath = (Bun.which("kit") ?? "").replace(/\\/g, "/").toLowerCase().startsWith(BIN_DIR.replace(/\\/g, "/").toLowerCase());
  check(kitOnPath, "`kit` command on PATH", "open a new terminal; if it still fails run `kit setup`", false);
  check(hasBlock(CLAUDE_RULES), "rules in ~/.claude/CLAUDE.md", "run `kit sync`");
  for (const agent of agentsHere()) check(hasBlock(join(HOME, ...agent.rulesFile!)), `rules for ${agent.name}`, "run `kit sync`");
  const missing = [...bundledNames(), ...state.skills].filter((n) => !existsSync(join(CLAUDE_SKILLS, n, "SKILL.md")));
  check(missing.length === 0, "skills in ~/.claude/skills", `missing ${missing.join(", ")}; run \`kit setup\``);
  try {
    check(hasHook(), "daily update hook in Claude Code", "run `kit sync`");
    check(hasStatusLine(), "status bar in Claude Code", "run `kit sync`", false);
  } catch (e) {
    check(false, "Claude Code settings", String(e instanceof Error ? e.message : e));
  }
  ok(`signs in with: ${currentProvider() === "openrouter" ? "OpenRouter key (kit provider claude to switch back)" : "your Claude account"}`);
  ok(state.lastDaily ? `last daily update check: ${new Date(state.lastDaily).toLocaleString()}` : "daily update check: not run yet");
  return broken > 0 ? 1 : 0;
}
