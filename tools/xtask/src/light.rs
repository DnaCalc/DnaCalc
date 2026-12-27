//! How much `cargo xtask check` does for a change (Govert, 27 December 2026). The files that changed decide:
//!
//! - **documents**: nothing is compiled or tested;
//! - **part**: the changed packages are compiled and tested, without the slow tests ([`SLOW_TESTS`]) of their other
//!   parts;
//! - **full**: a change of the engine core ([`ENGINE`]) runs every test of the changed packages. A change of the shared
//!   types ([`SHARED`]) or of the workspace's build files also runs the tests of all packages built on them, without
//!   the slow ones of packages that did not change.
//!
//! In the last two every package built on a changed one is compiled too. The nightly build runs every test, whatever
//! the level was. When a change has passed and only master moved, the next check compiles it and does not repeat its
//! tests.
use crate::cargo;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The engine core: every calculated value goes through these. AGENTS.md lists both groups.
pub const ENGINE: [&str; 4] = ["calc-func", "calc-fml", "calc-engine", "calc-formula-kernel"];
/// The shared types: most packages are built on these.
pub const SHARED: [&str; 9] = [
    "calc-value",
    "calc-catalogue",
    "calc-syntax",
    "calc-doc-model",
    "calc-session-types",
    "calc-skin",
    "calc-object-model",
    "calc-macro-security",
    "calc-verdict",
];

pub fn shared(touched: &BTreeSet<String>) -> bool {
    SHARED.iter().any(|name| touched.contains(*name))
}

/// The tests that take long, one a line: package, seconds, name. `cargo xtask check --times` writes it.
pub const SLOW_TESTS: &str = "tools/xtask/slow-tests.tsv";
/// A test that takes longer than this many seconds is slow.
pub const SLOW: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Documents,
    Part,
    Full,
}
impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Documents => "documents",
            Level::Part => "part",
            Level::Full => "full",
        }
    }
}

/// The level for a change of `touched`, and why.
pub fn choose(touched: &BTreeSet<String>, asked: bool, build_files: bool) -> (Level, String) {
    let core: Vec<&str> = ENGINE.into_iter().chain(SHARED).filter(|name| touched.contains(*name)).collect();
    if asked {
        (Level::Full, "asked for".into())
    } else if build_files {
        (Level::Full, "Cargo.toml, Cargo.lock or the toolchain of the workspace changed".into())
    } else if !core.is_empty() {
        (Level::Full, format!("the engine core or shared types changed: {}", core.join(", ")))
    } else if touched.is_empty() {
        (Level::Documents, "no source of a package changed".into())
    } else {
        let names: Vec<&str> = touched.iter().map(String::as_str).collect();
        (Level::Part, format!("only {} changed, neither engine core nor shared types", names.join(", ")))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slow {
    pub package: String,
    pub seconds: f64,
    pub name: String,
}

pub fn slow_tests(root: &Path) -> Vec<Slow> {
    let text = fs::read_to_string(root.join(SLOW_TESTS)).unwrap_or_default();
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some(Slow {
                package: fields.next()?.into(),
                seconds: fields.next()?.parse().ok()?,
                name: fields.next()?.into(),
            })
        })
        .collect()
}

/// `text` with the new times of `packages` in place of their old ones.
pub fn write_slow_tests(root: &Path, packages: &BTreeSet<String>, times: Vec<Slow>) -> Result<usize, String> {
    let mut all: Vec<Slow> =
        slow_tests(root).into_iter().filter(|slow| !packages.contains(&slow.package)).collect();
    all.extend(times.into_iter().filter(|slow| slow.seconds > SLOW));
    all.sort_by(|a, b| (&a.package, &a.name).cmp(&(&b.package, &b.name)));
    let mut text = format!(
        "# Tests that took more than {SLOW} seconds. `cargo xtask check` leaves them to the nightly build unless the change is\n\
         # in their part. Written by `cargo xtask check --times`: package, seconds, name.\n"
    );
    for slow in &all {
        text += &format!("{}\t{:.0}\t{}\n", slow.package, slow.seconds, slow.name);
    }
    fs::write(root.join(SLOW_TESTS), text).map_err(|e| e.to_string())?;
    Ok(all.len())
}

/// The first word of each name in `path`, without a plural's s: what a file or a test is about.
fn subjects<'a>(names: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    names
        .filter_map(|name| name.split(['_', '-', '.', ' ']).find(|word| !word.is_empty()))
        .map(|word| word.strip_suffix('s').unwrap_or(word).to_lowercase())
        .filter(|word| word.len() > 3 && !["main", "test", "fixture", "support"].contains(&word.as_str()))
        .collect()
}

