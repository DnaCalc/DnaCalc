//! The Workshop in the running program: what its page asks for, and the project or macros that wait for an editor to be
//! chosen. The choices and how editors are found are `workshop.rs`'.
use super::{App, macro_tools::Task};
use crate::workshop::{Choices, Computer, CALC_IDE, FOLDER, Kind, Opens, project_file};
use calc_platform_desktop::dialogs::{self, FileFilter, FileQuestion, FileUse};
use std::path::{Path, PathBuf};

/// The pages on the web that the Workshop leads to. The page of DNA Calc names one, and never an address.
const PAGES: [(&str, &str); 12] = [
    ("editors", "https://github.com/DnaCalc/CalcVBA/blob/master/docs/reference/EDITORS.md"),
    ("vs-code", "https://code.visualstudio.com/download"),
    ("dotnet", "https://dotnet.microsoft.com/download"),
    ("visual-studio", "https://visualstudio.microsoft.com/downloads/"),
    ("debug", "https://github.com/DnaCalc/DnaCalc/blob/master/docs/user/workshop.md#visual-studio"),
    ("excel-dna", "https://excel-dna.net"),
    ("xloil", "https://xloil.readthedocs.io"),
    ("pyxll", "https://www.pyxll.com"),
    ("jinx", "https://exceljava.com"),
    ("office-js", "https://learn.microsoft.com/office/dev/add-ins/"),
    ("add-ins", "https://github.com/DnaCalc/DnaCalc/blob/master/docs/user/add-ins.md#which-add-ins-load-where"),
    ("help", "https://github.com/DnaCalc/DnaCalc/blob/master/docs/user/workshop.md"),
];

/// What opens once the person has chosen an editor for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Waiting {
    Macros,
    Project(PathBuf, Kind),
}

impl App {
    fn choices(&self) -> Choices {
        let (choices, spoiled) = Choices::read(&self.settings);
        if spoiled {
            self.say_of_macros("DNA Calc could not read what you chose in the Workshop, so nothing is chosen there now. The old file is kept as workshop.json.unreadable.");
        }
        choices
    }

    pub(super) fn opens(&self, kind: Kind) -> Opens {
        self.choices().opens(kind, self.options.editor.as_deref(), &Computer::this())
    }

    /// Tells the page of the window on show what is chosen and what there is. `at`: it opens the Workshop there.
    fn show_workshop(&self, at: Option<Kind>) {
        let mut told = self.choices().shown(&Computer::this(), self.options.editor.as_deref());
        told["at"] = at.map(Kind::id).into();
        told["waits"] = match &*self.waiting.borrow() {
            Some(Waiting::Macros) => "macros".into(),
            Some(Waiting::Project(folder, _)) => folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into(),
            None => serde_json::Value::Null,
        };
        told["excel_xloil"] = xloil_for_excel().map(|file| file.to_string_lossy().into_owned()).into();
        self.post(&format!("desktop:workshop:{told}"), None);
    }

    /// Opens the Workshop for a choice, after which `waiting` opens.
    pub(super) fn ask_in_workshop(&self, kind: Kind, waiting: Waiting) {
        self.waiting.replace(Some(waiting));
        self.show_workshop(Some(kind));
    }

    /// `desktop:workshop.<command>` of the page.
    pub(super) fn workshop_command(&self, command: &str) -> Result<(), String> {
        let (verb, rest) = command.split_once(':').unwrap_or((command, ""));
        let kind = |id: &str| Kind::named(id).ok_or_else(|| format!("The Workshop has no {id:?}"));
        match verb {
            // The page opens the Workshop by itself: nothing waits.
            "look" => drop(self.waiting.take()),
            "close" => {
                self.waiting.take();
                return Ok(());
            }
            "choose" => {
                let (of, editor) = rest.split_once(':').ok_or("No editor is named")?;
                let of = kind(of)?;
                let known = editor == FOLDER || Computer::this().editors(of, &self.choices()).iter().any(|(id, _)| id == editor);
                if !known {
                    return Err("That editor is no longer there.".into());
                }
                Choices::change(&self.settings, |choices| choices.choose(of, editor))?;
                let opened = self.chosen(of);
                self.show_workshop(None);
                return opened;
            }
            "point" => {
                let of = kind(rest)?;
                let Some(program) = self.ask_for_program()? else { return Ok(()) };
                Choices::change(&self.settings, |choices| choices.point(&Computer::this(), of, &program))?;
                let opened = self.chosen(of);
                self.show_workshop(None);
                return opened;
            }
            "forget" => {
                let of = kind(rest)?;
                Choices::change(&self.settings, |choices| choices.forget(of))?;
            }
            "start-again" => drop(Choices::change(&self.settings, Choices::start_again)?),
            "add" => {
                let of = kind(rest)?;
                let Some(folder) = self.ask_for_folder()? else { return Ok(()) };
                Choices::change(&self.settings, |choices| choices.opened(&folder, of))?;
            }
            "open" => return self.open_project(rest),
            "show" => {
                let (folder, _) = self.project(rest)?;
                dialogs::show_folder(&folder);
                return Ok(());
            }
            "run" => crate::visual_studio::add_to_run_button(&self.project(rest)?.0)?,
            "drop" => drop(Choices::change(&self.settings, |choices| choices.forget_project(rest))?),
            "page" => {
                let page = PAGES.iter().find(|(name, _)| *name == rest).ok_or("The Workshop has no such page")?;
                dialogs::open_url(page.1);
                return Ok(());
            }
            other => return Err(format!("The Workshop has no command {other:?}")),
        }
        self.show_workshop(None);
        Ok(())
    }

