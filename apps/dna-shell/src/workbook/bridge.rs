//! The Name Box and the formula bar as parts any layout can place.
//!
//! The chrome's Bridge mounts them through [`name_box`] and [`formula_bar`], and [`install_blocks`]
//! registers the same functions against their descriptors. Both work on the session: the draft, the caret
//! and the reference picker belong to it, so a layout without either part still enters cells in place, and
//! a bar that is removed takes no draft with it.

use super::{FormulaBarSize, TOGGLE_FORMULA_BAR, a1, formula_bar_divider};
use dna_kit::page::blocks::{BlockCommand, BlockFocus, BlockSpec, Cardinality, Region};
use calc_skin::drafts_formula;
use dna_formula_ui::editor::Popup;
use dna_formula_ui::formula_field::{FormulaAssist, TextBinding};
use dna_formula_ui::function_card::attach_functions;
use dna_kit::dialogs::insert_function;
use dna_kit::functions::known_functions;
use dna_kit::{Registry, Seam, Session};
use leptos::prelude::*;
use serde_json::json;

/// The formula bar's height and whether it is expanded, kept with the session so the toggle command and
/// every mount of the bar agree.
#[derive(Clone, Copy)]
pub(super) struct BarSize(pub(super) RwSignal<FormulaBarSize>);

impl Default for BarSize {
    fn default() -> Self {
        Self(RwSignal::new(FormulaBarSize::default()))
    }
}

/// The workbook's names as the Name Box lists them, for the search of commands and cells.
#[derive(Clone, Copy, Default)]
pub(super) struct KnownNames(pub(super) RwSignal<Vec<String>>);

/// What is typed next goes into the cell, or to the object that is selected.
fn to_cells(session: Session) {
    if let Some(stage) = session.local::<super::sheet_tabs::StageNode>().0.get_untracked() {
        let _ = stage.focus();
    }
}

/// The box that shows the name of the selected cells or the active cell's address, and takes an address or a name to go
/// to. A new name becomes the selected cells' name. Its arrow lists the names.
pub fn name_box(session: Session) -> impl IntoView {
    // What a person has typed and not yet entered: it stays shown when the workbook service publishes a
    // selection meanwhile (dc-9k7y4); Enter, Escape or leaving the box shows the active cell again.
    let typed = RwSignal::new(None::<String>);
    let names = dna_kit::name_box::Names::watch(session);
    let known = session.local::<KnownNames>().0;
    Effect::new(move |_| known.set(names.list()));
    let shown = move || dna_kit::charts::shown_object(session).map(|(name, _)| name).or_else(|| names.of_selection()).or_else(|| session.active().map(a1)).unwrap_or_default();
    let to_cells = move || to_cells(session);
    // The address stays as it was while the box has the keys: entries on their way still move the active cell, and a new
    // text would no longer be selected, so typing would add to it.
    let held = RwSignal::new(None::<String>);
    view! {
        <input class="dna-book-name" aria-label="Cell address" data-dnacalc="name-box"
            disabled=move || session.active().is_none()
            prop:value=move || typed.get().or_else(|| held.get()).unwrap_or_else(shown)
            on:input=move |event| typed.set(Some(event_target_value(&event)))
            on:focus=move |_| held.set(Some(untrack(shown)))
            on:blur=move |_| {
                typed.set(None);
                held.set(None);
            }
            // A click selects the whole address, so that typing replaces it; a click in typed text places the caret.
            on:click=move |event| if typed.with_untracked(Option::is_none) {
                event_target::<leptos::web_sys::HtmlInputElement>(&event).select();
            }
            on:keydown=move |event: leptos::ev::KeyboardEvent| match event.key().as_str() {
                "Enter" => {
                    let text = event_target_value(&event);
                    let changed = typed.with_untracked(Option::is_some);
                    typed.set(None);
                    // The name of an object is no place to go to.
                    if !changed && untrack(|| dna_kit::charts::shown_object(session)).is_some() {
                        return to_cells();
                    }
                    dna_kit::dialogs::define_name::enter_name_box(session, text);
                    to_cells();
                }
                "Escape" => {
                    typed.set(None);
                    held.set(None);
                }
                _ => {}
            }/>
        <select class="dna-book-names" aria-label="Names" title="Names" data-dnacalc="name-list"
            disabled=move || names.list().is_empty()
            on:change=move |event| {
                let name = event_target_value(&event);
                event_target::<leptos::web_sys::HtmlSelectElement>(&event).set_selected_index(0);
                if !name.is_empty() {
                    session.go_to(name);
                    to_cells();
                }
            }>
            <option value=""></option>
            {move || names.list().into_iter().map(|name| view! { <option value=name.clone()>{name.clone()}</option> }).collect_view()}
        </select>
    }
}

