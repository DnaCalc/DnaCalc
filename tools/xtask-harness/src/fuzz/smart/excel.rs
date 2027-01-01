//! Asking Excel and our own code the same sheet, and what counts as a difference.

use crate::fuzz::known::{WeekStart, week_start};
use super::case::{BAND, Case};
use crate::cell_ask::{case as single_case, other_settings, provenance};
use crate::cell_context::{evaluate_probes, on_a_deep_stack, recorded_clock, recorded_locale, spill_unread};
use crate::cell_service::{Failure, PROBES, Question, Reading, ask, ask_sheet};
use calc_verdict::{Severity, WitnessInvocation};
use serde_json::{Map, Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use touchstone_client::Client;

/// The cases one sheet takes.
pub const MOST: usize = 128;
/// How long a sheet may wait for its turn behind other people's work.
const WAIT: Duration = Duration::from_secs(1800);

/// The cells and formulas of many cases on one sheet, each case in rows of its own. A case that cannot be
/// laid out gives a formula with an error of its own.
///
/// One formula more stands below the last case. An answer of more rows than a case has meets the next formula and
/// is `#SPILL!`; without that one the last case alone would show such an answer, and a case asked again at another
/// place would seem to have changed.
fn sheet(cases: &[Case]) -> (Map<String, Value>, Vec<(String, String)>) {
    let mut cells = Map::new();
    let formulas = cases.iter().enumerate().map(|(i, case)| {
        let top = i * BAND + 1;
        let at = format!("A{top}");
        // A range of options can behave differently across sheets. Keep a
        // summary beside its inputs, as when it is asked alone. Its SUM is
        // one cell, so the probe can read it without losing a spill.
        let formula = if case.has_total() {
            let total = case.place("", top, &mut cells).unwrap_or_else(|_| "=NA()".to_owned());
            cells.insert(at.clone(), total.into());
            format!("=D!{at}")
        } else {
            case.place("D!", top, &mut cells).unwrap_or_else(|_| "=NA()".to_owned())
        };
        (at, formula)
    });
    let mut formulas: Vec<_> = formulas.collect();
    formulas.push((format!("A{}", cases.len() * BAND + 1), "=0".to_owned()));
    (cells, formulas)
}

fn fault(why: String) -> Value {
    json!({"value": format!("fault:{why}"), "spill": null})
}

fn guarded(work: impl FnOnce() -> Result<Vec<Value>, String> + Send) -> Result<Vec<Value>, String> {
    on_a_deep_stack(|| catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err("PANIC".to_owned())))
}

/// Our answers to `cases` on one sheet, as [`ask_sheet`] has Excel answer them. When our code gives up on the
/// sheet, each case is asked alone to find the one that did it.
pub fn ours(cases: &[Case], settings: &Value) -> Vec<Value> {
    // A WEEKNUM that takes the week start of the one before it finds none on a sheet of its like.
    if cases.len() > 1 && cases.iter().any(|case| week_start(&case.function, &case.args) == WeekStart::Takes) {
        return cases.iter().flat_map(|case| ours(std::slice::from_ref(case), settings)).collect();
    }
    let set = json!({ "capture_provenance": settings });
    let (locale, clock) = (recorded_locale(&set), recorded_clock(&set));
    let book = |cases: &[Case]| {
        let (cells, formulas) = sheet(cases);
        let probes: Vec<Value> = formulas
            .iter()
            .map(|(at, formula)| json!({"at": format!("{PROBES}!{at}"), "formula": formula}))
            .collect();
        json!({"sheets": [{"name": "D", "cells": cells}, {"name": PROBES, "cells": {}}], "names": {}, "probes": probes,
            "processor": settings["processor"], "excel_build": settings["excel_build"]})
    };
    match guarded(|| evaluate_probes(&book(cases), locale.clone(), clock)) {
        Ok(mut answers) => {
            answers.truncate(cases.len());
            answers
        }
        Err(why) if cases.len() == 1 => vec![fault(why)],
        Err(_) => cases.iter().flat_map(|case| ours(std::slice::from_ref(case), settings)).collect(),
    }
}

