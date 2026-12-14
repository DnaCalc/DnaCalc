use crate::value::WorksheetErrorCode;

/// The quotient number/significance as the CEILING and FLOOR family counts multiples from it:
/// rounded to 15 significant digits first, so a quotient within that rounding of an integer is
/// that integer (dc-j9k: 736 of 736 CEILING, FLOOR, .MATH and .PRECISE readings in the catalogue
/// oracle's sheet dcj9k_math; CEILING(1*(1+2^-48),1) is 1 and CEILING(1*(1+2^-47),1) is 2,
/// FLOOR(1*(1-2^-51),1) is 1 and FLOOR(1*(1-2^-50),1) is 0).
pub(crate) fn excel_quotient(number: f64, significance: f64) -> f64 {
    // The x87 quotient stored to binary64, then rounded to 15 significant digits in the registers
    // (dc-htmie; excel_numeric::excel_x87_round_15). A tie rounds away from zero (dc-j9k.683:
    // -7888841800.324318 / 5.829e-6 is exactly -1353280785859645, and Excel answers a multiple of
    // ...650, not ...640).
    let quotient = crate::ported::excel_numeric::excel_x87_div(number, significance);
    if quotient.is_subnormal() {
        return 0.0;
    }
    crate::ported::excel_numeric::excel_x87_round_15(quotient)
}

/// The multiple, the significance times the count, an x87 product stored to binary64 (dc-htmie:
/// past 2^53 the binary64 product is 1 to 31 ulp from Excel's).
fn multiple(significance: f64, count: f64) -> f64 {
    crate::ported::excel_numeric::excel_x87_mul(significance, count)
}

