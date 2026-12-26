//! `DnaCalc.Application` for COM clients (dc-nqe35): VBA, VBScript, PowerShell, .NET, Python. The class is DNA
//! Calc's own and is never Excel's. Its object model is the one `dna_member` reaches, of an application that starts
//! with no workbook. `regsvr32 dnacalc.dll` registers it for the current user.
use crate::VBA_STEPS;
use calc_com_host::{NoWorksheetAddins, Projection, in_process};
use calc_fml::FormatProfile;
use calc_host::automation::{
    Actor, AutomationHost, CallerContext, FileOrigin, Grant, HostRuntime, ProgramAutomation, ProgramFiles,
};
use calc_host::{HostOptions, HostSession};
use calc_host_vba::{ApplicationOptions, ProjectGrant};
use calc_macro_security::MacroSecurity;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, EventSource, ObjectRef};
use dnacalc_formulas::functions::system_clock;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use windows::core::{GUID, HRESULT};

/// What the object model asks of the program around it, which here is the client's own.
struct Client {
    events: Cell<bool>,
    user_control: Cell<bool>,
}

impl ApplicationHost for Client {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, name: &str, _: &[AutoValue]) -> Result<AutoValue, AutoError> {
        Err(AutoError::excel(1004, format!("Cannot run the macro '{name}'.")))
    }
    fn events_enabled(&self) -> bool {
        self.events.get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.events.set(enabled);
    }
    fn visible(&self) -> Result<bool, AutoError> {
        Ok(false)
    }
    fn set_visible(&self, visible: bool) -> Result<(), AutoError> {
        if visible {
            return Err(AutoError::excel(
                1004,
                "Application.Visible cannot be True here: dnacalc.dll has no window. The DNA Calc program has one.",
            ));
        }
        Ok(())
    }
    fn user_control(&self) -> Result<bool, AutoError> {
        Ok(self.user_control.get())
    }
    fn set_user_control(&self, user: bool) -> Result<(), AutoError> {
        self.user_control.set(user);
        Ok(())
    }
    fn path(&self) -> Result<String, AutoError> {
        let library = in_process::library_path().map_err(|why| AutoError::excel(1004, why))?;
        Ok(library.parent().unwrap_or(&library).display().to_string())
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        write(path, bytes).map_err(|why| AutoError::excel(1004, why))
    }
}

impl AutomationHost for Client {
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
    ) -> Option<Result<AutoValue, AutoError>> {
        None
    }
    fn with_session(
        &self,
        _: &mut dyn FnMut(&HostSession) -> Result<AutoValue, AutoError>,
    ) -> Result<AutoValue, AutoError> {
        Err(AutoError::Disconnected)
    }
    fn local_time(&self) -> Option<f64> {
        Some(system_clock())
    }
}

fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|why| format!("{path}: {why}"))
}

struct Files;

impl ProgramFiles for Files {
    fn full_path(&self, path: &str) -> String {
        std::path::absolute(path).map_or_else(|_| path.to_owned(), |full| full.display().to_string())
    }
    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }
}

/// Hands the workbooks' events to the client's sinks. The workbooks do not keep the application alive.
#[derive(Default)]
struct Sinks(RefCell<Weak<Projection>>);

impl EventSource for Sinks {
    fn raise(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue]) -> Result<(), AutoError> {
        let to = self.0.borrow().upgrade();
        to.map_or(Ok(()), |to| to.raise(source, interface, event, args))
    }
    fn raise_with_cancel(
        &self,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
        cancel: &mut bool,
    ) -> Result<(), AutoError> {
        let to = self.0.borrow().upgrade();
        to.map_or(Ok(()), |to| to.raise_with_cancel(source, interface, event, args, cancel))
    }
}

/// The regional settings of the person who is signed in, as Excel uses them.
fn region() -> FormatProfile {
    let mut name = [0u16; 85];
    let length = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut name) };
    let name = String::from_utf16_lossy(&name[..(length.max(1) - 1) as usize]);
    FormatProfile::for_culture(&name)
        .or_else(|| FormatProfile::for_culture("en-US"))
        .expect("en-US is known")
}

fn application() -> Result<Rc<Projection>, String> {
    let runtime = HostRuntime::new();
    runtime.set_regional_options(&HostOptions { locale: Some(region()), ..HostOptions::default() });
    // An opened file's macros run, as in an Excel that a program started, without files, programs or other
    // libraries: a script opens files it did not write. The macros of a file from the internet or the network do not.
    let policy = MacroSecurity::Guarded.vba_policy().expect("Guarded runs macros");
    calc_host_vba::install_application_in(
        &runtime,
        ApplicationOptions {
            max_steps: VBA_STEPS,
            backend: None,
            loader: Some(Rc::new(|path: &str| std::fs::read(path).map_err(|why| why.to_string()))),
            saver: Some(Rc::new(write)),
            grant: Some(ProjectGrant::trust_all("dnacalc.dll", policy)
                .for_unblocked_files(|path| calc_platform_desktop::origin::file_origin(std::path::Path::new(path)))),
            context: Default::default(),
        },
    );
    let sinks = Rc::new(Sinks::default());
    let client = Rc::new(Client { events: Cell::new(true), user_control: Cell::new(false) });
    let context = CallerContext::new(Actor::Face, Grant::new(MacroSecurity::Unguarded, FileOrigin::Local));
    let model = ProgramAutomation::new(&runtime, client, Box::new(Files), context, sinks.clone());
    let projection = Rc::new(Projection::new(0, Rc::new(NoWorksheetAddins))?);
    projection.set_registered_com_addins(false)?;
    projection.bind_model(Rc::new(model))?;
    *sinks.0.borrow_mut() = Rc::downgrade(&projection);
    Ok(projection)
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    unsafe { in_process::get_class_object(clsid, iid, out, application) }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    in_process::can_unload()
}

#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    in_process::status(in_process::register())
}

#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    in_process::status(in_process::unregister())
}
