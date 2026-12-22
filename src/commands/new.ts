import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { confirm, isCancel, text } from "@clack/prompts";
import { HOME, IS_WINDOWS } from "../lib/paths.ts";
import { has, run } from "../lib/sh.ts";
import { fail, ok, warn } from "../lib/ui.ts";

/**
 * The person's Documents folder. On Windows it is often moved (OneDrive, another drive),
 * so ask Windows where it really is; fall back to ~/Documents.
 */
function documentsDir(): string {
  if (IS_WINDOWS) {
    try {
      const r = Bun.spawnSync(["powershell", "-NoProfile", "-Command", "[Environment]::GetFolderPath('MyDocuments')"]);
      const path = r.stdout.toString().trim();
      if (r.exitCode === 0 && path !== "") return path;
    } catch {
      // no PowerShell: use the usual place
    }
  }
  return join(HOME, "Documents");
}

/** Every new project goes in Documents/AI Projects, so they are easy to find again. */
export const projectsDir = (): string => join(documentsDir(), "AI Projects");

/** "Competitor Dashboard!" -> "competitor-dashboard" */
export const slug = (name: string): string =>
  name
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");

const agentsFile = (name: string, about: string) => `# ${name}

${about}

## Rules for this project

<!-- Each time the agent gets something wrong, add one short rule here so it never happens again.
     For example: "Give the source link for every number." -->
`;

/** Claude Code reads CLAUDE.md, omp and OpenCode read AGENTS.md: this keeps one file for all of them. */
const CLAUDE_FILE = "@AGENTS.md\n";

const GITIGNORE = `.env
.env.*
node_modules/
__pycache__/
.venv/
*.log
.DS_Store
`;

async function ask(message: string, placeholder: string): Promise<string | null> {
  const answer = await text({ message, placeholder, validate: (v) => ((v ?? "").trim() === "" ? "Type something, or Esc to stop." : undefined) });
  return isCancel(answer) ? null : answer.trim();
}

/** `kit new [name] [description]`: a project folder in Documents/AI Projects with its AGENTS.md, ready for the agent. */
export async function newProject(args: string[]): Promise<number> {
  const tty = Boolean(process.stdin.isTTY);
  const noStart = args.includes("--no-start");
  const words = args.filter((a) => !a.startsWith("--"));
  let name = words[0]?.trim() ?? "";
  let about = words.slice(1).join(" ").trim();

  if (name === "") {
    if (!tty) {
      console.error('Usage: kit new <name> ["what the project is about"]');
      return 1;
    }
    const typed = await ask("Project name", "competitor dashboard");
    if (typed === null) return 1;
    name = typed;
  }
  const folderName = slug(name);
  if (folderName === "") {
    fail(`"${name}" has no letters or numbers to name a folder with.`);
    return 1;
  }
  const dir = join(projectsDir(), folderName);
  if (existsSync(dir) && readdirSync(dir).length > 0) {
    fail(`${dir} already exists. Pick another name, or open it: cd "${dir}" then claude`);
    return 1;
  }
  if (about === "" && tty) {
    const typed = await ask("In one sentence, what is it about?", "Compare our 10 main competitors: prices, features, reviews");
    if (typed === null) return 1;
    about = typed;
  }

  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "AGENTS.md"), agentsFile(name, about || "(Say in one sentence what this project is about.)"));
  writeFileSync(join(dir, "CLAUDE.md"), CLAUDE_FILE);
  writeFileSync(join(dir, ".gitignore"), GITIGNORE);
  ok(`project created: ${dir}`);

  if (has("git")) {
    const r = await run(["git", "init", "-q"], { cwd: dir });
    if (r.code === 0) ok("git is on: every change can be undone");
    else warn(`git init failed: ${r.out}`);
  } else warn("git is missing, so changes cannot be undone. Run `kit setup` to get it.");

  console.log(`\nTo work on it:\n\n    cd "${dir}"\n    claude\n`);
  if (!tty || noStart || !has("claude")) return 0;
  const start = await confirm({ message: "Open Claude Code in it now?", initialValue: true });
  if (isCancel(start) || !start) return 0;
  return (await run(["claude"], { cwd: dir, interactive: true })).code;
}
