//! The add-ins of the desktop program (dc-flud4): the ones a person loads and unloads in the Add-ins window, and
//! the ones `--xll` names. XLLs are in the program's `AddinHost`; a VBA add-in (`.xlam`, `.xla`) is a hidden
//! workbook in the program's runtime. The list is kept per user, so an add-in comes back with the next start.

use calc_addin_host::{AddinHost, RtdClient};
use calc_host_vba::RibbonDocument;
use calc_host::{CallableTable, HostSession, ProjectedValue, ProjectionRequest, automation::HostRuntime};
use calc_host_vba::macro_files::MacroFiles;
use calc_host_vba::{MACRO_STEPS, FileOrigin, Placement, ProjectGrant, VbaAddinFile, VbaAddins, is_vba_addin};
use calc_macro_security::{MacroPolicy, MacroSecurity, VbaPolicy};
use calc_skin::{
    AddinCommand, AddinFeatures, AddinKind, AddinList, AddinOrigin, AddinRoute, AddinSecurity, AddinState, AddinSummary, AddinWay, WorkbookId,
};
use calc_skin_host::{
    AddinChoice, AddinDesk, AddinLoad, AddinLoaded, AddinMacros, AddinProvider, AddinUnloaded, OfficeAddins, RibbonPress, SkinHost,
    LivePress, XllRibbon, file_fingerprint, level_of_changed_file, live_press, ribbon_controls, vba_addin_features,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long an add-in that is unloaded may still be used, before the program gives up and keeps it.
const LEAVING: Duration = Duration::from_secs(10);

/// An add-in's path as the list, its own code and the next start read it: whole, and in Excel's form on Windows.
fn place(path: &Path) -> Result<String, String> {
    let whole = std::fs::canonicalize(path).map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(if cfg!(windows) { calc_host_vba::excel_path(&whole) } else { whole.to_string_lossy().into_owned() })
}

/// Load the VBA add-in at `path` as Excel's Add-ins dialog installs one. Returns its place. With `windows` its code
/// finds Windows paths and stand-ins for Windows' own functions, off Windows.
fn load_vba(
    vba: &mut VbaAddins,
    runtime: &Rc<HostRuntime>,
    path: &Path,
    grant: &ProjectGrant,
    base: &CallableTable,
    windows: bool,
) -> Result<String, String> {
    let place = place(path)?;
    let files = MacroFiles { workbook: Some(Path::new(&place)), windows_compatibility: windows, ..Default::default() }.plan()?;
    let placement = Placement::new_book_in(runtime).with_files(files.open()?);
    let full_name = files.full_name().unwrap_or(&place).to_owned();
    let file = VbaAddinFile {
        key: &place,
        name: &path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        full_name: &full_name,
        bytes: std::fs::read(path).map_err(|why| format!("{}: {why}", path.display()))?,
        function_info: calc_addin_host::function_info_beside(&path.to_string_lossy()),
    };
    vba.load(file, &placement, grant, base, true, MACRO_STEPS)
        .map(drop)
        .map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(place)
}

/// Loads one add-in file that `--xll` names: a VBA add-in into `vba`, or else an XLL into `set`. Naming the file
/// on the command line enables it, so a VBA add-in loads at the level Off too, and then under the Guarded policy.
/// Returns what the add-in's workbook events reported, for the caller to show.
pub(crate) fn load_named(
    set: &mut AddinHost,
    vba: &mut VbaAddins,
    runtime: &Rc<HostRuntime>,
    level: MacroSecurity,
    path: &Path,
    windows: bool,
) -> Result<Vec<String>, String> {
    if !is_vba_addin(&path.to_string_lossy()) {
        set.load(path)?;
        return Ok(Vec::new());
    }
    let grant = ProjectGrant::trust_all("--xll", level.vba_policy().unwrap_or(VbaPolicy::Guarded));
    let place = load_vba(vba, runtime, path, &grant, &CallableTable::default(), windows)?;
    Ok(vba.get(&place).map(|addin| addin.notes().to_vec()).unwrap_or_default())
}

/// One line of the per-user list.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Kept {
    place: String,
    /// Load it when the program starts.
    loaded: bool,
    /// The macro security the person chose for it, and the [`fingerprint`] of the add-in it was chosen for.
    security: Option<MacroSecurity>,
    fingerprint: Option<String>,
    /// The program is loading it. A start that finds this set ended while its code ran.
    trying: bool,
    /// Windows compatibility is on for it (docs/architecture/WINDOWS_COMPATIBILITY.md).
    windows: bool,
}

/// What tells a worksheet function that the person pressed Esc (`xlAbort`). `key` says whether the key is down and whether
/// it was pressed since the last question. A press from before the function began to ask doesn't count.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn escape_watch(key: impl Fn() -> (bool, bool) + 'static, pause: Duration) -> Rc<calc_xll_host::EscapeWatch> {
    let (kept, asked) = (Cell::new(false), Cell::new(None::<Instant>));
    Rc::new(move |keep| {
        let now = Instant::now();
        let goes_on = asked.replace(Some(now)).is_some_and(|before| now.duration_since(before) < pause);
        let (down, pressed) = key();
        let escaped = down || goes_on && (pressed || kept.get());
        kept.set(escaped && keep);
        escaped
    })
}

/// The per-user list of add-ins, `addins.json` in the settings folder.
struct KeptList {
    file: PathBuf,
    addins: Vec<Kept>,
}

impl KeptList {
    /// A list that is not there yet, or that nobody can read, is empty.
    fn read(folder: &Path) -> Self {
        let file = folder.join("addins.json");
        let addins = std::fs::read(&file)
            .ok()
            .and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok())
            .and_then(|list| {
                let flag = |line: &serde_json::Value, name: &str| line[name].as_bool().unwrap_or_default();
                Some(
                    list["addins"]
                        .as_array()?
                        .iter()
                        .filter_map(|line| {
                            Some(Kept {
                                place: line["path"].as_str()?.to_owned(),
                                loaded: flag(line, "loaded"),
                                security: line["security"].as_str().and_then(MacroSecurity::parse),
                                fingerprint: line["sha256"].as_str().map(str::to_owned),
                                trying: flag(line, "loading"),
                                windows: flag(line, "windows"),
                            })
                        })
                        .collect(),
                )
            })
            .unwrap_or_default();
        Self { file, addins }
    }

    fn write(&self) {
        let lines: Vec<_> = self
            .addins
            .iter()
            .map(|kept| {
                serde_json::json!({
                    "path": kept.place, "loaded": kept.loaded, "loading": kept.trying, "windows": kept.windows,
                    "security": kept.security.map(MacroSecurity::key), "sha256": kept.fingerprint,
                })
            })
            .collect();
        let text = serde_json::to_string_pretty(&serde_json::json!({ "addins": lines })).expect("a list of text");
        // Whole or not at all: a program that ends while it writes leaves the list before.
        let next = self.file.with_extension("json.new");
        let written = self
            .file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&next, text))
            .and_then(|()| std::fs::rename(&next, &self.file));
        if let Err(why) = written {
            eprintln!("dna-calc-desktop: the list of add-ins is not stored: {why}");
        }
    }

    fn change(&mut self, place: &str, change: impl FnOnce(&mut Kept)) {
        let index = self.addins.iter().position(|kept| kept.place == place).unwrap_or_else(|| {
            let security = None;
            self.addins.push(Kept { place: place.into(), loaded: false, security, fingerprint: None, trying: false, windows: false });
            self.addins.len() - 1
        });
        let before = self.addins[index].clone();
        change(&mut self.addins[index]);
        if self.addins[index] != before {
            self.write();
        }
    }
}

