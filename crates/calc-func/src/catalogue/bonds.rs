//! The securities family fragment ported from OxFunc (functions/ at 6fca3518): bond_core_family.rs
//! (PRICE, YIELD, DURATION, MDURATION, PRICEMAT, YIELDMAT, YIELDDISC, ACCRINT, ACCRINTM),
//! coupon_family.rs (the COUP functions), discount_bill_yearfrac_family.rs (DISC, INTRATE,
//! RECEIVED, PRICEDISC and the TBILL functions) and odd_bond_family.rs (ODDFPRICE, ODDFYIELD,
//! ODDLPRICE, ODDLYIELD), with day_count_common.rs. The kernels are OxFunc's
//! ([`crate::ported`]) and count serials in the 1900 date system.
//!
//! Every argument is read through worksheet number coercion, as OxFunc's surfaces read them; an
//! omitted basis is the kernel's default. Dates count in the date system of the call's
//! environment ([`crate::locale::CalcEnvironment`]), converted to the 1900 system for the kernel
//! and back for COUPNCD's and COUPPCD's results; a call without an environment is refused as not
//! modelled.

use super::financial::{OFFSET_1904, date_1900, handed_on, required_num, required_number};
use super::kit::{Read, checked_date_serial, fail, given, num_as_stored, num_without_logical, read_from};
use crate::call::EvalServices;
use crate::kernel::{Site, Step};
use crate::locale::DateSystem;
use crate::ported::bond_core_family as bond;
use crate::ported::coupon_family as coupon;
use crate::ported::discount_bill_yearfrac_family as bill;
use crate::ported::odd_bond_family as odd;
use crate::value::{CalcValue, WorksheetErrorCode};

use calc_catalogue::ported::bonds::{CODE, ENTRIES as DECLARATIONS};

/// The bill functions admit and validate each date before reading the next scalar.
fn bill_arguments(site: &Site<'_>, a: &[CalcValue], sv: &EvalServices<'_>) -> Step<[f64; 3]> {
    Ok([bond_date(site, a, 0, sv)?, bond_date(site, a, 1, sv)?, required_handed_on(site, a, 2)?])
}

/// A required rate or price that hands Excel's number past the largest double on ([`handed_on`]).
fn required_handed_on(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    required_number(&a[index])?;
    handed_on(site, a, index)
}

/// `N` required amounts from argument `from` on: rates, yields, prices and par values. A bond
/// function judges each date, the frequency and the basis as it reads them, and an amount past the
/// double range only once it has read every argument (Excel 16.0.20625, dc-6tn5f: with A1 =
/// ROUND(8E+307*2,-308), `=PRICE(45000,46000,A1,0.06,100,2,"x")` is #VALUE! as its basis comes
/// first, `=DURATION(45000,46000,A1,0.06,"x",0)` #VALUE!, `=DURATION(45000,46000,0.05,0.06,A1,"x")`
/// and `=DURATION(A1,46000,0.05,0.06,2,"x")` #NUM!).
fn amounts<const N: usize>(site: &Site<'_>, a: &[CalcValue], from: usize) -> Step<Read<N>> {
    read_from(site, a, from, required_number)
}

/// PRICE, YIELD and YIELDDISC validate their optional basis before required arguments.
fn validated_bond_basis(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    let basis = if given(a, index) { num_without_logical(site, a, index)? } else { 0.0 };
    if basis < 0.0 || !(0.0..=4.0).contains(&basis.trunc()) {
        return fail(WorksheetErrorCode::Num);
    }
    Ok(basis)
}

/// DISC, INTRATE, RECEIVED and PRICEDISC (Excel 20625, dc-j9k.479): the optional basis is read and
/// range-checked first (a logical is #VALUE!, outside 0..=4 is #NUM!), then each date (a logical is
/// #VALUE!, a negative or too large serial is #NUM!), then the two scalars, each in turn.
fn security_arguments(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &EvalServices<'_>,
) -> Step<(f64, f64, f64, f64, Option<f64>)> {
    let basis = if given(a, 4) { Some(validated_bond_basis(site, a, 4)?) } else { None };
    let (settlement, maturity) = (later_date(site, a, 0, sv)?, later_date(site, a, 1, sv)?);
    let [third, fourth] = amounts(site, a, 2)?.judged()?;
    Ok((settlement, maturity, third, fourth, basis))
}

