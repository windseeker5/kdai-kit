//! pwf (project workflow): a project's workstreams, to-dos, notes and milestones, kept in
//! `pwf/pwf.json`, for the owner, the team (HTML page) and the AI assistant (AGENTS.md block).

mod agents;
mod git;
mod model;
mod page;
mod phase;
mod refs;
mod scaffold;
mod tui;
mod ws;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::Map;

use model::{day, parse_day, today, Item, Journal, Kind, Ref, RefKind};

#[derive(Parser)]
#[command(name = "pwf", version, about = "Project workflow: a project's roadmap, to-dos and notes, for you, your team and your AI assistant")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new project folder with the full pwf structure
    New {
        /// Project name (also the folder name)
        name: Option<String>,
        #[command(flatten)]
        about: About,
        /// Parent folder (default: the kit's projects folder, else the current folder)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Add pwf to the current folder (in a pwf project: add what's missing, such as new folders)
    Init {
        /// Project name (default: the folder name)
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        about: About,
    },
    /// List items with their ids (default: open to-dos)
    List {
        /// Only this workstream
        #[arg(long)]
        ws: Option<String>,
        /// Include done to-dos, notes and milestones
        #[arg(long)]
        all: bool,
        /// Only this kind
        #[arg(long, value_enum)]
        kind: Option<KindArg>,
    },
    /// Add a to-do, note, milestone or decision
    Add {
        #[arg(value_enum)]
        kind: KindArg,
        text: String,
        /// Workstream key(s), e.g. A or A,B (milestones may use ALL)
        #[arg(long, value_delimiter = ',', required = true)]
        ws: Vec<String>,
        /// Who wrote a note or took a decision (to-dos are all yours: use --ask for a chase)
        #[arg(long)]
        who: Option<String>,
        /// Due date of a to-do, YYYY-MM-DD
        #[arg(long)]
        due: Option<String>,
        /// Date of a note or decision (default today) or milestone (required), YYYY-MM-DD
        #[arg(long)]
        date: Option<String>,
        /// The milestone date is approximate
        #[arg(long)]
        approx: bool,
        /// Last day of a milestone that is a window (an embargo): a red band on the roadmap, YYYY-MM-DD
        #[arg(long)]
        until: Option<String>,
        #[command(flatten)]
        chase: ChaseArgs,
        #[command(flatten)]
        decision: DecisionArgs,
    },
    /// Mark a to-do done
    Done {
        /// To-do number (12 or #12) or id
        id: String,
        /// Done date, YYYY-MM-DD (default today)
        #[arg(long)]
        on: Option<String>,
    },
    /// Reopen a done to-do
    Undo {
        /// To-do number (12 or #12) or id
        id: String,
    },
    /// Delete an item
    Rm {
        /// To-do number (12 or #12) or item id
        id: String,
    },
    /// Change an item
    Edit {
        /// To-do number (12 or #12) or item id
        id: String,
        #[arg(long)]
        text: Option<String>,
        /// Who wrote a note or took a decision
        #[arg(long)]
        who: Option<String>,
        #[arg(long, conflicts_with = "no_due")]
        due: Option<String>,
        /// Remove the due date
        #[arg(long)]
        no_due: bool,
        #[arg(long)]
        date: Option<String>,
        /// Last day of a milestone window (an embargo), YYYY-MM-DD
        #[arg(long, conflicts_with = "no_until")]
        until: Option<String>,
        /// The milestone is a single day again
        #[arg(long)]
        no_until: bool,
        #[arg(long, value_delimiter = ',')]
        ws: Option<Vec<String>>,
        #[command(flatten)]
        chase: ChaseArgs,
        /// No longer a chase: the to-do is work you do yourself (clears asked, nudge, fallback)
        #[arg(long, conflicts_with_all = ["ask", "asked", "nudge", "fallback", "default"])]
        no_ask: bool,
        /// Remove the next nudge date
        #[arg(long, conflicts_with = "nudge")]
        no_nudge: bool,
        /// Remove the fallback date and default
        #[arg(long, conflicts_with_all = ["fallback", "default"])]
        no_fallback: bool,
        /// Holds up no roadmap step any more
        #[arg(long, conflicts_with = "blocks")]
        no_blocks: bool,
        #[command(flatten)]
        decision: DecisionArgs,
        /// The decision was taken on its merits, not by default
        #[arg(long, conflicts_with = "by_default")]
        not_by_default: bool,
    },
    /// Change the project's name, goal (the line under the title), owner, launch milestone or where it is published
    Project {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        goal: Option<String>,
        /// Whose project this is: every to-do is theirs
        #[arg(long)]
        owner: Option<String>,
        /// The launch milestone (its id, see `pwf list --all --kind milestone`): its date is at the top of Home ("" clears it)
        #[arg(long)]
        launch: Option<String>,
        /// Where "Full definition" on Home points: a page anchor like #reference, or a URL ("" clears it)
        #[arg(long)]
        definition: Option<String>,
    },
    /// Add or change workstreams
    Ws {
        #[command(subcommand)]
        cmd: WsCmd,
    },
    /// Add, change, remove or list a workstream's phases (each with an owner, stage and dates)
    Phase {
        #[command(subcommand)]
        cmd: PhaseCmd,
    },
    /// List references (files, tables, dashboards, links) by workstream
    Refs {
        /// Only this workstream
        ws: Option<String>,
    },
    /// Attach, change, check or find references
    Ref {
        #[command(subcommand)]
        cmd: RefCmd,
    },
    /// Print the agent block (what the assistant reads in AGENTS.md)
    Status,
    /// Rewrite the AGENTS.md block and the index.html page from pwf.json
    Build,
    /// Get the latest from GitHub (merges pwf.json item by item), then rebuild
    Sync,
    /// Commit the pwf files on an update branch, push it and open the pull request page
    Publish,
}

