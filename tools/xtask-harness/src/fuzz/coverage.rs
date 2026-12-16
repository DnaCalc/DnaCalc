//! Per-function fuzz coverage aggregation from sweep records (`dc-ztvv.26.3`).
//!
//! Reads completed live sweep records written by `cargo xtask fuzz` (standalone runs) and
//! `cargo xtask fuzz sweep` (numbered run directories with `done.json` + `<attempt>/summary.json`),
//! and the visit log of `cargo xtask fuzz deep` (`progress.tsv` and `found.tsv` in its `--out-dir`,
//! dc-la6op: deep replaced the sweep on 2026-12-10),
//! resolves open vs closed cluster status against `.beads/issues.jsonl` using the same
//! `dnacalc-fuzz:<sha256>` identity as `fuzz::sweep`, and writes `crates/calc-func/fuzz-status.tsv`.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

pub const USAGE: &str = "cargo xtask fuzz coverage [--records <dir>]... [--deep <dir>] [--beads <issues.jsonl>] [--out <tsv>] [--merge]";
pub const FUZZ_STATUS_PATH: &str = "crates/calc-func/fuzz-status.tsv";
pub const FUZZ_STATUS_HEADER: &str = "function\tsweeps\tcases_swept\tmatched\tfailed\tharness_faults\tregions_covered\tregions_total\tfrontiers_mapped\topen_clusters\tlast_sweep_date\tlast_sweep_commit\tstatus_note";

/// One per-function row in `crates/calc-func/fuzz-status.tsv`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuzzCoverageRow {
    pub function: String,
    pub sweeps: u64,
    pub cases_swept: u64,
    pub matched: u64,
    pub failed: u64,
    pub harness_faults: u64,
    pub regions_covered: u64,
    pub regions_total: u64,
    pub frontiers_mapped: u64,
    pub open_clusters: u64,
    pub last_sweep_date: String,
    pub last_sweep_commit: String,
    pub status_note: String,
}

fn sanitize_status_note(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '\t' | '\r' | '\n' => ' ',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "-".to_owned()
    } else if trimmed.len() > 240 {
        let mut end = 240;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &trimmed[..end])
    } else {
        trimmed.to_owned()
    }
}

#[derive(Debug)]
struct Options {
    records: Vec<PathBuf>,
    deep: Option<PathBuf>,
    beads: Option<PathBuf>,
    out: PathBuf,
    merge: bool,
}

impl Options {
    fn parse(raw: &[String]) -> Result<Self, String> {
        let mut records = Vec::new();
        let mut deep = None;
        let mut beads = None;
        let mut out = PathBuf::from(FUZZ_STATUS_PATH);
        let mut merge = false;
        let mut it = raw.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--merge" => merge = true,
                "--records" => {
                    let val = it.next().ok_or("--records needs a directory")?;
                    records.push(PathBuf::from(val));
                }
                "--deep" => {
                    let val = it.next().ok_or("--deep needs a directory")?;
                    deep = Some(PathBuf::from(val));
                }
                "--beads" => {
                    let val = it.next().ok_or("--beads needs a path")?;
                    beads = Some(PathBuf::from(val));
                }
                "--out" => {
                    let val = it.next().ok_or("--out needs a path")?;
                    out = PathBuf::from(val);
                }
                other => return Err(format!("unknown coverage option {other}")),
            }
        }
        if records.is_empty() && deep.is_none() {
            return Err("at least one --records <dir> or --deep <dir> is required".into());
        }
        Ok(Self {
            records,
            deep,
            beads,
            out,
            merge,
        })
    }
}

/// Stable external reference for a fuzz cluster, matching `fuzz::sweep::new_cluster_issues`.
pub fn cluster_external_ref(function: &str, key: &str) -> String {
    format!(
        "dnacalc-fuzz:{}",
        calc_verdict::sha256_hex(format!("{function}\n{key}").as_bytes())
    )
}

/// Parse `crates/calc-func/fuzz-status.tsv` into sorted rows.
pub fn parse_tsv(contents: &str) -> Result<Vec<FuzzCoverageRow>, String> {
    let mut lines = contents
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    let header_line = lines.next().ok_or("missing fuzz-status.tsv header")?;
    let headers: Vec<&str> = header_line.split('\t').collect();
    let col = |name: &str| {
        headers
            .iter()
            .position(|h| *h == name)
            .ok_or_else(|| format!("fuzz-status.tsv: missing {name} column"))
    };
    let idx_fn = col("function")?;
    let idx_sweeps = col("sweeps")?;
    let idx_swept = col("cases_swept")?;
    let idx_matched = col("matched")?;
    let idx_failed = col("failed")?;
    let idx_harness_faults = headers.iter().position(|h| *h == "harness_faults");
    let idx_reg_cov = col("regions_covered")?;
    let idx_reg_tot = col("regions_total")?;
    let idx_frontiers = col("frontiers_mapped")?;
    let idx_clusters = col("open_clusters")?;
    let idx_date = col("last_sweep_date")?;
    let idx_commit = col("last_sweep_commit")?;
    let idx_status_note = headers.iter().position(|h| *h == "status_note");

    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for (line_no, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let str_at = |idx: usize, label: &str| -> Result<String, String> {
            fields
                .get(idx)
                .map(|s| (*s).trim().to_owned())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("fuzz-status.tsv line {}: missing {label}", line_no + 2))
        };
        let u64_at = |idx: usize, label: &str| -> Result<u64, String> {
            str_at(idx, label)?
                .parse::<u64>()
                .map_err(|e| format!("fuzz-status.tsv line {}: invalid {label}: {e}", line_no + 2))
        };
        let function = str_at(idx_fn, "function")?.to_ascii_uppercase();
        if !seen.insert(function.clone()) {
            return Err(format!("fuzz-status.tsv: duplicate function {function}"));
        }
        let cases_swept = u64_at(idx_swept, "cases_swept")?;
        let matched = u64_at(idx_matched, "matched")?;
        let failed = u64_at(idx_failed, "failed")?;
        let harness_faults = match idx_harness_faults {
            Some(idx) => u64_at(idx, "harness_faults")?,
            None => 0,
        };
        if matched.saturating_add(failed) != cases_swept {
            return Err(format!(
                "fuzz-status.tsv line {} ({function}): matched ({matched}) + failed ({failed}) != cases_swept ({cases_swept})",
                line_no + 2
            ));
        }
        if harness_faults > failed {
            return Err(format!(
                "fuzz-status.tsv line {} ({function}): harness_faults ({harness_faults}) > failed ({failed})",
                line_no + 2
            ));
        }
        let regions_covered = u64_at(idx_reg_cov, "regions_covered")?;
        let regions_total = u64_at(idx_reg_tot, "regions_total")?;
        if regions_covered > regions_total {
            return Err(format!(
                "fuzz-status.tsv line {} ({function}): regions_covered ({regions_covered}) > regions_total ({regions_total})",
                line_no + 2
            ));
        }
        let status_note = match idx_status_note {
            Some(idx) => fields
                .get(idx)
                .map(|s| sanitize_status_note(s))
                .unwrap_or_else(|| "-".to_owned()),
            None => "-".to_owned(),
        };
        rows.push(FuzzCoverageRow {
            function,
            sweeps: u64_at(idx_sweeps, "sweeps")?,
            cases_swept,
            matched,
            failed,
            harness_faults,
            regions_covered,
            regions_total,
            frontiers_mapped: u64_at(idx_frontiers, "frontiers_mapped")?,
            open_clusters: u64_at(idx_clusters, "open_clusters")?,
            last_sweep_date: str_at(idx_date, "last_sweep_date")?,
            last_sweep_commit: str_at(idx_commit, "last_sweep_commit")?,
            status_note,
        });
    }
    rows.sort_by(|a, b| a.function.cmp(&b.function));
    Ok(rows)
}

/// Format rows deterministically in canonical TSV order.
pub fn format_tsv(rows: &[FuzzCoverageRow]) -> String {
    let mut sorted = rows.to_vec();
    sorted.sort_by(|a, b| a.function.cmp(&b.function));
    let mut out = String::from(FUZZ_STATUS_HEADER);
    out.push('\n');
    for r in &sorted {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            r.function,
            r.sweeps,
            r.cases_swept,
            r.matched,
            r.failed,
            r.harness_faults,
            r.regions_covered,
            r.regions_total,
            r.frontiers_mapped,
            r.open_clusters,
            r.last_sweep_date,
            r.last_sweep_commit,
            sanitize_status_note(&r.status_note),
        ));
    }
    out
}