/// Each date is read and admitted before the next argument: a left-out one is #N/A, a logical
/// #VALUE!, and a negative or beyond-calendar serial #NUM! ahead of later errors (fn8); zero and the
/// fictitious 1900 day still reach the kernels.
/// A required argument left out is #N/A in every bond function, as it is read (sweep280, Excel
/// 16.0.20625: `=PRICE(,46000,0.05,0.06,100,2,0)`, `=DURATION(45000,46000,,0.06,2,0)`,
/// `=PRICEMAT(45000,46000,44000,,0.06,0)` and `=COUPDAYS(45000,46000,,1)` are #N/A).
fn bond_date(site: &Site<'_>, a: &[CalcValue], index: usize, sv: &EvalServices<'_>) -> Step<f64> {
    required_number(&a[index])?;
    checked_date_serial(date_1900(site, a, index, sv)?)
}

/// One day in a workbook with 1904 dates, 0 in another: most bond functions count from and to the day after
/// each date there, as YEARFRAC does, and give a 1900 workbook's bits for dates a day later (Excel
/// 16.0.20625.20232, 2026-12-24, two surveys). ACCRINT, COUPNUM and the TBILL functions count the dates as they are:
/// from 28 August 2002 to 27 February 2005 COUPNUM is 5 while COUPNCD and COUPPCD take the dates a day later, and
/// TBILLEQ from 28 February 2003 to 29 February 2004, more than a year, is #NUM! in both.
pub(super) fn day_later(sv: &EvalServices<'_>) -> f64 {
    let later = sv.environment().is_some_and(|environment| environment.date_system == DateSystem::System1904);
    f64::from(u8::from(later))
}

/// A bond's date counted a day later in a workbook with 1904 dates ([`day_later`]).
fn later_date(site: &Site<'_>, a: &[CalcValue], index: usize, sv: &EvalServices<'_>) -> Step<f64> {
    Ok(bond_date(site, a, index, sv)? + day_later(sv))
}

fn bond_frequency(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    let frequency = required_num(site, a, index)?;
    if let Err(error) = bond::freq(frequency) {
        return fail(bond::map_bond_core_error_to_ws(&error));
    }
    Ok(frequency)
}

/// DURATION and MDURATION check each date's range and the frequency as they read them.
/// A date that truncates to zero fails after reading the remaining arguments.
fn duration_args(site: &Site<'_>, a: &[CalcValue], sv: &EvalServices<'_>) -> Step<[f64; 6]> {
    let settlement = later_date(site, a, 0, sv)?;
    let maturity = later_date(site, a, 1, sv)?;
    let rates = amounts(site, a, 2)?;
    let frequency = bond_frequency(site, a, 4)?;
    let basis = if given(a, 5) { num_without_logical(site, a, 5)? } else { 0.0 };
    let [coupon, yield_rate] = rates.judged()?;
    if settlement < 1.0 || maturity < 1.0 {
        return fail(WorksheetErrorCode::Num);
    }
    Ok([settlement, maturity, coupon, yield_rate, frequency, basis])
}

fn bond_out(site: &Site<'_>, result: Result<f64, bond::BondCoreEvalError>) -> Step<CalcValue> {
    match result {
        Ok(n) => site.number(n),
        Err(error) => fail(bond::map_bond_core_error_to_ws(&error)),
    }
}

fn bill_out(
    site: &Site<'_>,
    result: Result<f64, bill::DiscountBillYearfracEvalError>,
) -> Step<CalcValue> {
    match result {
        Ok(n) => site.number(n),
        Err(error) => fail(bill::map_discount_bill_yearfrac_error_to_ws(&error)),
    }
}

fn odd_out(site: &Site<'_>, result: Result<f64, odd::OddBondEvalError>) -> Step<CalcValue> {
    match result {
        Ok(n) => site.number(n),
        Err(error) => fail(odd::map_odd_bond_error_to_ws(&error)),
    }
}

/// [`odd_out`] for a price whose subnormal result is published as it is.
fn odd_subnormal_out(site: &Site<'_>, result: Result<f64, odd::OddBondEvalError>) -> Step<CalcValue> {
    super::kit::out_with_subnormal(site, result.map_err(|error| odd::map_odd_bond_error_to_ws(&error)))
}

/// Odd-bond functions validate frequency before reading the optional basis.
fn odd_frequency(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    let frequency = required_num(site, a, index)?;
    if let Err(error) = odd::parse_frequency(frequency) {
        return fail(odd::map_odd_bond_error_to_ws(&error));
    }
    Ok(frequency)
}

