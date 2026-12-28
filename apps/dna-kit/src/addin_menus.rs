//! What add-ins put in the right-click menus of the worksheet: their entries among the program's own, at the place each
//! asks for, and the menus that open from them.

use crate::Session;
use crate::addin_ribbon;
use crate::commands::{CommandId, Invocation};
use crate::worksheet_menu::{Row, focus_item_in, panel_with_submenus, rows_of, step_focus_in};
use dna_skin_runtime::nodes::{CommandNode, NodeKind};
use leptos::{ev::KeyboardEvent, prelude::*, wasm_bindgen::JsCast, web_sys::HtmlElement};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

mod popup;
pub use popup::popup;

/// The Office names of the menus that one of our menus stands for.
pub type Menus = &'static [&'static str];

/// Office has the entries of its cell menu under these names of the ribbon too.
const SAME: [(&str, &str); 2] = [
    (crate::dialogs::insert_delete::INSERT_CELLS, crate::dialogs::insert_delete::INSERT),
    (crate::dialogs::insert_delete::DELETE_CELLS, crate::dialogs::insert_delete::DELETE),
];

/// Our commands behind the numbers that Excel gives the entries of its right-click menus, where a macro changes them with
/// `CommandBars`. The numbers are those that Excel 16.0.20729 told a macro. What isn't here goes by its Office name.
const NUMBERS: [(u32, &[&str]); 46] = {
    use crate::dialogs::{define_name, format_cells, hyperlink, insert_delete, protection, review, sheet_tabs};
    [
        (19, &["classic.copy-cells"]),
        (21, &["classic.cut-cells"]),
        (22, &[crate::paste_special::PASTE]),
        (21437, &[crate::paste_special::OPEN]),
        (295, &[insert_delete::INSERT, insert_delete::INSERT_CELLS]),
        (292, &[insert_delete::DELETE, insert_delete::DELETE_CELLS]),
        (3125, &["grid.clear-contents"]),
        (24508, &["grid.quick-analysis"]),
        (31402, &["grid.cell-menu-filter"]),
        (31435, &["grid.cell-menu-sort"]),
        (34003, &["grid.get-data-from-table"]),
        (2031, &[review::NOTE.command, review::COMMENT.command]),
        (855, &[format_cells::OPEN]),
        (1966, &["grid.open-column-entry-list"]),
        (13380, &[define_name::OPEN]),
        (1576, &[hyperlink::OPEN]),
        (1015, &["grid.follow-hyperlink"]),
        (34646, &[hyperlink::LINK_TO_RANGE]),
        // A row heading, a column heading.
        (296, &[insert_delete::INSERT_ROWS]),
        (293, &[insert_delete::DELETE_ROWS]),
        (541, &["classic.row-height"]),
        (883, &["grid.hide-rows"]),
        (884, &["grid.unhide-rows"]),
        (297, &[insert_delete::INSERT_COLUMNS]),
        (294, &[insert_delete::DELETE_COLUMNS]),
        (542, &["classic.column-width"]),
        (886, &["grid.hide-columns"]),
        (887, &["grid.unhide-columns"]),
        // A sheet tab.
        (945, &["grid.insert-worksheet"]),
        (847, &[sheet_tabs::DELETE]),
        (889, &["sheet.rename"]),
        (848, &[sheet_tabs::MOVE_COPY]),
        (893, &[protection::SHEET]),
        (12181, &[sheet_tabs::TAB_COLOR]),
        (890, &[sheet_tabs::HIDE]),
        (891, &[sheet_tabs::UNHIDE]),
        (946, &[sheet_tabs::SELECT_ALL]),
        // A table.
        (31274, &[insert_delete::INSERT]),
        (31275, &[insert_delete::DELETE]),
        // A PivotTable.
        (459, &["calc.refresh-pivot"]),
        (39739, &["grid.pivot-delete"]),
        (31403, &["grid.cell-menu-sort"]),
        (31404, &["grid.cell-menu-filter"]),
        (12528, &["grid.pivot-subtotal-field"]),
        // A shape.
        (30175, &["grid.group-objects", "grid.ungroup-objects"]),
        (30078, &["grid.bring-to-front", "grid.send-to-back"]),
    ]
};

