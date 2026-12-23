//! The menu of a filter arrow: sort, clear, filter by color, icon or condition, and the list of values (filter_list.rs).

use super::{
    cell_icons,
    column_entries::{APPLY_FILTER, COMPONENT, FILTER_COMPONENT, PICKER_ID, Request, close, submit},
    filter_list::{self, Draft, MONTHS},
};
use calc_skin::{
    CellFilter, CellIcon, ColumnFilter, FilterCondition, FilterContent, FilterPeriod, FilterTest, ModelChange, Refusal,
    grid::{Area, Key}, query::ColumnFilterChoices,
};
use dna_kit::{Session, dialog::Target, dialogs::column_filter, sort_dialog};
use leptos::{
    ev::KeyboardEvent,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{Element, HtmlElement, MouseEvent},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Branch {
    SortColor,
    FilterColor,
    Conditions,
    Periods,
    /// Label Filters, Date Filters and Value Filters of a PivotTable (pivot_rules.rs).
    Labels,
    Dates,
    Values,
}

/// A submenu with the place of the entry that opened it.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Open {
    pub(super) branch: Branch,
    pub(super) x: i32,
    pub(super) y: i32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Menu {
    pub(super) draft: RwSignal<Draft>,
    pub(super) open: RwSignal<Vec<Open>>,
}

/// Starts the list over for a menu that opens.
pub(super) fn begin(session: Session, choices: ColumnFilterChoices) {
    let menu = session.mounted::<Menu>();
    menu.open.set(Vec::new());
    menu.draft.set(Draft::new(choices));
}

pub(super) fn apply(session: Session, request: Request) {
    let draft = session.mounted::<Menu>().draft.get_untracked();
    let (chosen, blank) = draft.result();
    if chosen.iter().all(|chosen| !chosen) && blank != Some(true) {
        return;
    }
    let clear = chosen.iter().all(|chosen| *chosen) && blank != Some(false);
    if clear && !draft.choices.filtered {
        close(session);
        return;
    }
    let values = draft.choices.values.into_iter().zip(chosen).filter_map(|((value, _), chosen)| chosen.then_some(value)).collect();
    let change = ModelChange::SetColumnFilter { at: request.at, values, blank: blank.unwrap_or(false), clear };
    run(session, request, if clear { "Clear Column Filter" } else { "Apply Column Filter" }, change);
}

/// Closes the menu and makes one change to the column it was opened for.
fn run(session: Session, request: Request, label: &str, change: ModelChange) {
    close(session);
    if request.current(session) {
        submit(session, request, label, change);
    } else {
        session.refuse(Refusal::Invalid { reason: "The worksheet changed. Open the filter list again.".into() });
    }
}

/// The range of the filter whose arrow is open, its header row included.
fn filtered_area(session: Session, request: Request) -> Option<Area> {
    let dna_kit::Live::Ready(geometry) = untrack(|| session.worksheet_geometry()) else { return None };
    let at = request.at;
    geometry.body.auto_filter_areas.into_iter().find(|Area(first, last)| {
        (first.0, first.1, first.2) == (at.0, at.1, at.2) && (first.3..=last.3).contains(&at.3)
    })
}

fn sort(session: Session, request: Request, descending: bool) {
    let Some(area) = filtered_area(session, request) else { return };
    close(session);
    let sorted = Target::selection(session).and_then(|target| sort_dialog::sort_column(session, target, area, descending));
    if let Err(reason) = sorted {
        session.refuse(Refusal::Invalid { reason });
    }
}

/// Puts the rows that show this color on top.
fn sort_color(session: Session, at: Key, by: CellFilter) {
    close(session);
    let change = ModelChange::SortOnTop { selected: Area(at, at), at, by };
    match Target::selection(session) {
        Ok(target) => session.submit_for_review(target.batch("Sort by Color", change)),
        Err(reason) => session.refuse(Refusal::Invalid { reason }),
    }
}

fn open_dialog(session: Session, command: &'static str, start: Option<ColumnFilter>) {
    let choices = session.mounted::<Menu>().draft.with_untracked(|draft| draft.choices.clone());
    close(session);
    if let Ok(target) = Target::selection(session) {
        session.local::<column_filter::OpenArrow>().0.set(Some(column_filter::Arrow { target, choices, start }));
        let _ = session.command(command);
    }
}

/// What an entry of the conditions does.
#[derive(Clone, PartialEq)]
enum Step {
    /// Custom AutoFilter with these conditions, their values still to be typed.
    Ask(&'static [FilterTest]),
    Custom,
    TopTen,
    Set(ColumnFilter),
    Periods,
}

fn conditions(content: FilterContent) -> Vec<Option<(&'static str, Step)>> {
    use FilterTest::*;
    let ask = |label, tests| Some((label, Step::Ask(tests)));
    let mut entries = match content {
        FilterContent::Text => vec![
            ask("Equals…", &[Equal]),
            ask("Does Not Equal…", &[NotEqual]),
            None,
            ask("Begins With…", &[BeginsWith]),
            ask("Ends With…", &[EndsWith]),
            None,
            ask("Contains…", &[Contains]),
            ask("Does Not Contain…", &[NotContains]),
        ],
        FilterContent::Number => vec![
            ask("Equals…", &[Equal]),
            ask("Does Not Equal…", &[NotEqual]),
            None,
            ask("Greater Than…", &[GreaterThan]),
            ask("Greater Than Or Equal To…", &[GreaterThanOrEqual]),
            ask("Less Than…", &[LessThan]),
            ask("Less Than Or Equal To…", &[LessThanOrEqual]),
            ask("Between…", &[GreaterThanOrEqual, LessThanOrEqual]),
            None,
            Some(("Top 10…", Step::TopTen)),
            Some(("Above Average", Step::Set(ColumnFilter::Average { below: false }))),
            Some(("Below Average", Step::Set(ColumnFilter::Average { below: true }))),
        ],
        FilterContent::Date => [
            ask("Equals…", &[Equal]),
            None,
            ask("Before…", &[LessThan]),
            ask("After…", &[GreaterThan]),
            ask("Between…", &[GreaterThanOrEqual, LessThanOrEqual]),
            None,
        ].into_iter()
            .chain(moving_periods().into_iter().map(|entry| {
                entry.map(|(label, period)| (label, Step::Set(ColumnFilter::Period(period))))
            }))
            .chain([Some(("All Dates in the Period", Step::Periods))])
            .collect(),
    };
    entries.extend([None, Some(("Custom Filter…", Step::Custom))]);
    entries
}

/// The entries of the periods around today, with a line between the kinds.
pub(super) fn moving_periods() -> Vec<Option<(&'static str, FilterPeriod)>> {
    let period = |label, period| Some((label, period));
    vec![
        period("Tomorrow", FilterPeriod::Day(1)),
        period("Today", FilterPeriod::Day(0)),
        period("Yesterday", FilterPeriod::Day(-1)),
        None,
        period("Next Week", FilterPeriod::Week(1)),
        period("This Week", FilterPeriod::Week(0)),
        period("Last Week", FilterPeriod::Week(-1)),
        None,
        period("Next Month", FilterPeriod::Month(1)),
        period("This Month", FilterPeriod::Month(0)),
        period("Last Month", FilterPeriod::Month(-1)),
        None,
        period("Next Quarter", FilterPeriod::Quarter(1)),
        period("This Quarter", FilterPeriod::Quarter(0)),
        period("Last Quarter", FilterPeriod::Quarter(-1)),
        None,
        period("Next Year", FilterPeriod::Year(1)),
        period("This Year", FilterPeriod::Year(0)),
        period("Last Year", FilterPeriod::Year(-1)),
        None,
        period("Year to Date", FilterPeriod::YearToDate),
    ]
}

/// The entries of All Dates in the Period.
pub(super) fn yearly_periods() -> Vec<Option<(&'static str, FilterPeriod)>> {
    let quarters = ["Quarter 1", "Quarter 2", "Quarter 3", "Quarter 4"];
    (1..).zip(quarters).map(|(quarter, label)| Some((label, FilterPeriod::InQuarter(quarter))))
        .chain([None])
        .chain((1..).zip(MONTHS).map(|(month, label)| Some((label, FilterPeriod::InMonth(month)))))
        .collect()
}

fn periods() -> Vec<Option<(&'static str, Step)>> {
    yearly_periods().into_iter()
        .map(|entry| entry.map(|(label, period)| (label, Step::Set(ColumnFilter::Period(period)))))
        .collect()
}

/// Whether the column's filter came from this entry.
fn is_current(step: &Step, current: Option<&ColumnFilter>) -> bool {
    match (step, current) {
        (Step::Set(filter), Some(current)) => filter == current,
        (Step::TopTen, Some(ColumnFilter::Ranked { .. })) => true,
        (Step::Ask(tests), Some(ColumnFilter::Custom { and, conditions })) => {
            (*and || conditions.len() == 1) && conditions.iter().map(|condition| condition.test).eq(tests.iter().copied())
        }
        _ => false,
    }
}

fn take(session: Session, request: Request, step: Step) {
    let current = session.mounted::<Menu>().draft.with_untracked(|draft| draft.choices.current.clone());
    let kept = is_current(&step, current.as_ref());
    match step {
        Step::Set(filter) => run(session, request, "Filter Column", ModelChange::FilterColumn { at: request.at, filter }),
        Step::TopTen => open_dialog(session, column_filter::TOP_TEN, current),
        Step::Custom => open_dialog(session, column_filter::CUSTOM, current),
        Step::Ask(_) if kept => open_dialog(session, column_filter::CUSTOM, current),
        Step::Ask(tests) => {
            let conditions = tests.iter().map(|&test| FilterCondition { test, value: String::new() }).collect();
            open_dialog(session, column_filter::CUSTOM, Some(ColumnFilter::Custom { and: true, conditions }));
        }
        Step::Periods => {}
    }
}

/// Opens a submenu beside its entry, over the submenus of the same depth.
pub(super) fn expand(session: Session, branch: Branch, depth: usize, entry: Option<Element>, keyboard: bool) {
    let Some((entry, panel)) = entry.and_then(|entry| Some((entry.clone(), entry.closest("[data-dnacalc]").ok()??))) else { return };
    let open = session.mounted::<Menu>().open;
    if keyboard || open.with_untracked(|open| open.get(depth).is_none_or(|open| open.branch != branch)) {
        let place = Open {
            branch,
            x: panel.get_bounding_client_rect().right().floor() as i32,
            y: entry.get_bounding_client_rect().top().floor() as i32,
        };
        open.update(|open| {
            open.truncate(depth);
            open.push(place);
        });
    }
    let left = panel.get_bounding_client_rect().left();
    request_animation_frame(move || {
        let Some(child) = panel_at(depth + 1) else { return };
        let width = child.get_bounding_client_rect().width();
        // A submenu that would cover its parent goes to the other side.
        if child.get_bounding_client_rect().left() < panel.get_bounding_client_rect().right() - 1.0 && width <= left {
            let _ = child.style().set_property("left", &format!("{}px", (left - width).floor()));
        }
        if keyboard {
            move_focus(&child, None, 1);
        }
    });
}

fn panel_at(depth: usize) -> Option<HtmlElement> {
    document().query_selector(&format!("[data-dnacalc={COMPONENT}][data-depth='{depth}']")).ok()??.dyn_into().ok()
}

fn move_focus(panel: &Element, from: Option<&Element>, by: i32) {
    let Ok(list) = panel.query_selector_all("button:not(:disabled):not([tabindex='-1']), input, select") else { return };
    let shown = |item: &HtmlElement| item.get_bounding_client_rect().height() > 0.0;
    let items: Vec<HtmlElement> =
        (0..list.length()).filter_map(|index| list.item(index)?.dyn_into().ok()).filter(shown).collect();
    if items.is_empty() {
        return;
    }
    let count = items.len() as i32;
    let next = match from.and_then(|from| items.iter().position(|item| item.is_same_node(Some(from)))) {
        Some(index) => (index as i32 + by).rem_euclid(count),
        None if by < 0 => count - 1,
        None => 0,
    };
    let _ = items[next as usize].focus();
}

/// The keys of the menu. Only the Escape that closes it goes on to the page's own keys.
pub(super) fn on_key(session: Session, event: &KeyboardEvent) {
    let Some(target) = event.target().and_then(|target| target.dyn_into::<Element>().ok()) else { return };
    let Some(panel) = target.closest("[data-dnacalc]").ok().flatten() else { return };
    let depth: usize = panel.get_attribute("data-depth").and_then(|depth| depth.parse().ok()).unwrap_or(0);
    let open = session.mounted::<Menu>().open;
    let typing = target.get_attribute("type").as_deref() == Some("search");
    let button = target.tag_name() == "BUTTON";
    let key = event.key();
    // The button that opens or closes the dates under the year, month or day that has the keys.
    let toggle = target.closest(".dna-filter-date").ok().flatten()
        .and_then(|row| row.query_selector("button").ok().flatten())
        .and_then(|button| button.dyn_into::<HtmlElement>().ok());
    let choosing = target.tag_name() == "SELECT";
    match key.as_str() {
        "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" if choosing => {
            event.stop_propagation();
            return;
        }
        "ArrowLeft" | "ArrowRight" if toggle.is_some() => {
            let open = if key == "ArrowRight" { "false" } else { "true" };
            if let Some(button) = toggle.filter(|button| button.get_attribute("aria-expanded").as_deref() == Some(open)) {
                button.click();
            }
        }
        "Enter" if !button => { let _ = session.command(APPLY_FILTER); }
        "Escape" if depth == 0 => return,
        "ArrowDown" => move_focus(&panel, Some(&target), 1),
        "ArrowUp" => move_focus(&panel, Some(&target), -1),
        "ArrowRight" if button && target.has_attribute("aria-haspopup") => {
            if let Some(button) = target.dyn_ref::<HtmlElement>() {
                button.click();
            }
        }
        "ArrowLeft" | "Escape" if depth > 0 => {
            let branch = open.with_untracked(|open| open.get(depth - 1).map(|open| open.branch));
            open.update(|open| open.truncate(depth - 1));
            if let Some(entry) = panel_at(depth - 1).zip(branch)
                .and_then(|(parent, branch)| parent.query_selector(&format!("[data-branch='{branch:?}']")).ok().flatten())
                .and_then(|entry| entry.dyn_into::<HtmlElement>().ok())
            {
                let _ = entry.focus();
            }
        }
        letter if depth == 0 && !typing && !choosing && !event.ctrl_key() && !event.alt_key() && !event.meta_key() => {
            let entry = panel.query_selector(&format!("[data-key='{}']", letter.to_ascii_uppercase())).ok().flatten()
                .filter(|_| letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic());
            let Some(entry) = entry.and_then(|entry| entry.dyn_into::<HtmlElement>().ok()) else {
                event.stop_propagation();
                return;
            };
            if entry.tag_name() == "BUTTON" { entry.click() } else { let _ = entry.focus(); }
        }
        _ => {
            event.stop_propagation();
            return;
        }
    }
    event.prevent_default();
    event.stop_propagation();
}

pub(super) fn element(event: &MouseEvent) -> Option<Element> {
    event.current_target()?.dyn_into().ok()
}

/// Keeps a menu that would leave the window inside it.
pub(super) fn inside(x: i32, y: i32) -> String {
    format!("min(0px, 100vw - 1px - {x}px - 100%) min(0px, 100vh - 1px - {y}px - 100%)")
}

pub(super) fn view(session: Session, request: Request, x: i32, y: i32) -> impl IntoView {
    let menu = session.mounted::<Menu>();
    let choices = menu.draft.with_untracked(|draft| draft.choices.clone());
    let (up, down) = match choices.content {
        FilterContent::Text => ("Sort A to Z", "Sort Z to A"),
        FilterContent::Number => ("Sort Smallest to Largest", "Sort Largest to Smallest"),
        FilterContent::Date => ("Sort Oldest to Newest", "Sort Newest to Oldest"),
    };
    let filters = match choices.content {
        FilterContent::Text => "Text Filters",
        FilterContent::Number => "Number Filters",
        FilterContent::Date => "Date Filters",
    };
    let colored = [choices.fills.len(), choices.fonts.len(), choices.icons.len()].into_iter().any(|count| count > 1);
    let no_colors = (!colored).then(|| choices.colors_unread.clone().unwrap_or_else(|| "The column's cells look the same.".into()));
    let expanded = move |branch| menu.open.with(|open| open.first().is_some_and(|open| open.branch == branch)).to_string();
    let branch = move |branch: Branch, key: &'static str, label: &'static str, off: Option<String>, current: bool| view! {
        <button type="button" role="menuitem" aria-haspopup="menu" aria-expanded=move || expanded(branch)
            data-branch=format!("{branch:?}") data-key=key data-current=current.then_some("true")
            disabled=off.is_some() title=off
            on:pointerenter=move |event| expand(session, branch, 0, element(&event), false)
            on:click=move |event| expand(session, branch, 0, element(&event), true)>{label}</button>
    };
    let close_branches = move |_| menu.open.update(|open| open.clear());
    let filtered = choices.filtered;
    let by_color = choices.color.is_some() || choices.icon.is_some();
    let by_condition = choices.current.is_some();
    let clear_label = format!("Clear Filter From \"{}\"", choices.name);
    let at = request.at;
    view! {
        <div id=PICKER_ID class="dna-worksheet-menu dna-filter-menu"
            role="dialog" aria-label="AutoFilter" tabindex="0" data-depth="0"
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            on:keydown=move |event| on_key(session, &event)
            style:left=format!("{}px", x.max(0)) style:top=format!("{}px", y.max(0)) style:translate=inside(x.max(0), y.max(0))>
            <button type="button" role="menuitem" data-key="S" data-filter-entry="sort-up" on:pointerenter=close_branches
                on:click=move |_| sort(session, request, false)>{up}</button>
            <button type="button" role="menuitem" data-key="O" data-filter-entry="sort-down" on:pointerenter=close_branches
                on:click=move |_| sort(session, request, true)>{down}</button>
            {branch(Branch::SortColor, "T", "Sort by Color", None, false)}
            <hr/>
            <button type="button" role="menuitem" data-key="C" data-filter-entry="clear" disabled=!filtered
                on:pointerenter=close_branches
                on:click=move |_| run(session, request, "Clear Column Filter", ModelChange::SetColumnFilter {
                    at, values: Vec::new(), blank: false, clear: true,
                })>{clear_label}</button>
            {branch(Branch::FilterColor, "I", "Filter by Color", no_colors, by_color)}
            {branch(Branch::Conditions, "F", filters, None, by_condition)}
            <div class="dna-filter-choices" on:pointerenter=close_branches>
                {filter_list::view(menu.draft)}
                {filter_list::buttons(session, menu.draft)}
            </div>
        </div>
        {move || menu.open.get().into_iter().enumerate()
            .map(|(index, open)| submenu(session, request, open, index + 1)).collect_view()}
    }
}

fn submenu(session: Session, request: Request, open: Open, depth: usize) -> impl IntoView {
    let choices = session.mounted::<Menu>().draft.with_untracked(|draft| draft.choices.clone());
    let (title, entries) = match open.branch {
        Branch::SortColor => ("Sort by Color", colors(session, request, &choices, true)),
        Branch::FilterColor => ("Filter by Color", colors(session, request, &choices, false)),
        Branch::Conditions => ("Conditions", steps(session, request, conditions(choices.content), &choices, depth)),
        // A sheet's filter has no such entries.
        Branch::Labels | Branch::Dates | Branch::Values => ("", ().into_any()),
        Branch::Periods => ("All Dates in the Period", steps(session, request, periods(), &choices, depth)),
    };
    view! {
        <div class="dna-worksheet-menu dna-filter-menu" role="menu" aria-label=title tabindex="-1" data-depth=depth.to_string()
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            on:keydown=move |event| on_key(session, &event)
            style:left=format!("{}px", open.x.max(0)) style:top=format!("{}px", open.y.max(0)) style:translate=inside(open.x.max(0), open.y.max(0))>
            {entries}
        </div>
    }
}

fn steps(
    session: Session,
    request: Request,
    entries: Vec<Option<(&'static str, Step)>>,
    choices: &ColumnFilterChoices,
    depth: usize,
) -> AnyView {
    let current = choices.current.as_ref();
    // A filter no other entry stands for is a custom one.
    let other = current.is_some() && !entries.iter().chain(&periods()).flatten().any(|(_, step)| is_current(step, current));
    entries
        .into_iter()
        .map(|entry| {
            let Some((label, step)) = entry else { return view! { <hr/> }.into_any() };
            if step == Step::Periods {
                return view! {
                    <button type="button" role="menuitem" aria-haspopup="menu" data-branch="Periods"
                        on:pointerenter=move |event| expand(session, Branch::Periods, depth, element(&event), false)
                        on:click=move |event| expand(session, Branch::Periods, depth, element(&event), true)>{label}</button>
                }.into_any();
            }
            let here = is_current(&step, current) || other && step == Step::Custom;
            let close_deeper = move |_| session.mounted::<Menu>().open.update(|open| open.truncate(depth));
            view! {
                <button type="button" role="menuitem" data-current=here.then_some("true")
                    on:pointerenter=close_deeper
                    on:click=move |_| take(session, request, step.clone())>{label}</button>
            }.into_any()
        })
        .collect_view()
        .into_any()
}

/// What one entry of Filter by Color or Sort by Color shows.
#[derive(Clone)]
enum Look {
    Color(String),
    Icon(CellIcon),
    /// No Fill, the automatic font color, or no icon.
    Without(&'static str),
}

/// The column's fills, then its font colors, then its icons.
fn colors(session: Session, request: Request, choices: &ColumnFilterChoices, sorting: bool) -> AnyView {
    let part = |looks: Vec<(Look, Key)>, by: CellFilter, title: &'static str, current: Option<usize>| {
        if looks.len() < 2 && !(sorting && looks.iter().any(|(look, _)| !matches!(look, Look::Without(_)))) {
            return None;
        }
        let entries = looks.into_iter().enumerate().map(|(index, (look, at))| {
            let act = move |_| {
                if sorting {
                    sort_color(session, at, by);
                } else {
                    run(session, request, "Filter by Color", ModelChange::FilterByCell { at, by });
                }
            };
            let current = (!sorting && current == Some(index)).then_some("true");
            let label = match &look {
                Look::Color(color) => color.clone(),
                // A set's name starts with the number of its icons.
                Look::Icon(icon) => format!("Icon {} of {}", icon.index + 1, icon.set.chars().next().unwrap_or('?')),
                Look::Without(text) => (*text).into(),
            };
            let shown = label.clone();
            view! {
                <button type="button" role="menuitem" data-color=label data-current=current on:click=act>
                    {match look {
                        Look::Color(color) => view! {
                            <span class="dna-filter-swatch" role="img" aria-label=shown style:background=color></span>
                        }.into_any(),
                        Look::Icon(icon) => view! {
                            <span class="dna-filter-icon" role="img" aria-label=shown style:background-image=cell_icons::image(&icon)></span>
                        }.into_any(),
                        Look::Without(text) => text.into_any(),
                    }}
                </button>
            }
        }).collect_view();
        Some(view! {
            <div role="group" aria-label=title>
                <p class="dna-filter-title">{title}</p>
                {entries}
            </div>
        })
    };
    let colors = |list: &[calc_skin::FilterColor], none: &'static str| -> Vec<(Look, Key)> {
        list.iter().map(|color| (color.color.clone().map_or(Look::Without(none), Look::Color), color.at)).collect()
    };
    let chosen = |list: &[calc_skin::FilterColor], by: CellFilter| {
        let chosen = choices.color.as_ref().filter(|chosen| chosen.by == by)?;
        list.iter().position(|color| color.color == chosen.color)
    };
    // Cells without an icon cannot be put on top.
    let icons = choices.icons.iter().filter(|(icon, _)| !sorting || icon.is_some())
        .map(|(icon, at)| (icon.clone().map_or(Look::Without("No Icon"), Look::Icon), *at)).collect();
    let title = |sort, filter| if sorting { sort } else { filter };
    let custom = sorting.then(|| view! {
        <button type="button" role="menuitem" data-filter-entry="custom-sort" on:click=move |_| {
            let area = filtered_area(session, request);
            close(session);
            if let (Some(area), Ok(target)) = (area, Target::selection(session))
                && let Err(reason) = sort_dialog::open_over(session, target, area)
            {
                session.refuse(Refusal::Invalid { reason });
            }
        }>"Custom Sort…"</button>
    });
    view! {
        {part(colors(&choices.fills, "No Fill"), CellFilter::Fill, title("Sort by Cell Color", "Filter by Cell Color"),
            chosen(&choices.fills, CellFilter::Fill))}
        {part(colors(&choices.fonts, "Automatic"), CellFilter::Font, title("Sort by Font Color", "Filter by Font Color"),
            chosen(&choices.fonts, CellFilter::Font))}
        {part(icons, CellFilter::Icon, title("Sort by Conditional Formatting Icon", "Filter by Cell Icon"), choices.icon.map(|icon| icon as usize))}
        {custom}
    }.into_any()
}
