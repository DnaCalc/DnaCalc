//! The file facet a workbook session supplies to its VBA project (native mounts or web-wasm
//! virtual/OPFS mounts).

#[cfg(not(target_arch = "wasm32"))]
use calcvba_hal::{HalProfileId, adapters::builder::HostBuilder};
use calcvba_hal::{Capability, HostServices, traits::FileSystemHal};
use calcvba_runtime::{VarType, Variant, safe_array::SafeArray};
use std::{cell::Cell, path::Path, sync::Arc};

pub use crate::virtual_fs::{
    MemoryBackingStore, SyncBackingStore, VirtualFileSystem, VirtualFsStatus, VirtualMountInfo,
    VirtualMountWrite,
};
pub use calcvba_hal::model::{HostPolicy, WindowsMountAccess};

/// Build the native services used by workbook facets without a mounted session.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native_local_host() -> Arc<dyn HostServices> {
    HostBuilder::new()
        .profile(calcvba_hal::model::native_host_profile())
        .policy(HostPolicy {
            deterministic_mode: false,
            allow_com_activation: false,
            allow_process_spawn: false,
            ..HostPolicy::default()
        })
        .build()
}

/// The same native local clock that VBA workbook procedures use for Now.
#[cfg(not(target_arch = "wasm32"))]
pub fn native_vba_clock() -> impl Fn() -> Option<f64> {
    let host = native_local_host();
    move || {
        let time = host.time_locale();
        let date = time.date_serial_now_variant().ok()?.as_date_f64()?;
        let within_day = time.time_serial_now_variant().ok()?.as_date_f64()?;
        Some(date + within_day)
    }
}

/// The date that text stands for when VBA converts it (a 1900-system serial), as `CDate` does.
pub fn date_from_text(text: &str) -> Option<f64> {
    crate::runtime::coerce_argument(Variant::from_string(text), &calcvba_oxir::OxTy::Date).ok()?.as_date_f64()
}

thread_local! {
    static LOCAL_CLOCK: Cell<Option<fn() -> f64>> = const { Cell::new(None) };
}

/// Give VBA on this thread the local date and time (a 1900-system serial) for Now, Date, Time, Timer and the
/// year of a date that is written without one: where the runtime has no clock of its own (the browser, where the fallback is a fixed date), and in a program that fixes the time.
pub fn set_local_clock(clock: fn() -> f64) {
    LOCAL_CLOCK.set(Some(clock));
    calcvba_runtime::date::set_date_clock(clock);
}

/// The clock of [`set_local_clock`].
pub(crate) struct LocalClock;

impl LocalClock {
        pub(crate) fn get() -> Option<&'static Self> {
        LOCAL_CLOCK.get().map(|_| &LocalClock)
    }

    fn now() -> f64 {
        LOCAL_CLOCK.get().map_or(0.0, |clock| clock())
    }
}

impl calcvba_hal::traits::TimeLocaleHal for LocalClock {
    fn date_serial_now_variant(&self) -> calcvba_hal::HalResult<Variant> {
        Ok(Variant::from_date_f64(Self::now().floor()))
    }
    fn time_serial_now_variant(&self) -> calcvba_hal::HalResult<Variant> {
        Ok(Variant::from_date_f64(Self::now().rem_euclid(1.0)))
    }
    fn timer_ticks_variant(&self) -> calcvba_hal::HalResult<Variant> {
        Ok(Variant::from_f32((Self::now().rem_euclid(1.0) * 86_400.0) as f32))
    }
}

/// Why a macro may not read or write a file.
pub const FILES_AT_GUARDED: &str = "macros cannot reach files at the macro level Guarded";

/// Whether the macros that run on this thread may read, or write, a file of their host. Where none runs a program asks.
pub fn running_macros_may(write: bool, path: &str) -> Result<(), String> {
    let (capability, op) = if write { (Capability::FsWrite, "write") } else { (Capability::FsRead, "read") };
    calcvba_hal::authorize_host_operation(capability, op, path).map_err(|_| FILES_AT_GUARDED.into())
}

/// Whole files, read and written through the facet that VBA's own file statements use, so its mounts and its
/// policy hold here too.
pub(crate) struct WholeFiles<'a> {
    pub files: &'a dyn FileSystemHal,
    /// The project may not reach these files at its macro level.
    pub refused: bool,
}

