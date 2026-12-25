//! The task panes in which the commands of C API add-ins show forms (`xlDnaPane`).
//!
//! A form and what the person does in it are JSON text that `apps/dna-forms/src/wire.rs` defines and nothing here
//! reads. The page posts `{"ready": true}` when it can show a form, and then what the person did, numbered from 1.
//! It gets the form with the number of the last thing that the add-in knew of when it made it, so that it can
//! leave aside a form that is behind what the person has typed since.
//!
//! A form that begins with "html:" is a web page, which the pane shows in a sandboxed frame. One that begins with
//! "message:" is JSON for the web page that the pane shows already, and is not kept. "web#id:" is the web page of
//! one control of the form, "message#id:" is for that one, and "place:" says where the pane is (xlcall.h).
//!
//! A form after "dialog:" is a dialog box over the window: the same surface, but modal. What stands after "box:" is a
//! message box, which has one answer and closes with it.

use crate::surfaces::{SurfaceOutcome, SurfaceSpec};
use crate::{SkinHost, State};
use calc_host::c_api_macros::{AddinPanes, PaneRequest};
use calc_skin::{
    ContentHandle, MsgBoxButtons, MsgBoxIcon, Pane, PaneSide, Prompt, SurfaceAnswer, SurfaceBody, SurfaceId, SurfaceInput, SurfaceOwner,
    SurfacePatch,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// A pane's width before the person changes it, in points.
const WIDTH: f32 = 220.0;
/// What the add-in is told when its pane was closed, but not by itself.
const CLOSED: &str = r#"{"event":"closed"}"#;

#[derive(Default)]
pub(crate) struct FormPanes {
    addins: BTreeMap<String, Rc<AddinPanes>>,
    open: BTreeMap<SurfaceId, FormPane>,
}

struct FormPane {
    addin: String,
    /// With its last form, or none where the add-in has only said where the pane is.
    shown: PaneRequest,
    /// The web pages of the form's controls, by "id".
    webs: BTreeMap<String, String>,
    /// What the add-in or the person last said of the pane's place. With one, a pane the person closes is only hidden.
    place: Option<Map<String, Value>>,
}

/// Whose panes the program's own windows fill ([`SkinHost::show_native_pane`]). No add-in is called so.
const NATIVE: &str = "native:";

/// What a request says beside a form.
enum Part<'a> {
    Form,
    Message,
    Web(&'a str),
    Place(&'a str),
}

fn part(form: &str) -> Part<'_> {
    match form.split_once(':') {
        Some(("message", _)) => Part::Message,
        Some(("place", place)) => Part::Place(place),
        Some((head, _)) if head.starts_with("message#") => Part::Message,
        Some((head, _)) if head.starts_with("web#") => Part::Web(&head[4..]),
        _ => Part::Form,
    }
}

impl FormPane {
    fn move_to(&mut self, change: &Value) {
        let Some(change) = change.as_object() else { return };
        let known = ["visible", "dock", "width", "height", "restrict"];
        let change = change.iter().filter(|(name, _)| known.contains(&name.as_str()));
        self.place.get_or_insert_default().extend(change.map(|(name, value)| (name.clone(), value.clone())));
    }

    fn placed(&self) -> Option<String> {
        self.place.as_ref().map(|place| json!({ "place": place }).to_string())
    }
}

/// What the page posts.
#[derive(Deserialize)]
#[serde(untagged)]
enum Posted {
    Ready { ready: bool },
    Event { number: u64, event: Value },
}

fn form(shown: &PaneRequest, seen: u64) -> String {
    let form = shown.form.as_deref().map(|form| form.strip_prefix(DIALOG).unwrap_or(form));
    json!({ "form": form, "seen": seen }).to_string()
}

const DIALOG: &str = "dialog:";
const BOX: &str = "box:";

/// A message box, as an add-in writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageBox {
    text: String,
    title: Option<String>,
    buttons: Option<MsgBoxButtons>,
    icon: Option<MsgBoxIcon>,
    /// The default button, counted from 1.
    default: Option<u8>,
}

impl State {
    pub(crate) fn addin_panes(&mut self, addin: &str) -> Rc<AddinPanes> {
        self.form_panes.addins.entry(addin.into()).or_default().clone()
    }

    /// The add-in hears that its pane is gone, in the command that it hears everything else in.
    fn closed_by_person(&mut self, id: SurfaceId) {
        let Some(pane) = self.form_panes.open.remove(&id) else { return };
        let panes = self.addin_panes(&pane.addin);
        panes.restart(&pane.shown.name);
        if pane.addin == NATIVE {
            return;
        }
        // An add-in that is gone too has no command, and needs to hear nothing.
        self.tell_addin(&pane.addin, &pane.shown, CLOSED.to_owned());
    }

