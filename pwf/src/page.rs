//! `index.html`: one self-contained, read-only page for the owner. A purple header (project name, search,
//! the build date) over a sidebar (Home, Roadmap, Workstreams with each one listed, To-dos, Memory: Chats,
//! Emails, Meeting notes, Decisions, Risks, Reference; "built by pwf" at the foot) beside the views: Home (the executive
//! definition, done this week, blocked, the roadmap with held-up steps and dependency arrows, overview.md),
//! one page per workstream (Overview tab with the page intro and to-dos, notes and decisions, one tab per
//! `## ` section, files and links), all to-dos (To do, Chasing, Done, filtered by workstream), the decision
//! log, Risks (risks.md), Reference (reference.md) and Memory (project notes, meeting notes, chats, emails).
//! Every page ends with a footer: where the project is on this computer.
//! Styles, the Geist font and the script are compiled into the binary; the data is baked in as JSON.
//! Meeting notes, chats and emails go to separate gitignored files the page loads (`PRIVATE`).

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};
use chrono::NaiveDate;
use pulldown_cmark::{html, Options, Parser};
use serde_json::json;

use crate::model::{day, parse_day, phase_dates, short_day, stage_words, Journal, Kind, Phase, Ref, RefKind, Section, DIR};
use crate::refs;

pub const OUT: &str = "index.html";
/// Marks a page pwf wrote, so pwf never overwrites someone else's index.html.
const GENERATOR: &str = r#"<meta name="generator" content="pwf">"#;
const CSS: &str = include_str!("../assets/page.css");
const JS: &str = include_str!("../assets/page.js");
// Workstream anchors are checked against `model::RESERVED_ANCHORS`, the ids used below and in page.js.
/// Folders that may quote people (gitignored, never inside `index.html`): each build writes its notes
/// to a script inside the folder, which the page loads. (folder, script, the global it sets)
pub const PRIVATE: [(&str, &str, &str); 3] =
    [("meetings", ".pwf-meetings.js", "PWF_MEETINGS"), ("chats", ".pwf-chats.js", "PWF_CHATS"), ("emails", ".pwf-emails.js", "PWF_EMAILS")];
const NOTE_TEXT_EXT: [&str; 4] = ["md", "txt", "vtt", "srt"];
/// Longer notes are cut here (a transcript of a long meeting is still well under this).
const NOTE_MAX: usize = 512 * 1024;
const GITHUB_SVG: &str = r#"<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"/></svg>"#;
/// The header mark: sparkles ("AI assisted"), Material Design Icons `creation` (Apache 2.0), as in Nerd Fonts' `nf-md-creation`.
const ICON_AI: &str = r#"<svg class="mark" viewBox="0 0 24 24" aria-hidden="true"><path d="M19,1L17.74,3.75L15,5L17.74,6.26L19,9L20.25,6.26L23,5L20.25,3.75M9,4L6.5,9.5L1,12L6.5,14.5L9,20L11.5,14.5L17,12L11.5,9.5M19,15L17.74,17.74L15,19L17.74,20.25L19,23L20.25,20.25L23,19L20.25,17.74"/></svg>"#;
/// Sidebar icons: 24-unit stroke paths (styled by `.ico` in page.css).
const ICON_CHEVRON: &str = r#"<svg class="chev" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>"#;
/// Free-form pages `pwf/pages/<id>.md`, each its own view with a link under Memory when the file
/// exists: (view id and file stem, link label). Each file carries its own title.
const DOC_PAGES: [(&str, &str); 2] = [("risks", "Risks"), ("reference", "Reference")];
const ICON_SEARCH: &str = r#"<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>"#;
/// Geist (SIL Open Font License 1.1), Latin, variable weight: embedded so the page looks the same
/// on every machine, offline included.
const GEIST: &[u8] = include_bytes!("../assets/fonts/geist-latin-wght.woff2");
/// Files shown inside the page (folded) rather than as a link. Bigger ones are linked.
const EMBED_EXT: [&str; 10] = ["sql", "py", "r", "ps1", "sh", "cmd", "bat", "js", "ts", "txt"];
const EMBED_MAX: u64 = 300 * 1024;
const KIND_ORDER: [(RefKind, &str); 6] = [
    (RefKind::Sql, "SQL"),
    (RefKind::Script, "Scripts"),
    (RefKind::Doc, "Documents and folders"),
    (RefKind::Table, "Tables"),
    (RefKind::Dashboard, "Dashboards"),
    (RefKind::Link, "Links"),
];

