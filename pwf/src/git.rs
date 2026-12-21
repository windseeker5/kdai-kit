//! `pwf sync` and `pwf publish`: GitHub through plain git (no `gh`, no tokens).
//!
//! Publish never switches branches: it commits the pwf files onto an `update/pwf-*` branch with a
//! temporary index and pushes that, so the working folder keeps showing the latest state. While an
//! earlier update branch is still unmerged, publish adds to it (same pull request). Sync merges
//! `pwf.json` item by item (a line merge conflicts on any two changes near each other), throws
//! away local copies GitHub already has, and regenerates the page and the agent block.

use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde_json::{Map, Value};

use crate::agents;
use crate::model::{self, Journal, DIR};

/// What publish commits: the memory, pages and blocks, the page and the agent block.
const FILES: [&str; 3] = [DIR, "index.html", "AGENTS.md"];
const JOURNAL: &str = "pwf/pwf.json";
const BRANCH_PREFIX: &str = "update/pwf-";

struct Repo<'a> {
    root: &'a Path,
    /// `https://github.com/org/repo`; none for other hosts (publish then pushes but opens no page).
    web: Option<String>,
    main: String,
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    git_env(root, args, &[])
}

fn git_env(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> Result<String> {
    let mut c = Command::new("git");
    c.args(args).current_dir(root).env("GIT_TERMINAL_PROMPT", "0");
    for (k, v) in env {
        c.env(k, v);
    }
    let o = c.output().context("running git (is it installed and on PATH?)")?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(if o.stderr.is_empty() { &o.stdout } else { &o.stderr }).trim().to_string();
        bail!("git {} failed: {err}", args.join(" "));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim_end().to_string())
}

/// A file's content at a revision (`None` when it isn't there); `path` is relative to the project.
fn show(root: &Path, rev: &str, path: &str) -> Option<String> {
    git(root, &["show", &format!("{rev}:./{path}")]).ok()
}

fn read(root: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(root.join(path)).ok()
}

