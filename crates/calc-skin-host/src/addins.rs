//! The program's add-ins as its workbooks' pages see them (dc-flud4).
//!
//! A program that can load add-ins makes one [`AddinDesk`] and offers it on each of its [`SkinHost`]s. What a
//! person asks for is written down here at once and carried out later, when the program calls
//! [`AddinDesk::serve`] with nothing of the workbook borrowed: loading an add-in runs its code, and that code
//! can come back into the workbook.

use crate::addin_ribbon::RibbonPress;
use crate::{Connection, SkinHost, State, invalid};
use calc_host::CallableTable;
use calc_host_vba::{FileOrigin, LoadedVbaAddin, Placement, ProjectGrant, VbaAddinFile, VbaAddins, is_vba_addin};
use calc_skin::{
    AddinCommand, AddinFeatures, AddinKind, AddinList, AddinOrigin, AddinRoute, AddinState, AddinSummary, AddinWay,
    ContributedControl, MacroPolicy, MacroSecurity, Origin, Refusal, WorkbookId, WritePolicy,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// An add-in to load, with what the person decided about it.
pub struct AddinLoad<'a> {
    pub addin: &'a AddinSummary,
    /// The file, when a page sent it.
    pub content: Option<&'a [u8]>,
    /// The person read [`AddinSummary::approval`] and said yes.
    pub approved: bool,
    /// The default macro security, or the level the program was started with.
    pub policy: MacroPolicy,
}

pub enum AddinLoaded {
    Loaded { features: AddinFeatures, notes: Vec<String> },
    /// Nothing of it ran. This is what the person has to approve.
    Held(String),
    Failed(String),
}

pub enum AddinUnloaded {
    /// It ended, and this is what its own closing code reported.
    Unloaded { notes: Vec<String> },
    /// Something still uses it. The program is asked again at the next [`AddinDesk::serve`].
    InUse,
    /// It is still loaded, for this reason.
    Refused(String),
}

/// What only the program can do. Every call comes from [`AddinDesk::serve`].
pub trait AddinProvider {
    /// Show the program's file dialog. `None` when the person cancelled it.
    fn browse(&mut self) -> Result<Option<AddinSummary>, String>;
    fn load(&mut self, load: AddinLoad<'_>) -> AddinLoaded;
    fn unload(&mut self, addin: &AddinSummary) -> AddinUnloaded;
    /// Run one of its commands on the workbook a person asked from.
    fn run(&mut self, _addin: &AddinSummary, command: &str, _workbook: WorkbookId) -> Result<(), String> {
        Err(format!("This program cannot run {command}."))
    }
    /// The person used a control of its ribbon ([`AddinDesk::set_ribbon`]) on this workbook.
    fn press(&mut self, addin: &AddinSummary, _press: &RibbonPress, _workbook: WorkbookId) -> Result<(), String> {
        Err(format!("{} has no buttons here.", addin.label))
    }
    /// The person chose something for it, as `addin` now says.
    fn chosen(&mut self, _addin: &AddinSummary, _choice: AddinChoice) {}
    /// The person took it off the list.
    fn removed(&mut self, _addin: &AddinSummary) {}
}

/// What a person can set for one add-in while it is not loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddinChoice {
    WindowsCompatibility,
    MacroSecurity,
}

struct Entry {
    summary: AddinSummary,
    /// The macro security it was loaded at ([`AddinDesk::loads_at`]).
    level: Option<MacroSecurity>,
    content: Option<Rc<Vec<u8>>>,
    /// What it puts on the ribbon while it is loaded.
    ribbon: Vec<ContributedControl>,
}

enum Ask {
    Browse(MacroPolicy),
    Load { id: String, approved: bool, policy: MacroPolicy },
    Unload(String),
    Remove(String),
    Chosen(String, AddinChoice),
    Run { id: String, command: String, workbook: WorkbookId },
    Press { id: String, press: RibbonPress, workbook: WorkbookId },
}

#[derive(Default)]
struct Books {
    entries: Vec<Entry>,
    routes: Vec<AddinRoute>,
    notice: Option<String>,
    asks: VecDeque<Ask>,
}

/// The add-ins one program has listed, and what was asked of them.
pub struct AddinDesk {
    books: RefCell<Books>,
    /// Counts the changes of the list, from 1.
    revision: Cell<u64>,
    /// The same for what the add-ins put on the ribbon.
    ribbon_revision: Cell<u64>,
    /// The loaded add-ins that have a ribbon.
    ribbons_on: RefCell<Vec<String>>,
    serving: Cell<bool>,
    /// See [`AddinDesk::runs_commands_with`].
    commands: RefCell<Option<Rc<dyn calc_host::automation::AddinCommands>>>,
}

