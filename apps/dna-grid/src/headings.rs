//! Excel's heading strips: the row-number column and the column-letter row.

use calc_skin::metrics::GridMetrics;

/// The strips `metrics::sheet_metrics` reserves before the outline gutters, at 100%.
const GENERIC_ROW_HEADINGS: f64 = 64.;
const GENERIC_COLUMN_HEADINGS: f64 = 22.;

/// Sizes the heading strips as Excel 16.0.20527 draws them at 96 DPI with a Calibri 11 Normal
/// style (ww2 readings, dc-971p.43.3): the column headings are 20 pixels tall at 100%, and the
/// row headings fit the digits of the largest row shown, never fewer than three, plus five
/// pixels: 26 pixels for rows up to 999 and 33 for four digits at 100%, 54 at 200%. Zooms
/// between the two readings follow the line through them. The outline gutters keep their size,
/// and are all that is left while the sheet view shows no headings.
pub(crate) fn excel_headings(mut layout: GridMetrics, digit_px: f64, last_row: u32, shown: bool) -> GridMetrics {
    let scale = layout.scale;
    if !shown {
        layout.header_w -= GENERIC_ROW_HEADINGS * scale;
        layout.header_h -= GENERIC_COLUMN_HEADINGS * scale;
        return layout;
    }
    let digit = digit(digit_px);
    let digits = last_row.max(1).ilog10().max(2) + 1;
    let padding = 5. * scale + 2. * (scale - 1.).max(0.);
    layout.header_w += (f64::from(digits) * digit * scale + padding).round() - GENERIC_ROW_HEADINGS * scale;
    layout.header_h += (20. * scale).round() - GENERIC_COLUMN_HEADINGS * scale;
    layout
}

/// The Normal font's digit width at 100% that the heading labels draw their digits at; an
/// unmeasured font counts 7 pixels, as the strips do.
pub(crate) fn digit(digit_px: f64) -> f64 {
    if digit_px.is_finite() && digit_px >= 1. { digit_px } else { 7. }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn excel_calibri_heading_sizes_at_96_dpi() {
        // Largest row shown, zoom, Excel's row-heading width and (read at 100% only) column-heading height.
        let cases = [(36, 1., 26., Some(20.)), (127, 1., 26., Some(20.)), (999, 1., 26., Some(20.)),
            (1_027, 1., 33., Some(20.)), (36, 2., 54., None)];
        let mut mismatches = Vec::new();
        for (row, zoom, width, height) in cases {
            let layout = excel_headings(GridMetrics { header_w: 64., header_h: 22., ..GridMetrics::default() }
                .scaled(zoom), 7., row, true);
            if layout.header_w != width || height.is_some_and(|height| layout.header_h != height) {
                mismatches.push((row, zoom, (layout.header_w, layout.header_h)));
            }
        }
        assert!(mismatches.is_empty(), "{} of {} differ: {mismatches:?}", mismatches.len(), cases.len());
    }

    /// dc-1mume: the worksheet's outline groups reach the strips, so the corner holds the level
    /// buttons (a row group at level 1 shows buttons 1 and 2, 35 px, which the 26 px corner of
    /// rows up to 999 clipped: Firefox refused to click button 2). Hidden outline symbols take no gutter.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_worksheet_outline_groups_widen_the_heading_strips() {
        use calc_skin::{OutlineBand, WorksheetGeometry};
        let band = |level| OutlineBand { first: 2, last: 3, level, summary: 4, collapsed: false };
        let geometry = |rows: Vec<OutlineBand>, columns: Vec<OutlineBand>, symbols: Option<bool>| WorksheetGeometry {
            rows: Vec::new(), rows_hidden: false, columns: Vec::new(), default_row_height: 15., default_column_width: 8.43,
            default_digit_px: 7., normal_face: None, merges: Vec::new(), frozen_rows: 0, frozen_columns: 0, zoom: 100,
            show_grid_lines: None, hide_headings: false, page: None, hide_drawing_objects: false, show_outline_symbols: symbols, view_mode: None,
            page_breaks: None, page_bodies: Vec::new(), show_formulas: false, auto_filter_areas: Vec::new(), filtered_headers: Vec::new(), pivot_arrows: Vec::new(), pivot_tables: Vec::new(), pivot_names: Vec::new(), table_bounds: Vec::new(), tables: Vec::new(), entry_lists: Vec::new(),
            row_groups: rows, column_groups: columns, summary_above: false, summary_left: false,
        };
        let strips = |g: &WorksheetGeometry| {
            let layout = excel_headings(crate::worksheet_metrics(g), 7., 20, !g.hide_headings);
            (layout.header_w, layout.header_h)
        };
        assert_eq!(strips(&geometry(Vec::new(), Vec::new(), None)), (26., 20.));
        assert_eq!(strips(&geometry(vec![band(1)], Vec::new(), None)), (42., 20.));
        assert_eq!(strips(&geometry(vec![band(1), band(2)], vec![band(1)], None)), (58., 36.));
        assert_eq!(strips(&geometry(vec![band(1)], vec![band(1)], Some(false))), (26., 20.));
        let hidden = |geometry| strips(&WorksheetGeometry { hide_headings: true, ..geometry });
        assert_eq!(hidden(geometry(Vec::new(), Vec::new(), None)), (0., 0.));
        assert_eq!(hidden(geometry(vec![band(1)], Vec::new(), None)), (16., 0.));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn outline_gutters_keep_their_size_beside_the_headings() {
        // Two row outline levels and one column level add 16 pixels each at 100%.
        let layout = excel_headings(GridMetrics { header_w: 96., header_h: 38., ..GridMetrics::default() }, 7., 20, true);
        assert_eq!((layout.header_w, layout.header_h), (58., 36.));
    }
}
