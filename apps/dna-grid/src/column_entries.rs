//! Worksheet entry choices for the active cell.

use calc_skin::{
    Batch, Change, Coverage, ModelChange, RawValue, Stamp, ViewId,
    grid::{Area, Key},
    query,
};
use dna_kit::{InputMode, Invocation, Seam, Session, ViewCommand, commands::CommandId};
use leptos::{
    ev::PointerEvent,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{Element, HtmlElement},
};

const COMPONENT: &str = "column-entry-list";
const APPLY: &str = "grid.apply-column-entry";
const PICKER_ID: &str = "dna-column-entry-list";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Request {
    sequence: u64,
    stamp: Stamp,
    at: Key,
}

impl Request {
    fn current(self, session: Session) -> bool {
        session.stamp() == Some(self.stamp)
            && session.active() == Some(self.at)
            && session.mode() == InputMode::Ready
            && matches!(session.seam(), Seam::Idle)
    }
}

#[derive(Clone)]
struct List {
    request: Request,
    choices: query::ColumnEntryChoices,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
struct Picker {
    sequence: RwSignal<u64>,
    pending: RwSignal<Option<Request>>,
    list: RwSignal<Option<List>>,
    selected: RwSignal<usize>,
}

impl Picker {
    fn discard(self) {
        self.pending.set(None);
        self.list.set(None);
    }
}

pub(super) fn cancel(session: Session) -> bool {
    let picker = session.local::<Picker>();
    let pending = picker.pending.try_update(Option::take).flatten().is_some();
    let open = picker.list.try_update(Option::take).flatten().is_some();
    if open {
        super::worksheet_menu::focus_grid(session);
    }
    pending || open
}

pub(super) fn outside(session: Session, event: &PointerEvent) {
    let picker = session.local::<Picker>();
    let inside = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| {
            element
                .closest("[data-dnacalc=column-entry-list]")
                .ok()
                .flatten()
        })
        .is_some();
    if !inside {
        picker.discard();
    }
}

fn open(session: Session) -> Result<(), String> {
    let at = session.active().ok_or("Select a worksheet cell first.")?;
    let stamp = session.stamp().ok_or("The worksheet is unavailable.")?;
    let grid = session
        .local::<super::autofit::GridElement>()
        .0
        .get_untracked()
        .ok_or("Open the worksheet first.")?;
    let cell = grid
        .query_selector("td.dna-active")
        .ok()
        .flatten()
        .ok_or("The selected cell is outside the viewport.")?;
    let bounds = cell.get_bounding_client_rect();
    let (x, y) = (bounds.left().round() as i32, bounds.bottom().round() as i32);
    let picker = session.local::<Picker>();
    picker.discard();
    let sequence = picker
        .sequence
        .try_update(|sequence| {
            *sequence = sequence.wrapping_add(1);
            *sequence
        })
        .ok_or("The worksheet is unavailable.")?;
    let request = Request {
        sequence,
        stamp,
        at,
    };
    picker.pending.set(Some(request));
    session.ask_once(
        query::ColumnEntries {
            at,
            use_validation: true,
        },
        move |result| {
            if picker.pending.try_get_untracked().flatten() != Some(request) {
                return;
            }
            picker.pending.set(None);
            if !request.current(session) {
                return;
            }
            match result {
                Ok(answer)
                    if answer.coverage == Coverage::Complete && !answer.body.entries.is_empty() =>
                {
                    picker.selected.set(0);
                    picker.list.set(Some(List {
                        request,
                        choices: answer.body,
                        x,
                        y,
                    }));
                }
                Ok(_) => {}
                Err(reason) => session.refuse(reason),
            }
        },
    );
    Ok(())
}

fn apply(session: Session, invocation: &Invocation) -> Result<(), String> {
    let picker = session.local::<Picker>();
    let Some(list) = picker.list.try_update(Option::take).flatten() else {
        return Ok(());
    };
    super::worksheet_menu::focus_grid(session);
    if !list.request.current(session) {
        return Err("The worksheet changed. Open the drop-down list again.".into());
    }
    let selected = invocation
        .args
        .as_u64()
        .and_then(|index| usize::try_from(index).ok())
        .unwrap_or_else(|| picker.selected.get_untracked());
    let Some(value) = list.choices.entries.into_iter().nth(selected) else {
        return Ok(());
    };
    let Request { at, stamp, .. } = list.request;
    session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Pick Cell Entry".into()),
        changes: vec![Change::Model(ModelChange::EnterLiteral {
            at,
            areas: vec![Area(at, at)],
            value,
        })],
    });
    Ok(())
}