/// Whether paths under `policy` have drives and backslashes: a mounted Windows namespace, or Windows compatibility.
pub(crate) fn uses_windows_paths(policy: &HostPolicy) -> bool {
    policy.windows_faithful
        || !policy.windows_drive_roots.is_empty()
        || !policy.windows_drive_mounts.is_empty()
        || !policy.windows_unc_roots.is_empty()
}

impl WholeFiles<'_> {
    /// `path` in full: a relative one starts at the current directory of its drive.
    pub(crate) fn full_path(&self, path: &str) -> String {
        if let Some(current) = self.current_directory("").filter(|current| current.starts_with('/')) {
            return Path::new(&current).join(path).to_string_lossy().into_owned();
        }
        let (drive, rest) = match path.split_once(':') {
            Some((drive, rest)) if drive.len() == 1 => (drive, rest),
            _ => ("", path),
        };
        let rooted = rest.starts_with(['\\', '/']);
        if rooted && (!drive.is_empty() || rest[1..].starts_with(['\\', '/'])) {
            return path.replace('/', "\\");
        }
        let Some(current) = self.current_directory(drive) else { return path.to_owned() };
        let rest = rest.replace('/', "\\");
        if rooted {
            return format!("{}{rest}", current.get(..2).unwrap_or_default());
        }
        format!("{}\\{}", current.trim_end_matches('\\'), rest.trim_start_matches(".\\"))
    }

    fn current_directory(&self, drive: &str) -> Option<String> {
        let directory = self.files.cur_dir_variant(Variant::from_string(drive)).ok()?;
        directory.as_bstr().map(|text| text.as_str().to_owned())
    }

    pub(crate) fn exists(&self, path: &str) -> bool {
        self.may(Capability::FsRead, "exists", path).is_ok() && self.files.file_len_variant(Variant::from_string(path)).is_ok()
    }

    pub(crate) fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let handle = self.open(path, OPEN_BINARY | OPEN_READ)?;
        let bytes = self.read_open(&handle);
        self.files.close_variant(handle).map_err(|error| error.to_string())?;
        bytes
    }

    fn read_open(&self, handle: &Variant) -> Result<Vec<u8>, String> {
        let length = self.files.lof_variant(handle.clone()).map_err(|error| error.to_string())?;
        let length = length.as_i32().or_else(|| length.as_i64().and_then(|length| i32::try_from(length).ok()))
            .ok_or("the length of the file is unknown")? as usize;
        let mut bytes = Vec::with_capacity(length);
        let next = |kind: VarType| {
            self.files.get_record_variant(handle.clone(), Variant::empty(), Variant::from_i32(kind as i32), Variant::from_i32(0))
                .map_err(|error| error.to_string())
        };
        while length - bytes.len() >= 8 {
            let word = next(VarType::LongLong)?.as_i64().ok_or("the file could not be read")?;
            bytes.extend(word.to_le_bytes());
        }
        while bytes.len() < length {
            bytes.push(next(VarType::Byte)?.as_u8().ok_or("the file could not be read")?);
        }
        Ok(bytes)
    }

    /// Writes the file anew.
    pub(crate) fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        let emptied = self.open(path, OPEN_OUTPUT)?;
        self.files.close_variant(emptied).map_err(|error| error.to_string())?;
        let handle = self.open(path, OPEN_BINARY)?;
        let items = bytes.iter().copied().map(Variant::from_u8).collect();
        let written = SafeArray::from_typed_variants(VarType::Byte as u16, items)
            .map_err(|_| "not enough memory".to_owned())
            .and_then(|array| {
                self.files.put_record_variant(handle.clone(), Variant::empty(), Variant::from_safearray(array), Variant::from_i32(0))
                    .map_err(|error| error.to_string())
            });
        let closed = self.files.close_variant(handle).map_err(|error| error.to_string());
        written.and(closed).map(|_| ())
    }

    /// The rights are those of the macro that runs, whose workbook may be another than the project of these files:
    /// a macro saves the workbooks that it makes.
    fn may(&self, capability: Capability, op: &'static str, path: &str) -> Result<(), String> {
        if self.refused {
            return Err(FILES_AT_GUARDED.into());
        }
        calcvba_hal::authorize_host_operation(capability, op, path).map_err(|_| FILES_AT_GUARDED.into())
    }

    fn open(&self, path: &str, mode: i32) -> Result<Variant, String> {
        let (capability, op) = match mode & OPEN_READ {
            0 => (Capability::FsWrite, "write"),
            _ => (Capability::FsRead, "read"),
        };
        self.may(capability, op, path)?;
        let number = self.files.free_file_variant(Variant::from_i32(0)).map_err(|error| error.to_string())?;
        let number = number.as_i32().or_else(|| number.as_i16().map(i32::from)).ok_or("no file number is free")?;
        self.files.open_variant(Variant::from_string(path), Variant::from_i32(number << 16 | mode)).map_err(|error| error.to_string())
    }
}

