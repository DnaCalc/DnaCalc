//! The workbook fuzzer (docs/design/workbook-fuzzer.md): it makes workbooks and edits, checks what must
//! hold of every workbook, and shrinks what fails to a case small enough to read.
//!
//! `run` starts worker processes, because a stack overflow or an endless loop ends a process and must be a
//! finding like any other. Each worker makes, checks and shrinks on its own, and they share what they
//! keep through the output folder:
//!
//! | Path | What |
//! |---|---|
//! | `corpus/*.json` | cases that showed new behaviour, read again by the next run |
//! | `arms/<worker>.txt` | what each way of making a case has given |
//! | `findings/*.json` | one shrunk case for each finding, a scenario with a `fuzz` member that says what fails |
//! | `status-<worker>.json` | counts, written every few seconds |

mod always;
mod case;
mod cuts;
mod displays;
mod explain;
mod make;
mod properties;
mod run;
mod search;
mod texts;
mod values;
mod waves;

use case::Case;
use properties::{Property, check, quiet_panics};
use serde_json::Value;
use std::path::PathBuf;
use std::process::ExitCode;

pub const USAGE: &str = "usage: workbook-fuzz run [--seconds <S>] [--jobs <N>] [--seed <N>] [--out <dir>] [--corpus <dir>]...
       workbook-fuzz check <case.json>... [--property <name>]
       workbook-fuzz shrink <case.json> [--property <name>] [--out <case.json>]
       workbook-fuzz traces <case.json>... --out <dir> [--most <formulas>]
       workbook-fuzz questions --corpus <dir>... --out <dir> [--count <N>]
       workbook-fuzz values [<case.json>...] --out <file> [--seed <N>] [--count <N>]
       workbook-fuzz books <list of files> --out <file> [--from <number>] (adds to the file)
       workbook-fuzz files [--target all|xlsx|xlsb|xls|vba] [--seconds <S>] ... (broken files, readers.rs)";

/// The command line: positional arguments and `--name value` pairs.
struct Arguments {
    plain: Vec<String>,
    named: Vec<(String, String)>,
}

impl Arguments {
    fn read(args: &[String]) -> Result<Self, String> {
        let mut out = Arguments {
            plain: Vec::new(),
            named: Vec::new(),
        };
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            match arg.strip_prefix("--") {
                Some(name) => {
                    let value = rest.next().ok_or_else(|| format!("{arg} needs a value"))?;
                    out.named.push((name.to_owned(), value.clone()));
                }
                None => out.plain.push(arg.clone()),
            }
        }
        Ok(out)
    }

    fn all(&self, name: &str) -> impl Iterator<Item = &str> {
        self.named
            .iter()
            .filter(move |(held, _)| held == name)
            .map(|(_, value)| value.as_str())
    }

    fn number(&self, name: &str, otherwise: u64) -> Result<u64, String> {
        self.all(name).last().map_or(Ok(otherwise), |value| {
            value
                .parse()
                .map_err(|_| format!("--{name} needs a whole number"))
        })
    }

    fn property(&self) -> Result<Option<Property>, String> {
        self.all("property")
            .last()
            .map(|name| Property::named(name).ok_or_else(|| format!("{name:?} is no property")))
            .transpose()
    }
}

fn read_case(path: &str) -> Result<Case, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let document: Value =
        serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
    Case::read(&document).ok_or_else(|| format!("{path} is no case the fuzzer can hold"))
}

