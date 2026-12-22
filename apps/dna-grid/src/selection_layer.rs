//! The selection as Excel draws it: one border around the selected range, a shade over every selected cell but the
//! active one, and the fill handle's square. Of several ranges none has the border or the handle: the shade takes the
//! grid line before each range as well, and the active cell has a thin line. Inside each edge lies a line of paper.
//! Measured in Excel's pictures at 100%.
use super::merged;
use super::objects::{PaneAxis, Viewport, pane_axes, pixels};
use calc_skin::grid::{Area, Key, Sheet};
use leptos::prelude::*;
use std::sync::Arc;

/// A border two pixels wide lies on the two pixels before the range and on its last pixel and the one after it.
const LINE: f64 = 2.;
/// The fill handle is five pixels square, around the corner where the grid lines cross.
const HANDLE: f64 = 5.;

/// One range along one axis of a pane, in the pane's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    from: f64,
    to: f64,
    /// Whether the range starts and ends in this pane, so its border is drawn there.
    starts: bool,
    ends: bool,
}

impl Span {
    /// The part of `from..to` (sheet pixels) that a pane shows, or nothing.
    fn of(from: f64, to: f64, pane: PaneAxis) -> Option<Self> {
        let (from, to) = (from - pane.origin, to - pane.origin);
        (to > from && to > 0. && from < pane.extent).then(|| Self {
            from: from.max(0.),
            to: to.min(pane.extent),
            starts: from >= 0.,
            ends: to <= pane.extent,
        })
    }

    /// The line of paper on the outermost pixels of the range, inside its grid line.
    fn inside(self) -> (f64, f64) {
        (self.from, if self.ends { self.to - 1. } else { self.to })
    }

    /// The thin line around the active cell of several ranges, inside that line of paper.
    fn thin(self) -> (f64, f64) {
        let (from, to) = self.inside();
        (if self.starts { from + 1. } else { from }, if self.ends { to - 1. } else { to })
    }

    /// The outside of the border: at the start of a pane it lies on the first pixels of the range instead.
    fn border(self, pane: PaneAxis) -> (f64, f64) {
        let from = if self.starts { (self.from - LINE).max(0.) } else { self.from };
        (from, if self.ends { (self.to + 1.).min(pane.extent) } else { self.to })
    }
}

/// Everything of a rectangle but a hole in it, both from their own corner, as a clip path.
fn around(size: (f64, f64), hole: [f64; 4]) -> String {
    let [left, top, right, bottom] = hole;
    let (width, height) = size;
    format!("path(evenodd,\"M0 0H{width}V{height}H0ZM{left} {top}H{right}V{bottom}H{left}Z\")")
}

pub(super) struct Selected {
    pub areas: Memo<Vec<Area>>,
    pub active: Memo<Option<Key>>,
    pub corner: Memo<Option<Key>>,
}

