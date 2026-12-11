use crate::value::WorksheetErrorCode;

/// ROUND(x, 3) as the worksheet function computes it: the catalogue's one ROUND path, with its
/// 15-digit x87 input staging and PC64 publication.
fn round_to_3_places(x: f64) -> f64 {
    crate::catalogue::rounding::round_in_kernel(x, 3.0).unwrap_or(x)
}

fn validate_finite(values: &[f64]) -> Result<(), WorksheetErrorCode> {
    if values.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

pub fn sln_kernel(cost: f64, salvage: f64, life: f64) -> Result<f64, WorksheetErrorCode> {
    validate_finite(&[cost, salvage, life])?;
    if life == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    // SLN admits either sign and every nonzero life. The observed quotient is
    // rounded through the existing extended-precision division substrate.
    // Preserve subnormal differences until division: only the published result
    // is flushed to positive zero (Excel 16.0 build 20430, CV2, W111 probes).
    let result = crate::ported::excel_numeric::excel_x87_div(crate::ported::excel_numeric::excel_x87_sub(cost, salvage), life);
    if !result.is_finite() {
        Err(WorksheetErrorCode::Num)
    } else if result.abs() < f64::MIN_POSITIVE {
        Ok(0.0)
    } else {
        Ok(result)
    }
}

pub fn syd_kernel(cost: f64, salvage: f64, life: f64, per: f64) -> Result<f64, WorksheetErrorCode> {
    validate_finite(&[cost, salvage, life, per])?;
    if salvage < 0.0 || life <= 0.0 || per <= 0.0 || (per > life && per - life >= f64::MIN_POSITIVE)
    {
        return Err(WorksheetErrorCode::Num);
    }
    // SYD admits negative cost. Its denominator publishes nonfinite/subnormal
    // values as zero; a zero denominator is DIV/0. Basis overflow remains NUM.
    // Keep (life + 1) - period in that order, including lost low bits for
    // large life. Selected store discriminators require x87 multiply/divide.
    let stage_or_zero = |value: f64| {
        if !value.is_finite() || value.abs() < f64::MIN_POSITIVE {
            0.0
        } else {
            value
        }
    };
    let life_plus_one = crate::ported::excel_numeric::excel_x87_add(life, 1.0);
    let denominator =
        stage_or_zero(crate::ported::excel_numeric::excel_x87_mul(life, life_plus_one) / 2.0);
    if denominator == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    let basis = publish_depreciation(crate::ported::excel_numeric::excel_x87_sub(cost, salvage))?;
    let remaining = crate::ported::excel_numeric::excel_x87_sub(life_plus_one, per);
    let numerator = crate::ported::excel_numeric::excel_x87_mul(basis, remaining);
    publish_depreciation(crate::ported::excel_numeric::excel_x87_div(
        numerator,
        denominator,
    ))
}

fn publish_depreciation(value: f64) -> Result<f64, WorksheetErrorCode> {
    if !value.is_finite() {
        Err(WorksheetErrorCode::Num)
    } else if value.abs() < f64::MIN_POSITIVE {
        Ok(0.0)
    } else {
        Ok(value)
    }
}

fn depreciation_integer_power(mut base: f64, mut exponent: u32) -> f64 {
    let mut product = 1.0;
    while exponent > 0 {
        if exponent & 1 != 0 {
            product = crate::ported::excel_numeric::excel_x87_mul(product, base);
        }
        exponent >>= 1;
        if exponent > 0 {
            base = crate::ported::excel_numeric::excel_x87_mul(base, base);
        }
    }
    product
}

fn db_rate(cost: f64, salvage: f64, life: f64) -> Result<f64, WorksheetErrorCode> {
    let ratio = crate::ported::excel_numeric::excel_x87_div(salvage, cost);
    // W111 ratio/power overflow and subnormal probes publish rate=1, rather
    // than propagating an intermediate numeric error. This is internal DB
    // arithmetic; the source Value2 inputs remain exactly as captured.
    let ratio = if !ratio.is_finite() || ratio.abs() < f64::MIN_POSITIVE {
        0.0
    } else {
        ratio
    };
    let exponent = crate::ported::excel_numeric::excel_x87_div(1.0, life);
    let integer_power = exponent.fract() == 0.0 && exponent < u32::MAX as f64;
    let power = if integer_power {
        // DB's integer dispatch is narrower than the worksheet POWER wrapper.
        let value = depreciation_integer_power(ratio, exponent as u32);
        if value.is_finite() { value } else { 0.0 }
    } else if ratio == 0.0 {
        0.0
    } else {
        // Above the unsigned-count sentinel, even exact integer exponents use
        // the positive power chain. Rate-half probes distinguish it from the
        // worksheet wrapper's wider repeated-multiplication integer branch.
        // A life of 2 is the x87 square root (excel_pow_positive). Otherwise, when life is tiny,
        // the chain's stored product overflows (either sign) and reads back as 0, as the
        // odd-last bond formulas' stored steps do: the power is 1 and the rate 0 (Excel
        // 16.0.20625: DB(360, s, DBL_MIN, 1, 1) is 0 for s <= 6.59 and s >= 36000, 302.5 at
        // s = 6.6, where the product is finite; lane fxc1, 2026-12-11).
        let product = crate::ported::excel_numeric::excel_x87_mul(
            exponent,
            crate::ported::excel_numeric::excel_log(ratio),
        );
        if exponent != 0.5 && product.is_infinite() {
            1.0
        } else {
            crate::ported::excel_numeric::excel_pow_positive(ratio, exponent)
        }
    };
    // An overflowing exp/log product reaches NaN in the internal power chain.
    // DB publishes a zero rate on that route, distinct from an ordinary power
    // overflow/error or an underflowed finite power (W111 extreme-life probes).
    if power.is_nan() {
        return Ok(0.0);
    }
    if power.is_infinite() {
        return Err(WorksheetErrorCode::Num);
    }
    let power = if power.abs() < f64::MIN_POSITIVE {
        0.0
    } else {
        power
    };
    // DB uses Excel decimal ROUND, including its 15-significant-digit input
    // staging, not binary (rate*1000+0.5).floor()/1000.
    Ok(round_to_3_places(1.0 - power))
}

pub fn db_kernel(
    cost: f64,
    salvage: f64,
    life: f64,
    period: f64,
    month: f64,
) -> Result<f64, WorksheetErrorCode> {
    validate_finite(&[cost, salvage, life, period, month])?;
    // The period is truncated and the month takes the tolerant floor of the date slots (live Excel,
    // dc-j9k.308), but life remains fractional. Original
    // positive periods below one still request the initial depreciation.
    let month = crate::ported::text_kernels::date_integer_floor(month);
    // The host first saturates a nonnegative count to u32, then interprets that
    // word as signed. W111 boundary probes distinguish this from an i32 cast:
    // 2^31 becomes MIN, while counts above u32::MAX become -1.
    let whole_period = (period as u32) as i32;
    let whole_life = (life as u32) as i32;
    if cost < 0.0
        || salvage < 0.0
        || life <= 0.0
        || period <= 0.0
        || month < 1.0
        || month > 12.0
        || i64::from(whole_period) > i64::from(whole_life) + if month < 12.0 { 1 } else { 0 }
    {
        return Err(WorksheetErrorCode::Num);
    }
    if cost == 0.0 {
        return Ok(0.0);
    }
    let rate = db_rate(cost, salvage, life)?;
    if rate == 0.0 {
        return Ok(0.0);
    }
    // These store boundaries are observed by W111 DB probes. Replacing the
    // book recurrence with cost minus a running total changes final bits.
    let mut dep = crate::ported::excel_numeric::excel_x87_mul(
        crate::ported::excel_numeric::excel_x87_mul(cost, rate),
        month / 12.0,
    );
    // Each depreciation amount is published before it changes the book.
    // A subnormal first/regular amount is zero even if subsequent negative-rate
    // growth could otherwise amplify that difference (W111 minimum-normal inputs).
    dep = publish_depreciation(dep)?;
    let mut book = crate::ported::excel_numeric::excel_x87_sub(cost, dep);
    let regular_periods = whole_period.min(whole_life).max(0) as usize;
    for p in 2..=regular_periods {
        dep = publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(book, rate))?;
        if dep == 0.0 {
            break;
        }
        book = crate::ported::excel_numeric::excel_x87_sub(book, dep);
        if book == 0.0 {
            if p < regular_periods {
                dep = 0.0;
            }
            break;
        }
        if !book.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
    }
    if month < 12.0 && i64::from(whole_period) == i64::from(whole_life) + 1 {
        // The final partial year's quotient and rate product are separate
        // published amounts too: later multiplication must not recover a
        // subnormal intermediate (W111 minimum-normal final-year probes).
        let quotient = publish_depreciation(book / 12.0)?;
        let product =
            publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(quotient, rate))?;
        dep = product * (12.0 - month);
    }
    publish_depreciation(dep)
}

