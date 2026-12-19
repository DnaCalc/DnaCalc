use crate::value::WorksheetErrorCode;

pub fn trunc_nonnegative_or_minus_one(n: f64) -> Result<i64, WorksheetErrorCode> {
    if n < -1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(n.trunc() as i64)
}

/// A count truncated toward zero; a negative count is #NUM!, and so is one that is no number (the
/// NaN Excel stores past the largest double, handed on by the callers' readers).
pub fn trunc_nonnegative(n: f64) -> Result<i64, WorksheetErrorCode> {
    if !(n >= 0.0) || n.is_infinite() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(n.trunc() as i64)
}

pub fn factorial_of_int(n: i64) -> f64 {
    if n <= 1 {
        return 1.0;
    }
    (2..=n).fold(1.0, |acc, item| acc * item as f64)
}

pub fn double_factorial_of_int(n: i64) -> f64 {
    // Live Excel 16.0 b20326: FACTDOUBLE is the reverse native odd/even
    // product n*(n-2)*... (not the forward fold). Forward diverges by n=50.
    if n <= 1 {
        return 1.0;
    }
    let mut acc: f64 = 1.0;
    let mut k = n;
    // Every factor is at least 2, so an infinite product stays infinite: stop there (dc-sxaf6:
    // FACTDOUBLE(2^53 - 1) ran 4.5e15 passes to reach the #NUM! it had from n = 301 on).
    while k >= 2 && acc.is_finite() {
        acc *= k as f64;
        k -= 2;
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trunc_nonnegative_or_minus_one_allows_minus_one_and_zero() {
        assert_eq!(trunc_nonnegative_or_minus_one(-1.0), Ok(-1));
        assert_eq!(trunc_nonnegative_or_minus_one(-0.1), Ok(0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trunc_nonnegative_or_minus_one_rejects_below_minus_one() {
        assert_eq!(
            trunc_nonnegative_or_minus_one(-1.1),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            trunc_nonnegative_or_minus_one(-2.0),
            Err(WorksheetErrorCode::Num)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trunc_nonnegative_rejects_negative_and_truncates_positive() {
        assert_eq!(trunc_nonnegative(5.9), Ok(5));
        assert_eq!(trunc_nonnegative(-0.1), Err(WorksheetErrorCode::Num));
    }
}
