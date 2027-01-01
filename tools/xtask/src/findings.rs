//! `cargo xtask findings`: what became of every fault that a reviewer, a fuzzer or a person reported (Govert,
//! 31 December 2026). [`LIST`] has one line a finding; docs/reviews/FINDINGS.md says how it is kept.
//!
//! The command counts the findings by state and area and names the lines that don't hold: a finding is repaired only
//! when its commit is part of this checkout and a test that keeps it is there. It changes nothing.
use crate::cargo;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

pub const LIST: &str = "docs/reviews/findings.tsv";
pub const USAGE: &str = "usage: cargo xtask findings [--state <state>] [--area <area>]";
const HEAD: &str = "source\tfinding\tarea\tstate\twho\tcommit\ttests\twhat goes wrong\tnote";

/// What a person does, not which package does it. The test groups use the same names.
pub const AREAS: [&str; 19] = [
    "calculation", "functions", "formulas", "tables", "filters", "copy", "charts", "pivots", "files", "links", "rules",
    "macros", "addins", "forms", "screen", "views", "printing", "libraries", "testing",
];
/// `open`: nobody has it. `taken`: `who` works on it. `written`: a repair exists, but its commit is not on master or no
/// test is named yet. `repaired`: commit and test are named. `no-fault`: the note says why. `same`: the note names the
/// other finding. `excel`: the answer of Excel is missing. `known`: Excel's answer depends on chance or on what ran before,
/// and ours stays steady on purpose.
pub const STATES: [&str; 8] = ["open", "taken", "written", "repaired", "no-fault", "same", "excel", "known"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Finding {
    pub source: String,
    pub name: String,
    pub area: String,
    pub state: String,
    pub who: String,
    pub commit: String,
    /// Separated by spaces: `<function>` of a Rust test, `<path>`, or `<path>#<words of the case>` with `_` as it stands.
    pub tests: Vec<String>,
    pub title: String,
    pub note: String,
}

pub fn read(text: &str) -> Result<Vec<Finding>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEAD) {
        return Err(format!("{LIST}: the first line must be `{}`", HEAD.replace('\t', " | ")));
    }
    lines
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
        .map(|(at, line)| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [source, name, area, state, who, commit, tests, title, note] = fields[..] else {
                return Err(format!("{LIST}:{}: {} fields instead of 9", at + 2, fields.len()));
            };
            Ok(Finding {
                source: source.into(),
                name: name.into(),
                area: area.into(),
                state: state.into(),
                who: who.into(),
                commit: commit.into(),
                tests: tests.split_whitespace().map(str::to_owned).collect(),
                title: title.into(),
                note: note.into(),
            })
        })
        .collect()
}

/// What doesn't hold in the list itself. `has_test` says whether a named test is in this checkout.
pub fn faults(list: &[Finding], has_test: impl Fn(&str) -> bool) -> Vec<String> {
    let names: BTreeSet<&str> = list.iter().map(|f| f.name.as_str()).collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for f in list {
        let mut say = |what: String| out.push(format!("{} ({}): {what}", f.name, f.source));
        if !seen.insert((&f.source, &f.name)) {
            say("listed twice".into());
        }
        if !STATES.contains(&f.state.as_str()) {
            say(format!("`{}` is no state", f.state));
        }
        if !f.area.is_empty() && !AREAS.contains(&f.area.as_str()) {
            say(format!("`{}` is no area", f.area));
        }
        match f.state.as_str() {
            "taken" | "written" if f.who.is_empty() => say(format!("{} by nobody", f.state)),
            "repaired" if f.commit.is_empty() => say("repaired without a commit".into()),
            "repaired" if f.tests.is_empty() => say("repaired without a test".into()),
            "no-fault" | "excel" | "known" if f.note.is_empty() => say(format!("{} without a reason in the note", f.state)),
            "same" if !f.note.split_whitespace().any(|word| word != f.name && names.contains(word)) => {
                say("the note names no other finding of the list".into());
            }
            _ => {}
        }
        // The test of a repair that waits comes with the repair.
        if f.state == "repaired" {
            for test in f.tests.iter().filter(|test| !has_test(test)) {
                say(format!("no test `{test}` here"));
            }
        }
    }
    out
}

/// The engine workbooks whose difference from Excel is known and stays: `case`, `kind`.
const ENGINE: &str = "crates/calc-host/tests/fixtures/engine";

