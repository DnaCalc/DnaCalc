//! The nightly build: once a night on dna-koderbot, compile all of master and run every test,
//! repair small breakage, and publish dnacalc.com from the commit that passed (owner, 2026-12-22).
//! It replaces the keeper loop.
//!
//! It runs only in its own clone, beside the record it writes. The project's Control Room page
//! shows that record (owner, 2026-12-23: one place for oversight, no page of its own):
//!
//! ```text
//! ~/nightly-build/DnaCalc      the clone
//! ~/nightly-build/CalcVBA      the clone for step 5
//! ~/nightly-build/nights.tsv   one line a night
//! ~/nightly-build/logs/        <date>.check.log, .repair.md, .repair.patch, .publish.log,
//!                              .calcvba.log, .addins.log, .rules.log, .differences.log
//! ~/nightly-build/libraries/   the packages of the libraries for other languages, from the last night
//! ~/nightly-build/linux-addins/  sources and builds of step 7; packages/ holds what add-in authors need
//! ~/nightly-build/CalcFunc-Evidence  every kept Excel answer, for step 8
//! ~/nightly-build/measured/    what step 8 found, for the Handbook: the reports, and `pin`, the commit that holds the lists
//! ```
//!
//! 1. Pull master, build the workspace and run every test, and compile every portable package for the browser (`check --all`).
//! 2. A test that fails is run once more alone. When all of them then pass, the night is green and
//!    the note names them.
//! 3. Otherwise one Claude run gets the failures and may commit a small repair. Everything is
//!    checked again; the repair is pushed only when that check passes, and dropped (kept as a
//!    patch in logs/) when it does not.
//! 4. After a pass, dnacalc.com is packed from exactly that commit, opened in a browser, published
//!    and compared with what was packed. `site publish --checked` asks the web server
//!    itself and puts the previous release back when it differs. A second look the way a visitor
//!    comes, through https://dnacalc.com, only reports. While the web server has another header file
//!    than the release, the release is packed and tried but waits for `--publish`.
//!
//! 5. Last, whatever DNA Calc's result, CalcVBA's master is tested in ~/nightly-build/CalcVBA:
//!    natively and as WebAssembly in Node (its GitHub checks are off). That result has a column
//!    of its own and holds nothing back. No repair is tried.
//!
//! 6. Then the C libraries and their packages for Python, .NET, PowerShell and JavaScript are built, installed and
//!    tried with every sample (libraries.rs). That has a column of its own too, and publishes nothing.
//!
//! 7. Then Excel-DNA and xlOil are built for Linux from their public sources with their samples, and the
//!    tests of recompiled add-ins run, which a plain `cargo test` leaves out (migration/linux-addins.sh).
//!    That has a column of its own and publishes nothing. It downloads .NET and the sources, so a file
//!    ~/nightly-build/addins.hold, whose first line says why, keeps it off.
//!
//! 8. Then DNA Calc is compared with every kept Excel answer (`cargo xtask differences measure`), and the
//!    lists of what differs are pushed. A column of its own; it holds nothing back. docs/maintenance/RESULTS.md says
//!    what happens to a difference.
//!
//! 9. After that the architecture rules, the licence ledger and the dependency ceiling are checked (`cargo xtask sweep`
//!    without its slow steps), with a column of its own that holds nothing back. Windows and the Mac are tested by the
//!    workflow `every-system` (docs/maintenance/EVERY_SYSTEM.md), not here.
//!
//! 10. Last the engine's work is counted for workbooks of eighteen shapes at three sizes (`bench --growth --counts`) and held
//!     against the recorded counts. Counts don't vary with the machine, so more of them is a change of the code. A column of
//!     its own that holds nothing back. Speed itself is measured elsewhere (docs/maintenance/TESTS.md).
//!
//! A red night files nothing here: the morning loose-ends run reads the line (AGENTS.md, "Red
//! master").
use crate::cargo::{self, Workspace};
use crate::check::{self, Failure, Options, Report};
use crate::libraries;
use crate::test_output;
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