/// Splits the slow tests of `packages` into those that run and those left to the night. At the full level the slow tests
/// of the changed packages run; below it only those of the part that `paths` changed. A test belongs to the part when its module or its name begins with the same word as a changed file or folder: a change in
/// `src/pivot_groups.rs` runs the slow tests in `pivot_forms`.
pub fn split_slow(
    slow: Vec<Slow>,
    level: Level,
    touched: &BTreeSet<String>,
    packages: &BTreeSet<String>,
    paths: &BTreeSet<String>,
) -> (Vec<Slow>, Vec<Slow>) {
    let changed = subjects(paths.iter().flat_map(|path| {
        // Below the package's src or tests; the package's own name says nothing about the part.
        let below = path.split_once("/src/").or_else(|| path.split_once("/tests/"));
        below.map_or("", |(_, rest)| rest).split('/')
    }));
    slow.into_iter()
        .filter(|slow| packages.contains(&slow.package))
        .partition(|slow| {
            touched.contains(&slow.package)
                && (level == Level::Full || !subjects(slow.name.split("::")).is_disjoint(&changed))
        })
}

/// The names and times in the output of a run with libtest's `--report-time`.
pub fn read_times(text: &str) -> Vec<(String, f64)> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.trim().strip_prefix("test ")?.split_once(" ... ")?;
            let seconds = rest.rsplit_once('<')?.1.strip_suffix("s>")?.parse().ok()?;
            Some((name.split(" - should panic").next()?.to_owned(), seconds))
        })
        .collect()
}

/// What this clone's own change is: its files with their content, whatever master did meanwhile.
pub fn change(root: &Path, paths: &BTreeSet<String>) -> Result<BTreeMap<String, String>, String> {
    let mut change = BTreeMap::new();
    for path in paths {
        let hash = if root.join(path).is_file() {
            cargo::git(root, &["hash-object", "--", path])?.trim().to_owned()
        } else {
            "deleted".to_owned()
        };
        change.insert(path.clone(), hash);
    }
    Ok(change)
}

fn passed_file(root: &Path) -> PathBuf {
    root.join("target/check/passed.json")
}

/// Whether the same change passed at this level or a higher one.
pub fn passed_before(root: &Path, level: Level, change: &BTreeMap<String, String>) -> bool {
    let Some(passed) = fs::read_to_string(passed_file(root))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return false;
    };
    let enough = passed["level"] == level.name() || passed["level"] == Level::Full.name();
    enough && !change.is_empty() && passed["change"] == json!(change)
}

pub fn remember(root: &Path, level: Level, change: &BTreeMap<String, String>) -> Result<(), String> {
    fs::write(passed_file(root), json!({"level":level.name(),"change":change}).to_string()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_changed_packages_choose_the_level() {
        let level = |names: &[&str], build| choose(&set(names), false, build).0;
        assert_eq!(level(&[], false), Level::Documents);
        assert_eq!(level(&["calc-host", "dna-shell"], false), Level::Part);
        assert_eq!(level(&["calc-host", "calc-engine"], false), Level::Full);
        assert_eq!(level(&["calc-host"], true), Level::Full);
        assert_eq!(choose(&set(&["calc-host"]), true, false).0, Level::Full);
    }

    #[test]
    fn slow_tests_run_when_their_part_changed() {
        let slow = |package: &str, name: &str| Slow { package: package.into(), seconds: 9.0, name: name.into() };
        let all = vec![
            slow("calc-host", "pivot_forms::every_form"),
            slow("calc-host", "charts::styles"),
            slow("calc-host", "threads::pivots_alike"),
            slow("calc-host-vba", "pivot_answers::groups"),
        ];
        let host = set(&["calc-host"]);
        let paths = set(&["crates/calc-host/src/pivot_groups.rs", "docs/charts.md"]);
        let (run, left) = split_slow(all.clone(), Level::Part, &host, &host, &paths);
        let names = |list: &[Slow]| list.iter().map(|slow| slow.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&run), ["pivot_forms::every_form", "threads::pivots_alike"]);
        assert_eq!(names(&left), ["charts::styles"]);
        let (run, left) = split_slow(all, Level::Full, &host, &set(&["calc-host", "calc-host-vba"]), &paths);
        assert_eq!((run.len(), names(&left)), (3, vec!["pivot_answers::groups".to_owned()]));
    }

    #[test]
    fn times_are_read_from_libtest() {
        assert_eq!(
            read_times("test a::b ... ok <1.250s>\ntest c - should panic ... ok <0.001s>\ntest d ... ignored\n"),
            [("a::b".to_owned(), 1.25), ("c".to_owned(), 0.001)]
        );
    }

    #[test]
    fn a_change_that_passed_is_known_again_until_it_changes() {
        let root = std::env::temp_dir().join(format!("xtask-light-{}", std::process::id()));
        fs::create_dir_all(root.join("target/check")).unwrap();
        let change = |hash: &str| BTreeMap::from([("a.rs".to_owned(), hash.to_owned())]);
        assert!(!passed_before(&root, Level::Part, &change("1")));
        remember(&root, Level::Part, &change("1")).unwrap();
        assert!(passed_before(&root, Level::Part, &change("1")));
        assert!(!passed_before(&root, Level::Full, &change("1")));
        assert!(!passed_before(&root, Level::Part, &change("2")));
        remember(&root, Level::Full, &change("1")).unwrap();
        assert!(passed_before(&root, Level::Part, &change("1")));
        assert!(!passed_before(&root, Level::Part, &BTreeMap::new()));
        fs::remove_dir_all(root).unwrap();
    }
}
