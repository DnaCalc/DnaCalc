//! How a file is saved over another.
use std::{fs::OpenOptions, io::Write, path::{Path, PathBuf}};

/// Writes a new file beside the one it replaces, so a failed save leaves the old file whole. The new file has a name
/// that nobody can guess and that no file has yet: in a folder that others can write to, a link waiting under a known
/// name would lead the bytes elsewhere.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|_| "the operating system could not supply a random name")?;
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(".{:016x}.dnacalc-saving", u64::from_le_bytes(random)));
    let beside = PathBuf::from(beside);
    let failed = |why: std::io::Error| format!("{}: {why}", path.display());
    let mut file = OpenOptions::new().write(true).create_new(true).open(&beside).map_err(failed)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_data());
    drop(file);
    written.and_then(|()| std::fs::rename(&beside, path)).map_err(|why| {
        let _ = std::fs::remove_file(&beside);
        failed(why)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: files of the temporary folder.
    #[test]
    fn a_save_replaces_the_file_or_leaves_it_and_nothing_beside_it() {
        let folder = std::env::temp_dir().join(format!("dnacalc-replace-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("folder")).unwrap();
        let path = folder.join("book.xlsx");
        std::fs::write(&path, b"before").unwrap();
        write_replacing(&path, b"after").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"after");
        // A folder can't be replaced by a file.
        std::fs::write(folder.join("folder/inside"), b"").unwrap();
        assert!(write_replacing(&folder.join("folder"), b"after").is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
