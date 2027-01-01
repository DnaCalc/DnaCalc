//! An add-in or another program closes a workbook while DNA Calc is telling it of an event of that workbook (dc-oxh8w.75).
//! Native-only: the program's files are on the disk.
#![cfg(not(target_arch = "wasm32"))]

use calc_host::automation::{AutomationHost, HostRuntime, WorkbookAutomation, WorkbookFiles};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel, ObjectRef};
use calc_skin_host::ComputerFiles;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

type Reply = Result<AutoValue, AutoError>;

struct Program(Rc<RefCell<HostSession>>);

impl ApplicationHost for Program {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Reply {
        Err(AutoError::Disconnected)
    }
    fn events_enabled(&self) -> bool {
        true
    }
    fn set_events_enabled(&self, _: bool) {}
}

impl AutomationHost for Program {
    fn with_invocation(&self, _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Reply) -> Option<Reply> {
        None
    }
    fn with_session(&self, call: &mut dyn FnMut(&HostSession) -> Reply) -> Reply {
        call(&*self.0.try_borrow().map_err(|_| calc_host::automation::busy())?)
    }
    fn with_session_mut(&self, call: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        call(&mut *self.0.try_borrow_mut().map_err(|_| calc_host::automation::busy())?)
    }
    fn workbook_files(&self) -> Option<&dyn WorkbookFiles> {
        Some(&ComputerFiles)
    }
}

fn model_of(runtime: &Rc<HostRuntime>, workbook: u64) -> Rc<WorkbookAutomation> {
    let session = runtime.session_of(workbook).unwrap();
    let model = Rc::new(WorkbookAutomation::with_runtime(Rc::new(Program(session.clone())), runtime));
    let held = session.borrow();
    model.context_changed_from_host_in(held.host(), held.file_full_name(), Some(workbook));
    model
}

fn call(model: &WorkbookAutomation, on: &ObjectRef, name: &str, kind: InvokeKind, args: Vec<AutoValue>) -> Reply {
    let member = Descriptor::get().member(on.interface, name, kind).unwrap();
    model.invoke(on, &Call { interface: on.interface, member, args, lcid: 0 })
}

fn object(reply: Reply) -> ObjectRef {
    match reply {
        Ok(AutoValue::Object(object)) => object,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_workbook_closed_in_its_own_event_closes_after_it() {
    use InvokeKind::{Get, Method, Put};
    let runtime = HostRuntime::new();
    calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
        max_steps: 100_000, backend: None, loader: None, saver: None, grant: None, context: Default::default(),
    });
    let folder = std::env::temp_dir().join(format!("dna-calc-program-closes-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let blank = Arc::new(MemorySource::new(blank_package()));
    let first = HostSession::open(blank, &OpenPolicy::default(), HostOptions::default()).unwrap();
    let first = model_of(&runtime, runtime.adopt(Rc::new(RefCell::new(first))));
    first.register();
    let books = object(call(&first, &first.application(), "Workbooks", Get, vec![]));
    let count = || match call(&first, &books, "Count", Get, vec![]) {
        Ok(AutoValue::I4(count)) => count,
        other => panic!("{other:?}"),
    };
    // `through_own`: the object model that the program is bound to is that of the workbook, as when it is on show.
    let close = |name: &str, through_own: bool, args: Vec<AutoValue>, later: &dyn Fn()| {
        let book = object(call(&first, &books, "Add", Method, vec![]));
        let path = folder.join(name);
        call(&first, &book, "SaveAs", Method, vec![AutoValue::text(&path.display().to_string())]).unwrap();
        let id = runtime.active_workbook().unwrap();
        let own = model_of(&runtime, id);
        let session = runtime.session_of(id).unwrap();
        let mut held = session.borrow_mut();
        let asked = own.with_event_session(&mut held, false, || {
            let cell = object(call(&own, &own.application(), "Range", Get, vec![AutoValue::text("B2")]));
            call(&own, &cell, "Value2", Put, vec![AutoValue::R8(5.0)]).unwrap();
            let asked = call(if through_own { &own } else { &first }, &book, "Close", Method, args);
            // It is still there for the rest of the handler.
            assert!(first.close_for_programs().is_empty());
            assert_eq!(count(), 2);
            asked
        });
        drop(held);
        later();
        (asked, std::fs::metadata(path).unwrap().len())
    };
    let end = || assert!(first.close_for_programs().is_empty());

    let (refused, _) = close("refused.xlsx", true, vec![AutoValue::Bool(false)], &end);
    assert!(matches!(refused, Err(AutoError::NotModelled { .. })), "a program that never looks says so: {refused:?}");
    assert_eq!(count(), 2);
    let left = object(call(&first, &books, "Item", Get, vec![AutoValue::text("refused.xlsx")]));
    call(&first, &left, "Close", Method, vec![AutoValue::Bool(false)]).unwrap();
    assert_eq!(count(), 1);

    runtime.close_for_programs_later();
    let mut sizes = Vec::new();
    for (name, own, args) in [
        ("dropped.xlsx", true, vec![AutoValue::Bool(false)]),
        ("dropped-other.xlsx", false, vec![AutoValue::Bool(false)]),
        ("kept.xlsx", true, vec![AutoValue::Bool(true)]),
    ] {
        let (asked, size) = close(name, own, args, &end);
        assert!(matches!(asked, Ok(AutoValue::Empty)), "{name}: {asked:?}");
        assert_eq!(count(), 1, "{name}");
        sizes.push(size);
    }
    assert!(sizes[2] > sizes[0], "B2 is in the file that was to be saved alone: {sizes:?}");
    // Nothing is left to close.
    end();
    assert_eq!(count(), 1);
    std::fs::remove_dir_all(folder).unwrap();
}

/// `Workbooks.Close` of a program closes them all, also those in use, which close afterwards.
#[test]
fn a_program_closes_all_workbooks_at_once() {
    use InvokeKind::{Get, Method};
    let runtime = HostRuntime::new();
    calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
        max_steps: 100_000, backend: None, loader: None, saver: None, grant: None, context: Default::default(),
    });
    runtime.close_for_programs_later();
    let blank = Arc::new(MemorySource::new(blank_package()));
    let first = HostSession::open(blank, &OpenPolicy::default(), HostOptions::default()).unwrap();
    // No workbook of the program: it only makes the others.
    let maker = model_of(&runtime, runtime.adopt(Rc::new(RefCell::new(first))));
    let books = object(call(&maker, &maker.application(), "Workbooks", Get, vec![]));
    let make = || {
        call(&maker, &books, "Add", Method, vec![]).unwrap();
        runtime.active_workbook().unwrap()
    };
    for in_use in [false, true] {
        let (_, second) = (make(), make());
        let model = model_of(&runtime, second);
        let session = runtime.session_of(second).unwrap();
        let close = || call(&model, &books, "Close", Method, vec![]).unwrap();
        if in_use {
            model.with_event_session(&mut session.borrow_mut(), false, close);
            assert_eq!(runtime.open_workbook_ids(), [second]);
        } else {
            close();
        }
        assert!(model.close_for_programs().is_empty());
        assert!(runtime.open_workbook_ids().is_empty(), "in use: {in_use}");
    }
}
