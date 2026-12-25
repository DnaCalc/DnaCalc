//! Grouping: how the numbers or dates of a PivotTable's row or column field become ranges (Excel's Group Field).

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{ModelChange, PivotGroupEdit, PivotGrouping, PivotPeriod, PivotRanges};
use leptos::prelude::*;

pub const GROUPING: &str = "classic.pivot-grouping";
/// The entries in the Undo list.
pub const GROUP: &str = "Group";
pub const UNGROUP: &str = "Ungroup";

const AUTO_START: FieldId = "pivot-group.auto-start";
const START: FieldId = "pivot-group.start";
const AUTO_END: FieldId = "pivot-group.auto-end";
const END: FieldId = "pivot-group.end";
const BY: FieldId = "pivot-group.by";
const DAYS: FieldId = "pivot-group.days";

const PERIODS: [(FieldId, &str, PivotPeriod); 7] = [
    ("pivot-group.seconds", "Seconds", PivotPeriod::Seconds),
    ("pivot-group.minutes", "Minutes", PivotPeriod::Minutes),
    ("pivot-group.hours", "Hours", PivotPeriod::Hours),
    ("pivot-group.days-each", "Days", PivotPeriod::Days),
    ("pivot-group.months", "Months", PivotPeriod::Months),
    ("pivot-group.quarters", "Quarters", PivotPeriod::Quarters),
    ("pivot-group.years", "Years", PivotPeriod::Years),
];

/// The label the window works from, with what its field can be grouped by.
#[derive(Clone)]
pub struct Label {
    pub target: Target,
    pub grouping: PivotGrouping,
}

#[derive(Clone, Copy, Default)]
pub struct OpenGrouping(pub RwSignal<Option<Label>>);

pub static FAMILY: Family = Family {
    id: "pivot-grouping",
    command: GROUPING,
    label: "Grouping",
    chords: &[],
    when: "mode:ready && writable",
    target: label,
    spec: |_| {
        let text = |id, label| Field::new(id, label, Kind::Edit { max_length: 255 });
        let mut fields = vec![
            Field::new(AUTO_START, "&Starting at:", Kind::Check).in_group("Auto"),
            text(START, "").beside().in_group("Auto"),
            Field::new(AUTO_END, "&Ending at:", Kind::Check).in_group("Auto"),
            text(END, "").beside().in_group("Auto"),
            text(BY, "&By:").in_group("Auto"),
        ];
        fields.extend(PERIODS.map(|(id, label, _)| Field::new(id, label, Kind::Check).in_group("By")));
        fields.push(text(DAYS, "&Number of days:"));
        Spec { id: "pivot-grouping", title: "Grouping", accept: "OK", tabs: vec![Tab { id: "grouping", label: "Grouping", fields }] }
    },
    begin: Family::no_read,
    poll: start,
    end: Family::no_end,
    enabled: |state, field| field != DAYS || only_days(state),
    shown: |state, field| {
        // A window for numbers has a step, one for dates has the periods.
        let numbers = !state.text(BY).is_empty() || state.changed(BY);
        match field {
            BY => numbers,
            DAYS => !numbers,
            field => !numbers || PERIODS.iter().all(|(id, ..)| *id != field),
        }
    },
    // What a person types is no longer left to the values.
    changed: |state, field| match field {
        START => state.set_flag(AUTO_START, false),
        END => state.set_flag(AUTO_END, false),
        _ => {}
    },
    press: Family::unlinked,
    act: Family::no_act,
    commit: group,
    done: Family::no_done,
    modal: true,
};

fn label(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    session.local::<OpenGrouping>().0
        .with_untracked(|open| open.as_ref().filter(|open| open.target == target).map(|open| open.target.clone()))
        .ok_or_else(|| "Select a label of the PivotTable whose field has numbers or dates, and choose Group there.".into())
}

fn start(session: Session, _: &Target, state: &mut State) -> Live<()> {
    session.local::<OpenGrouping>().0.with_untracked(|open| {
        let Some(Label { grouping, .. }) = open else { return Live::Loading };
        fill(grouping, state);
        Live::Ready(())
    })
}

