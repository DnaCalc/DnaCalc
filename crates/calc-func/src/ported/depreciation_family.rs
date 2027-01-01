use calc_value::SameBits as _;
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

/// SLN and SYD take a number past the double range (the NaN it is stored as) as an ordinary
/// operand: their own checks on the life come first, and the arithmetic then carries the NaN to a
/// nonfinite result, #NUM! (Excel 16.0.20625, cfr2 B21, C2 = ROUND(8E+307*2,-308):
/// =SLN(C2,100,0) and =SYD(C2,100,1E+200,1) are #DIV/0!, =SLN(C2,100,10) is #NUM!).
pub fn sln_kernel(cost: f64, salvage: f64, life: f64) -> Result<f64, WorksheetErrorCode> {
    if life == 0.0 || life.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    // SLN admits either sign and every normal life. The observed quotient is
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

// Excel 20625 (dc-hlpbw): the depreciation domain check uses the high
// word of positive periods. The neighbours of 2^-1026 separate a zero
// period (#NUM!) from an admitted one. Division then flushes a subnormal
// divisor, even one whose high word was nonzero.
fn positive_period(x: f64) -> bool {
    x > 0.0 && crate::coerce::number_is_true(x)
}

/// A NaN life or period fails the period check; a NaN cost or salvage reaches the basis after the
/// denominator is judged (see [`sln_kernel`]).
pub fn syd_kernel(cost: f64, salvage: f64, life: f64, per: f64) -> Result<f64, WorksheetErrorCode> {
    if salvage < 0.0
        || !positive_period(life)
        || !positive_period(per)
        // The period is past the life when the excess is a positive period, its high word
        // nonzero, as for the periods themselves (sweep280 money r6 SYD2, Excel 16.0.20625, life
        // 2^-1021, cost 2^-1000: a period 2^-1026 - 2^-1073 past it is admitted, 4194304, one
        // 2^-1026 or 2^-1025 past it #NUM!, and so at life 3*2^-1022).
        || (per > life && positive_period(per - life))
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
    // cost - salvage is published before it is used: below the normal range it is 0
    // (SYD2: SYD(2^-1020*1.125,2^-1020,2^-1021,2^-1021) is 0, not 0.5).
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

/// The power DB and DDB raise their base to: POWER's own whole power for a whole exponent below 2^32
/// ([`crate::ported::power_fn::integer_power`]: repeated stored products, ten by its decimal scale,
/// which wraps through 32 bits, so 10^(2^32-2) is 0.01: Excel 16.0.20625, cfr2 S08,
/// DB(1,10,1/(2^32-2),0.5,12) is 0.99 and DB(1,10,1/(2^32-3),0.5,12) 0.999), otherwise the x87
/// chain `exp(y ln x)`, at y = 1/2 the x87 root stored as SQRT stores it
/// (DB(1,0.2878322500000005,2,1,12) is 0.464, from the double-rounded root 0.5365000000000004; lane
/// fxc1, 2026-12-11). Each product is [`stored`]: one
/// past the double range reads back as 0, so a whole power that overflows is 0 and a chain whose
/// product overflows is 1 (Excel 16.0.20625: DDB(1000,0,DBL_MAX,DBL_MAX,0.9*DBL_MAX) is 900, 0.1 to
/// the power DBL_MAX - 1 being 1, where 0.5*DBL_MAX, a finite product, gives 0 (sweep280 cfr2 T08a);
/// DB(360,s,DBL_MIN,1,1) is 0 for s <= 6.59 and s >= 36000 and 302.5 at s = 6.6, lane fxc1). The
/// logarithm of 0 is minus infinity, which is no overflow: the power of 0 is 0. An exponential past
/// the double range is the power's result, not a stored product: it stays infinite, and DB is
/// #NUM! (Excel 16.0.20625: DB(360,1000,1E-300,0.5,1) is #NUM!).
fn depreciation_power(base: f64, exponent: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_exp, excel_log, excel_sqrt_staged, excel_x87_mul};
    if exponent.fract() == 0.0 && exponent < u32::MAX as f64 {
        stored(crate::ported::power_fn::integer_power(base, exponent as u32))
    } else if base == 0.0 {
        0.0
    } else if exponent == 0.5 {
        excel_sqrt_staged(base)
    } else {
        excel_exp(stored(excel_x87_mul(exponent, excel_log(base))))
    }
}

/// DB's rate, `1 - (salvage / cost)^(1 / life)` rounded to three places.
///
/// Two rules of storing cover every overflow on the way. A stored quotient or product reads back
/// as 0 below the normal range and past the double range, and past the range it raises the
/// overflow status; a result DB gives past the range (the power, a charge, a book) is #NUM!. The
/// ratio and the exponent are stored quotients, and so are the products inside
/// [`depreciation_power`] (sweep280 DB2/DB3, Excel 16.0.20625, 78 calls: a ratio that overflowed,
/// is subnormal or is 0 has power 0 and rate 1 on each route of the power, a whole exponent, the
/// root and the chain: DB(1E-300,1E+10,1,1,12), DB(1E-300,1E+10,2,1,12) and
/// DB(1E-300,1E+10,3,1,12) are 1E-300, DB(1E-300,1E+10,0.5,0.5,6) is 5E-301, cfr2 rel-B04-7 and
/// flag-65; DB(1E+10,1E-300,4.4E+307,0.5,6)).
///
/// The power lowers the status as it works, and the status still raised after it makes DB #NUM!.
/// A power to the exponent 0, the exponent of a life past 4.4945E+307, is 1 without working, so
/// it leaves a ratio's overflow raised: DB(1E-300,1E+10,4.5E+307,0.5,6) is #NUM!, where a ratio
/// that is truly 0 gives power 1 and rate 0 (DB(1000,0,4.5E+307,0.5,6) is 0) and a normal
/// exponent lowers it (DB(1E-300,1E+10,4.4E+307,0.5,6) is 2.5E-301).
fn db_rate(cost: f64, salvage: f64, life: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{excel_x87_div, excel_x87_sub};
    let quotient = excel_x87_div(salvage, cost);
    let raised = !quotient.is_finite();
    let ratio = stored(quotient);
    let exponent = stored(excel_x87_div(1.0, life));
    let power = depreciation_power(ratio, exponent);
    // The power lowers the status as it works; x^0 is 1 without working.
    let still_raised = raised && exponent == 0.0;
    if still_raised || power.is_infinite() {
        return Err(WorksheetErrorCode::Num);
    }
    // DB uses Excel decimal ROUND, including its 15-significant-digit input
    // staging, not binary (rate*1000+0.5).floor()/1000.
    Ok(round_to_3_places(excel_x87_sub(1.0, stored(power))))
}

/// A quotient or product as DB and DDB store it on the way: 0 below the normal range and past
/// the double range (see [`db_rate`]).
fn stored(value: f64) -> f64 {
    if value.is_finite() && value.abs() >= f64::MIN_POSITIVE { value } else { 0.0 }
}

pub fn db_kernel(
    cost: f64,
    salvage: f64,
    life: f64,
    period: f64,
    month: f64,
) -> Result<f64, WorksheetErrorCode> {
    // A salvage past the double range (a NaN) is no error: its ratio to the cost is stored as 0, so
    // the rate is 1 (Excel 16.0.20729, engine cases ms-dep-first and -months:
    // DB(100,ROUND(8E+307*2,-308),5,1) is 100, with month 6 it is 50 and then 50).
    validate_finite(&[cost, life, period, month])?;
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
        || !positive_period(life)
        || !positive_period(period)
        || month < 1.0
        || month > 12.0
        || i64::from(whole_period) > i64::from(whole_life) + if month < 12.0 { 1 } else { 0 }
    {
        return Err(WorksheetErrorCode::Num);
    }
    if life.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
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
    // Every book value formed, the first one too and whether or not a later period reads it, is
    // #NUM! past the double range (Excel 16.0.20625, cfr2 S08: DB(2^1023,1.5*2^1023,0.5,0.5,12),
    // whose first charge -1.25*2^1023 leaves a book past the largest double, and
    // DB(1.25*2^1023,DBL_MAX,2,2,12), whose second does, are both #NUM!).
    let next_book = |book: f64, dep: f64| {
        let next = crate::ported::excel_numeric::excel_x87_sub(book, dep);
        if next.is_finite() { Ok(next) } else { Err(WorksheetErrorCode::Num) }
    };
    let mut book = next_book(cost, dep)?;
    let regular_periods = whole_period.min(whole_life).max(0) as usize;
    for p in 2..=regular_periods {
        dep = publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(book, rate))?;
        if dep == 0.0 {
            break;
        }
        book = next_book(book, dep)?;
        if book == 0.0 {
            if p < regular_periods {
                dep = 0.0;
            }
            break;
        }
    }
    if month < 12.0 && i64::from(whole_period) == i64::from(whole_life) + 1 {
        // The final partial year's quotient and rate product are separate
        // published amounts too: later multiplication must not recover a
        // subnormal intermediate (W111 minimum-normal final-year probes).
        let quotient = publish_depreciation(crate::ported::excel_numeric::excel_x87_div(book, 12.0))?;
        let product =
            publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(quotient, rate))?;
        dep = crate::ported::excel_numeric::excel_x87_mul(product, 12.0 - month);
    }
    publish_depreciation(dep)
}

