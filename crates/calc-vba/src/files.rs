//! The file facet a workbook session supplies to its VBA project (native mounts or web-wasm
//! virtual/OPFS mounts).

#[cfg(not(target_arch = "wasm32"))]
use calcvba_hal::{HalProfileId, adapters::builder::HostBuilder};
use calcvba_hal::HostServices;
use calcvba_runtime::Variant;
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

/// Give VBA on this thread the local date and time (a 1900-system serial) for Now, Date, Time and Timer, on a
/// platform whose runtime has no clock of its own: the browser, where the fallback is a fixed date.
pub fn set_local_clock(clock: fn() -> f64) {
    LOCAL_CLOCK.set(Some(clock));
}

/// The clock of [`set_local_clock`].
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) struct LocalClock;

impl LocalClock {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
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

/// One mounted file namespace and its per-drive current directories. A clone is the same session.
#[derive(Clone)]
pub struct FileSession {
    host: Arc<dyn HostServices>,
    default_directory: Option<String>,
}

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
        }
    }

    /// Wrap an already-built portable [`HostServices`] (such as [`VirtualFileSystem::host_services`]).
    pub fn from_host(host: Arc<dyn HostServices>) -> Self {
        Self {
            host,
            default_directory: None,
        }
    }

    /// Translate a host-selected path through the session's existing VBA file facet.
    pub fn windows_path(&self, path: &Path) -> Option<String> {
        self.host.fs().windows_path_for_host(path)
    }

    pub fn set_default_directory(&mut self, directory: String) -> Result<(), String> {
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

    pub(crate) fn host(&self) -> Arc<dyn HostServices> {
        self.host.clone()
    }
}
