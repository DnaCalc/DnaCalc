// Fixture for check (b): every denied import below is found with its line, and the test-only
// module, the string and the doc comment are not.

/// Mentions std::fs in a doc comment, which is not an import.
pub fn doc_only() {}

pub const TEXT: &str = "std::process::Command in a string is not an import";

pub fn read(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}
use std::{io, net};

use std::*;

extern crate std as standard;

pub fn id() -> String {
    format!("{}", std::process::id())
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTickCount() -> u32;
}

pub fn raw() -> usize {
    std::mem::size_of::<std::os::raw::c_int>()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;
}

pub const BYTES: &[u8] = include_bytes!("lib.rs");

// Processor checks (PF.3, dc-cnd41): the calculation code never asks which processor it runs on.
pub fn vendor() -> u32 {
    unsafe { core::arch::x86_64::__cpuid(0).ebx }
}

use core::arch::x86_64::{__cpuid_count, _xgetbv};

pub fn has_fma() -> bool {
    std::arch::is_x86_feature_detected!("fma")
}

#[target_feature(enable = "avx2")]
pub unsafe fn wide() {}

#[cfg_attr(feature = "fast", inline, target_feature(enable = "fma"))]
pub fn maybe_fused() {}

pub fn ask() {
    unsafe { core::arch::asm!("xor eax, eax", "cpuid", out("ebx") _) }
}

// A choice made when building is allowed: cfg(target_feature) and an asm! with no processor query.
#[cfg(target_feature = "sse2")]
pub fn chosen_when_built() {}

#[cfg_attr(target_feature = "fma", inline)]
pub fn inlined_when_built() {}

pub fn fld() {
    unsafe { core::arch::asm!("fld1", "fstp st(0)") }
}

pub const NOTE: &str = "__cpuid and is_x86_feature_detected! in a string are not checks";

#[cfg(test)]
mod hardware {
    fn vendor() -> u32 {
        unsafe { core::arch::x86_64::__cpuid(0).ebx }
    }
    fn fused() -> bool {
        is_x86_feature_detected!("fma")
    }
}