fn declining_interval_depreciation(
    cost: f64,
    salvage: f64,
    life: f64,
    start_period: f64,
    end_period: f64,
    factor: f64,
    no_switch: bool,
) -> Result<f64, WorksheetErrorCode> {
    validate_finite(&[cost, salvage, life, start_period, end_period, factor])?;
    if cost < 0.0 || salvage < 0.0 || factor < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel 16.0.20625 (dc-j9k.527): a zero life with both periods zero divides by zero;
    // every other zero or negative life is #NUM!.
    if life == 0.0 && start_period == 0.0 && end_period == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    if life <= 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if start_period < 0.0 || end_period < start_period || end_period > life {
        return Err(WorksheetErrorCode::Num);
    }
    if no_switch {
        let mut year = start_period.floor();
        let mut total = 0.0;
        loop {
            let dep = ddb_period_depreciation(cost, salvage, life, year + 1.0, factor)?;
            // Excel evaluates the first annual charge for an empty interval. Equal
            // fractional endpoints proceed through the separate partial products.
            if year == end_period {
                break;
            }
            // Excel rounds these partial products separately, even when both
            // bounds lie in the same year. The final fraction is formed by
            // subtracting the unused tail from one; end-year loses observed
            // cancellation, including tiny negative intervals. The final year uses the same
            // annual amount, without rescaling it by the remaining year length.
            let final_fraction = 1.0 - ((year + 1.0) - end_period).max(0.0);
            // Both products pass through an extended-precision store. Their
            // separate rounding is visible when adjacent endpoints cancel.
            let final_part = publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(
                dep,
                final_fraction,
            ))?;
            let initial_part = publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(
                dep,
                (start_period - year).max(0.0),
            ))?;
            total = crate::ported::excel_numeric::excel_x87_add(total, crate::ported::excel_numeric::excel_x87_sub(final_part, initial_part));
            year += 1.0;
            if dep == 0.0 || year >= end_period {
                break;
            }
        }
        // The partial products publish subnormals as zero, but subtraction
        // of two normal products may return a nonzero subnormal Value2.
        return if total.is_finite() {
            Ok(total)
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }
    switched_interval_depreciation(cost, salvage, life, start_period, end_period, factor)
}

