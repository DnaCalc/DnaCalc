//! Custom AutoFilter and Top 10 AutoFilter, which the menu of a filter arrow opens.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{ColumnFilter, FilterCondition, FilterContent, FilterTest, ModelChange, query::ColumnFilterChoices};
use leptos::prelude::*;

pub const CUSTOM: &str = "classic.custom-column-filter";
pub const TOP_TEN: &str = "classic.top-column-filter";

const COLUMN: FieldId = "column-filter.column";
const FIRST: FieldId = "column-filter.first";
const FIRST_VALUE: FieldId = "column-filter.first-value";
const JOIN: FieldId = "column-filter.join";
const SECOND: FieldId = "column-filter.second";
const SECOND_VALUE: FieldId = "column-filter.second-value";
const HINT: FieldId = "column-filter.hint";
const END: FieldId = "column-filter.end";
const COUNT: FieldId = "column-filter.count";
const UNIT: FieldId = "column-filter.unit";

/// The filter arrow a dialog works for: its cell, its column's values and the filter the dialog starts with.
#[derive(Clone)]
pub struct Arrow {
    pub target: Target,
    pub choices: ColumnFilterChoices,
    pub start: Option<ColumnFilter>,
}

#[derive(Clone, Copy, Default)]
pub struct OpenArrow(pub RwSignal<Option<Arrow>>);

fn arrow(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    session
        .local::<OpenArrow>()
        .0
        .with_untracked(|arrow| arrow.as_ref().filter(|arrow| arrow.target == target).map(|arrow| arrow.target.clone()))
        .ok_or_else(|| "Open the filter arrow of a column and choose this there.".into())
}

fn with_arrow(session: Session, fill: impl FnOnce(&Arrow)) -> Live<()> {
    session.local::<OpenArrow>().0.with_untracked(|arrow| match arrow {
        Some(arrow) => {
            fill(arrow);
            Live::Ready(())
        }
        None => Live::Loading,
    })
}

const TESTS: [(FilterTest, &str, &str, &str); 12] = [
    (FilterTest::Equal, "equal", "equals", "equals"),
    (FilterTest::NotEqual, "not-equal", "does not equal", "does not equal"),
    (FilterTest::GreaterThan, "greater", "is greater than", "is after"),
    (FilterTest::GreaterThanOrEqual, "greater-or-equal", "is greater than or equal to", "is after or equal to"),
    (FilterTest::LessThan, "less", "is less than", "is before"),
    (FilterTest::LessThanOrEqual, "less-or-equal", "is less than or equal to", "is before or equal to"),
    (FilterTest::BeginsWith, "begins", "begins with", "begins with"),
    (FilterTest::NotBeginsWith, "not-begins", "does not begin with", "does not begin with"),
    (FilterTest::EndsWith, "ends", "ends with", "ends with"),
    (FilterTest::NotEndsWith, "not-ends", "does not end with", "does not end with"),
    (FilterTest::Contains, "contains", "contains", "contains"),
    (FilterTest::NotContains, "not-contains", "does not contain", "does not contain"),
];

fn name(test: FilterTest) -> &'static str {
    TESTS.iter().find(|entry| entry.0 == test).map_or("equal", |entry| entry.1)
}

const fn family(id: &'static str, command: &'static str, label: &'static str) -> Family {
    Family {
        id,
        command,
        label,
        chords: &[],
        when: "mode:ready && writable",
        target: arrow,
        spec: |_| custom_spec(),
        begin: Family::no_read,
        poll: Family::ready,
        end: Family::no_end,
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        act: Family::no_act,
        custom: column,
        commit: custom,
        done: Family::no_done,
        modal: true,
    }
}

pub static FAMILIES: [Family; 2] = [
    Family { poll: start_custom, ..family("custom-column-filter", CUSTOM, "Custom Filter") },
    Family {
        spec: |_| top_spec(),
        poll: start_top,
        commit: top,
        ..family("top-column-filter", TOP_TEN, "Top 10 Filter")
    },
];

fn custom_spec() -> Spec {
    let tests = || Kind::DropDown(vec![Choice::new("", "")]);
    Spec {
        id: "custom-column-filter",
        title: "Custom AutoFilter",
        accept: "OK",
        tabs: vec![Tab {
            id: "custom-column-filter",
            label: "Custom AutoFilter",
            fields: vec![
                Field::new(COLUMN, "", Kind::Custom),
                Field::new(FIRST, "&Condition", tests()),
                Field::new(FIRST_VALUE, "&Value", Kind::Combo(Vec::new())),
                Field::new(JOIN, "", Kind::Options(vec![Choice::new("and", "&And"), Choice::new("or", "&Or")])),
                Field::new(SECOND, "&Second condition", tests()),
                Field::new(SECOND_VALUE, "Second v&alue", Kind::Combo(Vec::new())),
                Field::new(HINT, "Use ? to represent any single character. Use * to represent any series of characters.", Kind::Note),
            ],
        }],
    }
}