#[derive(Subcommand)]
enum RefCmd {
    /// Attach a file, folder, table, dashboard or link to one or more workstreams
    Add {
        /// Workstream key(s), e.g. D or A,B
        ws: String,
        /// File or folder path, table id (project.dataset.table) or URL
        target: String,
        /// One line: what it is or does
        #[arg(long)]
        what: String,
        /// Guessed from the target when left out
        #[arg(long, value_enum)]
        kind: Option<RefKind>,
    },
    /// Change a reference
    Edit {
        id: String,
        #[arg(long, value_delimiter = ',')]
        ws: Option<Vec<String>>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        what: Option<String>,
        #[arg(long, value_enum)]
        kind: Option<RefKind>,
    },
    /// Remove a reference (the file itself is not touched)
    Rm { id: String },
    /// Same as `pwf refs`
    List { ws: Option<String> },
    /// List file references whose file was moved or deleted
    Check,
    /// List SQL, scripts and documents not attached to any workstream
    Scan,
}

#[derive(clap::Args)]
struct About {
    /// One-line goal
    #[arg(long)]
    goal: Option<String>,
    /// Owner's name as written on to-dos (default: first name from the kit profile or git)
    #[arg(long)]
    owner: Option<String>,
    /// First workstream titles (repeat --ws)
    #[arg(long = "ws")]
    workstreams: Vec<String>,
}

#[derive(Subcommand)]
enum WsCmd {
    /// Add a workstream
    Add {
        title: String,
        #[command(flatten)]
        f: WsFields,
    },
    /// Change a workstream's title, anchor, stage or status
    Set {
        key: String,
        #[arg(long)]
        title: Option<String>,
        /// Page anchor (the #link), lower-case letters, digits and dashes
        #[arg(long)]
        anchor: Option<String>,
        #[command(flatten)]
        f: WsFields,
    },
    /// Remove a workstream that no item or reference uses any more (its page file is left alone)
    Rm { key: String },
    /// Put the workstreams in a new order, e.g. A,C,B (list every key once)
    Order {
        /// Every workstream key, comma-separated, in the new order
        keys: String,
        /// Then rename them A, B, C... in that order; to-dos, notes, references and pages/<key>.md follow
        /// (text that names a workstream by its letter is not rewritten)
        #[arg(long)]
        relabel: bool,
    },
}

#[derive(Subcommand)]
enum PhaseCmd {
    /// Add a phase at the end of a workstream's phases
    Add {
        /// Workstream key, e.g. A
        ws: String,
        /// Phase name, e.g. Dataset
        name: String,
        /// Who owns it (default: the project owner)
        #[arg(long)]
        who: Option<String>,
        /// built, progress or idle (default idle)
        #[arg(long)]
        stage: Option<String>,
        /// Start date, YYYY-MM-DD
        #[arg(long)]
        start: Option<String>,
        /// End date (planned or actual), YYYY-MM-DD
        #[arg(long)]
        end: Option<String>,
        /// The end date is approximate
        #[arg(long)]
        approx: bool,
        /// To-do numbers this phase covers, comma-separated, e.g. 12,15 or #12,#15
        #[arg(long)]
        todos: Option<String>,
        /// Phases that must finish first (numbers or names, comma-separated; KEY:phase for another workstream's); drawn as arrows
        #[arg(long)]
        after: Option<String>,
    },
    /// Change a phase
    Set {
        ws: String,
        /// Phase number (from 1, see `pwf phase list`) or name
        phase: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        who: Option<String>,
        /// built, progress or idle
        #[arg(long)]
        stage: Option<String>,
        #[arg(long, conflicts_with = "no_start")]
        start: Option<String>,
        #[arg(long, conflicts_with = "no_end")]
        end: Option<String>,
        /// The end date is approximate
        #[arg(long, conflicts_with = "exact")]
        approx: bool,
        /// The end date is exact
        #[arg(long)]
        exact: bool,
        /// Remove the start date
        #[arg(long)]
        no_start: bool,
        /// Remove the end date
        #[arg(long, conflicts_with = "approx")]
        no_end: bool,
        /// To-do numbers this phase covers, comma-separated (replaces the list; "" clears it)
        #[arg(long)]
        todos: Option<String>,
        /// Phases that must finish first (KEY:phase for another workstream's; replaces the list; "" clears it)
        #[arg(long)]
        after: Option<String>,
    },
    /// Remove a phase
    Rm {
        ws: String,
        /// Phase number (from 1) or name
        phase: String,
    },
    /// List the phases with their numbers, by workstream
    List { ws: Option<String> },
}

