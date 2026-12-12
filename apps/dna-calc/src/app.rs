//! The DNA Calc shell: the mast with the document's name and the file commands (New, Open, Save),
//! the edit and calculation commands (Undo, Redo, Calculate, the calculation mode), the skin
//! switcher, the formula bar (the name box and the formula field DNA OneCalc shows too), the active
//! skin, the sheet tabs, and the status line with the active cell's provenance.
//!
//! Every element a person uses carries a `data-dnacalc` attribute naming its role; the browser
//! smoke test (`cargo xtask app smoke calc`) drives the page through them.
//!
//! Opening reads the chosen file's bytes in the browser and hands them to calc-host; saving
//! writes calc-host's package bytes to a file the browser downloads. No file leaves the browser.
//!
//! Ported from DnaTreeCalc (commit bf6dfd7) `src/dnacalc-app/src/app.rs` (`CalcApp`: the document
//! line, the open and save verbs and their status, the stage registry with the sheet, notebook and
//! atlas stages) and `src/dnacalc-shell/src/shell.rs` (the mast's stage switcher, the bridge slot
//! that holds the formula editor, the strip). Left behind: the desktop file bridge, the command
//! deck, the inspector and registry rails, and the profile badge.

use crate::workbook_command::cell_target;
use crate::atlas::AtlasSkin;
use crate::canvas::CanvasSkin;
use crate::cells;
use crate::controller::{Controller, EditOrigin};
use crate::grid::GridSkin;
use crate::ledger::LedgerSkin;
use crate::notebook::NotebookSkin;
use crate::skin::SkinId;
use crate::skin::{SkinContext, SkinRegistry, SkinResolution, resolve_active_skin, switch_skin};
use crate::tree::TreeSkin;
use crate::wire;

use leptos::prelude::*;
use std::sync::Arc;

/// The skins DNA Calc registers, in the switcher's order.
pub fn registry() -> SkinRegistry {
    SkinRegistry::new()
        .with_skin(Arc::new(GridSkin))
        .with_skin(Arc::new(NotebookSkin))
        .with_skin(Arc::new(AtlasSkin))
        .with_skin(Arc::new(TreeSkin))
        .with_skin(Arc::new(CanvasSkin))
        .with_skin(Arc::new(LedgerSkin))
}