impl KeptList {
    fn line(&self, id: &str) -> Option<&Kept> {
        self.addins.iter().find(|kept| kept.place == id)
    }

    /// What the person chose for the add-in `id`, or for none.
    fn security(&self, id: &str) -> Option<MacroSecurity> {
        self.line(id)?.security
    }
}

/// The macro security a person can choose for an add-in of this kind. Native code has all the rights of the person who
/// runs it, so nothing can guard it, and an Office Add-in reaches no more than Guarded allows.
fn levels(kind: AddinKind) -> Vec<MacroSecurity> {
    use MacroSecurity::{Guarded, Off, Unguarded};
    match kind {
        AddinKind::Vba => vec![Off, Guarded, Unguarded],
        AddinKind::Xll | AddinKind::Com => vec![Off, Unguarded],
        AddinKind::Office => vec![Off, Guarded],
    }
}

/// What tells one version of an add-in from another: of an Office Add-in all its files, of another its one file. A
/// registered COM add-in has no file here: it is known by its registration.
fn fingerprint(addin: &AddinSummary) -> Result<Option<String>, String> {
    let AddinSummary { id, kind, place, .. } = addin;
    let path = Path::new(place);
    Ok(match kind {
        AddinKind::Com if id.starts_with(COM) => None,
        AddinKind::Office => {
            let files = crate::office::files(path)?;
            let all: Vec<_> = files.iter().map(|(name, file)| format!("{name} {}", file_fingerprint(file))).collect();
            Some(file_fingerprint(all.join("\n").as_bytes()))
        }
        _ => Some(file_fingerprint(&std::fs::read(path).map_err(|why| format!("{place}: {why}"))?)),
    })
}

/// How far an add-in may reach that is about to load, or why it does not load. `kept` is what the person chose for it.
fn admit(load: &AddinLoad<'_>, kept: Option<&Kept>, now: Option<&str>, origin: FileOrigin) -> Result<MacroSecurity, AddinLoaded> {
    let level = admit_at(load, kept, now, origin)?;
    Ok(if load.addin.kind == AddinKind::Office { level.min(MacroSecurity::Guarded) } else { level })
}

fn admit_at(load: &AddinLoad<'_>, kept: Option<&Kept>, now: Option<&str>, origin: FileOrigin) -> Result<MacroSecurity, AddinLoaded> {
    let AddinSummary { kind, label, origin: listed, .. } = load.addin;
    let native = matches!(kind, AddinKind::Xll | AddinKind::Com);
    let needs = if native { MacroSecurity::Unguarded } else { MacroSecurity::Guarded };
    let blocked = origin.block().map(|block| block.origin_description());
    let rights = match kind {
        AddinKind::Xll => "An XLL is a program: it runs with all your rights.",
        AddinKind::Com => "A COM add-in is a program: it runs with all your rights.",
        AddinKind::Vba => "It will run guarded: its code cannot reach your files, settings or other programs.",
        AddinKind::Office => "The add-in can read and change your workbook, but it reaches neither your files nor the network.",
    };
    let held = |why: String| {
        let space = if why.is_empty() { "" } else { " " };
        Err(AddinLoaded::Held(format!("{why}{space}{rights} Load it only if you trust where it came from.")))
    };
    if load.policy.pinned().is_some() {
        let level = load.policy.level();
        return match blocked {
            _ if level < needs && native => Err(AddinLoaded::Failed(format!(
                "{rights} This program was started with macro security {}, so it cannot load one.", level.label()
            ))),
            _ if level < needs => Err(AddinLoaded::Failed("This program was started with macros switched off.".into())),
            Some(blocked) if !load.approved && (native || level == MacroSecurity::Guarded) => held(format!("{blocked}.")),
            _ => Ok(level),
        };
    }
    let default = load.policy.default_level();
    let stored = kept.and_then(|kept| kept.security);
    let (own, changed) = match kind {
        AddinKind::Com => (stored, None),
        _ => {
            // The default does not load a file from the internet or the network, so no older choice does either.
            let undecided = if blocked.is_some() { MacroSecurity::Off } else { default };
            level_of_changed_file(stored, kept.and_then(|kept| kept.fingerprint.as_deref()), now.unwrap_or_default(), undecided)
        }
    };
    match own {
        Some(MacroSecurity::Off) => {
            return Err(AddinLoaded::Failed(format!("Macro security is Off for {label}. Choose another level for it to load it.")));
        }
        Some(level) => return Ok(level),
        None => {}
    }
    if load.approved {
        // Naming an add-in on the command line approves it for the run, at the default.
        return Ok(if *listed == AddinOrigin::Startup { default.max(needs) } else { needs });
    }
    if let Some(before) = changed {
        return held(format!("The file of {label} has changed since you chose {} for it.", before.label()));
    }
    match blocked {
        Some(blocked) => held(format!("{blocked}.")),
        None if default < needs && native => held(String::new()),
        None => Ok(default.max(needs)),
    }
}

/// Which registered COM add-ins may load: ones the person decided about, or else as the default says.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum ComAdmission {
    /// The program was started with a macro security that allows none.
    Nothing,
    /// All of them except `except`, or with `others` false only those.
    Chosen { others: bool, except: Vec<String> },
}

/// Before the person's list is read: only the COM add-ins that a loaded XLL brings itself.
pub(crate) fn com_admission_at_start(policy: MacroPolicy) -> ComAdmission {
    match policy.pinned() {
        Some(_) if policy.level() != MacroSecurity::Unguarded => ComAdmission::Nothing,
        _ => ComAdmission::Chosen { others: false, except: Vec::new() },
    }
}

