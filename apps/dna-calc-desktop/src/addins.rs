//! The add-ins of the desktop program (dc-flud4): the ones a person loads and unloads in the Add-ins window, and
//! the ones `--xll` names. XLLs are in the program's `AddinHost`; a VBA add-in (`.xlam`, `.xla`) is a hidden
//! workbook in the program's runtime. The list is kept per user, so an add-in comes back with the next start.

use calc_addin_host::{AddinHost, RtdClient};
use calc_host::{CallableTable, HostSession, ProjectedValue, ProjectionRequest, automation::HostRuntime};
#[cfg(not(windows))]
use calc_host_vba::macro_files::MacroFiles;
use calc_host_vba::{MACRO_STEPS, FileOrigin, Placement, ProjectGrant, VbaAddinFile, VbaAddins, is_vba_addin};
use calc_macro_security::{MacroPolicy, MacroSecurity, VbaPolicy};
use calc_skin::{AddinCommand, AddinFeatures, AddinKind, AddinOrigin, AddinRoute, AddinState, AddinSummary, AddinWay, WorkbookId};
use calc_skin_host::{
    AddinDesk, AddinLoad, AddinLoaded, AddinMacros, AddinProvider, AddinUnloaded, MacroCarrier, OfficeAddins, RibbonPress, SkinHost, XllRibbon,
    vba_addin_features, vba_addin_grant,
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
    #[cfg(windows)]
    let _ = windows;
    let place = place(path)?;
    let placement = Placement::new_book_in(runtime);
    #[cfg(windows)]
    let full_name = calc_host_vba::excel_path(Path::new(&place));
    #[cfg(not(windows))]
    let (placement, full_name) = {
        let files = MacroFiles { workbook: Some(Path::new(&place)), windows_compatibility: windows, ..Default::default() }.plan()?;
        (placement.with_files(files.open()?), files.full_name().unwrap_or(&place).to_owned())
    };
    let file = VbaAddinFile {
        key: &place,
        name: &path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        full_name: &full_name,
        bytes: std::fs::read(path).map_err(|why| format!("{}: {why}", path.display()))?,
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
    /// The person approved it when it was held.
    approved: bool,
    /// The program is loading it. A start that finds this set ended while its code ran.
    trying: bool,
    /// Windows compatibility is on for it (docs/architecture/WINDOWS_COMPATIBILITY.md).
    windows: bool,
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
                                approved: flag(line, "approved"),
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
                    "path": kept.place, "loaded": kept.loaded, "approved": kept.approved, "loading": kept.trying,
                    "windows": kept.windows,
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
            self.addins.push(Kept { place: place.into(), loaded: false, approved: false, trying: false, windows: false });
            self.addins.len() - 1
        });
        let before = self.addins[index].clone();
        change(&mut self.addins[index]);
        if self.addins[index] != before {
            self.write();
        }
    }
}

