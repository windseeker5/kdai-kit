//! `pwf/pwf.json`: the project, its workstreams and its items (to-dos, notes, milestones, decisions).
//!
//! Same shape as the Sales Attribution roadmap's `journal.json`, plus a `project` entry. Unknown
//! fields are kept as they are, and the file is written one line per workstream and per item so
//! git diffs stay readable.
//!
//! Every to-do is the owner's: a plain to-do is work to do; a *chase* (`ask` set) is getting
//! something from someone, with the date asked, the next nudge and a fallback (a date and the
//! default the owner goes ahead with when nobody answers). Any to-do may name the roadmap steps it
//! `blocks` (`A:Sign-off`).

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use chrono::{Datelike, NaiveDate};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

pub const DIR: &str = "pwf";
pub const FILE: &str = "pwf.json";
pub const STAGES: [&str; 3] = ["built", "progress", "idle"];
/// Milestones may point at every workstream at once.
pub const ALL: &str = "ALL";
/// Element ids the HTML page uses itself; a workstream anchor can't be one of them.
pub const RESERVED_ANCHORS: [&str; 22] = [
    "main", "overview", "workstreams", "todo", "timeline", "done-week", "blocked", "todo-all", "pwf-data", "reference", "risks",
    "meetings", "meetings-box", "decisions", "decisions-box", "palette", "pal-q", "pal-list", "roadmap-h", "chats", "emails", "meeting-notes",
];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProjectInfo {
    pub name: String,
    #[serde(default)]
    pub goal: String,
    /// Whose project this is: every to-do is theirs (to do, or to chase from someone else).
    pub owner: String,
    /// The milestone that marks the launch (its id): its date is at the top of Home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    /// Where "Full definition" at the top of Home points: a page anchor (`#reference`) or a URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Section {
    pub title: String,
    pub anchor: String,
    /// Set by hand when the workstream has no phases; derived from its phases when it has some.
    pub stage: String,
    pub short: String,
    pub status: String,
    /// The workstream's owner, shown on its roadmap row and page header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<Phase>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A step of a workstream with its stage and dates, e.g. "Dataset" then "Dashboard". `who` is a
/// label for who does the work (Ken, reporting team), written on its roadmap bar; it owns no to-dos.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Phase {
    pub name: String,
    pub who: String,
    pub stage: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// The end date is approximate.
    #[serde(default, skip_serializing_if = "is_not_true")]
    pub approx: Option<bool>,
    /// The to-do numbers (#12) this phase covers, shown on its roadmap row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub todos: Vec<u64>,
    /// Names of phases of the same workstream that must finish before this one starts (arrows on the roadmap).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn is_not_true(v: &Option<bool>) -> bool {
    *v != Some(true)
}

/// True when phases wait on each other in a circle (`after`). A name that is no phase is not counted here.
pub fn after_cycle(phases: &[Phase]) -> bool {
    let place = |n: &str| phases.iter().position(|p| p.name.eq_ignore_ascii_case(n));
    let mut done = vec![false; phases.len()];
    loop {
        let mut moved = false;
        for (i, p) in phases.iter().enumerate() {
            if !done[i] && p.after.iter().all(|a| place(a).is_none_or(|j| done[j])) {
                done[i] = true;
                moved = true;
            }
        }
        if !moved {
            return done.iter().any(|d| !d);
        }
    }
}

/// A workstream's stage from its phases: all built -> built, all idle -> idle, otherwise progress.
/// None when it has no phases (the stage is then set by hand).
pub fn derived_stage(phases: &[Phase]) -> Option<&'static str> {
    if phases.is_empty() {
        None
    } else if phases.iter().all(|p| p.stage == "built") {
        Some("built")
    } else if phases.iter().all(|p| p.stage == "idle") {
        Some("idle")
    } else {
        Some("progress")
    }
}

/// `built` -> `built`, `progress` -> `in progress`, `idle` -> `not started`.
pub fn stage_words(stage: &str) -> &'static str {
    match stage {
        "built" => "built",
        "progress" => "in progress",
        _ => "not started",
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Milestone,
    Todo,
    Note,
    Decision,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Milestone => "milestone",
            Kind::Todo => "todo",
            Kind::Note => "note",
            Kind::Decision => "decision",
        }
    }

    pub fn prefix(self) -> char {
        self.word().chars().next().expect("non-empty word")
    }
}

/// What a reference points at. Files (sql, script, doc) are checked on disk; the rest are names or URLs.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    Sql,
    Script,
    Doc,
    Table,
    Dashboard,
    Link,
}