/// The selection over the cells of every pane. `merges` are the sheet's merged areas.
pub(super) fn layer(selected: Selected, merges: Arc<[Area]>, viewport: Viewport<'_>) -> AnyView {
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll } = viewport;
    let Selected { areas, active, corner } = selected;
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w, |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let layout = Arc::new(layout.clone());
    let sheet = Sheet(first.0, first.1);
    let mut panes = Vec::new();
    for row in rows {
        for &column in &columns {
            let (layout, merges) = (layout.clone(), merges.clone());
            // Nothing past the drawn page needs a place, and a whole row or column is long.
            let place = move |Area(from, to): Area| {
                let x = Span::of(layout.col_start(from.3) * column_scale,
                    layout.col_start(to.3.min(last.3 + 1) + 1) * column_scale, column)?;
                let y = Span::of(layout.row_start(from.2), layout.row_start(to.2.min(last.2 + 1) + 1), row)?;
                Some((x, y))
            };
            let boxes = move || {
                let on_sheet = |key: &Key| Sheet(key.0, key.1) == sheet;
                let active = active.get().filter(on_sheet).map(|key| {
                    merges.iter().copied().find(|&area| merged::overlaps(area, Area(key, key))).unwrap_or(Area(key, key))
                });
                let mut ranges = areas.with(|areas| areas.iter().copied().filter(|area| on_sheet(&area.0)).collect::<Vec<_>>());
                if ranges.is_empty() {
                    ranges.extend(active);
                }
                let at = |position: f64, axis: PaneAxis, scrolled: i32| pixels(position - axis.scroll(scrolled));
                let boxed = |(left, right): (f64, f64), (top, bottom): (f64, f64)| {
                    (move || at(left, column, scroll.get().0), move || at(top, row, scroll.get().1), pixels(right - left), pixels(bottom - top))
                };
                let several = ranges.len() > 1;
                // A box with lines of `wide` pixels where the range starts and ends in this pane.
                let lined = |class: &'static str, wide: f64, (x, y): (Span, Span), across: (f64, f64), down: (f64, f64)| {
                    let (left, top, width, height) = boxed(across, down);
                    let line = |drawn: bool| if drawn { pixels(wide) } else { "0px".into() };
                    view! {
                        <div class=class data-dnacalc=(class == "dna-selection-box").then_some("selection-box")
                            style:left=left style:top=top style:width=width style:height=height
                            style:border-top-width=line(y.starts) style:border-bottom-width=line(y.ends)
                            style:border-left-width=line(x.starts) style:border-right-width=line(x.ends)></div>
                    }
                };
                let shades = ranges.iter().filter(|&&range| several || Some(range) != active).filter_map(|&range| {
                    let (x, y) = place(range)?;
                    let before = |span: Span| if several && span.starts { (span.from - 1.).max(0.) } else { span.from };
                    let (from_x, from_y) = (before(x), before(y));
                    let clip = active.filter(|&active| merged::overlaps(range, active)).and_then(&place).map(|(hole_x, hole_y)| {
                        // The grid line around the active cell keeps the shade.
                        let line = f64::from(u8::from(several));
                        around((x.to - from_x, y.to - from_y),
                            [hole_x.from - from_x, hole_y.from - from_y, hole_x.to - line - from_x, hole_y.to - line - from_y])
                    });
                    let (left, top, width, height) = boxed((from_x, x.to), (from_y, y.to));
                    Some(view! {
                        <div class="dna-selection-shade" style:left=left style:top=top style:width=width style:height=height
                            style:clip-path=clip.unwrap_or_else(|| "none".into())></div>
                        {lined("dna-selection-inside", 1., (x, y), x.inside(), y.inside())}
                    })
                }).collect_view();
                let border = if several {
                    active.and_then(&place).map(|(x, y)| view! {
                        {lined("dna-selection-inside", 1., (x, y), x.inside(), y.inside())}
                        {lined("dna-selection-box", 1., (x, y), x.thin(), y.thin())}
                    }.into_any())
                } else {
                    ranges.first().copied().and_then(&place)
                        .map(|(x, y)| lined("dna-selection-box", LINE, (x, y), x.border(column), y.border(row)).into_any())
                };
                let handle = (!several).then(|| corner.get()).flatten().filter(on_sheet)
                    .and_then(|corner| place(Area(corner, corner))).filter(|(x, y)| x.ends && y.ends).map(|(x, y)| {
                        let square = |end: f64, pane: PaneAxis| {
                            let end = (end + 2.).min(pane.extent);
                            (end - HANDLE, end)
                        };
                        let (left, top, width, height) = boxed(square(x.to, column), square(y.to, row));
                        view! { <div class="dna-selection-handle" style:left=left style:top=top style:width=width style:height=height></div> }
                    });
                view! { {shades}{border}{handle} }
            };
            panes.push(view! {
                <div class="dna-sheet-selection" aria-hidden="true" data-object-pane=row.pane(column)
                    style:left=move || pixels(column.offset + f64::from(scroll.get().0))
                    style:top=move || pixels(row.offset + f64::from(scroll.get().1))
                    style:width=move || pixels((column.extent - column.scroll(scroll.get().0)).max(0.))
                    style:height=move || pixels((row.extent - row.scroll(scroll.get().1)).max(0.))>
                    {boxes}
                </div>
            });
        }
    }
    panes.collect_view().into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_a5pyx__the_selection_border_lies_around_the_range_and_stays_in_its_pane() {
        let pane = |origin, extent| PaneAxis { origin, extent, offset: 0., frozen: false };
        // C2:E4 in columns of 56 pixels and rows of 20, as in Excel's picture.
        let columns = Span::of(112., 280., pane(0., 560.)).unwrap();
        assert_eq!(columns.border(pane(0., 560.)), (110., 281.));
        let first = Span::of(0., 20., pane(0., 400.)).unwrap();
        assert_eq!(first.border(pane(0., 400.)), (0., 21.));
        // Of several ranges D2:E4 has its line of paper on pixels 168 to 278, and the active cell C2 a line within its own.
        assert_eq!((columns.inside(), Span::of(112., 168., pane(0., 560.)).unwrap().thin()), ((112., 279.), (113., 166.)));
        // A range that goes on into the next pane has no border between the two.
        let left = Span::of(56., 168., pane(0., 112.)).unwrap();
        assert!(left.starts && !left.ends);
        assert_eq!(left.border(pane(0., 112.)), (54., 112.));
        let right = Span::of(56., 168., pane(112., 400.)).unwrap();
        assert!(!right.starts && right.ends);
        assert_eq!(right.border(pane(112., 400.)), (0., 57.));
        assert_eq!(Span::of(56., 112., pane(112., 400.)), None);
        // A hidden column has nothing to draw.
        assert_eq!(Span::of(56., 56., pane(0., 400.)), None);
    }

    #[test]
    fn dc_a5pyx__the_active_cell_is_left_out_of_the_shade() {
        assert_eq!(around((168., 60.), [0., 0., 56., 20.]), "path(evenodd,\"M0 0H168V60H0ZM0 0H56V20H0Z\")");
    }
}