    /// An editor was chosen: what waited for it opens, and macros that are open already move there.
    fn chosen(&self, kind: Kind) -> Result<(), String> {
        let waiting = self.waiting.borrow_mut().take_if(|waiting| match waiting {
            Waiting::Macros => kind == Kind::Vba,
            Waiting::Project(_, of) => *of == kind,
        });
        match waiting {
            Some(Waiting::Macros) => self.edit_macros_command(),
            Some(Waiting::Project(folder, _)) => self.open_project(&folder.to_string_lossy()),
            None if kind == Kind::Vba && self.window().macros.editing.try_borrow().is_ok_and(|editing| editing.is_some()) => {
                self.edit_macros_command()
            }
            None => Ok(()),
        }
    }

    fn project(&self, folder: &str) -> Result<(PathBuf, Kind), String> {
        let known = self.choices().projects().find(|(known, _)| known == Path::new(folder));
        known.filter(|(folder, _)| folder.is_dir()).ok_or_else(|| format!("{folder} is no longer there."))
    }

    fn open_project(&self, folder: &str) -> Result<(), String> {
        let (folder, kind) = self.project(folder)?;
        let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
        match self.opens(kind) {
            Opens::In(id, editor) => {
                self.start_editor(&editor, &project_file(&id, &folder), Task::Project(name))?;
                Choices::change(&self.settings, |choices| choices.opened(&folder, kind))?;
            }
            Opens::Folder => dialogs::show_folder(&folder),
            Opens::Asks | Opens::Gone(_) => {
                self.ask_in_workshop(kind, Waiting::Project(folder, kind));
                return Ok(());
            }
        }
        self.show_workshop(None);
        Ok(())
    }

    /// Says once that DNA Calc IDE opened without a choice, and where to choose.
    pub(super) fn tell_of_calc_ide(&self, id: &str) -> bool {
        const LINE: &str = "dna-kode-opens-macros";
        let choices = self.choices();
        if id != CALC_IDE || self.options.editor.is_some() || choices.editor(Kind::Vba).is_some() || choices.told(LINE) {
            return false;
        }
        Choices::change(&self.settings, |choices| choices.tell(LINE)).map_err(|why| eprintln!("dna-calc-desktop: {why}")).is_ok()
    }

    /// The program the person writes in, by a file dialog. `None` when they cancelled.
    fn ask_for_program(&self) -> Result<Option<PathBuf>, String> {
        let programs = FileFilter { name: "Programs", patterns: if cfg!(windows) { "*.exe;*.cmd;*.bat" } else { "*" } };
        let _others = self.asking();
        dialogs::open_file(self.window().frame, "Choose your code editor", &[programs])
    }

    fn ask_for_folder(&self) -> Result<Option<PathBuf>, String> {
        let question = FileQuestion { usage: FileUse::Folder, title: "Choose the project's folder", filters: &[], filter: 0, place: "" };
        let _others = self.asking();
        Ok(dialogs::ask_for_files(self.window().frame, &question)?.into_iter().next())
    }
}

/// xlOil as `xloil install` puts it for Excel, which starts everything in this folder.
fn xloil_for_excel() -> Option<PathBuf> {
    let file = PathBuf::from(std::env::var_os("APPDATA").filter(|_| cfg!(windows))?).join(r"Microsoft\Excel\XLSTART\xlOil.xll");
    file.is_file().then_some(file)
}
