use crate::locale::{
    DateSystem as WorkbookDateSystem, excel_serial_from_ymd, ymd_from_excel_serial,
};
use crate::ported::excel_numeric::{excel_x87_div, excel_x87_sub};
use crate::ported::real_policy::excel_stored_mul;
use crate::value::{CalcValue, CoreValue, WorksheetErrorCode};

#[derive(Debug, Clone, PartialEq)]
pub enum AmorDepreciationEvalError {
    Domain(WorksheetErrorCode),
    /// AMORDEGRC with a period between 0 and 1, once every argument check has passed and cost
    /// differs from salvage: Excel answers with a leftover of its memory, different from call to
    /// call (sweep280 money r4 AMOR4: AMORDEGRC(10000,40000,40180,500,0.5,0.15,1) was
    /// 7.973799966814e-312 and with the period written 1/2 7.97380003132e-312; dc-ymjf.2.42).
    Leftover,
    /// A schedule walked further than [`LATER_CHARGE_STEPS`] periods with a changing book value.
    Endless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AmorBasis {
    Us30_360,
    ActualActual,
    Actual365,
    European30_360,
}

fn parse_basis(value: f64) -> Result<AmorBasis, AmorDepreciationEvalError> {
    if !value.is_finite() || value < 0.0 {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }
    match value.trunc() as i64 {
        0 => Ok(AmorBasis::Us30_360),
        1 => Ok(AmorBasis::ActualActual),
        3 => Ok(AmorBasis::Actual365),
        4 => Ok(AmorBasis::European30_360),
        _ => Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num)),
    }
}

/// The whole day of a date argument, which the catalogue entry has read as a date of the grid
/// (`kit::checked_date_serial`: a serial outside it is #NUM! there).
fn date_serial(value: f64) -> i64 {
    value.trunc() as i64
}

fn days_in_year(year: i64) -> f64 {
    if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
        366.0
    } else {
        365.0
    }
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if days_in_year(year) == 366.0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn actual_days(start: i64, end: i64) -> f64 {
    (end - start) as f64
}

fn days360_us(start: i64, end: i64) -> Result<f64, AmorDepreciationEvalError> {
    let (sy, sm, mut sd) = ymd_from_excel_serial(WorkbookDateSystem::System1900, start as f64)
        .ok_or(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Value))?;
    let (ey, em, mut ed) = ymd_from_excel_serial(WorkbookDateSystem::System1900, end as f64)
        .ok_or(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Value))?;

    let start_last_feb = sm == 2 && sd == days_in_month(sy, sm);
    let end_last_feb = em == 2 && ed == days_in_month(ey, em);

    // Test the end 31st against the original start day. From the last
    // day of February to March 31 the US numerator is 31 days.
    if ed == 31 && sd >= 30 {
        ed = 30;
    }
    if sd == 31 || start_last_feb {
        sd = 30;
    }
    if end_last_feb && start_last_feb {
        ed = 30;
    }

    Ok(((ey - sy) * 360 + (em - sm) * 30 + (ed - sd)) as f64)
}

fn days360_eu(start: i64, end: i64) -> Result<f64, AmorDepreciationEvalError> {
    let (sy, sm, mut sd) = ymd_from_excel_serial(WorkbookDateSystem::System1900, start as f64)
        .ok_or(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Value))?;
    let (ey, em, mut ed) = ymd_from_excel_serial(WorkbookDateSystem::System1900, end as f64)
        .ok_or(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Value))?;
    if sd == 31 {
        sd = 30;
    }
    if ed == 31 {
        ed = 30;
    }
    Ok(((ey - sy) * 360 + (em - sm) * 30 + (ed - sd)) as f64)
}

