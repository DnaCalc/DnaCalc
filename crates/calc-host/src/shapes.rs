//! Worksheet drawing commands for auto shapes, text boxes, lines, connectors and pictures.
//!
//! A command applies one drawing change in a workbook transaction. Positions are given in points
//! from the worksheet's top-left corner and persisted as DrawingML anchors. Supported edits also
//! apply to shapes loaded from a workbook. The host preserves opaque objects such as SmartArt
//! and refuses operations that would rewrite their contents.

use crate::{CellEdit, HostState};
use calc_doc_model::{
    DrawnObject,
    ChartAnchor, DrawingPoint, Shape, ShapeBody, ShapeConnection, ShapeFill, ShapeFit, ShapeKind, ShapeLine, TextSpace,
};
use calc_value::SheetId;
use std::collections::{BTreeMap, BTreeSet};

const EMU_PER_POINT: f64 = 12_700.0;
/// The pixel density shape positions are measured at (dc-piw0 Q9): points are DPI free, a
/// column's pixels scale with it.
const DPI: f64 = crate::facts::REFERENCE_DPI;

/// A length in points as its binary64 bits, so commands compare exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Points(u64);
impl Points {
    /// Store a point-valued coordinate, size, or displacement with its exact bits.
    ///
    /// ```
    /// use calc_host::Points;
    ///
    /// let half_inch = Points::new(36.0);
    /// assert_eq!(half_inch.get(), 36.0);
    /// ```
    pub fn new(points: f64) -> Points {
        Points(points.to_bits())
    }
    /// Recover the point value with the original binary64 bits.
    pub fn get(self) -> f64 {
        f64::from_bits(self.0)
    }
}

/// One change to the drawing objects of a sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeChange {
    /// A new object that lies in a chart.
    InChart {
        /// The chart's part.
        part: String,
        /// The object, its place in points from the chart's corner.
        change: Box<ShapeChange>,
    },
    /// The text of one shape with its paragraphs, and its body, whose runs say how the parts of that text look.
    TextParts {
        /// The shape's identity.
        id: u32,
        /// Each paragraph's text.
        paragraphs: Vec<String>,
        /// How the text looks and where it stands.
        body: Box<calc_doc_model::ShapeBody>,
    },
    /// The shape shows the text of the cell `link` (`Sheet1!$A$1`); `None` leaves it the text it has.
    TextLink {
        /// The shape's identity.
        id: u32,
        /// The cell.
        link: Option<String>,
    },
    /// A new auto shape (`geometry` is the preset name, e.g. `rect`), text box (`rect`) or
    /// line or connector (`line`, `straightConnector1`), its rectangle in points.
    Add {
        /// The drawing object kind.
        kind: ShapeKind,
        /// The DrawingML preset geometry name.
        geometry: String,
        /// The horizontal offset from the worksheet’s left edge, in points.
        left: Points,
        /// The vertical offset from the worksheet’s top edge, in points.
        top: Points,
        /// The rectangle width in points.
        width: Points,
        /// The rectangle height in points.
        height: Points,
        /// Horizontal and vertical flip (a line drawn right to left or bottom to top).
        flips: (bool, bool),
        /// `None`: Excel's default name for the kind.
        name: Option<String>,
    },
    /// A new shape drawn from its own paths, its rectangle in points.
    AddFreeform {
        /// The paths.
        geometry: Box<calc_doc_model::CustomGeometry>,
        /// The horizontal offset from the worksheet’s left edge, in points.
        left: Points,
        /// The vertical offset from the worksheet’s top edge, in points.
        top: Points,
        /// The rectangle width in points.
        width: Points,
        /// The rectangle height in points.
        height: Points,
        /// Its name.
        name: String,
    },
    /// A new picture of the image `bytes` (`content_type` `image/png`, `image/jpeg`, ...), its rectangle in points
    /// Give a slicer other settings; its place stays.
    Slicer {
        /// The shape's identity.
        id: u32,
        /// The settings.
        slicer: Box<calc_doc_model::Slicer>,
    },
    /// Insert a slicer of its ordinary size with its top left corner at this point.
    AddSlicer {
        slicer: Box<calc_doc_model::Slicer>,
        left: Points,
        top: Points,
    },
    /// Fill a shape with an image, stretched over it.
    FillPicture { id: u32, content_type: String, bytes: std::sync::Arc<[u8]> },
    /// The place of an ActiveX control that an add-in puts on the sheet: a white picture until the program shows the
    /// control over it.
    AddControl {
        class: String,
        name: String,
        left: Points,
        top: Points,
        width: Points,
        height: Points,
    },
    /// The place of a control of the Forms library that a macro puts on the sheet ([`HostState::active_x_controls`]), as the
    /// file will keep it.
    AddActiveX {
        id: u32,
        name: String,
        left: Points,
        top: Points,
        width: Points,
        height: Points,
    },
    /// (dc-zjsg.4).
    AddPicture {
        /// The horizontal offset from the worksheet’s left edge, in points.
        left: Points,
        /// The vertical offset from the worksheet’s top edge, in points.
        top: Points,
        /// The rectangle width in points.
        width: Points,
        /// The rectangle height in points.
        height: Points,
        /// The image’s MIME type.
        content_type: String,
        /// The encoded image data.
        bytes: std::sync::Arc<[u8]>,
        /// `cNvPr descr`: the picture's alternative text (Excel writes the file's name).
        description: Option<String>,
        /// The file that a linked picture shows, as a URL; its image is kept in the workbook too.
        link: Option<String>,
        /// `None`: Excel's default name.
        name: Option<String>,
    },
    /// Copies of these objects, each at its left, top, width and height in points, in front of the others.
    Paste {
        /// The copied objects with their new places.
        copies: Vec<(CopiedShape, [Points; 4])>,
    },
    /// Remove a drawing object.
    Delete {
        /// The drawing object ID on this sheet.
        id: u32,
    },
    /// Set the drawing object’s display name.
    Name {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The new display name.
        name: String,
    },
    /// Show or hide a drawing object without changing its properties or position.
    Visibility {
        /// The drawing object ID on this sheet.
        id: u32,
        /// Whether the drawing object is visible.
        visible: bool,
    },
    /// Set the alternative text, or take it away.
    Description {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The new text.
        text: Option<String>,
    },
    /// Say whether the object is only decoration.
    Decorative { id: u32, on: bool },
    /// Set how the object looks in black and white (`bwMode`).
    BlackWhite { id: u32, mode: String },
    /// Set the title that stands beside the alternative text, or take it away.
    Title {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The new title.
        text: Option<String>,
    },
    /// Whether sizing one side of the object sizes the other.
    LockAspect {
        /// The drawing object ID on this sheet.
        id: u32,
        /// Whether its proportions are kept.
        on: bool,
    },
    /// Replace the shadow, or take it away.
    Shadow {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The new shadow.
        shadow: Option<calc_doc_model::ShapeShadow>,
    },
    /// Set the shape's shadow and its other effects.
    Effects {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The new shadow.
        shadow: Option<calc_doc_model::ShapeShadow>,
        /// Glow, soft edges and reflection.
        effects: calc_doc_model::ShapeEffects,
    },
    /// Give the shape another look as a whole.
    Look {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The theme's formats it uses.
        style: Option<Box<calc_doc_model::ShapeStyle>>,
        /// Its own fill.
        fill: ShapeFill,
        /// Its own outline.
        line: Box<ShapeLine>,
        /// Its own shadow.
        shadow: Option<calc_doc_model::ShapeShadow>,
        /// Its other effects.
        effects: calc_doc_model::ShapeEffects,
        /// The look of its text; `None` leaves it.
        body: Option<Box<calc_doc_model::ShapeBody>>,
    },
    /// Show another part of a picture, in the size that part has in the picture as it is now.
    Crop {
        /// The drawing object ID on this sheet.
        id: u32,
        /// What is cut from the left, top, right and bottom, in thousandths of a percent of the image.
        crop: [i64; 4],
    },
    /// Set any of the rectangle’s coordinates or dimensions in points. Each `None` keeps its value.
    Place {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The horizontal offset from the worksheet’s left edge, in points.
        left: Option<Points>,
        /// The vertical offset from the worksheet’s top edge, in points.
        top: Option<Points>,
        /// The rectangle width in points.
        width: Option<Points>,
        /// The rectangle height in points.
        height: Option<Points>,
    },
    /// The text, paragraphs split at `\r`, `\n` or `\r\n`.
    Text {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The replacement text.
        text: String,
    },
    /// Assign the macro a click runs, as the file states it (`[0]!Name`), or take it away.
    Macro {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The macro, or none.
        name: Option<String>,
    },
    /// Replace how the text stands in the shape: its insets, alignment and font.
    Body {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The replacement text formatting.
        body: Box<calc_doc_model::ShapeBody>,
    },
    /// Where a click on the object leads.
    Link {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The link, or none.
        link: Option<calc_doc_model::ShapeLink>,
    },
    /// Whether the sheet's protection covers the object, and whether it prints with the sheet; `None` leaves it.
    Follows {
        /// The drawing object ID on this sheet.
        id: u32,
        /// Covered by the protection.
        locked: Option<bool>,
        /// Printed.
        prints: Option<bool>,
        /// Its text covered by the protection.
        text: Option<bool>,
    },
    /// Whether the shape moves and sizes with cells: `None` or `twoCell`, `oneCell` (moves only), `absolute` (neither).
    EditAs {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The anchor's `editAs`.
        edit_as: Option<String>,
    },
    /// Set all adjust values of the shape's preset.
    Adjust {
        /// The drawing object ID on this sheet.
        id: u32,
        /// Each guide's name and value, as `a:avLst` states them.
        adjust: Vec<(String, i64)>,
    },
    /// Replace the shape’s interior fill.
    Fill {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The replacement interior fill.
        fill: ShapeFill,
    },
    /// Replace the shape’s line or outline formatting.
    Line {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The replacement line formatting.
        line: ShapeLine,
    },
    /// Turn a shape to `rotation` (60,000ths of a degree clockwise, 0 to 21,600,000) about its centre.
    Rotate {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The new clockwise rotation in units of 1/60,000 of a degree.
        rotation: i64,
    },
    /// A copy of a shape (Excel's Duplicate, Ctrl+D) over it, offset by `dx`, `dy` points, in front of everything.
    Duplicate {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The horizontal displacement in points, positive to the right.
        dx: Points,
        /// The vertical displacement in points, positive downward.
        dy: Points,
    },
    /// Move a shape by `dx`, `dy` points (an arrow key's step), kept on the worksheet.
    Nudge {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The horizontal displacement in points, positive to the right.
        dx: Points,
        /// The vertical displacement in points, positive downward.
        dy: Points,
    },
    /// Flip a shape left to right (`horizontal`) or top to bottom, as Excel's Flip Horizontal and Flip Vertical do.
    Flip {
        /// The drawing object ID on this sheet.
        id: u32,
        /// Whether to flip left to right. A false value flips top to bottom.
        horizontal: bool,
    },
    /// Move a shape in the drawing order (dc-zjsg.4).
    Order {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The requested movement in the drawing order.
        order: ShapeOrder,
    },
    /// Group two or more top-level shapes into one group, in their drawing order, where the topmost was.
    Group {
        /// The drawing IDs of the top-level shapes to group.
        ids: Vec<u32>,
    },
    /// Take a group apart: its children become top-level shapes where it was.
    Ungroup {
        /// The drawing object ID on this sheet.
        id: u32,
    },
    /// Glue one end of a connector to a connection site (1-based as VBA counts) of a shape.
    Connect {
        /// The drawing object ID on this sheet.
        id: u32,
        /// Whether to attach the start of the connector. A false value attaches its end.
        begin: bool,
        /// The drawing ID of the shape to attach to.
        shape: u32,
        /// The one-based connection site on the target shape.
        site: u32,
    },
    /// Let go of the shape at one end of a connector, which stays where it is.
    Disconnect {
        /// The drawing object ID on this sheet.
        id: u32,
        /// Whether to let go at the start of the connector.
        begin: bool,
    },
    /// Glue the ends of a connector to those sites of the shapes it joins that are nearest to each other.
    Reroute {
        /// The drawing object ID on this sheet.
        id: u32,
    },
    /// Draw a shape as another preset, such as `ellipse`, or a connector, such as `bentConnector3`.
    Preset {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The preset.
        geometry: String,
    },
    /// Give a freeform other paths and the rectangle that they fill, in points.
    Reshape {
        /// The drawing object ID on this sheet.
        id: u32,
        /// The paths.
        geometry: Box<calc_doc_model::CustomGeometry>,
        /// Left, top, width and height.
        place: [Points; 4],
    },
}

/// A step in the drawing order: Excel's Bring Forward, Send Backward, Bring to Front, Send to Back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeOrder {
    /// Move one position toward the front.
    Forward,
    /// Move one position toward the back.
    Backward,
    /// Move in front of all other objects.
    Front,
    /// Move behind all other objects.
    Back,
}

/// The file's own top-level objects (identity and kind).
#[derive(Default)]
pub(crate) struct Stored(std::collections::BTreeMap<u32, ShapeKind>);

impl Stored {
    fn of(host: &HostState, sheet: SheetId) -> Self {
        Stored(host.loaded().model().definitions().shapes(sheet).iter().map(|s| (s.id, s.kind)).collect())
    }

    fn holds(&self, shape: &Shape) -> bool {
        self.0.get(&shape.id) == Some(&shape.kind)
    }
}

fn contains_kept(shape: &Shape) -> bool {
    shape
        .children
        .iter()
        .any(|c| c.kept.is_some() || contains_kept(c))
}

/// Whether Excel stores the anchor of a shape turned by `rotation` as the shape's box turned a quarter (from 45 up to
/// 135 degrees, and from 225 up to 315).
pub(crate) fn quarter(rotation: i64) -> bool {
    (45.0..135.0).contains(&(rotation as f64 / 60_000.0).rem_euclid(180.0))
}

/// A rectangle's width and height swapped about its centre.
fn swapped((l, t, w, h): (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    (l + w / 2.0 - h / 2.0, t + h / 2.0 - w / 2.0, h, w)
}

/// An object as it was copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedShape {
    /// With the anchor it had on the sheet as it was then.
    shape: Shape,
    /// Whether the file the workbook was opened from holds it.
    stored: bool,
    /// Its left, top, width and height in points.
    place: [Points; 4],
}

impl CopiedShape {
    /// Its left, top, width and height in points.
    pub(crate) fn place(&self) -> [f64; 4] {
        self.place.map(Points::get)
    }

    fn of(host: &HostState, sheet: SheetId, shape: &Shape, file: &Stored) -> Self {
        let stored = file.holds(shape);
        let (l, t, w, h) = anchor_rect(host, sheet, shape, stored);
        CopiedShape { shape: shape.clone(), stored, place: [l, t, w, h].map(Points::new) }
    }

    pub(crate) fn name(&self) -> &str {
        &self.shape.name
    }

    /// The object of that identity to copy. One DNA Calc only keeps as the file stores it has no copy.
    pub(crate) fn take(host: &HostState, sheet: SheetId, id: u32) -> Result<Self, String> {
        let shapes = Frame::new(host, sheet).current(host, sheet);
        let shape = shapes.iter().find(|shape| shape.id == id).ok_or_else(|| refusal("The shape no longer exists"))?;
        if shape.kept.is_some() || contains_kept(shape) {
            return Err(refusal("Ink, SmartArt, an OLE or an ActiveX object cannot be copied yet"));
        }
        Ok(Self::of(host, sheet, shape, &Stored::of(host, sheet)))
    }

    /// The object for another sheet than `sheet`. What the file stores of an object beyond the model is written from its
    /// element in the drawing of its own sheet.
    pub(crate) fn elsewhere(&self, host: &HostState, sheet: SheetId) -> Result<Self, String> {
        let mut copy = self.clone();
        stored_elsewhere(host, sheet, &mut copy.shape, false)?;
        copy.stored = false;
        Ok(copy)
    }

