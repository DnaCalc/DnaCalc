//! The versioned custom XML part. Retain its source spans so saving an anchor leaves other
//! sections and data from a later writer intact.

use super::text::{RawTag, Splice, attribute_value, xstring, xstring_attribute};
use crate::load::{address, strings};
use crate::xml::{XmlElement, XmlEvent, XmlPart};
use calc_doc_model::value::{CellKey, GridArea};
use calc_doc_model::{
    AnchorId, CellInput, DocId, ModelRoot, NamedTarget, NoteId, SheetKey, VIEW_PART_NAMESPACE, ViewAnchor,
    ViewDocument, ViewNote, ViewPart, ViewSkin, ViewTrail, ViewTrailEvent, ViewTrailOutcome,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

type Span = (usize, usize);

struct StoredAnchor {
    anchor: ViewAnchor,
    fingerprint: Option<String>,
    /// What else tells the saved cells: a defined name for them, and what stands around them.
    by_name: Option<String>,
    place: Option<String>,
    start: Span,
    whole: Span,
}

struct StoredNote {
    note: ViewNote,
    start: Span,
    whole: Span,
}

struct StoredDocument {
    document: ViewDocument,
    start: Span,
    whole: Span,
}

struct StoredSkin {
    start: Span,
    whole: Span,
    id: String,
    body: Option<String>,
}

struct Index {
    trail: Option<StoredTrail>,
    root: Span,
    digest: Option<String>,
    root_close: usize,
    prefs: Option<(Span, Option<String>)>,
    anchors: Option<(Span, usize)>,
    known: BTreeMap<AnchorId, StoredAnchor>,
    ids: BTreeSet<AnchorId>,
    notes: Option<(Span, usize)>,
    known_notes: BTreeMap<NoteId, StoredNote>,
    note_ids: BTreeSet<NoteId>,
    skins: Option<(Span, usize)>,
    skin: Option<StoredSkin>,
    declarations: Option<(Span, usize)>,
    known_documents: BTreeMap<DocId, StoredDocument>,
    document_ids: BTreeSet<DocId>,
}

fn is(element: &XmlElement, local: &str) -> bool {
    element.name.local == local && element.name.namespace.as_deref() == Some(VIEW_PART_NAMESPACE)
}

fn parse_area(el: &XmlElement, model: &ModelRoot, reference: Option<&str>) -> Option<GridArea> {
    let key = SheetKey::new(el.attribute("sheet_key")?.parse().ok()?);
    let sheet = model.sheet_by_key(key)?.id();
    let reference = reference?;
    let reference = reference
        .rsplit_once('!')
        .map_or(reference, |(_, address)| address);
    let (first, last) = reference.split_once(':').unwrap_or((reference, reference));
    let cell = |text: &str| {
        let (row, column) = address::cell(&text.replace('$', ""))?;
        CellKey::new(sheet, row, column).ok()
    };
    GridArea::new(cell(first)?, cell(last)?).ok()
}

fn parse_anchor(el: &XmlElement, model: &ModelRoot, id: AnchorId) -> Option<ViewAnchor> {
    let spill = match el.attribute("kind")? {
        "cells" => false,
        "spill" => true,
        "object" => {
            let key = SheetKey::new(el.attribute("sheet_key")?.parse().ok()?);
            let name = el.attribute("name")?.to_owned();
            return (!name.is_empty()).then(|| ViewAnchor::object(id, key, name));
        }
        "name" => {
            let scope = match el.attribute("sheet_key") {
                Some(key) => Some(SheetKey::new(key.parse().ok()?)),
                None => None,
            };
            let name = el.attribute("name")?.to_owned();
            return (!name.is_empty())
                .then(|| ViewAnchor::named(id, NamedTarget::Name { scope, name }));
        }
        "table" => {
            let name = el.attribute("name")?.to_owned();
            return (!name.is_empty())
                .then(|| ViewAnchor::named(id, NamedTarget::Table { name }));
        }
        _ => return None,
    };
    let saved = parse_area(el, model, el.attribute("ref"));
    if el.attribute("state") == Some("orphan") {
        return Some(match saved {
            Some(saved) => ViewAnchor::orphan_saved(id, spill, saved),
            None => ViewAnchor::orphan(id, spill),
        });
    }
    let anchor = match saved {
        Some(area) if spill && area.cell_count() == 1 => ViewAnchor::spill(id, area.first()),
        Some(area) if !spill => ViewAnchor::cells(id, area),
        _ => return Some(ViewAnchor::orphan(id, spill)),
    };
    // A relocation nobody confirmed stays marked until it is.
    let from = parse_area(el, model, el.attribute("relocated_from"));
    Some(match from {
        Some(from) => ViewAnchor::from_relocation(anchor, from),
        None => anchor,
    })
}

fn index(xml: &XmlPart, model: &ModelRoot) -> Option<Index> {
    let mut read = xml.reader();
    let Some(XmlEvent::Start(root)) = read.next_event().ok()? else {
        return None;
    };
    if !is(&root, "dnaViews") || root.attribute("version") != Some("1") {
        return None;
    }
    let digest = root.attribute("model").map(str::to_owned);
    let root = read.span();
    let mut index = Index {
        trail: None,
        root,
        digest,
        root_close: root.1,
        prefs: None,
        anchors: None,
        known: BTreeMap::new(),
        ids: BTreeSet::new(),
        notes: None,
        known_notes: BTreeMap::new(),
        note_ids: BTreeSet::new(),
        skins: None,
        skin: None,
        declarations: None,
        known_documents: BTreeMap::new(),
        document_ids: BTreeSet::new(),
    };
    let mut depth = 1;
    let mut in_trail = false;
    let mut pending_trail = None;
    let mut in_anchors = false;
    let mut in_notes = false;
    let mut pending = None;
    let mut pending_note: Option<StoredNote> = None;
    let mut in_skins = false;
    let mut pending_skin: Option<StoredSkin> = None;
    let mut in_declarations = false;
    let mut pending_document: Option<StoredDocument> = None;
    while let Some(event) = read.next_event().ok()? {
        let span = read.span();
        match event {
            XmlEvent::Start(el) => {
                if depth == 1 && is(&el, "trail") {
                    let trail = StoredTrail {
                        start: span,
                        close: span.1,
                        enabled: !matches!(el.attribute("enabled"), Some("false" | "0")),
                        dropped: el
                            .attribute("dropped")
                            .and_then(|n| n.parse().ok())
                            .unwrap_or(0),
                        events: Vec::new(),
                    };
                    if index.trail.replace(trail).is_some() {
                        return None;
                    }
                    in_trail = true;
                } else if depth == 2 && in_trail && is(&el, "event") {
                    pending_trail = parse_trail_event(&el).map(|event| (event, span));
                } else if depth == 3 && in_trail && is(&el, "target") {
                    if let Some((event, _)) = &mut pending_trail
                        && let Some(target) = trail_text(&el, "ref")
                    {
                        event.targets.push(target);
                    }
                } else if depth == 1 && is(&el, "prefs") {
                    let preferred = el.attribute("preferred").map(str::to_owned);
                    if index.prefs.replace((span, preferred)).is_some() {
                        return None;
                    }
                } else if depth == 1 && is(&el, "anchors") {
                    if index.anchors.replace((span, span.1)).is_some() {
                        return None;
                    }
                    in_anchors = true;
                } else if depth == 2 && in_anchors && is(&el, "anchor") {
                    if let Some(id) = el.attribute("id").and_then(|id| id.parse().ok()) {
                        if !index.ids.insert(id) {
                            return None;
                        }
                        pending = parse_anchor(&el, model, id).map(|anchor| StoredAnchor {
                            anchor,
                            fingerprint: el.attribute("signature").map(str::to_owned),
                            by_name: el.attribute("by_name").map(str::to_owned),
                            place: el.attribute("place").map(str::to_owned),
                            start: span,
                            whole: span,
                        });
                    }
                } else if depth == 1 && is(&el, "notes") {
                    if index.notes.replace((span, span.1)).is_some() {
                        return None;
                    }
                    in_notes = true;
                } else if depth == 2 && in_notes && is(&el, "note") {
                    if let Some(id) = el.attribute("id").and_then(|id| id.parse().ok()) {
                        if !index.note_ids.insert(id) {
                            return None;
                        }
                        pending_note =
                            el.attribute("anchor")
                                .and_then(|id| id.parse().ok())
                                .map(|anchor| StoredNote {
                                    note: ViewNote {
                                        id,
                                        anchor,
                                        text: String::new(),
                                    },
                                    start: span,
                                    whole: span,
                                });
                    }
                } else if depth == 1 && is(&el, "skins") {
                    if index.skins.replace((span, span.1)).is_some() {
                        return None;
                    }
                    in_skins = true;
                } else if depth == 2
                    && in_skins
                    && is(&el, "skin")
                    && index.skin.is_none()
                    && matches!(el.attribute("schema"), None | Some("1"))
                    && let Some(id) = el.attribute("id").filter(|id| !id.is_empty())
                {
                    pending_skin = Some(StoredSkin {
                        start: span,
                        whole: span,
                        id: id.to_owned(),
                        body: Some(String::new()),
                    });
                } else if depth >= 3 && in_skins {
                    if let Some(skin) = pending_skin.as_mut() {
                        skin.body = None;
                    }
                } else if depth == 1 && is(&el, "decls") {
                    if index.declarations.replace((span, span.1)).is_some() {
                        return None;
                    }
                    in_declarations = true;
                } else if depth == 2 && in_declarations && is(&el, "decl") {
                    if let Some(id) = el.attribute("id").and_then(|id| id.parse().ok()) {
                        if !index.document_ids.insert(id) {
                            return None;
                        }
                        pending_document = parse_document(&el, id).map(|document| StoredDocument {
                            document,
                            start: span,
                            whole: span,
                        });
                    }
                } else if depth >= 3 && in_declarations {
                    pending_document = None;
                } else if depth >= 3 && in_notes {
                    // Retain richer note elements from future writers as source.
                    pending_note = None;
                }
                depth += 1;
            }
            XmlEvent::End(_) => {
                depth -= 1;
                if depth == 2
                    && let Some(mut stored) = pending.take()
                {
                    stored.whole.1 = span.1;
                    index.known.insert(stored.anchor.id, stored);
                }
                if depth == 2
                    && let Some(mut stored) = pending_note.take()
                {
                    stored.whole.1 = span.1;
                    if let Ok(text) =
                        String::from_utf16(&crate::load::strings::decode(&stored.note.text))
                    {
                        stored.note.text = text;
                        index.known_notes.insert(stored.note.id, stored);
                    }
                }
                if depth == 2
                    && let Some(mut stored) = pending_document.take()
                {
                    stored.whole.1 = span.1;
                    index.known_documents.insert(stored.document.id, stored);
                }
                if depth == 2 && let Some(mut stored) = pending_skin.take() {
                    stored.whole.1 = span.1;
                    index.skin = Some(stored);
                }
                if depth == 2
                    && in_trail
                    && let Some((event, start)) = pending_trail.take()
                {
                    index.trail.as_mut()?.events.push((event, (start.0, span.1)));
                }
                if depth == 1 && in_trail {
                    index.trail.as_mut()?.close = span.0;
                    in_trail = false;
                }
                if depth == 1 && in_skins {
                    index.skins.as_mut().unwrap().1 = span.0;
                    in_skins = false;
                }
                if depth == 1 && in_declarations {
                    index.declarations.as_mut().unwrap().1 = span.0;
                    in_declarations = false;
                }
                if depth == 1 && in_notes {
                    index.notes.as_mut().unwrap().1 = span.0;
                    in_notes = false;
                }
                if depth == 1 && in_anchors {
                    index.anchors.as_mut().unwrap().1 = span.0;
                    in_anchors = false;
                }
                if depth == 0 {
                    index.root_close = span.0;
                }
            }
            XmlEvent::Text(text) => {
                if let Some(body) = pending_skin.as_mut().and_then(|skin| skin.body.as_mut()) {
                    body.push_str(&text);
                }
                if let Some(note) = pending_note.as_mut() {
                    note.note.text.push_str(&text);
                }
                if let Some(document) = pending_document.as_mut() {
                    document.document.body.push_str(&text);
                }
            }
        }
    }
    Some(index)
}

fn parse_document(el: &XmlElement, id: DocId) -> Option<ViewDocument> {
    Some(ViewDocument {
        id,
        view: el.attribute("view")?.to_owned(),
        sheet: el
            .attribute("sheet_key")
            .map(|key| key.parse().map(SheetKey::new))
            .transpose()
            .ok()?,
        schema: el.attribute("schema")?.parse().ok()?,
        body: String::new(),
    })
}

fn sized(digest: &mut Sha256, bytes: &[u8]) {
    digest.update((bytes.len() as u64).to_le_bytes());
    digest.update(bytes);
}

fn text(digest: &mut Sha256, text: &calc_doc_model::value::ExcelText) {
    let units = text.utf16_code_units();
    digest.update((units.len() as u64).to_le_bytes());
    for unit in units {
        digest.update(unit.to_le_bytes());
    }
}

#[derive(Clone, Copy)]
enum FormulaSpelling {
    Stored,
    Display,
}

fn input(digest: &mut Sha256, input: &CellInput, spelling: FormulaSpelling) {
    match input {
        CellInput::Number(number) => {
            digest.update([1]);
            digest.update(number.get().to_bits().to_le_bytes());
        }
        CellInput::Text(value) => {
            digest.update([2]);
            text(digest, value.text());
        }
        CellInput::Logical(value) => digest.update([3, u8::from(*value)]),
        CellInput::Error(code) => {
            digest.update([4]);
            sized(digest, code.excel_spelling().as_bytes());
        }
        CellInput::Formula(formula) => {
            digest.update([5]);
            let rendered = formula.rendered().to_string_lossy();
            let source = rendered.trim_start_matches('=');
            match spelling {
                FormulaSpelling::Stored => sized(digest, source.as_bytes()),
                FormulaSpelling::Display => {
                    // The writer adds file prefixes to functions and LET/LAMBDA bindings.
                    let display = calc_fml::assist::display_formula_functions(&format!("={source}"));
                    sized(digest, display[1..].as_bytes());
                }
            }
        }
    }
}

/// How many origins `find_elsewhere` tries on one anchor before it refuses (a typed refusal:
/// the anchor becomes an orphan holding its saved address).
const RELOCATION_ORIGIN_LIMIT: u64 = 400_000;

enum Found {
    None,
    One(GridArea),
    /// More than one place matches, or the search is over the origin limit.
    Ambiguous,
}

/// The places on `area`'s sheet where a block of its shape has the saved fingerprint. An area
/// with no occupied cell has a fingerprint every blank block shares, so it is never found.
fn find_elsewhere(model: &ModelRoot, area: GridArea, matches: &dyn Fn(GridArea) -> bool) -> Found {
    let sheet = area.sheet();
    let (rows, columns) = (area.row_count(), area.column_count());
    let Some(cells) = model.sheet_cells(sheet) else {
        return Found::None;
    };
    let (mut top, mut left, mut bottom, mut right) = (u32::MAX, u32::MAX, 0, 0);
    for (at, _) in cells {
        top = top.min(at.row());
        left = left.min(at.column());
        bottom = bottom.max(at.row());
        right = right.max(at.column());
    }
    if bottom == 0 {
        return Found::None;
    }
    // A window holds an occupied cell only when its origin is within the shape of the used range.
    let first_row = top.saturating_sub(rows - 1).max(1);
    let first_column = left.saturating_sub(columns - 1).max(1);
    let last_row = bottom;
    let last_column = right;
    let tries = u64::from(last_row - first_row + 1) * u64::from(last_column - first_column + 1);
    if tries > RELOCATION_ORIGIN_LIMIT {
        return Found::Ambiguous;
    }
    let mut found = None;
    for row in first_row..=last_row {
        for column in first_column..=last_column {
            let (Ok(a), Ok(b)) = (
                CellKey::new(sheet, row, column),
                CellKey::new(sheet, row.saturating_add(rows - 1), column.saturating_add(columns - 1)),
            ) else {
                continue;
            };
            let Ok(window) = GridArea::new(a, b) else {
                continue;
            };
            if window == area || !matches(window) {
                continue;
            }
            if found.replace(window).is_some() {
                return Found::Ambiguous;
            }
        }
    }
    found.map_or(Found::None, Found::One)
}

fn model_digest(model: &ModelRoot) -> String {
    let mut digest = Sha256::new();
    digest.update(b"dnacalc-view-part-cells-v1");
    for sheet in model.sheets() {
        digest.update([1]);
        digest.update(sheet.key().get().to_le_bytes());
        text(&mut digest, sheet.name().text());
        for (at, cell) in model.sheet_cells(sheet.id()).into_iter().flatten() {
            digest.update([2]);
            digest.update(at.row().to_le_bytes());
            digest.update(at.column().to_le_bytes());
            input(&mut digest, cell, FormulaSpelling::Stored);
        }
    }
    for name in model.definitions().names() {
        digest.update([3]);
        let scope = match name.scope {
            calc_doc_model::NameScope::Workbook => 0,
            calc_doc_model::NameScope::Sheet(sheet) => {
                u64::from(
                    model
                        .sheet_by_id(sheet)
                        .expect("local name sheet")
                        .key()
                        .get(),
                ) + 1
            }
        };
        digest.update(scope.to_le_bytes());
        sized(&mut digest, name.name.as_bytes());
        sized(&mut digest, name.formula.as_bytes());
    }
    format!("sha256:{:x}", digest.finalize())
}

fn fingerprint(area: GridArea, model: &ModelRoot, spelling: FormulaSpelling) -> String {
    let mut digest = Sha256::new();
    digest.update(b"dnacalc-view-part-anchor-v1");
    digest.update(area.row_count().to_le_bytes());
    digest.update(area.column_count().to_le_bytes());
    for (at, cell) in model.cells(area).into_iter().flatten() {
        digest.update((at.row() - area.first().row()).to_le_bytes());
        digest.update((at.column() - area.first().column()).to_le_bytes());
        input(&mut digest, cell, spelling);
    }
    format!("sha256:{:x}", digest.finalize())
}

/// The visible defined name that stands for exactly `area`, a name of its own sheet before one of the workbook.
fn name_of(area: GridArea, model: &ModelRoot) -> Option<String> {
    let mut found = None;
    for name in model.definitions().names().iter().filter(|name| !name.hidden) {
        let own = match name.scope {
            calc_doc_model::NameScope::Workbook => false,
            calc_doc_model::NameScope::Sheet(sheet) if sheet == area.sheet() => true,
            calc_doc_model::NameScope::Sheet(_) => continue,
        };
        if (own || found.is_none()) && name_area(&name.formula, model) == Some(area) {
            found = Some(name.name.clone());
            if own {
                break;
            }
        }
    }
    found
}

fn name_area(formula: &str, model: &ModelRoot) -> Option<GridArea> {
    let (sheet, top, left, bottom, right) = super::chart::cache::reference(model, formula)?;
    GridArea::new(CellKey::new(sheet, top, left).ok()?, CellKey::new(sheet, bottom, right).ok()?).ok()
}

/// Where the name saved with an anchor stands now, if it still names cells of the anchor's sheet and shape.
fn named_place(name: &str, saved: GridArea, model: &ModelRoot) -> Option<GridArea> {
    let named = |scope| {
        model.definitions().names().iter()
            .find(|entry| entry.scope == scope && calc_doc_model::value::workbook_names_equal(&entry.name, name))
    };
    let entry = named(calc_doc_model::NameScope::Sheet(saved.sheet())).or_else(|| named(calc_doc_model::NameScope::Workbook))?;
    name_area(&entry.formula, model).filter(|area| {
        area.sheet() == saved.sheet() && (area.row_count(), area.column_count()) == (saved.row_count(), saved.column_count())
    })
}

/// The cells of a row left of `at` that say which row it is: its texts, else all it holds.
fn row_labels(at: CellKey, model: &ModelRoot) -> Vec<(u32, &CellInput)> {
    let left = |text: bool| {
        let Some(area) = (at.column() > 1).then(|| {
            GridArea::new(CellKey::new(at.sheet(), at.row(), 1).ok()?, CellKey::new(at.sheet(), at.row(), at.column() - 1).ok()?).ok()
        }).flatten() else {
            return Vec::new();
        };
        model.cells(area).into_iter().flatten()
            .filter(|(_, cell)| !text || matches!(cell, CellInput::Text(_)))
            .map(|(cell, input)| (at.column() - cell.column(), input))
            .collect::<Vec<_>>()
    };
    let texts = left(true);
    if texts.is_empty() { left(false) } else { texts }
}

/// What tells a cell's place without its own value: the labels of its row, the heading of its column and how far the
/// row goes on beside it. For a block also its own texts and formulas, so that only its numbers may differ. `None`
/// where nothing tells the place: such a cell is known by its content alone.
fn place(area: GridArea, model: &ModelRoot) -> Option<String> {
    let first = area.first();
    let beside = |rows: i64, columns: i64| {
        let row = u32::try_from(i64::from(first.row()) + rows).ok()?;
        let column = u32::try_from(i64::from(first.column()) + columns).ok()?;
        model.cell(CellKey::new(first.sheet(), row, column).ok()?)
    };
    let labels = row_labels(first, model);
    // The top of what stands above without a gap: a table's heading, whatever its rows hold.
    let heading = (1..=i64::from(MAX_HEADING)).map_while(|up| beside(-up, 0)).last()
        .filter(|cell| matches!(cell, CellInput::Text(_)));
    if labels.is_empty() {
        // One value right under its heading. Lower down in a list, a sort would put another one here.
        let alone = matches!(beside(-1, 0), Some(CellInput::Text(_))) && beside(i64::from(area.row_count()), 0).is_none();
        if !alone {
            return None;
        }
    }
    let mut digest = Sha256::new();
    digest.update(b"dnacalc-view-part-place-v1");
    digest.update(area.row_count().to_le_bytes());
    digest.update(area.column_count().to_le_bytes());
    for (offset, cell) in labels {
        digest.update([1]);
        digest.update(offset.to_le_bytes());
        input(&mut digest, cell, FormulaSpelling::Display);
    }
    if let Some(heading) = heading {
        digest.update([2]);
        input(&mut digest, heading, FormulaSpelling::Display);
    }
    let right = (0..i64::from(MAX_HEADING)).take_while(|on| beside(0, i64::from(area.column_count()) + on).is_some()).count();
    digest.update([3]);
    digest.update((right as u64).to_le_bytes());
    if area.first() != area.last() {
        for (at, cell) in model.cells(area).into_iter().flatten() {
            digest.update([4]);
            digest.update((at.row() - first.row()).to_le_bytes());
            digest.update((at.column() - first.column()).to_le_bytes());
            if matches!(cell, CellInput::Text(_) | CellInput::Formula(_)) {
                input(&mut digest, cell, FormulaSpelling::Display);
            }
        }
    }
    Some(format!("sha256:{:x}", digest.finalize()))
}

/// How far `place` looks up and to the right.
const MAX_HEADING: u32 = 10_000;

/// The one place in `area`'s columns that has what stood around the saved cells. Rows with the same labels can't be told
/// apart, so then there is none.
fn same_place(saved: &str, area: GridArea, model: &ModelRoot) -> Option<GridArea> {
    let first = area.first();
    let at_row = |row: u32| {
        let a = CellKey::new(area.sheet(), row, first.column()).ok()?;
        let b = CellKey::new(area.sheet(), row.checked_add(area.row_count() - 1)?, area.last().column()).ok()?;
        GridArea::new(a, b).ok()
    };
    let found = if place(area, model).as_deref() == Some(saved) {
        area
    } else {
        let rows = model.sheet_cells(area.sheet())?.filter(|(at, _)| at.column() < first.column()).map(|(at, _)| at.row()).collect::<BTreeSet<_>>();
        if rows.len() > PLACE_ROW_LIMIT {
            return None;
        }
        let mut there = rows.into_iter().filter_map(at_row).filter(|area| place(*area, model).as_deref() == Some(saved));
        let found = there.next()?;
        if there.next().is_some() {
            return None;
        }
        found
    };
    // Another row with these labels, though with other cells beside it, is no safe ground either.
    let labels = row_labels(found.first(), model);
    let twin = !labels.is_empty() && model.sheet_cells(area.sheet())?
        .filter(|(at, cell)| at.row() != found.first().row() && at.column() + labels[0].0 == first.column() && *cell == labels[0].1)
        .any(|(at, _)| CellKey::new(area.sheet(), at.row(), first.column()).is_ok_and(|at| row_labels(at, model) == labels));
    (!twin).then_some(found)
}

/// How many rows `same_place` searches for cells that moved before it leaves the anchor to a person.
const PLACE_ROW_LIMIT: usize = 2_000;

/// Where a cells or spill anchor stands in a file that was edited outside DNA Calc (SKIN_ARCHITECTURE 12.2).
fn reconciled(stored: StoredAnchor, area: GridArea, model: &ModelRoot) -> ViewAnchor {
    let matches_at = |area| {
        stored.fingerprint.as_deref().is_some_and(|stored| {
            stored == fingerprint(area, model, FormulaSpelling::Display)
                || stored == fingerprint(area, model, FormulaSpelling::Stored)
        })
    };
    let anchor = stored.anchor;
    if !anchor.spill && let Some(named) = stored.by_name.as_deref().and_then(|name| named_place(name, area, model)) {
        return ViewAnchor::cells(anchor.id, named);
    }
    let around = stored.place.as_deref().and_then(|place| same_place(place, area, model));
    if around == Some(area) {
        return anchor;
    }
    let moved = match around {
        Some(moved) => Some(moved),
        None if matches_at(area) => return anchor,
        None => match find_elsewhere(model, area, &matches_at) {
            Found::One(moved) => Some(moved),
            Found::None | Found::Ambiguous => None,
        },
    };
    moved.filter(|_| !anchor.spill).and_then(|moved| anchor.relocated(moved))
        .unwrap_or_else(|| ViewAnchor::orphan_saved(anchor.id, anchor.spill, area))
}

pub(crate) fn read(package: &crate::opc::Package, model: &ModelRoot) -> ViewPart {
    let parts = crate::custom_xml::parts_matching(package, |namespace| {
        namespace
            .strip_prefix("urn:dnacalc:views:v")
            .and_then(|version| version.parse::<u32>().ok())
            .is_some()
    });
    let Some(path) = parts.first() else {
        return ViewPart::default();
    };
    let Ok(bytes) = package.read_part(path) else {
        return ViewPart::opaque(Vec::new());
    };
    let xml = XmlPart::from_bytes(path, bytes);
    if parts.len() != 1 {
        return ViewPart::opaque(xml.bytes().to_vec());
    }
    match index(&xml, model) {
        Some(index) => {
            let same_model = index
                .digest
                .as_deref()
                .is_some_and(|digest| digest == model_digest(model));
            let anchors = index.known.into_values().map(|stored| {
                // An edit outside DNA Calc leaves the saved addresses as they were: never guess (12.2).
                match stored.anchor.area() {
                    Some(area) if !same_model => reconciled(stored, area, model),
                    _ => stored.anchor,
                }
            });
            let notes = index.known_notes.into_values().map(|stored| stored.note);
            let documents = index
                .known_documents
                .into_values()
                .map(|stored| stored.document);
            ViewPart::loaded(xml.bytes().to_vec(), anchors, notes, documents)
                .with_trail(index.trail.map(|trail| {
                    ViewTrail::from_data(
                        trail.enabled,
                        trail.dropped,
                        trail.events.into_iter().map(|(event, _)| event).collect(),
                    )
                }))
                .with_preferred(index.prefs.and_then(|(_, preferred)| preferred))
                .with_skin(index.skin.and_then(|skin| {
                    skin.body.map(|body| ViewSkin { id: skin.id, body })
                }))
        }
        None => ViewPart::opaque(xml.bytes().to_vec()),
    }
}

fn area_text(area: GridArea) -> String {
    let address_of =
        |cell: CellKey| format!("{}{}", address::column_letters(cell.column()), cell.row());
    let mut reference = address_of(area.first());
    if area.first() != area.last() {
        reference.push(':');
        reference.push_str(&address_of(area.last()));
    }
    reference
}

fn attribute_fields(anchor: &ViewAnchor, model: &ModelRoot) -> (Option<String>, Option<String>) {
    if let Some((sheet, _)) = anchor.object_target() {
        return (Some(sheet.get().to_string()), None);
    }
    match anchor.named_target() {
        Some(NamedTarget::Name { scope: Some(scope), .. }) => {
            return (Some(scope.get().to_string()), None);
        }
        Some(_) => return (None, None),
        None => {}
    }
    let Some(area) = anchor.area().or(anchor.saved_area()) else {
        return (None, None);
    };
    let key = model
        .sheet_by_id(area.sheet())
        .expect("view anchors have live sheets")
        .key();
    (Some(key.get().to_string()), Some(area_text(area)))
}

/// The attribute that marks an unconfirmed relocation, and the address it came from.
fn relocated_from(anchor: &ViewAnchor) -> Option<String> {
    match anchor.resolution() {
        calc_doc_model::AnchorResolution::Relocated { from } => Some(area_text(from)),
        _ => None,
    }
}

fn anchor_target_name(anchor: &ViewAnchor) -> Option<&str> {
    anchor
        .object_target()
        .map(|(_, name)| name)
        .or(match anchor.named_target() {
            Some(NamedTarget::Name { name, .. } | NamedTarget::Table { name }) => Some(name),
            None => None,
        })
}

fn new_anchor(anchor: &ViewAnchor, model: &ModelRoot, out: &mut Vec<u8>) {
    let (sheet, reference) = attribute_fields(anchor, model);
    let signature = anchor.area().map(|area| fingerprint(area, model, FormulaSpelling::Display));
    let (by_name, place) = evidence(anchor, model);
    let relocated = relocated_from(anchor);
    out.extend_from_slice(b"<anchor");
    for (name, value) in [
        ("xmlns", Some(VIEW_PART_NAMESPACE)),
        ("id", Some(&anchor.id.to_string())),
        ("kind", Some(anchor_kind(anchor))),
        ("sheet_key", sheet.as_deref()),
        ("ref", reference.as_deref()),
        ("signature", signature.as_deref()),
        ("by_name", by_name.as_deref()),
        ("place", place.as_deref()),
        ("name", anchor_target_name(anchor)),
        ("state", anchor_state(anchor)),
        ("relocated_from", relocated.as_deref()),
    ] {
        if let Some(value) = value {
            out.push(b' ');
            out.extend_from_slice(name.as_bytes());
            out.push(b'=');
            attribute_value(value, out);
        }
    }
    out.extend_from_slice(b"/>");
}

/// The name and the place by which `anchor`'s cells are found again when their content changed elsewhere.
fn evidence(anchor: &ViewAnchor, model: &ModelRoot) -> (Option<String>, Option<String>) {
    match anchor.area() {
        // A relocation that nobody confirmed gets no evidence that would confirm it.
        Some(area) if anchor.resolution() == calc_doc_model::AnchorResolution::Bound => {
            ((!anchor.spill).then(|| name_of(area, model)).flatten(), place(area, model))
        }
        _ => (None, None),
    }
}

fn anchor_kind(anchor: &ViewAnchor) -> &'static str {
    if anchor.object_target().is_some() {
        "object"
    } else if let Some(named) = anchor.named_target() {
        match named {
            NamedTarget::Name { .. } => "name",
            NamedTarget::Table { .. } => "table",
        }
    } else if anchor.spill {
        "spill"
    } else {
        "cells"
    }
}

