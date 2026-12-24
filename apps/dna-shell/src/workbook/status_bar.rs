//! Excel's status bar right side (dc-a8h40): the selection's figures, with the chooser its
//! right-click opens, the Normal, Page Layout and Page Break Preview buttons and the zoom slider.
//! Each is an item of the [`super::strip`].

use super::strip::Place;
use calc_skin::grid::{Area, Sheet};
use calc_skin::{Operation, SheetViewMode, SourceRef, WorkbookId, query};
use dna_kit::{Live, Session, Watch, menu_form::{self, Event, MenuItem, MenuRow}, worksheet_menu};
use leptos::{ev::MouseEvent, leptos_dom::helpers::window_event_listener, prelude::*, wasm_bindgen::JsCast};

/// The figures a strip can show, in Excel's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Figure {
    Average,
    Count,
    NumericalCount,
    Minimum,
    Maximum,
    Sum,
}

impl Figure {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Average, "Average"),
        (Self::Count, "Count"),
        (Self::NumericalCount, "Numerical Count"),
        (Self::Minimum, "Minimum"),
        (Self::Maximum, "Maximum"),
        (Self::Sum, "Sum"),
    ];

    /// The ones Excel shows at first.
    pub fn usual() -> Vec<Self> {
        vec![Self::Average, Self::Count, Self::Sum]
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Average => "average",
            Self::Count => "count",
            Self::NumericalCount => "numerical-count",
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
            Self::Sum => "sum",
        }
    }

    pub(super) fn named(id: &str) -> Option<Self> {
        Self::ALL.iter().map(|(figure, _)| *figure).find(|figure| figure.id() == id)
    }

    fn label(self) -> &'static str {
        Self::ALL[self as usize].1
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

/// The open chooser: the strip it is for and where it was asked for.
#[derive(Clone, Copy, Default)]
struct Chooser(RwSignal<Option<(Place, i32, i32)>>);

/// `Application.StatusBar`: the text a macro, an add-in or a COM client set.
pub(super) fn application_status(session: Session) -> impl IntoView {
    move || session.application_status().map(|text| view! {
        <span class="dna-book-status-text" data-dnacalc="application-status">{text}</span>
    })
}

/// The one watch on the selection's statistics, shared by every strip that shows figures.
#[derive(Clone, Copy)]
struct Statistics {
    readers: StoredValue<usize>,
    held: StoredValue<Option<(query::SelectionStatsOf, Watch<query::SelectionStatsOf>)>, LocalStorage>,
}

impl Default for Statistics {
    fn default() -> Self {
        Self { readers: StoredValue::new(0), held: StoredValue::new_local(None) }
    }
}

/// Reads the selection's figures for as long as the component that asked for them is mounted.
#[derive(Clone, Copy)]
pub struct SelectionFigures {
    session: Session,
    shared: Statistics,
    areas: Memo<Option<Vec<Area>>>,
}

impl SelectionFigures {
    pub fn read(session: Session) -> Self {
        let shared = session.local::<Statistics>();
        shared.readers.update_value(|readers| *readers += 1);
        on_cleanup(move || {
            if shared.readers.try_update_value(|readers| { *readers -= 1; *readers }) == Some(0) {
                shared.aim(session, None);
            }
        });
        // Shown once the selection covers more than one cell, as Excel shows them.
        let areas = Memo::new(move |_| {
            let selection = session.selection()?;
            let SourceRef::Cells { areas, .. } = selection.target else { return None };
            let cells = areas.iter().map(|area| {
                u64::from(area.1.2 - area.0.2 + 1) * u64::from(area.1.3 - area.0.3 + 1)
            }).sum::<u64>();
            (cells > 1 && !session.mode().editing()).then_some(areas)
        });
        Self { session, shared, areas }
    }

    /// The wanted figures that have something to show, in the order asked for.
    pub fn shown(self, figures: &[Figure]) -> Option<Vec<(Figure, String)>> {
        let wanted = self.areas.get().map(|areas| query::SelectionStatsOf { areas });
        let Live::Ready(answer) = self.session.read(self.shared.aim(self.session, wanted)?) else { return None };
        Some(figures.iter().filter_map(|figure| Some((*figure, figure.text(&answer.body)?))).collect())
    }
}