/// The actual/actual fraction of the first period: the actual days divided by the days of the
/// purchase year, also when the period ends in a later year (dc-j9k: 40 of 40 AMORLINC and 40 of
/// 40 AMORDEGRC readings in the catalogue oracle's sheet dcj9k_closed_form; the year-split sum
/// this replaces missed every reading that crosses into a year of another length).
fn actual_actual_positive(start: i64, end: i64) -> Result<f64, AmorDepreciationEvalError> {
    if end <= start {
        return Ok(0.0);
    }
    let (sy, _, _) = ymd_from_excel_serial(WorkbookDateSystem::System1900, start as f64)
        .ok_or(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Value))?;
    Ok(excel_x87_div(actual_days(start, end), days_in_year(sy)))
}

// On actual-day bases both endpoints use February 28 in place of a
// Gregorian leap day. Serial 60 does not belong to a Gregorian leap year.
fn actual_endpoint(serial: i64) -> Result<i64, AmorDepreciationEvalError> {
    let (year, month, day) = ymd_from_excel_serial(WorkbookDateSystem::System1900, serial as f64)
        .ok_or(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Value))?;
    Ok(serial - i64::from(month == 2 && day == 29 && days_in_year(year) == 366.0))
}

/// The fraction of a year from purchase to the first period's end. Equal dates have none, as a
/// first period of no days (30/360 from the 30th to the 31st) has.
fn first_period_fraction(purchase: i64, first_period: i64, basis: AmorBasis) -> Result<f64, AmorDepreciationEvalError> {
    if purchase > first_period {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }
    let (purchase, first_period) = match basis {
        AmorBasis::ActualActual | AmorBasis::Actual365 => (actual_endpoint(purchase)?, actual_endpoint(first_period)?),
        _ => (purchase, first_period),
    };
    if purchase == first_period {
        return Ok(0.0);
    }
    Ok(match basis {
        AmorBasis::Us30_360 => excel_x87_div(days360_us(purchase, first_period)?, 360.0),
        AmorBasis::ActualActual => actual_actual_positive(purchase, first_period)?,
        AmorBasis::Actual365 => excel_x87_div(actual_days(purchase, first_period), 365.0),
        AmorBasis::European30_360 => excel_x87_div(days360_eu(purchase, first_period)?, 360.0),
    })
}

fn normalize_amorlinc_period(value: f64) -> Result<i64, AmorDepreciationEvalError> {
    if !value.is_finite() || value < 0.0 {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }
    if value == 0.0 {
        Ok(0)
    } else if value < 1.0 {
        Ok(1)
    } else {
        Ok(value.floor() as i64)
    }
}

/// The whole periods of AMORDEGRC's period, kept in binary64 as the life is: both can exceed
/// i64::MAX, where a saturating count made every such period the last one.
fn normalize_amordegrc_period(value: f64) -> Result<f64, AmorDepreciationEvalError> {
    if !value.is_finite() || value < 0.0 {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }
    Ok(value.floor())
}

/// The asset life of AMORLINC and AMORDEGRC: the stored x87 reciprocal of the rate, rounded up
/// (dc-4pc7y). In AMORDEGRC it sets the coefficient, the high-rate schedule and the number of
/// periods alike (sweep280, Excel
/// 16.0.20625: at rate 0.25-2^-55 the reciprocal double-rounds to 4, so the coefficient is 1.5 and
/// the schedule four periods long, 1849 for period 0, where the binary64 reciprocal, just above 4,
/// gave 2.0 and five; at 0.125-2^-56 eight periods, not nine; at 0.5-2^-54 the life is 2, too short).
///
/// A reciprocal below the normal range is stored as 0, a life of 0: AMORLINC charges nothing for a
/// period under one at a rate one unit above 2^1022, and the annual amount at 2^1022 (Touchstone
/// 16.0.20625, fb1 amor14b and amor14c).
pub(crate) fn asset_life(rate: f64) -> f64 {
    crate::ported::real_policy::excel_underflow_to_zero(excel_x87_div(1.0, rate)).ceil()
}

