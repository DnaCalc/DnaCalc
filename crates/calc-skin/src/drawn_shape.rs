//! Shapes, text boxes, connectors and groups of a worksheet's drawing as a view draws them (dc-zjsg.2):
//! [`DrawnShape`] is an object with its colours resolved and its lengths in pixels at 100%, and
//! [`shape_markup`] its picture for a box of any size and zoom. The preset geometries come from ECMA-376
//! Part 1's presetShapeDefinitions with their `avLst` adjust values; the host works out custom geometries
//! and the presets not drawn here, and sends them as paths.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// One object, with its colours resolved and its lengths in pixels at 100%.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnShape {
    /// `shape`, `textbox`, `connector`, `group` or `picture`.
    pub kind: String,
    /// The preset geometry's name.
    pub geometry: String,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    /// `#RRGGBB`, `None` for no fill.
    pub fill: Option<String>,
    /// A gradient fill; it takes the place of `fill`.
    #[serde(default)]
    pub gradient: Option<ShapeGradient>,
    /// `None` for no outline.
    pub line: Option<ShapeStroke>,
    pub text: Option<ShapeText>,
    /// Degrees clockwise.
    #[serde(default)]
    pub rotation: f64,
    /// A pattern fill; it takes the place of `fill`.
    #[serde(default)]
    pub pattern: Option<ShapePattern>,
    /// A custom geometry's paths (`geometry` is `custom`), their points as fractions of the box.
    #[serde(default)]
    pub custom: Vec<DrawnPath>,
    /// An equation drawn from its own markup (dc-zjsg.11), in place of its fallback picture and text.
    #[serde(default)]
    pub math: Option<DrawnMath>,
    /// The geometry's text rectangle `[l, t, r, b]` as fractions of the box, from its custom or ECMA-376 preset
    /// definition; `None` leaves it to [`text_rect`].
    #[serde(default)]
    pub custom_text: Option<[f64; 4]>,
    /// The preset's adjust values by name (`adj1`, ...), in 100000ths.
    #[serde(default)]
    pub adjust: Vec<(String, i64)>,
    /// A group's children, each placed as fractions of the group's frame.
    #[serde(default)]
    pub children: Vec<DrawnChild>,
    /// The drawing object's identity (`cNvPr id`), by which a picture's image is found among the
    /// [`crate::DrawingObject`] children.
    #[serde(default)]
    pub id: u32,
    /// An outer shadow, drawn beneath the shape as a second pass.
    #[serde(default)]
    pub shadow: Option<ShapeShadow>,
    /// Glow, soft edges and reflection.
    #[serde(default)]
    pub effects: Option<DrawnEffects>,
    /// A picture's crop and, when the page cannot show its image, what to show instead.
    #[serde(default)]
    pub picture: Option<DrawnPicture>,
}

/// The effects of a shape beside its shadow, their lengths in pixels at 100%.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DrawnEffects {
    /// How far a glow reaches, and its CSS color.
    pub glow: Option<(f64, String)>,
    /// How far soft edges reach into the shape.
    pub soft_edge: Option<f64>,
    pub reflection: Option<DrawnReflection>,
}

/// The mirror image under a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DrawnReflection {
    /// How opaque it is at the shape and at its end, from 0 to 1.
    pub start: f64,
    pub end: f64,
    /// The part of the shape's height it shows.
    pub size: f64,
    /// The gap between them.
    pub distance: f64,
    pub blur: f64,
}

/// An outer shadow (`a:outerShdw`) with its lengths in pixels at 100%.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeShadow {
    /// The shadow's offset from the shape: `dist` along `dir`.
    pub dx: f64,
    pub dy: f64,
    /// `blurRad`.
    pub blur: f64,
    /// `sx`, `sy` as fractions (1 is the shape's own size) about the `align` point.
    pub scale: [f64; 2],
    /// `algn`: `tl`, `t`, `tr`, `l`, `ctr`, `r`, `bl`, `b`, `br`.
    pub align: String,
    /// `rotWithShape`: the offset turns with the shape.
    pub rotate: bool,
    /// CSS colour, with the shadow colour's alpha.
    pub colour: String,
}

/// A picture's crop beside its image, which the [`crate::PictureObject`] of the same identity carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnPicture {
    /// `a:srcRect` `[l, t, r, b]` as fractions of the image (negative extends it past its box).
    pub crop: [f64; 4],
    /// For an image the page cannot decode (EMF or WMF without a PNG inside, TIFF, a part too large
    /// to keep): the typed label to draw in its box, with the picture's size when the file says it.
    pub placeholder: Option<String>,
    pub description: Option<String>,
}

/// The CSS of an image `w` by `h` pixels inside a box cropped by `crop`: the visible part of the
/// image fills the box.
fn crop_style(crop: [f64; 4]) -> String {
    let (kept_w, kept_h) = ((1.0 - crop[0] - crop[2]).max(0.001), (1.0 - crop[1] - crop[3]).max(0.001));
    format!(
        "position:absolute;max-width:none;max-height:none;width:{}%;height:{}%;left:{}%;top:{}%",
        number(100.0 / kept_w),
        number(100.0 / kept_h),
        number(-crop[0] / kept_w * 100.0),
        number(-crop[1] / kept_h * 100.0)
    )
}

/// The CSS that mirrors a picture's box for its flips (empty without one).
fn flip_style(flip: [bool; 2]) -> String {
    match (flip[0], flip[1]) {
        (false, false) => String::new(),
        (h, v) => format!("transform:scale({},{});", if h { -1 } else { 1 }, if v { -1 } else { 1 }),
    }
}

/// An equation as the page lays it out: MathML Core, one `math` element a line, placed in the shape's text rectangle
/// with its insets and vertical anchor, justified `left`, `center` or `right`, at `size` pixels (100%) in `colour`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnMath {
    pub markup: String,
    pub align: String,
    pub size: f64,
    pub colour: String,
    pub inset: [f64; 4],
    pub anchor: String,
}

/// A pattern fill (`a:pattFill`): the preset and its `#RRGGBB` (or `rgba(...)`) colours.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapePattern {
    pub preset: String,
    pub foreground: String,
    pub background: String,
}

/// One path of a custom geometry: its steps with points as fractions of the shape's box, whether it is
/// filled (`norm`, `none`, `lighten`, `lightenLess`, `darken`, `darkenLess`) and whether it is stroked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnPath {
    pub steps: Vec<PathStep>,
    pub fill: String,
    pub stroke: bool,
}

/// One step of a path, named as SVG names it: `M` and `L` with one point, `C` with two control points and an
/// end, `Z` with none. A view leaves out a step it does not know.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathStep {
    pub command: String,
    pub points: Vec<(f64, f64)>,
}

impl From<Seg> for PathStep {
    fn from(segment: Seg) -> Self {
        let (command, points) = match segment {
            Seg::Move(x, y) => ("M", vec![(x, y)]),
            Seg::Line(x, y) => ("L", vec![(x, y)]),
            Seg::Cubic(a, b, c) => ("C", vec![a, b, c]),
            Seg::Close => ("Z", Vec::new()),
        };
        Self { command: command.into(), points }
    }
}

impl PathStep {
    fn segment(&self) -> Option<Seg> {
        Some(match (self.command.as_str(), self.points.as_slice()) {
            ("M", &[(x, y)]) => Seg::Move(x, y),
            ("L", &[(x, y)]) => Seg::Line(x, y),
            ("C", &[a, b, c]) => Seg::Cubic(a, b, c),
            ("Z", []) => Seg::Close,
            _ => return None,
        })
    }
}

impl DrawnPath {
    pub fn segments(&self) -> Vec<Seg> {
        self.steps.iter().filter_map(PathStep::segment).collect()
    }
}

/// A group's child: its own (unrotated) box inside the group's, `[x, y, width, height]` as fractions of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnChild {
    pub rel: [f64; 4],
    pub shape: DrawnShape,
    /// The child's id where a click on it runs a macro of its own. New in 1.87.
    #[serde(default)]
    pub runs: Option<u32>,
}

/// A gradient fill: stops at fractions 0 to 1 with `#RRGGBB` colours; linear (`angle` in degrees
/// clockwise from left-to-right) or a path (`circle`, `rect`, `shape`) from a focus `[x, y]` as
/// fractions of the box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeGradient {
    pub stops: Vec<(f64, String)>,
    pub angle: f64,
    pub scaled: bool,
    pub path: Option<String>,
    pub focus: [f64; 2],
}

