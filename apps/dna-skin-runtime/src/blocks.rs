//! The public blocks a page or a layout can place, and the one check every document passes before any of
//! them mounts.
//!
//! A block is described here and rendered elsewhere: the kit registers a mount function against each
//! descriptor. The command line and the page read the same table and call the same check, so they refuse
//! the same document for the same reason, at the same path.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use calc_skin::{BlockRef, Bound, ExtensionRequirement, Page, PageNode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::CommandArgs;

/// Where a block may sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Region {
    /// The main work area of a view.
    Stage,
    /// The band above the stage: Name Box and formula bar.
    Bridge,
    /// Menus, toolbars, the ribbon and the quick access toolbar.
    Chrome,
    SheetTabs,
    Status,
    /// A docked side panel.
    Dock,
    /// Above everything else: dialogs and menus.
    Overlay,
    /// Inside a `dna.page/1` document.
    Page,
}

/// What a slot's source has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    /// One cell.
    Value,
    /// A table or range read as rows.
    Rows,
    /// A drawing object such as a chart.
    Object,
    /// The block reads whatever the source turns out to be.
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    Read,
    Write,
    ReadWrite,
}

impl Direction {
    pub fn writes(self) -> bool {
        !matches!(self, Self::Read)
    }
}

/// One binding a block takes. A `many` slot stands for any number of bindings under names the author
/// chooses; it takes every name the block does not declare.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotSpec {
    pub name: String,
    pub source_kind: SourceKind,
    pub direction: Direction,
    pub required: bool,
    pub many: bool,
}

impl SlotSpec {
    pub fn read(name: &str, source_kind: SourceKind) -> Self {
        Self {
            name: name.into(),
            source_kind,
            direction: Direction::Read,
            required: true,
            many: false,
        }
    }

    pub fn direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    pub fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    pub fn many(mut self) -> Self {
        self.required = false;
        self.many = true;
        self
    }
}

/// A command a block runs. `args` names the property whose value becomes the command's arguments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockCommand {
    pub id: String,
    pub args: Option<String>,
}

/// Something a block needs from where it runs. When an optional one is missing the block shows
/// `fallback` instead of failing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capability {
    pub name: String,
    pub required: bool,
    pub fallback: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlockFocus {
    /// Never holds focus.
    None,
    /// Its controls are ordinary tab stops.
    Tab,
    /// Owns keyboard entry while focused, as a grid or an editor does.
    Owns,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cardinality {
    Many,
    /// At most one in a document.
    One,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockSpec {
    pub id: String,
    pub version: u32,
    pub label: String,
    pub regions: Vec<Region>,
    /// A JSON Schema of the kind [`crate::commands::Args::Schema`] reads. It is an object schema that
    /// allows no other member.
    pub props_schema: Value,
    pub slots: Vec<SlotSpec>,
    pub commands: Vec<BlockCommand>,
    /// The states the block can show besides its ordinary one.
    pub states: Vec<String>,
    pub capabilities: Vec<Capability>,
    pub focus: BlockFocus,
    pub cardinality: Cardinality,
    /// A `Part` node that passes the check, for documentation and for tests.
    pub example: Value,
}

impl BlockSpec {
    /// A block for the given regions with the optional `label` property and nothing else. The builder
    /// methods and the public fields fill in the rest.
    pub fn new(id: &str, label: &str, regions: &[Region]) -> Self {
        Self {
            regions: regions.to_vec(),
            ..Self::page(id, label, Vec::new())
        }
    }

    /// A page block with the optional `label` property every page part takes.
    fn page(id: &str, label: &str, slots: Vec<SlotSpec>) -> Self {
        Self {
            id: id.into(),
            version: 1,
            label: label.into(),
            regions: vec![Region::Page],
            props_schema: props(&[("label", "string")], &[]),
            slots,
            commands: Vec::new(),
            states: Vec::new(),
            capabilities: Vec::new(),
            focus: BlockFocus::None,
            cardinality: Cardinality::Many,
            example: Value::Null,
        }
    }

    pub fn states(mut self, states: &[&str]) -> Self {
        self.states = states.iter().map(|state| (*state).to_owned()).collect();
        self
    }

    pub fn focus(mut self, focus: BlockFocus) -> Self {
        self.focus = focus;
        self
    }

    pub fn capability(mut self, name: &str, required: bool, fallback: &str) -> Self {
        self.capabilities.push(Capability {
            name: name.into(),
            required,
            fallback: fallback.into(),
        });
        self
    }

    /// Sets the example part from its bindings and properties.
    pub fn example(mut self, bind: Value, props: Value) -> Self {
        self.example = json!({
            "kind": "part",
            "id": format!("{}-1", self.id.rsplit('.').next().unwrap_or(&self.id)),
            "component": self.id,
            "bind": bind,
            "props": props,
        });
        self
    }

    fn slot(&self, name: &str) -> Option<&SlotSpec> {
        self.slots
            .iter()
            .find(|slot| !slot.many && slot.name == name)
            .or_else(|| self.slots.iter().find(|slot| slot.many))
    }
}

/// The `format` of a property that holds ordered command nodes ([`crate::nodes::CommandNode`]).
pub const COMMAND_NODES: &str = "command-nodes";

/// An object schema over the named properties that allows no other member.
pub fn props(members: &[(&str, &str)], required: &[&str]) -> Value {
    let properties: serde_json::Map<String, Value> = members
        .iter()
        .map(|(name, kind)| ((*name).to_owned(), json!({ "type": kind })))
        .collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

fn bound(address: &str) -> Value {
    json!({ "anchor": "00000000-0000-0000-0000-000000000001", "address": address })
}

/// A problem in a document, with the path to it from the document's root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fault {
    pub path: String,
    pub reason: String,
}

impl fmt::Display for Fault {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{} · {}", self.path, self.reason)
    }
}

/// Where a document is being placed, and what is known there.
#[derive(Clone, Copy)]
pub struct Placement<'a> {
    pub region: Region,
    /// The extensions the enclosing skin declares. `None` for a page that stands alone, which has
    /// nowhere to declare them.
    pub requires: Option<&'a [ExtensionRequirement]>,
    /// The commands known there, where they are. With it, a block's commands must be registered
    /// and take the arguments the part supplies.
    pub commands: Option<&'a dyn CommandArgs>,
}

