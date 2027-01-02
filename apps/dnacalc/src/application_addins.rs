//! Application add-ins and their registry on the workbook's owner thread.

use crate::office_addins::OfficeAddins;
use calc_addin_host::{CallableTable, Document};
use calc_host::c_api_macros::MacroWorkbook;
use calc_macro_security::MacroSecurity;
use calc_host_vba::{VbaAddinFile, VbaAddins};
use std::path::Path;

/// One loaded VBA add-in, as `dnacalc cells` reports it.
#[derive(serde::Serialize)]
pub(crate) struct LoadedAddin {
    /// `VBA`.
    pub(crate) kind: String,
    /// The path it was loaded from.
    pub(crate) path: String,
    /// The worksheet functions it registered, in registration order.
    pub(crate) functions: Vec<String>,
    /// What its load reported: workbook events that failed or are not delivered.
    pub(crate) notes: Vec<String>,
}

/// What [`ApplicationAddins::poll`] took.
#[derive(Default)]
pub(crate) struct Polled {
    pub(crate) returns: Vec<calc_addin_host::AsyncReturn>,
    pub(crate) rtd: Vec<calc_addin_host::RtdInput>,
}

impl Polled {
    pub(crate) fn is_empty(&self) -> bool {
        self.returns.is_empty() && self.rtd.is_empty()
    }
}

pub(crate) struct ApplicationAddins {
    pub(crate) office: OfficeAddins,
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    native: Option<calc_addin_host::AddinHost>,
    /// The native add-ins' RTD client (Excel-DNA's ExcelAsyncUtil.Observe/Run, ExcelRtdServer,
    /// xlfRtd), started with the first native add-in.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    rtd: Option<std::rc::Rc<calc_addin_host::RtdClient>>,
    /// The hidden window that native add-ins find as Excel's and get their messages through. It goes after them.
    #[cfg(windows)]
    shell: Option<calc_platform_desktop::Shell>,
    #[cfg(windows)]
    objects: std::cell::RefCell<Option<crate::addin_objects::Bound>>,
    functions: std::cell::RefCell<CallableTable>,
    /// What the native add-ins had registered when `functions` was made, as numbers and uses.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    registered: std::cell::RefCell<Option<Vec<(u64, u32)>>>,
    level: MacroSecurity,
    windows_compatibility: bool,
    /// What Windows compatibility could not give an add-in, by its file.
    notes: Vec<(String, String)>,
}

/// `path` as add-ins expect their own: without the `\\?\` that `canonicalize` puts before it.
#[cfg(windows)]
fn plain(path: &Path) -> std::path::PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => rest.into(),
        _ => path.to_owned(),
    }
}

fn native_path(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    name.ends_with(".xll") || name.ends_with(".dll") || name.ends_with(".so") || name.contains(".so.")
}

pub(crate) fn vba_path(path: &str) -> bool {
    calc_host_vba::is_vba_addin(path)
}

fn admit_vba(level: MacroSecurity) -> Result<calc_macro_security::VbaPolicy, String> {
    level.vba_policy().ok_or_else(|| "macro security is Off; a VBA add-in needs --macro-level guarded or unguarded".into())
}

/// Load the `--addin` VBA add-in at `path`. The person named it, so its file's origin does not hold it.
pub(crate) fn load_vba(
    vba: &mut VbaAddins,
    path: &str,
    placement: &calc_host_vba::Placement,
    level: MacroSecurity,
    base: &CallableTable,
    steps: u64,
) -> Result<(), String> {
    let policy = admit_vba(level)?;
    let failed = |why: String| format!("{path}: {why}");
    let canonical = std::fs::canonicalize(path).map_err(|why| failed(why.to_string()))?;
    let file = VbaAddinFile {
        key: &canonical.to_string_lossy(),
        name: &crate::session::file_name(path),
        full_name: &placement
            .context()
            .files()
            .and_then(|files| files.name_of(&canonical))
            .unwrap_or_else(|| calc_host_vba::excel_path(&canonical)),
        bytes: std::fs::read(&canonical).map_err(|why| failed(why.to_string()))?,
        function_info: calc_addin_host::function_info_beside(path),
    };
    let by = format!("add-in load at {}", level.key());
    let grant = calc_host_vba::ProjectGrant::trust_all(&by, policy);
    vba.load(file, placement, &grant, base, false, steps).map(drop).map_err(failed)
}

pub(crate) fn list_vba(vba: &VbaAddins) -> Vec<LoadedAddin> {
    vba.iter()
        .map(|entry| LoadedAddin {
            path: entry.key().into(),
            kind: "VBA".into(),
            functions: entry.functions(),
            notes: entry.notes().to_vec(),
        })
        .collect()
}

