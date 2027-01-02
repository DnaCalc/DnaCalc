//! The page's side of a form: a canvas with CalcForms' drawing and, over it, the elements of
//! `web/own-forms.js` in dna-calc-preview, which send the mouse and the keys here.

use crate::runtime::Board;
use crate::{Event, Form, Look};
use dna_skin_runtime::commands::KeyInput;
use js_sys::{Function, JSON, Object, Reflect};
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

/// Moves the focus in a form that is on the page.
#[derive(Clone, Copy, Debug)]
pub struct Handle {
    wanted: RwSignal<Option<Move>>,
    focused: RwSignal<Option<String>>,
    pressed: RwSignal<Vec<KeyInput>>,
}

#[derive(Clone, Debug, PartialEq)]
enum Move {
    To(String),
    Text(String),
    Caret(String, u32),
    Beside(Option<String>, bool),
}

impl Default for Handle {
    fn default() -> Self {
        Self { wanted: RwSignal::new(None), focused: RwSignal::new(None), pressed: RwSignal::new(Vec::new()) }
    }
}

impl Handle {
    /// Give a control the focus, and the page's focus to the form.
    pub fn focus(self, id: &str) {
        self.wanted.set(Some(Move::To(id.into())));
    }

    /// Give a text field the focus with all of its text chosen, also when it has the focus already.
    pub fn choose_text(self, id: &str) {
        self.wanted.set(Some(Move::Text(id.into())));
    }

    /// Give a text field the focus with the insertion point after this many UTF-16 units of its text.
    pub fn put_caret(self, id: &str, after: u32) {
        self.wanted.set(Some(Move::Caret(id.into(), after)));
    }

    /// Give the focus to the next control after `id`, or the one before it, as the Tab key does.
    /// Without an `id` this is the form's first control, or its last.
    pub fn focus_beside(self, id: Option<&str>, forwards: bool) {
        self.wanted.set(Some(Move::Beside(id.map(Into::into), forwards)));
    }

    /// Keys that were pressed before the form was there, as if they were pressed in it now.
    pub fn press(self, keys: Vec<KeyInput>) {
        self.pressed.update(|pressed| pressed.extend(keys));
    }

    /// The control with the focus. It keeps its last one while the page's focus is elsewhere.
    pub fn focused(self) -> Signal<Option<String>> {
        self.focused.into()
    }
}

/// The number Windows and VBA give a key, or 0.
fn key_code(key: &str) -> u32 {
    let mut letters = key.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) if letter == ' ' || letter.is_ascii_alphanumeric() => letter.to_ascii_uppercase() as u32,
        (Some('F'), Some(_)) => key[1..].parse::<u32>().map_or(0, |number| 111 + number),
        _ => match key {
            "Backspace" => 8,
            "Tab" => 9,
            "Enter" => 13,
            "Escape" => 27,
            "PageUp" => 33,
            "PageDown" => 34,
            "End" => 35,
            "Home" => 36,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            "Insert" => 45,
            "Delete" => 46,
            _ => 0,
        },
    }
}

fn global(name: &str, member: &str) -> Result<(JsValue, Function), String> {
    let object = Reflect::get(&js_sys::global(), &name.into()).map_err(|_| "the page has no window")?;
    let function = Reflect::get(&object, &member.into()).ok().and_then(|found| found.dyn_into().ok());
    function.map(|function| (object, function)).ok_or_else(|| format!("the page has not loaded {name}"))
}

