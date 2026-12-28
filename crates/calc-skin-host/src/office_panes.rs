//! The task panes and commands of Office Add-ins (UI_PLAN U3.13, dc-o4g6m).
//!
//! A pane is a surface that stays open. Its page asks for the add-in's files, runs them in a frame that reaches
//! nothing else, and passes on what they post, which is what `calc_office_js::CLIENT` says: requests for the
//! workbook, answered here, and how a command ended. A command runs in a pane that is not shown.

use crate::office_connection::{Answer, Fit, OfficeConnection, Sizes};
use crate::surfaces::{SurfaceOutcome, SurfaceSpec};
use crate::{Connection, SkinHost, State};
use calc_host::HostSession;
use calc_object_model::AutoError;
use calc_skin::grid::Area;
use calc_skin::{
    Alert, AlertChoice, ContentHandle, MacroSecurity, Pane, PaneContent, PaneFile, PaneSide, Refusal, SurfaceBody,
    Service, ServiceJob, ServiceOutcome, SurfaceAnswer, SurfaceId, SurfaceInput, SurfaceOwner, SurfacePatch,
};
use serde::Deserialize;
use serde_json::json;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

/// A pane's width before the person changes it, in points.
const WIDTH: f32 = 240.0;

/// What to open: a page of an add-in, or one of its commands.
#[derive(Clone)]
pub struct OfficePane {
    /// The add-in, by its number in the program's list.
    pub addin: String,
    pub title: String,
    /// The add-in's files, by their paths with `/` between folders.
    pub files: Rc<BTreeMap<String, Vec<u8>>>,
    /// The file to start with.
    pub page: String,
    /// The command to run, by the name the page's script gives it. Without one the page is shown.
    pub command: Option<String>,
}

pub(crate) struct OpenPane {
    spec: OfficePane,
    office: OfficeConnection,
    /// While a batch waits for the page: what the frame asked for after it.
    later: RefCell<Option<VecDeque<(u64, String)>>>,
}

impl OpenPane {
    pub(crate) fn detach(&self, session: &RefCell<HostSession>) {
        if let Ok(mut session) = session.try_borrow_mut() {
            self.office.detach(&mut session);
        }
    }
}

/// The most a page may ask while its batch before waits for a measure.
const MOST_LATER: usize = 256;

pub(crate) type Panes = BTreeMap<SurfaceId, Rc<OpenPane>>;

/// What the frame posts (`client/frame.js` of calc-office-js).
#[derive(Deserialize)]
#[serde(untagged)]
enum Posted {
    Request { id: u64, request: String },
    #[serde(rename_all = "camelCase")]
    Dialog { open_dialog: DialogRequest },
    Completed { completed: u64, error: Option<String> },
    Ready { ready: bool },
}

#[derive(Deserialize)]
struct DialogRequest {
    id: u64,
}

impl State {
    fn close_pane(&mut self, id: SurfaceId) {
        self.surfaces.withdraw(id);
        self.forget_pane(id);
    }

    fn forget_pane(&mut self, id: SurfaceId) {
        if let Some(pane) = self.panes.remove(&id) {
            pane.office.detach(&mut self.session_mut());
        }
    }

    /// Tell the panes of the workbook's events they listen to.
    pub(crate) fn post_pane_events(&mut self) {
        if self.panes.is_empty() {
            return;
        }
        let workbook = self.stamp().workbook;
        for (id, pane) in &self.panes {
            for event in pane.office.drain_events(Some(workbook)) {
                let event = serde_json::from_str::<serde_json::Value>(&event).unwrap_or_default();
                if let Some(event) = event.get("Event") {
                    self.surfaces.post(*id, json!({ "event": event }).to_string());
                }
            }
        }
    }

    fn answer_pane(
        &mut self,
        pane: &OpenPane,
        run: impl FnOnce(&OfficeConnection, &mut HostSession) -> Answer,
    ) -> Result<Answer, String> {
        if self.runtime.macro_waits() {
            return Err("A macro is waiting. Try again when it has ended.".into());
        }
        if self.addin_level(Some(&pane.spec.addin)) == MacroSecurity::Off {
            return Err("Macro security is Off.".into());
        }
        let before = self.stamp();
        let title = &pane.spec.title;
        let reply = self
            .session_mut()
            .with_addin_history(title, |session| run(&pane.office, session));
        self.record_macro_changes(before, title);
        Ok(reply)
    }

    fn say(&mut self, addin: &str, text: String) {
        let alert = Alert { text, choices: vec![AlertChoice { code: 1, label: "OK".into() }], default: 1, reason: "add-in".into(), opens: None };
        // Without a page to show it there is nobody to tell.
        let _ = self.open_surface(
            SurfaceSpec {
                connection: None,
                parent: None,
                owner: SurfaceOwner::Provider { provider: addin.into() },
                modal: true,
                body: SurfaceBody::Alert(alert),
            },
            Box::new(|_| {}),
        );
    }
}

