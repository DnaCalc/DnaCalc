//! Lossless typed value tokens and SHA-256 chunk digest framing for generator batches
//! (`docs/research/smart-fuzzer-plan.md`, section 5.1).
//!
//! Every `CalcValue` variant — including signed zeros, NaN payloads, lone UTF-16 surrogates, all
//! 14 worksheet errors, `Empty`, `Missing`, rectangular `CalcArray`s (including nested arrays),
//! and `ReferenceLike` values (single-area, multi-area union, and 3-D sheet spans) — maps to a
//! canonical `ValueToken` string such that two `CalcValue`s have equal tokens if and only if
//! [`crate::compare`] returns `None`.
//!
//! Raw transport-only errors from Excel (`#UNKNOWN!`, `#CODE<n>`) and single-call crash markers
//! have their own tags, and engine-only faults (`fault:<kind>`) occupy a disjoint namespace that
//! never matches an Excel reading.

use crate::Sha256;
use crate::generator::Argument;
use crate::json::{parse_bits, parse_units};
use crate::typed::{compare, error_from_literal, error_from_name, error_name};
use crate::value::{
    ArrayShape, CalcArray, CalcValue, CellKey, CoreValue, ExcelText, GridArea, ReferenceLike,
    SheetId, WorksheetErrorCode,
};
use crate::witness::Severity;
use std::fmt::{self, Write as _};

/// Standard row count of one generator batch chunk (the final chunk may be shorter).
pub const CHUNK_ROWS: u64 = 65_536;

/// Domain prefix for chunk argument stream digests.
pub const BATCH_ARGS_DOMAIN: &str = "dnacalc-batch-args/1";

/// Domain prefix for chunk answer stream digests.
pub const BATCH_ANSWERS_DOMAIN: &str = "dnacalc-batch-answers/1";

/// Lossless typed token for batch arguments, Excel answers, and engine outcomes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueToken {
    /// Binary64 bits (`n:<16 lowercase hex digits>`).
    Number(u64),
    /// Logical (`b:1` or `b:0`).
    Logical(bool),
    /// Blank worksheet cell (`z`).
    Empty,
    /// Omitted argument (`m`).
    Missing,
    /// UTF-16 code units (`t:<4 lowercase hex digits per code unit>`).
    Text(ExcelText),
    /// One of the 14 modelled worksheet errors (`e:<wire_name>`).
    Error(WorksheetErrorCode),
    /// Raw transport error outside the 14 modelled codes, e.g. `#UNKNOWN!` or `#CODE2044`
    /// (`e_raw:<4 lowercase hex digits per UTF-16 code unit>`).
    TransportError(ExcelText),
    /// Touchstone single-call crash record (`crash:<4 lowercase hex digits per UTF-16 code unit>`).
    TransportCrash(ExcelText),
    /// Rectangular array in row-major order (`a:<rows>x<cols>[<byte_len>:<elem>;...]`).
    Array {
        rows: usize,
        cols: usize,
        cells: Vec<ValueToken>,
    },
    /// Worksheet reference with full sheet slot, generation, and 1-based bounds per area
    /// (`r:<count>[<slot>:<gen>:<top>:<left>:<bottom>:<right>;...]`).
    Reference(ReferenceLike),
    /// Engine-only fault (`fault:<kind>`), disjoint from all Excel answers.
    Fault(String),
}

fn write_hex_units(out: &mut String, units: &[u16]) {
    for unit in units {
        let _ = write!(out, "{unit:04x}");
    }
}

impl ValueToken {
    /// Encode the typed value as judged by `crate::compare`. The encoding carries array shape and
    /// cells, and leaves out array exposure, which the comparator also ignores.
    pub fn from_calc_value(value: &CalcValue) -> Self {
        match value.core() {
            CoreValue::Number(n) => Self::Number(n.to_bits()),
            CoreValue::Logical(b) => Self::Logical(*b),
            CoreValue::Empty => Self::Empty,
            CoreValue::Missing => Self::Missing,
            CoreValue::Text(t) => Self::Text(t.clone()),
            CoreValue::Error(code) => Self::Error(*code),
            CoreValue::Array(array) => {
                let shape = array.shape();
                Self::Array {
                    rows: shape.rows,
                    cols: shape.cols,
                    cells: array.iter_row_major().map(Self::from_calc_value).collect(),
                }
            }
            CoreValue::Reference(r) => Self::Reference(r.clone()),
        }
    }

