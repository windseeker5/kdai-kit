//! A workstream's phases: `pwf phase add|set|rm|list`. Each phase has its stage, dates, the to-dos
//! it covers and a label for who does the work (e.g. "Dataset" by Ken, then "Dashboard" by the
//! reporting team). A workstream with phases takes its stage from them (`model::derived_stage`).
//! To-dos name the phases they hold up (`blocks`, `A:Sign-off`); those follow a rename or removal.

use anyhow::{bail, Result};
use serde_json::Map;

use crate::model::{after_cycle, derived_stage, parse_day, phase_dates, split_block, stage_words, today, Journal, Kind, Phase, Section};
use crate::ws::{check_stage, section_mut};

/// What `pwf phase set` changes. `approx`: Some(true) = `--approx`, Some(false) = `--exact`.
/// `todos`: Some = replace the phase's to-do list (empty clears it). `after`: Some = replace the phases it
/// comes after (numbers or names, `KEY:phase` for another workstream's; empty clears them).
#[derive(Default)]
pub struct Change {
    pub name: Option<String>,
    pub who: Option<String>,
    pub stage: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub approx: Option<bool>,
    pub no_start: bool,
    pub no_end: bool,
    pub todos: Option<Vec<u64>>,
    pub after: Option<Vec<String>>,
}

/// `start` and `end` are already checked to be dates.
pub fn add(j: &mut Journal, key: &str, mut p: Phase) -> Result<String> {
    check_todos(j, key, &p.todos)?;
    p.after = resolve_after(j, key, &p.after, None)?;
    let s = section_mut(j, key)?;
    check_stage(&p.stage)?;
    check(&p, &s.phases)?;
    let name = p.name.clone();
    s.phases.push(p);
    Ok(format!("added phase {} {name} to {key}{}", s.phases.len(), derive(key, s)))
}

pub fn new(name: &str, who: String, stage: Option<String>, start: Option<String>, end: Option<String>, approx: bool, todos: Vec<u64>) -> Phase {
    Phase { name: name.trim().into(), who: who.trim().into(), stage: stage.unwrap_or_else(|| "idle".into()), start, end, approx: approx.then_some(true), todos, after: Vec::new(), extra: Map::new() }
}

pub fn set(j: &mut Journal, key: &str, phase: &str, c: Change) -> Result<String> {
    if let Some(t) = &c.todos {
        check_todos(j, key, t)?;
    }
    let i = find(key, section_mut(j, key)?, phase)?;
    let after = match &c.after { Some(a) => Some(resolve_after(j, key, a, Some(i))?), None => None };
    let s = section_mut(j, key)?;
    let before = s.phases[i].clone();
    let mut p = before.clone();
    if let Some(v) = c.name { p.name = v.trim().into(); }
    if let Some(v) = c.who { p.who = v.trim().into(); }
    if let Some(v) = c.stage {
        check_stage(&v)?;
        p.stage = v;
    }
    if let Some(v) = c.start { p.start = Some(v); }
    if c.no_start { p.start = None; }
    if let Some(v) = c.end { p.end = Some(v); }
    if c.no_end {
        p.end = None;
        p.approx = None;
    }
    if let Some(a) = c.approx { p.approx = a.then_some(true); }
    if let Some(t) = c.todos { p.todos = t; }
    if let Some(a) = after { p.after = a; }
    if serde_json::to_string(&p)? == serde_json::to_string(&before)? {
        bail!("nothing to change: give --name, --who, --stage, --start, --end, --approx, --exact, --no-start, --no-end, --todos or --after");
    }
    let others: Vec<Phase> = s.phases.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, x)| x.clone()).collect();
    check(&p, &others)?;
    let mut all = s.phases.clone();
    all[i] = p.clone();
    if after_cycle(&all) {
        bail!("{} can't come after a phase that already comes after it", p.name);
    }
    let (old, name) = (before.name, p.name.clone());
    s.phases[i] = p;
    if !old.eq_ignore_ascii_case(&name) {
        for a in s.phases.iter_mut().flat_map(|x| x.after.iter_mut()) {
            if a.eq_ignore_ascii_case(&old) { *a = name.clone(); }
        }
    }
    let msg = format!("changed phase {} {name} of {key}{}", i + 1, derive(key, s));
    if !old.eq_ignore_ascii_case(&name) {
        for a in j.sections.values_mut().flat_map(|x| x.phases.iter_mut()).flat_map(|x| x.after.iter_mut()) {
            if split_block(a).is_some_and(|(k, ph)| k == key && ph.eq_ignore_ascii_case(&old)) {
                *a = format!("{key}:{name}");
            }
        }
        for b in j.items.iter_mut().flat_map(|it| it.blocks.iter_mut()) {
            if split_block(b).is_some_and(|(k, ph)| k == key && ph.eq_ignore_ascii_case(&old)) {
                *b = format!("{key}:{name}");
            }
        }
    }
    Ok(msg)
}