/// Answer a request of the pane `id`, and those that came while it waited.
fn answer_requests(shared: &Rc<RefCell<State>>, id: SurfaceId, pane: &Rc<OpenPane>, (request, text): (u64, String)) {
    let mut state = shared.borrow_mut();
    let answer = state.answer_pane(pane, |office, session| office.begin(&text, session));
    drop(state);
    if answered(shared, id, pane, request, answer) {
        go_on_with_later(shared, id, pane);
    }
}

fn go_on_with_later(shared: &Rc<RefCell<State>>, id: SurfaceId, pane: &Rc<OpenPane>) {
    while let Some((request, text)) = {
        let mut later = pane.later.borrow_mut();
        let next = later.as_mut().and_then(VecDeque::pop_front);
        if next.is_none() {
            *later = None;
        }
        next
    } {
        let answer = shared.borrow_mut().answer_pane(pane, |office, session| office.begin(&text, session));
        if !answered(shared, id, pane, request, answer) {
            return;
        }
    }
}

/// Post the answer to a request, or ask the page what it waits for. Whether the request is over.
fn answered(shared: &Rc<RefCell<State>>, id: SurfaceId, pane: &Rc<OpenPane>, request: u64, answer: Result<Answer, String>) -> bool {
    let mut answer = answer;
    loop {
        let mut state = shared.borrow_mut();
        let reply = match answer {
            Ok(Answer::Reply(reply)) => json!({ "id": request, "reply": reply }),
            Err(why) => json!({ "id": request, "error": why }),
            Ok(Answer::Fit(fit)) => {
                pane.later.borrow_mut().get_or_insert_default();
                match ask_sizes(&mut state, shared, id, pane, request, *fit) {
                    None => return false,
                    // No page can measure the text.
                    Some(fit) => {
                        answer = state.answer_pane(pane, |office, session| office.go_on(fit, Err(not_measured("no page is there to measure it")), session));
                        continue;
                    }
                }
            }
        };
        state.surfaces.post(id, reply.to_string());
        drop(state);
        crate::waiting_macro::show_started(shared, None);
        return true;
    }
}

fn not_measured(why: &str) -> AutoError {
    AutoError::not_modelled(format!("Range.AutoFit of this text: {why}"), "dc-igr0p")
}

/// Have the page measure the text `fit` waits for. It comes back when no page can.
fn ask_sizes(state: &mut State, shared: &Rc<RefCell<State>>, id: SurfaceId, pane: &Rc<OpenPane>, request: u64, fit: Fit) -> Option<Fit> {
    let service = Service::FitContents { job: ServiceJob { id: request, stamp: state.stamp() }, area: Area::of(fit.area), rows: fit.rows };
    let waiting = Rc::new(RefCell::new(Some(fit)));
    let resume = {
        let (shared, pane, waiting) = (Rc::downgrade(shared), pane.clone(), waiting.clone());
        Box::new(move |outcome| {
            let (Some(shared), Some(fit)) = (shared.upgrade(), waiting.take()) else { return };
            // A pane that was closed gets no answer, and its workbook may be another one by now.
            if !shared.borrow().panes.contains_key(&id) {
                return;
            }
            let sizes: Result<Sizes, AutoError> = match outcome {
                SurfaceOutcome::Answered(SurfaceAnswer::Service(ServiceOutcome::Fitted { sizes })) => Ok(sizes),
                SurfaceOutcome::Answered(SurfaceAnswer::Refused(Refusal::NotModelled { what, .. })) => Err(not_measured(&what)),
                other => Err(not_measured(&format!("{other:?}"))),
            };
            let answer = shared.borrow_mut().answer_pane(&pane, |office, session| office.go_on(fit, sizes, session));
            if answered(&shared, id, &pane, request, answer) {
                go_on_with_later(&shared, id, &pane);
            }
        })
    };
    let surface = SurfaceSpec {
        connection: None,
        parent: None,
        owner: SurfaceOwner::Provider { provider: pane.spec.addin.clone() },
        // The pane goes on posting while the page measures.
        modal: false,
        body: SurfaceBody::Service(service),
    };
    match state.open_surface(surface, resume) {
        Ok(_) => None,
        Err(_) => waiting.take(),
    }
}

