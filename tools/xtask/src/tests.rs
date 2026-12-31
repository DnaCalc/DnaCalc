//! `cargo xtask tests`: the tests in groups (Govert, 31 December 2026; docs/maintenance/TESTS.md).
//!
//! Every test belongs to one area, by its package and name ([`AREA_LINES`]); no test is moved or marked for it. A few of
//! each area are the quick group ([`QUICK`]).
//!
//! - `tests areas --from <tests.tsv>` counts the tests of a recorded run by area.
//! - `tests quick` and `tests area <area>` run a group and write `tests.tsv`, a line a test with its state as
//!   `cargo xtask systems tests` does, which runs everything.
//!
//! Exit codes: 0 when all is well, 1 when a test failed or is missing, 2 when the work could not be done.
use crate::cargo::{self, Workspace};
use crate::check::{self, Failure};
use crate::findings::AREAS;
use crate::light;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

pub const AREA_LINES: &str = "tools/xtask/test-areas.tsv";
pub const QUICK: &str = "tools/xtask/quick-tests.tsv";
pub const USAGE: &str = "usage: cargo xtask tests areas --from <tests.tsv>\n       cargo xtask tests quick [--out <dir>]\n       cargo xtask tests area <area>[,<area>...] [--fast] [--page <bundle>] [--out <dir>]\n  --fast  without the tests of tools/xtask/slow-tests.tsv\n  --page  also the area's cases in the browser, on a page that `cargo xtask app bundle classic-preview` built";
const SMOKE: &str = "apps/dna-calc-preview/tests/smoke/cases.rs";
/// The package that stands for the page's cases in [`AREA_LINES`].
const PAGE: &str = "page";
/// Windows takes command lines of up to 32,767 characters.
const LINE: usize = 24_000;

/// A line of [`AREA_LINES`].
#[derive(Debug)]
struct Line {
    area: String,
    package: String,
    names: Vec<String>,
}

/// Whether `text` fits `pattern`, in which `*` is any text.
fn fits(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = parts.next().and_then(|first| text.strip_prefix(first)) else { return false };
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return rest.is_empty();
    }
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    true
}

fn lines(text: &str) -> Result<Vec<Line>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .map(|(at, line)| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [area, package, names] = fields[..] else {
                return Err(format!("{AREA_LINES}:{}: {} fields instead of 3", at + 1, fields.len()));
            };
            if !AREAS.contains(&area) {
                return Err(format!("{AREA_LINES}:{}: `{area}` is no area", at + 1));
            }
            Ok(Line {
                area: area.into(),
                package: package.into(),
                names: names.split('|').map(str::to_owned).collect(),
            })
        })
        .collect()
}

fn area<'a>(lines: &'a [Line], package: &str, name: &str) -> Option<&'a str> {
    lines
        .iter()
        .find(|line| fits(&line.package, package) && line.names.iter().any(|pattern| fits(pattern, name)))
        .map(|line| line.area.as_str())
}

/// Whether tests of `package` can be in `area`: the lines after one that takes the whole package don't count.
fn can_hold(lines: &[Line], package: &str, area: &str) -> bool {
    for line in lines.iter().filter(|line| fits(&line.package, package)) {
        if line.area == area {
            return true;
        }
        if line.names.iter().any(|pattern| pattern == "*") {
            return false;
        }
    }
    false
}

/// The groups of the page's cases, read from their source: each has a name, and those of one case say it as an argument.
fn page_groups(source: &str) -> Vec<&str> {
    let Some(at) = source.find("const PREVIEW_GROUPS:") else { return Vec::new() };
    let table = &source[at..];
    let table = &table[..table.find("\n];").unwrap_or(table.len())];
    table
        .lines()
        .map(str::trim)
        .filter_map(|line| {
            let name = line.strip_prefix("name: \"").or_else(|| line.split_once("_case(\"").map(|(_, rest)| rest))?;
            name.split('"').next()
        })
        .collect()
}

/// The quick group: package and name.
fn quick(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
        .map(|(package, name)| (package.into(), name.into()))
        .collect()
}

