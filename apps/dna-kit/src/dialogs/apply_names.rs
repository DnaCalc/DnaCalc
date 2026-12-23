//! Apply Names: the names that take the place of references in the selected formulas.

use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::{Area, Key};
use calc_skin::{InventoryKind, ModelChange, query};
use leptos::prelude::*;

const NAMES: FieldId = "apply-names.names";
const APPLY: FieldId = "apply-names.apply";
const IGNORE: FieldId = "apply-names.ignore-relative";

pub(super) static FAMILY: Family = Family {
    id: "apply-names",
    command: "classic.apply-names",
    label: "Apply Names",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "apply-names",
        title: "Apply Names",
        accept: "OK",
        tabs: vec![Tab {
            id: "apply-names",
            label: "Apply Names",
            fields: vec![Field::new(NAMES, "", Kind::Custom), Field::new(IGNORE, "&Ignore Relative/Absolute", Kind::Check)],
        }],
    },
    begin,
    poll,
    end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
    custom: |session, _| {
        let local = session.local::<Local>();
        super::column_boxes("Apply names", "apply-names-name", Memo::new(move |_| local.names.get()), local.chosen)
    },
    commit: |_, _| Ok(Commit::Press(APPLY)),
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local {
    read: RwSignal<Option<Watch<query::Inventory>>>,
    names: RwSignal<Vec<String>>,
    /// Whether each name is applied.
    chosen: RwSignal<Vec<bool>>,
}

fn begin(session: Session, _: &Target) {
    let local = session.local::<Local>();
    local.names.set(Vec::new());
    local.read.set(Some(session.watch(query::Inventory { kinds: vec![InventoryKind::Names] })));
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let local = session.local::<Local>();
    let Some(watch) = local.read.get() else { return Live::Loading };
    match session.read(watch) {
        Live::Ready(answer) => {
            let names: Vec<_> = super::paste_name::names_on_sheet(answer.body, target.sheet).into_iter().map(|(name, _)| name).collect();
            if names.is_empty() {
                return Live::Refused(calc_skin::Refusal::Excel { reason: "There are no defined names.".into() });
            }
            local.chosen.set(vec![true; names.len()]);
            local.names.set(names);
            state.set_flag(IGNORE, true);
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn end(session: Session) {
    if let Some(watch) = session.local::<Local>().read.try_update(Option::take).flatten() {
        session.unwatch(watch);
    }
}

fn act(session: Session, state: &State, field: FieldId) {
    let Some(target) = (field == APPLY).then(|| dialog::target(session)).flatten() else { return };
    let local = session.local::<Local>();
    let chosen = local.chosen.get_untracked();
    let names: Vec<_> = local.names.get_untracked().into_iter().zip(chosen).filter(|(_, on)| *on).map(|(name, _)| name).collect();
    if names.is_empty() {
        return dialog::say(session, "Select one or more names.".into());
    }
    // One cell stands for the whole worksheet, as in Excel's other commands on formulas.
    let areas = match target.areas.as_slice() {
        [Area(first, last)] if first == last => {
            let Key(slot, generation, ..) = *first;
            vec![Area(Key(slot, generation, 1, 1), Key(slot, generation, 1_048_576, 16_384))]
        }
        areas => areas.to_vec(),
    };
    let absolute_only = state.flag(IGNORE) == Some(false);
    let commit = Commit::Edit(target.batch("Apply Names", ModelChange::ApplyNames { areas, names, absolute_only }));
    if let Err(reason) = dialog::complete(session, commit) {
        dialog::say(session, reason);
    }
}