/// Write `index.html` unless it exists and wasn't written by pwf. Meeting notes and chats go to their own files first.
pub fn write(root: &Path, j: &Journal, today: NaiveDate) -> Result<()> {
    for (folder, script, global) in PRIVATE {
        write_private(root, folder, script, global)?;
    }
    let path = root.join(OUT);
    if let Ok(old) = std::fs::read_to_string(&path)
        && !old.contains(GENERATOR)
    {
        bail!("{OUT} exists and was not made by pwf, so it was left alone (move it, then run `pwf build`)");
    }
    let page = render(root, j, today)?;
    if std::fs::read_to_string(&path).ok().as_deref() != Some(page.as_str()) {
        std::fs::write(&path, page).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

/// `pwf/<folder>/<script>`: every note in `pwf/<folder>/` (gitignored), newest first, for the page's
/// Meetings & chats view and search. The page loads it with a script tag, so the text never goes
/// into `index.html`, which is committed and published. No folder: nothing written. No notes: removed.
fn write_private(root: &Path, folder: &str, script: &str, global: &str) -> Result<()> {
    let dir = root.join(DIR).join(folder);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(());
    };
    let out = dir.join(script);
    let mut notes: Vec<(String, String, serde_json::Value)> = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = e.metadata() else { continue };
        if name.starts_with('.') || !meta.is_file() {
            continue;
        }
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
        let (date, title) = match stem.get(..10).and_then(parse_day) {
            Some(d) => (day(d), stem[10..].trim_start_matches([' ', '-', '_']).to_string()),
            None => {
                let modified = meta.modified().map(chrono::DateTime::<chrono::Local>::from).map(|t| day(t.date_naive()));
                (modified.unwrap_or_default(), stem.to_string())
            }
        };
        let ext = name.rsplit_once('.').map(|(_, x)| x.to_lowercase()).unwrap_or_default();
        let mut note = json!({ "file": name, "date": date, "title": if title.is_empty() { stem } else { title.as_str() } });
        if NOTE_TEXT_EXT.contains(&ext.as_str())
            && let Ok(bytes) = std::fs::read(e.path())
        {
            let mut text = String::from_utf8_lossy(&bytes).into_owned();
            if text.len() > NOTE_MAX {
                let mut cut = NOTE_MAX;
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                text.truncate(cut);
                note["cut"] = true.into();
            }
            note["text"] = text.into();
        }
        notes.push((date, name, note));
    }
    if notes.is_empty() {
        if out.exists() {
            std::fs::remove_file(&out).with_context(|| format!("removing {}", out.display()))?;
        }
        return Ok(());
    }
    notes.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let list: Vec<serde_json::Value> = notes.into_iter().map(|(_, _, n)| n).collect();
    let js = format!(
        "// Generated by pwf from pwf/{folder}/ on every build. Stays on this machine (the folder is gitignored).\nwindow.{global} = {};\n",
        serde_json::to_string(&list)?.replace("</", "<\\/")
    );
    if std::fs::read_to_string(&out).ok().as_deref() != Some(js.as_str()) {
        std::fs::write(&out, js).with_context(|| format!("writing {}", out.display()))?;
    }
    Ok(())
}

