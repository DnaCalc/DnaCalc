//! The Formula Explorer tool in a workbook. The caller is pinned when the pane opens.

use super::{Explorer, refusal_reason};
use calc_skin::query::TrialFor;
use calc_skin::{
    Batch, CallerSnapshot, Change, ModelChange, Provenance, RawValue, Refusal, Trial, WorkbookId, address, grid::Key,
};
use dna_formula_ui::web::serial_clock;
use dna_kit::commands::CommandId;
use dna_kit::{
    DockSide, DockSpec, FormulaContext, FormulaView, Invocation, Live, Registry, Session, ToolSpec,
    ViewCommand, Watch,
};
use leptos::prelude::*;
use std::{rc::Rc, sync::Arc};

const OPEN: &str = "explorer.dock";
const CLOSE: &str = "explorer.close";
const APPLY: &str = "explorer.apply";

#[derive(Clone, Default)]
enum Panel {
    #[default]
    Closed,
    Reading(WorkbookId, Watch<TrialFor>),
    Ready(WorkbookId, Arc<Trial>),
    Refused(WorkbookId, Refusal),
}

impl Panel {
    fn workbook(&self) -> Option<WorkbookId> {
        match self {
            Self::Closed => None,
            Self::Reading(workbook, _) | Self::Ready(workbook, _) | Self::Refused(workbook, _) => {
                Some(*workbook)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ExplorerDock(RwSignal<Panel>);

impl Default for ExplorerDock {
    fn default() -> Self {
        Self(RwSignal::new(Panel::Closed))
    }
}

pub fn install_docked(registry: &mut Registry) {
    registry.tool(ToolSpec {
        dock: DockSpec {
            id: "formula-explorer".into(),
            command: OPEN.into(),
            label: "Formula Explorer".into(),
            mount: Rc::new(mount),
            panel: None,
            movable: false,
        },
        commands,
    });
}

fn close(session: Session, dock: ExplorerDock) {
    if let Panel::Reading(_, watch) = dock.0.get_untracked() {
        session.unwatch(watch);
    }
    dock.0.set(Panel::Closed);
}

fn commands(session: Session) -> Vec<ViewCommand> {
    let dock: ExplorerDock = session.local();
    vec![
        ViewCommand::global(
            OPEN,
            "Explore formula",
            &["Shift+F3", "Alt+Shift+E"],
            move |_| {
                let at = session.active().ok_or("Select a workbook cell.")?;
                let stamp = session.stamp().ok_or("Open a workbook first.")?;
                close(session, dock);
                dock.0.set(Panel::Reading(
                    stamp.workbook,
                    session.watch(TrialFor { at }),
                ));
                Ok(())
            },
        )
        .when("!editing"),
        ViewCommand::global(CLOSE, "Close Formula Explorer", &[], move |_| {
            close(session, dock);
            Ok(())
        }),
        ViewCommand::global(
            APPLY,
            "Apply Explorer formula to the caller",
            &[],
            move |invocation| {
                let Panel::Ready(_, trial) = dock.0.get_untracked() else {
                    return Err("Open a workbook cell in Formula Explorer.".into());
                };
                let caller = trial
                    .caller
                    .as_ref()
                    .ok_or("The trial has no workbook caller.")?;
                let text = invocation
                    .args
                    .as_str()
                    .filter(|text| text.trim_start().starts_with('='))
                    .ok_or("Enter an Excel formula beginning with =.")?;
                if text == trial.formula {
                    return Err("Change the trial formula before applying it.".into());
                }
                let at = caller.at;
                session.submit_for_review(Batch {
                    id: String::new(),
                    workbook: Some(caller.stamp.workbook),
                    base: Some(caller.stamp.model),
                    expects: vec![dna_skin_runtime::client::cell_source(at)],
                    selection_seq: None,
                    label: Some("Apply Explorer formula".into()),
                    changes: vec![Change::Model(ModelChange::Enter {
                        at,
                        text: text.into(),
                        over: false,
                    })],
                });
                Ok(())
            },
        )
            .args(dna_kit::commands::Args::Any)
        .when("writable && !editing"),
    ]
}

/// How many of the caller's inputs the pane names. A formula can read whole columns.
const INPUTS: usize = 6;

/// The cell with the name of its sheet, which the snapshot holds.
fn place(caller: &CallerSnapshot, at: Key) -> String {
    let sheet = caller.sheets.iter()
        .find(|sheet| sheet.sheet.0 == at.0 && sheet.sheet.1 == at.1)
        .map_or("", |sheet| sheet.name.as_str());
    format!("{sheet}!{}{}", address::column_letters(at.3), at.2)
}

/// The cells the formula read when it was opened, with the values the trial calculates with.
fn inputs(caller: &CallerSnapshot) -> Option<String> {
    let mut shown: Vec<_> = caller.precedents.iter().take(INPUTS).map(|input| {
        let address = if (input.at.0, input.at.1) == (caller.at.0, caller.at.1) {
            format!("{}{}", address::column_letters(input.at.3), input.at.2)
        } else {
            place(caller, input.at)
        };
        let value = match &input.shown.value {
            RawValue::Blank => "empty".into(),
            RawValue::Text(_) => format!("\"{}\"", input.shown.value.display()),
            value => value.display(),
        };
        let held = match input.shown.provenance {
            Provenance::AsSaved => " (saved value)",
            Provenance::Stale { .. } => " (previous calculation)",
            Provenance::Refused { .. } => " (calculation refused)",
            _ => "",
        };
        format!("{address} = {value}{held}")
    }).collect();
    let more = caller.precedents.len().saturating_sub(INPUTS);
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    (!shown.is_empty()).then(|| format!("Reads {}", shown.join(", ")))
}

fn mount(session: Session, side: DockSide) -> AnyView {
    if side != DockSide::Right {
        return ().into_any();
    }
    let dock: ExplorerDock = session.local();
    let functions = dna_kit::functions::known_functions(session, move || dock.0.with(|panel| matches!(panel, Panel::Ready(..))));
    Effect::new(move |_| {
        let panel = dock.0.get();
        let workbook = session.stamp().map(|stamp| stamp.workbook);
        if panel.workbook().is_some() && panel.workbook() != workbook {
            close(session, dock);
            return;
        }
        if let Panel::Reading(workbook, watch) = panel {
            let next = match session.read(watch) {
                Live::Ready(answer) if answer.stamp.workbook == workbook => {
                    Panel::Ready(workbook, Arc::new(answer.body))
                }
                Live::Refused(reason) => Panel::Refused(workbook, reason),
                _ => return,
            };
            session.unwatch(watch);
            dock.0.set(next);
        }
    });
    view! {
        {move || {
            let panel = dock.0.get();
            if matches!(panel, Panel::Closed) {
                return ().into_any();
            }
            let status = RwSignal::new("Ready");
            let mut caller = String::new();
            let mut read = None;
            let body = match panel {
                Panel::Ready(_, trial) => {
                    if let Some(snapshot) = &trial.caller {
                        caller = place(snapshot, snapshot.at);
                        read = inputs(snapshot);
                    }
                    Explorer::mount(FormulaContext {
                        port: Rc::new(session),
                        draft: (*trial).clone(),
                        auto_preview: true,
                        persist: None,
                        clock: serial_clock,
                        status,
                        apply: Some(Callback::new(move |text: String| {
                            let _ = session.run(&Invocation {
                                command: CommandId::new(APPLY),
                                args: text.into(),
                            });
                        })),
                        link: None,
                        site: false,
                        compact: false,
                        workbook_functions: Some(functions),
                    })
                }
                Panel::Refused(_, reason) => view! { <p role="alert">{refusal_reason(&reason)}</p> }.into_any(),
                Panel::Reading(..) => view! { <p role="status">"Reading caller…"</p> }.into_any(),
                Panel::Closed => ().into_any(),
            };
            view! {
                <aside class="dna-explorer-dock" data-dnacalc="explorer-dock" aria-label="Workbook Formula Explorer">
                    <header>
                        <strong>"Formula Explorer"</strong>
                        <span data-dnacalc="explorer-caller">{caller}</span>
                        <button type="button" data-command=CLOSE
                            on:click=move |_| { let _ = session.command(CLOSE); }>"Close"</button>
                    </header>
                    {read.map(|read| view! { <p class="dna-explorer-inputs" data-dnacalc="explorer-inputs">{read}</p> })}
                    {body}
                    <span role="status">{move || status.get()}</span>
                </aside>
            }.into_any()
        }}
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{CalcGeneration, CallerSheet, Revision, Shown, SnapshotCell, grid::Sheet};

    #[test]
    fn dc_h33jn__the_pane_names_the_callers_inputs_and_what_was_not_calculated() {
        let input = |at, value, provenance| SnapshotCell { at, shown: Shown { value, provenance } };
        let number = |value: f64| RawValue::Number { bits: value.to_bits() };
        let mut caller = CallerSnapshot {
            at: Key(1, 1, 3, 1),
            stamp: calc_skin::Stamp {
                workbook: WorkbookId(1), model: Revision(0), view: Revision(0), calc: CalcGeneration(0),
            },
            date_1904: false,
            precedents: vec![
                input(Key(1, 1, 1, 1), number(1.0), Provenance::Literal),
                input(Key(1, 1, 2, 1), RawValue::Blank, Provenance::Empty),
                input(Key(2, 1, 4, 28), number(2.5), Provenance::AsSaved),
            ],
            sheets: vec![
                CallerSheet { sheet: Sheet(1, 1), name: "Sheet1".into() },
                CallerSheet { sheet: Sheet(2, 1), name: "Rates".into() },
            ],
        };
        assert_eq!(place(&caller, caller.at), "Sheet1!A3");
        assert_eq!(inputs(&caller).unwrap(), "Reads A1 = 1, A2 = empty, Rates!AB4 = 2.5 (saved value)");
        caller.precedents = (1..=9).map(|row| input(Key(1, 1, row, 2), number(0.0), Provenance::Literal)).collect();
        assert!(inputs(&caller).unwrap().ends_with("B6 = 0, 3 more"));
        caller.precedents.clear();
        assert_eq!(inputs(&caller), None);
    }
}
