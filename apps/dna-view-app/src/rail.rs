//! Evidence-backed worksheet sources for the App builder's candidate rail.

use super::qualified;
use calc_skin::grid::{Key, Sheet};
use calc_skin::query;
use calc_skin::{AnchorId, InputSignal, InventoryItem, Page, SourceRef, ViewId};
use dna_kit::commands::CommandId;
use dna_kit::{Invocation, Live, Session, ViewCommand, Watch};
use leptos::prelude::*;

/// A cell to put on the page: what `forms.add-cell` takes besides the label of the selected cell.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Source {
    pub at: Key,
    #[serde(default)]
    pub label: Option<String>,
    /// The page shows the cell and takes no input for it.
    #[serde(default)]
    pub output: bool,
}

/// The cells the page's controls are bound to now, also after they moved.
fn placed(session: Session, anchors: &[AnchorId]) -> Vec<Key> {
    let Live::Ready(part) = session.view_part() else { return Vec::new() };
    part.body.anchors.iter()
        .filter(|anchor| anchors.contains(&anchor.id))
        .filter_map(|anchor| anchor.area.filter(|area| area.0 == area.1).map(|area| area.0))
        .collect()
}

const PICK: &str = "forms.pick-cell";

#[derive(Clone, Copy)]
struct Picker(RwSignal<bool>);

impl Default for Picker {
    fn default() -> Self {
        Self(RwSignal::new(false))
    }
}

pub(super) fn commands(session: Session, view: &ViewId) -> [ViewCommand; 2] {
    let open = session.local::<Picker>().0;
    [
        ViewCommand::new(view, PICK, "Pick worksheet cell", &[], move |invocation| {
            let at: Key = serde_json::from_value(invocation.args.clone())
                .map_err(|_| "Choose a worksheet cell.".to_owned())?;
            session.select_cell(at);
            Ok(())
        })
            .args(dna_kit::commands::Args::Any),
        ViewCommand::new(
            view,
            "forms.toggle-picker",
            "Worksheet",
            &[],
            move |_| {
                open.update(|open| *open = !*open);
                Ok(())
            },
        ),
    ]
}

pub(super) fn companion(session: Session) -> impl IntoView {
    let open = session.local::<Picker>().0;
    view! {
        <Show when=move || open.get()>
            <aside class="dna-page-card" aria-label="Worksheet">
                <h2>"Worksheet"</h2>
                {dna_grid::picker(session)}
            </aside>
        </Show>
    }
}

