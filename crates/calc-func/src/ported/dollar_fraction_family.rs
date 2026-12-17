use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul};
use crate::value::WorksheetErrorCode;

/// The fraction argument truncated to an integer, kept as a double: an `i32` saturates at
/// 2^31-1 and made `DOLLARDE(1.5, 1e10)` 3.328 where Excel gives 1.5.
fn normalized_fraction_denominator(fraction: f64) -> Result<f64, WorksheetErrorCode> {
    if fraction < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    let truncated = fraction.trunc();
    if truncated == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    Ok(truncated)
}

/// Excel's decimal scale of a truncated denominator: 10^ceil(log10(d)), with the x87 log10
/// (FYL2X by log10 2) stored to a double before the ceiling, so a denominator a few units above
/// 10^k still scales by 10^k: DOLLARDE(0.5, d) switches from 10^100 to 10^101 at 85 units above
/// 1e100, from 10^300 at 440 above 1e300, from 10^50 at 40 and from 10^20 at 25 (Excel
/// 16.0.20625: 673 of 673 probes; the deep fuzzer's 1e100 and 1e300 rows, dc-1sll0).
/// `DOLLARDE(3.69, 10)` is 3.69 and `DOLLARDE(x, 1)` is x (Live Excel 20430, W111-5 G8-01). The
/// x87 log10 parts from the exactly rounded one (which a table of 309 switching points here held,
/// and the C runtime's log10 follows) at five of them, k = 65, 135, 136, 190 and 269, and Excel
/// follows the x87 one: DOLLARFR(0.5,(101623408*2^26+65831022)*2^841) is 0.5000000000000328 and
/// DOLLARDE(0.5,(75309995*2^26+52644729)*2^579) 4.999999999999837 (sweep280 money r4 DOLLAR-T:
/// 295 probes within three units of the switching points). The power is Excel's x87 integer
/// power, one ULP above the correctly rounded 10^126 and equal to it elsewhere (Excel 20430,
/// dc-j9k.361/.363/.364). None past 10^308.
fn decimal_scale(denominator: f64) -> Option<f64> {
    let k = crate::ported::excel_numeric::excel_log10(denominator.abs()).ceil();
    (k <= 308.0).then(|| crate::ported::excel_numeric::excel_x87_pow10(k as u32))
}

pub fn dollarde_kernel(number: f64, fraction: f64) -> Result<f64, WorksheetErrorCode> {
    let denominator = normalized_fraction_denominator(fraction)?;
    // A denominator with no decimal scale (10^309) is #NUM!, in both functions (Excel 20430:
    // `=DOLLARFR(0.5,1.0000134e308)`; 1e308 itself still calculates).
    let scale = decimal_scale(denominator).ok_or(WorksheetErrorCode::Num)?;
    let whole = number.trunc();
    let fractional = number - whole;
    // Each step is an x87 operation stored as binary64: the product, the quotient, then the sum
    // with the whole part (Excel 16.0.20625, lane fxc2: 6,995 of 6,995 rows, 4,099 of them the
    // bank's; the quotient held at precision 64 into the sum fails the pinned W111 rows
    // DOLLARDE(3.7.., 26.9..) and DOLLARDE(6.4.., 22.2..), stored once fails 4 deep-fuzz rows such
    // as DOLLARDE(1e-7, 7591023470.6)).
    Ok(excel_x87_add(whole, excel_x87_div(excel_x87_mul(fractional, scale), denominator)))
}

pub fn dollarfr_kernel(number: f64, fraction: f64) -> Result<f64, WorksheetErrorCode> {
    let denominator = normalized_fraction_denominator(fraction)?;
    let scale = decimal_scale(denominator).ok_or(WorksheetErrorCode::Num)?;
    let whole = number.trunc();
    let fractional = number - whole;
    // The product and the quotient are x87 operations stored as binary64; the whole part is added
    // at precision 64 before the one store (Excel 16.0.20625: 244 of 244 rows, 144 of them chosen
    // where another staging gives another double; the quotient held at precision 64 matched 184;
    // dc-opklh). The product's double rounding is DOLLARFR(0.49999999999999994, 9007199254740996)
    // = 0.4503599627370498 (lane fxc2, 5,382 rows).
    Ok(excel_x87_add(whole, excel_x87_div(excel_x87_mul(fractional, denominator), scale)))
}