    /// The copy at the anchor rectangle `r` (points) with the identities from `next` on, and which identity became
    /// which.
    fn copy(
        &self, host: &HostState, sheet: SheetId, mut next: u32, r: (f64, f64, f64, f64),
    ) -> (Shape, std::collections::BTreeMap<u32, u32>) {
        type Ids = std::collections::BTreeMap<u32, u32>;
        fn renumber(shape: &mut Shape, next: &mut u32, renumbered: &mut Ids) {
            renumbered.insert(shape.id, *next);
            shape.id = *next;
            *next += 1;
            for child in &mut shape.children {
                renumber(child, next, renumbered);
            }
        }
        // A connector in a copied group glued to a shape of that group is glued to the shape's copy.
        fn reglue(shape: &mut Shape, renumbered: &Ids) {
            for child in &mut shape.children {
                for end in [&mut child.begin, &mut child.end].into_iter().flatten() {
                    if let Some(&id) = renumbered.get(&end.shape) {
                        end.shape = id;
                    }
                }
                reglue(child, renumbered);
            }
        }
        let source = &self.shape;
        let mut copy = source.clone();
        let mut renumbered = Ids::new();
        renumber(&mut copy, &mut next, &mut renumbered);
        reglue(&mut copy, &renumbered);
        copy.copy_of = if self.stored && source.copy_of.is_none() { Some(source.id) } else { source.copy_of };
        // A default name ("Rectangle 3") is renumbered from the copy's identity; one the user gave stays.
        if let Some((base, number)) = source.name.rsplit_once(' ')
            && number.parse::<u32>().ok() == Some(source.id.saturating_sub(1))
        {
            copy.name = format!("{base} {}", copy.id - 1);
        }
        (copy.begin, copy.end) = (None, None);
        // The copy's anchor kind is a new object's (two-cell); its transform follows its anchor.
        set_place(host, sheet, &mut copy, false, (r.0.max(0.0), r.1.max(0.0), r.2, r.3));
        (copy, renumbered)
    }
}

/// Says of an object of `sheet` that goes to another one, and of what is in it, where the file stores it.
fn stored_elsewhere(host: &HostState, sheet: SheetId, shape: &mut Shape, whole_sheet: bool) -> Result<(), String> {
    fn held(shapes: &[Shape], id: u32, kind: ShapeKind) -> bool {
        shapes.iter().any(|shape| shape.id == id && shape.kind == kind || held(&shape.children, id, kind))
    }
    if shape.copy_from.is_some() {
        return Ok(());
    }
    if shape.copy_of.is_none() && held(host.loaded().model().definitions().shapes(sheet), shape.id, shape.kind) {
        shape.copy_of = Some(shape.id);
    }
    if shape.copy_of.is_some() {
        let part = host.loaded().drawing_part(sheet).ok_or_else(|| refusal("The shape's drawing is not in the file"))?;
        shape.copy_from = Some(calc_doc_model::DrawingSource { sheet, part, whole_sheet });
        return Ok(());
    }
    shape.children.iter_mut().try_for_each(|child| stored_elsewhere(host, sheet, child, whole_sheet))
}

/// The object for the file of another workbook, which holds nothing of it: it is written as it is known to be. Its macro
/// stays one of the workbook `book`, or is one of the workbook it comes to.
pub(crate) fn without_file(shape: &mut Shape, book: Option<&str>) {
    (shape.copy_of, shape.copy_from, shape.source_part) = (None, None, None);
    macro_of_book(&mut shape.macro_name, book);
    shape.children.iter_mut().for_each(|child| without_file(child, book));
}

/// The macro that an object of `book` runs, as another workbook names it. Without `book` it is one of that workbook's own.
pub(crate) fn macro_of_book(name: &mut Option<String>, book: Option<&str>) {
    let Some(name) = name.as_mut().filter(|name| !name.is_empty()) else { return };
    let own = name.strip_prefix("[0]!").unwrap_or(name);
    if !own.contains('!') {
        *name = match book {
            Some(book) => format!("'{}'!{own}", crate::linked_books::split(book).1.replace('\'', "''")),
            None => format!("[0]!{own}"),
        };
    }
}

/// The objects of `sheet` for a copy of the whole sheet: each keeps its name, its place and its number.
pub(crate) fn for_sheet_copy(host: &HostState, sheet: SheetId) -> Result<Vec<Shape>, String> {
    let mut shapes = Frame::new(host, sheet).current(host, sheet);
    for shape in &mut shapes {
        // What the file has of an ActiveX control goes apart ([`crate::SheetCopy`]).
        let control = shape.kept.as_deref() == Some("ActiveX control");
        if shape.kept.is_some() && !control || contains_kept(shape) || shape.kind == ShapeKind::Slicer {
            return Err(refusal("Ink, SmartArt, an OLE object or a slicer cannot be copied yet"));
        }
        if !control {
            stored_elsewhere(host, sheet, shape, true)?;
        }
        shape.made = true;
    }
    Ok(shapes)
}

/// A top-level shape's anchor rectangle in points: a stored one's as its anchor states it, one this session made as
/// Excel would anchor its transform.
fn anchor_rect(
    host: &HostState,
    sheet: SheetId,
    shape: &Shape,
    stored: bool,
) -> (f64, f64, f64, f64) {
    if stored {
        host.anchor_rectangle(sheet, &shape.anchor)
    } else {
        let r = host.shape_rectangle(sheet, shape);
        if quarter(shape.rotation) {
            swapped(r)
        } else {
            r
        }
    }
}

/// A top-level shape put at the anchor rectangle `r` (points): its anchor (a stored one keeps its anchor's kind, as
/// Excel moves a one-cell or absolute object as one) and its transform, the anchor's box unturned.
fn set_place(
    host: &HostState,
    sheet: SheetId,
    s: &mut Shape,
    stored: bool,
    r: (f64, f64, f64, f64),
) {
    let (l, t, w, h) = r;
    let emu = |v: f64| (v * EMU_PER_POINT).round() as i64;
    s.anchor = match (stored, &s.anchor) {
        (true, ChartAnchor::OneCell { .. }) => ChartAnchor::OneCell {
            from: host.point_at(sheet, l, t),
            width: emu(w),
            height: emu(h),
        },
        (true, ChartAnchor::Absolute { .. }) => ChartAnchor::Absolute {
            x: emu(l),
            y: emu(t),
            width: emu(w),
            height: emu(h),
        },
        _ => ChartAnchor::TwoCell {
            from: host.point_at(sheet, l, t),
            to: host.point_at(sheet, l + w, t + h),
        },
    };
    let (l, t, w, h) = if quarter(s.rotation) { swapped(r) } else { r };
    s.offset = (emu(l), emu(t));
    s.extent = (emu(w), emu(h));
}

fn emu_of(points: f64) -> i64 {
    (points * EMU_PER_POINT).round() as i64
}

fn refusal(s: &str) -> String {
    format!("{s} (dc-zjsg); nothing changed")
}

/// A shape's default name: Excel numbers it from its id (the first object of a drawing has id 2
/// and is `Rectangle 1`); a line is `Straight Connector N`, a connector `Straight Arrow Connector N`
/// (excel-answers.md Q0, Q1).
fn base_name(kind: ShapeKind, geometry: &str) -> &'static str {
    match (kind, geometry) {
        (ShapeKind::TextBox, _) => "TextBox",
        (ShapeKind::Connector, "line") => "Straight Connector",
        (ShapeKind::Connector, _) => "Straight Arrow Connector",
        (_, preset) => crate::automation::auto_shape_name(preset),
    }
}

/// The place of each shape among all objects. The file's shapes share their places in the file in the order they
/// have now; a new one lies just above the shape before it.
pub fn shape_layers(layers: &[(u32, String)], shapes: impl Iterator<Item = u32> + Clone) -> BTreeMap<u32, u32> {
    let now: BTreeSet<u32> = shapes.clone().collect();
    let mut places = layers.iter().enumerate().filter(|(_, (id, _))| now.contains(id)).map(|(place, _)| place as u32);
    let held: BTreeSet<u32> = layers.iter().map(|(id, _)| *id).collect();
    // An embedded object and its hidden shape in the drawing have one identifier.
    let mut left = shapes.clone().filter(|id| held.contains(id)).count();
    let mut below = 0;
    shapes.map(|id| {
        if held.contains(&id) {
            left -= 1;
            below = places.next().unwrap_or(below);
        } else if left == 0 {
            below = layers.len() as u32;
        }
        (id, below)
    }).collect()
}

/// One object of a sheet's drawing, as `Shapes` counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawingItem {
    /// A chart, by its place in the sheet's charts.
    Chart(usize),
    /// A shape, by its identity.
    Shape(u32),
    /// A form control, by its identity.
    Control(u32),
}

/// The identities a session has issued (see [`HostState::next_drawing_id`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct IssuedIds {
    pub(crate) drawing: std::collections::BTreeMap<SheetId, u32>,
    pub(crate) table_id: u32,
    pub(crate) table_number: u32,
}

impl HostState {
    /// The drawing objects of `sheet` other than charts, in drawing order.
    pub fn shapes(&self, sheet: SheetId) -> &[Shape] {
        self.model().definitions().shapes(sheet)
    }

    /// The objects of `sheet`'s drawing from the bottom to the top, which is how Excel counts
    /// `Shapes` (16.0.20625, dc-jfzn3): the file's in the order it stacks them, then those of this
    /// session in the order they were made.
    pub fn drawing_order(&self, sheet: SheetId) -> Vec<DrawingItem> {
        let layers = self.loaded().sheet(sheet).map_or(&[][..], |sheet| sheet.shapes().layers.as_slice());
        let top = layers.len() as u32;
        let layer = |is: &dyn Fn(&(u32, String)) -> bool| layers.iter().position(is).map_or(top, |at| at as u32);
        let definitions = self.model().definitions();
        let controls = definitions.controls(sheet);
        // Some files carry a hidden DrawingML caption shape with the control's identity.
        let shapes = || {
            let shapes = self.shapes(sheet).iter().map(|shape| shape.id);
            shapes.filter(|id| !controls.iter().any(|control| control.id == *id))
        };
        let places = shape_layers(layers, shapes());
        // Shapes made in this session keep their own order; the charts made between them are told by the counter
        // that both take their identities from.
        let mut made: Vec<u32> = shapes().filter(|id| places[id] == top).collect();
        made.sort_unstable();
        let mut made = made.into_iter();
        let mut items: Vec<((u32, u32), DrawingItem)> = Vec::new();
        for id in shapes() {
            let within = if places[&id] == top { made.next().unwrap_or(id) } else { 0 };
            items.push(((places[&id], within), DrawingItem::Shape(id)));
        }
        for (at, chart) in definitions.charts(sheet).iter().enumerate() {
            // The file's chart keeps its name but not its identity.
            let held = || layer(&|(id, name)| *name == chart.name && !places.contains_key(id));
            let place = chart.drawing_id.map_or_else(|| (held(), 0), |id| (top, id));
            items.push((place, DrawingItem::Chart(at)));
        }
        for control in controls {
            items.push(((layer(&|(id, _)| *id == control.id), 0), DrawingItem::Control(control.id)));
        }
        items.sort_by_key(|(place, _)| *place);
        let mut items: Vec<DrawingItem> = items.into_iter().map(|(_, item)| item).collect();
        let stacking = definitions.stacking(sheet);
        if !stacking.is_empty() {
            // The shapes among themselves have the order of their list.
            let place = |item: &DrawingItem| {
                let object = self.drawn_object(sheet, *item);
                stacking.iter().position(|held| *held == object).unwrap_or(stacking.len())
            };
            items.sort_by_key(place);
            let mut shapes = shapes().filter(|id| stacking.contains(&DrawnObject::Shape(*id)));
            for item in items.iter_mut().filter(|item| matches!(item, DrawingItem::Shape(id) if stacking.contains(&DrawnObject::Shape(*id)))) {
                *item = DrawingItem::Shape(shapes.next().expect("one for each"));
            }
        }
        items
    }

    /// The identity of a chart among the sheet's drawing objects. The file's charts keep it by their names alone, so there
    /// is none where two objects have one name.
    pub(crate) fn chart_identity(&self, sheet: SheetId, chart: &calc_doc_model::Chart) -> Option<u32> {
        chart.drawing_id.or_else(|| {
            let layers = self.loaded().sheet(sheet).map_or(&[][..], |own| own.shapes().layers.as_slice());
            let mut same = layers.iter().filter(|(_, name)| *name == chart.name);
            same.next().filter(|_| same.next().is_none()).map(|(id, _)| *id)
        })
    }

    /// What [`calc_doc_model::Definitions::stacking`] calls `item`.
    pub(crate) fn drawn_object(&self, sheet: SheetId, item: DrawingItem) -> DrawnObject {
        match item {
            DrawingItem::Chart(at) => DrawnObject::Chart(self.model().definitions().charts(sheet)[at].part.clone()),
            DrawingItem::Shape(id) => DrawnObject::Shape(id),
            DrawingItem::Control(id) => DrawnObject::Control(id),
        }
    }

    /// The edits that put the object `moved` of `sheet` in another place among all the others. None where it is there already.
    pub(crate) fn restack(&self, sheet: SheetId, moved: &DrawnObject, order: ShapeOrder) -> Vec<CellEdit> {
        let mut objects: Vec<DrawnObject> = self.drawing_order(sheet).into_iter().map(|item| self.drawn_object(sheet, item)).collect();
        let Some(at) = objects.iter().position(|object| object == moved) else { return Vec::new() };
        let last = objects.len() - 1;
        let to = match order {
            ShapeOrder::Forward => (at + 1).min(last),
            ShapeOrder::Backward => at.saturating_sub(1),
            ShapeOrder::Front => last,
            ShapeOrder::Back => 0,
        };
        if to == at {
            return Vec::new();
        }
        let object = objects.remove(at);
        objects.insert(to, object);
        // The shapes' own list follows.
        let mut shapes = self.shapes(sheet).to_vec();
        let place = |id: u32| objects.iter().position(|object| *object == DrawnObject::Shape(id));
        let mut sorted: Vec<Shape> = shapes.iter().filter(|shape| place(shape.id).is_some()).cloned().collect();
        sorted.sort_by_key(|shape| place(shape.id));
        let mut sorted = sorted.into_iter();
        for shape in shapes.iter_mut().filter(|shape| place(shape.id).is_some()) {
            *shape = sorted.next().expect("one for each");
        }
        let mut edits = Vec::new();
        if shapes != self.shapes(sheet) {
            edits.push(CellEdit::Shapes { sheet, shapes });
        }
        edits.push(CellEdit::Stacking { sheet, order: objects });
        edits
    }

    /// The next shape identity of `sheet`: charts and shapes share one counter that starts at 2
    /// (Excel, dc-piw0 Q1). Within a session an identity is never reused, even after the highest is
    /// deleted; in a reopened file the lowest free one is taken (dc-piw0.10 Q14).
    pub(crate) fn next_drawing_id(&self, sheet: SheetId) -> u32 {
        let charts = self.model().definitions().charts(sheet);
        let anonymous = charts.iter().filter(|c| self.chart_identity(sheet, c).is_none()).count() as u32;
        // Every identity at any depth: a group's children have identities of their own in the drawing.
        fn all(shapes: &[Shape], out: &mut std::collections::BTreeSet<u32>) {
            for shape in shapes {
                out.insert(shape.id);
                all(&shape.children, out);
            }
        }
        let mut used: std::collections::BTreeSet<u32> = charts
            .iter()
            .filter_map(|c| self.chart_identity(sheet, c))
            .chain(2..2 + anonymous)
            .collect();
        all(self.shapes(sheet), &mut used);
        // A deleted stored object's identity is not given again: the save matches stored objects by it.
        all(self.loaded().model().definitions().shapes(sheet), &mut used);
        match self.issued.drawing.get(&sheet) {
            Some(floor) => (*floor).max(used.last().copied().unwrap_or(1)) + 1,
            None => (2u32..).find(|id| !used.contains(id)).unwrap_or(2),
        }
    }

    /// The identity of a new Forms control on `sheet`: each sheet's controls have a block of 1,024 of their own, counted
    /// apart from the shapes (Excel 16.0.20729).
    pub(crate) fn next_control_id(&self, sheet: SheetId) -> u32 {
        let definitions = self.model().definitions();
        if let Some(last) = definitions.controls(sheet).iter().map(|control| control.id).max() {
            return last + 1;
        }
        let block = |id: u32| id / 1024 * 1024;
        let taken = |start: u32| {
            definitions.all_controls().any(|(_, held)| held.iter().any(|control| block(control.id) == start))
                || self.model().sheets().iter().any(|entry| self.active_x_controls(entry.id()).iter().any(|control| block(control.id) == start))
        };
        (1..).map(|n: u32| n * 1024).find(|start| !taken(*start)).expect("a free block") + 1
    }

    /// The language tag Excel writes on every text run it creates (`a:rPr lang`): the machine's
    /// install/regional language, here the host's locale, `en-US` without one (dc-piw0.10 Q15).
    pub(crate) fn run_language(&self) -> String {
        self.options()
            .locale
            .as_ref()
            .map_or("en-US", |profile| profile.id.stable_name())
            .to_owned()
    }

