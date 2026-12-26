//! The native side of OneCalc's `SessionPort` in the desktop exe: the session, the file dialogs and
//! the add-ins the page's requests reach.
//!
//! The page in WebView2 is the same page the browsers run; its link ([`dna_onecalc::bridge`]) posts
//! each request as JSON text, and [`Host::answer`] answers with the JSON of the reply. Almost every
//! request is the session's own ([`dna_onecalc::port::LocalPort`]); this host adds only what a page
//! cannot do: [`Request::OpenNative`] and [`Request::SaveNative`] show the native dialogs through
//! [`Files`], and the add-in requests ([`Request::LoadAddinNative`], [`Request::LoadAddin`],
//! [`Request::UnloadAddin`], [`Request::Addins`]) load and unload add-ins through [`Libraries`] and
//! publish what they register to the session as its one table of functions. A session saved lists
//! the add-ins this process has loaded; one opened lists the file's, loaded or not (the surface
//! offers to load them, never the host).
//!
//! It holds no window and no COM: [`Files`] and [`Libraries`] (with [`RtdLinks`]) are the seams to
//! the platform and to `calc-addin-host`, so the unit tests give them scripted implementations and
//! drive the same code the window runs. It names no Windows type, so it and its tests build on every
//! native target (on Linux for the tests only).
#![cfg_attr(not(windows), allow(dead_code))]

use calc_fml::{CallableHandle as RtdProvider, CallableTable, RtdLease, TopicKey};
use calc_value::{CalcValue, CellKey};
use dna_onecalc::bridge::{Answer, Call};
use dna_onecalc::port::{LoadedAddin, LocalPort, Reply, Request, SessionPort};
use dna_onecalc::skin::{
    BoundaryCall, FormulaAnswer, FormulaOperation, FormulaQuery, FunctionProvenance,
    NativeProvider, NativeWorkbookAnswer, NativeWorkbookOperation, ProviderLibrary,
    ProviderOperation, Refusal, Stage, TrialValue,
};
use dna_onecalc::{AddinRef, MacroSecurity, Session};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// What the person answers when they close a window that holds unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseChoice {
    /// Save, then close.
    Save,
    /// Close and lose the changes.
    Discard,
    /// Keep the window open.
    Cancel,
}

/// The file choices a person makes in the native dialogs.
pub trait Files {
    /// The workbook the person chooses to open, with its file name; `None` when they cancel.
    fn choose_open(&mut self) -> Result<Option<(String, Vec<u8>)>, String>;

    /// The complete origin of the file returned by the last native open.
    fn opened_origin(&self) -> dna_onecalc::FileOrigin {
        dna_onecalc::FileOrigin::Unknown
    }

    /// A runtime error stopped Workbook_BeforeSave. Only an explicit acknowledgement continues.
    fn continue_save(&mut self, _message: &str) -> bool {
        false
    }

    /// Asks where to save `bytes` (suggesting `suggested`), writes them there and returns the
    /// path; `None` when the person cancels.
    fn choose_save(&mut self, suggested: &str, bytes: &[u8]) -> Result<Option<String>, String>;

    /// The add-in the person chooses to load; `None` when they cancel.
    fn choose_addin(&mut self) -> Result<Option<PathBuf>, String>;

    /// The path of the file `choose_open` or `read_recent` returned last, when it has one.
    fn opened_path(&self) -> Option<PathBuf> {
        None
    }

    /// Reads the file at `path` as `choose_open` reads the one the person chooses (a recent file).
    fn read_recent(&mut self, path: &Path) -> Result<(String, Vec<u8>), String> {
        Err(format!("{} cannot be read here", path.display()))
    }

    /// The files opened or saved most recently, newest first.
    fn recent(&self) -> Vec<String> {
        Vec::new()
    }

    /// Notes that the person opened or saved the file at `path`.
    fn remember(&mut self, _path: &str) {}

    /// Writes `bytes` to the file at `path` without asking, as Save does for a file it knows;
    /// `Ok(false)` when this host always asks.
    fn write_in_place(&mut self, _path: &str, _bytes: &[u8]) -> Result<bool, String> {
        Ok(false)
    }

    /// Stores the macro security level the person chose, per user (dc-15dk); a host that stores
    /// nothing ignores it.
    fn store_macro_level(&mut self, _level: dna_onecalc::MacroSecurity) {}

    /// What the person wants for the unsaved changes of `name` when they close the window.
    fn confirm_close(&mut self, _name: &str) -> CloseChoice {
        CloseChoice::Discard
    }

    /// Opens a file OneCalc refused in DNA Calc: the file at `path` when it has one, otherwise
    /// `bytes` (a file the page read) written to a place of its own first.
    fn open_in_dna_calc(
        &mut self,
        path: Option<&Path>,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), String> {
        let _ = (path, name, bytes);
        Err("DNA Calc cannot be started from here".to_owned())
    }
}

/// One real-time value an add-in's server sent, as the session admits it (calc-com-host's
/// `RtdInput` on Windows).
#[derive(Clone, Debug)]
pub struct RtdUpdate {
    pub topic: TopicKey,
    pub lease: RtdLease,
    pub sequence: u64,
    pub value: CalcValue,
}

/// The RTD client over the add-ins' real-time servers, as the host drives it around an evaluation
/// (calc-com-host's `RtdClient` on Windows). `providers` are the handles the session gave the
/// add-ins' registrations; `caller` is the formula's cell.
pub trait RtdLinks {
    /// The formula at `caller` is being replaced: the topics it read leave the ledger, and are
    /// returned so the session retires them; they disconnect at [`Self::finish_replacement`].
    fn begin_replacement(
        &self,
        providers: &BTreeSet<RtdProvider>,
        caller: CellKey,
    ) -> Result<Vec<(TopicKey, RtdLease)>, String>;

    /// The replacement is calculated: the replaced formula's topics disconnect.
    fn finish_replacement(
        &self,
        providers: &BTreeSet<RtdProvider>,
        caller: CellKey,
    ) -> Result<(), String>;

    /// The client keeps only the connections the evaluation's calls (`invocations`) declared.
    fn reconcile_evaluation(
        &self,
        providers: &BTreeSet<RtdProvider>,
        caller: CellKey,
        invocations: &BTreeSet<u64>,
    ) -> Result<(), String>;
}

/// The add-ins a process has loaded and the one table of functions they publish.
pub trait Libraries {
    /// Loads the .xll at `path`, running its open routine. A failed load leaves nothing registered.
    fn load_xll(&mut self, path: &Path) -> Result<(), String>;

    /// Unloads the .xll loaded from `path`, running its close routine.
    fn unload_xll(&mut self, path: &Path) -> Result<(), String>;

    /// The .xll add-ins loaded, in load order, with the worksheet functions each registered.
    fn loaded(&self) -> Vec<(PathBuf, Vec<String>)>;

    /// Loads a VBA add-in (an .xlam) from its project, raising `Workbook_Open`, then
    /// `Workbook_AddinInstall` when `install`. A project that does not compile loads nothing; the
    /// answer lists what its events reported. Its code runs at `level`.
    fn load_xlam(
        &mut self,
        path: &Path,
        project: &[u8],
        install: bool,
        level: MacroSecurity,
    ) -> Result<Vec<String>, String>;

    /// Unloads the VBA add-in loaded from `path`.
    fn unload_xlam(&mut self, path: &Path) -> Result<(), String>;

    /// The VBA add-ins loaded, in load order, with their worksheet functions.
    fn loaded_xlam(&self) -> Vec<(PathBuf, Vec<String>)>;

    /// Compiles a VBA standard module and keeps it beside the add-ins; a module that does not
    /// compile changes nothing. Its code runs at `level`.
    fn load_vba(&mut self, name: &str, source: &str, level: MacroSecurity) -> Result<(), String>;

    /// Removes the VBA modules.
    fn unload_vba(&mut self);

    /// The one table of every function the add-ins and VBA modules publish.
    fn callables(&self) -> Result<CallableTable, String>;

    /// Whether add-ins registered or removed functions since the table was last published (an
    /// add-in may register after its open routine returns).
    fn changed(&mut self) -> bool;

    /// Tells the add-ins a cell changed (the `SheetChange` event).
    fn cell_changed(&mut self, row: u32, column: u32);

    /// Tells the add-ins a calculation finished (the `AfterCalculate` event), so the ones that
    /// wait for events can carry on.
    fn calculated(&mut self);

    /// The RTD client over the add-ins' real-time servers, when they are enabled.
    fn rtd(&self) -> Option<Rc<dyn RtdLinks>> {
        None
    }

    /// The names the add-ins registered, which the session binds to the handles an RTD
    /// declaration is keyed by.
    fn registration_names(&self) -> Vec<String> {
        Vec::new()
    }

    /// The RTD updates that have arrived; `evaluating` takes only those the evaluation just done
    /// may see.
    fn poll_rtd(&mut self, _evaluating: bool) -> Vec<RtdUpdate> {
        Vec::new()
    }

    /// The registration behind each native worksheet function, by the function's name (dc-svxa0).
    fn provenance(&self) -> Vec<(String, FunctionProvenance)> {
        Vec::new()
    }

    /// Records the next native calls as they cross the boundary, keeping the `capacity` most
    /// recent; zero stops recording.
    fn trace_calls(&mut self, _capacity: usize) {}

    /// The native calls recorded since the last take, oldest first.
    fn take_calls(&mut self) -> Vec<BoundaryCall> {
        Vec::new()
    }
}

/// How many of an evaluation's native calls the stage keeps (the most recent).
const STAGE_CALLS: usize = 32;

/// A file OneCalc refused, kept so that it can be opened in DNA Calc.
struct Refused {
    path: Option<PathBuf>,
    name: String,
    bytes: Vec<u8>,
}

struct PendingAddin {
    candidate: NativeProvider,
    install: bool,
}

/// The session behind the page, with the dialogs and the add-ins this process loaded.
pub struct Host<F, L> {
    port: LocalPort,
    files: F,
    libs: L,
    /// Keep the digest of the bytes checked at load, even if the file changes on disk.
    loaded_files: BTreeMap<PathBuf, (String, Vec<String>)>,
    pending_addin: Option<PendingAddin>,
    /// The grid's entries as the last evaluation had them, to tell the add-ins which cells changed.
    last_grid: Vec<String>,
    /// The file the session was opened from or last saved to.
    path: Option<String>,
    /// What the page last said of the session: its name and whether it has unsaved changes.
    state_name: String,
    dirty: bool,
    /// The file last refused, for Open in DNA Calc.
    refused: Option<Refused>,
    /// The formula and cell of the last evaluation, to tell a replaced formula (whose RTD
    /// connections end) from the same one calculated again.
    last_formula: Option<(String, String)>,
    /// Whether the next RTD poll follows an evaluation (see [`Libraries::poll_rtd`]).
    after_evaluation: bool,
}

impl<F: Files, L: Libraries> Host<F, L> {
    pub fn new(session: Session, files: F, libs: L) -> Self {
        let mut host = Host {
            port: LocalPort::new(session),
            files,
            libs,
            loaded_files: BTreeMap::new(),
            pending_addin: None,
            last_grid: Vec::new(),
            path: None,
            state_name: String::new(),
            dirty: false,
            refused: None,
            last_formula: None,
            after_evaluation: false,
        };
        let _ = host.publish();
        host
    }

    /// For the owner that gives the session its owner of asynchronous returns.
    #[allow(dead_code)]
    pub fn session_mut(&mut self) -> &mut Session {
        self.port.session_mut()
    }

    #[cfg(test)]
    pub fn session(&self) -> &Session {
        self.port.session()
    }

    /// Publishes the add-ins' table to the session. A table that cannot be built leaves the
    /// session with the one it had.
    fn publish(&mut self) -> Result<(), String> {
        let table = self.libs.callables()?;
        self.port.session_mut().set_user_functions(table);
        Ok(())
    }

    /// The JSON text of the answer to the JSON text of a call; `None` for text that is no call.
    pub fn answer(&mut self, text: &str) -> Option<String> {
        let Call { id, request } = serde_json::from_str(text).ok()?;
        let reply = self.handle(request);
        serde_json::to_string(&Answer { id, reply }).ok()
    }

    fn loaded_view(&self) -> Vec<LoadedAddin> {
        let xlls = self
            .libs
            .loaded()
            .into_iter()
            .map(|(path, functions)| ("xll", path, functions));
        let xlams = self
            .libs
            .loaded_xlam()
            .into_iter()
            .map(|(path, functions)| ("xlam", path, functions));
        xlls.chain(xlams)
            .map(|(kind, path, functions)| {
                let (hash, notes) = self.loaded_files.get(&path).cloned().unwrap_or_default();
                LoadedAddin {
                    kind: kind.to_owned(),
                    hash,
                    notes,
                    path: path.display().to_string(),
                    functions,
                }
            })
            .collect()
    }

    fn loaded_paths(&self) -> Vec<PathBuf> {
        self.libs
            .loaded()
            .into_iter()
            .chain(self.libs.loaded_xlam())
            .map(|(path, _)| path)
            .collect()
    }

