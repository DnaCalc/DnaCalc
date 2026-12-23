//! The table of the retired fuzzers' results for each function, `crates/calc-func/fuzz-status.tsv`, as the
//! status page of dnacalc.com shows it. The steered and deep fuzzers wrote it until 23 December 2026.

use std::collections::BTreeSet;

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
