//! What a JavaScript program needs besides the C functions, and what it gives: WebAssembly has no clock of its own, no
//! way to unwind from a fault, and no memory that JavaScript can ask for.

use std::alloc::{Layout, alloc, dealloc};

#[link(wasm_import_module = "dnacalc")]
unsafe extern "C" {
    /// The local date and time as an Excel serial number.
    pub fn dna_clock() -> f64;
    /// The words of a fault, after which the library cannot be used any more.
    fn dna_fault(text: *const u8, length: usize);
}

pub(crate) fn tell_of_faults() {
    std::panic::set_hook(Box::new(|fault| {
        let words = fault.to_string();
        unsafe { dna_fault(words.as_ptr(), words.len()) };
    }));
}

fn layout(size: usize) -> Layout {
    Layout::from_size_align(size.max(1), 8).expect("the size of a call's values")
}

#[unsafe(no_mangle)]
pub extern "C" fn dna_memory(size: usize) -> *mut u8 {
    unsafe { alloc(layout(size)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dna_memory_free(at: *mut u8, size: usize) {
    unsafe { dealloc(at, layout(size)) };
}
