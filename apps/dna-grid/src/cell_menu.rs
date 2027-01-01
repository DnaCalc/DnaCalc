//! Context commands for the current worksheet selection.

use super::worksheet_menu::{focus_grid, focus_item_in};
use calc_skin::{ModelChange, PivotCell, Refusal, address, grid::Key, query};
use dna_kit::{addin_menus::{self, Menus}, edits, worksheet_menu::Row, InputMode, Seam, Session, ViewCommand, dialog::Target, dialogs::{define_name, format_cells, hyperlink, insert_delete, protection, review}};
use std::borrow::Cow;
use leptos::{
    ev::{MouseEvent, PointerEvent},
    leptos_dom::helpers::request_animation_frame,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::Element,
};

const COMPONENT: &str = "worksheet-cell-menu";
const COPY: &str = "classic.copy-cells";
type Item = (&'static str, &'static str);
/// An entry whose label can name what the cell shows.
pub(super) type Entry = (&'static str, Cow<'static, str>);
const FILTER: &str = "grid.cell-menu-filter";
const SORT: &str = "grid.cell-menu-sort";
const SUMMARIZE: &str = "grid.cell-menu-summarize";
const SHOW: &str = "grid.cell-menu-show-values";
const DETAIL: &str = "grid.cell-menu-expand";
const MOVE: &str = "grid.cell-menu-move";
const CLEAR: &str = "grid.clear-column-filter";
const REAPPLY: &str = "grid.reapply-filter";
const FILTER_ITEMS: [Item; 4] = [
    ("grid.filter-cell-value", "Filter by Selected Cell's Value"),
    ("grid.filter-cell-color", "Filter by Selected Cell's Color"),
    ("grid.filter-font-color", "Filter by Selected Cell's Font Color"),
    ("grid.filter-icon", "Filter by Selected Cell's Icon"),
];
const ON_TOP: [&str; 3] = ["grid.sort-fill", "grid.sort-font", "grid.sort-icon"];
const SORT_ITEMS: [Item; 6] = [
    (dna_kit::sort_dialog::ASCENDING, "Sort A to Z"),
    (dna_kit::sort_dialog::DESCENDING, "Sort Z to A"),
    ("grid.sort-fill", "Put Selected Cell Color On Top"),
    ("grid.sort-font", "Put Selected Font Color On Top"),
    ("grid.sort-icon", "Put Selected Formatting Icon On Top"),
    (dna_kit::sort_dialog::OPEN, "Custom Sort…"),
];

/// The actions of Excel's cell menu that the Classic skin has, in Excel's order (dc-971p.74).
const ITEMS: [Item; 19] = [
    ("classic.cut-cells", "Cut"),
    (COPY, "Copy"),
    ("classic.paste-all", "Paste"),
    (dna_kit::paste_special::OPEN, "Paste Special…"),
    (dna_kit::dialogs::insert_delete::INSERT, "Insert…"),
    (dna_kit::dialogs::insert_delete::DELETE, "Delete…"),
    ("grid.clear-contents", "Clear Contents"),
    ("grid.quick-analysis", "Quick Analysis"),
    (FILTER, "Filter"),
    (SORT, "Sort"),
    ("grid.get-data-from-table", "Get Data from Table/Range…"),
    (review::COMMENT.command, "New Comment"),
    (review::NOTE.command, "New Note"),
    (dna_kit::dialogs::format_cells::OPEN, "Format Cells…"),
    (super::column_entries::OPEN, "Pick From Drop-down List…"),
    (dna_kit::dialogs::define_name::OPEN, "Define Name…"),
    (dna_kit::dialogs::hyperlink::OPEN, "Link"),
    (super::hyperlinks::FOLLOW, "Open Hyperlink"),
    (hyperlink::LINK_TO_RANGE, "Link to this Range"),
];

