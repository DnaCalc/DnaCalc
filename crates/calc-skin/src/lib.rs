//! Portable data, ports and transport for DNA Calc views and their hosts.

pub mod clipboard;
pub mod editor;
pub mod parts;
pub mod query;
pub mod site;
pub mod tiles;

mod addins;
mod calculation;
mod cell_format;
mod chat;
mod conditional;
mod contract;
mod control_face;
mod customization;
mod declarations;
pub mod nodes;
mod typeface;
mod drawn_shape;
mod filter;
mod find;
mod formula;
mod formula_tools;
mod functions;
mod instruments;
mod macros;
pub mod microscope;
mod objects;
mod page_setup;
mod pivot;
mod protection;
mod special_cells;
mod validation_rule;
mod workbook_properties;
mod snapshot;
mod surface;
mod wire;
mod workbook;

/// How names are compared: defined names, and the names of worksheets and tables.
pub mod names {
    pub use calc_value::{defined_names_equal, fold_defined_name, workbook_names_equal};
}
pub use calc_session_types::{address, grid, metrics, print};
pub use calc_session_types::*;
pub use calc_syntax::{AnchorId, DocId, InvalidId, NoteId};
pub use addins::*;
pub use calculation::*;
pub use cell_format::*;
pub use chat::*;
pub use conditional::*;
pub use contract::*;
pub use control_face::*;
pub use customization::*;
pub use declarations::*;
pub use drawn_shape::*;
pub use typeface::CellFace;
pub use filter::*;
pub use find::*;
pub use formula::*;
pub use formula_tools::*;
pub use functions::*;
pub use instruments::*;
pub use macros::*;
pub use objects::*;
pub use page_setup::*;
pub use pivot::*;
pub use protection::*;
pub use special_cells::*;
pub use snapshot::*;
pub use surface::*;
pub use validation_rule::*;
pub use workbook_properties::*;
pub use wire::*;
pub use workbook::*;

/// Whether a person's draft is on its way to a formula: Excel also makes one of `+A1` and `-A1`, and points at
/// cells after the sign.
pub fn drafts_formula(text: &str) -> bool {
    text.trim_start().starts_with(['=', '+', '-'])
}
