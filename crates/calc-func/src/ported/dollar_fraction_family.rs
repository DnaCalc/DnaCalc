use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul};
use crate::value::{CalcValue, CoreValue, WorksheetErrorCode};

#[derive(Debug, Clone, PartialEq)]
pub enum DollarFractionEvalError {
    ArityMismatch { expected: usize, actual: usize },
    MissingArg,
}

fn parse_numeric_text(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = trimmed.parse::<f64>().ok()?;
    if parsed.is_finite() {
        Some(parsed)
    } else {
        None
    }
}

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

/// For each k, the smallest double whose log10, rounded to a double, exceeds k (exact decimal
/// arithmetic, lane fxc2 2026-12-12). Excel's decimal scale is 10^ceil(log10(d)) with log10 rounded
/// to a double before the ceiling, so a denominator a few units above 10^k still scales by 10^k:
/// DOLLARDE(0.5, d) switches from 10^100 to 10^101 at 85 units above 1e100, from 10^300 at 440
/// above 1e300, from 10^50 at 40 and from 10^20 at 25 (Excel 16.0.20625: 673 of 673 probes; the
/// deep fuzzer's 1e100 and 1e300 rows, dc-1sll0). Below 10^15 the first integer past 10^k is past
/// the threshold, which is the smallest-power rule.
const DECIMAL_SCALE_THRESHOLDS: [u64; 309] = [
    0x3ff0000000000001, 0x4024000000000002, 0x4059000000000004, 0x408f400000000005, 0x40c3880000000006, 0x40f86a0000000008,
    0x412e848000000009, 0x416312d000000006, 0x4197d7840000000e, 0x41cdcd6500000012, 0x4202a05f2000000b, 0x42374876e800000e,
    0x426d1a94a2000011, 0x42a2309ce540000b, 0x42d6bcc41e90000e, 0x430c6bf526340011, 0x4341c37937e08015, 0x4376345785d8a01a,
    0x43abc16d674ec820, 0x43e158e460913d14, 0x4415af1d78b58c59, 0x444b1ae4d6e2ef70, 0x4480f0cf064dd5a6, 0x44b52d02c7e14b0f,
    0x44ea784379d99dd3, 0x45208b2a2c2802a4, 0x4554adf4b732034d, 0x4589d971e4fe8420, 0x45c027e72f1f1294, 0x45f431e0fae6d739,
    0x46293e5939a08d07, 0x465f8def8808b049, 0x4693b8b5b5056e45, 0x46c8a6e32246c9d6, 0x46fed09bead87c4b, 0x4733426172c74daf,
    0x476812f9cf79211b, 0x479e17b843576961, 0x47d2ced32a16a1dd, 0x48078287f49c4a54, 0x483d6329f1c35ce9, 0x48725dfa371a1a12,
    0x48a6f578c4e0a096, 0x48dcb2d6f618c8bb, 0x4911efc659cf7d75, 0x49466bb7f0435cd3, 0x497c06a5ec543407, 0x49b18427b3b4a085,
    0x49e5e531a0a1c8a6, 0x4a1b5e7e08ca3acf, 0x4a511b0ec57e64c2, 0x4a8561d276ddfdf2, 0x4ababa4714957d6e, 0x4af0b46c6cdd6e65,
    0x4b24e1878814c9fe, 0x4b5a19e96a19fc7e, 0x4b905031e2503dcf, 0x4bc4643e5ae44d42, 0x4bf97d4df19d6093, 0x4c2fdca16e04b8b7,
    0x4c63e9e4e4c2f373, 0x4c98e45e1df3b04f, 0x4ccf1d75a5709c63, 0x4d037269876661be, 0x4d384f03e93ffa65, 0x4d6e62c4e38ff8fe,
    0x4da2fdbb0e39fb9f, 0x4dd7bd29d1c87a87, 0x4e0dac74463a9929, 0x4e428bc8abe49fba, 0x4e772ebad6ddc7a8, 0x4eacfa698c953992,
    0x4ee21c81f7dd43fb, 0x4f16a3a275d494fa, 0x4f4c4c8b1349ba38, 0x4f81afd6ec0e1463, 0x4fb61bcca711997c, 0x4feba2bfd0d5ffdb,
    0x502145b7e285bfe9, 0x50559725db272fe3, 0x508afcef51f0fbdc, 0x50c0de1593369d6a, 0x50f5159af80444c4, 0x512a5b01b60555f5,
    0x516078e111c355b9, 0x5194971956342b27, 0x51c9bcdfabc135f1, 0x5200160bcb58c1b7, 0x52341b8ebe2ef224, 0x526922726dbaaead,
    0x529f6b0f09295a58, 0x52d3a2e965b9d877, 0x53088ba3bf284e95, 0x533eae8caef2623a, 0x53732d17ed577d65, 0x53a7f85de8ad5cbe,
    0x53ddf67562d8b3ed, 0x5412ba095dc77074, 0x5447688bb5394c91, 0x547d42aea2879fb6, 0x54b249ad2594c3d2, 0x54e6dc186ef9f4c6,
    0x551c931e8ab871f7, 0x5551dbf316b3473b, 0x558652efdc601909, 0x55bbe7abd3781f4b, 0x55f170cb642b138f, 0x5625ccfe3d35d873,
    0x565b403dcc834e90, 0x569108269fd2111a, 0x56c54a3047c69560, 0x56fa9cbc59b83ab8, 0x5730a1f5b81324b3, 0x5764ca732617ede0,
    0x5799fd0fef9de958, 0x57d03e29f5c2b1d7, 0x58044db473335e4d, 0x58396121900035e0, 0x586fb969f4004358, 0x58a3d3e238802a17,
    0x58d8c8dac6a0349d, 0x590efb11784841c4, 0x59435ceaeb2d291b, 0x59783425a5f87361, 0x59ae412f0f769039, 0x59e2e8bd69aa1a24,
    0x5a17a2ecc414a0ad, 0x5a4d8ba7f519c8d8, 0x5a827748f9301ddc, 0x5ab7151b377c2553, 0x5aecda62055b2ea8, 0x5b22087d4358fd29,
    0x5b568a9c942f3c73, 0x5b8c2d43b93b0b90, 0x5bc19c4a53c4e73a, 0x5bf6035ce8b62108, 0x5c2b843422e3a94a, 0x5c6132a095ce49cf,
    0x5c957f48bb41dc42, 0x5ccadf1aea125353, 0x5d00cb70d24b7414, 0x5d34fe4d06de5119, 0x5d6a3de04895e55f, 0x5da066ac2d5daf5b,
    0x5dd4805738b51b32, 0x5e09a06d06e261ff, 0x5e400444244d7d3f, 0x5e7405552d60dc8f, 0x5ea906aa78b913b3, 0x5edf485516e7589f,
    0x5f138d352e509764, 0x5f48708279e4bd3c, 0x5f7e8ca3185dec8b, 0x5fb317e5ef3ab3d7, 0x5fe7dddf6b0960cd, 0x601dd55745cbb900,
    0x6052a5568b9f53a0, 0x60874eac2e872888, 0x60bd22573a28f2aa, 0x60f23576845997ab, 0x6126c2d4256ffd95, 0x615c73892ecbfcfa,
    0x6191c835bd3f7e1d, 0x61c63a432c8f5da4, 0x61fbc8d3f7b3350c, 0x62315d847ad00128, 0x6265b4e599840172, 0x629b221effe501ce,
    0x62d0f5535fef2121, 0x630532a837eae969, 0x633a7f5245e5a3c3, 0x63708f936baf865a, 0x63a4b378469b67f1, 0x63d9e056584241ed,
    0x64102c35f7296934, 0x6444374374f3c381, 0x647945145230b461, 0x64af965966bce179, 0x64e3bdf7e0360cec, 0x6518ad75d8439027,
    0x654ed8d34e547431, 0x6583478410f4c89f, 0x65b819651531fac6, 0x65ee1fbe5a7e7977, 0x6622d3d6f88f0beb, 0x665788ccb6b2cee5,
    0x668d6affe45f829f, 0x66c262dfeebbb1a3, 0x66f6fb97ea6a9e0c, 0x672cba7de505458f, 0x6761f48eaf234b7a, 0x679671b25aec1e58,
    0x67cc0e1ef1a725ee, 0x680188d3570877b5, 0x6835eb082cca95a2, 0x686b65ca37fd3b0a, 0x68a11f9e62fe44e6, 0x68d56785fbbdd620,
    0x690ac1677aad4ba8, 0x6940b8e0acac4f49, 0x6974e718d7d7631b, 0x69aa20df0dcd3be2, 0x69e0548b68a0456d, 0x6a1469ae42c856c9,
    0x6a498419d37a6c7b, 0x6a7fe52048590799, 0x6ab3ef342d37a4c0, 0x6ae8eb0138858df0, 0x6b1f25c186a6f16c, 0x6b537798f42856e3,
    0x6b88557f31326c9c, 0x6bbe6adefd7f07c3, 0x6bf302cb5e6f64da, 0x6c27c37e360b3e10, 0x6c5db45dc38e0d94, 0x6c9290ba9a38c87d,
    0x6cc734e940c6fa9c, 0x6cfd022390f8b943, 0x6d3221563a9b73ca, 0x6d66a9abc94250bc, 0x6d9c5416bb92e4eb, 0x6dd1b48e353bcf13,
    0x6e0621b1c28ac2d8, 0x6e3baa1e332d738e, 0x6e714a52dffc6839, 0x6ea59ce797fb8247, 0x6edb04217dfa62d9, 0x6f10e294eebc7dc8,
    0x6f451b3a2a6b9d39, 0x6f7a6208b5068488, 0x6fb07d45712412d5, 0x6fe49c96cd6d178a, 0x7019c3bc80c85d6c, 0x70501a55d07d3a64,
    0x708420eb449c88fd, 0x70b9292615c3ab3c, 0x70ef736f9b34960b, 0x7123a825c100ddc7, 0x7158922f31411538, 0x718eb6bafd915a86,
    0x71c33234de7ad894, 0x71f7fec216198eb9, 0x722dfe729b9ff267, 0x7262bf07a143f781, 0x72976ec98994f561, 0x72cd4a7bebfa32b9,
    0x73024e8d737c5fb4, 0x7336e230d05b77a1, 0x736c9abd04725589, 0x73a1e0b622c77576, 0x73d658e3ab7952d3, 0x740bef1c9657a787,
    0x74417571ddf6c8b5, 0x7475d2ce55747ae2, 0x74ab4781ead1999a, 0x74e10cb132c30001, 0x75154fdd7f73c0c5, 0x754aa3d4df50b0f6,
    0x7580a6650b926e9a, 0x75b4cffe4e770a40, 0x75ea03fde214ccd0, 0x7620427ead4d0002, 0x7654531e58a04003, 0x768967e5eec85003,
    0x76bfc1df6a7a6404, 0x76f3d92ba28c7e83, 0x7728cf768b2f9e23, 0x775f03542dfb85ac, 0x779362149cbd338c, 0x77c83a99c3ec806e,
    0x77fe494034e7a08a, 0x7832edc82110c456, 0x7867a93a2954f56c, 0x789d9388b3aa32c7, 0x78d27c35704a5fbc, 0x79071b42cc5cf7ab,
    0x793ce2137f743596, 0x79720d4c2fa8a17e, 0x79a6909f3b92c9dd, 0x79dc34c70a777c55, 0x7a11a0fc668aadb5, 0x7a46093b802d5922,
    0x7a7b8b8a6038af6b, 0x7ab137367c236da3, 0x7ae585041b2c490b, 0x7b1ae64521f75b4e, 0x7b50cfeb353a9911, 0x7b8503e602893f55,
    0x7bba44df832b8f2a, 0x7bf06b0bb1fb397b, 0x7c2485ce9e7a07d9, 0x7c59a742461889cf, 0x7c9008896bcf5622, 0x7cc40aabc6c32baa,
    0x7cf90d56b873f695, 0x7d2f50ac6690f43a, 0x7d63926bc01a98a4, 0x7d987706b0213ecd, 0x7dce94c85c298e80, 0x7e031cfd3999f910,
    0x7e37e43c88007754, 0x7e6ddd4baa009529, 0x7ea2aa4f4a405d3a, 0x7ed754e31cd07488, 0x7f0d2a1be40491aa, 0x7f423a516e82db0b,
    0x7f76c8e5ca2391cd, 0x7fac7b1f3cac7640, 0x7fe1ccf385ebc9e8,
];

/// Excel's decimal scale of a truncated denominator: 10^k, k the number of thresholds at or below
/// it (`DOLLARDE(3.69, 10)` is 3.69; `DOLLARDE(x, 1)` is x; Live Excel 20430, W111-5 G8-01). The
/// power itself is Excel's x87 integer power, which is one ULP above the correctly rounded 10^126
/// and equal to it elsewhere (Excel 20430, dc-j9k.361/.363/.364). None past 10^308.
fn decimal_scale(denominator: f64) -> Option<f64> {
    let d = denominator.abs();
    let k = DECIMAL_SCALE_THRESHOLDS.partition_point(|&bits| f64::from_bits(bits) <= d);
    (k <= 308).then(|| crate::ported::excel_numeric::excel_x87_pow10(k as u32))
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

pub fn map_dollar_fraction_error_to_ws(e: &DollarFractionEvalError) -> WorksheetErrorCode {
    match e {
        DollarFractionEvalError::ArityMismatch { .. } => WorksheetErrorCode::Value,
        DollarFractionEvalError::MissingArg => WorksheetErrorCode::NA,
    }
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