fn anchor_state(anchor: &ViewAnchor) -> Option<&'static str> {
    (anchor.area().is_none() && anchor.object_target().is_none() && anchor.named_target().is_none())
        .then_some("orphan")
}

/// Inserts into a container which may have been written with a self-closing start tag.
fn insert(splice: &mut PartEdits, source: &[u8], start: Span, close: usize, body: &[u8]) {
    let tag = RawTag::parse(&source[start.0..start.1]);
    if tag.is_empty() {
        let mut open = tag.rebuilt(&[], false);
        open.extend_from_slice(body);
        open.extend_from_slice(b"</");
        open.extend_from_slice(tag.qualified_name());
        open.push(b'>');
        splice.replace(start, &open);
    } else {
        splice.replace((close, close), body);
    }
}

pub(super) fn item(
    base: &ModelRoot,
    model: &ModelRoot,
) -> Result<Option<crate::CustomXmlItem>, super::SaveRefusal> {
    let part = model.view_part();
    if part.is_opaque()
        || (part == base.view_part()
            && (part.source().is_none() || model.revision() == base.revision()))
    {
        return Ok(None);
    }
    let fallback = format!("<dnaViews xmlns=\"{VIEW_PART_NAMESPACE}\" version=\"1\"/>");
    let original = base.view_part().source().unwrap_or(fallback.as_bytes());
    let xml = XmlPart::from_bytes(VIEW_PART_NAMESPACE, original.to_vec());
    let index = index(&xml, base).ok_or_else(|| super::SaveRefusal::InvalidPart {
        part: VIEW_PART_NAMESPACE.to_owned(),
        detail: "the retained view part is not editable".into(),
    })?;
    let mut splice = PartEdits::default();
    let digest = model_digest(model);
    let root = RawTag::parse(&original[index.root.0..index.root.1]);
    if !root.is_empty() {
        splice.replace(
            index.root,
            &root.rebuilt(&[("model", Some(&digest))], false),
        );
    }
    let mut ordered = index.known.iter().collect::<Vec<_>>();
    ordered.sort_unstable_by_key(|(_, stored)| stored.start.0);
    for (&id, stored) in ordered {
        let Some(anchor) = part.anchor(id) else {
            splice.replace(stored.whole, &[]);
            continue;
        };
        let signature = anchor.area().map(|area| fingerprint(area, model, FormulaSpelling::Display));
        let (by_name, place) = evidence(anchor, model);
        if anchor == &stored.anchor && signature == stored.fingerprint && by_name == stored.by_name && place == stored.place {
            continue;
        }
        let tag = RawTag::parse(&original[stored.start.0..stored.start.1]);
        let relocated = relocated_from(anchor);
        let (sheet, reference) = attribute_fields(anchor, model);
        let mut changes = vec![
            ("kind", Some(anchor_kind(anchor))),
            ("state", anchor_state(anchor)),
            ("name", anchor_target_name(anchor)),
            ("relocated_from", relocated.as_deref()),
        ];
        if anchor.area().is_some() || anchor.object_target().is_some() || anchor.named_target().is_some() {
            changes.extend([
                ("sheet_key", sheet.as_deref()),
                ("ref", reference.as_deref()),
                ("signature", signature.as_deref()),
                ("by_name", by_name.as_deref()),
                ("place", place.as_deref()),
            ]);
        }
        splice.replace(stored.start, &tag.rebuilt(&changes, tag.is_empty()));
    }
    let mut new = Vec::new();
    for anchor in part
        .anchors()
        .filter(|anchor| !index.known.contains_key(&anchor.id))
    {
        if index.ids.contains(&anchor.id) {
            return Err(super::SaveRefusal::InvalidPart {
                part: VIEW_PART_NAMESPACE.to_owned(),
                detail: format!("a retained anchor already uses {}", anchor.id),
            });
        }
        new_anchor(anchor, model, &mut new);
    }
    let mut new_sections = Vec::new();
    let preferred = part.preferred();
    match (&index.prefs, preferred) {
        (Some((span, old)), preferred) if old.as_deref() != preferred => {
            let tag = RawTag::parse(&original[span.0..span.1]);
            splice.replace(*span, &tag.rebuilt(&[("preferred", preferred)], tag.is_empty()));
        }
        (None, Some(preferred)) => {
            new_sections.extend_from_slice(b"<prefs xmlns=");
            attribute_value(VIEW_PART_NAMESPACE, &mut new_sections);
            new_sections.extend_from_slice(b" preferred=");
            attribute_value(preferred, &mut new_sections);
            new_sections.extend_from_slice(b"/>");
        }
        _ => {}
    }
    append_section(
        &mut splice,
        original,
        &mut new_sections,
        "anchors",
        index.anchors,
        &new,
    );

    let mut ordered_notes = index.known_notes.values().collect::<Vec<_>>();
    ordered_notes.sort_unstable_by_key(|stored| stored.start.0);
    for stored in ordered_notes {
        let Some(note) = part.note(stored.note.id) else {
            splice.replace(stored.whole, &[]);
            continue;
        };
        if note != &stored.note {
            let tag = RawTag::parse(&original[stored.start.0..stored.start.1]);
            let anchor = note.anchor.to_string();
            let mut open = tag.rebuilt(&[("anchor", Some(&anchor))], false);
            xstring(&note.text.encode_utf16().collect::<Vec<_>>(), &mut open);
            open.extend_from_slice(b"</");
            open.extend_from_slice(tag.qualified_name());
            open.push(b'>');
            splice.replace(stored.whole, &open);
        }
    }
    let mut new = Vec::new();
    for note in part
        .notes()
        .filter(|note| !index.known_notes.contains_key(&note.id))
    {
        if index.note_ids.contains(&note.id) {
            return Err(super::SaveRefusal::InvalidPart {
                part: VIEW_PART_NAMESPACE.to_owned(),
                detail: format!("a retained note already uses {}", note.id),
            });
        }
        new.extend_from_slice(b"<note xmlns=");
        attribute_value(VIEW_PART_NAMESPACE, &mut new);
        new.extend_from_slice(b" id=");
        attribute_value(&note.id.to_string(), &mut new);
        new.extend_from_slice(b" anchor=");
        attribute_value(&note.anchor.to_string(), &mut new);
        new.push(b'>');
        xstring(&note.text.encode_utf16().collect::<Vec<_>>(), &mut new);
        new.extend_from_slice(b"</note>");
    }
    append_section(
        &mut splice,
        original,
        &mut new_sections,
        "notes",
        index.notes,
        &new,
    );
    write_skin(part, &index, original, &mut splice, &mut new_sections);
    write_trail(part, &index, original, &mut splice, &mut new_sections);
    write_documents(part, &index, original, &mut splice, &mut new_sections)?;
    if root.is_empty() {
        let mut open = root.rebuilt(&[("model", Some(&digest))], new_sections.is_empty());
        if !new_sections.is_empty() {
            open.extend_from_slice(&new_sections);
            open.extend_from_slice(b"</");
            open.extend_from_slice(root.qualified_name());
            open.push(b'>');
        }
        splice.replace(index.root, &open);
    } else if !new_sections.is_empty() {
        insert(
            &mut splice,
            original,
            index.root,
            index.root_close,
            &new_sections,
        );
    }
    Ok(Some(crate::CustomXmlItem {
        namespace: VIEW_PART_NAMESPACE.to_owned(),
        content: splice.finish(original),
    }))
}

