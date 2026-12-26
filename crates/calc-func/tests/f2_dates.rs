//! F2 (dc-ip6): the date and time functions, the number-format functions (TEXT, VALUE, FIXED,
//! DOLLAR, NUMBERVALUE), the host-fact functions, ADDRESS, the database functions and the other
//! text functions, called through `calc_func::invoke` in a calculation environment. Expected
//! values are Excel's (16.0.20430 on this machine, Windows region en-ZA but with `.` and a space as
//! separators, not its own decimal comma; "Excel:" rows read ad hoc through COM), Microsoft's documented examples, or
//! OxFunc's tests (OxFunc 6fca3518, functions/).

mod f1_support;

use calc_func::HostFacts;
use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
use calc_func::value::{CalcValue, CellKey, SheetId, WorksheetErrorCode::*};
use f1_support::*;

/// Excel 20527 format-flag boundary and independent controls for both text renderers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn value_and_array_to_text_use_tolerant_format_flag() {
    for name in ["VALUETOTEXT", "ARRAYTOTEXT"] {
        error(call(name, vec![t("abc"), n(-0.5)]), Value);
        text(call(name, vec![t("abc"), n(-1e-12)]), "abc");
        error(call(name, vec![t("abc"), n(2.0 - 1e-8)]), Value);
    }
    text(call("VALUETOTEXT", vec![t("abc"), n(1.0 - 1e-8)]), "\"abc\"");
    text(call("ARRAYTOTEXT", vec![t("abc"), n(1.0 - 1e-8)]), "{\"abc\"}");
    text(call("VALUETOTEXT", vec![e(Ref), n(0.0)]), "#REF!");
    error(call("ARRAYTOTEXT", vec![e(Ref), n(-0.5)]), Ref);
}

/// This machine's settings: en-ZA with `.` and a space, the 1900 date system, and a clock in
/// 2026 (VALUE("1/2") read 2 January 2026).
fn host() -> CalcEnvironment {
    host_with_group(" ")
}

fn host_with_group(group: &str) -> CalcEnvironment {
    CalcEnvironment {
        compatibility_version: 1,
        excel_version: calc_func::ExcelVersion::NEWEST,
        date_system: DateSystem::System1900,
        profile: Some(
            FormatProfile::for_culture("en-ZA")
                .unwrap()
                .with_separators(".", group)
                .unwrap(),
        ),
        now: Some(46318.6),
    }
}

fn c(
    env: &CalcEnvironment,
    spelling: &str,
    args: Vec<CalcValue>,
) -> Result<CalcValue, calc_func::FunctionFault> {
    call_in(env, None, None, spelling, args)
}

/// Excel 20625 en-ZA (dc-3k5n, Touchstone). The 255-unit limit applies
/// before trimming, including when a locale is needed to read the text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_text_width_before_locale_coercion() {
    let env = host();
    for (function, left, right, expected) in [
        ("ABS", "12", "%", 0.12),
        ("ABS", "R", "42", 42.0),
        ("YEAR", "16", "January 2001", 2001.0),
        ("DATEVALUE", "2001-01-16", "", 36907.0),
        ("TIMEVALUE", "2001-01-16", "12:00", 0.5),
        ("ABS", " 16", "Jan 1:00", f64::from_bits(0x40e2_0481_c71c_71c7)),
    ] {
        let padded = |width: usize| {
            let spaces = " ".repeat(width - left.len() - right.len());
            t(&format!("{left}{spaces}{right}"))
        };
        exact(c(&env, function, vec![padded(255)]), expected);
        error(c(&env, function, vec![padded(256)]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n, Touchstone). Typographic spaces and
/// the paragraph separator neither trim nor separate numeric fields.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_text_rejects_typographic_spaces() {
    let mut env = host();
    env.profile = Some(env.profile.unwrap().with_separators(".", ",").unwrap());
    for space in ('\u{2000}'..='\u{200a}').chain(['\u{2029}']) {
        for (function, input) in [
            ("ABS", format!("{space}12")),
            ("VALUE", format!("1{space}234")),
            ("YEAR", format!("1{space}Jan 2001")),
            ("DATEVALUE", format!("2001/01/16{space}13:15")),
            ("TIMEVALUE", format!("3{space}pm")),
        ] {
            error(c(&env, function, vec![t(&input)]), Value);
        }
    }
    exact(c(&env, "ABS", vec![t(" 12")]), 12.0);
    exact(c(&env, "YEAR", vec![t("1 Jan 2001")]), 2001.0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dates_without_an_environment_are_refused() {
    refused(call("DATE", vec![n(2024.0), n(1.0), n(15.0)]));
    refused(call("YEAR", vec![n(45000.0)]));
    refused(call("TEXT", vec![n(1.0), t("0.00")]));
}

/// Excel 16.0.20625 rejects out-of-range dates and rounds serials just below a whole day.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn days360_validates_and_rounds_serials() {
    let env = host();
    for invalid in [f64::MAX, 2_958_466.0, 2_958_466.0 - 0.000_005, -f64::EPSILON] {
        for method in [false, true] {
            error(c(&env, "DAYS360", vec![n(invalid), n(1.0), b(method)]), Num);
            error(c(&env, "DAYS360", vec![n(1.0), n(invalid), b(method)]), Num);
        }
    }
    let before = |day: f64| n(f64::from_bits(day.to_bits() - 1));
    exact(c(&env, "DAYS360", vec![n(45351.0), before(45716.0)]), 358.0);
    exact(c(&env, "DAYS360", vec![before(60.0), n(0.0)]), -60.0);
    exact(c(&env, "DAYS360", vec![n(0.0), before(1.0), b(true)]), 1.0);
    exact(c(&env, "DAYS360", vec![n(0.0), n(1.0 - 0.000_006)]), 0.0);
    exact(c(&env, "DAYS360", vec![n(45351.0), n(45381.0), t("TRUE")]), 31.0);
    error(c(&env, "DAYS360", vec![n(45351.0), n(45381.0), t("0.1")]), Value);
}

/// Excel 16.0.20625 checks DATEDIF's calendar serials before doing even a day count.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn datedif_checks_calendar_serials() {
    let env = host();
    for unit in ["d", "m"] {
        error(c(&env, "DATEDIF", vec![n(0.0), n(f64::MAX), t(unit)]), Num);
        error(c(&env, "DATEDIF", vec![n(-f64::EPSILON), n(1.0), t(unit)]), Num);
    }
    let before_march = f64::from_bits(61.0_f64.to_bits() - 1);
    exact(c(&env, "DATEDIF", vec![n(1.0), n(before_march), t("d")]), 59.0);
    exact(c(&env, "DATEDIF", vec![n(1.0), n(before_march), t("m")]), 2.0);
    exact(c(&env, "DATEDIF", vec![n(60.0), n(61.0), t("md")]), 1.0);
    exact(c(&env, "DATEDIF", vec![n(60.0), n(61.0), t("yd")]), 1.0);
    error(c(&env, "DATEDIF", vec![n(1.0), n(2.0), t(" d ")]), Num);
    for (start, end, days) in [
        (43890.0, 44256.0, 0.0),
        (43890.0, 44561.0, 306.0),
        (43702.0, 45133.0, 336.0),
        (43521.0, 45579.0, 231.0),
    ] {
        exact(c(&env, "DATEDIF", vec![n(start), n(end), t("yd")]), days);
    }
}

/// Excel 16.0.20625 admits equal truncated dates even when fractional rounding reverses them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn datedif_uses_excel_leap_rules_when_rounding_reverses_a_day() {
    let env = host();
    for (unit, expected) in [
        ("d", 0.0),
        ("m", -1.0),
        ("y", -1.0),
        ("md", 30.0),
        ("yd", 365.0),
        ("ym", 11.0),
    ] {
        exact(c(&env, "DATEDIF", vec![n(1.999999), n(1.5), t(unit)]), expected);
    }
    for (calendar_day, expected) in [
        (62.0_f64, 365.0), // March 1900 includes Excel's fictitious leap day.
        (45000.0, 364.0), // March 2023 uses the start year's calendar.
        (45261.0, 365.0), // December 2023 uses the following leap year.
        (45366.0, 365.0), // March 2024 uses the start year's calendar.
        (72776.0, 365.0), // April 2099 treats 2100 as a leap year for this remainder.
        (73141.0, 364.0), // April 2100 uses the following ordinary year.
    ] {
        let before = f64::from_bits(calendar_day.to_bits() - 1);
        exact(c(&env, "DATEDIF", vec![n(before), n(calendar_day - 0.5), t("yd")]), expected);
    }
}

/// Excel 16.0.20625.20142, dc-ztvv.26.127: the YD projection beginning in
/// April or later uses the four-year cycle when it crosses February.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn datedif_yd_projection_crosses_the_century_leap_day() {
    let env = host();
    for (start, end, days) in [
        (73020.0, 73384.0, 365.0), // December 1, 2099 to November 30, 2100.
        (73050.0, 73414.0, 365.0), // December 31, 2099 to December 30, 2100.
        (72774.0, 73110.0, 336.0), // A March start uses the ordinary calendar.
        (72776.0, f64::from_bits(0x40f1_d95f_fff9_ee8d), 333.0),
        (72776.0, f64::from_bits(0x40f1_d95f_fff9_ee8e), 335.0),
        (72805.0, 73110.0, 305.0), // Borrow February from 2100.
        (36187.0, 36586.0, 34.0), // Borrow across a real leap day.
        (36552.0, 36951.0, 33.0), // Borrow across an ordinary February.
        (182592.0, 182957.0, 365.0), // The real 2400 leap day counts once.
    ] {
        exact(c(&env, "DATEDIF", vec![n(start), n(end), t("YD")]), days);
    }
}

/// In a workbook with 1904 dates YEARFRAC counts from and to the day after each date (Excel 16.0.20625.20232, en-ZA,
/// 2026-12-24; the first pair is 15 January to 31 March 2002), with each basis from 0 to 4; DAYS360 does not.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ztvv__yearfrac_of_1904_dates_counts_a_day_later() {
    let env = CalcEnvironment::dates(DateSystem::System1904);
    for (start, end, bases) in [
        (35809.0, 35884.0, [0x3fca_aaaa_aaaa_aaab, 0x3fca_4d26_9349_a4d2, 0x3fca_aaaa_aaaa_aaab, 0x3fca_4d26_9349_a4d2, 0x3fca_aaaa_aaaa_aaab]),
        (35795.0, 35824.0, [0x3fb4_9f49_f49f_49f5, 0x3fb4_56f8_48f1_4570, 0x3fb4_9f49_f49f_49f5, 0x3fb4_56f8_48f1_4570, 0x3fb3_e93e_93e9_3e94]),
        (35795.0, 35825.0, [0x3fb4_9f49_f49f_49f5, 0x3fb5_0a85_42a1_50a8, 0x3fb5_5555_5555_5555, 0x3fb5_0a85_42a1_50a8, 0x3fb4_9f49_f49f_49f5]),
        (35824.0, 35884.0, [0x3fc5_b05b_05b0_5b06, 0x3fc5_0a85_42a1_50a8, 0x3fc5_5555_5555_5555, 0x3fc5_0a85_42a1_50a8, 0x3fc5_b05b_05b0_5b06]),
        (35825.0, 35884.0, [0x3fc5_5555_5555_5555, 0x3fc4_b0be_c5c9_4b0c, 0x3fc4_fa4f_a4fa_4fa5, 0x3fc4_b0be_c5c9_4b0c, 0x3fc5_5555_5555_5555]),
        (35825.0, 35853.0, [0x3fb5_5555_5555_5555, 0x3fb3_a36b_4f41_3a37, 0x3fb3_e93e_93e9_3e94, 0x3fb3_a36b_4f41_3a37, 0x3fb5_5555_5555_5555]),
        (35853.0, 35884.0, [0x3fb5_5555_5555_5555, 0x3fb5_be12_3c51_5be1, 0x3fb6_0b60_b60b_60b6, 0x3fb5_be12_3c51_5be1, 0x3fb5_5555_5555_5555]),
        (36584.0, 36949.0, [0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000, 0x3ff0_38e3_8e38_e38e, 0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000]),
        (35793.0, 35824.0, [0x3fb5_5555_5555_5555, 0x3fb5_be12_3c51_5be1, 0x3fb6_0b60_b60b_60b6, 0x3fb5_be12_3c51_5be1, 0x3fb5_5555_5555_5555]),
        (36525.0, 36890.0, [0x3fef_e93e_93e9_3e94, 0x3fef_e99e_1395_aedd, 0x3ff0_38e3_8e38_e38e, 0x3ff0_0000_0000_0000, 0x3fef_e93e_93e9_3e94]),
        (35795.0, 36159.0, [0x3fef_e93e_93e9_3e94, 0x3fef_e98e_60c9_fe99, 0x3ff0_2d82_d82d_82d8, 0x3fef_e98e_60c9_fe99, 0x3fef_e93e_93e9_3e94]),
    ] {
        for (basis, bits) in bases.into_iter().enumerate() {
            exact(c(&env, "YEARFRAC", vec![n(start), n(end), n(basis as f64)]), f64::from_bits(bits));
        }
    }
    exact(c(&env, "DAYS360", vec![n(35795.0), n(36159.0)]), 360.0);
}

/// The bond functions and YEARFRAC in a workbook with 1904 dates: 525 answers of
/// Excel 16.0.20625.20232 (en-ZA, 2026-12-24). Each line is the function, its arguments with the dates as 1904
/// serials, and the result's bits or #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ztvv__bond_functions_of_1904_dates_have_excels_bits() {
    let env = CalcEnvironment::dates(DateSystem::System1904);
    let mut wrong = Vec::new();
    for line in include_str!("fixtures/bond_functions_1904.tsv").lines() {
        let [name, arguments, bits] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("three fields: {line}");
        };
        let numbers = arguments.split(',').map(|a| n(a.parse().expect("a number"))).collect();
        let expected = bits.strip_prefix("0x").map(|bits| u64::from_str_radix(bits, 16).expect("bits"));
        let actual = c(&env, name, numbers);
        let same = match (actual.as_ref().map(CalcValue::core_ref), expected) {
            (Ok(calc_func::value::CoreRef::Number(number)), Some(expected)) => number.to_bits() == expected,
            (Ok(calc_func::value::CoreRef::Error(code)), None) => code == calc_func::value::WorksheetErrorCode::Num,
            _ => false,
        };
        if !same {
            wrong.push(format!("{line}: {actual:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Excel 16.0.20625 treats 28 February 1900 as the month end for YEARFRAC basis 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yearfrac_us_day_count_uses_the_gregorian_february_end() {
    let env = host();
    error(c(&env, "YEARFRAC", vec![n(7909.0), n(12681.0), n(-0.25)]), Num);
    exact(c(&env, "YEARFRAC", vec![n(59.0), n(60.0)]), -1.0 / 360.0);
    exact(c(&env, "YEARFRAC", vec![n(59.0), n(61.0)]), 1.0 / 360.0);
    exact(c(&env, "YEARFRAC", vec![n(89.0), n(60.0)]), 30.0 / 360.0);
    exact(c(&env, "YEARFRAC", vec![n(44985.0), n(45016.0)]), 31.0 / 360.0);
    error(c(&env, "YEARFRAC", vec![n(-1.0), n(45100.0), b(false)]), Value);
    error(c(&env, "YEARFRAC", vec![e(NA), n(45100.0), n(-1.0)]), Num);
    error(c(&env, "YEARFRAC", vec![n(-1.0), n(45100.0), e(Ref)]), Ref);
}

/// Excel 16.0.20625 rejects negative fractional holidays before truncating them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn business_days_check_holiday_serials_before_truncation() {
    let env = host();
    for (name, second) in [
        ("NETWORKDAYS", 45001.0),
        ("NETWORKDAYS.INTL", 45001.0),
        ("WORKDAY", 2.0),
        ("WORKDAY.INTL", 2.0),
    ] {
        for holiday in [n(-0.25), arr(vec![vec![45001.0], vec![-0.25]])] {
            let mut args = vec![n(45000.0), n(second)];
            if name.ends_with(".INTL") {
                args.push(n(1.0));
            }
            args.push(holiday);
            error(c(&env, name, args), Num);
        }
    }
}

/// Excel 16.0.20625 (ww29 lx1c, dc-2ay90): a holiday cell holding text (even ""), a logical, in an array
/// is #VALUE! in WORKDAY, WORKDAY.INTL, NETWORKDAYS and NETWORKDAYS.INTL; blank cells are skipped.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn business_day_holiday_text_and_logical_cells_are_value_and_blanks_are_skipped() {
    let env = host();
    let cells = |rows: Vec<Vec<CalcValue>>| CalcValue::array(calc_func::value::CalcArray::from_rows(rows).unwrap());
    for (name, second) in [
        ("NETWORKDAYS", 45010.0),
        ("NETWORKDAYS.INTL", 45010.0),
        ("WORKDAY", 3.0),
        ("WORKDAY.INTL", 3.0),
    ] {
        let call = |holidays: CalcValue| {
            let mut args = vec![n(45000.0), n(second)];
            if name.ends_with(".INTL") {
                args.push(n(1.0));
            }
            args.push(holidays);
            c(&env, name, args)
        };
        for bad in [t("bad"), t(""), b(true)] {
            error(call(cells(vec![vec![bad.clone()]])), Value);
            error(call(cells(vec![vec![bad.clone()], vec![n(45001.0)]])), Value);
        }
        // Blank cells hold no holiday.
        let blank = CalcValue::empty();
        let with_blank = call(cells(vec![vec![blank.clone()]]));
        let without = call(cells(vec![vec![n(1.0)]]));
        assert_eq!(format!("{with_blank:?}"), format!("{without:?}"), "{name} blank vs a harmless holiday");
    }
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-j9k.679): WORKDAY.INTL decodes a weekend given as text before it
/// reads the holidays, so an invalid mask ("a", "", seven 1s) is #VALUE! even beside holidays that are
/// out of range (negative or huge: #NUM! with a valid weekend, number or mask). 16 of 84 probed rows differed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workday_intl_text_weekend_is_decoded_before_the_holidays_dc_j9k_679() {
    let env = host();
    let cells = |values: &[f64]| {
        CalcValue::array(calc_func::value::CalcArray::from_rows(vec![values.iter().map(|v| n(*v)).collect()]).unwrap())
    };
    let call = |weekend: CalcValue, holidays: CalcValue| c(&env, "WORKDAY.INTL", vec![n(36496.0), n(32.0), weekend, holidays]);
    for bad_weekend in [t("a"), t(""), t("1111111")] {
        for holidays in [vec![-0.5, -37005.6, -3777.5], vec![-1.0], vec![36500.0], vec![0.0], vec![-1e10], vec![1e10]] {
            error(call(bad_weekend.clone(), cells(&holidays)), Value);
        }
    }
    // A valid weekend leaves the holiday range check to answer #NUM!.
    for weekend in [t("0000011"), n(1.0)] {
        error(call(weekend.clone(), cells(&[-1.0])), Num);
        error(call(weekend.clone(), cells(&[1e10])), Num);
        assert!(call(weekend.clone(), cells(&[36500.0])).is_ok());
    }
}

/// Excel 16.0.20625 (rf7, dc-2ay90 follow-up; broker sheet-case probes): a holiday held as text is read
/// as a number or a date the way an argument is ("45001", "45001 ", "45001.5", "4500100%", "2023-03-16"
/// all name 2023-03-16 in a cell, an array or a direct value), text that no reading accepts is #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn business_day_holiday_text_is_read_as_a_number_or_date() {
    let env = host();
    let cells = |rows: Vec<Vec<CalcValue>>| CalcValue::array(calc_func::value::CalcArray::from_rows(rows).unwrap());
    for (name, second) in [
        ("NETWORKDAYS", 45009.0),
        ("NETWORKDAYS.INTL", 45009.0),
        ("WORKDAY", 5.0),
        ("WORKDAY.INTL", 5.0),
    ] {
        let call = |holidays: CalcValue| {
            let mut args = vec![n(45000.0), n(second)];
            if name.ends_with(".INTL") {
                args.push(n(1.0));
            }
            args.push(holidays);
            c(&env, name, args)
        };
        let expected = format!("{:?}", call(n(45001.0)));
        for text in ["45001", "45001 ", "45001.5", "4500100%", "2023-03-16", "2023/03/16"] {
            assert_eq!(format!("{:?}", call(cells(vec![vec![t(text)]]))), expected, "{name} array {text:?}");
            assert_eq!(format!("{:?}", call(cells(vec![vec![t(text)], vec![n(1.0)]]))), expected, "{name} {text:?} + 1");
            assert_eq!(format!("{:?}", call(t(text))), expected, "{name} direct {text:?}");
        }
        for bad in ["bad", "", " ", "TRUE", "0x1"] {
            error(call(cells(vec![vec![t(bad)]])), Value);
        }
    }
}

/// Excel 16.0.20625 reads a weekend string as a seven-day mask and a blank cell as code zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn intl_business_days_distinguish_weekend_argument_kinds() {
    let env = host();
    for (name, second, expected) in [
        ("NETWORKDAYS.INTL", 45001.0, 2.0),
        ("WORKDAY.INTL", 2.0, 45002.0),
    ] {
        let with_weekend = |kind| c(&env, name, vec![n(45000.0), n(second), kind]);
        error(with_weekend(t("1")), Value);
        error(with_weekend(CalcValue::empty()), Num);
        exact(with_weekend(missing()), expected);
        exact(with_weekend(n(1.0)), expected);
    }
}

/// Excel 20527: an invalid year cannot wrap to 1900 or be rescued from 10000 by a negative month.
/// Negative years within the ordinary range still normalize with their month before the serial check.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_years_do_not_wrap_or_clip_before_month_normalization() {
    for system in [DateSystem::System1900, DateSystem::System1904] {
        let env = CalcEnvironment { date_system: system, ..host() };
        for (year, month, day) in [
            (10000.0, -1.0, -307.0),
            (10000.0, -12.0, 1.0),
            (65536.0, -12.0, 1.0),
            (1e100, -12.0, 1.0),
            (-65536.0, 1.0, 1.0),
            (-65537.000001, 32766.0, 1.0),
            (-2147481748.0, 1.0, 1.0),
            (-8589934592.000002, 1.0, 1.0),
            (-1e100, 1.0, 1.0),
        ] {
            error(c(&env, "DATE", vec![n(year), n(month), n(day)]), Num);
        }
    }
    exact(c(&host(), "DATE", vec![n(-1.0), n(13.0), n(1.0)]), 1.0);
    exact(c(&host(), "DATE", vec![n(9999.0), n(1.0), n(1.0)]), 2958101.0);
}

/// Excel 20527 distinguishes numeric text, empty text, blank cells, and date strings; without a
/// locale profile a date string is not read.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_and_empty_text_is_no_date_or_time() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    for name in ["DATEVALUE", "TIMEVALUE"] {
        let target = catalogue().resolve_surface(Notation::Call, name).unwrap();
        for value in ["", "  ", "TRUE", "May", "abc def", "-0.97918323", "1e2", "+123.45"] {
            let mode = NumericMode::Fast;
            let env = host_with_group("\u{a0}");
            let mut services = EvalServices::new(&mode).with_environment(&env);
            error(
                invoke(target, &mut Given(vec![t(value)]), &mut services, &mut FunctionCallScratch::new()),
                Value,
            );
        }
        let mode = NumericMode::Fast;
        let mut services = EvalServices::new(&mode);
        refused(invoke(
            target,
            &mut Given(vec![t("2024/01/05")]),
            &mut services,
            &mut FunctionCallScratch::new(),
        ));
    }
    assert_excel_capture(
        call("VALUE", vec![t("")]),
        include_bytes!("captures/catalogue/sections/f2_rows.capture.json"),
        "f2_rows",
        50,
        4,
    );
    error(call("VALUE", vec![t("hello")]), Value);
    exact(call("VALUE", vec![CalcValue::empty()]), 0.0);
    refused(call("DATEVALUE", vec![t("1.5")]));
}