    /// Records the identities that exist now and the loaded file did not have: the counters of the
    /// session (called after every committed change).
    /// The identity of a new ActiveX control on `sheet`. Excel numbers these in blocks of 1,024, of which a sheet's legacy
    /// drawing names its own.
    pub(crate) fn next_active_x_id(&self, sheet: SheetId) -> u32 {
        let mut used = std::collections::BTreeSet::new();
        for (own, control) in &self.active_x.added {
            used.insert((*own == sheet, control.id));
        }
        for entry in self.model().sheets() {
            let own = entry.id();
            let stored = self.loaded().model().definitions().shapes(own);
            used.extend(self.shapes(own).iter().chain(stored).map(|shape| (own == sheet, shape.id)));
            used.extend(self.loaded().worksheet_active_x_controls(own).iter().map(|control| (own == sheet, control.id)));
        }
        used.extend(self.model().definitions().all_controls().flat_map(|(_, held)| held.iter().map(|control| (false, control.id))));
        let block = |id: u32| id / 1024;
        let last = self.active_x.added.iter().filter(|(own, _)| *own == sheet).map(|(_, control)| control.id).max();
        let next = last.and_then(|last| {
            let next = used.iter().filter(|(own, id)| *own && block(*id) == block(last)).map(|(_, id)| id + 1).max()?;
            (block(next) == block(last)).then_some(next)
        });
        // The first blocks are those of the notes that the save numbers itself.
        let above = used.iter().map(|(_, id)| block(*id)).max().unwrap_or(0).max(self.model().sheets().len() as u32);
        next.unwrap_or((above + 1) * 1024 + 1)
    }

    pub(crate) fn note_issued_ids(&mut self) {
        let mut issued = std::mem::take(&mut self.issued);
        for sheet in self.sheets().iter().map(|s| s.id()) {
            let drawing_ids = |model: &calc_doc_model::ModelRoot| -> Vec<u32> {
                model
                    .definitions()
                    .shapes(sheet)
                    .iter()
                    .map(|s| s.id)
                    .chain(
                        model
                            .definitions()
                            .charts(sheet)
                            .iter()
                            .filter_map(|c| c.drawing_id),
                    )
                    .collect()
            };
            let loaded = drawing_ids(self.loaded().model());
            if let Some(top) = drawing_ids(self.model())
                .into_iter()
                .filter(|id| !loaded.contains(id))
                .max()
            {
                let floor = issued.drawing.entry(sheet).or_insert(0);
                *floor = (*floor).max(top);
            }
        }
        let loaded: Vec<&calc_doc_model::Table> = self
            .loaded()
            .model()
            .definitions()
            .tables()
            .iter()
            .collect();
        for table in self.model().definitions().tables() {
            if loaded.iter().any(|t| t.part == table.part) {
                continue;
            }
            issued.table_id = issued.table_id.max(table.id);
            if let Some(number) = table
                .display_name
                .strip_prefix("Table")
                .and_then(|n| n.parse::<u32>().ok())
            {
                issued.table_number = issued.table_number.max(number);
            }
        }
        self.issued = issued;
    }

    /// The id a new table gets: never a used one, never one this session issued before.
    pub(crate) fn next_table_id(&self, tables: &[calc_doc_model::Table]) -> u32 {
        let used: std::collections::BTreeSet<u32> = tables
            .iter()
            .chain(self.loaded().model().definitions().tables().iter())
            .map(|t| t.id)
            .collect();
        if self.issued.table_id == 0 {
            (1u32..).find(|id| !used.contains(id)).unwrap_or(1)
        } else {
            self.issued.table_id.max(used.last().copied().unwrap_or(0)) + 1
        }
    }

    /// The default name of a new table: `Table` and the lowest free number, or, once this session made a
    /// table, the next number after the highest it made (a deleted table's number is not reused).
    pub(crate) fn next_table_name(&self, tables: &[calc_doc_model::Table]) -> String {
        let taken = |n: u32| {
            let name = format!("Table{n}");
            tables.iter().any(|t| {
                calc_value::workbook_names_equal(&t.name, &name)
                    || calc_value::workbook_names_equal(&t.display_name, &name)
            })
        };
        let start = self.issued.table_number + 1;
        let first = if self.issued.table_number == 0 {
            1
        } else {
            start
        };
        format!("Table{}", (first..).find(|n| !taken(*n)).unwrap_or(first))
    }

    /// The maximum digit width in pixels at 96 DPI of the workbook's default font (Aptos Narrow 11
    /// and Calibri 11: 7 px; an unmeasured font falls back to 7 px), which a column width in
    /// characters counts in. The display reads it to draw columns as wide as Excel.
    pub fn default_digit_px(&self) -> f64 {
        crate::facts::maximum_digit_width_at(self.styles(), DPI).unwrap_or(7.0)
    }

    /// The workbook's default (Normal) font name, if known (used by print pagination to select
    /// Calibri vs Aptos Narrow printer rates when both share a 7 px screen digit width).
    pub fn default_font_name(&self) -> Option<&str> {
        crate::facts::default_font_name(self.styles())
    }

    /// The name and size in points of the workbook's default (Normal) font, if known.
    pub fn default_font(&self) -> Option<(&str, f64)> {
        crate::facts::default_font(self.styles())
    }

    /// The default row height in points of the workbook's default font (15 pt for Calibri 11 and
    /// Aptos Narrow 11) when the sheet gives none.
    pub fn default_font_row_points(&self) -> f64 {
        crate::facts::default_row_points(self.styles())
    }

    /// The width in points of a column: whole pixels of the workbook's default font's digit
    /// width (Aptos Narrow 11 and Calibri 11: 7 px), converted at the pixel density.
    pub(crate) fn column_points(&self, sheet: SheetId, column: u32) -> f64 {
        let format = self.model().definitions().axis_layouts().get(
            sheet,
            calc_doc_model::Axis::Columns,
            column,
        );
        self.column_points_of(sheet, format)
    }

    /// A column's width in points with the format `format`.
    pub(crate) fn column_points_of(
        &self,
        sheet: SheetId,
        format: calc_doc_model::AxisFormat,
    ) -> f64 {
        // A font the measure does not know falls back to Calibri 11's 7 pixels.
        let mdw = crate::facts::maximum_digit_width_at(self.styles(), DPI).unwrap_or(7.0);
        if format.hidden() {
            return 0.0;
        }
        let geometry = self.loaded().sheet(sheet).map(|s| s.geometry());
        let pixels = match format
            .size()
            .or_else(|| self.default_column_width(sheet))
        {
            Some(width) => crate::facts::column_pixels(width, mdw),
            None => crate::facts::default_column_pixels(
                geometry.and_then(|g| g.base_column_width).unwrap_or(8.0),
                mdw,
            ),
        };
        pixels * 72.0 / DPI
    }

    /// The width in characters Excel shows for a column (8.43 for the default column of a Calibri
    /// workbook; 0 when hidden): what `Range.Text` fits a General number into. The same measure as
    /// the workbook facts' `column_width` (`CELL("width")`).
    pub(crate) fn column_characters(&self, sheet: SheetId, column: u32) -> f64 {
        let format = self.model().definitions().axis_layouts().get(
            sheet,
            calc_doc_model::Axis::Columns,
            column,
        );
        self.column_characters_of(sheet, format)
    }

    pub(crate) fn column_characters_of(
        &self,
        sheet: SheetId,
        format: calc_doc_model::AxisFormat,
    ) -> f64 {
        let mdw = crate::facts::maximum_digit_width_at(self.styles(), 96.0).unwrap_or(7.0);
        if format.hidden() {
            return 0.0;
        }
        let geometry = self.loaded().sheet(sheet).map(|s| s.geometry());
        match format
            .size()
            .or_else(|| self.default_column_width(sheet))
        {
            Some(width) => crate::facts::shown_characters(width, mdw),
            None => {
                let base = geometry.and_then(|g| g.base_column_width).unwrap_or(8.0);
                let pixels = crate::facts::default_column_pixels(base, mdw);
                (((pixels - 5.0) / mdw * 100.0 + 0.5).trunc() / 100.0).max(0.0)
            }
        }
    }

    /// The width a sheet states for its columns that have none of their own: the authored one, else the file's.
    pub(crate) fn default_column_width(&self, sheet: SheetId) -> Option<f64> {
        self.model()
            .definitions()
            .axis_layouts()
            .default_column_width(sheet)
            .map(calc_doc_model::FiniteNumber::get)
            .or_else(|| self.loaded().sheet(sheet).and_then(|s| s.geometry().default_column_width))
    }

    pub(crate) fn row_points(&self, sheet: SheetId, row: u32) -> f64 {
        let format =
            self.model()
                .definitions()
                .axis_layouts()
                .get(sheet, calc_doc_model::Axis::Rows, row);
        self.row_points_of(sheet, format)
    }

    /// A row's height in points with the format `format`.
    pub(crate) fn row_points_of(&self, sheet: SheetId, format: calc_doc_model::AxisFormat) -> f64 {
        if format.hidden() {
            return 0.0;
        }
        format
            .size()
            .unwrap_or_else(|| self.default_row_points(sheet))
    }

    pub(crate) fn default_row_points(&self, sheet: SheetId) -> f64 {
        self.model()
            .definitions()
            .axis_layouts()
            .default_row_height(sheet)
            .map(calc_doc_model::FiniteNumber::get)
            .unwrap_or_else(|| self.imported_row_points(sheet))
    }

    fn imported_row_points(&self, sheet: SheetId) -> f64 {
        self.loaded()
            .sheet(sheet)
            .and_then(|s| s.geometry().default_row_height)
            .unwrap_or_else(|| self.default_font_row_points())
    }

    /// The sheet's x offset, in points, of the left edge of zero-based `column`.
    pub fn column_left(&self, sheet: SheetId, column: u32) -> f64 {
        (0..column).map(|c| self.column_points(sheet, c + 1)).sum()
    }
    /// The sheet's y offset, in points, of the top edge of zero-based `row`.
    pub fn row_top(&self, sheet: SheetId, row: u32) -> f64 {
        (0..row).map(|r| self.row_points(sheet, r + 1)).sum()
    }

    /// The cell anchor point of the sheet position (`x`, `y`) in points.
    pub(crate) fn point_at(&self, sheet: SheetId, x: f64, y: f64) -> DrawingPoint {
        let (mut column, mut left) = (0u32, 0.0f64);
        while column < 16383 {
            let width = self.column_points(sheet, column + 1);
            if left + width > x {
                break;
            }
            left += width;
            column += 1;
        }
        let (mut row, mut top) = (0u32, 0.0f64);
        while row < 1_048_575 {
            let height = self.row_points(sheet, row + 1);
            if top + height > y {
                break;
            }
            top += height;
            row += 1;
        }
        DrawingPoint {
            column,
            column_offset: ((x - left) * EMU_PER_POINT).round() as i64,
            row,
            row_offset: ((y - top) * EMU_PER_POINT).round() as i64,
        }
    }

    /// The top left of the cell at 1-based `row` and `column`, in points from the worksheet's top left.
    pub fn cell_corner(&self, sheet: SheetId, row: u32, column: u32) -> (f64, f64) {
        let x = (1..column)
            .map(|c| self.column_points(sheet, c))
            .sum::<f64>();
        let y = (1..row).map(|r| self.row_points(sheet, r)).sum::<f64>();
        (x, y)
    }

    /// Where a form control of the sheet is now, in points.
    pub fn control_rectangle(&self, sheet: SheetId, control: &calc_doc_model::FormControl) -> (f64, f64, f64, f64) {
        let anchor = self.current_anchor(sheet, &control.anchor, control.edit_as.as_deref(), false);
        self.anchor_rectangle(sheet, anchor.as_ref().unwrap_or(&control.anchor))
    }

    /// The anchor that this session's inserted and deleted rows and columns move to `anchor`; `None` where a corner lies in
    /// inserted cells.
    pub(crate) fn stored_anchor(&self, sheet: SheetId, anchor: &ChartAnchor, edit_as: Option<&str>) -> Option<ChartAnchor> {
        Frame::new(self, sheet).map_anchor(anchor, edit_as, true)
    }

    /// Return the anchor rectangle as left, top, width and height in points.
    ///
    /// Cell-based anchors use the sheet’s current column widths and row heights.
    pub fn anchor_rectangle(&self, sheet: SheetId, anchor: &ChartAnchor) -> (f64, f64, f64, f64) {
        // A file can name any number: past the sheet's edge there are no more columns or rows.
        let x = |p: &DrawingPoint| {
            (1..=p.column.min(calc_doc_model::Axis::Columns.size()))
                .map(|c| self.column_points(sheet, c))
                .sum::<f64>()
                + p.column_offset as f64 / EMU_PER_POINT
        };
        let y = |p: &DrawingPoint| {
            self.rows_points(sheet, p.row.min(calc_doc_model::Axis::Rows.size())) + p.row_offset as f64 / EMU_PER_POINT
        };
        let (left, top, width, height) = match anchor {
            ChartAnchor::TwoCell { from, to } => {
                let (left, top) = (x(from), y(from));
                (left, top, x(to) - left, y(to) - top)
            }
            ChartAnchor::OneCell {
                from,
                width,
                height,
            } => (
                x(from),
                y(from),
                *width as f64 / EMU_PER_POINT,
                *height as f64 / EMU_PER_POINT,
            ),
            ChartAnchor::Absolute {
                x,
                y,
                width,
                height,
            } => (
                *x as f64 / EMU_PER_POINT,
                *y as f64 / EMU_PER_POINT,
                *width as f64 / EMU_PER_POINT,
                *height as f64 / EMU_PER_POINT,
            ),
        };
        (left, top, width.max(0.0), height.max(0.0))
    }

    /// The height of the first `rows` rows together, in points. Only those with a format of their own are looked at.
    fn rows_points(&self, sheet: SheetId, rows: u32) -> f64 {
        let layouts = self.model().definitions().axis_layouts();
        let (mut own, mut listed) = (0.0, 0u32);
        for (_, format) in layouts.bands(sheet, calc_doc_model::Axis::Rows).take_while(|(row, _)| *row <= rows) {
            own += self.row_points_of(sheet, format);
            listed += 1;
        }
        let rest = rows - listed;
        if rest == 0 { own } else { own + f64::from(rest) * self.row_points_of(sheet, layouts.unlisted(sheet, calc_doc_model::Axis::Rows)) }
    }

    /// The cells and offsets of a rectangle on `sheet`: left, top, width and height in points.
    pub fn rectangle_anchor(&self, sheet: SheetId, [left, top, width, height]: [f64; 4]) -> ChartAnchor {
        let point = |x, y| self.point_at(sheet, x, y);
        ChartAnchor::TwoCell { from: point(left, top), to: point(left + width, top + height) }
    }

    /// The left, top, width and height in points of the object of that identity, in a group or by itself.
    pub(crate) fn object_rectangle(&self, sheet: SheetId, id: u32) -> Option<[f64; 4]> {
        fn within(group: &Shape, place: [f64; 4], id: u32) -> Option<[f64; 4]> {
            let space = GroupSpace::of(group, place.into());
            group.children.iter().find_map(|child| {
                let place = space.on_sheet(child);
                if child.id == id { Some(place) } else { within(child, place, id) }
            })
        }
        self.shapes_beside(sheet, id).iter().find_map(|shape| {
            let place = self.shape_rectangle(sheet, shape).into();
            if shape.id == id { Some(place) } else { within(shape, place, id) }
        })
    }

    /// Whether `shape` is one of the file, and neither code nor the rows and columns down to it changed its place since.
    fn stands_as_in_the_file(&self, sheet: SheetId, shape: &Shape) -> bool {
        if shape.made || self.axis_edits.iter().any(|edit| edit.sheet() == sheet) {
            return false;
        }
        let file = self.loaded().model().definitions();
        let (ChartAnchor::TwoCell { from: last, .. } | ChartAnchor::OneCell { from: last, .. }) = &shape.anchor else { return true };
        let last = if let ChartAnchor::TwoCell { to, .. } = &shape.anchor { to } else { last };
        let (now, then) = (self.model().definitions().axis_layouts(), file.axis_layouts());
        let same_cells = |axis, last: u32| {
            let upto = |(index, _): &(u32, calc_doc_model::AxisFormat)| *index <= last + 1;
            now.bands(sheet, axis).take_while(upto).eq(then.bands(sheet, axis).take_while(upto))
        };
        file.shapes(sheet).iter().any(|own| own.id == shape.id && own.anchor == shape.anchor)
            && now.default_row_height(sheet) == then.default_row_height(sheet)
            && now.default_column_width(sheet) == then.default_column_width(sheet)
            && same_cells(calc_doc_model::Axis::Rows, last.row)
            && same_cells(calc_doc_model::Axis::Columns, last.column)
    }

