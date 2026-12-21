//! `pwf new` and `pwf init`: create the project structure, or add what's missing to an existing folder.

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use indexmap::IndexMap;
use serde_json::Map;

use crate::model::{self, Journal, ProjectInfo, Section, DIR};
use crate::{agents, ws};

/// What `pwf new` / `pwf init` were given on the command line; anything missing is asked for.
pub struct Answers {
    pub name: Option<String>,
    pub goal: Option<String>,
    pub owner: Option<String>,
    pub workstreams: Vec<String>,
}

/// `pwf new`: a new folder named after the project, in `dir` (default: the kit's projects folder).
pub fn new(mut a: Answers, dir: Option<PathBuf>) -> Result<PathBuf> {
    let interactive = std::io::stdin().is_terminal();
    let name = match a.name.take() {
        Some(n) => n,
        None if interactive => ask("Project name", None)?,
        None => bail!("give the project name: pwf new \"Name\""),
    };
    check_folder_name(&name)?;
    let parent = match dir {
        Some(d) => d,
        None => std::env::current_dir()?,
    };
    let root = parent.join(&name);
    if root.exists() && std::fs::read_dir(&root)?.next().is_some() {
        bail!("{} already exists and is not empty. To add pwf to it, run `pwf init` inside it.", root.display());
    }
    std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
    a.name = Some(name);
    create(&root, a, interactive)?;
    Ok(root)
}

/// `pwf init`: add pwf to the current folder. In a folder that already is a pwf project, add only what
/// a newer pwf expects and is missing (folders, `.gitignore` lines) and leave everything else alone.
/// Returns what to tell the person.
pub fn init(mut a: Answers) -> Result<String> {
    let root = std::env::current_dir()?;
    if model::journal_path(&root).exists() {
        let added = complete(&root)?;
        return Ok(if added.is_empty() {
            format!("{} is already a pwf project; nothing was missing", root.display())
        } else {
            format!("{} is already a pwf project; added {}", root.display(), added.join(", "))
        });
    }
    let interactive = std::io::stdin().is_terminal();
    if a.name.is_none() {
        let folder = root.file_name().map(|f| f.to_string_lossy().into_owned());
        a.name = Some(match folder {
            Some(f) if !interactive => f,
            f => ask("Project name", f.as_deref())?,
        });
    }
    create(&root, a, interactive)?;
    Ok(format!("pwf added to {}", root.display()))
}

/// The folders and git settings of an existing project, completed. Returns what was added.
fn complete(root: &Path) -> Result<Vec<String>> {
    let mut added = Vec::new();
    for sub in SUBFOLDERS {
        let dir = root.join(DIR).join(sub);
        if !dir.is_dir() {
            std::fs::create_dir_all(&dir)?;
            added.push(format!("the {DIR}/{sub}/ folder"));
        }
    }
    for (file, lines) in [(".gitignore", &IGNORED[..]), (".gitattributes", &ATTRIBUTES[..])] {
        let missing = ensure_lines(root, file, lines)?;
        if !missing.is_empty() {
            added.push(format!("{} to {file}", missing.join(" ")));
        }
    }
    Ok(added)
}

