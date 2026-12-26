//! The looks of parts of a cell's text (`<r>` in a string item): read from the shared strings
//! part and from the cell records a workbook keeps, and written as a record of their own.

use crate::load::strings::decode;
use crate::load::styles::font_child;
use crate::load::{Events, LoadError, MAIN_NAMESPACE};
use crate::save::text::{attribute_value, needs_preserve, xstring};
use crate::xml::{XmlEvent, XmlLimits, XmlPart};
use calc_doc_model::value::CellKey;
use calc_doc_model::{Definitions, Font, RichText, StyleColor, TextRun};
use std::collections::BTreeMap;

/// The items of a shared strings part that are more than one plain `<t>`, by their index.
pub(crate) fn shared(xml: &XmlPart) -> Result<BTreeMap<u32, RichText>, LoadError> {
    let mut events = Events::new(xml);
    events.root(MAIN_NAMESPACE, "sst", "the document element is not a SpreadsheetML sst")?;
    let mut found = BTreeMap::new();
    let mut index = 0u32;
    while let Some(event) = events.next()? {
        let XmlEvent::Start(element) = event else { continue };
        if element.name.is(MAIN_NAMESPACE, "si") {
            let (rich, plain) = item(&mut events)?;
            if !plain {
                found.insert(index, rich);
            }
            index += 1;
        } else {
            events.skip()?;
        }
    }
    Ok(found)
}

/// Reads one `<si>` or `<is>` whose start tag was just read, and whether it is one `<t>` and
/// nothing else.
fn item(events: &mut Events<'_>) -> Result<(RichText, bool), LoadError> {
    let mut rich = RichText::default();
    let (mut at, mut texts, mut other) = (0u32, 0, false);
    loop {
        match events.next()? {
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "t") => {
                if texts > 0 || !rich.runs.is_empty() {
                    rich.runs.push(TextRun { start: at, font: None });
                }
                texts += 1;
                at += decode(&events.text()?).len() as u32;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "r") => {
                other = true;
                if rich.runs.is_empty() && at > 0 {
                    rich.runs.push(TextRun { start: 0, font: None });
                }
                let (font, length) = run(events)?;
                rich.runs.push(TextRun { start: at, font });
                at += length;
            }
            Some(XmlEvent::Start(element)) => {
                other = true;
                rich.phonetic |= element.name.is(MAIN_NAMESPACE, "rPh");
                events.skip()?;
            }
            Some(XmlEvent::Text(_)) => {}
            Some(XmlEvent::End(_)) => return Ok((rich, texts == 1 && !other)),
            None => return Err(events.invalid("the part ends inside a string item")),
        }
    }
}

/// One `<r>`: its font and the length of its text.
fn run(events: &mut Events<'_>) -> Result<(Option<Font>, u32), LoadError> {
    let (mut font, mut length) = (None, 0);
    loop {
        match events.next()? {
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "t") => {
                length += decode(&events.text()?).len() as u32;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "rPr") => {
                let mut own = Font::default();
                loop {
                    match events.next()? {
                        Some(XmlEvent::Start(property)) => {
                            font_child(&mut own, &property);
                            events.skip()?;
                        }
                        Some(XmlEvent::Text(_)) => {}
                        Some(XmlEvent::End(_)) => break,
                        None => return Err(events.invalid("the part ends inside a run")),
                    }
                }
                font = Some(own);
            }
            Some(XmlEvent::Start(_)) => events.skip()?,
            Some(XmlEvent::Text(_)) => {}
            Some(XmlEvent::End(_)) => return Ok((font, length)),
            None => return Err(events.invalid("the part ends inside a run")),
        }
    }
}

/// The looks of parts of the text in the cell `at`, or `None` when its text has one look.
pub fn rich_text(definitions: &Definitions, at: CellKey) -> Option<RichText> {
    let record = definitions.text_sources().get(&at)?;
    let xml = XmlPart::new("text-cell.xml".into(), record.to_vec(), XmlLimits::default());
    let mut events = Events::new(&xml);
    let cell = events.root(MAIN_NAMESPACE, "c", "not a cell").ok()?;
    let shared = cell.attribute("t") == Some("s");
    loop {
        match events.next().ok()?? {
            XmlEvent::Start(element) if shared && element.name.is(MAIN_NAMESPACE, "v") => {
                let index = events.text().ok()?.trim().parse().ok()?;
                return definitions.rich_strings().get(&index).cloned();
            }
            XmlEvent::Start(element) if !shared && element.name.is(MAIN_NAMESPACE, "is") => {
                return Some(item(&mut events).ok()?.0);
            }
            XmlEvent::Start(_) => events.skip().ok()?,
            XmlEvent::Text(_) => {}
            XmlEvent::End(_) => return None,
        }
    }
}

