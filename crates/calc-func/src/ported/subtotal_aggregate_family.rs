use crate::value::WorksheetErrorCode;

/// The mean of an even count's middle pair `lower <= upper`, as MEDIAN and AGGREGATE(12) take it:
/// the difference stored from the x87 (rounded twice), halved (+0 below the normal range), and the
/// sum with `lower` stored from the x87. Excel 16.0.20625.20174 (jk1, dc-j9k.828): 1,586 of 1,586
/// pairs, 78 of them inside the difference's or the sum's double-rounding window, where a
/// binary64 difference and sum gave 0 of 78.
pub(crate) fn middle_pair_mean(lower: f64, upper: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_sub};
    let half = excel_x87_sub(upper, lower) / 2.0;
    excel_x87_add(lower, if half < f64::MIN_POSITIVE { 0.0 } else { half })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AggregateOperation {
    Average,
    Count,
    CountA,
    Max,
    Min,
    Product,
    StdevS,
    StdevP,
    Sum,
    VarS,
    VarP,
    Median,
    ModeSngl,
    Large,
    Small,
    PercentileInc,
    QuartileInc,
    PercentileExc,
    QuartileExc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AggregateFilterRules {
    ignore_nested_aggregate: bool,
    ignore_manual_hidden_rows: bool,
    ignore_filtered_rows: bool,
    ignore_errors: bool,
}
