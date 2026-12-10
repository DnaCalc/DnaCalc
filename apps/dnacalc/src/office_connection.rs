//! An Office add-in's connection to one workbook of the page's runtime.

use calc_host::HostSession;
use calc_host::automation::{
    Actor, AppCalculate, AutomationHost, CallerContext, FileOrigin, Grant, HostRuntime,
    WorkbookAutomation,
};
use calc_macro_security::MacroSecurity;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, Call, ObjectKey, ObjectModel, ObjectRef};
use calc_office_js::wire::{BatchError, BatchReply, FromServer, Reply, Request, ToServer};
use calc_office_js::{Executor, OfficeEventBuffer};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct OfficeConnection {
    pub(crate) parent: u32,
    workbook: calc_skin::WorkbookId,
    executor: Executor<ScopedModel>,
    events: Rc<OfficeEventBuffer>,
    observer: calc_host::WorkbookEventObserverId,
}

impl OfficeConnection {
    pub(crate) fn new(
        parent: u32,
        runtime: &Rc<HostRuntime>,
        session: &mut HostSession,
        level: MacroSecurity,
    ) -> Self {
        let host = Rc::new(OfficeHost(session.workbook_events_switch()));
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
            parent,
            workbook: session.host().skin_stamp().workbook,
            executor: Executor::new(ScopedModel(model)).with_events(events.clone()),
            events,
            observer,
        }
    }

    pub(crate) fn detach(&self, session: &mut HostSession) {
        if session.host().skin_stamp().workbook == self.workbook {
            session.remove_workbook_event_observer(self.observer);
        }
    }

    pub(crate) fn drain_events(&self, current: Option<calc_skin::WorkbookId>) -> Vec<String> {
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

    pub(crate) fn answer(&self, text: &str, session: Option<&mut HostSession>) -> String {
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
struct OfficeHost(Rc<Cell<bool>>);

impl ApplicationHost for OfficeHost {
    fn hwnd(&self) -> isize {
        0
    }

    fn run(&self, name: &str, _: &[AutoValue]) -> Result<AutoValue, AutoError> {
        Err(AutoError::not_modelled(name, "dc-17spk.21"))
    }

    fn events_enabled(&self) -> bool {
        self.0.get()
    }

    fn set_events_enabled(&self, enabled: bool) {
        self.0.set(enabled);
    }
}

impl AutomationHost for OfficeHost {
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
