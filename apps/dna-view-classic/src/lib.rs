//! Classic: the workbook as Excel shows it, on the shared worksheet grid.
//!
//! The view is one declaration. It places public blocks and names registered commands, and the kit draws it.
//! It holds no renderer, no element and no handler: `cargo xtask` refuses this crate anything else.

use dna_kit::{Composition, Registry, StripContents, ViewLayout};

pub const ID: &str = "classic";

pub const COMPOSITION: Composition = Composition {
    id: ID,
    title: "Classic",
    profile: "excel-365-win-en-us",
    layout: ViewLayout {
        stage: &["grid", "chart-sheet", "print-preview"],
        strip: StripContents::Excel,
        contributions: &[],
        ribbon: true,
        own_entry: false,
    },
    key_tips: Some("classic.key-tips"),
    panel: Some("selection-pane"),
};

pub fn install(registry: &mut Registry) {
    registry.compose(COMPOSITION);
}