/// What the window's program does for its add-ins.
pub(crate) trait AddinProgram {
    fn native(&self) -> &RefCell<AddinHost>;
    /// The program's file dialog.
    fn choose_file(&self) -> Result<Option<PathBuf>, String>;
    /// Give the open workbooks, and those opened from now on, this table.
    fn publish(&self, functions: CallableTable) -> Result<(), String>;
    /// Call `with` with the open workbook, when nothing else holds it.
    fn with_workbook(&self, with: &mut dyn FnMut(&mut HostSession));
    /// Call `with` with what serves the open workbook's page, when nothing else holds it.
    fn with_page(&self, with: &mut dyn FnMut(&SkinHost));
    /// Connect or disconnect a registered COM add-in.
    fn connect_com(&self, progid: &str, connect: bool) -> Result<(), String>;
    /// Run a command of the native add-in `addin` on `workbook`.
    fn run_command(&self, addin: &str, command: &str, workbook: WorkbookId) -> Result<(), String>;
    /// The native add-in `addin` is unloaded.
    fn forget(&self, addin: &str);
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
    // They wait while macros are off, as an add-in's commands are refused then.
    if host.macro_policy().level() == MacroSecurity::Off {
        return false;
    }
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

/// What the XLL at `path` gives a workbook, and off Windows its commands too, which the Add-ins window runs there.
fn xll_features(set: &AddinHost, path: &Path) -> AddinFeatures {
    let own = |all: Vec<(PathBuf, Vec<String>)>| {
        all.into_iter().find(|(held, _)| held == path).map(|(_, names)| names).unwrap_or_default()
    };
    let functions = AddinFeatures::of(own(set.xll_functions()), false);
    if cfg!(windows) { functions } else { functions.with_commands(own(set.xll_commands())) }
}

pub(crate) struct Addins {
    pub(crate) desk: Rc<AddinDesk>,
    runtime: Rc<HostRuntime>,
    vba: RefCell<VbaAddins>,
    pub(crate) office: RefCell<OfficeAddins>,
    kept: RefCell<KeptList>,
    /// The XLLs whose functions are withdrawn, and since when.
    leaving: RefCell<BTreeMap<String, Instant>>,
    /// What the XLLs have on the ribbon, by id.
    ribbons: RefCell<BTreeMap<String, XllRibbon>>,
    /// The host's revision of them when they were last shown.
    ribbons_shown: Cell<u64>,
}

/// The mark of a COM add-in's id on the list. A file's is its path.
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
            } else if cfg!(not(windows)) {
                refused("COM add-ins need Windows.")
            } else {
                refused("COM add-ins run with all your rights, so they are listed and loaded only when macro security is Unguarded.")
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
            AddinKind::Xll => cfg!(target_os = "linux"),
            AddinKind::Com | AddinKind::Office => false,
        }
        .then_some(false),
    }
}

