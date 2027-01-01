//! The workbook's file commands: New, Open, Save, Save As, Print, Close and Options, and the File page
//! that lists them (UI_PLAN U2.04). Every window has the same commands. What carries them out differs:
//! DNA Calc's own window has the program's dialogs and knows where the file is; a browser page has a
//! file chooser and downloads, and can never write to the file a workbook came from.

use crate::commands::NOT_IN_THIS_WINDOW;
use crate::workbook_open::{self, Next};
use crate::{Session, ViewCommand};
use calc_skin::{Capability, Refusal};
use leptos::prelude::*;
use std::rc::Rc;

/// Opens and closes the File page.
pub const PAGE: &str = "file.page";
pub const NEW: &str = "file.new";
pub const OPEN: &str = "file.open";
pub const SAVE: &str = "file.save";
pub const SAVE_AS: &str = "file.save-as";
pub const DOWNLOAD: &str = "file.download-copy";
pub const PRINT: &str = "file.print";
pub const CLOSE: &str = "file.close";
pub const OPTIONS: &str = "file.options";

/// Anywhere but in an entry: also in a Notebook, whose own mode is not Ready, and with an object selected.
pub(crate) const BETWEEN_ENTRIES: &str = "!editing && !mode:key-tips";

/// The block that shows the printed pages, and the command that opens it for the sheet on show.
const PREVIEW: &str = "print-preview";
const PRINT_SHEET: &str = "classic.print-preview";
/// What the program calls closing its window.
const CLOSE_WINDOW: &str = "window.close";

type Ask = Rc<dyn Fn(&str) -> Result<(), String>>;
/// The names and contents of files a person chose, or why they could not be read.
type Chosen = Box<dyn FnOnce(Result<Vec<(String, Vec<u8>)>, String>)>;

/// What carries out the file commands in this window.
#[derive(Clone)]
pub struct Carrier {
    /// The program around the page, which takes a command by its name, some with what they are about after a `:`. `None` in a browser.
    pub program: Option<Ask>,
    /// Shows the browser's file chooser. Browsers allow it only while a key press or a click is handled.
    pub choose: Rc<dyn Fn() -> Result<(), String>>,
    /// Reads the files a file input's `change` event brings.
    pub read: Rc<dyn Fn(&leptos::ev::Event, Chosen)>,
    /// Gives the person a file by its name and content.
    pub download: Rc<dyn Fn(&str, &[u8]) -> Result<(), String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Info,
    Options,
}

#[derive(Clone, Copy, Default)]
struct Files {
    page: RwSignal<Option<Section>>,
    program: RwSignal<bool>,
    served: RwSignal<bool>,
    carrier: StoredValue<Option<Carrier>, LocalStorage>,
}

/// Names what carries out this window's file commands. Until then they refuse.
pub fn serve(session: Session, carrier: Carrier) {
    let files = session.local::<Files>();
    files.program.set(carrier.program.is_some());
    let download = carrier.download.clone();
    session.on_written_file(move |name, bytes| match download(&name, &bytes) {
        Ok(()) => session.say(format!("A macro wrote {name}. It is in your downloads.")),
        Err(why) => session.refuse(Refusal::Transport(why)),
    });
    files.carrier.set_value(Some(carrier));
    files.served.set(true);
}

fn carrier(session: Session) -> Result<Carrier, String> {
    session.local::<Files>().carrier.get_value().ok_or_else(|| "This window has no files to open or save.".into())
}

/// Reads the files a file input just got, with this window's carrier.
pub(crate) fn read(session: Session, event: &leptos::ev::Event, done: impl FnOnce(Result<Vec<(String, Vec<u8>)>, String>) + 'static) {
    match carrier(session) {
        Ok(carrier) => (carrier.read)(event, Box::new(done)),
        Err(why) => done(Err(why)),
    }
}

/// Gives the person a file with this window's carrier.
pub(crate) fn give(session: Session, name: &str, bytes: &[u8]) -> Result<(), String> {
    (carrier(session)?.download)(name, bytes)
}

/// Asks the program around the page, or says there is none.
pub(crate) fn ask(session: Session, command: &str) -> Option<Result<(), String>> {
    match carrier(session) {
        Ok(carrier) => carrier.program.map(|program| program(command)),
        Err(why) => Some(Err(why)),
    }
}

/// The part of the File page on show, or `None` while it is closed.
pub fn page(session: Session) -> Option<Section> {
    session.local::<Files>().page.get()
}

