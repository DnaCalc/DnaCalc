//! Shared application composition of CalcHost and CalcVBA. One project session owns
//! worksheet functions and automatic document events, including projects read from files,
//! and routes every Excel/Office member call to `calc_host::automation::WorkbookAutomation`
//! (docs/architecture/OBJECT_MODEL.md section 8, dc-piw0.5).
use calc_host::{
    BeforeSaveOutcome, HostState, SaveOperation, WorkbookEventHandler,
    automation::{AutomationHost, InputBoxAnswer, InputBoxQuestion, WorkbookAutomation},
};
use calc_object_model::{AutoError, AutoValue, profile::ApplicationHost};
use calc_value::{GridArea, ReferenceLike, SheetId};
use calc_vba::dialog::Served;
use calc_vba::events::{EventSource, LoadedProject, ModuleKind, ProjectModule};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

mod addin;
mod addins;
#[cfg(not(target_arch = "wasm32"))]
pub mod macro_files;
mod application_events;
use calc_host::automation::{ApplicationEvent, PrintJob};
mod ribbon;
mod referenced;
mod forms;
mod trust;
pub use calc_vba::policy::OutsideCall;
pub use addin::{VbaAddin, excel_path};
pub use addins::{MACRO_STEPS, LoadedVbaAddin, VbaAddinFile, VbaAddins, is_vba_addin};
pub use calc_doc::{RibbonDocument, RibbonElement, RibbonKind};
pub use calc_doc::RibbonInput;
pub use calc_vba::{Backend, JitDecline, JitReport};
pub use trust::{FileOrigin, GrantReason, MacroBlock, ProjectGrant, VbaPolicy};

pub struct WorkbookEvents {
    project: LoadedProject,
    automation: Rc<WorkbookAutomation>,
    sheets: BTreeMap<SheetId, EventSource>,
    module_kinds: BTreeMap<String, ModuleKind>,
    book: Option<EventSource>,
    application_events: Option<EventSource>,
    max_steps: u64,
    file_project: bool,
    automatic_events: bool,
    /// Why a file's project runs; `None` for source modules a person loaded.
    grant: Option<ProjectGrant>,
    /// The policy's audit log the project's hosts write to (a granted file project only).
    audit: Option<calc_vba::policy::AuditHandle>,
    /// Every procedure run through the command route, in order (dc-vba-command-es70w).
    invocations: std::cell::RefCell<Vec<InvocationRecord>>,
    /// The application the project's macros run against; it holds the files they wrote.
    application: Rc<VbaAutomationHost>,
    /// VBA opened this workbook (`Workbooks.Open`): Excel runs no `Auto_Open` then.
    opened_by_program: std::cell::Cell<bool>,
    /// The page that answers what waits in this project outside a macro of the page's own.
    page: calc_vba::events::EventPage,
    /// The next event delivered is the last one that waited.
    resumes: Cell<bool>,
    /// The sheets with controls on CalcForms, the modules that hold these, and the controls' places in the file.
    sheet_controls: Vec<(SheetId, String, ControlPlaces)>,
    /// The state from which each control on a sheet was made.
    control_states: Vec<ControlState>,
    /// The controls that go with the cells of the edit being made.
    moving: std::cell::RefCell<MovingControls>,
    /// The cells under each control that the last such edit placed, and where it put it. A hidden row has no points, so they
    /// can't be told from the place.
    placed: std::cell::RefCell<Vec<(SheetId, String, [f32; 4], calc_doc::model::ChartAnchor)>>,
    /// The cells of the controls on each sheet's module as they were last told, and what they were read from.
    followed: std::cell::RefCell<(Option<calc_host::ActiveXCellsState>, Vec<(String, String)>)>,
    /// The event just delivered waits.
    paused: Cell<bool>,
    /// Whether a handler of the click being told has cancelled it so far.
    click_cancelled: Cell<bool>,
    /// A macro the application started waits at this prompt.
    waiting_macro: std::cell::RefCell<Option<(DialogQuestion, PausedMacro)>>,
    /// What the projects of other workbooks may know of this one.
    shared: std::cell::OnceCell<Rc<calc_vba::shared_projects::SharedProject>>,
}

pub use command::{shown_shape, 
    Denial, InvocationKind, InvocationRecord, MacroProgress, Outcome, PausedMacro, PausedPrompt, ProcedureArg, ProcedureEntry,
    ProcedureKind, ProcedureResult,
};
pub use calc_vba::{
    DialogAnswer, DialogAnswers, DialogCall, DialogHelp, DialogQuestion, DialogReply, InputBoxHandler, MsgBoxHandler,
};
pub use calc_vba::files;
/// UserForm windows: the presenter an application installs and the form model it draws (dc-3ir9d).
pub use calc_vba::{calcforms, forms as userforms};
mod command;
mod book;
pub use book::{ApplicationOptions, OpenedMacros, install_application, install_application_in, install_application_with, prepare_plain_workbook, read_object_model_ahead};

/// Each control's name, and its left, top, width and height in points.
type ControlPlaces = Vec<(String, [f64; 4])>;

struct VbaAutomationHost {
    events_enabled: Cell<bool>,
    default_file_path: Option<String>,
    /// The project `Application.Run` resolves its target in (set once the owner exists).
    owner: std::cell::RefCell<std::rc::Weak<WorkbookEvents>>,
    /// Files macro members wrote (Chart.Export), in order. This crate is portable and touches no
    /// file system: the shell takes them with [`WorkbookEvents::take_output_files`] and puts them
    /// where its platform keeps files (a download in the browser, a file on the desktop).
    files: std::cell::RefCell<Vec<(String, Vec<u8>)>>,
    view_requests: std::cell::RefCell<Option<Vec<calc_skin::ViewRequest>>>,
    /// Whether `Application.DisplayAlerts` was on when the running command began.
    alerts_were_on: Cell<bool>,
    /// Whether the project's macros run at the level Guarded.
    guarded: bool,
    worksheet_controls: BTreeMap<SheetId, Vec<String>>,
    /// What a macro last gave `Application.Visible`.
    visible: Cell<bool>,
}

impl VbaAutomationHost {
    fn new(worksheet_controls: BTreeMap<SheetId, Vec<String>>, default_file_path: Option<String>, guarded: bool) -> Self {
        Self {
            events_enabled: Cell::new(true),
            default_file_path,
            owner: Default::default(),
            files: Default::default(),
            view_requests: Default::default(),
            alerts_were_on: Cell::new(false),
            guarded,
            worksheet_controls,
            visible: Cell::new(true),
        }
    }
}

impl ApplicationHost for VbaAutomationHost {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, name: &str, arguments: &[AutoValue]) -> Result<AutoValue, AutoError> {
        match self.owner.borrow().upgrade() {
            Some(owner) => owner.application_run(name, arguments),
            None => Err(AutoError::not_modelled("_Application.Run", "dc-piw0")),
        }
    }
    fn events_enabled(&self) -> bool {
        self.events_enabled.get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.events_enabled.set(enabled);
    }
    fn visible(&self) -> Result<bool, AutoError> {
        Ok(self.visible.get())
    }
    /// The value is kept, and the window stays: a macro that ends early would leave the person without one.
    fn set_visible(&self, visible: bool) -> Result<(), AutoError> {
        self.visible.set(visible);
        Ok(())
    }
    fn user_control(&self) -> Result<bool, AutoError> {
        Ok(true)
    }
    /// The changes to open workbooks are discarded unasked only where the macros have full rights.
    fn quit(&self) -> Result<(), AutoError> {
        let owner = self.owner.borrow().upgrade();
        let runtime = owner.as_ref().map(|owner| owner.automation.runtime());
        match runtime.is_some_and(|runtime| runtime.ask_to_quit(self.guarded || runtime.display_alerts())) {
            true => Ok(()),
            false => Err(AutoError::not_modelled("_Application.Quit in a page", "dc-4ov5z")),
        }
    }
    fn close_after_macro(&self, workbook: u64, ask: bool) -> Result<(), AutoError> {
        let owner = self.owner.borrow().upgrade();
        match owner.is_some_and(|owner| owner.automation.runtime().ask_to_close(workbook, self.guarded || ask)) {
            // In Excel the code goes with its workbook: nothing after the Close runs, also not in what called it.
            true => {
                calc_vba::events::end_running_code();
                Ok(())
            }
            false => Err(AutoError::not_modelled("Workbook.Close of the workbook whose macro is running, in a page", "dc-oxh8w.75")),
        }
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        if let Some(owner) = self.owner.borrow().upgrade().filter(|owner| owner.project.has_mounted_files()) {
            return owner.project.write_file(path, bytes).expect("the files are mounted").map_err(|why| not_written(path, &why));
        }
        self.files.borrow_mut().push((path.to_owned(), bytes.to_vec()));
        Ok(())
    }
}

/// Excel's words for a file that it can't write; why macros may not write one is said in DNA Calc's.
fn not_written(path: &str, why: &str) -> AutoError {
    AutoError::excel(1004, match why == calc_vba::files::FILES_AT_GUARDED {
        true => format!("'{path}' could not be written: {why}"),
        false => format!(
            "Microsoft Excel cannot access the file '{path}'. There are several possible reasons:\n\n\u{2022} The file name or \
             path does not exist.\n\u{2022} The file is being used by another program.\n\u{2022} The workbook you are trying to save \
             has the same name as a currently open workbook."
        ),
    })
}

/// Workbooks are saved where the project's own file statements write. A project without files leaves them with its
/// other output.
impl calc_host::automation::WorkbookFiles for VbaAutomationHost {
    fn shown_path(&self, path: &str) -> String {
        self.owner.borrow().upgrade().and_then(|owner| owner.project.shown_path(path)).unwrap_or_else(|| path.to_owned())
    }
    fn program_path(&self, path: String) -> String {
        self.owner.borrow().upgrade().and_then(|owner| owner.project.host_path(&path)).unwrap_or(path)
    }
    fn full_path(&self, path: &str) -> String {
        self.owner.borrow().upgrade().and_then(|owner| owner.project.full_path(path)).unwrap_or_else(|| path.to_owned())
    }
    fn exists(&self, path: &str) -> bool {
        self.owner.borrow().upgrade().is_some_and(|owner| owner.project.file_exists(path))
    }
    fn read(&self, path: &str) -> Option<Result<Vec<u8>, AutoError>> {
        let owner = self.owner.borrow().upgrade()?;
        Some(owner.project.read_file(path)?.map_err(|why| match why == calc_vba::files::FILES_AT_GUARDED {
            true => AutoError::excel(1004, format!("'{path}' could not be opened: {why}")),
            false => book::not_found(path),
        }))
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        match self.owner.borrow().upgrade().and_then(|owner| owner.project.write_file(path, bytes)) {
            Some(written) => written.map_err(|why| not_written(path, &why)),
            None => self.write_file(path, bytes),
        }
    }
}

