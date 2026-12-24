//! DNA Calc's own forms on CalcForms, the forms library that is itself VBA.
//!
//! A [`Form`] says what a form shows now, as data. [`FormView`] draws it in the page and reports
//! what the person did as [`Event`]s. The controls and all their behaviour are CalcForms' VBA,
//! which runs here on a VM of its own ([`runtime`]); one compiled library serves every form. The
//! rules of a dialog stay with their owner.

mod form;
pub mod runtime;
mod view;

pub use form::{Arrow, Captions, Choose, Control, Event, FONT_SIZE, Face, Form, Kind, Look, MenuItem, MenuRow, Pick, Place, SheetTab, TreeRow, Value};
pub use runtime::{SCROLL_BAR, TREE_ROW, gallery_size, menu_row_top, menu_size, ready, text_size, warm, warm_soon};
pub use view::{FormView, Handle, Hole, KeyFilter};
