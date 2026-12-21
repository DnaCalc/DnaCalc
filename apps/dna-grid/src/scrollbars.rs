//! Worksheet scrollbar thumbs report the first moving band while the pointer is held.

use leptos::{
    html::Div,
    leptos_dom::helpers::window_event_listener,
    prelude::*,
    wasm_bindgen::{JsCast, closure::Closure},
    web_sys::{Element, HtmlElement, ResizeObserver},
};

#[derive(Clone, Copy)]
enum Axis {
    Row,
    Column,
}

impl Axis {
    fn target(self, grid: &HtmlElement) -> Option<String> {
        let viewport = grid.get_bounding_client_rect();
        let (mut edge, mut band) = match self {
            Self::Row => {
                let heading = grid.query_selector("thead").ok().flatten()?;
                (
                    heading.get_bounding_client_rect().bottom(),
                    grid.query_selector("tbody")
                        .ok()
                        .flatten()?
                        .first_element_child(),
                )
            }
            Self::Column => {
                let corner = grid.query_selector(".dna-sheet-corner").ok().flatten()?;
                (
                    viewport.left() + corner.get_bounding_client_rect().width(),
                    corner.next_element_sibling(),
                )
            }
        };
        while let Some(element) = band {
            let heading = match self {
                Self::Row => element.first_element_child()?,
                Self::Column => element.clone(),
            };
            let bound = heading.get_bounding_client_rect();
            let (end, pinned) = match self {
                Self::Row => (bound.bottom(), "dna-frozen-row"),
                Self::Column => (bound.right(), "dna-frozen-column"),
            };
            if heading.matches(&format!(".{pinned}")).unwrap_or(false) {
                edge = edge.max(end);
            } else if end > edge + 0.5 {
                return target_label(self, &element);
            }
            band = element.next_element_sibling();
        }
        None
    }
}

fn target_label(axis: Axis, band: &Element) -> Option<String> {
    match axis {
        Axis::Row => Some(format!("Row {}", band.get_attribute("aria-rowindex")?)),
        Axis::Column => Some(format!(
            "Column {}",
            band.get_attribute("data-sheet-column")?
        )),
    }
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
    let observer = StoredValue::new_local(None::<(ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        if let (Some(grid), Some(content)) = (grid.get(), content.get())
            && observer.with_value(Option::is_none)
        {
            let update = {
                let grid = grid.clone();
                move || {
                    let size = (grid.client_width(), grid.client_height());
                    if viewport.get_untracked() != size {
                        viewport.set(size);
                    }
                    super::paging::follow(session);
                }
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

    view! {
        <div class="dna-sheet-scroll-layout">
            {worksheet}
            {thumb(session, Axis::Row, grid)}
            {thumb(session, Axis::Column, grid)}
        </div>
    }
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
        held.try_set(false);
        label.try_set(None);
    });
    let cancel = window_event_listener(leptos::ev::pointercancel, move |_| {
        held.try_set(false);
        label.try_set(None);
    });
    on_cleanup(move || {
        release.remove();
        cancel.remove();
    });
    let update_label = move || label.set(grid.get_untracked().and_then(|grid| axis.target(&grid)));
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
