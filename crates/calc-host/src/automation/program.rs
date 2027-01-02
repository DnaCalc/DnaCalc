//! The object model of an application that a program drives from outside: a COM client of `dnacalc.dll`
//! (dc-nqe35). It starts with no workbook, as a started Excel does, and the program opens, saves and closes them.
//!
//! Each open workbook has one [`WorkbookAutomation`] that speaks for the program. A call goes to the one of the
//! workbook its object belongs to, or of the active workbook when it is the application's, with that workbook's
//! session lent for the call. What no workbook answers goes to a desk, a scope that has none.
use super::books::BookOf;
use super::*;
use calc_func::{ExcelVersion, Processor};
use calc_object_model::{Member, Param, ParamFlag};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The files a program's application reaches. It writes them through [`ApplicationHost::write_file`].
pub trait ProgramFiles {
    /// `path` in full: Excel reads a relative one from its current folder.
    fn full_path(&self, path: &str) -> String;
    fn exists(&self, path: &str) -> bool;
}

/// `Application.DnaCalcProcessor`, a property of ours that Excel does not have (dc-vnkxi): whose processor's last
/// bits the application calculates. It reads 1 (this machine), 2 (Intel's model) or 3 (AMD's model), and takes 0 for
/// the default too: the numbers of the C library's `dna_settings.processor`.
const PROCESSOR: &str = "DnaCalcProcessor";
/// `Application.DnaCalcExcelVersion`, ours too: the version of Excel whose answers the application gives, 2611 for
/// one. It takes 0 for the newest known, as the C library's `dna_settings.excel_version` does.
const EXCEL_VERSION: &str = "DnaCalcExcelVersion";

/// The members the type library lacks. The dispatch identifier is far from any that Excel's Application uses.
static OWN_MEMBERS: LazyLock<[Member; 4]> = LazyLock::new(|| {
    let member = |name: &str, dispid, invoke, value| Member {
        name: name.into(),
        dispid,
        invoke,
        reach: Vec::new(),
        needs: Vec::new(),
        slot: None,
        hidden: false,
        restricted: false,
        params: vec![value],
        ret: "HRESULT".into(),
        optional_count: 0,
        vararg: false,
    };
    let value = |ty: &str, flags| Param { name: Some("RHS".into()), ty: ty.into(), flags, default: None };
    [
        member(PROCESSOR, 0x0DCA_0001, InvokeKind::Get, value("I4*", vec![ParamFlag::Out, ParamFlag::Retval])),
        member(PROCESSOR, 0x0DCA_0001, InvokeKind::Put, value("I4", vec![ParamFlag::In])),
        member(EXCEL_VERSION, 0x0DCA_0002, InvokeKind::Get, value("I4*", vec![ParamFlag::Out, ParamFlag::Retval])),
        member(EXCEL_VERSION, 0x0DCA_0002, InvokeKind::Put, value("I4", vec![ParamFlag::In])),
    ]
});

/// See the module's description.
pub struct ProgramAutomation {
    runtime: Rc<HostRuntime>,
    host: Rc<dyn AutomationHost>,
    files: Box<dyn ProgramFiles>,
    context: CallerContext,
    events: Rc<dyn EventSource>,
    desk: Rc<WorkbookAutomation>,
    books: RefCell<BTreeMap<u64, Book>>,
}

#[derive(Clone)]
struct Book {
    model: Rc<WorkbookAutomation>,
    observer: Rc<dyn WorkbookEventObserver>,
}

fn disconnected<T>() -> Result<T, AutoError> {
    Err(AutoError::Disconnected)
}

impl ProgramAutomation {
    /// The application of `runtime`, whose workbook factory is installed. `events` takes the events of its workbooks.
    /// It is held as long as a workbook is open, so it must not hold this object in turn.
    pub fn new(
        runtime: &Rc<HostRuntime>,
        host: Rc<dyn AutomationHost>,
        files: Box<dyn ProgramFiles>,
        context: CallerContext,
        events: Rc<dyn EventSource>,
    ) -> Self {
        let desk = Rc::new(WorkbookAutomation::with_caller(host.clone(), runtime, context.clone()));
        Self { runtime: runtime.clone(), host, files, context, events, desk, books: Default::default() }
    }