/// The grant under which a VBA add-in that a page sent loads. `Err` says why it does not load, or what the person has to
/// approve: where a page's file came from is never known.
pub fn page_addin_grant(policy: MacroPolicy, approved: bool) -> Result<ProjectGrant, AddinLoaded> {
    let pinned = policy.pinned().is_some();
    let level = policy.level();
    let Some(vba) = level.vba_policy() else {
        return Err(AddinLoaded::Failed(if pinned {
            "This program was started with macros switched off.".into()
        } else {
            "Macro security is Off. Open Macros, choose Guarded, then load the add-in.".into()
        }));
    };
    if level == MacroSecurity::Unguarded || pinned {
        return Ok(ProjectGrant::trust_all(&format!("add-in load at {}", level.key()), vba));
    }
    if approved {
        return Ok(ProjectGrant::person_unblocked_under(FileOrigin::Unknown, vba));
    }
    Err(AddinLoaded::Held(
        "This add-in runs VBA code that DNA Calc has not checked. It can read and change your workbook, \
         but not your files or other programs. Load it only if you trust where it came from."
            .into(),
    ))
}

/// What the list says of a loaded VBA add-in.
pub fn vba_addin_features(addin: &LoadedVbaAddin) -> AddinFeatures {
    AddinFeatures::of(addin.functions(), addin.addin().has_ribbon())
}

const WINDOWS_XLL: &str =
    "An XLL is a Windows program file, and a page cannot run one. Load it in DNA Calc for Windows.";

/// Whether the help page (docs/user/add-ins.md, given as `guide`) says that add-ins of `kind` load in the column
/// `place` of its table. Each program's tests compare this with the routes it offers.
pub fn guide_says_it_loads(guide: &str, kind: AddinKind, place: &str) -> Option<bool> {
    let row = match kind {
        AddinKind::Vba => "VBA add-in",
        AddinKind::Xll if place == "Windows app" => "XLL add-in, as built for Windows",
        AddinKind::Xll => "XLL add-in, built again",
        AddinKind::Com => "COM add-in",
        AddinKind::Office => "Office Add-in",
    };
    let mut table = guide.lines().skip_while(|line| !line.starts_with("| Add-in |")).take_while(|line| line.starts_with('|'));
    let cells = |line: &'_ str| -> Vec<String> { line.split('|').map(|cell| cell.trim().to_owned()).collect() };
    let column = cells(table.next()?).iter().position(|cell| cell == place)?;
    let answer = cells(table.find(|line| line.starts_with(&format!("| {row}")))?);
    let answer = answer.get(column)?;
    // A COM add-in off Windows is a trial that the person turns on, and the page says so.
    Some(answer == "Yes" || (kind == AddinKind::Com && answer.starts_with("Some")))
}

/// The routes of a program that takes its add-ins from a page.
pub fn page_addin_routes() -> Vec<AddinRoute> {
    let refused = |reason: &str| AddinWay::Refused { reason: reason.into() };
    vec![
        AddinRoute { kind: AddinKind::Vba, way: AddinWay::Send },
        AddinRoute {
            kind: AddinKind::Xll,
            way: refused(WINDOWS_XLL),
        },
        AddinRoute {
            kind: AddinKind::Com,
            way: refused("A COM add-in is part of Windows, and a page cannot reach it. Use DNA Calc for Windows."),
        },
        AddinRoute { kind: AddinKind::Office, way: refused("Office Add-ins cannot be loaded from a page yet.") },
    ]
}

/// Loads the VBA add-ins that pages send, for the browser's worker and for `dnacalc serve`.
pub struct PageAddins<'a> {
    pub vba: &'a mut VbaAddins,
    pub placement: Placement,
    /// The functions of the program's other add-ins.
    pub base: CallableTable,
    pub steps: u64,
    /// Give the open workbooks this table.
    pub publish: &'a mut dyn FnMut(CallableTable) -> Result<(), String>,
}

