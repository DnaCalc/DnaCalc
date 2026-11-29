//! Worksheet chart frames taken from the workbook's object query.

use calc_skin::grid::{Area, Sheet};
use calc_skin::metrics::GridMetrics;
use calc_skin::{ChartObject, ObjectCorner, ObjectFrame, Selection, SourceRef, query};
use dna_kit::{InputMode, Invocation, Session, commands::CommandId};
use leptos::prelude::*;
use std::collections::BTreeSet;

pub(super) fn select(session: Session, invocation: &Invocation) -> Result<(), String> {
    if !matches!(session.mode(), InputMode::Ready | InputMode::Object) {
        return Err("Finish the current worksheet interaction first.".into());
    }
    let (target, toggle): (SourceRef, bool) = serde_json::from_value::<SourceRef>(invocation.args.clone())
        .map(|target| (target, false))
        .or_else(|_| serde_json::from_value(invocation.args.clone()))
        .map_err(|_| "Choose a worksheet chart.")?;
    let SourceRef::Object { sheet, name } = target else {
        return Err("Choose a worksheet chart.".into());
    };
    let active = session.active().filter(|at| Sheet(at.0, at.1) == sheet)
        .ok_or("Open the chart's worksheet first.")?;
    let mut names = session.selection()
        .and_then(|current| {
            let (owner, names) = current.target.object_names()?;
            (toggle && owner == sheet).then(|| names.to_vec())
        })
        .unwrap_or_default();
    if let Some(index) = names.iter().position(|selected| selected == &name) {
        names.remove(index);
    } else {
        names.push(name);
    }
    let Some(target) = object_selection(sheet, names) else {
        session.select_cell(active);
        return Ok(());
    };
    session.select(Selection {
        seq: 0,
        target,
        active: Some(active),
        grouped: Vec::new(),
        item: None,
    });
    Ok(())
}

fn object_selection(sheet: Sheet, names: Vec<String>) -> Option<SourceRef> {
    match names.as_slice() {
        [] => None,
        [name] => Some(SourceRef::Object { sheet, name: name.clone() }),
        _ => Some(SourceRef::Objects { sheet, names }),
    }
}

