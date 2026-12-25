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
    pub(super) fn bytes(&self) -> Vec<u8> {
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
    pub(super) fn constant_kind(&self) -> u16 {
        match self {
            CellValue::Number(_) => BRT_CELL_REAL,
            CellValue::Text(_) => BRT_CELL_ST,
            CellValue::Logical(_) => BRT_CELL_BOOL,
            CellValue::Error(_) => BRT_CELL_ERROR,
        }
    }

    /// The formula record that caches the value (BrtFmlaNum, BrtFmlaString, BrtFmlaBool,
    /// BrtFmlaError).
    pub(super) fn formula_kind(&self) -> u16 {
        match self {
            CellValue::Number(_) => BRT_FMLA_NUM,
            CellValue::Text(_) => BRT_FMLA_STRING,
            CellValue::Logical(_) => BRT_FMLA_BOOL,
            CellValue::Error(_) => BRT_FMLA_ERROR,
        }
    }
}

/// What a written cell holds: a constant, or a formula's tokens (rgce, MS-XLSB 2.5.98.4; no
/// extra data) with the result DNA Calc calculated for it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Content {
    Constant(CellValue),
    Formula { tokens: Vec<u8>, result: CellValue },
    /// A formula Excel stores as a dynamic array over the cell alone (a VBA call, local.xlsb B1):
    /// the cell's metadata (BrtCellMeta, the index `metadata`), the cell's formula record holding
    /// only a PtgExp to itself, and a BrtArrFmla over the cell with the flags byte `flags` and the
    /// tokens; both copied from the sheet's own dynamic-array formulas.
    Array {
        tokens: Vec<u8>,
        result: CellValue,
        metadata: u32,
        flags: u8,
    },
}

impl Content {
    /// The records that hold the content in the cell at `row` and `column` whose Cell structure
    /// (column and style) is `cell`: a constant record; a formula record (BrtFmlaNum,
    /// BrtFmlaString, BrtFmlaBool, BrtFmlaError) with its GrbitFmla flags (fAlwaysCalc for a
    /// volatile formula, its tokens led by PtgAttrSemi, as Excel sets it; 0 otherwise) and a
    /// CellParsedFormula without extra data; or, for an array, BrtCellMeta, the formula record
    /// with a PtgExp to the cell (its column in the extra data) and the BrtArrFmla over it.
    fn records(&self, cell: &[u8], row: u32, column: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut push = |kind: u16, body: &[u8]| {
            out.extend(header(kind, body.len()));
            out.extend_from_slice(body);
        };
        let mut body = cell.to_vec();
        match self {
            Content::Constant(value) => {
                body.extend(value.bytes());
                push(value.constant_kind(), &body);
            }
            Content::Formula { tokens, result } => {
                body.extend(result.bytes());
                let volatile = tokens.starts_with(&[0x19, 0x01]);
                body.extend_from_slice(&(if volatile { 0x0002u16 } else { 0 }).to_le_bytes());
                body.extend_from_slice(&(tokens.len() as u32).to_le_bytes());
                body.extend_from_slice(tokens);
                body.extend_from_slice(&0u32.to_le_bytes());
                push(result.formula_kind(), &body);
            }
            Content::Array {
                tokens,
                result,
                metadata,
                flags,
            } => {
                push(BRT_CELL_META, &metadata.to_le_bytes());
                body.extend(result.bytes());
                body.extend_from_slice(&0u16.to_le_bytes());
                body.extend_from_slice(&5u32.to_le_bytes());
                body.push(PTG_EXP);
                body.extend_from_slice(&row.to_le_bytes());
                body.extend_from_slice(&4u32.to_le_bytes());
                body.extend_from_slice(&column.to_le_bytes());
                push(result.formula_kind(), &body);
                let mut array = Vec::new();
                for bound in [row, row, column, column] {
                    array.extend_from_slice(&bound.to_le_bytes());
                }
                array.push(*flags);
                array.extend_from_slice(&(tokens.len() as u32).to_le_bytes());
                array.extend_from_slice(tokens);
                array.extend_from_slice(&0u32.to_le_bytes());
                push(BRT_ARR_FMLA, &array);
            }
        }
        out
    }
}