/// What the window's program does for its add-ins.
pub(crate) trait AddinProgram {
    fn native(&self) -> &RefCell<AddinHost>;
    /// The program's file dialog.
    fn choose_file(&self) -> Result<Option<PathBuf>, String>;
    /// Give the open workbooks, and those opened from now on, this table.
    fn publish(&self, functions: CallableTable) -> Result<(), String>;
    /// Call `with` with each workbook that has a window, when nothing else holds it.
    fn with_workbook(&self, with: &mut dyn FnMut(&mut HostSession));
    /// Call `with` with what serves each window's page, the one the person works in last, when nothing else holds it.
    fn with_page(&self, with: &mut dyn FnMut(&SkinHost));
    /// The default macro security, or the level the program was started with.
    fn macro_policy(&self) -> MacroPolicy;
    /// Connect or disconnect a registered COM add-in.
    fn connect_com(&self, progid: &str, connect: bool) -> Result<(), String>;
    /// The person used a control of the ribbon of a registered COM add-in.
    fn press_com(&self, progid: &str, press: &RibbonPress) -> Result<(), String>;
    /// Run a command of the native add-in `addin` on `workbook`.
    fn run_command(&self, addin: &str, command: &str, workbook: WorkbookId) -> Result<(), String>;
    /// Unload the native add-in at `path`. Its closing code may still use the workbook.
    fn unload(&self, path: &Path) -> Result<(), String> {
        self.native().try_borrow_mut().map_err(|_| BUSY.to_owned())?.unload(path)
    }
    /// The native add-in `addin` is unloaded.
    fn forget(&self, addin: &str);
    /// Whether a macro or an event holds a workbook now, so that [`Self::publish`] has to wait.
    fn holds_workbook(&self) -> bool {
        false
    }
}

/// [`AddinProgram::run_command`] on the workbook of `host`, whose sheets the add-ins' C API already knows. The
/// command writes through that C API and shows panes; Windows runs an XLL's commands through its object model.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn run_on(
    native: &RefCell<AddinHost>,
    macros: &AddinMacros,
    host: &SkinHost,
    addin: &str,
    command: &str,
    workbook: WorkbookId,
) -> Result<(), String> {
    if host.workbook() != workbook {
        return Err("The workbook it was asked for is closed.".into());
    }
    let native = native.try_borrow().map_err(|_| BUSY)?;
    macros.run(host, Some(addin), command, |workbook| {
        let before = native.native().set_macro_workbook(Some(workbook));
        let ran = native.run(command, &[]);
        native.native().set_macro_workbook(before);
        ran.map(drop)
    })
}

/// [`AddinProgram::unload`] with the workbook of `host` for its closing code, when nothing else holds it.
#[cfg(not(windows))]
pub(crate) fn unload_on(native: &RefCell<AddinHost>, macros: &AddinMacros, host: &SkinHost, path: &Path) -> Result<(), String> {
    let mut ended = None;
    let _ = macros.run(host, Some(&path.to_string_lossy()), "unloading an add-in", |workbook| {
        let mut native = native.try_borrow_mut().map_err(|_| BUSY)?;
        let before = native.native().set_macro_workbook(Some(workbook));
        ended = Some(native.unload(path));
        native.native().set_macro_workbook(before);
        Ok(())
    });
    // Without a workbook, as while a macro waits, it closes all the same.
    match ended {
        Some(ended) => ended,
        None => native.try_borrow_mut().map_err(|_| BUSY.to_owned())?.unload(path),
    }
}

/// Close the COM add-ins of `list` while there is still a workbook, when the program ends: their `OnDisconnection` may save
/// settings or change the workbook.
#[cfg(not(windows))]
pub(crate) fn close_com_addins(native: &RefCell<AddinHost>, macros: &AddinMacros, host: &SkinHost, list: &AddinList) {
    for addin in list.addins.iter().filter(|addin| addin.kind == AddinKind::Com && addin.state == AddinState::Loaded) {
        if let Err(why) = unload_on(native, macros, host, Path::new(&addin.id)) {
            eprintln!("dna-calc-desktop: {}: {why}", addin.id);
        }
    }
}

/// Run a command while an event waits for it, as `WorkbookBeforeSave` does ([`AddinMacros::runs_at_once`]).
#[cfg(not(windows))]
pub(crate) fn run_now(native: &RefCell<AddinHost>, command: &str, workbook: Rc<dyn calc_host::c_api_macros::MacroWorkbook>) -> Result<(), String> {
    let native = native.try_borrow().map_err(|_| BUSY)?;
    let before = native.native().set_macro_workbook(Some(workbook));
    let ran = native.run(command, &[]);
    native.native().set_macro_workbook(before);
    ran.map(drop)
}

/// Run the macros that the add-ins' threads queued, each add-in's in its own name: it may show its panes, and listen to
/// events. Whether they changed what the add-ins have registered, as xlOil does when a Python file is saved: then
/// [`Addins::registered_again`].
#[cfg(not(windows))]
pub(crate) fn run_queued(native: &AddinHost, macros: &AddinMacros, host: &SkinHost) -> bool {
    let before = registered(native);
    native.run_queued_macros(|path, run| {
        let ran = macros.run(host, Some(&path.to_string_lossy()), "an add-in's macro", |workbook| {
            let before = native.native().set_macro_workbook(Some(workbook));
            let ran = run();
            native.native().set_macro_workbook(before);
            ran
        });
        if let Err(why) = ran {
            eprintln!("dna-calc-desktop: a macro of {} failed: {why}", path.display());
        }
    });
    registered(native) != before
}

/// What the XLLs have registered, to see whether it changed.
#[cfg(not(windows))]
fn registered(native: &AddinHost) -> Vec<(u64, String)> {
    native.registrations().into_iter().map(|one| (one.id, one.name)).collect()
}

/// What the XLL at `path` gives a workbook, and its commands, which the Add-ins window runs.
fn xll_features(set: &AddinHost, path: &Path) -> AddinFeatures {
    let own = |all: Vec<(PathBuf, Vec<String>)>| {
        all.into_iter().find(|(held, _)| held == path).map(|(_, names)| names).unwrap_or_default()
    };
    AddinFeatures::of(own(set.xll_functions()), false).with_commands(own(set.xll_commands()))
}

pub(crate) struct Addins {
    pub(crate) desk: Rc<AddinDesk>,
    runtime: Rc<HostRuntime>,
    vba: RefCell<VbaAddins>,
    pub(crate) office: RefCell<OfficeAddins>,
    kept: RefCell<KeptList>,
    /// The open workbooks still have to get the add-ins' functions: a macro or an event held one.
    publish_waits: Cell<bool>,
    /// An add-in loads because a program asked with `Application.RegisterXLL`.
    registering: Cell<bool>,
    /// A debugger may end the program while an add-in loads, which says nothing against the add-in.
    pub(crate) debugging: Cell<bool>,
    /// The XLLs whose functions are withdrawn, and since when.
    leaving: RefCell<BTreeMap<String, Instant>>,
    /// What the XLLs have on the ribbon, by id.
    ribbons: RefCell<BTreeMap<String, XllRibbon>>,
    /// The ribbons of the VBA add-ins as the page shows them, each with its revision.
    vba_ribbons: RefCell<BTreeMap<String, (u64, RibbonDocument)>>,
    /// The host's revision of them when they were last shown.
    ribbons_shown: Cell<u64>,
    /// What the COM add-ins that XLLs brought have on the ribbon, and whether the page still has to get it.
    xll_com: RefCell<Vec<XllComRibbon>>,
    xll_com_waits: Cell<bool>,
    /// The XLLs that have such a ribbon on the page.
    xll_com_shown: RefCell<BTreeSet<String>>,
}

