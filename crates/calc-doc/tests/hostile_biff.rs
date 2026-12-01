//! dc-4szcd: the legacy (.xls, BIFF8 in a compound file) and binary (.xlsb) readers on hostile bytes.
//! Fixtures are built by `xls_kit` or are existing small fixtures; every input must end as a typed
//! error or a document, never a panic.

#![allow(non_snake_case)]

mod xls_kit;

use calc_doc::model::value::{IdAllocator, SheetId};
use calc_doc::{MemorySource, OpenPolicy, PackageRead};
use std::sync::Arc;
use xls_kit::*;

const XLSB: &[u8] = include_bytes!("fixtures/vba_udf_names/consumer.xlsb");

fn open_and_load(bytes: Vec<u8>) {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    if let Ok(document) = calc_doc::open(source, &OpenPolicy::default()) {
        let mut ids = IdAllocator::<SheetId>::new();
        let _ = calc_doc::load(&document, &mut ids);
    }
}

fn small_xls() -> Vec<u8> {
    let cells = [number(0, 0, 1.5), number(1, 0, 2.0), label_sst(2, 0, 0), blank(3, 0), bool_err(4, 0, 1, false)].concat();
    let extra = sst(&[("hello", &[]), ("wörld", &[])], None);
    xls(false, &extra, &[Sheet::worksheet("S", cells)])
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_xls_and_xlsb_fixtures_open() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(small_xls()));
    calc_doc::open(source, &OpenPolicy::default()).expect("the built .xls opens");
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(XLSB.to_vec()));
    calc_doc::open(source, &OpenPolicy::default()).expect("the .xlsb opens");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xls_truncated_at_every_byte_and_inverted_at_every_byte_never_panics() {
    let valid = small_xls();
    for length in 0..valid.len() {
        open_and_load(valid[..length].to_vec());
    }
    for at in 0..valid.len() {
        let mut bytes = valid.clone();
        bytes[at] ^= 0xFF;
        open_and_load(bytes);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xlsb_truncated_and_inverted_at_every_fifth_byte_never_panics() {
    // every 5th byte: the whole file is 10 KB of deflated parts, and each case also loads the workbook
    for length in (0..XLSB.len()).step_by(5) {
        open_and_load(XLSB[..length].to_vec());
    }
    for at in (0..XLSB.len()).step_by(5) {
        let mut bytes = XLSB.to_vec();
        bytes[at] ^= 0xFF;
        open_and_load(bytes);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn biff_record_attacks_never_panic() {
    let huge_sst = {
        let mut body = Vec::new();
        body.extend_from_slice(&u32::MAX.to_le_bytes()); // total
        body.extend_from_slice(&u32::MAX.to_le_bytes()); // unique
        body.extend_from_slice(&u16::MAX.to_le_bytes()); // one string of 65 535 characters, no bytes
        body.push(1);
        record(0x00FC, &body)
    };
    let mulrk_overrun = {
        let mut body = u16s(&[0, 0]);
        body.extend_from_slice(&[0; 3]); // columns claimed by the trailing last-column field, none present
        body.extend_from_slice(&u16::MAX.to_le_bytes());
        record(0x00BD, &body)
    };
    let cases: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
        ("huge sst counts", huge_sst, number(0, 0, 1.0)),
        ("cell at the last row and column", Vec::new(), [number(65535, 255, 1.0), number(65535, 65535, 1.0)].concat()),
        ("mulrk overrun", Vec::new(), mulrk_overrun),
        ("label sst index past the table", sst(&[("a", &[])], None), label_sst(0, 0, u32::MAX)),
        ("row with absurd height and flags", Vec::new(), [row(65535, 0xFFFF, 0xFF), number(0, 0, 1.0)].concat()),
        ("colinfo inverted range", Vec::new(), colinfo(255, 0, 0xFFFF, 0xFFFF)),
        ("unknown record with a long body", Vec::new(), record(0x7777, &vec![0xAB; 20_000])),
        ("record whose declared length passes the stream", Vec::new(), {
            let mut r = record(0x0201, &[0; 14]);
            r[2..4].copy_from_slice(&0xFFF0u16.to_le_bytes());
            r
        }),
        ("formula with garbage tokens", Vec::new(), formula(0, 0, num_value(0.0), &[0x25, 0xFF, 0xFF, 0xFF, 0xFF, 0x99, 0x01], &[])),
        ("formula token claiming a long array", Vec::new(), formula(0, 0, num_value(0.0), &[0x20, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], &[0xFF; 16])),
    ];
    for (what, extra, cells) in cases {
        let bytes = xls(false, &extra, &[Sheet::worksheet("S", cells)]);
        let _ = what;
        open_and_load(bytes);
    }
}

/// Compound-file header and FAT attacks on a valid .xls: every header field set to hostile values, the
/// FAT and directory chains made into loops, and every sector's first bytes overwritten in turn.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn compound_file_header_chain_and_directory_attacks_never_panic() {
    let valid = small_xls();
    let hostile32 = [0u32, 1, 2, 0x7FFF_FFFF, 0xFFFF_FFFC, 0xFFFF_FFFD, 0xFFFF_FFFE, 0xFFFF_FFFF];
    // header fields after the 8-byte signature: 0x1E sector shift (u16), 0x20 mini shift (u16),
    // 0x28 directory sectors, 0x2C FAT sectors, 0x30 first directory sector, 0x38 mini cutoff,
    // 0x3C first mini FAT, 0x40 mini FAT sectors, 0x44 first DIFAT, 0x48 DIFAT sectors
    for field in [0x28usize, 0x2C, 0x30, 0x38, 0x3C, 0x40, 0x44, 0x48] {
        for value in hostile32 {
            let mut bytes = valid.clone();
            bytes[field..field + 4].copy_from_slice(&value.to_le_bytes());
            open_and_load(bytes);
        }
    }
    for field in [0x18usize, 0x1A, 0x1C, 0x1E, 0x20] {
        for value in [0u16, 1, 7, 8, 9, 12, 13, 15, 16, 0xFFFF] {
            let mut bytes = valid.clone();
            bytes[field..field + 2].copy_from_slice(&value.to_le_bytes());
            open_and_load(bytes);
        }
    }
    // the first FAT sector's entries and the DIFAT array: every 4-byte entry set to a loop or end marks
    for entry in 0..109 {
        let at = 0x4C + entry * 4;
        for value in [0u32, 1, 0xFFFF_FFFE, 0x7FFF_FFFF] {
            let mut bytes = valid.clone();
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            open_and_load(bytes);
        }
    }
    // each 512-byte sector: its first 8 bytes and its last 8 bytes overwritten by 0xFF and by 0x00
    for sector in 0..valid.len() / 512 {
        for fill in [0xFFu8, 0x00] {
            for range in [0..8, 504..512] {
                let mut bytes = valid.clone();
                for at in range {
                    if let Some(byte) = bytes.get_mut(sector * 512 + at) {
                        *byte = fill;
                    }
                }
                open_and_load(bytes);
            }
        }
    }
}