/// Our answer to a case alone, as [`Excel::alone`] has Excel answer it.
pub fn ours_alone(cells: &Map<String, Value>, formula: &str, settings: &Value) -> Value {
    let set = json!({ "capture_provenance": settings });
    let (locale, clock) = (recorded_locale(&set), recorded_clock(&set));
    let mut case = single_case(cells, formula);
    case["excel_build"] = settings["excel_build"].clone();
    let answer = guarded(|| crate::cell_context::evaluate(&case, locale, clock).map(|answer| vec![answer]));
    answer.map_or_else(fault, |mut answers| answers.remove(0))
}

/// How two answers to one question compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    Same,
    /// The last four steps of a number at most.
    LastBits,
    /// The numbers agree to about 12 digits.
    Close,
    Wrong,
    /// Our code gave no answer at all.
    Fault,
}

fn compare(excel: &str, ours: &str) -> Verdict {
    if ours.starts_with("fault:") {
        return Verdict::Fault;
    }
    match crate::fuzz::cluster::judge_pair(excel, ours).0 {
        Severity::Exact => Verdict::Same,
        Severity::LastBit => Verdict::LastBits,
        Severity::Numeric => Verdict::Close,
        _ => Verdict::Wrong,
    }
}

/// The worst difference between two answers, every cell of a spill included.
pub fn judge(excel: &Value, ours: &Value) -> Verdict {
    let text = |value: &Value| value.as_str().unwrap_or("fault:no value").to_owned();
    let first = compare(&text(&excel["value"]), &text(&ours["value"]));
    let cells = |answer: &Value| -> Option<Vec<Vec<String>>> {
        let rows = answer["spill"].as_array()?;
        Some(rows.iter().map(|row| row.as_array().into_iter().flatten().map(text).collect()).collect())
    };
    match (cells(excel), cells(ours)) {
        (None, None) => first,
        (Some(a), Some(b)) if a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.len() == b.len()) => {
            let pairs = a.iter().flatten().zip(b.iter().flatten());
            pairs.map(|(a, b)| compare(a, b)).fold(first, Verdict::max)
        }
        _ => first.max(Verdict::Wrong),
    }
}

/// What gives Excel's answers: the shared service, or a stand-in in tests.
pub trait Excel {
    /// Excel's answers to at most [`MOST`] cases on one sheet; for a case it could not read, why.
    fn sheet(&mut self, cases: &[Case]) -> Result<Vec<Result<Value, String>>, Failure>;
    /// The case in a workbook of its own.
    fn alone(&mut self, cells: &Map<String, Value>, formula: &str) -> Result<Reading, Failure>;
    /// The settings its answers come with, as an answered set records them.
    fn settings(&self) -> &Value;
    /// Whether an easy question is answered at once. If not, the machine is under load and no question is to blame.
    fn quick(&mut self) -> bool;
    /// How often a question, of `function` if one is given, kept Excel busy past its deadline or ended it in the last
    /// hour, earlier runs included.
    fn misses(&self, function: Option<&str>) -> usize;
    /// Whether the hour has room for `more` misses with questions of `function`.
    fn room(&self, function: &str, more: usize) -> bool {
        self.misses(Some(function)) + more <= super::MISSES && self.misses(None) + more <= super::ALL_MISSES
    }
    /// The seconds of Excel's time used so far.
    fn spent(&self) -> f64;
}

pub struct Live {
    client: Client,
    /// The settings of the first answer. Answers of an Excel with others are left aside ([`other_settings`]).
    settings: Value,
    /// While one of these files is there, nothing is asked.
    holds: Vec<PathBuf>,
    spent: f64,
    misses: Misses,
}

/// When questions kept Excel busy or ended it, in seconds since 1970, and of which function they were, one a line of
/// a file that the next run reads: the service counts them for an hour, whoever asks.
pub struct Misses(pub PathBuf);

