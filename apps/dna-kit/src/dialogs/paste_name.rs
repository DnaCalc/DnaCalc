//! Paste Name leaves the worksheet draft open and inserts a name at its original caret.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Seam, Session, ViewCommand, Watch};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Change, Coverage, InventoryItem, InventoryKind, ModelChange, NameScope, RawValue, StyleChoice, StyleChoices, query,
};
use dna_skin_runtime::commands::Args;
use leptos::prelude::*;
use serde_json::json;

/// Enters a name in the formula being typed, or starts a formula with it.
pub(crate) const USE: &str = "classic.use-name";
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
                Field::new(NAME, "&Paste name:", Kind::List(Vec::new(), 8)).accepts(),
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
    let watch = watch(session);
    session.local::<Inventory>().0.set(Some(watch));
}

pub(crate) fn watch(session: Session) -> Watch<query::Inventory> {
    session.watch(query::Inventory { kinds: vec![InventoryKind::Names] })
}

/// The names that a formula on the sheet can use, as the entries of Use in Formula.
pub(crate) fn choices(items: Vec<InventoryItem>, sheet: Sheet) -> StyleChoices {
    let names = names_on_sheet(items, sheet).into_iter();
    StyleChoices {
        chosen: None,
        styles: names
            .map(|(name, _)| StyleChoice { label: name.clone(), name, heading: String::new(), samples: Vec::new(), picture: None })
            .collect(),
    }
}

pub(super) fn command(view: &crate::view::Scope, session: Session) -> ViewCommand {
    ViewCommand::new(view, USE, "Use in Formula", &[], move |invocation| {
        let name = invocation.args.as_str().filter(|name| !name.is_empty()).ok_or("There are no defined names.")?;
        if !matches!(session.seam(), Seam::Idle) {
            return Err("Finish the current edit first.".into());
        }
        let start = format!("={name}");
        match session.draft_insertion() {
            Some(draft) => {
                let empty = session.edit().is_some_and(|edit| edit.text.is_empty());
                draft.insert(session, if empty { &start } else { name })
            }
            None => {
                let at = session.active().ok_or("Select a worksheet cell.")?;
                session.begin_edit(at, Some(start));
                Ok(())
            }
        }
    })
    .when(super::insert_function::WHEN)
    .args(Args::Schema(json!({ "type": "string" })))
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Inventory>().0.get() else {
        return Live::Loading;
    };
    match session.read(watch) {
        Live::Ready(answer) => {
            let names = names_on_sheet(answer.body, target.sheet);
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

pub(super) fn names_on_sheet(items: Vec<InventoryItem>, sheet: Sheet) -> Vec<(String, String)> {
    let mut names: Vec<_> = items
        .into_iter()
        .filter_map(|item| match item {
            InventoryItem::Name {
                name,
                formula,
                scope,
                hidden: false,
                ..
            } if scope == NameScope::Workbook || scope == NameScope::Sheet(sheet) => {
                Some((name, formula, scope == NameScope::Workbook))
            }
            _ => None,
        })
        .collect();
    // A name of the worksheet hides the workbook's name with the same spelling.
    names.sort_by_cached_key(|(name, _, workbook)| (calc_skin::names::fold_defined_name(name), *workbook));
    names.dedup_by(|(left, _, _), (right, _, _)| calc_skin::names::defined_names_equal(left, right));
    names.sort_by_cached_key(|(name, _, _)| name.to_lowercase());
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
        || target.changed_by(answer.stamp)
    {
        return Err("The full list of names is unavailable. Reopen Paste Name.".into());
    }
    let names = names_on_sheet(answer.body, target.sheet);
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
