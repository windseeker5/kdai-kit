#!/usr/bin/env bun
import { doctor } from "./commands/doctor.ts";
import { newProject } from "./commands/new.ts";
import { provider } from "./commands/provider.ts";
import { setup } from "./commands/setup.ts";
import { skills } from "./commands/skills.ts";
import { sync } from "./commands/sync.ts";
import { daily, update } from "./commands/update.ts";

const HELP = `KDAI kit: Claude Code set up the way Ken uses it.

  kit setup      install the tools (Claude Code, VS Code, Git, Python...), rules and skills (--yes for the defaults)
  kit new        start a project: a folder in Documents/AI Projects with its AGENTS.md, then Claude Code opens in it
  kit update     get the latest kit, rules and skills, and update the tools
  kit doctor     check that everything works
  kit skills     list skills; kit skills add <name | owner/repo> adds one
  kit provider   how Claude Code signs in: claude (subscription, default) or openrouter
  kit sync       re-apply the rules and skills from the kit folder
`;

const [command, ...args] = process.argv.slice(2);
try {
  await dispatch();
} catch (e) {
  console.error(`\n${e instanceof Error ? e.message : e}`);
  process.exitCode = 1;
}

async function dispatch(): Promise<void> {
  switch (command) {
    case "setup":
      await setup(args);
      break;
    case "new":
      process.exitCode = await newProject(args);
      break;
    case "update":
      process.exitCode = await update(args);
      break;
    case "daily":
      await daily();
      break;
    case "sync":
      await sync(args);
      break;
    case "doctor":
      process.exitCode = doctor();
      break;
    case "skills":
      process.exitCode = await skills(args);
      break;
    case "provider":
      process.exitCode = await provider(args);
      break;
    case undefined:
    case "help":
    case "--help":
    case "-h":
      console.log(HELP);
      break;
    default:
      console.error(`Unknown command "${command}".\n\n${HELP}`);
      process.exitCode = 1;
  }
}
