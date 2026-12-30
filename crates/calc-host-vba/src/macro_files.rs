//! The files that a project's macros reach in a program (dc-hsa5.12). They are the computer's own files under their own
//! names, on every system. Off Windows a person may choose Windows compatibility for a workbook: with it, or with folders a person mounts, macros see drives and
//! Windows paths: `C:` is a folder of DNA Calc's, the home folder is `C:\Users\<name>`, and any other file is on `Z:`.
//!
//! None of this gives a right: a Guarded project reaches a file only in the folders of a mount configuration.

use crate::files::{FileSession, HostPolicy, WindowsMountAccess};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

fn fail(message: impl Into<String>) -> String {
    message.into()
}

/// What decides how macros see files.
#[derive(Clone, Copy, Default)]
pub struct MacroFiles<'a> {
    /// The workbook's own file; `None` for one that was never saved.
    pub workbook: Option<&'a Path>,
    /// The person's choice for this workbook.
    pub windows_compatibility: bool,
    /// A mount configuration the person names. Without one it is `$XDG_CONFIG_HOME/dnacalc/mounts.toml` where that
    /// exists; its mounts count only with Windows compatibility, its native libraries always.
    pub mounts: Option<&'a Path>,
    /// The macro level is Unguarded.
    pub unguarded: bool,
    /// Only the mounted folders can be reached (`--sandbox`), so nothing else gets a path.
    pub confined: bool,
    /// Files chosen before the run, and whether the macro may write each.
    pub picked: &'a [(String, bool)],
}

/// The files of one workbook's macros, worked out once and opened as often as its project loads.
pub struct MacroFilePlan {
    policy: HostPolicy,
    full_name: Option<String>,
    starting_directory: Option<String>,
    needs_unguarded: bool,
    directories: MountDirectories,
}

impl MacroFilePlan {
    /// A session with a current directory of its own.
    pub fn open(&self) -> Result<FileSession, String> {
        let mut files = FileSession::new(self.policy.clone());
        if self.needs_unguarded {
            files = files.for_unguarded_macros();
        }
        if let Some(directory) = &self.starting_directory {
            files
                .set_default_directory(directory.clone())
                .map_err(|error| fail(format!("cannot set the starting directory of macros: {error}")))?;
        }
        Ok(files)
    }

    /// [`Self::open`] for a program that keeps the workbook's file under the computer's own path.
    pub fn open_for_program(&self) -> Result<FileSession, String> {
        let files = self.open()?;
        if !self.policy.windows_faithful {
            return Ok(files);
        }
        let folders: Vec<_> = self.directories.iter().map(|(windows, (host, _))| (windows.clone(), host.clone())).collect();
        Ok(files.with_host_paths(std::sync::Arc::new(move |path| host_file(&folders, path))))
    }

    /// The workbook's full name as its macros see it.
    pub fn full_name(&self) -> Option<&str> {
        self.full_name.as_deref()
    }

    /// The mounted folders, and whether each may be written.
    pub fn directories(&self) -> impl Iterator<Item = (&Path, bool)> {
        self.directories.values().map(|(path, mode)| (path.as_path(), matches!(mode, Mode::ReadWrite)))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    default_directory: Option<String>,
    #[serde(default)]
    native_library_dirs: Vec<PathBuf>,
    #[serde(default)]
    native_callback: Vec<NativeCallback>,
    #[serde(default)]
    mount: Vec<Mount>,
}

/// A function of a native library that calls back a macro's procedure, given with `AddressOf`, only until it returns.
/// The address ends with the call, so a function that keeps it for later must not be named here.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeCallback {
    /// The library's file.
    library: PathBuf,
    /// Its exported name: the `Alias` of the `Declare`, or its name without one.
    function: String,
    /// Which parameter takes the address, counted from 1.
    parameter: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mount {
    windows: String,
    host: PathBuf,
    #[serde(default)]
    mode: Mode,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Mode {
    Read,
    #[default]
    ReadWrite,
}

impl From<Mode> for WindowsMountAccess {
    fn from(value: Mode) -> Self {
        match value {
            Mode::Read => Self::Read,
            Mode::ReadWrite => Self::ReadWrite,
        }
    }
}

fn home_path() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// The person's Documents folder. Windows says where it is, because OneDrive and people move it out of the home folder.
#[cfg(windows)]
fn documents_path() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath}};
    let mut path = std::ptr::null_mut();
    // SAFETY: the call writes one pointer, to a text with a zero at its end, which this function frees in every case.
    let found = unsafe {
        let answer = SHGetKnownFolderPath(&FOLDERID_Documents, 0, std::ptr::null_mut(), &mut path);
        let found = (answer >= 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|at| *path.add(*at) != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, length)))
        });
        CoTaskMemFree(path.cast());
        found
    };
    found.filter(|folder| folder.is_dir())
}