    fn listed_xlams(&self) -> Vec<NativeProvider> {
        let running = self.loaded_paths();
        self.port
            .session()
            .addins()
            .iter()
            .filter(|entry| {
                let path = Path::new(&entry.path);
                entry.kind.eq_ignore_ascii_case("xlam")
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("xlam"))
                    && !running.iter().any(|loaded| loaded == path)
            })
            .map(|entry| NativeProvider {
                path: entry.path.clone(),
                sha256: entry.hash.clone(),
            })
            .collect()
    }

    fn provider_catalog(&self) -> FormulaAnswer {
        let mut catalogue = dna_onecalc::workbench_provider::providers(self.port.session());
        catalogue.native = true;
        let provenance = self.libs.provenance();
        for function in &mut catalogue.functions {
            function.provenance = provenance
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&function.name))
                .map(|(_, registration)| registration.clone());
        }
        catalogue.libraries = self
            .loaded_view()
            .into_iter()
            .map(|library| ProviderLibrary {
                path: library.path,
                sha256: library.hash,
                functions: library.functions,
            })
            .collect();
        catalogue.listed_xlams = self.listed_xlams();
        FormulaAnswer::Providers(catalogue)
    }

    fn provider_operation(
        &mut self,
        operation: ProviderOperation,
    ) -> Result<FormulaAnswer, Refusal> {
        let invalid = |reason: String| Refusal::Invalid { reason };
        let reply = match operation {
            ProviderOperation::ChooseNative => {
                self.pending_addin = None;
                let Some(path) = self.files.choose_addin().map_err(invalid)? else {
                    return Ok(FormulaAnswer::ProviderCandidate(None));
                };
                let candidate = NativeProvider {
                    path: path.display().to_string(),
                    sha256: file_hash(&path).map_err(invalid)?,
                };
                self.pending_addin = Some(PendingAddin {
                    candidate: candidate.clone(),
                    install: true,
                });
                return Ok(FormulaAnswer::ProviderCandidate(Some(candidate)));
            }
            ProviderOperation::ReviewListedXlam(candidate) => {
                self.pending_addin = None;
                // The same path may be listed with two different hashes.
                if !self.listed_xlams().contains(&candidate) {
                    return Err(invalid(
                        "This add-in is no longer offered by this session".into(),
                    ));
                }
                if !Path::new(&candidate.path).is_absolute()
                    || !candidate
                        .sha256
                        .strip_prefix("sha256:")
                        .is_some_and(|hash| {
                            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
                        })
                {
                    return Err(invalid(
                        "The session lacks a full path or SHA-256. Choose the add-in again.".into(),
                    ));
                }
                self.pending_addin = Some(PendingAddin {
                    candidate: candidate.clone(),
                    install: false,
                });
                return Ok(FormulaAnswer::ProviderCandidate(Some(candidate)));
            }
            ProviderOperation::CancelNative => {
                self.pending_addin = None;
                return Ok(FormulaAnswer::ProviderCandidate(None));
            }
            ProviderOperation::LoadNative => {
                let PendingAddin { candidate, install } = self
                    .pending_addin
                    .take()
                    .ok_or_else(|| invalid("Choose an add-in before loading it".into()))?;
                self.load_addin_with_lifecycle(
                    Path::new(&candidate.path),
                    Some(&candidate.sha256),
                    install,
                )
            }
            ProviderOperation::UnloadNative { path } => self.unload_addin(&path),
            ProviderOperation::LoadVba { name, source } => {
                self.handle(Request::LoadVba { name, source })
            }
            ProviderOperation::UnloadVba => self.handle(Request::UnloadVba),
        };
        match reply {
            Reply::Refused { message } => Err(invalid(message)),
            Reply::Addins(_) | Reply::Functions { .. } | Reply::Accepted => {
                Ok(self.provider_catalog())
            }
            _ => Err(Refusal::Transport("Unexpected provider reply".into())),
        }
    }

    /// The loaded add-ins join the list the session keeps: a loaded add-in already listed (by
    /// path) takes its current hash.
    fn list_loaded(&mut self) {
        let mut listed = self.port.session().addins().to_vec();
        for add_in in self.loaded_view() {
            let entry = AddinRef {
                kind: add_in.kind,
                path: add_in.path,
                hash: add_in.hash,
            };
            match listed.iter_mut().find(|held| held.path == entry.path) {
                Some(held) => *held = entry,
                None => listed.push(entry),
            }
        }
        self.port.session_mut().set_addins(listed);
    }

    /// An opened or new session: the add-ins this process has loaded are marked as running, and
    /// their functions are the session's (a VBA module went with the session it was loaded into).
    fn finish(&mut self, reply: Reply) -> Reply {
        match reply {
            Reply::Opened(mut opened) => {
                self.pending_addin = None;
                self.libs.unload_vba();
                let _ = self.publish();
                self.release_rtd();
                opened.shown.functions_version = self.port.session().functions_version();
                opened.loaded = self
                    .loaded_paths()
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect();
                Reply::Opened(opened)
            }
            other => other,
        }
    }

    fn load_addin(&mut self, path: &Path, expected_hash: Option<&str>) -> Reply {
        // A legacy session reopening its recorded add-ins has already installed them.
        self.load_addin_with_lifecycle(path, expected_hash, expected_hash.is_none())
    }

    /// The level at which VBA that the person loads runs. Loading it is their decision to run it, so it gets at least
    /// Guarded, unless this run is held to Off.
    fn vba_level(&self) -> Result<MacroSecurity, String> {
        let policy = self.port.session().macro_policy();
        match (policy.level(), policy.pinned()) {
            (MacroSecurity::Off, Some(pin)) => Err(format!("VBA doesn't run here: {} says Off.", pin.label())),
            (level, _) => Ok(level.max(MacroSecurity::Guarded)),
        }
    }

    /// Whether the person's choice of an .xll lets it run. It is a program, so it runs with all of a program's rights.
    fn admit_xll(&self, path: &Path) -> Result<(), String> {
        let policy = self.port.session().macro_policy();
        match (policy.level(), policy.pinned()) {
            (MacroSecurity::Unguarded, Some(_)) => return Ok(()),
            (level, Some(pin)) => {
                return Err(format!("An .xll add-in is a program, and {} says {}.", pin.label(), level.label()));
            }
            _ => {}
        }
        match calc_platform_desktop::origin::file_origin(path).block() {
            Some(block) => Err(format!(
                "{} is a program {}. If you trust it, copy it to this computer, choose Unblock in its Properties and load it again.",
                path.display(),
                block.origin_description()
            )),
            None => Ok(()),
        }
    }

    fn load_addin_with_lifecycle(
        &mut self,
        path: &Path,
        expected_hash: Option<&str>,
        install: bool,
    ) -> Reply {
        let refused = |message: String| Reply::Refused { message };
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
        let is_xlam = extension.as_deref() == Some("xlam");
        if extension.as_deref() != Some("xll") && !is_xlam {
            return refused(format!(
                "{} is not an .xll or .xlam add-in; only those load here",
                path.display()
            ));
        }
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        if self.loaded_paths().contains(&path) {
            return refused(format!("{} is already loaded", path.display()));
        }
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => return refused(format!("{}: {error}", path.display())),
        };
        let hash = format!("sha256:{}", calc_verdict::sha256_hex(&bytes));
        if let Some(expected) = expected_hash.filter(|expected| !expected.is_empty())
            && expected != hash
        {
            return refused(format!(
                "{} is not the file the session listed (it holds {hash}, the session listed {expected}). Choose the file again to accept the change.",
                path.display()
            ));
        }
        let notes = if is_xlam {
            let level = match self.vba_level() {
                // The stored level is not a decision about a file from elsewhere.
                Ok(_) if self.port.session().macro_policy().pinned().is_none()
                    && calc_platform_desktop::origin::file_origin(&path).block().is_some() => MacroSecurity::Guarded,
                Ok(level) => level,
                Err(message) => return refused(message),
            };
            // Parse the exact bytes covered by the person's trust decision.
            let loaded = dna_onecalc::file::read_vba_addin(bytes)
                .and_then(|project| self.libs.load_xlam(&path, &project, install, level));
            match loaded {
                Ok(notes) => notes,
                Err(message) => return refused(format!("{}: {message}", path.display())),
            }
        } else {
            if let Err(message) = self.admit_xll(&path).and_then(|()| self.libs.load_xll(&path)) {
                return refused(message);
            }
            Vec::new()
        };
        self.loaded_files.insert(path, (hash, notes));
        if let Err(message) = self.publish() {
            return refused(message);
        }
        self.list_loaded();
        Reply::Addins(self.loaded_view())
    }

    fn unload_addin(&mut self, path: &str) -> Reply {
        let wanted = Path::new(path);
        let path = self
            .loaded_paths()
            .into_iter()
            .find(|held| held == wanted)
            .unwrap_or_else(|| wanted.to_owned());
        let unloaded = if self
            .libs
            .loaded_xlam()
            .iter()
            .any(|(held, _)| *held == path)
        {
            self.libs.unload_xlam(&path)
        } else {
            self.libs.unload_xll(&path)
        };
        if let Err(message) = unloaded {
            return Reply::Refused { message };
        }
        self.loaded_files.remove(&path);
        if let Err(message) = self.publish() {
            return Reply::Refused { message };
        }
        let listed: Vec<AddinRef> = self
            .port
            .session()
            .addins()
            .iter()
            .filter(|held| Path::new(&held.path) != path)
            .cloned()
            .collect();
        self.port.session_mut().set_addins(listed);
        Reply::Addins(self.loaded_view())
    }

    /// A file chosen to open (by dialog or from the recent list): opened, and remembered when it
    /// is a session; refused with the offer when it is not.
    fn open_chosen(&mut self, name: String, bytes: Vec<u8>) -> Reply {
        let origin = self.files.opened_origin();
        let path = self.files.opened_path();
        let kept = bytes.clone();
        let reply = self.port.send(Request::Open {
            name: name.clone(),
            bytes,
            origin,
        });
        let opened = matches!(reply, Reply::Opened(_));
        self.note_refusal(&reply, path.clone(), Some(name), Some(kept));
        if opened {
            self.path = path.map(|p| p.display().to_string());
            if let Some(path) = self.path.clone() {
                self.files.remember(&path);
            }
        }
        self.finish(reply)
    }

    /// Keeps a refused file for Open in DNA Calc, and forgets the last one when a file opens.
    fn note_refusal(
        &mut self,
        reply: &Reply,
        path: Option<PathBuf>,
        name: Option<String>,
        bytes: Option<Vec<u8>>,
    ) {
        match (reply, name, bytes) {
            (Reply::NotASession { .. }, Some(name), Some(bytes)) => {
                self.refused = Some(Refused { path, name, bytes });
            }
            (Reply::Opened(_), ..) => self.refused = None,
            _ => {}
        }
    }

    /// Save: to the file the session came from when there is one of the kind the session saves as
    /// now, otherwise (and for Save as) through the dialog.
    fn save_native(&mut self, ask: bool) -> Reply {
        self.list_loaded();
        let in_place = self
            .path
            .as_ref()
            .filter(|path| !ask && same_extension(path, &self.port.save_name()))
            .cloned();
        match self
            .port
            .save_with_confirmation(in_place.is_none(), |message| {
                self.files.continue_save(message)
            }) {
            Reply::File { name, bytes } => {
                if let Some(path) = in_place {
                    match self.files.write_in_place(&path, &bytes) {
                        Ok(true) => {
                            self.dirty = false;
                            self.files.remember(&path);
                            return Reply::Saved { path };
                        }
                        Ok(false) => {}
                        Err(message) => return Reply::Refused { message },
                    }
                }
                match self.files.choose_save(&name, &bytes) {
                    Ok(Some(path)) => {
                        self.path = Some(path.clone());
                        self.dirty = false;
                        self.files.remember(&path);
                        Reply::Saved { path }
                    }
                    Ok(None) => Reply::Cancelled,
                    Err(message) => Reply::Refused { message },
                }
            }
            other => other,
        }
    }

    fn open_scratch_workbook(
        &mut self,
        name: String,
        bytes: Vec<u8>,
    ) -> Result<NativeWorkbookAnswer, Refusal> {
        let (trial, notes) =
            self.port
                .session_mut()
                .open_workbench(bytes, &name, self.files.opened_origin())?;
        self.pending_addin = None;
        self.libs.unload_vba();
        self.publish()
            .map_err(|reason| Refusal::Invalid { reason })?;
        let can_enable_macros = self
            .port
            .session()
            .project()
            .is_some_and(|p| p.macros == dna_onecalc::MacroState::Disabled);
        if let Some(path) = self.files.opened_path() {
            self.files.remember(&path.to_string_lossy());
        }
        Ok(NativeWorkbookAnswer::Opened {
            name,
            trial: Box::new(trial),
            recent: self.files.recent(),
            notes,
            can_enable_macros,
        })
    }

    fn native_workbook_operation(
        &mut self,
        operation: NativeWorkbookOperation,
    ) -> Result<FormulaAnswer, Refusal> {
        let invalid = |reason| Refusal::Invalid { reason };
        let answer = match operation {
            NativeWorkbookOperation::Recent => NativeWorkbookAnswer::Recent(Some(self.files.recent())),
            NativeWorkbookOperation::New => {
                self.handle(Request::New);
                NativeWorkbookAnswer::Opened {
                    name: String::new(),
                    trial: Default::default(),
                    recent: self.files.recent(),
                    notes: Vec::new(),
                    can_enable_macros: false,
                }
            }
            NativeWorkbookOperation::EnableMacros => {
                self.port.session_mut().enable_macros().map_err(invalid)?;
                return Ok(self.provider_catalog());
            }
            NativeWorkbookOperation::Choose => match self.files.choose_open().map_err(invalid)? {
                Some((name, bytes)) => self.open_scratch_workbook(name, bytes)?,
                None => NativeWorkbookAnswer::Cancelled,
            },
            NativeWorkbookOperation::OpenRecent { path } => {
                if !self.files.recent().contains(&path) {
                    return Err(invalid("That workbook is no longer in recent files".into()));
                }
                let (name, bytes) = self.files.read_recent(Path::new(&path)).map_err(invalid)?;
                self.open_scratch_workbook(name, bytes)?
            }
            NativeWorkbookOperation::SaveAs(trial) => {
                self.list_loaded();
                let bytes = self
                    .port
                    .session_mut()
                    .save_workbench(*trial, |message| self.files.continue_save(message))?;
                match self
                    .files
                    .choose_save(&self.port.save_name(), &bytes)
                    .map_err(invalid)?
                {
                    Some(path) => {
                        self.files.remember(&path);
                        NativeWorkbookAnswer::Saved { path, recent: self.files.recent() }
                    }
                    None => NativeWorkbookAnswer::Cancelled,
                }
            }
        };
        Ok(FormulaAnswer::NativeWorkbook(answer))
    }

    /// The window is closing: with unsaved changes the person is asked, and `false` keeps it open
    /// (they cancelled, or the save they asked for did not happen).
    pub fn close_requested(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        let name = if self.state_name.is_empty() {
            "Untitled".to_owned()
        } else {
            self.state_name.clone()
        };
        match self.files.confirm_close(&name) {
            CloseChoice::Discard => true,
            CloseChoice::Cancel => false,
            CloseChoice::Save => matches!(self.save_native(false), Reply::Saved { .. }),
        }
    }

    /// The handles the session gives the add-ins' registrations: what an RTD declaration is keyed by.
    fn rtd_providers(&self) -> BTreeSet<RtdProvider> {
        self.libs
            .registration_names()
            .iter()
            .filter_map(|name| self.port.session().bind_function(name))
            .collect()
    }

    /// The formula is being replaced: its topics leave the ledger now and disconnect once the new
    /// formula has been calculated ([`Self::settle_rtd`]).
    fn retire_rtd(&mut self) {
        let Some(rtd) = self.libs.rtd() else { return };
        let (providers, at) = (self.rtd_providers(), self.port.session().formula_cell());
        match rtd.begin_replacement(&providers, at) {
            Ok(retired) => {
                for (topic, lease) in retired {
                    self.port.session_mut().retire_rtd(topic, lease);
                }
            }
            Err(message) => eprintln!("dna-onecalc-desktop: RTD: {message}"),
        }
    }

    /// An evaluation ended: the replaced formula's topics disconnect, and the client keeps only
    /// the connections the evaluation declared.
    fn settle_rtd(&mut self) {
        let Some(rtd) = self.libs.rtd() else { return };
        let (providers, at) = (self.rtd_providers(), self.port.session().formula_cell());
        let invocations = self.port.session().rtd_invocations().clone();
        if trace() {
            eprintln!(
                "onecalc-trace: settle: {} invocation(s), {} read(s)",
                invocations.len(),
                self.port.session().rtd_reads().len()
            );
        }
        for result in [
            rtd.finish_replacement(&providers, at),
            rtd.reconcile_evaluation(&providers, at, &invocations),
        ] {
            if let Err(message) = result {
                eprintln!("dna-onecalc-desktop: RTD: {message}");
            }
        }
        // Admissions are the ledger's record; nothing here lists them.
        self.port.session_mut().take_rtd_admissions();
        self.after_evaluation = true;
    }

    /// The session was replaced: the old formula's topics disconnect.
    fn release_rtd(&mut self) {
        self.last_formula = None;
        if self.libs.rtd().is_some() {
            self.retire_rtd();
            self.settle_rtd();
        }
    }

    /// Takes the real-time values that arrived since the last call, between requests. `true` when
    /// the formula read one of them: the page evaluates it again.
    pub fn poll_rtd(&mut self) -> bool {
        if self.libs.rtd().is_none() {
            return false;
        }
        let mut changed = false;
        let evaluating = std::mem::take(&mut self.after_evaluation);
        let inputs = self.libs.poll_rtd(evaluating);
        if trace() && (!inputs.is_empty() || evaluating) {
            eprintln!(
                "onecalc-trace: poll (after evaluation {evaluating}) gave {} input(s)",
                inputs.len()
            );
        }
        for input in inputs {
            let session = self.port.session_mut();
            let disposition = session.update_rtd(
                input.topic.clone(),
                input.lease,
                input.sequence,
                input.value,
            );
            if trace() {
                eprintln!(
                    "onecalc-trace: update {:?} lease {:?} sequence {} admitted as {disposition:?}, read {}",
                    input.topic,
                    input.lease,
                    input.sequence,
                    session.reads_rtd(&input.topic, input.lease)
                );
            }
            // The session already admitted the connection's own first value as it was returned.
            if disposition == calc_fml::rtd::RtdDisposition::Accepted
                && session.reads_rtd(&input.topic, input.lease)
            {
                changed = true;
            }
        }
        self.port.session_mut().take_rtd_admissions();
        changed
    }

    pub fn handle(&mut self, request: Request) -> Reply {
        if self.libs.changed() {
            let _ = self.publish();
        }
        match request {
            Request::SkinFormula(FormulaQuery::Providers) => {
                Reply::SkinFormula(Ok(self.provider_catalog()))
            }
            Request::SkinOperation(FormulaOperation::Provider(operation)) => {
                Reply::SkinFormula(self.provider_operation(operation))
            }
            Request::SkinOperation(FormulaOperation::NativeWorkbook(operation)) => {
                Reply::SkinFormula(self.native_workbook_operation(operation))
            }
            Request::SkinFormula(FormulaQuery::Stage(trial)) => {
                // Record the native calls of this evaluation while retaining the main result.
                self.libs.trace_calls(STAGE_CALLS);
                let reply = self.handle(Request::SkinFormula(FormulaQuery::EvaluateUnpinned(trial)));
                let calls = self.libs.take_calls();
                self.libs.trace_calls(0);
                let result = match reply {
                    Reply::SkinFormula(Ok(FormulaAnswer::Evaluated(shown))) => match &shown.value {
                        TrialValue::Scalar(cell) => cell.formatted.clone(),
                        TrialValue::Array { rows, columns, .. } => {
                            format!("an array of {rows} rows and {columns} columns")
                        }
                    },
                    Reply::SkinFormula(Err(refusal)) => format!("not evaluated: {refusal:?}"),
                    Reply::Refused { message } => format!("not evaluated: {message}"),
                    _ => String::new(),
                };
                Reply::SkinFormula(Ok(FormulaAnswer::Stage(Stage { native: true, result, calls })))
            }
            Request::OpenNative => match self.files.choose_open() {
                Err(message) => Reply::Refused { message },
                Ok(None) => Reply::Cancelled,
                Ok(Some((name, bytes))) => self.open_chosen(name, bytes),
            },
            Request::OpenRecent { path } => match self.files.read_recent(Path::new(&path)) {
                Err(message) => Reply::Refused { message },
                Ok((name, bytes)) => self.open_chosen(name, bytes),
            },
            Request::Recent => Reply::Recent(self.files.recent()),
            Request::SessionState { dirty, name } => {
                self.dirty = dirty;
                self.state_name = name;
                Reply::Accepted
            }
            Request::OpenInDnaCalc => match &self.refused {
                None => Reply::Refused {
                    message: "No file was refused, so there is nothing to open in DNA Calc."
                        .to_owned(),
                },
                Some(file) => {
                    match self
                        .files
                        .open_in_dna_calc(file.path.as_deref(), &file.name, &file.bytes)
                    {
                        Ok(()) => Reply::Accepted,
                        Err(message) => Reply::Refused { message },
                    }
                }
            },
            // The person enabled macros for this file: the project compiles and `Workbook_Open`
            // runs; the add-ins the host loaded stay loaded (this is not a new file).
            request @ (Request::EnableMacros | Request::UnblockMacros) => {
                match self.port.send(request) {
                    Reply::Opened(mut opened) => {
                        let _ = self.publish();
                        opened.shown.functions_version = self.port.session().functions_version();
                        opened.loaded = self
                            .loaded_paths()
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect();
                        Reply::Opened(opened)
                    }
                    other => other,
                }
            }
            // The person's macro security level is stored per user; a level the flag or the variable
            // pins is shown and never stored (dc-15dk).
            request @ Request::SetMacroSecurity { .. } => {
                let reply = self.port.send(request);
                if let Reply::MacroPolicy(policy) = &reply
                    && policy.pinned().is_none()
                {
                    self.files.store_macro_level(policy.level());
                }
                reply
            }
            Request::SaveNative => self.save_native(false),
            Request::SaveAsNative => self.save_native(true),
            Request::Save => {
                self.list_loaded();
                self.port.send(Request::Save)
            }
            mut request @ (Request::Open { .. } | Request::New) => {
                let (name, bytes) = match &request {
                    Request::Open { name, bytes, .. } => (Some(name.clone()), Some(bytes.clone())),
                    _ => (None, None),
                };
                if let Request::Open { origin, .. } = &mut request {
                    // Page-supplied bytes carry no native file identity or origin evidence.
                    *origin = dna_onecalc::FileOrigin::Unknown;
                }
                let reply = self.port.send(request);
                if matches!(reply, Reply::Opened(_)) {
                    self.path = None;
                }
                self.note_refusal(&reply, None, name, bytes);
                self.finish(reply)
            }
            Request::LoadAddinNative => match self.files.choose_addin() {
                Err(message) => Reply::Refused { message },
                Ok(None) => Reply::Cancelled,
                Ok(Some(path)) => self.load_addin(&path, None),
            },
            Request::LoadAddin {
                path,
                expected_hash,
            } => self.load_addin(Path::new(&path), expected_hash.as_deref()),
            Request::UnloadAddin { path } => self.unload_addin(&path),
            Request::Addins => Reply::Addins(self.loaded_view()),
            // A VBA module lives beside the add-ins, so that loading one leaves the add-ins'
            // functions callable and loading an add-in leaves the module's.
            // In an .xlsm session the module is the file project's: the session edits it.
            request @ Request::LoadVba { .. } if self.port.session().project().is_some() => {
                self.port.send(request)
            }
            Request::LoadVba { name, source } => {
                let before = self.port.session().user_function_names();
                if let Err(message) = self.vba_level().and_then(|level| self.libs.load_vba(&name, &source, level)) {
                    return Reply::Refused { message };
                }
                if let Err(message) = self.publish() {
                    return Reply::Refused { message };
                }
                self.port.session_mut().record_vba_module(name, source);
                let names = self
                    .port
                    .session()
                    .user_function_names()
                    .into_iter()
                    .filter(|name| !before.contains(name))
                    .collect();
                Reply::Functions { names }
            }
            Request::UnloadVba => {
                self.libs.unload_vba();
                let _ = self.publish();
                self.port.session_mut().unload_vba_module();
                Reply::Accepted
            }
            Request::Evaluate(authored) => {
                // The add-ins hear of the cells the person changed (the grid's entries) and of the
                // formula's cell, then that a calculation finished.
                let columns = dna_onecalc::grid::COLUMNS as usize;
                let changed: Vec<(u32, u32)> = authored
                    .grid
                    .iter()
                    .enumerate()
                    .filter(|(index, entry)| {
                        self.last_grid
                            .get(*index)
                            .map_or(!entry.is_empty(), |last| last != *entry)
                    })
                    .map(|(index, _)| ((index / columns) as u32 + 1, (index % columns) as u32 + 1))
                    .collect();
                self.last_grid = authored.grid.clone();
                // A replaced formula lets go of the real-time topics it read; the topics the new
                // one reads connect first and the old ones disconnect after (as Excel does).
                let key = (authored.formula.clone(), authored.formula_cell.clone());
                let replaced = self
                    .last_formula
                    .replace(key.clone())
                    .is_some_and(|last| last != key);
                if replaced {
                    self.retire_rtd();
                }
                let reply = self.port.send(Request::Evaluate(authored));
                self.settle_rtd();
                let cell = self.port.session().formula_cell();
                for (row, column) in changed {
                    self.libs.cell_changed(row, column);
                }
                self.libs.cell_changed(cell.row(), cell.column());
                self.libs.calculated();
                reply
            }
            other => self.port.send(other),
        }
    }
}

