//! The commands of the page for the macros of its workbook: open them in the person's code editor, and let it debug them
//! (`dna_kit::macro_editor`). The editor is chosen in the Workshop (workshop.rs).
use super::{App, Window, files::busy, workshop::Waiting};
use crate::{
    code_editor::{Answer, Editor},
    macro_editing::{MacroEditing, Taken, service_program},
    workshop::{Kind, Opens},
};
use calc_platform_desktop::{Background, dialogs};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
};

/// DNA Calc IDE's loader while it checks for .NET or asks about it: DNA Calc goes on meanwhile.
#[derive(Default)]
pub(super) struct CalcIdeStart {
    runs: Cell<bool>,
    /// What it was to open, and what it came to.
    ended: Background<(PathBuf, Task, Answer)>,
}

/// What an editor opens.
#[derive(Clone, Debug)]
pub(super) enum Task {
    /// The macros of a workbook. `new`: DNA Calc IDE opens them without the person's choice, which is said once.
    Macros { new: bool },
    /// A project of the Workshop, by its name.
    Project(String),
}

impl Task {
    fn opened_in(&self, editor: &str) -> String {
        match self {
            Self::Macros { new: true } => format!("Macros open in {editor}, and your edits there change this workbook. You can change that in the Workshop, on the Developer tab."),
            Self::Macros { new: false } => format!("The macros are open in {editor}. Your edits there change this workbook."),
            Self::Project(name) => format!("{name} is open in {editor}."),
        }
    }
}

/// What a window has of the macros of its workbook outside the program.
pub(super) struct WindowMacros {
    /// The macros go to an editor: `--edit-macros` for every workbook, or the command for this one.
    wanted: Cell<bool>,
    always: bool,
    pub(super) editing: RefCell<Option<MacroEditing>>,
    /// The workbook last tried, so that a refusal is reported once.
    tried: Cell<Option<calc_skin::WorkbookId>>,
    /// The page shows that a macro is stopped in the debugger.
    stopped: Cell<bool>,
}

impl WindowMacros {
    pub(super) fn new(always: bool) -> Self {
        Self {
            wanted: Cell::new(always),
            always,
            editing: RefCell::default(),
            tried: Cell::default(),
            stopped: Cell::default(),
        }
    }
}

impl App {
    /// The macros of each window's workbook go to a folder for a code editor where that was asked for, and the editor's
    /// edits come into the workbook. Another file opened in the window ends the editing.
    pub(super) fn sync_macro_editing(&self) {
        for (what, task, answer) in self.calc_ide_start.ended.take() {
            self.calc_ide_start.runs.set(false);
            if let Err(why) = self.calc_ide_answered(what, &task, answer) {
                self.tell(&why);
            }
        }
        for window in self.open_windows() {
            if let Err(why) = self.edit_macros_of(&window) {
                eprintln!("dna-calc-desktop: {why}");
            }
        }
    }

    /// Takes what the editor did into the workbook of `window`, or starts the editing when it is wanted and not yet
    /// tried.
    fn edit_macros_of(&self, window: &Window) -> Result<(), String> {
        let macros = &window.macros;
        let (Ok(mut editing), Ok(carrier)) = (macros.editing.try_borrow_mut(), window.skin.try_borrow()) else {
            return Ok(());
        };
        let Some(host) = carrier.primary().map(|wire| wire.host()) else {
            *editing = None;
            return Ok(());
        };
        if editing.as_ref().is_some_and(|current| !current.edits(host)) {
            *editing = None;
            macros.wanted.set(macros.always);
        }
        if let Some(current) = editing.as_mut() {
            if current.tick(host).map_err(|why| format!("an edit of the macros is not in the workbook: {why}"))? == Taken::Edits {
                // The debugger holds the code from before: it starts again on the new code.
                self.debug_again(host)?;
            }
            return Ok(());
        }
        let Some(workbook) = host.workbook_id() else { return Ok(()) };
        if !macros.wanted.get() || macros.tried.replace(Some(workbook)) == Some(workbook) {
            return Ok(());
        }
        let started = MacroEditing::start(host, service_program().as_deref())?;
        eprintln!("dna-calc-desktop: the workbook's macros, for a code editor: {}", started.project().display());
        *editing = Some(started);
        // The debugger learns where the modules' files are when it starts.
        self.debug_again(host)
    }

    /// Ends the debugging of this workbook, for the next tick to start it again.
    fn debug_again(&self, host: &calc_skin_host::SkinHost) -> Result<(), String> {
        if let Ok(mut debugging) = self.vba_debugging.try_borrow_mut()
            && debugging.take_if(|debugging| debugging.debugs(host)).is_some()
        {
            self.vba_debug_tried.set(None);
            host.end_vba_debugging().map_err(|why| format!("the macros still run as they were: {why}"))?;
        }
        Ok(())
    }

