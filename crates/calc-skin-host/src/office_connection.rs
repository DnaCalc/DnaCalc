//! An Office add-in's connection to one workbook of a runtime.

use calc_host::HostSession;
use calc_host::automation::{
    Actor, AppCalculate, AutomationHost, CallerContext, FileOrigin, Grant, HostRuntime,
    WorkbookAutomation,
};
use calc_macro_security::MacroSecurity;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, Call, ObjectKey, ObjectModel, ObjectRef};
use calc_office_js::wire::{BatchError, BatchReply, FromServer, Reply, Request, ToServer};
use calc_office_js::{BatchProgress, Executor, OfficeEventBuffer, PausedBatch};
use calc_host::value::GridArea;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Column widths or row heights, by the numbers of the columns or rows.
pub(crate) type Sizes = Vec<(u32, f64)>;

/// What a batch at `Range.AutoFit` waits for: the sizes of the columns or rows of an area, which the page measures.
pub(crate) struct Fit {
    pub area: GridArea,
    pub rows: bool,
    id: u64,
    batch: PausedBatch,
}

pub(crate) enum Answer {
    Reply(String),
    Fit(Box<Fit>),
}

#[derive(Default)]
struct Page {
    /// Whether there is one to measure text.
    measures: Cell<bool>,
    asked: Cell<Option<(GridArea, bool)>>,
    sizes: RefCell<Option<Result<Sizes, AutoError>>>,
}

pub struct OfficeConnection {
    workbook: calc_skin::WorkbookId,
    executor: Executor<ScopedModel>,
    events: Rc<OfficeEventBuffer>,
    observer: calc_host::WorkbookEventObserverId,
    page: Rc<Page>,
}

impl OfficeConnection {
    pub fn new(
        runtime: &Rc<HostRuntime>,
        session: &mut HostSession,
        level: MacroSecurity,
    ) -> Self {
        let page = Rc::new(Page::default());
        let host = Rc::new(OfficeHost { events: session.workbook_events_switch(), page: page.clone() });
        let context = CallerContext::new(Actor::Face, Grant::new(level, FileOrigin::Local));
        let model = Rc::new(WorkbookAutomation::with_caller(host, runtime, context));
        model.context_changed(session);
        let event_model: Rc<dyn ObjectModel> = model.clone();
        let workbook = model.workbook_identity().expect("the scope has a workbook");
        let events = Rc::new(
            OfficeEventBuffer::new(Rc::downgrade(&event_model), workbook).with_subscriptions(),
        );
        let observer = session.add_workbook_event_observer(model.observer(events.clone()));
        Self {
            workbook: session.host().skin_stamp().workbook,
            executor: Executor::new(ScopedModel(model)).with_events(events.clone()),
            events,
            observer,
            page,
        }
    }

    pub fn detach(&self, session: &mut HostSession) {
        if session.host().skin_stamp().workbook == self.workbook {
            session.remove_workbook_event_observer(self.observer);
        }
    }

    pub fn drain_events(&self, current: Option<calc_skin::WorkbookId>) -> Vec<String> {
        let packets = self.events.drain();
        if current == Some(self.workbook) {
            packets
                .iter()
                .map(|event| serde_json::to_string(event).expect("Office events serialize"))
                .collect()
        } else {
            Vec::new()
        }
    }

    /// As [`Self::answer`], for a page that measures text when a batch needs it.
    pub(crate) fn begin(&self, text: &str, session: &mut HostSession) -> Answer {
        let batch = match serde_json::from_str::<ToServer>(text) {
            Ok(ToServer { id, request: Request::AutomationBatch(batch) })
                if session.host().skin_stamp().workbook == self.workbook =>
            {
                (id, batch)
            }
            _ => return Answer::Reply(self.answer(text, Some(session))),
        };
        let (id, batch) = batch;
        self.progress(id, session, |waits| self.executor.start(&batch, waits))
    }

    /// Go on with a batch, with the sizes it waited for.
    pub(crate) fn go_on(&self, fit: Fit, sizes: Result<Sizes, AutoError>, session: &mut HostSession) -> Answer {
        self.page.sizes.replace(Some(sizes));
        self.progress(fit.id, session, |waits| self.executor.go_on(fit.batch, waits))
    }