    /// Return the shape rectangle as left, top, width and height in points.
    ///
    /// Cell-based shapes use their stored transform as long as it says the same place as their cells. Absolute shapes use
    /// their anchor.
    pub fn shape_rectangle(&self, sheet: SheetId, shape: &Shape) -> (f64, f64, f64, f64) {
        match shape.anchor {
            ChartAnchor::TwoCell { .. } | ChartAnchor::OneCell { .. } => {
                let stated = (
                    shape.offset.0 as f64 / EMU_PER_POINT,
                    shape.offset.1 as f64 / EMU_PER_POINT,
                    shape.extent.0 as f64 / EMU_PER_POINT,
                    shape.extent.1 as f64 / EMU_PER_POINT,
                );
                let now = if shape.made { None } else { self.current_anchor(sheet, &shape.anchor, shape.edit_as.as_deref(), false) };
                let on_cells = self.anchor_rectangle(sheet, now.as_ref().unwrap_or(&shape.anchor));
                let on_cells = if quarter(shape.rotation) { swapped(on_cells) } else { on_cells };
                // A file's transform can differ from its cells by what this screen makes of the widths. Further off it is
                // from before rows or columns went in above: Excel goes by the cells.
                let of_file = self.stands_as_in_the_file(sheet, shape);
                let (down, across) = if of_file { (1.5, 0.03) } else { (0.01, 0.0) };
                let near = |a: f64, b: f64, share: f64| (a - b).abs() < down + share * b.abs();
                if near(stated.0, on_cells.0, across) && near(stated.2, on_cells.2, across)
                    && near(stated.1, on_cells.1, 0.0) && near(stated.3, on_cells.3, 0.0)
                {
                    stated
                } else {
                    on_cells
                }
            }
            ChartAnchor::Absolute {
                x,
                y,
                width,
                height,
            } => (
                x as f64 / EMU_PER_POINT,
                y as f64 / EMU_PER_POINT,
                width as f64 / EMU_PER_POINT,
                height as f64 / EMU_PER_POINT,
            ),
        }
    }
}

/// How many connection sites a preset has (Excel, dc-piw0 Q7): a rectangle, rounded rectangle,
/// text box and diamond 4, an oval 8, an isosceles triangle 6, a line or connector 2.
pub(crate) fn connection_site_count(geometry: &str) -> Option<usize> {
    calc_doc_model::preset_geometry::preset(geometry, &[]).map(|g| g.sites.len())
}

/// A shape's box in points, unturned: a stored one's from its anchor, one this session made from its transform.
fn rectangle(
    host: &HostState,
    sheet: SheetId,
    shapes: &[Shape],
    index: usize,
    stored: &Stored,
) -> (f64, f64, f64, f64) {
    let shape = &shapes[index];
    let r = anchor_rect(host, sheet, shape, stored.holds(shape));
    if quarter(shape.rotation) {
        swapped(r)
    } else {
        r
    }
}

/// Where connection site `site` (counted from 0, as `stCxn idx`) of `shape` is, in points, its box `rect`: from its
/// geometry's definition (a preset's from ECMA-376, a custom geometry's own `cxnLst`), flipped and turned about the
/// box's centre as the shape is. `None` for a site the geometry does not have.
fn site_point(shape: &Shape, rect: (f64, f64, f64, f64), site: u32) -> Option<(f64, f64)> {
    let (fx, fy) = site_unit(shape, rect, site)?;
    let (l, t, w, h) = rect;
    let (cx, cy) = (l + w / 2.0, t + h / 2.0);
    let (x, y) = (l + fx * w - cx, t + fy * h - cy);
    let (sin, cos) = libm::sincos((shape.rotation as f64 / 60_000.0).to_radians());
    Some((cx + x * cos - y * sin, cy + x * sin + y * cos))
}

/// Connection site `site` of `shape` as a share of its (unturned) box, flipped as the shape is.
fn site_unit(shape: &Shape, rect: (f64, f64, f64, f64), site: u32) -> Option<(f64, f64)> {
    let geometry = match (&shape.geometry, &shape.custom_geometry) {
        (None, Some(custom)) => custom.clone(),
        (Some(name), _) => calc_doc_model::preset_geometry::preset(name, &shape.adjust)?,
        (None, None) => calc_doc_model::preset_geometry::preset("rect", &[])?,
    };
    let (w_emu, h_emu) = if shape.extent.0 > 0 && shape.extent.1 > 0 {
        (shape.extent.0 as f64, shape.extent.1 as f64)
    } else {
        (rect.2 * EMU_PER_POINT, rect.3 * EMU_PER_POINT)
    };
    let (mut fx, mut fy) =
        *calc_doc_model::preset_geometry::connection_sites(&geometry, w_emu, h_emu)
            .get(site as usize)?;
    if shape.flip_horizontal {
        fx = 1.0 - fx;
    }
    if shape.flip_vertical {
        fy = 1.0 - fy;
    }
    Some((fx, fy))
}

/// The direction (an axis unit vector on the page, y down) a connector leaves `shape` by its site `site`: out of the
/// box edge the site is on, turned as the shape is. `None` for a site not on an edge or a shape not turned a quarter
/// multiple (the direction would be a guess).
fn site_exit(shape: &Shape, rect: (f64, f64, f64, f64), site: u32) -> Option<(i32, i32)> {
    if shape.rotation % (90 * 60_000) != 0 {
        return None;
    }
    let (fx, fy) = site_unit(shape, rect, site)?;
    let near = |v: f64, to: f64| (v - to).abs() < 1e-6;
    let local = match (fx, fy) {
        (x, y) if near(x, 0.0) && !near(y, 0.0) && !near(y, 1.0) => (-1.0, 0.0),
        (x, y) if near(x, 1.0) && !near(y, 0.0) && !near(y, 1.0) => (1.0, 0.0),
        (x, y) if near(y, 0.0) && !near(x, 0.0) && !near(x, 1.0) => (0.0, -1.0),
        (x, y) if near(y, 1.0) && !near(x, 0.0) && !near(x, 1.0) => (0.0, 1.0),
        _ => return None,
    };
    let v = turned(local, shape.rotation);
    Some((v.0.round() as i32, v.1.round() as i32))
}

/// The connectors glued to the shape `id` (dc-zjsg.5), each rerouted ([`reroute`]). A turned connector is left as it is.
fn reroute_connectors(
    host: &HostState,
    sheet: SheetId,
    shapes: &mut [Shape],
    id: u32,
    originals: &Stored,
) {
    let glued: Vec<usize> = (0..shapes.len())
        .filter(|&i| {
            [shapes[i].begin, shapes[i].end]
                .iter()
                .any(|e| e.is_some_and(|e| e.shape == id))
        })
        .collect();
    for index in glued {
        reroute(host, sheet, shapes, index, originals);
    }
}

/// `v` turned clockwise (on the page, y down) by `rotation` 60,000ths of a degree.
fn turned(v: (f64, f64), rotation: i64) -> (f64, f64) {
    let (sin, cos) = libm::sincos((rotation as f64 / 60_000.0).to_radians());
    (v.0 * cos - v.1 * sin, v.0 * sin + v.1 * cos)
}

/// The connector at `index` redrawn between its ends as Excel reroutes one when a shape it joins moves or it is
/// glued: a glued end at its site, a free end where it was. The connector keeps its geometry, its turn and its
/// adjust values (an elbow's middle leg stays at its share of the box); its box is the one that, turned as the
/// connector is, runs from the start to the end, and its flips say which corner it starts from. A connector turned a
/// quarter (the usual elbow between a bottom and a top site) is anchored on that box turned, as Excel stores it.
fn reroute(
    host: &HostState,
    sheet: SheetId,
    shapes: &mut [Shape],
    index: usize,
    originals: &Stored,
) {
    let (l, t, w, h) = rectangle(host, sheet, shapes, index, originals);
    let c = &shapes[index];
    let mut rotation = c.rotation;
    let centre = (l + w / 2.0, t + h / 2.0);
    let corner = (
        if c.flip_horizontal { w / 2.0 } else { -w / 2.0 },
        if c.flip_vertical { h / 2.0 } else { -h / 2.0 },
    );
    let at = |v: (f64, f64)| {
        let v = turned(v, rotation);
        (centre.0 + v.0, centre.1 + v.1)
    };
    let mut start = at(corner);
    let mut end = at((-corner.0, -corner.1));
    let end_point = |connection: Option<calc_doc_model::ShapeConnection>| {
        let connection = connection?;
        let target = shapes.iter().position(|s| s.id == connection.shape)?;
        site_point(
            &shapes[target],
            rectangle(host, sheet, shapes, target, originals),
            connection.site,
        )
    };
    if let Some(p) = end_point(c.begin) {
        start = p;
    }
    if let Some(p) = end_point(c.end) {
        end = p;
    }
    // An elbow or curved connector glued at both ends keeps its route while that still leaves the start and reaches the
    // end the way the sites face; otherwise it takes the class and turn that do (`elbow_route`). Curved connectors follow
    // the same site/turn rule as bent connectors (Excel's three curved routes in docs/plan/windows-evidence/ww2-connectors).
    let mut new_class = None;
    if let (Some(a), Some(b)) = (c.begin, c.end) {
        let info = |connection: calc_doc_model::ShapeConnection| {
            let target = shapes.iter().position(|s| s.id == connection.shape)?;
            let rect = rectangle(host, sheet, shapes, target, originals);
            Some((site_exit(&shapes[target], rect, connection.site)?, rect))
        };
        if let (Some((d1, ra)), Some((d2, rb)), Some((prefix, class))) = (
            info(a),
            info(b),
            c.geometry.as_deref().and_then(elbow_class),
        ) {
            let adjust = |name: &str| {
                c.adjust
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or(0.5, |(_, v)| *v as f64 / 100_000.0)
            };
            let current = [adjust("adj1"), adjust("adj2"), adjust("adj3")];
            let gap = |(a0, a1): (f64, f64), (b0, b1): (f64, f64)| -> Option<f64> {
                if a1 < b0 - 0.01 {
                    Some((a1 + b0) / 2.0)
                } else if b1 < a0 - 0.01 {
                    Some((b1 + a0) / 2.0)
                } else {
                    None
                }
            };
            let between = Between {
                gap_mid: (
                    gap((ra.0, ra.0 + ra.2), (rb.0, rb.0 + rb.2)),
                    gap((ra.1, ra.1 + ra.3), (rb.1, rb.1 + rb.3)),
                ),
                bounds: (
                    ra.0.min(rb.0),
                    ra.1.min(rb.1),
                    (ra.0 + ra.2).max(rb.0 + rb.2),
                    (ra.1 + ra.3).max(rb.1 + rb.3),
                ),
            };
            if let Some((class, rot, changed)) =
                elbow_route(start, end, d1, d2, class, rotation, current, &between)
            {
                new_class = changed.map(|a| (prefix, class, a));
                rotation = rot;
            }
        }
    }
    // The run from start to end in the connector's own (unturned) frame.
    let d = turned((end.0 - start.0, end.1 - start.1), -rotation);
    let (w, h) = (d.0.abs(), d.1.abs());
    let centre = ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0);
    let unturned = (centre.0 - w / 2.0, centre.1 - h / 2.0, w, h);
    let anchor = if quarter(rotation) {
        swapped(unturned)
    } else {
        unturned
    };
    let anchor = (anchor.0.max(0.0), anchor.1.max(0.0), anchor.2, anchor.3);
    let stored = originals.holds(&shapes[index]);
    let c = &mut shapes[index];
    c.rotation = rotation;
    set_place(host, sheet, c, stored, anchor);
    if let Some((prefix, class, a)) = new_class {
        c.geometry = Some(format!("{prefix}{class}"));
        c.adjust = (1..class.saturating_sub(1))
            .map(|i| {
                (
                    format!("adj{i}"),
                    (a[i as usize - 1] * 100_000.0).round() as i64,
                )
            })
            .collect();
    }
    c.flip_horizontal = d.0 < 0.0;
    c.flip_vertical = d.1 < 0.0;
}

/// The preset family (`"bentConnector"` or `"curvedConnector"`) and class (2 to 5) of a routed connector's preset name.
fn elbow_class(geometry: &str) -> Option<(&'static str, u32)> {
    for prefix in ["bentConnector", "curvedConnector"] {
        if let Some(rest) = geometry.strip_prefix(prefix) {
            return rest
                .parse()
                .ok()
                .filter(|k| (2..=5).contains(k))
                .map(|k| (prefix, k));
        }
    }
    None
}

/// The path of an elbow connector of `class` in its own frame (start at the origin, end at (w, h)); `a` are its three
/// adjust values as shares.
fn elbow_path(class: u32, (w, h): (f64, f64), a: [f64; 3]) -> Vec<(f64, f64)> {
    match class {
        2 => vec![(0.0, 0.0), (w, 0.0), (w, h)],
        3 => vec![(0.0, 0.0), (a[0] * w, 0.0), (a[0] * w, h), (w, h)],
        4 => vec![
            (0.0, 0.0),
            (a[0] * w, 0.0),
            (a[0] * w, a[1] * h),
            (w, a[1] * h),
            (w, h),
        ],
        _ => vec![
            (0.0, 0.0),
            (a[0] * w, 0.0),
            (a[0] * w, a[1] * h),
            (a[2] * w, a[1] * h),
            (a[2] * w, h),
            (w, h),
        ],
    }
}

/// Whether an elbow of `class`, turned `rotation`, drawn from `start` to `end` (flipped as the run needs), leaves the
/// start in direction `d1`, arrives against `d2` (the direction the end's site faces out) and never doubles back.
fn elbow_fits(
    start: (f64, f64),
    end: (f64, f64),
    d1: (i32, i32),
    d2: (i32, i32),
    class: u32,
    rotation: i64,
    a: [f64; 3],
) -> bool {
    let run = turned((end.0 - start.0, end.1 - start.1), -rotation);
    let (w, h) = (run.0.abs(), run.1.abs());
    let flip = (
        if run.0 < 0.0 { -1.0 } else { 1.0 },
        if run.1 < 0.0 { -1.0 } else { 1.0 },
    );
    let page: Vec<(f64, f64)> = elbow_path(class, (w, h), a)
        .into_iter()
        .map(|(x, y)| {
            let v = turned(((x - w / 2.0) * flip.0, (y - h / 2.0) * flip.1), rotation);
            (v.0 + (start.0 + end.0) / 2.0, v.1 + (start.1 + end.1) / 2.0)
        })
        .collect();
    let mut directions: Vec<(i32, i32)> = Vec::new();
    for pair in page.windows(2) {
        let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
        if dx.abs() < 0.01 && dy.abs() < 0.01 {
            continue;
        }
        if dx.abs() > 0.01 && dy.abs() > 0.01 {
            return false;
        }
        directions.push((
            if dx.abs() > 0.01 {
                dx.signum() as i32
            } else {
                0
            },
            if dy.abs() > 0.01 {
                dy.signum() as i32
            } else {
                0
            },
        ));
    }
    let (Some(&first), Some(&last)) = (directions.first(), directions.last()) else {
        return false;
    };
    let doubles_back = directions
        .windows(2)
        .any(|p| p[0].0 == -p[1].0 && p[0].1 == -p[1].1 && (p[0].0 != 0 || p[0].1 != 0));
    first == d1 && last == (-d2.0, -d2.1) && !doubles_back
}

/// How far past a shape's edge an elbow goes to turn round it, in points (Excel-measured: dw3 Windows item 4).
const ELBOW_STANDOFF: f64 = 18.0;

/// What the route between two glued shapes goes by: the midpoint of the gap between their boxes along each page axis
/// (`None` where they overlap along it) and their joint box (left, top, right, bottom).
struct Between {
    gap_mid: (Option<f64>, Option<f64>),
    bounds: (f64, f64, f64, f64),
}

/// How an elbow connector of `class`, turned `rotation` with adjust shares `current`, is to run from `start` to `end`
/// when its ends leave by `d1` and face `d2`: `(class, turn, None)` if the same class and turn with its adjust
/// values still fit (kept as Excel keeps them), else the first of the classes 2 to 5, and quarter turns starting from
/// the current one, that fits, with the adjust values (shares) that do: a middle leg at the midpoint of the gap
/// between the two shapes' boxes, or, where the route must go round (or the shapes overlap along that axis, so there
/// is no gap), a leg [`ELBOW_STANDOFF`] outside their joint box (Excel-measured: dw3 Windows item 4; ww2's Curve3,
/// test dz2_dc_zjsg_5__curved_detours_match_excels_ww2_routes). `None` if nothing fits: the connector is left as it
/// was.
fn elbow_route(
    start: (f64, f64),
    end: (f64, f64),
    d1: (i32, i32),
    d2: (i32, i32),
    class: u32,
    rotation: i64,
    current: [f64; 3],
    between: &Between,
) -> Option<(u32, i64, Option<[f64; 3]>)> {
    let (class, rotation, adjust) =
        elbow_route_any(start, end, d1, d2, class, rotation, current, between)?;
    // Excel stores a quarter-turned run against the connector's y as flipH and the turn half a turn on (rot 90 -> 270
    // with flipH, dw2 Windows item 4); an unturned horizontal-start connector keeps rot 0 with flipV (dw3 item 4 c4).
    let used = adjust.unwrap_or(current);
    let run = turned((end.0 - start.0, end.1 - start.1), -rotation);
    let other = (rotation + 180 * 60_000).rem_euclid(360 * 60_000);
    if quarter(rotation) && run.1 < -0.01 && elbow_fits(start, end, d1, d2, class, other, used) {
        return Some((class, other, adjust));
    }
    Some((class, rotation, adjust))
}

