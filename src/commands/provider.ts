import { isCancel, password } from "@clack/prompts";
import { currentProvider, useClaudeSubscription, useOpenRouter } from "../lib/settings.ts";
import { fail, ok } from "../lib/ui.ts";

/** `kit provider` shows how Claude Code signs in; `claude` uses the Claude subscription, `openrouter` an OpenRouter key. */
export async function provider(args: string[]): Promise<number> {
  const [mode] = args;
  if (mode === undefined) {
    console.log(currentProvider() === "openrouter" ? "Claude Code uses your OpenRouter key." : "Claude Code uses your Claude account (subscription).");
    console.log("Switch with: kit provider claude   or   kit provider openrouter");
    return 0;
  }
  if (mode === "claude") {
    useClaudeSubscription();
    ok("Back on your Claude account. In Claude Code, type /login if it asks you to sign in.");
    return 0;
  }
  if (mode !== "openrouter") {
    fail(`Unknown provider "${mode}". Use claude or openrouter.`);
    return 1;
  }
  let key = process.env.OPENROUTER_API_KEY ?? "";
  if (key === "" && process.stdin.isTTY) {
    const typed = await password({ message: "OpenRouter API key (from openrouter.ai/settings/keys)" });
    if (isCancel(typed)) return 1;
    key = typed;
  }
  if (key === "") {
    fail("No key. Set OPENROUTER_API_KEY or run this in a terminal to be asked.");
    return 1;
  }
  useOpenRouter(key);
  ok("Claude Code now uses OpenRouter. The key is in your own ~/.claude/settings.json, not in the kit. In Claude Code, run /logout once, then restart it.");
  return 0;
}