    /// Convert back to `CalcValue` when the token represents an in-model value (not a raw
    /// transport error, transport crash, or engine fault).
    pub fn to_calc_value(&self) -> Option<CalcValue> {
        match self {
            Self::Number(bits) => Some(CalcValue::number(f64::from_bits(*bits))),
            Self::Logical(b) => Some(CalcValue::logical(*b)),
            Self::Empty => Some(CalcValue::empty()),
            Self::Missing => Some(CalcValue::missing()),
            Self::Text(t) => Some(CalcValue::text(t.clone())),
            Self::Error(code) => Some(CalcValue::error(*code)),
            Self::Array { rows, cols, cells } => {
                let decoded: Option<Vec<CalcValue>> =
                    cells.iter().map(Self::to_calc_value).collect();
                CalcArray::new(
                    ArrayShape {
                        rows: *rows,
                        cols: *cols,
                    },
                    decoded?,
                )
                .map(CalcValue::array)
            }
            Self::Reference(r) => Some(CalcValue::reference(r.clone())),
            Self::TransportError(_) | Self::TransportCrash(_) | Self::Fault(_) => None,
        }
    }

    /// Encode an Excel error literal (`#DIV/0!`, `#UNKNOWN!`, `#CODE2044`, ...).
    /// Known 14-code worksheet errors take `Self::Error`; transport-only codes take
    /// `Self::TransportError`.
    pub fn from_excel_error(literal: &str) -> Self {
        if let Some(code) = error_from_literal(literal) {
            Self::Error(code)
        } else {
            Self::TransportError(ExcelText::from_utf16_code_units(
                literal.encode_utf16().collect(),
            ))
        }
    }

    /// Encode a Touchstone single-call crash detail.
    pub fn from_transport_crash(detail: &str) -> Self {
        Self::TransportCrash(ExcelText::from_utf16_code_units(
            detail.encode_utf16().collect(),
        ))
    }

