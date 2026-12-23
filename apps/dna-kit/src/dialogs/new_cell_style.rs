//! New Cell Style: a name, and which parts of the active cell's format the style takes.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::{ModelChange, StyleParts, query};
use leptos::prelude::*;

const NAME: FieldId = "new-cell-style.name";
const NUMBER: FieldId = "new-cell-style.number";
const ALIGNMENT: FieldId = "new-cell-style.alignment";
const FONT: FieldId = "new-cell-style.font";
const BORDER: FieldId = "new-cell-style.border";
const FILL: FieldId = "new-cell-style.fill";
const PROTECTION: FieldId = "new-cell-style.protection";
const PARTS: [FieldId; 6] = [NUMBER, ALIGNMENT, FONT, BORDER, FILL, PROTECTION];

pub(super) static FAMILY: Family = Family {
    id: "new-cell-style",
    command: "classic.new-cell-style",
    label: "New Cell Style",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "new-cell-style",
        title: "Style",
        accept: "OK",
        tabs: vec![Tab {
            id: "style",
            label: "Style",
            fields: vec![
                Field::new(NAME, "&Style name:", Kind::Edit { max_length: 255 }),
                Field::new(NUMBER, "&Number", Kind::Check).in_group("Style Includes (By Example)"),
                Field::new(ALIGNMENT, "&Alignment", Kind::Check).in_group("Style Includes (By Example)"),
                Field::new(FONT, "&Font", Kind::Check).in_group("Style Includes (By Example)"),
                Field::new(BORDER, "&Border", Kind::Check).in_group("Style Includes (By Example)"),
                Field::new(FILL, "F&ill", Kind::Check).in_group("Style Includes (By Example)"),
                Field::new(PROTECTION, "&Protection", Kind::Check).in_group("Style Includes (By Example)"),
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
    act: Family::no_act,
    custom: Family::no_custom,
    commit,
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Held(RwSignal<Option<Watch<query::CellStylesAt>>>);

fn begin(session: Session, target: &Target) {
    end(session);
    let watch = session.watch(query::CellStylesAt { at: target.active });
    session.local::<Held>().0.set(Some(watch));
}

fn end(session: Session) {
    let held = session.local::<Held>().0;
    if let Some(watch) = held.get_untracked() {
        session.unwatch(watch);
    }
    held.set(None);
}

fn poll(session: Session, _: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Held>().0.get() else { return Live::Loading };
    match session.read(watch) {
        Live::Ready(answer) => {
            state.set_text(NAME, first_free(answer.body.styles.iter().map(|style| style.name.as_str())));
            for part in PARTS {
                state.set_flag(part, true);
            }
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

/// `Style 1`, or the next number that no style has.
fn first_free<'a>(names: impl Iterator<Item = &'a str> + Clone) -> String {
    (1..).map(|number| format!("Style {number}"))
        .find(|name| !names.clone().any(|held| held.eq_ignore_ascii_case(name)))
        .expect("numbers do not run out")
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let name = state.text(NAME).trim();
    if name.is_empty() {
        return Err("Enter a name for the style.".into());
    }
    let takes = |part| state.flag(part) == Some(true);
    let parts = StyleParts {
        number: takes(NUMBER),
        alignment: takes(ALIGNMENT),
        font: takes(FONT),
        border: takes(BORDER),
        fill: takes(FILL),
        protection: takes(PROTECTION),
    };
    let change = ModelChange::AddCellStyle { at: target.active, name: name.to_owned(), parts };
    Ok(Commit::Edit(target.batch("New Cell Style", change)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_coi23__the_proposed_name_is_the_first_one_that_is_free() {
        assert_eq!(first_free(["Normal", "style 1", "Style 3"].into_iter()), "Style 2");
    }
}
