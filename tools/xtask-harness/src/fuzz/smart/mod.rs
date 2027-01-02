//! `cargo xtask fuzz smart`: the one fuzzer of CalcFunc's functions (docs/design/function-fuzzer.md).
//!
//! | Part | What it does |
//! |---|---|
//! | [`cover`] | Which places in our code a call reached |
//! | [`ordinary`], [`make`] | The ways to make a case |
//! | [`traits`] | What makes a function hard, and what is new for it because of that |
//! | [`explore`] | Runs thousands of cases on our side and picks those worth asking |
//! | [`excel`] | Asks Excel and us the same sheet and compares |
//! | [`mac`] | The same of the Excel on a Mac |
//! | [`shrink`] | A failing case made simple |
//! | [`visit`] | One function from first look to recorded findings |
//! | [`queue`] | Which function is next |
//! | [`same`] | The same questions on two machines, without Excel |
//! | [`store`] | What stays between runs |

mod blocks;
mod case;
pub(crate) use case::Case;
mod excel;
pub use excel::ours_alone;
mod explore;
mod fitting;
mod mac;
mod make;
mod ordinary;
mod queue;
mod same;
mod shrink;
mod stand_in;
pub mod store;
pub(crate) mod table;
mod traits;
mod visit;

use super::domain::DomainSpec;
use crate::cell_service::Failure;
use make::{Maker, Taught};
use smart_fuzz::{Arms, cover};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};
use store::{Record, Store};
use visit::{Limits, Setting, Stop};

const USAGE: &str = "\
cargo xtask fuzz smart run [--minutes N] [--excel-seconds N] [--folder F] [--endpoint E] [--culture en-ZA] [--reserved FILE] [--seed N] [FUNCTION...]
cargo xtask fuzz smart explore [--looks N] [--seed N] [FUNCTION...]    our side alone: what would be asked
cargo xtask fuzz smart run --against PROGRAM --folder F [--seed N] FUNCTION...    another build answers for Excel
cargo xtask fuzz smart run --excel-for-mac --folder F [--minutes N] [--culture en-US] [FUNCTION...]    the Excel of this Mac answers; quit it first
cargo xtask fuzz smart region --culture de-DE --out SET [--seed N] [FUNCTION...]    questions for an Excel started under another region
cargo xtask fuzz smart questions --out QUESTIONS [--looks N] [--seed N] [FUNCTION...]    questions to compare two machines with
cargo xtask fuzz smart answer < QUESTIONS > ANSWERS    our answers to them on this machine, without Excel
cargo xtask fuzz smart same QUESTIONS ANSWERS ANSWERS    where two machines answered otherwise
cargo xtask fuzz smart recheck [--folder F]    judges the findings again with today's code
cargo xtask fuzz smart keep [--folder F] [FUNCTION...]    makes the findings permanent tests, and writes fuzz-status.tsv
cargo xtask fuzz smart status [--folder F]
F is ~/function-fuzzer unless given; nothing is asked while a file PAUSE is in it, or while the --reserved file is there
(~/codex-runs/EXCEL-RESERVED unless given)";

/// After this many missed deadlines of one function within an hour it is not asked until one of them is older than
/// that: at six the service refuses it to everyone. A hang that is found takes four.
const MISSES: usize = 4;

/// After this many missed deadlines of all functions within an hour nothing is asked: each costs the service an Excel,
/// and it starts at most nine anew in an hour.
const ALL_MISSES: usize = 6;

/// How long a run waits when the service has trouble.
const PAUSE: Duration = Duration::from_secs(180);

