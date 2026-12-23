//! Label Filters, Date Filters and Value Filters in the menu of a PivotTable's filter arrow, in Excel's order (dc-2y7n7).

use super::column_entries::{COMPONENT, FILTER_COMPONENT, Request, change_pivot, close};
use super::filter_menu::{self, Branch, Menu, Open};
use calc_skin::{FilterPeriod, ModelChange, PivotRule, PivotTest, PivotTop, query::PivotFilterChoices};
use dna_kit::{Session, dialog::Target, dialogs::pivot_filter};
use leptos::prelude::*;

/// The entries that open the submenus, where the field can be filtered that way.
pub(super) fn branches(session: Session, choices: &PivotFilterChoices) -> impl IntoView + use<> {
    let open = session.mounted::<Menu>().open;
    let entry = move |branch: Branch, key: &'static str, label: &'static str, current: bool| view! {
        <button type="button" role="menuitem" aria-haspopup="menu"
            aria-expanded=move || open.with(|open| open.first().is_some_and(|open| open.branch == branch)).to_string()
            data-branch=format!("{branch:?}") data-key=key data-current=current.then_some("true")
            on:pointerenter=move |event| filter_menu::expand(session, branch, 0, filter_menu::element(&event), false)
            on:click=move |event| filter_menu::expand(session, branch, 0, filter_menu::element(&event), true)>{label}</button>
    };
    let set = |sort| choices.rules.iter().any(|rule| branch_of(rule) == sort);
    view! {
        {choices.by_label.then(|| entry(Branch::Labels, "L", "Label Filters", set(Branch::Labels)))}
        {choices.by_date.then(|| entry(Branch::Dates, "D", "Date Filters", set(Branch::Dates)))}
        {choices.by_value.then(|| entry(Branch::Values, "V", "Value Filters", set(Branch::Values)))}
    }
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
    let open = session.mounted::<Menu>().open;
    move || open.get().into_iter().enumerate()
        .map(|(index, open)| submenu(session, request, open, index + 1, choices.clone())).collect_view()
}

fn submenu(session: Session, request: Request, open: Open, depth: usize, choices: PivotFilterChoices) -> impl IntoView {
    let title = match open.branch {
        Branch::Labels => "Label Filters",
        Branch::Dates => "Date Filters",
        Branch::Periods => "All Dates in the Period",
        _ => "Value Filters",
    };
    let sort = if open.branch == Branch::Periods { Branch::Dates } else { open.branch };
    let now = choices.rules.iter().find(|rule| branch_of(rule) == sort).cloned();
    let field = choices.field;
    let clear = now.is_none();
    let entries = match open.branch {
        Branch::Dates => dates(session, request, &choices, now),
        Branch::Periods => periods(session, request, field, now, filter_menu::yearly_periods()),
        _ => tests(session, &choices, now, open.branch == Branch::Labels),
    };
    view! {
        <div class="dna-worksheet-menu dna-filter-menu" role="menu" aria-label=title tabindex="-1" data-depth=depth.to_string()
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            on:keydown=move |event| filter_menu::on_key(session, &event)
            style:left=format!("{}px", open.x.max(0)) style:top=format!("{}px", open.y.max(0))
            style:translate=filter_menu::inside(open.x.max(0), open.y.max(0))>
            {(open.branch != Branch::Periods).then(|| view! {
                <button type="button" role="menuitem" data-rule="clear" disabled=clear
                    on:pointerenter=move |_| close_deeper(session)
                    on:click=move |_| change_pivot(session, request, "Clear Filter", ModelChange::FilterPivotBy {
                        at: request.at, field, rule: None,
                    })>"Clear Filter"</button>
            })}
            {entries}
        </div>
    }
}

fn close_deeper(session: Session) {
    let open = session.mounted::<Menu>().open;
    if open.with_untracked(|open| open.len() > 1) {
        open.update(|open| open.truncate(1));
    }
}

