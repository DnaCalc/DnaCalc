//! The desktop's file-read route for IMPORTCSV and IMPORTTEXT: the bytes of the file a workbook
//! names, read at once from the local file system. `calc_func::import` holds every rule (which
//! paths are good, the encodings, the fields); this only reads, and only a local file: a network
//! (UNC) or device path is refused, as is a file over [`IMPORT_LIMIT`] (dc-psyfa).
use calc_func::ImportRoute;
use std::io::Read;

/// The largest file an import reads, as for an add-in file (32 MiB).
pub const IMPORT_LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct LocalFiles;

impl ImportRoute for LocalFiles {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        if !local_path(path) {
            return None;
        }
        // The kind is read before opening: opening a pipe or a device can block or act.
        if !std::fs::metadata(path).ok()?.is_file() {
            return None;
        }
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK);
        let file = options.open(path).ok()?;
        // Another file can have taken the name meanwhile, so what was opened counts.
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > IMPORT_LIMIT || is_kernel_file(&file) {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(IMPORT_LIMIT + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 <= IMPORT_LIMIT).then_some(bytes)
    }
}

/// Whether the file is one that the system makes up as it is read, such as `/proc/self/environ` with the person's
/// environment. It says that it is an ordinary file, but it is on none of the disks.
#[cfg(target_os = "linux")]
fn is_kernel_file(file: &std::fs::File) -> bool {
    use std::os::fd::AsRawFd;
    // SAFETY: the file is open, and fstatfs fills the plain structure given.
    let kind = unsafe {
        let mut system: libc::statfs = std::mem::zeroed();
        if libc::fstatfs(file.as_raw_fd(), &mut system) != 0 {
            return true;
        }
        system.f_type
    };
    [libc::PROC_SUPER_MAGIC as i64, libc::SYSFS_MAGIC as i64, 0x6462_6720].contains(&(kind as i64))
}
#[cfg(not(target_os = "linux"))]
fn is_kernel_file(_: &std::fs::File) -> bool {
    false
}

/// Whether `path` names a file on this machine's own disks: not a network share (`\\server`,
/// `//server`), not a Win32 device or raw namespace path (`\\.\`, `\\?\`, `\??\`), and not a
/// reserved device name (`CON`, `NUL`, `COM1`, ...), whatever its extension or the stream it names. A drive letter of
/// a network folder is refused on Windows.
fn local_path(path: &str) -> bool {
    let p = path.trim_start();
    let slash = |c: char| c == '\\' || c == '/';
    let mut chars = p.chars();
    if let (Some(a), Some(b)) = (chars.next(), chars.next())
        && slash(a)
        && slash(b)
    {
        return false;
    }
    if p.starts_with("\\??\\") || p.starts_with("/??/") {
        return false;
    }
    if calc_platform_desktop::origin::is_network_path(std::path::Path::new(p)) {
        return false;
    }
    let last = p.rsplit(slash).next().unwrap_or(p);
    // `C:CON` is a name on a drive, `CON:x` a device.
    let last = match last.split_once(':') {
        Some((drive, name)) if drive.len() == 1 => name,
        _ => last,
    };
    let stem = last
        .split(['.', ':'])
        .next()
        .unwrap_or(last)
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    !reserved
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: reads a file of the temporary folder from disk. A folder and a missing
    /// file are unreadable, which the import turns into #VALUE!.
    #[test]
    fn reads_a_file_and_refuses_a_folder() {
        let folder = std::env::temp_dir().join(format!("dnacalc-import-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.csv");
        std::fs::write(
            &file,
            b"a,b
1,2
",
        )
        .unwrap();
        assert_eq!(
            LocalFiles.read(file.to_str().unwrap()).as_deref(),
            Some(
                &b"a,b
1,2
"[..]
            )
        );
        assert_eq!(LocalFiles.read(folder.to_str().unwrap()), None);
        assert_eq!(
            LocalFiles.read(folder.join("missing.csv").to_str().unwrap()),
            None
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Native-only: Linux's own files, whose environment can hold a person's keys.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_the_system_makes_up_is_not_read() {
        assert_eq!(LocalFiles.read("/proc/self/environ"), None);
        assert_eq!(LocalFiles.read("/sys/kernel/uevent_seqnum"), None);
    }

    /// Native-only: writes files to the temporary folder. A file over 32 MiB is not read; one of
    /// exactly 32 MiB is.
    #[test]
    fn a_file_over_32_mib_is_not_read() {
        let folder = std::env::temp_dir().join(format!("dnacalc-import-big-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let big = folder.join("big.txt");
        let file = std::fs::File::create(&big).unwrap();
        file.set_len(IMPORT_LIMIT + 1).unwrap();
        assert_eq!(LocalFiles.read(big.to_str().unwrap()), None);
        file.set_len(IMPORT_LIMIT).unwrap();
        assert_eq!(
            LocalFiles.read(big.to_str().unwrap()).map(|bytes| bytes.len() as u64),
            Some(IMPORT_LIMIT)
        );
        drop(file);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Network shares, device namespaces and reserved device names are refused before any file
    /// system call; ordinary local paths pass.
    #[test]
    fn network_and_device_paths_are_refused() {
        for path in [
            r"\\server\share\data.csv",
            "//server/share/data.csv",
            r"\/server\share",
            r"\\?\C:\data.csv",
            r"\\.\PhysicalDrive0",
            r"\\.\pipe\name",
            r"\??\C:\data.csv",
            "  \\\\server\\share\\a.txt",
            r"C:\folder\CON",
            r"C:\folder\nul.txt",
            "COM1",
            r"C:\x\lpt9.csv",
            "conin$",
            r"C:\x\aux .txt",
            r"C:\x\CON:stream",
            "NUL:a.csv",
            "C:con",
        ] {
            assert!(!local_path(path), "{path}");
            assert_eq!(LocalFiles.read(path), None, "{path}");
        }
        for path in [
            r"C:\data\a.csv",
            "/home/me/a.csv",
            r"C:\x\console.txt",
            r"C:\x\com10.txt",
            r"C:\x\connect.csv",
            "relative/a.csv",
        ] {
            assert!(local_path(path), "{path}");
        }
    }
}
