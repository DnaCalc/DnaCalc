//! Worksheet scenarios over the native workbook records and the shared preview seam.

use crate::dialog::piece::{BOX, BUTTON, GAP, Piece, known, picked, typed};
use crate::dialog::{self, Commit, Family, Field, Kind, Own, Spec, Tab, Target};
use crate::{Live, Seam, Session, ViewCommand, Watch};
use calc_skin::grid::Area;
use calc_skin::{
    Batch, Change, InventoryItem, InventoryKind, ModelChange, ScenarioChange, ScenarioInfo, ScenarioRef,
    WorkbookId, address, query,
};
use dna_forms::{Choose, Event, Kind as Drawn, Value as Shown};
use leptos::prelude::*;

pub const OPEN: &str = "classic.scenarios";
const SAVE: &str = "classic.save-scenario";
const SHOW: &str = "classic.show-scenario";
const RENAME: &str = "classic.rename-scenario";
const DELETE: &str = "classic.delete-scenario";

#[derive(Clone, Copy, Default)]
struct ScenarioManager {
    selected: RwSignal<Option<ScenarioRef>>,
    name: RwSignal<String>,
    /// Whether protection keeps the chosen scenario from being renamed or deleted.
    fixed: RwSignal<bool>,
    read: RwSignal<Option<Watch<query::Inventory>>>,
}

pub static FAMILY: Family = Family {
    id: "scenario-manager",
    command: OPEN,
    label: "Scenario Manager",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: FAMILY.id,
        title: FAMILY.label,
        accept: "",
        tabs: vec![Tab {
            id: "scenarios",
            label: "Scenarios",
            fields: vec![Field::new("scenario-manager.scenarios", "", Kind::Own(&PARTS))],
        }],
    },
    begin: |session, _| {
        let manager = session.local::<ScenarioManager>();
        manager.name.set(String::new());
        manager.selected.set(None);
        manager.fixed.set(false);
        manager.read.set(Some(session.watch(query::Inventory { kinds: vec![InventoryKind::Scenarios] })));
    },
    poll: Family::ready,
    end: |session| {
        if let Some(watch) = session.local::<ScenarioManager>().read.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: |_, _| Ok(Commit::Nothing),
    done: Family::no_done,
    modal: true,
};

fn open_target(session: Session) -> Result<Target, String> {
    dialog::target(session)
        .filter(|_| dialog::open(session) == Some(FAMILY.id))
        .ok_or_else(|| "Open Scenario Manager first.".into())
}

pub(crate) fn commands(view: &crate::view::Scope, session: Session) -> [ViewCommand; 4] {
    let manager = session.local::<ScenarioManager>();
    [
        ViewCommand::new(
            view,
            SAVE,
            "Save current values as a scenario",
            &[],
            move |_| {
                let target = open_target(session)?;
                let name = manager.name.get_untracked();
                if name.is_empty() {
                    return Err("Enter a scenario name.".into());
                }
                let label = format!("Save scenario {name}");
                let scenario = ScenarioRef {
                    sheet: target.sheet,
                    name,
                };
                let change = ModelChange::SaveScenarioCells {
                    scenario: scenario.clone(),
                    areas: target.areas,
                };
                ScenarioManager::submit(session, target.workbook, label, change, move || {
                    manager.name.set(String::new());
                    manager.selected.set(Some(scenario));
                })
            },
        )
        .when("mode:ready && writable"),
        ViewCommand::new(view, SHOW, "Show a worksheet scenario", &[], move |_| {
            let (workbook, scenario) = manager.chosen(session)?;
            let label = format!("Show scenario {}", scenario.name);
            ScenarioManager::submit(
                session,
                workbook,
                label,
                ModelChange::ShowScenario { scenario },
                || {},
            )
        })
        .when("mode:ready && writable"),
        ViewCommand::new(
            view,
            RENAME,
            "Rename a worksheet scenario",
            &[],
            move |_| {
                let (workbook, scenario) = manager.chosen(session)?;
                let to = manager.name.get_untracked();
                let label = format!("Rename scenario {} to {to}", scenario.name);
                let next = ScenarioRef {
                    sheet: scenario.sheet,
                    name: to.clone(),
                };
                let change = ModelChange::EditScenario {
                    scenario,
                    change: ScenarioChange::Rename { to },
                };
                ScenarioManager::submit(session, workbook, label, change, move || {
                    manager.selected.set(Some(next))
                })
            },
        )
        .when("mode:ready && writable"),
        ViewCommand::new(
            view,
            DELETE,
            "Delete a worksheet scenario",
            &[],
            move |_| {
                let (workbook, scenario) = manager.chosen(session)?;
                let label = format!("Delete scenario {}", scenario.name);
                let change = ModelChange::EditScenario {
                    scenario,
                    change: ScenarioChange::Remove,
                };
                ScenarioManager::submit(session, workbook, label, change, move || {
                    manager.name.set(String::new());
                    manager.selected.set(None);
                })
            },
        )
        .when("mode:ready && writable"),
    ]
}

