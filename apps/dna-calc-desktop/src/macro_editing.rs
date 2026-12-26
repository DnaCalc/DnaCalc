//! The open workbook's macros in a code editor: DNA Kode, or any editor the person chooses.
//!
//! [`MacroEditing::start`] writes the workbook's VBA project to a private folder, as a `.basproj`
//! file with a source file for each module. The editor opens that folder. Its edits come back in
//! two ways, and [`MacroEditing::tick`] takes both into the workbook:
//!
//! - **As they are typed**, from an editor on CalcVBA's shared service (`calcvba-service`), as DNA
//!   Kode is, and every editor on `calcvba-cli lsp`. This program is a client of that service.
//! - **When a file is saved**, from every other editor. An added, renamed or removed module comes
//!   when the `.basproj` file is saved.
//!
//! The workbook's file changes when the person saves the workbook, never before. Editing asks for
//! no permission to run macros and gives none: edited macros run where the workbook's macros ran
//! already. Dropping this ends the editing and removes the folder.
#![cfg_attr(not(any(windows, feature = "window")), allow(dead_code))]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime};

use calc_skin::WorkbookId;
use calc_skin_host::SkinHost;
use serde_json::{Value, json};

/// How long the editor must be quiet before its edits go into the workbook.
const QUIET: Duration = Duration::from_millis(500);
/// How often the files are looked at.
const LOOK: Duration = Duration::from_secs(1);

/// A module's file, and its text that the workbook has.
struct Module {
    file: PathBuf,
    saved: Option<SystemTime>,
    text: String,
}

/// What [`MacroEditing::tick`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Nothing,
    /// The workbook has the editor's edits, and its macros run with them where they ran before. A
    /// project under the debugger still runs its old code: the program starts the debugger again.
    Edits,
}

pub struct MacroEditing {
    workbook: WorkbookId,
    /// The private folder, which holds the project's folder.
    private: PathBuf,
    project: PathBuf,
    project_saved: Option<SystemTime>,
    /// By name; VBA's names ignore case.
    modules: BTreeMap<String, Module>,
    /// Texts the workbook doesn't have yet, by module.
    changed: BTreeMap<String, String>,
    structure_changed: bool,
    last_change: Instant,
    last_look: Instant,
    service: Option<Service>,
}

impl MacroEditing {
    /// Writes the macros of the window's workbook for an editor. `service` is the
    /// `calcvba-service` program to join; without it, or when it doesn't start, edits come when the
    /// editor saves a file.
    pub fn start(window: &SkinHost, service: Option<&Path>) -> Result<Self, String> {
        let workbook = window.workbook_id().ok_or("The workbook is busy")?;
        let name = window.file().map_or_else(|| "Book1".to_owned(), |file| file.name);
        let private = private_folder()?;
        let made = (|| {
            let project = window
                .export_macros(&private.join(folder_name(&name)))?
                .ok_or("This workbook has no macros.")?;
            let now = Instant::now();
            let mut editing = Self {
                workbook,
                project_saved: saved(&project),
                modules: modules_in(&project)?,
                project,
                private: private.clone(),
                changed: BTreeMap::new(),
                structure_changed: false,
                last_change: now,
                last_look: now,
                service: None,
            };
            if let Some(program) = service {
                match Service::join(program, &editing.project) {
                    Ok(service) => editing.service = Some(service),
                    Err(why) => eprintln!("dna-calc-desktop: macro edits come when the editor saves a file: {why}"),
                }
            }
            Ok(editing)
        })();
        if made.is_err() {
            let _ = std::fs::remove_dir_all(&private);
        }
        made
    }

    /// The project file that the editor opens.
    pub fn project(&self) -> &Path {
        &self.project
    }

    /// The modules' files, for the debugger: name, path and the text the workbook has.
    pub fn files(&self) -> Vec<(String, String, String)> {
        self.modules
            .iter()
            .map(|(name, module)| (name.clone(), module.file.to_string_lossy().into_owned(), module.text.clone()))
            .collect()
    }