impl VbaAutomationHost {
    fn translate_picked_path(&self, raw: &str) -> Result<String, String> {
        let owner = self.owner.borrow().upgrade();
        if owner.as_ref().is_some_and(|owner| !owner.project.uses_windows_paths()) {
            return Ok(raw.to_owned());
        }
        let mapped = owner
            .and_then(|owner| owner.project.windows_path_for_host(std::path::Path::new(raw)));
        if let Some(windows) = mapped {
            return Ok(windows);
        }
        #[cfg(windows)]
        {
            return Ok(raw.replace('/', "\\"));
        }
        #[cfg(not(windows))]
        {
            Err(format!("picked path {raw:?} is outside the mounted Windows namespace"))
        }
    }
}

/// The run parks on this error, so VBA never sees it. A typed refusal would count as one in the run's report.
fn later() -> AutoError {
    AutoError::excel(1004, "The page has not answered yet")
}

impl AutomationHost for VbaAutomationHost {
    fn runs_guarded(&self) -> bool {
        self.guarded
    }
    fn workbook_files(&self) -> Option<&dyn calc_host::automation::WorkbookFiles> {
        Some(self)
    }

    fn path_separator(&self) -> &'static str {
        match self.owner.borrow().upgrade() {
            Some(owner) if !owner.project.uses_windows_paths() => "/",
            _ => "\\",
        }
    }

    /// A person is asked by whoever runs the macro, on every platform; `input_box` refuses a run that has nobody.
    /// `Application.Wait` parks the run or holds its thread, and refuses where neither can be.
    fn host_profile(&self) -> calc_host::portability::HostProfile {
        use calc_host::portability::{HostKind, HostProfile, Need, Provision};
        HostProfile::new(HostKind::local()).with_provision(Need::Dialog, Provision::Host).with_provision(Need::Block, Provision::Host)
    }

    fn worksheet_control(&self, sheet: SheetId, name: &str) -> Option<Result<AutoValue, AutoError>> {
        let control = self.worksheet_controls.get(&sheet)?.iter()
            .find(|saved| saved.eq_ignore_ascii_case(name))?;
        Some(Err(AutoError::not_modelled(
            format!("Worksheet ActiveX control {control}"),
            "dc-9zeyv",
        )))
    }

    fn moved_control(&self, sheet: SheetId, name: &str) -> Option<[f64; 4]> {
        self.owner.borrow().upgrade()?.moved_control(sheet, name)
    }

    fn default_file_path(&self) -> Option<&str> {
        self.default_file_path.as_deref()
    }

    fn pick_files(&self, dialog: &calc_object_model::FileDialog) -> Result<Option<Vec<String>>, AutoError> {
        match calc_vba::dialog::pick_files(dialog) {
            Some(Ok(DialogReply::Files(paths))) => return Ok(Some(paths)),
            Some(Ok(DialogReply::OwnFiles(paths))) => {
                let paths = paths.iter().map(|path| self.translate_picked_path(path)).collect::<Result<_, _>>();
                return paths.map(Some).map_err(|reason| AutoError::excel(1004, reason));
            }
            Some(Ok(DialogReply::Cancelled)) => return Ok(None),
            Some(Ok(_)) => return Err(AutoError::excel(1004, "The answer is not a file")),
            // The run waits here, or its caller is told why the dialog cannot be shown.
            Some(Err(reason)) => return Err(AutoError::excel(1004, reason)),
            None => {}
        }
        let (title, translate) = (dialog.title.as_deref(), |raw: &str| self.translate_picked_path(raw));
        let picked = if dialog.save {
            calc_vba::dialog::file_save(title, translate)
        } else {
            calc_vba::dialog::file_open(title, translate)
        };
        match picked {
            Some(Ok(picked)) => Ok(picked.map(|path| vec![path])),
            Some(Err(reason)) => Err(AutoError::excel(75, reason)),
            None => Err(AutoError::NotAvailableHere {
                capability: calc_object_model::descriptor::Need::FileDialog,
                route: Some("DNA Calc desktop"),
                subject: match (dialog.folder, dialog.save) {
                    (true, _) => "FileDialog.Show",
                    (false, true) => "_Application.GetSaveAsFilename",
                    (false, false) => "_Application.GetOpenFilename",
                }
                .into(),
            }),
        }
    }

    fn confirm(&self, text: &str, accept: &str, reason: &'static str) -> Option<Result<bool, AutoError>> {
        Some(match calc_vba::dialog::confirm(text, accept, reason, None)? {
            Ok(reply) => Ok(matches!(reply, DialogReply::Confirmed)),
            Err(why) => Err(AutoError::excel(1004, why)),
        })
    }

    fn open_address(&self, address: &str) -> Option<Result<(), AutoError>> {
        let text = format!("A macro in this workbook wants to open this address:\n\n{address}");
        Some(match calc_vba::dialog::confirm(&text, "Open", "open-address", Some(address))? {
            Ok(_) => Ok(()),
            Err(why) => Err(AutoError::excel(1004, why)),
        })
    }

    fn fit_contents(&self, area: GridArea, rows: bool) -> Option<Result<Vec<(u32, f64)>, AutoError>> {
        let served = calc_vba::dialog::serve(|| Some(DialogQuestion::FitContents { area, rows }))?;
        Some(match served {
            Served::Reply(DialogReply::Sizes(sizes)) => Ok(sizes),
            Served::Later => Err(later()),
            Served::CannotWait => Err(AutoError::not_modelled("Range.AutoFit where the macro cannot wait for the page", "dc-z412h")),
            _ => Err(AutoError::not_modelled("Range.AutoFit: the page could not measure this text", "dc-igr0p")),
        })
    }

    fn print_sheets(&self, job: &PrintJob, begin: &mut dyn FnMut() -> bool) -> Option<Result<(), AutoError>> {
        let served = calc_vba::dialog::serve(|| {
            let PrintJob { sheets, areas, pages, copies, preview } = job.clone();
            begin().then_some(DialogQuestion::Print { sheets, areas, pages, copies, preview })
        })?;
        Some(match served {
            Served::Withdrawn | Served::Reply(DialogReply::Printed | DialogReply::Cancelled) => Ok(()),
            Served::Later => Err(later()),
            Served::CannotWait => Err(AutoError::not_modelled("Printing where the macro cannot wait for the page", "dc-z412h")),
            Served::Reply(_) => Err(AutoError::NotAvailableHere {
                capability: calc_object_model::descriptor::Need::Print,
                route: None,
                subject: "_Worksheet.PrintOut".into(),
            }),
        })
    }

    fn wait_until(&self, time: f64, seconds: f64) -> Option<Result<(), AutoError>> {
        match calc_vba::dialog::serve(|| (seconds > 0.0).then_some(DialogQuestion::Until { time }))? {
            Served::Reply(DialogReply::TimeReached) | Served::Withdrawn => Some(Ok(())),
            Served::Later => Some(Err(later())),
            // The run cannot be parked here, or its page has no clock.
            Served::CannotWait | Served::Reply(_) => None,
        }
    }

    fn local_time(&self) -> Option<f64> {
        #[cfg(not(target_arch = "wasm32"))]
        return calc_vba::files::native_vba_clock()();
        #[cfg(target_arch = "wasm32")]
        None
    }

    fn date_from_text(&self, text: &str) -> Option<f64> {
        calc_vba::files::date_from_text(text)
    }

    fn input_box(&self, question: &InputBoxQuestion) -> Result<InputBoxAnswer, AutoError> {
        let InputBoxQuestion { prompt, title, default, position, help, type_mask } = question.clone();
        let asked = calc_vba::dialog::application_input(&DialogQuestion::ApplicationInput {
            prompt,
            title,
            default,
            position,
            help: help.map(|(file, context)| DialogHelp { file, context }),
            type_mask,
        });
        match asked {
            Some(Ok(DialogReply::Value(value))) => Ok(InputBoxAnswer::Value(value)),
            Some(Ok(DialogReply::Range(address))) => Ok(InputBoxAnswer::Range(address)),
            Some(Ok(DialogReply::Cancelled)) => Ok(InputBoxAnswer::Cancelled),
            Some(Ok(_)) => Err(AutoError::excel(1004, "The answer is not an input box value")),
            // The run waits here, or its caller is told why the box cannot be shown.
            Some(Err(reason)) => Err(AutoError::excel(1004, reason)),
            None => Err(AutoError::NotAvailableHere {
                capability: calc_object_model::descriptor::Need::Dialog,
                route: None,
                subject: "_Application.InputBox".into(),
            }),
        }
    }

    fn with_invocation(
        &self,
        call: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
    ) -> Option<Result<AutoValue, AutoError>> {
        calc_vba::with_active_invocation(call)
    }
    fn with_session(
        &self,
        _call: &mut dyn FnMut(&calc_host::HostSession) -> Result<AutoValue, AutoError>,
    ) -> Result<AutoValue, AutoError> {
        Err(AutoError::not_modelled(
            "Automation session outside a workbook event or worksheet invocation",
            "dc-piw0",
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleTarget {
    Standard,
    Class,
    /// A saved worksheet component that has lost its worksheet association.
    DetachedWorksheet,
    /// A saved workbook component that is no longer named by the workbook.
    DetachedWorkbook,
    /// A UserForm (designer) module.
    Form,
    Workbook,
    Worksheet(SheetId),
    /// A chart sheet document bound by its persisted code name.
    Chart(SheetId),
}

#[derive(Clone, Debug)]
pub struct ModuleSource {
    pub name: String,
    pub source: String,
    pub target: ModuleTarget,
}

#[derive(Debug)]
pub enum FileProjectError {
    Read(calc_host::VbaReadError),
    /// CalcVBA could not read the project part (its storage, directory, code page or text).
    Project(String),
    DocumentIdentity(String),
    UnsupportedModule(String),
    Preparation(String),
}
impl std::fmt::Display for FileProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "workbook VBA project (dc-snz): ")?;
        match self {
            Self::Read(error) => error.fmt(f),
            Self::Project(error) => write!(f, "invalid VBA project: {error}"),
            Self::DocumentIdentity(name) => write!(f, "ambiguous document code name {name:?}"),
            Self::UnsupportedModule(name) => write!(
                f,
                "unbound document module {name:?} is not modelled (dc-1nbp.7)"
            ),
            Self::Preparation(error) => f.write_str(error),
        }
    }
}
impl std::error::Error for FileProjectError {}

fn read_file_project(
    host: &HostState,
    read: fn(&[u8]) -> Result<calc_vba::OfficeProject, String>,
) -> Result<Option<(calc_vba::OfficeProject, calc_host::VbaProjectPart)>, FileProjectError> {
    // CalcDoc hands over the project part as a blob (as edited since the load, when it was).
    // CalcVBA reads its storage and source.
    host.vba_project(&Default::default())
        .map_err(FileProjectError::Read)?
        .map(|part| {
            read(&part.bytes)
                .map(|project| (project, part))
                .map_err(FileProjectError::Project)
        })
        .transpose()
}

