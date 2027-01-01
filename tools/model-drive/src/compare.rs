//! Compares two runs: the answers to their last bit first, then the times.
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

fn names(folder: &Path) -> Result<BTreeSet<String>, String> {
    let entries = std::fs::read_dir(folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    Ok(entries.filter_map(|entry| entry.ok()?.file_name().to_str()?.strip_suffix(".times.json").map(str::to_owned)).collect())
}

/// The first answers that differ, and how many do.
fn differences(left: &str, right: &str) -> (usize, Vec<String>) {
    let split = |text: &str| -> std::collections::BTreeMap<(String, String), String> {
        text.lines()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                Some(((parts.next()?.to_owned(), parts.next()?.to_owned()), parts.next()?.to_owned()))
            })
            .collect()
    };
    let (mut left, mut right) = (split(left), split(right));
    // Runs kept before the values of short reads were written have only the digest of each repetition.
    let step = |key: &(String, String)| key.0 == "setup" || key.0.starts_with("round ");
    let old = |held: &std::collections::BTreeMap<(String, String), String>| !held.keys().any(|key| step(key) && !key.1.is_empty());
    if old(&left) || old(&right) {
        for held in [&mut left, &mut right] {
            held.retain(|key, _| !step(key) || key.1.is_empty() && key.0 != "setup");
        }
    }
    let keys: BTreeSet<_> = left.keys().chain(right.keys()).collect();
    let nothing = "nothing".to_owned();
    let mut found = keys
        .into_iter()
        .filter(|key| left.get(*key) != right.get(*key))
        .map(|key| format!("{} {}: {} and {}", key.0, key.1, left.get(key).unwrap_or(&nothing), right.get(key).unwrap_or(&nothing)))
        .collect::<Vec<_>>();
    let count = found.len();
    found.truncate(5);
    (count, found)
}

/// Whether one of the runs failed: the answers beside it are then those of its first rounds at most.
fn failed(times: &Value) -> bool {
    times["runs"].as_array().is_some_and(|runs| runs.iter().any(|run| run.get("failed").is_some()))
}

/// The middle one of the runs' values.
fn middle(times: &Value, of: &[&str]) -> Option<f64> {
    let mut all: Vec<f64> = times["runs"]
        .as_array()?
        .iter()
        .filter_map(|run| of.iter().fold(Some(run), |at, name| at?.get(name))?.as_f64())
        .collect();
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied()
}

fn shown(time: Option<f64>) -> String {
    match time {
        None => "–".to_owned(),
        Some(us) if us < 1000.0 => format!("{us:.0} µs"),
        Some(us) if us < 1_000_000.0 => format!("{:.1} ms", us / 1000.0),
        Some(us) => format!("{:.2} s", us / 1_000_000.0),
    }
}

