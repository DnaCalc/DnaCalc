//! Consolidate: the function, the ranges to bring together, and whether their first row or column holds labels.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::Live;
use calc_skin::{ModelChange, SubtotalFunction};

const FUNCTION: FieldId = "consolidate.function";
const REFERENCE: FieldId = "consolidate.reference";
const ADD: FieldId = "consolidate.add";
const ALL: FieldId = "consolidate.all";
const DELETE: FieldId = "consolidate.delete";
const TOP: FieldId = "consolidate.top";
const LEFT: FieldId = "consolidate.left";
const LABELS: &str = "Use labels in";

pub(super) static FAMILY: Family = Family {
    id: "consolidate",
    command: "classic.consolidate",
    label: "Consolidate",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "consolidate",
        title: "Consolidate",
        accept: "OK",
        tabs: vec![Tab {
            id: "consolidate",
            label: "Consolidate",
            fields: vec![
                Field::new(FUNCTION, "&Function:", Kind::DropDown(
                    SubtotalFunction::ALL.iter().map(|function| Choice::new(function.label(), function.label())).collect(),
                )),
                Field::new(REFERENCE, "&Reference:", Kind::Edit { max_length: 255 }),
                Field::new(ADD, "&Add", Kind::Button),
                Field::new(ALL, "All r&eferences:", Kind::List(Vec::new(), 5)),
                Field::new(DELETE, "&Delete", Kind::Button),
                Field::new(TOP, "&Top row", Kind::Check).in_group(LABELS),
                Field::new(LEFT, "&Left column", Kind::Check).in_group(LABELS),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |_, _, state| {
        state.set_choice(FUNCTION, SubtotalFunction::Sum.label());
        state.set_flag(TOP, false);
        state.set_flag(LEFT, false);
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |state, field| match field {
        ADD => !state.text(REFERENCE).trim().is_empty(),
        DELETE => state.choice(ALL).is_some(),
        _ => true,
    },
    shown: Family::always,
    changed: Family::unlinked,
    press: |state, field| match field {
        ADD => add(state),
        DELETE => {
            let chosen = state.choice(ALL).unwrap_or_default().to_owned();
            let left = state.list_choices(ALL).iter().filter(|choice| choice.value != chosen).cloned().collect();
            state.set_choices(ALL, left);
        }
        _ => {}
    },
    act: Family::no_act,
    custom: Family::no_custom,
    commit,
    done: Family::no_done,
    modal: true,
};

fn add(state: &mut State) {
    let text = state.text(REFERENCE).trim().trim_start_matches('=').to_owned();
    if text.is_empty() {
        return;
    }
    let mut list = state.list_choices(ALL).to_vec();
    if !list.iter().any(|choice| choice.value.eq_ignore_ascii_case(&text)) {
        list.push(Choice::new(text.clone(), text));
    }
    state.set_choices(ALL, list);
    state.set_text(REFERENCE, "");
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    // A reference that was typed and not added yet counts too.
    let mut state = state.clone();
    add(&mut state);
    let sources: Vec<String> = state.list_choices(ALL).iter().map(|choice| choice.value.clone()).collect();
    if sources.is_empty() {
        return Err("Add the ranges to consolidate.".into());
    }
    let function = SubtotalFunction::ALL.into_iter().find(|function| state.choice(FUNCTION) == Some(function.label()))
        .ok_or("Choose a function.")?;
    let change = ModelChange::Consolidate {
        to: target.active,
        sources,
        function,
        top_labels: state.flag(TOP) == Some(true),
        left_labels: state.flag(LEFT) == Some(true),
    };
    Ok(Commit::Edit(target.batch("Consolidate", change)))
}