/// The column the dialog filters.
fn column(session: Session, _: FieldId) -> AnyView {
    let name = move || session.local::<OpenArrow>().0.with(|arrow| arrow.as_ref().map(|arrow| arrow.choices.name.clone()));
    view! { <p>"Show rows where: " <strong data-dnacalc="column-filter-name">{name}</strong></p> }.into_any()
}

fn start_custom(session: Session, _: &Target, state: &mut State) -> Live<()> {
    with_arrow(session, |arrow| {
        let dated = arrow.choices.content == FilterContent::Date;
        let mut tests = vec![Choice::new("", "")];
        tests.extend(TESTS.iter().map(|(_, value, plain, date)| Choice::new(*value, if dated { *date } else { *plain })));
        let shown = if arrow.choices.labels.is_empty() {
            arrow.choices.values.iter().map(|(value, _)| value.clone()).collect()
        } else {
            arrow.choices.labels.clone()
        };
        let values: Vec<_> = shown.into_iter().map(|label| Choice::new(label.clone(), label)).collect();
        for (test, value) in [(FIRST, FIRST_VALUE), (SECOND, SECOND_VALUE)] {
            state.set_choices(test, tests.clone());
            state.set_choices(value, values.clone());
            state.set_choice(test, "");
        }
        state.set_choice(JOIN, "and");
        if let Some(ColumnFilter::Custom { and, conditions }) = &arrow.start {
            state.set_choice(JOIN, if *and { "and" } else { "or" });
            for (condition, (test, value)) in conditions.iter().zip([(FIRST, FIRST_VALUE), (SECOND, SECOND_VALUE)]) {
                state.set_choice(test, name(condition.test));
                state.set_text(value, condition.value.clone());
            }
        }
    })
}

fn custom(state: &State, target: &Target) -> Result<Commit, String> {
    let conditions: Vec<_> = [(FIRST, FIRST_VALUE), (SECOND, SECOND_VALUE)]
        .into_iter()
        .filter_map(|(test, value)| {
            let test = TESTS.iter().find(|entry| state.choice(test) == Some(entry.1))?.0;
            Some(FilterCondition { test, value: state.text(value).to_owned() })
        })
        .collect();
    let at = target.active;
    Ok(Commit::Edit(if conditions.is_empty() {
        target.batch("Clear Column Filter", ModelChange::SetColumnFilter { at, values: Vec::new(), blank: false, clear: true })
    } else {
        let filter = ColumnFilter::Custom { and: state.choice(JOIN) != Some("or"), conditions };
        target.batch("Custom Filter", ModelChange::FilterColumn { at, filter })
    }))
}

fn top_spec() -> Spec {
    Spec {
        id: "top-column-filter",
        title: "Top 10 AutoFilter",
        accept: "OK",
        tabs: vec![Tab {
            id: "top-column-filter",
            label: "Top 10 AutoFilter",
            fields: vec![
                Field::new(END, "&Show", Kind::DropDown(vec![Choice::new("top", "Top"), Choice::new("bottom", "Bottom")])),
                Field::new(COUNT, "&How many", Kind::Spin { min: 1, max: 500 }),
                Field::new(UNIT, "&Of", Kind::DropDown(vec![Choice::new("items", "Items"), Choice::new("percent", "Percent")])),
            ],
        }],
    }
}

fn start_top(session: Session, _: &Target, state: &mut State) -> Live<()> {
    with_arrow(session, |arrow| {
        let (bottom, percent, count) = match arrow.start {
            Some(ColumnFilter::Ranked { bottom, percent, count }) => (bottom, percent, count),
            _ => (false, false, 10),
        };
        state.set_choice(END, if bottom { "bottom" } else { "top" });
        state.set_text(COUNT, count.to_string());
        state.set_choice(UNIT, if percent { "percent" } else { "items" });
    })
}

fn top(state: &State, target: &Target) -> Result<Commit, String> {
    let percent = state.choice(UNIT) == Some("percent");
    let most = if percent { 100 } else { 500 };
    let count = state
        .number(COUNT)
        .filter(|count| (1..=most).contains(count))
        .ok_or_else(|| format!("Enter a whole number between 1 and {most}."))?;
    let filter = ColumnFilter::Ranked { bottom: state.choice(END) == Some("bottom"), percent, count: count as u16 };
    Ok(Commit::Edit(target.batch("Top 10 Filter", ModelChange::FilterColumn { at: target.active, filter })))
}
