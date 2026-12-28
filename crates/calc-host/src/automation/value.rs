//! Range.Value's E6 type selection. This does not render or coerce a cell's value.
//! CELL's format classifier is private to CalcFunc and has different measured rules (for
//! example yyyy-mm-dd is CELL class G). Keep undecidable Automation classes as refusals.
use super::*;
use calc_doc_model::{AxisEdit, StyleTable};
use calc_func::locale::FormatProfile;
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct Formats {
    sheets: Arc<[calc_doc::LoadedSheet]>,
    axis_edits: Vec<AxisEdit>,
    builtin: BTreeMap<u32, String>,
    pub(super) profile: Option<FormatProfile>,
    /// The book counts serials from 1904-01-01: a date-formatted serial is returned as an OLE
    /// DATE 1462 days later (dc-dibvx), the inverse of `Range.Value`'s put.
    date1904: bool,
}

impl Formats {
    pub(super) fn new(host: &crate::HostState) -> Self {
        Self {
            sheets: host.loaded().shared_sheets(),
            axis_edits: host.axis_edits.clone(),
            builtin: host.builtin_formats.clone(),
            profile: host.entry_environment().profile,
            date1904: host.declared_date1904(),
        }
    }
    /// The merged areas of `sheet`, for a reader without a session.
    pub(super) fn merged_areas(&self, model: &ModelRoot, sheet: SheetId) -> Vec<GridArea> {
        let loaded = self.sheets.iter().find(|loaded| loaded.id() == sheet);
        crate::facts::merged_areas(model, loaded, &self.axis_edits, sheet)
    }
    fn code<'a>(&'a self, styles: &'a StyleTable, id: u32) -> Option<&'a str> {
        // A file's declared code wins over the session's regional built-in meaning.
        styles
            .number_formats
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.code.as_str())
            .or_else(|| self.builtin.get(&id).map(String::as_str))
            .or_else(|| calc_doc_model::builtin_number_format(id))
    }
    pub(super) fn number(&self, model: &ModelRoot, at: CellKey, number: f64) -> Reply {
        let styles = model.definitions().styles();
        let style = model
            .definitions()
            .cell_format(at)
            .or_else(|| styles.runs.get(at))
            .unwrap_or_else(|| {
                crate::facts::imported_style(
                    self.sheets.iter().find(|s| s.id() == at.sheet()),
                    &self.axis_edits,
                    at,
                )
            });
        // A file without a styles part: every cell is General.
        if styles.cell_formats.is_empty() {
            return Ok(AutoValue::R8(number));
        }
        let format = styles
            .cell_formats
            .get(style as usize)
            .ok_or_else(unknown)?;
        let id = format.number_format_id.unwrap_or(0);
        let code = self.code(styles, id).ok_or_else(unknown)?;
        // The built-in currency formats are in the region's own currency (dc-xepkm); the codes known
        // here for them are the American ones. A code the file declares is read like any other.
        if matches!(calc_doc_model::number_format_like(id), 5..=8 | 42 | 44)
            && !styles.number_formats.iter().any(|f| f.id == id)
            && !self.builtin.contains_key(&id)
        {
            return currency(number);
        }
        let symbol = self.profile.as_ref().map(|profile| profile.currency_symbol);
        let class = class(code, symbol)?;
        if matches!(class, Class::Currency) {
            return currency(number);
        }
        if matches!(class, Class::Date) {
            // A 1904 serial of one or more is the OLE DATE 1462 days later; below one it is a time
            // of day, as the put treats it (Windows cases 13 and 50).
            let number = if self.date1904 && number >= 1.0 {
                number + 1462.0
            } else {
                number
            };
            // OLE Automation DATE's finite range; E6 preserves the serial's bits.
            if !number.is_finite() || number <= -657_435. || number >= 2_958_466. {
                return Err(overflow());
            }
            return Ok(AutoValue::Date(number));
        }
        if matches!(class, Class::Time) {
            return Ok(AutoValue::R8(number));
        }
        // E6 A11's accounting code escapes the dollar and grouping comma; the locale's
        // Currency style in A13 does not. Require the session's Currency style lineage
        // as well as its actual code; a currency-looking token alone is not enough.
        if let Some(style) = format.xf_id.and_then(|xf| {
            styles
                .cell_styles
                .iter()
                .find(|s| s.xf_id == xf && s.builtin_id == Some(4))
        }) {
            let base = styles
                .cell_style_formats
                .get(style.xf_id as usize)
                .ok_or_else(unknown)?;
            let base_code = self
                .code(styles, base.number_format_id.unwrap_or(0))
                .ok_or_else(unknown)?;
            if code == base_code {
                if style.custom_builtin || self.profile.is_none() {
                    return Err(unknown());
                }
                return currency(number);
            }
        }
        // A non-default XF with no named-style record could be the lost Currency
        // lineage. The number-format string alone cannot distinguish it from accounting; one without a currency sign
        // is neither, and neither is one whose signs all stand after a backslash, which the style never writes.
        let (mut plain, mut colour) = (String::new(), false);
        let mut letters = code.chars().peekable();
        while let Some(letter) = letters.next() {
            match letter {
                '\\' => {
                    letters.next();
                }
                // A colour or a condition; `[$` names a currency.
                '[' | ']' => colour = letter == '[' && letters.peek() != Some(&'$'),
                _ if colour => {}
                _ => plain.push(letter),
            }
        }
        let signed = plain.contains('$') || symbol.is_some_and(|symbol| plain.contains(symbol));
        if signed && format
            .xf_id
            .is_some_and(|xf| xf != 0 && !styles.cell_styles.iter().any(|s| s.xf_id == xf))
        {
            return Err(unknown());
        }
        Ok(AutoValue::R8(number))
    }
}
fn unknown() -> AutoError {
    AutoError::not_modelled(
        "Range.Value format class is not known from the session; use Value2",
        "dc-1nbp.6",
    )
}
/// Round the exact binary64 value to 1/10000 units without first rounding its scaled
/// value to binary64. That intermediate loses CY units above 2^53 scaled units.
fn currency(number: f64) -> Reply {
    if !number.is_finite() || number.abs() >= 1_000_000_000_000_000. {
        return Err(overflow());
    }
    let bits = number.to_bits();
    let negative = bits >> 63 != 0;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    let (significand, shift) = if exponent == 0 {
        (fraction, 1074)
    } else {
        (fraction | (1u64 << 52), 1075 - exponent)
    };
    // The finite magnitude bound above implies shift >= 3 and a product below 2^67.
    let product = u128::from(significand) * 10_000;
    let magnitude = if shift >= 128 {
        0
    } else {
        let shift = shift as u32;
        let whole = product >> shift;
        let remainder = product & ((1u128 << shift) - 1);
        whole + u128::from(remainder >= (1u128 << (shift - 1)))
    };
    let limit = (i64::MAX as u128) + u128::from(negative);
    if magnitude > limit {
        return Err(overflow());
    }
    let signed = if negative {
        -(magnitude as i128)
    } else {
        magnitude as i128
    };
    Ok(AutoValue::Currency(
        i64::try_from(signed).map_err(|_| overflow())?,
    ))
}
fn overflow() -> AutoError {
    // Excel errors carry EXCEPINFO; Status would incorrectly return DISP_E_OVERFLOW directly.
    AutoError::excel(0x8002_000Au32 as i32, "")
}
enum Class {
    Number,
    Date,
    Time,
    Currency,
}

