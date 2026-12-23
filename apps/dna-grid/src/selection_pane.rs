//! Classic's Selection Pane. Object actions go through the same grid commands as the sheet.

use calc_skin::{SourceRef, ViewId, grid::Sheet, query};
use dna_kit::{
    Invocation, Live, Session, ViewCommand,
    commands::CommandId,
    view::{DockSide, DockSpec, PanelSpec},
};
use leptos::prelude::*;

const OPEN: &str = "grid.selection-pane";
const VISIBILITY: &str = "grid.selection-pane.visibility";

#[derive(Clone, Copy, Default)]
struct Visibility(RwSignal<Option<ViewId>>);

fn visible(session: Session) -> bool {
    let view = session.view();
    session
        .mounted::<Visibility>()
        .0
        .with(|owner| owner.as_ref() == Some(&view))
}

fn show(session: Session, shown: bool) {
    let visibility = session.mounted::<Visibility>().0;
    let owner = shown.then(|| session.view());
    if visibility.get_untracked() != owner {
        visibility.set(owner);
        if !shown
            && let Some(grid) = session
                .mounted::<super::autofit::GridElement>()
                .0
                .get_untracked()
        {
            let _ = grid.focus();
        }
    }
}

pub(super) fn commands(view: &dna_kit::view::Scope, session: Session) -> [ViewCommand; 2] {
    [
        ViewCommand::new(view, OPEN, "Selection Pane", &["Alt+F10"], move |_| {
            show(session, !visible(session));
            Ok(())
        })
        .when("!editing"),
        ViewCommand::new(
            view,
            VISIBILITY,
            "Show or Hide Selection Pane",
            &[],
            move |invocation| {
                let shown = invocation
                    .args
                    .as_bool()
                    .ok_or("Choose whether the Selection Pane is shown.")?;
                show(session, shown);
                Ok(())
            },
        )
            .args(dna_kit::commands::Args::Schema(serde_json::json!({ "type": "boolean" })))
        .when("!editing"),
    ]
}

pub(super) fn spec() -> DockSpec {
    DockSpec {
        id: "selection-pane".into(),
        command: OPEN.into(),
        label: "Selection Pane".into(),
        mount: std::rc::Rc::new(mount),
        movable: false,
        panel: Some(PanelSpec {
            id: "selection-pane",
            visibility_command: VISIBILITY,
            visible,
        }),
    }
}

fn mount(session: Session, side: DockSide) -> AnyView {
    if side != DockSide::Right {
        return ().into_any();
    }
    view! { <Show when=move || visible(session)>{move || panel(session)}</Show> }.into_any()
}

fn panel(session: Session) -> AnyView {
    let objects = session.following_with_budget::<query::Objects>(dna_kit::DRAWING_BUDGET);
    view! {
        <aside class="dna-selection-pane" aria-label="Selection Pane" data-dnacalc="selection-pane">
            <header>
                <h2>"Selection Pane"</h2>
                <button type="button" aria-label="Close Selection Pane" data-dnacalc="selection-pane-close"
                    on:click=move |_| {
                        let _ = session.run(&Invocation { command: CommandId::new(VISIBILITY), args: false.into() });
                    }>"×"</button>
            </header>
            {move || {
                let Some(at) = session.active() else { return ().into_any(); };
                let sheet = Sheet(at.0, at.1);
                match objects.at(Some(query::Objects { sheet })) {
                    Live::Ready(answer) => {
                        let targets = super::objects::pane_targets(answer.body, sheet).targets;
                        if targets.is_empty() {
                            return view! { <p>"No worksheet objects"</p> }.into_any();
                        }
                        view! {
                            <ul>{targets.into_iter().filter_map(|(target, label)| {
                                let SourceRef::Object { name, .. } = &target else { return None; };
                                let name = name.clone();
                                let selected = name.clone();
                                Some(view! {
                                    <li><button type="button" data-object-name=name
                                        aria-pressed=move || session.selection().is_some_and(|selection| {
                                            selection.target.object_names().is_some_and(|(owner, names)| {
                                                owner == sheet && names.contains(&selected)
                                            })
                                        }).to_string()
                                        on:click=move |event: leptos::ev::MouseEvent| {
                                            if session.run(&Invocation {
                                                command: CommandId::new("grid.select-object"),
                                                args: serde_json::json!((&target, event.ctrl_key())),
                                            }).is_ok() && let Some(grid) = session.mounted::<super::autofit::GridElement>()
                                                .0.get_untracked()
                                            {
                                                let _ = grid.focus();
                                            }
                                        }>{label}</button></li>
                                })
                            }).collect_view()}</ul>
                        }.into_any()
                    },
                    Live::Refused(reason) =>
                        view! { <p role="alert">{dna_kit::refusal_text(reason)}</p> }.into_any(),
                    _ => view! { <p>"Loading worksheet objects…"</p> }.into_any(),
                }
            }}
        </aside>
    }.into_any()
}
