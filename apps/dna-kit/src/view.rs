//! The view contract: what a workbook view is to the shell, and how it registers.
//!
//! A view is a crate that implements [`View`] and registers it with `install(&mut Registry)`. It
//! is given a [`Session`] and nothing else: no shell type, no carrier, no other view. What it
//! reads comes through the session's typed watches, what it changes goes through the session's
//! one seam, and what a person can ask it to do is a command.

pub use crate::dock::{DockSide, DockSpec, PageSpec};
use crate::session::Session;
use calc_skin::query::Census;
use calc_skin::{Selection, Target, ViewId};
use dna_skin_runtime::commands::{Args, CommandId, CommandSpec, Invocation, Layer, StateBinding, When};
use dna_skin_runtime::blocks::{BlockSpec, Blocks};
pub use dna_skin_runtime::definition::{Definition, Look};
use leptos::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::rc::Rc;

/// What the shell shows about a view before it mounts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewSpec {
    pub id: ViewId,
    /// The name in the switcher and in "Undid … (Model map)".
    pub title: Cow<'static, str>,
    /// The keymap profile the view's keys follow (`excel-365-win-en-us`, `jupyter`).
    pub profile: Cow<'static, str>,
}

/// Whether a view can show a workbook, decided from counts before anything is mounted.
#[derive(Clone, Debug, PartialEq)]
pub enum Fit {
    Whole,
    Simplified {
        shown: u64,
        total: u64,
        explanation: String,
    },
    /// The view will not mount. The shell shows the reason and the ways forward, each a command.
    Declined {
        reason: String,
        alternatives: Vec<WayForward>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct WayForward {
    pub label: String,
    pub command: Invocation,
}

/// Where the one selection is in a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Located {
    /// The view shows exactly the selected thing.
    Exact,
    /// The view shows something coarser that contains it; the Strip says so with this label.
    Within { label: String },
    /// The selection is not in this view. The shell offers "Reveal in Classic".
    Absent,
}

/// A command a view contributes, with the keys its profile gives it.
///
/// A view's commands are registered once, when the shell starts, and each can run only while its
/// view is on stage. A handler works on the [`Session`] (the selection, the draft, the seam) and
/// never on the mounted component, so a key, a button, a skin's sequence and an agent's request
/// do the same thing whether or not the view has drawn yet.
pub struct ViewCommand {
    pub spec: CommandSpec,
    pub chords: Vec<(Layer, When, &'static str)>,
    pub run: Rc<dyn Fn(&Invocation) -> Result<(), String>>,
}

impl ViewCommand {
    /// A command that can run only in `scope` (one view, or wherever a stage block is placed), with keys
    /// bound under the same condition.
    pub fn new(
        scope: &(impl Scoped + ?Sized),
        id: &'static str,
        label: &'static str,
        chords: &[&'static str],
        run: impl Fn(&Invocation) -> Result<(), String> + 'static,
    ) -> Self {
        Self::under(scope.scope(), id, label, chords, run)
    }

    /// A command available from any view, for an instrument that can be docked anywhere.
    pub fn global(
        id: &'static str,
        label: &'static str,
        chords: &[&'static str],
        run: impl Fn(&Invocation) -> Result<(), String> + 'static,
    ) -> Self {
        Self::under(When::ALWAYS, id, label, chords, run)
    }

    fn under(
        here: When,
        id: &'static str,
        label: &'static str,
        chords: &[&'static str],
        run: impl Fn(&Invocation) -> Result<(), String> + 'static,
    ) -> Self {
        Self {
            spec: CommandSpec {
                id: CommandId::new(id),
                label: label.into(),
                enabled: here.clone(),
                state: None,
                about: Default::default(),
            },
            chords: chords.iter().map(|chord| (Layer::View, here.clone(), *chord)).collect(),
            run: Rc::new(run),
        }
    }

    /// Adds a condition to the command and its keys: `mode:ready` for grid motion, `writable`
    /// for a command that edits.
    pub fn when(mut self, when: &str) -> Self {
        let extra = When::parse(when).expect("a built-in condition parses");
        self.spec.enabled = self.spec.enabled.and(extra.clone());
        for (_, condition, _) in &mut self.chords {
            *condition = condition.clone().and(extra.clone());
        }
        self
    }

    /// What the command shows of the selection ([`StateBinding`]); a formatting binding also makes the command
    /// need the selection's format permission.
    pub fn state(mut self, binding: StateBinding) -> Self {
        self.spec.state = Some(binding);
        self
    }

    /// What the command takes. A command that declares nothing takes nothing, and is refused anything else.
    pub fn args(mut self, args: Args) -> Self {
        self.spec.about.args = args;
        self
    }

    /// The Office control IDs (`idMso`) this command stands for.
    pub fn office(mut self, ids: &[&'static str]) -> Self {
        self.spec.about.office = ids.iter().map(|id| (*id).into()).collect();
        self
    }

    /// Resolve this command's chords in the editor layer while a draft is open.
    pub fn in_editor(mut self) -> Self {
        let editing = When::parse("editing").expect("a built-in condition parses");
        let chords: Vec<_> = self.chords.iter().map(|(_, when, chord)| {
            (Layer::Editor, when.clone().and(editing.clone()), *chord)
        }).collect();
        self.chords.extend(chords);
        self
    }

    /// Offer these chords while focus is inside a named keyboard component.
    pub fn in_component(mut self, component: &str) -> Self {
        for (layer, when, _) in &mut self.chords {
            *layer = Layer::Component;
            *when = when.clone().and(When::component(component));
        }
        self
    }
}

/// What a view hands back when it mounts.
pub struct MountedView {
    pub body: AnyView,
    /// Where a selection is in this view. The shell asks before it says "Reveal in Classic".
    pub locate: Box<dyn Fn(&Selection) -> Located>,
    /// Brings a target into sight without changing the selection.
    pub reveal: Box<dyn Fn(&Target)>,
}

impl MountedView {
    /// A view that shows every cell where it is, as a sheet grid does.
    pub fn exact(body: impl IntoAny) -> Self {
        Self {
            body: body.into_any(),
            locate: Box::new(|_| Located::Exact),
            reveal: Box::new(|_| ()),
        }
    }
}

#[derive(Clone, Copy)]
pub struct PanelSpec {
    pub id: &'static str,
    pub visibility_command: &'static str,
    pub visible: fn(Session) -> bool,
}

/// A dockable tool that is available independently of the view on stage.
pub struct ToolSpec {
    pub dock: DockSpec,
    pub commands: fn(Session) -> Vec<ViewCommand>,
}

/// Where a set of commands is available. A view's own commands are scoped to the view. Commands that work
/// on a public block are scoped to the block and registered once, so every view that places the block has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope(When);

impl Scope {
    pub fn view(view: &ViewId) -> Self {
        Self(When::view(&view.0))
    }

    /// Wherever the active view's layout places this stage block.
    pub fn block(block: &str) -> Self {
        Self(When::block(block))
    }

    pub fn when(&self) -> When {
        self.0.clone()
    }
}

/// Something that names where a command is available: a view's identity or a [`Scope`].
pub trait Scoped {
    fn scope(&self) -> When;
}

impl Scoped for ViewId {
    fn scope(&self) -> When {
        When::view(&self.0)
    }
}

impl Scoped for Scope {
    fn scope(&self) -> When {
        self.when()
    }
}

/// A command a view adds to the shell's command surface while it is on stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contribution {
    pub command: &'static str,
    pub label: &'static str,
}

/// What the status strip holds in a view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StripContents {
    /// The strip any view gets.
    #[default]
    General,
    /// Excel's contents, changed only by Excel's own customization.
    Excel,
}

/// Text is being typed in a field of the view that is no cell entry of the workbook yet: a new cell of the Notebook,
/// or its Markdown. The view says so, and the status strip then shows Edit.
#[derive(Clone, Copy, Default)]
pub struct FieldEntry(pub RwSignal<bool>);

/// What a view works out in the background for a person who explores in it, as the status strip says it. The item is a
/// button that suspends the work or goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Background {
    pub text: String,
    pub tip: String,
    /// The view's command that suspends it or goes on.
    pub command: &'static str,
}

/// The background work of the view on the stage. The view sets it, and takes it away when it leaves.
#[derive(Clone, Copy, Default)]
pub struct InBackground(pub RwSignal<Option<Background>>);

/// The fixed layout a view declares: the public blocks it places on the stage and what it asks of the
/// shell around it. The shell and the kit decide from this what to offer, never from a view's identity,
/// so a second view that declares the same layout gets the same worksheet, tabs and strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewLayout {
    /// The stage blocks the view places, by block id (`grid`, `chart-sheet`, `print-preview`). A view
    /// that places `grid` gets the worksheet's commands and the sheet tab actions with it.
    pub stage: &'static [&'static str],
    pub strip: StripContents,
    /// The view's own commands on the toolbar that a built-in view without a ribbon has. A view with a ribbon has
    /// no such toolbar: its commands are on the ribbon.
    pub contributions: &'static [Contribution],
    /// The view's command bar is the ribbon of its profile, in place of a toolbar.
    pub ribbon: bool,
    /// Everything is typed where it is shown, so the shell draws no Name Box, formula bar or sheet tabs around this view:
    /// they belong to a worksheet's selection, which it doesn't show.
    pub own_entry: bool,
}

/// The layout of a view as the session holds it, the same for a compiled view and an installed document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub stage: Rc<[String]>,
    pub strip: StripContents,
    pub contributions: &'static [Contribution],
    pub ribbon: bool,
    pub own_entry: bool,
}