impl ScenarioManager {
    fn chosen(self, session: Session) -> Result<(WorkbookId, ScenarioRef), String> {
        let target = open_target(session)?;
        let scenario = self
            .selected
            .get_untracked()
            .ok_or("Choose a worksheet scenario.")?;
        Ok((target.workbook, scenario))
    }

    fn submit(
        session: Session,
        workbook: WorkbookId,
        label: String,
        change: ModelChange,
        finished: impl FnOnce() + 'static,
    ) -> Result<(), String> {
        let stamp = session
            .stamp()
            .filter(|stamp| stamp.workbook == workbook)
            .ok_or("Reopen Scenario Manager for the current workbook.")?;
        if !matches!(session.seam(), Seam::Idle) {
            return Err("Finish reviewing the current edit first.".into());
        }
        session.submit_then(
            Batch {
                id: String::new(),
                workbook: Some(workbook),
                base: Some(stamp.model),
                expects: Vec::new(),
                selection_seq: None,
                label: Some(label),
                changes: vec![Change::Model(change)],
            },
            finished,
        );
        Ok(())
    }

    fn saved(self, session: Session) -> Live<Vec<ScenarioInfo>> {
        match self.read.get().map(|watch| session.read(watch)) {
            Some(Live::Ready(answer)) => Live::Ready(answer.body.into_iter().filter_map(|item| match item {
                InventoryItem::Scenario(info) => Some(info),
                _ => None,
            }).collect()),
            Some(Live::Refused(reason)) => Live::Refused(reason),
            _ => Live::Loading,
        }
    }

    /// Those of the worksheet the dialog is about.
    fn listed(self, session: Session, target: &Target) -> Vec<ScenarioRef> {
        match self.saved(session) {
            Live::Ready(saved) => saved.iter().filter(|info| info.sheet == target.sheet).map(ScenarioInfo::scenario).collect(),
            _ => Vec::new(),
        }
    }

    fn unavailable(session: Session) -> bool {
        !matches!(session.seam(), Seam::Idle) || session.summary().is_some_and(|book| book.capabilities.read_only)
    }
}

static PARTS: Own = Own {
    // The list is read again after an edit, so a scenario saved here is known as fixed at once.
    start: |session| {
        let manager = session.local::<ScenarioManager>();
        Effect::new(move |_| {
            let fixed = match manager.saved(session) {
                Live::Ready(saved) => manager.selected.with(|chosen| {
                    chosen.as_ref().is_some_and(|chosen| saved.iter().any(|info| info.fixed && info.scenario() == *chosen))
                }),
                _ => false,
            };
            manager.fixed.set(fixed);
        });
    },
    draw,
    hear: |session, event| {
        let manager = session.local::<ScenarioManager>();
        if let Some((_, name)) = typed(event) {
            manager.name.set(name.to_owned());
        } else if let Some((_, row)) = picked(event) {
            let Some(target) = dialog::target(session) else { return };
            if let Some(scenario) = untrack(|| manager.listed(session, &target)).into_iter().nth(row) {
                manager.name.set(scenario.name.clone());
                manager.selected.set(Some(scenario));
            }
        } else if let Event::Pressed { id } = event {
            let command = [("show", SHOW), ("delete", DELETE), ("save", SAVE), ("rename", RENAME)].into_iter().find(|(known, _)| known == id);
            if let Some((_, command)) = command {
                let _ = session.command(command);
            }
        }
    },
    enter: |session, id| {
        if id == "name" && !untrack(|| ScenarioManager::unavailable(session))
            && session.local::<ScenarioManager>().name.with_untracked(|name| !name.is_empty())
        {
            let _ = session.command(SAVE);
        }
        matches!(id, "name" | "list")
    },
};