/// Excel's menu of a row heading and that of a column heading differ in these.
const HEADING_ITEMS: [[Item; 11]; 2] = {
    use dna_kit::dialogs::insert_delete::{DELETE_COLUMNS, DELETE_ROWS, INSERT_COLUMNS, INSERT_ROWS};
    const fn items(insert: &'static str, delete: &'static str, size: Item, hide: &'static str, unhide: &'static str) -> [Item; 11] {
        [
            ITEMS[0], ITEMS[1], ITEMS[2], ITEMS[3], (insert, "Insert"), (delete, "Delete"), ("grid.clear-contents", "Clear Contents"),
            (dna_kit::dialogs::format_cells::OPEN, "Format Cells…"), size, (hide, "Hide"), (unhide, "Unhide"),
        ]
    }
    [
        items(INSERT_ROWS, DELETE_ROWS, ("classic.row-height", "Row Height…"), "grid.hide-rows", "grid.unhide-rows"),
        items(INSERT_COLUMNS, DELETE_COLUMNS, ("classic.column-width", "Column Width…"), "grid.hide-columns", "grid.unhide-columns"),
    ]
};

/// What was right-clicked.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Cell,
    Row,
    Column,
}

#[derive(Clone)]
struct Menu {
    part: Part,
    target: Target,
    threaded: Option<bool>,
    link: Option<(calc_skin::Stamp, calc_skin::CellHyperlink)>,
    clear: Option<Key>,
    reapply: bool,
    /// The sheet's protection keeps the active cell from being changed.
    locked: bool,
    /// The cell belongs to a PivotTable, whose cells have entries of their own.
    pivot: Option<PivotCell>,
    /// What Office calls the menu of such a cell, for the entries of add-ins.
    office: Menus,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
struct CellMenu(
    RwSignal<Option<Menu>>,
    RwSignal<Option<Submenu>>,
    RwSignal<Option<Memo<Option<super::VisibleWorksheet>>>>,
);

#[derive(Clone, Copy)]
struct Submenu {
    parent: &'static str,
    x: i32,
    y: i32,
}

impl Submenu {
    fn title(self) -> &'static str {
        match self.parent {
            FILTER => "Filter",
            SUMMARIZE => "Summarize Values By",
            SHOW => "Show Values As",
            DETAIL => "Expand/Collapse",
            MOVE => "Move",
            _ => "Sort",
        }
    }

    fn items(self, session: Session) -> Vec<Entry> {
        if let Some(cell) = pivot(session) {
            match self.parent {
                SORT => return super::pivot_menu::sorts(&cell),
                FILTER => return super::pivot_item_menu::filters(session, &cell),
                DETAIL => return super::pivot_item_menu::details(session, &cell),
                MOVE => return super::pivot_item_menu::moves(session, &cell),
                _ => {}
            }
        }
        let items = if self.parent == SUMMARIZE {
            super::pivot_menu::summaries()
        } else if self.parent == SHOW {
            super::pivot_menu::shows()
        } else if self.parent == FILTER {
            let mut items = vec![(CLEAR, "Clear Filter"), (REAPPLY, "Reapply")];
            items.extend(FILTER_ITEMS);
            items
        } else {
            SORT_ITEMS.to_vec()
        };
        items.into_iter().map(|(command, label)| (command, label.into())).collect()
    }
}

/// The entries as the menu shows them.
fn rows(session: Session, items: impl IntoIterator<Item = Entry>) -> Vec<Row> {
    let cell = pivot(session);
    items.into_iter().map(|(command, label)| Row {
        off: disabled(session, command),
        checked: cell.as_ref().is_some_and(|cell| super::pivot_menu::ticked(session, cell, command)),
        ..Row::new(command, label)
    }).collect()
}

fn office(session: Session) -> Menus {
    session.mounted::<CellMenu>().0.with_untracked(|menu| menu.as_ref().map_or(&[] as Menus, |menu| menu.office))
}

/// The entries of the menu itself, with those of the add-ins.
fn all_rows(session: Session) -> Vec<Row> {
    addin_menus::with_addins(session, office(session), rows(session, items(session)))
}