    /// The add-in hears `event` about something of its own that is no pane, or no longer one.
    fn tell_addin(&mut self, addin: &str, shown: &PaneRequest, event: String) {
        let Some(desk) = self.addins.clone() else { return };
        if desk.ask_run(addin.into(), shown.command.clone(), self.stamp().workbook).is_ok() {
            self.addin_panes(addin).tell(&shown.name, 0, event);
        }
    }

    fn forget_form_pane(&mut self, id: SurfaceId) {
        if let Some(pane) = self.form_panes.open.remove(&id) {
            self.addin_panes(&pane.addin).restart(&pane.shown.name);
        }
    }
}

/// Take what the page of the pane `id` posted.
fn take(state: &Weak<RefCell<State>>, id: SurfaceId, text: &str) {
    let Some(state) = state.upgrade() else { return };
    let mut state = state.borrow_mut();
    let state = &mut *state;
    let Some(pane) = state.form_panes.open.get_mut(&id) else { return };
    let panes = &state.form_panes.addins[&pane.addin];
    match serde_json::from_str(text) {
        Ok(Posted::Ready { ready: true }) => {
            panes.restart(&pane.shown.name);
            let webs = pane.webs.values().map(|web| json!({ "form": web, "seen": 0 }).to_string());
            let posts: Vec<_> = pane.placed().into_iter().chain(webs).chain(pane.shown.form.as_ref().map(|_| form(&pane.shown, 0))).collect();
            for text in posts {
                state.surfaces.post(id, text);
            }
        }
        Ok(Posted::Event { number, event }) => {
            if event["event"] == "placed" {
                pane.move_to(&event);
            }
            // A text goes to the add-in as it is, and anything else as JSON.
            let event = event.as_str().map_or_else(|| event.to_string(), str::to_owned);
            panes.tell(&pane.shown.name, number, event);
            if pane.addin == NATIVE {
                return;
            }
            let (addin, command) = (pane.addin.clone(), pane.shown.command.clone());
            let workbook = state.stamp().workbook;
            let asked = state.addins.as_ref().map(|desk| desk.ask_run(addin, command, workbook));
            if let Some(Err(why)) = asked {
                state.surfaces.post(id, json!({ "error": why }).to_string());
            }
        }
        _ => {}
    }
}

impl SkinHost {
    /// Show the frame of the pane `name`, which a window of the program fills, or move it: `place` is as after "place:"
    /// (xlcall.h). The page tells where the window goes as {"event":"native","rect":[left,top,width,height]} in pixels,
    /// without a "rect" while it can't be seen. Whether there is a page to show it.
    pub fn show_native_pane(&self, name: &str, title: &str, place: &Value) -> bool {
        self.ask_native(name, title, Some(format!("place:{place}")));
        self.ask_native(name, title, Some(NATIVE.into()));
        self.shows_native_pane(name)
    }

    pub fn hide_native_pane(&self, name: &str) {
        self.ask_native(name, "", None);
    }

    pub fn shows_native_pane(&self, name: &str) -> bool {
        self.state.borrow().form_panes.open.values().any(|pane| pane.addin == NATIVE && pane.shown.name == name)
    }

    /// The next thing that the page told of this pane.
    pub fn native_pane_event(&self, name: &str) -> Option<String> {
        self.state.borrow_mut().addin_panes(NATIVE).next_event(name)
    }

    fn ask_native(&self, name: &str, title: &str, form: Option<String>) {
        let panes = self.state.borrow_mut().addin_panes(NATIVE);
        panes.ask(PaneRequest { name: name.into(), title: title.into(), form, command: String::new(), seen: 0 });
        self.show_form_panes(NATIVE, &panes);
    }

    /// Show, change and close the panes that a command of `addin` asked for.
    pub(crate) fn show_form_panes(&self, addin: &str, panes: &AddinPanes) {
        for request in panes.take_requests() {
            if let Some(asked) = request.form.as_ref().and_then(|form| form.strip_prefix(BOX)) {
                self.show_message_box(addin, asked, &request);
                continue;
            }
            let mut state = self.state.borrow_mut();
            let part = request.form.as_deref().map_or(Part::Form, part);
            let mut open = state.form_panes.open.iter_mut();
            let open = open.find(|(_, pane)| pane.addin == addin && pane.shown.name == request.name).map(|(id, pane)| {
                let renamed = pane.shown.title != request.title;
                let before = std::mem::replace(&mut pane.shown, request.clone());
                if !matches!(part, Part::Form) {
                    pane.shown.form = before.form;
                }
                match (&part, &request.form) {
                    (Part::Web(id), Some(form)) => {
                        pane.webs.insert((*id).to_owned(), form.clone());
                    }
                    (Part::Place(place), _) => pane.move_to(&serde_json::from_str(place).unwrap_or_default()),
                    _ => {}
                }
                (*id, renamed, pane.placed())
            });
            match (open, request.form.is_some()) {
                (Some((id, renamed, placed)), true) => {
                    let place = matches!(part, Part::Place(_)).then_some(placed).flatten();
                    let text = place.unwrap_or_else(|| form(&request, request.seen));
                    state.surfaces.post(id, text);
                    drop(state);
                    if renamed {
                        let title = SurfacePatch::Pane { title: Some(request.title), size: None, visible: None, focus: None };
                        // The pane was open a moment ago, and its name is all that could be lost.
                        let _ = self.update_surface(id, title);
                    }
                }
                (Some((id, ..)), false) => {
                    state.surfaces.withdraw(id);
                    state.forget_form_pane(id);
                }
                // The person has closed the web page that this was for.
                (None, true) if matches!(part, Part::Message) => {}
                (None, true) => {
                    drop(state);
                    self.open_form_pane(addin, request);
                }
                (None, false) => {}
            }
        }
    }

