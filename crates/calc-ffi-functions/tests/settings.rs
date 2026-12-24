//! `dna_settings` can grow: a library takes the struct of an older and of a newer caller.
use dnacalc_functions::{self as f, BAD_ARGUMENT, OK, REFUSED, Settings};
use std::ptr::null_mut;

/// The struct a caller of a later version gives: today's fields and two that this library does not know.
#[repr(C)]
struct Later {
    size: u32,
    date_1904: u32,
    locale: *const u16,
    now: f64,
    seed: u64,
    new: [u32; 2],
}

fn start(size: usize, new: [u32; 2]) -> i32 {
    let locale: Vec<u16> = "en-ZA\0".encode_utf16().collect();
    let given = Later {
        size: size as u32,
        date_1904: 0,
        locale: locale.as_ptr(),
        now: 46_000.5,
        seed: 7,
        new,
    };
    let mut engine = null_mut();
    let status = unsafe { f::dna_engine_new((&raw const given).cast::<Settings>(), &mut engine) };
    assert_eq!(status == OK, !engine.is_null());
    unsafe { f::dna_engine_free(engine) };
    status
}

#[test]
fn settings_of_another_version_are_taken_when_nothing_unknown_is_asked() {
    let first = std::mem::offset_of!(Later, new);
    let later = size_of::<Later>();
    assert_eq!(start(first, [0, 0]), OK);
    // The bytes after the caller's struct are not read.
    assert_eq!(start(first, [3, 3]), OK);
    assert_eq!(start(later, [0, 0]), OK);
    if size_of::<Settings>() == first {
        assert_eq!(start(later, [3, 0]), REFUSED);
        assert_eq!(start(later, [0, 1]), REFUSED);
    }
    // A size that was never set, or is no size of this struct.
    for size in [0, 4, first - 1, 1 << 20] {
        assert_eq!(start(size, [0, 0]), BAD_ARGUMENT);
    }
}