pub const USAGE: &str = "usage: cargo xtask nightly [--no-repair] [--no-publish] | --commit <commit> [--hold] | --publish | --calcvba | --rules | --differences\n       (--commit takes that commit of master instead of its tip and repairs nothing; --hold packs and\n       tries the site but leaves the publish to --publish; --calcvba only tests CalcVBA,\n       --rules only checks the architecture rules, and\n       --differences only compares with Excel's kept answers; these four\n       put their result in the newest night)";
const HEADER: &str = "date\tcommit\tresult\tpassed\tfailed\tminutes\tnote\trepaired\tpublished\tcalcvba\tlibraries\taddins\tdifferences\trules\tgrowth";
const FREE_GB: u64 = 30;
/// CalcVBA's build output was 18 GB with debug information, which this build leaves out.
const CALCVBA_FREE_GB: u64 = 25;
/// Release builds for Linux, two Windows targets and WebAssembly.
const LIBRARIES_FREE_GB: u64 = 20;
/// .NET, both libraries, the samples and the test programs of four packages.
const ADDINS_FREE_GB: u64 = 25;
/// Two builds of the harness, and the reports of three comparisons.
const DIFFERENCES_FREE_GB: u64 = 25;
/// The harness, and the native-only packages checked for the browser.
const RULES_FREE_GB: u64 = 20;
/// The harness with the profile `perf`.
const GROWTH_FREE_GB: u64 = 15;
/// The work that `bench --growth --counts` counted when somebody last looked at it.
const GROWTH: &str = "docs/architecture/review-2026-12-engine/growth-counts.tsv";
/// What a comparison writes in the repository.
const MEASURED: [&str; 5] = [
    "crates/calc-func/witness-status.tsv",
    "crates/calc-func/class-status.tsv",
    "crates/calc-func/witness-differences.tsv",
    "crates/calc-func/differences.tsv",
    "docs/plan/RELEASES.md",
];
/// The tests that cannot pass as WebAssembly in Node, one name a line, in CalcVBA's repository.
const CALCVBA_KNOWN: &str = "scripts/run-wasm-known-failures.txt";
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
    /// CalcVBA's own tests that night: `passed <commit>: ...`, `failed <commit>: ...` or `-`.
    pub calcvba: String,
    /// The libraries' packages and samples: `passed: ...`, `failed: ...` or `-`.
    pub libraries: String,
    /// Excel-DNA and xlOil on Linux: `passed: ...`, `failed: ...` or `-`.
    pub addins: String,
    /// The comparison with Excel's kept answers: how many cases differ and how many are new, why it did not run, or `-`.
    pub differences: String,
    /// How many places break the architecture rules, by rule, or `-`.
    pub rules: String,
    /// Whether the engine's work grows with a workbook's size as it did: `passed`, the shapes that need more, or `-`.
    pub growth: String,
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
            clean(&self.calcvba),
            clean(&self.libraries),
            clean(&self.addins),
            clean(&self.differences),
            clean(&self.rules),
            clean(&self.growth),
        ]
        .join("\t")
    }

    /// Lines written before 22 December 2026 have seven columns, before the 24th nine, before the 25th ten,
    /// before the 26th eleven, before the 28th twelve,
    /// before the 29th thirteen, before 1 January 2027 fourteen.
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
            calcvba: rest(9),
            libraries: rest(10),
            addins: rest(11),
            differences: rest(12),
            rules: rest(13),
            growth: rest(14),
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
    fs::rename(&temp, path).map_err(|e| e.to_string())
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
        push(&self.root)
    }

    /// One `cargo xtask site` command, its output added to the night's publish log.
    fn site(&self, args: &[&str]) -> Result<(), String> {
        let out = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log("publish.log"))
            .map_err(|e| e.to_string())?;
        println!("NIGHTLY site {}", args.join(" "));
        let status = Command::new("cargo")
            .current_dir(&self.root)
            .args(["xtask", "site"])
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

    /// Packs dnacalc.com from the green commit and opens it in a browser. The result is the release.
    fn prepare(&self, sha: &str) -> Result<String, String> {
        git(&self.root, &["checkout", "-q", "--detach", sha])?;
        let result = self.site(&["pack", "content"]).and_then(|()| {
            let release = newest_release(&self.root.join("target/site/content"))?;
            self.site(&["smoke", "content", "--release", &release.to_string_lossy(), "--quick"])?;
            Ok(release.file_name().unwrap_or_default().to_string_lossy().into_owned())
        });
        git(&self.root, &["checkout", "-q", "master"])?;
        result
    }

    /// Publishes the release `prepare` made. The result is the release, and what a visitor would
    /// see differently.
    /// Whether the web server on this host still has another header file than the release. Then the live site can't pass
    /// its check, and a publish would only show it for a moment (26 December 2026). Installing the file is root's work.
    fn headers_are_old(&self, sha: &str) -> bool {
        let live = fs::read_to_string("/etc/caddy/dnacalc/headers.caddy");
        let own = git(&self.root, &["show", &format!("{sha}:deploy/caddy/headers.caddy")]);
        matches!((live, own), (Ok(live), Ok(own)) if !same_text(&live, &own))
    }

    /// Removes the build output, which is 16 to 45 GB on a host with little room. A release that waits for `--publish`
    /// stays until the next night.
    fn clear_target(&self) {
        let target = self.root.join("target");
        let kept = self.dir.join("ready-site");
        let site = target.join("site");
        let keep = self.night.published.starts_with("ready") && fs::rename(&site, &kept).is_ok();
        let _ = fs::remove_dir_all(&target);
        if keep {
            let _ = fs::create_dir_all(&target).and_then(|()| fs::rename(&kept, &site));
        }
    }

    fn publish(&self, sha: &str) -> Result<String, String> {
        git(&self.root, &["checkout", "-q", "--detach", sha])?;
        let result = newest_release(&self.root.join("target/site/content")).and_then(|release| {
            let path = release.to_string_lossy().into_owned();
            let nights = self.dir.join("nights.tsv").to_string_lossy().into_owned();
            self.site(&["publish", "content", "--release", &path, "--local", "--checked", &nights])?;
            let seen = self.site(&["verify", "content", "--url", "https://dnacalc.com/", "--release", &path]);
            Ok((release.file_name().unwrap_or_default().to_string_lossy().into_owned(), seen.is_ok()))
        });
        // The record of what is live is the only file a publish changes. Master may have a newer
        // one than the commit, so it is carried over by hand.
        let record = self.root.join("deploy/site/published.json");
        let live = fs::read(&record).map_err(|e| e.to_string())?;
        git(&self.root, &["checkout", "-q", "--", "deploy/site/published.json"])?;
        git(&self.root, &["checkout", "-q", "master"])?;
        if let Ok((release, _)) = &result {
            fs::write(&record, live).map_err(|e| e.to_string())?;
            git(&self.root, &["add", "deploy/site/published.json"])?;
            let message = format!(
                "dc-ysl: dnacalc.com serves {release} (nightly build)\n\nAgent-Log: dna-koderbot:{}",
                self.log("publish.log").display()
            );
            git(&self.root, &["commit", "-q", "-m", &message])?;
            self.push()?;
        }
        result.map(|(release, seen)| {
            if seen {
                release
            } else {
                format!("{release}; seen through https://dnacalc.com something differs (publish log)")
            }
        })
    }

    fn night(&mut self, commit: Option<&str>, repair: bool, publish: bool, hold: bool) -> Result<(), String> {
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
        if let Some(commit) = commit {
            sha = git(&self.root, &["rev-parse", "--verify", &format!("{commit}^{{commit}}")])?;
            git(&self.root, &["merge-base", "--is-ancestor", &sha, "origin/master"])
                .map_err(|_| format!("{commit} is not on origin/master"))?;
            git(&self.root, &["checkout", "-q", "--detach", &sha])?;
        }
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
        if commit.is_some() {
            git(&self.root, &["checkout", "-q", "master"])?;
        }
        self.night.result = if green { "green" } else { "red" }.into();
        if !green {
            self.night.note = names(&report);
        }
        self.night.minutes = self.clock.elapsed().as_secs() / 60;
        record(&nights, &self.night, true)?;
        if green && publish {
            let prepared = self.prepare(&sha);
            self.night.published = match prepared {
                Ok(release) if hold => format!("ready, not published: {release}"),
                Ok(release) if self.headers_are_old(&sha) => format!(
                    "ready, not published: {release}; the web server's headers.caddy is not this release's (install it, then --publish)"
                ),
                Ok(_) => self.publish(&sha).unwrap_or_else(|e| format!("not published: {e}")),
                Err(e) => format!("not published: {e}"),
            };
            record(&nights, &self.night, false)?;
        }
        Ok(())
    }
}

