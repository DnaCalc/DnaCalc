#[cfg(windows)]
use calc_com_host::Projection;
use calc_fml::CallableTable;
use calc_macro_security::MacroSecurity;
#[cfg(windows)]
use calc_platform_desktop::Shell;
use calc_value::{CalcValue, SheetId};
use calc_xll_host::{AsyncReturn, RegistrationInfo, RtdClient, RtdInput, XllHost};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};

/// The workbook an add-in set is told about: its name, the sheets it shows and the active one.
/// An add-in sees these through the Excel object model and the C API's sheet names.
#[derive(Clone, Copy, Debug)]
pub struct Document<'a> {
    pub workbook: &'a str,
    pub active_sheet: Option<&'a str>,
    pub sheets: &'a [(SheetId, &'a str)],
}

/// Gives the call of the worksheet function that runs to its argument, once. `Ok(false)` when none runs.
pub type LendInvocation = Rc<dyn Fn(&mut dyn FnMut(&mut dyn calc_func::UserFunctionContext)) -> Result<bool, String>>;

/// Everything an application has loaded from add-ins, and the host objects they run against.
///
/// Create it with the application's [`Shell`]: it answers the add-ins' `WM_GETOBJECT` on that
/// window chain. Drop it before the shell.
pub struct AddinHost {
    native: Rc<XllHost>,
    #[cfg(windows)]
    projection: Rc<Projection>,
    rtd: Option<Rc<RtdClient>>,
    xlls: Vec<PathBuf>,
    /// The file that runs for a Windows add-in, by the add-in's own path ([`AddinHost::code_of`]).
    stands_for: BTreeMap<PathBuf, PathBuf>,
    /// What the `.intellisense.xml` file beside an XLL says of its functions, by the XLL's own path.
    docs: BTreeMap<PathBuf, Vec<calc_fml::CallableDocs>>,
    /// What the XLLs said of their functions when asked, by the id of the function that says it.
    told: std::cell::RefCell<BTreeMap<u64, calc_xll_values::ToldDescriptions>>,
    vba: Vec<(String, CallableTable)>,
    js: Vec<(String, calc_js_host::JsAddin)>,
    /// VBA add-ins (.xlam): each file's project, compiled with its references (dc-0f1k.4).
    vba_addins: Vec<(PathBuf, calc_vba::events::OfficeLoad)>,
    workbook: std::cell::RefCell<String>,
    profile: calc_vba::Profile,
}

/// How VBA that runs at `level` is loaded.
fn vba_context(level: MacroSecurity) -> Result<calc_vba::LoadContext, String> {
    let mode = match level {
        MacroSecurity::Off => return Err("VBA doesn't run while macro security is Off.".into()),
        MacroSecurity::Guarded => calc_vba::policy::PolicyMode::Safe,
        MacroSecurity::Unguarded => calc_vba::policy::PolicyMode::Full,
    };
    Ok(calc_vba::LoadContext::default().with_policy(mode))
}

/// What loading a VBA add-in did: its worksheet functions, and what its workbook events did or
/// what this host does not deliver of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VbaAddinLoad {
    pub functions: Vec<String>,
    pub notes: Vec<String>,
}

/// The reads a VBA add-in's workbook events get: none of the add-in's own sheets or the
/// session's cells are modelled for them yet, so a read is a refusal the event reports.
struct NoWorkbookReads;
impl calc_vba::events::EventReadContext for NoWorkbookReads {
    fn read_reference(&self, _: &calc_value::ReferenceLike) -> Result<CalcValue, String> {
        Err("cell reads from an add-in's workbook events are not modelled (dc-0f1k.4)".into())
    }
}

/// Publishes the window chain's object model and tells it the workbook, in the order Excel's
/// startup does: sheet identities first, then the object model, then the names it exposes.
#[cfg(windows)]
fn attach(
    shell: &Shell,
    native: &Rc<XllHost>,
    document: &Document<'_>,
) -> Result<Rc<Projection>, String> {
    for (id, name) in document.sheets {
        native.set_sheet(*id, format!("[{}]{name}", document.workbook), true);
    }
    let projection = Rc::new(Projection::new(shell.hwnd(), native.clone())?);
    projection.bind_model(Rc::new(
        calc_object_model::profile::values_only::ValuesOnly::new(projection.application_host()),
    ))?;
    projection.verify_layout()?;
    let answering = projection.clone();
    shell.set_object_handler(Some(Rc::new(move |w, l| answering.get_object(w, l))));
    Ok(projection)
}

