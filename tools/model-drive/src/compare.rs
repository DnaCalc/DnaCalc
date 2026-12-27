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
    let (left, right) = (split(left), split(right));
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
        let answers = match (read(left, name, ".answers.tsv"), read(right, name, ".answers.tsv")) {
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
        let times = |folder: &Path| -> Value {
            read(folder, name, ".times.json").ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
        };
        let (a, b) = (times(left), times(right));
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
}
