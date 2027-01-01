//! Note, threaded-comment and hyperlink content; unchanged fields remain in their source parts.
use super::{
    Events, LoadError, MAIN_NAMESPACE, RELATIONSHIP_ATTRIBUTES, address, read_xml, strings,
};
use crate::{
    opc::{Package, TargetMode},
    xml::XmlEvent,
};
use calc_doc_model::value::{CellKey, GridArea, SheetId};

/// Review data found on a worksheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetReview {
    /// Source conditional extensions need their own interpretation before colour filtering.
    pub conditional_extensions: bool,
    /// Complete source ranges of extension-backed rules, or `None` if their scope is unread.
    pub conditional_extension_areas: Option<Vec<(u32, u32, u32, u32)>>,
    /// Notes loaded from the worksheet's review parts.
    pub notes: Vec<ReviewNote>,
    /// Hyperlinks loaded from the worksheet.
    pub links: Vec<ReviewLink>,
    /// Review constructs the loader could not represent.
    pub unsupported: Vec<String>,
}
pub use calc_doc_model::ReviewNote;
use calc_doc_model::ReviewSource;

pub(crate) const THREAD_NAMESPACE: &str =
    "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";

pub use calc_doc_model::ReviewLink;

pub(crate) fn read(package: &Package, part: &str, sheet: SheetId) -> SheetReview {
    let mut review = SheetReview::default();
    if let Some(rels) = package.relationships_of(Some(part)) {
        for rel in rels.items() {
            if rel.kind.ends_with("/comments") && rel.mode == TargetMode::Internal {
                match rel
                    .resolved
                    .as_deref()
                    .ok_or_else(|| "Note relationship has no part".to_owned())
                    .and_then(|p| notes(package, p, sheet).map_err(|e| e.to_string()))
                {
                    Ok(notes) => review.notes.extend(notes),
                    Err(e) => review
                        .unsupported
                        .push(format!("Notes could not be read: {e}")),
                }
            } else if rel.kind.ends_with("/threadedComment") && rel.mode == TargetMode::Internal {
                match rel
                    .resolved
                    .as_deref()
                    .ok_or_else(|| "Threaded comment relationship has no part".to_owned())
                    .and_then(|p| threaded(package, p, sheet).map_err(|e| e.to_string()))
                {
                    Ok(notes) => review.notes.extend(notes),
                    Err(error) => review
                        .unsupported
                        .push(format!("Threaded comments could not be read: {error}")),
                }
            }
        }
    }
    let thread_ids: std::collections::BTreeSet<_> = review
        .notes
        .iter()
        .filter_map(|n| match &n.source {
            Some(ReviewSource::Thread { id, .. }) => Some((n.at, id.to_ascii_lowercase())),
            _ => None,
        })
        .collect();
    for note in &mut review.notes {
        if note.source.as_ref().is_some_and(|s| !s.threaded())
            && note
                .author
                .strip_prefix("tc=")
                .is_some_and(|id| thread_ids.contains(&(note.at, id.to_ascii_lowercase())))
        {
            note.compatibility = true;
            note.editable = false;
        }
    }
    let boxes = note_boxes(package, part);
    for note in &mut review.notes {
        if note.compatibility || note.source.as_ref().is_some_and(ReviewSource::threaded) {
            continue;
        }
        if let Some(held) = boxes.get(&(note.at.row(), note.at.column())) {
            note.shown = held.shown;
            note.frame = held.anchor.map(|anchor| calc_doc_model::NoteFrame {
                auto_size: held.auto_size,
                locked: held.locked,
                ..calc_doc_model::NoteFrame::of_anchor(note.at, anchor, held.fill.clone())
            });
        }
    }
    let parts = review
        .notes
        .iter()
        .filter_map(|n| n.source.as_ref().map(|s| s.part().to_owned()))
        .collect::<std::collections::BTreeSet<_>>();
    for part in parts {
        let captured = read_xml(package, &part)
            .map_err(|e| e.to_string())
            .and_then(|xml| crate::save::review::sources(&xml).map_err(|e| e.to_string()));
        match captured {
            Ok(sources) => {
                for note in review
                    .notes
                    .iter_mut()
                    .filter(|n| n.source.as_ref().is_some_and(|s| s.part() == part))
                {
                    let key = match &note.source {
                        Some(ReviewSource::Thread { id, .. }) => id.clone(),
                        _ => crate::save::text::a1(note.at.row(), note.at.column()),
                    };
                    if let Some(source) = sources.get(&key) {
                        note.source_xml = Some(source.clone());
                        if !note.source.as_ref().is_some_and(ReviewSource::threaded) {
                            let xml = crate::xml::XmlPart::new(
                                part.clone(),
                                source.to_vec(),
                                crate::xml::XmlLimits::default(),
                            );
                            match crate::save::review::rich_spans(&xml) {
                                Ok(spans) => {
                                    note.spans = spans;
                                    if !note.valid_spans() {
                                        note.spans.clear();
                                        note.editable = false;
                                        review.unsupported.push("A note has invalid rich text offsets; its source is retained".into());
                                    }
                                }
                                Err(error) => {
                                    note.editable = false;
                                    note.annotated = true;
                                    review.unsupported.push(error.to_string());
                                }
                            }
                            let mut events = Events::new(&xml);
                            while let Ok(Some(event)) = events.next() {
                                if matches!(event,XmlEvent::Start(e)if e.name.is(MAIN_NAMESPACE,"rPh")||e.name.is(MAIN_NAMESPACE,"phoneticPr"))
                                {
                                    note.editable = false;
                                    note.annotated = true;
                                }
                            }
                        }
                    } else {
                        note.editable = false;
                        review
                            .unsupported
                            .push("A review source identity is unavailable".into());
                    }
                }
            }
            Err(error) => {
                for note in review
                    .notes
                    .iter_mut()
                    .filter(|n| n.source.as_ref().is_some_and(|s| s.part() == part))
                {
                    note.editable = false;
                }
                review.unsupported.push(error);
            }
        }
    }
    review
}
fn notes(package: &Package, part: &str, sheet: SheetId) -> Result<Vec<ReviewNote>, LoadError> {
    let xml = read_xml(package, part)?;
    let mut events = Events::new(&xml);
    let mut authors = Vec::new();
    let mut held = Vec::new();
    while let Some(event) = events.next()? {
        if let XmlEvent::Start(e) = event {
            if e.name.is(MAIN_NAMESPACE, "author") {
                authors.push(String::from_utf16_lossy(&strings::decode(&events.text()?)));
            } else if e.name.is(MAIN_NAMESPACE, "comment") {
                let at = e
                    .attribute("ref")
                    .and_then(address::cell)
                    .and_then(|(r, c)| CellKey::new(sheet, r, c).ok());
                let uid = e
                    .attributes
                    .iter()
                    .find(|a| {
                        a.name.is(
                            "http://schemas.microsoft.com/office/spreadsheetml/2014/revision",
                            "uid",
                        )
                    })
                    .map(|a| a.value.to_string());
                let author = e
                    .attribute("authorId")
                    .and_then(|s| s.parse::<usize>().ok());
                let mut text = Vec::new();
                loop {
                    match events.next()? {
                        Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "text") => {
                            text = strings::string_item(&mut events)?
                        }
                        Some(XmlEvent::Start(_)) => events.skip()?,
                        Some(XmlEvent::End(_)) | None => break,
                        _ => {}
                    }
                }
                if let Some(at) = at {
                    held.push((at, author, String::from_utf16_lossy(&text), uid));
                }
            }
        }
    }
    Ok(held
        .into_iter()
        .map(|(at, author, text, uid)| ReviewNote {
            at,
            author: author
                .and_then(|a| authors.get(a))
                .cloned()
                .unwrap_or_else(|| "Unknown author".into()),
            text,
            spans: Vec::new(),
            source_xml: None,
            source: Some(ReviewSource::Note {
                part: part.to_owned(),
                origin: at,
                uid,
            }),
            editable: true,
            annotated: false,
            compatibility: false,
            shown: false,
            frame: None,
            serial: Default::default(),
        })
        .collect())
}
/// A note's box in the sheet's VML drawing.
struct NoteShape {
    /// It stands open (`x:Visible` in its client data).
    shown: bool,
    anchor: Option<[u32; 8]>,
    fill: Option<String>,
    auto_size: bool,
    locked: bool,
}

