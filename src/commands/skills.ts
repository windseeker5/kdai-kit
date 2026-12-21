import { bundledNames, CATALOG_SKILLS, installCatalogSkill, runAll } from "../lib/skills.ts";
import { loadState, saveState } from "../lib/state.ts";
import { fail, ok } from "../lib/ui.ts";

/** `kit skills` lists them; `kit skills add <name | owner/repo>` installs one from the catalog or from GitHub. */
export async function skills(args: string[]): Promise<number> {
  const state = loadState();
  const [sub, target] = args;
  if (sub === "add" && target) {
    const skill = CATALOG_SKILLS.find((s) => s.name === target);
    const error = skill
      ? await installCatalogSkill(skill, state)
      : await runAll([["bun", "x", "skills", "add", target, "-g", "-a", "claude-code", "-y"]]);
    if (error) {
      fail(error);
      return 1;
    }
    if (!skill && !state.sources.includes(target)) state.sources.push(target);
    saveState(state);
    ok(`added ${target}. Restart Claude Code to see it.`);
    return 0;
  }
  if (sub !== undefined) {
    console.error("Usage: kit skills [add <name | owner/repo>]");
    return 1;
  }
  console.log("Come with the kit:");
  for (const name of bundledNames()) console.log(`  ${name}`);
  console.log("\nOptional (kit skills add <name>):");
  for (const s of CATALOG_SKILLS) console.log(`  ${state.skills.includes(s.name) ? "[x]" : "[ ]"} ${s.name}: ${s.about}`);
  if (state.sources.length > 0) console.log(`\nAdded by you: ${state.sources.join(", ")}`);
  console.log("\nAny GitHub repo of skills works too: kit skills add owner/repo");
  return 0;
}
