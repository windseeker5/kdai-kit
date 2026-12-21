//! Workstreams: `pwf ws add`, `pwf ws set` and `pwf ws rm`, and each workstream's detail page in `pwf/pages/`.
//! A workstream's phases are in `phase.rs`.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use indexmap::IndexMap;
use serde_json::Map;

use crate::model::{letters, Journal, Section, ALL, DIR, RESERVED_ANCHORS, STAGES};

pub struct Fields {
    pub title: Option<String>,
    pub anchor: Option<String>,
    pub owner: Option<String>,
    pub stage: Option<String>,
    pub short: Option<String>,
    pub status: Option<String>,
}

pub fn page_path(root: &Path, key: &str) -> PathBuf {
    root.join(DIR).join("pages").join(format!("{key}.md"))
}

/// Start the workstream's detail page with its title; an existing page is left alone.
pub fn write_page(root: &Path, key: &str, s: &Section) -> Result<()> {
    let path = page_path(root, key);
    if !path.exists() {
        std::fs::create_dir_all(path.parent().expect("pages folder"))?;
        std::fs::write(&path, format!("# {}\n", s.title))?;
    }
    Ok(())
}

/// Returns the new workstream's key.
pub fn add(root: &Path, j: &mut Journal, title: &str, f: Fields) -> Result<String> {
    if title.trim().is_empty() {
        bail!("give the workstream a title");
    }
    let stage = f.stage.unwrap_or_else(|| "idle".into());
    check_stage(&stage)?;
    let key = j.next_key();
    let s = Section {
        title: title.trim().into(),
        anchor: j.new_anchor(title),
        stage,
        short: f.short.unwrap_or_else(|| "Not started".into()),
        status: f.status.unwrap_or_else(|| "Not started".into()),
        owner: f.owner.map(|o| o.trim().to_string()).filter(|o| !o.is_empty()),
        phases: Vec::new(),
        extra: Map::new(),
    };
    write_page(root, &key, &s)?;
    j.sections.insert(key.clone(), s);
    Ok(key)
}

pub fn section_mut<'a>(j: &'a mut Journal, key: &str) -> Result<&'a mut Section> {
    if !j.sections.contains_key(key) {
        bail!("no workstream {key} (have: {})", j.sections.keys().cloned().collect::<Vec<_>>().join(", "));
    }
    Ok(&mut j.sections[key])
}

pub fn set(j: &mut Journal, key: &str, f: Fields) -> Result<()> {
    section_mut(j, key)?;
    if f.title.is_none() && f.anchor.is_none() && f.owner.is_none() && f.stage.is_none() && f.short.is_none() && f.status.is_none() {
        bail!("nothing to change: give --title, --anchor, --owner, --stage, --short or --status");
    }
    if let Some(a) = &f.anchor {
        if a.is_empty() || RESERVED_ANCHORS.contains(&a.as_str()) || !a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            bail!("anchor must be lower-case letters, digits and dashes, and not one of {}", RESERVED_ANCHORS.join(", "));
        }
        if let Some((other, _)) = j.sections.iter().find(|(k, s)| k.as_str() != key && &s.anchor == a) {
            bail!("anchor {a} is already used by workstream {other}");
        }
    }
    let s = section_mut(j, key)?;
    if let Some(stage) = f.stage {
        check_stage(&stage)?;
        if !s.phases.is_empty() {
            bail!("{key}'s stage comes from its phases; change a phase instead: pwf phase set {key} <phase> --stage {stage}");
        }
        s.stage = stage;
    }
    if let Some(v) = f.title {
        s.title = v;
    }
    if let Some(v) = f.anchor {
        s.anchor = v;
    }
    if let Some(v) = f.owner {
        // An empty --owner "" removes it.
        s.owner = Some(v.trim().to_string()).filter(|o| !o.is_empty());
    }
    if let Some(v) = f.short {
        s.short = v;
    }
    if let Some(v) = f.status {
        s.status = v;
    }
    Ok(())
}

/// Remove a workstream once nothing points at it: move or delete its items and references first.
pub fn rm(j: &mut Journal, key: &str) -> Result<()> {
    section_mut(j, key)?;
    let items: Vec<&str> = j.items.iter().filter(|it| it.sec.iter().any(|k| k == key)).map(|it| it.id.as_str()).collect();
    let refs: Vec<&str> = j.refs.iter().filter(|r| r.sec.iter().any(|k| k == key)).map(|r| r.id.as_str()).collect();
    if !items.is_empty() || !refs.is_empty() {
        bail!(
            "{key} is still used by {} item(s) and {} reference(s): {}; move them with `pwf edit <id> --ws ...` / `pwf ref edit <id> --ws ...` or delete them first",
            items.len(),
            refs.len(),
            items.iter().chain(&refs).copied().collect::<Vec<_>>().join(", ")
        );
    }
    j.sections.shift_remove(key);
    for p in j.sections.values_mut().flat_map(|s| s.phases.iter_mut()) {
        p.after.retain(|a| !a.split_once(':').is_some_and(|(k, _)| k.trim() == key));
    }
    Ok(())
}