fn admit_native(level: MacroSecurity) -> Result<(), String> {
    if level != MacroSecurity::Unguarded {
        return Err(format!(
            "macro security is {}; a native add-in runs with all your rights, so it needs --macro-level unguarded",
            level.label()
        ));
    }
    if !cfg!(any(target_os = "linux", target_os = "macos", windows)) {
        return Err("native add-ins in dnacalc require Linux, a Mac or Windows".into());
    }
    Ok(())
}

impl ApplicationAddins {
    pub(crate) fn admit(paths: &[String], level: MacroSecurity) -> Result<(), String> {
        if paths.iter().any(|path| native_path(path)) {
            admit_native(level)?;
        }
        if paths.iter().any(|path| vba_path(path)) {
            admit_vba(level)?;
        }
        if paths.iter().any(|path| !native_path(path) && !vba_path(path)) {
            calc_addin_host::JsBackend::QuickJs.admit(level)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn load(paths: &[String], level: MacroSecurity, document: &Document<'_>) -> Result<Self, String> {
        Self::load_with(paths, level, false, document)
    }

    /// Load the `--addin` files, those made for Windows too with `windows_compatibility`.
    pub(crate) fn load_with(
        paths: &[String],
        level: MacroSecurity,
        windows_compatibility: bool,
        document: &Document<'_>,
    ) -> Result<Self, String> {
        Self::admit(paths, level)?;
        let (native, office): (Vec<_>, Vec<_>) = paths.iter().filter(|path| !vba_path(path))
            .cloned().partition(|path| native_path(path));
        let office = OfficeAddins::load(&office, level)?;
        let functions = office.functions().clone();
        let mut addins = Self {
            office,
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            native: None,
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            rtd: None,
            #[cfg(windows)]
            shell: None,
            #[cfg(windows)]
            objects: Default::default(),
            functions: std::cell::RefCell::new(functions),
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            registered: Default::default(),
            level,
            windows_compatibility,
            notes: Vec::new(),
        };
        for path in native {
            addins.load_native(Path::new(&path), document)?;
        }
        Ok(addins)
    }

    pub(crate) fn functions(&self) -> CallableTable {
        self.functions.borrow().clone()
    }

    /// Take up what the native add-ins have registered since the last time. Whether there was something.
    pub(crate) fn registered_again(&self) -> Result<bool, String> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            let now: Vec<_> = host.registrations().into_iter().map(|own| (own.id, own.use_count)).collect();
            if self.registered.borrow().as_ref() == Some(&now) {
                return Ok(false);
            }
            let mut functions = self.office.functions().clone();
            functions.add_from(&host.callables_for_policy(self.level)?)?;
            self.functions.replace(functions);
            self.registered.replace(Some(now));
            return Ok(true);
        }
        Ok(false)
    }