/// The cell metadata index and BrtArrFmla flags byte of the sheet part's dynamic-array formulas
/// over one cell (a BrtCellMeta, a formula record, then its BrtArrFmla), by the name record
/// their tokens call first (a user function's PtgName): what Excel wrote for its own calls of
/// that function. A name whose calls carry different forms is left out. Excel's flags byte is
/// not the same for every call (local.xlsb: 0x08 for calls of the workbook's VBA functions, 0x07
/// for calls of names that resolve to nothing; MS-XLSB 2.4.6 leaves those bits unused), so a
/// new call copies the form of an existing call of the same function.
pub(crate) fn dynamic_array_forms(part: &[u8]) -> BTreeMap<u32, (u32, u8)> {
    let mut forms: BTreeMap<u32, Option<(u32, u8)>> = BTreeMap::new();
    let Ok(spans) = spans(part) else {
        return BTreeMap::new();
    };
    for window in spans.windows(3) {
        let [meta, cell, array] = window else { continue };
        if meta.kind != BRT_CELL_META
            || cached_length(cell.kind, &part[cell.body..cell.end]).is_none()
            || array.kind != BRT_ARR_FMLA
            || meta.end - meta.body != 4
        {
            continue;
        }
        let body = &part[array.body..array.end];
        let Ok(bounds) = (0..4).map(|at| read_u32(body, 4 * at)).collect::<Result<Vec<_>, _>>() else {
            continue;
        };
        // One cell; its tokens (after the flags byte and their length) open with a PtgName.
        if bounds[0] != bounds[1] || bounds[2] != bounds[3] || body.get(21) != Some(&0x23) {
            continue;
        }
        let (Some(&flags), Ok(name)) = (body.get(16), read_u32(body, 22)) else {
            continue;
        };
        let Ok(metadata) = read_u32(part, meta.body) else {
            continue;
        };
        let form = (metadata, flags);
        forms
            .entry(name)
            .and_modify(|held| {
                if *held != Some(form) {
                    *held = None;
                }
            })
            .or_insert(Some(form));
    }
    forms
        .into_iter()
        .filter_map(|(name, form)| Some((name, form?)))
        .collect()
}

/// Whether the formula record at `position` (of the cell at `row`, `column`) is the anchor of an
/// array formula over that cell alone: its tokens a PtgExp to itself, the next record a
/// BrtArrFmla whose area is the cell.
fn array_alone(part: &[u8], spans: &[Span], position: usize, row: u32, column: u32) -> bool {
    let span = &spans[position];
    let body = &part[span.body..span.end];
    let Some(length) = cached_length(span.kind, body) else {
        return false;
    };
    let at = 8 + length + 2;
    body.get(at + 4) == Some(&PTG_EXP)
        && read_u32(body, at + 5).ok() == Some(row)
        && read_u32(body, at + 9).ok() == Some(4)
        && read_u32(body, at + 13).ok() == Some(column)
        && spans.get(position + 1).filter(|a| a.kind == BRT_ARR_FMLA).is_some_and(|a| {
            (0..4)
                .map(|n| read_u32(&part[a.body..a.end], 4 * n).ok())
                .collect::<Vec<_>>()
                == [Some(row), Some(row), Some(column), Some(column)]
        })
}

/// The BErr code Excel writes for an error, by its spelling.
pub(crate) fn error_code(spelling: &str) -> Option<u8> {
    (0..=u8::MAX).find(|code| super::formula::error_text(*code) == Some(spelling))
}

/// One record of a part: its type, where its header starts, where its body starts and ends.
pub(super) struct Span {
    pub(super) kind: u16,
    pub(super) start: usize,
    pub(super) body: usize,
    pub(super) end: usize,
}

