use super::excel_numeric::{
    excel_sqrt_staged, excel_x87_add as add, excel_x87_div as div, excel_x87_mul as mul,
    excel_x87_sub as sub,
};
use super::real_policy::excel_underflow_to_zero;
use crate::value::WorksheetErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarianceInclusionPolicy {
    AverageLike,
    AverageALike,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarianceDivisor {
    Population,
    Sample,
}

pub fn variance_from_values(
    values: &[f64],
    divisor: VarianceDivisor,
) -> Result<f64, WorksheetErrorCode> {
    if values.is_empty() {
        return Err(WorksheetErrorCode::Div0);
    }

    // dc-j9k.13: the raw-moment identities have different store boundaries
    // for sample and population. Every arithmetic assignment stores from
    // x87 PC64, including the squares and the final division. Six original
    // bank controls distinguish these steps from ordinary binary64. A square below the normal
    // range is 0, in this pass as in the centred one (Excel 16.0.20625, lane cf-stats:
    // VAR.S(1.4E-154,-1.4E-154) is 0, VAR.S of {2E-154,-2E-154,1.4E-154,-1.4E-154}
    // 2.6666666666666666e-308 and VAR.P of it 0, as the squares 1.96e-308 dropped give; the same in
    // SUBTOTAL 7, 10 and 11 and AGGREGATE 8, 10 and 11, sweep280).
    let count = values.len() as f64;
    let total = values.iter().fold(0.0, |s, &x| add(s, x));
    let squares = values.iter().fold(0.0, |q, &x| add(q, excel_underflow_to_zero(mul(x, x))));
    let square_total = mul(total, total);
    let (left, correction) = match divisor {
        VarianceDivisor::Sample => (squares, div(square_total, count)),
        VarianceDivisor::Population => (mul(count, squares), square_total),
    };
    let numerator = sub(left, correction);
    // Excel rejects an overflow in the raw moments before considering the
    // centered pass, even when centering would give zero (dc-ji5zf).
    if !numerator.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // The sample forms count their values after the moments: one value whose square overflows
    // is #NUM!, any other #DIV/0! (dc-9k8rt, Excel 16.0.20625, Touchstone 2026-12-12: STDEV,
    // STDEV.S, VAR, VAR.S, STDEVA and VARA of one value are #NUM! from 1.3407807929942597e154,
    // the first double whose square overflows, and #DIV/0! at 1.3407807929942596e154).
    if matches!(divisor, VarianceDivisor::Sample) && values.len() < 2 {
        return Err(WorksheetErrorCode::Div0);
    }
    let denom = match divisor {
        VarianceDivisor::Population => count,
        VarianceDivisor::Sample => (values.len() - 1) as f64,
    };
    let raw_divisor = match divisor {
        VarianceDivisor::Population => mul(count, denom),
        VarianceDivisor::Sample => denom,
    };
    let variance = div(numerator, raw_divisor);
    let mean = div(total, count);
    // R25 scalar-cell bisections distinguish these stored comparisons from
    // numerator<0.01*squares, a resident product, and strict variance*1000<mean.
    // The original negative-mean controls also require the absolute mean.
    // Range/array transfer at the new edges remains a separate Excel question.
    let cancellation = div(div(square_total, count), squares) > 0.99;
    let small_variance = mul(variance, 1000.0) <= mean.abs();
    let variance = if cancellation || small_variance {
        centered_variance_from_mean(values, mean, denom, excel_underflow_to_zero)
    } else {
        variance
    };
    Ok(excel_underflow_to_zero(variance))
}

pub(super) fn centered_variance_from_mean(
    values: &[f64],
    mean: f64,
    divisor: f64,
    publish_square: fn(f64) -> f64,
) -> f64 {
    let centered = values.iter().fold(0.0, |sum, &value| {
        let delta = sub(value, mean);
        add(sum, publish_square(mul(delta, delta)))
    });
    div(centered, divisor)
}

pub fn stdev_from_values(
    values: &[f64],
    divisor: VarianceDivisor,
) -> Result<f64, WorksheetErrorCode> {
    variance_from_values(values, divisor).map(excel_sqrt_staged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn variance_population_and_sample_split_basic_lane() {
        let values = vec![2.0, 3.0, 4.0];
        let pop = variance_from_values(&values, VarianceDivisor::Population).unwrap();
        let sample = variance_from_values(&values, VarianceDivisor::Sample).unwrap();
        assert!((pop - (2.0 / 3.0)).abs() < 1e-12);
        assert!((sample - 1.0).abs() < 1e-12);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sample_variance_requires_two_values() {
        let err = variance_from_values(&[1.0], VarianceDivisor::Sample).unwrap_err();
        assert_eq!(err, WorksheetErrorCode::Div0);
    }

    // dc-9k8rt (Excel 16.0.20625, Touchstone 2026-12-12): one value whose square overflows is
    // #NUM! before the count; the double below the first such value is #DIV/0!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn one_value_whose_square_overflows_is_num() {
        let sample = |x: f64| variance_from_values(&[x], VarianceDivisor::Sample).unwrap_err();
        assert_eq!(sample(1.3407807929942596e154), WorksheetErrorCode::Div0);
        assert_eq!(sample(1.3407807929942597e154), WorksheetErrorCode::Num);
        assert_eq!(sample(-2e154), WorksheetErrorCode::Num);
        assert_eq!(sample(f64::MAX), WorksheetErrorCode::Num);
    }
}
