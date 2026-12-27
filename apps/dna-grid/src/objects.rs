//! Worksheet frames taken from the workbook's object query.

use calc_skin::grid::{Area, Sheet};
use calc_skin::metrics::GridMetrics;
use calc_skin::{
    Batch, Change, DrawingKind, ModelChange, DrawingObject, ObjectFrame, ObjectRect, RawValue, Selection, SourceRef,
    WorksheetObjects, query,
};
use dna_formula_ui::style::styled;
use dna_kit::{InputMode, Invocation, Session, commands::CommandId};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) use super::object_drag::Drawn;
use super::form_controls::{self, Bars};
use super::live_controls::{self, Controls, Face};
use super::object_drag::{self, Grip, HANDLES, Placed};
use super::slicers;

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
    take_from(session, active, object_selection(sheet, names));
    Ok(())
}

/// Selects these objects of the sheet that is shown, or its active cell when there are none.
pub(super) fn take(session: Session, sheet: Sheet, names: Vec<String>) {
    if let Some(active) = session.active().filter(|at| Sheet(at.0, at.1) == sheet) {
        take_from(session, active, object_selection(sheet, names));
    }
}

fn take_from(session: Session, active: calc_skin::grid::Key, target: Option<SourceRef>) {
    match target {
        None => session.navigate_cell(active),
        Some(target) => session.select(Selection { seq: 0, target, active: Some(active), grouped: Vec::new(), item: None }),
    }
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
    // Tab and Shift+Tab wait for this answer, and the answer draws every chart (dc-zcrao).
    session.ask_once_with_budget(query::Objects { sheet }, dna_kit::DRAWING_BUDGET, move |answer| {
        if session.view() != view
            || !session.stamp().is_some_and(|current| current.workbook == stamp.workbook && current.model == stamp.model)
        {
            return;
        }
        let Some(mut current) = session.selection() else { return };
        if current.active != Some(active) {
            return;
        }
        let from_cells = matches!(direction, Traversal::All) && matches!(selection.target, SourceRef::Cells { .. });
        let can_traverse = if from_cells || matches!(direction, Traversal::First) {
            current.target == selection.target && session.mode() == InputMode::Ready
        } else {
            session.mode() == InputMode::Object
                && current.target.object_names().is_some_and(|(owner, _)| owner == sheet)
        };
        if !can_traverse {
            return;
        }
        match answer {
            Ok(answer) => {
                let body = answer.body;
                let objects = if matches!(direction, Traversal::All) {
                    let pane = pane_targets(body, sheet);
                    if !pane.complete {
                        return session.refuse(calc_skin::Refusal::NotModelled {
                            owner: "dc-971p.74".into(),
                            what: "Selecting all worksheet objects when some cannot be identified".into(),
                        });
                    }
                    pane.targets
                } else {
                    visible_targets(body, sheet)
                };
                if from_cells && objects.is_empty() {
                    return dna_kit::dialogs::go_to::no_objects(session);
                }
                let target = match direction {
                    Traversal::First => objects.first().map(|(source, _)| source.clone()),
                    Traversal::All => {
                        let names: Vec<_> = objects.iter().filter_map(|(source, _)| match source {
                            SourceRef::Object { sheet: owner, name } if *owner == sheet => Some(name.clone()),
                            _ => None,
                        }).collect();
                        object_selection(sheet, names)
                    }
                    Traversal::Next | Traversal::Previous => current.target.object_names()
                        .and_then(|(_, names)| names.last())
                        .and_then(|last| objects.iter().position(|(source, _)| {
                            matches!(source, SourceRef::Object { name, .. } if name == last)
                        }))
                        .map(|index| {
                            let step = if matches!(direction, Traversal::Next) { 1 } else { objects.len() - 1 };
                            objects[(index + step) % objects.len()].0.clone()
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

#[derive(Clone, Copy)]
pub(super) struct PictureStyle {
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
    /// The drawing whose macro a click runs, or whose link it follows.
    runs: Option<u32>,
    link: Option<Box<calc_skin::CellHyperlink>>,
}

enum Visual {
    Image { url: String, picture: Option<PictureStyle>, shadow: Option<calc_skin::ShapeShadow> },
    Control(Box<calc_skin::FormControlObject>),
    /// A shape, text box, connector or group as the host resolved it, with the images of the pictures in it.
    Shape { drawn: Box<calc_skin::DrawnShape>, images: BTreeMap<u32, String> },
    /// An ActiveX control that works.
    Live(Box<calc_skin::LiveControl>),
    /// A slicer with its number: its frame, under the buttons ([`slicers::buttons`]).
    Slicer(u32, Box<calc_skin::SlicerObject>),
}

impl PaintedObject {
    /// What a chart, picture, shape or slicer shows. `whole` draws the buttons of a slicer too.
    fn picture(&self, width: f64, height: f64, scale: f64, whole: bool) -> AnyView {
        match &self.visual {
            Visual::Image { url, shadow, picture } => {
                let shadow = shadow.as_ref().map(|shadow| {
                    let [dx, dy, blur] = [shadow.dx, shadow.dy, shadow.blur].map(|length| length * scale);
                    format!("drop-shadow({dx:.2}px {dy:.2}px {:.2}px {})", blur / 2.0, shadow.colour)
                });
                let [image_left, image_top, image_width, image_height] = picture
                    .map(PictureStyle::crop_box)
                    .unwrap_or_else(|| ["0%", "0%", "100%", "100%"].map(String::from));
                view! { <img src=url.clone() alt=self.description.clone() draggable="false"
                    style:left=image_left style:top=image_top style:width=image_width style:height=image_height style:filter=shadow/> }.into_any()
            }
            Visual::Shape { drawn, images } => {
                let markup = shape_markup(drawn, images, width, height, scale).unwrap_or_default();
                view! { <span use:styled=markup/> }.into_any()
            }
            Visual::Slicer(_, slicer) => {
                let markup = slicers::markup(slicer, scale, whole);
                view! { <span aria-hidden="true" class="dna-control-face" use:styled=markup/> }.into_any()
            }
            Visual::Control(_) | Visual::Live(_) => ().into_any(),
        }
    }
}

/// The handles around `rect` where they only show: the pointer holds the object in another pane.
pub(super) fn still_handles(rect: impl Fn() -> ObjectRect + Clone + Send + Sync + 'static) -> impl IntoView {
    HANDLES.map(|(x, y, _)| {
        let (across, down) = (rect.clone(), rect.clone());
        let at = |side: i8, start: f64, length: f64| pixels(start + length * (f64::from(side) + 1.0) / 2.0);
        view! {
            <span class="dna-object-handle" aria-hidden="true" inert
                style:left=move || { let rect = across(); at(x, rect.x, rect.width) }
                style:top=move || { let rect = down(); at(y, rect.y, rect.height) }></span>
        }
    })
}

/// The part of a dragged object that reaches into a pane where it does not stand (frozen panes cut the sheet in up to
/// four). `standing` is its place on the sheet.
fn passing(
    session: Session, sheet: Sheet, objects: Arc<[(PaintedObject, ObjectRect, ObjectRect)]>, index: usize,
    (column, row): (PaneAxis, PaneAxis), scale: f64,
) -> Option<AnyView> {
    let (object, standing, _) = &objects[index];
    let SourceRef::Object { name, .. } = &object.source else { return None };
    if !object.visual.movable() {
        return None;
    }
    let (name, standing, degrees) = (name.clone(), *standing, object.visual.degrees());
    let at = Memo::new(move |_| object_drag::shown(session, sheet, &name, standing)
        .map(|rect| ObjectRect { x: rect.x - column.origin, y: rect.y - row.origin, ..rect })
        .filter(|rect| {
            let rect = rect.turned_extent(degrees);
            rect.x < column.extent && rect.y < row.extent && rect.x + rect.width > 0.0 && rect.y + rect.height > 0.0
        }));
    let here = Memo::new(move |_| at.get().map(|rect| rect.width == standing.width && rect.height == standing.height));
    let place = move || at.get().unwrap_or(standing);
    Some(view! {
        {move || here.get().map(|moved| {
            let object = &objects[index].0;
            // While its size changes only the outline shows it, as in its own pane.
            let drawn = if moved {
                let shape = matches!(object.visual, Visual::Shape { .. });
                view! {
                    <div class="dna-sheet-object" class:dna-sheet-shape=shape class:dna-sheet-picture=object.visual.picture().is_some()
                        class:dna-sheet-slicer=matches!(object.visual, Visual::Slicer(..))
                        data-object-passing="" data-object-selected="true" aria-hidden="true" inert
                        style:left=move || pixels(place().x) style:top=move || pixels(place().y)
                        style:width=pixels(standing.width) style:height=pixels(standing.height) style:transform=object.visual.transform()>
                        {object.picture(standing.width, standing.height, scale, true)}
                    </div>
                }.into_any()
            } else {
                view! {
                    <span class="dna-object-outline" aria-hidden="true" style:left=move || pixels(place().x) style:top=move || pixels(place().y)
                        style:width=move || pixels(place().width) style:height=move || pixels(place().height)></span>
                }.into_any()
            };
            view! { {drawn}{(degrees == 0.0).then(|| still_handles(place))} }
        })}
    }.into_any())
}

impl Visual {
    /// Whether the mouse moves it.
    fn movable(&self) -> bool {
        match self {
            Self::Control(_) | Self::Live(_) => false,
            Self::Slicer(_, slicer) => !slicer.locked,
            Self::Image { .. } | Self::Shape { .. } => true,
        }
    }

    fn transform(&self) -> Option<String> {
        self.picture().map(PictureStyle::transform)
            .or_else(|| (matches!(self, Self::Shape { .. }) && self.degrees() != 0.0).then(|| format!("rotate({}deg)", self.degrees())))
    }

    fn picture(&self) -> Option<PictureStyle> {
        match self {
            Self::Image { picture, .. } => *picture,
            _ => None,
        }
    }

    fn degrees(&self) -> f64 {
        match self {
            Self::Shape { drawn, .. } => drawn.rotation,
            _ => self.picture().map_or(0.0, |picture| picture.degrees),
        }
    }

    fn control(&self) -> Option<&calc_skin::FormControlObject> {
        match self {
            Self::Control(control) => Some(control),
            _ => None,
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

fn visible_targets(objects: WorksheetObjects, sheet: Sheet) -> Vec<(SourceRef, String)> {
    paintable(objects, sheet).into_iter().map(|object| (object.source, object.title)).collect()
}

pub(super) struct PaneTargets {
    pub targets: Vec<(SourceRef, String)>,
    complete: bool,
}

fn control_ids(objects: &WorksheetObjects) -> BTreeSet<u32> {
    objects.controls.iter().map(|control| control.id)
        .chain(objects.hidden_controls.iter().map(|&(_, id, _)| id)).collect()
}

/// Go To Special and the Selection Pane address top-level names independently
/// of rendering. A group owns its children and a Forms control owns its caption.
pub(super) fn pane_targets(mut objects: WorksheetObjects, sheet: Sheet) -> PaneTargets {
    let control_ids = control_ids(&objects);
    let hidden = std::mem::take(&mut objects.hidden_charts);
    let drawings = std::mem::take(&mut objects.drawings);
    let controls = std::mem::take(&mut objects.controls);
    let hidden_controls = std::mem::take(&mut objects.hidden_controls);
    let mut complete = objects.unread_charts == 0 && objects.unread_drawings == 0;
    let named = |name: String| (SourceRef::Object { sheet, name: name.clone() }, name);
    let mut targets = Vec::new();
    let mut visible = visible_targets(objects, sheet).into_iter();
    for (index, name) in hidden {
        targets.extend(visible.by_ref().take(index.saturating_sub(targets.len())));
        targets.push(named(name));
    }
    targets.extend(visible);
    targets.extend(drawings.into_iter()
        .filter(|drawing| !control_ids.contains(&drawing.id))
        .map(|drawing| named(drawing.name)));
    let start = targets.len();
    let mut controls = controls.into_iter().map(|control| named(control.name));
    for (index, _, name) in hidden_controls {
        targets.extend(controls.by_ref().take(index.saturating_sub(targets.len() - start)));
        targets.push(named(name));
    }
    targets.extend(controls);
    let mut seen = BTreeSet::new();
    targets.retain(|(source, _)| {
        let unique = matches!(source, SourceRef::Object { name, .. } if !name.is_empty() && seen.insert(name.clone()));
        complete &= unique;
        unique
    });
    PaneTargets { targets, complete }
}

/// The images of the pictures in `shape` (its own fill, or a group's descendants) by identity.
fn images(shape: &DrawingObject) -> BTreeMap<u32, String> {
    fn collect(shape: &DrawingObject, found: &mut BTreeMap<u32, String>) {
        if let Some(url) = shape.picture.as_ref().and_then(|picture| picture.data_url.clone()) {
            found.insert(shape.id, url);
        }
        for child in &shape.children {
            collect(child, found);
        }
    }
    let mut found = BTreeMap::new();
    collect(shape, &mut found);
    found
}

/// The markup of `drawn` in a box of `width` by `height`, before its own rotation. Each call names its gradients
/// and patterns apart from every other drawing in the document.
pub(super) fn shape_markup(
    drawn: &calc_skin::DrawnShape, images: &BTreeMap<u32, String>, width: f64, height: f64, scale: f64,
) -> Option<String> {
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    let id = format!("dna-shape-{}-", DRAWN.fetch_add(1, Ordering::Relaxed));
    calc_skin::shape_markup(drawn, width, height, scale, &id, &|id| images.get(&id).cloned())
}

/// The object of a group that was pressed, where it has a macro (`calc_skin::DrawnChild::runs`).
fn pressed_child(event: &leptos::ev::MouseEvent) -> Option<u32> {
    let pressed: leptos::web_sys::Element = event.target()?.dyn_into().ok()?;
    pressed.closest("[data-runs]").ok()??.get_attribute("data-runs")?.parse().ok()
}

fn paintable(objects: WorksheetObjects, sheet: Sheet) -> Vec<PaintedObject> {
    let control_ids = control_ids(&objects);
    // The file's own order: a panel behind a chart stays behind it.
    let mut drawn: Vec<_> = objects.charts.into_iter().map(|chart| {
        let title = if chart.image.uses_saved_values {
            format!("{}. Uses saved chart data", chart.image.label)
        } else {
            chart.image.label.clone()
        };
        (chart.layer, PaintedObject {
            source: chart.source,
            bounds: chart.frame,
            description: chart.description.filter(|text| !text.is_empty()).unwrap_or(chart.image.label),
            title,
            visual: Visual::Image { url: chart.image.data_url, picture: None, shadow: chart.shadow },
            runs: None,
                link: None,
        })
    }).chain(objects.drawings.into_iter().filter_map(|shape| {
        if shape.hidden || control_ids.contains(&shape.id) {
            return None;
        }
        let link = shape.link.clone();
        let runs = (shape.has_macro || link.is_some()).then_some(shape.id);
        // As Excel shows it where the link has no text of its own: where it leads.
        let tip = link.as_ref().map(|link| link.tooltip.clone().unwrap_or_else(|| match &link.target {
            calc_skin::HyperlinkTarget::Internal(place) => place.clone(),
            calc_skin::HyperlinkTarget::External { address, .. } => address.clone(),
        }));
        if let Some(control) = shape.control {
            return Some((shape.layer, PaintedObject {
                source: SourceRef::Object { sheet, name: shape.name.clone() },
                bounds: shape.frame?,
                description: shape.description.filter(|text| !text.is_empty()).unwrap_or_else(|| shape.name.clone()),
                title: shape.name,
                visual: Visual::Live(control),
                runs: None,
                link: None,
            }));
        }
        if let Some(slicer) = shape.slicer {
            return Some((shape.layer, PaintedObject {
                source: SourceRef::Object { sheet, name: shape.name.clone() },
                bounds: shape.frame?,
                description: shape.description.filter(|text| !text.is_empty()).unwrap_or_else(|| shape.name.clone()),
                title: shape.name,
                visual: Visual::Slicer(shape.id, slicer),
                runs: None,
                link: None,
            }));
        }
        if shape.kind != DrawingKind::Picture {
            let images = images(&shape);
            return Some((shape.layer, PaintedObject {
                source: SourceRef::Object { sheet, name: shape.name.clone() },
                bounds: shape.frame?,
                description: shape.description.filter(|text| !text.is_empty()).unwrap_or_else(|| shape.name.clone()),
                title: tip.unwrap_or(shape.name),
                visual: Visual::Shape { drawn: shape.appearance?, images },
                runs,
                link,
            }));
        }
        let style = PictureStyle::of(&shape)?;
        let data = shape.picture?;
        let description = shape.description.filter(|text| !text.is_empty())
            .unwrap_or_else(|| shape.name.clone());
        Some((shape.layer, PaintedObject {
            source: SourceRef::Object { sheet, name: shape.name.clone() },
            bounds: shape.frame?,
            description,
            title: tip.unwrap_or(shape.name),
            visual: Visual::Image {
                shadow: None,
                url: data.data_url?,
                picture: Some(style),
            },
            runs,
            link,
        }))
    })).collect();
    drawn.sort_by_key(|&(layer, _)| layer);
    drawn.into_iter().map(|(_, object)| object).chain(objects.controls.into_iter().filter_map(|control| {
        Some(PaintedObject {
            source: SourceRef::Object { sheet, name: control.name.clone() },
            bounds: control.frame?,
            description: control.caption.clone().filter(|text| !text.is_empty())
                .unwrap_or_else(|| control.name.clone()),
            title: control.name.clone(),
            visual: Visual::Control(Box::new(control)),
            runs: None,
                link: None,
        })
    })).collect()
}

/// The control as the sheet and the printed page draw it.
pub(super) fn control_face(c: &calc_skin::FormControlObject, width: f64, height: f64, scale: f64) -> String {
    calc_skin::control_markup(calc_skin::ControlFace {
        kind: &c.kind,
        caption: c.caption.as_deref(),
        checked: &c.checked,
        selected: c.selected,
        items: &c.items,
        horizontal: c.horizontal,
        value: c.value,
        min: c.min.unwrap_or(0),
        max: c.max.unwrap_or(100),
        look: c.caption_look.as_ref(),
        chosen: c.chosen.as_deref(),
        disabled: c.disabled,
    }, width, height, scale)
}

impl PictureStyle {
    pub(super) fn of(shape: &DrawingObject) -> Option<Self> {
        Some(Self {
            crop: shape.picture.as_ref()?.crop,
            degrees: shape.rotation as f64 / 60_000.0,
            flip_horizontal: shape.flip_horizontal,
            flip_vertical: shape.flip_vertical,
        })
    }

    pub(super) fn transform(self) -> String {
        let horizontal = if self.flip_horizontal { -1 } else { 1 };
        let vertical = if self.flip_vertical { -1 } else { 1 };
        format!("rotate({}deg) scale({horizontal},{vertical})", self.degrees)
    }

    pub(super) fn crop_box(self) -> [String; 4] {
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
    /// Where the body's scroll range begins on the sheet, when the layer stands on the sheet and not on the window
    /// drawn (columns, rows).
    pub range: Option<RwSignal<(f64, f64)>>,
}

#[derive(Clone, Copy)]
pub(super) struct PaneAxis {
    pub origin: f64,
    pub extent: f64,
    pub offset: f64,
    /// How far on the sheet the pane's first band is from the first one that scrolls.
    pub away: f64,
    pub frozen: bool,
}

impl PaneAxis {
    /// The name of the pane where these rows cross those columns.
    pub(super) fn pane(self, columns: Self) -> &'static str {
        match (self.frozen, columns.frozen) {
            (true, true) => "corner",
            (true, false) => "top",
            (false, true) => "left",
            (false, false) => "body",
        }
    }

    /// Where the pane starts in the scrolling body. A frozen pane goes along with the scroll. The others stand still
    /// in the body, so that the browser moves them with the cells; the headings and frozen cells lie over them.
    pub(super) fn start(self, scroll: i32, range: Option<f64>) -> f64 {
        if self.frozen {
            self.offset + f64::from(scroll)
        } else {
            self.offset + range.map_or(0.0, |range| self.away - range)
        }
    }
}

/// The left and top of the pane where `row` crosses `column`, as styles.
pub(super) fn pane_place(
    column: PaneAxis,
    row: PaneAxis,
    scroll: RwSignal<(i32, i32)>,
    range: Option<RwSignal<(f64, f64)>>,
) -> (impl Fn() -> String + Copy + Send + 'static, impl Fn() -> String + Copy + Send + 'static) {
    // Only a frozen axis reads the scroll: the others have nothing to do at each scroll event.
    let scrolled = move |axis: PaneAxis| if axis.frozen { scroll.get() } else { (0, 0) };
    (
        move || pixels(column.start(scrolled(column).0, range.map(|range| range.get().0))),
        move || pixels(row.start(scrolled(row).1, range.map(|range| range.get().1))),
    )
}

pub(super) fn pane_axes(
    first: u32,
    last: u32,
    frozen: u32,
    heading: f64,
    at: impl Fn(u32) -> f64,
) -> Vec<PaneAxis> {
    let pinned_extent = at(frozen + 1);
    let mut panes = Vec::with_capacity(2);
    if pinned_extent > 0.0 {
        panes.push(PaneAxis { origin: 0.0, extent: pinned_extent, offset: heading, away: 0.0, frozen: true });
    }
    let origin = at(first.max(frozen + 1));
    let extent = at(last + 1) - origin;
    if extent > 0.0 {
        panes.push(PaneAxis { origin, extent, offset: heading + pinned_extent, away: origin - pinned_extent, frozen: false });
    }
    panes
}

pub(super) fn pixels(length: f64) -> String {
    format!("{length}px")
}

pub(super) fn layer(
    session: Session,
    focus: NodeRef<leptos::html::Div>,
    viewport: Viewport<'_>,
    objects: WorksheetObjects,
) -> AnyView {
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll, range } = viewport;
    session.mounted::<Controls>().drawn(session, Sheet(first.0, first.1), &objects);
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w,
        |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let objects: Arc<[_]> = paintable(objects, Sheet(first.0, first.1)).into_iter().filter_map(|object| {
        // Excel draws an object from the grid line before its first cell: one pixel up and to the left, at every zoom.
        let anchor = object.bounds.rect(layout, column_scale);
        let anchor = calc_skin::ObjectRect { x: anchor.x - 1.0, y: anchor.y - 1.0, ..anchor };
        let calc_skin::ObjectRect { x, y, width, height } = anchor;
        if ![x, y, width, height].iter().all(|value| value.is_finite()) || width < 0.0 || height < 0.0 {
            return None;
        }
        // Only a horizontal or vertical line is drawn in a box with no height or no width.
        let line = matches!(&object.visual, Visual::Shape { drawn, .. } if drawn.kind != "group");
        if (width == 0.0 || height == 0.0) && !(line && width + height > 0.0) {
            return None;
        }
        let degrees = object.visual.degrees();
        let placed = anchor.unturned(degrees);
        Some((object, placed, placed.turned_extent(degrees)))
    }).collect();
    // A drag works on the frames that the workbook keeps.
    let sheet = Sheet(first.0, first.1);
    let frames = objects.iter().filter(|(object, ..)| object.visual.control().is_none()).filter_map(|(object, ..)| match &object.source {
        SourceRef::Object { name, .. } => Some((name.clone(), object.bounds.rect(layout, column_scale))),
        _ => None,
    }).collect();
    session.mounted::<Drawn>().put(Placed::new(sheet, layout, column_scale, frames));
    let mut named = BTreeSet::new();
    let several = rows.len() * columns.len() > 1;
    let mut panes = Vec::new();
    for row in rows {
        for &column in &columns {
            let pane = row.pane(column);
            let fragments: Vec<_> = objects.iter().enumerate().filter_map(|(index, (object, placed, outline))| {
                let SourceRef::Object { sheet, name } = &object.source else { return None };
                let (sheet, selected) = (*sheet, name.clone());
                let pressed = selected.clone();
                let visual_left = outline.x - column.origin;
                let visual_top = outline.y - row.origin;
                if visual_left >= column.extent || visual_top >= row.extent
                    || visual_left + outline.width <= 0.0 || visual_top + outline.height <= 0.0
                {
                    return several.then(|| passing(session, sheet, objects.clone(), index, (column, row), layout.scale)).flatten();
                }
                // An object remains one keyboard and screen reader target across clipped panes.
                let primary = named.insert(name.clone());
                if let Visual::Live(control) = &object.visual {
                    let face = Face {
                        left: placed.x - column.origin, top: placed.y - row.origin,
                        width: placed.width, height: placed.height, primary,
                    };
                    return Some(live_controls::face(session, sheet, name, &object.description, control, face));
                }
                let target = object.source.clone();
                let context_target = target.clone();
                let double_target = target.clone();
                let title = object.title.clone();
                let picture = object.visual.picture();
                let control = object.visual.control();
                let checkbox = control.filter(|c| c.kind == "CheckBox");
                let option = control.filter(|c| c.kind == "Radio");
                // A check box that only turns its linked cell over is an edit of that cell.
                let toggle = checkbox.filter(|c| !c.has_macro && matches!(c.linked_value, Some(RawValue::Logical(_)))).map(|c| c.id);
                let is_chart = matches!(object.visual, Visual::Image { picture: None, .. });
                let shape = matches!(object.visual, Visual::Shape { .. });
                let selected_now = move || session.selection().is_some_and(|selection| {
                    selection.target.object_names()
                        .is_some_and(|(owner, names)| owner == sheet && names.contains(&selected))
                });
                let (left, top) = (placed.x - column.origin, placed.y - row.origin);
                let (width, height) = (placed.width, placed.height);
                // What a drag makes of it, in this pane. An object that is turned moves and keeps its size.
                let slicer = match &object.visual {
                    Visual::Slicer(id, slicer) => Some((*id, &**slicer)),
                    _ => None,
                };
                let movable = object.visual.movable();
                let locked = picture.is_some();
                let whole = *placed;
                let dragged_name = name.clone();
                let dragged = move || movable.then(|| object_drag::shown(session, sheet, &dragged_name, whole)).flatten()
                    .map(|rect| calc_skin::ObjectRect { x: rect.x - column.origin, y: rect.y - row.origin, ..rect });
                let (across, down, dragged_place, chart_dragged, handles_at, outlined) = (dragged.clone(), dragged.clone(), dragged.clone(), dragged.clone(), dragged.clone(), dragged);
                let handles = (movable && object.visual.degrees() == 0.0).then(|| {
                    let held = name.clone();
                    let chosen = move || session.selection().is_some_and(|selection| selection.target.object_names()
                        .is_some_and(|(owner, names)| owner == sheet && names.contains(&held)));
                    let grip_target = object.source.clone();
                    move || chosen().then(|| HANDLES.map(|(x, y, cursor)| {
                        let target = grip_target.clone();
                        // They go along with a drag, and stay the same elements: the one that is pulled has the pointer.
                        let place = { let dragged = handles_at.clone(); move || dragged().unwrap_or(calc_skin::ObjectRect { x: left, y: top, width, height }) };
                        let (across, down) = (place.clone(), place);
                        let at = |side: i8, start: f64, length: f64| pixels(start + length * (f64::from(side) + 1.0) / 2.0);
                        view! {
                            <span class="dna-object-handle" aria-hidden="true" data-object-handle=format!("{x},{y}")
                                style:left=move || { let rect = across(); at(x, rect.x, rect.width) }
                                style:top=move || { let rect = down(); at(y, rect.y, rect.height) } style:cursor=cursor
                                on:pointerdown=move |event| { object_drag::press(session, &target, Grip::Edges(x, y), locked, &event); }></span>
                        }
                    }))
                });
                let press_target = object.source.clone();
                // A drawing with a macro or a link is moved once Ctrl+click has selected it, as in Excel.
                let runs = object.runs;
                let held = name.clone();
                // Within a group the object pressed may have a macro of its own.
                let runs_now = move |event: &leptos::ev::MouseEvent| pressed_child(event).or(runs).filter(|_| !session.selection().is_some_and(|selection| selection.target.object_names()
                    .is_some_and(|(owner, names)| owner == sheet && names.contains(&held))));
                let runs_click = runs_now.clone();
                let used = control.cloned();
                let link = object.link.clone();
                let transform = object.visual.transform();
                let inside = match &object.visual {
                    Visual::Live(_) => return None,
                    Visual::Image { .. } | Visual::Shape { .. } | Visual::Slicer(..) => object.picture(width, height, layout.scale, false),
                    Visual::Control(c) => {
                        let markup = control_face(c, width, height, layout.scale);
                        let pressed = c.clone();
                        let bars = session.mounted::<Bars>();
                        view! {
                            <span aria-hidden="true" class="dna-control-face" use:styled=markup
                                on:pointerdown=move |event| bars.press(session, sheet, &pressed, &event)/>
                        }.into_any()
                    }
                };
                let parts = match &object.visual {
                    Visual::Image { url, picture: None, .. } => Some(super::chart_parts::layer(
                        session, object.source.clone(), url.clone(), calc_skin::ObjectRect { x: left, y: top, width, height }, chart_dragged,
                    )),
                    _ => None,
                };
                let choices = control.filter(|control| control.kind == "Drop").map(|control| {
                    let (target, menu_target) = (object.source.clone(), object.source.clone());
                    form_controls::choices(
                        session, sheet, control, &object.description, [left, top, width, height].map(pixels),
                        move || {
                            let _ = session.run(&Invocation {
                                command: CommandId::new("grid.select-object"),
                                args: serde_json::json!((&target, true)),
                            });
                        },
                        move |event| super::object_menu::on_context(session, &menu_target, event),
                        move || if let Some(grid) = focus.get_untracked() { let _ = grid.focus(); },
                    )
                });
                let buttons = slicer.map(|(id, slicer)| {
                    let (moved, menu_target) = (dragged_place, object.source.clone());
                    slicers::buttons(session, (sheet, id, &name), slicer, layout.scale, move || moved().map_or([left, top, width, height], |rect| {
                        if rect.width == width && rect.height == height { [rect.x, rect.y, width, height] } else { [left, top, width, height] }
                    }), move |event| super::object_menu::on_context(session, &menu_target, event))
                });
                let marked = checkbox.or(option).is_some();
                let class = [
                    Some("dna-sheet-object"), picture.map(|_| "dna-sheet-picture"), checkbox.map(|_| "dna-sheet-checkbox"),
                    shape.then_some("dna-sheet-shape"), runs.map(|_| "dna-sheet-runs"), control.map(|_| "dna-sheet-control"),
                    slicer.map(|_| "dna-sheet-slicer"),
                ].into_iter().flatten().collect::<Vec<_>>().join(" ");
                Some(view! {
                    // No more than 26 attributes and listeners: leptos panics while it draws one more.
                    <button type="button" class=class
                        data-worksheet-chart=is_chart.then_some(name.clone())
                        data-worksheet-shape=shape.then_some(name.clone())
                        data-worksheet-picture=picture.is_some().then_some(name.clone())
                        data-worksheet-control=control.is_some().then_some(name.clone()) title=title
                        aria-label=(shape || control.is_some() || slicer.is_some()).then(|| object.description.clone())
                        aria-hidden=(!primary).then_some("true") tabindex=(!primary).then_some("-1")
                        role=checkbox.map(|_| "checkbox").or(option.map(|_| "radio"))
                        aria-checked=checkbox.or(option).map(|c| (c.checked == "Checked").to_string())
                        data-object-selected=move || selected_now().to_string()
                        aria-pressed=move || (!marked).then(|| {
                            session.selection().is_some_and(|selection| selection.target.object_names()
                                .is_some_and(|(owner, names)| owner == sheet && names.contains(&pressed)))
                                .to_string()
                        })
                        style:left=move || pixels(across().map_or(left, |rect| if rect.width == width && rect.height == height { rect.x } else { left }))
                        style:top=move || pixels(down().map_or(top, |rect| if rect.width == width && rect.height == height { rect.y } else { top }))
                        style:width=pixels(width) style:height=pixels(height) style:transform=transform
                        on:pointerdown=move |event| if movable && (dna_kit::mac::control_held(&event) || runs_now(&event).is_none())
                            && object_drag::press(session, &press_target, Grip::Move, locked, &event) && toggle.is_none() { object_drag::take(session, &press_target) }
                        on:contextmenu=move |event| super::object_menu::on_context(session, &context_target, event)
                        on:dblclick=move |_| super::object_draw::double_click(session, &double_target)
                        on:click=move |event: leptos::ev::MouseEvent| {
                            if object_drag::ends(session) {
                                return;
                            }
                            if !dna_kit::mac::control_held(&event)
                                && pressed_child(&event).is_none()
                                && runs_click(&event).is_some()
                                && let Some(link) = &link
                            {
                                if let Some(stamp) = session.stamp() {
                                    super::hyperlinks::follow(session, stamp, link, None);
                                }
                                return;
                            }
                            if !dna_kit::mac::control_held(&event) && toggle.is_none() {
                                let how = match (&used, runs_click(&event)) {
                                    (Some(control), _) => form_controls::click(control, &event).map(|how| (control.id, how)),
                                    (None, Some(id)) => Some((id, Some(calc_skin::ObjectUse::Press))),
                                    (None, None) => None,
                                };
                                if let Some((id, how)) = how {
                                    if let Some(how) = how {
                                        form_controls::send(session, sheet, id, how);
                                    }
                                    if let Some(grid) = focus.get_untracked() {
                                        let _ = grid.focus();
                                    }
                                    return;
                                }
                            }
                            let invocation = match toggle.filter(|_| !dna_kit::mac::control_held(&event)) {
                                Some(id) => Invocation {
                                    command: CommandId::new("grid.toggle-checkbox"),
                                    args: serde_json::json!((sheet, id)),
                                },
                                None => Invocation {
                                    command: CommandId::new("grid.select-object"),
                                    args: serde_json::json!((&target, dna_kit::mac::control_held(&event))),
                                },
                            };
                            if session.run(&invocation).is_ok() && let Some(grid) = focus.get_untracked() {
                                let _ = grid.focus();
                            }
                        }>
                        {inside}
                    </button>
                    {move || outlined().filter(|rect| rect.width != width || rect.height != height).map(|rect| view! {
                        <span class="dna-object-outline" aria-hidden="true" style:left=pixels(rect.x) style:top=pixels(rect.y)
                            style:width=pixels(rect.width) style:height=pixels(rect.height)></span>
                    })}
                    {parts}
                    {handles}
                    {choices}
                    {buttons}
                }.into_any())
            }).collect();
            if fragments.is_empty() {
                continue;
            }
            let (pane_left, pane_top) = pane_place(column, row, scroll, range);
            panes.push(view! {
                <div class="dna-sheet-objects" data-object-pane=pane
                    style:left=pane_left style:top=pane_top
                    style:width=pixels(column.extent) style:height=pixels(row.extent)
                    on:pointermove=move |event| object_drag::pulls(session, &event)
                    on:pointerup=move |event| object_drag::release(session, &event)
                    on:pointercancel=move |_| { object_drag::cancel(session); }>
                    {fragments.collect_view()}
                </div>
            });
        }
    }
    panes.collect_view().into_any()
}

/// The kinds of the selected worksheet objects, as a ribbon's contextual tabs name them: `chart`, `picture`,
/// `shape` (a shape, text box, connector or group) and `control`. Sorted, each once. A name the sheet does not
/// hold gives nothing.
pub(super) fn target_kinds(objects: &WorksheetObjects, names: &[String]) -> Vec<String> {
    let controls = control_ids(objects);
    let mut kinds = BTreeSet::new();
    for name in names {
        let chart = objects.charts.iter().any(|chart| matches!(&chart.source, SourceRef::Object { name: held, .. } if held == name))
            || objects.hidden_charts.iter().any(|(_, held)| held == name);
        if chart {
            kinds.insert("chart");
        }
        if objects.controls.iter().any(|control| &control.name == name)
            || objects.hidden_controls.iter().any(|(_, _, held)| held == name)
        {
            kinds.insert("control");
        }
        for drawing in objects.drawings.iter().filter(|drawing| &drawing.name == name && !controls.contains(&drawing.id)) {
            kinds.insert(match drawing.kind {
                DrawingKind::Picture => "picture",
                DrawingKind::Slicer => "slicer",
                _ => "shape",
            });
        }
    }
    kinds.into_iter().map(str::to_owned).collect()
}
