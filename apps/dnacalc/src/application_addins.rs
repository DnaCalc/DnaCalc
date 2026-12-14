//! Application add-ins and their registry on the workbook's owner thread.

use crate::office_addins::OfficeAddins;
use calc_addin_host::{CallableTable, Document};
use calc_host_vba::files::FileSession;
use calc_macro_security::{MacroSecurity, SERVE_MACRO_LEVEL_FLAG};
use dna_calc_protocol::{AddinList, AddinRibbonAction, AddinRibbonTab, LoadedAddin};
use std::{path::{Path, PathBuf}, rc::Rc};

/// One xlSet: the cells and the value (none clears them).
pub(crate) type CellSet = (calc_host::value::ReferenceLike, Option<calc_host::value::CalcValue>);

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
    #[cfg(target_os = "linux")]
    native: Option<calc_addin_host::AddinHost>,
    /// The native add-ins' RTD client (Excel-DNA's ExcelAsyncUtil.Observe/Run, ExcelRtdServer,
    /// xlfRtd), started with the first native add-in.
    #[cfg(target_os = "linux")]
    rtd: Option<std::rc::Rc<calc_addin_host::RtdClient>>,
    /// The cells a native add-in's macro set with xlSet, in order, for the owner to enter (dc-gn3uh).
    #[cfg(target_os = "linux")]
    sets: std::rc::Rc<std::cell::RefCell<Vec<CellSet>>>,
    functions: CallableTable,
    level: MacroSecurity,
}

fn native_path(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    name.ends_with(".xll") || name.ends_with(".so") || name.contains(".so.")
}

pub(crate) fn vba_path(path: &str) -> bool {
    Path::new(path).extension().and_then(|extension| extension.to_str())
        .is_some_and(|extension| ["xla", "xlam"].iter().any(|kind| extension.eq_ignore_ascii_case(kind)))
}

fn admit_vba(level: MacroSecurity) -> Result<calc_macro_security::VbaPolicy, String> {
    level.vba_policy().ok_or_else(|| "Choose Guarded or Unguarded to load an Excel VBA add-in".into())
}

#[derive(Default)]
pub(crate) struct VbaAddins {
    loaded: Vec<VbaEntry>,
}

struct VbaEntry {
    path: PathBuf,
    addin: calc_host_vba::VbaAddin,
    level: MacroSecurity,
    notes: Vec<String>,
}