#[derive(Clone, Copy)]
pub(super) enum Traversal {
    First,
    Next,
    Previous,
    All,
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
            Traversal::Next | Traversal::Previous | Traversal::All => {
                session.mode() == InputMode::Object
                    && current.target.object_names().is_some_and(|(owner, _)| owner == sheet)
            }
        };
        if !can_traverse {
            return;
        }
        match answer {
            Ok(answer) => {
                let charts = answer.body.charts;
                let target = match direction {
                    Traversal::First => charts.first().map(|chart| chart.source.clone()),
                    Traversal::All => {
                        let names: Vec<_> = charts.iter().filter_map(|chart| match &chart.source {
                            SourceRef::Object { sheet: owner, name } if *owner == sheet => Some(name.clone()),
                            _ => None,
                        }).collect();
                        object_selection(sheet, names)
                    }
                    Traversal::Next | Traversal::Previous => current.target.object_names()
                        .and_then(|(_, names)| names.last())
                        .and_then(|last| charts.iter().position(|chart| {
                            matches!(&chart.source, SourceRef::Object { name, .. } if name == last)
                        }))
                        .map(|index| {
                            let step = if matches!(direction, Traversal::Next) { 1 } else { charts.len() - 1 };
                            charts[(index + step) % charts.len()].source.clone()
                        }),
                };
                if let Some(target) = target {
                    current.target = target;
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

pub(super) struct Viewport<'a> {
    pub page: Area,
    pub layout: &'a GridMetrics,
    pub column_scale: f64,
    pub frozen_rows: u32,
    pub frozen_columns: u32,
    pub scroll: RwSignal<(i32, i32)>,
}

#[derive(Clone, Copy)]
struct PaneAxis {
    origin: f64,
    extent: f64,
    offset: f64,
    frozen: bool,
}

impl PaneAxis {
    // Only the contents of a scrolling pane move inside its visible clip.
    fn scroll(self, position: i32) -> f64 {
        if self.frozen { 0.0 } else { f64::from(position) }
    }
}

fn pane_axes(
    first: u32,
    last: u32,
    frozen: u32,
    heading: f64,
    at: impl Fn(u32) -> f64,
) -> Vec<PaneAxis> {
    let pinned_extent = at(frozen + 1);
    let mut panes = Vec::with_capacity(2);
    if pinned_extent > 0.0 {
        panes.push(PaneAxis { origin: 0.0, extent: pinned_extent, offset: heading, frozen: true });
    }
    let origin = at(first.max(frozen + 1));
    let extent = at(last + 1) - origin;
    if extent > 0.0 {
        panes.push(PaneAxis { origin, extent, offset: heading + pinned_extent, frozen: false });
    }
    panes
}

fn pixels(length: f64) -> String {
    format!("{length}px")
}

pub(super) fn layer(
    session: Session,
    focus: NodeRef<leptos::html::Div>,
    viewport: Viewport<'_>,
    charts: Vec<ChartObject>,
) -> AnyView {
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll } = viewport;
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w,
        |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let charts: Vec<_> = charts.into_iter().filter_map(|chart| {
        let bounds @ (x, y, width, height) = frame(chart.frame, layout, column_scale);
        ([x, y, width, height].iter().all(|value| value.is_finite())
            && width > 0.0 && height > 0.0).then_some((chart, bounds))
    }).collect();
    let mut named = BTreeSet::new();
    let mut panes = Vec::new();
    for row in rows {
        for &column in &columns {
            let pane = match (row.frozen, column.frozen) {
                (true, true) => "corner",
                (true, false) => "top",
                (false, true) => "left",
                (false, false) => "body",
            };
            let fragments: Vec<_> = charts.iter().filter_map(|(chart, bounds)| {
                let (x, y, width, height) = *bounds;
                let SourceRef::Object { sheet, name } = &chart.source else { return None };
                let (sheet, selected) = (*sheet, name.clone());
                let left = x - column.origin;
                let top = y - row.origin;
                if left >= column.extent || top >= row.extent || left + width <= 0.0 || top + height <= 0.0 {
                    return None;
                }
                // A chart remains one keyboard and screen reader target across clipped panes.
                let primary = named.insert(name.clone());
                let target = chart.source.clone();
                let label = chart.image.label.clone();
                let title = if chart.image.uses_saved_values {
                    format!("{label}. Uses saved chart data")
                } else {
                    label.clone()
                };
                Some(view! {
                    <button type="button" class="dna-sheet-chart" data-worksheet-chart=name.clone() title=title
                        aria-hidden=(!primary).then_some("true") tabindex=(!primary).then_some("-1")
                        aria-pressed=move || session.selection().is_some_and(|selection| {
                            selection.target.object_names()
                                .is_some_and(|(owner, names)| owner == sheet && names.contains(&selected))
                        }).to_string()
                        style:left=move || pixels(left - column.scroll(scroll.get().0))
                        style:top=move || pixels(top - row.scroll(scroll.get().1))
                        style:width=pixels(width) style:height=pixels(height)
                        on:click=move |event: leptos::ev::MouseEvent| {
                            if session.run(&Invocation {
                                command: CommandId::new("grid.select-object"),
                                args: serde_json::json!((&target, event.ctrl_key())),
                            }).is_ok() && let Some(grid) = focus.get_untracked() {
                                let _ = grid.focus();
                            }
                        }>
                        <img src=chart.image.data_url.clone() alt=label draggable="false"/>
                    </button>
                })
            }).collect();
            if fragments.is_empty() {
                continue;
            }
            panes.push(view! {
                <div class="dna-sheet-charts" data-object-pane=pane
                    style:left=move || pixels(column.offset + f64::from(scroll.get().0))
                    style:top=move || pixels(row.offset + f64::from(scroll.get().1))
                    style:width=move || pixels((column.extent - column.scroll(scroll.get().0)).max(0.0))
                    style:height=move || pixels((row.extent - row.scroll(scroll.get().1)).max(0.0))>
                    {fragments.collect_view()}
                </div>
            });
        }
    }
    panes.collect_view().into_any()
}