thread_local! {
    /// What the page calls the letters that the text measure knows.
    static TOLD: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn letters_of_page() -> Option<String> {
    let (object, name) = global("__dnacalcCalcForms", "ownLetters").ok()?;
    name.call0(&object).ok()?.as_string()
}

/// The desktop's theme can have another font, or its font has only now been read.
fn follow_letters() {
    let now = letters_of_page();
    if TOLD.with_borrow(|told| told.is_some() && *told != now) {
        #[cfg(target_arch = "wasm32")]
        if let Err(why) = tell_letters() {
            leptos::logging::warn!("{why}");
        } else {
            crate::runtime::letters_changed();
        }
    }
}

/// Tells the text measure how wide the page's letters are.
#[cfg(target_arch = "wasm32")]
pub(crate) fn tell_letters() -> Result<(), String> {
    TOLD.set(letters_of_page());
    let (object, widths) = global("__dnacalcCalcForms", "ownWidths")?;
    let widths = widths.call0(&object).and_then(|widths| JSON::stringify(&widths)).map_err(|error| format!("{error:?}"))?;
    calc_form_drawing::PageLetters::tell(&String::from(widths))
}

/// The page's event that its colors are others now. What is drawn on a canvas doesn't follow the stylesheet by itself.
pub const LOOK_CHANGED: &str = "dnacalc-look";

/// Has everything that is drawn with the page's colors drawn again. Who changes the colors calls this afterwards.
pub fn look_changed() {
    if let (Some(window), Ok(event)) = (web_sys::window(), web_sys::Event::new(LOOK_CHANGED)) {
        let _ = window.dispatch_event(&event);
    }
}

/// The page's colors where it has them.
fn page_look(client: &JsValue) -> Look {
    let read = || {
        let (object, look) = global("__dnacalcOwnForms", "look").ok()?;
        look.call1(&object, client).ok()?.dyn_into::<js_sys::Array>().ok()
    };
    let mut look = Look::default();
    let Some(colors) = read() else { return look };
    let fields = [
        &mut look.ground, &mut look.field, &mut look.ink, &mut look.pale_ink, &mut look.line, &mut look.accent,
        &mut look.ink_on_accent, &mut look.button, &mut look.pressed_button,
    ];
    for (field, color) in fields.into_iter().zip(colors.iter()) {
        if let Some(color) = color.as_f64().filter(|color| *color >= 0.0) {
            *field = color as u32;
        }
    }
    let number = |at: u32| colors.get(at).as_f64();
    if let Some(pixels) = number(9).filter(|pixels| (0.0..3.0).contains(pixels)) {
        look.corner = (pixels * 7.5) as u32;
    }
    for (at, edge) in look.edges.iter_mut().enumerate() {
        *edge = number(10 + at as u32).map_or(-1, |color| color as i32);
    }
    look.letters = crate::runtime::letters();
    look
}

/// Asked about each key before the controls: the key and the control with the focus.
pub type KeyFilter = Callback<(KeyInput, Option<String>), bool>;

thread_local! {
    /// The forms that were shown and may come back, by their names.
    static KEPT: RefCell<BTreeMap<String, Board>> = const { RefCell::new(BTreeMap::new()) };
}

/// The form on the page: the runtime's side and the page's.
struct Live {
    board: Board,
    /// The name under which the board is kept when the form goes.
    keep: Option<String>,
    page: Object,
    client: JsValue,
    /// Keeps the page's way to send alive.
    _send: Closure<dyn Fn(String)>,
}

impl Live {
    fn tell(&self, member: &str, value: Option<&serde_json::Value>) -> Result<(), String> {
        Self::send_to(&self.page, member, value)
    }

    fn send_to(page: &Object, member: &str, value: Option<&serde_json::Value>) -> Result<(), String> {
        let failed = |error: JsValue| format!("{member}: {error:?}");
        let function: Function =
            Reflect::get(page, &member.into()).map_err(failed)?.dyn_into().map_err(failed)?;
        match value {
            Some(value) => function.call1(page, &JSON::parse(&value.to_string()).map_err(failed)?),
            None => function.call0(page),
        }
        .map(drop)
        .map_err(failed)
    }

    /// The page shows the board as it is now. The elements over the canvas follow a change of the drawing: all
    /// that the person does to a control shows in it, and describing a large form takes longer than drawing it.
    fn show(&mut self) -> Result<(), String> {
        let Some(drawing) = self.board.drawing()? else { return Ok(()) };
        self.tell("draw", Some(&drawing))?;
        self.describe()
    }

    fn describe(&self) -> Result<(), String> {
        self.tell("describe", Some(&self.board.described()?))
    }

    /// One message of the page.
    fn take(&mut self, message: &str, on_key: Option<KeyFilter>) -> Result<Vec<Event>, String> {
        let (what, rest) = message.split_once('\t').unwrap_or((message, ""));
        if let Some((id, value)) = (what == "set").then(|| rest.split_once('\t')).flatten() {
            return self.board.enter(id, value);
        }
        if let Some((id, row)) = (what == "mark").then(|| rest.split_once('\t')).flatten() {
            return self.board.mark(id, row.parse().unwrap_or(-1)).map(|()| Vec::new());
        }
        if what == "clipboard" {
            const V: i16 = 86;
            const CTRL: i16 = 2;
            self.board.clipboard(rest)?;
            return self.board.key("keydown", V, CTRL);
        }
        let parts: Vec<&str> = rest.split('\t').collect();
        let part = |at: usize| parts.get(at).copied().unwrap_or_default();
        let number = |at: usize| part(at).parse::<i32>().unwrap_or_default();
        match what {
            "mouse" if matches!(part(0), "mousedown" | "dblclick" | "repeat") => {
                let events = self.board.mouse(part(0), number(1), number(2), number(3) as i16, number(4) as i16)?;
                if let Some(delay) = self.board.repeat_delay()? {
                    self.tell("repeat", Some(&delay.into()))?;
                }
                Ok(events)
            }
            "mouse" => self.board.mouse(part(0), number(1), number(2), number(3) as i16, number(4) as i16),
            "scroll" => self.board.scroll(part(0), number(1)).map(|()| Vec::new()),
            "enter" => self.board.focus(rest),
            "leave" => self.board.leave(),
            "char" => self.board.character(rest),
            "key" => {
                let (kind, code, shift, key) = (part(0), number(1) as i16, number(2), part(3));
                let input = KeyInput {
                    key: key.into(),
                    shift: shift & 1 != 0,
                    ctrl: shift & 2 != 0,
                    alt: shift & 4 != 0,
                    meta: false,
                    alt_graph: part(4) == "1",
                    composing: false,
                };
                let down = kind == "keydown";
                if down && let Some(on_key) = on_key && !self.board.list_open()? {
                    let focused = self.board.focused()?;
                    if on_key.run((input, focused)) {
                        return Ok(Vec::new());
                    }
                }
                let mut events = self.board.key(kind, code, shift as i16)?;
                if down && shift & 6 == 0 && key.chars().count() == 1 {
                    events.extend(self.board.character(key)?);
                }
                Ok(events)
            }
            _ => Ok(Vec::new()),
        }
    }
}

/// Tells the owner of a submenu once the pointer has rested on its row, unless the form has gone.
fn after_rest(live: Rc<RefCell<Live>>, event: Event, on_event: Callback<Event>) {
    const REST: std::time::Duration = std::time::Duration::from_millis(400);
    let live = Rc::downgrade(&live);
    set_timeout(
        move || {
            let Event::Submenu { id, row, .. } = &event else { return };
            let rests = live.upgrade().is_some_and(|live| live.try_borrow().is_ok_and(|live| live.board.is_marked(id, row)));
            if rests {
                on_event.run(event);
            }
        },
        REST,
    );
}

fn copy_to_clipboard(text: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.navigator().clipboard().write_text(text);
    }
}

