//! The terminal screen (`pwf` with no command): workstreams on the left, the selected one's
//! to-dos, notes and milestones on the right. Every change goes through the same code as the
//! `pwf` commands, so pwf.json, AGENTS.md and the page stay in step; a change made elsewhere
//! (the assistant, another terminal) shows up within a second.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use chrono::{Duration as Days, NaiveDate};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::model::{self, day, parse_day, phase_dates, short_day, stage_words, today, Item, Journal, Kind, Phase, ALL, STAGES};
use crate::{apply, git, page, ChaseArgs, Cmd, DecisionArgs, KindArg, WsCmd, WsFields};

/// Done to-dos stay on screen this long, so a wrong tick can be undone.
const DONE_DAYS: i64 = 14;

/// Dark theme with a teal accent; truecolor, so it looks the same in every terminal theme.
mod theme {
    use ratatui::style::Color;
    pub const BG: Color = Color::Rgb(13, 17, 23);
    pub const RAISED: Color = Color::Rgb(22, 27, 34);
    pub const INPUT: Color = Color::Rgb(33, 40, 48);
    pub const SELECT: Color = Color::Rgb(26, 44, 42);
    pub const BORDER: Color = Color::Rgb(54, 61, 69);
    pub const FAINT: Color = Color::Rgb(84, 92, 102);
    pub const MUTED: Color = Color::Rgb(132, 141, 151);
    pub const TEXT: Color = Color::Rgb(205, 213, 222);
    pub const ACCENT: Color = Color::Rgb(94, 214, 186);
    pub const GREEN: Color = Color::Rgb(74, 194, 107);
    pub const YELLOW: Color = Color::Rgb(222, 178, 72);
    pub const ORANGE: Color = Color::Rgb(240, 136, 62);
    pub const RED: Color = Color::Rgb(242, 99, 88);
    pub const PURPLE: Color = Color::Rgb(180, 150, 245);
}

/// "PWF" in block letters with a box-line shadow, so the letters look raised.
const LOGO: [&str; 6] = [
    "██████╗ ██╗    ██╗███████╗",
    "██╔══██╗██║    ██║██╔════╝",
    "██████╔╝██║ █╗ ██║█████╗  ",
    "██╔═══╝ ██║███╗██║██╔══╝  ",
    "██║     ╚███╔███╔╝██║     ",
    "╚═╝      ╚══╝╚══╝ ╚═╝     ",
];

