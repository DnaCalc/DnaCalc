//! The shapes that lie in a chart (dc-3zb90), changed by the same rules as those of a sheet. Their numbers start again in
//! each chart, so outside the document model one of them goes by a number that names its chart too ([`id_in`]).

use crate::shapes::{self, ShapeChange};
use crate::{CellEdit, HostState};
use calc_doc_model::{Chart, ChartAnchor, ChartShape, ChartShapeEnd, Shape};
use calc_value::SheetId;
use std::borrow::Cow;
use std::sync::Mutex;

/// The charts' parts that a number names, by their place here.
static PARTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Set in the number of a shape in a chart.
const IN_CHART: u32 = 0x8000_0000;
const EMU_PER_POINT: f64 = 12_700.0;
const WHOLE: f64 = 1_000_000.0;

/// The number that the shape `own` of the chart `part` goes by; `None` for a number too large for it.
pub(crate) fn id_in(part: &str, own: u32) -> Option<u32> {
    let mut parts = PARTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = parts.iter().position(|held| held == part).unwrap_or_else(|| {
        parts.push(part.to_owned());
        parts.len() - 1
    });
    (own <= 0xFFFF && at < 0x8000).then_some(IN_CHART | (at as u32) << 16 | own)
}

/// The chart's part and the shape's own number, for a number that [`id_in`] gave.
pub(crate) fn place_of(id: u32) -> Option<(String, u32)> {
    let parts = PARTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let part = (id & IN_CHART != 0).then(|| parts.get((id >> 16 & 0x7FFF) as usize)).flatten()?;
    Some((part.clone(), id & 0xFFFF))
}

/// Gives the shape and those in it the numbers that `with` has for theirs.
fn renumber(shape: &mut Shape, with: &dyn Fn(u32) -> Option<u32>) -> Option<()> {
    shape.id = with(shape.id)?;
    for end in [&mut shape.begin, &mut shape.end].into_iter().flatten() {
        end.shape = with(end.shape)?;
    }
    shape.children.iter_mut().try_for_each(|child| renumber(child, with))
}

/// Excel counts the places in a chart from four points inside its frame: a shape put at 50 lies at 54, and one at the
/// frame's corner is at -4 (Excel 16.0.20729).
pub(crate) const INSET: f64 = 4.0;

/// A place from the frame's corner for one that Excel states.
fn from_frame(change: &mut ShapeChange) {
    use ShapeChange as C;
    let inward = |at: &mut crate::shapes::Points| *at = crate::shapes::Points::new(at.get() + INSET);
    match change {
        C::Add { left, top, .. } | C::AddFreeform { left, top, .. } | C::AddPicture { left, top, .. } | C::AddControl { left, top, .. } | C::AddActiveX { left, top, .. } => [left, top].map(inward),
        C::Place { left, top, .. } => [left, top].map(|at| at.as_mut().map_or((), inward)),
        _ => [(), ()],
    };
}

fn emu(points: f64) -> i64 {
    (points * EMU_PER_POINT).round() as i64
}

/// A place and size, turned a quarter about its middle where the shape's rotation makes its box lie so.
fn turned(shape: &Shape, ((x, y), (w, h)): ((i64, i64), (i64, i64))) -> ((i64, i64), (i64, i64)) {
    if shapes::quarter(shape.rotation) { ((x + (w - h) / 2, y + (h - w) / 2), (h, w)) } else { ((x, y), (w, h)) }
}

/// The chart's shapes as shapes at a place of their own, in a chart of this width and height in points.
fn placed(chart: &Chart, (width, height): (f64, f64)) -> Vec<Shape> {
    chart.shapes.iter().map(|held| {
        let part = |share: i64, whole: f64| emu(share as f64 / WHOLE * whole);
        let (x, y) = (part(held.from.0, width), part(held.from.1, height));
        let (w, h) = match held.to {
            ChartShapeEnd::Corner(right, bottom) => (part(right, width) - x, part(bottom, height) - y),
            ChartShapeEnd::Size(w, h) => (w, h),
        };
        // The shares round; a shape made in a chart of this size states its place itself.
        if held.made {
            let stated = self::held(held.shape.clone(), (width, height));
            if stated.from == held.from && stated.to == held.to {
                let mut shape = held.shape.clone();
                let ((x, y), (w, h)) = turned(&shape, (shape.offset, shape.extent));
                shape.made = true;
                shape.anchor = ChartAnchor::Absolute { x, y, width: w, height: h };
                return shape;
            }
        }
        let mut shape = held.shape.clone();
        shape.made = true;
        shape.anchor = ChartAnchor::Absolute { x, y, width: w, height: h };
        // A turned shape's own box is not the one its place states.
        (shape.offset, shape.extent) = turned(&shape, ((x, y), (w, h)));
        shape
    }).collect()
}

/// A shape as the chart of this size holds it.
fn held(mut shape: Shape, (width, height): (f64, f64)) -> ChartShape {
    let ((x, y), (w, h)) = turned(&shape, (shape.offset, shape.extent));
    let share = |at: i64, whole: f64| (at as f64 / EMU_PER_POINT / whole * WHOLE).round() as i64;
    shape.anchor = ChartAnchor::Absolute { x: 0, y: 0, width: 0, height: 0 };
    ChartShape { from: (share(x, width), share(y, height)), to: ChartShapeEnd::Corner(share(x + w, width), share(y + h, height)), shape, made: true }
}

fn chart_of<'a>(host: &'a HostState, sheet: SheetId, part: &str) -> Option<(&'a Chart, (f64, f64))> {
    let chart = host.model().definitions().charts(sheet).iter().find(|chart| chart.part == part)?;
    let (_, _, width, height) = host.frame_rectangle(sheet, chart);
    (width > 0.0 && height > 0.0).then_some((chart, (width, height)))
}