#[derive(clap::Args)]
struct WsFields {
    /// built, progress or idle (a workstream with phases takes its stage from them)
    #[arg(long)]
    stage: Option<String>,
    /// Who owns the workstream (shown on its roadmap row)
    #[arg(long)]
    owner: Option<String>,
    /// Short status for the roadmap row
    #[arg(long)]
    short: Option<String>,
    /// Full status line
    #[arg(long)]
    status: Option<String>,
}

/// A to-do you chase from someone else, and the roadmap steps a to-do holds up.
#[derive(clap::Args, Default)]
struct ChaseArgs {
    /// Who you are waiting on (a person or a team): makes the to-do a chase
    #[arg(long)]
    ask: Option<String>,
    /// The day you asked, YYYY-MM-DD (a new chase defaults to today)
    #[arg(long)]
    asked: Option<String>,
    /// The day to nudge them next, YYYY-MM-DD
    #[arg(long)]
    nudge: Option<String>,
    /// The day after which you go ahead with --default if nobody answered, YYYY-MM-DD
    #[arg(long)]
    fallback: Option<String>,
    /// What you do once the fallback day has passed
    #[arg(long)]
    default: Option<String>,
    /// Roadmap steps it holds up, as KEY:phase (name or number), e.g. A:Sign-off,E:4 (edit replaces the list)
    #[arg(long, value_delimiter = ',')]
    blocks: Option<Vec<String>>,
}

impl ChaseArgs {
    fn any(&self) -> bool {
        self.ask.is_some() || self.asked.is_some() || self.nudge.is_some() || self.fallback.is_some() || self.default.is_some()
    }
}

#[derive(clap::Args, Default)]
struct DecisionArgs {
    /// Where a decision was taken: a meeting or chat file, an email, "Nov 25 touchpoint"
    #[arg(long)]
    source: Option<String>,
    /// The to-do this decision answers (#7); adding the decision marks it done
    #[arg(long)]
    closes: Option<String>,
    /// Nobody answered by the fallback day, so this is the default
    #[arg(long)]
    by_default: bool,
}