#[derive(Default)]
struct BeadsIndex {
    status_by_id: BTreeMap<String, String>,
    ext_ref_by_id: BTreeMap<String, String>,
    status_by_ext_ref: BTreeMap<String, String>,
    open_fuzz_refs_by_func: BTreeMap<String, BTreeSet<String>>,
}

impl BeadsIndex {
    fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut index = Self::default();
        for (line_no, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let item: Value = serde_json::from_str(trimmed)
                .map_err(|e| format!("{}:{}: {e}", path.display(), line_no + 1))?;
            let status = item["status"].as_str().unwrap_or("open").to_owned();
            let is_open = !matches!(status.as_str(), "closed" | "tombstone");
            if let Some(id) = item["id"].as_str() {
                index.status_by_id.insert(id.to_owned(), status.clone());
                if let Some(ext) = item["external_ref"].as_str() {
                    index.ext_ref_by_id.insert(id.to_owned(), ext.to_owned());
                }
            }
            if let Some(ext) = item["external_ref"].as_str() {
                let replace = match index.status_by_ext_ref.get(ext) {
                    None => true,
                    Some(prev) => matches!(prev.as_str(), "closed" | "tombstone") && is_open,
                };
                if replace {
                    index.status_by_ext_ref.insert(ext.to_owned(), status.clone());
                }
                if is_open
                    && ext.starts_with("dnacalc-fuzz:")
                    && item["labels"]
                        .as_array()
                        .is_some_and(|labels| labels.iter().any(|l| l.as_str() == Some("fuzz-sweep-cluster")))
                    && let Some(title) = item["title"].as_str()
                    && let Some(rest) = title.strip_prefix("Fuzz discrepancy: ")
                    && let Some(func) = rest.split_whitespace().next()
                {
                    index
                        .open_fuzz_refs_by_func
                        .entry(func.to_ascii_uppercase())
                        .or_default()
                        .insert(ext.to_owned());
                }
            }
        }
        Ok(index)
    }

    fn is_tracked(&self, external_ref: &str, explicit_bead: Option<&str>) -> bool {
        self.status_by_ext_ref.contains_key(external_ref)
            || explicit_bead.is_some_and(|id| self.status_by_id.contains_key(id))
    }

    fn is_closed(&self, external_ref: &str, explicit_bead: Option<&str>) -> bool {
        if let Some(status) = self.status_by_ext_ref.get(external_ref) {
            return matches!(status.as_str(), "closed" | "tombstone");
        }
        if let Some(bead_id) = explicit_bead
            && let Some(status) = self.status_by_id.get(bead_id)
        {
            return matches!(status.as_str(), "closed" | "tombstone");
        }
        false
    }
}

enum DiscoveredEntry {
    Summary(DiscoveredRecord),
    GaveUp(PathBuf),
}

struct DiscoveredRecord {
    summary_path: PathBuf,
    spec_path: Option<PathBuf>,
    frontiers_path: Option<PathBuf>,
    attempt_path: Option<PathBuf>,
    recipe_path: Option<PathBuf>,
    done_finished_utc: Option<String>,
}

fn discover_records(dir: &Path, out: &mut Vec<DiscoveredEntry>) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("{}: not a directory", dir.display()));
    }
    let done_path = dir.join("done.json");
    if done_path.is_file() {
        let done_text =
            fs::read_to_string(&done_path).map_err(|e| format!("{}: {e}", done_path.display()))?;
        let done: Value = serde_json::from_str(&done_text)
            .map_err(|e| format!("{}: {e}", done_path.display()))?;
        let attempt = done["attempt"]
            .as_u64()
            .ok_or_else(|| format!("{}: missing numeric attempt", done_path.display()))?;
        let attempt_dir = dir.join(format!("{attempt:08}"));
        let summary_path = attempt_dir.join("summary.json");
        if !summary_path.is_file() {
            return Err(format!(
                "{}: completed sweep missing {}",
                done_path.display(),
                summary_path.display()
            ));
        }
        let spec_path = attempt_dir.join("spec.json");
        let frontiers_path = attempt_dir.join("frontiers.json");
        let attempt_path = attempt_dir.join("attempt.json");
        let recipe_path = attempt_dir.join("recipe.json");
        out.push(DiscoveredEntry::Summary(DiscoveredRecord {
            summary_path,
            spec_path: spec_path.is_file().then_some(spec_path),
            frontiers_path: frontiers_path.is_file().then_some(frontiers_path),
            attempt_path: attempt_path.is_file().then_some(attempt_path),
            recipe_path: recipe_path.is_file().then_some(recipe_path),
            done_finished_utc: done["finished_utc"].as_str().map(str::to_owned),
        }));
        return Ok(());
    }
    let gave_up_path = dir.join("gave_up.json");
    if gave_up_path.is_file() {
        out.push(DiscoveredEntry::GaveUp(gave_up_path));
        return Ok(());
    }
    let summary_path = dir.join("summary.json");
    if summary_path.is_file() {
        let spec_path = dir.join("spec.json");
        let frontiers_path = dir.join("frontiers.json");
        let attempt_path = dir.join("attempt.json");
        let recipe_path = dir.join("recipe.json");
        out.push(DiscoveredEntry::Summary(DiscoveredRecord {
            summary_path,
            spec_path: spec_path.is_file().then_some(spec_path),
            frontiers_path: frontiers_path.is_file().then_some(frontiers_path),
            attempt_path: attempt_path.is_file().then_some(attempt_path),
            recipe_path: recipe_path.is_file().then_some(recipe_path),
            done_finished_utc: None,
        }));
    } else if dir.join("recipe.json").is_file() {
        // Incomplete scheduler run directory (has recipe.json without done.json, gave_up.json, or
        // direct summary.json): skip its numbered attempt subdirectories until finalized.
        return Ok(());
    }
    let mut subdirs = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            subdirs.push(entry.path());
        }
    }
    subdirs.sort();
    for sub in subdirs {
        discover_records(&sub, out)?;
    }
    Ok(())
}

fn date_from_timestamp(ts: &str) -> Option<String> {
    let trimmed = ts.trim();
    if trimmed.len() >= 10 {
        let prefix = &trimmed[..10];
        let b = prefix.as_bytes();
        if b[0..4].iter().all(u8::is_ascii_digit)
            && b[4] == b'-'
            && b[5..7].iter().all(u8::is_ascii_digit)
            && b[7] == b'-'
            && b[8..10].iter().all(u8::is_ascii_digit)
        {
            return Some(prefix.to_owned());
        }
    }
    None
}

fn date_from_mtime(path: &Path) -> String {
    let secs = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        });
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

fn short_commit(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() || s == "-" {
        "-".to_owned()
    } else if s.len() > 10 {
        s[..10].to_owned()
    } else {
        s.to_owned()
    }
}