impl Default for Layout {
    fn default() -> Self {
        ViewLayout::default().into()
    }
}

impl From<ViewLayout> for Layout {
    fn from(layout: ViewLayout) -> Self {
        Self {
            stage: layout.stage.iter().map(|block| (*block).to_owned()).collect(),
            strip: layout.strip,
            contributions: layout.contributions,
            ribbon: layout.ribbon,
            own_entry: layout.own_entry,
        }
    }
}

impl Layout {
    pub fn places(&self, block: &str) -> bool {
        self.stage.iter().any(|placed| placed == block)
    }
}

/// A view that is nothing but a composition of installed blocks. A view crate with no code of its own is one
/// of these and one call to [`crate::Registry::compose`]: the kit draws the stage from the layout, so the crate
/// holds no renderer, no element and no handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Composition {
    pub id: &'static str,
    pub title: &'static str,
    /// The keymap profile its keys and ribbon groups follow.
    pub profile: &'static str,
    /// Its first stage block is its work area. The rest are what that block brings with it, and are checked
    /// to be exactly that.
    pub layout: ViewLayout,
    /// The command that shows the profile's key tips, where the view has them.
    pub key_tips: Option<&'static str>,
    /// The panel that goes with the view. A block it places offers it.
    pub panel: Option<&'static str>,
}

