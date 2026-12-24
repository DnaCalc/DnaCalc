//! The object model of an application that a program drives from outside: a COM client of `dnacalc.dll`
//! (dc-nqe35). It starts with no workbook, as a started Excel does, and the program opens, saves and closes them.
//!
//! Each open workbook has one [`WorkbookAutomation`] that speaks for the program. A call goes to the one of the
//! workbook its object belongs to, or of the active workbook when it is the application's, with that workbook's
//! session lent for the call. What no workbook answers goes to a desk, a scope that has none.
use super::books::BookOf;
use super::*;
use crate::{SaveFormat, SavePolicy, SaveRelocation, SpreadsheetFormat};
use calc_doc_model::AuthoredRevision;
use calc_func::Processor;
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

/// The members the type library lacks. The dispatch identifier is far from any that Excel's Application uses.
static OWN_MEMBERS: LazyLock<[Member; 2]> = LazyLock::new(|| {
    let member = |invoke, value| Member {
        name: PROCESSOR.into(),
        dispid: 0x0DCA_0001,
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
        member(InvokeKind::Get, value("I4*", vec![ParamFlag::Out, ParamFlag::Retval])),
        member(InvokeKind::Put, value("I4", vec![ParamFlag::In])),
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
    /// The content that is in the workbook's file.
    saved: AuthoredRevision,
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
            let saved = session.host().loaded().model().revision();
            self.books.borrow_mut().insert(id, Book { model, observer, saved });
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

    /// `Application.Run`: the workbook that has the macro runs it, with its own session.
    fn run(&self, call: &Call<'_>) -> Reply {
        let name = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
        let given = &call.args[1..];
        let given = &given[..given.iter().rposition(|value| !value.is_missing()).map_or(0, |last| last + 1)];
        let (qualifier, request) = match name.rsplit_once('!') {
            Some((book, request)) => (Some(book.trim().trim_matches('\'').replace("''", "'")), request),
            None => (None, name.as_str()),
        };
        let mut books = self.desk.open_books()?;
        let active = self.runtime.active_workbook();
        books.sort_by_key(|book| Some(book.id) != active);
        let runner = books
            .into_iter()
            .filter(|book| {
                qualifier.as_ref().is_none_or(|wanted| {
                    calc_value::workbook_names_equal(&book.full_name, wanted)
                        || calc_value::workbook_names_equal(book_name(&book.full_name), wanted)
                })
            })
            .filter_map(|book| book.runner)
            .find(|runner| runner.knows(request.trim()));
        let Some(runner) = runner else {
            return Err(AutoError::excel(
                1004,
                format!(
                    "Cannot run the macro '{name}'. The macro may not be available in this workbook or all macros \
                     may be disabled."
                ),
            ));
        };
        runner.run(&name, request, given)
    }

    /// `Workbook.Save`, `SaveAs` and `SaveCopyAs`.
    fn save(&self, id: u64, call: &Call<'_>) -> Reply {
        let how = call.member.name.as_str();
        let session = self.runtime.session_of(id).ok_or(AutoError::Disconnected)?;
        let mut session = session.try_borrow_mut().map_err(|_| busy())?;
        let own = session.file_full_name().to_owned();
        let on_disk = !book_path(&own).is_empty();
        // The file's own format, which `SaveAs` may have changed since the workbook was read.
        let current = known_extension(&own)
            .map_or(SaveFormat::Spreadsheet(session.host().loaded().spreadsheet_format()), |(.., format)| *format);
        let read_only = self.runtime.is_read_only(id);
        let (path, format) = match how {
            "Save" => {
                no_args(call)?;
                if !on_disk {
                    return Err(AutoError::excel(
                        1004,
                        "Workbook.Save: this workbook has no file yet. Give it one with Workbook.SaveAs",
                    ));
                }
                (own.clone(), current)
            }
            _ => {
                let given = match call.arg(0) {
                    AutoValue::Text(_) => call.arg(0).as_text().expect("it is text"),
                    AutoValue::Missing if how == "SaveAs" && on_disk => own.clone(),
                    _ => return Err(geometry::type_mismatch()),
                };
                let mut path = self.files.full_path(&given);
                let asked = if how == "SaveAs" { call.arg(1) } else { &AutoValue::Missing };
                if (2..call.args.len()).any(|i| !matches!(call.arg(i), AutoValue::Missing | AutoValue::Empty)) {
                    return Err(AutoError::not_modelled(
                        "Workbook.SaveAs with more than Filename and FileFormat",
                        "dc-nqe35",
                    ));
                }
                let format = match asked {
                    AutoValue::Missing | AutoValue::Empty => current,
                    number => file_format(geometry::integer(number)?)?,
                };
                match known_extension(&path) {
                    _ if how == "SaveCopyAs" => {}
                    Some((.., known)) if *known == format => {}
                    Some(_) => {
                        return Err(AutoError::excel(
                            1004,
                            "This extension can not be used with the selected file type. Change the file \
                             extension in the File name text box or select a different file type by changing \
                             the Save as type.",
                        ));
                    }
                    None => {
                        path.push('.');
                        path.push_str(extension_of(format));
                    }
                }
                (path, format)
            }
        };
        let same = path.eq_ignore_ascii_case(&own);
        if same && read_only && how != "SaveCopyAs" {
            return Err(AutoError::excel(1004, format!("Cannot access read-only document '{}'.", book_name(&own))));
        }
        // Excel asks whether to replace a file. There is no one to ask.
        if !same && how == "SaveAs" && self.runtime.display_alerts() && self.files.exists(&path) {
            return Err(AutoError::excel(
                1004,
                format!("'{path}' exists. Set Application.DisplayAlerts to False to replace it"),
            ));
        }
        let policy = SavePolicy {
            format,
            relocation: std::path::Path::new(&own)
                .parent()
                .zip(std::path::Path::new(&path).parent())
                .filter(|_| on_disk)
                .and_then(|(from, to)| SaveRelocation::between(from, to)),
            ..SavePolicy::default()
        };
        let mut bytes = Vec::new();
        let outcome = if how == "SaveCopyAs" {
            session.save_copy(&policy, &mut bytes)
        } else {
            session.save_without_after_event(&policy, &mut bytes)
        };
        if let Err(why) = outcome {
            if !matches!(why, crate::SaveFailed::Cancelled) && how != "SaveCopyAs" {
                session.notify_after_save(false);
            }
            return Err(AutoError::excel(1004, format!("Workbook.{how}: {why}")));
        }
        let written = self.host.write_file(&path, &bytes);
        if how == "SaveCopyAs" {
            return written.map(|()| AutoValue::Empty);
        }
        if written.is_ok() {
            if !same {
                session.set_file_location(path);
                self.runtime.set_book_read_only(id, false);
            }
            let revision = session.host().revision();
            if let Some(book) = self.books.borrow_mut().get_mut(&id) {
                book.saved = revision;
                book.model.context_changed(&session);
            }
        }
        session.notify_after_save(written.is_ok());
        written.map(|()| AutoValue::Empty)
    }

    /// `Workbook.Saved`: whether the workbook has changes its file does not have.
    fn saved(&self, id: u64, call: &Call<'_>) -> Reply {
        let session = self.runtime.session_of(id).ok_or(AutoError::Disconnected)?;
        let now = session.try_borrow().map_err(|_| busy())?.host().revision();
        let mut books = self.books.borrow_mut();
        let Some(book) = books.get_mut(&id) else { return disconnected() };
        if call.member.invoke == InvokeKind::Get {
            return Ok(AutoValue::Bool(book.saved == now));
        }
        match call.arg(0) {
            AutoValue::Bool(true) => {
                book.saved = now;
                Ok(AutoValue::Empty)
            }
            AutoValue::Bool(false) => Err(AutoError::not_modelled("Workbook.Saved = False", "dc-nqe35")),
            _ => Err(geometry::type_mismatch()),
        }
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
                    self.desk.invoke(&book, &Call { interface: book.interface, member: close, args, lcid: call.lcid })?;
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
            ("Workbook", _, ObjectKey::Workbook(id)) => {
                self.book(*id)?;
                match member {
                    "Close" => return self.desk.invoke(target, call),
                    "Save" | "SaveAs" | "SaveCopyAs" => return self.save(*id, call),
                    "Saved" => return self.saved(*id, call),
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

static FORMATS: [(i64, &str, SaveFormat); 6] = [
    (50, "xlsb", SaveFormat::Xlsb),
    (51, "xlsx", SaveFormat::Spreadsheet(SpreadsheetFormat::Xlsx)),
    (52, "xlsm", SaveFormat::Spreadsheet(SpreadsheetFormat::Xlsm)),
    (53, "xltm", SaveFormat::Spreadsheet(SpreadsheetFormat::Xltm)),
    (54, "xltx", SaveFormat::Spreadsheet(SpreadsheetFormat::Xltx)),
    (55, "xlam", SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam)),
];

/// The format that the extension of `path` stands for.
fn known_extension(path: &str) -> Option<&'static (i64, &'static str, SaveFormat)> {
    let (_, extension) = book_name(path).rsplit_once('.')?;
    FORMATS.iter().find(|(_, known, _)| known.eq_ignore_ascii_case(extension))
}

/// The format of an `XlFileFormat` number.
fn file_format(number: i64) -> Result<SaveFormat, AutoError> {
    FORMATS
        .iter()
        .find(|(known, ..)| *known == number)
        .map(|(.., format)| *format)
        .ok_or_else(|| AutoError::not_modelled(format!("Workbook.SaveAs FileFormat {number}"), "dc-nqe35"))
}

fn extension_of(format: SaveFormat) -> &'static str {
    FORMATS.iter().find(|(.., known)| *known == format).map_or("xlsx", |(_, extension, _)| extension)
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
        // A macro may have opened or closed workbooks too.
        self.follow();
        answer
    }
    fn own_members(&self, target: &ObjectRef) -> &'static [Member] {
        if matches!(target.key, ObjectKey::Application) { &*OWN_MEMBERS } else { &[] }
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
