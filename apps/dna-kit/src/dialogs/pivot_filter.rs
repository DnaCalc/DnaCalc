//! Label Filter, Date Filter, Value Filter and Top 10 Filter of a PivotTable's filter arrow.

use crate::dialog::piece::about;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{ModelChange, PivotRule, PivotTest, PivotTop, query::PivotFilterChoices};
use leptos::prelude::*;

pub const LABELS: &str = "classic.pivot-label-filter";
pub const DATES: &str = "classic.pivot-date-filter";
pub const VALUES: &str = "classic.pivot-value-filter";
pub const TOP_TEN: &str = "classic.pivot-top-filter";
/// The entry in the Undo list.
pub const LABEL: &str = "Filter PivotTable";

const NAME: FieldId = "pivot-filter.name";
const MEASURE: FieldId = "pivot-filter.measure";
const TEST: FieldId = "pivot-filter.test";
const FIRST: FieldId = "pivot-filter.first";
const UPPER: FieldId = "pivot-filter.upper";
const WHOLE: FieldId = "pivot-filter.whole-days";
const HINT: FieldId = "pivot-filter.hint";
const END: FieldId = "pivot-filter.end";
const AMOUNT: FieldId = "pivot-filter.amount";
const UNIT: FieldId = "pivot-filter.unit";

/// The arrow a dialog works for, the field it filters and the rule the dialog starts with.
#[derive(Clone)]
pub struct Arrow {
    pub target: Target,
    pub choices: PivotFilterChoices,
    pub start: PivotRule,
}

#[derive(Clone, Copy, Default)]
pub struct OpenArrow(pub RwSignal<Option<Arrow>>);

/// Every test: its name in the dialog, what the dialog says, and the menu's entry.
pub const TESTS: [(PivotTest, &str, &str, &str); 14] = [
    (PivotTest::Equal, "equal", "equals", "Equals…"),
    (PivotTest::NotEqual, "not-equal", "does not equal", "Does Not Equal…"),
    (PivotTest::BeginsWith, "begins", "begins with", "Begins With…"),
    (PivotTest::NotBeginsWith, "not-begins", "does not begin with", "Does Not Begin With…"),
    (PivotTest::EndsWith, "ends", "ends with", "Ends With…"),
    (PivotTest::NotEndsWith, "not-ends", "does not end with", "Does Not End With…"),
    (PivotTest::Contains, "contains", "contains", "Contains…"),
    (PivotTest::NotContains, "not-contains", "does not contain", "Does Not Contain…"),
    (PivotTest::GreaterThan, "greater", "is greater than", "Greater Than…"),
    (PivotTest::GreaterThanOrEqual, "greater-or-equal", "is greater than or equal to", "Greater Than Or Equal To…"),
    (PivotTest::LessThan, "less", "is less than", "Less Than…"),
    (PivotTest::LessThanOrEqual, "less-or-equal", "is less than or equal to", "Less Than Or Equal To…"),
    (PivotTest::Between, "between", "is between", "Between…"),
    (PivotTest::NotBetween, "not-between", "is not between", "Not Between…"),
];

/// Every test of dates, as in `TESTS`: its name in the dialog and what the dialog says.
const DATE_TESTS: [(PivotTest, &str, &str); 8] = [
    (PivotTest::Equal, "equal", "equals"),
    (PivotTest::NotEqual, "not-equal", "does not equal"),
    (PivotTest::LessThan, "less", "is before"),
    (PivotTest::LessThanOrEqual, "less-or-equal", "is before or equal to"),
    (PivotTest::GreaterThan, "greater", "is after"),
    (PivotTest::GreaterThanOrEqual, "greater-or-equal", "is after or equal to"),
    (PivotTest::Between, "between", "is between"),
    (PivotTest::NotBetween, "not-between", "is not between"),
];

/// The tests of parts of a text, which totals have no use for.
pub fn is_pattern(test: PivotTest) -> bool {
    use PivotTest::*;
    matches!(test, BeginsWith | NotBeginsWith | EndsWith | NotEndsWith | Contains | NotContains)
}

fn is_range(state: &State) -> bool {
    let test = state.choice(TEST).and_then(|choice| choice.split_once(':')).map(|(_, test)| test);
    matches!(test, Some("between" | "not-between"))
}

