//! Calls of one function asked of Excel through Touchstone (`touchstone-client`): arguments and answers
//! in the witness form, requests cut and sent, and each answer judged only when Excel read the arguments
//! back as they were sent. The canaries use it. The function fuzzer asks whole sheets (`smart/excel.rs`).

use super::FuzzConfig;
use super::cluster::{RowOutcome, dna_fault_kind, judge_pair};
use super::rng::parse_hex_bits;
use super::steer::{FuzzCase, touchstone_bulk_context, touchstone_separators};
use calc_verdict::value::{ArrayShape, CalcArray, CalcValue, WorksheetErrorCode};
use calc_verdict::{Severity, WitnessInvocation, decode_result, encode_result};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};
use touchstone_client::{Answer, Arg, Client, Handle, Priority, RangeCell, Request};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const PROBE_WAIT: Duration = Duration::from_secs(15);

fn error_variant_to_excel(name: &str) -> Result<&'static str, String> {
    match name {
        "Null" | "#NULL!" => Ok("#NULL!"),
        "Div0" | "#DIV/0!" => Ok("#DIV/0!"),
        "Value" | "#VALUE!" => Ok("#VALUE!"),
        "Ref" | "#REF!" => Ok("#REF!"),
        "Name" | "#NAME?" => Ok("#NAME?"),
        "Num" | "#NUM!" => Ok("#NUM!"),
        "NA" | "#N/A" => Ok("#N/A"),
        other => Err(format!("unknown Excel error variant {other:?}")),
    }
}

fn excel_error_to_encoded(code: &str) -> String {
    WorksheetErrorCode::all()
        .into_iter()
        .find(|error| error.excel_spelling() == code)
        .map_or_else(
            || format!("error:{}", code.trim_start_matches('#')),
            |error| format!("error:{error:?}"),
        )
}

fn json_cell_to_range_cell(cell: &Value) -> Result<RangeCell, String> {
    match cell {
        Value::Null => Ok(RangeCell::Blank),
        Value::Bool(b) => Ok(RangeCell::Boolean(*b)),
        Value::String(s) => {
            if let Some(bits) = parse_hex_bits(cell) {
                Ok(RangeCell::Number(bits))
            } else {
                text_within_bound(s)?;
                Ok(RangeCell::Text(s.clone()))
            }
        }
        Value::Object(map) => {
            if let Some(code) = map.get("error").and_then(Value::as_str) {
                Ok(RangeCell::Error(error_variant_to_excel(code)?.to_owned()))
            } else {
                Err(format!("unsupported object cell in range: {cell}"))
            }
        }
        other => Err(format!("unsupported cell in range: {other}")),
    }
}

/// Convert one WitnessSet-encoded JSON argument to a Touchstone `Arg`.
/// Touchstone's text bound (`policy.py`: at most 1,024 characters and no NUL, for an argument and a
/// range cell alike). A text past it is refused with the whole request (CLEAN, 2026-12-12: one
/// text holding NUL ended a visit), so it is refused here and costs one unread row.
fn text_within_bound(text: &str) -> Result<(), String> {
    if text.contains('\0') {
        return Err("text holds NUL, which Touchstone refuses".to_owned());
    }
    let chars = text.chars().count();
    if chars > 1024 {
        return Err(format!("text of {chars} characters exceeds Touchstone's 1,024"));
    }
    Ok(())
}

/// Touchstone's numeric array bound (`policy.py`: at most 32 rows, 32 columns and 128 cells). A
/// larger array is refused by the service with the whole request (IRR, 2026-12-12: one 38-row
/// array ended a visit), so it is refused here and costs one unread row.
fn array_within_bound(rows: usize, cols: usize) -> Result<(), String> {
    if rows > 32 || cols > 32 || rows * cols > 128 {
        return Err(format!(
            "array {rows}x{cols} exceeds Touchstone's numeric array bound (32x32, <=128 cells)"
        ));
    }
    Ok(())
}

