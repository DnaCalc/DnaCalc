//! The same chunk worker is compiled into xtask and the historical evaluator binary.

use super::witness_call::{DirectCaller, WitnessInput, WitnessOutcome, touchstone_bulk_context};
use calc_func::value::CalcValue;
use calc_verdict::batch::{AnswerDigestHasher, ArgDigestHasher, CHUNK_ROWS, ValueToken};
use calc_verdict::generator::{self, Argument, Batch};
use std::fs;
use std::io::{self, BufWriter, Write};
use std::thread;

pub(super) const MAX_THREADS: usize = 256;

fn generator_arg_to_witness_input(arg: &Argument) -> Result<WitnessInput, String> {
    match arg {
        Argument::Number(bits) => Ok(WitnessInput::Value(CalcValue::number(f64::from_bits(
            *bits,
        )))),
        Argument::Logical(b) => Ok(WitnessInput::Value(CalcValue::logical(*b))),
        Argument::Text(t) => Ok(WitnessInput::Value(CalcValue::text(t.clone()))),
        Argument::Blank => Ok(WitnessInput::Value(CalcValue::empty())),
        Argument::Error(literal) => {
            let tok = ValueToken::from_excel_error(literal);
            let val = tok.to_calc_value().ok_or_else(|| {
                format!("unsupported error literal {literal:?} in generator argument")
            })?;
            Ok(WitnessInput::Value(val))
        }
    }
}

fn outcome_to_token(outcome: WitnessOutcome) -> ValueToken {
    match outcome {
        WitnessOutcome::Value(v) => ValueToken::from_calc_value(&v),
        WitnessOutcome::Fault(kind) => ValueToken::Fault(kind),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkSummary {
    pub arg_digest: String,
    pub answer_digest: String,
    pub numbers: u64,
    pub errors: u64,
    pub other: u64,
    pub faults: u64,
}

pub struct ChunkEvalResult {
    pub summary: ChunkSummary,
    pub tokens: Vec<ValueToken>,
}

/// Evaluate `range` of `(batch, call_idx)` in-process across `threads` worker threads using the
/// shared direct `CalcValue` witness invocation path.
pub(super) fn evaluate_range_in_process(
    batch: &Batch,
    call_idx: usize,
    range: std::ops::Range<u64>,
    threads: usize,
) -> Result<ChunkEvalResult, String> {
    let call = batch.calls.get(call_idx).ok_or("call index out of range")?;
    let total = range
        .end
        .checked_sub(range.start)
        .ok_or("invalid chunk range")?;
    if range.end > batch.len() {
        return Err(format!(
            "{}: range {:?} outside 0..{}",
            batch.name,
            range,
            batch.len()
        ));
    }
    if total > CHUNK_ROWS || threads == 0 || threads > MAX_THREADS {
        return Err("invalid chunk size or worker count".into());
    }
    let context = touchstone_bulk_context();
    let per_thread = (total as usize).div_ceil(threads).max(1) as u64;

    let mut slices = Vec::new();
    let mut cur = range.start;
    while cur < range.end {
        let next = cur.saturating_add(per_thread).min(range.end);
        slices.push(cur..next);
        cur = next;
    }

    let (arg_digest, parts): (String, Vec<Vec<ValueToken>>) =
        thread::scope(|scope| -> Result<(String, Vec<Vec<ValueToken>>), String> {
            let arg_handle = scope.spawn(|| {
                let mut arg_hasher = ArgDigestHasher::new();
                batch.visit(range.clone(), call_idx, |_i, args| {
                    arg_hasher.push_generator_row(args);
                    Ok(())
                })?;
                Ok(arg_hasher.finish_hex())
            });
            let handles: Vec<_> = slices
                .into_iter()
                .map(|sub| {
                    let ctx_ref = &context;
                    let func = call.function.as_str();
                    scope.spawn(move || {
                        let mut caller = DirectCaller::new(func, None, Some(ctx_ref), true);
                        let mut rows = Vec::with_capacity((sub.end - sub.start) as usize);
                        let mut inputs = Vec::with_capacity(8);
                        batch.visit(sub, call_idx, |_i, args| {
                            inputs.clear();
                            for a in args {
                                inputs.push(generator_arg_to_witness_input(a)?);
                            }
                            rows.push(outcome_to_token(caller.call(&inputs)));
                            Ok(())
                        })?;
                        Ok(rows)
                    })
                })
                .collect();
            let mut collected = Vec::with_capacity(handles.len());
            for h in handles {
                let rows: Result<Vec<ValueToken>, String> = h
                    .join()
                    .map_err(|_| "chunk worker thread panicked".to_owned())?;
                collected.push(rows?);
            }
            let digest: Result<String, String> = arg_handle
                .join()
                .map_err(|_| "arg digest thread panicked".to_owned())?;
            Ok((digest?, collected))
        })?;

    let mut ans_hasher = AnswerDigestHasher::new(&arg_digest);
    let mut tokens = Vec::with_capacity(total as usize);
    let mut numbers = 0u64;
    let mut errors = 0u64;
    let mut other = 0u64;
    let mut faults = 0u64;

    for part in parts {
        for tok in part {
            ans_hasher.push_token(&tok);
            match &tok {
                ValueToken::Number(_) => numbers += 1,
                ValueToken::Error(_) | ValueToken::TransportError(_) => errors += 1,
                ValueToken::Fault(_) => faults += 1,
                _ => other += 1,
            }
            tokens.push(tok);
        }
    }
    let answer_digest = ans_hasher.finish_hex();
    Ok(ChunkEvalResult {
        summary: ChunkSummary {
            arg_digest,
            answer_digest,
            numbers,
            errors,
            other,
            faults,
        },
        tokens,
    })
}

pub(super) fn eval_chunk_worker(args: &[String]) -> Result<(), String> {
    let (recipe_path, batch_name, call_idx_s, start_s, end_s, threads_s, emit_tokens) = match args {
        [r, b, c, s, e, t, mode] if matches!(mode.as_str(), "tokens" | "summary") => {
            (r, b, c, s, e, t, mode == "tokens")
        }
        _ => return Err("invalid __eval_chunk arguments".into()),
    };
    let call_idx: usize = call_idx_s.parse().map_err(|_| "invalid call_idx")?;
    let start: u64 = start_s.parse().map_err(|_| "invalid start")?;
    let end: u64 = end_s.parse().map_err(|_| "invalid end")?;
    let threads: usize = threads_s.parse().map_err(|_| "invalid threads")?;

    let text = fs::read_to_string(recipe_path).map_err(|e| format!("{recipe_path}: {e}"))?;
    let batches = generator::parse(&text).map_err(|e| format!("{recipe_path}: {e}"))?;
    let batch = batches
        .iter()
        .find(|b| b.name == *batch_name)
        .ok_or_else(|| format!("batch {batch_name} not found in {recipe_path}"))?;

    let res = evaluate_range_in_process(batch, call_idx, start..end, threads)?;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let s = &res.summary;
    writeln!(
        out,
        "META\t{}\t{}\t{}\t{}\t{}\t{}",
        s.arg_digest, s.answer_digest, s.numbers, s.errors, s.other, s.faults
    )
    .map_err(|e| e.to_string())?;
    if emit_tokens {
        let mut buf = String::with_capacity(32);
        for tok in &res.tokens {
            buf.clear();
            tok.write_encoded(&mut buf);
            writeln!(out, "{buf}").map_err(|e| e.to_string())?;
        }
    }
    out.flush().map_err(|e| e.to_string())
}