/// What follows the dates of an odd-bond function, from argument `from` on: its three amounts, its
/// frequency and its optional basis.
fn odd_terms(site: &Site<'_>, a: &[CalcValue], from: usize) -> Step<([f64; 3], f64, Option<f64>)> {
    let amounts = amounts(site, a, from)?;
    let frequency = odd_frequency(site, a, from + 3)?;
    let basis = if given(a, from + 4) { Some(num_without_logical(site, a, from + 4)?) } else { None };
    Ok((amounts.judged()?, frequency, basis))
}

fn coupon_out(site: &Site<'_>, result: Result<f64, WorksheetErrorCode>) -> Step<CalcValue> {
    match result {
        Ok(n) => site.number(n),
        Err(code) => fail(code),
    }
}

/// A 1900-system serial the kernel returned as a date, in the call's date system: before
/// 1 January 1904 is #NUM! in the 1904 system.
fn date_out(
    site: &Site<'_>,
    sv: &EvalServices<'_>,
    result: Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let serial = match result {
        Ok(serial) => serial,
        Err(code) => return fail(code),
    };
    let Some(environment) = sv.environment() else {
        return Err(site.not_modelled(None));
    };
    match environment.date_system {
        DateSystem::System1900 => site.number(serial),
        DateSystem::System1904 if serial >= OFFSET_1904 => site.number(serial - OFFSET_1904),
        DateSystem::System1904 => fail(WorksheetErrorCode::Num),
    }
}

/// The coupon date the kernel found for dates a day later ([`day_later`]), itself a day less: in a workbook with 1904
/// dates COUPNCD from 28 August 2002 to 27 February 2005 is 30 August 2002.
fn later_date_out(
    site: &Site<'_>,
    sv: &EvalServices<'_>,
    result: Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    date_out(site, sv, result.map(|serial| serial - day_later(sv)))
}

