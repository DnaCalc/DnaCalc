//! Rewriting cells in a binary worksheet part (dc-snz.14): an edited save of an .xlsb keeps
//! every record of the source part as its bytes stand, the formulas' parsed tokens among them
//! (a VBA function call keeps its PtgName and the name record it indexes), and replaces only the
//! records of the cells it names: a constant or a styled blank with a new constant or a blank, and
//! a formula's cached result with a new result, the formula's flags and tokens copied as they are.

use std::collections::BTreeMap;

const BRT_ROW_HDR: u16 = 0;
const BRT_CELL_BLANK: u16 = 1;
const BRT_CELL_RK: u16 = 2;
const BRT_CELL_ERROR: u16 = 3;
const BRT_CELL_BOOL: u16 = 4;
const BRT_CELL_REAL: u16 = 5;
const BRT_CELL_ST: u16 = 6;
const BRT_CELL_ISST: u16 = 7;
const BRT_FMLA_STRING: u16 = 8;
const BRT_FMLA_NUM: u16 = 9;
const BRT_FMLA_BOOL: u16 = 10;
const BRT_FMLA_ERROR: u16 = 11;

/// A value a cell record holds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CellValue {
    Number(f64),
    Text(Vec<u16>),
    Logical(bool),
    /// A BErr code (MS-XLSB 2.5.97.2).
    Error(u8),
}

impl CellValue {
    /// The value's bytes in a cell record, after the Cell structure.
    fn bytes(&self) -> Vec<u8> {
        match self {
            CellValue::Number(number) => number.to_le_bytes().to_vec(),
            CellValue::Text(units) => {
                let mut out = Vec::with_capacity(4 + 2 * units.len());
                out.extend_from_slice(&(units.len() as u32).to_le_bytes());
                for unit in units {
                    out.extend_from_slice(&unit.to_le_bytes());
                }
                out
            }
            CellValue::Logical(value) => vec![u8::from(*value)],
            CellValue::Error(code) => vec![*code],
        }
    }

    /// The constant record that holds the value (BrtCellReal, BrtCellSt, BrtCellBool,
    /// BrtCellError).
    fn constant_kind(&self) -> u16 {
        match self {
            CellValue::Number(_) => BRT_CELL_REAL,
            CellValue::Text(_) => BRT_CELL_ST,
            CellValue::Logical(_) => BRT_CELL_BOOL,
            CellValue::Error(_) => BRT_CELL_ERROR,
        }
    }

    /// The formula record that caches the value (BrtFmlaNum, BrtFmlaString, BrtFmlaBool,
    /// BrtFmlaError).
    fn formula_kind(&self) -> u16 {
        match self {
            CellValue::Number(_) => BRT_FMLA_NUM,
            CellValue::Text(_) => BRT_FMLA_STRING,
            CellValue::Logical(_) => BRT_FMLA_BOOL,
            CellValue::Error(_) => BRT_FMLA_ERROR,
        }
    }
}

/// The BErr code Excel writes for an error, by its spelling.
pub(crate) fn error_code(spelling: &str) -> Option<u8> {
    (0..=u8::MAX).find(|code| super::formula::error_text(*code) == Some(spelling))
}

/// One record of a part: its type, where its header starts, where its body starts and ends.
struct Span {
    kind: u16,
    start: usize,
    body: usize,
    end: usize,
}

fn spans(data: &[u8]) -> Result<Vec<Span>, String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let cut = |at: usize| format!("a record header cut off at byte {at}");
    while at < data.len() {
        let start = at;
        let mut kind: u32 = 0;
        for k in 0..2 {
            let byte = *data.get(at).ok_or_else(|| cut(at))?;
            at += 1;
            kind |= u32::from(byte & 0x7F) << (7 * k);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let mut size: u64 = 0;
        for k in 0..4 {
            let byte = *data.get(at).ok_or_else(|| cut(at))?;
            at += 1;
            size |= u64::from(byte & 0x7F) << (7 * k);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let end = at
            .checked_add(size as usize)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| format!("record {kind} of {size} bytes runs past the part"))?;
        out.push(Span {
            kind: kind as u16,
            start,
            body: at,
            end,
        });
        at = end;
    }
    Ok(out)
}

