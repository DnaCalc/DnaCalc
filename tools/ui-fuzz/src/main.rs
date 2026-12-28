//! `cargo xtask ui-fuzz`: random things a person does in a view, sent to the workbook host as messages, and the
//! rules every view keeps checked after each (docs/design/front-end/UI_RULES.md). No page and no Excel is needed.

#[cfg(target_arch = "wasm32")]
compile_error!("ui-fuzz is native-only: it reads and writes files");

mod make;
mod rules;
mod state;

use make::Step;
use rules::{Broken, Outcome};
use serde_json::{Value, json};
use smart_fuzz::choices::{ChoiceCuts, Choices};
use smart_fuzz::rng::Rng;
use smart_fuzz::shrink::{Reduce, minimize, runs};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str =
    "usage: ui-fuzz run [--seconds <S>] [--seed <N>] [--out <dir>] | check <case.json>...";
/// Broken rules that have a bead: the start of the signature, a tab, the bead. The repair takes the line out.
const KNOWN: &str = include_str!("../known.tsv");
const LONGEST: usize = 14;

/// Runs `body`; a panic is a broken rule too.
fn guarded(body: impl FnOnce() -> Outcome) -> Outcome {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|why| {
        let text = why
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| why.downcast_ref::<&str>().map(|text| (*text).to_owned()));
        let broken = Broken {
            rule: "the host does not stop",
            detail: text.unwrap_or_default(),
        };
        Outcome {
            broken: Some(broken),
            ..Outcome::default()
        }
    })
}

/// Cuts steps out of a case, then single changes out of its edits.
struct StepCuts;

impl Reduce for StepCuts {
    type Case = Vec<Step>;
    /// The step whose changes are cut, or `None` for whole steps; then the first one and how many.
    type Cut = (Option<usize>, usize, usize);

    fn cuts(&self, case: &Vec<Step>) -> Vec<Self::Cut> {
        let whole = runs(case.len()).map(|(first, count)| (None, first, count));
        let single = case.iter().enumerate().flat_map(|(at, step)| {
            let changes = match step {
                Step::Commit(changes)
                | Step::CommitLate { changes, .. }
                | Step::Preview(changes) => changes.len(),
                _ => 0,
            };
            (0..if changes > 1 { changes } else { 0 }).map(move |first| (Some(at), first, 1))
        });
        whole.chain(single).collect()
    }

    fn apply(&self, case: &Vec<Step>, &(step, first, count): &Self::Cut) -> Option<Vec<Step>> {
        let mut case = case.clone();
        match step {
            None => drop(case.drain(first..first + count)),
            Some(at) => match &mut case[at] {
                Step::Commit(changes)
                | Step::CommitLate { changes, .. }
                | Step::Preview(changes) => {
                    changes.remove(first);
                }
                _ => return None,
            },
        }
        Some(case)
    }

    fn name(&self, case: &Vec<Step>) -> u64 {
        smart_fuzz::hash64(json!(case).to_string().as_bytes())
    }
}

/// What tells one fault from another: the rule, the place without its numbers, and the kind of the last step.
fn signature(outcome: &Outcome) -> Option<String> {
    let broken = outcome.broken.as_ref()?;
    let place = broken.detail.split(": ").next().unwrap_or_default();
    let place: String = place
        .chars()
        .filter(|c| !c.is_ascii_digit())
        .take(80)
        .collect();
    let last = outcome
        .steps
        .last()
        .map(|step| json!(step))
        .unwrap_or_default();
    Some(format!("{} | {place} | {}", broken.rule, kind(&last)))
}

/// The names of the choices in a step's JSON: `Commit Model Enter`.
fn kind(step: &Value) -> String {
    let mut names = Vec::new();
    let mut at = step;
    loop {
        match at {
            Value::String(name) => names.push(name.clone()),
            Value::Array(items) if items.len() == 1 => {
                at = &items[0];
                continue;
            }
            Value::Object(fields) if fields.len() == 1 => {
                let (name, inner) = fields.iter().next().expect("one field");
                names.push(name.clone());
                at = inner;
                continue;
            }
            _ => {}
        }
        return names.join(" ");
    }
}

fn known(signature: &str) -> Option<&'static str> {
    let mut lines = KNOWN
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'));
    lines
        .find(|(start, _)| signature.starts_with(start))
        .map(|(_, bead)| bead)
}