/// The ribbon of a COM add-in that an XLL brought, as PyXLL and Excel-DNA do. It belongs to the XLL's entry on the list.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct XllComRibbon {
    pub(crate) file: PathBuf,
    pub(crate) progid: String,
    pub(crate) ribbon: RibbonDocument,
    /// What its callbacks failed at.
    pub(crate) wrong: Vec<String>,
}

impl XllComRibbon {
    fn is_of(&self, addin: &AddinSummary) -> bool {
        addin.kind == AddinKind::Xll && place(&self.file).is_ok_and(|file| file.eq_ignore_ascii_case(&addin.place))
    }

    /// A press names the COM add-in before the control.
    fn controls(&self) -> Vec<calc_skin::ContributedControl> {
        ribbon_controls(&self.ribbon, &|id| format!("{COM}{}:{id}", self.progid))
    }
}

/// The mark of a COM add-in's id on the list and in `addins.json`. A file's is its path.
const COM: &str = "com:";

fn routes(com: bool) -> Vec<AddinRoute> {
    let refused = |reason: &str| AddinWay::Refused { reason: reason.into() };
    vec![
        AddinRoute { kind: AddinKind::Xll, way: AddinWay::Browse },
        AddinRoute { kind: AddinKind::Vba, way: AddinWay::Browse },
        AddinRoute {
            kind: AddinKind::Com,
            way: if com {
                AddinWay::Listed
            } else if cfg!(target_os = "linux") {
                AddinWay::Browse
            } else if cfg!(not(windows)) {
                refused("COM add-ins need Windows or Linux.")
            } else {
                refused("COM add-ins run with all your rights, and this program was started with a macro security that allows none.")
            },
        },
        AddinRoute { kind: AddinKind::Office, way: AddinWay::Browse },
    ]
}

fn summary(kind: AddinKind, place: &str, origin: AddinOrigin, state: AddinState) -> AddinSummary {
    let mut parts = place.rsplit(['\\', '/']);
    let file = parts.next().unwrap_or(place);
    // Every manifest has the same name, so its folder says which add-in it is.
    let name = parts.next().filter(|_| file.starts_with("manifest.")).unwrap_or(file);
    AddinSummary {
        id: place.into(),
        kind,
        label: name.rsplit_once('.').map_or(name, |(stem, _)| stem).into(),
        state,
        origin,
        place: place.into(),
        features: AddinFeatures::default(),
        approval: None,
        error: None,
        notes: Vec::new(),
        windows_compatibility: match kind {
            AddinKind::Vba => cfg!(not(windows)),
            AddinKind::Xll | AddinKind::Com => cfg!(target_os = "linux"),
            AddinKind::Office => false,
        }
        .then_some(false),
        security: None,
    }
}

/// Whether an add-in of `kind` is a file that the person chooses. On Windows its registry says where the COM add-ins are.
fn from_file(kind: AddinKind) -> bool {
    kind != AddinKind::Com || cfg!(target_os = "linux")
}

/// `addin` with Windows compatibility turned on or off, where that choice exists.
fn understood(addin: AddinSummary, on: bool) -> AddinSummary {
    AddinSummary { windows_compatibility: addin.windows_compatibility.map(|_| on), ..addin }
}

/// `addin` with its own macro security, which the person can change while nothing pins it.
fn secured(addin: AddinSummary, own: Option<MacroSecurity>, policy: MacroPolicy) -> AddinSummary {
    let security = policy.pinned().is_none().then(|| AddinSecurity { own, levels: levels(addin.kind), default: None });
    AddinSummary { security, ..addin }
}

/// One registered COM add-in, as the object model's collection holds it.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct ComEntry {
    pub(crate) progid: String,
    pub(crate) name: String,
    pub(crate) connected: bool,
    pub(crate) error: Option<String>,
}

impl Addins {
    /// The program's add-ins at its start: what `--xll` loaded, and the person's list from `folder` when
    /// `restore`. The listed ones load at the first [`Self::serve`]s.
    pub(crate) fn new(
        runtime: Rc<HostRuntime>,
        set: &AddinHost,
        vba: VbaAddins,
        folder: &Path,
        restore: bool,
        policy: MacroPolicy,
    ) -> Self {
        let desk = AddinDesk::new(routes(cfg!(windows) && com_admission_at_start(policy) != ComAdmission::Nothing));
        let named = |kind, place: &str, features| AddinSummary {
            features,
            ..summary(kind, place, AddinOrigin::Startup, AddinState::Loaded)
        };
        for path in set.xlls() {
            let place = place(path).unwrap_or_else(|_| path.to_string_lossy().into_owned());
            desk.set(named(AddinKind::Xll, &place, xll_features(set, path)));
            desk.loads_at(&place, MacroSecurity::Unguarded);
        }
        for addin in vba.iter() {
            desk.set(AddinSummary {
                notes: addin.notes().to_vec(),
                ..named(AddinKind::Vba, addin.key(), vba_addin_features(addin))
            });
            desk.loads_at(addin.key(), policy.level().max(MacroSecurity::Guarded));
        }
        let mut kept = KeptList::read(folder);
        let listed: Vec<_> = desk.list().addins.into_iter().map(|addin| addin.id).collect();
        let on_list = |line: &&mut Kept| restore && !line.place.starts_with(COM) && !listed.contains(&line.place);
        for line in kept.addins.iter_mut().filter(on_list) {
            let Some(kind) = crate::office::kind(&line.place) else { continue };
            let entry = understood(summary(kind, &line.place, AddinOrigin::File, AddinState::NotLoaded), line.windows);
            let mut entry = secured(entry, line.security, policy);
            if std::mem::take(&mut line.trying) {
                // It took the program down. The person can try it again, and it stays on the list.
                line.loaded = false;
                entry.state = AddinState::Failed;
                entry.error =
                    Some("DNA Calc ended while it was loading this add-in, so it did not load it again.".into());
            }
            desk.set(entry);
            if line.loaded {
                let load = AddinCommand::Load { id: line.place.clone(), approved: false };
                desk.ask(load, policy).expect("it was just listed");
            }
        }
        let office = RefCell::new(crate::office::addins());
        Self {
            desk,
            runtime,
            vba: RefCell::new(vba),
            office,
            kept: RefCell::new(kept),
            publish_waits: Cell::default(),
            registering: Cell::default(),
            debugging: Cell::default(),
            leaving: RefCell::default(),
            ribbons: RefCell::default(),
            vba_ribbons: RefCell::default(),
            ribbons_shown: Cell::default(),
            xll_com: RefCell::default(),
            xll_com_waits: Cell::default(),
            xll_com_shown: RefCell::default(),
        }
    }

