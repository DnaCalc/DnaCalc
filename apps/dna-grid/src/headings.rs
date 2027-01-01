//! Excel's heading strips: the row-number column and the column-letter row.

use calc_skin::metrics::GridMetrics;
use calc_skin::{TableOption, WorksheetGeometry, grid::{Area, Key}};
use dna_kit::Session;
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys::Element};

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

/// The table whose column names stand in the column headings, because its header row is scrolled away.
#[derive(Clone, PartialEq)]
pub(crate) struct TableHeadings {
    /// The first cell of its header row.
    header: Key,
    columns: Vec<String>,
    /// Whether the header has filter arrows, and the columns that have a filter now.
    filter: bool,
    filtered: Vec<u32>,
}

impl TableHeadings {
    fn column(&self, column: u32) -> Option<(Key, &str)> {
        let name = self.columns.get(column.checked_sub(self.header.3)? as usize)?;
        Some((Key(self.header.0, self.header.1, self.header.2, column), name))
    }
}

/// The table of the active cell, once its header row is above the rows that show and one of its rows still shows.
/// Frozen rows keep the letters, as in Excel.
pub(crate) fn table_headings(session: Session, active: Option<Key>, geometry: Option<&WorksheetGeometry>) -> Option<TableHeadings> {
    let (active, geometry) = (active?, geometry?);
    let table = geometry.table_at(active)?;
    if geometry.frozen_rows > 0 || !table.options.contains(&TableOption::HeaderRow) {
        return None;
    }
    let above = super::paging::rows_above(session);
    let measures = super::display_metrics(geometry);
    let start = |row: u32| measures.row_start(row) - measures.row_start(1);
    let Area(header, last) = table.area;
    // A fraction of a pixel is not a row.
    (above + 0.5 >= start(header.2 + 1) && above + 0.5 < start(last.2 + 1)).then(|| TableHeadings {
        header,
        columns: table.columns.clone(),
        filter: table.options.contains(&TableOption::FilterButton),
        filtered: geometry.filtered_headers.iter().filter(|at| at.2 == header.2).map(|at| at.3).collect(),
    })
}

/// What a column's heading reads: its letters, or the name of its column in the table with the filter arrow.
pub(crate) fn heading_text(session: Session, shown: Memo<Option<TableHeadings>>, column: u32, letters: String) -> impl IntoView {
    let named = Memo::new(move |_| shown.with(|shown| {
        let shown = shown.as_ref()?;
        let (at, name) = shown.column(column)?;
        Some((at, name.to_owned(), shown.filter, shown.filtered.contains(&column)))
    }));
    move || match named.get() {
        None => letters.clone().into_any(),
        Some((at, name, filter, filtered)) => {
            let label = format!("Filter {name}");
            view! {
                <span class="dna-table-heading" class:dna-table-heading-filter=filter title=name.clone()>{name.clone()}</span>
                {filter.then(|| view! {
                    <button type="button" tabindex="-1" class="dna-heading-arrow" data-dnacalc="table-heading-filter" data-filtered=filtered.to_string()
                        aria-label=label
                        on:pointerdown=|event| { event.prevent_default(); event.stop_propagation(); }
                        on:mousedown=|event| event.stop_propagation()
                        on:dblclick=|event| event.stop_propagation()
                        on:click=move |event| {
                            event.stop_propagation();
                            let heading = event.current_target().and_then(|target| target.dyn_into::<Element>().ok())
                                .and_then(|button| button.closest("th").ok().flatten());
                            if let Some(heading) = heading {
                                super::column_entries::open_under_heading(session, at, &heading);
                            }
                        }></button>
                })}
            }.into_any()
        }
    }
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
    fn outline_groups_widen_the_headings_and_home_passes_over_what_is_hidden() {
        use calc_skin::{OutlineBand, WorksheetGeometry};
        let band = |level| OutlineBand { first: 2, last: 3, level, summary: 4, collapsed: false };
        let geometry = |rows: Vec<OutlineBand>, columns: Vec<OutlineBand>, symbols: Option<bool>| WorksheetGeometry {
            rows: Vec::new(), rows_hidden: false, columns: Vec::new(), default_row_height: 15., default_column_width: 8.43,
            default_digit_px: 7., normal_face: None, merges: Vec::new(), frozen_rows: 0, frozen_columns: 0, zoom: 100,
            show_grid_lines: None, hide_headings: false, page: None, hide_drawing_objects: false, show_outline_symbols: symbols, view_mode: None,
            page_breaks: None, page_bodies: Vec::new(), show_formulas: false, auto_filter_areas: Vec::new(), filtered_headers: Vec::new(), no_filter_arrows: Vec::new(), pivot_arrows: Vec::new(), pivot_tables: Vec::new(), pivot_names: Vec::new(), table_bounds: Vec::new(), tables: Vec::new(), entry_lists: Vec::new(),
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

        // Ctrl+Home goes to the first cell behind the frozen panes that shows.
        let home = |rows, rows_hidden, columns, (frozen_rows, frozen_columns)| {
            let plain = geometry(Vec::new(), Vec::new(), None);
            WorksheetGeometry { rows, rows_hidden, columns, frozen_rows, frozen_columns, ..plain }.home()
        };
        assert_eq!(home(vec![], false, vec![], (0, 0)), (1, 1));
        assert_eq!(home(vec![(1, None, true), (2, Some(0.), false)], false, vec![(1, 2, None, true)], (0, 0)), (3, 3));
        assert_eq!(home(vec![(1, None, true)], false, vec![(1, 1, None, true), (4, 4, None, true)], (2, 3)), (3, 5));
        assert_eq!(home(vec![(5, None, false), (9, None, false)], true, vec![], (5, 0)), (9, 1));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn outline_gutters_keep_their_size_beside_the_headings() {
        // Two row outline levels and one column level add 16 pixels each at 100%.
        let layout = excel_headings(GridMetrics { header_w: 96., header_h: 38., ..GridMetrics::default() }, 7., 20, true);
        assert_eq!((layout.header_w, layout.header_h), (58., 36.));
    }
}