struct Options {
    minutes: f64,
    excel_seconds: f64,
    folder: PathBuf,
    endpoint: Option<PathBuf>,
    seed: Option<u64>,
    /// A file that is there while Excel is kept for others.
    reserved: Option<PathBuf>,
    /// The harness of another build, which answers in Excel's place.
    against: Option<PathBuf>,
    /// Whether the Excel of this Mac answers.
    for_mac: bool,
    /// The culture Excel has to answer with.
    culture: String,
    looks: usize,
    /// Where `region` writes its questions.
    out: Option<PathBuf>,
    functions: Vec<String>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map_or_else(PathBuf::new, PathBuf::from);
    let mut out = Options {
        minutes: 60.0,
        excel_seconds: 1200.0,
        folder: home.join("function-fuzzer"),
        endpoint: None,
        seed: None,
        reserved: Some(home.join("codex-runs/EXCEL-RESERVED")),
        against: None,
        for_mac: false,
        culture: String::new(),
        looks: 20_000,
        out: None,
        functions: Vec::new(),
    };
    let mut args = args.iter();
    let usual = out.folder.clone();
    while let Some(arg) = args.next() {
        if !arg.starts_with("--") {
            out.functions.push(arg.to_uppercase());
            continue;
        }
        if arg == "--excel-for-mac" {
            out.for_mac = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
        let number = || value.parse::<f64>().map_err(|_| format!("{arg} {value}: a number is needed"));
        match arg.as_str() {
            "--minutes" => out.minutes = number()?,
            "--excel-seconds" => out.excel_seconds = number()?,
            "--looks" => out.looks = number()? as usize,
            "--seed" => out.seed = Some(number()? as u64),
            "--folder" => out.folder = value.into(),
            "--culture" => out.culture.clone_from(value),
            "--out" => out.out = Some(value.into()),
            "--against" => out.against = Some(value.into()),
            "--reserved" => out.reserved = Some(value.into()),
            "--endpoint" => out.endpoint = Some(value.into()),
            _ => return Err(format!("unknown option {arg}\n{USAGE}")),
        }
    }
    if (out.against.is_some() || out.for_mac) && out.folder == usual {
        return Err("--against and --excel-for-mac need a --folder of its own: the answers are not those of Excel for Windows".to_owned());
    }
    if out.culture.is_empty() {
        out.culture = if out.for_mac { mac::region() } else { "en-ZA".to_owned() };
    }
    Ok(out)
}

/// The functions that can be asked on a plain sheet and answer the same each time.
fn functions(hints: &super::hints::HintBank) -> Vec<String> {
    let all = super::spec_gen::all_catalogue_call_functions();
    all.into_iter()
        .filter(|function| {
            super::known::skip_reason(function).is_none()
                && !crate::cell_ask::OUTSIDE.contains(&function.as_str())
                && DomainSpec::for_function_with_hints(function, hints)
                    .is_ok_and(|spec| spec.merged.sweep_static_skip_reason().is_none())
        })
        .collect()
}

/// The arguments of the findings so far, by what each means.
fn taught(records: &[Record], hints: &super::hints::HintBank) -> Taught {
    let mut out: Taught = BTreeMap::new();
    for record in records {
        let Ok(spec) = DomainSpec::for_function_with_hints(&record.function, hints) else { continue };
        for (value, arg) in record.call.args.iter().zip(&spec.merged.args) {
            let known = out.entry(arg.semantic_tag.to_owned()).or_default();
            if !known.contains(value) {
                known.push(value.clone());
            }
        }
    }
    out
}

fn engine(root: &Path) -> String {
    let out = std::process::Command::new("git").args(["rev-parse", "--short=12", "HEAD"]).current_dir(root).output();
    out.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned()).unwrap_or_default()
}

fn source(root: &Path, file: &str) -> String {
    if file.len() > 1 { std::fs::read_to_string(root.join(file)).unwrap_or_default() } else { String::new() }
}

fn a_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |time| time.as_secs())
}

