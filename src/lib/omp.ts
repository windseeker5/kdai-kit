import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { has, run } from "./sh.ts";

/** The kit's omp status bar: the same facts as Claude Code's (folder, branch, model and effort, context, usage limits). */
const SETTINGS: [string, string][] = [
  ["symbolPreset", "nerd"],
  ["statusLine.preset", "custom"],
  ["statusLine.leftSegments", JSON.stringify(["path", "git", "model", "mode"])],
  ["statusLine.rightSegments", JSON.stringify(["context_pct", "usage", "cost", "time_spent"])],
  ["statusLine.separator", "pipe"],
];

/**
 * Turn on the kit's status bar in omp, once. Leaves it alone when the person already set up omp's status bar
 * (a `statusLine` section in omp's config.yml). Returns "added", "yours", "no-omp" or an error.
 */
export async function ensureOmpStatusLine(): Promise<string> {
  if (!has("omp")) return "no-omp";
  const where = await run(["omp", "config", "path"]);
  if (where.code !== 0) return `could not find omp's settings: ${where.out.split(/\r?\n/).pop()}`;
  const file = join(where.out.split(/\r?\n/).pop()!.trim(), "config.yml");
  const text = existsSync(file) ? readFileSync(file, "utf8") : "";
  if (/^statusLine:/m.test(text)) return "yours";
  for (const [key, value] of SETTINGS) {
    if (key === "symbolPreset" && /^symbolPreset:/m.test(text)) continue;
    const r = await run(["omp", "config", "set", key, value]);
    if (r.code !== 0) return `omp config set ${key} failed: ${r.out.split(/\r?\n/).pop()}`;
  }
  return "added";
}

/** True when omp has a status bar set up (the kit's or the person's own). */
export async function hasOmpStatusLine(): Promise<boolean> {
  const where = await run(["omp", "config", "path"]);
  if (where.code !== 0) return false;
  const file = join(where.out.split(/\r?\n/).pop()!.trim(), "config.yml");
  return existsSync(file) && /^statusLine:/m.test(readFileSync(file, "utf8"));
}