impl DecisionArgs {
    fn any(&self) -> bool {
        self.source.is_some() || self.closes.is_some() || self.by_default
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Todo,
    Note,
    Milestone,
    Decision,
}

impl From<KindArg> for Kind {
    fn from(k: KindArg) -> Kind {
        match k {
            KindArg::Todo => Kind::Todo,
            KindArg::Note => Kind::Note,
            KindArg::Milestone => Kind::Milestone,
            KindArg::Decision => Kind::Decision,
        }
    }
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("pwf: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let cwd = std::env::current_dir()?;
    match cli.cmd {
        Some(Cmd::New { name, about, dir }) => {
            let root = scaffold::new(answers(name, about), dir)?;
            println!("Created {}", root.display());
            println!("Next: cd \"{}\", then `pwf` to open the screen (or `pwf add todo ...`).", root.display());
        }
        Some(Cmd::Init { name, about }) => {
            println!("{}", scaffold::init(answers(name, about))?);
        }
        Some(Cmd::List { ws, all, kind }) => {
            let root = model::find_root(&cwd)?;
            list(&model::load(&root)?, ws.as_deref(), all, kind.map(Kind::from));
        }
        Some(Cmd::Refs { ws }) | Some(Cmd::Ref { cmd: RefCmd::List { ws } }) => {
            let root = model::find_root(&cwd)?;
            refs::print_list(&root, &model::load(&root)?, ws.as_deref())?;
        }
        Some(Cmd::Phase { cmd: PhaseCmd::List { ws } }) => {
            let root = model::find_root(&cwd)?;
            phase::print_list(&model::load(&root)?, ws.as_deref())?;
        }
        Some(Cmd::Ref { cmd: RefCmd::Check }) => {
            let root = model::find_root(&cwd)?;
            let j = model::load(&root)?;
            let gone: Vec<&Ref> = j.refs.iter().filter(|r| refs::missing(&root, r)).collect();
            if !gone.is_empty() {
                let lines: Vec<String> = gone.iter().map(|r| format!("  {}  {}  ({})", r.id, r.target, r.sec.join(","))).collect();
                bail!("{} references point at files that are gone:\n{}\nFix with `pwf ref edit <id> --target <new path>` or `pwf ref rm <id>`.", gone.len(), lines.join("\n"));
            }
            println!("All {} file references found.", j.refs.iter().filter(|r| r.kind.is_file()).count());
        }
        Some(Cmd::Ref { cmd: RefCmd::Scan }) => {
            let root = model::find_root(&cwd)?;
            refs::print_scan(&root, &model::load(&root)?);
        }
        None if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => match model::find_root(&cwd) {
            Ok(root) => tui::run(root)?,
            Err(_) => tui::welcome()?,
        },
        Some(Cmd::Status) | None => {
            let root = model::find_root(&cwd)?;
            print!("{}", agents::block(&model::load(&root)?, today()));
        }
        Some(Cmd::Sync) => println!("{}", git::sync(&model::find_root(&cwd)?)?),
        Some(Cmd::Publish) => {
            let (msg, url) = git::publish(&model::find_root(&cwd)?)?;
            println!("{msg}");
            if !url.is_empty() {
                println!("{url}");
                git::open(&url)?;
            }
        }
        Some(Cmd::Build) => {
            let root = model::find_root(&cwd)?;
            let j = model::load(&root)?;
            agents::write(&root, &j, today())?;
            page::write(&root, &j, today())?;
            println!("AGENTS.md block and {} rewritten", page::OUT);
        }
        Some(cmd) => {
            let root = model::find_root(&cwd)?;
            let (msg, warning) = apply(&root, &cwd, cmd)?;
            if let Some(w) = warning {
                eprintln!("warning: {w}");
            }
            println!("{msg}");
        }
    }
    Ok(())
}

/// Load, change, save, then rewrite the agent block and the page. Returns the message and, when
/// the page couldn't be written, why (the change itself is saved).
fn apply(root: &Path, cwd: &Path, cmd: Cmd) -> Result<(String, Option<String>)> {
    let mut j = model::load(root)?;
    let msg = change(root, cwd, &mut j, cmd)?;
    model::save(root, &j)?;
    agents::write(root, &j, today())?;
    let warning = page::write(root, &j, today()).err().map(|e| format!("page not updated: {e:#}"));
    Ok((msg, warning))
}

fn answers(name: Option<String>, a: About) -> scaffold::Answers {
    scaffold::Answers { name, goal: a.goal, owner: a.owner, workstreams: a.workstreams }
}

/// Apply one change to the journal; returns what to print. The caller saves.
fn change(root: &Path, cwd: &Path, j: &mut Journal, cmd: Cmd) -> Result<String> {
    let t = today();
    Ok(match cmd {
        Cmd::Add { kind, text, ws, who, due, date, approx, until, chase, decision } => {
            let kind = Kind::from(kind);
            check_ws(j, &ws, kind)?;
            let due = check_day("due", due)?;
            let date = check_day("date", date)?;
            let until = check_day("until", until)?;
            if kind != Kind::Todo && due.is_some() {
                bail!("--due is for to-dos; a {} takes --date", kind.word());
            }
            if kind == Kind::Todo && date.is_some() {
                bail!("a to-do takes --due, not --date");
            }
            if approx && kind != Kind::Milestone {
                bail!("--approx is for milestones");
            }
            if until.is_some() && kind != Kind::Milestone {
                bail!("--until is for milestones");
            }
            if kind == Kind::Todo && who.is_some() {
                bail!("every to-do is yours; to wait on someone, use --ask {}", who.unwrap_or_default());
            }
            if kind == Kind::Milestone && who.is_some() {
                bail!("--who is for notes and decisions");
            }
            if kind != Kind::Todo && (chase.any() || chase.blocks.is_some()) {
                bail!("--ask, --asked, --nudge, --fallback, --default and --blocks are for to-dos");
            }
            if kind != Kind::Decision && decision.any() {
                bail!("--source, --closes and --by-default are for decisions");
            }
            if chase.ask.is_none() && chase.any() {
                bail!("--asked, --nudge, --fallback and --default need --ask (who you are waiting on)");
            }
            if chase.fallback.is_some() != chase.default.is_some() {
                bail!("--fallback and --default go together: the day, and what you do then");
            }
            let closes = decision.closes.as_deref().map(|c| closes_num(j, c)).transpose()?;
            let blocks = chase.blocks.as_deref().map(|b| block_refs(j, b)).transpose()?.unwrap_or_default();
            let id = j.new_id(kind.prefix());
            let num = (kind == Kind::Todo).then(|| j.next_num());
            let mut it = Item::new(id.clone(), kind, ws, text);
            it.num = num;
            it.date = match kind {
                Kind::Todo => None,
                Kind::Note | Kind::Decision => Some(date.unwrap_or_else(|| day(t))),
                Kind::Milestone => Some(date.ok_or_else(|| anyhow::anyhow!("a milestone needs --date YYYY-MM-DD"))?),
            };
            it.approx = approx.then_some(true);
            it.until = until;
            it.who = who;
            it.due = due;
            it.created = (kind == Kind::Todo).then(|| day(t));
            if chase.ask.is_some() {
                it.asked = Some(check_day("asked", chase.asked)?.unwrap_or_else(|| day(t)));
            }
            it.ask = chase.ask;
            it.nudge = check_day("nudge", chase.nudge)?;
            it.fallback = check_day("fallback", chase.fallback)?;
            it.default = chase.default;
            it.blocks = blocks;
            it.source = decision.source;
            it.by_default = decision.by_default;
            it.closes = closes;
            let closed = closes.map(|n| close_todo(j, n, t)).unwrap_or_default();
            j.items.push(it);
            match num {
                Some(n) => format!("added {} #{n} ({id})", kind.word()),
                None => format!("added {} {id}{closed}", kind.word()),
            }
        }
        Cmd::Done { id, on } => {
            let on = check_day("on", on)?.unwrap_or_else(|| day(t));
            let it = todo_mut(j, &id)?;
            if let Some(d) = &it.done_on {
                bail!("{id} is already done ({d})");
            }
            it.done_on = Some(on.clone());
            let (num, msg) = (it.num, format!("done: {}{}", it.num_tag(), it.text));
            let steps = num.map(|n| phase::follow_todo(j, n, &on)).unwrap_or_default();
            format!("{msg}{steps}")
        }
        Cmd::Undo { id } => {
            let it = todo_mut(j, &id)?;
            if it.done_on.take().is_none() {
                bail!("{id} is not done");
            }
            let (num, msg) = (it.num, format!("reopened: {}{}", it.num_tag(), it.text));
            let steps = num.map(|n| phase::follow_todo(j, n, &day(t))).unwrap_or_default();
            format!("{msg}{steps}")
        }
        Cmd::Rm { id } => {
            let real = j.resolve(&id)?;
            let i = j.items.iter().position(|it| it.id == real).expect("resolved above");
            let it = j.items.remove(i);
            let label = it.num.map_or(it.id.clone(), |n| format!("#{n} ({})", it.id));
            format!("deleted {} {label}: {}", it.kind.word(), it.text)
        }
        Cmd::Edit { id, text, who, due, no_due, date, until, no_until, ws, chase, no_ask, no_nudge, no_fallback, no_blocks, decision, not_by_default } => {
            let id = j.resolve(&id)?;
            let due = check_day("due", due)?;
            let date = check_day("date", date)?;
            let until = check_day("until", until)?;
            let kind = j.item_mut(&id)?.kind;
            if let Some(ws) = &ws {
                check_ws(j, ws, kind)?;
            }
            if (due.is_some() || no_due) && kind != Kind::Todo {
                bail!("only to-dos have a due date");
            }
            if (until.is_some() || no_until) && kind != Kind::Milestone {
                bail!("only milestones have --until");
            }
            if date.is_some() && kind == Kind::Todo {
                bail!("a to-do has no date; use --due");
            }
            if who.is_some() && !matches!(kind, Kind::Note | Kind::Decision) {
                bail!("--who is for notes and decisions; to wait on someone, use --ask");
            }
            if kind != Kind::Todo && (chase.any() || chase.blocks.is_some() || no_ask || no_nudge || no_fallback || no_blocks) {
                bail!("only to-dos are chased or hold up roadmap steps");
            }
            if kind != Kind::Decision && (decision.any() || not_by_default) {
                bail!("--source, --closes and --by-default are for decisions");
            }
            let closes = decision.closes.as_deref().map(|c| closes_num(j, c)).transpose()?;
            let blocks = chase.blocks.as_deref().map(|b| block_refs(j, b)).transpose()?;
            let it = j.item_mut(&id)?;
            let before = it.clone();
            if let Some(v) = text { it.text = v; }
            if let Some(v) = who { it.who = Some(v); }
            if let Some(v) = due { it.due = Some(v); }
            if no_due { it.due = None; }
            if let Some(v) = date { it.date = Some(v); }
            if let Some(v) = until { it.until = Some(v); }
            if no_until { it.until = None; }
            if let Some(v) = ws { it.sec = v; }
            if chase.ask.is_some() && it.asked.is_none() && chase.asked.is_none() {
                it.asked = Some(day(t));
            }
            if let Some(v) = chase.ask { it.ask = Some(v); }
            if let Some(v) = check_day("asked", chase.asked)? { it.asked = Some(v); }
            if let Some(v) = check_day("nudge", chase.nudge)? { it.nudge = Some(v); }
            if let Some(v) = check_day("fallback", chase.fallback)? { it.fallback = Some(v); }
            if let Some(v) = chase.default { it.default = Some(v); }
            if no_ask {
                (it.ask, it.asked, it.nudge, it.fallback, it.default) = (None, None, None, None, None);
            }
            if no_nudge { it.nudge = None; }
            if no_fallback { (it.fallback, it.default) = (None, None); }
            if let Some(v) = blocks { it.blocks = v; }
            if no_blocks { it.blocks.clear(); }
            if let Some(v) = decision.source { it.source = Some(v); }
            if let Some(v) = closes { it.closes = Some(v); }
            if decision.by_default { it.by_default = true; }
            if not_by_default { it.by_default = false; }
            if it.ask.is_none() && (it.asked.is_some() || it.nudge.is_some() || it.fallback.is_some()) {
                bail!("a to-do needs --ask (who you are waiting on) before it has asked, nudge or fallback dates");
            }
            if it.fallback.is_some() != it.default.is_some() {
                bail!("--fallback and --default go together: the day, and what you do then");
            }
            if serde_json::to_string(&*it)? == serde_json::to_string(&before)? {
                bail!("nothing to change (see pwf edit --help)");
            }
            let newly_closes = closes.filter(|n| before.closes != Some(*n));
            let closed = newly_closes.map(|n| close_todo(j, n, t)).unwrap_or_default();
            format!("changed {id}{closed}")
        }
        Cmd::Ws { cmd: WsCmd::Add { title, f } } => {
            let key = ws::add(root, j, &title, ws_fields(None, None, f))?;
            format!("added workstream {key}: {title} (detail page pwf/pages/{key}.md)")
        }
        Cmd::Ws { cmd: WsCmd::Set { key, title, anchor, f } } => {
            ws::set(j, &key, ws_fields(title, anchor, f))?;
            format!("changed workstream {key}")
        }
        Cmd::Ws { cmd: WsCmd::Rm { key } } => {
            ws::rm(j, &key)?;
            format!("removed workstream {key} (pwf/pages/{key}.md is left alone; delete it if it is no longer needed)")
        }
        Cmd::Ws { cmd: WsCmd::Order { keys, relabel } } => {
            let keys: Vec<String> = keys.split(',').map(|k| k.trim().to_uppercase()).filter(|k| !k.is_empty()).collect();
            let moved = ws::order(root, j, &keys, relabel)?;
            let order = j.sections.iter().map(|(k, s)| format!("{k} {}", s.title)).collect::<Vec<_>>().join(", ");
            if moved.is_empty() {
                format!("workstreams now in this order: {order}")
            } else {
                let renamed = moved.iter().map(|(a, b)| format!("{a} -> {b}")).collect::<Vec<_>>().join(", ");
                format!("renamed {renamed}; workstreams now: {order}. Check any text that names a workstream by its letter")
            }
        }
        Cmd::Project { name, goal, owner, launch, definition } => {
            if [&name, &goal, &owner, &launch, &definition].iter().all(|v| v.is_none()) {
                bail!("nothing to change: give --name, --goal, --owner, --launch or --definition");
            }
            if let Some(v) = launch.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                let id = j.resolve(v)?;
                if !j.items.iter().any(|it| it.id == id && it.kind == Kind::Milestone) {
                    bail!("{v} is not a milestone (see `pwf list --all --kind milestone`)");
                }
                j.project.launch = Some(id);
            } else if launch.is_some() {
                j.project.launch = None;
            }
            let p = &mut j.project;
            let set = |v: Option<String>, to: &mut Option<String>| {
                if let Some(v) = v {
                    *to = Some(v.trim().to_string()).filter(|v| !v.is_empty());
                }
            };
            set(definition, &mut p.definition);
            if let Some(v) = name {
                if v.trim().is_empty() {
                    bail!("the project needs a name");
                }
                p.name = v.trim().into();
            }
            if let Some(v) = goal { p.goal = v.trim().into(); }
            if let Some(v) = owner {
                if v.trim().is_empty() {
                    bail!("the project needs an owner");
                }
                p.owner = v.trim().into();
            }
            "changed the project".into()
        }
        Cmd::Phase { cmd: PhaseCmd::Add { ws, name, who, stage, start, end, approx, todos, after } } => {
            let (start, end) = (check_day("start", start)?, check_day("end", end)?);
            let who = who.unwrap_or_else(|| j.project.owner.clone());
            let todos = todos.as_deref().map(parse_todos).transpose()?.unwrap_or_default();
            let mut ph = phase::new(&name, who, stage, start, end, approx, todos);
            ph.after = after.as_deref().map(split_list).unwrap_or_default();
            phase::add(j, &ws, ph)?
        }
        Cmd::Phase { cmd: PhaseCmd::Set { ws, phase, name, who, stage, start, end, approx, exact, no_start, no_end, todos, after } } => {
            let (start, end) = (check_day("start", start)?, check_day("end", end)?);
            let approx = if approx { Some(true) } else if exact { Some(false) } else { None };
            let todos = todos.as_deref().map(parse_todos).transpose()?;
            let after = after.as_deref().map(split_list);
            phase::set(j, &ws, &phase, phase::Change { name, who, stage, start, end, approx, no_start, no_end, todos, after })?
        }
        Cmd::Phase { cmd: PhaseCmd::Rm { ws, phase } } => phase::rm(j, &ws, &phase)?,
        Cmd::Ref { cmd: RefCmd::Add { ws, target, what, kind } } => {
            let ws: Vec<String> = ws.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            check_ws(j, &ws, Kind::Todo)?;
            let kind = match kind.or_else(|| refs::guess(&target)) {
                Some(k) => k,
                None if [cwd.join(&target), root.join(&target)].iter().any(|p| p.is_dir()) => RefKind::Doc,
                None => bail!("can't tell what {target} is: give --kind sql|script|doc|table|dashboard|link"),
            };
            let target = ref_target(root, cwd, kind, &target)?;
            if let Some(r) = j.refs.iter().find(|r| r.target == target) {
                bail!("{target} is already attached as {} ({}); to add workstreams: pwf ref edit {} --ws ...", r.id, r.sec.join(","), r.id);
            }
            let id = j.new_id('r');
            j.refs.push(Ref { id: id.clone(), sec: ws, kind, target: target.clone(), what, extra: Map::new() });
            format!("attached {} {target} as {id}", kind.word())
        }
        Cmd::Ref { cmd: RefCmd::Edit { id, ws, target, what, kind } } => {
            if let Some(ws) = &ws {
                check_ws(j, ws, Kind::Todo)?;
            }
            let r = j.ref_mut(&id)?.clone();
            let kind = kind.unwrap_or(r.kind);
            let target = match target {
                Some(t) => ref_target(root, cwd, kind, &t)?,
                None if kind != r.kind => ref_target(root, cwd, kind, &r.target)?,
                None => r.target.clone(),
            };
            let new = Ref { sec: ws.unwrap_or(r.sec.clone()), kind, target, what: what.unwrap_or(r.what.clone()), ..r.clone() };
            if serde_json::to_string(&new)? == serde_json::to_string(&r)? {
                bail!("nothing to change: give --ws, --target, --what or --kind");
            }
            *j.ref_mut(&id)? = new;
            format!("changed {id}")
        }
        Cmd::Ref { cmd: RefCmd::Rm { id } } => {
            let Some(i) = j.refs.iter().position(|r| r.id == id) else {
                bail!("no reference with id {id} (run `pwf refs` to see the ids)");
            };
            let r = j.refs.remove(i);
            let note = if r.kind.is_file() { " (the file itself is untouched)" } else { "" };
            format!("removed reference {id}: {}{note}", r.target)
        }
        Cmd::New { .. } | Cmd::Init { .. } | Cmd::List { .. } | Cmd::Status | Cmd::Build | Cmd::Sync | Cmd::Publish | Cmd::Refs { .. } | Cmd::Ref { .. }
        | Cmd::Phase { cmd: PhaseCmd::List { .. } } => {
            unreachable!("handled in run")
        }
    })
}

fn ws_fields(title: Option<String>, anchor: Option<String>, f: WsFields) -> ws::Fields {
    ws::Fields { title, anchor, owner: f.owner, stage: f.stage, short: f.short, status: f.status }
}

/// `12,#15, 20` -> [12, 15, 20]: to-do numbers, each kept once in the order given; "" -> [].
fn parse_todos(v: &str) -> Result<Vec<u64>> {
    let mut out = Vec::new();
    for part in v.split(',').map(|p| p.trim().trim_start_matches('#')).filter(|p| !p.is_empty()) {
        let n: u64 = part.parse().map_err(|_| anyhow::anyhow!("--todos takes to-do numbers like 12,15; got {part}"))?;
        if !out.contains(&n) {
            out.push(n);
        }
    }
    Ok(out)
}

/// Files are checked and made relative to the project; links and dashboards must be URLs.
fn ref_target(root: &Path, cwd: &Path, kind: RefKind, target: &str) -> Result<String> {
    match kind {
        k if k.is_file() => refs::normalize_file(root, cwd, target),
        RefKind::Dashboard | RefKind::Link if !refs::is_url(target) => bail!("a {} must be a URL (https://...)", kind.word()),
        _ => Ok(target.trim().to_string()),
    }
}

fn todo_mut<'a>(j: &'a mut Journal, id: &str) -> Result<&'a mut Item> {
    let it = j.item_mut(id)?;
    if it.kind != Kind::Todo {
        bail!("{id} is a {}, not a to-do", it.kind.word());
    }
    Ok(it)
}