#[cfg(not(windows))]
fn documents_path() -> Option<PathBuf> {
    home_path().map(|home| home.join("Documents")).filter(|folder| folder.is_dir())
}

fn home_component(home: Option<&Path>) -> &str {
    home.and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .filter(|name| !name.contains(['\\', '/', ':', '*', '?', '<', '>', '"', '|']))
        .unwrap_or("User")
}

fn config_path(options: &MacroFiles<'_>, home: Option<&Path>) -> Option<PathBuf> {
    options.mounts.map(Path::to_owned).or_else(|| {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| home.map(|path| path.join(".config")))
            .map(|path| path.join("dnacalc/mounts.toml"))
    })
}

fn read_config(options: &MacroFiles<'_>, home: Option<&Path>) -> Result<Option<(PathBuf, Config)>, String> {
    let Some(path) = config_path(options, home) else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound && options.mounts.is_none() => {
            return Ok(None);
        }
        Err(error) => {
            return Err(fail(format!(
                "cannot read mount configuration {}: {error}",
                path.display()
            )));
        }
    };
    let config = toml::from_str(&text).map_err(|error| {
        fail(format!(
            "invalid mount configuration {}: {error}",
            path.display()
        ))
    })?;
    Ok(Some((path, config)))
}

/// Each mounted folder by its Windows path in lower case.
type MountDirectories = BTreeMap<Vec<String>, (PathBuf, Mode)>;

fn add_mount(
    policy: HostPolicy,
    mut mount: Mount,
    directories: &mut MountDirectories,
) -> Result<HostPolicy, String> {
    let host = std::fs::canonicalize(&mount.host).map_err(|error| {
        fail(format!(
            "mount directory {} is unavailable: {error}",
            mount.host.display()
        ))
    })?;
    if !host.is_dir() {
        return Err(fail(format!(
            "mount directory {} is unavailable",
            mount.host.display()
        )));
    }
    if mount
        .windows
        .trim_end_matches(['/', '\\'])
        .eq_ignore_ascii_case("C:")
        && host.parent().is_none()
    {
        return Err(fail("the Windows C: root must map to a private directory"));
    }
    let key = mount
        .windows
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect();
    directories.insert(key, (host.clone(), mount.mode));
    mount.host = host;
    let access = mount.mode.into();
    if let Some(share) = mount.windows.strip_prefix(r"\\") {
        let mut parts = share.trim_end_matches('\\').split('\\');
        if let (Some(server), Some(share), None) = (parts.next(), parts.next(), parts.next())
            && [server, share].into_iter().all(|part| {
                !part.is_empty()
                    && !matches!(part, "." | "..")
                    && !part.contains(['/', ':', '*', '?', '<', '>', '"', '|', '\0'])
            })
        {
            return Ok(policy.with_windows_unc_mount(server, share, mount.host, access));
        }
        return Err(fail(format!("invalid UNC mount {:?}", mount.windows)));
    }
    policy
        .with_windows_drive_mount(&mount.windows, mount.host, access)
        .map_err(|error| fail(format!("invalid mount {:?}: {error}", mount.windows)))
}