fn explore(root: &Path, options: &Options) -> Result<(), String> {
    let hints = super::hints::load_default_hints()?;
    let known = queue::read_order(root)?;
    let designed = make::designed(root)?;
    let context = excel::invocation(&excel::usual_settings());
    let taught = Taught::new();
    println!("{} places are counted", cover::places());
    let all = options.functions.is_empty();
    let functions = if all { functions(&hints) } else { options.functions.clone() };
    for function in &functions {
        let spec = DomainSpec::for_function_with_hints(function, &hints)?;
        let source = source(root, known.get(function).map_or("", |k| &k.source));
        let maker = Maker { spec: &spec, designed: &designed, constants: make::constants(&source), taught: &taught };
        let constants = maker.constants.len();
        let mut explorer = explore::Explorer::new(maker, &context, options.seed.unwrap_or(1));
        let (mut arms, started) = (Arms::default(), Instant::now());
        let mut steps = Vec::new();
        for _ in 0..5 {
            explorer.explore(options.looks / 5, &mut arms);
            steps.push(explorer.behaviours().1);
        }
        let seconds = started.elapsed().as_secs_f64();
        println!(
            "{function} [{}]: {:.0} calls a second, behaviours seen after each fifth {steps:?}, {constants} constants, {} faults",
            explorer.traits.names().join(", "),
            options.looks as f64 / seconds,
            explorer.faults.len()
        );
        let chosen = explorer.choose(excel::MOST);
        let started = Instant::now();
        let cases: Vec<Case> = chosen.iter().map(|c| c.case.clone()).collect();
        let answers = excel::ours(&cases, &excel::usual_settings());
        println!("  a sheet of {} takes us {:.2} s", cases.len(), started.elapsed().as_secs_f64());
        for (candidate, answer) in chosen.iter().zip(answers).step_by((cases.len() / 12).max(1)) {
            if all {
                break;
            }
            let text: String = candidate.case.shown().chars().take(150).collect();
            println!("  {:>4} {:<28} {text} -> {}", candidate.new, candidate.arm, crate::cell_ask::shown(&answer));
        }
        if let Some(slow) = explorer.slowest.as_ref().filter(|slow| slow.seconds > 0.1) {
            println!("  slowest {:.2} s: {}", slow.seconds, slow.case.shown().chars().take(150).collect::<String>());
        }
        for (candidate, answer) in explorer.faults.iter().take(5) {
            let text: String = candidate.case.shown().chars().take(150).collect();
            println!("  fault {answer}: {text}");
        }
    }
    Ok(())
}

/// Hands `take` the cases worth asking of each function, in [`excel::MOST`] at most.
fn chosen(root: &Path, options: &Options, mut take: impl FnMut(&str, Vec<Case>) -> Result<(), String>) -> Result<(), String> {
    let (hints, known, designed) = (super::hints::load_default_hints()?, queue::read_order(root)?, make::designed(root)?);
    let (context, taught) = (excel::invocation(&excel::usual_settings()), Taught::new());
    let all = if options.functions.is_empty() { functions(&hints) } else { options.functions.clone() };
    for function in &all {
        let spec = DomainSpec::for_function_with_hints(function, &hints)?;
        let source = source(root, known.get(function).map_or("", |k| &k.source));
        let maker = Maker { spec: &spec, designed: &designed, constants: make::constants(&source), taught: &taught };
        let mut explorer = explore::Explorer::new(maker, &context, options.seed.unwrap_or(1));
        explorer.explore(options.looks / 5, &mut Arms::default());
        take(function, explorer.choose(excel::MOST).into_iter().map(|c| c.case).collect())?;
    }
    Ok(())
}

/// The questions one function gets in a set for another region.
const REGIONAL: usize = 48;