/// The adjust values a leg across one page axis can take, as shares of the run from `a` to `b` along it: first the
/// midpoint of the gap between the shapes (`None` where they overlap along the axis), then [`ELBOW_STANDOFF`] past the
/// joint box `(low, high)` beyond the end, then the same short of it before the start. A run shorter than half a point
/// takes the middle only.
fn leg_shares(mid: Option<f64>, (low, high): (f64, f64), a: f64, b: f64) -> Vec<Option<f64>> {
    let size = b - a;
    if size.abs() <= 0.5 {
        return vec![Some(0.5)];
    }
    let mid = mid.map(|m| {
        let s = (m - a) / size;
        if s > 0.01 && s < 0.99 { s } else { 0.5 }
    });
    let (before, after) = (
        (low - ELBOW_STANDOFF - a) / size,
        (high + ELBOW_STANDOFF - a) / size,
    );
    vec![mid, Some(before.max(after)), Some(before.min(after))]
}

fn elbow_route_any(
    start: (f64, f64),
    end: (f64, f64),
    d1: (i32, i32),
    d2: (i32, i32),
    class: u32,
    rotation: i64,
    current: [f64; 3],
    between: &Between,
) -> Option<(u32, i64, Option<[f64; 3]>)> {
    if elbow_fits(start, end, d1, d2, class, rotation, current) {
        return Some((class, rotation, None));
    }
    let quarter_turn = 90 * 60_000;
    let (left, top, right, bottom) = between.bounds;
    let across_x = leg_shares(between.gap_mid.0, (left, right), start.0, end.0);
    let across_y = leg_shares(between.gap_mid.1, (top, bottom), start.1, end.1);
    for k in 2..=5u32 {
        for step in 0..4 {
            let r = (rotation + step * quarter_turn).rem_euclid(4 * quarter_turn);
            let run = turned((end.0 - start.0, end.1 - start.1), -r);
            let (w, h) = (run.0.abs(), run.1.abs());
            // The connector's own x runs along the page's y when it is turned a quarter.
            let (ox, oy) = if quarter(r) {
                (&across_y, &across_x)
            } else {
                (&across_x, &across_y)
            };
            // Fewest detours first, then the shortest path; between equals, the leg beyond the end (ww2's Curve3).
            let mut best: Option<([f64; 3], usize, f64)> = None;
            for (ix1, x1) in ox.iter().enumerate() {
                for (iy2, y2) in oy.iter().enumerate() {
                    for (ix3, x3) in ox.iter().enumerate() {
                        // Unused adjust slots stay at their first option so duplicates are not tried; a used one has a
                        // value (a gap's middle only where there is a gap).
                        let used = match k {
                            2 => [false, false, false],
                            3 => [true, false, false],
                            4 => [true, true, false],
                            _ => [true, true, true],
                        };
                        let picks = [(ix1, x1), (iy2, y2), (ix3, x3)];
                        if picks
                            .iter()
                            .zip(used)
                            .any(|((i, v), u)| if u { v.is_none() } else { *i != 0 })
                        {
                            continue;
                        }
                        let a = picks.map(|(_, v)| v.unwrap_or(0.5));
                        if !elbow_fits(start, end, d1, d2, k, r, a) {
                            continue;
                        }
                        let detours = picks
                            .iter()
                            .zip(used)
                            .filter(|((i, _), u)| *u && *i != 0)
                            .count();
                        let length: f64 = elbow_path(k, (w, h), a)
                            .windows(2)
                            .map(|p| (p[1].0 - p[0].0).abs() + (p[1].1 - p[0].1).abs())
                            .sum();
                        if best.is_none_or(|(_, d, l)| {
                            detours < d || (detours == d && length < l - 0.01)
                        }) {
                            best = Some((a, detours, length));
                        }
                    }
                }
            }
            if let Some((a, _, _)) = best {
                return Some((k, r, Some(a)));
            }
        }
    }
    None
}

/// A new text looks like the first run and the first paragraph of the one before.
fn one_font(shape: &mut Shape) {
    let count = shape.text.as_ref().map_or(1, |text| text.len().max(1));
    let body = &mut shape.body;
    body.runs.clear();
    body.other_parts = false;
    body.alignment = body.alignment.first().map_or_else(Vec::new, |first| vec![first.clone(); count]);
    body.paragraphs = body.paragraphs.first().map_or_else(Vec::new, |first| vec![first.clone(); count]);
}

/// The object of that identity, in a group or by itself.
fn anywhere(shapes: &mut [Shape], id: u32) -> Result<&mut Shape, String> {
    fn within(shapes: &mut [Shape], id: u32) -> Option<&mut Shape> {
        shapes.iter_mut().find_map(|shape| if shape.id == id { Some(shape) } else { within(&mut shape.children, id) })
    }
    let shape = within(shapes, id).ok_or_else(|| refusal("The shape no longer exists"))?;
    if shape.kept.is_some() || contains_kept(shape) {
        return Err(refusal("Ink, SmartArt, an OLE or an ActiveX object is kept as the file stores it"));
    }
    Ok(shape)
}

/// Another text would leave out the equations in this one.
fn without_equations(shape: &Shape) -> Result<(), String> {
    match shape.equations.is_empty() {
        true => Ok(()),
        false => Err(refusal("The text of a shape with an equation in it cannot be changed yet")),
    }
}

/// Whether two texts have the same fonts.
fn same_fonts(a: &ShapeBody, b: &ShapeBody) -> bool {
    (&a.face, a.size, a.bold, a.italic, a.underline, &a.colour, &a.look, &a.runs)
        == (&b.face, b.size, b.bold, b.italic, b.underline, &b.colour, &b.look, &b.runs)
}

/// Put the object `id` of a group at the left, top, width and height `wanted` (points on the sheet, `None` as it is): the
/// group's box then holds its objects again.
fn place_in_group(
    host: &HostState, sheet: SheetId, shapes: &mut [Shape], id: u32, wanted: [Option<f64>; 4], originals: &Stored,
) -> Result<(), String> {
    let index = shapes.iter().position(|group| group.children.iter().any(|child| child.id == id))
        .ok_or_else(|| refusal("An object of a group within a group cannot be moved by itself yet"))?;
    let stored = originals.holds(&shapes[index]);
    let place = anchor_rect(host, sheet, &shapes[index], stored);
    let group = &mut shapes[index];
    if group.rotation != 0 || group.flip_horizontal || group.flip_vertical || contains_kept(group) {
        return Err(refusal("An object of a turned or flipped group cannot be moved by itself yet"));
    }
    let space = GroupSpace::of(group, place);
    let child = group.children.iter_mut().find(|child| child.id == id).expect("found above");
    let held = space.on_sheet(child);
    let now: [f64; 4] = std::array::from_fn(|side| wanted[side].unwrap_or(held[side]));
    if now.iter().any(|side| !side.is_finite() || !(0.0..1.0e7).contains(side)) {
        return Err(refusal("Use a position and size on the worksheet"));
    }
    (child.offset, child.extent) = space.within(now);
    // Its own space becomes the sheet's.
    let mut places: Vec<[f64; 4]> = group.children.iter().map(|child| space.on_sheet(child)).collect();
    for (child, [l, t, w, h]) in group.children.iter_mut().zip(&places) {
        child.offset = (emu_of(*l), emu_of(*t));
        child.extent = (emu_of(*w), emu_of(*h));
    }
    // A turned object takes the room of its box turned.
    for (child, place) in group.children.iter().zip(&mut places) {
        if quarter(child.rotation) {
            *place = swapped((place[0], place[1], place[2], place[3])).into();
        }
    }
    let least = |side: usize| places.iter().map(|place| place[side]).fold(f64::MAX, f64::min);
    let most = |side: usize| places.iter().map(|place| place[side] + place[side + 2]).fold(f64::MIN, f64::max);
    let (left, top) = (least(0), least(1));
    set_place(host, sheet, group, stored, (left, top, most(0) - left, most(1) - top));
    (group.child_offset, group.child_extent) = (group.offset, group.extent);
    let anchor = group.anchor;
    for child in &mut group.children {
        child.anchor = anchor;
    }
    Ok(())
}

/// How a group's own space lies on the sheet: the group's place in points, and the space.
pub(crate) struct GroupSpace {
    corner: (f64, f64),
    origin: (i64, i64),
    /// Points for each unit of the space.
    scale: (f64, f64),
}

impl GroupSpace {
    pub(crate) fn of(group: &Shape, (l, t, w, h): (f64, f64, f64, f64)) -> Self {
        let scale = |points: f64, space: i64| if space > 0 { points / space as f64 } else { 1.0 / EMU_PER_POINT };
        Self { corner: (l, t), origin: group.child_offset, scale: (scale(w, group.child_extent.0), scale(h, group.child_extent.1)) }
    }

    /// Left, top, width and height of the group's `child` in points on the sheet.
    pub(crate) fn on_sheet(&self, child: &Shape) -> [f64; 4] {
        [
            self.corner.0 + (child.offset.0 - self.origin.0) as f64 * self.scale.0,
            self.corner.1 + (child.offset.1 - self.origin.1) as f64 * self.scale.1,
            child.extent.0 as f64 * self.scale.0,
            child.extent.1 as f64 * self.scale.1,
        ]
    }

    fn within(&self, [l, t, w, h]: [f64; 4]) -> ((i64, i64), (i64, i64)) {
        let unit = |points: f64, scale: f64| (points / scale).round() as i64;
        (
            (self.origin.0 + unit(l - self.corner.0, self.scale.0), self.origin.1 + unit(t - self.corner.1, self.scale.1)),
            (unit(w, self.scale.0), unit(h, self.scale.1)),
        )
    }
}

pub(crate) fn prepare(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    change: ShapeChange,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(refusal("The workbook changed; read the shapes again"));
    }
    // A worksheet added since the file was opened has no loaded part; the save writes it from the model.
    let source = host.loaded().sheet(sheet);
    let (chart, change) = crate::chart_shapes::within(change)?;
    // The shapes of a chart may be on a chart sheet too.
    if source.is_none() && host.model().sheet_by_id(sheet).is_none_or(|s| chart.is_none() && s.kind() != calc_doc_model::SheetKind::Worksheet) {
        return Err(refusal("Drawing objects need an editable worksheet"));
    }
    if source.is_some_and(|source| source.is_macro_sheet()) || host.objects_are_protected(sheet) {
        return Err(refusal("Drawing objects need an editable worksheet"));
    }
    if host.loaded().workbook_part().ends_with(".bin") {
        return Err(refusal("Save as XLSX and reopen before adding shapes"));
    }
    if let Some(part) = chart {
        return crate::chart_shapes::prepare(host, sheet, &part, change);
    }
    let frame = Frame::new(host, sheet);
    // The file's own top-level objects, by identity (a deleted one's identity is never issued again, so one is
    // stored while it is at the top level with its kind): a stored one's rectangle is its anchor's.
    let originals = &Stored::of(host, sheet);
    let shapes = changed(host, sheet, frame.current(host, sheet), originals, host.next_drawing_id(sheet), change)?;
    finish(host, sheet, &frame, originals, shapes)
}

