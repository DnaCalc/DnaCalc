//! What one block of the worksheet looks like, as plain data in whole screen pixels. A painter needs nothing else.

pub(crate) use super::pictures::Drawing;

/// A face at one height in screen pixels.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Font {
    pub family: String,
    pub pixels: u16,
    pub bold: bool,
    pub italic: bool,
}

/// Left, top, right and bottom; the last two are not part of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds(pub i32, pub i32, pub i32, pub i32);

impl Bounds {
    pub fn within(self, other: Self) -> Option<Self> {
        let both = Self(self.0.max(other.0), self.1.max(other.1), self.2.min(other.2), self.3.min(other.3));
        (both.0 < both.2 && both.1 < both.3).then_some(both)
    }
}

/// A box in one colour. Without a colour the page under the picture shows through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fill {
    pub at: Bounds,
    pub colour: Option<[u8; 3]>,
}

/// Characters side by side, each as wide as itself. Nothing outside `clip` is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Text {
    /// Where the first character starts, and the baseline.
    pub x: i32,
    pub y: i32,
    pub clip: Bounds,
    pub colour: [u8; 3],
    pub font: Font,
    pub text: String,
}

/// A drawing in its place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Picture {
    pub at: Bounds,
    pub clip: Bounds,
    pub drawing: Drawing,
}

/// A block, in the order it is painted: the boxes, the pictures and the text over them, then the buttons over all.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct List {
    pub width: i32,
    pub height: i32,
    pub fills: Vec<Fill>,
    pub pictures: Vec<Picture>,
    pub texts: Vec<Text>,
    pub buttons: Vec<Fill>,
}
