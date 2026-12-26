//! The person's code editor: the program they chose, kept in the per-user settings folder, or DNA Kode where it is
//! installed.
#![cfg_attr(not(any(windows, feature = "window")), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FILE: &str = "macro-editor";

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

/// DNA Kode beside this program or on the PATH.
pub fn dna_kode() -> Option<Editor> {
    if !cfg!(windows) {
        return None;
    }
    let beside = std::env::current_exe().ok().and_then(|own| own.parent().map(Path::to_owned));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside
        .into_iter()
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

/// Shows a folder in the desktop's file manager.
#[cfg(any(windows, feature = "window"))]
pub fn show_folder(folder: &Path) {
    calc_platform_desktop::dialogs::open_url(&address(folder));
}

/// A folder as the desktop opens it: its path on Windows, a `file:` address elsewhere.
fn address(folder: &Path) -> String {
    let folder = folder.to_string_lossy();
    if cfg!(windows) {
        return folder.into_owned();
    }
    let mut address = "file://".to_owned();
    for byte in folder.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            address.push(char::from(byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use super::*;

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
        if cfg!(unix) {
            assert_eq!(address(Path::new("/tmp/Bü 1 macros")), "file:///tmp/B%C3%BC%201%20macros");
        }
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
