import { homedir } from "node:os";
import { join, resolve } from "node:path";

export const IS_WINDOWS = process.platform === "win32";
export const IS_MAC = process.platform === "darwin";

/** homedir() follows HOME (Linux, Mac) or USERPROFILE (Windows), so a test can point the kit at a temp folder. */
export const HOME = homedir();
export const KIT_DIR = resolve(import.meta.dir, "..", "..");
export const CLI = join(KIT_DIR, "src", "cli.ts");
export const STATUSLINE = join(KIT_DIR, "src", "statusline.ts");

export const STATE_DIR = join(HOME, ".kdai");
export const STATE_FILE = join(STATE_DIR, "state.json");
export const BIN_DIR = join(STATE_DIR, "bin");
export const ENV_SH = join(STATE_DIR, "env.sh");

export const CLAUDE_DIR = join(HOME, ".claude");
export const CLAUDE_RULES = join(CLAUDE_DIR, "CLAUDE.md");
export const CLAUDE_SETTINGS = join(CLAUDE_DIR, "settings.json");
export const CLAUDE_SKILLS = join(CLAUDE_DIR, "skills");
/** Skills folder read by omp and OpenCode. */
export const AGENTS_SKILLS = join(HOME, ".agents", "skills");