fn push(root: &Path) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..3 {
        if let Err(e) = git(root, &["pull", "--no-rebase", "--no-edit", "-q"]) {
            let _ = git(root, &["merge", "--abort"]); // half a merge would stop every later step, and the next night
            return Err(e);
        }
        match git(root, &["push", "-q", "origin", "master"]) {
            Ok(_) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Puts commits that the night could not push on a branch of their own, `unpushed-<date>`, so that master is origin's
/// again and the steps after them still run. Names the branch when there were any. Changed files are somebody's work.
fn set_aside(root: &Path, date: &str) -> Result<Option<String>, String> {
    if git(root, &["branch", "--show-current"])? != "master" || !git(root, &["status", "--porcelain"])?.is_empty() {
        return Err("the nightly clone is not a clean master".into());
    }
    git(root, &["fetch", "-q", "origin", "master"])?;
    if git(root, &["rev-list", "--count", "FETCH_HEAD..HEAD"])? == "0" {
        return Ok(None);
    }
    let branch = format!("unpushed-{date}");
    git(root, &["branch", "-f", &branch])?;
    git(root, &["reset", "--hard", "-q", "FETCH_HEAD"])?;
    Ok(Some(branch))
}

/// The comparison with Excel. When it fails, the clone goes back to where it was: a half-made merge or commit would stop
/// the next night.
fn differences(root: &Path, dir: &Path, log: &Path) -> Result<String, String> {
    let before = git(root, &["rev-parse", "HEAD"])?;
    let result = compare(root, dir, log);
    if result.is_err() {
        git(root, &["reset", "--hard", "-q", &before])?;
    }
    result
}

/// Puts the folder `new` in the place of `old`.
fn replace_folder(new: &Path, old: &Path) -> Result<(), String> {
    if old.exists() {
        fs::remove_dir_all(old).map_err(|e| format!("{}: {e}", old.display()))?;
    }
    fs::rename(new, old).map_err(|e| format!("{}: {e}", old.display()))
}

/// Compares master with every kept Excel answer, pushes the lists of what differs, and says how many cases that is.
fn compare(root: &Path, dir: &Path, log: &Path) -> Result<String, String> {
    let evidence = dir.join("CalcFunc-Evidence");
    if !evidence.join(".git").exists() {
        return Ok("-".into());
    }
    let free = free_gb()?;
    if free < DIFFERENCES_FREE_GB {
        return Ok(format!("did not run: only {free} GB free, {DIFFERENCES_FREE_GB} needed"));
    }
    git(&evidence, &["pull", "--ff-only", "-q"])?;
    git(root, &["pull", "--no-rebase", "--no-edit", "-q"])?;
    // Beside the last finished comparison, which the Handbook reads until this one has replaced it.
    let measured = dir.join("measured.new");
    let _ = fs::remove_dir_all(&measured);
    // Through cargo: the steps before this one can empty the target folder, and this program's own file with it.
    let mut command = Command::new("timeout");
    command.args(["3h", "cargo", "xtask", "differences", "measure"]).arg(&measured).env("CARGO_PROFILE_RELEASE_LTO", "false");
    let (code, text) = check::run_logged(root, &mut command, log)?;
    if code != Some(0) {
        git(root, &[&["checkout", "--"], &MEASURED[..]].concat())?;
        let last = text.lines().rfind(|l| !l.trim().is_empty() && !l.starts_with("END ")).unwrap_or_default();
        return Ok(format!("failed: {last}"));
    }
    let found = text.lines().rfind(|l| l.contains(" cases differ")).unwrap_or("no count was printed");
    let found = found.split(" (compared").next().unwrap_or_default().to_owned();
    git(root, &[&["add", "--"], &MEASURED[..]].concat())?;
    if !git(root, &["diff", "--cached", "--name-only"])?.is_empty() {
        git(root, &["commit", "-q", "-m", &format!("dc-1lmbf: the night's comparison with Excel's kept answers: {found}")])?;
    }
    let pin = git(root, &["rev-parse", "HEAD"])?;
    push(root)?;
    // Written last: the Handbook takes its figures from here once the commit is on master.
    fs::write(measured.join("pin"), pin).map_err(|e| e.to_string())?;
    replace_folder(&measured, &dir.join("measured"))?;
    Ok(found)
}

/// Tests CalcVBA's master and says how it went.
fn calcvba(dir: &Path, log: &Path) -> Result<String, String> {
    let root = dir.join("CalcVBA");
    if !root.join(".git").exists() {
        return Ok("-".into());
    }
    let free = free_gb()?;
    if free < CALCVBA_FREE_GB {
        return Ok(format!("did not run: only {free} GB free, {CALCVBA_FREE_GB} needed"));
    }
    git(&root, &["pull", "--ff-only", "-q"])?;
    let sha = git(&root, &["rev-parse", "HEAD"])?;
    let run = |args: &str| {
        // The shell only lifts the stack limit, which deep recursion under Node needs.
        let mut command = Command::new("timeout");
        command
            .args(["2h", "bash", "-c", "ulimit -s unlimited; exec cargo test $0"])
            .arg(args)
            // This process runs under DNA Calc's toolchain; CalcVBA uses the machine's own.
            .env_remove("RUSTUP_TOOLCHAIN")
            .env_remove("CARGO")
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("CARGO_PROFILE_TEST_DEBUG", "0")
            .env(
                "CARGO_TARGET_WASM32_WASIP1_RUNNER",
                format!("node --stack-size=3900 {}/scripts/run-wasm.mjs", root.display()),
            )
            .env(
                "CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS",
                "-Clink-arg=--export-table -Clink-arg=--growable-table",
            );
        check::run_logged(&root, &mut command, log)
    };
    let native = run("--workspace --no-fail-fast")?;
    let wasm = [
        run("-p calcvba-differential --test it --target wasm32-wasip1")?,
        run("-p calcvba-jit -p calcvba-host --tests --target wasm32-wasip1 --no-fail-fast")?,
    ];
    let known = fs::read_to_string(root.join(CALCVBA_KNOWN)).unwrap_or_default();
    let _ = fs::remove_dir_all(root.join("target"));
    Ok(calcvba_result(short(&sha), &native, &wasm, &known))
}

/// Makes and tries the packages of the libraries, and keeps them in the folder `libraries`.
fn libraries(root: &Path, dir: &Path) -> Result<String, String> {
    let free = free_gb()?;
    if free < LIBRARIES_FREE_GB {
        return Ok(format!("did not run: only {free} GB free, {LIBRARIES_FREE_GB} needed"));
    }
    let outcome = libraries::execute(&Workspace::load(root)?, false)?;
    if outcome.failed.is_empty() {
        let kept = dir.join("libraries");
        let _ = fs::remove_dir_all(&kept);
        fs::rename(root.join("target/libraries/packages"), &kept).map_err(|e| e.to_string())?;
    }
    Ok(outcome.line())
}

/// Builds the add-in libraries for Linux with their samples, and runs the tests that need them.
fn addins(root: &Path, dir: &Path, log: &Path) -> Result<String, String> {
    if let Ok(why) = fs::read_to_string(dir.join("addins.hold")) {
        return Ok(format!("did not run: held: {}", why.lines().next().unwrap_or_default()));
    }
    let free = free_gb()?;
    if free < ADDINS_FREE_GB {
        return Ok(format!(
            "did not run: only {free} GB free, {ADDINS_FREE_GB} needed"
        ));
    }
    let run = |step: &str| {
        let mut command = Command::new("timeout");
        command
            .args(["1h", "bash", "migration/linux-addins.sh", step])
            .env("LINUX_ADDINS", dir.join("linux-addins"))
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("CARGO_PROFILE_TEST_DEBUG", "0");
        check::run_logged(root, &mut command, log)
    };
    let built = run("build")?;
    if built.0 != Some(0) {
        return Ok(addins_result(&built, None));
    }
    Ok(addins_result(&built, Some(&run("test")?)))
}

/// Checks the architecture rules, the licence ledger and the dependency ceiling. `before` is the last night's result.
fn rules(root: &Path, log: &Path, before: &str) -> Result<String, String> {
    let free = free_gb()?;
    if free < RULES_FREE_GB {
        return Ok(format!("did not run: only {free} GB free, {RULES_FREE_GB} needed"));
    }
    let mut command = Command::new("timeout");
    command.args(["1h", "cargo", "xtask", "sweep"]);
    for slow in ["name-tables", "reader-fuzz", "wasm", "app-smoke", "acceptance", "release"] {
        command.args(["--skip", slow]);
    }
    Ok(rules_result(&check::run_logged(root, &mut command, log)?.1, before))
}

/// Counts what `cargo xtask sweep` found under each rule. Old findings stay until somebody repairs them, so a night
/// that has more than the one before says so.
fn rules_result(text: &str, before: &str) -> String {
    let Some((found, summary)) = text.split_once("\nSWEEP summary:") else {
        return "did not run to its end".into();
    };
    let mut counts: Vec<(&str, usize)> = Vec::new();
    let mut open = false;
    for line in found.lines() {
        if let Some(rest) = line.strip_prefix("SWEEP ") {
            open = false;
            if let Some(name) = rest.strip_prefix("failed architecture ").and_then(|rest| rest.split(':').next()) {
                counts.push((name, 0));
                open = true;
            }
        } else if open && line.starts_with("  ") {
            counts.last_mut().unwrap().1 += 1;
        }
    }
    for step in ["licence-ledger", "ceiling"] {
        if summary.contains(&format!("SWEEP failed {step} ")) {
            counts.push((step, 1));
        }
    }
    let total: usize = counts.iter().map(|(_, count)| count).sum();
    if total == 0 {
        return if summary.contains("SWEEP failed") { "failed: see the log" } else { "passed" }.into();
    }
    let list: Vec<String> = counts.iter().map(|(name, count)| format!("{name} {count}")).collect();
    let last = if before == "passed" { Some(0) } else { before.split(' ').next().and_then(|n| n.parse().ok()) };
    let more = match last {
        Some(last) if total > last => format!("; {} more than the night before", total - last),
        _ => String::new(),
    };
    format!("{total} findings: {}{more}", list.join(", "))
}

/// Counts the engine's work and names the shapes that need more than recorded.
fn growth(root: &Path, log: &Path) -> Result<String, String> {
    let free = free_gb()?;
    if free < GROWTH_FREE_GB {
        return Ok(format!("did not run: only {free} GB free, {GROWTH_FREE_GB} needed"));
    }
    let out = root.join("target/growth");
    let mut command = Command::new("timeout");
    command.args(["2h", "cargo", "xtask", "bench", "--growth", "--counts", "--out"]).arg(&out);
    let (code, _) = check::run_logged(root, &mut command, log)?;
    let read = |path: PathBuf| fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
    let result = growth_result(&read(root.join(GROWTH))?, &read(out.join("counts.tsv"))?);
    Ok(if code == Some(0) || result != "passed" { result } else { "failed: see the log".into() })
}

/// The cells visited and the formulas compiled by shape, size and calculation.
fn growth_work(text: &str) -> BTreeMap<String, [u64; 2]> {
    text.lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let sum = |first: usize| fields.iter().skip(first).step_by(2).filter_map(|n| n.parse::<u64>().ok()).sum();
            (fields.iter().take(3).copied().collect::<Vec<_>>().join(" "), [sum(5), sum(6)])
        })
        .collect()
}