/// Put the workstreams in the order given (every key once). With `relabel`, rename them A, B, C...
/// in that order: to-dos, notes, milestones, references and page files follow; text that names a
/// workstream by its letter is left as written. Returns the old -> new keys that changed.
pub fn order(root: &Path, j: &mut Journal, keys: &[String], relabel: bool) -> Result<Vec<(String, String)>> {
    let mut seen = std::collections::HashSet::new();
    for k in keys {
        section_mut(j, k)?;
        if !seen.insert(k.as_str()) {
            bail!("{k} is listed twice");
        }
    }
    if let Some(missing) = j.sections.keys().find(|k| !seen.contains(k.as_str())) {
        bail!("list every workstream once: {missing} is missing");
    }
    let mut sections: IndexMap<String, Section> = keys.iter().map(|k| (k.clone(), j.sections[k].clone())).collect();
    if !relabel {
        j.sections = sections;
        return Ok(Vec::new());
    }
    let map: Vec<(String, String)> = keys.iter().enumerate().map(|(i, k)| (k.clone(), letters(i))).filter(|(a, b)| a != b).collect();
    let new_key = |k: &String| map.iter().find(|(a, _)| a == k).map_or_else(|| k.clone(), |(_, b)| b.clone());
    // Page files: move every changing one aside first, so A.md -> B.md and B.md -> A.md never collide.
    let moving: Vec<(PathBuf, PathBuf)> = map.iter().map(|(a, b)| (page_path(root, a), page_path(root, b))).filter(|(from, _)| from.exists()).collect();
    // A page left behind by a removed workstream would be overwritten: stop before touching anything.
    if let Some((_, to)) = moving.iter().find(|(_, to)| to.exists() && !moving.iter().any(|(from, _)| from == to)) {
        bail!("{} is in the way (no workstream uses it): move or delete it first", to.display());
    }
    let parked: Vec<(PathBuf, PathBuf)> = moving.iter().map(|(from, to)| (from.with_extension("md.pwf-move"), to.clone())).collect();
    for ((from, _), (tmp, _)) in moving.iter().zip(&parked) {
        std::fs::rename(from, tmp).with_context(|| format!("moving {}", from.display()))?;
    }
    for (tmp, to) in &parked {
        std::fs::rename(tmp, to).with_context(|| format!("moving {} to {}", tmp.display(), to.display()))?;
    }
    sections = sections.into_iter().map(|(k, s)| (new_key(&k), s)).collect();
    // Steps that come after another workstream's step (`KEY:Name`) follow its new key.
    for p in sections.values_mut().flat_map(|s| s.phases.iter_mut()) {
        for a in &mut p.after {
            if let Some((k, ph)) = a.split_once(':').filter(|(k, _)| keys.iter().any(|o| o == k.trim())) {
                *a = format!("{}:{ph}", new_key(&k.trim().to_string()));
            }
        }
    }
    j.sections = sections;
    // Relabelled keys follow the roadmap order: A..Z, then AA...
    let relabel_sec = |sec: &[String]| {
        let mut v: Vec<String> = sec.iter().map(|k| if k == ALL { k.clone() } else { new_key(k) }).collect();
        v.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
        v
    };
    for it in &mut j.items {
        it.sec = relabel_sec(&it.sec);
        for b in &mut it.blocks {
            if let Some((k, ph)) = b.split_once(':') {
                *b = format!("{}:{ph}", new_key(&k.to_string()));
            }
        }
    }
    for r in &mut j.refs {
        r.sec = relabel_sec(&r.sec);
    }
    Ok(map)
}

pub fn check_stage(stage: &str) -> Result<()> {
    if !STAGES.contains(&stage) {
        bail!("stage must be one of {}", STAGES.join(", "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relabel_swaps_keys_items_and_pages() {
        let root = std::env::temp_dir().join(format!("pwf-ws-order-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(DIR).join("pages")).unwrap();
        let mut j: Journal = serde_json::from_str(r#"{"project":{"name":"P","goal":"","owner":"Ken"},
            "sections":{"A":{"title":"Alpha","anchor":"alpha","stage":"idle","short":"","status":""},
                        "B":{"title":"Beta","anchor":"beta","stage":"idle","short":"","status":""},
                        "C":{"title":"Gamma","anchor":"gamma","stage":"idle","short":"","status":""}},
            "items":[{"id":"n-1","kind":"note","sec":["A","C"],"date":"2026-10-01","text":"x"},
                     {"id":"n-2","kind":"note","sec":["A","B"],"date":"2026-10-01","text":"z"},
                     {"id":"m-1","kind":"milestone","sec":["ALL"],"date":"2026-10-01","text":"y"}]}"#).unwrap();
        for k in ["A", "B"] {
            std::fs::write(page_path(&root, k), k).unwrap();
        }
        let keys: Vec<String> = ["B", "A", "C"].map(String::from).into();
        let moved = order(&root, &mut j, &keys, true).unwrap();
        assert_eq!(moved, [("B".into(), "A".into()), ("A".into(), "B".into())]);
        assert_eq!(j.sections.iter().map(|(k, s)| format!("{k}={}", s.title)).collect::<Vec<_>>(), ["A=Beta", "B=Alpha", "C=Gamma"]);
        assert_eq!(j.items[0].sec, ["B", "C"]);
        assert_eq!(j.items[1].sec, ["A", "B"], "keys stay in roadmap order");
        assert_eq!(j.items[2].sec, ["ALL"]);
        assert_eq!(std::fs::read_to_string(page_path(&root, "A")).unwrap(), "B");
        assert_eq!(std::fs::read_to_string(page_path(&root, "B")).unwrap(), "A");
        assert!(order(&root, &mut j, &["A".into(), "B".into()], false).is_err(), "a missing key must be refused");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
