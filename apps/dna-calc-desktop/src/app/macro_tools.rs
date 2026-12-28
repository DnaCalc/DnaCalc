//! The commands of the page for the macros of its workbook: open them in the person's code editor, choose that editor,
//! and let it debug them (`dna_kit::macro_editor`).
use super::{App, Window, files::busy};
use crate::{
    code_editor::{self, Answer, Editor},
    macro_editing::{MacroEditing, Taken, service_program},
};
use calc_platform_desktop::{
    Background,
    dialogs::{self, Buttons, FileFilter, Pressed},
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
};

/// DNA Kode's loader while it checks for .NET or asks about it: DNA Calc goes on meanwhile.
#[derive(Default)]
pub(super) struct DnaKodeStart {
    runs: Cell<bool>,
    /// The project it was to open, and what it came to.
    ended: Background<(PathBuf, Answer)>,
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
        for (project, answer) in self.dna_kode_start.ended.take() {
            self.dna_kode_start.runs.set(false);
            if let Err(why) = self.dna_kode_answered(&project, answer) {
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

    /// Visual Basic: the macros of the workbook on show, in the person's editor. Without a choice DNA Kode opens where
    /// it is installed; else the person is asked once.
    pub(super) fn edit_macros_command(&self) -> Result<(), String> {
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
        let editor = match code_editor::chosen(&self.settings).or_else(code_editor::dna_kode) {
            Some(editor) => Some(editor),
            None => self.ask_for_editor()?,
        };
        match editor {
            Some(editor) => self.open_in(&editor, &project),
            None => {
                let folder = project.parent().unwrap_or(&project);
                dialogs::show_folder(folder);
                self.say_of_macros(&format!("The macros are in {}. Files you save there change this workbook.", folder.display()));
                Ok(())
            }
        }
    }

    fn open_in(&self, editor: &Editor, project: &Path) -> Result<(), String> {
        let start = &self.dna_kode_start;
        if start.runs.get() {
            return Err("DNA Kode is still starting. If it asks a question, its window may be behind this one.".into());
        }
        match editor.open(project)? {
            Some(loader) => {
                start.runs.set(true);
                let project = project.to_owned();
                start.ended.spawn(move || (project, loader.wait()));
            }
            None => self.say_of_macros(&opened_in(&editor.name())),
        }
        Ok(())
    }

    /// DNA Kode's loader has ended.
    fn dna_kode_answered(&self, project: &Path, answer: Answer) -> Result<(), String> {
        match answer {
            Answer::Started(said) => self.say_of_macros(&said.unwrap_or_else(|| opened_in("DNA Kode"))),
            Answer::Cancelled(said) => self.say_of_macros(&said.unwrap_or_else(|| "DNA Kode was not opened.".into())),
            Answer::Restart(said) => self.say_of_macros(
                &said.unwrap_or_else(|| "DNA Kode is ready after a restart of Windows. Save your work, restart, and open the macros again.".into()),
            ),
            Answer::Failed(said) => return Err(said.unwrap_or_else(|| "DNA Kode did not start.".into())),
            Answer::OtherEditor => {
                if let Some(editor) = self.choose_editor()? {
                    // The workbook may have been closed meanwhile, and its folder with it.
                    if project.is_file() {
                        return self.open_in(&editor, project);
                    }
                    self.say_of_macros(&format!("Macros open in {} from now on.", editor.name()));
                }
            }
        }
        Ok(())
    }

    /// `None` when the person has no editor to name: the folder shows then.
    fn ask_for_editor(&self) -> Result<Option<Editor>, String> {
        let asked = {
            let _others = self.asking();
            dialogs::message(
                self.window().frame,
                super::files::TITLE,
                "DNA Calc has no code editor of its own. It opens macros in the editor you like, and takes your edits back into the workbook.\n\n\
                 Do you want to choose your editor now? With No, DNA Calc shows the folder with the macros.",
                Buttons::YesNo,
                false,
            )
        };
        if asked == Pressed::Yes { self.choose_editor() } else { Ok(None) }
    }

    /// The program the person names is the editor from now on. `None` when they cancelled.
    fn choose_editor(&self) -> Result<Option<Editor>, String> {
        let programs = if cfg!(windows) {
            FileFilter { name: "Programs", patterns: "*.exe;*.cmd;*.bat" }
        } else {
            FileFilter { name: "Programs", patterns: "*" }
        };
        let chosen = {
            let _others = self.asking();
            dialogs::open_file(self.window().frame, "Choose your code editor", &[programs])?
        };
        chosen.map(|program| code_editor::choose(&self.settings, program)).transpose()
    }

    pub(super) fn choose_editor_command(&self) -> Result<(), String> {
        if let Some(editor) = self.choose_editor()? {
            self.say_of_macros(&format!("Macros open in {} from now on.", editor.name()));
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

    fn say_of_macros(&self, text: &str) {
        self.post(&format!("desktop:macros:{}", serde_json::json!({ "say": text })), None);
    }
}

fn opened_in(editor: &str) -> String {
    format!("The macros are open in {editor}. Your edits there change this workbook.")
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
