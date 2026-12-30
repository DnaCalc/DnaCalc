//! A result as text that Excel and DNA Calc's grid read back as cells (dc-zr6e1): tab-separated
//! rows for the clipboard, comma-separated rows for a file.
//!
//! A field is quoted only when it holds the separator, a line break or a double quote, and a quote
//! inside it is doubled: Excel's convention for the text it copies and the CSV it saves. A value
//! is written as Excel reads it back when it is pasted or typed: a number in the shortest decimal
//! that reads back as the same binary64 (never rounded to the 15 digits Excel shows), `TRUE` and
//! `FALSE`, an error code as Excel spells it, text as it is, and nothing for a blank.

use crate::RawValue;

pub use calc_value::matrix_shape;

/// Only whole-cell properties read from external table cells cross the clipboard bridge.
/// An absent property leaves the destination unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CellStyle {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub color: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
    pub horizontal: Option<crate::HorizontalAlignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical: Option<crate::VerticalAlignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_name: Option<String>,
    /// Size in points: `11`, `10.5`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<String>,
    /// The number format code. A cell with the Text format `@` keeps its text as typed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
    /// The cell's own top, right, bottom and left edge.
    #[serde(skip_serializing_if = "no_borders")]
    pub borders: [Option<crate::EdgeStroke>; 4],
    /// The rows and columns of the merged cell that starts here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<(u32, u32)>,
}

fn no_borders(borders: &[Option<crate::EdgeStroke>; 4]) -> bool {
    borders.iter().all(Option::is_none)
}

impl CellStyle {
    /// This style with every property that `over` states taken from `over`.
    #[must_use]
    pub fn under(self, over: Self) -> Self {
        let [top, right, bottom, left] = self.borders;
        let [over_top, over_right, over_bottom, over_left] = over.borders;
        Self {
            bold: over.bold.or(self.bold),
            italic: over.italic.or(self.italic),
            underline: over.underline.or(self.underline),
            strike: over.strike.or(self.strike),
            color: over.color.or(self.color),
            background: over.background.or(self.background),
            horizontal: over.horizontal.or(self.horizontal),
            vertical: over.vertical.or(self.vertical),
            wrap: over.wrap.or(self.wrap),
            font_name: over.font_name.or(self.font_name),
            font_size: over.font_size.or(self.font_size),
            number_format: over.number_format.or(self.number_format),
            borders: [over_top.or(top), over_right.or(right), over_bottom.or(bottom), over_left.or(left)],
            merge: over.merge.or(self.merge),
        }
    }
}

/// Sparse zero-based offsets in the rectangular table, in row order.
pub type TableStyles = std::collections::BTreeMap<usize, CellStyle>;

/// Escape text in clipboard table cells and double-quoted attributes.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The table a browser Copy publishes alongside the tab-separated text.
/// A receiver can use the copy token only in the originating session.
pub fn encode_html(rows: &[Vec<String>], token: u64, session: &str) -> String {
    format!(
        "<table data-dnacalc-clipboard=\"{token}\" data-dnacalc-session=\"{}\">{}</table>",
        escape(session),
        rows.iter()
            .map(|row| format!(
                "<tr>{}</tr>",
                row.iter()
                    .map(|cell| format!("<td>{}</td>", escape(cell).replace('\n', "<br>")))
                    .collect::<String>()
            ))
            .collect::<String>()
    )
}

/// The most cells Copy and Download take from one result. Above it the Explorer says so rather
/// than copying part of the array.
pub const COPY_CELL_LIMIT: usize = 250_000;

/// The UTF-8 byte order mark a saved table starts with: Excel opens a CSV file as UTF-8 only when
/// the file starts with it (as Excel's own "CSV UTF-8" does).
pub const BOM: &str = "\u{feff}";

/// What separates the fields of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separator {
    /// The clipboard's and a `.tsv` file's.
    Tab,
    /// A `.csv` file's.
    Comma,
}

