//! The nightly build: once a night on dna-koderbot, compile all of master and run every test,
//! repair small breakage, and publish dnacalc.com from the commit that passed (owner, 2026-12-22).
//! It replaces the keeper loop.
//!
//! It runs only in its own clone, beside the record it writes:
//!
//! ```text
//! ~/nightly-build/DnaCalc      the clone
//! ~/nightly-build/nights.tsv   one line a night
//! ~/nightly-build/logs/        <date>.check.log, .repair.md, .repair.patch, .publish.log
//! ~/nightly-build/nights.html  the same record as a page
//! ```
//!
//! 1. Pull master, build the workspace and run every test (`check --all`).
//! 2. A test that fails is run once more alone. When all of them then pass, the night is green and
//!    the note names them.
//! 3. Otherwise one Claude run gets the failures and may commit a small repair. Everything is
//!    checked again; the repair is pushed only when that check passes, and dropped (kept as a
//!    patch in logs/) when it does not.
//! 4. After a pass, dnacalc.com is packed from exactly that commit, opened in a browser, published
//!    and compared with what was packed. `site publish --checked` puts the previous release back
//!    when the live site differs.
//!
//! A red night files nothing here: the morning loose-ends run reads the line (AGENTS.md, "Red
//! master").
use crate::cargo::{self, Workspace};
use crate::check::{self, Failure, Options, Report};
use crate::test_output;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

pub const USAGE: &str = "usage: cargo xtask nightly [--no-repair] [--no-publish]\n       cargo xtask nightly --page";
const HEADER: &str = "date\tcommit\tresult\tpassed\tfailed\tminutes\tnote\trepaired\tpublished";
const FREE_GB: u64 = 30;
/// More failures than this is not small breakage.
const REPAIR_LIMIT: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Night {
    pub date: String,
    pub commit: String,
    /// green, red, skipped or error.
    pub result: String,
    pub passed: u64,
    pub failed: u64,
    pub minutes: u64,
    pub note: String,
    /// The repair's commits, or `-`.
    pub repaired: String,
    /// The release dnacalc.com serves since this night, why there is none, or `-`.
    pub published: String,
}

impl Night {
    fn line(&self) -> String {
        let clean = |s: &str| {
            let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
            if s.is_empty() { "-".to_owned() } else { s }
        };
        [
            clean(&self.date),
            clean(&self.commit),
            clean(&self.result),
            self.passed.to_string(),
            self.failed.to_string(),
            self.minutes.to_string(),
            clean(&self.note),
            clean(&self.repaired),
            clean(&self.published),
        ]
        .join("\t")
    }

    /// Lines written before 22 December 2026 have seven columns.
    fn parse(line: &str) -> Option<Self> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 || !f[0].starts_with("20") {
            return None;
        }
        let rest = |i: usize| f.get(i).copied().unwrap_or("-").to_owned();
        Some(Self {
            date: f[0].into(),
            commit: f[1].into(),
            result: f[2].into(),
            passed: f[3].parse().ok()?,
            failed: f[4].parse().ok()?,
            minutes: f[5].parse().ok()?,
            note: f[6].into(),
            repaired: rest(7),
            published: rest(8),
        })
    }
}

pub fn read_nights(path: &Path) -> Result<Vec<Night>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text.lines().filter_map(Night::parse).collect())
}

/// Replaces tonight's line, or adds it. The file is written whole beside the old one and renamed.
fn record(path: &Path, night: &Night, started: bool) -> Result<(), String> {
    let mut nights = read_nights(path)?;
    if !started {
        nights.pop();
    }
    nights.push(night.clone());
    let mut text = HEADER.to_owned() + "\n";
    for n in &nights {
        text += &n.line();
        text.push('\n');
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, text).map_err(|e| e.to_string())?;
    fs::rename(&temp, path).map_err(|e| e.to_string())?;
    fs::write(path.with_extension("html"), page(&nights)).map_err(|e| e.to_string())
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    cargo::git(root, args).map(|out| out.trim().to_owned())
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(9)]
}