/// `shapes` after `change`, a new one with the number `next`.
pub(crate) fn changed(
    host: &HostState, sheet: SheetId, mut shapes: Vec<Shape>, originals: &Stored, next: u32, change: ShapeChange,
) -> Result<Vec<Shape>, String> {
    let find = |shapes: &[Shape], id: u32| -> Result<usize, String> {
        let index = shapes
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| refusal("The shape no longer exists"))?;
        if originals.holds(&shapes[index]) {
            return Err(refusal(
                "A shape the file holds cannot be changed yet (dc-zjsg.4)",
            ));
        }
        Ok(index)
    };
    // Saving a drawing edit rewrites or removes its stored element (dc-zjsg.4).
    // A hidden shape changes as any other. Preserved objects keep their stored XML.
    let find_editable = |shapes: &[Shape], id: u32| -> Result<usize, String> {
        let index = shapes
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| refusal("The shape no longer exists"))?;
        let shape = &shapes[index];
        if shape.kept.is_some() || contains_kept(shape) {
            return Err(refusal(
                "Ink, SmartArt, an OLE or an ActiveX object is kept as the file stores it",
            ));
        }
        Ok(index)
    };
    let slicer = |id: u32| shapes.iter().any(|shape| shape.id == id && shape.kind == ShapeKind::Slicer);
    let refused = match &change {
        ShapeChange::Fill { id, .. } | ShapeChange::FillPicture { id, .. } | ShapeChange::Line { id, .. } | ShapeChange::Rotate { id, .. } | ShapeChange::Macro { id, .. } => slicer(*id),
        ShapeChange::Group { ids } => ids.iter().any(|id| slicer(*id)),
        _ => false,
    };
    if refused {
        return Err(refusal("A slicer can be moved and sized, but not grouped, turned or given another outline or a macro"));
    }
    let next_id = || next;
    let finite = |v: f64| v.is_finite() && (-1.0e7..=1.0e7).contains(&v);
    // The shape whose text or text settings change.
    let worded = match &change {
        ShapeChange::Text { id, .. } | ShapeChange::TextParts { id, .. } | ShapeChange::TextLink { id, .. } | ShapeChange::Body { id, .. } => Some(*id),
        _ => None,
    };
    let (class, active_x) = match &change {
        ShapeChange::AddControl { class, .. } => (Some(class.clone()), None),
        ShapeChange::AddActiveX { id, .. } => (None, Some(*id)),
        _ => (None, None),
    };
    match change {
        ShapeChange::AddFreeform { geometry, left, top, width, height, name } => {
            let place = (left.get(), top.get(), width.get(), height.get());
            if ![place.0, place.1, place.2, place.3].into_iter().all(finite) || place.0 < 0.0 || place.1 < 0.0 {
                return Err(refusal("Use a position and size on the worksheet"));
            }
            let anchor = ChartAnchor::Absolute { x: 0, y: 0, width: 0, height: 0 };
            let mut shape = Shape::new(next_id(), name, ShapeKind::Shape, anchor);
            shape.geometry = None;
            shape.custom_geometry = Some(*geometry);
            shape.lang = Some(host.run_language());
            set_place(host, sheet, &mut shape, false, place);
            let from = host.point_at(sheet, place.0, place.1);
            let to = host.point_at(sheet, place.0 + place.2, place.1 + place.3);
            shape.anchor = ChartAnchor::TwoCell { from, to };
            shapes.push(shape);
        }
        ShapeChange::Add {
            kind,
            geometry,
            left,
            top,
            width,
            height,
            flips,
            name,
        } => {
            let (left, top, width, height) = (left.get(), top.get(), width.get(), height.get());
            if ![left, top, width, height].into_iter().all(finite) || left < 0.0 || top < 0.0 {
                return Err(refusal("Use a position and size on the worksheet"));
            }
            if width < 0.0 || height < 0.0 {
                return Err(refusal("Use a non-negative size"));
            }
            if !matches!(
                kind,
                ShapeKind::Shape | ShapeKind::TextBox | ShapeKind::Connector
            ) {
                return Err(refusal("Add an auto shape, text box or connector"));
            }
            let id = next_id();
            let name = match name {
                Some(name) => name,
                None => format!("{} {}", base_name(kind, &geometry), id - 1),
            };
            let from = host.point_at(sheet, left, top);
            let to = host.point_at(sheet, left + width, top + height);
            let mut shape = Shape::new(id, name, kind, ChartAnchor::TwoCell { from, to });
            shape.geometry = Some(geometry);
            shape.lang = Some(host.run_language());
            shape.offset = (
                (left * EMU_PER_POINT).round() as i64,
                (top * EMU_PER_POINT).round() as i64,
            );
            shape.extent = (
                (width * EMU_PER_POINT).round() as i64,
                (height * EMU_PER_POINT).round() as i64,
            );
            (shape.flip_horizontal, shape.flip_vertical) = flips;
            if kind != ShapeKind::Connector {
                // As a new shape is written: text ends at its sides.
                let clip = Some("clip".to_owned());
                (shape.body.vertical_overflow, shape.body.horizontal_overflow) = (clip.clone(), clip);
            }
            shapes.push(shape);
        }
        ShapeChange::Slicer { id, slicer } => {
            let shape = shapes.iter_mut().find(|shape| shape.id == id && shape.slicer.is_some()).ok_or_else(|| refusal("The slicer no longer exists"))?;
            if shape.name == shape.slicer.as_ref().map_or("", |held| &held.name) {
                shape.name.clone_from(&slicer.name);
            }
            shape.slicer = Some(slicer);
        }
        ShapeChange::AddSlicer { slicer, left, top } => {
            // The size that Excel 16.0.20625 gives one.
            let place = (left.get(), top.get(), 144.0, 210.0);
            if ![place.0, place.1].into_iter().all(finite) || place.0 < 0.0 || place.1 < 0.0 {
                return Err(refusal("Use a position on the worksheet"));
            }
            let anchor = ChartAnchor::Absolute { x: 0, y: 0, width: 0, height: 0 };
            let mut shape = Shape::new(next_id(), slicer.name.clone(), ShapeKind::Slicer, anchor);
            shape.edit_as = Some("absolute".into());
            shape.slicer = Some(slicer);
            set_place(host, sheet, &mut shape, false, place);
            shapes.push(shape);
        }
        ShapeChange::AddControl { name, left, top, width, height, .. } | ShapeChange::AddActiveX { name, left, top, width, height, .. } => {
            let place = [left, top, width, height].map(Points::get);
            let [x, y, w, h] = place;
            if !place.into_iter().all(finite) || x < 0.0 || y < 0.0 || w <= 0.0 || h <= 0.0 {
                return Err(refusal("Use a position and size on the worksheet"));
            }
            let anchor = ChartAnchor::TwoCell { from: host.point_at(sheet, x, y), to: host.point_at(sheet, x + w, y + h) };
            let id = active_x.unwrap_or_else(next_id);
            let mut shape = picture(id, name, anchor, place, "image/png".into(), std::sync::Arc::from(WHITE));
            shape.edit_as = Some("oneCell".into());
            shape.lock_aspect = false;
            shape.control = class;
            shape.kept = active_x.map(|_| "ActiveX control".into());
            shapes.push(shape);
        }
        ShapeChange::AddPicture {
            left,
            top,
            width,
            height,
            content_type,
            bytes,
            description,
            link,
            name,
        } => {
            let (left, top, width, height) = (left.get(), top.get(), width.get(), height.get());
            if ![left, top, width, height].into_iter().all(finite)
                || left < 0.0
                || top < 0.0
                || width <= 0.0
                || height <= 0.0
            {
                return Err(refusal("Use a position and size on the worksheet"));
            }
            if !insertable(&content_type) || bytes.is_empty()
            {
                return Err(refusal(
                    "Insert a PNG, JPEG, GIF, BMP, TIFF, EMF or WMF picture",
                ));
            }
            let id = next_id();
            let from = host.point_at(sheet, left, top);
            let to = host.point_at(sheet, left + width, top + height);
            let name = name.unwrap_or_else(|| format!("Picture {}", id - 1));
            let mut shape = picture(id, name, ChartAnchor::TwoCell { from, to }, [left, top, width, height], content_type, bytes);
            // Excel anchors an inserted picture to move with its cells without sizing with them.
            shape.edit_as = Some("oneCell".into());
            shape.description = description;
            if let Some(media) = &mut shape.media {
                media.link = link;
            }
            shapes.push(shape);
        }
        ShapeChange::Delete { id } => {
            // An ActiveX control goes with what the worksheet says of it.
            let index = match shapes.iter().position(|shape| shape.id == id && shape.kept.as_deref() == Some("ActiveX control")) {
                Some(index) => index,
                None => find_editable(&shapes, id)?,
            };
            shapes.remove(index);
            // A connector glued to the deleted shape stays where it is, unglued (Excel).
            for s in &mut shapes {
                for end in [&mut s.begin, &mut s.end] {
                    if end.is_some_and(|e| e.shape == id) {
                        *end = None;
                    }
                }
            }
        }
        ShapeChange::Name { id, name } => {
            // Only a control that the file doesn't hold yet has its name from the drawing object alone.
            let made = host.active_x_is_new(sheet, id).then(|| shapes.iter().position(|shape| shape.id == id)).flatten();
            let shape = match made {
                Some(index) => &mut shapes[index],
                None => anywhere(&mut shapes, id)?,
            };
            if name.is_empty() || name.chars().count() > 255 {
                return Err(refusal("Use a shape name of 1 to 255 characters"));
            }
            shape.name = name;
        }
        ShapeChange::Visibility { id, visible } => {
            anywhere(&mut shapes, id)?.hidden = !visible;
        }
        ShapeChange::Description { id, text } => {
            anywhere(&mut shapes, id)?.description = text;
        }
        ShapeChange::Title { id, text } => anywhere(&mut shapes, id)?.title = text,
        ShapeChange::Decorative { id, on } => anywhere(&mut shapes, id)?.decorative = on,
        ShapeChange::BlackWhite { id, mode } => anywhere(&mut shapes, id)?.black_white = Some(mode),
        ShapeChange::LockAspect { id, on } => anywhere(&mut shapes, id)?.lock_aspect = on,
        ShapeChange::Shadow { id, shadow } => {
            let shape = anywhere(&mut shapes, id)?;
            shape.shadow = shadow;
            shape.effects.own = true;
        }
        ShapeChange::Effects { id, shadow, effects } => {
            let shape = anywhere(&mut shapes, id)?;
            (shape.shadow, shape.effects) = (shadow, effects);
        }
        ShapeChange::Look { id, style, fill, line, shadow, effects, body } => {
            let shape = anywhere(&mut shapes, id)?;
            shape.style = style.map(|style| *style);
            (shape.fill, shape.line) = (fill, *line);
            (shape.shadow, shape.effects) = (shadow, effects);
            if let Some(body) = body {
                shape.body = *body;
            }
        }
        ShapeChange::Crop { id, crop } => {
            let index = find_editable(&shapes, id)?;
            let share = |[l, t, r, b]: [i64; 4]| ((100_000 - l - r) as f64 / 100_000.0, (100_000 - t - b) as f64 / 100_000.0);
            let held = shapes[index].media.as_ref().map_or([0; 4], |media| media.crop);
            let (was, is) = (share(held), share(crop));
            if is.0 <= 0.0 || is.1 <= 0.0 {
                return Err(refusal("A picture keeps some of its image"));
            }
            let stored = originals.holds(&shapes[index]);
            let (l, t, w, h) = anchor_rect(host, sheet, &shapes[index], stored);
            let (wide, high) = (w / was.0, h / was.1);
            let by = |now: i64, before: i64, whole: f64| (now - before) as f64 / 100_000.0 * whole;
            let place = (l + by(crop[0], held[0], wide), t + by(crop[1], held[1], high), wide * is.0, high * is.1);
            shapes[index].media.as_mut().ok_or_else(|| refusal("Only a picture is cropped"))?.crop = crop;
            set_place(host, sheet, &mut shapes[index], stored, (place.0.max(0.0), place.1.max(0.0), place.2, place.3));
        }
        ShapeChange::Place {
            id,
            left,
            top,
            width,
            height,
        } => {
            let wanted = [left, top, width, height].map(|side| side.map(Points::get));
            if !shapes.iter().any(|shape| shape.id == id) {
                place_in_group(host, sheet, &mut shapes, id, wanted, originals)?;
                return Ok(shapes);
            }
            let index = find_editable(&shapes, id)?;
            let stored = originals.holds(&shapes[index]);
            let (l, t, w, h) = anchor_rect(host, sheet, &shapes[index], stored);
            let (l, t, w, h) = (
                left.map_or(l, Points::get),
                top.map_or(t, Points::get),
                width.map_or(w, Points::get),
                height.map_or(h, Points::get),
            );
            if ![l, t, w, h].into_iter().all(finite) || l < 0.0 || t < 0.0 || w < 0.0 || h < 0.0 {
                return Err(refusal("Use a position and size on the worksheet"));
            }
            set_place(host, sheet, &mut shapes[index], stored, (l, t, w, h));
            reroute_connectors(host, sheet, &mut shapes, id, originals);
        }
        ShapeChange::Text { id, text } => {
            let shape = anywhere(&mut shapes, id)?;
            if !matches!(shape.kind, ShapeKind::Shape | ShapeKind::TextBox) {
                return Err(refusal("Only a shape or text box holds text"));
            }
            without_equations(shape)?;
            // A text of its own takes the place of a cell's.
            (shape.text_link, shape.text_link_now) = (None, false);
            // Excel (Q8): a carriage return or CR LF starts a paragraph; a bare line feed stays in
            // its paragraph.
            let normalized = text.replace("\r\n", "\r");
            shape.text = Some(normalized.split('\r').map(str::to_owned).collect());
            if text.is_empty() {
                shape.text = None;
            }
            one_font(shape);
        }
        ShapeChange::TextParts { id, paragraphs, body } => {
            let shape = anywhere(&mut shapes, id)?;
            if !matches!(shape.kind, ShapeKind::Shape | ShapeKind::TextBox) {
                return Err(refusal("Only a shape or text box holds text"));
            }
            without_equations(shape)?;
            (shape.text_link, shape.text_link_now) = (None, false);
            shape.text = paragraphs.iter().any(|text| !text.is_empty()).then_some(paragraphs);
            shape.body = *body;
        }
        ShapeChange::TextLink { id, link } => {
            let shape = anywhere(&mut shapes, id)?;
            if !matches!(shape.kind, ShapeKind::Shape | ShapeKind::TextBox) {
                return Err(refusal("Only a shape or text box shows a cell"));
            }
            without_equations(shape)?;
            // What the cell shows now is kept in the file, as a reader without the cells has it.
            shape.text_link_now = link.is_some();
            shape.text_link = link;
            let shown = host.shown_shape(sheet, shape).text.clone();
            shape.text = shown;
            one_font(shape);
        }
        ShapeChange::Macro { id, name } => {
            anywhere(&mut shapes, id)?.macro_name = name;
        }
        ShapeChange::Body { id, body } => {
            let shape = anywhere(&mut shapes, id)?;
            // Excel gives the equation the font too, which is not written yet.
            if !shape.equations.is_empty() && !same_fonts(&shape.body, &body) {
                return Err(refusal("The font of a text with an equation in it cannot be changed yet"));
            }
            shape.body = *body;
        }
        ShapeChange::Link { id, link } => anywhere(&mut shapes, id)?.link = link,
        ShapeChange::Follows { id, locked, prints, text } => {
            let index = find_editable(&shapes, id)?;
            let shape = &mut shapes[index];
            (shape.locked, shape.prints) = (locked.unwrap_or(shape.locked), prints.unwrap_or(shape.prints));
            shape.locks_text = text.unwrap_or(shape.locks_text);
        }
        ShapeChange::EditAs { id, edit_as } => {
            let control = shapes.iter().position(|shape| shape.id == id && shape.kept.as_deref() == Some("ActiveX control"));
            let index = control.map_or_else(|| find_editable(&shapes, id), Ok)?;
            if originals.holds(&shapes[index]) && !matches!(shapes[index].anchor, ChartAnchor::TwoCell { .. }) {
                return Err(refusal("The file states this shape's place by one cell or none, which is kept"));
            }
            shapes[index].edit_as = edit_as;
        }
        ShapeChange::Adjust { id, adjust } => {
            let index = find_editable(&shapes, id)?;
            shapes[index].adjust = adjust;
        }
        ShapeChange::Fill { id, fill } => {
            let shape = anywhere(&mut shapes, id)?;
            shape.fill = fill;
            if shape.kind != ShapeKind::Picture {
                (shape.media, shape.picture) = (None, None);
            }
        }
        ShapeChange::FillPicture { id, content_type, bytes } => {
            if !insertable(&content_type) || bytes.is_empty() {
                return Err(refusal("Fill it with a PNG, JPEG, GIF, BMP, TIFF, EMF or WMF picture"));
            }
            let shape = anywhere(&mut shapes, id)?;
            if !matches!(shape.kind, ShapeKind::Shape | ShapeKind::TextBox) {
                return Err(refusal("Only a shape or a text box is filled with a picture"));
            }
            let image = calc_doc_model::PictureMedia { part: String::new(), content_type, size: bytes.len() as u64, bytes };
            shape.fill = ShapeFill::Picture(String::new());
            shape.picture = None;
            shape.media = Some(calc_doc_model::ShapePicture { image: Some(image), svg: None, crop: [0; 4], link: None });
        }
        ShapeChange::Line { id, line } => {
            anywhere(&mut shapes, id)?.line = line;
        }
        ShapeChange::Rotate { id, rotation } => {
            let index = find_editable(&shapes, id)?;
            if !(0..21_600_000).contains(&rotation) {
                return Err(refusal("Use a turn from 0 up to 360 degrees"));
            }
            let stored = originals.holds(&shapes[index]);
            let unturned = rectangle(host, sheet, &shapes, index, originals);
            let s = &mut shapes[index];
            s.rotation = rotation;
            let r = if quarter(rotation) {
                swapped(unturned)
            } else {
                unturned
            };
            if r.0 < 0.0 || r.1 < 0.0 {
                return Err(refusal("The turned shape would leave the worksheet"));
            }
            set_place(host, sheet, s, stored, r);
            reroute_connectors(host, sheet, &mut shapes, id, originals);
        }
        ShapeChange::Duplicate { id, dx, dy } => {
            let index = find_editable(&shapes, id)?;
            let (dx, dy) = (dx.get(), dy.get());
            if !finite(dx) || !finite(dy) {
                return Err(refusal("Use a finite offset"));
            }
            let source = CopiedShape::of(host, sheet, &shapes[index], originals);
            let [l, t, w, h] = source.place();
            let (copy, _) = source.copy(host, sheet, next_id(), (l + dx, t + dy, w, h));
            shapes.push(copy);
        }
        ShapeChange::Paste { copies } => {
            let mut next = next_id();
            let mut renumbered = std::collections::BTreeMap::new();
            let first = shapes.len();
            for (source, [l, t, w, h]) in &copies {
                let (mut copy, ids) = source.copy(host, sheet, next, (l.get(), t.get(), w.get(), h.get()));
                let charts = host.model().definitions().charts(sheet);
                if shapes.iter().map(|held| &held.name).chain(charts.iter().map(|chart| &chart.name)).any(|name| *name == copy.name) {
                    copy.name = format!("{} {}", copy.name, copy.id - 1);
                }
                next = ids.values().max().map_or(next, |last| last + 1);
                renumbered.extend(ids);
                shapes.push(copy);
            }
            // A connector copied with the shapes at its ends is glued to their copies.
            for ((source, _), copy) in copies.iter().zip(&mut shapes[first..]) {
                let glued = |end: Option<calc_doc_model::ShapeConnection>| {
                    end.and_then(|end| Some(calc_doc_model::ShapeConnection { shape: *renumbered.get(&end.shape)?, ..end }))
                };
                (copy.begin, copy.end) = (glued(source.shape.begin), glued(source.shape.end));
            }
        }
        ShapeChange::Nudge { id, dx, dy } => {
            let index = find_editable(&shapes, id)?;
            let stored = originals.holds(&shapes[index]);
            let (l, t, w, h) = anchor_rect(host, sheet, &shapes[index], stored);
            let (dx, dy) = (dx.get(), dy.get());
            if !finite(dx) || !finite(dy) {
                return Err(refusal("Use a finite step"));
            }
            let (l, t) = ((l + dx).max(0.0), (t + dy).max(0.0));
            set_place(host, sheet, &mut shapes[index], stored, (l, t, w, h));
            reroute_connectors(host, sheet, &mut shapes, id, originals);
        }
        ShapeChange::Flip { id, horizontal } => {
            let index = find_editable(&shapes, id)?;
            if !matches!(
                shapes[index].kind,
                ShapeKind::Shape | ShapeKind::TextBox | ShapeKind::Picture | ShapeKind::Group
            ) {
                return Err(refusal(
                    "Flip a shape, text box, picture or group; a connector follows its ends",
                ));
            }
            let s = &mut shapes[index];
            // A flip mirrors the turned shape on the page: its own flip toggles and its turn reverses.
            if horizontal {
                s.flip_horizontal = !s.flip_horizontal;
            } else {
                s.flip_vertical = !s.flip_vertical;
            }
            s.rotation = (21_600_000 - s.rotation).rem_euclid(21_600_000);
            reroute_connectors(host, sheet, &mut shapes, id, originals);
        }
        ShapeChange::Order { id, order } => {
            let index = shapes
                .iter()
                .position(|s| s.id == id)
                .ok_or_else(|| refusal("The shape no longer exists"))?;
            let last = shapes.len() - 1;
            let to = match order {
                ShapeOrder::Forward => (index + 1).min(last),
                ShapeOrder::Backward => index.saturating_sub(1),
                ShapeOrder::Front => last,
                ShapeOrder::Back => 0,
            };
            if to == index {
                return Err(refusal(
                    if matches!(order, ShapeOrder::Forward | ShapeOrder::Front) {
                        "The shape is already in front"
                    } else {
                        "The shape is already at the back"
                    },
                ));
            }
            let shape = shapes.remove(index);
            shapes.insert(to, shape);
        }
        ShapeChange::Group { ids } => {
            let mut members = Vec::new();
            for &id in &ids {
                let index = find_editable(&shapes, id)?;
                if members.contains(&index) {
                    return Err(refusal("Name each shape once"));
                }
                members.push(index);
            }
            if members.len() < 2 {
                return Err(refusal("Group two or more shapes"));
            }
            members.sort_unstable();
            let emu = |v: f64| (v * EMU_PER_POINT).round() as i64;
            // The group's box holds its members' anchors; each member is given in the group's child space, which is
            // the worksheet's own (Excel's chOff and chExt equal the group's off and ext).
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            let mut children = Vec::new();
            for &index in &members {
                let stored = originals.holds(&shapes[index]);
                let a = anchor_rect(host, sheet, &shapes[index], stored);
                (x0, y0, x1, y1) = (
                    x0.min(a.0),
                    y0.min(a.1),
                    x1.max(a.0 + a.2),
                    y1.max(a.1 + a.3),
                );
                let (l, t, w, h) = rectangle(host, sheet, &shapes, index, originals);
                let mut child = shapes[index].clone();
                child.offset = (emu(l), emu(t));
                child.extent = (emu(w), emu(h));
                children.push(child);
            }
            let id = next_id();
            let anchor = ChartAnchor::TwoCell {
                from: host.point_at(sheet, x0, y0),
                to: host.point_at(sheet, x1, y1),
            };
            for child in &mut children {
                child.anchor = anchor;
                child.edit_as = None;
            }
            let mut group = Shape::new(id, format!("Group {}", id - 1), ShapeKind::Group, anchor);
            group.offset = (emu(x0), emu(y0));
            group.extent = (emu(x1 - x0), emu(y1 - y0));
            (group.child_offset, group.child_extent) = (group.offset, group.extent);
            group.children = children;
            let top = *members.last().expect("two or more");
            for &index in members.iter().rev() {
                shapes.remove(index);
            }
            shapes.insert(top + 1 - members.len(), group);
        }
        ShapeChange::Ungroup { id } => {
            let index = find_editable(&shapes, id)?;
            let group = shapes[index].clone();
            if group.kind != ShapeKind::Group {
                return Err(refusal("Only a group comes apart"));
            }
            let (gl, gt, gw, gh) = rectangle(host, sheet, &shapes, index, originals);
            // A child keeps where the group showed it: its box mirrored within the group's box by the group's flips
            // (its own flip toggled and its turn reversed), then turned with the group about the group's centre.
            let centre = (gl + gw / 2.0, gt + gh / 2.0);
            let full = 21_600_000i64;
            let scale = |extent: i64, space: i64| {
                if space > 0 {
                    extent as f64 / space as f64
                } else {
                    1.0
                }
            };
            let (sx, sy) = (
                scale(emu_of(gw), group.child_extent.0),
                scale(emu_of(gh), group.child_extent.1),
            );
            let mut children = group.children.clone();
            for child in &mut children {
                let l = gl + (child.offset.0 - group.child_offset.0) as f64 * sx / EMU_PER_POINT;
                let t = gt + (child.offset.1 - group.child_offset.1) as f64 * sy / EMU_PER_POINT;
                let (w, h) = (
                    child.extent.0 as f64 * sx / EMU_PER_POINT,
                    child.extent.1 as f64 * sy / EMU_PER_POINT,
                );
                let mut c = (l + w / 2.0, t + h / 2.0);
                if group.flip_horizontal {
                    c.0 = 2.0 * centre.0 - c.0;
                    child.flip_horizontal = !child.flip_horizontal;
                    child.rotation = (full - child.rotation).rem_euclid(full);
                }
                if group.flip_vertical {
                    c.1 = 2.0 * centre.1 - c.1;
                    child.flip_vertical = !child.flip_vertical;
                    child.rotation = (full - child.rotation).rem_euclid(full);
                }
                if group.rotation != 0 {
                    let v = turned((c.0 - centre.0, c.1 - centre.1), group.rotation);
                    c = (centre.0 + v.0, centre.1 + v.1);
                    child.rotation = (child.rotation + group.rotation).rem_euclid(full);
                }
                let (l, t) = (c.0 - w / 2.0, c.1 - h / 2.0);
                let r = if quarter(child.rotation) {
                    swapped((l, t, w, h))
                } else {
                    (l, t, w, h)
                };
                child.anchor = ChartAnchor::TwoCell {
                    from: host.point_at(sheet, r.0.max(0.0), r.1.max(0.0)),
                    to: host.point_at(sheet, (r.0 + r.2).max(0.0), (r.1 + r.3).max(0.0)),
                };
                // A stored object back at the top level keeps its own anchor's editAs.
                child.edit_as = match host
                    .loaded()
                    .model()
                    .definitions()
                    .shapes(sheet)
                    .iter()
                    .find(|s| s.id == child.id && s.kind == child.kind)
                {
                    Some(stored) => stored.edit_as.clone(),
                    None => group.edit_as.clone(),
                };
                child.offset = (emu_of(l), emu_of(t));
                child.extent = (emu_of(w), emu_of(h));
            }
            shapes.splice(index..=index, children);
        }
        ShapeChange::Connect {
            id,
            begin,
            shape: target,
            site,
        } => {
            let index = find_editable(&shapes, id)?;
            if shapes[index].kind != ShapeKind::Connector {
                return Err(refusal("Only a connector connects"));
            }
            let glued = shapes
                .iter()
                .position(|s| s.id == target)
                .ok_or_else(|| refusal("The shape to connect to no longer exists"))?;
            let count = match (&shapes[glued].geometry, &shapes[glued].custom_geometry) {
                (None, Some(custom)) => custom.sites.len(),
                (geometry, _) => connection_site_count(geometry.as_deref().unwrap_or("rect"))
                    .ok_or_else(|| {
                        refusal("Connection sites of this shape are not modelled (dc-zjsg.5)")
                    })?,
            };
            if site == 0 || site as usize > count {
                return Err(refusal("The connection site does not exist on that shape"));
            }
            let connection = ShapeConnection {
                shape: target,
                site: site - 1,
            };
            if begin {
                shapes[index].begin = Some(connection);
            } else {
                shapes[index].end = Some(connection);
            }
            reroute(host, sheet, &mut shapes, index, originals);
        }
        ShapeChange::Disconnect { id, begin } => {
            let index = find_editable(&shapes, id)?;
            if shapes[index].kind != ShapeKind::Connector {
                return Err(refusal("Only a connector connects"));
            }
            *(if begin { &mut shapes[index].begin } else { &mut shapes[index].end }) = None;
        }
        ShapeChange::Reroute { id } => {
            let index = find_editable(&shapes, id)?;
            let sites = |end: Option<ShapeConnection>| -> Vec<(ShapeConnection, (f64, f64))> {
                let Some(at) = end.and_then(|end| shapes.iter().position(|shape| shape.id == end.shape)) else { return Vec::new() };
                let place = rectangle(host, sheet, &shapes, at, originals);
                (0..).map_while(|site| Some((ShapeConnection { shape: shapes[at].id, site }, site_point(&shapes[at], place, site)?))).collect()
            };
            let (from, to) = (sites(shapes[index].begin), sites(shapes[index].end));
            let mut best: Option<(f64, ShapeConnection, ShapeConnection)> = None;
            for (one, start) in &from {
                for (other, end) in &to {
                    let far = libm::hypot(start.0 - end.0, start.1 - end.1);
                    if best.as_ref().is_none_or(|(least, ..)| far < least - 1e-6) {
                        best = Some((far, *one, *other));
                    }
                }
            }
            let (_, begin, end) = best.ok_or_else(|| refusal("Both ends of the connector must be connected"))?;
            (shapes[index].begin, shapes[index].end) = (Some(begin), Some(end));
            reroute(host, sheet, &mut shapes, index, originals);
        }
        ShapeChange::Preset { id, geometry } => {
            let index = find_editable(&shapes, id)?;
            if matches!(shapes[index].kind, ShapeKind::Shape | ShapeKind::TextBox) && !geometry.contains("Connector") {
                let shape = &mut shapes[index];
                // A name that Excel gave goes along with the kind, one that a person gave stays.
                if shape.kind == ShapeKind::Shape
                    && let Some(name) = crate::automation::name_of_kind(&shape.name, shape.geometry.as_deref(), &geometry)
                {
                    shape.name = name;
                }
                (shape.geometry, shape.custom_geometry) = (Some(geometry), None);
                shape.adjust.clear();
                return Ok(shapes);
            }
            if shapes[index].kind != ShapeKind::Connector || !geometry.contains("Connector") {
                return Err(refusal("This object keeps its kind"));
            }
            shapes[index].adjust = if elbow_class(&geometry).is_some() { vec![("adj1".to_owned(), 50_000)] } else { Vec::new() };
            shapes[index].geometry = Some(geometry);
            reroute(host, sheet, &mut shapes, index, originals);
        }
        ShapeChange::Reshape { id, geometry, place } => {
            let index = find_editable(&shapes, id)?;
            if shapes[index].custom_geometry.is_none() {
                return Err(refusal("Only a freeform has points to edit"));
            }
            let place = place.map(|side| side.get());
            if !place.into_iter().all(finite) || place[0] < 0.0 || place[1] < 0.0 {
                return Err(refusal("Use a position and size on the worksheet"));
            }
            let stored = originals.holds(&shapes[index]);
            // A turned shape turns about the middle of its box, which has moved; the points that stay do so on the page.
            let middle = |r: (f64, f64, f64, f64)| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
            let was = middle(rectangle(host, sheet, &shapes, index, originals));
            let mut r = (place[0], place[1], place[2], place[3]);
            let to = middle(r);
            let far = turned((to.0 - was.0, to.1 - was.1), shapes[index].rotation);
            r.0 += was.0 + far.0 - to.0;
            r.1 += was.1 + far.1 - to.1;
            let on_page = if quarter(shapes[index].rotation) { swapped(r) } else { r };
            if on_page.0 < 0.0 || on_page.1 < 0.0 {
                return Err(refusal("Use a position and size on the worksheet"));
            }
            shapes[index].custom_geometry = Some(*geometry);
            set_place(host, sheet, &mut shapes[index], stored, on_page);
        }
        ShapeChange::InChart { .. } => return Err(refusal("The chart no longer exists")),
    }
    if let Some(shape) = worded.and_then(|id| shapes.iter_mut().find(|shape| shape.id == id)) {
        fit_shape(host, sheet, shape, originals);
    }
    Ok(shapes)
}