/// Why a VDB call has no answer: a worksheet error, or a walk over the periods that Excel does not
/// finish, refused as not modelled at the period argument that drives it (dc-y4ahp).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VdbStop {
    Error(WorksheetErrorCode),
    Endless { argument: usize },
}

impl From<WorksheetErrorCode> for VdbStop {
    fn from(code: WorksheetErrorCode) -> Self {
        VdbStop::Error(code)
    }
}

/// Periods a switched VDB walk takes one at a time before the call is refused (dc-y4ahp). Excel
/// walks one period at a time, about 2e7 a second (16.0.20625 through Touchstone: 1e7 periods in
/// 0.5 s, 1e8 past the worker's deadline), so a longer walk keeps Excel busy for seconds to years:
/// VDB(1, 0, 2^52, 1e-200, 2^52) walks 2^51 periods before its switch. Periods walked at once
/// (below) do not count.
const SWITCHED_WALK_BUDGET: u64 = 1 << 27;
/// The same for the no-switch walk, whose years each raise 1 - rate to a power (Excel 16.0.20625:
/// 1e6 years in 0.6 s, 1e7 past the worker's deadline).
const NO_SWITCH_WALK_BUDGET: u64 = 1 << 24;

/// Whether a no-switch walk from `year` to `end_period` meets the budget before it ends: more years are left than
/// the budget, and the charge, which never rises from one year to the next, is not yet zero after them.
fn yearly_walk_passes_budget(cost: f64, salvage: f64, life: f64, year: f64, end_period: f64, factor: f64) -> bool {
    let last = year + NO_SWITCH_WALK_BUDGET as f64 + 2.0;
    last < end_period && ddb_period_depreciation(cost, salvage, life, last + 1.0, factor).is_ok_and(|charge| charge != 0.0)
}