/// A record's header: its type and size, each seven bits a byte, low bits first.
fn header(kind: u16, size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    let mut kind = u32::from(kind);
    loop {
        let byte = (kind & 0x7F) as u8;
        kind >>= 7;
        if kind == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    let mut size = size as u32;
    loop {
        let byte = (size & 0x7F) as u8;
        size >>= 7;
        if size == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out
}

/// The length of the cached result a formula record of `kind` holds at `body[8..]`.
fn cached_length(kind: u16, body: &[u8]) -> Option<usize> {
    match kind {
        BRT_FMLA_NUM => Some(8),
        BRT_FMLA_BOOL | BRT_FMLA_ERROR => Some(1),
        BRT_FMLA_STRING => {
            let count = u32::from_le_bytes(body.get(8..12)?.try_into().ok()?) as usize;
            Some(4 + 2 * count)
        }
        _ => None,
    }
}

/// `part` with the record of each cell of `constants` (by 0-based row and column) replaced by
/// a constant record of its new value, or by a blank record (BrtCellBlank, the cell's column and
/// style kept) for `None`, and the cached result of each formula cell of `cached` replaced; every
/// other byte as it stands. A named cell whose record is not of that kind (a constant or a blank
/// for `constants`, a formula for `cached`), or that has no record, is refused: the writer adds
/// no record and changes no formula.
pub(crate) fn rewrite_cells(
    part: &[u8],
    constants: &BTreeMap<(u32, u32), Option<CellValue>>,
    cached: &BTreeMap<(u32, u32), CellValue>,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(part.len() + 64);
    let mut row: Option<u32> = None;
    let mut written = 0usize;
    for span in spans(part)? {
        let body = &part[span.body..span.end];
        if span.kind == BRT_ROW_HDR {
            row = Some(u32::from_le_bytes(
                body.get(..4)
                    .and_then(|b| b.try_into().ok())
                    .ok_or("a short BrtRowHdr")?,
            ));
        }
        let column = (span.kind <= BRT_FMLA_ERROR && span.kind != BRT_ROW_HDR)
            .then(|| body.get(..4))
            .flatten()
            .map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")));
        let key = row.zip(column);
        let constant = key.and_then(|key| constants.get(&key));
        let result = key.and_then(|key| cached.get(&key));
        let replaced = match (constant, result) {
            (Some(value), _) => {
                if !matches!(
                    span.kind,
                    BRT_CELL_BLANK
                        | BRT_CELL_RK
                        | BRT_CELL_ERROR
                        | BRT_CELL_BOOL
                        | BRT_CELL_REAL
                        | BRT_CELL_ST
                        | BRT_CELL_ISST
                ) {
                    return Err(format!("the cell {key:?} holds no constant record"));
                }
                let mut new = body[..8].to_vec();
                match value {
                    Some(value) => {
                        new.extend(value.bytes());
                        Some((value.constant_kind(), new))
                    }
                    None => Some((BRT_CELL_BLANK, new)),
                }
            }
            (None, Some(value)) => {
                let length = cached_length(span.kind, body)
                    .ok_or_else(|| format!("the cell {key:?} holds no formula record"))?;
                let rest = body
                    .get(8 + length..)
                    .ok_or_else(|| format!("a short formula record at {key:?}"))?;
                let mut new = body[..8].to_vec();
                new.extend(value.bytes());
                new.extend_from_slice(rest);
                Some((value.formula_kind(), new))
            }
            (None, None) => None,
        };
        match replaced {
            Some((kind, new)) => {
                written += 1;
                out.extend(header(kind, new.len()));
                out.extend(new);
            }
            None => out.extend_from_slice(&part[span.start..span.end]),
        }
    }
    let named = constants.len()
        + cached
            .keys()
            .filter(|key| !constants.contains_key(key))
            .count();
    if written != named {
        return Err(format!(
            "{} of {named} named cells have no record in the part",
            named - written
        ));
    }
    Ok(out)
}

/// The workbook part with fFullCalcOnLoad (bit 0 of BrtCalcProp's flags, which the converter
/// reads as `fullCalcOnLoad`) set, every other byte as it stands; refused without a BrtCalcProp.
pub(crate) fn full_calc_on_load(part: &[u8]) -> Result<Vec<u8>, String> {
    const BRT_CALC_PROP: u16 = 157;
    const FLAGS_AT: usize = 24;
    let span = spans(part)?
        .into_iter()
        .find(|span| span.kind == BRT_CALC_PROP)
        .ok_or("the workbook part holds no BrtCalcProp")?;
    let at = span.body + FLAGS_AT;
    if at + 2 > span.end {
        return Err("a short BrtCalcProp".to_owned());
    }
    let mut out = part.to_vec();
    out[at] |= 0x01;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u16, body: &[u8]) -> Vec<u8> {
        let mut out = header(kind, body.len());
        out.extend_from_slice(body);
        out
    }

    fn cell(column: u32, style: u32) -> Vec<u8> {
        let mut out = column.to_le_bytes().to_vec();
        out.extend_from_slice(&style.to_le_bytes());
        out
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn headers_round_trip_through_the_reader() {
        for (kind, size) in [
            (0, 0),
            (5, 16),
            (127, 127),
            (128, 128),
            (426, 20_000),
            (1000, 3_000_000),
        ] {
            let mut part = header(kind, size);
            part.extend(std::iter::repeat_n(0u8, size));
            let read = super::super::records::records(&part).unwrap();
            assert_eq!((read[0].kind, read[0].body.len()), (kind, size));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_constant_and_a_cached_result_are_replaced_and_the_rest_is_kept() {
        let mut row = 2u32.to_le_bytes().to_vec();
        row.extend_from_slice(&[0; 13]);
        let mut real = cell(0, 3);
        real.extend_from_slice(&5f64.to_le_bytes());
        // A formula: its cached 10, flags, then cce, two token bytes, cb.
        let mut formula = cell(1, 4);
        formula.extend_from_slice(&10f64.to_le_bytes());
        formula.extend_from_slice(&[0, 0, 2, 0, 0, 0, 0x1E, 0x07, 0, 0, 0, 0]);
        let other = record(0x0019, &[1, 2, 3]);
        let part = [
            record(BRT_ROW_HDR, &row),
            record(BRT_CELL_REAL, &real),
            record(BRT_FMLA_NUM, &formula),
            other.clone(),
        ]
        .concat();
        let constants =
            BTreeMap::from([((2, 0), Some(CellValue::Text("ab".encode_utf16().collect())))]);
        let cached = BTreeMap::from([((2, 1), CellValue::Error(0x0F))]);
        let out = rewrite_cells(&part, &constants, &cached).unwrap();
        let read = super::super::records::records(&out).unwrap();
        assert_eq!(read[0].body, row.as_slice());
        assert_eq!(read[1].kind, BRT_CELL_ST);
        assert_eq!(
            read[1].body,
            [cell(0, 3), vec![2, 0, 0, 0, b'a', 0, b'b', 0]].concat()
        );
        assert_eq!(read[2].kind, BRT_FMLA_ERROR);
        assert_eq!(
            read[2].body,
            [
                cell(1, 4),
                vec![0x0F, 0, 0, 2, 0, 0, 0, 0x1E, 0x07, 0, 0, 0, 0]
            ]
            .concat()
        );
        assert!(out.ends_with(&other));
        // A cell with no record, or a formula named as a constant, is refused.
        assert!(
            rewrite_cells(
                &part,
                &BTreeMap::from([((5, 0), Some(CellValue::Logical(true)))]),
                &BTreeMap::new()
            )
            .is_err()
        );
        assert!(
            rewrite_cells(
                &part,
                &BTreeMap::from([((2, 1), Some(CellValue::Logical(true)))]),
                &BTreeMap::new()
            )
            .is_err()
        );
        assert_eq!(error_code("#N/A"), Some(0x2A));
        // A cleared constant becomes a blank record with its column and style; a blank record
        // takes a constant.
        let cleared =
            rewrite_cells(&part, &BTreeMap::from([((2, 0), None)]), &BTreeMap::new()).unwrap();
        let read = super::super::records::records(&cleared).unwrap();
        assert_eq!(
            (read[1].kind, read[1].body),
            (BRT_CELL_BLANK, cell(0, 3).as_slice())
        );
        let filled = rewrite_cells(
            &cleared,
            &BTreeMap::from([((2, 0), Some(CellValue::Number(7.0)))]),
            &BTreeMap::new(),
        )
        .unwrap();
        let read = super::super::records::records(&filled).unwrap();
        assert_eq!(read[1].kind, BRT_CELL_REAL);
        assert_eq!(
            read[1].body,
            [cell(0, 3), 7f64.to_le_bytes().to_vec()].concat()
        );
    }
}