fn append_section(
    splice: &mut PartEdits,
    original: &[u8],
    sections: &mut Vec<u8>,
    name: &str,
    existing: Option<(Span, usize)>,
    new: &[u8],
) {
    if new.is_empty() {
        return;
    }
    if let Some((start, close)) = existing {
        insert(splice, original, start, close, new);
    } else {
        sections.extend_from_slice(format!("<{name} xmlns=\"{VIEW_PART_NAMESPACE}\">").as_bytes());
        sections.extend_from_slice(new);
        sections.extend_from_slice(format!("</{name}>").as_bytes());
    }
}

fn write_skin(
    part: &ViewPart,
    index: &Index,
    original: &[u8],
    edits: &mut PartEdits,
    new_sections: &mut Vec<u8>,
) {
    match (part.skin(), &index.skin) {
        (Some(skin), Some(stored))
            if skin.id != stored.id || Some(skin.body.as_str()) != stored.body.as_deref() =>
        {
            let tag = RawTag::parse(&original[stored.start.0..stored.start.1]);
            let mut bytes = tag.rebuilt(&[("id", Some(&skin.id))], false);
            json_text(&skin.body, tag.qualified_name(), &mut bytes);
            edits.replace(stored.whole, &bytes);
        }
        (Some(skin), None) => {
            let mut bytes = b"<skin xmlns=".to_vec();
            attribute_value(VIEW_PART_NAMESPACE, &mut bytes);
            bytes.extend_from_slice(b" id=");
            attribute_value(&skin.id, &mut bytes);
            bytes.push(b'>');
            json_text(&skin.body, b"skin", &mut bytes);
            append_section(edits, original, new_sections, "skins", index.skins, &bytes);
        }
        (None, Some(stored)) if stored.body.is_some() => edits.replace(stored.whole, &[]),
        _ => {}
    }
}

