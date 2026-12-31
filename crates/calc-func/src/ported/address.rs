//! ADDRESS, ported from OxFunc (crates/oxfunc_core/src/functions/reference_metadata_family.rs at
//! 6fca3518): the coordinate conversion, the sheet name's quoting by Excel's name grammar
//! (address_name_classes.rs) and the address text in A1 or R1C1 form.

use crate::value::{ExcelText, WorksheetErrorCode};

use super::address_name_classes;

pub(crate) fn address_integer(number: f64) -> i64 {
    // The whole number every number argument gives: x + 2^31 summed as the x87 sums it, floored,
    // less 2^31 (`date_integer_floor`); its rounding is what lets the lower neighbour of a whole
    // number within 2^-22 + 2^-33 (2^-23 + 2^-34 at or below 0) count as it, the boundaries W111
    // probed on every axis.
    crate::ported::text_kernels::date_integer_floor(number) as i64
}

fn address_name_character(unit: u16, initial: bool) -> bool {
    if unit < 128 {
        let byte = unit as u8;
        byte.is_ascii_alphabetic()
            || matches!(byte, b'_' | b'\\')
            || (!initial && (byte.is_ascii_digit() || matches!(byte, b'.' | b'?')))
    } else if unit < 256 {
        // Excel's legacy name classes are distinct from Unicode alphabetic
        // categories (for example multiplication and division signs qualify).
        matches!(unit, 0xA1 | 0xA4 | 0xA7 | 0xA8 | 0xAA | 0xAD | 0xAF..=0xBA | 0xBC..=0xFF)
    } else if (0xD800..=0xDFFF).contains(&unit) {
        // Classification is by UTF-16 unit, even for isolated surrogates.
        !initial || unit <= 0xDBFF
    } else {
        let ranges = if initial {
            address_name_classes::NAME_START
        } else {
            address_name_classes::NAME_CONTINUE
        };
        let index = ranges.partition_point(|&(_, end)| end < unit);
        ranges.get(index).is_some_and(|&(start, _)| start <= unit)
    }
}

fn address_name_is_reference(units: &[u16]) -> bool {
    use super::a1_refs::{A1ReferenceNotation, parse_a1_reference};
    // Reference tokens are ASCII. Lossy conversion here affects no emitted
    // text and cannot turn a non-ASCII unit into an ASCII reference character.
    // A digit of another script counts for the digit it is (engine cases ms-refspell-quote* and -ch*).
    let name = String::from_utf16_lossy(units);
    let name = crate::value_text::with_ascii_digits(&name).to_ascii_uppercase();
    let cell = |token: &str| {
        parse_a1_reference(token).is_some_and(|reference| {
            reference.notation == A1ReferenceNotation::Rect
                && reference.end_row <= 1_048_576
                && reference.end_col <= 16_384
        })
    };
    if cell(&name) {
        return true;
    }
    // Excel accepts one or more periods between A1 range endpoints.
    // A following period ends the second cell token, even in a longer name.
    // The .R1C1 notation suffix instead belongs to the preceding token: after an A1 range or an
    // R1C1 axis token, a tail that begins with the text `.R1C1` turns the reading over (a range
    // stops being a reference, an axis token followed by a period becomes one). It is the text
    // R1C1 and whatever follows it, not the address ADDRESS gives, the formula's cell or another
    // R1C1 cell (Excel 16.0.20625, sweep280 lookup r15 D-addr, 46 sheet texts, and money r17 N18:
    // `A1.B2.R1C1`, `A1.B2.R1C1x` and `A1.B2.R1C1foo` stand unquoted at any address while
    // `A1.B2.R1C2`, `A1.B2.R2C2` and `A1.B2..R1C1` are quoted; `R1.R1C1`, `R1.R1C10`,
    // `R1.R1C1.x`, `R1.R1C1foo`, `R1.R1C1R1C1`, `R2.R1C1` and `C2.R1C1` are quoted, also at
    // ADDRESS(2,2) and in E5, while `R1.R2C2` at ADDRESS(2,2), `R1.R1C2`, `R6.R6C5` in E6,
    // `R1.R01C1`, `R1.R10C1`, `R1..R1C1` and `R1.R1C29` in AC1 are not).
    if let Some((first, rest)) = name.split_once('.') {
        let rest = rest.trim_start_matches('.');
        let (second, tail) = rest.split_at(rest.find('.').unwrap_or(rest.len()));
        if cell(first) && cell(second) && !tail.starts_with(".R1C1") {
            return true;
        }
    }
    if matches!(name.as_str(), "R" | "C" | "RC" | "TRUE" | "FALSE") {
        return true;
    }
    // Defined-name ambiguity uses a leading R1C1 axis token. A dot immediately
    // after its digits instead makes a dotted name token. The suffix need not
    // itself form a reference (R1foo and C1R0 still require quoting).
    after_leading_axis(&name).is_some_and(|tail| !tail.starts_with('.') || tail.starts_with(".R1C1"))
}

