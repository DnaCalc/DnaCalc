//! Focus Cell: a band over the row and one over the column of the active cell.

use calc_skin::{address, grid::Area};
use dna_kit::{Session, ViewCommand, commands::StateBinding, focus_cell::FocusCell};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};

pub(super) fn command(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> ViewCommand {
    ViewCommand::new(view, "grid.focus-cell", "Focus Cell", &[], move |_| {
        session.local::<FocusCell>().0.update(|on| *on = !*on);
        Ok(())
    })
    .when("mode:ready")
    .state(StateBinding::FocusCell)
}

/// The two bands, over the part of the worksheet that is drawn.
pub(super) fn layer(
    session: Session,
    content: NodeRef<leptos::html::Div>,
    page: Memo<Option<Area>>,
    worksheet: Memo<Option<super::VisibleWorksheet>>,
) -> impl IntoView {
    let on = session.local::<FocusCell>().0;
    // Top and height of the row, left and width of the column.
    let bands = RwSignal::new((None::<(f64, f64)>, None::<(f64, f64)>));
    Effect::new(move |_| {
        if !on.get() {
            if bands.with_untracked(|(row, column)| row.is_some() || column.is_some()) {
                bands.set((None, None));
            }
            return;
        }
        worksheet.track();
        let (Some(at), Some(Area(first, last))) = (session.active(), page.get()) else { return bands.set((None, None)) };
        request_animation_frame(move || {
            let Some(content) = content.try_get_untracked().flatten() else { return };
            // Any cell of the row tells where the row is. A merged one covers more, so the first that is one row high does.
            let measured = |row: u32, column: u32| {
                let name = format!("{}{row}", address::column_letters(column));
                let cell = content.query_selector(&format!("[data-cell='{name}']")).ok().flatten()?
                    .dyn_into::<leptos::web_sys::HtmlElement>().ok()?;
                let size = (f64::from(cell.offset_width()), f64::from(cell.offset_height()));
                super::offset_within(cell, &content).map(|place| (place, size))
            };
            let row = (first.3..=last.3).filter_map(|column| measured(at.2, column))
                .min_by(|a, b| a.1.1.total_cmp(&b.1.1)).map(|((_, top), (_, height))| (top, height));
            let column = (first.2..=last.2).filter_map(|row| measured(row, at.3))
                .min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|((left, _), (width, _))| (left, width));
            let _ = bands.try_set((row, column));
        });
    });
    view! {
        <div class="dna-focus-bands" aria-hidden="true">
            {move || bands.get().0.map(|(top, height)| view! {
                <span class="dna-focus-band" data-focus-band="row" style:top=format!("{top}px") style:height=format!("{height}px") style:left="0" style:right="0"/>
            })}
            {move || bands.get().1.map(|(left, width)| view! {
                <span class="dna-focus-band" data-focus-band="column" style:left=format!("{left}px") style:width=format!("{width}px") style:top="0" style:bottom="0"/>
            })}
        </div>
    }
}