    /// An add-in of the command line did not load: the Add-ins window says why, and the person can try it again.
    pub(crate) fn failed_at_start(&self, path: &Path, why: &str) {
        let place = place(path).unwrap_or_else(|_| path.to_string_lossy().into_owned());
        let kind = crate::office::kind(&place).unwrap_or(AddinKind::Xll);
        self.desk.set(AddinSummary { error: Some(why.to_owned()), ..summary(kind, &place, AddinOrigin::Startup, AddinState::Failed) });
    }

    /// Load the add-in that `--addin` names, of any kind, at the first [`Self::serve`]s. Naming it on the command line is the
    /// person's approval, and it does not join their list. `windows` turns Windows compatibility on for it.
    pub(crate) fn load_for_this_run(&self, path: &Path, windows: bool, policy: MacroPolicy) -> Result<(), String> {
        let place = place(path)?;
        let kind = crate::office::kind(&place).filter(|kind| from_file(*kind));
        let kind = kind.ok_or_else(|| format!("{} is not an add-in file", path.display()))?;
        if self.desk.list().addins.iter().any(|addin| addin.id == place && addin.state != AddinState::NotLoaded) {
            // The person's list loads it already.
            return Ok(());
        }
        self.desk.set(understood(summary(kind, &place, AddinOrigin::Startup, AddinState::NotLoaded), windows));
        self.desk.ask(AddinCommand::Load { id: place, approved: true }, policy)
    }

    /// `Application.RegisterXLL`: loads the XLL at `path` for as long as the program runs, when its macro security allows
    /// that without asking: the person's own choice for it, or else the default, as for one that they browse to. Whether
    /// it is loaded then. If not, the Add-ins window says why, and there the person can allow it.
    pub(crate) fn register_xll(&self, path: &Path, program: &dyn AddinProgram) -> Result<bool, String> {
        // As in Excel, a file that is not there or is no XLL is no error.
        let Ok(place) = place(path) else { return Ok(false) };
        if crate::office::kind(&place) != Some(AddinKind::Xll) {
            return Ok(false);
        }
        let policy = program.macro_policy();
        if !self.desk.list().addins.iter().any(|addin| addin.id == place) {
            let addin = understood(summary(AddinKind::Xll, &place, AddinOrigin::File, AddinState::NotLoaded), false);
            let own = self.kept.borrow().security(&place);
            self.desk.set(secured(addin, own, policy));
        }
        let before = self.registering.replace(true);
        let loaded = self.desk.load_now(&place, policy, &mut Provider { addins: self, program });
        self.registering.set(before);
        loaded
    }

    /// Carry out the next thing the person asked for. The caller holds nothing of a workbook, and no macro waits.
    pub(crate) fn serve(&self, program: &dyn AddinProgram) -> bool {
        if self.publish_waits.take() && let Err(why) = self.publish(program) {
            eprintln!("dna-calc-desktop: the workbooks have not got the functions of an add-in: {why}");
        }
        let served = self.desk.waits() && self.desk.serve(&mut Provider { addins: self, program });
        self.show_ribbons(program);
        self.show_vba_ribbons();
        served
    }

    /// Give the page what the VBA add-ins have on the ribbon, where that changed.
    fn show_vba_ribbons(&self) {
        let vba = self.vba.borrow();
        let mut shown = self.vba_ribbons.borrow_mut();
        shown.retain(|place, _| vba.get(place).is_some());
        for addin in vba.iter().filter(|addin| addin.addin().has_ribbon()) {
            let revision = addin.addin().ribbon_revision();
            if shown.get(addin.key()).is_some_and(|shown| shown.0 == revision) {
                continue;
            }
            let Some((ribbon, wrong)) = addin.addin().ribbon_snapshot() else { continue };
            if !wrong.is_empty() {
                self.desk.report(addin.key(), format!("Ribbon: {}", wrong.join("; ")));
            }
            self.desk.set_ribbon(addin.key(), ribbon_controls(&ribbon, &str::to_owned));
            shown.insert(addin.key().to_owned(), (revision, ribbon));
        }
    }

    /// Give the page what the XLLs have on the ribbon, when that changed.
    fn show_ribbons(&self, program: &dyn AddinProgram) {
        let Ok(native) = program.native().try_borrow() else { return };
        let revision = native.native().ribbon_revision();
        if self.ribbons_shown.replace(revision) == revision && !self.xll_com_waits.get() {
            return;
        }
        let com = self.xll_com.borrow();
        let mut found = 0;
        let mut ribbons = self.ribbons.borrow_mut();
        ribbons.retain(|place, _| native.xlls().iter().any(|held| held == Path::new(place)));
        for addin in self.desk.list().addins.into_iter().filter(|addin| matches!(addin.kind, AddinKind::Xll | AddinKind::Com)) {
            let texts = native.native().ribbon(native.code_of(Path::new(&addin.place)));
            let from_com: Vec<_> = com.iter().filter(|one| one.is_of(&addin)).collect();
            found += from_com.len();
            let had = self.xll_com_shown.borrow_mut().remove(&addin.id);
            if !from_com.is_empty() {
                self.xll_com_shown.borrow_mut().insert(addin.id.clone());
            }
            if texts.is_empty() && from_com.is_empty() && !had && !ribbons.contains_key(&addin.id) {
                continue;
            }
            for one in from_com.iter().filter(|one| !one.wrong.is_empty()) {
                self.desk.report(&addin.id, format!("Ribbon: {}", one.wrong.join("; ")));
            }
            let mut controls = Vec::new();
            if !texts.is_empty() || ribbons.contains_key(&addin.id) {
                let ribbon = ribbons.entry(addin.id.clone()).or_default();
                if let Err(why) = ribbon.show(texts) {
                    self.desk.report(&addin.id, why);
                }
                controls = ribbon.controls();
            }
            controls.extend(from_com.iter().flat_map(|one| one.controls()));
            self.desk.set_ribbon(&addin.id, controls);
        }
        // An XLL can come on the list after its COM add-in has connected.
        self.xll_com_waits.set(found < com.len());
    }

