//! Label Filters, Date Filters and Value Filters in the menu of a PivotTable's filter arrow, in Excel's order (dc-2y7n7).

use super::column_entries::{Request, change_pivot, close};
use super::filter_menu::{self, Branch, Entry};
use calc_skin::{FilterPeriod, ModelChange, PivotRule, PivotTest, PivotTop, query::PivotFilterChoices};
use dna_kit::{Session, dialog::Target, dialogs::pivot_filter};
use leptos::prelude::*;

/// The entries that open the submenus, where the field can be filtered that way.
pub(super) fn branches(choices: &PivotFilterChoices) -> Vec<Entry> {
    let set = |sort| choices.rules.iter().any(|rule| branch_of(rule) == sort);
    [
        (choices.by_label, Branch::Labels, 'L', "Label Filters"),
        (choices.by_date, Branch::Dates, 'D', "Date Filters"),
        (choices.by_value, Branch::Values, 'V', "Value Filters"),
    ].into_iter().filter(|(offered, ..)| *offered)
        .map(|(_, branch, key, label)| Entry::branch(branch, label).key(key).current(set(branch))).collect()
}

/// The submenu a filter came from.
fn branch_of(rule: &PivotRule) -> Branch {
    match rule {
        PivotRule::Label { .. } => Branch::Labels,
        PivotRule::Date { .. } | PivotRule::Period(_) => Branch::Dates,
        PivotRule::Value { .. } | PivotRule::Top { .. } => Branch::Values,
    }
}

fn test_of(rule: &PivotRule) -> Option<PivotTest> {
    match rule {
        PivotRule::Label { test, .. } | PivotRule::Date { test, .. } | PivotRule::Value { test, .. } => Some(*test),
        PivotRule::Period(_) | PivotRule::Top { .. } => None,
    }
}

/// The open submenus.
pub(super) fn submenus(session: Session, request: Request, choices: PivotFilterChoices) -> impl IntoView {
    filter_menu::submenus(session, move |branch| submenu(session, request, branch, &choices))
}

fn submenu(session: Session, request: Request, branch: Branch, choices: &PivotFilterChoices) -> (&'static str, Vec<Entry>) {
    let sort = if branch == Branch::Periods { Branch::Dates } else { branch };
    let now = choices.rules.iter().find(|rule| branch_of(rule) == sort).cloned();
    let field = choices.field;
    if branch == Branch::Periods {
        return ("All Dates in the Period", periods(session, request, field, now.as_ref(), filter_menu::yearly_periods()));
    }
    let clear = Entry::new(("data-rule", "clear"), "Clear Filter", move || {
        change_pivot(session, request, "Clear Filter", ModelChange::FilterPivotBy { at: request.at, field, rule: None });
    }).off(now.is_none().then(String::new));
    let (title, entries) = match branch {
        Branch::Dates => ("Date Filters", dates(session, request, choices, now)),
        Branch::Labels => ("Label Filters", tests(session, choices, now.as_ref(), true)),
        _ => ("Value Filters", tests(session, choices, now.as_ref(), false)),
    };
    (title, std::iter::once(clear).chain(entries).collect())
}

