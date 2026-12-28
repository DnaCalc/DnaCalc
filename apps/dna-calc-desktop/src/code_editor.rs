//! The person's code editor: the program they chose, kept in the per-user settings folder, or DNA Kode where it is
//! installed.
#![cfg_attr(not(any(windows, feature = "window")), allow(dead_code))]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const FILE: &str = "macro-editor";
/// The folder beside this program in which its installer puts DNA Kode.
pub const DNA_KODE: &str = "DnaKode";
/// DNA Kode's own program, and the small one that starts it: that one finds .NET, offers it where there is none, and needs
/// none itself. Older DNA Kodes come without it.
const PROGRAM: &str = "DnaKode.IDE.exe";
const LOADER: &str = "DnaKode.Loader.exe";
/// In the settings folder: DNA Kode's entry in the Start menu was there once.
#[cfg_attr(not(windows), allow(dead_code))]
const IN_START_MENU: &str = "dna-kode-in-start-menu";
/// CalcVBA's programs beside this one, and how editors are told where they are. An editor has to use the same ones: they
/// share the text as it is typed, and a debugger of another version may not find a running macro.
const TOOLS: [(&str, &str); 2] = [("CALCVBA_SERVICE", "calcvba-service.exe"), ("CALCVBA_CLI", "calcvba-cli.exe")];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor(PathBuf);

/// The editor the person chose, while it is still there.
pub fn chosen(settings: &Path) -> Option<Editor> {
    let program = PathBuf::from(std::fs::read_to_string(settings.join(FILE)).ok()?.trim());
    (program.is_absolute() && program.is_file()).then_some(Editor(program))
}

/// Keeps `program` as the person's editor.
pub fn choose(settings: &Path, program: PathBuf) -> Result<Editor, String> {
    let name = program.to_str().ok_or("The name of this program can't be kept.")?;
    std::fs::create_dir_all(settings)
        .and_then(|()| std::fs::write(settings.join(FILE), name))
        .map_err(|why| format!("The choice is not kept: {why}"))?;
    Ok(Editor(program))
}

/// DNA Kode as it was installed with this program, beside it, or on the PATH.
pub fn dna_kode() -> Option<Editor> {
    if !cfg!(windows) {
        return None;
    }
    let beside = std::env::current_exe().ok().and_then(|own| own.parent().map(Path::to_owned));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside
        .into_iter()
        .flat_map(|folder| [folder.join(DNA_KODE), folder])
        .chain(std::env::split_paths(&path))
        .map(|folder| folder.join(PROGRAM))
        .find(|program| program.is_file())
        .map(Editor)
}

impl Editor {
    pub fn name(&self) -> String {
        if self.is_dna_kode() {
            return "DNA Kode".to_owned();
        }
        self.0.file_stem().unwrap_or(self.0.as_os_str()).to_string_lossy().into_owned()
    }

    fn is_dna_kode(&self) -> bool {
        self.0.file_stem().is_some_and(|name| name.to_string_lossy().to_lowercase().starts_with("dnakode"))
    }

    /// DNA Kode's loader, where this is a DNA Kode that has one.
    fn loader(&self) -> Option<PathBuf> {
        self.is_dna_kode().then(|| self.0.with_file_name(LOADER)).filter(|loader| loader.is_file())
    }

