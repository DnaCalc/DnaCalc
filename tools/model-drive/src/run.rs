//! Runs cases over one route and keeps every answer and time.
use crate::case::{self, Case, Op, place};
use crate::library::Through;
use crate::value::{Cell, Digest};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// A spreadsheet program that a route reaches.
pub trait Program {
    fn about(&self) -> String;
    /// Loads an XLL.
    fn addin(&mut self, path: &Path) -> Result<(), String>;
    fn open(&mut self, path: &Path) -> Result<(), String>;
    fn write(&mut self, sheet: &str, area: [u32; 4], cells: &[Cell]) -> Result<(), String>;
    fn enter(&mut self, sheet: &str, area: [u32; 4], text: &str) -> Result<(), String>;
    fn read(&mut self, sheet: &str, area: [u32; 4]) -> Result<Vec<Cell>, String>;
    fn calculate(&mut self, everything: bool) -> Result<(), String>;
    fn run(&mut self, name: &str) -> Result<(), String>;
    /// A property of Application.
    fn setting(&mut self, name: &str, value: &Cell) -> Result<(), String>;
    fn threads(&mut self, threads: u32) -> Result<(), String>;
}

struct Options {
    cases: PathBuf,
    route: String,
    out: PathBuf,
    library: Option<PathBuf>,
    /// The folder with the XLLs that cases name.
    addins: Option<PathBuf>,
    processor: u32,
    threads: Option<u32>,
    repeat: Option<u64>,
    rounds: u32,
}

fn options(args: &[String]) -> Result<Options, String> {
    let (mut cases, mut route, mut out) = (None, None, None);
    let mut read = Options { cases: PathBuf::new(), route: String::new(), out: PathBuf::new(), library: None, addins: None, processor: 0, threads: None, repeat: None, rounds: 1 };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut next = || args.next().cloned().ok_or_else(|| format!("{arg} needs a value"));
        let number = |text: String| text.parse::<u32>().map_err(|_| format!("{text} is no whole number"));
        match arg.as_str() {
            "--route" => route = Some(next()?),
            "--out" => out = Some(PathBuf::from(next()?)),
            "--library" => read.library = Some(next()?.into()),
            "--addins" => read.addins = Some(next()?.into()),
            "--processor" => read.processor = number(next()?)?,
            "--threads" => read.threads = Some(number(next()?)?.max(1)),
            "--repeat" => read.repeat = Some(number(next()?)?.max(1).into()),
            "--rounds" => read.rounds = number(next()?)?.max(1),
            _ if !arg.starts_with("--") && cases.is_none() => cases = Some(PathBuf::from(arg)),
            _ => return Err(crate::USAGE.to_owned()),
        }
    }
    let missing = || crate::USAGE.to_owned();
    read.cases = cases.ok_or_else(missing)?;
    read.route = route.ok_or_else(missing)?;
    read.out = out.ok_or_else(missing)?;
    Ok(read)
}

fn start(options: &Options, case: &Case) -> Result<Box<dyn Program>, String> {
    let through = |by_name| -> Result<Box<dyn Program>, String> {
        let library = options.library.as_ref().ok_or("--library names the dnacalc library")?;
        Ok(Box::new(Through::start(library, by_name, options.processor, case.macros)?))
    };
    match options.route.split_once(':') {
        None if options.route == "lib" => through(false),
        None if options.route == "model" => through(true),
        #[cfg(windows)]
        Some(("com", class)) => Ok(Box::new(crate::com::Client::start(class)?)),
        #[cfg(windows)]
        Some(("excel", window)) => {
            Ok(Box::new(crate::com::Client::owned(window.parse().map_err(|_| "excel: takes the number of a window")?)?))
        }
        #[cfg(not(windows))]
        Some(("com" | "excel", _)) => Err("COM is there on Windows only".to_owned()),
        _ => Err(crate::USAGE.to_owned()),
    }
}