pub(super) fn rail(session: Session, inventory: Watch<query::Inventory>, page: &Page) -> impl IntoView + use<> {
    let inputs = session.following::<query::InputCandidates>();
    let outputs = session.following::<query::OutputCandidates>();
    let mut anchors = Vec::new();
    page.root.for_each_part(&mut |_, _, bind| anchors.extend(bind.values().map(|bound| bound.anchor)));
    let on_page = Memo::new(move |_| placed(session, &anchors));
    let sheet = move || session.active().map(|at| Sheet(at.0, at.1));
    view! {
        <aside class="dna-page-card" aria-label="Worksheet sources">
            <h2>"Add from this worksheet"</h2>
            <details open>
                <summary>"Inputs"</summary>
                {move || match inputs.at(sheet().map(|sheet| query::InputCandidates { scope: SourceRef::Sheet(sheet) })) {
                    Live::Ready(answer) if !answer.body.is_empty() => view! {
                        <ul>{answer.body.into_iter().map(|candidate| {
                            let reason = match candidate.signal {
                                InputSignal::ValidationList => "Validation list",
                                InputSignal::UnlockedOnProtectedSheet => "Unlocked on protected sheet",
                                InputSignal::LinkedFormControl => "Linked Form Control",
                                InputSignal::NamedValue => "Named, and read by formulas",
                            };
                            let source = Source { at: candidate.at, label: candidate.label, output: false };
                            pick_cell(session, source, Some(reason), on_page)
                        }).collect_view()}</ul>
                    }.into_any(),
                    Live::Ready(_) => view! { <p>"No inputs found on this sheet."</p> }.into_any(),
                    Live::Refused(_) => view! { <p>"Inputs are unavailable for this sheet."</p> }.into_any(),
                    _ => view! { <p aria-busy="true">"Reading inputs…"</p> }.into_any(),
                }}
            </details>
            <details>
                <summary>"Results"</summary>
                {move || match outputs.at(sheet().map(|sheet| query::OutputCandidates { scope: SourceRef::Sheet(sheet) })) {
                    Live::Ready(answer) if !answer.body.is_empty() => view! {
                        <ul>{answer.body.into_iter().map(|at| {
                            pick_cell(session, Source { at, label: None, output: true }, None, on_page)
                        }).collect_view()}</ul>
                    }.into_any(),
                    Live::Ready(_) => view! { <p>"No results on this sheet."</p> }.into_any(),
                    Live::Refused(_) => view! { <p>"Results are unavailable for this sheet."</p> }.into_any(),
                    _ => view! { <p aria-busy="true">"Reading results…"</p> }.into_any(),
                }}
            </details>
            <details>
                <summary>"Tables and charts"</summary>
                {move || match session.read(inventory) {
                    Live::Ready(answer) => view! {
                        <ul>{answer.body.into_iter().filter_map(|item| match item {
                            InventoryItem::Table(table) if Some(Sheet(table.area.0.0, table.area.0.1)) == sheet() => {
                                let args = serde_json::to_value(&table).expect("table facts serialize");
                                let form = format!("Form that adds rows to {}", table.name);
                                Some(view! {
                                    {add_object(session, "forms.add-table", format!("Add {}", table.name), args.clone())}
                                    {add_object(session, "forms.add-entry-form", form, args.clone())}
                                    {add_object(session, "forms.add-board", format!("{} as a board", table.name), args)}
                                }.into_any())
                            }
                            InventoryItem::Chart { object: SourceRef::Object { sheet: owner, name } }
                                if Some(owner) == sheet() => {
                                    let args = serde_json::to_value(SourceRef::Object { sheet: owner, name: name.clone() })
                                        .expect("chart identities serialize");
                                    Some(add_object(session, "forms.add-chart", format!("Add {name}"), args).into_any())
                                },
                            _ => None,
                        }).collect_view()}</ul>
                    }.into_any(),
                    Live::Refused(_) => view! { <p>"Worksheet objects are unavailable for this sheet."</p> }.into_any(),
                    _ => view! { <p aria-busy="true">"Reading worksheet objects…"</p> }.into_any(),
                }}
            </details>
        </aside>
    }
}

fn add_object(session: Session, command: &'static str, label: String, args: serde_json::Value) -> impl IntoView {
    view! {
        <li><button type="button" data-command=command on:click=move |_| {
            let _ = session.run(&Invocation {
                command: CommandId::new(command),
                args: args.clone(),
            });
        }>{label}</button></li>
    }
}

fn pick_cell(session: Session, source: Source, detail: Option<&'static str>, on_page: Memo<Vec<Key>>) -> impl IntoView {
    let at = source.at;
    let label = source.label.clone();
    let args = serde_json::to_value(source).expect("a cell source serializes");
    view! {
        <li>
            {pick_button(session, at, qualified(session, at))}
            <small>{label}</small>
            <small>{detail}</small>
            {move || if on_page.with(|cells| cells.contains(&at)) {
                view! { <small>"On the page"</small> }.into_any()
            } else {
                let args = args.clone();
                view! { <button type="button" data-command="forms.add-cell" on:click=move |_| {
                    let _ = session.run(&Invocation { command: CommandId::new("forms.add-cell"), args: args.clone() });
                }>"Add"</button> }.into_any()
            }}
        </li>
    }
}

/// A button that selects the worksheet cell `at`.
pub(super) fn pick_button(session: Session, at: Key, address: Option<String>) -> impl IntoView {
    view! {
        <button type="button" data-command=PICK on:click=move |_| {
            let _ = session.run(&Invocation {
                command: CommandId::new(PICK),
                args: serde_json::to_value(at).expect("cell identities serialize"),
            });
        }>{address}</button>
    }
}
