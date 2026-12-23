//! Comparing two answers, and the differences written as a witness set (`dc-ztvv.21`).
//!
//! Enforces the bank rule (owner 2026-11-21): ONLY inputs where Excel's answer differed from
//! DNA Calc's frozen prediction are exported to `bank-rows/<FUNC>.json` (`dnacalc-witness-set/1`).

use super::rng::canonical_case_key;
use super::steer::FuzzCase;
use calc_verdict::{Severity, WITNESS_SET_FORMAT, WitnessInvocation, decode_result};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};

/// True when DNA Calc's witness/invocation path returned a harness or coverage refusal (`fault:*`)
/// rather than a worksheet value or Excel error.
pub fn is_dna_fault(encoded: &str) -> bool {
    encoded.starts_with("fault:")
}

/// Return the fault kind (e.g. `"NotImplemented"`, `"ReferenceRequired"`) for a `fault:*` result.
pub fn dna_fault_kind(encoded: &str) -> Option<&str> {
    encoded.strip_prefix("fault:")
}

/// Verdict of comparing one frozen DNA Calc prediction against Excel's Touchstone reply.
#[derive(Clone, Debug)]
pub enum RowOutcome {
    Matched,
    Discrepancy {
        expected: String,
    },
    /// DNA Calc's witness/invocation path refused or faulted (`fault:*`): a harness coverage gap,
    /// counted per function in coverage tables and failure totals, never banked or clustered.
    HarnessFault {
        fault: String,
    },
    Unread {
        #[allow(dead_code)]
        reason: String,
    },
    Crashed {
        #[allow(dead_code)]
        detail: String,
    },
}

/// One judged discrepancy row with full provenance for clustering and WitnessSet export.
#[derive(Clone, Debug)]
pub struct DiscrepancyRow {
    pub case: FuzzCase,
    pub expected: String,
    pub env_id: String,
}

/// Compare Excel's encoded result against DNA Calc's frozen prediction using `calc_verdict::Severity`.
pub fn judge_pair(expected: &str, actual: &str) -> (Severity, Option<u64>) {
    if expected == actual {
        return (Severity::Exact, None);
    }
    match (decode_result(expected), decode_result(actual)) {
        (Ok(e), Ok(a)) => Severity::of(&e, &a),
        _ => (Severity::Structural, None),
    }
}

pub(super) type BankInputKey = (String, Option<(String, String)>);

pub(super) fn bank_input_key(
    function: &str,
    args: &[Value],
    separators: Option<(&str, &str)>,
) -> BankInputKey {
    (
        canonical_case_key(function, args),
        separators.map(|(decimal, thousands)| (decimal.to_owned(), thousands.to_owned())),
    )
}

/// Build a `dnacalc-witness-set/1` JSON document compatible with both
/// `calc_verdict::WitnessSet::decode` and `CalcFunc-Evidence/harvest-bank-rows.py:lane_discrepancies`.
///
/// Only discrepancy rows (`expected != calc_func`) may be passed here (the bank rule).
pub fn encode_witness_set_json(
    function: &str,
    lane: &str,
    source_path: &str,
    selection: &str,
    timestamp_utc: &str,
    envs: &BTreeMap<String, Value>,
    invocation: &WitnessInvocation,
    rows: &[&DiscrepancyRow],
) -> Result<String, String> {
    encode_witness_set_json_from(
        function,
        lane,
        source_path,
        selection,
        timestamp_utc,
        envs,
        invocation,
        rows,
        1,
    )
}