#[cfg(test)]
mod tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::value::{CalcArray, CalcValue, CoreValue, ExcelText};

    struct NoResolver;

    fn text_arg(s: &str) -> CalcValue {
        CalcValue::text(ExcelText::from_utf16_code_units(s.encode_utf16().collect()))
    }

    fn assert_close(got: f64, expected: f64) {
        assert!(
            (got - expected).abs() < 1e-12,
            "expected {expected}, got {got}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dollarde_kernel_matches_native_seed_rows() {
        assert_close(dollarde_kernel(1.02, 16.0).unwrap(), 1.125);
        assert_close(dollarde_kernel(1.02, 8.0).unwrap(), 1.025);
        assert_close(dollarde_kernel(1.02, 16.9).unwrap(), 1.125);
        assert_close(dollarde_kernel(1.01, 32.0).unwrap(), 1.03125);
        assert_eq!(dollarde_kernel(1.02, 0.0), Err(WorksheetErrorCode::Div0));
        assert_eq!(dollarde_kernel(1.02, 0.9), Err(WorksheetErrorCode::Div0));
        assert_eq!(dollarde_kernel(1.02, -0.1), Err(WorksheetErrorCode::Num));
    }

    /// W111-5 G8-01 live Excel 20430 bits: the decimal scale is 10^ceil(log10(d)), so a
    /// power-of-ten or unit denominator leaves the number unchanged, and a huge denominator
    /// must not saturate.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dollarde_power_of_ten_and_huge_denominators_match_excel_bits() {
        let b = |h: u64| f64::from_bits(h);
        for (number, fraction) in [
            (0x400d_852c_82bc_cb80, 0x4024_0000_0000_0000), // DOLLARDE(3.690026.., 10)
            (0x4021_ed12_f088_5a20, 0x3ff0_0000_0000_0000), // DOLLARDE(8.963035.., 1)
            (0x3ff8_0000_0000_0000, 0x4202_a05f_2000_0000), // DOLLARDE(1.5, 1e10)
        ] {
            assert_eq!(
                dollarde_kernel(b(number), b(fraction)).unwrap().to_bits(),
                number,
                "Excel returns the number unchanged"
            );
        }
    }

    /// Deep-fuzz rows (dc-1sll0, Excel 16.0.20625): the scale is 10^ceil(log10(d)) with log10
    /// rounded to a double, and each step is an x87 operation stored as binary64.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn deep_fuzz_rows_match_excel_bits() {
        for (number, fraction, excel) in [
            (9.999999999999998e-05, 1.0000000000000004e+100, 9.999999999999994e-05),
            (1.0000000000000002, 1.0000000000000003e+300, 1.0000000000000002),
            (1e-07, 7591023470.607332, 1.3173454198265048e-07),
            (-24110.449596481398, 9179888803.449472, -24110.48976244816),
            (975231.7797094397, 8259740249.515731, 975231.943987845),
            (263547.4898660211, 4495368239.933889, 263548.08971277776),
        ] {
            assert_eq!(dollarde_kernel(number, fraction).unwrap().to_bits(), f64::to_bits(excel), "DOLLARDE({number}, {fraction})");
        }
        for (number, fraction, excel) in [
            (-0.5, 1.0000000000000004e100, -0.5000000000000002),
            (-1.5, 1.0000000000000003e300, -1.5),
            (0.49999999999999994, 9007199254740996.0, 0.4503599627370498),
            (-6.707949631825766e-08, 5122906.63288289, -3.436419541657801e-08),
        ] {
            assert_eq!(dollarfr_kernel(number, fraction).unwrap().to_bits(), f64::to_bits(excel), "DOLLARFR({number}, {fraction})");
        }
    }

    /// Excel 20430: a denominator above 1e308 is #NUM! in both functions, 1e308 itself is not.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn denominators_above_1e308_are_num() {
        let b = f64::from_bits;
        for denominator in [0x7fe1cd0333333332, 0x7fefffffffffffff] {
            assert_eq!(dollarfr_kernel(0.5, b(denominator)), Err(WorksheetErrorCode::Num));
            assert_eq!(dollarde_kernel(0.5, b(denominator)), Err(WorksheetErrorCode::Num));
        }
        assert_eq!(dollarfr_kernel(0.5, b(0x7fe1ccf385ebc8a0)).unwrap().to_bits(), 0x3fe0000000000000);
    }

    /// Excel's scale for a denominator past 1e125: 10^126 is one ULP above the correctly rounded
    /// power (probed for 308 exponents, live Excel 20430).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn decimal_scale_is_the_x87_power_of_ten() {
        for k in [1, 22, 23, 37, 125, 127, 210, 283, 291, 308] {
            let exact: f64 = format!("1e{k}").parse().unwrap();
            assert_eq!(decimal_scale(exact).unwrap().to_bits(), exact.to_bits(), "k = {k}");
        }
        let exact: f64 = "1e126".parse().unwrap();
        assert_eq!(decimal_scale(exact).unwrap().to_bits(), exact.to_bits() + 1);
        // 0.7 / 1e126 scaled: DOLLARDE(0.7, 1e126) as Excel answers it.
        assert_eq!(dollarde_kernel(0.7, exact).unwrap().to_bits(), (0.7 * decimal_scale(exact).unwrap() / exact).to_bits());
    }

    /// Fuzz patient zero (dc-j9k.361, .363, .364), live Excel 20430 bits: for a denominator past
    /// 1e22 the scale must be the correctly rounded power of ten, not a product of tens.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn huge_denominators_use_the_correctly_rounded_power_of_ten() {
        let b = f64::from_bits;
        assert_eq!(
            dollarde_kernel(b(0xbf97398605e69c5f), b(0x7c421d140d3c5d54)).unwrap().to_bits(),
            0xbfb0722bf6b72ec7
        );
        assert_eq!(
            dollarfr_kernel(b(0x3e9f97ad6940b829), b(0x7a99f53b0954a464)).unwrap().to_bits(),
            0x3e87d1550a802d6f
        );
        // One more row: whole + product / scale held at precision 64 until the final store.
        assert_eq!(
            dollarfr_kernel(b(0x41e79d94748c3b30), b(0x4d95829bb490e006)).unwrap().to_bits(),
            0x41e79d947486ed42
        );
        assert_eq!(
            dollarfr_kernel(b(0x3ea326d507f8f1fe), b(0x7a99f53b0954a464)).unwrap().to_bits(),
            0x3e8ce08784df9fc1
        );
    }

    /// dc-opklh: Excel stores the product and the quotient as binary64 and adds the whole part
    /// at precision 64 before the one store. The first row is the full bank's
    /// w111extended-2026092903-DOLLARFR-00589 (Excel 20430), an exact tie Excel breaks to even;
    /// the rest are Excel 16.0.20625.20142 answers through Touchstone (lane lt1), chosen where the
    /// product or the quotient held at precision 64, a binary64 add, or a reciprocal scale gives
    /// another double.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dollarfr_stores_the_quotient_and_adds_the_whole_part_at_precision_64() {
        let b = f64::from_bits;
        for (number, fraction, excel) in [
            (0x3ffeebd78b6d9b26_u64, 0x403fc5b338dad694_u64, 0x3ff4a026a8a9a86a_u64),
            (0x40131221af57685d, 0x41caf8a5330cef67, 0x4012c7741b1f379e),
            (0x3ffac0843d1f0675, 0x4088d656a5f00135, 0x3ff8897f868bd582),
            (0xbffef4c5d0568183, 0x41c0ea76fbfbe6ad, 0xbff87d38bde5d8c6),
            (0xc01d575ffb785f4a, 0x41cbba8eb99854e9, 0xc01d3f7bcf7f8d94),
            (0x3fe3d1f62a302ebc, 0x41c081ae13adada1, 0x3fd5f49cfc485f08),
            (0xc0b948ada2053946, 0x44103ed31875c1b4, 0xc0b9488215634d34),
            (0xc26b5dc401c9ab46, 0x4197ea8c6d0e4ddb, 0xc26b5dc401c9a122),
            (0xc24f3ad0461ddb1c, 0x54f2261f891feb54, 0xc24f3ad0461d8e78),
            (0xc110299eed202d11, 0x41c7109ce2ef0191, 0xc110299e43c5392e),
        ] {
            let got = dollarfr_kernel(b(number), b(fraction)).unwrap().to_bits();
            assert_eq!(got, excel, "DOLLARFR({number:#018x}, {fraction:#018x}) = {got:#018x}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dollarfr_kernel_matches_native_seed_rows() {
        assert_close(dollarfr_kernel(1.125, 16.0).unwrap(), 1.02);
        assert_close(dollarfr_kernel(1.125, 8.0).unwrap(), 1.1);
        assert_close(dollarfr_kernel(1.125, 16.9).unwrap(), 1.02);
        assert_close(dollarfr_kernel(1.03125, 32.0).unwrap(), 1.01);
        assert_close(dollarfr_kernel(-1.125, 16.0).unwrap(), -1.02);
        assert_eq!(dollarfr_kernel(1.125, 0.0), Err(WorksheetErrorCode::Div0));
        assert_eq!(dollarfr_kernel(1.125, -1.0), Err(WorksheetErrorCode::Num));
    }
}

