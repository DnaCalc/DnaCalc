//! `dna_settings` can grow: a library takes the struct of an older and of a newer caller.
use dnacalc_functions::value::{Payload, Table, Value};
use dnacalc_functions::{self as f, BAD_ARGUMENT, OK, REFUSED, Settings};
use std::ptr::{null, null_mut};

/// The struct a caller of a later version gives: today's fields and two that this library does not know.
#[repr(C)]
struct Later {
    size: u32,
    date_1904: u32,
    locale: *const u16,
    now: f64,
    seed: u64,
    processor: u32,
    excel_version: u32,
    new: [u32; 2],
}

fn start(size: usize, new: [u32; 2]) -> i32 {
    let (status, engine) = engine(size, 0, 0, new);
    unsafe { f::dna_engine_free(engine) };
    status
}

fn engine(size: usize, processor: u32, excel_version: u32, new: [u32; 2]) -> (i32, *mut f::Engine) {
    let locale: Vec<u16> = "en-ZA\0".encode_utf16().collect();
    let given = Later {
        size: size as u32,
        date_1904: 0,
        locale: locale.as_ptr(),
        now: 46_000.5,
        seed: 7,
        processor,
        excel_version,
        new,
    };
    let mut engine = null_mut();
    let status = unsafe { f::dna_engine_new((&raw const given).cast::<Settings>(), &mut engine) };
    assert_eq!(status == OK, !engine.is_null());
    (status, engine)
}

#[test]
fn settings_of_another_version_are_taken_when_nothing_unknown_is_asked() {
    let first = std::mem::offset_of!(Later, processor);
    let today = std::mem::offset_of!(Later, new);
    let later = size_of::<Later>();
    assert_eq!(start(first, [0, 0]), OK);
    // The bytes after the caller's struct are not read.
    assert_eq!(start(first, [3, 3]), OK);
    assert_eq!(start(today, [3, 3]), OK);
    assert_eq!(start(later, [0, 0]), OK);
    if size_of::<Settings>() == today {
        assert_eq!(start(later, [3, 0]), REFUSED);
        assert_eq!(start(later, [0, 1]), REFUSED);
    }
    // A size that was never set, or is no size of this struct.
    for size in [0, 4, first - 1, 1 << 20] {
        assert_eq!(start(size, [0, 0]), BAD_ARGUMENT);
    }
}

/// LN of a number whose logarithm Intel's and AMD's processors round differently.
fn logarithm(engine: *mut f::Engine) -> u64 {
    let name: Vec<u16> = "LN\0".encode_utf16().collect();
    let given = Value {
        kind: 1,
        state: 0,
        length: 0,
        payload: Payload {
            number: f64::from_bits(0x420b_e30a_078f_ed72),
        },
    };
    let mut answer: *const Table = null();
    unsafe {
        assert_eq!(
            f::dna_call(engine, name.as_ptr(), &given, 1, &mut answer),
            OK
        );
        let bits = (*(*answer).at.cells).payload.number.to_bits();
        f::dna_free(answer);
        bits
    }
}

#[test]
fn an_engine_calculates_as_the_processor_it_was_given() {
    let today = size_of::<Settings>();
    for (processor, bits) in [(2, 0x4037_6dee_bfb7_f46d), (3, 0x4037_6dee_bfb7_f46e)] {
        let (status, engine) = engine(today, processor, 0, [0, 0]);
        assert_eq!(status, OK);
        assert_eq!(unsafe { f::dna_processor(engine) }, processor);
        assert_eq!(logarithm(engine), bits);
        unsafe { f::dna_engine_free(engine) };
    }
    // The default, of an older caller too, is this processor where the library can use it, otherwise AMD's, and
    // Intel's on a Mac's own processor.
    let model = if cfg!(all(target_os = "macos", target_arch = "aarch64")) { 2 } else { 3 };
    let (this, given) = engine(today, 1, 0, [0, 0]);
    unsafe { f::dna_engine_free(given) };
    assert!(this == OK || this == REFUSED);
    for size in [std::mem::offset_of!(Later, processor), today] {
        let (_, engine) = engine(size, 0, 0, [0, 0]);
        let used = unsafe { f::dna_processor(engine) };
        assert_eq!(used, if this == OK { 1 } else { model });
        unsafe { f::dna_engine_free(engine) };
    }
    // A processor of a later version.
    assert_eq!(engine(today, 4, 0, [0, 0]).0, REFUSED);
    assert_eq!(unsafe { f::dna_processor(null()) }, 0);
}

/// DATE(10000,0,31), which Excel gives as 31 December 9999 up to version 2609 and as #NUM! from 2610 on.
#[test]
fn an_engine_answers_as_the_version_of_excel_it_was_given() {
    let today = size_of::<Settings>();
    let name: Vec<u16> = "DATE\0".encode_utf16().collect();
    let number = |number| Value { kind: 1, state: 0, length: 0, payload: Payload { number } };
    let given = [number(10_000.), number(0.), number(31.)];
    for (asked, used, day) in [(2609, 2609, Some(2_958_465.)), (2610, 2610, None), (0, 2612, None)] {
        let (status, engine) = engine(today, 0, asked, [0, 0]);
        assert_eq!(status, OK);
        let mut answer: *const Table = null();
        unsafe {
            assert_eq!(f::dna_excel_version(engine), used);
            assert_eq!(f::dna_call(engine, name.as_ptr(), given.as_ptr(), 3, &mut answer), OK);
            let cell = &*(*answer).at.cells;
            assert_eq!((cell.kind == 1).then(|| cell.payload.number), day, "{asked}");
            f::dna_free(answer);
            f::dna_engine_free(engine);
        }
    }
    // A version that is not known, and no engine.
    assert_eq!(engine(today, 0, 2600, [0, 0]).0, REFUSED);
    assert_eq!(unsafe { f::dna_excel_version(null()) }, 0);
}