/// What follows the R1C1 row or column that `name`, in capitals, begins with: `foo` in `R1FOO`, nothing in `C1`.
pub fn after_leading_axis(name: &str) -> Option<&str> {
    let (rest, limit) = if let Some(rest) = name.strip_prefix("RC") {
        (rest, 16_384)
    } else if let Some(rest) = name.strip_prefix('R') {
        (rest, 1_048_576)
    } else {
        (name.strip_prefix('C')?, 16_384)
    };
    let (number, tail) = rest.split_at(rest.bytes().take_while(u8::is_ascii_digit).count());
    number.parse::<u32>().is_ok_and(|number| (1..=limit).contains(&number)).then_some(tail)
}

/// Whether the character `ch` may stand in a name, first (`initial`) or later: Excel's name
/// classes, the ones ADDRESS's sheet quoting follows. A formula's LET and LAMBDA names follow
/// them too (sweep280 money r17 NM1, NM3, Excel 16.0.20625: `a?`, `a\b`, `a×b`, `¡a`, `a¤`, `a°`,
/// `¼`, `a€`, `a—b` and `a٣` enter, `a¬b`, `a¢`, `a£`, `a©`, `a®`, `a»`, `a‿b`, `٣a` and `?a` are
/// refused). A character past the Basic Multilingual Plane is a pair of surrogates, which both
/// classes hold.
pub fn name_character(ch: char, initial: bool) -> bool {
    let mut units = [0u16; 2];
    ch.encode_utf16(&mut units)
        .iter()
        .enumerate()
        .all(|(index, &unit)| address_name_character(unit, initial && index == 0))
}

/// Whether a sheet name must be quoted in a reference qualifier (`'name'!A1`), by the rule
/// ADDRESS's sheet text follows (Excel-measured by renaming a sheet through 70 names).
pub fn sheet_name_needs_quotes(name: &str) -> bool {
    let units: Vec<u16> = name.encode_utf16().collect();
    match quote_sheet_text_if_needed(&ExcelText::from_utf16_code_units(units.clone())) {
        Ok(text) => text != units,
        Err(_) => true,
    }
}

pub(crate) fn quote_sheet_text_if_needed(
    sheet_text: &ExcelText,
) -> Result<Vec<u16>, WorksheetErrorCode> {
    let units = sheet_text.utf16_code_units();
    let escaped_len = units.len() + units.iter().filter(|&&unit| unit == 39).count();
    if units.len() > 255 || escaped_len > 256 {
        return Err(WorksheetErrorCode::Value);
    }
    let simple_token = |token: &[u16]| {
        token
            .iter()
            .enumerate()
            .all(|(index, &unit)| address_name_character(unit, index == 0))
    };
    let simple = if units.is_empty() {
        true
    } else if units[0] == 91 {
        // A workbook in brackets takes any name character, a period or digit first included
        // (Excel 16.0.20625, sweep280 money r17 N18: `[.a]S` stands unquoted).
        units
            .iter()
            .position(|&unit| unit == 93)
            .is_some_and(|end| {
                end > 1
                    && units[1..end]
                        .iter()
                        .all(|&unit| address_name_character(unit, false))
                    && simple_token(&units[end + 1..])
            })
    } else {
        simple_token(units) && !address_name_is_reference(units)
    };
    if simple {
        return Ok(units.to_vec());
    }
    let mut quoted = Vec::with_capacity(escaped_len + 2);
    quoted.push(39);
    for &unit in units {
        quoted.push(unit);
        if unit == 39 {
            quoted.push(39);
        }
    }
    quoted.push(39);
    Ok(quoted)
}

struct AddressBuffer(Vec<u16>);

