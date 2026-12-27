//! Text that reaches the worksheet without a key press: an IME's composition, dictation, the
//! emoji panel, a dropped string (dc-kiafv). Excel's window takes such text in Ready mode and
//! starts the active cell's entry with it. A browser hands such text only to an editable focus,
//! so the grid is an editing host whose drawn content is not editable (`contenteditable=false`)
//! but for one empty anchor: the browser puts its caret there, a composition is written there
//! while it lasts, and the composed text is taken out again and given to the session. Every other
//! change the browser would make to the grid is refused before it happens.

use dna_kit::Session;
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys};

/// The anchor a composition is written into while it lasts. It sits at the grid's top left, so
/// the browser never scrolls the worksheet to show its caret.
pub(super) fn anchor() -> impl IntoView {
    view! { <span class="dna-sheet-ime" data-dnacalc="grid-text" aria-hidden="true"></span> }
}

/// Whether the event is the grid's own: its anchor or the host, not a field drawn inside it (the
/// cell editor, a menu's search box).
fn on_grid(event: &web_sys::Event) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|element| element.matches("[data-dnacalc=grid], .dna-sheet-ime").unwrap_or(false))
}

fn in_cell_editor(event: &web_sys::Event) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|element| element.closest("[data-dna-editor]").is_ok_and(|editor| editor.is_some()))
}

/// Holds back what was typed before while a composition lasts in the grid: an entry that opens its editor now would take the
/// keyboard and break the composition off.
#[derive(Clone, Copy)]
struct Composing(StoredValue<Option<Box<dyn FnOnce(())>>, LocalStorage>);

impl Default for Composing {
    fn default() -> Self {
        Self(StoredValue::new_local(None))
    }
}

/// `beforeinput` on the grid: text starts or continues the entry; nothing else edits the grid.
/// A composition's own steps cannot be refused; [`composed`] takes their result.
pub(super) fn before_input(session: Session, event: &web_sys::InputEvent) {
    // After Enter the cell's editor stays until the workbook has answered: what comes meanwhile is for the next cell.
    if !on_grid(event) && !(session.awaiting_input() && in_cell_editor(event)) {
        return;
    }
    let kind = event.input_type();
    if kind == "insertCompositionText" || event.is_composing() {
        let held = session.mounted::<Composing>().0;
        if on_grid(event) && held.with_value(Option::is_none) {
            held.set_value(Some(Box::new(session.before_next_input(|()| ()))));
        }
        return;
    }
    event.prevent_default();
    if matches!(kind.as_str(), "insertText" | "insertReplacementText" | "insertFromDrop" | "insertFromYank") {
        let text = event.data().or_else(|| {
            event.data_transfer().and_then(|transfer| transfer.get_data("text/plain").ok())
        });
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            session.type_on_stage(&text);
        }
    }
}

/// The end of a composition on the grid: its text leaves the anchor and starts the entry.
pub(super) fn composed(session: Session, event: &web_sys::CompositionEvent) {
    if !on_grid(event) {
        return;
    }
    if let Some(grid) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        && let Ok(Some(anchor)) = grid.query_selector(".dna-sheet-ime")
    {
        anchor.set_text_content(None);
    }
    if let Some(text) = event.data().filter(|text| !text.is_empty()) {
        session.type_on_stage(&text);
    }
    if let Some(go_on) = session.mounted::<Composing>().0.try_update_value(Option::take).flatten() {
        go_on(());
    }
}
