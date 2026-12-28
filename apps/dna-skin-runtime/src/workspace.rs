//! Which views a window offers, decided before it draws anything: what the installation says, then what the
//! person saved for themselves, then Default. A workbook has no say here.

use std::collections::BTreeSet;

use calc_skin::{Arrangement, ViewId, ViewManifest};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blocks::Fault;
use crate::skin::{RETRO_VIEW, Installation, InstalledStage, ResolvedArrangement, arrangement_faults, check_arrangement, resolve_arrangement};
use crate::strict::{self, Limits};

/// The key a person's settings are kept under, which is also their schema.
pub const WORKSPACE: &str = "dna.workspace/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeploymentSchema {
    #[serde(rename = "dna.deployment/1")]
    V1,
}

/// What an installation says of its windows. It reaches a window from the program that starts it and from
/// nowhere else: a workbook, an address or an imported document cannot supply it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deployment {
    pub schema: DeploymentSchema,
    /// Names this state of the installation. What a person changed holds for the revision it was changed in.
    pub revision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrangement: Option<Arrangement>,
    /// The person cannot leave or amend the arrangement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bundled_views: Vec<ViewManifest>,
    /// The views DNA Calc's own code registers, each as a document of what it is as it came. No file states
    /// them: the window fills them in. The window runs its code for such a view until the person changes it;
    /// then their version stands in its place, and Undo customization brings the code's back.
    #[serde(skip)]
    pub built_in: Vec<ViewManifest>,
}

impl Deployment {
    /// Every view that came with the installation or with DNA Calc and that a person may change in place.
    pub fn came(&self) -> impl Iterator<Item = &ViewManifest> {
        self.bundled_views.iter().chain(&self.built_in)
    }

    pub fn parse(source: &str) -> Result<Self, String> {
        let deployment: Self = strict::read(source).map_err(|fault| fault.to_string())?;
        let mut faults = Vec::new();
        if deployment.revision.trim().is_empty() {
            faults.push("revision · A deployment needs a revision".to_owned());
        }
        match &deployment.arrangement {
            Some(arrangement) => {
                faults.extend(arrangement_faults(arrangement).iter().map(|issue| format!("arrangement.{issue}")));
            }
            None if deployment.locked => faults.push("locked · A locked deployment needs an arrangement to hold".into()),
            None => {}
        }
        faults.extend(repeated(&deployment.bundled_views, "bundled_views"));
        if faults.is_empty() { Ok(deployment) } else { Err(faults.join("\n")) }
    }
}

/// A deployment as its author checks it: every fault with its path. Beyond what [`Deployment::parse`] refuses,
/// each bundled view must be a view this installation can open, and the arrangement may name only DNA Calc's
/// own views and the bundled ones. A window meets the same views later; this says it before the file ships.
pub fn deployment_faults(source: &str, known: crate::view::Known<'_>) -> Result<Deployment, Vec<Fault>> {
    let deployment = Deployment::parse(source).map_err(|faults| {
        faults
            .lines()
            .map(|line| match line.split_once(" · ") {
                Some((path, reason)) => Fault { path: path.into(), reason: reason.into() },
                None => Fault { path: String::new(), reason: line.into() },
            })
            .collect::<Vec<_>>()
    })?;
    let mut faults = Vec::new();
    for (index, view) in deployment.bundled_views.iter().enumerate() {
        let at = format!("bundled_views[{index}]");
        let text = match serde_json::to_string(view) {
            Ok(text) => text,
            Err(error) => {
                faults.push(Fault { path: at, reason: error.to_string() });
                continue;
            }
        };
        if let Err(found) = crate::skin::faults_in(&text, known) {
            faults.extend(found.into_iter().map(|fault| Fault {
                path: if fault.path.is_empty() { at.clone() } else { format!("{at}.{}", fault.path) },
                reason: fault.reason,
            }));
        }
    }
    if let Some(arrangement) = &deployment.arrangement {
        let bundled: Vec<&str> = deployment.bundled_views.iter().map(|view| view.id.0.as_str()).collect();
        for (index, view) in arrangement.views.iter().enumerate() {
            if !Arrangement::BUILT_IN.contains(&view.0.as_str()) && !bundled.contains(&view.0.as_str()) {
                faults.push(Fault {
                    path: format!("arrangement.views[{index}]"),
                    reason: format!(
                        "There is no view {}: DNA Calc's own are {}, and bundled_views gives {}",
                        view.0,
                        Arrangement::BUILT_IN.join(", "),
                        if bundled.is_empty() { "none".to_owned() } else { bundled.join(", ") }
                    ),
                });
            }
        }
    }
    if faults.is_empty() { Ok(deployment) } else { Err(faults) }
}