/// The modes of the file facet's `Open`.
const OPEN_OUTPUT: i32 = 1;
const OPEN_BINARY: i32 = 3;
const OPEN_READ: i32 = 1 << 4;

/// One mounted file namespace and its per-drive current directories. A clone is the same session.
#[derive(Clone)]
pub struct FileSession {
    host: Arc<dyn HostServices>,
    default_directory: Option<String>,
    needs_unguarded: bool,
    host_paths: Option<HostPaths>,
}

/// The computer's own path of a file that macros name by a Windows path.
pub type HostPaths = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

impl FileSession {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(policy: HostPolicy) -> Self {
        let profile = if cfg!(windows) {
            HalProfileId::Windows
        } else if cfg!(target_os = "macos") {
            HalProfileId::MacOs
        } else {
            HalProfileId::Linux
        };
        Self {
            host: HostBuilder::new().profile(profile).policy(policy).build(),
            default_directory: None,
            needs_unguarded: false,
            host_paths: None,
        }
    }

    /// The program around the project keeps a workbook's file under the computer's own path, so macros are shown the
    /// Windows one and a file they name is translated back by `paths`.
    pub fn with_host_paths(mut self, paths: HostPaths) -> Self {
        self.host_paths = Some(paths);
        self
    }

    pub(crate) fn host_paths(&self) -> Option<HostPaths> {
        self.host_paths.clone()
    }

    /// The whole computer's files rather than folders a person named for macros: a Guarded project reaches none.
    pub fn for_unguarded_macros(mut self) -> Self {
        self.needs_unguarded = true;
        self
    }

    pub fn needs_unguarded(&self) -> bool {
        self.needs_unguarded
    }

    /// Wrap an already-built portable [`HostServices`] (such as [`VirtualFileSystem::host_services`]).
    pub fn from_host(host: Arc<dyn HostServices>) -> Self {
        Self {
            host,
            default_directory: None,
            needs_unguarded: false,
            host_paths: None,
        }
    }

    /// Translate a host-selected path through the session's existing VBA file facet.
    pub fn windows_path(&self, path: &Path) -> Option<String> {
        self.host.fs().windows_path_for_host(path)
    }

    /// How macros name the computer's file `path`: by its own path, or by a Windows one where this session has those.
    pub fn name_of(&self, path: &Path) -> Option<String> {
        if !cfg!(windows) && !uses_windows_paths(self.host.policy()) {
            return Some(path.to_string_lossy().into_owned());
        }
        self.windows_path(path)
    }

    pub fn set_default_directory(&mut self, directory: String) -> Result<(), String> {
        if !cfg!(windows) && !uses_windows_paths(self.host.policy()) {
            // The current directory is the process's own here; the person chose it.
            self.default_directory = Some(directory);
            return Ok(());
        }
        let facet = self.host.fs();
        if let Some((drive, _)) = directory.split_once(':') {
            facet
                .ch_drive_variant(Variant::from_string(drive))
                .map_err(|e| e.to_string())?;
        }
        facet
            .ch_dir_variant(Variant::from_string(directory.as_str()))
            .map_err(|e| e.to_string())?;
        self.default_directory = Some(directory);
        Ok(())
    }

    pub fn current_directory(&self) -> Option<String> {
        let answer = self
            .host
            .fs()
            .cur_dir_variant(Variant::from_string(""))
            .ok()?;
        answer.as_bstr().map(|path| path.as_str().to_owned())
    }

    pub fn default_directory(&self) -> Option<String> {
        self.default_directory.clone()
    }

    /// The bytes of the file `path`, which may start at the current directory.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        WholeFiles { files: self.host.fs(), refused: false }.read(path)
    }

    /// Writes the file `path` anew.
    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        WholeFiles { files: self.host.fs(), refused: false }.write(path, bytes)
    }

    pub(crate) fn host(&self) -> Arc<dyn HostServices> {
        self.host.clone()
    }
}