fn free_gb() -> Result<u64, String> {
    let out = cargo::output(Command::new("df").args(["--output=avail", "-BG", "/"]))?;
    cargo::text(&out.stdout)
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .map_err(|e| format!("df: {e}"))
}

struct Run {
    root: PathBuf,
    /// The folder that holds the clone, the record and the logs.
    dir: PathBuf,
    night: Night,
    clock: Instant,
}

impl Run {
    fn log(&self, what: &str) -> PathBuf {
        self.dir.join("logs").join(format!("{}.{what}", self.night.date))
    }

    /// `check --all`, with its own log kept: target/ is deleted at the end of the night.
    fn check(&mut self, name: &str) -> Result<Report, String> {
        let ws = Workspace::load(&self.root)?;
        let options = Options {
            all: true,
            ..Default::default()
        };
        let report = check::execute(&ws, &options)?;
        let text = cargo::text(&fs::read(&report.log).map_err(|e| e.to_string())?);
        fs::copy(&report.log, self.log(name)).map_err(|e| e.to_string())?;
        let counts = test_output::summarize(&text).counts;
        (self.night.passed, self.night.failed) = (counts.passed, counts.failed);
        Ok(report)
    }

    /// Whether every failure passes when run alone.
    fn passes_alone(&self, report: &Report) -> Result<bool, String> {
        if !report.identified_test_failures || report.failures.len() > REPAIR_LIMIT {
            return Ok(false);
        }
        for failure in &report.failures {
            let (code, text) =
                check::run_logged(&self.root, &mut failure.command()?, &self.log("alone.log"))?;
            if code != Some(0) || test_output::summarize(&text).counts.passed == 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// One Claude run on the failures. True when it left commits on top of `sha`.
    fn repair(&self, sha: &str, report: &Report) -> Result<bool, String> {
        let notes = self.log("repair.md");
        let failures = names(report);
        let prompt = format!(
            "The nightly build of DNA Calc's master is red at {sha}. This clone is on that commit and \
is yours alone. Read AGENTS.md first.\n\nFailed: {failures}\nThe whole output: {}\n\n\
Repair it if the cause is small: a compile error, a clash between two recent changes, a call site or \
a test that a deliberate change left behind. `git log` shows what landed since the last green night. \
Fix the cause. Never delete, ignore or loosen a test to get past it, never change recorded Excel \
answers, and never special-case an input. A test is wrong only where Excel's recorded answer or a \
deliberate recent change says so.\n\nRun the failed tests and `cargo xtask check` when done, then \
commit on master with a message that starts with the bead id of the change that caused it (or \
dc-ysl). Do not push: everything is checked again first. If the cause is not small, change nothing. \
Either way write at most ten plain lines to {}: what broke, why, and what you did or what the repair \
needs.",
            self.log("check.log").display(),
            notes.display(),
        );
        let out = File::create(self.log("repair.log")).map_err(|e| e.to_string())?;
        let mut command = Command::new("timeout");
        command
            .current_dir(&self.root)
            .args(["90m", "claude", "-p", "--model", "opus", "--effort", "medium"])
            .args(["--permission-mode", "acceptEdits", "--add-dir"])
            .arg(self.dir.join("logs"))
            .args(["--allowedTools", "Read,Edit,Write,Grep,Glob,Bash(cargo:*),Bash(git add:*),Bash(git commit:*),Bash(git status:*),Bash(git diff:*),Bash(git log:*),Bash(git show:*),Bash(br show:*)"])
            .stdin(Stdio::piped())
            .stdout(out.try_clone().map_err(|e| e.to_string())?)
            .stderr(out);
        let mut child = command.spawn().map_err(|e| format!("claude: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            stdin
                .write_all(prompt.as_bytes())
                .map_err(|e| format!("claude: {e}"))?;
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        println!("NIGHTLY repair run ended: {status}");
        let on_top = git(&self.root, &["merge-base", "--is-ancestor", sha, "HEAD"]).is_ok();
        Ok(on_top && git(&self.root, &["rev-parse", "HEAD"])? != sha)
    }

    /// Puts the clone back on `sha`, keeping what the repair run left as a patch.
    fn drop_repair(&self, sha: &str) -> Result<(), String> {
        git(&self.root, &["add", "-A"])?;
        let patch = cargo::git(&self.root, &["diff", "--cached", "--binary", sha])?;
        if !patch.trim().is_empty() {
            fs::write(self.log("repair.patch"), patch).map_err(|e| e.to_string())?;
        }
        git(&self.root, &["reset", "--hard", sha]).map(|_| ())
    }

    fn push(&self) -> Result<(), String> {
        let mut last = String::new();
        for _ in 0..3 {
            git(&self.root, &["pull", "--no-rebase", "--no-edit", "-q"])?;
            match git(&self.root, &["push", "-q", "origin", "master"]) {
                Ok(_) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// One `cargo xtask site` command, its output added to the night's publish log.
    fn site(&self, args: &[&str]) -> Result<(), String> {
        let out = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log("publish.log"))
            .map_err(|e| e.to_string())?;
        println!("NIGHTLY site {}", args.join(" "));
        let status = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .current_dir(&self.root)
            .arg("site")
            .args(args)
            .stdout(out.try_clone().map_err(|e| e.to_string())?)
            .stderr(out)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("site {} failed", args[0]))
        }
    }

    /// Packs dnacalc.com from the green commit and publishes it. The result is the release.
    fn publish(&self, sha: &str) -> Result<String, String> {
        git(&self.root, &["checkout", "-q", "--detach", sha])?;
        let result = self.site(&["pack", "content"]).and_then(|()| {
            let release = newest_release(&self.root.join("target/site/content"))?;
            let path = release.to_string_lossy().into_owned();
            self.site(&["smoke", "content", "--release", &path, "--quick"])?;
            let nights = self.dir.join("nights.tsv").to_string_lossy().into_owned();
            self.site(&["publish", "content", "--release", &path, "--local", "--checked", &nights])?;
            Ok(release.file_name().unwrap_or_default().to_string_lossy().into_owned())
        });
        // The record of what is live is the only file a publish changes.
        git(&self.root, &["checkout", "-q", "master"])?;
        if let Ok(release) = &result {
            git(&self.root, &["add", "deploy/site/published.json"])?;
            let message = format!(
                "dc-ysl: dnacalc.com serves {release} (nightly build)\n\nAgent-Log: dna-koderbot:{}",
                self.log("publish.log").display()
            );
            git(&self.root, &["commit", "-q", "-m", &message])?;
            self.push()?;
        }
        result
    }

    fn night(&mut self, repair: bool, publish: bool) -> Result<(), String> {
        let nights = self.dir.join("nights.tsv");
        if git(&self.root, &["branch", "--show-current"])? != "master"
            || !git(&self.root, &["status", "--porcelain"])?.is_empty()
        {
            return Err("the nightly clone is not a clean master; look at it before the next night".into());
        }
        let free = free_gb()?;
        if free < FREE_GB {
            self.night.result = "skipped".into();
            self.night.note = format!("only {free} GB free, {FREE_GB} needed");
            return record(&nights, &self.night, true);
        }
        git(&self.root, &["pull", "--no-rebase", "--no-edit", "-q"])?;
        let mut sha = git(&self.root, &["rev-parse", "HEAD"])?;
        self.night.commit = short(&sha).into();
        let mut report = self.check("check.log")?;
        let mut green = report.passed;
        if !green && self.passes_alone(&report)? {
            green = true;
            self.night.note = format!("passed only when run again alone: {}", names(&report));
        }
        if !green && repair && report.failures.len() <= REPAIR_LIMIT {
            if self.repair(&sha, &report)? && git(&self.root, &["status", "--porcelain"])?.is_empty() {
                let again = self.check("check-after-repair.log")?;
                green = again.passed;
                if green {
                    let commits = git(
                        &self.root,
                        &["log", "--reverse", "--format=%h %s", &format!("{sha}..HEAD")],
                    )?;
                    self.night.repaired = commits.lines().collect::<Vec<_>>().join("; ");
                    self.night.note = format!("was broken: {}", names(&report));
                    sha = git(&self.root, &["rev-parse", "HEAD"])?;
                    self.night.commit = short(&sha).into();
                    self.push()?;
                } else {
                    report = again;
                }
            }
            if !green {
                self.drop_repair(&sha)?;
            }
        }
        self.night.result = if green { "green" } else { "red" }.into();
        if !green {
            self.night.note = names(&report);
        }
        self.night.minutes = self.clock.elapsed().as_secs() / 60;
        record(&nights, &self.night, true)?;
        if green && publish {
            self.night.published = match self.publish(&sha) {
                Ok(release) => release,
                Err(e) => format!("not published: {e}"),
            };
            record(&nights, &self.night, false)?;
        }
        Ok(())
    }
}

fn names(report: &Report) -> String {
    if report.failures.is_empty() {
        return report.errors.join(", ");
    }
    let name = |f: &Failure| format!("{} {}", f.package, f.name);
    let mut out: Vec<String> = report.failures.iter().take(4).map(name).collect();
    if report.failures.len() > 4 {
        out.push(format!("and {} more", report.failures.len() - 4));
    }
    out.join(", ")
}

fn newest_release(dir: &Path) -> Result<PathBuf, String> {
    fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("build.json").is_file())
        .max()
        .ok_or_else(|| format!("no release in {}", dir.display()))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The record as one self-contained page, newest night first.
fn page(nights: &[Night]) -> String {
    let is_live = |n: &Night| n.published.starts_with("20");
    let green = nights.iter().rev().find(|n| n.result == "green");
    let live = nights.iter().rev().find(|n| is_live(n));
    let say = |n: Option<&Night>| {
        n.map_or("none yet".to_owned(), |n| {
            format!("{} ({})", escape(&n.commit), escape(&n.date))
        })
    };
    let mut rows = String::new();
    for n in nights.iter().rev().take(60) {
        let word = match n.result.as_str() {
            "green" if n.repaired != "-" => "passed after a repair",
            "green" => "passed",
            "red" => "failed",
            "skipped" => "did not run",
            _ => "stopped",
        };
        let mut what = Vec::new();
        for (label, text) in [("", &n.note), ("Repaired: ", &n.repaired)] {
            if text != "-" {
                what.push(format!("{label}{}", escape(text)));
            }
        }
        let tests = if n.passed + n.failed == 0 {
            String::new()
        } else {
            format!("{} passed, {} failed", n.passed, n.failed)
        };
        let site = if n.published == "-" { "" } else { &n.published };
        rows += &format!(
            "<tr><td>{}</td><td class=\"{}\">{word}</td><td>{tests}</td><td>{}</td><td>{}</td><td><code>{}</code></td></tr>\n",
            escape(&n.date),
            escape(&n.result),
            what.join("<br>"),
            escape(site),
            escape(&n.commit),
        );
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Nightly build</title>
<meta name="claude:search" content="The nightly build of DNA Calc, one row a night: whether everything compiled and every test passed, what was repaired, and what was published on dnacalc.com. A build log and status page, read only.">
<style>
:root {{ color-scheme: light dark; --good: light-dark(#17683a, #7fd6a0); --bad: light-dark(#a3231c, #ff9d94); --quiet: light-dark(#5a5f66, #a7adb5); }}
body {{ font: 16px/1.5 system-ui, sans-serif; margin: 0 auto; max-width: 72rem; padding: 2rem 1.25rem; }}
p {{ max-width: 44rem; }}
.scroll {{ overflow-x: auto; }}
table {{ border-collapse: collapse; width: 100%; }}
th, td {{ text-align: left; vertical-align: top; padding: .5rem 1.25rem .5rem 0; overflow-wrap: anywhere; }}
td:first-child, td:nth-child(2) {{ white-space: nowrap; }}
th {{ color: var(--quiet); font-weight: 500; }}
.green {{ color: var(--good); font-weight: 600; }} .red, .error {{ color: var(--bad); font-weight: 600; }} .skipped {{ color: var(--quiet); }}
</style></head><body>
<h1>Nightly build</h1>
<p>Every night at 22:00 all of DNA Calc is compiled and every test is run. Small breakage is repaired and checked again. After a pass, dnacalc.com is published from that version.</p>
<p>Last version that passed: <b>{}</b><br>Last version published by the nightly build: <b>{}</b></p>
<div class="scroll"><table><thead><tr><th>Night</th><th>Result</th><th>Tests</th><th>What broke or was repaired</th><th>dnacalc.com</th><th>Version</th></tr></thead>
<tbody>
{rows}</tbody></table></div>
</body></html>
"#,
        say(green),
        say(live),
    )
}

fn start(raw: &[String]) -> Result<(), String> {
    let root = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?.root;
    let dir = root.parent().ok_or("the clone has no parent folder")?.to_path_buf();
    let nights = dir.join("nights.tsv");
    if !nights.is_file() {
        return Err(format!(
            "{} does not exist: this runs only in the nightly clone (it commits, pushes and publishes)",
            nights.display()
        ));
    }
    if raw.iter().any(|a| a == "--page") {
        return fs::write(nights.with_extension("html"), page(&read_nights(&nights)?))
            .map_err(|e| e.to_string());
    }
    fs::create_dir_all(dir.join("logs")).map_err(|e| e.to_string())?;
    let lock = File::create(dir.join("nightly.lock")).map_err(|e| e.to_string())?;
    if lock.try_lock().is_err() {
        return Err("a nightly build is already running".into());
    }
    let date = cargo::output(Command::new("date").arg("+%F"))?;
    let mut run = Run {
        night: Night {
            date: cargo::text(&date.stdout).trim().into(),
            commit: short(&git(&root, &["rev-parse", "HEAD"])?).into(),
            repaired: "-".into(),
            published: "-".into(),
            ..Default::default()
        },
        root,
        dir,
        clock: Instant::now(),
    };
    let has = |flag: &str| raw.iter().any(|a| a == flag);
    let result = run.night(!has("--no-repair"), !has("--no-publish"));
    if let Err(e) = &result {
        run.night.result = "error".into();
        run.night.note = e.clone();
        run.night.minutes = run.clock.elapsed().as_secs() / 60;
        record(&nights, &run.night, true)?;
    }
    // Build output is 16 to 45 GB and the host has little room.
    let _ = fs::remove_dir_all(run.root.join("target"));
    result
}

pub fn run(raw: &[String]) -> ExitCode {
    if raw
        .iter()
        .any(|a| !["--no-repair", "--no-publish", "--page"].contains(&a.as_str()))
    {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    match start(raw) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask nightly: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_survives_a_round_trip_and_an_old_line_still_reads() {
        let night = Night {
            date: "2026-12-22".into(),
            commit: "6972ab670".into(),
            result: "green".into(),
            passed: 6640,
            failed: 0,
            minutes: 14,
            note: "a\ttab and\na newline".into(),
            repaired: "-".into(),
            published: "20261222T210000Z-6972ab670000".into(),
        };
        let read = Night::parse(&night.line()).unwrap();
        assert_eq!(read.note, "a tab and a newline");
        assert_eq!(read.published, night.published);
        let old = Night::parse("2026-12-20\td1a8e99ee\tred\t1\t0\t14\t-").unwrap();
        assert_eq!((old.repaired.as_str(), old.published.as_str()), ("-", "-"));
        assert!(Night::parse(HEADER).is_none());
    }

    #[test]
    fn the_page_names_the_last_green_and_the_last_published_night() {
        let night = |date: &str, result: &str, published: &str| Night {
            date: date.into(),
            commit: format!("c{}", &date[8..]),
            result: result.into(),
            note: "<b>".into(),
            repaired: "-".into(),
            published: published.into(),
            ..Default::default()
        };
        let html = page(&[
            night("2026-12-20", "green", "20261220T210000Z-aaaaaaaaaaaa"),
            night("2026-12-21", "green", "not published: site smoke failed"),
            night("2026-12-22", "red", "-"),
        ]);
        assert!(html.contains("passed: <b>c21 (2026-12-21)</b>"));
        assert!(html.contains("nightly build: <b>c20 (2026-12-20)</b>"));
        assert!(html.contains("&lt;b&gt;") && !html.contains("<td><b>"));
    }
}
