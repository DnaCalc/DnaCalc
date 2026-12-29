//! The Workshop: where a person chooses what they write macros, scripts and add-ins in. DNA Calc's program knows the
//! choices and which editors there are (dna-calc-desktop, workshop.rs) and tells the page; a browser page has none of
//! that and only explains. The page itself is dna-shell's workbook/workshop.rs.

use crate::{Session, ViewCommand, files};
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;

pub const OPEN: &str = "workshop.open";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Vba,
    Dotnet,
    Python,
    Java,
    Javascript,
}

impl Kind {
    pub const ALL: [Self; 5] = [Self::Vba, Self::Dotnet, Self::Python, Self::Java, Self::Javascript];

    /// What the program calls it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Vba => "vba",
            Self::Dotnet => "dotnet",
            Self::Python => "python",
            Self::Java => "java",
            Self::Javascript => "javascript",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum System {
    Windows,
    Mac,
    Linux,
}

/// An editor on this computer, or the choice to have the folder shown, which has no name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Editor {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub place: String,
}

/// What the program knows of one kind of code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Known {
    /// What opens it now.
    pub editor: Option<Editor>,
    /// The chosen editor is not where it was, in a sentence.
    pub gone: Option<String>,
    /// Whether the person chose `editor`: DNA Kode opens macros without that.
    pub chosen: bool,
    pub found: Vec<Editor>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Project {
    pub folder: String,
    pub name: String,
    pub kind: Kind,
    /// Whether the folder is still there.
    pub there: bool,
    /// Whether Visual Studio's Run button starts DNA Calc with this Excel-DNA project's add-in. `None` where that doesn't apply.
    #[serde(default)]
    pub run: Option<RunButton>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunButton {
    Has,
    Lacks,
    /// The older kind of project file, for which Visual Studio keeps one program to start, in its own settings.
    Older,
}

/// What the program tells.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Told {
    pub system: System,
    pub kinds: BTreeMap<Kind, Known>,
    pub projects: Vec<Project>,
    /// The Workshop opens here.
    #[serde(default)]
    pub at: Option<Kind>,
    /// What opens once an editor is chosen: `macros`, or the name of a project.
    #[serde(default)]
    pub waits: Option<String>,
    /// Where `xloil install` put xlOil for Excel.
    #[serde(default)]
    pub excel_xloil: Option<String>,
}

#[derive(Clone, Copy, Default)]
struct Workshop {
    at: RwSignal<Option<Kind>>,
    told: RwSignal<Option<Told>>,
    /// The person wants another editor than the one chosen.
    changing: RwSignal<bool>,
}

/// The kind of code on show, or `None` while the Workshop is closed.
pub fn at(session: Session) -> Option<Kind> {
    session.local::<Workshop>().at.get()
}

/// What the program told, or `None` in a browser.
pub fn told(session: Session) -> Option<Told> {
    session.local::<Workshop>().told.get()
}

pub fn changing(session: Session) -> bool {
    session.local::<Workshop>().changing.get()
}

pub fn change(session: Session, changing: bool) {
    session.local::<Workshop>().changing.set(changing);
}

/// Opens the Workshop at this kind of code. `change`: with the editors to choose from.
pub fn open(session: Session, kind: Kind, change: bool) {
    // The program looks which editors there are, and answers.
    if let Some(Err(why)) = files::ask(session, "workshop.look") {
        session.say(why);
    }
    files::show(session, None);
    let workshop = session.local::<Workshop>();
    workshop.changing.set(change);
    workshop.at.set(Some(kind));
}

/// Shows another kind of code in the open Workshop.
pub fn turn_to(session: Session, kind: Kind) {
    let workshop = session.local::<Workshop>();
    workshop.changing.set(false);
    workshop.at.set(Some(kind));
}

pub fn close(session: Session) {
    let workshop = session.local::<Workshop>();
    workshop.at.set(None);
    workshop.told.update(|told| if let Some(told) = told { told.waits = None });
    let _ = files::ask(session, "workshop.close");
}

/// Asks the program for something of the Workshop: `workshop.choose:vba:zed`.
pub fn ask(session: Session, what: &str) -> Result<(), String> {
    files::ask(session, what).unwrap_or_else(|| Err("A browser page cannot do this. DNA Calc on your computer can.".into()))
}

/// Takes what the program tells, as JSON.
pub fn hear(session: Session, told: &str) -> Result<(), String> {
    let told: Told = serde_json::from_str(told).map_err(|why| format!("The Workshop got something else: {why}"))?;
    let workshop = session.local::<Workshop>();
    let waited = workshop.told.with_untracked(|before| before.as_ref().is_some_and(|before| before.waits.is_some()));
    if waited && told.waits.is_none() && told.at.is_none() {
        // What waited for a choice opens now, in front of the sheet.
        workshop.at.set(None);
    }
    if let Some(kind) = told.at {
        files::show(session, None);
        workshop.changing.set(false);
        workshop.at.set(Some(kind));
    }
    workshop.told.set(Some(told));
    Ok(())
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(OPEN, "Workshop: editors for macros, Python and add-in projects", &["Alt+Shift+F11"], move |_| {
            open(session, Kind::Vba, false);
            Ok(())
        })
        .when(files::BETWEEN_ENTRIES),
    ]
}
