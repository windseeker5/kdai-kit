import { cpSync, existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import catalog from "../../catalog.json" with { type: "json" };
import { AGENTS_SKILLS, CLAUDE_SKILLS, KIT_DIR } from "./paths.ts";
import { has, run } from "./sh.ts";
import type { State } from "./state.ts";
import { agentsHere, isInstalled, TOOLS } from "./tools.ts";

export type CatalogSkill = (typeof catalog.skills)[number];
export const CATALOG_SKILLS: CatalogSkill[] = catalog.skills;

const BUNDLED_DIR = join(KIT_DIR, "skills");
/** The kit's own skills, minus those that come with a tool that isn't installed (pwf's skill needs pwf). */
export function bundledNames(): string[] {
  const missingTool = (name: string) => TOOLS.some((t) => t.skill === name && !isInstalled(t));
  return readdirSync(BUNDLED_DIR, { withFileTypes: true })
    .filter((d) => d.isDirectory() && !missingTool(d.name))
    .map((d) => d.name);
}

/**
 * Copy the kit's bundled skills into place. A skill the person already had under the same name is kept as
 * `<name>.backup-<time>`, never lost. Skills the kit dropped are removed. Returns the names copied.
 */
export function syncBundledSkills(state: State): string[] {
  const names = bundledNames();
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  // Claude Code's skills folder, plus the one omp and OpenCode read when one of them is installed.
  const targets = agentsHere().length > 0 ? [CLAUDE_SKILLS, AGENTS_SKILLS] : [CLAUDE_SKILLS];
  for (const root of targets) {
    mkdirSync(root, { recursive: true });
    for (const name of names) {
      const dest = join(root, name);
      // Copy, not rename: on Windows a rename of a just-used folder can fail while it is locked.
      if (existsSync(dest) && !state.bundled.includes(name)) cpSync(dest, `${dest}.backup-${stamp}`, { recursive: true });
      rmSync(dest, { recursive: true, force: true });
      cpSync(join(BUNDLED_DIR, name), dest, { recursive: true });
    }
    for (const retired of state.bundled.filter((n) => !names.includes(n))) rmSync(join(root, retired), { recursive: true, force: true });
  }
  state.bundled = names;
  return names;
}

/** Run each command in turn; stop at the first failure. */
export async function runAll(commands: string[][]): Promise<string | null> {
  for (const cmd of commands) {
    const r = await run(cmd);
    if (r.code !== 0) return `${cmd.join(" ")}: ${r.out.split(/\r?\n/).slice(-3).join(" | ")}`;
  }
  return null;
}

/** Install one catalog skill and record it. Returns why it failed, or null. */
export async function installCatalogSkill(skill: CatalogSkill, state: State): Promise<string | null> {
  const missing = skill.needs.find((t) => !has(t));
  if (missing) return `needs ${missing}, which is not installed`;
  const error = await runAll(skill.install);
  if (error) return error;
  if (!state.skills.includes(skill.name)) state.skills.push(skill.name);
  return null;
}