/// More than a tenth more work counts, and only from a thousand cells or formulas on.
fn growth_result(recorded: &str, tonight: &str) -> String {
    let tonight = growth_work(tonight);
    let mut worse = Vec::new();
    let mut missing = Vec::new();
    for (key, before) in growth_work(recorded) {
        let Some(now) = tonight.get(&key) else {
            missing.push(key);
            continue;
        };
        for (what, before, now) in [("visited", before[0], now[0]), ("compiled", before[1], now[1])] {
            if now > before + before / 10 + 1000 {
                worse.push(format!("{key} {what} {now} instead of {before}"));
            }
        }
    }
    let mut said = Vec::new();
    if !worse.is_empty() {
        said.push(format!("{} need more work: {}", worse.len(), worse.iter().take(5).cloned().collect::<Vec<_>>().join(", ")));
    }
    if !missing.is_empty() {
        said.push(format!("{} not counted, the first {}", missing.len(), missing[0]));
    }
    if said.is_empty() { "passed".into() } else { said.join("; ") }
}

type Ran = (Option<i32>, String);

fn addins_result(built: &Ran, tested: Option<&Ran>) -> String {
    let Some((code, text)) = tested else {
        let last = built
            .1
            .lines()
            .rfind(|l| !l.trim().is_empty() && !l.starts_with("END "))
            .unwrap_or_default();
        return format!("failed: did not build: {last}");
    };
    // `samples.py` writes a line for each sample.
    let samples = |state: &str| -> Vec<&str> {
        let state = format!("\t{state}\t");
        built
            .1
            .lines()
            .filter_map(|l| Some(l.split_once(&state)?.0))
            .collect()
    };
    let mut wrong: Vec<String> = samples("failed")
        .iter()
        .map(|name| format!("sample {name} does not build"))
        .collect();
    // Add-ins write into the middle of a line, so only the list of failures at the end gives whole names.
    let mut names: Vec<&str> = text
        .lines()
        .skip_while(|l| *l != "failures:")
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| !l.contains(' '))
        .collect();
    names.sort_unstable();
    names.dedup();
    if *code != Some(0) && names.is_empty() {
        wrong.push("the tests did not build or stopped".to_owned());
    }
    wrong.extend(names.iter().map(|name| (*name).to_owned()));
    if wrong.is_empty() {
        let passed: u64 = text
            .lines()
            .filter_map(|l| {
                l.strip_prefix("test result: ok. ")?
                    .split_once(" passed")?
                    .0
                    .parse::<u64>()
                    .ok()
            })
            .sum();
        format!(
            "passed: {passed} tests, {} samples built",
            samples("built").len()
        )
    } else {
        format!("failed: {}", wrong.join(", "))
    }
}