impl RefKind {
    pub fn word(self) -> &'static str {
        match self {
            RefKind::Sql => "sql",
            RefKind::Script => "script",
            RefKind::Doc => "doc",
            RefKind::Table => "table",
            RefKind::Dashboard => "dashboard",
            RefKind::Link => "link",
        }
    }

    pub fn is_file(self) -> bool {
        matches!(self, RefKind::Sql | RefKind::Script | RefKind::Doc)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Ref {
    pub id: String,
    pub sec: Vec<String>,
    pub kind: RefKind,
    /// Path relative to the project folder (forward slashes), absolute path, table id or URL.
    pub target: String,
    /// One line: what it is or does.
    pub what: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Item {
    pub id: String,
    /// A to-do's short number (#12): what people say and type. Never reused, never on notes or milestones.
    #[serde(default)]
    pub num: Option<u64>,
    pub kind: Kind,
    pub sec: Vec<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub approx: Option<bool>,
    /// A milestone's last day: a window (an embargo) drawn as a red band on the roadmap.
    #[serde(default)]
    pub until: Option<String>,
    pub text: String,
    /// Who wrote a note, or who took a decision. To-dos have none: they are all the owner's.
    #[serde(default)]
    pub who: Option<String>,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub done_on: Option<String>,
    /// A chase: who the owner is waiting on (a person or a team).
    #[serde(default)]
    pub ask: Option<String>,
    /// The day the owner first asked.
    #[serde(default)]
    pub asked: Option<String>,
    /// The day to nudge them next.
    #[serde(default)]
    pub nudge: Option<String>,
    /// The day after which the owner goes ahead with `default` if nobody answered.
    #[serde(default)]
    pub fallback: Option<String>,
    /// What the owner does once the fallback day has passed.
    #[serde(default)]
    pub default: Option<String>,
    /// Roadmap steps this to-do holds up, as `KEY:Phase name` (`A:Sign-off`).
    #[serde(default)]
    pub blocks: Vec<String>,
    /// Where a decision was taken: a meeting, a chat (a file under pwf/meetings or pwf/chats) or an email.
    #[serde(default)]
    pub source: Option<String>,
    /// Nobody answered by the fallback day, so the decision is the default.
    #[serde(default)]
    pub by_default: bool,
    /// The to-do number (#7) a decision answered.
    #[serde(default)]
    pub closes: Option<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Item {
    /// `#12 ` for a numbered to-do, empty otherwise.
    pub fn num_tag(&self) -> String {
        self.num.map_or(String::new(), |n| format!("#{n} "))
    }
}

/// Field order matches journal.json; a to-do always carries `done_on` (null while open).
impl Serialize for Item {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut m = Map::new();
        m.insert("id".into(), self.id.clone().into());
        if let Some(n) = self.num {
            m.insert("num".into(), n.into());
        }
        m.insert("kind".into(), self.kind.word().into());
        m.insert("sec".into(), self.sec.clone().into());
        let opt = |m: &mut Map<String, Value>, k: &str, v: &Option<String>| {
            if let Some(v) = v {
                m.insert(k.into(), v.clone().into());
            }
        };
        opt(&mut m, "date", &self.date);
        if let Some(a) = self.approx {
            m.insert("approx".into(), a.into());
        }
        opt(&mut m, "until", &self.until);
        m.insert("text".into(), self.text.clone().into());
        opt(&mut m, "who", &self.who);
        opt(&mut m, "due", &self.due);
        opt(&mut m, "created", &self.created);
        opt(&mut m, "ask", &self.ask);
        opt(&mut m, "asked", &self.asked);
        opt(&mut m, "nudge", &self.nudge);
        opt(&mut m, "fallback", &self.fallback);
        opt(&mut m, "default", &self.default);
        if !self.blocks.is_empty() {
            m.insert("blocks".into(), self.blocks.clone().into());
        }
        opt(&mut m, "source", &self.source);
        if self.by_default {
            m.insert("by_default".into(), true.into());
        }
        if let Some(n) = self.closes {
            m.insert("closes".into(), n.into());
        }
        if self.kind == Kind::Todo {
            m.insert("done_on".into(), self.done_on.clone().map_or(Value::Null, Value::from));
        }
        for (k, v) in &self.extra {
            m.insert(k.clone(), v.clone());
        }
        m.serialize(s)
    }
}

impl Item {
    pub fn is_open_todo(&self) -> bool {
        self.kind == Kind::Todo && self.done_on.is_none()
    }

    /// An open to-do waiting on someone else.
    pub fn is_chase(&self) -> bool {
        self.is_open_todo() && self.ask.is_some()
    }

    /// A chase in words: `ask Jenny`, `asked Oct 15 (47 days ago)`, `NUDGE DUE Nov 30` or
    /// `nudge Dec 2`, `fallback Dec 4: keep same-day` (`FALLBACK PASSED` once it is behind us).
    pub fn chase_words(&self, today: NaiveDate) -> Vec<String> {
        let Some(ask) = &self.ask else { return Vec::new() };
        let mut w = vec![format!("ask {ask}")];
        if let Some(a) = self.asked.as_deref().and_then(parse_day) {
            w.push(format!("asked {} ({} days ago)", short_day(&day(a), today), (today - a).num_days()));
        }
        if let Some(n) = self.nudge.as_deref().and_then(parse_day) {
            let late = n <= today;
            w.push(format!("{} {}", if late { "NUDGE DUE" } else { "nudge" }, short_day(&day(n), today)));
        }
        if let Some(f) = self.fallback.as_deref().and_then(parse_day) {
            let passed = f < today;
            let what = self.default.as_deref().unwrap_or("");
            w.push(format!("{} {}: {what}", if passed { "FALLBACK PASSED" } else { "fallback" }, short_day(&day(f), today)));
        }
        w
    }

    /// An item with only the fields every kind has; the caller fills in the rest.
    pub fn new(id: String, kind: Kind, sec: Vec<String>, text: String) -> Item {
        Item {
            id,
            num: None,
            kind,
            sec,
            date: None,
            approx: None,
            until: None,
            text,
            who: None,
            due: None,
            created: None,
            done_on: None,
            ask: None,
            asked: None,
            nudge: None,
            fallback: None,
            default: None,
            blocks: Vec::new(),
            source: None,
            by_default: false,
            closes: None,
            extra: Map::new(),
        }
    }
}

/// `A:Sign-off` -> (`A`, `Sign-off`).
pub fn split_block(b: &str) -> Option<(&str, &str)> {
    b.split_once(':').map(|(k, p)| (k.trim(), p.trim()))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Journal {
    pub project: ProjectInfo,
    pub sections: IndexMap<String, Section>,
    pub items: Vec<Item>,
    /// Highest to-do number handed out so far, so a deleted to-do's number is not given again.
    #[serde(default)]
    pub last_num: u64,
    /// Files, tables, dashboards and links, each attached to one or more workstreams.
    #[serde(default)]
    pub refs: Vec<Ref>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Journal {
    /// Files from before chases: a to-do owned by someone else becomes a chase of them (asked the day
    /// it was added), the owner's own `who` goes, and the old `blocker` flag is dropped (say which
    /// step it blocks with `blocks`). True when anything changed.
    pub fn migrate(&mut self) -> bool {
        let owner = self.project.owner.clone();
        let mut changed = false;
        for it in self.items.iter_mut().filter(|it| it.kind == Kind::Todo) {
            if let Some(w) = it.who.take() {
                if w != owner && it.ask.is_none() {
                    it.ask = Some(w);
                    it.asked = it.asked.take().or_else(|| it.created.clone());
                }
                changed = true;
            }
            changed |= it.extra.remove("blocker").is_some();
        }
        changed
    }

    /// The open to-dos that hold up this step of the roadmap.
    pub fn blocking(&self, key: &str, phase: &str) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|it| it.is_open_todo() && it.blocks.iter().filter_map(|b| split_block(b)).any(|(k, p)| k == key && p.eq_ignore_ascii_case(phase)))
            .collect()
    }

    /// The real id for what the user typed: an item id, or a to-do number (`12` or `#12`).
    pub fn resolve(&self, id: &str) -> Result<String> {
        let found = match id.strip_prefix('#').unwrap_or(id).parse::<u64>() {
            Ok(n) => self.items.iter().find(|it| it.num == Some(n)),
            Err(_) => self.items.iter().find(|it| it.id == id),
        };
        match found {
            Some(it) => Ok(it.id.clone()),
            None => bail!("no item {id} (run `pwf list --all` to see the numbers and ids)"),
        }
    }

    pub fn item_mut(&mut self, id: &str) -> Result<&mut Item> {
        let id = self.resolve(id)?;
        Ok(self.items.iter_mut().find(|it| it.id == id).expect("resolved above"))
    }

    /// The next to-do number.
    pub fn next_num(&mut self) -> u64 {
        self.last_num = self.last_num.max(self.items.iter().filter_map(|it| it.num).max().unwrap_or(0)) + 1;
        self.last_num
    }

    /// Give every to-do a number: ones without (files from before numbers) get the next ones, oldest
    /// first; when two share a number (both added on different machines before a sync), the first in
    /// the file keeps it and the other gets the next free one. True when anything changed.
    pub fn number_todos(&mut self) -> bool {
        let before: Vec<Option<u64>> = self.items.iter().map(|it| it.num).collect();
        let last = self.last_num;
        let mut seen = std::collections::HashSet::new();
        for it in &mut self.items {
            if it.kind != Kind::Todo {
                it.num = None;
            } else if let Some(n) = it.num
                && !seen.insert(n) {
                    it.num = None;
                }
        }
        let mut missing: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].kind == Kind::Todo && self.items[i].num.is_none()).collect();
        missing.sort_by_key(|&i| self.items[i].created.clone());
        for i in missing {
            let n = self.next_num();
            self.items[i].num = Some(n);
        }
        self.last_num = self.last_num.max(self.items.iter().filter_map(|it| it.num).max().unwrap_or(0));
        self.last_num != last || self.items.iter().map(|it| it.num).ne(before)
    }

    /// `t-`, `n-`, `m-` or `r-`, then the time and three random characters (as journal.js did).
    pub fn new_id(&self, prefix: char) -> String {
        loop {
            let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            let mut h = RandomState::new().build_hasher();
            h.write_u64(ms);
            let rand = base36(h.finish() % (36 * 36 * 36));
            let id = format!("{prefix}-{}{:0>3}", base36(ms), rand);
            if !self.items.iter().any(|it| it.id == id) && !self.refs.iter().any(|r| r.id == id) {
                return id;
            }
        }
    }

    pub fn ref_mut(&mut self, id: &str) -> Result<&mut Ref> {
        match self.refs.iter_mut().find(|r| r.id == id) {
            Some(r) => Ok(r),
            None => bail!("no reference with id {id} (run `pwf refs` to see the ids)"),
        }
    }

    /// Next free workstream key: A..Z, then AA, AB...
    pub fn next_key(&self) -> String {
        (0..)
            .map(letters)
            .find(|k| !self.sections.contains_key(k))
            .expect("unbounded range")
    }

    /// Lower-case, dash-separated anchor from a title, unique among workstreams.
    pub fn new_anchor(&self, title: &str) -> String {
        let mut base = String::new();
        for c in title.to_lowercase().chars() {
            if c.is_ascii_alphanumeric() {
                base.push(c);
            } else if !base.ends_with('-') && !base.is_empty() {
                base.push('-');
            }
        }
        let base = base.trim_end_matches('-').to_string();
        let base = if base.is_empty() { "workstream".to_string() } else { base };
        let taken = |a: &str| RESERVED_ANCHORS.contains(&a) || self.sections.values().any(|s| s.anchor == a);
        if !taken(&base) {
            return base;
        }
        (2..).map(|n| format!("{base}-{n}")).find(|a| !taken(a)).expect("unbounded range")
    }

    /// Every rule the page and the agent block rely on. Empty = valid.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if self.project.name.trim().is_empty() {
            p.push("project: name is empty".into());
        }
        if self.project.owner.trim().is_empty() {
            p.push("project: owner is empty".into());
        }
        let mut anchors = std::collections::HashSet::new();
        for (key, s) in &self.sections {
            if key == ALL || key.is_empty() || !key.chars().all(|c| c.is_ascii_uppercase()) {
                p.push(format!("workstream {key}: key must be capital letters (and not ALL)"));
            }
            if [&s.title, &s.anchor, &s.status, &s.short].iter().any(|v| v.trim().is_empty()) {
                p.push(format!("workstream {key}: needs title, anchor, status and short"));
            }
            if !STAGES.contains(&s.stage.as_str()) {
                p.push(format!("workstream {key}: stage must be one of {}", STAGES.join(", ")));
            }
            if !anchors.insert(s.anchor.as_str()) {
                p.push(format!("workstream {key}: anchor {} is used twice", s.anchor));
            }
            if RESERVED_ANCHORS.contains(&s.anchor.as_str()) || !s.anchor.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                p.push(format!("workstream {key}: anchor {} must be lower-case letters, digits and dashes, and not one of {}", s.anchor, RESERVED_ANCHORS.join(", ")));
            }
            let mut names = std::collections::HashSet::new();
            for (i, ph) in s.phases.iter().enumerate() {
                let at = format!("workstream {key} phase {}", i + 1);
                if ph.name.trim().is_empty() || ph.who.trim().is_empty() {
                    p.push(format!("{at}: needs a name and an owner"));
                }
                if !ph.name.is_empty() && ph.name.chars().all(|c| c.is_ascii_digit()) {
                    p.push(format!("{at}: name can't be just a number"));
                }
                if !names.insert(ph.name.to_lowercase()) {
                    p.push(format!("{at}: name {} is used twice", ph.name));
                }
                if !STAGES.contains(&ph.stage.as_str()) {
                    p.push(format!("{at}: stage must be one of {}", STAGES.join(", ")));
                }
                let (start, end) = (ph.start.as_deref().map(parse_day), ph.end.as_deref().map(parse_day));
                if matches!(start, Some(None)) || matches!(end, Some(None)) {
                    p.push(format!("{at}: start and end must be YYYY-MM-DD"));
                }
                if let (Some(Some(a)), Some(Some(b))) = (start, end)
                    && a > b {
                        p.push(format!("{at}: starts after it ends"));
                    }
                for n in &ph.todos {
                    if !self.items.iter().any(|it| it.kind == Kind::Todo && it.num == Some(*n)) {
                        p.push(format!("{at}: to-do #{n} does not exist"));
                    }
                }
                for a in &ph.after {
                    // `KEY:Name`: a phase of another workstream
                    let other = split_block(a).and_then(|(k, n)| self.sections.get(k).filter(|_| k != key.as_str()).map(|o| (o, n)));
                    let ok = match other {
                        Some((o, n)) => o.phases.iter().any(|x| x.name.eq_ignore_ascii_case(n)),
                        None => !a.eq_ignore_ascii_case(&ph.name) && s.phases.iter().any(|x| x.name.eq_ignore_ascii_case(a)),
                    };
                    if !ok {
                        p.push(format!("{at}: after {a}, which is not another phase of {key} or KEY:phase of another workstream"));
                    }
                }
            }
            if after_cycle(&s.phases) {
                p.push(format!("workstream {key}: phases wait on each other in a circle (after)"));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for (i, it) in self.items.iter().enumerate() {
            let at = format!("item {i} ({})", it.id);
            if it.id.is_empty() || !seen.insert(it.id.as_str()) {
                p.push(format!("{at}: missing or duplicate id"));
            }
            let ok_sec = |s: &String| self.sections.contains_key(s) || (it.kind == Kind::Milestone && s == ALL);
            if it.sec.is_empty() || !it.sec.iter().all(ok_sec) {
                p.push(format!("{at}: workstreams {:?} not all known", it.sec));
            }
            if it.text.trim().is_empty() {
                p.push(format!("{at}: empty text"));
            }
            let need: &[(&str, &Option<String>)] = match it.kind {
                Kind::Milestone | Kind::Note | Kind::Decision => &[("date", &it.date)],
                Kind::Todo => &[("created", &it.created)],
            };
            for (k, v) in need {
                if v.is_none() {
                    p.push(format!("{at}: {k} is required for a {}", it.kind.word()));
                }
            }
            for (k, v) in [("date", &it.date), ("until", &it.until), ("due", &it.due), ("created", &it.created), ("done_on", &it.done_on), ("asked", &it.asked), ("nudge", &it.nudge), ("fallback", &it.fallback)] {
                if let Some(v) = v
                    && parse_day(v).is_none() {
                        p.push(format!("{at}: {k} must be YYYY-MM-DD"));
                    }
            }
            if it.num.is_some() && it.kind != Kind::Todo {
                p.push(format!("{at}: only to-dos have a number"));
            }
            if it.until.is_some() && (it.kind != Kind::Milestone || it.until < it.date) {
                p.push(format!("{at}: until is for milestones and must not be before the date"));
            }
            if let Some(n) = it.num
                && self.items.iter().filter(|o| o.num == Some(n)).count() > 1 {
                    p.push(format!("{at}: number {n} is used twice"));
                }
            let todo = it.kind == Kind::Todo;
            if todo && it.who.is_some() {
                p.push(format!("{at}: a to-do has no owner (they are all the project owner's); use ask for a chase"));
            }
            let chase_fields = it.asked.is_some() || it.nudge.is_some() || it.fallback.is_some() || it.default.is_some();
            if !todo && (it.ask.is_some() || chase_fields || !it.blocks.is_empty()) {
                p.push(format!("{at}: ask, asked, nudge, fallback, default and blocks are for to-dos"));
            }
            if todo && it.ask.is_none() && chase_fields {
                p.push(format!("{at}: asked, nudge, fallback and default are for chases (set ask)"));
            }
            if it.fallback.is_some() != it.default.is_some() {
                p.push(format!("{at}: fallback (the day) and default (what happens then) go together"));
            }
            for b in &it.blocks {
                let known = split_block(b).is_some_and(|(k, ph)| self.sections.get(k).is_some_and(|s| s.phases.iter().any(|x| x.name.eq_ignore_ascii_case(ph))));
                if !known {
                    p.push(format!("{at}: blocks {b}, which is not a phase (KEY:Phase name)"));
                }
            }
            if it.kind != Kind::Decision && (it.source.is_some() || it.by_default || it.closes.is_some()) {
                p.push(format!("{at}: source, by_default and closes are for decisions"));
            }
            if let Some(n) = it.closes
                && !self.items.iter().any(|o| o.kind == Kind::Todo && o.num == Some(n)) {
                    p.push(format!("{at}: closes #{n}, which is not a to-do"));
                }
        }
        for (i, r) in self.refs.iter().enumerate() {
            let at = format!("reference {i} ({})", r.id);
            if r.id.is_empty() || !seen.insert(r.id.as_str()) {
                p.push(format!("{at}: missing or duplicate id"));
            }
            if r.sec.is_empty() || !r.sec.iter().all(|s| self.sections.contains_key(s)) {
                p.push(format!("{at}: workstreams {:?} not all known", r.sec));
            }
            if r.target.trim().is_empty() || r.what.trim().is_empty() {
                p.push(format!("{at}: needs a target and a description"));
            }
        }
        p
    }

    /// One line per workstream and per item, like journal.json.
    pub fn to_text(&self) -> String {
        let mut out = String::from("{\n");
        out += &format!("  \"project\": {},\n", compact(&self.project));
        out += "  \"sections\": {\n";
        let secs: Vec<String> = self
            .sections
            .iter()
            .map(|(k, s)| format!("    {}: {}", Value::from(k.as_str()), compact(s)))
            .collect();
        out += &secs.join(",\n");
        out += if secs.is_empty() { "  },\n" } else { "\n  },\n" };
        out += "  \"items\": [\n";
        let items: Vec<String> = self.items.iter().map(|it| format!("    {}", compact(it))).collect();
        out += &items.join(",\n");
        out += if items.is_empty() { "  ]" } else { "\n  ]" };
        if self.last_num > 0 {
            out += &format!(",\n  \"last_num\": {}", self.last_num);
        }
        for (k, v) in &self.extra {
            out += &format!(",\n  {}: {}", Value::from(k.as_str()), v);
        }
        if !self.refs.is_empty() {
            let refs: Vec<String> = self.refs.iter().map(|r| format!("    {}", compact(r))).collect();
            out += &format!(",\n  \"refs\": [\n{}\n  ]", refs.join(",\n"));
        }
        out += "\n}\n";
        out
    }
}

