use super::*;

/// A running Product whose magnitude falls below a threshold becomes zero and stays zero (ww10 precision pivots,
/// Excel 16.0.20625: `1e-155 * 1e155` is 0 when the tiny factor comes first, 1 when it comes last). Excel's
/// threshold is not measured: its live results go down to 9.374999999999999e-11 (grand total of ProdF12), and a
/// product that ends at 1.2e-48 (M1 G7) is shown as 0. Both bounds are carried; a Product where they disagree
/// is refused rather than guessed.
const PRODUCT_LIVE_FLOOR: f64 = 9.374_999_999_999_999e-11;
const PRODUCT_DEAD_CEILING: f64 = 1.200_000_000_000_000_2e-48;
/// The lowest threshold flushes everything up to and including the dead ceiling.
const PRODUCT_LOW_THRESHOLD: f64 = f64::from_bits(PRODUCT_DEAD_CEILING.to_bits() + 1);

fn product_step(accumulated: Option<f64>, factor: f64, threshold: f64) -> f64 {
    let next = accumulated.map_or(factor, |a| a * factor);
    if next != 0.0 && next.abs() < threshold {
        0.0
    } else {
        next
    }
}

#[derive(Clone, Default)]
pub(super) struct Total {
    sum: f64,
    squares: f64,
    /// The product under the highest and the lowest flush threshold consistent with Excel's readings.
    product: f64,
    product_low: f64,
    product_overflowed: bool,
    unsafe_moment: bool,
    unsafe_integer_product: bool,
    extreme_factor: bool,
    has_zero: bool,
    numbers: u64,
    nonempty: u64,
    errors: u64,
    min: Option<f64>,
    max: Option<f64>,
    error: Option<WorksheetErrorCode>,
    /// What a calculated field gives here, whatever the function of the values is.
    calculated: Option<CalcValue>,
}
impl Total {
    pub(super) fn calculated(value: CalcValue) -> Self {
        Self { calculated: Some(value), ..Self::default() }
    }