/// `--closes 7` or `#7`: the number of an existing to-do.
fn closes_num(j: &Journal, v: &str) -> Result<u64> {
    let id = j.resolve(v)?;
    match j.items.iter().find(|it| it.id == id) {
        Some(it) if it.kind == Kind::Todo => Ok(it.num.expect("to-dos are numbered on load")),
        Some(it) => bail!("--closes takes a to-do; {v} is a {}", it.kind.word()),
        None => bail!("no item {v}"),
    }
}

fn block_refs(j: &Journal, specs: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for s in specs {
        let b = phase::block_ref(j, s)?;
        if !out.contains(&b) {
            out.push(b);
        }
    }
    Ok(out)
}

/// A decision answers to-do #n: mark it done today unless it already is; says what happened.
fn close_todo(j: &mut Journal, n: u64, t: chrono::NaiveDate) -> String {
    let it = j.items.iter_mut().find(|it| it.kind == Kind::Todo && it.num == Some(n)).expect("checked by closes_num");
    if it.done_on.is_some() {
        return String::new();
    }
    it.done_on = Some(day(t));
    format!("; done: #{n}{}", phase::follow_todo(j, n, &day(t)))
}

fn check_ws(j: &Journal, ws: &[String], kind: Kind) -> Result<()> {
    for k in ws {
        let ok = j.sections.contains_key(k) || (k == model::ALL && kind == Kind::Milestone);
        if !ok {
            let have: Vec<&str> = j.sections.keys().map(String::as_str).collect();
            bail!("no workstream {k} (have: {}{})", have.join(", "), if kind == Kind::Milestone { ", ALL" } else { "" });
        }
    }
    if ws.is_empty() {
        bail!("give at least one workstream with --ws");
    }
    Ok(())
}