/// A positive rate whose life is under three years is #NUM! as the rate is read.
fn amordegrc_life_too_short(rate: f64) -> bool {
    rate > 0.0 && asset_life(rate) < 3.0
}

/// The coefficient of the life: 1.5 below five years, 2.0 to six, 2.5 above (fc7, dc-n29iq: rates
/// 0.2067, 0.2081 and 0.23, lives 4.8 to 4.3, take the 2.0 of a five-year life).
fn amordegrc_coefficient(rate: f64) -> Result<f64, AmorDepreciationEvalError> {
    if !rate.is_finite() || rate <= 0.0 || amordegrc_life_too_short(rate) {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }
    let life = asset_life(rate);
    Ok(if life < 5.0 {
        1.5
    } else if life <= 6.0 {
        2.0
    } else {
        2.5
    })
}

/// Every published charge, the first as every later one, is ROUND(charge, 0) as the worksheet
/// ROUND forms it, with its 64-bit decimal publication (dc-4pc7y). Reading the first back to the
/// nearest binary64 was one unit off wherever that publication double-rounds:
/// AMORDEGRC(4*1E+126,40000,40000,0,0,0.1,0) is 0x5A17A2ECC414A040 in Excel, and so are 20 of 20
/// fifteen-digit charges chosen where the two differ (sweep280 money r4 AMOR4, 2026-12-17). A charge
/// whose reading rounds past the largest double is ROUND's number past it, a NaN's bits
/// (AMORDEGRC(C5,40000,41461,0,0,0.1,0) with C5 the largest double is 0x7FF000000000000A, as
/// ROUND(C5,0) is; sweep280 cfr2 08a).
fn whole_charge(value: f64) -> f64 {
    crate::catalogue::rounding::round_in_kernel(value, 0.0).expect("a finite depreciation charge")
}

/// A book value past the double range (the largest cost less a negative first charge, or less a
/// first charge past the largest double) charges nothing in any later period: with C5 the largest
/// double, AMORDEGRC(C5,59,60,0,1,0.15,0), AMORDEGRC(C5,40000,41461,0,1,0.1,0) and
/// AMORLINC(C5,59,60,0,1,0.15,0) are 0 (sweep280 cfr2 08a, Excel 16.0.20625).
fn past_range(book_value: f64) -> bool {
    !book_value.is_finite()
}

/// A three-year life: with a stub the charges run to period 2, the last two each half of the book
/// value after the first; without one (a first charge that is no normal number) to period 3, every
/// one at the adjusted rate.
fn amordegrc_high_rate(
    cost: f64,
    salvage: f64,
    period: f64,
    adjusted_rate: f64,
    first_charge: f64,
    no_stub: bool,
) -> f64 {
    let last = if no_stub { 3.0 } else { 2.0 };
    if cost == salvage || period > last {
        return 0.0;
    }
    let first = whole_charge(first_charge.min(excel_x87_sub(cost, salvage)));
    if period == 0.0 {
        return first;
    }
    let mut balance = excel_x87_sub(cost, first);
    if past_range(balance) || balance < salvage || balance <= 0.0 {
        return 0.0;
    }
    if !no_stub {
        // The schedule subtracts the unrounded half. Only publication rounds.
        let half = excel_stored_mul(balance, 0.5);
        return if period == 2.0 && half < salvage { 0.0 } else { whole_charge(half) };
    }
    for _ in 1..period as u8 {
        balance = excel_x87_sub(balance, excel_stored_mul(balance, adjusted_rate));
        if balance < salvage || balance <= 0.0 {
            return 0.0;
        }
    }
    whole_charge(excel_stored_mul(balance, adjusted_rate))
}