impl AddinProvider for PageAddins<'_> {
    fn browse(&mut self) -> Result<Option<AddinSummary>, String> {
        Err("A page chooses its own files.".into())
    }

    fn load(&mut self, load: AddinLoad<'_>) -> AddinLoaded {
        let Some(bytes) = load.content else {
            return AddinLoaded::Failed("The add-in's file is gone. Choose it again.".into());
        };
        let grant = match page_addin_grant(load.policy, load.approved) {
            Ok(grant) => grant,
            Err(why) => return why,
        };
        let file = VbaAddinFile {
            key: &load.addin.id,
            name: &load.addin.place,
            full_name: &load.addin.place,
            bytes: bytes.to_vec(),
            // A page is given the add-in's file alone.
            function_info: None,
        };
        let loaded = match self.vba.load(file, &self.placement, &grant, &self.base, true, self.steps) {
            Ok(loaded) => AddinLoaded::Loaded { features: vba_addin_features(loaded), notes: loaded.notes().to_vec() },
            Err(why) => return AddinLoaded::Failed(why),
        };
        match self.vba.functions(&self.base).and_then(&mut *self.publish) {
            Ok(()) => loaded,
            Err(why) => {
                // No workbook has its functions, so nothing is left of it.
                let _ = self.vba.unload(&load.addin.id);
                AddinLoaded::Failed(why)
            }
        }
    }

    fn unload(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        if addin.kind != AddinKind::Vba {
            return AddinUnloaded::Refused("The program was started with this add-in, and it stays until the program ends.".into());
        }
        let ended = match self.vba.unload(&addin.id) {
            Ok(ended) => ended,
            Err(why) => return AddinUnloaded::Refused(why),
        };
        let mut notes = ended.notes().to_vec();
        if let Err(why) = self.vba.functions(&self.base).and_then(&mut *self.publish) {
            notes.push(why);
        }
        AddinUnloaded::Unloaded { notes }
    }
}

/// Whether a file is an archive with a .NET runtime in it: an Excel-DNA add-in published for a browser. The
/// archive's list of names, at its end, holds them as they are.
fn holds_dotnet(content: &[u8]) -> bool {
    const RUNTIME: &[u8] = b"_framework/dotnet.js";
    content.starts_with(b"PK") && content.windows(RUNTIME.len()).rev().any(|part| part == RUNTIME)
}

/// The kind an add-in's file name says it is.
pub fn addin_kind(name: &str) -> Option<AddinKind> {
    let name = name.to_ascii_lowercase();
    let ends = |kinds: &[&str]| kinds.iter().any(|kind| name.ends_with(kind));
    if is_vba_addin(&name) {
        Some(AddinKind::Vba)
    } else if ends(&[".xll", ".so", ".wasm"]) || name.contains(".so.") {
        Some(AddinKind::Xll)
    } else if ends(&[".dll"]) {
        Some(AddinKind::Com)
    } else if ends(&[".xml", ".zip"]) {
        Some(AddinKind::Office)
    } else {
        None
    }
}

impl AddinDesk {
    pub fn new(routes: Vec<AddinRoute>) -> Rc<Self> {
        Rc::new(Self {
            books: RefCell::new(Books { routes, ..Books::default() }),
            revision: Cell::new(1),
            ribbon_revision: Cell::new(0),
            ribbons_on: RefCell::default(),
            serving: Cell::new(false),
            commands: RefCell::default(),
        })
    }

    /// The list of a program that offers no add-ins.
    pub(crate) fn nothing() -> AddinList {
        let reason = "This program cannot load add-ins.";
        let routes = [AddinKind::Xll, AddinKind::Vba, AddinKind::Com, AddinKind::Office]
            .map(|kind| AddinRoute { kind, way: AddinWay::Refused { reason: reason.into() } });
        AddinList { addins: Vec::new(), routes: routes.into(), notice: None }
    }

