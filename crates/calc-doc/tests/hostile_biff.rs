//! dc-4szcd: the legacy (.xls, BIFF8 in a compound file) and binary (.xlsb) readers on hostile bytes.
//! Fixtures are built by `xls_kit` or are existing small fixtures; every input must end as a typed
//! error or a document, never a panic.

#![allow(non_snake_case)]

#[allow(dead_code)]
mod cdoc_m1_1_support;
mod xls_kit;

use calc_doc::model::value::{IdAllocator, SheetId};
use calc_doc::{MemorySource, OpenError, OpenPolicy, PackageRead};
use cdoc_m1_1_support::{RawEntry, build_zip, parse_zip};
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

fn xlsb_record(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if kind < 0x80 {
        out.push(kind as u8);
    } else {
        out.push(((kind & 0x7F) as u8) | 0x80);
        out.push((kind >> 7) as u8);
    }
    let mut size = body.len();
    loop {
        let mut byte = (size & 0x7F) as u8;
        size >>= 7;
        if size > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if size == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
    out
}

fn xlsb_with_part(part_name: &str, content: &[u8]) -> Vec<u8> {
    let parsed = parse_zip(XLSB);
    let entries: Vec<RawEntry> = parsed
        .entries
        .iter()
        .map(|entry| {
            if entry.name == part_name {
                RawEntry::stored(part_name, content)
            } else {
                RawEntry {
                    name: entry.name.as_bytes().to_vec(),
                    flags: entry.flags,
                    method: entry.method,
                    crc32: entry.crc32,
                    compressed_size: entry.compressed_size,
                    size: entry.size,
                    payload: entry.payload(XLSB).to_vec(),
                }
            }
        })
        .collect();
    build_zip(&entries)
}

fn xlsb_sheet_data(row: u32, cell_records: &[u8]) -> Vec<u8> {
    let mut row_hdr = Vec::new();
    row_hdr.extend_from_slice(&row.to_le_bytes());
    row_hdr.extend_from_slice(&0u32.to_le_bytes()); // style
    row_hdr.extend_from_slice(&300u16.to_le_bytes()); // height
    row_hdr.push(0); // thick
    row_hdr.extend_from_slice(&0u16.to_le_bytes()); // flags
    row_hdr.extend_from_slice(&0u32.to_le_bytes()); // span_count
    [
        xlsb_record(129, &[]), // BrtBeginSheet
        xlsb_record(145, &[]), // BrtBeginSheetData
        xlsb_record(0, &row_hdr),
        cell_records.to_vec(),
        xlsb_record(146, &[]), // BrtEndSheetData
        xlsb_record(130, &[]), // BrtEndSheet
    ]
    .concat()
}

fn expect_typed_refusal(bytes: Vec<u8>) {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    let err = calc_doc::open(source, &OpenPolicy::default())
        .err()
        .expect("hostile binary/legacy input must refuse with a typed error");
    assert!(!err.to_string().is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_xls_xor_even_and_odd_passwords_and_hostile_filepass_never_panic() {
    // Build matching BIFF8 XOR FILEPASS records (MS-OFFCRYPTO 2.3.7.2) so even-length passwords
    // ("ab", "pass", "12345678901234") reach `xor_array` end-to-end through `open_with_password`.
    const INITIAL_CODE: [u16; 15] = [
        0xE1F0, 0x1D0F, 0xCC9C, 0x84C0, 0x110C, 0x0E10, 0xF1CE, 0x313E, 0x1872, 0xE139, 0xD40F,
        0x84F9, 0x280C, 0xA96A, 0x4EC3,
    ];
    const XOR_MATRIX: [u16; 105] = [
        0xAEFC, 0x4DD9, 0x9BB2, 0x2745, 0x4E8A, 0x9D14, 0x2A09, 0x7B61, 0xF6C2, 0xFDA5, 0xEB6B,
        0xC6F7, 0x9DCF, 0x2BBF, 0x4563, 0x8AC6, 0x05AD, 0x0B5A, 0x16B4, 0x2D68, 0x5AD0, 0x0375,
        0x06EA, 0x0DD4, 0x1BA8, 0x3750, 0x6EA0, 0xDD40, 0xD849, 0xA0B3, 0x5147, 0xA28E, 0x553D,
        0xAA7A, 0x44D5, 0x6F45, 0xDE8A, 0xAD35, 0x4A4B, 0x9496, 0x390D, 0x721A, 0xEB23, 0xC667,
        0x9CEF, 0x29FF, 0x53FE, 0xA7FC, 0x5FD9, 0x47D3, 0x8FA6, 0x0F6D, 0x1EDA, 0x3DB4, 0x7B68,
        0xF6D0, 0xB861, 0x60E3, 0xC1C6, 0x93AD, 0x377B, 0x6EF6, 0xDDEC, 0x45A0, 0x8B40, 0x06A1,
        0x0D42, 0x1A84, 0x3508, 0x6A10, 0xAA51, 0x4483, 0x8906, 0x022D, 0x045A, 0x08B4, 0x1168,
        0x76B4, 0xED68, 0xCAF1, 0x85C3, 0x1BA7, 0x374E, 0x6E9C, 0x3730, 0x6E60, 0xDCC0, 0xA9A1,
        0x4363, 0x86C6, 0x1DAD, 0x3331, 0x6662, 0xCCC4, 0x89A9, 0x0373, 0x06E6, 0x0DCC, 0x1021,
        0x2042, 0x4084, 0x8108, 0x1231, 0x2462, 0x48C4,
    ];
    let filepass_for = |pw: &[u8]| -> Vec<u8> {
        let mut key = INITIAL_CODE[pw.len() - 1];
        let mut cur = 0x68usize;
        for ch in pw.iter().rev() {
            let mut c = u32::from(*ch);
            for _ in 0..7 {
                if c & 0x40 != 0 {
                    key ^= XOR_MATRIX[cur];
                }
                c *= 2;
                cur = cur.wrapping_sub(1);
            }
        }
        let mut verifier = 0u16;
        let all: Vec<u8> = std::iter::once(pw.len() as u8).chain(pw.iter().copied()).collect();
        for b in all.iter().rev() {
            verifier = ((u16::from(verifier & 0x4000 != 0)) | (verifier.wrapping_mul(2) & 0x7FFF))
                ^ u16::from(*b);
        }
        verifier ^= 0xCE4B;
        let mut body = vec![0, 0];
        body.extend_from_slice(&key.to_le_bytes());
        body.extend_from_slice(&verifier.to_le_bytes());
        record(0x002F, &body)
    };

    for matching_pw in ["a", "ab", "abc", "pass", "123456", "12345678901234", "123456789012345"] {
        let fp = filepass_for(matching_pw.as_bytes());
        let encrypted = xls(false, &fp, &[Sheet::worksheet("S", number(0, 0, 1.0))]);
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(encrypted));
        // Decryption runs `xor_array` on the matching password; unencrypted payload bytes become
        // garbage records and must end in a typed refusal or document, never a panic.
        let _ = calc_doc::open_with_password(source, &OpenPolicy::default(), Some(matching_pw));
    }

    let xor_filepass = record(0x002F, &[0, 0, 0x12, 0x34, 0x56, 0x78]);
    let encrypted = xls(false, &xor_filepass, &[Sheet::worksheet("S", number(0, 0, 1.0))]);
    for pw in [
        None,
        Some(""),
        Some("a"),
        Some("ab"),
        Some("abc"),
        Some("pass"),
        Some("123456"),
        Some("12345678"),
        Some("12345678901234"),
        Some("123456789012345"),
        Some("1234567890123456"),
    ] {
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(encrypted.clone()));
        let err = calc_doc::open_with_password(source, &OpenPolicy::default(), pw)
            .err()
            .expect("wrong or missing password must refuse");
        assert!(matches!(
            err,
            OpenError::PasswordRequired
                | OpenError::WrongPassword
                | OpenError::LegacyWorkbook { .. }
        ));
    }

    // Hostile CryptoAPI FILEPASS (type 1, major 2, minor 2, header_size = u32::MAX) must not overflow.
    let mut crypto_api = vec![1, 0, 2, 0, 2, 0, 0, 0, 0, 0];
    crypto_api.extend_from_slice(&u32::MAX.to_le_bytes());
    crypto_api.extend_from_slice(&[0u8; 32]);
    let hostile_fp = xls(
        false,
        &record(0x002F, &crypto_api),
        &[Sheet::worksheet("S", number(0, 0, 1.0))],
    );
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(hostile_fp));
    assert!(calc_doc::open_with_password(source, &OpenPolicy::default(), Some("pass")).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_xls_and_xlsb_non_finite_ieee_and_rk_numbers_refuse_without_panic() {
    // 1. Legacy .xls non-finite doubles and RK encodings across cells, formulas, margins and AutoFilter.
    let qnan_cached = [0, 0, 0, 0, 0, 0, 0xF8, 0x7F]; // byte[6..8] != 0xFFFF -> treated as IEEE double
    let pos_inf_cached = [0, 0, 0, 0, 0, 0, 0xF0, 0x7F];
    let filter_name = {
        let mut rgce = vec![0x3B];
        rgce.extend_from_slice(&u16s(&[0, 0, 2, 0, 0]));
        [
            supbook_self(1),
            extern_sheet(&[(0, 0, 0)]),
            name_record(0x0021, 1, "\x0D", &rgce),
        ]
        .concat()
    };
    let rk_filter = {
        let mut body = u16s(&[0, 0]);
        body.extend_from_slice(&[2, 4]); // DOPER kind 2 (RK), greaterThan
        body.extend_from_slice(&0x7FF0_0000u32.to_le_bytes());
        body.extend_from_slice(&[0u8; 14]);
        record(0x009E, &body)
    };
    for (globals, sheet_records) in [
        (Vec::new(), number(0, 0, f64::NAN)),
        (Vec::new(), number(0, 0, f64::INFINITY)),
        (Vec::new(), number(0, 0, f64::NEG_INFINITY)),
        (Vec::new(), rk_cell(0, 0, 0x7FF0_0000)),
        (Vec::new(), rk_cell(0, 0, 0x7FF8_0000)),
        (Vec::new(), rk_cell(0, 0, 0xFFF0_0001)),
        (Vec::new(), formula(0, 0, qnan_cached, &ptg::int(1), &[])),
        (Vec::new(), formula(0, 0, pos_inf_cached, &ptg::int(1), &[])),
        (Vec::new(), formula(0, 0, num_value(0.0), &ptg::num(f64::NAN), &[])),
        (Vec::new(), record(0x0026, &f64::NAN.to_le_bytes())), // LEFT_MARGIN
        (
            filter_name.clone(),
            [rules::autofilter_info(1), rules::autofilter_greater_than(0, f64::NAN)].concat(),
        ),
        (filter_name, [rules::autofilter_info(1), rk_filter].concat()),
    ] {
        expect_typed_refusal(xls(false, &globals, &[Sheet::worksheet("S", sheet_records)]));
    }

    // 2. Binary .xlsb non-finite IEEE doubles and RK numbers in cells, formulas, panes and margins.
    let cell_real = |v: f64| {
        let mut b = vec![0u8; 8]; // col 0, style 0
        b.extend_from_slice(&v.to_le_bytes());
        xlsb_record(5, &b) // BrtCellReal
    };
    let cell_rk = |raw: u32| {
        let mut b = vec![0u8; 8];
        b.extend_from_slice(&raw.to_le_bytes());
        xlsb_record(2, &b) // BrtCellRk
    };
    let fmla_num = |cached: f64, lit: f64| {
        let mut b = vec![0u8; 8];
        b.extend_from_slice(&cached.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes()); // flags
        let mut rgce = vec![0x1F]; // PtgNum
        rgce.extend_from_slice(&lit.to_le_bytes());
        b.extend_from_slice(&(rgce.len() as u32).to_le_bytes());
        b.extend_from_slice(&rgce);
        b.extend_from_slice(&0u32.to_le_bytes()); // cb
        xlsb_record(9, &b) // BrtFmlaNum
    };
    for sheet in [
        xlsb_sheet_data(0, &cell_real(f64::NAN)),
        xlsb_sheet_data(0, &cell_real(f64::INFINITY)),
        xlsb_sheet_data(0, &cell_rk(0x7FF0_0000)),
        xlsb_sheet_data(0, &cell_rk(0x7FF8_0000)),
        xlsb_sheet_data(0, &fmla_num(f64::NAN, 1.0)),
        xlsb_sheet_data(0, &fmla_num(1.0, f64::NEG_INFINITY)),
        xlsb_record(476, &[f64::NAN.to_le_bytes(); 6].concat()), // BrtMargins
    ] {
        expect_typed_refusal(xlsb_with_part("xl/worksheets/sheet1.bin", &sheet));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_xlsb_and_biff5_out_of_range_coordinates_never_overflow() {
    // Every u32::MAX row/column coordinate across XLSB sheet, formula and external-link records.
    let rfx_max = [u32::MAX.to_le_bytes(); 4].concat();
    let ws_dim_max = [xlsb_record(129, &[]), xlsb_record(148, &rfx_max), xlsb_record(130, &[])].concat();
    let row_hdr_max = xlsb_sheet_data(u32::MAX, &[]);
    let col_span_max = {
        let mut hdr = Vec::new();
        hdr.extend_from_slice(&0u32.to_le_bytes());
        hdr.extend_from_slice(&0u32.to_le_bytes());
        hdr.extend_from_slice(&300u16.to_le_bytes());
        hdr.push(0);
        hdr.extend_from_slice(&0u16.to_le_bytes());
        hdr.extend_from_slice(&1u32.to_le_bytes()); // 1 span
        hdr.extend_from_slice(&u32::MAX.to_le_bytes());
        hdr.extend_from_slice(&u32::MAX.to_le_bytes());
        [xlsb_record(129, &[]), xlsb_record(145, &[]), xlsb_record(0, &hdr), xlsb_record(146, &[]), xlsb_record(130, &[])].concat()
    };
    let cell_col_max = {
        let mut b = u32::MAX.to_le_bytes().to_vec();
        b.extend_from_slice(&0u32.to_le_bytes());
        xlsb_sheet_data(0, &xlsb_record(1, &b)) // BrtCellBlank
    };
    let col_info_max = {
        let mut b = Vec::new();
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        b.extend_from_slice(&2560u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        [xlsb_record(129, &[]), xlsb_record(60, &b), xlsb_record(130, &[])].concat()
    };
    let ptg_ref_max = {
        let mut b = vec![0u8; 8];
        b.extend_from_slice(&0f64.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        let mut rgce = vec![0x24]; // PtgRef
        rgce.extend_from_slice(&u32::MAX.to_le_bytes());
        rgce.extend_from_slice(&0x3FFFu16.to_le_bytes());
        b.extend_from_slice(&(rgce.len() as u32).to_le_bytes());
        b.extend_from_slice(&rgce);
        b.extend_from_slice(&0u32.to_le_bytes());
        xlsb_sheet_data(0, &xlsb_record(9, &b))
    };
    for sheet in [ws_dim_max, row_hdr_max, col_span_max, cell_col_max, col_info_max, ptg_ref_max] {
        expect_typed_refusal(xlsb_with_part("xl/worksheets/sheet1.bin", &sheet));
    }

    // External link BrtExternRowHdr / BrtExternCellBlank with u32::MAX.
    let ext_link = [
        xlsb_record(357, &[]), // BrtBeginSupBook
        xlsb_record(362, &[0, 0, 0, 0, 0]), // BrtExternTableStart
        xlsb_record(364, &u32::MAX.to_le_bytes()), // BrtExternRowHdr
        xlsb_record(365, &u32::MAX.to_le_bytes()), // BrtExternCellBlank
        xlsb_record(363, &[]), // BrtExternTableEnd
        xlsb_record(358, &[]), // BrtEndSupBook
    ]
    .concat();
    open_and_load(xlsb_with_part("xl/externalLinks/externalLink1.bin", &ext_link));

    // BIFF5 PtgNameX (ixti = 0) and PtgRef3d (index = 0) and PtgArray (rows = 0).
    let mut namex0 = vec![0x39];
    namex0.extend_from_slice(&[0u8; 24]);
    let mut ref3d0 = vec![0x3A];
    ref3d0.extend_from_slice(&[0u8; 17]);
    let mut arr_biff5 = vec![0x20];
    arr_biff5.extend_from_slice(&[0u8; 7]);
    for rgce in [namex0, ref3d0] {
        let bytes = v5::xls(1252, &[], &[v5::Sheet::new("S", v5::formula(0, 0, 0.0, &rgce))]);
        expect_typed_refusal(bytes);
    }
    let mut arr_body = u16s(&[0, 0, 0]);
    arr_body.extend_from_slice(&0f64.to_le_bytes());
    arr_body.extend_from_slice(&u16s(&[0, 0, 0]));
    arr_body.extend_from_slice(&(arr_biff5.len() as u16).to_le_bytes());
    arr_body.extend_from_slice(&arr_biff5);
    arr_body.extend_from_slice(&[1, 0, 0]); // columns=1, rows=0
    expect_typed_refusal(v5::xls(1252, &[], &[v5::Sheet::new("S", record(0x0006, &arr_body))]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_xlsb_ptg_array_huge_dimensions_and_formula_expansion_refuse_fast() {
    let fmla = |rgce: &[u8], rgcb: &[u8]| {
        let mut b = vec![0u8; 8];
        b.extend_from_slice(&0f64.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&(rgce.len() as u32).to_le_bytes());
        b.extend_from_slice(rgce);
        b.extend_from_slice(&(rgcb.len() as u32).to_le_bytes());
        b.extend_from_slice(rgcb);
        xlsb_sheet_data(0, &xlsb_record(9, &b))
    };
    let mut ptg_array = vec![0x20];
    ptg_array.extend_from_slice(&[0u8; 14]);
    // rows = u32::MAX, columns = 0 previously ran 4.29 billion iterations allocating ';'
    let mut rgcb_zero_cols = u32::MAX.to_le_bytes().to_vec();
    rgcb_zero_cols.extend_from_slice(&0u32.to_le_bytes());
    expect_typed_refusal(xlsb_with_part("xl/worksheets/sheet1.bin", &fmla(&ptg_array, &rgcb_zero_cols)));

    // rows = 0, columns = 5 must also refuse
    let mut rgcb_zero_rows = 0u32.to_le_bytes().to_vec();
    rgcb_zero_rows.extend_from_slice(&5u32.to_le_bytes());
    expect_typed_refusal(xlsb_with_part("xl/worksheets/sheet1.bin", &fmla(&ptg_array, &rgcb_zero_rows)));

    // PtgMemArea (0x26) with count = 0x2000_0000 (count * 16 overflows 32-bit usize)
    let mut ptg_mem = vec![0x26, 0, 0, 0, 0, 0, 0, 0x1E, 1, 0];
    expect_typed_refusal(xlsb_with_part(
        "xl/worksheets/sheet1.bin",
        &fmla(&ptg_mem, &0x2000_0000u32.to_le_bytes()),
    ));
    let _ = &mut ptg_mem;

    // Excessive PtgAttrSpace padding (> 262 KiB printed formula text) must refuse cleanly
    let mut huge_spaces = Vec::new();
    for _ in 0..1_500 {
        huge_spaces.extend_from_slice(&[0x19, 0x40, 0x00, 0xFF]); // 255 spaces before next token
    }
    huge_spaces.extend_from_slice(&[0x1E, 1, 0]); // PtgInt 1
    expect_typed_refusal(xlsb_with_part("xl/worksheets/sheet1.bin", &fmla(&huge_spaces, &[])));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_xls_deep_officeart_containers_dib_overflow_and_moniker_cap_never_panic() {
    // 2,000 nested OfficeArt containers in MSODRAWINGGROUP and MSODRAWING must not overflow stack.
    let mut nested = Vec::new();
    for _ in 0..2_000 {
        nested = art::atom(0xF, 0, 0xF003, &nested);
    }
    let deep_group = record(0x00EB, &nested);
    let deep_drawing = record(0x00EC, &nested);
    open_and_load(xls(false, &deep_group, &[Sheet::worksheet("S", deep_drawing)]));

    // 0xF01F DIB blip with huge `used = 0x4000_0000` must not overflow `palette * 4`.
    let mut dib = vec![0u8; 40];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes()); // size
    dib[14..16].copy_from_slice(&8u16.to_le_bytes()); // bits
    dib[32..36].copy_from_slice(&0x4000_0000u32.to_le_bytes()); // used
    let mut blip_body = vec![0x11u8; 17];
    blip_body.extend_from_slice(&dib);
    let blip_atom = art::atom(0, 0x7A8, 0xF01F, &blip_body);
    let mut bse = vec![7u8, 7];
    bse.extend_from_slice(&[0x22u8; 16]);
    bse.extend_from_slice(&[0, 0]);
    bse.extend_from_slice(&(blip_atom.len() as u32).to_le_bytes());
    bse.extend_from_slice(&1u32.to_le_bytes());
    bse.extend_from_slice(&0u32.to_le_bytes());
    bse.extend_from_slice(&[0, 0, 0, 0]);
    bse.extend_from_slice(&blip_atom);
    let store = art::atom(0xF, 1, 0xF001, &art::atom(2, 7, 0xF007, &bse));
    let dib_group = record(0x00EB, &art::atom(0xF, 0, 0xF000, &store));
    open_and_load(xls(false, &dib_group, &[Sheet::worksheet("S", number(0, 0, 1.0))]));

    // File moniker with up = 0xFFFF must refuse rather than allocating ~196 KB per 40-byte record.
    let mut hlink = hlink_file((0, 0), "target.xls", None, "A1");
    // `up` sits at body offset 40 (record header 4 + 8 cell + 16 clsid + 4 stream ver + 4 flags + 16 file clsid = 52)
    hlink[52..54].copy_from_slice(&0xFFFFu16.to_le_bytes());
    expect_typed_refusal(xls(false, &[], &[Sheet::worksheet("S", hlink)]));
}