    /// Whether this edits the workbook the window now shows. A window that is busy is taken to show
    /// it still.
    pub fn edits(&self, window: &SkinHost) -> bool {
        window.workbook_id().is_none_or(|shown| shown == self.workbook)
    }

    /// Takes the editor's edits into the workbook once the editor is quiet for a moment. Called
    /// between calls into the workbook, often. An edit that can't be taken is reported once.
    pub fn tick(&mut self, window: &SkinHost) -> Result<Taken, String> {
        self.hear_service();
        self.look_at_files();
        if (self.changed.is_empty() && !self.structure_changed) || self.last_change.elapsed() < QUIET || window.busy() {
            return Ok(Taken::Nothing);
        }
        let mut taken = Taken::Nothing;
        let mut wrong = Vec::new();
        if std::mem::take(&mut self.structure_changed) {
            match window.take_macro_folder(&self.project).and_then(|()| modules_in(&self.project)) {
                Ok(modules) => {
                    self.modules = modules;
                    taken = Taken::Edits;
                }
                Err(why) => wrong.push(format!("the project's modules: {why}")),
            }
        }
        for (name, text) in std::mem::take(&mut self.changed) {
            // A module the project file doesn't have yet comes when that is saved.
            let Some(module) = self.modules.get_mut(&name) else { continue };
            if module.text == text {
                continue;
            }
            match window.take_macro_text(&name, &text) {
                Ok(()) => {
                    module.text = text;
                    taken = Taken::Edits;
                }
                Err(why) => wrong.push(format!("{name}: {why}")),
            }
        }
        if taken == Taken::Edits
            && let Err(why) = window.restart_macros()
        {
            wrong.push(format!("the macros still run as they were: {why}"));
        }
        if wrong.is_empty() { Ok(taken) } else { Err(wrong.join("; ")) }
    }

    /// The workbook's macros changed here (the debugger took an edit): the editor gets the new text.
    pub fn show(&mut self, window: &SkinHost) -> Result<(), String> {
        let copy = self.private.join("now");
        let _ = std::fs::remove_dir_all(&copy);
        let project = window.export_macros(&copy)?.ok_or("This workbook has no macros.")?;
        let now = modules_in(&project);
        let _ = std::fs::remove_dir_all(&copy);
        for (name, new) in now? {
            let Some(module) = self.modules.get_mut(&name) else { continue };
            if module.text == new.text {
                continue;
            }
            module.text.clone_from(&new.text);
            self.changed.remove(&name);
            match &mut self.service {
                Some(service) => service.set_text(&name, &new.text),
                None => {
                    std::fs::write(&module.file, &new.text).map_err(|why| why.to_string())?;
                    module.saved = saved(&module.file);
                }
            }
        }
        Ok(())
    }

    fn hear_service(&mut self) {
        let Some(service) = &mut self.service else { return };
        loop {
            match service.lines.try_recv() {
                Ok(line) => {
                    if let Some((module, text)) = service.module_text(&line) {
                        self.changed.insert(module, text);
                        self.last_change = Instant::now();
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    eprintln!("dna-calc-desktop: calcvba-service ended: macro edits come when the editor saves a file");
                    self.service = None;
                    return;
                }
            }
        }
    }

    fn look_at_files(&mut self) {
        if self.last_look.elapsed() < LOOK {
            return;
        }
        self.last_look = Instant::now();
        let project_saved = saved(&self.project);
        if project_saved.is_some() && project_saved != self.project_saved {
            self.project_saved = project_saved;
            self.structure_changed = true;
            self.last_change = Instant::now();
        }
        for (name, module) in &mut self.modules {
            let now = saved(&module.file);
            if now.is_none() || now == module.saved {
                continue;
            }
            module.saved = now;
            // Not UTF-8: the editor saved it another way, and its next save is looked at again.
            match std::fs::read_to_string(&module.file) {
                Ok(text) => {
                    self.changed.insert(name.clone(), text);
                    self.last_change = Instant::now();
                }
                Err(why) => eprintln!("dna-calc-desktop: {}: {why}", module.file.display()),
            }
        }
    }
}

impl Drop for MacroEditing {
    fn drop(&mut self) {
        self.service = None;
        let _ = std::fs::remove_dir_all(&self.private);
    }
}

fn saved(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).and_then(|about| about.modified()).ok()
}