pub fn rm(j: &mut Journal, key: &str, phase: &str) -> Result<String> {
    let s = section_mut(j, key)?;
    let i = find(key, s, phase)?;
    let p = s.phases.remove(i);
    for o in &mut s.phases {
        o.after.retain(|a| !a.eq_ignore_ascii_case(&p.name));
    }
    let msg = if s.phases.is_empty() {
        format!("removed phase {} from {key}; it has no phases left, so set its stage with pwf ws set {key} --stage ...", p.name)
    } else {
        format!("removed phase {} from {key}{}", p.name, derive(key, s))
    };
    for o in j.sections.values_mut().flat_map(|x| x.phases.iter_mut()) {
        o.after.retain(|a| !split_block(a).is_some_and(|(k, ph)| k == key && ph.eq_ignore_ascii_case(&p.name)));
    }
    let mut freed = Vec::new();
    for it in &mut j.items {
        let n = it.blocks.len();
        it.blocks.retain(|b| !split_block(b).is_some_and(|(k, ph)| k == key && ph.eq_ignore_ascii_case(&p.name)));
        if it.blocks.len() < n {
            freed.push(it.num.map_or(it.id.clone(), |n| format!("#{n}")));
        }
    }
    Ok(if freed.is_empty() { msg } else { format!("{msg}; {} no longer block it", freed.join(" ")) })
}

/// `A:Sign-off` or `A:5` (a phase number) -> `A:Sign-off` as the phase is spelled.
pub fn block_ref(j: &Journal, spec: &str) -> Result<String> {
    let Some((key, phase)) = split_block(spec) else {
        bail!("--blocks takes a workstream and a phase, like A:Sign-off or A:5; got {spec}");
    };
    let key = key.to_uppercase();
    let Some(s) = j.sections.get(&key) else {
        bail!("no workstream {key} (have: {})", j.sections.keys().cloned().collect::<Vec<_>>().join(", "));
    };
    Ok(format!("{key}:{}", s.phases[find(&key, s, phase)?].name))
}

/// `pwf phase list [WS]`: each workstream, then its phases numbered as `pwf phase set` takes them.
pub fn print_list(j: &Journal, ws: Option<&str>) -> Result<()> {
    if let Some(w) = ws
        && !j.sections.contains_key(w)
    {
        bail!("no workstream {w} (have: {})", j.sections.keys().cloned().collect::<Vec<_>>().join(", "));
    }
    let t = today();
    for (key, s) in &j.sections {
        if ws.is_some_and(|w| w != key) {
            continue;
        }
        println!("{key}  {}  [{}]", s.title, s.stage);
        if s.phases.is_empty() {
            println!("   (no phases; add one with pwf phase add {key} \"Name\" --who \"Owner\")");
        }
        let wide = |f: fn(&Phase) -> usize| s.phases.iter().map(f).max().unwrap_or(0);
        let (wn, ww) = (wide(|p| p.name.chars().count()), wide(|p| p.who.chars().count()));
        for (i, p) in s.phases.iter().enumerate() {
            let todos = p.todos.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(" ");
            let after = if p.after.is_empty() { String::new() } else { format!("  (after {})", p.after.join(", ")) };
            let line = format!("   {}  {:<wn$}  {:<ww$}  {:<11}  {:<24}  {todos}{after}", i + 1, p.name, p.who, stage_words(&p.stage), phase_dates(p, t));
            println!("{}", line.trim_end());
        }
    }
    Ok(())
}