fn built_in(
    mut policy: HostPolicy,
    home: Option<&Path>,
    user: &str,
    whole_home: bool,
    whole_computer: bool,
    directories: &mut MountDirectories,
) -> Result<(HostPolicy, String), String> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|path| path.join(".local/share")))
        .ok_or_else(|| fail("mount configuration needs XDG_DATA_HOME, HOME or --mounts"))?;
    let private = data.join("dnacalc/drive_c");
    let user_prefix = format!(r"C:\Users\{user}");
    let default_directory = format!(r"{user_prefix}\Documents");
    let private_documents = private.join("Users").join(user).join("Documents");
    std::fs::create_dir_all(&private_documents).map_err(|error| {
        fail(format!(
            "cannot create private workbook tree {}: {error}",
            private.display()
        ))
    })?;
    directories.insert(vec!["c:".to_owned()], (private.clone(), Mode::ReadWrite));
    policy = policy.with_windows_drive_root('C', &private);

    if let Some(home) = home.filter(|_| whole_home) {
        let documents = home.join("Documents");
        let desktop = home.join("Desktop");
        let temp = home.join("tmp");
        let documents = if documents.is_dir() {
            documents
        } else {
            private_documents
        };
        for (windows, host) in [
            (user_prefix.clone(), home.to_owned()),
            (default_directory.clone(), documents),
            (format!(r"{user_prefix}\Desktop"), desktop),
            (r"C:\Temp".to_owned(), temp),
        ] {
            if host.is_dir() {
                policy = add_mount(
                    policy,
                    Mount {
                        windows,
                        host,
                        mode: Mode::ReadWrite,
                    },
                    directories,
                )?;
            }
        }
    }
    if whole_computer {
        // Every other file has a path too: the longest mount that holds a file names it.
        let root = Mount { windows: r"Z:\".to_owned(), host: PathBuf::from("/"), mode: Mode::ReadWrite };
        policy = add_mount(policy, root, directories)?;
    }
    Ok((policy, default_directory))
}

fn host_path(path: &Path, config: &Path, home: Option<&Path>) -> Result<PathBuf, String> {
    if let Ok(suffix) = path.strip_prefix("~") {
        return home
            .map(|home| home.join(suffix))
            .ok_or_else(|| fail("a mount using ~ needs HOME"));
    }
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    Ok(config.parent().unwrap_or_else(|| Path::new("")).join(path))
}

/// The native libraries of the configuration. They are for every macro at Unguarded, with Windows compatibility or not.
fn add_native(
    policy: &mut HostPolicy,
    directories: Vec<PathBuf>,
    callbacks: Vec<NativeCallback>,
    config: &Path,
    home: Option<&Path>,
) -> Result<(), String> {
    for directory in directories {
        let host = host_path(&directory, config, home)?;
        let directory = std::fs::canonicalize(&host)
            .map_err(|error| fail(format!("native library directory {} is unavailable: {error}", host.display())))?;
        if !directory.is_dir() {
            return Err(fail(format!("native library directory {} is unavailable", directory.display())));
        }
        policy.native_library_dirs.push(directory);
    }
    for callback in callbacks {
        let library = std::path::absolute(host_path(&callback.library, config, home)?).map_err(|error| fail(error.to_string()))?;
        let parameter = callback.parameter.checked_sub(1)
            .ok_or_else(|| fail(format!("native callback {}: parameters are counted from 1", callback.function)))?;
        // A Declare that gives a path keeps it as written, and one that gives a name finds the resolved folder's file.
        // The file may be missing: macOS keeps its own libraries in one cache, and only their folders exist.
        let resolved = library.parent().and_then(|folder| std::fs::canonicalize(folder).ok())
            .zip(library.file_name()).map(|(folder, name)| folder.join(name));
        for path in resolved.into_iter().chain([library]) {
            policy.synchronous_native_callbacks.insert((path, callback.function.clone(), parameter));
        }
    }
    Ok(())
}

/// `raw` with its links resolved, also where only its folder exists.
pub fn canonical_host_path(raw: &str) -> Option<PathBuf> {
    let absolute = std::path::absolute(Path::new(raw)).ok()?;
    if let Ok(canonical) = std::fs::canonicalize(&absolute) {
        return Some(canonical);
    }
    let parent = absolute.parent()?;
    let name = absolute.file_name()?;
    let canonical_parent = std::fs::canonicalize(parent).ok()?;
    Some(canonical_parent.join(name))
}

/// The computer's path of the file that `windows` names in full, by the longest of the mounted `folders`.
fn host_file(folders: &[(Vec<String>, PathBuf)], windows: &str) -> Option<String> {
    let parts: Vec<_> = windows.split(['\\', '/']).filter(|part| !part.is_empty() && *part != ".").collect();
    if parts.contains(&"..") {
        return None;
    }
    let holds = |prefix: &[String]| {
        prefix.len() <= parts.len() && prefix.iter().zip(&parts).all(|(folder, part)| *folder == part.to_lowercase())
    };
    let (prefix, host) = folders.iter().filter(|(prefix, _)| holds(prefix)).max_by_key(|(prefix, _)| prefix.len())?;
    let mut path = host.clone();
    for part in &parts[prefix.len()..] {
        let exact = path.join(part);
        // Windows finds a file whatever the case of its letters.
        let found = (!exact.exists()).then(|| std::fs::read_dir(&path).ok()).flatten().and_then(|entries| {
            entries.flatten().map(|entry| entry.file_name())
                .find(|name| name.to_str().is_some_and(|name| name.to_lowercase() == part.to_lowercase()))
        });
        path = found.map_or(exact, |name| path.join(name));
    }
    Some(path.to_string_lossy().into_owned())
}