fn check_day(flag: &str, v: Option<String>) -> Result<Option<String>> {
    match v {
        Some(d) if parse_day(&d).is_none() => bail!("--{flag} must be a date like 2026-10-30, got {d}"),
        v => Ok(v),
    }
}

fn list(j: &Journal, ws: Option<&str>, all: bool, kind: Option<Kind>) {
    let t = today();
    let show = |it: &Item| {
        kind.is_none_or(|k| it.kind == k) && (all || kind.is_some() || it.is_open_todo())
    };
    let mut shown = 0;
    for (key, s) in &j.sections {
        if ws.is_some_and(|w| w != key) {
            continue;
        }
        let items: Vec<&Item> = j.items.iter().filter(|it| it.sec.contains(key) && show(it)).collect();
        println!("{key}  {}  [{}] {}", s.title, s.stage, s.short);
        for it in &items {
            println!("   {}", line(it, t));
        }
        shown += items.len();
    }
    let everywhere: Vec<&Item> = j.items.iter().filter(|it| it.sec.iter().any(|s| s == model::ALL) && show(it)).collect();
    if ws.is_none() && !everywhere.is_empty() {
        println!("ALL");
        for it in &everywhere {
            println!("   {}", line(it, t));
        }
    }
    if shown == 0 && everywhere.is_empty() {
        println!("(nothing to show; --all includes done to-dos, notes and milestones)");
    }
}