/// Whether a switched walk meets the budget before it ends, switches or clips. The book after `n` periods is at
/// least `book * (1 - rate)^n`. If the charge on that book still moves the book, exceeds the straight line of the
/// largest amount and the shortest life there can be, and is available, nothing but the budget stops the walk. The
/// margin of a millionth is far above what the rounding of so many stores adds up to.
fn period_walk_passes_budget(book: f64, salvage: f64, rate: f64, remaining_life: f64, remaining: f64) -> bool {
    const MARGIN: f64 = 1e-6;
    let n = SWITCHED_WALK_BUDGET as f64 + 2.0;
    if !(remaining > n + 1.0 && remaining_life > n + 1.0 && rate > 0.0 && rate < 1.0) {
        return false;
    }
    let least_book = book * libm::exp(n * libm::log1p(-rate)) * (1.0 - MARGIN);
    let least_charge = least_book * rate * (1.0 - MARGIN);
    let straight = (book - salvage) / (remaining_life - n) * (1.0 + MARGIN);
    least_charge > book * 2.0 * f64::EPSILON
        && least_charge > straight
        && least_charge > f64::MIN_POSITIVE
        && least_book - salvage > book * rate * (1.0 + MARGIN)
}

const TWO_53: f64 = 9_007_199_254_740_992.0;
/// No bound: the quantities a bound depends on no longer change.
const UNBOUNDED: u64 = u64::MAX;

/// The count of leading `k` in `0..limit` for which `holds(k)`, where `holds` is true on a leading
/// run only. With no limit, `holds` must not depend on `k`.
fn leading(limit: u64, holds: impl Fn(u64) -> bool) -> u64 {
    if limit == 0 || !holds(0) {
        return 0;
    }
    if limit == UNBOUNDED {
        return UNBOUNDED;
    }
    let (mut yes, mut no) = (0, limit);
    while no - yes > 1 {
        let middle = yes + (no - yes) / 2;
        if holds(middle) {
            yes = middle;
        } else {
            no = middle;
        }
    }
    yes + 1
}

/// The count of `k` from 0 for which `x + k`, reached by adding 1 at a time, is exact: up to the top
/// of `x`'s binade below 2^53. [`UNBOUNDED`] when adding 1 leaves `x` as it is.
fn exact_steps_up(x: f64) -> u64 {
    if x + 1.0 == x {
        UNBOUNDED
    } else if !(0.0..TWO_53).contains(&x) {
        0
    } else if x == 0.0 {
        TWO_53 as u64
    } else {
        let top = f64::from_bits(((x.to_bits() >> 52) + 1) << 52);
        (top - x).ceil() as u64
    }
}

/// The count of `k` from 0 for which `x - k`, reached by subtracting 1 at a time, is exact and at
/// least 2. [`UNBOUNDED`] when subtracting 1 leaves `x` as it is.
fn exact_steps_down_to_two(x: f64) -> u64 {
    if x - 1.0 == x {
        UNBOUNDED
    } else if !(2.0..TWO_53).contains(&x) {
        0
    } else {
        (x - 2.0).floor() as u64 + 1
    }
}

/// `total` after `count` more x87 additions of the same `part`, exactly as adding them one at a
/// time leaves it (dc-y4ahp). Within a binade the stored sum moves by a step that depends only on
/// the total's last bit, so two additions that move it by an even number of units repeat; such
/// pairs are applied at once while the total stays in its binade.
fn repeat_x87_add(mut total: f64, part: f64, mut count: u64) -> f64 {
    use crate::ported::excel_numeric::excel_x87_add as add;
    const FRACTION: u64 = (1 << 52) - 1;
    while count > 0 {
        let next = add(total, part);
        count -= 1;
        if next == total {
            // Every later addition leaves it as it is too.
            return total;
        }
        total = next;
        if count < 4 || !total.is_normal() {
            continue;
        }
        let after_two = add(add(total, part), part);
        let (from, to) = (total.to_bits(), after_two.to_bits());
        let head = from & !FRACTION;
        if !after_two.is_normal() || to & !FRACTION != head {
            continue;
        }
        // Fraction fields, in units of the binade's last place.
        let (start, end) = ((from & FRACTION) as i64, (to & FRACTION) as i64);
        let pair = end - start;
        if pair == 0 {
            // Adding the part now leaves the total as it is.
            return total;
        }
        if pair % 2 != 0 {
            continue;
        }
        // A falling total stops one unit above the binade's foot: the step that would land on
        // it rounds in the finer binade below.
        let room = if pair > 0 { FRACTION as i64 - start } else { start - 1 };
        let pairs = (room / pair.abs()).min((count / 2) as i64);
        if pairs < 2 {
            continue;
        }
        total = f64::from_bits(head | (start + pairs * pair) as u64);
        count -= 2 * pairs as u64;
    }
    total
}

