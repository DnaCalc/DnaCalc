//! The level-one frame: chrome over the one session.
//!
//! The shell holds no workbook state. The session has the selection, the draft, the seam, the
//! watches, the commands and the keys; a view has its own body. The shell draws the Mast, Deck,
//! Bridge, Stage, Sheet Tabs and Strip from the session, registers the commands that belong to
//! no view, and hands every key press to the session's keymap.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query;
use calc_skin::{Batch, CalculationMode, Change, ModelChange, ModelProperty, ModelPropertyDiff, Operation, Origin, Reversibility, Selection, SheetSummary, SourceRef, Stamp, ViewId, address};
use dna_kit::arrange::mini_app;
use dna_kit::session::ViewCause;
use dna_kit::commands::{Args, CommandId, CommandSpec, Layer, StateBinding, When};
use dna_kit::session::key_input;
use dna_kit::edits;
use dna_kit::{
    DockSide, Focus, Live, Registry, Seam, Session, Slot, View, Watch,
};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};
use std::rc::Rc;

mod arrangement;
mod arranging;
mod regions;
mod quick_access;
pub mod bridge;
mod customize;
mod document_chrome;
pub mod file_page;
mod full_page;
mod host_desktop;
mod landing;
mod macros;
mod proposals;
mod sheet_rename;
mod stage;
mod start_check;
mod suggestion;
mod sheet_tab_menu;
pub mod sheet_tabs;
mod status_bar;
pub mod strip;
mod strip_form;
mod studio;
mod system_clipboard;
mod toolbar_menu;
mod update;
mod view_menu;
pub mod workshop;
mod view_requests;

pub use document_chrome::bar_shown;
use proposals::Proposals;
use studio::Studio;

/// How many changed cells the review of an edit names.
const REVIEWED: usize = 100;