impl Misses {
    fn now() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
    }

    fn add(&self, function: &str) {
        use std::io::Write;
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&self.0);
        if let Err(why) = file.and_then(|mut file| writeln!(file, "{} {function}", Self::now())) {
            eprintln!("{}: {why}", self.0.display());
        }
    }

    fn last_hour(&self, function: Option<&str>) -> usize {
        let text = std::fs::read_to_string(&self.0).unwrap_or_default();
        let lines = text.lines().map(|line| line.split_once(' ').unwrap_or((line, "")));
        let recent = lines.filter(|(at, _)| at.parse::<u64>().is_ok_and(|at| at + 3600 > Self::now()));
        recent.filter(|(_, of)| function.is_none_or(|function| function == *of)).count()
    }
}

impl Live {
    /// Asks Excel its clock, which a service in order answers within a minute, and refuses an Excel of another
    /// culture than `culture`. On a busy machine it tries three times, `pause` apart.
    pub fn new(client: Client, culture: &str, holds: Vec<PathBuf>, misses: Misses, pause: Duration) -> Result<Self, String> {
        let mut tries = 0;
        let reading = loop {
            let formula = unlike("NOW()");
            let why = match ask(&client, &[Question { cells: &Map::new(), formula: &formula }], Duration::from_secs(60)).remove(0) {
                Ok(reading) => break reading,
                Err(why) => why,
            };
            tries += 1;
            if tries == 3 || matches!(why, Failure::Busy(_)) {
                return Err(why.to_string());
            }
            println!("Excel does not give its clock ({why}); asked again in {} s", pause.as_secs());
            std::thread::sleep(pause);
        };
        let clock = reading.answer["value"].as_str().and_then(|form| form.strip_prefix("0x"));
        let settings = provenance(&reading.environment, clock.ok_or("NOW() is not a number")?);
        let given = &settings["calculation_settings"]["user_culture"];
        if given != culture {
            return Err(format!("Excel answers with the culture {given}, not {culture}; see --culture"));
        }
        Ok(Self { client, settings, holds, spent: 0.0, misses })
    }

    /// What went wrong with a question of `function` that took `took`; a missed deadline is counted.
    fn failed(&self, function: &str, why: Failure, took: Duration) -> Failure {
        let why = barred(why, took);
        if matches!(why, Failure::Deadline(_) | Failure::ExcelEnded(_)) {
            self.misses.add(function);
        }
        why
    }

    fn held(&self) -> Result<(), Failure> {
        match self.holds.iter().find(|file| file.exists()) {
            Some(file) => Err(Failure::Busy(format!("{} is there", file.display()))),
            None => Ok(()),
        }
    }
}

