//! Add-ins written against the Excel C API, recompiled to WebAssembly and run in a page.
//!
//! The add-in is one self-contained `.wasm` file: its source, `xlcall.c` and a C library. It runs in a Worker
//! of its own, where [`GUEST`] owns its memory and turns XLOPER12 operands into bytes and back. This crate is
//! the host's side of the same conversation: it answers the add-in's `Excel12` calls and offers the functions
//! it registers. How a request reaches the Worker is the application's business ([`AddinLink`]).
//!
//! The C API's meaning is `calc-xll-values`, shared with the native host. What a page cannot do yet is
//! refused by name: events, `xlfCall`, Excel's own commands and RTD. The result of an asynchronous function comes
//! when the add-in calls `xlAsyncReturn`, also while the host does something else ([`PageXll::take_settled`]).

mod callbacks;
mod function;
mod host;
mod wire;

pub use calc_xll_values::MacroWorkbook;
pub use host::PageXll;

/// The script the add-in's Worker evaluates: `(bytes, ask, settle) => ({ request })`.
pub const GUEST: &str = match core::str::from_utf8(include_bytes!("guest.js")) {
    Ok(text) => text,
    Err(_) => panic!("guest.js is not UTF-8"),
};

/// What [`GUEST`] takes in place of a `.wasm` file for a .NET add-in that ships its runtime: the files of its
/// package, `addin.dna` and `_framework/...`.
pub fn dotnet_package(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = wire::Out::default();
    out.u32(files.len() as u32);
    for (name, content) in files {
        out.name(name);
        out.u32(content.len() as u32);
        out.0.extend_from_slice(content);
    }
    out.0
}

/// Answers one `Excel12` call: its bytes in, the reply's bytes out.
pub type Serve<'a> = &'a mut dyn FnMut(&[u8]) -> Vec<u8>;

/// A running add-in. While it works on a request it can ask the host, through `serve`, and while the host
/// answers it can send the add-in another request.
pub trait AddinLink {
    /// `Err` says why there is no answer: the add-in failed, or it ran too long and was stopped.
    fn request(&self, request: &[u8], serve: Serve<'_>) -> Result<Vec<u8>, String>;
    /// What the add-in has given to `settle` since the last time: the call's number and its value's bytes.
    fn take_settled(&self) -> Vec<(u64, Result<Vec<u8>, String>)> {
        Vec::new()
    }
    /// Whether the add-in has ended, so that it settles nothing any more.
    fn ended(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
