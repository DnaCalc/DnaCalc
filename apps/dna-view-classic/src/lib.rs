//! Classic: the workbook as Excel shows it, on the shared worksheet grid.
//!
//! The view is one declaration. It places public blocks and names registered commands, and the kit draws it.
//! It holds no renderer, no element and no handler: `cargo xtask` refuses this crate anything else.

use dna_kit::{Composition, Contribution, Registry, StripContents, ViewLayout};

pub const ID: &str = "classic";

pub const COMPOSITION: Composition = Composition {
    id: ID,
    title: "Classic",
    profile: "excel-365-win-en-us",
    layout: ViewLayout {
        stage: &["grid", "chart-sheet", "print-preview"],
        strip: StripContents::Excel,
        contributions: &[
            Contribution { command: "classic.format-painter", label: "Format Painter" },
            Contribution { command: "classic.merge-center", label: "Merge & Center" },
            Contribution { command: "classic.merge-across", label: "Merge Across" },
            Contribution { command: "classic.merge-cells", label: "Merge Cells" },
            Contribution { command: "classic.unmerge-cells", label: "Unmerge Cells" },
            Contribution { command: "classic.set-print-area", label: "Set Print Area" },
            Contribution { command: "classic.add-print-area", label: "Add to Print Area" },
            Contribution { command: "classic.clear-print-area", label: "Clear Print Area" },
            Contribution { command: "classic.insert-page-break", label: "Insert Page Break" },
            Contribution { command: "classic.remove-page-break", label: "Remove Page Break" },
            Contribution { command: "classic.reset-page-breaks", label: "Reset All Page Breaks" },
            Contribution { command: "classic.print-titles", label: "Print Titles…" },
            Contribution { command: "classic.page-setup", label: "Page Setup…" },
            Contribution { command: "classic.print-preview", label: "Print…" },
            Contribution { command: "classic.print-selection", label: "Print Selection…" },
        ],
        ribbon_groups: &["home-font"],
    },
    key_tips: Some("classic.key-tips"),
    panel: Some("selection-pane"),
};

pub fn install(registry: &mut Registry) {
    registry.compose(COMPOSITION);
}
