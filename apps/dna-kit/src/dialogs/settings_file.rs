//! Import and export of the person's ribbon and toolbar as the customization file of Excel (`.exportedUI`), which
//! Excel's own Import/Export takes and writes too.
//!
//! A file is read first and nothing changes. The question says what it replaces and what of it cannot be taken.

use calc_skin::CustomizationFormat;
use dna_skin_runtime::qat::QatPlacement;
use dna_skin_runtime::ribbon::customize::Layer;
use dna_skin_runtime::ribbon::settings;
use leptos::prelude::*;
use serde_json::Value;

use super::customize_ribbon;
use crate::arrange;
use crate::commands::{Args, CommandId, Invocation};
use crate::dialog::piece::{Piece, known};
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Spec, Tab, Target};
use crate::{Session, ViewCommand, files};

/// Chooses a file. With `true` it takes the file that was read last.
pub const IMPORT: &str = "ribbon.import";
pub const EXPORT: &str = "ribbon.export";

const NOTES: FieldId = "import.notes";

#[derive(Clone)]
struct Read {
    layer: Option<Layer>,
    toolbar: Option<Vec<QatPlacement>>,
    notes: Vec<String>,
}

#[derive(Clone, Copy, Default)]
struct Held {
    chooser: NodeRef<leptos::html::Input>,
    read: StoredValue<Option<Read>>,
}

static QUESTION: Family = Family {
    id: "import-customizations",
    command: IMPORT,
    label: "Import customizations",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "import-customizations",
        title: "Import customizations",
        accept: "Yes",
        tabs: vec![Tab {
            id: "import-customizations",
            label: "Import customizations",
            fields: vec![
                Field::new("import.question", "Replace all your ribbon and Quick Access Toolbar customizations with those of the file?", Kind::Note),
                Field::new(NOTES, "", Kind::Own(&MISSED)),
            ],
        }],
    },
    begin: Family::no_read,
    poll: Family::ready,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: |_, _| Ok(Commit::Command(IMPORT, Value::Bool(true))),
    done: Family::no_done,
    modal: true,
};

/// What the file has that DNA Calc doesn't take.
static MISSED: Own = Own::drawn(|session| {
    let mut piece = Piece::default();
    let notes = session.local::<Held>().read.with_value(|read| read.as_ref().map(|read| read.notes.clone())).unwrap_or_default();
    if !notes.is_empty() {
        let text = std::iter::once("Not taken from the file:".to_owned()).chain(notes.iter().map(|note| format!("•  {note}")));
        piece.text("notes", &text.collect::<Vec<_>>().join("\n"), 0., 0., false, 300.).marks = known("import-notes");
    }
    piece
});

fn apply(session: Session) -> Result<(), String> {
    let read = session.local::<Held>().read.try_update_value(Option::take).flatten().ok_or("Choose a customization file first.")?;
    arrange::ribbon::change(session, read.layer)?;
    match read.toolbar {
        Some(placements) => arrange::qat::change(session, |toolbar| {
            toolbar.placements = placements;
            Ok(())
        })?,
        None => arrange::qat::reset(session)?,
    }
    session.command(customize_ribbon::COMMAND).map_err(|error| session.command_error(&error))
}

fn read(session: Session, name: &str, bytes: Vec<u8>) {
    let format = if name.to_lowercase().ends_with(".officeui") { CustomizationFormat::OfficeUi } else { CustomizationFormat::ExportedUi };
    session.read_customization(format, bytes, move |file| match file {
        Ok(file) => {
            let (layer, toolbar, notes) = settings::taken(&file);
            session.local::<Held>().read.set_value(Some(Read { layer, toolbar, notes }));
            if let Err(why) = dialog::open_with_target(session, &QUESTION, || Target::selection(session)) {
                session.say(why);
            }
        }
        Err(reason) => session.refuse(reason),
    });
}

fn export(session: Session) {
    let layer = untrack(|| arrange::ribbon::layer(session));
    let toolbar = untrack(|| arrange::qat::own(session));
    let written = settings::exported(layer.as_ref(), toolbar.as_ref());
    session.read_customization(CustomizationFormat::ExportedUi, settings::EMPTY.to_vec(), move |file| match file {
        Ok(file) => session.write_customization(file.revision, written.edits, CustomizationFormat::ExportedUi, move |file| {
            match file.map_err(crate::refusal_text).and_then(|(name, bytes)| files::give(session, &name, &bytes).map(|()| name)) {
                Ok(name) if written.notes.is_empty() => session.say(format!("Downloaded {name}.")),
                Ok(name) => session.say(format!("Downloaded {name} without this: {}.", written.notes.join("; "))),
                Err(why) => session.say(why),
            }
        }),
        Err(reason) => session.refuse(reason),
    });
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(IMPORT, "Import customization file", &[], move |invocation| {
            if invocation.args == Value::Bool(true) {
                return apply(session);
            }
            session.local::<Held>().chooser.get_untracked().ok_or("This window has no file chooser.")?.click();
            Ok(())
        })
        .args(Args::Any),
        ViewCommand::global(EXPORT, "Export all customizations", &[], move |_| {
            export(session);
            Ok(())
        }),
    ]
}

/// What the dialogs' two buttons do.
pub(super) fn run(session: Session, command: &'static str) {
    if let Err(error) = session.run(&Invocation { command: CommandId::new(command), args: Value::Null }) {
        dialog::say(session, session.command_error(&error));
    }
}

/// The file chooser, out of sight. A window mounts it once.
pub fn chooser(session: Session) -> impl IntoView {
    let input = session.local::<Held>().chooser;
    view! {
        <input type="file" hidden=true accept=".exportedUI,.officeUI" data-dnacalc="import-customizations" node_ref=input
            on:change=move |event| files::read(session, &event, move |files| match files {
                Ok(files) => for (name, bytes) in files.into_iter().take(1) {
                    read(session, &name, bytes);
                },
                Err(why) => session.say(why),
            })/>
    }
}