/// The element of a start page that holds the installation's deployment.
pub const PAGE_ELEMENT: &str = "dna-deployment";

/// A deployment as a start page carries it: a block of data, which no script policy has to allow.
pub fn page_block(source: &str) -> String {
    // `<` stands only inside texts, where JSON may write it as an escape. The block then cannot be ended early.
    format!("<script type=\"application/json\" id=\"{PAGE_ELEMENT}\">{}</script>\n", source.replace('<', "\\u003c"))
}

/// The deployment a page was started with, from every place that may hold one. Two of them may disagree on a
/// lock, so they are refused.
pub fn started_with(given: &[String]) -> Result<Option<Deployment>, String> {
    match given {
        [] => Ok(None),
        [source] => Deployment::parse(source).map(Some),
        _ => Err("This page was started with two deployments".into()),
    }
}

fn repeated(views: &[ViewManifest], member: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    views
        .iter()
        .enumerate()
        .filter(|(_, view)| !seen.insert(view.id.0.as_str()))
        .map(|(index, view)| format!("{member}[{index}].id · {} is there already", view.id.0))
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceSchema {
    #[default]
    #[serde(rename = "dna.workspace/1")]
    V1,
}

/// A person's own views and the arrangement they chose, kept with the program and never in a workbook.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub schema: WorkspaceSchema,
    /// Goes up with every save, so that a window sees when another one saved.
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<ViewManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrangement: Option<Arrangement>,
    /// The revision of the deployment whose arrangement the person amended. Absent when there was none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment: Option<String>,
    /// The person's Quick Access Toolbar. Absent while they have not changed the ordinary one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qat: Option<crate::qat::Qat>,
    /// What the person changed of the Excel ribbon. Absent while it is as it came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ribbon: Option<crate::ribbon::customize::Layer>,
    /// The views that came with DNA Calc and that the person changed, each under its own ID
    /// (`crate::factory`). Absent while every one is as it came.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<crate::factory::Changed>,
    /// The Grid has menus and toolbars in place of the ribbon, or the ribbon in place of those. Absent while the
    /// person has not used that switch: then the arrangement says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menus: Option<bool>,
}

/// Saved settings that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread {
    pub reason: String,
    /// A later version of DNA Calc wrote them. This one must not replace them unasked.
    pub newer: bool,
}

impl Workspace {
    pub fn parse(source: &str) -> Result<Self, Unread> {
        let broken = |fault: Fault| Unread { reason: fault.to_string(), newer: false };
        let value = strict::parse(source, Limits::default()).map_err(broken)?;
        if let Some(schema) = value.get("schema").and_then(Value::as_str)
            && schema != WORKSPACE
            && schema.starts_with("dna.workspace/")
        {
            return Err(Unread { reason: format!("schema · {schema} was saved by a later version of DNA Calc"), newer: true });
        }
        let workspace: Self = strict::typed(&value).map_err(broken)?;
        let mut faults = repeated(&workspace.views, "views");
        faults.extend(crate::factory::faults(&workspace));
        if let Some(arrangement) = &workspace.arrangement {
            faults.extend(arrangement_faults(arrangement).iter().map(|issue| format!("arrangement.{issue}")));
        }
        if let Some(qat) = &workspace.qat {
            faults.extend(qat.faults().iter().map(|fault| format!("qat.{fault}")));
        }
        if faults.is_empty() { Ok(workspace) } else { Err(Unread { reason: faults.join("\n"), newer: false }) }
    }

    pub fn source(&self) -> String {
        serde_json::to_string(self).expect("settings are plain data")
    }