/// Takes an edit the debugger's run took (dc-lgrtp) into the workbook's VBA project: `code` is the
/// edited module's code as the VBE shows it, as the debug host hands it over (`calc-vba-debug`'s
/// `Options::on_edit`, [`calc_vba::debug::DebugModule::code`]). The module keeps its kind, its stream and its
/// attributes. The project the host reads from now on is the edited one, and the workbook saved
/// next carries it ([`calc_host::HostSession::set_vba_project`]). Nothing is compiled or run.
/// Call it after the recalculation or macro the run belongs to returned, not from inside it.
pub fn take_debugger_edit(
    session: &mut calc_host::HostSession,
    name: &str,
    code: &str,
) -> Result<(), FileProjectError> {
    let Some((project, _)) = read_file_project(session.host(), calc_vba::read_office_project)? else {
        return Err(FileProjectError::Project(
            "the workbook has no VBA project for the edit".to_owned(),
        ));
    };
    let module = project
        .modules()
        .iter()
        .find(|module| module.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| FileProjectError::Project(format!("the project has no module {name:?}")))?;
    let changed = project
        .with_module(&module.name, module.kind, code)
        .and_then(|changed| changed.to_blob())
        .map_err(FileProjectError::Project)?;
    session.set_vba_project(changed);
    // The new project makes the controls on the sheets again, from how they are now.
    session.keep_controls();
    Ok(())
}

/// Writes the workbook's VBA project as it now stands to a new folder for an editor
/// ([`calc_vba::OfficeProject::export_folder`]). `None`: the workbook has no project. Nothing is
/// compiled or run.
#[cfg(not(target_arch = "wasm32"))]
pub fn export_file_project(
    host: &HostState,
    folder: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, FileProjectError> {
    read_file_project(host, calc_vba::read_office_project)?
        .map(|(project, _)| project.export_folder(folder).map_err(FileProjectError::Project))
        .transpose()
}

/// Takes the text an editor gives a module's exported file ([`export_file_project`]) into the
/// workbook's VBA project, as [`take_debugger_edit`] takes the module's code. The lines above the
/// code that only the file has (`VERSION`, a form's design) and the `Attribute` lines are left out:
/// the module keeps its own.
#[cfg(not(target_arch = "wasm32"))]
pub fn take_editor_text(
    session: &mut calc_host::HostSession,
    name: &str,
    text: &str,
) -> Result<(), FileProjectError> {
    let is = |line: &str, word: &str| line.trim_start().get(..word.len()).is_some_and(|start| start.eq_ignore_ascii_case(word));
    let code = if is(text, "VERSION ") {
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            if is(line, "Attribute VB_") {
                break;
            }
            at += line.len();
        }
        if at == text.len() {
            return Err(FileProjectError::Project(format!("the file of {name} has no Attribute VB_Name line")));
        }
        &text[at..]
    } else {
        text
    };
    take_debugger_edit(session, name, &calc_vba::debug::file_code(code))
}

/// Takes the project in a folder that [`export_file_project`] wrote, as its files now are, into the
/// workbook in place of its own: an editor added, renamed or removed a module. Nothing is compiled
/// or run.
#[cfg(not(target_arch = "wasm32"))]
pub fn take_project_folder(
    session: &mut calc_host::HostSession,
    basproj: &std::path::Path,
) -> Result<(), FileProjectError> {
    let Some((project, _)) = read_file_project(session.host(), calc_vba::read_office_project)? else {
        return Err(FileProjectError::Project("the workbook has no VBA project".to_owned()));
    };
    let changed = project
        .read_folder(basproj)
        .and_then(|changed| changed.to_blob())
        .map_err(FileProjectError::Project)?;
    session.set_vba_project(changed);
    session.keep_controls();
    Ok(())
}

/// Read the named VBA module for review without preparing or executing the project.
pub fn file_module_source(host: &HostState, name: &str) -> Result<Option<String>, FileProjectError> {
    Ok(read_file_project(host, calc_vba::read_office_project)?.and_then(|(project, _)| {
        project.modules().iter()
            .find(|module| module.name.eq_ignore_ascii_case(name))
            .map(|module| module.source.clone())
    }))
}

/// The name and code of every VBA module of the file, in the project's order. Nothing is prepared or executed.
pub fn file_module_sources(host: &HostState) -> Result<Vec<(String, String)>, FileProjectError> {
    Ok(read_file_project(host, calc_vba::read_office_project)?.map_or_else(Vec::new, |(project, _)| {
        project.modules().iter().map(|module| (module.name.clone(), module.source.clone())).collect()
    }))
}

/// The macros that Excel's Macro box lists, each with its module before it, by name: the Subs of modules and documents that
/// are not Private and take no arguments. Nothing is prepared or executed.
pub fn file_macro_names(host: &HostState) -> Result<Vec<String>, FileProjectError> {
    let Some((project, _)) = read_file_project(host, calc_vba::read_office_project)? else { return Ok(Vec::new()) };
    let mut names: Vec<String> = project.modules().iter()
        .filter(|module| matches!(module.kind, calc_vba::OfficeModuleKind::Standard | calc_vba::OfficeModuleKind::Document))
        .flat_map(|module| {
            let code = calc_vba::debug::module_code(&module.source);
            listed_macros(&code).into_iter().map(|name| format!("{}.{name}", module.name)).collect::<Vec<_>>()
        })
        .collect();
    names.sort_by_cached_key(|name| name.to_ascii_lowercase());
    Ok(names)
}

/// The Subs of a module's code that a person can run from the Macro box.
fn listed_macros(code: &str) -> Vec<String> {
    let mut words = |line: &str| -> Option<String> {
        let mut rest = line.trim_start();
        loop {
            let (word, after) = rest.split_once(char::is_whitespace)?;
            rest = after.trim_start();
            if word.eq_ignore_ascii_case("Sub") {
                break;
            }
            if !["Public", "Static"].iter().any(|own| word.eq_ignore_ascii_case(own)) {
                return None;
            }
        }
        let end = rest.find(|letter: char| !letter.is_alphanumeric() && letter != '_').unwrap_or(rest.len());
        let (name, after) = rest.split_at(end);
        let arguments = after.trim_start().strip_prefix('(').is_some_and(|inside| !inside.trim_start().starts_with(')'));
        (!name.is_empty() && !arguments).then(|| name.to_owned())
    };
    let whole = code.replace("\r\n", "\n").replace(" _\n", " ");
    // Excel leaves out a module that keeps its macros to its own project.
    let private = whole.lines().any(|line| line.split_whitespace().take(3).map(str::to_ascii_lowercase).eq(["option", "private", "module"]));
    if private { Vec::new() } else { whole.lines().filter_map(&mut words).collect() }
}

/// Inspect the saved workbook's VBA source and object-model descriptor needs for the requested
/// host profiles.
pub fn file_portability(
    host: &HostState,
    kinds: &[calc_host::portability::HostKind],
) -> Result<Vec<Option<calc_vba::office::PortabilityAnalysis>>, FileProjectError> {
    let project = read_file_project(host, calc_vba::read_office_project)?
        .map(|(project, part)| workbook_members(host, &project, &part.bytes).map(|members| (project, members)))
        .transpose()?;
    kinds
        .iter()
        .map(|kind| {
            project
                .as_ref()
                .map(|(project, members)| project.portability_in_workbook(*kind, members))
                .transpose()
                .map_err(FileProjectError::Preparation)
        })
        .collect()
}

/// The controls of the workbook's forms and sheets, which preparation declares in their modules.
fn workbook_members(
    host: &HostState,
    project: &calc_vba::OfficeProject,
    bytes: &[u8],
) -> Result<calc_vba::office::WorkbookMembers, FileProjectError> {
    let mut members = calc_vba::office::WorkbookMembers::default();
    for module in project.modules() {
        if module.kind == calc_vba::OfficeModuleKind::Designer {
            let design = forms::design_of(bytes, &module.name, project.code_page());
            let source = calcforms::declare_members(&module.source, &design);
            members.forms.insert(module.name.clone(), source);
        }
    }
    for (name, sheet) in host.vba_document_names().map_err(FileProjectError::Read)? {
        if let Some(sheet) = sheet {
            let controls = host.active_x_controls(sheet);
            members.references.add_worksheet_controls(
                &name,
                controls.into_iter().map(|control| (control.name, control.class_id)),
            );
        }
    }
    Ok(members)
}

/// References that the current host cannot resolve, including libraries unused by any procedure.
pub fn dormant_references(
    report: &calc_vba::office::PortabilityReport,
) -> impl Iterator<Item = &calc_vba::office::PortabilityReference> {
    report.references.iter().filter(|reference| {
        reference.state == calc_vba::office::TypeLibraryState::Unknown
    })
}

/// Lend the call of the formula whose VBA function runs. `false` when no formula calls VBA.
pub fn lend_formula(call: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext)) -> bool {
    calc_vba::with_active_invocation(call).is_some()
}

/// Procedure status counts `(runs, may_stop, cannot_run)` from a portability analysis.
pub fn portability_counts(
    analysis: Option<&calc_vba::office::PortabilityAnalysis>,
) -> (usize, usize, usize) {
    analysis.map_or((0, 0, 0), calc_vba::office::PortabilityAnalysis::counts)
}

/// The workbook review shown in the CLI and the workbook's portability badge
/// ([`calc_vba::office::PortabilityAnalysis::review`]; `no_vba` without a project).
pub fn portability_review(
    analysis: Option<&calc_vba::office::PortabilityAnalysis>,
) -> &'static str {
    analysis.map_or("no_vba", calc_vba::office::PortabilityAnalysis::review)
}

/// Where a project loads: the files and policy it is given ([`calc_vba::LoadContext`]), the runtime it joins and, when a page or other face already holds the
/// workbook, the identity [`calc_host::automation::HostRuntime::adopt`] issued for it (dc-uhw52). Every production
/// caller names its runtime; [`Placement::thread_default`] is for tests and tools that own none.
#[derive(Clone)]
pub struct Placement {
    runtime: Rc<calc_host::automation::HostRuntime>,
    workbook: Option<u64>,
    context: calc_vba::LoadContext,
}

impl Placement {
    /// The scope joins `workbook` of `runtime`.
    pub fn in_runtime(runtime: &Rc<calc_host::automation::HostRuntime>, workbook: u64) -> Self {
        Self { runtime: runtime.clone(), workbook: Some(workbook), context: Default::default() }
    }
    /// The scope joins `runtime` and takes a new workbook identity (a workbook no face holds yet).
    pub fn new_book_in(runtime: &Rc<calc_host::automation::HostRuntime>) -> Self {
        Self { runtime: runtime.clone(), workbook: None, context: Default::default() }
    }
    /// Load with the files and policy of `context`. A file project's grant can only make its policy stricter.
    pub fn with_context(mut self, context: calc_vba::LoadContext) -> Self {
        self.context = context;
        self
    }
    /// Load with `files` mounted.
    pub fn with_files(self, files: files::FileSession) -> Self {
        let context = self.context.clone().with_files(files);
        self.with_context(context)
    }
    /// The files and policy the scope loads with.
    pub fn context(&self) -> &calc_vba::LoadContext {
        &self.context
    }
    /// The runtime the scope joins.
    pub fn runtime(&self) -> &Rc<calc_host::automation::HostRuntime> {
        &self.runtime
    }
    /// The calling thread's default runtime, for tests and tools that own no runtime.
    pub fn thread_default() -> Self {
        Self::new_book_in(&calc_host::automation::HostRuntime::thread_default())
    }
}