impl Placement<'_> {
    pub fn page() -> Self {
        Self {
            region: Region::Page,
            requires: None,
            commands: None,
        }
    }
}

/// The registered block descriptors, by identifier.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocks {
    specs: BTreeMap<String, BlockSpec>,
}

impl Blocks {
    /// The blocks that are published today: the ones a `dna.page/1` renders. Others join as their mounts
    /// land.
    pub fn standard() -> Self {
        use Direction::ReadWrite;
        use SourceKind::{Any, Object, Rows, Value};
        let bound_states = ["reading", "stale", "refused", "missing"];
        let mut blocks = Self::default();
        for spec in [
            BlockSpec::page("value", "Value", vec![SlotSpec::read("value", Value)])
                .states(&bound_states)
                .example(json!({ "value": bound("Model!B2") }), json!({ "label": "Total" })),
            BlockSpec::page(
                "input",
                "Input",
                vec![SlotSpec::read("value", Value).direction(ReadWrite)],
            )
            .states(&["reading", "stale", "refused", "missing", "invalid", "pending"])
            .focus(BlockFocus::Tab)
            .capability("write", false, "The value is shown read-only")
            .example(json!({ "value": bound("Model!B1") }), json!({ "label": "Rate" })),
            BlockSpec::page(
                "data-frame",
                "Table",
                vec![
                    SlotSpec::read("rows", Rows),
                    SlotSpec::read("summary", Any).optional(),
                ],
            )
            .states(&["reading", "stale", "refused", "missing", "partial"])
            .focus(BlockFocus::Tab)
            .example(json!({ "rows": bound("Sales") }), json!({ "label": "Sales" })),
            BlockSpec::page(
                "notebook-excerpt",
                "Excerpt",
                vec![SlotSpec::read("rows", Rows)],
            )
            .states(&["reading", "stale", "refused", "missing", "partial"])
            .example(json!({ "rows": bound("Model!A1:C12") }), json!({})),
            BlockSpec::page("chart", "Chart", vec![SlotSpec::read("object", Object)])
                .states(&bound_states)
                .example(json!({ "object": bound("Chart 1") }), json!({ "label": "Trend" })),
            {
                let mut spec = BlockSpec::page("range-chart", "Chart of cells", vec![SlotSpec::read("rows", Rows)]).states(&bound_states);
                spec.props_schema = props(&[("label", "string"), ("as", "string")], &[]);
                spec.example(json!({ "rows": bound("Model!A1:B12") }), json!({ "label": "Trend", "as": "line" }))
            },
            {
                let mut spec = BlockSpec::page(
                    "rich-prose",
                    "Text",
                    vec![SlotSpec::read("values", Value).many()],
                )
                .states(&bound_states);
                spec.props_schema = props(&[("label", "string"), ("text", "string")], &[]);
                spec.example(
                    json!({ "total": bound("Model!B2") }),
                    json!({ "text": "The total is {=total}." }),
                )
            },
            BlockSpec::page("scenario-picker", "Scenarios", Vec::new())
                .states(&["reading", "previewing"])
                .focus(BlockFocus::Tab)
                .capability("write", false, "Scenarios are listed and cannot be shown")
                .example(json!({}), json!({ "label": "Scenarios" })),
            {
                let mut spec = BlockSpec::page("action-button", "Action", Vec::new())
                    .focus(BlockFocus::Tab)
                    .capability("macros", false, "Component unavailable");
                spec.props_schema =
                    props(&[("label", "string"), ("procedure", "string")], &["procedure"]);
                spec.commands = vec![BlockCommand {
                    id: "macro.review".into(),
                    args: Some("procedure".into()),
                }];
                spec.example(json!({}), json!({ "label": "Refresh", "procedure": "Refresh" }))
            },
            {
                let mut spec = BlockSpec::page("page-link", "Go to page", Vec::new()).focus(BlockFocus::Tab);
                spec.props_schema = props(&[("label", "string"), ("page", "string")], &["page"]);
                spec.commands = vec![BlockCommand { id: "app.go-to-page".into(), args: Some("page".into()) }];
                spec.example(json!({}), json!({ "label": "See the schedule", "page": "Schedule" }))
            },
            BlockSpec::page("entry-form", "Entry form", vec![SlotSpec::read("rows", Rows)])
                .states(&["reading", "refused", "missing", "invalid"])
                .focus(BlockFocus::Tab)
                .capability("write", false, "The fields are shown and take no entry")
                .example(json!({ "rows": bound("Sales[#All]") }), json!({ "label": "New sale" })),
            BlockSpec::page(
                "clock",
                "Clock",
                ["tick", "rate", "running", "step", "reset", "stopped"]
                    .into_iter()
                    .map(|name| SlotSpec::read(name, Value).direction(ReadWrite))
                    .collect(),
            )
            .states(&["running", "stopped", "refused"])
            .focus(BlockFocus::Tab)
            .capability("write", false, "The clock is shown and cannot be run")
            .example(
                json!({
                    "tick": bound("Clock!B1"), "rate": bound("Clock!B2"),
                    "running": bound("Clock!B3"), "step": bound("Clock!B4"),
                    "reset": bound("Clock!B5"), "stopped": bound("Clock!B6"),
                }),
                json!({ "label": "Clock" }),
            ),
            BlockSpec::page(
                LIVE_TREE,
                "Formula tree",
                vec![SlotSpec::read("expression", Value)],
            )
            .states(&bound_states)
            .example(json!({ "expression": bound("Model!B2") }), json!({})),
        ] {
            blocks.register(spec).expect("the standard blocks are well formed");
        }
        blocks
    }

