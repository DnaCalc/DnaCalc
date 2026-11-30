//! Paste Name leaves the worksheet draft open and inserts a name at its original caret.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::{InventoryItem, InventoryKind, NameScope, query};
use leptos::prelude::*;

const NAME: FieldId = "paste-name.name";

pub(super) static FAMILY: Family = Family {
    id: "paste-name",
    command: "classic.paste-name",
    label: "Paste Name",
    chords: &["F3"],
    when: "editing && !mode:enter && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "paste-name",
        title: "Paste Name",
        accept: "OK",
        tabs: vec![Tab {
            id: "paste-name",
            label: "Paste Name",
            fields: vec![Field::new(NAME, "&Paste name:", Kind::List(Vec::new(), 8))],
        }],
    },
    begin,
    poll,
    end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: Family::no_custom,
    commit: |state, _| {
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
            let mut names: Vec<_> = answer
                .body
                .into_iter()
                .filter_map(|item| match item {
                    InventoryItem::Name {
                        name,
                        scope,
                        hidden: false,
                        ..
                    } if scope == NameScope::Workbook
                        || scope == NameScope::Sheet(target.sheet) =>
                    {
                        Some(name)
                    }
                    _ => None,
                })
                .collect();
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
            let first = names.first().cloned();
            state.set_choices(
                NAME,
                names
                    .into_iter()
                    .map(|name| Choice::new(name.clone(), name))
                    .collect(),
            );
            if let Some(first) = first {
                state.set_choice(NAME, first);
            }
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn end(session: Session) {
    let watch = session.local::<Inventory>().0;
    if let Some(watch) = watch.try_update(Option::take).flatten() {
        session.unwatch(watch);
    }
}