    /// What the COM add-ins that XLLs brought have on the ribbon now, all of them.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn set_xll_com_ribbons(&self, ribbons: Vec<XllComRibbon>) {
        if !(ribbons.is_empty() && self.xll_com.borrow().is_empty()) {
            self.xll_com.replace(ribbons);
            self.xll_com_waits.set(true);
        }
    }

    /// Which COM add-ins may load now.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn com_admission(&self, policy: MacroPolicy) -> ComAdmission {
        let level = policy.level();
        if policy.pinned().is_some() {
            return match level {
                MacroSecurity::Unguarded => ComAdmission::Chosen { others: true, except: Vec::new() },
                _ => ComAdmission::Nothing,
            };
        }
        let others = policy.default_level() == MacroSecurity::Unguarded;
        let kept = self.kept.borrow();
        let except = kept.addins.iter().filter_map(|line| {
            let progid = line.place.strip_prefix(COM)?;
            (line.security.is_some_and(|own| (own == MacroSecurity::Unguarded) != others)).then(|| progid.to_owned())
        });
        ComAdmission::Chosen { others, except: except.collect() }
    }

    /// Show the COM add-ins the object model holds now, or none when the program was started without them.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn list_com(&self, entries: Option<Vec<ComEntry>>, policy: MacroPolicy) {
        self.desk.set_routes(routes(entries.is_some()));
        let entries = entries.unwrap_or_default();
        let ids: Vec<_> = entries.iter().map(|entry| format!("{COM}{}", entry.progid)).collect();
        self.desk.keep(|addin| addin.kind != AddinKind::Com || ids.contains(&addin.id));
        let shown = self.desk.list().addins;
        for (entry, id) in entries.into_iter().zip(ids) {
            // What the person just asked for has its own answer coming.
            let held = shown.iter().find(|addin| addin.id == id);
            if held.is_some_and(|addin| matches!(addin.state, AddinState::Loading | AddinState::Unloading)) {
                continue;
            }
            let approval = held.and_then(|addin| addin.approval.clone()).filter(|_| !entry.connected);
            let state = match approval {
                _ if entry.connected => AddinState::Loaded,
                Some(_) => AddinState::Held,
                None => AddinState::NotLoaded,
            };
            let own = self.kept.borrow().security(&id);
            let error = entry.error.or_else(|| held.and_then(|addin| addin.error.clone()));
            let addin = secured(summary(AddinKind::Com, &entry.progid, AddinOrigin::Registered, state), own, policy);
            let label = if entry.name.is_empty() { entry.progid } else { entry.name };
            self.desk.set(AddinSummary { id, label, error, approval, ..addin });
        }
    }

    /// What the COM add-in `progid` has on the ribbon.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn show_com_ribbon(&self, progid: &str, ribbon: &RibbonDocument, wrong: &[String]) {
        let id = format!("{COM}{progid}");
        if !wrong.is_empty() {
            self.desk.report(&id, format!("Ribbon: {}", wrong.join("; ")));
        }
        self.desk.set_ribbon(&id, ribbon_controls(ribbon, &str::to_owned));
    }

    /// Keep the person's level for an add-in, for the version of it that `now` tells from others.
    fn choose_level(&self, id: &str, own: Option<MacroSecurity>, now: Option<String>) {
        self.kept.borrow_mut().change(id, |kept| {
            kept.security = own;
            kept.fingerprint = own.and(now);
            // Off now is Off at the next start.
            kept.loaded &= own != Some(MacroSecurity::Off);
        });
        self.desk.has_level(id, own);
    }

    /// The functions of the XLLs and the Office Add-ins.
    fn beside_vba(&self, program: &dyn AddinProgram) -> Result<CallableTable, String> {
        let mut functions = program.native().try_borrow().map_err(|_| BUSY)?.callables()?;
        self.office.borrow().add_to(&mut functions);
        Ok(functions)
    }

    /// Every add-in's functions: the XLLs', the Office Add-ins' and the VBA add-ins'.
    fn functions(&self, program: &dyn AddinProgram) -> Result<CallableTable, String> {
        self.vba.borrow().functions(&self.beside_vba(program)?)
    }

    /// Gives the open workbooks the functions of the add-ins, at the next [`Self::serve`] when one is held.
    fn publish(&self, program: &dyn AddinProgram) -> Result<(), String> {
        if program.holds_workbook() {
            self.publish_waits.set(true);
            return Ok(());
        }
        program.publish(self.functions(program)?)
    }

    /// Give the workbooks and the list what the XLLs have registered since they were loaded.
    pub(crate) fn registered_again(&self, program: &dyn AddinProgram) -> Result<(), String> {
        for addin in self.desk.list().addins {
            if matches!(addin.kind, AddinKind::Xll | AddinKind::Com) && addin.state == AddinState::Loaded {
                let native = program.native().try_borrow().map_err(|_| BUSY)?;
                let features = xll_features(&native, Path::new(&addin.place));
                drop(native);
                self.desk.set(AddinSummary { features, ..addin });
            }
        }
        self.publish(program)
    }
}

const BUSY: &str = "DNA Calc is busy with another add-in. Try again.";

/// Let the topics go that no formula of `session` reads any more, as after a formula was cleared. Their server hears it at the
/// next poll, and the next call forgets them.
pub(crate) fn release_unread(rtd: &RtdClient, session: &mut HostSession) -> Result<(), String> {
    if session.has_pending_calculation() || !session.host().pending_async().is_empty() || rtd.has_pending_inputs() {
        return Ok(());
    }
    for (topic, lease) in rtd.take_unread(&|topic, lease| session.host().reads_rtd_topic(topic, lease)) {
        session.retire_rtd(topic, lease);
    }
    let cells = rtd.callers().into_iter().collect();
    let page = calc_host::project(session.host(), &ProjectionRequest { cells }).map_err(|why| why.to_string())?;
    for cell in page.cells() {
        let (mut invocations, mut leases) = (BTreeSet::new(), BTreeSet::new());
        if let ProjectedValue::Calculated { calculation, .. } = cell.value() {
            let Some(stamp) = calculation.stamp() else { continue };
            invocations.extend(stamp.reads.invocations.iter().map(|call| call.runtime));
            leases.extend(stamp.reads.external_inputs.iter().map(|read| read.lease));
        }
        rtd.keep_reads(cell.at(), &invocations, &leases)?;
    }
    Ok(())
}

struct Provider<'a> {
    addins: &'a Addins,
    program: &'a dyn AddinProgram,
}

