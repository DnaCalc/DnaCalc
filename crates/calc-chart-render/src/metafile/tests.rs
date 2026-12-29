//! Small metafiles made here, whole and damaged.

use super::{Limits, convert};

fn words(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn shorts(numbers: &[i16]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// An EMF of 100 by 50 pixels, at 10 pixels to the millimetre, with these records.
fn emf(records: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut file = words(&[1, 108, 0, 0, 99, 49, 0, 0, 1000, 500, 0x464D_4520, 0x10000, 0, 0, 0, 0, 0, 0, 1000, 500, 100, 50, 0, 0, 0, 100_000, 50_000]);
    assert_eq!(file.len(), 108);
    for (kind, data) in records.iter().chain([&(14, words(&[0, 0, 20]))]) {
        file.extend(kind.to_le_bytes());
        file.extend((data.len() as u32 + 8).to_le_bytes());
        file.extend(data);
    }
    let size = file.len() as u32;
    file[48..52].copy_from_slice(&size.to_le_bytes());
    file
}

fn emf_font(index: i32, height: i32, face: &str) -> (u32, Vec<u8>) {
    let mut data = words(&[index, height, 0, 0, 0, 400, 0, 0]);
    let mut name: Vec<u8> = face.encode_utf16().flat_map(u16::to_le_bytes).collect();
    name.resize(64, 0);
    data.extend(name);
    (82, data)
}

fn emf_text(x: i32, y: i32, options: i32, text: &str, advances: &[i32]) -> (u32, Vec<u8>) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let widths = 76 + (units.len() * 2).next_multiple_of(4) as i32;
    let mut data = words(&[0, 0, 0, 0, 1, 0, 0, x, y, units.len() as i32, 76, options, 0, 0, 40, 20, widths]);
    data.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    data.resize(widths as usize - 8, 0);
    data.extend(words(advances));
    (84, data)
}

/// A bitmap of 2 by 2 pixels of 24 bits, bottom row first.
fn bitmap() -> (Vec<u8>, Vec<u8>) {
    let mut header = words(&[40, 2, 2]);
    header.extend(shorts(&[1, 24]));
    header.extend(words(&[0, 16, 0, 0, 0, 0]));
    (header, vec![0, 0, 255, 0, 255, 0, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0])
}

fn emf_picture(operation: i32) -> (u32, Vec<u8>) {
    let (header, bits) = bitmap();
    let mut data = words(&[0, 0, 0, 0, 10, 10, 0, 0, 2, 2, 80, 40, 120, 16, 0, operation, 20, 20]);
    data.extend(header);
    data.extend(bits);
    (81, data)
}

/// The records of a WMF, each its function and what follows it.
fn wmf(records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut file = shorts(&[1, 9, 0x300, 0, 0, 8, 0, 0, 0]);
    for (kind, data) in records.iter().chain([&(0, Vec::new())]) {
        file.extend((data.len() as u32 / 2 + 3).to_le_bytes());
        file.extend(kind.to_le_bytes());
        file.extend(data);
    }
    file
}

fn wmf_font(height: i16, charset: u8, face: &str) -> (u16, Vec<u8>) {
    let mut data = shorts(&[height, 0, 0, 0, 400]);
    data.extend([0, 0, 0, charset, 0, 0, 0, 0]);
    data.extend(face.bytes());
    data.push(0);
    if data.len() % 2 == 1 {
        data.push(0);
    }
    (0x02FB, data)
}

fn wmf_text(x: i16, y: i16, text: &[u8]) -> (u16, Vec<u8>) {
    let mut data = shorts(&[text.len() as i16]);
    data.extend(text);
    if text.len() % 2 == 1 {
        data.push(0);
    }
    data.extend(shorts(&[y, x]));
    (0x0521, data)
}

/// A half with brackets, as MathType draws it.
fn equation_wmf() -> Vec<u8> {
    wmf(&[
        (0x020B, shorts(&[0, 0])),
        (0x020C, shorts(&[1216, 2000])),
        (0x0102, shorts(&[1])),
        (0x012E, shorts(&[24])),
        (0x02FA, { let mut pen = shorts(&[0, 16, 0]); pen.extend([0; 4]); pen }),
        (0x012D, shorts(&[0])),
        (0x0214, shorts(&[600, 400])),
        (0x0213, shorts(&[600, 800])),
        wmf_font(-384, 2, "Symbol"),
        (0x012D, shorts(&[1])),
        wmf_text(100, 700, b"a"),
        wmf_text(1000, 700, &[0xE6]),
        wmf_font(-384, 0, "Times New Roman"),
        (0x012D, shorts(&[2])),
        (0x01F0, shorts(&[1])),
        wmf_text(500, 500, b"1 <"),
    ])
}

fn everything_emf() -> Vec<u8> {
    let region = words(&[32, 1, 2, 32, 0, 0, 50, 50, 0, 0, 50, 25, 0, 25, 25, 50]);
    let clip = { let mut data = words(&[region.len() as i32, 5]); data.extend(&region); data };
    emf(&[
        (17, words(&[8])), (9, words(&[100, 50])), (10, words(&[0, 0])), (11, words(&[100, 50])), (12, words(&[0, 0])),
        (38, words(&[1, 0, 2, 0, 0xFF])), (37, words(&[1])),
        (39, words(&[2, 0, 0x00FF_0000, 0])), (37, words(&[2])),
        (33, Vec::new()), (75, clip), (43, words(&[5, 5, 40, 40])), (34, words(&[-1])),
        (27, words(&[0, 0])), (54, words(&[10, 10])),
        (86, { let mut data = words(&[0, 0, 0, 0, 3]); data.extend(shorts(&[0, 0, 10, 0, 5, 9])); data }),
        (3, words(&[0, 0, 0, 0, 3, 0, 0, 10, 0, 5, 9])),
        (8, words(&[0, 0, 0, 0, 2, 6, 3, 3, 0, 0, 10, 0, 5, 9, 1, 1, 4, 1, 2, 4])),
        (42, words(&[50, 10, 70, 30])), (44, words(&[50, 10, 70, 30, 4, 4])), (47, words(&[50, 10, 70, 30, 70, 20, 60, 10])),
        (59, Vec::new()), (27, words(&[1, 1])), (54, words(&[9, 1])), (54, words(&[9, 9])), (61, Vec::new()), (60, Vec::new()), (63, words(&[0, 0, 0, 0])),
        emf_font(3, -12, "Arial"), (37, words(&[3])), emf_text(3, 4, 4, "ab c", &[7, 7, 3, 7]), emf_text(3, 20, 0x80, "محا ", &[7, 7, 7, 3]),
        emf_picture(0x00CC_0020), emf_picture(0x0088_00C6),
        (36, { let mut data: Vec<u8> = [1f32, 0., 0., 1., 5., 5.].iter().flat_map(|n| n.to_le_bytes()).collect(); data.extend(words(&[2])); data }),
        (76, words(&[0, 0, 0, 0, 1, 1, 5, 5, 0x00F0_0021, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
    ])
}

/// Whether the reader that draws print and PDF takes the picture.
fn reads(svg: &str) -> bool {
    let mut plain = svg.split("href=\"data:").map(|part| part.split_once("\"/>").map_or(part, |(_, rest)| rest));
    assert!(plain.all(|part| !part.contains("NaN") && !part.contains("inf")), "{svg}");
    match resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()) {
        Ok(_) => true,
        Err(error) => panic!("{error}: {svg}"),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_11__an_equations_wmf_is_drawn_in_its_own_units() {
    let svg = convert(&equation_wmf()).unwrap();
    assert!(reads(&svg) && svg.contains("viewBox=\"0 0 2000 1216\""), "{svg}");
    // The fraction's line, Symbol's letter, the piece of a bracket as an outline, and text that is escaped.
    assert!(svg.contains("M400 600L800 600") && svg.contains("stroke-width=\"16\""), "{svg}");
    assert!(svg.contains(">α</text>") && svg.contains("x=\"100\" y=\"700\" font-size=\"384\""), "{svg}");
    assert!(svg.contains("<path d=\"M1009.22 812.51"), "{svg}");
    assert!(svg.contains(">1\u{A0}&lt;</text>") && svg.contains("'Times New Roman'"), "{svg}");
    // Its header from Aldus gives the size in inches.
    let mut placeable = vec![0xD7, 0xCD, 0xC6, 0x9A];
    placeable.extend(shorts(&[0, 0, 0, 2000, 1216, 2000, 0, 0, 0]));
    placeable.extend(equation_wmf());
    assert!(convert(&placeable).unwrap().contains("width=\"96\" height=\"58.37\""));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_11__an_emf_is_drawn_with_clips_pictures_and_text() {
    let svg = convert(&everything_emf()).unwrap();
    assert!(reads(&svg) && svg.contains("viewBox=\"0 0 100 50\""), "{svg}");
    for part in ["<clipPath", "fill=\"#0000ff\"", "stroke=\"#ff0000\"", "x=\"3 10 17 20\"", ">ab\u{A0}c</text>", "textLength=\"21\"", "data:image/png;base64,"] {
        assert!(svg.contains(part), "{part}: {svg}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_11__a_picture_with_a_call_that_is_not_drawn_keeps_its_label() {
    let line = [(27, words(&[0, 0])), (54, words(&[10, 10]))];
    assert!(convert(&emf(&line)).is_some());
    let mix = |kind, data| emf(&[line[0].clone(), line[1].clone(), (kind, data)]);
    // A flood fill, glyph numbers, an unknown operation, a gradient, and one behind the end, which nobody sees.
    let mut glyphs = emf_text(0, 0, 0x10, "a", &[5]).1;
    assert!(convert(&mix(53, words(&[0, 0, 0, 0]))).is_none() && convert(&mix(84, std::mem::take(&mut glyphs))).is_none());
    assert!(convert(&mix(81, emf_picture(0x1234_5678).1)).is_none() && convert(&mix(118, words(&[0; 8]))).is_none());
    assert!(convert(&emf(&[line[0].clone(), line[1].clone(), (14, Vec::new()), (53, words(&[0, 0, 0, 0]))])).is_some());
    // A letter that Symbol doesn't have.
    let odd = emf(&[emf_font(3, -12, "Symbol"), (37, words(&[3])), emf_text(3, 4, 0, "\u{7F}", &[7])]);
    assert!(convert(&odd).is_none());
    // Nothing drawn.
    assert!(convert(&emf(&[])).is_none() && convert(&wmf(&[])).is_none() && convert(&[]).is_none());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_11__damaged_metafiles_cost_little_and_never_panic() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    for whole in [everything_emf(), equation_wmf()] {
        // Cut off anywhere.
        for end in 0..whole.len() {
            if let Some(svg) = convert(&whole[..end]) {
                assert!(reads(&svg), "{end}: {svg}");
            }
        }
        // A few numbers changed, often to the ends of their range.
        for _ in 0..1_500 {
            let mut damaged = whole.clone();
            for _ in 0..1 + random() % 3 {
                let at = random() % damaged.len();
                let value = [0, 1, 0x7F, 0x80, 0xFF, random() as u8][random() % 6];
                let count = [1, 2, 4][random() % 3];
                damaged.iter_mut().skip(at).take(count).for_each(|byte| *byte = value);
            }
            if let Some(svg) = convert(&damaged) {
                assert!(svg.len() <= Limits::DRAWING * 2 && reads(&svg), "{svg}");
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_11__a_metafile_over_a_limit_is_not_drawn() {
    // Too many records, too many pixels claimed by a small file, too much drawing, clips and states without end.
    let line = (54, words(&[10, 10]));
    assert!(convert(&emf(&vec![(18, words(&[1])); Limits::RECORDS + 1])).is_none());
    let mut huge = emf_picture(0x00CC_0020);
    huge.1[72 + 4..72 + 12].copy_from_slice(&words(&[60_000, 60_000]));
    assert!(convert(&emf(&[line.clone(), huge])).is_none());
    assert!(convert(&emf(&vec![(33, Vec::new()); Limits::DEPTH + 2])).is_none());
    let text = "x".repeat(1000);
    let long = vec![emf_text(0, 0, 0, &text, &[7; 1000]); 4_000];
    assert!(convert(&emf(&long)).is_none());
    let pens: Vec<_> = (0..Limits::OBJECTS as i32 + 1).map(|i| (38, words(&[i, 0, 1, 0, 0]))).collect();
    assert!(convert(&emf(&pens)).is_none());
}
