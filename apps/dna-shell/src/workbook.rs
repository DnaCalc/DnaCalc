//! The level-one frame: chrome over the one session.
//!
//! The shell holds no workbook state. The session has the selection, the draft, the seam, the
//! watches, the commands and the keys; a view has its own body. The shell draws the Mast, Deck,
//! Bridge, Stage, Sheet Tabs and Strip from the session, registers the commands that belong to
//! no view, and hands every key press to the session's keymap.

use calc_skin::grid::{Key, Sheet};
use calc_skin::query::{self, Census};
use calc_skin::{ModelProperty, ModelPropertyDiff, Operation, Origin, Selection, SheetSummary, SourceRef, ViewId, address};
use dna_kit::commands::{CommandId, CommandSpec, Layer, When};
use dna_kit::{
    DockSide, Fit, Focus, InputMode, Invocation, KeyInput, Live, Located, Registry, Seam, Session, View, Watch,
};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};
use std::rc::Rc;

mod macros;
mod proposals;
mod sheet_rename;
mod sheet_tab_menu;
mod status_bar;
mod studio;
mod system_clipboard;
mod view_requests;
use proposals::Proposals;
use studio::Studio;

/// The digit of each view's switching chord (decision D12). App has only the Alt+Shift alias:
/// Excel uses Ctrl+Alt+5.
const VIEW_DIGITS: [(&str, &str, bool); 5] = [
    ("classic", "1", true),
    ("inspector", "2", true),
    ("notebook", "3", true),
    ("map", "4", true),
    ("app", "5", false),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidePane {
    Details,
    Help,
}

const TOGGLE_FORMULA_BAR: &str = "shell.toggle-formula-bar";

#[derive(Clone, Copy)]
struct FormulaBarSize {
    expanded: bool,
    pixels: i32,
}

impl Default for FormulaBarSize {
    fn default() -> Self {
        Self { expanded: false, pixels: 96 }
    }
}

/// What the chrome itself keeps: which of its own parts are open.
#[derive(Clone, Copy)]
pub struct Chrome {
    views: StoredValue<Vec<Rc<dyn View>>, LocalStorage>,
    search: RwSignal<bool>,
    side_pane: RwSignal<Option<SidePane>>,
    deck_folded: RwSignal<bool>,
    formula_bar_size: RwSignal<FormulaBarSize>,
    studio: Studio,
    proposals: Proposals,
    macros: macros::MacroCard,
    history: Watch<query::History>,
    tips: NodeRef<leptos::html::Div>,
}

fn a1(at: Key) -> String {
    format!("{}{}", address::column_letters(at.3), at.2)
}

fn workbook_address(session: Session, at: Key) -> String {
    session.summary()
        .and_then(|summary| {
            summary.sheets.into_iter().find(|sheet| sheet.sheet == Sheet(at.0, at.1))
        })
        .map_or_else(
            || a1(at),
            |sheet| format!("{}!{}", address::quoted_sheet(&sheet.name), a1(at)),
        )
}

fn effect_line(session: Session, effect: calc_skin::ValueEffect) -> impl IntoView {
    let delta = match (&effect.before.value, &effect.after.value) {
        (calc_skin::RawValue::Number { bits: before }, calc_skin::RawValue::Number { bits: after }) => {
            let delta = f64::from_bits(*after) - f64::from_bits(*before);
            delta.is_finite().then(|| format!(" · change {delta:+}"))
        }
        _ => None,
    };
    view! {
        <span class="dna-book-review-write" data-dnacalc="preview-effect">
            "Calculated preview " <strong>{workbook_address(session, effect.at)}</strong>
            <code>{effect.before.value.display()}</code> " → " <code>{effect.after.value.display()}</code>
            {delta}
        </span>
    }
}

fn model_property_text(session: Session, diff: ModelPropertyDiff) -> String {
    match diff {
        ModelPropertyDiff::CellMoved { from, to } => format!(
            "Move {} to {}",
            workbook_address(session, from),
            workbook_address(session, to),
        ),
        ModelPropertyDiff::DefinedName { before, after, .. } => {
            let label = |name: Option<calc_skin::DefinedNameText>| {
                name.map_or_else(|| "—".into(), |entry| format!("{} {}", entry.name, entry.formula))
            };
            format!("Defined name · {} → {}", label(before), label(after))
        }
        ModelPropertyDiff::AddedScenario { scenario, values } => {
            let values = values.into_iter().map(|(at, value)| {
                let value = if value.is_empty() { "Blank".into() } else { value };
                format!("{} = {value}", a1(at))
            }).collect::<Vec<_>>().join(", ");
            format!("Save scenario {} · {values}", scenario.name)
        }
        ModelPropertyDiff::EditedScenario { scenario, change } => match change {
            calc_skin::ScenarioChange::Rename { to } => format!("Rename scenario {} to {to}", scenario.name),
            calc_skin::ScenarioChange::Remove => format!("Delete scenario {}", scenario.name),
        },
        ModelPropertyDiff::WorksheetInserted { name, .. } => format!("Add worksheet {name}"),
        ModelPropertyDiff::WorksheetRenamed { before, after, .. } => format!("Rename worksheet {before} to {after}"),
        ModelPropertyDiff::CellFormat { at, before, after } => {
            let style =
                |id: Option<u32>| id.map_or_else(|| "File format".into(), |id| format!("Format {id}"));
            format!("{} · {} → {}", a1(at), style(before), style(after))
        }
        ModelPropertyDiff::Scope { property, .. } => {
            let label = match property {
                ModelProperty::StyleTable => "Workbook formats",
                ModelProperty::ArrayFormulas => "Array formulas",
                ModelProperty::MergedCells => "Merged cells",
                ModelProperty::ConditionalFormatting => "Conditional formatting",
                ModelProperty::DataValidation => "Data validation",
                ModelProperty::Notes => "Notes",
                ModelProperty::Hyperlinks => "Hyperlinks",
                ModelProperty::RichText => "Rich text",
                ModelProperty::RowVisibility => "Row visibility",
                ModelProperty::RowHeights => "Row heights",
                ModelProperty::Outline => "Outline groups",
                ModelProperty::ColumnVisibility => "Column visibility",
                ModelProperty::ColumnWidths => "Column widths",
                ModelProperty::AutoFilter => "AutoFilter",
                ModelProperty::RowsAndColumns => "Rows and columns",
                ModelProperty::PageSetup => "Page setup",
                ModelProperty::PivotCache => "PivotTable cache",
                ModelProperty::Charts => "Charts",
                ModelProperty::Shapes => "Shapes",
                ModelProperty::Worksheets => "Worksheets",
            };
            format!("{label} changed")
        }
    }
}

fn spec(id: &'static str, label: &'static str, when: &str) -> CommandSpec {
    CommandSpec {
        id: CommandId::new(id),
        label: label.into(),
        enabled: When::parse(when).expect("a built-in condition parses"),
        state: None,
        about: Default::default(),
    }
}

fn visible_tab(session: Session, sheet: &SheetSummary) -> bool {
    sheet.visible && (sheet.worksheet || sheet.chart && session.view().0 == "classic")
}

fn selected_tab(session: Session) -> Option<Sheet> {
    let selection = session.selection()?;
    if let SourceRef::Sheet(sheet) = selection.target {
        return Some(sheet);
    }
    selection.active.map(|at| Sheet(at.0, at.1))
}

// A1 can be the anchor of a merge on a sheet whose geometry is not in the view.
fn select_sheet_start(session: Session, sheet: Sheet) {
    let at = Key(sheet.0, sheet.1, 1, 1);
    if session.view().0 == "classic" {
        session.navigate_cell(at);
    } else {
        session.select_cell(at);
    }
}

fn click_tab(session: Session, entry: &SheetSummary, ctrl: bool, shift: bool) {
    if session.view().0 == "classic" && !session.mode().editing()
        && let Some(selection) = session.selection()
        && let SourceRef::Cells { sheet: active, .. } = selection.target
    {
        if entry.worksheet && (ctrl || shift) {
            let Some(book) = session.summary() else { return };
            let tabs: Vec<_> = book.sheets.iter().filter(|tab| tab.visible && tab.worksheet)
                .map(|tab| tab.sheet).collect();
            let Some(anchor) = tabs.iter().position(|tab| *tab == active) else { return };
            let Some(to) = tabs.iter().position(|tab| *tab == entry.sheet) else { return };
            let mut group = if shift {
                tabs[anchor.min(to)..=anchor.max(to)].to_vec()
            } else {
                tabs.into_iter().filter(|&sheet| {
                    sheet == active || (selection.grouped.contains(&sheet) != (sheet == entry.sheet))
                }).collect()
            };
            if group.len() < 2 {
                group.clear();
            }
            session.group_worksheets(group);
            return;
        }
        if !selection.grouped.is_empty() {
            session.group_worksheets(Vec::new());
            if active == entry.sheet {
                return;
            }
        }
    }
    select_tab(session, entry, shift);
}

fn select_tab(session: Session, entry: &SheetSummary, extend_reference: bool) {
    let sheet = entry.sheet;
    let bar = session.local::<dna_kit::formula_bar::FormulaBar>();
    if let Some(draft) = session.edit() {
        if !entry.worksheet {
            return;
        }
        let origin = Sheet(draft.at.0, draft.at.1);
        let point_sheet = (sheet != origin).then_some(sheet);
        let anchor = bar.point_span().map(|(anchor, _)| anchor)
            .or_else(|| bar.point_sheet()).unwrap_or(origin);
        let span = (extend_reference && anchor != sheet).then_some((anchor, sheet));
        if bar.point_sheet() == point_sheet && bar.point_span() == span {
            return;
        }
        if bar.prepare_sheet_pick() {
            bar.show_point_sheet(point_sheet, span);
            session.start_pointing_from_draft();
            return;
        }
    }
    let active_chart = session.selection().is_some_and(|selection| {
        matches!(selection.target, SourceRef::Sheet(_)) && selection.active.is_none()
    });
    if entry.worksheet && !active_chart {
        select_sheet_start(session, sheet);
    } else if selected_tab(session) != Some(sheet) {
        session.select(Selection {
            seq: 0,
            target: SourceRef::Sheet(sheet),
            active: None,
            grouped: Vec::new(),
            item: None,
        });
    }
}

/// Registers the shell's defaults and then the view commands. Called before [`workbook`] draws.
pub fn install(registry: &Registry, session: Session) -> Chrome {
    let views: Vec<Rc<dyn View>> = registry
        .views()
        .iter()
        .filter_map(|spec| registry.find(&spec.id))
        .collect();
    let chrome = Chrome {
        views: StoredValue::new_local(views.clone()),
        search: RwSignal::new(false),
        side_pane: RwSignal::new(None),
        deck_folded: RwSignal::new(false),
        formula_bar_size: RwSignal::new(FormulaBarSize::default()),
        studio: Studio::new(),
        proposals: Proposals::install(session),
        macros: macros::MacroCard::install(session),
        history: session.watch(query::History),
        tips: NodeRef::new(),
    };
    register(session, chrome, &views);
    session.install(vec![dna_kit::page::clock::command(session)]);
    session.install(dna_kit::workbook_open::commands(session));
    session.install(dna_kit::recovery::commands(session));
    chrome.studio.install(session);
    registry.install_commands(session);
    view_requests::install(registry, session);
    chrome
}

fn register(session: Session, chrome: Chrome, views: &[Rc<dyn View>]) {
    let history = chrome.history;
    let step = move |operation: Operation| {
        let entry = match session.read(history) {
            Live::Ready(history) => match operation {
                Operation::Undo => history.body.undo.into_iter().next().map(|e| ("Undid", e)),
                _ => history.body.redo.into_iter().next().map(|e| ("Redid", e)),
            },
            _ => None,
        };
        let notice = entry.map(|(verb, entry)| format!("{verb} · {}", entry.label));
        session.operate(operation, notice);
    };
    // While a draft is open Ctrl+Z and Ctrl+Y are the editor's, as in Excel.
    session.register(spec("edit.undo", "Undo", "!editing"), move |_| {
        step(Operation::Undo);
        Ok(())
    });
    session.register(spec("edit.redo", "Redo", "!editing"), move |_| {
        step(Operation::Redo);
        Ok(())
    });
    session.register(spec("calc.calculate", "Calculate", ""), move |_| {
        session.operate(
            Operation::Calculate {
                scope: SourceRef::Workbook,
            },
            None,
        );
        Ok(())
    });
    session.register(spec("calc.calculate-sheet", "Calculate active sheet", "!editing"), move |_| {
        let at = session.active().ok_or("Select a worksheet cell.")?;
        session.operate(Operation::Calculate { scope: SourceRef::Sheet(Sheet(at.0, at.1)) }, None);
        Ok(())
    });
    for (id, label, operation) in [
        ("calc.calculate-full", "Calculate all formulas", Operation::CalculateFull),
        ("calc.calculate-rebuild", "Rebuild dependencies and calculate", Operation::CalculateRebuild),
    ] {
        session.register(spec(id, label, "!editing"), move |_| {
            session.operate(operation.clone(), None);
            Ok(())
        });
    }
    session.register(spec("edit.commit", "Enter", "editing"), move |_| {
        session.commit_edit();
        Ok(())
    });
    session.register(spec("edit.apply-review", "Apply the change", ""), move |_| {
        session.apply_review();
        Ok(())
    });
    session.register(spec("edit.cancel", "Cancel", ""), move |_| {
        if session.step_back_key_tips(|| {
            let active = session.view();
            chrome.views.with_value(|views| views.iter().find(|view| view.spec().id == active)
                .is_some_and(|view| view.cancel_interaction(session)))
        }) {
            return Ok(());
        }
        if chrome.search.get_untracked() {
            chrome.search.set(false);
        } else if session.mode().editing() || !matches!(session.seam(), Seam::Idle) {
            session.cancel();
        } else if chrome.proposals.close() {
            return Ok(());
        } else if chrome.macros.close() {
            return Ok(());
        } else if chrome.side_pane.get_untracked() == Some(SidePane::Help) {
            chrome.side_pane.set(None);
        } else if chrome.studio.escape(session) {
            // Escape discards the temporary skin after the editor and search have closed.
        } else if !chrome.views.with_value(|views| views.iter().any(|view| view.cancel_interaction(session))) {
            session.cancel();
        }
        Ok(())
    });
    session.register(
        spec("shell.search", "Search commands and cells", ""),
        move |_| {
            session.dismiss_key_tips();
            chrome.search.update(|open| *open = !*open);
            Ok(())
        },
    );
    session.register(spec("shell.details", "Details", ""), move |_| {
        chrome.side_pane.update(|pane| {
            *pane = (*pane != Some(SidePane::Details)).then_some(SidePane::Details);
        });
        Ok(())
    });
    session.register(spec("shell.help", "Keyboard shortcuts", ""), move |_| {
        session.dismiss_key_tips();
        chrome.side_pane.set(Some(SidePane::Help));
        Ok(())
    });
    session.register(spec("shell.close-help", "Close Help", ""), move |_| {
        if chrome.side_pane.get_untracked() == Some(SidePane::Help) {
            chrome.side_pane.set(None);
        }
        Ok(())
    });
    session.register(spec("shell.toggle-deck", "Toggle Command Deck", "!editing"), move |_| {
        chrome.deck_folded.update(|folded| *folded = !*folded);
        Ok(())
    });
    session.register(spec(TOGGLE_FORMULA_BAR, "Expand or collapse the Formula Bar", ""), move |_| {
        chrome.formula_bar_size.update(|size| size.expanded = !size.expanded);
        Ok(())
    });
    session.bind(Layer::Shell, When::ALWAYS, "Ctrl+Shift+U", CommandId::new(TOGGLE_FORMULA_BAR));
    let ready = When::parse("!editing").expect("a built-in condition parses");
    let editing = When::parse("editing").expect("a built-in condition parses");
    session.bind(Layer::Shell, ready.clone(), "Ctrl+F1", CommandId::new("shell.toggle-deck"));
    for (when, chord, command) in [
        (ready.clone(), "Ctrl+Z", "edit.undo"),
        (ready, "Ctrl+Y", "edit.redo"),
        (When::ALWAYS, "Escape", "edit.cancel"),
        (When::ALWAYS, "Alt+Q", "shell.search"),
    ] {
        session.bind(Layer::Safety, when, chord, CommandId::new(command));
    }
    session.bind(Layer::Shell, When::ALWAYS, "F9", CommandId::new("calc.calculate"));
    for (chord, command) in [
        ("Shift+F9", "calc.calculate-sheet"),
        ("Ctrl+Alt+F9", "calc.calculate-full"),
        ("Ctrl+Alt+Shift+F9", "calc.calculate-rebuild"),
    ] {
        session.bind(Layer::Shell, When::ALWAYS, chord, CommandId::new(command));
    }
    session.bind(Layer::Shell, When::ALWAYS, "F1", CommandId::new("shell.help"));
    let step_sheet = move |forward| {
        let bar = session.local::<dna_kit::formula_bar::FormulaBar>();
        let editing = session.mode().editing();
        if editing && !bar.can_point_on_sheet() {
            return Err("Move the caret to where the formula can accept a worksheet reference.".into());
        }
        let book = session.summary().ok_or("The workbook is unavailable.")?;
        let current = bar.point_sheet().or_else(|| selected_tab(session)).ok_or("Select a sheet.")?;
        let Some(index) = book.sheets.iter().position(|sheet| sheet.sheet == current) else {
            return Ok(());
        };
        let available = |sheet: &&SheetSummary| visible_tab(session, sheet) && (!editing || sheet.worksheet);
        let next = if forward {
            book.sheets[index + 1..].iter().find(available)
        } else {
            book.sheets[..index].iter().rev().find(available)
        };
        if let Some(next) = next {
            select_tab(session, next, false);
        }
        Ok(())
    };
    for (id, pointing, label, forward, chords) in [
        ("sheet.next", "sheet.next-reference", "Next worksheet", true, ["Ctrl+PageDown", "Ctrl+Alt+PageDown"]),
        ("sheet.previous", "sheet.previous-reference", "Previous worksheet", false, ["Ctrl+PageUp", "Ctrl+Alt+PageUp"]),
    ] {
        let ready = "mode:ready";
        let edit = "view:classic && editing";
        session.register(spec(id, label, ready), move |_| step_sheet(forward));
        session.register(spec(pointing, label, edit), move |_| step_sheet(forward));
        for chord in chords {
            session.bind(Layer::Shell, When::parse(ready).unwrap(), chord, CommandId::new(id));
            session.bind(Layer::Editor, When::parse(edit).unwrap(), chord, CommandId::new(pointing));
        }
    }
    session.register(spec(sheet_rename::COMMAND, "Rename Sheet", "view:classic && mode:ready && writable"), move |_| {
        let sheet = selected_tab(session).ok_or("Select a worksheet to rename.")?;
        session.local::<sheet_rename::SheetRename>().open(session, sheet)
    });
    for (id, label, forward, chords) in [
        ("deck.next-tip", "Next key tip", true, ["Tab", "ArrowRight", "ArrowDown"]),
        ("deck.previous-tip", "Previous key tip", false, ["Shift+Tab", "ArrowLeft", "ArrowUp"]),
    ] {
        let when = "mode:key-tips";
        session.register(spec(id, label, when), move |_| {
            let Some(path) = session.key_tip_path() else {
                return Ok(());
            };
            if !move_key_tip_focus(chrome.tips, path, forward) {
                // F10 and Tab can arrive before the newly opened group's buttons are mounted.
                #[cfg(target_arch = "wasm32")]
                {
                    request_animation_frame(move || {
                        if session.key_tip_path() == Some(path) {
                            move_key_tip_focus(chrome.tips, path, forward);
                        }
                    });
                }
            }
            Ok(())
        });
        for chord in chords {
            session.bind(Layer::Component, When::parse(when).unwrap(), chord, CommandId::new(id));
        }
    }
    for view in views {
        let spec = view.spec();
        let ViewId(name) = spec.id;
        if spec.profile != "jupyter" {
            session.bind(
                Layer::Editor,
                editing.clone().and(When::view(&name)),
                "Enter",
                CommandId::new("edit.commit"),
            );
        }
        let command = CommandId::from(format!("view.{name}").as_str());
        let id = ViewId(name.clone());
        session.register(
            CommandSpec {
                id: command.clone(),
                label: format!("Show {}", view.spec().title).into(),
                enabled: When::ALWAYS,
                state: None,
                about: Default::default(),
            },
            move |_| {
                session.show(id.clone());
                Ok(())
            },
        );
        if let Some((_, digit, ctrl_alt)) = VIEW_DIGITS.iter().find(|(view, ..)| *view == name) {
            if *ctrl_alt {
                session.bind(Layer::Shell, When::ALWAYS, &format!("Ctrl+Alt+{digit}"), command.clone());
            }
            session.bind(Layer::Shell, When::ALWAYS, &format!("Alt+Shift+{digit}"), command);
        }
    }
}

fn focus_tip(button: Option<leptos::web_sys::Element>) {
    if let Some(button) = button.and_then(|button| button.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
        let _ = button.focus();
    }
}

fn move_key_tip_focus(tips: NodeRef<leptos::html::Div>, path: &str, forward: bool) -> bool {
    let Some(tips) = tips.get_untracked() else {
        return false;
    };
    if !tips.is_connected() || tips.get_attribute("data-key-tip-path").as_deref() != Some(path) {
        return false;
    }
    let active = leptos::web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .filter(|button| button.has_attribute("data-key-tip"));
    let next = if forward {
        active.and_then(|button| button.next_element_sibling()).or_else(|| tips.first_element_child())
    } else {
        active.and_then(|button| button.previous_element_sibling()).or_else(|| tips.last_element_child())
    };
    let mounted = next.is_some();
    focus_tip(next);
    mounted
}

fn tip_path_changed(
    session: Session,
    tips: NodeRef<leptos::html::Div>,
    stage: NodeRef<leptos::html::Main>,
    previous: &'static str,
) {
    let current = session.key_tip_path();
    if current == Some(previous) {
        return;
    }
    // The previously focused button may already have disappeared. Keep the next key in the
    // workbook immediately, even when someone types the rest of a path before the next frame.
    let stage = stage.get_untracked();
    if let Some(stage) = &stage {
        let _ = stage.focus();
    }
    let Some(path) = current else {
        return;
    };
    request_animation_frame(move || {
        if session.key_tip_path() != Some(path)
            || !stage.as_ref().is_some_and(|stage| stage.matches(":focus").unwrap_or(false))
        {
            return;
        }
        if let Some(tips) = tips.get_untracked() {
            let previous_button = previous.strip_prefix(path)
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .and_then(|key| tips.query_selector(&format!("[data-key-tip='{key}']")).ok().flatten());
            focus_tip(previous_button.or_else(|| tips.first_element_child()));
        }
    });
}

fn key_tip_deck(session: Session, chrome: Chrome, stage: NodeRef<leptos::html::Main>) -> impl IntoView {
    move || {
        session.key_tip_path().map(|path| {
            view! {
                <div class="dna-book-key-tips" role="group" aria-label="Excel key tips"
                    data-dnacalc="key-tips" data-key-tip-path=path node_ref=chrome.tips>
                    {session.key_tip_choices().into_iter().map(|tip| {
                        let key = tip.key();
                        view! {
                            <button type="button" data-key-tip=key
                                on:click=move |_| {
                                    session.choose_key_tip(key);
                                    tip_path_changed(session, chrome.tips, stage, path);
                                }>
                                <kbd>{key}</kbd>{session.key_tip_label(tip)}
                            </button>
                        }
                    }).collect_view()}
                </div>
            }
        })
    }
}

/// What the page's test probe reports.
pub fn probe(session: Session) -> serde_json::Value {
    let edit = session.edit();
    serde_json::json!({
        "stamp": session.stamp(),
        "active": session.active(),
        "view": session.view().0,
        "mode": session.mode().label(),
        "formula": session.entry(),
        "draft": edit.map(|edit| edit.text),
        "seam": match session.seam() {
            Seam::Idle => "idle",
            Seam::Queued => "queued",
            Seam::Previewing => "previewing",
            Seam::Review(_) => "review",
            Seam::Committing => "committing",
        },
        "notice": session.notice(),
        "dialog": dna_kit::dialog::probe(session),
        "recovery": dna_kit::recovery::probe(session),
        "held": session.held_edits(),
    })
}

/// The page's whole command table for the guide and the validator: the same for every workbook, and with
/// nothing that runs.
pub fn command_probe(session: Session) -> serde_json::Value {
    serde_json::json!({ "schema": "dna.commands/1", "commands": session.command_descriptors() })
}

/// Each command's live state for this session, by ID. Apart from [`command_probe`]: this one reads the workbook.
pub fn command_state_probe(session: Session) -> serde_json::Value {
    let states: Vec<_> = session
        .command_states()
        .into_iter()
        .map(|(id, state)| serde_json::json!({ "id": id.as_str(), "state": state }))
        .collect();
    serde_json::Value::Array(states)
}

fn key_input(event: &leptos::ev::KeyboardEvent) -> KeyInput {
    KeyInput {
        key: event.key(),
        ctrl: event.ctrl_key(),
        alt: event.alt_key(),
        shift: event.shift_key(),
        meta: event.meta_key(),
        alt_graph: event.get_modifier_state("AltGraph"),
        composing: event.is_composing(),
    }
}

fn focus_of(event: &leptos::ev::KeyboardEvent) -> Focus {
    let Some(element) = event
        .target()
        .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
    else {
        return Focus::Stage;
    };
    if element.get_attribute("data-dnacalc").as_deref() == Some("formula-bar")
        || element.closest("[data-dna-editor]").ok().flatten().is_some()
    {
        return Focus::Editor;
    }
    if element.closest("[data-dna-action-field]").ok().flatten().is_some() {
        return Focus::ActionField;
    }
    if element.has_attribute("data-key-tip") {
        return Focus::KeyTip;
    }
    match element.tag_name().as_str() {
        "INPUT" | "TEXTAREA" | "SELECT" => Focus::Field,
        // The worksheet grid is an editing host only to receive composed and dictated text.
        _ if element.get_attribute("data-dnacalc").as_deref() == Some("grid") => Focus::Stage,
        _ if element.get_attribute("contenteditable").is_some() => Focus::Field,
        _ => Focus::Stage,
    }
}

#[derive(Clone)]
enum EditorField {
    Input(leptos::web_sys::HtmlInputElement),
    TextArea(leptos::web_sys::HtmlTextAreaElement),
}

impl EditorField {
    fn at(event: &leptos::ev::KeyboardEvent) -> Option<Self> {
        let target = event.target()?;
        match target.dyn_into::<leptos::web_sys::HtmlInputElement>() {
            Ok(input) => Some(Self::Input(input)),
            Err(target) => target.dyn_into().ok().map(Self::TextArea),
        }
    }

    fn selection(&self) -> Option<(usize, usize)> {
        let (start, end) = match self {
            Self::Input(field) => (field.selection_start(), field.selection_end()),
            Self::TextArea(field) => (field.selection_start(), field.selection_end()),
        };
        Some((start.ok()?? as usize, end.ok()?? as usize))
    }

    fn set_selection(self, (start, end): (usize, usize)) {
        let (start, end) = (start as u32, end as u32);
        let _ = match self {
            Self::Input(field) => field.set_selection_range(start, end),
            Self::TextArea(field) => field.set_selection_range(start, end),
        };
    }
}

fn extend_overtype_selection(event: &leptos::web_sys::InputEvent) {
    if event.is_composing() || event.input_type() != "insertText" {
        return;
    }
    let Some(field) = event.target()
        .and_then(|target| target.dyn_into::<leptos::web_sys::HtmlTextAreaElement>().ok())
        .filter(|field| field.matches("[data-dnacalc=formula-bar], [data-dna-editor] textarea").unwrap_or(false))
    else {
        return;
    };
    let (Ok(Some(start)), Ok(Some(end))) = (field.selection_start(), field.selection_end()) else { return };
    if start != end {
        return;
    }
    let mut offset = 0;
    let text = field.value();
    let next = text.chars().find(|character| {
        let begins_here = offset == start as usize;
        offset += character.len_utf16();
        begins_here
    });
    if let Some(character) = next {
        // Let the browser perform and record the replacement as its normal text input.
        let _ = field.set_selection_range(start, start + character.len_utf16() as u32);
    }
}

fn keyboard_component(event: &leptos::ev::KeyboardEvent) -> Option<String> {
    event
        .target()?
        .dyn_into::<leptos::web_sys::Element>()
        .ok()?
        .closest("[data-dna-key-component]")
        .ok()??
        .get_attribute("data-dna-key-component")
}

/// A Deck button: its label, its state and its key come from the command.
fn command_button(session: Session, id: &'static str, label: &'static str) -> impl IntoView {
    deck_button(session, id, label, false)
}

fn deck_button(session: Session, id: &'static str, label: &'static str, count_clicks: bool) -> impl IntoView {
    let command = CommandId::new(id);
    let hint = {
        let command = command.clone();
        move || {
            session.mode();
            session
                .chords_for(&command)
                .first()
                .map(ToString::to_string)
                .unwrap_or_default()
        }
    };
    view! {
        <button type="button" data-command=id title=hint on:click=move |event: leptos::ev::MouseEvent| {
            if count_clicks && event.detail() > 1 {
                let _ = session.run(&Invocation {
                    command: CommandId::new(id),
                    args: serde_json::json!({ "click_count": event.detail() }),
                });
            } else {
                let _ = session.command(id);
            }
        }>{label}</button>
    }
}

struct FormulaBarResize {
    pointer: i32,
    y: i32,
    pixels: i32,
    before: FormulaBarSize,
}

fn formula_bar_divider(
    field: NodeRef<leptos::html::Textarea>,
    size: RwSignal<FormulaBarSize>,
) -> impl IntoView {
    use leptos::{ev::PointerEvent, web_sys::Element};
    let resize = RwSignal::new(None::<FormulaBarResize>);
    let cancel = move |event: PointerEvent| {
        if let Some(drag) = resize.try_update(|drag| {
            if drag.as_ref().is_some_and(|drag| drag.pointer == event.pointer_id()) {
                drag.take()
            } else {
                None
            }
        }).flatten() {
            size.set(drag.before);
        }
    };
    view! {
        <div class="dna-book-formula-divider" data-dnacalc="formula-bar-divider"
            role="separator" aria-label="Resize Formula Bar" aria-orientation="horizontal"
            on:pointerdown=move |event: PointerEvent| {
                if event.button() != 0 || !event.is_primary() {
                    return;
                }
                let target = event.current_target().and_then(|target| target.dyn_into::<Element>().ok());
                let (Some(target), Some(field)) = (target, field.get_untracked()) else { return };
                let pointer = event.pointer_id();
                if target.set_pointer_capture(pointer).is_err() {
                    return;
                }
                event.prevent_default();
                resize.set(Some(FormulaBarResize {
                    pointer,
                    y: event.client_y(),
                    pixels: field.offset_height(),
                    before: size.get_untracked(),
                }));
            }
            on:pointermove=move |event: PointerEvent| {
                resize.with_untracked(|drag| {
                    let Some(drag) = drag.as_ref().filter(|drag| drag.pointer == event.pointer_id()) else { return };
                    let offset = event.client_y() - drag.y;
                    if offset == 0 {
                        size.set(drag.before);
                        return;
                    }
                    let pixels = drag.pixels + offset;
                    size.set(if pixels > 32 {
                        FormulaBarSize { expanded: true, pixels: pixels.min(256) }
                    } else {
                        FormulaBarSize { expanded: false, ..drag.before }
                    });
                });
            }
            on:pointerup=move |event: PointerEvent| {
                resize.update(|drag| {
                    if drag.as_ref().is_some_and(|drag| drag.pointer == event.pointer_id()) {
                        *drag = None;
                    }
                });
            }
            on:pointercancel=cancel
            on:lostpointercapture=cancel
        ></div>
    }
}

fn shortcut_help(session: Session) -> impl IntoView {
    view! {
        <aside class="dna-book-details" data-dnacalc="shortcut-help" aria-label="Keyboard shortcut help">
            <h2>"Keyboard shortcuts"</h2>
            {command_button(session, "shell.close-help", "Close Help")}
            <dl>
                {move || {
                    session.view();
                    session.mode();
                    session.search("").into_iter().filter_map(|spec| {
                        let keys = session.chords_for(&spec.id).iter().map(ToString::to_string)
                            .collect::<Vec<_>>().join(" / ");
                        (!keys.is_empty()).then(|| view! {
                            <dt>{spec.label.to_string()}</dt>
                            <dd><kbd>{keys}</kbd></dd>
                        })
                    }).collect_view()
                }}
            </dl>
        </aside>
    }
}

pub fn workbook(
    registry: &Registry,
    session: Session,
    chrome: Chrome,
    file_control: AnyView,
) -> impl IntoView + use<> {
    chrome.studio.follow_workbook(session);
    chrome.studio.follow_file_skin(session);
    let frame = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if let Some(frame) = frame.get() {
            // Apply validated Strand declarations through CSSOM under the workbook's CSP.
            leptos::web_sys::HtmlElement::style(&frame)
                .set_css_text(&chrome.studio.style().unwrap_or_default());
        }
    });
    let specs = registry.views();
    let views = chrome.views;
    let docks: Vec<_> = registry.docks().collect();
    let dock_buttons = docks.iter().map(|dock| command_button(session, dock.command, dock.label)).collect_view();
    let right_docks = docks.iter().map(|dock| (dock.mount)(session, DockSide::Right)).collect_view();
    let bottom_docks = docks.iter().map(|dock| (dock.mount)(session, DockSide::Bottom)).collect_view();
    let on_stage = move || {
        let id = session.view();
        views.with_value(|views| views.iter().find(|view| view.spec().id == id).cloned())
    };

    let calc = session.watch(query::CalcState);
    let calc_status = Memo::new(move |_| match session.read(calc) {
        Live::Ready(answer) => Some(answer.body),
        _ => None,
    });
    let census = session.watch(query::CensusOf {
        scope: SourceRef::Workbook,
    });
    // The view decides from counts whether it can show this workbook. The stage mounts again
    // only when that decision changes, never because a count moved.
    let fit = Memo::new(move |_| {
        let view = on_stage()?;
        match session.read(census) {
            Live::Ready(answer) => Some(view.fit(&answer.body)),
            Live::Refused(_) => Some(view.fit(&Census::default())),
            _ => None,
        }
    });
    let locate = StoredValue::new_local(None::<Box<dyn Fn(&calc_skin::Selection) -> Located>>);
    let mounted = RwSignal::new(0u64);
    let stage = move || {
        let body = match (on_stage(), fit.get()) {
            (None, _) => {
                locate.set_value(None);
                view! { <p class="dna-book-declined">"This view is not installed."</p> }.into_any()
            }
            (Some(_), None) => {
                locate.set_value(None);
                view! { <p class="dna-sheet-loading">"Loading workbook…"</p> }.into_any()
            }
            (Some(_), Some(Fit::Declined { reason, alternatives })) => {
                locate.set_value(None);
                let ways = alternatives.into_iter().map(|way| {
                    let command = way.command;
                    view! { <button type="button" on:click=move |_| { let _ = session.run(&command); }>{way.label}</button> }
                }).collect_view();
                view! { <div class="dna-book-declined" role="alert"><p>{reason}</p>{ways}</div> }.into_any()
            }
            (Some(view), Some(fit)) => {
                let view = view.mount(session);
                locate.set_value(Some(view.locate));
                let simplified = match fit {
                    Fit::Simplified { shown, total, explanation } => Some(view! {
                        <p class="dna-book-simplified" role="note">{format!("Showing {shown} of {total}. {explanation}")}</p>
                    }),
                    _ => None,
                };
                view! { {simplified}{view.body} }.into_any()
            }
        };
        mounted.update(|count| *count += 1);
        body
    };
    let location = move || {
        mounted.track();
        let selection = session.selection()?;
        locate.with_value(|locate| match locate.as_ref()?(&selection) {
            Located::Exact => None,
            Located::Within { label } => Some(format!("In {label}")),
            Located::Absent => Some("The selection is not in this view".to_owned()),
        })
    };

    let search = NodeRef::<leptos::html::Input>::new();
    let search_text = RwSignal::new(String::new());
    // What a person has typed in the Name Box and not yet entered: it stays shown when the
    // workbook service publishes a selection meanwhile (dc-9k7y4); Enter, Escape or leaving the
    // box shows the active cell again.
    let name_box_typed = RwSignal::new(None::<String>);
    let formula_bar = session.local::<dna_kit::formula_bar::FormulaBar>();
    let formula_input = formula_bar.field;
    let stage_node = NodeRef::<leptos::html::Main>::new();
    let sheet_rename = session.local::<sheet_rename::SheetRename>();
    let sheet_tab_menu = session.local::<sheet_tab_menu::SheetTabMenu>();
    // A draft that starts on the stage moves the caret into the editor; when it ends the keys
    // go back to the stage.
    Effect::new(move |was: Option<bool>| {
        let editing = session.mode().editing();
        if was.is_some_and(|was| was != editing) {
            request_animation_frame(move || {
                // A frame later the draft may have ended or begun again (fast keys after Enter): act
                // on the mode as it is now, and leave a field that already has the keys alone.
                let editing = session.mode().editing();
                let focused = |input: &leptos::web_sys::HtmlTextAreaElement| document().active_element()
                    .is_some_and(|active| active.is_same_node(Some(AsRef::<leptos::web_sys::Node>::as_ref(input))));
                if editing {
                    let inline = stage_node.get_untracked().and_then(|stage| {
                        stage.query_selector("[data-dna-editor] textarea, textarea[data-dna-editor]").ok().flatten()
                    }).and_then(|input| input.dyn_into::<leptos::web_sys::HtmlTextAreaElement>().ok());
                    if inline.as_ref().is_some_and(focused) {
                        return;
                    }
                    if let Some(input) = inline {
                        let _ = input.focus();
                        let end = input.value().encode_utf16().count() as u32;
                        let caret = session.edit().and_then(|draft| draft.initial_caret).unwrap_or(end).min(end);
                        let _ = input.set_selection_range(caret, caret);
                    } else if let Some(input) = formula_input.get_untracked() {
                        let _ = input.focus();
                        let end = input.value().encode_utf16().count() as u32;
                        let _ = input.set_selection_range(end, end);
                        formula_bar.update_caret();
                    }
                } else if let Some(stage) = stage_node.get_untracked() {
                    let _ = stage.focus();
                }
            });
        }
        editing
    });
    Effect::new(move |_| {
        if chrome.search.get() {
            search_text.set(String::new());
            request_animation_frame(move || {
                if let Some(search) = search.get_untracked() {
                    search.set_value("");
                    let _ = search.focus();
                }
            });
        }
    });
    Effect::new(move |previous: Option<(bool, bool)>| {
        let editing = chrome.studio.editing();
        let trying = chrome.studio.trying();
        if !editing && previous.is_some_and(|(was_editing, was_trying)| {
            was_editing || was_trying != trying
        }) {
            request_animation_frame(move || {
                if let Some(stage) = stage_node.get_untracked() {
                    let _ = stage.focus();
                }
            });
        }
        (editing, trying)
    });
    let sheet = move || formula_bar.point_sheet().or_else(|| selected_tab(session));
    let reference_tabs = Memo::new(move |_| {
        let Some(book) = session.summary() else { return Vec::new() };
        formula_bar.point_sheet_extent(&book.sheets).unwrap_or_default()
            .iter().map(|sheet| sheet.sheet).collect::<Vec<_>>()
    });
    let comparison = session.following::<calc_skin::query::CompareCells>();
    let zoom = move || match session.worksheet_geometry() {
        Live::Ready(answer) => Some(format!("{}%", answer.body.zoom)),
        _ => None,
    };
    let workbook_key = move |event: leptos::ev::KeyboardEvent| {
        if sheet_tab_menu.escape(&event) {
            return;
        }
        let focus = focus_of(&event);
        let path = (focus == Focus::KeyTip).then(|| session.key_tip_path()).flatten();
        let component = keyboard_component(&event);
        let input = key_input(&event);
        let editor = if focus == Focus::Editor { EditorField::at(&event) } else { None };
        let handled = if let Some((field, selection)) = editor.and_then(|field| {
            let selection = field.selection()?;
            Some((field, selection))
        }) {
            session.key_from_editor(&input, component.as_deref(), selection, move |replacement| {
                let field = field.clone();
                request_animation_frame(move || field.set_selection(replacement));
            })
        } else {
            session.key_in_component(&input, focus, component.as_deref())
        };
        if handled {
            event.prevent_default();
            if let Some(path) = path {
                tip_path_changed(session, chrome.tips, stage_node, path);
            }
        } else {
            system_clipboard::after_key(session);
        }
    };
    // A key whose field has just left the page (the cell editor a frame redrew, or the one a
    // committed draft closed, before the stage takes the keys back) reaches only the document
    // body. It is the worksheet's key, as in Excel's window, where nothing typed is lost
    // (Windows, 2026-12-11: typing at 30-80 ms a key lost a digit after each Enter).
    let stray_keys = window_event_listener(leptos::ev::keydown, move |event| {
        let on_body = event.target()
            .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
            .is_none_or(|element| matches!(element.tag_name().as_str(), "BODY" | "HTML"));
        if on_body && !event.default_prevented() && frame.get_untracked().is_some_and(|frame| frame.is_connected()) {
            workbook_key(event);
        }
    });
    on_cleanup(move || stray_keys.remove());
    let switcher = specs.iter().map(|spec| {
        let id = spec.id.clone();
        let command = Invocation::of(CommandId::from(format!("view.{}", id.0).as_str()));
        let data = format!("view.{}", id.0);
        view! {
            <button type="button" class="dna-book-view" data-command=data
                aria-pressed=move || (session.view() == id).to_string()
                on:click=move |_| { let _ = session.run(&command); }>{spec.title}</button>
        }
    }).collect_view();

    view! {
        <div class="dna-workbook" data-dnacalc="frame" node_ref=frame
            data-dna-theme=move || chrome.studio.theme()
            data-dna-density=move || chrome.studio.density()
            data-overtype=move || session.overtype().to_string()
            on:beforeinput=move |event: leptos::web_sys::InputEvent| {
                if session.overtype() {
                    extend_overtype_selection(&event);
                }
            }
            on:pointerdown=move |event: leptos::ev::PointerEvent| sheet_tab_menu.outside(&event)
            on:keydown=workbook_key on:keyup=move |event: leptos::ev::KeyboardEvent| {
            let path = (focus_of(&event) == Focus::KeyTip).then(|| session.key_tip_path()).flatten();
            session.key_released(&key_input(&event));
            if let Some(path) = path {
                tip_path_changed(session, chrome.tips, stage_node, path);
            }
        }>
            <header class="dna-book-mast">
                <span class="dna-fe-mark" aria-hidden="true"><i></i><i></i></span>
                <strong>"DNA Calc"</strong>
                <span class="dna-book-title">{move || session.summary().map(|book| book.name).unwrap_or_default()}</span>
                <span>{move || session.summary().map(|book| if book.capabilities.read_only { "Read-only" } else if book.edited { "Edited" } else if book.layout_edited { "Layout edited" } else { "Unchanged" }).unwrap_or("")}</span>
                {switcher}
                <button type="button" data-command="shell.search" on:click=move |_| { let _ = session.command("shell.search"); }>"Go to" <kbd>"Alt+Q"</kbd></button>
                {command_button(session, "shell.help", "Help")}
                {chrome.proposals.opener(session)}
                {chrome.studio.banner(session)}
            </header>
            {dna_kit::recovery::bar(session)}
            <nav class="dna-book-deck" aria-label="Workbook commands"
                data-compact=move || chrome.studio.compact_deck().to_string()>
                <div style:display=move || if chrome.deck_folded.get() { "none" } else { "contents" }>
                    {file_control}
                    {command_button(session, "edit.undo", "Undo")}
                    {command_button(session, "edit.redo", "Redo")}
                    {command_button(session, "calc.calculate", "Calculate")}
                    {move || {
                        let active = session.view();
                        let buttons = chrome.views.with_value(|views| views.iter()
                            .find(|view| view.spec().id == active)
                            .map_or(&[][..], |view| view.deck_buttons()));
                        buttons.iter().map(|button| deck_button(session, button.command, button.label, true))
                            .collect_view()
                    }}
                    {move || session.summary().filter(|book| book.macros).map(|_| command_button(session, macros::COMMAND, "Run macro…"))}
                    {command_button(session, "shell.details", "Details")}
                    {command_button(session, "studio.open", "Customise")}
                    {chrome.studio.page_button(session)}
                    {dock_buttons}
                </div>
                <button type="button" data-command="shell.toggle-deck" aria-keyshortcuts="Control+F1"
                    aria-expanded=move || (!chrome.deck_folded.get()).to_string()
                    disabled=move || session.mode().editing()
                    on:click=move |_| { let _ = session.command("shell.toggle-deck"); }>
                    {move || if chrome.deck_folded.get() { "Expand Deck" } else { "Collapse Deck" }}
                </button>
                {key_tip_deck(session, chrome, stage_node)}
            </nav>
            {dna_kit::workbook_open::mount(session)}
            {chrome.macros.mount(session)}
            {move || {
                let Live::Ready(history) = session.read(chrome.history) else { return None; };
                let entry = history.body.undo.into_iter().next()
                    .filter(|entry| matches!(entry.origin, Origin::Macro { .. }))?;
                let name = entry.label;
                let operation = Operation::RestoreCheckpoint {
                    workbook: history.stamp.workbook, entry: entry.id,
                };
                Some(view! {
                    <section class="dna-book-review" data-dnacalc="macro-checkpoint">
                        <button type="button" disabled=move || session.mode().editing()
                            on:click=move |_| {
                                session.operate(operation.clone(), Some("Restored the workbook checkpoint".into()));
                            }>{format!("Restore workbook before {name}")}</button>
                        <p>"Restores the workbook, Calculation, EnableEvents and ScreenUpdating. VBA Static and module state and outside effects remain."</p>
                    </section>
                })
            }}
            <div class="dna-book-bridge" class:dna-book-bridge-passive=move || {
                let id = session.view();
                chrome.views.with_value(|views| views.iter().any(|view| view.spec().id == id && !view.cell_editor()))
            }>
                <input class="dna-book-name" aria-label="Cell address" data-dnacalc="name-box"
                    disabled=move || session.active().is_none()
                    prop:value=move || name_box_typed.get().unwrap_or_else(|| session.active().map(a1).unwrap_or_default())
                    on:input=move |event| name_box_typed.set(Some(event_target_value(&event)))
                    on:blur=move |_| name_box_typed.set(None)
                    on:keydown=move |event: leptos::ev::KeyboardEvent| match event.key().as_str() {
                        "Enter" => {
                            name_box_typed.set(None);
                            session.go_to(event_target_value(&event));
                        }
                        "Escape" => name_box_typed.set(None),
                        _ => {}
                    }/>
                <span class="dna-book-fx" aria-hidden="true">"ƒx"</span>
                <textarea class="dna-book-formula" aria-label="Formula bar" data-dnacalc="formula-bar" node_ref=formula_input
                    rows="1" wrap=move || if chrome.formula_bar_size.get().expanded { "soft" } else { "off" }
                    data-expanded=move || chrome.formula_bar_size.get().expanded.to_string()
                    style:block-size=move || {
                        let size = chrome.formula_bar_size.get();
                        size.expanded.then(|| format!("{}px", size.pixels))
                    }
                    prop:value=move || session.entry()
                    prop:readOnly=move || session.summary().is_some_and(|book| book.capabilities.read_only)
                    on:input=move |event| {
                        let field: leptos::web_sys::HtmlTextAreaElement = event_target(&event);
                        formula_bar.update_caret();
                        session.edit_text(field.value());
                    }
                    on:keyup=move |_| formula_bar.update_caret()
                    on:click=move |_| formula_bar.update_caret()
                    on:select=move |_| formula_bar.update_caret()/>
                <button type="button" data-command=TOGGLE_FORMULA_BAR aria-keyshortcuts="Control+Shift+U"
                    aria-expanded=move || chrome.formula_bar_size.get().expanded.to_string()
                    aria-label=move || if chrome.formula_bar_size.get().expanded {
                        "Collapse Formula Bar"
                    } else {
                        "Expand Formula Bar"
                    }
                    on:mousedown=move |event| event.prevent_default()
                    on:click=move |_| { let _ = session.command(TOGGLE_FORMULA_BAR); }>
                    {move || if chrome.formula_bar_size.get().expanded { "▴" } else { "▾" }}
                </button>
                {formula_bar_divider(formula_input, chrome.formula_bar_size)}
                {move || session.edit().map(|draft| {
                    view! { <span class="dna-book-seam">{format!("Model change · {}", a1(draft.at))}</span> }
                })}
                {move || match session.seam() {
                    Seam::Review(preview) => Some(view! {
                        <span class="dna-book-seam" role="alert" data-dnacalc="seam-review">
                            <span>{format!("{} {} changed", preview.writes.len(),
                                if preview.writes.len() == 1 { "cell entry" } else { "cell entries" })}</span>
                            {preview.writes.into_iter().map(|write| view! {
                                <span class="dna-book-review-write">
                                    <strong>{a1(write.at)}</strong>
                                    <code>{write.before}</code>" → "<code>{write.after}</code>
                                </span>
                            }).collect_view()}
                            {preview.properties.into_iter().map(|property| view! {
                                <span class="dna-book-review-write">{model_property_text(session, property)}</span>
                            }).collect_view()}
                            {preview.effects.into_iter().map(|effect| effect_line(session, effect)).collect_view()}
                            {preview.warnings.join(" · ")}
                            {command_button(session, "edit.apply-review", "Apply")}
                            {command_button(session, "edit.cancel", "Cancel")}
                        </span>
                    }),
                    _ => None,
                }}
            </div>
            <form class="dna-book-search" hidden=move || !chrome.search.get() on:submit=move |event| {
                event.prevent_default();
                let text = search_text.get_untracked();
                let wanted = text.trim();
                let command = session.search(wanted).into_iter()
                    .find(|spec| spec.label.eq_ignore_ascii_case(wanted) || spec.id.as_str().eq_ignore_ascii_case(wanted));
                chrome.search.set(false);
                match command {
                    Some(spec) => { let _ = session.run(&Invocation::of(spec.id)); }
                    None if !wanted.is_empty() => session.go_to(wanted.to_owned()),
                    None => (),
                }
            }>
                <input node_ref=search aria-label="Find a command or cell" placeholder="Command or cell address" type="search"
                    on:input=move |event| search_text.set(event_target_value(&event))/>
                <button>"Go"</button>
                <ul class="dna-book-found" role="listbox" aria-label="Commands">
                    {move || {
                        let text = search_text.get();
                        if !chrome.search.get() || text.trim().is_empty() { return ().into_any(); }
                        session.search(&text).into_iter().take(8).map(|spec| {
                            let id = spec.id.clone();
                            let data = spec.id.to_string();
                            view! {
                                <li role="option"><button type="button" data-command=data on:click=move |_| {
                                    chrome.search.set(false);
                                    let _ = session.run(&Invocation::of(id.clone()));
                                }>{spec.label.to_string()}</button></li>
                            }
                        }).collect_view().into_any()
                    }}
                </ul>
            </form>
            <main class="dna-book-stage" tabindex="-1" node_ref=stage_node>
                <div class="dna-book-work">
                    {stage}
                    {chrome.studio.editor(session)}
                    {chrome.studio.page_drawer(session)}
                    {chrome.proposals.panel(session)}
                    <Show when=move || chrome.side_pane.get() == Some(SidePane::Details)>
                    <aside class="dna-book-details">
                        <h2>"Details"</h2>
                        <dl><dt>"Selected cell"</dt><dd>{move || session.active().map(a1).unwrap_or_default()}</dd>
                            <dt>"Entry"</dt><dd>{move || session.entry()}</dd></dl>
                    </aside>
                    </Show>
                    <Show when=move || chrome.side_pane.get() == Some(SidePane::Help)>
                        {shortcut_help(session)}
                    </Show>
                </div>
                <div class="dna-book-dock-right">{right_docks}{chrome.studio.dock_pages(session, DockSide::Right)}</div>
                <div class="dna-book-dock-bottom">{bottom_docks}{chrome.studio.dock_pages(session, DockSide::Bottom)}</div>
            </main>
            <nav class="dna-book-sheets" aria-label="Worksheets">
                {move || session.summary().into_iter().flat_map(|book| book.sheets)
                    .filter(|entry| visible_tab(session, entry)).map(|entry| {
                        let id = entry.sheet;
                        let worksheet = entry.worksheet;
                        let chart = entry.chart;
                        let name = entry.name.clone();
                        let context_entry = entry.clone();
                        let select_context_tab = move || {
                            if selected_tab(session) != Some(id) {
                                select_tab(session, &context_entry, false);
                            }
                        };
                        let select_keyboard_tab = select_context_tab.clone();
                        let renaming = move || sheet_rename.showing(session, id);
                        let badges = Memo::new(move |_| {
                            if sheet() == Some(id) { Vec::new() } else { formula_bar.reference_badges(id) }
                        });
                        view! {
                            <button type="button" aria-current=move || (sheet() == Some(id)).to_string()
                                hidden=renaming
                                data-worksheet-slot=worksheet.then_some(id.0)
                                data-worksheet-generation=worksheet.then_some(id.1)
                                aria-haspopup=move || {
                                    let context = session.context();
                                    (worksheet && context.view.0 == "classic" && !context.read_only).then_some("menu")
                                }
                                data-dnacalc=chart.then_some("chart-tab")
                                disabled=move || chart && session.mode().editing()
                                data-point-span=move || reference_tabs.with(|tabs| tabs.contains(&id)).then_some("true")
                                data-grouped=move || session.selection().is_some_and(|s| s.grouped.contains(&id)).then_some("true")
                                aria-description=move || badges.with(|badges| (!badges.is_empty()).then(|| {
                                    let numbers = badges.iter().map(|badge| (badge.slot + 1).to_string()).collect::<Vec<_>>();
                                    format!("Formula references {}", numbers.join(", "))
                                }))
                                on:pointerdown=move |event: leptos::ev::PointerEvent| {
                                    if event.button() == 0 && formula_bar.can_point_on_sheet() {
                                        event.prevent_default();
                                    }
                                }
                                on:click=move |event: leptos::ev::MouseEvent| click_tab(session, &entry, event.ctrl_key(), event.shift_key())
                                on:contextmenu=move |event: leptos::ev::MouseEvent| {
                                    if worksheet && sheet_tab_menu.mouse(session, id, &event) {
                                        select_context_tab();
                                    }
                                }
                                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                    if worksheet && sheet_tab_menu.keyboard(session, id, &event) {
                                        select_keyboard_tab();
                                    }
                                }
                                on:dblclick=move |_| {
                                    if worksheet {
                                        let _ = sheet_rename.open(session, id);
                                    }
                                }>
                                {name}
                                {move || badges.get().into_iter().map(|badge| view! {
                                    <span class="dna-sheet-reference" data-dnacalc="sheet-reference"
                                        data-slot=badge.slot data-label=badge.label
                                        data-active=badge.current.to_string() aria-hidden="true"></span>
                                }).collect_view()}
                            </button>
                            <Show when=renaming>
                                {sheet_rename.input(session, stage_node)}
                            </Show>
                        }
                    }).collect_view()}
                // Excel's New Sheet button: a worksheet after the active one (dc-e0v7r).
                <button type="button" class="dna-book-new-sheet" data-dnacalc="new-sheet"
                    aria-label="New sheet" title="New sheet"
                    hidden=move || {
                        let context = session.context();
                        context.view.0 != "classic" || context.read_only
                    }
                    disabled=move || session.mode() != InputMode::Ready
                    on:click=move |_| { let _ = session.command("grid.new-worksheet"); }>"+"</button>
            </nav>
            {sheet_tab_menu.view(session)}
            {status_bar::chooser(session)}
            <footer class="dna-book-strip" role="status" data-dnacalc="strip"
                on:contextmenu=move |event: leptos::ev::MouseEvent| status_bar::open_chooser(session, &event)>
                {status_bar::application_status(session)}
                <span data-dnacalc="mode" hidden=move || status_bar::covers_mode(session)>
                    {move || session.mode().label()}
                </span>
                {move || session.selection().filter(|s| !s.grouped.is_empty()).map(|s| view! {
                    <span data-dnacalc="grouped-sheets">{format!("Grouped: {} sheets", s.grouped.len())}</span>
                })}
                {move || session.overtype().then(|| view! {
                    <span data-dnacalc="overtype" title="Overtype">"OVR"</span>
                })}
                {move || session.extending_selection().then(|| view! {
                    <span data-dnacalc="extend-selection" title="Extend Selection">"EXT"</span>
                })}
                {move || session.adding_selection().then(|| view! {
                    <span data-dnacalc="add-selection" title="Add to Selection">"ADD"</span>
                })}
                {move || session.end_mode().then(|| view! {
                    <span data-dnacalc="end-mode" title="End Mode">"END"</span>
                })}
                {move || session.scroll_lock().then(|| view! {
                    <span data-dnacalc="scroll-lock" title="Scroll Lock">"SCRL"</span>
                })}
                <span data-dnacalc="calculation" data-running=move || calc_status.get().map(|status| {
                    (status.activity == query::CalcActivity::Pending && status.mode != query::CalcMode::Manual).to_string()
                })>{move || calc_status.get().map(|status| status.word())}</span>
                <span>{location}</span>
                {move || {
                    let Live::Ready(answer) = comparison.at(session.compared_cells()
                        .map(|(left, right)| calc_skin::query::CompareCells { left, right })) else { return None };
                    let calc_skin::Evidence::Derived { body, .. } = answer.body else { return None };
                    body.difference.map(|bits| view! {
                        <span data-dnacalc="compare-difference">
                            "Difference " {calc_skin::RawValue::Number { bits }.display()}
                        </span>
                    })
                }}
                <span>{move || match session.held_edits() {
                    0 => String::new(),
                    1 => "1 Notebook cell edited, not run".into(),
                    count => format!("{count} Notebook cells edited, not run"),
                }}</span>
                <span>{move || dna_kit::paste_special::clipboard_notice(session)}</span>
                <span>{move || session.notice()}</span>
                {status_bar::figures(session)}
                {move || (session.view().0 == "classic").then(|| status_bar::view_controls(session))}
                {move || if session.view().0 == "classic" {
                    view! {
                        <button type="button" data-dnacalc="zoom" data-dna-action-field title="Worksheet zoom"
                            hidden=move || session.active().is_none()
                            disabled=move || zoom().is_none()
                            on:click=move |_| { let _ = session.command(dna_kit::dialogs::zoom::COMMAND); }>
                            {zoom}
                        </button>
                    }.into_any()
                } else {
                    view! { <span data-dnacalc="zoom" title="Worksheet zoom">{zoom}</span> }.into_any()
                }}
            </footer>
        </div>
    }
}
