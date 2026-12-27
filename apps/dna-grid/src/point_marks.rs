use calc_skin::{
    Stamp, TableInfo,
    grid::{Area, Key, Sheet},
};
use dna_formula_ui::{
    editor::{draft_grid_references, replace_text},
    formula_field::FormulaAssist,
};
use dna_kit::{Session, formula_bar::ReferenceBadge};
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys::Element};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Mark {
    area: Area,
    slot: usize,
    current: bool,
    span: (usize, usize),
    spelling: Option<ReferenceSpelling>,
}

impl Mark {
    pub(super) fn area(&self) -> Area {
        self.area
    }
}

struct Drag {
    pointer: i32,
    grabbed: Key,
    fixed: Option<Key>,
    original: Mark,
    preview: Area,
    at: Key,
    text: String,
    stamp: Stamp,
    editor: FormulaAssist,
}

#[derive(Clone, Copy)]
struct ReferenceDrag(RwSignal<Option<Drag>, LocalStorage>);

impl Default for ReferenceDrag {
    fn default() -> Self {
        Self(RwSignal::new_local(None))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct EndpointSpelling {
    fixed_row: bool,
    fixed_column: bool,
}

impl EndpointSpelling {
    fn read(text: &str, at: Key) -> Option<Self> {
        let text = text.trim();
        if calc_skin::address::parse_address(text) != Some((at.2, at.3)) {
            return None;
        }
        let fixed_column = text.starts_with('$');
        let fixed_row = text.strip_prefix('$').unwrap_or(text).contains('$');
        Some(Self {
            fixed_row,
            fixed_column,
        })
    }

    fn write(self, at: Key) -> String {
        let column = if self.fixed_column { "$" } else { "" };
        let row = if self.fixed_row { "$" } else { "" };
        format!(
            "{column}{}{row}{}",
            calc_skin::address::column_letters(at.3),
            at.2
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ReferenceSpelling {
    qualifier_units: usize,
    first: EndpointSpelling,
    last: Option<EndpointSpelling>,
}

impl ReferenceSpelling {
    fn read(text: &[u16], span: (usize, usize), Area(first, last): Area, at: Key) -> Option<Self> {
        if (first.2, last.2) == (1, super::LAST_ROW)
            || (first.3, last.3) == (1, super::LAST_COLUMN)
        {
            return None;
        }
        let source = String::from_utf16_lossy(text.get(span.0..span.1)?);
        let (qualifier_units, coordinates) = source
            .rsplit_once('!')
            .map_or((0, source.as_str()), |(qualifier, coordinates)| {
                (qualifier.encode_utf16().count() + 1, coordinates)
            });
        if qualifier_units == 0 && (first.0, first.1) != (at.0, at.1) {
            return None;
        }
        let (first_text, last_text) = coordinates
            .split_once(':')
            .map_or((coordinates, None), |(first, last)| (first, Some(last)));
        let first_style = EndpointSpelling::read(first_text, first)?;
        let last_style = match last_text {
            Some(last_text) => Some(EndpointSpelling::read(last_text, last)?),
            None if first == last => None,
            None => return None,
        };
        Some(Self {
            qualifier_units,
            first: first_style,
            last: last_style,
        })
    }

    fn write(self, Area(first, last): Area) -> String {
        let start = self.first.write(first);
        if first == last && self.last.is_none() {
            start
        } else {
            format!("{start}:{}", self.last.unwrap_or(self.first).write(last))
        }
    }
}

pub(super) fn draft_marks(
    session: Session,
    caret: usize,
    tables: &[TableInfo],
    spills: &[Area],
    pointed_name: Option<((usize, usize), Area)>,
) -> Vec<Mark> {
    let Some(draft) = session.edit() else {
        // Cells picked for a macro's Application.InputBox.
        let picked = session.local::<dna_kit::range_pick::RangePick>().areas().into_iter();
        return picked.map(|area| Mark { area, slot: 0, current: true, span: (0, 0), spelling: None }).collect();
    };
    if !calc_skin::drafts_formula(&draft.text) {
        return Vec::new();
    }
    let sheets: Vec<_> = session
        .summary()
        .into_iter()
        .flat_map(|book| book.sheets)
        .map(|sheet| (sheet.sheet, sheet.name))
        .collect();
    let references = draft_grid_references(&draft.text, draft.at, &sheets, tables, spills, pointed_name);
    let current = references
        .iter()
        .position(|(span, _)| (span.start..=span.end()).contains(&caret));
    let text: Vec<_> = draft.text.encode_utf16().collect();
    let preview = session.mounted::<ReferenceDrag>().0.with(|current| {
        current
            .as_ref()
            .filter(|drag| drag.at == draft.at && drag.text == draft.text)
            .map(|drag| (drag.original, drag.preview))
    });
    references
        .into_iter()
        .enumerate()
        .flat_map(|(index, (span, areas))| {
            let span = (span.start, span.end());
            let single = areas.len() == 1;
            let text = text.as_slice();
            areas.into_iter().map(move |area| Mark {
                area: preview
                    .filter(|(original, _)| original.span == span && original.area == area)
                    .map_or(area, |(_, destination)| destination),
                slot: index % 5,
                current: Some(index) == current,
                span,
                spelling: single
                    .then(|| ReferenceSpelling::read(text, span, area, draft.at))
                    .flatten(),
            })
        })
        .collect()
}

pub(super) fn begin(
    session: Session,
    editor: FormulaAssist,
    grabbed: Key,
    viewport: &Element,
    event: &leptos::ev::PointerEvent,
    marks: &[Mark],
) -> bool {
    if dna_kit::mac::control_held(&event)
        || event.shift_key()
        || event.alt_key()
        || event.meta_key()
        || !editor.has_focus()
    {
        return false;
    }
    let Some(handle) = event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
        .and_then(|node| {
            node.closest("[data-reference-edge], [data-reference-corner]")
                .ok()
                .flatten()
        })
    else {
        return false;
    };
    let Some(start) = handle
        .get_attribute("data-reference-start")
        .and_then(|start| start.parse::<usize>().ok())
    else {
        return false;
    };
    let Some((draft, stamp)) = session.edit().zip(session.stamp()) else {
        return false;
    };
    let Some(&original) = marks.iter().find(|mark| {
        mark.spelling.is_some()
            && mark.span.0 == start
            && super::contains_cell(&[mark.area], grabbed)
    }) else {
        return false;
    };
    let pointer = event.pointer_id();
    if viewport.set_pointer_capture(pointer).is_err() {
        return false;
    }
    session.mounted::<ReferenceDrag>().0.set(Some(Drag {
        pointer,
        grabbed,
        fixed: handle
            .has_attribute("data-reference-corner")
            .then(|| original.area.opposite(grabbed)),
        original,
        preview: original.area,
        at: draft.at,
        text: draft.text,
        stamp,
        editor,
    }));
    event.prevent_default();
    true
}

fn still_editing(session: Session, drag: &Drag) -> bool {
    session.stamp().is_some_and(|stamp| {
        (stamp.workbook, stamp.model) == (drag.stamp.workbook, drag.stamp.model)
    }) && session
        .edit()
        .is_some_and(|draft| draft.at == drag.at && draft.text == drag.text)
        && drag.editor.has_focus()
}

fn destination(drag: &Drag, at: Key) -> Area {
    if let Some(fixed) = drag.fixed {
        return super::rectangle(fixed, at);
    }
    let Area(first, last) = drag.original.area;
    let offset = |current, grabbed, first, last, limit| {
        (i64::from(current) - i64::from(grabbed))
            .clamp(1 - i64::from(first), i64::from(limit) - i64::from(last))
    };
    let rows = offset(at.2, drag.grabbed.2, first.2, last.2, super::LAST_ROW);
    let columns = offset(at.3, drag.grabbed.3, first.3, last.3, super::LAST_COLUMN);
    Area(
        super::step(first, rows, columns),
        super::step(last, rows, columns),
    )
}

/// Whether the outline of a reference is dragged with this pointer.
pub(super) fn held(session: Session, event: &leptos::ev::PointerEvent) -> bool {
    event.buttons() & 1 != 0 && session.mounted::<ReferenceDrag>().0
        .with_untracked(|drag| drag.as_ref().is_some_and(|drag| drag.pointer == event.pointer_id()))
}

pub(super) fn move_border(session: Session, event: &leptos::ev::PointerEvent) -> bool {
    let state = session.mounted::<ReferenceDrag>().0;
    let Some((sheet, valid)) = state.with_untracked(|drag| {
        drag.as_ref()
            .filter(|drag| drag.pointer == event.pointer_id())
            .map(|drag| {
                (
                    Sheet(drag.grabbed.0, drag.grabbed.1),
                    still_editing(session, drag),
                )
            })
    }) else {
        return false;
    };
    if !valid {
        state.set(None);
        return true;
    }
    if let Some(at) = super::pointer_cell(session, event, sheet) {
        state.update(|drag| {
            if let Some(drag) = drag {
                drag.preview = destination(drag, at);
            }
        });
    }
    true
}

pub(super) fn finish(session: Session, event: &leptos::ev::PointerEvent, apply: bool) -> bool {
    let state = session.mounted::<ReferenceDrag>().0;
    let Some(drag) = state
        .try_update(|drag| {
            drag.as_ref()
                .is_some_and(|drag| drag.pointer == event.pointer_id())
                .then(|| drag.take())
                .flatten()
        })
        .flatten()
    else {
        return false;
    };
    let sheet = Sheet(drag.grabbed.0, drag.grabbed.1);
    if apply
        && still_editing(session, &drag)
        && let Some(at) = super::pointer_cell(session, event, sheet)
    {
        let to = destination(&drag, at);
        if to != drag.original.area
            && let Some(spelling) = drag.original.spelling
        {
            let (start, end) = drag.original.span;
            let (text, caret) = replace_text(
                &drag.text,
                start + spelling.qualifier_units,
                end,
                &spelling.write(to),
            );
            let Area(first, last) = to;
            drag.editor.place_reference_range(
                text, (start, end), caret, (first.2, first.3, last.2, last.3),
            );
        }
    }
    true
}

pub(super) fn clear_drag(session: Session) {
    session.mounted::<ReferenceDrag>().0.try_set(None);
}

const CORNERS: [&str; 5] = ["①", "②", "③", "④", "⑤"];

pub(super) fn sheet_badges(marks: &[Mark]) -> Vec<ReferenceBadge> {
    let mut badges = BTreeMap::<_, ReferenceBadge>::new();
    for &Mark {
        area: Area(first, _),
        slot,
        current,
        ..
    } in marks
    {
        badges
            .entry((first.0, first.1, slot))
            .and_modify(|badge| badge.current |= current)
            .or_insert(ReferenceBadge {
                sheet: Sheet(first.0, first.1),
                slot,
                label: CORNERS[slot],
                current,
            });
    }
    badges.into_values().collect()
}

pub(super) fn cell_marks(cell: Key, marks: &[Mark]) -> AnyView {
    marks.iter().copied().filter_map(|Mark { area: Area(first, last), slot, current, span, spelling }| {
        let movable = spelling.is_some();
        // Cells for a box have no number: there is one reference only.
        let picked = span == (0, 0);
        if (cell.0, cell.1) != (first.0, first.1)
            || !(first.2..=last.2).contains(&cell.2)
            || !(first.3..=last.3).contains(&cell.3)
        {
            return None;
        }
        let (top, end) = (cell.2 == first.2, cell.3 == last.3);
        let (bottom, start) = (cell.2 == last.2, cell.3 == first.3);
        if !(top || bottom || start || end) {
            return None;
        }
        Some(view! {
            <span class="dna-formula-reference" data-dnacalc="formula-reference"
                data-slot=slot data-active=current.to_string() data-label=(top && start && !picked).then_some(CORNERS[slot])
                class:dna-formula-reference-top=top class:dna-formula-reference-bottom=bottom
                class:dna-formula-reference-start=start class:dna-formula-reference-end=end
                aria-hidden="true">
                {[
                    (top, "top"), (bottom, "bottom"), (start, "start"), (end, "end"),
                ].into_iter().filter_map(|(visible, edge)| (movable && visible).then(|| view! {
                    <span class="dna-formula-reference-grab" data-reference-edge=edge
                        data-reference-start=span.0></span>
                })).collect_view()}
                        {[
                            (top && start, "top-start"), (top && end, "top-end"),
                            (bottom && start, "bottom-start"), (bottom && end, "bottom-end"),
                        ].into_iter().filter_map(|(visible, corner)| (movable && visible).then(|| view! {
                            <span class="dna-formula-reference-corner" data-reference-corner=corner
                                data-reference-start=span.0></span>
                        })).collect_view()}
                    </span>
        })
    }).collect_view().into_any()
}
