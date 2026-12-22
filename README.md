# KDAI kit

**Everything you need to work with AI agents, set up the way I use it, on Windows, Mac or Linux. One install, then `kit update` keeps it current.**

It installs the tools (Claude Code, VS Code, Git, Python and more, all free), adds the rules I work by (short answers, plan before building, commit only when asked, no secrets in code) and a few skills, and checks for updates by itself once a day. It also comes with **pwf**, the project manager your agent keeps up to date (see below).

You sign in with your own Claude account. No API key needed.

**New here? Start with the [cheat sheet](#cheat-sheet).**

## Install

**The easy way: [windseeker5.github.io/kdai-kit](https://windseeker5.github.io/kdai-kit/)**, 3 steps for Windows, Mac or Linux.

Or open a terminal, paste one line, press Enter.

**Windows** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/windseeker5/kdai-kit/main/install.ps1 | iex
```

**Mac** (Terminal) and **Linux**:

```bash
curl -fsSL https://raw.githubusercontent.com/windseeker5/kdai-kit/main/install.sh | bash
```

It needs Git. The installer gets it for you on Windows and Mac (on a Mac, click "Install" in the window that pops up).

Then it shows a checklist of tools, already ticked: press Enter. On a Mac or Linux it installs Homebrew first, which asks for your computer password once. On Windows, some installers ask "allow changes?": say yes.

When it finishes, open a **new** terminal, type `claude`, and sign in with your Claude account.

## Cheat sheet

The few things to know. Keep this page open next to your terminal.

### Start your day

1. Open a terminal and start **herdr**: `herdr`
2. Get the latest kit: `kit update`
3. Go to your project:
   - **New project:** `kit new`. It asks a name and one sentence, makes the folder and puts you in it.
   - **Existing project:** `cd "$HOME/Documents/AI Projects/my-project"` (your project's folder name instead of `my-project`)
4. Start the agent in that folder: `claude`. To pick up your last conversation there: `claude --continue`

One project = one agent. Never two agents in the same project at the same time.

### herdr (use the mouse)

| To do this | Do this |
| --- | --- |
| Open a space for another project | Click **new**, then `cd` to the project and start `claude` |
| Switch project | Click it in the sidebar |
| See who needs you | **Yellow:** working. **Red:** waiting for you. **Green:** done |
| Leave herdr (your agents keep running) | Close the window. Type `herdr` to come back |
| See every key | `ctrl+b`, let go, then `?` |

### Claude Code: commands

Type `/` and the start of the word, then Enter.

| Command | What it does |
| --- | --- |
| `/clear` (or `/new`) | New task, empty memory. Do it between tasks |
| `/resume` | Go back to an earlier conversation |
| `/model` | Pick the model |
| `/effort` | How hard it thinks: low, medium, high... |
| `/context` | How full its memory is (the status bar shows it too) |
| `/compact` | Shrink a long conversation to keep going |
| `/rewind` | Undo: go back to before a change |
| `/btw` | Ask a quick side question without stopping it |
| `/skills` | List your skills |
| `/plugin` | Add or remove plugins |
| `/mcp` | See and unplug MCP connections (they cost tokens) |
| `/usage` | Your limits and what this session cost |
| `/help` | Everything else |

### Claude Code: keys

| Key | What it does |
| --- | --- |
| `Esc` | Stop it right now |
| `Esc` twice | Erase what you typed |
| `Shift+Tab` | Change mode, for example **plan mode**: it shows a plan before it touches anything |
| `\` then `Enter` | New line in your message |
| `@` | Point at a file: `@index.html` |
| `!` | Run a terminal command yourself: `!git status` |
| `Ctrl+V` | Paste a screenshot |
| `?` | Show all the keys |

### Use a skill

A skill is a recipe the agent follows. Two ways:

- **Say it:** "Use the impeccable skill to make this page look better."
- **Type it:** `/` then the skill's name, like `/impeccable`

`/skills` lists them. To add one: `kit skills add <name>`.

### Talk instead of typing (Handy)

Hold the key, speak, let go: the text appears where you type.

- **Windows:** `Ctrl+Space`
- **Mac:** `Option+Space`
- **Linux:** `Ctrl+Alt+Space`

### Something is wrong?

Run `kit doctor`. It checks everything and says what to fix.

## Training videos (French)

Short videos that show how to work with the kit. The voice is French, the tools and screens stay in English. They are on the [videos release](https://github.com/windseeker5/kdai-kit/releases/tag/videos), not in the code, so installing and updating the kit stays small.

| Episode | What you learn |
| --- | --- |
| [1 · Votre setup](https://github.com/windseeker5/kdai-kit/releases/download/videos/kdai-kit-episode-1.mp4) (1:43) | `kit update` every morning, `kit new`, start your agent inside the project folder, AGENTS.md, herdr |
| [2 · Parler à Claude Code](https://github.com/windseeker5/kdai-kit/releases/download/videos/kdai-kit-episode-2.mp4) (1:23) | one task = one session, talk with Handy, plan first, Playwright research, the impeccable skill, `/clear` and `/resume` |
| [3 · Brancher vos outils](https://github.com/windseeker5/kdai-kit/releases/download/videos/kdai-kit-episode-3.mp4) (1:20) | skill, then plugin, then MCP last (MCP costs tokens: `/context` shows it), `claude mcp add` for one project, unplug what you don't use in `/mcp` |

You can also watch them on the [install page](https://windseeker5.github.io/kdai-kit/#learn).

## Every day

You do nothing. Each time Claude Code starts, the kit checks once a day for a newer version of itself and applies it quietly. If you are offline it skips and tries tomorrow.

To update everything by hand (kit, tools, skills):

```
kit update
```

## Commands

| Command | What it does |
|---|---|
| `kit setup` | Install the tools and skills you tick, apply the kit. Run it again any time: it only adds what's missing; `--yes` takes the defaults |
| `kit new` | Start a project: asks a name and one sentence about it, makes a folder in `Documents/AI Projects` with its `AGENTS.md` (the project's rules) and git, then leaves you inside it: start `claude`, `omp` or `opencode` there |
| `kit update` | Latest kit, rules and skills, plus tool updates. Installs any tool the kit always needs that is missing (Node.js, Playwright CLI...) |
| `kit doctor` | Checks that everything works and says what to fix |
| `kit skills` | List skills. `kit skills add <name>` or `kit skills add owner/repo` adds one |
| `kit provider` | How Claude Code signs in: `claude` (your subscription, default) or `openrouter` (pay per use with an OpenRouter key) |
| `kit sync` | Re-apply rules and skills from the kit folder |

## What you get

**Tools** (all free; ticked ones are installed by default). Windows uses winget, Mac uses Homebrew, Linux uses Homebrew plus Flatpak for the apps.

| Group | Tool | What for |
|---|---|---|
| Core | Git, Bun, Node.js | version control; run the kit, omp, OpenCode and Playwright |
| Agents | Claude Code | the main agent, signs in with your Claude account |
| Agents | omp, OpenCode | two other agents (their own login: OpenRouter or an API key) |
| Agents | Playwright CLI | lets the agents drive a browser (always installed, with Node.js) |
| Projects | pwf | the project's memory: roadmap, to-dos, decisions, and a project page (see below) |
| Terminal | Nerd Font, herdr, lazygit | icons font, several agents side by side, git made friendly |
| Voice | Handy | hold a key, speak, the text appears (offline) |
| Editor | VS Code, MarkText | code editor; Markdown that reads like a document |
| Code | Python | runs the scripts the agents write |
| Not ticked | lazydocker, Go, Google Cloud CLI | for Docker, Go and Google Cloud users |

- **Rules** in `~/.claude/CLAUDE.md`, between `kdai-kit` markers. Write your own rules above or below the block: the kit never touches anything outside it. The rules are the files in [`rules/`](rules).
- **Skills** that come with the kit (in [`skills/`](skills)): `ship` (commit, push, open a pull request), and `pwf` when pwf is installed.
- **Optional skills** (in [`catalog.json`](catalog.json)): `impeccable` (design quality for web and app screens). Playwright CLI adds its own skill.
- omp and OpenCode, when installed, get the same rules and skills as Claude Code.
- **A status bar** at the bottom of Claude Code and omp (Nerd Font icons): project, git branch, model and effort, how full the context is, your 5-hour and 7-day usage limits, cost and time. If you already set up your own status bar, the kit keeps yours.

Your own files are safe: a skill with the same name as one of ours is kept as `<name>.backup-<time>`, and the first time the kit edits `~/.claude/settings.json` it saves a copy next to it as `settings.json.before-kdai`.

## pwf: manage a project with your agent

pwf keeps one project's roadmap, to-dos, decisions and notes inside the project folder, and turns them into a page you open in the browser. You don't learn its commands: you talk to your agent ("here are the meeting notes", "add a to-do", "where are we?") and the `pwf` skill tells it what to run.

```
cd my-project
pwf init        # once, in any project folder
pwf             # the project screen in the terminal (o opens the page)
```

How it works, with pictures: [pwf/GUIDE.md](pwf/GUIDE.md). Its code lives in [`pwf/`](pwf); every change there is built for Windows, Mac and Linux by [the pwf workflow](.github/workflows/pwf.yml) and published on the [`pwf` release](https://github.com/windseeker5/kdai-kit/releases/tag/pwf), where `kit setup` and `kit update` get it.

## OpenRouter instead of a subscription

```
kit provider openrouter     # asks for your key, then /logout once inside Claude Code
kit provider claude         # back to your Claude account
```

The key is saved in your own `~/.claude/settings.json`, never in this repo.

## Where things go

| What | Where |
|---|---|
| The kit | `~/.kdai-kit` |
| Your choices and the last update check | `~/.kdai/state.json` |
| The `kit` and `pwf` commands | `~/.kdai/bin` (added to your PATH) |
| Rules | `~/.claude/CLAUDE.md` |
| Skills | `~/.claude/skills/` (and `~/.agents/skills/` for omp and OpenCode) |
| The daily hook | `SessionStart` in `~/.claude/settings.json` |

## Troubleshooting

- `kit` not found: open a new terminal. Still not found: run the installer again.
- The Claude Code installer warns that a folder "is not in your PATH": ignore it, the kit adds that folder right after. If `claude` is still not found in a new terminal, run `kit update`: it puts every installed tool back on the PATH.
- `kit update` says it could not update: you changed files inside `~/.kdai-kit`. Undo them (`git -C ~/.kdai-kit status`) and try again.
- Anything else: `kit doctor`.