pub fn amorlinc_kernel(
    cost: f64,
    date_purchased: f64,
    first_period: f64,
    salvage: f64,
    period: f64,
    rate: f64,
    basis: Option<f64>,
) -> Result<f64, AmorDepreciationEvalError> {
    if !cost.is_finite() || !salvage.is_finite() || !rate.is_finite() {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }
    if cost <= 0.0 || salvage < 0.0 || salvage > cost || rate <= 0.0 {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }

    let purchase = date_serial(date_purchased);
    let first = date_serial(first_period);
    let basis = parse_basis(basis.unwrap_or(0.0))?;
    let normalized_period = normalize_amorlinc_period(period)?;
    // Both products are the stored x87 product, +0 below the normal range, as every product of
    // the security functions (excel_stored_mul): a rate times the first period's fraction below
    // the normal range is 0, so the first charge is the annual one, and the x87 product rounds
    // twice (sweep280 money r4 AMOR4: AMORLINC(1E+300,40000,40001,0,0,1E-307,3) is 1E-7, and
    // AMORLINC(1E+290,40000,40000,0,0,3E-308,0) is 0x3C4BAB8CBABB6582, not ...6583).
    let mul = excel_stored_mul;
    let annual = mul(cost, rate);
    let annual_depreciation = if annual.is_normal() { annual } else { 0.0 };
    let initial_fraction = first_period_fraction(purchase, first, basis)?;
    // Excel multiplies the rate by the fraction first (dc-j9k: cost*(rate*fraction) matches 78 of
    // the 80 AMORLINC readings of sheet dcj9k_closed_form, and the other two were the basis-1
    // fraction; (cost*rate)*fraction matched 68).
    // A first charge that is no normal number (a first period of no days, or one that overflows)
    // is the annual amount, which itself contributes zero on overflow or underflow.
    let prorated = mul(cost, mul(rate, initial_fraction));
    let first_depreciation = if prorated.is_normal() { prorated } else { annual_depreciation };
    // The depreciable amount is the x87 difference, rounded twice: a salvage just over half a unit
    // of a large cost leaves it on the even neighbour (sweep280 money r4 AMORLINC-TIE2: 60 of 60
    // final charges built where the two roundings part agree with it, none with the binary64
    // difference). The later steps are x87 ones too; no asked or banked answer tells them apart
    // from binary64 ones (sweep280 money r6: the 2,984 + 4,354 bank rows and ~1,000 asked calls
    // agree either way; a cost of 1E+10 or more, where one would show, cannot be asked).
    // A whole number of days over 360, 365 or 366 rounds the same either way.
    let depreciable_basis = excel_x87_sub(cost, salvage);

    if depreciable_basis == 0.0 {
        return Ok(0.0);
    }

    if normalized_period == 0 {
        // Serial 59 to 60 has a signed US day count of minus one.
        return Ok(first_depreciation.min(depreciable_basis));
    }

    // A positive fractional period takes the annual charge before
    // exhaustion, provided the asset has a life.
    if period < 1.0 {
        return Ok(if asset_life(rate) == 0.0 { 0.0 } else { annual_depreciation });
    }

    // Compare the requested period before truncation, even if a
    // short first period or a rounded subtraction leaves a balance.
    // Keep the life in binary64: both it and the period can exceed
    // i64::MAX. At the predecessor of 0.5 the stored x87 reciprocal
    // is exactly 2, so the next float above period 2 pays nothing
    // (Excel 16.0.20625, fb1 ceil22, halflife22 and life22).
    if period > asset_life(rate) {
        return Ok(0.0);
    }

    let remaining = excel_x87_sub(depreciable_basis, first_depreciation);
    if past_range(remaining) {
        return Ok(0.0);
    }
    let remaining = remaining.max(0.0);
    let balance = linear_balance(remaining, annual_depreciation, normalized_period as u64 - 1);
    Ok(balance.min(annual_depreciation))
}

