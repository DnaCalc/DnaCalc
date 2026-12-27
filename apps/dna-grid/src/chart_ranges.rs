//! The cells of the chart that is selected, outlined on the sheet: its values, its categories and the names of its series,
//! or those of the one series that is chosen. The square at the corner of the values makes the chart's data larger or
//! smaller.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{ChartEdit, ChartFacts, ChartPart};
use dna_kit::Session;
use dna_kit::charts::{ActiveChart, chosen_part};
use leptos::ev::PointerEvent;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::Element;

use super::objects::{PaneAxis, Viewport, pane_axes, pane_place, pixels};

/// The chart's source while its corner is pulled: the whole range, with its new last cell. Without a pointer once it is
/// let go, until the chart has it.
#[derive(Clone, Copy, Default)]
struct Pulled(RwSignal<Option<(Option<i32>, Area)>>);

const NAMES: [&str; 3] = ["names", "categories", "values"];

/// The least area with both in it, where they are on one sheet.
fn joined(one: Area, other: Area) -> Option<Area> {
    let (Area(a, b), Area(c, d)) = (one, other);
    ((a.0, a.1) == (c.0, c.1)).then(|| Area(Key(a.0, a.1, a.2.min(c.2), a.3.min(c.3)), Key(b.0, b.1, b.2.max(d.2), b.3.max(d.3))))
}

/// The outlined ranges by the order of [`NAMES`]. The whole chart has them where its data is one range.
fn ranges(facts: &ChartFacts, part: Option<ChartPart>) -> [Option<Area>; 3] {
    let of = |series: &calc_skin::ChartSeriesFacts| [series.name_cells, series.category_cells, series.value_cells];
    match part {
        Some(ChartPart::Series(series) | ChartPart::Point { series, .. }) => facts.series.get(series as usize).map(of).unwrap_or_default(),
        None | Some(ChartPart::PlotArea) if facts.source.is_some() => {
            let all: Vec<_> = facts.series.iter().map(of).collect();
            std::array::from_fn(|kind| {
                let mut own = all.iter().filter_map(|areas| areas[kind]);
                let first = own.next()?;
                own.try_fold(first, joined)
            })
        }
        _ => [None; 3],
    }
}

/// What the ranges become when the source ends elsewhere: the names and categories go along with the values.
fn stretched(areas: [Option<Area>; 3], source: Area, last: Key) -> [Option<Area>; 3] {
    let end = |at: u32, old: u32, new: u32| if at == old { new } else { at.min(new) };
    areas.map(|area| area.map(|Area(from, to)| {
        Area(from, Key(to.0, to.1, end(to.2, source.1.2, last.2).max(from.2), end(to.3, source.1.3, last.3).max(from.3)))
    }))
}

/// Gives up a pull of the corner.
pub(super) fn cancel(session: Session) -> bool {
    session.mounted::<Pulled>().0.try_update(|pulled| pulled.take_if(|(pointer, _)| pointer.is_some())).flatten().is_some()
}

/// Forgets a pull that was let go.
pub(super) fn settle(session: Session) {
    let pulled = session.mounted::<Pulled>().0;
    if pulled.with_untracked(|pulled| pulled.is_some_and(|(pointer, _)| pointer.is_none())) {
        pulled.set(None);
    }
}

pub(super) fn layer(session: Session, viewport: Viewport<'_>) -> Option<AnyView> {
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll, range } = viewport;
    let sheet = Sheet(first.0, first.1);
    let part = chosen_part(session);
    let (areas, source) = session.local::<ActiveChart>().0.with(|chart| {
        let facts = &chart.as_ref()?.facts;
        Some((ranges(facts, part), facts.source.filter(|_| part.is_none())))
    })?;
    let here = move |area: &Area| Sheet(area.0.0, area.0.1) == sheet;
    let source = source.filter(here);
    areas.iter().flatten().find(|area| here(area))?;
    let pulled = session.mounted::<Pulled>().0;
    // The square stays while it is pulled, and so do the panes: only the places follow.
    let now = Memo::new(move |_| match (pulled.get(), source) {
        (Some((_, Area(_, last))), Some(source)) => stretched(areas, source, last),
        _ => areas,
    });
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w, |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let layout = std::sync::Arc::new(layout.clone());
    let mut panes = Vec::new();
    for row in rows {
        for &column in &columns {
            let measured = layout.clone();
            let place = move |Area(from, to): Area| {
                // Nothing past the drawn page needs a place, and a whole row or column is long.
                let left = measured.col_start(from.3) * column_scale - column.origin - 1.;
                let top = measured.row_start(from.2) - row.origin - 1.;
                let width = measured.col_start(to.3.min(last.3 + 1) + 1) * column_scale - column.origin - left;
                let height = measured.row_start(to.2.min(last.2 + 1) + 1) - row.origin - top;
                (left < column.extent && top < row.extent && left + width > 0. && top + height > 0.).then_some([left, top, width, height])
            };
            let corner = areas[2].filter(here).and_then(&place).map(|[left, top, width, height]| (left + width, top + height))
                .filter(|(x, y)| *x <= column.extent && *y <= row.extent);
            let placed = place.clone();
            let boxes = move || now.get().into_iter().zip(NAMES).filter_map(|(area, name)| {
                let [left, top, width, height] = placed(area.filter(here)?)?;
                Some(view! {
                    <div class="dna-chart-range" data-range=name style:left=pixels(left) style:top=pixels(top)
                        style:width=pixels(width) style:height=pixels(height)></div>
                })
            }).collect_view();
            let handle = source.zip(corner).map(|(source, start)| {
                let corner = move || now.get()[2].and_then(&place).map_or(start, |[left, top, width, height]| (left + width, top + height));
                handle(session, corner, source, (column, row), layout.clone(), column_scale)
            });
            let (left, top) = pane_place(column, row, scroll, range);
            panes.push(view! {
                <div class="dna-chart-ranges" aria-hidden="true" data-object-pane=row.pane(column) style:left=left style:top=top
                    style:width=pixels(column.extent) style:height=pixels(row.extent)>{boxes}{handle}</div>
            });
        }
    }
    Some(panes.collect_view().into_any())
}