    /// Close every workbook, without asking and without saving.
    pub fn close_all(&self) {
        for id in self.runtime.open_workbook_ids() {
            self.runtime.detach_workbook(id);
        }
        let closed = std::mem::take(&mut *self.books.borrow_mut());
        drop(closed);
    }

    /// Take note of the workbooks opened and closed since the last call. Answers the new ones.
    fn follow(&self) -> Vec<u64> {
        let open = self.runtime.open_workbook_ids();
        let (kept, closed): (BTreeMap<_, _>, BTreeMap<_, _>) =
            std::mem::take(&mut *self.books.borrow_mut()).into_iter().partition(|(id, _)| open.contains(id));
        *self.books.borrow_mut() = kept;
        drop(closed);
        let mut added = Vec::new();
        for id in open {
            if self.books.borrow().contains_key(&id) {
                continue;
            }
            let Some(session) = self.runtime.session_of(id) else { continue };
            // A session that is lent now is followed after the next call.
            let Ok(mut session) = session.try_borrow_mut() else { continue };
            let model = Rc::new(WorkbookAutomation::with_caller(self.host.clone(), &self.runtime, self.context.clone()));
            model.context_changed(&session);
            let observer = model.observer(self.events.clone());
            session.set_workbook_event_observer(Some(observer.clone()));
            self.books.borrow_mut().insert(id, Book { model, observer });
            added.push(id);
        }
        added
    }

    fn book(&self, id: u64) -> Result<Book, AutoError> {
        self.books.borrow().get(&id).cloned().ok_or(AutoError::Disconnected)
    }

    /// Run `call` with the session of workbook `id` lent to the program's model of it.
    fn lent<T>(
        &self,
        id: u64,
        call: impl FnOnce(&WorkbookAutomation) -> Result<T, AutoError>,
    ) -> Result<T, AutoError> {
        let model = self.book(id)?.model;
        // An event of the workbook is being delivered: its loan serves.
        if model.is_lent() {
            return call(&model);
        }
        let session = self.runtime.session_of(id).ok_or(AutoError::Disconnected)?;
        let mut session = session.try_borrow_mut().map_err(|_| busy())?;
        if let Some(now) = self.host.local_time() {
            session.set_clock(Some(now));
        }
        model.with_event_session(&mut session, false, || call(&model))
    }

    /// The workbook that answers for `target`, if one does.
    fn answers(&self, target: &ObjectRef) -> Option<u64> {
        match super::books::book_of(target) {
            BookOf::Id(id) => Some(id),
            BookOf::Range(reference) => self
                .runtime
                .leases
                .borrow()
                .keys()
                .find(|(_, held)| held == reference)
                .map(|(id, _)| *id),
            BookOf::Application => self.runtime.active_workbook(),
        }
    }

    /// A call on the application while no workbook is active.
    fn without_workbook(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let nothing = matches!(
            call.member.name.as_str(),
            "ActiveWorkbook" | "ActiveSheet" | "ActiveCell" | "ActiveChart" | "ActiveWindow" | "Selection"
        );
        if nothing && call.member.invoke == InvokeKind::Get {
            return Ok(AutoValue::Empty);
        }
        self.desk.invoke(target, call).map_err(|error| match error {
            AutoError::Disconnected => AutoError::excel(
                1004,
                format!("Method '{}' of object '_Application' failed: no workbook is open", call.member.name),
            ),
            other => other,
        })
    }

    /// `Application.DnaCalcProcessor`. A change is made in every open workbook, whose formulas are calculated again
    /// before the call returns, and holds for the workbooks opened later.
    fn processor(&self, call: &Call<'_>) -> Reply {
        if call.member.invoke == InvokeKind::Get {
            no_args(call)?;
            return Ok(AutoValue::I4(match self.runtime.processor() {
                Processor::Intel => 2,
                Processor::Amd => 3,
                Processor::Default | Processor::This => 1,
            }));
        }
        let refused = |why: &str| AutoError::excel(1004, format!("Unable to set the DnaCalcProcessor property of the Application class: {why}"));
        let processor = match geometry::integer(call.arg(0))? {
            0 => Processor::Default,
            1 => Processor::This,
            2 => Processor::Intel,
            3 => Processor::Amd,
            _ => return Err(refused("it takes 0 (default), 1 (this machine), 2 (Intel) or 3 (AMD)")),
        };
        self.runtime.set_processor(processor).map_err(|why| refused(&why.to_string()))?;
        for id in self.runtime.open_workbook_ids() {
            self.lent(id, |model| model.settle_processor(processor))?;
        }
        Ok(AutoValue::Empty)
    }