    /// What can be read of settings that [`Self::parse`] refused, and what is lost. Settings of a later version
    /// and text that is not JSON give nothing.
    pub fn repair(source: &str) -> Option<(Self, Vec<String>)> {
        if Self::parse(source).is_err_and(|unread| unread.newer) {
            return None;
        }
        let value: Value = serde_json::from_str(source).ok()?;
        let members = value.as_object()?;
        let mut lost = Vec::new();
        let mut repaired = Self {
            revision: members.get("revision").and_then(Value::as_u64).unwrap_or_default(),
            deployment: members.get("deployment").and_then(Value::as_str).map(str::to_owned),
            ..Self::default()
        };
        for (index, view) in members.get("views").and_then(Value::as_array).into_iter().flatten().enumerate() {
            match strict::typed::<ViewManifest>(view) {
                Ok(view) if repaired.views.iter().any(|kept| kept.id == view.id) => {
                    lost.push(format!("views[{index}] · {} is there already", view.id.0));
                }
                Ok(view) => repaired.views.push(view),
                Err(fault) => lost.push(format!("views[{index}].{fault}")),
            }
        }
        if let Some(arrangement) = members.get("arrangement").filter(|arrangement| !arrangement.is_null()) {
            match strict::typed::<Arrangement>(arrangement) {
                Ok(arrangement) if arrangement_faults(&arrangement).is_empty() => repaired.arrangement = Some(arrangement),
                Ok(arrangement) => lost.extend(arrangement_faults(&arrangement).iter().map(|issue| format!("arrangement.{issue}"))),
                Err(fault) => lost.push(format!("arrangement.{fault}")),
            }
        }
        if let Some(qat) = members.get("qat").filter(|qat| !qat.is_null()) {
            match strict::typed::<crate::qat::Qat>(qat) {
                Ok(qat) if qat.faults().is_empty() => repaired.qat = Some(qat),
                Ok(qat) => lost.extend(qat.faults().iter().map(|fault| format!("qat.{fault}"))),
                Err(fault) => lost.push(format!("qat.{fault}")),
            }
        }
        if let Some(ribbon) = members.get("ribbon").filter(|ribbon| !ribbon.is_null()) {
            match strict::typed(ribbon) {
                Ok(ribbon) => repaired.ribbon = Some(ribbon),
                Err(fault) => lost.push(format!("ribbon.{fault}")),
            }
        }
        for (index, changed) in members.get("changed").and_then(Value::as_array).into_iter().flatten().enumerate() {
            match strict::typed::<crate::factory::Changed>(changed) {
                Ok(changed) => {
                    repaired.changed.push(changed);
                    if let Some(fault) = crate::factory::faults(&repaired).into_iter().next() {
                        repaired.changed.pop();
                        lost.push(format!("changed[{index}] · {fault}"));
                    }
                }
                Err(fault) => lost.push(format!("changed[{index}].{fault}")),
            }
        }
        for name in members.keys() {
            if !["schema", "revision", "views", "arrangement", "deployment", "qat", "ribbon", "changed"].contains(&name.as_str()) {
                lost.push(format!("{name} · Nothing reads this member"));
            }
        }
        Some((repaired, lost))
    }
}

/// What a window has registered.
pub struct Registered<'a> {
    /// The built-in stages, in their order.
    pub stages: &'a [ViewId],
    /// The commands that open the registered tools.
    pub tools: &'a [&'a str],
    /// Whether this window can open a view document, or why it cannot.
    pub custom: &'a dyn Fn(&ViewManifest) -> Result<(), String>,
}

/// Whose arrangement a window follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Installation,
    Personal,
    Default,
}

/// The arrangement a window follows now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowArrangement {
    pub source: Source,
    pub arrangement: Arrangement,
    pub resolved: ResolvedArrangement,
    /// Every problem, each with its place. The window shows them; none of them stops it.
    pub notes: Vec<String>,
    /// The Grid is shown with menus and toolbars where the window has both of its looks.
    pub menus: bool,
}

impl WindowArrangement {
    /// The window offers the Grid with the ribbon and with menus and toolbars: one view with a switch.
    pub fn both_looks(&self) -> bool {
        both_looks(&self.resolved)
    }

    pub fn offers(&self, view: &ViewId) -> bool {
        self.resolved.stages().any(|id| id == view)
    }

    /// The saved settings may say something else: the installation does not hold its arrangement.
    pub fn can_amend(&self) -> bool {
        !self.resolved.locked
    }
}

/// Keeps a view in the settings. Under the ID of a view that came with the installation it is the person's
/// version of that view, and a version equal to the one that came is none. Any other is a view of their own.
pub fn keep_view(workspace: &mut Workspace, view: ViewManifest, deployment: Option<&Deployment>) {
    let came: Vec<ViewManifest> = deployment.into_iter().flat_map(Deployment::came).cloned().collect();
    if came.iter().any(|held| held.id == view.id) {
        if let Ok(factory) = crate::factory::Factory::new(came) {
            let _ = factory.change(workspace, view);
        }
        return;
    }
    match workspace.views.iter_mut().find(|held| held.id == view.id) {
        Some(held) => *held = view,
        None => workspace.views.push(view),
    }
}

