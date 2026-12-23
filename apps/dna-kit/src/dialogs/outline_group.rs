//! Group, Ungroup, Show Detail and Hide Detail: Excel's Rows or Columns question for a selection of cells.
//!
//! `Alt+Shift+Right` and `Alt+Shift+Left` act at once on whole rows or whole columns and open the
//! dialog on any other range; the answer groups the rows or columns the range spans.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value};
use crate::{Live, Session};
use calc_skin::ModelChange;

pub const GROUP_CELLS: &str = "classic.group-cells";
pub const UNGROUP_CELLS: &str = "classic.ungroup-cells";
pub const SHOW_DETAIL_CELLS: &str = "classic.show-detail-cells";
pub const HIDE_DETAIL_CELLS: &str = "classic.hide-detail-cells";

const AXIS: FieldId = "outline.axis";

pub static GROUP_FAMILY: Family = Family {
    id: "group-bands",
    command: GROUP_CELLS,
    label: "Group",
    chords: &[],
    when: "mode:ready && writable",
    target: one_area,
    spec: |_| spec("group-bands", "Group"),
    begin: Family::no_read,
    poll: |_, _, state| ready(state),
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| commit(state, target, "Group", |sheet, rows, first, last| ModelChange::GroupBands { sheet, rows, first, last, group: true }),
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

pub static UNGROUP_FAMILY: Family = Family {
    id: "ungroup-bands",
    command: UNGROUP_CELLS,
    label: "Ungroup",
    chords: &[],
    when: "mode:ready && writable",
    target: one_area,
    spec: |_| spec("ungroup-bands", "Ungroup"),
    begin: Family::no_read,
    poll: |_, _, state| ready(state),
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| commit(state, target, "Ungroup", |sheet, rows, first, last| ModelChange::GroupBands { sheet, rows, first, last, group: false }),
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

pub static SHOW_DETAIL_FAMILY: Family = Family {
    id: "show-detail-bands",
    command: SHOW_DETAIL_CELLS,
    label: "Show Detail",
    chords: &[],
    when: "mode:ready && writable",
    target: one_area,
    spec: |_| spec("show-detail-bands", "Show Detail"),
    begin: Family::no_read,
    poll: |_, _, state| ready(state),
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| commit(state, target, "Show Detail", |sheet, rows, first, last| ModelChange::OutlineDetail { sheet, rows, first, last, show: true }),
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

pub static HIDE_DETAIL_FAMILY: Family = Family {
    id: "hide-detail-bands",
    command: HIDE_DETAIL_CELLS,
    label: "Hide Detail",
    chords: &[],
    when: "mode:ready && writable",
    target: one_area,
    spec: |_| spec("hide-detail-bands", "Hide Detail"),
    begin: Family::no_read,
    poll: |_, _, state| ready(state),
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| commit(state, target, "Hide Detail", |sheet, rows, first, last| ModelChange::OutlineDetail { sheet, rows, first, last, show: false }),
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

const BELOW: FieldId = "outline-settings.below";
const RIGHT: FieldId = "outline-settings.right";

/// The corner button of Data > Outline: which side of the detail the summary rows and columns are on.
pub static SETTINGS_FAMILY: Family = Family {
    id: "outline-settings",
    command: "classic.outline-settings",
    label: "Group and Outline Settings",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "outline-settings",
        title: "Settings",
        accept: "OK",
        tabs: vec![Tab {
            id: "direction",
            label: "Direction",
            fields: vec![
                Field::new(BELOW, "Summary rows &below detail", Kind::Check).in_group("Direction"),
                Field::new(RIGHT, "Summary columns to &right of detail", Kind::Check).in_group("Direction"),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, target, state| match session.worksheet_geometry() {
        Live::Ready(answer)
            if answer.stamp.workbook == target.workbook
                && session.active().is_some_and(|at| calc_skin::grid::Sheet(at.0, at.1) == target.sheet) =>
        {
            state.set_flag(BELOW, !answer.body.summary_above);
            state.set_flag(RIGHT, !answer.body.summary_left);
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| {
        if !state.changed(BELOW) && !state.changed(RIGHT) {
            return Ok(Commit::Nothing);
        }
        let change = ModelChange::OutlineSummary { sheet: target.sheet, below: state.flag(BELOW).unwrap_or(true), right: state.flag(RIGHT).unwrap_or(true) };
        Ok(Commit::Edit(target.batch("Outline Settings", change)))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

fn ready(state: &mut State) -> crate::Live<()> {
    state.set(AXIS, Value::Choice(Some("rows".into())));
    crate::Live::Ready(())
}

fn spec(id: &'static str, title: &'static str) -> Spec {
    Spec {
        id,
        title,
        accept: "OK",
        tabs: vec![Tab {
            id: "axis",
            label: title,
            fields: vec![Field::new(
                AXIS,
                "",
                Kind::Options(vec![Choice::new("rows", "&Rows"), Choice::new("columns", "&Columns")]),
            )],
        }],
    }
}

/// Excel acts on one rectangle: several areas get its "multiple selections" refusal.
fn one_area(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("This action won't work on multiple selections.".into());
    }
    Ok(target)
}

fn commit(
    state: &State,
    target: &Target,
    label: &'static str,
    make: fn(calc_skin::grid::Sheet, bool, u32, u32) -> ModelChange,
) -> Result<Commit, String> {
    let rows = match state.choice(AXIS) {
        Some("rows") => true,
        Some("columns") => false,
        _ => return Err("Choose rows or columns.".into()),
    };
    let calc_skin::grid::Area(first, last) = target.areas[0];
    let (from, to) = if rows { (first.2, last.2) } else { (first.3, last.3) };
    Ok(Commit::Edit(target.batch(label, make(target.sheet, rows, from, to))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, Revision, WorkbookId};

    fn target() -> Target {
        Target {
            workbook: WorkbookId(1),
            revision: Revision(3),
            sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 2, 2), Key(0, 1, 4, 3))],
            active: Key(0, 1, 2, 2),
        }
    }

    fn opened(family: &Family) -> State {
        let mut state = State::new((family.spec)(&target()), []);
        ready(&mut state);
        state.settle();
        state
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn group_asks_rows_or_columns_defaulting_to_rows_and_groups_the_spanned_bands() {
        let mut state = opened(&GROUP_FAMILY);
        assert_eq!(state.choice(AXIS), Some("rows"));
        let Ok(Commit::Edit(batch)) = (GROUP_FAMILY.commit)(&state, &target()) else { panic!("an edit") };
        assert_eq!(batch.changes, vec![Change::Model(ModelChange::GroupBands {
            sheet: Sheet(0, 1), rows: true, first: 2, last: 4, group: true,
        })]);
        assert_eq!((batch.base, batch.label.as_deref()), (Some(Revision(3)), Some("Group")));
        let Ok(Commit::Edit(batch)) = (HIDE_DETAIL_FAMILY.commit)(&state, &target()) else { panic!("an edit") };
        assert_eq!(batch.changes, vec![Change::Model(ModelChange::OutlineDetail {
            sheet: Sheet(0, 1), rows: true, first: 2, last: 4, show: false,
        })]);
        let Ok(Commit::Edit(batch)) = (SHOW_DETAIL_FAMILY.commit)(&state, &target()) else { panic!("an edit") };
        assert_eq!(batch.label.as_deref(), Some("Show Detail"));
        state.set(AXIS, Value::Choice(Some("columns".into())));
        let Ok(Commit::Edit(batch)) = (UNGROUP_FAMILY.commit)(&state, &target()) else { panic!("an edit") };
        assert_eq!(batch.changes, vec![Change::Model(ModelChange::GroupBands {
            sheet: Sheet(0, 1), rows: false, first: 2, last: 3, group: false,
        })]);
    }
}
