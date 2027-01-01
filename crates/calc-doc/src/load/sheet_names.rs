//! Where a package names a sheet in content that neither the model nor the writer changes (dc-1nbp.17, dc-971p).
//!
//! A rename or removal of a sheet rewrites the cells' formulas, defined names, tables, rules and chart series. What
//! other parts say, such as a control's linked cell, is kept as it was read. The edit is refused only where such content
//! names the sheet itself. A hyperlink is no such content: Excel leaves its target too (16.0.20729.20116, 26 Dec 2026, a
//! cell's link to `Data!B2` and `=HYPERLINK("#Data!B2")` after Data was renamed and after it was deleted).
use std::collections::BTreeSet;

use super::LoadedSheet;
use crate::opc::{Package, TargetMode};
use crate::xml::{XmlEvent, XmlPart};

/// Relationships whose parts hold no reference to a sheet, or hold references the edit rewrites.
const FOLLOWED: [&str; 24] = [
    "calcChain", "chart", "chartColorStyle", "chartStyle", "chartsheet", "comments", "dialogsheet", "externalLink",
    "image", "person", "pivotCacheRecords", "powerPivotData", "printerSettings", "rdRichValue", "sharedStrings",
    "sheetMetadata", "styles", "table", "theme", "threadedComment", "vbaProject", "volatileDependencies", "worksheet",
    "xlMacrosheet",
];

/// The elements of a worksheet whose references the edit rewrites, or that hold none.
const REWRITTEN: [&str; 30] = [
    "autoFilter", "brk", "colBreaks", "cols", "conditionalFormatting", "dataValidations", "dimension", "drawing",
    "drawingHF", "headerFooter", "ignoredErrors", "legacyDrawing", "legacyDrawingHF", "mergeCells", "pageMargins",
    "pageSetup", "phoneticPr", "picture", "printOptions", "protectedRanges", "rowBreaks", "sheetCalcPr", "sheetData",
    "sheetFormatPr", "sheetPr", "sheetProtection", "sheetViews", "sortState", "tableParts", "worksheet",
];

/// Whether `text`, a formula or a target, names one of the sheets `names` in a reference.
pub fn names_a_sheet(text: &str, names: &[String]) -> bool {
    let text = text.to_lowercase();
    names.iter().any(|name| {
        let name = name.to_lowercase();
        let quoted = name.replace('\'', "''");
        !name.is_empty() && (named(&text, &name) || quoted != name && named(&text, &quoted))
    })
}

fn named(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + name.len()..]);
        if before.chars().next_back().is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.')) {
            return false;
        }
        // `Sheet1!A1`, `'Sheet 1'!A1`, `Sheet1:Sheet3!A1`, and the attribute of a pivot table's source.
        after.starts_with(['!', '\''])
            || after.strip_prefix(':').is_some_and(starts_a_span)
            || after.starts_with(['"'])
                && before.strip_suffix('"').is_some_and(|before| before.trim_end().ends_with("sheet="))
    })
}

/// Whether `after`, what follows the colon after a sheet's name, goes on as `Sheet3!A1` or `Sheet 3'!A1`: the `c:` of
/// a file's path and an XML prefix are no sheets.
fn starts_a_span(after: &str) -> bool {
    after
        .split_once('!')
        .is_some_and(|(last, _)| !last.is_empty() && !last.contains(['\\', '/', '"', '<', '>', '=', '(', ',', ':']))
}