    /// Adds a descriptor. It is refused when it would leave the table unable to check a document.
    pub fn register(&mut self, spec: BlockSpec) -> Result<(), String> {
        let named = |reason: &str| Err(format!("Block {} {reason}", spec.id));
        if !valid_block_id(&spec.id) {
            return named("has an invalid identifier");
        }
        if spec.version == 0 || spec.label.trim().is_empty() || spec.regions.is_empty() {
            return named("needs a version, a label and a region");
        }
        if spec.props_schema.get("type") != Some(&json!("object"))
            || spec.props_schema.get("additionalProperties") != Some(&Value::Bool(false))
        {
            return named("needs a closed object schema for its properties");
        }
        let mut names = BTreeSet::new();
        if spec.slots.iter().any(|slot| slot.name.trim().is_empty() || !names.insert(&slot.name)) {
            return named("has an unnamed or repeated slot");
        }
        if spec.slots.iter().filter(|slot| slot.many).count() > 1
            || spec.slots.iter().any(|slot| slot.many && (slot.required || slot.direction.writes()))
        {
            return named("can take one optional, read-only slot of many bindings");
        }
        let properties = spec.props_schema.get("properties").and_then(Value::as_object);
        if spec.commands.iter().any(|command| {
            command.id.trim().is_empty()
                || command.args.as_ref().is_some_and(|name| {
                    properties.is_none_or(|properties| !properties.contains_key(name))
                })
        }) {
            return named("names a command without an identifier or without its property");
        }
        if self.specs.contains_key(&spec.id) {
            return named("is registered twice");
        }
        self.specs.insert(spec.id.clone(), spec);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&BlockSpec> {
        self.specs.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &BlockSpec> {
        self.specs.values()
    }

    /// Every problem in the page, in reading order. Empty when the page can mount.
    pub fn page_faults(&self, page: &Page, placement: Placement<'_>) -> Vec<Fault> {
        let mut check = Check::new(self, placement);
        check.page(page, "");
        check.faults
    }
}

/// The names of the shell's own surfaces. A name is kept when it is one of these, or starts with one and a
/// dot or a hyphen.
pub const RESERVED: [&str; 2] = ["trust", "review"];

/// Whether a panel or a block may use this name. The trust prompt and the change review are the shell's own
/// surfaces: nothing a document places can carry their names.
pub fn is_reserved(id: &str) -> bool {
    RESERVED.iter().any(|name| {
        id.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-']))
    })
}

/// The formula tree is the one extension part that ships installed.
pub const LIVE_TREE: &str = "dnakode.live-tree";

/// A component identifier that a signed extension package can declare: dotted lower-case names.
pub fn is_extension_id(id: &str) -> bool {
    id.len() <= 128 && id.contains('.') && id.split('.').all(valid_name)
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_'))
}

fn valid_block_id(id: &str) -> bool {
    valid_name(id) || is_extension_id(id)
}

pub(crate) fn walk<'a>(node: &'a PageNode, path: &str, visit: &mut impl FnMut(&str, &'a PageNode)) {
    visit(path, node);
    match node {
        PageNode::Stack { children }
        | PageNode::Row { children }
        | PageNode::Grid { children, .. }
        | PageNode::Section { children, .. } => {
            for (index, child) in children.iter().enumerate() {
                walk(child, &format!("{path}.children[{index}]"), visit);
            }
        }
        PageNode::Tabs { tabs } => {
            for (index, tab) in tabs.iter().enumerate() {
                walk(&tab.body, &format!("{path}.tabs[{index}].body"), visit);
            }
        }
        PageNode::Part { .. } => {}
    }
}

/// How a fault names a page part, and the member that holds its component.
const PART: (&str, &str) = ("Page part", "component");
/// The same for a block that a view places.
const BLOCK: (&str, &str) = ("Block", "block");

/// One pass over a document. A view keeps one for all its blocks and pages, so a block that is allowed once
/// is counted across them.
pub(crate) struct Check<'a> {
    blocks: &'a Blocks,
    pub(crate) placement: Placement<'a>,
    ids: BTreeSet<&'a str>,
    single: BTreeSet<&'a str>,
    pub(crate) faults: Vec<Fault>,
}

impl<'a> Check<'a> {
    pub(crate) fn new(blocks: &'a Blocks, placement: Placement<'a>) -> Self {
        Self {
            blocks,
            placement,
            ids: BTreeSet::new(),
            single: BTreeSet::new(),
            faults: Vec::new(),
        }
    }