fn write_documents(
    part: &ViewPart,
    index: &Index,
    original: &[u8],
    edits: &mut PartEdits,
    new_sections: &mut Vec<u8>,
) -> Result<(), super::SaveRefusal> {
    for stored in index.known_documents.values() {
        let Some(document) = part.document(stored.document.id) else {
            edits.replace(stored.whole, &[]);
            continue;
        };
        if document != &stored.document {
            let tag = RawTag::parse(&original[stored.start.0..stored.start.1]);
            let sheet = document.sheet.map(|sheet| sheet.get().to_string());
            let mut bytes = tag.rebuilt(
                &[
                    ("view", Some(&document.view)),
                    ("schema", Some(&document.schema.to_string())),
                    ("sheet_key", sheet.as_deref()),
                ],
                false,
            );
            json_text(&document.body, tag.qualified_name(), &mut bytes);
            edits.replace(stored.whole, &bytes);
        }
    }
    let mut new = Vec::new();
    for document in part
        .documents()
        .filter(|doc| !index.known_documents.contains_key(&doc.id))
    {
        if index.document_ids.contains(&document.id) {
            return Err(super::SaveRefusal::InvalidPart {
                part: VIEW_PART_NAMESPACE.to_owned(),
                detail: format!("a retained declaration already uses {}", document.id),
            });
        }
        let sheet = document.sheet.map(|sheet| sheet.get().to_string());
        new.extend_from_slice(b"<decl xmlns=");
        attribute_value(VIEW_PART_NAMESPACE, &mut new);
        for (key, value) in [
            ("id", Some(document.id.to_string())),
            ("view", Some(document.view.clone())),
            ("schema", Some(document.schema.to_string())),
            ("sheet_key", sheet),
        ] {
            if let Some(value) = value {
                new.push(b' ');
                new.extend_from_slice(key.as_bytes());
                new.push(b'=');
                attribute_value(&value, &mut new);
            }
        }
        new.push(b'>');
        json_text(&document.body, b"decl", &mut new);
    }
    append_section(
        edits,
        original,
        new_sections,
        "decls",
        index.declarations,
        &new,
    );
    Ok(())
}

