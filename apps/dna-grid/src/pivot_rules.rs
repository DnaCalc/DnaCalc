//! Label Filters and Value Filters in the menu of a PivotTable's filter arrow, in Excel's order (dc-2y7n7).

use super::column_entries::{COMPONENT, FILTER_COMPONENT, Request, change_pivot, close};
use super::filter_menu::{self, Branch, Menu, Open};
use calc_skin::{ModelChange, PivotRule, PivotTest, PivotTop, query::PivotFilterChoices};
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
    let labels = choices.rules.iter().any(is_label);
    let values = choices.rules.iter().any(|rule| !is_label(rule));
    view! {
        {choices.by_label.then(|| entry(Branch::Labels, "L", "Label Filters", labels))}
        {choices.by_value.then(|| entry(Branch::Values, "V", "Value Filters", values))}
    }
}

fn is_label(rule: &PivotRule) -> bool {
    matches!(rule, PivotRule::Label { .. })
}

fn test_of(rule: &PivotRule) -> Option<PivotTest> {
    match rule {
        PivotRule::Label { test, .. } | PivotRule::Value { test, .. } => Some(*test),
        PivotRule::Top { .. } => None,
    }
}

/// The open submenu.
pub(super) fn submenus(session: Session, request: Request, choices: PivotFilterChoices) -> impl IntoView {
    let open = session.mounted::<Menu>().open;
    move || open.get().first().map(|open| submenu(session, request, *open, choices.clone()))
}

fn submenu(session: Session, request: Request, open: Open, choices: PivotFilterChoices) -> impl IntoView {
    let labels = open.branch == Branch::Labels;
    let title = if labels { "Label Filters" } else { "Value Filters" };
    let now = choices.rules.iter().find(|rule| is_label(rule) == labels).cloned();
    let entry = |label: &'static str, name: &'static str, command: &'static str, start: PivotRule| {
        let current = now.as_ref().is_some_and(|now| test_of(now) == test_of(&start));
        // The entry of the filter that is set opens with its text and numbers.
        let start = if current { now.clone().unwrap_or(start) } else { start };
        let choices = choices.clone();
        view! {
            <button type="button" role="menuitem" data-rule=name data-current=current.then_some("true")
                on:click=move |_| ask(session, command, choices.clone(), start.clone())>{label}</button>
        }
    };
    let tests: Vec<_> = pivot_filter::TESTS.iter().filter(|(test, ..)| labels || !pivot_filter::is_pattern(*test)).map(|&(test, name, _, label)| {
        let upper = matches!(test, PivotTest::Between | PivotTest::NotBetween).then(String::new);
        let (command, start) = if labels {
            (pivot_filter::LABELS, PivotRule::Label { test, text: String::new(), upper })
        } else {
            (pivot_filter::VALUES, PivotRule::Value { measure: 0, test, number: String::new(), upper })
        };
        let line = matches!(test, PivotTest::Equal | PivotTest::BeginsWith | PivotTest::Contains | PivotTest::GreaterThan | PivotTest::Between)
            .then(|| view! { <hr/> });
        view! { {line}{entry(label, name, command, start)} }
    }).collect();
    let top = (!labels).then(|| {
        let start = PivotRule::Top { measure: 0, by: PivotTop::Items, smallest: false, amount: "10".into() };
        view! { <hr/>{entry("Top 10…", "top", pivot_filter::TOP_TEN, start)} }
    });
    let field = choices.field;
    view! {
        <div class="dna-worksheet-menu dna-filter-menu" role="menu" aria-label=title tabindex="-1" data-depth="1"
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            on:keydown=move |event| filter_menu::on_key(session, &event)
            style:left=format!("{}px", open.x.max(0)) style:top=format!("{}px", open.y.max(0))
            style:translate=filter_menu::inside(open.x.max(0), open.y.max(0))>
            <button type="button" role="menuitem" data-rule="clear" disabled=now.is_none()
                on:click=move |_| change_pivot(session, request, "Clear Filter", ModelChange::FilterPivotBy {
                    at: request.at, field, rule: None,
                })>"Clear Filter"</button>
            {tests}
            {top}
        </div>
    }
}

fn ask(session: Session, command: &'static str, choices: PivotFilterChoices, start: PivotRule) {
    close(session);
    if let Ok(target) = Target::selection(session) {
        session.local::<pivot_filter::OpenArrow>().0.set(Some(pivot_filter::Arrow { target, choices, start }));
        let _ = session.command(command);
    }
}