    /// Checks a page whose members start with `prefix`. Its part names are its own.
    pub(crate) fn page(&mut self, page: &'a Page, prefix: &str) {
        let outside = std::mem::take(&mut self.ids);
        if page.title.trim().is_empty() {
            self.fault(format!("{prefix}title"), "A page needs a title");
        }
        self.node(&page.root, &format!("{prefix}root"));
        self.ids = outside;
    }

    /// Checks a block a view places in `region`.
    pub(crate) fn block(&mut self, block: &'a BlockRef, region: Region, path: &str) {
        let inside = std::mem::replace(&mut self.placement.region, region);
        self.placed(BLOCK, path, &block.id, &block.block, &block.bind, &block.props);
        self.placement.region = inside;
    }

    /// Checks a block a view names without properties, such as one of the bands above the stage.
    pub(crate) fn named(&mut self, name: &'a str, region: Region, path: &str) {
        let Some(spec) = self.blocks.get(name) else {
            return self.fault(path, format!("There is no {name} block here"));
        };
        if !spec.regions.contains(&region) {
            self.fault(path, format!("{name} cannot be placed here"));
        }
        if spec.cardinality == Cardinality::One && !self.single.insert(name) {
            self.fault(path, format!("A document takes one {name}"));
        }
    }

    pub(crate) fn fault(&mut self, path: impl Into<String>, reason: impl Into<String>) {
        self.faults.push(Fault {
            path: path.into(),
            reason: reason.into(),
        });
    }