fn read(root: &Path, path: &str) -> Result<String, String> {
    fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))
}

pub fn run(args: &[String]) -> ExitCode {
    let done = match args.split_first() {
        Some((verb, rest)) if verb == "areas" => areas(rest),
        Some((verb, rest)) if verb == "quick" => group(rest, None),
        Some((verb, rest)) if verb == "area" => match rest.split_first() {
            Some((names, rest)) => group(rest, Some(names)),
            None => Err(USAGE.into()),
        },
        _ => Err(USAGE.into()),
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(why) => {
            eprintln!("tests: {why}");
            ExitCode::from(2)
        }
    }
}

fn workspace() -> Result<Workspace, String> {
    Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)
}

fn areas(args: &[String]) -> Result<bool, String> {
    let [flag, file] = args else { return Err(USAGE.into()) };
    if flag != "--from" {
        return Err(USAGE.into());
    }
    let ws = workspace()?;
    let lines = lines(&read(&ws.root, AREA_LINES)?)?;
    let quick = quick(&read(&ws.root, QUICK)?);
    let mut counts: BTreeMap<&str, [usize; 3]> = AREAS.iter().map(|area| (*area, [0; 3])).collect();
    let mut without = Vec::new();
    let recorded = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    for line in recorded.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [package, _, name, ..] = fields[..] else { return Err(format!("{file}: not a table of tests: {line}")) };
        match area(&lines, package, name) {
            Some(area) => {
                let count = counts.entry(area).or_default();
                count[0] += 1;
                count[1] += usize::from(quick.iter().any(|(p, n)| p == package && n == name));
            }
            None => without.push(line),
        }
    }
    let source = read(&ws.root, SMOKE)?;
    for name in page_groups(&source) {
        match area(&lines, PAGE, name) {
            Some(area) => counts.entry(area).or_default()[2] += 1,
            None => without.push(name),
        }
    }
    println!("{:<12} {:>6} {:>6} {:>12}", "area", "tests", "quick", "page groups");
    for (area, [tests, quick, page]) in &counts {
        println!("{area:<12} {tests:>6} {quick:>6} {page:>12}");
    }
    for line in &without {
        println!("WITHOUT AREA {line}");
    }
    Ok(without.is_empty())
}

/// `cargo test` for `packages`, always all of them: with fewer cargo chooses other features and compiles again.
fn test_command(packages: &BTreeSet<String>) -> Command {
    let mut command = Command::new(cargo::cargo_program());
    command.args(["test", "--locked", "--no-fail-fast", "--all-targets", "--message-format=json-render-diagnostics"]);
    for package in packages {
        command.args(["-p", package]);
    }
    command.arg("--");
    command
}

/// `names` in parts that fit a command line each.
fn parts<'a>(names: impl Iterator<Item = &'a str>, most: usize) -> Vec<Vec<&'a str>> {
    let mut parts: Vec<Vec<&str>> = Vec::new();
    let mut length = most;
    for name in names {
        if length + name.len() + 3 > most {
            parts.push(Vec::new());
            length = 0;
        }
        length += name.len() + 3;
        if let Some(part) = parts.last_mut() {
            part.push(name);
        }
    }
    parts
}

