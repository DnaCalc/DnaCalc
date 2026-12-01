//! dc-nm4hb (HOSTING_API 8.M1): two `HostRuntime`s on one thread keep separate open-workbook
//! registries, and dropping a runtime drops the runners it holds (no leak).
use calc_host::{
    automation::{AutomationHost, HostRuntime, WorkbookAutomation, busy},
    *,
};
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel, ObjectRef};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

type Reply = Result<AutoValue, AutoError>;

struct Host {
    session: RefCell<HostSession>,
}
impl ApplicationHost for Host {
    fn hwnd(&self) -> isize {
        1
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Reply {
        Err(AutoError::not_modelled("Run in test host", "dc-nm4hb"))
    }
    fn events_enabled(&self) -> bool {
        true
    }
    fn set_events_enabled(&self, _: bool) {}
}
impl AutomationHost for Host {
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Reply,
    ) -> Option<Reply> {
        None
    }
    fn with_session(&self, f: &mut dyn FnMut(&HostSession) -> Reply) -> Reply {
        let session = self.session.try_borrow().map_err(|_| busy())?;
        f(&session)
    }
    fn with_session_mut(&self, f: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        let mut session = self.session.try_borrow_mut().map_err(|_| busy())?;
        f(&mut session)
    }
}

struct Runner(Rc<Cell<u32>>);
impl Drop for Runner {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}
impl automation::BookRunner for Runner {
    fn run(&self, _: &str, _: &str, _: &[AutoValue]) -> Reply {
        Ok(AutoValue::Empty)
    }
    fn knows(&self, _: &str) -> bool {
        false
    }
    fn invoke(&self, _: &ObjectRef, _: &Call<'_>) -> Reply {
        Ok(AutoValue::Empty)
    }
    fn close(&self) -> Result<bool, AutoError> {
        Ok(true)
    }
    fn keep_sheets(&self, _: Vec<String>) -> Result<(), AutoError> {
        Ok(())
    }
    fn calculate(&self, _: automation::AppCalculate) -> Result<(), AutoError> {
        Ok(())
    }
}

fn book(runtime: &Rc<HostRuntime>, drops: &Rc<Cell<u32>>) -> Rc<WorkbookAutomation> {
    let session = HostSession::open(
        Arc::new(MemorySource::new(
            include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec(),
        )),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let host = Rc::new(Host { session: RefCell::new(session) });
    let model = Rc::new(WorkbookAutomation::with_runtime(host.clone(), runtime));
    model.context_changed(&host.session.borrow());
    model.register_owned(Rc::new(Runner(drops.clone())), true);
    model
}

fn count(model: &WorkbookAutomation) -> i32 {
    let app = model.application();
    let books = match model
        .invoke(&app, &call(&app, "Workbooks"))
        .unwrap()
    {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    match model.invoke(&books, &call(&books, "Count")).unwrap() {
        AutoValue::I4(n) => n,
        other => panic!("{other:?}"),
    }
}
fn call<'a>(object: &ObjectRef, name: &str) -> Call<'a> {
    Call {
        interface: object.interface,
        member: Descriptor::get().member(object.interface, name, InvokeKind::Get).unwrap(),
        args: vec![],
        lcid: 0,
    }
}

/// Native-only: opens a workbook from a fixture file.
#[test]
fn two_runtimes_on_one_thread_do_not_cross_talk_and_drop_cleanly() {
    let (a_drops, b_drops) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let a = HostRuntime::new();
    let b = HostRuntime::new();
    let a1 = book(&a, &a_drops);
    let b1 = book(&b, &b_drops);
    let b2 = book(&b, &b_drops);
    assert_eq!((a.open_workbook_count(), b.open_workbook_count()), (1, 2));
    assert_eq!(count(&a1), 1);
    assert_eq!(count(&b1), 2);
    assert_eq!(count(&b2), 2);
    // Workbook identities are per runtime: both runtimes issue 1 first.
    assert_eq!(a1.workbook_identity().unwrap(), b1.workbook_identity().unwrap());

    // Dropping runtime A drops its runner and nothing of B's.
    drop(a1);
    drop(a);
    assert_eq!((a_drops.get(), b_drops.get()), (1, 0));
    assert_eq!(count(&b1), 2);
    drop((b1, b2));
    drop(b);
    assert_eq!(b_drops.get(), 2);
}