impl Statistics {
    fn aim(self, session: Session, wanted: Option<query::SelectionStatsOf>) -> Option<Watch<query::SelectionStatsOf>> {
        let held = self.held.try_get_value()?;
        if held.as_ref().map(|(query, _)| query) == wanted.as_ref() {
            return held.map(|(_, watch)| watch);
        }
        if let Some((_, watch)) = held {
            session.unwatch(watch);
        }
        let next = wanted.map(|query| {
            let budget = calc_skin::Budget { cells: 65_536, ..dna_kit::PAGE_BUDGET };
            (query.clone(), session.watch_with_budget(query, budget))
        });
        let watch = next.as_ref().map(|(_, watch)| *watch);
        self.held.set_value(next);
        watch
    }
}

pub(super) fn figures(session: Session, place: Place) -> impl IntoView {
    let read = SelectionFigures::read(session);
    let wanted = Memo::new(move |_| place.layout(session).figures);
    move || {
        let items = read.shown(&wanted.get())?.into_iter().map(|(figure, text)| view! {
            <span data-dnacalc="status-figure" data-figure=figure.id()>{format!("{}: {text}", figure.label())}</span>
        }).collect_view();
        Some(view! { <span class="dna-book-figures" data-dnacalc="status-figures">{items}</span> })
    }
}

/// A strip's right-click: Excel's Customize Status Bar, here its selection figures.
pub(super) fn open_chooser(session: Session, place: Place, event: &MouseEvent) {
    event.prevent_default();
    session.local::<Chooser>().0.set(Some((place, event.client_x(), event.client_y())));
}

pub(super) fn chooser(session: Session) -> impl IntoView {
    let open = session.local::<Chooser>().0;
    let close = window_event_listener(leptos::ev::pointerdown, move |event| {
        let inside = event.target()
            .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
            .and_then(|element| element.closest("[data-dnacalc='status-chooser']").ok().flatten())
            .is_some();
        if !inside && open.try_get_untracked().flatten().is_some() {
            open.try_set(None);
        }
    });
    on_cleanup(move || close.remove());
    move || open.get().map(|(place, x, y)| {
        let rows = Memo::new(move |_| {
            let figures = place.layout(session).figures;
            let rows = Figure::ALL.iter().map(|&(figure, label)| {
                let shown = figures.contains(&figure);
                let marks = [("data-figure", figure.id()), ("role", "menuitemcheckbox"), ("aria-checked", if shown { "true" } else { "false" })];
                MenuRow::Item(MenuItem {
                    checked: shown,
                    marks: marks.map(|(name, value)| (name.to_owned(), value.to_owned())).into(),
                    ..MenuItem::new(figure.id(), label)
                })
            });
            menu_form::form("Customize Status Bar", rows.collect())
        });
        // The menu stays open, so that several figures can be ticked.
        let toggle = Callback::new(move |event: Event| if let Event::Chosen { row, .. } = event
            && let Some(figure) = Figure::named(&row)
        {
            place.toggle_figure(session, figure);
        });
        worksheet_menu::focus_first(CHOOSER.into(), move || open.try_get_untracked().flatten().is_some());
        view! {
            <div class="dna-status-chooser" data-dnacalc="status-chooser"
                style=("--dna-menu-x", format!("{x}px")) style=("--dna-menu-y", format!("{y}px"))
                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                    match event.key().as_str() {
                        "ArrowDown" => worksheet_menu::focus_beside(CHOOSER, true),
                        "ArrowUp" => worksheet_menu::focus_beside(CHOOSER, false),
                        // The row that has the keys is a button, which the browser clicks.
                        "Enter" | " " => {
                            event.stop_propagation();
                            return;
                        }
                        "Escape" => {
                            open.set(None);
                            to_worksheet();
                        }
                        _ => return,
                    }
                    event.prevent_default();
                    event.stop_propagation();
                }>
                {menu_form::drawn(rows.into(), toggle)}
            </div>
        }
    })
}

const CHOOSER: &str = "[data-dnacalc='status-chooser']";

/// Gives the keys back to the stage, which passes them to its worksheet.
fn to_worksheet() {
    if let Some(stage) = document().query_selector(".dna-book-stage").ok().flatten()
        .and_then(|stage| stage.dyn_into::<leptos::web_sys::HtmlElement>().ok())
    {
        let _ = stage.focus();
    }
}