fn calcvba_result(commit: &str, native: &Ran, wasm: &[Ran], known: &str) -> String {
    let known: Vec<&str> = known
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let mut wrong = Vec::new();
    let failed: Vec<&str> = native
        .1
        .lines()
        .filter_map(|l| l.strip_prefix("test ")?.strip_suffix(" ... FAILED"))
        .collect();
    if failed.is_empty() && native.0 != Some(0) {
        wrong.push("the native tests did not build or stopped".to_owned());
    }
    wrong.extend(failed.iter().map(|name| (*name).to_owned()));

    let (mut passed, mut now_pass) = (0, known.clone());
    for (code, text) in wasm {
        // run-wasm.mjs ends each test program with `<n> tests: <n> passed, ...`.
        let sums: Vec<u64> = text
            .lines()
            .filter_map(|l| l.split_once(" tests: ")?.1.split_once(" passed, ")?.0.parse().ok())
            .collect();
        let failed: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("FAILED ")).collect();
        if sums.is_empty() || (*code != Some(0) && failed.is_empty()) {
            wrong.push("the WebAssembly tests did not build or stopped".to_owned());
            now_pass.clear();
        }
        passed += sums.iter().sum::<u64>();
        now_pass.retain(|name| !failed.contains(name));
        wrong.extend(
            failed
                .iter()
                .filter(|name| !known.contains(name))
                .map(|name| format!("WebAssembly {name}")),
        );
    }
    let mut out = if wrong.is_empty() {
        let native = test_output::summarize(&native.1).counts.passed;
        format!("passed {commit}: {native} native and {passed} WebAssembly tests")
    } else {
        let more = wrong.len().saturating_sub(4);
        wrong.truncate(4);
        if more > 0 {
            wrong.push(format!("and {more} more"));
        }
        format!("failed {commit}: {}", wrong.join(", "))
    };
    if !now_pass.is_empty() {
        out += &format!("; passes now, take it off the list: {}", now_pass.join(", "));
    }
    out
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