/// The coming periods of a switched walk that repeat the one just walked, whose book stayed as it
/// was (dc-y4ahp). Each takes the same part while a whole period remains before `limit`, the
/// remaining life (at least 2) counts down exactly and `switches` (of the remaining life; monotone,
/// rising as the life falls when `available_nonnegative`) stays false. Returns their count and the
/// position and remaining life after them, or `None` when the walk never ends: the position and
/// the remaining life no longer move and no switch or end comes.
fn repeated_periods(
    position: f64,
    limit: f64,
    remaining_life: f64,
    available_nonnegative: bool,
    switches: impl Fn(f64) -> bool,
) -> Option<(u64, f64, f64)> {
    use crate::ported::excel_numeric::{excel_x87_add as add, excel_x87_sub as sub};
    let up = exact_steps_up(position);
    let down = exact_steps_down_to_two(remaining_life);
    let position_at = |k: u64| if up == UNBOUNDED { position } else { position + k as f64 };
    let life_at = |k: u64| if down == UNBOUNDED { remaining_life } else { remaining_life - k as f64 };
    let periods = leading(up.min(down), |k| sub(limit, position_at(k)) > 1.0);
    let periods = if available_nonnegative {
        leading(periods, |k| !switches(life_at(k)))
    } else if periods > 0 && switches(life_at(0)) {
        // With a negative amount available the straight-line amount only falls as the life does.
        0
    } else {
        periods
    };
    match periods {
        UNBOUNDED => None,
        0 => Some((0, position, remaining_life)),
        n => Some((
            n,
            if up == UNBOUNDED { position } else { add(position_at(n - 1), 1.0) },
            if down == UNBOUNDED { remaining_life } else { life_at(n - 1) - 1.0 },
        )),
    }
}

/// The coming whole years of a no-switch walk with a constant charge, from the whole number `year`,
/// that end before the year before `end_period` (dc-y4ahp), or `None` when the year no longer
/// moves (past 2^53) and never reaches the end.
fn repeated_whole_years(year: f64, end_period: f64) -> Option<u64> {
    if year + 1.0 == year {
        return if year + 1.0 < end_period { None } else { Some(0) };
    }
    if !(0.0..TWO_53).contains(&year) {
        return Some(0);
    }
    Some(leading((TWO_53 - year) as u64, |k| (year + k as f64) + 1.0 < end_period))
}

/// VDB's walk over the periods from `start_period` to `end_period`. With `skip`, the periods that
/// repeat one charge are added at once, exactly as one at a time (dc-y4ahp); without it every
/// period is walked, which the tests compare with.
fn declining_interval_depreciation(
    cost: f64,
    salvage: f64,
    life: f64,
    start_period: f64,
    end_period: f64,
    factor: f64,
    no_switch: bool,
    skip: bool,
) -> Result<f64, VdbStop> {
    validate_finite(&[cost, salvage, life, start_period, end_period, factor])?;
    if cost < 0.0 || salvage < 0.0 || factor < 0.0 {
        return Err(WorksheetErrorCode::Num.into());
    }
    // Excel 16.0.20625 (dc-j9k.527): a zero life with both periods zero divides by zero;
    // every other zero or negative life is #NUM!.
    if life == 0.0 && start_period == 0.0 && end_period == 0.0 {
        return Err(WorksheetErrorCode::Div0.into());
    }
    if life <= 0.0 {
        return Err(WorksheetErrorCode::Num.into());
    }
    if start_period < 0.0 || end_period < start_period || end_period > life {
        return Err(WorksheetErrorCode::Num.into());
    }
    if no_switch {
        // With a base 1 - rate of exactly 1, every year's charge is the first year's (dc-y4ahp).
        let constant_charge = ddb_rate_and_base(factor, life).1 == 1.0;
        let mut year = start_period.floor();
        if skip && !constant_charge && yearly_walk_passes_budget(cost, salvage, life, year, end_period, factor) {
            return Err(VdbStop::Endless { argument: 4 });
        }
        let mut total = 0.0;
        let mut walked: u64 = 0;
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
            let unused = crate::ported::excel_numeric::excel_x87_sub(year + 1.0, end_period);
            let final_fraction = 1.0 - unused.larger(0.0);
            // Both products pass through an extended-precision store. Their
            // separate rounding is visible when adjacent endpoints cancel.
            // A whole year before the last keeps an amount below the normal range (Excel 16.0.20729, engine cases
            // ms-dep-endpoint, -split and -second: `=VDB(1.5*2^-1022,2^-1022,2,0,2,2,TRUE)` is 2^-1023 and 0 to
            // period 1), as it does with the switch.
            let final_part = if final_fraction == 1.0 && year + 1.0 < end_period {
                dep
            } else {
                publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(dep, final_fraction))?
            };
            let initial_part = publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(
                dep,
                (start_period - year).larger(0.0),
            ))?;
            let part = crate::ported::excel_numeric::excel_x87_sub(final_part, initial_part);
            total = crate::ported::excel_numeric::excel_x87_add(total, part);
            let whole_year = final_fraction == 1.0 && initial_part == 0.0;
            year += 1.0;
            if dep == 0.0 || year >= end_period {
                break;
            }
            // Excel walks one year at a time (16.0.20625: 1e6 years in 0.6 s). A year whose charge
            // repeats in every later year adds the same part until the year before the end; those
            // years are added at once, exactly as one at a time.
            let mut jumped = false;
            if skip && constant_charge && whole_year && year >= start_period {
                match repeated_whole_years(year, end_period) {
                    Some(0) => {}
                    Some(years) => {
                        total = repeat_x87_add(total, part, years);
                        year += years as f64;
                        jumped = true;
                    }
                    None => return Err(VdbStop::Endless { argument: 4 }),
                }
            }
            if !jumped {
                walked += 1;
                if walked > NO_SWITCH_WALK_BUDGET {
                    return Err(VdbStop::Endless { argument: 4 });
                }
            }
        }
        // The partial products publish subnormals as zero, but subtraction
        // of two normal products may return a nonzero subnormal Value2.
        return if total.is_finite() {
            Ok(total)
        } else {
            Err(WorksheetErrorCode::Num.into())
        };
    }
    switched_interval_depreciation(cost, salvage, life, start_period, end_period, factor, skip)
}

