//! Profiles: member implementations. `values_only` holds the application members that need no
//! workbook; DNA OneCalc uses it alone and DNA Calc's workbook profile (`calc_host::automation`)
//! falls back to it.

use crate::model::AutoError;
use crate::value::AutoValue;

pub mod values_only;
pub mod worksheet_function;

/// What the application (the desktop shell and its add-in host) supplies to the values-only
/// members. Implemented by `calc-com-host`/`calc-addin-host` over the window and `XllHost`.
pub trait ApplicationHost {
    /// The main window handle (Application.Hwnd).
    fn hwnd(&self) -> isize;
    /// The handle of the program itself (Application.Hinstance), which only Windows gives.
    fn hinstance(&self) -> isize {
        0
    }
    /// Application.Run of a registered command or function, arguments in order.
    fn run(&self, name: &str, args: &[AutoValue]) -> Result<AutoValue, AutoError>;
    /// The application's one EnableEvents switch (the session's in DNA Calc).
    fn events_enabled(&self) -> bool;
    /// Set the application's shared EnableEvents switch.
    fn set_events_enabled(&self, enabled: bool);
    /// Application.Quit: ends the application. The default refuses, naming the bead that owns a
    /// host without one (dc-4ov5z).
    fn quit(&self) -> Result<(), AutoError> {
        Err(AutoError::not_modelled("_Application.Quit", "dc-4ov5z"))
    }
    /// Workbook.Close of the workbook whose macro runs: it closes after the macro. `ask` is whether the person is asked
    /// about its changes. The default refuses, naming the bead that owns a host without this (dc-oxh8w.75).
    fn close_after_macro(&self, workbook: u64, ask: bool) -> Result<(), AutoError> {
        let _ = (workbook, ask);
        Err(AutoError::not_modelled("Workbook.Close of the workbook whose macro is running", "dc-oxh8w.75"))
    }
    /// Application.Visible: whether the application's window shows. The default refuses, naming
    /// the bead that owns a host without one (dc-4ov5z).
    fn visible(&self) -> Result<bool, AutoError> {
        Err(AutoError::not_modelled("_Application.Visible", "dc-4ov5z"))
    }
    /// Shows or hides the application's window (Application.Visible).
    fn set_visible(&self, visible: bool) -> Result<(), AutoError> {
        let _ = visible;
        Err(AutoError::not_modelled("_Application.Visible", "dc-4ov5z"))
    }
    /// Application.UserControl: True when the person started the application or it was made
    /// visible; False when a COM client started it hidden, and then the application ends when the
    /// last client lets go of it.
    fn user_control(&self) -> Result<bool, AutoError> {
        Err(AutoError::not_modelled("_Application.UserControl", "dc-4ov5z"))
    }
    /// Sets Application.UserControl.
    fn set_user_control(&self, user: bool) -> Result<(), AutoError> {
        let _ = user;
        Err(AutoError::not_modelled("_Application.UserControl", "dc-4ov5z"))
    }
    /// Record a projected refusal on an admitted worksheet invocation, when this host has one.
    /// The COM projection calls ObjectModel::record_refusal once; the values-only profile
    /// forwards it here so the native host can preserve a swallowed COM exception.
    fn record_refusal(&self, _error: &AutoError) {}
    /// Directory containing the application executable. Supplied by the native shell.
    fn path(&self) -> Result<String, AutoError> {
        Err(AutoError::not_modelled("_Application.Path", "dc-oxh8w"))
    }
    /// The one worksheet of the values-only Book1 shell, when the host names it (the command-line
    /// workbook harness does; OneCalc names none). `None`: ActiveSheet is a typed refusal.
    fn shell_sheet(&self) -> Option<String> {
        None
    }
    /// Write `bytes` to the file `path` (Chart.Export). The native shells write the file; a host with
    /// no file system refuses, naming the bead that owns it.
    fn write_file(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        let _ = (path, bytes);
        Err(AutoError::not_modelled("writing a file from a macro", "dc-oxh8w"))
    }
}

impl<T: ApplicationHost + ?Sized> ApplicationHost for std::rc::Rc<T> {
    fn hwnd(&self) -> isize {
        (**self).hwnd()
    }
    fn run(&self, name: &str, args: &[AutoValue]) -> Result<AutoValue, AutoError> {
        (**self).run(name, args)
    }
    fn events_enabled(&self) -> bool {
        (**self).events_enabled()
    }
    fn quit(&self) -> Result<(), AutoError> {
        (**self).quit()
    }
    fn close_after_macro(&self, workbook: u64, ask: bool) -> Result<(), AutoError> {
        (**self).close_after_macro(workbook, ask)
    }
    fn visible(&self) -> Result<bool, AutoError> {
        (**self).visible()
    }
    fn set_visible(&self, visible: bool) -> Result<(), AutoError> {
        (**self).set_visible(visible)
    }
    fn user_control(&self) -> Result<bool, AutoError> {
        (**self).user_control()
    }
    fn set_user_control(&self, user: bool) -> Result<(), AutoError> {
        (**self).set_user_control(user)
    }
    fn set_events_enabled(&self, enabled: bool) {
        (**self).set_events_enabled(enabled);
    }
    fn record_refusal(&self, error: &AutoError) {
        (**self).record_refusal(error);
    }
    fn path(&self) -> Result<String, AutoError> {
        (**self).path()
    }
    fn shell_sheet(&self) -> Option<String> {
        (**self).shell_sheet()
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        (**self).write_file(path, bytes)
    }
}
