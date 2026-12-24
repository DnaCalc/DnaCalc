//! Worksheet scrollbar thumbs report the first moving band while the pointer is held.

use leptos::{
    html::Div,
    leptos_dom::helpers::window_event_listener,
    prelude::*,
    wasm_bindgen::{JsCast, closure::Closure},
    web_sys::ResizeObserver,
};

#[derive(Clone, Copy)]
enum Axis {
    Row,
    Column,
}

/// `viewport` follows the grid's client size, which decides how many rows and columns it draws.
/// The bars show where the body is on the whole sheet ([`super::paging::scroll_bars`]), not
/// inside the window drawn: dragging one draws the window there (dc-necv1).
pub(super) fn layout(
    session: dna_kit::Session,
    grid: NodeRef<Div>,
    content: NodeRef<Div>,
    viewport: RwSignal<(i32, i32)>,
    worksheet: impl IntoView,
) -> impl IntoView {
    observe(grid, content, move |size| {
        if viewport.get_untracked() != size {
            viewport.set(size);
        }
        // The window moves at once, before the next paint. Within the observer's own round that would change the
        // size it is telling about, which the browser reports as an error.
        request_animation_frame(move || {
            if viewport.try_get_untracked().is_some() {
                super::paging::follow(session);
            }
        });
    });

    view! {
        <div class="dna-sheet-scroll-layout">
            {worksheet}
            {thumb(session, Axis::Row, grid)}
            {thumb(session, Axis::Column, grid)}
        </div>
    }
}

/// Calls `resized` with the grid's client size once it is on the page and whenever it or its content has
/// another size.
pub(super) fn observe(grid: NodeRef<Div>, content: NodeRef<Div>, resized: impl Fn((i32, i32)) + Clone + 'static) {
    let observer = StoredValue::new_local(None::<(ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        if let (Some(grid), Some(content)) = (grid.get(), content.get())
            && observer.with_value(Option::is_none)
        {
            let update = {
                let (grid, resized) = (grid.clone(), resized.clone());
                move || resized((grid.client_width(), grid.client_height()))
            };
            update();
            let callback = Closure::<dyn FnMut()>::new(update);
            if let Ok(watch) = ResizeObserver::new(callback.as_ref().unchecked_ref()) {
                watch.observe(&grid);
                watch.observe(&content);
                observer.set_value(Some((watch, callback)));
            }
        }
    });
    on_cleanup(move || {
        observer.with_value(|observer| {
            if let Some((watch, _)) = observer {
                watch.disconnect();
            }
        })
    });
}

fn thumb(session: dna_kit::Session, axis: Axis, grid: NodeRef<Div>) -> impl IntoView {
    let (axis_name, aria_label) = match axis {
        Axis::Row => ("row", "Scroll worksheet rows"),
        Axis::Column => ("column", "Scroll worksheet columns"),
    };
    let (offset, extent) = super::paging::scroll_bars(session);
    let held = RwSignal::new(false);
    let label = RwSignal::new(None::<String>);
    let release = window_event_listener(leptos::ev::pointerup, move |_| {
        if held.try_get_untracked() == Some(true)
            && let Some(grid) = grid.get_untracked()
        {
            let _ = grid.focus();
        }
        if held.try_get_untracked() == Some(true) {
            super::paging::hold(session, false);
        }
        held.try_set(false);
        label.try_set(None);
    });
    let cancel = window_event_listener(leptos::ev::pointercancel, move |_| {
        if held.try_get_untracked() == Some(true) {
            super::paging::hold(session, false);
        }
        held.try_set(false);
        label.try_set(None);
    });
    on_cleanup(move || {
        release.remove();
        cancel.remove();
    });
    let update_label = move || label.set(super::paging::first_band(session, matches!(axis, Axis::Row)));
    let pick = move |pair: (f64, f64)| match axis {
        Axis::Row => pair.1,
        Axis::Column => pair.0,
    };
    let maximum = move || pick(extent.get()).round().max(1.0) as i64;
    let value = move || pick(offset.get()).round().max(0.0) as i64;
    view! {
        <div class="dna-sheet-scrollbar" data-axis=axis_name>
            <input type="range" min="0" step="1" max=maximum prop:value=value
                data-sheet-scroll=axis_name aria-label=aria_label data-dna-action-field
                on:pointerdown=move |event: leptos::ev::PointerEvent| {
                    if event.button() == 0 {
                        held.set(true);
                        super::paging::hold(session, true);
                        update_label();
                    }
                }
                on:input=move |event| {
                    if let Ok(position) = event_target_value(&event).parse::<f64>() {
                        super::paging::scroll_to(session, matches!(axis, Axis::Row), position);
                        if held.get_untracked() {
                            update_label();
                        }
                    }
                } />
            {move || label.get().map(|target| {
                let at = 100.0 * value() as f64 / maximum() as f64;
                view! {
                    <output class="dna-sheet-scroll-tip" data-dnacalc="scroll-thumb-target"
                        style=("--dna-sheet-thumb-position", format!("{at}%"))>
                        {target}
                    </output>
                }
            })}
        </div>
    }
}