// W111 frozen switched-VDB graph: absolute stored period cursor and
// operation-specific numeric publication.
// The bounded evidence is retained in VDB_SWITCHED_GRAPH_RESEARCH.md. Large
// period progress remains a separate open lane; no iteration cap or invented
// worksheet error is imposed here.
fn switched_interval_depreciation(
    cost: f64,
    salvage: f64,
    life: f64,
    start_period: f64,
    end_period: f64,
    factor: f64,
) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{
        excel_x87_add as add, excel_x87_div as div, excel_x87_mul as mul, excel_x87_sub as sub,
    };
    // Exact neighboring probes pin an inclusive absolute 2^-1026 boundary.
    // This is a VDB switch rule, not a general numeric comparison policy.
    let switch_exceeds = |straight: f64, declining: f64| {
        straight > declining && straight - declining >= f64::MIN_POSITIVE / 16.0
    };
    let rate = publish_depreciation(div(factor, life))?;
    let initial_declining = publish_depreciation(mul(cost, rate))?;
    let initial_straight = publish_depreciation(div(cost - salvage, life))?;
    if cost >= salvage && switch_exceeds(initial_straight, initial_declining.min(cost - salvage)) {
        return publish_depreciation(mul(initial_straight, end_period - start_period));
    }
    let fraction = start_period - start_period.floor();
    let initial_amount = initial_declining.min(cost - salvage).max(0.0);
    let initial_part = publish_depreciation(mul(initial_amount, fraction))?;
    let mut book = sub(cost, initial_part);
    let mut remaining_life = life - fraction;
    let mut straight_line = None;
    let mut accumulate = |duration: f64, requested: bool| -> Result<f64, WorksheetErrorCode> {
        let mut total = 0.0;
        let mut cursor = start_period;
        let mut year = 0.0;
        loop {
            if if requested {
                cursor >= end_period
            } else {
                year >= duration
            } {
                break;
            }
            let declining = publish_depreciation(mul(book, rate))?;
            let available = book - salvage;
            let denominator = if declining > available {
                remaining_life.max(1.0)
            } else {
                remaining_life
            };
            let straight = match straight_line {
                Some(value) => value,
                None => publish_depreciation(div(available, denominator))?,
            };
            // Even clipping does not hide overflow of this remaining-life
            // division. A fixed straight-line amount does not waive it either.
            publish_depreciation(div(available, remaining_life))?;
            let amount = if straight_line.is_none() && declining > available {
                available
            } else if switch_exceeds(straight, declining.min(available)) {
                straight_line = Some(straight);
                straight
            } else {
                declining.min(available)
            };
            let remaining = if requested {
                end_period - cursor
            } else {
                duration - year
            };
            let take = if straight_line.is_some() {
                remaining
            } else {
                remaining.min(1.0)
            };
            // A whole clipped year preserves a subnormal amount. Fractional
            // products publish separately, so a blanket final flush is wrong.
            let part = if take == 1.0 {
                amount
            } else {
                publish_depreciation(mul(amount, take))?
            };
            total = add(total, part);
            // Excel 20625 stores the book subtraction through x87 in both
            // passes. A binary64 subtraction drifts over long intervals.
            book = sub(book, part);
            remaining_life -= take;
            // Use the already stored remaining length: cursor+1 can round
            // below end even when this subtraction has rounded to exactly one.
            if requested && remaining <= 1.0 {
                break;
            }
            cursor += 1.0;
            if straight_line.is_some() {
                break;
            }
            year += 1.0;
        }
        if !total.is_finite() {
            Err(WorksheetErrorCode::Num)
        } else {
            Ok(if total == 0.0 { 0.0 } else { total })
        }
    };
    accumulate(start_period.floor(), false)?;
    if start_period == end_period {
        // Excel 20625 still divides 0 / 0 with no life left when the book reaches
        // zero (dc-j9k.613), or reaches salvage with a stored rate of zero
        // (dc-j9k.764, dc-j9k.818). A factor that gives a subnormal rate also
        // takes the zero-rate path, and so does a declining amount book x rate that stores below
        // DBL_MIN (Excel 16.0.20625, lt2 dc-6hlvj: cost 0, salvage 0.5 with a factor below 2 DBL_MIN).
        let declining_flushes = publish_depreciation(mul(book, rate))? == 0.0;
        let exhausted = book == salvage && (salvage == 0.0 || rate == 0.0 || declining_flushes);
        if straight_line.is_none() && exhausted && remaining_life == 0.0 {
            return Err(WorksheetErrorCode::Div0);
        }
        return Ok(0.0);
    }
    accumulate(end_period - start_period, true)
}