fn create(root: &Path, a: Answers, interactive: bool) -> Result<()> {
    let name = a.name.expect("name resolved by the caller");
    let goal = match a.goal {
        Some(g) => g,
        None if interactive => ask("One-line goal (what the project answers or delivers)", Some(""))?,
        None => String::new(),
    };
    let default_owner = default_owner();
    let owner = match a.owner {
        Some(o) => o,
        None if interactive => ask("Your name, as written on your to-dos", default_owner.as_deref())?,
        None => default_owner.unwrap_or_else(|| "Me".into()),
    };
    let mut titles = a.workstreams;
    if titles.is_empty() && interactive {
        println!("First workstreams, one per line (empty line to finish):");
        loop {
            let t = ask("  Workstream", Some(""))?;
            if t.is_empty() {
                break;
            }
            titles.push(t);
        }
    }

    let mut j = Journal {
        project: ProjectInfo { name, goal, owner, launch: None, definition: None, extra: Map::new() },
        sections: IndexMap::new(),
        items: Vec::new(),
        last_num: 0,
        refs: Vec::new(),
        extra: Map::new(),
    };
    for t in &titles {
        let key = j.next_key();
        let anchor = j.new_anchor(t);
        j.sections.insert(key, Section {
            title: t.clone(),
            anchor,
            stage: "idle".into(),
            short: "Not started".into(),
            status: "Not started".into(),
            owner: None,
            phases: Vec::new(),
            extra: Map::new(),
        });
    }

    for sub in SUBFOLDERS {
        std::fs::create_dir_all(root.join(DIR).join(sub))?;
    }
    model::save(root, &j)?;
    for (key, s) in &j.sections {
        ws::write_page(root, key, s)?;
    }
    ensure_lines(root, ".gitignore", &IGNORED)?;
    ensure_lines(root, ".gitattributes", &ATTRIBUTES)?;
    agents::write(root, &j, model::today())?;
    if let Err(e) = crate::page::write(root, &j, model::today()) {
        eprintln!("warning: page not written: {e:#}");
    }
    if !root.join(".git").exists() {
        git_init(root);
    }
    Ok(())
}

const SUBFOLDERS: [&str; 5] = ["pages", "blocks", "meetings", "chats", "emails"];

/// Lines every pwf project keeps out of git: meeting notes, chats and emails may quote people, the repo may be
/// readable company-wide.
const IGNORED: [&str; 5] = ["pwf/meetings/", "pwf/chats/", "pwf/emails/", "share/", ".env"];

/// pwf writes LF; with Windows' default `core.autocrlf=true` git would otherwise flag every
/// rebuilt file as changed and publish would find changes that aren't there.
const ATTRIBUTES: [&str; 2] = ["* text=auto eol=lf", "*.cmd text eol=crlf"];
const HEADING: &str = "# pwf";

/// Add the lines `file` doesn't have yet to its `# pwf` block (started at the end when there is none).
/// Other lines are left as they are. Returns the lines added.
fn ensure_lines<'a>(root: &Path, file: &str, lines: &[&'a str]) -> Result<Vec<&'a str>> {
    let path = root.join(file);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let have: Vec<&str> = old.lines().map(str::trim).collect();
    let missing: Vec<&str> = lines.iter().copied().filter(|l| !have.contains(l)).collect();
    if missing.is_empty() {
        return Ok(missing);
    }
    let mut out: Vec<&str> = old.lines().collect();
    let at = match out.iter().position(|l| l.trim() == HEADING) {
        // After the block's last line: it ends at a blank line or the next comment.
        Some(h) => h + 1 + out[h + 1..].iter().take_while(|l| !l.trim().is_empty() && !l.starts_with('#')).count(),
        None => {
            out.push(HEADING);
            out.len()
        }
    };
    out.splice(at..at, missing.iter().copied());
    let nl = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let text = out.join(nl) + nl;
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(missing)
}

fn git_init(root: &Path) {
    match Command::new("git").args(["init", "-b", "main"]).current_dir(root).output() {
        Ok(o) if o.status.success() => {}
        _ => eprintln!("note: git init failed; run `git init -b main` in {} yourself", root.display()),
    }
}

fn check_folder_name(name: &str) -> Result<()> {
    let bad: Vec<char> = name.chars().filter(|c| r#"<>:"/\|?*"#.contains(*c)).collect();
    if name.trim().is_empty() || !bad.is_empty() || name.ends_with('.') || name.ends_with(' ') {
        bail!("\"{name}\" can't be a folder name (avoid < > : \" / \\ | ? * and a trailing dot or space)");
    }
    Ok(())
}

fn ask(question: &str, default: Option<&str>) -> Result<String> {
    match default {
        Some(d) if !d.is_empty() => print!("{question} [{d}]: "),
        _ => print!("{question}: "),
    }
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line)? == 0 {
        bail!("stopped (no input)");
    }
    let line = line.trim().to_string();
    Ok(if line.is_empty() { default.unwrap_or("").to_string() } else { line })
}

/// First name from git's user.name.
fn default_owner() -> Option<String> {
    let o = Command::new("git").args(["config", "user.name"]).output().ok()?;
    String::from_utf8_lossy(&o.stdout).split_whitespace().next().map(str::to_string)
}
