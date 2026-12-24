//! Workbooks as text files: a comma- or tab-delimited file opened as a workbook of one sheet, and a sheet
//! written as one (dc-nqe35). Microsoft documents what a text file keeps: "the text and values as they are
//! displayed in cells of the active worksheet", rows end in a carriage return, and a comma-delimited field
//! that holds a comma is quoted, with its quotes doubled.

use crate::{
    CellEdit, CellInput, HostOptions, HostSession, HostState, MemorySource, OpenPolicy, SavePolicy, SkinIntent, TypedEntry,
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

/// The text file of `sheet`: what its cells show, from A1 to the last cell in use.
pub fn write_text_file(host: &HostState, sheet: SheetId, format: TextFormat) -> Result<Vec<u8>, String> {
    let delimiter = format.delimiter();
    let mut text = String::new();
    if let Some(used) = host.used_area(sheet) {
        let (rows, columns) = (used.last().row(), used.last().column());
        for row in 1..=rows {
            let cells = (1..=columns).map(|column| CellKey::new(sheet, row, column)).collect::<Result<Vec<_>, _>>()
                .map_err(|why| why.to_string())?;
            let page = crate::project(host, &crate::ProjectionRequest { cells }).map_err(|why| format!("{why:?}"))?;
            for (column, cell) in page.cells().iter().enumerate() {
                if column > 0 {
                    text.push(delimiter);
                }
                let shown = crate::shown_text(host, cell);
                if shown.contains([delimiter, '"', '\n', '\r']) {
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
    /// The columns, from 1, left out.
    pub skipped_columns: Vec<usize>,
}

impl From<TextFormat> for TextLayout {
    fn from(format: TextFormat) -> Self {
        let fields =
            calc_func::TextFields { delimiters: vec![format.delimiter()], consecutive: false, qualifier: Some('"') };
        Self { fields, page: None, start_row: 1, text_columns: Vec::new(), skipped_columns: Vec::new() }
    }
}

/// The workbook package that the text file `path` opens as: one sheet named after the file, each field read as an
/// entry in US English, which is how a macro's `Workbooks.Open` and `OpenText` read one.
pub fn text_file_package(path: &str, bytes: &[u8], layout: &TextLayout) -> Result<Vec<u8>, String> {
    let rows = calc_func::text_file_rows(bytes, &layout.fields, layout.page)
        .ok_or("this build does not read the file's code page")?;
    let options = HostOptions {
        locale: Some(calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs)),
        ..HostOptions::default()
    };
    let package = calc_doc::blank_package_named(&sheet_name(path));
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(package)),
        &OpenPolicy::default(),
        options,
    )
    .map_err(|why| format!("{why:?}"))?;
    let sheet = session.host().sheets()[0].id();
    // A field that looks like a formula and is none that Excel accepts stays the text it is. Only the workbook
    // itself can say so, and one bad field refuses a whole edit, so formulas go in after the values.
    let (mut values, mut formulas) = (Vec::new(), Vec::new());
    for (row, fields) in rows.iter().skip(layout.start_row.max(1) - 1).enumerate() {
        let kept = fields.iter().enumerate().filter(|(at, _)| !layout.skipped_columns.contains(&(at + 1)));
        for (column, (source, field)) in kept.enumerate().filter(|(_, (_, field))| !field.is_empty()) {
            let at = u32::try_from(row).ok().zip(u32::try_from(column).ok())
                .and_then(|(row, column)| CellKey::new(sheet, row.checked_add(1)?, column.checked_add(1)?).ok())
                .ok_or("The file has more rows or columns than a worksheet")?;
            // An apostrophe is part of the text; one more keeps it.
            let quoted = format!("'{field}");
            let text = field.starts_with('\'') || layout.text_columns.contains(&(source + 1));
            let typed = session.prepare_text_field(at, if text { &quoted } else { field })
                .or_else(|_| session.prepare_text_field(at, &quoted)).map_err(|why| why.to_string())?;
            let formula = typed.edits.iter()
                .any(|edit| matches!(edit, CellEdit::Set { input: CellInput::Formula(_), .. }));
            if formula { formulas.push((at, quoted, typed)) } else { values.push(typed) }
        }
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
    let mut package = Vec::new();
    session.save_copy(&SavePolicy::default(), &mut package).map_err(|why| why.to_string())?;
    Ok(package)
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
fn sheet_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem: String = stem.chars().filter(|c| !":\\/?*[]".contains(*c)).take(31).collect();
    let stem = stem.trim_matches('\'');
    if stem.is_empty() { "Sheet1".into() } else { stem.into() }
}