/// The characters XML and a relationship's target hide: entities and percent signs.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(end, _)| end) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let character = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| entity.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match character {
            Some(character) => out.push(character),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn without_percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let digits = (bytes[at] == b'%').then(|| text.get(at + 1..at + 3)).flatten();
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn bytes_name(part: &str, bytes: &[u8], names: &[String]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    if [".xml", ".vml", ".rels"].iter().any(|end| part.to_ascii_lowercase().ends_with(end)) {
        return names_a_sheet(&plain(&text), names);
    }
    // A control's or an object's record, whose texts are of one or two bytes a character.
    let wide = |from: usize| {
        let units: Vec<u16> =
            bytes[from.min(bytes.len())..].chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    names_a_sheet(&text, names) || names_a_sheet(&wide(0), names) || names_a_sheet(&wide(1), names)
}

/// The top elements of `xml` that `kept` accepts name one of `names`: the element's name.
fn element_naming(
    xml: &XmlPart, names: &[String], followed: &BTreeSet<String>, controls_follow: bool, kept: impl Fn(&str) -> bool,
) -> Result<Option<String>, ()> {
    let mut reader = xml.reader();
    if !matches!(reader.next_event(), Ok(Some(XmlEvent::Start(_)))) {
        return Err(());
    }
    loop {
        match reader.next_event().map_err(|_| ())? {
            Some(XmlEvent::Start(element)) => {
                let start = reader.span().0;
                let end = reader.skip_element().map_err(|_| ())?;
                let named = || {
                    let text = String::from_utf8_lossy(&xml.bytes()[start..end]);
                    names_a_sheet(&plain(&text), names)
                        && match element.name.local.as_str() {
                            "extLst" => names_a_sheet(&plain(&without_rules(&text, followed)), names),
                            // `AlternateContent` holds the sheet's `controls` in the files of Excel 2010 and later.
                            "controls" | "AlternateContent" if controls_follow => {
                                names_a_sheet(&plain(&without_control_cells(&text)), names)
                            }
                            _ => true,
                        }
                };
                if kept(&element.name.local) && named() {
                    return Ok(Some(element.name.local.as_str().to_owned()));
                }
            }
            Some(_) => {}
            None => return Ok(None),
        }
    }
}

/// The records' description without the element that says where they come from.
fn without_source(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    match text.split_once("worksheetSource") {
        Some((before, after)) => {
            let after = after.split_once('>').map_or("", |(_, after)| after);
            format!("{before}>{after}").into_bytes()
        }
        None => bytes.to_vec(),
    }
}

/// Excel 2010's lists of conditional formats and of data validation in a worksheet's extensions.
const RULE_LISTS: [&str; 2] = ["78C0D931-6437-407D-A8EE-F0AAD7539E65", "CCE6A557-97BC-4B89-ADB6-D9C93CAAB3DF"];

/// The worksheet's extensions without the formulas of the rules that the model holds, which are `followed`.
fn without_rules(text: &str, followed: &BTreeSet<String>) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, extension) in text.split("<ext ").enumerate() {
        if at > 0 {
            out.push_str("<ext ");
        }
        let start = extension.split('>').next().unwrap_or_default().to_ascii_uppercase();
        if !RULE_LISTS.iter().any(|list| start.contains(list)) {
            out.push_str(extension);
            continue;
        }
        let mut rest = extension;
        while let Some((before, after)) = rest.split_once(":f>") {
            let (formula, end) = after.split_once("</").unwrap_or((after, ""));
            out.push_str(before);
            out.push_str(":f>");
            if !followed.contains(plain(formula).trim()) {
                out.push_str(formula);
            }
            out.push('<');
            // The end tag, so that the next formula starts behind it.
            rest = end.split_once('>').map_or("", |(_, after)| after);
        }
        out.push_str(rest);
    }
    out
}

/// The drawing without the references of shapes that show the text of a cell.
fn without_text_links(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let mut parts = text.split(" textlink=\"");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str(part.split_once('"').map_or("", |(_, after)| after));
    }
    out.into_bytes()
}

