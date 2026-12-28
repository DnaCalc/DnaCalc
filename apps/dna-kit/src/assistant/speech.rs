//! Speech into the chat, only where the browser recognizes it on this computer. The ordinary recognition of a
//! browser may send the sound to its maker, so it is never started.
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use leptos::web_sys::js_sys::{Array, Function, Object, Promise, Reflect};

const NOT_HERE: &str = "This browser cannot recognize speech on this computer. DNA Calc does not send your voice to a service.";

/// WebView2 has not been tried, and a Chromium without the speech service ends the page when it is asked.
const NOT_IN_APP: &str = "Speech has not been tried in the Windows app yet.";

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    /// Nothing has been asked of the browser's speech service: it is asked when the person first wants to speak.
    Unasked,
    Asking,
    Unavailable(&'static str),
    /// The browser can fetch the language first, when the person asks for it.
    NeedsLanguage,
    Fetching,
    Ready,
    Listening,
}

#[derive(Clone, Copy)]
pub(super) struct Microphone {
    state: RwSignal<State>,
    /// What went wrong the last time.
    fault: RwSignal<Option<String>>,
    draft: RwSignal<String>,
    heard: StoredValue<Box<dyn Fn(String)>, LocalStorage>,
    /// The recognition that runs and the functions it calls.
    running: StoredValue<Option<(Object, Vec<Closure<dyn FnMut(JsValue)>>)>, LocalStorage>,
}

fn get(object: &JsValue, name: &str) -> Option<JsValue> {
    Reflect::get(object, &name.into()).ok().filter(|value| !value.is_undefined() && !value.is_null())
}

fn call(object: &JsValue, name: &str, argument: Option<&JsValue>) -> Result<JsValue, JsValue> {
    let function: Function = Reflect::get(object, &name.into())?.dyn_into()?;
    match argument {
        Some(argument) => function.call1(object, argument),
        None => function.call0(object),
    }
}

fn set(object: &JsValue, name: &str, value: impl Into<JsValue>) {
    let _ = Reflect::set(object, &name.into(), &value.into());
}

fn in_app() -> bool {
    leptos::web_sys::window().and_then(|window| get(&get(&window, "chrome")?, "webview")).is_some()
}

/// The browser's recognition, where it can be told to stay on this computer.
fn recognition() -> Option<JsValue> {
    let window: JsValue = leptos::web_sys::window()?.into();
    let class = get(&window, "SpeechRecognition").or_else(|| get(&window, "webkitSpeechRecognition"))?;
    let local = Reflect::has(&get(&class, "prototype")?, &"processLocally".into()).unwrap_or(false);
    (local && get(&class, "available").is_some() && get(&class, "install").is_some()).then_some(class)
}

fn language() -> String {
    leptos::web_sys::window()
        .and_then(|window| get(&get(&window, "navigator")?, "language")?.as_string())
        .unwrap_or_else(|| "en-US".into())
}

fn options() -> JsValue {
    let options = Object::new();
    set(&options, "langs", Array::of1(&language().into()));
    set(&options, "processLocally", true);
    options.into()
}

/// Asks the class and gives what its promise gives, or `None` when it fails.
fn ask(class: &JsValue, name: &str, then: impl Fn(Option<JsValue>) + Clone + 'static) {
    let promise = call(class, name, Some(&options())).ok().map(|answer| Promise::resolve(&answer));
    let Some(promise) = promise else { return then(None) };
    let failed = then.clone();
    let (done, failed) = (Closure::once_into_js(move |value: JsValue| then(Some(value))), Closure::once_into_js(move |_: JsValue| failed(None)));
    let _ = Reflect::get(&promise, &"then".into()).and_then(JsCast::dyn_into::<Function>)
        .and_then(|next| next.call2(&promise, &done, &failed));
}

impl Microphone {
    pub(super) fn new(draft: RwSignal<String>, heard: impl Fn(String) + 'static) -> Self {
        let microphone = Self {
            state: RwSignal::new(State::Unasked), fault: RwSignal::new(None), draft,
            heard: StoredValue::new_local(Box::new(heard)), running: StoredValue::new_local(None),
        };
        if cfg!(target_arch = "wasm32") {
            if in_app() {
                microphone.state.set(State::Unavailable(NOT_IN_APP));
            } else if recognition().is_none() {
                microphone.state.set(State::Unavailable(NOT_HERE));
            }
            on_cleanup(move || microphone.stop("abort"));
        } else {
            microphone.state.set(State::Unavailable(NOT_HERE));
        }
        microphone
    }

    pub(super) fn listening(self) -> bool {
        self.state.with(|state| *state == State::Listening)
    }