/// What the PivotTable says of the cell whose menu is open.
fn pivot(session: Session) -> Option<PivotCell> {
    session.mounted::<CellMenu>().0.with_untracked(|menu| menu.as_ref()?.pivot.clone())
}

// Keep unavailable Excel entries in their menu positions. They have no
// command handler and cannot be invoked by mouse or keyboard (dc-971p.74).
fn disabled(session: Session, action: &str) -> Option<&'static str> {
    use dna_kit::paste_special;
    match action {
        "grid.quick-analysis" => Some("Quick Analysis is unavailable in Classic."),
        "grid.get-data-from-table" => Some("Classic cannot create Power Query connections."),
        paste_special::PASTE if !paste_special::can_paste(session, false) => Some("Cut or copy cells to paste."),
        paste_special::OPEN if !paste_special::can_paste(session, true) => Some("Copy cells to use Paste Special."),
        _ => session.mounted::<CellMenu>().0.with_untracked(|menu| {
            let menu = menu.as_ref()?;
            if let Some(allowed) = protection::sheet_allowance(session) {
                // What Excel greys on a locked cell with nothing ticked (docs/research/protection-2026-12-22). A box of
                // the Protect Sheet dialog lets its own command through.
                let off = match action {
                    insert_delete::INSERT => !allowed.insert_rows && !allowed.insert_columns,
                    insert_delete::DELETE => !allowed.delete_rows && !allowed.delete_columns,
                    format_cells::OPEN => !allowed.format_cells,
                    hyperlink::OPEN => menu.locked || !allowed.insert_hyperlinks,
                    super::pivot_menu::REFRESH | super::pivot_menu::REMOVE | super::pivot_menu::REMOVE_VALUES | super::pivot_menu::DELETE | SUMMARIZE | SHOW => true,
                    dna_kit::dialogs::insert_delete::INSERT_ROWS => !allowed.insert_rows,
                    dna_kit::dialogs::insert_delete::INSERT_COLUMNS => !allowed.insert_columns,
                    dna_kit::dialogs::insert_delete::DELETE_ROWS => !allowed.delete_rows,
                    dna_kit::dialogs::insert_delete::DELETE_COLUMNS => !allowed.delete_columns,
                    "classic.row-height" | "grid.hide-rows" | "grid.unhide-rows" => !allowed.format_rows,
                    "classic.column-width" | "grid.hide-columns" | "grid.unhide-columns" => !allowed.format_columns,
                    paste_special::OPEN | "grid.clear-contents" | super::column_entries::OPEN | define_name::OPEN => menu.locked,
                    _ => false,
                };
                if off {
                    return Some(dna_kit::commands::PROTECTED);
                }
            }
            if let Some(reason) = menu.pivot.as_ref().and_then(|cell| super::pivot_item_menu::off(session, cell, action)) {
                return Some(reason);
            }
            match action {
                SORT if menu.pivot.as_ref().is_some_and(|cell| cell.sort.is_none()) => Some("Select a value or a label of the PivotTable to sort."),
                hyperlink::LINK_TO_RANGE => hyperlink::range_link(session, &menu.target).err(),
                CLEAR if menu.clear.is_none() => Some("The selected column has no filter to clear."),
                REAPPLY if !menu.reapply => Some("There is no active filter to reapply."),
                super::hyperlinks::FOLLOW if menu.link.is_none() => Some("The selected cell has no hyperlink."),
                _ => None,
            }
        }),
    }
}

fn focused() -> Option<String> {
    document().active_element()?.get_attribute("data-command")
}

