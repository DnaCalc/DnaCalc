//! Show Detail on a row or column label of a PivotTable: Excel's list of the fields that can go under it
//! (docs/research/show-details-2026-12-23).
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::{ModelChange, Refusal, query};
use leptos::prelude::*;

pub const SHOW_DETAIL: &str = "classic.pivot-show-detail";
/// Excel's entry in the Undo list for everything a double-click on a PivotTable does.
pub const LABEL: &str = "Show/Hide Detail";
const FIELD: FieldId = "pivot-detail.field";

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::PivotLabelAt>>>);

pub(super) static FAMILY: Family = Family {
    id: "pivot-show-detail",
    command: SHOW_DETAIL,
    label: "Show Detail",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "pivot-show-detail",
        title: "Show Detail",
        accept: "OK",
        tabs: vec![Tab {
            id: "field",
            label: "Show Detail",
            fields: vec![Field::new(FIELD, "Choose the field containing the detail you want to &show:", Kind::List(Vec::new(), 7))],
        }],
    },
    begin: |session, target| {
        session.local::<Reading>().0.set(Some(session.watch(query::PivotLabelAt { at: target.active })));
    },
    poll: |session, target, state| {
        let Some(watch) = session.local::<Reading>().0.get() else { return Live::Loading };
        match session.read(watch) {
            Live::Ready(answer) if answer.stamp.model == target.revision => {
                let fields = answer.body.map(|label| label.fields).unwrap_or_default();
                if fields.is_empty() {
                    return Live::Refused(Refusal::Invalid { reason: "Select a row or column label of a PivotTable.".into() });
                }
                state.set_choices(FIELD, fields.into_iter()
                    .map(|(field, name)| Choice::new(field.to_string(), name)).collect());
                // Nothing is chosen at first, and OK is grey.
                state.accepts = false;
                state.settle();
                Live::Ready(())
            }
            Live::Refused(reason) => Live::Refused(reason),
            _ => Live::Loading,
        }
    },
    end: |session| {
        if let Some(watch) = session.local::<Reading>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: |state, _| state.accepts = state.choice(FIELD).is_some(),
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| {
        let field = state.choice(FIELD).and_then(|field| field.parse().ok()).ok_or("Choose a field.")?;
        Ok(Commit::Edit(target.batch(LABEL, ModelChange::AddPivotInnerField { at: target.active, field })))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};