/// The same text, whatever its line ends and what blank lines follow it.
fn same_text(a: &str, b: &str) -> bool {
    a.trim_end().lines().eq(b.trim_end().lines())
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

/// The newest result of the rules from a night before the last line.
fn rules_before(nights: &Path) -> Result<String, String> {
    let nights = read_nights(nights)?;
    let found = |night: &&Night| night.rules == "passed" || night.rules.contains(" findings: ");
    Ok(nights.iter().rev().skip(1).find(found).map(|night| night.rules.clone()).unwrap_or_default())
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
    fs::create_dir_all(dir.join("logs")).map_err(|e| e.to_string())?;
    let lock = File::create(dir.join("nightly.lock")).map_err(|e| e.to_string())?;
    if lock.try_lock().is_err() {
        return Err("a nightly build is already running".into());
    }
    if raw.iter().any(|a| a == "--calcvba") {
        let mut night = read_nights(&nights)?.pop().ok_or("no night is recorded")?;
        let log = dir.join("logs").join(format!("{}.calcvba.log", night.date));
        night.calcvba = calcvba(&dir, &log)?;
        println!("NIGHTLY calcvba {}", night.calcvba);
        return record(&nights, &night, false);
    }
    if raw.iter().any(|a| a == "--rules") {
        let mut night = read_nights(&nights)?.pop().ok_or("no night is recorded")?;
        let log = dir.join("logs").join(format!("{}.rules.log", night.date));
        night.rules = rules(&root, &log, &rules_before(&nights)?)?;
        println!("NIGHTLY rules {}", night.rules);
        return record(&nights, &night, false);
    }
    if raw.iter().any(|a| a == "--differences") {
        let mut night = read_nights(&nights)?.pop().ok_or("no night is recorded")?;
        let log = dir.join("logs").join(format!("{}.differences.log", night.date));
        night.differences = differences(&root, &dir, &log)?;
        println!("NIGHTLY differences {}", night.differences);
        return record(&nights, &night, false);
    }
    if raw.iter().any(|a| a == "--publish") {
        let night = read_nights(&nights)?.pop().ok_or("no night is recorded")?;
        if night.result != "green" || !night.published.starts_with("ready") {
            return Err("the newest night has no release that is ready".into());
        }
        git(&root, &["pull", "--no-rebase", "--no-edit", "-q"])?;
        let sha = git(&root, &["rev-parse", &night.commit])?;
        let mut run = Run { night, root, dir, clock: Instant::now() };
        let result = run.publish(&sha);
        run.night.published = result.clone().unwrap_or_else(|e| format!("not published: {e}"));
        println!("NIGHTLY published {}", run.night.published);
        record(&nights, &run.night, false)?;
        return result.map(|_| ());
    }
    let date = cargo::output(Command::new("date").arg("+%F"))?;
    let mut run = Run {
        night: Night {
            date: cargo::text(&date.stdout).trim().into(),
            commit: short(&git(&root, &["rev-parse", "HEAD"])?).into(),
            repaired: "-".into(),
            published: "-".into(),
            calcvba: "-".into(),
            libraries: "-".into(),
            addins: "-".into(),
            differences: "-".into(),
            rules: "-".into(),
            growth: "-".into(),
            ..Default::default()
        },
        root,
        dir,
        clock: Instant::now(),
    };
    let has = |flag: &str| raw.iter().any(|a| a == flag);
    let commit = raw.iter().skip_while(|a| *a != "--commit").nth(1).map(String::as_str);
    let hold = has("--hold");
    let result = run.night(commit, !has("--no-repair") && commit.is_none(), !has("--no-publish"), hold);
    if let Err(e) = &result {
        run.night.result = "error".into();
        run.night.note = e.clone();
        run.night.minutes = run.clock.elapsed().as_secs() / 60;
        record(&nights, &run.night, true)?;
    }
    if hold {
        return result; // --publish needs the packed release; the next night removes it
    }
    run.clear_target();
    run.night.calcvba = calcvba(&run.dir, &run.log("calcvba.log"))
        .unwrap_or_else(|e| format!("did not run: {e}"));
    record(&nights, &run.night, false)?;
    run.night.libraries = libraries(&run.root, &run.dir).unwrap_or_else(|e| format!("failed: {e}"));
    record(&nights, &run.night, false)?;
    run.clear_target();
    run.night.addins = addins(&run.root, &run.dir, &run.log("addins.log"))
        .unwrap_or_else(|e| format!("did not run: {e}"));
    record(&nights, &run.night, false)?;
    run.clear_target();
    // Whatever the tests said: the figures name the commit they were taken at, and a missed night leaves old ones standing.
    if run.night.result != "skipped" {
        let aside = set_aside(&run.root, &run.night.date);
        if let Ok(Some(branch)) = &aside {
            run.night.note += &format!("; what could not be pushed is on the branch {branch} of the nightly clone");
        }
        run.night.differences = aside
            .and_then(|_| differences(&run.root, &run.dir, &run.log("differences.log")))
            .unwrap_or_else(|e| format!("did not run: {e}"));
        record(&nights, &run.night, false)?;
        run.clear_target();
    }
    // Last, so that it can't delay the Handbook, which takes the comparison's figures at 05:17.
    run.night.rules = rules_before(&nights)
        .and_then(|before| rules(&run.root, &run.log("rules.log"), &before))
        .unwrap_or_else(|e| format!("did not run: {e}"));
    record(&nights, &run.night, false)?;
    run.clear_target();
    run.night.growth = growth(&run.root, &run.log("growth.log")).unwrap_or_else(|e| format!("did not run: {e}"));
    record(&nights, &run.night, false)?;
    run.clear_target();
    result
}

pub fn run(raw: &[String]) -> ExitCode {
    let args: Vec<&str> = raw.iter().map(String::as_str).collect();
    let known = match args.as_slice() {
        ["--calcvba"] | ["--publish"] | ["--rules"] | ["--differences"] => true,
        ["--commit", commit, rest @ ..] => {
            commit.len() >= 9 && commit.chars().all(|c| c.is_ascii_hexdigit()) && matches!(rest, [] | ["--hold"])
        }
        rest => rest.iter().all(|a| ["--no-repair", "--no-publish"].contains(a)),
    };
    if !known {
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
            calcvba: "passed 47d356512: 5444 native and 1324 WebAssembly tests".into(),
            libraries: "failed: C# guide; not run: PowerShell (no pwsh)".into(),
            addins: "passed: 25 tests, 22 samples built".into(),
            differences: "191 cases differ, 2 of them new".into(),
            rules: "2 findings: os-imports 2".into(),
            growth: "passed".into(),
        };
        let read = Night::parse(&night.line()).unwrap();
        assert_eq!(read.note, "a tab and a newline");
        assert_eq!(read.published, night.published);
        assert_eq!(read.calcvba, night.calcvba);
        assert_eq!(read.libraries, night.libraries);
        assert_eq!(read.addins, night.addins);
        assert_eq!(read.differences, night.differences);
        assert_eq!(read.rules, night.rules);
        assert_eq!(read.growth, night.growth);
        let old = Night::parse("2026-12-20\td1a8e99ee\tred\t1\t0\t14\t-").unwrap();
        assert_eq!((old.repaired.as_str(), old.published.as_str()), ("-", "-"));
        assert!(Night::parse(HEADER).is_none());
    }

    #[test]
    fn work_that_grew_is_named_and_the_recorded_counts_can_be_read() {
        let head = "shape\trung\tcalculation\tchecked\tcertified\ta_visited\ta_compiled\tb_visited\tb_compiled\n";
        let recorded = format!("{head}chain\t4000\tfirst\t4000\t4000\t8000\t1\t12000\t0\n");
        assert_eq!(growth_result(&recorded, &recorded), "passed");
        let little = recorded.replace("12000", "14000");
        assert_eq!(growth_result(&recorded, &little), "passed");
        let much = recorded.replace("12000", "24000");
        assert_eq!(
            growth_result(&recorded, &much),
            "1 need more work: chain 4000 first visited 32000 instead of 20000"
        );
        assert_eq!(growth_result(&recorded, head), "1 not counted, the first chain 4000 first");
        let kept = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(GROWTH)).unwrap();
        assert!(growth_work(&kept).len() > 100);
    }

    #[test]
    fn a_header_file_differs_by_its_lines_only() {
        assert!(same_text("a\r\nb\r\n", "a\nb"));
        assert!(!same_text("a\nb\n", "a\nc\n"));
    }

    #[test]
    fn the_addins_line_names_what_failed() {
        let built = (
            Some(0),
            "Async\tbuilt\t/x/Async.xll\nRtd\tbuilt\t/x/Rtd.xll\nEND exit Some(0)\n".to_owned(),
        );
        let green = (Some(0), "test a ... said by an add-in\nok\ntest result: ok. 2 passed; 0 failed\ntest result: ok. 3 passed; 0 failed\n".to_owned());
        assert_eq!(
            addins_result(&built, Some(&green)),
            "passed: 5 tests, 2 samples built"
        );
        let red = (Some(1), "failures:\n\n---- a::b stdout ----\n    left: 1\n\nfailures:\n    a::b\n\ntest result: FAILED. 0 passed; 1 failed\n".to_owned());
        assert_eq!(addins_result(&built, Some(&red)), "failed: a::b");
        let broken = (
            Some(1),
            "xlOil needs numpy for /usr/bin/python3\nEND exit Some(1)\n".to_owned(),
        );
        assert_eq!(
            addins_result(&broken, None),
            "failed: did not build: xlOil needs numpy for /usr/bin/python3"
        );
    }

    #[test]
    fn the_rules_line_counts_findings_and_says_when_they_grew() {
        let text = "SWEEP running architecture\n  noise\nSWEEP failed architecture dependencies: 45 rules\n  one\nSWEEP failed architecture os-imports: files\n  two\n  three\nSWEEP passed architecture views: 8\nSWEEP running ceiling\nSWEEP summary:\nSWEEP failed architecture (0 min 1 s): x\nSWEEP failed ceiling (0 min 1 s): y\n";
        let line = "4 findings: dependencies 1, os-imports 2, ceiling 1";
        assert_eq!(rules_result(text, ""), line);
        assert_eq!(rules_result(text, "4 findings: x 4"), line);
        assert_eq!(rules_result(text, "1 findings: x 1"), format!("{line}; 3 more than the night before"));
        assert_eq!(rules_result("a\nSWEEP summary:\nSWEEP passed architecture\n", line), "passed");
        assert_eq!(rules_result("a\n", line), "did not run to its end");
    }

    #[test]
    fn calcvba_failures_are_held_against_the_known_ones() {
        let native = (Some(0), "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n".to_owned());
        let first = (Some(1), "FAILED a::known\n5 tests: 4 passed, 1 failed, 0 ignored\n".to_owned());
        let second = (Some(0), "2 tests: 2 passed, 0 failed, 0 ignored\n".to_owned());
        let wasm = [first, second];
        let say = |native: &Ran, wasm: &[Ran], known| calcvba_result("abc", native, wasm, known);
        assert_eq!(
            say(&native, &wasm, "# why\na::known\n"),
            "passed abc: 3 native and 6 WebAssembly tests"
        );
        assert_eq!(say(&native, &wasm, ""), "failed abc: WebAssembly a::known");
        assert!(say(&native, &wasm, "a::known\nb::fixed").ends_with("off the list: b::fixed"));
        let red = (Some(101), "test x::y ... FAILED\n".to_owned());
        assert_eq!(say(&red, &wasm, "a::known"), "failed abc: x::y");
        let broken = (Some(101), "error: could not compile\n".to_owned());
        assert!(say(&broken, &wasm, "a::known").contains("native tests did not build"));
        let none = [broken];
        assert_eq!(
            say(&native, &none, "a::known"),
            "failed abc: the WebAssembly tests did not build or stopped"
        );
    }

    #[test]
    fn a_commit_that_conflicts_is_set_aside_and_master_is_origins_again() {
        let dir = std::env::temp_dir().join(format!("xtask-nightly-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (night, other) = (dir.join("night"), dir.join("other"));
        git(&dir, &["init", "-q", "--bare", "-b", "master", "origin"]).unwrap();
        let clone = |name: &str| {
            git(&dir, &["clone", "-q", "origin", name]).unwrap();
            let root = dir.join(name);
            git(&root, &["symbolic-ref", "HEAD", "refs/heads/master"]).unwrap();
            git(&root, &["config", "user.name", "Fixture"]).unwrap();
            git(&root, &["config", "user.email", "fixture@example.invalid"]).unwrap();
        };
        let commit = |root: &Path, text: &str| {
            fs::write(root.join("file"), text).unwrap();
            git(root, &["add", "file"]).unwrap();
            git(root, &["commit", "-q", "-m", text]).unwrap();
        };
        clone("other");
        commit(&other, "base");
        git(&other, &["push", "-q", "origin", "master"]).unwrap();
        clone("night");
        git(&night, &["pull", "-q", "origin", "master"]).unwrap();
        git(&night, &["branch", "-q", "--set-upstream-to", "origin/master"]).unwrap();
        assert_eq!(set_aside(&night, "2026-12-27"), Ok(None));

        commit(&night, "repair");
        commit(&other, "newer");
        git(&other, &["push", "-q", "origin", "master"]).unwrap();
        let said = push(&night).unwrap_err();
        assert!(said.contains("CONFLICT"), "{said}");
        assert_eq!(git(&night, &["status", "--porcelain"]).unwrap(), "");
        assert_eq!(set_aside(&night, "2026-12-27"), Ok(Some("unpushed-2026-12-27".into())));
        assert_eq!(fs::read_to_string(night.join("file")).unwrap(), "newer");
        assert_eq!(git(&night, &["show", "unpushed-2026-12-27:file"]).unwrap(), "repair");

        fs::write(night.join("file"), "somebody's work").unwrap();
        assert!(set_aside(&night, "2026-12-28").is_err());
        assert_eq!(fs::read_to_string(night.join("file")).unwrap(), "somebody's work");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_finished_comparison_takes_the_place_of_the_last_one() {
        let dir = std::env::temp_dir().join(format!("xtask-measured-{}", std::process::id()));
        let (new, old) = (dir.join("measured.new"), dir.join("measured"));
        for text in ["first", "second"] {
            fs::create_dir_all(&new).unwrap();
            fs::write(new.join("pin"), text).unwrap();
            replace_folder(&new, &old).unwrap();
            assert_eq!(fs::read_to_string(old.join("pin")).unwrap(), text);
            assert!(!new.exists());
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
