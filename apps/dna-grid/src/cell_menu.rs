//! Context commands for the current worksheet selection.

use super::worksheet_menu::{self, focus_grid, focus_item_in};
use calc_skin::{Refusal, SourceRef, ViewId, WorkbookId, address, grid::Key};
use dna_kit::{InputMode, Seam, Session, ViewCommand, dialogs::review};
use leptos::{
    ev::{MouseEvent, PointerEvent},
    leptos_dom::helpers::request_animation_frame,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::Element,
};

const COMPONENT: &str = "worksheet-cell-menu";
const COPY: &str = "classic.copy-cells";
/// The actions of Excel's cell menu that the Classic skin has, in Excel's order (dc-971p.74).
const ITEMS: [(&str, &str); 16] = [
    ("classic.cut-cells", "Cut"),
    (COPY, "Copy"),
    ("classic.paste-all", "Paste"),
    (dna_kit::paste_special::OPEN, "Paste Special…"),
    (dna_kit::dialogs::insert_delete::INSERT, "Insert…"),
    (dna_kit::dialogs::insert_delete::DELETE, "Delete…"),
    ("grid.clear-contents", "Clear Contents"),
    (dna_kit::sort_dialog::ASCENDING, "Sort Ascending"),
    (dna_kit::sort_dialog::DESCENDING, "Sort Descending"),
    (dna_kit::sort_dialog::OPEN, "Custom Sort…"),
    (review::COMMENT.command, "New Comment"),
    (review::NOTE.command, "New Note"),
    (dna_kit::dialogs::format_cells::OPEN, "Format Cells…"),
    (super::column_entries::OPEN, "Pick From Drop-down List…"),
    (dna_kit::dialogs::define_name::OPEN, "Define Name…"),
    (dna_kit::dialogs::hyperlink::OPEN, "Link"),
];