pub fn json_arg_to_touchstone(value: &Value) -> Result<Arg, String> {
    match value {
        Value::Null => Ok(Arg::Blank),
        Value::Bool(b) => Ok(Arg::Boolean(*b)),
        Value::String(s) => {
            if let Some(bits) = parse_hex_bits(value) {
                Ok(Arg::Number(bits))
            } else {
                text_within_bound(s)?;
                Ok(Arg::Text(s.clone()))
            }
        }
        Value::Object(map) if map.len() == 1 && map.contains_key("literal") => {
            // Written in the formula: touchstone/1 has `S` and `B`, and `mRxC` for an array
            // expression; no token writes a number or an error in the formula (dc-p0pvr).
            match json_arg_to_touchstone(&map["literal"])? {
                Arg::Text(text) => Ok(Arg::TextLiteral(text)),
                Arg::Boolean(b) => Ok(Arg::BooleanLiteral(b)),
                arg @ (Arg::Array { .. } | Arg::ArrayExpr { .. }) => Ok(arg),
                _ => Err(
                    "touchstone/1 has no token for a number, error or blank written in the formula (dc-p0pvr)"
                        .to_owned(),
                ),
            }
        }
        Value::Object(map) => {
            if let Some(code) = map.get("error").and_then(Value::as_str) {
                Ok(Arg::Error(error_variant_to_excel(code)?.to_owned()))
            } else if let Some(range) = map.get("range").and_then(Value::as_array) {
                if range.is_empty() {
                    return Err("empty range argument".into());
                }
                let (rows, cols, cells) = if range[0].is_array() {
                    let rows = range.len();
                    let cols = range[0].as_array().map_or(0, Vec::len);
                    if cols == 0 {
                        return Err("zero-column range argument".into());
                    }
                    let mut cells = Vec::with_capacity(rows * cols);
                    for row in range {
                        let row_cells = row
                            .as_array()
                            .ok_or_else(|| "ragged range argument".to_owned())?;
                        if row_cells.len() != cols {
                            return Err("ragged range argument".into());
                        }
                        for cell in row_cells {
                            cells.push(json_cell_to_range_cell(cell)?);
                        }
                    }
                    (rows, cols, cells)
                } else {
                    let mut cells = Vec::with_capacity(range.len());
                    for cell in range {
                        cells.push(json_cell_to_range_cell(cell)?);
                    }
                    (1, range.len(), cells)
                };
                if rows > 32 || cols > 32 || rows * cols > 128 {
                    return Err(format!(
                        "range {rows}x{cols} exceeds Touchstone rRxC bound (32x32, <=128 cells)"
                    ));
                }
                Ok(Arg::Range { rows, cols, cells })
            } else {
                Err(format!("unsupported object argument: {value}"))
            }
        }
        Value::Array(items) => {
            if items.is_empty() {
                return Err("empty array argument".into());
            }
            // An array expression with a cell that is not a number: `mRxC` with typed cells.
            let flat: Vec<&Value> = if items[0].is_array() {
                items
                    .iter()
                    .flat_map(|r| r.as_array().into_iter().flatten())
                    .collect()
            } else {
                items.iter().collect()
            };
            if flat.iter().any(|c| parse_hex_bits(c).is_none()) {
                // Excel reads a blank cell gathered into the expression as 0, so an array value
                // with a blank in it is not what such a request would ask.
                if flat.iter().any(|c| c.is_null()) {
                    return Err(
                        "an array expression holds no blank: Excel reads a blank cell gathered by CHOOSE as 0"
                            .into(),
                    );
                }
                let Arg::Range { rows, cols, cells } =
                    json_arg_to_touchstone(&serde_json::json!({ "range": value }))?
                else {
                    return Err("array expression argument".into());
                };
                return Ok(Arg::ArrayExpr { rows, cols, cells });
            }
            if items[0].is_array() {
                let rows = items.len();
                let cols = items[0].as_array().map_or(0, Vec::len);
                if cols == 0 {
                    return Err("zero-column array argument".into());
                }
                let mut bits = Vec::with_capacity(rows * cols);
                for row in items {
                    let cells = row
                        .as_array()
                        .ok_or_else(|| "ragged array argument".to_owned())?;
                    if cells.len() != cols {
                        return Err("ragged array argument".into());
                    }
                    for cell in cells {
                        let b = parse_hex_bits(cell)
                            .ok_or_else(|| format!("non-numeric cell in numeric array: {cell}"))?;
                        bits.push(b);
                    }
                }
                array_within_bound(rows, cols)?;
                Ok(Arg::Array { rows, cols, bits })
            } else {
                array_within_bound(1, items.len())?;
                let mut bits = Vec::with_capacity(items.len());
                for cell in items {
                    let b = parse_hex_bits(cell)
                        .ok_or_else(|| format!("non-numeric cell in 1D array: {cell}"))?;
                    bits.push(b);
                }
                Ok(Arg::Array {
                    rows: 1,
                    cols: items.len(),
                    bits,
                })
            }
        }
        other => Err(format!("unsupported JSON argument: {other}")),
    }
}