/// A worksheet's `controls`, a control's part or a legacy drawing without the linked cells and lists of controls.
fn without_control_cells(text: &str) -> String {
    let mut text = text.to_owned();
    for (start, end) in [
        (" linkedCell=\"", "\""), (" listFillRange=\"", "\""), (" fmlaLink=\"", "\""), (" fmlaRange=\"", "\""),
        ("<x:FmlaLink>", "<"), ("<x:FmlaRange>", "<"),
    ] {
        let mut parts = text.split(start);
        let mut out = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            out.push_str(start);
            out.push_str(part.find(end).map_or("", |at| &part[at..]));
        }
        text = out;
    }
    text
}

/// What names one of `names` in the parts that `source` relates to, in words.
fn related(
    package: &Package,
    source: &str,
    names: &[String],
    charts_unread: bool,
    controls_follow: bool,
    seen: &mut BTreeSet<String>,
) -> Option<&'static str> {
    let rels = package.relationships_of(Some(source))?;
    for relationship in rels.items() {
        let kind = relationship.kind.rsplit('/').next().unwrap_or("");
        let what = match kind {
            "drawing" | "vmlDrawing" | "chartUserShapes" => "a drawing or a control",
            "control" | "ctrlProp" | "activeXControlBinary" => "a control",
            "oleObject" | "package" => "an embedded object",
            "pivotTable" | "pivotCacheDefinition" => "a PivotTable",
            "slicer" | "slicerCache" | "timeline" | "timelineCache" => "a slicer or a timeline",
            "queryTable" | "connections" => "a data connection",
            "chart" | "chartEx" => "a chart",
            _ => "a part of the file",
        };
        if relationship.mode == TargetMode::External || relationship.target.starts_with('#') {
            if kind != "hyperlink" && names_a_sheet(&without_percent(&plain(&relationship.target)), names) {
                return Some(what);
            }
            continue;
        }
        let Some(part) = relationship.resolved.as_deref() else {
            continue;
        };
        if matches!(kind, "worksheet" | "chartsheet" | "dialogsheet" | "xlMacrosheet") || !seen.insert(part.to_owned()) {
            continue;
        }
        if !FOLLOWED.contains(&kind) || kind == "chart" && charts_unread {
            match package.read_part(part) {
                // The source of a PivotTable's records follows the sheet, or is a sheet of another file.
                Ok(bytes) if kind == "pivotCacheDefinition" && !bytes_name(part, &without_source(&bytes), names) => {}
                // The cell whose text a shape shows follows the sheet.
                Ok(bytes) if kind == "drawing" && !bytes_name(part, &without_text_links(&bytes), names) => {}
                // The cells of controls that were all read follow the sheet.
                Ok(bytes) if controls_follow && matches!(kind, "vmlDrawing" | "ctrlProp")
                    && !bytes_name(part, without_control_cells(&String::from_utf8_lossy(&bytes)).as_bytes(), names) => {}
                Ok(bytes) if !bytes_name(part, &bytes, names) => {}
                _ => return Some(what),
            }
        }
        if let Some(found) = related(package, part, names, charts_unread, controls_follow, seen) {
            return Some(found);
        }
    }
    None
}

/// What on `sheet` names one of the sheets `names` and would keep the old name, in words.
///
/// `unread_formulas` is whether the sheet has formulas that the model doesn't hold.
/// `followed` are the formulas of the sheet's rules that the model holds, which a save writes anew, also in the
/// extension list. `controls_follow` is whether every control of the sheet was read, so that a save writes its cells
/// anew.
pub(crate) fn on_sheet(
    package: &Package, sheet: &LoadedSheet, unread_formulas: bool, followed: &BTreeSet<String>, controls_follow: bool, names: &[String],
) -> Option<&'static str> {
    naming(package, sheet, unread_formulas, followed, controls_follow, names, false)
}

/// [`on_sheet`] for a move of cells on one of `names`, without extension lists and charts.
pub(crate) fn to_cells(package: &Package, sheet: &LoadedSheet, unread_formulas: bool, names: &[String]) -> Option<&'static str> {
    naming(package, sheet, unread_formulas, &BTreeSet::new(), false, names, true)
}