/// The one view key: back to the grid from wherever the window stands. The other views had digits too
/// (decision D12) until 24 December 2026. They went because views are switched seldom and the menu is plainer
/// without them. AltGr was no reason: the keymap tells AltGr from Ctrl+Alt and leaves its text alone
/// (`KeyInput::alt_graph`).
const BACK_TO_GRID: &str = "view.back-to-grid";
const BACK_TO_GRID_KEYS: [&str; 2] = ["Ctrl+Alt+1", "Alt+Shift+1"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidePane {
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
            calc_skin::ScenarioChange::Values { .. } => format!("Change the values of scenario {}", scenario.name),
        },
        ModelPropertyDiff::WorksheetInserted { name, .. } => format!("Add worksheet {name}"),
        ModelPropertyDiff::WorksheetRenamed { before, after, .. } => format!("Rename worksheet {before} to {after}"),
        ModelPropertyDiff::CellFormat { at, before, after } => {
            let style =
                |id: Option<u32>| id.map_or_else(|| "File format".into(), |id| format!("Format {id}"));
            format!("{} · {} → {}", a1(at), style(before), style(after))
        }
        ModelPropertyDiff::NumberFormat { area, code } => {
            let range = if area.0 == area.1 { a1(area.0) } else { format!("{}:{}", a1(area.0), a1(area.1)) };
            format!("{range} · Number format {code}")
        }
        ModelPropertyDiff::Scope { property, .. } => {
            let label = match property {
                ModelProperty::StyleTable => "Workbook formats",
                ModelProperty::ArrayFormulas => "Array formulas",
                ModelProperty::DataTables => "Data tables",
                ModelProperty::WatchedCells => "Watched cells",
                ModelProperty::Iteration => "Iterative calculation",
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
                ModelProperty::Sparklines => "Sparklines",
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
    sheet.visible && (sheet.worksheet || sheet.chart && session.layout().places("chart-sheet"))
}

// A worksheet stage goes back to what the sheet had selected, as Excel does; only the host knows it.
fn select_sheet_start(session: Session, sheet: Sheet) {
    if session.layout().places("grid") {
        session.navigate(calc_skin::Target::Sheet(sheet));
    } else {
        session.select_cell(Key(sheet.0, sheet.1, 1, 1));
    }
}

fn click_tab(session: Session, entry: &SheetSummary, ctrl: bool, shift: bool) {
    if session.layout().places("grid") && !session.mode().editing()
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
    } else if session.active_sheet() != Some(sheet) {
        session.select(Selection {
            seq: 0,
            target: SourceRef::Sheet(sheet),
            active: None,
            grouped: Vec::new(),
            item: None,
        });
    }
}

/// Registers the chrome's own parts as blocks: the Name Box, the formula bar and the status strip. An application
/// root calls it while it builds the registry, before [`install`].
pub fn install_blocks(registry: &mut Registry) {
    bridge::install_blocks(registry);
    sheet_tabs::install_blocks(registry);
    strip::install_blocks(registry);
}

/// Every command a button of the shell's bars stands for. File, and Run macro in a workbook with macros, belong to
/// the workbook and stand in the title bar of a built-in view without a ribbon: a ribbon holds them itself. The row
/// below the title bar has only the view's own commands, or the ribbon and its fold. A view's composition is
/// checked with these, so the shell has no button that the catalogue does not know.
pub const SHELL_BUTTONS: &[&str] = &[dna_kit::files::PAGE, macros::COMMAND, dna_kit::command_bar::FOLD_RIBBON];

/// Registers the shell's defaults and then the view commands, for a window that nothing arranges but Default.
pub fn install(registry: &Registry, session: Session) -> Chrome {
    start(registry, session, dna_kit::arrange::Startup::default())
}

/// Registers the shell's defaults and then the view commands, and decides what the window offers. Called
/// before [`workbook`] draws, so nothing that is not offered is ever on screen.
pub fn start(registry: &Registry, session: Session, startup: dna_kit::arrange::Startup) -> Chrome {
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
        formula_bar_size: session.local::<bridge::BarSize>().0,
        studio: Studio::new(),
        proposals: Proposals::install(session),
        macros: macros::MacroCard::install(session),
        history: session.watch(query::History),
        tips: NodeRef::new(),
    };
    register(session, chrome, &views);
    session.install_shell_controls("shell.deck", SHELL_BUTTONS);
    session.install(strip::commands(session));
    session.install(dna_kit::addin_ribbon::commands(session));
    session.install(document_chrome::commands(session));
    session.install(vec![dna_kit::page::clock::command(session)]);
    session.install(dna_kit::files::commands(session));
    session.install(dna_kit::macro_editor::commands(session));
    session.install(dna_kit::workbook_open::commands(session));
    session.install(dna_kit::recovery::commands(session));
    chrome.studio.install(session);
    session.install(customize::commands(session, chrome.studio));
    registry.install_commands(session);
    view_requests::install(registry, session);
    session.install(host_desktop::commands(session));
    session.install(arrangement::commands(session));
    session.install(arranging::commands(session));
    session.install(quick_access::commands(session));
    session.install(dna_kit::dialogs::settings_file::commands(session));
    session.install(suggestion::commands(session));
    session.install(mini_app::commands(session));
    session.install(update::commands(session));
    session.install(dna_kit::workshop::commands(session));
    session.install(dna_kit::notice::commands(session));
    registry.arrange(session, startup);
    start_check::install(registry, session);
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
        session.operate_in_turn(operation, notice);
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
    // What these do is in the table that every window shares.
    let shared = |id: &'static str, label: &'static str, when, state| {
        session.register(CommandSpec { state, ..spec(id, label, when) }, move |invocation| edits::run(session, id, label, &invocation.args));
    };
    shared("calc.calculate", "Calculate", "", None);
    shared("calc.calculate-sheet", "Calculate active sheet", "!editing", None);
    shared("calc.calculate-full", "Calculate all formulas", "!editing", None);
    shared("calc.calculate-rebuild", "Rebuild dependencies and calculate", "!editing", None);
    shared("calc.refresh-all", "Refresh All", "writable && !editing", None);
    let mut refresh = spec("calc.refresh-pivot", "Refresh PivotTable", "writable && !editing");
    refresh.about.args = Args::Any;
    session.register(refresh, move |invocation| {
        let (at, expected): (Key, Stamp) = if invocation.args.is_null() {
            let at = session.active().ok_or("Choose a cell in a PivotTable.")?;
            (at, session.stamp().ok_or("Open the workbook first.")?)
        } else {
            serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a PivotTable to refresh.")?
        };
        session.submit(Batch {
            id: String::new(),
            workbook: Some(expected.workbook),
            base: Some(expected.model),
            expects: vec![SourceRef::Cells { sheet: Sheet(at.0, at.1), areas: vec![Area(at, at)] }],
            selection_seq: None,
            label: Some("Refresh PivotTable".into()),
            changes: vec![Change::Model(ModelChange::RefreshPivot { at, expected })],
        });
        Ok(())
    });
    for (id, label, mode) in [
        ("calc.automatic", "Automatic", CalculationMode::Automatic),
        ("calc.partial", "Partial", CalculationMode::ExceptTables),
        ("calc.manual", "Manual", CalculationMode::Manual),
    ] {
        shared(id, label, "!editing", Some(StateBinding::Calculation(mode)));
    }
    let stale = CommandSpec {
        state: Some(StateBinding::StaleValues),
        ..spec("calc.format-stale-values", "Format Stale Values", "!editing")
    };
    session.register(stale, move |_| {
        use dna_kit::stale_values::{format_stale_values, set_format_stale_values};
        set_format_stale_values(!untrack(format_stale_values));
        Ok(())
    });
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
            session.cancel_stage() || session.find_view(&active).is_some_and(|view| view.cancel_interaction(session))
        }) {
            return Ok(());
        }
        // A menu over the worksheet goes before a side panel that was open when it came.
        let in_menu = cfg!(target_arch = "wasm32") && dna_kit::session::focused_in(".dna-worksheet-menu").is_some();
        if in_menu && session.cancel_stage() {
            return Ok(());
        }
        if chrome.search.get_untracked() {
            chrome.search.set(false);
        } else if session.mode().editing() || !matches!(session.seam(), Seam::Idle) {
            session.cancel();
        } else if dna_kit::page::input::cancel(session) {
            return Ok(());
        } else if chrome.proposals.close() {
            return Ok(());
        } else if chrome.macros.close() {
            return Ok(());
        } else if chrome.side_pane.get_untracked() == Some(SidePane::Help) {
            chrome.side_pane.set(None);
        } else if dna_kit::arrange::editor::escape(session) {
            // Nothing the person arranged was in the window yet.
        } else if suggestion::escape(session) {
            // What stood there before the trial is back.
        } else if chrome.studio.escape(session) {
            // Escape discards the temporary skin after the editor and search have closed.
        } else if customize::close(session) {
            // The changes in it stay.
        } else if !session.cancel_stage()
            && !chrome.views.with_value(|views| views.iter().any(|view| view.cancel_interaction(session)))
        {
            session.cancel();
        }
        Ok(())
    });
    session.register(
        spec("shell.search", "Search commands and cells", ""),
        move |_| {
            session.dismiss_key_tips();
            if untrack(|| mini_app::shows_only_app(session)) {
                return Err("This window shows only the App.".into());
            }
            chrome.search.update(|open| *open = !*open);
            Ok(())
        },
    );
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
    session.register(spec(dna_kit::command_bar::FOLD_RIBBON, "Collapse or expand the Ribbon", "!editing"), move |invocation| {
        let ribbon = untrack(|| match session.document() {
            Some(document) => document.manifest.chrome.ribbon.is_some(),
            None => session.layout().ribbon,
        });
        if !ribbon {
            return Err("This view has no ribbon.".into());
        }
        let on = invocation.args["on"].as_bool();
        chrome.deck_folded.update(|folded| *folded = on.unwrap_or(!*folded));
        Ok(())
    });
    session.register(spec(TOGGLE_FORMULA_BAR, "Expand or collapse the Formula Bar", ""), move |_| {
        chrome.formula_bar_size.update(|size| size.expanded = !size.expanded);
        Ok(())
    });
    let mut show = spec("shell.show-formula-bar", "Show or hide the Formula Bar", "!editing");
    show.state = Some(dna_kit::commands::StateBinding::FormulaBar);
    session.register(show, move |_| {
        session.local::<dna_kit::formula_bar::FormulaBar>().toggle();
        Ok(())
    });
    session.bind(Layer::Shell, When::ALWAYS, "Ctrl+Shift+U", CommandId::new(TOGGLE_FORMULA_BAR));
    let ready = When::parse("!editing").expect("a built-in condition parses");
    let editing = When::parse("editing").expect("a built-in condition parses");
    session.bind(Layer::Shell, ready.clone(), "Ctrl+F1", CommandId::new(dna_kit::command_bar::FOLD_RIBBON));
    for (when, chord, command) in [
        (ready.clone(), "Ctrl+Z", "edit.undo"),
        (ready, "Ctrl+Y", "edit.redo"),
        (When::ALWAYS, "Escape", "edit.cancel"),
        (When::ALWAYS, "Alt+Q", "shell.search"),
    ] {
        session.bind(Layer::Safety, when, chord, CommandId::new(command));
    }
    session.bind(Layer::Shell, When::ALWAYS, "F9", CommandId::new("calc.calculate"));
    session.bind(Layer::Shell, When::ALWAYS, "Ctrl+Alt+F5", CommandId::new("calc.refresh-all"));
    session.bind(Layer::Shell, When::ALWAYS, "Alt+F5", CommandId::new("calc.refresh-pivot"));
    for (chord, command) in [
        ("Shift+F9", "calc.calculate-sheet"),
        ("Ctrl+Alt+F9", "calc.calculate-full"),
        ("Ctrl+Alt+Shift+F9", "calc.calculate-rebuild"),
    ] {
        session.bind(Layer::Shell, When::ALWAYS, chord, CommandId::new(command));
    }
    session.bind(Layer::Shell, When::ALWAYS, "F1", CommandId::new("shell.help"));
    session.bind(Layer::Shell, When::parse("!editing").expect("a built-in condition parses"), "Alt+F8", CommandId::new(macros::COMMAND));
    regions::install(session);
    let step_sheet = move |forward| {
        let bar = session.local::<dna_kit::formula_bar::FormulaBar>();
        let editing = session.mode().editing();
        if editing && !bar.can_point_on_sheet() {
            return Err("Move the caret to where the formula can accept a worksheet reference.".into());
        }
        let book = session.summary().ok_or("The workbook is unavailable.")?;
        let current = bar.point_sheet().or_else(|| session.active_sheet()).ok_or("Select a sheet.")?;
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
        let edit = "block:grid && editing";
        session.register(spec(id, label, ready), move |_| step_sheet(forward));
        session.register(spec(pointing, label, edit), move |_| step_sheet(forward));
        for chord in chords {
            session.bind(Layer::Shell, When::parse(ready).unwrap(), chord, CommandId::new(id));
            session.bind(Layer::Editor, When::parse(edit).unwrap(), chord, CommandId::new(pointing));
        }
    }
    session.register(spec(sheet_rename::COMMAND, "Rename Sheet", "block:grid && mode:ready && writable"), move |_| {
        let sheet = session.active_sheet().ok_or("Select a worksheet to rename.")?;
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
            if !move_key_tip_focus(chrome.tips, &path, forward) {
                // F10 and Tab can arrive before the newly opened group's buttons are mounted.
                #[cfg(target_arch = "wasm32")]
                {
                    request_animation_frame(move || {
                        if session.key_tip_path().as_ref() == Some(&path) {
                            move_key_tip_focus(chrome.tips, &path, forward);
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
                label: format!("Show {}", dna_kit::session::shown_name(&name, &view.spec().title)).into(),
                enabled: When::ALWAYS,
                state: None,
                about: Default::default(),
            },
            move |_| {
                // The Grid is one view, so it is shown with the look it has.
                let grid = id.0 == calc_skin::Arrangement::CLASSIC;
                let view = if grid { untrack(|| dna_kit::arrange::grid::look(session)) } else { id.clone() };
                session.request_view(view, ViewCause::Person)
            },
        );
    }
    // Views have no keys of their own: they are switched in the menu. One way back to the grid stays, from any
    // view and any skin (`Keymap::SAFETY_KEYS`). It is a command of its own, so the menu shows no key beside
    // one view only.
    session.register(
        CommandSpec {
            id: CommandId::new(BACK_TO_GRID),
            label: "Back to the Grid".into(),
            enabled: When::ALWAYS,
            state: None,
            about: Default::default(),
        },
        move |_| match untrack(|| mini_app::shows_only_app(session)) {
            true => mini_app::show_workbook(session),
            false => session.request_view(untrack(|| dna_kit::arrange::grid::look(session)), ViewCause::Person),
        },
    );
    for chord in BACK_TO_GRID_KEYS {
        session.bind(Layer::Shell, When::ALWAYS, chord, CommandId::new(BACK_TO_GRID));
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
    previous: String,
) {
    let current = session.key_tip_path();
    if current.as_ref() == Some(&previous) {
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
        if session.key_tip_path().as_ref() != Some(&path)
            || !stage.as_ref().is_some_and(|stage| stage.matches(":focus-within").unwrap_or(false))
        {
            return;
        }
        if let Some(tips) = tips.get_untracked() {
            let previous_button = previous.strip_prefix(path.as_str())
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .filter(|key| !key.contains(['\'', '\\']))
                .and_then(|key| tips.query_selector(&format!("[data-key-tip='{key}'], [data-key-tip^='{key} ']")).ok().flatten());
            focus_tip(previous_button.or_else(|| tips.first_element_child()));
        }
    });
}

fn key_tip_deck(session: Session, chrome: Chrome, stage: NodeRef<leptos::html::Main>) -> impl IntoView {
    move || {
        session.key_tip_path().map(|path| {
            view! {
                <div class="dna-book-key-tips" role="group" aria-label="Excel key tips"
                    data-dnacalc="key-tips" data-key-tip-path=path.clone() node_ref=chrome.tips>
                    {session.key_tip_choices().into_iter().map(|choice| {
                        let path = path.clone();
                        let badge = choice.keys.replace(' ', "");
                        let label = session.key_tip_label(&choice.tip);
                        view! {
                            <button type="button" data-key-tip=choice.keys
                                on:click=move |_| {
                                    session.take_key_tip(choice.tip.clone());
                                    tip_path_changed(session, chrome.tips, stage, path.clone());
                                }>
                                <kbd>{badge}</kbd>{label}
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
        "stage": session.staged(Slot::Stage).map(|view| view.0),
        "companion": session.staged(Slot::Companion).map(|view| view.0),
        "arrangement": arrangement::probe(session),
        "quick_access": quick_access::probe(session),
        "context_menu": dna_kit::command_bar::view_menu_probe(session),
        "composition": start_check::probe(session),
        "selection_targets": session.selection_targets(),
        "arranging": arranging::probe(session),
        "file": file_page::probe(session),
        "workshop": workshop::probe(session),
        "view_menu": view_menu::probe(session),
        "customize": customize::probe(session),
        "suggestion": suggestion::probe(session),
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
        "watches": session.open_watches(),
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
        // Every dialog element here blocks the workbook; what lets one work on beside it is a section.
        return if element.closest("dialog").ok().flatten().is_some() { Focus::Dialog } else { Focus::ActionField };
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

    fn set_selection(self, session: Session, (start, end): (usize, usize)) {
        let (start, end) = (start as u32, end as u32);
        match &self {
            Self::Input(field) => if let Some(text) = session.draft_ahead_of(&field.value()) { field.set_value(&text) },
            Self::TextArea(field) => if let Some(text) = session.draft_ahead_of(&field.value()) { field.set_value(&text) },
        }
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
        // Safari and the Mac window have chosen the place of the text before they ask, so there it is typed anew.
        if dna_kit::mac::on_mac()
            && let Some(text) = event.data()
            && let Some(document) = field.owner_document().and_then(|document| document.dyn_into::<leptos::web_sys::HtmlDocument>().ok())
        {
            event.prevent_default();
            // After this event, because the browser asks again for the text typed anew.
            queue_microtask(move || { let _ = document.exec_command_with_show_ui_and_value("insertText", false, &text); });
        }
    }
}

/// The stage passes the focus that it gets on to its worksheet, when it has one: only there does the browser
/// deliver text that comes without a key press (dictation, the emoji panel, an input method).
fn to_worksheet(stage: NodeRef<leptos::html::Main>) {
    let Some(grids) = stage.get_untracked()
        .and_then(|stage| stage.query_selector_all("[data-dnacalc=grid][contenteditable=true]").ok())
        .filter(|grids| grids.length() == 1)
    else {
        return;
    };
    if let Some(grid) = grids.item(0).and_then(|grid| grid.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
        let options = leptos::web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = grid.focus_with_options(&options);
    }
}

/// Gives the worksheet the keys once it is there, when nothing else has them. `frames`: how long to wait for it.
fn take_keys(stage: NodeRef<leptos::html::Main>, frames: u32) {
    request_animation_frame(move || {
        let page = document();
        // A page inside another one does not take the keys from it.
        let free = page.has_focus().unwrap_or(false) && page.active_element().is_none_or(|now| now.tag_name() == "BODY");
        if free {
            to_worksheet(stage);
        }
        if frames > 0 && page.active_element().is_none_or(|now| now.tag_name() == "BODY") {
            take_keys(stage, frames - 1);
        }
    });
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

/// The commands that the view with the input puts on the row below the title bar. One that an arrangement withholds
/// is not there.
fn own_tools(session: Session) -> Option<impl IntoView> {
    let tools = session.layout().contributions;
    (!tools.is_empty()).then(|| view! {
        <div class="dna-book-view-tools" role="toolbar" data-dnacalc="view-tools"
            aria-label=session.view_name(&session.view())>
            {tools.iter().map(|tool| view! {
                <Show when=move || session.offers_command(tool.command)>
                    {command_button(session, tool.command, tool.label)}
                </Show>
            }).collect_view()}
        </div>
    })
}

/// A button of the shell's: its label and its key come from the command.
fn command_button(session: Session, id: &'static str, label: &'static str) -> impl IntoView {
    let command = CommandId::new(id);
    let hint = {
        let command = command.clone();
        move || {
            session.mode();
            session
                .chords_for(&command)
                .first()
                .map(dna_kit::mac::shown)
                .unwrap_or_default()
        }
    };
    view! {
        <button type="button" data-command=id title=hint on:click=move |_| { let _ = session.command(id); }>{label}</button>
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
                        let keys = session.chords_for(&spec.id).iter().map(dna_kit::mac::shown)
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
    dna_kit::processor::restore(session);
    dna_kit::excel_version::restore(session);
    dna_kit::table_typing::restore(session);
    let frame = NodeRef::<leptos::html::Div>::new();
    // The chrome wears the look of the view with the focus.
    let look = Memo::new(move |_| session.view_look(&session.view()));
    stage::wear(frame, look, chrome.studio);
    let docks: Vec<_> = registry.docks().collect();
    let mount_docks = |side: DockSide| docks.iter().map(|dock| {
        let (mount, command, id) = (StoredValue::new_local(dock.mount.clone()), dock.command.clone(), dock.id.clone());
        // A panel that a view places among its own is there, not here.
        let offered = Memo::new(move |_| session.offers_command(&command)
            && ![Slot::Stage, Slot::Companion].into_iter().filter_map(|slot| session.staged(slot))
                .filter_map(|view| session.view_document(&view)).any(|document| document.shows_panel(&id)));
        move || offered.get().then(|| mount.with_value(|mount| mount(session, side)))
    }).collect_view();
    let right_docks = mount_docks(DockSide::Right);
    let bottom_docks = mount_docks(DockSide::Bottom);
    let census = session.watch(query::CensusOf {
        scope: SourceRef::Workbook,
    });
    let stage = stage::areas(session, chrome.studio, census);
    let own_chrome = Memo::new(move |_| session.document().is_some());
    let own_ribbon = Memo::new(move |_| session.layout().ribbon && !own_chrome.get());
    // The ribbon has a Help tab, and Retro a Help menu: one place for it on the screen.
    let helps_itself = Memo::new(move |_| own_ribbon.get() || dna_skin_runtime::workspace::is_grid(&session.view()));
    let book_name = move || session.summary().map(|book| book.name).unwrap_or_default();
    // Nothing stands on the row below the title bar, so it takes no room. Key tips still open there.
    let bare_row = Memo::new(move |_| {
        !own_ribbon.get() && !quick_access::is_below(session)
            && !session.layout().contributions.iter().any(|tool| session.offers_command(tool.command))
    });
    // The name of the ribbon the view shows, where it shows one.
    let ribbon_profile = move || {
        let profile = own_ribbon.get().then(|| chrome.views.with_value(|views| views.iter()
            .find(|view| view.spec().id == session.view()).map(|view| view.spec().profile)))??;
        Some(dna_kit::arrange::ribbon::profile(session, &profile))
    };
    // The ribbon's own tabs, and with them what the loaded add-ins have on it.
    let shown_tabs = Memo::new(move |_| {
        let profile = ribbon_profile()?;
        let mut tabs = dna_kit::command_bar::profile_tabs(&profile)?;
        tabs.iter_mut().for_each(toolbar_menu::offer);
        Some((profile, tabs))
    });
    let addins = Memo::new(move |_| dna_kit::addin_ribbon::shown(session));
    let all_tabs = Memo::new(move |_| shown_tabs.with(|shown| shown.as_ref()
        .map(|(profile, own)| addins.with(|addins| dna_kit::addin_ribbon::with_addins(profile, own, addins))).unwrap_or_default()));
    Effect::new(move |_| {
        let Some((profile, own)) = shown_tabs.get() else { return };
        let tips = all_tabs.with(|tabs| dna_kit::addin_ribbon::tips(&own, tabs));
        if let Some(tips) = dna_kit::ribbon::key_tips_with(&profile, tips) {
            untrack(|| session.set_key_tips(session.view(), tips));
        }
    });
    let found = move |text: &str| {
        let ribbon = ribbon_profile().and_then(|profile| dna_kit::ribbon::RibbonProfile::resolved(&profile));
        let mut leaves = ribbon.map(dna_kit::ribbon::Resolved::leaves).unwrap_or_default();
        if let (Some((_, own)), false) = (shown_tabs.get(), addins.with(Vec::is_empty)) {
            leaves.extend(dna_kit::addin_ribbon::leaves(&own, &all_tabs.get()));
        }
        dna_kit::search::found(session, &leaves, text)
    };
    let bridge_parts = Memo::new(move |_| {
        // The Formula Bar switch takes the name box with it.
        let hidden = !session.local::<dna_kit::formula_bar::FormulaBar>().shown();
        document_chrome::bridge(session).into_iter()
            .filter(|part| !hidden || !matches!(part.as_str(), "name-box" | "formula-bar")).collect::<Vec<_>>()
    });
    let tabs = Memo::new(move |_| document_chrome::sheet_tabs(session));
    let search = NodeRef::<leptos::html::Input>::new();
    let search_text = RwSignal::new(String::new());
    // The line of the list that Enter runs: the one the arrow keys went to, or the one the list starts with.
    let search_moved = RwSignal::new(None::<usize>);
    let search_lines = move || dna_kit::search::first(found(&search_text.get()));
    let known_names = session.local::<bridge::KnownNames>().0;
    let search_mark = move |lines: &[dna_kit::search::Found]| match search_moved.get() {
        Some(at) => (!lines.is_empty()).then(|| at.min(lines.len() - 1)),
        None => known_names.with(|names| search_text.with(|text| dna_kit::search::marked(lines, names, text))),
    };
    host_desktop::watch_size(session);
    update::listen(session);
    let formula_bar = session.local::<dna_kit::formula_bar::FormulaBar>();
    let formula_input = formula_bar.field;
    let stage_node = session.local::<sheet_tabs::StageNode>().0;
    // Text that comes without a key press is lost where the page itself has the focus, as it has at the start.
    Effect::new(move |was: Option<bool>| {
        let there = session.summary().is_some();
        if there && was != Some(true) {
            take_keys(stage_node, 240);
        }
        there
    });
    landing::follow(session);
    let sheet_tab_menu = session.local::<sheet_tab_menu::SheetTabMenu>();
    // A draft that starts on the stage moves the caret into the editor; when it ends the keys
    // go back to the stage.
    Effect::new(move |was: Option<(bool, Slot)>| {
        let editing = session.mode().editing();
        let slot = session.focused_slot();
        // A draft that goes to the other view takes the caret along.
        if was.is_some_and(|(was, before)| was != editing || editing && before != slot) {
            request_animation_frame(move || {
                // A frame later the draft may have ended or begun again (fast keys after Enter): act
                // on the mode as it is now, and leave a field that already has the keys alone.
                let editing = session.mode().editing();
                let focused = |input: &leptos::web_sys::HtmlTextAreaElement| document().active_element()
                    .is_some_and(|active| active.is_same_node(Some(AsRef::<leptos::web_sys::Node>::as_ref(input))));
                // A person may be typing elsewhere by now, in the Name Box or a dialog. Those keys are not the
                // worksheet's.
                let elsewhere = || document().active_element().is_some_and(|active| {
                    matches!(active.tag_name().as_str(), "INPUT" | "SELECT" | "TEXTAREA")
                        && !stage_node.get_untracked().is_some_and(|stage| stage.contains(Some(&active)))
                        && !formula_input.get_untracked().is_some_and(|input| input.is_same_node(Some(&active)))
                });
                // A composition may have begun in the worksheet, and a new focus would end it.
                let on_grid = document().active_element().is_some_and(|active| {
                    active.matches("[data-dnacalc=grid]").unwrap_or(false)
                        && stage_node.get_untracked().is_some_and(|stage| stage.contains(Some(&active)))
                });
                // Entries typed before that still go in, without the caret. One on its way has left the keyboard to the grid.
                if editing && session.awaiting_input() && (elsewhere() || on_grid) {
                    return;
                }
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
                        // A click in the bar has placed the caret, or selected a part of the text.
                        if !focused(&input) {
                            let _ = input.focus();
                            let end = input.value().encode_utf16().count() as u32;
                            let _ = input.set_selection_range(end, end);
                        }
                        formula_bar.update_caret();
                        session.draft_took_keys();
                    }
                } else if let Some(stage) = stage_node.get_untracked() {
                    if !elsewhere() && !on_grid {
                        let _ = stage.focus();
                    }
                }
            });
        }
        (editing, slot)
    });
    Effect::new(move |_| {
        if chrome.search.get() {
            search_text.set(String::new());
            search_moved.set(None);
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
    let workbook_key = move |event: leptos::ev::KeyboardEvent| {
        if untrack(|| arrangement::closed(session)) || sheet_tab_menu.escape(session, &event) {
            return;
        }
        let focus = focus_of(&event);
        let path = (focus == Focus::KeyTip).then(|| session.key_tip_path()).flatten();
        let component = keyboard_component(&event);
        let input = key_input(&event);
        if matches!(focus, Focus::Field | Focus::ActionField) && regions::leaves_field(session, &input) {
            return event.prevent_default();
        }
        let editor = if focus == Focus::Editor { EditorField::at(&event) } else { None };
        let handled = if let Some((field, selection)) = editor.and_then(|field| {
            let selection = field.selection()?;
            Some((field, selection))
        }) {
            session.key_from_editor(&input, component.as_deref(), selection, move |replacement| {
                field.clone().set_selection(session, replacement);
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
    let is_stray = move |event: &leptos::ev::KeyboardEvent| {
        let on_body = event.target()
            .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
            .is_none_or(|element| matches!(element.tag_name().as_str(), "BODY" | "HTML"));
        on_body && !event.default_prevented() && frame.get_untracked().is_some_and(|frame| frame.is_connected())
    };
    let stray_keys = window_event_listener(leptos::ev::keydown, move |event| if is_stray(&event) {
        workbook_key(event);
    });
    // Letting Alt go opens the key tips, so that too is the worksheet's.
    let key_let_go = move |event: leptos::ev::KeyboardEvent| {
        let path = (focus_of(&event) == Focus::KeyTip).then(|| session.key_tip_path()).flatten();
        session.key_released(&key_input(&event));
        if let Some(path) = path {
            tip_path_changed(session, chrome.tips, stage_node, path);
        }
    };
    let stray_releases = window_event_listener(leptos::ev::keyup, move |event| if is_stray(&event) {
        key_let_go(event);
    });
    dna_kit::mac::home_and_end_in_text();
    on_cleanup(move || {
        stray_keys.remove();
        stray_releases.remove();
    });
    view! {
        <div class="dna-workbook" data-dnacalc="frame" node_ref=frame
            data-dna-theme=move || look.get().map(|look| look.base).or_else(|| chrome.studio.theme())
            data-dna-density=move || look.get().map(|look| look.density).or_else(|| chrome.studio.density())
            data-small-form=move || host_desktop::small_form(session)
            data-closed=move || arrangement::closed(session).then_some("true")
            data-overtype=move || session.overtype().to_string()
            on:beforeinput=move |event: leptos::web_sys::InputEvent| {
                if session.overtype() {
                    extend_overtype_selection(&event);
                }
            }
            on:pointerdown=move |event: leptos::ev::PointerEvent| sheet_tab_menu.outside(&event)
            on:click=move |_| regions::give_back(stage_node, 600)
            on:keydown=move |event| {
                // These can close what has the keys.
                let closes = matches!(event.key().as_str(), "Escape" | "Enter");
                workbook_key(event);
                if closes {
                    regions::give_back(stage_node, 0);
                }
            } on:keyup=key_let_go>
            <header class="dna-book-mast">
                <span class="dna-book-logo" role="img" aria-label=calc_identity::THIS.name></span>
                {move || (!own_chrome.get() && !own_ribbon.get()).then(|| view! {
                    {command_button(session, dna_kit::files::PAGE, "File")}
                    {move || session.summary().filter(|book| book.macros && !mini_app::shows_only_app(session)).map(|_| command_button(session, macros::COMMAND, "Run macro…"))}
                })}
                {quick_access::bar(session, dna_skin_runtime::qat::QatPosition::Above)}
                {move || (!own_chrome.get()).then(|| view! { <i class="dna-book-divider" aria-hidden="true"></i> })}
                // A narrow window cuts the name short: the mouse shows all of it.
                <span class="dna-book-title" title=book_name>{book_name}</span>
                <span class="dna-book-state">{move || session.summary().map(|book| if book.capabilities.read_only { "Read-only" } else if book.edited { "Edited" } else if book.layout_edited { "Layout edited" } else { "Unchanged" }).unwrap_or("")}</span>
                {update::button(session)}
                {view_menu::view(session)}
                <button type="button" class="dna-book-go" data-command="shell.search" aria-label="Go to" title="Go to a cell, a name or a command" hidden=move || mini_app::shows_only_app(session) on:click=move |_| { let _ = session.command("shell.search"); }>
                    {(!dna_kit::mac::on_mac()).then(|| view! { <kbd>"Alt+Q"</kbd> })}
                </button>
                // The ribbon and Retro's menus have a Help of their own.
                {move || (!helps_itself.get()).then(|| command_button(session, "shell.help", "Help"))}
                {chrome.proposals.opener(session)}
                {chrome.studio.banner(session)}
                // The place of the one AI icon, beside the window's buttons. Empty, it takes its room all the same.
                <span class="dna-book-agent" data-dnacalc="agent-place"></span>
            </header>
            {document_chrome::bars(session, chrome.deck_folded, move || key_tip_deck(session, chrome, stage_node))}
            // A view document says what stands around it, and the shell's own commands are not part of that.
            <nav class="dna-book-deck" aria-label="Workbook commands" hidden=move || own_chrome.get()
                data-empty=move || bare_row.get().then_some("true")
                data-compact=move || chrome.studio.compact_deck(session).to_string()>
                {move || (!own_ribbon.get()).then(|| own_tools(session))}
                {move || own_ribbon.get().then(|| {
                    // With what the person changed of it, and its key tips with it.
                    let profile = ribbon_profile()?;
                    let of = profile.clone();
                    let mut sets = dna_kit::command_bar::profile_contextual(&profile);
                    sets.iter_mut().flat_map(|set| &mut set.tabs).for_each(toolbar_menu::offer);
                    Some(view! {
                        <div class="dna-book-bars dna-deck-ribbon"
                            on:contextmenu=move |event| toolbar_menu::open(session, false, &of, Some(chrome.deck_folded.get_untracked()), &event)>
                            {dna_kit::command_bar::ribbon_with(session, format!("{}/ribbon", session.view().0), all_tabs.into(),
                                sets,
                                dna_kit::command_bar::profile_steps(&profile),
                                chrome.deck_folded.into(), Callback::new(move |()| chrome.deck_folded.set(false)))}
                        </div>
                    })
                })}
                {quick_access::bar(session, dna_skin_runtime::qat::QatPosition::Below)}
                {move || (!own_chrome.get()).then(|| key_tip_deck(session, chrome, stage_node))}
            </nav>
            {file_control}
            {file_page::view(session, stage_node)}
            {workshop::view(session, stage_node)}
            {dna_kit::workbook_open::mount(session)}
            {dna_kit::command_bar::view_menu(session)}
            {toolbar_menu::mount(session)}
            {dna_kit::dialogs::settings_file::chooser(session)}
            {dna_kit::dialogs::add_ins::chooser(session)}
            {dna_kit::dialog::mount(session)}
            {chrome.macros.mount(session)}
            {dna_kit::dialog::mount_prompts(session)}
            {dna_kit::dialog::mount_deletion(session)}
            <div class="dna-book-bridge" class:dna-book-bridge-passive=move || {
                let id = session.view();
                bridge_parts.with(Vec::is_empty) || session.document().is_none()
                    && session.find_view(&id).is_some_and(|view| !view.cell_editor())
            }>
                {move || bridge_parts.get().into_iter().map(|part| match part.as_str() {
                    "name-box" => bridge::name_box(session).into_any(),
                    "formula-bar" => bridge::formula_bar(session).into_any(),
                    _ => dna_kit::dock::named_block(session, &part),
                }).collect_view()}
                {move || session.edit().map(|draft| {
                    view! { <span class="dna-book-seam">{format!("Model change · {}", a1(draft.at))}</span> }
                })}
                {move || match session.seam() {
                    // The deletion of a sheet asks in its own dialog.
                    Seam::Review(preview) if session.reviewed_deletion().is_none() => Some(view! {
                        <span class="dna-book-seam" role="alert" data-dnacalc="seam-review">
                            <span>{format!("{} {} changed", preview.writes.len(),
                                if preview.writes.len() == 1 { "cell entry" } else { "cell entries" })}</span>
                            {command_button(session, "edit.apply-review", "Apply")}
                            {command_button(session, "edit.cancel", "Cancel")}
                            <span class="dna-book-review-list">
                            {let more = preview.writes.len().saturating_sub(REVIEWED);
                            (more > 0).then(|| view! { <span class="dna-book-review-write">{format!("The first {REVIEWED} and {more} more: ")}</span> })}
                            {preview.writes.into_iter().take(REVIEWED).map(|write| view! {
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
                            </span>
                        </span>
                    }),
                    _ => None,
                }}
            </div>
            // What the window has to say or ask, one under the other above the sheet.
            <div class="dna-book-notices">
                {dna_kit::recovery::bar(session)}
                {arrangement::bar(session)}
                {suggestion::bar(session)}
                {update::bar(session)}
                {macros::stop_bar(session)}
                {chrome.macros.message_bar(session)}
                {move || {
                    let Live::Ready(history) = session.read(chrome.history) else { return None; };
                    let entry = history.body.undo.into_iter().next()
                        .filter(|entry| matches!(entry.origin, Origin::Macro { .. }) && entry.reversibility != Reversibility::Reversible)?;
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
            </div>
            <form class="dna-book-search" hidden=move || !chrome.search.get() on:submit=move |event| {
                event.prevent_default();
                let text = search_text.get_untracked();
                let wanted = text.trim();
                let run = untrack(|| {
                    let lines = search_lines();
                    search_mark(&lines).map(|at| lines[at].run.clone()).or_else(|| dna_kit::search::exact(&found(wanted), wanted))
                });
                chrome.search.set(false);
                match run {
                    Some(command) => { let _ = session.run(&command); }
                    None if !wanted.is_empty() => session.go_to(wanted.to_owned()),
                    None => (),
                }
            }>
                <input node_ref=search aria-label="Find a command or cell" placeholder="Command or cell address" type="search"
                    role="combobox" aria-expanded="true" aria-controls="dna-book-found"
                    aria-activedescendant=move || search_mark(&search_lines()).map(|at| format!("dna-book-found-{at}"))
                    on:keydown=move |event| {
                        let forward = match event.key().as_str() {
                            "ArrowDown" => true,
                            "ArrowUp" => false,
                            // The browser's own Escape only empties the field.
                            "Escape" => {
                                event.prevent_default();
                                event.stop_propagation();
                                chrome.search.set(false);
                                if let Some(stage) = stage_node.get_untracked() {
                                    let _ = stage.focus();
                                }
                                return;
                            }
                            _ => return,
                        };
                        event.prevent_default();
                        event.stop_propagation();
                        untrack(|| {
                            let lines = search_lines();
                            let Some(last) = lines.len().checked_sub(1) else { return };
                            search_moved.set(Some(match (search_mark(&lines), forward) {
                                (None, true) => 0,
                                (None, false) => last,
                                (Some(at), true) => if at == last { 0 } else { at + 1 },
                                (Some(at), false) => at.checked_sub(1).unwrap_or(last),
                            }));
                        });
                    }
                    on:input=move |event| {
                        search_moved.set(None);
                        search_text.set(event_target_value(&event));
                    }/>
                <button>"Go"</button>
                <ul class="dna-book-found" id="dna-book-found" role="listbox" aria-label="Commands">
                    {move || {
                        let text = search_text.get();
                        if !chrome.search.get() || text.trim().is_empty() { return ().into_any(); }
                        let lines = search_lines();
                        let mark = search_mark(&lines);
                        lines.into_iter().enumerate().map(|(at, dna_kit::search::Found { label, location, keys, run })| {
                            let data = run.command.to_string();
                            view! {
                                <li role="option" id=format!("dna-book-found-{at}") aria-selected=(mark == Some(at)).to_string()><button type="button" tabindex="-1" data-command=data on:click=move |_| {
                                    chrome.search.set(false);
                                    let _ = session.run(&run);
                                }>
                                    <span>{label}</span>
                                    {location.map(|location| view! { <small>{location}</small> })}
                                    {(!keys.is_empty()).then(|| view! { <kbd>{keys}</kbd> })}
                                </button></li>
                            }
                        }).collect_view().into_any()
                    }}
                </ul>
            </form>
            <main class="dna-book-stage" tabindex="-1" node_ref=stage_node on:focus=move |_| to_worksheet(stage_node)>
                <div class="dna-book-work">
                    {stage}
                    {customize::panel(session, chrome.studio)}
                    {chrome.studio.editor(session)}
                    {chrome.studio.page_drawer(session)}
                    {arranging::panel(session, chrome.studio)}
                    {chrome.proposals.panel(session)}
                    <Show when=move || chrome.side_pane.get() == Some(SidePane::Help)>
                        {shortcut_help(session)}
                    </Show>
                </div>
                <div class="dna-book-dock-right">{right_docks}{chrome.studio.dock_pages(session, DockSide::Right)}{dna_kit::office_panes::mount(session)}{dna_kit::form_panes::mount(session)}{dna_kit::addin_dialog::mount(session)}{dna_kit::userform_picks::mount(session)}</div>
                <div class="dna-book-dock-bottom">{bottom_docks}{chrome.studio.dock_pages(session, DockSide::Bottom)}</div>
            </main>
            <Show when=move || tabs.get()>{sheet_tabs::sheet_tabs(session, sheet_tabs::SheetTabs::default())}</Show>
            {status_bar::chooser(session)}
            {strip::of_view(session)}
            {dna_kit::steps::card(session)}
            {strip::refusal_overlay(session)}
        </div>
    }
}