/// Excel 20527: empty patterns match boundaries; a leading quantifier is invalid.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn empty_and_invalid_regex_patterns() {
    assert_eq!(call("REGEXTEST", vec![t("a😀b"), t("")]).unwrap().as_logical(), Some(true));
    text(call("REGEXEXTRACT", vec![t("ab"), t("")]), "");
    let result = call("REGEXEXTRACT", vec![t("ab"), t(""), n(1.0)]).unwrap();
    let array = result.as_array().unwrap();
    assert_eq!((array.shape().rows, array.shape().cols), (1, 3));
    for col in 0..3 {
        assert_eq!(array.get(0, col).unwrap().as_text().unwrap().to_string_lossy(), "");
    }
    for (occurrence, expected) in [(0.0, "XaXbX"), (2.0, "aXb"), (-1.0, "abX")] {
        text(call("REGEXREPLACE", vec![t("ab"), t(""), t("X"), n(occurrence)]), expected);
    }
    for pattern in ["*", "+abc", "?a"] {
        error(call("REGEXTEST", vec![t("abc"), t(pattern)]), Value);
        error(call("REGEXEXTRACT", vec![t("abc"), t(pattern)]), Value);
        error(call("REGEXREPLACE", vec![t("abc"), t(pattern), t("X")]), Value);
    }
    assert_eq!(call("REGEXTEST", vec![t("aaa"), t("a*")]).unwrap().as_logical(), Some(true));
    // A lazy optional reads (dc-zmk.12): it matches the empty string.
    assert_eq!(call("REGEXTEST", vec![t("aaa"), t("a??")]).unwrap().as_logical(), Some(true));
}

/// Excel 20527 empty-pattern replacement positions at CRLF, UTF-16 and leading LF boundaries.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn empty_regex_replace_boundaries() {
    let cases = [
        ("a\r\nb", "X", 0.0, "XaX\rX\nbX"),
        ("\r\n", "X", -1.0, "\r\nX"),
        ("\r\n\r\n", "X", -2.0, "\r\n\rX\n"),
        ("\r\nA", "X", 3.0, "\r\nAX"),
        ("\r\nA", "X", 4.0, "\r\nA"),
        ("a😀b", "X", 1.0, "Xa😀b"),
        ("a😀b", "X", 2.0, "aX😀b"),
        ("\n😀", "X", 2.0, "\nX😀"),
        ("\n\tA0中中ñ0中 0中+", "X", 3.0, "\n\tAX0中中ñ0中 0中+"),
        ("\n中 bb\t中éb\n0\t中", "_", 3.0, "\n中 _bb\t中éb\n0\t中"),
        ("\nñ\n0中b0\nAAbé ", "X", 3.0, "\nñ\nX0中b0\nAAbé "),
        ("\n\n中 \n\t 中éñ0\n中", "_", 0.0, "_\n\n_中_ _\n_\t_ _中_é_ñ_0_\n_中_"),
        ("\n\t+bé中\tA中é 中\t", "X", 3.0, "\n\t+Xbé中\tA中é 中\t"),
        ("\naaaaaaaaaaa", "X", 2.0, "\nXaaaaaaaaaaa"),
        ("\naaaaaaaaaaaaa", "X", 2.0, "\nXaaaaaaaaaaaaa"),
    ];
    let replace = |input, replacement, occurrence| {
        call("REGEXREPLACE", vec![t(input), t(""), t(replacement), n(occurrence)])
    };
    for (input, replacement, occurrence, expected) in cases {
        text(replace(input, replacement, occurrence), expected);
    }
    for occurrence in [0.0, 3.0, 4.0, -1.0, -3.0] {
        error(replace("a😀b", "X", occurrence), Value);
    }
}

/// Excel 20527 checks REPT's sign before truncation and bounds empty-text counts separately.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rept_count_sign_and_empty_text_limit() {
    for value in ["", "x", "😀"] {
        for count in [-1.0, -0.5, -1e-100, -f64::MIN_POSITIVE] {
            error(call("REPT", vec![t(value), n(count)]), Value);
        }
    }
    text(call("REPT", vec![t("x"), n(0.999)]), "");
    text(call("REPT", vec![t("x"), n(1.999)]), "x");
    for count in [32768.0, 45000.0, 2_147_483_647.5] {
        text(call("REPT", vec![t(""), n(count)]), "");
        text(call("REPT", vec![missing(), n(count)]), "");
    }
    error(call("REPT", vec![t(""), n(2_147_483_648.0)]), Value);
    error(call("REPT", vec![t("x"), n(32768.0)]), Value);
    error(call("REPT", vec![t("😀"), n(16384.0)]), Value);
    // A text of more than 255 UTF-16 units is #VALUE! for every count (Excel 16.0.20625,
    // sweep280 text/round17 rp1, fl1: `LEN(REPT(<255 a's>,1))` 255, `LEN(REPT(<254 a's>&"c",2))`
    // 510, `REPT(<256 units>,0)` #VALUE!, `LEN(REPT(<127 emoji>&"a",1))` 128,
    // `REPT(<128 emoji>,1)` #VALUE!, `REPT(<256 units>,1/0)` #DIV/0!).
    let a255 = "a".repeat(255);
    text(call("REPT", vec![t(&a255), n(1.0)]), &a255);
    let a254c = format!("{}c", "a".repeat(254));
    text(call("REPT", vec![t(&a254c), n(2.0)]), &a254c.repeat(2));
    let emoji_a = format!("{}a", "😀".repeat(127));
    text(call("REPT", vec![t(&emoji_a), n(1.0)]), &emoji_a);
    error(call("REPT", vec![t(&"😀".repeat(128)), n(1.0)]), Value);
    for count in [0.0, 0.5, 1.0, 2.0] {
        error(call("REPT", vec![t(&"a".repeat(256)), n(count)]), Value);
    }
    error(call("REPT", vec![t(&"a".repeat(256)), e(Div0)]), Div0);
}

/// Excel 20527: instance floor, delimiter bounds, empty delimiters and fallback coercion.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_delimiters_instance_and_fallback() {
    text(call("TEXTBEFORE", vec![t("a-b-c"), t("-"), n(-0.5)]), "a-b");
    text(call("TEXTAFTER", vec![t("a-b-c"), t("-"), n(-0.5)]), "c");
    let just_below_one = f64::from_bits(1.0_f64.to_bits() - 1);
    text(call("TEXTBEFORE", vec![t("a-b-c"), t("-"), n(just_below_one)]), "a");
    for name in ["TEXTBEFORE", "TEXTAFTER"] {
        error(call(name, vec![t("abc"), t("zz"), n(3.0)]), Value);
        error(call(name, vec![t("a"), t("zz"), n(1.0)]), Value);
        error(call(name, vec![t("a"), t("zz")]), NA);
        error(call(name, vec![t("abc"), t(""), n(0.0)]), Value);
        text(call(name, vec![t("abc"), t("Z"), n(1.0), n(0.0), n(0.0), n(0.5)]), "0.5");
        text(call(name, vec![t("abc"), t("Z"), n(1.0), n(0.0), n(0.0), b(true)]), "TRUE");
        error(call(name, vec![t("abc"), t("Z"), n(1.0), n(0.0), n(0.0), e(Div0)]), Div0);
    }
    text(call("TEXTBEFORE", vec![t("a"), t(""), n(100.0)]), "a");
    text(call("TEXTAFTER", vec![t("a"), t(""), n(100.0)]), "");
    text(call("TEXTBEFORE", vec![t("abc"), t(""), n(-100.0)]), "abc");
    text(call("TEXTAFTER", vec![t("abc"), t(""), n(100.0)]), "abc");
    text(call("TEXTAFTER", vec![t("abc"), t(""), n(1e100)]), "abc");
    text(call("TEXTBEFORE", vec![t("abc"), t(""), n(-1e100)]), "abc");
    text(call("TEXTBEFORE", vec![t("a-b"), t("-"), n(1.0), n(0.0), n(0.0), e(Div0)]), "a");
    error(call("TEXTAFTER", vec![t("abc"), t("Z"), n(1.0), n(2.0), e(Null)]), Null);
    error(call("TEXTBEFORE", vec![t("abc"), t("Z"), e(NA), n(2.0), e(Null)]), NA);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![e(Div0)]);
    let delimiter = sheet.area(1, 1, 1, 1);
    error(
        call_on(&mut sheet, "TEXTAFTER", vec![t("abc"), delimiter, n(1.0), n(2.0), e(Null)]),
        Div0,
    );
}

/// Excel 16.0.20527, typed Value2 calls: argument errors win in order and a logical
/// format gives #VALUE! even for a text, logical or blank value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_errors_do_not_require_a_locale() {
    error(call("TEXT", vec![e(NA), e(Div0)]), NA);
    error(call("TEXT", vec![n(1.0), e(Ref)]), Ref);
    for value in [n(123.0), t("abc"), b(true), missing()] {
        error(call("TEXT", vec![value, b(true)]), Value);
    }
    refused(call("TEXT", vec![n(1.0), t("0.00")]));
}

/// Excel 16.0.20527, typed Value2 calls with numeric format arguments.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_logical_with_numeric_format_needs_no_locale() {
    for code in [0.0, 1.0, -1.0, 0.5, 1e100] {
        text(call("TEXT", vec![b(true), n(code)]), "TRUE");
        text(call("TEXT", vec![b(false), n(code)]), "FALSE");
    }
    // A text section of `@` and a plain literal reads no regional setting (Excel 16.0.20625,
    // sweep280 numbers/TEXT-bang.txt: TEXT(TRUE,"@!") is TRUE!, `!` a literal like any other).
    text(call("TEXT", vec![b(true), t("@!")]), "TRUE!");
}

/// Excel 16.0.20527, typed range cells: wildcard characters in range text are
/// literal, not numeric matches. Comparison operators in range text likewise do
/// not form numeric text, in any locale (Excel 16.0.20625, sweep280 stats r12
/// words3: VALUE of "1*2", "5?", "~5", "<5", ">5" and "1>2" is #VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn countif_numeric_criterion_rejects_non_numeric_labels() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    let mut sheet = Sheet::new();
    sheet.column(
        1,
        1,
        vec![t("a*0"), t("1?0"), t("1~0"), t("<=0"), t(">1"), t("0")],
    );
    let area = sheet.area(1, 1, 6, 1);
    let target = catalogue()
        .resolve_surface(Notation::Call, "COUNTIF")
        .unwrap();
    let mode = NumericMode::Fast;
    let env = host_with_group("\u{a0}");
    let mut services = EvalServices::with_cells(&mode, &mut sheet).with_environment(&env);
    exact(
        invoke(
            target,
            &mut Given(vec![area, t("=0")]),
            &mut services,
            &mut FunctionCallScratch::new(),
        ),
        1.0,
    );

    // Excel 20527: under dot/NBSP separators these are text, including as criteria.
    let mut comma_sheet = Sheet::new();
    comma_sheet.column(1, 1, vec![t("1,234"), n(1234.0), t("12,345")]);
    let comma_area = comma_sheet.area(1, 1, 3, 1);
    for criterion in [t("1,234"), n(1234.0), t("12,345")] {
        let mut services = EvalServices::with_cells(&mode, &mut comma_sheet).with_environment(&env);
        exact(
            invoke(target, &mut Given(vec![comma_area.clone(), criterion]), &mut services, &mut FunctionCallScratch::new()),
            1.0,
        );
    }

    // Without the captured separators a comparison operator still forms no number text: ">1"
    // does not meet 0. Text whose reading depends on the separators is still unknown: "1,234"
    // is 1234 under a comma group separator and text under a dot/NBSP one.
    let mut unprofiled = Sheet::new();
    unprofiled.column(1, 1, vec![t(">1")]);
    let area = unprofiled.area(1, 1, 1, 1);
    let mut services = EvalServices::with_cells(&mode, &mut unprofiled);
    exact(
        invoke(target, &mut Given(vec![area, n(0.0)]), &mut services, &mut FunctionCallScratch::new()),
        0.0,
    );
    let mut grouped = Sheet::new();
    grouped.column(1, 1, vec![t("1,234")]);
    let area = grouped.area(1, 1, 1, 1);
    let mut services = EvalServices::with_cells(&mode, &mut grouped);
    refused(invoke(
        target,
        &mut Given(vec![area, n(1234.0)]),
        &mut services,
        &mut FunctionCallScratch::new(),
    ));
}

/// Excel 16.0.20625 (dc-j9k.526): the serials of day zero and of days past February in early 1900
/// count from the month start in the 1900 calendar that has a 29 February: EDATE(0,2) is 60, not 59.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn early_1900_day_zero_serials_match_excel() {
    let e = host();
    for (serial, months, excel) in [
        (0.0, 1.0, 31.0), (0.0, 2.0, 60.0), (0.0, 3.0, 91.0), (0.0, 12.0, 366.0),
        (1.0, 2.0, 61.0), (2.0, 2.0, 62.0), (1.0, 1.0, 32.0), (30.0, 1.0, 59.0),
        (0.0, 24.0, 731.0), (60.0, 0.0, 59.0), (60.0, 1.0, 89.0), (60.0, 3.0, 150.0), (29.0, 1.0, 59.0),
    ] {
        exact(c(&e, "EDATE", vec![n(serial), n(months)]), excel);
    }
    for (y, m, d, excel) in [
        (1900.0, 3.0, 0.0, 60.0), (1900.0, 1.0, 60.0, 60.0), (1900.0, 4.0, 0.0, 91.0),
        (1900.0, 2.0, 30.0, 61.0), (1900.0, 2.0, 28.0, 59.0), (1900.0, 3.0, 1.0, 61.0),
    ] {
        exact(c(&e, "DATE", vec![n(y), n(m), n(d)]), excel);
    }
}