impl VbaAddins {
    pub(crate) fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }

    pub(crate) fn load(
        &mut self,
        path: &str,
        files: Option<&FileSession>,
        level: MacroSecurity,
        runtime: &Rc<calc_host::automation::HostRuntime>,
        base: &CallableTable,
        install: bool,
        steps: u64,
    ) -> Result<(), String> {
        let policy = admit_vba(level)?;
        let canonical = std::fs::canonicalize(path).map_err(|why| format!("{path}: {why}"))?;
        if self.loaded.iter().any(|entry| entry.path == canonical) {
            return Err(format!("{path} is already loaded"));
        }
        let name = crate::session::file_name(path);
        let bytes = std::fs::read(&canonical).map_err(|why| format!("{path}: {why}"))?;
        let by = format!("add-in load at {}", level.key());
        let grant = calc_host_vba::ProjectGrant::trust_all(&by, policy);
        let location = files
            .and_then(|files| files.windows_path(&canonical))
            .unwrap_or_else(|| canonical.to_string_lossy().replace('/', "\\"));
        let addin = calc_host_vba::VbaAddin::prepare(runtime, &name, &location, bytes, &grant, steps)
            .map_err(|why| format!("{path}: {why}"))?;
        self.functions(base)?.add_from(&addin.functions())?;
        let notes = addin.install(install);
        self.loaded.push(VbaEntry { path: canonical, addin, level, notes });
        Ok(())
    }

    pub(crate) fn editing_project(&self, workbook: u64) -> Option<(Rc<calc_host_vba::WorkbookEvents>, MacroSecurity)> {
        self.loaded.iter().find_map(|entry| {
            let (id, project) = entry.addin.editing_project()?;
            (id == workbook).then_some((project, entry.level))
        })
    }

    pub(crate) fn functions(&self, base: &CallableTable) -> Result<CallableTable, String> {
        let mut functions = base.clone();
        for entry in &self.loaded {
            functions.add_from(&entry.addin.functions())?;
        }
        Ok(functions)
    }

    pub(crate) fn unload(&mut self, path: &str) -> Result<(), String> {
        let canonical = std::fs::canonicalize(path).ok();
        let index = self.loaded.iter().position(|entry| {
            entry.path == Path::new(path) || canonical.as_ref() == Some(&entry.path)
        }).ok_or_else(|| format!("{path} is not loaded"))?;
        self.loaded[index].addin.uninstall()?;
        self.loaded.remove(index);
        Ok(())
    }

    pub(crate) fn ribbon_action(
        &self, path: &str, control: &str, action: &AddinRibbonAction, in_table: bool,
    ) -> Result<(), String> {
        use calc_host_vba::RibbonInput;
        let entry = self.loaded.iter().find(|entry| entry.path == Path::new(path))
            .ok_or("The ribbon's add-in is no longer loaded")?;
        let input = match action {
            AddinRibbonAction::Click => RibbonInput::Click,
            AddinRibbonAction::Toggle(pressed) => RibbonInput::Toggle(*pressed),
            AddinRibbonAction::Text(text) => RibbonInput::Text(text.clone()),
            AddinRibbonAction::Select(index) => RibbonInput::Select(*index),
        };
        entry.addin.invoke_ribbon(control, input, in_table)
    }

    pub(crate) fn list(&self) -> impl Iterator<Item = LoadedAddin> + '_ {
        self.loaded.iter().map(|entry| {
            let functions = entry.addin.functions();
            let names = functions.registrations()
                .filter(|(provider, name)| provider.is_none() && !name.contains('.'))
                .map(|(_, name)| name.to_owned())
                .collect();
            LoadedAddin {
                path: entry.path.to_string_lossy().into(),
                kind: "VBA".into(),
                functions: names,
                notes: entry.notes.clone(),
            }
        })
    }

    pub(crate) fn describe(&self, list: &mut AddinList) {
        for (entry, mut loaded) in self.loaded.iter().zip(self.list()) {
            if let Some((ribbon, errors)) = entry.addin.ribbon_snapshot() {
                loaded.notes.extend(errors);
                list.quick_access.extend(crate::addin_ribbon::quick_access(&loaded.path, &ribbon));
                list.file_commands.extend(crate::addin_ribbon::file_commands(&loaded.path, &ribbon));
                list.worksheet_menus.extend(crate::addin_ribbon::worksheet_menus(&loaded.path, &ribbon));
                for tab in crate::addin_ribbon::tabs(&loaded.path, &ribbon) {
                    merge_ribbon_tab(&mut list.ribbon, tab);
                }
            }
            list.loaded.push(loaded);
        }
    }
}

pub(crate) fn merge_ribbon_tab(tabs: &mut Vec<AddinRibbonTab>, mut incoming: AddinRibbonTab) {
    if let Some(existing) = tabs.iter_mut().find(|tab| {
        tab.addin == incoming.addin && tab.id == incoming.id && tab.context == incoming.context
    }) {
        existing.groups.append(&mut incoming.groups);
    } else {
        tabs.push(incoming);
    }
}

