//! The Workshop: what a person writes macros, scripts and add-ins in. Kept are the person's choices, in `workshop.json`
//! in the settings folder. Which editors there are, and whether a chosen one still is, is looked up each time.
//! The page is dna-shell's `workbook/workshop.rs`.
//!
//! Only the person names a program: never a workbook or a project's folder.
#![cfg_attr(not(any(windows, feature = "window")), allow(dead_code))]

use crate::code_editor::{self, Editor};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

const FILE: &str = "workshop.json";
/// What held the one editor before the Workshop.
const BEFORE: &str = "macro-editor";
/// The choice to get the folder shown, and to open the files oneself.
pub const FOLDER: &str = "folder";
/// DNA Calc IDE. Its name of before 2027 stays here, because it is in people's saved choices.
pub const CALC_IDE: &str = "dna-kode";
const VISUAL_STUDIO: &str = "visual-studio";
const VERSION: u64 = 1;
/// How many projects the list keeps.
const PROJECTS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Vba,
    Dotnet,
    Python,
    Java,
    Javascript,
}

impl Kind {
    pub const ALL: [Self; 5] = [Self::Vba, Self::Dotnet, Self::Python, Self::Java, Self::Javascript];

    pub fn id(self) -> &'static str {
        match self {
            Self::Vba => "vba",
            Self::Dotnet => "dotnet",
            Self::Python => "python",
            Self::Java => "java",
            Self::Javascript => "javascript",
        }
    }

    pub fn named(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    Mac,
    Linux,
}

impl System {
    const HERE: Self = if cfg!(windows) { Self::Windows } else if cfg!(target_os = "macos") { Self::Mac } else { Self::Linux };

    fn id(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Mac => "mac",
            Self::Linux => "linux",
        }
    }
}

/// An editor that DNA Calc looks for by itself.
struct Known {
    id: &'static str,
    name: &'static str,
    kinds: &'static [Kind],
    /// Its commands on the PATH, without `.exe`.
    commands: &'static [&'static str],
    /// Where else it is: a variable of the environment or `~` in front, `*` for one name that differs, of which the last counts.
    windows: &'static [&'static str],
    mac: &'static [&'static str],
    /// It runs in a terminal. It is looked for on Linux alone, where there is a way to start one.
    terminal: bool,
}

const ANY: &[Kind] = &Kind::ALL;