/// Q3, Excel 16.0.20527: these return-type classes always give #NUM!, and the
/// captured serial and return-type bits locate the observed conversion boundaries.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weeknum_stable_invalid_types_and_input_boundaries() {
    let e = host();
    for kind in [
        0.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 18.0, 19.0, 20.0,
    ] {
        error(c(&e, "WEEKNUM", vec![n(43835.0), n(kind)]), Num);
    }
    exact(c(&e, "WEEKNUM", vec![n(43835.0), n(11.0 - 2.3e-7)]), 1.0);
    error(c(&e, "WEEKNUM", vec![n(43835.0), n(11.0 - 2.4e-7)]), Num);
    for kind in [-1.0, 22.0, 99.0, 22.0 - 1e-7] {
        refused(c(&e, "WEEKNUM", vec![n(43835.0), n(kind)]));
    }
    error(c(&e, "WEEKNUM", vec![n(-1.0), n(22.0)]), Num);
    exact(
        c(
            &e,
            "WEEKNUM",
            vec![n(f64::from_bits(0x40e5_6780_0000_0000)), n(2.0)],
        ),
        2.0,
    );
    exact(
        c(
            &e,
            "WEEKNUM",
            vec![n(f64::from_bits(0x40e5_677f_ffff_ffff)), n(2.0)],
        ),
        1.0,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_parts_and_serials() {
    let e = host();
    assert_excel_capture(
        c(&e, "DATE", vec![n(2024.0), n(1.0), n(15.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        257,
        1,
    );
    assert_excel_capture(
        c(&e, "DATE", vec![n(1900.0), n(2.0), n(29.0)]),
        include_bytes!("captures/jnt/sections/jnt_dates_random.capture.json"),
        "jnt_dates_random",
        2,
        4,
    );
    exact(c(&e, "DATE", vec![n(108.0), n(1.0), n(2.0)]), 39449.0);
    exact(c(&e, "DATE", vec![n(2008.0), n(14.0), n(2.0)]), 39846.0);
    error(c(&e, "DATE", vec![n(10000.0), n(1.0), n(1.0)]), Num);
    assert_excel_capture(
        c(&e, "YEAR", vec![n(45000.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        342,
        1,
    );
    assert_excel_capture(
        c(&e, "MONTH", vec![n(45000.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        300,
        1,
    );
    assert_excel_capture(
        c(&e, "DAY", vec![n(45000.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        261,
        1,
    );
    exact(c(&e, "HOUR", vec![n(45000.75)]), 18.0);
    assert_excel_capture(
        c(&e, "MINUTE", vec![n(0.51)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        299,
        1,
    );
    assert_excel_capture(
        c(&e, "SECOND", vec![n(0.5)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        317,
        1,
    );
    assert_excel_capture(
        c(&e, "YEAR", vec![n(-1.0)]),
        include_bytes!("captures/jnt/sections/jnt_w111_text_dates.capture.json"),
        "jnt_w111_text_dates",
        3721,
        4,
    );
    assert_excel_capture(
        c(&e, "TIME", vec![n(12.0), n(30.0), n(0.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        328,
        1,
    );
    assert_excel_capture(
        c(&e, "DAYS", vec![n(45010.0), n(45000.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        262,
        1,
    );
    assert_excel_capture(
        c(&e, "DAYS360", vec![n(45000.0), n(45100.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        263,
        1,
    );
    assert_excel_capture(
        c(&e, "EDATE", vec![n(45000.0), n(1.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        277,
        1,
    );
    assert_excel_capture(
        c(&e, "EOMONTH", vec![n(45000.0), n(1.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        279,
        1,
    );
    assert_excel_capture(
        c(&e, "EDATE", vec![b(true), n(1.0)]),
        include_bytes!("captures/jnt/sections/jnt_w111_text_dates.capture.json"),
        "jnt_w111_text_dates",
        4070,
        4,
    );
    assert_excel_capture(
        c(&e, "WEEKDAY", vec![n(45000.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        338,
        1,
    );
    exact(c(&e, "WEEKDAY", vec![n(45000.0), n(2.0)]), 3.0);
    assert_excel_capture(
        c(&e, "WEEKNUM", vec![n(45000.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        339,
        1,
    );
    assert_excel_capture(
        c(&e, "ISOWEEKNUM", vec![n(45000.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        291,
        1,
    );
    exact(
        c(&e, "DATEDIF", vec![n(45000.0), n(45365.0), t("d")]),
        365.0,
    );
    exact(c(&e, "DATEDIF", vec![n(45000.0), n(45365.0), t("m")]), 11.0);
    error(c(&e, "DATEDIF", vec![n(45365.0), n(45000.0), t("d")]), Num);
    assert_excel_capture(
        c(&e, "NETWORKDAYS", vec![n(45000.0), n(45030.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        301,
        1,
    );
    assert_excel_capture(
        c(&e, "WORKDAY", vec![n(45000.0), n(10.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        340,
        1,
    );
    exact(
        c(
            &e,
            "NETWORKDAYS.INTL",
            vec![n(45000.0), n(45030.0), t("0000011")],
        ),
        23.0,
    );
    error(
        c(&e, "WORKDAY.INTL", vec![n(45000.0), n(10.0), t("1111111")]),
        Value,
    );
    // Microsoft's YEARFRAC example: 2012/1/1 to 2012/7/30, basis 0, 1 and 3.
    close(
        c(&e, "YEARFRAC", vec![n(40909.0), n(41120.0)]),
        0.58055556,
        1e-8,
    );
    close(
        c(&e, "YEARFRAC", vec![n(40909.0), n(41120.0), n(1.0)]),
        0.57650273,
        1e-8,
    );
    close(
        c(&e, "YEARFRAC", vec![n(40909.0), n(41120.0), n(3.0)]),
        0.57808219,
        1e-8,
    );
    exact(c(&e, "TODAY", vec![]), 46318.0);
    exact(c(&e, "NOW", vec![]), 46318.6);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_1904_date_system() {
    let mut e = host();
    e.date_system = DateSystem::System1904;
    exact(
        c(&e, "DATE", vec![n(2024.0), n(1.0), n(15.0)]),
        45306.0 - 1462.0,
    );
    exact(c(&e, "DATE", vec![n(1904.0), n(1.0), n(1.0)]), 0.0);
    error(c(&e, "DATE", vec![n(1903.0), n(12.0), n(31.0)]), Num);
    exact(c(&e, "YEAR", vec![n(0.0)]), 1904.0);
    exact(c(&e, "YEAR", vec![n(45306.0 - 1462.0)]), 2024.0);
    exact(c(&e, "EOMONTH", vec![n(0.0), n(0.0)]), 30.0);
    exact(c(&e, "WEEKDAY", vec![n(0.0)]), 6.0);
    exact(c(&e, "VALUE", vec![t("2024/01/15")]), 45306.0 - 1462.0);
    text(c(&e, "TEXT", vec![n(0.0), t("yyyy-mm-dd")]), "1904-01-01");
    exact(c(&e, "TODAY", vec![]), 46318.0 - 1462.0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn decimal_reader_uses_extended_reciprocal_at_fifteen_digits() {
    let env = host();
    for (source, bits) in [
        ("0.526151728402037", 0x3fe0_d63c_2647_0f58),
        ("0.757980888354922", 0x3fe8_4161_22cf_4700),
        ("0.811932786917339", 0x3fe9_fb5a_77cb_8600),
    ] {
        let expected = f64::from_bits(bits);
        exact(c(&env, "VALUE", vec![t(source)]), expected);
        exact(c(&env, "NUMBERVALUE", vec![t(source), t("."), t(",")]), expected);
    }
    // Moved from the removed NUMBERVALUE reader's own test (ported/text_more.rs).
    exact(c(&env, "NUMBERVALUE", vec![t("2.500,27"), t(","), t(".")]), 2500.27);
    exact(c(&env, "NUMBERVALUE", vec![t("3.5%"), t("."), t(",")]), 0.035);
    exact(c(&env, "VALUE", vec![t("526151728402037e-15")]), f64::from_bits(0x3fe0_d63c_2647_0f58));
    exact(c(&env, "VALUE", vec![t("526151728402037e-13%")]), f64::from_bits(0x3fe0_d63c_2647_0f58));
    exact(
        c(&env, "NUMBERVALUE", vec![n(f64::from_bits(0xbfe1_4d34_fbc6_84a8)), t("1")]),
        f64::from_bits(0xbfe1_4d34_fbc6_84a8),
    );
    for separator in [",", ".", " ", "\u{a0}"] {
        error(c(&env, "NUMBERVALUE", vec![t("123.45"), t(separator), t(separator)]), Value);
        error(c(&env, "NUMBERVALUE", vec![n(12.0), t(separator), t(separator)]), Value);
        error(c(&env, "NUMBERVALUE", vec![e(NA), t(separator), t(separator)]), NA);
    }
}

/// Excel 20625 (dc-3k5n) publishes zero below the normal range after
/// percent scaling, including amounts read through the host grammar.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numbervalue_percent_underflow() {
    let env = host();
    let read = |s: &str| c(&env, "NUMBERVALUE", vec![t(s), t("."), t(",")]);
    exact(read("2.22507385850720e-306%"), 0.0);
    exact(read("2.22507385850721e-306%"), f64::from_bits(0x0010_0000_0000_0011));
    exact(read("-2.22507385850719e-306%"), 0.0);
    exact(read("1e-305%%"), 0.0);
    exact(read("(2.2e-306)%"), 0.0);
    exact(read("R2.2e-306%"), 0.0);
}

/// Excel 20625 (dc-3k5n). A leading percent changes the decimal
/// position before the exponent range check. A trailing one scales
/// the stored value. Neither needs a date or currency profile.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numbervalue_prefix_percent_with_explicit_separators() {
    let env = host();
    let read = |s: &str, dec: &str, group: &str| c(&env, "NUMBERVALUE", vec![t(s), t(dec), t(group)]);
    exact(read("%12e3", ".", ","), 120.0);
    exact(read("%12e3", "_", "e"), 1.23);
    exact(read("%12e3", "e", "_"), 0.123);
    exact(read("-%3.51", "x", "-"), f64::from_bits(0x3fa1_f8a0_902d_e00d));
    exact(read("%2e309", ".", ","), f64::from_bits(0x7fbc_7b1f_3cac_7433));
    error(read("%2e310", ".", ","), Value);
    for s in ["-%1.247123456789129%", "%-1.247123456789129%"] {
        exact(read(s, ".", ","), f64::from_bits(0xbf20_58a6_e467_018e));
    }
}

/// Excel 20625 (dc-3k5n). With captured dot-decimal separators,
/// NUMBERVALUE reads numeric times after removing groups and before
/// applying trailing percents. A date still needs the host profile.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numbervalue_time_with_captured_separators() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    let target = catalogue().resolve_surface(Notation::Call, "NUMBERVALUE").unwrap();
    for group in [",", "\u{a0}"] {
        let env = host_with_group(group);
        let read = |args| {
            let mut services = EvalServices::new(&NumericMode::Fast).with_environment(&env);
            invoke(target, &mut Given(args), &mut services, &mut FunctionCallScratch::new())
        };
        exact(read(vec![t("7:03")]), f64::from_bits(0x3fd2_cccc_cccc_cccd));
        exact(read(vec![t("05:47.007"), t("2"), t("5")]), f64::from_bits(0x3f41_d3ed_527e_5215));
        exact(read(vec![t("11:22:33.45%")]), f64::from_bits(0x3f73_6a3b_66ae_a29f));
        error(read(vec![t("7:8::0")]), Value);
    }
    // Without a locale profile a date is not read.
    let partial = CalcEnvironment::dates(DateSystem::System1900);
    refused(c(&partial, "NUMBERVALUE", vec![t("1/3"), t("."), t(",")]));
    refused(c(&partial, "NUMBERVALUE", vec![t("1/3 7:03"), t("."), t(",")]));
}

/// Excel 16.0.20625.20232 under en-ZA with "." and U+00A0 (sweep280 text r7 time1, pct1 and
/// verify1, 2026-12-18). A call that knows only the host's separators, as a reading that
/// recorded no culture does, reads with the same grammar what needs no culture: number text, a
/// percent sign before or after, and times. A date needs the culture's order and a clock, and a
/// letter may be a name, a marker or a currency the culture gives (Excel: "3/7" 46088, "1 jan"
/// 46023, "R5" 5, "7:45 pm" #VALUE!): all are refused.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numbervalue_with_the_host_separators_alone_reads_what_needs_no_culture() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    let target = catalogue().resolve_surface(Notation::Call, "NUMBERVALUE").unwrap();
    let partial = CalcEnvironment::dates(DateSystem::System1900);
    let read = |args: &[&str]| {
        let mut services =
            EvalServices::new(&NumericMode::Fast).with_environment(&partial).with_number_separators(".", "\u{a0}");
        invoke(target, &mut Given(args.iter().map(|a| t(a)).collect()), &mut services, &mut FunctionCallScratch::new())
    };
    for (args, bits) in [
        (&["7:45"][..], 0x3fd4_aaaa_aaaa_aaab_u64),
        (&["23:59:59"], 0x3fef_ffe7_ba37_5f32),
        (&["7:45:30.25"], 0x3fd4_b067_2894_ab6d),
        (&[" 7 : 45 "], 0x3fd4_aaaa_aaaa_aaab),
        (&["7:45", ":"], 0x401d_cccc_cccc_cccd),
        (&["7:45", ".", ":"], 0x4087_4800_0000_0000),
        (&["21:30", ".", "2"], 0x3fb0_0000_0000_0000),
        (&["31:15", ".", "1"], 0x3fc0_71c7_1c71_c71c),
        (&["12:30%"], 0x3f75_5555_5555_5556),
        (&["2:59%"], 0x3f54_5dc0_bd53_834d),
        (&["9:15:20x5", "x", "y"], 0x3fd8_ae8d_d7cc_6bb6),
        (&["9:15:20,5", ".", ","], 0x3fd8_d18a_6dfc_3519),
        (&["3:15:00,125", ",", "."], 0x3fc1_5561_7839_a5bc),
        (&["%5"], 0x3fa9_9999_9999_999a),
        (&["%5%"], 0x3f40_624d_d2f1_a9fc),
        (&["-%5"], 0xbfa9_9999_9999_999a),
        (&["%(5)"], 0xbfa9_9999_9999_999a),
        (&["%1.5e2"], 0x3ff8_0000_0000_0000),
        (&["%8.25"], 0x3fb5_1eb8_51eb_851f),
        (&["%2e4", ".", "e"], 0x3fce_b851_eb85_1eb8),
        (&["%2e4", "e"], 0x3f98_9374_bc6a_7efa),
        (&["%4e2", ".", "e"], 0x3fda_e147_ae14_7ae1),
        (&["%2e309"], 0x7fbc_7b1f_3cac_7433),
        (&["5%%%"], 0x3ed4_f8b5_88e3_68f1),
        (&["9 1.5", "."], 0x4056_e000_0000_0000),
    ] {
        exact(read(args), f64::from_bits(bits));
    }
    for args in [&["%%5"][..], &["%2e310"], &["%12:30"], &["1:30", ".", "1"], &["3:15:00.125", ",", "."]] {
        error(read(args), Value);
    }
    for args in [&["3/7"][..], &["7:45 pm"], &["1 jan"], &["R5"]] {
        refused(read(args));
    }
}

/// Excel 20625 (dc-3k5n, Touchstone). Distinct supplementary
/// characters can share the first UTF-16 unit of a separator.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numbervalue_uses_one_utf16_unit_per_separator() {
    let env = host();
    let read = |s: &str, dec: &str, group: &str| c(&env, "NUMBERVALUE", vec![t(s), t(dec), t(group)]);
    error(read("12", "😀", "🙁"), Value);
    error(read("12", "𝟛", "𝟠"), Value);
    exact(read("1.25", "😀", "𝟛"), 1.25);
    error(read("12😀34", "😀", ","), Value);
    error(read("12😀34", ".", "😀"), Value);
    exact(read("12४34", "४", ","), 12.34);
    let bare = CalcEnvironment::dates(DateSystem::System1900);
    error(c(&bare, "NUMBERVALUE", vec![t("12😀34"), t("."), t("😀")]), Value);
}

/// Excel 20625 (dc-3k5n). A Unicode space used as a group
/// separator survives on the fractional side and invalidates the text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numbervalue_group_space_after_the_decimal() {
    let env = CalcEnvironment::dates(DateSystem::System1900);
    let read = |s: &str, dec: &str, group: &str| c(&env, "NUMBERVALUE", vec![t(s), t(dec), t(group)]);
    error(read("12\u{a0}34", "123", "\u{a0}"), Value);
    for group in ["\u{a0}", "\u{2009}", "\u{200b}", "\u{2060}"] {
        exact(read(&format!("4{group}.02"), ".", group), 4.02);
        error(read(&format!("4.0{group}2"), ".", group), Value);
        error(read(&format!("4,02{group}%"), ",", group), Value);
    }
    for group in [" ", "\t"] {
        exact(read(&format!("4.0{group}2"), ".", group), 4.02);
    }
}

/// With no measured host grammar (no locale profile), NUMBERVALUE text holding a digit that the
/// separators do not read is refused: Excel re-reads it as VALUE does, so "12:30" is 0.5208... and
/// "1/3" a date (sweep bank rows, Excel 16.0.20625.20142). Text with no digit stays #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numbervalue_without_a_host_grammar_refuses_text_it_cannot_read() {
    let env = CalcEnvironment::dates(DateSystem::System1900);
    for text in ["12:30", "1/3", "%1e3", "2.500,27"] {
        refused(c(&env, "NUMBERVALUE", vec![t(text)]));
    }
    refused(c(&env, "NUMBERVALUE", vec![t("12:30"), t("."), t(",")]));
    exact(c(&env, "NUMBERVALUE", vec![t("1,234.5"), t("."), t(",")]), 1234.5);
    error(c(&env, "NUMBERVALUE", vec![t("abc"), t("."), t(",")]), Value);
}

/// Two numbers read as a date take a month and a day of one or two digits, as three numbers do
/// (lane cbn1, run 7, Excel 16.0.20625 through Touchstone; IMSEC fuzz seed 20261221).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn two_number_dates_take_short_months_and_days() {
    let e = host();
    for text in ["4110/03", "4110/3"] {
        exact(c(&e, "VALUE", vec![t(text)]), 807247.0);
        exact(c(&e, "DATEVALUE", vec![t(text)]), 807247.0);
        exact(c(&e, "IMREAL", vec![t(text)]), 807247.0);
    }
    exact(c(&e, "VALUE", vec![t("2020/03")]), 43891.0);
    for text in ["4110/003", "2020/003", "4110/012", "4110/013", "1/003", "9999/003", "2020/0003"] {
        error(c(&e, "VALUE", vec![t(text)]), Value);
        error(c(&e, "DATEVALUE", vec![t(text)]), Value);
        error(c(&e, "IMSEC", vec![t(text)]), Num);
        error(c(&e, "IMREAL", vec![t(text)]), Num);
    }
}

/// Excel 16.0.20625.20206 en-ZA, dc-3k5n. The same decimal digits work
/// in a time, in a date with a time and on either side of a fraction bar.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coercion_of_script_digits_in_times_and_fractions() {
    let e = host();
    for s in ["١٢:٣٤", "۱۲:۳۴", "१२:३४", "๑๒:๓๔", "12:3٤"] {
        let time = f64::from_bits(0x3fe0_c16c_16c1_6c17);
        exact(c(&e, "VALUE", vec![t(s)]), time);
        exact(c(&e, "TIMEVALUE", vec![t(s)]), time);
        exact(c(&e, "ABS", vec![t(s)]), time);
    }
    let date = "२००१-०१-१६ १२:४५";
    exact(c(&e, "YEAR", vec![t(date)]), 2001.0);
    exact(c(&e, "MONTH", vec![t(date)]), 1.0);
    exact(c(&e, "DATEVALUE", vec![t(date)]), 36907.0);
    exact(c(&e, "VALUE", vec![t("١ 1/2")]), 1.5);
    exact(c(&e, "VALUE", vec![t("๓ ๑/๘%")]), 0.03125);
    error(c(&e, "VALUE", vec![t("۲ ۳/۰")]), Value);
}

/// Excel 16.0.20625.20206 en-ZA, dc-3k5n. Test the same digits in number,
/// date and time fields, including a mixture of scripts within a number.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coercion_of_decimal_scripts() {
    let e = host();
    for zero in "০੦૦୦௦౦೦൦໐༠၀០᠐".chars() {
        let local = |s: &str| {
            s.chars()
                .map(|c| match c.to_digit(10) {
                    Some(d) => char::from_u32(zero as u32 + d).unwrap(),
                    None => c,
                })
                .collect::<String>()
        };
        exact(c(&e, "VALUE", vec![t(&local("9876543210"))]), 9876543210.0);
        exact(c(&e, "ABS", vec![t(&local("+2.01E3"))]), 2010.0);
        let date = local("16-Jan-2001 14:30");
        exact(c(&e, "DATEVALUE", vec![t(&date)]), 36907.0);
        exact(c(&e, "YEAR", vec![t(&date)]), 2001.0);
        exact(c(&e, "MONTH", vec![t(&date)]), 1.0);
        exact(c(&e, "TIMEVALUE", vec![t(&date)]), f64::from_bits(0x3fe3_5555_5555_0000));
    }
    exact(c(&e, "VALUE", vec![t("੦௧២၃")]), 123.0);
    exact(c(&e, "VALUE", vec![t("೧ ೧/೨")]), 1.5);
    for text in ["1²", "1½", "߁߂:߃߄", "𝟙𝟚:𝟛𝟜", "1᪁", "፲"] {
        error(c(&e, "VALUE", vec![t(text)]), Value);
    }
}

/// Excel 20625 reads Ethiopic units as digits in the mantissa. In a date
/// or time field the code point is offset from ASCII zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coercion_of_ethiopic_units() {
    let e = host();
    exact(c(&e, "VALUE", vec![t("፩፪.፭%")]), 0.125);
    exact(c(&e, "VALUE", vec![t("፩E2")]), 100.0);
    exact(c(&e, "VALUE", vec![t("፩:00")]), f64::from_bits(0x4069_a155_5555_5555));
    exact(c(&e, "VALUE", vec![t("፪001-01-16")]), 1790071.0);
    exact(c(&e, "VALUE", vec![t("0:0:0.፩")]), f64::from_bits(0x3f77_5445_7af4_b2b5));
    for text in ["1E፪", "1 ፪/7", "1 2/፯", "፩፪:፫፬", "0:0:0.፩0"] {
        error(c(&e, "VALUE", vec![t(text)]), Value);
    }
}

/// Excel 20625 en-ZA, dc-3k5n. A leading blank shifts the clock,
/// but the year still stores in 16 bits and the hour does not.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn shifted_dates_keep_ethiopic_field_values_and_widths() {
    let e = host();
    for (text, bits) in [
        (" 16 Jan ፪001:05", 0x413b_5070_438e_38e4),
        (" 16 Jan ፩:05", 0x4130_d630_438e_38e4),
        (" /፪001-02 16:00", 0x413b_508f_0e38_e38e),
        (" 16 Jan 2001:፩", 0x40e2_1e23_1c71_c71c),
        (" 16 Jan 2001:፪001:23.9", 0x410d_8a33_20ec_a864),
        (" 13 Dec 2001:2.፩:3", 0x40e2_2f30_0600_7482),
        (" 13 Dec 2001:2.03, ፩", 0x40e2_2ec0_1053_fbb1),
    ] {
        exact(c(&e, "ABS", vec![t(text)]), f64::from_bits(bits));
    }
    for text in [" 16 Jan ፩0:05", " 16 Jan 2001:፩:01 pm"] {
        error(c(&e, "ABS", vec![t(text)]), Value);
    }
    // Three ASCII digits cannot reach 1900, but 00፩ is year 4921.
    exact(c(&e, "YEAR", vec![t(" 22 May 00፩:03:02.03")]), 4921.0);
}

/// Excel 16.0.20625.20206 en-ZA, dc-3k5n. A zero coefficient still
/// has a decimal position, including in currency and accounting text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn zero_amounts_must_have_a_readable_decimal_position() {
    let e = host();
    for (inside, outside) in [
        ("R0e-308", "R0e-309"),
        ("R0e308", "R0e309"),
        ("(0.0e-307)", "(0.0e-308)"),
        ("(0.0e309)", "(0.0e310)"),
        ("00.00e310€", "00.00e311€"),
        ("0.0e311%", "0.0e312%"),
    ] {
        for function in ["VALUE", "ABS", "YEAR"] {
            let expected = if function == "YEAR" { 1900.0 } else { 0.0 };
            exact(c(&e, function, vec![t(inside)]), expected);
            error(c(&e, function, vec![t(outside)]), Value);
        }
    }
}

/// Excel 16.0.20625.20206 en-ZA, dc-3k5n. A space after leading zeros
/// can introduce a fraction, but grouping needs a significant digit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn space_grouping_starts_after_a_significant_digit() {
    let e = host();
    for text in ["0 000", "000 100", "-0 124%", "R00 234", "0 001 100", "० १२३"] {
        for function in ["VALUE", "ABS", "YEAR", "MONTH"] {
            error(c(&e, function, vec![t(text)]), Value);
        }
    }
    exact(c(&e, "VALUE", vec![t("01 000")]), 1000.0);
    exact(c(&e, "VALUE", vec![t("00010 200.00")]), 10200.0);
    exact(c(&e, "ABS", vec![t("-0 222/3")]), 74.0);
}

/// Touchstone Excel 20625. The two fraction fields reach 32767. A space
/// starts a group of digits when the whole part is nonzero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coercion_of_mixed_fraction_fields() {
    let e = host();
    for (s, expected) in [
        ("0 32767/1", 32767.0),
        ("0 32767/32767", 1.0),
        ("0 00001/00001", 1.0),
        ("0 123/2", 61.5),
        ("1 234 567 1/2", 1234567.5),
        ("1234567890123456 1/1", 1234567890123451.0),
    ] {
        exact(c(&e, "VALUE", vec![t(s)]), expected);
    }
    for s in ["0 32768/1", "1 1/32768", "1 1/000001", "0 000001/2", "1 123/2", "1  1/2"] {
        error(c(&e, "VALUE", vec![t(s)]), Value);
    }
}

/// The same sign, currency and percent markers surround a mixed
/// fraction as an ordinary number (Excel 20625 en-ZA).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coercion_of_mixed_fraction_markers() {
    let e = host();
    for (s, expected) in [
        ("(1 1/2)", -1.5),
        ("R1 1/2", 1.5),
        ("1 1/2€", 1.5),
        ("(1 1/2)%", -0.015),
        ("%1 1/2", 0.015),
    ] {
        exact(c(&e, "VALUE", vec![t(s)]), expected);
    }
    for s in ["1 1/2E2", "1.0 1/2", "1 1/2.5", "R1 1/2%", "1 1/2R", "0 123 1/2"] {
        error(c(&e, "VALUE", vec![t(s)]), Value);
    }
}

/// Excel 20625. Midpoints discriminate the quotient and sum stores.
/// A percent scales the two components before addition.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coercion_of_mixed_fraction_rounding() {
    let e = host();
    for (s, bits) in [
        ("0 82/4134", 0x3f94_4fc2_91e5_7ef2),
        ("48 28/16908", 0x4048_0036_43b5_a0ea),
        ("12 7/32 %", 0x3fbf_47ae_147a_e147),
        ("1 2/7%", 0x3f8a_54d8_80bb_3ee7),
        ("65 51/30207%", 0x3fe4_ccf0_350f_e57e),
    ] {
        exact(c(&e, "VALUE", vec![t(s)]), f64::from_bits(bits));
    }
}

/// Excel 16.0.20625.20206 en-ZA, dc-3k5n. A date comma needs a following
/// space. After a comma before the month the year also needs punctuation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn named_month_date_commas_in_numeric_arguments() {
    let e = host();
    for s in ["02, Feb/2001", "02, Feb-2001", "02, Feb, 2001", "2 Feb , 2001"] {
        exact(c(&e, "VALUE", vec![t(s)]), 36924.0);
        exact(c(&e, "DATEVALUE", vec![t(s)]), 36924.0);
        exact(c(&e, "YEAR", vec![t(s)]), 2001.0);
        exact(c(&e, "MONTH", vec![t(s)]), 2.0);
        exact(c(&e, "ABS", vec![t(s)]), 36924.0);
    }
    for s in ["2, Feb 2001", "2,Feb-2001", "2 Feb,2001", "2, Feb", "Jan, 2022"] {
        error(c(&e, "VALUE", vec![t(s)]), Value);
    }
}

/// Excel 20625 en-ZA, dc-3k5n. A field after fractional minutes
/// makes the digits supply both whole and fractional seconds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_month_after_fraction() {
    let env = host();
    for (text, bits) in [
        ("1:02.03:April", 0x3fa6_0ff9_7247_4539),
        ("1:02.03:April pm", 0x3fe1_60ff_9724_7453),
        ("14:52.942:Aug , ", 0x3fe4_2be4_cd74_9279),
        ("3 pm.4:April", 0x4146_c16c_24e5_396b),
    ] {
        for name in ["VALUE", "ABS"] {
            exact(c(&env, name, vec![t(text)]), f64::from_bits(bits));
        }
    }
    for text in ["1:02.03:zz", "1:02.03:April.2", "Mar:1.04:April", "2001/2/3 1:02.03:April"] {
        error(c(&env, "VALUE", vec![t(text)]), Value);
    }
}

/// Excel 20625 en-ZA, dc-3k5n. Spaces around one separator
/// are allowed. A second separator or a marker cannot fill the field.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_shifted_separators_require_a_number() {
    let env = host();
    for text in [" 16 Jan 2001:7 / 4", " 16 Jan 2001:7/ 4-5"] {
        exact(c(&env, "ABS", vec![t(text)]), f64::from_bits(0x40e2_0569_6c16_c16c));
    }
    for text in [
        " 16 Jan 2001:7/ /4", " 16 Jan 2001:7- -4 5", " 16 Jan 2001:7 / pm",
        " 16 Jan 9:, ", " 9 Feb 2000:7- , ", " 16 Jan 2001:7/ , 4",
    ] {
        error(c(&env, "ABS", vec![t(text)]), Value);
    }
}

/// Excel 16.0.20625.20206 en-ZA reads a month in the first time field as
/// its negated ordinal in unsigned 32-bit arithmetic, as in the minutes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn named_month_in_the_first_time_field() {
    let e = host();
    for (s, bits) in [
        ("Jan:3", 0x41a5_5555_5541_1111),
        ("Dec:2.3", 0x4146_c16c_15b1_3a54),
        ("October:2:5.125", 0x41a5_5555_5480_bdd2),
    ] {
        exact(c(&e, "VALUE", vec![t(s)]), f64::from_bits(bits));
        exact(c(&e, "ABS", vec![t(s)]), f64::from_bits(bits));
        error(c(&e, "YEAR", vec![t(s)]), Num);
    }
    exact(c(&e, "TIMEVALUE", vec![t("Jan:3")]), f64::from_bits(0x3fe4_1111_1000_0000));
    for s in ["Mar:60", "Jan:1 pm", "Jan:", "Mon:1", "2001/2/3 Jan:02", "Jan:0001"] {
        error(c(&e, "VALUE", vec![t(s)]), Value);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn value_datevalue_timevalue() {
    let e = host();
    // Excel: VALUE("1 234.5") 1234.5, VALUE("R 12") 12, VALUE("12:30") 0.520833..., VALUE("1/2")
    // 46024, DATEVALUE("2024/01/05 12:30") 45296, TIMEVALUE("25:00") 0.041666666666666741.
    assert_excel_capture(
        c(&e, "VALUE", vec![t("1 234.5")]),
        include_bytes!("captures/catalogue/sections/f2_rows.capture.json"),
        "f2_rows",
        38,
        4,
    );
    exact(c(&e, "VALUE", vec![t("R 12")]), 12.0);
    exact(c(&e, "VALUE", vec![t("12:30")]), 0.52083333333333337);
    exact(c(&e, "VALUE", vec![t("1/2")]), 46024.0);
    assert_excel_capture(
        c(&e, "VALUE", vec![t("1,234")]),
        include_bytes!("captures/catalogue/sections/f2_rows.capture.json"),
        "f2_rows",
        48,
        4,
    );
    assert_excel_capture(
        c(&e, "VALUE", vec![b(true)]),
        include_bytes!("captures/catalogue/sections/f2_rows.capture.json"),
        "f2_rows",
        51,
        4,
    );
    exact(c(&e, "VALUE", vec![n(5.0)]), 5.0);
    exact(c(&e, "DATEVALUE", vec![t("2024/01/05 12:30")]), 45296.0);
    exact(c(&e, "DATEVALUE", vec![t("12:30")]), 0.0);
    error(c(&e, "DATEVALUE", vec![t("12")]), Value);
    error(c(&e, "DATEVALUE", vec![n(45000.0)]), Value);
    exact(c(&e, "TIMEVALUE", vec![t("25:00")]), 0.041666666666666741);
    exact(
        c(&e, "TIMEVALUE", vec![t("2024/01/05 12:30")]),
        0.52083333333575865,
    );
    // Number text in arithmetic reads the same way once the environment holds a profile.
    exact(c(&e, "SUM", vec![t("1 jan 2020"), n(1.0)]), 43832.0);
    exact(c(&e, "NUMBERVALUE", vec![t("1 234.5")]), 1234.5);
    exact(c(&e, "NUMBERVALUE", vec![t("")]), 0.0);
    // Live Excel 16.0.20625.20108 en-ZA via Touchstone (dc-j9k.229): ASCII spaces are stripped, and a
    // doubled trailing percent divides twice, whatever the separators given.
    exact(c(&e, "NUMBERVALUE", vec![t("12 34")]), 1234.0);
    exact(c(&e, "NUMBERVALUE", vec![t("12 34"), t("%")]), 1234.0);
    exact(c(&e, "NUMBERVALUE", vec![t("3.5%%")]), f64::from_bits(0x3f36_f006_8db8_bac8));
    exact(c(&e, "NUMBERVALUE", vec![t("3.5%%"), t("\n")]), f64::from_bits(0x3f36_f006_8db8_bac8));
    exact(c(&e, "NUMBERVALUE", vec![t("3.5%%"), t(".")]), f64::from_bits(0x3f36_f006_8db8_bac8));
    error(c(&e, "NUMBERVALUE", vec![t("1,234.5")]), Value);
    error(c(&e, "NUMBERVALUE", vec![t("1.234,5"), t(",")]), Value);
    for (text, decimal, group, expected) in [
        ("12", "-", "1", 2.0),
        ("-12", "-", "x", 0.12),
        ("-12", ".", "-", 12.0),
        ("123", "2", ",", 1.3),
        ("0.5", "-", ",", 0.5),
        ("1%", "%", ",", 1.0),
        ("12%", ".", "%", 12.0),
        ("0.123", "-", "1", 0.23),
        ("0.123", ".", "1", 0.123),
    ] {
        exact(
            c(&e, "NUMBERVALUE", vec![t(text), t(decimal), t(group)]),
            expected,
        );
    }

    exact(c(&e, "NUMBERVALUE", vec![t("1,5"), t(","), t(".")]), 1.5);

    // Excel 20527 controls: decisive argument errors precede missing formatting locale.
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let partial = CalcEnvironment::dates(DateSystem::System1900);
    let nbsp = host_with_group("\u{a0}");
    let mode = NumericMode::Fast;
    for name in ["VALUE", "DATEVALUE", "TIMEVALUE"] {
        let target = catalogue().resolve_surface(Notation::Call, name).unwrap();
        let mut services = EvalServices::new(&mode).with_environment(&nbsp);
        error(invoke(target, &mut Given(vec![t("1,234")]), &mut services, &mut FunctionCallScratch::new()), Value);
        // Without a profile the host's separators alone are known: they read number text as
        // every profile with them does, and what needs the culture (a date, a currency, a letter)
        // is refused.
        let mut unknown = EvalServices::new(&mode).with_environment(&partial)
            .with_number_separators(".", ",");
        let reads = invoke(target, &mut Given(vec![t("1,234")]), &mut unknown, &mut FunctionCallScratch::new());
        if name == "VALUE" {
            exact(reads, 1234.0);
        } else {
            error(reads, Value);
        }
        for text in ["2024/01/05", "R5", "5 jan"] {
            let mut unknown = EvalServices::new(&mode).with_environment(&partial)
                .with_number_separators(".", ",");
            refused(invoke(target, &mut Given(vec![t(text)]), &mut unknown, &mut FunctionCallScratch::new()));
        }
    }
    let dollar = catalogue().resolve_surface(Notation::Call, "DOLLAR").unwrap();
    for (args, expected) in [
        (vec![n(1.0), t("1,234")], Value),
        (vec![f1_support::e(Div0), t("1,234")], Div0),
        (vec![t("1,234"), f1_support::e(Num)], Value),
        (vec![n(1.0), f1_support::e(NA)], NA),
    ] {
        let mut services = EvalServices::new(&mode).with_environment(&nbsp);
        error(invoke(dollar, &mut Given(args), &mut services, &mut FunctionCallScratch::new()), expected);
    }
    let mut services = EvalServices::new(&mode).with_environment(&partial);
    refused(invoke(dollar, &mut Given(vec![n(1.0), n(2.0)]), &mut services, &mut FunctionCallScratch::new()));
}

/// Excel 20625 (dc-3k5n). The leading time field has the same width
/// rule as minutes and seconds, even when it supplies minutes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_rejects_padding_into_an_extended_field() {
    let env = host();
    for input in ["000:", "001:17", "012:02.5", "0099:17", "00100:17", "001 pm"] {
        for name in ["VALUE", "TIMEVALUE", "ABS", "YEAR"] {
            error(c(&env, name, vec![t(input)]), Value);
        }
    }
    error(c(&env, "ABS", vec![t("16 Jan 2001 001:17")]), Value);
    for (input, bits) in [
        ("01:17", 0x3fab_60b6_0b60_b60b),
        ("99:17", 0x4010_8c16_c16c_16c1),
        ("0100:17", 0x4010_b6c1_6c16_c16c),
        ("16 Jan 2001 0100:17", 0x40e2_05e5_b60b_60b6),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
}

/// Excel 20625 (dc-3k5n). A marker in the middle of a time
/// occupies the one field allowed to exceed its ordinary range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_checks_fields_beside_a_numeric_marker() {
    let env = host();
    for (input, bits) in [
        ("59 pm.5", 0x40e8_45c9_ee81_b4e8),
        ("23 pm:14", 0x4146_c16c_8f93_8827),
        ("23:59 am.231", 0x40e8_45e8_990d_9248),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["60 pm.5", "24 pm:14", "1 pm:60", "1 pm:123", "1:60 am.231", "24:59 am.231"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
}

/// Touchstone Excel 16.0.20527 confirmed the Batch 1 time text and nearby controls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unmarked_time_text_admits_one_extended_component() {
    let env = host();
    for (input, bits) in [
        ("0:240", 0x3fc5_5555_5555_5555),
        ("0:0240", 0x3fc5_5555_5555_5555),
        ("0:1441", 0x3f46_c16c_16c1_7000),
        ("0:0:9999", 0x3fbd_a06d_3a06_d3a0),
        ("0:240:59.", 0x3fc5_6bb5_aa49_9388),
    ] {
        exact(c(&env, "TIMEVALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["0:001", "0:10000", "0:240:60", "0:60:240", "001:240", "0:240 PM"] {
        error(c(&env, "TIMEVALUE", vec![t(input)]), Value);
    }
    exact(c(&env, "VALUE", vec![t("0:240")]), f64::from_bits(0x3fc5_5555_5555_5555));
    exact(c(&env, "DATEVALUE", vec![t("0:240")]), 0.0);
}

/// Touchstone Excel 16.0.20527, with the date serial stored before the date or time is extracted.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_qualified_time_text_admits_one_extended_component() {
    let env = host();
    for (input, value, day, time) in [
        (
            "2020/01/02 0:240",
            0x40e5_6705_5555_5555,
            0x40e5_6700_0000_0000,
            0x3fc5_5555_5554_0000,
        ),
        (
            "0:240 1 jan 2020",
            0x40e5_66e5_5555_5555,
            0x40e5_66e0_0000_0000,
            0x3fc5_5555_5554_0000,
        ),
        (
            "2020-01-02 0:0:240.5",
            0x40e5_6700_16cd_8efb,
            0x40e5_6700_0000_0000,
            0x3f66_cd8e_fb00_0000,
        ),
        (
            "2020-01-02 01:9999",
            0x40e5_67df_8888_8889,
            0x40e5_67c0_0000_0000,
            0x3fef_8888_8889_0000,
        ),
    ] {
        for (function, bits) in [("VALUE", value), ("DATEVALUE", day), ("TIMEVALUE", time)] {
            exact(c(&env, function, vec![t(input)]), f64::from_bits(bits));
        }
    }
    for input in [
        "2020/01/02 0:240:60",
        "2020/01/02 0:240 AM",
        "0:240: 2020/01/02",
        "0:240 1/02/2020",
        "2020/01/32 0:240",
    ] {
        error(c(&env, "TIMEVALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 reads a number after the space as part of an unfinished time.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_borrows_the_number_after_trailing_punctuation() {
    let env = host();
    for (input, value, day, time) in [
        (
            "0:240:59. 2020/01/02",
            0x40e6_7905_5af2_51c2,
            0x40e6_7900_0000_0000,
            0x3fc5_6bc9_4708_0000,
        ),
        (
            "0:240: 1 jan 2020",
            0x40e5_66e5_556d_9b1e,
            0x40e5_66e0_0000_0000,
            0x3fc5_55b6_6c78_0000,
        ),
        (
            "0:40:59. 2025/01/02",
            0x40e6_7900_e92b_3b87,
            0x40e6_7900_0000_0000,
            0x3f9d_2567_70e0_0000,
        ),
        (
            "0:40:59. 2025",
            0x3f9d_2567_70d0_e3d2,
            0,
            0x3f9d_2567_70d0_e3d2,
        ),
    ] {
        for (function, bits) in [("VALUE", value), ("DATEVALUE", day), ("TIMEVALUE", time)] {
            exact(c(&env, function, vec![t(input)]), f64::from_bits(bits));
        }
    }
    for input in ["0:40:59. Jan 2020", "0:240: 2020/01/02", "0:40:59. 1/1/2020"] {
        error(c(&env, "TIMEVALUE", vec![t(input)]), Value);
    }
}

/// Excel 16.0.20625 en-ZA, dc-3k5n. Both directions of rounding at a
/// midpoint when a fractional day is added to the date.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_text_rounds_the_combined_serial_before_extracting_time() {
    let env = host();
    for (input, serial, time) in [
        ("2001-01-16 7:42:53.225", 0x40e2_056a_4950_2ce8, 0x3fd4_92a0_59d0_0000),
        ("2001-01-16 1:25:8.343", 0x40e2_0561_e458_ba7c, 0x3fae_458b_a7c0_0000),
    ] {
        for name in ["VALUE", "ABS"] {
            exact(c(&env, name, vec![t(input)]), f64::from_bits(serial));
        }
        exact(c(&env, "TIMEVALUE", vec![t(input)]), f64::from_bits(time));
        exact(c(&env, "DATEVALUE", vec![t(input)]), 36907.0);
    }
}

/// Excel 20625 en-ZA, dc-3k5n. A leading blank shifts the fields of
/// a named date in numeric arguments, including non-ASCII digits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_date_fields_in_number_arguments() {
    let env = host();
    for (input, bits) in [
        (" -1 Jan", 0x40e6_78e0_0000_0000),
        (" /1Jan", 0x40e6_78e0_0000_0000),
        (" , 1-Jan", 0x40e6_78e0_0000_0000),
        (" :0", 0x401b_c71c_71c7_1c72),
        (" :12:34", 0x3fda_1a8c_536f_e1a9),
        (" :12:34.05", 0x3fe0_c1e5_73ac_901e),
        (" :12 pm", 0x4146_c16c_4612_f685),
        (" 16, Jan", 0x40e6_7ac0_0000_0000),
        (" ०५, Feb १:००", 0x40e2_0701_c71c_71c7),
        (" 16 Jan 1:00/", 0x40e2_0481_c71c_71c7),
        (" 5 Feb 1:00 1234", 0x40e2_07fb_6c16_c16c),
        (" 5 Feb 1:00 pm 5", 0x4147_098b_94e5_73ad),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [" 16,Jan", " 5--Feb 1:00", " 5 Feb 1:00 0099", " 5 Feb 12:34:56 60", " 5 Feb 1:00//"] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    error(c(&env, "VALUE", vec![t(" 16, Jan")]), Value);
    for input in [" , 1 Jan", " :1:2:3", " :25:60", " :001", " :25 pm"] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    error(c(&env, "VALUE", vec![t(" :12:34")]), Value);
}

/// Excel 20625 en-ZA (dc-3k5n). The year completes the date before
/// a bare colon or a marker occupying the hour field.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_date_year_before_clock() {
    let env = CalcEnvironment { now: None, ..host() };
    for (input, bits) in [
        (" 8 Mar 1:", 0x40e1_d7aa_aaaa_aaab),
        (" 8-Mar 2001 :", 0x40e1_d7aa_aaaa_aaab),
        (" 29 Feb 1900:", 0x4076_4aaa_aaaa_aaab),
        (" 8 Mar 2001 pm:01", 0x41a5_5676_0f5a_6dfc),
        (" 8-Mar 2001 am:30.02 04", 0x41a5_5676_0f8a_adc3),
        (" 8 Mar 1 pm:01 2 3 4", 0x41a5_5676_0f95_b364),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    exact(c(&env, "INT", vec![t(" 29 Feb 1900:")]), -357.0);
    for input in [
        " 8-Mar pm", " 8Mar am:01", " 8, Mar pm", " 8 Mar 001:", " 29 Feb 2001:",
        " 8 Mar 2001 pm:60", " 8 Mar 2001 am:03.4 1 2 3",
    ] {
        error(c(&host(), "ABS", vec![t(input)]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A comma and space separate extra
/// numeric fields. The field count still includes the year and fraction.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_date_comma_after_clock() {
    let env = host();
    for (input, bits) in [
        (" 7 Jun pm, 3", 0x41a5_56be_1b96_6666),
        (" 7 Jun:12, 3", 0x40e6_8c90_1111_1111),
        (" Jun 7 pm:01.2 , 03, 04", 0x41a5_56be_1b95_b3d9),
        (" /2004/1 7 pm, 3, 4", 0x41a5_567e_2596_6666),
        (" 7-Jun 04:12:34.5, 3", 0x40e2_a030_c1ec_bbcf),
        (" 7-Jun 04:12, 3, 4, 5, 6", 0x40e2_a030_1111_1111),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [
        " 7 Jun pm,3", " 7 Jun pm, 001", " 7 Jun pm, , 3", " 7 Jun:12, pm",
        " 7 Jun:12, 1:02", " 7-Jun 04:12:34, 3, 4, 5, 6",
    ] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A leading blank shifts the time
/// after a month name and a day or year in an arithmetic argument.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_month_before_number() {
    let env = host();
    for (input, bits) in [
        (" Jan 16:", 0x40e6_46aa_aaaa_aaab),
        (" SEPT 1900:", 0x4065_7555_5555_5556),
        (" May 4 pm-14", 0x41a5_56bd_d79a_4fa5),
        (" May 4 pm/14", 0x41a5_56bd_d79a_4fa5),
        (" May 4 pm:14", 0x41a5_56bd_d75f_0d46),
        (" 3 Jan pm:14 11", 0x41a5_56bc_e59a_6055),
        (" 3 Jan pm:14.4", 0x41a5_56bc_e59a_55b6),
        (" Jan 16:12:34", 0x40e6_7acd_0d46_29b8),
        (" Jan 16 PM", 0x41a5_56bc_f1b1_c71c),
        (" Jan 16 AM 1", 0x41a5_56bc_ff80_5b06),
        (" May 4:01:02.30", 0x40e6_8841_638e_38e4),
        (" Feb 29:00", 0x40e7_04e1_c71c_71c7),
        (" Jan 0:00", 0x40e1_d4e1_c71c_71c7),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [" Jan 16", " Jan 16 12:34", " Jan-16:12", " Jan16 PM", " May 4:24:60", " May 4 pm:60"] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    let no_clock = CalcEnvironment { now: None, ..env };
    refused(c(&no_clock, "ABS", vec![t(" Jan 16:12:34")]));
    exact(c(&no_clock, "ABS", vec![t(" Jan 2001:00")]), f64::from_bits(0x40e2_02a1_c71c_71c7));
}

/// Excel 20625 en-ZA (dc-3k5n, Touchstone). Two numeric date
/// fields require a nonzero first number, including in other scripts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn two_number_date_rejects_zero_before_expanding_the_year() {
    let env = host();
    for input in ["00-05", "1:02 00/03", "00-04 13:15", "००/05", "٠٠-05"] {
        for function in ["ABS", "YEAR", "VALUE", "DATEVALUE", "TIMEVALUE"] {
            error(c(&env, function, vec![t(input)]), Value);
        }
    }
    error(c(&env, "ABS", vec![t(" /00 5:00")]), Value);
    for (input, serial) in [("00-05-01", 36647.0), ("00-2-29", 36585.0), ("Jan-00", 36526.0)] {
        exact(c(&env, "DATEVALUE", vec![t(input)]), serial);
    }
}

/// Excel 20625 en-ZA (dc-3k5n, Touchstone). After a blank and
/// a date separator, a space closes the numeric date before the
/// shifted clock. Its last date field can look like the hour.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_numeric_date_before_clock() {
    let env = host();
    for (input, bits) in [
        (" -16/01 1:02", 0x40e4_af64_71c7_1c72),
        (" /16/01 01:02:03.4", 0x40e4_b042_bc1c_d2de),
        (" /1900/02 29:05", 0x404a_a1c7_1c71_c71c),
        (" -2001/01 12:", 0x40e1_d0ca_aaaa_aaab),
        (" -1 16 :1", 0x40e6_79e3_1c71_c71c),
        (" -16 1 PM", 0x41a5_56bc_f1b1_c71c),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [" -2 29:12", " -16 1 1:02", " 16/01 1:02", " /2001/02 29:05"] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    error(c(&env, "VALUE", vec![t(" /2001/01 16:00")]), Value);
    // Only the two-field date has room for a fourth trailing number.
    for (input, bits) in [
        (" /2001-1 16:10:20 3 4 5", 0x40e2_056d_c765_4321),
        (" /1 16:10:20 3 4 5 6", 0x40e6_7acd_c765_4321),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    error(c(&env, "ABS", vec![t(" /2001-1 16:10:20 3 4 5 6")]), Value);
    let no_clock = CalcEnvironment { now: None, ..env };
    exact(c(&no_clock, "YEAR", vec![t(" /2001/01 16:00")]), 2001.0);
    refused(c(&no_clock, "ABS", vec![t(" -1 16 :1")]));
}

/// Excel 20625 (dc-3k5n). After the leading blank and named date
/// the first colon field is a year, followed by hours and minutes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_date_extended_time_fields() {
    let env = host();
    for (input, bits) in [
        (" 16 Apr 12:100", 0x40e4_0687_1c71_c71c),
        (" 16 Apr 12:0100", 0x40e4_0687_1c71_c71c),
        (" 16 Apr 12:100:02", 0x40e4_0761_ac90_1e57),
        (" 16 Apr 12:03:100", 0x40e4_06e2_84bd_a12f),
        (" 16 Apr 12:03:100 5", 0x40e4_06e6_395c_eb24),
        (" 16 Apr 12:100:02.5", 0x40e4_0765_612f_684c),
        (" 16 Apr 1:13 pm", 0x4147_09ae_cb68_4bda),
        (" 16 Apr 1:23 am", 0x4147_09af_00a6_dfc3),
        (" 16 Apr 1:23 pm 5", 0x4147_09af_0f90_1e57),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["12:099", "12:10000", "12:24:100", "12:100:60", "12:03:04:100", "1:24 pm", "1:23 pm 60"] {
        error(c(&env, "ABS", vec![t(&format!(" 16 Apr {input}"))]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A colon after a space-separated
/// day and month leaves the year empty. Spaces around colons do
/// not use another field.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_date_time_separators() {
    let env = host();
    for (input, bits) in [
        (" 6 Nov:", 0x40e6_6b6a_aaaa_aaab),
        (" 6 Nov:23:45", 0x40e6_9f9b_f684_bda1),
        (" 6 Nov : 1 : 2 . 5", 0x40e6_9f81_612f_684c),
        (" 6 Nov:1:2 3", 0x40e6_9f81_60fe_dcbb),
        (" 6 Nov:1 pm", 0x4147_1bea_0b68_4bda),
        (" 28Feb 01 : 02", 0x40e2_09e4_71c7_1c72),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [" 7Mar :11", " 7-Mar:11", " 17 Aug -1:23", " 17 Aug / 1:23", " 17 Aug 1::23", " 6 Nov:24:60"] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    refused(c(&CalcEnvironment { now: None, ..env }, "ABS", vec![t(" 6 Nov:23:45")]));
}

/// Excel 16.0.20625.20206 en-ZA, dc-3k5n. A slash or dash can
/// separate a complete time from a date. A colon starts another field.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_after_time_punctuation() {
    let env = host();
    for (input, bits) in [
        ("9:05/2001/01/16", 0x40e2_056c_1c71_c71c),
        ("9:05-16-Jan-2001", 0x40e2_056c_1c71_c71c),
        ("9: 2001-01-16", 0x40e6_7af8_7777_7777),
        ("9:00: 2001-01-16", 0x40e6_7acc_bdb9_7531),
        ("9:01:December", 0x40e8_45d4_a55b_66c7),
        ("9:01:Jan.001", 0x40e8_45d4_a666_6c9c),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["9::", "9:05:/", "9:, 2001/01/16", "9:05:, 2001/01/16", "9:Jan 01/02", "9:Jan:Feb"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A change between letters and
/// digits can separate a completed time from the following date.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_after_time_without_punctuation() {
    let env = host();
    for (input, bits) in [
        ("3 pm2001-01-16", 0x40e2_0574_0000_0000),
        ("3:59 pm2001-01-16", 0x40e2_0575_4fa4_fa50),
        ("8:03Jan 2001", 0x40e2_038a_bbbb_bbbc),
        ("15:12.45Jan 2001", 0x40e2_0380_5683_86f1),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["3 pmJan 16", "3 pmJan 2001", "8:032001-01-16"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 (dc-3k5n). After a date and time a digit run
/// adjacent to AM/PM counts towards the same nine-field limit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_before_time_with_adjacent_numbers() {
    let env = host();
    for input in ["2001-01-16 2 pm1", "2001-01-16 2 pm0100", "2001-01-16 2 pm1 2 3 4"] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(0x40e2_0572_aaaa_aaab));
    }
    for input in ["2001-01-16 2 pm007", "2001-01-16 3:59 am1 2 3 4", "2001-01-16 2 pm1:02"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 (dc-3k5n). An AM/PM field before a colon supplies
/// minutes even with a date or fractional seconds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_marker_minutes_with_date_and_fraction() {
    let env = host();
    for (input, bits) in [
        ("2 am:3 2Oct2002", 0x4147_0ab9_9f78_9abd),
        ("2 am:5.12 2Oct2002", 0x4147_0ab9_9f79_6892),
        ("2Oct2002 2 am:5.12", 0x4147_0ab9_9f79_6892),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["1 p:60 2Oct2002", "1 pm:007 2Oct2002", "2 pm:05:02 2Oct2002"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 en-ZA, dc-3k5n. A comma followed by a space ends a
/// time. With no preceding date the next fields supply the date.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn comma_after_time_in_date_text() {
    let env = host();
    for input in ["1:00, 2001/01/16", "2001/01/16 1:00 , ", "2001/01/16 1:00:00, 1 2 3"] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(0x40e2_0561_5555_5555));
    }
    exact(c(&env, "VALUE", vec![t("1:00.5/")]), f64::from_bits(0x3f46_f1f7_a803_08b9));
    exact(c(&env, "VALUE", vec![t("16 Jan 2001 1:00 pm 60")]), f64::from_bits(0x40e2_0571_5555_5555));
    for input in ["1:00,", "1:00, 1", "2001/01/16 1:00:00, 1 2 3 4", "2001/01/16 1:00, 12:00"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A space before a comma is optional
/// between extra fields too. The third example exceeds nine fields.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_time_extra_fields_with_spaced_commas() {
    let env = CalcEnvironment { now: None, ..host() };
    for function in ["ABS", "VALUE"] {
        for text in ["2001-08-13 8:03 3 , 4 , 5", "2001-08-13 8:03 3 , 4, 5 6"] {
            exact(c(&env, function, vec![t(text)]), f64::from_bits(0x40e2_1f8a_bbbb_bbbc));
        }
        for text in ["2001-08-13 8:03 3 , 4 5 6 7", "2001-08-13 8:03 3 ,4", "2001-08-13 8:03 3 , 004"] {
            error(c(&env, function, vec![t(text)]), Value);
        }
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A second point on a later time
/// field gives both the scale of the first fraction and the date's
/// first number. The year uses its value even with leading zeroes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_after_second_time_point() {
    let env = CalcEnvironment { now: None, ..host() };
    for (input, bits) in [
        ("4:27:16.125 am.1/1/1", 0x40e2_0385_f1a2_b3c5),
        ("4:27:16.125 am.01/1/1", 0x40e2_0385_f091_a2b4),
        ("4:27:16.125 am.0001/1/1", 0x40e2_0385_f073_9c40),
        ("4:27:16.125 am.1900/2/29", 0x404e_17c1_ce71_01d3),
        ("11:04.05:02.2001/1/16", 0x40e2_056e_c1e5_79e3),
        ("8:03.5 pm.1-Feb-01", 0x40e2_0770_2dd7_cc6c),
        ("7:08:09.125 pm.67537/4/2", 0x40e2_0ef9_83b2_a7c7),
        ("9:20:14.3 pm.2147420113/10/13", 0x40e2_273c_731a_ed6b),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    exact(c(&env, "YEAR", vec![t("4:27:16.125 am.0001/1/1")]), 2001.0);
    for input in [
        "8:03.5 pm.1", "8:03.5.1/5/7", "11:04:05.125 pm 0001/3/4",
        "7:08:09.125 pm.65537/4/2", "9:20:14.3 pm.2147485649/10/13",
    ] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// dc-iuwct.44 (Excel 16.0.20527 en-ZA, 52/53 + 17/17 + 10/10 frozen predictions):
/// year-less date text resolves against the calculation clock's year (same clock source as
/// TODAY/NOW) in VALUE, DATEVALUE, NUMBERVALUE, date functions, and arithmetic coercion,
/// without making any of those functions volatile.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yearless_date_text_uses_today_clock_across_functions_and_arithmetic() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    let call_op = |env: &CalcEnvironment, notation: Notation, op: &str, args: Vec<CalcValue>| {
        let target = catalogue().resolve_surface(notation, op).unwrap();
        let mode = NumericMode::Fast;
        let mut services = EvalServices::new(&mode).with_environment(env);
        invoke(
            target,
            &mut Given(args),
            &mut services,
            &mut FunctionCallScratch::new(),
        )
    };

    // 2026-11-20 (serial 46346, non-leap year): matches Excel 16.0.20527 live session.
    let e2026 = CalcEnvironment {
        now: Some(46346.5),
        ..host()
    };
    exact(c(&e2026, "TODAY", vec![]), 46346.0);
    for (input, value_expected, datevalue_expected) in [
        ("1-3", 46025.0, 46025.0),
        ("1/3", 46025.0, 46025.0),
        ("3/4", 46085.0, 46085.0),
        ("1 jan", 46023.0, 46023.0),
        ("jan 3", 46025.0, 46025.0),
        ("13-1", 46035.0, 46035.0),
        ("1-13", 46035.0, 46035.0),
        ("29-2", 47150.0, 47150.0),
        ("1-3 12:00", 46025.5, 46025.0),
    ] {
        exact(c(&e2026, "VALUE", vec![t(input)]), value_expected);
        exact(c(&e2026, "DATEVALUE", vec![t(input)]), datevalue_expected);
        exact(
            call_op(&e2026, Notation::Infix, "+", vec![t(input), n(0.0)]),
            value_expected,
        );
    }
    error(c(&e2026, "VALUE", vec![t("2-29")]), Value);
    error(c(&e2026, "DATEVALUE", vec![t("2-29")]), Value);
    error(
        call_op(&e2026, Notation::Infix, "+", vec![t("2-29"), n(0.0)]),
        Value,
    );

    // Unary `+` keeps text untouched; double unary `-` coerces through the same date grammar.
    text(call_op(&e2026, Notation::Prefix, "+", vec![t("1-3")]), "1-3");
    let neg = call_op(&e2026, Notation::Prefix, "-", vec![t("1-3")]).unwrap();
    exact(call_op(&e2026, Notation::Prefix, "-", vec![neg]), 46025.0);

    // Date and aggregate functions share the same coercion and clock.
    exact(c(&e2026, "SUM", vec![t("1-3"), n(0.0)]), 46025.0);
    exact(c(&e2026, "YEAR", vec![t("1-3")]), 2026.0);
    exact(c(&e2026, "MONTH", vec![t("1-3")]), 1.0);
    exact(c(&e2026, "DAY", vec![t("1-3")]), 3.0);
    exact(c(&e2026, "EDATE", vec![t("1-3"), n(1.0)]), 46056.0);
    exact(c(&e2026, "DAYS", vec![t("1-10"), t("1-3")]), 7.0);
    exact(c(&e2026, "TIMEVALUE", vec![t("1-3 12:00")]), 0.5);

    // NUMBERVALUE strips ASCII spaces and trailing percents before falling back to VALUE.
    for (input, dec, grp, expected) in [
        ("1e-3", ".", "e", 46025.0),
        ("1e-3%", ".", "e", 460.25),
        ("1e/3", ".", "e", 46025.0),
        ("1-3", ".", ",", 46025.0),
        ("1-3", ",", ".", 46025.0),
        ("1/3", ".", ",", 46025.0),
        ("3/4", ".", ",", 46085.0),
        ("1/2", ".", ",", 46024.0),
        ("1/2%", ".", ",", 460.24),
        ("1 1/2", ".", ",", 46328.0),
        ("1 jan", ".", ",", 46023.0),
        ("jan 3", ".", ",", 46025.0),
        ("13-1", ".", ",", 46035.0),
        ("1-13", ".", ",", 46035.0),
        ("29-2", ".", ",", 47150.0),
        ("2024/01/05", ".", ",", 45296.0),
        ("2024-01-05", ".", ",", 45296.0),
        ("1 jan 2020", ".", ",", 43831.0),
        ("1-jan-2020", ".", ",", 43831.0),
        ("12:00", ".", ",", 0.5),
        ("12:30", ".", ",", 0.5208333333333334),
        ("12:30:15", ".", ",", 0.5210069444444444),
        ("12:30%", ".", ",", 0.005208333333333334),
        ("1/2", "/", ",", 1.2),
        ("1/2", ".", "/", 12.0),
        ("1:3", ":", ",", 1.3),
        ("1-3", "-", ",", 1.3),
        ("1-3", ".", "-", 13.0),
    ] {
        exact(
            c(&e2026, "NUMBERVALUE", vec![t(input), t(dec), t(grp)]),
            expected,
        );
    }
    for input in ["2-29", "1-3 12:00", "2024/01/05 12:30", "12:30 pm"] {
        error(
            c(&e2026, "NUMBERVALUE", vec![t(input), t("."), t(",")]),
            Value,
        );
    }

    // Moving the shared clock to a leap year (2024-06-15, serial 45458) shifts all of them
    // together and makes "2-29" valid (2024-02-29 = 45351).
    let e2024 = CalcEnvironment {
        now: Some(45458.5),
        ..host()
    };
    exact(c(&e2024, "TODAY", vec![]), 45458.0);
    exact(c(&e2024, "VALUE", vec![t("1-3")]), 45294.0);
    exact(c(&e2024, "DATEVALUE", vec![t("1-3")]), 45294.0);
    exact(c(&e2024, "NUMBERVALUE", vec![t("1e-3"), t("."), t("e")]), 45294.0);
    exact(c(&e2024, "NUMBERVALUE", vec![t("1/3"), t("."), t(",")]), 45294.0);
    exact(call_op(&e2024, Notation::Infix, "+", vec![t("1-3"), n(0.0)]), 45294.0);
    exact(c(&e2024, "VALUE", vec![t("2-29")]), 45351.0);
    exact(c(&e2024, "DATEVALUE", vec![t("2-29")]), 45351.0);
    exact(c(&e2024, "NUMBERVALUE", vec![t("2-29"), t("."), t(",")]), 45351.0);
    exact(call_op(&e2024, Notation::Infix, "+", vec![t("2-29"), n(0.0)]), 45351.0);

    // Without a calculation clock, year-less date text is refused instead of guessing a year,
    // whereas an explicit-year date still evaluates.
    let no_clock = CalcEnvironment {
        now: None,
        ..host()
    };
    refused(c(&no_clock, "VALUE", vec![t("1-3")]));
    refused(c(&no_clock, "DATEVALUE", vec![t("1-3")]));
    refused(c(&no_clock, "NUMBERVALUE", vec![t("1e-3"), t("."), t("e")]));
    refused(call_op(&no_clock, Notation::Infix, "+", vec![t("1-3"), n(0.0)]));
    exact(c(&no_clock, "VALUE", vec![t("2024-01-05")]), 45296.0);
    exact(c(&no_clock, "NUMBERVALUE", vec![t("2024/01/05"), t("."), t(",")]), 45296.0);

    // Volatility (Excel 16.0.20527 WEEKNUM probe, 10/10): none of these functions are volatile,
    // unlike TODAY and NOW.
    for name in ["VALUE", "DATEVALUE", "NUMBERVALUE", "YEAR"] {
        assert!(
            !catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap()
                .traits()
                .volatile,
            "{name} must not be volatile"
        );
    }
    assert!(
        !catalogue()
            .resolve_surface(Notation::Infix, "+")
            .unwrap()
            .traits()
            .volatile
    );
    for name in ["TODAY", "NOW"] {
        assert!(
            catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap()
                .traits()
                .volatile,
            "{name} must be volatile"
        );
    }
}

/// Excel 20430 W111 and 20527 Touchstone (dc-agp44). On en-ZA the
/// Application setting is NBSP, but numeric input groups with ASCII space.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn host_application_group_reads_spaces_in_amounts() {
    let env = host_with_group("\u{a0}");
    exact(c(&env, "SIN", vec![t("2 000")]), f64::from_bits(0x3fed_c2e2_34ee_9247));
    error(c(&env, "EXP", vec![t("2 000")]), Num);
    exact(c(&env, "VALUE", vec![t("R1 234.50")]), 1234.5);
}

/// Touchstone 29bedb2b6722. An NBSP in the input is still invalid.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn host_application_group_rejects_nonbreaking_input_space() {
    let env = host_with_group("\u{a0}");
    for name in ["VALUE", "ABS"] {
        error(c(&env, name, vec![t("1\u{a0}234.5")]), Value);
    }
}

/// Excel, cbn1 im_reader_value.json. With space grouping the three digits
/// belong to the whole number and cannot also supply a numerator.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn host_application_group_distinguishes_a_fraction_from_grouped_digits() {
    let env = host_with_group("\u{a0}");
    error(c(&env, "IMREAL", vec![t("1 100/2")]), Num);
    exact(c(&env, "IMREAL", vec![t("1 351")]), 1351.0);
}

/// Excel 16.0.20527 (dc-3k5n, textrev): dates and times read by VALUE, and by a number argument, where a leading
/// blank is a field of the date or the time. The rows are a sample of 480,000 short texts of digits, separators,
/// AM/PM markers and month names, with every kind that an earlier reader missed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dates_and_times_read_by_one_grammar() {
    let env = CalcEnvironment { now: Some(46372.6), ..host_with_group(",") };
    let mut rows = 0;
    for line in include_str!("fixtures/date_time_text.tsv").lines().skip(1) {
        let (question, answer) = line.rsplit_once("|\t").unwrap();
        let (function, input) = question.split_once('\t').unwrap();
        let got = c(&env, function, vec![t(input)]).unwrap_or_else(|fault| panic!("{function} {input:?}: {fault:?}"));
        let got = match got.core() {
            calc_func::value::CoreValue::Number(x) => format!("{:016x}", x.to_bits()),
            calc_func::value::CoreValue::Error(_) => "#VALUE!".to_owned(),
            other => format!("{other:?}"),
        };
        assert_eq!(got, answer, "{function} {input:?}");
        rows += 1;
    }
    assert_eq!(rows, 966);
}

/// dc-rw9wi: the en-ZA host with Application separators "." and "," (use_system_separators
/// off; Touchstone, Excel 16.0.20625.20142, 2026-12-06) reads text as it does with "." and a
/// space: NUMBERVALUE falls back to the VALUE grammar for date and time text, a thin or other
/// measured space between digits is #VALUE!, a euro amount reads and a rand percentage does
/// not. With "." and U+00A0 (as Application.ThousandsSeparator reports the system space) the
/// sweep lane's rows (Excel 16.0.20625) agree on the forms checked below.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_host_reads_date_text_under_its_other_group_separators() {
    let host_with = |group: &str| CalcEnvironment {
        now: Some(46362.5),
        ..host_with_group(group)
    };
    let numbervalue = |env: &CalcEnvironment, args: &[&str]| {
        c(env, "NUMBERVALUE", args.iter().map(|a| t(a)).collect())
    };
    let comma = host_with(",");
    // Excel 20625 (dc-3k5n) starts a comma group only after a significant digit.
    for text in ["0,001", "(0,123)", "R00,001", "0,123 1/2", "0,001,100"] {
        for function in ["VALUE", "ABS"] {
            error(c(&comma, function, vec![t(text)]), Value);
        }
    }
    exact(c(&comma, "VALUE", vec![t("01,000")]), 1000.0);
    exact(c(&comma, "VALUE", vec![t("1,123 1/2")]), 1123.5);
    for (args, bits) in [
        (&["1/3"][..], 0x40e6_7920_0000_0000),
        (&["12:30"], 0x3fe0_aaaa_aaaa_aaab),
        (&["12:30", "e"], 0x3fe0_aaaa_aaaa_aaab),
        (&["1 1/2"], 0x40e6_9f00_0000_0000),
        (&["1 Jan"], 0x40e6_78e0_0000_0000),
        (&["R12%"], 0x3fbe_b851_eb85_1eb8),
        (&["1,234", ".", " "], 0x4093_4800_0000_0000),
        (&["1\u{a0}234", ".", "\u{a0}"], 0x4093_4800_0000_0000),
    ] {
        exact(numbervalue(&comma, args), f64::from_bits(bits));
    }
    for args in [&["12\u{2009}34"][..], &["12\u{2009}34", "123"], &["1\u{a0}234"]] {
        error(numbervalue(&comma, args), Value);
    }
    // Text the separators cannot read goes to the host with the group separator removed before
    // the first decimal separator and the decimal separator as the host's, for "." "," " " and
    // U+00A0 as for a letter.
    for (args, bits) in [
        (&["1,5/3", ".", ","][..], 0x40e6_8200_0000_0000),
        (&["1.5/3", ",", "."], 0x40e6_8200_0000_0000),
        (&["R1,5", ",", "."], 0x3ff8_0000_0000_0000),
        (&["R1.5", ",", "."], 0x402e_0000_0000_0000),
        (&["(1,5)", ",", " "], 0xbff8_0000_0000_0000),
        (&["1,5 jan", ".", ","], 0x40e6_7aa0_0000_0000),
        (&["12:30:1,5", ",", "."], 0x3fe0_aacf_1357_9be0),
    ] {
        exact(numbervalue(&comma, args), f64::from_bits(bits));
    }
    error(numbervalue(&comma, &["1,234.5", ",", "."]), Value);
    exact(c(&comma, "VALUE", vec![t("\u{20ac}12")]), 12.0);
    error(c(&comma, "VALUE", vec![t("R12%")]), Value);
    error(c(&comma, "VALUE", vec![t("12\u{2009}")]), Value);
    exact(c(&comma, "IMREAL", vec![t("2/4 ")]), 46057.0);
    error(c(&comma, "IMREAL", vec![t("12\u{2009}34")]), Num);

    let nbsp = host_with("\u{a0}");
    exact(numbervalue(&nbsp, &["1/3"]), 46025.0);
    exact(numbervalue(&nbsp, &["12:30", "e"]), f64::from_bits(0x3fe0_aaaa_aaaa_aaab));
    error(numbervalue(&nbsp, &["12\u{2009}34", "123"]), Value);
    error(numbervalue(&nbsp, &["12\u{2009}34", "abc"]), Value);
}

/// dc-5q9br (Touchstone, Excel 16.0.20625.20142, 2026-12-06): two colon fields with a decimal
/// fraction read as minutes:seconds.fraction, every seconds fraction rounds to milliseconds,
/// and two overflowing fields are #VALUE! (one reads).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_minutes_seconds_fraction_milliseconds_and_two_overflows() {
    let env = host();
    for (input, bits) in [
        ("12:30.5", 0x3f81_ca25_2adb_363c),
        ("0:0.5", 0x3ed8_45c8_a0ce_5129),
        ("100:30.5", 0x3fb1_de3e_f500_6117),
        ("9999:59.5", 0x401b_c71a_ed6a_9265),
        ("1:300.5", 0x3f71_1722_8339_44a5),
        ("25:61.5", 0x3f92_81b4_e81b_4e82),
        ("1:30.5 pm", 0x3fe0_0894_ab6c_d8f0),
        ("12:30.5 am", 0x3f81_ca25_2adb_363c),
        ("12:30 .5", 0x3f81_ca25_2adb_363c),
        ("12:30. 5", 0x3f81_ca25_2adb_363c),
        ("12:30.", 0x3fe0_aaaa_aaaa_aaab),
        ("1:30.0", 0x3f51_1111_1111_1111),
        ("10:59.9999", 0x3f7f_49f4_9f49_f49f),
        ("0:59.99949", 0x3f46_c153_3bd7_4e98),
        ("1:2:3.123456", 0x3fa6_101d_9063_7816),
        ("1:2:3.4567", 0x3fa6_109f_46d9_4206),
        ("0:0:0.0005", 0x3e48_daea_1d7f_4cf7),
        ("0:0:0.0004999", 0),
        ("23:59:59.9995", 0x3ff0_0000_0000_0000),
        ("24:59", 0x3ff0_a7d2_7d27_d27d),
        ("23:99", 0x3ff0_6eee_eeee_eeef),
        ("1-3 12:30.5", 0x40e6_7920_4728_94ab),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    exact(c(&env, "TIMEVALUE", vec![t("1-3 12:30.5")]), f64::from_bits(0x3f81_ca25_2ac0_0000));
    // A dot at the end, alone or after a space, closes a time without a fraction.
    for (input, bits) in [
        ("28:0 .", 0x3ff2_aaaa_aaaa_aaab),
        ("12:30 .", 0x3fe0_aaaa_aaaa_aaab),
        ("1:2:3.", 0x3fa6_0fed_cba9_8765),
        ("1:2:3 .", 0x3fa6_0fed_cba9_8765),
        ("12:30 pm.", 0x3fe0_aaaa_aaaa_aaab),
        ("123:45.", 0x4014_a000_0000_0000),
        ("1-3 12:30.", 0x40e6_7930_aaaa_aaab),
        ("1-3 12:30 .", 0x40e6_7930_aaaa_aaab),
        ("12 am.", 0),
        ("1:2:3 .5", 0x3fa6_10af_f9ee_8dd8),
        ("12:30 .5 pm", 0x3fe0_4728_94ab_6cd9),
        ("1:59.5 pm", 0x3fe0_0b54_9327_104f),
        ("11:59:59.9995 pm", 0x3ff0_0000_0000_0000),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [
        "10000:00.5", "1:005.5", "60:60.5", "99:99.5", "100:100.5", "24:60", "100:60", "99:99",
        "24:60:00", "23:60:60", "0:60:60", "25:00:60", "24:59:60", "24:60:00.5", "12:30.5.5", "-12:30.5",
        "12:30.5 .", "12:30.5.", "24:60 .", "12:30 ..", "1:60 pm", "0:60 am", "1:30:60 pm", "1:60:00 am",
        "1:60.0 am", "60:00.0 am", "12:0:60 am",
    ] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 (dc-3k5n) checks the width of the field after the
/// fraction even though its value makes no contribution to the time.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_checks_the_field_after_a_fraction() {
    let env = host();
    for input in ["1:02.0:001", "1:02.0:0000", "1:02.0:10000"] {
        for name in ["VALUE", "ABS", "YEAR", "DATEVALUE", "TIMEVALUE", "NUMBERVALUE"] {
            error(c(&env, name, vec![t(input)]), Value);
        }
    }
    exact(c(&env, "VALUE", vec![t("1:02.0:100")]), f64::from_bits(0x3fa6_0b60_b60b_60b6));
}

/// Excel 20625 (dc-3k5n) allows spaces on either side of the
/// fractional point, including after a date and before another colon.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_spaces_around_the_fractional_point() {
    let env = host();
    for (input, bits) in [
        ("3:12 . 7:4", 0x3fc1_13fc_a99a_d04a),
        ("3:12:07 . 014", 0x3fc1_13ba_0efb_753f),
        ("3:12. 12345678912345678:4", 0x4240_a272_acf9_2da0),
        ("2001/01/16 3:12. 150:4", 0x40e2_0564_5280_cbe4),
        ("2001/01/16 3:12:07. 12345678912345678", 0x40e2_0564_44f1_290c),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    error(c(&env, "VALUE", vec![t("3:12 . 7:001")]), Value);
}

/// Excel 20625 (dc-3k5n). A fraction can also supply whole seconds.
/// The digit-by-digit reading differs from converting the integer once.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_reads_all_whole_seconds_digits() {
    let env = host();
    for (input, bits) in [
        ("1:02.4294967296", 0x3f47_ad41_361b_4cf4),
        ("1:02.4294967296:4", 0x40e8_45ca_018e_c640),
        ("1:02.1234567891:0", 0x40cb_e882_fabc_ad4b),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for (input, bits) in [
        (" :03:12.12345678901234567", 0x4240_a272_acb8_e0b9),
        (" 3 Jan 12:03:12.50969429867812036", 0x4261_2b46_bb02_506e),
        (" 3 Jan 12:03:12.496843221247965504587", 0x4334_6e0c_ac71_0e66),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
}

/// Excel 20625 (dc-3k5n). A fraction makes the AM/PM marker a
/// numeric field even when a closing separator or date follows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_numeric_marker_before_a_date_or_another_field() {
    let env = host();
    for (input, bits) in [
        ("2 am.4:09", 0x4146_c16c_1f79_22aa),
        ("2 am.4 2004-01-02", 0x40f5_6924_5511_5ebd),
        ("11:08 pm.4:", 0x40e8_45d7_7707_d00f),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["2 am.4:099", "2 am.60:09", "11:08 pm.4:09"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 (dc-3k5n). After a date, the last point gives
/// the scale of the seconds read after the first point.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_before_time_with_two_fractional_points() {
    let env = host();
    for (input, bits) in [
        ("1:2.3:4.", 0x3fa6_1062_4dd2_f1aa),
        ("2-Jan-2012 1:2.3:4.25", 0x40e3_f9c1_60ff_9724),
        ("2-Jan-2012 1:2.30:4.1", 0x40e3_f9c1_63d7_0a3d),
        ("3 Apr 2012 1:02.30 pm.1", 0x40e4_0550_0629_b7f1),
        ("3 Apr 2012 1:02:03.30 am.1", 0x40e4_0541_6147_ae14),
        ("2-Jan-2012 1:02.32767:07.1", 0x40e3_f9ce_ba30_170f),
        ("2-Jan-2012 1:02.65536:07.1", 0x40e3_f9d9_a67e_ac2f),
        ("2-Jan-2012 1:02.1234567890:07.1", 0x40ea_f3e0_c56c_646e),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["1:2.3:4.25", "2-Jan-2012 1:02.32768:07.1", "2-Jan-2012 1:2.3:4.2:", "2-Jan-2012 1:2.3:4.2 pm"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A marker before the point fills
/// minutes, or hours if a colon after the point supplies seconds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn shifted_clock_marker_before_the_fractional_point() {
    let env = host();
    for (input, bits) in [
        (" 16 Jan 01 am.4", 0x4147_0981_94ce_5129),
        (" 16 Jan 01 am.4 5", 0x4147_0981_94ce_81b5),
        (" 16 Jan 01:23 am.4", 0x4147_0982_0f78_fbd4),
        (" 16 Jan 01 pm.4:05", 0x41a5_5675_a996_c9c4),
        (" /2001/01 16 am.4:05.001", 0x41a5_5675_a981_73af),
        (" Jan 16 am.4:5 6 7 8", 0x41a5_56bc_ff81_746f),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    error(c(&env, "YEAR", vec![t(" 16 Jan 01 am.4")]), Num);
    for tail in [":24 am.4", ":2 am.4:05", " am.60:5", " am.4:60", " am.4:5 6 7 8", " am.:4"] {
        error(c(&env, "ABS", vec![t(&format!(" 16 Jan 01{tail}"))]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A leading blank shifts the year into
/// the first time field. A colon after the point puts the digits
/// between them in minutes and the final field in seconds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_date_fraction_before_seconds() {
    let env = host();
    for (input, bits) in [
        (" 16 Jan 01:02.30:4", 0x40e2_0563_55b7_6505),
        (" 16 Jan:01.1:4", 0x40e6_7ac1_5b70_7d01),
        (" 9 Sep 01 : 02 . 30 : 4", 0x40e2_22e3_55b7_6505),
        (" 9 Sep 01 : 02. 30 : 4", 0x40e2_22e3_55b7_6505),
        (" 9 Sep 01 : 02. 30", 0x40e2_22e0_0e38_e38e),
        (" 9 Sep 01:02.0005:105", 0x40e2_22e2_d111_556b),
        (" 9 Sep 01:02.30:4 5", 0x40e2_22e3_55b7_6505),
        (" 9 Sep 01:02.30:4.5", 0x40e2_22e3_55c0_21fb),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    exact(c(&env, "YEAR", vec![t(" 16 Jan 01:02.30:4")]), 2001.0);
    for tail in ["01:02.30:0001", "01:02.30:10000", "01:02:30.3:4", "01:02.30:4:5", "01:02.30:4 pm"] {
        error(c(&env, "ABS", vec![t(&format!(" 9 Sep {tail}"))]), Value);
    }
}

/// Excel 20625 (dc-3k5n) stores the time fraction before adding the
/// day through x87, including when a leading space shifted the fields.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spaced_date_fraction_rounds_at_the_serial_midpoint() {
    let env = host();
    for (input, bits) in [
        (" 2 Dec 1905:6:6.40 23", 0x40a0_e682_5f29_ea6e),
        (" 2 Dec 2066:0:2.12 23", 0x40ed_c500_0c89_909e),
        (" 2 Dec 1905:6.21:27", 0x40a0_e687_a0d6_1592),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A leading blank and colon shift a
/// month name or marker into the same clock fields as numbers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn shifted_clock_named_fields_and_terminators() {
    let env = host();
    for (input, bits) in [
        (" :7 pm.5", 0x4146_c16c_3a3a_c902),
        (" :Jan:08.3", 0x41a5_5555_5542_dcbb),
        (" :Jan.003:01", 0x41a5_5555_5541_1296),
        (" :7:Jan", 0x4146_c16c_2d2f_684c),
        (" :7:Jan.3", 0x4146_c16c_3c01_2345),
        (" :7 . ", 0x401a_9c71_c71c_71c7),
        (" :7:05.25, ", 0x3fd2_e84b_da12_f685),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [" :Jan", " :Jan:60", " :24:Mar", " :7 pm.60", " :7:pm", " :8,", " :7.05.", " :7:05.25."] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
}

/// Excel 20625 en-ZA (dc-3k5n). A second point sets the scale.
/// A separate number leaves the first scale in effect. The day and
/// month following either one are in the calculation year.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn shifted_clock_before_a_day_and_month() {
    let env = host();
    for (input, bits) in [
        (" :3 7 4 Aug", 0x40e6_93c4_27d2_7d28),
        (" :3 5, 4-Aug", 0x40e6_93c4_1c71_c71c),
        (" :3 5 , 4 , Aug", 0x40e6_93c4_1c71_c71c),
        (" :3 pm 5, 4/Aug", 0x4147_1bbb_24e5_73ad),
        (" :3 pm 7 4 Aug", 0x4147_1bbb_24e6_35db),
        (" :3:09 7 4 Aug", 0x40e6_93c4_33dd_1bb0),
        (" :3.09 7 4 Aug", 0x40e6_93c0_11ed_3816),
        (" :3:09.2 7 4 Aug", 0x40e6_93c4_3374_bc6a),
        (" :9.13:22, 7 18 Feb", 0x40e6_7eec_4c0f_f590),
        (" :7.5:02.03 17 Jan", 0x40e6_7ae9_71f8_244a),
        (" :2.3:4 2001 4 Jun", 0x40e6_8c22_bc26_8862),
        (" :2.03:9999.00001 4 Jun", 0x40e6_8c26_6fcb_d05d),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [
        " :3 pm 60 4 Aug", " :24 60 4 Aug", " :3:Aug 7 4 Aug", " :7.5:02 17 Jan",
        " :3 5, 4 Aug", " :3 5 , 4Aug", " :3 5, 4 Aug, ",
        " :7.5:02.03 17 Jan 2001", " :7.5:02.03 Jan 17", " :7.5:02.03 29 Feb",
    ] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    // The leading blank shifts argument fields only. VALUE trims it.
    let input = " :7 9, 16-Jan";
    exact(c(&env, "DAY", vec![t(input)]), 16.0);
    exact(c(&env, "MONTH", vec![t(input)]), 1.0);
    exact(c(&env, "YEAR", vec![t(input)]), 2026.0);
    for function in ["VALUE", "DATEVALUE", "TIMEVALUE"] {
        error(c(&env, function, vec![t(input)]), Value);
    }
}

/// Excel 20625 (dc-3k5n) rounds a following field to milliseconds
/// using the width of the fraction in a shifted time.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_shifted_fraction_with_a_following_field() {
    let env = host();
    for (input, bits) in [
        (" :2.5:04", 0x3fb6_3c39_f368_9986),
        (" :2.12345678901234567:5", 0x429f_3097_03da_85b0),
        (" 6 May 12:07:26.0023 4", 0x40e4_0969_eb6c_d8f0),
        (" 6 May 12:07:26.0023 5", 0x40e4_0969_eb6c_df26),
        (" 6 May 12:07:26.05432 45", 0x40e4_096b_ec47_4cfd),
        (" 6 May 12:07:26.05432 50", 0x40e4_096b_ec47_5334),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    error(c(&env, "ABS", vec![t(" :2.12345678901234567:60")]), Value);
}

/// dc-5q9br (Touchstone, Excel 16.0.20625.20142, 2026-12-06): after "h:m.f" a further colon field
/// makes the text hours:minutes, the fraction's digits counting as whole seconds and as the
/// fraction and the last field ignored; a mixed fraction takes one trailing percent sign.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_text_colon_after_a_fraction_and_fraction_percent() {
    let env = host();
    for (input, bits) in [
        ("1:2.3:4", 0x3fa6_1062_4dd2_f1aa),
        ("1:2.3:45", 0x3fa6_1062_4dd2_f1aa),
        ("1:2.30:4", 0x3fa6_3958_1062_4dd3),
        ("1:2.03:4", 0x3fa6_0ff9_7247_4539),
        ("1:2.300:4", 0x3fa7_d2f1_a9fb_e76d),
        ("1:30.5:00", 0x3fb0_042b_fe7b_a376),
        ("1:30.5:60", 0x3fb0_042b_fe7b_a376),
        ("1:30.25:00", 0x3fb0_1327_104e_e2cc),
        ("0:0.5:0", 0x3f10_aff9_ee8d_d7cc),
        ("12:30.5:7", 0x3fe0_ab30_2a7a_1f19),
        ("1:2.3:4 pm", 0x3fe1_6106_24dd_2f1b),
        ("1:2.3:", 0x3f47_a0ba_e622_6fce),
        ("1 1/2%", 0x3f8e_b851_eb85_1eb8),
        ("1 1/2 %", 0x3f8e_b851_eb85_1eb8),
        ("2 1/4%", 0x3f97_0a3d_70a3_d70a),
        ("0 1/2%", 0x3f74_7ae1_47ae_147b),
        ("-1 1/2%", 0xbf8e_b851_eb85_1eb8),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["1:2.3:4.5", "1 1/2%%", "1 1/2%5"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// dc-h8xb0 (Touchstone, Excel 16.0.20625.20142, 2026-12-06): worksheet number coercion (an
/// operator, a number argument, a cell) does not read date or time text after a leading space,
/// while VALUE, DATEVALUE, TIMEVALUE and the complex functions' reading do; a number, fraction,
/// percentage or currency amount after a leading space still reads.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn number_coercion_refuses_date_text_after_a_leading_space() {
    let env = host();
    for (function, input) in [
        ("ABS", " 1/3"),
        ("ABS", " 12:30"),
        ("ABS", " 1-3"),
        ("ABS", " jan 3"),
        ("ABS", "  1/3"),
        ("INT", " 1/3"),
        ("SQRT", " 1/3"),
        ("DAY", " 1/3"),
        ("YEAR", " 1/3"),
        ("WEEKDAY", " 1/3"),
        ("MONTH", " jan 3"),
        ("HOUR", " 12:30"),
        ("MINUTE", " 12:30"),
        ("ABS", " 12:30 pm"),
        ("ABS", " 2026/1/3"),
        ("ABS", " 3 jan 2026"),
        ("ABS", " 1/3 "),
        ("ABS", " 1/3 12:00"),
        ("ABS", " 12:30:00"),
        ("ABS", " 12 am"),
        ("ABS", " 1-jan-2026"),
    ] {
        error(c(&env, function, vec![t(input)]), Value);
    }
    error(c(&env, "COMPLEX", vec![t(" 1/3"), n(1.0)]), Value);
    for function in ["SUM", "AVERAGE", "MAX", "PRODUCT"] {
        error(c(&env, function, vec![t(" 1/3")]), Value);
        exact(c(&env, function, vec![t("1/3")]), 46025.0);
    }
    error(c(&env, "MIN", vec![t(" 12:30")]), Value);
    exact(c(&env, "COUNT", vec![t(" 1/3")]), 0.0);
    exact(c(&env, "COUNT", vec![t(" 12:30")]), 0.0);
    exact(c(&env, "COUNT", vec![t("1/3")]), 1.0);
    exact(c(&env, "COUNT", vec![t(" 1")]), 1.0);
    for (function, input, expected) in [
        ("ABS", " 1", 1.0),
        ("ABS", " 1 1/3", 4.0 / 3.0),
        ("ABS", "12 am", 0.0),
        ("ABS", " 1 1/2", 1.5),
        ("ABS", " 1%", 0.01),
        ("ABS", " R1", 1.0),
        ("ABS", " (1)", 1.0),
        ("ABS", "1/3 ", 46025.0),
        ("ABS", "1/3", 46025.0),
        ("VALUE", " 1/3", 46025.0),
        ("DATEVALUE", " 1/3", 46025.0),
        ("IMREAL", " 1/3", 46025.0),
    ] {
        exact(c(&env, function, vec![t(input)]), expected);
    }
    exact(c(&env, "TIMEVALUE", vec![t(" 12:30")]), f64::from_bits(0x3fe0_aaaa_aaaa_aaab));
    // Of dates after a leading space only a day and a month name read.
    for (input, bits) in [
        (" 3 jan", 0x40e6_7920_0000_0000),
        (" 3 january", 0x40e6_7920_0000_0000),
        (" 3-jan", 0x40e6_7920_0000_0000),
        (" 3jan", 0x40e6_7920_0000_0000),
        ("  3 jan ", 0x40e6_7920_0000_0000),
        (" 03 jan", 0x40e6_7920_0000_0000),
        (" 31 dec", 0x40e6_a660_0000_0000),
        (" 3 sept", 0x40e6_9780_0000_0000),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [" 3 jan 26", " jan 3", " january 3", " 3 jan.", " 2026 jan", " 3 am", " 32 jan", " 29 feb", " 3-jan-2026"] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    // dc-rypq7 (Touchstone, Excel 16.0.20625, lane fxc1, 2026-12-11): a day and a month name with
    // a time or a marker read with the fields one place early, the first number a year, a marker
    // minus 22 or 21 in 32 unsigned bits, -10000 in the field after the last.
    for (input, bits) in [
        (" 3 jan 12:00", 0x40e3_f901_c71c_71c7_u64),
        ("  3 jan 12:00", 0x40e3_f901_c71c_71c7),
        (" 3-jan 12:00", 0x40e3_f901_c71c_71c7),
        (" 3 jan 0:00", 0x40e1_d521_c71c_71c7),
        (" 3 jan 30:00", 0x40c5_6507_1c71_c71c),
        (" 3 jan 12:61", 0x40e3_f953_1c71_c71c),
        (" 3 jan 12:00:30", 0x40e3_f9dc_f684_bda1),
        (" 3 jan 5:7:9", 0x40e2_ba65_d462_9b7f),
        (" 29 feb 12:00", 0x40e4_0021_c71c_71c7),
        (" 3 jan pm", 0x41a5_56bc_d7b1_c71c),
        (" 3 jan am", 0x41a5_56bc_d79c_71c7),
        (" 3 jan p", 0x41a5_56bc_d7b1_c71c),
        (" 3 jan 1 pm", 0x41a5_5675_81b1_c71c),
        (" 3 jan 2026 pm", 0x41a5_56bc_d7b1_c71c),
        (" 3 jan 12:00 pm", 0x4147_1153_8612_f685),
        (" 3 jan 0:00 am", 0x4147_08c4_05fc_3519),
    ] {
        exact(c(&env, "ABS", vec![t(input)]), f64::from_bits(bits));
    }
    for input in [" 3 jan 100:00", " 3 jan 1:30 pm", " 3 jan 2012 12:00"] {
        error(c(&env, "ABS", vec![t(input)]), Value);
    }
    // VALUE reads the same text as a date and time (46025.5). dc-3bdic (Touchstone, Excel
    // 16.0.20625, lane fxo3, 2026-12-12): with a fraction its digits are the seconds, 3 Jan 2012
    // 0:00:05 (calc-fml's sheet_probes/spaced_date_fractions* hold the readings).
    exact(c(&env, "VALUE", vec![t(" 3 jan 12:00")]), 46025.5);
    exact(c(&env, "ABS", vec![t(" 3 jan 12:00.5")]), f64::from_bits(0x40e3_f9e0_0079_5ceb));
}

/// dc-rypq7 (Touchstone, Excel 16.0.20625, lane fxc1, 2026-12-11): a month name in a time's
/// minutes reads as minus the month's number in 32 unsigned bits; a weekday or a marker there, an
/// hour of 24 or more beside it, and a marker after it are #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_month_name_in_the_minutes_reads_as_minus_its_number() {
    let env = host();
    for (input, bits) in [
        ("3:jan", 0x4146_c16c_26aa_aaab_u64),
        ("3 : jan", 0x4146_c16c_26aa_aaab),
        ("3:january", 0x4146_c16c_26aa_aaab),
        ("3:feb", 0x4146_c16c_2693_e93f),
        ("3:dec", 0x4146_c16c_25b0_5b06),
        ("0:jan", 0x4146_c16c_16aa_aaab),
        ("12:jan", 0x4146_c16c_56aa_aaab),
        ("3:jan:5", 0x4146_c16c_26ac_901e),
        ("3:jan:00", 0x4146_c16c_26aa_aaab),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["3:mon", "3:pm", "3:am", "25:jan", "3:jan pm", "3:jan 2026", "3:ja"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
}

/// dc-h8xb0 (Touchstone, Excel 16.0.20625.20142, 2026-12-06): a slash between a day or year and a
/// month name serves as a hyphen does.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_slash_beside_a_month_name_reads_as_a_hyphen() {
    let env = host();
    for (input, bits) in [
        ("3/jan", 0x40e6_7920_0000_0000),
        ("jan/3", 0x40e6_7920_0000_0000),
        ("3/jan/2026", 0x40e6_7920_0000_0000),
        ("3/jan-2026", 0x40e6_7920_0000_0000),
        ("3-jan/2026", 0x40e6_7920_0000_0000),
        ("jan/2026", 0x40e6_78e0_0000_0000),
        ("13/jan", 0x40e6_7a60_0000_0000),
        ("jan/32", 0x40c6_d480_0000_0000),
        ("3 / jan", 0x40e6_7920_0000_0000),
        ("3/jan 12:00", 0x40e6_7930_0000_0000),
        ("3/sept", 0x40e6_9780_0000_0000),
        ("jan/1900", 0x3ff0_0000_0000_0000),
    ] {
        exact(c(&env, "VALUE", vec![t(input)]), f64::from_bits(bits));
    }
    for input in ["2026/jan", "jan/3/2026", "31/feb", "29/feb", "3//jan", "3.jan"] {
        error(c(&env, "VALUE", vec![t(input)]), Value);
    }
    exact(c(&env, "ABS", vec![t(" 3/jan")]), 46025.0);
}

/// dc-ukqev (Touchstone, Excel 16.0.20625.20142, 2026-12-06): a TEXT code longer than 255
/// characters is #VALUE! whatever it holds ("a" x 255 is the weekday name, "a" x 256 #VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_code_longer_than_255_characters_is_value_error() {
    let e = CalcEnvironment {
        profile: Some(
            FormatProfile::for_culture("en-ZA")
                .unwrap()
                .with_separators(".", ",")
                .unwrap(),
        ),
        ..host()
    };
    for (count, code) in [(255, "a"), (253, "a"), (255, "0")] {
        let code = code.repeat(count);
        assert!(matches!(c(&e, "TEXT", vec![n(1.5), t(&code)]), Ok(ref v) if v.as_text().is_some()), "{count}");
    }
    text(c(&e, "TEXT", vec![n(1.5), t(&"a".repeat(255))]), "Sunday");
    for count in [256, 300, 1000] {
        error(c(&e, "TEXT", vec![n(1.5), t(&"a".repeat(count))]), Value);
        error(c(&e, "TEXT", vec![n(1.5), t(&"0".repeat(count))]), Value);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_fixed_dollar() {
    let e = host();
    text(c(&e, "TEXT", vec![n(1234.5), t("#,##0.00")]), "1,234.50");
    text(c(&e, "TEXT", vec![n(1234567.891), t("#,##0")]), "1234,568");
    text(
        c(&e, "TEXT", vec![n(1.0 / 3.0), t("General")]),
        "0.333333333",
    );
    text(
        c(&e, "TEXT", vec![n(45000.0), t("dd mmm yyyy")]),
        "15 Mar 2023",
    );
    text(c(&e, "TEXT", vec![t("abc"), t("0.00")]), "abc");
    text(c(&e, "TEXT", vec![t("12"), t("0.00")]), "12.00");
    text(c(&e, "TEXT", vec![b(true), t("0")]), "TRUE");
    error(c(&e, "TEXT", vec![n(-1.0), t("yyyy")]), Value);
    // Excel 16.0.20430 under en-ZA (dc-uar): a fraction with an integer part is #VALUE!, and a
    // fraction alone renders.
    error(c(&e, "TEXT", vec![n(5.0), t("# ?/?")]), Value);
    text(c(&e, "TEXT", vec![n(0.7), t("?/?")]), "2/3");
    text(c(&e, "FIXED", vec![n(1234.567)]), "1 234.57");
    text(c(&e, "FIXED", vec![n(1234.567), n(1.0), b(true)]), "1234.6");
    text(c(&e, "DOLLAR", vec![n(1234.567)]), "R1 234.57");
    text(c(&e, "DOLLAR", vec![n(-1234.567)]), "-R1 234.57");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn delimited_split_regex_and_conversions() {
    let e = host();
    text(c(&e, "TEXTBEFORE", vec![t("a-b-c"), t("-")]), "a");
    text(c(&e, "TEXTAFTER", vec![t("a-b-c"), t("-"), n(-1.0)]), "c");
    text(
        c(
            &e,
            "TEXTBEFORE",
            vec![t("a-b-c"), t("-"), n(-1.0), n(0.0), n(1.0)],
        ),
        "a-b",
    );
    error(
        c(
            &e,
            "TEXTAFTER",
            vec![t("a-b-c"), t("-"), n(-4.0), n(0.0), n(1.0)],
        ),
        NA,
    );
    text(
        c(
            &e,
            "TEXTBEFORE",
            vec![
                t("a-b-c"),
                t("x"),
                missing(),
                missing(),
                missing(),
                t("none"),
            ],
        ),
        "none",
    );
    one_text(c(&e, "TEXTSPLIT", vec![t("ab"), t("-")]), "ab");
    let (rows, cols, _) = {
        let value = c(&e, "TEXTSPLIT", vec![t("1,2;3"), t(","), t(";")]).unwrap();
        let array = value.as_array().expect("an array").clone();
        let shape = array.shape();
        (shape.rows, shape.cols, ())
    };
    assert_eq!((rows, cols), (2, 2));
    assert_eq!(
        c(&e, "REGEXTEST", vec![t("ab12"), t("[0-9]")])
            .unwrap()
            .as_logical(),
        Some(true)
    );
    text(c(&e, "REGEXEXTRACT", vec![t("ab12"), t("[0-9]+")]), "12");
    text(
        c(&e, "REGEXREPLACE", vec![t("ab12"), t("[0-9]"), t("x")]),
        "abxx",
    );
    // Alternation reads (dc-zmk.12).
    assert_eq!(c(&e, "REGEXTEST", vec![t("ab"), t("(a|b)")]).unwrap().as_logical(), Some(true));
    text(c(&e, "VALUETOTEXT", vec![t("a\"b"), n(1.0)]), "\"a\"\"b\"");
    text(
        c(
            &e,
            "ARRAYTOTEXT",
            vec![
                arr_values(vec![vec![n(1.0), t("a")], vec![b(true), e_na()]]),
                n(1.0),
            ],
        ),
        "{1,\"a\";TRUE,#N/A}",
    );
    text(
        c(
            &e,
            "ARRAYTOTEXT",
            vec![arr_values(vec![
                vec![n(1.0), t("a")],
                vec![b(true), e_na()],
            ])],
        ),
        "1, a, TRUE, #N/A",
    );
    text(c(&e, "ASC", vec![t("ＡＢＣ")]), "ＡＢＣ");
    exact(c(&e, "HYPERLINK", vec![t("x"), n(5.0)]), 5.0);
    assert_excel_capture(
        c(&e, "HYPERLINK", vec![t("https://example.com")]),
        include_bytes!("captures/catalogue/sections/f2_rows.capture.json"),
        "f2_rows",
        179,
        4,
    );
    // Excel 16.0.20430: ENCODEURL("a b") is a%20b (dc-uar; sheet dcuar_text of the catalogue oracle).
    text(c(&e, "ENCODEURL", vec![t("a b")]), "a%20b");
    // Excel: BAHTTEXT of these numbers on this machine, read ad hoc.
    for (number, expected) in [
        (
            0.0,
            "\u{0e28}\u{0e39}\u{0e19}\u{0e22}\u{0e4c}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            1.0,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            11.0,
            "\u{0e2a}\u{0e34}\u{0e1a}\u{0e40}\u{0e2d}\u{0e47}\u{0e14}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            21.0,
            "\u{0e22}\u{0e35}\u{0e48}\u{0e2a}\u{0e34}\u{0e1a}\u{0e40}\u{0e2d}\u{0e47}\u{0e14}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            101.0,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e23}\u{0e49}\u{0e2d}\u{0e22}\u{0e40}\u{0e2d}\u{0e47}\u{0e14}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            1234567.89,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e25}\u{0e49}\u{0e32}\u{0e19}\u{0e2a}\u{0e2d}\u{0e07}\u{0e41}\u{0e2a}\u{0e19}\u{0e2a}\u{0e32}\u{0e21}\u{0e2b}\u{0e21}\u{0e37}\u{0e48}\u{0e19}\u{0e2a}\u{0e35}\u{0e48}\u{0e1e}\u{0e31}\u{0e19}\u{0e2b}\u{0e49}\u{0e32}\u{0e23}\u{0e49}\u{0e2d}\u{0e22}\u{0e2b}\u{0e01}\u{0e2a}\u{0e34}\u{0e1a}\u{0e40}\u{0e08}\u{0e47}\u{0e14}\u{0e1a}\u{0e32}\u{0e17}\u{0e41}\u{0e1b}\u{0e14}\u{0e2a}\u{0e34}\u{0e1a}\u{0e40}\u{0e01}\u{0e49}\u{0e32}\u{0e2a}\u{0e15}\u{0e32}\u{0e07}\u{0e04}\u{0e4c}",
        ),
        (
            1000001.0,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e25}\u{0e49}\u{0e32}\u{0e19}\u{0e40}\u{0e2d}\u{0e47}\u{0e14}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            0.5,
            "\u{0e2b}\u{0e49}\u{0e32}\u{0e2a}\u{0e34}\u{0e1a}\u{0e2a}\u{0e15}\u{0e32}\u{0e07}\u{0e04}\u{0e4c}",
        ),
        (
            0.01,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e2a}\u{0e15}\u{0e32}\u{0e07}\u{0e04}\u{0e4c}",
        ),
        (
            -12.25,
            "\u{0e25}\u{0e1a}\u{0e2a}\u{0e34}\u{0e1a}\u{0e2a}\u{0e2d}\u{0e07}\u{0e1a}\u{0e32}\u{0e17}\u{0e22}\u{0e35}\u{0e48}\u{0e2a}\u{0e34}\u{0e1a}\u{0e2b}\u{0e49}\u{0e32}\u{0e2a}\u{0e15}\u{0e32}\u{0e07}\u{0e04}\u{0e4c}",
        ),
        (
            10.0,
            "\u{0e2a}\u{0e34}\u{0e1a}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            20.0,
            "\u{0e22}\u{0e35}\u{0e48}\u{0e2a}\u{0e34}\u{0e1a}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            1000000.0,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e25}\u{0e49}\u{0e32}\u{0e19}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            11000000.0,
            "\u{0e2a}\u{0e34}\u{0e1a}\u{0e40}\u{0e2d}\u{0e47}\u{0e14}\u{0e25}\u{0e49}\u{0e32}\u{0e19}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            1.005,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e1a}\u{0e32}\u{0e17}\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e2a}\u{0e15}\u{0e32}\u{0e07}\u{0e04}\u{0e4c}",
        ),
        (
            100000000000.0,
            "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}\u{0e41}\u{0e2a}\u{0e19}\u{0e25}\u{0e49}\u{0e32}\u{0e19}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
        (
            2.999,
            "\u{0e2a}\u{0e32}\u{0e21}\u{0e1a}\u{0e32}\u{0e17}\u{0e16}\u{0e49}\u{0e27}\u{0e19}",
        ),
    ] {
        text(call("BAHTTEXT", vec![n(number)]), expected);
    }
}

fn e_na() -> CalcValue {
    e(NA)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn address_formats_references() {
    text(call("ADDRESS", vec![n(2.0), n(3.0)]), "$C$2");
    text(call("ADDRESS", vec![n(2.0), n(3.0), n(2.0)]), "C$2");
    text(
        call("ADDRESS", vec![n(2.0), n(3.0), n(2.0), b(false)]),
        "R2C[3]",
    );
    text(
        call(
            "ADDRESS",
            vec![n(2.0), n(3.0), n(1.0), b(false), t("[Book1]Sheet1")],
        ),
        "[Book1]Sheet1!R2C3",
    );
    text(
        call(
            "ADDRESS",
            vec![n(2.0), n(3.0), n(1.0), b(false), t("EXCEL SHEET")],
        ),
        "'EXCEL SHEET'!R2C3",
    );
    error(call("ADDRESS", vec![n(0.0), n(3.0)]), Value);
}

struct Host {
    sheet: SheetId,
    formulas: Vec<(CellKey, String)>,
}

impl HostFacts for Host {
    fn pivot_data_cell(
        &mut self,
        _: &str,
        _: &[calc_func::value::GridArea],
        _: &[(String, calc_func::value::CalcValue)],
    ) -> calc_func::PivotLookup {
        calc_func::PivotLookup::NotModelled
    }

    fn is_external_sheet(&mut self, _: SheetId) -> bool {
        false
    }
    fn sheet_named(&mut self, _: &str) -> Option<SheetId> {
        None
    }
    fn sheet_name(&mut self, _: SheetId) -> Option<String> {
        None
    }
    fn workbook_facts(&mut self) -> Option<std::sync::Arc<dyn calc_func::WorkbookFacts>> {
        None
    }

    fn caller(&mut self) -> Option<CellKey> {
        CellKey::new(self.sheet, 1, 1).ok()
    }
    fn is_formula(&mut self, cell: CellKey) -> Option<bool> {
        Some(self.formulas.iter().any(|(at, _)| *at == cell))
    }
    fn formula_text(&mut self, cell: CellKey) -> Option<Option<String>> {
        Some(
            self.formulas
                .iter()
                .find(|(at, _)| *at == cell)
                .map(|(_, f)| f.clone()),
        )
    }
    fn sheet_index(&mut self, sheet: SheetId) -> Option<u32> {
        (sheet == self.sheet).then_some(1)
    }
    fn sheet_count(&mut self) -> Option<u32> {
        Some(3)
    }
}

/// Live Excel (16.0.20625, dc-j9k.236-.239): WORKDAY.INTL checks the target range first (start +
/// floor(days) outside 0..=2958465 is #NUM!), returns the start for zero days without reading the
/// weekend or the holidays, reads the holidays before the weekend, and only then rejects a bad weekend.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workday_intl_checks_range_then_zero_days_then_holidays_then_weekend() {
    let env = host();
    let w = |args: Vec<CalcValue>| c(&env, "WORKDAY.INTL", args);
    // The target is out of range: #NUM! whatever the weekend says.
    error(w(vec![n(61.0), n(-100.0), t("1111111")]), Num);
    error(w(vec![n(61.0), n(-100.0), t("abc")]), Num);
    error(w(vec![n(61.0), n(-62.0), t("abc")]), Num);
    error(w(vec![n(61.0), n(-61.5), t("abc")]), Num);
    error(w(vec![n(61.0), n(2958405.0), t("abc")]), Num);
    error(w(vec![n(2958465.0), n(1.0), t("abc")]), Num);
    error(w(vec![n(61.0), n(-100.0), n(1.0), e(NA)]), Num);
    // In range: a bad weekend is #VALUE! (text) or #NUM! (code).
    error(w(vec![n(61.0), n(-61.0), t("abc")]), Value);
    error(w(vec![n(61.0), n(-60.5), t("abc")]), Value);
    error(w(vec![n(61.0), n(-0.5), t("abc")]), Value);
    error(w(vec![n(61.0), n(2958404.0), t("abc")]), Value);
    error(w(vec![n(61.0), n(1.0), t("1111111")]), Value);
    error(w(vec![n(61.0), n(1.0), n(0.0)]), Num);
    error(w(vec![n(61.0), n(1.0), n(18.0)]), Num);
    // Holidays are read before the weekend.
    error(w(vec![n(61.0), n(1.0), t("abc"), e(NA)]), NA);
    error(w(vec![n(61.0), n(1.0), n(1.0), e(NA)]), NA);
    // Zero days: the start, even with a bad weekend or holidays; only the start is checked.
    exact(w(vec![n(61.0), n(0.0), n(0.0)]), 61.0);
    exact(w(vec![n(61.0), n(0.5), t("abc")]), 61.0);
    exact(w(vec![n(61.0), n(0.0), n(1.0), e(NA)]), 61.0);
    exact(w(vec![n(1.0), n(0.0), t("1111111")]), 1.0);
    exact(w(vec![n(2958465.0), n(0.0), t("abc")]), 2958465.0);
    error(w(vec![n(2958466.0), n(0.0), n(7.0)]), Num);
    error(w(vec![n(-1.0), n(0.0), n(7.0)]), Num);
}

/// dc-shqi1: in 1904 date mode, WORKDAY.INTL must check its target against the 1904 origin (serial
/// 1462 in 1900 coordinates) before reading holidays or weekend.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workday_intl_1904_system_checks_target_against_1904_origin() {
    let mut env = host();
    env.date_system = DateSystem::System1904;
    let w = |args: Vec<CalcValue>| c(&env, "WORKDAY.INTL", args);
    error(w(vec![n(1.0), n(-5.0), t("abc")]), Num);
    error(w(vec![n(1.0), n(-2.0), t("abc")]), Num);
    error(w(vec![n(1.0), n(-1.0), t("abc")]), Value);
}

/// Live Excel (16.0.20625, dc-j9k.130, dc-j9k.131): plain WORKDAY returns the truncated start
/// without reading holidays whenever `0 <= days < 1` (`days.floor() == 0.0`), while negative
/// fractional offsets and nonzero integer offsets still validate holidays.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workday_zero_day_bypasses_holidays_and_nonzero_checks_them() {
    let env = host();
    let w = |args: Vec<CalcValue>| c(&env, "WORKDAY", args);
    // dc-j9k.131 representative and ordered-131-WORKDAY controls.
    for start in [90.0, 90.75] {
        for days in [0.0, 0.25, 0.999_999_999_999, 0.999_999_999_999_999_9] {
            for hols in [
                arr(vec![vec![-10.0], vec![2.0]]),
                arr(vec![vec![-1e-12], vec![2.0]]),
                arr(vec![vec![2_958_466.0], vec![2.0]]),
            ] {
                exact(w(vec![n(start), n(days), hols]), 90.0);
            }
        }
    }
    // ordered-130-WORKDAY controls: scalar/array invalid numeric and typed-error holidays bypassed.
    for (start, expected) in [(60.75, 60.0), (45_000.75, 45_000.0)] {
        for days in [0.0, 0.25, 0.9999] {
            for hols in [
                n(-0.25),
                arr(vec![vec![-0.25]]),
                n(2_958_466.0),
                arr(vec![vec![2_958_466.0]]),
                e(Ref),
            ] {
                exact(w(vec![n(start), n(days), hols]), expected);
            }
        }
    }
    // Negative fractional offsets still visit holidays.
    error(w(vec![n(60.75), n(-0.25), n(-0.25)]), Num);
    error(w(vec![n(60.75), n(-0.25), e(Ref)]), Ref);
    error(w(vec![n(60.75), n(-0.25), t("bad")]), Value);
    // dc-j9k.130 representative: negative fractional holiday rejected as #NUM!.
    error(
        w(vec![
            n(f64::from_bits(0x412b918600000000)),
            n(f64::from_bits(0x4122cf8e00000000)),
            arr(vec![vec![f64::from_bits(0xbfc9ccc6525c0fc3)]]),
        ]),
        Num,
    );
}

/// Live Excel (16.0.20625, dc-j9k.109): EOMONTH checks start_date range (`0 <= start < 2958466`)
/// before evaluating `months`, so an out-of-range start_date returns `#NUM!` ahead of a logical,
/// nonnumeric text, or worksheet error in `months`; valid starts still propagate `months` errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn eomonth_checks_start_date_range_before_months() {
    let env = host();
    let eo = |args: Vec<CalcValue>| c(&env, "EOMONTH", args);
    for start in [
        -1e12,
        -3.0,
        -0.25,
        f64::from_bits(0x8010000000000001),
        2_958_466.0,
        2_958_831.0,
    ] {
        for months in [b(true), b(false), t("bad"), e(Ref), e(NA)] {
            error(eo(vec![n(start), months]), Num);
        }
    }
    for start in [0.0, 60.0, 45_000.0, 2_958_465.75] {
        error(eo(vec![n(start), b(true)]), Value);
        error(eo(vec![n(start), b(false)]), Value);
        error(eo(vec![n(start), t("bad")]), Value);
        error(eo(vec![n(start), e(Ref)]), Ref);
        error(eo(vec![n(start), e(NA)]), NA);
    }
}

/// Excel 20625 (dc-mlhgn), ISFORMULA((A5:A6,B1:B2)) and FORMULATEXT
/// return two rows from the first area.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn formula_information_spills_the_first_area_of_a_union() {
    use calc_func::value::{GridArea, ReferenceLike};

    let env = host();
    let sheet = Sheet::new();
    let mut facts = Host {
        sheet: sheet.id,
        formulas: vec![
            (sheet.key(5, 1), "=A1+1".to_owned()),
            (sheet.key(6, 1), r#"="x"&A2"#.to_owned()),
        ],
    };
    let areas = vec![
        GridArea::new(sheet.key(5, 1), sheet.key(6, 1)).unwrap(),
        GridArea::new(sheet.key(1, 2), sheet.key(2, 2)).unwrap(),
    ];
    let union = CalcValue::reference(ReferenceLike::from_areas(areas).unwrap());
    for name in ["ISFORMULA", "FORMULATEXT"] {
        let value = call_in(&env, None, Some(&mut facts), name, vec![union.clone()]).unwrap();
        let array = value.as_array().expect("two rows of formula information");
        assert_eq!((array.shape().rows, array.shape().cols), (2, 1));
        for (row, formula) in ["=A1+1", r#"="x"&A2"#].into_iter().enumerate() {
            let cell = array.get(row, 0).unwrap();
            if name == "ISFORMULA" {
                assert_eq!(cell.as_logical(), Some(true));
            } else {
                assert_eq!(cell.as_text().unwrap().to_string_lossy(), formula);
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn host_facts() {
    let e = host();
    let mut sheet = Sheet::new();
    sheet.column(1, 2, vec![t("x"), n(5.0)]);
    let mut facts = Host {
        sheet: sheet.id,
        formulas: vec![(sheet.key(2, 2), "=2+3".to_owned())],
    };
    let b1 = sheet.area(1, 2, 1, 2);
    let b2 = sheet.area(2, 2, 2, 2);
    let b3 = sheet.area(3, 2, 3, 2);
    assert_eq!(
        call_in(&e, None, Some(&mut facts), "ISFORMULA", vec![b2.clone()])
            .unwrap()
            .as_logical(),
        Some(true)
    );
    assert_eq!(
        call_in(&e, None, Some(&mut facts), "ISFORMULA", vec![b1.clone()])
            .unwrap()
            .as_logical(),
        Some(false)
    );
    refused(call("ISFORMULA", vec![b1.clone()]));
    text(
        call_in(&e, None, Some(&mut facts), "FORMULATEXT", vec![b2.clone()]),
        "=2+3",
    );
    error(
        call_in(&e, None, Some(&mut facts), "FORMULATEXT", vec![b1.clone()]),
        NA,
    );
    exact(call_in(&e, None, Some(&mut facts), "SHEET", vec![]), 1.0);
    // dc-6yw: ROW() and COLUMN() without a reference are the caller's (A1 here).
    exact(call_in(&e, None, Some(&mut facts), "ROW", vec![]), 1.0);
    exact(call_in(&e, None, Some(&mut facts), "COLUMN", vec![]), 1.0);
    refused(call("ROW", vec![]));
    exact(call_in(&e, None, Some(&mut facts), "SHEETS", vec![]), 3.0);
    exact(call("SHEETS", vec![b1.clone()]), 1.0);
    text(
        call_in(
            &e,
            None,
            Some(&mut facts),
            "CELL",
            vec![t("address"), b2.clone()],
        ),
        "$B$2",
    );
    exact(call("CELL", vec![t("row"), b2.clone()]), 2.0);
    exact(call("CELL", vec![t("col"), b2.clone()]), 2.0);
    // The names of the types in the region's language: "Zeile" in Germany, "ligne" in France, neither in the United
    // States. The letters that "Typ" gives there are Excel's own and are not known here.
    use calc_func::locale::LocaleId;
    for (id, name, row) in [(LocaleId::DeDe, "Zeile", true), (LocaleId::FrFr, "LIGNE", true), (LocaleId::EnUs, "Zeile", false)] {
        let mut region = host();
        region.profile = Some(calc_func::locale::format_profile(id));
        let value = call_in(&region, None, Some(&mut facts), "CELL", vec![t(name), b2.clone()]);
        if row { exact(value, 2.0) } else { error(value, calc_func::value::WorksheetErrorCode::Value) }
    }
    let mut region = host();
    region.profile = Some(calc_func::locale::format_profile(LocaleId::DeDe));
    refused(call_in(&region, None, Some(&mut facts), "CELL", vec![t("Typ"), b2.clone()]));
    text(
        call_on(&mut sheet, "CELL", vec![t("type"), b1.clone()]),
        "l",
    );
    text(
        call_on(&mut sheet, "CELL", vec![t("type"), b3.clone()]),
        "b",
    );
    exact(
        call_on(&mut sheet, "CELL", vec![t("contents"), b2.clone()]),
        5.0,
    );
    error(call("CELL", vec![t("bogus"), b2.clone()]), Value);
    refused(call("CELL", vec![t("width"), b2]));
    refused(call("INFO", vec![t("system")]));
    error(call("INFO", vec![t("bogus")]), Value);
    let col = sheet.area(1, 2, 3, 2);
    let (rows, cols, _) = {
        let value = call_on(&mut sheet, "TRANSPOSE", vec![col]).unwrap();
        let shape = value.as_array().unwrap().shape();
        (shape.rows, shape.cols, ())
    };
    assert_eq!((rows, cols), (1, 3));
}

/// Microsoft's DSUM page example: a tree database and criteria.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_functions() {
    let mut sheet = Sheet::new();
    // A1:E7 database, A9:F11 criteria.
    let rows: [[CalcValue; 5]; 7] = [
        [t("Tree"), t("Height"), t("Age"), t("Yield"), t("Profit")],
        [t("Apple"), n(18.0), n(20.0), n(14.0), n(105.0)],
        [t("Pear"), n(12.0), n(12.0), n(10.0), n(96.0)],
        [t("Cherry"), n(13.0), n(14.0), n(9.0), n(105.0)],
        [t("Apple"), n(14.0), n(15.0), n(10.0), n(75.0)],
        [t("Pear"), n(9.0), n(8.0), n(8.0), n(76.8)],
        [t("Apple"), n(8.0), n(9.0), n(6.0), n(45.0)],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (col, value) in row.iter().enumerate() {
            sheet
                .cells
                .insert((r as u32 + 1, col as u32 + 1), value.clone());
        }
    }
    let criteria: [[CalcValue; 2]; 3] = [
        [t("Tree"), t("Height")],
        [t("=Apple"), t(">10")],
        [t("Pear"), CalcValue::empty()],
    ];
    for (r, row) in criteria.iter().enumerate() {
        for (col, value) in row.iter().enumerate() {
            if !value.is_empty() {
                sheet
                    .cells
                    .insert((r as u32 + 9, col as u32 + 1), value.clone());
            }
        }
    }
    let db = sheet.area(1, 1, 7, 5);
    let crit = sheet.area(9, 1, 11, 2);
    let apple_only = sheet.area(9, 1, 10, 2);
    // Apple taller than 10 (two) or any Pear (two).
    exact(
        call_on(
            &mut sheet,
            "DCOUNT",
            vec![db.clone(), t("Age"), crit.clone()],
        ),
        4.0,
    );
    close(
        call_on(
            &mut sheet,
            "DSUM",
            vec![db.clone(), t("Profit"), crit.clone()],
        ),
        352.8,
        1e-15,
    );
    exact(
        call_on(
            &mut sheet,
            "DMAX",
            vec![db.clone(), t("Profit"), crit.clone()],
        ),
        105.0,
    );
    exact(
        call_on(
            &mut sheet,
            "DMIN",
            vec![db.clone(), t("Profit"), crit.clone()],
        ),
        75.0,
    );
    exact(
        call_on(
            &mut sheet,
            "DAVERAGE",
            vec![db.clone(), n(3.0), apple_only.clone()],
        ),
        17.5,
    );
    exact(
        call_on(
            &mut sheet,
            "DSUM",
            vec![db.clone(), t("Profit"), apple_only.clone()],
        ),
        180.0,
    );
    exact(
        call_on(
            &mut sheet,
            "DPRODUCT",
            vec![db.clone(), t("Yield"), apple_only.clone()],
        ),
        140.0,
    );
    error(
        call_on(
            &mut sheet,
            "DGET",
            vec![db.clone(), t("Yield"), apple_only.clone()],
        ),
        Num,
    );
    exact(
        call_on(
            &mut sheet,
            "DCOUNTA",
            vec![db.clone(), t("Profit"), crit.clone()],
        ),
        4.0,
    );
    close(
        call_on(
            &mut sheet,
            "DSTDEV",
            vec![db.clone(), t("Yield"), crit.clone()],
        ),
        (19.0f64 / 3.0).sqrt(),
        1e-12,
    );
    error(
        call_on(&mut sheet, "DSUM", vec![db, t("Nope"), crit]),
        Value,
    );
}

/// Live Excel (16.0.20625, dc-j9k.271-.276): a criteria header that names no field makes the cell a
/// computed criterion (nonzero number or TRUE holds, zero, FALSE, text and error fail).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_computed_criteria_and_held_field() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("A"), n(5.0), n(7.0)]);
    sheet.column(1, 2, vec![t("B"), n(6.0), n(8.0)]);
    sheet.column(1, 7, vec![t("Q"), n(5.0)]);
    let db = sheet.area(1, 1, 3, 2);
    let crit = sheet.area(1, 7, 2, 7);
    for (value, count) in [
        (n(5.0), 2.0), (n(-5.0), 2.0), (n(1e300), 2.0), (b(true), 2.0),
        (n(0.0), 0.0), (b(false), 0.0), (t("Al"), 0.0), (t(">1"), 0.0), (t("=5"), 0.0), (e(NA), 0.0),
    ] {
        sheet.cells.insert((2, 7), value);
        exact(call_on(&mut sheet, "DCOUNT", vec![db.clone(), n(1.0), crit.clone()]), count);
    }
    sheet.cells.insert((2, 7), n(5.0));
    exact(call_on(&mut sheet, "DPRODUCT", vec![db.clone(), n(1.0), crit.clone()]), 35.0);
    error(call_on(&mut sheet, "DGET", vec![db.clone(), n(1.0), crit.clone()]), Num);
    // A numeric header that names no field, a computed criterion alike.
    sheet.cells.insert((1, 7), n(7.0));
    exact(call_on(&mut sheet, "DSUM", vec![db.clone(), n(1.0), crit.clone()]), 12.0);
    // An error cell in a matching record is the result.
    sheet.column(1, 4, vec![t("S"), n(5.0), e(NA)]);
    let db3 = sheet.area(1, 1, 3, 4);
    error(call_on(&mut sheet, "DPRODUCT", vec![db3, t("S"), crit.clone()]), NA);
    // The same error typed in the formula is the result (the formula evaluator maps a held one to #VALUE!).
    for (held, code) in [(e(NA), NA), (e(Name), Name), (e(Div0), Div0)] {
        sheet.cells.insert((1, 7), t("A"));
        error(call_on(&mut sheet, "DPRODUCT", vec![db.clone(), held, crit.clone()]), code);
    }
}

/// Excel 16.0.20625 (dc-j9k.528): an error in the database's label row is not propagated; it is a
/// label whose text is the error's spelling, so a field out of range is #VALUE! and "#NAME?" selects it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_error_label_is_a_label_not_a_propagated_error() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![e(Name), n(1.0), n(2.0), n(3.0)]);
    sheet.column(1, 2, vec![t("b"), n(10.0), n(20.0), n(30.0)]);
    sheet.column(1, 3, vec![t("b"), n(10.0)]);
    let db = sheet.area(1, 1, 4, 2);
    let crit = sheet.area(1, 3, 2, 3);
    error(call_on(&mut sheet, "DAVERAGE", vec![db.clone(), n(5.0), crit.clone()]), Value);
    error(call_on(&mut sheet, "DSUM", vec![db.clone(), n(3.0), crit.clone()]), Value);
    exact(call_on(&mut sheet, "DAVERAGE", vec![db.clone(), n(1.0), crit.clone()]), 1.0);
    exact(call_on(&mut sheet, "DAVERAGE", vec![db.clone(), n(2.0), crit.clone()]), 10.0);
    exact(call_on(&mut sheet, "DAVERAGE", vec![db.clone(), t("#NAME?"), crit.clone()]), 1.0);
    exact(call_on(&mut sheet, "DAVERAGE", vec![db.clone(), t("b"), crit.clone()]), 10.0);
    error(call_on(&mut sheet, "DAVERAGE", vec![db.clone(), t("#N/A"), crit.clone()]), Value);
    exact(call_on(&mut sheet, "DGET", vec![db.clone(), t("b"), crit.clone()]), 10.0);
    // dc-j9k.532: a fractional negative field truncates to 0 and is out of range.
    error(call_on(&mut sheet, "DSTDEV", vec![db, n(-0.99), crit]), Value);
}

/// dc-y7tqj (rw12 finding 16): a computed criterion cell (header naming no database field or blank)
/// holding a formula re-evaluates per record in Excel; refuse typed instead of collapsing to a
/// fixed truth over all records. Literal computed criteria and formula field criteria still run.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_computed_criteria_formula_is_refused() {
    use calc_func::{FunctionFault, value::NumericMode};
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("A"), n(5.0), n(7.0)]);
    sheet.column(1, 2, vec![t("B"), n(6.0), n(8.0)]);
    sheet.column(1, 7, vec![t("Check"), b(true)]);
    let db = sheet.area(1, 1, 3, 2);
    let crit = sheet.area(1, 7, 2, 7);
    let crit_cell = CellKey::new(sheet.id, 2, 7).unwrap();
    let call_with_host = |sheet: &mut Sheet, host: &mut Host, name: &str, args: Vec<CalcValue>| {
        let entry = calc_func::catalogue()
            .resolve_surface(calc_func::Notation::Call, name)
            .unwrap();
        let mode = NumericMode::Fast;
        let mut services = calc_func::EvalServices::with_cells(&mode, sheet).with_host(host);
        let mut scratch = calc_func::FunctionCallScratch::new();
        calc_func::invoke(entry, &mut Given(args), &mut services, &mut scratch)
    };
    let mut formula_host = Host {
        sheet: sheet.id,
        formulas: vec![(crit_cell, "=A2>6".into())],
    };
    // Computed criterion holding a formula must refuse rather than match every record.
    for header in [t("Check"), CalcValue::empty()] {
        sheet.cells.insert((1, 7), header);
        let res = call_with_host(&mut sheet, &mut formula_host, "DCOUNT", vec![db.clone(), n(1.0), crit.clone()]);
        assert!(
            matches!(res, Err(FunctionFault::NotImplemented { argument: Some(2), .. })),
            "expected NotImplemented refusal for formula computed criterion, got {res:?}"
        );
    }
    // Same formula cell under a matching field header is a normal field criterion (not computed).
    sheet.cells.insert((1, 7), t("A"));
    sheet.cells.insert((2, 7), t(">6"));
    let field_ok = call_with_host(&mut sheet, &mut formula_host, "DCOUNT", vec![db.clone(), n(1.0), crit.clone()]);
    exact(field_ok, 1.0);
    // Literal computed criterion (not a formula) still runs as live Excel measured (dc-j9k.271).
    let mut literal_host = Host { sheet: sheet.id, formulas: vec![] };
    sheet.cells.insert((1, 7), t("Check"));
    sheet.cells.insert((2, 7), b(true));
    let literal_ok = call_with_host(&mut sheet, &mut literal_host, "DCOUNT", vec![db, n(1.0), crit]);
    exact(literal_ok, 2.0);
}

/// Live Excel (16.0.20625, Touchstone 2026-11-26, dc-j9k.555 and .557): DCOUNT and DCOUNTA count the
/// matching records only when the field is left out; a field that is a blank cell, "" or 0 is #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dcount_field_left_out_counts_but_blank_field_is_value() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(-1.5), n(3.0), n(-7.0), n(9.0)]);
    sheet.column(1, 3, vec![n(-1.5), n(3.0)]);
    let db = sheet.area(1, 1, 4, 1);
    let crit = sheet.area(1, 3, 2, 3);
    for name in ["DCOUNT", "DCOUNTA"] {
        exact(call_on(&mut sheet, name, vec![db.clone(), missing(), crit.clone()]), 1.0);
        for field in [CalcValue::empty(), t(""), n(0.0)] {
            error(call_on(&mut sheet, name, vec![db.clone(), field, crit.clone()]), Value);
        }
        exact(call_on(&mut sheet, name, vec![db.clone(), n(1.0), crit.clone()]), 1.0);
    }
}

/// Live Excel (16.0.20625, Touchstone 2026-11-26): a numeric field is floored with the date
/// arguments' tolerance. Two columns, the second text: 0.9999999 and 1.9999995 read column 1 (count 1),
/// 1.9999999 and 2.9999996 column 2 (count 0), 0.9999996 is column 0 and 2.9999999 column 3 (#VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_field_number_uses_the_date_floor_tolerance() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("h"), n(1.0), n(2.0)]);
    sheet.column(1, 2, vec![t("k"), t("x"), t("y")]);
    sheet.column(1, 4, vec![t("h"), n(1.0)]);
    let db = sheet.area(1, 1, 3, 2);
    let crit = sheet.area(1, 4, 2, 4);
    for (field, count) in [(0.9999999, 1.0), (1.0, 1.0), (1.9999995, 1.0), (1.9999999, 0.0), (2.9999996, 0.0), (1.5, 1.0)] {
        exact(call_on(&mut sheet, "DCOUNT", vec![db.clone(), n(field), crit.clone()]), count);
    }
    for field in [0.9999996, 0.9999989, 0.5, 2.9999999, 3.0] {
        error(call_on(&mut sheet, "DCOUNT", vec![db.clone(), n(field), crit.clone()]), Value);
    }
}

/// Excel 20527: A-plus-digit database criteria are text, not time or currency.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_a_digit_criteria() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("Key"), t("a1"), t("a10"), t("a2"), t("b1"), t("A123"), n(1.0)]);
    sheet.column(1, 2, vec![t("Value"), n(1.0), n(2.0), n(3.0), n(4.0), n(5.0), n(6.0)]);
    sheet.column(9, 1, vec![t("Key"), t("a1")]);
    let db = sheet.area(1, 1, 7, 2);
    let criteria = sheet.area(9, 1, 10, 1);
    for (name, expected) in [("DCOUNT", 3.0), ("DSUM", 8.0)] {
        exact(call_on(&mut sheet, name, vec![db.clone(), t("Value"), criteria.clone()]), expected);
    }
    error(call_on(&mut sheet, "DGET", vec![db.clone(), t("Value"), criteria.clone()]), Num);
    sheet.cells.insert((10, 1), t("<>a2"));
    for (name, expected) in [("DCOUNT", 5.0), ("DSUM", 18.0)] {
        exact(call_on(&mut sheet, name, vec![db.clone(), t("Value"), criteria.clone()]), expected);
    }
    error(call_on(&mut sheet, "DGET", vec![db, t("Value"), criteria]), Num);
}

/// Live Excel 16.0.20625.20206 (deep fuzz seed 1212411, confirmed alone, dc-lglmn): a database
/// criteria cell longer than 255 characters is read, unlike the *IFS functions' criterion
/// argument; here DBL_MIN written out in 328 characters.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_criteria_cell_longer_than_255() {
    let dbl_min = format!("0.{}22250738585072014", "0".repeat(307));
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("Height"), n(14.0), n(10.0), n(0.0), n(16.0), n(12.0), n(14.0), n(3.0)]);
    sheet.column(9, 1, vec![t("Height"), t(&format!("<={dbl_min}"))]);
    let db = sheet.area(1, 1, 8, 1);
    let criteria = sheet.area(9, 1, 10, 1);
    exact(call_on(&mut sheet, "DCOUNT", vec![db, t("height"), criteria]), 1.0);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("Profit"), n(20.0), n(4.0), n(12.0), n(2.0)]);
    sheet.column(9, 1, vec![t("Profit"), t("> 5"), t(">=9"), t("<>")]);
    sheet.column(9, 2, vec![t("Profit"), t("=4396.35"), t("<13"), t(&format!("<>{dbl_min}"))]);
    let db = sheet.area(1, 1, 5, 1);
    let criteria = sheet.area(9, 1, 12, 2);
    exact(call_on(&mut sheet, "DSUM", vec![db, n(1.0), criteria]), 38.0);
    // fzb1-DCOUNT-00002: DBL_MIN in 326 characters with no operator, over a text field.
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("Profit"), n(7214.18), n(-511.69), n(166.12), n(6707.99), n(945.97), n(-103.68), n(7792.28), n(2625.78)]);
    sheet.column(1, 2, vec![t("Age"), t("Pear"), t("Apple"), t("B"), t("Cherry"), t("apple"), t("Apple"), t("Apple pie"), t("Apple")]);
    sheet.column(11, 1, vec![t("Profit"), t(">=702.8"), CalcValue::logical(false)]);
    sheet.column(11, 2, vec![t("Age"), t(&dbl_min)]);
    let db = sheet.area(1, 1, 9, 2);
    let criteria = sheet.area(11, 1, 13, 2);
    exact(call_on(&mut sheet, "DCOUNT", vec![db, t("Age"), criteria]), 0.0);
    // fzb1-DCOUNT-00003: 1e-307 in 311 characters after <=.
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("Name"), n(2.0)]);
    sheet.column(1, 2, vec![t("Profit"), t("Pear*")]);
    sheet.column(1, 3, vec![t("Age"), n(5741.78)]);
    sheet.column(1, 4, vec![t("Tree"), CalcValue::logical(true)]);
    sheet.column(4, 1, vec![t("Name"), t("<=19")]);
    sheet.column(4, 2, vec![t("Age"), t(&format!("<=0.{}1", "0".repeat(306)))]);
    let db = sheet.area(1, 1, 2, 4);
    let criteria = sheet.area(4, 1, 5, 2);
    exact(call_on(&mut sheet, "DCOUNT", vec![db, n(1.5), criteria]), 0.0);
}

/// Excel 16.0.20625 (dc-7odft): DMAX and DMIN tell neighbouring numbers apart, in either order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_extremes_compare_every_bit() {
    for (low, high) in [
        (0x433f_ffff_ffff_ffff, 0x4340_0000_0000_0000),
        (0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0001),
        (0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0005),
        (0xbff0_0000_0000_0001, 0xbff0_0000_0000_0000),
        (0x8010_0000_0000_0000, 0),
    ] {
        let (low, high) = (f64::from_bits(low), f64::from_bits(high));
        for (first, second) in [(low, high), (high, low)] {
            let mut sheet = Sheet::new();
            sheet.column(1, 1, vec![t("V"), n(first), n(second)]);
            sheet.column(4, 1, vec![t("V")]);
            let (data, all) = (sheet.area(1, 1, 3, 1), sheet.area(4, 1, 5, 1));
            exact(call_on(&mut sheet, "DMAX", vec![data.clone(), n(1.0), all.clone()]), high);
            exact(call_on(&mut sheet, "DMIN", vec![data, n(1.0), all]), low);
        }
    }
}

/// A field of several cells is #VALUE! at any size, a whole-column range too large to read included.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_database_field_of_several_cells_is_no_field() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("V"), n(1.0), n(2.0)]);
    let data = sheet.area(1, 1, 3, 1);
    for (rows, columns) in [(1, 2), (2, 1), (1_048_576, 17)] {
        let field = sheet.area(1, 1, rows, columns);
        let answer = call_on(&mut sheet, "DMAX", vec![data.clone(), field, data.clone()]);
        assert_eq!(answer, Ok(CalcValue::error(calc_func::value::WorksheetErrorCode::Value)), "{rows} by {columns}");
    }
}

/// Excel 20527 validates database and criteria reference heights before inspecting the field,
/// after the field's own error (Excel 16.0.20625, 2026-12-16: `=DGET(A1:C1,#N/A,A1:A2)` and
/// `=DGET(A1:C3,#N/A,A1:A1)` are #N/A).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_one_row_is_not_a_database() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("Key"), n(1.0)]);
    sheet.column(1, 2, vec![t("Value"), n(2.0)]);
    sheet.column(5, 1, vec![t("Key"), n(1.0)]);
    let one_cell = sheet.area(1, 1, 1, 1);
    let one_row = sheet.area(1, 1, 1, 2);
    let valid = sheet.area(1, 1, 2, 2);
    let criteria_header = sheet.area(5, 1, 5, 1);
    let criteria = sheet.area(5, 1, 6, 1);
    for name in [
        "DAVERAGE", "DCOUNT", "DCOUNTA", "DGET", "DMAX", "DMIN", "DPRODUCT", "DSTDEV",
        "DSTDEVP", "DSUM", "DVAR", "DVARP",
    ] {
        for db in [one_cell.clone(), one_row.clone()] {
            for (field, code) in [(n(1.0), Value), (t("Key"), Value), (e(NA), NA)] {
                error(
                    call_on(&mut sheet, name, vec![db.clone(), field, criteria.clone()]),
                    code,
                );
            }
        }
        for (field, code) in [(n(1.0), Value), (t("Key"), Value), (e(NA), NA)] {
            error(
                call_on(&mut sheet, name, vec![valid.clone(), field, criteria_header.clone()]),
                code,
            );
        }
    }
    exact(
        call_on(&mut sheet, "DSUM", vec![valid, t("Value"), criteria.clone()]),
        2.0,
    );
    // This area exceeds the dense-grid limit and has only its header held. Its original height,
    // rather than the number of held rows, determines whether it is a valid database.
    sheet.column(1, 3, vec![t("Key")]);
    let large = sheet.area(1, 3, 1_048_576, 7);
    exact(call_on(&mut sheet, "DSUM", vec![large, n(1.0), criteria]), 0.0);
}

/// A count with no field counts the blank records below the database's last held row down to the
/// sheet's last used row, which the host states, and refuses when it does not say (Excel 16.0.20625,
/// 2026-12-16: over K a, blank, b in A1:A4 with nothing below row 4, `=DCOUNT(A1:B5,,E1:E2)` is
/// 3, `=DCOUNT(A1:B3,,E1:E2)` 2, and `=DCOUNT(A:C,,F1:F2)` 1 where only one record meets K = #N/A).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_counts_blank_records_down_to_the_last_used_row() {
    struct Used(Host, Option<u32>);
    impl HostFacts for Used {
        fn pivot_data_cell(
            &mut self,
            name: &str,
            areas: &[calc_func::value::GridArea],
            items: &[(String, CalcValue)],
        ) -> calc_func::PivotLookup {
            self.0.pivot_data_cell(name, areas, items)
        }
        fn is_external_sheet(&mut self, sheet: SheetId) -> bool {
            self.0.is_external_sheet(sheet)
        }
        fn sheet_named(&mut self, name: &str) -> Option<SheetId> {
            self.0.sheet_named(name)
        }
        fn sheet_name(&mut self, sheet: SheetId) -> Option<String> {
            self.0.sheet_name(sheet)
        }
        fn workbook_facts(&mut self) -> Option<std::sync::Arc<dyn calc_func::WorkbookFacts>> {
            None
        }
        fn caller(&mut self) -> Option<CellKey> {
            self.0.caller()
        }
        fn is_formula(&mut self, cell: CellKey) -> Option<bool> {
            self.0.is_formula(cell)
        }
        fn formula_text(&mut self, cell: CellKey) -> Option<Option<String>> {
            self.0.formula_text(cell)
        }
        fn sheet_index(&mut self, sheet: SheetId) -> Option<u32> {
            self.0.sheet_index(sheet)
        }
        fn sheet_count(&mut self) -> Option<u32> {
            self.0.sheet_count()
        }
        fn last_used_row(&mut self, sheet: SheetId) -> Option<u32> {
            self.1.filter(|_| sheet == self.0.sheet)
        }
    }
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("K"), t("a")]);
    sheet.column(1, 2, vec![t("V"), n(10.0)]);
    sheet.column(4, 1, vec![t("b")]);
    sheet.column(4, 2, vec![n(20.0)]);
    sheet.column(1, 5, vec![t("K")]);
    sheet.column(1, 6, vec![t("K"), e(NA)]);
    let every = sheet.area(1, 5, 2, 5);
    let env = host();
    let mut count = |sheet: &mut Sheet, used: Option<u32>, rows: u32, criteria: &CalcValue| {
        let mut facts = Used(Host { sheet: sheet.id, formulas: Vec::new() }, used);
        let database = sheet.area(1, 1, rows, 2);
        call_in(&env, Some(sheet), Some(&mut facts), "DCOUNT", vec![database, CalcValue::missing(), criteria.clone()])
    };
    exact(count(&mut sheet, Some(4), 5, &every), 3.0);
    exact(count(&mut sheet, Some(4), 3, &every), 2.0);
    exact(count(&mut sheet, Some(4), 1_048_576, &every), 3.0);
    exact(count(&mut sheet, Some(9), 1_048_576, &every), 8.0);
    assert!(count(&mut sheet, None, 5, &every).is_err());
    // A blank record that fails the criteria needs no used row.
    let none = sheet.area(1, 6, 2, 6);
    exact(count(&mut sheet, None, 1_048_576, &none), 0.0);
}

/// The criteria must be a reference; any other value is #VALUE!. CalcFml has lifted the call over
/// an array before (Excel 16.0.20625, 2026-12-16: `=DGET(A1:C6,"V",{"K";"x"})` spills two
/// #VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn database_requires_criteria_reference() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("Key"), n(1.0)]);
    sheet.column(1, 2, vec![t("Value"), n(7.0)]);
    let database = sheet.area(1, 1, 2, 2);
    let criteria = arr_values(vec![vec![t("Key")], vec![n(1.0)]]);
    error(call_on(&mut sheet, "DSUM", vec![database.clone(), n(2.0), criteria]), Value);
    error(call_on(&mut sheet, "DSUM", vec![database, n(2.0), t("Key")]), Value);
}

/// Live Excel 16.0 b20625 (Touchstone ng6, dc-j9k.574 / dc-j9k.575): numeric database
/// field indices snap within 0x3e90020000000000 (2^-22 + 2^-33) below an integer up to
/// that integer across all database functions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_574_575_database_field_index_snaps_within_excel_eps() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("A"), n(10.0), n(20.0)]);
    sheet.column(1, 2, vec![t("B"), n(100.0), n(200.0)]);
    sheet.column(5, 1, vec![t("A")]);
    let db = sheet.area(1, 1, 3, 2);
    let crit = sheet.area(5, 1, 6, 1);

    // Below 1 - eps -> #VALUE!; at 1 - eps (and dc-j9k.574 rep 0x3fefffffffdfffff) -> col 1.
    error(call_on(&mut sheet, "DSUM", vec![db.clone(), n(f64::from_bits(0x3fefffff7fefffff)), crit.clone()]), Value);
    exact(call_on(&mut sheet, "DSUM", vec![db.clone(), n(f64::from_bits(0x3fefffff7ff00000)), crit.clone()]), 30.0);
    exact(call_on(&mut sheet, "DVAR", vec![db.clone(), n(f64::from_bits(0x3fefffffffdfffff)), crit.clone()]), 50.0);

    // Below 2 - eps -> col 1; at 2 - eps (and dc-j9k.575 rep 0x3fffffffffffffff) -> col 2.
    exact(call_on(&mut sheet, "DSUM", vec![db.clone(), n(f64::from_bits(0x3fffffffbff7ffff)), crit.clone()]), 30.0);
    exact(call_on(&mut sheet, "DSUM", vec![db.clone(), n(f64::from_bits(0x3fffffffbff80000)), crit.clone()]), 300.0);
    exact(call_on(&mut sheet, "DVAR", vec![db.clone(), n(f64::from_bits(0x3fffffffffffffff)), crit.clone()]), 5000.0);

    // At 3 - eps -> col 3 > 2 columns -> #VALUE!
    exact(call_on(&mut sheet, "DSUM", vec![db.clone(), n(f64::from_bits(0x4007ffffdffbffff)), crit.clone()]), 300.0);
    error(call_on(&mut sheet, "DSUM", vec![db, n(f64::from_bits(0x4007ffffdffc0000)), crit]), Value);

    // Exact 1-column DVAR representatives from dc-j9k.574 and dc-j9k.575.
    let mut sheet2 = Sheet::new();
    sheet2.column(
        1,
        1,
        vec![
            n(f64::from_bits(0x0031fa182c40c60d)),
            n(f64::from_bits(0x3e7ad7f29abcaf48)),
        ],
    );
    sheet2.column(
        5,
        1,
        vec![
            n(f64::from_bits(0xffefffffffffffff)),
            n(f64::from_bits(0x4024000000000000)),
            n(f64::from_bits(0x7e37e43c8800759c)),
            n(f64::from_bits(0x7e37e43c8800759c)),
        ],
    );
    let db1 = sheet2.area(1, 1, 2, 1);
    let crit1 = sheet2.area(5, 1, 8, 1);
    error(
        call_on(&mut sheet2, "DVAR", vec![db1.clone(), n(f64::from_bits(0x3fefffffffdfffff)), crit1.clone()]),
        Div0,
    );
    error(
        call_on(&mut sheet2, "DVAR", vec![db1, n(f64::from_bits(0x3fffffffffffffff)), crit1]),
        Value,
    );
}

/// Excel 16.0.20625 (ww21, dc-j9k.226): TEXTSPLIT's `ignore_empty` is a logical flag
/// (numeric 2, 0.5, -1 act TRUE; text "0.5" returns #VALUE!), while `match_mode` is a
/// truncated 0/1 numeric flag (numeric 0.5 and text "0.5" act case-sensitive; 2 and -1
/// return #VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_226_textsplit_ignore_empty_and_match_mode_flags() {
    let e = host();
    // ignore_empty numeric 2, 0.5, -1 -> TRUE (drops middle empty cell)
    for flag in [2.0, 0.5, -1.0] {
        let value = c(&e, "TEXTSPLIT", vec![t("a,,B"), t(","), missing(), n(flag)]).unwrap();
        let arr = value.as_array().expect("2-cell row");
        assert_eq!(arr.shape().cols, 2, "ignore_empty={flag}");
        assert_eq!(arr.get(0, 0).unwrap().as_text().unwrap().to_string_lossy(), "a");
        assert_eq!(arr.get(0, 1).unwrap().as_text().unwrap().to_string_lossy(), "B");
    }
    // ignore_empty = 0 -> FALSE (retains middle empty cell)
    let kept = c(&e, "TEXTSPLIT", vec![t("a,,B"), t(","), missing(), n(0.0)]).unwrap();
    assert_eq!(kept.as_array().unwrap().shape().cols, 3);
    // ignore_empty = "0.5" (numeric text) -> #VALUE!
    error(
        c(&e, "TEXTSPLIT", vec![t("a,,B"), t(","), missing(), t("0.5")]),
        Value,
    );
    // match_mode numeric 0.5 and text "0.5" -> 0 (case-sensitive: splits on "b", not "B")
    for mode in [n(0.5), t("0.5")] {
        let value = c(&e, "TEXTSPLIT", vec![t("a,b,B"), t("b"), missing(), b(false), mode]).unwrap();
        let arr = value.as_array().expect("2-cell row");
        assert_eq!(arr.shape().cols, 2);
        assert_eq!(arr.get(0, 0).unwrap().as_text().unwrap().to_string_lossy(), "a,");
        assert_eq!(arr.get(0, 1).unwrap().as_text().unwrap().to_string_lossy(), ",B");
    }
    // match_mode 2 and -1 -> #VALUE!
    for bad in [2.0, -1.0] {
        error(
            c(&e, "TEXTSPLIT", vec![t("a,,B"), t(","), missing(), b(false), n(bad)]),
            Value,
        );
    }
}

/// Excel 16.0.20625 (Touchstone, fzd1, dc-j9k.789, sweep record 00012848): a date serial outside 0 to
/// 2958465 is #NUM! before the return type is read, so an error or text return type does not show;
/// an error or text date still comes first, and a valid date reads the return type's error.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weeknum_out_of_range_date_precedes_the_return_type() {
    let env = host();
    for serial in [-1.0, -0.5, 2_958_466.0, 1e10, 1e300] {
        for kind in [e(Ref), e(NA), e(Div0), t("abc"), n(1.0), n(2.0)] {
            error(c(&env, "WEEKNUM", vec![n(serial), kind]), Num);
        }
    }
    for serial in [0.0, 1.0, 45000.0, 2_958_465.0] {
        error(c(&env, "WEEKNUM", vec![n(serial), e(Ref)]), Ref);
        error(c(&env, "WEEKNUM", vec![n(serial), e(NA)]), NA);
        error(c(&env, "WEEKNUM", vec![n(serial), t("abc")]), Value);
    }
    error(c(&env, "WEEKNUM", vec![t("abc"), e(Ref)]), Value);
    error(c(&env, "WEEKNUM", vec![e(NA), e(Ref)]), NA);
}

/// Excel 16.0.20625 (Touchstone, fzd2, dc-j9k.793: 54 date/return-type pairs): a logical return type
/// is #VALUE! for a date inside 0 to 2958465, and #NUM! for a date outside it (sweep row
/// fuzz-WEEKNUM-r00-000059, WEEKNUM(-2, TRUE)).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weeknum_logical_return_type() {
    let env = host();
    for serial in [-2.0, -1.0, -0.5, 2_958_466.0, 1e300] {
        for kind in [true, false] {
            error(c(&env, "WEEKNUM", vec![n(serial), b(kind)]), Num);
        }
    }
    for serial in [0.0, 1.0, 45000.0, 2_958_465.0] {
        for kind in [true, false] {
            error(c(&env, "WEEKNUM", vec![n(serial), b(kind)]), Value);
        }
    }
}