    /// Construct a validated engine-only fault (`fault:<kind>`).
    pub fn fault(kind: impl Into<String>) -> Result<Self, String> {
        let kind = kind.into();
        let kind = match kind.strip_prefix("fault:") {
            Some(rest) => rest.to_owned(),
            None => kind,
        };
        if kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(format!("invalid engine fault kind {kind:?}"));
        }
        Ok(Self::Fault(kind))
    }

    /// Map a `generator::Argument` to its Touchstone cell-argument kind (`n`, `s`, `b`, `e`, `z`)
    /// and lossless `ValueToken`.
    pub fn from_generator_arg(arg: &Argument) -> (&'static str, Self) {
        match arg {
            Argument::Number(bits) => ("n", Self::Number(*bits)),
            Argument::Logical(b) => ("b", Self::Logical(*b)),
            Argument::Text(t) => ("s", Self::Text(t.clone())),
            Argument::Error(e) => ("e", Self::from_excel_error(e)),
            Argument::Blank => ("z", Self::Empty),
        }
    }

    /// True when this token is an engine-only `fault:<kind>`.
    pub fn is_fault(&self) -> bool {
        match self {
            Self::Fault(_) => true,
            Self::Array { cells, .. } => cells.iter().any(Self::is_fault),
            _ => false,
        }
    }

    /// Append the canonical token representation to `out`.
    pub fn write_encoded(&self, out: &mut String) {
        match self {
            Self::Number(bits) => {
                let _ = write!(out, "n:{bits:016x}");
            }
            Self::Logical(b) => out.push_str(if *b { "b:1" } else { "b:0" }),
            Self::Empty => out.push('z'),
            Self::Missing => out.push('m'),
            Self::Text(t) => {
                out.push_str("t:");
                write_hex_units(out, t.utf16_code_units());
            }
            Self::Error(code) => {
                out.push_str("e:");
                out.push_str(error_name(*code));
            }
            Self::TransportError(raw) => {
                out.push_str("e_raw:");
                write_hex_units(out, raw.utf16_code_units());
            }
            Self::TransportCrash(detail) => {
                out.push_str("crash:");
                write_hex_units(out, detail.utf16_code_units());
            }
            Self::Array { rows, cols, cells } => {
                let _ = write!(out, "a:{rows}x{cols}[");
                let mut cell_buf = String::new();
                for cell in cells {
                    cell_buf.clear();
                    cell.write_encoded(&mut cell_buf);
                    let _ = write!(out, "{}:{cell_buf};", cell_buf.len());
                }
                out.push(']');
            }
            Self::Reference(r) => {
                let areas = r.areas();
                let _ = write!(out, "r:{}[", areas.len());
                for area in areas {
                    let sheet = area.sheet();
                    let first = area.first();
                    let last = area.last();
                    let _ = write!(
                        out,
                        "{}:{}:{}:{}:{}:{};",
                        sheet.slot(),
                        sheet.generation(),
                        first.row(),
                        first.column(),
                        last.row(),
                        last.column()
                    );
                }
                out.push(']');
            }
            Self::Fault(kind) => {
                out.push_str("fault:");
                out.push_str(kind);
            }
        }
    }

    /// Canonical string representation of this token.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        self.write_encoded(&mut out);
        out
    }

    /// Parse a canonical token string back into a `ValueToken`, rejecting non-canonical or
    /// malformed encodings.
    pub fn decode(text: &str) -> Result<Self, String> {
        if text == "z" {
            return Ok(Self::Empty);
        }
        if text == "m" {
            return Ok(Self::Missing);
        }
        if text == "b:1" {
            return Ok(Self::Logical(true));
        }
        if text == "b:0" {
            return Ok(Self::Logical(false));
        }
        if let Some(hex) = text.strip_prefix("n:") {
            let bits = parse_bits(hex).ok_or_else(|| format!("invalid number token {text:?}"))?;
            return Ok(Self::Number(bits));
        }
        if let Some(hex) = text.strip_prefix("t:") {
            let units = parse_units(hex).ok_or_else(|| format!("invalid text token {text:?}"))?;
            return Ok(Self::Text(ExcelText::from_utf16_code_units(units)));
        }
        if let Some(name) = text.strip_prefix("e:") {
            let code =
                error_from_name(name).ok_or_else(|| format!("unknown error token {text:?}"))?;
            return Ok(Self::Error(code));
        }
        if let Some(hex) = text.strip_prefix("e_raw:") {
            let units = parse_units(hex)
                .ok_or_else(|| format!("invalid transport error token {text:?}"))?;
            if let Ok(decoded_utf8) = String::from_utf16(&units)
                && error_from_literal(&decoded_utf8).is_some()
            {
                return Err(format!(
                    "modelled worksheet error {decoded_utf8:?} must use canonical e:<name> token"
                ));
            }
            return Ok(Self::TransportError(ExcelText::from_utf16_code_units(
                units,
            )));
        }
        if let Some(hex) = text.strip_prefix("crash:") {
            let units = parse_units(hex).ok_or_else(|| format!("invalid crash token {text:?}"))?;
            return Ok(Self::TransportCrash(ExcelText::from_utf16_code_units(
                units,
            )));
        }
        if let Some(kind) = text.strip_prefix("fault:") {
            if kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(format!("invalid fault token {text:?}"));
            }
            return Ok(Self::Fault(kind.to_owned()));
        }
        if let Some(rest) = text.strip_prefix("a:") {
            let (dims, body) = rest
                .split_once('[')
                .ok_or_else(|| format!("missing '[' in array token {text:?}"))?;
            let body = body
                .strip_suffix(']')
                .ok_or_else(|| format!("missing ']' in array token {text:?}"))?;
            let (r_str, c_str) = dims
                .split_once('x')
                .ok_or_else(|| format!("invalid array shape in {text:?}"))?;
            let rows = parse_canonical_usize(r_str)
                .filter(|&n| n > 0)
                .ok_or_else(|| format!("invalid array rows in {text:?}"))?;
            let cols = parse_canonical_usize(c_str)
                .filter(|&n| n > 0)
                .ok_or_else(|| format!("invalid array cols in {text:?}"))?;
            let expected = rows
                .checked_mul(cols)
                .filter(|&count| count <= body.len() / 4)
                .ok_or_else(|| format!("array shape overflow in {text:?}"))?;
            let mut cells = Vec::with_capacity(expected);
            let mut cursor = body;
            while !cursor.is_empty() {
                let (len_str, after_colon) = cursor
                    .split_once(':')
                    .ok_or_else(|| format!("malformed array element length in {text:?}"))?;
                let elem_len = parse_canonical_usize(len_str)
                    .ok_or_else(|| format!("invalid array element length in {text:?}"))?;
                let (elem_str, suffix) = after_colon
                    .split_at_checked(elem_len)
                    .ok_or_else(|| format!("truncated array element in {text:?}"))?;
                cursor = suffix
                    .strip_prefix(';')
                    .ok_or_else(|| format!("unframed array element in {text:?}"))?;
                if cells.len() == expected {
                    return Err(format!("extra array elements in {text:?}"));
                }
                cells.push(Self::decode(elem_str)?);
            }
            if cells.len() != expected {
                return Err(format!(
                    "array token declares {rows}x{cols} ({expected}) cells, found {}",
                    cells.len()
                ));
            }
            return Ok(Self::Array { rows, cols, cells });
        }
        if let Some(rest) = text.strip_prefix("r:") {
            let (count_str, body) = rest
                .split_once('[')
                .ok_or_else(|| format!("missing '[' in reference token {text:?}"))?;
            let body = body
                .strip_suffix(']')
                .ok_or_else(|| format!("missing ']' in reference token {text:?}"))?;
            let count = parse_canonical_usize(count_str)
                .filter(|&n| n > 0 && n <= body.len() / 12)
                .ok_or_else(|| format!("invalid reference area count in {text:?}"))?;
            let mut areas = Vec::with_capacity(count);
            let mut cursor = body;
            while !cursor.is_empty() {
                let (entry, after_semi) = cursor
                    .split_once(';')
                    .ok_or_else(|| format!("unterminated reference area in {text:?}"))?;
                let parts: Vec<&str> = entry.split(':').collect();
                if parts.len() != 6 {
                    return Err(format!("invalid reference area {entry:?}"));
                }
                let slot = parse_canonical_u32(parts[0])
                    .ok_or_else(|| format!("invalid sheet slot in {entry:?}"))?;
                let generation = parse_canonical_u32(parts[1])
                    .ok_or_else(|| format!("invalid sheet generation in {entry:?}"))?;
                let top = parse_canonical_u32(parts[2])
                    .ok_or_else(|| format!("invalid top row in {entry:?}"))?;
                let left = parse_canonical_u32(parts[3])
                    .ok_or_else(|| format!("invalid left col in {entry:?}"))?;
                let bottom = parse_canonical_u32(parts[4])
                    .ok_or_else(|| format!("invalid bottom row in {entry:?}"))?;
                let right = parse_canonical_u32(parts[5])
                    .ok_or_else(|| format!("invalid right col in {entry:?}"))?;
                if top > bottom || left > right {
                    return Err(format!("non-normalized area bounds in {entry:?}"));
                }
                let sheet = SheetId::from_parts(slot, generation);
                let first = CellKey::new(sheet, top, left).map_err(|e| e.to_string())?;
                let last = CellKey::new(sheet, bottom, right).map_err(|e| e.to_string())?;
                let area = GridArea::new(first, last).map_err(|e| e.to_string())?;
                if areas.len() == count {
                    return Err(format!("extra reference areas in {text:?}"));
                }
                areas.push(area);
                cursor = after_semi;
            }
            if areas.len() != count {
                return Err(format!(
                    "reference declares {count} areas, found {}",
                    areas.len()
                ));
            }
            let reference = ReferenceLike::three_d(areas).map_err(|e| e.to_string())?;
            return Ok(Self::Reference(reference));
        }
        Err(format!("unknown value token {text:?}"))
    }

    /// Compare an Excel reading against an engine outcome. Engine `Fault` values never match Excel.
    /// Returns `None` on exact bit/type match, or `Some((Severity, ulp))` on discrepancy.
    pub fn judge_against_excel(excel: &Self, actual: &Self) -> Option<(Severity, Option<u64>)> {
        if excel.is_fault() || actual.is_fault() {
            return Some((Severity::Structural, None));
        }
        if excel == actual {
            return None;
        }
        match (excel.to_calc_value(), actual.to_calc_value()) {
            (Some(ev), Some(av)) => {
                debug_assert!(compare(&ev, &av).is_some());
                Some(Severity::of(&ev, &av))
            }
            _ => Some((Severity::Structural, None)),
        }
    }

    /// Compare two same-host engine outcomes (`batch diff`), returning `None` when identical
    /// (including identical engine faults) and `Some((Severity, ulp))` when changed.
    pub fn judge_same_host(before: &Self, after: &Self) -> Option<(Severity, Option<u64>)> {
        if before == after {
            return None;
        }
        match (before.to_calc_value(), after.to_calc_value()) {
            (Some(bv), Some(av)) => Some(Severity::of(&bv, &av)),
            _ => Some((Severity::Structural, None)),
        }
    }
}