    fn node(&mut self, node: &'a PageNode, path: &str) {
        let mut parts = Vec::new();
        walk(node, path, &mut |path, node| {
            if let PageNode::Part { .. } = node {
                parts.push((path.to_owned(), node));
            }
        });
        for (path, node) in parts {
            if let PageNode::Part { id, component, bind, props } = node {
                self.part(&path, id, component, bind, props);
            }
        }
    }

    fn part(
        &mut self,
        path: &str,
        id: &'a str,
        component: &'a str,
        bind: &'a BTreeMap<String, Bound>,
        props: &'a BTreeMap<String, Value>,
    ) {
        self.placed(PART, path, id, component, bind, props);
    }

    fn placed(
        &mut self,
        (what, member): (&'static str, &'static str),
        path: &str,
        id: &'a str,
        component: &'a str,
        bind: &'a BTreeMap<String, Bound>,
        props: &'a BTreeMap<String, Value>,
    ) {
        if id.trim().is_empty() || !self.ids.insert(id) {
            self.fault(format!("{path}.id"), format!("Invalid or duplicate {} {id}", what.to_lowercase()));
        }
        for (name, bound) in bind {
            if bound.address.trim().is_empty() {
                self.fault(
                    format!("{path}.bind.{name}"),
                    format!("{what} {id} has an empty source address"),
                );
            }
        }
        if component.trim().is_empty() {
            self.fault(format!("{path}.{member}"), format!("{what} {id} needs a {member}"));
            return;
        }
        if is_reserved(component) {
            self.fault(format!("{path}.{member}"), format!("{what} {id} · {component} is the shell's own surface"));
            return;
        }
        let Some(spec) = self.blocks.get(component) else {
            if is_extension_id(component) {
                self.extension((what, member), path, id, component, props);
            } else {
                self.fault(
                    format!("{path}.{member}"),
                    format!("{what} {id} names the unknown {member} {component}"),
                );
            }
            return;
        };
        if !spec.regions.contains(&self.placement.region) {
            self.fault(
                format!("{path}.{member}"),
                format!("{what} {id} · {component} cannot be placed here"),
            );
        }
        if spec.cardinality == Cardinality::One && !self.single.insert(component) {
            self.fault(
                format!("{path}.{member}"),
                format!("{what} {id} · a document takes one {component}"),
            );
        }
        for slot in spec.slots.iter().filter(|slot| slot.required) {
            if !bind.contains_key(&slot.name) {
                self.fault(
                    format!("{path}.bind"),
                    format!("{what} {id} needs the {} binding", slot.name),
                );
            }
        }
        for name in bind.keys() {
            if spec.slot(name).is_none() {
                self.fault(
                    format!("{path}.bind.{name}"),
                    format!("{what} {id} · {component} has no {name} binding"),
                );
            }
        }
        self.props(what, path, id, component, &spec.props_schema, props);
        if let Some(table) = self.placement.commands {
            for command in &spec.commands {
                let args = command
                    .args
                    .as_ref()
                    .and_then(|name| props.get(name))
                    .cloned()
                    .unwrap_or(Value::Null);
                let at = match &command.args {
                    Some(name) => format!("{path}.props.{name}"),
                    None => format!("{path}.{member}"),
                };
                match table.args_of(&command.id) {
                    None => self.fault(
                        at,
                        format!("{what} {id} · command {} is not available", command.id),
                    ),
                    Some(takes) => {
                        if let Err(reason) = takes.check(&args) {
                            self.fault(
                                at,
                                format!("{what} {id} · command {}: {reason}", command.id),
                            );
                        }
                    }
                }
            }
        }
    }

    /// A part of an extension that this table does not describe. It may be installed later, so its
    /// bindings are the extension's to read; the page shows them as tables until then.
    fn extension(
        &mut self,
        (what, member): (&'static str, &'static str),
        path: &str,
        id: &str,
        component: &str,
        props: &BTreeMap<String, Value>,
    ) {
        if let Some(requires) = self.placement.requires
            && !requires.iter().any(|needed| needed.id == component)
        {
            self.fault(
                format!("{path}.{member}"),
                format!("{what} {id} · extension {component} is not among the requirements"),
            );
        }
        self.props(what, path, id, component, &props_of_extension(), props);
    }