fn option_id(index: usize) -> String {
    format!("{PICKER_ID}-{index}")
}

fn select(session: Session, offset: isize) {
    let picker = session.local::<Picker>();
    let len = picker
        .list
        .with_untracked(|list| list.as_ref().map_or(0, |list| list.choices.entries.len()));
    if len == 0 {
        return;
    }
    let next = picker
        .selected
        .get_untracked()
        .saturating_add_signed(offset)
        .min(len - 1);
    picker.selected.set(next);
    if let Some(option) = document().get_element_by_id(&option_id(next)) {
        option.scroll_into_view_with_bool(offset < 0);
    }
}

pub(super) fn commands(view: &ViewId, session: Session) -> Vec<ViewCommand> {
    let mut commands = vec![
        ViewCommand::new(
            view,
            "grid.open-column-entry-list",
            "Pick From Drop-down List",
            &["Alt+ArrowDown"],
            move |_| open(session),
        )
        .when("mode:ready && writable"),
        ViewCommand::new(
            view,
            APPLY,
            "Pick Cell Entry",
            &["Enter", "Space"],
            move |invocation| apply(session, invocation),
        )
        .when("mode:ready && writable")
        .in_component(COMPONENT),
    ];
    commands.extend(
        [
            ("grid.next-column-entry", "Next Cell Entry", "ArrowDown", 1),
            (
                "grid.previous-column-entry",
                "Previous Cell Entry",
                "ArrowUp",
                -1,
            ),
            (
                "grid.first-column-entry",
                "First Cell Entry",
                "Home",
                isize::MIN,
            ),
            (
                "grid.last-column-entry",
                "Last Cell Entry",
                "End",
                isize::MAX,
            ),
        ]
        .map(|(id, label, key, offset)| {
            ViewCommand::new(view, id, label, &[key], move |_| {
                select(session, offset);
                Ok(())
            })
            .when("mode:ready")
            .in_component(COMPONENT)
        }),
    );
    commands
}

pub(super) fn view(session: Session) -> impl IntoView {
    let picker = session.local::<Picker>();
    Effect::new(move |_| {
        let pending = picker.pending.get();
        let open = picker
            .list
            .with(|list| list.as_ref().map(|list| list.request));
        if pending
            .or(open)
            .is_some_and(|request| !request.current(session))
        {
            picker.discard();
        }
    });
    Effect::new(move |_| {
        if picker.list.with(Option::is_some) {
            request_animation_frame(move || {
                if let Some(list) = document()
                    .get_element_by_id(PICKER_ID)
                    .and_then(|element| element.dyn_into::<HtmlElement>().ok())
                {
                    let _ = list.focus();
                }
            });
        }
    });
    move || {
        picker.list.get().map(|list| {
            let List { choices, x, y, .. } = list;
            let label = if choices.validation {
                "Data Validation List"
            } else {
                "Pick From Drop-down List"
            };
            let options = choices
                .entries
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    let label = if value == RawValue::Blank {
                        "Blank".into()
                    } else {
                        value.display()
                    };
                    view! {
                        <button type="button" role="option" tabindex="-1" id=option_id(index)
                            aria-selected=move || (picker.selected.get() == index).to_string()
                            on:click=move |_| { let _ = session.run(&Invocation {
                                command: CommandId::new(APPLY), args: serde_json::json!(index),
                            }); }>{label}</button>
                    }
                })
                .collect_view();
            view! {
                <div id=PICKER_ID class="dna-worksheet-menu dna-column-entry-list"
                    role="listbox" aria-label=label tabindex="0"
                    aria-activedescendant=move || option_id(picker.selected.get())
                    data-dnacalc=COMPONENT data-dna-key-component=COMPONENT
                    style:left=format!("clamp(0px, {x}px, max(0px, calc(100vw - 12rem)))")
                    style:top=format!("clamp(0px, {y}px, max(0px, calc(100vh - 16rem)))")>
                    {options}
                </div>
            }
        })
    }
}
