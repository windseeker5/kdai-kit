# pwf: the simple guide

The short version of the [full reference](docs/REFERENCE.md). Read this when you're busy, juggling several
projects, and want to know what to do.

## The one idea

**Each project has one folder, and everything about the project goes in that folder, in the same
place every time.**

The AI assistant only knows what's in the folder. If a decision lives only in your head, a chat or
an email, the assistant doesn't know it and gets it wrong. Put it in the folder and it works.

## The structure

Every project folder looks like this. Don't invent your own places.

![The project folder: where everything goes](docs/img/guide-structure.svg)

## Where does it go?

| I have... | It goes... | How |
|---|---|---|
| Meeting notes or a transcript | `pwf\meetings\` | Save as `2026-10-27 topic.md` (date first) |
| A chat or email thread | `pwf\chats\` | Save as `2026-10-27 who and what.md` (date first) |
| A finding | a **note** | Tell the assistant, or `pwf add note "..." --ws A` |
| A decision | a **decision** | `pwf add decision "..." --ws A --who "channels lead" --source "Nov 25 touchpoint"` |
| Something I must do | a **to-do** | `pwf add todo "..." --ws A --due 2026-11-05` |
| Something I'm waiting on from someone | a **chase** (a to-do with `--ask`) | `pwf add todo "..." --ws A --ask "channels team" --nudge 2026-11-04 --fallback 2026-11-07 --default "..."` |
| A date to hit | a **milestone** | `pwf add milestone "..." --ws A --date 2026-11-10` |
| A SQL file, script or document | your own folder, then a **reference** | `pwf ref add A sql\rate.sql --what "the rate"` |
| A table, dashboard or link | a **reference** | `pwf ref add A project.dataset.table --what "..."` |
| How a workstream works (method, caveats) | `pwf\pages\A.md` | Plain text; then `pwf build` |
| A password or key | `.env` | Never anywhere else |

You don't have to type the commands. Tell the assistant in plain English ("add a to-do for the
channels team to confirm the window") and it runs them.

## The habits that make it work

**1. After every meeting, put the notes in `pwf\meetings\`.** This is the most important habit.
Then open the assistant in the project folder and say:

> Update the project from the notes.

![After a meeting: what to do](docs/img/guide-after-meeting.svg)

The assistant reads the notes, ticks off what's done, adds the new to-dos and the decisions, and
shows you what it changed. Meeting notes stay on your machine (they may quote people), so anything
that matters must end up as a note or a to-do. That's what goes into the memory and onto the page.

You can also do this from the page: open `index.html`, click **Add** (on the Overview or the
**Meetings & chats** tab), choose **Meeting notes** or **Chat**, paste the text (or drop the
`.md`, `.txt` or `.vtt` file) and save. The first time, the browser asks for a folder: pick the
project's `pwf\` folder (the page shows the full path). The Meetings & chats tab lists your past
notes and chats and opens them. Teammates don't see them: their copy of the page says they stay on
your machine.

**2. One project, one folder, one session.** Always start the assistant inside the project's
folder. Never work on project B from project A's folder: the assistant reads the wrong memory.

**3. Start every session with "where are we?"** The assistant reads the memory and answers in a few
lines. If the answer is wrong, the memory is wrong: fix it now.

**4. Record decisions when they happen.** "We decided same-day visits count" is a note today. In
three weeks nobody will remember why.

**5. Attach every file you create.** A new SQL file, table or dashboard gets a reference, so the
next person (or the assistant) can find it. `pwf ref scan` lists files you haven't attached yet.

**6. Publish when the team should see it.** Say "publish" (or run `pwf publish`), then merge the
pull request in the browser.

## Everyday use

![Everyday use: what you say, what happens](docs/img/guide-use-cases.svg)

## Juggling several projects

- Each project lives in its own folder under your DEV folder. `pwf new "Name"` creates one with the
  full structure.
- To switch project, close the session and open a new one in the other folder.
- To see one project at a glance: run `pwf` in its folder (the terminal screen, press `o` for the
  page) or open its `index.html`. Press **Ctrl+K** on the page to search everything in it: to-dos,
  notes, tables, page text and your meeting notes and chats.
- Coming back after two weeks? Open the session and say "where are we?". That's what the memory is
  for.

## Jumping into a project you don't know

1. Go into its folder and run `pwf init` (it adds the structure and touches nothing else).
2. Collect what exists: past meeting notes into `pwf\meetings\`, documents and SQL into the folder.
   Ask the previous owner for their notes.
3. Ask the assistant: "read everything in this folder and draft the workstreams, open to-dos,
   decisions and references". Check its draft; it only knows what you gave it.
4. From then on, follow the habits above.

## The commands you'll actually use

```powershell
pwf                      # the terminal screen (q to quit, o to open the page, ? for keys)
pwf list                 # open to-dos with their #numbers
pwf done 12              # tick to-do #12
pwf add todo "..." --ws A
pwf add note "..." --ws A
pwf ref add A <file|table|link> --what "one line"
pwf sync                 # get the latest from GitHub
pwf publish              # share: branch, push, pull request page
```

Everything else: `pwf --help` or the [full reference](docs/REFERENCE.md).