fn draw(session: Session) -> Piece {
    const LIST: f64 = 200.;
    let mut piece = Piece::default();
    let Some(target) = dialog::target(session) else { return piece };
    let manager = session.local::<ScenarioManager>();
    let scenarios = manager.listed(session, &target);
    let says = match manager.saved(session) {
        Live::Ready(_) if scenarios.is_empty() => Some("This worksheet has no saved scenarios."),
        Live::Ready(_) => None,
        Live::Refused(_) => Some("The worksheet scenarios are unavailable."),
        _ => Some("Loading scenarios…"),
    };
    let (chosen, name) = (manager.selected.get(), manager.name.get());
    if let Some(says) = says {
        piece.text("says", says, 0., 0., false, LIST).marks = known("scenario-list");
    } else {
        let list = piece.put("list", Drawn::List { columns: Vec::new(), choose: Choose::One, marks: false }, 0., 0., LIST, dna_forms::list_height(8));
        list.value = Shown::Rows(scenarios.iter().position(|one| Some(one) == chosen.as_ref()).into_iter().collect());
        list.items = scenarios.iter().map(|one| vec![one.name.clone()]).collect();
        list.row_marks = scenarios.iter().map(|one| vec![("data-scenario".into(), one.name.clone())]).collect();
        list.marks = known("scenario-list");
        list.marks.push(("aria-label".into(), "Scenarios".into()));
    }
    let (unavailable, fixed) = (ScenarioManager::unavailable(session), manager.fixed.get());
    let some = !unavailable && chosen.is_some();
    let mut button = |id: &str, caption: &str, command: &str, enabled: bool, x: f64, y: f64| {
        let button = piece.button(id, caption, &mut { x }, y);
        button.enabled = enabled;
        button.marks = known(&format!("scenario-{id}"));
        button.marks.push(("data-command".into(), command.into()));
        x + button.place.w + GAP
    };
    button("show", "Show", SHOW, some, LIST + GAP, 0.);
    button("delete", "Delete", DELETE, some && !fixed, LIST + GAP, BUTTON + GAP);
    let next = button("save", "Save selected cells", SAVE, !unavailable && !name.is_empty(), 0., 140.);
    let renames = some && !fixed && !name.is_empty() && chosen.is_some_and(|chosen| chosen.name != name);
    button("rename", "Rename selected scenario", RENAME, renames, next, 140.);
    let cells = target.areas.iter().map(|Area(first, last)| {
        let start = address::address(first.2, first.3);
        if first == last { start } else { format!("{start}:{}", address::address(last.2, last.3)) }
    });
    piece.text("cells", &format!("Changing cells: {}", cells.collect::<Vec<_>>().join(", ")), 0., 92., false, 270.);
    piece.text("name label", "Scenario name", 0., 119., false, 80.);
    let field = piece.put("name", Drawn::Text { lines: false, secret: false, locked: false, most: 0 }, 72., 116., 190., BOX);
    field.value = Shown::Text(name);
    field.marks = known("scenario-name");
    field.marks.push(("aria-label".into(), "Scenario name".into()));
    piece.text("notice", &session.notice(), 0., 164., false, 270.).marks = vec![("role".into(), "status".into())];
    piece
}