/// What `Range.Value` makes of a number under this format code. It is a Currency where the code
/// holds the region's currency symbol, bare or alone in quotes, and not in brackets, after a backslash or
/// in a longer quoted text (Excel 16.0.20625, en-ZA and en-US, dc-xepkm).
fn class(code: &str, symbol: Option<&str>) -> Result<Class, AutoError> {
    // Split sections only outside literals/brackets.
    let mut quoted = false;
    let mut bracket = false;
    let mut escaped = false;
    let mut start = 0;
    let mut sections = Vec::new();
    for (i, ch) in code.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if !quoted && matches!(ch, '\\' | '_' | '*') {
            escaped = true;
            continue;
        }
        if ch == '"' {
            quoted = !quoted;
        }
        if !quoted {
            if ch == '[' {
                bracket = true;
            }
            if ch == ']' {
                bracket = false;
            }
            if ch == ';' && !bracket {
                sections.push(&code[start..i]);
                start = i + 1;
            }
        }
    }
    if quoted || bracket || escaped {
        return Err(unknown());
    }
    sections.push(&code[start..]);
    if sections.len() > 4 {
        return Err(unknown());
    }
    // The first section decides for every number, whatever its condition: `yyyy;0` gives a Date for -1 and
    // `0;yyyy` a Double (Excel's answers in fixtures/filters-and-sheets).
    let (class, currency) = section(sections[0], symbol)?;
    Ok(if currency { Class::Currency } else { class })
}