/// A COUP function: its settlement and maturity dates, frequency and basis. The dates are checked
/// before the frequency and basis are read: a settlement that is no date or on or after maturity
/// is #NUM! whatever they hold (Excel 16.0.20430, 2026-10-25, dc-6au: `=COUPDAYBS(1,1,#REF!)`,
/// `=COUPDAYBS(1,1,2,#REF!)`, `=COUPDAYBS(-1,1,#REF!)` and `=COUPDAYBS(2,1,"a")` are #NUM!, while
/// `=COUPDAYBS(1,2,#REF!)` is #REF! and `=COUPDAYBS(1,2,"a")` #VALUE!; the six COUP functions
/// alike).
fn coupon_args(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &EvalServices<'_>,
) -> Step<(f64, f64, f64, Option<f64>)> {
    // A logical date is #VALUE! as it is read, before the dates are compared (Excel 20430,
    // dc-j9k.370/.373: `=COUPDAYSNC(29000,FALSE,4,2)` is #VALUE!, not #NUM!); a frequency that is
    // no 1, 2 or 4 is #NUM! before the basis is read (`=COUPNUM(40000,41000,3,"x")` is #NUM!),
    // and so is a negative basis, before it truncates (dc-j9k.372/.374).
    // Each date is read and checked in turn (sweep280, Excel 16.0.20625: COUPDAYS(#DIV/0!,,2,1) and
    // COUPNUM(#DIV/0!,TRUE,2,1) are #DIV/0!, COUPDAYS(-1,#DIV/0!,2,1) #NUM!).
    let (settlement, maturity) = (bond_date(site, a, 0, sv)?, bond_date(site, a, 1, sv)?);
    if let Err(code) = coupon::check_coupon_dates(settlement, maturity) {
        return fail(code);
    }
    let frequency = required_num(site, a, 2)?;
    if let Err(code) = coupon::check_coupon_frequency(frequency) {
        return fail(code);
    }
    let basis = if given(a, 3) { Some(num_without_logical(site, a, 3)?) } else { None };
    if let Some(value) = basis {
        if let Err(code) = coupon::check_coupon_basis(value) {
            return fail(code);
        }
    }
    Ok((settlement, maturity, frequency, basis))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 price_fn |s, a, sv| {
        let basis = validated_bond_basis(s, a, 6)?;
        let settlement = later_date(s, a, 0, sv)?;
        let maturity = later_date(s, a, 1, sv)?;
        let amounts = amounts(s, a, 2)?;
        let frequency = bond_frequency(s, a, 5)?;
        let [rate, yield_rate, redemption] = amounts.judged()?;
        if settlement < 1.0 || maturity < 1.0 {
            return fail(WorksheetErrorCode::Num);
        }
        // The price is a sum of stored terms, which keeps a subnormal (sweep280, Excel 16.0.20625:
        // PRICE(DATE(2024,7,1),DATE(2025,1,1),5E-308,2,3E-308,1,0) is 1.5000000000000023e-308).
        let price = bond::price_kernel(settlement, maturity, rate, yield_rate, redemption, frequency, Some(basis));
        super::kit::out_with_subnormal(s, price.map_err(|error| bond::map_bond_core_error_to_ws(&error)))
    }
    2 yield_fn |s, a, sv| {
        let basis = validated_bond_basis(s, a, 6)?;
        let settlement = later_date(s, a, 0, sv)?;
        let maturity = later_date(s, a, 1, sv)?;
        let amounts = amounts(s, a, 2)?;
        let frequency = required_num(s, a, 5)?;
        let [rate, price, redemption] = amounts.judged()?;
        bond_out(s, bond::yield_kernel(settlement, maturity, rate, price, redemption, frequency, Some(basis)))
    }
    3 duration_fn |s, a, sv| {
        let [settlement, maturity, coupon, yield_rate, frequency, basis] = duration_args(s, a, sv)?;
        bond_out(s, bond::duration_kernel(settlement, maturity, coupon, yield_rate, frequency, Some(basis)))
    }
    4 mduration_fn |s, a, sv| {
        let [settlement, maturity, coupon, yield_rate, frequency, basis] = duration_args(s, a, sv)?;
        bond_out(s, bond::mduration_kernel(settlement, maturity, coupon, yield_rate, frequency, Some(basis)))
    }
    5 pricemat_fn |s, a, sv| {
        // The optional basis is validated before the required arguments, as YIELD does.
        let basis = validated_bond_basis(s, a, 5)?;
        let (settlement, maturity, issue) = (later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?, later_date(s, a, 2, sv)?);
        let (rate, yield_rate) = (required_handed_on(s, a, 3)?, required_handed_on(s, a, 4)?);
        // The final subtraction can publish a subnormal price (dc-2bxg7).
        let price = bond::pricemat_kernel(settlement, maturity, issue, rate, yield_rate, Some(basis));
        super::kit::out_with_subnormal(s, price.map_err(|error| bond::map_bond_core_error_to_ws(&error)))
    }
    6 yieldmat_fn |s, a, sv| {
        let basis = validated_bond_basis(s, a, 5)?;
        let (settlement, maturity, issue) = (later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?, later_date(s, a, 2, sv)?);
        let (rate, price) = (required_handed_on(s, a, 3)?, required_handed_on(s, a, 4)?);
        bond_out(s, bond::yieldmat_kernel(settlement, maturity, issue, rate, price, Some(basis)))
    }
    7 yielddisc_fn |s, a, sv| {
        // Excel reads and validates the optional basis before its required slots.
        let basis = validated_bond_basis(s, a, 4)?;
        let (settlement, maturity) = (later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?);
        let [price, redemption] = amounts(s, a, 2)?.judged()?;
        bond_out(s, bond::yielddisc_kernel(settlement, maturity, price, redemption, Some(basis)))
    }
    8 accrint_fn |s, a, sv| {
        // Excel 20625 admission order (pairs of defects asked of Excel, dc-j9k.491-.496): each
        // date in turn (a logical is #VALUE!, a negative serial #NUM!), then the rate, par and
        // frequency as numbers (a logical is #VALUE!), the frequency's range, the basis as a
        // number, and only then the rate, par and basis ranges inside the kernel.
        // calc_method is looked at before every other argument: text (even "1") is #VALUE!
        // (dc-j9k.710) and an error is the result (dc-j9k.795, 98 of 98 rows), ahead of every range
        // check and of an error in another argument. Its number is read last.
        if given(a, 7) {
            match a[7].core_ref() {
                crate::value::CoreRef::Text(_) => return fail(WorksheetErrorCode::Value),
                crate::value::CoreRef::Error(code) => return fail(code),
                _ => {}
            }
        }
        let (issue, first, settlement) = (bond_date(s, a, 0, sv)?, bond_date(s, a, 1, sv)?, bond_date(s, a, 2, sv)?);
        // A left-out rate is #N/A before par is read, as in the other bond functions (sweep280,
        // Excel 16.0.20625: ACCRINT(45000,45180,45100,,#DIV/0!,2,0) is #N/A).
        // Excel's number past the largest double is handed on in both, as in ACCRINTM: the interest is
        // then 0 (sweep-ACCRINT-20261222T2035-1).
        let rate = required_handed_on(s, a, 3)?;
        let par = if given(a, 4) {
            super::kit::reject_logical(&a[4])?;
            handed_on(s, a, 4)?
        } else {
            1000.0
        };
        let frequency = bond_frequency(s, a, 5)?;
        let basis = if given(a, 6) { num_without_logical(s, a, 6)? } else { 0.0 };
        // calc_method is TRUE for every number but zero: fractions in (-1, 0) U (0, 1) (Excel 20625,
        // dc-j9k.646, dc-j9k.634), the least subnormal 2^-1074 and 2^-1026 (which IF reads FALSE), and
        // the number past the double range (cfr2 S24, Excel 16.0.20625: with B3 =
        // ROUND(8E+307*2,-308), ACCRINT(44000,45180,45100,0.05,1000,2,0,B3) is 150.69444444444443,
        // the TRUE answer). A blank is 0, FALSE; left out, TRUE.
        let calc_method = if given(a, 7) { num_as_stored(s, a, 7)? != 0.0 } else { true };
        bond_out(s, bond::accrint_kernel(issue, first, settlement, rate, Some(par), frequency, Some(basis), Some(calc_method)))
    }
    // ACCRINTM takes 4 or 5 arguments (dc-mx3x, Excel 16.0.20527, 2026-11-07, Formula2 and Formula
    // alike): `=ACCRINTM(B1,B1,B1)` is refused and `=ACCRINTM(B1,B1,B1,B1)` enters.
    9 accrintm_fn |s, a, sv| {
        let (issue, settlement) = (later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?);
        // The rate and par, the two amounts, hand Excel's number past the largest double on, as
        // PRICEMAT's and YIELDMAT's amounts do: the interest then overflows, which is 0 (Excel
        // 16.0.20625, cfr2 S09, A13 = ROUND(8E+307*2,-308): `=ACCRINTM(A1,A2,A13,1000,0)` is 0);
        // its negative is below 0, #NUM!. Dates and basis stop at it with #NUM!.
        let rate = required_handed_on(s, a, 2)?;
        let par = if given(a, 3) {
            super::kit::reject_logical(&a[3])?;
            handed_on(s, a, 3)?
        } else {
            1000.0
        };
        let basis = if given(a, 4) { num_without_logical(s, a, 4)? } else { 0.0 };
        // A result whose last step is a product or quotient: a subnormal one is +0 (na5 sweep1:
        // ACCRINTM's rate and par, RECEIVED's investment and TBILLEQ's discount at the least or
        // largest subnormal).
        let accrued = bond::accrintm_kernel(issue, settlement, rate, Some(par), Some(basis));
        super::kit::out_flushing_subnormal(s, accrued.map_err(|error| bond::map_bond_core_error_to_ws(&error)))
    }
    10 coupdaybs_fn |s, a, sv| {
        let (settlement, maturity, frequency, b) = coupon_args(s, a, sv)?;
        coupon_out(s, coupon::coupdaybs_kernel(settlement + day_later(sv), maturity + day_later(sv), frequency, b))
    }
    11 coupdays_fn |s, a, sv| {
        let (settlement, maturity, frequency, b) = coupon_args(s, a, sv)?;
        coupon_out(s, coupon::coupdays_kernel(settlement + day_later(sv), maturity + day_later(sv), frequency, b))
    }
    12 coupdaysnc_fn |s, a, sv| {
        let (settlement, maturity, frequency, b) = coupon_args(s, a, sv)?;
        coupon_out(s, coupon::coupdaysnc_kernel(settlement + day_later(sv), maturity + day_later(sv), frequency, b))
    }
    13 coupncd_fn |s, a, sv| {
        let (settlement, maturity, frequency, b) = coupon_args(s, a, sv)?;
        later_date_out(s, sv, coupon::coupncd_kernel(settlement + day_later(sv), maturity + day_later(sv), frequency, b))
    }
    14 coupnum_fn |s, a, sv| {
        let (settlement, maturity, frequency, b) = coupon_args(s, a, sv)?;
        coupon_out(s, coupon::coupnum_kernel(settlement, maturity, frequency, b))
    }
    15 couppcd_fn |s, a, sv| {
        let (settlement, maturity, frequency, b) = coupon_args(s, a, sv)?;
        later_date_out(s, sv, coupon::couppcd_kernel(settlement + day_later(sv), maturity + day_later(sv), frequency, b))
    }
    16 disc_fn |s, a, sv| {
        let (settlement, maturity, x, y, basis) = security_arguments(s, a, sv)?;
        bill_out(s, bill::disc_kernel(settlement, maturity, x, y, basis))
    }
    17 intrate_fn |s, a, sv| {
        let (settlement, maturity, x, y, basis) = security_arguments(s, a, sv)?;
        bill_out(s, bill::intrate_kernel(settlement, maturity, x, y, basis))
    }
    18 received_fn |s, a, sv| {
        let (settlement, maturity, x, y, basis) = security_arguments(s, a, sv)?;
        let received = bill::received_kernel(settlement, maturity, x, y, basis);
        super::kit::out_flushing_subnormal(s, received.map_err(|error| bill::map_discount_bill_yearfrac_error_to_ws(&error)))
    }
    19 pricedisc_fn |s, a, sv| {
        let (settlement, maturity, x, y, basis) = security_arguments(s, a, sv)?;
        // A subnormal price is published (Excel 16.0.20625, lane fxc1: 6.405e-309).
        let price = bill::pricedisc_kernel(settlement, maturity, x, y, basis);
        super::kit::out_with_subnormal(s, price.map_err(|error| bill::map_discount_bill_yearfrac_error_to_ws(&error)))
    }
    20 tbilleq_fn |s, a, sv| {
        let [settlement, maturity, rate] = bill_arguments(s, a, sv)?;
        let equivalent = bill::tbilleq_kernel(settlement, maturity, rate);
        super::kit::out_flushing_subnormal(s, equivalent.map_err(|error| bill::map_discount_bill_yearfrac_error_to_ws(&error)))
    }
    21 tbillprice_fn |s, a, sv| {
        let [settlement, maturity, rate] = bill_arguments(s, a, sv)?;
        bill_out(s, bill::tbillprice_kernel(settlement, maturity, rate))
    }
    22 tbillyield_fn |s, a, sv| {
        let [settlement, maturity, rate] = bill_arguments(s, a, sv)?;
        bill_out(s, bill::tbillyield_kernel(settlement, maturity, rate))
    }
    23 oddfprice_fn |s, a, sv| {
        let dates = [later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?, later_date(s, a, 2, sv)?, later_date(s, a, 3, sv)?];
        let (amounts, frequency, basis) = odd_terms(s, a, 4)?;
        // A sum of stored terms, as PRICE.
        let price = odd::oddfprice_kernel(dates[0], dates[1], dates[2], dates[3], amounts[0], amounts[1], amounts[2], frequency, basis);
        super::kit::out_with_subnormal(s, price.map_err(|error| odd::map_odd_bond_error_to_ws(&error)))
    }
    24 oddfyield_fn |s, a, sv| {
        let dates = [later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?, later_date(s, a, 2, sv)?, later_date(s, a, 3, sv)?];
        // ODDFYIELD keeps frequency before basis, unlike YIELD.
        let ([rate, price, redemption], frequency, basis) = odd_terms(s, a, 4)?;
        odd_out(s, odd::oddfyield_kernel(dates[0], dates[1], dates[2], dates[3], rate, price, redemption, frequency, basis))
    }
    25 oddlprice_fn |s, a, sv| {
        let dates = [later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?, later_date(s, a, 2, sv)?];
        let (amounts, frequency, basis) = odd_terms(s, a, 3)?;
        // Its last step is a difference, which keeps a result below the normal range.
        odd_subnormal_out(s, odd::oddlprice_kernel(dates[0], dates[1], dates[2], amounts[0], amounts[1], amounts[2], frequency, basis))
    }
    26 oddlyield_fn |s, a, sv| {
        let dates = [later_date(s, a, 0, sv)?, later_date(s, a, 1, sv)?, later_date(s, a, 2, sv)?];
        let (amounts, frequency, basis) = odd_terms(s, a, 3)?;
        odd_out(s, odd::oddlyield_kernel(dates[0], dates[1], dates[2], amounts[0], amounts[1], amounts[2], frequency, basis))
    }
}