/// Shows a part of the File page, or closes it.
pub fn show(session: Session, section: Option<Section>) {
    session.local::<Files>().page.set(section);
}

/// Whether DNA Calc's own window is around this page.
pub fn in_program(session: Session) -> bool {
    session.local::<Files>().program.get()
}

/// Why this window cannot do what `command` asks, in words for the person. Every menu and button shows it.
pub fn limit(session: Session, command: &str) -> Option<String> {
    let why = match command {
        // Read as a signal, so that a menu follows a window that gets its files later.
        OPEN | SAVE | SAVE_AS | DOWNLOAD if !session.local::<Files>().served.get() => NOT_IN_THIS_WINDOW,
        SAVE if !in_program(session) => {
            "A browser page cannot write to the file a workbook came from. Save As downloads a copy."
        }
        PRINT if session.summary().is_some_and(|book| !book.capabilities.supported.contains(&Capability::Printing)) => {
            "Printing is not allowed here."
        }
        PRINT if !session.layout().places(PREVIEW) => "This view cannot print. Go to a view that shows the worksheet.",
        _ => return None,
    };
    Some(why.into())
}

/// What a command does here, where its name alone could be taken for more.
pub fn detail(session: Session, command: &str) -> Option<&'static str> {
    match command {
        SAVE_AS if !in_program(session) => Some("Downloads a copy. The file you opened stays as it was."),
        CLOSE if !in_program(session) && session.opens_beside() => Some("The last one leaves an empty workbook."),
        CLOSE if !in_program(session) => Some("An empty workbook takes its place."),
        _ => None,
    }
}

/// Opens an empty workbook as Open does a file.
fn blank(session: Session, next: Next) {
    session.blank_workbook(move |result| match result {
        Ok((name, bytes)) => workbook_open::replace(session, next, name, bytes),
        Err(reason) => session.refuse(reason),
    });
}

fn download(session: Session) -> Result<(), String> {
    let carrier = carrier(session)?;
    session.save_copy(move |result| {
        let saved = result
            .and_then(|(name, bytes)| (carrier.download)(&name, &bytes).map(|()| name).map_err(Refusal::Transport));
        match saved {
            Ok(name) => session.say(format!("Downloaded {name}. The workbook on show still has its own name.")),
            Err(reason) => session.refuse(reason),
        }
    });
    Ok(())
}

fn run(session: Session, command: &'static str) -> Result<(), String> {
    match command {
        NEW => blank(session, Next::New),
        OPEN => return ask(session, OPEN).unwrap_or_else(|| (carrier(session)?.choose)()),
        SAVE => return ask(session, SAVE).unwrap_or(Ok(())),
        SAVE_AS => return ask(session, SAVE_AS).unwrap_or_else(|| download(session)),
        PRINT => return session.command(PRINT_SHEET).map_err(|error| session.command_error(&error)),
        CLOSE => match ask(session, CLOSE_WINDOW) {
            Some(asked) => return asked,
            None if session.opens_beside() => workbook_open::close(session),
            None => blank(session, Next::Closed),
        },
        _ => return download(session),
    }
    Ok(())
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    let page = session.local::<Files>().page;
    let mut commands = vec![
        ViewCommand::global(PAGE, "File", &[], move |_| {
            page.update(|page| *page = page.is_none().then_some(Section::Info));
            Ok(())
        })
        .when(BETWEEN_ENTRIES),
        ViewCommand::global(OPTIONS, "Options", &[], move |_| {
            page.set(Some(Section::Options));
            Ok(())
        })
        .when(BETWEEN_ENTRIES),
    ];
    let keys: [(&str, &str, &[&str]); 7] = [
        (NEW, "New", &["Ctrl+N"]),
        (OPEN, "Open", &["Ctrl+O", "Ctrl+F12"]),
        (SAVE, "Save", &["Ctrl+S", "Shift+F12", "Alt+Shift+F2"]),
        (SAVE_AS, "Save As", &["F12", "Alt+F2"]),
        (DOWNLOAD, "Download a copy", &[]),
        (PRINT, "Print", &[]),
        (CLOSE, "Close", &["Ctrl+W", "Ctrl+F4"]),
    ];
    commands.extend(keys.into_iter().map(|(id, label, chords)| {
        ViewCommand::global(id, label, chords, move |_| {
            if let Some(why) = untrack(|| limit(session, id)) {
                return Err(why);
            }
            page.set(None);
            run(session, id)
        })
        .when(BETWEEN_ENTRIES)
    }));
    commands
}
