//! Excel's objects for the worksheet functions of rebuilt C API add-ins: `xlDnaObject` while a cell calculates. A
//! function reads the workbook through its own call, so what it reads counts as its input, and it changes nothing.

use crate::addin_macros::{Application, LendInvocation};
use calc_host::HostSession;
use calc_host::automation::{Actor, CallerContext, FileOrigin, Grant, HostRuntime, WorkbookAutomation};
use calc_host::value::CalcValue;
use calc_object_model::addin_calls::AddinObjects;
use calc_skin::{MacroSecurity, WorkbookId};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The workbooks of one program as the worksheet functions of its native add-ins see them.
pub struct AddinFunctions {
    runtime: Weak<HostRuntime>,
    lend: LendInvocation,
    books: RefCell<Vec<Rc<Book>>>,
    /// The one that calculates.
    now: RefCell<Option<Rc<Book>>>,
    /// Counts the workbooks, so that no number of an object means one thing in two of them.
    count: Cell<u64>,
}

struct Book {
    workbook: WorkbookId,
    seen: Cell<Option<calc_skin::Stamp>>,
    model: Rc<WorkbookAutomation>,
    objects: AddinObjects,
}

/// An add-in's commands number their objects from 1, and the functions of each workbook from a multiple of this.
const NUMBERS: u64 = 1 << 40;

impl AddinFunctions {
    /// Follow the calculations of this thread's workbooks, for as long as the answer lives. `lend` gives the call of
    /// the function that runs.
    pub fn follow(runtime: &Rc<HostRuntime>, lend: LendInvocation) -> Rc<Self> {
        let own = Rc::new(Self {
            runtime: Rc::downgrade(runtime),
            lend,
            books: RefCell::default(),
            now: RefCell::default(),
            count: Cell::new(0),
        });
        let weak = Rc::downgrade(&own);
        calc_host::watch_calculations(Rc::new(move |session| {
            if let Some(own) = weak.upgrade() {
                own.now.replace(session.and_then(|session| own.book(session)));
            }
        }));
        own
    }

    /// Answer one `xlDnaObject` call of the function that runs. `None` when no workbook calculates.
    pub fn call(&self, operands: &[CalcValue]) -> Option<CalcValue> {
        let book = self.now.borrow().clone()?;
        Some(book.objects.call(book.model.as_ref(), operands))
    }

    fn book(&self, session: &HostSession) -> Option<Rc<Book>> {
        let stamp = session.host().skin_stamp();
        let held = self.books.borrow().iter().find(|book| book.workbook == stamp.workbook).cloned();
        if let Some(book) = held.filter(|book| book.seen.get() == Some(stamp)) {
            return Some(book);
        }
        let runtime = self.runtime.upgrade()?;
        let mut books = self.books.borrow_mut();
        books.retain(|book| book.workbook == stamp.workbook || runtime.session_of(book.workbook.0).is_some());
        let book = books.iter().find(|book| book.workbook == stamp.workbook).cloned().unwrap_or_else(|| {
            self.count.set(self.count.get() + 1);
            // A loaded native add-in has all rights. Changes are refused in any case.
            let context = CallerContext::new(Actor::Face, Grant::new(MacroSecurity::Unguarded, FileOrigin::Local));
            let model = Application::model(session.workbook_events_switch(), Some(self.lend.clone()), &runtime, context);
            let book = Rc::new(Book {
                workbook: stamp.workbook,
                seen: Cell::new(None),
                model,
                objects: AddinObjects::numbered_from(self.count.get() * NUMBERS),
            });
            books.push(book.clone());
            book
        });
        book.model.context_changed(session);
        book.seen.set(Some(stamp));
        Some(book)
    }
}