fn expand(session: Session, parent: &'static str, keyboard: bool) {
    let branch = session.mounted::<CellMenu>().1;
    if branch
        .get_untracked()
        .is_some_and(|open| open.parent == parent)
        && !keyboard
    {
        return;
    }
    if !matches!(parent, FILTER | SORT | SUMMARIZE | SHOW | DETAIL | MOVE) {
        if !keyboard && branch.get_untracked().is_some() {
            branch.set(None);
            focus_item_in(COMPONENT, parent);
        }
        return;
    }
    let selector = format!("[data-dnacalc={COMPONENT}] [data-command='{parent}']");
    let Some(button) = document().query_selector(&selector).ok().flatten() else {
        return;
    };
    let Some(panel) = button.parent_element() else {
        return;
    };
    let bounds = panel.get_bounding_client_rect();
    let submenu = Submenu {
        parent,
        x: bounds.right().floor() as i32,
        y: button.get_bounding_client_rect().top().floor() as i32,
    };
    branch.set(Some(submenu));
    // The next key is the submenu's.
    if keyboard && let Some((first, _)) = submenu.items(session).into_iter().find(|item| disabled(session, item.0).is_none()) {
        let shown = move || branch.try_get_untracked().flatten().is_some_and(|open| open.parent == parent);
        session.keys_wait(move || !shown() || focused().as_deref() == Some(first));
    }
    request_animation_frame(move || {
        if branch
            .try_get_untracked()
            .flatten()
            .is_none_or(|open| open.parent != parent)
        {
            return;
        }
        let Some((first, _)) = submenu.items(session).into_iter().find(|item| disabled(session, item.0).is_none()) else { return };
        // The shared panel shifts into the viewport. Prefer the other side of the
        // parent if that shift would cover its commands.
        let selector = format!("[data-dnacalc={COMPONENT}] [data-command='{first}']");
        if let Some(child) = document()
            .query_selector(&selector)
            .ok()
            .flatten()
            .and_then(|item| item.parent_element())
            .and_then(|panel| panel.dyn_into::<leptos::web_sys::HtmlElement>().ok())
        {
            let rect = child.get_bounding_client_rect();
            if rect.left() < bounds.right() - 1.0 && rect.width() <= bounds.left() {
                let left = (bounds.left() - rect.width()).floor();
                let _ = child.style().set_property("left", &format!("{left}px"));
                let _ = child.style().set_property(
                    "translate",
                    &format!("0 min(0px, 100vh - 1px - {}px - 100%)", submenu.y),
                );
            }
        }
        focus_item_in(COMPONENT, if keyboard { first } else { parent });
    });
}

fn collapse(session: Session) -> bool {
    let Some(open) = session
        .mounted::<CellMenu>()
        .1
        .try_update(Option::take)
        .flatten()
    else {
        return false;
    };
    focus_item_in(COMPONENT, open.parent);
    true
}

fn current_rows(session: Session) -> Vec<Row> {
    if let Some(open) = session.mounted::<CellMenu>().1.get_untracked()
        && focused().is_some_and(|id| open.items(session).iter().any(|&(command, _)| command == id))
    {
        return rows(session, open.items(session));
    }
    all_rows(session)
}

fn items(session: Session) -> impl Iterator<Item = Entry> {
    let heading = session.mounted::<CellMenu>().0.with_untracked(|menu| match menu.as_ref()?.part {
        Part::Cell => None,
        Part::Row => Some(HEADING_ITEMS[0]),
        Part::Column => Some(HEADING_ITEMS[1]),
    });
    let pivot = pivot(session).map(|cell| super::pivot_menu::items(session, &cell, [COPY, SORT, SUMMARIZE, SHOW, FILTER, DETAIL, MOVE]));
    let read_only = session
        .summary()
        .is_some_and(|book| book.capabilities.read_only);
    let threaded = session
        .mounted::<CellMenu>()
        .0
        .with_untracked(|menu| menu.as_ref().and_then(|menu| menu.threaded));
    let notes = protection::sheet_allowance(session).is_none_or(|allowed| allowed.objects);
    pivot
        .unwrap_or_else(|| heading.as_ref().map_or(&ITEMS[..], |items| items).iter().map(|&(command, label)| (command, label.into())).collect())
        .into_iter()
        .filter_map(move |(command, label)| {
            if command == review::NOTE.command {
                return match threaded {
                    Some(true) => None,
                    Some(false) => Some((command, "Edit Note".into())),
                    None if !notes => None,
                    None => Some((command, label)),
                };
            }
            if command == review::COMMENT.command {
                return match threaded {
                    Some(false) => None,
                    Some(true) => Some((command, "Reply".into())),
                    None => Some((command, label)),
                };
            }
            Some((command, label))
        })
        .filter(move |&(command, _)| !read_only || command == COPY)
}