/// An arrowhead: `triangle`, `stealth`, `diamond`, `oval` or `arrow`, its `w` and `len` as `sm`, `med`, `lg`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeArrow {
    pub kind: String,
    pub width: String,
    pub length: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeStroke {
    pub width: f64,
    pub colour: String,
    /// `prstDash val`: `solid`, `dash`, `sysDot`, ...
    pub dash: String,
    /// The arrowheads at the start and at the end of a line.
    #[serde(default)]
    pub head: Option<ShapeArrow>,
    #[serde(default)]
    pub tail: Option<ShapeArrow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeParagraph {
    pub text: String,
    /// `l`, `ctr`, `r` or `just`.
    pub align: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<ShapeParagraphRun>,
    /// How far the lines begin and end inside the text's box, and the first line from the others, in pixels.
    #[serde(default, skip_serializing_if = "zeros")]
    pub indents: [f64; 3],
    /// The room before and after the paragraph, in pixels.
    #[serde(default, skip_serializing_if = "zeros")]
    pub room: [f64; 2],
    /// From one line to the next, as a share of the usual distance; nothing is the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_share: Option<f64>,
    /// The same in pixels, whatever size the letters have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_pixels: Option<f64>,
}

fn zeros<const N: usize>(numbers: &[f64; N]) -> bool {
    numbers.iter().all(|number| *number == 0.0)
}

impl ShapeParagraph {
    /// The height of one of its lines whose largest letters have `size`.
    pub fn line_height(&self, size: f64) -> f64 {
        self.line_pixels.unwrap_or(1.2 * size * self.line_share.unwrap_or(1.0))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeParagraphRun {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    pub colour: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strike: bool,
    /// How far the letters stand above their line, as a share of their size. Raised and lowered letters are smaller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raise: Option<f64>,
    /// More room between the letters, in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
}

/// The size of raised and lowered letters, as a share of the size of the others.
pub const RAISED_SIZE: f64 = 2.0 / 3.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeText {
    pub paragraphs: Vec<ShapeParagraph>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// Left, top, right and bottom insets, in pixels at 100%.
    pub inset: [f64; 4],
    /// `t`, `ctr` or `b`.
    pub anchor: String,
    /// The lines stand together in the middle between the sides, each aligned within their width.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub centred: bool,
    pub wrap: bool,
    /// Lines that do not fit between the upper and lower insets are left out, and text ends at the shape's sides.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clip: bool,
    /// Text ends at the shape's sides.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clip_across: bool,
    /// Font size in pixels at 100%.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    pub colour: String,
}

/// One drawing command of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Cubic((f64, f64), (f64, f64), (f64, f64)),
    Close,
}

/// A circular quarter's control distance: 4/3 * (sqrt 2 - 1).
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// The presets this module draws, with their default adjust values (`adj`, `adj1`, ...).
const PRESETS: &[&str] = &[
    "rect",
    "roundRect",
    "ellipse",
    "line",
    "straightConnector1",
    "triangle",
    "rtTriangle",
    "diamond",
    "parallelogram",
    "trapezoid",
    "pentagon",
    "hexagon",
    "octagon",
    "rightArrow",
    "leftArrow",
    "upArrow",
    "downArrow",
    "chevron",
    "wedgeRectCallout",
    "wedgeRoundRectCallout",
    "flowChartProcess",
    "flowChartDecision",
    "flowChartConnector",
    "flowChartExtract",
    "flowChartAlternateProcess",
    "flowChartTerminator",
    "flowChartDocument",
    "bentConnector2",
    "bentConnector3",
    "bentConnector4",
    "bentConnector5",
    "curvedConnector2",
    "curvedConnector3",
    "curvedConnector4",
    "curvedConnector5",
];

/// Whether the geometry is a preset this module draws.
pub fn drawn_geometry(prst: &str) -> bool {
    prst == "custom" || PRESETS.contains(&prst)
}

/// Whether the preset is an open path (a line): it has no fill.
pub fn open_geometry(prst: &str) -> bool {
    matches!(prst, "line" | "straightConnector1") || prst.starts_with("bentConnector") || prst.starts_with("curvedConnector")
}

/// The adjust value `name`, or its default; a preset's formulas take them in 100000ths.
fn av(adjust: &[(String, i64)], name: &str, default: f64) -> f64 {
    adjust
        .iter()
        .find(|(n, _)| n == name)
        .map_or(default, |(_, v)| *v as f64)
}

fn pin(low: f64, value: f64, high: f64) -> f64 {
    value.max(low).min(high.max(low))
}

fn polygon(points: &[(f64, f64)]) -> Vec<Seg> {
    let mut out = Vec::with_capacity(points.len() + 1);
    for (i, &(x, y)) in points.iter().enumerate() {
        out.push(if i == 0 { Seg::Move(x, y) } else { Seg::Line(x, y) });
    }
    out.push(Seg::Close);
    out
}

/// A rectangle `w` by `h` with corners of radius `r`, as the arcs of its corners.
fn rounded(w: f64, h: f64, r: f64) -> Vec<Seg> {
    let k = r * KAPPA;
    vec![
        Seg::Move(r, 0.0),
        Seg::Line(w - r, 0.0),
        Seg::Cubic((w - r + k, 0.0), (w, r - k), (w, r)),
        Seg::Line(w, h - r),
        Seg::Cubic((w, h - r + k), (w - r + k, h), (w - r, h)),
        Seg::Line(r, h),
        Seg::Cubic((r - k, h), (0.0, h - r + k), (0.0, h - r)),
        Seg::Line(0.0, r),
        Seg::Cubic((0.0, r - k), (r - k, 0.0), (r, 0.0)),
        Seg::Close,
    ]
}

/// `wedgeRectCallout` and `wedgeRoundRectCallout` (corner radius `r`): the rectangle with a tail to
/// the point `adj1`, `adj2` (fractions of the width and height from the centre) on the side the point
/// lies beyond, its base in the half of that side the point is toward.
fn callout(w: f64, h: f64, adj1: f64, adj2: f64, r: f64) -> Vec<Seg> {
    let dx = w * adj1 / 100_000.0;
    let dy = h * adj2 / 100_000.0;
    let (tip_x, tip_y) = (w / 2.0 + dx, h / 2.0 + dy);
    // The tail leaves the top or bottom when the point is farther off vertically than the box's diagonal says.
    let vertical = dy.abs() > (dx * h / w).abs();
    let (x1, x2) = if dx > 0.0 { (w * 7.0 / 12.0, w * 10.0 / 12.0) } else { (w * 2.0 / 12.0, w * 5.0 / 12.0) };
    let (y1, y2) = if dy > 0.0 { (h * 7.0 / 12.0, h * 10.0 / 12.0) } else { (h * 2.0 / 12.0, h * 5.0 / 12.0) };
    let tip = Seg::Line(tip_x, tip_y);
    let k = r * KAPPA;
    // A corner is an arc of radius `r`; with none, the straight sides meet there.
    let corner = |out: &mut Vec<Seg>, to: (f64, f64), c1: (f64, f64), c2: (f64, f64)| {
        if r > 0.0 {
            out.push(Seg::Cubic(c1, c2, to));
        }
    };
    let mut out = vec![Seg::Move(r, 0.0)];
    // Top, left to right.
    if vertical && dy < 0.0 {
        out.extend([Seg::Line(x1, 0.0), tip, Seg::Line(x2, 0.0)]);
    }
    out.push(Seg::Line(w - r, 0.0));
    corner(&mut out, (w, r), (w - r + k, 0.0), (w, r - k));
    // Right, top to bottom.
    if !vertical && dx > 0.0 {
        out.extend([Seg::Line(w, y1), tip, Seg::Line(w, y2)]);
    }
    out.push(Seg::Line(w, h - r));
    corner(&mut out, (w - r, h), (w, h - r + k), (w - r + k, h));
    // Bottom, right to left.
    if vertical && dy > 0.0 {
        out.extend([Seg::Line(x2, h), tip, Seg::Line(x1, h)]);
    }
    out.push(Seg::Line(r, h));
    corner(&mut out, (0.0, h - r), (r - k, h), (0.0, h - r + k));
    // Left, bottom to top.
    if !vertical && dx < 0.0 {
        out.extend([Seg::Line(0.0, y2), tip, Seg::Line(0.0, y1)]);
    }
    if r > 0.0 {
        out.push(Seg::Line(0.0, r));
        corner(&mut out, (r, 0.0), (0.0, r - k), (r - k, 0.0));
    }
    out.push(Seg::Close);
    out
}

/// The path of preset `prst` in a `w` by `h` box with the adjust values `adjust` (by name, in
/// 100000ths; the preset's default for one not given), `None` for a preset not drawn. The formulas are
/// those of ECMA-376 Part 1's presetShapeDefinitions: `ss` is the shorter side, an adjust is pinned
/// to its range as the definition pins it.
pub fn geometry_path(prst: &str, w: f64, h: f64, adjust: &[(String, i64)]) -> Option<Vec<Seg>> {
    let ss = w.min(h);
    let (hc, vc) = (w / 2.0, h / 2.0);
    Some(match prst {
        "rect" | "flowChartProcess" => polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]),
        "roundRect" => {
            let a = pin(0.0, av(adjust, "adj", 16667.0), 50000.0);
            rounded(w, h, ss * a / 100_000.0)
        }
        "flowChartAlternateProcess" => rounded(w, h, ss / 6.0),
        "ellipse" | "flowChartConnector" => {
            let (rx, ry) = (w / 2.0, h / 2.0);
            let (kx, ky) = (rx * KAPPA, ry * KAPPA);
            vec![
                Seg::Move(0.0, ry),
                Seg::Cubic((0.0, ry - ky), (rx - kx, 0.0), (rx, 0.0)),
                Seg::Cubic((rx + kx, 0.0), (w, ry - ky), (w, ry)),
                Seg::Cubic((w, ry + ky), (rx + kx, h), (rx, h)),
                Seg::Cubic((rx - kx, h), (0.0, ry + ky), (0.0, ry)),
                Seg::Close,
            ]
        }
        "line" | "straightConnector1" => vec![Seg::Move(0.0, 0.0), Seg::Line(w, h)],
        "triangle" => {
            let a = pin(0.0, av(adjust, "adj", 50000.0), 100_000.0);
            polygon(&[(0.0, h), (w * a / 100_000.0, 0.0), (w, h)])
        }
        "flowChartExtract" => polygon(&[(0.0, h), (hc, 0.0), (w, h)]),
        "rtTriangle" => polygon(&[(0.0, h), (0.0, 0.0), (w, h)]),
        "diamond" | "flowChartDecision" => polygon(&[(0.0, vc), (hc, 0.0), (w, vc), (hc, h)]),
        "parallelogram" => {
            let max = if ss > 0.0 { 100_000.0 * w / ss } else { 0.0 };
            let x2 = ss * pin(0.0, av(adjust, "adj", 25000.0), max) / 100_000.0;
            polygon(&[(0.0, h), (x2, 0.0), (w, 0.0), (w - x2, h)])
        }
        "trapezoid" => {
            let max = if ss > 0.0 { 50000.0 * w / ss } else { 0.0 };
            let x2 = ss * pin(0.0, av(adjust, "adj", 25000.0), max) / 100_000.0;
            polygon(&[(0.0, h), (x2, 0.0), (w - x2, 0.0), (w, h)])
        }
        "pentagon" => {
            // A regular pentagon on the ellipse through the box's top: radii stretched by 1.05146 and
            // 1.10557 so its corners touch the box's sides and bottom.
            let (rx, ry) = (hc * 1.05146, vc * 1.10557);
            let centre_y = vc * 1.10557;
            let points: Vec<(f64, f64)> = [-90.0f64, -18.0, 54.0, 126.0, 198.0]
                .iter()
                .map(|deg| {
                    let t = deg.to_radians();
                    (hc + rx * t.cos(), centre_y + ry * t.sin())
                })
                .collect();
            polygon(&points)
        }
        "hexagon" => {
            let max = if ss > 0.0 { 50000.0 * w / ss } else { 0.0 };
            let x1 = ss * pin(0.0, av(adjust, "adj", 25000.0), max) / 100_000.0;
            polygon(&[(0.0, vc), (x1, 0.0), (w - x1, 0.0), (w, vc), (w - x1, h), (x1, h)])
        }
        "octagon" => {
            let x1 = ss * pin(0.0, av(adjust, "adj", 29289.0), 50000.0) / 100_000.0;
            polygon(&[
                (0.0, x1),
                (x1, 0.0),
                (w - x1, 0.0),
                (w, x1),
                (w, h - x1),
                (w - x1, h),
                (x1, h),
                (0.0, h - x1),
            ])
        }
        "rightArrow" | "leftArrow" => {
            let max2 = if ss > 0.0 { 100_000.0 * w / ss } else { 0.0 };
            let a1 = pin(0.0, av(adjust, "adj1", 50000.0), 100_000.0);
            let a2 = pin(0.0, av(adjust, "adj2", 50000.0), max2);
            let head = ss * a2 / 100_000.0;
            let dy = h * a1 / 200_000.0;
            let (y1, y2) = (vc - dy, vc + dy);
            if prst == "rightArrow" {
                let x1 = w - head;
                polygon(&[(0.0, y1), (x1, y1), (x1, 0.0), (w, vc), (x1, h), (x1, y2), (0.0, y2)])
            } else {
                polygon(&[(0.0, vc), (head, 0.0), (head, y1), (w, y1), (w, y2), (head, y2), (head, h)])
            }
        }
        "upArrow" | "downArrow" => {
            let max2 = if ss > 0.0 { 100_000.0 * h / ss } else { 0.0 };
            let a1 = pin(0.0, av(adjust, "adj1", 50000.0), 100_000.0);
            let a2 = pin(0.0, av(adjust, "adj2", 50000.0), max2);
            let head = ss * a2 / 100_000.0;
            let dx = w * a1 / 200_000.0;
            let (x1, x2) = (hc - dx, hc + dx);
            if prst == "upArrow" {
                polygon(&[(0.0, head), (hc, 0.0), (w, head), (x2, head), (x2, h), (x1, h), (x1, head)])
            } else {
                let y2 = h - head;
                polygon(&[(x1, 0.0), (x2, 0.0), (x2, y2), (w, y2), (hc, h), (0.0, y2), (x1, y2)])
            }
        }
        "chevron" => {
            let max = if ss > 0.0 { 100_000.0 * w / ss } else { 0.0 };
            let x1 = ss * pin(0.0, av(adjust, "adj", 50000.0), max) / 100_000.0;
            polygon(&[(0.0, 0.0), (w - x1, 0.0), (w, vc), (w - x1, h), (0.0, h), (x1, vc)])
        }
        "bentConnector2" => vec![Seg::Move(0.0, 0.0), Seg::Line(w, 0.0), Seg::Line(w, h)],
        "bentConnector3" => {
            let x1 = w * av(adjust, "adj1", 50000.0) / 100_000.0;
            vec![Seg::Move(0.0, 0.0), Seg::Line(x1, 0.0), Seg::Line(x1, h), Seg::Line(w, h)]
        }
        "bentConnector4" => {
            let x1 = w * av(adjust, "adj1", 50000.0) / 100_000.0;
            let y2 = h * av(adjust, "adj2", 50000.0) / 100_000.0;
            vec![Seg::Move(0.0, 0.0), Seg::Line(x1, 0.0), Seg::Line(x1, y2), Seg::Line(w, y2), Seg::Line(w, h)]
        }
        "bentConnector5" => {
            let x1 = w * av(adjust, "adj1", 50000.0) / 100_000.0;
            let y2 = h * av(adjust, "adj2", 50000.0) / 100_000.0;
            let x3 = w * av(adjust, "adj3", 50000.0) / 100_000.0;
            vec![
                Seg::Move(0.0, 0.0),
                Seg::Line(x1, 0.0),
                Seg::Line(x1, y2),
                Seg::Line(x3, y2),
                Seg::Line(x3, h),
                Seg::Line(w, h),
            ]
        }
        "curvedConnector2" => vec![Seg::Move(0.0, 0.0), Seg::Cubic((hc, 0.0), (w, vc), (w, h))],
        "curvedConnector3" => {
            let x2 = w * av(adjust, "adj1", 50000.0) / 100_000.0;
            let (x1, x3) = (x2 / 2.0, (w + x2) / 2.0);
            vec![
                Seg::Move(0.0, 0.0),
                Seg::Cubic((x1, 0.0), (x2, h / 4.0), (x2, vc)),
                Seg::Cubic((x2, h * 3.0 / 4.0), (x3, h), (w, h)),
            ]
        }
        "curvedConnector4" => {
            let x2 = w * av(adjust, "adj1", 50000.0) / 100_000.0;
            let y4 = h * av(adjust, "adj2", 50000.0) / 100_000.0;
            let (x1, x3) = (x2 / 2.0, (w + x2) / 2.0);
            let (x4, x5) = ((x2 + x3) / 2.0, (x3 + w) / 2.0);
            let y1 = y4 / 2.0;
            let (y2, y3, y5) = (y1 / 2.0, (y1 + y4) / 2.0, (h + y4) / 2.0);
            vec![
                Seg::Move(0.0, 0.0),
                Seg::Cubic((x1, 0.0), (x2, y2), (x2, y1)),
                Seg::Cubic((x2, y3), (x4, y4), (x3, y4)),
                Seg::Cubic((x5, y4), (w, y5), (w, h)),
            ]
        }
        "curvedConnector5" => {
            let x3 = w * av(adjust, "adj1", 50000.0) / 100_000.0;
            let y4 = h * av(adjust, "adj2", 50000.0) / 100_000.0;
            let x6 = w * av(adjust, "adj3", 50000.0) / 100_000.0;
            let x1 = (x3 + x6) / 2.0;
            let (x2, x4, x5, x7) = (x3 / 2.0, (x3 + x1) / 2.0, (x6 + x1) / 2.0, (x6 + w) / 2.0);
            let y1 = y4 / 2.0;
            let (y2, y3) = (y1 / 2.0, (y1 + y4) / 2.0);
            let y5 = (h + y4) / 2.0;
            let (y6, y7) = ((y4 + y5) / 2.0, (y5 + h) / 2.0);
            vec![
                Seg::Move(0.0, 0.0),
                Seg::Cubic((x2, 0.0), (x3, y2), (x3, y1)),
                Seg::Cubic((x3, y3), (x4, y4), (x1, y4)),
                Seg::Cubic((x5, y4), (x6, y6), (x6, y5)),
                Seg::Cubic((x6, y7), (x7, h), (w, h)),
            ]
        }
        "wedgeRectCallout" => callout(w, h, av(adjust, "adj1", -20833.0), av(adjust, "adj2", 62500.0), 0.0),
        "wedgeRoundRectCallout" => {
            let r = ss * pin(0.0, av(adjust, "adj3", 16667.0), 50000.0) / 100_000.0;
            callout(w, h, av(adjust, "adj1", -20833.0), av(adjust, "adj2", 62500.0), r)
        }
        "flowChartTerminator" => {
            // The definition's 21600-unit path: semicircular ends 3475 units deep.
            let rx = w * 3475.0 / 21600.0;
            let (kx, ky) = (rx * KAPPA, vc * KAPPA);
            vec![
                Seg::Move(rx, 0.0),
                Seg::Line(w - rx, 0.0),
                Seg::Cubic((w - rx + kx, 0.0), (w, vc - ky), (w, vc)),
                Seg::Cubic((w, vc + ky), (w - rx + kx, h), (w - rx, h)),
                Seg::Line(rx, h),
                Seg::Cubic((rx - kx, h), (0.0, vc + ky), (0.0, vc)),
                Seg::Cubic((0.0, vc - ky), (rx - kx, 0.0), (rx, 0.0)),
                Seg::Close,
            ]
        }
        "flowChartDocument" => {
            let (sx, sy) = (w / 21600.0, h / 21600.0);
            vec![
                Seg::Move(0.0, 0.0),
                Seg::Line(w, 0.0),
                Seg::Line(w, 17322.0 * sy),
                Seg::Cubic((10800.0 * sx, 17322.0 * sy), (10800.0 * sx, 23922.0 * sy), (0.0, 20172.0 * sy)),
                Seg::Close,
            ]
        }
        _ => return None,
    })
}