/// One section's class, without regard to currency, and whether it holds the currency symbol.
fn section(code: &str, symbol: Option<&str>) -> Result<(Class, bool), AutoError> {
    // The end stays: `_ ` leaves the width of a space.
    let code = code.trim_start();
    // The same length as `code`, so one position serves both.
    let lower = code.to_ascii_lowercase();
    if matches!(lower.trim_end(), "general" | "@" | "") {
        return Ok((Class::Number, false));
    }
    let (mut date, mut month, mut time, mut currency) = (false, false, false, false);
    let mut at = 0;
    while let Some(ch) = lower[at..].chars().next() {
        let rest = &lower[at..];
        if let Some(symbol) = symbol.filter(|symbol| code[at..].starts_with(*symbol)) {
            currency = true;
            at += symbol.len();
            continue;
        }
        if let Some(mark) = ["am/pm", "a/p"].iter().find(|mark| rest.starts_with(**mark)) {
            at += mark.len();
            continue;
        }
        if rest.starts_with("general") {
            at += "general".len();
            continue;
        }
        let next = at + ch.len_utf8();
        at = match ch {
            '"' => {
                let end = next + code[next..].find('"').ok_or_else(unknown)?;
                currency |= symbol == Some(&code[next..end]);
                end + 1
            }
            // An escaped symbol is text like any other: `\R0` gives a Double.
            '\\' | '_' | '*' => next + code[next..].chars().next().ok_or_else(unknown)?.len_utf8(),
            '[' => {
                let end = next + rest[1..].find(']').ok_or_else(unknown)?;
                let token = &lower[next..end];
                if matches!(token, "h" | "hh" | "m" | "mm" | "s" | "ss") {
                    time = true;
                } else if !(token.starts_with(['$', '<', '>', '=']) || token.starts_with("dbnum")
                    || matches!(
                        token,
                        "black"
                            | "blue"
                            | "cyan"
                            | "green"
                            | "magenta"
                            | "red"
                            | "white"
                            | "yellow"
                    )
                    || token
                        .strip_prefix("color")
                        .is_some_and(|v| v.trim().parse::<u8>().is_ok_and(|v| (1..=56).contains(&v))))
                {
                    return Err(unknown());
                }
                end + 1
            }
            // Without a region nothing says whose currency this is.
            '$' if symbol.is_none() => return Err(unknown()),
            'y' | 'd' => {
                date = true;
                next
            }
            'm' => {
                month = true;
                next
            }
            'h' | 's' => {
                time = true;
                next
            }
            // Scientific notation's E is numeric. The year and the name of an era alone make no date,
            // and b1 and b2 say which calendar the year is of.
            'e' | 'g' => next,
            'b' if lower[next..].starts_with(['1', '2']) => next + 1,
            // Nor do a year of the Buddhist era and the weekday of a Chinese or Japanese format (Excel 16.0.20729).
            'b' => next,
            'a' if rest.starts_with("aaa") => next + 2,
            'a' if code[..at].to_ascii_lowercase().ends_with("aaa") => next,
            c if c.is_ascii_alphabetic() => return Err(unknown()),
            _ => next,
        };
    }
    let class = if date || (month && !time) {
        Class::Date
    } else if time {
        Class::Time
    } else {
        Class::Number
    };
    Ok((class, currency))
}