/// The note boxes of a worksheet by the row and column of their cells. A drawing that cannot be read holds none.
fn note_boxes(package: &Package, part: &str) -> std::collections::BTreeMap<(u32, u32), NoteShape> {
    let drawings = package.relationships_of(Some(part)).into_iter().flat_map(|rels| rels.items());
    drawings
        .filter(|rel| rel.kind.ends_with("/vmlDrawing") && rel.mode == TargetMode::Internal)
        .filter_map(|rel| rel.resolved.as_deref())
        .filter_map(|part| boxes_of(&read_xml(package, part).ok()?).ok())
        .flatten()
        .collect()
}

/// Whether the style of a VML text box makes the shape fit its text.
fn fits_text(style: &str) -> bool {
    style.split(';').filter_map(|part| part.split_once(':'))
        .any(|(name, value)| name.trim() == "mso-fit-shape-to-text" && matches!(value.trim(), "t" | "true"))
}

fn boxes_of(xml: &crate::xml::XmlPart) -> Result<Vec<((u32, u32), NoteShape)>, LoadError> {
    const EXCEL: &str = "urn:schemas-microsoft-com:office:excel";
    let mut boxes = Vec::new();
    let mut events = Events::new(xml);
    // The fill of the shape the client data belongs to.
    let mut fill = None;
    let mut auto_size = false;
    while let Some(event) = events.next()? {
        let XmlEvent::Start(client) = event else { continue };
        if client.name.is("urn:schemas-microsoft-com:vml", "shape") {
            fill = match client.attribute("filled") {
                Some("f" | "false") => Some("none".to_owned()),
                // The color of a new note is not stated apart.
                _ => client.attribute("fillcolor").and_then(vml_color).filter(|color| color != "FFFFE1"),
            };
            auto_size = false;
            continue;
        }
        if client.name.is("urn:schemas-microsoft-com:vml", "textbox") {
            auto_size = fits_text(client.attribute("style").unwrap_or_default());
            continue;
        }
        if !client.name.is(EXCEL, "ClientData") || client.attribute("ObjectType") != Some("Note") {
            continue;
        }
        let (mut row, mut column) = (None, None);
        let mut held = NoteShape { shown: false, anchor: None, fill: fill.take(), auto_size, locked: true };
        loop {
            match events.next()? {
                Some(XmlEvent::Start(e)) if e.name.is(EXCEL, "Visible") => {
                    held.shown = !matches!(events.text()?.trim(), "False" | "false" | "f");
                }
                Some(XmlEvent::Start(e)) if e.name.is(EXCEL, "Locked") => {
                    held.locked = !matches!(events.text()?.trim(), "False" | "false" | "f");
                }
                Some(XmlEvent::Start(e)) if e.name.is(EXCEL, "Row") => row = events.text()?.trim().parse::<u32>().ok(),
                Some(XmlEvent::Start(e)) if e.name.is(EXCEL, "Column") => {
                    column = events.text()?.trim().parse::<u32>().ok();
                }
                Some(XmlEvent::Start(e)) if e.name.is(EXCEL, "Anchor") => held.anchor = box_anchor(&events.text()?),
                Some(XmlEvent::Start(_)) => events.skip()?,
                Some(XmlEvent::End(_)) | None => break,
                Some(XmlEvent::Text(_)) => {}
            }
        }
        if let (Some(row), Some(column)) = (row, column) {
            boxes.push(((row.saturating_add(1), column.saturating_add(1)), held));
        }
    }
    Ok(boxes)
}

