//! The operating-system layer under the one C API dispatcher: loading an add-in module,
//! resolving its exports, and the thread and process facts a callback reports. Windows loads a
//! PE `.xll`; Unix `dlopen`s an ELF/Mach-O add-in built from the same C source against the
//! portable xlcall header. Everything above this module is shared.
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(unix)]
pub(crate) use unix::*;
#[cfg(windows)]
pub use windows::end_process;
#[cfg(windows)]
pub(crate) use windows::*;