/// A form on the page. `on_key` is asked first about each key that is pressed in it, with the control that has
/// the focus, and gives whether it took the key.
#[component]
pub fn FormView(
    #[prop(into)] form: Signal<Form>,
    #[prop(optional)] handle: Handle,
    on_event: Callback<Event>,
    #[prop(optional, into)] on_key: Option<KeyFilter>,
    /// The form leaves the focus where it is, except that a click into a field takes it there. The keys at its
    /// other controls are the owner's, as page events.
    #[prop(optional)]
    quiet: bool,
    /// The form stands beside the work, as a side panel does: it opens without the focus, and gives it up when
    /// the page's focus goes elsewhere.
    #[prop(optional)]
    beside: bool,
    /// A name for a large form that comes and goes, as a ribbon's tab does: its controls are kept meanwhile.
    #[prop(optional, into)]
    keep: Option<String>,
) -> impl IntoView {
    let (client, canvas, layer) =
        (NodeRef::<leptos::html::Div>::new(), NodeRef::<leptos::html::Canvas>::new(), NodeRef::<leptos::html::Div>::new());
    let failure = RwSignal::new(None::<String>);
    let live = StoredValue::new_local(None::<Rc<RefCell<Live>>>);
    // Messages that arrive while one is being answered: the owner's answer can move the page's focus.
    let queue = StoredValue::new_local(std::collections::VecDeque::<String>::new());

    let serve = move || {
        let Some(live) = live.try_get_value().flatten() else { return };
        while let Some(message) = queue.try_update_value(|queue| queue.pop_front()).flatten() {
            let (taken, focused, copied) = {
                let Ok(mut live) = live.try_borrow_mut() else {
                    queue.update_value(|queue| queue.push_front(message));
                    return;
                };
                let taken = live.take(&message, on_key).and_then(|events| live.show().map(|()| events));
                (taken, live.board.focused().ok().flatten(), live.board.copied().ok().flatten())
            };
            if let Some(copied) = copied {
                copy_to_clipboard(&copied);
            }
            match taken {
                Ok(events) => {
                    if handle.focused.try_get_untracked().is_some_and(|before| before != focused) {
                        handle.focused.set(focused);
                    }
                    for event in events {
                        match event {
                            Event::Submenu { by_pointer: true, .. } => after_rest(live.clone(), event, on_event),
                            event => on_event.run(event),
                        }
                    }
                }
                Err(message) => failure.set(Some(message)),
            }
            if failure.is_disposed() {
                return;
            }
        }
    };

    let start = move |now: &Form| -> Result<(), String> {
        let (Some(client), Some(canvas), Some(layer)) = (client.get_untracked(), canvas.get_untracked(), layer.get_untracked())
        else {
            return Ok(());
        };
        let look = page_look(&client);
        let kept = keep.as_ref().and_then(|name| KEPT.with_borrow_mut(|kept| kept.remove(name)));
        let mut board = match kept {
            Some(mut board) => {
                board.show_anew();
                board.update(now, look).map(|()| board)?
            }
            None => Board::open(now, look)?,
        };
        if quiet || beside {
            board.leave()?;
        }
        let send = Closure::<dyn Fn(String)>::new(move |message: String| {
            queue.update_value(|queue| queue.push_back(message));
            serve();
        });
        let (object, open) = global("__dnacalcOwnForms", "open")?;
        let args = js_sys::Array::of5(&client, &canvas, &layer, send.as_ref(), &quiet.into());
        args.push(&beside.into());
        let page = open.apply(&object, &args).map_err(|error| format!("{error:?}"))?;
        let mut made = Live { board, keep: keep.clone(), page: page.unchecked_into(), client: client.into(), _send: send };
        made.show()?;
        handle.focused.set(made.board.focused()?);
        live.set_value(Some(Rc::new(RefCell::new(made))));
        Ok(())
    };

    // The page's colors changed (a skin, a view's own look, the desktop's theme), and nothing in the form did.
    let looks = RwSignal::new(0_u32);
    let listener = window_event_listener_untyped(LOOK_CHANGED, move |_| {
        follow_letters();
        looks.update(|looks| *looks += 1);
    });
    on_cleanup(move || listener.remove());
    Effect::new(move |_| {
        looks.track();
        // Mounted: the elements are there.
        if client.get().is_none() || canvas.get().is_none() || layer.get().is_none() {
            return;
        }
        let now = form.get();
        let shown = match live.get_value() {
            None => untrack(|| start(&now)),
            Some(live) => match live.try_borrow_mut() {
                Ok(mut live) => {
                    let look = page_look(&live.client);
                    live.board.update(&now, look).and_then(|()| live.show()).and_then(|()| live.describe())
                }
                Err(_) => Ok(()),
            },
        };
        failure.set(shown.err());
    });
    Effect::new(move |_| {
        let Some(wanted) = handle.wanted.get() else { return };
        let Some(live) = client.get().and_then(|_| live.get_value()) else { return };
        handle.wanted.update_untracked(|wanted| *wanted = None);
        let moved = match live.try_borrow_mut() {
            Ok(mut live) => match &wanted {
                Move::To(id) => live.board.focus(id),
                Move::Text(id) => live.board.choose_text(id),
                Move::Caret(id, after) => live.board.put_caret(id, *after),
                Move::Beside(id, forwards) => live.board.focus_beside(id.as_deref(), *forwards),
            }
            .and_then(|events| live.show().map(|()| (events, live.board.focused().ok().flatten()))),
            Err(_) => return handle.wanted.set(Some(wanted)),
        };
        match moved {
            Ok((events, focused)) => {
                if events.is_empty() {
                    let _ = live.borrow().tell("focus", None);
                }
                handle.focused.set(focused);
                for event in events {
                    on_event.run(event);
                }
            }
            Err(message) => failure.set(Some(message)),
        }
    });
    Effect::new(move |_| {
        let pressed = handle.pressed.get();
        if pressed.is_empty() || client.get().and_then(|_| live.get_value()).is_none() {
            return;
        }
        handle.pressed.update_untracked(Vec::clear);
        for input in pressed {
            let shift = u8::from(input.shift) | u8::from(input.ctrl) << 1 | u8::from(input.alt) << 2;
            let (code, typing) = (key_code(&input.key), u8::from(input.alt_graph));
            queue.update_value(|queue| queue.extend(["keydown", "keyup"].map(|kind| {
                format!("key\t{kind}\t{code}\t{shift}\t{}\t{typing}", input.key)
            })));
        }
        serve();
    });
    on_cleanup(move || {
        if let Some(live) = live.try_update_value(Option::take).flatten()
            && let Ok(live) = Rc::try_unwrap(live)
        {
            let Live { board, keep, page, client, _send } = live.into_inner();
            let _ = Live::send_to(&page, "close", None);
            drop((client, _send));
            if let Some(name) = keep {
                KEPT.with_borrow_mut(|kept| kept.insert(name, board));
            }
        }
    });

    view! {
        <div node_ref=client class="dna-form" style:position="relative">
            <canvas node_ref=canvas aria-hidden="true" style:display="block"></canvas>
            <div node_ref=layer class="dna-form-controls" role="group" tabindex="-1"
                aria-label=move || form.with(|form| form.title.clone())></div>
            {move || failure.get().map(|message| view! { <p role="alert" class="dna-form-failure">{message}</p> })}
        </div>
    }
}
