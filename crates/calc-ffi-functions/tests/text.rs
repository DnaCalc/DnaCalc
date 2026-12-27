//! The one rule for text at the C boundary: UTF-16 both ways, and an explicit conversion that never guesses or cuts.
use dnacalc_functions::value::{ARRAY, Cells, ERROR, Payload, TEXT, Table, Value};
use dnacalc_functions::{self as f, BAD_ARGUMENT, Engine, OK, REFUSED};
use std::ptr::{null, null_mut};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn value(units: &[u16]) -> Value {
    Value {
        kind: TEXT,
        state: 0,
        length: units.len() as u32,
        payload: Payload {
            text: units.as_ptr(),
        },
    }
}

fn engine() -> *mut Engine {
    let mut engine = null_mut();
    assert_eq!(unsafe { f::dna_engine_new(null(), &mut engine) }, OK);
    engine
}

fn call(engine: *mut Engine, function: &str, given: &[Value]) -> Vec<u16> {
    let mut answer: *const Table = null();
    unsafe {
        let count = given.len() as u32;
        assert_eq!(
            f::dna_call(
                engine,
                wide(function).as_ptr(),
                given.as_ptr(),
                count,
                &mut answer
            ),
            OK
        );
        let cell = &*(*answer).at.cells;
        assert_eq!(cell.kind, TEXT);
        let units = std::slice::from_raw_parts(cell.payload.text, cell.length as usize).to_vec();
        assert_eq!(*cell.payload.text.add(units.len()), 0);
        f::dna_free(answer);
        units
    }
}

#[test]
fn every_text_goes_through_unchanged() {
    let engine = engine();
    // An emoji, a zero inside, and half of a surrogate pair, which Excel holds too.
    let given = [0x41, 0, 0xD83D, 0xDE00, 0xD83D, 0xE9];
    assert_eq!(
        call(engine, "CONCATENATE", &[value(&given), value(&given[..1])]),
        [0x41, 0, 0xD83D, 0xDE00, 0xD83D, 0xE9, 0x41]
    );
    unsafe { f::dna_engine_free(engine) };
}

/// The answers of Excel 16.0.20729 in the engine cases lifted-text-errors and lifted-text-fresh.
#[test]
fn an_element_of_an_array_takes_text_of_255_units() {
    let engine = engine();
    let (long, most, key) = ([0x78; 256], [0x78; 255], [0x6B]);
    let column = |cells: &[Value]| Cells { rows: cells.len() as u32, columns: 1, cells: cells.as_ptr() };
    let array = |cells: &Cells| Value { kind: ARRAY, state: 0, length: 0, payload: Payload { array: cells } };
    // The length of each text of the answer, or the number of its error.
    let ask = |function: &str, given: &[Value]| -> Vec<i64> {
        let mut answer: *const Table = null();
        unsafe {
            let status = f::dna_call(engine, wide(function).as_ptr(), given.as_ptr(), given.len() as u32, &mut answer);
            assert_eq!(status, OK, "{function}");
            let at = &(*answer).at;
            let mut cells = std::slice::from_raw_parts(at.cells, (at.rows * at.columns) as usize);
            if let [one] = cells
                && one.kind == ARRAY
            {
                let held = &*one.payload.array;
                cells = std::slice::from_raw_parts(held.cells, (held.rows * held.columns) as usize);
            }
            let shown = cells.iter().map(|cell| match cell.kind {
                TEXT => i64::from(cell.length),
                ERROR => -cell.payload.integer,
                kind => panic!("{function}: kind {kind}"),
            });
            let shown = shown.collect();
            f::dna_free(answer);
            shown
        }
    };
    let texts = [value(&long), value(&most), value(&key)];
    let texts = column(&texts);
    assert_eq!(ask("IFERROR", &[array(&texts), value(&key)]), [1, 255, 1]);
    assert_eq!(ask("IFNA", &[array(&texts), value(&key)]), [-2015, 255, 1]);
    assert_eq!(ask("IFERROR", &[array(&texts), value(&long)]), [-2015, 255, 1]);
    assert_eq!(ask("IFERROR", &[value(&long), array(&texts)]), [256]);
    let names = [value(&key), value(&most)];
    let names = column(&names);
    assert_eq!(ask("HYPERLINK", &[array(&names), array(&names)]), [1, 1]);
    unsafe { f::dna_engine_free(engine) };
}

#[test]
fn a_name_with_half_a_pair_is_refused_and_says_why() {
    let engine = engine();
    let mut answer: *const Table = null();
    unsafe {
        assert_eq!(
            f::dna_call(engine, [0x53, 0xD83D, 0].as_ptr(), null(), 0, &mut answer),
            BAD_ARGUMENT
        );
        let why = f::dna_last_error(engine);
        let units = std::slice::from_raw_parts(why, f::dna_length(why));
        assert_eq!(
            String::from_utf16(units).unwrap(),
            "a text has half of a surrogate pair"
        );
        // Another thread can do nothing with the engine.
        let at = engine as usize;
        std::thread::spawn(move || {
            let why = f::dna_last_error(at as *const Engine);
            assert_eq!(f::dna_length(why), 34);
            f::dna_engine_free(at as *mut Engine);
        }).join().unwrap();
        f::dna_engine_free(engine);
    }
}

#[test]
fn utf8_is_converted_whole_or_not_at_all() {
    unsafe {
        let (mut length, mut to) = (0, [9u16; 4]);
        let from = c"a\u{e9}\u{1F600}";
        assert_eq!(
            f::dna_from_utf8(from.as_ptr(), null_mut(), 0, &mut length),
            OK
        );
        assert_eq!(length, 4);
        assert_eq!(
            f::dna_from_utf8(from.as_ptr(), to.as_mut_ptr(), 4, &mut length),
            BAD_ARGUMENT
        );
        assert_eq!((length, to[0]), (4, 0));
        let mut to = [9u16; 5];
        assert_eq!(
            f::dna_from_utf8(from.as_ptr(), to.as_mut_ptr(), 5, null_mut()),
            OK
        );
        assert_eq!(to, [0x61, 0xE9, 0xD83D, 0xDE00, 0]);
        assert_eq!(
            f::dna_from_utf8(c"\xE9".as_ptr(), to.as_mut_ptr(), 5, &mut length),
            REFUSED
        );

        let mut back = [9i8 as std::ffi::c_char; 8];
        assert_eq!(
            f::dna_to_utf8(to.as_ptr(), 4, back.as_mut_ptr(), 8, &mut length),
            OK
        );
        assert_eq!((length, std::ffi::CStr::from_ptr(back.as_ptr())), (7, from));
        assert_eq!(
            f::dna_to_utf8(to.as_ptr(), 4, back.as_mut_ptr(), 7, &mut length),
            BAD_ARGUMENT
        );
        assert_eq!(
            f::dna_to_utf8(to.as_ptr(), 3, back.as_mut_ptr(), 8, &mut length),
            REFUSED
        );
    }
}
