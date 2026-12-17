use crate::value::WorksheetErrorCode;

fn digit_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some((c as u8 - b'0') as u32),
        'A'..='Z' => Some((c as u8 - b'A') as u32 + 10),
        _ => None,
    }
}

pub fn decimal_kernel(text: &str, radix: f64) -> Result<f64, WorksheetErrorCode> {
    let radix = radix.trunc();
    if !(2.0..=36.0).contains(&radix) {
        return Err(WorksheetErrorCode::Num);
    }
    let radix = radix as u32;
    // Leading spaces and tabs are skipped, in any mix, and no other white space (Excel 16.0.20625,
    // sweep280 numbers/DECIMAL.txt: CHAR(9)&"10" and " "&CHAR(9)&"10" are 16 in radix 16; a line
    // feed, VT, FF, CR, U+00A0, U+2003, U+2009, U+2028, U+3000 or U+0085 before it is #NUM!).
    let normalized = text.trim_start_matches([' ', '\t']).to_ascii_uppercase();
    if normalized.is_empty() {
        return Ok(0.0);
    }

    // After the leading zeros, a trailing H in radix 16 or B in radix 2 that follows something is a suffix, and
    // then in radix 16 one leading X is a prefix (Excel 16.0.20625.20206, lane fxo4 2026-12-12, 617 probes,
    // dc-yn2n1: "X", "0x", "xh" and "0xh" are 0, "0x1Fh" 31, "00x1" 1, "1h" 1, "01b" 1; "h", "0h", "00b",
    // "0xx1", "0b1" and "17o" in radix 8 are #NUM!; other radixes take neither).
    let unpadded = normalized.trim_start_matches('0');
    let suffix = match radix {
        16 => Some('H'),
        2 => Some('B'),
        _ => None,
    };
    let unsuffixed = match suffix {
        Some(suffix) if unpadded.len() > 1 && unpadded.ends_with(suffix) => &unpadded[..unpadded.len() - 1],
        _ => unpadded,
    };
    let body = match unsuffixed.strip_prefix('X') {
        Some(rest) if radix == 16 => rest,
        _ => unsuffixed,
    };
    // Excel 16.0.20625 (dc-j9k.773; 8,000 random strings of 10..40 digits in radix 2..36, 8,000 exact): the value is the
    // sum of digit times radix power, from the last digit, with the power built by repeated multiplication, all in
    // binary64. The power for a next digit is built after the last one too, and a power past the
    // binary64 range is #NUM!, whatever the value (36 Z's: 198 digits answer, 199 do not; Excel
    // 16.0.20625, 2026-12-17, sweep280 text/r5 decimal.txt: in radix 17 a 1 and 249 zeros and 250
    // G's answer, a 1 and 250 zeros is #NUM!, as is a 1 and 236 zeros in radix 20).
    let mut digits = Vec::new();
    for ch in body.chars() {
        let Some(digit) = digit_value(ch) else {
            return Err(WorksheetErrorCode::Num);
        };
        if digit >= radix {
            return Err(WorksheetErrorCode::Num);
        }
        digits.push(digit as f64);
    }
    let radix = radix as f64;
    let mut power = 1.0_f64;
    let mut value = 0.0_f64;
    for digit in digits.iter().rev() {
        if *digit != 0.0 {
            value += digit * power;
        }
        power *= radix;
    }
    if !power.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn decimal_kernel_matches_excel_seed_rows() {
        assert_eq!(decimal_kernel("FF", 16.0), Ok(255.0));
        assert_eq!(decimal_kernel("111", 2.0), Ok(7.0));
        assert_eq!(decimal_kernel("Z", 36.0), Ok(35.0));
        assert_eq!(decimal_kernel("G", 16.0), Err(WorksheetErrorCode::Num));
        assert_eq!(decimal_kernel("10", 1.0), Err(WorksheetErrorCode::Num));
        assert_eq!(decimal_kernel("10", 37.0), Err(WorksheetErrorCode::Num));
        assert_eq!(decimal_kernel("", 16.0), Ok(0.0));
        assert_eq!(decimal_kernel("ff", 16.0), Ok(255.0));
        assert_eq!(decimal_kernel("10.5", 2.0), Err(WorksheetErrorCode::Num));
        assert_eq!(decimal_kernel("  10", 2.0), Ok(2.0));
        assert_eq!(decimal_kernel("10\t", 2.0), Err(WorksheetErrorCode::Num));
        assert_eq!(decimal_kernel("10", 2.9), Ok(2.0));
    }

    /// Excel 16.0.20625 (sweep280 numbers/DECIMAL.txt): leading spaces and tabs are skipped, no
    /// other white space before or after the digits.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn decimal_skips_only_leading_spaces_and_tabs() {
        for text in ["\t10", " \t10", "\t 10", "   10", "\t0x1F"] {
            assert!(decimal_kernel(text, 16.0).is_ok(), "{text:?}");
        }
        for text in [
            "\n10", "\u{b}10", "\u{c}10", "\r10", "\u{a0}10", "\u{2003}10", "\u{2009}10", "\u{2028}10", "\u{3000}10",
            "\u{85}10", "\u{feff}10", "10\t", "10 ", "1 0", "\t0\t1",
        ] {
            assert_eq!(decimal_kernel(text, 16.0), Err(WorksheetErrorCode::Num), "{text:?}");
        }
    }

    /// Excel 16.0.20625.20206 (lane fxo4 2026-12-12, dc-yn2n1): an x or 0x prefix and an h suffix in radix 16, a b
    /// suffix in radix 2, after the leading zeros; neither in another radix.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn decimal_reads_a_hexadecimal_prefix_and_suffix_and_a_binary_suffix() {
        let num = Err(WorksheetErrorCode::Num);
        for (text, radix, want) in [
            ("X", 16.0, Ok(0.0)),
            ("0x", 16.0, Ok(0.0)),
            ("X4", 16.0, Ok(4.0)),
            ("0X1f", 16.0, Ok(31.0)),
            ("X0c", 16.0, Ok(12.0)),
            ("00x1", 16.0, Ok(1.0)),
            ("  0x1", 16.0, Ok(1.0)),
            ("x123456789AB", 16.0, Ok(1250999896491.0)),
            ("1Bh", 16.0, Ok(27.0)),
            ("FFh", 16.0, Ok(255.0)),
            ("0x1Fh", 16.0, Ok(31.0)),
            ("xh", 16.0, Ok(0.0)),
            ("0xh", 16.0, Ok(0.0)),
            ("xH", 16.0, Ok(0.0)),
            (" 1h", 16.0, Ok(1.0)),
            ("h", 16.0, num),
            ("0h", 16.0, num),
            ("00h", 16.0, num),
            ("0xx1", 16.0, num),
            ("0X0x1", 16.0, num),
            ("x 1", 16.0, num),
            ("1h ", 16.0, num),
            ("1Hx", 16.0, num),
            ("x-1", 16.0, num),
            ("1b", 2.0, Ok(1.0)),
            ("101B", 2.0, Ok(5.0)),
            ("01b", 2.0, Ok(1.0)),
            (" 1b", 2.0, Ok(1.0)),
            ("11111111111b", 2.0, Ok(2047.0)),
            ("b", 2.0, num),
            ("00b", 2.0, num),
            ("0B", 2.0, num),
            ("0b1", 2.0, num),
            ("1bB", 2.0, num),
            ("0b101", 2.0, num),
            ("17o", 8.0, num),
            ("12d", 10.0, num),
            ("x1", 15.0, num),
            ("1h", 15.0, num),
            ("1b", 3.0, num),
            ("1b", 12.0, Ok(23.0)),
            ("X", 34.0, Ok(33.0)),
            ("0x1Fh", 36.0, Ok(1541501.0)),
        ] {
            assert_eq!(decimal_kernel(text, radix), want, "{text:?} in radix {radix}");
        }
    }

    /// Excel 16.0.20625 (fuzz dc-j9k.773, sweep record 00011120): the sum of digit times radix power in binary64; the sweep
    /// row (2^52 read in radix 21) answered one ulp low through an exact integer. 36 Z's: 198 digits answer, 199 are #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn decimal_sums_digit_times_power_in_binary64_dc_j9k_773() {
        let got = decimal_kernel("4503599627370496", f64::from_bits(0x4035_ffff_ffff_ffff));
        assert_eq!(got.map(f64::to_bits), Ok(0x442f_4df2_4b44_17a8));
        assert_eq!(decimal_kernel(&"Z".repeat(198), 36.0).map(f64::to_bits), Ok(0x7fe9_05be_4d60_d7c4));
        assert_eq!(decimal_kernel(&"Z".repeat(199), 36.0), Err(WorksheetErrorCode::Num));
        // The 128-bit range is no limit.
        assert_eq!(decimal_kernel(&"Z".repeat(30), 36.0).map(f64::to_bits), Ok(0x49a1_1f24_9dd9_ddb4));
    }
}