/// `term` in a formula no one has asked before: the service bars a question for an hour once it has missed the
/// deadline. The time sets it apart from those of other runs, the number from another of the same millisecond.
fn unlike(term: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    format!("={term}+0*{}+0*{}", since.as_millis(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// A deadline missed at once is an earlier one: the service bars the question for an hour. That says nothing
/// about how long it takes Excel now, and is no trouble of the service.
fn barred(why: Failure, took: Duration) -> Failure {
    match why {
        Failure::Deadline(why) if took < Duration::from_secs(3) => Failure::Refused(format!("barred for now: {why}")),
        why => why,
    }
}

impl Excel for Live {
    fn sheet(&mut self, cases: &[Case]) -> Result<Vec<Result<Value, String>>, Failure> {
        self.held()?;
        let (cells, formulas) = sheet(cases);
        let started = Instant::now();
        let reply = ask_sheet(&self.client, &cells, &formulas, WAIT);
        self.spent += started.elapsed().as_secs_f64();
        let function = cases.first().map_or("", |case| &case.function);
        let (answers, environment) = reply.map_err(|why| self.failed(function, why, started.elapsed()))?;
        if other_settings(&environment, &self.settings).is_some() {
            return Ok(vec![Err("an Excel with other settings answered".to_owned()); cases.len()]);
        }
        let readable = |answer: Value| {
            if spill_unread(&answer) { Err("a spill was not read back".to_owned()) } else { Ok(answer) }
        };
        Ok(answers.into_iter().take(cases.len()).map(|answer| answer.and_then(readable)).collect())
    }

    fn alone(&mut self, cells: &Map<String, Value>, formula: &str) -> Result<Reading, Failure> {
        self.held()?;
        let started = Instant::now();
        let reading = ask(&self.client, &[Question { cells, formula }], WAIT).remove(0);
        self.spent += started.elapsed().as_secs_f64();
        let function = formula.trim_start_matches('=').split_once('(').map_or("", |(name, _)| name);
        let reading = reading.map_err(|why| self.failed(function, why, started.elapsed()))?;
        match other_settings(&reading.environment, &self.settings) {
            Some(other) => Err(other),
            None => Ok(reading),
        }
    }

    fn quick(&mut self) -> bool {
        let started = Instant::now();
        self.alone(&Map::new(), &unlike("1")).is_ok() && started.elapsed() < Duration::from_secs(5)
    }

    fn misses(&self, function: Option<&str>) -> usize {
        self.misses.last_hour(function)
    }

    fn settings(&self) -> &Value {
        &self.settings
    }

    fn spent(&self) -> f64 {
        self.spent
    }
}

/// The settings of the PC's Excel, for runs without it: South African English, a point and a
/// no-break space.
pub fn usual_settings() -> Value {
    json!({"calculation_settings": {"user_culture": "en-ZA", "international_decimal_separator": ".",
        "international_thousands_separator": "\u{a0}", "calculation_clock": format!("{:016x}", 46_378.25_f64.to_bits()),
        "calculation_clock_after": format!("{:016x}", 46_378.25_f64.to_bits())}, "excel_build": ""})
}

/// The settings as the direct route takes them.
pub fn invocation(settings: &Value) -> WitnessInvocation {
    let text = |key: &str| settings["calculation_settings"][key].as_str().map(str::to_owned);
    WitnessInvocation {
        decimal_separator: text("international_decimal_separator"),
        thousands_separator: text("international_thousands_separator"),
        locale: text("user_culture"),
        calculation_clock: text("calculation_clock"),
        ..crate::fuzz::steer::touchstone_bulk_context()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::rng::hex_f64;

    fn case(function: &str, args: Vec<Value>) -> Case {
        Case { function: function.to_owned(), args, typed: 0, edge: false }
    }

    /// An answer of 71 rows was `#SPILL!` between other cases and an array as the last case of a sheet, so the search
    /// reported a kept answer as changed (2026-12-28).
    #[test]
    fn an_answer_of_too_many_rows_is_the_same_at_every_place_on_a_sheet() {
        let rows: Vec<Vec<Value>> = (0..=BAND).map(|i| vec![hex_f64(i as f64)]).collect();
        let (tall, short) = (case("VSTACK", vec![json!({"range": rows})]), case("SUM", vec![hex_f64(1.0)]));
        let settings = usual_settings();
        for (cases, at) in [(vec![tall.clone(), short.clone()], 0), (vec![short, tall.clone()], 1), (vec![tall], 0)] {
            let answers = ours(&cases, &settings);
            assert_eq!(answers.len(), cases.len());
            assert_eq!(answers[at]["value"], "error:Spill");
        }
    }

    #[test]
    fn many_cases_on_one_sheet_answer_as_each_does_alone() {
        let settings = usual_settings();
        let column = json!({"range": [[hex_f64(3.0)], [null], [hex_f64(4.5)], ["a"]]});
        let mut cases = vec![
            case("SUM", vec![column.clone(), hex_f64(1.0)]),
            case("SORT", vec![column.clone()]),
            case("COUNTIF", vec![column, json!(">3")]),
            case("SQRT", vec![hex_f64(-1.0)]),
            case("TEXT", vec![hex_f64(1234.5), json!("# ##0.00")]),
        ];
        cases[3].typed = 1;
        let together = ours(&cases, &settings);
        assert_eq!(together[0]["value"], hex_f64(8.5));
        assert_eq!(together[1]["spill"].as_array().map(Vec::len), Some(4));
        assert_eq!(together[3]["value"], "error:Num");
        assert_eq!(together[4]["value"], "text:1 234.50");
        for (case, answer) in cases.iter().zip(&together) {
            let (cells, formula) = case.alone().unwrap();
            assert_eq!(ours_alone(&cells, &formula, &settings), *answer, "{formula}");
        }
    }

    #[test]
    fn weeknums_of_unusual_types_answer_on_a_sheet_of_their_own() {
        // Excel 16.0.20625, the function fuzzer's run of 23 December 2026: 94 of them are #NUM!, asked in any order.
        let cases = [0.0, 22.0, -1.0].map(|kind| case("WEEKNUM", vec![hex_f64(45_000.0), hex_f64(kind)]));
        assert!(ours(&cases, &usual_settings()).iter().all(|answer| answer["value"] == "error:Num"));
    }

    #[test]
    fn a_missed_deadline_counts_for_an_hour() {
        let misses = Misses(std::env::temp_dir().join(format!("smart-fuzz-misses-{}", std::process::id())));
        std::fs::write(&misses.0, format!("{} SUM\n{}\n", Misses::now() - 3700, Misses::now() - 3000)).unwrap();
        misses.add("SUM");
        assert_eq!((misses.last_hour(None), misses.last_hour(Some("SUM")), misses.last_hour(Some("MAX"))), (2, 1, 0));
        std::fs::remove_file(&misses.0).unwrap();
    }

    #[test]
    fn a_deadline_missed_at_once_is_a_barred_question() {
        let missed = || Failure::Deadline("excel-deadline".to_owned());
        assert!(matches!(barred(missed(), Duration::from_millis(40)), Failure::Refused(_)));
        assert_eq!(barred(missed(), Duration::from_secs(20)), missed());
        assert_eq!(barred(Failure::Timeout, Duration::ZERO), Failure::Timeout);
    }

    #[test]
    fn a_missed_clock_is_asked_again_as_another_question() {
        use crate::cell_service::pretend::{Does, service};
        let service = service(vec![Does::PastDeadline, Does::Number(46_378.25)], |_| 0.0);
        let live = Live::new(service.client, "en-ZA", Vec::new(), Misses(PathBuf::from("/dev/null")), Duration::ZERO);
        assert!(live.is_ok(), "{:?}", live.err());
        let asked = service.asked.lock().unwrap();
        assert!(asked.len() == 2 && asked[0] != asked[1], "{asked:?}");
    }

    #[test]
    fn questions_of_one_millisecond_are_unlike() {
        let asked: std::collections::HashSet<String> = (0..1000).map(|_| unlike("1")).collect();
        assert_eq!(asked.len(), 1000);
    }

    #[test]
    fn the_worst_cell_of_a_spill_decides() {
        let one = |x: f64| hex_f64(x).as_str().unwrap().to_owned();
        let spilled = |x: f64| json!({"value": one(1.0), "spill": [[one(1.0)], [one(x)]]});
        assert_eq!(judge(&spilled(2.0), &spilled(2.0)), Verdict::Same);
        assert_eq!(judge(&spilled(2.0), &spilled(2.0_f64.next_up())), Verdict::LastBits);
        assert_eq!(judge(&spilled(2.0), &spilled(3.0)), Verdict::Wrong);
        assert_eq!(judge(&spilled(2.0), &json!({"value": one(1.0), "spill": null})), Verdict::Wrong);
        assert_eq!(judge(&spilled(2.0), &fault("PANIC".to_owned())), Verdict::Fault);
    }
}
