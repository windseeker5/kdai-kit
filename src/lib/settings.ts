import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { CLAUDE_SETTINGS, CLI, STATUSLINE } from "./paths.ts";

type Json = Record<string, any>;

/** Read Claude Code's settings.json. Refuses to touch a file it can't parse, so nobody's settings get overwritten. */
function read(): Json {
  if (!existsSync(CLAUDE_SETTINGS)) return {};
  try {
    return JSON.parse(readFileSync(CLAUDE_SETTINGS, "utf8"));
  } catch {
    throw new Error(`${CLAUDE_SETTINGS} is not valid JSON; fix it and run the command again (the kit did not change it).`);
  }
}

function write(settings: Json): void {
  mkdirSync(dirname(CLAUDE_SETTINGS), { recursive: true });
  // One backup of what the person had before the kit first touched the file.
  const backup = `${CLAUDE_SETTINGS}.before-kdai`;
  if (existsSync(CLAUDE_SETTINGS) && !existsSync(backup)) copyFileSync(CLAUDE_SETTINGS, backup);
  writeFileSync(CLAUDE_SETTINGS, `${JSON.stringify(settings, null, 2)}\n`);
}

/** Forward slashes: Claude Code runs hooks in Git Bash on Windows, and they work there too. */
const CLI_POSIX = CLI.replace(/\\/g, "/");

/** Add the daily-update hook to SessionStart, replacing an older copy of ours. Returns true if the file changed. */
export function ensureHook(): boolean {
  const settings = read();
  const before = JSON.stringify(settings);
  const groups: Json[] = settings.hooks?.SessionStart ?? [];
  const others = groups
    .map((g) => ({ ...g, hooks: (g.hooks ?? []).filter((h: Json) => !String(h?.command).includes(CLI_POSIX)) }))
    .filter((g) => g.hooks.length > 0);
  // Runs at the start of every Claude Code session; `kit daily` returns at once when it already ran today.
  const command = `"${process.execPath.replace(/\\/g, "/")}" "${CLI_POSIX}" daily`;
  others.push({ hooks: [{ type: "command", command, timeout: 60 }] });
  settings.hooks = { ...settings.hooks, SessionStart: others };
  if (JSON.stringify(settings) === before) return false;
  write(settings);
  return true;
}

const STATUSLINE_POSIX = STATUSLINE.replace(/\\/g, "/");

/**
 * Show the kit's status bar in Claude Code (project, branch, model, effort, context, usage limits).
 * Leaves alone a status bar the person set up themselves. Returns "added", "yours" or "unchanged".
 */
export function ensureStatusLine(): "added" | "yours" | "unchanged" {
  const settings = read();
  const current = settings.statusLine;
  if (current && !String(current.command ?? "").includes(STATUSLINE_POSIX)) return "yours";
  const wanted = { type: "command", command: `"${process.execPath.replace(/\\/g, "/")}" "${STATUSLINE_POSIX}"`, padding: 0, refreshInterval: 30 };
  if (JSON.stringify(current) === JSON.stringify(wanted)) return "unchanged";
  settings.statusLine = wanted;
  write(settings);
  return "added";
}

/** True when Claude Code shows a status bar, the kit's or the person's own. */
export const hasStatusLine = (): boolean => Boolean(read().statusLine);

export function hasHook(): boolean {
  const groups: Json[] = read().hooks?.SessionStart ?? [];
  return groups.some((g) => (g.hooks ?? []).some((h: Json) => String(h?.command).includes(CLI_POSIX)));
}

const PROVIDER_KEYS = ["ANTHROPIC_BASE_URL", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY", "CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY"];

/** "openrouter" when Claude Code is pointed at OpenRouter, otherwise "claude" (the person's own Claude subscription). */
export function currentProvider(): "claude" | "openrouter" {
  return String(read().env?.ANTHROPIC_BASE_URL ?? "").includes("openrouter.ai") ? "openrouter" : "claude";
}

/** Point Claude Code at OpenRouter. The key goes in the person's own settings file, never in the kit repo. */
export function useOpenRouter(key: string): void {
  const settings = read();
  settings.env = {
    ...settings.env,
    ANTHROPIC_BASE_URL: "https://openrouter.ai/api",
    ANTHROPIC_AUTH_TOKEN: key,
    ANTHROPIC_API_KEY: "",
    CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY: "1",
  };
  write(settings);
}

/** Back to the Claude subscription: remove only the OpenRouter settings. */
export function useClaudeSubscription(): void {
  const settings = read();
  if (currentProvider() !== "openrouter") return;
  for (const k of PROVIDER_KEYS) delete settings.env[k];
  if (Object.keys(settings.env).length === 0) delete settings.env;
  write(settings);
}