const KNOWN: [Known; 14] = [
    Known {
        id: VISUAL_STUDIO,
        name: "Visual Studio",
        kinds: &[Kind::Dotnet],
        commands: &[],
        // Visual Studio 2026 is in the folder 18, and the one before it in 2022.
        windows: &[
            r"%ProgramFiles%\Microsoft Visual Studio\1*\*\Common7\IDE\devenv.exe",
            r"%ProgramFiles%\Microsoft Visual Studio\20*\*\Common7\IDE\devenv.exe",
        ],
        mac: &[],
        terminal: false,
    },
    Known {
        id: "rider",
        name: "Rider",
        kinds: &[Kind::Dotnet],
        commands: &["rider"],
        windows: &[
            r"%LOCALAPPDATA%\Programs\Rider\bin\rider64.exe",
            r"%ProgramFiles%\JetBrains\JetBrains Rider *\bin\rider64.exe",
            r"%LOCALAPPDATA%\JetBrains\Toolbox\scripts\rider.cmd",
        ],
        mac: &["/Applications/Rider.app/Contents/MacOS/rider"],
        terminal: false,
    },
    Known {
        id: "pycharm",
        name: "PyCharm",
        kinds: &[Kind::Python],
        commands: &["pycharm", "pycharm-community", "pycharm-professional"],
        windows: &[
            r"%LOCALAPPDATA%\Programs\PyCharm\bin\pycharm64.exe",
            r"%ProgramFiles%\JetBrains\PyCharm *\bin\pycharm64.exe",
            r"%LOCALAPPDATA%\JetBrains\Toolbox\scripts\pycharm.cmd",
        ],
        mac: &["/Applications/PyCharm.app/Contents/MacOS/pycharm"],
        terminal: false,
    },
    Known {
        id: "intellij-idea",
        name: "IntelliJ IDEA",
        kinds: &[Kind::Java],
        commands: &["idea", "intellij-idea-community", "intellij-idea-ultimate"],
        windows: &[
            r"%LOCALAPPDATA%\Programs\IntelliJ IDEA\bin\idea64.exe",
            r"%ProgramFiles%\JetBrains\IntelliJ IDEA *\bin\idea64.exe",
            r"%LOCALAPPDATA%\JetBrains\Toolbox\scripts\idea.cmd",
        ],
        mac: &["/Applications/IntelliJ IDEA.app/Contents/MacOS/idea"],
        terminal: false,
    },
    Known {
        id: "eclipse",
        name: "Eclipse",
        kinds: &[Kind::Java],
        commands: &["eclipse"],
        windows: &[r"%USERPROFILE%\eclipse\*\eclipse\eclipse.exe"],
        mac: &["/Applications/Eclipse.app/Contents/MacOS/eclipse"],
        terminal: false,
    },
    Known {
        id: "vs-code",
        name: "VS Code",
        kinds: ANY,
        commands: &["code"],
        windows: &[r"%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe", r"%ProgramFiles%\Microsoft VS Code\Code.exe"],
        mac: &["/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code"],
        terminal: false,
    },
    Known {
        id: "vscodium",
        name: "VSCodium",
        kinds: ANY,
        commands: &["codium"],
        windows: &[r"%LOCALAPPDATA%\Programs\VSCodium\VSCodium.exe", r"%ProgramFiles%\VSCodium\VSCodium.exe"],
        mac: &["/Applications/VSCodium.app/Contents/Resources/app/bin/codium"],
        terminal: false,
    },
    Known {
        id: "cursor",
        name: "Cursor",
        kinds: ANY,
        commands: &["cursor"],
        windows: &[r"%LOCALAPPDATA%\Programs\cursor\Cursor.exe"],
        mac: &["/Applications/Cursor.app/Contents/Resources/app/bin/cursor"],
        terminal: false,
    },
    Known {
        id: "zed",
        name: "Zed",
        kinds: ANY,
        commands: &["zed", "zeditor"],
        windows: &[r"%LOCALAPPDATA%\Programs\Zed\bin\zed.exe", r"%LOCALAPPDATA%\Programs\Zed\Zed.exe"],
        mac: &["/Applications/Zed.app/Contents/MacOS/cli"],
        terminal: false,
    },
    Known {
        id: "sublime-text",
        name: "Sublime Text",
        kinds: ANY,
        commands: &["subl"],
        windows: &[r"%ProgramFiles%\Sublime Text\subl.exe"],
        mac: &["/Applications/Sublime Text.app/Contents/SharedSupport/bin/subl"],
        terminal: false,
    },
    Known { id: "kate", name: "Kate", kinds: ANY, commands: &["kate"], windows: &[], mac: &[], terminal: false },
    Known { id: "emacs", name: "Emacs", kinds: ANY, commands: &["emacs"], windows: &[], mac: &[], terminal: false },
    Known { id: "neovim", name: "Neovim", kinds: ANY, commands: &["nvim"], windows: &[], mac: &[], terminal: true },
    Known { id: "helix", name: "Helix", kinds: ANY, commands: &["hx", "helix"], windows: &[], mac: &[], terminal: true },
];

/// Where programs are on this computer.
pub struct Computer {
    system: System,
    path: Vec<PathBuf>,
    /// A variable of the environment, and `~` for the person's folder.
    variable: Box<dyn Fn(&str) -> Option<PathBuf>>,
    calc_ide: Option<PathBuf>,
}

impl Computer {
    pub fn this() -> Self {
        Self {
            system: System::HERE,
            path: std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default(),
            variable: Box::new(|name| std::env::var_os(if name == "~" { "HOME" } else { name }).map(PathBuf::from)),
            calc_ide: code_editor::calc_ide(),
        }
    }

    /// The first of these commands on the PATH, or in the folders for a person's own programs, which a program started
    /// from a menu often doesn't have there.
    fn command(&self, names: &[&str]) -> Option<PathBuf> {
        let windows = self.system == System::Windows;
        let own = (!windows).then(|| (self.variable)("~")).flatten().map(|home| home.join(".local/bin"));
        let folders: Vec<_> = self.path.iter().cloned().chain(own).collect();
        let endings: &[&str] = if windows { &[".exe", ".cmd"] } else { &[""] };
        names.iter().find_map(|name| {
            let files = folders.iter().flat_map(|folder| endings.iter().map(move |ending| folder.join(format!("{name}{ending}"))));
            files.into_iter().find(|file| self.runs(file))
        })
    }