    /// Let the native add-ins' opening and closing code reach the commands (`xlc...`) that need no workbook.
    pub(crate) fn serve_opening(&self, runtime: &std::rc::Rc<calc_host::automation::HostRuntime>) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            let of_functions = runtime.clone();
            let runtime = std::rc::Rc::downgrade(runtime);
            host.native().set_opening_handler(std::rc::Rc::new(move |command, operands| match runtime.upgrade() {
                Some(runtime) => calc_host::c_api_macros::opening_xlc(&runtime, command, operands),
                // xlretFailed
                None => Err((32, "no workbook is open".into())),
            }));
            of_functions.set_addin_calls(host.calls());
            host.serve_function_objects(|lend| {
                let functions = calc_skin_host::AddinFunctions::follow(&of_functions, lend);
                std::rc::Rc::new(move |operands| functions.call(operands))
            });
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        let _ = runtime;
    }

    /// Let the VBA of `runtime`'s workbooks call the add-ins' libraries with a `Declare`: they get Excel's objects from it.
    pub(crate) fn serve_macros(&self, macros: &calc_skin_host::AddinMacros, runtime: &std::rc::Rc<calc_host::automation::HostRuntime>) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(host) = &self.native {
            host.native().set_running_vba(calc_addin_host::RunningVba {
                formula: std::rc::Rc::new(|call| calc_host_vba::lend_formula(call)),
                workbook: macros.vba_workbook(runtime),
            });
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = (macros, runtime);
    }

    /// What in the add-ins will not work, by file.
    pub(crate) fn notes(&self) -> &[(String, String)] {
        &self.notes
    }

    /// The native and Office add-ins: the kind, the file and what it gives a workbook. Two or more Office add-ins
    /// share one table, which does not say whose a function is.
    pub(crate) fn others(&self) -> Vec<(calc_skin::AddinKind, String, calc_skin::AddinFeatures)> {
        let features = |functions| calc_skin::AddinFeatures::of(functions, false);
        let single = self.office.loaded.len() == 1;
        let names = || self.office.functions().registrations().map(|(_, name)| name.to_owned()).collect();
        let mut all: Vec<_> = self.office.loaded.iter()
            .map(|addin| (calc_skin::AddinKind::Office, addin.path.clone(), features(if single { names() } else { Vec::new() })))
            .collect();
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            let commands = host.xll_commands().into_iter().map(|(_, commands)| commands);
            all.extend(host.xll_functions().into_iter().zip(commands).map(|((path, names), commands)| {
                let place = path.to_string_lossy().into_owned();
                (calc_skin::AddinKind::Xll, place, features(names).with_commands(commands))
            }));
        }
        all
    }

    fn load_native(
        &mut self,
        path: &Path,
        document: &Document<'_>,
    ) -> Result<(), String> {
        admit_native(self.level)?;
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        {
            let real =
                std::fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
            if !real.is_file() {
                return Err(format!(
                    "{}: expected a regular add-in file",
                    path.display()
                ));
            }
            let host = match &mut self.native {
                Some(host) => host,
                slot @ None => {
                    #[cfg(windows)]
                    let mut host = {
                        let shell = self.shell.insert(calc_platform_desktop::Shell::new("dnacalc")?);
                        calc_addin_host::AddinHost::new(shell, document)?
                    };
                    #[cfg(not(windows))]
                    let mut host = calc_addin_host::AddinHost::new(document)?;
                    // An add-in's asynchronous returns and its real-time data come back to the
                    // owner thread, as in the desktop application: `poll` takes them.
                    host.enable_async_continuations()?;
                    self.rtd = Some(host.enable_rtd()?);
                    slot.insert(host)
                }
            };
            #[cfg(target_os = "linux")]
            if self.windows_compatibility {
                let notes = host.load_compatibly(&real)?;
                self.notes.extend(notes.into_iter().map(|note| (real.to_string_lossy().into_owned(), note)));
            } else {
                host.load(&real)?;
            }
            #[cfg(target_os = "macos")]
            {
                if self.windows_compatibility {
                    return Err("--windows-compatibility loads native add-ins on Linux only".into());
                }
                host.load(&real)?;
            }
            #[cfg(windows)]
            host.load(&plain(&real))?;
            let mut functions = self.office.functions().clone();
            if let Err(reason) = host
                .callables_for_policy(self.level)
                .and_then(|native| functions.add_from(&native))
            {
                #[cfg(windows)]
                let real = plain(&real);
                return match host.unload(&real) {
                    Ok(()) => Err(reason),
                    Err(unload) => Err(format!(
                        "{reason}; unloading {} also failed: {unload}",
                        path.display()
                    )),
                };
            }
            self.functions.replace(functions);
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        let _ = (path, document);
        Ok(())
    }

    /// The native add-ins' RTD client, once a native add-in loaded: what each workbook's RTD
    /// reads connect through.
    pub(crate) fn rtd_connector(&self) -> Option<std::rc::Rc<dyn calc_host::RtdConnector>> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        {
            self.rtd.clone().map(|rtd| rtd as std::rc::Rc<dyn calc_host::RtdConnector>)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        None
    }

    /// How a command that ends drives live data: it asks the servers for their news at once, not every two seconds.
    pub(crate) fn hurry(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(rtd) = &self.rtd {
            rtd.set_throttle_interval(0);
        }
    }

    /// The cells that read live data.
    pub(crate) fn live_cells(&self) -> Vec<calc_host::value::CellKey> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(rtd) = &self.rtd {
            return rtd.callers().into_iter().collect();
        }
        Vec::new()
    }

    /// How many of the topics they read have given no answer yet. `calls` are those behind the cells' values.
    pub(crate) fn unanswered_topics(&self, calls: &std::collections::BTreeSet<u64>) -> usize {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(rtd) = &self.rtd {
            return rtd.unanswered(calls);
        }
        let _ = calls;
        0
    }

    /// The registered name of a native add-in's command, whatever the case of `name`.
    pub(crate) fn command(&self, name: &str) -> Option<String> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            let commands = host.xll_commands().into_iter().flat_map(|(_, commands)| commands);
            return commands.into_iter().find(|command| command.eq_ignore_ascii_case(name));
        }
        let _ = name;
        None
    }

    /// Whether a native add-in set exists (a native add-in was loaded).
    pub(crate) fn native_loaded(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        {
            self.native.is_some()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        false
    }

    /// Names the workbook's sheets to the native add-ins' C API, the first as the active one: the
    /// workbook their macros and references address.
    pub(crate) fn bind_sheets(&self, sheets: &[(calc_host::value::SheetId, String)]) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            for (id, name) in sheets {
                host.bind_sheet(*id, name);
            }
        }
        let _ = sheets;
    }

    /// Tells the native add-ins what the workbook of `session` and its sheets are called now.
    pub(crate) fn name_workbook(&self, session: &calc_host::HostSession) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            let sheets: Vec<_> = session.host().sheets().iter().map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy())).collect();
            let active = session.selection().active.map(|at| at.sheet()).or_else(|| session.host().loaded().active_sheet());
            let full = session.file_full_name();
            host.name_workbook(full.rsplit(['/', '\\']).next().unwrap_or(full), &sheets, active);
        }
        let _ = session;
    }

    /// Whether the native add-ins' threads queued macros (Excel-DNA's QueueAsMacro).
    pub(crate) fn has_queued_macros(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            return host.native().has_queued_macros();
        }
        false
    }

    /// Give the native add-ins the workbook that `runtime` holds as `workbook`: they reach it over COM too.
    #[cfg(windows)]
    pub(crate) fn bind_workbook(
        &self,
        runtime: &std::rc::Rc<calc_host::automation::HostRuntime>,
        session: &std::rc::Rc<std::cell::RefCell<calc_host::HostSession>>,
        workbook: u64,
    ) -> Result<(), String> {
        if let Some(host) = &self.native {
            self.objects.replace(Some(crate::addin_objects::bind(host, runtime, session, workbook)?));
        }
        Ok(())
    }

    /// The objects over which the native add-ins reach `workbook`.
    #[cfg(windows)]
    pub(crate) fn objects_of(&self, workbook: u64) -> Option<crate::addin_objects::Bound> {
        self.objects.borrow().as_ref().filter(|bound| bound.workbook == workbook).cloned()
    }

    /// Runs the queued macros on `workbook`, as Excel runs them when it is idle.
    pub(crate) fn run_queued_macros(&self, workbook: std::rc::Rc<dyn MacroWorkbook>) -> Result<(), String> {
        self.with_macro_workbook(workbook, |addins| {
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            if let Some(host) = &addins.native {
                host.native().run_queued_macros()?;
            }
            let _ = addins;
            Ok(())
        })
    }

    /// Runs a command a person chose, on the workbook of their page.
    pub(crate) fn run_command_on(&self, name: &str, workbook: std::rc::Rc<dyn MacroWorkbook>) -> Result<(), String> {
        self.with_macro_workbook(workbook, |addins| addins.run_command(name).map(drop))
    }

    fn with_macro_workbook<T>(&self, workbook: std::rc::Rc<dyn MacroWorkbook>, run: impl FnOnce(&Self) -> T) -> T {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            let before = host.native().set_macro_workbook(Some(workbook));
            let ran = run(self);
            host.native().set_macro_workbook(before);
            return ran;
        }
        let _ = workbook;
        run(self)
    }

    /// Runs a native add-in's registered command by name (xlcRun), as the person runs a macro.
    pub(crate) fn run_command(&self, name: &str) -> Result<calc_host::value::CalcValue, String> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            return host.run(name, &[]);
        }
        let _ = name;
        Err("no native add-in is loaded".into())
    }

    /// Tell the native add-ins that asked for it which calculations ended.
    pub(crate) fn tell_calculations(&self, take: impl FnOnce() -> calc_host::CalculationEndings) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native
            && host.native().hears_calculations()
        {
            let ended = take();
            host.native().tell_calculations(ended.cancelled, ended.completed);
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        let _ = take;
    }

    /// The add-ins' other threads reach this one through window messages on Windows.
    pub(crate) fn take_messages(&self) {
        #[cfg(windows)]
        if self.shell.is_some() {
            calc_platform_desktop::pump_pending();
        }
    }

    /// [`Self::take_messages`] with `session` lent to the add-ins: PyXLL formats the cells of a function when such a
    /// message arrives.
    pub(crate) fn take_messages_on(&self, session: &mut calc_host::HostSession) {
        #[cfg(windows)]
        if let Some(bound) = self.objects_of(session.host().skin_stamp().workbook.0) {
            return bound.model.with_event_session(session, false, || self.take_messages());
        }
        let _ = session;
        self.take_messages();
    }

    /// What the native add-ins sent back since the last turn: asynchronous returns, and the RTD
    /// updates (only those an evaluation in progress may see while `evaluating`). While `all_again`, a calculation of
    /// every formula that an update would start from the beginning, the servers keep theirs.
    pub(crate) fn poll(&self, evaluating: bool, all_again: bool) -> Polled {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(host) = &self.native {
            return Polled {
                returns: host.take_async_returns(),
                rtd: if all_again { Vec::new() } else { host.poll_rtd(evaluating).unwrap_or_default() },
            };
        }
        let _ = (evaluating, all_again);
        Polled::default()
    }
}