/// Take what the frame of the pane `id` posted.
fn take(state: &Weak<RefCell<State>>, id: SurfaceId, text: &str) {
    let Some(shared) = state.upgrade() else { return };
    let mut state = shared.borrow_mut();
    let Some(pane) = state.panes.get(&id).cloned() else { return };
    match serde_json::from_str(text) {
        Ok(Posted::Request { id: request, request: text }) => {
            if let Some(later) = pane.later.borrow_mut().as_mut() {
                if later.len() < MOST_LATER {
                    later.push_back((request, text));
                }
                return;
            }
            drop(state);
            answer_requests(&shared, id, &pane, (request, text));
        }
        Ok(Posted::Dialog { open_dialog: DialogRequest { id: dialog } }) => {
            // 12011: the browser does not let the add-in open a dialog.
            let error = json!({ "code": 12011, "message": "DNA Calc does not show an add-in's dialogs yet." });
            state.surfaces.post(id, json!({ "dialog": { "id": dialog, "status": "failed", "error": error } }).to_string());
        }
        Ok(Posted::Ready { ready: true }) => {
            if let Some(name) = &pane.spec.command {
                state.surfaces.post(id, json!({ "command": { "id": 1, "name": name } }).to_string());
            }
        }
        Ok(Posted::Completed { completed: 1, error }) => {
            state.close_pane(id);
            if let Some(why) = error {
                let OfficePane { addin, title, .. } = &pane.spec;
                state.say(addin, format!("{title} could not finish its command: {why}"));
            }
        }
        // The frame runs code nobody checked, and what it makes up means nothing.
        _ => {}
    }
}

impl SkinHost {
    /// Show an add-in's pane to the person beside the workbook, or run its command. A pane that is open already
    /// gets the focus.
    pub fn open_office_pane(&self, spec: OfficePane) -> Result<(), String> {
        let shown = spec.command.is_none();
        let mut state = self.state.borrow_mut();
        let level = state.addin_level(Some(&spec.addin));
        if level == MacroSecurity::Off {
            return Err("Macro security is Off. Open Macros, choose Guarded, then try again.".into());
        }
        let open = state.panes.iter().find(|(_, pane)| {
            let open = &pane.spec;
            open.addin == spec.addin && open.page == spec.page && open.command == spec.command
        });
        if let Some(id) = open.map(|(id, _)| *id) {
            if shown {
                drop(state);
                let focus = SurfacePatch::Pane { title: None, size: None, visible: None, focus: Some(true) };
                return self.update_surface(id, focus).map(drop).map_err(|why| format!("{why:?}"));
            }
            // A command that never says it has ended does not stop the person from running it again.
            state.close_pane(id);
        }
        let runtime = state.runtime.clone();
        let office = OfficeConnection::new(&runtime, &mut state.session_mut(), level);
        let pane = Pane {
            instance: state.panes.keys().next_back().map_or(1, |last| last.0 + 1),
            provider: spec.addin.clone(),
            title: spec.title.clone(),
            side: PaneSide::Right,
            size: WIDTH,
            content: ContentHandle(format!("office:{}", spec.page)),
            visible: shown,
            focus: shown,
        };
        let surface = SurfaceSpec {
            connection: None,
            parent: None,
            owner: SurfaceOwner::Provider { provider: spec.addin.clone() },
            modal: false,
            body: SurfaceBody::Pane(pane),
        };
        // The surface is told of its end by its number, which it has once it is open.
        let number = Rc::new(std::cell::Cell::new(SurfaceId(0)));
        let ended = {
            let (state, number) = (Rc::downgrade(&self.state), number.clone());
            Box::new(move |_| {
                if let Some(state) = state.upgrade() {
                    state.borrow_mut().forget_pane(number.get());
                }
            })
        };
        let id = match state.open_surface(surface, ended) {
            Ok(id) => id,
            Err(_) => {
                office.detach(&mut state.session_mut());
                return Err("No page can show the add-in's pane.".into());
            }
        };
        number.set(id);
        state.panes.insert(id, Rc::new(OpenPane { spec, office, later: RefCell::default() }));
        drop(state);
        let state = Rc::downgrade(&self.state);
        self.on_surface_input(id, move |input| {
            if let SurfaceInput::Posted(text) = input {
                take(&state, id, &text);
            }
        });
        Ok(())
    }
}

impl Connection {
    /// The files of the page that the pane `id` shows, and their content one after the other.
    pub(crate) fn pane_content(&self, id: SurfaceId, incarnation: u64) -> Result<(PaneContent, Vec<u8>), Refusal> {
        let state = self.host.borrow();
        state.surfaces.shows(self.id, id, incarnation)?;
        let pane = state.panes.get(&id).ok_or_else(|| crate::invalid("This pane has no page"))?;
        let OfficePane { files, page, .. } = &pane.spec;
        let mut bytes = Vec::with_capacity(files.values().map(Vec::len).sum());
        let files = files
            .iter()
            .map(|(name, content)| {
                bytes.extend_from_slice(content);
                PaneFile { name: name.clone(), length: content.len() as u64 }
            })
            .collect();
        Ok((PaneContent { start: page.clone(), client: calc_office_js::CLIENT.into(), files }, bytes))
    }
}