fn open(session: Session, part: Part, x: i32, y: i32) -> Result<(), String> {
    if session.mode() != InputMode::Ready || !matches!(session.seam(), Seam::Idle) {
        return Err("Finish the current worksheet action first.".into());
    }
    let target = Target::selection(session)?;
    // A view that declares a menu for a cell shows its own in place of this one.
    let name = match part {
        Part::Cell => "cell",
        Part::Row => "row",
        Part::Column => "column",
    };
    if dna_kit::command_bar::open_view_menu(session, name, (x, y)) {
        return Ok(());
    }
    session.mounted::<CellMenu>().1.set(None);
    let mut office: Menus = &["ContextMenuCell"];
    // Use the accepted tile at the selection's revision for both the
    // annotation caption and the hyperlink, including Shift+F10.
    let mut threaded = None;
    let mut link = None;
    let mut clear = None;
    let mut reapply = false;
    let mut in_pivot = false;
    match part {
        Part::Cell => {}
        Part::Row => office = &["ContextMenuRow"],
        Part::Column => office = &["ContextMenuColumn"],
    }
    if let Some(window) = session.mounted::<CellMenu>().2.get_untracked().filter(|_| part == Part::Cell) {
        window.with_untracked(|shown| {
            let Some(shown) = shown else { return };
            let stamp = shown.stamp(session);
            if stamp.workbook != target.workbook || stamp.model != target.revision {
                return;
            }
            if let Some(cell) = shown.window.cells.iter().find(|cell| cell.at == target.active) {
                threaded = cell.review.as_ref().map(|review| review.threaded);
                link = cell.hyperlink.clone().map(|link| (stamp, link));
            }
            let Some(geometry) = &shown.geometry else { return };
            in_pivot = super::contains_cell(&geometry.pivot_tables, target.active);
            if in_pivot {
                office = &["ContextMenuPivotTable"];
            } else if geometry.table_bounds.iter().any(|(whole, _)| super::contains_cell(std::slice::from_ref(whole), target.active)) {
                office = &["ContextMenuListRange"];
            }
            if let Some(area) = geometry.auto_filter_areas.iter()
                .find(|area| super::contains_cell(std::slice::from_ref(*area), target.active))
            {
                for &header in &geometry.filtered_headers {
                    if super::contains_cell(std::slice::from_ref(area), header) {
                        reapply = true;
                        if header.3 == target.active.3 {
                            clear = Some(header);
                        }
                    }
                }
            }
        });
    }
    if !addin_menus::opens(session, office) {
        return Ok(());
    }
    // Keys that come before the menu has the keyboard are the menu's.
    let menu_keys = move || session.menu_opens("[data-dnacalc=worksheet-cell-menu]", move || {
        session.mounted::<CellMenu>().0.try_with_untracked(Option::is_some) == Some(true)
    });
    let menu = Menu { part, threaded, link, clear, reapply, locked: false, pivot: None, office, target, x, y };
    if in_pivot {
        session.ask_in_turn(query::PivotCellAt { at: menu.target.active }, move |answer| {
            if session.mode() != InputMode::Ready || Target::selection(session).as_ref() != Ok(&menu.target) {
                return;
            }
            match answer {
                Ok(answer) => {
                    session.mounted::<CellMenu>().0.set(Some(Menu { pivot: answer.body, ..menu }));
                    menu_keys();
                }
                Err(reason) => session.refuse(reason),
            }
        });
        return Ok(());
    }
    if !protection::sheet_protected(session) {
        session.mounted::<CellMenu>().0.set(Some(menu));
        menu_keys();
        return Ok(());
    }
    // On a protected sheet the entries depend on the cell's lock, which the host knows.
    let permissions = query::EditPermissionsFor { areas: menu.target.areas.clone(), active: menu.target.active };
    session.ask_in_turn(permissions, move |answer| {
        if session.mode() != InputMode::Ready || Target::selection(session).as_ref() != Ok(&menu.target) {
            return;
        }
        match answer {
            Ok(answer) => {
                session.mounted::<CellMenu>().0.set(Some(Menu { locked: !answer.body.entry, ..menu }));
                menu_keys();
            }
            Err(reason) => session.refuse(reason),
        }
    });
    Ok(())
}