/// The logo with the letter faces fading from light to deep teal, top to bottom, and the shadow dark.
fn logo_lines() -> Vec<Line<'static>> {
    let (top, bottom) = ((140u16, 236u16, 214u16), (42u16, 160u16, 140u16));
    let shadow = Style::new().fg(Color::Rgb(36, 84, 78));
    let last = (LOGO.len() - 1) as u16;
    LOGO.iter()
        .enumerate()
        .map(|(i, row)| {
            let i = i as u16;
            let mix = |a: u16, b: u16| ((a * (last - i) + b * i) / last) as u8;
            let face = Style::new().fg(Color::Rgb(mix(top.0, bottom.0), mix(top.1, bottom.1), mix(top.2, bottom.2)));
            let spans: Vec<Span> = row
                .chars()
                .map(|c| match c {
                    '█' => Span::styled("█", face),
                    ' ' => Span::raw(" "),
                    _ => Span::styled(c.to_string(), shadow),
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

pub fn run(root: PathBuf) -> Result<()> {
    let mut app = App::new(root)?;
    let mut term = ratatui::init();
    let r = app.main_loop(&mut term);
    ratatui::restore();
    r
}

/// Printed instead of the screen when `pwf` runs outside a project: the logo and how to start.
pub fn welcome() -> Result<()> {
    use ratatui::crossterm::queue;
    use ratatui::crossterm::style::{Color as C, Print, ResetColor, SetForegroundColor};
    use std::io::Write;
    let fg = |c: Color| match c {
        Color::Rgb(r, g, b) => SetForegroundColor(C::Rgb { r, g, b }),
        _ => SetForegroundColor(C::Reset),
    };
    let mut out = std::io::stdout().lock();
    queue!(out, Print("\n"))?;
    for line in logo_lines() {
        queue!(out, Print("  "))?;
        for s in line.spans {
            queue!(out, fg(s.style.fg.unwrap_or(theme::TEXT)), Print(s.content))?;
        }
        queue!(out, Print("\n"))?;
    }
    let rows: [(&str, Color, &str); 9] = [
        ("", theme::TEXT, ""),
        ("project workflow  ", theme::FAINT, concat!("v", env!("CARGO_PKG_VERSION"))),
        ("", theme::TEXT, ""),
        ("This folder is not a pwf project yet ", theme::FAINT, "(no pwf\\pwf.json here or above)."),
        ("Run pwf inside a project's folder to manage it, or start one:", theme::TEXT, ""),
        ("", theme::TEXT, ""),
        ("  pwf new      ", theme::MUTED, "create a new project folder"),
        ("  pwf init     ", theme::MUTED, "add pwf to this folder"),
        ("  pwf --help   ", theme::MUTED, "every command"),
    ];
    for (i, (a, b_color, b)) in rows.iter().enumerate() {
        let a_color = if i >= 6 { theme::ACCENT } else { theme::TEXT };
        queue!(out, Print("  "), fg(a_color), Print(a), fg(*b_color), Print(b), Print("\n"))?;
    }
    queue!(out, ResetColor, Print("\n"))?;
    out.flush()?;
    Ok(())
}

#[derive(PartialEq, Clone, Copy)]
enum Pane {
    Workstreams,
    Items,
}

enum Mode {
    Normal,
    Form(Box<Form>),
    Confirm(Confirm),
    Help,
}

enum Confirm {
    Delete(String, String),
    Publish,
}

/// Long jobs run after the screen shows "working", so the user sees why it paused.
enum Job {
    Sync,
    Publish,
}

enum Row {
    Head(&'static str, usize),
    Gap,
    Empty(&'static str),
    Phase(usize),
    Item(usize),
}

struct App {
    root: PathBuf,
    j: Journal,
    stamp: Option<SystemTime>,
    ws: usize,
    row: usize,
    pane: Pane,
    mode: Mode,
    msg: Option<(String, bool)>,
    job: Option<Job>,
    quit: bool,
}

impl App {
    fn new(root: PathBuf) -> Result<App> {
        let j = model::load(&root)?;
        let stamp = stamp(&root);
        Ok(App { root, j, stamp, ws: 0, row: 0, pane: Pane::Items, mode: Mode::Normal, msg: None, job: None, quit: false })
    }

    fn main_loop(&mut self, term: &mut DefaultTerminal) -> Result<()> {
        while !self.quit {
            term.draw(|f| self.draw(f))?;
            if let Some(job) = self.job.take() {
                self.run_job(job);
                continue;
            }
            if event::poll(Duration::from_millis(700))? {
                if let Event::Key(k) = event::read()?
                    && k.kind == KeyEventKind::Press
                {
                    self.key(k);
                }
            } else if stamp(&self.root) != self.stamp {
                self.reload();
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ data

    fn keys(&self) -> Vec<String> {
        self.j.sections.keys().cloned().collect()
    }

    fn key_now(&self) -> Option<String> {
        self.keys().get(self.ws).cloned()
    }

    fn reload(&mut self) {
        match model::load(&self.root) {
            Ok(j) => {
                self.j = j;
                self.stamp = stamp(&self.root);
                self.ws = self.ws.min(self.j.sections.len().saturating_sub(1));
                self.clamp();
            }
            Err(e) => self.err(format!("{e:#}")),
        }
    }

    /// Rows of the right pane: the workstream's phases, open to-dos (soonest due first), recently
    /// done, notes and milestones (newest first).
    fn rows(&self) -> Vec<Row> {
        let Some(key) = self.key_now() else { return Vec::new() };
        let t = today();
        let on = |it: &Item| it.sec.contains(&key) || (it.kind == Kind::Milestone && it.sec.iter().any(|s| s == ALL));
        let idx: Vec<usize> = (0..self.j.items.len()).filter(|&i| on(&self.j.items[i])).collect();
        let it = |i: &usize| &self.j.items[*i];
        let mut open: Vec<usize> = idx.iter().copied().filter(|i| it(i).is_open_todo() && !it(i).is_chase()).collect();
        open.sort_by_key(|i| (it(i).due.clone().unwrap_or_else(|| "9999".into()), it(i).created.clone()));
        let mut chasing: Vec<usize> = idx.iter().copied().filter(|i| it(i).is_chase()).collect();
        chasing.sort_by_key(|i| (it(i).nudge.clone().unwrap_or_else(|| "9999".into()), it(i).asked.clone()));
        let cutoff = day(t - Days::days(DONE_DAYS));
        let mut done: Vec<usize> = idx.iter().copied().filter(|i| it(i).done_on.as_ref().is_some_and(|d| *d >= cutoff)).collect();
        done.sort_by(|a, b| it(b).done_on.cmp(&it(a).done_on));
        let mut notes: Vec<usize> = idx.iter().copied().filter(|i| matches!(it(i).kind, Kind::Note | Kind::Decision)).collect();
        notes.sort_by(|a, b| it(b).date.cmp(&it(a).date));
        let mut miles: Vec<usize> = idx.iter().copied().filter(|i| it(i).kind == Kind::Milestone).collect();
        miles.sort_by(|a, b| it(b).date.cmp(&it(a).date));

        let mut rows = Vec::new();
        let phases = self.j.sections[&key].phases.len();
        if phases > 0 {
            rows.push(Row::Head("Phases", phases));
            rows.extend((0..phases).map(Row::Phase));
        }
        for (title, list) in [("To do", open), ("Chasing", chasing), ("Done, last 14 days", done), ("Notes and decisions", notes), ("Milestones", miles)] {
            if list.is_empty() && title != "To do" {
                continue;
            }
            if !rows.is_empty() {
                rows.push(Row::Gap);
            }
            rows.push(Row::Head(title, list.len()));
            if list.is_empty() {
                rows.push(Row::Empty("Nothing open."));
            }
            rows.extend(list.into_iter().map(Row::Item));
        }
        rows
    }

    fn item_rows(&self) -> Vec<usize> {
        self.rows().into_iter().filter_map(|r| if let Row::Item(i) = r { Some(i) } else { None }).collect()
    }

    fn selected(&self) -> Option<Item> {
        self.item_rows().get(self.row).map(|&i| self.j.items[i].clone())
    }

    fn clamp(&mut self) {
        self.row = self.row.min(self.item_rows().len().saturating_sub(1));
    }

    fn ok(&mut self, m: impl Into<String>) {
        self.msg = Some((m.into(), false));
    }

    fn err(&mut self, m: impl Into<String>) {
        self.msg = Some((m.into(), true));
    }

    /// Run a change through the same path as the commands, keep the selection on the same item.
    fn change(&mut self, cmd: Cmd) {
        let keep = self.selected().map(|it| it.id);
        match apply(&self.root, &self.root, cmd) {
            Ok((msg, warning)) => {
                self.reload();
                if let Some(id) = keep
                    && let Some(p) = self.item_rows().iter().position(|&i| self.j.items[i].id == id)
                {
                    self.row = p;
                }
                match warning {
                    Some(w) => self.err(format!("{msg}; {w}")),
                    None => self.ok(msg),
                }
            }
            Err(e) => self.err(format!("{e:#}")),
        }
    }

    fn run_job(&mut self, job: Job) {
        match job {
            Job::Sync => match git::sync(&self.root) {
                Ok(m) => self.ok(m),
                Err(e) => self.err(format!("{e:#}")),
            },
            Job::Publish => match git::publish(&self.root) {
                Ok((m, url)) => {
                    if !url.is_empty()
                        && let Err(e) = git::open(&url)
                    {
                        self.err(format!("{m} Couldn't open the browser ({e:#}): {url}"));
                    } else {
                        self.ok(m);
                    }
                }
                Err(e) => self.err(format!("{e:#}")),
            },
        }
        self.reload();
    }

    // ------------------------------------------------------------------ keys

    fn key(&mut self, k: KeyEvent) {
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Normal => self.key_normal(k),
            Mode::Help => {}
            Mode::Confirm(c) => {
                if matches!(k.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                    match c {
                        Confirm::Delete(id, _) => self.change(Cmd::Rm { id }),
                        Confirm::Publish => {
                            self.ok("Publishing: syncing with GitHub, committing and pushing...");
                            self.job = Some(Job::Publish);
                        }
                    }
                } else {
                    self.ok("Cancelled.");
                }
            }
            Mode::Form(mut f) => match k.code {
                KeyCode::Esc => self.ok("Cancelled."),
                KeyCode::Enter => match f.to_cmd(&self.j) {
                    Ok(Some(cmd)) => self.change(cmd),
                    Ok(None) => self.ok("Nothing changed."),
                    Err(e) => {
                        f.error = Some(e);
                        self.mode = Mode::Form(f);
                    }
                },
                _ => {
                    f.key(k);
                    self.mode = Mode::Form(f);
                }
            },
        }
    }

    fn key_normal(&mut self, k: KeyEvent) {
        self.msg = None;
        let n_ws = self.j.sections.len();
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Tab | KeyCode::BackTab => {
                self.pane = if self.pane == Pane::Items { Pane::Workstreams } else { Pane::Items };
            }
            KeyCode::Left | KeyCode::Char('h') => self.pane = Pane::Workstreams,
            KeyCode::Right | KeyCode::Char('l') => self.pane = Pane::Items,
            KeyCode::Up | KeyCode::Char('k') => match self.pane {
                Pane::Workstreams => {
                    self.ws = self.ws.saturating_sub(1);
                    self.row = 0;
                }
                Pane::Items => self.row = self.row.saturating_sub(1),
            },
            KeyCode::Down | KeyCode::Char('j') => match self.pane {
                Pane::Workstreams => {
                    self.ws = (self.ws + 1).min(n_ws.saturating_sub(1));
                    self.row = 0;
                }
                Pane::Items => {
                    self.row += 1;
                    self.clamp();
                }
            },
            KeyCode::Home | KeyCode::Char('g') => self.row = 0,
            KeyCode::End | KeyCode::Char('G') => {
                self.row = usize::MAX;
                self.clamp();
            }
            KeyCode::Char('a') => self.open_add(Kind::Todo),
            KeyCode::Char('n') => self.open_add(Kind::Note),
            KeyCode::Char('m') => self.open_add(Kind::Milestone),
            KeyCode::Char('D') => self.open_add(Kind::Decision),
            KeyCode::Char(' ') | KeyCode::Char('x') => match self.selected() {
                Some(it) if it.kind == Kind::Todo => {
                    let id = it.id.clone();
                    self.change(if it.done_on.is_some() { Cmd::Undo { id } } else { Cmd::Done { id, on: None } });
                }
                Some(_) => self.err("Only to-dos can be ticked."),
                None => {}
            },
            KeyCode::Char('e') | KeyCode::Enter => match self.pane {
                Pane::Items => match self.selected() {
                    Some(it) => self.mode = Mode::Form(Box::new(Form::edit(&it))),
                    None => self.err("Nothing selected."),
                },
                Pane::Workstreams => self.open_ws(),
            },
            KeyCode::Char('w') => self.open_ws(),
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(it) = self.selected() {
                    self.mode = Mode::Confirm(Confirm::Delete(it.id.clone(), it.text.clone()));
                }
            }
            KeyCode::Char('s') => {
                self.ok("Syncing with GitHub...");
                self.job = Some(Job::Sync);
            }
            KeyCode::Char('p') => self.mode = Mode::Confirm(Confirm::Publish),
            KeyCode::Char('o') => {
                let path = self.root.join(page::OUT);
                match git::open(&path.to_string_lossy()) {
                    Ok(()) => self.ok(format!("Opened {}.", page::OUT)),
                    Err(e) => self.err(format!("{e:#}")),
                }
            }
            KeyCode::Char('r') => {
                self.reload();
                self.ok("Reloaded.");
            }
            _ => {}
        }
    }

    fn open_add(&mut self, kind: Kind) {
        match self.key_now() {
            Some(key) => self.mode = Mode::Form(Box::new(Form::add(kind, &key))),
            None => self.err("Add a workstream first: pwf ws add \"Title\"."),
        }
    }

    fn open_ws(&mut self) {
        if let Some(key) = self.key_now() {
            let s = &self.j.sections[&key];
            self.mode = Mode::Form(Box::new(Form::ws(&key, &s.title, s.owner.as_deref().unwrap_or(""), &s.stage, &s.short, &s.status)));
        }
    }

    // ------------------------------------------------------------------ drawing

    fn draw(&self, f: &mut Frame) {
        f.render_widget(Block::new().style(Style::new().bg(theme::BG).fg(theme::TEXT)), f.area());
        let area = f.area().inner(Margin::new(1, 0));
        let [title, _, body, foot] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(8), Constraint::Length(1)]).areas(area);
        let [side, _, main] =
            Layout::horizontal([Constraint::Length(self.side_width()), Constraint::Length(2), Constraint::Min(30)]).areas(body);
        let [list, detail] = Layout::vertical([Constraint::Min(5), Constraint::Length(7)]).areas(main);
        let logo = self.logo_fits(side);
        self.draw_title(f, title, !logo);
        self.draw_side(f, side, logo);
        self.draw_items(f, list);
        self.draw_detail(f, detail);
        self.draw_footer(f, foot);
        match &self.mode {
            Mode::Form(form) => form.draw(f),
            Mode::Confirm(c) => draw_confirm(f, c),
            Mode::Help => draw_help(f),
            Mode::Normal => {}
        }
    }

    fn side_width(&self) -> u16 {
        let longest = self.j.sections.values().map(|s| s.title.chars().count()).max().unwrap_or(10);
        (longest as u16 + 14).clamp(32, 44)
    }

    /// The big logo shows only when the left card has room for it and every workstream.
    fn logo_fits(&self, side: Rect) -> bool {
        let inner = side.height.saturating_sub(3) as usize;
        inner >= LOGO.len() + 2 + 2 + self.j.sections.len() + 1 + 5
    }

    /// Left card: the logo (when it fits), the project, its workstreams, and the owner's to-do counts.
    fn draw_side(&self, f: &mut Frame, area: Rect, logo: bool) {
        let block = card(self.pane == Pane::Workstreams).padding(Padding::new(1, 1, 1, 0));
        let mut inner = block.inner(area);
        f.render_widget(block, area);
        if logo {
            let [art, tag, _, rest] =
                Layout::vertical([Constraint::Length(LOGO.len() as u16), Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)])
                    .areas(inner);
            f.render_widget(Paragraph::new(logo_lines()).centered(), art);
            let line = Line::from(vec![
                Span::styled("project workflow", Style::new().fg(theme::TEXT)),
                Span::styled(concat!("  v", env!("CARGO_PKG_VERSION")), Style::new().fg(theme::FAINT)),
            ]);
            f.render_widget(line.centered(), tag);
            inner = rest;
        }
        let [head, _, list, rule, foot] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(5),
        ])
        .areas(inner);
        let w = inner.width as usize;
        let name = Span::styled(self.j.project.name.clone(), Style::new().fg(theme::ACCENT).bold());
        let date = Span::styled(today().format("%a %-d %b").to_string(), muted());
        f.render_widget(row_line(Span::styled("▣ ", Style::new().fg(theme::ACCENT)), vec![name], date, w), head);

        let items: Vec<ListItem> = self
            .j
            .sections
            .iter()
            .map(|(key, s)| {
                let open = self.j.items.iter().filter(|it| it.is_open_todo() && it.sec.contains(key)).count();
                let count = if open > 0 { open.to_string() } else { String::new() };
                row_line(
                    Span::styled("● ", Style::new().fg(stage_color(&s.stage))),
                    vec![Span::styled(format!("{key}  "), Style::new().bold()), Span::raw(s.title.clone())],
                    Span::styled(count, muted()),
                    w,
                )
                .into()
            })
            .collect();
        // The selected workstream is the page being shown, so it stays lit when the focus is on the right.
        let mut st = ListState::default().with_selected(Some(self.ws));
        f.render_stateful_widget(List::new(items).highlight_style(highlight(true)), list, &mut st);

        f.render_widget(Line::styled("─".repeat(w), Style::new().fg(theme::BORDER)), rule);
        f.render_widget(Paragraph::new(self.side_footer()), foot);
    }

    fn side_footer(&self) -> Vec<Line<'static>> {
        let t = today();
        let week = t + Days::days(7);
        let mine: Vec<&Item> = self.j.items.iter().filter(|it| it.is_open_todo() && !it.is_chase()).collect();
        let due = |it: &&Item| it.due.as_deref().and_then(parse_day);
        let overdue = mine.iter().filter(|it| due(it).is_some_and(|d| d < t)).count();
        let this_week = mine.iter().filter(|it| due(it).is_some_and(|d| d >= t && d <= week)).count();
        let chasing: Vec<&Item> = self.j.items.iter().filter(|it| it.is_chase()).collect();
        let past = |d: &Option<String>, inclusive: bool| d.as_deref().and_then(parse_day).is_some_and(|d| if inclusive { d <= t } else { d < t });
        let act = chasing.iter().filter(|it| past(&it.nudge, true) || past(&it.fallback, false)).count();
        let state = Style::new().fg(if overdue > 0 { theme::RED } else { theme::GREEN });
        let act_style = Style::new().fg(if act > 0 { theme::ORANGE } else { theme::MUTED });
        vec![
            Line::styled(format!("{}'s to-dos", self.j.project.owner), muted()),
            Line::styled(format!("● {overdue} overdue"), state),
            Line::styled(format!("{this_week} due this week · {} open", mine.len()), muted()),
            Line::from(vec![Span::styled(format!("chasing {} · ", chasing.len()), muted()), Span::styled(format!("{act} to nudge"), act_style)]),
            Line::styled(format!("Updated {}", ago(self.stamp)), muted()),
        ]
    }

    fn draw_items(&self, f: &mut Frame, area: Rect) {
        let focused = self.pane == Pane::Items;
        let Some(key) = self.key_now() else {
            let text = Paragraph::new("No workstreams yet. Add one: pwf ws add \"Title\"").style(muted());
            f.render_widget(text.block(card(true).padding(Padding::horizontal(1))), area);
            return;
        };
        let s = &self.j.sections[&key];
        let block = card(focused)
            .padding(Padding::horizontal(1))
            .title(Line::styled(format!(" {key} · {} ", s.title), Style::new().fg(theme::TEXT).bold()))
            .title(Line::styled(format!(" {} ", s.short), muted()).right_aligned());
        let inner = block.inner(area);
        f.render_widget(block, area);
        let w = inner.width as usize;
        let t = today();
        let mut sel = None;
        let mut n = 0;
        let lines: Vec<ListItem> = self
            .rows()
            .iter()
            .enumerate()
            .map(|(pos, r)| {
                ListItem::new(match r {
                    Row::Head(h, count) => Line::from(vec![
                        Span::styled(h.to_uppercase(), Style::new().fg(theme::MUTED).bold()),
                        Span::styled(format!("  {count}"), Style::new().fg(theme::FAINT)),
                    ]),
                    Row::Gap => Line::raw(""),
                    Row::Empty(text) => Line::styled(*text, muted()),
                    Row::Phase(i) => phase_line(&s.phases[*i], t, w),
                    Row::Item(i) => {
                        if n == self.row {
                            sel = Some(pos);
                        }
                        n += 1;
                        self.item_line(&self.j.items[*i], t, w)
                    }
                })
            })
            .collect();
        let mut st = ListState::default().with_selected(sel);
        f.render_stateful_widget(List::new(lines).highlight_style(highlight(focused)), inner, &mut st);
    }

    /// One row per item: icon, owner (when it isn't you) and text on the left, cut with "…" so the
    /// date on the right always shows. To-do due dates: red overdue, yellow due within a week.
    fn item_line(&self, it: &Item, t: NaiveDate, width: usize) -> Line<'static> {
        let day_of = |d: &Option<String>| d.as_deref().map(|d| short_day(d, t)).unwrap_or_default();
        match it.kind {
            Kind::Todo if it.done_on.is_some() => row_line(
                Span::styled("✓ ", Style::new().fg(theme::GREEN)),
                vec![num_span(it), Span::styled(it.text.clone(), muted())],
                Span::styled(day_of(&it.done_on), muted()),
                width,
            ),
            Kind::Todo => {
                let icon = if it.ask.is_some() { Span::styled("? ", Style::new().fg(theme::PURPLE)) } else { Span::styled("○ ", muted()) };
                let due_style = match it.due.as_deref().and_then(parse_day) {
                    Some(d) if d < t => Style::new().fg(theme::RED).bold(),
                    Some(d) if d <= t + Days::days(7) => Style::new().fg(theme::YELLOW),
                    _ => muted(),
                };
                let mut left = vec![num_span(it)];
                if let Some(who) = &it.ask {
                    left.push(Span::styled(format!("{who} · "), Style::new().fg(theme::PURPLE)));
                }
                if !it.blocks.is_empty() {
                    left.push(Span::styled(format!("blocks {} · ", it.blocks.join(" ")), Style::new().fg(theme::ORANGE)));
                }
                left.push(Span::raw(it.text.clone()));
                row_line(icon, left, Span::styled(day_of(&it.due), due_style), width)
            }
            Kind::Note => row_line(Span::styled("• ", muted()), vec![Span::raw(it.text.clone())], Span::styled(day_of(&it.date), muted()), width),
            Kind::Decision => {
                let mut left = Vec::new();
                if let Some(who) = &it.who {
                    left.push(Span::styled(format!("{who} · "), Style::new().fg(theme::PURPLE)));
                }
                left.push(Span::raw(it.text.clone()));
                row_line(Span::styled("✦ ", Style::new().fg(theme::ACCENT)), left, Span::styled(day_of(&it.date), muted()), width)
            }
            Kind::Milestone => {
                let ahead = it.date.as_deref().and_then(parse_day).is_some_and(|x| x >= t);
                let approx = if it.approx == Some(true) { "~" } else { "" };
                row_line(
                    Span::styled("◆ ", Style::new().fg(if ahead { theme::YELLOW } else { theme::FAINT })),
                    vec![Span::raw(it.text.clone())],
                    Span::styled(format!("{}{approx}", day_of(&it.date)), muted()),
                    width,
                )
            }
        }
    }

    /// Bottom-right card: the selected item in full (rows above are cut), or the workstream.
    fn draw_detail(&self, f: &mut Frame, area: Rect) {
        let text: Vec<Line> = match (self.pane, self.selected(), self.key_now()) {
            (Pane::Items, Some(it), _) => {
                let mut meta = vec![it.id.clone(), it.kind.word().to_string(), format!("ws {}", it.sec.join(","))];
                if let Some(n) = it.num { meta.insert(0, format!("#{n}")); }
                if let Some(w) = &it.who { meta.push(format!("who {w}")); }
                if let Some(d) = &it.due { meta.push(format!("due {d}")); }
                if let Some(d) = &it.date { meta.push(d.clone()); }
                if let Some(d) = &it.created { meta.push(format!("added {d}")); }
                if let Some(d) = &it.done_on { meta.push(format!("done {d}")); }
                vec![Line::styled(meta.join(" · "), muted()), Line::raw(it.text.clone())]
            }
            (_, _, Some(key)) => {
                let s = &self.j.sections[&key];
                let refs = self.j.refs.iter().filter(|r| r.sec.contains(&key)).count();
                vec![
                    Line::from(vec![
                        Span::styled(format!("{key}  {}", s.title), Style::new().bold()),
                        Span::styled(format!("   ● {}", stage_words(&s.stage)), Style::new().fg(stage_color(&s.stage))),
                    ]),
                    Line::styled(format!("{refs} references · page pwf/pages/{key}.md · w to change the status"), muted()),
                    Line::raw(s.status.clone()),
                ]
            }
            _ => Vec::new(),
        };
        let block = card(false).padding(Padding::horizontal(1));
        f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }).block(block), area);
    }

    /// Top line: the project folder being managed; the tool's name and version too when the big logo
    /// doesn't fit in the left card.
    fn draw_title(&self, f: &mut Frame, area: Rect, badge: bool) {
        let folder = Line::styled(self.root.display().to_string(), muted()).right_aligned();
        if !badge {
            f.render_widget(folder, area);
            return;
        }
        let name = Line::from(vec![
            Span::styled(" pwf ", Style::new().fg(theme::BG).bg(theme::ACCENT).bold()),
            Span::styled("  project workflow", Style::new().fg(theme::TEXT)),
            Span::styled(concat!("  v", env!("CARGO_PKG_VERSION")), Style::new().fg(theme::FAINT)),
        ]);
        let [left, right] = Layout::horizontal([Constraint::Length(name.width() as u16 + 2), Constraint::Min(0)]).areas(area);
        f.render_widget(name, left);
        f.render_widget(folder, right);
    }

    /// Bottom line: a message after a change, otherwise the owner's next due to-do and the main keys.
    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        if let Some((m, error)) = &self.msg {
            let style = Style::new().fg(if *error { theme::RED } else { theme::GREEN });
            f.render_widget(Line::styled(format!(" {m}"), style), area);
            return;
        }
        let keys = [("a", "to-do"), ("n", "note"), ("space", "tick"), ("e", "edit"), ("w", "status"), ("p", "publish"), ("?", "keys"), ("q", "quit")];
        let mut spans = Vec::new();
        for (i, (k, what)) in keys.iter().enumerate() {
            spans.push(Span::styled(if i == 0 { k.to_string() } else { format!("   {k}") }, Style::new().fg(theme::TEXT)));
            spans.push(Span::styled(format!(" {what}"), muted()));
        }
        let hints = Line::from(spans).right_aligned();
        let [left, right] = Layout::horizontal([Constraint::Min(0), Constraint::Length(hints.width() as u16 + 3)]).areas(area);
        f.render_widget(self.next_due(), left);
        f.render_widget(hints, right);
    }

    fn next_due(&self) -> Line<'static> {
        let t = today();
        let next = self
            .j
            .items
            .iter()
            .filter(|it| it.is_open_todo() && !it.is_chase() && it.due.is_some())
            .min_by(|a, b| a.due.cmp(&b.due));
        match next {
            Some(it) => Line::from(vec![
                Span::styled(" next due ", muted()),
                Span::styled(short_day(it.due.as_deref().unwrap_or(""), t), Style::new().fg(theme::TEXT)),
                Span::styled(format!("  {}", it.text), muted()),
            ]),
            None => Line::styled(" nothing due", muted()),
        }
    }
}

