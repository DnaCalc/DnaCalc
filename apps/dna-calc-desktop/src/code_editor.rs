//! Starts a code editor on a workbook's macros or on a project. Which editor that is, the person says in the Workshop
//! (workshop.rs).
#![cfg_attr(not(any(windows, feature = "window")), allow(dead_code))]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The folders beside this program in which its installer puts DNA Calc IDE. The second is of before 2027, when the IDE was
/// called DnaKode.
const FOLDERS: [&str; 2] = ["IDE", "DnaKode"];
/// DNA Calc IDE's own program, and the small one that starts it: that one finds .NET, offers it where there is none, and
/// needs none itself. Older ones come without it. The new names go first: an update deletes no files, so both can be there.
const NAMES: [(&str, &str); 2] = [("CalcIDE.exe", "CalcIDE.Loader.exe"), ("DnaKode.IDE.exe", "DnaKode.Loader.exe")];
/// The folder beside this program that has CalcVBA's programs. A build of a developer has them beside itself.
const CALCVBA: &str = "CalcVBA";
/// CalcVBA's programs, and how editors are told where they are. An editor has to use the same ones: they
/// share the text as it is typed, and a debugger of another version may not find a running macro.
const TOOLS: [(&str, &str); 2] = [("CALCVBA_SERVICE", "calcvba-service.exe"), ("CALCVBA_CLI", "calcvba-cli.exe")];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    name: String,
    program: PathBuf,
    /// The terminal it runs in, with what goes before its own command there.
    terminal: Option<(PathBuf, &'static [&'static str])>,
}

/// DNA Calc IDE as it was installed with this program, beside it, or on the PATH.
pub fn calc_ide() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let beside = std::env::current_exe().ok().and_then(|own| own.parent().map(Path::to_owned));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside
        .into_iter()
        .flat_map(|folder| FOLDERS.map(|name| folder.join(name)).into_iter().chain([folder]))
        .chain(std::env::split_paths(&path))
        .find_map(|folder| ide_in(&folder))
}

/// DNA Calc IDE in this folder, by its new or its old name.
pub fn ide_in(folder: &Path) -> Option<PathBuf> {
    NAMES.map(|(program, _)| folder.join(program)).into_iter().find(|program| program.is_file())
}

fn loader_in(folder: &Path) -> Option<PathBuf> {
    NAMES.map(|(_, loader)| folder.join(loader)).into_iter().find(|loader| loader.is_file())
}

/// Whether a program is DNA Calc IDE or its loader, by its name.
pub fn is_ide(program: &Path) -> bool {
    let name = program.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    name == "calcide" || name == "calcide.loader" || name.starts_with("dnakode")
}

/// What a person calls a folder of this installation.
pub fn called(folder: &str) -> &str {
    if FOLDERS.contains(&folder) { "DNA Calc IDE" } else { folder }
}

impl Editor {
    pub fn new(name: String, program: PathBuf) -> Self {
        Self { name, program, terminal: None }
    }

    pub fn in_terminal(name: String, program: PathBuf, terminal: PathBuf, before: &'static [&'static str]) -> Self {
        Self { name, program, terminal: Some((terminal, before)) }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// DNA Calc IDE's loader, where this is a DNA Calc IDE that has one.
    fn loader(&self) -> Option<PathBuf> {
        is_ide(&self.program).then(|| loader_in(self.program.parent()?)).flatten()
    }

    /// Starts the editor on the macros in the folder of `project`: DNA Calc IDE opens the project file, others the folder.
    /// DNA Calc IDE's loader is given back, because the person may have to answer it first ([`Loader::wait`]).
    pub fn open(&self, project: &Path) -> Result<Option<Loader>, String> {
        self.start(if is_ide(&self.program) { project } else { project.parent().unwrap_or(project) })
    }

    /// Starts the editor on a file or folder.
    pub fn start(&self, what: &Path) -> Result<Option<Loader>, String> {
        let loader = self.loader();
        let mut start = match &self.terminal {
            Some((terminal, before)) => {
                let mut start = Command::new(terminal);
                start.args(*before).arg(&self.program);
                start
            }
            None => Command::new(loader.as_ref().unwrap_or(&self.program)),
        };
        start
            .arg(what)
            .current_dir(if what.is_dir() { what } else { what.parent().unwrap_or(what) })
            .stdin(Stdio::null())
            .stdout(if loader.is_some() { Stdio::piped() } else { Stdio::null() })
            .stderr(Stdio::null());
        if let Some(own) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
            start.envs(tools(own, |name| std::env::var_os(name).map(PathBuf::from)));
        }
        #[cfg(windows)]
        {
            // No console window for an editor's .cmd file.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::os::windows::process::CommandExt::creation_flags(&mut start, CREATE_NO_WINDOW);
        }
        let mut editor = start.spawn().map_err(|why| format!("{} did not start: {why}", self.name()))?;
        if loader.is_some() {
            return Ok(Some(Loader(editor)));
        }
        // An editor that ends must not stay behind as a dead process.
        std::thread::spawn(move || editor.wait());
        Ok(None)
    }
}

