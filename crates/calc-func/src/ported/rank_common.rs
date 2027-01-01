use crate::ported::excel_numeric::{excel_x87_add, excel_x87_sub};
use crate::value::WorksheetErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankOrder {
    Descending,
    Ascending,
}

/// Index into ascending data for LARGE, SMALL and the corresponding AGGREGATE selectors.
pub(crate) fn order_statistic_index(len: usize, rank: f64, largest: bool) -> Result<usize, WorksheetErrorCode> {
    if !(1.0..=len as f64).contains(&rank) {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel validates the unrounded rank. LARGE reverses its direction with a stored
    // subtraction before truncating, which matters for ranks adjacent to an integer.
    let ascending_rank = if largest { len as f64 + 1.0 - rank } else { rank };
    Ok(ascending_rank as usize - 1)
}

/// The check Excel makes at the place an order statistic chooses in its sorted values (MEDIAN,
/// LARGE, SMALL, PERCENTILE, QUARTILE and their .INC and .EXC forms, AGGREGATE 12 and 14 to 19;
/// for an interpolation or an even MEDIAN, the lower of the two places). Excel takes the values above
/// 10000 by themselves. At a place strictly between the first and the last of them it divides the span
/// from the first (`low`) to the largest value into eight steps: the span is an x87 difference stored to
/// binary64, the step an eighth of it, and eight x87 additions of the step to `low`, each stored,
/// must all give a number; one past the largest double is #NUM!. A largest value past the double
/// range (a NaN) gives no number, so every such place is #NUM!; a value past the range below the
/// place is no number above 10000 and is not checked.
///
/// That the span starts at the first value above 10000 and not at the one just below the place: M the largest
/// double, `=SMALL(VSTACK(1E+307,M,M),2)` and `=SMALL(VSTACK(1,1E+307,1E+307,M),3)` are #NUM!,
/// `=SMALL(VSTACK(2E+154,1E+307,M,M),3)` is M (Excel 16.0.20729, 173 questions of 1 January 2027).
///
/// Excel 16.0.20625, sweep280 stats: r3 ov1..ov7, r6 ovr6, agg12 and fin1..fin9, r8 band1,
/// edges1..edges4 (482 pairs of `low` and the largest value, every answer equal) and fresh1 (110
/// pairs asked after the rule was written down, 39 of them #NUM!, all equal). The edges are the
/// x87 roundings of these steps: with A1 = DBL_MAX, `=MEDIAN(A1,L,L)` is #NUM! from
/// L = 2^967-2^956 (the first step's sum rounds up to 2^1021 and the eighth to 2^1024) up to
/// L = 3.5*2^971; with A2 = DBL_MAX - 1 ulp, for 3*2^968+2^957 < L <= 2^970+2^959 (where the
/// stored span drops by one ulp) and from 13*2^968+2^957; a top three ulps below DBL_MAX is never
/// #NUM!. The bound 10000 is measured with a top past the range (B1 = ROUND(8E+307*2,-308),
/// B2 = ROUND(2^1023*(2-2^-52),-307)): `=MEDIAN(B1,10000,10000)` is 10000,
/// `=MEDIAN(B1,10000*(1+2^-52),10000*(1+2^-52))` and `=MEDIAN(B2,10001,10001)` #NUM!; with a finite
/// top a positive `low` of at most 10000 never overflows the steps, and a negative one is not
/// checked though its span overflows (`=MEDIAN(-A1,0,A1)` is 0, `=MEDIAN(A1,-1E+300,-1E+300)`
/// -1E+300).
pub(crate) fn chosen_place(sorted: &[f64], place: usize) -> Result<(), WorksheetErrorCode> {
    if place == 0 || place + 1 >= sorted.len() {
        return Ok(());
    }
    if !(sorted[place - 1] > 10000.0) {
        return Ok(());
    }
    let low = sorted.iter().copied().find(|value| *value > 10000.0).expect("the value below the place is one");
    let top = sorted[sorted.len() - 1];
    let step = excel_x87_sub(top, low) / 8.0;
    let mut boundary = low;
    for _ in 0..8 {
        boundary = excel_x87_add(boundary, step);
        if !boundary.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
    }
    Ok(())
}

pub fn rank_eq(number: f64, values: &[f64], order: RankOrder) -> Result<f64, WorksheetErrorCode> {
    if values.is_empty() {
        return Err(WorksheetErrorCode::NA);
    }
    let matches = values.iter().filter(|value| **value == number).count();
    if matches == 0 {
        return Err(WorksheetErrorCode::NA);
    }

    let rank = match order {
        RankOrder::Descending => values.iter().filter(|value| **value > number).count() + 1,
        RankOrder::Ascending => values.iter().filter(|value| **value < number).count() + 1,
    };
    Ok(rank as f64)
}

pub fn rank_avg(number: f64, values: &[f64], order: RankOrder) -> Result<f64, WorksheetErrorCode> {
    let first = rank_eq(number, values, order)?;
    let matches = values.iter().filter(|value| **value == number).count() as f64;
    Ok(first + (matches - 1.0) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rank_eq_descending_basic_lane() {
        let values = vec![30.0, 20.0, 20.0, 10.0];
        let got = rank_eq(20.0, &values, RankOrder::Descending).unwrap();
        assert_eq!(got, 2.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rank_avg_descending_duplicate_lane() {
        let values = vec![30.0, 20.0, 20.0, 10.0];
        let got = rank_avg(20.0, &values, RankOrder::Descending).unwrap();
        assert_eq!(got, 2.5);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rank_eq_ascending_basic_lane() {
        let values = vec![30.0, 20.0, 20.0, 10.0];
        let got = rank_eq(20.0, &values, RankOrder::Ascending).unwrap();
        assert_eq!(got, 2.0);
    }
}