fn naming(
    package: &Package, sheet: &LoadedSheet, unread_formulas: bool, followed: &BTreeSet<String>, controls_follow: bool, names: &[String], cells: bool,
) -> Option<&'static str> {
    let part = sheet.part().name();
    let unread_rules = sheet.conditional_formats().iter().any(|block| block.unread_container);
    let Ok(xml) = package.read_xml(part) else {
        return Some("a part of the file");
    };
    let kept = |name: &str| match name {
        "conditionalFormatting" => unread_rules,
        "sheetData" => unread_formulas,
        "hyperlinks" => false,
        "extLst" if cells => false,
        name => !REWRITTEN.contains(&name),
    };
    match element_naming(&xml, names, followed, controls_follow, kept) {
        Ok(None) => {}
        Ok(Some(element)) => {
            return Some(match element.as_str() {
                "conditionalFormatting" | "extLst" => "a rule or a sparkline",
                "sheetData" => "a formula DNA Calc can't read",
                "controls" | "oleObjects" => "a control",
                "dataConsolidate" => "a consolidation",
                _ => "a part of the file",
            });
        }
        Err(()) => return Some("a part of the file"),
    }
    related(package, part, names, !cells && sheet.charts().unread != 0, controls_follow, &mut BTreeSet::new())
}

/// What outside the sheets names one of the sheets `names` and would keep the old name, in words.
pub(crate) fn in_workbook(package: &Package, workbook: &str, names: &[String]) -> Option<&'static str> {
    let Ok(xml) = package.read_xml(workbook) else {
        return Some("a part of the file");
    };
    if let Some(what) = crate::xlsb::unread_part(package, |kind| kind.contains("pivotCache") || kind.contains("slicerCache")) {
        return Some(what);
    }
    match element_naming(&xml, names, &BTreeSet::new(), false, |name| !matches!(name, "sheets" | "definedNames")) {
        Ok(None) => related(package, workbook, names, false, false, &mut BTreeSet::new()),
        _ => Some("a setting of the workbook"),
    }
}

#[cfg(test)]
mod tests {
    use super::{names_a_sheet, without_rules};

    #[test]
    fn a_rule_that_the_model_holds_follows_in_the_extension_list_and_a_sparkline_does_not() {
        let list = |uri: &str, formula: &str| format!(r#"<ext uri="{uri}" xmlns:x14="u"><x14:a><xm:f>{formula}</xm:f><xm:sqref>A1</xm:sqref></x14:a></ext>"#);
        let followed = ["'My list'!$A$1:$A$3".to_owned(), "A1>\"&\"&Data!B1".to_owned()].into();
        let left = |text: &str| names_a_sheet(&super::plain(&without_rules(text, &followed)), &["Data".to_owned(), "My list".to_owned()]);
        assert!(!left(&list("{CCE6A557-97BC-4B89-ADB6-D9C93CAAB3DF}", "'My list'!$A$1:$A$3")));
        assert!(!left(&list("{78C0D931-6437-407d-A8EE-F0AAD7539E65}", "A1&gt;&quot;&amp;&quot;&amp;Data!B1")));
        assert!(left(&list("{78C0D931-6437-407d-A8EE-F0AAD7539E65}", "Data!B2")));
        assert!(left(&list("{05C60535-1F16-4fd2-B633-F4F36F0B64E0}", "'My list'!$A$1:$A$3")));
    }

    #[test]
    fn a_drive_and_a_prefix_are_no_sheets() {
        let names = |name: &str, text: &str| names_a_sheet(text, &[name.to_owned()]);
        assert!(names("C", "SUM(C:D!A1)") && names("C", "'C:D 2'!A1") && names("D", "C:D!A1") && names("C", "'C'!A1"));
        assert!(!names("C", r#"<absPath url="C:\Work\Wow!\book"/>"#));
        assert!(!names("x", r#"<x:Anchor macro="[0]!Go"/>"#));
    }
}
