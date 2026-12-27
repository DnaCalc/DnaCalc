//! Workbooks as text files: a comma- or tab-delimited file opened as a workbook of one sheet, and a sheet
//! written as one (dc-nqe35). Microsoft documents what a text file keeps: "the text and values as they are
//! displayed in cells of the active worksheet", rows end in a carriage return, and a comma-delimited field
//! that holds a comma is quoted, with its quotes doubled.

use crate::{
    CellEdit, CellInput, FormatPatch, HostOptions, HostSession, HostState, MemorySource, OpenPolicy, SavePolicy, SessionCommand, SkinIntent,
    TypedEntry, WorkbookCommand,
};
use calc_value::{CellKey, GridArea, SheetId};
use std::sync::Arc;

/// A text format a workbook can be saved in: its `XlFileFormat` number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextFormat(i32);

impl TextFormat {
    /// xlCSV and xlCSVWindows, xlCSVUTF8, xlCurrentPlatformText and xlTextWindows, xlUnicodeText.
    const KNOWN: [i32; 6] = [6, 23, 62, -4158, 20, 42];

    /// xlCurrentPlatformText.
    pub const TEXT: Self = Self(-4158);

    pub fn new(number: i64) -> Option<Self> {
        Self::KNOWN.into_iter().find(|known| i64::from(*known) == number).map(Self)
    }

    pub fn number(self) -> i32 {
        self.0
    }

    pub fn delimiter(self) -> char {
        if matches!(self.0, 6 | 23 | 62) { ',' } else { '\t' }
    }

    pub fn extension(self) -> &'static str {
        if self.delimiter() == ',' { "csv" } else { "txt" }
    }

    /// The format of a file read from `path`: its extension, and the encoding its byte order mark names.
    /// None when the extension is not one of a text file.
    pub fn of_file(path: &str, bytes: &[u8]) -> Option<Self> {
        let (_, extension) = path.rsplit_once('.')?;
        let marked = |mark: &[u8]| bytes.starts_with(mark);
        if extension.eq_ignore_ascii_case("csv") {
            Some(Self(if marked(&[0xEF, 0xBB, 0xBF]) { 62 } else { 6 }))
        } else if extension.eq_ignore_ascii_case("txt") {
            Some(Self(if marked(&[0xFF, 0xFE]) { 42 } else { -4158 }))
        } else {
            None
        }
    }

    fn encode(self, text: &str) -> Vec<u8> {
        match self.0 {
            62 => [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
            42 => [0xFEFF].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect(),
            _ => calc_func::windows_1252(text),
        }
    }
}

/// The text file of `sheet`: what its cells show, from the first cell in use to the last (Excel 16.0.20625: a sheet
/// with B2 and D4 gives three rows of three fields). `list` stands between the fields in place of a comma.
pub fn write_text_file(host: &HostState, sheet: SheetId, format: TextFormat, list: Option<char>) -> Result<Vec<u8>, String> {
    let delimiter = list.filter(|_| format.delimiter() == ',').unwrap_or(format.delimiter());
    let mut text = String::new();
    if let Some(used) = host.used_area(sheet) {
        let columns = used.first().column()..=used.last().column();
        for row in used.first().row()..=used.last().row() {
            let cells = columns.clone().map(|column| CellKey::new(sheet, row, column)).collect::<Result<Vec<_>, _>>()
                .map_err(|why| why.to_string())?;
            let page = crate::project(host, &crate::ProjectionRequest { cells }).map_err(|why| format!("{why:?}"))?;
            for (column, cell) in page.cells().iter().enumerate() {
                if column > 0 {
                    text.push(delimiter);
                }
                let shown = crate::shown_text(host, cell);
                // Excel quotes a tab in a comma-delimited file too.
                if shown.contains([delimiter, '\t', '"', '\n', '\r']) {
                    text.push('"');
                    text.push_str(&shown.replace('"', "\"\""));
                    text.push('"');
                } else {
                    text.push_str(&shown);
                }
            }
            text.push_str("\r\n");
        }
    }
    Ok(format.encode(&text))
}