/// The active sheet's geometry, and what may change its view.
#[derive(Clone, Copy)]
struct SheetSettings(Session);

impl SheetSettings {
    fn geometry(self) -> Option<calc_skin::WorksheetGeometry> {
        match self.0.worksheet_geometry() {
            Live::Ready(answer) => Some(answer.body),
            _ => None,
        }
    }

    fn target(self) -> Option<(WorkbookId, Sheet)> {
        Some((self.0.stamp()?.workbook, self.0.active().map(|at| Sheet(at.0, at.1))?))
    }

    fn usable(self) -> bool {
        self.target().is_some() && self.geometry().is_some() && !self.0.mode().editing()
            && !self.0.summary().is_some_and(|book| book.capabilities.read_only)
    }

    fn percent(self) -> u16 {
        self.geometry().map_or(100, |g| g.zoom)
    }

    fn zoom(self, percent: u16) {
        if let Some((workbook, sheet)) = self.target() {
            self.0.operate(Operation::SetWorksheetZoom { workbook, sheet, percent }, None);
        }
    }

    fn zoom_text(self) -> Option<String> {
        self.geometry().map(|g| format!("{}%", g.zoom))
    }
}

/// Normal, Page Layout and Page Break Preview.
pub(super) fn sheet_views(session: Session) -> impl IntoView {
    let sheet = SheetSettings(session);
    let mode = move || sheet.geometry().and_then(|g| g.view_mode).unwrap_or(SheetViewMode::Normal);
    let button = move |id: &'static str, label: &'static str, wanted: SheetViewMode| view! {
        <button type="button" class="dna-book-view-mode" data-dnacalc="view-mode" data-mode=id
            aria-label=label title=label aria-pressed=move || (mode() == wanted).to_string()
            disabled=move || !sheet.usable()
            on:click=move |_| if let Some((workbook, sheet)) = sheet.target() {
                session.operate(Operation::SetSheetView { workbook, sheet, mode: wanted }, None);
            }>
        </button>
    };
    view! {
        <span class="dna-book-views" data-dnacalc="view-modes">
            {button("normal", "Normal", SheetViewMode::Normal)}
            {button("page-layout", "Page Layout", SheetViewMode::PageLayout)}
            {button("page-break-preview", "Page Break Preview", SheetViewMode::PageBreakPreview)}
        </span>
    }
}

/// The zoom slider with its minus and plus, which move to the next multiple of 10% as Excel's do.
pub(super) fn zoom_slider(session: Session) -> impl IntoView {
    let sheet = SheetSettings(session);
    view! {
        <span class="dna-book-zoom-slider" data-dnacalc="zoom-slider">
            <button type="button" data-dnacalc="zoom-out" aria-label="Zoom Out" title="Zoom Out"
                disabled=move || { !sheet.usable() || sheet.percent() <= 10 }
                on:click=move |_| sheet.zoom(zoom_step(sheet.percent(), false))>"−"</button>
            <input type="range" min="0" max="200" step="1" aria-label="Zoom" data-dnacalc="zoom-range"
                data-dna-action-field
                disabled=move || !sheet.usable()
                prop:value=move || slider_position(sheet.percent()).to_string()
                on:change=move |event| {
                    if let Ok(position) = event_target_value(&event).parse::<u16>() {
                        sheet.zoom(slider_percent(position));
                    }
                } />
            <button type="button" data-dnacalc="zoom-in" aria-label="Zoom In" title="Zoom In"
                disabled=move || { !sheet.usable() || sheet.percent() >= 400 }
                on:click=move |_| sheet.zoom(zoom_step(sheet.percent(), true))>"+"</button>
        </span>
    }
}

pub(super) fn zoom_button(session: Session) -> impl IntoView {
    let sheet = SheetSettings(session);
    view! {
        <button type="button" data-dnacalc="zoom" data-dna-action-field title="Worksheet zoom"
            hidden=move || session.active().is_none()
            disabled=move || sheet.geometry().is_none()
            on:click=move |_| { let _ = session.command(dna_kit::dialogs::zoom::COMMAND); }>
            {move || sheet.zoom_text()}
        </button>
    }
}

pub(super) fn zoom_level(session: Session) -> impl IntoView {
    view! { <span data-dnacalc="zoom" title="Worksheet zoom">{move || SheetSettings(session).zoom_text()}</span> }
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