const fn family(id: &'static str, command: &'static str, label: &'static str, spec: fn(&Target) -> Spec) -> Family {
    Family {
        id,
        command,
        label,
        chords: &[],
        when: "mode:ready && writable",
        target: arrow,
        spec,
        begin: Family::no_read,
        poll: start,
        end: Family::no_end,
        enabled: Family::always,
        shown: |state, field| field != UPPER || is_range(state),
        changed: Family::unlinked,
        press: Family::unlinked,
        act: Family::no_act,
        commit: filter,
        done: Family::no_done,
        modal: true,
    }
}

/// Whose items are filtered.
static ABOUT: Own = Own::drawn(|session| {
    let name = session.local::<OpenArrow>().0.with(|arrow| arrow.as_ref().map(|arrow| field_name(&arrow.choices)));
    about("Show items of:", &name.unwrap_or_default(), "pivot-filter-field")
});

pub static FAMILIES: [Family; 4] = [
    family("pivot-label-filter", LABELS, "Label Filter", |_| {
        spec("pivot-label-filter", "Label Filter", vec![
            Field::new(NAME, "", Kind::Own(&ABOUT)),
            Field::new(TEST, "&Label", Kind::DropDown(vec![Choice::new("", "")])),
            Field::new(FIRST, "&Text", Kind::Edit { max_length: 255 }),
            Field::new(UPPER, "&And", Kind::Edit { max_length: 255 }),
            Field::new(HINT, "Use ? to represent any single character. Use * to represent any series of characters.", Kind::Note),
        ])
    }),
    Family {
        commit: filter_dates,
        ..family("pivot-date-filter", DATES, "Date Filter", |_| {
            spec("pivot-date-filter", "Date Filter", vec![
                Field::new(NAME, "", Kind::Own(&ABOUT)),
                Field::new(TEST, "&Condition", Kind::DropDown(vec![Choice::new("", "")])),
                Field::new(FIRST, "&Date", Kind::Edit { max_length: 255 }),
                Field::new(UPPER, "&And", Kind::Edit { max_length: 255 }),
                Field::new(WHOLE, "&Whole Days", Kind::Check),
            ])
        })
    },
    family("pivot-value-filter", VALUES, "Value Filter", |_| {
        spec("pivot-value-filter", "Value Filter", vec![
            Field::new(NAME, "", Kind::Own(&ABOUT)),
            Field::new(MEASURE, "&Value field", Kind::DropDown(vec![Choice::new("", "")])),
            Field::new(TEST, "&Condition", Kind::DropDown(vec![Choice::new("", "")])),
            Field::new(FIRST, "&Number", Kind::Edit { max_length: 255 }),
            Field::new(UPPER, "&And", Kind::Edit { max_length: 255 }),
        ])
    }),
    family("pivot-top-filter", TOP_TEN, "Top 10 Filter", |_| {
        spec("pivot-top-filter", "Top 10 Filter", vec![
            Field::new(NAME, "", Kind::Own(&ABOUT)),
            Field::new(END, "&Show", Kind::DropDown(vec![Choice::new("top", "Top"), Choice::new("bottom", "Bottom")])),
            Field::new(AMOUNT, "&How many", Kind::Edit { max_length: 255 }),
            Field::new(UNIT, "&Of", Kind::DropDown(vec![
                Choice::new("items", "Items"), Choice::new("percent", "Percent"), Choice::new("sum", "Sum"),
            ])),
            Field::new(MEASURE, "&By", Kind::DropDown(vec![Choice::new("", "")])),
        ])
    }),
];

fn spec(id: &'static str, title: &'static str, fields: Vec<Field>) -> Spec {
    Spec { id, title, accept: "OK", tabs: vec![Tab { id, label: title, fields }] }
}

fn arrow(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    session.local::<OpenArrow>().0
        .with_untracked(|arrow| arrow.as_ref().filter(|arrow| arrow.target == target).map(|arrow| arrow.target.clone()))
        .ok_or_else(|| "Open the filter arrow of a PivotTable's rows or columns and choose this there.".into())
}

fn field_name(choices: &PivotFilterChoices) -> String {
    choices.fields.iter().find(|(field, _)| *field == choices.field).map(|(_, name)| name.clone()).unwrap_or_default()
}