fn run(seconds: u64, seed: u64, out: &Path) -> Result<bool, String> {
    let findings = out.join("findings");
    std::fs::create_dir_all(&findings).map_err(|why| format!("{}: {why}", findings.display()))?;
    let (began, mut rng) = (Instant::now(), Rng::tagged(seed, "ui"));
    let (mut cases, mut steps, mut accepted) = (0u64, 0usize, 0usize);
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    let mut beads: BTreeMap<&str, u64> = BTreeMap::new();
    let mut refusals: BTreeMap<String, u64> = BTreeMap::new();
    while began.elapsed() < Duration::from_secs(seconds) {
        let mut choices = Choices::random(Rng::from_seed(rng.next_u64()));
        let outcome = guarded(|| rules::make_and_run(&mut choices, LONGEST));
        cases += 1;
        steps += outcome.steps.len();
        accepted += outcome.accepted;
        for refusal in &outcome.refused {
            *refusals
                .entry(refusal.chars().take(90).collect())
                .or_default() += 1;
        }
        let Some(name) = signature(&outcome) else {
            continue;
        };
        if let Some(bead) = known(&name) {
            *beads.entry(bead).or_default() += 1;
            continue;
        }
        let times = seen.entry(name).or_default();
        *times += 1;
        if *times > 1 {
            continue;
        }
        let rule = outcome.broken.as_ref().map(|broken| broken.rule);
        let again = |given: &Vec<u64>| {
            guarded(|| rules::make_and_run(&mut Choices::replay(given.clone()), LONGEST))
        };
        let small = minimize(ChoiceCuts, choices.into_drawn(), 300, |given| {
            again(given).broken.map(|broken| broken.rule) == rule
        });
        let steps = again(&small).steps;
        let steps = minimize(StepCuts, steps, 300, |steps| {
            guarded(|| rules::run(steps))
                .broken
                .map(|broken| broken.rule)
                == rule
        });
        let outcome = guarded(|| rules::run(&steps));
        let (Some(name), Some(broken)) = (signature(&outcome), &outcome.broken) else {
            continue;
        };
        let file = findings.join(format!("{:016x}.json", smart_fuzz::hash64(name.as_bytes())));
        if file.exists() {
            continue;
        }
        println!("{name}\n  {}\n  {}", broken.detail, file.display());
        let case = json!({"rule": broken.rule, "detail": broken.detail, "signature": name, "seed": seed, "steps": outcome.steps});
        let text = serde_json::to_string_pretty(&case).map_err(|why| why.to_string())?;
        std::fs::write(&file, text + "\n").map_err(|why| format!("{}: {why}", file.display()))?;
    }
    println!(
        "{cases} cases, {steps} steps, {accepted} accepted edits, {} new faults, known: {beads:?}",
        seen.len()
    );
    let report = json!({"cases": cases, "steps": steps, "accepted": accepted, "new": seen, "known": beads, "refusals": refusals});
    std::fs::write(out.join("report.json"), report.to_string()).map_err(|why| why.to_string())?;
    Ok(seen.is_empty())
}

fn check(files: &[String]) -> Result<bool, String> {
    let mut holds = true;
    for file in files {
        let text = std::fs::read_to_string(file).map_err(|why| format!("{file}: {why}"))?;
        let case: Value = serde_json::from_str(&text).map_err(|why| format!("{file}: {why}"))?;
        let steps: Vec<Step> = serde_json::from_value(case["steps"].clone())
            .map_err(|why| format!("{file}: {why}"))?;
        match guarded(|| rules::run(&steps)).broken {
            Some(broken) => {
                holds = false;
                println!("{file}: {}: {}", broken.rule, broken.detail);
            }
            None => println!("{file}: holds"),
        }
    }
    Ok(holds)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.split_first() {
        Some((verb, files)) if verb == "check" && !files.is_empty() => check(files),
        Some((verb, rest)) if verb == "run" => {
            let (mut seconds, mut seed, mut out) = (60, 1, PathBuf::from("target/ui-fuzz"));
            let mut fault = None;
            for pair in rest.chunks(2) {
                match pair {
                    [name, value] if name == "--seconds" => seconds = value.parse().unwrap_or(60),
                    [name, value] if name == "--seed" => seed = value.parse().unwrap_or(1),
                    [name, value] if name == "--out" => out = value.into(),
                    _ => fault = Some(USAGE.to_owned()),
                }
            }
            fault.map_or_else(|| run(seconds, seed, &out), Err)
        }
        _ => Err(USAGE.to_owned()),
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}