    /// Visual Basic: the macros of the workbook on show, in the person's editor. The Workshop opens where none is chosen
    /// or the chosen one is gone.
    pub(super) fn edit_macros_command(&self) -> Result<(), String> {
        let opens = self.opens(Kind::Vba);
        if matches!(opens, Opens::Asks | Opens::Gone(_)) {
            self.ask_in_workshop(Kind::Vba, Waiting::Macros);
            return Ok(());
        }
        let window = self.window();
        window.macros.wanted.set(true);
        if window.macros.editing.try_borrow().map_err(|_| busy())?.is_none() {
            window.macros.tried.set(None);
            if let Err(why) = self.edit_macros_of(&window) {
                window.macros.wanted.set(window.macros.always);
                return Err(why);
            }
        }
        let project = match window.macros.editing.try_borrow().map_err(|_| busy())?.as_ref() {
            Some(editing) => editing.project().to_owned(),
            None => return Err(busy()),
        };
        if let Opens::In(id, editor) = opens {
            return self.start_editor(&editor, &project, Task::Macros { new: self.tell_of_calc_ide(&id) });
        }
        let folder = project.parent().unwrap_or(&project);
        dialogs::show_folder(folder);
        self.say_of_macros(&format!("The macros are in {}. Files you save there change this workbook.", folder.display()));
        Ok(())
    }

    /// Opens `what` in the editor: a workbook's project file, or the file or folder of a project.
    pub(super) fn start_editor(&self, editor: &Editor, what: &Path, task: Task) -> Result<(), String> {
        let start = &self.calc_ide_start;
        if start.runs.get() {
            return Err("DNA Calc IDE is still starting. If it asks a question, its window may be behind this one.".into());
        }
        let started = match task {
            Task::Macros { .. } => editor.open(what)?,
            Task::Project(_) => editor.start(what)?,
        };
        match started {
            Some(loader) => {
                start.runs.set(true);
                let what = what.to_owned();
                start.ended.spawn(move || (what, task, loader.wait()));
            }
            None => self.say_of_macros(&task.opened_in(editor.name())),
        }
        Ok(())
    }

    /// DNA Calc IDE's loader has ended.
    fn calc_ide_answered(&self, what: PathBuf, task: &Task, answer: Answer) -> Result<(), String> {
        match answer {
            // The loader knows nothing of the Workshop.
            Answer::Started(said) => {
                let own = matches!(task, Task::Macros { new: true });
                self.say_of_macros(&said.filter(|_| !own).unwrap_or_else(|| task.opened_in("DNA Calc IDE")));
            }
            Answer::Cancelled(said) => self.say_of_macros(&said.unwrap_or_else(|| "DNA Calc IDE was not opened.".into())),
            Answer::Restart(said) => self.say_of_macros(
                &said.unwrap_or_else(|| "DNA Calc IDE is ready after a restart of Windows. Save your work, restart, and open the macros again.".into()),
            ),
            Answer::Failed(said) => return Err(said.unwrap_or_else(|| "DNA Calc IDE did not start.".into())),
            Answer::OtherEditor => match task {
                Task::Macros { .. } => self.ask_in_workshop(Kind::Vba, Waiting::Macros),
                Task::Project(_) => {
                    let folder = if what.is_dir() { what } else { what.parent().unwrap_or(&what).to_owned() };
                    self.ask_in_workshop(Kind::Dotnet, Waiting::Project(folder, Kind::Dotnet));
                }
            },
        }
        Ok(())
    }

    /// Debugging of the running macros, on or off.
    pub(super) fn debug_macros_command(&self) -> Result<(), String> {
        let shown = self.window();
        if self.debug_vba.get() {
            self.debug_vba.set(false);
            self.vba_debug_tried.set(None);
            let debugging = self.vba_debugging.try_borrow_mut().map_err(|_| busy())?.take();
            if debugging.is_some() {
                drop(debugging);
                let carrier = shown.skin.try_borrow().map_err(|_| busy())?;
                carrier.primary().ok_or_else(busy)?.host().end_vba_debugging()?;
            }
            self.say_of_macros("Editors can no longer stop in the macros.");
            return Ok(());
        }
        {
            let carrier = shown.skin.try_borrow().map_err(|_| busy())?;
            if !carrier.primary().ok_or_else(busy)?.host().file_macros_enabled() {
                return Err("The macros of this workbook are off. Turn them on first, then let your editor debug them.".into());
            }
        }
        self.debug_vba.set(true);
        self.vba_debug_tried.set(None);
        self.sync_vba_debugging();
        if self.vba_debugging.try_borrow().map_err(|_| busy())?.is_none() {
            self.debug_vba.set(false);
            return Err("The debugger did not start.".into());
        }
        self.say_of_macros(&format!(
            "Your editor can now stop in the macros: attach it to process {}. Their variables are empty again.",
            std::process::id(),
        ));
        Ok(())
    }

    pub(super) fn say_of_macros(&self, text: &str) {
        self.post(&format!("desktop:macros:{}", serde_json::json!({ "say": text })), None);
    }
}

impl Window {
    /// Says in the page that a macro is stopped in the debugger, for as long as it is: the window takes few commands
    /// meanwhile, and the person may have the editor behind it. The timer doesn't run at a stop, so the stop's own pump
    /// begins this and the next tick ends it.
    pub(super) fn show_macro_stop(&self, stopped: bool) {
        if self.macros.stopped.replace(stopped) != stopped
            && let Some(web) = &self.web
            && let Err(why) = web.post(&format!("desktop:macros:{}", serde_json::json!({ "stopped": stopped })), None)
        {
            eprintln!("dna-calc-desktop: {why}");
        }
    }
}