    /// Starts the editor on the project: DNA Kode opens the project file, others open the folder. DNA Kode's loader is
    /// given back, because the person may have to answer it first ([`Loader::wait`]).
    pub fn open(&self, project: &Path) -> Result<Option<Loader>, String> {
        let folder = project.parent().unwrap_or(project);
        let loader = self.loader();
        let mut start = Command::new(loader.as_ref().unwrap_or(&self.0));
        start
            .arg(if self.is_dna_kode() { project } else { folder })
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(if loader.is_some() { Stdio::piped() } else { Stdio::null() })
            .stderr(Stdio::null());
        if let Some(own) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
            start.envs(tools(own, |name| std::env::var_os(name).is_some()));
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

/// DNA Kode's loader at work. It may ask about .NET, and install it, for some minutes.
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
            // DNA Kode may keep the loader's output open for as long as it runs, so its end is not waited for.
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

/// Gives DNA Kode its entry in the Start menu where an update brought it: the installer makes one, but an update only
/// changes files. Once, so that an entry the person removes stays away.
#[cfg(windows)]
pub fn enter_start_menu(settings: &Path) -> Result<(), String> {
    use calc_platform_desktop::start_menu;
    let (Some(own), Some(menu)) = (std::env::current_exe().ok(), start_menu::folder()) else { return Ok(()) };
    let own = own.parent().unwrap_or(&own);
    let Some(entry) = missing_entry(own, &menu, settings) else { return Ok(()) };
    start_menu::write(&entry, &own.join(DNA_KODE).join(LOADER), own)?;
    keep_entry(settings);
    Ok(())
}

/// The entry that DNA Kode in `own` lacks in the Start menu `menu`. A DNA Calc without an entry of its own was not
/// installed, or its person wants none.
#[cfg_attr(not(windows), allow(dead_code))]
fn missing_entry(own: &Path, menu: &Path, settings: &Path) -> Option<PathBuf> {
    if !own.join(DNA_KODE).join(LOADER).is_file() || settings.join(IN_START_MENU).exists() || !menu.join("DNA Calc.lnk").is_file() {
        return None;
    }
    let entry = menu.join("DNA Kode.lnk");
    if entry.exists() {
        keep_entry(settings);
        return None;
    }
    Some(entry)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn keep_entry(settings: &Path) {
    let kept = std::fs::create_dir_all(settings).and_then(|()| std::fs::write(settings.join(IN_START_MENU), ""));
    if let Err(why) = kept {
        eprintln!("dna-calc-desktop: DNA Kode's entry in the Start menu is not remembered: {why}");
    }
}

/// What an editor is told of CalcVBA's programs in `folder`, where the person has not said it already.
fn tools(folder: &Path, said: impl Fn(&str) -> bool) -> Vec<(&'static str, PathBuf)> {
    let there = TOOLS.map(|(variable, program)| (variable, folder.join(program)));
    there.into_iter().filter(|(variable, program)| !said(variable) && program.is_file()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_editor_is_told_of_calcvbas_programs_unless_the_person_named_others() {
        let folder = std::env::temp_dir().join(format!("dnacalc-tools-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(tools(&folder, |_| false), []);
        for (_, program) in TOOLS {
            std::fs::write(folder.join(program), "").unwrap();
        }
        assert_eq!(tools(&folder, |_| false).len(), 2);
        assert_eq!(tools(&folder, |name| name == "CALCVBA_SERVICE"), [("CALCVBA_CLI", folder.join("calcvba-cli.exe"))]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_chosen_editor_is_kept_while_it_is_installed_and_dna_kode_gets_the_project_file() {
        let folder = std::env::temp_dir().join(format!("dnacalc-editor-{}", std::process::id()));
        let settings = folder.join("settings");
        assert_eq!(chosen(&settings), None);
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("my editor.exe");
        std::fs::write(&program, "").unwrap();
        let editor = choose(&settings, program.clone()).unwrap();
        assert_eq!(editor.name(), "my editor");
        assert_eq!(chosen(&settings), Some(editor));
        std::fs::remove_file(&program).unwrap();
        assert_eq!(chosen(&settings), None, "an editor that is gone is asked about again");
        assert!(Editor("DnaKode.IDE.exe".into()).is_dna_kode());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn dna_kode_is_entered_in_the_start_menu_once() {
        let folder = std::env::temp_dir().join(format!("dnacalc-start-menu-{}", std::process::id()));
        let (own, menu, settings) = (folder.join("own"), folder.join("menu"), folder.join("settings"));
        std::fs::create_dir_all(own.join(DNA_KODE)).unwrap();
        std::fs::create_dir_all(&menu).unwrap();
        std::fs::write(menu.join("DNA Calc.lnk"), "").unwrap();
        assert_eq!(missing_entry(&own, &menu, &settings), None, "this DNA Kode has no loader");
        std::fs::write(own.join(DNA_KODE).join(LOADER), "").unwrap();
        let entry = menu.join("DNA Kode.lnk");
        assert_eq!(missing_entry(&own, &menu, &settings), Some(entry.clone()));
        std::fs::write(&entry, "").unwrap();
        assert_eq!(missing_entry(&own, &menu, &settings), None, "the installer made it");
        std::fs::remove_file(&entry).unwrap();
        assert_eq!(missing_entry(&own, &menu, &settings), None, "the person removed it");
        std::fs::remove_file(settings.join(IN_START_MENU)).unwrap();
        std::fs::remove_file(menu.join("DNA Calc.lnk")).unwrap();
        assert_eq!(missing_entry(&own, &menu, &settings), None, "DNA Calc was not installed");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Native-only: a loader that leaves DNA Kode running with its output, and one for each exit code.
    #[cfg(unix)]
    #[test]
    fn dna_kode_starts_through_its_loader_and_the_loaders_answer_comes_back() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("dnacalc loader-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (program, loader) = (folder.join(PROGRAM), folder.join(LOADER));
        let project = folder.join("Book.basproj");
        let script = |text: &str| {
            std::fs::write(&loader, format!("#!/bin/sh\n{text}\n")).unwrap();
            std::fs::set_permissions(&loader, std::fs::Permissions::from_mode(0o700)).unwrap();
        };
        let answer = || Editor(program.clone()).open(&project).unwrap().unwrap().wait();
        script("printf '%s\\n' \"$1\"; sleep 30 & exit 0");
        let began = std::time::Instant::now();
        assert_eq!(answer(), Answer::Started(Some(project.to_str().unwrap().into())));
        assert!(began.elapsed() < Duration::from_secs(20), "DNA Kode is not waited for");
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
        assert!(Editor(program).open(&folder.join("Book.basproj")).unwrap().is_none());
        let by = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !folder.join("opened").exists() {
            assert!(std::time::Instant::now() < by, "the editor did not start");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(std::fs::read_to_string(folder.join("opened")).unwrap(), folder.to_str().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
