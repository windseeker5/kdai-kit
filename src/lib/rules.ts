import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { KIT_DIR } from "./paths.ts";

const START = "<!-- kdai-kit:start (managed by `kit`; edit outside these markers) -->";
const END = "<!-- kdai-kit:end -->";

/** The kit's rules, in file-name order. A rule can say `os: win32 | darwin | linux` in its front matter. */
export function loadRules(): string[] {
  const dir = join(KIT_DIR, "rules");
  return readdirSync(dir)
    .filter((f) => f.endsWith(".md"))
    .sort()
    .flatMap((f) => {
      const text = readFileSync(join(dir, f), "utf8").replace(/\r\n/g, "\n");
      const m = text.match(/^---\n([\s\S]*?)\n---\n/);
      const os = m?.[1]?.match(/^os:\s*(\S+)/m)?.[1];
      if (os && os !== process.platform) return [];
      return [(m ? text.slice(m[0].length) : text).trim()];
    });
}

/** Put `body` between the kit markers of `file`. Everything outside the markers is left alone. Returns true if the file changed. */
export function writeBlock(file: string, body: string): boolean {
  const existing = existsSync(file) ? readFileSync(file, "utf8") : "";
  const eol = existing.includes("\r\n") ? "\r\n" : "\n";
  const block = `${START}\n${body.trim()}\n${END}`.replace(/\n/g, eol);
  const s = existing.indexOf(START);
  const e = existing.indexOf(END);
  let next: string;
  if (s !== -1 && e > s) next = existing.slice(0, s) + block + existing.slice(e + END.length);
  else next = existing === "" ? `${block}${eol}` : `${existing.trimEnd()}${eol}${eol}${block}${eol}`;
  if (next === existing) return false;
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, next);
  return true;
}

export function hasBlock(file: string): boolean {
  if (!existsSync(file)) return false;
  const t = readFileSync(file, "utf8");
  return t.includes(START) && t.includes(END);
}

/** Remove the kit's block (used if a rules file should no longer carry it). */
export function removeBlock(file: string): void {
  if (!hasBlock(file)) return;
  const t = readFileSync(file, "utf8");
  const s = t.indexOf(START);
  const rest = (t.slice(0, s) + t.slice(t.indexOf(END) + END.length)).trim();
  if (rest === "") rmSync(file);
  else writeFileSync(file, `${rest}\n`);
}
