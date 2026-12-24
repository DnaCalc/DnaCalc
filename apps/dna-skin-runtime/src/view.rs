//! The check a `dna.view/1` document passes before it can replace anything.
//!
//! The window and the command line both come through [`check`]. A window answers from what it has registered;
//! the command line from [`Installed`], the exported list of a full installation. So both refuse the same
//! document for the same reason, at the same path.

use std::collections::{BTreeMap, BTreeSet};

use calc_skin::nodes::CommandNode;
use calc_skin::{Arrangement, CommandSequence, PanelSide, ViewManifest, ViewToolbar};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::blocks::{BlockSpec, Blocks, Check, Fault, Placement, Region, is_extension_id, is_reserved, valid_name};
use crate::commands::{Args, CommandArgs, Keymap};
use crate::strict;

/// The one key profile there is.
pub const PROFILE: &str = "excel-365-win-en-us";

/// The keys of a work area that takes them as commands, as the Notebook does. Only a view of the code names
/// it: the keys go with the work area's block, and a view document that places the block names [`PROFILE`].
pub const COMMAND_PROFILE: &str = "jupyter";
/// What a context menu can be for.
pub const CONTEXT_TARGETS: [&str; 4] = ["cell", "column", "row", "sheet-tab"];
/// The most sequences a view declares, and the most commands one of them may come to run.
const MAX_SEQUENCES: usize = 256;
const MAX_STEPS: usize = 1_000;

/// What a document is checked against.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    pub blocks: &'a Blocks,
    pub commands: Option<&'a dyn CommandArgs>,
    /// The dock panels a `panel` block can show.
    pub panels: Option<&'a BTreeSet<String>>,
    /// The versions of the installed extensions, by ID.
    pub extensions: Option<&'a BTreeMap<String, String>>,
}

impl<'a> Known<'a> {
    pub fn blocks(blocks: &'a Blocks) -> Self {
        Self { blocks, commands: None, panels: None, extensions: None }
    }
}

/// What a full installation has registered, as the command line reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub blocks: Blocks,
    pub commands: BTreeMap<String, Args>,
    /// What the catalogue says of each command beside its arguments.
    pub about: BTreeMap<String, CommandAbout>,
    pub panels: BTreeSet<String>,
    pub extensions: BTreeMap<String, String>,
    /// The tools an arrangement may list under `tools`, by the command that opens each.
    pub tools: Vec<String>,
    /// The names a menu, a toolbar or a ribbon place may give as its `icon`.
    pub icons: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Export {
    blocks: Vec<BlockSpec>,
    commands: Vec<ExportedCommand>,
    panels: BTreeSet<String>,
    extensions: BTreeMap<String, String>,
    #[serde(default)]
    tools: Vec<String>,
    #[serde(default)]
    icons: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct ExportedCommand {
    id: String,
    args: Value,
    #[serde(flatten)]
    about: CommandAbout,
}

/// A command as the published catalogue describes it: nothing of a workbook and nothing executable.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CommandAbout {
    #[serde(default)]
    pub label: String,
    /// The condition as a document writes it; empty when the command can always run.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub enabled_when: String,
    /// The state a control of this command shows, when it follows the workbook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_binding: Option<String>,
    #[serde(default, rename = "idMso", skip_serializing_if = "Vec::is_empty")]
    pub id_mso: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chords: Vec<ChordAbout>,
    /// What the host must be able to do for the command to run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<calc_skin::Capability>,
}

/// One key of a command: the chord, the condition it holds under and the keymap layer that owns it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordAbout {
    pub chord: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub when: String,
    pub layer: String,
}

impl From<&crate::commands::CommandDescriptor> for CommandAbout {
    fn from(known: &crate::commands::CommandDescriptor) -> Self {
        Self {
            label: known.label.clone(),
            enabled_when: known.enabled_when.clone(),
            state_binding: known.state_binding.clone(),
            id_mso: known.id_mso.clone(),
            chords: known
                .chords
                .iter()
                .map(|chord| ChordAbout { chord: chord.chord.clone(), when: chord.when.clone(), layer: chord.layer.to_owned() })
                .collect(),
            capability: known.capability.clone(),
        }
    }
}

