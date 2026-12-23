//! The menu of a filter arrow: sort, clear, filter by color or condition, search, and the list of values.

use super::column_entries::{APPLY_FILTER, COMPONENT, FILTER_COMPONENT, PICKER_ID, Request, close, submit};
use calc_skin::{
    CellFilter, ColumnFilter, FilterColor, FilterCondition, FilterContent, FilterPeriod, FilterTest, ModelChange, Refusal,
    grid::Area, query::ColumnFilterChoices,
};
use dna_kit::{Session, dialog::Target, dialogs::column_filter, sort_dialog};
use leptos::{
    ev::KeyboardEvent,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{Element, HtmlElement, MouseEvent},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Branch {
    SortColor,
    FilterColor,
    Conditions,
    Periods,
}

/// A submenu with the place of the entry that opened it.
#[derive(Clone, Copy, PartialEq)]
struct Open {
    branch: Branch,
    x: i32,
    y: i32,
}

/// Whether the search finds this label, small letters and capitals alike: anywhere in it, or with a wildcard the whole
/// of it (Excel, dc-2y7n7). `*` stands for any text, `?` for one character, and `~` before them for the sign itself.
fn found(label: &str, search: &str) -> bool {
    #[derive(PartialEq)]
    enum Part {
        Any,
        One,
        Sign(char),
    }
    let mut parts = Vec::new();
    let search = search.to_lowercase();
    let mut signs = search.chars().peekable();
    while let Some(sign) = signs.next() {
        parts.push(match sign {
            '*' => Part::Any,
            '?' => Part::One,
            '~' => Part::Sign(signs.next_if(|next| matches!(next, '*' | '?' | '~')).unwrap_or('~')),
            sign => Part::Sign(sign),
        });
    }
    let label = label.to_lowercase();
    if parts.iter().all(|part| matches!(part, Part::Sign(_))) {
        let plain: String = parts.iter().map(|part| if let Part::Sign(sign) = part { *sign } else { ' ' }).collect();
        return label.contains(&plain);
    }
    // Which beginnings of the label the parts so far can stand for.
    let label: Vec<char> = label.chars().collect();
    let mut ends = vec![false; label.len() + 1];
    ends[0] = true;
    for part in parts {
        let mut next = vec![false; ends.len()];
        for at in 0..ends.len() {
            next[at] = match part {
                Part::Any => ends[at] || at > 0 && next[at - 1],
                Part::One => at > 0 && ends[at - 1],
                Part::Sign(sign) => at > 0 && ends[at - 1] && label[at - 1] == sign,
            };
        }
        ends = next;
    }
    ends[label.len()]
}

/// The list as the person has it now.
#[derive(Clone, Default)]
struct Draft {
    choices: ColumnFilterChoices,
    search: String,
    /// While something is searched: which of the values found are ticked.
    found: Vec<bool>,
    add: bool,
}

impl Draft {
    fn label(&self, index: usize) -> &str {
        self.choices.labels.get(index).unwrap_or(&self.choices.values[index].0)
    }

    fn searching(&self) -> bool {
        !self.search.is_empty()
    }

    fn listed(&self, index: usize) -> bool {
        !self.searching() || found(self.label(index), &self.search)
    }

    fn chosen(&self, index: usize) -> bool {
        if self.searching() { self.found.get(index) == Some(&true) } else { self.choices.values[index].1 }
    }

    fn choose(&mut self, index: usize, chosen: bool) {
        if self.searching() {
            self.found[index] = chosen;
        } else {
            self.choices.values[index].1 = chosen;
        }
    }

    /// Whether all, none or some of the listed entries are ticked.
    fn all(&self) -> Option<bool> {
        let blank = self.choices.blank.filter(|_| !self.searching());
        let mut ticks = (0..self.choices.values.len()).filter(|&index| self.listed(index)).map(|index| self.chosen(index)).chain(blank);
        let first = ticks.next()?;
        ticks.all(|tick| tick == first).then_some(first)
    }

    fn choose_all(&mut self, chosen: bool) {
        for index in 0..self.choices.values.len() {
            if self.listed(index) {
                self.choose(index, chosen);
            }
        }
        if !self.searching() && self.choices.blank.is_some() {
            self.choices.blank = Some(chosen);
        }
    }

    /// The values the filter lets through after OK, and whether it lets blank cells through.
    fn result(&self) -> (Vec<bool>, Option<bool>) {
        if !self.searching() {
            return (self.choices.values.iter().map(|value| value.1).collect(), self.choices.blank);
        }
        let kept = |index: usize| self.add && self.choices.values[index].1;
        (
            (0..self.choices.values.len()).map(|index| if self.listed(index) { self.chosen(index) } else { kept(index) }).collect(),
            self.choices.blank.map(|blank| blank && self.add),
        )
    }
}

#[derive(Clone, Copy, Default)]
struct Menu {
    draft: RwSignal<Draft>,
    open: RwSignal<Vec<Open>>,
}

/// Starts the list over for a menu that opens.
pub(super) fn begin(session: Session, choices: ColumnFilterChoices) {
    let menu = session.mounted::<Menu>();
    menu.open.set(Vec::new());
    menu.draft.set(Draft { choices, ..Draft::default() });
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
fn sort_color(session: Session, color: &FilterColor, by: CellFilter) {
    close(session);
    let change = ModelChange::SortOnTop { selected: Area(color.at, color.at), at: color.at, by };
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
    let period = |label, period| Some((label, Step::Set(ColumnFilter::Period(period))));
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
        FilterContent::Date => vec![
            ask("Equals…", &[Equal]),
            None,
            ask("Before…", &[LessThan]),
            ask("After…", &[GreaterThan]),
            ask("Between…", &[GreaterThanOrEqual, LessThanOrEqual]),
            None,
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
            Some(("All Dates in the Period", Step::Periods)),
        ],
    };
    entries.extend([None, Some(("Custom Filter…", Step::Custom))]);
    entries
}

fn periods() -> Vec<Option<(&'static str, Step)>> {
    let step = |period| Step::Set(ColumnFilter::Period(period));
    let quarters = ["Quarter 1", "Quarter 2", "Quarter 3", "Quarter 4"];
    let months = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
    ];
    (1..).zip(quarters).map(|(quarter, label)| Some((label, step(FilterPeriod::InQuarter(quarter)))))
        .chain([None])
        .chain((1..).zip(months).map(|(month, label)| Some((label, step(FilterPeriod::InMonth(month))))))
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
fn expand(session: Session, branch: Branch, depth: usize, entry: Option<Element>, keyboard: bool) {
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
    let Ok(list) = panel.query_selector_all("button:not(:disabled), input") else { return };
    let items: Vec<HtmlElement> = (0..list.length()).filter_map(|index| list.item(index)?.dyn_into().ok()).collect();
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
fn on_key(session: Session, event: &KeyboardEvent) {
    let Some(target) = event.target().and_then(|target| target.dyn_into::<Element>().ok()) else { return };
    let Some(panel) = target.closest("[data-dnacalc]").ok().flatten() else { return };
    let depth: usize = panel.get_attribute("data-depth").and_then(|depth| depth.parse().ok()).unwrap_or(0);
    let open = session.mounted::<Menu>().open;
    let typing = target.get_attribute("type").as_deref() == Some("search");
    let button = target.tag_name() == "BUTTON";
    let key = event.key();
    match key.as_str() {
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
        letter if depth == 0 && !typing && !event.ctrl_key() && !event.alt_key() && !event.meta_key() => {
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

fn element(event: &MouseEvent) -> Option<Element> {
    event.current_target()?.dyn_into().ok()
}

/// Keeps a menu that would leave the window inside it.
fn inside(x: i32, y: i32) -> String {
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
    let colored = choices.fills.len() > 1 || choices.fonts.len() > 1;
    let no_colors = (!colored).then(|| choices.colors_unread.clone().unwrap_or_else(|| "The column's cells show one color.".into()));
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
    let by_color = choices.color.is_some();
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
                {search(menu)}
                {values(menu)}
                <div class="dna-filter-list-buttons">
                    <button type="button" data-command=APPLY_FILTER
                        disabled=move || menu.draft.with(|draft| {
                            let (chosen, blank) = draft.result();
                            chosen.iter().all(|chosen| !chosen) && blank != Some(true)
                        })
                        on:click=move |_| { let _ = session.command(APPLY_FILTER); }>"OK"</button>
                    <button type="button" on:click=move |_| { let _ = session.command("edit.cancel"); }>"Cancel"</button>
                </div>
            </div>
        </div>
        {move || menu.open.get().into_iter().enumerate()
            .map(|(index, open)| submenu(session, request, open, index + 1)).collect_view()}
    }
}

fn search(menu: Menu) -> impl IntoView {
    view! {
        <input type="search" placeholder="Search" aria-label="Search" data-key="E" autocomplete="off"
            prop:value=move || menu.draft.with(|draft| draft.search.clone())
            on:input=move |event| menu.draft.update(|draft| {
                draft.search = event_target_value(&event);
                draft.found = vec![true; draft.choices.values.len()];
            })/>
    }
}

fn values(menu: Menu) -> impl IntoView {
    let draft = menu.draft;
    let count = draft.with_untracked(|draft| draft.choices.values.len());
    let searching = Memo::new(move |_| draft.with(Draft::searching));
    let entry = move |index: usize| {
        let (value, label) = draft.with_untracked(|draft| (draft.choices.values[index].0.clone(), draft.label(index).to_owned()));
        view! {
            <label hidden=move || !draft.with(|draft| draft.listed(index))>
                <input type="checkbox" value=value prop:checked=move || draft.with(|draft| draft.chosen(index))
                    on:change=move |event| draft.update(|draft| draft.choose(index, event_target_checked(&event)))/>
                <span>{label}</span>
            </label>
        }
    };
    let blank = draft.with_untracked(|draft| draft.choices.blank.is_some());
    view! {
        <div class="dna-filter-value-list">
            <label>
                <input type="checkbox" data-filter-entry="select-all"
                    prop:checked=move || draft.with(|draft| draft.all() == Some(true))
                    prop:indeterminate=move || draft.with(|draft| draft.all().is_none())
                    on:change=move |event| draft.update(|draft| draft.choose_all(event_target_checked(&event)))/>
                <span>{move || if searching.get() { "(Select All Search Results)" } else { "(Select All)" }}</span>
            </label>
            <label hidden=move || !searching.get()>
                <input type="checkbox" data-filter-entry="add" prop:checked=move || draft.with(|draft| draft.add)
                    on:change=move |event| draft.update(|draft| draft.add = event_target_checked(&event))/>
                <span>"Add current selection to filter"</span>
            </label>
            <div role="group" aria-label="Filter values">
                {(0..count).map(entry).collect_view()}
                {blank.then(|| view! {
                    <label hidden=move || searching.get()>
                        <input type="checkbox" value=""
                            prop:checked=move || draft.with(|draft| draft.choices.blank == Some(true))
                            on:change=move |event| draft.update(|draft| draft.choices.blank = Some(event_target_checked(&event)))/>
                        <span>"(Blanks)"</span>
                    </label>
                })}
            </div>
        </div>
    }
}

fn submenu(session: Session, request: Request, open: Open, depth: usize) -> impl IntoView {
    let choices = session.mounted::<Menu>().draft.with_untracked(|draft| draft.choices.clone());
    let (title, entries) = match open.branch {
        Branch::SortColor => ("Sort by Color", colors(session, request, &choices, true)),
        Branch::FilterColor => ("Filter by Color", colors(session, request, &choices, false)),
        Branch::Conditions => ("Conditions", steps(session, request, conditions(choices.content), &choices, depth)),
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

/// The swatches of the column's fills, then of its font colors.
fn colors(session: Session, request: Request, choices: &ColumnFilterChoices, sorting: bool) -> AnyView {
    let part = |list: &[FilterColor], by: CellFilter, title: &'static str, none: &'static str| {
        if list.len() < 2 && !(sorting && list.iter().any(|color| color.color.is_some())) {
            return None;
        }
        let entries = |list: Vec<FilterColor>| list.into_iter().map(|color| {
            let current = !sorting && choices.color.as_ref().is_some_and(|chosen| chosen.by == by && chosen.color == color.color);
            let label = color.color.clone().unwrap_or_else(|| none.into());
            let swatch = color.color.clone();
            let shown = label.clone();
            let act = move |_| {
                if sorting {
                    sort_color(session, &color, by);
                } else {
                    run(session, request, "Filter by Color", ModelChange::FilterByCell { at: color.at, by });
                }
            };
            view! {
                <button type="button" role="menuitem" data-color=label data-current=current.then_some("true") on:click=act>
                    {match swatch {
                        Some(color) => view! {
                            <span class="dna-filter-swatch" role="img" aria-label=shown style:background=color></span>
                        }.into_any(),
                        None => shown.into_any(),
                    }}
                </button>
            }
        }).collect_view();
        let (shown, without): (Vec<_>, Vec<_>) = list.iter().cloned().partition(|color| color.color.is_some());
        Some(view! {
            <div role="group" aria-label=title>
                <p class="dna-filter-title">{title}</p>
                {entries(shown)}
                {entries(without)}
            </div>
        })
    };
    let (fill, font) = if sorting { ("Sort by Cell Color", "Sort by Font Color") } else { ("Filter by Cell Color", "Filter by Font Color") };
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
        {part(&choices.fills, CellFilter::Fill, fill, "No Fill")}
        {part(&choices.fonts, CellFilter::Font, font, "Automatic")}
        {custom}
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::found;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_search_looks_anywhere_and_a_wildcard_for_the_whole_value() {
        for (label, search, finds) in [
            ("Grape", "AP", true),
            ("apple", "a*e", true),
            ("grape", "a*e", false),
            ("grape", "*a*e", true),
            ("nut", "n?t", true),
            ("nuts", "n?t", false),
            ("what?", "~?", true),
            ("what", "~?", false),
            ("a*b", "a~*b", true),
            ("acb", "a~*b", false),
            ("~5", "~5", true),
        ] {
            assert_eq!(found(label, search), finds, "{label} by {search}");
        }
    }
}
