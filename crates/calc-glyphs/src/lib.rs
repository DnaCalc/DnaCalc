//! Characters for a painter that draws text as Excel does on a screen.
//!
//! Excel sets every character on a whole pixel, each as wide as its own whole-pixel width, without ligatures and
//! without kerning, and smooths it in seven steps for each of red, green and blue. So a sheet's text needs each
//! character once for a face, a height and a style. On Windows the system draws them ([`Set`] says what for); elsewhere
//! `outline` does, from the font file. [`Set::write`] and [`Set::read`] carry them to a page.
//!
//! Measured in Excel's pictures at 100% (bead dc-bh2hz): Windows' own characters give all 37 texts compared exactly.

mod blend;
#[cfg(feature = "outlines")]
pub mod outline;
mod set;

pub use blend::Blend;
pub use set::{Glyph, Line, Set, Wanted, draws_alone};