impl CommandArgs for BTreeMap<String, Args> {
    fn args_of(&self, id: &str) -> Option<Args> {
        self.get(id).cloned()
    }
}

impl Installed {
    pub fn known(&self) -> Known<'_> {
        Known {
            blocks: &self.blocks,
            commands: Some(&self.commands),
            panels: Some(&self.panels),
            extensions: Some(&self.extensions),
        }
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let export: Export = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let mut blocks = Blocks::default();
        for spec in export.blocks {
            blocks.register(spec)?;
        }
        Ok(Self {
            blocks,
            about: export.commands.iter().map(|command| (command.id.clone(), command.about.clone())).collect(),
            commands: export.commands.into_iter().map(|command| (command.id, Args::from_schema(command.args))).collect(),
            panels: export.panels,
            extensions: export.extensions,
            tools: export.tools,
            icons: export.icons,
        })
    }

    /// One entry to a line, in order of ID, so that two changes to it seldom meet.
    pub fn to_json(&self) -> String {
        fn lines(entries: impl Iterator<Item = impl Serialize>) -> String {
            let entries: Vec<String> = entries
                .map(|entry| format!("    {}", serde_json::to_string(&entry).expect("plain data")))
                .collect();
            entries.join(",\n")
        }
        format!(
            "{{\n  \"blocks\": [\n{}\n  ],\n  \"commands\": [\n{}\n  ],\n  \"panels\": [\n{}\n  ],\n  \"extensions\": {},\n  \"tools\": {},\n  \"icons\": {}\n}}\n",
            lines(self.blocks.iter()),
            lines(self.commands.iter().map(|(id, args)| ExportedCommand {
                id: id.clone(),
                args: args.schema(),
                about: self.about.get(id).cloned().unwrap_or_default(),
            })),
            lines(self.panels.iter()),
            serde_json::to_string(&self.extensions).expect("plain data"),
            serde_json::to_string(&self.tools).expect("plain data"),
            serde_json::to_string(&self.icons).expect("plain data"),
        )
    }
}

/// What a view asks of the window around its stage: the layout a window holds for a view, whether a crate
/// registered it or a document described it, with what the shell adds to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composed {
    /// The keymap profile the view's keys and ribbon follow.
    pub profile: String,
    /// The stage blocks it places.
    pub stage: Vec<String>,
    /// It shows the tabs of the profile.
    pub ribbon: bool,
    /// Every command a control stands for, with the place that names it: the view's contributions, its
    /// key tips, and the shell's own controls.
    pub commands: Vec<(String, String)>,
    /// The panel that goes with the view.
    pub panel: Option<String>,
}

/// Every problem in what a view asks of the window, in reading order. A view that a crate registered and a
/// view that a document described pass this same check, against the same catalogue as a document does.
pub fn composed_faults(composed: &Composed, known: Known<'_>) -> Vec<Fault> {
    let mut check = Check::new(known.blocks, Placement { region: Region::Stage, requires: None, commands: known.commands });
    if composed.profile != COMMAND_PROFILE {
        profile(&composed.profile, "profile", &mut check);
    }
    if composed.stage.is_empty() {
        check.fault("stage", "A view places a block on its stage");
    }
    for (index, block) in composed.stage.iter().enumerate() {
        check.named(block, Region::Stage, &format!("stage[{index}]"));
    }
    if composed.ribbon && check.faults.iter().all(|fault| fault.path != "profile") {
        match crate::ribbon::RibbonProfile::named(&composed.profile) {
            Some(ribbon) => for (index, tab) in ribbon.snapshot().tabs.iter().enumerate() {
                check.faults.extend(crate::nodes::check(&tab.items, &format!("ribbon.tabs[{index}].items"), known.commands));
            },
            None => check.fault("ribbon", format!("The profile {} has no ribbon", composed.profile)),
        }
    }
    for (path, command) in &composed.commands {
        if known.commands.is_some_and(|commands| commands.args_of(command).is_none()) {
            check.fault(path.clone(), format!("command {command} is not available"));
        }
    }
    if let Some(panel) = &composed.panel
        && known.panels.is_some_and(|panels| !panels.contains(panel))
    {
        check.fault("panel", format!("There is no panel called {panel}"));
    }
    check.faults
}