    pub(super) fn push(&mut self, value: &PivotItem) -> Result<(), PivotIssue> {
        let value = item_value(value)?;
        match value.core_ref() {
            calc_value::CoreRef::Number(n) => {
                // Pivot Sum and Average keep the adjusted result of each source addition.
                self.sum = calc_fml::adjust_final_sum(self.sum, self.sum + n);
                let square = n * n;
                self.squares += square;
                let first = self.numbers == 0;
                self.product =
                    product_step((!first).then_some(self.product), n, PRODUCT_LIVE_FLOOR);
                self.product_low = product_step(
                    (!first).then_some(self.product_low),
                    n,
                    PRODUCT_LOW_THRESHOLD,
                );
                self.product_overflowed |= !self.product.is_finite();
                self.has_zero |= n == 0.0;
                self.extreme_factor |= n != 0.0 && !square.is_normal();
                self.unsafe_integer_product |= n.fract() != 0.0
                    || !self.product.is_finite()
                    || self.product.abs() > 9_007_199_254_740_992.0;
                self.unsafe_moment |=
                    !n.is_finite() || n.abs() > 67_108_864.0 || (n * 4.0).fract() != 0.0;
                self.numbers += 1;
                self.nonempty += 1;
                self.min = Some(self.min.map_or(n, |a| a.min(n)));
                self.max = Some(self.max.map_or(n, |a| a.max(n)));
            }
            calc_value::CoreRef::Error(e) => {
                self.nonempty += 1;
                self.errors += 1;
                self.error.get_or_insert(e);
            }
            calc_value::CoreRef::Text(_) | calc_value::CoreRef::Logical(_) => self.nonempty += 1,
            _ => {}
        }
        Ok(())
    }
    /// Variance and deviation come from the raw moments, as measured (M1 prec-all-functions, 13 groups, bit-exact:
    /// 0.1 and 1.1 inputs, tiny inputs, and overflow of the squares giving #NUM!). Product is admitted where
    /// Excel's unmeasured flush threshold does not change it.
    pub(super) fn supports(&self, kind: &str) -> bool {
        if !matches!(kind, "product" | "stdDev" | "stdDevp" | "var" | "varp")
            || self.error.is_some()
        {
            return true;
        }
        if kind == "product" {
            return self.product_determined();
        }
        let sample = matches!(kind, "stdDev" | "var");
        if self.numbers == 0 || (sample && self.numbers == 1) {
            return true;
        }
        let numerator = self.variance_numerator(sample);
        !numerator.is_finite() || numerator >= 0.0
    }
    /// Both flush thresholds give the same Product, so Excel's unmeasured threshold does not matter here.
    fn product_determined(&self) -> bool {
        self.numbers == 0
            || self.product_overflowed
            || self.product.to_bits() == self.product_low.to_bits()
    }
    fn variance_numerator(&self, sample: bool) -> f64 {
        let count = self.numbers as f64;
        let square_total = self.sum * self.sum;
        if sample {
            self.squares - square_total / count
        } else {
            count * self.squares - square_total
        }
    }
    pub(super) fn variance_overflows(&self, kind: &str) -> bool {
        let min_numbers = match kind {
            "var" | "stdDev" => 2,
            "varp" | "stdDevp" => 1,
            _ => return false,
        };
        self.numbers >= min_numbers
            && !self
                .variance_numerator(matches!(kind, "var" | "stdDev"))
                .is_finite()
    }
    pub(super) fn supports_variance(&self, kind: &str, allow_overflow: bool) -> bool {
        let sample = matches!(kind, "var" | "stdDev");
        if self.numbers == 0 || (sample && self.numbers == 1) {
            return true;
        }
        let numerator = self.variance_numerator(sample);
        if numerator.is_finite() {
            numerator >= 0.0
        } else {
            allow_overflow
        }
    }
    /// The captured calculated-item inputs are quarter units in this bounded range.
    pub(super) fn supports_calculated_inputs(&self) -> bool {
        !self.unsafe_moment
    }
    pub(super) fn is_empty(&self) -> bool {
        self.nonempty == 0
    }
    /// Every non-blank source value in the set is an error (ww15 and M8: a custom Count subtotal of
    /// such a set is that error, while a mixed set still counts).
    pub(super) fn only_errors(&self) -> bool {
        self.errors != 0 && self.errors == self.nonempty
    }
    pub(super) fn source_error(&self) -> Option<WorksheetErrorCode> {
        self.error
    }
    pub(super) fn supports_grouped_product(&self, kind: &str) -> bool {
        kind != "product" || self.error.is_some() || !self.unsafe_integer_product
    }
    pub(super) fn supports_ordered(&self, kind: &str) -> bool {
        if kind == "product" {
            return self.error.is_some() || self.product_determined();
        }
        self.supports(kind)
            || (self.numbers >= 2
                && !self.extreme_factor
                && self.sum.is_finite()
                && self.squares.is_finite()
                && self.squares - self.sum * self.sum / self.numbers as f64 >= 0.0)
    }
    pub(super) fn merge_ordered_row(&mut self, row: &Self) {
        self.sum += row.sum;
        self.squares += row.squares;
        self.extreme_factor |= row.extreme_factor;
        if row.numbers != 0 {
            let first = self.numbers == 0;
            self.product = product_step(
                (!first).then_some(self.product),
                row.product,
                PRODUCT_LIVE_FLOOR,
            );
            self.product_low = product_step(
                (!first).then_some(self.product_low),
                row.product_low,
                PRODUCT_LOW_THRESHOLD,
            );
            self.product_overflowed |= row.product_overflowed || !self.product.is_finite();
            self.has_zero |= row.has_zero;
        }
        self.numbers += row.numbers;
        self.nonempty += row.nonempty;
        self.errors += row.errors;
        self.error = self.error.or(row.error);
    }
    pub(super) fn result(&self, kind: &str) -> CalcValue {
        if let Some(value) = &self.calculated {
            return value.clone();
        }
        // UI28 P6, ww10 BlankOnly and M1 err-keys: an empty set has no displayed cell.
        if matches!(
            kind,
            "sum"
                | "count"
                | "countNums"
                | "average"
                | "product"
                | "stdDev"
                | "stdDevp"
                | "var"
                | "varp"
        ) && self.nonempty == 0
        {
            return CalcValue::empty();
        }
        if !matches!(kind, "count" | "countNums")
            && let Some(e) = self.error
        {
            return CalcValue::error(e);
        }
        let n = match kind {
            "count" => self.nonempty as f64,
            "countNums" => self.numbers as f64,
            "min" => self.min.unwrap_or(0.),
            "max" => self.max.unwrap_or(0.),
            "average" if self.numbers == 0 => return CalcValue::error(WorksheetErrorCode::Div0),
            "average" => self.sum / self.numbers as f64,
            "product" => {
                if self.product == 0.0 {
                    0.0
                } else {
                    self.product
                }
            }
            "stdDev" | "stdDevp" | "var" | "varp" => {
                let count = self.numbers as f64;
                let sample = matches!(kind, "stdDev" | "var");
                if count == 0.0 || (sample && count < 2.0) {
                    return CalcValue::error(WorksheetErrorCode::Div0);
                }
                let divisor = if sample { count - 1.0 } else { count * count };
                let variance = self.variance_numerator(sample) / divisor;
                if matches!(kind, "stdDev" | "stdDevp") {
                    variance.sqrt()
                } else {
                    variance
                }
            }
            _ => self.sum,
        };
        if n.is_finite() {
            CalcValue::number(n)
        } else {
            CalcValue::error(WorksheetErrorCode::Num)
        }
    }
}
