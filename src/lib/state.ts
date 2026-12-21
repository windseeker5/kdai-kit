import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { STATE_DIR, STATE_FILE } from "./paths.ts";

/** What this person chose. Lives in ~/.kdai/state.json, never in the repo. */
export interface State {
  /** Tools the kit installed, with the method that worked (winget, brew, npm...), so `kit update` updates them the same way. */
  installed: Record<string, string>;
  /** Tools the person unticked, so setup doesn't pre-tick them again. */
  declined: string[];
  /** Catalog skills chosen: names from catalog.json. */
  skills: string[];
  /** Bundled skills (skills/ folder) the kit copied, so retired ones can be removed. */
  bundled: string[];
  /** Skill repos added by hand with `kit skills add owner/repo`. */
  sources: string[];
  /** Time of the last daily update check (ms). */
  lastDaily: number;
}

const empty = (): State => ({ installed: {}, declined: [], skills: [], bundled: [], sources: [], lastDaily: 0 });

export function loadState(): State {
  if (!existsSync(STATE_FILE)) return empty();
  return { ...empty(), ...JSON.parse(readFileSync(STATE_FILE, "utf8")) };
}

export function saveState(state: State): void {
  mkdirSync(STATE_DIR, { recursive: true });
  writeFileSync(STATE_FILE, `${JSON.stringify(state, null, 2)}\n`);
}