#[cfg(windows)]
use calc_platform_desktop::pump_pending;
/// No message loop to pump without the Windows shell.
#[cfg(not(windows))]
fn pump_pending() {}

/// As `built_for_linux`, on a Mac: a library for this Mac's processor alone, or one that holds several.
#[cfg(target_os = "macos")]
fn built_for_mac(path: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut magic = [0; 4];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut magic))
        .map_err(|why| format!("{}: {why}", path.display()))?;
    let built = match &magic {
        [0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe] => return Ok(()),
        [b'M', b'Z', ..] => "is built for Windows",
        b"\x7fELF" => "is built for Linux",
        _ => "is no add-in that a Mac can load",
    };
    Err(format!("{} {built}. An add-in has to be built again for the Mac.", path.display()))
}

/// What a person can do about a file that `dlopen` would only call an invalid header: above all the same add-in's
/// Windows build.
#[cfg(target_os = "linux")]
fn built_for_linux(path: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut magic = [0; 4];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut magic))
        .map_err(|why| format!("{}: {why}", path.display()))?;
    match &magic {
        b"\x7fELF" => Ok(()),
        [b'M', b'Z', ..] => Err(format!(
            "{} is built for Windows. An add-in has to be built again for Linux, or, if it was made with Excel-DNA, \
             Windows compatibility can try it as it is",
            path.display()
        )),
        _ => Err(format!("{} is not a Linux ELF shared library", path.display())),
    }
}

impl AddinHost {
    /// An empty add-in set against `document`, with its object model attached to `shell`.
    #[cfg(windows)]
    pub fn new(shell: &Shell, document: &Document<'_>) -> Result<Self, String> {
        Self::with_profile(shell, document, calc_vba::Profile::Full)
    }

    /// [`Self::new`] for an application with a profile. OneCalc hosts functions only
    /// ([`calc_vba::Profile::ValuesOnly`]): VBA functions with `As Range` parameters register as
    /// refusals ("needs a workbook: open in DNA Calc"). DNA Calc takes the full profile.
    #[cfg(windows)]
    pub fn with_profile(
        shell: &Shell,
        document: &Document<'_>,
        profile: calc_vba::Profile,
    ) -> Result<Self, String> {
        let native = Rc::new(XllHost::new(shell.hwnd()));
        native.set_values_only(profile == calc_vba::Profile::ValuesOnly);
        let projection = attach(shell, &native, document)?;
        Ok(Self {
            native,
            projection,
            rtd: None,
            xlls: Vec::new(),
            stands_for: BTreeMap::new(),
            docs: BTreeMap::new(),
            told: Default::default(),
            vba: Vec::new(),
            js: Vec::new(),
            vba_addins: Vec::new(),
            workbook: std::cell::RefCell::new(document.workbook.to_owned()),
            profile,
        })
    }

    /// An empty add-in set against `document` with no window chain and no Excel object model
    /// (dc-n3p3t): native XLLs, VBA and JavaScript add-ins load; COM add-ins, RTD and the
    /// object-model events need the Windows shell. RTD servers are the add-ins' own, through their
    /// `DnaCalcRtd*` exports ([`Self::enable_rtd`]).
    #[cfg(unix)]
    pub fn new(document: &Document<'_>) -> Result<Self, String> {
        Self::with_profile(document, calc_vba::Profile::Full)
    }

    /// [`Self::new`] with a profile, as on Windows.
    #[cfg(unix)]
    pub fn with_profile(
        document: &Document<'_>,
        profile: calc_vba::Profile,
    ) -> Result<Self, String> {
        let native = Rc::new(XllHost::new(0));
        native.set_values_only(profile == calc_vba::Profile::ValuesOnly);
        for (id, name) in document.sheets {
            native.set_sheet(*id, format!("[{}]{name}", document.workbook), true);
        }
        Ok(Self {
            native,
            rtd: None,
            xlls: Vec::new(),
            stands_for: BTreeMap::new(),
            docs: BTreeMap::new(),
            told: Default::default(),
            vba: Vec::new(),
            js: Vec::new(),
            vba_addins: Vec::new(),
            workbook: std::cell::RefCell::new(document.workbook.to_owned()),
            profile,
        })
    }