/// Runs a command; `Ok(false)` when a property does not hold.
fn command(args: &[String]) -> Result<bool, String> {
    let Some((verb, rest)) = args.split_first() else {
        return Err("no command".to_owned());
    };
    let given = Arguments::read(rest)?;
    match verb.as_str() {
        "run" => search::run(&search::Plan {
            seconds: given.number("seconds", 60)?,
            jobs: given.number(
                "jobs",
                std::thread::available_parallelism().map_or(2, |n| n.get() as u64),
            )?,
            seed: given.number("seed", 1)?,
            out: PathBuf::from(given.all("out").last().unwrap_or("target/workbook-fuzz")),
            corpus: given.all("corpus").map(PathBuf::from).collect(),
        }),
        "worker" => search::work(&search::Worker {
            index: given.number("index", 0)?,
            seconds: given.number("seconds", 60)?,
            seed: given.number("seed", 1)?,
            out: PathBuf::from(given.all("out").last().ok_or("a worker needs --out")?),
            corpus: given.all("corpus").map(PathBuf::from).collect(),
        }),
        "check" => {
            quiet_panics();
            let properties = given
                .property()?
                .map_or(Property::ALL.to_vec(), |property| vec![property]);
            let mut holds = true;
            for path in &given.plain {
                let checked = check(&read_case(path)?, &properties);
                for (name, why) in &checked.refused_entries {
                    println!("{path}: {name} was not entered: {why}");
                }
                for failure in &checked.failures {
                    println!(
                        "{path}: {}: {}\n    {}",
                        failure.property.name(),
                        failure.kind,
                        failure.detail
                    );
                }
                holds &= checked.failures.is_empty();
                println!(
                    "{path}: {} comparisons, {} left out",
                    checked.compared, checked.skipped
                );
            }
            Ok(holds)
        }
        "values" => {
            quiet_panics();
            let names = values::names(&given.plain)?;
            let kept: Vec<(String, Case)> = (names.into_iter().zip(&given.plain))
                .map(|(name, path)| Ok((name, read_case(path)?)))
                .collect::<Result<_, String>>()?;
            let out = given.all("out").last().ok_or("values needs --out")?;
            let file = std::fs::File::create(out).map_err(|error| format!("{out}: {error}"))?;
            let mut file = std::io::BufWriter::new(file);
            values::all(&kept, given.number("seed", 1)?, given.number("count", 1000)?, &mut file)
                .and_then(|()| std::io::Write::flush(&mut file))
                .map_err(|error| format!("{out}: {error}"))?;
            Ok(true)
        }
        "books" => {
            quiet_panics();
            let [list] = given.plain.as_slice() else {
                return Err("books takes one list of files".to_owned());
            };
            let list = std::fs::read_to_string(list).map_err(|error| format!("{list}: {error}"))?;
            let list: Vec<&str> = list.lines().collect();
            let out = given.all("out").last().ok_or("books needs --out")?;
            let file = std::fs::OpenOptions::new().create(true).append(true).open(out);
            let mut file = std::io::BufWriter::new(file.map_err(|error| format!("{out}: {error}"))?);
            values::books(&list, given.number("from", 0)? as usize, &mut file)
                .map_err(|error| format!("{out}: {error}"))?;
            Ok(true)
        }
        "shrink" => {
            quiet_panics();
            let [path] = given.plain.as_slice() else {
                return Err("shrink takes one case".to_owned());
            };
            let case = read_case(path)?;
            let (small, failure) = if let Some(property) = given.property()? {
                let failure = check(&case, &[property])
                    .failures
                    .into_iter()
                    .next()
                    .ok_or_else(|| format!("{} holds for this case", property.name()))?;
                search::shrink(case, failure)
            } else {
                let program = std::env::current_exe().map_err(|error| error.to_string())?;
                search::shrink_outside(&program, &std::env::temp_dir(), case)
                    .ok_or("this case ends no process; name a --property that it breaks")?
            };
            let text = search::document(&small, &failure, 0, "");
            match given.all("out").last() {
                Some(out) => {
                    std::fs::write(out, text).map_err(|error| format!("{out}: {error}"))?
                }
                None => print!("{text}"),
            }
            Ok(false)
        }
        "traces" => {
            let out = PathBuf::from(given.all("out").last().ok_or("traces needs --out")?);
            std::fs::create_dir_all(&out).map_err(|why| why.to_string())?;
            let mut count = 0;
            for path in &given.plain {
                calc_host::record_schedule();
                let ran = run::run(&read_case(path)?, run::Way::default());
                let records = calc_host::take_schedule();
                ran?;
                for (trace, config) in waves::traces(&records, given.number("most", 7)? as usize) {
                    count += 1;
                    for (kind, text) in [("jsonl", trace), ("cfg", config)] {
                        std::fs::write(out.join(format!("{count}.{kind}")), text)
                            .map_err(|why| why.to_string())?;
                    }
                }
            }
            println!("{count} recalculations written to {}", out.display());
            Ok(true)
        }
        "questions" => {
            let folders: Vec<PathBuf> = given.all("corpus").map(PathBuf::from).collect();
            let out = given.all("out").last().ok_or("questions needs --out")?;
            search::questions(
                &folders,
                given.number("count", 40)? as usize,
                &PathBuf::from(out),
            )
        }
        other => Err(format!("{other:?} is no command")),
    }
}