/// An entry that asks for the text, date or number to compare with.
fn asking(
    session: Session,
    choices: &PivotFilterChoices,
    now: Option<&PivotRule>,
    (label, name, command): (&'static str, &'static str, &'static str),
    start: PivotRule,
) -> Entry {
    let current = now.is_some_and(|now| branch_of(now) == branch_of(&start) && test_of(now) == test_of(&start)
        && !matches!(now, PivotRule::Period(_)));
    // The entry of the filter that is set opens with its text and numbers.
    let start = now.filter(|_| current).cloned().unwrap_or(start);
    let choices = choices.clone();
    Entry::new(("data-rule", name), label, move || ask(session, command, choices.clone(), start.clone())).current(current)
}

fn tests(session: Session, choices: &PivotFilterChoices, now: Option<&PivotRule>, labels: bool) -> Vec<Entry> {
    let mut entries = Vec::new();
    for &(test, name, _, label) in pivot_filter::TESTS.iter().filter(|(test, ..)| labels || !pivot_filter::is_pattern(*test)) {
        let upper = matches!(test, PivotTest::Between | PivotTest::NotBetween).then(String::new);
        let (command, start) = if labels {
            (pivot_filter::LABELS, PivotRule::Label { test, text: String::new(), upper })
        } else {
            (pivot_filter::VALUES, PivotRule::Value { measure: 0, test, number: String::new(), upper })
        };
        if matches!(test, PivotTest::Equal | PivotTest::BeginsWith | PivotTest::Contains | PivotTest::GreaterThan | PivotTest::Between) {
            entries.push(Entry::line());
        }
        entries.push(asking(session, choices, now, (label, name, command), start));
    }
    if !labels {
        let start = PivotRule::Top { measure: 0, by: PivotTop::Items, smallest: false, amount: "10".into() };
        entries.extend([Entry::line(), asking(session, choices, now, ("Top 10…", "top", pivot_filter::TOP_TEN), start)]);
    }
    entries
}

fn dates(session: Session, request: Request, choices: &PivotFilterChoices, now: Option<PivotRule>) -> Vec<Entry> {
    let entry = |label, name, test: PivotTest| {
        let upper = matches!(test, PivotTest::Between).then(String::new);
        asking(session, choices, now.as_ref(), (label, name, pivot_filter::DATES), PivotRule::Date { test, date: String::new(), upper, whole_days: false })
    };
    let yearly = matches!(now, Some(PivotRule::Period(FilterPeriod::InQuarter(_) | FilterPeriod::InMonth(_))));
    // Every other comparison is one of the custom ones.
    let other = matches!(now, Some(PivotRule::Date { test, .. })
        if !matches!(test, PivotTest::Equal | PivotTest::LessThan | PivotTest::GreaterThan | PivotTest::Between));
    let custom = now.clone().filter(|now| matches!(now, PivotRule::Date { .. }))
        .unwrap_or(PivotRule::Date { test: PivotTest::Equal, date: String::new(), upper: None, whole_days: false });
    let held = choices.clone();
    let mut entries = vec![
        Entry::line(),
        entry("Equals…", "equal", PivotTest::Equal),
        Entry::line(),
        entry("Before…", "less", PivotTest::LessThan),
        entry("After…", "greater", PivotTest::GreaterThan),
        entry("Between…", "between", PivotTest::Between),
        Entry::line(),
    ];
    entries.extend(periods(session, request, choices.field, now.as_ref(), filter_menu::moving_periods()));
    entries.extend([
        Entry::branch(Branch::Periods, "All Dates in the Period").current(yearly),
        Entry::line(),
        Entry::new(("data-rule", "custom"), "Custom Filter…", move || ask(session, pivot_filter::DATES, held.clone(), custom.clone()))
            .current(other),
    ]);
    entries
}

fn periods(
    session: Session,
    request: Request,
    field: u32,
    now: Option<&PivotRule>,
    entries: Vec<Option<(&'static str, FilterPeriod)>>,
) -> Vec<Entry> {
    entries.into_iter().map(|entry| {
        let Some((label, period)) = entry else { return Entry::line() };
        let rule = PivotRule::Period(period);
        let current = now == Some(&rule);
        Entry::new(("data-rule", label), label, move || {
            change_pivot(session, request, pivot_filter::LABEL, ModelChange::FilterPivotBy { at: request.at, field, rule: Some(rule.clone()) });
        }).current(current)
    }).collect()
}

fn ask(session: Session, command: &'static str, choices: PivotFilterChoices, start: PivotRule) {
    close(session);
    if let Ok(target) = Target::selection(session) {
        session.local::<pivot_filter::OpenArrow>().0.set(Some(pivot_filter::Arrow { target, choices, start }));
        let _ = session.command(command);
    }
}
