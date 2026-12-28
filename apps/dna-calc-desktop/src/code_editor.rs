//! The person's code editor: the program they chose, kept in the per-user settings folder, or DNA Kode where it is
//! installed.
#![cfg_attr(not(any(windows, feature = "window")), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FILE: &str = "macro-editor";
/// The folder beside this program in which its installer puts DNA Kode.
pub const DNA_KODE: &str = "DnaKode";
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
        .map(|folder| folder.join("DnaKode.IDE.exe"))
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

    /// Starts the editor on the project: DNA Kode opens the project file, others open the folder.
    pub fn open(&self, project: &Path) -> Result<(), String> {
        let folder = project.parent().unwrap_or(project);
        let mut start = Command::new(&self.0);
        start
            .arg(if self.is_dna_kode() { project } else { folder })
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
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
        // An editor that ends must not stay behind as a dead process.
        std::thread::spawn(move || editor.wait());
        Ok(())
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
        Editor(program).open(&folder.join("Book.basproj")).unwrap();
        let by = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !folder.join("opened").exists() {
            assert!(std::time::Instant::now() < by, "the editor did not start");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(std::fs::read_to_string(folder.join("opened")).unwrap(), folder.to_str().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
