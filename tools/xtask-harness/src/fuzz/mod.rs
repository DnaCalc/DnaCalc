//! `cargo xtask fuzz`: questions to Excel about functions.
//!
//! - `smart`: the function fuzzer (`docs/design/function-fuzzer.md`).
//! - `batch`: the designed batches (`dnacalc-gen/1`) expanded, evaluated, asked whole and compared.
//! - `canary`: the canary sets of the function test portfolio.
//! - `deep`: the fuzzer before `smart`, out of use.
//! - `readers`: hostile workbook files for the file readers.

mod batch;
/// `crates/calc-func/batch-status.tsv`, written from verified captures (GB.8).
pub(crate) mod batch_status;
mod batch_worker;
pub mod canary;
use crate::witness::witness_call;
pub mod cluster;
pub mod coverage;
mod deep;
mod deep_shapes;
mod deep_sheets;
pub mod domain;
pub mod hints;
pub mod oracle;
pub mod readers;
pub mod rng;
mod smart;
pub mod spec_gen;
pub mod steer;

use serde_json::json;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use steer::FuzzCase;

pub const USAGE: &str = "cargo xtask fuzz (smart | batch | canary | readers | deep) ...";

/// The settings the predictions were made with.
#[derive(Clone, Debug, Default)]
pub struct FuzzConfig {
    live_invocation: Option<calc_verdict::WitnessInvocation>,
}

/// Write frozen predictions JSONL and return its SHA-256 hex digest BEFORE asking Excel.
fn freeze_predictions_with_invocation(
    path: &Path,
    function: &str,
    cases: &[FuzzCase],
    invocation: Option<&calc_verdict::WitnessInvocation>,
) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let file = fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut writer = BufWriter::new(file);
    let mut sha = calc_verdict::Sha256::new();
    for c in cases {
        let mut row = json!({
            "id": c.id,
            "function": function,
            "region": c.region,
            "round": c.round,
            "args": c.args,
            "prediction": c.prediction,
            "iterations": c.trace.iterations,
            "route_mask": format!("0x{:x}", c.trace.route_mask),
        });
        if let Some(invocation) = invocation {
            row["invocation"] = invocation.to_json();
        }
        let line = serde_json::to_string(&row).map_err(|e| e.to_string())?;
        let bytes = format!("{line}\n");
        sha.update(bytes.as_bytes());
        writer
            .write_all(bytes.as_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    writer
        .flush()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(sha.finish_hex())
}

/// ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) using only `std::time`.
pub fn utc_timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    // Civil date from Unix days (Howard Hinnant's algorithm)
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
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

pub fn run(raw: &[String]) -> ExitCode {
    let (mode, args) = raw.split_first().map_or(("", raw), |(mode, args)| (mode.as_str(), args));
    match mode {
        "smart" => smart::run(args),
        "batch" => batch::run(args),
        "canary" => canary::run(args),
        "readers" => readers::run(args),
        "deep" => deep::run(args),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
