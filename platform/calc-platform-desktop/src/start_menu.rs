//! Entries in the person's own Start menu.
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile},
        UI::Shell::{FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink},
    },
    core::{HSTRING, Interface},
};

/// The folder of the entries.
pub fn folder() -> Option<PathBuf> {
    // SAFETY: the system allocates the text, which is freed once it is read.
    unsafe {
        let name = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None).ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0.cast()));
        path
    }
}

/// Writes the entry `entry` (`.lnk`), which starts `program` in `folder`. The calling thread has COM.
pub fn write(entry: &Path, program: &Path, folder: &Path) -> Result<(), String> {
    let text = |path: &Path| HSTRING::from(path.as_os_str());
    // SAFETY: the strings outlive the calls.
    let written = unsafe {
        (|| {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&text(program))?;
            link.SetWorkingDirectory(&text(folder))?;
            link.cast::<IPersistFile>()?.Save(&text(entry), true)
        })()
    };
    written.map_err(|why: windows::core::Error| format!("{}: {why}", entry.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: the entry is Windows' own file.
    #[test]
    fn an_entry_names_its_program() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, STGM_READ};
        assert!(folder().is_some_and(|folder| folder.is_dir()));
        // SAFETY: this thread is the test's own.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
        let entry = std::env::temp_dir().join(format!("dna entry {}.lnk", std::process::id()));
        let program = std::env::current_exe().unwrap();
        write(&entry, &program, program.parent().unwrap()).unwrap();
        let mut name = [0u16; 1024];
        // SAFETY: the buffer outlives the call.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.cast::<IPersistFile>().unwrap().Load(&HSTRING::from(entry.as_os_str()), STGM_READ).unwrap();
            link.GetPath(&mut name, std::ptr::null_mut(), 0).unwrap();
        }
        let read = String::from_utf16_lossy(&name[..name.iter().position(|unit| *unit == 0).unwrap()]);
        assert_eq!(read.to_lowercase(), program.to_string_lossy().to_lowercase());
        std::fs::remove_file(&entry).unwrap();
    }
}
