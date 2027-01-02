//! Leaks made on purpose: this program starts itself as one that leaves something behind in each round, and has to find
//! just that. So a run that finds nothing says something.
use crate::program::Result;
use crate::report::{Sample, findings, samples_text};
use crate::trend::Verdict;
use crate::run;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
use windows_sys::Win32::System::Threading::CreateEventW;
use windows_sys::Win32::UI::WindowsAndMessaging::CreatePopupMenu;

/// What is left behind, and the count that has to show it.
const LEAKS: &[(&str, &str)] =
    &[("nothing", ""), ("event", "handles"), ("brush", "gdi"), ("menu", "user"), ("thread", "threads"), ("memory", "private_kb")];
const ROUNDS: u32 = 24;

/// The program that leaks: one round for each line it is given.
pub fn leak(kind: &str) -> Result<bool> {
    for line in std::io::stdin().lock().lines() {
        line.map_err(|why| why.to_string())?;
        // Work that leaves nothing, as every round of a real program does.
        drop(vec![7u8; 3_000_000]);
        // SAFETY: plain calls; what they make is left on purpose.
        unsafe {
            match kind {
                "event" => drop(CreateEventW(std::ptr::null(), 1, 0, std::ptr::null())),
                "brush" => drop(CreateSolidBrush(0x0012_3456)),
                "menu" => drop(CreatePopupMenu()),
                "thread" => drop(std::thread::spawn(|| std::thread::park())),
                "memory" => std::mem::forget(vec![1u8; 700_000]),
                _ => {}
            }
        }
        println!("done");
    }
    Ok(true)
}

pub fn find(out: &Path) -> Result<bool> {
    std::fs::create_dir_all(out).map_err(|why| why.to_string())?;
    let program = std::env::current_exe().map_err(|why| why.to_string())?;
    // At the same time: each waits most of its time for the counts to settle.
    let looked: Vec<Result<String>> = std::thread::scope(|scope| {
        let all: Vec<_> = LEAKS.iter().map(|(kind, count)| { let program = &program; scope.spawn(move || one(program, out, kind, count)) }).collect();
        all.into_iter().map(|one| one.join().unwrap_or_else(|_| Err("the look at a leak failed".into()))).collect()
    });
    let mut right = true;
    let mut text = String::new();
    for said in looked {
        right &= said.is_ok();
        let line = said.unwrap_or_else(|why| format!("WRONG: {why}"));
        println!("{line}");
        text.push_str(&line);
        text.push('\n');
    }
    std::fs::write(out.join("planted.txt"), text).map_err(|why| why.to_string())?;
    Ok(right)
}

fn one(program: &Path, out: &Path, kind: &str, wanted: &str) -> Result<String> {
    let mut child = Command::new(program).args(["leak", kind]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|why| why.to_string())?;
    let (mut ask, mut hear) = (child.stdin.take().expect("its input"), BufReader::new(child.stdout.take().expect("its output")));
    let mut samples = Vec::new();
    let mut line = String::new();
    for round in 1..=ROUNDS {
        writeln!(ask, "go").and_then(|()| hear.read_line(&mut line).map(drop)).map_err(|why| why.to_string())?;
        samples.extend(run::of_processes(child.id())?.into_iter().filter(|(part, ..)| part == "program")
            .map(|(part, count, value)| Sample { scenario: kind.into(), round: f64::from(round), part, count, value }));
    }
    std::fs::write(out.join(format!("{kind}.tsv")), samples_text(&samples)).map_err(|why| why.to_string())?;
    drop(ask);
    child.wait().map_err(|why| why.to_string())?;
    let grows: Vec<String> = findings(&samples, &[]).into_iter().filter(|one| one.trend.verdict == Verdict::Grows).map(|one| one.count).collect();
    // A thread and a kernel object use memory and handles too.
    let right = if wanted.is_empty() { grows.is_empty() } else { grows.iter().any(|count| count == wanted) };
    match right {
        true => Ok(format!("right: {kind} left behind in each round, {}", if wanted.is_empty() { "nothing grows".into() } else { format!("found as {}", grows.join(", ")) })),
        false => Err(format!("{kind} left behind, and what grows is [{}]", grows.join(", "))),
    }
}