fn compact<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("pwf types always serialise")
}

pub fn parse_day(s: &str) -> Option<NaiveDate> {
    if s.len() != 10 {
        return None;
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

pub fn day(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// `2026-10-23` -> `Oct 23`, the year only when it isn't `today`'s year.
pub fn short_day(d: &str, today: NaiveDate) -> String {
    match parse_day(d) {
        Some(x) if x.year() == today.year() => x.format("%b %-d").to_string(),
        Some(x) => x.format("%b %-d %Y").to_string(),
        None => d.to_string(),
    }
}

/// A phase's dates in words: `Aug 1 to Oct 22`, `Oct 23 to about Oct 30`, `from Nov 3`, or empty.
pub fn phase_dates(p: &Phase, today: NaiveDate) -> String {
    let end = p.end.as_deref().map(|d| format!("{}{}", if p.approx == Some(true) { "about " } else { "" }, short_day(d, today)));
    match (p.start.as_deref().map(|d| short_day(d, today)), end) {
        (Some(_), Some(b)) if p.start == p.end => b,
        (Some(a), Some(b)) => format!("{a} to {b}"),
        (Some(a), None) => format!("from {a}"),
        (None, Some(b)) => format!("to {b}"),
        (None, None) => String::new(),
    }
}

fn base36(mut n: u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut s = Vec::new();
    while n > 0 {
        s.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

/// 0 -> A, 25 -> Z, 26 -> AA ...
pub fn letters(mut n: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

/// The project folder: the nearest folder (this one or a parent) holding `pwf/pwf.json`.
pub fn find_root(start: &Path) -> Result<PathBuf> {
    for dir in start.ancestors() {
        if dir.join(DIR).join(FILE).is_file() {
            return Ok(dir.to_path_buf());
        }
    }
    bail!(
        "this folder is not a pwf project (no {DIR}\\{FILE} here or above).\n  pwf {}, project workflow: run it inside a project's folder to manage it, or start one with `pwf new` (new folder) or `pwf init` (this folder).",
        env!("CARGO_PKG_VERSION")
    )
}

pub fn journal_path(root: &Path) -> PathBuf {
    root.join(DIR).join(FILE)
}

/// Loads `pwf.json`; brings an older file up to date (`migrate`) and numbers to-dos that have none
/// yet, and saves that, so every command sees them.
pub fn load(root: &Path) -> Result<Journal> {
    let path = journal_path(root);
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let mut j: Journal = serde_json::from_str(&text).with_context(|| format!("{} is not valid", path.display()))?;
    if j.migrate() | j.number_todos() {
        save(root, &j)?;
    }
    check(&j, &path)?;
    Ok(j)
}

pub fn save(root: &Path, j: &Journal) -> Result<()> {
    let path = journal_path(root);
    check(j, &path)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, j.to_text()).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

fn check(j: &Journal, path: &Path) -> Result<()> {
    let p = j.problems();
    if !p.is_empty() {
        bail!("{} has problems:\n  {}", path.display(), p.join("\n  "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workstream_keys_continue_past_z() {
        assert_eq!(letters(0), "A");
        assert_eq!(letters(25), "Z");
        assert_eq!(letters(26), "AA");
        assert_eq!(letters(27), "AB");
        assert_eq!(letters(26 + 26), "BA");
    }

    fn phase(stage: &str) -> Phase {
        Phase { name: "P".into(), who: "Ken".into(), stage: stage.into(), start: None, end: None, approx: None, todos: Vec::new(), after: Vec::new(), extra: Map::new() }
    }

    #[test]
    fn stage_comes_from_the_phases() {
        assert_eq!(derived_stage(&[]), None);
        assert_eq!(derived_stage(&[phase("built"), phase("built")]), Some("built"));
        assert_eq!(derived_stage(&[phase("idle"), phase("idle")]), Some("idle"));
        assert_eq!(derived_stage(&[phase("built"), phase("idle")]), Some("progress"));
        assert_eq!(derived_stage(&[phase("built"), phase("progress")]), Some("progress"));
        assert_eq!(derived_stage(&[phase("progress")]), Some("progress"));
    }

    #[test]
    fn files_round_trip_with_and_without_phases() {
        let old = r#"{
  "project": {"name":"P","goal":"","owner":"Ken"},
  "sections": {
    "A": {"title":"Alpha","anchor":"alpha","stage":"progress","short":"Draft","status":"Drafting","color":"red"},
    "B": {"title":"Beta","anchor":"beta","stage":"idle","short":"Not started","status":"Not started"}
  },
  "items": [
    {"id":"n-1","kind":"note","sec":["A"],"date":"2026-10-01","text":"Hello"}
  ]
}
"#;
        let j: Journal = serde_json::from_str(old).unwrap();
        assert!(j.sections.values().all(|s| s.phases.is_empty()));
        assert_eq!(j.to_text(), old);

        let with = old.replace(
            r#""status":"Drafting","color":"red"}"#,
            r#""status":"Drafting","phases":[{"name":"Dataset","who":"Ken","stage":"built","start":"2026-08-01","end":"2026-10-22"},{"name":"Dashboard","who":"reporting team","stage":"progress","end":"2026-10-30","approx":true,"note":"kept"}],"color":"red"}"#,
        );
        let j: Journal = serde_json::from_str(&with).unwrap();
        let a = &j.sections["A"];
        assert_eq!(a.phases.len(), 2);
        assert_eq!(a.phases[1].approx, Some(true));
        assert!(!a.extra.contains_key("phases"));
        assert!(j.problems().is_empty());
        assert_eq!(j.to_text(), with);
    }

    #[test]
    fn todos_get_stable_numbers_that_are_never_reused() {
        let text = r#"{
  "project": {"name":"P","goal":"","owner":"Ken"},
  "sections": {"A": {"title":"Alpha","anchor":"alpha","stage":"progress","short":"Draft","status":"Drafting"}},
  "items": [
    {"id":"t-new","kind":"todo","sec":["A"],"text":"newer","created":"2026-10-20","done_on":null},
    {"id":"n-1","kind":"note","sec":["A"],"date":"2026-10-01","text":"a note"},
    {"id":"t-old","kind":"todo","sec":["A"],"text":"older","created":"2026-10-01","done_on":"2026-10-05"}
  ]
}
"#;
        let mut j: Journal = serde_json::from_str(text).unwrap();
        assert!(j.number_todos());
        let num = |j: &Journal, id: &str| j.items.iter().find(|it| it.id == id).unwrap().num;
        assert_eq!((num(&j, "t-old"), num(&j, "t-new"), num(&j, "n-1")), (Some(1), Some(2), None));
        assert!(!j.number_todos());
        assert_eq!(j.resolve("#2").unwrap(), "t-new");
        assert_eq!(j.resolve("1").unwrap(), "t-old");
        assert!(j.resolve("3").is_err());

        // deleting the newest doesn't free its number, also after a save and load
        j.items.retain(|it| it.id != "t-new");
        let mut j: Journal = serde_json::from_str(&j.to_text()).unwrap();
        assert_eq!(j.next_num(), 3);

        // two to-dos added on different machines with the same number: the first in the file keeps it
        let mut dup = j.items.iter().find(|it| it.id == "t-old").unwrap().clone();
        dup.id = "t-other".into();
        j.items.push(dup);
        assert!(j.number_todos());
        assert_eq!((num(&j, "t-old"), num(&j, "t-other")), (Some(1), Some(4)));
        assert!(j.problems().is_empty());
    }

    #[test]
    fn old_owned_todos_become_chases_and_blocks_point_at_phases() {
        let text = r#"{
  "project": {"name":"P","goal":"","owner":"Ken"},
  "sections": {"A": {"title":"Alpha","anchor":"alpha","stage":"progress","short":"Draft","status":"Drafting","phases":[{"name":"Sign-off","who":"channels team","stage":"idle"}]}},
  "items": [
    {"id":"t-mine","num":1,"kind":"todo","sec":["A"],"text":"build","who":"Ken","created":"2026-10-01","done_on":null},
    {"id":"t-theirs","num":2,"kind":"todo","sec":["A"],"text":"decide","who":"Jenny","created":"2026-10-05","blocker":true,"done_on":null},
    {"id":"t-asked","num":3,"kind":"todo","sec":["A"],"text":"confirm","who":"Sophie","created":"2026-10-05","asked":"2026-10-09","done_on":null}
  ]
}
"#;
        let mut j: Journal = serde_json::from_str(text).unwrap();
        assert!(j.migrate());
        let get = |j: &Journal, id: &str| j.items.iter().find(|it| it.id == id).unwrap().clone();
        let mine = get(&j, "t-mine");
        assert_eq!((mine.who, mine.ask), (None, None));
        let theirs = get(&j, "t-theirs");
        assert_eq!((theirs.who.as_deref(), theirs.ask.as_deref(), theirs.asked.as_deref()), (None, Some("Jenny"), Some("2026-10-05")));
        assert!(!theirs.extra.contains_key("blocker"));
        assert_eq!(get(&j, "t-asked").asked.as_deref(), Some("2026-10-09"), "an existing asked date is kept");
        assert!(!j.migrate(), "a second load changes nothing");
        assert!(j.problems().is_empty());

        // blocks names a real phase; the roadmap step sees open to-dos only, any case
        j.items.iter_mut().find(|it| it.id == "t-theirs").unwrap().blocks = vec!["A:Sign-off".into()];
        assert!(j.problems().is_empty());
        assert_eq!(j.blocking("A", "sign-off").len(), 1);
        j.items.iter_mut().find(|it| it.id == "t-theirs").unwrap().done_on = Some("2026-11-01".into());
        assert!(j.blocking("A", "Sign-off").is_empty());
        j.items.iter_mut().find(|it| it.id == "t-mine").unwrap().blocks = vec!["A:Launch".into()];
        assert!(j.problems().iter().any(|p| p.contains("A:Launch")));
    }

    #[test]
    fn phases_can_come_after_each_other_but_not_in_a_circle() {
        let mk = |name: &str, after: &[&str]| Phase { name: name.into(), after: after.iter().map(|s| s.to_string()).collect(), ..phase("idle") };
        assert!(!after_cycle(&[mk("Data", &[]), mk("Dashboards", &["data"])]));
        assert!(after_cycle(&[mk("Data", &["Dashboards"]), mk("Dashboards", &["Data"])]));
        assert!(after_cycle(&[mk("Data", &["Data"])]));
        assert!(!after_cycle(&[mk("Dashboards", &["Gone"])]), "an unknown name is reported by problems, not as a circle");
    }
}
