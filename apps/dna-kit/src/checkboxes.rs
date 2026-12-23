//! Checkboxes in cells, as far as the keys need to know of them: Space in a cell with a checkbox ticks it, and starts an
//! entry in any other.

use calc_skin::grid::Key;
use leptos::prelude::*;
use std::rc::Rc;

use crate::Session;

/// The command that ticks or clears the checkboxes of the selection, or the one in the cell its arguments name.
pub const TOGGLE: &str = "grid.toggle-checkboxes";

type Look = Rc<dyn Fn(Key) -> Option<bool>>;

/// How the worksheet on the screen finds a cell's checkbox.
#[derive(Clone, Copy)]
pub struct Checkboxes(StoredValue<Option<Look>, LocalStorage>);

impl Default for Checkboxes {
    fn default() -> Self {
        Self(StoredValue::new_local(None))
    }
}

impl Checkboxes {
    /// The worksheet that has just been drawn answers from now on.
    pub fn drawn(self, look: impl Fn(Key) -> Option<bool> + 'static) {
        self.0.set_value(Some(Rc::new(look)));
    }
}

/// Whether the checkbox of the cell at `at` is ticked; `None` for a cell that shows none.
pub fn ticked(session: Session, at: Key) -> Option<bool> {
    let look = session.mounted::<Checkboxes>().0.get_value()?;
    look(at)
}