/// The phase by its number (from 1) or its name (any case).
fn find(key: &str, s: &Section, phase: &str) -> Result<usize> {
    let by_number = phase.parse::<usize>().ok().filter(|n| (1..=s.phases.len()).contains(n)).map(|n| n - 1);
    if let Some(i) = by_number.or_else(|| s.phases.iter().position(|p| p.name.eq_ignore_ascii_case(phase.trim()))) {
        return Ok(i);
    }
    if s.phases.is_empty() {
        bail!("{key} has no phases yet (add one with pwf phase add {key} \"Name\" --who \"Owner\")");
    }
    let have: Vec<String> = s.phases.iter().enumerate().map(|(i, p)| format!("{} {}", i + 1, p.name)).collect();
    bail!("{key} has no phase {phase} (have: {})", have.join(", "))
}

fn check(p: &Phase, others: &[Phase]) -> Result<()> {
    if p.name.is_empty() {
        bail!("give the phase a name");
    }
    if p.name.chars().all(|c| c.is_ascii_digit()) {
        bail!("a phase name can't be just a number (numbers pick phases in pwf phase set)");
    }
    if others.iter().any(|o| o.name.eq_ignore_ascii_case(&p.name)) {
        bail!("there is already a phase called {}", p.name);
    }
    if p.who.is_empty() {
        bail!("say who does the work with --who");
    }
    if p.approx == Some(true) && p.end.is_none() {
        bail!("--approx is about the end date; give --end too");
    }
    if let (Some(a), Some(b)) = (p.start.as_deref().and_then(parse_day), p.end.as_deref().and_then(parse_day))
        && a > b
    {
        bail!("the phase can't end ({b}) before it starts ({a})");
    }
    Ok(())
}

/// Every number must be a to-do of this workstream; a number given twice is kept once by the caller.
fn check_todos(j: &Journal, key: &str, todos: &[u64]) -> Result<()> {
    for n in todos {
        match j.items.iter().find(|it| it.kind == Kind::Todo && it.num == Some(*n)) {
            None => bail!("there is no to-do #{n}"),
            Some(it) if !it.sec.iter().any(|k| k == key) => bail!("to-do #{n} is not in workstream {key} (it is in {})", it.sec.join(",")),
            Some(_) => {}
        }
    }
    Ok(())
}

/// Set the workstream's stage from its phases; says so when it changed.
fn derive(key: &str, s: &mut Section) -> String {
    match derived_stage(&s.phases) {
        Some(st) if st != s.stage => {
            s.stage = st.into();
            format!(" ({key} is now {})", stage_words(st))
        }
        _ => String::new(),
    }
}

/// After to-do #n is closed or reopened on `day`: a step listing it whose to-dos are now all done turns
/// built (its end moves to `day` when the step finishes early); a built step that gets an open to-do back
/// is in progress again. Steps with no to-do stay manual. Says what changed.
pub fn follow_todo(j: &mut Journal, n: u64, day: &str) -> String {
    let open: Vec<u64> = j.items.iter().filter(|it| it.is_open_todo()).filter_map(|it| it.num).collect();
    let finished = parse_day(day);
    let mut out = String::new();
    for (key, s) in j.sections.iter_mut() {
        let mut changed = false;
        for p in s.phases.iter_mut().filter(|p| p.todos.contains(&n)) {
            let all_done = p.todos.iter().all(|t| !open.contains(t));
            if all_done && p.stage != "built" {
                p.stage = "built".into();
                let started = p.start.as_deref().and_then(parse_day);
                let planned = p.end.as_deref().and_then(parse_day);
                if finished.is_some_and(|f| planned.is_some_and(|e| f < e) && started.is_none_or(|s| s <= f)) {
                    p.end = Some(day.into());
                    p.approx = None;
                }
                out += &format!("; step built: {key} {}", p.name);
                changed = true;
            } else if !all_done && p.stage == "built" {
                p.stage = "progress".into();
                out += &format!("; step in progress again: {key} {}", p.name);
                changed = true;
            }
        }
        if changed {
            out += &derive(key, s);
        }
    }
    out
}