impl Composition {
    /// The view as a document: its work area, and its own commands as one toolbar. It is what a person's
    /// version of the view starts from, and what Undo customization goes back to. A view with the ribbon has
    /// none: its ribbon is changed in the ribbon's own window.
    pub fn document(&self) -> Option<calc_skin::ViewManifest> {
        let area = self.layout.stage.first()?;
        if self.layout.ribbon {
            return None;
        }
        let items: Vec<serde_json::Value> = self.layout.contributions.iter().enumerate().map(|(index, own)| {
            serde_json::json!({ "id": format!("tool-{}", index + 1), "kind": "button", "label": own.label, "command": own.command })
        }).collect();
        let toolbars = if items.is_empty() {
            serde_json::json!([])
        } else {
            serde_json::json!([{ "id": "tools", "label": self.title, "items": items }])
        };
        // A document knows one profile. A work area that takes keys as commands brings them with its block.
        let profile = if self.profile == dna_skin_runtime::view::COMMAND_PROFILE {
            dna_skin_runtime::view::PROFILE
        } else {
            self.profile
        };
        serde_json::from_value(serde_json::json!({
            "schema": "dna.view/1", "id": self.id, "name": self.title,
            "stage": { "id": "main", "block": area },
            "chrome": { "toolbars": toolbars, "status": ["mode", "calculation", "notice"] },
            "keymap": { "profile": profile, "bindings": [] },
        })).ok()
    }

