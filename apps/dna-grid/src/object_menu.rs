//! The Classic worksheet object menu is an interaction with the current selection.

use calc_skin::{DrawingKind, SourceRef, WorkbookId};
use dna_kit::addin_menus::{self, Menus};
use dna_kit::charts::ActiveChart;
use dna_kit::{paste_special, worksheet_menu::Row, InputMode, Invocation, Session, ViewCommand, commands::CommandId};
use leptos::{prelude::*, wasm_bindgen::JsCast};

use super::object_draw::{ActiveDrawing, takes_text};

const COMPONENT: &str = "worksheet-object-menu";
const OPEN: &str = "grid.open-object-menu";
const OPEN_SELECTED: &str = "grid.open-selected-object-menu";
const SHOW_PANE: &str = "grid.object-menu.selection-pane";

/// The entries for all charts, pictures and shapes.
const CLIPBOARD: [(&str, &str); 3] = [("classic.cut-cells", "Cut"), ("classic.copy-cells", "Copy"), (paste_special::PASTE, "Paste")];

/// The entries for one selected chart, in Excel's order.
const CHART: [(&str, &str); 12] = [
    ("grid.delete-objects", "Delete"),
    ("classic.chart-kind", "Change Chart Type..."),
    ("classic.chart-data", "Select Data..."),
    ("classic.chart-titles", "Edit Titles..."),
    ("classic.move-chart", "Move Chart..."),
    // Its name says which part is chosen.
    (super::charts::PART_WINDOW, ""),
    ("classic.format-axis", "Format Axis..."),
    ("classic.format-series", "Format Data Series..."),
    ("classic.format-labels", "Format Data Labels..."),
    ("classic.format-trendline", "Format Trendline..."),
    ("classic.format-error-bars", "Format Error Bars..."),
    ("classic.alt-text", "View Alt Text..."),
];

/// The entries for shapes and pictures, in Excel's order.
const DRAWING: [(&str, &str); 7] = [
    ("grid.edit-shape-text", "Edit Text"),
    ("grid.delete-objects", "Delete"),
    ("grid.group-objects", "Group"),
    ("grid.ungroup-objects", "Ungroup"),
    ("grid.bring-to-front", "Bring to Front"),
    ("grid.send-to-back", "Send to Back"),
    ("classic.alt-text", "View Alt Text..."),
];

/// The entries for a slicer.
const SLICER: [(&str, &str); 2] = [("classic.slicer-connections", "Report Connections..."), ("grid.delete-objects", "Remove Slicer")];

fn entries(session: Session) -> Vec<(&'static str, &'static str)> {
    let chart = session.local::<ActiveChart>().0.with(Option::is_some);
    let kinds = session.selection_targets();
    let drawings = !kinds.is_empty() && kinds.iter().all(|kind| kind == "shape" || kind == "picture");
    let copied = !kinds.is_empty() && kinds.iter().all(|kind| kind == "shape" || kind == "picture" || kind == "chart");
    let count = session.selection().and_then(|selection| Some(selection.target.object_names()?.1.len())).unwrap_or(0);
    let alone = session.mounted::<ActiveDrawing>().0.get();
    let slicer = alone.as_deref().and_then(|object| object.slicer.as_ref()).map(|slicer| !slicer.pivots.is_empty());
    let slicer = SLICER.into_iter().filter(move |(command, _)| slicer.is_some_and(|pivots| pivots || *command != "classic.slicer-connections"));
    let fits = move |command: &str| match command {
        "grid.edit-shape-text" => alone.as_deref().is_some_and(takes_text),
        "grid.group-objects" => count > 1,
        "classic.alt-text" => count == 1,
        "grid.ungroup-objects" => alone.as_deref().is_some_and(|object| object.kind == DrawingKind::Group),
        _ => true,
    };
    let drawn = DRAWING.into_iter().filter(|(command, _)| drawings && fits(command));
    let offered = |(command, _): &(&'static str, &'static str)| {
        session.command_state(&CommandId::new(*command)).is_some_and(|state| state.enabled)
    };
    let part = dna_kit::charts::chosen_part(session);
    let window = super::charts::opened(part);
    let named = move |(command, label)| (command, if command == super::charts::PART_WINDOW { super::charts::part_entry(part) } else { label });
    let clipboard = CLIPBOARD.into_iter()
        .filter(|(command, _)| copied && (*command != paste_special::PASTE || paste_special::can_paste(session, false)));
    clipboard.chain(CHART.into_iter().filter(|(command, _)| chart && (!command.starts_with("classic.format-") || window == Some(*command))).map(named)).chain(drawn).chain(slicer).filter(offered).chain([(SHOW_PANE, "Selection Pane")]).collect()
}