/// Phase numbers or names -> the phases' names as spelled, each once. `KEY:phase` (number or name) is a
/// phase of another workstream, kept as `KEY:Name`. `own` is the phase being changed: it can't come after itself.
fn resolve_after(j: &Journal, key: &str, specs: &[String], own: Option<usize>) -> Result<Vec<String>> {
    let Some(s) = j.sections.get(key) else { bail!("no workstream {key}") };
    let mut out: Vec<String> = Vec::new();
    for spec in specs {
        let name = match other_phase(j, key, spec) {
            Some((k, o)) => format!("{k}:{}", o.phases[find(k, o, split_block(spec).map_or("", |x| x.1))?].name),
            None => {
                let i = find(key, s, spec)?;
                if Some(i) == own {
                    bail!("a phase can't come after itself");
                }
                s.phases[i].name.clone()
            }
        };
        if !out.contains(&name) {
            out.push(name);
        }
    }
    Ok(out)
}

/// `KEY:phase` naming another workstream (a name with a colon of its own stays a name of this one).
pub fn other_phase<'a>(j: &'a Journal, key: &str, spec: &str) -> Option<(&'a str, &'a Section)> {
    let (k, _) = split_block(spec)?;
    j.sections.get_key_value(k).filter(|(k, _)| k.as_str() != key).map(|(k, s)| (k.as_str(), s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn journal() -> Journal {
        serde_json::from_str(r#"{
  "project": {"name":"P","goal":"","owner":"Ken"},
  "sections": {"A": {"title":"Alpha","anchor":"alpha","stage":"progress","short":"","status":"","phases":[
    {"name":"Data","who":"Ken","stage":"progress","start":"2026-12-01","end":"2026-12-31","approx":true,"todos":[1,2]},
    {"name":"Dashboards","who":"Amanda","stage":"progress","end":"2026-12-31"}]}},
  "items": [
    {"id":"t-1","num":1,"kind":"todo","sec":["A"],"text":"one","created":"2026-12-01","done_on":"2026-12-05"},
    {"id":"t-2","num":2,"kind":"todo","sec":["A"],"text":"two","created":"2026-12-01","done_on":null}
  ]
}"#).unwrap()
    }

    #[test]
    fn a_step_turns_built_when_its_last_todo_is_done_and_back_when_one_reopens() {
        let mut j = journal();
        assert_eq!(follow_todo(&mut j, 1, "2026-12-05"), "", "one to-do still open");
        j.items[1].done_on = Some("2026-12-10".into());
        assert_eq!(follow_todo(&mut j, 2, "2026-12-10"), "; step built: A Data");
        let p = &j.sections["A"].phases[0];
        assert_eq!((p.stage.as_str(), p.end.as_deref(), p.approx), ("built", Some("2026-12-10"), None), "finished early: ends that day");
        assert_eq!(j.sections["A"].phases[1].stage, "progress", "a step with no to-do stays manual");

        j.items[1].done_on = None;
        assert_eq!(follow_todo(&mut j, 2, "2026-12-11"), "; step in progress again: A Data");
        assert_eq!(j.sections["A"].phases[0].stage, "progress");
    }

    #[test]
    fn a_step_can_wait_on_another_workstreams_step_and_follows_its_rename_and_removal() {
        let mut j = journal();
        j.sections.insert("B".into(), j.sections["A"].clone());
        for p in &mut j.sections.get_mut("B").unwrap().phases { p.todos.clear(); }
        set(&mut j, "B", "1", Change { after: Some(vec!["A:2".into(), "Dashboards".into()]), ..Default::default() }).unwrap();
        assert_eq!(j.sections["B"].phases[0].after, ["A:Dashboards", "Dashboards"], "A's step by number, B's own by name");
        assert!(!j.problems().iter().any(|p| p.contains("after")), "{:?}", j.problems());
        assert!(set(&mut j, "B", "1", Change { after: Some(vec!["A:9".into()]), ..Default::default() }).is_err(), "no step 9 in A");

        set(&mut j, "A", "Dashboards", Change { name: Some("Reports".into()), ..Default::default() }).unwrap();
        assert_eq!(j.sections["B"].phases[0].after, ["A:Reports", "Dashboards"], "B's own Dashboards is not A's");
        rm(&mut j, "A", "Reports").unwrap();
        assert_eq!(j.sections["B"].phases[0].after, ["Dashboards"]);
    }

    #[test]
    fn a_late_finish_keeps_the_planned_end() {
        let mut j = journal();
        j.items[1].done_on = Some("2027-01-04".into());
        follow_todo(&mut j, 2, "2027-01-04");
        assert_eq!(j.sections["A"].phases[0].end.as_deref(), Some("2026-12-31"));
    }
}
