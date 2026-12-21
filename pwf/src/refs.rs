//! References: the files, tables, dashboards and links behind each workstream. Files stay where
//! they are; pwf only records where they live and what they are.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Result};

use crate::model::{Journal, Ref, RefKind};

/// Extensions `pwf ref scan` looks for.
const SCAN_EXT: [&str; 13] = ["sql", "py", "ipynb", "r", "ps1", "sh", "cmd", "bat", "md", "docx", "pdf", "xlsx", "pptx"];
/// Generated or agent files that are never references.
const NOT_REFS: [&str; 3] = ["AGENTS.md", "CLAUDE.md", "index.html"];
/// Folders skipped when the project is not a git repo.
const SKIP_DIRS: [&str; 7] = ["target", "node_modules", "venv", ".venv", "__pycache__", "share", "dist"];
const DASHBOARD_HOSTS: [&str; 5] = ["lookerstudio.google.com", "datastudio.google.com", "looker", "tableau", "powerbi.com"];

pub fn is_url(t: &str) -> bool {
    t.starts_with("https://") || t.starts_with("http://")
}

fn ext(t: &str) -> String {
    Path::new(t).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// `project.dataset.table` or `dataset.table`: no slashes, two or three dot-separated names.
fn looks_like_table(t: &str) -> bool {
    let parts: Vec<&str> = t.split('.').collect();
    !t.contains(['/', '\\', ' '])
        && (2..=3).contains(&parts.len())
        && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}

pub fn guess(target: &str) -> Option<RefKind> {
    if is_url(target) {
        let lower = target.to_lowercase();
        return Some(if DASHBOARD_HOSTS.iter().any(|h| lower.contains(h)) { RefKind::Dashboard } else { RefKind::Link });
    }
    match ext(target).as_str() {
        "sql" => Some(RefKind::Sql),
        "py" | "ipynb" | "r" | "ps1" | "sh" | "cmd" | "bat" | "js" | "ts" => Some(RefKind::Script),
        "md" | "docx" | "pdf" | "txt" | "html" | "csv" | "xlsx" | "pptx" => Some(RefKind::Doc),
        _ if looks_like_table(target) => Some(RefKind::Table),
        _ => None,
    }
}

/// Where a file reference lives on disk.
pub fn file_path(root: &Path, target: &str) -> PathBuf {
    let p = Path::new(target);
    if p.is_absolute() { p.to_path_buf() } else { root.join(p) }
}

/// A file given relative to the current folder (or the project folder) becomes relative to the
/// project folder, with forward slashes. Files outside the project keep their absolute path.
pub fn normalize_file(root: &Path, cwd: &Path, target: &str) -> Result<String> {
    let p = Path::new(target);
    let found = [if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) }, root.join(p)]
        .into_iter()
        .find(|c| c.exists());
    let Some(abs) = found else {
        bail!("file not found: {target} (for a table, dashboard or link, give --kind)");
    };
    let (abs_c, root_c) = (std::fs::canonicalize(&abs)?, std::fs::canonicalize(root)?);
    Ok(match abs_c.strip_prefix(&root_c) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => abs.to_string_lossy().into_owned(),
    })
}

pub fn missing(root: &Path, r: &Ref) -> bool {
    r.kind.is_file() && !file_path(root, &r.target).exists()
}

/// Project files of the scanned kinds that no reference covers (a folder reference covers its files).
pub fn unattached(root: &Path, j: &Journal) -> Vec<(RefKind, String)> {
    let attached: Vec<String> = j.refs.iter().filter(|r| r.kind.is_file()).map(|r| r.target.trim_end_matches('/').to_string()).collect();
    let covered = |f: &str| attached.iter().any(|a| f == a || f.starts_with(&format!("{a}/")));
    let mut out: Vec<(RefKind, String)> = project_files(root)
        .into_iter()
        .filter(|f| !f.starts_with("pwf/") && !NOT_REFS.contains(&f.as_str()) && SCAN_EXT.contains(&ext(f).as_str()))
        .filter(|f| !f.split('/').rev().skip(1).any(skip_dir))
        .filter(|f| !covered(f))
        .filter_map(|f| guess(&f).map(|k| (k, f)))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn skip_dir(name: &str) -> bool {
    name.starts_with('.') || SKIP_DIRS.contains(&name)
}

/// Files git knows or would add (gitignored ones left out); a plain walk if this isn't a git repo.
fn project_files(root: &Path) -> Vec<String> {
    let git = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .current_dir(root)
        .output();
    if let Ok(o) = git
        && o.status.success()
        && root.join(".git").exists()
    {
        return String::from_utf8_lossy(&o.stdout).split('\0').filter(|s| !s.is_empty()).map(str::to_string).collect();
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        if path.is_dir() {
            if !skip_dir(&name) {
                walk(root, &path, out);
            }
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Files inside a referenced folder, relative to it, sorted (hidden and build folders skipped).
pub fn files_in(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// `pwf refs`: references grouped by workstream, then kind.
pub fn print_list(root: &Path, j: &Journal, ws: Option<&str>) -> Result<()> {
    if let Some(w) = ws
        && !j.sections.contains_key(w)
    {
        bail!("no workstream {w}");
    }
    let width = j.refs.iter().map(|r| r.target.chars().count()).max().unwrap_or(0).min(60);
    let mut any = false;
    for (key, s) in &j.sections {
        if ws.is_some_and(|w| w != key) {
            continue;
        }
        let mut refs: Vec<&Ref> = j.refs.iter().filter(|r| r.sec.contains(key)).collect();
        refs.sort_by(|a, b| (a.kind, &a.target).cmp(&(b.kind, &b.target)));
        if refs.is_empty() && ws.is_none() {
            continue;
        }
        println!("{key}  {}", s.title);
        for r in &refs {
            let gone = if missing(root, r) { "  (MISSING)" } else { "" };
            println!("   {}  {:<9} {:<width$}  {}{gone}", r.id, r.kind.word(), r.target, r.what);
        }
        any |= !refs.is_empty();
    }
    if !any {
        println!("(no references yet: pwf ref add <ws> <path|table|url> --what \"...\"; pwf ref scan lists unattached files)");
    }
    Ok(())
}

/// `pwf ref scan`: unattached files, grouped by folder.
pub fn print_scan(root: &Path, j: &Journal) {
    let files = unattached(root, j);
    if files.is_empty() {
        println!("Every SQL, script and document file is attached to a workstream.");
        return;
    }
    let mut by_dir: BTreeMap<String, Vec<(RefKind, String)>> = BTreeMap::new();
    for (k, f) in files.iter().cloned() {
        let dir = f.rsplit_once('/').map_or(String::from("."), |(d, _)| d.to_string());
        by_dir.entry(dir).or_default().push((k, f));
    }
    println!("{} files not attached to a workstream:", files.len());
    for (dir, fs) in &by_dir {
        println!("  {dir}/");
        for (k, f) in fs {
            println!("    {:<7} {f}", k.word());
        }
    }
    println!("Attach one: pwf ref add <ws> <path> --what \"...\" (a folder attaches everything in it)");
}
