//! A side panel as a form of CalcForms: a heading with a Close button and below it what the owner places. The
//! form is as wide as the panel. One that is higher than the panel scrolls.

use crate::Session;
pub use dna_forms::{Choose, Control, Event, Kind, Place, TreeRow, Value};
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
    /// Asked when something that has a [`DRAG`] is dropped on something that has a [`DROP`], with what both say.
    pub dropped: Option<Callback<(String, String)>>,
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
/// The mark of what the pointer can drag to a [`DROP`].
pub const DRAG: &str = "data-drag";
/// The mark of where something that is dragged can be dropped.
pub const DROP: &str = "data-drop";

/// A line of text over the whole width, as high as it needs, below `top`.
pub fn words(id: &str, text: impl Into<String>, room: Room, top: f64) -> Control {
    let caption = text.into();
    let height = dna_forms::text_size(&caption, false, Some(room.width)).1.max(12.0);
    Control { caption, ..Control::new(id, Kind::Label { wrap: true }, Place { x: room.left, y: top, w: room.width, h: height }) }
}

/// Places controls from the top down.
pub struct Column {
    pub width: f64,
    /// The room at both sides, and above the first control.
    pub edge: f64,
    /// Where the next control goes.
    pub top: f64,
    pub controls: Vec<Control>,
}

impl Column {
    pub fn new(width: f64, edge: f64) -> Self {
        Self { width, edge, top: edge, controls: Vec::new() }
    }

    /// A text between `left` and the right edge, as high as it needs. Gives its lower edge.
    pub fn text(&mut self, id: String, text: &str, left: f64, bold: bool, marks: Vec<(String, String)>) -> f64 {
        let width = (self.width - left - self.edge).max(40.);
        let height = dna_forms::text_size(text, bold, Some(width)).1.max(12.);
        self.controls.push(Control {
            caption: text.to_owned(),
            bold,
            marks,
            ..Control::new(id, Kind::Label { wrap: true }, Place { x: left, y: self.top, w: width, h: height })
        });
        self.top + height
    }

    /// The form, which is at least as high as its place and scrolls when it is higher.
    pub fn form(self, title: &str, height: f64) -> Form {
        Form { title: title.into(), width: self.width, height: height.max(self.top), controls: self.controls }
    }
}

/// The id of the field of [`search`].
pub const SEARCH: &str = "search";
/// How much room [`search`] takes.
pub const SEARCH_HEIGHT: f64 = 21.0;

/// A field over the whole width that narrows a list down, below `top`. `name` is for tests.
pub fn search(text: &str, what: &str, name: &str, room: Room, top: f64) -> [Control; 2] {
    const LABEL: f64 = 34.0;
    let label = Control {
        caption: "Search".to_owned(),
        ..Control::new("search label", Kind::Label { wrap: false }, Place { x: room.left, y: top + 3., w: LABEL, h: 12. })
    };
    let field = Control {
        value: Value::Text(text.to_owned()),
        tip: what.to_owned(),
        marks: vec![mark("data-dnacalc", name), mark("aria-label", what)],
        ..Control::new(SEARCH, Kind::Text { lines: false, secret: false, locked: false, most: 0 },
            Place { x: room.left + LABEL, y: top, w: room.width - LABEL, h: 16. })
    };
    [label, field]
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

/// Whether the forms library is there. It is on its way once this was asked.
pub fn ready() -> Memo<bool> {
    crate::dialog::canvas::warm_after(std::time::Duration::ZERO, |_| {});
    Memo::new(|_| dna_forms::ready())
}

/// Draws a panel. `body` places the controls for the room there is; `on_key` is asked before the controls.
pub fn pane(
    session: Session,
    pane: Pane,
    body: impl Fn(Room) -> Vec<Control> + Send + Sync + 'static,
    on_event: impl Fn(Event) + Send + Sync + 'static,
    on_key: impl Fn(&KeyInput, Option<&str>) -> bool + Send + Sync + 'static,
) -> AnyView {
    let ready = ready();
    let element = NodeRef::<leptos::html::Aside>::new();
    let size = watched(element);
    let (component, title, close, dropped) = (pane.component, pane.title, pane.close, pane.dropped);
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
    let dragging = dropped.map_or_else(|| RwSignal::new(None).read_only(), drags);
    view! {
        <aside class="dna-form-pane" data-dragging=move || dragging.get().map(|_| "true") node_ref=element on:click=press aria-label=title data-dnacalc=component data-dna-key-component=component>
            <Show when=move || ready.get() && size.with(|size| size.0 > 0.)>
                <FormView form=form handle=Handle::default() on_event=on_event on_key=on_key beside=true/>
            </Show>
        </aside>
    }
    .into_any()
}

/// What the pointer drags, as its [`DRAG`] says. It is dragged once the pointer has gone a little way with it.
fn drags(dropped: Callback<(String, String)>) -> ReadSignal<Option<String>> {
    const FAR: i32 = 4;
    let pressed = StoredValue::new(None::<(String, i32, i32)>);
    let (dragged, drag) = signal(None::<String>);
    let marked = |element: Option<web_sys::Element>, name: &str| {
        element.and_then(|element| element.closest(&format!("[{name}]")).ok().flatten()).and_then(|element| element.get_attribute(name))
    };
    let down = window_event_listener(leptos::ev::pointerdown, move |event| {
        let what = marked(event.target().and_then(|target| target.dyn_into().ok()), DRAG);
        pressed.set_value(what.filter(|_| event.button() == 0).map(|what| (what, event.client_x(), event.client_y())));
    });
    let over = window_event_listener(leptos::ev::pointermove, move |event| {
        if event.buttons() & 1 == 0 {
            pressed.set_value(None);
            if dragged.with_untracked(Option::is_some) {
                drag.set(None);
            }
        } else if dragged.with_untracked(Option::is_none) {
            let far = |held: &(String, i32, i32)| (event.client_x() - held.1).abs().max((event.client_y() - held.2).abs()) >= FAR;
            if let Some((what, ..)) = pressed.get_value().filter(far) {
                drag.set(Some(what));
            }
        }
    });
    let up = window_event_listener(leptos::ev::pointerup, move |event| {
        pressed.set_value(None);
        let Some(what) = dragged.get_untracked() else { return };
        drag.set(None);
        let under = document().element_from_point(event.client_x() as f32, event.client_y() as f32);
        // Dropped where it stands, it stays there.
        if marked(under.clone(), DRAG).is_some_and(|own| own == what) {
            return;
        }
        if let Some(to) = marked(under, DROP) {
            dropped.run((what, to));
        }
    });
    on_cleanup(move || {
        down.remove();
        over.remove();
        up.remove();
    });
    dragged
}

/// The inside of an element in points, as it is now.
pub fn watched<E>(element: NodeRef<E>) -> RwSignal<(f64, f64)>
where
    E: leptos::tachys::html::element::ElementType + 'static,
    E::Output: JsCast + Clone + 'static,
{
    let size = RwSignal::new((0., 0.));
    let held = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let Some(element) = element.get() else { return };
        let element: web_sys::Element = element.unchecked_into();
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
