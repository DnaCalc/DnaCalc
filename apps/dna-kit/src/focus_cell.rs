//! Focus Cell: the row and the column of the active cell stand out. The window keeps the choice.

use leptos::prelude::*;

#[derive(Clone, Copy, Default)]
pub struct FocusCell(pub RwSignal<bool>);