/// What Office calls the menu of the selected objects, for the entries of add-ins.
fn office(session: Session) -> Menus {
    let kinds = session.selection_targets();
    let all = |kind: &str| !kinds.is_empty() && kinds.iter().all(|known| known == kind);
    if session.mounted::<ActiveDrawing>().0.get_untracked().is_some_and(|object| object.kind == DrawingKind::Group) {
        &["ContextMenuObjectsGroup"]
    } else if all("chart") {
        &["ContextMenuChartArea"]
    } else if all("picture") {
        &["ContextMenuPicture"]
    } else if all("control") {
        &["ContextMenuFormControl"]
    } else {
        &["ContextMenuShape"]
    }
}

/// The entries with those of the add-ins.
fn rows(session: Session) -> Vec<Row> {
    addin_menus::with_addins(session, untrack(|| office(session)), entries(session).into_iter().map(|(command, label)| Row::new(command, label)).collect())
}

/// Runs an entry of the open menu, which closes it.
fn choose(session: Session, command: &'static str) {
    let office = untrack(|| office(session));
    if untrack(|| rows(session)).iter().any(|row| row.command == command && row.added.is_some()) {
        if cancel(session) {
            addin_menus::run(session, office, command);
        }
        return;
    }
    if command == SHOW_PANE || cancel(session) {
        let _ = session.command(command);
    }
}

/// The command whose row has the keys.
fn marked() -> Option<String> {
    let row = document().active_element()?.closest(&format!("[data-dnacalc={COMPONENT}] [data-command]")).ok()??;
    row.get_attribute("data-command")
}

fn move_focus(next: bool) {
    dna_kit::worksheet_menu::focus_beside(&format!("[data-dnacalc={COMPONENT}]"), next);
}