/// How many engine workbooks differ from Excel and how many of them are known, and what is listed as known and no longer differs.
fn engine(root: &Path) -> Result<(String, Vec<String>), String> {
    let read = |file: &str| fs::read_to_string(root.join(ENGINE).join(file)).map_err(|e| format!("{ENGINE}/{file}: {e}"));
    let summary: serde_json::Value = serde_json::from_str(&read("summary.json")?).map_err(|e| format!("{ENGINE}/summary.json: {e}"))?;
    let differs = |case: &serde_json::Value| {
        ["fail", "constants_differing", "formula_texts_differing", "spilled_differing", "sheet_lists_differing"]
            .iter()
            .any(|what| case["counts"][what].as_u64() != Some(0))
    };
    let cases = summary["cases"].as_object().ok_or_else(|| format!("{ENGINE}/summary.json has no cases"))?;
    let differing: BTreeSet<&str> = cases.iter().filter(|(_, case)| differs(case)).map(|(name, _)| name.as_str()).collect();
    let known = read("known-differences.tsv")?;
    let known: BTreeMap<&str, &str> = known.lines().skip(1).filter_map(|line| line.split_once('\t')).collect();
    let wrong = known.keys().filter(|case| !differing.contains(*case))
        .map(|case| format!("{case}: listed in known-differences.tsv and agrees with Excel, or is no engine workbook")).collect();
    let said = format!("{} of {} engine workbooks differ from Excel: {} open, {} known ({})",
        differing.len(), cases.len(), differing.len().saturating_sub(known.len()), known.len(), count(known.values().copied()));
    Ok((said, wrong))
}

/// Looks for named tests in the files that git tracks.
struct Tests<'a> {
    root: &'a Path,
    functions: BTreeSet<String>,
}
impl<'a> Tests<'a> {
    fn new(root: &'a Path) -> Result<Self, String> {
        // No `\b` before it: git on a Mac doesn't know that sign and finds nothing.
        let found = cargo::git(root, &["grep", "-hoE", r"fn +[A-Za-z0-9_]+", "--", "*.rs"])?;
        let functions = found.lines().filter_map(|line| line.split_whitespace().nth(1)).map(str::to_owned).collect();
        Ok(Self { root, functions })
    }
    fn has(&self, test: &str) -> bool {
        let (path, case) = test.split_once('#').map_or((test, None), |(path, case)| (path, Some(case)));
        // In one of those repositories, which are no part of this checkout.
        if path.starts_with("CalcVBA:") || path.starts_with("soft_x87:") {
            return case.is_some_and(|case| !case.is_empty());
        }
        if !path.contains('/') {
            return self.functions.contains(test);
        }
        match case {
            None => self.root.join(path).exists(),
            Some(case) => {
                !case.is_empty() && fs::read_to_string(self.root.join(path)).is_ok_and(|text| text.contains(case))
            }
        }
    }
}

/// The repaired findings whose commit is not part of this checkout.
fn commits(root: &Path, list: &[Finding]) -> Vec<String> {
    let named: BTreeSet<&str> =
        list.iter().filter(|f| f.state == "repaired" && !f.commit.is_empty()).map(|f| f.commit.as_str()).collect();
    let missing: BTreeSet<&str> = named
        .into_iter()
        .filter(|commit| !commit.starts_with("soft_x87:"))
        .filter(|commit| cargo::git(root, &["merge-base", "--is-ancestor", commit, "HEAD"]).is_err())
        .collect();
    list.iter()
        .filter(|f| f.state == "repaired" && missing.contains(f.commit.as_str()))
        .map(|f| format!("{} ({}): commit {} is not part of this checkout", f.name, f.source, f.commit))
        .collect()
}

fn count<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for name in names {
        *counts.entry(if name.is_empty() { "(none)" } else { name }).or_default() += 1;
    }
    counts.iter().map(|(name, n)| format!("{name} {n}")).collect::<Vec<_>>().join(", ")
}

