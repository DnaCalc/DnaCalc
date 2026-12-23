//! Alt Text: how the selected shape, picture or chart is described to someone who cannot see it.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::{DrawingEdit, ModelChange, Refusal, SourceRef, query};
use leptos::prelude::*;

const TEXT: FieldId = "alt-text.text";
const NAME: FieldId = "alt-text.name";

pub(super) static FAMILY: Family = Family {
    id: "alt-text",
    command: "classic.alt-text",
    label: "Alt Text",
    chords: &[],
    when: "mode:object && writable",
    target: Target::sheet,
    spec: |_| Spec {
        id: "alt-text",
        title: "Alt Text",
        accept: "OK",
        tabs: vec![Tab {
            id: "alt-text",
            label: "Alt Text",
            fields: vec![
                Field::new(TEXT, "&Describe this object for someone who cannot see it", Kind::Multiline { max_length: 32_767 }),
                Field::new(NAME, "", Kind::Note),
            ],
        }],
    },
    begin: |session, target| {
        session.local::<Local>().0.set(Some(session.watch(query::Objects { sheet: target.sheet })));
    },
    poll: |session, _, state| poll(session, state),
    end: |session| {
        if let Some(watch) = session.local::<Local>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: |_, field| field != NAME,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit,
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local(RwSignal<Option<Watch<query::Objects>>>);

fn poll(session: Session, state: &mut State) -> Live<()> {
    let objects = match session.local::<Local>().0.get().map(|watch| session.read(watch)) {
        Some(Live::Ready(answer)) => answer.body,
        Some(Live::Refused(reason)) => return Live::Refused(reason),
        _ => return Live::Loading,
    };
    let selection = session.selection();
    let names = selection.as_ref().and_then(|selection| selection.target.object_names()).map(|(_, names)| names).unwrap_or_default();
    let [name] = &names[..] else {
        return Live::Refused(Refusal::Excel { reason: "Select one shape, picture or chart.".into() });
    };
    let chart = objects.charts.iter()
        .find(|chart| matches!(&chart.source, SourceRef::Object { name: own, .. } if own == name))
        .map(|chart| &chart.description);
    let Some(description) = chart.or_else(|| {
        objects.drawings.iter().find(|drawing| drawing.name == *name).map(|drawing| &drawing.description)
    }) else {
        return Live::Refused(Refusal::Excel { reason: "Alt text is for shapes, pictures and charts.".into() });
    };
    state.set_text(NAME, name.clone());
    state.set_text(TEXT, description.clone().unwrap_or_default());
    Live::Ready(())
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let change = DrawingEdit::AltText(state.text(TEXT).trim_end().to_owned());
    let names = vec![state.text(NAME).to_owned()];
    Ok(Commit::Edit(target.batch("Alt Text", ModelChange::ChangeDrawings { sheet: target.sheet, names, change })))
}