/// `addin` with Windows compatibility turned on or off, where that choice exists.
fn understood(addin: AddinSummary, on: bool) -> AddinSummary {
    AddinSummary { windows_compatibility: addin.windows_compatibility.map(|_| on), ..addin }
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
        let desk = AddinDesk::new(routes(cfg!(windows) && policy.level() == MacroSecurity::Unguarded));
        let named = |kind, place: &str, features| AddinSummary {
            features,
            ..summary(kind, place, AddinOrigin::Startup, AddinState::Loaded)
        };
        for path in set.xlls() {
            let place = place(path).unwrap_or_else(|_| path.to_string_lossy().into_owned());
            desk.set(named(AddinKind::Xll, &place, xll_features(set, path)));
        }
        for addin in vba.iter() {
            desk.set(AddinSummary {
                notes: addin.notes().to_vec(),
                ..named(AddinKind::Vba, addin.key(), vba_addin_features(addin))
            });
        }
        let mut kept = KeptList::read(folder);
        if !restore {
            kept.addins.clear();
        }
        let listed: Vec<_> = desk.list().addins.into_iter().map(|addin| addin.id).collect();
        for line in kept.addins.iter_mut().filter(|line| !listed.contains(&line.place)) {
            let Some(kind) = crate::office::kind(&line.place) else { continue };
            let mut entry = understood(summary(kind, &line.place, AddinOrigin::File, AddinState::NotLoaded), line.windows);
            if std::mem::take(&mut line.trying) {
                // It took the program down. The person can try it again, and it stays on the list.
                line.loaded = false;
                entry.state = AddinState::Failed;
                entry.error =
                    Some("DNA Calc ended while it was loading this add-in, so it did not load it again.".into());
            }
            desk.set(entry);
            if line.loaded {
                let load = AddinCommand::Load { id: line.place.clone(), approved: line.approved };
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
            leaving: RefCell::default(),
            ribbons: RefCell::default(),
            ribbons_shown: Cell::default(),
        }
    }

    /// Load the add-in that `--addin` names, of any kind, at the first [`Self::serve`]s. Naming it on the command line is the
    /// person's approval, and it does not join their list. `windows` turns Windows compatibility on for it.
    pub(crate) fn load_for_this_run(&self, path: &Path, windows: bool, policy: MacroPolicy) -> Result<(), String> {
        let place = place(path)?;
        let kind = crate::office::kind(&place).filter(|kind| *kind != AddinKind::Com);
        let kind = kind.ok_or_else(|| format!("{} is not an add-in file", path.display()))?;
        if self.desk.list().addins.iter().any(|addin| addin.id == place && addin.state != AddinState::NotLoaded) {
            // The person's list loads it already.
            return Ok(());
        }
        self.desk.set(understood(summary(kind, &place, AddinOrigin::Startup, AddinState::NotLoaded), windows));
        self.desk.ask(AddinCommand::Load { id: place, approved: true }, policy)
    }

    /// Carry out the next thing the person asked for. The caller holds nothing of a workbook, and no macro waits.
    pub(crate) fn serve(&self, program: &dyn AddinProgram) -> bool {
        let served = self.desk.waits() && self.desk.serve(&mut Provider { addins: self, program });
        self.show_ribbons(program);
        served
    }

    /// Give the page what the XLLs have on the ribbon, when that changed.
    fn show_ribbons(&self, program: &dyn AddinProgram) {
        let Ok(native) = program.native().try_borrow() else { return };
        let revision = native.native().ribbon_revision();
        if self.ribbons_shown.replace(revision) == revision {
            return;
        }
        let mut ribbons = self.ribbons.borrow_mut();
        ribbons.retain(|place, _| native.xlls().iter().any(|held| held == Path::new(place)));
        for addin in self.desk.list().addins.into_iter().filter(|addin| addin.kind == AddinKind::Xll) {
            let texts = native.native().ribbon(native.code_of(Path::new(&addin.place)));
            if texts.is_empty() && !ribbons.contains_key(&addin.id) {
                continue;
            }
            let ribbon = ribbons.entry(addin.id.clone()).or_default();
            if let Err(why) = ribbon.show(texts) {
                self.desk.report(&addin.id, why);
            }
            self.desk.set_ribbon(&addin.id, ribbon.controls());
        }
    }

    /// Show the COM add-ins the object model holds now, or none when macro security keeps them out.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn list_com(&self, entries: Option<Vec<ComEntry>>) {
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
            self.desk.set(AddinSummary {
                id,
                label: if entry.name.is_empty() { entry.progid.clone() } else { entry.name },
                error: entry.error.or_else(|| held.and_then(|addin| addin.error.clone())),
                ..summary(
                    AddinKind::Com,
                    &entry.progid,
                    AddinOrigin::Registered,
                    if entry.connected { AddinState::Loaded } else { AddinState::NotLoaded },
                )
            });
        }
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

    fn publish(&self, program: &dyn AddinProgram) -> Result<(), String> {
        program.publish(self.functions(program)?)
    }

    /// Give the workbooks and the list what the XLLs have registered since they were loaded.
    #[cfg(not(windows))]
    pub(crate) fn registered_again(&self, program: &dyn AddinProgram) -> Result<(), String> {
        for addin in self.desk.list().addins {
            if addin.kind == AddinKind::Xll && addin.state == AddinState::Loaded {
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

/// Let the topics go that no formula of `session` reads any more, as after a formula was cleared.
fn release_unread(rtd: &RtdClient, session: &HostSession) -> Result<(), String> {
    if session.has_pending_calculation() || !session.host().pending_async().is_empty() || rtd.has_pending_inputs() {
        return Ok(());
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
    fn load_vba(&mut self, load: &AddinLoad<'_>, origin: FileOrigin) -> AddinLoaded {
        let grant = match vba_addin_grant(load.policy, origin, load.approved, MacroCarrier::Desktop) {
            Ok(grant) => grant,
            Err(why) => return why,
        };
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

    fn load_native(&mut self, load: &AddinLoad<'_>, origin: FileOrigin) -> AddinLoaded {
        // Guarded never loads native code (CODE_EXECUTION_POLICY section 1).
        if load.policy.level() != MacroSecurity::Unguarded {
            let what_next = if load.policy.pinned().is_some() {
                "This program was started with another macro security, so it cannot load one."
            } else {
                "Open Macros, choose Unguarded, then load it, if you trust where it came from."
            };
            return AddinLoaded::Failed(format!(
                "An XLL is a program: it runs with all your rights, so it is loaded only when macro security is \
                 Unguarded. {what_next}"
            ));
        }
        if let Some(block) = origin.block().filter(|_| !load.approved) {
            return AddinLoaded::Held(format!(
                "{}. An XLL runs with all your rights. Load it only if you trust where it came from.",
                block.origin_description()
            ));
        }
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
    fn load_office(&mut self, load: &AddinLoad<'_>, origin: FileOrigin) -> AddinLoaded {
        if load.policy.level() == MacroSecurity::Off {
            return AddinLoaded::Failed("Macro security is Off. Open Macros, choose Guarded, then load the add-in.".into());
        }
        if let Some(block) = origin.block().filter(|_| !load.approved) {
            return AddinLoaded::Held(format!(
                "{}. The add-in can read and change your workbook, but it reaches neither your files nor the network. \
                 Load it only if you trust where it came from.",
                block.origin_description()
            ));
        }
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
        let Ok(mut set) = self.program.native().try_borrow_mut() else { return AddinUnloaded::InUse };
        let ended = match set.in_use(path) {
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
            Ok(false) => set.unload(path),
            Err(why) => Err(why),
        };
        let gone = !set.xlls().iter().any(|held| held == path);
        drop(set);
        if gone {
            self.program.forget(&addin.id);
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
        let kind = crate::office::kind(&place).filter(|kind| *kind != AddinKind::Com).ok_or_else(|| {
            format!(
                "{} is not an add-in file. Choose a file that ends in {}.xlam or .xla, or an Office Add-in's .zip or manifest.",
                path.display(),
                if cfg!(windows) { ".xll, " } else { ".xll, .so, " }
            )
        })?;
        Ok(Some(summary(kind, &place, AddinOrigin::File, AddinState::NotLoaded)))
    }

    fn load(&mut self, load: AddinLoad<'_>) -> AddinLoaded {
        let addin = load.addin;
        if let Some(progid) = addin.id.strip_prefix(COM) {
            return match self.program.connect_com(progid, true) {
                Ok(()) => AddinLoaded::Loaded { features: AddinFeatures::default(), notes: Vec::new() },
                Err(why) => AddinLoaded::Failed(why),
            };
        }
        let keep = addin.origin == AddinOrigin::File;
        if keep {
            self.addins.kept.borrow_mut().change(&addin.place, |kept| {
                kept.trying = true;
                kept.approved |= load.approved;
            });
        }
        let origin = calc_platform_desktop::origin::file_origin(Path::new(&addin.place));
        let outcome = match addin.kind {
            AddinKind::Vba => self.load_vba(&load, origin),
            AddinKind::Office => self.load_office(&load, origin),
            _ => self.load_native(&load, origin),
        };
        if keep {
            self.addins.kept.borrow_mut().change(&addin.place, |kept| {
                kept.trying = false;
                kept.loaded |= matches!(outcome, AddinLoaded::Loaded { .. });
            });
        }
        outcome
    }

    fn unload(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        let outcome = match addin.kind {
            AddinKind::Com => match self.program.connect_com(addin.id.trim_start_matches(COM), false) {
                Ok(()) => AddinUnloaded::Unloaded { notes: Vec::new() },
                Err(why) => AddinUnloaded::Refused(why),
            },
            AddinKind::Vba => self.unload_vba(addin),
            AddinKind::Office => self.unload_office(addin),
            _ => self.unload_native(addin),
        };
        if matches!(outcome, AddinUnloaded::Unloaded { .. }) && addin.origin == AddinOrigin::File {
            self.addins.kept.borrow_mut().change(&addin.place, |kept| kept.loaded = false);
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
        let run = {
            let mut ribbons = self.addins.ribbons.borrow_mut();
            let ribbon = ribbons.get_mut(&addin.id).ok_or("The add-in has no buttons.")?;
            let run = ribbon.press(press)?;
            self.addins.desk.set_ribbon(&addin.id, ribbon.controls());
            run
        };
        if let Some(event) = run.event {
            let native = self.program.native().try_borrow().map_err(|_| BUSY)?;
            native.native().tell_ribbon(native.code_of(Path::new(&addin.place)), event);
        }
        self.run(addin, &run.command, workbook)
    }

    fn understood(&mut self, addin: &AddinSummary) {
        if addin.origin == AddinOrigin::File {
            self.addins.kept.borrow_mut().change(&addin.place, |kept| kept.windows = addin.windows_compatibility == Some(true));
        }
    }

    fn removed(&mut self, addin: &AddinSummary) {
        let mut kept = self.addins.kept.borrow_mut();
        kept.addins.retain(|line| line.place != addin.place);
        kept.write();
    }
}

#[cfg(test)]
#[path = "addins_tests.rs"]
mod tests;