impl fmt::Display for ValueToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.encode())
    }
}

fn parse_canonical_usize(s: &str) -> Option<usize> {
    if s.is_empty() || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    s.parse().ok()
}

fn parse_canonical_u32(s: &str) -> Option<u32> {
    if s.is_empty() || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    s.parse().ok()
}

/// Streaming SHA-256 hasher for a chunk's argument stream (`dnacalc-batch-args/1`).
pub struct ArgDigestHasher {
    sha: Sha256,
    scratch: String,
}

impl Default for ArgDigestHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl ArgDigestHasher {
    pub fn new() -> Self {
        let mut sha = Sha256::new();
        sha.update(BATCH_ARGS_DOMAIN.as_bytes());
        sha.update(b"\n");
        Self {
            sha,
            scratch: String::with_capacity(64),
        }
    }

    /// Append one invocation's `generator::Argument`s in order.
    pub fn push_generator_row(&mut self, args: &[Argument]) {
        self.sha.update(&(args.len() as u64).to_be_bytes());
        for arg in args {
            self.scratch.clear();
            let kind = match arg {
                Argument::Number(bits) => {
                    let _ = write!(self.scratch, "n:{bits:016x}");
                    "n"
                }
                Argument::Logical(b) => {
                    self.scratch.push_str(if *b { "b:1" } else { "b:0" });
                    "b"
                }
                Argument::Text(t) => {
                    self.scratch.push_str("t:");
                    write_hex_units(&mut self.scratch, t.utf16_code_units());
                    "s"
                }
                Argument::Error(e) => {
                    ValueToken::from_excel_error(e).write_encoded(&mut self.scratch);
                    "e"
                }
                Argument::Blank => {
                    self.scratch.push('z');
                    "z"
                }
            };
            self.sha.update(&(kind.len() as u64).to_be_bytes());
            self.sha.update(kind.as_bytes());
            self.sha.update(&(self.scratch.len() as u64).to_be_bytes());
            self.sha.update(self.scratch.as_bytes());
        }
    }