    pub fn list(&self) -> AddinList {
        let books = self.books.borrow();
        AddinList {
            addins: books.entries.iter().map(|entry| {
                let mut summary = entry.summary.clone();
                summary.features.ribbon |= !entry.ribbon.is_empty();
                summary
            }).collect(),
            routes: books.routes.clone(),
            notice: books.notice.clone(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    fn changed(&self) {
        self.revision.set(self.revision.get() + 1);
        // An add-in's ribbon comes and goes with its state.
        let on: Vec<_> = self.ribbons().into_iter().map(|(id, _)| id).collect();
        if *self.ribbons_on.borrow() != on {
            self.ribbons_on.replace(on);
            self.ribbon_revision.set(self.ribbon_revision.get() + 1);
        }
    }

    /// List an add-in the program knows itself, or replace what the list says about it.
    pub fn set(&self, summary: AddinSummary) {
        let mut books = self.books.borrow_mut();
        match books.entries.iter_mut().find(|entry| entry.summary.id == summary.id) {
            Some(entry) if entry.summary == summary => return,
            Some(entry) => {
                if !entry.ribbon.is_empty() && (entry.summary.state == AddinState::Loaded) != (summary.state == AddinState::Loaded) {
                    self.ribbon_revision.set(self.ribbon_revision.get() + 1);
                }
                entry.summary = summary;
            }
            None => books.entries.push(Entry { summary, level: None, content: None, ribbon: Vec::new() }),
        }
        drop(books);
        self.changed();
    }

    /// An add-in has this macro security from now on, for its commands, events and panes too. Without it they have the
    /// level of the workbook they work on.
    pub fn loads_at(&self, id: &str, level: MacroSecurity) {
        if let Ok(entry) = self.books.borrow_mut().entry(id) {
            entry.level = Some(level);
        }
    }

    pub(crate) fn level(&self, id: &str) -> Option<MacroSecurity> {
        self.books.borrow_mut().entry(id).ok()?.level
    }

    /// The furthest that a loaded add-in reaches.
    pub(crate) fn highest_level(&self) -> Option<MacroSecurity> {
        let books = self.books.borrow();
        books.entries.iter().filter(|entry| entry.summary.state == AddinState::Loaded).filter_map(|entry| entry.level).max()
    }

    /// Say what the person's own macro security for an add-in is now.
    pub fn has_level(&self, id: &str, own: Option<MacroSecurity>) {
        self.update(id, |summary| {
            if let Some(security) = &mut summary.security {
                security.own = own;
            }
        });
    }

    /// Say what an add-in has on the ribbon now ([`crate::ribbon_controls`]). It shows there while the add-in is loaded.
    pub fn set_ribbon(&self, id: &str, ribbon: Vec<ContributedControl>) {
        let mut books = self.books.borrow_mut();
        let Ok(entry) = books.entry(id) else { return };
        if entry.ribbon != ribbon {
            entry.ribbon = ribbon;
            drop(books);
            self.ribbon_revision.set(self.ribbon_revision.get() + 1);
            self.changed();
        }
    }

    pub(crate) fn ribbon_revision(&self) -> u64 {
        self.ribbon_revision.get()
    }

    /// The ribbons of the loaded add-ins, in the order of the list.
    pub(crate) fn ribbons(&self) -> Vec<(String, Vec<ContributedControl>)> {
        let books = self.books.borrow();
        let shown = books.entries.iter().filter(|entry| entry.summary.state == AddinState::Loaded && !entry.ribbon.is_empty());
        shown.map(|entry| (entry.summary.id.clone(), entry.ribbon.clone())).collect()
    }

    /// Say anew how each kind is added.
    pub fn set_routes(&self, routes: Vec<AddinRoute>) {
        if self.books.borrow().routes != routes {
            self.books.borrow_mut().routes = routes;
            self.changed();
        }
    }

    /// Take the add-ins off the list that `keep` does not hold: ones the program no longer finds.
    pub fn keep(&self, keep: impl Fn(&AddinSummary) -> bool) {
        let mut books = self.books.borrow_mut();
        let before = books.entries.len();
        books.entries.retain(|entry| keep(&entry.summary));
        let after = books.entries.len();
        drop(books);
        if before != after {
            self.changed();
        }
    }

    /// Whether something waits for [`AddinDesk::serve`].
    pub fn waits(&self) -> bool {
        !self.books.borrow().asks.is_empty()
    }

    /// The kind of the add-in that the next [`AddinDesk::serve`] loads, if loading one is what it does.
    pub fn next_load(&self) -> Option<AddinKind> {
        let books = self.books.borrow();
        let Some(Ask::Load { id, .. }) = books.asks.front() else { return None };
        books.entries.iter().find(|entry| entry.summary.id == *id).map(|entry| entry.summary.kind)
    }

    /// Take a command. It is carried out at the next [`AddinDesk::serve`].
    pub fn ask(&self, command: AddinCommand, policy: MacroPolicy) -> Result<(), String> {
        let mut books = self.books.borrow_mut();
        let ask = match command {
            AddinCommand::Browse => {
                if !books.routes.iter().any(|route| route.way == AddinWay::Browse) {
                    return Err("This program has no file dialog for add-ins.".into());
                }
                Ask::Browse(policy)
            }
            AddinCommand::Load { id, approved } => {
                let entry = books.entry(&id)?;
                not_active(&entry.summary)?;
                entry.summary.state = AddinState::Loading;
                entry.summary.error = None;
                Ask::Load { id, approved, policy }
            }
            AddinCommand::Unload { id } => {
                let entry = books.entry(&id)?;
                if entry.summary.state != AddinState::Loaded {
                    return Err(format!("{} is not loaded.", entry.summary.label));
                }
                entry.summary.state = AddinState::Unloading;
                entry.summary.error = None;
                Ask::Unload(id)
            }
            AddinCommand::Remove { id } => {
                let entry = books.entry(&id)?;
                not_active(&entry.summary)?;
                if entry.summary.origin == AddinOrigin::Registered {
                    return Err(format!("{} is registered on this computer, so it stays on the list.", entry.summary.label));
                }
                Ask::Remove(id)
            }
            AddinCommand::WindowsCompatibility { id, on } => {
                let entry = books.entry(&id)?;
                not_active(&entry.summary)?;
                if entry.summary.windows_compatibility.is_none() {
                    return Err(format!("{} runs the same with Windows compatibility or without it.", entry.summary.label));
                }
                entry.summary.windows_compatibility = Some(on);
                // What failed without it may work with it.
                entry.summary.error = None;
                if entry.summary.state == AddinState::Failed {
                    entry.summary.state = AddinState::NotLoaded;
                }
                Ask::Chosen(id, AddinChoice::WindowsCompatibility)
            }
            AddinCommand::MacroSecurity { id, level } => {
                let entry = books.entry(&id)?;
                not_active(&entry.summary)?;
                let label = &entry.summary.label;
                let security = entry.summary.security.as_mut()
                    .ok_or_else(|| format!("This program keeps no macro security for {label} alone."))?;
                if let Some(level) = level.filter(|level| !security.levels.contains(level)) {
                    return Err(format!("{label} cannot run at {}.", level.label()));
                }
                security.own = level;
                // What held or failed it was said of the level before.
                (entry.summary.error, entry.summary.approval) = (None, None);
                entry.summary.state = AddinState::NotLoaded;
                Ask::Chosen(id, AddinChoice::MacroSecurity)
            }
            AddinCommand::Run { .. } => return Err("A command runs on a workbook: ask that workbook's page.".into()),
        };
        books.notice = None;
        books.asks.push_back(ask);
        drop(books);
        self.changed();
        Ok(())
    }

    /// A program that runs its add-ins' commands without this list gives how. Call it before the first
    /// [`SkinHost::offer_addins`].
    pub fn runs_commands_with(&self, commands: Rc<dyn calc_host::automation::AddinCommands>) {
        self.commands.replace(Some(commands));
    }

    /// The loaded add-in that has the command `name`.
    fn owner_of(&self, name: &str) -> Option<String> {
        let books = self.books.borrow();
        let mut loaded = books.entries.iter().map(|entry| &entry.summary).filter(|summary| summary.state == AddinState::Loaded);
        loaded.find(|summary| summary.features.commands.iter().any(|known| known.eq_ignore_ascii_case(name))).map(|summary| summary.id.clone())
    }

    /// Tell the person that DNA Calc lacks commands of Excel which `addin`, or some add-in, calls.
    pub fn tell_missing(&self, addin: Option<&str>, commands: Vec<String>) {
        if commands.is_empty() {
            return;
        }
        let says = |who: &str| format!("{who} calls {}, which Excel has and DNA Calc does not have yet.", commands.join(", "));
        let mut books = self.books.borrow_mut();
        match addin.and_then(|id| books.entry(id).ok()) {
            Some(entry) => entry.summary.notes.push(says("This add-in")),
            None => books.notice = Some(says("An add-in")),
        }
        drop(books);
        self.changed();
    }

    /// Take a command to run on `workbook`, as [`AddinDesk::ask`] takes the others.
    pub fn ask_run(&self, id: String, command: String, workbook: WorkbookId) -> Result<(), String> {
        let mut books = self.books.borrow_mut();
        let entry = books.entry(&id)?;
        let AddinSummary { label, state, features, .. } = &entry.summary;
        // An add-in that names one of its own commands need not write it as the list does.
        let known = features.commands.iter().find(|known| known.eq_ignore_ascii_case(&command));
        let Some(command) = known.filter(|_| *state == AddinState::Loaded).cloned() else {
            return Err(format!("{label} has no command {command} now."));
        };
        entry.summary.error = None;
        books.asks.push_back(Ask::Run { id, command, workbook });
        drop(books);
        self.changed();
        Ok(())
    }

    /// Take what a person did on an add-in's ribbon, as [`AddinDesk::ask`] takes the commands.
    pub(crate) fn ask_press(&self, id: String, press: RibbonPress, workbook: WorkbookId) -> Result<(), String> {
        let mut books = self.books.borrow_mut();
        let entry = books.entry(&id)?;
        if entry.summary.state != AddinState::Loaded {
            return Err(format!("{} is not loaded.", entry.summary.label));
        }
        entry.summary.error = None;
        books.asks.push_back(Ask::Press { id, press, workbook });
        drop(books);
        self.changed();
        Ok(())
    }

    /// Take an add-in's file from a page, to list it and load it.
    pub fn offer(&self, name: String, content: Vec<u8>, policy: MacroPolicy) -> Result<(), String> {
        let kind = addin_kind(&name)
            .map(|kind| if kind == AddinKind::Office && holds_dotnet(&content) { AddinKind::Xll } else { kind })
            .ok_or_else(|| format!("{name} is not an add-in file. Choose a file that ends in .xlam or .xla, an Office Add-in's .zip, or an add-in rebuilt for a browser as a .wasm or .zip file."))?;
        let mut books = self.books.borrow_mut();
        match books.routes.iter().find(|route| route.kind == kind).map(|route| &route.way) {
            // A page runs an XLL that was rebuilt for a browser, and its Windows form can only be refused.
            Some(AddinWay::Send) if kind == AddinKind::Xll && content.starts_with(b"MZ") => return Err(WINDOWS_XLL.into()),
            Some(AddinWay::Send) => {}
            Some(AddinWay::Refused { reason }) => return Err(reason.clone()),
            _ => return Err("This program takes this add-in from its own computer, not from a page.".into()),
        }
        let id = format!("page:{}", name.to_lowercase());
        if let Ok(entry) = books.entry(&id) {
            not_active(&entry.summary)?;
        }
        let summary = AddinSummary {
            label: name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_owned(),
            place: name,
            id: id.clone(),
            kind,
            state: AddinState::Loading,
            origin: AddinOrigin::Page,
            features: AddinFeatures::default(),
            approval: None,
            error: None,
            notes: Vec::new(),
            windows_compatibility: None,
            security: None,
        };
        let entry = Entry { summary, level: None, content: Some(Rc::new(content)), ribbon: Vec::new() };
        match books.entries.iter_mut().find(|held| held.summary.id == id) {
            Some(held) => *held = entry,
            None => books.entries.push(entry),
        }
        books.notice = None;
        books.asks.push_back(Ask::Load { id, approved: false, policy });
        drop(books);
        self.changed();
        Ok(())
    }

    /// Load the listed add-in `id` at once, for a caller that waits for it. Nobody has approved it. Whether it is loaded
    /// then; if not, the list says why.
    pub fn load_now(&self, id: &str, policy: MacroPolicy, provider: &mut dyn AddinProvider) -> Result<bool, String> {
        let loaded = || self.books.borrow_mut().entry(id).is_ok_and(|entry| entry.summary.state == AddinState::Loaded);
        if loaded() {
            return Ok(true);
        }
        if self.serving.replace(true) {
            return Err("DNA Calc is busy with another add-in. Try again.".into());
        }
        // The person's list may be about to load it.
        let asked = |ask: &Ask| matches!(ask, Ask::Load { id: waits, .. } if waits == id);
        let waits = self.books.borrow().asks.iter().position(asked);
        let ready = match waits {
            Some(_) => Ok(()),
            None => self.ask(AddinCommand::Load { id: id.to_owned(), approved: false }, policy),
        };
        let ask = ready.map(|()| {
            let mut books = self.books.borrow_mut();
            let at = books.asks.iter().position(asked).expect("it was asked");
            books.asks.remove(at).expect("it is there")
        });
        let ended = ask.map(|ask| self.carry_out(ask, provider));
        self.serving.set(false);
        ended.map(|()| loaded())
    }

    /// Carry out the next thing that was asked. The program calls this between its other work, with no
    /// workbook borrowed. Returns whether an add-in was loaded or unloaded, a command ran, or the list
    /// changed.
    pub fn serve(&self, provider: &mut dyn AddinProvider) -> bool {
        // An add-in's own code can pump the program's messages and so come back here.
        if self.serving.replace(true) {
            return false;
        }
        let before = self.revision.get();
        let ask = self.books.borrow_mut().asks.pop_front();
        if let Some(ask) = ask {
            self.carry_out(ask, provider);
        }
        self.serving.set(false);
        self.revision.get() != before
    }

    fn carry_out(&self, ask: Ask, provider: &mut dyn AddinProvider) {
        match ask {
            Ask::Browse(policy) => match provider.browse() {
                Ok(None) => return,
                Ok(Some(found)) => {
                    let mut books = self.books.borrow_mut();
                    match books.entry(&found.id).map(|entry| not_active(&entry.summary)) {
                        Ok(Err(why)) => books.notice = Some(why),
                        Ok(Ok(())) => {
                            let entry = books.entry(&found.id).expect("it was found");
                            entry.summary.state = AddinState::Loading;
                            books.asks.push_back(Ask::Load { id: found.id, approved: false, policy });
                        }
                        Err(_) => {
                            let id = found.id.clone();
                            books.entries.push(Entry {
                                summary: AddinSummary { state: AddinState::Loading, ..found },
                                level: None,
                                content: None,
                                ribbon: Vec::new(),
                            });
                            books.asks.push_back(Ask::Load { id, approved: false, policy });
                        }
                    }
                }
                Err(why) => self.books.borrow_mut().notice = Some(why),
            },
            Ask::Load { id, approved, policy } => {
                let Some((addin, content)) = self.copy(&id) else { return };
                let content = content.as_ref().map(|content| content.as_slice());
                let outcome = provider.load(AddinLoad { addin: &addin, content, approved, policy });
                self.update(&id, |summary| {
                    (summary.approval, summary.error) = (None, None);
                    summary.notes.clear();
                    summary.features = AddinFeatures::default();
                    match outcome {
                        AddinLoaded::Loaded { features, notes } => {
                            summary.state = AddinState::Loaded;
                            summary.features = features;
                            summary.notes = notes;
                        }
                        AddinLoaded::Held(why) => {
                            summary.state = AddinState::Held;
                            summary.approval = Some(why);
                        }
                        AddinLoaded::Failed(why) => {
                            summary.state = AddinState::Failed;
                            summary.error = Some(why);
                        }
                    }
                });
            }
            Ask::Unload(id) => {
                let Some((addin, _)) = self.copy(&id) else { return };
                match provider.unload(&addin) {
                    AddinUnloaded::InUse => {
                        self.books.borrow_mut().asks.push_back(Ask::Unload(id));
                        return;
                    }
                    AddinUnloaded::Unloaded { notes } => {
                        self.update(&id, |summary| {
                            summary.state = AddinState::NotLoaded;
                            summary.features = AddinFeatures::default();
                            summary.notes = notes;
                        });
                        self.set_ribbon(&id, Vec::new());
                    }
                    AddinUnloaded::Refused(why) => self.update(&id, |summary| {
                        summary.state = AddinState::Loaded;
                        summary.error = Some(why);
                    }),
                }
            }
            Ask::Run { id, command, workbook } => {
                let Some((addin, _)) = self.copy(&id) else { return };
                // Also without a fault there is news: the page shows what the command did to the workbook.
                let error = provider.run(&addin, &command, workbook).err();
                self.update(&id, |summary| summary.error = error.map(|why| format!("{command}: {why}")));
            }
            Ask::Press { id, press, workbook } => {
                let Some((addin, _)) = self.copy(&id) else { return };
                let error = provider.press(&addin, &press, workbook).err();
                self.update(&id, |summary| summary.error = error);
            }
            Ask::Chosen(id, choice) => {
                let Some((addin, _)) = self.copy(&id) else { return };
                provider.chosen(&addin, choice);
            }
            Ask::Remove(id) => {
                let Some((addin, _)) = self.copy(&id) else { return };
                provider.removed(&addin);
                self.books.borrow_mut().entries.retain(|entry| entry.summary.id != id);
            }
        }
        self.changed();
    }

    /// Show the person what is wrong with an add-in.
    pub fn report(&self, id: &str, why: String) {
        self.update(id, |summary| summary.error = Some(why));
        self.changed();
    }

    fn copy(&self, id: &str) -> Option<(AddinSummary, Option<Rc<Vec<u8>>>)> {
        let mut books = self.books.borrow_mut();
        let entry = books.entry(id).ok()?;
        Some((entry.summary.clone(), entry.content.clone()))
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut AddinSummary)) {
        if let Ok(entry) = self.books.borrow_mut().entry(id) {
            change(&mut entry.summary);
        }
    }
}

impl Books {
    fn entry(&mut self, id: &str) -> Result<&mut Entry, String> {
        self.entries
            .iter_mut()
            .find(|entry| entry.summary.id == id)
            .ok_or_else(|| "This add-in is no longer on the list.".to_owned())
    }
}

/// Refuses what would start a second copy of an add-in, or drop one that runs.
fn not_active(addin: &AddinSummary) -> Result<(), String> {
    let label = &addin.label;
    match addin.state {
        AddinState::NotLoaded | AddinState::Held | AddinState::Failed => Ok(()),
        AddinState::Loaded => Err(format!("{label} is already loaded.")),
        AddinState::Loading => Err(format!("{label} is being loaded.")),
        AddinState::Unloading => Err(format!("{label} is being unloaded.")),
    }
}

/// The commands of the listed add-ins, for a key, a time or a calculation that is to run one.
struct DeskCommands {
    desk: std::rc::Weak<AddinDesk>,
    runtime: std::rc::Weak<calc_host::automation::HostRuntime>,
}

impl calc_host::automation::AddinCommands for DeskCommands {
    fn knows(&self, name: &str) -> bool {
        self.desk.upgrade().is_some_and(|desk| desk.owner_of(name).is_some())
    }

    /// The command waits for the next [`AddinDesk::serve`], as one that a person chooses.
    fn run(&self, name: &str) -> Result<(), String> {
        let gone = || "DNA Calc is closing.".to_owned();
        let (desk, runtime) = (self.desk.upgrade().ok_or_else(gone)?, self.runtime.upgrade().ok_or_else(gone)?);
        let addin = desk.owner_of(name).ok_or_else(|| format!("No add-in has a command {name} now."))?;
        let session = runtime.active_workbook().and_then(|active| runtime.session_of(active));
        let session = session.ok_or("There is no workbook to run it on.")?;
        let workbook = session.try_borrow().map_err(|_| "DNA Calc is busy. Try again.")?.host().skin_stamp().workbook;
        desk.ask_run(addin, name.to_owned(), workbook)
    }
}

impl SkinHost {
    /// Show the program's add-ins to this workbook's pages, and take what a person asks of them there.
    pub fn offer_addins(&self, desk: Rc<AddinDesk>) {
        let mut state = self.state.borrow_mut();
        // The add-ins of a program with folders are what `Application.AddIns` gives; a page's files have only names.
        let listed = Rc::downgrade(&desk);
        state.runtime.set_addin_source(Rc::new(move || {
            let addins = listed.upgrade().map(|desk| desk.list().addins).unwrap_or_default();
            addins.into_iter()
                .filter(|addin| matches!(addin.kind, AddinKind::Xll | AddinKind::Vba) && addin.place.contains(['\\', '/']))
                .map(|addin| calc_host::automation::KnownAddin {
                    loaded: matches!(addin.state, AddinState::Loaded),
                    path: addin.place,
                    title: None,
                })
                .collect()
        }));
        let runtime = Rc::downgrade(&state.runtime);
        let own = desk.commands.borrow().clone();
        state.runtime.set_addin_commands(own.unwrap_or_else(|| Rc::new(DeskCommands { desk: Rc::downgrade(&desk), runtime })));
        state.addins = Some(desk);
    }

    /// The workbook it shows now.
    pub fn workbook(&self) -> WorkbookId {
        self.state.borrow().stamp().workbook
    }

    /// Whether a request, a calculation or a macro holds this workbook now, so that nothing else can use it.
    pub fn busy(&self) -> bool {
        self.state.try_borrow_mut().map_or(true, |state| state.session.try_borrow_mut().is_err())
    }
}

impl State {
    /// How far an add-in reaches: its own level, which the program gave it as it loaded, or else the workbook's.
    pub(super) fn addin_level(&self, addin: Option<&str>) -> MacroSecurity {
        let own = self.addins.as_ref().zip(addin).and_then(|(desk, addin)| desk.level(addin));
        own.unwrap_or_else(|| self.macros.policy().level())
    }
}

impl Connection {
    pub(super) fn ask_addins(
        &self,
        state: &State,
        ask: impl FnOnce(&AddinDesk, MacroPolicy) -> Result<(), String>,
    ) -> Result<(), Refusal> {
        if !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        if state.runtime.macro_waits() {
            return Err(state.macro_waits());
        }
        // The add-ins belong to the program: a workbook that is read-only can still use them.
        if matches!(self.policy, WritePolicy::Look | WritePolicy::Propose) {
            return Err(Refusal::PolicyRefused);
        }
        let desk = state.addins.as_ref().ok_or_else(|| invalid("This program cannot load add-ins."))?;
        ask(desk, state.macros.policy().for_any_file()).map_err(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::holds_dotnet;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn an_archive_with_a_dotnet_runtime_is_a_rebuilt_excel_dna_add_in() {
        assert!(holds_dotnet(b"PK\x03\x04...PK\x01\x02 _framework/dotnet.js PK\x05\x06"));
        assert!(!holds_dotnet(b"PK\x03\x04...PK\x01\x02 manifest.xml PK\x05\x06"));
        assert!(!holds_dotnet(b"\0asm _framework/dotnet.js"));
        assert!(!holds_dotnet(b""));
    }
}