pub fn main(args: &[String]) -> ExitCode {
    if let Some((verb, rest)) = args.split_first()
        && verb == "files"
    {
        return crate::readers::run(rest);
    }
    match command(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(why) => {
            eprintln!("workbook-fuzz: {why}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// The committed cases (`cases/`). One that failed names the property it broke: it holds now, or `known.tsv`
/// has the bead of what it still shows. The `holds-` cases keep every property.
/// The file of the workbook a scenario describes, before its steps.
pub(crate) fn built_book(scenario: &serde_json::Value) -> Result<Vec<u8>, String> {
    let mut case = case::Case::read(scenario).ok_or("the scenario describes no workbook")?;
    case.steps.clear();
    let mut session = run::start(&case, run::Way::default())?.session;
    let mut saved = Vec::new();
    session
        .save(&calc_doc::SavePolicy::default(), &mut saved)
        .map_err(|error| error.to_string())?;
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fault that a run ever reported, shrunk (`found.jsonl`, a case a line), under the property it broke. The
    /// `slow` ones fill a million cells or more and are for `cargo xtask workbook-fuzz check`.
    #[test]
    fn every_fault_found_is_gone_or_has_a_bead() {
        quiet_panics();
        let known = search::known();
        let cases: Vec<Value> = include_str!("../found.jsonl")
            .lines()
            .map(|line| serde_json::from_str(line).expect("a case is JSON"))
            .filter(|document: &Value| document["slow"] != true)
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let trouble = std::sync::Mutex::new(Vec::new());
        let judge = || {
            while let Some(document) = cases.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                let name = document["fuzz"]["property"].as_str().expect("the property a case broke");
                let property = Property::named(name).expect("the name of a property");
                let case = Case::read(document).unwrap_or_else(|| panic!("{} is no case", document["case"]));
                for failure in check(&case, &[property]).failures {
                    let signature = search::signature(&case, &failure);
                    if search::known_as(&known, &signature).is_none() {
                        let told = format!("{}: {signature}\n    {}", document["case"], failure.detail);
                        trouble.lock().expect("no judge panics").push(told);
                    }
                }
            }
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                // A session's calculations go deeper than a thread's usual stack.
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn_scoped(scope, judge)
                    .expect("a thread");
            }
        });
        let trouble = trouble.into_inner().expect("no judge panics");
        assert!(trouble.is_empty(), "\n{}", trouble.join("\n"));
    }

    /// What differs between two ways to the same workbook, or from the formula's text, in Excel too (fuzzer-against-excel).
    #[test]
    fn what_excel_does_too_is_no_finding() {
        quiet_panics();
        let sheet = |cells: Value, names: Value, steps: Value| {
            let document = serde_json::json!({"workbook": {"names": names, "sheets": [{"name": "Grid", "cells": cells}]}, "steps": steps});
            let case = Case::read(&document).expect("a case");
            let properties = [Property::Explained, Property::Fresh, Property::Loaded, Property::Reopened, Property::Save, Property::Undo];
            let told: Vec<_> = check(&case, &properties).failures.into_iter().map(|failure| failure.detail).collect();
            assert!(told.is_empty(), "{told:?}");
        };
        let none = || serde_json::json!([]);
        let formats = serde_json::json!([["number-format", "Grid!A1", "\"$\"0"], ["number-format", "Grid!A1", "0"], ["calculate-full"]]);
        sheet(serde_json::json!({"F1": "=CELL(\"format\")"}), none(), formats);
        let rounding = serde_json::json!({"C2": "=ROUND(8E+307*2,-308)", "D2": "=IFERROR(C2,42)"});
        sheet(rounding, none(), serde_json::json!([["set", "Grid!F2", 1], ["set", "Grid!F3", 1]]));
        let lines = serde_json::json!({"C3": "=ROWS(A1:A1048576)"});
        sheet(lines, none(), serde_json::json!([["fill-down", "Grid!C3:C4"]]));
        let records = serde_json::json!({"F1": "=DCOUNT(A1:A10,,E1:E2)"});
        sheet(records, none(), serde_json::json!([["hide-rows", "Grid", 11, 1], ["calculate-full"], ["show-rows", "Grid", 11, 1], ["calculate-full"]]));
        let rate = serde_json::json!([{"name": "Rate", "refers_to": "=0.25"}]);
        sheet(serde_json::json!({"E2": "=Rate"}), rate, serde_json::json!([["name", "Rate", "=Grid!$B$4:$B$4"]]));
        let fee = serde_json::json!([{"name": "Fee", "refers_to": "=Grid!$H$5"}]);
        sheet(serde_json::json!({"C2": "=Fee"}), fee, serde_json::json!([["name", "Fee", "=Grid!$H$5:$H$6"]]));
    }

    /// A file holds 0 for a subnormal result, as Excel writes it. The saved workbook is still calculated, and shows the
    /// result again.
    #[test]
    fn a_saved_zero_for_a_subnormal_result_is_what_the_writer_owes() {
        quiet_panics();
        let compared = |formula: &str| {
            let cells = serde_json::json!({"A1": 1, "B1": formula, "C1": "=B1*2^1022"});
            let case = serde_json::json!({"workbook": {"sheets": [{"name": "Grid", "cells": cells}]}, "steps": []});
            let checked = check(&Case::read(&case).expect("a case"), &[Property::Save, Property::Loaded]);
            let failures: Vec<_> = checked.failures.iter().map(|failure| &failure.detail).collect();
            assert!(failures.is_empty(), "{formula}: {failures:?}");
            checked.compared
        };
        let ordinary = compared("=1.5*2^-1021-2^-1021");
        assert!(ordinary > 2);
        for formula in ["=1.5*2^-1022-2^-1022", "=2^-1022-1.5*2^-1022"] {
            assert_eq!(compared(formula), ordinary, "{formula}");
        }
    }

    #[test]
    fn committed_cases_hold_or_have_a_bead() {
        quiet_panics();
        let known = search::known();
        let mut trouble = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/cases"))
            .expect("the folder of cases")
        {
            let path = entry.expect("a file of the folder").path();
            let text = std::fs::read_to_string(&path).expect("a readable file");
            let document: Value = serde_json::from_str(&text).expect("a case is JSON");
            let properties = document["fuzz"]["property"]
                .as_str()
                .map_or(Property::ALL.to_vec(), |name| {
                    vec![Property::named(name).expect("the name of a property")]
                });
            let case =
                Case::read(&document).unwrap_or_else(|| panic!("{} is no case", path.display()));
            for failure in check(&case, &properties).failures {
                let signature = search::signature(&case, &failure);
                match search::known_as(&known, &signature) {
                    Some((held, _)) => drop(seen.insert(held.to_owned())),
                    None => trouble.push(format!(
                        "{}: {signature}\n    {}",
                        path.display(),
                        failure.detail
                    )),
                }
            }
        }
        for (signature, bead) in known
            .iter()
            .filter(|(signature, _)| !seen.contains(signature.as_str()))
        {
            println!(
                "no case shows this any more; when {bead} is closed, take the line out of known.tsv: {signature}"
            );
        }
        assert!(trouble.is_empty(), "\n{}", trouble.join("\n"));
    }
}