impl Provider<'_> {
    fn load_vba(&mut self, load: &AddinLoad<'_>, level: MacroSecurity) -> AddinLoaded {
        let grant = ProjectGrant::trust_all("the add-in's macro security", level.vba_policy().unwrap_or(VbaPolicy::Guarded));
        let place = &load.addin.place;
        let loaded = (|| {
            let base = self.addins.beside_vba(self.program)?;
            let windows = load.addin.windows_compatibility == Some(true);
            load_vba(&mut self.addins.vba.borrow_mut(), &self.addins.runtime, Path::new(place), &grant, &base, windows)
        })();
        if let Err(why) = loaded {
            return AddinLoaded::Failed(why);
        }
        if let Err(why) = self.addins.publish(self.program) {
            // No workbook has its functions, so nothing is left of it.
            let _ = self.addins.vba.borrow_mut().unload(place);
            return AddinLoaded::Failed(why);
        }
        let vba = self.addins.vba.borrow();
        let addin = vba.get(place).expect("it was just loaded");
        let mut notes = addin.notes().to_vec();
        if grant.policy() == VbaPolicy::Guarded {
            notes.push("It runs guarded: its code cannot reach your files, settings or other programs.".into());
        }
        AddinLoaded::Loaded { features: vba_addin_features(addin), notes }
    }

    fn load_native(&mut self, load: &AddinLoad<'_>) -> AddinLoaded {
        let path = Path::new(&load.addin.place);
        let loaded = match self.program.native().try_borrow_mut() {
            #[cfg(target_os = "linux")]
            Ok(mut set) if load.addin.windows_compatibility == Some(true) => set.load_compatibly(path),
            Ok(mut set) => set.load(path).map(|()| Vec::new()),
            Err(_) => Err(BUSY.into()),
        };
        let notes = match loaded {
            Ok(notes) => notes,
            Err(why) => return AddinLoaded::Failed(why),
        };
        if let Err(why) = self.addins.publish(self.program) {
            let unloaded = self.program.native().try_borrow_mut().map_err(|_| BUSY.to_owned())
                .and_then(|mut set| set.unload(path));
            return AddinLoaded::Failed(match unloaded {
                Ok(()) => why,
                Err(also) => format!("{why} It could not be unloaded either: {also}"),
            });
        }
        let features = self.program.native().try_borrow().map(|set| xll_features(&set, path)).unwrap_or_default();
        AddinLoaded::Loaded { features, notes }
    }

    /// An Office Add-in runs in an engine without files or a network, and its pages in a frame of the page, so
    /// Guarded admits it.
    fn load_office(&mut self, load: &AddinLoad<'_>) -> AddinLoaded {
        let id = &load.addin.id;
        let loaded = crate::office::files(Path::new(&load.addin.place)).and_then(|files| {
            let beside = self.addins.beside_vba(self.program)?;
            self.addins.office.borrow_mut().load_files(id, files, beside)
        });
        let gives = match loaded {
            Ok(gives) => gives,
            Err(why) => return AddinLoaded::Failed(why),
        };
        if let Err(why) = self.addins.publish(self.program) {
            // No workbook has its functions, so nothing is left of it.
            drop(self.addins.office.borrow_mut().take(id));
            return AddinLoaded::Failed(why);
        }
        self.addins.desk.set_ribbon(id, gives.ribbon);
        AddinLoaded::Loaded { features: AddinFeatures::of(gives.functions, false).with_commands(gives.commands), notes: gives.notes }
    }

    /// The panes close first, then the functions leave the workbooks, and then the scripts end.
    fn unload_office(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        let Some(taken) = self.addins.office.borrow_mut().take(&addin.id) else {
            return AddinUnloaded::Refused("The add-in is not loaded.".into());
        };
        self.program.with_page(&mut |page| {
            page.unload_provider(&addin.id);
        });
        let notes = self.addins.publish(self.program).err().into_iter().collect();
        drop(taken);
        AddinUnloaded::Unloaded { notes }
    }

    /// An XLL ends in two steps. Its functions leave the workbooks first, whose cells then calculate without
    /// them; that ends its unfinished asynchronous calls and its live data. Then its code goes.
    fn unload_native(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        let path = Path::new(&addin.place);
        let withdraw = |withdrawn| {
            self.program.native().try_borrow().map_err(|_| BUSY.to_owned())?.withdraw(path, withdrawn)?;
            self.addins.publish(self.program)
        };
        let since = self.addins.leaving.borrow().get(&addin.id).copied();
        let Some(since) = since else {
            if let Err(why) = withdraw(true) {
                return AddinUnloaded::Refused(why);
            }
            self.addins.leaving.borrow_mut().insert(addin.id.clone(), Instant::now());
            return AddinUnloaded::InUse;
        };
        let Ok(set) = self.program.native().try_borrow() else { return AddinUnloaded::InUse };
        let used = set.in_use(path);
        let ended = match used {
            Ok(true) if since.elapsed() < LEAVING => {
                if let Some(rtd) = set.rtd() {
                    let mut released = Ok(());
                    self.program.with_workbook(&mut |session| released = release_unread(rtd, session));
                    if let Err(why) = released {
                        eprintln!("dna-calc-desktop: live data of {}: {why}", addin.label);
                    }
                }
                return AddinUnloaded::InUse;
            }
            Ok(true) => Err(
                "Formulas still use live data (RTD) or wait for this add-in. Clear them, then unload it again."
                    .to_owned(),
            ),
            Ok(false) => {
                drop(set);
                self.program.unload(path)
            }
            Err(why) => Err(why),
        };
        let gone = self.program.native().try_borrow().is_ok_and(|set| !set.xlls().iter().any(|held| held == path));
        if gone {
            self.program.forget(&addin.id);
            // Its panes go with it, also those that its closing code left open.
            self.program.with_page(&mut |page| {
                page.unload_provider(&addin.id);
            });
        }
        self.addins.leaving.borrow_mut().remove(&addin.id);
        match ended {
            Ok(()) => AddinUnloaded::Unloaded { notes: Vec::new() },
            // Its closing code reported a failure, and it is gone all the same.
            Err(why) if gone => AddinUnloaded::Unloaded { notes: vec![why] },
            Err(why) => {
                let again = withdraw(false).err().map(|also| format!(" {also}")).unwrap_or_default();
                AddinUnloaded::Refused(format!("{why}{again}"))
            }
        }
    }

    fn unload_vba(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        let ended = match self.addins.vba.borrow_mut().unload(&addin.place) {
            Ok(ended) => ended,
            Err(why) => return AddinUnloaded::Refused(why),
        };
        let mut notes = ended.notes().to_vec();
        notes.extend(self.addins.publish(self.program).err());
        AddinUnloaded::Unloaded { notes }
    }
}