#[derive(Clone)]
struct Menu {
    workbook: WorkbookId,
    target: SourceRef,
    threaded: Option<bool>,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
struct CellMenu(RwSignal<Option<Menu>>);

fn items(session: Session) -> impl Iterator<Item = (&'static str, &'static str)> {
    let read_only = session
        .summary()
        .is_some_and(|book| book.capabilities.read_only);
    let threaded = session.local::<CellMenu>().0.with_untracked(|menu| menu.as_ref().and_then(|menu| menu.threaded));
    ITEMS
        .into_iter()
        .filter_map(move |(command, label)| {
            if command == review::NOTE.command {
                return match threaded {
                    Some(true) => None,
                    Some(false) => Some((command, "Edit Note")),
                    None => Some((command, label)),
                };
            }
            if command == review::COMMENT.command {
                return match threaded {
                    Some(false) => None,
                    Some(true) => Some((command, "Reply")),
                    None => Some((command, label)),
                };
            }
            Some((command, label))
        })
        .filter(move |&(command, _)| !read_only || command == COPY)
}

fn open(session: Session, x: i32, y: i32) -> Result<(), String> {
    if session.mode() != InputMode::Ready || !matches!(session.seam(), Seam::Idle) {
        return Err("Finish the current worksheet action first.".into());
    }
    let workbook = session.stamp().ok_or("Open a workbook first.")?.workbook;
    let target = session
        .selection()
        .map(|selection| selection.target)
        .filter(|target| matches!(target, SourceRef::Cells { .. }))
        .ok_or("Select worksheet cells first.")?;
    // A right click inside the selection keeps its active cell. Use that marker for the
    // menu caption. The dialog reads the cell again at its opening revision before editing.
    let threaded = session.active().and_then(|Key(_, _, row, column)| {
        let grid = session.local::<super::autofit::GridElement>().0.get_untracked()?;
        let selector = format!("[data-cell='{}']", address::address(row, column));
        let kind = grid.query_selector(&selector).ok()??.get_attribute("data-review")?;
        Some(kind == "comment")
    });
    session.local::<CellMenu>().0.set(Some(Menu {
        threaded,
        workbook,
        target,
        x,
        y,
    }));
    Ok(())
}

fn open_selected(session: Session) -> Result<(), String> {
    let grid = session
        .local::<super::autofit::GridElement>()
        .0
        .get_untracked()
        .ok_or("Open a worksheet first.")?;
    let cell = grid
        .query_selector("[data-cell].dna-active")
        .ok()
        .flatten()
        .ok_or("Show the selected cell first.")?;
    let bounds = cell.get_bounding_client_rect();
    open(
        session,
        bounds.left().round() as i32,
        bounds.bottom().round() as i32,
    )
}

fn clicked_cell(session: Session, event: &MouseEvent) -> Option<Key> {
    let Key(sheet, generation, _, _) = session.active()?;
    let element = event.target()?.dyn_into::<Element>().ok()?;
    let cell = element.closest("[data-cell]").ok()??;
    let (row, column) = address::parse_address(&cell.get_attribute("data-cell")?)?;
    Some(Key(sheet, generation, row, column))
}

pub(super) fn on_context(session: Session, event: &MouseEvent) {
    if event.default_prevented()
        || event.shift_key()
        || session.mode() != InputMode::Ready
        || !matches!(session.seam(), Seam::Idle)
    {
        return;
    }
    let Some(at) = clicked_cell(session, event) else {
        return;
    };
    if !super::contains_cell(&super::selected_areas(session), at) {
        let dna_kit::Live::Ready(geometry) = session.worksheet_geometry() else {
            return;
        };
        super::select_cell_or_merge(session, at, &geometry.body.merges);
    }
    if open(session, event.client_x(), event.client_y()).is_ok() {
        event.prevent_default();
        event.stop_propagation();
    }
}

fn take_menu(session: Session) -> Option<Menu> {
    let menu = session
        .local::<CellMenu>()
        .0
        .try_update(Option::take)
        .flatten()?;
    focus_grid(session);
    Some(menu)
}

pub(super) fn cancel(session: Session) -> bool {
    take_menu(session).is_some()
}

pub(super) fn outside(session: Session, event: &PointerEvent) {
    if session.local::<CellMenu>().0.get_untracked().is_none() {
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
    let menu = take_menu(session).ok_or("Open the worksheet cell menu first.")?;
    if session
        .stamp()
        .is_none_or(|stamp| stamp.workbook != menu.workbook)
        || session
            .selection()
            .is_none_or(|selection| selection.target != menu.target)
    {
        return Err("The selection changed. Open the worksheet cell menu again.".into());
    }
    // The target command publishes its own refusal, including its user-facing label.
    let _ = session.command(action);
    Ok(())
}

fn move_focus(session: Session, next: bool) {
    let current = document()
        .active_element()
        .and_then(|element| element.get_attribute("data-command"));
    let visible: Vec<_> = items(session).collect();
    let step = if next { 1 } else { visible.len() - 1 };
    let index = visible
        .iter()
        .position(|&(command, _)| current.as_deref() == Some(command))
        .map_or(0, |index| (index + step) % visible.len());
    focus_item_in(COMPONENT, visible[index].0);
}

pub(super) fn commands(view: &ViewId, session: Session) -> Vec<ViewCommand> {
    vec![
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
                let current = document()
                    .active_element()
                    .and_then(|element| element.get_attribute("data-command"));
                if let Some((command, _)) =
                    items(session).find(|&(command, _)| current.as_deref() == Some(command))
                {
                    choose(session, command)?;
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
    ]
}

pub(super) fn view(session: Session) -> impl IntoView {
    let menu = session.local::<CellMenu>().0;
    Effect::new(move |_| {
        if menu.get().is_some() {
            request_animation_frame(move || {
                if menu.try_get_untracked().flatten().is_some()
                    && let Some((command, _)) = items(session).next()
                {
                    focus_item_in(COMPONENT, command);
                }
            });
        }
    });
    move || {
        menu.get().map(|menu| {
            worksheet_menu::panel_with_handler(
                COMPONENT,
                "Worksheet cell commands",
                menu.x,
                menu.y,
                items(session),
                move |command| {
                    if let Err(reason) = choose(session, command) {
                        session.refuse(Refusal::Invalid { reason });
                    }
                },
            )
        })
    }
}