    fn props(
        &mut self,
        what: &'static str,
        path: &str,
        id: &str,
        component: &str,
        schema: &Value,
        props: &BTreeMap<String, Value>,
    ) {
        let known = schema.get("properties").and_then(Value::as_object);
        for (name, value) in props {
            let at = format!("{path}.props.{name}");
            match known.and_then(|known| known.get(name)) {
                None => self.fault(at, format!("{what} {id} · {component} has no {name} property")),
                Some(schema) => {
                    if let Err(reason) = crate::commands::fits(schema, value, name) {
                        self.fault(at, format!("{what} {id} · {reason}"));
                    } else if schema.get("format") == Some(&json!(COMMAND_NODES)) {
                        // A property that holds a menu or a toolbar is checked as one, to the node.
                        match serde_json::from_value::<Vec<crate::nodes::CommandNode>>(value.clone()) {
                            Ok(nodes) => {
                                for fault in crate::nodes::check(&nodes, &at, self.placement.commands) {
                                    self.fault(fault.path, format!("{what} {id} · {}", fault.reason));
                                }
                            }
                            Err(error) => self.fault(at, format!("{what} {id} · {name}: {error}")),
                        }
                    }
                }
            }
        }
        for name in schema
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !props.contains_key(name) {
                self.fault(
                    format!("{path}.props"),
                    format!("{what} {id} needs the {name} property"),
                );
            }
        }
    }
}