pub fn ddb_kernel(
    cost: f64,
    salvage: f64,
    life: f64,
    period: f64,
    factor: f64,
) -> Result<f64, WorksheetErrorCode> {
    validate_finite(&[cost, salvage, life, period, factor])?;
    if cost < 0.0 || salvage < 0.0 || life <= 0.0 || period <= 0.0 || period > life || factor <= 0.0
    {
        return Err(WorksheetErrorCode::Num);
    }
    ddb_period_depreciation(cost, salvage, life, period, factor)
}

// Admitted DDB arithmetic is also VDB's no-switch annual amount. VDB permits
// a fractional final year, whose annual index can exceed the fractional life.
fn ddb_period_depreciation(
    cost: f64,
    salvage: f64,
    life: f64,
    period: f64,
    factor: f64,
) -> Result<f64, WorksheetErrorCode> {
    let rate = crate::ported::excel_numeric::excel_x87_div(factor, life);
    // DDB publishes its division stage before the cost product. A subnormal
    // rate is zero even if multiplication by cost could make it normal again.
    let rate = if rate.abs() < f64::MIN_POSITIVE {
        0.0
    } else {
        rate
    };
    // The financial power dispatch shares POWER's bounded integer substrate,
    // but its count sentinel is u32::MAX rather than the worksheet wrapper's
    // wider integer range (W111 large-period discriminator).
    let power = if period <= 1.0 {
        1.0
    } else {
        let base = crate::ported::excel_numeric::excel_x87_sub(1.0, rate).max(0.0);
        let exponent = period - 1.0;
        if exponent.fract() == 0.0 && exponent < u32::MAX as f64 {
            // Each accumulator product is rounded through the x87 store. The
            // ordinary POWER binary64 body differs on large integer periods.
            let value = depreciation_integer_power(base, exponent as u32);
            if value.abs() < f64::MIN_POSITIVE {
                0.0
            } else {
                value
            }
        } else if exponent >= u32::MAX as f64 && base != 0.0 {
            crate::ported::excel_numeric::excel_pow_positive(base, exponent)
        } else {
            crate::ported::power_fn::power_kernel(base, exponent)?
        }
    };
    let book = crate::ported::excel_numeric::excel_x87_mul(cost, power);
    let declining = crate::ported::excel_numeric::excel_x87_mul(book, rate);
    // Overflow is observable before salvage clipping, including cost<salvage.
    if !declining.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    publish_depreciation(declining.min(book - salvage).max(0.0))
}