    /// What the view asks of a window, for the check a view document passes too.
    pub fn composed(&self) -> dna_skin_runtime::view::Composed {
        let layout = &self.layout;
        let contributions = layout.contributions.iter().enumerate()
            .map(|(index, own)| (format!("contributions[{index}].command"), own.command.to_owned()));
        dna_skin_runtime::view::Composed {
            profile: self.profile.to_owned(),
            stage: layout.stage.iter().map(|block| (*block).to_owned()).collect(),
            ribbon: layout.ribbon,
            commands: contributions.collect(),
            panel: self.panel.map(str::to_owned),
        }
    }
}

/// The panels that installed blocks offer, by block. A view that places the block may take one.
pub(crate) type BlockPanels = Rc<std::cell::RefCell<Vec<(String, DockSpec)>>>;

/// What installed stage blocks show of a large workbook, by block.
pub(crate) type BlockFits = Rc<std::cell::RefCell<BTreeMap<String, BlockFit>>>;

struct Composed {
    of: Composition,
    panels: BlockPanels,
    fits: BlockFits,
}

impl View for Composed {
    fn spec(&self) -> ViewSpec {
        ViewSpec { id: ViewId(self.of.id.into()), title: self.of.title.into(), profile: self.of.profile.into() }
    }

    fn commands(&self, session: Session) -> Vec<ViewCommand> {
        let view = self.spec().id;
        let Some(command) = self.of.key_tips else { return Vec::new() };
        // The key tips are the public profile's; the view holds no copy of them.
        if let Some(tips) = crate::ribbon::key_tips(self.of.profile) {
            session.set_key_tips(view.clone(), tips);
        }
        vec![
            ViewCommand::new(&view, command, "Key tips", &["F10"], move |_| {
                session.toggle_key_tips();
                Ok(())
            })
            .when("!editing"),
        ]
    }

    fn layout(&self) -> ViewLayout {
        self.of.layout
    }

    fn fit(&self, census: &Census) -> Fit {
        let area = self.of.layout.stage.first().and_then(|block| self.fits.borrow().get(*block).copied());
        area.map_or(Fit::Whole, |fit| fit(census))
    }

    fn dock(&self) -> Option<DockSpec> {
        let wanted = self.of.panel?;
        self.panels.borrow().iter()
            .find(|(block, dock)| dock.id == wanted && self.of.layout.stage.contains(&block.as_str()))
            .map(|(_, dock)| dock.clone())
    }

    fn mount(&self, session: Session) -> MountedView {
        let (id, stage) = (self.of.id, self.of.layout.stage);
        let area = stage.first().copied();
        let place = move |block: &str| session.mount_block(block, block, serde_json::json!({}));
        let worksheet = stage.contains(&"grid");
        // A column: a docked dialog (Find and Replace) takes a strip above the worksheet. The worksheet shows
        // the chart sheets of its workbook itself, and brings its print preview.
        let preview = (area != Some("print-preview") && stage.contains(&"print-preview")).then(|| place("print-preview"));
        let body = leptos::view! {
            <div class="dna-composed-stage" data-view=id>
                {worksheet.then(|| crate::dialog::mount_docked(session))}
                {area.and_then(place)}
                {preview}
            </div>
        };
        if worksheet {
            return MountedView::exact(body);
        }
        MountedView {
            body: body.into_any(),
            locate: Box::new(move |selection| {
                let Some(block) = area else { return Located::Absent };
                let part = PartContext {
                    session, id: block.to_owned(), label: block.to_owned(), bind: BTreeMap::new(), props: BTreeMap::new(),
                };
                session.located_in(&part, block, selection)
            }),
            reveal: Box::new(move |target| {
                if let Some(block) = area {
                    session.reveal_in(block, target);
                }
            }),
        }
    }
}

/// What a block's mount function is given: the part as its document wrote it.
#[derive(Clone)]
pub struct PartContext {
    pub session: Session,
    pub id: String,
    /// The `label` property, or the part's identifier when it has none.
    pub label: String,
    pub bind: BTreeMap<String, calc_skin::Bound>,
    pub props: BTreeMap<String, serde_json::Value>,
}