/// Reads a view and gives every part of it a type.
pub fn parse(source: &str) -> Result<ViewManifest, Fault> {
    strict::read(source)
}

/// Every problem in the view apart from its theme, in reading order. Empty when it can open.
pub fn check(view: &ViewManifest, known: Known<'_>) -> Vec<Fault> {
    let local = Local { known: known.commands, sequences: &view.commands };
    let commands = known.commands.map(|_| &local as &dyn CommandArgs);
    let mut check = Check::new(
        known.blocks,
        Placement { region: Region::Page, requires: Some(&view.requires.extensions), commands },
    );
    identity(view, &mut check);

    for (path, block) in view.blocks() {
        let region = if path.starts_with("panels") { Region::Dock } else { Region::Stage };
        if is_reserved(&block.id) {
            check.fault(format!("{path}.id"), format!("{} is the shell's own name", block.id));
        }
        check.block(block, region, &path);
        let names = |name: &str| block.props.get(name).and_then(Value::as_str);
        if block.block == "page"
            && let Some(page) = names("page")
            && !view.pages.contains_key(page)
        {
            check.fault(format!("{path}.props.page"), format!("The view has no page called {page}"));
        }
        if block.block == "panel"
            && let Some(panel) = names("panel")
        {
            let at = format!("{path}.props.panel");
            if is_reserved(panel) {
                check.fault(at, format!("{panel} is the shell's own surface"));
            } else if known.panels.is_some_and(|panels| !panels.contains(panel)) {
                check.fault(at, format!("There is no panel called {panel}"));
            }
        }
    }
    chrome(view, known.blocks, commands, &mut check);
    let mut panels = BTreeSet::new();
    for (index, panel) in view.panels.iter().enumerate() {
        let path = format!("panels[{index}]");
        if !valid_place(&panel.id) || !panels.insert(&panel.id) {
            check.fault(format!("{path}.id"), format!("Invalid or duplicate panel {}", panel.id));
        } else if is_reserved(&panel.id) {
            check.fault(format!("{path}.id"), format!("{} is the shell's own name", panel.id));
        }
        if panel.side == PanelSide::Bottom && panel.width_px.is_some() {
            check.fault(format!("{path}.width_px"), "A panel at the bottom is as wide as the window");
        }
    }
    for (id, page) in &view.pages {
        let path = format!("pages.{id}");
        if !valid_place(id) {
            check.fault(path.clone(), format!("{id:?} cannot name a page"));
        }
        check.page(page, &format!("{path}."));
    }
    keys(view, commands, &mut check);
    sequences(&view.commands, commands, &mut check);
    extensions(view, known, &mut check);
    check.faults
}

/// A view's own commands before the installation's. Another document's sequences are not there for it.
struct Local<'a> {
    known: Option<&'a dyn CommandArgs>,
    sequences: &'a [CommandSequence],
}

impl CommandArgs for Local<'_> {
    fn args_of(&self, id: &str) -> Option<Args> {
        // The name an installed view's own sequence has in the window.
        if id.contains(crate::definition::OWN) {
            return None;
        }
        if id.starts_with(SEQUENCE) {
            return self.sequences.iter().any(|sequence| sequence.id == id).then_some(Args::None);
        }
        self.known?.args_of(id)
    }
}

/// What the ID of an authored sequence starts with.
pub(crate) const SEQUENCE: &str = "skin.";

fn valid_place(id: &str) -> bool {
    id.len() <= 128 && id.split('.').all(valid_name)
}

/// The names the shell keeps beside the built-in views, which a view cannot take after `custom.` either.
pub const SHELL_NAMES: [&str; 7] = ["default", "classic-only", "app-only", "shell", "studio", "explorer", Arrangement::EXPLORER_TOOL];

/// A name the product keeps for itself, also after `custom.`.
pub(crate) fn is_products(own: &str) -> bool {
    Arrangement::BUILT_IN.contains(&own) || SHELL_NAMES.contains(&own) || is_reserved(own)
}

