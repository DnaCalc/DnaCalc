use crate::value::ExcelText;
use crate::value::WorksheetErrorCode;
/// The numeral symbols, largest first, each with its value: the ones (M, C, X, I) at even places,
/// the fives (D, L, V) between them.
const SYMBOLS: [(char, u32); 7] = [('M', 1000), ('D', 500), ('C', 100), ('L', 50), ('X', 10), ('V', 5), ('I', 1)];

/// ROMAN's numeral for `number` (0 to 3999) in `form` (0, classic, to 4, simplest). Each decade
/// from the thousands down writes its digit with its one and its five: the five for a digit of 5
/// or more, then the rest in ones. A digit of 4 or 9 is a pair `small big` worth `big - small`,
/// `big` the decade's five for 4 and the next decade's one for 9. In the classic form `small` is the
/// decade's own one (IV, XC); each step of `form` lets it move one symbol further down the list (C
/// to L, X, V and I) while the pair's worth still fits in what is left of the number, and what the
/// pair leaves goes on to the next decades: 499 is CDXCIX, LDVLIV, XDIX, VDIV and ID in forms 0 to
/// 4, 460 in form 2 LDX (X would make 490), 49 in form 1 VLIV. The whole grid, 0 to 3999 in every
/// form, is Excel's (dc-j9k.360, Excel 16.0.20625; sweep280 whole r7 bits1 asked 20 more).
fn roman_by_form(mut number: u32, form: u32) -> String {
    let mut roman = String::new();
    for decade in (0..SYMBOLS.len()).step_by(2) {
        let (one, unit) = SYMBOLS[decade];
        let digit = number / unit;
        if digit % 5 == 4 {
            let big = if digit == 4 { decade - 1 } else { decade - 2 };
            let mut small = decade;
            let mut steps = 0;
            while steps < form
                && small + 1 < SYMBOLS.len()
                && SYMBOLS[big].1 - SYMBOLS[small + 1].1 <= number
            {
                small += 1;
                steps += 1;
            }
            roman.push(SYMBOLS[small].0);
            roman.push(SYMBOLS[big].0);
            number -= SYMBOLS[big].1 - SYMBOLS[small].1;
        } else {
            if digit >= 5 {
                roman.push(SYMBOLS[decade - 1].0);
            }
            roman.extend(std::iter::repeat_n(one, (digit % 5) as usize));
            number %= unit;
        }
    }
    roman
}

pub fn roman_kernel(number: f64, form: i32) -> Result<ExcelText, WorksheetErrorCode> {
    let number = number.trunc();
    if !number.is_finite() || !(0.0..=3999.0).contains(&number) || !(0..=4).contains(&form) {
        return Err(WorksheetErrorCode::Value);
    }

    let roman = roman_by_form(number as u32, form as u32);
    Ok(ExcelText::from_utf16_code_units(
        roman.encode_utf16().collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn as_string(text: &ExcelText) -> String {
        text.to_string_lossy()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn roman_kernel_matches_excel_probe_rows() {
        let cases = [
            (499.0, 0, "CDXCIX"),
            (499.0, 1, "LDVLIV"),
            (499.0, 2, "XDIX"),
            (499.0, 3, "VDIV"),
            (499.0, 4, "ID"),
            (0.0, 0, ""),
            (3999.0, 0, "MMMCMXCIX"),
            (3999.0, 4, "MMMIM"),
        ];

        for (number, form, expected) in cases {
            let got = roman_kernel(number, form)
                .unwrap_or_else(|e| panic!("roman_kernel({number}, {form}) returned error {e:?}"));
            assert_eq!(as_string(&got), expected);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn roman_kernel_matches_excel_simplification_boundaries() {
        let cases = [
            (45.0, 1, "VL"),
            (49.0, 2, "IL"),
            (95.0, 1, "VC"),
            (99.0, 2, "IC"),
            (490.0, 1, "LDXL"),
            (490.0, 2, "XD"),
            (495.0, 3, "VD"),
            (499.0, 4, "ID"),
            (990.0, 1, "LMXL"),
            (990.0, 2, "XM"),
            (995.0, 3, "VM"),
            (999.0, 4, "IM"),
        ];

        for (number, form, expected) in cases {
            let got = roman_kernel(number, form).unwrap();
            assert_eq!(as_string(&got), expected);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn roman_kernel_truncates_numeric_inputs_and_rejects_domain_violations() {
        assert_eq!(as_string(&roman_kernel(499.9, 0).unwrap()), "CDXCIX");
        assert_eq!(as_string(&roman_kernel(499.0, 1).unwrap()), "LDVLIV");
        assert_eq!(roman_kernel(-1.0, 0), Err(WorksheetErrorCode::Value));
        assert_eq!(roman_kernel(4000.0, 0), Err(WorksheetErrorCode::Value));
        assert_eq!(roman_kernel(499.0, -1), Err(WorksheetErrorCode::Value));
        assert_eq!(roman_kernel(499.0, 5), Err(WorksheetErrorCode::Value));
    }
}