pub type BlockMount = Rc<dyn Fn(PartContext) -> AnyView>;
/// Where a selection is in a stage block.
pub type BlockLocate = fn(&PartContext, &Selection) -> Located;
/// Brings a target into view in a stage block.
pub type BlockReveal = fn(Session, &calc_skin::Target);
/// Whether a stage block shows the whole of a workbook with these counts.
pub type BlockFit = fn(&Census) -> Fit;

/// The blocks an application root has installed beside the kit's own page parts.
#[derive(Clone)]
pub(crate) struct InstalledBlocks {
    pub(crate) specs: Blocks,
    pub(crate) mounts: BTreeMap<String, BlockMount>,
    pub(crate) locates: BTreeMap<String, BlockLocate>,
    pub(crate) reveals: BTreeMap<String, BlockReveal>,
}

impl Default for InstalledBlocks {
    fn default() -> Self {
        let mut blocks = Self {
            specs: Blocks::standard(),
            mounts: BTreeMap::new(),
            locates: BTreeMap::new(),
            reveals: BTreeMap::new(),
        };
        crate::dock::install_blocks(&mut blocks);
        crate::command_bar::install_blocks(&mut blocks);
        crate::assistant::install_blocks(&mut blocks);
        blocks
    }
}

impl InstalledBlocks {
    pub(crate) fn install(&mut self, spec: BlockSpec, mount: impl Fn(PartContext) -> AnyView + 'static) {
        let id = spec.id.clone();
        assert!(!crate::dock::is_reserved(&id), "block {id} has a name the shell keeps for itself");
        if let Err(reason) = self.specs.register(spec) {
            panic!("{reason}");
        }
        self.mounts.insert(id, Rc::new(mount));
    }
}

pub trait View: 'static {
    fn spec(&self) -> ViewSpec;

    /// The stage and Bridge expose the normal worksheet editor when this is true.
    fn cell_editor(&self) -> bool {
        true
    }

    /// What this workbook does not have and the view cannot do without. A workbook that suggests the view is
    /// told so before it opens.
    fn missing(&self, _part: &calc_skin::query::ViewPartFacts) -> Option<String> {
        None
    }

    /// Checked from the workbook's counts before `mount`. The default takes any workbook.
    fn fit(&self, _census: &Census) -> Fit {
        Fit::Whole
    }

    /// The view's commands and their keys. Called once per session, before any mount.
    fn commands(&self, _session: Session) -> Vec<ViewCommand> {
        Vec::new()
    }

    fn dock(&self) -> Option<DockSpec> {
        None
    }

    /// The view's fixed layout. It is checked against the installed blocks before any view mounts.
    fn layout(&self) -> ViewLayout {
        ViewLayout::default()
    }

    /// Cancels an open view-local interaction when the shell has no edit or review to cancel.
    fn cancel_interaction(&self, _session: Session) -> bool {
        false
    }

    fn mount(&self, session: Session) -> MountedView;
}

impl crate::Registry {
    /// Registers a workbook view. A second view with the same identity is a programming error.
    pub fn view(&mut self, view: impl View) {
        let id = view.spec().id;
        assert!(
            self.views.iter().all(|known| known.spec().id != id),
            "view {} registered twice",
            id.0
        );
        self.views.push(Rc::new(view));
    }

    /// Registers a view that is a composition of installed blocks and holds no code of its own.
    pub fn compose(&mut self, composition: Composition) {
        self.compositions.push(composition);
        self.view(Composed { of: composition, panels: self.block_panels.clone(), fits: self.block_fits.clone() });
    }

    /// Offers a panel with a stage block: a composition that places the block may name it as its own.
    pub fn block_panel(&mut self, block: &str, panel: DockSpec) {
        assert!(self.blocks.specs.get(block).is_some(), "a panel was offered with the unknown block {block}");
        self.block_panels.borrow_mut().push((block.to_owned(), panel));
    }

    /// Offers a panel that every view with the block's commands has. The panel's own command shows it.
    pub fn block_dock(&mut self, panel: DockSpec) {
        assert!(self.docks().all(|dock| dock.id != panel.id), "panel {} registered twice", panel.id);
        self.block_docks.push(panel);
    }

    /// Registers what opens a view document. Without it a document is refused with a reason.
    pub fn custom_view(&mut self, open: impl Fn(Rc<Definition>) -> Rc<dyn View> + 'static) {
        assert!(self.custom.is_none(), "view documents already have their view");
        self.custom = Some(Rc::new(open));
    }