    fn progress(
        &self,
        id: u64,
        session: &mut HostSession,
        run: impl FnOnce(&dyn Fn() -> bool) -> BatchProgress,
    ) -> Answer {
        self.page.measures.set(true);
        let asked = Cell::new(None);
        let waits = || {
            asked.set(self.page.asked.take());
            asked.get().is_some()
        };
        let model = &self.executor.model().0;
        let progress = model.with_event_session(session, false, || run(&waits));
        self.page.measures.set(false);
        match (progress, asked.get()) {
            (BatchProgress::Waits(batch), Some((area, rows))) => Answer::Fit(Box::new(Fit { area, rows, id, batch })),
            (BatchProgress::Waits(_), None) => unreachable!("a batch waits for sizes alone"),
            (BatchProgress::Done(reply), _) => {
                let reply = FromServer::Reply { id, reply: Reply::AutomationBatch(reply) };
                Answer::Reply(serde_json::to_string(&reply).expect("Office replies serialize"))
            }
        }
    }

    pub fn answer(&self, text: &str, session: Option<&mut HostSession>) -> String {
        let reply = match serde_json::from_str::<ToServer>(text) {
            Err(error) => FromServer::Failed {
                id: None,
                message: error.to_string(),
            },
            Ok(message) => match session
                .filter(|session| session.host().skin_stamp().workbook == self.workbook)
            {
                Some(session) => {
                    let model = &self.executor.model().0;
                    let reply = model.with_event_session(session, false, || {
                        self.executor.handle(&message.request)
                    });
                    FromServer::Reply {
                        id: message.id,
                        reply,
                    }
                }
                None => FromServer::Reply {
                    id: message.id,
                    reply: match message.request {
                        Request::AutomationBatch(batch) => Reply::AutomationBatch(BatchReply {
                            batch_id: batch.batch_id,
                            results: Vec::new(),
                            error: Some(BatchError {
                                code: "InvalidObjectPath".into(),
                                message: "The Office add-in's workbook closed".into(),
                                owner: None,
                                ordinal: 0,
                                committed: false,
                                committed_revision: None,
                            }),
                        }),
                        Request::AutomationRelease(_) => Reply::AutomationReleased,
                    },
                },
            },
        };
        serde_json::to_string(&reply).expect("Office replies serialize")
    }
}

struct ScopedModel(Rc<WorkbookAutomation>);

impl ObjectModel for ScopedModel {
    fn application(&self) -> ObjectRef {
        self.0.application()
    }

    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        if target.key != ObjectKey::Application {
            return self.0.invoke(target, call);
        }
        match (call.member.name.as_str(), call.args.as_slice()) {
            ("ActiveWorkbook", []) => self.0.workbook_object().map(AutoValue::Object),
            ("Calculate", []) => self
                .0
                .calculate_here(AppCalculate::Dirty)
                .map(|()| AutoValue::Empty),
            _ => Err(AutoError::not_modelled(call.label(), "dc-17spk.21")),
        }
    }

    fn released(&self, target: &ObjectRef) {
        self.0.released(target);
    }
}

/// The application switches belong to the runtime. All workbook operations use the loan supplied
/// by the carrier or workbook event.
struct OfficeHost {
    events: Rc<Cell<bool>>,
    page: Rc<Page>,
}

impl ApplicationHost for OfficeHost {
    fn hwnd(&self) -> isize {
        0
    }

    fn run(&self, name: &str, _: &[AutoValue]) -> Result<AutoValue, AutoError> {
        Err(AutoError::not_modelled(name, "dc-17spk.21"))
    }

    fn events_enabled(&self) -> bool {
        self.events.get()
    }

    fn set_events_enabled(&self, enabled: bool) {
        self.events.set(enabled);
    }
}

impl AutomationHost for OfficeHost {
    fn fit_contents(&self, area: GridArea, rows: bool) -> Option<Result<Sizes, AutoError>> {
        if let Some(sizes) = self.page.sizes.take() {
            return Some(sizes);
        }
        if !self.page.measures.get() {
            return None;
        }
        self.page.asked.set(Some((area, rows)));
        Some(Err(AutoError::not_modelled("Range.AutoFit before the page has measured", "dc-igr0p")))
    }

    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
    ) -> Option<Result<AutoValue, AutoError>> {
        None
    }

    fn with_session(
        &self,
        _: &mut dyn FnMut(&HostSession) -> Result<AutoValue, AutoError>,
    ) -> Result<AutoValue, AutoError> {
        Err(AutoError::Disconnected)
    }
}
