//! A side panel as a form of CalcForms: a heading with a Close button and below it what the owner places. The
//! form is as wide as the panel. One that is higher than the panel scrolls.

use crate::Session;
pub use dna_forms::{Choose, Control, Event, Kind, Place, Value};
use dna_forms::{Form, FormView, Handle};
use crate::Focus;
pub use dna_skin_runtime::commands::KeyInput;
use leptos::{prelude::*, wasm_bindgen::{JsCast, closure::Closure}, web_sys};

/// Points in a pixel of the page.
const POINT: f64 = 0.75;
/// The room around what a panel holds, and what the heading takes.
pub const EDGE: f64 = 6.0;
const HEADING: f64 = 24.0;
const CLOSE: &str = "close";

/// What stays the same while a panel is open.
pub struct Pane {
    /// Its name for tests, keys and styles.
    pub component: &'static str,
    pub title: &'static str,
    pub close: Callback<()>,
}

/// The room below the heading, in points. `height` is what the panel can show without scrolling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

pub fn mark(name: &str, value: impl Into<String>) -> (String, String) {
    (name.into(), value.into())
}

/// The mark of a text that can be clicked: the click comes as [`Event::Pressed`] with this id.
pub const PRESS: &str = "data-press";

/// A line of text over the whole width, as high as it needs, below `top`.
pub fn words(id: &str, text: impl Into<String>, room: Room, top: f64) -> Control {
    let caption = text.into();
    let height = dna_forms::text_size(&caption, false, Some(room.width)).1.max(12.0);
    Control { caption, ..Control::new(id, Kind::Label { wrap: true }, Place { x: room.left, y: top, w: room.width, h: height }) }
}

fn heading(pane: &Pane, width: f64) -> [Control; 2] {
    let title = Control {
        caption: pane.title.to_owned(),
        bold: true,
        ..Control::new("heading", Kind::Label { wrap: false }, Place { x: EDGE, y: EDGE, w: width - 3. * EDGE - 16., h: 13. })
    };
    let close = Control {
        caption: "×".to_owned(),
        marks: vec![mark("data-dnacalc", format!("{}-close", pane.component)), mark("aria-label", format!("Close {}", pane.title))],
        ..Control::new(CLOSE, Kind::Button { default: false }, Place { x: width - EDGE - 16., y: 4., w: 16., h: 16. })
    };
    [title, close]
}

/// Draws a panel. `body` places the controls for the room there is; `on_key` is asked before the controls.
pub fn pane(
    session: Session,
    pane: Pane,
    body: impl Fn(Room) -> Vec<Control> + Send + Sync + 'static,
    on_event: impl Fn(Event) + Send + Sync + 'static,
    on_key: impl Fn(&KeyInput, Option<&str>) -> bool + Send + Sync + 'static,
) -> AnyView {
    crate::dialog::canvas::warm_after(std::time::Duration::ZERO, |_| {});
    let ready = Memo::new(|_| dna_forms::ready());
    let element = NodeRef::<leptos::html::Aside>::new();
    let size = watched(element);
    let (component, title, close) = (pane.component, pane.title, pane.close);
    let form = Memo::new(move |_| {
        let (width, height) = size.get();
        let mut controls = Vec::from(heading(&pane, width));
        let room = Room { left: EDGE, top: HEADING, width: (width - 2. * EDGE).max(20.), height: (height - HEADING - EDGE).max(40.) };
        controls.extend(body(room));
        let end = controls.iter().filter(|control| control.parent.is_none()).map(|control| control.place.y + control.place.h);
        let end = end.fold(0., f64::max);
        // Half a line more than the panel shows would make it scroll for nothing.
        let height = if end + EDGE > height { end + EDGE } else { height };
        Form { title: title.to_owned(), width, height, controls }
    });
    let on_event = Callback::new(move |event: Event| match event {
        Event::Pressed { id } if id == CLOSE => close.run(()),
        event => on_event(event),
    });
    let on_key = Callback::new(move |(input, id): (KeyInput, Option<String>)| {
        if input.composing {
            return false;
        }
        if on_key(&input, id.as_deref()) {
            return true;
        }
        // The commands of the window stay in reach.
        let function = input.key.len() > 1 && input.key.starts_with('F');
        let writes = matches!(input.key.as_str(), "a" | "c" | "v" | "x" | "z" | "y");
        (function || (input.ctrl || input.alt) && !input.alt_graph && !writes)
            && session.key_in_component(&input, Focus::Stage, Some(component))
    });
    // A label of the form says nothing about a click on it, but its page element gets it.
    let press = move |event: leptos::ev::MouseEvent| {
        let at = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        let pressed = at.and_then(|at| at.closest(&format!("[{PRESS}]")).ok().flatten()).and_then(|at| at.get_attribute(PRESS));
        if let Some(id) = pressed {
            on_event.run(Event::Pressed { id });
        }
    };
    view! {
        <aside class="dna-form-pane" node_ref=element on:click=press aria-label=title data-dnacalc=component data-dna-key-component=component>
            <Show when=move || ready.get() && size.with(|size| size.0 > 0.)>
                <FormView form=form handle=Handle::default() on_event=on_event on_key=on_key beside=true/>
            </Show>
        </aside>
    }
    .into_any()
}

/// The inside of an element in points, as it is now.
fn watched(element: NodeRef<leptos::html::Aside>) -> RwSignal<(f64, f64)> {
    let size = RwSignal::new((0., 0.));
    let held = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let Some(element) = element.get() else { return };
        let measured = element.clone();
        let measure = move || {
            let now = (f64::from(measured.client_width()) * POINT, f64::from(measured.client_height()) * POINT);
            if size.try_get_untracked().is_some_and(|known| known != now) {
                size.set(now);
            }
        };
        measure();
        // Drawn again in the next frame, outside the observer's own call.
        let measure = Closure::<dyn FnMut()>::new(move || request_animation_frame(measure.clone()));
        if let Ok(observer) = web_sys::ResizeObserver::new(measure.as_ref().unchecked_ref()) {
            observer.observe(&element);
            held.set_value(Some((observer, measure)));
        }
    });
    on_cleanup(move || {
        let _ = held.try_update_value(|held| {
            if let Some((observer, _)) = held.take() {
                observer.disconnect();
            }
        });
    });
    size
}