/// The eight numbers of `x:Anchor`, when they are a box on the worksheet.
fn box_anchor(text: &str) -> Option<[u32; 8]> {
    use calc_doc_model::value::{MAX_COLUMNS, MAX_ROWS};
    let numbers = text.split(',').map(|number| number.trim().parse().ok()).collect::<Option<Vec<u32>>>()?;
    let anchor: [u32; 8] = numbers.try_into().ok()?;
    let [left, dx, top, dy, right, dx2, bottom, dy2] = anchor;
    (right < MAX_COLUMNS && bottom < MAX_ROWS && (left, dx) < (right, dx2) && (top, dy) < (bottom, dy2)).then_some(anchor)
}

/// A VML color as `RRGGBB`: `#rgb`, `#rrggbb` or one of the sixteen names of HTML 4, each perhaps with an index in
/// brackets after it. `None` for a system color, such as the `infoBackground` of a new note.
fn vml_color(text: &str) -> Option<String> {
    let text = text.split_whitespace().next()?.to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        let hex: String = match hex.len() {
            3 => hex.chars().flat_map(|digit| [digit, digit]).collect(),
            6 => hex.to_owned(),
            _ => return None,
        };
        return hex.bytes().all(|digit| digit.is_ascii_hexdigit()).then(|| hex.to_ascii_uppercase());
    }
    let named = match text.as_str() {
        "black" => "000000",
        "silver" => "C0C0C0",
        "gray" => "808080",
        "white" => "FFFFFF",
        "maroon" => "800000",
        "red" => "FF0000",
        "purple" => "800080",
        "fuchsia" => "FF00FF",
        "green" => "008000",
        "lime" => "00FF00",
        "olive" => "808000",
        "yellow" => "FFFF00",
        "navy" => "000080",
        "blue" => "0000FF",
        "teal" => "008080",
        "aqua" => "00FFFF",
        _ => return None,
    };
    Some(named.to_owned())
}
/// Authors are read by relationship, never by assuming a package path.
pub(crate) fn persons(package: &Package) -> std::collections::BTreeMap<String, String> {
    let mut people = std::collections::BTreeMap::new();
    for rel in package.relationships().iter().flat_map(|r| r.items()) {
        if !rel.kind.ends_with("/person") || rel.mode != TargetMode::Internal {
            continue;
        }
        let Some(xml) = rel
            .resolved
            .as_deref()
            .and_then(|p| read_xml(package, p).ok())
        else {
            continue;
        };
        let mut events = Events::new(&xml);
        while let Ok(Some(event)) = events.next() {
            if let XmlEvent::Start(e) = event
                && e.name.is(THREAD_NAMESPACE, "person")
                && let (Some(id), Some(name)) = (e.attribute("id"), e.attribute("displayName"))
            {
                people.insert(
                    id.to_ascii_lowercase(),
                    String::from_utf16_lossy(&strings::decode(name)),
                );
            }
        }
    }
    people
}
fn threaded(package: &Package, part: &str, sheet: SheetId) -> Result<Vec<ReviewNote>, LoadError> {
    let xml = read_xml(package, part)?;
    let mut events = Events::new(&xml);
    let people = persons(package);
    match events.next()? {
        Some(XmlEvent::Start(e)) if e.name.is(THREAD_NAMESPACE, "ThreadedComments") => {}
        _ => return Err(events.invalid("the part is not ThreadedComments")),
    }
    let mut held = Vec::new();
    while let Some(event) = events.next()? {
        if let XmlEvent::Start(e) = event {
            if !e.name.is(THREAD_NAMESPACE, "threadedComment") {
                events.skip()?;
                continue;
            }
            let at = e
                .attribute("ref")
                .and_then(address::cell)
                .and_then(|(r, c)| CellKey::new(sheet, r, c).ok());
            let id = e
                .attribute("id")
                .ok_or_else(|| events.invalid("a threaded comment has no id"))?
                .to_owned();
            let person = e
                .attribute("personId")
                .ok_or_else(|| events.invalid("a threaded comment has no personId"))?
                .to_owned();
            let parent = e.attribute("parentId").map(str::to_owned);
            let timestamp = e.attribute("dT").map(str::to_owned);
            let resolved = matches!(e.attribute("done"), Some("1" | "true"));
            let mut text = String::new();
            let mut editable = true;
            loop {
                match events.next()? {
                    Some(XmlEvent::Start(e)) if e.name.is(THREAD_NAMESPACE, "text") => {
                        text = String::from_utf16_lossy(&strings::decode(&events.text()?))
                    }
                    Some(XmlEvent::Start(_)) => {
                        editable = false;
                        events.skip()?;
                    }
                    Some(XmlEvent::End(_)) => break,
                    Some(XmlEvent::Text(_)) => {}
                    None => return Err(events.invalid("the part ends inside a threaded comment")),
                }
            }
            let author = people
                .get(&person.to_ascii_lowercase())
                .cloned()
                .unwrap_or_else(|| "Unknown author".into());
            held.push((
                at,
                ReviewNote {
                    at: at.unwrap_or_else(|| CellKey::new(sheet, 1, 1).unwrap()),
                    author,
                    text,
                    spans: Vec::new(),
                    source_xml: None,
                    source: Some(ReviewSource::Thread {
                        part: part.into(),
                        id,
                        parent,
                        person,
                        timestamp,
                        resolved,
                    }),
                    editable,
                    annotated: !editable,
                    compatibility: false,
                    shown: false,
                    frame: None,
                    serial: Default::default(),
                },
            ));
        }
    }
    // A reply may omit ref and inherit the cell of its parent, even when it precedes the parent.
    let mut addresses: std::collections::BTreeMap<String, CellKey> = held
        .iter()
        .filter_map(|(at, n)| match (&n.source, at) {
            (Some(ReviewSource::Thread { id, .. }), Some(at)) => {
                Some((id.to_ascii_lowercase(), *at))
            }
            _ => None,
        })
        .collect();
    for _ in 0..held.len() {
        let mut changed = false;
        for (at, n) in &mut held {
            if at.is_none()
                && let Some(ReviewSource::Thread {
                    id,
                    parent: Some(parent),
                    ..
                }) = &n.source
                && let Some(found) = addresses.get(&parent.to_ascii_lowercase()).copied()
            {
                *at = Some(found);
                n.at = found;
                addresses.insert(id.to_ascii_lowercase(), found);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    if held.iter().any(|(at, _)| at.is_none()) {
        return Err(events.invalid("a threaded reply has no cell or resolvable parent"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (_, n) in &held {
        if let Some(ReviewSource::Thread { id, .. }) = &n.source
            && !seen.insert(id.to_ascii_lowercase())
        {
            return Err(events.invalid("threaded comment ids are duplicated"));
        }
    }
    Ok(held.into_iter().map(|(_, n)| n).collect())
}
pub(super) fn links(
    events: &mut Events<'_>,
    package: &Package,
    part: &str,
    sheet: SheetId,
) -> Result<Vec<ReviewLink>, LoadError> {
    let mut links = Vec::new();
    let mut source = 0u32;
    while let Some(event) = events.next()? {
        match event {
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "hyperlink") => {
                let area = e
                    .attribute("ref")
                    .and_then(address::area)
                    .and_then(|(t, l, b, r)| {
                        GridArea::new(
                            CellKey::new(sheet, t, l).ok()?,
                            CellKey::new(sheet, b, r).ok()?,
                        )
                        .ok()
                    });
                let target = e
                    .attributes
                    .iter()
                    .find(|a| a.name.is(RELATIONSHIP_ATTRIBUTES, "id"))
                    .and_then(|a| {
                        package
                            .relationships_of(Some(part))?
                            .items()
                            .iter()
                            .find(|r| r.id == a.value && r.kind.ends_with("/hyperlink"))
                    })
                    .map(|r| r.target.clone());
                if let Some(area) = area {
                    links.push(ReviewLink {
                        area,
                        source: Some(source),
                        target,
                        location: e
                            .attribute("location")
                            .map(|s| String::from_utf16_lossy(&strings::decode(s))),
                        display: e
                            .attribute("display")
                            .map(|s| String::from_utf16_lossy(&strings::decode(s))),
                        tooltip: e
                            .attribute("tooltip")
                            .map(|s| String::from_utf16_lossy(&strings::decode(s))),
                    });
                }
                source = source
                    .checked_add(1)
                    .ok_or_else(|| events.invalid("Too many hyperlinks"))?;
                events.skip()?;
            }
            XmlEvent::Start(_) => events.skip()?,
            XmlEvent::End(_) => break,
            _ => {}
        }
    }
    Ok(links)
}

#[cfg(test)]
mod shown_tests {
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_971p_57__a_note_box_that_stays_open_is_found() {
        let drawing = |object: &str, state: &str| {
            let text = format!(
                r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:x="urn:schemas-microsoft-com:office:excel"><v:shape id="a"><x:ClientData ObjectType="{object}"><x:Row>0</x:Row>{state}<x:Column>2</x:Column></x:ClientData></v:shape></xml>"#
            );
            super::boxes_of(&crate::xml::XmlPart::from_bytes("xl/drawings/vmlDrawing1.vml", text.into_bytes())).unwrap()
                .into_iter().filter(|(_, held)| held.shown).map(|(at, _)| at).collect::<Vec<_>>()
        };
        assert_eq!(drawing("Note", "<x:Visible/>"), [(1, 3)]);
        assert_eq!(drawing("Note", "<x:Visible>True</x:Visible>"), [(1, 3)]);
        assert_eq!(drawing("Note", ""), []);
        assert_eq!(drawing("Checkbox", "<x:Visible/>"), []);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_971p_57__a_note_box_has_its_place_and_color() {
        let read = |look: &str, anchor: &str| {
            let text = format!(
                r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:x="urn:schemas-microsoft-com:office:excel"><v:shape id="a" {look}><v:fill color2="infoBackground [80]"/><x:ClientData ObjectType="Note"><x:Anchor>
    {anchor}</x:Anchor><x:Row>7</x:Row><x:Column>0</x:Column></x:ClientData></v:shape></xml>"#
            );
            let boxes = super::boxes_of(&crate::xml::XmlPart::from_bytes("xl/drawings/vmlDrawing1.vml", text.into_bytes())).unwrap();
            let [((8, 1), held)] = <[_; 1]>::try_from(boxes).ok().unwrap() else { panic!("one box at A8") };
            (held.anchor, held.fill)
        };
        let excel = "1, 15, 6, 10, 2, 95, 10, 9";
        assert_eq!(read("fillcolor=\"infoBackground [80]\"", excel), (Some([1, 15, 6, 10, 2, 95, 10, 9]), None));
        assert_eq!(read("fillcolor=\"#fc9\"", excel).1.as_deref(), Some("FFCC99"));
        assert_eq!(read("fillcolor=\"#cfc [42]\"", excel).1.as_deref(), Some("CCFFCC"));
        assert_eq!(read("fillcolor=\"yellow\"", excel).1.as_deref(), Some("FFFF00"));
        assert_eq!(read("fillcolor=\"yellow\" filled=\"f\"", excel).1.as_deref(), Some("none"));
        // A box without a size, or off the worksheet, is none.
        for wrong in ["1, 15, 6, 10", "2, 0, 6, 10, 2, 0, 10, 9", "1, 15, 6, 10, 16384, 0, 10, 9"] {
            assert_eq!(read("", wrong).0, None, "{wrong}");
        }
    }
}