fn open_selected(session: Session) -> Result<(), String> {
    let grid = session
        .mounted::<super::autofit::GridElement>()
        .0
        .get_untracked()
        .ok_or("Open a worksheet first.")?;
    let cell = grid
        .query_selector("[data-cell].dna-active")
        .ok()
        .flatten()
        .ok_or("Show the selected cell first.")?;
    let bounds = cell.get_bounding_client_rect();
    open_heard(session, Part::Cell, bounds.left().round() as i32, bounds.bottom().round() as i32, true);
    Ok(())
}

fn clicked_cell(session: Session, event: &MouseEvent) -> Option<Key> {
    let Key(sheet, generation, _, _) = session.active()?;
    let element = event.target()?.dyn_into::<Element>().ok()?;
    let cell = element.closest("[data-cell]").ok()??;
    let (row, column) = address::parse_address(&cell.get_attribute("data-cell")?)?;
    Some(Key(sheet, generation, row, column))
}

pub(super) fn on_context(session: Session, event: &MouseEvent) {
    if event.default_prevented() || event.shift_key() {
        return;
    }
    let (at, x, y) = (clicked_cell(session, event), event.client_x(), event.client_y());
    let taken = match at {
        // An entry is still on its way: the menu comes after it, as a click does.
        Some(at) if session.awaiting_input() => {
            session.after_input(move || { open_at(session, at, x, y); });
            true
        }
        _ if session.mode() != InputMode::Ready || !matches!(session.seam(), Seam::Idle) => false,
        Some(at) => open_at(session, at, x, y),
        None => return heading_context(session, event),
    };
    if taken {
        event.prevent_default();
        event.stop_propagation();
    }
}

pub(super) fn open_at(session: Session, at: Key, x: i32, y: i32) -> bool {
    if session.mode() != InputMode::Ready {
        return false;
    }
    if !super::contains_cell(&super::selected_areas(session), at) {
        let dna_kit::Live::Ready(geometry) = session.worksheet_geometry() else { return false };
        super::select_cell_or_merge(session, at, &geometry.body.merges);
    }
    open_heard(session, Part::Cell, x, y, false);
    true
}

/// Open the menu, unless a macro that listens to right clicks does something else.
fn open_heard(session: Session, part: Part, x: i32, y: i32, says_why_not: bool) {
    session.click(super::selected_areas(session), true, move || {
        if let Err(reason) = open(session, part, x, y) && says_why_not {
            session.refuse(calc_skin::Refusal::Invalid { reason });
        }
    });
}

/// A right click on a row or column heading: the menu the view declares for it, or else Excel's. The
/// heading is selected first unless its row or column is selected whole already.
fn heading_context(session: Session, event: &MouseEvent) {
    let Some(heading) = event.target().and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| element.closest("th[scope]").ok().flatten())
    else {
        return;
    };
    let rows = heading.get_attribute("scope").as_deref() == Some("row");
    let index = if rows {
        heading.text_content().and_then(|text| text.trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok())
    } else {
        heading.get_attribute("data-sheet-column").and_then(|letters| address::parse_address(&format!("{letters}1"))).map(|(_, column)| column)
    };
    let Some(index) = index else { return };
    let whole = super::selected_areas(session).iter().any(|area| {
        let calc_skin::grid::Area(first, last) = *area;
        if rows {
            first.3 == 1 && last.3 == super::LAST_COLUMN && (first.2..=last.2).contains(&index)
        } else {
            first.2 == 1 && last.2 == super::LAST_ROW && (first.3..=last.3).contains(&index)
        }
    });
    if session.mode() != InputMode::Ready || !matches!(session.seam(), Seam::Idle) {
        return;
    }
    if !whole {
        let _ = session.run(&dna_kit::Invocation {
            command: dna_kit::commands::CommandId::new("grid.select-heading"),
            args: serde_json::json!([[rows, index], "replace", null]),
        });
    }
    open_heard(session, if rows { Part::Row } else { Part::Column }, event.client_x(), event.client_y(), false);
    event.prevent_default();
    event.stop_propagation();
}