/// The preset's text rectangle `[left, top, right, bottom]` in a `w` by `h` box (the `rect` element of its
/// ECMA-376 definition): the box the text's insets are taken from. A preset whose rectangle is not worked
/// out here uses the whole frame (assumed; Excel decides).
pub fn text_rect(prst: &str, w: f64, h: f64, adjust: &[(String, i64)]) -> [f64; 4] {
    let ss = w.min(h);
    let (hc, vc) = (w / 2.0, h / 2.0);
    let whole = [0.0, 0.0, w, h];
    match prst {
        "flowChartAlternateProcess" => {
            let il = ss / 6.0 * 29_289.0 / 100_000.0;
            [il, il, w - il, h - il]
        }
        "roundRect" => {
            let il = ss * pin(0.0, av(adjust, "adj", 16667.0), 50000.0) / 100_000.0 * 0.292_893_218_8;
            [il, il, w - il, h - il]
        }
        "wedgeRoundRectCallout" => {
            let il = ss * pin(0.0, av(adjust, "adj3", 16667.0), 50000.0) / 100_000.0 * 0.292_893_218_8;
            [il, il, w - il, h - il]
        }
        // The square inscribed in the ellipse: cos 45 degrees of each radius.
        "ellipse" | "flowChartConnector" => {
            let (dx, dy) = (hc * std::f64::consts::FRAC_1_SQRT_2, vc * std::f64::consts::FRAC_1_SQRT_2);
            [hc - dx, vc - dy, hc + dx, vc + dy]
        }
        "triangle" => {
            let x1 = w * pin(0.0, av(adjust, "adj", 50000.0), 100_000.0) / 200_000.0;
            [x1, vc, x1 + hc, h]
        }
        "flowChartExtract" => [w / 4.0, vc, w * 3.0 / 4.0, h],
        "diamond" | "flowChartDecision" => [w / 4.0, h / 4.0, w * 3.0 / 4.0, h * 3.0 / 4.0],
        "octagon" => {
            let il = ss * pin(0.0, av(adjust, "adj", 29289.0), 50000.0) / 100_000.0 / 2.0;
            [il, il, w - il, h - il]
        }
        "trapezoid" => {
            let max = if ss > 0.0 { 50000.0 * w / ss } else { 1.0 };
            let a = pin(0.0, av(adjust, "adj", 25000.0), max);
            [w / 3.0 * a / max, h / 3.0 * a / max, w - w / 3.0 * a / max, h]
        }
        "rightArrow" | "leftArrow" => {
            let max2 = if ss > 0.0 { 100_000.0 * w / ss } else { 0.0 };
            let a1 = pin(0.0, av(adjust, "adj1", 50000.0), 100_000.0);
            let a2 = pin(0.0, av(adjust, "adj2", 50000.0), max2);
            let head = ss * a2 / 100_000.0;
            let dy = h * a1 / 200_000.0;
            let y1 = vc - dy;
            // The text runs into the head along the slope of its edge.
            let into = if vc > 0.0 { y1 * head / vc } else { 0.0 };
            if prst == "rightArrow" { [0.0, y1, w - head + into, vc + dy] } else { [head - into, y1, w, vc + dy] }
        }
        "upArrow" | "downArrow" => {
            let max2 = if ss > 0.0 { 100_000.0 * h / ss } else { 0.0 };
            let a1 = pin(0.0, av(adjust, "adj1", 50000.0), 100_000.0);
            let a2 = pin(0.0, av(adjust, "adj2", 50000.0), max2);
            let head = ss * a2 / 100_000.0;
            let dx = w * a1 / 200_000.0;
            let x1 = hc - dx;
            let into = if hc > 0.0 { x1 * head / hc } else { 0.0 };
            if prst == "upArrow" { [x1, head - into, hc + dx, h] } else { [x1, 0.0, hc + dx, h - head + into] }
        }
        "chevron" => {
            let max = if ss > 0.0 { 100_000.0 * w / ss } else { 0.0 };
            let x1 = ss * pin(0.0, av(adjust, "adj", 50000.0), max) / 100_000.0;
            let x2 = w - x1;
            if x2 - x1 > 0.0 { [x1, 0.0, x2, h] } else { whole }
        }
        "flowChartTerminator" => [w * 1018.0 / 21600.0, h * 3163.0 / 21600.0, w * 20582.0 / 21600.0, h * 18437.0 / 21600.0],
        "flowChartDocument" => [0.0, 0.0, w, h * 17322.0 / 21600.0],
        "rtTriangle" => [w / 12.0, h * 7.0 / 12.0, w * 7.0 / 12.0, h * 11.0 / 12.0],
        _ => whole,
    }
}

/// The point of the box `w` by `h` a shadow's `algn` names (`b` is bottom centre).
fn align_point(align: &str, w: f64, h: f64) -> (f64, f64) {
    let x = match align {
        "tl" | "l" | "bl" => 0.0,
        "tr" | "r" | "br" => w,
        _ => w / 2.0,
    };
    let y = match align {
        "tl" | "t" | "tr" => 0.0,
        "bl" | "b" | "br" => h,
        _ => h / 2.0,
    };
    (x, y)
}

/// The end points of an open path with the direction a stroke leaves each one (unit vectors pointing out
/// of the path): `(start, start_out, end, end_out)`; `None` for a path with no length.
fn path_ends(segments: &[Seg]) -> Option<((f64, f64), (f64, f64), (f64, f64), (f64, f64))> {
    let unit = |from: (f64, f64), to: (f64, f64)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = dx.hypot(dy);
        (length > 1e-9).then(|| (dx / length, dy / length))
    };
    let Some(&Seg::Move(sx, sy)) = segments.first() else { return None };
    let start = (sx, sy);
    let mut here = start;
    let mut first = None;
    let mut last = None;
    for segment in &segments[1..] {
        let (points, end): (Vec<(f64, f64)>, (f64, f64)) = match *segment {
            Seg::Line(x, y) => (vec![(x, y)], (x, y)),
            Seg::Cubic(a, b, p) => (vec![a, b, p], p),
            _ => continue,
        };
        if first.is_none() {
            first = points.iter().find_map(|&q| unit(start, q));
        }
        if let Some(direction) = points.iter().rev().find_map(|&q| unit(q, end)).or_else(|| unit(here, end)) {
            last = Some(direction);
        }
        here = end;
    }
    let (first, last) = (first?, last?);
    Some((start, (-first.0, -first.1), here, last))
}

/// `segments` mirrored across the box `w` by `h`.
fn flip_segments(segments: &[Seg], w: f64, h: f64, flip_h: bool, flip_v: bool) -> Vec<Seg> {
    let p = |(x, y): (f64, f64)| (if flip_h { w - x } else { x }, if flip_v { h - y } else { y });
    segments
        .iter()
        .map(|segment| match *segment {
            Seg::Move(x, y) => {
                let (x, y) = p((x, y));
                Seg::Move(x, y)
            }
            Seg::Line(x, y) => {
                let (x, y) = p((x, y));
                Seg::Line(x, y)
            }
            Seg::Cubic(a, b, c) => Seg::Cubic(p(a), p(b), p(c)),
            Seg::Close => Seg::Close,
        })
        .collect()
}

fn number(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

/// SVG path data of `segments`, mirrored across the box `w` by `h` when flipped.
pub fn path_data(segments: &[Seg], w: f64, h: f64, flip_h: bool, flip_v: bool) -> String {
    let x = |v: f64| number(if flip_h { w - v } else { v });
    let y = |v: f64| number(if flip_v { h - v } else { v });
    let mut out = String::new();
    for segment in segments {
        match *segment {
            Seg::Move(a, b) => {
                let _ = write!(out, "M{} {}", x(a), y(b));
            }
            Seg::Line(a, b) => {
                let _ = write!(out, "L{} {}", x(a), y(b));
            }
            Seg::Cubic(c1, c2, p) => {
                let _ = write!(
                    out,
                    "C{} {} {} {} {} {}",
                    x(c1.0),
                    y(c1.1),
                    x(c2.0),
                    y(c2.1),
                    x(p.0),
                    y(p.1)
                );
            }
            Seg::Close => out.push('Z'),
        }
    }
    out
}

/// A preset dash as the lengths of its dashes and gaps, in line widths.
pub fn dash_pattern(preset: &str) -> &'static [f64] {
    match preset {
        "dot" | "sysDot" => &[1.0, 1.0],
        "dash" => &[4.0, 3.0],
        "lgDash" => &[8.0, 3.0],
        "dashDot" => &[4.0, 3.0, 1.0, 3.0],
        "lgDashDot" => &[8.0, 3.0, 1.0, 3.0],
        "lgDashDotDot" => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
        "sysDash" => &[3.0, 1.0],
        "sysDashDot" => &[3.0, 1.0, 1.0, 1.0],
        "sysDashDotDot" => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        _ => &[],
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{b}' => out.push_str("<br>"),
            c => out.push(c),
        }
    }
    out
}

/// What a typeface the machine lacks, or a text without one, is drawn in.
const FALLBACK_FACES: &str = "Calibri,Carlito,'Segoe UI',sans-serif";

/// Quote typeface text as CSS escapes, so it cannot escape the style attribute.
fn font_family(face: Option<&str>) -> String {
    face.filter(|face| !face.is_empty() && !face.chars().any(char::is_control)).map(|face| {
        let mut escaped = String::new();
        for c in face.chars() { let _ = write!(escaped, "\\{:x} ", c as u32); }
        format!(";font-family:'{escaped}',{FALLBACK_FACES}")
    }).unwrap_or_default()
}

/// The size of an arrowhead's `w` or `len` in line widths.
fn arrow_factor(size: &str) -> f64 {
    match size {
        "sm" => 2.0,
        "lg" => 5.0,
        _ => 3.0,
    }
}

/// An arrowhead at `tip` of a line running toward it along the unit vector `dir`, for a line `width`
/// pixels wide: the markup of its path and how far the line must stop short of the tip so it does not
/// show through (a triangle's base, a stealth's notch). Lines thinner than two pixels size their heads as a two pixel line.
fn arrowhead(arrow: &ShapeArrow, tip: (f64, f64), dir: (f64, f64), width: f64, colour: &str) -> Option<(String, f64)> {
    let unit = width.max(2.0);
    let (len, wide) = (arrow_factor(&arrow.length) * unit, arrow_factor(&arrow.width) * unit);
    // Local frame: x along `dir`, tip at the origin, y to the right of `dir`.
    let at = |x: f64, y: f64| (tip.0 + dir.0 * x - dir.1 * y, tip.1 + dir.1 * x + dir.0 * y);
    let point = |(x, y): (f64, f64)| format!("{} {}", number(x), number(y));
    let polygon = |points: &[(f64, f64)]| {
        let list: Vec<String> = points.iter().map(|p| point(*p)).collect();
        format!("M{}Z", list.join("L"))
    };
    let (d, filled, trim) = match arrow.kind.as_str() {
        "triangle" => (polygon(&[at(0.0, 0.0), at(-len, wide / 2.0), at(-len, -wide / 2.0)]), true, len),
        "stealth" => {
            let notch = len * 0.75;
            (
                polygon(&[at(0.0, 0.0), at(-len, wide / 2.0), at(-notch, 0.0), at(-len, -wide / 2.0)]),
                true,
                notch,
            )
        }
        "diamond" => (
            polygon(&[at(len / 2.0, 0.0), at(0.0, wide / 2.0), at(-len / 2.0, 0.0), at(0.0, -wide / 2.0)]),
            true,
            0.0,
        ),
        "oval" => {
            let angle = dir.1.atan2(dir.0).to_degrees();
            return Some((
                format!(
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" transform=\"rotate({} {} {})\" fill=\"{colour}\" stroke=\"none\"/>",
                    number(tip.0),
                    number(tip.1),
                    number(len / 2.0),
                    number(wide / 2.0),
                    number(angle),
                    number(tip.0),
                    number(tip.1)
                ),
                0.0,
            ));
        }
        "arrow" => (
            format!("M{}L{}L{}", point(at(-len, wide / 2.0)), point(at(0.0, 0.0)), point(at(-len, -wide / 2.0))),
            false,
            0.0,
        ),
        _ => return None,
    };
    let paint = if filled {
        format!("fill=\"{colour}\" stroke=\"none\"")
    } else {
        format!("fill=\"none\" stroke=\"{colour}\" stroke-width=\"{}\" stroke-linejoin=\"miter\"", number(width))
    };
    Some((format!("<path d=\"{d}\" {paint}/>"), trim))
}