    /// The registered views in registration order: the order of the switcher.
    pub fn views(&self) -> Vec<ViewSpec> {
        self.views.iter().map(|view| view.spec()).collect()
    }

    pub fn find(&self, id: &ViewId) -> Option<Rc<dyn View>> {
        self.views
            .iter()
            .find(|view| view.spec().id == *id)
            .cloned()
    }

    /// Registers every view's commands and keys with the session. The shell calls this once.
    pub fn install_commands(&self, session: Session) {
        session.install_blocks(self.blocks.clone());
        for view in &self.views {
            let (id, layout) = (view.spec().id, view.layout());
            for block in layout.stage {
                let known = self.blocks.specs.get(block)
                    .is_some_and(|spec| spec.regions.contains(&dna_skin_runtime::blocks::Region::Stage));
                assert!(known, "view {} places {block}, which is not an installed stage block", id.0);
            }
            session.install_layout(id, layout);
        }
        for composition in &self.compositions {
            let declared: Vec<String> = composition.layout.stage.iter().map(|block| (*block).to_owned()).collect();
            let area = declared.first().map(String::as_str).unwrap_or_default();
            let brought = dna_skin_runtime::definition::brought(area, &self.blocks.specs);
            assert!(
                declared == brought,
                "view {} declares {declared:?} on its stage, and {area} brings {brought:?}", composition.id
            );
            if let Some(panel) = composition.panel {
                let offered = self.block_panels.borrow().iter()
                    .any(|(block, dock)| dock.id == panel && declared.contains(block));
                assert!(offered, "view {} names the panel {panel}, which none of its blocks offers", composition.id);
            }
        }
        session.install_opening_views(self.views.clone());
        session.install_docks(self.docks().collect(), self.pages.clone());
        session.install_custom(self.custom.clone());
        session.install(crate::session::mount_commands(session));
        session.install(crate::dock::commands(session, &self.pages));
        session.install(crate::page::input::commands(session));
        session.install_block_cancels(self.block_cancels.clone());
        // A block's commands are registered once, for every view that places the block.
        for (block, commands) in &self.block_commands {
            session.install(commands(&Scope::block(block), session));
        }
        for view in &self.views {
            if !view.cell_editor() {
                session.disable_stage_entry(view.spec().id);
            }
            session.install(view.commands(session));
        }
        for tool in &self.tools {
            session.install((tool.commands)(session));
        }
        session.install_office_ids(dna_skin_runtime::ribbon::RibbonProfile::excel());
    }

    /// Registers a block: its descriptor and the function that mounts it. The kit knows neither the grid
    /// nor any view, so an application root installs those here. A descriptor that is malformed or already
    /// registered is a programming error.
    pub fn block(&mut self, spec: BlockSpec, mount: impl Fn(PartContext) -> AnyView + 'static) {
        self.blocks.install(spec, mount);
    }

    /// Every block a document may place here: the published page parts and the installed ones.
    /// Registers the commands that work on an installed stage block. They are installed once and hold
    /// wherever the view on stage places the block, so no view registers them for itself.
    pub fn block_commands(&mut self, block: &str, commands: fn(&Scope, Session) -> Vec<ViewCommand>) {
        let stage = self.blocks.specs.get(block)
            .is_some_and(|spec| spec.regions.contains(&dna_skin_runtime::blocks::Region::Stage));
        assert!(stage, "commands were registered for {block}, which is not an installed stage block");
        self.block_commands.push((block.to_owned(), commands));
    }

    /// Registers what Escape closes in a stage block: an open preview, a gesture, a dialog. It is asked
    /// wherever the view on stage places the block, in the order of registration, so no view passes it on.
    pub fn block_cancel(&mut self, block: &str, cancel: fn(Session) -> bool) {
        assert!(self.blocks.specs.get(block).is_some(), "a cancel was registered for the unknown block {block}");
        self.block_cancels.push((block.to_owned(), cancel));
    }