fn status(root: &Path, args: &[String]) -> Result<bool, String> {
    let (mut state, mut area) = (None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let value = rest.next().ok_or(USAGE)?;
        match arg.as_str() {
            "--state" if STATES.contains(&value.as_str()) => state = Some(value),
            "--area" if AREAS.contains(&value.as_str()) => area = Some(value),
            "--state" => return Err(format!("states: {}", STATES.join(", "))),
            "--area" => return Err(format!("areas: {}", AREAS.join(", "))),
            _ => return Err(USAGE.into()),
        }
    }
    let list = read(&fs::read_to_string(root.join(LIST)).map_err(|e| format!("{LIST}: {e}"))?)?;
    let shown: Vec<&Finding> = list
        .iter()
        .filter(|f| state.is_none_or(|s| *s == f.state) && area.is_none_or(|a| *a == f.area))
        .collect();
    println!("{} findings: {}", shown.len(), count(shown.iter().map(|f| f.state.as_str())));
    let left: Vec<&&Finding> =
        shown.iter().filter(|f| !["repaired", "no-fault", "same", "known"].contains(&f.state.as_str())).collect();
    println!("not closed, by area: {}", count(left.iter().map(|f| f.area.as_str())));
    if state.is_some() || area.is_some() {
        for f in &shown {
            println!("  {}\t{}\t{}\t{}\t{}", f.state, f.area, f.name, f.who, f.title);
        }
    }
    let tests = Tests::new(root)?;
    let mut wrong = faults(&list, |test| tests.has(test));
    let (said, no_longer) = engine(root)?;
    println!("{said}");
    wrong.extend(no_longer);
    if cargo::git(root, &["rev-parse", "--is-shallow-repository"])?.trim() == "true" {
        println!("commits not checked: this clone doesn't have the whole history (`git fetch --unshallow`)");
    } else {
        wrong.extend(commits(root, &list));
    }
    for line in &wrong {
        println!("WRONG {line}");
    }
    Ok(wrong.is_empty())
}

pub fn run(args: &[String]) -> ExitCode {
    let done = std::env::current_dir()
        .map_err(|e| e.to_string())
        .and_then(|cwd| cargo::Workspace::load(&cwd))
        .and_then(|ws| status(&ws.root, args));
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(fields: &str) -> Finding {
        read(&format!("{HEAD}\n{}", fields.replace('|', "\t"))).unwrap().remove(0)
    }

    #[test]
    fn a_finding_is_repaired_only_with_a_commit_and_a_test_that_is_there() {
        let has = |test: &str| test == "a_test";
        let said = |fields: &str| faults(&[line(fields)], has).len();
        assert_eq!(said("reviewer|x|copy|repaired|29|abc|a_test|t|"), 0);
        assert_eq!(said("reviewer|x|copy|repaired|29||a_test|t|"), 1);
        assert_eq!(said("reviewer|x|copy|repaired|29|abc||t|"), 1);
        assert_eq!(said("reviewer|x|copy|repaired|29|abc|another_test|t|"), 1);
        // A repair that waits may name a test that is still on its branch.
        assert_eq!(said("reviewer|x|copy|written|29||another_test|t|"), 0);
        assert_eq!(said("reviewer|x|copy|written|||a_test|t|"), 1);
        assert_eq!(said("reviewer|x|copying|open||||t|"), 1);
        assert_eq!(said("reviewer|x|copy|done||||t|"), 1);
        assert_eq!(said("reviewer|x|copy|no-fault||||t|"), 1);
    }

    #[test]
    fn the_same_finding_names_the_other_one() {
        let one = line("reviewer|one|copy|open||||t|");
        let two = |note: &str| line(&format!("fuzzer|two|copy|same||||t|{note}"));
        assert!(faults(&[one.clone(), two("one")], |_| true).is_empty());
        assert_eq!(faults(&[one.clone(), two("two")], |_| true).len(), 1);
        assert_eq!(faults(&[one.clone(), one], |_| true).len(), 1);
    }

    #[test]
    fn a_line_with_a_field_too_few_is_refused() {
        assert!(read(&format!("{HEAD}\na\tb\n")).is_err());
        assert!(read("source\tfinding\n").is_err());
    }

    #[test]
    fn the_list_of_this_repository_holds() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let list = read(&fs::read_to_string(root.join(LIST)).unwrap()).unwrap();
        let tests = Tests::new(&root).unwrap();
        assert_eq!(faults(&list, |test| tests.has(test)), Vec::<String>::new());
        assert_eq!(engine(&root).unwrap().1, Vec::<String>::new());
    }
}