pub fn render(root: &Path, j: &Journal, today: NaiveDate) -> Result<String> {
    let name = esc(&j.project.name);
    let owner = esc(&j.project.owner);
    let mut docs = Vec::new();
    for (id, label) in DOC_PAGES {
        let path = root.join(DIR).join("pages").join(format!("{id}.md"));
        if path.exists() {
            let md = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            docs.push((id, label, markdown(root, &format!("pages/{id}.md"), &md)?));
        }
    }
    let about = about(j, today);
    let footer = footer(root);
    let updated = esc(&short_day(&day(today), today));
    let doc_links: String = docs
        .iter()
        .map(|(id, label, _)| format!(r##"<a href="#{id}" data-tab="{id}"><span class="nl">{label}</span></a>"##))
        .collect::<Vec<_>>()
        .join("\n        ");
    let github = crate::git::repo_web(root).map_or(String::new(), |u| {
        format!(r#"<a class="gh" href="{}" target="_blank" rel="noopener" title="The project on GitHub" aria-label="The project on GitHub">{GITHUB_SVG}</a>"#, esc(&u))
    });
    let pwf_dir = std::path::absolute(root.join(DIR)).unwrap_or_else(|_| root.join(DIR));
    let mut o = String::with_capacity(128 * 1024);
    let _ = write!(
        o,
        r##"<!doctype html>
<html lang="en"><head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
{GENERATOR}
<title>{name}</title>
<!-- Generated by pwf from pwf/pwf.json and pwf/pages/. Don't edit: change the project with pwf commands, then pwf build. -->
<script>document.documentElement.className = "js";</script>
<style>
@font-face {{ font-family:"Geist"; src:url(data:font/woff2;base64,{font}) format("woff2"); font-weight:100 900; font-display:swap; }}
{CSS}</style>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="top">
  <a class="name" href="#overview">{ICON_AI}{name}</a>
  <button type="button" class="search" data-search aria-label="Search everything (Ctrl K)">{ICON_SEARCH}<span class="sb-text">Search to-dos, notes, chats, emails, meetings…</span><kbd>Ctrl K</kbd></button>
  <div class="upd">Updated {updated}</div>
</header>
<aside class="side">
  <nav class="nav" aria-label="Project">
    <a href="#overview" data-tab="overview"><span class="pad"></span><span class="nl">Home</span></a>
    <a href="#timeline" data-tab="timeline"><span class="pad"></span><span class="nl">Roadmap</span></a>
    <details class="sgrp" open>
      <summary>{ICON_CHEVRON}<span class="nl">Workstreams</span><span class="cnt">{ws_count}</span></summary>
      <div class="rail" role="group" aria-label="Workstreams">
"##,
        font = base64(GEIST),
        ws_count = j.sections.len(),
    );
    for (key, s) in &j.sections {
        let _ = writeln!(
            o,
            r##"    <a href="#{}"><i class="dot {}" title="{}"></i><span class="key">{}</span><span class="rt">{}</span><span data-count="{}"></span></a>"##,
            esc(&s.anchor),
            esc(&s.stage),
            esc(&s.status),
            esc(key),
            esc(&s.title),
            esc(key)
        );
    }
    if j.sections.is_empty() {
        o += "    <p class=\"jempty\">No workstream yet.</p>\n";
    }
    let _ = write!(
        o,
        r##"      </div>
    </details>
    <a href="#todo" data-tab="todo"><span class="pad"></span><span class="nl">To-dos</span><span data-count=""></span></a>
    <details class="sgrp" open>
      <summary>{ICON_CHEVRON}<span class="nl">Memory</span></summary>
      <div class="subs" role="group" aria-label="Memory">
        <a href="#chats" data-tab="chats"><span class="nl">Chats</span></a>
        <a href="#emails" data-tab="emails"><span class="nl">Emails</span></a>
        <a href="#meeting-notes" data-tab="meeting-notes"><span class="nl">Meeting notes</span></a>
        <a href="#decisions" data-tab="decisions"><span class="nl">Decisions</span></a>
        {doc_links}
      </div>
    </details>
  </nav>
  <div class="side-foot">
    <p class="built-by">Built by <a href="https://github.com/windseeker5/kdai-kit" target="_blank" rel="noopener">pwf</a>{github}</p>
  </div>
</aside>
<div class="content">
<main id="main" tabindex="-1">

<section class="view" id="overview" data-view="overview">
{about}  <div class="cols">
    <section id="done-week">
      <h2>Done this week <span class="n"></span></h2>
      <p class="hint"></p>
      <ul class="hlist done"></ul>
    </section>
    <section id="blocked">
      <h2>Blocked <span class="n"></span></h2>
      <p class="hint">What {owner} is waiting on, next action first</p>
      <ul class="hlist stuck"></ul>
    </section>
  </div>
  <section class="road" id="timeline" aria-labelledby="roadmap-h">
    <h2 id="roadmap-h">Roadmap</h2>
    <p class="hint" id="roadmap-sub"></p>
    <div id="timeline-figure"></div>
  </section>
"##
    );
    // Full width: overview pages carry tiles and tables; paragraphs keep their 72ch.
    let overview = root.join(DIR).join("pages").join("overview.md");
    if overview.exists() {
        let md = std::fs::read_to_string(&overview).with_context(|| format!("reading {}", overview.display()))?;
        o += &markdown(root, "pages/overview.md", &md)?;
    }
    o += r##"</section>

<section class="view" id="workstreams" data-view="workstreams">
"##;
    if j.sections.is_empty() {
        o += "  <p class=\"jempty\">No workstream yet.</p>\n";
    }
    for (key, s) in &j.sections {
        o += &pane(root, j, key, s, today)?;
    }
    let page = json!({ "pwf_dir": pwf_dir.display().to_string() });
    let private_scripts: String =
        PRIVATE.iter().map(|(folder, script, _)| format!("<script src=\"{DIR}/{folder}/{script}\"></script>\n")).collect();
    let data = json!({ "project": j.project, "sections": j.sections, "items": j.items, "page": page });
    let data = serde_json::to_string(&data)?.replace("</", "<\\/");
    let doc_views: String = docs
        .into_iter()
        .map(|(id, _, html)| format!("<section class=\"view doc\" id=\"{id}\" data-view=\"{id}\">\n{html}</section>\n\n"))
        .collect();
    let _ = write!(
        o,
        r##"</section>

<section class="view" id="todo" data-view="todo">
  <div class="hero"><h1>All to-dos</h1><p class="sub">Every to-do is {owner}'s: work to do, or a chase (getting something from someone, with a nudge date and a fallback). Pick a workstream to see only its to-dos.</p></div>
  <div id="todo-all"></div>
</section>

<section class="view" id="decisions" data-view="decisions">
  <div class="hero"><h1>Decisions</h1><p class="sub">What was decided, by whom, when and where, newest first; including what {owner} went ahead with when nobody answered by the fallback day.</p></div>
  <div id="decisions-box"></div>
</section>

{doc_views}<section class="view" id="meetings" data-view="meetings">
  <div class="hero"><h1>Memory</h1><p class="sub">Project notes, meeting notes, chats and emails, newest first. Meeting notes (<code>pwf/meetings/</code>), chats (<code>pwf/chats/</code>) and emails (<code>pwf/emails/</code>) stay on {owner}'s machine: those folders are never committed or published.</p><div class="add-slot" data-add></div></div>
  <div id="meetings-box"></div>
</section>

</main>
{footer}
</div>
<script type="application/json" id="pwf-data">{data}</script>
{private_scripts}<script>
{JS}</script>
</body></html>
"##
    );
    Ok(o)
}

/// The executive definition at the top of Home: the goal, then owner, launch date (the project's launch
/// milestone) and workstream count, then a link to the full definition. Missing parts are left out.
fn about(j: &Journal, today: NaiveDate) -> String {
    let p = &j.project;
    let mut o = String::from("  <section class=\"about\" aria-label=\"About this project\">\n");
    if !p.goal.trim().is_empty() {
        let _ = writeln!(o, "    <p class=\"goal\">{}</p>", esc(p.goal.trim()));
    }
    let mut facts = vec![("Owner".to_string(), p.owner.clone())];
    let launch = p.launch.as_deref().and_then(|id| j.items.iter().find(|it| it.id == id && it.kind == Kind::Milestone));
    if let Some((it, date)) = launch.and_then(|it| it.date.as_deref().map(|d| (it, d))) {
        let label = it.text.split_once(':').map(|(a, _)| a.trim()).filter(|a| !a.is_empty() && a.chars().count() <= 30).unwrap_or("Launch");
        facts.push((label.to_string(), short_day(date, today)));
    }
    facts.push(("Workstreams".into(), j.sections.len().to_string()));
    o += "    <dl>\n";
    for (k, v) in &facts {
        let _ = writeln!(o, "      <div><dt>{}</dt><dd>{}</dd></div>", esc(k), esc(v));
    }
    o += "    </dl>\n";
    if let Some(d) = p.definition.as_deref() {
        let ext = if d.starts_with('#') { "" } else { r#" target="_blank" rel="noopener""# };
        let _ = writeln!(o, "    <a href=\"{}\"{ext}>Full definition: scope, how it is measured, glossary</a>", esc(d));
    }
    o += "  </section>\n";
    o
}

/// The page footer, on every page: where the project lives on this computer.
fn footer(root: &Path) -> String {
    let here = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    let here = here.display().to_string();
    format!("<footer class=\"where\">\n  <b>On this computer</b><span><code>{}</code></span>\n</footer>", esc(here.strip_prefix(r"\\?\").unwrap_or(&here)))
}

/// Standard base64 with padding (RFC 4648), for the embedded font.
fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                s.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// A workstream page: path back home, header (key, title, status, phases), then tabs. The first tab,
/// Overview, holds the page's intro and its to-dos and notes; each `## ` section of the page is a tab;
/// files and links come last.
fn pane(root: &Path, j: &Journal, key: &str, s: &Section, today: NaiveDate) -> Result<String> {
    let page_rel = format!("pages/{key}.md");
    let page_path = root.join(DIR).join(&page_rel);
    let md = if page_path.exists() {
        std::fs::read_to_string(&page_path).with_context(|| format!("reading {}", page_path.display()))?
    } else {
        String::new()
    };
    let (intro, subs) = split_page(&md);
    let refs: Vec<&Ref> = j.refs.iter().filter(|r| r.sec.iter().any(|k| k == key)).collect();

    // A page with its own tabs shows the description in the header and has no Overview tab, no
    // phase list (the roadmap has them) and no to-do journal (the To-do and Notes tabs have them).
    let tabbed = !subs.is_empty();
    let phases = if s.phases.is_empty() || tabbed {
        String::new()
    } else {
        let parts: Vec<String> = s.phases.iter().map(|p| phase_part(p, today)).collect();
        format!("    <p class=\"phases\">{}</p>\n", parts.join(""))
    };
    let status = if s.status.trim().is_empty() { &s.short } else { &s.status };
    let owner = s.owner.as_deref().map_or(String::new(), |o| format!("<span class=\"ws-owner\">Owner: {}</span>", esc(o)));
    let status_line = if tabbed {
        format!("    <p class=\"ws-status\"><span>{owner}</span></p>\n")
    } else {
        let sep = if owner.is_empty() { "" } else { " · " };
        format!("    <p class=\"ws-status\"><i class=\"dot {}\"></i><span>{owner}{sep}{}</span></p>\n", esc(&s.stage), esc(status))
    };
    let lead = if tabbed && !intro.trim().is_empty() {
        format!("    <div class=\"ws-intro\">{}</div>\n", markdown(root, &page_rel, &intro)?)
    } else {
        String::new()
    };
    let mut o = String::new();
    let _ = write!(
        o,
        r##"<section class="pane" id="{anchor}">
  <p class="crumb"><a href="#overview">Home</a><span aria-hidden="true">/</span>Workstream {k}</p>
  <header class="ws-head">
    <div class="ws-t"><span class="key big">{k}</span><h1 class="ws-title">{title}</h1></div>
{status_line}{lead}{phases}  </header>
  <div class="details">
"##,
        anchor = esc(&s.anchor),
        k = esc(key),
        title = esc(&s.title),
    );
    if !tabbed {
        let _ = writeln!(o, "    <section class=\"sub-pane\" data-label=\"Overview\"><h2 class=\"tab-title\">Overview</h2>");
        if !intro.trim().is_empty() {
            let _ = writeln!(o, "    <div class=\"detail-top\">{}</div>", markdown(root, &page_rel, &intro)?);
        }
        let _ = writeln!(o, "    <div class=\"journal\" data-sec=\"{}\"></div>\n    </section>", esc(key));
    }
    // A `## Files and links` section is not a tab of its own: it becomes the files-and-links tab,
    // replacing the list of attached references (still listed by `pwf refs`).
    let is_files = |l: &str| l.trim().eq_ignore_ascii_case("Files and links");
    let files_md = match subs.iter().find(|(l, _)| is_files(l)) {
        Some((_, body)) => markdown(root, &page_rel, body)?,
        None => String::new(),
    };
    for (label, body) in subs.iter().filter(|(l, _)| !is_files(l)) {
        let _ = writeln!(
            o,
            "    <section class=\"sub-pane\" data-label=\"{l}\"><h2 class=\"tab-title\">{l}</h2>\n{}</section>",
            markdown(root, &page_rel, body)?,
            l = esc(label)
        );
    }
    if !refs.is_empty() || !files_md.is_empty() {
        let lead = if files_md.is_empty() { String::new() } else { format!("<div class=\"files-lead\">{files_md}</div>\n") };
        let list = if refs.is_empty() || !files_md.is_empty() { String::new() } else { files_and_links(root, &refs) };
        let _ = writeln!(o, "    <section class=\"sub-pane refs\" id=\"{}-files\" data-label=\"Files and links\"><h2 class=\"tab-title\">Files and links</h2>\n{lead}{list}</section>", esc(&s.anchor));
    }
    o += "  </div>\n</section>\n";
    Ok(o)
}

/// `Dashboard · reporting team · In progress (to about Oct 30) · #12 #15`, with a stage dot.
fn phase_part(p: &Phase, today: NaiveDate) -> String {
    let when = match p.stage.as_str() {
        "built" => String::new(),
        "progress" => p.end.as_deref().map_or(String::new(), |d| {
            format!(" (to {}{})", if p.approx == Some(true) { "about " } else { "" }, short_day(d, today))
        }),
        _ => match phase_dates(p, today) {
            d if d.is_empty() => String::new(),
            d => format!(" ({d})"),
        },
    };
    let words = stage_words(&p.stage);
    let stage = words[..1].to_uppercase() + &words[1..];
    let todos: String = p.todos.iter().map(|n| format!(" #{n}")).collect();
    let todos = if todos.is_empty() { todos } else { format!(" ·{todos}") };
    format!(
        r#"<span class="ph"><i class="dot {}"></i>{} · {} · {stage}{}{}</span>"#,
        esc(&p.stage),
        esc(&p.name),
        esc(&p.who),
        esc(&when),
        esc(&todos)
    )
}

/// A workstream page: the `# Title` line is dropped (the header shows it); text before the first
/// `## ` heading goes above the to-dos; each `## ` section becomes a tab.
fn split_page(md: &str) -> (String, Vec<(String, String)>) {
    let mut intro = String::new();
    let mut subs: Vec<(String, String)> = Vec::new();
    let mut fence: Option<&str> = None;
    let mut seen_text = false;
    for line in md.lines() {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
        } else if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(&t[..3]);
        } else if !seen_text && t.starts_with("# ") {
            seen_text = true;
            continue;
        } else if let Some(h) = line.strip_prefix("## ") {
            subs.push((h.trim().trim_end_matches('#').trim().to_string(), String::new()));
            continue;
        }
        if !t.is_empty() {
            seen_text = true;
        }
        let target = match subs.last_mut() {
            Some((_, body)) => body,
            None => &mut intro,
        };
        target.push_str(line);
        target.push('\n');
    }
    (intro, subs)
}

/// Markdown to HTML (raw HTML passes through), then `<!--@block:name-->` becomes `pwf/blocks/name.html`.
fn markdown(root: &Path, source: &str, md: &str) -> Result<String> {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_FOOTNOTES;
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(md, opts));
    const OPEN: &str = "<!--@block:";
    let mut res = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(i) = rest.find(OPEN) {
        res.push_str(&rest[..i]);
        let after = &rest[i + OPEN.len()..];
        let Some(end) = after.find("-->") else {
            bail!("{source}: unclosed {OPEN}");
        };
        let name = after[..end].trim();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) || name.contains("..") {
            bail!("{source}: bad block name {name:?}");
        }
        let path = root.join(DIR).join("blocks").join(format!("{name}.html"));
        let block = std::fs::read_to_string(&path).with_context(|| format!("{source}: block {name} not found ({})", path.display()))?;
        res.push_str(&block);
        rest = &after[end + 3..];
    }
    res.push_str(rest);
    Ok(res)
}

fn files_and_links(root: &Path, refs: &[&Ref]) -> String {
    let mut o = String::new();
    for (kind, label) in KIND_ORDER {
        let mut group: Vec<&&Ref> = refs.iter().filter(|r| r.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        group.sort_by(|a, b| a.target.cmp(&b.target));
        let _ = writeln!(o, "<h3>{label}</h3><ul>");
        for r in group {
            let _ = write!(o, r#"<li data-ref="{}">"#, esc(&r.id));
            o += &ref_item(root, r);
            o += "</li>\n";
        }
        o += "</ul>\n";
    }
    o
}

fn ref_item(root: &Path, r: &Ref) -> String {
    let what = format!(r#"<span class="what">{}</span>"#, esc(&r.what));
    match r.kind {
        RefKind::Table => format!(r#"<div class="rt"><code>{}</code>{what}</div>"#, esc(&r.target)),
        RefKind::Dashboard | RefKind::Link => {
            let host = r.target.split("://").nth(1).and_then(|s| s.split('/').next()).unwrap_or("");
            format!(r#"<div class="rt"><a href="{}" target="_blank" rel="noopener">{}</a><span class="muted">{}</span></div>"#, esc(&r.target), esc(&r.what), esc(host))
        }
        _ => {
            let path = refs::file_path(root, &r.target);
            if !path.exists() {
                return format!(r#"<div class="rt"><code>{}</code>{what}<span class="gone">missing</span></div>"#, esc(&r.target));
            }
            if path.is_dir() {
                let mut o = format!(r#"<div class="rt"><code>{}/</code>{what}</div><ul class="files">"#, esc(&r.target));
                let inside = Path::new(&r.target).is_relative();
                for f in refs::files_in(&path) {
                    let rel = format!("{}/{f}", r.target.trim_end_matches('/'));
                    let _ = write!(o, "<li>{}</li>", file_entry(&path.join(&f), &rel, &f, "", inside));
                }
                o += "</ul>";
                return o;
            }
            file_entry(&path, &r.target, &r.target, &what, Path::new(&r.target).is_relative())
        }
    }
}

/// Text files up to EMBED_MAX are shown folded; the rest are linked when inside the project.
fn file_entry(path: &Path, target: &str, label: &str, what: &str, inside: bool) -> String {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let small = std::fs::metadata(path).is_ok_and(|m| m.len() <= EMBED_MAX);
    if EMBED_EXT.contains(&ext.as_str())
        && small
        && let Ok(text) = std::fs::read_to_string(path)
    {
        return format!(r#"<details class="sql"><summary><code>{}</code> {what}</summary><pre>{}</pre></details>"#, esc(label), esc(&text));
    }
    if inside {
        format!(r#"<div class="rt"><a href="{}"><code>{}</code></a>{what}</div>"#, url_path(target), esc(label))
    } else {
        format!(r#"<div class="rt"><code>{}</code>{what}</div>"#, esc(label))
    }
}

/// A relative file path as an href: everything but unreserved characters and `/` percent-encoded.
fn url_path(p: &str) -> String {
    let mut s = String::with_capacity(p.len());
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            s.push(b as char);
        } else {
            let _ = write!(s, "%{b:02X}");
        }
    }
    s
}

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_splits_into_intro_and_tabs_ignoring_fenced_headings() {
        let md = "# Title\n\nIntro line.\n\n## Method\nStep one.\n```sql\n## not a tab\n```\n## Read before using ##\nCaveat.\n";
        let (intro, subs) = split_page(md);
        assert_eq!(intro.trim(), "Intro line.");
        assert_eq!(subs.len(), 2);
        assert_eq!(subs[0].0, "Method");
        assert!(subs[0].1.contains("## not a tab"));
        assert_eq!(subs[1].0, "Read before using");
    }

    /// A throwaway project folder with an empty journal.
    fn project(tag: &str) -> (std::path::PathBuf, Journal) {
        let root = std::env::temp_dir().join(format!("pwf-page-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(DIR).join("pages")).unwrap();
        std::fs::create_dir_all(root.join(DIR).join("meetings")).unwrap();
        std::fs::create_dir_all(root.join(DIR).join("chats")).unwrap();
        let j: Journal = serde_json::from_str(r#"{"project":{"name":"Test","goal":"","owner":"Ken"},"sections":{},"items":[]}"#).unwrap();
        (root, j)
    }

    #[test]
    fn meeting_notes_and_chats_go_to_their_own_files_never_into_the_page() {
        let (root, j) = project("private");
        let day = NaiveDate::from_ymd_opt(2026, 10, 27).unwrap();
        let meetings = root.join(DIR).join("meetings");
        let chats = root.join(DIR).join("chats");
        std::fs::write(meetings.join("2026-10-20 Kickoff.md"), "Secret quote </script> from the kickoff").unwrap();
        std::fs::write(meetings.join("2026-10-25 Review.txt"), "Second meeting text").unwrap();
        std::fs::write(chats.join("2026-10-26 Web team.md"), "Chat line someone wrote").unwrap();
        write(&root, &j, day).unwrap();
        let page = std::fs::read_to_string(root.join(OUT)).unwrap();
        let js = std::fs::read_to_string(meetings.join(".pwf-meetings.js")).unwrap();
        let chat_js = std::fs::read_to_string(chats.join(".pwf-chats.js")).unwrap();
        assert!(!page.contains("Secret quote") && !page.contains("Second meeting") && !page.contains("Chat line"));
        assert!(page.contains(r#"<script src="pwf/meetings/.pwf-meetings.js">"#));
        assert!(page.contains(r#"<script src="pwf/chats/.pwf-chats.js">"#));
        assert!(js.contains("window.PWF_MEETINGS") && js.contains("Secret quote <\\/script>") && !js.contains("</script>"));
        assert!(js.find("Review").unwrap() < js.find("Kickoff").unwrap(), "newest first");
        assert!(chat_js.contains("window.PWF_CHATS") && chat_js.contains("Chat line someone wrote") && !js.contains("Chat line"));
        for f in ["2026-10-20 Kickoff.md", "2026-10-25 Review.txt"] {
            std::fs::remove_file(meetings.join(f)).unwrap();
        }
        std::fs::remove_file(chats.join("2026-10-26 Web team.md")).unwrap();
        write(&root, &j, day).unwrap();
        assert!(!meetings.join(".pwf-meetings.js").exists(), "removed when the folder has no notes");
        assert!(!chats.join(".pwf-chats.js").exists(), "removed when the folder has no chats");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reference_view_only_when_reference_page_exists() {
        let (root, j) = project("reference");
        let day = NaiveDate::from_ymd_opt(2026, 10, 27).unwrap();
        let page = render(&root, &j, day).unwrap();
        assert!(!page.contains(r##"href="#reference""##) && !page.contains(r#"id="reference""#));
        std::fs::write(root.join(DIR).join("pages").join("reference.md"), "## Glossary\n\nA word.\n").unwrap();
        let page = render(&root, &j, day).unwrap();
        assert!(page.contains(r##"href="#reference" data-tab="reference""##));
        assert!(page.contains(r#"id="reference" data-view="reference""#) && page.contains("A word."));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn risks_view_only_when_risks_page_exists_and_listed_before_reference() {
        let (root, j) = project("risks");
        let day = NaiveDate::from_ymd_opt(2026, 10, 27).unwrap();
        assert!(!render(&root, &j, day).unwrap().contains(r#"id="risks""#));
        std::fs::write(root.join(DIR).join("pages").join("risks.md"), "# Risks\n\nR1. Late data.\n").unwrap();
        std::fs::write(root.join(DIR).join("pages").join("reference.md"), "# Reference\n").unwrap();
        let page = render(&root, &j, day).unwrap();
        assert!(page.contains(r#"id="risks" data-view="risks""#) && page.contains("R1. Late data."));
        assert!(page.find(r##"href="#risks""##).unwrap() < page.find(r##"href="#reference""##).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn base64_matches_rfc_4648_vectors() {
        for (raw, enc) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(raw.as_bytes()), enc);
        }
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }
}