fn admit_native(level: MacroSecurity) -> Result<(), String> {
    if level != MacroSecurity::Unguarded {
        return Err(format!(
            "the macro level is {}; native add-ins require unguarded",
            level.key()
        ));
    }
    if !cfg!(target_os = "linux") {
        return Err("recompiled native add-ins in dnacalc require Linux".into());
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

    pub(crate) fn load(
        paths: &[String],
        level: MacroSecurity,
        document: &Document<'_>,
    ) -> Result<Self, String> {
        Self::admit(paths, level)?;
        let (native, office): (Vec<_>, Vec<_>) = paths.iter().filter(|path| !vba_path(path))
            .cloned().partition(|path| native_path(path));
        let office = OfficeAddins::load(&office, level)?;
        let functions = office.functions().clone();
        let mut addins = Self {
            office,
            #[cfg(target_os = "linux")]
            native: None,
            #[cfg(target_os = "linux")]
            rtd: None,
            #[cfg(target_os = "linux")]
            sets: Default::default(),
            functions,
            level,
        };
        for path in native {
            addins.load_native(Path::new(&path), document)?;
        }
        Ok(addins)
    }

    pub(crate) fn functions(&self) -> &CallableTable {
        &self.functions
    }

    pub(crate) fn native_enabled(&self) -> bool {
        cfg!(target_os = "linux") && self.level == MacroSecurity::Unguarded
    }

    pub(crate) fn native_load_note(&self) -> Option<String> {
        if !cfg!(target_os = "linux") {
            return Some("This server loads native add-ins on Linux.".into());
        }
        (!self.native_enabled()).then(|| {
            format!(
                "This server started with macro level {}. Restart it with \
                 dnacalc serve {SERVE_MACRO_LEVEL_FLAG} unguarded to load native add-ins.",
                self.level.label(),
            )
        })
    }

    pub(crate) fn load_native(
        &mut self,
        path: &Path,
        document: &Document<'_>,
    ) -> Result<(), String> {
        admit_native(self.level)?;
        #[cfg(target_os = "linux")]
        {
            use std::{fs, io::Read};

            let real =
                fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
            if !real.is_file() {
                return Err(format!(
                    "{}: expected a regular add-in file",
                    path.display()
                ));
            }
            let mut magic = [0; 4];
            fs::File::open(&real)
                .and_then(|mut file| file.read_exact(&mut magic))
                .map_err(|error| format!("{}: {error}", path.display()))?;
            if &magic[..2] == b"MZ" {
                return Err(format!(
                    "{} is a Windows add-in and must be rebuilt for Linux",
                    path.display()
                ));
            }
            if &magic != b"\x7fELF" {
                return Err(format!(
                    "{} is not a Linux ELF shared library",
                    path.display()
                ));
            }
            let host = match &mut self.native {
                Some(host) => host,
                slot @ None => {
                    let mut host = calc_addin_host::AddinHost::new(document)?;
                    // An add-in's asynchronous returns and its real-time data come back to the
                    // owner thread, as in the desktop application: `poll` takes them.
                    host.enable_async_continuations()?;
                    self.rtd = Some(host.enable_rtd()?);
                    // xlSet from a macro (a command, or a QueueAsMacro callback): taken now, entered
                    // into the workbook by the owner after the macros ran.
                    let sets = self.sets.clone();
                    host.native().set_xl_set_handler(std::rc::Rc::new(
                        move |destination: &calc_host::value::ReferenceLike, value: Option<&calc_host::value::CalcValue>| {
                            sets.borrow_mut().push((destination.clone(), value.cloned()));
                            Ok(())
                        },
                    ))?;
                    slot.insert(host)
                }
            };
            host.load(&real)?;
            let mut functions = self.office.functions().clone();
            if let Err(reason) = host
                .callables_for_policy(self.level)
                .and_then(|native| functions.add_from(&native))
            {
                return match host.unload(&real) {
                    Ok(()) => Err(reason),
                    Err(unload) => Err(format!(
                        "{reason}; unloading {} also failed: {unload}",
                        path.display()
                    )),
                };
            }
            self.functions = functions;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (path, document);
        Ok(())
    }

    pub(crate) fn unload_native(&mut self, path: &Path) -> Result<(), String> {
        admit_native(self.level)?;
        #[cfg(target_os = "linux")]
        {
            let host = self.native.as_mut().ok_or("no native add-ins are loaded")?;
            let outcome = host.unload(path);
            let mut functions = self.office.functions().clone();
            functions.add_from(&host.callables_for_policy(self.level)?)?;
            self.functions = functions;
            outcome?;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = path;
        Ok(())
    }

    /// The native add-ins' RTD client, once a native add-in loaded: what each workbook's RTD
    /// reads connect through.
    pub(crate) fn rtd_connector(&self) -> Option<std::rc::Rc<dyn calc_host::RtdConnector>> {
        #[cfg(target_os = "linux")]
        {
            self.rtd.clone().map(|rtd| rtd as std::rc::Rc<dyn calc_host::RtdConnector>)
        }
        #[cfg(not(target_os = "linux"))]
        None
    }

    /// Whether a native add-in set exists (a native add-in was loaded).
    pub(crate) fn native_loaded(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.native.is_some()
        }
        #[cfg(not(target_os = "linux"))]
        false
    }

    /// Names the workbook's sheets to the native add-ins' C API, the first as the active one: the
    /// workbook their macros and references address.
    pub(crate) fn bind_sheets(&self, sheets: &[(calc_host::value::SheetId, String)]) {
        #[cfg(target_os = "linux")]
        if let Some(host) = &self.native {
            for (id, name) in sheets {
                host.bind_sheet(*id, name);
            }
        }
        let _ = sheets;
    }

    /// Runs the macros the native add-ins' threads queued (Excel-DNA's QueueAsMacro), as Excel runs
    /// them when it is idle, and returns the cells they set with xlSet.
    pub(crate) fn run_queued_macros(&self) -> Result<Vec<CellSet>, String> {
        #[cfg(target_os = "linux")]
        if let Some(host) = &self.native {
            host.native().run_queued_macros()?;
            return Ok(self.sets.borrow_mut().drain(..).collect());
        }
        Ok(Vec::new())
    }

    /// Runs a native add-in's registered command by name (xlcRun), as the person runs a macro.
    pub(crate) fn run_command(&self, name: &str) -> Result<calc_host::value::CalcValue, String> {
        #[cfg(target_os = "linux")]
        if let Some(host) = &self.native {
            return host.run(name, &[]);
        }
        let _ = name;
        Err("no native add-in is loaded".into())
    }

    /// What the native add-ins sent back since the last turn: asynchronous returns, and the RTD
    /// updates (only those an evaluation in progress may see while `evaluating`).
    pub(crate) fn poll(&self, evaluating: bool) -> Polled {
        #[cfg(target_os = "linux")]
        if let Some(host) = &self.native {
            return Polled {
                returns: host.take_async_returns(),
                rtd: host.poll_rtd(evaluating).unwrap_or_default(),
            };
        }
        let _ = evaluating;
        Polled::default()
    }

    pub(crate) fn list(&self) -> AddinList {
        let loaded = self.office.loaded.iter().map(|addin| LoadedAddin {
            path: addin.path.clone(),
            kind: if addin
                .manifest
                .as_ref()
                .is_some_and(|manifest| manifest.task_pane_url.is_some())
            {
                "office-js-pane".into()
            } else {
                "office-js".into()
            },
            functions: addin.functions.clone(),
            notes: Vec::new(),
        });
        #[cfg(target_os = "linux")]
        let loaded = loaded.chain(self.native.iter().flat_map(|host| {
            host.xll_functions()
                .into_iter()
                .map(|(path, functions)| LoadedAddin {
                    path: path.display().to_string(),
                    kind: "xll".into(),
                    functions,
                    notes: Vec::new(),
                })
        }));
        AddinList {
            native: self.native_enabled(),
            native_load_note: self.native_load_note(),
            loaded: loaded.collect(),
            ..Default::default()
        }
    }
}