/// What DNA Calc brings where the installation states nothing of its own: the Retro view, which is in the list
/// from the start. It names no arrangement, so the window is arranged as without it.
pub fn product() -> Deployment {
    let retro = crate::starters::Starter::Retro.view(ViewId(crate::skin::RETRO_VIEW.into()));
    Deployment { schema: DeploymentSchema::V1, revision: "dna-calc".into(), arrangement: None, locked: false, bundled_views: vec![retro], built_in: Vec::new() }
}

/// The view documents a window knows: the installation's, then the person's. A person's view cannot take the
/// place of the installation's, and a locked installation knows only its own.
fn documents<'a>(deployment: Option<&'a Deployment>, workspace: Option<&'a Workspace>, notes: &mut Vec<String>) -> Vec<&'a ViewManifest> {
    let mut views: Vec<&ViewManifest> = deployment.map(|given| given.bundled_views.iter().collect()).unwrap_or_default();
    if !deployment.is_some_and(|given| given.locked) {
        // The person's version of a view that came with the installation stands in its place. The one that
        // came stays underneath, and Undo customization brings it back.
        for view in &mut views {
            if let Some(theirs) = workspace.and_then(|own| own.changed.iter().find(|changed| changed.view.id == view.id)) {
                *view = &theirs.view;
            }
        }
        // A view of DNA Calc's own code is a document here only where the person changed it.
        for came in deployment.into_iter().flat_map(|given| &given.built_in) {
            if let Some(theirs) = workspace.and_then(|own| own.changed.iter().find(|changed| changed.view.id == came.id)) {
                views.push(&theirs.view);
            }
        }
        for view in workspace.into_iter().flat_map(|own| &own.views) {
            if views.iter().any(|known| known.id == view.id) {
                notes.push(format!("{} · The installation has a view with this ID, so yours is not offered", view.id.0));
            } else {
                views.push(view);
            }
        }
    }
    views
}

fn stages(
    registered: &Registered<'_>,
    deployment: Option<&Deployment>,
    documents: &[&ViewManifest],
    mut fault: impl FnMut(&ViewManifest, String),
) -> Vec<InstalledStage> {
    let built_in = registered.stages.iter().map(|id| InstalledStage {
        id: id.clone(),
        // A stage that Default does not name is offered after the ones it does.
        custom: !Arrangement::BUILT_IN.contains(&id.0.as_str()),
        usable: true,
    });
    let mut stages: Vec<_> = built_in.collect();
    for view in documents {
        if stages.iter().any(|stage| stage.id == view.id) {
            // The person's version of one of DNA Calc's own views opens in that view's place in the list. One
            // that does not open leaves the view as it came.
            if deployment.is_some_and(|given| given.built_in.iter().any(|came| came.id == view.id)) {
                if let Err(reason) = (registered.custom)(view) {
                    fault(view, format!("{reason}. It is shown as it came."));
                }
            } else {
                fault(view, "A built-in view has this ID".into());
            }
            continue;
        }
        let opens = (registered.custom)(view);
        let usable = opens.is_ok();
        if let Err(reason) = opens {
            fault(view, reason);
        }
        stages.push(InstalledStage { id: view.id.clone(), custom: true, usable });
    }
    stages
}