/// Whether `DNACALC_ONECALC_TRACE` asks for a trace of the real-time updates on stderr.
fn trace() -> bool {
    std::env::var_os("DNACALC_ONECALC_TRACE").is_some()
}

/// Whether the file at `path` and the file name `name` have the same extension.
fn same_extension(path: &str, name: &str) -> bool {
    let extension = |text: &str| text.rsplit('.').next().map(str::to_ascii_lowercase);
    extension(path) == extension(name)
}

/// `sha256:` and the hex digest of the file, as a session lists an add-in.
fn file_hash(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(format!("sha256:{}", calc_verdict::sha256_hex(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_fml::{CallableDescriptor, CallableParameter, UserFunction};
    use calc_value::CalcValue;
    use dna_onecalc::shown::Authored;
    use std::rc::Rc;

    /// A chooser the test scripts: what the person would pick, and what was written.
    #[derive(Default)]
    struct Scripted {
        open: Option<(String, Vec<u8>)>,
        save_to: Option<String>,
        continue_save: bool,
        errors: Vec<String>,
        addin: Option<PathBuf>,
        written: Vec<(String, Vec<u8>)>,
        origin: dna_onecalc::FileOrigin,
        /// The path `choose_open` and `read_recent` report as the file they read.
        path: Option<PathBuf>,
        /// What the recent list holds, and what `remember` was told.
        recent: Vec<String>,
        /// Whether Save may write in place; the paths it wrote to, with their bytes.
        in_place: bool,
        in_place_written: Vec<(String, Vec<u8>)>,
        /// What the person answers when asked about unsaved changes, and the names asked about.
        close: Option<CloseChoice>,
        asked: Vec<String>,
        /// A message when DNA Calc is absent; the files it was asked to open (path, name, bytes).
        dna_calc: Option<String>,
        launched: Vec<(Option<PathBuf>, String, usize)>,
        /// The macro security levels `store_macro_level` was told to keep, in order.
        stored: Vec<dna_onecalc::MacroSecurity>,
    }

    impl Files for Scripted {
        fn choose_open(&mut self) -> Result<Option<(String, Vec<u8>)>, String> {
            Ok(self.open.take())
        }

        fn opened_origin(&self) -> dna_onecalc::FileOrigin {
            self.origin
        }

        fn store_macro_level(&mut self, level: dna_onecalc::MacroSecurity) {
            self.stored.push(level);
        }

        fn continue_save(&mut self, message: &str) -> bool {
            self.errors.push(message.into());
            self.continue_save
        }

        fn choose_save(&mut self, suggested: &str, bytes: &[u8]) -> Result<Option<String>, String> {
            Ok(self.save_to.take().map(|path| {
                self.written.push((path.clone(), bytes.to_vec()));
                assert_eq!(
                    suggested,
                    if path.ends_with(".xlsm") {
                        "onecalc-session.xlsm"
                    } else {
                        "onecalc-session.xlsx"
                    }
                );
                path
            }))
        }

        fn choose_addin(&mut self) -> Result<Option<PathBuf>, String> {
            Ok(self.addin.take())
        }

        fn opened_path(&self) -> Option<PathBuf> {
            self.path.clone()
        }

        fn read_recent(&mut self, path: &Path) -> Result<(String, Vec<u8>), String> {
            self.path = Some(path.to_owned());
            self.open
                .take()
                .ok_or_else(|| format!("{} is gone", path.display()))
        }

        fn recent(&self) -> Vec<String> {
            self.recent.clone()
        }

        fn remember(&mut self, path: &str) {
            self.recent.insert(0, path.to_owned());
        }

        fn write_in_place(&mut self, path: &str, bytes: &[u8]) -> Result<bool, String> {
            if self.in_place {
                self.in_place_written
                    .push((path.to_owned(), bytes.to_vec()));
            }
            Ok(self.in_place)
        }

        fn confirm_close(&mut self, name: &str) -> CloseChoice {
            self.asked.push(name.to_owned());
            self.close.expect("the test scripts the answer")
        }

        fn open_in_dna_calc(
            &mut self,
            path: Option<&Path>,
            name: &str,
            bytes: &[u8],
        ) -> Result<(), String> {
            if let Some(message) = &self.dna_calc {
                return Err(message.clone());
            }
            self.launched
                .push((path.map(Path::to_owned), name.to_owned(), bytes.len()));
            Ok(())
        }
    }

    /// An add-in function that doubles its argument.
    #[derive(Debug)]
    struct Double;
    impl UserFunction for Double {
        fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
            Ok(CalcValue::number(
                arguments
                    .first()
                    .and_then(CalcValue::as_number)
                    .unwrap_or(0.)
                    * 2.,
            ))
        }
    }

    /// The demo add-in's shared object, which cargo builds beside the tests, under an add-in's name.
    #[cfg(unix)]
    fn demo_addin() -> PathBuf {
        assert_eq!(calc_xll_demo::FUNCTIONS.len(), 4);
        let deps = std::env::current_exe().unwrap().parent().unwrap().to_owned();
        let library = format!("{}calc_xll_demo{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        let built = [deps.join(&library), deps.parent().unwrap().join(&library)]
            .into_iter()
            .find(|path| path.is_file())
            .expect("cargo builds the demo add-in's library beside the tests");
        let dir = std::env::temp_dir().join(format!("dna-onecalc-demo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let addin = dir.join("dna-demo.xll");
        std::fs::copy(built, &addin).unwrap();
        addin
    }

    /// Native-only: dlopens the demo add-in through the portable loader.
    /// dc-svxa0: the cabinet and the stage over a real add-in on Linux, through the requests the
    /// page sends: choose, trust and load; the catalogue carries each function's registration;
    /// the stage answers with every native call of one evaluation, refusals included.
    #[cfg(unix)]
    #[test]
    fn the_cabinet_and_the_stage_show_a_real_add_in_loaded_through_the_portable_loader() {
        use dna_onecalc::skin::{ArrayPosition, BoundaryOutcome, Provenance, Trial};
        let addin = demo_addin();
        let (session, set) = crate::addins::session_and_addins("Sheet1").unwrap();
        let files = Scripted { addin: Some(addin.clone()), ..Scripted::default() };
        let mut host = Host::new(session, files, crate::addins::Addins::new(set));
        let provider = |operation| Request::SkinOperation(FormulaOperation::Provider(operation));
        let Reply::SkinFormula(Ok(FormulaAnswer::ProviderCandidate(Some(_)))) =
            host.handle(provider(ProviderOperation::ChooseNative))
        else {
            panic!("the chosen add-in is offered for trust")
        };
        let Reply::SkinFormula(Ok(FormulaAnswer::Providers(catalogue))) =
            host.handle(provider(ProviderOperation::LoadNative))
        else {
            panic!("the add-in loads")
        };
        assert!(catalogue.native);
        assert_eq!(catalogue.libraries.len(), 1);
        assert_eq!(catalogue.libraries[0].functions, calc_xll_demo::FUNCTIONS);
        let mix = catalogue
            .functions
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case("DnaMixColour"))
            .unwrap_or_else(|| panic!("in the drawer: {:?}", catalogue.functions));
        assert_eq!(mix.signature, "DnaMixColour(first, second, share)");
        assert_eq!(mix.origin, "xll dna-demo.xll");
        let registration = mix.provenance.as_ref().expect("a native function carries its registration");
        assert_eq!(registration.library, "dna-demo.xll");
        assert_eq!(registration.procedure, "DnaMixColour");
        assert_eq!(registration.type_text, "QC%C%B");
        assert_eq!(registration.category, calc_xll_demo::CATEGORY);
        assert_eq!((registration.result.code.as_str(), registration.result.crosses_as.as_str()), ("Q", "XLOPER12 *"));
        let parameters: Vec<_> = registration
            .parameters
            .iter()
            .map(|p| (p.name.as_str(), p.kind.code.as_str(), p.kind.crosses_as.as_str()))
            .collect();
        assert_eq!(
            parameters,
            [
                ("first", "C%", "wchar_t * (null-terminated)"),
                ("second", "C%", "wchar_t * (null-terminated)"),
                ("share", "B", "double"),
            ]
        );
        assert!(registration.traits.is_empty());

        let stage = |host: &mut Host<Scripted, crate::addins::Addins>, formula: &str| {
            let trial = Trial { formula: formula.to_owned(), ..Trial::default() };
            match host.handle(Request::SkinFormula(FormulaQuery::Stage(trial))) {
                Reply::SkinFormula(Ok(FormulaAnswer::Stage(stage))) => stage,
                other => panic!("{other:?}"),
            }
        };
        let Reply::SkinFormula(Ok(FormulaAnswer::Evaluated(primary))) =
            host.handle(Request::SkinFormula(FormulaQuery::Evaluate(Trial {
                formula: "=SEQUENCE(33)".into(),
                ..Trial::default()
            })))
        else {
            panic!("the primary array evaluates")
        };
        let Provenance::Calculated { calc } = primary.provenance else {
            panic!("the primary result has a calculation generation")
        };
        let shown = stage(&mut host, "=DnaSparkline({3,1,4,1,5,9,2,6})");
        assert!(shown.native);
        assert_eq!(shown.result, "▃▁▄▁▅█▂▅");
        assert_eq!(shown.calls.len(), 1, "{:?}", shown.calls);
        let call = &shown.calls[0];
        assert_eq!((call.function.as_str(), call.type_text.as_str()), ("DnaSparkline", "QQ"));
        assert_eq!(call.arguments[0].wire, "xltypeMulti");
        assert_eq!(call.arguments[0].given, "array of 1 rows and 8 columns: 3, 1, 4, 1, ...");
        let callbacks: Vec<_> = call.callbacks.iter().map(|c| (c.name.as_str(), c.count, c.status)).collect();
        assert_eq!(callbacks, [("MIN", 1, 0), ("MAX", 1, 0)]);
        let Reply::SkinFormula(Ok(FormulaAnswer::Evaluated(next))) =
            host.handle(Request::SkinFormula(FormulaQuery::ArrayWindow {
                calc,
                position: ArrayPosition { row: 32, column: 0 },
            }))
        else {
            panic!("the stage leaves the primary result pageable")
        };
        let TrialValue::Array { cells, .. } = next.value else {
            panic!("missing array page")
        };
        assert_eq!(cells[0][0].raw.display(), "33");
        assert_eq!(
            call.outcome,
            BoundaryOutcome::Returned {
                wire: "xltypeStr".into(),
                returned: "\"▃▁▄▁▅█▂▅\"".into(),
                value: "\"▃▁▄▁▅█▂▅\"".into(),
                release: String::new(),
            }
        );

        // Two calls in one formula, in the order they ran; the mixer's result is the add-in's to free.
        let shown = stage(&mut host, "=DnaDescribe(DnaMixColour(\"#FF0000\",\"#0000FF\",0.25))");
        assert_eq!(shown.result, "xltypeStr of 7 characters");
        let names: Vec<_> = shown.calls.iter().map(|c| c.function.as_str()).collect();
        assert_eq!(names, ["DnaMixColour", "DnaDescribe"]);
        let BoundaryOutcome::Returned { wire, value, release, .. } = &shown.calls[0].outcome else {
            panic!("{:?}", shown.calls[0].outcome)
        };
        assert_eq!((wire.as_str(), value.as_str(), release.as_str()), ("xltypeStr | xlbitDLLFree", "\"#BF0040\"", "the add-in's xlAutoFree12"));

        // A refusal is part of the story: text that is no number never enters the function.
        let shown = stage(&mut host, "=DnaMixColour(\"#FF0000\",\"#0000FF\",\"half\")");
        assert_eq!(shown.result, "#VALUE!");
        assert_eq!(shown.calls[0].outcome, BoundaryOutcome::NotEntered { argument: 2, value: "#VALUE!".into() });
        assert_eq!(shown.calls[0].arguments[2].given, "\"half\"");
        assert_eq!(shown.calls[0].arguments[2].passed, None);

        // A formula with no add-in call has an empty stage; nothing stays recorded afterwards.
        let shown = stage(&mut host, "=1+2");
        assert_eq!((shown.result.as_str(), shown.calls.len()), ("3", 0));
        host.handle(Request::SkinFormula(FormulaQuery::Evaluate(Trial {
            formula: "=DnaDescribe(1)".into(),
            ..Trial::default()
        })));
        assert!(host.libs.take_calls().is_empty(), "an ordinary evaluation is not recorded");

        let path = addin.display().to_string();
        let Reply::SkinFormula(Ok(FormulaAnswer::Providers(after))) =
            host.handle(provider(ProviderOperation::UnloadNative { path }))
        else {
            panic!("the add-in unloads")
        };
        assert!(after.libraries.is_empty() && after.functions.is_empty());
    }

    /// The C add-in whose `DnaCallerKind()` asks for its caller, compiled from the portable header
    /// into a file named as an add-in.
    #[cfg(unix)]
    fn caller_addin() -> PathBuf {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let include = manifest.join("../../crates/calc-xll-abi/include");
        let dir = std::env::temp_dir().join(format!("dna-onecalc-caller-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let addin = dir.join("dna-caller.xll");
        let build = std::process::Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-fshort-wchar", "-I"])
            .arg(&include)
            .arg(manifest.join("../../crates/calc-xll-host/tests/fixtures/caller_addin.c"))
            .arg(include.join("xlcall.c"))
            .arg("-o")
            .arg(&addin)
            .output()
            .expect("a C compiler (cc) is required");
        assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
        addin
    }

    /// Native-only: runs the system C compiler and dlopens the result through the portable loader.
    /// dc-snz.2: the Formula Explorer hosts functions on values only (owner policy 2026-11-11). A
    /// C add-in recompiled against the portable header loads through the page's requests; its
    /// xlfCaller is refused as needing a workbook, the refusal `ROW()` gets, and the stage shows
    /// the refused callback.
    #[cfg(unix)]
    #[test]
    fn the_formula_explorer_refuses_an_add_ins_xlf_caller_as_needing_a_workbook() {
        use dna_onecalc::skin::{Refusal, Trial};
        let addin = caller_addin();
        let (session, set) = crate::addins::session_and_addins("Sheet1").unwrap();
        let files = Scripted { addin: Some(addin.clone()), ..Scripted::default() };
        let mut host = Host::new(session, files, crate::addins::Addins::new(set));
        let provider = |operation| Request::SkinOperation(FormulaOperation::Provider(operation));
        let Reply::SkinFormula(Ok(FormulaAnswer::ProviderCandidate(Some(_)))) =
            host.handle(provider(ProviderOperation::ChooseNative))
        else {
            panic!("the chosen add-in is offered for trust")
        };
        let Reply::SkinFormula(Ok(FormulaAnswer::Providers(catalogue))) =
            host.handle(provider(ProviderOperation::LoadNative))
        else {
            panic!("the add-in loads")
        };
        assert!(catalogue.functions.iter().any(|f| f.name.eq_ignore_ascii_case("DnaCallerKind")));
        let mut evaluate = |formula: &str| {
            host.handle(Request::SkinFormula(FormulaQuery::Evaluate(Trial {
                formula: formula.to_owned(),
                ..Trial::default()
            })))
        };
        for formula in ["=ROW()", "=DnaCallerKind()"] {
            match evaluate(formula) {
                Reply::SkinFormula(Err(Refusal::RequiresWorkbook { route, .. })) => assert_eq!(route.0, formula),
                other => panic!("{formula}: expected the needs-a-workbook refusal, got {other:?}"),
            }
        }
        let Reply::SkinFormula(Ok(FormulaAnswer::Stage(shown))) =
            host.handle(Request::SkinFormula(FormulaQuery::Stage(Trial {
                formula: "=DnaCallerKind()".into(),
                ..Trial::default()
            })))
        else {
            panic!("the stage answers")
        };
        assert_eq!(shown.calls.len(), 1, "{shown:?}");
        let callbacks: Vec<_> = shown.calls[0].callbacks.iter().map(|c| (c.name.as_str(), c.status)).collect();
        assert_eq!(callbacks, [("CALLER", 32)], "{shown:?}");
    }

    /// The add-in set the tests script: loading a file named `*.xll` registers `Double` (documented
    /// as `xlfRegister` would), and a file called `broken.xll` fails to load.
    #[derive(Default)]
    struct Fake {
        xlls: Vec<PathBuf>,
        /// Each VBA add-in loaded: its path, its module count and whether it was installed.
        xlams: Vec<(PathBuf, usize, bool)>,
        /// The level each VBA add-in and module was loaded at, in order.
        levels: Vec<MacroSecurity>,
        vba: Vec<String>,
        generation: u32,
        seen: u32,
        events: Vec<(u32, u32)>,
        calculations: u32,
        /// The RTD client, when the test gives the add-ins one; the values its servers sent.
        rtd: Option<Rc<FakeRtd>>,
        updates: Vec<RtdUpdate>,
    }

    /// An RTD client that records what the host asks of it, in order.
    #[derive(Default)]
    struct FakeRtd {
        asked: std::cell::RefCell<Vec<&'static str>>,
    }

    impl FakeRtd {
        fn take(&self) -> Vec<&'static str> {
            std::mem::take(&mut *self.asked.borrow_mut())
        }
    }

    impl RtdLinks for FakeRtd {
        fn begin_replacement(
            &self,
            _providers: &BTreeSet<RtdProvider>,
            _caller: CellKey,
        ) -> Result<Vec<(TopicKey, RtdLease)>, String> {
            self.asked.borrow_mut().push("begin");
            Ok(Vec::new())
        }

        fn finish_replacement(
            &self,
            _providers: &BTreeSet<RtdProvider>,
            _caller: CellKey,
        ) -> Result<(), String> {
            self.asked.borrow_mut().push("finish");
            Ok(())
        }

        fn reconcile_evaluation(
            &self,
            _providers: &BTreeSet<RtdProvider>,
            _caller: CellKey,
            _invocations: &BTreeSet<u64>,
        ) -> Result<(), String> {
            self.asked.borrow_mut().push("reconcile");
            Ok(())
        }
    }

    impl Libraries for Fake {
        fn rtd(&self) -> Option<Rc<dyn RtdLinks>> {
            let client: Rc<FakeRtd> = self.rtd.clone()?;
            Some(client)
        }

        fn poll_rtd(&mut self, _evaluating: bool) -> Vec<RtdUpdate> {
            std::mem::take(&mut self.updates)
        }

        fn load_xll(&mut self, path: &Path) -> Result<(), String> {
            if path.file_name().is_some_and(|n| n == "broken.xll") {
                return Err("xlAutoOpen failed; after rollback: 0 active registrations".into());
            }
            self.xlls.push(path.to_owned());
            self.generation += 1;
            Ok(())
        }

        fn unload_xll(&mut self, path: &Path) -> Result<(), String> {
            let before = self.xlls.len();
            self.xlls.retain(|held| held != path);
            if self.xlls.len() == before {
                return Err(format!("{} is not loaded", path.display()));
            }
            self.generation += 1;
            Ok(())
        }

        fn loaded(&self) -> Vec<(PathBuf, Vec<String>)> {
            self.xlls
                .iter()
                .map(|path| (path.clone(), vec!["Double".to_owned()]))
                .collect()
        }

        fn load_xlam(
            &mut self,
            path: &Path,
            project: &[u8],
            install: bool,
            level: MacroSecurity,
        ) -> Result<Vec<String>, String> {
            self.levels.push(level);
            let count = calc_vba::read_office_project(project)?.modules().len();
            self.xlams.push((path.to_owned(), count, install));
            self.generation += 1;
            Ok(vec![format!("{count} module(s)")])
        }

        fn unload_xlam(&mut self, path: &Path) -> Result<(), String> {
            self.xlams.retain(|(held, _, _)| held != path);
            self.generation += 1;
            Ok(())
        }

        fn loaded_xlam(&self) -> Vec<(PathBuf, Vec<String>)> {
            self.xlams
                .iter()
                .map(|(path, _, _)| (path.clone(), vec!["DnaAdd".to_owned()]))
                .collect()
        }

        fn load_vba(&mut self, name: &str, source: &str, level: MacroSecurity) -> Result<(), String> {
            self.levels.push(level);
            if source.contains("Function (") {
                return Err("does not compile".into());
            }
            self.vba.push(name.to_owned());
            Ok(())
        }

        fn unload_vba(&mut self) {
            self.vba.clear();
        }

        fn callables(&self) -> Result<CallableTable, String> {
            let mut table = CallableTable::new();
            if !self.xlls.is_empty() {
                table.register_described(
                    None,
                    "Double",
                    Rc::new(Double),
                    CallableDescriptor {
                        name: "Double".into(),
                        origin: "xll fake.xll".into(),
                        category: "Fakes".into(),
                        description: "Twice the number.".into(),
                        parameters: vec![CallableParameter::named("number", "What to double.")],
                        ..CallableDescriptor::default()
                    },
                )?;
            }
            for name in &self.vba {
                table.register(&format!("{name}.Add2"), Rc::new(Double))?;
            }
            Ok(table)
        }

        fn changed(&mut self) -> bool {
            let changed = self.generation != self.seen;
            self.seen = self.generation;
            changed
        }

        fn cell_changed(&mut self, row: u32, column: u32) {
            self.events.push((row, column));
        }

        fn calculated(&mut self) {
            self.calculations += 1;
        }
    }

    fn host() -> Host<Scripted, Fake> {
        Host::new(
            Session::new("Sheet1").unwrap(),
            Scripted::default(),
            Fake::default(),
        )
    }

    fn shown(reply: Reply) -> dna_onecalc::shown::Shown {
        match reply {
            Reply::Shown(shown) => *shown,
            other => panic!("{other:?}"),
        }
    }

    fn addins(reply: Reply) -> Vec<LoadedAddin> {
        match reply {
            Reply::Addins(list) => list,
            other => panic!("{other:?}"),
        }
    }

    /// A file on disk the host can hash, named `name`, in a directory of its own.
    fn file_named(name: &str, content: &[u8]) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "dnacalc-onecalc-host-{}-{}",
            std::process::id(),
            calc_verdict::sha256_hex(name.as_bytes())
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn formula(text: &str) -> Authored {
        Authored {
            formula: text.to_owned(),
            ..Authored::default()
        }
    }

    /// Native-only: the exe's host. Around each evaluation the host settles the RTD client
    /// (replaced topics disconnect, the client keeps what the calls declared); a replaced formula,
    /// or a new session, first lets go of the old formula's topics; the same formula again does not.
    /// A value for a topic the formula did not read asks for no new evaluation, and with no client
    /// polling asks for none.
    #[test]
    fn evaluations_settle_the_rtd_client_and_a_replaced_formula_lets_go_first() {
        let mut plain = host();
        assert!(!plain.poll_rtd());

        let rtd = Rc::new(FakeRtd::default());
        let mut host = Host::new(
            Session::new("Sheet1").unwrap(),
            Scripted::default(),
            Fake {
                rtd: Some(Rc::clone(&rtd)),
                ..Fake::default()
            },
        );
        host.handle(Request::Evaluate(formula("=1+1")));
        assert_eq!(rtd.take(), ["finish", "reconcile"]);
        host.handle(Request::Evaluate(formula("=1+1")));
        assert_eq!(rtd.take(), ["finish", "reconcile"]);
        host.handle(Request::Evaluate(formula("=2+2")));
        assert_eq!(rtd.take(), ["begin", "finish", "reconcile"]);
        host.handle(Request::New);
        assert_eq!(rtd.take(), ["begin", "finish", "reconcile"]);

        host.libs.updates.push(RtdUpdate {
            topic: TopicKey::new("Fake.Rtd", "", &["unread".to_owned()]),
            lease: RtdLease(1),
            sequence: 1,
            value: CalcValue::number(7.),
        });
        assert!(!host.poll_rtd());
        assert!(host.libs.updates.is_empty());
        assert!(rtd.take().is_empty());
    }

    /// Native-only: the exe's host. A session saved through the native dialog is a workbook the
    /// same host opens through its native open dialog, with the same formula, constants and
    /// options and the add-ins this process loaded, listed.
    #[test]
    fn a_session_saved_through_the_dialog_opens_through_the_dialog() {
        let path = file_named("Add.xll", b"MZ first");
        let mut first = host();
        let loaded = addins(first.handle(Request::LoadAddin {
            path: path.display().to_string(),
            expected_hash: None,
        }));
        assert_eq!(loaded.len(), 1);
        let mut authored = Authored::example_sum();
        authored.locale = "de-DE".into();
        authored.number_format = "0,00".into();
        assert_eq!(
            shown(first.handle(Request::Evaluate(authored.clone()))).result,
            "number 3.5"
        );
        first.files.save_to = Some("C:\\work\\session.xlsx".into());
        let saved = first.handle(Request::SaveNative);
        assert_eq!(
            saved,
            Reply::Saved {
                path: "C:\\work\\session.xlsx".into()
            }
        );
        let (_, bytes) = first.files.written.remove(0);

        let mut second = host();
        second.libs.xlls = first.libs.xlls.clone();
        second.files.open = Some(("session.xlsx".into(), bytes));
        let Reply::Opened(opened) = second.handle(Request::OpenNative) else {
            panic!("not opened");
        };
        assert_eq!(opened.name, "session.xlsx");
        assert_eq!(opened.authored, authored);
        assert_eq!(opened.shown.result, "number 3.5");
        assert_eq!(
            opened.addins,
            [AddinRef {
                kind: "xll".into(),
                path: loaded[0].path.clone(),
                hash: loaded[0].hash.clone(),
            }]
        );
        assert_eq!(opened.loaded, [loaded[0].path.clone()]);
    }

    /// A session workbook made by a host of its own, for the tests that open one.
    fn session_bytes(text: &str) -> Vec<u8> {
        let mut maker = host();
        maker.handle(Request::Evaluate(formula(text)));
        maker.files.save_to = Some("C:\\made\\made.xlsx".into());
        assert!(matches!(
            maker.handle(Request::SaveNative),
            Reply::Saved { .. }
        ));
        maker.files.written.remove(0).1
    }

    /// Native-only: Save writes to the file the session came from without asking, Save as asks, and
    /// a session with no file asks; every file opened or saved is remembered as recent.
    #[test]
    fn save_goes_to_the_known_file_and_save_as_asks() {
        let mut host = host();
        host.files.in_place = true;
        host.files.open = Some(("one.xlsx".into(), session_bytes("=1+1")));
        host.files.path = Some("C:\\work\\one.xlsx".into());
        assert!(matches!(host.handle(Request::OpenNative), Reply::Opened(_)));
        assert_eq!(host.files.recent, ["C:\\work\\one.xlsx"]);
        host.handle(Request::Evaluate(formula("=2+2")));
        // Save: in place, no dialog (a dialog here would answer Cancelled: nothing is scripted).
        assert_eq!(
            host.handle(Request::SaveNative),
            Reply::Saved {
                path: "C:\\work\\one.xlsx".into()
            }
        );
        assert_eq!(host.files.in_place_written.len(), 1);
        assert!(host.files.written.is_empty());
        // Save as asks, takes the new path, and Save then goes there.
        host.files.save_to = Some("C:\\work\\two.xlsx".into());
        assert_eq!(
            host.handle(Request::SaveAsNative),
            Reply::Saved {
                path: "C:\\work\\two.xlsx".into()
            }
        );
        assert_eq!(host.files.written.len(), 1);
        assert_eq!(
            host.handle(Request::SaveNative),
            Reply::Saved {
                path: "C:\\work\\two.xlsx".into()
            }
        );
        assert_eq!(host.files.in_place_written[1].0, "C:\\work\\two.xlsx");
        assert_eq!(
            host.handle(Request::Recent),
            Reply::Recent(host.files.recent.clone())
        );
        assert_eq!(host.files.recent[0], "C:\\work\\two.xlsx");
        // A new session has no file: Save asks.
        host.handle(Request::New);
        assert_eq!(host.handle(Request::SaveNative), Reply::Cancelled);
        // A session that saves as .xlsm does not go to an .xlsx path.
        assert!(super::same_extension("C:\\a\\b.XLSX", "b.xlsx"));
        assert!(!super::same_extension("C:\\a\\b.xlsx", "b.xlsm"));
    }

    /// Native-only: a recent file opens by its path; a path that is gone is a refusal that leaves the
    /// session as it was.
    #[test]
    fn a_recent_file_opens_by_path() {
        let mut host = host();
        host.handle(Request::Evaluate(formula("=SUM(1,2)")));
        match host.handle(Request::OpenRecent {
            path: "C:\\gone.xlsx".into(),
        }) {
            Reply::Refused { message } => assert!(message.contains("gone.xlsx"), "{message}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(host.session().formula(), "=SUM(1,2)");
        host.files.open = Some(("seven.xlsx".into(), session_bytes("=3+4")));
        let Reply::Opened(opened) = host.handle(Request::OpenRecent {
            path: "C:\\work\\seven.xlsx".into(),
        }) else {
            panic!("not opened");
        };
        assert_eq!(
            (opened.name.as_str(), opened.shown.result.as_str()),
            ("seven.xlsx", "number 7")
        );
        assert_eq!(host.files.recent, ["C:\\work\\seven.xlsx"]);
    }

    #[cfg(unix)]
    fn workbench_host() -> Host<Scripted, crate::addins::Addins> {
        let (session, set) = crate::addins::session_and_addins("Sheet1").unwrap();
        Host::new(
            session,
            Scripted::default(),
            crate::addins::Addins::new(set),
        )
    }

    /// Native-only: exercise the portable add-in loader and a file on disk.
    #[cfg(unix)]
    #[test]
    fn a_conflicting_xlam_does_not_stay_loaded_after_a_refusal() {
        let mut host = workbench_host();
        let path = file_named(
            "Collision.xlam",
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlam"),
        );
        let load = || Request::LoadAddin {
            path: path.display().to_string(),
            expected_hash: None,
        };
        assert!(matches!(
            host.handle(Request::LoadVba {
                name: "Mine".into(),
                source: "Public Function SimpleHalf(x)\nSimpleHalf = x\nEnd Function".into(),
            }),
            Reply::Functions { .. }
        ));
        assert!(matches!(host.handle(load()), Reply::Refused { .. }));
        assert!(addins(host.handle(Request::Addins)).is_empty());
        assert!(host.session().addins().is_empty());
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=SimpleHalf(4)")))).result,
            "number 4"
        );
        host.handle(Request::UnloadVba);
        assert_eq!(addins(host.handle(load())).len(), 1);
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=SimpleHalf(4)")))).result,
            "number 2"
        );
        std::fs::remove_file(path).unwrap();
    }

    /// Native-only: two native hosts with separate add-in sets and a real XLAM on disk.
    #[cfg(unix)]
    #[test]
    fn a_fresh_workbench_reopens_only_the_confirmed_xlam_recorded_in_the_xlsm() {
        use dna_onecalc::skin::Trial;
        let provider = |op| Request::SkinOperation(FormulaOperation::Provider(op));
        let workbook = |op| Request::SkinOperation(FormulaOperation::NativeWorkbook(op));
        let original =
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlam");
        let path = file_named("Listed.xlam", original);
        let expected = NativeProvider {
            path: path.display().to_string(),
            sha256: file_hash(&path).unwrap(),
        };
        let review = || provider(ProviderOperation::ReviewListedXlam(expected.clone()));
        let confirm = || provider(ProviderOperation::LoadNative);
        // Count each open as one and the install event as ten.
        let events = || Request::Evaluate(formula("=DnaOpenCount()+IF(DnaWasInstalled(),10,0)"));
        let mut writer = workbench_host();
        writer.files.addin = Some(path.clone());
        writer.handle(provider(ProviderOperation::ChooseNative));
        assert!(matches!(
            writer.handle(confirm()),
            Reply::SkinFormula(Ok(FormulaAnswer::Providers(_)))
        ));
        assert_eq!(shown(writer.handle(events())).result, "number 11");
        assert!(matches!(
            writer.handle(provider(ProviderOperation::LoadVba {
                name: "Mine".into(),
                source: "Public Function Extra() As Long\nExtra = 40\nEnd Function".into(),
            })),
            Reply::SkinFormula(Ok(FormulaAnswer::Providers(_)))
        ));
        // Saving must keep the original digest even after a replacement on disk.
        std::fs::write(&path, b"changed").unwrap();
        writer.files.save_to = Some("onecalc-session.xlsm".into());
        let trial = Trial {
            formula: "=Extra()+SimpleHalf(4)".into(),
            ..Default::default()
        };
        let save = workbook(NativeWorkbookOperation::SaveAs(Box::new(trial)));
        assert!(matches!(
            writer.handle(save),
            Reply::SkinFormula(Ok(FormulaAnswer::NativeWorkbook(
                NativeWorkbookAnswer::Saved { .. }
            )))
        ));
        let saved = writer.files.written.pop().unwrap();
        drop(writer);

        let mut reader = workbench_host();
        reader.files.origin = dna_onecalc::FileOrigin::Local;
        assert!(matches!(
            reader.handle(review()),
            Reply::SkinFormula(Err(_))
        ));
        reader.files.open = Some(saved.clone());
        let open = || workbook(NativeWorkbookOperation::Choose);
        let Reply::SkinFormula(Ok(FormulaAnswer::NativeWorkbook(NativeWorkbookAnswer::Opened {
            trial,
            can_enable_macros: true,
            ..
        }))) = reader.handle(open())
        else {
            panic!("expected an XLSM session")
        };
        let Reply::SkinFormula(Ok(FormulaAnswer::Providers(info))) =
            reader.handle(Request::SkinFormula(FormulaQuery::Providers))
        else {
            panic!("expected catalogue")
        };
        assert_eq!(info.listed_xlams, [expected.clone()]);
        assert!(info.libraries.is_empty());
        let mut changed = expected.clone();
        changed.sha256 = file_hash(&path).unwrap();
        assert!(matches!(
            reader.handle(provider(ProviderOperation::ReviewListedXlam(changed))),
            Reply::SkinFormula(Err(_))
        ));
        assert!(matches!(
            reader.handle(review()),
            Reply::SkinFormula(Ok(FormulaAnswer::ProviderCandidate(Some(entry)))) if entry == expected
        ));
        assert!(reader.libs.loaded_xlam().is_empty());
        assert!(matches!(reader.handle(confirm()),
            Reply::SkinFormula(Err(Refusal::Invalid { reason })) if reason.contains("not the file the session listed")
        ));
        std::fs::write(&path, original).unwrap();
        assert!(matches!(
            reader.handle(confirm()),
            Reply::SkinFormula(Err(_))
        ));
        reader.handle(review());
        reader.handle(workbook(NativeWorkbookOperation::New));
        assert!(matches!(
            reader.handle(confirm()),
            Reply::SkinFormula(Err(_))
        ));
        reader.files.open = Some(saved);
        reader.handle(open());
        reader.handle(review());
        let Reply::SkinFormula(Ok(FormulaAnswer::Providers(info))) = reader.handle(confirm())
        else {
            panic!("expected confirmed XLAM")
        };
        assert!(info.listed_xlams.is_empty());
        assert_eq!(info.libraries[0].sha256, expected.sha256);
        assert_eq!(shown(reader.handle(events())).result, "number 1");
        assert!(
            !reader
                .session()
                .user_function_names()
                .contains(&"EXTRA".into())
        );
        reader.handle(workbook(NativeWorkbookOperation::EnableMacros));
        let reply = reader.handle(Request::SkinFormula(FormulaQuery::Evaluate(*trial)));
        assert!(
            matches!(&reply, Reply::SkinFormula(Ok(FormulaAnswer::Evaluated(shown)))
            if matches!(&shown.value, TrialValue::Scalar(cell) if cell.formatted == "42")),
            "{reply:?}"
        );
        std::fs::remove_file(path).unwrap();
    }

    /// Native-only: the real portable add-in host behind the desktop picker and
    /// the workbench requests sent over the WebView2 bridge.
    #[cfg(unix)]
    #[test]
    fn native_workbench_saves_and_reopens_typed_vba_beside_an_addin() {
        use dna_onecalc::skin::{RawValue, TestInput, Trial};
        let mut host = workbench_host();
        let provider = |operation| Request::SkinOperation(FormulaOperation::Provider(operation));
        let workbook =
            |operation| Request::SkinOperation(FormulaOperation::NativeWorkbook(operation));
        let load = |name: &str, source: &str| {
            provider(ProviderOperation::LoadVba {
                name: name.into(),
                source: source.into(),
            })
        };
        let addin = file_named(
            "Panel.xlam",
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlam"),
        );
        host.files.addin = Some(addin);
        assert!(matches!(
            host.handle(provider(ProviderOperation::ChooseNative)),
            Reply::SkinFormula(Ok(FormulaAnswer::ProviderCandidate(Some(_))))
        ));
        let answer = host.handle(provider(ProviderOperation::LoadNative));
        assert!(
            matches!(answer, Reply::SkinFormula(Ok(FormulaAnswer::Providers(_)))),
            "{answer:?}"
        );
        for (name, body) in [
            (
                "Maths",
                "Public Function Total(ByVal x As Double) As Double\nTotal = x + 1\nEnd Function",
            ),
            (
                "Other",
                "Public Function OffsetBy() As Long\nOffsetBy = 2\nEnd Function",
            ),
            (
                "Maths",
                "Public Function Total(ByVal x As Double) As Double\nTotal = x + 3\nEnd Function",
            ),
        ] {
            let answer = host.handle(load(name, body));
            assert!(
                matches!(answer, Reply::SkinFormula(Ok(FormulaAnswer::Providers(_)))),
                "{answer:?}"
            );
        }
        assert!(matches!(
            host.handle(load("Maths", "Function (")),
            Reply::SkinFormula(Err(_))
        ));
        let duplicate = "Public Function SimpleHalf(x)\nSimpleHalf = x\nEnd Function";
        assert!(matches!(
            host.handle(load("MATHS", duplicate)),
            Reply::SkinFormula(Err(_))
        ));
        let trial = Trial {
            formula: "=Total(baseValue)+OffsetBy()+SimpleHalf(4)".into(),
            inputs: vec![TestInput {
                name: "baseValue".into(),
                constant: "35".into(),
            }],
            date_1904: true,
            ..Default::default()
        };
        let calculate = |host: &mut Host<Scripted, crate::addins::Addins>, trial: Trial| {
            let reply = host.handle(Request::SkinFormula(FormulaQuery::Evaluate(trial)));
            let Reply::SkinFormula(Ok(FormulaAnswer::Evaluated(shown))) = reply else {
                panic!("{reply:?}")
            };
            let TrialValue::Scalar(cell) = shown.value else {
                panic!("expected a scalar")
            };
            assert_eq!(
                cell.raw,
                RawValue::Number {
                    bits: 42.0_f64.to_bits()
                }
            );
        };
        calculate(&mut host, trial.clone());
        let save = || workbook(NativeWorkbookOperation::SaveAs(Box::new(trial.clone())));
        host.files.save_to = Some("onecalc-session.xlsm".into());
        let reply = host.handle(save());
        assert!(
            matches!(
                reply,
                Reply::SkinFormula(Ok(FormulaAnswer::NativeWorkbook(
                    NativeWorkbookAnswer::Saved { .. }
                )))
            ),
            "{reply:?}"
        );
        let (name, bytes) = host.files.written.pop().unwrap();
        let blob = dna_onecalc::file::read_vba_addin(bytes.clone()).unwrap();
        let vba = calc_vba::read_office_project(&blob).unwrap();
        assert_eq!(vba.modules().len(), 5);
        assert!(
            vba.modules()
                .iter()
                .any(|m| m.name == "Maths" && m.source.contains("x + 3"))
        );
        assert!(!vba.modules().iter().any(|m| m.name == "DnaSimple"));
        host.files.origin = dna_onecalc::FileOrigin::Local;
        host.files.open = Some((name.clone(), bytes.clone()));
        let reply = host.handle(workbook(NativeWorkbookOperation::Choose));
        let Reply::SkinFormula(Ok(FormulaAnswer::NativeWorkbook(NativeWorkbookAnswer::Opened {
            trial: reopened,
            can_enable_macros: true,
            ..
        }))) = reply
        else {
            panic!("{reply:?}")
        };
        assert_eq!(reopened.inputs, trial.inputs);
        assert!(reopened.date_1904);
        assert!(
            !host
                .session()
                .user_function_names()
                .contains(&"TOTAL".into())
        );
        assert!(
            host.session()
                .user_function_names()
                .contains(&"SIMPLEHALF".into())
        );
        host.files.save_to = Some(name.clone());
        host.handle(save());
        assert_eq!(
            dna_onecalc::file::read_vba_addin(host.files.written.pop().unwrap().1).unwrap(),
            blob
        );
        let reply = host.handle(workbook(NativeWorkbookOperation::EnableMacros));
        assert!(
            matches!(reply, Reply::SkinFormula(Ok(FormulaAnswer::Providers(_)))),
            "{reply:?}"
        );
        calculate(&mut host, *reopened);
        host.files.origin = dna_onecalc::FileOrigin::Zone(3);
        host.files.open = Some((name, bytes));
        assert!(matches!(
            host.handle(workbook(NativeWorkbookOperation::Choose)),
            Reply::SkinFormula(Ok(FormulaAnswer::NativeWorkbook(
                NativeWorkbookAnswer::Opened {
                    can_enable_macros: false,
                    ..
                }
            )))
        ));
        assert!(matches!(
            host.handle(workbook(NativeWorkbookOperation::EnableMacros)),
            Reply::SkinFormula(Err(_))
        ));
        host.handle(workbook(NativeWorkbookOperation::New));
        assert!(host.session().project().is_none());
        assert_eq!(host.port.save_name(), "onecalc-session.xlsx");
    }

    /// Native-only: uses the desktop request handler and a scripted native file chooser.
    #[test]
    fn skin_zero_opens_saves_and_reopens_a_scratch_workbook_with_native_files() {
        use dna_onecalc::skin::{NativeWorkbookAnswer, NativeWorkbookOperation, RawValue, ScratchSheet, Trial};

        let picked = "C:\\work\\picked.xlsx";
        let saved = "C:\\work\\saved.xlsx";
        let mut scratch = ScratchSheet {
            formula_cell: "C1".into(),
            cells: vec![String::new(); (ScratchSheet::ROWS * ScratchSheet::COLUMNS) as usize],
            ..ScratchSheet::default()
        };
        scratch.cells[0] = "2".into();
        scratch.cells[ScratchSheet::COLUMNS as usize] = "3".into();
        let trial = Trial {
            formula: "=SUM(A1:A2)".into(),
            scratch: Some(scratch),
            ..Trial::default()
        };
        let mut host = host();
        let request = |operation| Request::SkinOperation(FormulaOperation::NativeWorkbook(operation));
        let workbook = |host: &mut Host<Scripted, Fake>, operation| {
            let call = serde_json::to_string(&Call { id: 1, request: request(operation) }).unwrap();
            let Answer { id, reply } = serde_json::from_str(&host.answer(&call).unwrap()).unwrap();
            assert_eq!(id, 1);
            let Reply::SkinFormula(Ok(FormulaAnswer::NativeWorkbook(answer))) = reply else {
                panic!("unexpected native workbook reply: {reply:?}");
            };
            answer
        };

        assert_eq!(
            workbook(&mut host, NativeWorkbookOperation::Recent),
            NativeWorkbookAnswer::Recent(Some(Vec::new())),
        );
        assert_eq!(
            workbook(&mut host, NativeWorkbookOperation::Choose),
            NativeWorkbookAnswer::Cancelled,
        );
        let Reply::SkinFormula(Ok(FormulaAnswer::File(bytes))) =
            host.handle(Request::SkinFormula(FormulaQuery::ExportWorkbook(trial.clone())))
        else {
            panic!("the authored scratch can be saved as a workbook");
        };
        host.files.open = Some(("picked.xlsx".into(), bytes));
        host.files.path = Some(picked.into());
        let NativeWorkbookAnswer::Opened { name, trial: opened, recent, .. } =
            workbook(&mut host, NativeWorkbookOperation::Choose)
        else {
            panic!("the picker opens the scratch workbook");
        };
        assert_eq!(name, "picked.xlsx");
        assert_eq!(opened.scratch, trial.scratch);
        assert_eq!(opened.formula, trial.formula);
        assert_eq!(recent, [picked]);

        let changed = Trial { formula: "=SUM(A1:A2)+1".into(), ..*opened };
        assert_eq!(
            workbook(&mut host, NativeWorkbookOperation::SaveAs(Box::new(changed.clone()))),
            NativeWorkbookAnswer::Cancelled,
        );
        assert!(host.files.written.is_empty());
        host.files.save_to = Some(saved.into());
        assert_eq!(
            workbook(&mut host, NativeWorkbookOperation::SaveAs(Box::new(changed.clone()))),
            NativeWorkbookAnswer::Saved { path: saved.into(), recent: vec![saved.into(), picked.into()] },
        );
        let (path, bytes) = host.files.written.pop().expect("the native picker wrote the workbook");
        assert_eq!(path, saved);
        host.files.open = Some(("saved.xlsx".into(), bytes));
        let NativeWorkbookAnswer::Opened { trial: reopened, .. } = workbook(
            &mut host, NativeWorkbookOperation::OpenRecent { path: saved.into() },
        ) else {
            panic!("the saved workbook reopens from recent files");
        };
        assert_eq!(reopened.formula, changed.formula);
        assert_eq!(reopened.scratch, changed.scratch);
        let Reply::SkinFormula(Ok(FormulaAnswer::Evaluated(shown))) =
            host.handle(Request::SkinFormula(FormulaQuery::Evaluate(*reopened)))
        else {
            panic!("the reopened scratch workbook evaluates");
        };
        let TrialValue::Scalar(cell) = shown.value else {
            panic!("expected a scalar");
        };
        assert_eq!(cell.raw, RawValue::Number { bits: 6.0_f64.to_bits() });
    }

    /// Native-only: closing a clean session asks nothing; with unsaved changes the person's answer
    /// decides: discard closes, cancel keeps the window, save writes first and keeps the window if
    /// the save does not happen.
    #[test]
    fn closing_with_unsaved_changes_asks_first() {
        let mut host = host();
        assert!(host.close_requested());
        assert!(host.files.asked.is_empty());
        host.handle(Request::Evaluate(formula("=1+1")));
        host.handle(Request::SessionState {
            dirty: false,
            name: String::new(),
        });
        assert!(host.close_requested());
        host.handle(Request::SessionState {
            dirty: true,
            name: String::new(),
        });
        host.files.close = Some(CloseChoice::Cancel);
        assert!(!host.close_requested());
        assert_eq!(host.files.asked, ["Untitled"]);
        host.files.close = Some(CloseChoice::Discard);
        assert!(host.close_requested());
        // Save with no file: the dialog is asked; cancelling it keeps the window open.
        host.handle(Request::SessionState {
            dirty: true,
            name: "calc.xlsx".into(),
        });
        host.files.close = Some(CloseChoice::Save);
        assert!(!host.close_requested());
        assert_eq!(
            host.files.asked.last().map(String::as_str),
            Some("calc.xlsx")
        );
        host.files.save_to = Some("C:\\work\\calc.xlsx".into());
        assert!(host.close_requested());
        assert_eq!(host.files.written.len(), 1);
        // Saved: the next close asks nothing.
        let asked = host.files.asked.len();
        assert!(host.close_requested());
        assert_eq!(host.files.asked.len(), asked);
    }

    /// Native-only: a file OneCalc refuses can be opened in DNA Calc, by its path when the dialog
    /// gave one; a file the page read goes with its bytes; with no file refused, or no DNA Calc,
    /// the answer says so.
    #[test]
    fn a_refused_file_opens_in_dna_calc() {
        let mut host = host();
        match host.handle(Request::OpenInDnaCalc) {
            Reply::Refused { message } => assert!(message.contains("nothing to open"), "{message}"),
            other => panic!("{other:?}"),
        }
        host.files.open = Some(("big.xlsx".into(), b"not a workbook".to_vec()));
        host.files.path = Some("C:\\work\\big.xlsx".into());
        assert!(matches!(
            host.handle(Request::OpenNative),
            Reply::NotASession { .. }
        ));
        assert_eq!(host.handle(Request::OpenInDnaCalc), Reply::Accepted);
        assert_eq!(
            host.files.launched,
            [(
                Some(PathBuf::from("C:\\work\\big.xlsx")),
                "big.xlsx".to_owned(),
                14
            )]
        );
        // The page read this one (a drop): no path.
        host.handle(Request::Open {
            name: "drop.xlsx".into(),
            bytes: b"zip?".to_vec(),
            origin: dna_onecalc::FileOrigin::Local,
        });
        assert_eq!(host.handle(Request::OpenInDnaCalc), Reply::Accepted);
        assert_eq!(host.files.launched[1], (None, "drop.xlsx".to_owned(), 4));
        host.files.dna_calc = Some("DNA Calc is not in the folder".into());
        match host.handle(Request::OpenInDnaCalc) {
            Reply::Refused { message } => assert_eq!(message, "DNA Calc is not in the folder"),
            other => panic!("{other:?}"),
        }
        // A file that opens clears the refusal.
        host.files.open = Some(("ok.xlsx".into(), session_bytes("=5")));
        assert!(matches!(host.handle(Request::OpenNative), Reply::Opened(_)));
        match host.handle(Request::OpenInDnaCalc) {
            Reply::Refused { message } => assert!(message.contains("nothing to open"), "{message}"),
            other => panic!("{other:?}"),
        }
    }

    /// Native-only: cancelling a dialog changes nothing; a file outside the constraints is the
    /// typed refusal with the offer. A typed module promotes the session to XLSM.
    #[test]
    fn cancel_refusal_and_vba_leave_the_session_as_it_was() {
        let mut host = host();
        host.handle(Request::Evaluate(Authored::example_sum()));
        assert_eq!(host.handle(Request::OpenNative), Reply::Cancelled);
        assert_eq!(host.handle(Request::SaveNative), Reply::Cancelled);
        assert_eq!(host.handle(Request::LoadAddinNative), Reply::Cancelled);
        host.files.open = Some(("bad.xlsx".into(), b"not a workbook".to_vec()));
        match host.handle(Request::OpenNative) {
            Reply::NotASession { offer, .. } => assert_eq!(offer, "Open in DNA Calc"),
            other => panic!("{other:?}"),
        }
        assert_eq!(host.session().formula(), "=SUM(A1:A3)");
        host.handle(Request::LoadVba {
            name: "Module1".into(),
            source: "Public Function Add2(a, b)\n Add2 = a + b\nEnd Function\n".to_owned(),
        });
        host.path = Some("old.xlsx".into());
        host.files.in_place = true;
        assert_eq!(host.handle(Request::SaveNative), Reply::Cancelled);
        assert!(host.files.in_place_written.is_empty());
        host.files.save_to = Some("new.xlsm".into());
        assert_eq!(
            host.handle(Request::SaveNative),
            Reply::Saved {
                path: "new.xlsm".into()
            }
        );
        let saved = &host.files.written[0].1;
        assert!(saved_module_source(saved, "Module1").contains("Add2 = a + b"));
        assert_eq!(
            dna_onecalc::file::open(saved).unwrap().0.formula(),
            "=SUM(A1:A3)"
        );
        assert_eq!(
            host.handle(Request::SaveNative),
            Reply::Saved {
                path: "new.xlsm".into()
            }
        );
        assert_eq!(host.files.in_place_written.len(), 1);
    }

    /// Native-only: the wire text a page posts is answered with the same id, in JSON.
    #[test]
    fn a_posted_call_is_answered_with_its_id() {
        let mut host = host();
        let call = Call {
            id: 41,
            request: Request::Evaluate(Authored::example_sum()),
        };
        let text = serde_json::to_string(&call).unwrap();
        let answer: Answer = serde_json::from_str(&host.answer(&text).unwrap()).unwrap();
        assert_eq!(answer.id, 41);
        assert!(matches!(answer.reply, Reply::Shown(_)));
        assert!(host.answer("not json").is_none());
    }

    /// Native-only: the Windows file picker and add-in loader are exercised through their scripted seams.
    #[test]
    fn skin_provider_requires_confirmation_and_loads_the_chosen_xlam_as_an_install() {
        let path = file_named(
            "TrustCard.xlam",
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlam"),
        );
        let mut host = host();
        let provider = |operation| Request::SkinOperation(FormulaOperation::Provider(operation));
        assert!(matches!(
            host.handle(provider(ProviderOperation::LoadNative)),
            Reply::SkinFormula(Err(Refusal::Invalid { .. }))
        ));
        host.files.addin = Some(path.clone());
        let Reply::SkinFormula(Ok(FormulaAnswer::ProviderCandidate(Some(chosen)))) =
            host.handle(provider(ProviderOperation::ChooseNative))
        else {
            panic!("expected candidate")
        };
        assert_eq!(chosen.sha256, file_hash(&path).unwrap());
        assert!(host.libs.xlams.is_empty());
        host.handle(provider(ProviderOperation::CancelNative));
        assert!(matches!(
            host.handle(provider(ProviderOperation::LoadNative)),
            Reply::SkinFormula(Err(Refusal::Invalid { .. }))
        ));
        host.files.addin = Some(path.clone());
        host.handle(provider(ProviderOperation::ChooseNative));
        let Reply::SkinFormula(Ok(FormulaAnswer::Providers(loaded))) =
            host.handle(provider(ProviderOperation::LoadNative))
        else {
            panic!("expected provider")
        };
        assert_eq!(loaded.libraries[0].sha256, chosen.sha256);
        assert_eq!(host.libs.xlams, [(path.clone(), 5, true)]);
        std::fs::remove_file(path).unwrap();
    }

    /// Native-only: an add-in loads from the dialog or by path, its functions and what it
    /// documented reach the page's next answer, a session saved lists it, and unloading removes the
    /// functions and the listing.
    #[test]
    fn an_add_in_loads_calculates_is_listed_and_unloads() {
        let path = file_named("Fake.xll", b"MZ fake");
        let mut host = host();
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=Double(21)")))).result,
            "error #NAME?"
        );
        host.files.addin = Some(path.clone());
        let loaded = addins(host.handle(Request::LoadAddinNative));
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].kind, "xll");
        assert_eq!(loaded[0].functions, ["Double"]);
        assert!(loaded[0].hash.starts_with("sha256:") && loaded[0].hash.len() == 71);
        let answer = shown(host.handle(Request::Evaluate(formula("=Double(21)"))));
        assert_eq!(answer.result, "number 42");
        let Reply::FunctionDocs(docs) = host.handle(Request::FunctionDocs) else {
            panic!("no function docs");
        };
        assert_eq!(docs.version, answer.functions_version);
        assert_eq!(docs.names, ["DOUBLE"]);
        assert_eq!(docs.docs.len(), 1);
        assert_eq!(docs.docs[0].signature(), "Double(number)");
        // The add-ins were told of the formula's cell and that a calculation finished, once per
        // evaluation, and of a grid cell only when its entry changed.
        let (events, calculations) = (host.libs.events.len(), host.libs.calculations);
        assert_eq!((events, calculations), (2, 2));
        let mut with_input = formula("=Double(A1)");
        with_input.grid[0] = "5".into();
        host.handle(Request::Evaluate(with_input.clone()));
        assert_eq!(&host.libs.events[events..], [(1, 1), (1, 8)]);
        host.handle(Request::Evaluate(with_input));
        assert_eq!(&host.libs.events[events + 2..], [(1, 8)]);
        // The loaded add-in is listed by a saved session, with the hash of the file.
        assert_eq!(addins(host.handle(Request::Addins)), loaded);
        host.handle(Request::Save);
        let listed = host.session().addins().to_vec();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].hash, loaded[0].hash);
        // Loading it again is refused; so is a file that is not an .xll or an .xlam.
        match host.handle(Request::LoadAddin {
            path: loaded[0].path.clone(),
            expected_hash: None,
        }) {
            Reply::Refused { message } => assert!(message.contains("already loaded"), "{message}"),
            other => panic!("{other:?}"),
        }
        match host.handle(Request::LoadAddin {
            path: "C:\\libs\\Add.dll".into(),
            expected_hash: None,
        }) {
            Reply::Refused { message } => {
                assert!(message.contains("not an .xll or .xlam add-in"), "{message}")
            }
            other => panic!("{other:?}"),
        }
        // Unloading removes the function and the listing.
        assert!(
            addins(host.handle(Request::UnloadAddin {
                path: loaded[0].path.clone()
            }))
            .is_empty()
        );
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=Double(21)")))).result,
            "error #NAME?"
        );
        assert!(host.session().addins().is_empty());
        assert!(matches!(
            host.handle(Request::UnloadAddin {
                path: loaded[0].path.clone()
            }),
            Reply::Refused { .. }
        ));
    }

    /// Native-only: a load that fails leaves nothing loaded and says why; a listed add-in whose
    /// file changed is not loaded by the offer, only by choosing the file.
    #[test]
    fn a_failed_load_and_a_changed_file_load_nothing() {
        let broken = file_named("broken.xll", b"MZ broken");
        let mut host = host();
        match host.handle(Request::LoadAddin {
            path: broken.display().to_string(),
            expected_hash: None,
        }) {
            Reply::Refused { message } => assert!(message.contains("rollback"), "{message}"),
            other => panic!("{other:?}"),
        }
        assert!(addins(host.handle(Request::Addins)).is_empty());
        let path = file_named("Changed.xll", b"MZ original");
        let listed = format!("sha256:{}", calc_verdict::sha256_hex(b"MZ original"));
        std::fs::write(&path, b"MZ replaced").unwrap();
        match host.handle(Request::LoadAddin {
            path: path.display().to_string(),
            expected_hash: Some(listed.clone()),
        }) {
            Reply::Refused { message } => {
                assert!(
                    message.contains("not the file the session listed"),
                    "{message}"
                )
            }
            other => panic!("{other:?}"),
        }
        assert!(addins(host.handle(Request::Addins)).is_empty());
        std::fs::write(&path, b"MZ original").unwrap();
        assert_eq!(
            addins(host.handle(Request::LoadAddin {
                path: path.display().to_string(),
                expected_hash: Some(listed),
            }))
            .len(),
            1
        );
    }

    /// Native-only: a VBA module loads beside the add-ins instead of replacing their functions,
    /// opening a file drops the module and keeps the add-ins, and functions an add-in registers
    /// after its open routine returned appear at the next request.
    #[test]
    fn vba_modules_and_late_registrations_share_the_one_table() {
        let path = file_named("Late.xll", b"MZ late");
        let mut host = host();
        host.handle(Request::LoadAddin {
            path: path.display().to_string(),
            expected_hash: None,
        });
        match host.handle(Request::LoadVba {
            name: "Module1".into(),
            source: "Public Function Add2(a, b)\n Add2 = a + b\nEnd Function\n".into(),
        }) {
            Reply::Functions { names } => assert_eq!(names, ["MODULE1.ADD2"]),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=Double(4)")))).result,
            "number 8"
        );
        assert!(host.session().has_vba_module());
        assert!(matches!(
            host.handle(Request::LoadVba {
                name: "Broken".into(),
                source: "Function (".into()
            }),
            Reply::Refused { .. }
        ));
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=Double(4)")))).result,
            "number 8"
        );
        // Opening a new session ends the module, not the add-in.
        let Reply::Opened(opened) = host.handle(Request::New) else {
            panic!("not opened")
        };
        let Reply::FunctionDocs(docs) = host.handle(Request::FunctionDocs) else {
            panic!("no function docs");
        };
        assert_eq!(
            (docs.names, docs.version),
            (vec!["DOUBLE".to_owned()], opened.shown.functions_version)
        );
        assert!(!host.session().has_vba_module() && host.libs.vba.is_empty());
        // A registration after the open routine: the next request publishes it.
        host.libs.xlls.clear();
        host.libs.generation += 1;
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=Double(4)")))).result,
            "error #NAME?"
        );
    }

    /// Native-only: a VBA add-in (.xlam) loads by path: CalcVBA reads the project calc-doc found
    /// in the file, the person's load installs it, a load from the session's list only opens it,
    /// and unloading removes it.
    #[test]
    fn a_vba_add_in_loads_installs_is_listed_and_unloads() {
        let path = file_named(
            "DnaExamples.xlam",
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlam"),
        );
        let mut host = host();
        let loaded = addins(host.handle(Request::LoadAddin {
            path: path.display().to_string(),
            expected_hash: None,
        }));
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].kind, "xlam");
        assert_eq!(loaded[0].functions, ["DnaAdd"]);
        // ThisWorkbook, Sheet1, DnaExamples, DnaSimple and DnaCounter.
        assert_eq!(loaded[0].notes, ["5 module(s)"]);
        assert_eq!(host.libs.xlams, [(path.clone(), 5, true)]);
        assert_eq!(host.session().addins().len(), 1);
        assert_eq!(host.session().addins()[0].kind, "xlam");
        // Loading it twice is refused.
        assert!(matches!(
            host.handle(Request::LoadAddin {
                path: path.display().to_string(),
                expected_hash: None
            }),
            Reply::Refused { .. }
        ));
        // Unloaded, then loaded from the session's list (a reopen): opened, not installed.
        let hash = loaded[0].hash.clone();
        assert!(
            addins(host.handle(Request::UnloadAddin {
                path: path.display().to_string()
            }))
            .is_empty()
        );
        assert!(host.libs.xlams.is_empty());
        host.handle(Request::LoadAddin {
            path: path.display().to_string(),
            expected_hash: Some(hash),
        });
        assert_eq!(host.libs.xlams, [(path.clone(), 5, false)]);
        // A file without a VBA project is refused, naming it.
        let empty = file_named("Empty.xlam", b"not a workbook");
        assert!(
            matches!(host.handle(Request::LoadAddin { path: empty.display().to_string(), expected_hash: None }), Reply::Refused { message } if message.contains("Empty.xlam"))
        );
    }

    /// Native-only: an .xlsm session opened through the dialog compiles its project; a module the
    /// VBA panel loads goes into that project (not beside the add-ins), and Save writes the changed
    /// project as an .xlsm under the file's name.
    #[test]
    fn an_xlsm_session_keeps_panel_modules_in_its_project_and_saves_it() {
        let xlsm =
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlsm");
        let mut host = host();
        host.files.open = Some(("DnaExamples.xlsm".into(), xlsm.to_vec()));
        host.files.origin = dna_onecalc::FileOrigin::Local;
        let Reply::Opened(opened) = host.handle(Request::OpenNative) else {
            panic!("opened")
        };
        // Excel's default: the file opens with macros disabled; nothing is compiled.
        let view = opened.project.expect("the file's project");
        assert!(view.functions.is_empty(), "{view:?}");
        assert_eq!(view.macros, dna_onecalc::port::MacrosView::Disabled);
        let refused = host.handle(Request::LoadVba {
            name: "Module1".into(),
            source: "Public Function X()\r\nEnd Function\r\n".into(),
        });
        assert!(matches!(refused, Reply::Refused { .. }), "{refused:?}");
        let Reply::Opened(enabled) = host.handle(Request::EnableMacros) else {
            panic!("enabled")
        };
        assert!(enabled.project.is_some_and(|p| !p.functions.is_empty()
            && p.notes.is_empty()
            && p.macros == dna_onecalc::port::MacrosView::Enabled));
        let reply = host.handle(Request::LoadVba {
            name: "Module1".into(),
            source: "Public Function DnaTwice(ByVal x As Double) As Double\r\n    DnaTwice = 2 * x\r\nEnd Function\r\n".into(),
        });
        assert!(
            matches!(&reply, Reply::Functions { names } if names.iter().any(|n| n == "DNATWICE")),
            "{reply:?}"
        );
        assert!(
            host.libs.vba.is_empty(),
            "the module went into the project, not beside the add-ins"
        );
        assert_eq!(
            shown(host.handle(Request::Evaluate(formula("=DnaTwice(21)")))).result,
            "number 42"
        );
        let Reply::File { name, bytes } = host.handle(Request::Save) else {
            panic!("saved")
        };
        assert_eq!(name, "DnaExamples.xlsm");
        let file = saved_module_source(&bytes, "Module1");
        assert!(file.contains("DnaTwice = 2 * x"));
    }

    /// Native-only: the desktop save route passes Excel's SaveAsUI argument before any file write.
    #[test]
    fn workbook_before_save_distinguishes_in_place_save_from_save_as() {
        let bytes =
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlsm");
        let mut host = host();
        let path = "C:\\work\\DnaExamples.xlsm";
        host.files.open = Some(("DnaExamples.xlsm".into(), bytes.to_vec()));
        host.files.path = Some(path.into());
        host.files.origin = dna_onecalc::FileOrigin::Local;
        host.files.in_place = true;
        assert!(matches!(host.handle(Request::OpenNative), Reply::Opened(_)));
        assert!(matches!(host.handle(Request::EnableMacros), Reply::Opened(_)));
        let install = |host: &mut Host<Scripted, Fake>, statement: &str| {
            let installed = host.handle(Request::LoadVba {
                name: "ThisWorkbook".into(),
                source: format!(
                    "Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\r\n    {statement}\r\nEnd Sub\r\n"
                ),
            });
            assert!(matches!(installed, Reply::Functions { .. }), "{installed:?}");
        };
        install(&mut host, "Cancel = SaveAsUI");

        assert_eq!(
            host.handle(Request::SaveNative),
            Reply::Saved { path: path.into() }
        );
        let saved = &host.files.in_place_written[0].1;
        assert!(saved_module_source(saved, "ThisWorkbook").contains("Cancel = SaveAsUI"));
        let saved_hash = calc_verdict::sha256_hex(saved);

        let cancelled = host.handle(Request::SaveAsNative);
        assert!(
            matches!(&cancelled, Reply::Refused { message } if message.contains("set Cancel")),
            "{cancelled:?}"
        );

        install(&mut host, "Err.Raise 5, , \"Authored BeforeSave error\"");
        let failed = host.handle(Request::SaveNative);
        assert!(
            matches!(&failed, Reply::Refused { message }
                if message.contains("(5:") && message.contains("Authored BeforeSave error")),
            "{failed:?}"
        );
        assert!(host.files.written.is_empty());
        assert_eq!(host.files.in_place_written.len(), 1);
        assert_eq!(
            calc_verdict::sha256_hex(&host.files.in_place_written[0].1),
            saved_hash
        );
        assert_eq!(host.files.errors.len(), 1);
        host.files.continue_save = true;
        assert_eq!(
            host.handle(Request::SaveNative),
            Reply::Saved { path: path.into() }
        );
        assert_eq!(host.files.errors.len(), 2);
        assert!(host.files.errors[1].contains("Authored BeforeSave error"));
        assert_eq!(host.files.in_place_written.len(), 2);
        install(&mut host, "Cancel = True\r\n    Err.Raise 5");
        assert!(
            matches!(host.handle(Request::SaveNative), Reply::Refused { message } if message.contains("set Cancel"))
        );
        assert_eq!(host.files.errors.len(), 3);
        assert_eq!(host.files.in_place_written.len(), 2);
    }

    /// Native-only: native opens and page byte opens use their actual origin evidence.
    #[test]
    fn network_unverified_and_page_supplied_files_require_unblock() {
        let bytes =
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlsm");
        for origin in [
            dna_onecalc::FileOrigin::Network,
            dna_onecalc::FileOrigin::Unknown,
        ] {
            let mut host = host();
            host.files.open = Some(("test.xlsm".into(), bytes.to_vec()));
            host.files.origin = origin;
            let Reply::Opened(opened) = host.handle(Request::OpenNative) else {
                panic!("opened")
            };
            assert_eq!(
                opened.project.unwrap().macros,
                dna_onecalc::port::MacrosView::Blocked
            );
            assert!(matches!(
                host.handle(Request::EnableMacros),
                Reply::Refused { .. }
            ));
        }
        let mut host = host();
        let Reply::Opened(opened) = host.handle(Request::Open {
            name: "page.xlsm".into(),
            bytes: bytes.to_vec(),
            origin: dna_onecalc::FileOrigin::Local,
        }) else {
            panic!("opened")
        };
        assert_eq!(
            opened.project.unwrap().macros,
            dna_onecalc::port::MacrosView::Blocked
        );
        assert!(matches!(
            host.handle(Request::EnableMacros),
            Reply::Refused { .. }
        ));
    }

    /// Native-only: a file with the Mark of the Web (zone 3 or 4) never runs its VBA project and
    /// the person cannot enable it; zone 2 or no mark opens disabled and can be enabled.
    #[test]
    fn a_file_with_the_mark_of_the_web_never_runs_its_project() {
        let xlsm =
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlsm");
        for (zone, blocked) in [
            (Some(3), true),
            (Some(4), true),
            (Some(2), false),
            (None, false),
        ] {
            let mut host = host();
            host.files.open = Some(("DnaExamples.xlsm".into(), xlsm.to_vec()));
            host.files.origin = zone
                .map(dna_onecalc::FileOrigin::Zone)
                .unwrap_or(dna_onecalc::FileOrigin::Local);
            let Reply::Opened(opened) = host.handle(Request::OpenNative) else {
                panic!("opened")
            };
            let view = opened.project.expect("the file's project");
            assert!(
                view.functions.is_empty() && !view.notes.is_empty(),
                "{view:?}"
            );
            let reply = host.handle(Request::EnableMacros);
            if blocked {
                assert_eq!(view.macros, dna_onecalc::port::MacrosView::Blocked);
                assert!(view.notes.join(" ").contains("Mark of the Web"), "{view:?}");
                assert!(
                    matches!(reply, Reply::Refused { .. }),
                    "{zone:?}: {reply:?}"
                );
                // The project is still the file's: a save writes it back.
                assert!(matches!(host.handle(Request::Save), Reply::File { .. }));
            } else {
                assert_eq!(view.macros, dna_onecalc::port::MacrosView::Disabled);
                assert!(matches!(reply, Reply::Opened(_)), "{zone:?}: {reply:?}");
            }
        }
    }

    /// Native-only: writes real files with `Zone.Identifier` streams (a sidecar file of that name
    /// off Windows). The origin comes from the same `origin::open_file` the Open dialog's pick is
    /// read with, not from a scripted value (RUN-ON-WINDOWS W3, made portable, dc-2nn1).
    #[test]
    fn a_file_read_from_disk_carries_its_real_origin_to_the_blocked_bar() {
        use dna_onecalc::port::MacrosView;
        struct Disk(PathBuf, Option<calc_platform_desktop::origin::OpenedFile>);
        impl Files for Disk {
            fn choose_open(&mut self) -> Result<Option<(String, Vec<u8>)>, String> {
                let opened = calc_platform_desktop::origin::open_file(&self.0)
                    .map_err(|e| e.to_string())?;
                let picked = (opened.name.clone(), opened.bytes.clone());
                self.1 = Some(opened);
                Ok(Some(picked))
            }
            fn opened_origin(&self) -> dna_onecalc::FileOrigin {
                self.1.as_ref().map_or(dna_onecalc::FileOrigin::Unknown, |o| o.origin)
            }
            fn opened_path(&self) -> Option<PathBuf> {
                self.1.as_ref().map(|o| o.path.clone())
            }
            fn choose_save(&mut self, _: &str, _: &[u8]) -> Result<Option<String>, String> {
                Ok(None)
            }
            fn choose_addin(&mut self) -> Result<Option<PathBuf>, String> {
                Ok(None)
            }
            fn read_recent(&mut self, _: &Path) -> Result<(String, Vec<u8>), String> {
                Err("not used".into())
            }
        }
        let xlsm =
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlsm");
        let dir = std::env::temp_dir().join(format!("onecalc-disk-origin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The bar says in plain words where the file came from; the project's note names the zone.
        const MARKED: &str = "Windows marks this file as coming from the internet or another computer";
        const UNVERIFIED: &str = "could not be verified";
        for (stream, blocked, reason, note) in [
            (Some("[ZoneTransfer]\r\nZoneId=3\r\n"), true, MARKED, "Mark of the Web (zone 3"),
            (Some("[ZoneTransfer]\r\nZoneId=4\r\n"), true, MARKED, "Mark of the Web (zone 4"),
            (Some("[ZoneTransfer]\r\nZoneId=2\r\n"), false, "", ""),
            (Some("[ZoneTransfer]\r\nZoneId=junk\r\n"), true, UNVERIFIED, UNVERIFIED),
            (None, false, "", ""),
        ] {
            let path = dir.join(format!("{}.xlsm", blocked as u8 + stream.map_or(0, |s| s.len() as u8)));
            std::fs::write(&path, xlsm).unwrap();
            if let Some(text) = stream {
                let mut name = path.as_os_str().to_owned();
                name.push(":Zone.Identifier");
                std::fs::write(PathBuf::from(name), text).unwrap();
            }
            let mut host = Host::new(
                Session::new("Sheet1").unwrap(),
                Disk(path, None),
                Fake::default(),
            );
            let Reply::Opened(opened) = host.handle(Request::OpenNative) else {
                panic!("opened")
            };
            let view = opened.project.expect("the file's project");
            if blocked {
                assert_eq!(view.macros, MacrosView::Blocked, "{stream:?}");
                assert!(view.block_reason.contains(reason), "{stream:?}: {view:?}");
                assert!(view.notes.iter().any(|n| n.contains(note)), "{stream:?}: {view:?}");
                assert!(matches!(host.handle(Request::EnableMacros), Reply::Refused { .. }));
            } else {
                assert_eq!(view.macros, MacrosView::Disabled, "{stream:?}");
                assert!(view.block_reason.is_empty(), "{view:?}");
                assert!(matches!(host.handle(Request::EnableMacros), Reply::Opened(_)));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Native-only: the macro security level through the host (dc-15dk). A marked file is blocked
    /// for Enable macros and runs through Unblock and enable, with a notice; the person's level is
    /// handed to the host's store, a level the flag or the variable pins is not; Unguarded runs a
    /// marked file as it opens, and so does Guarded, under CalcVBA's capability policy.
    #[test]
    fn the_macro_security_level_is_stored_and_unblocking_runs_a_marked_file() {
        use dna_onecalc::port::MacrosView;
        use dna_onecalc::MacroPolicy;
        let xlsm =
            include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlsm");
        let mut host = host();
        let open = |host: &mut Host<Scripted, Fake>| {
            host.files.open = Some(("DnaExamples.xlsm".into(), xlsm.to_vec()));
            host.files.origin = dna_onecalc::FileOrigin::Zone(3);
            let Reply::Opened(opened) = host.handle(Request::OpenNative) else {
                panic!("opened")
            };
            opened
        };
        let marked = open(&mut host);
        assert_eq!(marked.macro_policy.level(), MacroSecurity::Off);
        assert_eq!(marked.project.unwrap().macros, MacrosView::Blocked);
        assert!(matches!(
            host.handle(Request::EnableMacros),
            Reply::Refused { .. }
        ));
        let Reply::Opened(unblocked) = host.handle(Request::UnblockMacros) else {
            panic!("unblocked")
        };
        let view = unblocked.project.unwrap();
        assert_eq!(view.macros, MacrosView::Enabled);
        assert!(view.notice.contains("you unblocked it"), "{view:?}");

        assert!(host.files.stored.is_empty());
        host.handle(Request::SetMacroSecurity {
            level: MacroSecurity::Unguarded,
        });
        let running = open(&mut host).project.unwrap();
        assert_eq!(running.macros, MacrosView::Enabled);
        assert!(running.notice.contains("macro security"), "{running:?}");
        host.handle(Request::SetMacroSecurity {
            level: MacroSecurity::Guarded,
        });
        assert_eq!(
            host.files.stored,
            [MacroSecurity::Unguarded, MacroSecurity::Guarded]
        );
        let guarded = open(&mut host).project.unwrap();
        assert_eq!(guarded.macros, MacrosView::Enabled);

        host.session_mut().set_macro_policy(MacroPolicy::resolve(
            MacroSecurity::Off,
            true,
            None,
            None,
        ));
        assert!(matches!(
            host.handle(Request::SetMacroSecurity {
                level: MacroSecurity::Off
            }),
            Reply::Refused { .. }
        ));
        assert_eq!(host.files.stored.len(), 2, "a pinned level is never stored");
        let pinned = open(&mut host).project.unwrap();
        assert_eq!(pinned.macros, MacrosView::Enabled);
    }

    /// Native-only: VBA that the person loads runs at least Guarded and never above their level; a level pinned for the
    /// run holds for it and for the programs that .xll add-ins are.
    #[test]
    fn a_pinned_level_holds_for_the_add_ins_the_person_loads() {
        use dna_onecalc::MacroPolicy;
        let xlam = file_named("Levels.xlam", include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlam"));
        let xll = file_named("Levels.xll", b"native");
        let load = |level: MacroSecurity, pinned: bool, path: &Path| {
            let mut host = host();
            let option = pinned.then_some(level);
            host.session_mut().set_macro_policy(MacroPolicy::resolve(level, false, None, option));
            let reply = host.handle(Request::LoadAddin { path: path.display().to_string(), expected_hash: None });
            (matches!(reply, Reply::Addins(_)), host.libs.levels.clone())
        };
        use MacroSecurity::{Guarded, Off, Unguarded};
        assert_eq!(load(Off, false, &xlam), (true, vec![Guarded]));
        assert_eq!(load(Unguarded, false, &xlam), (true, vec![Unguarded]));
        assert_eq!(load(Off, true, &xlam), (false, vec![]));
        assert_eq!(load(Guarded, true, &xlam), (true, vec![Guarded]));
        for (level, pinned, loads) in [(Off, false, true), (Off, true, false), (Guarded, true, false), (Unguarded, true, true)] {
            assert_eq!(load(level, pinned, &xll).0, loads, "{level:?} {pinned}");
        }
        let _ = (std::fs::remove_file(xlam), std::fs::remove_file(xll));
    }

    /// The code of the named module, read the way the session reads it.
    fn saved_module_source(bytes: &[u8], name: &str) -> String {
        let (session, vba) = dna_onecalc::file::open(bytes).unwrap();
        drop(session);
        let project = calc_vba::read_office_project(&vba.unwrap().project).unwrap();
        project
            .modules()
            .iter()
            .find(|m| m.name == name)
            .unwrap()
            .source
            .clone()
    }
}