fn stamp(root: &Path) -> Option<SystemTime> {
    std::fs::metadata(model::journal_path(root)).and_then(|m| m.modified()).ok()
}

/// How long ago pwf.json last changed, in words.
fn ago(stamp: Option<SystemTime>) -> String {
    let Some(age) = stamp.and_then(|s| s.elapsed().ok()) else { return "unknown".into() };
    match age.as_secs() / 60 {
        0 => "just now".into(),
        m @ 1..=59 => format!("{m} min ago"),
        m @ 60..=1439 => format!("{} h ago", m / 60),
        m => format!("{} d ago", m / 1440),
    }
}

fn stage_color(stage: &str) -> Color {
    match stage {
        "built" => theme::GREEN,
        "progress" => theme::YELLOW,
        _ => theme::FAINT,
    }
}

fn muted() -> Style {
    Style::new().fg(theme::MUTED)
}

/// A rounded card; the accent border marks the focused one.
fn card(focused: bool) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(if focused { theme::ACCENT } else { theme::BORDER }))
}

fn highlight(focused: bool) -> Style {
    if focused { Style::new().bg(theme::SELECT).fg(theme::ACCENT).bold() } else { Style::new().bg(theme::SELECT) }
}

fn phase_line(p: &Phase, t: NaiveDate, width: usize) -> Line<'static> {
    let mut right = format!("{} · {}", p.who, stage_words(&p.stage));
    let dates = phase_dates(p, t);
    if !dates.is_empty() {
        right.push_str(&format!(" · {dates}"));
    }
    if !p.todos.is_empty() {
        right.push_str(&format!(" · {}", p.todos.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(" ")));
    }
    row_line(Span::styled("● ", Style::new().fg(stage_color(&p.stage))), vec![Span::raw(p.name.clone())], Span::styled(right, muted()), width)
}