fn normalize_zero(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

pub fn ceiling_kernel(number: f64, significance: f64) -> Result<f64, WorksheetErrorCode> {
    if significance == 0.0 {
        return Ok(0.0);
    }
    if number > 0.0 && significance < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(normalize_zero(
        multiple(significance, excel_quotient(number, significance).ceil()),
    ))
}

pub fn floor_kernel(number: f64, significance: f64) -> Result<f64, WorksheetErrorCode> {
    if significance == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    if number > 0.0 && significance < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(normalize_zero(
        multiple(significance, excel_quotient(number, significance).floor()),
    ))
}

pub fn ceiling_math_kernel(
    number: f64,
    significance: f64,
    mode: f64,
) -> Result<f64, WorksheetErrorCode> {
    let significance = significance.abs();
    // A subnormal significance is a zero divisor to Excel's quotient (dc-hlpbw): the ceilings
    // answer 0 for a zero number before they divide and #DIV/0! otherwise (Excel 16.0.20625,
    // Touchstone 2026-12-12: CEILING.MATH, CEILING.PRECISE and ISO.CEILING of 0 with each of six
    // computed subnormals, either sign, are 0; of 1.5, -8.1, 1e-300 or a subnormal, #DIV/0!).
    if significance.is_subnormal() {
        return if number == 0.0 { Ok(0.0) } else { Err(WorksheetErrorCode::Div0) };
    }
    if significance == 0.0 {
        return Ok(0.0);
    }
    let result = if number >= 0.0 {
        multiple(significance, excel_quotient(number, significance).ceil())
    } else if mode != 0.0 {
        -multiple(significance, excel_quotient(-number, significance).ceil())
    } else {
        -multiple(significance, excel_quotient(-number, significance).floor())
    };
    Ok(normalize_zero(result))
}

pub fn floor_math_kernel(
    number: f64,
    significance: f64,
    mode: f64,
) -> Result<f64, WorksheetErrorCode> {
    let significance = significance.abs();
    // The floors divide first: a subnormal significance is #DIV/0! for every number, 0 included
    // (dc-hlpbw, Excel 16.0.20625, Touchstone 2026-12-12: FLOOR.MATH and FLOOR.PRECISE of 0,
    // 1.5, -8.1, 1e-300 and subnormals with each of six computed subnormals).
    if significance.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    if significance == 0.0 {
        return Ok(0.0);
    }
    let result = if number >= 0.0 {
        multiple(significance, excel_quotient(number, significance).floor())
    } else if mode != 0.0 {
        -multiple(significance, excel_quotient(-number, significance).floor())
    } else {
        -multiple(significance, excel_quotient(-number, significance).ceil())
    };
    Ok(normalize_zero(result))
}

pub fn ceiling_precise_kernel(number: f64, significance: f64) -> Result<f64, WorksheetErrorCode> {
    ceiling_math_kernel(number, significance, 0.0)
}

pub fn iso_ceiling_kernel(number: f64, significance: f64) -> Result<f64, WorksheetErrorCode> {
    ceiling_math_kernel(number, significance, 0.0)
}

pub fn floor_precise_kernel(number: f64, significance: f64) -> Result<f64, WorksheetErrorCode> {
    floor_math_kernel(number, significance, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // dc-htmie (Excel 16.0.20625.20174, the deep visits' confirmed rows): past 2^53 the count is
    // the x87 quotient rounded to 15 digits in the registers, and the multiple an x87 product.
    // The last five are the rows the exact decimal rounding of the quotient missed.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn huge_quotients_count_from_the_x87_rounding() {
        let bits = |r: Result<f64, WorksheetErrorCode>| r.unwrap().to_bits();
        assert_eq!(bits(ceiling_math_kernel(-3.7414441915671115e50, 4503599627370495.5, 3.8478521676166484e112)), 0xca6f_ffff_ffff_fffa);
        assert_eq!(bits(ceiling_math_kernel(9.384396036005875e254, 9007199254740991.0, 0.0)), 0x74e0_0000_0000_000c);
        assert_eq!(bits(ceiling_math_kernel(9007199254740994.0, -0.49999999999999994, 0.0)), 0x4340_0000_0000_0004);
        assert_eq!(bits(floor_math_kernel(1.742245718635205e41, -0.9999999999999999, 0.0)), 0x487f_ffff_ffff_ffe5);
        assert_eq!(bits(floor_math_kernel(-4.189939978107062e152, 9007199254740991.0, 0.0)), 0xdf9f_ffff_ffff_fff7);
        assert_eq!(bits(ceiling_precise_kernel(1.1908525658859223e139, 9007199254740991.0)), 0x5cd0_0000_0000_000a);
        assert_eq!(bits(floor_precise_kernel(-4.8516190384397154e229, 9007199254740991.0)), 0xef9f_ffff_ffff_fff8);
        assert_eq!(bits(floor_math_kernel(41337577.03371522, 1.3474233384740508e-178, 1.0)), 0x4183_b617_4845_0c76);
        assert_eq!(bits(floor_math_kernel(3.899120631995282e37, 9240.79081146863, 0.0)), 0x47bd_556e_e502_f00c);
        assert_eq!(bits(floor_math_kernel(-344044.51442658796, 0.999999999999, 1.0)), 0xc114_ffaf_ffff_e8ea);
        assert_eq!(bits(ceiling_math_kernel(-1.316986950950336e64, -9007199254740991.0, 1.0)), 0xcd40_01d0_a11a_a7d6);
        assert_eq!(bits(ceiling_math_kernel(2.5177402413356142e262, 3.3, 1.0)), 0x7669_960c_eb36_bcfe);
    }

    // dc-hlpbw (Excel 16.0.20625, Touchstone 2026-12-12): a subnormal significance is a zero
    // divisor; the ceilings answer a zero number first.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_subnormal_significance_divides_as_zero() {
        let tiny = f64::from_bits(1);
        let largest = f64::from_bits(0x000f_ffff_ffff_ffff);
        for s in [tiny, -tiny, largest, -largest] {
            assert_eq!(ceiling_math_kernel(0.0, s, 0.0), Ok(0.0));
            assert_eq!(ceiling_math_kernel(1.5, s, 1.0), Err(WorksheetErrorCode::Div0));
            assert_eq!(ceiling_precise_kernel(-8.1, s), Err(WorksheetErrorCode::Div0));
            assert_eq!(iso_ceiling_kernel(0.0, s), Ok(0.0));
            assert_eq!(floor_math_kernel(0.0, s, 0.0), Err(WorksheetErrorCode::Div0));
            assert_eq!(floor_precise_kernel(1e-300, s), Err(WorksheetErrorCode::Div0));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn quotient_tie_rounds_away_from_zero_dc_j9k_683() {
        // Excel 16.0.20625: CEILING.PRECISE(-7888841800.324318, 5.8294197942913125e-06) is
        // 0xc1fd6362c4853086, the multiple -1353280785859650 (quotient exactly ...645).
        let n = f64::from_bits(0xc1fd_6362_c485_3068);
        let s = f64::from_bits(0x3ed8_734a_b635_6d1b);
        assert_eq!(ceiling_precise_kernel(n, s).unwrap().to_bits(), 0xc1fd_6362_c485_3086);
        assert_eq!(excel_quotient(2.5e15 + 5.0, 1.0), 2.5e15 + 10.0);
        assert_eq!(excel_quotient(-1353280785859645.0, 1.0), -1353280785859650.0);
        assert_eq!(excel_quotient(1353280785859644.0, 1.0), 1353280785859640.0);
        // Measured rows (CEILING/FLOOR .PRECISE/.MATH all agree): ties go away from zero.
        for (x, want) in [
            (1353280785859645.0, 1353280785859650.0),
            (1353280785859635.0, 1353280785859640.0),
            (2500000000000005.0, 2500000000000010.0),
            (4503599627370495.0, 4503599627370500.0),
            (123456789012345.5, 123456789012346.0),
        ] {
            assert_eq!(ceiling_precise_kernel(x, 1.0), Ok(want));
            assert_eq!(ceiling_precise_kernel(-x, 1.0), Ok(-want));
            assert_eq!(floor_precise_kernel(x, 1.0), Ok(want));
            assert_eq!(floor_math_kernel(-x, 1.0, 0.0), Ok(-want));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ceiling_legacy_seed_lanes_match_excel_probe() {
        assert_eq!(ceiling_kernel(4.3, 2.0), Ok(6.0));
        assert_eq!(ceiling_kernel(-4.3, 2.0), Ok(-4.0));
        assert_eq!(ceiling_kernel(-4.3, -2.0), Ok(-6.0));
        assert_eq!(ceiling_kernel(4.3, -2.0), Err(WorksheetErrorCode::Num));
        assert_eq!(ceiling_kernel(5.0, 0.0), Ok(0.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn floor_legacy_seed_lanes_match_excel_probe() {
        assert_eq!(floor_kernel(4.3, 2.0), Ok(4.0));
        assert_eq!(floor_kernel(-4.3, 2.0), Ok(-6.0));
        assert_eq!(floor_kernel(-4.3, -2.0), Ok(-4.0));
        assert_eq!(floor_kernel(4.3, -2.0), Err(WorksheetErrorCode::Num));
        assert_eq!(floor_kernel(5.0, 0.0), Err(WorksheetErrorCode::Div0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn math_and_precise_seed_lanes_match_excel_probe() {
        assert_eq!(ceiling_math_kernel(-4.3, 2.0, 0.0), Ok(-4.0));
        assert_eq!(ceiling_math_kernel(-4.3, 2.0, 1.0), Ok(-6.0));
        assert_eq!(ceiling_math_kernel(4.3, -2.0, 0.0), Ok(6.0));
        assert_eq!(ceiling_math_kernel(5.0, 0.0, 0.0), Ok(0.0));
        assert_eq!(floor_math_kernel(-4.3, 2.0, 0.0), Ok(-6.0));
        assert_eq!(floor_math_kernel(-4.3, 2.0, 1.0), Ok(-4.0));
        assert_eq!(floor_math_kernel(4.3, -2.0, 0.0), Ok(4.0));
        assert_eq!(floor_math_kernel(5.0, 0.0, 0.0), Ok(0.0));
        assert_eq!(ceiling_precise_kernel(-4.3, 2.0), Ok(-4.0));
        assert_eq!(floor_precise_kernel(-4.3, 2.0), Ok(-6.0));
        assert_eq!(iso_ceiling_kernel(-4.3, 2.0), Ok(-4.0));
    }
}