    /// `Application.DnaCalcExcelVersion`, with the reach of [`ProgramAutomation::processor`].
    fn excel_version(&self, call: &Call<'_>) -> Reply {
        if call.member.invoke == InvokeKind::Get {
            no_args(call)?;
            return Ok(AutoValue::I4(self.runtime.excel_version().name() as i32));
        }
        let asked = geometry::integer(call.arg(0))?;
        let version = if asked == 0 { Some(ExcelVersion::NEWEST) } else { u32::try_from(asked).ok().and_then(ExcelVersion::named) };
        let Some(version) = version else {
            let known = ExcelVersion::known().map(|version| version.to_string()).collect::<Vec<_>>().join(", ");
            return Err(AutoError::excel(
                1004,
                format!(
                    "Unable to set the DnaCalcExcelVersion property of the Application class: it takes 0 (the newest) \
                     or one of {known}"
                ),
            ));
        };
        self.runtime.set_excel_version(version);
        for id in self.runtime.open_workbook_ids() {
            self.lent(id, |model| model.settle_excel_version(version))?;
        }
        Ok(AutoValue::Empty)
    }

    /// `Application.Run`: the workbook that has the macro runs it, with its own session.
    fn run(&self, call: &Call<'_>) -> Reply {
        let name = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
        super::books::run_macro(self.desk.open_books()?, self.runtime.active_workbook(), &name, &call.args[1..])
    }

    /// `Workbook.Save`, `SaveAs`, `SaveCopyAs` and `Saved` (saving.rs).
    fn save(&self, id: u64, call: &Call<'_>) -> Reply {
        let model = self.book(id)?.model;
        // An event of the workbook is being delivered: its loan serves.
        if model.is_lent() {
            let saved = model.with_lent_session(|session| super::saving::book_file(&self.runtime, self, session, id, call));
            return saved.ok_or_else(busy)?;
        }
        let session = self.runtime.session_of(id).ok_or(AutoError::Disconnected)?;
        let mut session = session.try_borrow_mut().map_err(|_| busy())?;
        let reply = super::saving::book_file(&self.runtime, self, &mut session, id, call)?;
        if let Some(book) = self.books.borrow().get(&id) {
            book.model.context_changed(&session);
        }
        Ok(reply)
    }

    /// `Workbook.Close`. A workbook whose event is being delivered, or whose macro runs, is saved now, so that the program
    /// hears why not, and closes when that has ended ([`Self::close_freed`]).
    fn close(&self, target: &ObjectRef, id: u64, call: &Call<'_>) -> Reply {
        let in_use = self.runtime.session_of(id).is_some_and(|session| session.try_borrow_mut().is_err());
        if !in_use {
            return self.desk.invoke(target, call);
        }
        let (save, filename) = super::books::close_arguments(call)?;
        if save == Some(true) {
            let file = |name: &str, invoke, args| {
                let member = Descriptor::get().member(call.interface, name, invoke).expect("Workbook has it");
                self.save(id, &Call { interface: call.interface, member, args, lcid: call.lcid })
            };
            match filename.filter(|name| !name.is_empty()) {
                Some(name) => drop(file("SaveAs", InvokeKind::Method, vec![AutoValue::text(&name)])?),
                None if matches!(file("Saved", InvokeKind::Get, vec![])?, AutoValue::Bool(true)) => {}
                None => drop(file("Save", InvokeKind::Method, vec![])?),
            }
        }
        self.runtime.close_when_free(id);
        Ok(AutoValue::Empty)
    }

    /// Closes the workbooks that wait for it and that nothing uses any more, with their `Workbook_BeforeClose`.
    fn close_freed(&self) {
        // The handler that closed one has its answer already. One that cannot close stays open.
        let _ = self.desk.close_for_programs();
    }

