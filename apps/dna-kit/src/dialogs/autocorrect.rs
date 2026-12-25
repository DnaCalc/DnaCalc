//! AutoCorrect Options: what happens by itself after an entry. Of Excel's window it has the two choices about tables.
use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::{TableTyping, query::Summary};
use leptos::prelude::*;

pub const OPEN: &str = "classic.autocorrect-options";
const GROW: FieldId = "autocorrect.table-growth";
const FILL: FieldId = "autocorrect.table-formulas";
const GROUP: &str = "Automatically as you work";

/// The choice as it is when the dialog opens: a macro may have changed it.
#[derive(Clone, Copy)]
struct Reading {
    watch: RwSignal<Option<Watch<Summary>>>,
}

impl Default for Reading {
    fn default() -> Self {
        Self { watch: RwSignal::new(None) }
    }
}

fn end(session: Session) {
    let reading = session.local::<Reading>();
    if let Some(watch) = reading.watch.get_untracked() {
        session.unwatch(watch);
    }
    reading.watch.set(None);
}

pub static FAMILY: Family = Family {
    id: "autocorrect",
    command: OPEN,
    label: "AutoCorrect Options",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "autocorrect",
        title: "AutoCorrect",
        accept: "OK",
        tabs: vec![Tab {
            id: "as-you-type",
            label: "AutoFormat As You Type",
            fields: vec![
                Field::new(GROW, "Include new &rows and columns in table", Kind::Check).in_group(GROUP),
                Field::new(FILL, "&Fill formulas in tables to create calculated columns", Kind::Check).in_group(GROUP),
            ],
        }],
    },
    begin: |session, _| {
        end(session);
        session.local::<Reading>().watch.set(Some(session.watch(Summary)));
    },
    poll: |session, _, state| {
        let Some(watch) = session.local::<Reading>().watch.get() else { return Live::Idle };
        let typing = match session.read(watch) {
            Live::Ready(answer) => answer.body.table_typing,
            Live::Refused(reason) => return Live::Refused(reason),
            _ => return Live::Loading,
        };
        let Some(typing) = typing else {
            return Live::Refused(calc_skin::Refusal::Excel { reason: "This can't be chosen here.".into() });
        };
        state.set_flag(GROW, typing.grow);
        state.set_flag(FILL, typing.fill);
        Live::Ready(())
    },
    end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state: &State, _| {
        if !state.changed(GROW) && !state.changed(FILL) {
            return Ok(Commit::Nothing);
        }
        let on = |id| state.flag(id).unwrap_or(true);
        Ok(Commit::TableTyping(TableTyping { grow: on(GROW), fill: on(FILL) }))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};
