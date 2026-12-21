---
name: pwf
description: Run a project with pwf, the project memory (roadmap, workstreams, to-dos, chases, decisions, notes, meetings) kept in pwf/pwf.json and shown as a team page (index.html) and a status block in AGENTS.md. Use in any folder that has pwf/pwf.json, or when the user says "where are we", "update the project from the notes", "here are the meeting notes", "add a to-do", "log a decision", "we're waiting on X", "what am I chasing", "update the roadmap", "build the page", "publish the roadmap", "start a project with pwf" or "add pwf to this folder".
---

# pwf: the project's memory

pwf keeps one project's roadmap, to-dos, decisions and notes in `pwf/pwf.json`, inside the project
folder. After every change it rewrites two views: `index.html` (the team page) and the
`<!-- pwf:start -->` block in `AGENTS.md` (what you read at the start of every session). The
person owns the project; teammates only read the page.

The AGENTS.md block already lists the commands with their options. This skill is about **when** to
use them. `pwf --help` and `pwf <command> --help` give the rest.

## Before anything

- **Is this a pwf project?** It is when `pwf/pwf.json` exists. If it doesn't and the person wants
  one, run `pwf init` in the folder (it adds the structure, touches nothing else), or `pwf new
  "Name" --goal "..." --ws "First workstream"` for a new folder. Never create `pwf.json` yourself.
- **Is pwf installed?** If `pwf --version` fails, tell the person to run `kit setup` and tick pwf,
  then open a new terminal.
- **One project per session.** Work only on the project whose folder you are in. If the person
  talks about another project, tell them to open a session in that folder.

## Hard rules

- Change the memory **only with `pwf` commands**. Never edit `pwf/pwf.json`, `index.html` or the
  pwf block in `AGENTS.md` by hand: the next command overwrites them.
- Every to-do belongs to the owner. Work someone else owes is a **chase**: a to-do with `--ask
  "who"`, not a to-do with someone else's name in it.
- `pwf/meetings/` and `pwf/chats/` stay on this computer (they are gitignored and may quote
  people). What matters from them goes into to-dos, decisions and notes.
- Secrets go in `.env`, never in pwf.
- After a batch of changes, show the person what changed in a few plain lines (added #14, closed
  #9, new decision). Don't paste the whole block.

## What the person says, what you do

**"Where are we?"** Read the pwf block in `AGENTS.md` (run `pwf status` if it may be stale) and
answer in 3-5 plain lines: what moved, what's overdue, what to chase today (a nudge date reached or
a fallback passed), the next milestone. If it looks wrong, the memory is wrong: offer to fix it.

**"Here are the meeting notes" / "Update the project from the notes".**
1. Save the notes as `pwf/meetings/YYYY-MM-DD topic.md` (date first) if they aren't saved yet.
   Chat or email threads go to `pwf/chats/` the same way.
2. Run `pwf list --all` to see the open to-dos with their numbers.
3. From the notes: tick what's done (`pwf done 12`), add new work (`pwf add todo`), turn "we're
   waiting on..." into chases (`--ask`, `--nudge`, and `--fallback` + `--default` when there is a
   plan B), record each decision (`pwf add decision "..." --who "..." --source "pwf/meetings/<file>"`,
   with `--closes <n>` when it answers a to-do), and findings as notes.
4. Update the roadmap if a step moved: `pwf phase set A <phase> --stage built|progress --end ...`
   and `pwf ws set A --short "..."`.
5. Report the changes in a few lines and ask about anything the notes left unclear. Don't guess
   dates or owners.

**"Add a to-do / we're waiting on X / we decided Y / note that Z".** One `pwf add` command, with
the workstream (`--ws A`; check the keys in the block). Dates are `YYYY-MM-DD`. A due date only
when the person gives one.

**"What am I chasing?"** The block's Chasing section, next action first. After the person nudges
someone: `pwf edit <n> --nudge <next date>`.

**A new SQL file, script, table or dashboard.** Attach it to its workstream: `pwf ref add A <path |
project.dataset.table | url> --what "one line"`. `pwf ref scan` lists files nobody attached yet.

**"Update the roadmap" / "build the page".** Close done or outdated to-dos, check due dates and
phase stages, then `pwf build` and tell the person to open `index.html` (or `pwf`, then `o`).

**"Publish" / "share the roadmap".** `pwf sync` first if others may have changed the project, then
`pwf publish` (branch, push, opens the pull request page). The person merges it in the browser.

**"Jump into a project I don't know".** `pwf init`, then ask the person to drop past notes in
`pwf/meetings/` and documents in the folder. Read everything and propose workstreams, open to-dos,
decisions and references as a list; add them only once the person agrees.

## The words

- **Workstream**: a strand of work with a letter (A, B...), a stage (`built`, `progress`, `idle`)
  and a status line.
- **Phase**: a step of a workstream on the roadmap, with who does it, a stage and dates.
- **To-do**: work for the owner, with a `#number`. **Chase**: a to-do waiting on someone else.
- **Decision**: what was decided, by whom, where. **Note**: a finding.
- **Milestone**: a date to hit. **Reference**: a file, table, dashboard or link behind a workstream.