    /// `Workbooks.Add` and `Open`, with the event Excel raises for each.
    fn open(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let mut args = call.args.clone();
        if let Some(AutoValue::Text(path)) = args.first() {
            args[0] = AutoValue::text(&self.files.full_path(&path.to_string_lossy()));
        }
        let opened = self.desk.invoke(target, &Call { args, ..*call })?;
        let added = self.follow();
        let AutoValue::Object(ObjectRef { key: ObjectKey::Workbook(id), .. }) = opened else { return Ok(opened) };
        if !added.contains(&id) || !self.runtime.opener_events_enabled() {
            return Ok(opened);
        }
        let book = self.book(id)?;
        // A handler that fails does not undo what was opened.
        let _ = if call.member.name == "Open" {
            let session = self.runtime.session_of(id).ok_or(AutoError::Disconnected)?;
            let mut session = session.try_borrow_mut().map_err(|_| busy())?;
            book.observer.workbook_open(&mut session)
        } else {
            self.events
                .raise(&self.application(), "AppEvents", "NewWorkbook", std::slice::from_ref(&opened))
                .map_err(|error| error.description())
        };
        Ok(opened)
    }

    fn dispatch(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let interface = Descriptor::get().ty(call.interface).name.trim_start_matches('_');
        let newest = if matches!(interface, "Workbook" | "Workbooks") { call.newest() } else { None };
        let call = newest.as_ref().unwrap_or(call);
        let member = call.member.name.as_str();
        match (interface, member, &target.key) {
            ("Workbooks", "Add" | "Open", _) => return self.open(target, call),
            ("Workbooks", "Close", _) => {
                no_args(call)?;
                for id in self.runtime.open_workbook_ids() {
                    let book = object("Workbook", ObjectKey::Workbook(id));
                    let close = Descriptor::get().member(book.interface, "Close", InvokeKind::Method);
                    let close = close.expect("Workbook.Close is described");
                    let args = vec![AutoValue::Bool(false)];
                    self.close(&book, id, &Call { interface: book.interface, member: close, args, lcid: call.lcid })?;
                }
                return Ok(AutoValue::Empty);
            }
            ("Workbooks", ..) => return self.desk.invoke(target, call),
            ("Application", "Quit", _) => {
                no_args(call)?;
                self.close_all();
                return Ok(AutoValue::Empty);
            }
            ("Application", "Run", _) => return self.run(call),
            ("Application", PROCESSOR, _) => return self.processor(call),
            ("Application", EXCEL_VERSION, _) => return self.excel_version(call),
            ("Workbook", _, ObjectKey::Workbook(id)) => {
                self.book(*id)?;
                match member {
                    "Close" => return self.close(target, *id, call),
                    "Save" | "SaveAs" | "SaveCopyAs" | "Saved" | "FileFormat" => return self.save(*id, call),
                    _ => {}
                }
            }
            _ => {}
        }
        match self.answers(target) {
            Some(id) => self.lent(id, |model| model.invoke(target, call)),
            None if matches!(super::books::book_of(target), BookOf::Application) => self.without_workbook(target, call),
            None => disconnected(),
        }
    }
}

impl super::saving::WorkbookFiles for ProgramAutomation {
    fn full_path(&self, path: &str) -> String {
        self.files.full_path(path)
    }
    fn exists(&self, path: &str) -> bool {
        self.files.exists(path)
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        self.host.write_file(path, bytes)
    }
}

impl ObjectModel for ProgramAutomation {
    fn application(&self) -> ObjectRef {
        self.desk.application()
    }
    fn identity_space(&self) -> usize {
        self.desk.identity_space()
    }
    fn command_bars(&self) -> Option<Rc<calc_object_model::command_bars::CommandBars>> {
        self.desk.command_bars()
    }
    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let answer = self.dispatch(target, call);
        self.close_freed();
        // A macro may have opened or closed workbooks too.
        self.follow();
        answer
    }
    fn own_members(&self, target: &ObjectRef) -> &'static [Member] {
        if matches!(target.key, ObjectKey::Application) { &*OWN_MEMBERS } else { super::form_design::extender_members(target) }
    }
    fn released(&self, target: &ObjectRef) {
        if let BookOf::Range(_) = super::books::book_of(target)
            && let Some(book) = self.answers(target).and_then(|id| self.book(id).ok())
        {
            book.model.released(target);
        }
    }
}

impl Drop for ProgramAutomation {
    fn drop(&mut self) {
        self.close_all();
    }
}
