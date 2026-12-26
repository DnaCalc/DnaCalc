//! A worksheet page as a drawing list, and the painters that put it on paper.
//!
//! [`page`] takes the printed sheet as `calc-skin` gives it and decides everything: where each line stands, which text
//! is cut, which border wins, what a number that does not fit becomes. The answer is a [`DrawingList`]: plain data in
//! whole device pixels, in the order it is painted. [`picture::draw`] and [`pdf::write`] only paint it. They share no
//! interface, so another painter is one more function over the same list.
//!
//! The worksheet on the screen is still drawn by `dna-grid`, through the browser. Some of its rules are written here a
//! second time, without HTML, until the grid draws from this list as well (docs/design/front-end/RETARGETING.md).

mod borders;
mod fit;
mod fonts;
mod list;
mod marks;
mod objects;
mod page;
pub mod pdf;
pub mod picture;
mod sheet;
mod text;

pub use fonts::Fonts;
pub use list::{Color, DrawingList, Face, Glyph, Item, Matrix, Rect, Text};
pub use page::{Clock, PRINTER_DPI, Paper, START, page};
