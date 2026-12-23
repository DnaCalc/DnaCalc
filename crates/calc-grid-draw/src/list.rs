//! The drawing list: everything one page shows, in painting order.

use crate::marks::GradientShape;
use resvg::usvg;
use std::sync::Arc;

pub type Color = [u8; 3];

/// `[a b c d e f]`: a point (x, y) goes to (a·x + c·y + e, b·x + d·y + f).
pub type Matrix = [f32; 6];

/// In device pixels, from the page's upper left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub(crate) fn between(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self { x: x0 as f32, y: y0 as f32, w: (x1 - x0).max(0.) as f32, h: (y1 - y0).max(0.) as f32 }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    /// A box measured from `at`, on the page.
    pub fn moved(self, at: (f32, f32)) -> Self {
        Self { x: self.x + at.0, y: self.y + at.1, ..self }
    }

    pub fn is_empty(self) -> bool {
        self.w <= 0. || self.h <= 0.
    }

    pub fn meet(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Self { x, y, w: (self.right().min(other.right()) - x).max(0.), h: (self.bottom().min(other.bottom()) - y).max(0.) }
    }

    pub fn contains(self, other: Self) -> bool {
        other.x >= self.x && other.y >= self.y && other.right() <= self.right() && other.bottom() <= self.bottom()
    }
}

/// One page. A painter needs nothing else: the faces and the pictures are inside.
#[derive(Clone, Debug)]
pub struct DrawingList {
    /// The paper in device pixels.
    pub width: f32,
    pub height: f32,
    /// Device pixels in an inch.
    pub dpi: f32,
    pub faces: Vec<Arc<Face>>,
    pub items: Vec<Item>,
}

/// A font file and the face in it.
pub struct Face {
    pub data: Arc<Vec<u8>>,
    pub index: u32,
    pub units_per_em: f32,
}

impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Face({} bytes, {})", self.data.len(), self.index)
    }
}

#[derive(Clone, Debug)]
pub enum Item {
    Fill { rect: Rect, color: Color },
    /// Drawn and blank lengths in turn, along the longer way of a line: from left to right, or `down`.
    /// `phase` is how far into the lengths the line starts.
    Dashes { rect: Rect, down: bool, dashes: Vec<f32>, phase: f32, color: Color },
    /// A pattern of square dots, a `#` for each one of `ink`, that repeats from `origin`.
    Dots { rect: Rect, tile: &'static [&'static str], dot: f32, origin: (f32, f32), ink: Color, paper: Option<Color> },
    Blend { rect: Rect, shape: GradientShape, stops: Vec<(f32, Color)> },
    Text(Text),
    /// A chart, picture, shape, icon or sparkline. Its text is laid out already.
    Art { tree: Arc<usvg::Tree>, place: Matrix, clip: Rect, gray: bool },
}

/// Characters of one face, size and colour on one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// The place in [`DrawingList::faces`].
    pub face: usize,
    /// The height of an em.
    pub size: f32,
    pub color: Color,
    /// The start of the baseline.
    pub at: (f32, f32),
    pub text: String,
    pub glyphs: Vec<Glyph>,
    /// Underlines and strikes, from `at`.
    pub rules: Vec<Rect>,
    pub clip: Option<Rect>,
    /// Applied to `at` and all that is measured from it; the clip stays where it is.
    pub turn: Option<Matrix>,
}

impl Text {
    /// A box around the characters before they are turned, with room for the parts that stand out of their own widths.
    pub(crate) fn extent(&self) -> Rect {
        let from = self.glyphs.iter().map(|glyph| glyph.x).fold(0f32, f32::min);
        let to = self.glyphs.iter().map(|glyph| glyph.x + glyph.advance).fold(0f32, f32::max);
        let size = self.size;
        Rect { x: self.at.0 + from - size / 2., y: self.at.1 - 1.5 * size, w: to - from + size, h: 2.25 * size }
    }
}

/// The ends of the line a linear blend runs along, for `degrees` clockwise from left to right. The first and the last
/// colour reach the corners of `rect`.
pub(crate) fn blend_line(rect: Rect, degrees: f32) -> [f32; 4] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let half = (rect.w * cos.abs() + rect.h * sin.abs()) / 2.;
    let (x, y) = (rect.x + rect.w / 2., rect.y + rect.h / 2.);
    [x - cos * half, y - sin * half, x + cos * half, y + sin * half]
}

/// The middle and the radii of the ellipse a blend from a focus ends at: it goes through the farthest corner of `rect`.
pub(crate) fn blend_ellipse(rect: Rect, left: f32, top: f32) -> [f32; 4] {
    let far = |part: f32| part.max(1. - part) * std::f32::consts::SQRT_2;
    [rect.x + rect.w * left, rect.y + rect.h * top, rect.w * far(left), rect.h * far(top)]
}

/// The part of `clip` that a drawing reaches once `place` has put it on the page.
pub(crate) fn reach(tree: &usvg::Tree, place: Matrix, clip: Rect) -> Rect {
    let Some(bounds) = tree.root().abs_layer_bounding_box() else { return Rect::default() };
    let [a, b, c, d, e, f] = place;
    let corners = [(bounds.left(), bounds.top()), (bounds.right(), bounds.top()), (bounds.left(), bounds.bottom()), (bounds.right(), bounds.bottom())]
        .map(|(x, y)| (a * x + c * y + e, b * x + d * y + f));
    let least = |values: [f32; 4]| values.into_iter().fold(f32::INFINITY, f32::min);
    let most = |values: [f32; 4]| values.into_iter().fold(f32::NEG_INFINITY, f32::max);
    let (xs, ys) = (corners.map(|(x, _)| x), corners.map(|(_, y)| y));
    let (x, y) = (least(xs), least(ys));
    clip.meet(Rect { x, y, w: most(xs) - x, h: most(ys) - y })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub id: u32,
    /// From [`Text::at`], and how far the next one is.
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    /// The bytes of [`Text::text`] it stands for.
    pub from: usize,
    pub to: usize,
}