/// DNA Calc IDE's loader at work. It may ask about .NET, and install it, for some minutes.
#[derive(Debug)]
pub struct Loader(Child);

/// What the loader came to, by its exit code, with its line for the person where it wrote one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Started(Option<String>),
    Failed(Option<String>),
    Cancelled(Option<String>),
    /// The person wants another editor.
    OtherEditor,
    /// .NET is installed, and Windows has to restart first.
    Restart(Option<String>),
}

impl Loader {
    /// Waits for its end.
    pub fn wait(mut self) -> Answer {
        let (line, said) = std::sync::mpsc::channel();
        if let Some(out) = self.0.stdout.take() {
            // DNA Calc IDE may keep the loader's output open for as long as it runs, so its end is not waited for.
            std::thread::spawn(move || {
                let mut text = Vec::new();
                let _ = BufReader::new(out.take(4096)).read_until(b'\n', &mut text);
                let _ = line.send(String::from_utf8_lossy(&text).trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').to_owned());
            });
        }
        let ended = self.0.wait();
        let said = said.recv_timeout(Duration::from_millis(500)).ok().filter(|text| !text.is_empty());
        match ended.map(|status| status.code()) {
            Ok(Some(0)) => Answer::Started(said),
            Ok(Some(2)) => Answer::Cancelled(said),
            Ok(Some(3)) => Answer::OtherEditor,
            Ok(Some(4)) => Answer::Restart(said),
            _ => Answer::Failed(said),
        }
    }
}

/// `calcvba-service` of a DNA Calc in `folder`.
pub fn service(folder: &Path) -> Option<PathBuf> {
    let program = format!("calcvba-service{}", std::env::consts::EXE_SUFFIX);
    [folder.join(CALCVBA).join(&program), folder.join(program)].into_iter().find(|program| program.is_file())
}

/// What an editor is told of CalcVBA's programs, for a DNA Calc in `folder`: both, or neither where the person named one of them, so that
/// the two are never of different versions by our doing. `CALCVBA_SERVICE=off` stands, and names no program.
fn tools(folder: &Path, named: impl Fn(&str) -> Option<PathBuf>) -> Vec<(&'static str, PathBuf)> {
    let named = TOOLS.map(|(variable, _)| named(variable).filter(|named| !named.as_os_str().is_empty()));
    if named[1].is_some() || named[0].as_deref().is_some_and(Path::is_file) {
        return Vec::new();
    }
    let places = [folder.join(CALCVBA), folder.to_owned()].map(|place| TOOLS.map(|(variable, program)| (variable, place.join(program))));
    let Some(ours) = places.into_iter().find(|ours| ours.iter().all(|(_, program)| program.is_file())) else { return Vec::new() };
    ours.into_iter().zip(named).filter(|(_, named)| named.is_none()).map(|(ours, _)| ours).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_editor_is_told_of_both_calcvba_programs_or_of_neither() {
        let folder = std::env::temp_dir().join(format!("dnacalc-tools-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [service, cli] = TOOLS.map(|(_, program)| folder.join(program));
        std::fs::write(&service, "").unwrap();
        assert_eq!(tools(&folder, |_| None), [], "one of the two is missing");
        std::fs::write(&cli, "").unwrap();
        let both = [("CALCVBA_SERVICE", service.clone()), ("CALCVBA_CLI", cli.clone())];
        assert_eq!(tools(&folder, |_| None), both);
        assert_eq!(tools(&folder, |_| Some(PathBuf::new())), both, "an empty variable says nothing");
        for (one, _) in TOOLS {
            assert_eq!(tools(&folder, |name| (name == one).then(|| service.clone())), [], "{one} is the person's");
        }
        let off = |name: &str| (name == "CALCVBA_SERVICE").then(|| PathBuf::from("off"));
        assert_eq!(tools(&folder, off), [("CALCVBA_CLI", cli)]);
        assert_eq!(tools(&folder, |name| (name == "CALCVBA_CLI").then(|| PathBuf::from("gone"))), []);
        // As it is installed: in a folder of their own, and both from there.
        let own = folder.join(CALCVBA);
        std::fs::create_dir_all(&own).unwrap();
        let installed = TOOLS.map(|(variable, program)| (variable, own.join(program)));
        std::fs::write(&installed[0].1, "").unwrap();
        assert_eq!(tools(&folder, |_| None), both, "one of the two is missing there");
        std::fs::write(&installed[1].1, "").unwrap();
        assert_eq!(tools(&folder, |_| None), installed);
        let named = format!("calcvba-service{}", std::env::consts::EXE_SUFFIX);
        std::fs::write(folder.join(&named), "").unwrap();
        assert_eq!(super::service(&folder).is_some_and(|program| program.starts_with(&own)), cfg!(windows));
        std::fs::write(own.join(&named), "").unwrap();
        assert_eq!(super::service(&folder), Some(own.join(&named)));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Native-only: looks for files.
    #[test]
    fn the_ide_is_found_by_its_new_name_and_its_old_one() {
        let folder = std::env::temp_dir().join(format!("dnacalc-ide-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let editor = |program: &str| Editor::new("IDE".into(), folder.join(program));
        assert_eq!(ide_in(&folder), None);
        for (program, loader) in [NAMES[1], NAMES[0]] {
            std::fs::write(folder.join(program), "").unwrap();
            assert_eq!(ide_in(&folder), Some(folder.join(program)), "the new one wins where both are");
            std::fs::write(folder.join(loader), "").unwrap();
            assert_eq!(editor(program).loader(), Some(folder.join(loader)));
        }
        assert_eq!(editor("code.exe").loader(), None);
        assert!(["CalcIDE.exe", "calcide.loader.exe", "DnaKode.IDE.exe"].iter().all(|name| is_ide(Path::new(name))));
        assert!(!["dnacalc.exe", "calcvba-cli.exe", "CalcIDEA.exe"].iter().any(|name| is_ide(Path::new(name))));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Native-only: a loader that leaves DNA Calc IDE running with its output, and one for each exit code.
    #[cfg(unix)]
    #[test]
    fn calc_ide_starts_through_its_loader_and_the_loaders_answer_comes_back() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("dnacalc loader-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (program, loader) = (folder.join(NAMES[0].0), folder.join(NAMES[0].1));
        let project = folder.join("Book.basproj");
        let script = |text: &str| {
            std::fs::write(&loader, format!("#!/bin/sh\n{text}\n")).unwrap();
            std::fs::set_permissions(&loader, std::fs::Permissions::from_mode(0o700)).unwrap();
        };
        let answer = || Editor::new("DNA Calc IDE".into(), program.clone()).open(&project).unwrap().unwrap().wait();
        script("printf '%s\\n' \"$1\"; sleep 30 & exit 0");
        let began = std::time::Instant::now();
        assert_eq!(answer(), Answer::Started(Some(project.to_str().unwrap().into())));
        assert!(began.elapsed() < Duration::from_secs(20), "DNA Calc IDE is not waited for");
        script("exit 0");
        assert_eq!(answer(), Answer::Started(None));
        script("printf 'No .NET. \\303\\251\\nmore'; exit 1");
        assert_eq!(answer(), Answer::Failed(Some("No .NET. é".into())));
        script("exit 2");
        assert_eq!(answer(), Answer::Cancelled(None));
        script("exit 3");
        assert_eq!(answer(), Answer::OtherEditor);
        script("echo Restart; exit 4");
        assert_eq!(answer(), Answer::Restart(Some("Restart".into())));
        script("exit 77");
        assert_eq!(answer(), Answer::Failed(None));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Native-only: starts a program with the folder, whose name has a space.
    #[cfg(unix)]
    #[test]
    fn an_editor_opens_the_projects_folder() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("dnacalc-editor open-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("editor");
        std::fs::write(&program, "#!/bin/sh\nprintf %s \"$1\" > \"$1/opened.part\" && mv \"$1/opened.part\" \"$1/opened\"\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let editor = Editor::in_terminal("Ed".into(), program, "/usr/bin/env".into(), &["-u", "NOTHING"]);
        assert!(editor.open(&folder.join("Book.basproj")).unwrap().is_none());
        let by = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !folder.join("opened").exists() {
            assert!(std::time::Instant::now() < by, "the editor did not start");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(std::fs::read_to_string(folder.join("opened")).unwrap(), folder.to_str().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