/// A to-do's `#12 ` in front of its text.
fn num_span(it: &Item) -> Span<'static> {
    Span::styled(it.num_tag(), muted())
}

/// One row `width` columns wide: the icon, then `left` cut with "…" so `right` sits flush right.
/// `right` gets at most half the row.
fn row_line(icon: Span<'static>, left: Vec<Span<'static>>, right: Span<'static>, width: usize) -> Line<'static> {
    let icon_w = icon.content.chars().count();
    let (right, right_w) = cut(vec![right], width / 2);
    let gap = if right_w > 0 { 2 } else { 0 };
    let (mut spans, left_w) = cut(left, width.saturating_sub(icon_w + right_w + gap));
    spans.insert(0, icon);
    let pad = width.saturating_sub(icon_w + left_w + right_w);
    if right_w > 0 {
        spans.push(Span::raw(" ".repeat(pad)));
        spans.extend(right);
    }
    Line::from(spans)
}

/// Keep the spans within `max` characters, ending with "…" when something was cut.
fn cut(spans: Vec<Span<'static>>, max: usize) -> (Vec<Span<'static>>, usize) {
    let mut out = Vec::new();
    let mut used = 0;
    for s in spans {
        let n = s.content.chars().count();
        if used + n <= max {
            used += n;
            out.push(s);
            continue;
        }
        if max > used {
            let kept: String = s.content.chars().take(max - used - 1).collect();
            used = max;
            out.push(Span::styled(format!("{kept}…"), s.style));
        }
        break;
    }
    (out, used)
}

fn popup(f: &mut Frame, w: u16, h: u16, title: &str) -> Rect {
    let a = f.area();
    let w = w.min(a.width.saturating_sub(2));
    let h = h.min(a.height.saturating_sub(2));
    let r = Rect::new(a.x + (a.width - w) / 2, a.y + (a.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    let b = card(true)
        .style(Style::new().bg(theme::RAISED).fg(theme::TEXT))
        .padding(Padding::new(2, 2, 1, 1))
        .title(Line::styled(format!(" {title} "), Style::new().fg(theme::TEXT).bold()));
    let inner = b.inner(r);
    f.render_widget(b, r);
    inner
}

fn draw_confirm(f: &mut Frame, c: &Confirm) {
    let (title, text) = match c {
        Confirm::Delete(id, text) => ("Delete", format!("Delete {id}?\n{text}\n\ny to delete, any other key to keep it")),
        Confirm::Publish => (
            "Publish",
            "Sync with GitHub, then commit the pwf files (pwf\\, index.html, AGENTS.md) on an update branch, push it and open the pull request page.\n\ny to publish, any other key to cancel".to_string(),
        ),
    };
    let inner = popup(f, 74, 10, title);
    f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), inner);
}

fn draw_help(f: &mut Frame) {
    let rows = [
        ("↑ ↓  j k", "move"),
        ("← →  Tab", "switch between workstreams and items"),
        ("a / n / m", "add a to-do / note / milestone to the selected workstream"),
        ("D", "add a decision (what was decided, who, when)"),
        ("space  x", "tick a to-do, or reopen a done one"),
        ("e  Enter", "edit the selected item (on the left: the workstream)"),
        ("d  Del", "delete the selected item (asks first)"),
        ("w", "change the workstream's title, stage and status"),
        ("s", "sync: get the latest from GitHub"),
        ("p", "publish: commit on a branch, push, open the pull request"),
        ("o", "open the team page (index.html) in the browser"),
        ("r", "reload (changes made elsewhere also show up on their own)"),
        ("q  Esc", "quit"),
        ("", ""),
        ("In a form", "Tab / ↑ ↓ next field, Enter save, Esc cancel"),
    ];
    let lines: Vec<Line> = rows
        .iter()
        .map(|(k, v)| Line::from(vec![Span::styled(format!("{k:<12}"), Style::new().fg(theme::ACCENT)), Span::raw(*v)]))
        .collect();
    let inner = popup(f, 82, rows.len() as u16 + 4, "Keys (any key closes)");
    f.render_widget(Paragraph::new(lines), inner);
}

// ------------------------------------------------------------------ forms

enum FormKind {
    Add(Kind),
    Edit(Box<Item>),
    Ws(String),
}

struct Field {
    label: &'static str,
    value: String,
    /// Cursor position in characters.
    cur: usize,
    hint: &'static str,
}

struct Form {
    kind: FormKind,
    fields: Vec<Field>,
    at: usize,
    error: Option<String>,
}

fn field(label: &'static str, value: &str, hint: &'static str) -> Field {
    Field { label, value: value.to_string(), cur: value.chars().count(), hint }
}

impl Form {
    fn add(kind: Kind, key: &str) -> Form {
        let fields = match kind {
            Kind::Todo => vec![
                field("Text", "", ""),
                field("Ask", "", "empty = your own work; or who you are waiting on"),
                field("Due", "", "YYYY-MM-DD, optional"),
                field("Workstreams", key, "e.g. A or A,B"),
            ],
            Kind::Decision => vec![
                field("Text", "", "what was decided"),
                field("Who", "", "who decided, optional"),
                field("Date", &day(today()), "YYYY-MM-DD"),
                field("Workstreams", key, "e.g. A or A,B"),
            ],
            Kind::Note => vec![field("Text", "", ""), field("Date", &day(today()), "YYYY-MM-DD"), field("Workstreams", key, "e.g. A or A,B")],
            Kind::Milestone => vec![
                field("Text", "", ""),
                field("Date", "", "YYYY-MM-DD"),
                field("Workstreams", key, "e.g. A, A,B or ALL"),
            ],
        };
        Form { kind: FormKind::Add(kind), fields, at: 0, error: None }
    }

    fn edit(it: &Item) -> Form {
        let ws = it.sec.join(",");
        let fields = match it.kind {
            Kind::Todo => vec![
                field("Text", &it.text, ""),
                field("Ask", it.ask.as_deref().unwrap_or(""), "empty = your own work; or who you are waiting on"),
                field("Due", it.due.as_deref().unwrap_or(""), "YYYY-MM-DD; empty = no due date"),
                field("Workstreams", &ws, "e.g. A or A,B"),
            ],
            Kind::Decision => vec![
                field("Text", &it.text, ""),
                field("Who", it.who.as_deref().unwrap_or(""), "who decided, optional"),
                field("Date", it.date.as_deref().unwrap_or(""), "YYYY-MM-DD"),
                field("Workstreams", &ws, "e.g. A or A,B"),
            ],
            _ => vec![
                field("Text", &it.text, ""),
                field("Date", it.date.as_deref().unwrap_or(""), "YYYY-MM-DD"),
                field("Workstreams", &ws, if it.kind == Kind::Milestone { "e.g. A, A,B or ALL" } else { "e.g. A or A,B" }),
            ],
        };
        Form { kind: FormKind::Edit(Box::new(it.clone())), fields, at: 0, error: None }
    }

    fn ws(key: &str, title: &str, owner: &str, stage: &str, short: &str, status: &str) -> Form {
        let fields = vec![
            field("Title", title, ""),
            field("Owner", owner, "who owns the workstream"),
            field("Stage", stage, "built, progress or idle"),
            field("Short", short, "a few words for the roadmap row"),
            field("Status", status, "the full status line"),
        ];
        Form { kind: FormKind::Ws(key.to_string()), fields, at: 0, error: None }
    }

    fn get(&self, label: &str) -> String {
        self.fields.iter().find(|f| f.label == label).map(|f| f.value.trim().to_string()).unwrap_or_default()
    }

    fn opt(&self, label: &str) -> Option<String> {
        Some(self.get(label)).filter(|v| !v.is_empty())
    }

    fn ws_list(&self) -> Vec<String> {
        self.get("Workstreams").split(',').map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty()).collect()
    }

    /// The command this form stands for; `None` when an edit changed nothing. Checks the dates
    /// here so a typo keeps the form open; everything else is checked by the command itself.
    fn to_cmd(&self, j: &Journal) -> std::result::Result<Option<Cmd>, String> {
        for label in ["Due", "Date"] {
            if let Some(v) = self.opt(label)
                && parse_day(&v).is_none()
            {
                return Err(format!("{label} must be a date like 2026-10-30"));
            }
        }
        if !matches!(self.kind, FormKind::Ws(_)) && self.get("Text").is_empty() {
            return Err("Text is empty".into());
        }
        Ok(match &self.kind {
            FormKind::Add(kind) => Some(Cmd::Add {
                kind: match kind {
                    Kind::Todo => KindArg::Todo,
                    Kind::Note => KindArg::Note,
                    Kind::Milestone => KindArg::Milestone,
                    Kind::Decision => KindArg::Decision,
                },
                text: self.get("Text"),
                ws: self.ws_list(),
                who: self.opt("Who"),
                due: self.opt("Due"),
                date: self.opt("Date"),
                approx: false,
                until: None,
                chase: ChaseArgs { ask: self.opt("Ask"), ..Default::default() },
                decision: DecisionArgs::default(),
            }),
            FormKind::Edit(it) => {
                let changed = |new: Option<String>, old: &Option<String>| if new != *old { new } else { None };
                let text = Some(self.get("Text")).filter(|t| *t != it.text);
                let ws = Some(self.ws_list()).filter(|w| *w != it.sec);
                let (ask, no_ask, due, no_due, who, date) = if it.kind == Kind::Todo {
                    let ask_new = self.opt("Ask");
                    let due_new = self.opt("Due");
                    (
                        changed(ask_new.clone(), &it.ask),
                        ask_new.is_none() && it.ask.is_some(),
                        changed(due_new.clone(), &it.due),
                        due_new.is_none() && it.due.is_some(),
                        None,
                        None,
                    )
                } else {
                    let who = if it.kind == Kind::Decision { changed(self.opt("Who"), &it.who) } else { None };
                    (None, false, None, false, who, changed(self.opt("Date"), &it.date))
                };
                if text.is_none() && ws.is_none() && ask.is_none() && !no_ask && who.is_none() && due.is_none() && !no_due && date.is_none() {
                    return Ok(None);
                }
                Some(Cmd::Edit {
                    id: it.id.clone(),
                    text,
                    who,
                    due,
                    no_due,
                    date,
                    until: None,
                    no_until: false,
                    ws,
                    chase: ChaseArgs { ask, ..Default::default() },
                    no_ask,
                    no_nudge: false,
                    no_fallback: false,
                    no_blocks: false,
                    decision: DecisionArgs::default(),
                    not_by_default: false,
                })
            }
            FormKind::Ws(key) => {
                let s = &j.sections[key];
                let stage = self.get("Stage").to_lowercase();
                if !STAGES.contains(&stage.as_str()) {
                    return Err(format!("Stage must be one of {}", STAGES.join(", ")));
                }
                let diff = |new: String, old: &str| (new != old && !new.is_empty()).then_some(new);
                let owner = self.get("Owner");
                let owner = (owner != s.owner.as_deref().unwrap_or("")).then_some(owner);
                let f = WsFields { stage: diff(stage, &s.stage), owner, short: diff(self.get("Short"), &s.short), status: diff(self.get("Status"), &s.status) };
                let title = diff(self.get("Title"), &s.title);
                if title.is_none() && f.owner.is_none() && f.stage.is_none() && f.short.is_none() && f.status.is_none() {
                    return Ok(None);
                }
                Some(Cmd::Ws { cmd: WsCmd::Set { key: key.clone(), title, anchor: None, f } })
            }
        })
    }

    fn key(&mut self, k: KeyEvent) {
        self.error = None;
        let n = self.fields.len();
        let f = &mut self.fields[self.at];
        let len = f.value.chars().count();
        let byte = |s: &str, c: usize| s.char_indices().nth(c).map_or(s.len(), |(b, _)| b);
        match k.code {
            KeyCode::Tab | KeyCode::Down => self.at = (self.at + 1) % n,
            KeyCode::BackTab | KeyCode::Up => self.at = (self.at + n - 1) % n,
            KeyCode::Left => f.cur = f.cur.saturating_sub(1),
            KeyCode::Right => f.cur = (f.cur + 1).min(len),
            KeyCode::Home => f.cur = 0,
            KeyCode::End => f.cur = len,
            KeyCode::Backspace if f.cur > 0 => {
                let b = byte(&f.value, f.cur - 1);
                f.value.remove(b);
                f.cur -= 1;
            }
            KeyCode::Delete if f.cur < len => {
                let b = byte(&f.value, f.cur);
                f.value.remove(b);
            }
            KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                f.value.clear();
                f.cur = 0;
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                let b = byte(&f.value, f.cur);
                f.value.insert(b, c);
                f.cur += 1;
            }
            _ => {}
        }
    }

    fn title(&self) -> String {
        match &self.kind {
            FormKind::Add(k) => format!("Add a {}", match k { Kind::Todo => "to-do", Kind::Note => "note", Kind::Milestone => "milestone", Kind::Decision => "decision" }),
            FormKind::Edit(it) => format!("Edit {}", it.id),
            FormKind::Ws(key) => format!("Workstream {key}"),
        }
    }

    fn draw(&self, f: &mut Frame) {
        let h = self.fields.len() as u16 * 2 + 5;
        let inner = popup(f, 86, h, &self.title());
        let label_w = 13u16;
        let mut cursor = None;
        for (i, fld) in self.fields.iter().enumerate() {
            let y = inner.y + i as u16 * 2;
            if y >= inner.y + inner.height {
                break;
            }
            let focused = i == self.at;
            let ls = if focused { Style::new().fg(theme::ACCENT).bold() } else { muted() };
            f.render_widget(Line::styled(format!("{:<12}", fld.label), ls), Rect::new(inner.x, y, label_w, 1));
            let w = inner.width.saturating_sub(label_w) as usize;
            let input = Rect::new(inner.x + label_w, y, w as u16, 1);
            f.render_widget(Block::new().style(Style::new().bg(theme::INPUT)), input);
            // Scroll long values so the cursor stays in view (one column kept for the cursor).
            let shown_w = w.saturating_sub(2);
            let start = fld.cur.saturating_sub(shown_w.saturating_sub(1));
            let shown: String = fld.value.chars().skip(start).take(shown_w).collect();
            let line = if fld.value.is_empty() && !fld.hint.is_empty() {
                Line::styled(format!(" {}", fld.hint), Style::new().fg(theme::FAINT).italic())
            } else {
                Line::raw(format!(" {shown}"))
            };
            f.render_widget(line, input);
            if focused {
                cursor = Some(Position::new(input.x + 1 + (fld.cur - start) as u16, y));
            }
            if !fld.hint.is_empty() && !fld.value.is_empty() && focused && y + 1 < inner.y + inner.height {
                f.render_widget(Line::styled(fld.hint, muted()), Rect::new(input.x + 1, y + 1, w as u16, 1));
            }
        }
        let bottom = Rect::new(inner.x, inner.y + inner.height.saturating_sub(1), inner.width, 1);
        let help = match &self.error {
            Some(e) => Line::styled(e.clone(), Style::new().fg(theme::RED)),
            None => Line::styled("Enter save · Tab next field · Esc cancel", muted()),
        };
        f.render_widget(help, bottom);
        if let Some(p) = cursor {
            f.set_cursor_position(p);
        }
    }
}
