//! Paste Name leaves the worksheet draft open and inserts a name at its original caret.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::{Area, Key};
use calc_skin::{
    Change, Coverage, InventoryItem, InventoryKind, ModelChange, NameScope, RawValue, query,
};
use leptos::prelude::*;

const NAME: FieldId = "paste-name.name";
const PASTE_LIST: FieldId = "paste-name.list";

pub(super) static FAMILY: Family = Family {
    id: "paste-name",
    command: "classic.paste-name",
    label: "Paste Name",
    chords: &["F3"],
    when: "!mode:object && !mode:key-tips && !mode:enter && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "paste-name",
        title: "Paste Name",
        accept: "OK",
        tabs: vec![Tab {
            id: "paste-name",
            label: "Paste Name",
            fields: vec![
                Field::new(NAME, "&Paste name:", Kind::List(Vec::new(), 8)),
                Field::new(PASTE_LIST, "Paste &List", Kind::Button),
            ],
        }],
    },
    begin,
    poll,
    end,
    enabled: |state, id| id != PASTE_LIST || state.flag(PASTE_LIST) == Some(true),
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |session, state, id| {
        if id == PASTE_LIST
            && state.flag(PASTE_LIST) == Some(true)
            && let Err(message) = paste_list(session)
        {
            crate::dialog::say(session, message);
        }
    },
    custom: Family::no_custom,
    commit: |state, _| {
        if state.flag(PASTE_LIST) == Some(true) {
            return Err("Use Paste List to write the name list.".into());
        }
        state
            .choice(NAME)
            .map(|name| Commit::InsertDraft(name.to_owned()))
            .ok_or_else(|| "Choose a defined name.".into())
    },
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Inventory(RwSignal<Option<Watch<query::Inventory>>>);

fn begin(session: Session, _: &Target) {
    let watch = session.watch(query::Inventory {
        kinds: vec![InventoryKind::Names],
    });
    session.local::<Inventory>().0.set(Some(watch));
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Inventory>().0.get() else {
        return Live::Loading;
    };
    match session.read(watch) {
        Live::Ready(answer) => {
            let names = names_on_sheet(answer.body, target);
            let first = names.first().map(|(name, _)| name.clone());
            state.set_choices(
                NAME,
                names
                    .into_iter()
                    .map(|(name, _)| Choice::new(name.clone(), name))
                    .collect(),
            );
            if let Some(first) = first {
                state.set_choice(NAME, first);
            }
            state.set_flag(
                PASTE_LIST,
                session.edit().is_none() && !state.list_choices(NAME).is_empty(),
            );
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn names_on_sheet(items: Vec<InventoryItem>, target: &Target) -> Vec<(String, String)> {
    let mut names: Vec<_> = items
        .into_iter()
        .filter_map(|item| match item {
            InventoryItem::Name {
                name,
                formula,
                scope,
                hidden: false,
                ..
            } if scope == NameScope::Workbook || scope == NameScope::Sheet(target.sheet) => {
                Some((name, formula, scope == NameScope::Workbook))
            }
            _ => None,
        })
        .collect();
    names.sort_by_key(|(name, _, workbook)| (name.to_lowercase(), *workbook));
    names.dedup_by(|(left, _, _), (right, _, _)| left.eq_ignore_ascii_case(right));
    names
        .into_iter()
        .map(|(name, formula, _)| (name, formula))
        .collect()
}

fn paste_list(session: Session) -> Result<(), String> {
    if session.edit().is_some() {
        return Err("Finish the cell draft before pasting a name list.".into());
    }
    let target = crate::dialog::target(session).ok_or("Select a worksheet cell first.")?;
    let watch = session
        .local::<Inventory>()
        .0
        .get_untracked()
        .ok_or("The defined names are unavailable.")?;
    let Live::Ready(answer) = session.read(watch) else {
        return Err("The defined names are unavailable.".into());
    };
    if answer.coverage != Coverage::Complete
        || answer.stamp.workbook != target.workbook
        || answer.stamp.model != target.revision
    {
        return Err("The full list of names is unavailable. Reopen Paste Name.".into());
    }
    let names = names_on_sheet(answer.body, &target);
    let Key(slot, generation, row, column) = target.active;
    let rows = u32::try_from(names.len()).map_err(|_| "The list is too large.")?;
    let last = row
        .checked_add(rows.saturating_sub(1))
        .ok_or("The list is too large.")?;
    if Key(slot, generation, last, column + 1).cell().is_none() {
        return Err("The names extend beyond the worksheet.".into());
    }
    let mut entries = names
        .into_iter()
        .zip(row..)
        .flat_map(|((name, formula), row)| {
            [(column, name), (column + 1, formula)].map(move |(column, text)| {
                let at = Key(slot, generation, row, column);
                ModelChange::EnterLiteral {
                    at,
                    areas: vec![Area(at, at)],
                    value: RawValue::Text(text.encode_utf16().collect()),
                }
            })
        });
    let first = entries
        .next()
        .ok_or("There are no defined names to paste.")?;
    let mut batch = target.batch("Paste Name List", first);
    batch.changes.extend(entries.map(Change::Model));
    crate::dialog::complete(session, Commit::Edit(batch))
}

fn end(session: Session) {
    let watch = session.local::<Inventory>().0;
    if let Some(watch) = watch.try_update(Option::take).flatten() {
        session.unwatch(watch);
    }
}
