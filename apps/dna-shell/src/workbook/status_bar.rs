//! Excel's status bar right side (dc-a8h40): the selection's figures, with the chooser its
//! right-click opens, the Normal, Page Layout and Page Break Preview buttons and the zoom slider.

use calc_skin::{Operation, SheetViewMode, SourceRef, grid::Sheet, query};
use dna_kit::{InputMode, Live, Session};
use leptos::{ev::MouseEvent, leptos_dom::helpers::window_event_listener, prelude::*};

/// The figures the status bar can show, in Excel's order, with whether Excel shows them at first.
const FIGURES: [(Figure, &str, bool); 6] = [
    (Figure::Average, "Average", true),
    (Figure::Count, "Count", true),
    (Figure::NumericalCount, "Numerical Count", false),
    (Figure::Minimum, "Minimum", false),
    (Figure::Maximum, "Maximum", false),
    (Figure::Sum, "Sum", true),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Figure {
    Average,
    Count,
    NumericalCount,
    Minimum,
    Maximum,
    Sum,
}

impl Figure {
    fn id(self) -> &'static str {
        match self {
            Self::Average => "average",
            Self::Count => "count",
            Self::NumericalCount => "numerical-count",
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
            Self::Sum => "sum",
        }
    }

    /// What the figure shows, or nothing: Count needs a cell that is not empty, the others a
    /// number and no error value.
    fn text(self, stats: &calc_skin::SelectionStats) -> Option<String> {
        let numbers = stats.numbers > 0 && !stats.errors;
        match self {
            Self::Count => (stats.count > 0).then(|| stats.count.to_string()),
            Self::NumericalCount => numbers.then(|| stats.numbers.to_string()),
            Self::Average => numbers.then(|| stats.text.average.clone()),
            Self::Minimum => numbers.then(|| stats.text.min.clone()),
            Self::Maximum => numbers.then(|| stats.text.max.clone()),
            Self::Sum => numbers.then(|| stats.text.sum.clone()),
        }
    }
}

#[derive(Clone, Copy)]
struct Shown(RwSignal<[bool; 6]>);

impl Default for Shown {
    fn default() -> Self {
        Self(RwSignal::new(FIGURES.map(|(_, _, shown)| shown)))
    }
}

#[derive(Clone, Copy, Default)]
struct Chooser(RwSignal<Option<(i32, i32)>>);

/// `Application.StatusBar`: the text a macro, an add-in or a COM client set.
pub(super) fn application_status(session: Session) -> impl IntoView {
    move || session.application_status().map(|text| view! {
        <span class="dna-book-status-text" data-dnacalc="application-status">{text}</span>
    })
}

/// The application's text stands in the place of Ready. A mode the person is in still shows beside it.
pub(super) fn covers_mode(session: Session) -> bool {
    session.mode() == InputMode::Ready && session.application_status().is_some()
}

/// The selection's figures: shown once it covers more than one cell, as Excel shows them.
pub(super) fn figures(session: Session) -> impl IntoView {
    let read = session.following_with_budget::<query::SelectionStatsOf>(calc_skin::Budget {
        cells: 65_536,
        ..dna_kit::PAGE_BUDGET
    });
    let shown = session.local::<Shown>().0;
    let areas = Memo::new(move |_| {
        let selection = session.selection()?;
        let SourceRef::Cells { areas, .. } = selection.target else { return None };
        let cells = areas.iter().map(|area| {
            u64::from(area.1.2 - area.0.2 + 1) * u64::from(area.1.3 - area.0.3 + 1)
        }).sum::<u64>();
        (cells > 1 && !session.mode().editing()).then_some(areas)
    });
    let stats = move || match read.at(areas.get().map(|areas| query::SelectionStatsOf { areas })) {
        Live::Ready(answer) => Some(answer.body),
        _ => None,
    };
    move || {
        let stats = stats()?;
        let on = shown.get();
        let items = FIGURES.iter().zip(on).filter(|(_, on)| *on).filter_map(|((figure, label, _), _)| {
            let text = figure.text(&stats)?;
            Some(view! {
                <span data-dnacalc="status-figure" data-figure=figure.id()>{format!("{label}: {text}")}</span>
            })
        }).collect_view();
        Some(view! { <span class="dna-book-figures" data-dnacalc="status-figures">{items}</span> })
    }
}

/// The status bar's right-click: Excel's Customize Status Bar, here its selection figures.
pub(super) fn open_chooser(session: Session, event: &MouseEvent) {
    if session.view().0 != "classic" {
        return;
    }
    event.prevent_default();
    session.local::<Chooser>().0.set(Some((event.client_x(), event.client_y())));
}