fn identity(view: &ViewManifest, check: &mut Check<'_>) {
    let id = view.id.0.as_str();
    let slug = id.strip_prefix("custom.");
    let own = slug.unwrap_or(id);
    // Under the bare ID of one of DNA Calc's own views a document is a person's version of that view. Whether
    // a window takes it is the window's rule: it must have that view, as a document, to put back.
    if slug.is_none() && id != Arrangement::CLASSIC && Arrangement::BUILT_IN.contains(&id) {
    } else if is_products(own) {
        check.fault("id", format!("{id} is reserved"));
    } else if !slug.is_some_and(|slug| !slug.contains('.') && crate::skin::is_slug(slug)) {
        check.fault("id", "The ID must be custom. and lowercase letters and digits, joined by single hyphens");
    }
    if view.name.trim().is_empty() {
        check.fault("name", "A view needs a name");
    }
}

fn chrome<'a>(
    view: &'a ViewManifest,
    blocks: &Blocks,
    commands: Option<&dyn CommandArgs>,
    check: &mut Check<'a>,
) {
    let chrome = &view.chrome;
    let nodes = |check: &mut Check<'a>, nodes: &[CommandNode], path: &str| {
        check.faults.extend(crate::nodes::check(nodes, path, commands));
    };
    let bars = |check: &mut Check<'a>, bars: &[ViewToolbar], path: &str| {
        let mut ids = BTreeSet::new();
        for (index, bar) in bars.iter().enumerate() {
            let path = format!("{path}[{index}]");
            if !valid_place(&bar.id) || is_reserved(&bar.id) || !ids.insert(&bar.id) {
                check.fault(format!("{path}.id"), format!("Invalid, reserved or duplicate toolbar {}", bar.id));
            }
            let toolbar = path.starts_with("chrome.toolbars");
            if toolbar && bar.keytip.is_some() {
                check.fault(format!("{path}.keytip"), ONLY_THE_RIBBON);
            }
            if let Some(command) = &bar.command {
                if toolbar {
                    check.fault(format!("{path}.command"), "Only a tab of the ribbon runs a command");
                } else if let Some(Err(reason)) = commands.map(|known| fits(known, command, &Value::Null)) {
                    check.fault(format!("{path}.command"), reason);
                }
            }
            if bar.label.trim().is_empty() {
                check.fault(format!("{path}.label"), format!("Toolbar {} needs a label", bar.id));
            }
            nodes(check, &bar.items, &format!("{path}.items"));
        }
    };
    if !chrome.menus.is_empty() {
        check.named("menu-bar", Region::Chrome, "chrome.menus");
        nodes(check, &chrome.menus, "chrome.menus");
    }
    if !chrome.toolbars.is_empty() {
        check.named("toolbar", Region::Chrome, "chrome.toolbars");
        bars(check, &chrome.toolbars, "chrome.toolbars");
    }
    if let Some(ribbon) = &chrome.ribbon {
        check.named("ribbon", Region::Chrome, "chrome.ribbon");
        profile(&ribbon.profile, "chrome.ribbon.profile", check);
        if let Some(index) = chrome.menus.iter().position(|menu| menu.mnemonic.is_some()) {
            check.fault(
                format!("chrome.menus[{index}].mnemonic"),
                "The ribbon answers Alt in this view, so its menus take no letters",
            );
        }
        if ribbon.tabs.is_empty() {
            check.fault("chrome.ribbon.tabs", "A ribbon needs a tab");
        }
        bars(check, &ribbon.tabs, "chrome.ribbon.tabs");
        check.faults.extend(crate::ribbon::key_tip_faults(ribbon, "chrome.ribbon.tabs"));
    }
    if !chrome.qat.is_empty() {
        check.named("toolbar", Region::Chrome, "chrome.qat");
        nodes(check, &chrome.qat, "chrome.qat");
    }
    let others = std::iter::once(("chrome.menus".to_owned(), &chrome.menus))
        .chain(chrome.toolbars.iter().enumerate().map(|(index, bar)| (format!("chrome.toolbars[{index}].items"), &bar.items)))
        .chain(std::iter::once(("chrome.qat".to_owned(), &chrome.qat)))
        .chain(chrome.context_menus.iter().map(|(target, menu)| (format!("chrome.context_menus.{target}"), menu)));
    for (path, tree) in others {
        if holds_key_tip(tree) {
            check.fault(path, ONLY_THE_RIBBON);
        }
    }
    for (index, block) in chrome.bridge.iter().enumerate() {
        let path = format!("chrome.bridge[{index}]");
        if chrome.bridge[..index].contains(block) {
            check.fault(path, format!("{block} is already in the bridge"));
        } else {
            check.named(block, Region::Bridge, &path);
        }
    }
    if chrome.sheet_tabs {
        check.named("sheet-tabs", Region::SheetTabs, "chrome.sheet_tabs");
    }
    if !chrome.status.is_empty() {
        check.named(STATUS, Region::Status, "chrome.status");
        let parts = blocks
            .get(STATUS)
            .and_then(|spec| spec.props_schema.pointer("/properties/items/items/enum"))
            .and_then(Value::as_array);
        let named: Vec<&str> = chrome.status.iter().map(|name| status_part(name)).collect();
        for (index, name) in named.iter().enumerate() {
            let path = format!("chrome.status[{index}]");
            if parts.is_some_and(|parts| !parts.contains(&json!(name))) {
                check.fault(path, format!("The status strip has no part called {name}"));
            } else if named[..index].contains(name) {
                check.fault(path, format!("{name} is already in the status strip"));
            }
        }
    }
    for (target, menu) in &chrome.context_menus {
        let path = format!("chrome.context_menus.{target}");
        if !CONTEXT_TARGETS.contains(&target.as_str()) {
            check.fault(path.clone(), format!("Nothing called {target} has a context menu"));
        }
        nodes(check, menu, &path);
    }
}