pub fn main(args: &[String]) -> Result<bool, String> {
    let (left, right, markdown) = match args {
        [left, right] => (Path::new(left), Path::new(right), None),
        [left, right, flag, file] if flag == "--markdown" => (Path::new(left), Path::new(right), Some(file)),
        _ => return Err(crate::USAGE.to_owned()),
    };
    let read = |folder: &Path, name: &str, ending: &str| std::fs::read_to_string(folder.join(format!("{name}{ending}")));
    let mut text = String::from("| Case | Answers | Open | Calculate everything | One repetition | Ratio |\n|---|---|---:|---:|---:|---:|\n");
    let mut same = true;
    for name in names(left)?.union(&names(right)?) {
        let times = |folder: &Path| -> Value {
            read(folder, name, ".times.json").ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
        };
        let (a, b) = (times(left), times(right));
        let answers = match (read(left, name, ".answers.tsv"), read(right, name, ".answers.tsv")) {
            _ if failed(&a) || failed(&b) => {
                same = false;
                "**failed**".to_owned()
            }
            (Ok(left), Ok(right)) => match differences(&left, &right) {
                (0, _) => format!("all {} the same", left.lines().count()),
                (count, first) => {
                    same = false;
                    eprintln!("{name}: {count} differ\n  {}", first.join("\n  "));
                    format!("**{count} differ**")
                }
            },
            _ => {
                same = false;
                "**missing**".to_owned()
            }
        };
        let pair = |of: &[&str]| format!("{} / {}", shown(middle(&a, of)), shown(middle(&b, of)));
        let round = ["round_us", "median"];
        let ratio = middle(&a, &round).zip(middle(&b, &round)).map_or("–".to_owned(), |(a, b)| format!("{:.2}", b / a));
        let _ = writeln!(text, "| {name} | {answers} | {} | {} | {} | {ratio} |", pair(&["open_us"]), pair(&["full_us"]), pair(&round));
    }
    match markdown {
        Some(file) => std::fs::write(file, &text).map_err(|why| format!("{file}: {why}"))?,
        None => print!("{text}"),
    }
    Ok(same)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_last_bit_and_a_missing_answer_both_count() {
        let left = "before\tS!A1\tn:3ff0000000000000\nround 0\t\t01\n";
        assert_eq!(differences(left, left).0, 0);
        assert_eq!(differences(left, "before\tS!A1\tn:3ff0000000000001\n").0, 2);
    }

    /// A repetition's short read is named by its cell; an older run without those values is compared by its digests.
    #[test]
    fn a_differing_repetition_names_its_cell() {
        let new = "round 0\tS!A1\tn:01\nround 0\t\taa\n";
        let (count, named) = differences(new, "round 0\tS!A1\tn:02\nround 0\t\tbb\n");
        assert_eq!((count, named[1].as_str()), (2, "round 0 S!A1: n:01 and n:02"));
        assert_eq!(differences(new, "round 0\t\taa\n").0, 0);
        assert_eq!(differences(new, "round 0\t\tbb\n").0, 1);
        assert_eq!(differences("setup\tS!A1\tn:01\nsetup\t\taa\n", "setup\tS!A1\tn:02\nsetup\t\tbb\n").0, 2);
    }

    /// What a run that failed leaves is no answer, neither its first round's nor that of an earlier run in the folder.
    #[test]
    fn a_failed_run_is_never_the_same() {
        let at = std::env::temp_dir().join(format!("model-drive-failed-{}", std::process::id()));
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let compared = |left: &str, right: &str| main(&[text(&at.join(left)), text(&at.join(right)), "--markdown".into(), text(&at.join("report.md"))]);
        let keep = |folder: &str, runs: &str| {
            std::fs::create_dir_all(at.join(folder)).unwrap();
            std::fs::write(at.join(folder).join("total.times.json"), format!("{{\"runs\": [{runs}]}}")).unwrap();
            std::fs::write(at.join(folder).join("total.answers.tsv"), "after\tS!A1\tn:402e000000000000\n").unwrap();
        };
        let good = "{\"open_us\": 5.0}";
        keep("good", good);
        keep("again", &format!("{good}, {good}"));
        keep("half", &format!("{good}, {{\"failed\": \"its answers differ\"}}"));
        assert_eq!(compared("good", "again"), Ok(true));
        assert_eq!(compared("good", "half"), Ok(false));
        assert_eq!(compared("half", "half"), Ok(false));
        assert!(std::fs::read_to_string(at.join("report.md")).unwrap().contains("| total | **failed** |"));

        // The library is not there, so nothing is opened, and the answers of the earlier run go.
        std::fs::write(at.join("total.drive.json"), r#"{"format": "dnacalc-drive/1", "case": "total", "workbook": "none.xlsx",
            "each": [["read", "S!A1"]], "whole": ["S!A1"]}"#).unwrap();
        keep("reused", good);
        let run = [text(&at.join("total.drive.json")), "--route".into(), "lib".into(), "--library".into(), text(&at.join("none")),
            "--out".into(), text(&at.join("reused"))];
        assert_eq!(crate::run::main(&run), Ok(false));
        assert!(!at.join("reused/total.answers.tsv").exists());
        assert_eq!(compared("good", "reused"), Ok(false));

        // The same for a case that this run leaves out.
        std::fs::write(at.join("total.drive.json"), r#"{"format": "dnacalc-drive/1", "case": "total", "workbook": "none.xlsx",
            "each": [["read", "S!A1"]], "whole": ["S!A1"], "addins": ["fixture.xll"]}"#).unwrap();
        keep("reused", good);
        assert_eq!(crate::run::main(&run), Ok(true));
        assert!(!at.join("reused/total.answers.tsv").exists());
        std::fs::remove_dir_all(&at).unwrap();
    }
}