fn props_of_extension() -> Value {
    props(&[("label", "string")], &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::CommandTable;

    fn page(root: Value) -> Page {
        serde_json::from_value(json!({ "schema": "dna.page/1", "title": "Test", "root": root }))
            .expect("a page")
    }

    fn faults(blocks: &Blocks, root: Value, placement: Placement<'_>) -> Vec<String> {
        blocks
            .page_faults(&page(root), placement)
            .iter()
            .map(Fault::to_string)
            .collect()
    }

    fn part(component: &str, bind: Value, props: Value) -> Value {
        json!({ "kind": "part", "id": "p", "component": component, "bind": bind, "props": props })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__every_standard_block_has_an_example_that_passes_its_own_check() {
        let blocks = Blocks::standard();
        let mut seen = 0;
        for spec in blocks.iter() {
            assert!(!spec.example.is_null(), "{} has no example", spec.id);
            assert_eq!(spec.example["component"], json!(spec.id));
            let found = faults(&blocks, spec.example.clone(), Placement::page());
            assert_eq!(found, Vec::<String>::new(), "{}", spec.id);
            seen += 1;
        }
        assert_eq!(seen, 13);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__a_fault_names_the_path_to_the_slot_the_property_or_the_component() {
        let blocks = Blocks::standard();
        let root = json!({ "kind": "stack", "children": [
            { "kind": "tabs", "tabs": [{ "label": "One", "body":
                { "kind": "part", "id": "a", "component": "value",
                  "bind": { "rows": bound("A1") }, "props": { "colour": "red", "label": 3 } } }] },
            { "kind": "part", "id": "a", "component": "gauge" },
            { "kind": "part", "id": "b", "component": "action-button", "props": {} },
            { "kind": "part", "id": "c", "component": "value", "bind": { "value": bound(" ") } },
        ] });
        assert_eq!(
            faults(&blocks, root, Placement::page()),
            [
                "root.children[0].tabs[0].body.bind · Page part a needs the value binding",
                "root.children[0].tabs[0].body.bind.rows · Page part a · value has no rows binding",
                "root.children[0].tabs[0].body.props.colour · Page part a · value has no colour property",
                "root.children[0].tabs[0].body.props.label · Page part a · label must be string",
                "root.children[1].id · Invalid or duplicate page part a",
                "root.children[1].component · Page part a names the unknown component gauge",
                "root.children[2].props · Page part b needs the procedure property",
                "root.children[3].bind.value · Page part c has an empty source address",
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__region_multiplicity_and_many_slots_are_checked() {
        let mut blocks = Blocks::standard();
        let mut bar = BlockSpec::page("test-bar", "Bar", Vec::new());
        bar.regions = vec![Region::Chrome];
        blocks.register(bar).expect("registered");
        let mut single = BlockSpec::page("test-single", "Single", Vec::new());
        single.cardinality = Cardinality::One;
        blocks.register(single).expect("registered");

        assert_eq!(
            faults(&blocks, part("test-bar", json!({}), json!({})), Placement::page()),
            ["root.component · Page part p · test-bar cannot be placed here"]
        );
        let chrome = Placement { region: Region::Chrome, ..Placement::page() };
        assert_eq!(faults(&blocks, part("test-bar", json!({}), json!({})), chrome), [""; 0]);

        let twice = json!({ "kind": "row", "children": [
            { "kind": "part", "id": "one", "component": "test-single" },
            { "kind": "part", "id": "two", "component": "test-single" },
        ] });
        assert_eq!(
            faults(&blocks, twice, Placement::page()),
            ["root.children[1].component · Page part two · a document takes one test-single"]
        );

        // Prose takes any number of named values; a value part takes only its own slot.
        let prose = part(
            "rich-prose",
            json!({ "a": bound("A1"), "b": bound("B1") }),
            json!({ "text": "{=a} {=b}" }),
        );
        assert_eq!(faults(&blocks, prose, Placement::page()), [""; 0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__an_extension_part_must_be_among_the_skins_requirements() {
        let blocks = Blocks::standard();
        let chart = part("acme.gauge", json!({ "reading": bound("A1") }), json!({ "label": "G" }));
        // A page on its own has nowhere to declare requirements.
        assert_eq!(faults(&blocks, chart.clone(), Placement::page()), [""; 0]);
        let none: [ExtensionRequirement; 0] = [];
        let undeclared = Placement { requires: Some(&none), ..Placement::page() };
        assert_eq!(
            faults(&blocks, chart.clone(), undeclared),
            ["root.component · Page part p · extension acme.gauge is not among the requirements"]
        );
        let needed = [ExtensionRequirement { id: "acme.gauge".into(), version: "1".into() }];
        let declared = Placement { requires: Some(&needed), ..Placement::page() };
        assert_eq!(faults(&blocks, chart, declared), [""; 0]);
        // The installed formula tree is described, so it needs no declaration and has a fixed slot.
        assert_eq!(
            faults(&blocks, part(LIVE_TREE, json!({ "cell": bound("A1") }), json!({})), undeclared),
            [
                "root.bind · Page part p needs the expression binding",
                "root.bind.cell · Page part p · dnakode.live-tree has no cell binding",
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__a_descriptor_that_cannot_check_a_document_is_not_registered() {
        let mut blocks = Blocks::standard();
        let refused = |blocks: &mut Blocks, spec: BlockSpec| blocks.register(spec).unwrap_err();
        assert_eq!(
            refused(&mut blocks, BlockSpec::page("value", "Value", Vec::new())),
            "Block value is registered twice"
        );
        assert_eq!(
            refused(&mut blocks, BlockSpec::page("Bad Id", "Bad", Vec::new())),
            "Block Bad Id has an invalid identifier"
        );
        let mut open = BlockSpec::page("test-open", "Open", Vec::new());
        open.props_schema = json!({ "type": "object" });
        assert_eq!(
            refused(&mut blocks, open),
            "Block test-open needs a closed object schema for its properties"
        );
        let writes = BlockSpec::page(
            "test-many",
            "Many",
            vec![SlotSpec::read("cells", SourceKind::Value).many().direction(Direction::Write)],
        );
        assert_eq!(
            refused(&mut blocks, writes),
            "Block test-many can take one optional, read-only slot of many bindings"
        );
        let mut command = BlockSpec::page("test-command", "Command", Vec::new());
        command.commands = vec![BlockCommand { id: "x.run".into(), args: Some("target".into()) }];
        assert_eq!(
            refused(&mut blocks, command),
            "Block test-command names a command without an identifier or without its property"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y5w7h__with_a_command_table_a_blocks_command_must_be_registered() {
        let blocks = Blocks::standard();
        let button = blocks.get("action-button").expect("published").example.clone();
        let table = CommandTable::default();
        let placed = Placement { commands: Some(&table), ..Placement::page() };
        assert_eq!(
            faults(&blocks, button.clone(), placed),
            ["root.props.procedure · Page part action-button-1 · command macro.review is not available"]
        );
        assert_eq!(faults(&blocks, button, Placement::page()), [""; 0]);
    }
}
