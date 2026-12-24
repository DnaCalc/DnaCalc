//! The frame over a PivotTable that has no fields yet: its name in a box, what to do next, and a small picture. Its
//! cells hold nothing, so the frame hides their grid lines. Places measured in Excel's pictures at 100%; the frame
//! grows with the zoom.
use super::merged;
use super::objects::{Viewport, pane_axes, pane_place, pixels};
use calc_skin::{PivotName, WorksheetGeometry, grid::{Area, Key}};
use leptos::prelude::*;

/// Our own drawing of a list becoming a summary; the page's style sheet colours it.
const PICTURE: &str = "<rect class='sheet' x='.5' y='.5' width='63' height='83'/><path class='head' d='M0 0h64v12h-64z'/>\
<path class='line' d='M8 22h48M8 32h40M8 42h48M8 52h36M8 62h48M8 72h42'/>\
<path class='arrow' d='M72 42h20M85 34l8 8-8 8'/>\
<rect class='sheet' x='102.5' y='14.5' width='63' height='55'/><path class='head' d='M102 14h64v12h-64zM102 26h16v44h-16z'/>\
<path class='line' d='M125 36h12M145 36h12M125 48h12M145 48h12M125 60h12M145 60h12'/>";

/// The areas and names of the tables without fields.
fn empty<'a>(tables: &'a [Area], names: &'a [PivotName]) -> impl Iterator<Item = (Area, &'a str)> {
    tables.iter().zip(names).filter(|(_, table)| table.empty)
        .map(|(&area, table)| (area, table.name.as_str()))
}

fn hint(inside: bool) -> &'static str {
    if inside { "To build a report, choose fields from the PivotTable Field List" } else { "Click in this area to work with the PivotTable report" }
}

/// The frames in every pane.
pub(super) fn layer(geometry: &WorksheetGeometry, active: Memo<Option<Key>>, viewport: Viewport<'_>) -> Option<AnyView> {
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll, range } = viewport;
    let empty = || empty(&geometry.pivot_tables, &geometry.pivot_names);
    empty().next()?;
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w, |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let mut panes = Vec::new();
    for row in rows {
        for &column in &columns {
            let frames = empty().filter_map(|(area, name)| {
                let Area(from, to) = area;
                // The frame lies on the grid lines: from the one before its first cell to its last cell's own.
                let left = layout.col_start(from.3) * column_scale - column.origin - 1.;
                let top = layout.row_start(from.2) - row.origin - 1.;
                let width = layout.col_start(to.3 + 1) * column_scale - column.origin - left;
                let height = layout.row_start(to.2 + 1) - row.origin - top;
                let seen = left < column.extent && top < row.extent && left + width > 0. && top + height > 0.;
                seen.then(|| {
                    let name = name.to_owned();
                    let hint = Memo::new(move |_| hint(active.get().is_some_and(|at| (at.0, at.1) == (from.0, from.1) && merged::overlaps(area, Area(at, at)))));
                    view! {
                        <div class="dna-pivot-frame" data-dnacalc="pivot-frame" style:left=pixels(left) style:top=pixels(top)
                            style:width=pixels(width) style:height=pixels(height)>
                            <div class="dna-pivot-frame-body" style:width=pixels(width / layout.scale)
                                style:transform=format!("scale({})", layout.scale)>
                                <div class="dna-pivot-frame-name">{name}</div>
                                <p>{hint}</p>
                                <svg viewBox="0 0 166 84" aria-hidden="true" inner_html=PICTURE></svg>
                            </div>
                        </div>
                    }
                })
            }).collect_view();
            let (left, top) = pane_place(column, row, scroll, range);
            panes.push(view! {
                <div class="dna-pivot-frames" data-object-pane=row.pane(column) style:left=left style:top=top
                    style:width=pixels(column.extent) style:height=pixels(row.extent)>{frames}</div>
            });
        }
    }
    Some(panes.collect_view().into_any())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_only_a_pivottable_without_fields_has_a_frame() {
        let area = |row| Area(Key(1, 1, row, 1), Key(1, 1, row + 17, 3));
        let name = |name: &str, empty| PivotName { name: name.into(), empty };
        let tables = [area(3), area(30)];
        let names = [name("Sales", false), name("PivotTable2", true)];
        assert_eq!(empty(&tables, &names).collect::<Vec<_>>(), [(area(30), "PivotTable2")]);
        // A host from before the names sends none.
        assert_eq!(empty(&tables, &[]).count(), 0);
        assert_ne!(hint(true), hint(false));
    }
}
