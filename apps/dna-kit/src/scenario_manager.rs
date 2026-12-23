//! Worksheet scenarios over the native workbook records and the shared preview seam.

use crate::dialog::{self, Commit, Family, Field, Kind, Spec, Tab, Target};
use crate::{Live, Seam, Session, ViewCommand};
use calc_skin::grid::Area;
use calc_skin::{
    Batch, Change, InventoryItem, InventoryKind, ModelChange, ScenarioChange, ScenarioRef,
    WorkbookId, address, query,
};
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
            fields: vec![Field::new("scenario-manager.scenarios", "", Kind::Custom)],
        }],
    },
    begin: |session, _| {
        let manager = session.local::<ScenarioManager>();
        manager.name.set(String::new());
        manager.selected.set(None);
        manager.fixed.set(false);
    },
    poll: Family::ready,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: |session, _| {
        dialog::target(session)
            .map(|target| session.local::<ScenarioManager>().contents(session, target))
            .into_any()
    },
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

    fn contents(self, session: Session, target: Target) -> impl IntoView {
        let sheet = target.sheet;
        let addresses = target
            .areas
            .into_iter()
            .map(|Area(first, last)| {
                let start = address::address(first.2, first.3);
                if first == last {
                    start
                } else {
                    format!("{start}:{}", address::address(last.2, last.3))
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let watch = session.watch(query::Inventory {
            kinds: vec![InventoryKind::Scenarios],
        });
        on_cleanup(move || session.unwatch(watch));

        // The list is read again after an edit, so a scenario saved here is known as fixed at once.
        Effect::new(move |_| {
            let fixed = match session.read(watch) {
                Live::Ready(answer) => self.selected.with(|chosen| {
                    chosen.as_ref().is_some_and(|chosen| answer.body.iter().any(|item| {
                        matches!(item, InventoryItem::Scenario(info) if info.fixed && info.scenario() == *chosen)
                    }))
                }),
                _ => false,
            };
            self.fixed.set(fixed);
        });

        let items = move || {
            let scenarios = match session.read(watch) {
                Live::Ready(answer) => answer
                    .body
                    .into_iter()
                    .filter_map(|item| match item {
                        InventoryItem::Scenario(scenario) if scenario.sheet == sheet => {
                            Some(scenario)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
                Live::Refused(_) => {
                    return view! { <p>"The worksheet scenarios are unavailable."</p> }.into_any();
                }
                _ => return view! { <p>"Loading scenarios…"</p> }.into_any(),
            };
            if scenarios.is_empty() {
                return view! { <p>"This worksheet has no saved scenarios."</p> }.into_any();
            }
            view! {
                <ul>
                    {scenarios.into_iter().map(|scenario| {
                        let scenario = scenario.scenario();
                        let target = scenario.clone();
                        let label = scenario.name.clone();
                        let name = label.clone();
                        let chosen = move || self.selected.with(|item| item.as_ref() == Some(&target));
                        view! { <li>
                            <button type="button" data-scenario=name aria-pressed=move || chosen().to_string()
                                on:click=move |_| {
                                    self.name.set(scenario.name.clone());
                                    self.selected.set(Some(scenario.clone()));
                                }>
                                {label}
                            </button>
                        </li> }
                    }).collect_view()}
                </ul>
            }.into_any()
        };
        let unavailable = move || {
            !matches!(session.seam(), Seam::Idle)
                || session
                    .summary()
                    .is_some_and(|book| book.capabilities.read_only)
        };
        let no_record = move || unavailable() || self.selected.with(Option::is_none);
        let cannot_rename = move || {
            unavailable()
                || self.fixed.get()
                || self.selected.with(|scenario| {
                    scenario.as_ref().is_none_or(|scenario| {
                        self.name
                            .with(|name| name.is_empty() || name == &scenario.name)
                    })
                })
        };
        view! {
            <div class="dna-scenario-manager dna-dialog-fields"
                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                    if event.key() == "Enter" { event.stop_propagation(); }
                }>
                <div data-dnacalc="scenario-list">{items}</div>
                <button type="button" data-command=SHOW data-dnacalc="scenario-show"
                    disabled=no_record
                    on:click=move |_| { let _ = session.command(SHOW); }>"Show"</button>
                <button type="button" data-command=DELETE data-dnacalc="scenario-delete"
                    disabled=move || no_record() || self.fixed.get()
                    on:click=move |_| { let _ = session.command(DELETE); }>"Delete"</button>
                <p>"Changing cells " <code>{addresses}</code></p>
                <div class="dna-scenario-fields">
                    <label>"Scenario name"
                        <input type="text" required data-dnacalc="scenario-name"
                            prop:value=move || self.name.get()
                            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                if event.key() == "Enter" && !event.ctrl_key() && !event.alt_key()
                                    && !event.meta_key() && !event.is_composing() && !unavailable()
                                    && self.name.with(|name| !name.is_empty())
                                {
                                    event.stop_propagation();
                                    event.prevent_default();
                                    let _ = session.command(SAVE);
                                }
                            }
                            on:input=move |event| self.name.set(event_target_value(&event))/>
                    </label>
                    <button type="button" data-command=SAVE data-dnacalc="scenario-save"
                        disabled=move || unavailable() || self.name.with(String::is_empty)
                        on:click=move |_| { let _ = session.command(SAVE); }>"Save selected cells"</button>
                    <button type="button" data-command=RENAME data-dnacalc="scenario-rename" disabled=cannot_rename
                        on:click=move |_| { let _ = session.command(RENAME); }>"Rename selected scenario"</button>
                </div>
                <p role="status">{move || session.notice()}</p>
            </div>
        }
    }
}