const STATUS: &str = "status-strip";
const ONLY_THE_RIBBON: &str = "Only the ribbon has key tips. A menu has a mnemonic";

fn holds_key_tip(nodes: &[CommandNode]) -> bool {
    nodes.iter().any(|node| node.keytip.is_some() || holds_key_tip(&node.children))
}

/// The strip's own name for a part of `chrome.status`. The sum, the count and the others are its `figures`,
/// which a view may call `aggregates`.
pub fn status_part(name: &str) -> &str {
    if name == "aggregates" { "figures" } else { name }
}

fn profile(name: &str, path: &str, check: &mut Check<'_>) {
    if name != PROFILE {
        check.fault(path, format!("Unknown keymap profile {name}"));
    }
}

fn keys(view: &ViewManifest, commands: Option<&dyn CommandArgs>, check: &mut Check<'_>) {
    let Some(keymap) = &view.keymap else { return };
    profile(&keymap.profile, "keymap.profile", check);
    let mut faults: Vec<(usize, Fault)> = Keymap::skin_binding_errors(&keymap.bindings)
        .into_iter()
        .map(|(index, error)| {
            let member = if matches!(error, crate::commands::KeymapError::When { .. }) { "when" } else { "chord" };
            let path = format!("keymap.bindings[{index}].{member}");
            (index, Fault { path, reason: crate::skin::keymap_error(error) })
        })
        .collect();
    // A view's keys hold in that view alone (`Keymap::set_view`), so a condition that asks for another view, or
    // against this one, never holds.
    for (index, binding) in keymap.bindings.iter().enumerate() {
        let Ok(when) = crate::commands::When::parse(&binding.when) else { continue };
        for (wanted, named) in when.views() {
            let reason = match (wanted, *named == view.id) {
                (true, false) => format!("This view is {}: a key for view:{} never runs in it", view.id.0, named.0),
                (false, true) => format!("This view is {}: a key for !view:{} never runs in it", view.id.0, named.0),
                _ => continue,
            };
            faults.push((index, Fault { path: format!("keymap.bindings[{index}].when"), reason }));
        }
    }
    if let Some(commands) = commands {
        for (index, binding) in keymap.bindings.iter().enumerate() {
            if let Err(reason) = fits(commands, &binding.command, &Value::Null) {
                faults.push((index, Fault { path: format!("keymap.bindings[{index}].command"), reason }));
            }
        }
    }
    faults.sort_by_key(|(index, _)| *index);
    check.faults.extend(faults.into_iter().map(|(_, fault)| fault));
}

fn fits(commands: &dyn CommandArgs, id: &str, args: &Value) -> Result<(), String> {
    match commands.args_of(id) {
        None => Err(format!("Command {id} is not available")),
        Some(takes) => takes.check(args).map_err(|reason| format!("Command {id}: {reason}")),
    }
}

