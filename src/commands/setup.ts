import { existsSync } from "node:fs";
import { cancel, groupMultiselect, intro, isCancel, multiselect, outro } from "@clack/prompts";
import { IS_WINDOWS, STATE_FILE } from "../lib/paths.ts";
import { writeLauncher } from "../lib/sh.ts";
import { CATALOG_SKILLS, installCatalogSkill } from "../lib/skills.ts";
import { loadState, saveState } from "../lib/state.ts";
import { useNerdFontInWindowsTerminal } from "../lib/terminal.ts";
import { ensureBrew, installTool, isInstalled, runAfter, type Tool, toolsHere, usesBrew, withRequirements } from "../lib/tools.ts";
import { fail, ok, step, warn } from "../lib/ui.ts";
import { sync } from "./sync.ts";

function stop(): never {
  cancel("Stopped. Run `kit setup` again any time.");
  process.exit(0);
}

/** Which missing tools to install: a `--tools=a,b` flag (or `none`), the checklist, or (no terminal / --yes) the defaults. */
async function chooseTools(missing: Tool[], declined: string[], flag: string | undefined, ask: boolean): Promise<string[]> {
  if (flag !== undefined) return flag === "none" ? [] : flag.split(",");
  const initial = missing.filter((t) => t.default && !declined.includes(t.id)).map((t) => t.id);
  if (!ask || missing.length === 0) return initial;
  const options: Record<string, { value: string; label: string; hint: string }[]> = {};
  for (const t of missing) (options[t.group] ??= []).push({ value: t.id, label: t.name, hint: t.about });
  const picked = await groupMultiselect({ message: "Tools to install (space to tick, enter to go)", options, initialValues: initial, required: false });
  if (isCancel(picked)) stop();
  return picked as string[];
}

async function chooseSkills(current: string[], flag: string | undefined, ask: boolean): Promise<string[]> {
  if (flag !== undefined) return flag === "none" ? [] : flag.split(",");
  const initial = existsSync(STATE_FILE) ? current : CATALOG_SKILLS.filter((s) => s.default).map((s) => s.name);
  if (!ask) return initial;
  const picked = await multiselect({
    message: "Skills to install (the kit's own skills always come with it)",
    options: CATALOG_SKILLS.map((s) => ({ value: s.name, label: s.name, hint: s.about })),
    initialValues: initial,
    required: false,
  });
  if (isCancel(picked)) stop();
  return picked as string[];
}

/** Install the tools, skills and rules. Safe to run again: it only installs what is missing. */
export async function setup(args: string[]): Promise<void> {
  const ask = !args.includes("--yes") && Boolean(process.stdin.isTTY);
  const flag = (name: string) => args.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);
  const state = loadState();
  if (ask) intro("KDAI kit setup");

  const here = toolsHere();
  const present = here.filter(isInstalled);
  const missing = here.filter((t) => !present.includes(t));
  if (present.length > 0) ok(`Already installed: ${present.map((t) => t.name).join(", ")}`);

  const optional = missing.filter((t) => !t.required);
  const picked = await chooseTools(optional, state.declined, flag("tools"), ask);
  state.declined = [...new Set([...state.declined.filter((id) => !picked.includes(id)), ...optional.filter((t) => !picked.includes(t.id)).map((t) => t.id)])];
  const todo = withRequirements(picked).filter((t) => !isInstalled(t));
  const skillNames = await chooseSkills(state.skills, flag("skills"), ask);

  const failed: string[] = [];
  if (!IS_WINDOWS && todo.some(usesBrew)) {
    step("Homebrew (installs most tools; it asks for your computer password once)");
    if (await ensureBrew()) ok("Homebrew ready");
    else warn("Homebrew did not install, so some tools will use another way or be skipped.");
  }
  for (const tool of todo) {
    step(tool.name);
    const result = await installTool(tool);
    if ("kind" in result) {
      state.installed[tool.id] = result.kind;
      ok(`${tool.name} installed`);
    } else {
      fail(`${tool.name}: ${result.error}`);
      failed.push(tool.name);
    }
    saveState(state);
  }
  // Tools found already (not installed by the kit) still get their extras, e.g. Playwright CLI's skill.
  for (const tool of present.filter((t) => t.after)) {
    const error = await runAfter(tool);
    if (error) warn(`${tool.name}: ${error}`);
  }

  step("Skills");
  for (const skill of CATALOG_SKILLS.filter((s) => skillNames.includes(s.name))) {
    const error = await installCatalogSkill(skill, state);
    if (error) {
      fail(`${skill.name}: ${error}`);
      failed.push(skill.name);
    } else ok(skill.name);
  }
  saveState(state);

  step("The kit command");
  const pathError = await writeLauncher();
  if (pathError) warn(pathError);
  else ok(`kit added to your PATH${IS_WINDOWS ? "" : " (open a new terminal to use it)"}`);

  step("Rules, skills and daily update");
  await sync();

  const nerdFont = here.find((t) => t.id === "nerd-font");
  if (IS_WINDOWS && nerdFont && isInstalled(nerdFont)) {
    const changed = useNerdFontInWindowsTerminal();
    if (changed === null) warn("Windows Terminal has no settings yet: open the Terminal app once, then run `kit setup` again for the icons font.");
    else if (changed.length > 0) ok("Windows Terminal uses the Nerd Font now (open a new window to see it)");
  }

  const done =
    failed.length > 0
      ? `Done, except: ${failed.join(", ")}. Fix what the messages above say, then run \`kit setup\` again.`
      : "Done. Open a new terminal, type `claude` and sign in with your Claude account. `kit doctor` checks everything.";
  if (ask) outro(done);
  else console.log(`\n${done}`);
  if (failed.length > 0) process.exitCode = 1;
}