    fn runs(&self, file: &Path) -> bool {
        #[cfg(unix)]
        if self.system != System::Windows {
            use std::os::unix::fs::PermissionsExt;
            return file.metadata().is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0);
        }
        file.is_file()
    }

    /// The file at one of the places of [`Known`].
    fn at(&self, place: &str) -> Option<PathBuf> {
        let mut parts = place.split(['\\', '/']);
        let mut here = match parts.next()? {
            "" => PathBuf::from("/"),
            first => (self.variable)(first.trim_matches('%'))?,
        };
        let parts: Vec<_> = parts.collect();
        for (at, part) in parts.iter().enumerate() {
            let Some((before, after)) = part.split_once('*') else {
                here.push(part);
                continue;
            };
            let mut found: Vec<_> = std::fs::read_dir(&here).ok()?.flatten().map(|entry| entry.path()).filter(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                name.len() >= before.len() + after.len() && name.starts_with(before) && name.ends_with(after)
            }).collect();
            found.sort();
            // The newest version that has the rest too: an uninstalled one can leave its folder.
            let rest = parts[at + 1..].join("/");
            return found.into_iter().rev().find_map(|folder| self.within(&folder, &rest));
        }
        self.runs(&here).then_some(here)
    }

    fn within(&self, folder: &Path, rest: &str) -> Option<PathBuf> {
        let inner = Self { system: self.system, path: Vec::new(), variable: Box::new({
            let folder = folder.to_owned();
            move |_| Some(folder.clone())
        }), calc_ide: None };
        inner.at(&format!("%here%/{rest}"))
    }

    fn find(&self, known: &Known) -> Option<PathBuf> {
        if known.terminal && (self.system != System::Linux || self.terminal().is_none()) {
            return None;
        }
        let places = match self.system {
            System::Windows => known.windows,
            System::Mac => known.mac,
            System::Linux => &[],
        };
        places.iter().find_map(|place| self.at(place)).or_else(|| self.command(known.commands))
    }

    /// The person's terminal, and what goes before the command that runs in it.
    fn terminal(&self) -> Option<(PathBuf, &'static [&'static str])> {
        const TERMINALS: [(&str, &[&str]); 10] = [
            ("xdg-terminal-exec", &[]),
            ("ghostty", &["-e"]),
            ("alacritty", &["-e"]),
            ("kitty", &[]),
            ("foot", &[]),
            ("wezterm", &["start", "--"]),
            ("konsole", &["-e"]),
            ("gnome-terminal", &["--"]),
            ("x-terminal-emulator", &["-e"]),
            ("xterm", &["-e"]),
        ];
        TERMINALS.into_iter().find_map(|(name, before)| Some((self.command(&[name])?, before)))
    }

    /// The editor `id` at `program`.
    fn editor(&self, id: &str, program: PathBuf) -> Editor {
        let known = KNOWN.iter().find(|known| known.id == id);
        let name = match known {
            Some(known) => known.name.to_owned(),
            None if id == CALC_IDE => "DNA Calc IDE".to_owned(),
            None => program.file_stem().unwrap_or(program.as_os_str()).to_string_lossy().into_owned(),
        };
        let terminal = known.filter(|known| known.terminal && self.system == System::Linux).and_then(|_| self.terminal());
        match terminal {
            Some((terminal, before)) => Editor::in_terminal(name, program, terminal, before),
            None => Editor::new(name, program),
        }
    }

    /// The editors for this kind of code that are here, those the person pointed to among them.
    pub fn editors(&self, kind: Kind, choices: &Choices) -> Vec<(String, Editor)> {
        // The one the person pointed to, also where its program has a new name since.
        let pointed = || choices.pointed(CALC_IDE).and_then(|program| if program.is_file() { Some(program) } else { code_editor::ide_in(program.parent()?) });
        let calc_ide = matches!(kind, Kind::Vba | Kind::Dotnet).then(|| pointed().or_else(|| self.calc_ide.clone())).flatten();
        let mut found: Vec<_> = calc_ide.map(|program| (CALC_IDE.to_owned(), program)).into_iter().collect();
        for known in KNOWN.iter().filter(|known| known.kinds.contains(&kind)) {
            found.extend(choices.pointed(known.id).filter(|program| program.is_file()).or_else(|| self.find(known)).map(|program| (known.id.to_owned(), program)));
        }
        let own = choices.programs().filter(|(id, program)| {
            *id != CALC_IDE && !KNOWN.iter().any(|known| known.id == *id) && program.is_file()
        });
        found.extend(own.map(|(id, program)| (id.to_owned(), program)));
        found.into_iter().map(|(id, program)| (id.clone(), self.editor(&id, program))).collect()
    }

    /// The name by which a program is chosen: a known editor's, or its own.
    fn name_of(&self, program: &Path) -> String {
        let stem = program.file_stem().unwrap_or(program.as_os_str()).to_string_lossy().to_lowercase();
        if code_editor::is_ide(program) {
            return CALC_IDE.to_owned();
        }
        let known = KNOWN.iter().find(|known| {
            let mut places = known.windows.iter().chain(known.mac).filter_map(|place| Path::new(place.rsplit(['\\', '/']).next()?).file_stem());
            // A Mac's Zed is started by a program called `cli`.
            known.commands.contains(&stem.as_str()) || places.any(|name| name != "cli" && name.to_string_lossy().to_lowercase() == stem)
        });
        match known {
            Some(known) => known.id.to_owned(),
            None if stem == FOLDER => "folder-program".to_owned(),
            None => stem,
        }
    }
}

