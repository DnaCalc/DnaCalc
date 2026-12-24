//! Classic's Selection Pane. Object actions go through the same grid commands as the sheet.

use calc_skin::{SourceRef, ViewId, grid::Sheet, query};
use dna_kit::{
    Invocation, Live, Session, ViewCommand,
    commands::CommandId,
    pane_form::{self, Choose, Control, Event, Kind, Pane, Place, Room, Value, mark},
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

/// The objects of the active sheet, as far as they are known.
#[derive(Clone, PartialEq)]
enum Listed {
    Words(String),
    Objects(Vec<(SourceRef, String, String)>),
}

fn panel(session: Session) -> AnyView {
    let objects = session.following_with_budget::<query::Objects>(dna_kit::DRAWING_BUDGET);
    let listed = Memo::new(move |_| {
        let Some(at) = session.active() else { return Listed::Words(String::new()) };
        let sheet = Sheet(at.0, at.1);
        match objects.at(Some(query::Objects { sheet })) {
            Live::Ready(answer) => {
                let targets = super::objects::pane_targets(answer.body, sheet).targets;
                let named = targets.into_iter().filter_map(|(target, label)| match &target {
                    SourceRef::Object { name, .. } => Some((target.clone(), name.clone(), label)),
                    _ => None,
                });
                let named: Vec<_> = named.collect();
                if named.is_empty() { Listed::Words("No worksheet objects".to_owned()) } else { Listed::Objects(named) }
            }
            Live::Refused(reason) => Listed::Words(dna_kit::refusal_text(reason)),
            _ => Listed::Words("Loading worksheet objects…".to_owned()),
        }
    });
    let chosen = Memo::new(move |_| {
        let Some(at) = session.active() else { return Vec::new() };
        let selection = session.selection();
        let names = selection.as_ref().and_then(|selection| selection.target.object_names())
            .filter(|(owner, _)| *owner == Sheet(at.0, at.1)).map(|(_, names)| names.to_vec()).unwrap_or_default();
        listed.with(|listed| match listed {
            Listed::Objects(objects) => objects.iter().enumerate()
                .filter(|(_, (_, name, _))| names.contains(name)).map(|(at, _)| at).collect(),
            Listed::Words(_) => Vec::new(),
        })
    });
    let body = move |room: Room| listed.with(|listed| match listed {
        Listed::Words(text) => vec![pane_form::words("words", text.clone(), room, room.top)],
        Listed::Objects(objects) => {
            let chosen = chosen.get();
            vec![Control {
                items: objects.iter().map(|(_, _, label)| vec![label.clone()]).collect(),
                names: objects.iter().map(|(_, name, _)| name.clone()).collect(),
                row_marks: objects.iter().enumerate().map(|(at, (_, name, _))| {
                    vec![mark("data-object-name", name), mark("aria-pressed", chosen.contains(&at).to_string())]
                }).collect(),
                value: Value::Rows(chosen),
                ..Control::new("objects", Kind::List { columns: Vec::new(), choose: Choose::Extended, marks: false },
                    Place { x: room.left, y: room.top, w: room.width, h: room.height })
            }]
        }
    });
    let on_event = move |event: Event| {
        let Event::Changed { value: Value::Rows(rows), .. } = event else { return };
        let before = chosen.get_untracked();
        // One row is that object alone. With Ctrl or Shift the rows that changed join or leave.
        let alone = <[usize; 1]>::try_from(rows.clone()).ok();
        let changes: Vec<(usize, bool)> = match alone {
            Some([row]) => vec![(row, false)],
            None => rows.iter().filter(|row| !before.contains(row)).chain(before.iter().filter(|row| !rows.contains(row)))
                .map(|row| (*row, true)).collect(),
        };
        let mut ran = false;
        for (row, more) in changes {
            let Some(target) = listed.with_untracked(|listed| match listed {
                Listed::Objects(objects) => objects.get(row).map(|object| object.0.clone()),
                Listed::Words(_) => None,
            }) else { continue };
            ran |= session.run(&Invocation {
                command: CommandId::new("grid.select-object"),
                args: serde_json::json!((&target, more)),
            }).is_ok();
        }
        if ran && let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() {
            let _ = grid.focus();
        }
    };
    let close = Callback::new(move |()| {
        let _ = session.run(&Invocation { command: CommandId::new(VISIBILITY), args: false.into() });
    });
    pane_form::pane(session, Pane { component: "selection-pane", title: "Selection Pane", close, dropped: None }, body, on_event, |_, _| false)
}