/// Gives a shape whose text or text settings changed the size of its text, where it has that (Excel 16.0.20729). Another
/// place or size leaves it alone. The edge or the middle that the text is held to stays where it is. (dc-3zb90)
fn fit_shape(host: &HostState, sheet: SheetId, shape: &mut Shape, originals: &Stored) {
    if shape.body.fit != ShapeFit::Shape {
        return;
    }
    let stored = originals.holds(shape);
    let (left, top, width, height) = anchor_rect(host, sheet, shape, stored);
    let (wide, high) = text_extent(host, shape, width);
    if (wide - width).abs() < 0.01 && (high - height).abs() < 0.01 {
        return;
    }
    let along = shape.body.alignment.first().and_then(Option::as_deref);
    let (mut from, up) = (
        left + (width - wide) * match along { Some("ctr") => 0.5, Some("r") => 1., _ => 0. },
        top + (height - high) * match shape.body.anchor.as_deref() { Some("ctr") => 0.5, Some("b") => 1., _ => 0. },
    );
    // A shape that would leave the sheet at the left keeps its right edge.
    let right = from + wide;
    from = from.max(0.);
    set_place(host, sheet, shape, stored, (from, up.max(0.), right - from, high));
}

/// The size in points that a shape `width` wide needs for its text: as wide as its longest line where lines are not broken.
fn text_extent(host: &HostState, shape: &Shape, width: f64) -> (f64, f64) {
    const EMU: f64 = 12_700.;
    // Excel measures a line about a hundredth longer and higher than its letters.
    const LONGER: f64 = 1.0098;
    let body = &shape.body;
    let empty = [String::new()];
    let paragraphs = shape.text.as_deref().unwrap_or(&empty);
    let inset = |held: Option<i64>, usual: i64| held.unwrap_or(usual) as f64 / EMU;
    let sides = inset(body.left_inset, 91_440) + inset(body.right_inset, 91_440);
    let ends = inset(body.top_inset, 45_720) + inset(body.bottom_inset, 45_720);
    // The share of the shape that holds text.
    let (across, down) = match shape.geometry.as_deref() {
        Some("ellipse") => (std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2),
        Some("roundRect") => (1., 0.9024),
        Some("rightArrow" | "leftArrow") => (1., 0.5),
        _ => (1., 1.),
    };
    let wraps = body.wrap.as_deref() != Some("none");
    let room = if wraps { (width * across - sides).max(1.) } else { f64::INFINITY };
    let (mut widest, mut high) = (0f64, 0f64);
    for (at, text) in paragraphs.iter().enumerate() {
        let largest = body.runs.get(at).into_iter().flatten().map(|run| run.size).max();
        let size = largest.or(body.size).unwrap_or(1100) as f64 / 100.;
        let face = host.theme_typeface(body.face.as_deref());
        let (letters, line) = face_measures(&face);
        let scale = letters * LONGER * if body.bold { 1.03 } else { 1. };
        let own = body.paragraphs.get(at).cloned().unwrap_or_default();
        let points = |length: Option<i64>| length.unwrap_or(0) as f64 / EMU;
        let beside = points(own.left) + points(own.right);
        let lines = crate::print_plan::lines_within(text, (room - beside).max(1.) / scale, size);
        for one in &lines {
            let length: f64 = one.chars().map(|c| crate::print_plan::character_width(c, size)).sum();
            widest = widest.max(length * scale + beside);
        }
        let line = line * LONGER * size;
        let space = |space: Option<TextSpace>, usual: f64| match space {
            Some(TextSpace::Lines(share)) => share as f64 / 100_000. * line,
            Some(TextSpace::Points(points)) => points as f64 / 100.,
            None => usual,
        };
        high += space(own.within, line) * lines.len().max(1) as f64 + space(own.before, 0.) + space(own.after, 0.);
    }
    let wide = if wraps { width } else { (widest + sides + 0.14) / across };
    (wide, (high + ends + 0.07) / down)
}

/// How wide the letters of a typeface are beside those of `character_width`, and how high its line is beside the size of its
/// letters, as Excel 16.0.20729 measured them in 36 points.
fn face_measures(face: &str) -> (f64, f64) {
    match face {
        "Aptos Narrow" => (0.8785, 1.2208),
        "Aptos" | "Aptos Display" => (0.9511, 1.2208),
        "Calibri" | "Calibri Light" => (0.9176, 1.2207),
        "Arial" | "Helvetica" => (1., 1.15),
        "Arial Narrow" => (0.8202, 1.1475),
        "Tahoma" => (1.0054, 1.2071),
        "Verdana" => (1.1437, 1.2154),
        "Times New Roman" => (0.9314, 1.1499),
        "Segoe UI" => (0.9946, 1.3301),
        "Cambria" => (0.9792, 1.1724),
        "Consolas" => (1.1525, 1.1708),
        "Courier New" => (1.2579, 1.1328),
        "Georgia" => (0.9979, 1.1363),
        "Trebuchet MS" => (1.0082, 1.1613),
        "Comic Sans MS" => (1.0557, 1.3936),
        "Century Gothic" => (1.0634, 1.2263),
        "Yu Gothic" => (1.0354, 1.6732),
        _ => (1., 1.2),
    }
}

/// The edit that gives the sheet `shapes`, read through `frame`.
fn finish(host: &HostState, sheet: SheetId, frame: &Frame, originals: &Stored, shapes: Vec<Shape>) -> Result<Vec<CellEdit>, String> {
    let mut shapes = frame.stored(originals, host.shapes(sheet), shapes)?;
    let mut edits = crate::slicers::settle(host, sheet, &mut shapes)?;
    host.loaded()
        .check_shape_set(sheet, &shapes)
        .map_err(|e| e.to_string())?;
    edits.push(CellEdit::Shapes { sheet, shapes });
    Ok(edits)
}