    fn show_message_box(&self, addin: &str, asked: &str, shown: &PaneRequest) {
        let mut state = self.state.borrow_mut();
        let MessageBox { text, title, buttons, icon, default } = match serde_json::from_str(asked) {
            Ok(asked) => asked,
            Err(why) => {
                let text = format!("The add-in's message can't be shown: {why}");
                MessageBox { text, title: None, buttons: None, icon: Some(MsgBoxIcon::Critical), default: None }
            }
        };
        let buttons = buttons.unwrap_or(MsgBoxButtons::Ok);
        let prompt = Prompt::MsgBox { title, text, buttons, icon, default_button: default.unwrap_or(1), help: None };
        let spec = SurfaceSpec {
            connection: None,
            parent: None,
            owner: SurfaceOwner::Provider { provider: addin.into() },
            modal: true,
            body: SurfaceBody::Prompt(prompt),
        };
        let results = buttons.results();
        // What closing the box stands for, as in Windows.
        let closed = if results.contains(&2) { 2 } else { results[0] };
        let answer = |button: i32| json!({ "event": "answered", "button": button }).to_string();
        let ended = {
            let (state, addin, shown) = (Rc::downgrade(&self.state), addin.to_owned(), shown.clone());
            Box::new(move |outcome| {
                let button = match outcome {
                    SurfaceOutcome::Answered(SurfaceAnswer::Button(button)) => button,
                    _ => closed,
                };
                if let Some(state) = state.upgrade() {
                    state.borrow_mut().tell_addin(&addin, &shown, answer(button));
                }
            })
        };
        // Without a page to show it there is nobody to answer, and the add-in does not wait for ever.
        if state.open_surface(spec, ended).is_err() {
            state.tell_addin(addin, shown, answer(closed));
        }
    }

    fn open_form_pane(&self, addin: &str, shown: PaneRequest) {
        let modal = shown.form.as_ref().is_some_and(|form| form.starts_with(DIALOG));
        let mut open = FormPane { addin: addin.into(), shown, webs: BTreeMap::new(), place: None };
        match open.shown.form.as_deref().map(part) {
            Some(Part::Web(id)) => {
                let id = id.to_owned();
                open.webs.extend(open.shown.form.take().map(|form| (id, form)));
            }
            Some(Part::Place(place)) => {
                let place = serde_json::from_str(place).unwrap_or_default();
                open.shown.form = None;
                // Until the add-in shows it, it is out of sight.
                open.move_to(&json!({ "visible": false }));
                open.move_to(&place);
            }
            _ => {}
        }
        let mut state = self.state.borrow_mut();
        let pane = Pane {
            instance: state.form_panes.open.keys().next_back().map_or(1, |last| last.0 + 1),
            provider: addin.into(),
            title: open.shown.title.clone(),
            side: PaneSide::Right,
            size: WIDTH,
            content: ContentHandle(format!("form:{}", open.shown.name)),
            visible: open.place.as_ref().is_none_or(|place| place["visible"] == true),
            focus: false,
        };
        let spec = SurfaceSpec {
            connection: None,
            parent: None,
            owner: SurfaceOwner::Provider { provider: addin.into() },
            modal,
            body: SurfaceBody::Pane(pane),
        };
        // The surface is told of its end by its number, which it has once it is open.
        let number = Rc::new(Cell::new(SurfaceId(0)));
        let ended = {
            let (state, number) = (Rc::downgrade(&self.state), number.clone());
            Box::new(move |_| {
                if let Some(state) = state.upgrade() {
                    state.borrow_mut().closed_by_person(number.get());
                }
            })
        };
        // Without a page to show it there is nobody to see the form.
        let Ok(id) = state.open_surface(spec, ended) else {
            if modal {
                state.tell_addin(addin, &open.shown, CLOSED.to_owned());
            }
            return;
        };
        number.set(id);
        state.form_panes.open.insert(id, open);
        drop(state);
        let state = Rc::downgrade(&self.state);
        self.on_surface_input(id, move |input| {
            if let SurfaceInput::Posted(text) = input {
                take(&state, id, &text);
            }
        });
    }
}