impl<'a> Repo<'a> {
    fn open(root: &'a Path) -> Result<Repo<'a>> {
        git(root, &["rev-parse", "--show-toplevel"]).context("this project is not a git repository; publish it once by hand (git init, push to GitHub)")?;
        let url = git(root, &["remote", "get-url", "origin"]).context("this repository has no remote called origin")?;
        let web = web_url(&url);
        let main = git(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
            .ok()
            .and_then(|r| r.strip_prefix("origin/").map(str::to_string))
            .unwrap_or_else(|| "main".into());
        let cur = git(root, &["branch", "--show-current"])?;
        if cur != main {
            bail!("pwf syncs and publishes from {main}, and this folder is on {cur}. Switch first: git switch {main}");
        }
        Ok(Repo { root, web, main })
    }

    fn upstream(&self) -> String {
        format!("origin/{}", self.main)
    }

    fn fetch(&self) -> Result<()> {
        git(self.root, &["fetch", "-q", "--prune", "origin"]).map(|_| ())
    }

    fn count(&self, range: &str) -> Result<usize> {
        Ok(git(self.root, &["rev-list", "--count", range])?.parse().unwrap_or(0))
    }

    /// Changed tracked files and new untracked ones, relative to the project folder.
    fn changed(&self) -> Result<Vec<String>> {
        let mut paths: Vec<String> = Vec::new();
        for args in [
            &["diff", "--name-only", "--relative", "HEAD", "--"][..],
            &["ls-files", "--others", "--exclude-standard", "--"][..],
        ] {
            let mut a = args.to_vec();
            a.extend(FILES);
            paths.extend(git(self.root, &a)?.lines().map(str::to_string));
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    }

    /// Put a file back as HEAD has it (or remove it when HEAD doesn't have it).
    fn discard(&self, path: &str) -> Result<()> {
        if show(self.root, "HEAD", path).is_some() {
            git(self.root, &["checkout", "-q", "HEAD", "--", path])?;
        } else {
            std::fs::remove_file(self.root.join(path)).with_context(|| format!("removing {path}"))?;
        }
        Ok(())
    }
}

/// The project's GitHub page from `origin`, for the sidebar foot; none without a repo or remote.
pub fn repo_web(root: &Path) -> Option<String> {
    git(root, &["remote", "get-url", "origin"]).ok().and_then(|u| web_url(&u))
}

/// `git@github.com:org/repo.git` or `https://github.com/org/repo(.git)` -> `https://github.com/org/repo`.
fn web_url(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| url.split_once("github.com/").map(|(_, r)| r))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    (rest.split('/').count() == 2).then(|| format!("https://github.com/{rest}"))
}

/// The AGENTS.md text outside the generated block (what the owner wrote).
fn outside_block(text: &str) -> String {
    match (text.find("<!-- pwf:start"), text.find(agents::END)) {
        (Some(a), Some(b)) if b > a => format!("{}{}", &text[..a], &text[b + agents::END.len()..]),
        _ => text.to_string(),
    }
}

/// Get what's new on GitHub. Returns what happened, in one or two lines.
pub fn sync(root: &Path) -> Result<String> {
    let repo = Repo::open(root)?;
    repo.fetch()?;
    let up = repo.upstream();
    if repo.count(&format!("{up}..HEAD"))? > 0 {
        bail!("{} has commits that are not on GitHub; push them through a pull request first", repo.main);
    }
    let behind = repo.count(&format!("HEAD..{up}"))?;
    if behind == 0 {
        rebuild(root)?;
        return Ok("Already up to date with GitHub.".into());
    }

    // Decide everything before touching a file, so a conflict leaves the folder as it was.
    let mut discard: Vec<String> = Vec::new();
    let mut conflicts: Vec<String> = Vec::new();
    let mut journal: Option<(Journal, Vec<String>, Vec<String>)> = None;
    let mut agents_keep: Option<String> = None;
    for path in repo.changed()? {
        let head = show(root, "HEAD", &path);
        let remote = show(root, &up, &path);
        match path.as_str() {
            "index.html" => discard.push(path),
            JOURNAL => {
                let base = parse(head.as_deref(), "the last synced pwf.json")?;
                let local = parse(read(root, &path).as_deref(), "your pwf.json")?;
                let theirs = parse(remote.as_deref(), "GitHub's pwf.json")?;
                let mut kept = Vec::new();
                let merged = merge_journal(&base, &local, &theirs, &mut kept);
                let mut j: Journal = serde_json::from_value(merged).context("merging pwf.json")?;
                let before: Vec<Option<u64>> = j.items.iter().map(|it| it.num).collect();
                j.number_todos();
                let renumbered: Vec<String> = j.items.iter().zip(before)
                    .filter(|(it, b)| b.is_some() && *b != it.num)
                    .filter_map(|(it, b)| Some(format!("#{} is now #{}", b?, it.num?)))
                    .collect();
                let p = j.problems();
                if !p.is_empty() {
                    bail!("your changes and GitHub's don't fit together:\n  {}\nNothing was changed.", p.join("\n  "));
                }
                journal = Some((j, kept, renumbered));
                discard.push(path);
            }
            "AGENTS.md" => {
                let (h, l, r) = (head.unwrap_or_default(), read(root, &path).unwrap_or_default(), remote.unwrap_or_default());
                if outside_block(&l) != outside_block(&h) {
                    if outside_block(&r) != outside_block(&h) {
                        conflicts.push(path.clone());
                        continue;
                    }
                    agents_keep = Some(l);
                }
                discard.push(path);
            }
            _ if head == remote => {}
            _ if read(root, &path) == remote => discard.push(path),
            _ => conflicts.push(path),
        }
    }
    if !conflicts.is_empty() {
        bail!("changed both here and on GitHub: {}. Publish or set your change aside, then sync again. Nothing was changed.", conflicts.join(", "));
    }

    let saved_journal = read(root, JOURNAL);
    for p in &discard {
        repo.discard(p)?;
    }
    if let Err(e) = git(root, &["merge", "-q", "--ff-only", &up]) {
        if let Some(t) = saved_journal {
            std::fs::write(root.join(JOURNAL), t)?;
        }
        if let Some(t) = &agents_keep {
            std::fs::write(root.join("AGENTS.md"), t)?;
        }
        return Err(e.context("getting GitHub's changes; your pwf.json was put back"));
    }
    let mut msg = format!("Got {behind} new commit{} from GitHub.", if behind == 1 { "" } else { "s" });
    if let Some((j, kept, renumbered)) = journal {
        model::save(root, &j)?;
        if !kept.is_empty() {
            msg += &format!(" Changed in both places, kept yours: {}.", kept.join(", "));
        }
        if !renumbered.is_empty() {
            msg += &format!(" To-dos added in both places had the same number; yours moved: {}.", renumbered.join(", "));
        }
    }
    if let Some(t) = agents_keep {
        std::fs::write(root.join("AGENTS.md"), t)?;
    }
    rebuild(root)?;
    Ok(msg)
}

fn parse(text: Option<&str>, what: &str) -> Result<Value> {
    match text {
        Some(t) => serde_json::from_str(t).with_context(|| format!("{what} is not valid JSON")),
        None => Ok(Value::Object(Map::new())),
    }
}

fn rebuild(root: &Path) -> Result<()> {
    let j = model::load(root)?;
    agents::write(root, &j, model::today())?;
    crate::page::write(root, &j, model::today())
}

/// Commit the pwf files on an update branch, push it and return the pull request page.
pub fn publish(root: &Path) -> Result<(String, String)> {
    let repo = Repo::open(root)?;
    let synced = sync(root)?;
    if git(root, &["status", "--porcelain", "--", DIR])?.is_empty() {
        return Ok((format!("{synced} Nothing to publish: no change in {DIR}\\ since the last merge."), String::new()));
    }
    let j = model::load(root)?;
    rebuild(root)?;
    share_copy(root, &j)?;

    let pending = pending_branch(&repo)?;
    let (branch, parent) = match &pending {
        Some(b) => (b.clone(), format!("origin/{b}")),
        None => (format!("{BRANCH_PREFIX}{}", chrono::Local::now().format("%Y%m%d-%H%M%S")), "HEAD".to_string()),
    };
    let index = Path::new(&git(root, &["rev-parse", "--absolute-git-dir"])?).join("pwf-publish.index");
    let env = [("GIT_INDEX_FILE", index.as_path())];
    let result = (|| -> Result<Option<String>> {
        git_env(root, &["read-tree", &parent], &env)?;
        let mut add = vec!["add", "-A", "--"];
        add.extend(FILES);
        git_env(root, &add, &env)?;
        let tree = git_env(root, &["write-tree"], &env)?;
        if tree == git(root, &["rev-parse", &format!("{parent}^{{tree}}")])? {
            return Ok(None);
        }
        let msg = format!("Update {}: to-dos and notes", j.project.name);
        Ok(Some(git_env(root, &["commit-tree", &tree, "-p", &parent, "-m", &msg], &env)?))
    })();
    let _ = std::fs::remove_file(&index);
    let url = repo.web.as_ref().map_or_else(String::new, |w| format!("{w}/compare/{}...{branch}?expand=1", repo.main));
    let Some(commit) = result? else {
        return Ok(match pending {
            Some(_) => (format!("Already published on {branch}, waiting for the merge."), url),
            None => (format!("Nothing to publish: {} already has these changes.", repo.main), String::new()),
        });
    };
    git(root, &["push", "-q", "origin", &format!("{commit}:refs/heads/{branch}")])?;
    let how = match (pending.is_some(), url.is_empty()) {
        (true, _) => "Added to the pull request that is still open",
        (false, false) => "Pushed a new branch; on the page that opens, click Create pull request",
        (false, true) => "Pushed a new branch; open a pull request for it on your git host",
    };
    Ok((format!("{how} ({branch}). After the merge, sync to see it on {}.", repo.main), url))
}

/// The newest update branch on GitHub whose pwf files differ from main: an unmerged publish.
fn pending_branch(repo: &Repo) -> Result<Option<String>> {
    let up = repo.upstream();
    let refs = git(repo.root, &["for-each-ref", "--sort=-refname", "--format=%(refname:short)", &format!("refs/remotes/origin/{BRANCH_PREFIX}*")])?;
    for r in refs.lines() {
        if git(repo.root, &["diff", "--quiet", &up, r, "--", DIR]).is_err() {
            return Ok(Some(r.trim_start_matches("origin/").to_string()));
        }
    }
    Ok(None)
}

/// A dated copy of the page in `share/` (gitignored), to email or drop on a drive.
fn share_copy(root: &Path, j: &Journal) -> Result<()> {
    let dir = root.join("share");
    std::fs::create_dir_all(&dir)?;
    let name = format!("{} {}.html", j.project.name, model::day(model::today()));
    std::fs::copy(root.join(crate::page::OUT), dir.join(&name)).with_context(|| format!("copying the page to share\\{name}"))?;
    Ok(())
}

/// Open a file or URL with the system's default program.
pub fn open(target: &str) -> Result<()> {
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", target]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = Command::new("open");
        c.arg(target);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut c = {
        let mut c = Command::new("xdg-open");
        c.arg(target);
        c
    };
    c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c.spawn().with_context(|| format!("opening {target}"))?;
    Ok(())
}

// ------------------------------------------------------------------ pwf.json, merged by id

/// Three-way merge of two journals: workstreams by key, items and references by id, every other
/// entry as a whole. A side that didn't change something takes the other side's version; where
/// both changed it differently, the local one wins and its name goes into `kept`.
fn merge_journal(base: &Value, local: &Value, remote: &Value, kept: &mut Vec<String>) -> Value {
    let (b, l, r) = (objv(Some(base)), objv(Some(local)), objv(Some(remote)));
    let mut out = Map::new();
    for key in keys(&[&r, &l]) {
        let (bv, lv, rv) = (b.get(&key), l.get(&key), r.get(&key));
        let v = match key.as_str() {
            "sections" => Some(Value::Object(merge_map(&objv(bv), &objv(lv), &objv(rv), "workstream", kept))),
            "items" => Some(Value::Array(merge_list(&arr(bv), &arr(lv), &arr(rv), "item", kept))),
            "refs" => Some(Value::Array(merge_list(&arr(bv), &arr(lv), &arr(rv), "reference", kept))),
            // a counter, not a choice: the higher one, so no number is handed out twice
            "last_num" => [lv, rv].into_iter().flatten().filter_map(Value::as_u64).max().map(Value::from),
            _ => pick(bv, lv, rv, &key, kept).cloned(),
        };
        if let Some(v) = v {
            out.insert(key, v);
        }
    }
    Value::Object(out)
}

fn objv(v: Option<&Value>) -> Map<String, Value> {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

fn arr(v: Option<&Value>) -> Vec<Value> {
    v.and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Keys in order: the first map's, then the others' new ones.
fn keys(maps: &[&Map<String, Value>]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in maps {
        for k in m.keys() {
            if !out.contains(k) {
                out.push(k.clone());
            }
        }
    }
    out
}

fn pick<'v>(b: Option<&'v Value>, l: Option<&'v Value>, r: Option<&'v Value>, name: &str, kept: &mut Vec<String>) -> Option<&'v Value> {
    if l == b {
        r
    } else if r == b || l == r {
        l
    } else {
        kept.push(name.to_string());
        l
    }
}

fn merge_map(b: &Map<String, Value>, l: &Map<String, Value>, r: &Map<String, Value>, what: &str, kept: &mut Vec<String>) -> Map<String, Value> {
    let mut out = Map::new();
    for k in keys(&[r, l]) {
        if let Some(v) = pick(b.get(&k), l.get(&k), r.get(&k), &format!("{what} {k}"), kept) {
            out.insert(k, v.clone());
        }
    }
    out
}

fn merge_list(b: &[Value], l: &[Value], r: &[Value], what: &str, kept: &mut Vec<String>) -> Vec<Value> {
    let by_id = |list: &[Value]| -> Map<String, Value> {
        list.iter()
            .filter_map(|v| Some((v.get("id")?.as_str()?.to_string(), v.clone())))
            .collect()
    };
    let (bm, lm, rm) = (by_id(b), by_id(l), by_id(r));
    merge_map(&bm, &lm, &rm, what, kept)
        .into_iter()
        .map(|(_, v)| v)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn j(items: Value) -> Value {
        json!({"project": {"name": "P", "owner": "Ken"}, "sections": {"A": {"title": "A"}}, "items": items})
    }

    #[test]
    fn merge_keeps_both_sides_new_and_changed_items() {
        let base = j(json!([{"id": "a", "text": "one"}, {"id": "b", "text": "two"}]));
        // published c and ticked a here; GitHub merged c and someone edited b there
        let local = j(json!([{"id": "a", "text": "one", "done_on": "2026-10-23"}, {"id": "b", "text": "two"}, {"id": "c", "text": "new"}]));
        let remote = j(json!([{"id": "a", "text": "one"}, {"id": "b", "text": "two!"}, {"id": "c", "text": "new"}]));
        let mut kept = Vec::new();
        let m = merge_journal(&base, &local, &remote, &mut kept);
        assert_eq!(m["items"], json!([
            {"id": "a", "text": "one", "done_on": "2026-10-23"},
            {"id": "b", "text": "two!"},
            {"id": "c", "text": "new"},
        ]));
        assert!(kept.is_empty());
    }

    #[test]
    fn merge_deletes_on_either_side_and_prefers_local_on_clash() {
        let base = j(json!([{"id": "a", "text": "one"}, {"id": "b", "text": "two"}]));
        let local = j(json!([{"id": "a", "text": "mine"}, {"id": "b", "text": "two"}]));
        let remote = j(json!([{"id": "a", "text": "theirs"}]));
        let mut kept = Vec::new();
        let m = merge_journal(&base, &local, &remote, &mut kept);
        assert_eq!(m["items"], json!([{"id": "a", "text": "mine"}]));
        assert_eq!(kept, vec!["item a".to_string()]);
    }

    #[test]
    fn merge_takes_the_higher_last_num_without_calling_it_a_clash() {
        let with = |n: u64| { let mut v = j(json!([])); v["last_num"] = n.into(); v };
        // GitHub handed out #14 (then deleted it); here only #13: #14 must not come back
        let mut kept = Vec::new();
        let m = merge_journal(&with(12), &with(13), &with(14), &mut kept);
        assert_eq!(m["last_num"], json!(14));
        assert!(kept.is_empty());
    }

    #[test]
    fn github_urls() {
        assert_eq!(web_url("https://github.com/windseeker5/kdai-kit.git").as_deref(), Some("https://github.com/windseeker5/kdai-kit"));
        assert_eq!(web_url("git@github.com:windseeker5/kdai-kit.git").as_deref(), Some("https://github.com/windseeker5/kdai-kit"));
        assert_eq!(web_url("https://example.com/x"), None);
    }
}