#[derive(Clone, PartialEq)]
struct Menu {
    workbook: WorkbookId,
    target: SourceRef,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
struct ObjectMenu(RwSignal<Option<Menu>>);

fn keeps_selection(session: Session, target: &SourceRef) -> bool {
    let SourceRef::Object { sheet, name } = target else {
        return false;
    };
    session.selection().is_some_and(|selection| {
        selection
            .target
            .object_names()
            .is_some_and(|(owner, names)| owner == *sheet && names.contains(name))
    })
}

fn open(session: Session, target: SourceRef, x: i32, y: i32) -> Result<(), String> {
    if !matches!(session.mode(), InputMode::Ready | InputMode::Object) {
        return Err("Finish the current worksheet interaction first.".into());
    }
    let workbook = session
        .stamp()
        .ok_or("The workbook is unavailable.")?
        .workbook;
    if !keeps_selection(session, &target) {
        let result = session.run(&Invocation {
            command: CommandId::new("grid.select-object"),
            args: serde_json::json!(&target),
        });
        if result.is_err() {
            return Ok(());
        }
    }
    if !addin_menus::opens(session, untrack(|| office(session))) {
        return Ok(());
    }
    session.mounted::<ObjectMenu>().0.set(Some(Menu {
        workbook,
        target,
        x,
        y,
    }));
    Ok(())
}

fn open_selected(session: Session) -> Result<(), String> {
    let selection = session
        .selection()
        .ok_or("Select a worksheet object first.")?;
    let (sheet, names) = selection
        .target
        .object_names()
        .ok_or("Select a worksheet object first.")?;
    let grid = session
        .mounted::<super::autofit::GridElement>()
        .0
        .get_untracked()
        .ok_or("Open the worksheet first.")?;
    let element = grid
        .query_selector("[data-object-selected=true]:not([aria-hidden=true])")
        .ok()
        .flatten()
        .ok_or("The selected object is outside the viewport.")?;
    let name = [
        "data-worksheet-control",
        "data-worksheet-picture",
        "data-worksheet-chart",
        "data-worksheet-shape",
    ]
    .into_iter()
    .find_map(|attribute| element.get_attribute(attribute))
    .filter(|name| names.contains(name))
    .ok_or("Choose a visible worksheet object.")?;
    let bounds = element.get_bounding_client_rect();
    open(
        session,
        SourceRef::Object { sheet, name },
        bounds.left().round() as i32,
        bounds.bottom().round() as i32,
    )
}

pub(super) fn on_context(session: Session, target: &SourceRef, event: leptos::ev::MouseEvent) {
    if event.shift_key() {
        return;
    }
    let invocation = Invocation {
        command: CommandId::new(OPEN),
        args: serde_json::json!((target, event.client_x(), event.client_y())),
    };
    if session.run(&invocation).is_ok() {
        event.prevent_default();
        event.stop_propagation();
    }
}

pub(super) fn cancel(session: Session) -> bool {
    if session
        .mounted::<ObjectMenu>()
        .0
        .try_update(Option::take)
        .flatten()
        .is_none()
    {
        return false;
    }
    if let Some(grid) = session
        .mounted::<super::autofit::GridElement>()
        .0
        .get_untracked()
    {
        let _ = grid.focus();
    }
    true
}

pub(super) fn outside(session: Session, event: &leptos::ev::PointerEvent) {
    if session.mounted::<ObjectMenu>().0.get_untracked().is_none() {
        return;
    }
    let within = event
        .target()
        .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
        .and_then(|target| {
            target
                .closest("[data-dnacalc=worksheet-object-menu]")
                .ok()
                .flatten()
        })
        .is_some();
    if !within {
        cancel(session);
    }
}

pub(super) fn commands(view: &dna_kit::view::Scope, session: Session) -> [ViewCommand; 6] {
    [
        ViewCommand::new(
            view,
            OPEN,
            "Worksheet Object Menu",
            &[],
            move |invocation| {
                let (target, x, y): (SourceRef, i32, i32) =
                    serde_json::from_value(invocation.args.clone())
                        .map_err(|_| "Choose an object on the worksheet.")?;
                open(session, target, x, y)
            },
        )
            .args(dna_kit::commands::Args::Any)
        .when("!editing"),
        ViewCommand::new(
            view,
            OPEN_SELECTED,
            "Open the Selected Object Menu",
            &["Shift+F10"],
            move |_| open_selected(session),
        )
        .when("mode:object"),
        ViewCommand::new(
            view,
            SHOW_PANE,
            "Selection Pane",
            &[],
            move |_| {
                if cancel(session) {
                    let _ = session.run(&Invocation {
                        command: CommandId::new("grid.selection-pane.visibility"),
                        args: true.into(),
                    });
                }
                Ok(())
            },
        )
        .when("mode:object")
        .in_component(COMPONENT),
        ViewCommand::new(view, "grid.object-menu.choose", "Apply Object Menu Choice", &["Enter", "Space"], move |_| {
            let marked = marked();
            if let Some(row) = rows(session).into_iter().find(|row| marked.as_deref() == Some(row.command)) {
                choose(session, row.command);
            }
            Ok(())
        })
        .when("mode:object")
        .in_component(COMPONENT),
        ViewCommand::new(view, "grid.object-menu.next", "Next Object Menu Choice", &["ArrowDown"], move |_| {
            move_focus(true);
            Ok(())
        })
        .when("mode:object")
        .in_component(COMPONENT),
        ViewCommand::new(view, "grid.object-menu.previous", "Previous Object Menu Choice", &["ArrowUp"], move |_| {
            move_focus(false);
            Ok(())
        })
        .when("mode:object")
        .in_component(COMPONENT),
    ]
}

pub(super) fn view(session: Session) -> impl IntoView {
    let state = session.mounted::<ObjectMenu>().0;
    Effect::new(move |_| {
        if let Some(menu) = state.get() {
            if session
                .stamp()
                .is_none_or(|stamp| stamp.workbook != menu.workbook)
                || !keeps_selection(session, &menu.target)
            {
                state.set(None);
                return;
            }
            dna_kit::worksheet_menu::focus_first(format!("[data-dnacalc={COMPONENT}]"), move || {
                state.try_get_untracked().flatten().as_ref() == Some(&menu)
            });
        }
    });
    move || state.get().map(|menu| addin_menus::panel(
        session, untrack(|| office(session)), COMPONENT, "Worksheet Object", (menu.x, menu.y),
        move || entries(session).into_iter().map(|entry| (entry, None)),
        move |command| choose(session, command), |_| None, |_| {},
    ))
}
