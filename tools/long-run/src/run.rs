//! The command line on Windows, and one scenario after the other: work, rest, count.
use crate::counters::{self, Kinds};
use crate::planted;
use crate::program::{Options, Program, Result};
use crate::report::{self, Ending, Sample};
use crate::rounds::{Addin, SCENARIOS, Scenario};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const USAGE: &str = "usage:
  long-run work --program <dna-calc-desktop.exe> --out <folder> [--assets <the page's folder>] [--minutes <per scenario>]
                [--only <scenario,...>] [--skip <scenario,...>] [--share <k>/<n>] [--xll <file>] [--dotnet-xll <file>]
  long-run list
  long-run report <out> <folder> [<folder>...]
  long-run planted --out <folder>";

/// How often a scenario is counted, spread evenly over its time.
const SAMPLES: u32 = 26;

pub fn main(args: &[String]) -> Result<bool> {
    match args {
        [verb, rest @ ..] if verb == "work" => work(rest),
        [verb] if verb == "list" => {
            SCENARIOS.iter().for_each(|one| println!("{:<15} {}", one.name, one.about));
            Ok(true)
        }
        [verb, rest @ ..] if verb == "report" => report::again(rest),
        [verb, out, folder] if verb == "planted" && out == "--out" => planted::find(Path::new(folder)),
        [verb, kind] if verb == "leak" => planted::leak(kind),
        _ => Err(USAGE.to_owned()),
    }
}

fn whole(path: &str) -> Result<PathBuf> {
    std::path::absolute(path).ok().filter(|path| path.exists()).ok_or_else(|| format!("{path} is not there"))
}

fn work(args: &[String]) -> Result<bool> {
    let (mut program, mut out, mut assets, mut minutes) = (None, None, None, 4.0);
    let (mut only, mut skip, mut share, mut xll, mut dotnet) = (Vec::new(), Vec::new(), (1, 1), None, None);
    let names = |text: &str| -> Result<Vec<String>> {
        text.split(',').filter(|name| !name.is_empty()).map(|name| {
            SCENARIOS.iter().any(|one| one.name == name).then(|| name.to_owned()).ok_or_else(|| format!("no scenario is called {name}"))
        }).collect()
    };
    for pair in args.chunks(2) {
        let [flag, value] = pair else { return Err(USAGE.to_owned()) };
        match flag.as_str() {
            "--program" => program = Some(whole(value)?),
            "--out" => out = Some(std::path::absolute(value).map_err(|why| why.to_string())?),
            "--assets" => assets = Some(whole(value)?),
            "--minutes" => minutes = value.parse::<f64>().map_err(|_| USAGE.to_owned())?,
            "--only" => only = names(value)?,
            "--skip" => skip = names(value)?,
            "--share" => {
                let parts = value.split_once('/').and_then(|(k, n)| Some((k.parse::<usize>().ok()?, n.parse::<usize>().ok()?)));
                share = parts.filter(|(k, n)| (1..=*n).contains(k)).ok_or(USAGE)?;
            }
            "--xll" => xll = Some(whole(value)?),
            "--dotnet-xll" => dotnet = Some(whole(value)?),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let (program, out) = (program.ok_or(USAGE)?, out.ok_or(USAGE)?);
    std::fs::create_dir_all(&out).map_err(|why| format!("{}: {why}", out.display()))?;
    let version = std::process::Command::new(&program).arg("--version").output()
        .map(|said| String::from_utf8_lossy(&said.stdout).trim().to_owned()).unwrap_or_default();
    let about = format!("{version}, {minutes} minutes for each scenario.");
    let (mut samples, mut endings) = (Vec::new(), Vec::new());
    let chosen = SCENARIOS.iter().filter(|one| (only.is_empty() || only.iter().any(|name| name == one.name)) && !skip.iter().any(|name| name == one.name));
    for scenario in chosen.enumerate().filter(|(at, _)| at % share.1 == share.0 - 1).map(|(_, one)| one) {
        let addin = match scenario.addin {
            Addin::None => None,
            Addin::Native => xll.clone(),
            Addin::Dotnet => dotnet.clone(),
        };
        if scenario.addin != Addin::None && addin.is_none() {
            println!("{}: left out, its add-in was not given", scenario.name);
            continue;
        }
        let options = Options { program: program.clone(), assets: assets.clone(), addin };
        let ending = one(scenario, &options, &out, Duration::from_secs_f64(minutes * 60.0), &mut samples);
        println!("{}: {} rounds in {:.0} s. {} {}", ending.scenario, ending.rounds, ending.seconds, ending.fault.as_deref().unwrap_or(""), ending.note);
        endings.push(ending);
        // After each one, so that a run that is cut off leaves what it has.
        std::fs::write(out.join("samples.tsv"), report::samples_text(&samples)).map_err(|why| why.to_string())?;
    }
    report::write(&out, &about, &samples, &endings)
}

fn one(scenario: &Scenario, options: &Options, out: &Path, time: Duration, samples: &mut Vec<Sample>) -> Ending {
    let mut ending = Ending { scenario: scenario.name.into(), rounds: 0, seconds: 0.0, fault: None, note: String::new() };
    let folder = std::env::temp_dir().join(format!("long-run-{}-{}", std::process::id(), scenario.name));
    let mut program = match Program::start(options, &folder) {
        Ok(program) => program,
        Err(why) => {
            ending.fault = Some(format!("the program did not start: {why}"));
            let _ = std::fs::copy(folder.join("program.log"), out.join(format!("{}.log", scenario.name)));
            return ending;
        }
    };
    let began = Instant::now();
    let done = (scenario.setup)(&mut program).and_then(|()| repeat(scenario, &mut program, time, samples, &mut ending.rounds));
    ending.seconds = began.elapsed().as_secs_f64();
    let done = done.and_then(|()| {
        picture(&mut program, out, scenario.name);
        let took = program.leave()?;
        ending.note = format!("Quit took {:.1} s and left no process.", took.as_secs_f64());
        Ok(())
    });
    if let Err(why) = done {
        ending.fault = Some(program.explain(why));
        picture(&mut program, out, scenario.name);
    }
    drop(program);
    let _ = std::fs::copy(folder.join("program.log"), out.join(format!("{}.log", scenario.name)));
    let _ = std::fs::remove_dir_all(&folder);
    ending
}

/// What the page shows at the end, to see that it still draws.
fn picture(program: &mut Program, out: &Path, name: &str) {
    program.doing("taking a picture");
    for (at, page) in program.pages().into_iter().enumerate() {
        if let Ok(picture) = page.picture() {
            let more = if at == 0 { String::new() } else { format!("-{at}") };
            let _ = std::fs::write(out.join(format!("{name}{more}.png")), picture);
        }
    }
}

fn repeat(scenario: &Scenario, program: &mut Program, time: Duration, samples: &mut Vec<Sample>, rounds: &mut u64) -> Result<()> {
    let mut kinds = Kinds::default();
    let pause = time / SAMPLES;
    let began = Instant::now();
    let mut next = pause;
    let (mut spent, mut since) = (Duration::ZERO, 0u32);
    while began.elapsed() < time {
        let start = Instant::now();
        (scenario.round)(program, *rounds + 1)?;
        spent += start.elapsed();
        *rounds += 1;
        since += 1;
        if began.elapsed() >= next {
            let mut counts = count(program, &mut kinds)?;
            counts.push(("program".into(), "round_ms".into(), spent.as_secs_f64() * 1000.0 / f64::from(since)));
            samples.extend(counts.into_iter().map(|(part, count, value)| Sample { scenario: scenario.name.into(), round: *rounds as f64, part, count, value }));
            (spent, since) = (Duration::ZERO, 0);
            // A slow round or count leaves samples out and never crowds them.
            while next <= began.elapsed() {
                next += pause;
            }
        }
    }
    Ok(())
}

type Counts = Vec<(String, String, f64)>;

/// Everything that is counted, once the program rests: the lowest of four looks, so that what comes and goes is no growth.
fn count(program: &mut Program, kinds: &mut Kinds) -> Result<Counts> {
    program.doing("counting");
    let mut page_counts: BTreeMap<&'static str, f64> = BTreeMap::new();
    for page in program.pages() {
        for (count, value) in page.counts()? {
            *page_counts.entry(count).or_default() += value;
        }
    }
    let mut counts = of_processes(program.id())?;
    counts.extend(page_counts.into_iter().map(|(count, value)| ("page".to_owned(), count.to_owned(), value)));
    counts.extend(kinds.count(program.id()).into_iter().map(|(kind, many)| ("program".to_owned(), format!("handle:{kind}"), f64::from(many))));
    counts.push(("program".into(), "temp_files".into(), files_in(&program.folder.join("temp")) as f64));
    Ok(counts)
}

/// The sum over the processes of each role.
pub fn of_processes(program: u32) -> Result<Counts> {
    let mut lowest: BTreeMap<(String, &'static str), f64> = BTreeMap::new();
    for look in 0..4 {
        if look > 0 {
            std::thread::sleep(Duration::from_millis(200));
        }
        let mut sums: BTreeMap<(String, &'static str), f64> = BTreeMap::new();
        for process in counters::family(program) {
            let Some(read) = counters::read(&process) else { continue };
            for (count, value) in read {
                *sums.entry((process.role.clone(), count)).or_default() += value;
            }
            *sums.entry(("all".into(), "processes")).or_default() += 1.0;
        }
        for (key, value) in sums {
            lowest.entry(key).and_modify(|low| *low = low.min(value)).or_insert(value);
        }
    }
    if lowest.is_empty() {
        return Err("the program has ended".into());
    }
    Ok(lowest.into_iter().map(|((role, count), value)| (role, count.to_owned(), value)).collect())
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).into_iter().flatten().flatten()
        .map(|one| if one.path().is_dir() { files_in(&one.path()) + 1 } else { 1 }).sum()
}