/// Runs the quick group, or all tests of `names`' areas.
fn group(args: &[String], names: Option<&String>) -> Result<bool, String> {
    let ws = workspace()?;
    let (mut fast, mut page, mut out) = (false, None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--fast" if names.is_some() => fast = true,
            "--page" if names.is_some() => page = Some(rest.next().ok_or(USAGE)?),
            "--out" => out = Some(PathBuf::from(rest.next().ok_or(USAGE)?)),
            _ => return Err(USAGE.into()),
        }
    }
    let title = names.map_or("quick", String::as_str);
    let out = out.unwrap_or_else(|| ws.target_dir().join("tests").join(title.replace(',', "-")));
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let out = std::path::absolute(&out).map_err(|e| e.to_string())?;
    let log = out.join("tests.log");
    fs::write(&log, "").map_err(|e| format!("{}: {e}", log.display()))?;

    let lines = lines(&read(&ws.root, AREA_LINES)?)?;
    let wanted: Vec<&str> = names.map_or(Vec::new(), |names| names.split(',').collect());
    if let Some(name) = wanted.iter().find(|name| !AREAS.contains(name)) {
        return Err(format!("`{name}` is no area; the areas are {}", AREAS.join(", ")));
    }
    let quick: BTreeSet<_> = quick(&read(&ws.root, QUICK)?).into_iter().collect();
    let slow: BTreeSet<_> = light::slow_tests(&ws.root).into_iter().map(|slow| (slow.package, slow.name)).collect();
    let packages: BTreeSet<String> = ws
        .members
        .iter()
        .map(|member| member.name.clone())
        .filter(|package| match names {
            None => quick.iter().any(|(p, _)| p == package),
            Some(_) => wanted.iter().any(|area| can_hold(&lines, package, area)),
        })
        .collect();

    println!("TESTS {title}: building {} packages", packages.len());
    let started = Instant::now();
    let mut list = test_command(&packages);
    list.arg("--list");
    let (code, text) = check::run_watched(&ws.root, &mut list, &log, None)?;
    if code != Some(0) {
        return Err(format!("the tests were not built\n{}", check::tail(&text, 60)));
    }
    let built = started.elapsed().as_secs();
    let chosen: BTreeSet<Failure> = check::listed(&ws, &text)
        .into_iter()
        .filter(|test| {
            let key = (test.package.clone(), test.name.clone());
            match names {
                None => quick.contains(&key),
                Some(_) => {
                    area(&lines, &test.package, &test.name).is_some_and(|area| wanted.contains(&area))
                        && !(fast && slow.contains(&key))
                }
            }
        })
        .collect();

    println!("TESTS {title}: built in {built} s, {} tests chosen", chosen.len());
    let started = Instant::now();
    let mut states: BTreeMap<Failure, String> = BTreeMap::new();
    let mut said = String::new();
    let distinct: BTreeSet<&str> = chosen.iter().map(|test| test.name.as_str()).collect();
    for part in parts(distinct.into_iter(), LINE) {
        let mut test = test_command(&packages);
        test.arg("--exact").args(part);
        let (_, text) = check::run_watched(&ws.root, &mut test, &log, None)?;
        // A test of the same name in another package may have run too.
        states.extend(check::states(&ws, &text).into_iter().filter(|(test, _)| chosen.contains(test)));
        said += &text;
    }
    let seconds = started.elapsed().as_secs();

    let mut bad = 0;
    let mut table = String::new();
    for test in &chosen {
        // A program that crashed leaves its other tests without a state.
        let state = states.get(test).map_or("no result", String::as_str);
        table += &format!("{}\t{}\t{}\t{state}\n", test.package, test.target, test.name);
        if state != "ok" && state != "ignored" {
            bad += 1;
            println!("{state} {} {} {}", test.package, test.target, test.name);
        }
    }
    if names.is_none() {
        for (package, name) in quick.iter().filter(|(p, n)| !chosen.iter().any(|t| t.package == *p && t.name == *n)) {
            bad += 1;
            println!("MISSING {package} {name}: {QUICK} names it, but there is no such test");
        }
    }
    fs::write(out.join("tests.tsv"), table).map_err(|e| e.to_string())?;
    if bad > 0 {
        println!("{}", check::tail(&said, 60));
    }

    let source = read(&ws.root, SMOKE)?;
    let page_groups: Vec<&str> = page_groups(&source)
        .into_iter()
        .filter(|name| area(&lines, PAGE, name).is_some_and(|area| wanted.contains(&area)))
        .collect();
    let mut page_well = true;
    if let Some(bundle) = page
        && !page_groups.is_empty()
    {
        let mut smoke = Command::new(cargo::cargo_program());
        smoke.current_dir(&ws.root).args(["xtask", "app", "smoke", "classic-preview", "--bundle", bundle]);
        smoke.args(page_groups.iter().flat_map(|name| ["--group", name]));
        page_well = smoke.status().map_err(|e| e.to_string())?.success();
    } else if !page_groups.is_empty() {
        println!("TESTS {title}: {} groups of cases in the browser were not run (--page <bundle>)", page_groups.len());
    }
    println!(
        "TESTS {title}: {} of {} passed, {bad} bad, in {seconds} s; {}",
        states.values().filter(|state| *state == "ok").count(),
        chosen.len(),
        out.join("tests.tsv").display()
    );
    Ok(bad == 0 && page_well)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn a_pattern_fits_any_text_at_its_stars() {
        assert!(fits("*", "") && fits("a*", "ab") && fits("*pivot*", "a_pivot_b") && fits("a*b*c", "a1b2b3c"));
        assert!(fits("exact", "exact") && !fits("exact", "exactly") && !fits("a*c", "ab") && !fits("*b", "abc"));
        assert!(!fits("ab*ba", "aba"), "the ends don't overlap");
    }

    #[test]
    fn every_test_and_every_case_of_the_page_has_an_area() {
        let root = root();
        let lines = lines(&read(&root, AREA_LINES).unwrap()).unwrap();
        // A package that a line takes whole leaves no test of it without an area.
        let whole = |package: &str| {
            lines.iter().any(|line| fits(&line.package, package) && line.names.iter().any(|pattern| pattern == "*"))
        };
        let ws = Workspace::load(&root).unwrap();
        let without: Vec<_> = ws.members.iter().map(|m| m.name.as_str()).filter(|name| !whole(name)).collect();
        assert!(without.is_empty(), "{AREA_LINES} needs a line with `*` for {without:?}");
        assert!(whole(PAGE));
        let known = |package: &str| package == PAGE || ws.members.iter().any(|member| fits(package, &member.name));
        let unknown: Vec<_> = lines.iter().map(|line| line.package.as_str()).filter(|name| !known(name)).collect();
        assert!(unknown.is_empty(), "{AREA_LINES} names packages that are not here: {unknown:?}");
        let source = read(&root, SMOKE).unwrap();
        assert!(page_groups(&source).len() > 300, "the groups of the page's cases are read from {SMOKE}");
    }

    #[test]
    fn the_first_line_that_fits_decides() {
        let lines = lines("# c\nfiles\ta\tx::*\ncharts\t*\t*chart*\nmacros\ta\t*\nviews\tb\t*\n").unwrap();
        assert_eq!(area(&lines, "a", "x::a_chart"), Some("files"));
        assert_eq!(area(&lines, "a", "y::a_chart"), Some("charts"));
        assert_eq!(area(&lines, "a", "y"), Some("macros"));
        assert_eq!(area(&lines, "c", "y"), None);
        assert!(can_hold(&lines, "b", "charts") && !can_hold(&lines, "b", "macros"));
    }

    #[test]
    fn many_names_are_run_in_parts() {
        assert_eq!(parts(["aaaa", "bbbb", "cc"].into_iter(), 14), [vec!["aaaa", "bbbb"], vec!["cc"]]);
        assert!(parts(std::iter::empty(), 14).is_empty());
    }

    #[test]
    fn the_quick_group_has_tests_of_every_area_and_stays_quick() {
        let root = root();
        let lines = lines(&read(&root, AREA_LINES).unwrap()).unwrap();
        let quick = quick(&read(&root, QUICK).unwrap());
        let held: BTreeSet<_> = quick.iter().filter_map(|(package, name)| area(&lines, package, name)).collect();
        let missing: Vec<_> = AREAS.iter().filter(|area| !held.contains(**area)).collect();
        assert!(missing.is_empty(), "{QUICK} has no test of {missing:?}");
        let seconds: f64 = light::slow_tests(&root)
            .iter()
            .filter(|slow| quick.iter().any(|(package, name)| slow.package == *package && slow.name == *name))
            .map(|slow| slow.seconds)
            .sum();
        assert!(seconds <= 240.0, "the slow tests of {QUICK} take {seconds} s by {}", light::SLOW_TESTS);
    }
}