fn json_text(body: &str, tag: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(quick_xml::escape::escape(body).as_bytes());
    out.extend_from_slice(b"</");
    out.extend_from_slice(tag);
    out.push(b'>');
}

/// A file can place its recognized sections in any order. Splice in source order after
/// collecting the replacements, leaving unknown attributes and neighboring elements intact.
#[derive(Default)]
struct PartEdits(Vec<(Span, Vec<u8>)>);

impl PartEdits {
    fn replace(&mut self, span: Span, bytes: &[u8]) {
        self.0.push((span, bytes.to_vec()));
    }

    fn finish(mut self, source: &[u8]) -> Vec<u8> {
        self.0.sort_by_key(|(span, _)| *span);
        let mut splice = Splice::new(source);
        for (span, bytes) in self.0 {
            splice.replace(span, &bytes);
        }
        splice.finish()
    }
}

struct StoredTrail {
    start: Span,
    close: usize,
    enabled: bool,
    dropped: u64,
    events: Vec<(ViewTrailEvent, Span)>,
}

fn trail_text(el: &XmlElement, attribute: &str) -> Option<String> {
    String::from_utf16(&strings::decode(el.attribute(attribute)?)).ok()
}

fn parse_trail_event(el: &XmlElement) -> Option<ViewTrailEvent> {
    let outcome = match el.attribute("outcome")? {
        "accepted" => ViewTrailOutcome::Accepted,
        "rejected" => ViewTrailOutcome::Rejected,
        "undone" => ViewTrailOutcome::Undone,
        _ => return None,
    };
    Some(ViewTrailEvent {
        timestamp_millis: el.attribute("timestamp_millis")?.parse().ok()?,
        agent: trail_text(el, "agent")?,
        proposal: trail_text(el, "proposal")?,
        unit: trail_text(el, "unit")?,
        intent: trail_text(el, "intent")?,
        targets: Vec::new(),
        outcome,
    })
}

