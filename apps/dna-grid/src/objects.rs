//! Worksheet chart frames taken from the workbook's object query.

use calc_skin::grid::{Area, Sheet};
use calc_skin::metrics::GridMetrics;
use calc_skin::{ChartObject, ObjectCorner, ObjectFrame, Selection, SourceRef, query};
use dna_kit::{InputMode, Invocation, Session, commands::CommandId};
use leptos::prelude::*;

pub(super) fn select(session: Session, invocation: &Invocation) -> Result<(), String> {
    if !matches!(session.mode(), InputMode::Ready | InputMode::Object) {
        return Err("Finish the current worksheet interaction first.".into());
    }
    let target: SourceRef = serde_json::from_value(invocation.args.clone())
        .map_err(|_| "Choose a worksheet chart.")?;
    let SourceRef::Object { sheet, .. } = &target else {
        return Err("Choose a worksheet chart.".into());
    };
    let active = session.active().filter(|at| Sheet(at.0, at.1) == *sheet)
        .ok_or("Open the chart's worksheet first.")?;
    session.select(Selection {
        seq: 0,
        target,
        active: Some(active),
        grouped: Vec::new(),
        item: None,
    });
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Traversal {
    First,
    Next,
    Previous,
}

pub(super) fn traverse(session: Session, direction: Traversal) -> Result<(), String> {
    let selection = session.selection().ok_or("Select a worksheet cell first.")?;
    let active = selection.active.ok_or("Select a worksheet cell first.")?;
    let sheet = Sheet(active.0, active.1);
    let stamp = session.stamp().ok_or("Open the chart's workbook first.")?;
    let view = session.view();
    session.ask_once(query::Objects { sheet }, move |answer| {
        if session.view() != view
            || !session.stamp().is_some_and(|current| current.workbook == stamp.workbook && current.model == stamp.model)
        {
            return;
        }
        let Some(mut current) = session.selection() else { return };
        if current.active != Some(active) {
            return;
        }
        let can_traverse = match direction {
            Traversal::First => current.target == selection.target && session.mode() == InputMode::Ready,
            Traversal::Next | Traversal::Previous => {
                session.mode() == InputMode::Object
                    && matches!(current.target, SourceRef::Object { sheet: current_sheet, .. } if current_sheet == sheet)
            }
        };
        if !can_traverse {
            return;
        }
        match answer {
            Ok(answer) => {
                let charts = answer.body.charts;
                let chart = match direction {
                    Traversal::First => charts.first(),
                    Traversal::Next | Traversal::Previous => charts.iter()
                        .position(|chart| chart.source == current.target)
                        .map(|index| {
                            let step = if matches!(direction, Traversal::Next) { 1 } else { charts.len() - 1 };
                            &charts[(index + step) % charts.len()]
                        }),
                };
                if let Some(chart) = chart {
                    current.target = chart.source.clone();
                    current.grouped.clear();
                    current.item = None;
                    session.select(current);
                }
            }
            Err(reason) => session.refuse(reason),
        }
    });
    Ok(())
}

fn frame(rectangle: ObjectFrame, layout: &GridMetrics, column_scale: f64) -> (f64, f64, f64, f64) {
    let corner = |corner: ObjectCorner| {
        (
            layout.col_start(corner.cell.3) * column_scale + corner.dx * layout.scale,
            layout.row_start(corner.cell.2) + corner.dy * layout.scale,
        )
    };
    match rectangle {
        ObjectFrame::Cells { from, to } => {
            let (x, y) = corner(from);
            let (right, bottom) = corner(to);
            (x, y, right - x, bottom - y)
        }
        ObjectFrame::Sized { from, width, height } => {
            let (x, y) = corner(from);
            (x, y, width * layout.scale, height * layout.scale)
        }
        ObjectFrame::Absolute { x, y, width, height } => {
            let scale = layout.scale;
            (x * scale, y * scale, width * scale, height * scale)
        }
    }
}

pub(super) fn layer(
    session: Session,
    focus: NodeRef<leptos::html::Div>,
    page: Area,
    layout: &GridMetrics,
    column_scale: f64,
    charts: Vec<ChartObject>,
) -> AnyView {
    let Area(first, last) = page;
    let origin_x = layout.col_start(first.3) * column_scale;
    let origin_y = layout.row_start(first.2);
    let visible_width = layout.col_start(last.3 + 1) * column_scale - origin_x;
    let visible_height = layout.row_start(last.2 + 1) - origin_y;
    let pixels = |length: f64| format!("{length}px");
    let charts = charts.into_iter().filter_map(|chart| {
        let SourceRef::Object { name, .. } = &chart.source else { return None };
        let (x, y, width, height) = frame(chart.frame, layout, column_scale);
        let left = x - origin_x;
        let top = y - origin_y;
        if ![left, top, width, height].iter().all(|value| value.is_finite())
            || width <= 0.0 || height <= 0.0 || left >= visible_width || top >= visible_height
            || left + width <= 0.0 || top + height <= 0.0
        {
            return None;
        }
        let name = name.clone();
        let selected = chart.source.clone();
        let target = chart.source;
        let label = chart.image.label;
        let title = if chart.image.uses_saved_values {
            format!("{label}. Uses saved chart data")
        } else {
            label.clone()
        };
        Some(view! {
            <button type="button" class="dna-sheet-chart" data-worksheet-chart=name title=title
                aria-pressed=move || session.selection().is_some_and(|selection| selection.target == selected).to_string()
                style:left=pixels(left) style:top=pixels(top)
                style:width=pixels(width) style:height=pixels(height)
                on:click=move |_| {
                    if session.run(&Invocation {
                        command: CommandId::new("grid.select-object"),
                        args: serde_json::json!(target),
                    }).is_ok() && let Some(grid) = focus.get_untracked() {
                        let _ = grid.focus();
                    }
                }>
                <img src=chart.image.data_url alt=label draggable="false"/>
            </button>
        })
    }).collect_view();
    view! {
        <div class="dna-sheet-charts" style:left=pixels(layout.header_w) style:top=pixels(layout.header_h)>
            {charts}
        </div>
    }.into_any()
}