/// Convert a Touchstone result to a witness or a terminal unread/crashed outcome.
pub(crate) fn answer_to_encoded(answer: &Answer, placed_spill: bool) -> Result<String, RowOutcome> {
    // In spill mode Touchstone wraps every non-error cell in an Answer::Array (even 1x1).
    // A bare scalar indicates the batch was evaluated on the scalar sheet (anchor-only read),
    // never a valid spill answer.
    if placed_spill
        && matches!(
            answer,
            Answer::Number(_) | Answer::Boolean(_) | Answer::Text(_) | Answer::Blank
        )
    {
        return Err(RowOutcome::Unread {
            reason: "Excel spill read returned bare scalar".to_owned(),
        });
    }
    match answer {
        Answer::Number(bits) => Ok(format!("0x{bits:016x}")),
        Answer::Boolean(b) => Ok(if *b { "logical:True" } else { "logical:False" }.to_owned()),
        Answer::Text(s) => Ok(format!("text:{s}")),
        Answer::Error(code) if placed_spill && code == "#SPILL!" => Err(RowOutcome::Unread {
            reason: "Excel spill placement failed".to_owned(),
        }),
        Answer::Error(code) => Ok(excel_error_to_encoded(code)),
        Answer::Blank => Ok("empty".to_owned()),
        Answer::Unread { reason } => Err(RowOutcome::Unread {
            reason: reason.clone(),
        }),
        Answer::Crashed { detail } => Err(RowOutcome::Crashed {
            detail: detail.clone(),
        }),
        Answer::Case(_) => Err(RowOutcome::Unread {
            reason: "a sheet case answer where a call answer was expected".to_owned(),
        }),
        // Touchstone wraps an ordinary scalar in a 1x1 matrix in spill mode. Match the
        // witness invocation's existing scalar projection for a single result cell.
        Answer::Array {
            rows: 1,
            cols: 1,
            cells,
        } if cells.len() == 1 => answer_to_encoded(&cells[0], false),
        Answer::Array { rows, cols, cells } => {
            let values = cells
                .iter()
                .map(|cell| {
                    let encoded = answer_to_encoded(cell, false)?;
                    decode_result(&encoded).map_err(|reason| RowOutcome::Unread { reason })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let shape = ArrayShape {
                rows: *rows,
                cols: *cols,
            };
            CalcArray::new(shape, values)
                .and_then(|array| encode_result(&CalcValue::array(array)))
                .ok_or_else(|| RowOutcome::Unread {
                    reason: "invalid spill matrix".to_owned(),
                })
        }
    }
}

fn echo_matches_range_cell(sent: &RangeCell, echoed: &Answer) -> bool {
    match (sent, echoed) {
        (RangeCell::Number(a), Answer::Number(b)) => a == b,
        (RangeCell::Text(a), Answer::Text(b)) => a == b,
        (RangeCell::Boolean(a), Answer::Boolean(b)) => a == b,
        (RangeCell::Error(a), Answer::Error(b)) => a.eq_ignore_ascii_case(b),
        (RangeCell::Blank, Answer::Blank) => true,
        _ => false,
    }
}

/// Verify that Excel's echoed input row matches the arguments we asked for bit-for-bit.
///
/// Touchstone's `echo` wire format (`Program.cs`, `PROTOCOL.md`) flattens `Arg::Array` (`aRxC`)
/// and `Arg::Range` (`rRxC`) into `R * C` consecutive scalar `Answer` cells in `ity`/`iv`, while
/// synthetic tests may echo an `Answer::Array`; accept both faithfully.
pub fn echo_row_matches_sent(sent: &[Arg], echoed: &[Answer]) -> bool {
    let mut pos = 0usize;
    for arg in sent {
        match arg {
            Arg::Array { bits, .. } => {
                if let Some(cell @ Answer::Array { .. }) = echoed.get(pos) {
                    if !echo_matches_arg(arg, cell) {
                        return false;
                    }
                    pos += 1;
                } else {
                    if pos + bits.len() > echoed.len() {
                        return false;
                    }
                    for (expected_bits, cell) in bits.iter().zip(&echoed[pos..pos + bits.len()]) {
                        if !matches!(cell, Answer::Number(got) if got == expected_bits) {
                            return false;
                        }
                    }
                    pos += bits.len();
                }
            }
            Arg::Range { cells, .. } | Arg::ArrayExpr { cells, .. } => {
                if pos + cells.len() > echoed.len() {
                    return false;
                }
                for (expected_cell, got) in cells.iter().zip(&echoed[pos..pos + cells.len()]) {
                    if !echo_matches_range_cell(expected_cell, got) {
                        return false;
                    }
                }
                pos += cells.len();
            }
            _ => {
                let Some(cell) = echoed.get(pos) else {
                    return false;
                };
                if !echo_matches_arg(arg, cell) {
                    return false;
                }
                pos += 1;
            }
        }
    }
    pos == echoed.len()
}

/// Verify that Excel's echoed input matches the argument we asked for bit-for-bit.
pub fn echo_matches_arg(sent: &Arg, echoed: &Answer) -> bool {
    match (sent, echoed) {
        (Arg::Number(a), Answer::Number(b)) => a == b,
        (Arg::Boolean(a) | Arg::BooleanLiteral(a), Answer::Boolean(b)) => a == b,
        (Arg::Text(a) | Arg::TextLiteral(a), Answer::Text(b)) => a == b,
        (Arg::Error(a), Answer::Error(b)) => a.eq_ignore_ascii_case(b),
        (Arg::Blank, Answer::Blank) => true,
        (
            Arg::Array { rows, cols, bits },
            Answer::Array {
                rows: er,
                cols: ec,
                cells,
            },
        ) => {
            rows == er
                && cols == ec
                && cells.len() == bits.len()
                && bits
                    .iter()
                    .zip(cells)
                    .all(|(b, c)| matches!(c, Answer::Number(got) if got == b))
        }
        _ => false,
    }
}

pub(crate) fn connect_client(endpoint: Option<&Path>) -> Result<Client, String> {
    let client = match endpoint {
        None => Client::connect(),
        Some(path) => {
            let is_json = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            if is_json {
                Client::connect_endpoint(path)
            } else {
                #[cfg(unix)]
                {
                    Client::connect_unix(path)
                }
                #[cfg(not(unix))]
                {
                    Client::connect_endpoint(path)
                }
            }
        }
    };
    client.map_err(|e| format!("touchstone connect failed: {e}"))
}

pub(super) fn invocation_for(cfg: &FuzzConfig) -> WitnessInvocation {
    cfg.live_invocation
        .clone()
        .unwrap_or_else(touchstone_bulk_context)
}

pub(super) fn active_touchstone_invocation(
    client: &Client,
    priority: Priority,
) -> Result<Option<WitnessInvocation>, String> {
    if !client
        .environments()
        .values()
        .any(|env| touchstone_separators(env).is_some())
    {
        return Ok(None);
    }

    // The hello also includes retired workers. A constant numeric call identifies
    // the settings of a worker that is actually answering at this priority.
    let mut request = Request::new("ABS", vec![vec![Arg::Number(0)]]);
    request.priority = Some(priority);
    let reply = client
        .submit(request)
        .and_then(|handle| handle.wait_timeout(PROBE_WAIT))
        .map_err(|error| format!("Touchstone separator probe failed: {error}"))?;
    let env = reply
        .env_by_row
        .first()
        .and_then(Option::as_ref)
        .and_then(|env_id| reply.envs.get(env_id));
    let (decimal, thousands) = env
        .and_then(touchstone_separators)
        .ok_or("Touchstone separator probe returned no attested numeric separators")?;
    Ok(Some(WitnessInvocation {
        decimal_separator: Some(decimal.to_owned()),
        thousands_separator: Some(thousands.to_owned()),
        // The Windows user locale Excel reads and writes typed text in, as `canary requests`
        // passes it: without it calc-func refuses text such as "50%" or "2020-01-01", and the
        // sweep counted those refusals as its own faults instead of asking Excel.
        locale: env
            .and_then(|env| env.get("user_culture"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        ..touchstone_bulk_context()
    }))
}

#[derive(Clone, Debug)]
pub(crate) struct JudgedRow {
    pub outcome: RowOutcome,
    pub excel_encoded: Option<String>,
    pub env_id: String,
}

pub(crate) struct BatchReplyAggregate {
    pub rows: Vec<JudgedRow>,
    pub envs: BTreeMap<String, Value>,
    pub excel_seconds: f64,
}

struct PendingChunk {
    indices: Vec<usize>,
    sent_rows: Vec<Vec<Arg>>,
    spill: bool,
    handle: Handle,
}

fn prepare_sendable(function: &str, cases: &[FuzzCase]) -> (Vec<(usize, Vec<Arg>)>, Vec<JudgedRow>) {
    let mut judged = vec![
        JudgedRow {
            outcome: RowOutcome::Unread {
                reason: "not sent".to_owned(),
            },
            excel_encoded: None,
            env_id: "unknown".to_owned(),
        };
        cases.len()
    ];
    let mut sendable = Vec::with_capacity(cases.len());
    for (idx, c) in cases.iter().enumerate() {
        // A DNA-side fault (`fault:*`) is a harness/coverage gap, never an Excel discrepancy:
        // record it locally without spending Touchstone Excel calls, bank rows, or cluster beads.
        if let Some(fault) = dna_fault_kind(&c.prediction) {
            judged[idx].outcome = RowOutcome::HarnessFault {
                fault: fault.to_owned(),
            };
            continue;
        }
        // A call on which Excel is known to hang past the worker's deadline is held, not sent: one
        // such row would cost its batch and, twice, a quarantine of the function (dc-4pn60).
        if super::known::excel_hang_risk(function, &c.args) {
            judged[idx].outcome = RowOutcome::Unread {
                reason: "held: Excel hangs on this call (dc-4pn60)".to_owned(),
            };
            continue;
        }
        let mut converted = Vec::with_capacity(c.args.len());
        let mut bad = None;
        for a in &c.args {
            match json_arg_to_touchstone(a) {
                Ok(arg) => converted.push(arg),
                Err(e) => {
                    bad = Some(e);
                    break;
                }
            }
        }
        if let Some(reason) = bad {
            judged[idx].outcome = RowOutcome::Unread { reason };
        } else {
            sendable.push((idx, converted));
        }
    }
    (sendable, judged)
}

fn drain_one_chunk(
    chunk: PendingChunk,
    cases: &[FuzzCase],
    judged: &mut [JudgedRow],
    envs: &mut BTreeMap<String, Value>,
    config: Option<&FuzzConfig>,
) -> Result<(), String> {
    let (reply, error) = match chunk.handle.wait_timeout_with_partial(REQUEST_TIMEOUT) {
        Ok(reply) => (Some(Box::new(reply)), None),
        Err((error, partial)) => (partial, Some(error)),
    };
    if let Some(reply) = reply {
        for (k, v) in reply.envs {
            envs.entry(k).or_insert(v);
        }
        let fallback_env = reply.env_id.unwrap_or_else(|| "unknown".to_owned());
        let inputs = reply.inputs.as_deref();
        for (pos, &case_idx) in chunk.indices.iter().enumerate() {
            let answer_env = reply.env_by_row.get(pos).and_then(Option::as_ref);
            let env_id = answer_env.cloned().unwrap_or_else(|| fallback_env.clone());
            let Some(answer) = reply.rows.get(pos) else {
                judged[case_idx] = JudgedRow {
                    outcome: RowOutcome::Unread {
                        reason: "missing answer row in Touchstone reply".to_owned(),
                    },
                    excel_encoded: None,
                    env_id,
                };
                continue;
            };
            let encoded = match answer_to_encoded(answer, chunk.spill) {
                Ok(enc) => enc,
                Err(outcome) => {
                    judged[case_idx] = JudgedRow {
                        outcome,
                        excel_encoded: None,
                        env_id,
                    };
                    continue;
                }
            };
            let echo = inputs.and_then(|rows| rows.get(pos));
            if echo.is_some_and(|row| !echo_row_matches_sent(&chunk.sent_rows[pos], row)) {
                let sent = &chunk.sent_rows[pos];
                let echoed = echo.map_or(0, Vec::len);
                judged[case_idx] = JudgedRow {
                    outcome: RowOutcome::Unread {
                        reason: format!(
                            "echo input readback differed (sent {} args, got {} echo cells)",
                            sent.len(),
                            echoed
                        ),
                    },
                    excel_encoded: None,
                    env_id,
                };
                continue;
            }
            if let Some(cfg) = config {
                let predicted = cfg.live_invocation.as_ref().and_then(|invocation| {
                    invocation
                        .decimal_separator
                        .as_deref()
                        .zip(invocation.thousands_separator.as_deref())
                });
                let observed = answer_env
                    .and_then(|id| envs.get(id))
                    .and_then(touchstone_separators);
                if observed != predicted {
                    judged[case_idx] = JudgedRow {
                        outcome: RowOutcome::Unread {
                            reason: format!(
                                "Touchstone numeric separators changed: prediction {predicted:?}, answer {observed:?}"
                            ),
                        },
                        excel_encoded: None,
                        env_id,
                    };
                    continue;
                }
            }
            let pred = &cases[case_idx].prediction;
            let outcome = if let Some(fault) = dna_fault_kind(pred) {
                RowOutcome::HarnessFault {
                    fault: fault.to_owned(),
                }
            } else {
                let (severity, ulp) = judge_pair(&encoded, pred);
                if severity == Severity::Exact {
                    RowOutcome::Matched
                } else {
                    RowOutcome::Discrepancy {
                        expected: encoded.clone(),
                        severity,
                        ulp,
                    }
                }
            };
            judged[case_idx] = JudgedRow {
                outcome,
                excel_encoded: Some(encoded),
                env_id,
            };
        }
    }
    if let Some(error) = error {
        return Err(format!("touchstone request failed: {error}"));
    }
    Ok(())
}

/// Ask a single slice of cases with one priority (e.g. interactive boundary bisection).
pub(crate) fn ask_single_priority(
    client: &Client,
    function: &str,
    cases: &[FuzzCase],
    batch_size: usize,
    in_flight: usize,
    priority: Priority,
    config: Option<&FuzzConfig>,
) -> Result<BatchReplyAggregate, String> {
    if cases.is_empty() {
        return Ok(BatchReplyAggregate {
            rows: Vec::new(),
            envs: BTreeMap::new(),
            excel_seconds: 0.0,
        });
    }
    let started = Instant::now();
    let (sendable, mut judged) = prepare_sendable(function, cases);
    let chunks = request_chunks(function, cases, &sendable, batch_size)
        .into_iter()
        .map(|(indices, rows)| (priority, indices, rows))
        .collect();
    let envs = dispatch_chunks(
        client,
        function,
        chunks,
        cases,
        &mut judged,
        in_flight.max(1),
        config,
    )?;
    Ok(BatchReplyAggregate {
        rows: judged,
        envs,
        excel_seconds: started.elapsed().as_secs_f64(),
    })
}

/// The sendable rows cut into requests of at most `size` rows. A WEEKNUM that reads the week start
/// an earlier WEEKNUM of its calculation left goes into a request of such calls alone, so none
/// before it in Excel's calculation leaves one, as its prediction assumes (`week_start` none;
/// Touchstone calculates a request's rows in order and starts each request afresh, dc-snm7w).
fn request_chunks(
    function: &str,
    cases: &[FuzzCase],
    sendable: &[(usize, Vec<Arg>)],
    size: usize,
) -> Vec<(Vec<usize>, Vec<Vec<Arg>>)> {
    let (alone, together): (Vec<_>, Vec<_>) = sendable
        .iter()
        .cloned()
        .partition(|(idx, _)| crate::witness::reads_week_start(function, &cases[*idx].args));
    [together, alone]
        .iter()
        .flat_map(|group| group.chunks(size.max(1)))
        .map(|slice| slice.iter().cloned().unzip())
        .collect()
}

type RequestChunk = (Priority, Vec<usize>, Vec<Vec<Arg>>);

fn requests_spill(function: &str) -> bool {
    matches!(
        function,
        "TRANSPOSE"
            | "TRIMRANGE"
            | "RANDARRAY"
            | "TEXTSPLIT"
            | "MMULT"
            | "MINVERSE"
            | "MUNIT"
            | "FREQUENCY"
            | "LINEST"
            | "LOGEST"
            | "TREND"
            | "GROWTH"
            | "MODE.MULT"
            | "REGEXEXTRACT"
            | "MAKEARRAY"
            | "MAP"
            | "SCAN"
            | "BYROW"
            | "BYCOL"
    ) || calc_catalogue::named(function).is_some_and(|entry| {
        matches!(
            entry.id().family(),
            calc_catalogue::ported::arrays::CODE | calc_catalogue::group_pivot::CODE
        )
    })
}

fn chunk_requests_spill(
    function: &str,
    sent_rows: &[Vec<Arg>],
    cases: &[FuzzCase],
    indices: &[usize],
) -> bool {
    if requests_spill(function)
        || indices
            .iter()
            .any(|&idx| cases[idx].prediction.starts_with("array:"))
    {
        return true;
    }
    sent_rows.iter().any(|row| row_lifts(function, row))
}

/// Whether Excel lifts `function` over one of the row's arguments, a range or an array of more
/// than one cell at a parameter the catalogue lifts element-wise or per reference: the oracle then
/// asks for the spill (anchor on sheet A).
pub(crate) fn row_lifts(function: &str, row: &[Arg]) -> bool {
    let Some(entry) = calc_catalogue::named(function) else {
        return false;
    };
    row.iter().enumerate().any(|(col, arg)| {
        let origin = match arg {
            Arg::Array { rows, cols, .. } | Arg::ArrayExpr { rows, cols, .. }
                if rows * cols > 1 =>
            {
                calc_catalogue::LiftingOrigin::Array
            }
            Arg::Range { rows, cols, .. } if rows * cols > 1 => {
                calc_catalogue::LiftingOrigin::Range
            }
            _ => return false,
        };
        matches!(
            calc_catalogue::parameter_lifting(
                entry,
                col,
                calc_catalogue::LiftingMode::Dynamic,
                origin,
            ),
            Some(calc_catalogue::Lifting::Elementwise | calc_catalogue::Lifting::PerReference)
        )
    })
}

fn dispatch_chunks(
    client: &Client,
    function: &str,
    mut chunks: VecDeque<RequestChunk>,
    cases: &[FuzzCase],
    judged: &mut [JudgedRow],
    max_pending: usize,
    config: Option<&FuzzConfig>,
) -> Result<BTreeMap<String, Value>, String> {
    let mut pending = VecDeque::with_capacity(max_pending);
    let mut envs = BTreeMap::new();
    loop {
        while pending.len() < max_pending {
            let Some((priority, indices, sent_rows)) = chunks.pop_front() else {
                break;
            };
            let spill = chunk_requests_spill(function, &sent_rows, cases, &indices);
            let mut request = Request::new(function, sent_rows.clone());
            request.priority = Some(priority);
            request.echo_inputs = true;
            request.spill = spill;
            let handle = client.submit(request).map_err(|error| format!("touchstone submit failed: {error}"))?;
            pending.push_back(PendingChunk { indices, sent_rows, spill, handle });
        }
        let Some(chunk) = pending.pop_front() else {
            return Ok(envs);
        };
        drain_one_chunk(chunk, cases, judged, &mut envs, config)?;
    }
}

#[cfg(test)]
mod tests {
    /// A text with NUL or past 1,024 characters is refused here, as an argument and in a range.
    #[test]
    fn texts_past_the_touchstone_bound_are_refused() {
        assert!(json_arg_to_touchstone(&serde_json::json!("x".repeat(1024))).is_ok());
        assert!(json_arg_to_touchstone(&serde_json::json!("x".repeat(1025))).is_err());
        assert!(json_arg_to_touchstone(&serde_json::json!("a\u{0}b")).is_err());
        assert!(json_arg_to_touchstone(&serde_json::json!({"range": [["a\u{0}b"]]})).is_err());
    }

    /// A numeric array past Touchstone's bound is refused here (one unread row), not sent.
    #[test]
    fn numeric_arrays_past_the_touchstone_bound_are_refused() {
        let column = |n: usize| {
            Value::Array((0..n).map(|_| Value::Array(vec![serde_json::json!("0x3ff0000000000000")])).collect())
        };
        assert!(json_arg_to_touchstone(&column(32)).is_ok());
        assert!(json_arg_to_touchstone(&column(38)).is_err());
        let row: Vec<Value> = (0..33).map(|_| serde_json::json!("0x3ff0000000000000")).collect();
        assert!(json_arg_to_touchstone(&Value::Array(row)).is_err());
    }

    use super::*;
    use crate::fuzz::rng::hex_f64;
    use crate::fuzz::steer::evaluate_traced;
    use serde_json::json;

    /// dc-snm7w: a WEEKNUM that reads the week start (return type below 1 or from 22 up) is
    /// predicted with no week start and asked in a request of such calls alone.
    #[test]
    fn weeknum_calls_that_read_the_week_start_are_asked_alone() {
        let ctx = touchstone_bulk_context();
        let cases: Vec<FuzzCase> = [1.0, 22.0, 2.0, -1.0, 0.0, 21.0]
            .into_iter()
            .enumerate()
            .map(|(i, kind)| {
                let args = vec![hex_f64(45000.0), hex_f64(kind)];
                let (prediction, trace, outcome_class) =
                    crate::fuzz::steer::evaluate_traced("WEEKNUM", &args, &ctx);
                FuzzCase {
                    id: format!("w{i}"),
                    region: "test".to_owned(),
                    round: 0,
                    args,
                    prediction,
                    trace,
                    outcome_class,
                }
            })
            .collect();
        let predictions: Vec<&str> = cases.iter().map(|c| c.prediction.as_str()).collect();
        assert_eq!(predictions[1], "error:Num", "{predictions:?}");
        assert_eq!(predictions[3], "error:Num", "{predictions:?}");
        assert!(predictions.iter().all(|p| !p.starts_with("fault:")), "{predictions:?}");
        let (sendable, _) = prepare_sendable("WEEKNUM", &cases);
        let chunks = request_chunks("WEEKNUM", &cases, &sendable, 100);
        let indices: Vec<Vec<usize>> = chunks.into_iter().map(|(indices, _)| indices).collect();
        assert_eq!(indices, vec![vec![0, 2, 4, 5], vec![1, 3]]);
        let chunks = request_chunks("WEEKNUM", &cases, &sendable, 3);
        assert_eq!(chunks.len(), 3);
        let other = request_chunks("ABS", &cases, &sendable, 100);
        assert_eq!(other.len(), 1);
    }

    #[test]
    fn transpose_fuzz_compares_spill_dimensions_and_every_cell() {
        let args = [json!([hex_f64(1.0), hex_f64(2.0)])];
        assert!(matches!(
            json_arg_to_touchstone(&args[0]).unwrap(),
            Arg::Array {
                rows: 1,
                cols: 2,
                ..
            }
        ));
        assert!(matches!(
            json_arg_to_touchstone(&json!({"range": args[0]})).unwrap(),
            Arg::Range {
                rows: 1,
                cols: 2,
                ..
            }
        ));
        let (prediction, _, _) = evaluate_traced("TRANSPOSE", &args, &touchstone_bulk_context());
        let excel_spill = |rows, cols, second| Answer::Array {
            rows,
            cols,
            cells: vec![Answer::Number(1.0_f64.to_bits()), Answer::Number(second)],
        };
        let expected = answer_to_encoded(&excel_spill(2, 1, 2.0_f64.to_bits()), true).unwrap();
        assert_eq!(judge_pair(&expected, &prediction).0, Severity::Exact);

        let wrong_shape = answer_to_encoded(&excel_spill(1, 2, 2.0_f64.to_bits()), true).unwrap();
        assert_eq!(
            judge_pair(&wrong_shape, &prediction).0,
            Severity::Structural
        );

        let wrong_cell =
            answer_to_encoded(&excel_spill(2, 1, 2.0_f64.to_bits() + 1), true).unwrap();
        assert_ne!(judge_pair(&wrong_cell, &prediction).0, Severity::Exact);

        let spill_error = Answer::Error("#SPILL!".to_owned());
        assert!(matches!(
            answer_to_encoded(&spill_error, true),
            Err(RowOutcome::Unread { reason }) if reason == "Excel spill placement failed"
        ));
        let matrix_with_error = Answer::Array {
            rows: 2,
            cols: 1,
            cells: vec![spill_error, Answer::Number(2.0_f64.to_bits())],
        };
        let encoded = answer_to_encoded(&matrix_with_error, true).unwrap();
        let decoded = decode_result(&encoded).unwrap();
        assert_eq!(
            decoded.as_array().unwrap().get(0, 0).unwrap().as_error(),
            Some(WorksheetErrorCode::Spill)
        );
    }

    #[test]
    fn spill_mode_rejects_bare_scalar_reply_as_unread() {
        for bare in [
            Answer::Number(1.0_f64.to_bits()),
            Answer::Boolean(true),
            Answer::Text("a".to_owned()),
            Answer::Blank,
        ] {
            assert!(
                matches!(
                    answer_to_encoded(&bare, true),
                    Err(RowOutcome::Unread { .. })
                ),
                "spill mode must not treat bare scalar {bare:?} as a spill answer"
            );
        }
        // A legitimate 1x1 spill matrix still projects to its scalar cell.
        let one_by_one = Answer::Array {
            rows: 1,
            cols: 1,
            cells: vec![Answer::Number(1.0_f64.to_bits())],
        };
        assert_eq!(answer_to_encoded(&one_by_one, true).unwrap(), hex_f64(1.0));
    }

    #[test]
    fn lifting_and_trimming_functions_are_read_as_spills() {
        for function in [
            "TRIMRANGE",
            "TRANSPOSE",
            "WRAPROWS",
            "RANDARRAY",
            "TEXTSPLIT",
            "MMULT",
        ] {
            assert!(requests_spill(function), "{function}");
        }
        // Scalar functions only request spill when a chunk actually lifts or predicts an array
        // (tested in requests_spill_covers_array_functions_and_lifted_scalar_chunks).
        for function in ["ABS", "ISEVEN", "ISODD"] {
            assert!(!requests_spill(function), "{function}");
        }
    }

    #[test]
    fn unique_fuzz_compares_published_spill_cells() {
        let args = [json!({"range": [[null, hex_f64(4.0)]]})];
        let (prediction, _, _) = evaluate_traced("UNIQUE", &args, &touchstone_bulk_context());
        let excel = Answer::Array {
            rows: 1,
            cols: 2,
            cells: vec![
                Answer::Number(0.0_f64.to_bits()),
                Answer::Number(4.0_f64.to_bits()),
            ],
        };
        let expected = answer_to_encoded(&excel, true).unwrap();
        assert_eq!(
            judge_pair(&expected, &prediction).0,
            Severity::Exact,
            "{prediction}"
        );
    }

    #[test]
    fn requests_spill_covers_array_functions_and_lifted_scalar_chunks() {
        for name in [
            "RANDARRAY",
            "TEXTSPLIT",
            "MMULT",
            "MINVERSE",
            "MUNIT",
            "TRANSPOSE",
            "TRIMRANGE",
            "SEQUENCE",
        ] {
            assert!(requests_spill(name), "{name} must request spill mode");
        }
        let scalar = vec![vec![Arg::Number(1.0_f64.to_bits())]];
        let array = vec![vec![Arg::Array {
            rows: 2,
            cols: 1,
            bits: vec![1.0_f64.to_bits(), 2.0_f64.to_bits()],
        }]];
        let scalar_case = vec![FuzzCase {
            id: "c0".into(),
            region: "r".into(),
            round: 0,
            args: vec![],
            prediction: "logical:False".into(),
            trace: Default::default(),
            outcome_class: "logical".into(),
        }];
        let array_case = vec![FuzzCase {
            id: "c1".into(),
            region: "r".into(),
            round: 0,
            args: vec![],
            prediction: "array:2x1:[logical:False,logical:True]".into(),
            trace: Default::default(),
            outcome_class: "array".into(),
        }];
        assert!(!chunk_requests_spill("ISEVEN", &scalar, &scalar_case, &[0]));
        assert!(chunk_requests_spill("ISEVEN", &array, &array_case, &[0]));
        assert!(!chunk_requests_spill("ISODD", &scalar, &scalar_case, &[0]));
        assert!(chunk_requests_spill("ISODD", &array, &array_case, &[0]));
        assert!(!chunk_requests_spill("ABS", &scalar, &scalar_case, &[0]));
        assert!(chunk_requests_spill("ABS", &array, &scalar_case, &[0]));
        assert!(!chunk_requests_spill("SUM", &array, &scalar_case, &[0]));
    }

    #[test]
    fn echo_row_matches_flattened_touchstone_array_and_rejects_mismatch() {
        let b0 = (-100.0_f64).to_bits();
        let b1 = (60.0_f64).to_bits();
        let b2 = (60.0_f64).to_bits();
        let g = (0.1_f64).to_bits();
        let sent = vec![
            Arg::Array {
                rows: 3,
                cols: 1,
                bits: vec![b0, b1, b2],
            },
            Arg::Number(g),
        ];
        // Real Touchstone wire echo flattens a3x1 + n into 4 scalar Answer::Number entries.
        let flat_echo = vec![
            Answer::Number(b0),
            Answer::Number(b1),
            Answer::Number(b2),
            Answer::Number(g),
        ];
        assert!(echo_row_matches_sent(&sent, &flat_echo));

        // Single-bit change in any array cell must be rejected as unread.
        let mut bad_echo = flat_echo.clone();
        bad_echo[1] = Answer::Number(b1 ^ 1);
        assert!(!echo_row_matches_sent(&sent, &bad_echo));

        // Missing trailing scalar arg must be rejected.
        assert!(!echo_row_matches_sent(&sent, &flat_echo[..3]));

        // Matrix-form echo is also accepted.
        let matrix_echo = vec![
            Answer::Array {
                rows: 3,
                cols: 1,
                cells: vec![Answer::Number(b0), Answer::Number(b1), Answer::Number(b2)],
            },
            Answer::Number(g),
        ];
        assert!(echo_row_matches_sent(&sent, &matrix_echo));
    }

}