fn trail_event_bytes(event: &ViewTrailEvent, bytes: &mut Vec<u8>) {
    let outcome = match event.outcome {
        ViewTrailOutcome::Accepted => "accepted",
        ViewTrailOutcome::Rejected => "rejected",
        ViewTrailOutcome::Undone => "undone",
    };
    bytes.extend_from_slice(b"<event xmlns=");
    attribute_value(VIEW_PART_NAMESPACE, bytes);
    for (field, value) in [
        (
            "timestamp_millis",
            event.timestamp_millis.to_string().as_str(),
        ),
        ("agent", event.agent.as_str()),
        ("proposal", event.proposal.as_str()),
        ("unit", event.unit.as_str()),
        ("intent", event.intent.as_str()),
        ("outcome", outcome),
    ] {
        bytes.push(b' ');
        bytes.extend_from_slice(field.as_bytes());
        bytes.push(b'=');
        xstring_attribute(&value.encode_utf16().collect::<Vec<_>>(), bytes);
    }
    bytes.push(b'>');
    for target in &event.targets {
        bytes.extend_from_slice(b"<target ref=");
        xstring_attribute(&target.encode_utf16().collect::<Vec<_>>(), bytes);
        bytes.extend_from_slice(b"/>");
    }
    bytes.extend_from_slice(b"</event>");
}