fn highest(shapes: &[Shape]) -> u32 {
    shapes.iter().map(|shape| shape.id.max(highest(&shape.children))).max().unwrap_or(1)
}

impl HostState {
    /// The shapes that lie in the chart `part`, from the back, by the numbers they go by.
    pub(crate) fn shapes_in_chart(&self, sheet: SheetId, part: &str) -> Vec<Shape> {
        let Some((chart, size)) = chart_of(self, sheet, part) else { return Vec::new() };
        let mut shapes = placed(chart, size);
        for shape in &mut shapes {
            let inset = emu(INSET);
            shape.offset = (shape.offset.0 - inset, shape.offset.1 - inset);
            if let ChartAnchor::Absolute { x, y, .. } = &mut shape.anchor {
                (*x, *y) = (*x - inset, *y - inset);
            }
        }
        shapes.retain_mut(|shape| renumber(shape, &|own| id_in(part, own)).is_some());
        shapes
    }

    /// The shapes among which the shape `id` is: those of the sheet, or of a chart on it.
    pub(crate) fn shapes_beside(&self, sheet: SheetId, id: u32) -> Cow<'_, [Shape]> {
        match place_of(id) {
            Some((part, _)) => Cow::Owned(self.shapes_in_chart(sheet, &part)),
            None => Cow::Borrowed(self.shapes(sheet)),
        }
    }

    /// The number of the next shape in the chart `part`, as the chart has it.
    pub(crate) fn next_in_chart(&self, sheet: SheetId, part: &str) -> u32 {
        chart_of(self, sheet, part).map_or(2, |(chart, size)| highest(&placed(chart, size)) + 1)
    }
}

/// The numbers of the shapes that a change is for.
fn ids(change: &mut ShapeChange) -> Vec<&mut u32> {
    use ShapeChange as C;
    match change {
        C::Add { .. } | C::AddFreeform { .. } | C::AddSlicer { .. } | C::AddPicture { .. } | C::AddControl { .. } | C::AddActiveX { .. } | C::Paste { .. } | C::InChart { .. } => Vec::new(),
        C::Group { ids } => ids.iter_mut().collect(),
        C::Connect { id, shape, .. } => vec![id, shape],
        C::TextLink { id, .. } | C::Delete { id } | C::FillPicture { id, .. } | C::Name { id, .. } | C::Visibility { id, .. } | C::Description { id, .. }
        | C::Title { id, .. } | C::LockAspect { id, .. } | C::Decorative { id, .. } | C::BlackWhite { id, .. } | C::Shadow { id, .. } | C::Crop { id, .. } | C::Place { id, .. }
        | C::Text { id, .. } | C::TextParts { id, .. } | C::Macro { id, .. } | C::Body { id, .. } | C::Link { id, .. } | C::Follows { id, .. }
        | C::EditAs { id, .. } | C::Adjust { id, .. } | C::Fill { id, .. } | C::Look { id, .. } | C::Effects { id, .. } | C::Line { id, .. } | C::Rotate { id, .. }
        | C::Duplicate { id, .. } | C::Nudge { id, .. } | C::Flip { id, .. } | C::Order { id, .. } | C::Ungroup { id } | C::Slicer { id, .. }
        | C::Disconnect { id, .. } | C::Reroute { id } | C::Preset { id, .. } | C::Reshape { id, .. } => vec![id],
    }
}

/// The change with the shapes' own numbers and the chart they lie in, where it is for shapes in a chart.
pub(crate) fn within(mut change: ShapeChange) -> Result<(Option<String>, ShapeChange), String> {
    if let ShapeChange::InChart { part, change } = change {
        return Ok((Some(part), *change));
    }
    let mut chart = None;
    for (at, id) in ids(&mut change).into_iter().enumerate() {
        let place = place_of(*id);
        if at > 0 && place.as_ref().map(|place| &place.0) != chart.as_ref() {
            return Err("Shapes on a sheet and in a chart cannot be changed together".into());
        }
        if let Some((part, own)) = place {
            *id = own;
            chart = Some(part);
        }
    }
    Ok((chart, change))
}

/// The edit that makes `change`, its numbers the chart's own, among the shapes of the chart `part`.
pub(crate) fn prepare(host: &HostState, sheet: SheetId, part: &str, mut change: ShapeChange) -> Result<Vec<CellEdit>, String> {
    from_frame(&mut change);
    let (chart, size) = chart_of(host, sheet, part).ok_or("The chart no longer exists.")?;
    if matches!(change, ShapeChange::Paste { .. } | ShapeChange::AddSlicer { .. } | ShapeChange::Link { .. }) {
        return Err("This change of a shape in a chart is not available yet (dc-3zb90)".into());
    }
    let before = placed(chart, size);
    let after = shapes::changed(host, sheet, before.clone(), &shapes::Stored::default(), highest(&before) + 1, change)?;
    let mut new = chart.clone();
    new.shapes = after.into_iter().map(|shape| {
        match before.iter().zip(&chart.shapes).find(|(was, _)| was.id == shape.id) {
            Some((was, held)) if *was == shape => Ok(held.clone()),
            Some((_, held)) if !held.made => Err("A shape that the file has in a chart can be deleted, but not changed yet (dc-3zb90)".to_owned()),
            _ if shape.holds_equation() => Err("A shape with an equation cannot be copied or grouped in a chart yet".to_owned()),
            _ => Ok(held(shape, size)),
        }
    }).collect::<Result<_, String>>()?;
    crate::chart_design::replaced(host, sheet, part, new)
}