impl Separator {
    pub fn char(self) -> char {
        match self {
            Self::Tab => '\t',
            Self::Comma => ',',
        }
    }

    /// The file extension of a table written with this separator.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Tab => "tsv",
            Self::Comma => "csv",
        }
    }

    /// The media type of a file written with this separator.
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Tab => "text/tab-separated-values;charset=utf-8",
            Self::Comma => "text/csv;charset=utf-8",
        }
    }
}

/// A number as the shortest decimal that reads back as the same binary64: plain digits from
/// 1E-06 to below 1E+21, otherwise a mantissa and an exponent as Excel writes one (`1E+21`,
/// `5E-324`). Zero is `0`, negative zero too (a cell holds no negative zero); a value that is not
/// finite, which no cell holds, is `#NUM!`.
pub fn number_text(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if !value.is_finite() {
        return "#NUM!".to_owned();
    }
    // Both of Rust's forms are the shortest decimal that reads back as `value`.
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("a scientific number has an exponent");
    let exponent: i32 = exponent.parse().expect("a decimal exponent");
    if (-6..=20).contains(&exponent) {
        return format!("{value}");
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}E{sign}{:02}", exponent.unsigned_abs())
}

/// One value as Excel reads it back.
pub fn value_text(raw: &RawValue) -> String {
    match raw {
        RawValue::Number { bits } => number_text(f64::from_bits(*bits)),
        RawValue::Text(units) => String::from_utf16_lossy(units),
        RawValue::Logical(true) => "TRUE".to_owned(),
        RawValue::Logical(false) => "FALSE".to_owned(),
        RawValue::Error(code) => code.clone(),
        RawValue::Blank => String::new(),
        RawValue::Other { display, .. } => display.clone(),
    }
}