    /// Asks whether the language is here, and listens when it is.
    fn look(self) {
        self.state.set(State::Asking);
        let Some(class) = recognition() else { return self.state.set(State::Unavailable(NOT_HERE)) };
        ask(&class, "available", move |answer| {
            let state = match answer.and_then(|answer| answer.as_string()).as_deref() {
                Some("available") => State::Ready,
                Some("downloadable" | "downloading") => State::NeedsLanguage,
                _ => State::Unavailable("This browser cannot recognize your language on this computer."),
            };
            let ready = state == State::Ready;
            if self.state.try_set(state).is_none() && ready {
                self.listen();
            }
        });
    }

    fn press(self) {
        self.fault.set(None);
        match self.state.get_untracked() {
            State::Unasked => self.look(),
            State::Ready => self.listen(),
            State::Listening => self.stop("stop"),
            State::NeedsLanguage => {
                let Some(class) = recognition() else { return };
                self.state.set(State::Fetching);
                ask(&class, "install", move |answer| {
                    let came = answer.and_then(|answer| answer.as_bool()) == Some(true);
                    if self.state.try_set(if came { State::Ready } else { State::NeedsLanguage }).is_none() && !came {
                        let _ = self.fault.try_set(Some("The language could not be downloaded.".into()));
                    }
                });
            }
            State::Asking | State::Fetching | State::Unavailable(_) => {}
        }
    }

    fn stop(self, how: &str) {
        self.running.try_with_value(|running| {
            if let Some((recognition, _)) = running {
                let _ = call(recognition, how, None);
            }
        });
    }

    fn listen(self) {
        let started = recognition()
            .and_then(|class| Reflect::construct(class.unchecked_ref::<Function>(), &Array::new()).ok())
            .filter(JsValue::is_object)
            .map(JsCast::unchecked_into::<Object>);
        let Some(recognition) = started else { return self.state.set(State::Unavailable(NOT_HERE)) };
        set(&recognition, "lang", language());
        set(&recognition, "processLocally", true);
        set(&recognition, "interimResults", true);
        // Without this the browser could still use its maker's service.
        if get(&recognition, "processLocally").and_then(|local| local.as_bool()) != Some(true) {
            return self.state.set(State::Unavailable(NOT_HERE));
        }
        let result = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
            let last = get(&event, "results").and_then(|results| {
                let count = get(&results, "length")?.as_f64()? as u32;
                Reflect::get_u32(&results, count.checked_sub(1)?).ok()
            });
            let Some(last) = last else { return };
            let text = Reflect::get_u32(&last, 0).ok().and_then(|best| get(&best, "transcript")?.as_string()).unwrap_or_default();
            if get(&last, "isFinal").and_then(|done| done.as_bool()) == Some(true) {
                self.heard.try_with_value(|heard| heard(text));
            } else {
                let _ = self.draft.try_set(text);
            }
        });
        let error = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
            let why = get(&event, "error").and_then(|error| error.as_string()).unwrap_or_default();
            let _ = self.fault.try_set(match why.as_str() {
                "aborted" => None,
                "no-speech" => Some("Nothing was heard.".into()),
                "not-allowed" | "service-not-allowed" => Some("The browser does not let this page use the microphone.".into()),
                "audio-capture" => Some("No microphone was found.".into()),
                _ => Some(format!("Speech recognition stopped ({why}).")),
            });
        });
        let end = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| {
            let _ = self.state.try_set(State::Ready);
        });
        set(&recognition, "onresult", result.as_ref().clone());
        set(&recognition, "onerror", error.as_ref().clone());
        set(&recognition, "onend", end.as_ref().clone());
        let running = call(&recognition, "start", None).is_ok();
        self.running.set_value(Some((recognition, vec![result, error, end])));
        if running {
            self.state.set(State::Listening);
        } else {
            self.fault.set(Some("Speech recognition did not start.".into()));
        }
    }

    pub(super) fn button(self) -> impl IntoView {
        let words = move || self.state.with(|state| match state {
            State::NeedsLanguage => "Download speech for your language",
            State::Fetching => "Downloading…",
            State::Listening => "Stop listening",
            _ => "Speak",
        });
        let reason = move || self.state.with(|state| match state {
            State::Unavailable(reason) => Some(*reason),
            _ => None,
        });
        view! {
            <button type="button" data-dnacalc="chat-microphone" aria-pressed=move || self.listening().to_string()
                disabled=move || self.state.with(|state| matches!(state, State::Asking | State::Fetching | State::Unavailable(_)))
                title=move || reason().unwrap_or("Speech is recognized on this computer") on:click=move |_| self.press()>{words}</button>
            <small data-dnacalc="chat-microphone-note" role="status">{move || self.fault.get().or_else(|| reason().map(str::to_owned))}</small>
        }
    }
}