/// Preparation executes no handlers or worksheet functions. Failure never publishes
/// a partially loaded registry or substitutes the file's cached values. `grant` is the reason the
/// file's project may run at all ([`ProjectGrant`]).
pub fn prepare_file_project(
    placement: &Placement,
    grant: &ProjectGrant,
    host: &HostState,
    name: &str,
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
) -> Result<Option<Rc<WorkbookEvents>>, FileProjectError> {
    prepare_file_project_with_events(placement, grant, host, name, max_steps, backend, true)
}

/// A disabled-events admission still compiles every module. Its owner refuses
/// event delivery if a caller later enables events without preparing again.
pub fn prepare_file_project_with_events(
    placement: &Placement,
    grant: &ProjectGrant,
    host: &HostState,
    name: &str,
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
    automatic_events: bool,
) -> Result<Option<Rc<WorkbookEvents>>, FileProjectError> {
    prepare_file_project_selected(
        placement,
        grant,
        host,
        name,
        max_steps,
        Compile::Run(backend),
        automatic_events,
    )
}

/// [`prepare_file_project_with_events`] compiled for the debugger (dc-jz14k.16): the file's
/// project runs on VM3, every call in frames, and [`WorkbookEvents::debugger`] gives its session
/// to the host's debug agent. The host installs it in place of the running project when the user
/// turns debugging on.
pub fn prepare_file_project_for_debugging(
    placement: &Placement,
    grant: &ProjectGrant,
    host: &HostState,
    name: &str,
    max_steps: u64,
    automatic_events: bool,
) -> Result<Option<Rc<WorkbookEvents>>, FileProjectError> {
    prepare_file_project_selected(
        placement,
        grant,
        host,
        name,
        max_steps,
        Compile::Debug,
        automatic_events,
    )
}

/// How a project compiles: to run (on the backend given, or the JIT where admitted) or for the
/// debugger (VM3 with a source map).
#[derive(Clone, Copy)]
enum Compile {
    Run(Option<calc_vba::Backend>),
    Debug,
}

