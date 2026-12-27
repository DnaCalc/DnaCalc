//! The two dialogs of the Table Design tab: Resize Table and Convert to Range.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::grid::Area;
use calc_skin::{ModelChange, TableEdit, TableFacts};

const RANGE: FieldId = "resize-table.range";

/// The table that holds the active cell.
pub fn selected_table(session: Session) -> Option<TableFacts> {
    let at = session.active()?;
    let Live::Ready(geometry) = session.worksheet_geometry() else { return None };
    geometry.body.table_at(at).cloned()
}

/// The active cell's table is what the dialog is about.
pub(super) fn target(session: Session) -> Result<Target, String> {
    let table = selected_table(session).ok_or("Select a cell of a table.")?;
    let mut target = Target::selection(session)?;
    target.areas = vec![table.area];
    Ok(target)
}

const fn family(id: &'static str, command: &'static str, label: &'static str, spec: fn(&Target) -> Spec) -> Family {
    Family {
        id,
        command,
        label,
        chords: &[],
        when: "mode:ready && writable",
        target,
        spec,
        begin: |_, _| {},
        poll: |_, target, state| {
            state.set_text(RANGE, format!("={}", super::absolute_area(target.areas[0])));
            Live::Ready(())
        },
        end: |_| {},
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        commit: resize,
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

pub static RESIZE: Family = family("resize-table", "classic.resize-table", "Resize Table", |_| Spec {
    id: "resize-table",
    title: "Resize Table",
    accept: "OK",
    tabs: vec![Tab {
        id: "resize-table",
        label: "Resize Table",
        fields: vec![
            Field::new(RANGE, "&Select the new data range for your table:", Kind::Edit { max_length: 255 }).picks(Picks::Reference),
            Field::new(
                "resize-table.note",
                "Note: The headers must remain in the same row, and the resulting table range must overlap the original table range.",
                Kind::Note,
            ),
        ],
    }],
});

pub static CONVERT: Family = {
    let mut family = family("convert-table", "classic.convert-table", "Convert to Range", |_| Spec {
        id: "convert-table",
        title: "Convert to Range",
        accept: "Yes",
        tabs: vec![Tab {
            id: "convert-table",
            label: "Convert to Range",
            fields: vec![Field::new("convert-table.note", "Do you want to convert the table to a normal range?", Kind::Note)],
        }],
    });
    family.poll = Family::ready;
    family.commit = |_, target| Ok(change(target, "Convert to Range", TableEdit::ConvertToRange));
    family
};

fn change(target: &Target, label: &str, change: TableEdit) -> Commit {
    Commit::Edit(target.batch(label, ModelChange::ChangeTable { at: target.areas[0].0, change }))
}

fn resize(state: &State, target: &Target) -> Result<Commit, String> {
    let area: Area = super::parse_range(state.text(RANGE), target.sheet).ok_or("The reference is not valid.")?;
    Ok(change(target, "Resize Table", TableEdit::Resize(area)))
}
