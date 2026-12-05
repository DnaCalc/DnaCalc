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
    let normalized = text.trim_start().to_ascii_uppercase();
    if normalized.is_empty() {
        return Ok(0.0);
    }

    // Excel 16.0.20625 (dc-j9k.773; 8,000 random strings of 10..40 digits in radix 2..36, 8,000 exact): the value is the
    // sum of digit times radix power, from the last digit, with the power built by repeated multiplication, all in
    // binary64. A value past the binary64 range is #NUM! (36 Z's: 198 digits answer, 199 do not).
    let mut digits = Vec::new();
    for ch in normalized.chars() {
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
    if !value.is_finite() {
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