/// The `defs` of `gradient` for a `w` by `h` box drawn flipped as the shape is, and its id.
fn gradient_defs(g: &ShapeGradient, id: &str, w: f64, h: f64, flip_h: bool, flip_v: bool) -> String {
    let stops: String = g
        .stops
        .iter()
        .map(|(pos, colour)| format!("<stop offset=\"{}\" stop-color=\"{colour}\"/>", number(pos.clamp(0.0, 1.0))))
        .collect();
    if let Some(path) = &g.path {
        let _ = path;
        // A rectangle or shape path has no SVG equivalent; all three draw as a radial gradient from the focus
        // out to the farthest corner.
        let fx = if flip_h { 1.0 - g.focus[0] } else { g.focus[0] };
        let fy = if flip_v { 1.0 - g.focus[1] } else { g.focus[1] };
        let reach = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
            .iter()
            .map(|(x, y): &(f64, f64)| ((x - fx).powi(2) + (y - fy).powi(2)).sqrt())
            .fold(0.0, f64::max);
        return format!(
            "<defs><radialGradient id=\"{id}\" cx=\"{}\" cy=\"{}\" fx=\"{}\" fy=\"{}\" r=\"{}\">{stops}</radialGradient></defs>",
            number(fx),
            number(fy),
            number(fx),
            number(fy),
            number(reach)
        );
    }
    // A flipped shape flips its gradient with it.
    let mut angle = g.angle;
    if flip_h {
        angle = 180.0 - angle;
    }
    if flip_v {
        angle = -angle;
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    if g.scaled {
        // In the box's own unit square, where the angle follows the aspect ratio.
        let half = (cos.abs() + sin.abs()) / 2.0;
        format!(
            "<defs><linearGradient id=\"{id}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{stops}</linearGradient></defs>",
            number(0.5 - cos * half),
            number(0.5 - sin * half),
            number(0.5 + cos * half),
            number(0.5 + sin * half)
        )
    } else {
        // In pixels: the angle is the real one on the screen, the line reaching the corners it projects.
        let half = (w * cos.abs() + h * sin.abs()) / 2.0;
        let (cx, cy) = (w / 2.0, h / 2.0);
        format!(
            "<defs><linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{stops}</linearGradient></defs>",
            number(cx - cos * half),
            number(cy - sin * half),
            number(cx + cos * half),
            number(cy + sin * half)
        )
    }
}

/// The inside of one object: its geometry as an SVG with the text over it as HTML, then a group's children
/// each in a box of their own. `id` names the gradient among the page's others.
fn inner_markup(shape: &DrawnShape, w: f64, h: f64, zoom: f64, id: &str, images: Images<'_>) -> Option<String> {
    if shape.kind == "group" {
        return Some(finish(shape, w, h, zoom, id, String::new(), "", images));
    }
    if let Some(picture) = shape.picture.as_ref() {
        // The image (of a picture, or a shape's picture fill) or its placeholder, then the outline and a shape's text.
        let mut out = String::new();
        if let Some(label) = &picture.placeholder {
            let _ = write!(
                out,
                "<div style=\"position:absolute;left:0;top:0;width:{}px;height:{}px;box-sizing:border-box;border:1px dashed #808080;background:#F2F2F2;color:#404040;font-size:{}px;display:flex;align-items:center;justify-content:center;text-align:center;overflow:hidden\">{}</div>",
                number(w),
                number(h),
                number(11.0 * 96.0 / 72.0 * zoom),
                escape(label)
            );
        } else if let Some(image) = images(shape.id) {
            let _ = write!(
                out,
                "<div style=\"position:absolute;left:0;top:0;width:100%;height:100%;overflow:hidden;{}\"><img src=\"{}\" alt=\"{}\" draggable=\"false\" style=\"{}\"></div>",
                flip_style([shape.flip_horizontal, shape.flip_vertical]),
                escape(&image),
                escape(picture.description.as_deref().unwrap_or("")),
                crop_style(picture.crop)
            );
        }
        let mut frame = shape.clone();
        frame.picture = None;
        frame.kind = "shape".into();
        frame.fill = None;
        frame.gradient = None;
        if shape.kind == "picture" {
            frame.text = None;
        } else {
            frame.kind = shape.kind.clone();
        }
        if frame.line.is_some() || frame.text.is_some() {
            if let Some(path) = inner_markup(&frame, w, h, zoom, id, images) {
                out.push_str(&path);
            }
        }
        return Some(out);
    }
    let custom = shape.geometry == "custom";
    // A custom geometry strokes its stroked paths and fills its filled ones; one whose paths are all unfilled
    // is a line, with arrowheads on its ends.
    let mut segments =
        if custom { custom_segments(shape, w, h, |p| p.stroke) } else { geometry_path(&shape.geometry, w, h, &shape.adjust)? };
    let open = if custom { shape.custom.iter().all(|p| p.fill == "none") } else { open_geometry(&shape.geometry) };
    let filled_part = (custom && !open).then(|| custom_segments(shape, w, h, |p| p.fill != "none"));
    let mut stroke = String::from("stroke=\"none\"");
    // The stroke's width and dashes, for the shadow to repeat in its own colour.
    let mut stroke_rest = String::new();
    let mut heads = String::new();
    // A line is flipped by its end points, so its arrowheads sit on the flipped ends.
    let (mut flip_h, mut flip_v) = (shape.flip_horizontal, shape.flip_vertical);
    if let Some(line) = &shape.line {
        let width = line.width * zoom;
        stroke_rest = format!("stroke-width=\"{}\"", number(width));
        // A level or upright line fills whole pixels.
        if open && (w == 0.0 || h == 0.0) {
            stroke_rest.push_str(" shape-rendering=\"crispEdges\"");
        }
        let dashes = dash_pattern(&line.dash);
        if !dashes.is_empty() {
            let list: Vec<String> = dashes.iter().map(|d| number(d * width)).collect();
            let _ = write!(stroke_rest, " stroke-dasharray=\"{}\"", list.join(" "));
        }
        stroke = format!("stroke=\"{}\" {stroke_rest}", line.colour);
        if open {
            // The path is flipped by its points, so its arrowheads sit on the flipped ends and follow the
            // direction the path leaves them in (a bent or curved connector's first and last segments).
            segments = flip_segments(&segments, w, h, flip_h, flip_v);
            (flip_h, flip_v) = (false, false);
            if let Some((tip_a, out_a, tip_b, out_b)) = path_ends(&segments) {
                let trim_a = line.head.as_ref().and_then(|e| arrowhead(e, tip_a, out_a, width, &line.colour));
                let trim_b = line.tail.as_ref().and_then(|e| arrowhead(e, tip_b, out_b, width, &line.colour));
                if let Some((markup, trim)) = trim_a {
                    heads.push_str(&markup);
                    segments[0] = Seg::Move(tip_a.0 - out_a.0 * trim, tip_a.1 - out_a.1 * trim);
                }
                if let Some((markup, trim)) = trim_b {
                    heads.push_str(&markup);
                    let end = (tip_b.0 - out_b.0 * trim, tip_b.1 - out_b.1 * trim);
                    match segments.last_mut() {
                        Some(Seg::Line(x, y)) => (*x, *y) = end,
                        Some(Seg::Cubic(_, _, p)) => *p = end,
                        _ => {}
                    }
                }
            }
        }
    }
    let d = path_data(&segments, w, h, flip_h, flip_v);
    let mut defs = String::new();
    let fill = if open {
        "none".to_owned()
    } else if let Some(gradient) = &shape.gradient {
        defs = gradient_defs(gradient, id, w, h, shape.flip_horizontal, shape.flip_vertical);
        format!("url(#{id})")
    } else if let Some(pattern) = &shape.pattern {
        defs = pattern_defs(pattern, id);
        format!("url(#{id}p)")
    } else {
        shape.fill.clone().unwrap_or_else(|| "none".to_owned())
    };
    let mut shadow = String::new();
    if let Some(s) = &shape.shadow {
        let filled = !open && (shape.gradient.is_some() || shape.pattern.is_some() || shape.fill.is_some());
        let stroked = shape.line.is_some();
        if filled || stroked {
            let (anchor_x, anchor_y) = align_point(&s.align, w, h);
            let (mut dx, mut dy) = (s.dx * zoom, s.dy * zoom);
            if !s.rotate {
                // The offset stays where the file points it while the shape turns.
                let (sin, cos) = (-shape.rotation).to_radians().sin_cos();
                (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
            }
            let sigma = s.blur * zoom / 2.0;
            let filter = if sigma > 0.0 {
                let _ = write!(
                    defs,
                    "<filter id=\"{id}s\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\"><feGaussianBlur stdDeviation=\"{}\"/></filter>",
                    number(sigma)
                );
                format!(" filter=\"url(#{id}s)\"")
            } else {
                String::new()
            };
            let paint = format!(
                "fill=\"{}\" {}",
                if filled { s.colour.as_str() } else { "none" },
                if stroked { format!("stroke=\"{}\" {stroke_rest}", s.colour) } else { "stroke=\"none\"".to_owned() }
            );
            let _ = write!(
                shadow,
                "<path d=\"{d}\" {paint}{filter} transform=\"translate({} {}) translate({} {}) scale({} {}) translate({} {})\"/>",
                number(dx),
                number(dy),
                number(anchor_x),
                number(anchor_y),
                number(s.scale[0]),
                number(s.scale[1]),
                number(-anchor_x),
                number(-anchor_y)
            );
        }
    }
    // A plain rectangle's solid outline as Excel 16 draws it: whole pixels in the full line colour, not antialiased.
    // One pixel is the first in the frame and the first past it, two pixels the one before each of those as well, and
    // three one on either side (pictures at 100%, dc-a5pyx).
    let crisp = (!custom && shape.geometry == "rect" && shape.rotation == 0.0)
        .then_some(shape.line.as_ref())
        .flatten()
        .filter(|line| dash_pattern(&line.dash).is_empty());
    let (fill_path, stroke_path) = match (&filled_part, crisp) {
        (_, Some(line)) => {
            let width = (line.width * zoom).round().max(1.0);
            let start = (width / 2.0).fract();
            (
                format!("<path d=\"{d}\" fill=\"{fill}\" stroke=\"none\"/>"),
                format!(
                    "<rect data-outline=\"crisp\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" shape-rendering=\"crispEdges\"/>",
                    number(start), number(start), number(w), number(h), line.colour, number(width)
                ),
            )
        }
        // A custom geometry whose filled and stroked paths differ: the fill beneath, the strokes over it.
        (Some(fills), None) if *fills != segments => {
            let filled = path_data(fills, w, h, flip_h, flip_v);
            (format!("<path d=\"{filled}\" fill=\"{fill}\" stroke=\"none\"/>"), format!("<path d=\"{d}\" fill=\"none\" {stroke}/>"))
        }
        _ => (format!("<path d=\"{d}\" fill=\"{fill}\" {stroke}/>"), String::new()),
    };
    // A path filled `darken`, `darkenLess`, `lighten` or `lightenLess` shades the fill beneath it (the shades are
    // assumed: black or white at 40% and 20% over the fill, until Excel's render decides).
    let mut shade = String::new();
    if custom && fill != "none" {
        for path in &shape.custom {
            let overlay = match path.fill.as_str() {
                "darken" => "rgba(0,0,0,0.4)",
                "darkenLess" => "rgba(0,0,0,0.2)",
                "lighten" => "rgba(255,255,255,0.4)",
                "lightenLess" => "rgba(255,255,255,0.2)",
                _ => continue,
            };
            let one = DrawnShape { custom: vec![path.clone()], ..shape.clone() };
            let d = path_data(&custom_segments(&one, w, h, |_| true), w, h, flip_h, flip_v);
            let _ = write!(shade, "<path d=\"{d}\" fill=\"{overlay}\" stroke=\"none\"/>");
        }
    }
    // A line is taken hold of within a few pixels of it, as in Excel (the margin is assumed).
    if open && shape.line.is_some() {
        let _ = write!(heads, "<path data-grip=\"\" d=\"{d}\" fill=\"none\" stroke=\"transparent\" stroke-width=\"9\"/>");
    }
    // The shades sit over the fill and under the strokes.
    let mut body = format!("{fill_path}{shade}{stroke_path}{heads}");
    if let Some(effects) = &shape.effects {
        body = with_effects(effects, &body, h, zoom, id, &mut defs);
    }
    Some(finish(shape, w, h, zoom, id, defs, &format!("{shadow}{body}"), images))
}

/// The drawn shape `body` with its soft edges, its glow under it and its reflection below, `h` being its height.
fn with_effects(effects: &DrawnEffects, body: &str, h: f64, zoom: f64, id: &str, defs: &mut String) -> String {
    let around = "x=\"-100%\" y=\"-100%\" width=\"300%\" height=\"300%\"";
    let mut own = body.to_owned();
    if let Some(radius) = effects.soft_edge.filter(|radius| *radius > 0.0) {
        let half = number(radius * zoom / 2.0);
        let _ = write!(
            defs,
            "<filter id=\"{id}e\" {around}><feMorphology in=\"SourceAlpha\" operator=\"erode\" radius=\"{half}\"/><feGaussianBlur stdDeviation=\"{}\" result=\"edge\"/><feComposite in=\"SourceGraphic\" in2=\"edge\" operator=\"in\"/></filter>",
            number(radius * zoom / 4.0)
        );
        own = format!("<g filter=\"url(#{id}e)\">{own}</g>");
    }
    let mut under = String::new();
    if let Some((radius, colour)) = effects.glow.as_ref().filter(|(radius, _)| *radius > 0.0) {
        let _ = write!(
            defs,
            "<filter id=\"{id}w\" {around}><feMorphology in=\"SourceAlpha\" operator=\"dilate\" radius=\"{}\"/><feGaussianBlur stdDeviation=\"{}\" result=\"glow\"/><feFlood flood-color=\"{colour}\"/><feComposite in2=\"glow\" operator=\"in\"/></filter>",
            number(radius * zoom / 2.0),
            number(radius * zoom / 4.0)
        );
        under = format!("<g filter=\"url(#{id}w)\">{own}</g>");
    }
    if let Some(mirror) = &effects.reflection {
        // The mask is laid out as the shape stands: the reflection starts at its lower edge.
        let _ = write!(
            defs,
            "<linearGradient id=\"{id}r\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"{}\" x2=\"0\" y2=\"{}\"><stop offset=\"0\" stop-color=\"#fff\" stop-opacity=\"{}\"/><stop offset=\"1\" stop-color=\"#fff\" stop-opacity=\"{}\"/><stop offset=\"1\" stop-color=\"#fff\" stop-opacity=\"0\"/></linearGradient><mask id=\"{id}m\" {around}><rect {around} fill=\"url(#{id}r)\"/></mask>",
            number(h),
            number(h * (1.0 - mirror.size)),
            number(mirror.start),
            number(mirror.end)
        );
        let blur = if mirror.blur > 0.0 {
            let _ = write!(defs, "<filter id=\"{id}b\" {around}><feGaussianBlur stdDeviation=\"{}\"/></filter>", number(mirror.blur * zoom / 2.0));
            format!(" filter=\"url(#{id}b)\"")
        } else {
            String::new()
        };
        under = format!(
            "<g transform=\"translate(0 {}) scale(1 -1)\"{blur}><g mask=\"url(#{id}m)\">{own}</g></g>{under}",
            number(2.0 * h + mirror.distance * zoom)
        );
    }
    under + &own
}

/// The segments of a custom geometry's paths that `keep` picks, scaled to a `w` by `h` box.
fn custom_segments(shape: &DrawnShape, w: f64, h: f64, keep: impl Fn(&DrawnPath) -> bool) -> Vec<Seg> {
    let at = |(x, y): (f64, f64)| (x * w, y * h);
    shape
        .custom
        .iter()
        .filter(|p| keep(p))
        .flat_map(DrawnPath::segments)
        .map(|segment| match segment {
            Seg::Move(x, y) => {
                let (x, y) = at((x, y));
                Seg::Move(x, y)
            }
            Seg::Line(x, y) => {
                let (x, y) = at((x, y));
                Seg::Line(x, y)
            }
            Seg::Cubic(a, b, c) => Seg::Cubic(at(a), at(b), at(c)),
            Seg::Close => Seg::Close,
        })
        .collect()
}

/// The 8 by 8 cells of a preset pattern, one byte a row, the high bit leftmost: a set bit is the
/// foreground. Measured against Excel 16 (dw1 Windows run, 2026-11-20, 800% crops): pct50, ltHorz, dkUpDiag,
/// smCheck, lgGrid and horzBrick as below, pct20 Excel's 4 by 4 two-dot tile, diagCross with its half-tone
/// cells ([`pattern_half_cells`]). The other percentages are an ordered dither of their share and the other
/// presets are drawn from their names (assumed until Excel's renders decide the exact cells).
pub fn pattern_cells(preset: &str) -> [u8; 8] {
    if preset == "pct20" {
        return [0, 0x44, 0, 0x11, 0, 0x44, 0, 0x11];
    }
    const BAYER: [[u8; 8]; 8] = [
        [0, 32, 8, 40, 2, 34, 10, 42],
        [48, 16, 56, 24, 50, 18, 58, 26],
        [12, 44, 4, 36, 14, 46, 6, 38],
        [60, 28, 52, 20, 62, 30, 54, 22],
        [3, 35, 11, 43, 1, 33, 9, 41],
        [51, 19, 59, 27, 49, 17, 57, 25],
        [15, 47, 7, 39, 13, 45, 5, 37],
        [63, 31, 55, 23, 61, 29, 53, 21],
    ];
    if let Some(share) = preset.strip_prefix("pct").and_then(|p| p.parse::<u32>().ok()) {
        let set = (share.min(100) * 64 + 50) / 100;
        let mut rows = [0u8; 8];
        for (y, row) in rows.iter_mut().enumerate() {
            for x in 0..8 {
                if u32::from(BAYER[y][x]) < set {
                    *row |= 0x80 >> x;
                }
            }
        }
        return rows;
    }
    let mirror = |rows: [u8; 8]| rows.map(u8::reverse_bits);
    match preset {
        "horz" => [0xFF, 0, 0, 0, 0, 0, 0, 0],
        "ltHorz" => [0xFF, 0, 0, 0, 0xFF, 0, 0, 0],
        "narHorz" => [0xFF, 0, 0xFF, 0, 0xFF, 0, 0xFF, 0],
        "dkHorz" => [0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0],
        "dashHorz" => [0xF0, 0, 0, 0, 0x0F, 0, 0, 0],
        "vert" => [0x80; 8],
        "ltVert" => [0x88; 8],
        "narVert" => [0xAA; 8],
        "dkVert" => [0xCC; 8],
        "dashVert" => [0x80, 0x80, 0x80, 0x80, 0x08, 0x08, 0x08, 0x08],
        "dnDiag" => [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01],
        "ltDnDiag" => [0x88, 0x44, 0x22, 0x11, 0x88, 0x44, 0x22, 0x11],
        "dkDnDiag" => [0xCC, 0x66, 0x33, 0x99, 0xCC, 0x66, 0x33, 0x99],
        "wdDnDiag" => [0xC1, 0xE0, 0x70, 0x38, 0x1C, 0x0E, 0x07, 0x83],
        "dashDnDiag" => [0x88, 0x44, 0, 0, 0x88, 0x44, 0, 0],
        "upDiag" => mirror(pattern_cells("dnDiag")),
        "ltUpDiag" => mirror(pattern_cells("ltDnDiag")),
        "dkUpDiag" => mirror(pattern_cells("dkDnDiag")),
        "wdUpDiag" => mirror(pattern_cells("wdDnDiag")),
        "dashUpDiag" => mirror(pattern_cells("dashDnDiag")),
        "cross" | "lgGrid" => [0xFF, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80],
        "smGrid" => [0xFF, 0x88, 0x88, 0x88, 0xFF, 0x88, 0x88, 0x88],
        "dotGrid" => [0xAA, 0, 0x80, 0, 0x80, 0, 0x80, 0],
        "diagCross" => [0x84, 0x48, 0x30, 0x30, 0x48, 0x84, 0x03, 0x03],
        "smCheck" => [0x99, 0x66, 0x66, 0x99, 0x99, 0x66, 0x66, 0x99],
        "lgCheck" => [0xF0, 0xF0, 0xF0, 0xF0, 0x0F, 0x0F, 0x0F, 0x0F],
        "solidDmnd" => [0x10, 0x38, 0x7C, 0xFE, 0x7C, 0x38, 0x10, 0],
        "openDmnd" => [0x80, 0x41, 0x22, 0x14, 0x08, 0x14, 0x22, 0x41],
        "dotDmnd" => [0x80, 0, 0x22, 0, 0x08, 0, 0x22, 0],
        "horzBrick" => [0xFF, 0x80, 0x80, 0x80, 0xFF, 0x08, 0x08, 0x08],
        "diagBrick" => [0x80, 0x40, 0x20, 0x10, 0x18, 0x24, 0x42, 0x81],
        "zigZag" => [0x81, 0x42, 0x24, 0x18, 0x81, 0x42, 0x24, 0x18],
        "wave" => [0, 0x18, 0xA4, 0x03, 0, 0x18, 0xA4, 0x03],
        "trellis" => [0xFF, 0x66, 0xFF, 0x99, 0xFF, 0x66, 0xFF, 0x99],
        "smConfetti" => [0x80, 0x08, 0x40, 0x02, 0x10, 0x01, 0x20, 0x04],
        "lgConfetti" => [0xB1, 0x30, 0x03, 0x1B, 0xD8, 0xC0, 0x0C, 0x8D],
        "weave" => [0x88, 0x54, 0x22, 0x45, 0x88, 0x14, 0x22, 0x51],
        "plaid" => [0xAA, 0x55, 0xAA, 0x55, 0xF0, 0xF0, 0xF0, 0xF0],
        "sphere" => [0x77, 0x98, 0xF8, 0xF8, 0x77, 0x89, 0x8F, 0x8F],
        "divot" => [0, 0x20, 0x40, 0x20, 0, 0x04, 0x02, 0x04],
        "shingle" => [0x03, 0x84, 0x48, 0x30, 0x0C, 0x02, 0x01, 0x01],
        _ => pattern_cells("pct50"),
    }
}

/// The cells of a preset pattern Excel draws half in its foreground, half in its background (as `pattern_cells`):
/// diagCross's antialiased lines.
pub fn pattern_half_cells(preset: &str) -> [u8; 8] {
    match preset {
        "diagCross" => [0x4B, 0xB4, 0x48, 0x48, 0xB4, 0x4B, 0x84, 0x84],
        _ => [0; 8],
    }
}

/// The path of the set cells of `cells` in an 8 by 8 tile.
fn cells_path(cells: [u8; 8]) -> String {
    let mut d = String::new();
    for (y, row) in cells.iter().enumerate() {
        let mut x = 0;
        while x < 8 {
            if row & (0x80 >> x) != 0 {
                let start = x;
                while x < 8 && row & (0x80 >> x) != 0 {
                    x += 1;
                }
                let _ = write!(d, "M{start} {y}h{}v1h-{}z", x - start, x - start);
            } else {
                x += 1;
            }
        }
    }
    d
}

/// The `defs` of a pattern fill: its background with its foreground cells over it (and its half-tone cells in the
/// foreground at half strength), repeating every 8 pixels.
fn pattern_defs(p: &ShapePattern, id: &str) -> String {
    let d = cells_path(pattern_cells(&p.preset));
    let half = cells_path(pattern_half_cells(&p.preset));
    let half = if half.is_empty() { String::new() } else { format!("<path d=\"{half}\" fill=\"{}\" fill-opacity=\"0.5\"/>", p.foreground) };
    format!(
        "<defs><pattern id=\"{id}p\" patternUnits=\"userSpaceOnUse\" width=\"8\" height=\"8\"><rect width=\"8\" height=\"8\" fill=\"{}\"/><path d=\"{d}\" fill=\"{}\"/>{half}</pattern></defs>",
        p.background, p.foreground
    )
}

/// The svg of `paths`, the text of `shape` over it and a group's children, after `out`.
#[allow(clippy::too_many_arguments)]
fn finish(
    shape: &DrawnShape,
    w: f64,
    h: f64,
    zoom: f64,
    id: &str,
    defs: String,
    paths: &str,
    images: Images<'_>,
) -> String {
    let mut out = String::new();
    if !paths.is_empty() {
        let _ = write!(
            out,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" overflow=\"visible\" style=\"display:block;position:absolute;left:0;top:0\">{defs}{paths}</svg>",
            // An svg without a width or height is not drawn, also when a line in it leaves its box.
            number(w.max(1.0)),
            number(h.max(1.0))
        );
    }
    if let Some(text) = &shape.text {
        let [l, t, r, b] = text.inset.map(|v| v * zoom);
        let justify = match text.anchor.as_str() {
            "ctr" => "center",
            "b" => "flex-end",
            _ => "flex-start",
        };
        // A shape flipped vertically carries its text upside down, as Excel's does.
        let turn = if shape.flip_vertical { "transform:rotate(180deg);" } else { "" };
        // The text rectangle the worker worked out from the geometry's definition, else the model's own.
        let [rl, rt, rr, rb] = match shape.custom_text {
            Some([l, t, r, b]) => [l * w, t * h, r * w, b * h],
            None => text_rect(&shape.geometry, w, h, &shape.adjust),
        };
        let _ = write!(
            out,
            "<div class=\"dna-shape-text\" style=\"position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;box-sizing:border-box;padding:{}px {}px {}px {}px;display:flex;flex-direction:column;justify-content:{justify};font-size:{}px;line-height:1.2;color:{};font-weight:{};font-style:{}{}{};white-space:{};overflow:{};{turn}\">",
            number(rl),
            // Excel's line of text lies one pixel lower than its box, at every zoom.
            number(rt + 1.0),
            number((rr - rl).max(0.0)),
            number((rb - rt).max(0.0)),
            number(t),
            number(r),
            number(b),
            number(l),
            number(text.size * zoom),
            text.colour,
            if text.bold { "bold" } else { "normal" },
            if text.italic { "italic" } else { "normal" },
            Some(font_family(text.face.as_deref())).filter(|f| !f.is_empty()).unwrap_or_else(|| format!(";font-family:{FALLBACK_FACES}")),
            if text.underline { ";text-decoration:underline" } else { "" },
            if text.wrap { "pre-wrap" } else { "pre" },
            if text.clip { "clip" } else if text.clip_across { "clip visible" } else { "visible" },
        );
        let columns = text.clip && text.wrap;
        if columns {
            // Excel leaves out a line that does not fit whole. Here such a line goes on in a second column, which
            // starts past the shape's side and is cut off with everything there. A line that does not wrap has no
            // column: the browser would cut it off at the column's side.
            let _ = write!(
                out, "<div style=\"flex:none;max-height:{}px;column-count:1;column-fill:auto;column-gap:{}px{}\">",
                number((rb - rt - t - b).max(1.0)), number(r + 1.0), if text.centred { ";align-self:center" } else { "" }
            );
        } else if text.centred {
            out.push_str("<div style=\"flex:none;align-self:center\">");
        }
        for paragraph in &text.paragraphs {
            let align = match paragraph.align.as_str() {
                "ctr" => "center",
                "r" => "right",
                "just" => "justify",
                _ => "left",
            };
            let [left, right, first] = paragraph.indents.map(|indent| indent * zoom);
            let [before, after] = paragraph.room.map(|room| room * zoom);
            let mut place = if zeros(&paragraph.room) && left == 0.0 && right == 0.0 {
                "margin:0;min-height:1.2em".to_owned()
            } else {
                format!("margin:{}px {}px {}px {}px;min-height:1.2em", number(before), number(right), number(after), number(left))
            };
            if first != 0.0 {
                let _ = write!(place, ";text-indent:{}px", number(first));
            }
            if let Some(pixels) = paragraph.line_pixels {
                let _ = write!(place, ";line-height:{}px", number(pixels * zoom));
            } else if let Some(share) = paragraph.line_share {
                let _ = write!(place, ";line-height:{}", number(1.2 * share));
            }
            let _ = write!(out, "<p style=\"flex:none;{place};text-align:{align}\">");
            if !paragraph.runs.is_empty() && paragraph.runs.iter().map(|r| r.text.as_str()).collect::<String>() == paragraph.text {
                for run in &paragraph.runs {
                    let face = font_family(run.face.as_deref());
                    let mut more = match (run.underline, run.strike) {
                        (true, true) => ";text-decoration:underline line-through",
                        (true, false) => ";text-decoration:underline",
                        (false, true) => ";text-decoration:line-through",
                        (false, false) => "",
                    }.to_owned();
                    let mut size = run.size * zoom;
                    if let Some(raise) = run.raise {
                        // Moved by itself, so that the line keeps its height.
                        let _ = write!(more, ";position:relative;top:{}px;line-height:0", number(-raise * size));
                        size *= RAISED_SIZE;
                    }
                    if let Some(spacing) = run.spacing {
                        let _ = write!(more, ";letter-spacing:{}px", number(spacing * zoom));
                    }
                    let _ = write!(out, "<span style=\"font-size:{}px;font-weight:{};font-style:{};color:{}{}{more}\">{}</span>",
                        number(size), if run.bold { "bold" } else { "normal" },
                        if run.italic { "italic" } else { "normal" }, run.colour, face, escape(&run.text));
                }
            } else {
                out.push_str(&escape(&paragraph.text));
            }
            out.push_str("</p>");
        }
        out.push_str(if columns || text.centred { "</div></div>" } else { "</div>" });
    }
    if let Some(math) = &shape.math {
        let [l, t, r, b] = math.inset.map(|v| v * zoom);
        let [rl, rt, rr, rb] = match shape.custom_text {
            Some([fl, ft, fr, fb]) => [fl * w, ft * h, fr * w, fb * h],
            None => text_rect(&shape.geometry, w, h, &shape.adjust),
        };
        let justify = match math.anchor.as_str() {
            "ctr" => "center",
            "b" => "flex-end",
            _ => "flex-start",
        };
        // Each line's `math` is laid out inline in display style (the `.dna-shape-math math` rule in workbook.css: an inline
        // style on a MathML element would not survive the page's CSP), so the block's justification places it.
        let lines = &math.markup;
        let _ = write!(
            out,
            "<div class=\"dna-shape-math\" style=\"position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;box-sizing:border-box;padding:{}px {}px {}px {}px;display:flex;flex-direction:column;justify-content:{justify};text-align:{};font-family:'Cambria Math','STIX Two Math',math;font-size:{}px;color:{};white-space:nowrap;overflow:visible\">{lines}</div>",
            number(rl),
            number(rt),
            number((rr - rl).max(0.0)),
            number((rb - rt).max(0.0)),
            number(t),
            number(r),
            number(b),
            number(l),
            math.align,
            number(math.size * zoom),
            math.colour,
        );
    }
    for (index, child) in shape.children.iter().enumerate() {
        let [rx, ry, rw, rh] = child.rel;
        let (cw, ch) = (w * rw, h * rh);
        let (left, top) = (w * rx, h * ry);
        let child_id = format!("{id}c{index}");
        if let Some(body) = inner_markup(&child.shape, cw, ch, zoom, &child_id, images) {
            let turn = rotation_style(child.shape.rotation);
            let runs = child.runs.map(|id| format!(" data-runs=\"{id}\"")).unwrap_or_default();
            let _ = write!(
                out,
                "<div{runs} style=\"position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;{turn}\">{body}</div>",
                number(left),
                number(top),
                number(cw),
                number(ch)
            );
        }
    }
    out
}

fn rotation_style(degrees: f64) -> String {
    if degrees.rem_euclid(360.0) == 0.0 {
        String::new()
    } else {
        format!("transform:rotate({}deg);", number(degrees))
    }
}

/// The image of the picture with an identity, as a `data:` URL.
pub type Images<'a> = &'a dyn Fn(u32) -> Option<String>;

/// The markup of `shape` for a box `w` by `h` pixels at zoom `zoom`, before the object's own rotation, which
/// the caller puts on the box: an SVG of the geometry (with its gradient and arrowheads) with the text over it
/// as HTML, padded by the insets and placed by the vertical anchor, and a group's children in turned boxes
/// inside it. `id` starts the names of its gradients and patterns, and is to be the document's only use of it.
/// `None` for a geometry not drawn.
pub fn shape_markup(shape: &DrawnShape, w: f64, h: f64, zoom: f64, id: &str, images: Images<'_>) -> Option<String> {
    inner_markup(shape, w, h, zoom, id, images)
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn shape_markup(shape: &DrawnShape, w: f64, h: f64, zoom: f64) -> Option<String> {
        super::shape_markup(shape, w, h, zoom, "s", &|_| None)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__preset_paths() {
        let rect = geometry_path("rect", 40.0, 20.0, &[]).unwrap();
        assert_eq!(path_data(&rect, 40.0, 20.0, false, false), "M0 0L40 0L40 20L0 20Z");
        // A rounded rectangle's radius is a sixth of the shorter side, 20 * 0.16667 = 3.333.
        let round = path_data(&geometry_path("roundRect", 40.0, 20.0, &[]).unwrap(), 40.0, 20.0, false, false);
        assert!(round.starts_with("M3.333 0L36.667 0C"), "{round}");
        assert!(round.ends_with("Z"));
        // An ellipse touches the middle of each side.
        let oval = path_data(&geometry_path("ellipse", 40.0, 20.0, &[]).unwrap(), 40.0, 20.0, false, false);
        assert!(oval.starts_with("M0 10C0 4.477 "), "{oval}");
        assert!(oval.contains(" 20 0C") && oval.contains(" 40 10C") && oval.contains(" 20 20C"), "{oval}");
        // A line flipped vertically runs from the bottom-left corner to the top-right.
        let line = geometry_path("straightConnector1", 40.0, 20.0, &[]).unwrap();
        assert_eq!(path_data(&line, 40.0, 20.0, false, true), "M0 20L40 0");
        assert_eq!(path_data(&line, 40.0, 20.0, true, false), "M40 0L0 20");
        assert!(geometry_path("star5", 40.0, 20.0, &[]).is_none());
    }

    fn sample() -> DrawnShape {
        DrawnShape {
            kind: "shape".into(),
            geometry: "rect".into(),
            flip_horizontal: false,
            flip_vertical: false,
            fill: Some("#FF8000".into()),
            gradient: None,
            rotation: 0.0,
            pattern: None,
            custom: Vec::new(),
            custom_text: None,
            math: None,
            adjust: Vec::new(),
            children: Vec::new(),
            id: 0,
            picture: None,
            shadow: None,
            effects: None,
            line: Some(ShapeStroke { width: 2.0, colour: "#ED7D31".into(), dash: "dash".into(), head: None, tail: None }),
            text: Some(ShapeText {
                face: None,
                paragraphs: vec![
                    ShapeParagraph { text: "a < b".into(), align: "ctr".into(), runs: Vec::new(), indents: [0.0; 3], room: [0.0; 2], line_share: None, line_pixels: None },
                    ShapeParagraph { text: String::new(), align: "l".into(), runs: Vec::new(), indents: [0.0; 3], room: [0.0; 2], line_share: None, line_pixels: None },
                ],
                inset: [9.6, 4.8, 9.6, 4.8],
                anchor: "ctr".into(),
                wrap: true,
                clip: false,
                clip_across: false,
                centred: false,
                size: 14.666,
                bold: true,
                italic: false,
                underline: false,
                colour: "#000000".into(),
            }),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__markup_has_fill_outline_dash_and_padded_anchored_paragraphs() {
        let markup = shape_markup(&sample(), 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("<path d=\"M0 0L80 0L80 40L0 40Z\" fill=\"#FF8000\" stroke=\"#ED7D31\" stroke-width=\"2\" stroke-dasharray=\"8 6\"/>"), "{markup}");
        assert!(markup.contains("padding:4.8px 9.6px 4.8px 9.6px"), "{markup}");
        assert!(markup.contains("justify-content:center"), "{markup}");
        assert!(markup.contains("<p style=\"flex:none;margin:0;min-height:1.2em;text-align:center\">a &lt; b</p>"), "{markup}");
        assert!(markup.contains("text-align:left\"></p>"), "{markup}");
        assert!(markup.contains("font-weight:bold"), "{markup}");
        let mut named = sample();
        named.text.as_mut().unwrap().face = Some("A\";color:red".into());
        named.text.as_mut().unwrap().underline = true;
        let named_markup = shape_markup(&named, 80.0, 40.0, 1.0).unwrap();
        assert!(named_markup.contains("font-family:'\\41 \\22 \\3b "), "{named_markup}");
        assert!(named_markup.contains("text-decoration:underline"), "{named_markup}");
        assert!(!named_markup.contains("color:red"), "{named_markup}");
        // Zoom scales the stroke and the insets with the frame.
        let zoomed = shape_markup(&sample(), 160.0, 80.0, 2.0).unwrap();
        assert!(zoomed.contains("stroke-width=\"4\" stroke-dasharray=\"16 12\""), "{zoomed}");
        assert!(zoomed.contains("padding:9.6px 19.2px 9.6px 19.2px"), "{zoomed}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn mixed_text_runs_keep_their_properties_and_escape_text() {
        let mut shape = sample();
        let paragraph = &mut shape.text.as_mut().unwrap().paragraphs[0];
        paragraph.runs = vec![
            ShapeParagraphRun { text: "a ".into(), face: None, size: 12.0, bold: true, italic: false, underline: false, colour: "#FF0000".into(), strike: false, raise: None, spacing: None },
            ShapeParagraphRun { text: "< b".into(), face: None, size: 16.0, bold: false, italic: true, underline: false, colour: "#000000".into(), strike: false, raise: None, spacing: None },
        ];
        let markup = shape_markup(&shape, 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("font-size:12px;font-weight:bold;font-style:normal;color:#FF0000\">a </span>"), "{markup}");
        assert!(markup.contains("font-size:16px;font-weight:normal;font-style:italic;color:#000000\">&lt; b</span>"), "{markup}");
        shape.text.as_mut().unwrap().paragraphs[0].runs[1].face = Some("X\";color:red".into());
        let markup = shape_markup(&shape, 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("font-family:'\\58 \\22 \\3b "), "{markup}");
        assert!(!markup.contains("color:red"), "{markup}");
        shape.text.as_mut().unwrap().paragraphs[0].text = "edited".into();
        let markup = shape_markup(&shape, 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains(">edited</p>"), "{markup}");
        assert!(!markup.contains("<span style="), "{markup}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__a_line_has_no_fill_and_an_undrawn_geometry_has_no_markup() {
        let mut line = sample();
        line.geometry = "line".into();
        line.text = None;
        let markup = shape_markup(&line, 40.0, 0.0, 1.0).unwrap();
        assert!(markup.contains("fill=\"none\""), "{markup}");
        assert!(markup.contains("d=\"M0 0L40 0\""), "{markup}");
        let mut star = sample();
        star.geometry = "star5".into();
        assert!(shape_markup(&star, 40.0, 40.0, 1.0).is_none());
        // No outline: none is drawn.
        let mut bare = sample();
        bare.line = None;
        bare.text = None;
        assert!(shape_markup(&bare, 80.0, 40.0, 1.0).unwrap().contains("stroke=\"none\""));
    }

    fn d(prst: &str, w: f64, h: f64, adjust: &[(&str, i64)]) -> String {
        let adjust: Vec<(String, i64)> = adjust.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
        path_data(&geometry_path(prst, w, h, &adjust).unwrap(), w, h, false, false)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__polygon_presets_follow_the_definitions_and_their_adjusts() {
        // triangle: the apex at adj/100000 of the width.
        assert_eq!(d("triangle", 40.0, 20.0, &[]), "M0 20L20 0L40 20Z");
        assert_eq!(d("triangle", 40.0, 20.0, &[("adj", 25000)]), "M0 20L10 0L40 20Z");
        assert_eq!(d("rtTriangle", 40.0, 20.0, &[]), "M0 20L0 0L40 20Z");
        assert_eq!(d("diamond", 40.0, 20.0, &[]), "M0 10L20 0L40 10L20 20Z");
        assert_eq!(d("flowChartDecision", 40.0, 20.0, &[]), d("diamond", 40.0, 20.0, &[]));
        assert_eq!(d("flowChartConnector", 40.0, 20.0, &[]), d("ellipse", 40.0, 20.0, &[]));
        assert_eq!(d("flowChartExtract", 40.0, 20.0, &[]), d("triangle", 40.0, 20.0, &[]));
        assert_eq!(geometry_path("flowChartAlternateProcess", 120.0, 60.0, &[]), Some(rounded(120.0, 60.0, 10.0)));
        assert_eq!(d("flowChartProcess", 40.0, 20.0, &[]), d("rect", 40.0, 20.0, &[]));
        // parallelogram: the slant is ss * adj / 100000, held to 100000 * w / ss.
        assert_eq!(d("parallelogram", 100.0, 40.0, &[]), "M0 40L10 0L100 0L90 40Z");
        assert_eq!(d("parallelogram", 100.0, 40.0, &[("adj", 200000)]), "M0 40L80 0L100 0L20 40Z");
        assert_eq!(d("parallelogram", 100.0, 40.0, &[("adj", 900000)]), "M0 40L100 0L100 0L0 40Z");
        // trapezoid: the top is narrower by ss * adj / 100000 each side; adj is held to 50000 * w / ss.
        assert_eq!(d("trapezoid", 100.0, 40.0, &[]), "M0 40L10 0L90 0L100 40Z");
        assert_eq!(d("trapezoid", 100.0, 40.0, &[("adj", 900000)]), "M0 40L50 0L50 0L100 40Z");
        assert_eq!(d("hexagon", 100.0, 40.0, &[]), "M0 20L10 0L90 0L100 20L90 40L10 40Z");
        // octagon: the corners are cut by ss * 29289 / 100000.
        assert_eq!(
            d("octagon", 100.0, 100.0, &[]),
            "M0 29.289L29.289 0L70.711 0L100 29.289L100 70.711L70.711 100L29.289 100L0 70.711Z"
        );
        assert_eq!(d("octagon", 100.0, 100.0, &[("adj", 90000)]), d("octagon", 100.0, 100.0, &[("adj", 50000)]));
        assert_eq!(d("chevron", 100.0, 40.0, &[]), "M0 0L80 0L100 20L80 40L0 40L20 20Z");
        assert_eq!(d("chevron", 100.0, 40.0, &[("adj", 25000)]), "M0 0L90 0L100 20L90 40L0 40L10 20Z");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__a_regular_pentagon_touches_the_top_the_sides_and_the_bottom() {
        let path = geometry_path("pentagon", 100.0, 100.0, &[]).unwrap();
        let points: Vec<(f64, f64)> = path
            .iter()
            .filter_map(|s| match s {
                Seg::Move(x, y) | Seg::Line(x, y) => Some((*x, *y)),
                _ => None,
            })
            .collect();
        assert_eq!(points.len(), 5);
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        assert!(near(points[0], (50.0, 0.0)), "{points:?}");
        assert!(near(points[1], (100.0, 38.197)), "{points:?}");
        assert!(near(points[2], (80.902, 100.0)), "{points:?}");
        assert!(near(points[3], (19.098, 100.0)), "{points:?}");
        assert!(near(points[4], (0.0, 38.197)), "{points:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__block_arrows_take_shaft_and_head_from_their_adjusts() {
        // adj1 is the shaft's share of the thickness, adj2 the head's length in shorter sides.
        assert_eq!(d("rightArrow", 100.0, 40.0, &[]), "M0 10L80 10L80 0L100 20L80 40L80 30L0 30Z");
        assert_eq!(
            d("rightArrow", 100.0, 40.0, &[("adj1", 100000), ("adj2", 100000)]),
            "M0 0L60 0L60 0L100 20L60 40L60 40L0 40Z"
        );
        assert_eq!(d("leftArrow", 100.0, 40.0, &[]), "M0 20L20 0L20 10L100 10L100 30L20 30L20 40Z");
        assert_eq!(d("upArrow", 40.0, 100.0, &[]), "M0 20L20 0L40 20L30 20L30 100L10 100L10 20Z");
        assert_eq!(d("downArrow", 40.0, 100.0, &[]), "M10 0L30 0L30 80L40 80L20 100L0 80L10 80Z");
        // The head is held to the length of the shape.
        assert_eq!(
            d("rightArrow", 100.0, 40.0, &[("adj2", 9_000_000)]),
            "M0 10L0 10L0 0L100 20L0 40L0 30L0 30Z"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__callouts_put_the_tail_on_the_side_the_point_lies_beyond() {
        // The default point is below and to the left: the tail leaves the bottom, in its left half.
        assert_eq!(d("wedgeRectCallout", 120.0, 60.0, &[]), "M0 0L120 0L120 60L50 60L35 67.5L20 60L0 60Z");
        // Far to the right of the centre: the tail leaves the right side, in its upper half.
        assert_eq!(
            d("wedgeRectCallout", 120.0, 60.0, &[("adj1", 100000), ("adj2", 0)]),
            "M0 0L120 0L120 10L180 30L120 25L120 60L0 60Z"
        );
        // Above and to the right: the top, in its right half.
        assert_eq!(
            d("wedgeRectCallout", 120.0, 60.0, &[("adj1", 20000), ("adj2", -100000)]),
            "M0 0L70 0L84 -30L100 0L120 0L120 60L0 60Z"
        );
        // To the left: the left side, in its lower half (the path runs up it).
        assert_eq!(
            d("wedgeRectCallout", 120.0, 60.0, &[("adj1", -100000), ("adj2", 10000)]),
            "M0 0L120 0L120 60L0 60L0 50L-60 36L0 35Z"
        );
        // The rounded one has corners of adj3 of the shorter side and the same tail.
        let round = d("wedgeRoundRectCallout", 120.0, 60.0, &[]);
        assert!(round.starts_with("M10 0L110 0C"), "{round}");
        assert!(round.contains("L50 60L35 67.5L20 60L10 60C"), "{round}");
        assert!(d("wedgeRoundRectCallout", 120.0, 60.0, &[("adj3", 0)]).starts_with("M0 0L120 0L120 60"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__flowchart_shapes_and_round_rectangle_adjust() {
        assert_eq!(d("roundRect", 40.0, 20.0, &[("adj", 50000)]).get(..11), Some("M10 0L30 0C"));
        assert!(d("roundRect", 40.0, 20.0, &[("adj", 0)]).starts_with("M0 0L40 0C40 0 40 0 40 0L"));
        let stadium = d("flowChartTerminator", 100.0, 40.0, &[]);
        assert!(stadium.starts_with("M16.088 0L83.912 0C"), "{stadium}");
        assert!(stadium.contains(" 100 20C") && stadium.contains(" 0 20C"), "{stadium}");
        let document = d("flowChartDocument", 100.0, 100.0, &[]);
        assert!(document.starts_with("M0 0L100 0L100 80.194C50 80.194 50 110.75 0 93.389Z"), "{document}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__every_listed_preset_has_a_path_and_nothing_else_does() {
        for prst in PRESETS {
            assert!(geometry_path(prst, 50.0, 30.0, &[]).is_some(), "{prst}");
            assert!(drawn_geometry(prst));
        }
        assert!(geometry_path("star5", 50.0, 30.0, &[]).is_none());
    }

    fn line_shape(head: Option<&str>, tail: Option<&str>, width: f64) -> DrawnShape {
        let arrow = |kind: &str| ShapeArrow { kind: kind.into(), width: "med".into(), length: "med".into() };
        let mut shape = sample();
        shape.geometry = "line".into();
        shape.text = None;
        shape.fill = None;
        shape.line = Some(ShapeStroke {
            width,
            colour: "#FF0000".into(),
            dash: "solid".into(),
            head: head.map(arrow),
            tail: tail.map(arrow),
        });
        shape
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__a_triangle_arrowhead_sits_on_the_end_and_shortens_the_line() {
        // A 2 px line: a medium head is 3 line widths long and wide.
        let markup = shape_markup(&line_shape(None, Some("triangle"), 2.0), 100.0, 0.0, 1.0).unwrap();
        assert!(markup.contains("<path d=\"M0 0L94 0\" fill=\"none\" stroke=\"#FF0000\" stroke-width=\"2\" shape-rendering=\"crispEdges\"/>"), "{markup}");
        assert!(markup.contains("<path d=\"M100 0L94 3L94 -3Z\" fill=\"#FF0000\" stroke=\"none\"/>"), "{markup}");
        // At the start the head points back along the line.
        let markup = shape_markup(&line_shape(Some("triangle"), None, 2.0), 100.0, 0.0, 1.0).unwrap();
        assert!(markup.contains("d=\"M0 0L6 -3L6 3Z\""), "{markup}");
        assert!(markup.contains("d=\"M6 0L100 0\""), "{markup}");
        // A line flipped horizontally runs right to left: its end is at the left.
        let mut flipped = line_shape(None, Some("triangle"), 2.0);
        flipped.flip_horizontal = true;
        let markup = shape_markup(&flipped, 100.0, 0.0, 1.0).unwrap();
        assert!(markup.contains("d=\"M0 0L6 -3L6 3Z\""), "{markup}");
        assert!(markup.contains("d=\"M100 0L6 0\""), "{markup}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__arrowhead_types_and_sizes() {
        let mut shape = line_shape(None, Some("arrow"), 2.0);
        let markup = shape_markup(&shape, 100.0, 0.0, 1.0).unwrap();
        // An open arrow is two strokes and leaves the line whole.
        assert!(markup.contains("d=\"M94 3L100 0L94 -3\" fill=\"none\" stroke=\"#FF0000\" stroke-width=\"2\""), "{markup}");
        assert!(markup.contains("d=\"M0 0L100 0\""), "{markup}");
        shape.line.as_mut().unwrap().tail = Some(ShapeArrow { kind: "oval".into(), width: "lg".into(), length: "sm".into() });
        let markup = shape_markup(&shape, 100.0, 0.0, 1.0).unwrap();
        // Small is 2 widths, large 5: 4 long and 10 wide, centred on the end.
        assert!(markup.contains("<ellipse cx=\"100\" cy=\"0\" rx=\"2\" ry=\"5\" transform=\"rotate(0 100 0)\""), "{markup}");
        shape.line.as_mut().unwrap().tail = Some(ShapeArrow { kind: "diamond".into(), width: "med".into(), length: "med".into() });
        let markup = shape_markup(&shape, 100.0, 0.0, 1.0).unwrap();
        assert!(markup.contains("d=\"M103 0L100 3L97 0L100 -3Z\""), "{markup}");
        shape.line.as_mut().unwrap().tail = Some(ShapeArrow { kind: "stealth".into(), width: "med".into(), length: "med".into() });
        let markup = shape_markup(&shape, 100.0, 0.0, 1.0).unwrap();
        assert!(markup.contains("d=\"M100 0L94 3L95.5 0L94 -3Z\""), "{markup}");
        assert!(markup.contains("d=\"M0 0L95.5 0\""), "{markup}");
        // A hairline sizes its heads as a 2 px line; zoom scales the line and so the heads.
        let thin = shape_markup(&line_shape(None, Some("triangle"), 0.5), 100.0, 0.0, 1.0).unwrap();
        assert!(thin.contains("d=\"M100 0L94 3L94 -3Z\""), "{thin}");
        let zoomed = shape_markup(&line_shape(None, Some("triangle"), 2.0), 200.0, 0.0, 2.0).unwrap();
        assert!(zoomed.contains("d=\"M200 0L188 6L188 -6Z\""), "{zoomed}");
    }

    fn gradient(angle: f64, scaled: bool) -> ShapeGradient {
        ShapeGradient {
            stops: vec![(0.0, "#FF0000".into()), (0.5, "#00FF00".into()), (1.0, "#0000FF".into())],
            angle,
            scaled,
            path: None,
            focus: [0.5, 0.5],
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__linear_gradients_run_at_their_angle_across_the_box() {
        let g = |angle, scaled, w, h, fh, fv| gradient_defs(&gradient(angle, scaled), "g", w, h, fh, fv);
        // Unscaled, in pixels: 90 degrees runs top to bottom through the centre.
        let down = g(90.0, false, 100.0, 50.0, false, false);
        assert!(down.contains("gradientUnits=\"userSpaceOnUse\" x1=\"50\" y1=\"0\" x2=\"50\" y2=\"50\""), "{down}");
        assert!(down.contains("<stop offset=\"0\" stop-color=\"#FF0000\"/><stop offset=\"0.5\" stop-color=\"#00FF00\"/><stop offset=\"1\" stop-color=\"#0000FF\"/>"), "{down}");
        let across = g(0.0, false, 100.0, 50.0, false, false);
        assert!(across.contains("x1=\"0\" y1=\"25\" x2=\"100\" y2=\"25\""), "{across}");
        // 45 degrees unscaled on a 100 by 50 box reaches the corners it projects: half = (100+50)*0.7071/2 = 53.03, 37.5 along each axis from (50, 25).
        let slant = g(45.0, false, 100.0, 50.0, false, false);
        assert!(slant.contains("x1=\"12.5\" y1=\"-12.5\" x2=\"87.5\" y2=\"62.5\""), "{slant}");
        // Scaled: the unit square's own diagonal, whatever the box.
        let scaled = g(45.0, true, 100.0, 50.0, false, false);
        assert!(scaled.contains("<linearGradient id=\"g\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">"), "{scaled}");
        // A shape flipped horizontally flips its gradient: 0 degrees runs right to left.
        let flipped = g(0.0, true, 100.0, 50.0, true, false);
        assert!(flipped.contains("x1=\"1\" y1=\"0.5\" x2=\"0\" y2=\"0.5\""), "{flipped}");
        let up = g(90.0, true, 100.0, 50.0, false, true);
        assert!(up.contains("x1=\"0.5\" y1=\"1\" x2=\"0.5\" y2=\"0\""), "{up}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__path_gradients_spread_from_their_focus_and_fill_the_shape() {
        let mut g = gradient(0.0, false);
        g.path = Some("circle".into());
        let centred = gradient_defs(&g, "g", 100.0, 50.0, false, false);
        assert!(centred.contains("<radialGradient id=\"g\" cx=\"0.5\" cy=\"0.5\" fx=\"0.5\" fy=\"0.5\" r=\"0.707\">"), "{centred}");
        g.focus = [0.0, 0.0];
        let corner = gradient_defs(&g, "g", 100.0, 50.0, true, false);
        assert!(corner.contains("cx=\"1\" cy=\"0\"") && corner.contains("r=\"1.414\""), "{corner}");
        // The shape is filled by its gradient.
        let mut shape = sample();
        shape.gradient = Some(gradient(90.0, false));
        shape.text = None;
        let markup = shape_markup(&shape, 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("<defs><linearGradient id=\"s\""), "{markup}");
        assert!(markup.contains("fill=\"url(#s)") && !markup.contains("fill=\"#FF8000\""), "{markup}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__rotation_is_the_callers_and_a_vertical_flip_turns_text() {
        let mut shape = sample();
        shape.rotation = 30.0;
        // The caller turns the object's own box; a group turns its children's.
        assert!(shape_markup(&shape, 80.0, 40.0, 1.0).unwrap().starts_with("<svg"));
        let mut flipped = sample();
        flipped.flip_vertical = true;
        let markup = shape_markup(&flipped, 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("overflow:visible;transform:rotate(180deg);\""), "{markup}");
        assert!(!shape_markup(&sample(), 80.0, 40.0, 1.0).unwrap().contains("rotate(180deg)"));
        // A horizontal flip mirrors the path and leaves the text as it is.
        let mut mirrored = sample();
        mirrored.flip_horizontal = true;
        assert!(!shape_markup(&mirrored, 80.0, 40.0, 1.0).unwrap().contains("rotate"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__pattern_cells_cover_their_share_and_mirror_their_diagonals() {
        let ones = |rows: [u8; 8]| rows.iter().map(|r| r.count_ones()).sum::<u32>();
        assert_eq!(ones(pattern_cells("pct50")), 32);
        assert_eq!(ones(pattern_cells("pct25")), 16);
        assert_eq!(ones(pattern_cells("pct90")), 58);
        assert_eq!(pattern_cells("upDiag"), [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80]);
        assert_eq!(pattern_cells("noSuchPattern"), pattern_cells("pct50"));
        let mut shape = sample();
        shape.fill = None;
        shape.pattern = Some(ShapePattern { preset: "ltHorz".into(), foreground: "#4472C4".into(), background: "#FFFFFF".into() });
        let markup = shape_markup(&shape, 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("<rect width=\"8\" height=\"8\" fill=\"#FFFFFF\"/><path d=\"M0 0h8v1h-8zM0 4h8v1h-8z\" fill=\"#4472C4\"/>"), "{markup}");
        assert!(markup.contains("fill=\"url(#"), "{markup}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__a_group_draws_its_children_in_boxes_of_its_own() {
        let mut left = sample();
        left.text = None;
        let mut right = sample();
        right.text = None;
        right.rotation = 90.0;
        let group = DrawnShape {
            kind: "group".into(),
            geometry: String::new(),
            fill: None,
            line: None,
            text: None,
            children: vec![
                DrawnChild { rel: [0.0, 0.0, 0.5, 1.0], shape: left, runs: Some(4) },
                DrawnChild { rel: [0.5, 0.25, 0.5, 0.5], shape: right, runs: None },
            ],
            ..sample()
        };
        let markup = shape_markup(&group, 200.0, 100.0, 1.0).unwrap();
        assert!(!markup.starts_with("<svg"), "{markup}");
        assert!(markup.contains("<div data-runs=\"4\" style=\"position:absolute;left:0px;top:0px;width:100px;height:100px;\"><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\""), "{markup}");
        assert!(markup.contains("<div style=\"position:absolute;left:100px;top:25px;width:100px;height:50px;transform:rotate(90deg);\"><svg"), "{markup}");
        assert_eq!(markup.matches("<path ").count(), 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_3__a_crop_scales_and_shifts_the_image_so_the_kept_part_fills_the_box() {
        // Nothing cropped: the image is the box.
        assert_eq!(crop_style([0.0; 4]), "position:absolute;max-width:none;max-height:none;width:100%;height:100%;left:0%;top:0%");
        // 25% off each side: twice as wide, shifted left by the cropped quarter of the doubled width (50% of the box).
        let both = crop_style([0.25, 0.0, 0.25, 0.0]);
        assert!(both.contains("width:200%;height:100%;left:-50%;top:0%"), "{both}");
        // Left 25%, top 10%, right 25%, bottom 40%: kept 0.5 by 0.5.
        let mixed = crop_style([0.25, 0.1, 0.25, 0.4]);
        assert!(mixed.contains("width:200%;height:200%;left:-50%;top:-20%"), "{mixed}");
        // A negative crop extends the image past its picture: it shrinks inside the box.
        let wide = crop_style([-0.5, 0.0, 0.0, 0.0]);
        assert!(wide.contains("width:66.667%;height:100%;left:33.333%"), "{wide}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_3__a_picture_draws_its_placeholder_and_its_outline() {
        let mut picture = sample();
        picture.kind = "picture".into();
        picture.text = None;
        picture.fill = None;
        picture.picture = Some(DrawnPicture { crop: [0.0; 4], placeholder: None, description: None });
        let with_image = shape_markup(&picture, 80.0, 40.0, 1.0).unwrap();
        assert!(!with_image.contains("dashed"), "{with_image}");
        assert!(with_image.contains("stroke=\"#ED7D31\""), "{with_image}");
        picture.picture.as_mut().unwrap().placeholder = Some("EMF picture 96 × 48 <x>".into());
        let placeholder = shape_markup(&picture, 80.0, 40.0, 2.0).unwrap();
        assert!(placeholder.contains("1px dashed"), "{placeholder}");
        assert!(placeholder.contains(">EMF picture 96 × 48 &lt;x&gt;</div>"), "{placeholder}");
        assert!(placeholder.contains("font-size:29.333px"), "{placeholder}");
        // No outline: just the placeholder.
        picture.line = None;
        assert!(!shape_markup(&picture, 80.0, 40.0, 1.0).unwrap().contains("<svg"));
    }

    fn adjust(list: &[(&str, i64)]) -> Vec<(String, i64)> {
        list.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__bent_and_curved_connectors_follow_their_definitions() {
        // bentConnector3 at its default adjust turns at half the width.
        assert_eq!(
            geometry_path("bentConnector3", 100.0, 40.0, &[]).unwrap(),
            vec![Seg::Move(0.0, 0.0), Seg::Line(50.0, 0.0), Seg::Line(50.0, 40.0), Seg::Line(100.0, 40.0)]
        );
        assert_eq!(
            geometry_path("bentConnector3", 100.0, 40.0, &adjust(&[("adj1", 25000)])).unwrap()[1],
            Seg::Line(25.0, 0.0)
        );
        assert_eq!(
            geometry_path("bentConnector2", 100.0, 40.0, &[]).unwrap(),
            vec![Seg::Move(0.0, 0.0), Seg::Line(100.0, 0.0), Seg::Line(100.0, 40.0)]
        );
        let four = geometry_path("bentConnector4", 100.0, 40.0, &adjust(&[("adj1", 30000), ("adj2", 120000)])).unwrap();
        assert_eq!(four.len(), 5);
        assert_eq!((four[2], four[3]), (Seg::Line(30.0, 48.0), Seg::Line(100.0, 48.0)));
        let five = geometry_path("bentConnector5", 100.0, 40.0, &adjust(&[("adj1", 20000), ("adj2", 40000), ("adj3", 80000)])).unwrap();
        assert_eq!(five[2..5], [Seg::Line(20.0, 16.0), Seg::Line(80.0, 16.0), Seg::Line(80.0, 40.0)]);
        // Curved: starts at the corner, ends at the opposite one, three-segment and five-segment forms.
        for (prst, curves) in [("curvedConnector2", 1), ("curvedConnector3", 2), ("curvedConnector4", 3), ("curvedConnector5", 4)] {
            let path = geometry_path(prst, 100.0, 40.0, &[]).unwrap();
            assert_eq!(path.len(), curves + 1, "{prst}");
            assert_eq!(path[0], Seg::Move(0.0, 0.0));
            let Some(Seg::Cubic(_, _, end)) = path.last() else { panic!("{prst}") };
            assert_eq!(*end, (100.0, 40.0), "{prst}");
            assert!(open_geometry(prst) && drawn_geometry(prst));
        }
        // curvedConnector3 passes through the middle of its elbow at (adj1 of the width, half the height).
        let Seg::Cubic(_, _, mid) = geometry_path("curvedConnector3", 100.0, 40.0, &[]).unwrap()[1] else { panic!() };
        assert_eq!(mid, (50.0, 20.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__a_bent_connectors_arrowheads_follow_its_end_segments() {
        let mut shape = line_shape(Some("triangle"), Some("triangle"), 2.0);
        shape.geometry = "bentConnector2".into();
        let markup = shape_markup(&shape, 100.0, 40.0, 1.0).unwrap();
        // Two heads: the start's points left (the path leaves its start going right), the end's points down.
        assert_eq!(markup.matches("<path d=").count(), 3, "{markup}");
        assert_eq!(markup.matches("<path data-grip").count(), 1, "{markup}");
        // The body path was trimmed: it starts after the start head and stops above the end head.
        assert!(markup.contains("<path d=\"M"), "{markup}");
        let ends = path_ends(&geometry_path("bentConnector2", 100.0, 40.0, &[]).unwrap()).unwrap();
        assert_eq!(ends, ((0.0, 0.0), (-1.0, 0.0), (100.0, 40.0), (0.0, 1.0)));
        // Flipped horizontally, the start is at the right and leaves the path going right.
        let flipped = flip_segments(&geometry_path("bentConnector2", 100.0, 40.0, &[]).unwrap(), 100.0, 40.0, true, false);
        assert_eq!(path_ends(&flipped).unwrap(), ((100.0, 0.0), (1.0, 0.0), (0.0, 40.0), (0.0, 1.0)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__a_presets_text_rectangle_is_not_the_whole_frame() {
        assert_eq!(text_rect("rect", 100.0, 40.0, &[]), [0.0, 0.0, 100.0, 40.0]);
        // Ellipse: the inscribed square at cos 45 of each radius.
        let [l, t, r, b] = text_rect("ellipse", 100.0, 40.0, &[]);
        assert_eq!(text_rect("flowChartConnector", 100.0, 40.0, &[]), [l, t, r, b]);
        assert_eq!(text_rect("flowChartExtract", 120.0, 120.0, &[]), [30.0, 60.0, 90.0, 120.0]);
        assert_eq!(text_rect("flowChartAlternateProcess", 120.0, 60.0, &[]), [2.9289, 2.9289, 117.0711, 57.0711]);
        assert_eq!(text_rect("rtTriangle", 120.0, 120.0, &[]), [10.0, 70.0, 70.0, 110.0]);
        assert!((l - 14.644).abs() < 0.001 && (t - 5.858).abs() < 0.001 && (r - 85.355).abs() < 0.001 && (b - 34.142).abs() < 0.001);
        assert_eq!(text_rect("diamond", 100.0, 40.0, &[]), [25.0, 10.0, 75.0, 30.0]);
        // Triangle: the lower half between the points a quarter and three quarters across (apex at the middle).
        assert_eq!(text_rect("triangle", 100.0, 40.0, &[]), [25.0, 20.0, 75.0, 40.0]);
        // roundRect at 50000: the corner radius is half the short side, and the text keeps 29.289% of it away.
        let [l, t, ..] = text_rect("roundRect", 100.0, 40.0, &adjust(&[("adj", 50000)]));
        assert!((l - 5.858).abs() < 0.001 && (t - 5.858).abs() < 0.001);
        assert_eq!(text_rect("flowChartDocument", 100.0, 40.0, &[])[3], 40.0 * 17322.0 / 21600.0);
        // The text of a diamond sits in its rectangle: the markup places the text box there.
        let mut shape = sample();
        shape.geometry = "diamond".into();
        let markup = shape_markup(&shape, 100.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("class=\"dna-shape-text\" style=\"position:absolute;left:25px;top:11px;width:50px;height:20px;"), "{markup}");
        // A preset not worked out keeps the whole frame.
        assert_eq!(text_rect("hexagon", 100.0, 40.0, &[]), [0.0, 0.0, 100.0, 40.0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__an_outer_shadow_is_a_second_pass_under_the_shape() {
        let mut shape = sample();
        shape.shadow = Some(ShapeShadow {
            dx: 3.0,
            dy: 4.0,
            blur: 6.0,
            scale: [0.9, 0.9],
            align: "t".into(),
            rotate: false,
            colour: "rgba(0,0,0,0.4)".into(),
        });
        let markup = shape_markup(&shape, 100.0, 40.0, 2.0).unwrap();
        let (shadow_at, shape_at) = (markup.find("rgba(0,0,0,0.4)").unwrap(), markup.find("fill=\"#FF8000\"").unwrap());
        assert!(shadow_at < shape_at, "the shadow is drawn first: {markup}");
        // Offset and blur scale with the zoom; the scale is about the top-centre point (50, 0).
        assert!(markup.contains("<feGaussianBlur stdDeviation=\"6\"/>"), "{markup}");
        assert!(markup.contains("transform=\"translate(6 8) translate(50 0) scale(0.9 0.9) translate(-50 0)\""), "{markup}");
        // The shadow keeps the outline's width and dashes in its colour.
        assert!(markup.contains("stroke=\"rgba(0,0,0,0.4)\" stroke-width=\"4\" stroke-dasharray="), "{markup}");
        // A shape without a shadow has no second pass; one without fill or outline has none either.
        shape.shadow = None;
        assert!(!shape_markup(&shape, 100.0, 40.0, 1.0).unwrap().contains("feGaussianBlur"));
        let mut bare = sample();
        bare.fill = None;
        bare.line = None;
        bare.shadow = Some(ShapeShadow { dx: 1.0, dy: 1.0, blur: 0.0, scale: [1.0, 1.0], align: "b".into(), rotate: true, colour: "#000000".into() });
        assert_eq!(shape_markup(&bare, 100.0, 40.0, 1.0).unwrap().matches("<path ").count(), 1);
        // Not rotating with the shape: the offset is turned back by the shape's own turn.
        let mut turned = sample();
        turned.rotation = 90.0;
        turned.shadow = Some(ShapeShadow { dx: 10.0, dy: 0.0, blur: 0.0, scale: [1.0, 1.0], align: "b".into(), rotate: false, colour: "#000000".into() });
        let markup = shape_markup(&turned, 100.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("translate(0 -10)"), "{markup}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__pictures_in_groups_are_drawn_in_the_boxes_of_their_ancestors() {
        let picture = |id: u32, flip: bool| DrawnShape {
            kind: "picture".into(),
            id,
            flip_horizontal: flip,
            fill: None,
            line: None,
            text: None,
            picture: Some(DrawnPicture { crop: [0.1, 0.0, 0.0, 0.0], placeholder: None, description: None }),
            ..sample()
        };
        let mut placeholder = picture(9, false);
        placeholder.picture.as_mut().unwrap().placeholder = Some("EMF picture".into());
        let inner = DrawnShape {
            kind: "group".into(),
            fill: None,
            line: None,
            text: None,
            rotation: 20.0,
            children: vec![DrawnChild { rel: [0.5, 0.0, 0.5, 1.0], shape: picture(7, true), runs: None }],
            ..sample()
        };
        let outer = DrawnShape {
            kind: "group".into(),
            fill: None,
            line: None,
            text: None,
            children: vec![
                DrawnChild { rel: [0.0, 0.0, 0.5, 0.5], shape: picture(5, false), runs: None },
                DrawnChild { rel: [0.5, 0.5, 0.5, 0.5], shape: inner, runs: None },
                DrawnChild { rel: [0.0, 0.5, 0.5, 0.5], shape: placeholder, runs: None },
            ],
            ..sample()
        };
        let image = |id: u32| Some(format!("data:image/png;base64,{id}"));
        let markup = super::shape_markup(&outer, 200.0, 100.0, 1.0, "s", &image).unwrap();
        // The one with a placeholder stays a label; the other two are drawn, in the file's order.
        let at = |text: &str| markup.find(text).unwrap_or_else(|| panic!("{text}: {markup}"));
        assert!(at("base64,5") < at("base64,7") && at("base64,7") < at(">EMF picture<"), "{markup}");
        assert!(!markup.contains("base64,9"), "{markup}");
        // The nested one sits, flipped and cropped, in its group's box (turned 20 degrees) inside the outer group's.
        assert!(markup.contains("left:100px;top:50px;width:100px;height:50px;transform:rotate(20deg);\"><div style=\"position:absolute;left:50px;top:0px;width:50px;height:50px;\">"), "{markup}");
        assert!(markup.contains("overflow:hidden;transform:scale(-1,1);\"><img src=\"data:image/png;base64,7\""), "{markup}");
        assert!(markup.contains("left:-11.111%"), "{markup}");
        assert_eq!(flip_style([true, false]), "transform:scale(-1,1);");
        assert_eq!(flip_style([true, true]), "transform:scale(-1,-1);");
        assert_eq!(flip_style([false, false]), "");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_2__pct20_and_diagCross_cells_are_excels() {
        // Excel's pct20: two dots in each 4 by 4 (12.5%), at (1, 1) and (3, 3).
        let pct20 = pattern_cells("pct20");
        assert_eq!(pct20.iter().map(|r| r.count_ones()).sum::<u32>(), 8);
        assert_eq!((pct20[1], pct20[3]), (0b0100_0100, 0b0001_0001));
        // diagCross: 25% full, 37.5% half-tone, no cell both.
        let (full, half) = (pattern_cells("diagCross"), pattern_half_cells("diagCross"));
        assert_eq!((full.iter().map(|r| r.count_ones()).sum::<u32>(), half.iter().map(|r| r.count_ones()).sum::<u32>()), (16, 24));
        assert!(full.iter().zip(&half).all(|(f, h)| f & h == 0));
        let defs = pattern_defs(&ShapePattern { preset: "diagCross".into(), foreground: "#7030A0".into(), background: "#FFFFFF".into() }, "s");
        assert!(defs.contains("fill=\"#7030A0\" fill-opacity=\"0.5\""), "{defs}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_2__a_rectangles_thin_outline_is_whole_pixels() {
        let mut shape = sample();
        shape.text = None;
        shape.line = Some(ShapeStroke { width: 1.33, colour: "#AE5A21".into(), dash: "solid".into(), head: None, tail: None });
        let markup = shape_markup(&shape, 80.0, 40.0, 1.0).unwrap();
        // 1 pt (1.33 px) is one pixel, the first inside the left edge and the first past the right one.
        assert!(markup.contains("<rect data-outline=\"crisp\" x=\"0.5\" y=\"0.5\" width=\"80\" height=\"40\" fill=\"none\" stroke=\"#AE5A21\" stroke-width=\"1\" shape-rendering=\"crispEdges\"/>"), "{markup}");
        // 1.5 pt is two pixels; a dashed or turned rectangle keeps its stroke on the edge.
        shape.line.as_mut().unwrap().width = 2.0;
        assert!(shape_markup(&shape, 80.0, 40.0, 1.0).unwrap().contains("x=\"0\" y=\"0\" width=\"80\" height=\"40\""));
        shape.rotation = 30.0;
        assert!(!shape_markup(&shape, 80.0, 40.0, 1.0).unwrap().contains("data-outline"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_a5pyx__clipped_text_leaves_out_lines_that_do_not_fit() {
        let mut shape = sample();
        let text = shape.text.as_mut().unwrap();
        text.clip = true;
        text.inset = [9.6, 4.8, 9.6, 4.8];
        let markup = shape_markup(&shape, 80.0, 40.0, 1.0).unwrap();
        assert!(markup.contains("overflow:clip;\"><div style=\"flex:none;max-height:30.4px;column-count:1;column-fill:auto;column-gap:10.6px\"><p"), "{markup}");
        assert!(markup.ends_with("</p></div></div>"), "{markup}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_a5pyx__a_level_line_has_an_svg_to_be_drawn_in() {
        let mut shape = sample();
        shape.geometry = "straightConnector1".into();
        shape.text = None;
        let markup = shape_markup(&shape, 80.0, 0.0, 1.0).unwrap();
        assert!(markup.contains("width=\"80\" height=\"1\""), "{markup}");
    }
}