    /// Append one invocation's pre-encoded `(touchstone_kind, ValueToken)` pairs in order.
    pub fn push_typed_row(&mut self, args: &[(&str, ValueToken)]) {
        self.sha.update(&(args.len() as u64).to_be_bytes());
        for (kind, token) in args {
            self.sha.update(&(kind.len() as u64).to_be_bytes());
            self.sha.update(kind.as_bytes());
            self.scratch.clear();
            token.write_encoded(&mut self.scratch);
            self.sha.update(&(self.scratch.len() as u64).to_be_bytes());
            self.sha.update(self.scratch.as_bytes());
        }
    }

    pub fn finish_hex(self) -> String {
        self.sha.finish_hex()
    }
}

/// Streaming SHA-256 hasher for a chunk's answer stream (`dnacalc-batch-answers/1`), bound to its
/// 64-digit lowercase hex `arg_digest`.
pub struct AnswerDigestHasher {
    sha: Sha256,
    scratch: String,
}

impl AnswerDigestHasher {
    pub fn new(arg_digest_hex: &str) -> Self {
        let mut sha = Sha256::new();
        sha.update(BATCH_ANSWERS_DOMAIN.as_bytes());
        sha.update(b"\n");
        sha.update(arg_digest_hex.as_bytes());
        sha.update(b"\n");
        Self {
            sha,
            scratch: String::with_capacity(64),
        }
    }

