//! Pointer resizing for worksheet row and column dividers.
use calc_skin::{Batch, Change, ModelChange, Refusal, Selection, SourceRef, Stamp};
use dna_kit::{InputMode, Invocation, Live, Session, commands::CommandId};
use leptos::{ev::PointerEvent, prelude::*, wasm_bindgen::JsCast, web_sys::Element};

#[derive(Clone)]
struct Drag {
    pointer: i32,
    rows: bool,
    index: u32,
    origin: i32,
    extent: f64,
    scale: f64,
    cursor: (i32, i32),
    stamp: Stamp,
    selection: Selection,
}

impl Drag {
    fn delta(&self) -> i32 {
        let coordinate = if self.rows {
            self.cursor.1
        } else {
            self.cursor.0
        };
        coordinate.saturating_sub(self.origin)
    }

    fn size(&self) -> (f64, f64) {
        let pixels = ((self.extent + f64::from(self.delta())) / self.scale)
            .round()
            .max(0.0);
        if pixels < 3.0 {
            (0.0, 0.0)
        } else if self.rows {
            let points = (pixels * 0.75).min(409.0);
            (points, (points / 0.75).floor() * self.scale)
        } else {
            let chars = ((pixels - 5.0) / 7.0).clamp(1.0, 255.0);
            (chars, (chars * 7.0 + 5.0).round() * self.scale)
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Resize(RwSignal<Option<Drag>>);

pub(crate) fn begin(session: Session, event: PointerEvent, rows: bool, index: u32, reveal: bool) {
    if event.button() != 0
        || event.pointer_type() != "mouse"
        || session.mode() != InputMode::Ready
        || session
            .summary()
            .is_some_and(|summary| summary.capabilities.read_only)
        || session.local::<Resize>().0.get_untracked().is_some()
    {
        return;
    }
    let (Some(stamp), Some(selection)) = (session.stamp(), session.selection()) else {
        return;
    };
    let Some(handle) = event
        .current_target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return;
    };
    let Some(heading) = handle.parent_element() else {
        return;
    };
    let bounds = heading.get_bounding_client_rect();
    let extent = if reveal {
        0.0
    } else if rows {
        bounds.height()
    } else {
        bounds.width()
    };
    let scale = match session.worksheet_geometry() {
        Live::Ready(answer) => {
            let zoom = super::worksheet_display_zoom(answer.body.zoom);
            if rows { zoom } else { zoom * super::column_display_scale(answer.body.show_formulas) }
        }
        _ => 1.0,
    };
    let cursor = (event.client_x(), event.client_y());
    let pointer = event.pointer_id();
    if handle.set_pointer_capture(pointer).is_err() {
        return;
    }
    session.local::<Resize>().0.set(Some(Drag {
        pointer,
        rows,
        index,
        origin: if rows { cursor.1 } else { cursor.0 },
        extent,
        scale,
        cursor,
        stamp,
        selection,
    }));
}

pub(crate) fn update(session: Session, event: PointerEvent) {
    let state = session.local::<Resize>().0;
    if let Some(mut drag) = state
        .get_untracked()
        .filter(|drag| drag.pointer == event.pointer_id())
    {
        drag.cursor = (event.client_x(), event.client_y());
        state.set(Some(drag));
    }
}

pub(crate) fn cancel(session: Session, event: PointerEvent) {
    let state = session.local::<Resize>().0;
    if state
        .get_untracked()
        .is_some_and(|drag| drag.pointer == event.pointer_id())
    {
        state.set(None);
    }
}

pub(crate) fn cancel_active(session: Session) -> bool {
    session.local::<Resize>().0.try_update(Option::take).flatten().is_some()
}

pub(crate) fn finish(session: Session, event: PointerEvent) {
    let state = session.local::<Resize>().0;
    let Some(mut drag) = state
        .get_untracked()
        .filter(|drag| drag.pointer == event.pointer_id())
    else {
        return;
    };
    state.set(None);
    drag.cursor = (event.client_x(), event.client_y());
    if drag.delta().unsigned_abs() < 2
        || session.stamp() != Some(drag.stamp)
        || session.selection().as_ref() != Some(&drag.selection)
    {
        return;
    }
    let (size, _) = drag.size();
    if drag.extent == 0.0 && size == 0.0 {
        return;
    }
    let _ = session.run(&Invocation {
        command: CommandId::new("grid.resize-axis"),
        args: serde_json::json!([drag.rows, drag.index, size]),
    });
}

pub(crate) fn commit(session: Session, invocation: &Invocation) -> Result<(), String> {
    let (rows, index, size) = serde_json::from_value::<(bool, u32, f64)>(invocation.args.clone())
        .map_err(|_| "Choose a worksheet divider and size.")?;
    let last_axis = if rows {
        super::LAST_ROW
    } else {
        super::LAST_COLUMN
    };
    if !(1..=last_axis).contains(&index) {
        return Err("Choose a worksheet divider.".into());
    }
    if !rows
        && !matches!(session.worksheet_geometry(), Live::Ready(answer) if answer.body.default_digit_px == 7.0)
    {
        session.refuse(Refusal::NotModelled {
            owner: "dc-s2xup".into(),
            what: "Column divider resizing with this worksheet font".into(),
        });
        return Ok(());
    }
    let (Some(selection), Some(stamp)) = (session.selection(), session.stamp()) else {
        return Err("Select worksheet cells first.".into());
    };
    let SourceRef::Cells { sheet, areas } = selection.target else {
        return Err("Select worksheet cells first.".into());
    };
    let calc_skin::grid::Area(first, last) =
        super::autofit::divider_area(sheet, &areas, rows, index);
    let band = if rows {
        (first.2, last.2)
    } else {
        (first.3, last.3)
    };
    let change = ModelChange::SetAxisSize {
        sheet,
        rows,
        bands: vec![band],
        size,
    };
    session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(if rows { "Row Height" } else { "Column Width" }.into()),
        changes: vec![Change::Model(change)],
    });
    Ok(())
}

pub(crate) fn tooltip(session: Session) -> impl IntoView {
    let state = session.local::<Resize>().0;
    move || {
        state.get().and_then(|drag| {
            if drag.delta().unsigned_abs() < 2 {
                return None;
            }
            let (size, pixels) = drag.size();
            let label = if drag.rows { "Height" } else { "Width" };
            let left = format!("{}px", drag.cursor.0.saturating_add(10));
            let top = format!("{}px", drag.cursor.1.saturating_add(10));
            Some(view! {
                <span class="dna-axis-resize-tooltip" data-dnacalc="resize-preview" role="status"
                    style:left=left style:top=top>
                    {format!("{label} {size:.2} ({pixels:.0} pixels)")}
                </span>
            })
        })
    }
}