/// A new folder that only this user reads.
fn private_folder() -> Result<PathBuf, String> {
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
    let folder = std::env::temp_dir().join(format!("dna-calc-macros-{}-{stamp:x}", std::process::id()));
    #[allow(unused_mut)]
    let mut make = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(&folder).map_err(|why| format!("cannot make a folder for the macros: {why}"))?;
    // The names the service and the editor give its files are the real ones.
    #[cfg(unix)]
    let folder = folder.canonicalize().unwrap_or(folder);
    Ok(folder)
}

/// The workbook's name as a folder's: what the editor shows.
fn folder_name(workbook: &str) -> String {
    let name: String = workbook
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    // Windows takes no name that ends in a dot or a space.
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() { "Workbook macros".to_owned() } else { format!("{name} macros") }
}

/// The source files beside a project file. The folder is this program's: every source file in it is a
/// module's, named after it.
fn modules_in(project: &Path) -> Result<BTreeMap<String, Module>, String> {
    let folder = project.parent().ok_or("the project has no folder")?;
    let mut modules = BTreeMap::new();
    for entry in std::fs::read_dir(folder).map_err(|why| why.to_string())? {
        let file = entry.map_err(|why| why.to_string())?.path();
        let source = file.extension().is_some_and(|end| ["bas", "cls", "frm"].iter().any(|own| end.eq_ignore_ascii_case(own)));
        let Some(name) = file.file_stem().filter(|_| source).map(|name| name.to_string_lossy().to_lowercase()) else {
            continue;
        };
        let saved = saved(&file);
        let text = std::fs::read_to_string(&file).map_err(|why| format!("{}: {why}", file.display()))?;
        modules.insert(name, Module { file, saved, text });
    }
    Ok(modules)
}

/// This program's connection to CalcVBA's shared service, through `calcvba-service --shared`.
struct Service {
    process: Child,
    requests: ChildStdin,
    lines: Receiver<String>,
    /// The project's name there.
    project: String,
    next: u64,
}

impl Service {
    fn join(program: &Path, project: &Path) -> Result<Self, String> {
        let mut command = Command::new(program);
        command.arg("--shared").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
        let mut process = command.spawn().map_err(|why| format!("{} does not start: {why}", program.display()))?;
        let (Some(requests), Some(answers)) = (process.stdin.take(), process.stdout.take()) else {
            return Err("calcvba-service has no pipes".into());
        };
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(answers).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let mut service = Self { process, requests, lines, project: String::new(), next: 0 };
        let started = service.ask(
            "initialize",
            json!({
                "protocol": "1.8",
                "client": {"name": "dna-calc", "version": env!("CARGO_PKG_VERSION")},
                "events": ["module_text"],
            }),
        )?;
        if started["workspace"] != "shared" {
            return Err("this user's calcvba-service cannot be reached".into());
        }
        let opened = service.ask("workspace.open", json!({"path": project.to_string_lossy()}))?;
        service.project = opened["projects"]
            .as_array()
            .and_then(|all| all.last())
            .and_then(|own| own["name"].as_str())
            .ok_or("calcvba-service named no project")?
            .to_owned();
        Ok(service)
    }

    fn send(&mut self, command: &str, args: Value) -> Result<u64, String> {
        self.next += 1;
        let request = json!({"id": self.next, "command": command, "args": args});
        writeln!(self.requests, "{request}")
            .and_then(|()| self.requests.flush())
            .map_err(|why| format!("calcvba-service: {why}"))?;
        Ok(self.next)
    }

    /// Asks and waits for the answer: only to join, before there are events to keep.
    fn ask(&mut self, command: &str, args: Value) -> Result<Value, String> {
        let id = self.send(command, args)?;
        loop {
            let line = self
                .lines
                .recv_timeout(Duration::from_secs(20))
                .map_err(|_| "calcvba-service does not answer".to_owned())?;
            let Ok(mut answer) = serde_json::from_str::<Value>(&line) else { continue };
            if answer["id"] != json!(id) {
                continue;
            }
            if answer["ok"] == true {
                return Ok(answer["data"].take());
            }
            let error = &answer["errors"][0];
            if error["code"] == "duplicate_project" {
                return Err("another project with the same name is open in an editor".into());
            }
            return Err(error["message"].as_str().unwrap_or("calcvba-service refused").to_owned());
        }
    }