    pub fn push_token(&mut self, token: &ValueToken) {
        self.scratch.clear();
        token.write_encoded(&mut self.scratch);
        self.sha.update(&(self.scratch.len() as u64).to_be_bytes());
        self.sha.update(self.scratch.as_bytes());
    }

    pub fn push_token_str(&mut self, encoded: &str) {
        self.sha.update(&(encoded.len() as u64).to_be_bytes());
        self.sha.update(encoded.as_bytes());
    }

    pub fn finish_hex(self) -> String {
        self.sha.finish_hex()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::splitmix_output;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn malformed_sizes_are_refused() {
        let huge = usize::MAX;
        for input in [
            format!("a:{huge}x1[]"),
            format!("a:1x1[{huge}:z;]"),
            format!("r:{huge}[]"),
        ] {
            assert!(ValueToken::decode(&input).is_err(), "{input}");
        }
    }

    fn sample_values() -> Vec<CalcValue> {
        let s0 = SheetId::from_parts(1, 0);
        let s0_gen1 = SheetId::from_parts(1, 1);
        let s2 = SheetId::from_parts(2, 0);
        let area_a1 = GridArea::cell(CellKey::new(s0, 1, 1).unwrap());
        let area_a1_gen1 = GridArea::cell(CellKey::new(s0_gen1, 1, 1).unwrap());
        let area_b2_c3 = GridArea::new(
            CellKey::new(s0, 2, 2).unwrap(),
            CellKey::new(s0, 3, 3).unwrap(),
        )
        .unwrap();
        let area_s2 = GridArea::cell(CellKey::new(s2, 1, 1).unwrap());

        let mut vals = vec![
            CalcValue::number(0.0),
            CalcValue::number(-0.0),
            CalcValue::number(1.0),
            CalcValue::number(-1.0),
            CalcValue::number(f64::from_bits(0x0000_0000_0000_0001)),
            CalcValue::number(f64::from_bits(0x8000_0000_0000_0001)),
            CalcValue::number(f64::INFINITY),
            CalcValue::number(f64::NEG_INFINITY),
            CalcValue::number(f64::from_bits(0x7ff8_0000_0000_0000)),
            CalcValue::number(f64::from_bits(0x7ff8_0000_0000_0001)),
            CalcValue::number(f64::from_bits(0xfff8_0000_0000_0042)),
            CalcValue::logical(false),
            CalcValue::logical(true),
            CalcValue::empty(),
            CalcValue::missing(),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![])),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![0x0041])),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![0x0061])),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![0xd800])),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![0xdc00])),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![0xfffd])),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![
                0x000d, 0x000a, 0xd83d, 0xde00,
            ])),
            CalcValue::reference(ReferenceLike::area(area_a1)),
            CalcValue::reference(ReferenceLike::area(area_a1_gen1)),
            CalcValue::reference(ReferenceLike::area(area_b2_c3)),
            CalcValue::reference(ReferenceLike::from_areas(vec![area_a1, area_b2_c3]).unwrap()),
            CalcValue::reference(ReferenceLike::from_areas(vec![area_b2_c3, area_a1]).unwrap()),
            CalcValue::reference(ReferenceLike::from_areas(vec![area_a1, area_a1]).unwrap()),
            CalcValue::reference(ReferenceLike::three_d(vec![area_a1, area_s2]).unwrap()),
        ];
        for code in WorksheetErrorCode::all() {
            vals.push(CalcValue::error(code));
        }
        // Arrays: 1x2 vs 2x1, boxed vs ordinary, and nested arrays holding Missing and Reference.
        let arr_1x2 =
            CalcArray::from_rows(vec![vec![CalcValue::number(1.0), CalcValue::number(-0.0)]])
                .unwrap();
        let arr_1x2_pos0 =
            CalcArray::from_rows(vec![vec![CalcValue::number(1.0), CalcValue::number(0.0)]])
                .unwrap();
        let arr_2x1 = CalcArray::from_rows(vec![
            vec![CalcValue::number(1.0)],
            vec![CalcValue::number(-0.0)],
        ])
        .unwrap();
        vals.push(CalcValue::array(arr_1x2.clone()));
        vals.push(CalcValue::array(arr_1x2.boxed()));
        vals.push(CalcValue::array(arr_1x2_pos0));
        vals.push(CalcValue::array(arr_2x1));
        let nested = CalcArray::from_rows(vec![vec![
            CalcValue::array(
                CalcArray::from_rows(vec![vec![
                    CalcValue::missing(),
                    CalcValue::reference(ReferenceLike::area(area_a1)),
                ]])
                .unwrap(),
            ),
            CalcValue::text(ExcelText::from_utf16_code_units(vec![0xd800, 0x003b])),
        ]])
        .unwrap();
        vals.push(CalcValue::array(nested));

        // Deterministic fuzz values generated with SplitMix64.
        for step in 0..48u64 {
            let w = splitmix_output(0x5eed_cafe_u64.wrapping_add(step));
            match step % 4 {
                0 => vals.push(CalcValue::number(f64::from_bits(w))),
                1 => vals.push(CalcValue::text(ExcelText::from_utf16_code_units(vec![
                    (w & 0xffff) as u16,
                    ((w >> 16) & 0xffff) as u16,
                ]))),
                2 => {
                    let row = ((w % 16) as u32) + 1;
                    let col = (((w >> 8) % 16) as u32) + 1;
                    let sheet_gen = ((w >> 16) % 3) as u32;
                    let sheet = SheetId::from_parts(1, sheet_gen);
                    vals.push(CalcValue::reference(ReferenceLike::cell(
                        CellKey::new(sheet, row, col).unwrap(),
                    )));
                }
                _ => {
                    let c1 = CalcValue::number(f64::from_bits(w));
                    let c2 = CalcValue::error(
                        WorksheetErrorCode::all()[(w as usize) % WorksheetErrorCode::all().len()],
                    );
                    vals.push(CalcValue::array(
                        CalcArray::from_rows(vec![vec![c1, c2]]).unwrap(),
                    ));
                }
            }
        }
        vals
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn token_equality_matches_typed_compare_and_round_trips_every_value() {
        let values = sample_values();
        let tokens: Vec<(ValueToken, String)> = values
            .iter()
            .map(|v| {
                let tok = ValueToken::from_calc_value(v);
                let enc = tok.encode();
                let dec = ValueToken::decode(&enc)
                    .unwrap_or_else(|e| panic!("decode failed for {enc}: {e}"));
                assert_eq!(dec, tok, "token round trip for {enc}");
                let back = dec.to_calc_value().expect("in-model CalcValue");
                assert_eq!(compare(v, &back), None, "CalcValue round trip for {enc}");
                (tok, enc)
            })
            .collect();

        for (i, v1) in values.iter().enumerate() {
            for (j, v2) in values.iter().enumerate() {
                let cmp_eq = compare(v1, v2).is_none();
                let tok_eq = tokens[i].0 == tokens[j].0;
                let str_eq = tokens[i].1 == tokens[j].1;
                assert_eq!(
                    tok_eq, cmp_eq,
                    "ValueToken eq disagreed with typed::compare at ({i}, {j}): {} vs {}",
                    tokens[i].1, tokens[j].1
                );
                assert_eq!(
                    str_eq, cmp_eq,
                    "encoded string eq disagreed with typed::compare at ({i}, {j}): {} vs {}",
                    tokens[i].1, tokens[j].1
                );
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn transport_errors_and_engine_faults_stay_distinct_and_never_match_excel() {
        let unknown = ValueToken::from_excel_error("#UNKNOWN!");
        let code2044 = ValueToken::from_excel_error("#CODE2044");
        let code9999 = ValueToken::from_excel_error("#CODE9999");
        let div0 = ValueToken::from_excel_error("#DIV/0!");
        let crash = ValueToken::from_transport_crash("worker exited");
        let fault_timeout = ValueToken::fault("Timeout").unwrap();
        let fault_unimpl = ValueToken::fault("fault:NotImplemented").unwrap();

        assert_eq!(div0, ValueToken::Error(WorksheetErrorCode::Div0));
        assert!(matches!(unknown, ValueToken::TransportError(_)));
        assert_ne!(unknown, code2044);
        assert_ne!(code2044, code9999);
        assert_ne!(unknown, div0);
        assert_ne!(unknown, crash);
        assert_ne!(unknown, fault_timeout);
        assert_ne!(fault_timeout, fault_unimpl);

        for tok in [
            &unknown,
            &code2044,
            &code9999,
            &div0,
            &crash,
            &fault_timeout,
            &fault_unimpl,
        ] {
            let enc = tok.encode();
            assert_eq!(&ValueToken::decode(&enc).unwrap(), tok);
        }

        // Modelled errors must not sneak in through e_raw:.
        assert!(ValueToken::decode("e_raw:0023004e0055004d0021").is_err());

        // Engine faults always fail against Excel, even against themselves when judged as Excel.
        assert_eq!(
            ValueToken::judge_against_excel(&div0, &fault_timeout),
            Some((Severity::Structural, None))
        );
        assert_eq!(
            ValueToken::judge_against_excel(&fault_timeout, &fault_timeout),
            Some((Severity::Structural, None))
        );
        // On same-host diff, identical faults match and differing faults report Structural.
        assert_eq!(
            ValueToken::judge_same_host(&fault_timeout, &fault_timeout),
            None
        );
        assert_eq!(
            ValueToken::judge_same_host(&fault_timeout, &fault_unimpl),
            Some((Severity::Structural, None))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn arg_and_answer_digests_bind_domain_and_argument_kinds() {
        let mut h1 = ArgDigestHasher::new();
        h1.push_generator_row(&[
            Argument::Number(0x3ff0_0000_0000_0000),
            Argument::Logical(true),
        ]);
        let d1 = h1.finish_hex();
        assert_eq!(d1.len(), 64);

        let mut h2 = ArgDigestHasher::new();
        h2.push_typed_row(&[
            ("n", ValueToken::Number(0x3ff0_0000_0000_0000)),
            ("b", ValueToken::Logical(true)),
        ]);
        assert_eq!(d1, h2.finish_hex());

        // Literal boolean kind "B" must produce a different argument digest from cell boolean "b".
        let mut h_lit = ArgDigestHasher::new();
        h_lit.push_typed_row(&[
            ("n", ValueToken::Number(0x3ff0_0000_0000_0000)),
            ("B", ValueToken::Logical(true)),
        ]);
        let d_lit = h_lit.finish_hex();
        assert_ne!(d1, d_lit);

        let mut ans1 = AnswerDigestHasher::new(&d1);
        ans1.push_token(&ValueToken::Number(0x3fe0_0000_0000_0000));
        let a1 = ans1.finish_hex();
        assert_eq!(a1.len(), 64);

        // Same answer under a different arg_digest must hash differently.
        let mut ans2 = AnswerDigestHasher::new(&d_lit);
        ans2.push_token(&ValueToken::Number(0x3fe0_0000_0000_0000));
        assert_ne!(a1, ans2.finish_hex());
    }
}