/// Decide what a window offers. An installation's arrangement wins; the person's own takes its place only if
/// the installation is not locked and they made it for this revision of it.
pub fn resolve(deployment: Option<&Deployment>, workspace: Option<&Workspace>, registered: &Registered<'_>) -> WindowArrangement {
    let mut notes = Vec::new();
    let locked = deployment.is_some_and(|given| given.locked);
    let documents = documents(deployment, workspace, &mut notes);
    let stages = stages(registered, deployment, &documents, |view, reason| notes.push(format!("{} · {reason}", view.id.0)));
    let given = deployment.and_then(|given| given.arrangement.as_ref().map(|arrangement| (given, arrangement)));
    let own = workspace.and_then(|own| own.arrangement.as_ref().map(|arrangement| (own, arrangement)));
    let (source, arrangement) = match (given, own) {
        (Some((given, _)), Some((own, arrangement))) if !locked && own.deployment.as_ref() == Some(&given.revision) => {
            (Source::Personal, arrangement.clone())
        }
        (Some((_, arrangement)), _) => (Source::Installation, arrangement.clone()),
        (None, Some((_, arrangement))) => (Source::Personal, arrangement.clone()),
        (None, None) => (Source::Default, Arrangement::default_preset().with_tools(registered.tools)),
    };
    let mut resolved = resolve_arrangement(&arrangement, &Installation { stages: &stages, tools: registered.tools, locked });
    let menus = settle_grid(&mut resolved, workspace.filter(|_| !locked).and_then(|own| own.menus));
    resolved.can_configure &= !locked;
    // Default names every built-in view; a program that leaves one out has nothing to repair.
    if source == Source::Default {
        let known = |id: &ViewId| stages.iter().any(|stage| stage.id == *id);
        resolved.entries.retain(|entry| known(&entry.id));
        resolved.issues.clear();
    }
    notes.extend(resolved.issues.iter().map(ToString::to_string));
    WindowArrangement { source, arrangement, resolved, notes, menus }
}

/// The Grid is one view with two looks: the ribbon, or menus and toolbars. A window that opens on it opens on the
/// look the person chose. The answer is whether that look is the menus.
fn settle_grid(resolved: &mut crate::skin::ResolvedArrangement, chosen: Option<bool>) -> bool {
    let opens_on = |look: &str| resolved.first.as_ref().is_some_and(|first| first.0 == look);
    let menus = chosen.unwrap_or_else(|| opens_on(RETRO_VIEW));
    if both_looks(resolved) && (opens_on(RETRO_VIEW) || opens_on(Arrangement::CLASSIC)) {
        resolved.first = Some(grid_look(menus));
    }
    menus
}

fn both_looks(resolved: &crate::skin::ResolvedArrangement) -> bool {
    [Arrangement::CLASSIC, RETRO_VIEW].iter().all(|look| resolved.stages().any(|id| id.0 == *look))
}

/// Whether this view is the Grid, with either look.
pub fn is_grid(view: &ViewId) -> bool {
    [Arrangement::CLASSIC, RETRO_VIEW].contains(&view.0.as_str())
}

/// The view that is the Grid with menus and toolbars, or with the ribbon.
pub fn grid_look(menus: bool) -> ViewId {
    ViewId(if menus { RETRO_VIEW } else { Arrangement::CLASSIC }.into())
}

/// The window of an installation whose own statement cannot be read. It might have been a lock, so nothing opens.
pub fn refused(reason: String) -> WindowArrangement {
    let arrangement = Arrangement { views: Vec::new(), switch: false, configure: false, ..Arrangement::classic_only() };
    let mut resolved = resolve_arrangement(&arrangement, &Installation { stages: &[], tools: &[], locked: true });
    resolved.issues.clear();
    WindowArrangement { source: Source::Installation, arrangement, resolved, notes: vec![reason], menus: false }
}

/// Check settings before they are saved: every view document, and every reference of the arrangement.
pub fn check(workspace: &Workspace, deployment: Option<&Deployment>, registered: &Registered<'_>) -> Result<(), String> {
    let mut faults = repeated(&workspace.views, "views");
    if let Some(arrangement) = &workspace.arrangement {
        let stages = stages(registered, deployment, &documents(deployment, Some(workspace), &mut Vec::new()), |_, _| {});
        if let Err(issues) = check_arrangement(arrangement, &Installation { stages: &stages, tools: registered.tools, locked: false }) {
            faults.extend(issues.iter().map(|issue| format!("arrangement.{issue}")));
        }
    }
    if faults.is_empty() { Ok(()) } else { Err(faults.join("\n")) }
}

/// Where a person's settings are kept: one text for the whole program.
pub trait SettingsStore {
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, source: &str) -> Result<(), String>;
}

/// How the settings in the store stand to this window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    /// The store holds what the window follows, or nothing was ever saved.
    Saved,
    /// The store holds text that cannot be read. It is left as it is until the person repairs or resets it.
    Unreadable(Unread),
    /// The store could not be read, or did not take the last change. A change holds in this window only.
    Unavailable(String),
    /// Another window saved after this one read. This window's change is not saved.
    Conflict,
}