/// Writes questions for the functions whose answers follow the region, as a cell-context set. The service's Excel has
/// the PC's own region, so an Excel started under the other one is asked (docs/research/locale-regions-2026-12-23).
fn region(root: &Path, options: &Options) -> Result<(), String> {
    let out = options.out.as_ref().ok_or(USAGE)?;
    let settings = traits::settings_of(&options.culture).ok_or_else(|| format!("{}: not one of the regions in traits.rs", options.culture))?;
    let (hints, known, designed) = (super::hints::load_default_hints()?, queue::read_order(root)?, make::designed(root)?);
    let (context, taught) = (excel::invocation(&settings), Taught::new());
    let (mut layouts, mut cases) = (serde_json::Map::new(), Vec::new());
    let all = if options.functions.is_empty() { functions(&hints) } else { options.functions.clone() };
    for function in &all {
        let spec = DomainSpec::for_function_with_hints(function, &hints)?;
        if !traits::follows_the_region(&spec.merged) {
            continue;
        }
        let source = source(root, known.get(function).map_or("", |k| &k.source));
        let maker = Maker { spec: &spec, designed: &designed, constants: make::constants(&source), taught: &taught };
        let mut explorer = explore::Explorer::new(maker, &context, options.seed.unwrap_or(1));
        explorer.explore(options.looks / 5, &mut Arms::default());
        let name = format!("fuzz-{}-{function}", options.culture);
        let (mut cells, mut formulas) = (serde_json::Map::new(), Vec::new());
        for candidate in explorer.choose(REGIONAL).iter().filter(|c| visit::held_back(&c.case).is_none()) {
            let top = formulas.len() * case::BAND + 1;
            formulas.extend(candidate.case.place("", top, &mut cells).ok());
        }
        println!("{function}: {} questions", formulas.len());
        cases.extend(formulas.iter().enumerate().map(|(i, formula)| crate::cell_ask::set_case(&cells, formula, &format!("{name} {i:02}"), &name)));
        layouts.insert(name, serde_json::json!({"sheets": [{"name": "D", "cells": cells}], "names": {}}));
    }
    println!("{} questions on {} functions", cases.len(), layouts.len());
    let set = serde_json::json!({"format": crate::cell_context::FORMAT, "family": "functions", "layouts": layouts, "cases": cases});
    crate::cell_ask::write_set(out, &set)
}

fn run_visits(root: &Path, options: &Options) -> Result<(), String> {
    if cover::places() == 0 {
        eprintln!("this build does not count what our code reaches, so cases are chosen by their answers alone");
    }
    let store = Store::open(options.folder.clone())?;
    let _lock = store.alone()?;
    let hints = super::hints::load_default_hints()?;
    let known = queue::read_order(root)?;
    let designed = make::designed(root)?;
    let all = if options.functions.is_empty() { functions(&hints) } else { options.functions.clone() };
    let mut excel: Box<dyn excel::Excel> = if let Some(program) = &options.against {
        mac::refuse_marked(&store.folder)?;
        Box::new(stand_in::StandIn::new(program)?)
    } else if options.for_mac {
        mac::mark(&store.folder)?;
        let misses = excel::Misses(store.folder.join("misses.txt"));
        Box::new(mac::ForMac::new(mac::Program::new()?, store.folder.clone(), &options.culture, mac::hangs(root)?, misses)?)
    } else {
        mac::refuse_marked(&store.folder)?;
        let holds: Vec<PathBuf> = std::iter::once(store.folder.join("PAUSE")).chain(options.reserved.clone()).collect();
        if let Some(file) = holds.iter().find(|file| file.exists()) {
            println!("{} is there: nothing is asked", file.display());
            return Ok(());
        }
        let client = super::oracle::connect_client(options.endpoint.as_deref())?;
        Box::new(excel::Live::new(client, &options.culture, holds, excel::Misses(store.folder.join("misses.txt")), PAUSE)?)
    };
    let (engine, started) = (engine(root), Instant::now());
    let (mut waits, mut turn, mut full) = (0, 0, false);
    let mut done = std::collections::BTreeSet::new();
    loop {
        let spent = excel.spent();
        if started.elapsed().as_secs_f64() > options.minutes * 60.0 || spent > options.excel_seconds {
            break;
        }
        let misses = excel.misses(None);
        if misses >= ALL_MISSES {
            if !std::mem::replace(&mut full, true) {
                println!("{misses} deadlines missed within an hour: nothing is asked until one of them is older");
            }
            std::thread::sleep(Duration::from_secs(30));
            continue;
        }
        full = false;
        let (visits, now) = (store.visits(), crate::accept::utc_now());
        let aside = queue::set_aside(&visits, &now);
        let suspected = store.suspected().into_iter().filter(|f| excel.room(f, 3) && all.contains(f));
        let order = queue::order(&all, &known, &visits, &now, |file| source(root, file));
        // Named functions are visited once; a run over all of them goes on with what is worth most, and now and then with
        // what has waited longest.
        let waited = options.functions.is_empty() && turn % queue::LONGEST == queue::LONGEST - 1;
        let waited = queue::longest(&all, &visits).filter(|_| waited).cloned();
        let Some(function) = suspected.chain(waited).chain(order).find(|f| if options.functions.is_empty() { !aside.contains(f) } else { !done.contains(f) }) else { break };
        done.insert(function.clone());
        let spec = DomainSpec::for_function_with_hints(&function, &hints)?;
        let setting = Setting {
            spec: &spec,
            source: &source(root, known.get(&function).map_or("", |k| &k.source)),
            designed: &designed,
            taught: &taught(&store.findings(), &hints),
            store: &store,
            engine: &engine,
            seed: options.seed.unwrap_or_else(a_seed) + turn,
            limits: Limits { excel_seconds: (options.excel_seconds - spent).min(60.0), ..Limits::default() },
        };
        turn += 1;
        let before = store.findings().len();
        let mut arms = store.arms();
        let (visit, stop) = visit::visit(&setting, &mut *excel, &mut arms);
        println!(
            "{function}: {} asked, {} agreed, {} differ, {} in the last bits, {} not read, {} more to make differences simple, {} new findings, {} of {} behaviours settled, Excel {:.0} s of {:.0} s {}",
            visit.asked, visit.agreed, visit.differed, visit.last_bits, visit.unread, visit.cuts, visit.findings, visit.settled,
            visit.seen, visit.excel_seconds, visit.seconds, visit.note
        );
        for record in store.findings().iter().skip(before) {
            println!("  {} {}\n      {}", if record.ordinary { "EVERYDAY" } else { "odd" }, record.finding.case, record.finding.detail);
        }
        match stop {
            None => {}
            // Excel is started anew after a hang; until it answers, the run stays out of the way.
            Some(Stop::Costly) => {
                if !excel.quick() {
                    println!("Excel is not back yet: the run goes on in {} s", PAUSE.as_secs());
                    std::thread::sleep(PAUSE);
                }
            }
            // A machine under load can miss a question or two; a service that takes no more this hour stays so.
            Some(Stop::Service(why)) if waits < 3 && !matches!(why, Failure::Busy(_) | Failure::Refused(_)) => {
                waits += 1;
                println!("{why}: the run goes on in {} s", PAUSE.as_secs());
                std::thread::sleep(PAUSE);
                done.remove(&function);
            }
            Some(Stop::Service(why)) => {
                println!("{why}: the run ends");
                break;
            }
            Some(Stop::Store(why)) => return Err(why),
        }
    }
    Ok(())
}

