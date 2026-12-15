//! Create Names from Selection reviews the names and their worksheet ranges as one edit.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::{Area, Key};
use calc_skin::{
    Change, Coverage, Interest, ModelChange, NameChange, NameScope, Provenance, RawValue, Refusal,
    address, query,
};
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

const TOP: FieldId = "create-names.top";
const LEFT: FieldId = "create-names.left";
const BOTTOM: FieldId = "create-names.bottom";
const RIGHT: FieldId = "create-names.right";
const STAGE: FieldId = "create-names.stage";

pub(super) static FAMILY: Family = Family {
    id: "create-names",
    command: "classic.create-names",
    label: "Create Names from Selection",
    chords: &["Ctrl+Shift+F3"],
    when: "mode:ready && writable",
    target,
    spec: |_| Spec {
        id: "create-names",
        title: "Create Names from Selection",
        accept: "OK",
        tabs: vec![Tab {
            id: "create-names",
            label: "Create Names from Selection",
            fields: vec![
                Field::new(TOP, "&Top row", Kind::Check),
                Field::new(LEFT, "&Left column", Kind::Check),
                Field::new(BOTTOM, "&Bottom row", Kind::Check),
                Field::new(RIGHT, "&Right column", Kind::Check),
            ],
        }],
    },
    begin,
    poll,
    end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |session, state, id| {
        if id == STAGE
            && let Err(reason) = stage(session, state)
        {
            crate::dialog::say(session, crate::refusal_text(reason.clone()));
            session.refuse(reason);
        }
    },
    custom: Family::no_custom,
    commit: |_, _| Ok(Commit::Press(STAGE)),
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Headers(RwSignal<Option<Watch<query::Cells>>>);

fn invalid(reason: impl Into<String>) -> Refusal {
    Refusal::Invalid {
        reason: reason.into(),
    }
}

fn target(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    match target.areas.as_slice() {
        [Area(first, last)] if first != last => Ok(target),
        _ => Err("Select a rectangle with headers and cells to name.".into()),
    }
}

fn begin(session: Session, target: &Target) {
    let Area(first, last) = target.areas[0];
    let Key(slot, generation, top, left) = first;
    let Key(_, _, bottom, right) = last;
    let at = |row, column| Key(slot, generation, row, column);
    let interest = Interest::Areas(vec![
        Area(first, at(top, right)),
        Area(first, at(bottom, left)),
        Area(at(bottom, left), last),
        Area(at(top, right), last),
    ]);
    session
        .local::<Headers>()
        .0
        .set(Some(session.watch(query::Cells { interest })));
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Headers>().0.get() else {
        return Live::Loading;
    };
    match session.read(watch) {
        Live::Ready(answer) if answer.coverage == Coverage::Complete => {
            let Area(first, last) = target.areas[0];
            let top = first.2 < last.2
                && answer.body.cells.iter().any(|cell| {
                    cell.at.2 == first.2
                        && matches!(cell.shown.value, RawValue::Text(ref text) if !text.is_empty())
                });
            state.set_flag(TOP, top);
            state.set_flag(LEFT, !top && first.3 < last.3);
            Live::Ready(())
        }
        Live::Ready(_) => Live::Refused(invalid("Select fewer headers to create names.")),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn end(session: Session) {
    let headers = session.local::<Headers>().0;
    if let Some(watch) = headers.try_update(Option::take).flatten() {
        session.unwatch(watch);
    }
}

fn selected_headers(target: &Target, state: &State) -> Result<Vec<(Key, Area)>, Refusal> {
    let Area(first, last) = target.areas[0];
    let Key(slot, generation, top, left) = first;
    let Key(_, _, bottom, right) = last;
    let chosen = |id| state.flag(id) == Some(true);
    let data_top = top + u32::from(chosen(TOP));
    let data_left = left + u32::from(chosen(LEFT));
    let data_bottom = bottom - u32::from(chosen(BOTTOM));
    let data_right = right - u32::from(chosen(RIGHT));
    if data_top > data_bottom || data_left > data_right {
        return Err(invalid(
            "Leave at least one row and column for the named cells.",
        ));
    }
    let at = |row, column| Key(slot, generation, row, column);
    let mut headers = Vec::new();
    for (id, row) in [(TOP, top), (BOTTOM, bottom)] {
        if chosen(id) {
            for column in data_left..=data_right {
                headers.push((
                    at(row, column),
                    Area(at(data_top, column), at(data_bottom, column)),
                ));
            }
        }
    }
    for (id, column) in [(LEFT, left), (RIGHT, right)] {
        if chosen(id) {
            for row in data_top..=data_bottom {
                headers.push((
                    at(row, column),
                    Area(at(row, data_left), at(row, data_right)),
                ));
            }
        }
    }
    Ok(headers)
}

fn header_name(value: &RawValue) -> Result<Option<String>, Refusal> {
    let unsupported = || Refusal::NotModelled {
        owner: "dc-s2xup".into(),
        what: "Creating names from headers that need Excel name normalization".into(),
    };
    let RawValue::Text(units) = value else {
        return if matches!(value, RawValue::Blank) {
            Ok(None)
        } else {
            Err(unsupported())
        };
    };
    let name = String::from_utf16(units).map_err(|_| unsupported())?;
    if name.is_empty() {
        return Ok(None);
    }
    if !plain_header(&name) {
        return Err(unsupported());
    }
    Ok(Some(name))
}

pub(super) fn plain_header(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '_' | '\\'))
        && characters.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
}

fn stage(session: Session, state: &State) -> Result<(), Refusal> {
    let target =
        crate::dialog::target(session).ok_or_else(|| invalid("Select worksheet headers first."))?;
    let watch = session
        .local::<Headers>()
        .0
        .get_untracked()
        .ok_or_else(|| invalid("The headers are unavailable."))?;
    let Live::Ready(answer) = session.read(watch) else {
        return Err(invalid("The headers are unavailable."));
    };
    if answer.coverage != Coverage::Complete
        || answer.stamp.workbook != target.workbook
        || answer.stamp.model != target.revision
    {
        return Err(invalid(
            "The worksheet changed. Reopen Create Names from Selection.",
        ));
    }
    let sheet = session
        .summary()
        .and_then(|summary| {
            summary
                .sheets
                .into_iter()
                .find(|sheet| sheet.sheet == target.sheet)
        })
        .ok_or_else(|| invalid("The worksheet is unavailable."))?;
    let sheet = address::quoted_sheet(&sheet.name);
    let cells: BTreeMap<_, _> = answer
        .body
        .cells
        .into_iter()
        .map(|cell| (cell.at, cell.shown))
        .collect();
    let address = |at: Key| format!("${}${}", address::column_letters(at.3), at.2);
    let mut names = BTreeSet::new();
    let mut changes = Vec::new();
    for (header, Area(first, last)) in selected_headers(&target, state)? {
        let Some(cell) = cells.get(&header) else {
            continue;
        };
        if !matches!(
            cell.provenance,
            Provenance::Literal | Provenance::Calculated { .. } | Provenance::Empty
        ) {
            return Err(invalid("Calculate the headers before creating names."));
        }
        let Some(name) = header_name(&cell.value)? else {
            continue;
        };
        if !names.insert(name.to_lowercase()) {
            return Err(invalid("Use a distinct name for each header."));
        }
        let mut formula = format!("={sheet}!{}", address(first));
        if first != last {
            formula.push(':');
            formula.push_str(&address(last));
        }
        changes.push(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name, formula, comment: None },
        });
    }
    let mut changes = changes.into_iter();
    let first = changes
        .next()
        .ok_or_else(|| invalid("Choose a side with at least one text header."))?;
    let mut batch = target.batch("Create Names from Selection", first);
    batch.changes.extend(changes.map(Change::Model));
    crate::dialog::complete(session, Commit::Review(batch)).map_err(invalid)
}
