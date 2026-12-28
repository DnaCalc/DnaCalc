//! DNA Calc's own forms on CalcForms, the forms library that is itself VBA.
//!
//! A [`Form`] says what a form shows now, as data. [`FormView`] draws it in the page and reports
//! what the person did as [`Event`]s. The controls and all their behaviour are CalcForms' VBA,
//! which runs here on a VM of its own ([`runtime`]); one compiled library serves every form. The
//! rules of a dialog stay with their owner.

mod cut;
mod form;
mod grow;
pub mod runtime;
#[cfg(feature = "page")]
mod view;
pub mod wire;

pub use cut::{cut_text, measure_as_windows};
pub use form::{Arrow, Captions, Choose, Control, Event, FONT_SIZE, Face, Form, Kind, Look, MenuItem, MenuRow, Pick, Place, SheetTab, TreeRow, Value};
pub use runtime::{SCROLL_BAR, TREE_ROW, Board, gallery_size, list_height, menu_row_top, menu_size, text_size, warm};
#[cfg(feature = "page")]
pub use runtime::{ready, warm_soon};
#[cfg(feature = "page")]
pub use view::{FormView, Handle, KeyFilter, LOOK_CHANGED, look_changed};
