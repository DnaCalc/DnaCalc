use super::*;

#[derive(Default)]
pub(super) struct Total {
    sum: f64,
    squares: f64,
    product: f64,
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
}
impl Total {
    pub(super) fn push(&mut self, value: &PivotItem) -> Result<(), PivotIssue> {
        let value = item_value(value)?;
        match value.core_ref() {
            calc_value::CoreRef::Number(n) => {
                // Pivot Sum and Average keep the adjusted result of each source addition.
                self.sum = calc_fml::adjust_final_sum(self.sum, self.sum + n);
                let square = n * n;
                self.squares += square;
                self.product = if self.numbers == 0 {
                    n
                } else {
                    self.product * n
                };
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
    /// The captured formulas below are admitted only where quarter-unit inputs and the raw
    /// moments fit exactly in binary64. Other numeric inputs need more Excel measurements.
    pub(super) fn supports(&self, kind: &str) -> bool {
        if !matches!(kind, "product" | "stdDev" | "stdDevp" | "var" | "varp")
            || self.error.is_some()
        {
            return true;
        }
        if kind == "product" && self.product_overflowed {
            return true;
        }
        if self.numbers == 0 || self.unsafe_moment {
            return false;
        }
        if kind == "product" {
            return self.product.is_finite() && (self.product != 0.0 || self.has_zero);
        }
        let n = self.numbers as f64;
        if self.squares * 16.0 * n > 9_007_199_254_740_992.0 {
            return false;
        }
        let numerator = self.variance_numerator(matches!(kind, "stdDev" | "var"));
        numerator.is_finite() && numerator >= 0.0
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
        self.numbers >= 2
            && matches!(kind, "var" | "varp")
            && !self.variance_numerator(kind == "var").is_finite()
    }
    pub(super) fn supports_variance(&self, kind: &str, allow_overflow: bool) -> bool {
        let sample = kind == "var";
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
            // The overflow and underflow paths need their own Excel measurements (dc-8wp.10).
            return self.error.is_some()
                || (!self.extreme_factor
                    && !self.product_overflowed
                    && (self.product.is_normal() || (self.product == 0.0 && self.has_zero)));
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
            self.product = if self.numbers == 0 {
                row.product
            } else {
                self.product * row.product
            };
            self.product_overflowed |= row.product_overflowed || !self.product.is_finite();
            self.has_zero |= row.has_zero;
        }
        self.numbers += row.numbers;
        self.nonempty += row.nonempty;
        self.errors += row.errors;
        self.error = self.error.or(row.error);
    }
    pub(super) fn result(&self, kind: &str) -> CalcValue {
        // UI28 P6 and M1 err-keys: an empty set has no displayed sum or count cell.
        if matches!(kind, "sum" | "count" | "countNums" | "average") && self.nonempty == 0 {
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
            "product" => self.product,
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