/// Same as [`encode_witness_set_json`] with an explicit 1-based starting witness sequence number
/// so multi-chunk scheduler exports assign globally unique witness IDs across chunks and resumes.
#[allow(clippy::too_many_arguments)]
pub fn encode_witness_set_json_from(
    function: &str,
    lane: &str,
    source_path: &str,
    selection: &str,
    timestamp_utc: &str,
    envs: &BTreeMap<String, Value>,
    invocation: &WitnessInvocation,
    rows: &[&DiscrepancyRow],
    start_index: usize,
) -> Result<String, String> {
    // Verify bank rule invariant: every exported row must actually differ!
    // Keep distinct separator invocations when deduplicating the same input.
    let mut seen_canonical = HashSet::with_capacity(rows.len());
    let mut unique_rows: Vec<&DiscrepancyRow> = Vec::with_capacity(rows.len());
    for &row in rows {
        if is_dna_fault(&row.case.prediction) {
            return Err(format!(
                "refusing to export DNA-side harness fault row {} ({}) into discrepancy WitnessSet",
                row.case.id, row.case.prediction
            ));
        }
        if judge_pair(&row.expected, &row.case.prediction).0 == Severity::Exact {
            return Err(format!(
                "refusing to export matching row {} into discrepancy WitnessSet",
                row.case.id
            ));
        }
        let separators = envs.get(&row.env_id).and_then(super::steer::touchstone_separators);
        if seen_canonical.insert(bank_input_key(function, &row.case.args, separators)) {
            unique_rows.push(row);
        }
    }
    let mut env_to_rid: BTreeMap<String, String> = BTreeMap::new();
    let mut readings: Vec<Value> = Vec::new();
    for row in &unique_rows {
        if !env_to_rid.contains_key(&row.env_id) {
            let rid = format!("r{}", readings.len());
            let env = envs.get(&row.env_id);
            let excel_build = env
                .and_then(|e| {
                    e.get("file_version")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .or_else(|| e.get("build").and_then(Value::as_str).filter(|s| !s.is_empty()))
                })
                .unwrap_or("unknown");
            let cpu = env
                .and_then(|e| {
                    e.get("cpu")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .or_else(|| e.get("cpu_id").and_then(Value::as_str).filter(|s| !s.is_empty()))
                })
                .unwrap_or("unknown");
            let bitness = env
                .and_then(|e| e.get("machine"))
                .and_then(Value::as_str)
                .map(|m| if m.contains("64") { "64-bit" } else { "32-bit" })
                .unwrap_or("64-bit");
            let mut reading = Map::new();
            reading.insert("id".into(), json!(rid));
            reading.insert("source".into(), json!(source_path));
            reading.insert("excel_build".into(), json!(excel_build));
            reading.insert("platform".into(), json!("Windows"));
            reading.insert("bitness".into(), json!(bitness));
            reading.insert("cpu".into(), json!(cpu));
            reading.insert("env_id".into(), json!(row.env_id));
            reading.insert("lane".into(), json!(lane));
            reading.insert("timestamp".into(), json!(timestamp_utc));
            let mut observed = invocation.clone();
            let separators = env.and_then(super::steer::touchstone_separators);
            observed.decimal_separator = separators.map(|(decimal, _)| decimal.to_owned());
            observed.thousands_separator = separators.map(|(_, thousands)| thousands.to_owned());
            reading.insert("invocation".into(), observed.to_json());
            readings.push(Value::Object(reading));
            env_to_rid.insert(row.env_id.clone(), rid);
        }
    }
    let start = start_index.max(1);
    let mut witnesses: Vec<Value> = Vec::with_capacity(unique_rows.len());
    for (idx, row) in unique_rows.iter().enumerate() {
        let rid = &env_to_rid[&row.env_id];
        witnesses.push(json!({
            "id": format!("{lane}-{function}-{:05}", start + idx),
            "reading": rid,
            "args": row.case.args,
            "expected_bits": row.expected,
            "calc_func": row.case.prediction,
        }));
    }
    let doc = json!({
        "format": WITNESS_SET_FORMAT,
        "function": function,
        "lane": lane,
        "selection": selection,
        "readings": readings,
        "witnesses": witnesses,
    });
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n";
    // Validate round-trip through the one verdict WitnessSet decoder.
    calc_verdict::WitnessSet::decode(text.as_bytes())
        .map_err(|e| format!("generated WitnessSet failed decode validation: {e}"))?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::rng::hex_f64;
    use crate::fuzz::steer::touchstone_bulk_context;
    use calc_func::trace::RouteTrace;

    #[test]
    fn witness_set_export_rejects_matching_rows_and_roundtrips_discrepancies() {
        let mut envs = BTreeMap::new();
        envs.insert(
            "b9d22089d2f5".to_owned(),
            json!({
                "file_version": "16.0.20625.20108",
                "cpu": "AMD Ryzen 7 4800H with Radeon Graphics",
                "machine": "x86-64",
                "decimal_separator": ".",
                "thousands_separator": ","
            }),
        );
        let row = DiscrepancyRow {
            case: FuzzCase {
                id: "fuzz-RATE-r00-000001".to_owned(),
                region: "rate_near_flat_and_regimes".to_owned(),
                round: 0,
                args: vec![hex_f64(10.0), hex_f64(-120.0), hex_f64(1000.0)],
                prediction: "error:Num".to_owned(),
                trace: RouteTrace::default(),
                outcome_class: "err:Num".to_owned(),
            },
            expected: "0x3fa1b74af437cf1e".to_owned(),
            env_id: "b9d22089d2f5".to_owned(),
        };
        let encoded = encode_witness_set_json(
            "RATE",
            "sf1",
            "sf1/rate-sweep/spec.json",
            "discrepancies only",
            "2026-11-23T22:30:00Z",
            &envs,
            &touchstone_bulk_context(),
            &[&row],
        )
        .expect("valid WitnessSet");
        let parsed = calc_verdict::WitnessSet::decode(encoded.as_bytes()).unwrap();
        assert_eq!(parsed.function, "RATE");
        assert_eq!(parsed.witnesses.len(), 1);
        assert_eq!(parsed.witnesses[0].calc_func.as_deref(), Some("error:Num"));
        assert_eq!(parsed.readings.len(), 1);
        assert_eq!(parsed.readings[0].excel_build.as_deref(), Some("16.0.20625.20108"));
        assert_eq!(
            parsed.readings[0].cpu.as_deref(),
            Some("AMD Ryzen 7 4800H with Radeon Graphics")
        );
        assert_eq!(parsed.readings[0].bitness.as_deref(), Some("64-bit"));
        let invocation = parsed.readings[0].invocation.as_ref().unwrap();
        assert_eq!(invocation.decimal_separator.as_deref(), Some("."));
        assert_eq!(invocation.thousands_separator.as_deref(), Some(","));

        // Verify fallback to `build`/`cpu_id` and 32-bit `machine`.
        let mut envs_32 = BTreeMap::new();
        envs_32.insert(
            "e32".to_owned(),
            json!({
                "file_version": "",
                "build": "20625",
                "cpu_id": "x86 Family 6",
                "machine": "x86"
            }),
        );
        let mut row_32 = row.clone();
        row_32.env_id = "e32".to_owned();
        let encoded_32 = encode_witness_set_json(
            "RATE",
            "sf1",
            "sf1/rate-sweep/spec.json",
            "discrepancies only",
            "2026-11-23T22:30:00Z",
            &envs_32,
            &touchstone_bulk_context(),
            &[&row_32],
        )
        .expect("32-bit fallback WitnessSet");
        let parsed_32 = calc_verdict::WitnessSet::decode(encoded_32.as_bytes()).unwrap();
        assert_eq!(parsed_32.readings[0].excel_build.as_deref(), Some("20625"));
        assert_eq!(parsed_32.readings[0].cpu.as_deref(), Some("x86 Family 6"));
        assert_eq!(parsed_32.readings[0].bitness.as_deref(), Some("32-bit"));

        let mut matching = row.clone();
        matching.expected = matching.case.prediction.clone();
        assert!(
            encode_witness_set_json(
                "RATE",
                "sf1",
                "sf1/rate-sweep/spec.json",
                "bad",
                "2026-11-23T22:30:00Z",
                &envs,
                &touchstone_bulk_context(),
                &[&matching],
            )
            .is_err()
        );

        // DNA-side harness faults (`fault:*`) must NEVER be exported to bank-rows or clustered.
        for fault in [
            "fault:ReferenceRequired",
            "fault:NotImplemented",
            "fault:ResultShape",
            "fault:WitnessReferencePosition",
        ] {
            let mut fault_row = row.clone();
            fault_row.case.prediction = fault.to_owned();
            assert!(
                encode_witness_set_json(
                    "COUNTIF",
                    "sf1",
                    "sf1/countif/spec.json",
                    "bad",
                    "2026-11-24T12:00:00Z",
                    &envs,
                    &touchstone_bulk_context(),
                    &[&fault_row],
                )
                .is_err(),
                "expected {fault} to be refused from discrepancy WitnessSet"
            );
        }

        // Duplicate canonical inputs must be deduplicated so bank-rows never contains the same row twice.
        let mut dup = row.clone();
        dup.case.id = "fuzz-RATE-b01-000099".to_owned();
        let deduped = encode_witness_set_json(
            "RATE",
            "sf1",
            "sf1/rate-sweep/spec.json",
            "discrepancies only",
            "2026-11-23T22:30:00Z",
            &envs,
            &touchstone_bulk_context(),
            &[&row, &dup],
        )
        .expect("deduped WitnessSet");
        let parsed_dedup = calc_verdict::WitnessSet::decode(deduped.as_bytes()).unwrap();
        assert_eq!(
            parsed_dedup.witnesses.len(),
            1,
            "duplicate canonical inputs should collapse to a single bank row"
        );

        dup.env_id = "space-grouping".to_owned();
        envs.insert(
            dup.env_id.clone(),
            json!({"decimal_separator": ".", "thousands_separator": "\u{a0}"}),
        );
        let both = encode_witness_set_json(
            "RATE",
            "sf1",
            "sf1/rate-sweep/spec.json",
            "discrepancies only",
            "2026-11-23T22:30:00Z",
            &envs,
            &touchstone_bulk_context(),
            &[&row, &dup],
        ).unwrap();
        let parsed = calc_verdict::WitnessSet::decode(both.as_bytes()).unwrap();
        assert_eq!(parsed.witnesses.len(), 2);
    }
}