// W111 frozen switched-VDB graph: absolute stored period cursor and
// operation-specific numeric publication.
// The bounded evidence is retained in VDB_SWITCHED_GRAPH_RESEARCH.md. Repeated
// periods are walked at once; a walk past the budget is refused, never given an
// invented worksheet error (dc-y4ahp).
fn switched_interval_depreciation(
    cost: f64,
    salvage: f64,
    life: f64,
    start_period: f64,
    end_period: f64,
    factor: f64,
    skip: bool,
) -> Result<f64, VdbStop> {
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
    // Excel 20625 stores the available amount and period differences through
    // x87 before dividing or scaling. This matters even on an immediate switch
    // over a huge life when the subtrahend is near half a binary64 unit.
    let initial_available = sub(cost, salvage);
    let initial_straight = publish_depreciation(div(initial_available, life))?;
    if cost >= salvage && switch_exceeds(initial_straight, initial_declining.smaller(initial_available)) {
        return Ok(publish_depreciation(mul(initial_straight, sub(end_period, start_period)))?);
    }
    let fraction = start_period - start_period.floor();
    let initial_amount = initial_declining.smaller(initial_available).larger(0.0);
    let initial_part = publish_depreciation(mul(initial_amount, fraction))?;
    let mut book = sub(cost, initial_part);
    let mut remaining_life = sub(life, fraction);
    let mut straight_line = None;
    // Periods walked one at a time in both passes (dc-y4ahp).
    let mut walked: u64 = 0;
    let mut accumulate = |duration: f64, requested: bool| -> Result<f64, VdbStop> {
        // The requested pass moves a cursor from the start period to the end period; the pass
        // before it counts the whole years before the start.
        let (limit, argument) = if requested { (end_period, 4) } else { (duration, 3) };
        let mut total = 0.0;
        let mut position = if requested { start_period } else { 0.0 };
        if skip && straight_line.is_none() && period_walk_passes_budget(book, salvage, rate, remaining_life, sub(limit, position)) {
            return Err(VdbStop::Endless { argument });
        }
        loop {
            if position >= limit {
                break;
            }
            let declining = publish_depreciation(mul(book, rate))?;
            let available = sub(book, salvage);
            // Even clipping does not hide overflow of this remaining-life
            // division. A fixed straight-line amount does not waive it either.
            let quotient = publish_depreciation(div(available, remaining_life))?;
            let straight = straight_line.unwrap_or(quotient);
            let amount = if straight_line.is_none() && declining > available {
                available
            } else if switch_exceeds(straight, declining.smaller(available)) {
                straight_line = Some(straight);
                straight
            } else {
                declining.smaller(available)
            };
            let remaining = sub(limit, position);
            let take = if straight_line.is_some() {
                remaining
            } else {
                remaining.smaller(1.0)
            };
            // A whole clipped year before the last preserves a subnormal amount (Excel 16.0.20729, engine cases
            // ms-dep-endpoint and -second: 2^-1023 past period 1 and 0 up to it). Fractional
            // products publish separately, so a blanket final flush is wrong.
            let part = if take == 1.0 && !(requested && remaining <= 1.0) {
                amount
            } else {
                publish_depreciation(mul(amount, take))?
            };
            total = add(total, part);
            // Excel 20625 stores the book subtraction through x87 in both
            // passes. A binary64 subtraction drifts over long intervals.
            let previous_book = book;
            book = sub(book, part);
            remaining_life -= take;
            // Use the already stored remaining length: cursor+1 can round
            // below end even when this subtraction has rounded to exactly one.
            if requested && remaining <= 1.0 {
                break;
            }
            position = add(position, 1.0);
            if straight_line.is_some() {
                break;
            }
            // Excel walks one period at a time (16.0.20625: 1e7 periods in 0.5 s). A period that
            // left the book as it was is repeated by the periods after it until one of them
            // switches, reaches the end or meets the life's last two periods; those are walked at
            // once, exactly as one at a time.
            let mut jumped = false;
            if skip && take == 1.0 && book.to_bits() == previous_book.to_bits() {
                // Only the straight-line amount changes, with the remaining life.
                let switches = |remaining_life: f64| {
                    declining <= available
                        && match publish_depreciation(div(available, remaining_life)) {
                            Ok(straight) => switch_exceeds(straight, declining.smaller(available)),
                            Err(_) => true,
                        }
                };
                match repeated_periods(position, limit, remaining_life, available >= 0.0, switches) {
                    Some((0, _, _)) => {}
                    Some((periods, next_position, next_life)) => {
                        total = repeat_x87_add(total, part, periods);
                        position = next_position;
                        remaining_life = next_life;
                        jumped = true;
                    }
                    None => return Err(VdbStop::Endless { argument }),
                }
            }
            if !jumped {
                walked += 1;
                if walked > SWITCHED_WALK_BUDGET {
                    return Err(VdbStop::Endless { argument });
                }
            }
        }
        if !total.is_finite() {
            Err(WorksheetErrorCode::Num.into())
        } else {
            Ok(if total == 0.0 { 0.0 } else { total })
        }
    };
    accumulate(start_period.floor(), false)?;
    if start_period == end_period {
        // An empty interval makes the next period's choice and charges nothing. Before the switch, a
        // declining amount book x rate that does not exceed what is available (one below the normal
        // range is 0; one past the double range is no amount and does not clip) needs the straight
        // line available / remaining life, and with no life left that divides by zero: #DIV/0!. A
        // declining amount past the double range is then #NUM!. Excel 16.0.20625: the book at
        // salvage 0 (dc-j9k.613) or a rate of 0 (dc-j9k.764, dc-j9k.818) or one that stores below
        // DBL_MIN (dc-6hlvj) are #DIV/0!, as VDB(0,1E-300,1,1,1,1E-10,FALSE), VDB(B1,0,1,1,1,1,FALSE)
        // and VDB(0,1E+300,1,1,1,1E+20,FALSE) are, while VDB(0,1E-300,1,1,1,1E-5,FALSE) clips and is 0
        // and VDB(0,1E+300,2,1,1,1E+20,FALSE), with a period of life left, is #NUM! (sweep280 cfr2
        // T08a, money r6 VDB1).
        let declining = mul(book, rate);
        let available = sub(book, salvage);
        let clips = declining.is_finite() && publish_depreciation(declining)? > available;
        if straight_line.is_none() && !clips && remaining_life == 0.0 {
            return Err(WorksheetErrorCode::Div0.into());
        }
        publish_depreciation(declining)?;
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
    if cost < 0.0 || salvage < 0.0 || !positive_period(life) || !positive_period(period) || period > life || factor <= 0.0
    {
        return Err(WorksheetErrorCode::Num);
    }
    if life.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    ddb_period_depreciation(cost, salvage, life, period, factor)
}

// Admitted DDB arithmetic is also VDB's no-switch annual amount. VDB permits
// a fractional final year, whose annual index can exceed the fractional life.
/// DDB's rate and the base `1 - rate` it raises to the period.
fn ddb_rate_and_base(factor: f64, life: f64) -> (f64, f64) {
    let rate = crate::ported::excel_numeric::excel_x87_div(factor, life);
    // DDB publishes its division stage before the cost product. A subnormal
    // rate is zero even if multiplication by cost could make it normal again.
    let rate = if rate.abs() < f64::MIN_POSITIVE {
        0.0
    } else {
        rate
    };
    (rate, crate::ported::excel_numeric::excel_x87_sub(1.0, rate).larger(0.0))
}

fn ddb_period_depreciation(
    cost: f64,
    salvage: f64,
    life: f64,
    period: f64,
    factor: f64,
) -> Result<f64, WorksheetErrorCode> {
    let (rate, base) = ddb_rate_and_base(factor, life);
    // The base to the elapsed periods, below the normal range 0.
    let power = if period <= 1.0 {
        1.0
    } else {
        let power = depreciation_power(base, period - 1.0);
        if power.abs() < f64::MIN_POSITIVE { 0.0 } else { power }
    };
    // The book is stored below the normal range as 0: `=DDB(2^-1022,0,8,6,4)` (Excel 16.0.20729, engine cases
    // ms-dep-sixth, -fraction and -threshold).
    let book = crate::ported::excel_numeric::excel_x87_mul(cost, power);
    let book = if book.abs() < f64::MIN_POSITIVE { 0.0 } else { book };
    // The product underflows or overflows before salvage clipping. The
    // subtraction can still return a subnormal. A positive remainder below
    // 2^-1026 compares as zero and wins even a tie with a zero charge.
    let declining = publish_depreciation(crate::ported::excel_numeric::excel_x87_mul(book, rate))?;
    let available = crate::ported::excel_numeric::excel_x87_sub(book, salvage);
    if crate::catalogue::excel_hi16_zero(available) {
        return Ok(available);
    }
    Ok(declining.smaller(available).larger(0.0))
}

pub fn vdb_kernel(
    cost: f64,
    salvage: f64,
    life: f64,
    start_period: f64,
    end_period: f64,
    factor: f64,
    no_switch: bool,
) -> Result<f64, VdbStop> {
    declining_interval_depreciation(
        cost,
        salvage,
        life,
        start_period,
        end_period,
        factor,
        no_switch,
        true,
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

    /// The worksheet error of a VDB stop; a refusal fails the test.
    fn code(stop: VdbStop) -> WorksheetErrorCode {
        match stop {
            VdbStop::Error(code) => code,
            VdbStop::Endless { .. } => panic!("an endless walk: {stop:?}"),
        }
    }

    /// Excel 16.0.20625 (dc-j9k.613, ww29 lx1): switched VDB with start == end divides 0/0 when the book
    /// is exhausted (salvage 0, factor 2, start == end == life up to 2); other equal-period calls give 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_salvage_zero_equal_periods_divides() {
        let vdb = |c: f64, s: f64, l: f64, a: f64, b: f64, f: f64, ns: bool| vdb_kernel(c, s, l, a, b, f, ns).map_err(code);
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
        assert_eq!(vdb_kernel(0.0, 0.5, 1.0, 1.0, 1.0, 0.0, false), Err(VdbStop::Error(WorksheetErrorCode::Div0)));
    }

    /// Excel 16.0.20625 (dc-j9k.527): VDB with life 0 is #DIV/0! only when start and end are both 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_zero_life_divides_only_at_zero_periods() {
        let vdb = |c: f64, s: f64, l: f64, a: f64, b: f64, f: f64, ns: bool| vdb_kernel(c, s, l, a, b, f, ns).map_err(code);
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
            Err(VdbStop::Error(WorksheetErrorCode::Div0))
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

    /// A small deterministic stream for the walk comparisons.
    struct Stream(u64);

    impl Stream {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn pick(&mut self, values: &[f64]) -> f64 {
            values[(self.next() % values.len() as u64) as usize]
        }
        fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// dc-y4ahp: repeated x87 additions of one part, applied a pair at a time within a binade, leave
    /// the total where adding one at a time does, ties of both roundings included.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn repeated_x87_additions_match_one_at_a_time() {
        use crate::ported::excel_numeric::excel_x87_add as add;
        let mut stream = Stream(0x9e37_79b9_7f4a_7c15);
        let ulp = f64::EPSILON;
        let mut cases = vec![];
        // A falling total that reaches its binade's foot (1 + 5 ulp less 1.375 ulp at a time) rounds
        // in the finer binade below from there.
        for total in [0.0, 1.0, 1.5, 1.0 - ulp / 2.0, -3.0, 7.0e-300, 1e300, 1.0 + 5.0 * ulp, -1.0 - 5.0 * ulp] {
            for part in [ulp, ulp / 2.0, ulp * 1.5, ulp * 0.75, ulp * 2.5, ulp / 4096.0 * 2049.0, -ulp * 1.5, -ulp * 1.375, ulp * 1.375, 1e-5, -2.0, 3e-301] {
                cases.push((total, part));
            }
        }
        for _ in 0..300 {
            let total = (stream.unit() - 0.3) * 10f64.powi((stream.next() % 40) as i32 - 20);
            let part = (stream.unit() - 0.2) * ulp * 10f64.powi((stream.next() % 8) as i32 - 2) * total.abs().max(1e-300);
            cases.push((total, part));
        }
        for (total, part) in cases {
            for count in [0u64, 1, 2, 3, 5, 9, 100, 4097, 20_000] {
                let mut plain = total;
                for _ in 0..count {
                    plain = add(plain, part);
                }
                let got = repeat_x87_add(total, part, count);
                assert_eq!(got.to_bits(), plain.to_bits(), "{total:e} + {part:e} x {count}: {got:e} vs {plain:e}");
            }
        }
    }

    /// dc-y4ahp: the VDB walk that skips over repeated periods gives the answer of the same walk taken
    /// one period at a time, bit for bit and error for error, over huge lives (tiny rates), exhausted books, a zero factor and
    /// ordinary schedules, in both walks.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_skipping_repeated_periods_matches_walking_each_period() {
        let mut stream = Stream(0x2545_f491_4f6c_dd1d);
        let mut skipped = 0;
        for case in 0..1500 {
            let cost = stream.pick(&[1000.0, 0.000296, 30.0, 1.0, 0.0, 2400.0, 5e-300, 1e300, 7.0]);
            let salvage = match stream.next() % 5 {
                0 => 0.0,
                1 => cost,
                2 => cost * stream.unit(),
                3 => cost + 1.0 + stream.unit() * 1e5,
                _ => stream.pick(&[1e-135, 100.0, 0.5, 1e-10]),
            };
            let huge = case % 3 != 2;
            let life = if huge {
                stream.pick(&[1.2e240, f64::MAX, 1e300, 4.5e15, 2f64.powi(60), 1e20, 3.7e17])
            } else {
                stream.pick(&[12.0, 1000.0, 5000.5, 2e4, 7.25])
            };
            let span = stream.pick(&[3.0, 40.0, 700.0, 4000.0, 12000.0, 0.5]);
            let start = stream.pick(&[0.0, 1.2e-11, 0.5, 3.0, 17.25, 100.0, 1e-300, 1500.75]).min(life);
            let end = (start + span * stream.unit().max(0.01)).min(life);
            let end = if stream.next() % 4 == 0 { end.floor().max(start) } else { end };
            let factor = stream.pick(&[2.0, 0.0, 1.5, 30.0, 1e-5, 1e5, 2.5, 1e-300]);
            let no_switch = stream.next() % 3 == 0;
            let got = vdb_kernel(cost, salvage, life, start, end, factor, no_switch);
            let want =
                declining_interval_depreciation(cost, salvage, life, start, end, factor, no_switch, false);
            match (got, want) {
                (Ok(a), Ok(b)) => assert_eq!(a.to_bits(), b.to_bits(), "{case}: {:?}", (cost, salvage, life, start, end, factor, no_switch)),
                (Err(VdbStop::Error(a)), Err(VdbStop::Error(b))) => assert_eq!(a, b, "{case}"),
                other => panic!("{case}: {other:?} {:?}", (cost, salvage, life, start, end, factor, no_switch)),
            }
            skipped += usize::from(huge && end - start > 4.0);
        }
        assert!(skipped > 500, "{skipped}");
    }

    /// dc-y4ahp: walks that Excel does not finish are refused at once. The bead's two rows (a cursor
    /// that stops at 2^53 short of an end near 1e23 and 1e300), the deep fuzzer's dry-pass rows (a
    /// stationary walk of 2^39 periods, which answers, and 2^51 periods of a changing book before the
    /// switch, which is refused), and a no-switch walk over 1e20 years of one charge.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vdb_walks_excel_does_not_finish_are_refused() {
        let row = |bits: &[u64]| {
            let a: Vec<f64> = bits.iter().map(|&b| f64::from_bits(b)).collect();
            let factor = a.get(5).copied().unwrap_or(2.0);
            vdb_kernel(a[0], a[1], a[2], a[3], a[4], factor, false)
        };
        let endless = Err(VdbStop::Endless { argument: 4 });
        assert_eq!(row(&[0x3f3363a6a887d58b, 0x23f79b830af84093, 0x71c2ae7fbebcfcfa, 0x3daaba96b6ba4467, 0x44b89f57c45b0c35]), endless);
        assert_eq!(row(&[0x403e000000000000, 0x40f86a0000000000, 0x7fefffffffffffff, 0x41c0000000000001, 0x7e37e43c8800759c, 0]), endless);
        assert!(row(&[0x408f400000000000, 0x3ddb7cdfd9d7bdbb, 0x7fefffffffffffff, 0x0980000000000000, 0x4260000000000000, 0x403e000000000000]).is_ok());
        assert_eq!(row(&[0x3fefae147ae147ae, 0x3f50624dd2f1a9fc, 0x4330000000000000, 0x2930000000000000, 0x4330000000000000]), endless);
        assert_eq!(vdb_kernel(1.0, 0.0, 1e300, 0.5, 1e20, 2.0, true), endless);
        // A book that changes in every period, met by the function fuzzer (dc-ztvv.26.135): refused at the start, not
        // after the whole budget, which took a minute without optimization.
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();
        assert_eq!(vdb_kernel(46534.509000000005, 4653.0, 1.8014398509481984e16, 1.5, 8998192055486251.0, 27.0, false), endless);
        assert_eq!(vdb_kernel(1.28e148, 0.01, 549755813888.0, 1e-10, 536870912.0, 2.0, false), endless);
        assert_eq!(vdb_kernel(1e6, 0.0, 1e12, 0.0, 1e11, 2.0, true), endless);
        #[cfg(not(target_arch = "wasm32"))]
        assert!(started.elapsed().as_secs() < 5);
        // The same walks short enough for Excel answer with every period walked.
        assert!(vdb_kernel(1.0, 0.0, 1e300, 0.5, 1e15, 2.0, true).is_ok());
        assert!(vdb_kernel(0.000296, 1e-135, 1.2e240, 1.2e-11, 1e15, 2.0, false).is_ok());
        // A power of 1 is 1 on every path the no-switch charge takes, so its charge is constant.
        for exponent in [4294967295.0, 4294967296.0, 1e10, 1e15, 9007199254740991.0] {
            assert_eq!(depreciation_power(1.0, exponent), 1.0);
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
        // A NaN cost (a number past the double range) is an operand; the life is judged first.
        assert_eq!(sln_kernel(f64::NAN, 100.0, 0.0), Err(WorksheetErrorCode::Div0));
        assert_eq!(sln_kernel(f64::NAN, 100.0, 10.0), Err(WorksheetErrorCode::Num));
        assert_eq!(syd_kernel(f64::NAN, 100.0, 1e200, 1.0), Err(WorksheetErrorCode::Div0));
        assert_eq!(syd_kernel(100.0, 0.0, f64::NAN, 1.0), Err(WorksheetErrorCode::Num));
        assert_eq!(syd_kernel(f64::NAN, 100.0, 5.0, 1.0), Err(WorksheetErrorCode::Num));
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

    /// Excel 16.0.20625 (cfr2 S08): ten to a whole power is POWER's decimal scale, which wraps
    /// through 32 bits (0.99 and 0.999), and a book value past the double range is #NUM!, the
    /// first one as well as a later one.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn db_whole_power_is_powers_and_an_overflowed_book_is_num() {
        let two_32 = 4_294_967_296.0;
        assert_eq!(db_kernel(1.0, 10.0, 1.0 / (two_32 - 2.0), 0.5, 12.0), Ok(0.99));
        assert_eq!(db_kernel(1.0, 10.0, 1.0 / (two_32 - 3.0), 0.5, 12.0), Ok(0.999));
        let big = 2f64.powi(1023);
        assert_eq!(db_kernel(big, 1.5 * big, 0.5, 0.5, 12.0), Err(WorksheetErrorCode::Num));
        assert_eq!(db_kernel(1.25 * big, f64::MAX, 2.0, 2.0, 12.0), Err(WorksheetErrorCode::Num));
    }

    /// Excel 16.0.20625 (cfr2 rel-B04-7, sweep280 DB2/DB3): a ratio past the double range is a
    /// power of 0 and a rate of 1 at exponents 1, 1/2 and 2, and #NUM! only with an exponent below
    /// the normal range, where a true 0 ratio has rate 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn db_overflowed_ratio_is_a_zero_power() {
        assert_eq!(db_kernel(1e-300, 1e10, 1.0, 1.0, 12.0), Ok(1e-300));
        assert_eq!(db_kernel(1e-300, 1e10, 2.0, 1.0, 12.0), Ok(1e-300));
        // The chain's route, exponent 1/3 (cfr2 flag-65: Excel gives 1E-300).
        assert_eq!(db_kernel(1e-300, 1e10, 3.0, 1.0, 12.0), Ok(1e-300));
        assert_eq!(db_kernel(1e-300, 1e10, 0.5, 0.5, 6.0), Ok(1e-300 * 0.5));
        // A life past 2^32 saturates to the whole life -1, so period 0 is also the final partial
        // year: Excel's 0x01856e1fc2f8f359 (sweep280 money DB2 0008, DB3 0010).
        assert_eq!(db_kernel(1e-300, 1e10, 4.4e307, 0.5, 6.0), Ok(2.5e-301));
        assert_eq!(db_kernel(1e-300, 1e10, 4.5e307, 0.5, 6.0), Err(WorksheetErrorCode::Num));
        assert_eq!(db_kernel(1000.0, 0.0, 4.5e307, 0.5, 6.0), Ok(0.0));
    }
}