    /// Replaces the native host and its object model with new, empty ones (the previous one's
    /// add-ins are closed first), as a process that reloads every XLL from nothing needs. VBA
    /// modules stay loaded; the RTD client and every XLL are gone.
    #[cfg(windows)]
    pub fn restart(&mut self, shell: &Shell, document: &Document<'_>) -> Result<(), String> {
        self.projection.close_addins()?;
        let native = Rc::new(XllHost::new(shell.hwnd()));
        native.set_values_only(self.profile == calc_vba::Profile::ValuesOnly);
        let projection = attach(shell, &native, document)?;
        self.native = native;
        self.projection = projection;
        self.rtd = None;
        self.xlls.clear();
        self.stands_for.clear();
        self.docs.clear();
        self.told.take();
        self.workbook.replace(document.workbook.to_owned());
        Ok(())
    }

    /// The name add-ins see for the workbook.
    pub fn workbook(&self) -> String {
        self.workbook.borrow().clone()
    }

    /// Tells the add-ins a sheet's identity and its name in the workbook, active.
    pub fn bind_sheet(&self, id: SheetId, name: &str) {
        self.native
            .set_sheet(id, format!("[{}]{name}", self.workbook.borrow()), true);
    }

    /// Tells the add-ins what the workbook and its sheets are called now: another name on saving, a renamed or a new sheet.
    pub fn name_workbook(&self, workbook: &str, sheets: &[(SheetId, String)], active: Option<SheetId>) {
        self.workbook.replace(workbook.to_owned());
        for (id, name) in sheets {
            self.native.set_sheet(*id, format!("[{workbook}]{name}"), Some(*id) == active);
        }
    }