impl AddinProvider for Provider<'_> {
    fn browse(&mut self) -> Result<Option<AddinSummary>, String> {
        let Some(path) = self.program.choose_file()? else { return Ok(None) };
        let place = place(&path)?;
        let kind = crate::office::kind(&place).filter(|kind| from_file(*kind)).ok_or_else(|| {
            format!(
                "{} is not an add-in file. Choose a file that ends in {}.xlam or .xla, or an Office Add-in's .zip or manifest.",
                path.display(),
                match () {
                    () if cfg!(windows) => ".xll, ",
                    () if cfg!(target_os = "linux") => ".xll, .so, .dll, ",
                    () => ".xll, .so, ",
                }
            )
        })?;
        let own = self.addins.kept.borrow().security(&place);
        Ok(Some(secured(summary(kind, &place, AddinOrigin::File, AddinState::NotLoaded), own, self.program.macro_policy())))
    }

    fn load(&mut self, load: AddinLoad<'_>) -> AddinLoaded {
        let addin = load.addin;
        let (com, file) = (addin.id.strip_prefix(COM), addin.origin == AddinOrigin::File);
        // Loading it for a program that asked is not the person's wish for the next start.
        let stays = file && !self.addins.registering.get();
        let origin = match com {
            Some(_) => FileOrigin::Local,
            None => calc_platform_desktop::origin::file_origin(Path::new(&addin.place)),
        };
        let now = match fingerprint(addin) {
            Ok(now) => now,
            Err(why) => return AddinLoaded::Failed(why),
        };
        // What the person chose holds for every add-in but one that the command line names and so approves.
        let kept = self.addins.kept.borrow().line(&addin.id).filter(|_| com.is_some() || file || !load.approved).cloned();
        let level = match admit(&load, kept.as_ref(), now.as_deref(), origin) {
            Ok(level) => level,
            Err(why) => {
                if matches!(why, AddinLoaded::Held(_)) {
                    self.addins.desk.has_level(&addin.id, None);
                }
                return why;
            }
        };
        if load.approved && load.policy.pinned().is_none() && (com.is_some() || file) {
            // The person's yes is their choice for this add-in as it is.
            self.addins.choose_level(&addin.id, Some(level), now);
        }
        if stays && !self.addins.debugging.get() {
            self.addins.kept.borrow_mut().change(&addin.place, |kept| kept.trying = true);
        }
        let outcome = match (com, addin.kind) {
            (Some(progid), _) => match self.program.connect_com(progid, true) {
                Ok(()) => AddinLoaded::Loaded { features: AddinFeatures::default(), notes: Vec::new() },
                Err(why) => AddinLoaded::Failed(why),
            },
            (None, AddinKind::Vba) => self.load_vba(&load, level),
            (None, AddinKind::Office) => self.load_office(&load),
            _ => self.load_native(&load),
        };
        let loaded = matches!(outcome, AddinLoaded::Loaded { .. });
        if loaded {
            self.addins.desk.loads_at(&addin.id, level);
        }
        if stays {
            self.addins.kept.borrow_mut().change(&addin.place, |kept| {
                kept.trying = false;
                kept.loaded |= loaded;
            });
        }
        outcome
    }

    fn unload(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        let outcome = match addin.kind {
            AddinKind::Com if addin.id.starts_with(COM) => match self.program.connect_com(addin.id.trim_start_matches(COM), false) {
                Ok(()) => AddinUnloaded::Unloaded { notes: Vec::new() },
                Err(why) => AddinUnloaded::Refused(why),
            },
            AddinKind::Vba => self.unload_vba(addin),
            AddinKind::Office => self.unload_office(addin),
            _ => self.unload_native(addin),
        };
        if matches!(outcome, AddinUnloaded::Unloaded { .. }) && addin.origin == AddinOrigin::File {
            let mut kept = self.addins.kept.borrow_mut();
            // One that a program loaded need not be on the person's list.
            if kept.line(&addin.place).is_some() {
                kept.change(&addin.place, |kept| kept.loaded = false);
            }
        }
        outcome
    }

    fn run(&mut self, addin: &AddinSummary, command: &str, workbook: WorkbookId) -> Result<(), String> {
        if addin.kind != AddinKind::Office {
            // A command may register functions and commands of its add-in.
            #[cfg(not(windows))]
            let before = registered(&*self.program.native().try_borrow().map_err(|_| BUSY)?);
            let ran = self.program.run_command(&addin.id, command, workbook);
            #[cfg(not(windows))]
            if registered(&*self.program.native().try_borrow().map_err(|_| BUSY)?) != before {
                self.addins.registered_again(self.program)?;
            }
            return ran;
        }
        let pane = self.addins.office.borrow().pane(&addin.id, command).ok_or("The add-in is not loaded.")?;
        let mut opened = Err("DNA Calc is busy. Try again.".to_owned());
        self.program.with_page(&mut |page| {
            opened = if page.workbook() == workbook {
                page.open_office_pane(pane.clone())
            } else {
                Err("The workbook it was asked for is closed.".into())
            };
        });
        opened
    }

    fn press(&mut self, addin: &AddinSummary, press: &RibbonPress, workbook: WorkbookId) -> Result<(), String> {
        if addin.kind == AddinKind::Office {
            return self.run(addin, &press.control, workbook);
        }
        if addin.id.starts_with(COM) {
            return self.program.press_com(addin.id.trim_start_matches(COM), press);
        }
        if addin.kind == AddinKind::Vba {
            let shown = self.addins.vba_ribbons.borrow().get(&addin.place).map(|shown| shown.1.clone()).ok_or("The add-in has no buttons.")?;
            let vba = self.addins.vba.borrow();
            let live = vba.get(&addin.place).ok_or("The add-in is not loaded.")?.addin();
            return match live_press(&shown, press)? {
                LivePress::Opens(menu) => {
                    live.ribbon_opens(&shown, &menu);
                    Ok(())
                }
                LivePress::Used(id, input) => live.invoke_ribbon(&id, input, false),
            };
        }
        if let Some((progid, control)) = press.control.strip_prefix(COM).and_then(|rest| rest.split_once(':')) {
            return self.program.press_com(progid, &RibbonPress { control: control.into(), how: press.how.clone() });
        }
        let run = {
            let mut ribbons = self.addins.ribbons.borrow_mut();
            let ribbon = ribbons.get_mut(&addin.id).ok_or("The add-in has no buttons.")?;
            let run = ribbon.press(press)?;
            let com = self.addins.xll_com.borrow();
            let from_com = com.iter().filter(|one| one.is_of(addin)).flat_map(|one| one.controls());
            self.addins.desk.set_ribbon(&addin.id, ribbon.controls().into_iter().chain(from_com).collect());
            run
        };
        if let Some(event) = run.event {
            let native = self.program.native().try_borrow().map_err(|_| BUSY)?;
            native.native().tell_ribbon(native.code_of(Path::new(&addin.place)), event);
        }
        self.run(addin, &run.command, workbook)
    }

    fn chosen(&mut self, addin: &AddinSummary, choice: AddinChoice) {
        let com = addin.id.starts_with(COM);
        if !com && addin.origin != AddinOrigin::File {
            return;
        }
        match choice {
            AddinChoice::WindowsCompatibility => {
                self.addins.kept.borrow_mut().change(&addin.place, |kept| kept.windows = addin.windows_compatibility == Some(true));
            }
            AddinChoice::MacroSecurity => {
                let own = addin.security.as_ref().and_then(|security| security.own);
                match fingerprint(addin) {
                    Ok(now) => self.addins.choose_level(&addin.id, own, now),
                    Err(why) => self.addins.desk.report(&addin.id, why),
                }
            }
        }
    }

    fn removed(&mut self, addin: &AddinSummary) {
        let mut kept = self.addins.kept.borrow_mut();
        kept.addins.retain(|line| line.place != addin.place);
        kept.write();
    }
}

/// The asynchronous returns of the add-ins of `native`, for a call that waits for them.
pub(crate) fn async_source(native: std::rc::Weak<calc_xll_host::XllHost>) -> calc_host::AsyncSource {
    std::rc::Rc::new(move |requests| {
        let Some(native) = native.upgrade() else { return Vec::new() };
        let returned = native.take_async_returns_of(|request| requests.contains(&request)).into_iter();
        let failed = |_| calc_value::CalcValue::error(calc_value::WorksheetErrorCode::Value);
        returned.map(|one| (one.request, one.value.unwrap_or_else(failed))).collect()
    })
}

#[cfg(test)]
#[path = "addins_tests.rs"]
mod tests;