/// The findings today's code still answers differently from Excel, with its answers.
fn still_open(store: &Store) -> Vec<(Record, serde_json::Value)> {
    let judged = store.findings().into_iter().map(|record| {
        let ours = excel::ours_alone(&record.cells, &record.formula, &record.settings);
        (record, ours)
    });
    judged.filter(|(record, ours)| excel::judge(&record.excel, ours) != excel::Verdict::Same).collect()
}

/// Whether Excel gave an answer that ours can differ from. A question on which Excel hung or ended has none, so it
/// is a case for `excel-hangs.json` and no difference (dc-lj4cv).
fn excel_answered(record: &Record) -> bool {
    !["Excel answers in time", "Excel stays alive"].contains(&record.finding.property.as_str())
}

fn recheck(options: &Options) -> Result<(), String> {
    let store = Store::open(options.folder.clone())?;
    let open = still_open(&store);
    for (record, ours) in &open {
        println!(
            "{}\t{}\t{}\tExcel {}\tours {}",
            record.function, if record.ordinary { "everyday" } else { "odd" }, record.finding.case,
            crate::cell_ask::shown(&record.excel), crate::cell_ask::shown(ours)
        );
    }
    println!("{} open, {} repaired since they were found", open.len(), store.findings().len() - open.len());
    Ok(())
}