    /// Loads an XLL, running its open routine. A failure rolls the whole load back; the error
    /// says what is left registered afterwards, so a caller can see the rollback was complete.
    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        built_for_linux(path)?;
        #[cfg(target_os = "macos")]
        built_for_mac(path)?;
        self.load_file(path)?;
        self.keep(path);
        Ok(())
    }

    /// [`Self::load`] with Windows compatibility on: an Excel-DNA add-in that was built for Windows runs too, as well as it
    /// can (docs/architecture/WINDOWS_COMPATIBILITY.md). It keeps the name `path` here. Returns what will not work.
    #[cfg(target_os = "linux")]
    pub fn load_compatibly(&mut self, path: &Path) -> Result<Vec<String>, String> {
        if !crate::windows_addin::is_windows_file(path) {
            return self.load(path).map(|()| Vec::new());
        }
        let rebuilt = crate::windows_addin::rebuild(path)?;
        self.load_file(&rebuilt.file)?;
        self.stands_for.insert(path.to_owned(), rebuilt.file);
        self.keep(path);
        Ok(rebuilt.notes)
    }

    /// The file whose code runs for the add-in `path`: another one only for a Windows add-in.
    pub fn code_of<'a>(&'a self, path: &'a Path) -> &'a Path {
        self.stands_for.get(path).map_or(path, PathBuf::as_path)
    }

    /// Counts the XLL as loaded, with the descriptions beside it. A description file that can't be read costs the add-in
    /// nothing but its descriptions.
    fn keep(&mut self, path: &Path) {
        let docs = crate::function_info_beside(&path.to_string_lossy())
            .and_then(|bytes| calc_xll_values::function_info(&bytes).ok())
            .unwrap_or_default();
        self.docs.insert(path.to_owned(), docs);
        self.xlls.push(path.to_owned());
    }

    fn load_file(&self, path: &Path) -> Result<(), String> {
        if let Err(why) = self.native.load(path) {
            let active = self
                .native
                .registrations()
                .iter()
                .filter(|r| r.use_count > 0)
                .count();
            let names = self.native.functions().map(|f| f.names().count())?;
            return Err(format!(
                "{why}; after rollback: {active} active registrations, {names} callable names, {} callback allocations",
                self.native.live_callback_allocations()
            ));
        }
        Ok(())
    }

    /// Leave the XLL's functions out of [`Self::callables`] from now on, or put them back: the first step of
    /// removing it while workbooks use it.
    pub fn withdraw(&self, path: &Path, withdrawn: bool) -> Result<(), String> {
        self.native.withdraw(self.code_of(path), withdrawn)
    }

    /// Whether [`Self::unload`] would still refuse the XLL because its calls or an RTD server are running.
    pub fn in_use(&self, path: &Path) -> Result<bool, String> {
        self.native.in_use(self.code_of(path))
    }

    /// Add-in Manager removal: runs the XLL's remove then close routines and removes its registrations.
    pub fn unload(&mut self, path: &Path) -> Result<(), String> {
        let code = self.code_of(path).to_owned();
        let outcome = self.native.remove(&code);
        let target = std::fs::canonicalize(&code).ok();
        // A lifecycle routine can report failure even though the host dropped the module.
        if outcome.is_ok() || target.as_ref().is_some_and(|path| !self.native.contains_loaded_module(path)) {
            self.xlls.retain(|loaded| {
                loaded != path && (target.is_none() || std::fs::canonicalize(loaded).ok() != target)
            });
            self.stands_for.remove(path);
            self.docs.remove(path);
        }
        outcome
    }

    /// The XLLs loaded, in load order, each with the worksheet functions it registered (active,
    /// named, macro type 1), in registration order.
    pub fn xll_functions(&self) -> Vec<(PathBuf, Vec<String>)> {
        self.xll_names(1)
    }

    /// The XLLs loaded, in load order, each with the commands it registered (macro type 2).
    pub fn xll_commands(&self) -> Vec<(PathBuf, Vec<String>)> {
        self.xll_names(2)
    }

    /// Runs the macros that the add-ins' threads queued, those of each XLL together: `run` gets its path and what runs
    /// them, so that they can work on a workbook in the add-in's name.
    #[cfg(not(windows))]
    pub fn run_queued_macros(&self, mut run: impl FnMut(&Path, &dyn Fn() -> Result<(), String>)) {
        for path in &self.xlls {
            let own = |info: &calc_xll_host::RegistrationInfo| belongs(info, self.code_of(path));
            if self.native().has_queued_macros_of(own) {
                run(path, &|| self.native().run_queued_macros_of(own).map(drop));
            }
        }
    }

    fn xll_names(&self, macro_type: i32) -> Vec<(PathBuf, Vec<String>)> {
        let registrations = self.registrations();
        self.xlls
            .iter()
            .map(|path| {
                let mut own: Vec<_> = registrations
                    .iter()
                    .filter(|r| {
                        r.macro_type == macro_type
                            && r.use_count > 0
                            && !r.name.is_empty()
                            && belongs(r, self.code_of(path))
                    })
                    .collect();
                own.sort_by_key(|r| r.id);
                (path.clone(), own.iter().map(|r| r.name.clone()).collect())
            })
            .collect()
    }

    /// Runs the add-ins' events and the message loop until their registrations have been quiet
    /// for `quiet` (at most `limit`): a slow add-in finishes registering after its open routine
    /// returns (a Python runtime does).
    pub fn settle(&self, quiet: std::time::Duration, limit: std::time::Duration) {
        let signature = || {
            self.registrations().iter().fold(0u64, |sum, r| {
                sum.wrapping_mul(1_000_003)
                    .wrapping_add(r.id)
                    .wrapping_add(u64::from(r.use_count) << 40)
            })
        };
        crate::settle::settle_loop(
            quiet,
            limit,
            std::time::Duration::from_millis(10),
            signature,
            pump_pending,
            || {
                #[cfg(windows)]
                let _ = self.after_calculate();
            },
        );
    }

    /// The XLLs loaded, in load order.
    pub fn xlls(&self) -> &[PathBuf] {
        &self.xlls
    }

    /// Every registration the XLLs made, including macros and hidden ones.
    pub fn registrations(&self) -> Vec<RegistrationInfo> {
        self.native.registrations()
    }

    /// The id of the active registration of `name`, as early-execution grants name it.
    pub fn active_registration_id(&self, name: &str) -> Option<u64> {
        self.native.active_registration_id(name)
    }

    /// Compiles a VBA standard module and publishes its public functions with the others. A module
    /// of the same name is replaced; a module that does not compile changes nothing. Its code runs at `level`.
    pub fn load_vba_module(
        &mut self,
        name: &str,
        source: &str,
        max_steps: u64,
        level: MacroSecurity,
    ) -> Result<(), String> {
        let functions = calc_vba::load_module_in(&vba_context(level)?, name, source, max_steps, None, self.profile)?;
        // A failed publication must leave the same code callable as the session
        // will write on save. VBA module names are case insensitive.
        let previous = self
            .vba
            .iter()
            .position(|(held, _)| held.eq_ignore_ascii_case(name));
        let next = (name.to_owned(), functions);
        let replaced = if let Some(index) = previous {
            Some((index, std::mem::replace(&mut self.vba[index], next)))
        } else {
            self.vba.push(next);
            None
        };
        if let Err(why) = self.callables() {
            if let Some((index, original)) = replaced {
                self.vba[index] = original;
            } else {
                self.vba.pop();
            }
            return Err(why);
        }
        Ok(())
    }

    /// Removes a VBA module; `false` when none of that name was loaded.
    pub fn unload_vba_module(&mut self, name: &str) -> bool {
        let before = self.vba.len();
        self.vba
            .retain(|(held, _)| !held.eq_ignore_ascii_case(name));
        self.vba.len() != before
    }

    /// The VBA modules loaded, in load order.
    pub fn vba_modules(&self) -> impl Iterator<Item = &str> {
        self.vba.iter().map(|(name, _)| name.as_str())
    }

    /// Loads a VBA add-in (an .xlam) from its project, as read from the file at `path`: compiles
    /// its modules with its type-library references (early-bound COM through the registered type
    /// libraries), publishes its public functions with the others, and raises `Workbook_Open`,
    /// then `Workbook_AddinInstall` when `install` (the person loaded the add-in, as Excel's
    /// Add-ins dialog installs one; a session reopening its list only opens it). A project that
    /// does not compile loads nothing; a failing event is reported and the add-in stays loaded,
    /// as Excel keeps an add-in whose `Workbook_Open` raised an error. Its code, those events included, runs at `level`.
    pub fn load_vba_addin(
        &mut self,
        path: &Path,
        project: &calc_vba::OfficeProject,
        install: bool,
        level: MacroSecurity,
    ) -> Result<VbaAddinLoad, String> {
        if self.vba_addins.iter().any(|(held, _)| held == path) {
            return Err(format!("{} is already loaded", path.display()));
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let load = calc_vba::events::load_office_project(
            &vba_context(level)?,
            project,
            &name,
            calc_vba::DEFAULT_STEP_BUDGET,
            None,
            self.profile,
        )?;
        // Refuse conflicting names before raising events or retaining a project
        // that would prevent the host from publishing its next callable table.
        let incoming = load.project.functions();
        self.check_addin_names(&incoming)?;
        let functions = incoming
            .registrations()
            .filter(|(provider, name)| provider.is_none() && !name.contains('.'))
            .map(|(_, name)| name.to_owned())
            .collect();
        let mut notes: Vec<String> = load
            .undelivered
            .iter()
            .map(|handler| format!("{handler} is not delivered"))
            .collect();
        if let Some(workbook) = &load.workbook {
            let steps = calc_vba::DEFAULT_STEP_BUDGET;
            if let Err(why) = workbook.open(&NoWorkbookReads, steps) {
                notes.push(format!("Workbook_Open: {why}"));
            }
            if install && let Err(why) = workbook.addin_install(&NoWorkbookReads, steps) {
                notes.push(format!("Workbook_AddinInstall: {why}"));
            }
        }
        self.vba_addins.push((path.to_owned(), load));
        Ok(VbaAddinLoad { functions, notes })
    }

    /// [`Self::load_vba_addin`] from the add-in's `vbaProject.bin` bytes (the part as the file's
    /// reader returns it), for a host that does not hold CalcVBA's project type itself.
    pub fn load_vba_addin_part(
        &mut self,
        path: &Path,
        part: &[u8],
        install: bool,
        level: MacroSecurity,
    ) -> Result<VbaAddinLoad, String> {
        let project = calc_vba::read_office_project(part)?;
        self.load_vba_addin(path, &project, install, level)
    }

    /// Removes a VBA add-in's functions; `false` when none was loaded from `path`.
    pub fn unload_vba_addin(&mut self, path: &Path) -> bool {
        let before = self.vba_addins.len();
        self.vba_addins.retain(|(held, _)| held != path);
        self.vba_addins.len() != before
    }

    /// The VBA add-ins loaded, in load order, with their worksheet functions.
    pub fn vba_addins(&self) -> Vec<(PathBuf, Vec<String>)> {
        self.vba_addins
            .iter()
            .map(|(path, load)| {
                let functions = load
                    .project
                    .functions()
                    .registrations()
                    .filter(|(provider, name)| provider.is_none() && !name.contains('.'))
                    .map(|(_, name)| name.to_owned())
                    .collect();
                (path.clone(), functions)
            })
            .collect()
    }

    /// Load an embedded Office.js script supplied by the add-in owner. Publish the new
    /// [`Self::callables`] after success.
    pub fn load_js_addin(
        &mut self,
        policy: calc_macro_security::MacroSecurity,
        id: &str,
        namespace: &str,
        source: &str,
        metadata_json: &str,
    ) -> Result<(), String> {
        if self.js.iter().any(|(loaded, _)| loaded == id) {
            return Err(format!("JavaScript add-in already loaded: {id}"));
        }
        let addin = crate::load_js_addin(policy, id, namespace, source, metadata_json)?;
        self.check_addin_names(addin.callables())?;
        self.js.push((id.to_owned(), addin));
        Ok(())
    }

    /// The refusal `callables()?.add_from(..)` would give, without building a table of every UDF.
    fn check_addin_names(&self, incoming: &CallableTable) -> Result<(), String> {
        for (_, module) in &self.vba {
            module.conflicts_with(incoming)?;
        }
        for (_, loaded) in &self.vba_addins {
            loaded.project.functions().conflicts_with(incoming)?;
        }
        for (_, loaded) in &self.js {
            loaded.callables().conflicts_with(incoming)?;
        }
        for (provider, name) in incoming.registrations() {
            if provider.is_none() && self.native.registers_function(name) {
                return Err(format!("duplicate or empty user function: {name}"));
            }
        }
        // Empty names and providers are refused by the registration itself.
        Ok(())
    }

    /// Remove a script and revoke its callable leases. Publish the new [`Self::callables`].
    pub fn unload_js_addin(&mut self, id: &str) -> bool {
        let before = self.js.len();
        self.js.retain(|(loaded, _)| loaded != id);
        self.js.len() != before
    }

    /// Revoke all JavaScript add-ins when the owner switches execution policy to Off.
    pub fn unload_js_addins(&mut self) {
        self.js.clear();
    }

    /// The one table of every loaded function, to hand to
    /// the application's owner of formulas. A new table each call: one published after a load or
    /// unload replaces the one before it, and a handle bound to the old one stays unable to run.
    pub fn callables(&self) -> Result<CallableTable, String> {
        self.callables_for_policy(MacroSecurity::Unguarded)
    }

    /// Build the callable view for an owner that has selected an execution level.
    pub fn callables_for_policy(&self, level: MacroSecurity) -> Result<CallableTable, String> {
        self.collect_callables(level, &[])
    }

    /// [`Self::callables`], with the XLL registrations in `early_execution` (ids from
    /// [`Self::active_registration_id`]) granted execution before their dependencies settle.
    pub fn callables_with_early_execution(
        &self,
        early_execution: &[u64],
    ) -> Result<CallableTable, String> {
        self.collect_callables(MacroSecurity::Unguarded, early_execution)
    }

    /// Lays over `table` what the XLLs say of their functions beyond `xlfRegister`, where ExcelDna.IntelliSense asks for it
    /// too. This runs the add-ins' code. One that fails or has no such function costs nothing but the descriptions.
    fn ask_for_descriptions(&self, table: &mut CallableTable) {
        let active: Vec<_> = self.registrations().into_iter().filter(|info| info.use_count > 0).collect();
        let asked: Vec<_> = active
            .iter()
            .filter(|info| {
                calc_xll_values::is_registration_info(&info.name)
                    && self.active_registration_id(&info.name) == Some(info.id)
            })
            .collect();
        self.told.borrow_mut().retain(|id, _| asked.iter().any(|info| info.id == *id));
        for info in asked {
            let mut told = self.told.borrow().get(&info.id).cloned().unwrap_or_default();
            if let Ok(answer) = self.native.run(&info.name, &[told.question()]) {
                told.take(&answer);
            }
            let own: std::collections::BTreeSet<_> =
                active.iter().filter(|other| other.origin == info.origin).map(|other| other.id).collect();
            table.document(&told.of(|name| self.active_registration_id(name).is_some_and(|id| own.contains(&id))));
            self.told.borrow_mut().insert(info.id, told);
        }
    }

    fn collect_callables(
        &self,
        level: MacroSecurity,
        early_execution: &[u64],
    ) -> Result<CallableTable, String> {
        let mut table = CallableTable::new();
        if level == MacroSecurity::Off {
            return Ok(table);
        }
        if level == MacroSecurity::Unguarded {
            table = self
                .native
                .functions_with_early_execution(early_execution)?;
            self.ask_for_descriptions(&mut table);
            for docs in self.docs.values() {
                table.document(docs);
            }
            for (_, module) in &self.vba {
                table.add_from(module)?;
            }
            for (path, addin) in &self.vba_addins {
                let functions = addin.project.functions();
                table.add_from(&functions)?;
                // A workbook-qualified call names the add-in by its link (`[2]!AddFunc(2)` with a
                // link to `file:///C:\...\probe.xlam`): it binds the functions published under
                // the path the add-in was loaded from, and not under another path to a file of the
                // same name (Excel: VBA_UDF_NAMES_IN_FILES.md section 2; dc-snz.9).
                table.add_provided_by(&path.to_string_lossy(), &functions)?;
            }
        }
        for (_, addin) in &self.js {
            table.add_from(addin.callables())?;
        }
        Ok(table.admitted(level))
    }

    /// Lets native add-ins return asynchronously: the returns arrive through
    /// [`Self::take_async_returns`] instead of being waited for inside the call.
    pub fn enable_async_continuations(&self) -> Result<(), String> {
        self.native.set_async_continuations(true)
    }

    /// The asynchronous native returns that have arrived, oldest first.
    pub fn take_async_returns(&self) -> Vec<AsyncReturn> {
        self.native.take_async_returns()
    }

    /// Starts the RTD client the XLLs' real-time-data calls connect through. Its servers are the
    /// registered COM classes on Windows and the loaded add-ins' own elsewhere (calc_xll_host::rtd).
    pub fn enable_rtd(&mut self) -> Result<Rc<RtdClient>, String> {
        #[cfg(windows)]
        let client = Rc::new(calc_com_host::rtd_client());
        #[cfg(not(windows))]
        let client = Rc::new(RtdClient::new(self.native.rtd_servers()));
        self.native.set_rtd_service(client.clone())?;
        self.rtd = Some(client.clone());
        Ok(client)
    }

    /// The RTD client, once [`Self::enable_rtd`] started it.
    pub fn rtd(&self) -> Option<&Rc<RtdClient>> {
        self.rtd.as_ref()
    }

    /// The RTD updates that have arrived, oldest first (none without a client). While the owner
    /// is evaluating, only the updates its evaluation may see are taken.
    pub fn poll_rtd(&self, evaluating: bool) -> Result<Vec<RtdInput>, String> {
        match &self.rtd {
            None => Ok(Vec::new()),
            Some(client) if evaluating => client.poll_during_evaluation(),
            Some(client) => client.poll(),
        }
    }

    /// Runs a macro or registered command on the add-ins' own thread.
    pub fn run(&self, name: &str, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        self.native.run(name, arguments)
    }

    /// Runs a command through the early-bound Excel `Application.Run` of the object model.
    #[cfg(windows)]
    pub fn run_early(&self, name: &str) -> Result<CalcValue, String> {
        self.projection.run_early(name)
    }

    /// Names the active sheet to the object model.
    #[cfg(windows)]
    pub fn set_active_sheet(&self, name: &str) -> Result<(), String> {
        self.projection.set_sheet(name)
    }

    /// Tells add-ins that a cell's input changed (the `SheetChange` event).
    #[cfg(windows)]
    pub fn sheet_changed(&self, row: u32, column: u32) -> Result<(), String> {
        self.projection.sheet_change(row, column)
    }

    /// Tells add-ins a calculation finished (the `AfterCalculate` event).
    #[cfg(windows)]
    pub fn after_calculate(&self) -> Result<(), String> {
        self.projection.after_calculate()
    }

    /// Turns the application's events on or off for the add-ins.
    #[cfg(windows)]
    pub fn enable_events(&self, enabled: bool) -> Result<(), String> {
        self.projection.enable_events(enabled)
    }

    /// The ribbon XML COM add-ins supplied, as (add-in, XML).
    #[cfg(windows)]
    pub fn ribbons(&self) -> Result<Vec<(String, String)>, String> {
        self.projection.ribbons()
    }

    /// Closes every COM add-in. [`Drop`] does it too; closing twice is harmless.
    #[cfg(windows)]
    pub fn close_addins(&self) -> Result<(), String> {
        self.projection.close_addins()
    }

    /// Closes every loaded XLL. [`Drop`] does it too; closing twice is harmless.
    #[cfg(unix)]
    pub fn close_addins(&self) -> Result<(), String> {
        self.native.close()
    }

    /// The native host, for what an application reads of it: counters, diagnostics, the C API's
    /// status line, outstanding calls, teardown.
    pub fn native(&self) -> &XllHost {
        &self.native
    }

    /// Calls what an add-in registered under a name, a command or a function. `None` when none has that name.
    pub fn calls(&self) -> Rc<dyn Fn(&str, &[CalcValue]) -> Option<Result<CalcValue, String>>> {
        let native = Rc::downgrade(&self.native);
        Rc::new(move |name, arguments| native.upgrade().filter(|native| native.knows(name)).map(|native| native.run(name, arguments)))
    }

    /// Let the add-ins' worksheet functions read Excel's objects (`xlDnaObject`). `answer` gets the way to the call of
    /// the function that runs, and gives what answers.
    pub fn serve_function_objects(&self, answer: impl FnOnce(LendInvocation) -> Rc<calc_xll_host::FunctionObjectHandler>) {
        let native = Rc::downgrade(&self.native);
        let lend: LendInvocation = Rc::new(move |call| {
            let Some(native) = native.upgrade() else { return Ok(false) };
            let ran = native.try_with_workbook_context(|context| {
                call(context);
                Ok(())
            })?;
            Ok(ran.is_some())
        });
        self.native.set_function_object_handler(answer(lend));
    }

    /// A weak observer can deliver session events without keeping the native host alive.
    #[cfg(windows)]
    pub fn projection_handle(&self) -> Rc<Projection> {
        self.projection.clone()
    }
    pub fn native_handle(&self) -> Rc<XllHost> {
        self.native.clone()
    }

    /// The Excel object model add-ins see.
    #[cfg(windows)]
    pub fn projection(&self) -> &Projection {
        &self.projection
    }
}