fn start(session: Session, _: &Target, state: &mut State) -> Live<()> {
    session.local::<OpenArrow>().0.with_untracked(|arrow| {
        let Some(Arrow { choices, start, .. }) = arrow else { return Live::Loading };
        let by_label = matches!(start, PivotRule::Label { .. });
        // The value of a choice starts with the field that is filtered.
        let named = |name: &str| format!("{}:{name}", choices.field);
        let tests = || {
            if matches!(start, PivotRule::Date { .. }) {
                return DATE_TESTS.iter().map(|(_, id, text)| Choice::new(named(id), *text)).collect();
            }
            TESTS.iter().filter(|(test, ..)| by_label || !is_pattern(*test))
                .map(|(_, id, text, _)| Choice::new(named(id), *text))
                .collect()
        };
        let value = |measure: u32| format!("{}:{measure}", choices.field);
        let measures = || (0..).zip(&choices.measures).map(|(index, name)| Choice::new(value(index), name.clone())).collect();
        let name = |test: PivotTest| TESTS.iter().find(|entry| entry.0 == test).map_or("equal", |entry| entry.1);
        match start {
            // The menu sets a period without a dialog.
            PivotRule::Period(_) => return Live::Loading,
            PivotRule::Label { test, text: operand, upper }
            | PivotRule::Date { test, date: operand, upper, .. }
            | PivotRule::Value { test, number: operand, upper, .. } => {
                state.set_choices(TEST, tests());
                state.set_choice(TEST, named(name(*test)));
                state.set_text(FIRST, operand.clone());
                state.set_text(UPPER, upper.clone().unwrap_or_default());
            }
            PivotRule::Top { by, smallest, amount, .. } => {
                state.set_choice(END, if *smallest { "bottom" } else { "top" });
                state.set_text(AMOUNT, amount.clone());
                state.set_choice(UNIT, match by {
                    PivotTop::Items => "items",
                    PivotTop::Percent => "percent",
                    PivotTop::Sum => "sum",
                });
            }
        }
        if let PivotRule::Date { whole_days, .. } = start {
            state.set_flag(WHOLE, *whole_days);
        }
        if let PivotRule::Value { measure, .. } | PivotRule::Top { measure, .. } = start {
            state.set_choices(MEASURE, measures());
            state.set_choice(MEASURE, value(*measure));
        }
        Live::Ready(())
    })
}

fn filter(state: &State, target: &Target) -> Result<Commit, String> {
    filter_by(state, target, false)
}

fn filter_dates(state: &State, target: &Target) -> Result<Commit, String> {
    filter_by(state, target, true)
}

fn filter_by(state: &State, target: &Target, dates: bool) -> Result<Commit, String> {
    const AGAIN: &str = "Open the filter arrow again.";
    // The field stands before the choice of the test or of the value field.
    let held = |id| state.choice(id).and_then(|choice| choice.split_once(':'));
    let tested = held(TEST);
    let measured = held(MEASURE);
    let field = tested.or(measured).and_then(|(field, _)| field.parse().ok()).ok_or(AGAIN)?;
    let measure = match measured {
        Some((_, measure)) => Some(measure.parse().map_err(|_| AGAIN)?),
        None => None,
    };
    let rule = match tested {
        Some((_, name)) => {
            let test = TESTS.iter().find(|entry| entry.1 == name).ok_or(AGAIN)?.0;
            let first = state.text(FIRST).to_owned();
            let upper = is_range(state).then(|| state.text(UPPER).to_owned());
            if first.is_empty() || upper.as_ref().is_some_and(String::is_empty) {
                return Err(if dates { "Enter a date." } else if measure.is_some() { "Enter a number." } else { "Enter a text to compare the labels with." }.into());
            }
            match measure {
                Some(measure) => PivotRule::Value { measure, test, number: first, upper },
                None if dates => PivotRule::Date { test, date: first, upper, whole_days: state.flag(WHOLE) == Some(true) },
                None => PivotRule::Label { test, text: first, upper },
            }
        }
        None => PivotRule::Top {
            measure: measure.ok_or(AGAIN)?,
            by: match state.choice(UNIT) {
                Some("percent") => PivotTop::Percent,
                Some("sum") => PivotTop::Sum,
                _ => PivotTop::Items,
            },
            smallest: state.choice(END) == Some("bottom"),
            amount: state.text(AMOUNT).to_owned(),
        },
    };
    Ok(Commit::Edit(target.batch(LABEL, ModelChange::FilterPivotBy { at: target.active, field, rule: Some(rule) })))
}