fn take_menu(session: Session) -> Option<Menu> {
    let menu = session
        .mounted::<CellMenu>()
        .0
        .try_update(Option::take)
        .flatten()?;
    session.mounted::<CellMenu>().1.set(None);
    focus_grid(session);
    Some(menu)
}

pub(super) fn escape(session: Session) -> bool {
    addin_menus::close(session, COMPONENT) || collapse(session) || cancel(session)
}

// Session locals survive a view switch. Dismiss both levels when the grid unmounts.
pub(super) fn cancel(session: Session) -> bool {
    take_menu(session).is_some()
}

pub(super) fn outside(session: Session, event: &PointerEvent) {
    if session.mounted::<CellMenu>().0.get_untracked().is_none() {
        return;
    }
    let inside = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| {
            element
                .closest("[data-dnacalc=worksheet-cell-menu]")
                .ok()
                .flatten()
        })
        .is_some();
    if !inside {
        cancel(session);
    }
}

fn choose(session: Session, action: &'static str) -> Result<(), String> {
    if disabled(session, action).is_some() {
        return Ok(());
    }
    if matches!(action, FILTER | SORT | SUMMARIZE | SHOW | DETAIL | MOVE) {
        expand(session, action, true);
        return Ok(());
    }
    let office = office(session);
    let menu = take_menu(session).ok_or("Open the worksheet cell menu first.")?;
    if Target::selection(session).as_ref() != Ok(&menu.target) {
        return Err(
            "The worksheet or selection changed. Open the worksheet cell menu again.".into(),
        );
    }
    if addin_menus::run(session, office, action) {
        return Ok(());
    }
    // The target command publishes its own refusal, including its user-facing label.
    if let Some(at) = menu.clear.filter(|_| action == CLEAR) {
        session.submit(menu.target.batch("Clear Column Filter", ModelChange::SetColumnFilter {
            at, values: Vec::new(), blank: false, clear: true,
        }));
    } else if action == hyperlink::LINK_TO_RANGE {
        return hyperlink::show_range_link(session, menu.target);
    } else if let Some((stamp, link)) = menu.link.filter(|_| action == super::hyperlinks::FOLLOW) {
        super::hyperlinks::follow(session, stamp, &link, Some(menu.target.active));
    } else {
        let _ = session.command(action);
    }
    Ok(())
}

fn move_focus(session: Session, next: bool) {
    let current = focused();
    let visible: Vec<_> = current_rows(session).into_iter().filter(Row::takes_keys).map(|row| row.command).collect();
    if visible.is_empty() { return; }
    if visible.contains(&SORT) {
        collapse(session);
    }
    let step = if next { 1 } else { visible.len() - 1 };
    let index = visible
        .iter()
        .position(|&command| current.as_deref() == Some(command))
        .map_or(0, |index| (index + step) % visible.len());
    focus_item_in(COMPONENT, visible[index]);
}