fn write_trail(
    part: &ViewPart,
    index: &Index,
    original: &[u8],
    edits: &mut PartEdits,
    new_sections: &mut Vec<u8>,
) {
    let Some(trail) = part.trail() else {
        return;
    };
    let enabled = if trail.enabled { "true" } else { "false" };
    let dropped = trail.dropped.to_string();
    let mut appended = Vec::new();
    let Some(stored) = &index.trail else {
        new_sections.extend_from_slice(b"<trail xmlns=");
        attribute_value(VIEW_PART_NAMESPACE, new_sections);
        new_sections.extend_from_slice(b" enabled=");
        attribute_value(enabled, new_sections);
        new_sections.extend_from_slice(b" dropped=");
        attribute_value(&dropped, new_sections);
        new_sections.push(b'>');
        for event in trail.events() {
            trail_event_bytes(event, new_sections);
        }
        new_sections.extend_from_slice(b"</trail>");
        return;
    };
    // The retained recognised events are a suffix of the recorded timeline.
    let overlap = (0..=stored.events.len().min(trail.events().len()))
        .rev()
        .find(|count| {
            stored.events[stored.events.len() - count..]
                .iter()
                .map(|(event, _)| event)
                .eq(trail.events()[..*count].iter())
        })
        .unwrap_or(0);
    for (_, span) in &stored.events[..stored.events.len() - overlap] {
        edits.replace(*span, &[]);
    }
    for event in &trail.events()[overlap..] {
        trail_event_bytes(event, &mut appended);
    }
    let attributes_changed = stored.enabled != trail.enabled || stored.dropped != trail.dropped;
    let tag = RawTag::parse(&original[stored.start.0..stored.start.1]);
    if tag.is_empty() && !appended.is_empty() {
        let mut open = tag.rebuilt(
            &[("enabled", Some(enabled)), ("dropped", Some(&dropped))],
            false,
        );
        open.extend_from_slice(&appended);
        open.extend_from_slice(b"</");
        open.extend_from_slice(tag.qualified_name());
        open.push(b'>');
        edits.replace(stored.start, &open);
    } else {
        if attributes_changed {
            edits.replace(
                stored.start,
                &tag.rebuilt(
                    &[("enabled", Some(enabled)), ("dropped", Some(&dropped))],
                    tag.is_empty(),
                ),
            );
        }
        if !appended.is_empty() {
            edits.replace((stored.close, stored.close), &appended);
        }
    }
}