/// The formula bar: the session's one entry field outside the cell, with its expand control. The field
/// is the session's [`dna_kit::formula_bar::FormulaBar`], which a worksheet attaches its reference picker to.
pub fn formula_bar(session: Session) -> impl IntoView {
    let size = session.local::<BarSize>().0;
    let bar = session.local::<dna_kit::formula_bar::FormulaBar>();
    let field = bar.field;
    let mut assist = FormulaAssist::new(TextBinding::new(Signal::derive(move || session.entry()), move |text| session.edit_text(text)));
    assist.field = field;
    // The help is the bar's while the draft is typed here, and gone with the draft.
    let drafting = Signal::derive(move || session.edit().is_some() && !matches!(session.seam(), Seam::Queued | Seam::Previewing | Seam::Committing));
    assist.show_help_while(drafting);
    attach_functions(assist, known_functions(session, move || drafting.get() && drafts_formula(&session.entry())));
    Effect::new(move |_| if !drafting.get() { assist.reset() });
    // Enter takes a function from the list once a person moved in the list, and enters the formula before that, as in Excel.
    let moved = RwSignal::new(false);
    let caret_moved = move || {
        bar.update_caret();
        if untrack(|| drafting.get()) {
            assist.follow(false);
        }
    };
    // What is written for the chosen part of a chart, until Enter gives it to the chart.
    let object = move || dna_kit::charts::shown_object(session).filter(|_| session.edit().is_none());
    let draft = RwSignal::new(None::<String>);
    // Enter gave this to the chart, and the answer is not there yet.
    let sent = RwSignal::new(None::<String>);
    let writing = RwSignal::new(false);
    let part = Memo::new(move |_| object().map(|(name, _)| (name, dna_kit::charts::formula_part(session))));
    Effect::new(move |_| {
        part.track();
        draft.set(None);
        sent.set(None);
    });
    // A formula that the chart refuses stays to be corrected, as in Excel.
    Effect::new(move |_| {
        let idle = matches!(session.seam(), Seam::Idle);
        let Some(text) = sent.get().filter(|_| idle) else { return };
        sent.set(None);
        if untrack(|| session.last_refusal()).is_some() {
            draft.set(Some(text));
            if let Some(field) = field.get_untracked() {
                let _ = field.focus();
            }
        }
    });
    let takes = Memo::new(move |_| writing.get() && part.get().is_some_and(|(_, part)| part.is_some()));
    let insert = dna_kit::commands::CommandId::new(insert_function::OPEN);
    let picks = dna_kit::range_pick::FormulaPicks::new(session, field, takes, move |text| draft.set(Some(text)));
    view! {
        <button type="button" class="dna-book-fx" data-dnacalc="insert-function" aria-label="Insert Function" title="Insert Function"
            disabled=move || !session.command_state(&insert).is_some_and(|state| state.enabled)
            // The editor keeps the keyboard and its caret, where the function goes.
            on:mousedown=move |event| event.prevent_default()
            on:click=move |_| session.after_input(move || { let _ = session.command(insert_function::OPEN); })>
            "ƒx"
        </button>
        <textarea class="dna-book-formula" aria-label="Formula bar" data-dnacalc="formula-bar" node_ref=field
            rows="1" wrap=move || if size.get().expanded { "soft" } else { "off" }
            data-expanded=move || size.get().expanded.to_string()
            style:block-size=move || {
                let size = size.get();
                size.expanded.then(|| format!("{}px", size.pixels))
            }
            prop:value=move || match object() {
                Some((_, formula)) => draft.get().unwrap_or(formula),
                None => bar.building().unwrap_or_else(|| session.entry() + bar.suffix().unwrap_or_default()),
            }
            // The cell under an object is not what is selected.
            prop:readOnly=move || session.summary().is_some_and(|book| book.capabilities.read_only)
                || part.get().is_some_and(|(_, part)| part.is_none()) || bar.building().is_some()
            on:input=move |event| {
                let field: leptos::web_sys::HtmlTextAreaElement = event_target(&event);
                if untrack(object).is_some() {
                    return draft.set(Some(field.value()));
                }
                bar.update_caret();
                if untrack(|| bar.suffix()).is_some() {
                    session.edit_completed_text(field.value());
                } else {
                    session.edit_text(field.value());
                }
                moved.set(false);
                assist.follow(true);
            }
            on:keydown=move |event| {
                if untrack(object).is_some() {
                    event.stop_propagation();
                    let enter = event.key() == "Enter" && !event.is_composing();
                    if picks.key(&dna_kit::session::key_input(&event)) {
                        return event.prevent_default();
                    }
                    if !enter && event.key() != "Escape" {
                        return;
                    }
                    event.prevent_default();
                    let written = draft.get_untracked().filter(|_| enter);
                    draft.set(None);
                    if let Some(text) = written {
                        let command = dna_kit::commands::CommandId::new("grid.chart-formula");
                        if session.run(&dna_kit::Invocation { command, args: json!(text) }).is_ok() {
                            sent.set(Some(text));
                        }
                    }
                    return to_cells(session);
                }
                let open = assist.popup.with_untracked(Popup::is_open) && untrack(|| drafting.get());
                let plain = !(event.ctrl_key() || event.meta_key() || event.alt_key() || event.shift_key() || event.is_composing());
                if !open || !plain {
                    return;
                }
                if event.key() == "Enter" && moved.get_untracked() {
                    event.prevent_default();
                    assist.accept();
                } else if assist.popup_keydown(&event) {
                    moved.set(matches!(event.key().as_str(), "ArrowDown" | "ArrowUp"));
                } else {
                    return;
                }
                event.stop_propagation();
            }
            on:focus=move |_| {
                assist.set_focused(true);
                writing.set(true);
            }
            on:blur=move |_| {
                assist.set_focused(false);
                writing.set(false);
            }
            on:keyup=move |event| if !matches!(event.key().as_str(), "ArrowDown" | "ArrowUp" | "Enter" | "Tab" | "Escape") {
                caret_moved();
            } else {
                bar.update_caret();
            }
            on:click=move |event| {
                caret_moved();
                let field: leptos::web_sys::HtmlTextAreaElement = event_target(&event);
                if untrack(object).is_none() && !field.read_only() {
                    session.formula_bar_clicked();
                }
            }
            on:select=move |_| bar.update_caret()/>
        <span class="dna-book-formula-help">{assist.help_beside()}</span>
        <button type="button" data-command=TOGGLE_FORMULA_BAR aria-keyshortcuts="Control+Shift+U"
            aria-expanded=move || size.get().expanded.to_string()
            aria-label=move || if size.get().expanded {
                "Collapse Formula Bar"
            } else {
                "Expand Formula Bar"
            }
            on:mousedown=move |event| event.prevent_default()
            on:click=move |_| { let _ = session.command(TOGGLE_FORMULA_BAR); }>
            {move || if size.get().expanded { "▴" } else { "▾" }}
        </button>
        {formula_bar_divider(field, size)}
    }
}

/// The descriptors of the two Bridge blocks.
pub fn block_specs() -> [BlockSpec; 2] {
    let places = [Region::Bridge, Region::Chrome, Region::Page];
    let name = BlockSpec::new("name-box", "Name Box", &places)
        .states(&["no-selection", "typing"])
        .focus(BlockFocus::Tab)
        .example(json!({}), json!({}));
    let mut bar = BlockSpec::new("formula-bar", "Formula bar", &places)
        .states(&["ready", "editing", "pointing", "expanded", "read-only"])
        .focus(BlockFocus::Owns)
        .capability("write", false, "The entry is shown and cannot be changed")
        .example(json!({}), json!({}));
    // The session has one entry field outside the cell, and the worksheet's reference picker attaches to it.
    bar.cardinality = Cardinality::One;
    // Insert Function belongs to the worksheet: without one its button is grey.
    bar.commands = vec![BlockCommand { id: TOGGLE_FORMULA_BAR.into(), args: None }];
    [name, bar]
}

/// Registers the Name Box and the formula bar as blocks.
pub fn install_blocks(registry: &mut Registry) {
    let [name, bar] = block_specs();
    registry.block(name, |part| name_box(part.session).into_any());
    registry.block(bar, |part| formula_bar(part.session).into_any());
}
