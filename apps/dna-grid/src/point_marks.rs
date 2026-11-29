use calc_skin::grid::{Area, Key, Sheet};
use dna_formula_ui::editor::draft_grid_references;
use dna_kit::{Session, formula_bar::ReferenceBadge};
use leptos::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Mark {
    area: Area,
    slot: usize,
    current: bool,
}

pub(super) fn draft_marks(session: Session, caret: usize) -> Vec<Mark> {
    let Some(draft) = session.edit() else {
        return Vec::new();
    };
    if !draft.text.trim_start().starts_with('=') {
        return Vec::new();
    }
    let sheets: Vec<_> = session.summary().into_iter().flat_map(|book| book.sheets)
        .map(|sheet| (sheet.sheet, sheet.name)).collect();
    let references = draft_grid_references(&draft.text, draft.at, &sheets);
    let current = references.iter().position(|(span, _)| (span.start..=span.end()).contains(&caret));
    references.into_iter().enumerate()
        .flat_map(|(index, (_, areas))| areas.into_iter().map(move |area| Mark {
            area,
            slot: index % 5,
            current: Some(index) == current,
        }))
        .collect()
}

const CORNERS: [&str; 5] = ["①", "②", "③", "④", "⑤"];

pub(super) fn sheet_badges(marks: &[Mark]) -> Vec<ReferenceBadge> {
    let mut badges = BTreeMap::<_, ReferenceBadge>::new();
    for &Mark { area: Area(first, _), slot, current } in marks {
        badges.entry((first.0, first.1, slot))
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
    marks.iter().copied().filter_map(|Mark { area: Area(first, last), slot, current }| {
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
                data-slot=slot data-active=current.to_string() data-label=(top && start).then_some(CORNERS[slot])
                class:dna-formula-reference-top=top class:dna-formula-reference-bottom=bottom
                class:dna-formula-reference-start=start class:dna-formula-reference-end=end
                aria-hidden="true"></span>
        })
    }).collect_view().into_any()
}
