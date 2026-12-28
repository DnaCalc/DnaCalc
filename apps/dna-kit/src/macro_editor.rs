//! The workbook's macros in the person's code editor: Alt+F11 as in Excel. DNA Calc has no editor of its own; its
//! program opens the one the person chose and takes the edits back (docs/user/macros.md). A browser page can do neither.

use crate::{Session, ViewCommand, files, workshop};
use leptos::prelude::*;

pub const EDIT: &str = "macros.edit";
pub const CHOOSE: &str = "macros.choose-editor";
pub const DEBUG: &str = "macros.debug";

#[derive(Clone, Copy, Default)]
struct Stop(RwSignal<bool>);

/// Takes what the program tells the page, as JSON: `say`, a line for the person, or `stopped`, whether a macro is
/// stopped in the debugger.
pub fn hear(session: Session, news: &str) -> Result<(), String> {
    let news: serde_json::Value = serde_json::from_str(news).map_err(|why| why.to_string())?;
    if let Some(text) = news["say"].as_str() {
        session.say(text);
    } else if let Some(stopped) = news["stopped"].as_bool() {
        session.local::<Stop>().0.set(stopped);
    } else {
        return Err(format!("This page does not know {news}"));
    }
    Ok(())
}

/// Whether a macro is stopped in the person's editor.
pub fn stopped(session: Session) -> bool {
    session.local::<Stop>().0.get()
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    let command = |id, label, keys: &'static [&'static str], run: fn(Session) -> Result<(), String>| {
        ViewCommand::global(id, label, keys, move |_| run(session)).when(files::BETWEEN_ENTRIES)
    };
    vec![
        // A page cannot start a program: there the Workshop says what works instead.
        command(EDIT, "Visual Basic", &["Alt+F11"], |session| {
            files::ask(session, EDIT).unwrap_or_else(|| {
                workshop::open(session, workshop::Kind::Vba, false);
                Ok(())
            })
        }),
        command(CHOOSE, "Choose the code editor for macros…", &[], |session| {
            workshop::open(session, workshop::Kind::Vba, true);
            Ok(())
        }),
        command(DEBUG, "Let the code editor debug macros, or stop that", &[], |session| {
            files::ask(session, DEBUG).unwrap_or_else(|| {
                Err("A browser page has no debugger for macros. DNA Calc on your computer lets the editor you choose debug them.".into())
            })
        }),
    ]
}