/// The record of a cell whose `text` has these looks, for `Definitions::with_text_sources`.
pub fn rich_record(text: &[u16], runs: &[TextRun]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"<c xmlns=\"");
    out.extend_from_slice(MAIN_NAMESPACE.as_bytes());
    out.extend_from_slice(b"\" t=\"inlineStr\"><is>");
    for (index, run) in runs.iter().enumerate() {
        let end = runs.get(index + 1).map_or(text.len(), |next| next.start as usize).min(text.len());
        let units = &text[(run.start as usize).min(end)..end];
        if units.is_empty() {
            continue;
        }
        out.extend_from_slice(b"<r>");
        if let Some(font) = &run.font {
            properties(font, &mut out);
        }
        out.extend_from_slice(if needs_preserve(units) { b"<t xml:space=\"preserve\">" } else { b"<t>" });
        xstring(units, &mut out);
        out.extend_from_slice(b"</t></r>");
    }
    out.extend_from_slice(b"</is></c>");
    out
}

/// A run's `<rPr>`, its elements in the order Excel writes them.
fn properties(font: &Font, out: &mut Vec<u8>) {
    let value = |name: &str, value: &str, out: &mut Vec<u8>| {
        out.extend_from_slice(format!("<{name} val=").as_bytes());
        attribute_value(value, out);
        out.extend_from_slice(b"/>");
    };
    out.extend_from_slice(b"<rPr>");
    for (name, on) in [
        ("b", font.bold),
        ("i", font.italic),
        ("strike", font.strike),
        ("outline", font.outline),
        ("shadow", font.shadow),
    ] {
        if on {
            out.extend_from_slice(format!("<{name}/>").as_bytes());
        }
    }
    for (name, given) in [("u", &font.underline), ("vertAlign", &font.vert_align), ("sz", &font.size)] {
        if let Some(given) = given {
            value(name, given, out);
        }
    }
    if let Some(StyleColor { rgb, indexed, theme, tint, auto }) = &font.color {
        out.extend_from_slice(b"<color");
        for (name, given) in [("rgb", rgb), ("indexed", indexed), ("theme", theme), ("tint", tint)] {
            if let Some(given) = given {
                out.extend_from_slice(format!(" {name}=").as_bytes());
                attribute_value(given, out);
            }
        }
        out.extend_from_slice(if *auto { b" auto=\"1\"/>" } else { b"/>" });
    }
    for (name, given) in [("rFont", &font.name), ("family", &font.family), ("scheme", &font.scheme)] {
        if let Some(given) = given {
            value(name, given, out);
        }
    }
    out.extend_from_slice(b"</rPr>");
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_doc_model::value::SheetId;

    fn read(record: Vec<u8>, shared: BTreeMap<u32, RichText>) -> Option<RichText> {
        let at = CellKey::new(SheetId::from_parts(1, 1), 1, 1).unwrap();
        let definitions = Definitions::default()
            .with_text_sources(BTreeMap::from([(at, record.into())]))
            .with_rich_strings(shared);
        rich_text(&definitions, at)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_record_reads_back_as_it_was_written() {
        let text: Vec<u16> = "Red & \u{1F600}\n blue ".encode_utf16().collect();
        let font = Font {
            name: Some("Arial".into()), size: Some("20".into()), bold: true, underline: Some("double".into()),
            color: Some(StyleColor { theme: Some("4".into()), tint: Some("0.4".into()), ..Default::default() }),
            vert_align: Some("superscript".into()), ..Default::default()
        };
        let runs = vec![
            TextRun { start: 0, font: Some(font.clone()) },
            TextRun { start: 3, font: None },
            TextRun { start: 9, font: Some(Font { italic: true, strike: true, ..font }) },
        ];
        assert_eq!(read(rich_record(&text, &runs), BTreeMap::new()), Some(RichText { runs, phonetic: false }));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_shared_string_gives_its_runs_by_its_index() {
        let part = format!("<sst xmlns=\"{MAIN_NAMESPACE}\"><si><t>plain</t></si>\
            <si><r><t>a</t></r><r><rPr><b/><rFont val=\"Arial\"/></rPr><t>bc</t></r></si>\
            <si><t>x</t><rPh sb=\"0\" eb=\"1\"><t>y</t></rPh></si></sst>");
        let shared = shared(&XmlPart::new("sst.xml".into(), part.into_bytes(), XmlLimits::default())).unwrap();
        assert_eq!(shared.keys().copied().collect::<Vec<_>>(), [1, 2]);
        assert!(shared[&2].phonetic && shared[&2].runs.is_empty());
        let record = format!("<c xmlns=\"{MAIN_NAMESPACE}\" r=\"A1\" t=\"s\"><v>1</v></c>");
        let rich = read(record.into_bytes(), shared).unwrap();
        assert_eq!(rich.runs.iter().map(|run| run.start).collect::<Vec<_>>(), [0, 1]);
        assert!(rich.runs[0].font.is_none());
        let font = rich.runs[1].font.as_ref().unwrap();
        assert!(font.bold && font.name.as_deref() == Some("Arial"));
    }
}