/// What opening one kind of code does.
#[derive(Debug, PartialEq, Eq)]
pub enum Opens {
    In(String, Editor),
    /// The person opens the files themselves.
    Folder,
    /// Nothing is chosen, so the Workshop asks.
    Asks,
    /// The chosen editor is not where it was. DNA Calc takes no other by itself.
    Gone(String),
}

/// The choices as the file has them, with what this version doesn't know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices(Map<String, Value>);

impl Choices {
    /// Reads them. A file that can't be read is set aside and `true` comes with the empty choices.
    pub fn read(settings: &Path) -> (Self, bool) {
        let file = settings.join(FILE);
        match std::fs::read(&file) {
            Ok(bytes) => {
                if let Ok(Value::Object(known)) = serde_json::from_slice(&bytes) {
                    return (Self(known), false);
                }
                if let Err(why) = std::fs::rename(&file, settings.join("workshop.json.unreadable")) {
                    eprintln!("dna-calc-desktop: {} is not set aside: {why}", file.display());
                }
                (Self::default(), true)
            }
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {
                let mut choices = Self::default();
                let before = std::fs::read_to_string(settings.join(BEFORE)).ok().map(|text| PathBuf::from(text.trim()));
                if let Some(program) = before.filter(|program| program.is_absolute()) {
                    choices.point(&Computer::this(), Kind::Vba, &program);
                }
                (choices, false)
            }
            Err(why) => {
                eprintln!("dna-calc-desktop: {}: {why}", file.display());
                (Self::default(), false)
            }
        }
    }

    /// Changes the file as it is now, which another DNA Calc may have written, and gives what it then has.
    pub fn change(settings: &Path, change: impl FnOnce(&mut Self)) -> Result<Self, String> {
        let (mut choices, _) = Self::read(settings);
        change(&mut choices);
        choices.0.entry("version").or_insert(VERSION.into());
        let text = serde_json::to_string_pretty(&choices.0).map_err(|why| why.to_string())?;
        let (file, next) = (settings.join(FILE), settings.join(format!("{FILE}.{}.new", std::process::id())));
        std::fs::create_dir_all(settings)
            .and_then(|()| std::fs::write(&next, text))
            .and_then(|()| std::fs::rename(&next, &file))
            .map_err(|why| format!("The choice is not kept: {why}"))?;
        Ok(choices)
    }

    /// The object under these names, made where there is none.
    fn part(&mut self, names: &[&str]) -> &mut Map<String, Value> {
        let mut part = &mut self.0;
        for name in names {
            let inner = part.entry(*name).or_insert_with(|| json!({}));
            if !inner.is_object() {
                *inner = json!({});
            }
            let Value::Object(inner) = inner else { unreachable!("made above") };
            part = inner;
        }
        part
    }

    pub fn editor(&self, kind: Kind) -> Option<&str> {
        self.0.get("kinds")?.get(kind.id())?.get("editor")?.as_str()
    }

    pub fn choose(&mut self, kind: Kind, editor: &str) {
        self.part(&["kinds", kind.id()]).insert("editor".into(), editor.into());
    }

    /// The person showed where the program is, and writes this kind of code in it.
    pub fn point(&mut self, computer: &Computer, kind: Kind, program: &Path) {
        let name = computer.name_of(program);
        self.part(&["programs"]).insert(name.clone(), program.to_string_lossy().into_owned().into());
        self.choose(kind, &name);
    }

    pub fn forget(&mut self, kind: Kind) {
        self.part(&["kinds", kind.id()]).remove("editor");
    }

    /// Everything the person chose goes. What DNA Calc told them once it doesn't repeat, and the list of projects stays.
    pub fn start_again(&mut self) {
        self.0.remove("kinds");
        self.0.remove("programs");
    }

    fn programs(&self) -> impl Iterator<Item = (&str, PathBuf)> {
        let programs = self.0.get("programs").and_then(Value::as_object).into_iter().flatten();
        programs.filter_map(|(name, program)| Some((name.as_str(), PathBuf::from(program.as_str()?)))).filter(|(_, program)| program.is_absolute())
    }

    fn pointed(&self, name: &str) -> Option<PathBuf> {
        self.programs().find(|(known, _)| *known == name).map(|(_, program)| program)
    }