fn sequences(sequences: &[CommandSequence], commands: Option<&dyn CommandArgs>, check: &mut Check<'_>) {
    if sequences.len() > MAX_SEQUENCES {
        return check.fault("commands", format!("A view has at most {MAX_SEQUENCES} commands of its own"));
    }
    let mut index_of = BTreeMap::new();
    for (index, sequence) in sequences.iter().enumerate() {
        let path = format!("commands[{index}]");
        let id = sequence.id.as_str();
        if !id.strip_prefix(SEQUENCE).is_some_and(valid_place) || index_of.insert(id, index).is_some() {
            check.fault(format!("{path}.id"), format!("Invalid or duplicate command {id}: it starts with {SEQUENCE}"));
        }
        if sequence.label.trim().is_empty() {
            check.fault(format!("{path}.label"), format!("Command {id} needs a label"));
        }
        if sequence.steps.is_empty() {
            check.fault(format!("{path}.steps"), format!("Command {id} needs steps"));
        }
        for (step, (command, args)) in sequence.steps.iter().enumerate() {
            let path = format!("{path}.steps[{step}]");
            if command.starts_with("studio.") {
                check.fault(path, format!("Command {command} is the Studio's, for a person to choose"));
            } else if let Some(Err(reason)) = commands.map(|commands| fits(commands, command, args)) {
                check.fault(path, reason);
            }
        }
    }
    // What each comes to run, once everything it names is known. What is left over runs itself.
    let steps = |index: usize| {
        sequences[index].steps.iter().enumerate().map(|(step, (id, _))| (step, index_of.get(id.as_str()).copied()))
    };
    let mut runs: Vec<Option<usize>> = vec![None; sequences.len()];
    loop {
        let mut moved = false;
        for index in 0..sequences.len() {
            if runs[index].is_none() {
                runs[index] = steps(index).try_fold(0_usize, |total, (_, local)| {
                    Some(total.saturating_add(local.map_or(Some(1), |local| runs[local])?))
                });
                moved |= runs[index].is_some();
            }
        }
        if !moved {
            break;
        }
    }
    let mut circular: BTreeSet<usize> = (0..sequences.len()).filter(|&index| runs[index].is_none()).collect();
    // One that only leads into a circle is not itself at fault.
    loop {
        let reached: BTreeSet<usize> =
            circular.iter().flat_map(|&index| steps(index).filter_map(|(_, local)| local)).collect();
        let left: BTreeSet<usize> = circular.intersection(&reached).copied().collect();
        if left.len() == circular.len() {
            break;
        }
        circular = left;
    }
    for &index in &circular {
        if let Some((step, Some(next))) = steps(index).find(|(_, local)| local.is_some_and(|local| circular.contains(&local))) {
            let (id, next) = (&sequences[index].id, &sequences[next].id);
            let reason =
                if id == next { format!("Command {id} runs itself") } else { format!("Command {id} runs itself through {next}") };
            check.fault(format!("commands[{index}].steps[{step}]"), reason);
        }
    }
    for (index, total) in runs.iter().enumerate() {
        if total.is_some_and(|total| total > MAX_STEPS) {
            let id = &sequences[index].id;
            check.fault(format!("commands[{index}]"), format!("Command {id} runs more than {MAX_STEPS} steps"));
        }
    }
}

fn extensions(view: &ViewManifest, known: Known<'_>, check: &mut Check<'_>) {
    let mut ids = BTreeSet::new();
    for (index, needed) in view.requires.extensions.iter().enumerate() {
        let path = format!("requires.extensions[{index}]");
        let id = &needed.id;
        if !is_extension_id(id) || is_reserved(id) || !ids.insert(id) {
            check.fault(format!("{path}.id"), format!("Invalid, reserved or duplicate extension {id}"));
        }
        if needed.version.trim().is_empty() {
            check.fault(format!("{path}.version"), format!("Extension {id} needs a version"));
        }
        // One that is not installed shows what its parts are bound to until it is.
        if let Some(installed) = known.extensions.and_then(|extensions| extensions.get(id))
            && *installed != needed.version
        {
            check.fault(format!("{path}.version"), format!("Extension {id} is installed at version {installed}"));
        }
    }
}