fn fill(grouping: &PivotGrouping, state: &mut State) {
    let PivotRanges { start, end, step, periods } = &grouping.now;
    state.set_flag(AUTO_START, start.is_none());
    state.set_flag(AUTO_END, end.is_none());
    state.set_text(START, start.as_ref().unwrap_or(&grouping.first).clone());
    state.set_text(END, end.as_ref().unwrap_or(&grouping.last).clone());
    let step = step.clone().unwrap_or_else(|| "1".into());
    state.set_text(if grouping.dates { DAYS } else { BY }, step);
    for (id, _, period) in PERIODS {
        state.set_flag(id, periods.contains(&period));
    }
    state.settle();
}

fn chosen(state: &State) -> Vec<PivotPeriod> {
    PERIODS.iter().filter(|(id, ..)| state.flag(id) == Some(true)).map(|(.., period)| *period).collect()
}

/// Only then a range can be several days long.
fn only_days(state: &State) -> bool {
    chosen(state) == [PivotPeriod::Days]
}

fn group(state: &State, target: &Target) -> Result<Commit, String> {
    let bound = |auto: FieldId, text: FieldId| (state.flag(auto) != Some(true)).then(|| state.text(text).trim().to_owned());
    let numbers = (FAMILY.shown)(state, BY);
    let periods = if numbers { Vec::new() } else { chosen(state) };
    if !numbers && periods.is_empty() {
        return Err("Choose at least one period to group the dates by.".into());
    }
    let step = if numbers { Some(BY) } else { only_days(state).then_some(DAYS) };
    let ranges = PivotRanges { start: bound(AUTO_START, START), end: bound(AUTO_END, END), step: step.map(|step| state.text(step).trim().to_owned()), periods };
    let change = ModelChange::GroupPivotItems { at: target.active, areas: target.areas.clone(), edit: PivotGroupEdit::Ranges(ranges) };
    Ok(Commit::Edit(target.batch(GROUP, change)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, Revision, WorkbookId};

    fn target() -> Target {
        Target { workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1), areas: vec![Area(Key(0, 1, 7, 1), Key(0, 1, 7, 1))], active: Key(0, 1, 7, 1) }
    }

    fn opened(grouping: PivotGrouping) -> State {
        let mut state = State::new((FAMILY.spec)(&target()), []);
        fill(&grouping, &mut state);
        state
    }

    fn asked(state: &State) -> PivotRanges {
        let Ok(Commit::Edit(batch)) = group(state, &target()) else { panic!("an edit") };
        let [Change::Model(ModelChange::GroupPivotItems { edit: PivotGroupEdit::Ranges(ranges), .. })] = &batch.changes[..] else { panic!("a group") };
        ranges.clone()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn numbers_have_a_step_and_dates_have_periods() {
        let ranges = |step: &str, periods: &[PivotPeriod]| PivotRanges { step: Some(step.into()), periods: periods.to_vec(), ..PivotRanges::default() };
        let mut state = opened(PivotGrouping { dates: false, first: "5".into(), last: "100".into(), now: ranges("10", &[]) });
        assert!((FAMILY.shown)(&state, BY) && !(FAMILY.shown)(&state, PERIODS[0].0) && !(FAMILY.shown)(&state, DAYS));
        assert_eq!(asked(&state), ranges("10", &[]));
        state.set_text(START, "0");
        (FAMILY.changed)(&mut state, START);
        assert_eq!(asked(&state), PivotRanges { start: Some("0".into()), ..ranges("10", &[]) });

        let mut state = opened(PivotGrouping { dates: true, first: "2023/11/20".into(), last: "2025/01/02".into(), now: ranges("1", &[PivotPeriod::Months]) });
        assert!(!(FAMILY.shown)(&state, BY) && (FAMILY.shown)(&state, PERIODS[0].0) && !(FAMILY.enabled)(&state, DAYS));
        assert_eq!(asked(&state), PivotRanges { step: None, ..ranges("", &[PivotPeriod::Months]) });
        state.set_flag(PERIODS[4].0, false);
        assert!(group(&state, &target()).is_err());
        state.set_flag(PERIODS[3].0, true);
        state.set_text(DAYS, "7");
        assert!((FAMILY.enabled)(&state, DAYS));
        assert_eq!(asked(&state), ranges("7", &[PivotPeriod::Days]));
    }
}