    /// The module and text of an event about this project.
    fn module_text(&self, line: &str) -> Option<(String, String)> {
        let event: Value = serde_json::from_str(line).ok()?;
        let data = &event["data"];
        if event["event"] != "module_text" || !data["project"].as_str()?.eq_ignore_ascii_case(&self.project) {
            return None;
        }
        Some((data["module"].as_str()?.to_lowercase(), data["text"].as_str()?.to_owned()))
    }

    fn set_text(&mut self, module: &str, text: &str) {
        let module = format!("{}.{module}", self.project);
        // A service that ended is seen where its lines end.
        let _ = self.send("module.set_text", json!({"module": module, "text": text, "linked": true}));
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        // Ends this connection alone: the shared service goes on for its other clients.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The `calcvba-service` program: the one `CALCVBA_SERVICE` names, or the one beside this program.
/// Editors must use the same one to share the text as it is typed.
pub fn service_program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("CALCVBA_SERVICE").filter(|named| !named.is_empty()) {
        // "off" and its like name no file: then nothing is shared.
        return Some(PathBuf::from(named)).filter(|program| program.is_file());
    }
    let beside = std::env::current_exe().ok()?.with_file_name(format!("calcvba-service{}", std::env::consts::EXE_SUFFIX));
    beside.is_file().then_some(beside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vba_debug::tests::{UDFS, Window};
    use calc_skin::MacroSecurity;

    const MODULES: &[(&str, &str)] = &[
        ("Module1", UDFS),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", "Attribute VB_Name = \"Sheet1\"\nAttribute VB_Base = \"0{00020820-0000-0000-C000-000000000046}\"\nPublic Sub OnSheet()\nEnd Sub\n"),
        ("ThisWorkbook", "Attribute VB_Name = \"ThisWorkbook\"\nAttribute VB_Base = \"0{00020819-0000-0000-C000-000000000046}\"\n"),
    ];

    /// Ticks until the editor's edits are in the workbook.
    fn take(editing: &mut MacroEditing, window: &Window) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while editing.tick(&window.host).unwrap() == Taken::Nothing {
            assert!(Instant::now() < deadline, "the edit did not come");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Writes a file as an editor saves it, with a time the next look sees as new.
    fn save(file: &Path, text: &str) {
        std::fs::write(file, text).unwrap();
        let later = SystemTime::now() + Duration::from_secs(2);
        std::fs::File::options().write(true).open(file).unwrap().set_modified(later).unwrap();
    }

    fn code_now(window: &Window, module: &str) -> String {
        let folder = private_folder().unwrap();
        let project = window.host.export_macros(&folder.join("p")).unwrap().unwrap();
        let text = modules_in(&project).unwrap().remove(&module.to_lowercase()).expect("the module").text;
        std::fs::remove_dir_all(folder).unwrap();
        text
    }

    /// Native-only: the editor's folder is a real one. A module saved in the editor runs in the
    /// workbook without a save of the workbook; a module's attributes
    /// stay; a module added to the project file comes; the folder goes with the editing.
    #[test]
    fn a_module_saved_in_an_editor_runs_in_the_open_workbook() {
        let window = Window::open(MacroSecurity::Unguarded, MODULES);
        window.enter(1, 1, "7");
        window.enter(1, 2, "=Scale(A1)");
        assert_eq!(window.held(1, 2), Some(21.0));
        let mut editing = MacroEditing::start(&window.host, None).unwrap();
        let folder = editing.project().parent().unwrap().to_path_buf();
        assert!(folder.ends_with("book.xlsm macros"), "{}", folder.display());
        assert_eq!(editing.tick(&window.host).unwrap(), Taken::Nothing);

        let file = folder.join("Module1.bas");
        let text = std::fs::read_to_string(&file).unwrap();
        save(&file, &text.replace("Three = 3", "Three = 5"));
        take(&mut editing, &window);
        window.enter(1, 1, "8");
        assert_eq!(window.held(1, 2), Some(40.0));

        // A document module's file has lines above its code; they and its attributes stay.
        let file = folder.join("Sheet1.cls");
        let before = std::fs::read_to_string(&file).unwrap();
        assert!(before.starts_with("VERSION 1.0 CLASS"));
        let after = before.replace("OnSheet", "OnThisSheet");
        save(&file, &after);
        take(&mut editing, &window);
        assert_eq!(code_now(&window, "Sheet1"), after);

        // A new module comes with the project file.
        std::fs::write(folder.join("Extra.bas"), "Attribute VB_Name = \"Extra\"\r\nPublic Function Half(ByVal x As Double) As Double\r\n    Half = x / 2\r\nEnd Function\r\n").unwrap();
        let project = std::fs::read_to_string(editing.project()).unwrap();
        let own = project.find("    <Module Include=\"Module1.bas\">").unwrap();
        let item = "    <Module Include=\"Extra.bas\">\n    <StreamName>Extra</StreamName>\n    <ReadOnly>false</ReadOnly>\n    <Private>false</Private>\n    </Module>\n";
        save(editing.project(), &format!("{}{item}{}", &project[..own], &project[own..]));
        take(&mut editing, &window);
        window.enter(2, 2, "=Half(A1)");
        assert_eq!(window.held(2, 2), Some(4.0));

        drop(editing);
        assert!(!folder.exists());
    }

    /// Editing asks for no permission to run macros and gives none.
    #[test]
    fn an_edit_does_not_start_macros_that_are_off() {
        let window = Window::open(MacroSecurity::Off, MODULES);
        let mut editing = MacroEditing::start(&window.host, None).unwrap();
        assert!(!window.host.file().unwrap().unsaved);
        let file = editing.project().with_file_name("Module1.bas");
        let text = std::fs::read_to_string(&file).unwrap();
        save(&file, &text.replace("Three = 3", "Three = 5"));
        take(&mut editing, &window);
        assert!(window.host.file().unwrap().unsaved);
        assert!(!window.host.file_macros_enabled());
        assert!(code_now(&window, "Module1").contains("Three = 5"));
        window.enter(1, 2, "=Scale(2)");
        assert_ne!(window.held(1, 2), Some(10.0));
    }

    /// With CalcVBA's shared service: an edit another program makes there comes as it is typed, with
    /// nothing saved, and an edit made here goes to it.
    #[test]
    #[ignore = "needs a calcvba-service program: CALCVBA_SERVICE names it"]
    fn an_edit_on_the_shared_service_comes_as_it_is_typed() {
        let program = service_program().expect("CALCVBA_SERVICE names calcvba-service");
        let window = Window::open(MacroSecurity::Unguarded, MODULES);
        window.enter(1, 1, "7");
        window.enter(1, 2, "=Scale(A1)");
        let mut editing = MacroEditing::start(&window.host, Some(&program)).unwrap();
        assert!(editing.service.is_some());
        let mut editor = Service::join(&program, editing.project()).unwrap();
        let text = editing.modules["module1"].text.clone();
        editor.set_text("Module1", &text.replace("Three = 3", "Three = 6"));
        take(&mut editing, &window);
        window.enter(1, 1, "8");
        assert_eq!(window.held(1, 2), Some(48.0));
        let file = std::fs::read_to_string(editing.project().with_file_name("Module1.bas")).unwrap();
        assert!(file.contains("Three = 3"), "nothing was saved");

        window.host.take_macro_text("Module1", &text.replace("Three = 3", "Three = 9")).unwrap();
        editing.show(&window.host).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let line = editor.lines.recv_timeout(deadline.saturating_duration_since(Instant::now())).expect("the edit arrives");
            if editor.module_text(&line).is_some_and(|(module, text)| module == "module1" && text.contains("Three = 9")) {
                break;
            }
        }
    }
}