/// What one step reads, if it reads.
fn step(program: &mut dyn Program, op: &Op, round: u64) -> Result<Vec<Cell>, String> {
    match op {
        Op::Ramp { cell, start, step, period } => {
            let (sheet, area) = place(cell)?;
            program.write(sheet, area, &[Cell::Number(start + step * (round % period) as f64)])?;
        }
        Op::Label { cell, text, period } => {
            let (sheet, area) = place(cell)?;
            program.write(sheet, area, &[Cell::Text(format!("{text}{}", round % period + 1))])?;
        }
        Op::Block { range, seed, one_by_one } => {
            let (sheet, area) = place(range)?;
            let [top, left, bottom, right] = area;
            let numbers = case::numbers(*seed, round, ((bottom - top + 1) * (right - left + 1)) as usize);
            if *one_by_one {
                let mut numbers = numbers.chunks(1);
                for row in top..=bottom {
                    for column in left..=right {
                        program.write(sheet, [row, column, row, column], numbers.next().expect("one for each cell"))?;
                    }
                }
            } else {
                program.write(sheet, area, &numbers)?;
            }
        }
        Op::Enter { cell, text, period } => {
            let (sheet, area) = place(cell)?;
            program.enter(sheet, area, &text.replace("{i}", &(round % period + 1).to_string()))?;
        }
        Op::Calculate { everything } => program.calculate(*everything)?,
        Op::Run { name } => program.run(name)?,
        Op::Events(on) => program.setting("EnableEvents", &Cell::Logical(*on))?,
        Op::Manual(on) => program.setting("Calculation", &Cell::Number(if *on { -4135.0 } else { -4105.0 }))?,
        Op::Read { range, one_by_one } => {
            let (sheet, area) = place(range)?;
            if !one_by_one {
                return program.read(sheet, area);
            }
            let [top, left, bottom, right] = area;
            let mut cells = Vec::new();
            for row in top..=bottom {
                for column in left..=right {
                    cells.extend(program.read(sheet, [row, column, row, column])?);
                }
            }
            return Ok(cells);
        }
    }
    Ok(Vec::new())
}

fn whole(program: &mut dyn Program, case: &Case, when: &str, text: &mut String) -> Result<usize, String> {
    let mut count = 0;
    for range in &case.whole {
        let (sheet, area) = place(range)?;
        let cells = program.read(sheet, area)?;
        let columns = area[3] - area[1] + 1;
        for (at, cell) in cells.iter().enumerate().filter(|(_, cell)| **cell != Cell::Empty) {
            let (row, column) = (area[0] + at as u32 / columns, area[1] + at as u32 % columns);
            let _ = writeln!(text, "{when}\t{sheet}!{}\t{}", case::a1(row, column), cell.written());
            count += 1;
        }
    }
    Ok(count)
}

/// A read of at most so many cells is kept value by value beside its digest, so that a comparison names the cell.
const KEPT_CELLS: usize = 32;

/// Adds what a step read to the digest, and to `text` cell by cell when it is short.
fn keep(op: &Op, cells: &[Cell], when: &str, digest: &mut Digest, text: &mut String) -> Result<(), String> {
    for cell in cells {
        digest.add(cell);
    }
    let Op::Read { range, .. } = op else { return Ok(()) };
    if cells.len() <= KEPT_CELLS {
        let (sheet, area) = place(range)?;
        let columns = area[3] - area[1] + 1;
        for (at, cell) in cells.iter().enumerate() {
            let (row, column) = (area[0] + at as u32 / columns, area[1] + at as u32 % columns);
            let _ = writeln!(text, "{when}\t{sheet}!{}\t{}", case::a1(row, column), cell.written());
        }
    }
    Ok(())
}

fn microseconds(since: Instant) -> f64 {
    since.elapsed().as_nanos() as f64 / 1000.0
}

/// The middle value, the lowest and the highest.
fn spread(times: &[f64]) -> Value {
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    match sorted.as_slice() {
        [] => Value::Null,
        _ => json!({"median": sorted[sorted.len() / 2], "low": sorted[0], "high": sorted[sorted.len() - 1],
            "p95": sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)], "count": sorted.len()}),
    }
}

/// One run of one case: its times, and the text of its answers.
fn one(options: &Options, case: &Case) -> Result<(Value, String), String> {
    let mut answers = String::new();
    let began = Instant::now();
    let mut program = start(options, case)?;
    let started = microseconds(began);
    for name in &case.addins {
        let folder = options.addins.as_ref().ok_or("--addins names the folder of the XLLs")?;
        program.addin(&std::path::absolute(folder.join(name)).map_err(|why| format!("{name}: {why}"))?)?;
    }
    let began = Instant::now();
    program.open(&case.workbook)?;
    let opened = microseconds(began);
    if let Some(threads) = options.threads {
        program.threads(threads)?;
    }
    let mut digest = Digest::default();
    for op in &case.setup {
        let cells = step(program.as_mut(), op, 0)?;
        keep(op, &cells, "setup", &mut digest, &mut answers)?;
    }
    if case.setup.iter().any(|op| matches!(op, Op::Read { .. })) {
        let _ = writeln!(answers, "setup\t\t{:016x}", digest.0);
    }
    let began = Instant::now();
    program.calculate(true)?;
    let first = microseconds(began);
    let began = Instant::now();
    program.calculate(true)?;
    let again = microseconds(began);
    let cells = whole(program.as_mut(), case, "before", &mut answers)?;
    let reads = case.each.iter().chain(&case.setup).any(|op| matches!(op, Op::Read { .. }));
    if cells == 0 && !reads {
        return Err("it reads no value: \"whole\" and the steps name no cell that holds one".to_owned());
    }

    let repeat = options.repeat.unwrap_or(case.repeat);
    let (mut rounds, mut kinds) = (Vec::new(), BTreeMap::<&str, Vec<f64>>::new());
    for round in 0..repeat {
        let (mut digest, mut took) = (Digest::default(), BTreeMap::<&str, f64>::new());
        for op in &case.each {
            let began = Instant::now();
            let cells = step(program.as_mut(), op, round)?;
            *took.entry(op.kind()).or_default() += microseconds(began);
            keep(op, &cells, &format!("round {round}"), &mut digest, &mut answers)?;
        }
        rounds.push(took.values().sum());
        for (kind, time) in took {
            kinds.entry(kind).or_default().push(time);
        }
        let _ = writeln!(answers, "round {round}\t\t{:016x}", digest.0);
    }
    whole(program.as_mut(), case, "after", &mut answers)?;
    let kinds: BTreeMap<_, _> = kinds.iter().map(|(kind, times)| (*kind, spread(times))).collect();
    Ok((
        json!({"about": program.about(), "start_us": started, "open_us": opened, "first_us": first, "full_us": again,
            "round_us": spread(&rounds), "first_round_us": rounds.first(), "total_us": rounds.iter().sum::<f64>(),
            "kinds_us": kinds, "cells_compared": cells}),
        answers,
    ))
}