/// How `Workbooks.OpenText` reads a file; `Workbooks.Open` reads one by its format.
#[derive(Clone, Debug)]
pub struct TextLayout {
    pub fields: calc_func::TextFields,
    /// The file's code page when it has no byte order mark.
    pub page: Option<i64>,
    /// The row of the file that becomes row 1, from 1.
    pub start_row: usize,
    /// The columns, from 1, whose fields stay text.
    pub text_columns: Vec<usize>,
    /// The columns, from 1, whose fields are dates with their parts in that order: `YMD`, `DMY`.
    pub date_columns: Vec<(usize, [char; 3])>,
    /// The columns, from 1, left out.
    pub skipped_columns: Vec<usize>,
    /// Where the second column of a file of fixed widths and those after it begin, in characters; empty for a file with
    /// delimiters. `fields` then gives each row as one field.
    pub starts: Vec<usize>,
    /// `12-` is a number.
    pub trailing_minus: bool,
    /// The decimal and the thousands separator, where they are not those of US English.
    pub separators: Option<(char, char)>,
}

impl From<TextFormat> for TextLayout {
    fn from(format: TextFormat) -> Self {
        let fields =
            calc_func::TextFields { delimiters: vec![format.delimiter()], consecutive: false, qualifier: Some('"') };
        Self {
            fields, page: None, start_row: 1, text_columns: Vec::new(), date_columns: Vec::new(), skipped_columns: Vec::new(),
            starts: Vec::new(), trailing_minus: false, separators: None,
        }
    }
}

/// The workbook package that the text file `path` opens as: one sheet named after the file, each field read as an
/// entry in US English, which is how a macro's `Workbooks.Open` and `OpenText` read one.
/// `now` is the date and time that gives `1-2` its year.
pub fn text_file_package(path: &str, bytes: &[u8], layout: &TextLayout, now: Option<f64>) -> Result<Vec<u8>, String> {
    let mut package = Vec::new();
    let (mut session, ..) = text_file_session(&sheet_name(path), bytes, layout, now)?;
    session.save_copy(&SavePolicy::default(), &mut package).map_err(|why| why.to_string())?;
    Ok(package)
}

/// What a field of a text file puts in its cell.
#[derive(Clone, Debug)]
pub(crate) enum FieldInput {
    Value(CellInput),
    /// A formula's text.
    Formula(String),
}

/// A field that is not empty, by its row and column from zero, with the number format it gives its cell.
#[derive(Clone, Debug)]
pub(crate) struct TextField {
    pub(crate) row: u32,
    pub(crate) column: u32,
    pub(crate) input: FieldInput,
    pub(crate) format: Option<String>,
}

/// The fields of a text file, and how many rows and columns it has.
#[derive(Clone, Debug)]
pub(crate) struct TextFields {
    pub(crate) rows: u32,
    pub(crate) columns: u32,
    pub(crate) fields: Vec<TextField>,
}

/// The fields of a text file, read as `text_file_package` reads them.
pub(crate) fn read_fields(bytes: &[u8], layout: &TextLayout, now: Option<f64>) -> Result<TextFields, String> {
    let (session, rows, columns) = text_file_session("Sheet1", bytes, layout, now)?;
    let host = session.host();
    let sheet = host.sheets()[0].id();
    let mut fields = Vec::new();
    for (at, input) in host.model().sheet_cells(sheet).into_iter().flatten() {
        let input = match input {
            CellInput::Formula(formula) => FieldInput::Formula(format!("={}", formula.text().to_string_lossy())),
            input => FieldInput::Value(input.clone()),
        };
        let format = host.number_format(at).filter(|format| !format.eq_ignore_ascii_case("General")).map(str::to_owned);
        fields.push(TextField { row: at.row() - 1, column: at.column() - 1, input, format });
    }
    Ok(TextFields { rows, columns, fields })
}