/// Apply the annual deductions preceding the requested period. Each subtraction
/// rounds separately, so a single product can change the final partial charge.
fn linear_balance(mut balance: f64, annual: f64, mut deductions: u64) -> f64 {
    while deductions > 0 {
        if balance <= annual {
            return 0.0;
        }
        let next = excel_x87_sub(balance, annual);
        if next == balance {
            return balance;
        }
        deductions -= 1;
        let from = balance.to_bits();
        let to = next.to_bits();
        balance = next;

        // Within one exponent the spacing is constant. A half-ULP tie
        // rounds to even, so an odd-to-even transition can have a different
        // decrement from its successors. Take that step alone, and always
        // subtract across a power of two where the spacing changes.
        if from >> 52 != to >> 52 || (from & 1 == 1 && to & 1 == 0) {
            continue;
        }
        let stride = from - to;
        let fraction = to & ((1_u64 << 52) - 1);
        // Stay strictly above the lower boundary. A result rounding
        // to that boundary on this grid can round below it on the finer one.
        let skip = deductions.min(fraction.saturating_sub(1) / stride);
        balance = f64::from_bits(to - skip * stride);
        deductions -= skip;
    }
    balance
}

pub fn amordegrc_kernel(
    cost: f64,
    date_purchased: f64,
    first_period: f64,
    salvage: f64,
    period: f64,
    rate: f64,
    basis: Option<f64>,
) -> Result<f64, AmorDepreciationEvalError> {
    if !cost.is_finite() || !salvage.is_finite() || !rate.is_finite() {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }
    if cost <= 0.0 || salvage < 0.0 || salvage > cost {
        return Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num));
    }

    let purchase = date_serial(date_purchased);
    let first = date_serial(first_period);
    let basis = parse_basis(basis.unwrap_or(0.0))?;
    let normalized_period = normalize_amordegrc_period(period)?;
    let coefficient = amordegrc_coefficient(rate)?;
    let initial_fraction = first_period_fraction(purchase, first, basis)?;
    if cost == salvage {
        return Ok(0.0);
    }
    if period > 0.0 && period < 1.0 {
        return Err(AmorDepreciationEvalError::Leftover);
    }
    let life = asset_life(rate);
    let high_rate = life == 3.0;
    // Every step is an x87 operation stored, a product below the normal range as +0, as AMORLINC's
    // are: the rate times the first period's fraction below the normal range is 0, so the first
    // charge is the annual one (Excel 16.0.20625, cfr2 S08, C1 the largest double:
    // AMORDEGRC(C1,40000,40001,0,0,1E-306,3) is 449 and with 1E-307 45, the whole year's charge,
    // where the subnormal fraction kept gave 1 and 0).
    let adjusted_rate = excel_stored_mul(rate, coefficient);
    let prorated_charge = excel_stored_mul(cost, excel_stored_mul(adjusted_rate, initial_fraction));
    // A first charge that is no normal number is the annual one, and the schedule has no stub: a
    // first period of no days, at equal dates (fc5, dc-j9k.681) or from the 30th to the 31st on
    // 30/360 (sweep280 money r5 AMOR1: 44 of 44 such calls, every period, as at equal dates), and
    // one that overflows (dc-4pc7y).
    let no_stub = !prorated_charge.is_normal();
    let first_charge = if no_stub { excel_stored_mul(cost, adjusted_rate) } else { prorated_charge };
    if high_rate {
        return Ok(amordegrc_high_rate(cost, salvage, normalized_period, adjusted_rate, first_charge, no_stub));
    }
    // The rounded first charge is also the amount deducted from the opening book value.
    let first_depreciation = whole_charge(first_charge.min(excel_x87_sub(cost, salvage)));
    if normalized_period == 0.0 {
        return Ok(first_depreciation);
    }

    // Without a stub the schedule is one period shorter.
    let total_periods = if no_stub { life - 1.0 } else { life };
    // The book value is reduced by the unrounded charge each period (dc-n29iq).
    // Excel stores the product with the adjusted rate from x87 before publication (dc-4pc7y).
    later_charge(excel_x87_sub(cost, first_depreciation), salvage, total_periods, adjusted_rate, normalized_period)
}