/// An entry that asks for the text, date or number to compare with.
fn asking(
    session: Session,
    choices: &PivotFilterChoices,
    now: Option<&PivotRule>,
    (label, name, command): (&'static str, &'static str, &'static str),
    start: PivotRule,
) -> AnyView {
    let current = now.is_some_and(|now| branch_of(now) == branch_of(&start) && test_of(now) == test_of(&start)
        && !matches!(now, PivotRule::Period(_)));
    // The entry of the filter that is set opens with its text and numbers.
    let start = now.filter(|_| current).cloned().unwrap_or(start);
    let choices = choices.clone();
    view! {
        <button type="button" role="menuitem" data-rule=name data-current=current.then_some("true")
            on:pointerenter=move |_| close_deeper(session)
            on:click=move |_| ask(session, command, choices.clone(), start.clone())>{label}</button>
    }.into_any()
}

fn tests(session: Session, choices: &PivotFilterChoices, now: Option<PivotRule>, labels: bool) -> AnyView {
    let entry = |names, start| asking(session, choices, now.as_ref(), names, start);
    let tests: Vec<_> = pivot_filter::TESTS.iter().filter(|(test, ..)| labels || !pivot_filter::is_pattern(*test)).map(|&(test, name, _, label)| {
        let upper = matches!(test, PivotTest::Between | PivotTest::NotBetween).then(String::new);
        let (command, start) = if labels {
            (pivot_filter::LABELS, PivotRule::Label { test, text: String::new(), upper })
        } else {
            (pivot_filter::VALUES, PivotRule::Value { measure: 0, test, number: String::new(), upper })
        };
        let line = matches!(test, PivotTest::Equal | PivotTest::BeginsWith | PivotTest::Contains | PivotTest::GreaterThan | PivotTest::Between)
            .then(|| view! { <hr/> });
        view! { {line}{entry((label, name, command), start)} }
    }).collect();
    let top = (!labels).then(|| {
        let start = PivotRule::Top { measure: 0, by: PivotTop::Items, smallest: false, amount: "10".into() };
        view! { <hr/>{entry(("Top 10…", "top", pivot_filter::TOP_TEN), start)} }
    });
    view! { {tests}{top} }.into_any()
}

fn dates(session: Session, request: Request, choices: &PivotFilterChoices, now: Option<PivotRule>) -> AnyView {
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
    view! {
        <hr/>
        {entry("Equals…", "equal", PivotTest::Equal)}
        <hr/>
        {entry("Before…", "less", PivotTest::LessThan)}
        {entry("After…", "greater", PivotTest::GreaterThan)}
        {entry("Between…", "between", PivotTest::Between)}
        <hr/>
        {periods(session, request, choices.field, now.clone(), filter_menu::moving_periods())}
        <button type="button" role="menuitem" aria-haspopup="menu" data-branch="Periods" data-current=yearly.then_some("true")
            on:pointerenter=move |event| filter_menu::expand(session, Branch::Periods, 1, filter_menu::element(&event), false)
            on:click=move |event| filter_menu::expand(session, Branch::Periods, 1, filter_menu::element(&event), true)>
            "All Dates in the Period"</button>
        <hr/>
        <button type="button" role="menuitem" data-rule="custom" data-current=other.then_some("true")
            on:pointerenter=move |_| close_deeper(session)
            on:click=move |_| ask(session, pivot_filter::DATES, held.clone(), custom.clone())>"Custom Filter…"</button>
    }.into_any()
}

fn periods(
    session: Session,
    request: Request,
    field: u32,
    now: Option<PivotRule>,
    entries: Vec<Option<(&'static str, FilterPeriod)>>,
) -> AnyView {
    entries.into_iter().map(|entry| {
        let Some((label, period)) = entry else { return view! { <hr/> }.into_any() };
        let rule = PivotRule::Period(period);
        let current = now.as_ref() == Some(&rule);
        let yearly = matches!(period, FilterPeriod::InQuarter(_) | FilterPeriod::InMonth(_));
        view! {
            <button type="button" role="menuitem" data-rule=label data-current=current.then_some("true")
                on:pointerenter=move |_| if !yearly { close_deeper(session) }
                on:click=move |_| change_pivot(session, request, pivot_filter::LABEL, ModelChange::FilterPivotBy {
                    at: request.at, field, rule: Some(rule.clone()),
                })>{label}</button>
        }.into_any()
    }).collect_view().into_any()
}

fn ask(session: Session, command: &'static str, choices: PivotFilterChoices, start: PivotRule) {
    close(session);
    if let Ok(target) = Target::selection(session) {
        session.local::<pivot_filter::OpenArrow>().0.set(Some(pivot_filter::Arrow { target, choices, start }));
        let _ = session.command(command);
    }
}