/// Add the visits `fuzz deep` logged in `dir/progress.tsv` and the beads of `dir/found.tsv`.
///
/// A visit's cases are those it asked Excel plus those our engine refused, which are never asked
/// and count as failed; asked cases without a comparison got no answer and are harness faults.
/// Cases held back because Excel hangs on them are not counted. A bead in
/// `found.tsv` is one open cluster of each function it names until it closes. `found.tsv` is kept
/// by hand, so a function that differed or refused on its newest revision shows at least one.
fn add_deep(
    dir: &Path,
    beads: &BeadsIndex,
    by_func: &mut BTreeMap<String, FunctionAcc>,
) -> Result<(), String> {
    let read = |name: &str| {
        let path = dir.join(name);
        fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let progress = read("progress.tsv")?;
    let mut lines = progress.lines();
    let header: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
    let col = |name: &str| {
        header
            .iter()
            .position(|h| *h == name)
            .ok_or_else(|| format!("progress.tsv: missing {name} column"))
    };
    let (function, time, rev) = (col("function")?, col("time")?, col("rev")?);
    let counts = [
        col("asked")?,
        col("compared")?,
        col("differed")?,
        col("refused_by_us")?,
    ];
    // Function -> (time, revision, differences and refusals) of its newest revision.
    let mut newest: BTreeMap<String, (String, String, u64)> = BTreeMap::new();
    for (line_no, line) in lines.enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let bad = |what: &str| format!("progress.tsv line {}: {what}", line_no + 2);
        let fields: Vec<&str> = line.split('\t').collect();
        let mut n = [0u64; 4];
        for (slot, idx) in n.iter_mut().zip(counts) {
            *slot = fields
                .get(idx)
                .and_then(|f| f.parse().ok())
                .ok_or_else(|| bad("a count is missing"))?;
        }
        let [asked, compared, differed, refused] = n;
        let (Some(name), Some(ts), Some(rev)) =
            (fields.get(function), fields.get(time), fields.get(rev))
        else {
            return Err(bad("too few columns"));
        };
        let cases = asked + refused;
        if cases == 0 {
            continue;
        }
        let unanswered = asked
            .checked_sub(compared)
            .ok_or_else(|| bad("compared exceeds asked"))?;
        let matched = compared
            .checked_sub(differed)
            .ok_or_else(|| bad("differed exceeds compared"))?;
        let name = name.to_ascii_uppercase();
        // The runner labels some builds: d6b19f0df-deep1.
        let commit = short_commit(rev.split('-').next().unwrap_or(rev));
        let acc = by_func.entry(name.clone()).or_default();
        acc.sweeps += 1;
        acc.cases_swept += cases;
        acc.matched += matched;
        acc.failed += cases - matched;
        acc.harness_faults += unanswered;
        if *ts >= acc.last_sweep_ts.as_str() {
            acc.last_sweep_ts = (*ts).to_owned();
            acc.last_sweep_date = date_from_timestamp(ts).ok_or_else(|| bad("no date"))?;
            acc.last_sweep_commit = commit.clone();
            acc.status_note = "-".to_owned();
        }
        if compared + refused > 0 {
            let last = newest.entry(name).or_default();
            if last.1 == commit {
                last.2 += differed + refused;
                last.0 = last.0.clone().max((*ts).to_owned());
            } else if *ts >= last.0.as_str() {
                *last = ((*ts).to_owned(), commit, differed + refused);
            }
        }
    }
    let found = read("found.tsv")?;
    for line in found.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        let (Some(functions), Some(bead)) = (fields.get(1), fields.get(2)) else {
            continue;
        };
        let open = beads
            .status_by_id
            .get(*bead)
            .is_some_and(|s| !matches!(s.as_str(), "closed" | "tombstone"));
        if !open {
            continue;
        }
        let cluster = beads.ext_ref_by_id.get(*bead).map_or(*bead, String::as_str);
        for name in functions
            .split(',')
            .filter_map(|f| f.split_whitespace().next())
        {
            if let Some(acc) = by_func.get_mut(&name.to_ascii_uppercase()) {
                acc.open_cluster_refs.insert(cluster.to_owned());
            }
        }
    }
    for (name, (ts, commit, differed)) in newest {
        let acc = by_func.entry(name).or_default();
        if differed > 0 {
            if acc.open_cluster_refs.is_empty() {
                acc.open_cluster_refs
                    .insert("deep: differed or refused, no open bead".to_owned());
            }
        } else if ts >= acc.last_effective_ts {
            // A clean newer revision retires the old sweep's clusters that never got a bead.
            acc.last_effective_ts = ts;
            acc.last_effective_commit = commit;
        }
    }
    Ok(())
}

#[derive(Default)]
struct FunctionAcc {
    sweeps: u64,
    cases_swept: u64,
    matched: u64,
    failed: u64,
    harness_faults: u64,
    regions_covered: BTreeSet<String>,
    regions_total: BTreeSet<String>,
    unique_frontiers: BTreeSet<String>,
    unindexed_frontiers: u64,
    open_cluster_refs: BTreeSet<String>,
    /// Standalone clusters with no matching bead in `.beads/issues.jsonl`, tagged with their
    /// `(timestamp, calc_func_commit)` so a newer clean post-fix sweep on an advanced commit
    /// supersedes stale pre-fix untracked clusters, while follow-up sweeps on the same commit or
    /// skipped runs never wipe earlier untracked clusters.
    untracked_clusters_by_ts: Vec<(String, String, BTreeSet<String>)>,
    last_effective_ts: String,
    last_effective_commit: String,
    last_sweep_ts: String,
    last_sweep_date: String,
    last_sweep_commit: String,
    status_note: String,
}