fn prepare_file_project_selected(
    placement: &Placement,
    grant: &ProjectGrant,
    host: &HostState,
    name: &str,
    max_steps: u64,
    compile: Compile,
    automatic_events: bool,
) -> Result<Option<Rc<WorkbookEvents>>, FileProjectError> {
    let read = match compile {
        Compile::Run(_) => calc_vba::read_office_project_for_execution,
        Compile::Debug => calc_vba::read_office_project,
    };
    let Some((project, part)) = read_file_project(host, read)? else {
        return Ok(None);
    };
    let mut references =
        calc_vba::events::ProjectReferences::of(&project).map_err(FileProjectError::Preparation)?;
    let shared = referenced::shared(&project, name);
    references.set_shared(shared.is_some());
    referenced::find(placement, grant, &project, name).into_iter().for_each(|other| references.add_project(other));
    let mut form_designs = BTreeMap::new();
    let mut documents = BTreeMap::new();
    for (name, sheet) in host
        
        .vba_document_names()
        .map_err(FileProjectError::Read)?
    {
        let key = calc_value::fold_workbook_name(&name);
        if name.is_empty() || documents.insert(key, (name.clone(), sheet)).is_some() {
            return Err(FileProjectError::DocumentIdentity(name));
        }
    }
    let mut detached_worksheet = false;
    let mut detached_workbook = false;
    let mut modules = project
        .modules()
        .iter()
        .map(|module| {
            let target = match module.kind {
                calc_vba::OfficeModuleKind::Standard => ModuleTarget::Standard,
                calc_vba::OfficeModuleKind::Class => {
                    if documents.contains_key(&calc_value::fold_workbook_name(&module.name)) {
                        return Err(FileProjectError::DocumentIdentity(module.name.clone()));
                    }
                    ModuleTarget::Class
                }
                calc_vba::OfficeModuleKind::Document => {
                    match documents.get(&calc_value::fold_workbook_name(&module.name)) {
                        Some((_, Some(sheet))) => {
                            let tab = host.model().sheet_by_id(*sheet);
                            if tab.is_some_and(|tab| tab.kind() == calc_doc::model::SheetKind::Chart) {
                                ModuleTarget::Chart(*sheet)
                            } else {
                                ModuleTarget::Worksheet(*sheet)
                            }
                        }
                        Some((_, None)) => ModuleTarget::Workbook,
                        None if module.document.as_deref() == Some("Excel.Worksheet") => {
                            detached_worksheet = true;
                            ModuleTarget::DetachedWorksheet
                        }
                        None if module.document.as_deref() == Some("Excel.Workbook") => {
                            detached_workbook = true;
                            ModuleTarget::DetachedWorkbook
                        }
                        None => return Err(FileProjectError::UnsupportedModule(module.name.clone())),
                    }
                }
                calc_vba::OfficeModuleKind::Designer => {
                    // A designer module loads as a form class with a default instance.
                    if documents.contains_key(&calc_value::fold_workbook_name(&module.name)) {
                        return Err(FileProjectError::DocumentIdentity(module.name.clone()));
                    }
                    ModuleTarget::Form
                }
            };
            if target == ModuleTarget::Form {
                form_designs.insert(module.name.clone(), forms::design_of(&part.bytes, &module.name, project.code_page()));
            }
            Ok(ModuleSource {
                name: module.name.clone(),
                source: module.source.clone(),
                target,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    // A sheet that a macro made has no module in the file, but its controls need one, as in Excel, where every sheet has one.
    let adds_controls = modules.iter().any(|module| adds_controls(&module.source));
    add_missing_worksheet_modules(host, &documents, &mut modules, |sheet| {
        detached_worksheet || adds_controls || !host.active_x_controls(sheet).is_empty()
    });
    let sheet_designs: Vec<_> = modules
        .iter()
        .filter_map(|module| match module.target {
            ModuleTarget::Worksheet(sheet) => {
                Some(SheetDesign { module: module.name.clone(), sheet, controls: controls_now(host, sheet) })
            }
            _ => None,
        })
        .filter(|design| !design.controls.is_empty())
        .collect();
    if detached_workbook && !modules.iter().any(|module| module.target == ModuleTarget::Workbook) {
        let used: BTreeSet<_> = documents
            .iter()
            .filter(|(_, (_, sheet))| sheet.is_some())
            .map(|(key, _)| key.clone())
            .chain(modules.iter().map(|module| calc_value::fold_workbook_name(&module.name)))
            .collect();
        let name = std::iter::once("ThisWorkbook".to_owned())
            .chain((1..).map(|index| format!("ThisWorkbook{index}")))
            .find(|name| !used.contains(&calc_value::fold_workbook_name(name)))
            .expect("finite set of workbook and module names");
        modules.push(ModuleSource { name, source: String::new(), target: ModuleTarget::Workbook });
    }
    prepare_project(
        placement,
        host,
        name,
        &modules,
        &form_designs,
        &sheet_designs,
        &references,
        max_steps,
        compile,
        Some(grant.clone()),
        automatic_events,
    )
    .map(|project| {
        if let Some(shared) = shared {
            let _ = project.shared.set(Rc::new(shared));
        }
        Some(project)
    })
    .map_err(FileProjectError::Preparation)
}

/// The ActiveX controls of a sheet with the state and the place they have now.
fn controls_now(host: &HostState, sheet: SheetId) -> Vec<calc_doc::SheetActiveXControl> {
    let mut controls = host.active_x_controls(sheet);
    for control in &mut controls {
        let kept = control.data_part.as_deref().and_then(|part| host.active_x_state(part));
        control.data = kept.map(<[u8]>::to_vec).or(control.data.take());
        if let Some(place) = host.active_x_place(sheet, control.id) {
            control.anchor = place.anchor.clone().or(control.anchor.take());
            control.hidden = place.hidden.unwrap_or(control.hidden);
        }
    }
    controls
}

/// Gives each worksheet that `needs` a module and has none an empty one. Excel does so too where it keeps the source of a
/// worksheet module that lost its sheet.
fn add_missing_worksheet_modules(
    host: &HostState,
    documents: &BTreeMap<String, (String, Option<SheetId>)>,
    modules: &mut Vec<ModuleSource>,
    needs: impl Fn(SheetId) -> bool,
) {
    let held = modules
        .iter()
        .filter_map(|module| match module.target {
            ModuleTarget::Worksheet(sheet) => Some(sheet),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let persisted = documents
        .values()
        .filter_map(|(name, sheet)| sheet.map(|sheet| (sheet, name)))
        .collect::<BTreeMap<_, _>>();
    let mut used = documents
        .keys()
        .cloned()
        .chain(modules.iter().map(|module| calc_value::fold_workbook_name(&module.name)))
        .collect::<BTreeSet<_>>();
    let mut names = (1..).map(|index| format!("Sheet{index}"));
    for sheet in host.model().sheets() {
        let id = sheet.id();
        if sheet.kind() != calc_doc::model::SheetKind::Worksheet
            || held.contains(&id)
            || !needs(id)
            || host.loaded().sheet(id).is_some_and(|loaded| {
                loaded.is_macro_sheet() || loaded.preserved_kind().is_some()
            })
        {
            continue;
        }
        let name = persisted
            .get(&id)
            .map(|&name| name.clone())
            .unwrap_or_else(|| {
                names
                    .find(|name| used.insert(calc_value::fold_workbook_name(name)))
                    .expect("finite set of worksheet and module names")
            });
        modules.push(ModuleSource {
            name,
            source: String::new(),
            target: ModuleTarget::Worksheet(id),
        });
    }
}

impl WorkbookEvents {
    /// Whether this runs the VBA project of the workbook's file. A workbook that a macro opened or made has none that runs.
    pub fn runs_file_project(&self) -> bool {
        self.file_project
    }

    /// The engine the project's VBA runs on.
    pub fn backend(&self) -> Backend {
        self.project.backend()
    }
    fn require_automatic_events(&self) -> Result<(), String> {
        if self.automatic_events {
            Ok(())
        } else {
            Err("file project was admitted with automatic events disabled; prepare it again before event delivery (dc-snz)".into())
        }
    }
    /// Publish the UDF registry and event owner only after the entire project is ready.
    pub fn install(self: Rc<Self>, session: &mut calc_host::HostSession) {
        let functions = self.functions();
        self.install_with_registry(session, functions);
    }
    /// Why the file's project runs ([`ProjectGrant`]); `None` for source modules a person loaded.
    pub fn grant(&self) -> Option<&ProjectGrant> {
        self.grant.as_ref()
    }
    /// The project's session under the debugger, when it was prepared for the debugger
    /// ([`prepare_for_debugging`], [`prepare_file_project_for_debugging`]).
    pub fn debugger(&self) -> Option<calc_vba::debug::DebugSession> {
        self.project.debugger()
    }
    /// Run `call` on the session a running macro or event of this project lent: `None` when
    /// nothing is lent or the loan is in use (`WorkbookAutomation::with_lent_session`, dc-dkxbo).
    pub fn with_lent_session<T>(
        &self,
        call: impl FnOnce(&mut calc_host::HostSession) -> T,
    ) -> Option<T> {
        self.automation.with_lent_session(call)
    }
    /// File providers may compose native entries before publishing the complete registry. The
    /// table holds the workbook's own project ([`calc_host::CallableTable::with_workbook_project`]):
    /// a call of a name it does not hold is #NAME?, as Excel gives it, not a refusal.
    pub fn functions(&self) -> calc_host::CallableTable {
        self.project.functions().with_workbook_project()
    }
    /// Synchronize the workbook session's `INFO("directory")` fact from VBA's file facet
    /// after any macro or document event runs (dc-xy16l).
    pub(crate) fn sync_current_directory(&self, session: &mut calc_host::HostSession) {
        if let Some(directory) = self.project.current_directory() {
            session.set_current_directory(Some(directory));
        }
    }

    pub fn install_with_registry(
        self: Rc<Self>,
        session: &mut calc_host::HostSession,
        functions: calc_host::CallableTable,
    ) {
        if self
            .grant
            .as_ref()
            .is_some_and(|grant| grant.policy() == calc_macro_security::VbaPolicy::Guarded)
            && session.formula_policy().level() == calc_macro_security::MacroSecurity::Unguarded
        {
            session.set_formula_policy(calc_host::FormulaPolicy::guarded());
        }
        calc_vba::region::set_region(self.automation.runtime().region_of_code(session.host().entry_environment().profile));
        self.sync_current_directory(session);
        // The project is what this workbook offers the other open workbooks' qualified calls (dc-snz.9).
        session.set_project_functions(Some(self.functions()));
        session.set_user_functions(functions);
        session.set_workbook_event_handler(Some(self.clone()));
        if self.application_events.is_some()
            && let Ok(workbook) = self.automation.workbook_identity()
        {
            let observer: Rc<dyn calc_host::automation::ApplicationEventObserver> = self.clone();
            self.automation.runtime().register_application_event_observer(workbook, session, Rc::downgrade(&observer));
        }
    }
}

/// Open-time activation is shared by the worker and native corpus runner. Source
/// replacements use `prepare`/`install` and do not replay Workbook_Open.
pub fn activate_file_project(
    placement: &Placement,
    grant: &ProjectGrant,
    session: &mut calc_host::HostSession,
    name: &str,
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
) -> Result<bool, FileProjectError> {
    open_file_project(placement, grant, session, name, max_steps, backend).map(|project| project.is_some())
}

/// [`activate_file_project`], returning the installed project, whose functions a host composes
/// with its add-ins' when it later publishes their table to the session.
pub fn open_file_project(
    placement: &Placement,
    grant: &ProjectGrant,
    session: &mut calc_host::HostSession,
    name: &str,
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
) -> Result<Option<Rc<WorkbookEvents>>, FileProjectError> {
    let project = prepare_file_project_with_events(
        placement,
        grant,
        session.host(),
        name,
        max_steps,
        backend,
        session.workbook_events_enabled(),
    )?;
    if let Some(project) = &project {
        project.clone().install(session);
        session.notify_workbook_open();
    }
    Ok(project)
}

pub fn prepare(
    placement: &Placement,
    host: &HostState,
    name: &str,
    modules: &[ModuleSource],
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
) -> Result<Rc<WorkbookEvents>, String> {
    prepare_project(
        placement,
        host,
        name,
        modules,
        &BTreeMap::new(),
        &[],
        &calc_vba::events::ProjectReferences::none(),
        max_steps,
        Compile::Run(backend),
        None,
        true,
    )
}

/// Saved forms by module name.
type FormDesigns = BTreeMap<String, calcforms::FormDesign>;

/// Whether the text of a module may put controls on sheets (`Sheet1.OLEObjects.Add`).
fn adds_controls(source: &str) -> bool {
    let source = source.to_ascii_lowercase();
    source.contains("oleobjects") && source.contains(".add")
}

/// The ActiveX controls that the file has on a worksheet, and the name of its module.
#[derive(Clone)]
struct SheetDesign {
    module: String,
    sheet: SheetId,
    controls: Vec<calc_doc::SheetActiveXControl>,
}

/// The running controls that go with the rows and columns an edit moves.
#[derive(Default)]
struct MovingControls {
    /// Those made before it.
    edits: Vec<calc_doc::model::AxisEdit>,
    controls: Vec<MovingControl>,
}

struct MovingControl {
    sheet: SheetId,
    module: String,
    name: String,
    /// In points, before the edit.
    place: [f32; 4],
    anchor: calc_doc::model::ChartAnchor,
    edit_as: Option<String>,
}

/// Whether the control `name`, which is at `place`, is where the file has it. The controls keep their places as Single. One
/// without a place in the file was moved before it was made.
fn stands_in_file(in_file: &[(String, [f64; 4])], name: &str, place: [f32; 4]) -> bool {
    let held = in_file.iter().find(|(own, _)| own.eq_ignore_ascii_case(name));
    held.is_some_and(|(_, held)| held.iter().zip(place).all(|(held, now)| (held - f64::from(now)).abs() <= 0.1))
}

/// The state from which a control on a sheet was made.
struct ControlState {
    sheet: SheetId,
    name: String,
    class: String,
    part: String,
    data: Vec<u8>,
    /// In points.
    size: (f64, f64),
    id: u32,
    anchor: Option<calc_doc::model::ChartAnchor>,
    hidden: bool,
    /// Its cells in the file.
    cells: calc_doc::SheetActiveXControl,
}

/// The state of the control `name` that a macro put on `sheet`.
fn new_control_state(host: &HostState, sheet: SheetId, name: &str) -> Option<ControlState> {
    let own = |control: &calc_doc::SheetActiveXControl| control.name.eq_ignore_ascii_case(name) && host.active_x_is_new(sheet, control.id);
    let control = host.active_x_controls(sheet).into_iter().find(own)?;
    let (_, _, width, height) = host.anchor_rectangle(sheet, control.anchor.as_ref()?);
    Some(ControlState {
        sheet,
        name: control.name.clone(),
        class: control.class_id.clone()?,
        part: control.data_part.clone()?,
        data: Vec::new(),
        size: (width, height),
        id: control.id,
        anchor: control.anchor,
        hidden: control.hidden,
        cells: control,
    })
}

/// The controls of `design` that CalcForms has, in points from the sheet's corner, and the others.
fn calcforms_controls(host: &HostState, design: &SheetDesign) -> (calcforms::SheetControls, Vec<calc_doc::SheetActiveXControl>) {
    let mut others = Vec::new();
    let mut controls = Vec::new();
    for saved in &design.controls {
        let class = saved.class_id.as_deref().unwrap_or_default();
        let Some(Ok(mut control)) = calcforms::read_sheet_control(&saved.name, class, saved.data.as_deref()) else {
            others.push(saved.clone());
            continue;
        };
        if let Some(anchor) = &saved.anchor {
            (control.left, control.top, control.width, control.height) = host.anchor_rectangle(design.sheet, anchor);
        }
        control.control_source.clone_from(&saved.linked_cell);
        control.row_source.clone_from(&saved.list_fill_range);
        control.visible = !saved.hidden;
        controls.push(control);
    }
    (calcforms::SheetControls { module: design.module.clone(), controls }, others)
}

/// [`prepare`] with the saved design of each form module named in `designs` (its controls are
/// members of the form class, as a workbook's designer storage makes them).
pub fn prepare_with_forms(
    placement: &Placement,
    host: &HostState,
    name: &str,
    modules: &[ModuleSource],
    designs: &BTreeMap<String, calcforms::FormDesign>,
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
) -> Result<Rc<WorkbookEvents>, String> {
    prepare_project(
        placement,
        host,
        name,
        modules,
        designs,
        &[],
        &calc_vba::events::ProjectReferences::of_source_libraries(&[("MSForms".into(), None)]),
        max_steps,
        Compile::Run(backend),
        None,
        true,
    )
}

/// [`prepare`] compiled for the debugger (dc-jz14k.16): see
/// [`prepare_file_project_for_debugging`].
pub fn prepare_for_debugging(
    placement: &Placement,
    host: &HostState,
    name: &str,
    modules: &[ModuleSource],
    max_steps: u64,
) -> Result<Rc<WorkbookEvents>, String> {
    prepare_project(
        placement,
        host,
        name,
        modules,
        &BTreeMap::new(),
        &[],
        &calc_vba::events::ProjectReferences::none(),
        max_steps,
        Compile::Debug,
        None,
        true,
    )
}

/// CalcVBA's fast route for event handlers takes most code but not all, and refuses a document whose handlers reach
/// something it can't, such as `Err` as an object. VM3 runs such handlers as any other macro, which is how it runs a
/// project under the debugger, so the project is loaded that way instead of being refused.
#[allow(clippy::too_many_arguments)]
fn prepare_project(
    placement: &Placement,
    host: &HostState,
    name: &str,
    modules: &[ModuleSource],
    form_designs: &FormDesigns,
    sheet_designs: &[SheetDesign],
    references: &calc_vba::events::ProjectReferences,
    max_steps: u64,
    compile: Compile,
    grant: Option<ProjectGrant>,
    automatic_events: bool,
) -> Result<Rc<WorkbookEvents>, String> {
    let prepare = |compile| {
        prepare_project_compiled(
            placement,
            host,
            name,
            modules,
            form_designs,
            sheet_designs,
            references,
            max_steps,
            compile,
            grant.clone(),
            automatic_events,
        )
    };
    match (prepare(compile), compile) {
        (Err(refusal), Compile::Run(_)) if calc_vba::events::is_fast_handler_refusal(&refusal) => prepare(Compile::Debug),
        (prepared, _) => prepared,
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_project_compiled(
    placement: &Placement,
    host: &HostState,
    name: &str,
    modules: &[ModuleSource],
    form_designs: &FormDesigns,
    sheet_designs: &[SheetDesign],
    references: &calc_vba::events::ProjectReferences,
    max_steps: u64,
    compile: Compile,
    grant: Option<ProjectGrant>,
    automatic_events: bool,
) -> Result<Rc<WorkbookEvents>, String> {
    let file_project = grant.is_some();
    // A macro can put a control on any sheet that has a module.
    let adds_controls = modules.iter().any(|module| adds_controls(&module.source));
    let bare = modules.iter().filter_map(|module| match module.target {
        ModuleTarget::Worksheet(sheet) if adds_controls && !sheet_designs.iter().any(|design| design.sheet == sheet) => {
            Some(SheetDesign { module: module.name.clone(), sheet, controls: Vec::new() })
        }
        _ => None,
    });
    let sheet_designs = &sheet_designs.iter().cloned().chain(bare).collect::<Vec<_>>();
    let on_calcforms: Vec<_> = sheet_designs.iter().map(|design| calcforms_controls(host, design)).collect();
    let control_states = sheet_designs
        .iter()
        .zip(&on_calcforms)
        .flat_map(|(design, (own, _))| own.controls.iter().map(move |control| (design, control)))
        .filter_map(|(design, control)| {
            let saved = design.controls.iter().find(|saved| saved.name == control.name)?;
            Some(ControlState {
                sheet: design.sheet,
                name: saved.name.clone(),
                class: saved.class_id.clone()?,
                part: saved.data_part.clone()?,
                data: saved.data.clone()?,
                size: (control.width, control.height),
                id: saved.id,
                anchor: saved.anchor.clone(),
                hidden: saved.hidden,
                cells: calc_doc::SheetActiveXControl {
                    id: saved.id,
                    linked_cell: saved.linked_cell.clone(),
                    list_fill_range: saved.list_fill_range.clone(),
                    ..Default::default()
                },
            })
        })
        .collect();
    let is_form = |module: &&ModuleSource| module.target == ModuleTarget::Form;
    let calcforms = modules.iter().any(|module| is_form(&module))
        || adds_controls && !on_calcforms.is_empty()
        || on_calcforms.iter().any(|(own, _)| !own.controls.is_empty());
    // Macros without a form may make one and show it.
    let writes_forms = modules.iter().any(|module| calcforms::writes_forms(&module.source));
    // The controls that stay with the MSForms type library, whose members are not modelled.
    let mut references = references.clone();
    let mut worksheet_controls = BTreeMap::new();
    let mut sheet_controls = Vec::new();
    for (design, (own, others)) in sheet_designs.iter().zip(on_calcforms) {
        let names = references
            .add_worksheet_controls(&design.module, others.into_iter().map(|control| (control.name, control.class_id)));
        if !names.is_empty() {
            worksheet_controls.insert(design.sheet, names);
        }
        if adds_controls || !own.controls.is_empty() {
            sheet_controls.push((design.sheet, own));
        }
    }
    let references = &references;
    let mut sheets = BTreeSet::new();
    let mut documents = Vec::new();
    let mut workbook = false;
    let page_modules: Vec<_> = modules
        .iter()
        .map(|module| calcforms::PageModule { name: &module.name, form: is_form(&module), standard: matches!(module.target, ModuleTarget::Standard), source: &module.source })
        .collect();
    let sources = calcforms::pages_by_name(&page_modules, form_designs);
    let own_control = modules.iter().any(|module| module.name.eq_ignore_ascii_case("Control"));
    let modules = modules
        .iter()
        .zip(sources)
        .map(|(module, source)| {
            let kind = match module.target {
                ModuleTarget::Standard => ModuleKind::Standard,
                ModuleTarget::Class => ModuleKind::Class,
                ModuleTarget::DetachedWorksheet => ModuleKind::DetachedWorksheet,
                ModuleTarget::DetachedWorkbook => ModuleKind::DetachedWorkbook,
                ModuleTarget::Form => ModuleKind::Form,
                ModuleTarget::Workbook if !workbook => {
                    workbook = true;
                    ModuleKind::Workbook
                }
                ModuleTarget::Workbook => {
                    return Err("Duplicate VBA workbook document (dc-hsa5.12)".into());
                }
                ModuleTarget::Worksheet(sheet) | ModuleTarget::Chart(sheet) => {
                    let chart = matches!(module.target, ModuleTarget::Chart(_));
                    let tab = host.model().sheet_by_id(sheet);
                    if tab.is_none_or(|tab| chart && tab.kind() != calc_doc::model::SheetKind::Chart)
                        || !sheets.insert(sheet)
                    {
                        let label = if chart { "chart sheet" } else { "worksheet" };
                        return Err(format!("Unknown or duplicate VBA {label} document (dc-hsa5.12)"));
                    }
                    let kind = if chart { ModuleKind::Chart } else { ModuleKind::Worksheet };
                    documents.push((module.name.clone(), sheet, kind));
                    kind
                }
            };
            if kind == ModuleKind::Form {
                let module = ProjectModule { name: module.name.clone(), source, kind };
                return calcforms::compose(&module, &form_designs.get(&module.name).cloned().unwrap_or_default());
            }
            let source = match sheet_controls.iter().find(|(sheet, _)| module.target == ModuleTarget::Worksheet(*sheet)) {
                Some((_, controls)) => calcforms::compose_sheet(&source, controls)?,
                None => source,
            };
            let source = if calcforms || writes_forms { calcforms::own_operations(&source) } else { source };
            let source = if calcforms { calcforms::design_variables(&source) } else { source };
            let source = if calcforms && !own_control { calcforms::control_variables(&source) } else { source };
            Ok(ProjectModule {
                name: module.name.clone(),
                source,
                kind,
            })
        })
        .chain(
            calcforms
                .then(|| calcforms::support_modules(modules.iter().filter(is_form).map(|module| module.name.as_str()), writes_forms))
                .into_iter()
                .flatten()
                .map(Ok),
        )
        .chain((writes_forms && !calcforms).then(calcforms::written_forms_modules).into_iter().flatten().map(Ok))
        .collect::<Result<Vec<_>, String>>()?;
    let control_modules: Vec<_> = sheet_controls
        .iter()
        .map(|(sheet, own)| {
            let kept = |name: &str| {
                let design = sheet_designs.iter().find(|design| design.sheet == *sheet)?;
                let saved = design.controls.iter().find(|saved| saved.name == name)?;
                host.active_x_place(*sheet, saved.id)?.anchor.as_ref()
            };
            let in_file = own.controls.iter().filter(|own| kept(&own.name).is_none());
            let places = in_file.map(|own| (own.name.clone(), [own.left, own.top, own.width, own.height]));
            (*sheet, own.module.clone(), places.collect())
        })
        .collect();
    let (control_sheets, sheet_controls): (Vec<_>, Vec<_>) = sheet_controls.into_iter().unzip();
    let mut modules = modules;
    if !sheet_controls.is_empty() {
        modules.push(calcforms::sheet_controls_module(&sheet_controls, adds_controls));
        if adds_controls {
            modules.push(calcforms::new_sheets_module()?);
        }
    }
    modules.extend(calc_vba::stand_in::helper_module(&modules));
    // One WorkbookAutomation instance owns every Excel/Office member call for this project.
    // The grant's policy wraps every host built for this load (CalcVBA's PolicyHost); a Guarded placement stays
    // Guarded.
    let context = match &grant {
        Some(grant) => placement.context.clone().with_policy(match grant.policy() {
            // CalcVBA keeps `PolicyMode::Safe` until the post-vx1 rename (dc-8ovd).
            calc_macro_security::VbaPolicy::Guarded => calc_vba::policy::PolicyMode::Safe,
            calc_macro_security::VbaPolicy::Full => calc_vba::policy::PolicyMode::Full,
        }),
        None => placement.context.clone(),
    };
    let default_directory = context.files().and_then(files::FileSession::default_directory);
    let application = Rc::new(VbaAutomationHost::new(
        worksheet_controls, default_directory, context.policy() == Some(calc_vba::policy::PolicyMode::Safe),
    ));
    use calc_host::automation::{Actor, CallerContext, FileOrigin as ModelOrigin, Grant};
    let automation = if let Some(grant) = &grant
        && host.loaded().spreadsheet_format() == calc_host::SpreadsheetFormat::Xlam
    {
        let level = match grant.policy() {
            calc_macro_security::VbaPolicy::Guarded => calc_macro_security::MacroSecurity::Guarded,
            calc_macro_security::VbaPolicy::Full => calc_macro_security::MacroSecurity::Unguarded,
        };
        let context = CallerContext::new(Actor::Macro, Grant::new(level, ModelOrigin::Local));
        WorkbookAutomation::with_caller(application.clone(), &placement.runtime, context)
    } else {
        WorkbookAutomation::with_runtime(application.clone(), &placement.runtime)
    };
    let automation = Rc::new(automation);
    automation.set_actor(Actor::Macro);
    automation.context_changed_from_host_in(host, name, placement.workbook);
    automation.register();
    let events = if automatic_events || !file_project {
        calc_vba::events::DocumentEvents::All
    } else {
        calc_vba::events::DocumentEvents::None
    };
    let loaded = match compile {
        Compile::Debug => calc_vba::events::load_project_for_debugging(
            &context,
            &modules,
            references,
            max_steps,
            file_project,
            events,
            automation.clone(),
        ),
        Compile::Run(backend) if file_project => calc_vba::events::load_file_project_with_model(
            &context,
            &modules,
            references,
            max_steps,
            backend,
            events,
            automation.clone(),
        ),
        Compile::Run(backend) => calc_vba::events::load_project_with_model(
            &context,
            &modules,
            references,
            max_steps,
            backend,
            automation.clone(),
        ),
    };
    let project = loaded?;
    let application_events = automatic_events.then(|| project.application_events()).transpose()?;
    let audit = grant.as_ref().and_then(|_| context.audit().cloned());
    let mut owner = WorkbookEvents {
        project,
        automation: automation.clone(),
        application_events,
        sheets: BTreeMap::new(),
        module_kinds: modules.iter()
            .map(|module| (module.name.to_ascii_lowercase(), module.kind))
            .collect(),
        book: None,
        max_steps,
        file_project,
        automatic_events,
        grant,
        audit,
        invocations: Default::default(),
        application: application.clone(),
        opened_by_program: std::cell::Cell::new(false),
        page: Default::default(),
        resumes: Cell::new(false),
        sheet_controls: control_modules,
        control_states,
        followed: Default::default(),
        moving: Default::default(),
        placed: Default::default(),
        paused: Cell::new(false),
        click_cancelled: Cell::new(false),
        waiting_macro: Default::default(),
        shared: Default::default(),
    };
    // Attach all new identities before replacing any live registration. A failed
    // attachment drops only the new project; its handlers have never been raised.
    for (module, sheet, kind) in documents {
        let obj = if kind == ModuleKind::Chart {
            automation.sheet_object(sheet)
        } else {
            automation.worksheet_object(sheet)
        }
        .map_err(|e| e.description())?;
        if control_sheets.contains(&sheet) {
            use calc_object_model::ObjectModel;
            owner.project.attach_sheet_controls(&module, automation.identity_space(), obj.key.clone());
        }
        let source = EventSource::for_object(automation.clone(), obj)?;
        owner.project.attach_document(&module, &source)?;
        if matches!(kind, ModuleKind::Worksheet | ModuleKind::Chart) {
            owner.sheets.insert(sheet, source);
        }
    }
    for module in modules.iter().filter(|m| m.kind == ModuleKind::Workbook) {
        let obj = automation.workbook_object().map_err(|e| e.description())?;
        let source = EventSource::for_object(automation.clone(), obj)?;
        owner.project.attach_document(&module.name, &source)?;
        owner.book = Some(source);
    }
    if calcforms {
        owner.project.attach_calcforms();
    }
    let model: Rc<dyn calc_object_model::ObjectModel> = automation.clone();
    owner.project.share_objects(&model);
    let owner = Rc::new(owner);
    command::may_be_called(&owner);
    *application.owner.borrow_mut() = Rc::downgrade(&owner);
    automation.set_lent_runner(Rc::new(book::LentBook(Rc::downgrade(&owner))));
    Ok(owner)
}

impl WorkbookEvents {
    /// Tell the project one host event, a handler of which may wait for the page. A handler that raises its own
    /// event again without end (a Change that writes the changed cell) stops here, before the native stack is full.
    fn delivering<T>(&self, tell: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let Some(_depth) = command::RunDepth::enter() else {
            return Err("Out of stack space: the handler raises its own event again without end".into());
        };
        let (told, paused) = self.project.deliver_event(self.resumes.take(), &self.page, self.max_steps, tell);
        self.paused.set(paused);
        if paused {
            self.automation.runtime().hold_for_macro();
        }
        told
    }
    /// Run VBA code on `session`. The controls on the sheets are there before the first of it, and again after
    /// an `End` statement took them away.
    fn lend<T>(&self, session: &mut calc_host::HostSession, call: impl FnOnce() -> T) -> T {
        let resumes = self.resumes.get();
        if !resumes {
            self.see_moved_cells(session.host());
        }
        self.automation.with_event_session(session, self.file_project, || {
            if !resumes {
                self.build_controls();
            }
            call()
        })
    }
    /// Take the cells of the controls as they are now, if rows, columns or code moved them since the last look.
    /// Whether anything did.
    fn see_moved_cells(&self, host: &HostState) -> bool {
        let modules = self.control_modules();
        if modules.is_empty() {
            return false;
        }
        let now = Some(host.active_x_cells_state());
        let mut followed = self.followed.borrow_mut();
        if followed.0 == now {
            return false;
        }
        let mut told = Vec::new();
        for (sheet, module) in modules {
            let mut lines = Vec::new();
            // Also those that the macro running now has made.
            let runs = |id: u32| host.active_x_is_new(sheet, id) || self.control_states.iter().any(|own| own.sheet == sheet && own.id == id);
            for made in host.active_x_controls(sheet).into_iter().filter(|made| runs(made.id)) {
                let [cell, list] = host.active_x_cells(sheet, &made);
                if [&cell, &list, &made.linked_cell, &made.list_fill_range].into_iter().any(|text| !text.is_empty()) {
                    lines.push(format!("{}\t{cell}\t{list}", made.name));
                }
            }
            told.push((module, lines.join("\n")));
        }
        *followed = (now, told);
        true
    }
    /// Make the controls that are not there yet, and give them the values of their cells, which they are told first.
    fn build_controls(&self) {
        if self.sheet_controls.is_empty() {
            return;
        }
        self.tell_cells();
        self.project.build_sheet_controls();
    }
    /// The modules of the sheets that have running controls.
    fn control_modules(&self) -> Vec<(SheetId, String)> {
        let of_the_file = self.sheet_controls.iter().map(|(sheet, module, _)| (*sheet, module.clone()));
        of_the_file.chain(self.project.new_control_sheets()).collect()
    }
    /// Where the running control `name` of `sheet` is, once code moved or sized it.
    fn moved_control(&self, sheet: SheetId, name: &str) -> Option<[f64; 4]> {
        let (_, module) = self.control_modules().into_iter().find(|(own, _)| *own == sheet)?;
        self.project.sheet_control_states(&module)?.iter().find(|state| state.name.eq_ignore_ascii_case(name))?.place()
    }
    fn tell_cells(&self) {
        let told = self.followed.borrow().1.clone();
        for (module, cells) in told.iter().filter(|(_, cells)| !cells.is_empty()) {
            self.project.follow_control_cells(module, cells);
        }
    }
    /// Tell this project's `Application` variables of an event of its own workbook, after the workbook's handlers.
    fn tell_own_application(
        &self,
        session: &mut calc_host::HostSession,
        event: ApplicationEvent<'_>,
        cancel: &mut bool,
    ) -> Result<(), String> {
        if self.events_on(session) { self.tell_application(&self.automation, session, event, cancel) } else { Ok(()) }
    }
    fn events_on(&self, session: &calc_host::HostSession) -> bool {
        session.workbook_events_enabled() || calc_vba::events::resuming()
    }
    fn open_events(&self, session: &mut calc_host::HostSession) -> Result<(), String> {
        if let Some(source) = &self.book {
            self.lend(session, || {
                source.open_model(self.max_steps)
            })?;
            self.sync_current_directory(session);
            // An ordinary workbook becomes active on open. An installed file add-in stays hidden.
            if session.host().loaded().spreadsheet_format() != calc_host::SpreadsheetFormat::Xlam {
                self.lend(session, || {
                    source.plain_model("Activate", self.max_steps)
                })?;
                self.automation.context_changed(session);
                let window = self.automation.active_window_object().map_err(|e| e.description())?;
                self.lend(session, || {
                    source.sheet_event_object("WindowActivate", window, self.max_steps)
                })?;
            }
        }
        Ok(())
    }
    fn document_events(
        &self,
        session: &mut calc_host::HostSession,
        event: &calc_host::DocumentEvent,
    ) -> Result<bool, String> {
        use calc_host::DocumentEvent as E;
        let steps = self.max_steps;
        let mut cancel = false;
        let tell = |session: &mut calc_host::HostSession, event: ApplicationEvent<'_>, cancel: &mut bool| {
            self.tell_own_application(session, event, cancel)
        };
        match *event {
            E::AfterSave { success } => {
                if let Some(book) = &self.book {
                    self.lend(session, || {
                        book.after_save_model(success, steps)
                    })?;
                }
                tell(session, ApplicationEvent::WorkbookAfterSave { success }, &mut cancel)?;
            }
            E::BeforeClose => {
                if let Some(book) = &self.book {
                    cancel = self
                        .automation
                        .with_event_session(session, self.file_project, || {
                            book.before_close_model(steps)
                        })?;
                }
                tell(session, ApplicationEvent::WorkbookBeforeClose, &mut cancel)?;
            }
            E::BeforePrint => {
                if let Some(book) = &self.book {
                    cancel = self.lend(session, || {
                        book.before_print_model(steps)
                    })?;
                }
                tell(session, ApplicationEvent::WorkbookBeforePrint, &mut cancel)?;
            }
            E::BeforeDoubleClick { .. } | E::BeforeRightClick { .. } => {
                let (right, target) = match event {
                    E::BeforeDoubleClick { at } => (false, vec![calc_value::GridArea::cell(*at)]),
                    E::BeforeRightClick { areas } => (true, areas.clone()),
                    _ => unreachable!("one of the two clicks"),
                };
                let sheet = target.first().ok_or("Nothing was clicked")?.sheet();
                let reference = ReferenceLike::from_areas(target.clone()).map_err(|error| error.to_string())?;
                // A handler that waited goes on with what the ones before it had decided.
                cancel = calc_vba::events::resuming() && self.click_cancelled.get();
                if let Some(source) = self.sheets.get(&sheet) {
                    let target = self.automation.acquire_event_range(session, &reference)
                        .map_err(|error| error.description())?;
                    cancel = self.lend(session, || source.before_click_object(right, None, target, cancel, steps))?;
                    self.click_cancelled.set(cancel);
                }
                if self.events_on(session) && let Some(book) = &self.book {
                    let target = self.automation.acquire_event_range(session, &reference)
                        .map_err(|error| error.description())?;
                    let sheet = self.automation.worksheet_object(sheet)
                        .map_err(|error| error.description())?;
                    cancel = self.lend(session, || book.before_click_object(right, Some(sheet), target, cancel, steps))?;
                    self.click_cancelled.set(cancel);
                }
                let target = &target;
                let told = if right { ApplicationEvent::SheetBeforeRightClick { target } } else { ApplicationEvent::SheetBeforeDoubleClick { target } };
                tell(session, told, &mut cancel)?;
            }
            E::Chart { sheet, ref part, event } => {
                let chart = self.automation.event_chart(sheet, part).map_err(|error| error.description())?;
                if let Some(source) = EventSource::heard(self.automation.clone(), chart) {
                    let (name, numbers) = event.parts();
                    self.lend(session, || source.numbers_event(name, numbers, steps))?;
                }
            }
            E::QueryTable { sheet, key, success } => {
                let query = self.automation.event_query(sheet, key).map_err(|error| error.description())?;
                if let Some(source) = EventSource::heard(self.automation.clone(), query) {
                    match success {
                        None => cancel = self.lend(session, || source.before_refresh(steps))?,
                        Some(success) => self.lend(session, || source.after_refresh(success, steps))?,
                    }
                }
            }
            E::BarPressed { .. } | E::Reference { .. } => self.tell_objects(&self.automation, session, event, &mut cancel)?,
            E::FollowHyperlink { at } => {
                let link = |session: &calc_host::HostSession| {
                    self.automation.event_hyperlink(session, at).map_err(|error| error.description())
                };
                if let Some(source) = self.sheets.get(&at.sheet()) {
                    let link = link(session)?;
                    self.lend(session, || source.link_followed(None, link, steps))?;
                }
                if self.events_on(session) && let Some(book) = &self.book {
                    let link = link(session)?;
                    let sheet = self.automation.worksheet_object(at.sheet()).map_err(|error| error.description())?;
                    self.lend(session, || book.link_followed(Some(sheet), link, steps))?;
                }
                tell(session, ApplicationEvent::SheetFollowHyperlink { at }, &mut cancel)?;
            }
            E::NewSheet { sheet } => {
                if let Some(book) = &self.book {
                    self.automation.context_changed(session);
                    let sheet_obj =
                        self.automation.sheet_object(sheet).map_err(|e| e.description())?;
                    self.lend(session, || {
                        book.sheet_event_object("NewSheet", sheet_obj, steps)
                    })?;
                }
                tell(session, ApplicationEvent::WorkbookNewSheet { sheet }, &mut cancel)?;
            }
            E::SheetActivate { sheet } | E::SheetDeactivate { sheet } => {
                let (own, workbook) = if matches!(event, E::SheetActivate { .. }) {
                    ("Activate", "SheetActivate")
                } else {
                    ("Deactivate", "SheetDeactivate")
                };
                if let Some(source) = self.sheets.get(&sheet) {
                    self.lend(session, || {
                        source.plain_model(own, steps)
                    })?;
                } else if let Some(source) = self.automation.sheet_object(sheet).ok()
                    .and_then(|sheet| EventSource::heard(self.automation.clone(), sheet))
                {
                    // A chart sheet that a macro made has no module.
                    self.lend(session, || source.plain_model(own, steps))?;
                }
                if self.events_on(session)
                    && let Some(book) = &self.book
                {
                    self.automation.context_changed(session);
                    let sheet_obj =
                        self.automation.sheet_object(sheet).map_err(|e| e.description())?;
                    self.lend(session, || {
                        book.sheet_event_object(workbook, sheet_obj, steps)
                    })?;
                }
                let active = matches!(event, E::SheetActivate { .. });
                tell(session, ApplicationEvent::SheetActivation { sheet, active }, &mut cancel)?;
            }
            E::WorkbookActivation { active, told } => {
                if !told && let Some(book) = &self.book {
                    self.lend(session, || book.plain_model(if active { "Activate" } else { "Deactivate" }, steps))?;
                }
                tell(session, ApplicationEvent::WorkbookActivation { active }, &mut cancel)?;
            }
            // The application's listeners are told as observers.
            E::NewWorkbook => {}
            E::WindowActivation { window, active, told } => {
                if !told && let Some(book) = &self.book {
                    let name = if active { "WindowActivate" } else { "WindowDeactivate" };
                    let window = self.automation.workbook_window_object(window).map_err(|error| error.description())?;
                    self.lend(session, || {
                        book.sheet_event_object(name, window, steps)
                    })?;
                }
                tell(session, ApplicationEvent::WindowActivation { window, active }, &mut cancel)?;
            }
        }
        Ok(cancel)
    }
}

impl WorkbookEventHandler for WorkbookEvents {
    fn context_changed(&self, session: &calc_host::HostSession) {
        self.automation.context_changed(session);
    }
    fn file_identity_changed(&self, name: &str) {
        self.automation.set_full_name(name);
    }
    fn paused(&self) -> bool {
        self.paused.take()
    }
    fn hears_clicks(&self, right: bool) -> bool {
        let of_any = EventSource::click_event(right, true);
        self.sheets.values().any(|sheet| sheet.is_heard(EventSource::click_event(right, false)))
            || self.book.iter().chain(&self.application_events).any(|source| source.is_heard(of_any))
    }
    fn hears_links(&self) -> bool {
        self.sheets.values().any(|sheet| sheet.is_heard("FollowHyperlink"))
            || self.book.iter().chain(&self.application_events).any(|source| source.is_heard("SheetFollowHyperlink"))
    }
    fn resume(&self) {
        self.resumes.set(true);
    }
    fn workbook_open(&self, session: &mut calc_host::HostSession) -> Result<(), String> {
        self.require_automatic_events()?;
        self.delivering(|| self.open_events(session))?;
        // Auto_Open runs when a person opens the book, after Workbook_Open; not when VBA opens it.
        if !self.paused.get() && !self.opened_by_program.get() {
            self.run_auto_open(session)?;
        }
        Ok(())
    }
    fn worksheet_change(
        &self,
        session: &mut calc_host::HostSession,
        sheet: SheetId,
        target: &[GridArea],
    ) -> Result<(), String> {
        self.require_automatic_events()?;
        self.delivering(|| {
            if let Some(source) = self.sheets.get(&sheet) {
                let reference =
                    ReferenceLike::from_areas(target.to_vec()).map_err(|e| e.to_string())?;
                let target_obj = self
                    .automation
                    .acquire_event_range(session, &reference)
                    .map_err(|e| e.description())?;
                self.lend(session, || {
                    source.change_object(target_obj, self.max_steps)
                })?;
            }
            // Excel raises the workbook's Sheet event after the sheet's own.
            if self.events_on(session)
                && let Some(book) = &self.book
            {
                let reference =
                    ReferenceLike::from_areas(target.to_vec()).map_err(|e| e.to_string())?;
                let target_obj = self
                    .automation
                    .acquire_event_range(session, &reference)
                    .map_err(|e| e.description())?;
                let sheet_obj = self.automation.worksheet_object(sheet).map_err(|e| e.description())?;
                self.lend(session, || {
                    book.sheet_change_object(sheet_obj, target_obj, self.max_steps)
                })?;
            }
            self.tell_own_application(session, ApplicationEvent::SheetChange { sheet, target }, &mut false)
        })
    }
    fn worksheet_calculate(
        &self,
        session: &mut calc_host::HostSession,
        sheet: SheetId,
    ) -> Result<(), String> {
        self.require_automatic_events()?;
        self.delivering(|| {
            if let Some(source) = self.sheets.get(&sheet) {
                self.lend(session, || {
                    source.calculate_model(self.max_steps)
                })?;
            }
            if self.events_on(session)
                && let Some(book) = &self.book
            {
                let sheet_obj = self.automation.worksheet_object(sheet).map_err(|e| e.description())?;
                self.lend(session, || {
                    book.sheet_calculate_object(sheet_obj, self.max_steps)
                })?;
            }
            self.tell_own_application(session, ApplicationEvent::SheetCalculate { sheet }, &mut false)
        })
    }
    fn after_calculate(&self, session: &mut calc_host::HostSession) -> Result<(), String> {
        if !self.automatic_events {
            return Ok(());
        }
        self.delivering(|| self.tell_own_application(session, ApplicationEvent::AfterCalculate, &mut false))
    }
    fn selection_changed(
        &self,
        session: &mut calc_host::HostSession,
        sheet: SheetId,
        target: &[GridArea],
    ) -> Result<(), String> {
        self.require_automatic_events()?;
        self.delivering(|| {
            if let Some(source) = self.sheets.get(&sheet) {
                let reference =
                    ReferenceLike::from_areas(target.to_vec()).map_err(|e| e.to_string())?;
                let target_obj = self
                    .automation
                    .acquire_event_range(session, &reference)
                    .map_err(|e| e.description())?;
                self.lend(session, || {
                    source.range_event_object("SelectionChange", target_obj, self.max_steps)
                })?;
            }
            if self.events_on(session)
                && let Some(book) = &self.book
            {
                let reference =
                    ReferenceLike::from_areas(target.to_vec()).map_err(|e| e.to_string())?;
                let target_obj = self
                    .automation
                    .acquire_event_range(session, &reference)
                    .map_err(|e| e.description())?;
                let sheet_obj = self.automation.worksheet_object(sheet).map_err(|e| e.description())?;
                self.lend(session, || {
                    book.sheet_selection_change_object(sheet_obj, target_obj, self.max_steps)
                })?;
            }
            self.tell_own_application(session, ApplicationEvent::SheetSelectionChange { sheet, target }, &mut false)
        })
    }
    fn document_event(
        &self,
        session: &mut calc_host::HostSession,
        event: &calc_host::DocumentEvent,
    ) -> Result<bool, String> {
        use calc_host::DocumentEvent as E;
        self.require_automatic_events()?;
        // What a handler may cancel is decided before the host goes on, so these do not wait. Only the call of a
        // macro that prints is made again.
        if matches!(event, E::BeforeClose | E::QueryTable { success: None, .. } | E::BarPressed { decides: true, .. } | E::Reference { added: false, .. })
            || matches!(event, E::BeforePrint) && !calc_vba::dialog::call_can_wait()
        {
            self.document_events(session, event)
        } else {
            self.delivering(|| self.document_events(session, event))
        }
    }
    fn before_save(
        &self,
        session: &mut calc_host::HostSession,
        operation: SaveOperation,
    ) -> Result<BeforeSaveOutcome, String> {
        self.require_automatic_events()?;
        let save_as_ui = operation == SaveOperation::SaveAsDialog;
        let mut cancel = if let Some(source) = &self.book {
            self.lend(session, || {
                source.before_save_model(save_as_ui, self.max_steps)
            })?
        } else {
            false
        };
        self.tell_own_application(session, ApplicationEvent::WorkbookBeforeSave { save_as_ui }, &mut cancel)?;
        Ok(BeforeSaveOutcome {
            edits: vec![],
            cancel,
        })
    }
    fn cells_moved(&self, session: &mut calc_host::HostSession) {
        if self.see_moved_cells(session.host()) {
            self.automation.with_event_session(session, self.file_project, || self.tell_cells());
        }
    }
    fn rows_will_move(&self, session: &mut calc_host::HostSession, sheets: &[SheetId]) {
        let mut moving = MovingControls { edits: session.host().axis_edits().to_vec(), controls: Vec::new() };
        for (sheet, module) in self.control_modules().into_iter().filter(|(sheet, _)| sheets.contains(sheet)) {
            let places = self.automation.with_event_session(session, self.file_project, || self.project.sheet_control_places(&module));
            let host = session.host();
            let in_file = self.sheet_controls.iter().find(|(own, ..)| *own == sheet).map_or(&[][..], |(_, _, places)| places);
            for (name, place) in places.into_iter().flatten() {
                // One that stands as in the file goes by the anchor there.
                if stands_in_file(in_file, &name, place) {
                    continue;
                }
                let Some(shape) = host.shapes(sheet).iter().find(|shape| shape.name.eq_ignore_ascii_case(&name)) else { continue };
                let placed = self.placed.borrow();
                let known = placed.iter().find(|own| own.0 == sheet && own.1 == name && own.2.iter().zip(place).all(|(then, now)| (then - now).abs() < 0.05));
                let anchor = known.map_or_else(|| host.rectangle_anchor(sheet, place.map(f64::from)), |own| own.3.clone());
                moving.controls.push(MovingControl { sheet, module: module.clone(), name, place, anchor, edit_as: shape.edit_as.clone() });
            }
        }
        self.moving.replace(moving);
    }
    fn rows_have_moved(&self, session: &mut calc_host::HostSession) {
        let moving = self.moving.take();
        let edits = session.host().axis_edits_from(&moving.edits);
        for control in moving.controls {
            let host = session.host();
            let own = edits.iter().filter(|edit| edit.sheet() == control.sheet);
            let anchor = own.copied().try_fold(control.anchor.clone(), |anchor, edit| calc_doc::model::moved_anchor(edit, &anchor, control.edit_as.as_deref()));
            // Where all its cells went it stays, and so does one that doesn't move with its cells.
            let Some(anchor) = anchor.filter(|_| control.edit_as.as_deref() != Some("absolute")) else { continue };
            let (left, top, width, height) = host.anchor_rectangle(control.sheet, &anchor);
            let [_, _, wide, high] = control.place;
            let size = if control.edit_as.is_none() { [width.max(0.0) as f32, height.max(0.0) as f32] } else { [wide, high] };
            let place = [left as f32, top as f32, size[0], size[1]];
            let mut placed = self.placed.borrow_mut();
            placed.retain(|own| own.0 != control.sheet || own.1 != control.name);
            placed.push((control.sheet, control.name.clone(), place, anchor));
            drop(placed);
            self.automation.with_event_session(session, self.file_project, || {
                self.project.place_sheet_control(&control.module, &control.name, control.place, place);
            });
        }
    }
    fn keep_controls(&self, session: &mut calc_host::HostSession) {
        self.cells_moved(session);
        for (sheet, module) in &self.control_modules() {
            let states = self
                .automation
                .with_event_session(session, self.file_project, || self.project.sheet_control_states(module));
            for state in states.into_iter().flatten() {
                let made = |made: &&ControlState| made.sheet == *sheet && made.name.eq_ignore_ascii_case(&state.name);
                let new;
                let made = match self.control_states.iter().find(made) {
                    Some(made) => made,
                    None => match new_control_state(session.host(), *sheet, &state.name) {
                        Some(made) => {
                            new = made;
                            &new
                        }
                        None => continue,
                    },
                };
                if made.data.is_empty() {
                    // A new control has no state of its own yet.
                    if let Some(Ok(data)) = calcforms::new_sheet_control(&made.class, made.size) {
                        let data = calcforms::write_sheet_control(&made.class, &data, made.size, &state.properties).ok().flatten().unwrap_or(data);
                        session.set_active_x_state(made.part.clone(), data);
                    }
                } else {
                    match calcforms::write_sheet_control(&made.class, &made.data, made.size, &state.properties) {
                        Ok(Some(data)) => session.set_active_x_state(made.part.clone(), data),
                        // It is again as it was made, but another state was kept since.
                        Ok(None) if session.host().active_x_state(&made.part).is_some() => {
                            session.set_active_x_state(made.part.clone(), made.data.clone());
                        }
                        Ok(None) => {}
                        // A text that is too long for the file: the control keeps the state it has there.
                        Err(_) => {}
                    }
                }
                let kept = session.host().active_x_place(*sheet, made.id).cloned().unwrap_or_default();
                let place = calc_doc::ActiveXPlace {
                    anchor: match state.place() {
                        Some(place) => Some(session.host().rectangle_anchor(*sheet, place)),
                        // Again where it was made, though a save had it elsewhere since.
                        None => kept.anchor.as_ref().and(made.anchor.clone()),
                    },
                    hidden: state.visible().map(|visible| !visible).or(kept.hidden.map(|_| made.hidden)),
                    ..kept.clone()
                };
                if place != kept {
                    session.set_active_x_place(*sheet, made.id, place);
                }
            }
        }
    }
}