/// The session's row and column inserts and deletes on one sheet. The model holds a drawing object's anchor as the
/// file states it and the save moves the stored part through these edits, so an edit of an object works on its anchor
/// moved through them (where it is now: [`Frame::current`]) and writes the result back through them undone
/// ([`Frame::stored`]); an object the edit leaves where it is keeps its anchor exactly. An object the session made has
/// the anchor it has now: the model moves it with its cells (dc-nje6x).
struct Frame(Vec<calc_doc_model::AxisEdit>);

impl Frame {
    fn new(host: &HostState, sheet: SheetId) -> Frame {
        Frame(
            host.axis_edits
                .iter()
                .filter(|e| e.sheet() == sheet)
                .copied()
                .collect(),
        )
    }

    /// Index (0-based) `i` after the edit, a deleted one's corner at the band's end.
    fn forward_index(edit: calc_doc_model::AxisEdit, i: u32) -> u32 {
        calc_doc_model::moved_position(edit, i + 1).unwrap_or_else(|| match edit.change() {
            calc_doc_model::AxisChange::Delete => edit.first().min(edit.axis().size()),
            calc_doc_model::AxisChange::Insert => edit.axis().size(),
        }) - 1
    }

    /// The index before the edit of the (0-based) one `i` after it; `None` inside inserted cells or
    /// tail cells shifted in by a delete (neither has a pre-image in the file's coordinates).
    fn backward_index(edit: calc_doc_model::AxisEdit, i: u32) -> Option<u32> {
        let x = i + 1;
        let before = match edit.change() {
            calc_doc_model::AxisChange::Insert if x < edit.first() => x,
            calc_doc_model::AxisChange::Insert if x <= edit.last() => return None,
            calc_doc_model::AxisChange::Insert => x - edit.count(),
            calc_doc_model::AxisChange::Delete if x < edit.first() => x,
            calc_doc_model::AxisChange::Delete => x
                .checked_add(edit.count())
                .filter(|&b| b <= edit.axis().size())?,
        };
        Some(before - 1)
    }

    fn map_point(&self, p: &DrawingPoint, back: bool) -> Option<DrawingPoint> {
        let mut p = p.clone();
        let edits: Vec<_> = if back {
            self.0.iter().rev().copied().collect()
        } else {
            self.0.clone()
        };
        for edit in edits {
            let rows = edit.axis() == calc_doc_model::Axis::Rows;
            let i = if rows { p.row } else { p.column };
            let j = if back {
                Self::backward_index(edit, i)?
            } else {
                Self::forward_index(edit, i)
            };
            if rows { p.row = j } else { p.column = j }
        }
        Some(p)
    }

    /// `anchor` moved through the edits (`back`: undone), by the rules the save's anchor pass moves a stored one:
    /// corners each, or the top left with the span kept for a one-cell anchor and an `editAs="oneCell"` one, or not
    /// at all for an absolute one. `None` where an object's corner would lie in inserted cells.
    fn map_anchor(
        &self,
        anchor: &ChartAnchor,
        edit_as: Option<&str>,
        back: bool,
    ) -> Option<ChartAnchor> {
        Some(match anchor {
            ChartAnchor::Absolute { .. } => anchor.clone(),
            ChartAnchor::OneCell {
                from,
                width,
                height,
            } => ChartAnchor::OneCell {
                from: self.map_point(from, back)?,
                width: *width,
                height: *height,
            },
            ChartAnchor::TwoCell { from, to } if edit_as == Some("absolute") => {
                ChartAnchor::TwoCell {
                    from: from.clone(),
                    to: to.clone(),
                }
            }
            ChartAnchor::TwoCell { from, to } if edit_as == Some("oneCell") => {
                let start = self.map_point(from, back)?;
                let (rows, columns) = (
                    to.row.saturating_sub(from.row),
                    to.column.saturating_sub(from.column),
                );
                ChartAnchor::TwoCell {
                    to: DrawingPoint {
                        row: start.row + rows,
                        column: start.column + columns,
                        ..to.clone()
                    },
                    from: start,
                }
            }
            ChartAnchor::TwoCell { from, to } => ChartAnchor::TwoCell {
                from: self.map_point(from, back)?,
                to: self.map_point(to, back)?,
            },
        })
    }

    /// The objects as they are now: anchors moved, and a shape of this session (not the file's) has its transform
    /// from where its anchor puts it.
    fn current(&self, host: &HostState, sheet: SheetId) -> Vec<Shape> {
        let mut shapes = host.shapes(sheet).to_vec();
        if !host.axis_edits.is_empty() {
            shapes.iter_mut().for_each(|shape| links_now(host, sheet, shape));
        }
        if self.0.is_empty() {
            return shapes;
        }
        let stored = Stored::of(host, sheet);
        for s in &mut shapes {
            if !s.made && let Some(anchor) = self.map_anchor(&s.anchor, s.edit_as.as_deref(), false) {
                s.anchor = anchor;
            }
            if !stored.holds(s) {
                let r = host.anchor_rectangle(sheet, &s.anchor);
                let (l, t, w, h) = if quarter(s.rotation) { swapped(r) } else { r };
                if matches!(
                    s.anchor,
                    ChartAnchor::TwoCell { .. } | ChartAnchor::OneCell { .. }
                ) {
                    (s.offset, s.extent) = ((emu_of(l), emu_of(t)), (emu_of(w), emu_of(h)));
                }
            }
        }
        shapes
    }

    /// The objects `now` (worked on from [`Frame::current`] of `before`) with their anchors as the model holds them:
    /// one at the place it was keeps its anchor as it was, the others have the edits undone. A refusal where an
    /// object's corner lies in cells the session inserted (it has no place in the file's coordinates).
    fn stored(
        &self,
        file: &Stored,
        before: &[Shape],
        mut now: Vec<Shape>,
    ) -> Result<Vec<Shape>, String> {
        for s in &mut now {
            s.made = !file.holds(s);
            if s.made || self.0.is_empty() {
                continue;
            }
            let original = before.iter().find(|b| b.id == s.id && b.kind == s.kind);
            if let Some(b) = original
                && self
                    .map_anchor(&b.anchor, b.edit_as.as_deref(), false)
                    .as_ref()
                    == Some(&s.anchor)
            {
                s.anchor = b.anchor.clone();
                continue;
            }
            s.anchor = self
                .map_anchor(&s.anchor, s.edit_as.as_deref(), true)
                .ok_or_else(|| refusal("Save and reopen before placing a shape in rows or columns inserted since the file was opened"))?;
        }
        Ok(now)
    }
}

/// Has the shape and those in it name the cells they show where those are now, so that a copy, or a group it goes into,
/// does. What holds an object that the save keeps as it is stays.
fn links_now(host: &HostState, sheet: SheetId, shape: &mut Shape) {
    if !shape.shows_a_cell() || shape.kept.is_some() || contains_kept(shape) {
        return;
    }
    if let Some(link) = host.shape_text_link(sheet, shape) {
        (shape.text_link, shape.text_link_now) = (Some(link), true);
    }
    let made = shape.made;
    for child in &mut shape.children {
        let own = std::mem::replace(&mut child.made, made);
        links_now(host, sheet, child);
        child.made = own;
    }
}

/// Where an object of the file goes when `carry` moves its place on the sheet as it is now, as the model holds it: in
/// the file's rows and columns. `None` where it stays.
pub(crate) fn carried_anchor(
    host: &HostState,
    sheet: SheetId,
    anchor: &ChartAnchor,
    edit_as: Option<&str>,
    carry: impl FnOnce(&ChartAnchor) -> Option<ChartAnchor>,
) -> Result<Option<ChartAnchor>, String> {
    let frame = Frame::new(host, sheet);
    let Some(moved) = frame.map_anchor(anchor, edit_as, false).and_then(|now| carry(&now)) else {
        return Ok(None);
    };
    match frame.map_anchor(&moved, edit_as, true) {
        Some(stored) => Ok(Some(stored)),
        None => Err("a picture, shape or chart of the file would move to rows or columns inserted since it was opened; save and reopen first".into()),
    }
}

/// The place `anchor` a chart takes now, as the model holds it: for a chart of the file with the session's row and column
/// edits undone, as the save moves it through them.
pub(crate) fn stated_anchor(host: &HostState, sheet: SheetId, anchor: ChartAnchor, chart: &calc_doc_model::Chart) -> Result<ChartAnchor, String> {
    if chart.made {
        return Ok(anchor);
    }
    Frame::new(host, sheet)
        .map_anchor(&anchor, chart.edit_as.as_deref(), true)
        .ok_or_else(|| "Save and reopen before placing a chart of the file in rows or columns inserted since it was opened".into())
}

/// The shapes and charts of `sheet` after the row and column format edits `edits` (dc-zjsg.4, dc-zjsg.14), as Excel
/// keeps them: a two-cell anchor whose editAs is `oneCell` (move but don't size) keeps its size from its top-left
/// corner, one whose editAs is `absolute` (don't move or size) keeps its place and size; their anchors' corners are
/// found anew in the new sizes. A plain two-cell anchor moves and sizes with its cells as it is. Empty when nothing
/// changes.
pub(crate) fn kept_sizes(host: &HostState, sheet: SheetId, edits: &[CellEdit]) -> Vec<CellEdit> {
    let row_default = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::DefaultRowHeight {
            sheet: owner,
            height,
        } if *owner == sheet => Some(
            height
                .map(calc_doc_model::FiniteNumber::get)
                .unwrap_or_else(|| host.imported_row_points(sheet)),
        ),
        _ => None,
    });
    let column_default = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::DefaultColumnWidth { sheet: owner, width } if *owner == sheet => *width,
        _ => None,
    });
    use calc_doc_model::Axis;
    let changed: std::collections::BTreeMap<(bool, u32), calc_doc_model::AxisFormat> = edits
        .iter()
        .filter_map(|e| match e {
            CellEdit::AxisFormat(edit) if edit.sheet() == sheet => {
                Some(((edit.axis() == Axis::Rows, edit.index()), edit.format()))
            }
            _ => None,
        })
        .collect();
    let unlisted = edits.iter().find_map(|edit| match edit {
        CellEdit::RowsHiddenByDefault { sheet: owner, hidden } if *owner == sheet => Some(*hidden),
        _ => None,
    });
    if changed.is_empty() && unlisted.is_none() && row_default.is_none() && column_default.is_none() {
        return Vec::new();
    }
    let mut layouts = std::borrow::Cow::Borrowed(host.model().definitions().axis_layouts());
    if let Some(hidden) = unlisted {
        layouts.to_mut().set_rows_hidden_by_default(sheet, hidden);
    }
    let column_new = |c: u32| {
        let format = changed
            .get(&(false, c))
            .copied()
            .unwrap_or_else(|| layouts.get(sheet, Axis::Columns, c));
        let sized = column_default
            .filter(|_| format.size().is_none())
            .and_then(|width| format.with_size(Some(width.get()), false));
        host.column_points_of(sheet, sized.unwrap_or(format))
    };
    let row_new = |r: u32| {
        let format = changed
            .get(&(true, r))
            .copied()
            .unwrap_or_else(|| layouts.get(sheet, Axis::Rows, r));
        if format.hidden() {
            0.0
        } else {
            format
                .size()
                .or(row_default)
                .unwrap_or_else(|| host.default_row_points(sheet))
        }
    };
    let x_new = |p: &DrawingPoint| {
        (1..=p.column).map(column_new).sum::<f64>() + p.column_offset as f64 / EMU_PER_POINT
    };
    let y_new = |p: &DrawingPoint| {
        (1..=p.row).map(row_new).sum::<f64>() + p.row_offset as f64 / EMU_PER_POINT
    };
    let point_new = |x: f64, y: f64| -> DrawingPoint {
        const EPS: f64 = 0.5 / EMU_PER_POINT;
        let (mut column, mut left) = (0u32, 0.0f64);
        while column < 16383 && left + column_new(column + 1) <= x + EPS {
            left += column_new(column + 1);
            column += 1;
        }
        let (mut row, mut top) = (0u32, 0.0f64);
        while row < 1_048_575 && top + row_new(row + 1) <= y + EPS {
            top += row_new(row + 1);
            row += 1;
        }
        let emu = |v: f64| (v.max(0.0) * EMU_PER_POINT).round() as i64;
        DrawingPoint {
            column,
            column_offset: emu(x - left),
            row,
            row_offset: emu(y - top),
        }
    };
    // An anchor as the new sizes keep it, or `None` when it stays.
    let keep = |anchor: &ChartAnchor, edit_as: Option<&str>| -> Option<ChartAnchor> {
        let ChartAnchor::TwoCell { from, .. } = anchor else {
            return None;
        };
        let (l, t, w, h) = host.anchor_rectangle(sheet, anchor);
        let kept = match edit_as {
            Some("oneCell") => {
                let (x, y) = (x_new(from), y_new(from));
                ChartAnchor::TwoCell {
                    from: from.clone(),
                    to: point_new(x + w, y + h),
                }
            }
            Some("absolute") => ChartAnchor::TwoCell {
                from: point_new(l, t),
                to: point_new(l + w, t + h),
            },
            _ => return None,
        };
        (kept != *anchor).then_some(kept)
    };
    let frame = Frame::new(host, sheet);
    let mut shapes = frame.current(host, sheet);
    let mut any = false;
    for s in &mut shapes {
        // A kept object stays as the file stores it (its save refuses an edit).
        if s.kept.is_some() {
            continue;
        }
        if let Some(anchor) = keep(&s.anchor, s.edit_as.as_deref()) {
            s.anchor = anchor;
            any = true;
        }
    }
    let mut out = Vec::new();
    if any {
        // A shape whose corner would lie in inserted cells has no place in the file's coordinates: left as it is.
        if let Ok(shapes) = frame.stored(&Stored::of(host, sheet), host.shapes(sheet), shapes) {
            out.push(CellEdit::Shapes { sheet, shapes });
        }
    }
    let before_charts = host.model().definitions().charts(sheet);
    if !before_charts.is_empty() {
        let mut charts = before_charts.to_vec();
        let mut charts_any = false;
        for (orig, c) in before_charts.iter().zip(&mut charts) {
            if !matches!(c.edit_as.as_deref(), Some("oneCell" | "absolute")) {
                continue;
            }
            let map = |anchor: &ChartAnchor, back| {
                if orig.made { Some(anchor.clone()) } else { frame.map_anchor(anchor, orig.edit_as.as_deref(), back) }
            };
            let Some(current) = map(&orig.anchor, false)
            else {
                continue;
            };
            let Some(kept) = keep(&current, orig.edit_as.as_deref()) else {
                continue;
            };
            let Some(stored) = map(&kept, true) else {
                continue;
            };
            if stored != orig.anchor {
                c.anchor = stored;
                charts_any = true;
            }
        }
        if charts_any && host.loaded().check_chart_set(sheet, &charts).is_ok() {
            out.push(CellEdit::Charts { sheet, charts });
        }
    }
    let mut controls = host.model().definitions().controls(sheet).to_vec();
    let mut moved = false;
    for control in &mut controls {
        let edit_as = control.edit_as.clone();
        if let Some(kept) = frame.map_anchor(&control.anchor, edit_as.as_deref(), false).and_then(|now| keep(&now, edit_as.as_deref()))
            && let Some(stored) = frame.map_anchor(&kept, edit_as.as_deref(), true)
        {
            control.anchor = stored;
            moved = true;
        }
    }
    if moved {
        out.push(CellEdit::Controls { sheet, controls });
    }
    out
}

/// The kinds of image that Excel keeps in a workbook.
fn insertable(content_type: &str) -> bool {
    matches!(content_type, "image/png" | "image/jpeg" | "image/gif" | "image/bmp" | "image/tiff" | "image/x-emf" | "image/x-wmf")
}

/// A picture of one white pixel.
const WHITE: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00\x3a\
    \x7e\x9b\x55\x00\x00\x00\x0a\x49\x44\x41\x54\x78\x9c\x63\xf8\x0f\x00\x01\x01\x01\x00\xb1\x38\xf6\x14\x00\x00\x00\x00\x49\
    \x45\x4e\x44\xae\x42\x60\x82";

/// A picture as a program puts one on a sheet or in a chart, its place and size in points.
pub(crate) fn picture(
    id: u32, name: String, anchor: ChartAnchor, [left, top, width, height]: [f64; 4], content_type: String, bytes: std::sync::Arc<[u8]>,
) -> Shape {
    let mut shape = Shape::new(id, name, ShapeKind::Picture, anchor);
    shape.lock_aspect = true;
    shape.geometry = Some("rect".into());
    shape.offset = (emu_of(left), emu_of(top));
    shape.extent = (emu_of(width), emu_of(height));
    let image = calc_doc_model::PictureMedia { part: String::new(), content_type, size: bytes.len() as u64, bytes };
    shape.media = Some(calc_doc_model::ShapePicture { image: Some(image), svg: None, crop: [0; 4], link: None });
    shape
}
