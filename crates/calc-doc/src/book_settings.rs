//! Settings of a workbook and of its sheets that no cell depends on and that only macros and add-ins change (dc-3zb90):
//! attributes of `workbookPr`, the advice to open the file read-only, and the custom properties of a sheet, which
//! `Worksheet.CustomProperties` keeps.
use std::collections::{BTreeMap, BTreeSet};

use calc_doc_model::value::SheetId;

use crate::load::MAIN_NAMESPACE;
use crate::opc::{Package, TargetMode};
use crate::xml::XmlEvent;

/// The end of the relationship type between a sheet and the part with the value of one of its custom properties.
const CUSTOM_PROPERTY: &str = "/customProperty";

/// The password that opens a workbook. It stays out of any debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct BookPassword(pub String);

impl std::fmt::Debug for BookPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BookPassword")
    }
}

/// What a macro set since the file was opened, or what the file says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookSettings {
    /// Attributes of `workbookPr` (ECMA-376 18.2.28) by their names; `None` stands for the default, which is not written.
    pub attributes: BTreeMap<&'static str, Option<String>>,
    /// `fileSharing readOnlyRecommended`.
    pub read_only_recommended: Option<bool>,
    /// The password that opens the file: `None` leaves the file's own, an empty one leaves the workbook unencrypted.
    pub password: Option<BookPassword>,
    /// The custom properties of the sheets, each a name and a text, in their order.
    pub sheets: BTreeMap<SheetId, Vec<(String, String)>>,
    /// The names of the sheets' modules in the VBA project, where they changed. The workbook's is the attribute `codeName`.
    pub code_names: BTreeMap<SheetId, String>,
    /// The other workbooks, by the numbers formulas give them, whose links were broken. A save leaves out each one that
    /// no formula names any more, and numbers the others anew.
    pub broken_links: BTreeSet<u32>,
    /// The connections and query tables; `None` leaves the file's own.
    pub queries: Option<crate::Queries>,
    /// The custom views; `None` leaves the file's own.
    pub custom_views: Option<Vec<crate::CustomView>>,
}

/// The places in the formula `text` that name another workbook, `[2]` of `[2]Sheet1!A1`: the digits' range, and the number.
/// Text in quotes and the columns of a table (`Table1[2]`) are not among them.
pub(crate) fn book_numbers(text: &str) -> Vec<(std::ops::Range<usize>, u32)> {
    let mut found = Vec::new();
    let (mut quoted, mut before) = (false, None);
    let mut at = 0;
    while let Some(next) = text[at..].chars().next() {
        // A part's bytes may write the quote as an entity.
        let mark = if text[at..].starts_with("&quot;") { 6 } else { usize::from(next == '"') };
        if mark > 0 {
            quoted = !quoted;
            (at, before) = (at + mark, Some('"'));
            continue;
        }
        if next == '[' && !quoted && let Some(length) = brackets(&text[at..]) {
            // After a name they hold the columns of a table, and so does what stands in other brackets.
            let of_table = before.is_some_and(|own: char| own.is_alphanumeric() || matches!(own, '_' | '.' | ']'));
            let inside = at + 1..at + length - 1;
            let digits = &text[inside.clone()];
            if !of_table && digits.bytes().all(|own| own.is_ascii_digit()) && let Ok(number) = digits.parse() {
                found.push((inside, number));
            }
            (at, before) = (at + length, Some(']'));
            continue;
        }
        before = Some(next);
        at += next.len_utf8();
    }
    found
}

/// The length of the brackets that `text` starts with, with those inside them: `[[#This Row],[2026]]`. An apostrophe before a
/// bracket makes it a part of the column's name. `None` where they don't end.
fn brackets(text: &str) -> Option<usize> {
    let (mut open, mut escaped) = (0, false);
    let mut at = 0;
    while let Some(next) = text[at..].chars().next() {
        // A part's bytes may write the apostrophe as an entity.
        let mark = if text[at..].starts_with("&apos;") { 6 } else { usize::from(next == '\'') };
        if mark > 0 {
            escaped = !escaped;
            at += mark;
            continue;
        }
        match next {
            '[' if !escaped => open += 1,
            ']' if !escaped => open -= 1,
            _ => {}
        }
        escaped = false;
        at += next.len_utf8();
        if open == 0 {
            return Some(at);
        }
    }
    None
}

/// Whether the formula `text` names the other workbook with that number.
pub fn names_book(text: &str, number: u32) -> bool {
    book_numbers(text).iter().any(|(_, own)| *own == number)
}

/// The custom properties of the sheet in `part`: a name in the sheet, and its value as UTF-16 text in a part of its own.
pub(crate) fn custom_properties(package: &Package, part: &str) -> Result<Vec<(String, String)>, crate::PartReadError> {
    let mut found = Vec::new();
    let links = package.relationships_of(Some(part));
    // Most sheets have none, and need no second reading.
    if !links.iter().flat_map(|links| links.items()).any(|link| link.kind.ends_with(CUSTOM_PROPERTY)) {
        return Ok(found);
    }
    let xml = package.read_xml(part)?;
    let mut reader = xml.reader();
    while let Ok(Some(event)) = reader.next_event() {
        let XmlEvent::Start(element) = event else { continue };
        if !element.name.is(MAIN_NAMESPACE, "customPr") {
            continue;
        }
        let id = element.attributes.iter().find(|own| own.name.local == "id").map(|own| own.value.as_str());
        let target = links.iter().flat_map(|links| links.items())
            .find(|link| Some(link.id.as_str()) == id && link.mode == TargetMode::Internal)
            .and_then(|link| link.resolved.clone());
        let bytes = target.map_or_else(|| Ok(Vec::new()), |name| package.read_part(&name))?;
        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        let value = String::from_utf16_lossy(&units).trim_end_matches('\0').to_owned();
        found.push((element.attribute("name").unwrap_or_default().to_owned(), value));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_is_found_outside_quotes_and_tables() {
        assert!(names_book("SUM([2]Sheet1!A1,'[12]My sheet'!B2)", 12));
        assert!(names_book("[1]!Rate*2", 1));
        assert!(!names_book("Table1[2]+T[[2]]&\"[2]Sheet1!A1\"&&quot;[2]&quot;", 2));
        assert!(!names_book("[21]Sheet1!A1", 2));
        // The columns of a table in a longer reference, and one with an escaped bracket in its name.
        for text in ["T[[#This Row],[2]]*3", "T[[1]:[2]]", "T[[#Headers],[#Data],[2]]", "T[ [2] ]", "T[[a']],[2]]", "T[[a&apos;]],[2]]", "T[[a'']:[2]]"] {
            assert!(!names_book(text, 2), "{text}");
            assert!(names_book(&format!("{text}+[2]Sheet1!A1"), 2), "{text}");
        }
        assert!(names_book("[rates.xlsx]Sheet1!A1+[2]Sheet1!A1", 2));
    }
}