/// The commands behind the entry of Excel's with this number.
pub(crate) fn numbered(number: u32) -> BTreeSet<String> {
    match NUMBERS.iter().find(|known| known.0 == number) {
        Some((_, commands)) => commands.iter().map(|command| (*command).to_owned()).collect(),
        None => addin_ribbon::office_name(number).map(|name| addin_ribbon::office_commands(&name)).unwrap_or_default(),
    }
}

/// The one lasting copy of a name. The names are those of add-ins' controls and of functions' arguments, so they come
/// back and stay few.
pub(crate) fn lasting(name: &str) -> &'static str {
    thread_local! { static NAMES: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) }; }
    NAMES.with_borrow_mut(|names| match names.get(name) {
        Some(known) => known,
        None => {
            let name: &'static str = Box::leak(name.to_owned().into_boxed_str());
            names.insert(name);
            name
        }
    })
}

/// An add-in's entry as a menu draws it.
fn row(node: &CommandNode) -> Row {
    let on = node.args["enabled"] != serde_json::json!(false) && (node.kind != NodeKind::Menu || !node.children.is_empty());
    Row {
        off: (!on).then_some("The add-in has switched this off for now."),
        checked: node.args["pressed"] == serde_json::json!(true),
        added: Some(Arc::new(node.clone())),
        ..Row::new(lasting(&node.id), node.label.clone())
    }
}