fn macro_policy() -> HostPolicy {
    HostPolicy {
        allow_process_spawn: false,
        allow_dynamic_link: cfg!(any(target_os = "linux", target_os = "macos")),
        // Off Windows this is CalcVBA's portable classes; the VBA host withholds them in Guarded.
        allow_com_activation: cfg!(not(windows)),
        allow_interaction: false,
        windows_faithful: true,
        ..HostPolicy::native()
    }
}

/// The workbook's full path, off Windows with the links of its folder resolved where the folder still exists.
fn resolved_workbook(book: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(book)
        .map_err(|error| fail(format!("cannot resolve {}: {error}", book.display())))?;
    let folder = absolute.parent().ok_or_else(|| fail("the workbook has no parent directory"))?;
    // Excel shows the drive letter a person opened the file by, also where that is a folder of another computer.
    let folder = if cfg!(windows) { None } else { std::fs::canonicalize(folder).ok() }.unwrap_or_else(|| folder.to_owned());
    let name = absolute.file_name().ok_or_else(|| fail("the workbook has no file name"))?;
    Ok(folder.join(name))
}

impl MacroFiles<'_> {
    pub fn plan(&self) -> Result<MacroFilePlan, String> {
        let windows = self.windows_compatibility || self.mounts.is_some();
        if cfg!(windows) && (windows || self.confined) {
            return Err(fail("mounted folders and Windows compatibility are for macOS and Linux"));
        }
        if windows {
            return self.windows_plan();
        }
        // The folders of the Windows view are also what a confined run may reach.
        let directories = if self.confined { self.windows_plan()?.directories } else { MountDirectories::new() };
        let workbook = self.workbook.map(resolved_workbook).transpose()?;
        let shown = |path: PathBuf| match cfg!(windows) {
            true => crate::excel_path(&path),
            false => path.to_string_lossy().into_owned(),
        };
        let mut policy = HostPolicy { windows_faithful: false, ..macro_policy() };
        // Of the configuration only the native libraries count here: its mounts are for Windows paths.
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            let home = home_path();
            if let Some((path, config)) = read_config(self, home.as_deref())? {
                add_native(&mut policy, config.native_library_dirs, config.native_callback, &path, home.as_deref())?;
            }
        }
        policy.native_library_dirs.extend(workbook.as_deref().and_then(Path::parent).map(Path::to_owned));
        Ok(MacroFilePlan {
            policy,
            full_name: workbook.map(shown),
            starting_directory: documents_path().or_else(home_path).map(shown),
            needs_unguarded: true,
            directories,
        })
    }

    fn windows_plan(&self) -> Result<MacroFilePlan, String> {
        let home = home_path();
        let user = home_component(home.as_deref());
        let mut policy = macro_policy();
        let mut directories = MountDirectories::new();
        let mut needs_unguarded = false;
        let default_directory = if let Some((config_path, config)) = read_config(self, home.as_deref())? {
            for mut mount in config.mount {
                mount.host = host_path(&mount.host, &config_path, home.as_deref())?;
                policy = add_mount(policy, mount, &mut directories)?;
            }
            add_native(&mut policy, config.native_library_dirs, config.native_callback, &config_path, home.as_deref())?;
            config.default_directory
        } else {
            needs_unguarded = true;
            // The level decides at each access, so the paths are the same at every level. A confined run reaches
            // nothing that nobody named: neither the home folder nor the rest of the computer.
            let (defaults, directory) =
                built_in(policy, home.as_deref(), user, !self.confined, !self.confined, &mut directories)?;
            policy = defaults;
            Some(directory)
        };

        let mut files = FileSession::new(policy.clone());
        if let Some(workbook) = self.workbook {
            let workbook = resolved_workbook(workbook)?;
            let folder = workbook.parent().expect("a resolved file has a folder").to_owned();
            // The configured library folders come first and the workbook's own folder last (dc-psyfa):
            // a library someone puts beside the workbook does not replace a configured one of that name.
            policy.native_library_dirs.push(folder.clone());
            files = FileSession::new(policy.clone());
            if files.windows_path(&workbook).is_none() {
                let stem = workbook
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Workbook");
                let stem: String = stem
                    .chars()
                    .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                    .collect();
                let mount = Mount {
                    windows: format!(r"C:\Users\{user}\Workbooks\{stem}"),
                    host: folder,
                    mode: if self.unguarded || needs_unguarded && !self.confined {
                        Mode::ReadWrite
                    } else {
                        Mode::Read
                    },
                };
                self.confinable(&mount.host, home.as_deref())?;
                policy = add_mount(policy, mount, &mut directories)?;
                files = FileSession::new(policy.clone());
            }
        }
        if !self.picked.is_empty() {
            let mut picked_dirs = BTreeMap::<PathBuf, Mode>::new();
            for (raw, write) in self.picked {
                let mode = if *write { Mode::ReadWrite } else { Mode::Read };
                let Some(host) = canonical_host_path(raw) else {
                    continue;
                };
                if files.windows_path(&host).is_some() {
                    continue;
                }
                let Some(parent) = host.parent().filter(|dir| dir.is_dir()) else {
                    continue;
                };
                picked_dirs
                    .entry(parent.to_path_buf())
                    .and_modify(|existing| {
                        if matches!(mode, Mode::ReadWrite) {
                            *existing = Mode::ReadWrite;
                        }
                    })
                    .or_insert(mode);
            }
            if !picked_dirs.is_empty() {
                for (index, (host, mode)) in picked_dirs.into_iter().enumerate() {
                    self.confinable(&host, home.as_deref())?;
                    policy = add_mount(
                        policy,
                        Mount {
                            windows: format!(r"C:\Users\{user}\Picked\{}", index + 1),
                            host,
                            mode,
                        },
                        &mut directories,
                    )?;
                }
                files = FileSession::new(policy.clone());
            }
        }
        let full_name = self.workbook.map(|book| {
            let workbook = resolved_workbook(book)?;
            files.windows_path(&workbook)
                .ok_or_else(|| fail(format!("the workbook has no mounted Windows path: {}", book.display())))
        }).transpose()?;
        let starting_directory = default_directory.or_else(|| {
            full_name.as_deref()?
                .rsplit_once('\\')
                .filter(|(folder, _)| folder.contains(':'))
                .map(|(folder, _)| {
                    if folder.ends_with(':') {
                        format!("{folder}\\")
                    } else {
                        folder.to_owned()
                    }
                })
        });
        if self.confined && directories.values().any(|(host, _)| host.parent().is_none()) {
            return Err(fail("a confined run cannot have the whole computer as a mounted folder"));
        }
        Ok(MacroFilePlan { policy, full_name, starting_directory, needs_unguarded, directories })
    }

    /// Whether the folder of a file that a confined run works on may be opened to it whole, although nobody named the
    /// folder itself: not when the person's home folder is in it.
    fn confinable(&self, folder: &Path, home: Option<&Path>) -> Result<(), String> {
        let home = home.map(|home| std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned()));
        if self.confined && home.is_some_and(|home| home.starts_with(folder)) {
            return Err(fail(format!(
                "a confined run would reach everything in {}: put the file in a folder of its own, or name the \
                 folders to mount",
                folder.display()
            )));
        }
        Ok(())
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    /// Native-only: a confined run is one of the program, with folders of this computer.
    #[test]
    fn a_confined_run_never_gets_the_home_folder() {
        let Some(home) = home_path().filter(|home| home.is_dir()) else { return };
        let plan = |book: &Path, confined| {
            MacroFiles { workbook: Some(book), windows_compatibility: true, confined, ..Default::default() }.plan()
        };
        let refused = plan(&home.join("Book.xlsm"), true).err().expect("the workbook's folder is the home folder");
        assert!(refused.contains("a folder of its own"), "{refused}");
        plan(&home.join("Book.xlsm"), false).map(drop).unwrap();

        let own = std::env::temp_dir().join(format!("dna-calc-confined-{}", std::process::id()));
        std::fs::create_dir_all(&own).unwrap();
        let reached = plan(&own.join("Book.xlsm"), true).unwrap().directories;
        std::fs::remove_dir_all(&own).unwrap();
        assert!(!reached.is_empty());
        for (folder, _) in reached.values() {
            assert!(!home.starts_with(folder), "{} holds the home folder", folder.display());
        }
    }
}