/// A window's hold on the person's settings: what it follows, and what of it is saved.
pub struct Settings {
    store: Option<Box<dyn SettingsStore>>,
    /// The revision this window last read or wrote.
    base: u64,
    current: Option<Workspace>,
    /// `current` holds a change that the store does not.
    unsaved: bool,
    condition: Condition,
}

const NO_STORE: &str = "This program has no place to keep your settings";

impl Settings {
    pub fn open(store: Option<Box<dyn SettingsStore>>) -> Self {
        let mut settings = Self { store, base: 0, current: None, unsaved: false, condition: Condition::Saved };
        settings.reload();
        settings
    }

    pub fn current(&self) -> Option<&Workspace> {
        self.current.as_ref()
    }

    pub fn condition(&self) -> &Condition {
        &self.condition
    }

    /// Whether this window holds a change that is not in the store.
    pub fn unsaved(&self) -> bool {
        self.unsaved
    }

    fn stored(&self) -> Result<Option<String>, String> {
        self.store.as_ref().map_or(Ok(None), |store| store.read())
    }

    /// Take what the store holds and drop a change that was not saved. What cannot be read changes nothing.
    pub fn reload(&mut self) {
        let held = match self.stored() {
            Err(reason) => {
                self.condition = Condition::Unavailable(reason);
                return;
            }
            Ok(source) => source.map(|source| Workspace::parse(&source)).transpose(),
        };
        match held {
            Err(unread) => self.condition = Condition::Unreadable(unread),
            Ok(held) => {
                self.base = held.as_ref().map_or(0, |held| held.revision);
                self.current = held;
                self.unsaved = false;
                self.condition = Condition::Saved;
            }
        }
    }

    /// Another window changed the store. A change of this window's own that is not saved is kept beside it.
    pub fn changed_elsewhere(&mut self) {
        if self.unsaved {
            self.condition = Condition::Conflict;
        } else {
            self.reload();
        }
    }

    /// Change the settings and save them. The change holds in this window even when it could not be saved;
    /// [`Self::condition`] then says why.
    pub fn change(&mut self, change: impl FnOnce(&mut Workspace)) {
        let mut next = self.current.clone().unwrap_or_default();
        change(&mut next);
        self.current = Some(next);
        self.unsaved = true;
        self.save(false);
    }

    /// Save again: after a store that failed, or over what another window saved when `over` is true.
    pub fn save(&mut self, over: bool) {
        if !self.unsaved {
            return;
        }
        let Some(mut next) = self.current.clone() else { return };
        let Some(store) = &self.store else {
            self.condition = Condition::Unavailable(NO_STORE.into());
            return;
        };
        let held = match store.read() {
            Ok(source) => source.map(|source| Workspace::parse(&source)).transpose(),
            Err(reason) => {
                self.condition = Condition::Unavailable(reason);
                return;
            }
        };
        let held = match held {
            Ok(held) => held.map_or(0, |held| held.revision),
            Err(unread) => {
                self.condition = Condition::Unreadable(unread);
                return;
            }
        };
        if held != self.base && !over {
            self.condition = Condition::Conflict;
            return;
        }
        next.revision = held.max(self.base) + 1;
        self.condition = match store.write(&next.source()) {
            Ok(()) => {
                self.base = next.revision;
                self.current = Some(next);
                self.unsaved = false;
                Condition::Saved
            }
            Err(reason) => Condition::Unavailable(reason),
        };
    }

    /// Replace settings that cannot be read by what can be read of them. The answer names what was lost.
    pub fn repair(&mut self) -> Result<Vec<String>, String> {
        let source = self.stored()?.ok_or("There are no saved settings to repair")?;
        let (repaired, lost) = Workspace::repair(&source).ok_or("Nothing in the saved settings can be read. Reset them instead.")?;
        self.write(repaired)?;
        Ok(lost)
    }

    /// Forget everything the person saved here, whatever the store holds.
    pub fn reset(&mut self) -> Result<(), String> {
        let revision = self.stored()?.and_then(|source| Workspace::parse(&source).ok()).map_or(0, |held| held.revision);
        self.write(Workspace { revision, ..Workspace::default() })
    }

    fn write(&mut self, workspace: Workspace) -> Result<(), String> {
        let store = self.store.as_ref().ok_or(NO_STORE)?;
        let next = Workspace { revision: workspace.revision.max(self.base) + 1, ..workspace };
        store.write(&next.source())?;
        self.base = next.revision;
        self.current = Some(next);
        self.unsaved = false;
        self.condition = Condition::Saved;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