    /// The folders of projects, the last opened first.
    pub fn projects(&self) -> impl Iterator<Item = (PathBuf, Kind)> {
        let projects = self.0.get("projects").and_then(Value::as_array).into_iter().flatten();
        projects.filter_map(|project| Some((PathBuf::from(project["folder"].as_str()?), Kind::named(project["kind"].as_str()?)?)))
    }

    /// Puts a project at the top of the list.
    pub fn opened(&mut self, folder: &Path, kind: Kind) {
        let folder = folder.to_string_lossy();
        let mut projects = self.take_projects();
        let at = projects.iter().position(|project| project["folder"] == *folder);
        let mut project = at.map_or_else(|| json!({ "folder": folder }), |at| projects.remove(at));
        project["kind"] = kind.id().into();
        projects.insert(0, project);
        projects.truncate(PROJECTS);
        self.0.insert("projects".into(), projects.into());
    }

    pub fn forget_project(&mut self, folder: &str) {
        let mut projects = self.take_projects();
        projects.retain(|project| project["folder"] != folder);
        self.0.insert("projects".into(), projects.into());
    }

    fn take_projects(&mut self) -> Vec<Value> {
        match self.0.remove("projects") {
            Some(Value::Array(projects)) => projects.into_iter().filter(Value::is_object).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether a line that appears once was shown.
    pub fn told(&self, line: &str) -> bool {
        self.0.get("told").and_then(Value::as_array).is_some_and(|told| told.iter().any(|known| known == line))
    }

    pub fn tell(&mut self, line: &str) {
        if !self.told(line) {
            match self.0.get_mut("told") {
                Some(Value::Array(told)) => told.push(line.into()),
                _ => drop(self.0.insert("told".into(), json!([line]))),
            }
        }
    }

    /// What opening this kind of code does: what the command line says, the person's choice, DNA Calc IDE for VBA, the question.
    pub fn opens(&self, kind: Kind, command_line: Option<&Path>, computer: &Computer) -> Opens {
        if let Some(program) = command_line {
            let name = computer.name_of(program);
            let editor = computer.editor(&name, program.to_owned());
            return Opens::In(name, editor);
        }
        let found = |name: &str| computer.editors(kind, self).into_iter().find(|(id, _)| id == name);
        match self.editor(kind) {
            Some(FOLDER) => Opens::Folder,
            Some(chosen) => match found(chosen) {
                Some((id, editor)) => Opens::In(id, editor),
                None => Opens::Gone(self.gone(chosen)),
            },
            None => match (kind == Kind::Vba).then(|| found(CALC_IDE)).flatten() {
                Some((id, editor)) => Opens::In(id, editor),
                None => Opens::Asks,
            },
        }
    }

    /// Says that the editor `chosen` is gone, with its place where the person had shown it.
    fn gone(&self, chosen: &str) -> String {
        let known = KNOWN.iter().find(|known| known.id == chosen).map(|known| known.name);
        let name = known.unwrap_or(if chosen == CALC_IDE { "DNA Calc IDE" } else { chosen });
        match self.pointed(chosen) {
            Some(place) => format!("{name} is no longer at {}.", place.display()),
            None => format!("DNA Calc can't find {name} any more."),
        }
    }

    /// What the page shows.
    pub fn shown(&self, computer: &Computer, command_line: Option<&Path>) -> Value {
        let kinds: Map<String, Value> = Kind::ALL.into_iter().map(|kind| {
            let (editor, gone) = match self.opens(kind, command_line, computer) {
                Opens::In(id, editor) => (json!({ "id": id, "name": editor.name(), "place": editor.program() }), None),
                Opens::Folder => (json!({ "id": FOLDER }), None),
                Opens::Asks => (Value::Null, None),
                Opens::Gone(why) => (Value::Null, Some(why)),
            };
            let found: Vec<_> = computer.editors(kind, self).iter()
                .map(|(id, editor)| json!({ "id": id, "name": editor.name(), "place": editor.program() })).collect();
            (kind.id().to_owned(), json!({ "editor": editor, "gone": gone, "chosen": self.editor(kind).is_some(), "found": found }))
        }).collect();
        let studio = computer.system == System::Windows && computer.editors(Kind::Dotnet, self).iter().any(|(id, _)| id == VISUAL_STUDIO);
        let projects: Vec<_> = self.projects().map(|(folder, kind)| json!({
            "folder": folder,
            "name": folder.file_name().map_or_else(|| folder.to_string_lossy(), |name| name.to_string_lossy()),
            "kind": kind.id(),
            "there": folder.is_dir(),
            "run": (studio && kind == Kind::Dotnet).then(|| crate::visual_studio::run_button(&folder)).flatten(),
        })).collect();
        json!({ "system": computer.system.id(), "kinds": kinds, "projects": projects })
    }
}

/// What an editor opens of a project: the solution or project file for those that work with one, else the folder.
pub fn project_file(editor: &str, folder: &Path) -> PathBuf {
    if ![CALC_IDE, VISUAL_STUDIO, "rider"].contains(&editor) {
        return folder.to_owned();
    }
    let mut files: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_file()).collect();
    files.sort();
    let of = |ending: &str| files.iter().find(|file| file.extension().is_some_and(|own| own.eq_ignore_ascii_case(ending))).cloned();
    ["slnx", "sln", "csproj", "vbproj", "fsproj"].into_iter().find_map(of).unwrap_or_else(|| folder.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("dnacalc-workshop-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn program(&self, place: &str) -> PathBuf {
            let file = self.0.join(place);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "").unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
            file
        }

        fn computer(&self, system: System) -> Computer {
            let folder = self.0.clone();
            Computer { system, path: vec![folder.join("bin")], variable: Box::new(move |name| Some(folder.join(name))), calc_ide: None }
        }

        fn settings(&self) -> PathBuf {
            self.0.join("settings")
        }

        fn opens(&self, computer: &Computer) -> Opens {
            Choices::read(&self.settings()).0.opens(Kind::Vba, None, computer)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn name(opens: Opens) -> String {
        match opens {
            Opens::In(id, _) => id,
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn the_command_line_wins_then_the_choice_then_calc_ide_then_the_question() {
        let folder = Folder::new("order");
        let mut computer = folder.computer(System::Linux);
        assert_eq!(folder.opens(&computer), Opens::Asks);
        folder.program("bin/code");
        folder.program("bin/zed");
        assert_eq!(folder.opens(&computer), Opens::Asks, "DNA Calc picks none of those it finds");
        computer.calc_ide = Some(folder.program("IDE/CalcIDE.exe"));
        assert_eq!(name(folder.opens(&computer)), CALC_IDE);
        assert!(!folder.settings().join(FILE).exists(), "that is no choice of the person");
        assert_eq!(Choices::default().opens(Kind::Dotnet, None, &computer), Opens::Asks);
        // The person chose Zed: DNA Calc IDE that comes later changes nothing.
        let choices = Choices::change(&folder.settings(), |choices| choices.choose(Kind::Vba, "zed")).unwrap();
        assert_eq!(name(folder.opens(&computer)), "zed");
        let line = folder.program("elsewhere/kate");
        assert_eq!(name(choices.opens(Kind::Vba, Some(&line), &computer)), "kate");
        assert_eq!(name(folder.opens(&computer)), "zed", "the command line stores nothing");
        Choices::change(&folder.settings(), |choices| choices.choose(Kind::Vba, FOLDER)).unwrap();
        assert_eq!(folder.opens(&computer), Opens::Folder);
        Choices::change(&folder.settings(), |choices| choices.forget(Kind::Vba)).unwrap();
        assert_eq!(name(folder.opens(&computer)), CALC_IDE);
    }

    #[test]
    fn a_chosen_editor_that_is_gone_stays_chosen_and_no_other_takes_its_place() {
        let folder = Folder::new("gone");
        let computer = folder.computer(System::Linux);
        let own = folder.program("tools/My Editor");
        folder.program("bin/code");
        Choices::change(&folder.settings(), |choices| choices.point(&computer, Kind::Vba, &own)).unwrap();
        let Opens::In(id, editor) = folder.opens(&computer) else { panic!("the person showed it") };
        assert_eq!((id.as_str(), editor.name(), editor.program()), ("my editor", "My Editor", own.as_path()));
        std::fs::remove_file(&own).unwrap();
        assert_eq!(folder.opens(&computer), Opens::Gone(format!("my editor is no longer at {}.", own.display())));
        folder.program("tools/My Editor");
        assert_eq!(name(folder.opens(&computer)), "my editor", "it came back");
        // One of the editors DNA Calc knows, in a place of its own.
        let zed = folder.program("tools/zed");
        let choices = Choices::change(&folder.settings(), |choices| choices.point(&computer, Kind::Vba, &zed)).unwrap();
        assert_eq!(choices.editor(Kind::Vba), Some("zed"));
        assert_eq!(choices.editors_named(&computer), ["vs-code", "zed", "my editor"]);
    }

    #[test]
    fn a_choice_of_before_the_ides_new_name_still_opens_it() {
        let folder = Folder::new("renamed");
        let mut computer = folder.computer(System::Windows);
        std::fs::create_dir_all(folder.settings()).unwrap();
        std::fs::write(folder.settings().join(FILE), r#"{"version":1,"kinds":{"vba":{"editor":"dna-kode"},"dotnet":{"editor":"dna-kode"}}}"#).unwrap();
        assert_eq!(folder.opens(&computer), Opens::Gone("DNA Calc can't find DNA Calc IDE any more.".into()));
        let program = folder.program("IDE/CalcIDE.exe");
        computer.calc_ide = Some(program.clone());
        for kind in [Kind::Vba, Kind::Dotnet] {
            let Opens::In(id, editor) = Choices::read(&folder.settings()).0.opens(kind, None, &computer) else { panic!("it is there") };
            assert_eq!((id.as_str(), editor.name(), editor.program()), ("dna-kode", "DNA Calc IDE", program.as_path()));
        }
        // One in a place of its own, which then got the new name there.
        let old = folder.program("own/DnaKode.IDE.exe");
        Choices::change(&folder.settings(), |choices| choices.point(&computer, Kind::Vba, &old)).unwrap();
        let opened = || match folder.opens(&computer) {
            Opens::In(_, editor) => editor.program().to_owned(),
            other => panic!("{other:?}"),
        };
        assert_eq!(opened(), old);
        std::fs::remove_file(&old).unwrap();
        assert_eq!(opened(), program, "gone without another name: the installed one");
        let new = folder.program("own/CalcIDE.exe");
        assert_eq!(opened(), new);
    }

    impl Choices {
        fn editors_named(&self, computer: &Computer) -> Vec<String> {
            computer.editors(Kind::Vba, self).into_iter().map(|(id, _)| id).collect()
        }
    }

    #[test]
    fn each_kind_of_code_has_an_editor_of_its_own() {
        let folder = Folder::new("kinds");
        let computer = folder.computer(System::Linux);
        for program in ["code", "rider", "idea"] {
            folder.program(&format!("bin/{program}"));
        }
        let choices = Choices::change(&folder.settings(), |choices| {
            choices.choose(Kind::Vba, "vs-code");
            choices.choose(Kind::Dotnet, "rider");
        }).unwrap();
        assert_eq!(name(choices.opens(Kind::Vba, None, &computer)), "vs-code");
        assert_eq!(name(choices.opens(Kind::Dotnet, None, &computer)), "rider");
        assert_eq!(choices.opens(Kind::Java, None, &computer), Opens::Asks);
        let shown = choices.shown(&computer, None);
        let offered = |kind: &str| shown["kinds"][kind]["found"].as_array().unwrap().iter().map(|editor| editor["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(offered("vba"), ["vs-code"]);
        assert_eq!(offered("dotnet"), ["rider", "vs-code"]);
        assert_eq!(offered("java"), ["intellij-idea", "vs-code"]);
        let again = Choices::change(&folder.settings(), Choices::start_again).unwrap();
        assert_eq!((again.editor(Kind::Vba), again.editor(Kind::Dotnet)), (None, None));
    }

    #[test]
    fn the_file_keeps_what_this_version_does_not_know_and_a_spoiled_one_is_set_aside() {
        let folder = Folder::new("file");
        let settings = folder.settings();
        std::fs::create_dir_all(&settings).unwrap();
        let file = settings.join(FILE);
        std::fs::write(&file, r#"{"version":2,"later":[1],"kinds":{"vba":{"editor":"zed","mode":"x"},"rust":{"editor":"y"}},"projects":[{"folder":"/a","kind":"dotnet","load_new_builds":true}]}"#).unwrap();
        // Two DNA Calcs change different things, each from the file as it is then.
        Choices::change(&settings, |choices| choices.choose(Kind::Vba, "vs-code")).unwrap();
        Choices::change(&settings, |choices| choices.opened(Path::new("/a"), Kind::Dotnet)).unwrap();
        let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept, json!({
            "version": 2, "later": [1],
            "kinds": { "vba": { "editor": "vs-code", "mode": "x" }, "rust": { "editor": "y" } },
            "projects": [{ "folder": "/a", "kind": "dotnet", "load_new_builds": true }],
        }));
        assert_eq!(std::fs::read_dir(&settings).unwrap().count(), 1, "nothing else is left behind");
        std::fs::write(&file, "{\"kinds\":").unwrap();
        assert_eq!(Choices::read(&settings), (Choices::default(), true));
        assert!(settings.join("workshop.json.unreadable").is_file());
        assert_eq!(Choices::read(&settings), (Choices::default(), false), "that is said once");
        // Entries of another shape than ours give way to a choice.
        std::fs::write(&file, r#"{"kinds":3,"told":4,"projects":[5]}"#).unwrap();
        let choices = Choices::change(&settings, |choices| {
            choices.choose(Kind::Vba, "zed");
            choices.tell("once");
            choices.opened(Path::new("/b"), Kind::Python);
        }).unwrap();
        assert!(choices.told("once") && choices.editor(Kind::Vba) == Some("zed") && choices.projects().count() == 1);
    }

    #[test]
    fn the_editor_chosen_before_the_workshop_is_the_choice_for_vba() {
        let folder = Folder::new("before");
        let (settings, computer) = (folder.settings(), folder.computer(System::Linux));
        let program = folder.program("tools/micro");
        std::fs::create_dir_all(&settings).unwrap();
        std::fs::write(settings.join(BEFORE), format!("{}\n", program.display())).unwrap();
        assert_eq!(name(folder.opens(&computer)), "micro");
        Choices::change(&settings, |choices| choices.forget(Kind::Vba)).unwrap();
        assert_eq!(folder.opens(&computer), Opens::Asks, "it is read only until there is a workshop.json");
    }

    #[test]
    fn a_project_moves_to_the_top_and_the_list_keeps_twenty() {
        let mut choices = Choices::default();
        for at in 0..25 {
            choices.opened(Path::new(&format!("/p{at}")), Kind::Dotnet);
        }
        choices.opened(Path::new("/p10"), Kind::Python);
        let projects: Vec<_> = choices.projects().collect();
        assert_eq!(projects.len(), PROJECTS);
        assert_eq!(projects[..2], [(PathBuf::from("/p10"), Kind::Python), (PathBuf::from("/p24"), Kind::Dotnet)]);
        choices.forget_project("/p10");
        assert_eq!(choices.projects().next().unwrap().0, Path::new("/p24"));
    }

    #[test]
    fn editors_are_found_where_each_system_has_them() {
        let folder = Folder::new("places");
        let none = Choices::default();
        let found = |computer: &Computer, kind| computer.editors(kind, &none).into_iter().map(|(id, editor)| (id, editor.program().to_owned())).collect::<Vec<_>>();
        let windows = folder.computer(System::Windows);
        // An uninstalled version left a folder without the program.
        std::fs::create_dir_all(folder.0.join("ProgramFiles/Microsoft Visual Studio/9/Community")).unwrap();
        folder.program("ProgramFiles/Microsoft Visual Studio/2022/Community/Common7/IDE/devenv.exe");
        let studio = folder.program("ProgramFiles/Microsoft Visual Studio/2026/Professional/Common7/IDE/devenv.exe");
        std::fs::remove_dir_all(folder.0.join("ProgramFiles/Microsoft Visual Studio/9")).unwrap();
        std::fs::create_dir_all(folder.0.join("ProgramFiles/Microsoft Visual Studio/2028/Community")).unwrap();
        let code = folder.program("LOCALAPPDATA/Programs/Microsoft VS Code/Code.exe");
        let codium = folder.program("bin/codium.cmd");
        folder.program("bin/nvim.exe");
        assert_eq!(found(&windows, Kind::Dotnet), [("visual-studio".to_owned(), studio), ("vs-code".into(), code), ("vscodium".into(), codium)]);
        let linux = folder.computer(System::Linux);
        let zed = folder.program("~/.local/bin/zed");
        let nvim = folder.program("bin/nvim");
        assert_eq!(found(&linux, Kind::Vba), [("zed".to_owned(), zed.clone())], "there is no terminal for Neovim");
        folder.program("bin/foot");
        assert_eq!(found(&linux, Kind::Vba), [("zed".to_owned(), zed), ("neovim".into(), nvim)]);
        assert_eq!(found(&linux, Kind::Python).len(), 2);
    }

    #[test]
    fn an_editor_is_known_by_its_program() {
        let folder = Folder::new("names");
        let computer = folder.computer(System::Windows);
        let named = |program: &str| computer.name_of(Path::new(program));
        assert_eq!(named("/x/Code.exe"), "vs-code");
        assert_eq!(named("/x/devenv.exe"), "visual-studio");
        assert_eq!(named("/x/CalcIDE.exe"), CALC_IDE);
        assert_eq!(named("/x/DnaKode.IDE.exe"), CALC_IDE);
        assert_eq!(named("/x/Notepad++.exe"), "notepad++");
        assert_eq!(named("/x/folder"), "folder-program");
    }

    #[test]
    fn an_ide_opens_the_solution_and_an_editor_the_folder() {
        let folder = Folder::new("project");
        assert_eq!(project_file("visual-studio", &folder.0), folder.0);
        let project = folder.program("Pricing.vbproj");
        assert_eq!(project_file("visual-studio", &folder.0), project);
        let solution = folder.program("Pricing.sln");
        assert_eq!(project_file("rider", &folder.0), solution);
        assert_eq!(project_file("zed", &folder.0), folder.0);
    }
}