/// One field: quoted when it holds the separator, a line break or a quote, the quote doubled.
pub fn field(text: &str, separator: Separator) -> String {
    if text.contains([separator.char(), '\r', '\n', '"']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn row<'a>(fields: impl Iterator<Item = &'a str>, separator: Separator) -> String {
    let mut line = String::new();
    for (index, text) in fields.enumerate() {
        if index > 0 {
            line.push(separator.char());
        }
        line.push_str(&field(text, separator));
    }
    line
}

/// Rows of fields, the rows separated by CR LF with no line end after the last (DNA Calc's grid
/// Copy, which also writes an HTML table beside it).
pub fn encode(rows: &[Vec<String>], separator: Separator) -> String {
    rows.iter()
        .map(|fields| row(fields.iter().map(String::as_str), separator))
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// [`encode`] with tabs.
pub fn encode_tsv(rows: &[Vec<String>]) -> String {
    encode(rows, Separator::Tab)
}

/// Rows of values as the clipboard or a file holds them: every row ends with CR LF, as Excel's
/// own copied text does, so a blank last row is kept.
pub fn table(rows: &[Vec<RawValue>], separator: Separator) -> String {
    let mut out = String::new();
    for values in rows {
        let texts: Vec<String> = values.iter().map(value_text).collect();
        out.push_str(&row(texts.iter().map(String::as_str), separator));
        out.push_str("\r\n");
    }
    out
}

/// A saved table: [`BOM`], then [`table`].
pub fn file_text(rows: &[Vec<RawValue>], separator: Separator) -> String {
    format!("{BOM}{}", table(rows, separator))
}

/// A count with thousands separators, for the words around a table (`250,000 cells`).
pub fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The name a saved result is offered under: `formula-result-<rows>x<columns>.csv`.
pub fn file_name(rows: usize, columns: usize, separator: Separator) -> String {
    format!("formula-result-{rows}x{columns}.{}", separator.extension())
}

/// A name for text on the clipboard: its length and an FNV-1a hash. How lines end doesn't count, nor whether the last one
/// does, because that can differ by platform; every other line end is a row. It
/// tells one text from another; it is no protection against a made-up text.
pub fn text_name(text: &str) -> String {
    let plain = text.replace("\r\n", "\n").replace('\r', "\n");
    let plain = plain.strip_suffix('\n').unwrap_or(&plain);
    let hash = plain.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{:x}-{hash:016x}", plain.len())
}

/// Text from another program as rows of fields: rows end at CR LF, LF or CR, fields at a tab, and
/// a field that starts with a quote runs to its closing quote (a doubled quote inside is one
/// quote), so a quoted field can hold tabs and line breaks. The line end after the last row adds
/// no row. A quote that never closes is text, as the rest of its field is.
pub fn decode_text(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let chars: Vec<char> = text.chars().collect();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut at = 0;
    let mut row_open = false;
    while at < chars.len() {
        let ch = chars[at];
        if ch == '"' && field.is_empty() {
            if let Some((quoted, next)) = quoted_field(&chars, at) {
                field.push_str(&quoted);
                at = next;
                row_open = true;
                continue;
            }
        }
        match ch {
            '\t' => {
                row.push(std::mem::take(&mut field));
                row_open = true;
            }
            '\r' | '\n' => {
                if ch == '\r' && chars.get(at + 1) == Some(&'\n') {
                    at += 1;
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                row_open = false;
            }
            _ => {
                field.push(ch);
                row_open = true;
            }
        }
        at += 1;
    }
    if row_open {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// The quoted field starting at `start`, and where reading goes on: `None` when the quote never
/// closes before the end of the text.
fn quoted_field(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut at = start + 1;
    while at < chars.len() {
        if chars[at] == '"' {
            if chars.get(at + 1) == Some(&'"') {
                text.push('"');
                at += 2;
                continue;
            }
            return Some((text, at + 1));
        }
        text.push(chars[at]);
        at += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(value: f64) -> RawValue {
        RawValue::Number { bits: value.to_bits() }
    }

    fn text(value: &str) -> RawValue {
        RawValue::Text(value.encode_utf16().collect())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_text_keeps_its_name_when_a_platform_changes_its_line_ends() {
        let name = text_name("17\r\n29\r\n");
        assert_eq!(name, text_name("17\n29"));
        assert_eq!(name, text_name("17\r29\r"));
        for other in ["", "17", "29\r\n17\r\n", "17\t29", "17\r\n28\r\n", "17\r\n\r\n29\r\n", "17\r\n29\r\n\r\n"] {
            assert_ne!(name, text_name(other), "{other:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn numbers_are_the_shortest_decimal_that_reads_back_exactly() {
        let cases: &[(f64, &str)] = &[
            (3.0, "3"),
            (-2.5, "-2.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1.0 / 3.0, "0.3333333333333333"),
            (123_456_789_012_345_680.0, "123456789012345680"),
            (1e20, "100000000000000000000"),
            (1e21, "1E+21"),
            (-1.5e300, "-1.5E+300"),
            (f64::MAX, "1.7976931348623157E+308"),
            (0.000_001, "0.000001"),
            (1.5e-7, "1.5E-07"),
            (5e-324, "5E-324"),
            (2.2250738585072014e-308, "2.2250738585072014E-308"),
            (0.0, "0"),
            (-0.0, "0"),
            (f64::NAN, "#NUM!"),
            (f64::INFINITY, "#NUM!"),
        ];
        for (value, expected) in cases {
            assert_eq!(number_text(*value), *expected, "{value:e}");
            if value.is_finite() && *value != 0.0 {
                let back: f64 = expected.parse().unwrap();
                assert_eq!(back.to_bits(), value.to_bits(), "{expected} reads back");
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn values_are_written_as_excel_reads_them_back() {
        assert_eq!(value_text(&number(1.5)), "1.5");
        assert_eq!(value_text(&RawValue::Logical(true)), "TRUE");
        assert_eq!(value_text(&RawValue::Logical(false)), "FALSE");
        assert_eq!(value_text(&RawValue::Error("#DIV/0!".into())), "#DIV/0!");
        assert_eq!(value_text(&RawValue::Error("#N/A".into())), "#N/A");
        assert_eq!(value_text(&RawValue::Blank), "");
        assert_eq!(value_text(&text("")), "");
        assert_eq!(value_text(&text("  spaced  ")), "  spaced  ");
        assert_eq!(value_text(&text("😃")), "😃");
        let other = RawValue::Other { kind: "Lambda".into(), display: "#CALC!".into() };
        assert_eq!(value_text(&other), "#CALC!");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fields_are_quoted_only_for_the_separator_line_breaks_and_quotes() {
        assert_eq!(field("plain", Separator::Tab), "plain");
        assert_eq!(field("a,b", Separator::Tab), "a,b");
        assert_eq!(field("a,b", Separator::Comma), "\"a,b\"");
        assert_eq!(field("a\tb", Separator::Tab), "\"a\tb\"");
        assert_eq!(field("a\tb", Separator::Comma), "a\tb");
        assert_eq!(field("line\nbreak", Separator::Tab), "\"line\nbreak\"");
        assert_eq!(field("cr\rhere", Separator::Comma), "\"cr\rhere\"");
        assert_eq!(field("say \"hi\"", Separator::Tab), "\"say \"\"hi\"\"\"");
        assert_eq!(field("\"", Separator::Comma), "\"\"\"\"");
        assert_eq!(field("", Separator::Tab), "");
        assert_eq!(field("  ", Separator::Comma), "  ");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tables_end_every_row_and_keep_blank_rows_and_empty_strings() {
        let rows = vec![
            vec![number(1.0), text("a\tb"), RawValue::Logical(true)],
            vec![RawValue::Blank, text(""), RawValue::Error("#N/A".into())],
            vec![number(-0.0), text("x,y"), number(0.1 + 0.2)],
            vec![RawValue::Blank, RawValue::Blank, RawValue::Blank],
        ];
        assert_eq!(
            table(&rows, Separator::Tab),
            "1\t\"a\tb\"\tTRUE\r\n\t\t#N/A\r\n0\tx,y\t0.30000000000000004\r\n\t\t\r\n"
        );
        assert_eq!(
            table(&rows, Separator::Comma),
            "1,a\tb,TRUE\r\n,,#N/A\r\n0,\"x,y\",0.30000000000000004\r\n,,\r\n"
        );
        assert_eq!(table(&[], Separator::Tab), "");
        assert_eq!(table(&[vec![RawValue::Blank]], Separator::Tab), "\r\n");
        let file = file_text(&rows, Separator::Comma);
        assert!(file.starts_with("\u{feff}1,a\tb,TRUE\r\n"), "{file:?}");
        assert!(file.ends_with(",,\r\n"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn grid_copy_text_has_no_line_end_after_the_last_row() {
        let rows = vec![
            vec!["1".to_owned(), "a\"b".to_owned()],
            vec![String::new(), "line\nbreak".to_owned()],
        ];
        assert_eq!(encode_tsv(&rows), "1\t\"a\"\"b\"\r\n\t\"line\nbreak\"");
        assert_eq!(encode(&rows, Separator::Comma), "1,\"a\"\"b\"\r\n,\"line\nbreak\"");
        assert_eq!(encode_tsv(&[]), "");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn saved_tables_are_named_by_their_size() {
        assert_eq!(file_name(1000, 20, Separator::Comma), "formula-result-1000x20.csv");
        assert_eq!(file_name(3, 4, Separator::Tab), "formula-result-3x4.tsv");
        assert_eq!(Separator::Comma.media_type(), "text/csv;charset=utf-8");
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(250_500), "250,500");
        assert_eq!(grouped(1_048_576), "1,048,576");
    }
}