/// The square at the corner of the values.
fn handle(
    session: Session, corner: impl Fn() -> (f64, f64) + Clone + Send + 'static, source: Area, (column, row): (PaneAxis, PaneAxis),
    layout: std::sync::Arc<calc_skin::metrics::GridMetrics>, column_scale: f64,
) -> impl IntoView {
    let pulled = session.mounted::<Pulled>().0;
    let press = move |event: PointerEvent| {
        let element = event.current_target().and_then(|element| element.dyn_into::<Element>().ok());
        let allowed = session.command_state(&dna_kit::commands::CommandId::new("grid.delete-objects")).is_some_and(|state| state.enabled);
        if event.button() == 0 && allowed && element.is_some_and(|element| element.set_pointer_capture(event.pointer_id()).is_ok()) {
            event.prevent_default();
            event.stop_propagation();
            pulled.set(Some((Some(event.pointer_id()), source)));
        }
    };
    let follow = move |event: PointerEvent| {
        let Some((pointer, now)) = pulled.get_untracked().filter(|(pointer, _)| *pointer == Some(event.pointer_id())) else { return };
        let element = event.current_target().and_then(|element| element.dyn_into::<Element>().ok());
        let Some(pane) = element.and_then(|element| element.closest(".dna-chart-ranges").ok()?) else { return };
        let start = pane.get_bounding_client_rect();
        let x = f64::from(event.client_x()) - start.left() + column.origin;
        let y = f64::from(event.client_y()) - start.top() + row.origin;
        let to = Key(source.0.0, source.0.1,
            layout.row_at(y.max(0.), super::object_drag::ROWS).max(source.0.2),
            layout.col_at(x.max(0.) / column_scale, super::object_drag::COLUMNS).max(source.0.3));
        if now.1 != to {
            pulled.set(Some((pointer, Area(source.0, to))));
        }
    };
    let release = move |event: PointerEvent| {
        let Some((_, area)) = pulled.get_untracked().filter(|(pointer, _)| *pointer == Some(event.pointer_id())) else { return };
        pulled.set((area != source).then_some((None, area)));
        if area != source && super::charts::design(session, "Select Data", |_| ChartEdit::Source(area)).is_err() {
            settle(session);
        }
    };
    let across = corner.clone();
    view! {
        <span class="dna-chart-range-handle" data-dnacalc="chart-range-handle"
            style:left=move || pixels(across().0) style:top=move || pixels(corner().1)
            on:pointerdown=press on:pointermove=follow on:pointerup=release on:pointercancel=move |_| pulled.set(None)></span>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(top: u32, left: u32, bottom: u32, right: u32) -> Area {
        Area(Key(0, 1, top, left), Key(0, 1, bottom, right))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_ranges_of_a_chart_and_of_one_series() {
        let series = |column| calc_skin::ChartSeriesFacts {
            name_cells: Some(area(1, column, 1, column)),
            category_cells: Some(area(2, 1, 6, 1)),
            value_cells: Some(area(2, column, 6, column)),
            ..Default::default()
        };
        let mut facts = ChartFacts { source: Some(area(1, 1, 6, 3)), series: vec![series(2), series(3)], ..Default::default() };
        let whole = [Some(area(1, 2, 1, 3)), Some(area(2, 1, 6, 1)), Some(area(2, 2, 6, 3))];
        assert_eq!(ranges(&facts, None), whole);
        assert_eq!(ranges(&facts, Some(ChartPart::Series(1))), [Some(area(1, 3, 1, 3)), Some(area(2, 1, 6, 1)), Some(area(2, 3, 6, 3))]);
        assert_eq!(ranges(&facts, Some(ChartPart::Title)), [None; 3]);
        // One row more and one series less.
        assert_eq!(stretched(whole, area(1, 1, 6, 3), Key(0, 1, 7, 2)), [Some(area(1, 2, 1, 2)), Some(area(2, 1, 7, 1)), Some(area(2, 2, 7, 2))]);
        facts.source = None;
        assert_eq!(ranges(&facts, None), [None; 3]);
        assert_eq!(ranges(&facts, Some(ChartPart::Series(0)))[2], Some(area(2, 2, 6, 2)));
    }
}