impl AddressBuffer {
    fn literal(&mut self, text: &str) {
        let remaining = 258usize.saturating_sub(self.0.len());
        self.0.extend(text.encode_utf16().take(remaining));
    }

    fn integer(&mut self, number: i64) {
        // Signs are literal fragments; magnitude digits append atomically.
        if number < 0 {
            self.literal("-");
        }
        let digits = number.unsigned_abs().to_string();
        if digits.len() <= 258usize.saturating_sub(self.0.len()) {
            self.literal(&digits);
        }
    }
}

fn column_label_from_index(mut col: usize) -> Option<String> {
    if col == 0 {
        return None;
    }
    let mut chars = Vec::new();
    while col > 0 {
        let rem = (col - 1) % 26;
        chars.push((b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    chars.reverse();
    Some(chars.into_iter().collect())
}

pub(crate) fn format_address_body(
    row: i64,
    col: i64,
    abs_num: usize,
    a1_style: bool,
    sheet_text: Option<&ExcelText>,
) -> Result<ExcelText, WorksheetErrorCode> {
    if !(1..=4).contains(&abs_num) {
        return Err(WorksheetErrorCode::Value);
    }
    let row_relative = !a1_style && matches!(abs_num, 3 | 4);
    let col_relative = !a1_style && matches!(abs_num, 2 | 4);
    let valid_coordinate = |value: i64, limit: i64, relative: bool| {
        if relative {
            (-limit + 1..limit).contains(&value)
        } else {
            (1..=limit).contains(&value)
        }
    };
    if !valid_coordinate(row, 1_048_576, row_relative)
        || !valid_coordinate(col, 16_384, col_relative)
    {
        return Err(WorksheetErrorCode::Value);
    }
    let prefix = match sheet_text {
        Some(sheet) => {
            let mut prefix = quote_sheet_text_if_needed(sheet)?;
            prefix.push(33);
            prefix
        }
        None => Vec::new(),
    };
    // The sheet prefix is constructed before the bounded body append. An
    // admitted escaped name can make the prefix itself 259 UTF-16 units long.
    let mut address = AddressBuffer(prefix);
    if a1_style {
        let col_part = column_label_from_index(col as usize).ok_or(WorksheetErrorCode::Value)?;
        if matches!(abs_num, 1 | 3) {
            address.literal("$");
        }
        address.literal(&col_part);
        if matches!(abs_num, 1 | 2) {
            address.literal("$");
        }
        address.integer(row);
    } else {
        for (label, number, relative) in [("R", row, row_relative), ("C", col, col_relative)] {
            address.literal(label);
            if !relative || number != 0 {
                if relative {
                    address.literal("[");
                }
                address.integer(number);
                if relative {
                    address.literal("]");
                }
            }
        }
    }
    Ok(ExcelText::from_utf16_code_units(address.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quoted(name: &str) -> bool {
        sheet_name_needs_quotes(name)
    }

    /// Excel's answers for sheet texts around the `.R1C1` tail (Excel 16.0.20625, sweep280
    /// lookup r15 D-addr and money r17 N18).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn r1c1_tail_turns_the_reading_over() {
        for name in [
            "R1.R1C1",
            "R1.R1C10",
            "R1.R1C1.x",
            "R1.R1C1foo",
            "R1.R1C1R1C1",
            "R2.R1C1",
            "C2.R1C1",
            "R1048576.R1C1",
            "C16384.R1C1",
            "r1.r1c1",
            "A1.B2.R1C2",
            "A1.B2.R2C2",
            "A1.B2..R1C1",
            "A1.B2.A1",
            "R1.R1",
            "R1.RC1",
        ] {
            assert!(quoted(name), "{name} is quoted in Excel");
        }
        for name in [
            "R1.R2C2",
            "R1.R1C2",
            "R6.R6C5",
            "R1.R01C1",
            "R1.R10C1",
            "R1..R1C1",
            "R1.R1C29",
            "R1048577.R1C1",
            "C16385.R1C1",
            "RC.R1C1",
            "R1.RC",
            "R1.R1C",
            "A1.B2.R1C1",
            "A1.B2.R1C1x",
            "A1.B2.R1C1foo",
            "A1.R1C1",
            "Z9.R1C1",
            "XFE1.R1C1",
            "[.a]S",
        ] {
            assert!(!quoted(name), "{name} stands unquoted in Excel");
        }
    }
}