/// Scan sweep record directories and aggregate per-function fuzz coverage rows.
pub fn collect_from_records(
    record_dirs: &[PathBuf],
    deep: Option<&Path>,
    beads_path: Option<&Path>,
) -> Result<Vec<FuzzCoverageRow>, String> {
    let beads = match beads_path {
        Some(path) if path.is_file() => BeadsIndex::load(path)?,
        _ => BeadsIndex::default(),
    };
    let mut discovered = Vec::new();
    for dir in record_dirs {
        discover_records(dir, &mut discovered)?;
    }

    let mut seen_runs: BTreeSet<(String, u64, String, u64)> = BTreeSet::new();
    let mut by_func: BTreeMap<String, FunctionAcc> = BTreeMap::new();

    for entry in discovered {
        let rec = match entry {
            DiscoveredEntry::GaveUp(gave_up_path) => {
                let text = fs::read_to_string(&gave_up_path)
                    .map_err(|e| format!("{}: {e}", gave_up_path.display()))?;
                let doc: Value = serde_json::from_str(&text)
                    .map_err(|e| format!("{}: {e}", gave_up_path.display()))?;
                let function = doc["function"]
                    .as_str()
                    .ok_or_else(|| format!("{}: missing function", gave_up_path.display()))?
                    .to_ascii_uppercase();
                let timestamp = doc["finished_utc"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        format!("{}T00:00:00Z", date_from_mtime(&gave_up_path))
                    });
                let sweep_date = date_from_timestamp(&timestamp)
                    .unwrap_or_else(|| date_from_mtime(&gave_up_path));
                let sweep_commit = doc["calc_func_commit"]
                    .as_str()
                    .map(short_commit)
                    .unwrap_or_else(|| "-".to_owned());
                let reason = doc["reason"]
                    .as_str()
                    .or_else(|| doc["error"].as_str())
                    .unwrap_or("gave-up");
                let acc = by_func.entry(function).or_default();
                if timestamp >= acc.last_sweep_ts {
                    acc.last_sweep_ts = timestamp;
                    acc.last_sweep_date = sweep_date;
                    if sweep_commit != "-" || acc.last_sweep_commit.is_empty() {
                        acc.last_sweep_commit = sweep_commit;
                    }
                    acc.status_note = sanitize_status_note(reason);
                }
                continue;
            }
            DiscoveredEntry::Summary(rec) => rec,
        };
        let text = fs::read_to_string(&rec.summary_path)
            .map_err(|e| format!("{}: {e}", rec.summary_path.display()))?;
        let summary: Value = serde_json::from_str(&text)
            .map_err(|e| format!("{}: {e}", rec.summary_path.display()))?;

        // Ignore --all-catalogue dry-run reports and any local-only dry runs.
        if summary.get("functions_total").is_some() {
            continue;
        }
        if summary["dry_run"].as_bool().unwrap_or(false) {
            continue;
        }
        let total_asked = summary["total_asked"].as_u64().unwrap_or(0);
        let stop_reason = summary["stop_reason"].as_str().unwrap_or("");
        if total_asked == 0 && !stop_reason.starts_with("skipped:") {
            continue;
        }
        let function = summary["function"]
            .as_str()
            .ok_or_else(|| format!("{}: missing function", rec.summary_path.display()))?
            .to_ascii_uppercase();
        let seed = summary["seed"].as_u64().unwrap_or(0);
        let case_hash = summary["case_list_sha256"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if total_asked > 0
            && !case_hash.is_empty()
            && !seen_runs.insert((function.clone(), seed, case_hash, total_asked))
        {
            continue;
        }

        let total_matched = summary["total_matched"].as_u64().unwrap_or(0);
        let total_harness_fault = summary["total_harness_fault"].as_u64().unwrap_or(0);
        let total_failed = match (
            summary["total_mismatched"].as_u64(),
            summary["total_unread"].as_u64(),
            summary["total_crashed"].as_u64(),
        ) {
            (Some(m), Some(u), Some(c)) => m
                .saturating_add(total_harness_fault)
                .saturating_add(u)
                .saturating_add(c),
            _ => summary["total_failed"]
                .as_u64()
                .unwrap_or_else(|| total_asked.saturating_sub(total_matched)),
        };
        if total_matched.saturating_add(total_failed) != total_asked {
            return Err(format!(
                "{}: matched ({total_matched}) + failed ({total_failed}) != total_asked ({total_asked})",
                rec.summary_path.display()
            ));
        }

        let attempt_json: Option<Value> = match &rec.attempt_path {
            Some(path) => {
                let raw = fs::read_to_string(path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                Some(serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?)
            }
            None => None,
        };
        let recipe_json: Option<Value> = match &rec.recipe_path {
            Some(path) => {
                let raw = fs::read_to_string(path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                Some(serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?)
            }
            None => None,
        };

        let timestamp = rec
            .done_finished_utc
            .clone()
            .or_else(|| summary["finished_utc"].as_str().map(str::to_owned))
            .or_else(|| {
                recipe_json
                    .as_ref()
                    .and_then(|r| r["timestamp_utc"].as_str().map(str::to_owned))
            })
            .or_else(|| {
                attempt_json
                    .as_ref()
                    .and_then(|a| a["started_utc"].as_str().map(str::to_owned))
            })
            .unwrap_or_else(|| format!("{}T00:00:00Z", date_from_mtime(&rec.summary_path)));
        let sweep_date = date_from_timestamp(&timestamp)
            .unwrap_or_else(|| date_from_mtime(&rec.summary_path));

        let sweep_commit = attempt_json
            .as_ref()
            .and_then(|a| a["versions"]["calc_func_commit"].as_str())
            .or_else(|| {
                recipe_json
                    .as_ref()
                    .and_then(|r| r["calc_func_commit"].as_str())
            })
            .or_else(|| summary["calc_func_commit"].as_str())
            .map(short_commit)
            .unwrap_or_else(|| "-".to_owned());

        let acc = by_func.entry(function.clone()).or_default();
        if total_asked > 0 {
            acc.sweeps += 1;
            acc.cases_swept += total_asked;
            acc.matched += total_matched;
            acc.failed += total_failed;
            acc.harness_faults += total_harness_fault;
        }

        if let Some(regions) = summary["regions"].as_object() {
            for (name, stats) in regions {
                acc.regions_total.insert(name.clone());
                if stats["asked"].as_u64().unwrap_or(0) > 0 {
                    acc.regions_covered.insert(name.clone());
                }
            }
        }
        if let Some(spec_path) = &rec.spec_path {
            let spec_text = fs::read_to_string(spec_path)
                .map_err(|e| format!("{}: {e}", spec_path.display()))?;
            let spec: Value = serde_json::from_str(&spec_text)
                .map_err(|e| format!("{}: {e}", spec_path.display()))?;
            if let Some(regions) = spec["regions"].as_array() {
                for region in regions {
                    if let Some(name) = region["name"].as_str() {
                        acc.regions_total.insert(name.to_owned());
                    }
                }
            }
        }

        let mut loaded_frontiers = false;
        if let Some(frontiers_path) = &rec.frontiers_path {
            let ftext = fs::read_to_string(frontiers_path)
                .map_err(|e| format!("{}: {e}", frontiers_path.display()))?;
            let fdoc: Value = serde_json::from_str(&ftext)
                .map_err(|e| format!("{}: {e}", frontiers_path.display()))?;
            if let Some(arr) = fdoc["frontiers"].as_array() {
                loaded_frontiers = true;
                for f in arr {
                    let key = format!(
                        "{}|{}|{}|{}",
                        f["axis_name"].as_str().unwrap_or(""),
                        f["kind"].as_str().unwrap_or(""),
                        f["dna_lo_bits"]
                            .as_str()
                            .or_else(|| f["excel_lo_bits"].as_str())
                            .unwrap_or(""),
                        f["dna_hi_bits"]
                            .as_str()
                            .or_else(|| f["excel_hi_bits"].as_str())
                            .unwrap_or(""),
                    );
                    acc.unique_frontiers.insert(key);
                }
            }
        }
        if !loaded_frontiers {
            acc.unindexed_frontiers += summary["frontier_count"].as_u64().unwrap_or(0);
        }

        if let Some(clusters) = summary["clusters"].as_array() {
            let mut sweep_untracked: BTreeSet<String> = BTreeSet::new();
            for cluster in clusters {
                if let Some(key) = cluster["key"].as_str() {
                    let kind = cluster["kind"].as_str().unwrap_or("");
                    let rep_calc = cluster["minimal_rep"]["calc_func"].as_str().unwrap_or("");
                    if super::cluster::is_dna_fault(rep_calc)
                        || kind.contains("fault:")
                        || key.contains("fault:")
                    {
                        continue;
                    }
                    let ext_ref = cluster_external_ref(&function, key);
                    let explicit_bead = cluster["bead"].as_str();
                    if beads.is_closed(&ext_ref, explicit_bead) {
                        continue;
                    }
                    if beads.is_tracked(&ext_ref, explicit_bead) {
                        acc.open_cluster_refs.insert(ext_ref);
                    } else {
                        sweep_untracked.insert(ext_ref);
                    }
                }
            }
            if !sweep_untracked.is_empty() {
                acc.untracked_clusters_by_ts
                    .push((timestamp.clone(), sweep_commit.clone(), sweep_untracked));
            }
        }

        let effectively_ran =
            total_asked > total_harness_fault && !stop_reason.starts_with("skipped:");
        if effectively_ran && timestamp >= acc.last_effective_ts {
            acc.last_effective_ts = timestamp.clone();
            if sweep_commit != "-" || acc.last_effective_commit.is_empty() {
                acc.last_effective_commit = sweep_commit.clone();
            }
        }

        if timestamp >= acc.last_sweep_ts {
            acc.last_sweep_ts = timestamp;
            acc.last_sweep_date = sweep_date;
            if sweep_commit != "-" || acc.last_sweep_commit.is_empty() {
                acc.last_sweep_commit = sweep_commit;
            }
            acc.status_note = if stop_reason.starts_with("skipped:") {
                sanitize_status_note(stop_reason)
            } else {
                "-".to_owned()
            };
        }
    }

    if let Some(dir) = deep {
        add_deep(dir, &beads, &mut by_func)?;
    }

    // Retain untracked standalone clusters unless superseded by a newer effective (non-skipped)
    // post-fix sweep:
    // - when both sweeps record a calc_func_commit, retain every untracked cluster on the latest
    //   effective commit (so a smaller follow-up sweep on the same commit never wipes them);
    // - when commit metadata is absent ("-"), retain untracked clusters from `last_effective_ts`
    //   (so skipped:* runs never wipe prior clusters, while a clean newer sweep clears them).
    for (function, acc) in &mut by_func {
        for (ts, commit, refs) in &acc.untracked_clusters_by_ts {
            let keep = if acc.last_effective_ts.is_empty() {
                true
            } else if !acc.last_effective_commit.is_empty()
                && acc.last_effective_commit != "-"
                && commit != "-"
            {
                commit == &acc.last_effective_commit
            } else {
                ts == &acc.last_effective_ts
            };
            if keep {
                for r in refs {
                    acc.open_cluster_refs.insert(r.clone());
                }
            }
        }
        if let Some(open_refs) = beads.open_fuzz_refs_by_func.get(function) {
            for r in open_refs {
                acc.open_cluster_refs.insert(r.clone());
            }
        }
    }

    let rows = by_func
        .into_iter()
        .map(|(function, acc)| {
            let regions_covered = acc.regions_covered.len() as u64;
            let regions_total = (acc.regions_total.len() as u64).max(regions_covered);
            let frontiers_mapped =
                (acc.unique_frontiers.len() as u64).saturating_add(acc.unindexed_frontiers);
            FuzzCoverageRow {
                function,
                sweeps: acc.sweeps,
                cases_swept: acc.cases_swept,
                matched: acc.matched,
                failed: acc.failed,
                harness_faults: acc.harness_faults,
                regions_covered,
                regions_total,
                frontiers_mapped,
                open_clusters: acc.open_cluster_refs.len() as u64,
                last_sweep_date: acc.last_sweep_date,
                last_sweep_commit: if acc.last_sweep_commit.is_empty() {
                    "-".to_owned()
                } else {
                    acc.last_sweep_commit
                },
                status_note: if acc.status_note.is_empty() {
                    "-".to_owned()
                } else {
                    acc.status_note
                },
            }
        })
        .collect();
    Ok(rows)
}

/// Write a per-sweep coverage table for `sweep_dir` atomically.
pub(super) fn write_sweep_coverage(
    sweep_dir: &Path,
    beads_path: Option<&Path>,
    out: &Path,
) -> Result<(), String> {
    let rows = collect_from_records(&[sweep_dir.to_path_buf()], None, beads_path)?;
    write_atomic(out, &format_tsv(&rows))
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("tsv.tmp");
    fs::write(&tmp, content)
        .and_then(|()| fs::rename(&tmp, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn merge_coverage_row(prev: &FuzzCoverageRow, fresh: FuzzCoverageRow) -> FuzzCoverageRow {
    let regions_total = prev.regions_total.max(fresh.regions_total);
    let regions_covered = prev
        .regions_covered
        .max(fresh.regions_covered)
        .min(regions_total);
    let (last_sweep_date, last_sweep_commit, open_clusters, status_note) =
        if fresh.last_sweep_date < prev.last_sweep_date {
            (
                prev.last_sweep_date.clone(),
                prev.last_sweep_commit.clone(),
                prev.open_clusters,
                prev.status_note.clone(),
            )
        } else {
            let same_known_commit = fresh.last_sweep_commit != "-"
                && prev.last_sweep_commit != "-"
                && fresh.last_sweep_commit == prev.last_sweep_commit;
            let fresh_effectively_ran = fresh.cases_swept > fresh.harness_faults;
            let open = if !fresh_effectively_ran || same_known_commit {
                prev.open_clusters.max(fresh.open_clusters)
            } else {
                fresh.open_clusters
            };
            let commit = if fresh.last_sweep_commit != "-" {
                fresh.last_sweep_commit
            } else {
                prev.last_sweep_commit.clone()
            };
            (fresh.last_sweep_date, commit, open, fresh.status_note)
        };
    FuzzCoverageRow {
        function: fresh.function,
        sweeps: prev.sweeps.saturating_add(fresh.sweeps),
        cases_swept: prev.cases_swept.saturating_add(fresh.cases_swept),
        matched: prev.matched.saturating_add(fresh.matched),
        failed: prev.failed.saturating_add(fresh.failed),
        harness_faults: prev.harness_faults.saturating_add(fresh.harness_faults),
        regions_covered,
        regions_total,
        frontiers_mapped: prev.frontiers_mapped.max(fresh.frontiers_mapped),
        open_clusters,
        last_sweep_date,
        last_sweep_commit,
        status_note,
    }
}

fn execute(options: &Options) -> Result<Vec<FuzzCoverageRow>, String> {
    let default_beads = PathBuf::from(".beads/issues.jsonl");
    let beads_path = options
        .beads
        .as_deref()
        .or_else(|| default_beads.is_file().then_some(default_beads.as_path()));
    let mut fresh = collect_from_records(&options.records, options.deep.as_deref(), beads_path)?;
    if options.merge && options.out.is_file() {
        let existing_text = fs::read_to_string(&options.out)
            .map_err(|e| format!("{}: {e}", options.out.display()))?;
        let mut by_fn: BTreeMap<String, FuzzCoverageRow> = parse_tsv(&existing_text)?
            .into_iter()
            .map(|r| (r.function.clone(), r))
            .collect();
        for row in fresh {
            let key = row.function.clone();
            let merged = match by_fn.get(&key) {
                Some(prev) => merge_coverage_row(prev, row),
                None => row,
            };
            by_fn.insert(key, merged);
        }
        fresh = by_fn.into_values().collect();
    }
    let rendered = format_tsv(&fresh);
    write_atomic(&options.out, &rendered)?;
    Ok(fresh)
}

pub(super) fn run(raw: &[String]) -> ExitCode {
    if raw == ["--help"] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let options = match Options::parse(raw) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("fuzz coverage: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match execute(&options) {
        Ok(rows) => {
            let swept_functions = rows.iter().filter(|r| r.cases_swept > 0).count();
            let skipped_or_failed = rows.len().saturating_sub(swept_functions);
            let swept: u64 = rows.iter().map(|r| r.cases_swept).sum();
            let matched: u64 = rows.iter().map(|r| r.matched).sum();
            let failed: u64 = rows.iter().map(|r| r.failed).sum();
            let harness_faults: u64 = rows.iter().map(|r| r.harness_faults).sum();
            let frontiers: u64 = rows.iter().map(|r| r.frontiers_mapped).sum();
            let clusters: u64 = rows.iter().map(|r| r.open_clusters).sum();
            println!(
                "xtask fuzz coverage: {} functions swept ({} skipped/gave-up), {} cases swept ({} matched, {} failed, {} harness_faults), {} frontiers, {} open clusters -> {}",
                swept_functions,
                skipped_or_failed,
                swept,
                matched,
                failed,
                harness_faults,
                frontiers,
                clusters,
                options.out.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("fuzz coverage: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::{
        FuzzConfig, FuzzSummary,
        boundary::Frontier,
        cluster::{DiscrepancyCluster, DiscrepancyRow, RegionStats},
        domain::DomainSpec,
        fractal::FractalDiscoveryStats,
        steer::{CoverageTracker, FuzzCase},
        write_outputs,
    };
    use calc_func::trace::RouteTrace;
    use calc_verdict::Severity;
    use serde_json::json;

    fn sample_cluster(function: &str, id: &str, key: &str, count: usize) -> DiscrepancyCluster {
        let rep = DiscrepancyRow {
            case: FuzzCase {
                id: format!("{function}-{id}-0"),
                region: "special_values".to_owned(),
                round: 0,
                args: vec![json!("0x3ff0000000000000")],
                prediction: "error:Num".to_owned(),
                trace: RouteTrace::default(),
                outcome_class: "error:Num".to_owned(),
            },
            expected: "0x3ff0000000000000".to_owned(),
            severity: Severity::Structural,
            ulp: None,
            env_id: "env-test".to_owned(),
            cluster_key: key.to_owned(),
        };
        DiscrepancyCluster {
            id: id.to_owned(),
            key: key.to_owned(),
            function: function.to_owned(),
            kind: "error_vs_number".to_owned(),
            region_group: "special_values".to_owned(),
            count,
            worst_severity: Severity::Structural,
            worst_ulp: None,
            regions: BTreeMap::from([("special_values".to_owned(), count)]),
            minimal_rep: rep.clone(),
            worst_rep: rep,
        }
    }

    fn sample_frontier(function: &str, id: &str, lo: u64, hi: u64) -> Frontier {
        Frontier {
            id: id.to_owned(),
            function: function.to_owned(),
            axis: 0,
            axis_cell: None,
            axis_name: "nper".to_owned(),
            kind: "number_vs_error".to_owned(),
            depth: 0,
            scale: "ulp".to_owned(),
            transition_kind: "number<->error:Num".to_owned(),
            parent_id: None,
            base_args: vec![json!("0x4000000000000000")],
            dna_lo_bits: lo,
            dna_hi_bits: hi,
            dna_lo_outcome: "number".to_owned(),
            dna_hi_outcome: "error:Num".to_owned(),
            excel_lo_bits: Some(lo),
            excel_hi_bits: Some(hi),
            excel_lo_outcome: Some("number".to_owned()),
            excel_hi_outcome: Some("error:Num".to_owned()),
            shifted_ulps: Some(0),
        }
    }

    #[test]
    fn deep_visits_add_to_the_table_and_found_beads_are_its_clusters() {
        let dir = std::env::temp_dir().join(format!("fuzz-coverage-deep-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("progress.tsv"),
            "function\ttime\tasked\tcompared\tdiffered\trefused_by_us\trev\n\
             ABS\t2026-12-11T01:00:00Z\t100\t90\t4\t3\td6b19f0df-deep1\n\
             ABS\t2026-12-12T01:00:00Z\t50\t50\t0\t0\t3d11a0086\n\
             PV\t2026-12-12T02:00:00Z\t10\t10\t1\t0\t3d11a0086\n\
             NPER\t2026-12-12T03:00:00Z\t10\t10\t0\t0\t3d11a0086\n\
             SLN\t2026-12-12T03:00:00Z\t0\t0\t0\t0\t3d11a0086\n",
        )
        .unwrap();
        fs::write(
            dir.join("found.tsv"),
            "time\tfunction\tbead\tcause\nt\tABS,NPER\tdc-open\tc\nt\tABS\tdc-done\tc\n",
        )
        .unwrap();
        let beads = dir.join("issues.jsonl");
        fs::write(
            &beads,
            "{\"id\":\"dc-open\",\"status\":\"open\"}\n{\"id\":\"dc-done\",\"status\":\"closed\"}\n",
        )
        .unwrap();
        let rows = collect_from_records(&[], Some(&dir), Some(&beads)).unwrap();
        assert_eq!(
            format_tsv(&rows).lines().skip(1).collect::<Vec<_>>(),
            [
                "ABS\t2\t153\t136\t17\t10\t0\t0\t0\t1\t2026-12-12\t3d11a0086\t-",
                "NPER\t1\t10\t10\t0\t0\t0\t0\t0\t1\t2026-12-12\t3d11a0086\t-",
                "PV\t1\t10\t9\t1\t0\t0\t0\t0\t1\t2026-12-12\t3d11a0086\t-",
            ]
        );
        assert!(parse_tsv(&format_tsv(&rows)).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn coverage_aggregates_standalone_and_scheduler_sweeps_filters_dry_runs_and_resolves_beads() {
        let base = std::env::temp_dir().join(format!("dnacalc-fuzz-cov-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // 1. Standalone live RATE sweep written through the real write_outputs path.
        let rate_dir = base.join("standalone-rate");
        let mut rate_cfg = FuzzConfig::default_for("RATE");
        rate_cfg.out_dir = rate_dir.clone();
        rate_cfg.seed = 20261123;
        rate_cfg.budget = 100;
        let rate_spec = DomainSpec::for_function("RATE").unwrap();
        let mut rate_regions = BTreeMap::new();
        rate_regions.insert(
            "special_values".to_owned(),
            RegionStats {
                asked: 40,
                matched: 36,
                mismatched: 4,
                harness_fault: 0,
                unread: 0,
                crashed: 0,
                worst_ulp: None,
                clusters_seen: 2,
            },
        );
        rate_regions.insert(
            "near_integers".to_owned(),
            RegionStats {
                asked: 60,
                matched: 60,
                mismatched: 0,
                harness_fault: 0,
                unread: 0,
                crashed: 0,
                worst_ulp: None,
                clusters_seen: 0,
            },
        );
        let rate_summary = FuzzSummary {
            function: "RATE".to_owned(),
            seed: 20261123,
            budget: 100,
            dry_run: false,
            total_generated: 100,
            total_asked: 100,
            total_matched: 96,
            total_mismatched: 4,
            total_harness_fault: 0,
            harness_faults: BTreeMap::new(),
            total_unread: 0,
            total_crashed: 0,
            rounds_run: 2,
            stop_reason: "budget-reached".to_owned(),
            case_list_sha256: "aaaa1111".to_owned(),
            predictions_sha256: vec!["pred1".to_owned()],
            elapsed_seconds: 1.5,
            excel_seconds: 1.0,
            worker_calls: BTreeMap::from([("w1".to_owned(), 100)]),
            region_stats: rate_regions,
            clusters: vec![
                sample_cluster("RATE", "C01", "cluster-open-rate", 3),
                sample_cluster("RATE", "C02", "cluster-closed-rate", 1),
            ],
            frontiers: vec![
                sample_frontier("RATE", "F01", 0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0001),
                sample_frontier("RATE", "F02", 0x4000_0000_0000_0000, 0x4000_0000_0000_0001),
            ],
            fractal_stats: FractalDiscoveryStats::default(),
            tracker: CoverageTracker::new("RATE"),
        };
        write_outputs(
            &rate_cfg,
            &rate_spec,
            &rate_summary,
            &[],
            &BTreeMap::new(),
            &[],
            &std::collections::HashMap::new(),
        )
        .unwrap();

        // 2. Dry-run sweep for ABS must be ignored (0 Excel calls).
        let abs_dry_dir = base.join("dry-abs");
        let mut abs_cfg = FuzzConfig::default_for("ABS");
        abs_cfg.out_dir = abs_dry_dir.clone();
        abs_cfg.budget = 25;
        abs_cfg.dry_run = true;
        crate::fuzz::execute_dry_run(&abs_cfg).unwrap();

        // 3. Scheduler run directory (00000001) with interrupted attempt 00000001 and completed attempt 00000002.
        let sched_run = base.join("sweep-state/00000001");
        let att1 = sched_run.join("00000001");
        let att2 = sched_run.join("00000002");
        fs::create_dir_all(&att1).unwrap();
        fs::create_dir_all(&att2).unwrap();
        // Interrupted attempt summary must NOT be counted because done.json points to attempt 2.
        fs::write(
            att1.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "IRR",
                "seed": 77,
                "dry_run": false,
                "total_asked": 999,
                "total_matched": 999,
                "total_mismatched": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "stale-attempt"
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            att2.join("attempt.json"),
            serde_json::to_string_pretty(&json!({
                "started_utc": "2026-11-24T08:00:00Z",
                "versions": {"calc_func_commit": "abcdef1234567890"}
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            att2.join("spec.json"),
            serde_json::to_string_pretty(&json!({
                "regions": [
                    {"name": "special_values"},
                    {"name": "sign_patterns"},
                    {"name": "log_uniform"}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            att2.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "IRR",
                "seed": 77,
                "dry_run": false,
                "total_asked": 50,
                "total_matched": 42,
                "total_mismatched": 4,
                "total_harness_fault": 3,
                "total_unread": 1,
                "total_crashed": 0,
                "case_list_sha256": "bbbb2222",
                "frontier_count": 3,
                "regions": {
                    "special_values": {"asked": 20, "matched": 18, "mismatched": 2, "harness_fault": 0, "unread": 0, "crashed": 0},
                    "sign_patterns": {"asked": 30, "matched": 24, "mismatched": 2, "harness_fault": 3, "unread": 1, "crashed": 0},
                    "log_uniform": {"asked": 0, "matched": 0, "mismatched": 0, "harness_fault": 0, "unread": 0, "crashed": 0}
                },
                "clusters": [
                    {"id": "C01", "key": "irr-cluster-open", "count": 4},
                    {"id": "C02", "key": "error:Value_vs_fault:NotImplemented|legacy", "kind": "error:Value_vs_fault:NotImplemented", "count": 3}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            sched_run.join("done.json"),
            serde_json::to_string_pretty(&json!({
                "attempt": 2,
                "finished_utc": "2026-11-24T08:15:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        // Incomplete scheduler run 00000002 (no done.json) must be skipped completely.
        let sched_incomplete = base.join("sweep-state/00000002");
        fs::create_dir_all(sched_incomplete.join("00000001")).unwrap();
        fs::write(sched_incomplete.join("recipe.json"), r#"{"function":"YIELD"}"#).unwrap();
        fs::write(
            sched_incomplete.join("00000001/summary.json"),
            r#"{"function":"YIELD","seed":1,"dry_run":false,"total_asked":10,"total_matched":10,"total_mismatched":0,"total_unread":0,"total_crashed":0}"#,
        )
        .unwrap();

        // 4. Tracker issues.jsonl marking cluster-closed-rate as closed and cluster-open-rate as open.
        let beads_path = base.join("issues.jsonl");
        let closed_ref = cluster_external_ref("RATE", "cluster-closed-rate");
        let open_ref = cluster_external_ref("RATE", "cluster-open-rate");
        fs::write(
            &beads_path,
            format!(
                "{}\n{}\n",
                json!({
                    "id": "dc-test.1",
                    "title": "Fuzz discrepancy: RATE error_vs_number",
                    "status": "closed",
                    "labels": ["fuzz-sweep-cluster"],
                    "external_ref": closed_ref
                }),
                json!({
                    "id": "dc-test.2",
                    "title": "Fuzz discrepancy: RATE error_vs_number",
                    "status": "open",
                    "labels": ["fuzz-sweep-cluster"],
                    "external_ref": open_ref
                }),
            ),
        )
        .unwrap();

        let out_tsv = base.join("fuzz-status.tsv");
        let args = [
            "--records",
            base.to_str().unwrap(),
            "--beads",
            beads_path.to_str().unwrap(),
            "--out",
            out_tsv.to_str().unwrap(),
        ]
        .map(str::to_owned);
        assert_eq!(run(&args), ExitCode::SUCCESS);

        let parsed = parse_tsv(&fs::read_to_string(&out_tsv).unwrap()).unwrap();
        assert_eq!(parsed.len(), 2, "expected only IRR and RATE: {parsed:?}");

        let irr = &parsed[0];
        assert_eq!(irr.function, "IRR");
        assert_eq!(irr.sweeps, 1);
        assert_eq!(irr.cases_swept, 50);
        assert_eq!(irr.matched, 42);
        assert_eq!(irr.failed, 8);
        assert_eq!(irr.harness_faults, 3);
        assert_eq!(irr.regions_covered, 2);
        assert_eq!(irr.regions_total, 3);
        assert_eq!(irr.frontiers_mapped, 3);
        assert_eq!(irr.open_clusters, 1, "legacy fault cluster must be ignored");
        assert_eq!(irr.last_sweep_date, "2026-11-24");
        assert_eq!(irr.last_sweep_commit, "abcdef1234");

        let rate = &parsed[1];
        assert_eq!(rate.function, "RATE");
        assert_eq!(rate.sweeps, 1);
        assert_eq!(rate.cases_swept, 100);
        assert_eq!(rate.matched, 96);
        assert_eq!(rate.failed, 4);
        assert_eq!(rate.regions_covered, 2);
        assert_eq!(rate.regions_total, rate_spec.regions.len() as u64);
        assert_eq!(rate.frontiers_mapped, 2);
        assert_eq!(rate.open_clusters, 1, "closed cluster bead must be excluded");
        assert_eq!(rate.last_sweep_date.len(), 10);

        // Round-trip format/parse invariant.
        assert_eq!(parse_tsv(&format_tsv(&parsed)).unwrap(), parsed);

        // Scanning the same records twice must deduplicate rather than double-count.
        let dup_tsv = base.join("fuzz-status-dup.tsv");
        let dup_args = [
            "--records",
            base.to_str().unwrap(),
            "--records",
            base.to_str().unwrap(),
            "--beads",
            beads_path.to_str().unwrap(),
            "--out",
            dup_tsv.to_str().unwrap(),
        ]
        .map(str::to_owned);
        assert_eq!(run(&dup_args), ExitCode::SUCCESS);
        assert_eq!(
            parse_tsv(&fs::read_to_string(&dup_tsv).unwrap()).unwrap(),
            parsed
        );

        // --merge preserves previously recorded functions not in the new batch.
        let merged_tsv = base.join("fuzz-status-merged.tsv");
        let existing_row = FuzzCoverageRow {
            function: "SIN".to_owned(),
            sweeps: 1,
            cases_swept: 200,
            matched: 200,
            failed: 0,
            harness_faults: 0,
            regions_covered: 4,
            regions_total: 4,
            frontiers_mapped: 1,
            open_clusters: 0,
            last_sweep_date: "2026-11-22".to_owned(),
            last_sweep_commit: "1111222233".to_owned(),
            status_note: "-".to_owned(),
        };
        fs::write(&merged_tsv, format_tsv(&[existing_row.clone()])).unwrap();
        let merge_args = [
            "--records",
            base.to_str().unwrap(),
            "--beads",
            beads_path.to_str().unwrap(),
            "--out",
            merged_tsv.to_str().unwrap(),
            "--merge",
        ]
        .map(str::to_owned);
        assert_eq!(run(&merge_args), ExitCode::SUCCESS);
        let merged = parse_tsv(&fs::read_to_string(&merged_tsv).unwrap()).unwrap();
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[2], existing_row);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn coverage_merge_accumulates_totals_and_clean_post_fix_sweep_closes_untracked_clusters() {
        let base = std::env::temp_dir().join(format!(
            "dnacalc-fuzz-cov-merge-close-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // 1. --merge must accumulate per-function totals instead of overwriting prior sweeps.
        let merged_tsv = base.join("fuzz-status.tsv");
        let prev_rate = FuzzCoverageRow {
            function: "RATE".to_owned(),
            sweeps: 1,
            cases_swept: 100,
            matched: 96,
            failed: 4,
            harness_faults: 0,
            regions_covered: 3,
            regions_total: 6,
            frontiers_mapped: 4,
            open_clusters: 1,
            last_sweep_date: "2026-11-23".to_owned(),
            last_sweep_commit: "1111111111".to_owned(),
            status_note: "-".to_owned(),
        };
        fs::write(&merged_tsv, format_tsv(&[prev_rate])).unwrap();

        let new_rate_dir = base.join("new-rate");
        fs::create_dir_all(&new_rate_dir).unwrap();
        fs::write(
            new_rate_dir.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "RATE",
                "seed": 20261124,
                "dry_run": false,
                "total_asked": 200,
                "total_matched": 200,
                "total_mismatched": 0,
                "total_harness_fault": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "new-rate-clean",
                "finished_utc": "2026-11-24T12:00:00Z",
                "calc_func_commit": "2222222222abcdef",
                "frontier_count": 2,
                "regions": {
                    "special_values": {"asked": 100, "matched": 100, "mismatched": 0},
                    "near_integers": {"asked": 100, "matched": 100, "mismatched": 0}
                },
                "clusters": []
            }))
            .unwrap(),
        )
        .unwrap();

        let empty_beads = base.join("empty-issues.jsonl");
        fs::write(&empty_beads, "").unwrap();
        let merge_args = [
            "--records",
            new_rate_dir.to_str().unwrap(),
            "--beads",
            empty_beads.to_str().unwrap(),
            "--out",
            merged_tsv.to_str().unwrap(),
            "--merge",
        ]
        .map(str::to_owned);
        assert_eq!(run(&merge_args), ExitCode::SUCCESS);
        let rows = parse_tsv(&fs::read_to_string(&merged_tsv).unwrap()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sweeps, 2, "--merge must accumulate sweeps");
        assert_eq!(rows[0].cases_swept, 300, "--merge must accumulate cases_swept");
        assert_eq!(rows[0].matched, 296, "--merge must accumulate matched");
        assert_eq!(rows[0].failed, 4, "--merge must accumulate failed");
        assert_eq!(rows[0].regions_covered, 3);
        assert_eq!(rows[0].regions_total, 6);
        assert_eq!(rows[0].frontiers_mapped, 4);
        assert_eq!(rows[0].open_clusters, 0, "clean post-fix merge must clear open_clusters");
        assert_eq!(rows[0].last_sweep_date, "2026-11-24");
        assert_eq!(rows[0].last_sweep_commit, "2222222222");

        // 2. Standalone pre-fix cluster without external_ref must close after a clean post-fix sweep,
        //    while a tracked open fuzz-sweep-cluster bead stays open until closed in issues.jsonl.
        let both_dir = base.join("both-sweeps");
        let pv_pre = both_dir.join("pv-pre");
        let pv_post = both_dir.join("pv-post");
        let fv_pre = both_dir.join("fv-pre");
        let fv_post = both_dir.join("fv-post");
        for d in [&pv_pre, &pv_post, &fv_pre, &fv_post] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(
            pv_pre.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "PV",
                "seed": 1,
                "dry_run": false,
                "total_asked": 50,
                "total_matched": 45,
                "total_mismatched": 5,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "pv-pre-hash",
                "finished_utc": "2026-11-23T10:00:00Z",
                "clusters": [
                    {"id": "C01", "key": "pv-standalone-manual-bug", "count": 5}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            pv_post.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "PV",
                "seed": 2,
                "dry_run": false,
                "total_asked": 100,
                "total_matched": 100,
                "total_mismatched": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "pv-post-hash",
                "finished_utc": "2026-11-24T12:00:00Z",
                "clusters": []
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            fv_pre.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "FV",
                "seed": 1,
                "dry_run": false,
                "total_asked": 50,
                "total_matched": 48,
                "total_mismatched": 2,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "fv-pre-hash",
                "finished_utc": "2026-11-23T10:00:00Z",
                "clusters": [
                    {"id": "C01", "key": "fv-tracked-open-bug", "count": 2}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            fv_post.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "FV",
                "seed": 2,
                "dry_run": false,
                "total_asked": 100,
                "total_matched": 100,
                "total_mismatched": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "fv-post-hash",
                "finished_utc": "2026-11-24T12:00:00Z",
                "clusters": []
            }))
            .unwrap(),
        )
        .unwrap();
        let tracked_beads = base.join("tracked-issues.jsonl");
        let fv_ref = cluster_external_ref("FV", "fv-tracked-open-bug");
        fs::write(
            &tracked_beads,
            format!(
                "{}\n",
                json!({
                    "id": "dc-test.fv",
                    "title": "Fuzz discrepancy: FV numeric",
                    "status": "open",
                    "labels": ["fuzz-sweep-cluster"],
                    "external_ref": fv_ref
                })
            ),
        )
        .unwrap();

        let collected = collect_from_records(&[both_dir], None, Some(&tracked_beads)).unwrap();
        let fv = collected.iter().find(|r| r.function == "FV").unwrap();
        let pv = collected.iter().find(|r| r.function == "PV").unwrap();
        assert_eq!(
            pv.open_clusters, 0,
            "standalone pre-fix cluster without external_ref must clear after a clean post-fix sweep"
        );
        assert_eq!(
            fv.open_clusters, 1,
            "tracked open bead in issues.jsonl must remain open until closed"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn statically_skipped_zero_case_functions_record_the_reason_without_a_sweep() {
        let base = std::env::temp_dir().join(format!(
            "dnacalc-fuzz-cov-skip-zero-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let rand_dir = base.join("rand-skipped");
        let off_dir = base.join("offset-dna-fault");
        fs::create_dir_all(&rand_dir).unwrap();
        fs::create_dir_all(&off_dir).unwrap();

        // A static skip records its reason with zero sweeps and zero cases.
        fs::write(
            rand_dir.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "RAND",
                "seed": 1,
                "dry_run": false,
                "total_asked": 0,
                "total_matched": 0,
                "total_mismatched": 0,
                "total_harness_fault": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "stop_reason": "skipped:volatile",
                "case_list_sha256": "rand-empty",
                "finished_utc": "2026-11-24T12:00:00Z",
                "clusters": []
            }))
            .unwrap(),
        )
        .unwrap();

        // Round-0 DNA-fault skipped function (64 cases asked, 64 harness faults): MUST still appear.
        fs::write(
            off_dir.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "OFFSET",
                "seed": 1,
                "dry_run": false,
                "total_asked": 64,
                "total_matched": 0,
                "total_mismatched": 0,
                "total_harness_fault": 64,
                "total_unread": 0,
                "total_crashed": 0,
                "stop_reason": "skipped:dna-fault:WitnessReferencePosition",
                "case_list_sha256": "offset-r0",
                "finished_utc": "2026-11-24T12:00:00Z",
                "clusters": []
            }))
            .unwrap(),
        )
        .unwrap();

        let rows = collect_from_records(&[base.clone()], None, None).unwrap();
        let rand = rows
            .iter()
            .find(|r| r.function == "RAND")
            .expect("0-case statically skipped RAND must record its skip reason in status_note");
        assert_eq!(rand.sweeps, 0);
        assert_eq!(rand.cases_swept, 0);
        assert_eq!(rand.status_note, "skipped:volatile");
        let offset = rows
            .iter()
            .find(|r| r.function == "OFFSET")
            .expect("64-case DNA-fault skipped OFFSET must still be recorded");
        assert_eq!(offset.cases_swept, 64);
        assert_eq!(offset.failed, 64);
        assert_eq!(offset.harness_faults, 64);
        assert_eq!(offset.status_note, "skipped:dna-fault:WitnessReferencePosition");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn coverage_preserves_untracked_clusters_on_same_commit_skipped_sweep_and_out_of_order_merge() {
        let base = std::env::temp_dir().join(format!(
            "dnacalc-fuzz-cov-rw8-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);

        // 1. Two sweeps on the SAME calc_func_commit: the smaller follow-up sweep finds 0 clusters,
        //    so earlier untracked clusters on the same commit must NOT be wiped.
        let same_dir = base.join("same-commit");
        let s1 = same_dir.join("run1");
        let s2 = same_dir.join("run2");
        fs::create_dir_all(&s1).unwrap();
        fs::create_dir_all(&s2).unwrap();
        fs::write(
            s1.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "NPV",
                "seed": 1,
                "dry_run": false,
                "total_asked": 100,
                "total_matched": 95,
                "total_mismatched": 5,
                "total_harness_fault": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "npv-same-1",
                "finished_utc": "2026-11-24T10:00:00Z",
                "calc_func_commit": "aaaa1111bbbb2222",
                "clusters": [{"id": "C01", "key": "npv-untracked-bug", "count": 5}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            s2.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "NPV",
                "seed": 2,
                "dry_run": false,
                "total_asked": 20,
                "total_matched": 20,
                "total_mismatched": 0,
                "total_harness_fault": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "npv-same-2",
                "finished_utc": "2026-11-24T11:00:00Z",
                "calc_func_commit": "aaaa1111bbbb2222",
                "clusters": []
            }))
            .unwrap(),
        )
        .unwrap();

        // 2. A newer `skipped:dna-fault:*` sweep (0 real Excel comparisons) must NOT wipe prior untracked clusters.
        let skip_dir = base.join("skipped-followup");
        let k1 = skip_dir.join("run1");
        let k2 = skip_dir.join("run2");
        fs::create_dir_all(&k1).unwrap();
        fs::create_dir_all(&k2).unwrap();
        fs::write(
            k1.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "OFFSET",
                "seed": 1,
                "dry_run": false,
                "total_asked": 50,
                "total_matched": 48,
                "total_mismatched": 2,
                "total_harness_fault": 0,
                "total_unread": 0,
                "total_crashed": 0,
                "case_list_sha256": "off-real-1",
                "finished_utc": "2026-11-23T10:00:00Z",
                "calc_func_commit": "1111aaaa2222bbbb",
                "clusters": [{"id": "C01", "key": "offset-real-bug", "count": 2}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            k2.join("summary.json"),
            serde_json::to_string_pretty(&json!({
                "function": "OFFSET",
                "seed": 2,
                "dry_run": false,
                "total_asked": 64,
                "total_matched": 0,
                "total_mismatched": 0,
                "total_harness_fault": 64,
                "total_unread": 0,
                "total_crashed": 0,
                "stop_reason": "skipped:dna-fault:WitnessReferencePosition",
                "case_list_sha256": "off-skip-2",
                "finished_utc": "2026-11-24T12:00:00Z",
                "calc_func_commit": "3333cccc4444dddd",
                "clusters": []
            }))
            .unwrap(),
        )
        .unwrap();

        let rows = collect_from_records(&[same_dir, skip_dir], None, None).unwrap();
        let npv = rows.iter().find(|r| r.function == "NPV").unwrap();
        assert_eq!(
            npv.open_clusters, 1,
            "follow-up sweep on the same commit must not wipe prior untracked clusters"
        );
        let off = rows.iter().find(|r| r.function == "OFFSET").unwrap();
        assert_eq!(
            off.open_clusters, 1,
            "skipped:dna-fault:* sweep must not wipe prior untracked clusters"
        );

        // 3. Out-of-order `--merge` (merging an older record into a newer TSV row) must NOT overwrite open_clusters.
        let prev_newer = FuzzCoverageRow {
            function: "IRR".to_owned(),
            sweeps: 2,
            cases_swept: 200,
            matched: 200,
            failed: 0,
            harness_faults: 0,
            regions_covered: 4,
            regions_total: 6,
            frontiers_mapped: 3,
            open_clusters: 0,
            last_sweep_date: "2026-11-24".to_owned(),
            last_sweep_commit: "2222222222".to_owned(),
            status_note: "-".to_owned(),
        };
        let fresh_older = FuzzCoverageRow {
            function: "IRR".to_owned(),
            sweeps: 1,
            cases_swept: 100,
            matched: 90,
            failed: 10,
            harness_faults: 0,
            regions_covered: 3,
            regions_total: 6,
            frontiers_mapped: 2,
            open_clusters: 3,
            last_sweep_date: "2026-11-22".to_owned(),
            last_sweep_commit: "1111111111".to_owned(),
            status_note: "gave-up:3-attempts: old error".to_owned(),
        };
        let merged = merge_coverage_row(&prev_newer, fresh_older);
        assert_eq!(merged.last_sweep_date, "2026-11-24");
        assert_eq!(merged.last_sweep_commit, "2222222222");
        assert_eq!(
            merged.open_clusters, 0,
            "merging an older sweep record must not overwrite newer open_clusters"
        );

        let _ = fs::remove_dir_all(&base);
    }
}