    /// Registers where a stage block has a selection. A block without it has none.
    pub fn block_locate(&mut self, block: &str, locate: BlockLocate) {
        assert!(self.blocks.specs.get(block).is_some(), "a place was registered for the unknown block {block}");
        self.blocks.locates.insert(block.to_owned(), locate);
    }

    /// Registers how a stage block brings a target into view. A block without it stays as it is.
    pub fn block_reveal(&mut self, block: &str, reveal: BlockReveal) {
        assert!(self.blocks.specs.get(block).is_some(), "a reveal was registered for the unknown block {block}");
        self.blocks.reveals.insert(block.to_owned(), reveal);
    }

    /// Registers what a stage block shows of a large workbook. A block without it shows any workbook whole.
    pub fn block_fit(&mut self, block: &str, fit: BlockFit) {
        assert!(self.blocks.specs.get(block).is_some(), "a fit was registered for the unknown block {block}");
        self.block_fits.borrow_mut().insert(block.to_owned(), fit);
    }

    pub fn blocks(&self) -> Blocks {
        self.blocks.specs.clone()
    }

    pub fn tool(&mut self, tool: ToolSpec) {
        self.tools.push(tool);
    }

    pub(crate) fn tool_docks(&self) -> impl Iterator<Item = &DockSpec> {
        self.tools.iter().map(|tool| &tool.dock)
    }

    /// Decides what this window offers, from what the installation says and what the person saved. Called
    /// after every command is registered and before anything is mounted.
    pub fn arrange(&self, session: Session, startup: crate::arrange::Startup) {
        crate::arrange::install(self, session, startup);
    }

    /// Registers a page that can be opened as a side panel, by the command `panel.<id>`, and placed by a
    /// layout. A name that is taken, or that the shell keeps for itself, is a programming error.
    pub fn page(&mut self, page: PageSpec) {
        assert!(!crate::dock::is_reserved(&page.id), "page {} has a name the shell keeps for itself", page.id);
        assert!(self.docks().all(|dock| dock.id != page.id), "panel {} registered twice", page.id);
        self.pages.push(page);
    }

    pub fn docks(&self) -> impl Iterator<Item = DockSpec> + '_ {
        self.views.iter().filter_map(|view| view.dock())
            .chain(self.block_docks.iter().cloned())
            .chain(self.tools.iter().map(|tool| tool.dock.clone()))
            .chain(self.pages.iter().cloned().map(crate::dock::page_dock))
    }
}

#[cfg(test)]
mod block_tests {
    use super::*;
    use dna_skin_runtime::blocks;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__every_published_block_has_a_renderer_and_every_renderer_a_descriptor() {
        let described: Vec<String> = Blocks::standard().iter().map(|spec| spec.id.clone()).collect();
        let mut rendered: Vec<&str> = crate::page::rendered_blocks().collect();
        rendered.sort_unstable();
        assert_eq!(described, rendered);
        assert_eq!(blocks::LIVE_TREE, crate::live_tree::ID);
        for id in ["dnakode.live-tree", "acme.gauge", "value", "Acme.Gauge", "a..b", ""] {
            assert_eq!(blocks::is_extension_id(id), dna_ext_sdk::is_extension_id(id), "{id}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__an_installed_block_joins_the_published_ones_with_its_mount() {
        let mut registry = crate::Registry::default();
        let mut spec = Blocks::standard().get("value").expect("value").clone();
        spec.id = "test-stage".into();
        spec.regions = vec![blocks::Region::Stage, blocks::Region::Page];
        registry.block(spec, |part| part.label.into_any());
        let known = registry.blocks();
        assert_eq!(known.iter().count(), 23);
        assert!(known.get("test-stage").is_some());
        assert!(registry.blocks.mounts.contains_key("test-stage"));
        // A page that places it is checked against its descriptor like any other part.
        let page: calc_skin::Page = serde_json::from_value(serde_json::json!({
            "schema": "dna.page/1", "title": "T",
            "root": { "kind": "part", "id": "s", "component": "test-stage", "props": { "tint": true } }
        }))
        .expect("a page");
        let faults: Vec<String> = known
            .page_faults(&page, blocks::Placement::page())
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(faults, [
            "root.bind · Page part s needs the value binding",
            "root.props.tint · Page part s · test-stage has no tint property",
        ]);
    }
}