/// One row of a file of fixed widths: its columns, without the spaces around them.
fn cut(line: &str, starts: &[usize]) -> Vec<String> {
    let characters: Vec<char> = line.chars().collect();
    let ends = starts.iter().copied().chain([usize::MAX]);
    let mut from = 0;
    ends.map(|end| {
        let end = end.min(characters.len());
        let field: String = characters.get(from.min(end)..end).unwrap_or_default().iter().collect();
        from = end;
        field.trim().to_owned()
    }).collect()
}

/// A number with other separators, or with its minus sign behind it, as US English writes it; `None` for other texts.
fn in_us_english(field: &str, layout: &TextLayout) -> Option<String> {
    let minus = layout.trailing_minus && has_trailing_minus(field);
    if layout.separators.is_none() && !minus {
        return None;
    }
    number_text(field, layout.separators.unwrap_or(('.', ',')), minus, (".", ","))
}

/// `12-`.
pub(crate) fn has_trailing_minus(field: &str) -> bool {
    let text = field.trim();
    text.len() > 1 && text.ends_with('-') && !text.starts_with('-')
}

/// A number written with the decimal and the thousands separator `from`, and with its minus sign behind it when `minus`,
/// with the separators `to`; `None` for other texts.
pub(crate) fn number_text(field: &str, from: (char, char), minus: bool, to: (&str, &str)) -> Option<String> {
    let (decimal, thousands) = from;
    let text = field.trim();
    let text = if minus { text[..text.len() - 1].trim_end() } else { text };
    let number = text.chars().any(|c| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || c == decimal || c == thousands || "+-$%()eE ".contains(c));
    // Thousands are parted before the decimals, and a minus sign stands first or in the exponent.
    let parts = |c: char| text.find(c);
    let misplaced = matches!((parts(decimal), text.rfind(thousands)), (Some(point), Some(last)) if last > point)
        || text.char_indices().any(|(at, c)| c == '-' && at > 0 && !text[..at].ends_with(['e', 'E', '$', '(']));
    if !number || misplaced {
        return None;
    }
    let mut out = String::from(if minus { "-" } else { "" });
    for c in text.chars() {
        match c {
            c if c == decimal => out.push_str(to.0),
            c if c == thousands => out.push_str(to.1),
            c => out.push(c),
        }
    }
    Some(out)
}

