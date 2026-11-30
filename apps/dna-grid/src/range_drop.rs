//! The choices presented after a right-button range drop.

use crate::worksheet_menu::{self, focus_item};
use calc_skin::grid::Area;
use calc_skin::{InsertShift, ModelChange, PasteContents, PastePart, Refusal, Stamp, ViewId};
use dna_kit::{Invocation, Session, ViewCommand, commands::CommandId};
use leptos::{ev::PointerEvent, prelude::*, wasm_bindgen::JsCast, web_sys::Element};

const COMPONENT: &str = "range-drop-menu";

#[derive(Clone, Copy)]
enum Choice {
    Transfer { copy: bool },
    Insert { shift: InsertShift, copy: bool },
    Values,
    Formats,
    Link,
    Hyperlink,
}

const CHOICES: [(Choice, &str, &str); 10] = [
    (
        Choice::Transfer { copy: false },
        "grid.drop-range-move",
        "Move Here",
    ),
    (
        Choice::Transfer { copy: true },
        "grid.drop-range-copy",
        "Copy Here",
    ),
    (
        Choice::Values,
        "grid.drop-range-values",
        "Copy Here as Values Only",
    ),
    (
        Choice::Formats,
        "grid.drop-range-formats",
        "Copy Here as Formats Only",
    ),
    (Choice::Link, "grid.drop-range-link", "Link Here"),
    (
        Choice::Hyperlink,
        "grid.drop-range-hyperlink",
        "Create Hyperlink Here",
    ),
    (
        Choice::Insert {
            shift: InsertShift::Down,
            copy: false,
        },
        "grid.drop-range-move-down",
        "Shift Down and Move",
    ),
    (
        Choice::Insert {
            shift: InsertShift::Right,
            copy: false,
        },
        "grid.drop-range-move-right",
        "Shift Right and Move",
    ),
    (
        Choice::Insert {
            shift: InsertShift::Down,
            copy: true,
        },
        "grid.drop-range-copy-down",
        "Shift Down and Copy",
    ),
    (
        Choice::Insert {
            shift: InsertShift::Right,
            copy: true,
        },
        "grid.drop-range-copy-right",
        "Shift Right and Copy",
    ),
];

#[derive(Clone, Copy)]
struct Drop {
    from: Area,
    to: Area,
    stamp: Stamp,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
struct Menu(RwSignal<Option<Drop>>);

pub(super) fn open(session: Session, from: Area, to: Area, event: &PointerEvent) {
    let Some(stamp) = session.stamp() else {
        return;
    };
    session.local::<Menu>().0.set(Some(Drop {
        from,
        to,
        stamp,
        x: event.client_x(),
        y: event.client_y(),
    }));
}

pub(super) fn is_open(session: Session) -> bool {
    session.local::<Menu>().0.get_untracked().is_some()
}

fn take(session: Session) -> Option<Drop> {
    let target = session
        .local::<Menu>()
        .0
        .try_update(Option::take)
        .flatten()?;
    super::fill_handle::focus_grid(session);
    Some(target)
}

pub(super) fn cancel(session: Session) -> bool {
    take(session).is_some()
}

pub(super) fn outside(session: Session, event: &PointerEvent) {
    if !is_open(session) {
        return;
    }
    let inside = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| {
            element
                .closest("[data-dnacalc=range-drop-menu]")
                .ok()
                .flatten()
        })
        .is_some();
    if !inside {
        cancel(session);
    }
}

fn choose(session: Session, choice: Choice) -> Result<(), String> {
    let target = take(session).ok_or("Drag the selection to a worksheet destination first.")?;
    if session.stamp() != Some(target.stamp) {
        return Err("The worksheet changed. Drag the selection again.".into());
    }
    let (id, args) = match choice {
        Choice::Transfer { copy } => (
            if copy {
                "grid.copy-range"
            } else {
                "grid.move-range"
            },
            serde_json::json!({ "from": target.from, "to": target.to }),
        ),
        Choice::Insert { shift, copy } => (
            "grid.insert-range",
            serde_json::json!({ "from": target.from, "to": target.to, "shift": shift, "copy": copy }),
        ),
        Choice::Values => {
            return copy_contents(session, target, "Copy Values", PasteContents::Values);
        }
        Choice::Formats => {
            return copy_contents(
                session,
                target,
                "Copy Formats",
                PasteContents::Special {
                    part: PastePart::Formats,
                    transpose: false,
                    skip_blanks: false,
                    arithmetic: None,
                },
            );
        }
        Choice::Link => return copy_contents(session, target, "Link Cells", PasteContents::Link),
        Choice::Hyperlink => {
            session.refuse(Refusal::NotModelled {
                owner: "dc-s2xup".into(),
                what: "Creating a hyperlink from the right-drag menu".into(),
            });
            return Ok(());
        }
    };
    let _ = session.run(&Invocation {
        command: CommandId::new(id),
        args,
    });
    Ok(())
}

fn copy_contents(
    session: Session,
    target: Drop,
    label: &str,
    contents: PasteContents,
) -> Result<(), String> {
    let alert_before_overwriting = super::preferences::overwrite_alert(session).enabled();
    let batch = super::range_batch(session, label, "Select one worksheet range.", |_| {
        ModelChange::CopyRangeContents {
            from: target.from,
            to: target.to,
            contents,
            alert_before_overwriting,
        }
    })?;
    session.submit(batch);
    Ok(())
}

fn focused_choice() -> Option<usize> {
    let command = document().active_element()?.get_attribute("data-command")?;
    CHOICES.iter().position(|(_, id, _)| *id == command)
}

pub(super) fn commands(view: &ViewId, session: Session) -> Vec<ViewCommand> {
    let mut commands: Vec<_> = CHOICES
        .into_iter()
        .map(|(action, id, label)| {
            ViewCommand::new(view, id, label, &[], move |_| choose(session, action))
                .when("mode:ready && writable")
        })
        .collect();
    commands.push(
        ViewCommand::new(
            view,
            "grid.apply-range-drop-choice",
            "Apply Range Drop Choice",
            &["Enter", "Space"],
            move |_| {
                if let Some(index) = focused_choice() {
                    choose(session, CHOICES[index].0)
                } else {
                    Ok(())
                }
            },
        )
        .when("mode:ready && writable")
        .in_component(COMPONENT),
    );
    commands.extend(
        [
            (
                "grid.focus-next-range-drop-choice",
                "Next Range Drop Choice",
                "ArrowDown",
                1,
            ),
            (
                "grid.focus-previous-range-drop-choice",
                "Previous Range Drop Choice",
                "ArrowUp",
                CHOICES.len() - 1,
            ),
        ]
        .map(|(id, label, key, step)| {
            ViewCommand::new(view, id, label, &[key], move |_| {
                if is_open(session) {
                    let next = focused_choice().map_or(0, |index| (index + step) % CHOICES.len());
                    focus_item(CHOICES[next].1);
                }
                Ok(())
            })
            .when("mode:ready")
            .in_component(COMPONENT)
        }),
    );
    commands
}

pub(super) fn view(session: Session) -> impl IntoView {
    let menu = session.local::<Menu>().0;
    Effect::new(move |_| {
        if menu.get().is_some() {
            request_animation_frame(move || {
                if menu.try_get_untracked().flatten().is_some() {
                    focus_item(CHOICES[0].1);
                }
            });
        }
    });
    move || {
        menu.get().map(|target| {
            worksheet_menu::panel(
                session,
                COMPONENT,
                "Range Drop",
                target.x,
                target.y,
                "20rem",
                CHOICES.into_iter().map(|(_, id, label)| (id, label)),
            )
        })
    }
}