pub fn cases(at: &Path) -> Result<Vec<PathBuf>, String> {
    if at.is_file() {
        return Ok(vec![at.to_owned()]);
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(at)
        .map_err(|why| format!("{}: {why}", at.display()))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.to_string_lossy().ends_with(".drive.json"))
        .collect();
    found.sort();
    if found.is_empty() { Err(format!("{} has no case", at.display())) } else { Ok(found) }
}

/// Where two rounds' answers differ: each line up to its value.
fn differing(first: &str, second: &str) -> Vec<String> {
    let place = |line: &str| line.rsplit_once('\t').map_or(line, |(place, _)| place).trim_end().replace('\t', " ");
    first.lines().zip(second.lines()).filter(|(a, b)| a != b).map(|(a, _)| place(a)).collect()
}

fn first_few(places: &[String]) -> String {
    places.iter().take(5).map(String::as_str).collect::<Vec<_>>().join(", ")
}

/// Rounds go over all cases in turn, so that a slow spell of the machine meets only some runs of each.
pub fn main(args: &[String]) -> Result<bool, String> {
    let options = options(args)?;
    std::fs::create_dir_all(&options.out).map_err(|why| format!("{}: {why}", options.out.display()))?;
    let mut cases = cases(&options.cases)?.iter().map(|path| case::read(path)).collect::<Result<Vec<_>, _>>()?;
    // What an earlier run left in the folder is not this run's, however this one ends, also where this run leaves the case out.
    for case in &cases {
        for ending in [".times.json", ".answers.tsv"] {
            let path = options.out.join(format!("{}{ending}", case.name));
            match std::fs::remove_file(&path) {
                Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {why}", path.display())),
                _ => {}
            }
        }
    }
    if options.addins.is_none() {
        cases.retain(|case| {
            if !case.addins.is_empty() {
                eprintln!("{}: left out, it needs --addins with {}", case.name, case.addins.join(", "));
            }
            case.addins.is_empty()
        });
    }
    let mut runs: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    let mut answers: BTreeMap<&str, String> = BTreeMap::new();
    let mut good = true;
    for _ in 0..options.rounds {
        for case in &cases {
            let run = one(&options, case).and_then(|(run, text)| match answers.get(case.name.as_str()) {
                Some(earlier) if *earlier == text => Ok(run),
                // On several threads Excel calls an add-in function registered with # sometimes before and sometimes
                // after the cell it reads is calculated (dc-f4ueu.13), so its times count and the difference is noted.
                Some(earlier) if !case.addins.is_empty() && options.threads != Some(1) => {
                    let differing = differing(earlier, &text);
                    eprintln!("{}: {} answers differ from the first round's: {}", case.name, differing.len(), first_few(&differing));
                    let mut run = run;
                    run["differs_from_first"] = json!(differing);
                    Ok(run)
                }
                Some(_) => Err("its answers differ from those of the first round".to_owned()),
                None => {
                    answers.insert(&case.name, text);
                    Ok(run)
                }
            });
            let run = run.unwrap_or_else(|why| {
                good = false;
                eprintln!("{}: {why}", case.name);
                json!({"failed": why})
            });
            println!("{}\t{}", case.name, run["round_us"]["median"]);
            runs.entry(&case.name).or_default().push(run);
        }
    }
    for case in &cases {
        let name = &case.name;
        let write = |ending: &str, text: &str| {
            let path = options.out.join(format!("{name}{ending}"));
            std::fs::write(&path, text).map_err(|why| format!("{}: {why}", path.display()))
        };
        let held = json!({"format": "dnacalc-drive-times/1", "case": name, "route": options.route, "threads": options.threads, "runs": runs[name.as_str()]});
        write(".times.json", &format!("{held:#}\n"))?;
        if let Some(text) = answers.get(name.as_str()) {
            write(".answers.tsv", text)?;
        }
    }
    Ok(good)
}
