//! The add-ins of the program that runs the workbook, and what a person asks of them (dc-flud4, new in 1.45).
//!
//! Add-ins belong to the program, so every workbook it has open can use their functions. The program loads and
//! unloads them after it has answered; [`crate::WorkbookQuery::Addins`] tells how that went.

use serde::{Deserialize, Serialize};

use crate::MacroSecurity;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AddinKind {
    /// Native code: a `.xll`, or a shared library where the program runs on Linux.
    Xll,
    /// A workbook of VBA code: `.xlam` or `.xla`.
    Vba,
    /// A registered COM add-in.
    Com,
    /// An Office Add-in with JavaScript custom functions.
    Office,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddinState {
    NotLoaded,
    /// The person's approval is needed before it may load: see [`AddinSummary::approval`].
    Held,
    Loading,
    Loaded,
    /// Its functions are withdrawn, and it ends once nothing uses it any more.
    Unloading,
    Failed,
}

/// Where the program knows the add-in from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddinOrigin {
    /// A person chose its file on the program's computer.
    File,
    /// A page sent its file. The program keeps it while it runs.
    Page,
    /// The program was started with it.
    Startup,
    /// It is registered on the program's computer.
    Registered,
}

/// What a loaded add-in gives the workbooks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddinFeatures {
    /// The names of its worksheet functions, the first [`AddinFeatures::NAMED`] of them.
    pub functions: Vec<String>,
    /// How many worksheet functions it has.
    pub function_count: usize,
    /// It adds buttons to the ribbon.
    #[serde(default)]
    pub ribbon: bool,
    /// The names of its commands, macros that [`AddinCommand::Run`] runs (new in 1.53): the first
    /// [`AddinFeatures::NAMED`] of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
}

impl AddinFeatures {
    /// The most function names a summary carries.
    pub const NAMED: usize = 200;

    pub fn of(mut functions: Vec<String>, ribbon: bool) -> Self {
        functions.sort_by_key(|name| name.to_lowercase());
        functions.dedup();
        let function_count = functions.len();
        functions.truncate(Self::NAMED);
        Self { functions, function_count, ribbon, commands: Vec::new() }
    }

    /// Excel-DNA registers a command for itself, such as `SyncMacro_9237cce35d3a55ca8d5b89fe18a62fbb`: a name that
    /// ends in an identifier is nothing for a person to run.
    pub fn with_commands(mut self, mut commands: Vec<String>) -> Self {
        commands.retain(|name| {
            let end = name.rsplit_once('_').map_or("", |(_, end)| end);
            end.len() != 32 || !end.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        commands.sort_by_key(|name| name.to_lowercase());
        commands.dedup();
        commands.truncate(Self::NAMED);
        self.commands = commands;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddinSummary {
    /// Names the add-in in an [`AddinCommand`] while the program runs.
    pub id: String,
    pub kind: AddinKind,
    pub label: String,
    pub state: AddinState,
    pub origin: AddinOrigin,
    /// The file or the registered name.
    pub place: String,
    pub features: AddinFeatures,
    /// Why it needs the person's approval, when it is [`AddinState::Held`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<String>,
    /// What went wrong the last time it was loaded or unloaded, or one of its commands ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What it left undone while it loaded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Whether Windows compatibility is on for it (new in 1.77), or `None` where that choice doesn't exist: on Windows,
    /// and for a kind that runs the same everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows_compatibility: Option<bool>,
    /// Its macro security (new in 1.79), or `None` where the program keeps no choice for one add-in: on pages, and while
    /// the level is pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security: Option<AddinSecurity>,
}

/// The person's own macro security for one add-in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddinSecurity {
    /// What they chose, or `None` for the default.
    pub own: Option<MacroSecurity>,
    /// What they can choose.
    pub levels: Vec<MacroSecurity>,
    /// The person's default for workbooks and add-ins, which holds while they chose nothing here (new in 1.109).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<MacroSecurity>,
}

/// How a kind of add-in is added to the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddinWay {
    /// [`AddinCommand::Browse`]: the program shows its own file dialog.
    Browse,
    /// [`crate::WorkbookRequest::OfferAddin`]: the page sends the file.
    Send,
    /// The program lists the ones it finds registered.
    Listed,
    /// This program cannot load the kind.
    Refused { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddinRoute {
    pub kind: AddinKind,
    pub way: AddinWay,
}

/// The answer to [`crate::WorkbookQuery::Addins`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddinList {
    pub addins: Vec<AddinSummary>,
    pub routes: Vec<AddinRoute>,
    /// Why the last file a person chose was not added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

impl AddinList {
    pub fn way(&self, kind: AddinKind) -> Option<&AddinWay> {
        self.routes.iter().find(|route| route.kind == kind).map(|route| &route.way)
    }
}

/// Only a person can ask for one: an agent and a read-only page are refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddinCommand {
    /// Show the program's file dialog, then list and load what the person chooses.
    Browse,
    /// `approved` is the person's answer to [`AddinSummary::approval`].
    Load {
        id: String,
        #[serde(default)]
        approved: bool,
    },
    Unload { id: String },
    /// Take one that is not loaded off the list. Its file stays.
    Remove { id: String },
    /// Run one of a loaded add-in's [`AddinFeatures::commands`] on this workbook (new in 1.53). It can change
    /// the workbook, so a page that may not is refused.
    Run { id: String, command: String },
    /// Turn Windows compatibility on or off for an add-in that is not loaded (new in 1.77): the program then loads one
    /// that was made for Windows as well as it can.
    WindowsCompatibility { id: String, on: bool },
    /// The person's own macro security for an add-in that is not loaded, one of [`AddinSecurity::levels`], or `None` for
    /// the default (new in 1.79).
    MacroSecurity { id: String, level: Option<MacroSecurity> },
}
