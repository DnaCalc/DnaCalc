//! The task panes of Office Add-ins, beside the view (UI_PLAN U3.13, dc-o4g6m).
//!
//! The host opens a pane and answers what its page asks of the workbook. The page runs in a sandboxed frame
//! (`office-frame.html`) that has an origin of its own and loads nothing from a network. This draws the frame, gives
//! it the add-in's files with one end of a channel, and passes on what each side posts, without reading it.

use crate::Session;
use crate::pane_place::Dock;
use calc_skin::{Pane, PaneOutcome, SurfaceBody, SurfaceId, SurfaceInput};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use leptos::web_sys::js_sys::{Array, JSON, Reflect, Uint8Array, global};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use web_sys::{HtmlIFrameElement, KeyboardEvent, MessageChannel, MessageEvent, MessagePort, PointerEvent};

/// Points in a CSS pixel.
pub(crate) const POINTS: f64 = 0.75;
const NARROWEST: f64 = 80.0;
const WIDEST: f64 = 1200.0;
/// How far an arrow key moves the pane's edge.
const STEP: f64 = 16.0;

/// The open panes, side by side.
pub fn mount(session: Session) -> impl IntoView {
    let panes = Memo::new(move |_| {
        session.surfaces().into_iter()
            .filter_map(|surface| match surface.body {
                SurfaceBody::Pane(pane) if pane.content.0.starts_with("office:") => Some((surface.id, pane)),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    view! {
        <For each=move || panes.with(|panes| panes.iter().map(|(id, _)| *id).collect::<Vec<_>>()) key=|id| *id
            children=move |id| {
                let of = Memo::new(move |before: Option<&Option<Pane>>| {
                    let now = panes.with(|panes| panes.iter().find(|(open, _)| *open == id).map(|(_, pane)| pane.clone()));
                    now.or_else(|| before.cloned().flatten())
                });
                pane(session, id, of)
            }/>
    }
}

/// The page's end of a pane's channel.
struct Link {
    port: MessagePort,
    /// The frame's end, until the frame takes it.
    other: RefCell<Option<MessagePort>>,
    receive: Closure<dyn FnMut(MessageEvent)>,
}

impl Link {
    /// `None` where a page cannot make one.
    fn new(session: Session, id: SurfaceId) -> Option<Rc<Self>> {
        let channel = MessageChannel::new().ok()?;
        let port = channel.port1();
        let answer = port.clone();
        let receive = Closure::new(move |event: MessageEvent| {
            let data = event.data();
            let Some(text) = JSON::stringify(&data).ok().and_then(|text| text.as_string()) else { return };
            let answer = answer.clone();
            session.surface_input(id, SurfaceInput::Posted(text), move |sent| {
                // A request that did not reach the workbook fails where it was made.
                let asked = Reflect::get(&data, &"id".into()).ok().filter(|id| id.as_f64().is_some());
                if let (Err(why), Some(asked)) = (sent, asked) {
                    let reply = serde_json::json!({ "id": asked.as_f64(), "error": crate::refusal_text(why) });
                    post(&answer, &reply.to_string());
                }
            });
        });
        port.set_onmessage(Some(receive.as_ref().unchecked_ref()));
        Some(Rc::new(Self { port, other: RefCell::new(Some(channel.port2())), receive }))
    }

    fn close(&self) {
        self.port.set_onmessage(None);
        self.port.close();
        let _ = &self.receive;
    }
}

fn post(port: &MessagePort, text: &str) {
    if let Ok(message) = JSON::parse(text) {
        let _ = port.post_message(&message);
    }
}

pub(crate) fn frame_address() -> Option<String> {
    Reflect::get(&global(), &"__dnaOfficeFrame".into()).ok()?.as_string()
}

/// The edge of an add-in's pane. The add-in hears of the new width when the person lets go.
pub(crate) fn edge(session: Session, id: SurfaceId, width: RwSignal<f64>, sizing: RwSignal<Option<(f64, f64)>>) -> impl IntoView {
    let settle = move || session.surface_input(id, SurfaceInput::Pane(PaneOutcome::Resized { size: (width.get_untracked() * POINTS) as f32 }), |_| {});
    pane_edge("office-pane-edge", width, sizing, settle)
}

/// The edge between a pane and the view, which the pointer and the arrow keys move. The pane is the element it
/// stands in. `sizing` is where the pointer took it and how wide the pane was, in CSS pixels; `settle` runs after
/// each finished change.
pub fn pane_edge(
    name: &'static str, width: RwSignal<f64>, sizing: RwSignal<Option<(f64, f64)>>, settle: impl Fn() + Copy + 'static,
) -> impl IntoView {
    edge_of(name, Signal::stored(Dock::Right), width, sizing, settle)
}

/// The same for a pane at any side. `size` is its height at the top and bottom, and its width elsewhere.
pub(crate) fn edge_of(
    name: &'static str, side: Signal<Dock>, size: RwSignal<f64>, sizing: RwSignal<Option<(f64, f64)>>, settle: impl Fn() + Copy + 'static,
) -> impl IntoView {
    let edge = NodeRef::<leptos::html::Div>::new();
    // A narrow window can show the pane narrower than it was asked to be. A change starts from what is seen.
    let seen = move || {
        let asked = size.get_untracked();
        edge.get_untracked().and_then(|edge| edge.parent_element()).map(|pane| pane.get_bounding_client_rect())
            .map(|pane| if side.get_untracked().flat() { pane.height() } else { pane.width() })
            .filter(|seen| *seen > 0.0).map_or(asked, |seen| seen.min(asked))
    };
    let along = move |event: &PointerEvent| f64::from(if side.get_untracked().flat() { event.client_y() } else { event.client_x() });
    // The pane grows to the left at the right, and up at the bottom.
    let back = move || matches!(side.get_untracked(), Dock::Right | Dock::Bottom);
    view! {
        <div class="dna-office-pane-edge" role="separator" aria-orientation=move || if side.get().flat() { "horizontal" } else { "vertical" }
            aria-label=move || if side.get().flat() { "Height of the pane" } else { "Width of the pane" } data-side=move || side.get().name()
            aria-valuenow=move || size.get().round().to_string() aria-valuemin=NARROWEST.to_string()
            aria-valuemax=WIDEST.to_string() tabindex="0" data-dnacalc=name node_ref=edge
            on:pointerdown=move |event: PointerEvent| {
                if let Some(edge) = edge.get_untracked() {
                    let _ = edge.set_pointer_capture(event.pointer_id());
                }
                sizing.set(Some((along(&event), seen())));
            }
            on:pointermove=move |event: PointerEvent| if let Some((from, was)) = sizing.get_untracked() {
                let by = along(&event) - from;
                size.set((was + if back() { -by } else { by }).clamp(NARROWEST, WIDEST));
            }
            on:pointerup=move |_| if sizing.get_untracked().is_some() {
                sizing.set(None);
                settle();
            }
            on:pointercancel=move |_| sizing.set(None)
            on:keydown=move |event: KeyboardEvent| {
                let by = match (event.key().as_str(), side.get_untracked().flat()) {
                    ("ArrowLeft", false) | ("ArrowUp", true) => -STEP,
                    ("ArrowRight", false) | ("ArrowDown", true) => STEP,
                    _ => return,
                };
                event.prevent_default();
                event.stop_propagation();
                size.set((seen() + if back() { -by } else { by }).clamp(NARROWEST, WIDEST));
                settle();
            }></div>
    }
}

fn pane(session: Session, id: SurfaceId, of: Memo<Option<Pane>>) -> AnyView {
    let close = move || session.surface_input(id, SurfaceInput::Closed, |_| {});
    let title = move || of.with(|pane| pane.as_ref().map(|pane| pane.title.clone()));
    let shown = move || of.with(|pane| pane.as_ref().is_some_and(|pane| pane.visible));
    let width = RwSignal::new(untrack(|| of.with(|pane| pane.as_ref().map_or(320.0, |pane| f64::from(pane.size) / POINTS))));
    let failed = RwSignal::new(None::<String>);
    let frame = NodeRef::<leptos::html::Iframe>::new();
    let Some((address, link)) = frame_address().zip(Link::new(session, id)) else {
        return view! {
            <aside class="dna-office-pane" aria-label=title data-dnacalc="office-pane">
                <p role="alert">"This program cannot show an add-in's pane."</p>
                <button type="button" on:click=move |_| close()>"Close"</button>
            </aside>
        }
        .into_any();
    };

    // The frame gets its files once both are there: the empty page, and the files.
    let files = Rc::new(RefCell::new(None::<JsValue>));
    let loads = Rc::new(Cell::new(0u32));
    let give = {
        let (files, link, loads) = (files.clone(), link.clone(), loads.clone());
        move || {
            let Some(element) = frame.get_untracked().filter(|_| loads.get() > 0 && files.borrow().is_some()) else { return };
            let Some(port) = link.other.borrow_mut().take() else { return };
            let message = files.borrow_mut().take().unwrap_or(JsValue::UNDEFINED);
            let element: &HtmlIFrameElement = &element;
            if let Some(window) = element.content_window() {
                let _ = window.post_message_with_transfer(&message, "*", &Array::of1(&port));
            }
        }
    };
    session.pane_content(id, {
        let give = give.clone();
        move |content| match content {
            Ok((content, bytes)) => {
                let text = serde_json::to_string(&content).unwrap_or_default();
                *files.borrow_mut() = Some(Array::of2(&text.into(), &Uint8Array::from(bytes.as_slice()).buffer()).into());
                give();
            }
            Err(why) => {
                failed.try_set(Some(crate::refusal_text(why)));
            }
        }
    });
    let loaded = move |_| {
        loads.set(loads.get() + 1);
        // The empty page, then the add-in's written over it. A third one is a page the add-in went to, and that has
        // no channel.
        if loads.get() > 2 {
            close();
        } else {
            give();
        }
    };
    let link = StoredValue::new_local(link);
    Effect::new(move |_| {
        for text in session.take_pane_posts(id) {
            link.with_value(|link| post(&link.port, &text));
        }
    });
    on_cleanup(move || {
        link.try_with_value(|link| link.close());
    });
    // Each time the host asks for the focus, the pane has another revision.
    let focus = Memo::new(move |_| {
        session.surfaces().into_iter()
            .find(|surface| surface.id == id && matches!(surface.body, SurfaceBody::Pane(Pane { focus: true, visible: true, .. })))
            .map(|surface| surface.revision)
    });
    Effect::new(move |_| {
        if focus.get().is_some() && let Some(element) = frame.get() {
            let _ = element.focus();
        }
    });

    let sizing = RwSignal::new(None::<(f64, f64)>);
    view! {
        <aside class="dna-office-pane" class:is-sizing=move || sizing.get().is_some() aria-label=title
            data-dnacalc="office-pane" hidden=move || !shown() style:width=move || format!("{}px", width.get())>
            {edge(session, id, width, sizing)}
            <header>
                <h2>{title}</h2>
                <button type="button" aria-label="Close the pane" data-dnacalc="office-pane-close" on:click=move |_| close()>"×"</button>
            </header>
            {move || failed.get().map(|why| view! { <p role="alert">{why}</p> })}
            <iframe title=title sandbox="allow-scripts allow-forms" referrerpolicy="no-referrer" src=address node_ref=frame on:load=loaded></iframe>
        </aside>
    }
    .into_any()
}