pub(super) fn spans(data: &[u8]) -> Result<Vec<Span>, String> {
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
pub(super) fn header(kind: u16, size: usize) -> Vec<u8> {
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
pub(super) fn cached_length(kind: u16, body: &[u8]) -> Option<usize> {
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
    constants: &BTreeMap<(u32, u32), Option<Content>>,
    cached: &BTreeMap<(u32, u32), CellValue>,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(part.len() + 64);
    let mut row: Option<u32> = None;
    let mut written = 0usize;
    let spans = spans(part)?;
    // The BrtArrFmla after an array anchor whose formula the edit re-entered, written already.
    let mut skip = None;
    // The records of single-cell array formulas whose cell the edit gives other content: the
    // cell's metadata before it and its BrtArrFmla after it go with the formula.
    let mut dropped = std::collections::BTreeSet::new();
    {
        let mut row = None;
        for (position, span) in spans.iter().enumerate() {
            let body = &part[span.body..span.end];
            if span.kind == BRT_ROW_HDR {
                row = read_u32(body, 0).ok();
            }
            let Some(row) = row else { continue };
            if cached_length(span.kind, body).is_none() {
                continue;
            }
            let column = read_u32(body, 0)?;
            let replaced = matches!(
                constants.get(&(row, column)),
                Some(None | Some(Content::Constant(_) | Content::Formula { .. }))
            );
            if replaced && array_alone(part, &spans, position, row, column) {
                dropped.insert(position + 1);
                if let Some(meta) = position.checked_sub(1).filter(|at| spans[*at].kind == BRT_CELL_META) {
                    dropped.insert(meta);
                }
            }
        }
    }
    for (position, span) in spans.iter().enumerate() {
        if skip == Some(position) || dropped.contains(&position) {
            continue;
        }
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
                let constant = matches!(
                    span.kind,
                    BRT_CELL_BLANK
                        | BRT_CELL_RK
                        | BRT_CELL_ERROR
                        | BRT_CELL_BOOL
                        | BRT_CELL_REAL
                        | BRT_CELL_ST
                        | BRT_CELL_ISST
                );
                // A formula the edit replaced: only a plain one, which no record before it
                // describes (cell or value metadata) and none after it extends (an array,
                // shared formula or data table), and not a member of a shared formula (its
                // tokens a PtgExp).
                let plain_formula = cached_length(span.kind, body).is_some_and(|length| {
                    let before = position.checked_sub(1).map(|at| spans[at].kind);
                    let after = spans.get(position + 1).map(|next| next.kind);
                    !matches!(before, Some(BRT_CELL_META | BRT_VALUE_META))
                        && !matches!(after, Some(BRT_ARR_FMLA | BRT_SHR_FMLA | BRT_TABLE))
                        && body.get(8 + length + 2 + 4) != Some(&PTG_EXP)
                });
                let column = key.map(|(_, column)| column).unwrap_or_default();
                // A dynamic-array formula over the cell alone re-entered as another: its cell
                // metadata stays, its formula record takes the new result (its PtgExp kept) and
                // its BrtArrFmla the new tokens and flags.
                if let (Some(Content::Array { tokens, result, metadata, flags }), Some(length)) =
                    (value, cached_length(span.kind, body))
                {
                    let row = row.unwrap_or_default();
                    let meta = position.checked_sub(1).map(|at| &spans[at]);
                    let array = spans.get(position + 1);
                    let held_meta = meta
                        .filter(|meta| meta.kind == BRT_CELL_META && meta.end - meta.body == 4)
                        .and_then(|meta| read_u32(part, meta.body).ok());
                    if !(array_alone(part, &spans, position, row, column) && held_meta == Some(*metadata)) {
                        return Err(format!("the cell {key:?} holds no array formula over itself alone"));
                    }
                    let mut new = body[..8].to_vec();
                    new.extend(result.bytes());
                    new.extend_from_slice(&body[8 + length..]);
                    let mut records = header(result.formula_kind(), new.len());
                    records.extend(new);
                    let array = array.expect("checked above");
                    let mut formula = part[array.body..array.body + 16].to_vec();
                    formula.push(*flags);
                    formula.extend_from_slice(&(tokens.len() as u32).to_le_bytes());
                    formula.extend_from_slice(tokens);
                    formula.extend_from_slice(&0u32.to_le_bytes());
                    records.extend(header(BRT_ARR_FMLA, formula.len()));
                    records.extend(formula);
                    skip = Some(position + 1);
                    written += 1;
                    out.extend(records);
                    continue;
                }
                let alone = row.is_some_and(|row| array_alone(part, &spans, position, row, column));
                if !constant && !plain_formula && !alone {
                    return Err(format!(
                        "the cell {key:?} holds no constant or plain formula record"
                    ));
                }
                match value {
                    Some(value) => Some(value.records(&body[..8], row.unwrap_or_default(), column)),
                    None => {
                        let mut new = header(BRT_CELL_BLANK, 8);
                        new.extend_from_slice(&body[..8]);
                        Some(new)
                    }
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
                let mut record = header(value.formula_kind(), new.len());
                record.extend(new);
                Some(record)
            }
            (None, None) => None,
        };
        match replaced {
            Some(records) => {
                written += 1;
                out.extend(records);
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

/// The cells of `part` that hold a record, by 0-based row and column.
pub(crate) fn cell_keys(part: &[u8]) -> Result<std::collections::BTreeSet<(u32, u32)>, String> {
    let mut out = std::collections::BTreeSet::new();
    let mut row = None;
    for span in spans(part)? {
        let body = &part[span.body..span.end];
        if span.kind == BRT_ROW_HDR {
            row = Some(read_u32(body, 0)?);
        } else if is_cell(span.kind) {
            out.insert((row.ok_or("a cell outside a row")?, read_u32(body, 0)?));
        }
    }
    Ok(out)
}

const BRT_AC_BEGIN: u16 = 37;
const BRT_ARR_FMLA: u16 = 426;
const BRT_SHR_FMLA: u16 = 427;
const BRT_TABLE: u16 = 428;
/// PtgExp: a shared or array formula member's one token.
const PTG_EXP: u8 = 0x01;
const BRT_AC_END: u16 = 38;
const BRT_CELL_META: u16 = 49;
const BRT_VALUE_META: u16 = 50;
const BRT_CELL_RSTRING: u16 = 62;
const BRT_WS_DIM: u16 = 148;
const BRT_BEGIN_SHEET_DATA: u16 = 145;
const BRT_END_SHEET_DATA: u16 = 146;
const BRT_WS_FMT_INFO: u16 = 485;

pub(super) fn is_cell(kind: u16) -> bool {
    (BRT_CELL_BLANK..=BRT_FMLA_ERROR).contains(&kind) || kind == BRT_CELL_RSTRING
}

fn read_u32(body: &[u8], at: usize) -> Result<u32, String> {
    body.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")))
        .ok_or_else(|| "a short record".to_owned())
}

/// A row's column spans (BrtColSpan, MS-XLSB 2.5.9): for each block of 1024 columns holding a
/// cell, the smallest and largest column of its cells, in block order.
pub(super) fn column_spans(columns: &std::collections::BTreeSet<u32>) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &column in columns {
        match out.last_mut() {
            Some((first, last)) if *first / 1024 == column / 1024 => *last = column,
            _ => out.push((column, column)),
        }
    }
    out
}

/// A row header with `spans` in place of its own (BrtRowHdr, MS-XLSB 2.4.772: rw, ixfe, miyRw,
/// three bytes of flags, then ccolspan and rgBrtColspan; the union of the spans MUST hold every
/// cell of the row).
pub(super) fn row_header(fixed: &[u8], spans: &[(u32, u32)]) -> Vec<u8> {
    let mut body = fixed[..13].to_vec();
    body.extend_from_slice(&(spans.len() as u32).to_le_bytes());
    for (first, last) in spans {
        body.extend_from_slice(&first.to_le_bytes());
        body.extend_from_slice(&last.to_le_bytes());
    }
    let mut out = header(BRT_ROW_HDR, body.len());
    out.extend(body);
    out
}

/// `part` with a constant record added for each cell of `added` (by 0-based row and column: its
/// value and its style), none of which holds a record: within its row in column order, before
/// any metadata record of the cell after it, or in a new row (BrtRowHdr with the sheet's default
/// height and no flags) in row order. Each row given a cell gets its column spans anew, and the
/// sheet's used range (BrtWsDim) grows to hold the new cells. Refused for a cell that holds a
/// record, more than 16 column blocks, or a part without its sheet data.
pub(crate) fn insert_cells(
    part: &[u8],
    added: &BTreeMap<(u32, u32), (Content, u32)>,
) -> Result<Vec<u8>, String> {
    if added.is_empty() {
        return Ok(part.to_vec());
    }
    let spans = spans(part)?;
    let begin = spans
        .iter()
        .position(|span| span.kind == BRT_BEGIN_SHEET_DATA)
        .ok_or("no BrtBeginSheetData")?;
    let end = spans
        .iter()
        .position(|span| span.kind == BRT_END_SHEET_DATA)
        .ok_or("no BrtEndSheetData")?;
    let body = |span: &Span| &part[span.body..span.end];
    let bytes = |span: &Span| &part[span.start..span.end];
    let default_height = spans
        .iter()
        .find(|span| span.kind == BRT_WS_FMT_INFO)
        .and_then(|span| body(span).get(6..8))
        .map_or(300, |h| u16::from_le_bytes([h[0], h[1]]));
    // The rows of the sheet data: each row's leading records, its header's index and the indexes
    // of the records after it. An alternate-content block right before a row header leads into
    // that row (Excel writes one before each row header of local.xlsb, the first right after
    // BrtBeginSheetData); records before the first row otherwise stay where they are.
    let mut leads_row = vec![false; spans.len()];
    let mut index = begin + 1;
    while index < end {
        if spans[index].kind == BRT_AC_BEGIN {
            let mut depth = 0usize;
            let mut close = index;
            for (at, span) in spans.iter().enumerate().take(end).skip(index) {
                match span.kind {
                    BRT_AC_BEGIN => depth += 1,
                    BRT_AC_END => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    close = at;
                    break;
                }
            }
            if close > index && spans.get(close + 1).is_some_and(|s| s.kind == BRT_ROW_HDR) {
                leads_row[index..=close]
                    .iter_mut()
                    .for_each(|lead| *lead = true);
            }
            index = close.max(index) + 1;
        } else {
            index += 1;
        }
    }
    let mut rows: BTreeMap<u32, (Vec<usize>, usize, Vec<usize>)> = BTreeMap::new();
    let mut leading = Vec::new();
    let mut prefix = Vec::new();
    let mut current = None;
    for (index, span) in spans.iter().enumerate().take(end).skip(begin + 1) {
        if span.kind == BRT_ROW_HDR {
            let row = read_u32(body(span), 0)?;
            rows.insert(row, (std::mem::take(&mut prefix), index, Vec::new()));
            current = Some(row);
        } else if leads_row[index] {
            prefix.push(index);
        } else {
            match current {
                Some(row) => rows.get_mut(&row).expect("the current row").2.push(index),
                None => leading.push(index),
            }
        }
    }
    let cell = |(value, style): &(Content, u32), row: u32, column: u32| {
        let mut structure = column.to_le_bytes().to_vec();
        structure.extend_from_slice(&(style & 0x00FF_FFFF).to_le_bytes());
        value.records(&structure, row, column)
    };
    let mut by_row: BTreeMap<u32, BTreeMap<u32, &(Content, u32)>> = BTreeMap::new();
    for (&(row, column), new) in added {
        if row >= 1_048_576 || column >= 16_384 {
            return Err(format!("the cell {row}:{column} lies outside the grid"));
        }
        by_row.entry(row).or_default().insert(column, new);
    }
    let mut out = Vec::with_capacity(part.len() + 64 * added.len());
    // The used range, grown to hold the new cells.
    let (mut top, mut bottom, mut left, mut right) = (u32::MAX, 0u32, u32::MAX, 0u32);
    for &(row, column) in added.keys() {
        top = top.min(row);
        bottom = bottom.max(row);
        left = left.min(column);
        right = right.max(column);
    }
    for span in spans[..=begin]
        .iter()
        .chain(leading.iter().map(|&index| &spans[index]))
    {
        if span.kind == BRT_WS_DIM && span.end - span.body == 16 {
            let old = body(span);
            let (first, last) = (read_u32(old, 0)?, read_u32(old, 4)?);
            let (from, to) = (read_u32(old, 8)?, read_u32(old, 12)?);
            // An empty sheet's used range is all zero (MS-XLSB 2.4.874).
            let used = !rows.is_empty();
            let mut new = Vec::with_capacity(16);
            for value in [
                if used { first.min(top) } else { top },
                if used { last.max(bottom) } else { bottom },
                if used { from.min(left) } else { left },
                if used { to.max(right) } else { right },
            ] {
                new.extend_from_slice(&value.to_le_bytes());
            }
            out.extend(header(BRT_WS_DIM, 16));
            out.extend(new);
        } else {
            out.extend_from_slice(bytes(span));
        }
    }
    let all_rows: std::collections::BTreeSet<u32> =
        rows.keys().chain(by_row.keys()).copied().collect();
    for row in all_rows {
        let new_cells = by_row.get(&row);
        let Some((prefix, header_index, records)) = rows.get(&row) else {
            let new_cells = new_cells.expect("a new row has new cells");
            let columns = new_cells.keys().copied().collect();
            let spans = column_spans(&columns);
            if spans.len() > 16 {
                return Err(format!("row {row} spans more than 16 column blocks"));
            }
            let mut fixed = row.to_le_bytes().to_vec();
            fixed.extend_from_slice(&0u32.to_le_bytes());
            fixed.extend_from_slice(&default_height.to_le_bytes());
            fixed.extend_from_slice(&[0, 0, 0]);
            out.extend(row_header(&fixed, &spans));
            for (&column, new) in new_cells {
                out.extend(cell(new, row, column));
            }
            continue;
        };
        for &index in prefix {
            out.extend_from_slice(bytes(&spans[index]));
        }
        let Some(new_cells) = new_cells else {
            out.extend_from_slice(bytes(&spans[*header_index]));
            for &index in records {
                out.extend_from_slice(bytes(&spans[index]));
            }
            continue;
        };
        let mut columns = std::collections::BTreeSet::new();
        for &index in records {
            if is_cell(spans[index].kind) {
                columns.insert(read_u32(body(&spans[index]), 0)?);
            }
        }
        if new_cells.keys().any(|column| columns.contains(column)) {
            return Err(format!("a new cell of row {row} already holds a record"));
        }
        columns.extend(new_cells.keys().copied());
        let row_spans = column_spans(&columns);
        if row_spans.len() > 16 {
            return Err(format!("row {row} spans more than 16 column blocks"));
        }
        let fixed = body(&spans[*header_index]);
        if fixed.len() < 13 {
            return Err("a short BrtRowHdr".to_owned());
        }
        out.extend(row_header(fixed, &row_spans));
        // Each new cell goes before the first existing cell to its right, ahead of the records
        // that lead into that cell (its metadata, an alternate-content block); the rest after the
        // row's last record.
        let mut leads = Vec::with_capacity(records.len());
        let mut depth = 0usize;
        for &index in records {
            let kind = spans[index].kind;
            leads.push(
                matches!(
                    kind,
                    BRT_CELL_META | BRT_VALUE_META | BRT_AC_BEGIN | BRT_AC_END
                ) || depth > 0,
            );
            match kind {
                BRT_AC_BEGIN => depth += 1,
                BRT_AC_END => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        let mut pending = new_cells.iter().peekable();
        for (position, &index) in records.iter().enumerate() {
            let span = &spans[index];
            let next_cell = if is_cell(span.kind) {
                Some(read_u32(body(span), 0)?)
            } else if leads[position] {
                records[position..]
                    .iter()
                    .find(|&&later| is_cell(spans[later].kind))
                    .map(|&later| read_u32(body(&spans[later]), 0))
                    .transpose()?
            } else {
                None
            };
            if let Some(column) = next_cell {
                while let Some(&(&new_column, new)) = pending.peek() {
                    if new_column > column {
                        break;
                    }
                    out.extend(cell(new, row, new_column));
                    pending.next();
                }
            }
            out.extend_from_slice(bytes(span));
        }
        for (&column, new) in pending {
            out.extend(cell(new, row, column));
        }
    }
    for span in &spans[end..] {
        out.extend_from_slice(bytes(span));
    }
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
            BTreeMap::from([((2, 0), Some(Content::Constant(CellValue::Text("ab".encode_utf16().collect()))))]);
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
        // A cell with no record is refused.
        assert!(
            rewrite_cells(
                &part,
                &BTreeMap::from([((5, 0), Some(Content::Constant(CellValue::Logical(true))))]),
                &BTreeMap::new()
            )
            .is_err()
        );
        // A plain formula may take a constant (only_a_plain_formula_record_takes_a_constant).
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
            &BTreeMap::from([((2, 0), Some(Content::Constant(CellValue::Number(7.0))))]),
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

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn new_cells_go_in_column_and_row_order_with_tight_spans_and_used_range() {
        let row_header_body = |row: u32, spans: &[(u32, u32)]| {
            let mut body = row.to_le_bytes().to_vec();
            body.extend_from_slice(&[0, 0, 0, 0, 0x2C, 0x01, 0, 0, 0]);
            body.extend_from_slice(&(spans.len() as u32).to_le_bytes());
            for (a, b) in spans {
                body.extend_from_slice(&a.to_le_bytes());
                body.extend_from_slice(&b.to_le_bytes());
            }
            body
        };
        let real = |column: u32, value: f64| {
            let mut body = cell(column, 0);
            body.extend_from_slice(&value.to_le_bytes());
            record(BRT_CELL_REAL, &body)
        };
        let dim = |a: u32, b: u32, c: u32, d: u32| {
            record(
                BRT_WS_DIM,
                &[a, b, c, d]
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect::<Vec<_>>(),
            )
        };
        // Row 1: cells in columns 0 and 5, the second with a metadata record before it; row 4: 2.
        let part = [
            dim(1, 4, 0, 5),
            record(BRT_BEGIN_SHEET_DATA, &[]),
            record(BRT_ROW_HDR, &row_header_body(1, &[(0, 5)])),
            real(0, 1.0),
            record(BRT_CELL_META, &7u32.to_le_bytes()),
            real(5, 2.0),
            // An alternate-content block leads into row 4, as Excel writes them.
            record(BRT_AC_BEGIN, &[0, 0, 0, 0, 0, 0]),
            record(1024, &[0, 0]),
            record(BRT_AC_END, &[]),
            record(BRT_ROW_HDR, &row_header_body(4, &[(2, 2)])),
            real(2, 3.0),
            record(BRT_END_SHEET_DATA, &[]),
        ]
        .concat();
        let added = BTreeMap::from([
            ((1, 3), (Content::Constant(CellValue::Number(9.0)), 4)),
            ((1, 2000), (Content::Constant(CellValue::Logical(true)), 0)),
            ((2, 1), (Content::Constant(CellValue::Text(vec![0x41])), 0)),
            ((9, 7), (Content::Constant(CellValue::Error(0x2A)), 0)),
        ]);
        let out = insert_cells(&part, &added).unwrap();
        let read = super::super::records::records(&out).unwrap();
        let kinds: Vec<u16> = read.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [
                BRT_WS_DIM,
                BRT_BEGIN_SHEET_DATA,
                BRT_ROW_HDR,
                BRT_CELL_REAL,
                BRT_CELL_REAL, // the new column 3, before column 5's metadata
                BRT_CELL_META,
                BRT_CELL_REAL,
                BRT_CELL_BOOL, // column 2000, at the end of row 1
                BRT_ROW_HDR,   // the new row 2
                BRT_CELL_ST,
                BRT_AC_BEGIN, // row 4's alternate content, still right before it
                1024,
                BRT_AC_END,
                BRT_ROW_HDR,
                BRT_CELL_REAL,
                BRT_ROW_HDR, // the new row 9
                BRT_CELL_ERROR,
                BRT_END_SHEET_DATA,
            ]
        );
        // Row 1's spans: columns 0 to 5 in block 0, column 2000 in block 1.
        assert_eq!(
            read[2].body,
            row_header_body(1, &[(0, 5), (2000, 2000)]).as_slice()
        );
        assert_eq!(
            read[4].body,
            [cell(3, 4), 9f64.to_le_bytes().to_vec()].concat()
        );
        // A new row: the sheet's default height (300 without BrtWsFmtInfo), no flags.
        assert_eq!(read[8].body, row_header_body(2, &[(1, 1)]).as_slice());
        assert_eq!(read[15].body, row_header_body(9, &[(7, 7)]).as_slice());
        // The used range grows to row 9 and column 2000.
        assert_eq!(
            read[0].body,
            [1u32, 9, 0, 2000]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>()
                .as_slice()
        );
        // A cell that holds a record is not added.
        assert!(
            insert_cells(
                &part,
                &BTreeMap::from([((4, 2), (Content::Constant(CellValue::Number(1.0)), 0))])
            )
            .is_err()
        );
        assert_eq!(
            cell_keys(&out).unwrap().into_iter().collect::<Vec<_>>(),
            [(1, 0), (1, 3), (1, 5), (1, 2000), (2, 1), (4, 2), (9, 7)]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn full_calc_on_load_sets_bit_zero_of_the_calculation_flags_only() {
        // BrtCalcProp: recalcID, fAutoRecalc, cCalcCount, xnumDelta, cUserThreadCount, flags.
        let mut body = Vec::new();
        for value in [191_029u32, 1, 100] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        body.extend_from_slice(&0.001f64.to_le_bytes());
        body.extend_from_slice(&(-1i32).to_le_bytes());
        body.extend_from_slice(&0x0062u16.to_le_bytes());
        let part = [record(0x0083, &[]), record(157, &body), record(0x0084, &[])].concat();
        let out = full_calc_on_load(&part).unwrap();
        let read = super::super::records::records(&out).unwrap();
        assert_eq!(&read[1].body[24..26], 0x0063u16.to_le_bytes().as_slice());
        assert_eq!(&read[1].body[..24], &body[..24]);
        assert_eq!(out.len(), part.len());
        assert!(full_calc_on_load(&record(0x0083, &[])).is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_a_plain_formula_record_takes_a_constant() {
        let mut row = 0u32.to_le_bytes().to_vec();
        row.extend_from_slice(&[0; 13]);
        // A formula `=2` (PtgInt) or a shared member (PtgExp): cached 2, flags, cce, rgce, cb.
        let formula = |column: u32, first: u8| {
            let mut body = cell(column, 0);
            body.extend_from_slice(&2f64.to_le_bytes());
            body.extend_from_slice(&[0, 0, 3, 0, 0, 0, first, 2, 0, 0, 0, 0, 0]);
            record(BRT_FMLA_NUM, &body)
        };
        let part = |records: &[Vec<u8>]| {
            [vec![record(BRT_ROW_HDR, &row)], records.to_vec()]
                .concat()
                .concat()
        };
        let five = BTreeMap::from([((0, 0), Some(Content::Constant(CellValue::Number(5.0))))]);
        let plain = part(&[formula(0, 0x1E)]);
        let out = rewrite_cells(&plain, &five, &BTreeMap::new()).unwrap();
        let read = super::super::records::records(&out).unwrap();
        assert_eq!(read[1].kind, BRT_CELL_REAL);
        assert_eq!(
            read[1].body,
            [cell(0, 0), 5f64.to_le_bytes().to_vec()].concat()
        );
        for refused in [
            part(&[formula(0, 0x1E), record(BRT_ARR_FMLA, &[0; 20])]),
            part(&[formula(0, 0x1E), record(BRT_SHR_FMLA, &[0; 20])]),
            part(&[record(BRT_CELL_META, &[0; 4]), formula(0, 0x1E)]),
            part(&[formula(0, PTG_EXP)]),
        ] {
            assert!(rewrite_cells(&refused, &five, &BTreeMap::new()).is_err());
        }
    }
    /// local.xlsb's VBA calls are dynamic-array formulas over their cells alone, each led by
    /// cell metadata 1 (B1: BrtCellMeta 1, BrtFmlaNum with a PtgExp, BrtArrFmla); a sheet
    /// without such formulas has no form to copy.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_sheets_dynamic_array_forms_are_read_from_its_own_calls() {
        let sheet = |bytes: &[u8], name: &str| {
            let package = crate::opc::Package::open(
                std::sync::Arc::new(crate::MemorySource::new(bytes.to_vec())),
                &crate::OpenPolicy::default(),
            )
            .unwrap();
            package.read_part(name).unwrap()
        };
        let local = sheet(
            include_bytes!("../../tests/fixtures/vba_udf_names/local.xlsb"),
            "xl/worksheets/sheet1.bin",
        );
        let forms = dynamic_array_forms(&local);
        // B1 MyFunc(2) (name 0x18), B2 Module1.MyFunc(2) (0x12): 0x08; B5 NotThere(2) (0x1A): 0x07.
        assert_eq!(forms.get(&0x18), Some(&(1, 0x08)));
        assert_eq!(forms.get(&0x12), Some(&(1, 0x08)));
        assert_eq!(forms.get(&0x1A), Some(&(1, 0x07)));
        let features = sheet(
            include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"),
            "xl/worksheets/sheet3.bin",
        );
        assert!(dynamic_array_forms(&features).is_empty());
        // Written: the metadata, the formula record holding PtgExp, the array formula.
        let array = Content::Array {
            tokens: vec![0x23, 0x18, 0, 0, 0, 0x1E, 3, 0, 0x42, 2, 0xFF, 0],
            result: CellValue::Number(103.0),
            metadata: 1,
            flags: 0x08,
        };
        let written = array.records(&[3, 0, 0, 0, 0, 0, 0, 0], 0, 3);
        let kinds: Vec<u16> = spans(&written).unwrap().iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [BRT_CELL_META, BRT_FMLA_NUM, BRT_ARR_FMLA]);
        assert_eq!(dynamic_array_forms(&written).get(&0x18), Some(&(1, 0x08)));
    }

    /// An array formula over its cell alone re-entered: the cell metadata stays, the formula
    /// record (its PtgExp kept) takes the new result and the BrtArrFmla the new tokens and flags
    /// (local.xlsb B1). An anchor of a larger array (features.xlsb D1 over D1:D2) is refused.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_array_formula_over_its_cell_alone_is_written_again_in_place() {
        let sheet = |bytes: &[u8], name: &str| {
            let package = crate::opc::Package::open(
                std::sync::Arc::new(crate::MemorySource::new(bytes.to_vec())),
                &crate::OpenPolicy::default(),
            )
            .unwrap();
            package.read_part(name).unwrap()
        };
        let local = sheet(
            include_bytes!("../../tests/fixtures/vba_udf_names/local.xlsb"),
            "xl/worksheets/sheet1.bin",
        );
        let tokens = vec![0x23, 0x18, 0, 0, 0, 0x1E, 5, 0, 0x42, 2, 0xFF, 0];
        let entered = |metadata| {
            BTreeMap::from([(
                (0, 1),
                Some(Content::Array {
                    tokens: tokens.clone(),
                    result: CellValue::Number(105.0),
                    metadata,
                    flags: 0x08,
                }),
            )])
        };
        let out = rewrite_cells(&local, &entered(1), &BTreeMap::new()).unwrap();
        let (before, after) = (spans(&local).unwrap(), spans(&out).unwrap());
        assert_eq!(before.len(), after.len());
        let at = after
            .iter()
            .position(|s| s.kind == BRT_ARR_FMLA)
            .unwrap();
        let array = &out[after[at].body..after[at].end];
        assert_eq!(&array[21..33], tokens.as_slice());
        let cell = &out[after[at - 1].body..after[at - 1].end];
        assert_eq!(&cell[8..16], &105.0f64.to_le_bytes());
        assert_eq!(after[at - 2].kind, BRT_CELL_META);
        // Metadata other than the cell's, and a larger array's anchor, are refused.
        assert!(rewrite_cells(&local, &entered(2), &BTreeMap::new()).is_err());
        let features = sheet(
            include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"),
            "xl/worksheets/sheet1.bin",
        );
        let d1 = BTreeMap::from([(
            (0, 3),
            Some(Content::Array {
                tokens,
                result: CellValue::Number(1.0),
                metadata: 1,
                flags: 0x08,
            }),
        )]);
        assert!(rewrite_cells(&features, &d1, &BTreeMap::new()).is_err());
        // B2 overwritten by a constant and B3 cleared: each cell's metadata record and
        // BrtArrFmla go, a constant record and a blank one stand in their place.
        let replaced = BTreeMap::from([
            ((1, 1), Some(Content::Constant(CellValue::Number(9.0)))),
            ((2, 1), None),
        ]);
        let out = rewrite_cells(&local, &replaced, &BTreeMap::new()).unwrap();
        let after = spans(&out).unwrap();
        assert_eq!(after.len(), before.len() - 4);
        let kinds: Vec<u16> = after.iter().map(|s| s.kind).collect();
        let arrays = |k: &[u16]| k.iter().filter(|kind| **kind == BRT_ARR_FMLA).count();
        let before_kinds: Vec<u16> = before.iter().map(|s| s.kind).collect();
        assert_eq!(arrays(&kinds), arrays(&before_kinds) - 2);
        assert!(kinds.contains(&BRT_CELL_REAL) && kinds.contains(&BRT_CELL_BLANK));
    }

}