/// The steps a walk takes before it is refused: a schedule whose book value still changes after
/// this many periods (a rate near 1e-9 on a large cost) is one Excel walks period by period too,
/// for seconds, and AMORDEGRC(10000,40000,40180,500,1E+20,1E-30,0) never ends there.
const LATER_CHARGE_STEPS: u32 = 1 << 24;

/// The charge of `period` (from 1) of a schedule of `total_periods` that opens at `book_value`.
fn later_charge(
    mut book_value: f64,
    salvage: f64,
    total_periods: f64,
    schedule_rate: f64,
    period: f64,
) -> Result<f64, AmorDepreciationEvalError> {
    if past_range(book_value) {
        return Ok(0.0);
    }
    // The last period, which charges the whole remaining book value, leaves nothing after it.
    if period >= total_periods {
        return Ok(0.0);
    }
    let mut current = 1.0;
    let mut steps = 0;
    loop {
        if book_value < salvage || book_value <= 0.0 {
            return Ok(0.0);
        }
        let remaining_periods = total_periods - current;
        let regular = remaining_periods > 2.0;
        let charge = if regular {
            excel_stored_mul(book_value, schedule_rate)
        } else if remaining_periods == 2.0 {
            excel_stored_mul(book_value, 0.5)
        } else {
            book_value
        };
        if current == period {
            return Ok(whole_charge(charge));
        }
        let next_book_value = excel_x87_sub(book_value, charge).max(0.0);
        // The book value never grows, so no later regular charge rounds above a charge that
        // rounds to zero, and a regular charge that leaves the book value unchanged repeats
        // until the last two periods: from there on the remaining value cannot change. Both
        // shortcuts give the answer of the full walk.
        let requested_regular = period < total_periods - 2.0;
        if regular && requested_regular && charge < 0.5 && whole_charge(charge) == 0.0 {
            return Ok(0.0);
        }
        if regular && next_book_value == book_value {
            if requested_regular {
                return Ok(whole_charge(charge));
            }
            current = total_periods - 2.0;
            continue;
        }
        steps += 1;
        if steps > LATER_CHARGE_STEPS {
            return Err(AmorDepreciationEvalError::Endless);
        }
        book_value = next_book_value;
        current += 1.0;
    }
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

    fn serial(year: i64, month: i64, day: i64) -> f64 {
        excel_serial_from_ymd(WorkbookDateSystem::System1900, year, month, day).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amorlinc_matches_individually_rounded_deductions() {
        // Start on either side of a tie, then cross onto a finer grid.
        // Include ordinary partial charges and the normal/subnormal boundary.
        for base in [f64::MIN_POSITIVE, 1.0, 1024.0, 1e200] {
            let ulp = base.next_up() - base;
            for offset in [0, 1, 36, 37] {
                let opening = f64::from_bits(base.to_bits() + offset);
                // Parts a 2^-12 unit off a half unit round twice on the x87.
                let twice = ulp / 4096.0;
                for annual in [0.0, ulp * 0.5, ulp * 1.5, ulp * 2.5, ulp * 3.25, ulp * 0.5 + twice, ulp * 1.5 - twice, base / 101.0, base / 513.0] {
                    let mut balance = opening;
                    for period in 1..=520 {
                        balance = excel_x87_sub(balance, balance.min(annual));
                        assert_eq!(
                            linear_balance(opening, annual, period).to_bits(),
                            balance.to_bits(),
                            "opening {opening} annual {annual} period {period}"
                        );
                    }
                }
            }
        }
        // After 2^51 whole deductions only half an annual charge remains.
        let opening = 1.0 + f64::EPSILON;
        let annual = 2.0 * f64::EPSILON;
        let periods = 1_u64 << 51;
        assert_eq!(linear_balance(opening, annual, periods), annual * 0.5);
        assert_eq!(linear_balance(opening, annual, periods + 1), 0.0);
    }

    /// The schedule shortcuts give the plain loop's answer (dc-4pc7y). The plain loop runs every
    /// period, which for a period near 1e20 never ends; Excel exceeds its deadline there too.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amordegrc_schedule_shortcuts_match_the_full_loop() {
        fn full_loop(mut book: f64, salvage: f64, total: i64, rate: f64, period: i64) -> f64 {
            for current in 1..=period {
                if book < salvage || book <= 0.0 {
                    return 0.0;
                }
                let remaining = total - current;
                let charge = if remaining > 2 {
                    excel_stored_mul(book, rate)
                } else if remaining == 2 {
                    excel_stored_mul(book, 0.5)
                } else {
                    book
                };
                if current == period {
                    return whole_charge(charge);
                }
                book = excel_x87_sub(book, charge).max(0.0);
            }
            0.0
        }
        let mut compared = 0;
        for book in [0.75, 3.0, 1000.0, 2.5e6, 1.0e15, 7.5e300] {
            for salvage in [0.0, 0.5, 2.0] {
                for (total, rate) in [(4, 0.625), (40, 0.0625), (2000, 1.25e-3), (3000, 1.0e-20), (5000, 1.0e-300)] {
                    for period in [1, 2, total / 2, total - 3, total - 2, total - 1, total, total + 1] {
                        assert_eq!(
                            later_charge(book, salvage, total as f64, rate, period as f64).unwrap().to_bits(),
                            full_loop(book, salvage, total, rate, period).to_bits(),
                            "book {book} salvage {salvage} total {total} rate {rate} period {period}"
                        );
                        compared += 1;
                    }
                }
            }
        }
        assert_eq!(compared, 720);
        // Regular charges that round to zero, and a book value no charge changes, end the walk.
        for (rate, period) in [(1e-100, 1e20), (1e-10, 5e9), (1e-100, 4e18)] {
            assert_eq!(amordegrc_kernel(1000.0, 40000.0, 40001.0, 0.0, period, rate, Some(3.0)), Ok(0.0));
        }
        // A book value that still changes after 2^24 periods is refused, not walked for minutes:
        // the walk to period 1E+7 at rate 1E-9 is 243827478311 in Excel and here
        // (sweep280 money r4 AMORLINC-TIE), to 1E+9 it is refused.
        assert_eq!(amordegrc_kernel(1e20, 40000.0, 40180.0, 500.0, 1e7, 1e-9, Some(0.0)), Ok(243827478311.0));
        assert_eq!(
            amordegrc_kernel(1e20, 40000.0, 40180.0, 500.0, 1e9, 1e-12, Some(0.0)),
            Err(AmorDepreciationEvalError::Endless)
        );
        // The adjusted rate times a first period's fraction below the normal range is stored as +0,
        // so the first charge is the whole year's (Excel 16.0.20625, cfr2 S08, C1 the largest double:
        // AMORDEGRC(C1,40000,40001,0,0,1E-306,3) is 449 and with 1E-307 45).
        assert_eq!(amordegrc_kernel(f64::MAX, 40000.0, 40001.0, 0.0, 0.0, 1e-306, Some(3.0)), Ok(449.0));
        assert_eq!(amordegrc_kernel(f64::MAX, 40000.0, 40001.0, 0.0, 0.0, 1e-307, Some(3.0)), Ok(45.0));
    }

    fn assert_close(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected}, got {actual}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amorlinc_matches_seeded_support_example_periods() {
        assert_close(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(1.0)).unwrap(),
            131.80327868852459,
            1.0e-12,
        );
        assert_close(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 1.0, 0.15, Some(1.0)).unwrap(),
            360.0,
            1.0e-12,
        );
        assert_close(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 6.0, 0.15, Some(1.0)).unwrap(),
            168.19672131147541,
            1.0e-12,
        );
        assert_eq!(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 7.0, 0.15, Some(1.0)).unwrap(),
            0.0
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amordegrc_matches_seeded_support_example_periods() {
        let expected = [330.0, 776.0, 485.0, 303.0, 190.0, 158.0, 0.0];
        for (period, wanted) in expected.iter().copied().enumerate() {
            assert_eq!(
                amordegrc_kernel(
                    2400.0,
                    39679.0,
                    39813.0,
                    300.0,
                    period as f64,
                    0.15,
                    Some(1.0)
                )
                .unwrap(),
                wanted
            );
        }
        let zero_salvage = [330.0, 776.0, 485.0, 303.0, 190.0, 158.0, 158.0, 0.0];
        for (period, wanted) in zero_salvage.iter().copied().enumerate() {
            assert_eq!(
                amordegrc_kernel(
                    2400.0,
                    39679.0,
                    39813.0,
                    0.0,
                    period as f64,
                    0.15,
                    Some(1.0)
                )
                .unwrap(),
                wanted
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn basis_specific_first_period_rows_are_pinned() {
        assert_close(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(0.0)).unwrap(),
            132.0,
            1.0e-12,
        );
        assert_close(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(3.0)).unwrap(),
            132.16438356164383,
            1.0e-12,
        );
        assert_close(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(4.0)).unwrap(),
            131.0,
            1.0e-12,
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(0.0)).unwrap(),
            330.0
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(3.0)).unwrap(),
            330.0
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(4.0)).unwrap(),
            328.0
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn equal_purchase_and_first_period_is_full_first_year() {
        assert_eq!(
            amorlinc_kernel(2400.0, 39679.0, 39679.0, 300.0, 0.0, 0.15, Some(1.0)).unwrap(),
            360.0
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39679.0, 300.0, 0.0, 0.15, Some(1.0)).unwrap(),
            900.0
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fractional_period_normalization_lanes_are_pinned() {
        assert_eq!(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.1, 0.15, Some(1.0)).unwrap(),
            360.0
        );
        assert_eq!(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 1.9, 0.15, Some(1.0)).unwrap(),
            360.0
        );
        assert_eq!(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 2.9, 0.15, Some(1.0)).unwrap(),
            360.0
        );
        // Excel reads a leftover of its memory here (AMORDEGRC(10000,40000,40180,500,0.5,0.15,1)
        // was 7.973799966814e-312, and 7.97380003132e-312 with the period written 1/2), and 0 only
        // where cost equals salvage.
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.1, 0.15, Some(1.0)),
            Err(AmorDepreciationEvalError::Leftover)
        );
        assert_eq!(amordegrc_kernel(2400.0, 39679.0, 39813.0, 2400.0, 0.1, 0.15, Some(1.0)), Ok(0.0));
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, 1.9, 0.15, Some(1.0)).unwrap(),
            776.0
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, 2.9, 0.15, Some(1.0)).unwrap(),
            485.0
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn domain_lanes_are_explicit() {
        assert_eq!(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.15, Some(2.0)),
            Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num))
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, 0.0, 0.5, Some(1.0)),
            Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num))
        );
        assert_eq!(
            amorlinc_kernel(2400.0, 39813.0, 39679.0, 300.0, 0.0, 0.15, Some(1.0)),
            Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num))
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39813.0, 39679.0, 300.0, 0.0, 0.15, Some(1.0)),
            Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num))
        );
        assert_eq!(
            amorlinc_kernel(2400.0, 39679.0, 39813.0, 300.0, -0.1, 0.15, Some(1.0)),
            Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num))
        );
        assert_eq!(
            amordegrc_kernel(2400.0, 39679.0, 39813.0, 300.0, -0.1, 0.15, Some(1.0)),
            Err(AmorDepreciationEvalError::Domain(WorksheetErrorCode::Num))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn date_helper_matches_known_serials() {
        assert_eq!(serial(2008, 8, 19), 39679.0);
        assert_eq!(serial(2008, 12, 31), 39813.0);
    }
}
