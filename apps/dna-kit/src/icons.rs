//! The pictures a menu, a toolbar or a ribbon can name for a command, drawn for DNA Calc.
//!
//! Each is the inside of a 16 by 16 `<svg>` whose lines take the text color. `--dna-bar-color` is the color a
//! color button would apply.

/// The picture with this name, or `None`. A control whose icon is not known shows its label.
pub fn picture(name: &str) -> Option<&'static str> {
    PICTURES.iter().find(|(known, _)| *known == name).map(|(_, inside)| *inside)
}

pub const PICTURES: [(&str, &str); 101] = [
    ("new", r#"<path d="M3.5 1.5h6l3 3v10h-9z M9.5 1.5v3h3"/>"#),
    ("open", r#"<path d="M1.5 13.5v-10h4l1.5 1.5h5.5v2 M1.5 13.5l2.5-6.5h10.5l-2.5 6.5z"/>"#),
    ("save", r#"<path d="M1.5 1.5h11l2 2v11h-13z M4.5 1.5v4h6v-4 M4 14.5v-5h8v5"/>"#),
    ("print", r#"<path d="M4.5 5.5v-4h7v4 M4.5 11.5h-3v-6h13v6h-3 M4.5 9.5h7v5h-7z"/>"#),
    ("print-preview", r#"<path d="M8 14.5h-5.5v-13h6l3 3v2 M8.5 1.5v3h3"/><circle cx="10.5" cy="10" r="2.5"/><path d="M12.3 11.8l2.2 2.7"/>"#),
    ("spelling", r#"<path d="M1.5 8.5l2.5-7 2.5 7 M2.5 6h3 M8.5 1.5v7 M8.5 5c4-2 4 4.5 0 3 M5.5 12l2.5 2.5 6-6"/>"#),
    ("cut", r#"<circle cx="4" cy="12.5" r="2"/><circle cx="12" cy="12.5" r="2"/><path d="M5 10.8l6-9.3 M11 10.8l-6-9.3"/>"#),
    ("copy", r#"<path d="M5.5 4.5v-3h9v10h-3 M1.5 4.5h10v10h-10z"/>"#),
    ("paste", r#"<path d="M5 2.5h-2.5v12h4 M10 2.5h2.5v3 M5 1.5h5v2.5h-5z M7.5 6.5h7v8h-7z"/>"#),
    ("format-painter", r#"<path d="M3.5 1.5h9v4h-9z M12.5 3.5h2v4h-6.5v2.5 M6.5 10h3v4.5h-3z"/>"#),
    ("undo", r#"<path d="M5.5 2.5l-3.5 3.5 3.5 3.5 M2 6h7.5a4 4 0 0 1 0 8h-3"/>"#),
    ("redo", r#"<path d="M10.5 2.5l3.5 3.5-3.5 3.5 M14 6h-7.5a4 4 0 0 0 0 8h3"/>"#),
    ("hyperlink", r#"<path d="M7 9.5l2.5-3 M6.5 6l-1-.7a2.6 2.6 0 0 0-3.6 3.7l2 2a2.6 2.6 0 0 0 3.7 0l.9-1 M9.5 10l1 .7a2.6 2.6 0 0 0 3.6-3.7l-2-2a2.6 2.6 0 0 0-3.7 0l-.9 1"/>"#),
    ("auto-sum", r#"<path d="M12.5 4v-2.5h-9l5 6.5-5 6.5h9v-2.5"/>"#),
    ("sort-ascending", r#"<path d="M1.5 6.5l2-5 2 5 M2.2 5h2.6 M1.5 9.5h4l-4 5h4 M11 1.5v12.5 M8.5 11.5l2.5 3 2.5-3"/>"#),
    ("sort-descending", r#"<path d="M1.5 1.5h4l-4 5h4 M1.5 14.5l2-5 2 5 M2.2 13h2.6 M11 1.5v12.5 M8.5 11.5l2.5 3 2.5-3"/>"#),
    ("chart", r#"<path d="M1.5 1.5v13h13 M4 14v-5h2v5 M7.5 14v-9h2v9 M11 14v-7h2v7"/>"#),
    ("chart-hierarchy", r#"<path d="M1.5 1.5h13v13h-13z M8.5 1.5v13 M8.5 8h6 M11.5 8v6.5 M1.5 10.5h7"/>"#),
    ("chart-statistic", r#"<path d="M1.5 1.5v13h13 M3.5 14v-3h2.5v3 M6 11v-6h2.5v9 M8.5 8h2.5v6 M11 11h2.5v3"/>"#),
    ("chart-waterfall", r#"<path d="M1.5 1.5v13h13 M3.5 14v-5h2.5v5 M6 9h2.5v-3.5h-2.5z M8.5 5.5h2.5v-3h-2.5z M11 5h2.5v9h-2.5z"/>"#),
    ("map", r#"<circle cx="8" cy="8" r="6.5"/><path d="M1.5 8h13 M8 1.5c-4 4-4 9 0 13 M8 1.5c4 4 4 9 0 13"/>"#),
    ("symbol", r#"<path d="M3 13.5h3.5v-1.6a4.6 4.6 0 1 1 3 0v1.6H13"/>"#),
    ("text-to-columns", r#"<path d="M1.5 1.5h5v13h-5z M9.5 1.5h5v13h-5z M12 1.5v13 M3 5h2 M3 8h2 M3 11h2 M7 8h2"/>"#),
    ("subtotal", r#"<path d="M1.5 2h6 M1.5 5h6 M1.5 8h6 M1.5 13h6 M9.5 2h3v6h-3 M12.5 5h2 M9.5 10.5h5 M9.5 13h5"/>"#),
    ("remove-duplicates", r#"<path d="M1.5 1.5h6v13h-6z M1.5 5.8h6 M1.5 10.2h6 M10 6l4.5 4.5 M14.5 6l-4.5 4.5"/>"#),
    ("zoom", r#"<circle cx="6.5" cy="6.5" r="5"/><path d="M10.3 10.3l4.2 4.2"/>"#),
    ("zoom-100", r#"<path d="M9.5 1.5h-7v13h11v-9z M9.5 1.5v4h4 M4.5 9l1-1v4 M8 8v4 M11 8v4"/>"#),
    ("zoom-selection", r#"<circle cx="6.5" cy="6.5" r="5"/><path d="M10.3 10.3l4.2 4.2 M4 5h5v3h-5z"/>"#),
    ("chart-column", r#"<path d="M1.5 1.5v13h13"/><path stroke-width="2" d="M4.5 13v-5 M7 13v-8 M10.5 13v-3 M13 13v-9"/>"#),
    ("chart-column-stacked", r#"<path d="M1.5 1.5v13h13 M4 13v-7h3v7 M4 9.5h3 M9.5 13v-10h3v10 M9.5 8h3"/>"#),
    ("chart-column-percent", r#"<path d="M1.5 1.5v13h13 M4 13v-10h3v10 M4 9.5h3 M9.5 13v-10h3v10 M9.5 6h3"/>"#),
    ("chart-bar", r#"<path d="M1.5 1.5v13h13"/><path stroke-width="2" d="M3 3.5h9 M3 6h5 M3 9.5h11 M3 12h7"/>"#),
    ("chart-bar-stacked", r#"<path d="M1.5 1.5v13h13 M3 3h7v3h-7 M6.5 3v3 M3 8.5h10v3h-10 M8 8.5v3"/>"#),
    ("chart-bar-percent", r#"<path d="M1.5 1.5v13h13 M3 3h10v3h-10 M6.5 3v3 M3 8.5h10v3h-10 M9 8.5v3"/>"#),
    ("chart-line", r#"<path d="M1.5 1.5v13h13 M3.5 11l3-5 3 3 4-6"/>"#),
    ("chart-line-stacked", r#"<path d="M1.5 1.5v13h13 M3.5 12l3-3 3 1.5 4-3.5 M3.5 8l3-4 3 2 4-3.5"/>"#),
    ("chart-line-percent", r#"<path d="M1.5 1.5v13h13 M3.5 11l3-3 3 2 4-4 M3.5 3h10"/>"#),
    ("chart-area", r#"<path d="M1.5 1.5v13h13"/><path fill="currentColor" fill-opacity=".35" d="M3 13v-4l3.5-4 3.5 3 3.5-4.5v9.5z"/>"#),
    ("chart-area-stacked", r#"<path d="M1.5 1.5v13h13 M3 13v-7l3.5-3 3.5 2 3.5-3v11z M3 10l3.5-2 3.5 1.5 3.5-2.5"/>"#),
    ("chart-area-percent", r#"<path d="M1.5 1.5v13h13 M3 13v-10.5h10.5v10.5z M3 9l3.5-2 3.5 2 3.5-3"/>"#),
    ("chart-pie", r#"<path d="M7 3a6 6 0 1 0 6 6h-6z M9.5 1.5a5 5 0 0 1 5 5h-5z"/>"#),
    ("chart-doughnut", r#"<circle cx="8" cy="8" r="6.5"/><circle cx="8" cy="8" r="3"/><path d="M8 1.5v3.5 M11 8h3.5"/>"#),
    ("chart-scatter", r#"<path d="M1.5 1.5v13h13"/><g fill="currentColor"><circle cx="5" cy="10.5" r="1"/><circle cx="7.5" cy="6" r="1"/><circle cx="10" cy="9" r="1"/><circle cx="12.5" cy="4" r="1"/></g>"#),
    ("chart-combo", r#"<path d="M1.5 1.5v13h13 M4 13v-4h2.5v4 M9.5 13v-6h2.5v6 M3 7l4-3 3 1.5 4-3.5"/>"#),
    ("sparkline-line", r#"<path d="M1.5 10.5l3-5 3 4 3-6 4 5"/><path d="M1.5 14h13"/>"#),
    ("sparkline-column", r#"<path d="M1.5 14h13"/><path stroke-width="2" d="M3 12v-3 M6.5 12v-7 M10 12v-4 M13.5 12v-9"/>"#),
    ("sparkline-win-loss", r#"<path stroke-width="2" d="M3 7.5v-4 M6.5 8.5v4 M10 7.5v-4 M13.5 7.5v-4"/>"#),
    ("help", r#"<circle cx="8" cy="8" r="6.5"/><path d="M6 6.5c0-3 4-3 4-.5 0 1.5-2 1.5-2 3.5 M8 11v1.2"/>"#),
    ("find", r#"<circle cx="6.5" cy="6.5" r="4.5"/><path d="M10 10l4.5 4.5"/>"#),
    ("bold", r#"<path stroke-width="2" d="M4.5 2.5h4a2.6 2.6 0 0 1 0 5.2h-4z M4.5 7.7h4.8a2.9 2.9 0 0 1 0 5.8h-4.8z"/>"#),
    ("italic", r#"<path d="M6.5 2.5h5 M4.5 13.5h5 M9.5 2.5l-3 11"/>"#),
    ("underline", r#"<path d="M4.5 1.5v5.5a3.5 3.5 0 0 0 7 0v-5.5 M3.5 14h9"/>"#),
    ("font-size-up", r#"<path d="M1.5 13.5l4.5-11 4.5 11 M3 10h6 M10.5 4.5l2-2.5 2 2.5"/>"#),
    ("font-size-down", r#"<path d="M1.5 13.5l4.5-11 4.5 11 M3 10h6 M10.5 2l2 2.5 2-2.5"/>"#),
    ("align-top", r#"<path d="M1.5 2h13 M1.5 5h13 M4 8h8"/>"#),
    ("align-middle", r#"<path d="M1.5 5h13 M1.5 8h13 M4 11h8"/>"#),
    ("align-bottom", r#"<path d="M4 8h8 M1.5 11h13 M1.5 14h13"/>"#),
    ("orientation", r#"<path d="M3.5 14.5l11-11 M10 3h5v5 M1.5 8.5l2.5-6 2.5 6 M2.5 6.5h3"/>"#),
    ("wrap-text", r#"<path d="M1.5 3h13 M1.5 8h10.5a2.5 2.5 0 0 1 0 5h-3 M11 11l-2 2 2 2 M1.5 13h4"/>"#),
    ("fill-down", r#"<path d="M8 1.5v9 M4.5 7.5l3.5 3.5 3.5-3.5 M1.5 14.5h13"/>"#),
    ("clear", r#"<path d="M9.5 2.5l4.5 4.5-6.5 6.5h-3l-3-3z M5.5 6.5l4.5 4.5"/>"#),
    ("double-underline", r#"<path d="M4.5 1.5v4.5a3.5 3.5 0 0 0 7 0v-4.5 M3.5 12h9 M3.5 14.5h9"/>"#),
    ("align-left", r#"<path d="M1.5 3h13 M1.5 6.5h8 M1.5 10h13 M1.5 13.5h8"/>"#),
    ("align-center", r#"<path d="M1.5 3h13 M4 6.5h8 M1.5 10h13 M4 13.5h8"/>"#),
    ("align-right", r#"<path d="M1.5 3h13 M6.5 6.5h8 M1.5 10h13 M6.5 13.5h8"/>"#),
    ("merge-center", r#"<path d="M1.5 2.5h13v11h-13z M1.5 5.5h13 M1.5 10.5h13 M3 8h3 M13 8h-3 M4.8 6.8l1.2 1.2-1.2 1.2 M11.2 6.8l-1.2 1.2 1.2 1.2"/>"#),
    ("currency", r#"<path d="M11.5 4.5c-1-2-7-2-7 1s7 1.5 7 5-6 3.5-7.5 1 M8 1v14"/>"#),
    ("percent", r#"<circle cx="4.5" cy="4.5" r="2.5"/><circle cx="11.5" cy="11.5" r="2.5"/><path d="M12.5 2.5l-9 11"/>"#),
    ("comma", r#"<path stroke-width="2.5" d="M9 8.5c.5 2-.5 4-2.5 5"/>"#),
    ("increase-decimal", r#"<path d="M1.5 5.5v1 M4 2.5h2.5v4h-2.5z M9 2.5h2.5v4h-2.5z M2 12h9 M8.5 9.5l3 2.5-3 2.5"/>"#),
    ("decrease-decimal", r#"<path d="M1.5 5.5v1 M4 2.5h2.5v4h-2.5z M5 12h9 M7.5 9.5l-3 2.5 3 2.5"/>"#),
    ("increase-indent", r#"<path d="M1.5 2.5h13 M8 6.2h6.5 M8 9.8h6.5 M1.5 13.5h13 M1.5 6l3 2-3 2"/>"#),
    ("decrease-indent", r#"<path d="M1.5 2.5h13 M8 6.2h6.5 M8 9.8h6.5 M1.5 13.5h13 M4.5 6l-3 2 3 2"/>"#),
    ("fill-color", r#"<path d="M3 6.5l4.5-4.5 4.5 4.5-4.5 4.5z M13.5 7.5c1.5 2 1 3 0 3s-1.5-1 0-3"/><path class="dna-bar-chosen" stroke-width="3" d="M1.5 14h13"/>"#),
    ("font-color", r#"<path d="M4 10.5l4-9 4 9 M5.5 7.5h5"/><path class="dna-bar-chosen" stroke-width="3" d="M1.5 14h13"/>"#),
    ("draw-border", r#"<path stroke-dasharray="1 1.6" d="M1.5 14.5v-13h13"/><path d="M5 11l7-7 2 2-7 7-2.5.5z"/><path stroke-width="1.5" d="M1 14.5h14"/>"#),
    ("draw-border-grid", r#"<path d="M1.5 1.5h13v13h-13z M8 1.5v13 M1.5 8h13"/><path d="M7 11.5l6-6 1.5 1.5-6 6-2 .5z"/>"#),
    ("erase-border", r#"<path d="M2 10l7-7 5 5-6 6h-3z M5.5 6.5l5 5 M8 14.5h7"/>"#),
    ("insert-function", r#"<text x="8" y="12" text-anchor="middle" font-size="12" font-style="italic" stroke="none" fill="currentColor">fx</text>"#),
    ("functions-recent", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><path d="M7.8 3.8v3l2.2 1.2"/>"#),
    ("functions-financial", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><text x="8" y="9.5" text-anchor="middle" font-size="7.5" stroke="none" fill="currentColor">$</text>"#),
    ("functions-logical", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><text x="8" y="9.5" text-anchor="middle" font-size="7.5" stroke="none" fill="currentColor">?</text>"#),
    ("functions-text", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><text x="8" y="9.5" text-anchor="middle" font-size="7.5" stroke="none" fill="currentColor">A</text>"#),
    ("functions-date", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><path d="M5.5 3.5h5.5v5.5h-5.5z M5.5 5.5h5.5"/>"#),
    ("functions-lookup", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><path d="M8.7 7.2l2.3 2.3"/><circle cx="7.3" cy="5.7" r="2"/>"#),
    ("functions-math", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><text x="8" y="9.5" text-anchor="middle" font-size="7.5" stroke="none" fill="currentColor">θ</text>"#),
    ("functions-more", r#"<path d="M3 1.5h10.5v13h-10.5a1.5 1.5 0 0 1 0-3h10.5 M1.5 13v-10a1.5 1.5 0 0 1 1.5-1.5"/><text x="8" y="9.5" text-anchor="middle" font-size="7.5" stroke="none" fill="currentColor">…</text>"#),
    ("calculation-options", r#"<path d="M2.5 1.5h11v13h-11z M4.5 3.5h7v2.5h-7z M4.5 8.5h1.5 M7.3 8.5h1.5 M10 8.5h1.5 M4.5 11.5h1.5 M7.3 11.5h1.5 M10 11.5h1.5"/>"#),
    ("border-none", r#"<path stroke-dasharray="1 1.6" d="M1.5 1.5h13v13h-13z M8 1.5v13 M1.5 8h13"/>"#),
    ("border-bottom", r#"<path stroke-dasharray="1 1.6" d="M1.5 14v-12.5h13v12.5 M8 1.5v12 M1.5 8h13"/><path stroke-width="1.5" d="M1 14.5h14"/>"#),
    ("border-double-bottom", r#"<path stroke-dasharray="1 1.6" d="M1.5 12v-10.5h13v10.5 M8 1.5v10 M1.5 7h13"/><path d="M1 12.5h14 M1 14.5h14"/>"#),
    ("border-thick-bottom", r#"<path stroke-dasharray="1 1.6" d="M1.5 12v-10.5h13v10.5 M8 1.5v11 M1.5 7h13"/><path stroke-width="3" d="M1 14h14"/>"#),
    ("border-top", r#"<path stroke-dasharray="1 1.6" d="M1.5 2v12.5h13v-12.5 M8 2.5v12 M1.5 8h13"/><path stroke-width="1.5" d="M1 1.5h14"/>"#),
    ("border-left", r#"<path stroke-dasharray="1 1.6" d="M2 1.5h12.5v13h-12.5 M8 1.5v13 M2.5 8h12"/><path stroke-width="1.5" d="M1.5 1v14"/>"#),
    ("border-right", r#"<path stroke-dasharray="1 1.6" d="M14 1.5h-12.5v13h12.5 M8 1.5v13 M1.5 8h12"/><path stroke-width="1.5" d="M14.5 1v14"/>"#),
    ("border-top-bottom", r#"<path stroke-dasharray="1 1.6" d="M1.5 2v12 M14.5 2v12 M8 2v12 M1.5 8h13"/><path stroke-width="1.5" d="M1 1.5h14 M1 14.5h14"/>"#),
    ("border-top-double-bottom", r#"<path stroke-dasharray="1 1.6" d="M1.5 2v10 M14.5 2v10 M8 2v10 M1.5 7h13"/><path d="M1 1.5h14 M1 12.5h14 M1 14.5h14"/>"#),
    ("border-top-thick-bottom", r#"<path stroke-dasharray="1 1.6" d="M1.5 2v10 M14.5 2v10 M8 2v10 M1.5 7h13"/><path d="M1 1.5h14"/><path stroke-width="3" d="M1 14h14"/>"#),
    ("border-all", r#"<path d="M1.5 1.5h13v13h-13z M8 1.5v13 M1.5 8h13"/>"#),
    ("border-outside", r#"<path stroke-dasharray="1 1.6" d="M8 1.5v13 M1.5 8h13"/><path stroke-width="1.5" d="M1.5 1.5h13v13h-13z"/>"#),
    ("border-thick-outside", r#"<path stroke-dasharray="1 1.6" d="M8 1.5v13 M1.5 8h13"/><path stroke-width="3" d="M2 2h12v12h-12z"/>"#),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ellhu__every_picture_has_one_name() {
        for (index, (name, inside)) in PICTURES.iter().enumerate() {
            assert_eq!(picture(name), Some(*inside));
            assert_eq!(PICTURES.iter().position(|(other, _)| other == name), Some(index), "{name}");
        }
        assert_eq!(picture("disk"), None);
    }
}