/// `rows`, a menu of the program's own, with what the add-ins add to `menus` and without what they hide.
pub fn with_addins(session: Session, menus: Menus, mut rows: Vec<Row>) -> Vec<Row> {
    let added = addin_ribbon::in_menus(session, menus);
    if added.is_empty() {
        return rows;
    }
    let ours = |id: &str| {
        if let Some(number) = id.strip_prefix('#') {
            return number.parse().map(numbered).unwrap_or_default();
        }
        let mut commands = addin_ribbon::office_commands(id);
        commands.extend(SAME.iter().filter(|same| commands.contains(same.0)).map(|same| same.1.to_owned()).collect::<Vec<_>>());
        commands
    };
    // Whether a row is the one of ours that Office calls `id`, or one that an add-in put after it.
    let mut after: Vec<(String, &'static str)> = Vec::new();
    for entry in added {
        if let Some(hidden) = &entry.hides {
            let commands = ours(hidden);
            rows.retain(|row| row.added.is_some() || !commands.contains(row.command));
            continue;
        }
        if let Some(off) = &entry.greys {
            let commands = ours(off);
            rows.iter_mut().filter(|row| row.added.is_none() && commands.contains(row.command)).for_each(|row| row.off = Some("A macro has switched this off."));
            continue;
        }
        let at = |rows: &[Row], id: &str| {
            let commands = ours(id);
            rows.iter().position(|row| row.added.is_none() && commands.contains(row.command))
        };
        let new = row(&entry.node);
        let place = match &entry.after {
            _ if !entry.before.is_empty() => entry.before.iter().find_map(|id| at(&rows, id)),
            Some(id) => {
                let last = after.iter().rev().find(|known| known.0 == *id).and_then(|known| rows.iter().position(|row| row.command == known.1));
                after.push((id.clone(), new.command));
                last.or_else(|| at(&rows, id)).map(|at| at + 1)
            }
            _ => None,
        };
        rows.insert(place.unwrap_or(rows.len()), new);
    }
    rows
}

fn find(session: Session, menus: Menus, command: &str) -> Option<CommandNode> {
    fn within(node: CommandNode, id: &str) -> Option<CommandNode> {
        if node.id == id { Some(node) } else { node.children.into_iter().find_map(|child| within(child, id)) }
    }
    addin_ribbon::in_menus(session, menus).into_iter().filter(|entry| entry.hides.is_none() && entry.greys.is_none()).find_map(|entry| within(entry.node, command))
}

/// Runs `command` where it is an entry that an add-in put in `menus`. The caller has closed its menu.
pub fn run(session: Session, menus: Menus, command: &str) -> bool {
    let Some(node) = untrack(|| find(session, menus, command)) else { return false };
    if let Some(own) = &node.command {
        let _ = session.run(&Invocation { command: CommandId::from(own.as_str()), args: node.args.clone() });
    }
    true
}

/// One of `menus` is about to open: an add-in that fills a part of it each time does so now. False when a macro has
/// switched it off, so that it stays shut.
#[must_use]
pub fn opens(session: Session, menus: Menus) -> bool {
    if addin_ribbon::menus_off(session, menus) {
        return false;
    }
    addin_ribbon::menus_open(session, menus);
    true
}

/// A menu that opened from an add-in's entry.
#[derive(Clone, Copy, PartialEq)]
struct Branch {
    parent: &'static str,
    x: i32,
    y: i32,
}

/// The menus that are open beside each other, from the worksheet's menu on. One menu is open at a time in a window.
#[derive(Clone, Copy, Default)]
struct Branches(RwSignal<Vec<Branch>>);

/// Closes the add-ins' menus that are open beside the menu `component`, whose entry gets the keys. Whether any was.
pub fn close(session: Session, component: &'static str) -> bool {
    let open = session.local::<Branches>().0.with_untracked(|open| !open.is_empty());
    close_to(session, component, 0, true);
    open
}

/// Opens the menu of the entry `command`, where an add-in put one there. `keys`: its first entry then gets the keys.
pub fn open(session: Session, component: &'static str, menus: Menus, command: &str, keys: bool) -> bool {
    open_at(session, component, menus, 0, command, keys)
}

fn open_at(session: Session, component: &'static str, menus: Menus, level: usize, command: &str, keys: bool) -> bool {
    let Some(node) = untrack(|| find(session, menus, command)).filter(|node| !node.children.is_empty()) else { return false };
    let branches = session.local::<Branches>().0;
    let parent = lasting(&node.id);
    let row = document().query_selector(&format!("[data-dnacalc='{component}'] [data-command='{parent}']")).ok().flatten();
    let Some((row, panel)) = row.and_then(|row| Some((row.clone(), row.closest(".dna-worksheet-menu").ok()??))) else { return true };
    let bounds = panel.get_bounding_client_rect();
    let branch = Branch { parent, x: bounds.right().floor() as i32, y: row.get_bounding_client_rect().top().floor() as i32 };
    if branches.with_untracked(|open| open.get(level) != Some(&branch)) {
        branches.update(|open| {
            open.truncate(level);
            open.push(branch);
        });
        addin_ribbon::fill(session, &node);
    }
    let selector = selector(level);
    let still = move || branches.try_with_untracked(|open| open.get(level) == Some(&branch)) == Some(true);
    crate::worksheet_menu::when_drawn(selector.clone(), still, move |first| {
        // The panel moves into the window by itself. It goes to the other side where it would cover the menu it is of.
        if let Some(panel) = document().query_selector(&selector).ok().flatten().and_then(|level| level.first_element_child())
            .and_then(|panel| panel.dyn_into::<HtmlElement>().ok())
        {
            let own = panel.get_bounding_client_rect();
            if own.left() < bounds.right() - 1.0 && own.width() <= bounds.left() {
                let _ = panel.style().set_property("left", &format!("{}px", (bounds.left() - own.width()).floor()));
                let _ = panel.style().set_property("translate", &format!("0 min(0px, 100vh - 1px - {}px - 100%)", branch.y));
            }
        }
        if keys {
            let _ = first.focus();
        }
    });
    true
}

fn selector(level: usize) -> String {
    format!("[data-addin-menu='{level}']")
}

/// The entry of a menu that has the keys.
fn focused() -> Option<String> {
    document().active_element()?.closest("[data-command]").ok()??.get_attribute("data-command")
}

/// The menu of the program's own whose entries `choices` gives, with those of the add-ins in it.
/// [`panel_with_submenus`] says the rest. `run` gets an add-in's entry too, for [`run`].
#[allow(clippy::too_many_arguments)]
pub fn panel<Choices: IntoIterator<Item: Into<Row>>>(
    session: Session,
    menus: Menus,
    component: &'static str,
    title: &'static str,
    at: (i32, i32),
    choices: impl Fn() -> Choices + 'static,
    run: impl Fn(&'static str) + Copy + 'static,
    expanded: impl Fn(&'static str) -> Option<bool> + Copy + Send + Sync + 'static,
    hover: impl Fn(&'static str) + Copy + 'static,
) -> impl IntoView {
    let branches = session.local::<Branches>().0;
    branches.set(Vec::new());
    on_cleanup(move || drop(branches.try_set(Vec::new())));
    let rows = move || with_addins(session, menus, choices().into_iter().map(Into::into).collect());
    let own = panel_with_submenus(
        component, title, at, rows,
        move |command| if !open(session, component, menus, command, true) { run(command) },
        move |command| expanded(command).or_else(|| shown_open(session, menus, 0, command)),
        move |command| {
            if open(session, component, menus, command, false) {
                return;
            }
            close_to(session, component, 0, false);
            hover(command);
        },
    );
    let keys = move |event: KeyboardEvent| {
        if matches!(event.key().as_str(), "ArrowRight" | "Enter" | " ") && focused().is_some_and(|command| open(session, component, menus, &command, true)) {
            event.prevent_default();
            event.stop_propagation();
        }
    };
    view! { <div on:keydown=keys>{own}{level(session, component, menus, 0, StoredValue::new_local(Box::new(run)))}</div> }
}

/// Whether the menu of `command` is open, where it has one.
fn shown_open(session: Session, menus: Menus, level: usize, command: &'static str) -> Option<bool> {
    find(session, menus, command).filter(|node| !node.children.is_empty())?;
    Some(session.local::<Branches>().0.with(|open| open.get(level).is_some_and(|open| open.parent == command)))
}

/// Closes the add-ins' menus from this level on. `keys`: the entry they opened from gets the keys.
fn close_to(session: Session, component: &'static str, level: usize, keys: bool) {
    let branches = session.local::<Branches>().0;
    let Some(parent) = branches.with_untracked(|open| open.get(level).map(|open| open.parent)) else { return };
    branches.update(|open| open.truncate(level));
    if keys {
        focus_item_in(component, parent);
    }
}

type Run = StoredValue<Box<dyn Fn(&'static str)>, LocalStorage>;

/// The menu that is open at this level, with what is open from it.
fn level(session: Session, component: &'static str, menus: Menus, at: usize, run: Run) -> AnyView {
    let branches = session.local::<Branches>().0;
    let branch = Memo::new(move |_| branches.with(|open| open.get(at).copied()));
    let inside = move || branch.get().map(|branch| {
        let children = move || find(session, menus, branch.parent).map(|node| node.children).unwrap_or_default();
        let title = lasting(&untrack(|| find(session, menus, branch.parent)).map(|node| node.label).unwrap_or_default());
        let choose = move |command: &'static str| {
            if !open_at(session, component, menus, at + 1, command, true) {
                run.with_value(|run| run(command));
            }
        };
        let panel = panel_with_submenus(
            component, title, (branch.x, branch.y),
            move || rows_of(&children(), row),
            choose,
            move |command| shown_open(session, menus, at + 1, command),
            move |command| if !open_at(session, component, menus, at + 1, command, false) { close_to(session, component, at + 1, false) },
        );
        let keys = move |event: KeyboardEvent| {
            if event.is_composing() || event.alt_key() || event.ctrl_key() || event.meta_key() {
                return;
            }
            let command = focused().map(|command| lasting(&command));
            match (event.key().as_str(), command) {
                ("ArrowRight", Some(command)) => drop(open_at(session, component, menus, at + 1, command, true)),
                ("Enter" | " ", Some(command)) => choose(command),
                ("ArrowLeft" | "Escape", _) => close_to(session, component, at, true),
                _ => return step_focus_in(&selector(at), &event),
            }
            event.prevent_default();
            event.stop_propagation();
        };
        view! {
            <div data-addin-menu=at.to_string() on:keydown=keys>{panel}</div>
            {level(session, component, menus, at + 1, run)}
        }
    });
    inside.into_any()
}
