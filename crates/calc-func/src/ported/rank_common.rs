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
/// for an interpolation or an even MEDIAN, the lower of the two places): when the largest value is
/// past the double range (a NaN, sorted last), a place strictly between the first and the last is
/// #NUM! when the value just below it is a number above 10000. A value past the range there is no
/// number above 10000. Why 10000 is not known; these answers pin it, the same for both numbers past
/// the range and for 3 to 9 values in any order (Excel 16.0.20625, sweep280 stats r3 ov1 to ov7 and
/// r6 ovr6, agg12, B1 = ROUND(8E+307*2,-308), B2 = ROUND(2^1023*(2-2^-52),-307)):
/// `=MEDIAN(B1,10000,10000)` is 10000 and `=MEDIAN(B1,10000*(1-2^-53),10000*(1-2^-53))` its value,
/// `=MEDIAN(B1,10000*(1+2^-52),10000*(1+2^-52))` and `=MEDIAN(B2,10001,10001)` are #NUM!;
/// `=SMALL(VSTACK(B1,9000,2E+4,3E+4),2)` is 20000 and `..,3)` #NUM!; `=MEDIAN(B1,1,2E+4,3E+4,4E+4)`,
/// `=QUARTILE.EXC(VSTACK(B1,1,2E+4,3E+4,4E+4),2)`, `=AGGREGATE(14,6,VSTACK(B1,1,20000,30000),2)` and
/// `=AGGREGATE(12,6,B1:B3)` over 20000, 30000 are #NUM!; `=PERCENTILE(VSTACK(B1,1,2E+4,3E+4),0.5)`
/// is 25000 (its lower place has 1 below it) and `=MEDIAN(B1,10000,10000,10000.5)` 10000.25; the
/// first place (`=SMALL(VSTACK(B1,B1,10001),1)` 10001) and the last (`=LARGE(VSTACK(B1,2E+4,3E+4),1)`
/// B1) are given, and so is `=SMALL(VSTACK(1,B1,B1,B1),3)`, B1 below B1.
/// Not modelled: with DBL_MAX or the double below it as the largest value, Excel answers #NUM! at
/// such places for some values below them and not for others (`=SMALL(VSTACK(1E-307,A1,A1,1E+308),3)`
/// with A1 = DBL_MAX, sweep280 stats r6 fin1 to fin9); no rule found, ours gives the value there.
pub(crate) fn chosen_place(sorted: &[f64], place: usize) -> Result<(), WorksheetErrorCode> {
    let largest_past_range = sorted.last().is_some_and(|v| v.is_nan() && v.is_sign_positive());
    if largest_past_range && place > 0 && place + 1 < sorted.len() && sorted[place - 1] > 10000.0 {
        return Err(WorksheetErrorCode::Num);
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