pub fn vdb_kernel(
    cost: f64,
    salvage: f64,
    life: f64,
    start_period: f64,
    end_period: f64,
    factor: f64,
    no_switch: bool,
) -> Result<f64, WorksheetErrorCode> {
    declining_interval_depreciation(
        cost,
        salvage,
        life,
        start_period,
        end_period,
        factor,
        no_switch,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::value::{CalcArray, CalcValue, CoreValue, ExcelText};

    struct NoRefResolver;

    fn num(n: f64) -> CalcValue {
        CalcValue::number(n)
    }

    fn text(s: &str) -> CalcValue {
        CalcValue::text(ExcelText::from_utf16_code_units(s.encode_utf16().collect()))
    }

    /// Excel 16.0.20625 (dc-j9k.613, ww29 lx1): switched VDB with start == end divides 0/0 when the book
    /// is exhausted (salvage 0, factor 2, start == end == life up to 2); other equal-period calls give 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_salvage_zero_equal_periods_divides() {
        let vdb = |c: f64, s: f64, l: f64, a: f64, b: f64, f: f64, ns: bool| vdb_kernel(c, s, l, a, b, f, ns);
        for (c, l) in [(0.5, 1.0), (1000.0, 1.0), (0.0, 1.0), (0.5, 2.0), (0.5, 1.5)] {
            assert_eq!(vdb(c, 0.0, l, l, l, 2.0, false), Err(WorksheetErrorCode::Div0), "{c} {l}");
        }
        assert_eq!(vdb(0.5, 0.0, 1.0, 1.0, 1.0, 2.0, true), Ok(0.0));
        assert_eq!(vdb(0.5, 0.0, 1.0, 1.0, 1.0, 0.5, false), Ok(0.0));
        assert_eq!(vdb(1000.0, 100.0, 1.0, 1.0, 1.0, 2.0, false), Ok(0.0));
        assert_eq!(vdb(0.5, 0.1, 1.0, 1.0, 1.0, 2.0, false), Ok(0.0));
        assert_eq!(vdb(1000.0, 0.0, 10.0, 10.0, 10.0, 2.0, false), Ok(0.0));
        assert_eq!(vdb(0.5, 0.0, 1.0, 0.5, 0.5, 2.0, false), Ok(0.0));
    }

    /// Excel 16.0.20625 (fuzz dc-j9k.764, sweep record 00010688): cost 0 with salvage 0.5, life 1,
    /// start = end = 1, factor 0 is #DIV/0!, as the exhausted-book case with salvage 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_zero_cost_with_salvage_equal_periods_divides() {
        assert_eq!(vdb_kernel(0.0, 0.5, 1.0, 1.0, 1.0, 0.0, false), Err(WorksheetErrorCode::Div0));
    }

    /// Excel 16.0.20625 (dc-j9k.527): VDB with life 0 is #DIV/0! only when start and end are both 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_zero_life_divides_only_at_zero_periods() {
        let vdb = |c: f64, s: f64, l: f64, a: f64, b: f64, f: f64, ns: bool| vdb_kernel(c, s, l, a, b, f, ns);
        for ns in [false, true] {
            assert_eq!(vdb(10.0, 0.0, 0.0, 0.0, 0.0, 2.0, ns), Err(WorksheetErrorCode::Div0));
            assert_eq!(vdb(10.0, 5.0, 0.0, 0.0, 0.0, 0.0, ns), Err(WorksheetErrorCode::Div0));
            assert_eq!(vdb(10.0, 0.0, 0.0, 0.0, 1.0, 2.0, ns), Err(WorksheetErrorCode::Num));
            assert_eq!(vdb(10.0, 0.0, 0.0, 1.0, 1.0, 2.0, ns), Err(WorksheetErrorCode::Num));
            assert_eq!(vdb(10.0, 0.0, 0.0, 1.0, 0.0, 2.0, ns), Err(WorksheetErrorCode::Num));
            assert_eq!(vdb(10.0, 0.0, -1.0, 0.0, 0.0, 2.0, ns), Err(WorksheetErrorCode::Num));
            assert_eq!(vdb(-1.0, 0.0, 0.0, 0.0, 0.0, 2.0, ns), Err(WorksheetErrorCode::Num));
            assert_eq!(vdb(10.0, 0.0, 0.0, 0.0, 0.0, -1.0, ns), Err(WorksheetErrorCode::Num));
            assert_eq!(vdb(10.0, 0.0, 1e-300, 0.0, 0.0, 2.0, ns), Ok(0.0));
        }
        // The cluster's representative.
        assert_eq!(
            vdb_kernel(
                f64::from_bits(0x3fdd06538a08eeb2),
                f64::from_bits(0x403cd4a373a75222),
                0.0,
                0.0,
                0.0,
                0.0,
                false
            ),
            Err(WorksheetErrorCode::Div0)
        );
    }

    /// Excel 16.0.20625 (dc-j9k.738): the no-switch interval total adds each year's part on the
    /// x87 (staged sub, staged add), not in binary64.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_no_switch_total_is_staged_on_the_x87() {
        let rows: [([u64; 6], u64); 3] = [
            ([0x41c2e78bea4f98ac, 0x4072c00000000000, 0x40bf5ed864fd2cdd, 0x4028000000000000, 0x40ac59f709f7c5e7, 0x4054288c56da9b1f], 0x41c0bf98142d6adc),
            ([0x41c2e78bea4f98ac, 0x4072c00000000000, 0x40bf5ed864fd2cdd, 0x4027f9db22d0e560, 0x40ac59f709f7c5e7, 0x4054288c56da9b1f], 0x41c0c01dab15de10),
            ([0x41c2e78bea4f98ac, 0x4072bffffffffce0, 0x40bf5ed864fd2cdd, 0x4028000000000000, 0x40ac59f709f7c5e7, 0x4054288c56da9b1f], 0x41c0bf98142d6adc),
        ];
        for (a, want) in rows {
            let [c, s, l, p, q, f] = a.map(f64::from_bits);
            let got = vdb_kernel(c, s, l, p, q, f, true).unwrap();
            assert_eq!(got.to_bits(), want, "{a:x?}");
        }
    }

    /// SLN forms `cost - salvage` on the x87 (RN64, then stored RN53) before the division
    /// (dc-j9k.713, Excel 16.0.20625: 801 of 801 random rows, cost up to 2^54). Here the exact
    /// difference 2^53 - 1 + 0.49997 rounds to 2^53 - 0.5 at 64 bits, and the tie then goes to the even
    /// 2^53; the binary64 difference alone rounds down to 2^53 - 1 and the quotient ends one ulp low.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sln_difference_is_rounded_on_the_x87_first() {
        let bits = |c: u64, s: u64, l: u64| {
            sln_kernel(f64::from_bits(c), f64::from_bits(s), f64::from_bits(l)).unwrap().to_bits()
        };
        assert_eq!(bits(0x433fffffffffffff, 0xbfdffe5c91d14e3a, 0x408f400000000000), 0x42a0624dd2f1a9fc);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sln_and_syd_match_support_examples() {
        assert_eq!(sln_kernel(30000.0, 7500.0, 10.0), Ok(2250.0));
        match syd_kernel(30000.0, 7500.0, 10.0, 1.0).unwrap() {
            n => assert!((n - 4090.909090909091).abs() < 1.0e-9),
        }
        match syd_kernel(30000.0, 7500.0, 10.0, 10.0).unwrap() {
            n => assert!((n - 409.09090909090907).abs() < 1.0e-9),
        }
    }

    /// Excel 16.0.20625 (dc-vjsvs, fc14 Touchstone rows of dc-j9k.722): DB's rate is ROUND(1 - power, 3)
    /// through ROUND's 15-digit x87 staging and PC64 publication, not the exact decimal of the binary
    /// value. Salvage/cost far above 1 makes the rate huge, so the staging shows in the last bits.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn db_huge_ratio_rate_uses_excel_round_staging() {
        let rows: [([u64; 5], u64); 8] = [
        ([0x2909c898014c4892, 0x3fe11d699200251e, 0x4014000000000000, 0x3ff0000000000000, 0x4028000000000000], 0xad9b4976a9d20ad6),
        ([0x1113b864a777fc14, 0x3f922382e975cd79, 0x4028000000000000, 0x3ff0000000000000, 0x4028000000000000], 0x94f395586460f087),
        ([0x0c1e238832d56661, 0x40662df5e3372f08, 0x4028000000000000, 0x3ff0000000000000, 0x4028000000000000], 0x9078b445ce35c28c),
        ([0x2bfbee41a55755e5, 0x40270c8ec638b6d2, 0x4014000000000000, 0x3ff0000000000000, 0x4028000000000000], 0xb0045ea2899dd597),
        ([0x11b8298230a28a79, 0x3fccdb02e69cacdd, 0x4028000000000000, 0x3ff0000000000000, 0x4028000000000000], 0x95905ddaf69f089c),
        ([0x0345e108e061e6f8, 0x40123eb582cae191, 0x4028000000000000, 0x3ff0000000000000, 0x4028000000000000], 0x8856d4f17fdd7cf8),
        ([0x191a540b151aae03, 0x407a31c23e286f5e, 0x401c000000000000, 0x3ff0000000000000, 0x4028000000000000], 0x9eba4f228195e973),
        ([0x238317cf85406f9e, 0x3feefd5ee25dc93a, 0x401c000000000000, 0x3ff0000000000000, 0x4028000000000000], 0xa79288286f360c8b),
        ];
        for (args, excel) in rows {
            let a = args.map(f64::from_bits);
            let got = db_kernel(a[0], a[1], a[2], a[3], a[4]).map(f64::to_bits);
            assert_eq!(got.map(|b| format!("{b:016x}")), Ok(format!("{excel:016x}")), "{args:x?}");
        }
    }

    /// Live Excel (dc-j9k.308): DB's month takes the tolerant integer floor of the date slots
    /// (11.9999999 is 12, 11.999999 is 11).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn db_month_is_the_tolerant_floor() {
        let db = |month: f64| db_kernel(1000.0, 100.0, 5.0, 1.0, month).map(f64::to_bits);
        for month in [12.0, 11.9999999, 11.999999999999993, 12.5] {
            assert_eq!(db(month), Ok(0x4077100000000000), "month {month}");
        }
        for month in [11.0, 11.999999, 11.99999, 11.9999, 11.5] {
            assert_eq!(db(month), Ok(0x4075240000000000), "month {month}");
        }
        for month in [6.9999999, 6.99999999] {
            assert_eq!(db(month), Ok(0x406ae80000000000), "month {month}");
        }
        assert_eq!(db(6.999999), Ok(0x4067100000000000));
        assert_eq!(db(0.99999999), Ok(0x403ec00000000000));
        assert_eq!(db(0.9999), Err(WorksheetErrorCode::Num));
        // The cluster's representative.
        assert_eq!(
            db_kernel(
                f64::from_bits(0x3fe0000000000000),
                f64::from_bits(0x0010000000000000),
                f64::from_bits(0x3fe0000000000002),
                f64::from_bits(0x3fd0000000000000),
                f64::from_bits(0x4027fffffffffffc)
            )
            .map(f64::to_bits),
            Ok(0x3fe0000000000000)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn db_matches_support_examples() {
        assert!(
            (db_kernel(1_000_000.0, 100_000.0, 6.0, 1.0, 7.0).unwrap() - 186083.33333333334).abs()
                < 1.0e-9
        );
        assert!(
            (db_kernel(1_000_000.0, 100_000.0, 6.0, 2.0, 7.0).unwrap() - 259639.41666666666).abs()
                < 1.0e-9
        );
        assert!(
            (db_kernel(1_000_000.0, 100_000.0, 6.0, 7.0, 7.0).unwrap() - 15845.098473848071).abs()
                < 1.0e-9
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ddb_and_vdb_match_seeded_examples() {
        assert_eq!(ddb_kernel(2400.0, 300.0, 10.0, 1.0, 2.0), Ok(480.0));
        assert_eq!(ddb_kernel(2400.0, 300.0, 10.0, 2.0, 2.0), Ok(384.0));
        assert!(
            (vdb_kernel(2400.0, 300.0, 3650.0, 0.0, 1.0, 2.0, false).unwrap() - 1.3150684931506849)
                .abs()
                < 1.0e-12
        );
        assert!(
            (vdb_kernel(2400.0, 300.0, 120.0, 0.0, 1.0, 2.0, false).unwrap() - 40.0).abs()
                < 1.0e-12
        );
        assert!(
            vdb_kernel(2400.0, 300.0, 120.0, 6.0, 18.0, 2.0, false)
                .unwrap()
                .to_bits()
                == 0x4078_c4e5_981b_af06
        );
        assert!(
            (vdb_kernel(2400.0, 300.0, 120.0, 6.0, 18.0, 1.5, false).unwrap() - 311.8089366582341)
                .abs()
                < 1.0e-9
        );
        assert!(
            (vdb_kernel(2400.0, 300.0, 10.0, 0.0, 0.875, 1.5, false).unwrap() - 315.0).abs()
                < 1.0e-12
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn no_switch_flag_seed_lane_is_currently_equal() {
        let switched = vdb_kernel(2400.0, 300.0, 10.0, 6.0, 8.0, 2.0, false).unwrap();
        let pure_declining = vdb_kernel(2400.0, 300.0, 10.0, 6.0, 8.0, 2.0, true).unwrap();
        assert!((switched - pure_declining).abs() < 1.0e-12);
        assert_eq!(
            vdb_kernel(
                f64::from_bits(0x001b00b3c87c2144),
                f64::from_bits(0x0020fac6b213cb21),
                f64::from_bits(0x5613a18b0163bf88),
                0.0,
                900.0,
                f64::from_bits(0x402590a52fb5b809),
                false,
            ).unwrap().to_bits(),
            0x8006f4d99bab74fe
        );
    }
    /// Excel 16.0.20625 through Touchstone (lane fxc1, 2026-12-11). Life 2 takes the x87 square
    /// root, double rounded (fnb row: 0.464, where the correctly rounded root gives 0.463). A
    /// tiny life overflows the stored product, which reads back as 0: rate 0, DB 0 (9 fnb rows);
    /// a finite product (salvage 6.6) still depreciates.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn db_rate_power_is_the_x87_root_and_an_overflowed_product_is_a_zero_rate() {
        assert_eq!(db_kernel(1.0, 0.2878322500000005, 2.0, 1.0, 12.0), Ok(0.464));
        // Fuzz seed 20261214 (the log/exp chain is two units off in the 15th digit here).
        assert_eq!(db_kernel(0.01, 4.830671903771573e+170, 2.0, 1.0, 12.0), Ok(-2.19787895566875e+84));
        let tiny = f64::MIN_POSITIVE;
        assert_eq!(db_kernel(360.0, 1.0, tiny, 2.842170943040401e-14, 1.0), Ok(0.0));
        assert_eq!(db_kernel(360.0, 6.59, tiny, 1.0, 1.0), Ok(0.0));
        assert_eq!(db_kernel(360.0, 36000.0, tiny, 0.5, 1.0), Ok(0.0));
        assert_eq!(db_kernel(360.0, 6.6, tiny, 1.0, 1.0), Ok(302.5));
        assert_eq!(db_kernel(360.0, 3600.0, tiny, 1.0, 1.0), Err(WorksheetErrorCode::Num));
    }
}