fn line(it: &Item, t: chrono::NaiveDate) -> String {
    let mark = match (it.kind, &it.done_on) {
        (Kind::Todo, None) if it.ask.is_some() => "[?]",
        (Kind::Todo, None) => "[ ]",
        (Kind::Todo, Some(_)) => "[x]",
        (Kind::Note, _) => "note",
        (Kind::Milestone, _) => "mile",
        (Kind::Decision, _) => "dec ",
    };
    let mut meta = Vec::new();
    if let Some(w) = &it.who {
        meta.push(w.clone());
    }
    if let Some(d) = &it.date {
        meta.push(d.clone());
    }
    if it.is_open_todo() {
        if let Some(due) = &it.due {
            let late = parse_day(due).is_some_and(|d| d < t);
            meta.push(if late { format!("OVERDUE {due}") } else { format!("due {due}") });
        }
        meta.extend(it.chase_words(t));
    }
    if !it.blocks.is_empty() {
        meta.push(format!("blocks {}", it.blocks.join(" ")));
    }
    if it.by_default {
        meta.push("by default".into());
    }
    if let Some(n) = it.closes {
        meta.push(format!("answers #{n}"));
    }
    if let Some(d) = &it.done_on {
        meta.push(format!("done {d}"));
    }
    let meta = if meta.is_empty() { String::new() } else { format!("  ({})", meta.join(", ")) };
    let num = it.num.map_or(String::new(), |n| format!("#{n}"));
    format!("{num:>4} {mark} {}  {}{meta}", it.id, it.text)
}

/// "a, b ,c" -> ["a", "b", "c"]
fn split_list(s: &str) -> Vec<String> {
    s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}
