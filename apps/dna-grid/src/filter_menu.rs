//! The menu of a filter arrow: sort, clear, filter by color, icon or condition, and the list of values (filter_list.rs).
//! Its entries, its submenus and the list are CalcForms forms of their own.

use super::{
    cell_icons,
    column_entries::{APPLY_FILTER, COMPONENT, FILTER_COMPONENT, PICKER_ID, Request, close, submit},
    filter_list::{self, Draft, MONTHS},
};
use calc_skin::{
    CellFilter, CellIcon, ColumnFilter, FilterCondition, FilterContent, FilterPeriod, FilterTest, ModelChange, Refusal,
    grid::{Area, Key}, query::ColumnFilterChoices,
};
use dna_kit::{
    Session, dialog::Target, dialogs::column_filter, menu_form::{self, Event, MenuItem, MenuRow}, sort_dialog, worksheet_menu,
};
use dna_skin_runtime::commands::KeyInput;
use leptos::{
    ev::KeyboardEvent,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{Element, HtmlElement},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Open {
    pub(super) branch: Branch,
    pub(super) x: i32,
    pub(super) y: i32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Menu {
    pub(super) draft: RwSignal<Draft>,
    pub(super) open: RwSignal<Vec<Open>>,
    /// The keys after a letter whose entry isn't drawn yet, and then those that go to the list of values.
    waiting: RwSignal<Option<Vec<KeyInput>>>,
    pub(super) early: RwSignal<Vec<KeyInput>>,
    /// The size that the person gave the list of values, in points. The next filter menu has it too.
    pub(super) size: RwSignal<Option<(f64, f64)>>,
}

impl Menu {
    /// How wide the menu is, in points.
    pub(super) fn width(self) -> f64 {
        self.size.get().map_or(filter_list::WIDTH, |(wide, _)| wide.max(filter_list::WIDTH))
    }
}

/// An entry of the menu, or a line or a heading between them.
pub(super) struct Entry {
    row: MenuRow,
    act: Option<Act>,
}

#[derive(Clone, Copy)]
enum Act {
    Run(Callback<()>),
    Open(Branch),
}

impl Entry {
    pub(super) fn line() -> Self {
        Self { row: MenuRow::Line, act: None }
    }

    fn heading(text: &str) -> Self {
        Self { row: MenuRow::Heading(text.into()), act: None }
    }

    /// An entry that does something. `mark` is the attribute that tells its page element from the others.
    pub(super) fn new((name, value): (&str, &str), caption: impl Into<String>, run: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with(MenuItem { marks: vec![(name.into(), value.into())], ..MenuItem::new(value, caption) }, Act::Run(Callback::new(move |()| run())))
    }

    /// An entry that opens a submenu.
    pub(super) fn branch(branch: Branch, caption: &str) -> Self {
        let name = format!("{branch:?}");
        Self::with(MenuItem { marks: vec![("data-branch".into(), name.clone())], ..MenuItem::new(name, caption) }, Act::Open(branch))
    }

    fn with(item: MenuItem, act: Act) -> Self {
        Self { row: MenuRow::Item(item), act: Some(act) }
    }

    fn change(mut self, change: impl FnOnce(&mut MenuItem)) -> Self {
        if let MenuRow::Item(item) = &mut self.row {
            change(item);
        }
        self
    }

    /// The letter that chooses it.
    pub(super) fn key(self, key: char) -> Self {
        self.change(|item| {
            item.key = Some(key);
            item.marks.push(("data-key".into(), key.into()));
        })
    }

    /// Ticked: it is what the column shows now.
    pub(super) fn current(self, current: bool) -> Self {
        self.change(|item| if current {
            item.checked = true;
            item.marks.push(("data-current".into(), "true".into()));
        })
    }

    /// Grey, with the reason where there is one to give.
    pub(super) fn off(self, reason: Option<String>) -> Self {
        self.change(|item| if let Some(reason) = reason {
            item.enabled = false;
            item.marks.extend([("disabled".into(), "true".into()), ("title".into(), reason)]);
        })
    }

    fn picture(self, picture: Option<String>) -> Self {
        self.change(|item| item.picture = picture.map(Into::into))
    }

    fn mark(self, name: &str, value: &str) -> Self {
        self.change(|item| item.marks.push((name.into(), value.into())))
    }
}

/// The width of the list of values with its search field, in points.

/// The entries of the menu at `depth`, drawn.
pub(super) fn draw(session: Session, title: &'static str, depth: usize, entries: Vec<Entry>) -> impl IntoView {
    let menu = session.mounted::<Menu>();
    let open = menu.open;
    let mut acts = Vec::new();
    // Each row has its place in the menu for a name.
    let rows: Vec<MenuRow> = entries.into_iter().enumerate().map(|(at, Entry { mut row, act })| {
        if let MenuRow::Item(item) = &mut row {
            item.id = at.to_string();
        }
        acts.push(act);
        row
    }).collect();
    let acts = StoredValue::new(acts);
    let act_of = move |row: &str| acts.with_value(|acts| *acts.get(row.parse::<usize>().ok()?)?);
    let form = Memo::new(move |_| {
        let expanded = open.with(|open| open.get(depth).map(|open| open.branch));
        let rows = acts.with_value(|acts| rows.iter().zip(acts).map(|(row, act)| {
            let mut row = row.clone();
            if let (MenuRow::Item(item), Some(Act::Open(branch))) = (&mut row, act) {
                item.submenu = Some(expanded == Some(*branch));
            }
            row
        }).collect());
        let mut form = menu_form::form(title, rows);
        // The first menu is as wide as the list of values below it.
        let width = if depth == 0 { menu.width() } else { 0. };
        if form.width < width {
            form.width = width;
            form.controls[0].place.w = width;
        }
        form
    });
    let on_event = Callback::new(move |event: Event| match event {
        Event::Chosen { row, .. } => if let Some(Act::Run(run)) = act_of(&row) {
            run.run(());
        },
        Event::Submenu { row, by_pointer, .. } => if let Some(Act::Open(branch)) = act_of(&row) {
            expand(session, branch, depth, !by_pointer);
        },
        Event::SubmenuLeft { .. } => open.update(|open| open.truncate(depth)),
        _ => {}
    });
    menu_form::drawn(form.into(), on_event)
}

/// The open submenus, each beside the menu it belongs to.
pub(super) fn submenus(
    session: Session,
    entries: impl Fn(Branch) -> (&'static str, Vec<Entry>) + Clone + Send + Sync + 'static,
) -> impl IntoView {
    let open = session.mounted::<Menu>().open;
    view! {
        <For each=move || open.get().into_iter().enumerate() key=|open| *open children=move |(index, open)| {
            let (depth, (title, entries)) = (index + 1, entries(open.branch));
            let (x, y) = (open.x.max(0), open.y.max(0));
            view! {
                <div class="dna-worksheet-menu" data-form="true" tabindex="-1" data-depth=depth.to_string()
                    data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
                    on:keydown:capture=move |event| in_order(session, &event)
                    on:keydown=move |event| on_key(session, &event)
                    style:left=format!("{x}px") style:top=format!("{y}px") style:translate=inside(x, y)>
                    {draw(session, title, depth, entries)}
                </div>
            }
        }/>
    }
}

/// Starts the list over for a menu that opens.
pub(super) fn begin(session: Session, choices: ColumnFilterChoices) {
    let menu = session.mounted::<Menu>();
    menu.open.set(Vec::new());
    menu.waiting.set(None);
    menu.early.set(Vec::new());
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
        Ok(target) => session.submit(target.batch("Sort by Color", change)),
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
fn expand(session: Session, branch: Branch, depth: usize, keyboard: bool) {
    let Some(panel) = panel_at(depth) else { return };
    let Some(entry) = panel.query_selector(&format!("[data-branch='{branch:?}']")).ok().flatten() else { return };
    let (bounds, open) = (panel.get_bounding_client_rect(), session.mounted::<Menu>().open);
    let place = Open { branch, x: bounds.right().floor() as i32, y: entry.get_bounding_client_rect().top().floor() as i32 };
    if open.with_untracked(|open| open.get(depth) != Some(&place)) {
        open.update(|open| {
            open.truncate(depth);
            open.push(place);
        });
    }
    let shown = move || open.try_with_untracked(|open| open.get(depth) == Some(&place)) == Some(true);
    if keyboard {
        // The next key is the submenu's.
        let focused = move || panel_at(depth + 1).is_some_and(|panel| panel.contains(document().active_element().as_deref()));
        session.keys_wait(move || !shown() || focused());
    }
    worksheet_menu::when_drawn(at_depth(depth + 1), shown, move |first| {
        let Some(child) = panel_at(depth + 1) else { return };
        let (at, width) = (child.get_bounding_client_rect().left(), child.get_bounding_client_rect().width());
        // A submenu that would cover its parent goes to the other side.
        if at < bounds.right() - 1.0 && width <= bounds.left() {
            let _ = child.style().set_property("left", &format!("{}px", (bounds.left() - width).floor()));
        }
        if keyboard {
            let _ = first.focus();
        }
    });
}

fn at_depth(depth: usize) -> String {
    format!("[data-dnacalc={COMPONENT}][data-depth='{depth}']")
}

fn panel_at(depth: usize) -> Option<HtmlElement> {
    document().query_selector(&at_depth(depth)).ok()??.dyn_into().ok()
}

fn move_focus(panel: &Element, from: Option<&Element>, by: i32) {
    let places = "[role^=menuitem]:not(:disabled), input, select";
    let Ok(list) = panel.query_selector_all(places) else { return };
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

/// Takes the keys from the list of values to the first entry of the menu, or to its last.
pub(super) fn leave_list() -> Callback<bool> {
    Callback::new(|first| {
        let entries = panel_at(0).and_then(|panel| panel.query_selector_all("[role^=menuitem]:not(:disabled)").ok());
        let entry = entries.and_then(|entries| entries.item(if first { 0 } else { entries.length().checked_sub(1)? }));
        if let Some(entry) = entry.and_then(|entry| entry.dyn_into::<HtmlElement>().ok()) {
            let _ = entry.focus();
        }
    })
}

/// Keeps a key behind those that came before the menu had the keyboard, also in its search field.
pub(super) fn in_order(session: Session, event: &KeyboardEvent) {
    if session.menu_key_waits(&dna_kit::session::key_input(event)) {
        event.prevent_default();
        event.stop_propagation();
    }
}

/// The keys of the menu. Only the Escape that closes it goes on to the page's own keys.
pub(super) fn on_key(session: Session, event: &KeyboardEvent) {
    let Some(target) = event.target().and_then(|target| target.dyn_into::<Element>().ok()) else { return };
    let Some(panel) = target.closest("[data-dnacalc]").ok().flatten() else { return };
    let depth: usize = panel.get_attribute("data-depth").and_then(|depth| depth.parse().ok()).unwrap_or(0);
    let Menu { open, waiting, early, .. } = session.mounted();
    let button = target.tag_name() == "BUTTON";
    let key = event.key();
    if !matches!(key.as_str(), "Escape" | "Shift" | "Control" | "Alt" | "Meta") && waiting.with_untracked(Option::is_some) {
        let input = dna_kit::session::key_input(event);
        waiting.update(|waiting| waiting.get_or_insert_default().push(input));
        event.prevent_default();
        event.stop_propagation();
        return;
    }
    let choosing = target.tag_name() == "SELECT";
    match key.as_str() {
        "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" if choosing => {
            event.stop_propagation();
            return;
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
        letter if depth == 0 && !choosing && !event.ctrl_key() && !event.alt_key() && !event.meta_key()
            && letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic() =>
        {
            let entry = format!("[data-key='{}']", letter.to_ascii_uppercase());
            let act = move |panel: &Element| {
                let found = panel.query_selector(&entry).ok().flatten().and_then(|entry| entry.dyn_into::<HtmlElement>().ok());
                match &found {
                    Some(entry) if entry.tag_name() == "BUTTON" => entry.click(),
                    Some(entry) => drop(entry.focus()),
                    None => {}
                }
                found.is_some_and(|entry| entry.tag_name() != "BUTTON")
            };
            if panel.query_selector("[role^=menuitem]").ok().flatten().is_some() {
                act(&panel);
            } else {
                // The entries still have to be drawn. The person types on meanwhile.
                waiting.set(Some(Vec::new()));
                let shown = panel.clone();
                worksheet_menu::when_drawn(at_depth(0), move || shown.is_connected(), move |_| {
                    let (typed, keys) = (act(&panel), waiting.try_update(Option::take).flatten().unwrap_or_default());
                    if typed {
                        early.try_set(keys);
                    } else {
                        session.held_keys(keys);
                    }
                });
            }
        }
        _ => {
            event.stop_propagation();
            return;
        }
    }
    event.prevent_default();
    event.stop_propagation();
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
    let close_branches = move |_| menu.open.update(Vec::clear);
    let (unfiltered, at) = ((!choices.filtered).then(String::new), request.at);
    let entries = vec![
        Entry::new(("data-filter-entry", "sort-up"), up, move || sort(session, request, false)).key('S'),
        Entry::new(("data-filter-entry", "sort-down"), down, move || sort(session, request, true)).key('O'),
        Entry::branch(Branch::SortColor, "Sort by Color").key('T'),
        Entry::line(),
        Entry::new(("data-filter-entry", "clear"), clear_label(&choices.name), move || {
            run(session, request, "Clear Column Filter", ModelChange::SetColumnFilter { at, values: Vec::new(), blank: false, clear: true });
        }).key('C').off(unfiltered),
        Entry::branch(Branch::FilterColor, "Filter by Color").key('I').off(no_colors)
            .current(choices.color.is_some() || choices.icon.is_some()),
        Entry::branch(Branch::Conditions, filters).key('F').current(choices.current.is_some()),
    ];
    view! {
        <div id=PICKER_ID class="dna-worksheet-menu dna-filter-menu"
            role="dialog" aria-label="AutoFilter" tabindex="0" data-depth="0"
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            on:keydown:capture=move |event| in_order(session, &event)
            on:keydown=move |event| on_key(session, &event)
            style:left=format!("{}px", x.max(0)) style:top=format!("{}px", y.max(0)) style:translate=inside(x.max(0), y.max(0))>
            {draw(session, "AutoFilter", 0, entries)}
            <div on:pointerenter=close_branches>
                {filter_list::view(session, menu.draft, leave_list())}
            </div>
        </div>
        {submenus(session, move |branch| match branch {
            Branch::SortColor => ("Sort by Color", colors(session, request, &choices, true)),
            Branch::FilterColor => ("Filter by Color", colors(session, request, &choices, false)),
            Branch::Conditions => ("Conditions", steps(session, request, conditions(choices.content), &choices)),
            // A sheet's filter has no such entries.
            Branch::Labels | Branch::Dates | Branch::Values => ("", Vec::new()),
            Branch::Periods => ("All Dates in the Period", steps(session, request, periods(), &choices)),
        })}
    }
}

/// The entry that clears the filter of the column with this name. A long name is cut, so that the menu stays narrow.
pub(super) fn clear_label(name: &str) -> String {
    let short: String = name.chars().take(30).collect();
    let more = if short.len() < name.len() { "…" } else { "" };
    format!("Clear Filter From \"{short}{more}\"")
}

fn steps(
    session: Session,
    request: Request,
    entries: Vec<Option<(&'static str, Step)>>,
    choices: &ColumnFilterChoices,
) -> Vec<Entry> {
    let current = choices.current.as_ref();
    // A filter no other entry stands for is a custom one.
    let other = current.is_some() && !entries.iter().chain(&periods()).flatten().any(|(_, step)| is_current(step, current));
    entries.into_iter().map(|entry| match entry {
        None => Entry::line(),
        Some((label, Step::Periods)) => Entry::branch(Branch::Periods, label),
        Some((label, step)) => {
            let here = is_current(&step, current) || other && step == Step::Custom;
            Entry::new(("data-step", label), label, move || take(session, request, step.clone())).current(here)
        }
    }).collect()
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
fn colors(session: Session, request: Request, choices: &ColumnFilterChoices, sorting: bool) -> Vec<Entry> {
    let part = |looks: Vec<(Look, Key)>, by: CellFilter, title: &'static str, current: Option<usize>| {
        if looks.len() < 2 && !(sorting && looks.iter().any(|(look, _)| !matches!(look, Look::Without(_)))) {
            return Vec::new();
        }
        let entries = looks.into_iter().enumerate().map(|(index, (look, at))| {
            let (label, caption, picture) = match look {
                Look::Color(color) => {
                    let square = format!("<rect x='0.5' y='0.5' width='15' height='15' fill='{color}' stroke='#808080'/>");
                    (color, "", Some(cell_icons::svg(&square)))
                }
                // A set's name starts with the number of its icons.
                Look::Icon(icon) => {
                    (format!("Icon {} of {}", icon.index + 1, icon.set.chars().next().unwrap_or('?')), "", cell_icons::file(&icon))
                }
                Look::Without(text) => (text.into(), text, None),
            };
            Entry::new(("data-color", &label), caption, move || if sorting {
                sort_color(session, at, by);
            } else {
                run(session, request, "Filter by Color", ModelChange::FilterByCell { at, by });
            }).mark("aria-label", &label).mark("data-group", title).picture(picture).current(!sorting && current == Some(index))
        });
        std::iter::once(Entry::heading(title)).chain(entries).collect()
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
    let mut entries = part(colors(&choices.fills, "No Fill"), CellFilter::Fill, title("Sort by Cell Color", "Filter by Cell Color"),
        chosen(&choices.fills, CellFilter::Fill));
    entries.extend(part(colors(&choices.fonts, "Automatic"), CellFilter::Font, title("Sort by Font Color", "Filter by Font Color"),
        chosen(&choices.fonts, CellFilter::Font)));
    entries.extend(part(icons, CellFilter::Icon, title("Sort by Conditional Formatting Icon", "Filter by Cell Icon"),
        choices.icon.map(|icon| icon as usize)));
    if sorting {
        entries.push(Entry::new(("data-filter-entry", "custom-sort"), "Custom Sort…", move || {
            let area = filtered_area(session, request);
            close(session);
            if let (Some(area), Ok(target)) = (area, Target::selection(session))
                && let Err(reason) = sort_dialog::open_over(session, target, area)
            {
                session.refuse(Refusal::Invalid { reason });
            }
        }));
    }
    entries
}