impl Drop for AddinHost {
    fn drop(&mut self) {
        if let Err(why) = self.close_addins() {
            eprintln!("desktop shutdown: {why}");
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use calc_value::{CalcValue, WorksheetErrorCode};

    fn shell_and_host() -> (Shell, AddinHost) {
        let shell = Shell::new("calc-addin-host test").unwrap();
        let document = Document {
            workbook: "Book1",
            active_sheet: Some("Sheet1"),
            sheets: &[],
        };
        let host = AddinHost::new(&shell, &document).unwrap();
        (shell, host)
    }

    /// Native-only: creates the window chain and the object model, as the applications do.
    /// VBA modules publish through the one callable table, a replacement keeps one copy of each
    /// name, a module that does not compile changes nothing, and a removed module's names are
    /// no longer callable.
    #[test]
    fn vba_modules_share_the_one_callable_table() {
        let (_shell, mut host) = shell_and_host();
        assert_eq!(host.callables().unwrap().names().count(), 0);
        host.load_vba_module(
            "Module1",
            calc_vba::EXAMPLE_MODULE,
            calc_vba::DEFAULT_STEP_BUDGET,
            MacroSecurity::Unguarded,
        )
        .unwrap();
        let table = host.callables().unwrap();
        assert!(table.contains("Add2") && table.contains("Module1.Add2"));
        let before = table.names().count();
        // The same module again replaces; it does not duplicate.
        host.load_vba_module(
            "Module1",
            calc_vba::EXAMPLE_MODULE,
            calc_vba::DEFAULT_STEP_BUDGET,
            MacroSecurity::Unguarded,
        )
        .unwrap();
        assert_eq!(host.callables().unwrap().names().count(), before);
        assert!(host.load_vba_module("Broken", "Function (", 1000, MacroSecurity::Unguarded).is_err());
        assert_eq!(host.vba_modules().collect::<Vec<_>>(), ["Module1"]);
        assert!(host.unload_vba_module("Module1"));
        assert!(!host.unload_vba_module("Module1"));
        let table = host.callables().unwrap();
        assert!(!table.contains("Add2"));
        assert_eq!(
            table.call("Add2", &[CalcValue::number(1.)]).unwrap(),
            CalcValue::error(WorksheetErrorCode::Name)
        );
    }

    /// Native-only: a restart gives the add-in set a fresh native host and object model while the
    /// VBA modules stay, and the old object model's add-ins are closed first.
    #[test]
    fn a_restart_keeps_the_vba_modules_and_forgets_the_xlls() {
        let (shell, mut host) = shell_and_host();
        host.load_vba_module(
            "Module1",
            calc_vba::EXAMPLE_MODULE,
            calc_vba::DEFAULT_STEP_BUDGET,
            MacroSecurity::Unguarded,
        )
        .unwrap();
        host.enable_rtd().unwrap();
        assert!(host.rtd().is_some());
        let document = Document {
            workbook: "Book2",
            active_sheet: None,
            sheets: &[],
        };
        host.restart(&shell, &document).unwrap();
        assert_eq!(host.workbook(), "Book2");
        assert!(host.rtd().is_none() && host.xlls().is_empty());
        assert!(host.callables().unwrap().contains("Add2"));
        assert!(host.poll_rtd(false).unwrap().is_empty());
    }
}

/// A registration belongs to the add-in that made it (`origin`), whenever it was made.
fn belongs(registration: &calc_xll_host::RegistrationInfo, path: &Path) -> bool {
    let same_file = |file: &Path| {
        file == path
            || matches!((std::fs::canonicalize(file), std::fs::canonicalize(path)), (Ok(a), Ok(b)) if a == b)
    };
    same_file(&registration.origin)
}
