//! Insert Chart: the kinds of charts in one list, for the "More … Charts" entries of Insert > Charts.

use super::chart_design::{KINDS, kind_choices};
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Spec, Tab, Target};
use crate::{Live, Session, ViewCommand};
use calc_skin::ChartChoice;
use dna_skin_runtime::commands::Args;
use leptos::prelude::*;
use serde_json::json;

const KIND: FieldId = "insert-chart.kind";
/// Puts a chart of the kind given over the selected cells.
const INSERT: &str = "grid.insert-chart";

fn labelled(label: Option<&str>) -> Option<ChartChoice> {
    KINDS.iter().find(|(_, own)| Some(*own) == label).map(|(kind, _)| *kind)
}

/// The kind the dialog opens on.
#[derive(Clone, Copy)]
struct First(RwSignal<ChartChoice>);

impl Default for First {
    fn default() -> Self {
        Self(RwSignal::new(ChartChoice::Column))
    }
}

static FAMILY: Family = Family {
    id: "insert-chart",
    command: "classic.insert-chart",
    label: "Insert Chart",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "insert-chart",
        title: "Insert Chart",
        accept: "OK",
        tabs: vec![Tab {
            id: "insert-chart",
            label: "All Charts",
            fields: vec![Field::new(KIND, "&Chart type:", Kind::List(kind_choices(), 14))],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let first = session.local::<First>().0.get_untracked();
        if let Some((_, label)) = KINDS.iter().find(|(kind, _)| *kind == first) {
            state.set_choice(KIND, *label);
        }
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, _| {
        let kind = labelled(state.choice(KIND)).ok_or("Choose a chart type.")?;
        Ok(Commit::Command(INSERT, json!(kind)))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// The command takes the kind to begin with, clustered columns without one.
pub(super) fn command(view: &crate::view::Scope, session: Session) -> ViewCommand {
    ViewCommand::new(view, FAMILY.command, FAMILY.label, FAMILY.chords, move |invocation| {
        let first = if invocation.args.is_string() {
            serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose one of the charts.")?
        } else {
            ChartChoice::Column
        };
        session.local::<First>().0.set(first);
        dialog::open_with_target(session, &FAMILY, || (FAMILY.target)(session))
    })
    .when(FAMILY.when)
    .args(Args::Schema(json!({ "type": ["string", "null"] })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__every_kind_of_chart_stands_once_in_the_list() {
        let labels: std::collections::BTreeSet<_> = KINDS.iter().map(|(_, label)| *label).collect();
        assert_eq!(labels.len(), KINDS.len());
        for (kind, label) in KINDS {
            assert_eq!(labelled(Some(label)), Some(kind));
        }
        assert_eq!(labelled(None), None);
    }
}