/// A workbook of one sheet with the fields of the file, and how many rows and columns the file has.
fn text_file_session(name: &str, bytes: &[u8], layout: &TextLayout, now: Option<f64>) -> Result<(HostSession, u32, u32), String> {
    let mut rows = calc_func::text_file_rows(bytes, &layout.fields, layout.page)
        .ok_or("this build does not read the file's code page")?;
    if !layout.starts.is_empty() {
        rows = rows.iter().map(|fields| cut(fields.first().map_or("", |line| line.as_str()), &layout.starts)).collect();
    }
    let options = HostOptions {
        locale: Some(calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs)),
        ..HostOptions::default()
    };
    let package = calc_doc::blank_package_named(name);
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(package)),
        &OpenPolicy::default(),
        options,
    )
    .map_err(|why| format!("{why:?}"))?;
    session.set_clock(now);
    let sheet = session.host().sheets()[0].id();
    // A field that looks like a formula and is none that Excel accepts stays the text it is. Only the workbook
    // itself can say so, and one bad field refuses a whole edit, so formulas go in after the values.
    let (mut values, mut formulas) = (Vec::new(), Vec::new());
    let mut entries = Vec::new();
    let (mut height, mut width) = (0, 0);
    for (row, fields) in rows.iter().skip(layout.start_row.max(1) - 1).enumerate() {
        let kept = fields.iter().enumerate().filter(|(at, _)| !layout.skipped_columns.contains(&(at + 1)));
        height = row + 1;
        width = width.max(kept.clone().count());
        for (column, (source, field)) in kept.enumerate().filter(|(_, (_, field))| !field.is_empty()) {
            let at = u32::try_from(row).ok().zip(u32::try_from(column).ok())
                .and_then(|(row, column)| CellKey::new(sheet, row.checked_add(1)?, column.checked_add(1)?).ok())
                .ok_or("The file has more rows or columns than a worksheet")?;
            entries.push((at, source + 1, field));
        }
    }
    // The cells of a text column have the text format, and take what they are given as text.
    let texts: Vec<_> = entries.iter().filter(|(_, source, _)| layout.text_columns.contains(source))
        .map(|(at, ..)| GridArea::cell(*at)).collect();
    if !texts.is_empty() {
        let patch = FormatPatch { number_format: Some("@".into()), ..Default::default() };
        let receipt = session.execute(SessionCommand::Command(WorkbookCommand::FormatCells { areas: texts, patch }));
        if let Some(error) = receipt.error {
            return Err(format!("{error:?}"));
        }
    }
    for (at, source, field) in entries {
        // An apostrophe is part of the text; one more keeps it.
        let quoted = format!("'{field}");
        let dated = layout.date_columns.iter().find(|(column, _)| *column == source)
            .and_then(|(_, order)| in_month_order(field, *order));
        let number = if layout.text_columns.contains(&source) { None } else { in_us_english(field, layout) };
        let field = dated.as_deref().or(number.as_deref()).unwrap_or(field);
        let typed = session.prepare_text_field(at, if field.starts_with('\'') { &quoted } else { field })
            .or_else(|_| session.prepare_text_field(at, &quoted)).map_err(|why| why.to_string())?;
        let formula = typed.edits.iter()
            .any(|edit| matches!(edit, CellEdit::Set { input: CellInput::Formula(_), .. }));
        if formula { formulas.push((at, quoted, typed)) } else { values.push(typed) }
    }
    enter(&mut session, &values)?;
    let all: Vec<_> = formulas.iter().map(|(.., typed)| typed.clone()).collect();
    if enter(&mut session, &all).is_err() {
        for (at, quoted, typed) in formulas {
            if enter(&mut session, &[typed]).is_err() {
                let text = session.prepare_text_field(at, &quoted).map_err(|why| why.to_string())?;
                enter(&mut session, &[text])?;
            }
        }
    }
    Ok((session, height as u32, width as u32))
}

/// A date with its parts in `order` as US English writes it; None where the text is not three numbers.
fn in_month_order(field: &str, order: [char; 3]) -> Option<String> {
    let field = field.trim();
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let parts: Vec<&str> = if digits(field) && field.len() == 8 {
        // Without separators the year has four digits.
        let mut rest = field;
        order.iter().map(|part| {
            let (taken, left) = rest.split_at(if *part == 'Y' { 4 } else { 2 });
            rest = left;
            taken
        }).collect()
    } else {
        field.split(['/', '-', '.', ' ']).collect()
    };
    if parts.len() != 3 || !parts.iter().all(|part| digits(part)) {
        return None;
    }
    let part = |name: char| order.iter().position(|part| *part == name).map(|at| parts[at]);
    Some(format!("{}/{}/{}", part('M')?, part('D')?, part('Y')?))
}

/// Put the fields in their cells, with the formats they give them.
fn enter(session: &mut HostSession, fields: &[TypedEntry]) -> Result<(), String> {
    if fields.is_empty() {
        return Ok(());
    }
    let formats = session.prepare_entry_formats(fields).map_err(|why| why.to_string())?;
    let edits = fields.iter().flat_map(|field| field.edits.clone()).chain(formats).collect();
    let receipt = session.dispatch(SkinIntent::Edit { edits });
    if receipt.accepted() { Ok(()) } else { Err(format!("{:?}", receipt.error)) }
}

/// The file's name without its extension, as far as a sheet can be named so.
pub(crate) fn sheet_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem: String = stem.chars().filter(|c| !":\\/?*[]".contains(*c)).take(31).collect();
    let stem = stem.trim_matches('\'');
    if stem.is_empty() { "Sheet1".into() } else { stem.into() }
}