/// Offers `bytes` as a file the browser downloads under `name`.
#[cfg(target_arch = "wasm32")]
pub(crate) fn download(name: &str, bytes: &[u8]) -> Result<(), String> {
    dna_formula_ui::web::download_bytes(
        name,
        match name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("xltx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
            Some("xltm") => "application/vnd.ms-excel.template.macroEnabled.12",
            Some("xlsm") => "application/vnd.ms-excel.sheet.macroEnabled.12",
            _ => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        },
        bytes,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn download(_name: &str, _bytes: &[u8]) -> Result<(), String> {
    Ok(())
}

/// Reads the file an input chose and opens it.
#[cfg(target_arch = "wasm32")]
pub(crate) fn open_chosen(
    controller: Controller,
    input: web_sys::HtmlInputElement,
    chosen: impl FnOnce(String, Vec<u8>) + 'static,
) {
    if let Some(file) = input.files().and_then(|f| f.get(0)) {
        controller.status.set(crate::controller::Status {
            text: format!("Opening {}", file.name()),
            refused: false,
        });
    }
    dna_formula_ui::web::read_chosen(input, None, move |result| match result {
        Ok((name, bytes)) => chosen(name, bytes),
        Err(error) => controller.status.set(crate::controller::Status {
            text: error,
            refused: true,
        }),
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_chosen(
    _controller: Controller,
    _input: web_sys::HtmlInputElement,
    _chosen: impl FnOnce(String, Vec<u8>) + 'static,
) {
}

#[derive(Clone)]
pub(crate) enum Replacement {
    New,
    OpenNative,
    Open(String, Vec<u8>),
    OpenEditing(String, Vec<u8>),
    Template(String, Vec<u8>),
    PersonalEditing(String, Vec<u8>),
}

pub(crate) fn focus(selector: &str) {
    use wasm_bindgen::JsCast;
    if let Some(element) = selector
        .split(", ")
        .find_map(|selector| document().query_selector(selector).ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = element.focus();
    }
}

pub(crate) fn native_file_picker() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Reflect::has(&js_sys::global(), &"__dnacalcDesktop".into()).unwrap_or(false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// The application.
pub fn app() -> impl IntoView {
    app_with_transport(std::rc::Rc::new(crate::port::BrowserTransport))
}
/// The shell over an injected transport. Native compositions keep the worker outside the UI.
#[inline(never)]
pub fn app_with_transport(
    transport: std::rc::Rc<dyn dna_calc_model::WorkbookTransport>,
) -> AnyView {
    let controller = Controller::with_transport(transport);
    controller.install_input_queue();
    let registry = registry();
    controller.register_skins(registry.clone());
    let active_skin = controller.active_skin;
    let grid_speech = {
        let registry = registry.clone();
        Memo::new(move |_| {
            matches!(resolve_active_skin(&registry, active_skin.get().as_deref()),
            SkinResolution::Mount(skin) if skin.id() == dna_calc_model::SkinId::Grid)
        })
    };
    let assist = controller.assist;
    // The evaluation trace of the formula being edited (dna-formula-ui's panel): stale once the
    // formula or the workbook changes.
    let trace_panel = dna_formula_ui::trace_panel::TracePanel::new();
    let file_input = NodeRef::<leptos::html::Input>::new();
    let replace_dialog = NodeRef::<leptos::html::Dialog>::new();
    let replacement = RwSignal::new(None::<Replacement>);
    let replace = move |next: Replacement| match next {
        Replacement::New => {
            if let Some((name, bytes)) = crate::files::default_template("Book") {
                controller.open_template(&name, bytes, |_| {});
            } else {
                controller.new_workbook();
            }
        }
        Replacement::Template(name, bytes) => controller.open_template(&name, bytes, |_| {}),
        Replacement::PersonalEditing(name, bytes) => controller.edit_personal_template(name, bytes),
        Replacement::OpenNative => controller.open_native(),
        Replacement::Open(name, bytes) => controller.open(&name, bytes, |_| {}),
        Replacement::OpenEditing(name, bytes) => controller.open_mode(&name, bytes, true, |_| {}),
    };
    let request_replace = Callback::new(move |next: Replacement| {
        if controller.has_dirty_work() {
            replacement.set(Some(next));
        } else {
            replace(next);
        }
    });
    let keep_working = move || {
        replacement.set(None);
        if let Some(dialog) = replace_dialog.get_untracked() {
            dialog.close();
        }
        controller.status.set(crate::controller::Status {
            text: "Current workbook kept; replacement cancelled".to_owned(),
            refused: false,
        });
        controller.focus_pending_draft();
    };
    Effect::new(move |_| {
        let pending = replacement.get().is_some();
        if let Some(dialog) = replace_dialog.get() {
            if pending && !dialog.open() {
                let _ = dialog.show_modal();
            } else if !pending && dialog.open() {
                dialog.close();
            }
        }
    });
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let unload = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::BeforeUnloadEvent)>::new(
            move |event: web_sys::BeforeUnloadEvent| {
                if controller.has_dirty_work() {
                    event.prevent_default();
                    event.set_return_value("");
                }
            },
        );
        let _ = window()
            .add_event_listener_with_callback("beforeunload", unload.as_ref().unchecked_ref());
        let unload = StoredValue::new_local(unload);
        on_cleanup(move || {
            unload.with_value(|unload| {
                let _ = window().remove_event_listener_with_callback(
                    "beforeunload",
                    unload.as_ref().unchecked_ref(),
                );
            });
        });
    }
    let result_details = NodeRef::<leptos::html::Details>::new();
    let result_open = RwSignal::new(false);
    // A late value publication may change provenance after a native disclosure toggle.
    // An explicitly opened panel follows navigation; an explicit close holds for this selection.
    type ResultTarget = (u64, Option<calc_value::CellKey>, u64);
    let result_choice = StoredValue::new(None::<(ResultTarget, bool)>);
    Effect::new(
        move |previous: Option<(ResultTarget, Option<cells::Provenance>, bool)>| {
            let target = (
                controller.generation.get(),
                controller.active_key(),
                controller.reveal_epoch.get(),
            );
            let cell = controller.active_cell();
            let key = (
                target,
                cell.as_ref().map(|c| c.provenance),
                cell.as_ref().is_some_and(|c| c.kind == "error"),
            );
            if !result_choice
                .get_value()
                .is_some_and(|(chosen, open)| chosen.0 == target.0 && (open || chosen == target))
            {
                result_choice.set_value(None);
                if previous.as_ref() != Some(&key) {
                    result_open.set(key.1 == Some(cells::Provenance::Refused) || key.2);
                }
            }
            key
        },
    );

    // Array details come from the existing worker projection, just as Notebook's do.
    // A new selection, authored revision or committed value publication dismisses old details.
    let array_detail = RwSignal::new(None::<wire::BlockDetail>);
    let array_failure = RwSignal::new(String::new());
    let detail_epoch = StoredValue::new(0u64);
    Effect::new(move |_| {
        let generation = controller.generation.get();
        let revision = controller.revision.get();
        controller.selection.track();
        let at = controller.active_key();
        let open = result_open.get();
        detail_epoch.update_value(|n| *n += 1);
        let asked = detail_epoch.get_value();
        array_detail.set(None);
        array_failure.set(String::new());
        let Some(at) = at.filter(|_| open) else {
            return;
        };
        controller.ask_result(
            wire::Request::BlockDetail(wire::Area::of(calc_value::GridArea::cell(at))),
            move |reply| {
                if detail_epoch.try_get_value() != Some(asked)
                    || controller.generation.try_get_untracked() != Some(generation)
                    || controller.revision.try_get_untracked() != Some(revision)
                    || controller.active_key_untracked() != Some(at)
                {
                    return;
                }
                match reply {
                    Ok(wire::Reply::BlockDetail(detail)) => {
                        array_detail.try_set(Some(detail));
                    }
                    Err(reason) => {
                        array_failure.try_set(format!("Array details unavailable: {reason}"));
                    }
                    _ => {}
                }
            },
        );
    });

    // While nothing is edited, the formula bar shows the active cell's input.
    Effect::new(move |_| {
        if controller.editing.get().is_none() {
            let text = controller
                .active_cell()
                .map(|cell| cell.input)
                .unwrap_or_default();
            controller.edit_text.set(text);
            assist.reset();
        }
    });
    let spill_child = Memo::new(move |_| {
        controller.active_cell().and_then(|cell| cell.spill_child())
    });
    let spill_read_only = Signal::derive(move || {
        controller.editing.get().is_none() && spill_child.get().is_some()
    });
    let formula_diagnostics = Signal::derive(move || {
        if controller.editing.get() != Some(EditOrigin::Bar) {
            return Vec::new();
        }
        controller.edit_text.with(|source| {
            if !source.trim_start().starts_with('=') {
                return Vec::new();
            }
            let end = source.encode_utf16().count();
            calc_fml::parse_formula(source)
                .diagnostics()
                .iter()
                .map(|diagnostic| {
                    let span = diagnostic.span;
                    if span.len == 0 && span.start == end {
                        // End-of-input has no overlay run. Mark the last visible token.
                        let last = source.trim_end().encode_utf16().count() - 1;
                        calc_fml::syntax::TextSpan::new(last, 1)
                    } else {
                        span
                    }
                })
                .collect()
        })
    });

    let name_box = RwSignal::new(String::new());
    let name_box_field = NodeRef::<leptos::html::Input>::new();
    let name_box_epoch = StoredValue::new(0u64);
    // The field owns its text only while it holds native focus. A stored flag cannot answer
    // this: in a window without system focus, Firefox moves focus without a blur event.
    let name_box_owns = move || {
        name_box_field.get_untracked().is_some_and(|field| {
            let field: &web_sys::Element = field.as_ref();
            field
                .owner_document()
                .and_then(|page| page.active_element())
                .as_ref()
                == Some(field)
        })
    };
    // A delayed selection reply must not replace a focused native draft or collapse
    // its Ctrl+A selection before the next key (dc-971p.53). A draft belongs to its
    // workbook, so a replacement retires it and any address still on its way.
    Effect::new(move |opened: Option<u64>| {
        let (row, col) = controller.active.get();
        let generation = controller.generation.get();
        let replaced = opened.is_some_and(|opened| opened != generation);
        if replaced {
            name_box_epoch.update_value(|n| *n += 1);
        }
        if replaced || !name_box_owns() {
            name_box.set(cells::address(row, col));
        }
        generation
    });
    let go_to = move |text: String| {
        let epoch = name_box_epoch.get_value();
        controller.go_to_text(text, move |accepted| {
            let (row, col) = controller.active.get_untracked();
            // Invalid submissions still restore the address unless newer native input owns it.
            if name_box_epoch.get_value() == epoch {
                name_box.set(cells::address(row, col));
            }
            if accepted && name_box_epoch.get_value() == epoch {
                controller.focus_active_skin();
            }
        })
    };

    let bar_key = Callback::new(move |ev| controller.editor_key(ev, assist));

    let save_as_open = RwSignal::new(false);
    let save = move |shortcut: bool| {
        if controller.summary.get_untracked().unsaved {
            controller.prepare_save_as(move || save_as_open.set(true));
            return;
        }
        let saved = move |name: String, bytes: Vec<u8>| {
            if let Err(error) = download(&name, &bytes) {
                controller.status.set(crate::controller::Status {
                    text: format!("The download did not start: {error}. Keep this workbook open."),
                    refused: true,
                });
            } else {
                controller.status.set(crate::controller::Status {
                    text: format!("Download started: {name}. Check your downloads; durable storage is unconfirmed."),
                    refused: false,
                });
            }
        };
        if shortcut {
            controller.save_from_shortcut(saved);
        } else {
            controller.save(saved);
        }
    };

    let skin_buttons = {
        let registry = registry.clone();
        registry
            .skins()
            .iter()
            .enumerate()
            .map(|(index, skin)| {
                let id = skin.id().stable_id();
                let title = skin.title();
                let registry = registry.clone();
                let slot = (index + 1) as u8;
                let pressed = move || {
                    let active = active_skin.get();
                    let shown = match active.as_deref() {
                        Some(active) => active == id,
                        None => slot == 1,
                    };
                    if shown { "true" } else { "false" }
                };
                view! {
                    <button
                        type="button"
                        data-dnacalc=format!("skin-{id}")
                        disabled=move || controller.input_pending()
                        aria-pressed=pressed
                        title=format!("{title} (Alt+{slot})")
                        on:click=move |_| {
                            switch_skin(controller, &registry, slot);
                        }
                    >
                        {title}
                    </button>
                }
            })
            .collect_view()
    };

    let skin_view = {
        let registry = registry.clone();
        move || match resolve_active_skin(&registry, active_skin.get().as_deref()) {
            SkinResolution::Mount(skin) => skin.mount(SkinContext { controller }),
            SkinResolution::Unavailable { active } => view! {
                <div class="dc-unavailable" data-dnacalc="skin-unavailable">
                    {format!(
                        "The skin {:?} is not available in DNA Calc.",
                        active.unwrap_or_default(),
                    )}
                </div>
            }
            .into_any(),
        }
    };
    let registry_for_keys = registry.clone();
    let on_shortcut = move |ev: leptos::ev::KeyboardEvent| {
        use wasm_bindgen::JsCast;
        if ev.is_composing() || ev.key_code() == 229 || assist.composing.get_untracked()
            || ev.default_prevented() || controller.editing.get_untracked().is_some()
            || controller.shortcuts.with_untracked(Vec::is_empty)
        {
            return;
        }
        let text_input = ev.target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|element| {
                element.closest("input, textarea, select, [contenteditable=true]")
                    .ok().flatten().is_some()
            });
        if text_input {
            return;
        }
        let chord = dna_calc_model::selection::KeyChord::new(
            ev.key(), ev.shift_key(), ev.ctrl_key() || ev.meta_key(), ev.alt_key(),
        );
        if let Some(key) = chord.excel_shortcut(ev.code() == "NumpadEnter")
            && key != "{F12}"
            && controller.shortcuts.with_untracked(|keys| keys.contains(&key))
        {
            ev.prevent_default();
            ev.stop_propagation();
            controller.after_input(move || {
                controller.send_command(wire::Request::PressShortcut { key }, None, move |reply, _| {
                    if let Err(message) = reply {
                        controller.say(message, true);
                    }
                });
            });
        }
    };
    let on_app_key = move |ev: leptos::ev::KeyboardEvent| {
        if ev.is_composing() || ev.key_code() == 229 || assist.composing.get_untracked() {
            return;
        }
        if ev.default_prevented() {
            return;
        }
        let chord = dna_calc_model::selection::KeyChord::new(
            ev.key(),
            ev.shift_key(),
            ev.ctrl_key() || ev.meta_key(),
            ev.alt_key(),
        );
        if chord.key == "F12" && !chord.ctrl && !chord.shift && !chord.alt {
            ev.prevent_default();
            controller.after_input(move || {
                controller.send_command(wire::Request::PressF12, None, move |reply, _| {
                    match reply {
                        Ok(wire::Reply::F12Handled(false)) => {
                            controller.prepare_save_as(move || save_as_open.set(true));
                        }
                        Err(message) => controller.say(message, true),
                        _ => {}
                    }
                });
            });
            return;
        }
        if chord.ctrl && !chord.shift && !chord.alt && chord.key.eq_ignore_ascii_case("s") {
            ev.prevent_default();
            save(true);
            return;
        }
        if let Some(id) = dna_calc_model::resolve_shell_key(&chord) {
            use wasm_bindgen::JsCast;
            let native_text = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|element| {
                    matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA")
                        || element
                            .closest("[contenteditable=true]")
                            .ok()
                            .flatten()
                            .is_some()
                });
            if !native_text
                || !matches!(
                    id,
                    dna_calc_model::CommandId::Undo
                        | dna_calc_model::CommandId::Redo
                        | dna_calc_model::CommandId::FlashFill
                        | dna_calc_model::CommandId::PasteSpecial
                )
            {
                ev.prevent_default();
                if let Some(command) = dna_calc_model::Command::simple(id) {
                    controller.command(command);
                }
                return;
            }
        }
        let ctrl = ev.ctrl_key() || ev.meta_key();
        if ev.key() == "F6" && !ctrl && !ev.alt_key() {
            ev.prevent_default();
            let selectors = [
                "[data-dnacalc=new]",
                "[data-onecalc=formula]",
                "#dc-workspace",
                "[data-dnacalc=sheet-tab][aria-selected=true]",
            ];
            let active = document().active_element();
            let regions = [".dc-mast", selectors[1], ".dc-main", selectors[3]];
            let index = regions
                .iter()
                .position(|selector| {
                    document()
                        .query_selector(selector)
                        .ok()
                        .flatten()
                        .is_some_and(|element| {
                            active.as_ref().is_some_and(|active| {
                                element == *active || element.contains(Some(active))
                            })
                        })
                })
                .unwrap_or(2);
            let next = if ev.shift_key() {
                (index + 3) % 4
            } else {
                (index + 1) % 4
            };
            if next == 1 && controller.editing.get_untracked() == Some(EditOrigin::Cell) {
                controller.carry_edit_to_bar();
            }
            use wasm_bindgen::JsCast;
            if let Some(settings) = document()
                .query_selector("[data-dnacalc=settings]")
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into::<web_sys::HtmlDetailsElement>().ok())
            {
                settings.set_open(false);
            }
            if next == 2 {
                controller.focus_active_skin();
            } else {
                focus(selectors[next]);
            }
            return;
        }
        if ev.alt_key()
            && !controller.input_pending()
            && !ctrl
            && let Ok(slot) = ev.key().parse::<u8>()
            && switch_skin(controller, &registry_for_keys, slot).is_some()
        {
            ev.prevent_default();
        }
    };

    let (sheet_controls, request_sheet_rename, request_tab_menu) =
        crate::sheets::controls(controller);
    // Changing sheets can move the tab strip between the two clicks. Keep the browser's
    // native multi-click gesture attached to that tab before a press reaches a new control.
    let tab_click = StoredValue::new(None);
    let tab_gesture = move |ev: leptos::ev::MouseEvent| {
        let kind = ev.type_();
        if (kind == "mousedown" || kind == "click") && ev.detail() != 2 {
            tab_click.set_value(None);
        }
        if ev.detail() != 2
            || ev.button() != 0
            || ev.ctrl_key()
            || ev.meta_key()
            || ev.shift_key()
            || ev.alt_key()
        {
            return;
        }
        let Some((generation, sheet)) = tab_click.get_value() else {
            return;
        };
        if controller.generation.get_untracked() != generation {
            tab_click.set_value(None);
            return;
        }
        ev.prevent_default();
        ev.stop_propagation();
        if kind == "click" {
            request_sheet_rename(sheet);
        } else if kind == "dblclick" {
            tab_click.set_value(None);
        }
    };
    let tab_press = StoredValue::new(None::<(u64, calc_value::SheetId, i32, i32)>);
    let drop_tab = RwSignal::new(None);
    let end_tab_drag = move || {
        tab_press.set_value(None);
        drop_tab.set(None);
    };
    let dragged_sheet = move |ev: &leptos::ev::PointerEvent| {
        let (generation, source, pointer, start_x) = tab_press.get_value()?;
        (generation == controller.generation.get_untracked()
            && pointer == ev.pointer_id()
            && ev.client_x().abs_diff(start_x) >= 5)
            .then_some((generation, source))
    };
    let tabs = move || {
        let current = controller.sheet.get();
        controller
            .sheets()
            .into_iter()
            .map(|tab| {
                let selected = Some(tab.id) == current;
                let id = tab.id;
                let name = tab.name.clone();
                view! {
                    <button
                        type="button"
                        role="tab"
                        aria-controls="dc-workspace"
                        tabindex=if selected { "0" } else { "-1" }
                        data-dnacalc="sheet-tab"
                        data-sheet-tab-id=format!("{}:{}", id.slot(), id.generation())
                        title=name.clone()
                        data-sheet=name
                        aria-selected=if selected { "true" } else { "false" }
                        aria-haspopup="menu"
                        class:dc-tab-drop=move || drop_tab.get() == Some(id)
                        on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                            if ev.is_primary() && ev.pointer_type() == "mouse" && ev.button() == 0 {
                                end_tab_drag();
                                if controller.editing.get_untracked().is_none()
                                    && !ev.ctrl_key() && !ev.shift_key() && !ev.meta_key() && !ev.alt_key()
                                {
                                    tab_press.set_value(Some((
                                        controller.generation.get_untracked(),
                                        id,
                                        ev.pointer_id(),
                                        ev.client_x(),
                                    )));
                                }
                            }
                        }
                        on:pointermove=move |ev: leptos::ev::PointerEvent| {
                            if ev.buttons() & 1 != 0
                                && dragged_sheet(&ev).is_some_and(|(_, source)| source != id)
                            {
                                drop_tab.set(Some(id));
                            }
                        }
                        on:pointerleave=move |_| {
                            if drop_tab.get_untracked() == Some(id) {
                                drop_tab.set(None);
                            }
                        }
                        on:pointerup=move |ev: leptos::ev::PointerEvent| {
                            if ev.button() != 0 {
                                return;
                            }
                            let drag = dragged_sheet(&ev);
                            end_tab_drag();
                            let Some((generation, source)) = drag else {
                                return;
                            };
                            if source != id {
                                tab_click.set_value(None);
                                controller.after_input(move || {
                                    if generation != controller.generation.get_untracked() {
                                        return;
                                    }
                                    let position = controller.summary.with_untracked(|summary| {
                                        let visible = |sheet| summary.sheets.iter().any(|(key, _)| key.id() == sheet);
                                        if !visible(source) || !visible(id) {
                                            return None;
                                        }
                                        summary.sheet_order.iter().position(|key| key.id() == id)
                                    });
                                    if let Some(position) = position {
                                        controller.sheet_command(
                                            Some(source),
                                            wire::SheetChange::Move { position: position as u32 + 1 },
                                            |_| {},
                                        );
                                    }
                                });
                            }
                        }
                        on:contextmenu=move |ev: leptos::ev::MouseEvent| {
                            if !ev.shift_key() {
                                ev.prevent_default();
                                request_tab_menu(id, ev.client_x(), ev.client_y());
                            }
                        }
                        on:click=move |ev| {
                            if ev.detail() == 1 && ev.button() == 0 && !ev.ctrl_key()
                                && !ev.meta_key() && !ev.shift_key() && !ev.alt_key()
                            {
                                tab_click
                                    .set_value(Some((controller.generation.get_untracked(), id)));
                            }
                            controller.show_sheet(id);
                        }
                        on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                            if ev.key() == "ContextMenu" || (ev.key() == "F10" && ev.shift_key()) {
                                use wasm_bindgen::JsCast;
                                ev.prevent_default();
                                if let Some(tab) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                    let bounds = tab.get_bounding_client_rect();
                                    request_tab_menu(id, bounds.left() as i32, bounds.top() as i32);
                                }
                                return;
                            }
                            let tabs = controller.sheets();
                            let index = tabs.iter().position(|tab| tab.id == id).unwrap_or(0);
                            let next = match ev.key().as_str() {
                                "ArrowLeft" => Some((index + tabs.len() - 1) % tabs.len()),
                                "ArrowRight" => Some((index + 1) % tabs.len()),
                                "Home" => Some(0),
                                "End" => Some(tabs.len() - 1),
                                _ => None,
                            };
                            if let Some(next) = next {
                                ev.prevent_default();
                                controller.show_sheet(tabs[next].id);
                                set_timeout(
                                    move || focus("[data-dnacalc=sheet-tab][aria-selected=true]"),
                                    std::time::Duration::from_millis(20),
                                );
                            }
                        }
                    >
                        {tab.name}
                    </button>
                }
            })
            .collect_view()
    };

    Effect::new(move |_| {
        controller.sheet.track();
        controller.summary.track();
        #[cfg(target_arch = "wasm32")]
        set_timeout(
            move || {
                let Ok(Some(tab)) =
                    document().query_selector("[data-dnacalc=sheet-tab][aria-selected=true]")
                else {
                    return;
                };
                let Some(nav) = tab.parent_element() else {
                    return;
                };
                let bounds = nav.get_bounding_client_rect();
                let cell = tab.get_bounding_client_rect();
                let shift = if cell.left() < bounds.left() {
                    cell.left() - bounds.left()
                } else if cell.right() > bounds.right() {
                    cell.right() - bounds.right()
                } else {
                    0.0
                };
                if shift != 0.0 {
                    nav.set_scroll_left(nav.scroll_left() + (shift.ceil() as i32));
                }
            },
            std::time::Duration::from_millis(20),
        );
    });

    let document_line = move || {
        controller.summary.with(|summary| {
            format!(
                "{}{}",
                summary.name,
                if summary.changed { " (changed)" } else { "" }
            )
        })
    };
    let provenance = move || {
        let Some(at) = controller.active_key() else {
            return String::new();
        };
        let cell = controller.active_cell();
        controller.summary.track();
        let label = controller.cell_label(at);
        match cell {
            Some(cell) => format!(
                "{label}: {}",
                if cell.provenance == cells::Provenance::Calculated {
                    "calculated by DNA Calc's engine"
                } else {
                    &cell.why
                }
            ),
            None => format!("{label}: empty"),
        }
    };
    let mode_value = move || {
        if controller.manual() {
            "manual"
        } else {
            "automatic"
        }
    };

    let (addin_menu, addin_ribbon, addin_worksheet_commands, addin_file_commands) =
        crate::addins::controls(controller);
    view! {
        <div
            class="dc-app"
            data-dnacalc="app"
            data-mouse-pointer=move || match controller.mouse_pointer.get() {
                1 => Some("arrow"),
                2 => Some("wait"),
                3 => Some("text"),
                _ => None,
            }
            inert=move || controller.replacing.get().then_some("")
            on:keydown:capture=on_shortcut
            on:keydown=on_app_key
            on:mousedown:capture=tab_gesture
            on:click:capture=tab_gesture
            on:dblclick:capture=tab_gesture
        >
            <header class="dc-mast">
                <strong>"DNA Calc"</strong>
                <span
                    class="dc-doc"
                    data-dnacalc="document"
                    data-unsaved=move || controller.summary.with(|s| s.unsaved.to_string())
                    data-template=move || controller.summary.with(|s| s.template.to_string())
                    data-changed=move || controller.summary.with(|s| s.changed.to_string())
                    title=document_line
                    aria-label=document_line
                    tabindex="0"
                >
                    {document_line}
                </span>
                <button
                    type="button"
                    data-dnacalc="new"
                    disabled=move || assist.readonly.get()
                    on:click=move |_| request_replace.run(Replacement::New)
                >
                    "New"
                </button>
                <button
                    type="button"
                    data-dnacalc="open"
                    disabled=move || assist.readonly.get()
                    on:click=move |_| {
                        if native_file_picker() {
                            request_replace.run(Replacement::OpenNative);
                        } else if let Some(input) = file_input.get() {
                            input.click();
                        }
                    }
                >
                    "Open"
                </button>
                <input
                    node_ref=file_input
                    type="file"
                    data-dnacalc="open-file"
                    accept=".xlsx,.xlsm,.xlsb,.xltx,.xltm,.xls,.xla,.xlt"
                    hidden=true
                    on:change=move |ev| {
                        use wasm_bindgen::JsCast;
                        if let Some(input) = ev
                            .target()
                            .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
                        {
                            open_chosen(
                                controller,
                                input,
                                move |name, bytes| {
                                    request_replace.run(Replacement::Open(name, bytes))
                                },
                            );
                        }
                    }
                />
                <button
                    type="button"
                    data-dnacalc="save"
                    disabled=move || assist.readonly.get()
                    on:click=move |_| save(false)
                >
                    "Save"
                </button>
                {crate::files::controls(controller, request_replace, save_as_open, addin_file_commands)}
                {addin_menu}
                {crate::macros::controls(controller)}
                <button
                    type="button"
                    data-dnacalc="undo"
                    disabled=move || {
                        controller.command_availability(dna_calc_model::CommandId::Undo).is_err()
                    }
                    title=move || format!("{} (Ctrl+Z)", controller.undo_label())
                    on:click=move |_| controller.undo()
                >
                    {move || controller.undo_label()}
                </button>
                <button
                    type="button"
                    data-dnacalc="redo"
                    disabled=move || {
                        controller.command_availability(dna_calc_model::CommandId::Redo).is_err()
                    }
                    title="Redo (Ctrl+Y)"
                    on:click=move |_| controller.redo()
                >
                    "Redo"
                </button>
                <button
                    type="button"
                    data-dnacalc="calculate"
                    title="Calculate now (F9)"
                    on:click=move |_| controller.recalculate()
                >
                    "Calculate"
                </button>
                <button
                    type="button"
                    data-dnacalc="name-manager"
                    disabled=move || {
                        controller
                            .command_availability(dna_calc_model::CommandId::NameManager)
                            .is_err()
                    }
                    on:click=move |_| controller.command(dna_calc_model::Command::NameManager)
                >
                    "Name Manager…"
                </button>
                <button
                    type="button"
                    data-dnacalc="format-cells"
                    disabled=move || {
                        controller
                            .command_availability(dna_calc_model::CommandId::FormatCells)
                            .is_err()
                    }
                    on:click=move |_| controller.command(dna_calc_model::Command::FormatCells)
                >
                    "Format Cells…"
                </button>
                <button
                    type="button"
                    data-dnacalc="find-tools"
                    disabled=move || {
                        controller.command_availability(dna_calc_model::CommandId::Find).is_err()
                    }
                    on:click=move |_| controller.command(dna_calc_model::Command::Find)
                >
                    "Find…"
                </button>
                <button
                    type="button"
                    data-dnacalc="review-tools"
                    disabled=move || {
                        controller.assist.readonly.get() || controller.editing.get().is_some()
                    }
                    on:click=move |_| controller.review_open.set(true)
                >
                    "Rules & review"
                </button>
                <select
                    data-dnacalc="calc-mode"
                    aria-label="Calculation mode"
                    prop:value=mode_value
                    on:change=move |ev| {
                        controller.set_calc_mode(event_target_value(&ev) == "manual")
                    }
                >
                    <option value="automatic">"Automatic"</option>
                    <option value="manual">"Manual"</option>
                </select>
                <details
                    class="dc-settings"
                    data-dnacalc="settings"
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            use wasm_bindgen::JsCast;
                            if let Some(settings) = document()
                                .query_selector("[data-dnacalc=settings]")
                                .ok()
                                .flatten()
                                .and_then(|e| e.dyn_into::<web_sys::HtmlDetailsElement>().ok())
                            {
                                settings.set_open(false);
                            }
                            focus("[data-dnacalc=settings-toggle]");
                        }
                    }
                >
                    <summary data-dnacalc="settings-toggle">"Settings & diagnostics"</summary>
                    <div class="dc-settings-body">
                        <h2>"Display and calculation"</h2>
                        <button
                            type="button"
                            data-dnacalc="focus-cell-toggle"
                            aria-pressed=move || controller.focus_cell.get().to_string()
                            on:click=move |_| controller.ask(
                                wire::Request::SetFocusCell { enabled: !controller.focus_cell.get_untracked() },
                                |_| {},
                            )
                        >
                            "Focus Cell"
                        </button>
                        <label class="dc-setting-label">
                            "Theme"
                            <select
                                class="dc-theme"
                                data-dnacalc="theme"
                                aria-label="Theme"
                                on:change=move |ev| dna_formula_ui::theme::set(
                                    &event_target_value(&ev),
                                )
                                prop:value=dna_formula_ui::theme::current()
                            >
                                {dna_formula_ui::theme::CHOICES
                                    .iter()
                                    .map(|(id, label)| {
                                        view! { <option value=*id>{*label}</option> }
                                    })
                                    .collect_view()}
                            </select>
                        </label>
                        <label class="dc-iterate" title="Calculate circular references iteratively">
                            <input
                                type="checkbox"
                                data-dnacalc="iterate"
                                prop:checked=move || controller.iteration().0
                                on:change=move |ev| {
                                    let (_, count, change) = controller.iteration();
                                    controller
                                        .set_iteration(event_target_checked(&ev), count, change)
                                }
                            />
                            "Iterate"
                        </label>
                        <label class="dc-setting-label">
                            "Maximum iterations"
                            <input
                                type="number"
                                class="dc-iterations"
                                data-dnacalc="max-iterations"
                                aria-label="Maximum iterations"
                                title="Maximum iterations"
                                min="1"
                                max="32767"
                                prop:value=move || controller.iteration().1.to_string()
                                on:change=move |ev| {
                                    let (on, _, change) = controller.iteration();
                                    if let Ok(count) = event_target_value(&ev).trim().parse::<u32>()
                                        && (1..=32767).contains(&count)
                                    {
                                        controller.set_iteration(on, count, change)
                                    }
                                }
                            />
                        </label>
                        <label class="dc-setting-label">
                            "Maximum change"
                            <input
                                type="text"
                                class="dc-max-change"
                                data-dnacalc="max-change"
                                aria-label="Maximum change"
                                title="Maximum change"
                                prop:value=move || controller.iteration().2.to_string()
                                on:change=move |ev| {
                                    let (on, count, _) = controller.iteration();
                                    if let Ok(change) = event_target_value(&ev)
                                        .trim()
                                        .parse::<f64>() && change.is_finite() && change >= 0.0
                                    {
                                        controller.set_iteration(on, count, change)
                                    }
                                }
                            />
                        </label>
                        <p>
                            "Calculation mode applies to this session. Downloads retain the opened file's calculation-mode declaration."
                        </p>
                        <h2>"Diagnostics"</h2>
                        <p>
                            {move || {
                                controller.active_cell().map(|cell| cell.why).unwrap_or_default()
                            }}
                        </p>
                        <p
                            data-dnacalc="status"
                            data-refused=move || controller.status.get().refused.to_string()
                        >
                            {move || controller.status.get().text}
                        </p>
                        <p>
                            {move || {
                                format!(
                                    "Authored revision {}. Open: {:?} ms; last operation: {:?} ms. Page wasm memory: {:?} bytes.",
                                    controller.summary.get().revision,
                                    controller.timings.get().open_ms,
                                    controller.timings.get().last_intent_ms,
                                    crate::controller::memory_bytes(),
                                )
                            }}
                        </p>
                        <p>
                            "Keyboard: F6 and Shift+F6 move between commands, formula bar, workspace "
                            "and sheets. F2 edits the active cell; Escape cancels a draft."
                        </p>
                    </div>
                </details>
                <span class="dc-circular" data-dnacalc="circular">
                    {move || controller.circular_warning().unwrap_or_default()}
                </span>
                <nav class="dc-skins" aria-label="Skins">
                    {skin_buttons}
                </nav>
            </header>
            {addin_ribbon}
            // Excel's "Macros are disabled" bar (dc-0f1k.22): an opened workbook's VBA project is
            // held, not run, until the person enables macros; a blocked file says why.
            <div
                class="dc-macro-bar"
                role="status"
                data-dnacalc="macro-bar"
                hidden=move || controller.macro_bar().is_none()
            >
                <span data-dnacalc="macro-status">
                    {move || controller.macro_bar().map(|bar| bar.text).unwrap_or_default()}
                </span>
                <button
                    type="button"
                    data-dnacalc="enable-macros"
                    hidden=move || {
                        controller.macro_bar().and_then(|bar| bar.button)
                            != Some(crate::controller::MacroButton::Enable)
                    }
                    on:click=move |_| controller.enable_macros(crate::controller::MacroButton::Enable)
                >
                    "Enable macros"
                </button>
                <button
                    type="button"
                    data-dnacalc="unblock-macros"
                    hidden=move || {
                        controller.macro_bar().and_then(|bar| bar.button)
                            != Some(crate::controller::MacroButton::Unblock)
                    }
                    on:click=move |_| controller.enable_macros(crate::controller::MacroButton::Unblock)
                >
                    "Unblock and enable"
                </button>
                <button
                    type="button"
                    data-dnacalc="enable-content"
                    hidden=move || {
                        controller.macro_bar().and_then(|bar| bar.button)
                            != Some(crate::controller::MacroButton::EnableContent)
                    }
                    on:click=move |_| controller.enable_macros(crate::controller::MacroButton::EnableContent)
                >
                    "Enable content"
                </button>
            </div>
            <div
                class="dc-macro-bar"
                data-dnacalc="portability"
                hidden=move || controller.portability_badge().is_none()
            >
                <details>
                    <summary>{move || controller.portability_badge().map(|badge| {
                        let total = badge.runs + badge.may_stop + badge.cannot_run;
                        match badge.review.as_str() {
                            "unavailable" => "VBA portability · report unavailable".to_owned(),
                            "unknown_references" => match badge.unknown_references.len() {
                                1 => "VBA portability · 1 dormant reference".to_owned(),
                                count => format!("VBA portability · {count} dormant references"),
                            },
                            "cannot_run" => "VBA portability · cannot run here".to_owned(),
                            "some_cannot_run" => format!(
                                "VBA portability · some macros cannot run here ({} of {total})",
                                badge.cannot_run
                            ),
                            "may_stop" => "VBA portability · some macros may stop here".to_owned(),
                            "runs_with_emulation" => {
                                "VBA portability · runs here with emulation".to_owned()
                            }
                            "runs" => "VBA portability · runs here".to_owned(),
                            _ => "VBA portability · partial report".to_owned(),
                        }
                    })}</summary>
                    <div>{move || controller.portability_badge().map(|badge| {
                        let references = badge.unknown_references.into_iter().map(|reference| {
                            let name = match reference.guid {
                                Some(guid) => format!("{} ({guid})", reference.name),
                                None => reference.name,
                            };
                            view! { <li>{name}</li> }
                        }).collect_view();
                        view! {
                            <span>{format!("Host {}", badge.host)}</span>
                            <span>{badge.error}</span>
                            <ul data-dnacalc="dormant-references">{references}</ul>
                        }
                    })}</div>
                </details>
            </div>
            <div class="dc-bar">
                <input
                    class="dc-namebox"
                    data-dnacalc="name-box"
                    aria-label="Name box"
                    node_ref=name_box_field
                    on:pointerdown=move |_| name_box_epoch.update_value(|n| *n += 1)
                    on:beforeinput=move |_| name_box_epoch.update_value(|n| *n += 1)
                    on:compositionstart=move |_| name_box_epoch.update_value(|n| *n += 1)
                    on:focus=move |_| name_box_epoch.update_value(|n| *n += 1)
                    on:blur=move |_| {
                        name_box_epoch.update_value(|n| *n += 1);
                        let (row, col) = controller.active.get_untracked();
                        name_box.set(cells::address(row, col));
                    }
                    prop:value=move || name_box.get()
                    on:input=move |ev| {
                        name_box_epoch.update_value(|n| *n += 1);
                        name_box.set(event_target_value(&ev));
                    }
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        name_box_epoch.update_value(|n| *n += 1);
                        if ev.key() == "Enter" {
                            ev.prevent_default();
                            go_to(name_box.get_untracked());
                        }
                    }
                />
                <div
                    class="dc-fx"
                    data-dnacalc="formula-bar"
                    // Input can arrive without focusin after Firefox's download UI, or
                    // after a commit leaves the same field focused. Capture its target
                    // before FormulaAssist reads the changed DOM value.
                    on:beforeinput=move |_| controller.activate_editor(EditOrigin::Bar, assist)
                    on:input=move |_| controller.edit_changed()
                    on:focusin=move |_| {
                        if !spill_read_only.get_untracked() {
                            controller.activate_editor(EditOrigin::Bar, assist);
                        }
                    }
                >
                    {assist.field_with_read_only(formula_diagnostics, Some(bar_key), 1, "", spill_read_only)}
                    {move || {
                        (controller.editing.get() == Some(EditOrigin::Bar))
                            .then(|| {
                                view! {
                                    {assist.popup()}
                                    {assist.signature()}
                                }
                            })
                    }}
                </div>
            </div>
            <details
                class="dc-result"
                node_ref=result_details
                prop:open=move || result_open.get()
                data-dnacalc="result-details"
                on:toggle=move |_| {
                    if let Some(details) = result_details.get_untracked() {
                        if details.open() != result_open.get_untracked() {
                            result_choice
                                .set_value(
                                    Some((
                                        (
                                            controller.generation.get_untracked(),
                                            controller.active_key_untracked(),
                                            controller.reveal_epoch.get_untracked(),
                                        ),
                                        details.open(),
                                    )),
                                );
                            result_open.set(details.open());
                        }
                    }
                }
            >
                <summary data-dnacalc="result-toggle">
                    <span class="dc-result-state" data-dnacalc="result-state">
                        {move || controller.value_state().label()}
                    </span>
                    <span class="dc-mono">
                        {move || {
                            controller
                                .active_key()
                                .map(|at| controller.cell_label(at))
                                .unwrap_or_default()
                        }}
                    </span>
                    <span
                        class="dc-result-value"
                        data-dnacalc="selected-value"
                        data-kind=move || {
                            controller.active_cell().map(|cell| cell.kind).unwrap_or_default()
                        }
                    >
                        {move || controller.active_cell().map(|cell| cell.text).unwrap_or_default()}
                    </span>
                    {move || spill_child.get().map(|anchor| view! {
                        <span class="dc-spill-child" data-dnacalc="spill-child">
                            {wire::spill_child_message(anchor)}
                        </span>
                    })}
                    // A number its shown text rounds: its exact value beside it (dc-0f1k.23).
                    <span
                        class="dc-result-exact dc-mono"
                        data-dnacalc="exact-value"
                        hidden=move || controller.active_cell().and_then(|cell| cell.exact).is_none()
                    >
                        {move || {
                            controller
                                .active_cell()
                                .and_then(|cell| cell.exact)
                                .map(|exact| format!("exactly {exact}"))
                                .unwrap_or_default()
                        }}
                    </span>
                </summary>
                <div class="dc-result-body">
                    <p role="status" data-dnacalc="array-detail-failure">
                        {move || array_failure.get()}
                    </p>
                    {move || {
                        array_detail
                            .get()
                            .filter(|d| d.anchor.is_some() || !d.blockers.is_empty())
                            .map(|detail| {
                                view! {
                                    <div data-dnacalc="array-detail">
                                        <p data-dnacalc="array-detail-summary">{detail.summary}</p>
                                        {detail
                                            .anchor
                                            .and_then(|key| key.cell())
                                            .filter(|owner| {
                                                Some(*owner) != controller.active_key_untracked()
                                            })
                                            .map(|owner| {
                                                view! {
                                                    <button
                                                        type="button"
                                                        data-dnacalc="array-owner"
                                                        on:click=move |_| controller.reveal(cell_target(owner), SkinId::Grid)
                                                    >
                                                        "Open array anchor"
                                                    </button>
                                                }
                                            })}
                                        {detail
                                            .blockers
                                            .into_iter()
                                            .filter_map(|area| area.area())
                                            .map(|area| {
                                                let label = if area.cell_count() == 1 {
                                                    controller.cell_label(area.first())
                                                } else {
                                                    format!(
                                                        "{}:{}",
                                                        controller.cell_label(area.first()),
                                                        cells::address(area.last().row(), area.last().column()),
                                                    )
                                                };
                                                view! {
                                                    <button
                                                        type="button"
                                                        data-dnacalc="array-blocker"
                                                        on:click=move |_| {
                                                            controller.reveal(cell_target(area.first()), SkinId::Grid)
                                                        }
                                                    >
                                                        {format!("Open blocker {label}")}
                                                    </button>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                }
                            })
                    }}
                    <p data-dnacalc="state-explanation">
                        {move || controller.value_state().explanation()}
                    </p>
                    <p data-dnacalc="cell-provenance">{provenance}</p>
                    {move || {
                        controller
                            .active_cell()
                            .and_then(|cell| cell.error_meaning)
                            .map(|meaning| view! { <p data-dnacalc="error-meaning">{meaning}</p> })
                    }}
                    {move || {
                        controller
                            .active_cell()
                            .and_then(|cell| cell.owner)
                            .map(|owner| {
                                view! {
                                    <p data-dnacalc="refusal-owner">
                                        {format!("Work package: {owner}")}
                                    </p>
                                }
                            })
                    }}
                    {move || {
                        controller
                            .active_cell()
                            .filter(|cell| {
                                cell.provenance == cells::Provenance::Refused
                                    || cell.kind == "error"
                            })
                            .map(|_| {
                                view! {
                                    <button
                                        type="button"
                                        data-dnacalc="recover-edit"
                                        on:click=move |_| {
                                            controller.begin_edit(EditOrigin::Bar, None);
                                            controller.carry_edit_to_bar();
                                        }
                                    >
                                        "Edit formula or input"
                                    </button>
                                }
                            })
                    }}
                    {move || {
                        controller
                            .active_cell()
                            .filter(|cell| {
                                matches!(
                                    cell.provenance,
                                    cells::Provenance::Stale | cells::Provenance::FileCache
                                )
                            })
                            .map(|_| {
                                view! {
                                    <button
                                        type="button"
                                        data-dnacalc="recover-calculate"
                                        on:click=move |_| controller.recalculate()
                                    >
                                        "Calculate now"
                                    </button>
                                }
                            })
                    }}
                </div>
            </details>
            <span
                class="dc-sr-only"
                role="status"
                aria-live=move || if grid_speech.get() { "off" } else { "polite" }
                aria-atomic="true"
                data-dnacalc="result-announcement"
            >
                {move || {
                    format!(
                        "{}. {}. {}",
                        controller
                            .active_key()
                            .map(|at| controller.cell_label(at))
                            .unwrap_or_default(),
                        controller.value_state().label(),
                        controller
                            .active_cell()
                            .map(|cell| format!("{} {}", cell.text, cell.why))
                            .unwrap_or_default(),
                    )
                }}
            </span>
            {move || {
                controller
                    .editing
                    .get()
                    .map(|_| {
                        view! {
                            <div class="dc-edit-tools" data-dnacalc="edit-session">
                                <span>
                                    {move || format!("Editing {}", controller.edit_label())}
                                </span>
                                <span data-dnacalc="edit-mode">
                                    {move || {
                                        if controller.point_mode.get() {
                                            "Point · F2 to edit text"
                                        } else {
                                            "Edit · F2 to point to references"
                                        }
                                    }}
                                </span>
                                <button
                                    type="button"
                                    data-dnacalc="commit-edit"
                                    disabled=move || assist.readonly.get()
                                    on:click=move |_| {
                                        controller
                                            .finish_edit(crate::grid::selection::NavAction::CommitDown)
                                    }
                                >
                                    "Enter"
                                </button>
                                <button
                                    type="button"
                                    data-dnacalc="cancel-edit"
                                    disabled=move || assist.readonly.get()
                                    on:click=move |_| {
                                        controller.cancel_edit();
                                        controller.focus_active_skin();
                                    }
                                >
                                    "Cancel"
                                </button>
                                <p role="status" data-onecalc="part-status">
                                    {move || assist.part_status().get()}
                                </p>
                                {trace_panel
                                    .view(
                                        assist,
                                        move || {
                                            format!(
                                                "{}\u{1}{}",
                                                assist.text.get(),
                                                controller.revision.get(),
                                            )
                                        },
                                        move |done| controller.trace_formula(done),
                                    )}
                            </div>
                        }
                    })
            }}
            {crate::printing::toolbar(controller)}
            <main id="dc-workspace" class="dc-main" tabindex="-1" aria-label="Workbook workspace">
                {skin_view}
            </main>
            {crate::commands::summary(controller)}
            <div class="dc-sheet-strip">
                <nav
                    class="dc-tabs"
                    role="tablist"
                    aria-label="Worksheets"
                    data-dnacalc="sheet-tabs"
                    on:pointerleave=move |_| end_tab_drag()
                    on:pointercancel=move |_| end_tab_drag()
                >
                    {tabs}
                </nav>
                {sheet_controls}
            </div>
            <footer class="dc-status">
                // The macro security level, always visible and changeable here (dc-15dk); a level
                // pinned by --trust-macros or DNACALC_TRUST_ALL_MACROS says so and cannot change.
                <label class="dc-macro-level" data-dnacalc="macro-security-label">
                    {move || {
                        let policy = controller.macro_policy();
                        if policy.pinned().is_some() {
                            policy.summary()
                        } else {
                            "Macro security: ".to_owned()
                        }
                    }}
                    <select
                        data-dnacalc="macro-security"
                        aria-label="Macro security level"
                        hidden=move || controller.macro_policy().pinned().is_some()
                        prop:value=move || controller.macro_policy().level().key()
                        on:change=move |ev| {
                            if let Some(level) =
                                crate::controller::MacroSecurity::parse(&event_target_value(&ev))
                            {
                                controller.set_macro_security(level);
                            }
                        }
                    >
                        <option value="off">"Off"</option>
                        <option value="guarded">"Guarded"</option>
                        <option value="unguarded">"Unguarded"</option>
                    </select>
                </label>
                // Debug VBA (dc-21icn): the desktop app hosts the VBA debugger for a workbook whose
                // macros run; an IDE attaches to the app's process.
                <label
                    class="dc-vba-debugging"
                    data-dnacalc="vba-debugging-label"
                    hidden=move || !native_file_picker() || !controller.vba_debugging().0
                >
                    <input
                        type="checkbox"
                        data-dnacalc="vba-debugging"
                        prop:checked=move || controller.vba_debugging().1
                        on:change=move |ev| {
                            // The box shows the state the app reports: it changes when the
                            // summary that follows says so, not when the switch is refused.
                            let on = event_target_checked(&ev);
                            event_target::<web_sys::HtmlInputElement>(&ev)
                                .set_checked(controller.vba_debugging().1);
                            controller.set_vba_debugging(on);
                        }
                    />
                    "Debug VBA"
                </label>
                <span
                    data-dnacalc="worker-status"
                    role="status"
                    aria-live="polite"
                    aria-atomic="true"
                >
                    {move || {
                        let health = controller.transport.get();
                        if health.pending > 0 {
                            format!("Pending · {} workbook requests", health.pending)
                        } else {
                            health.state
                        }
                    }}
                </span>
                <span
                    data-dnacalc="feedback"
                    role="status"
                    aria-live="polite"
                    data-refused=move || controller.status.get().refused.to_string()
                >
                    {move || {
                        let status = controller.status.get();
                        let message = if status.refused {
                            status.text
                        } else {
                            status
                                .text
                                .split(" in ")
                                .next()
                                .unwrap_or("")
                                .split(": ")
                                .next()
                                .unwrap_or("")
                                .to_owned()
                        };
                        format!("Last action: {message}")
                    }}
                </span>
                {move || {
                    controller
                        .download_unconfirmed
                        .get()
                        .then(|| {
                            view! {
                                <span data-dnacalc="download-warning">
                                    "Download unconfirmed · check your files"
                                </span>
                            }
                        })
                }}
            </footer>
            {crate::review::controls(controller)}
            {crate::commands::controls(controller, addin_worksheet_commands)}
            {crate::format::controls(controller)}
            {crate::page_setup::controls(controller)}
            {crate::printing::controls(controller)}
            {crate::names::controls(controller)}
            {crate::format::diagnostic(controller)}
            {crate::macros::message_box(controller)}
            {crate::macros::input_box(controller)}
            {crate::printing::vba_print_dialog(controller)}
            <dialog
                class="dc-replace"
                node_ref=replace_dialog
                data-dnacalc="replace-dialog"
                aria-labelledby="dc-replace-title"
                aria-describedby="dc-replace-description"
                on:cancel=move |ev: leptos::ev::Event| {
                    ev.prevent_default();
                    keep_working();
                }
            >
                <h2 id="dc-replace-title">"Keep your current work?"</h2>
                <p id="dc-replace-description">
                    "This workbook has changes, an edited draft, or a download whose storage is unconfirmed. "
                    "Keep working to download it first, or discard it to continue."
                </p>
                <div class="dc-dialog-actions">
                    <button
                        type="button"
                        autofocus=true
                        data-dnacalc="keep-working"
                        on:click=move |_| keep_working()
                    >
                        "Keep working"
                    </button>
                    <button
                        type="button"
                        data-dnacalc="discard-work"
                        on:click=move |_| {
                            if let Some(next) = replacement.get_untracked() {
                                replacement.set(None);
                                replace(next);
                            }
                        }
                    >
                        "Discard and continue"
                    </button>
                </div>
            </dialog>
        </div>
    }.into_any()
}

/// The application, mounted in `parent` for the life of the page.
pub fn mount(parent: web_sys::HtmlElement) {
    std::mem::forget(leptos::mount::mount_to(parent, app));
}