pub(super) fn commands(view: &dna_kit::view::Scope, session: Session) -> Vec<ViewCommand> {
    let mut commands = vec![
        ViewCommand::new(
            view,
            "grid.open-cell-menu",
            "Worksheet Cell Menu",
            &["Shift+F10", "ContextMenu"],
            move |_| open_selected(session),
        )
        .when("mode:ready"),
        ViewCommand::new(
            view,
            "grid.apply-cell-menu-choice",
            "Apply Cell Menu Choice",
            &["Enter", "Space"],
            move |_| {
                let current = focused();
                if let Some(row) = current_rows(session)
                    .into_iter()
                    .find(|row| current.as_deref() == Some(row.command))
                {
                    choose(session, row.command)?;
                }
                Ok(())
            },
        )
        .when("mode:ready")
        .in_component(COMPONENT),
        ViewCommand::new(
            view,
            "grid.next-cell-menu-choice",
            "Next Cell Menu Choice",
            &["ArrowDown"],
            move |_| {
                move_focus(session, true);
                Ok(())
            },
        )
        .when("mode:ready")
        .in_component(COMPONENT),
        ViewCommand::new(
            view,
            "grid.previous-cell-menu-choice",
            "Previous Cell Menu Choice",
            &["ArrowUp"],
            move |_| {
                move_focus(session, false);
                Ok(())
            },
        )
        .when("mode:ready")
        .in_component(COMPONENT),
        ViewCommand::new(
            view,
            "grid.expand-cell-menu",
            "Open Submenu",
            &["ArrowRight"],
            move |_| {
                let current = focused();
                if let Some((parent, _)) =
                    items(session).find(|&(id, _)| current.as_deref() == Some(id))
                {
                    expand(session, parent, true);
                }
                Ok(())
            },
        )
        .when("mode:ready")
        .in_component(COMPONENT),
        ViewCommand::new(
            view,
            "grid.collapse-cell-menu",
            "Close Submenu",
            &["ArrowLeft"],
            move |_| {
                collapse(session);
                Ok(())
            },
        )
        .when("mode:ready")
        .in_component(COMPONENT),
    ];
    commands.extend(FILTER_ITEMS.map(|(id, label)| {
        ViewCommand::new(view, id, label, &[], move |invocation| {
            // Without "Use AutoFilter" Excel does nothing here, without a message.
            if protection::sheet_allowance(session).is_some_and(|allowed| !allowed.filter) {
                return Ok(());
            }
            edits::run(session, id, label, &invocation.args)
        })
        .when("mode:ready && writable")
    }));
    commands.extend(SORT_ITEMS.iter().filter(|(id, _)| ON_TOP.contains(id)).map(|(id, label)| edits::command(view, session, id, label, &[])));
    commands
}

pub(super) fn view(session: Session, window: Memo<Option<super::VisibleWorksheet>>) -> impl IntoView {
    let visible = session.mounted::<CellMenu>().2;
    visible.set(Some(window));
    on_cleanup(move || { visible.try_set(None); });
    let menu = session.mounted::<CellMenu>().0;
    Effect::new(move |_| {
        if menu.get().is_some() {
            request_animation_frame(move || {
                if menu.try_get_untracked().flatten().is_some()
                    && let Some(row) = all_rows(session).into_iter().find(Row::takes_keys)
                {
                    focus_item_in(COMPONENT, row.command);
                }
            });
        }
    });
    let branch = session.mounted::<CellMenu>().1;
    let run = move |command| {
        if let Err(reason) = choose(session, command) {
            session.refuse(Refusal::Invalid { reason });
        }
    };
    move || {
        menu.get().map(|menu| {
            let panel = addin_menus::panel(
                session,
                menu.office,
                COMPONENT,
                "Worksheet cell commands",
                (menu.x, menu.y),
                move || rows(session, items(session)),
                run,
                move |id| {
                    matches!(id, FILTER | SORT | SUMMARIZE | SHOW | DETAIL | MOVE)
                        .then(|| branch.get().is_some_and(|open| open.parent == id))
                },
                move |id| expand(session, id, false),
            );
            let child = move || {
                branch.get().map(|open| {
                    dna_kit::worksheet_menu::panel_with_submenus(
                        COMPONENT,
                        open.title(),
                        (open.x, open.y),
                        move || rows(session, open.items(session)),
                        run,
                        |_| None,
                        |_| {},
                    )
                })
            };
            (panel, child)
        })
    }
}
