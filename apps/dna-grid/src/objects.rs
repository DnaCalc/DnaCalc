//! Worksheet frames taken from the workbook's object query.

use calc_skin::grid::{Area, Sheet};
use calc_skin::metrics::GridMetrics;
use calc_skin::{
    Batch, Budget, Change, DrawingKind, ModelChange, ObjectCorner, ObjectFrame, RawValue, Selection, SourceRef,
    WorksheetObjects, query,
};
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
        .map_err(|_| "Choose a worksheet object.")?;
    let SourceRef::Object { sheet, name } = target else {
        return Err("Choose a worksheet object.".into());
    };
    let active = session.active().filter(|at| Sheet(at.0, at.1) == sheet)
        .ok_or("Open the object's worksheet first.")?;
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
    let stamp = session.stamp().ok_or("Open the object's workbook first.")?;
    let view = session.view();
    // Tab and Shift+Tab wait for this answer, and the answer draws every chart: a page's
    // 100 ms wall-clock budget refused it on a loaded machine (dc-zcrao).
    let budget = Budget { cells: 4096, nodes: 4096, edges: 4096, bytes: 4 * 1024 * 1024, millis: 2_000 };
    session.ask_once_with_budget(query::Objects { sheet }, budget, move |answer| {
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
                let objects = paintable(answer.body, sheet);
                let target = match direction {
                    Traversal::First => objects.first().map(|object| object.source.clone()),
                    Traversal::All => {
                        let names: Vec<_> = objects.iter().filter_map(|object| match &object.source {
                            SourceRef::Object { sheet: owner, name } if *owner == sheet => Some(name.clone()),
                            _ => None,
                        }).collect();
                        object_selection(sheet, names)
                    }
                    Traversal::Next | Traversal::Previous => current.target.object_names()
                        .and_then(|(_, names)| names.last())
                        .and_then(|last| objects.iter().position(|object| {
                            matches!(&object.source, SourceRef::Object { name, .. } if name == last)
                        }))
                        .map(|index| {
                            let step = if matches!(direction, Traversal::Next) { 1 } else { objects.len() - 1 };
                            objects[(index + step) % objects.len()].source.clone()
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

pub(super) fn frame(rectangle: ObjectFrame, layout: &GridMetrics, column_scale: f64) -> (f64, f64, f64, f64) {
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

#[derive(Clone, Copy)]
struct PictureStyle {
    crop: [i64; 4],
    degrees: f64,
    flip_horizontal: bool,
    flip_vertical: bool,
}

struct PaintedObject {
    source: SourceRef,
    bounds: ObjectFrame,
    description: String,
    title: String,
    visual: Visual,
}

#[derive(Clone, Copy)]
struct Checkbox {
    id: u32,
    checked: bool,
}

enum Visual {
    Image { url: String, picture: Option<PictureStyle> },
    Checkbox(Checkbox),
}

impl Visual {
    fn picture(&self) -> Option<PictureStyle> {
        match self {
            Self::Image { picture, .. } => *picture,
            Self::Checkbox(_) => None,
        }
    }

    fn checkbox(&self) -> Option<Checkbox> {
        match self {
            Self::Checkbox(checkbox) => Some(*checkbox),
            Self::Image { .. } => None,
        }
    }
}

pub(super) fn toggle_checkbox(session: Session, invocation: &Invocation) -> Result<(), String> {
    let (sheet, id): (Sheet, u32) = serde_json::from_value(invocation.args.clone())
        .map_err(|_| "Choose a worksheet checkbox.")?;
    if !session.active().is_some_and(|at| Sheet(at.0, at.1) == sheet) {
        return Err("Open the checkbox's worksheet first.".into());
    }
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Toggle linked checkbox".into()),
        changes: vec![Change::Model(ModelChange::ToggleLinkedCheckbox { sheet, id })],
    });
    Ok(())
}

pub(super) fn pane_targets(objects: WorksheetObjects, sheet: Sheet) -> Vec<(SourceRef, String)> {
    paintable(objects, sheet).into_iter().map(|object| (object.source, object.title)).collect()
}

fn paintable(objects: WorksheetObjects, sheet: Sheet) -> Vec<PaintedObject> {
    objects.charts.into_iter().map(|chart| {
        let title = if chart.image.uses_saved_values {
            format!("{}. Uses saved chart data", chart.image.label)
        } else {
            chart.image.label.clone()
        };
        PaintedObject {
            source: chart.source,
            bounds: chart.frame,
            description: chart.image.label,
            title,
            visual: Visual::Image { url: chart.image.data_url, picture: None },
        }
    }).chain(objects.drawings.into_iter().filter_map(|shape| {
        if shape.hidden || shape.kind != DrawingKind::Picture {
            return None;
        }
        let data = shape.picture?;
        let description = data.description.filter(|text| !text.is_empty())
            .unwrap_or_else(|| shape.name.clone());
        Some(PaintedObject {
            source: SourceRef::Object { sheet, name: shape.name.clone() },
            bounds: shape.frame?,
            description,
            title: shape.name,
            visual: Visual::Image {
                url: data.data_url?,
                picture: Some(PictureStyle {
                    crop: data.crop,
                    degrees: shape.rotation as f64 / 60_000.0,
                    flip_horizontal: shape.flip_horizontal,
                    flip_vertical: shape.flip_vertical,
                }),
            },
        })
    })).chain(objects.controls.into_iter().filter_map(|control| {
        if control.kind != "CheckBox" {
            return None;
        }
        let Some(RawValue::Logical(checked)) = control.linked_value else { return None; };
        Some(PaintedObject {
            source: SourceRef::Object { sheet, name: control.name.clone() },
            bounds: control.frame?,
            description: control.caption.filter(|text| !text.is_empty())
                .unwrap_or_else(|| control.name.clone()),
            title: control.name,
            visual: Visual::Checkbox(Checkbox { id: control.id, checked }),
        })
    })).collect()
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn centered(self, width: f64, height: f64) -> Self {
        Self {
            x: self.x + (self.width - width) * 0.5,
            y: self.y + (self.height - height) * 0.5,
            width,
            height,
        }
    }

    fn unturned(self, degrees: f64) -> Self {
        if (45.0..135.0).contains(&degrees.rem_euclid(180.0)) {
            self.centered(self.height, self.width)
        } else {
            self
        }
    }

    fn turned_extent(self, degrees: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.centered(
            self.width * cos.abs() + self.height * sin.abs(),
            self.width * sin.abs() + self.height * cos.abs(),
        )
    }
}

impl PictureStyle {
    fn transform(self) -> String {
        let horizontal = if self.flip_horizontal { -1 } else { 1 };
        let vertical = if self.flip_vertical { -1 } else { 1 };
        format!("rotate({}deg) scale({horizontal},{vertical})", self.degrees)
    }

    fn crop_box(self) -> [String; 4] {
        let [left, top, right, bottom] = self.crop.map(|unit| unit as f64 / 100_000.0);
        let width = (1.0 - left - right).max(0.001);
        let height = (1.0 - top - bottom).max(0.001);
        [-left / width, -top / height, 1.0 / width, 1.0 / height]
            .map(|part| format!("{}%", 100.0 * part))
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
    objects: WorksheetObjects,
) -> AnyView {
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll } = viewport;
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w,
        |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let objects: Vec<_> = paintable(objects, Sheet(first.0, first.1)).into_iter().filter_map(|object| {
        let (x, y, width, height) = frame(object.bounds, layout, column_scale);
        if ![x, y, width, height].iter().all(|value| value.is_finite()) || width <= 0.0 || height <= 0.0 {
            return None;
        }
        let anchor = Rect { x, y, width, height };
        let degrees = object.visual.picture().map_or(0.0, |picture| picture.degrees);
        let placed = anchor.unturned(degrees);
        Some((object, placed, placed.turned_extent(degrees)))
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
            let fragments: Vec<_> = objects.iter().filter_map(|(object, placed, outline)| {
                let SourceRef::Object { sheet, name } = &object.source else { return None };
                let (sheet, selected) = (*sheet, name.clone());
                let pressed = selected.clone();
                let visual_left = outline.x - column.origin;
                let visual_top = outline.y - row.origin;
                if visual_left >= column.extent || visual_top >= row.extent
                    || visual_left + outline.width <= 0.0 || visual_top + outline.height <= 0.0
                {
                    return None;
                }
                // An object remains one keyboard and screen reader target across clipped panes.
                let primary = named.insert(name.clone());
                let target = object.source.clone();
                let context_target = target.clone();
                let title = object.title.clone();
                let picture = object.visual.picture();
                let checkbox = object.visual.checkbox();
                let is_chart = picture.is_none() && checkbox.is_none();
                let selected_now = move || session.selection().is_some_and(|selection| {
                    selection.target.object_names()
                        .is_some_and(|(owner, names)| owner == sheet && names.contains(&selected))
                });
                let (left, top) = (placed.x - column.origin, placed.y - row.origin);
                let (width, height) = (placed.width, placed.height);
                let transform = picture.map(PictureStyle::transform);
                let inside = match &object.visual {
                    Visual::Image { url, .. } => {
                        let [image_left, image_top, image_width, image_height] = picture
                            .map(PictureStyle::crop_box)
                            .unwrap_or_else(|| ["0%", "0%", "100%", "100%"].map(String::from));
                        view! { <img src=url.clone() alt=object.description.clone() draggable="false"
                            style:left=image_left style:top=image_top style:width=image_width style:height=image_height/> }.into_any()
                    },
                    Visual::Checkbox(checkbox) => view! {
                        <span class="dna-sheet-checkbox-box" aria-hidden="true">
                            {checkbox.checked.then_some("✓")}
                        </span>
                        <span>{object.description.clone()}</span>
                    }.into_any()
                };
                Some(view! {
                    <button type="button" class="dna-sheet-object"
                        class:dna-sheet-picture=picture.is_some() class:dna-sheet-checkbox=checkbox.is_some()
                        data-worksheet-chart=is_chart.then_some(name.clone())
                        data-worksheet-picture=picture.is_some().then_some(name.clone())
                        data-worksheet-control=checkbox.is_some().then_some(name.clone()) title=title
                        aria-hidden=(!primary).then_some("true") tabindex=(!primary).then_some("-1")
                        role=checkbox.map(|_| "checkbox")
                        aria-checked=checkbox.map(|checkbox| checkbox.checked.to_string())
                        data-object-selected=move || selected_now().to_string()
                        aria-pressed=move || checkbox.is_none().then(|| {
                            session.selection().is_some_and(|selection| selection.target.object_names()
                                .is_some_and(|(owner, names)| owner == sheet && names.contains(&pressed)))
                                .to_string()
                        })
                        style:left=move || pixels(left - column.scroll(scroll.get().0))
                        style:top=move || pixels(top - row.scroll(scroll.get().1))
                        style:width=pixels(width) style:height=pixels(height) style:transform=transform
                        on:contextmenu=move |event| super::object_menu::on_context(session, &context_target, event)
                        on:click=move |event: leptos::ev::MouseEvent| {
                            let invocation = match checkbox.filter(|_| !event.ctrl_key()) {
                                Some(checkbox) => Invocation {
                                    command: CommandId::new("grid.toggle-checkbox"),
                                    args: serde_json::json!((sheet, checkbox.id)),
                                },
                                None => Invocation {
                                    command: CommandId::new("grid.select-object"),
                                    args: serde_json::json!((&target, event.ctrl_key())),
                                },
                            };
                            if session.run(&invocation).is_ok() && let Some(grid) = focus.get_untracked() {
                                let _ = grid.focus();
                            }
                        }>
                        {inside}
                    </button>
                })
            }).collect();
            if fragments.is_empty() {
                continue;
            }
            panes.push(view! {
                <div class="dna-sheet-objects" data-object-pane=pane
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