/// Keeps the findings that are not yet kept as cell-context sets, the form in which the function sweep reads
/// differences and repairs are tested: the questions here, Excel's answers in the evidence repository.
fn keep(root: &Path, options: &Options) -> Result<(), String> {
    let store = Store::open(options.folder.clone())?;
    mac::refuse_marked(&store.folder)?;
    let done = store.published();
    let mut groups: BTreeMap<String, Vec<Record>> = BTreeMap::new();
    for record in store.findings() {
        let asked = record.finding.property == "same answer as Excel" && !done.contains(&record.finding.signature);
        if asked && (options.functions.is_empty() || options.functions.contains(&record.function)) {
            if [&record.excel, &record.ours].iter().any(|answer| crate::cell_work::names_a_folder(&answer.to_string())) {
                println!("{} stays here only: an answer may name a folder of the Excel machine", record.finding.signature);
                continue;
            }
            groups.entry(record.settings.to_string()).or_default().push(record);
        }
    }
    let evidence = crate::legacy::legacy_root(root).path.join(crate::evidence::CHECKOUT).join(crate::cell_context::ANSWERS);
    let stamp: String = crate::accept::utc_now().chars().filter(char::is_ascii_alphanumeric).take(13).collect();
    for (i, records) in groups.values().enumerate() {
        let name = format!("fuzz-{stamp}-{}", i + 1);
        let (questions, answers) = store::as_set(&name, &records.iter().collect::<Vec<_>>());
        let file = format!("functions-{name}.json");
        crate::cell_ask::write_set(&root.join(crate::cell_context::CASES).join(&file), &questions)?;
        crate::cell_ask::write_set(&evidence.join(&file), &answers)?;
        store.publish(&records.iter().map(|r| r.finding.signature.clone()).collect::<Vec<_>>())?;
        println!("{} findings in {file}, here and in the evidence repository", records.len());
    }
    crate::excel_hangs::keep(root, &store.folder, &store.findings())?;
    let mut open: BTreeMap<String, u64> = BTreeMap::new();
    for (record, _) in still_open(&store).into_iter().filter(|(record, _)| excel_answered(record)) {
        *open.entry(record.function).or_default() += 1;
    }
    let visits = store.visits();
    let failed = |e: std::io::Error| format!("{}: {e}", table::PATH);
    let lines = if visits.is_empty() {
        // Findings handed over without the visits that made them.
        table::with_open(table::read(&std::fs::read_to_string(root.join(table::PATH)).map_err(failed)?)?, &open)
    } else {
        table::lines(&visits, &open)
    };
    std::fs::write(root.join(table::PATH), table::text(&lines)).map_err(failed)
}

fn status(options: &Options) -> Result<(), String> {
    let store = Store::open(options.folder.clone())?;
    let visits = store.visits();
    let last: BTreeMap<&str, &store::Visit> = visits.iter().map(|v| (v.function.as_str(), v)).collect();
    println!("function\tvisits\tlast\tsettled\tseen\tfindings\tExcel seconds");
    for (function, visit) in &last {
        let mine = || visits.iter().filter(|v| v.function == *function);
        println!(
            "{function}\t{}\t{}\t{}\t{}\t{}\t{:.0}",
            mine().count(), visit.at, visit.settled, visit.seen, mine().map(|v| v.findings).sum::<usize>(),
            mine().map(|v| v.excel_seconds).sum::<f64>()
        );
    }
    println!("{} functions, {} questions, {} findings", last.len(), visits.iter().map(|v| v.asked).sum::<usize>(), store.findings().len());
    Ok(())
}

pub fn run(args: &[String]) -> ExitCode {
    let root = crate::corpus::repository_root();
    let done = (|| {
        let (verb, rest) = args.split_first().ok_or(USAGE)?;
        if verb == "same" {
            return same::same(rest);
        }
        let options = options(rest)?;
        if ["run", "explore", "questions"].contains(&verb.as_str()) {
            explore::watch(std::time::Duration::from_secs(60));
        }
        // A LAMBDA may recurse as deep as Excel lets it.
        crate::cell_context::on_a_deep_stack(|| match verb.as_str() {
            "run" => run_visits(&root, &options),
            "explore" => explore(&root, &options),
            "answer" => stand_in::answer(),
            "questions" => same::questions(&root, &options),
            "recheck" => recheck(&options),
            "region" => region(&root, &options),
            "keep" => keep(&root, &options),
            "status" => status(&options),
            _ => Err(USAGE.to_owned()),
        })
    })();
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
