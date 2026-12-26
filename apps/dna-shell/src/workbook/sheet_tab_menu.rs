//! The Classic sheet tab menu targets the worksheet or chart sheet that opened it.

use super::sheet_rename::{COMMAND, SheetRename};
use calc_skin::{Refusal, WorkbookId, grid::Sheet};
use dna_kit::{addin_menus::{self, Menus}, InputMode, Seam, Session, dialogs::{protection, sheet_tabs}, worksheet_menu};

/// Excel's tab menu Insert: a new worksheet before the tab, as Shift+F11 makes.
const INSERT: &str = "grid.insert-worksheet";
use leptos::{
    ev::{KeyboardEvent, MouseEvent, PointerEvent},
    leptos_dom::helpers::request_animation_frame,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{Element, EventTarget, HtmlElement},
};

const MENU: &str = "worksheet-tab-menu";
/// The entries of add-ins come under this name.
const OFFICE: Menus = &["ContextMenuWorkbookPly"];
const SELECTOR: &str = "[data-dnacalc='worksheet-tab-menu']";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    workbook: WorkbookId,
    sheet: Sheet,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct SheetTabMenu(RwSignal<Option<Target>>);

impl SheetTabMenu {
    fn open(self, session: Session, sheet: Sheet, x: i32, y: i32) -> bool {
        let context = session.context();
        if !session.layout().places("grid")
            || context.read_only
            || context.mode != InputMode::Ready
            || !matches!(session.seam(), Seam::Idle)
        {
            return false;
        }
        let Some(stamp) = session.stamp() else {
            return false;
        };
        // A view that declares a menu for a sheet tab shows its own.
        if dna_kit::command_bar::open_view_menu(session, "sheet-tab", (x, y)) {
            self.0.set(None);
            return true;
        }
        if !addin_menus::opens(session, OFFICE) {
            return true;
        }
        self.0.set(Some(Target {
            workbook: stamp.workbook,
            sheet,
            x,
            y,
        }));
        true
    }

    pub(super) fn mouse(self, session: Session, sheet: Sheet, event: &MouseEvent) -> bool {
        if event.default_prevented()
            || event.shift_key()
            || !self.open(session, sheet, event.client_x(), event.client_y())
        {
            return false;
        }
        event.prevent_default();
        event.stop_propagation();
        true
    }

    pub(super) fn keyboard(self, session: Session, sheet: Sheet, event: &KeyboardEvent) -> bool {
        let context_key = event.key() == "ContextMenu" || event.key() == "F10" && event.shift_key();
        if !context_key
            || event.alt_key()
            || event.ctrl_key()
            || event.meta_key()
            || event.is_composing()
        {
            return false;
        }
        let Some(tab) = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .and_then(|element| element.closest("[data-sheet-tab]").ok().flatten())
        else {
            return false;
        };
        let bounds = tab.get_bounding_client_rect();
        if !self.open(
            session,
            sheet,
            bounds.left().round() as i32,
            bounds.bottom().round() as i32,
        ) {
            return false;
        }
        event.prevent_default();
        event.stop_propagation();
        true
    }

    pub(super) fn outside(self, event: &PointerEvent) {
        if self.0.get_untracked().is_some() && !inside(event.target()) {
            self.0.set(None);
        }
    }

    pub(super) fn escape(self, session: Session, event: &KeyboardEvent) -> bool {
        if event.key() != "Escape" || !inside(event.target()) {
            return false;
        }
        if addin_menus::close(session, MENU) {
            event.prevent_default();
            event.stop_propagation();
            return true;
        }
        let Some(target) = self.0.try_update(Option::take).flatten() else {
            return false;
        };
        event.prevent_default();
        event.stop_propagation();
        let selector = format!("[data-sheet-tab='{}:{}']", target.sheet.0, target.sheet.1);
        if let Some(tab) = document()
            .query_selector(&selector)
            .ok()
            .flatten()
            .and_then(|element| element.dyn_into::<HtmlElement>().ok())
        {
            let _ = tab.focus();
        }
        true
    }

    pub(super) fn view(self, session: Session) -> impl IntoView {
        Effect::new(move |_| {
            if let Some(target) = self.0.get() {
                if !session.layout().places("grid")
                    || session
                        .stamp()
                        .is_none_or(|stamp| stamp.workbook != target.workbook)
                {
                    self.0.set(None);
                    return;
                }
                request_animation_frame(move || {
                    if self.0.try_get_untracked().flatten() == Some(target) {
                        worksheet_menu::focus_item_in(MENU, COMMAND);
                    }
                });
            }
        });
        move || {
            self.0.get().map(|target| {
                // Excel's tab menu, in its order. View Code is left out: there is no VBA editor in this view yet.
                let choices = move || {
                    let hidden = session.summary().is_some_and(|book| book.sheets.iter().any(|entry| entry.can_unhide()));
                    [
                        (INSERT, "Insert..."),
                        (sheet_tabs::DELETE, "Delete"),
                        (COMMAND, "Rename"),
                        (sheet_tabs::MOVE_COPY, "Move or Copy..."),
                        (protection::SHEET, protection::sheet_caption(session)),
                        (sheet_tabs::TAB_COLOR, "Tab Color"),
                        (sheet_tabs::HIDE, "Hide"),
                        (sheet_tabs::UNHIDE, "Unhide..."),
                        (sheet_tabs::SELECT_ALL, "Select All Sheets"),
                    ].map(|choice| {
                        let none = (choice.0 == sheet_tabs::UNHIDE && !hidden).then_some("No sheets are hidden.");
                        (choice, protection::limit(session, choice.0).or(none))
                    })
                };
                let panel = addin_menus::panel(
                    session,
                    OFFICE,
                    MENU,
                    "Worksheet tab commands",
                    (target.x, target.y),
                    choices,
                    move |command| {
                        if self.0.try_update(Option::take).flatten() != Some(target)
                            || session.stamp().is_none_or(|stamp| stamp.workbook != target.workbook)
                        {
                            return;
                        }
                        if addin_menus::run(session, OFFICE, command) {
                            return;
                        }
                        let result = if command == COMMAND {
                            session.local::<SheetRename>().open(session, target.sheet)
                        } else {
                            session.command(command).map_err(|error| format!("{error:?}"))
                        };
                        if let Err(reason) = result {
                            session.refuse(Refusal::Invalid { reason });
                        }
                    },
                    |_| None,
                    |_| {},
                );
                view! { <div on:keydown=move |event| worksheet_menu::step_focus(MENU, &event)>{panel}</div> }
            })
        }
    }
}

fn inside(target: Option<EventTarget>) -> bool {
    target
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| element.closest(SELECTOR).ok().flatten())
        .is_some()
}
