//! Neutral data types shared by workbook sessions (`calc-host`) and views (`calc-skin`).
//!
//! Grid addressing, print and metrics, targets and history entries live here so a session can
//! name them without depending on the view contract (HOSTING_API.md 3; dc-nm4hb). `calc-skin`
//! re-exports everything under its old paths.

pub mod address;
pub mod grid;
pub mod metrics;
pub mod print;

mod history;
mod source_address;
mod target;
mod style_parts;
mod text_split;

pub use calc_syntax::{AnchorId, DocId, InvalidId, NoteId};
pub use history::*;
pub use source_address::*;
pub use target::*;
pub use style_parts::*;
pub use text_split::*;