pub(super) fn chooser(session: Session) -> impl IntoView {
    let open = session.local::<Chooser>().0;
    let shown = session.local::<Shown>().0;
    let close = window_event_listener(leptos::ev::pointerdown, move |event| {
        let inside = event.target()
            .and_then(|target| leptos::wasm_bindgen::JsCast::dyn_into::<leptos::web_sys::Element>(target).ok())
            .and_then(|element| element.closest("[data-dnacalc='status-chooser']").ok().flatten())
            .is_some();
        if !inside && open.try_get_untracked().flatten().is_some() {
            open.try_set(None);
        }
    });
    on_cleanup(move || close.remove());
    move || open.get().map(|(x, y)| {
        let items = FIGURES.iter().enumerate().map(|(index, (figure, label, _))| view! {
            <label role="menuitemcheckbox" data-figure=figure.id()
                aria-checked=move || shown.get()[index].to_string()>
                <input type="checkbox" prop:checked=move || shown.get()[index]
                    on:change=move |_| shown.update(|on| on[index] = !on[index]) />
                {*label}
            </label>
        }).collect_view();
        view! {
            <div class="dna-status-chooser" role="menu" aria-label="Customize Status Bar"
                data-dnacalc="status-chooser"
                style=("--dna-menu-x", format!("{x}px")) style=("--dna-menu-y", format!("{y}px"))
                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                    if event.key() == "Escape" {
                        event.prevent_default();
                        open.set(None);
                    }
                }>
                {items}
            </div>
        }
    })
}

/// Normal, Page Layout and Page Break Preview, and the zoom slider with its minus and plus.
pub(super) fn view_controls(session: Session) -> impl IntoView {
    let geometry = move || match session.worksheet_geometry() {
        Live::Ready(answer) => Some(answer.body),
        _ => None,
    };
    let target = move || Some((session.stamp()?.workbook, session.active().map(|at| Sheet(at.0, at.1))?));
    let mode = move || geometry().and_then(|g| g.view_mode).unwrap_or(SheetViewMode::Normal);
    let usable = move || target().is_some() && geometry().is_some() && !session.mode().editing()
        && !session.summary().is_some_and(|book| book.capabilities.read_only);
    let view_button = move |id: &'static str, label: &'static str, wanted: SheetViewMode| view! {
        <button type="button" class="dna-book-view-mode" data-dnacalc="view-mode" data-mode=id
            aria-label=label title=label aria-pressed=move || (mode() == wanted).to_string()
            disabled=move || !usable()
            on:click=move |_| if let Some((workbook, sheet)) = target() {
                session.operate(Operation::SetSheetView { workbook, sheet, mode: wanted }, None);
            }>
        </button>
    };
    let percent = move || geometry().map_or(100, |g| g.zoom);
    // Excel's minus and plus move to the next multiple of 10%.
    let step = move |inward: bool| if let Some((workbook, sheet)) = target() {
        session.operate(Operation::SetWorksheetZoom { workbook, sheet, percent: zoom_step(percent(), inward) }, None);
    };
    view! {
        <span class="dna-book-views" data-dnacalc="view-modes">
            {view_button("normal", "Normal", SheetViewMode::Normal)}
            {view_button("page-layout", "Page Layout", SheetViewMode::PageLayout)}
            {view_button("page-break-preview", "Page Break Preview", SheetViewMode::PageBreakPreview)}
        </span>
        <span class="dna-book-zoom-slider" data-dnacalc="zoom-slider">
            <button type="button" data-dnacalc="zoom-out" aria-label="Zoom Out" title="Zoom Out"
                disabled=move || { !usable() || percent() <= 10 } on:click=move |_| step(false)>"−"</button>
            <input type="range" min="0" max="200" step="1" aria-label="Zoom" data-dnacalc="zoom-range"
                data-dna-action-field
                disabled=move || !usable()
                prop:value=move || slider_position(percent()).to_string()
                on:change=move |event| {
                    if let (Ok(position), Some((workbook, sheet))) = (event_target_value(&event).parse::<u16>(), target()) {
                        session.operate(Operation::SetWorksheetZoom { workbook, sheet, percent: slider_percent(position) }, None);
                    }
                } />
            <button type="button" data-dnacalc="zoom-in" aria-label="Zoom In" title="Zoom In"
                disabled=move || { !usable() || percent() >= 400 } on:click=move |_| step(true)>"+"</button>
        </span>
    }
}

fn zoom_step(percent: u16, inward: bool) -> u16 {
    if inward {
        (percent / 10 * 10 + 10).min(400)
    } else {
        (percent.saturating_sub(1) / 10 * 10).max(10)
    }
}

/// Excel's slider puts 100% in the middle: 10% to 100% on the left half, 100% to 400% on the right.
fn slider_position(percent: u16) -> u16 {
    let percent = percent.clamp(10, 400);
    if percent <= 100 {
        ((f64::from(percent - 10) / 0.9).round() as u16).min(100)
    } else {
        100 + ((f64::from(percent - 100) / 3.0).round() as u16).min(100)
    }
}

fn slider_percent(position: u16) -> u16 {
    let position = position.min(200);
    if position <= 100 {
        10 + (f64::from(position) * 0.9).round() as u16
    } else {
        100 + (position - 100) * 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zoom_buttons_move_to_the_next_ten_percent() {
        assert_eq!(zoom_step(100, true), 110);
        assert_eq!(zoom_step(115, true), 120);
        assert_eq!(zoom_step(115, false), 110);
        assert_eq!(zoom_step(110, false), 100);
        assert_eq!(zoom_step(400, true), 400);
        assert_eq!(zoom_step(10, false), 10);
    }

    #[test]
    fn the_zoom_slider_has_one_hundred_percent_in_the_middle() {
        for (percent, position) in [(10, 0), (100, 100), (400, 200), (55, 50), (250, 150)] {
            assert_eq!(slider_position(percent), position);
            assert_eq!(slider_percent(position), percent);
        }
    }
}
