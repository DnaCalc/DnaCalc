//! F2 (dc-ip6): the text and logical functions ported from OxFunc, and the folded-in rules, called
//! through `calc_func::invoke` as the formula evaluator calls them. Expected values are Excel's
//! (16.0.20430 on this machine, Windows locale en-ZA, ANSI code page 1252, read ad hoc through COM
//! where a row says "Excel:"), Microsoft's documented results, or OxFunc's tests (OxFunc
//! 6fca3518, functions/).

mod f1_support;

use calc_func::value::WorksheetErrorCode::{Blocked, Calc, Connect, Div0, NA, Name, Null, Num, Ref, Spill, Value};
use f1_support::*;

/// Excel 20527 rounds this numeric text value above its 15-digit midpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_text_rounds_above_midpoint_for_three_digit_magnitude() {
    let value = n(f64::from_bits(0xc089_0747_71ae_6a9e));
    text(call("REPLACEB", vec![t("x"), n(1.0), n(1.0), value.clone()]), "-800.90988479865");
    text(call("CONCAT", vec![value]), "-800.90988479865");
}

/// Excel 20527 rounds this two-digit magnitude above its decimal midpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_text_rounds_above_midpoint_for_two_digit_magnitude() {
    let value = n(f64::from_bits(0xc04b_b79b_aa07_6a80));
    text(call("ENCODEURL", vec![value.clone()]), "-55.434437993642");
    text(call("CONCAT", vec![value]), "-55.434437993642");
}

/// Excel 20527 rounds above the midpoint after the extended-precision scaling.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_text_rounds_above_scaled_midpoint_for_one_digit_magnitude() {
    let value = n(f64::from_bits(0xbff9_267f_c512_f642));
    text(call("ENCODEURL", vec![value.clone()]), "-1.57189919454631");
    text(call("CONCAT", vec![value]), "-1.57189919454631");
}

/// Excel 20527 distinguishes one from two extended-precision units above the midpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_text_rounds_after_two_scaled_midpoint_units() {
    text(
        call("TEXTJOIN", vec![t(""), b(true), n(f64::from_bits(0x3fe1_97a6_c3b0_0d57))]),
        "0.549762136652514",
    );
    text(call("CONCAT", vec![n(f64::from_bits(0x3fe0_bf10_37e6_835f))]), "0.523323163204718");
}

/// Excel 20527 applies the same tolerant start-position floor to all four surfaces.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_and_search_use_tolerant_start_positions() {
    for name in ["FIND", "FINDB", "SEARCH", "SEARCHB"] {
        exact(call(name, vec![t(""), t("abca"), n(1.0 - 1e-7)]), 1.0);
        error(call(name, vec![t(""), t("abca"), n(1.0 - 3e-7)]), Value);
        exact(call(name, vec![t(""), t("abca"), n(2.0 - 1e-7)]), 2.0);
        exact(call(name, vec![t("b"), t("abca"), n(3.0 - 3e-7)]), 2.0);
        error(call(name, vec![t("b"), t("abca"), n(3.0 - 1e-7)]), Value);
    }
    exact(call("FIND", vec![t(""), t("abca"), n(5.0)]), 5.0);
    error(call("SEARCH", vec![t(""), t("abca"), n(5.0)]), Value);
}

/// Excel 20527 applies the tolerant integer floor to CHAR, but not UNICHAR.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn char_uses_tolerant_floor_at_integer_boundaries() {
    text(call("CHAR", vec![n(f64::from_bits(1.0_f64.to_bits() - 1))]), "\u{1}");
    text(call("CHAR", vec![n(6.0 - 1e-7)]), "\u{6}");
    text(call("CHAR", vec![n(6.0 - 1e-6)]), "\u{5}");
    text(call("CHAR", vec![n(65.0 - 1e-7)]), "A");
    error(call("CHAR", vec![n(256.0 - 1e-7)]), Value);
    text(call("UNICHAR", vec![n(6.0 - 1e-7)]), "\u{5}");
    text(call("UNICHAR", vec![n(256.0 - 1e-7)]), "ÿ");
}

/// Plain decimal text reads its `.` as the decimal point only where the decimal separator is the
/// point: under de-DE (`,` decimal, `.` group) the locale reader decides it, as Excel's reader of
/// text in that locale does; under en-US the point is the decimal point. Unmeasured: built from
/// the profiles' separators (Windows NLS), not from Excel answers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn plain_decimal_text_reads_its_point_under_the_locale_decimal_separator() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let german = CalcEnvironment {
        profile: Some(format_profile(LocaleId::DeDe)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let american = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnUs)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    text(call_in(&german, None, None, "UNICHAR", vec![t("65,5")]), "A");
    text(call_in(&german, None, None, "UNICHAR", vec![t("66")]), "B");
    assert_eq!(number(call_in(&german, None, None, "VALUE", vec![t("1.234")])), 1234.0);
    assert_eq!(number(call_in(&german, None, None, "VALUE", vec![t("1,5")])), 1.5);
    text(call_in(&american, None, None, "UNICHAR", vec![t("65.5")]), "A");
    assert_eq!(number(call_in(&american, None, None, "VALUE", vec![t("1.5")])), 1.5);
}

/// Excel 20527 distinguishes empty delimiter text, range blanks, and array blanks.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textsplit_empty_delimiters_and_error_order() {
    use calc_func::value::CalcValue;
    for delimiter in [CalcValue::empty(), t("")] {
        error(call("TEXTSPLIT", vec![t("abc"), delimiter.clone()]), Value);
        error(call("TEXTSPLIT", vec![t("abc"), t(","), delimiter.clone()]), Value);
        error(call("TEXTSPLIT", vec![t("abc"), delimiter.clone(), e(NA)]), NA);
        error(call("TEXTSPLIT", vec![t("abc"), delimiter, t(";"), e(NA)]), NA);
    }
    error(call("TEXTSPLIT", vec![t("abc"), arr_values(vec![vec![t(""), t(",")]])]), Value);
    // A blank an array holds is an empty delimiter too (Excel 16.0.20625, text12.txt:
    // =TEXTSPLIT("a0b",VSTACK(",",Z1)) is #VALUE! with Z1 blank); IF and CHOOSE give 0 for one.
    error(call("TEXTSPLIT", vec![t("abc"), arr_values(vec![vec![CalcValue::empty(), t(",")]])]), Value);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![CalcValue::empty(), t(",")]);
    let delimiter = sheet.area(1, 1, 2, 1);
    error(call_on(&mut sheet, "TEXTSPLIT", vec![t("abc"), delimiter]), Value);
}

/// Padding builds the whole rows-by-width array, past 2^20 cells (Excel 16.0.20625, cfr2 flag-292
/// to flag-297: TEXTSPLIT(REPT(",",999)&REPT(";",1099),",",";") is 1100 by 1000, COUNTA 1100000,
/// TYPE 64, INDEX(..,1100,1000) #N/A).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textsplit_pads_an_array_of_more_than_a_million_cells() {
    let text = format!("{}{}", ",".repeat(999), ";".repeat(1099));
    let value = call("TEXTSPLIT", vec![t(&text), t(","), t(";")]).expect("a value");
    let array = value.as_array().expect("an array");
    assert_eq!((array.shape().rows, array.shape().cols), (1100, 1000));
    assert_eq!(array.get(0, 999).and_then(|cell| cell.as_text()).map(|text| text.len_utf16_code_units()), Some(0));
    assert_eq!(array.get(1099, 999).and_then(|cell| cell.as_error()), Some(NA));
}

/// dc-j9k.807 (sweep seed 18224200917213115856, Excel 16.0.20625): with several delimiters and none
/// found, an empty if_not_found cell reads as empty text, not 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textafter_several_delimiters_blank_if_not_found_is_empty_text() {
    use calc_func::value::CalcValue;
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("-"), t(",")]);
    let delimiters = sheet.area(1, 1, 2, 1);
    for name in ["TEXTAFTER", "TEXTBEFORE"] {
        text(
            call_on(
                &mut sheet,
                name,
                vec![t("123"), delimiters.clone(), n(-1.0), n(0.0), CalcValue::empty(), CalcValue::empty()],
            ),
            "",
        );
    }
}

/// dc-j9k.807 (Touchstone, Excel 16.0.20625, fz8; 36 probes: TEXTAFTER and TEXTBEFORE, one and two delimiters,
/// if_not_found a number, a negative decimal, a literal or cell boolean, blank, text, empty text): the
/// if_not_found value always comes back as text, so 7 reads "7", TRUE reads "TRUE" and -1.5 reads "-1.5",
/// with several delimiters as with one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textafter_if_not_found_is_text_with_several_delimiters() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("-"), t(",")]);
    let delimiters = sheet.area(1, 1, 2, 1);
    for name in ["TEXTAFTER", "TEXTBEFORE"] {
        for (value, expected) in [(n(7.0), "7"), (n(0.0), "0"), (n(-1.5), "-1.5"), (b(true), "TRUE"), (b(false), "FALSE")] {
            text(
                call_on(&mut sheet, name, vec![t("123"), delimiters.clone(), n(1.0), n(0.0), n(0.0), value]),
                expected,
            );
        }
    }
}

/// Excel 20527 (standing fuzz sweep, dc-j9k.548, .549; Touchstone probes 2026-11-26): TEXTSPLIT scans
/// the text left to right once; at a position the column delimiters are tried before the row
/// delimiters, so a delimiter in both sets splits columns, and a row delimiter inside a longer
/// column delimiter is never reached.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textsplit_column_delimiter_wins_over_row_delimiter() {
    let shape_and_cells = |args: Vec<calc_func::value::CalcValue>| {
        let value = call("TEXTSPLIT", args).unwrap();
        let array = value.as_array().expect("an array").clone();
        let shape = array.shape();
        let cells: Vec<String> = array.iter_row_major().map(|c| c.as_text().unwrap().to_string_lossy()).collect();
        (shape.rows, shape.cols, cells)
    };
    let owned = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(shape_and_cells(vec![t("a,b;c"), t(","), t(",")]), (1, 2, owned(&["a", "b;c"])));
    assert_eq!(shape_and_cells(vec![t("1abc2"), t("ab"), t("b")]), (1, 2, owned(&["1", "c2"])));
    assert_eq!(shape_and_cells(vec![t("1abc2"), t("b"), t("ab")]), (2, 1, owned(&["1", "c2"])));
    assert_eq!(shape_and_cells(vec![t("1abc2"), t("ab"), t("abc")]), (1, 2, owned(&["1", "c2"])));
    assert_eq!(shape_and_cells(vec![t("1abc2"), t("abc"), t("ab")]), (1, 2, owned(&["1", "2"])));
    assert_eq!(shape_and_cells(vec![t("1AB2"), t("ab"), t("AB")]), (2, 1, owned(&["1", "2"])));
}

/// Excel 20527 (standing fuzz sweep, dc-j9k.546, .547; Touchstone 2026-11-26): TEXTSPLIT match_mode
/// truncates toward zero and must then be 0 or 1 (2, 3, -1 and 1e100 are #VALUE!; 0.5, -0.99, 1.999
/// are fine); ignore_empty takes any finite number.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textsplit_match_mode_is_zero_or_one_after_truncation() {
    let with = |mode: f64| call("TEXTSPLIT", vec![t("a=1;b=2,3"), t(","), t(";"), n(0.0), n(mode)]);
    for bad in [2.0, 3.0, -1.0, 1e100] {
        error(with(bad), Value);
    }
    for good in [0.0, 0.5, -0.5, -0.99, 1.0, 1.999] {
        assert!(with(good).unwrap().as_array().is_some(), "{good}");
    }
    call("TEXTSPLIT", vec![t("a=1;b=2,3"), t(","), t(";"), n(1e100), n(0.0)]).unwrap();
}

/// Excel 20527 TEXTJOIN option controls and independent typed holdouts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textjoin_boolean_text_option() {
    let args = |option| vec![t("|"), option, t("a"), t(""), t("b")];
    text(call("TEXTJOIN", args(t("TrUe"))), "a|b");
    text(call("TEXTJOIN", args(t("FALSE"))), "a||b");
    error(call("TEXTJOIN", args(t("1"))), Value);
    error(call("TEXTJOIN", args(t(" TRUE "))), Value);
    error(call("TEXTJOIN", args(e(NA))), NA);
}

/// Excel 20527 instance-number controls and independent small-boundary holdouts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn substitute_instance_number_boundaries() {
    let args = |instance| vec![t("aaaa"), t("a"), t("X"), instance];
    text(call("SUBSTITUTE", args(n(1.0 - 1e-8))), "Xaaa");
    text(call("SUBSTITUTE", args(n(2.0 - 1e-8))), "aXaa");
    error(call("SUBSTITUTE", args(n(1.0 - 1e-6))), Value);
    error(call("SUBSTITUTE", args(n(2_147_483_647.0))), Value);
}

/// Excel 20527's numeric cutoff is 20 binary64 steps below the signed 32-bit upper limit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn substitute_upper_instance_boundary() {
    let args = |instance| vec![t("aaaa"), t("a"), t("X"), instance];
    let upper = 2_147_483_647.0_f64.to_bits();
    text(call("SUBSTITUTE", args(n(f64::from_bits(upper - 21)))), "aaaa");
    for offset in [20, 4, 2, 0] {
        error(call("SUBSTITUTE", args(n(f64::from_bits(upper - offset)))), Value);
    }
    text(call("SUBSTITUTE", args(t("2147483646.9999999"))), "aaaa");
    error(call("SUBSTITUTE", args(t("2147483647"))), Value);
}

/// Excel 20527 start-position controls around two integer boundaries.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn replace_start_uses_tolerant_floor() {
    for name in ["REPLACE", "REPLACEB"] {
        text(call(name, vec![t("abcdef"), n(f64::from_bits(1.0_f64.to_bits() - 1)), n(1.0), t("X")]), "Xbcdef");
        text(call(name, vec![t("abcdef"), n(2.0 - 1e-8), n(1.0), t("X")]), "aXcdef");
        error(call(name, vec![t("abcdef"), n(1.0 - 1e-6), n(1.0), t("X")]), Value);
        error(call(name, vec![t("abcdef"), n(1.0), n(-0.5), t("X")]), Value);
        text(call(name, vec![t("abcdef"), n(1.0), n(-1e-12), t("X")]), "Xabcdef");
        text(call(name, vec![t("abcdef"), n(1.0), n(32767.0), t("X")]), "X");
        error(call(name, vec![t("abcdef"), n(1.0), n(32768.0), t("X")]), Value);
        error(call(name, vec![t("abcdef"), n(0.0), e(NA), t("X")]), NA);
        error(call(name, vec![t("abcdef"), n(1.0), n(-0.5), e(Ref)]), Ref);
        error(call(name, vec![t("abcdef"), t("bad"), e(NA), t("X")]), Value);
        text(call(name, vec![t("abcdef"), n(32767.0), n(1.0), t("X")]), "abcdefX");
        error(call(name, vec![t("abcdef"), n(32768.0), n(1.0), t("X")]), Value);
        error(call(name, vec![t("abcdef"), n(32768.0), e(NA), t("X")]), NA);
    }
}

/// Excel propagates a formed worksheet error before converting character widths.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn width_conversion_propagates_errors_without_a_profile() {
    for name in ["ASC", "DBCS"] {
        for code in [Null, Div0, Value, Ref, Name, Num, NA] {
            error(call(name, vec![e(code)]), code);
        }
        text(call(name, vec![t("")]), "");
        text(call(name, vec![calc_func::value::CalcValue::empty()]), "");
        refused(call(name, vec![t("abc")]));
        // The 255-unit limit is measured under en-ZA only: a longer text is refused here too.
        refused(call(name, vec![t(&"a".repeat(256))]));
    }
}

/// Excel 20527: a decimal separator is sufficient when FIXED needs no grouping.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fixed_uses_recorded_decimal_without_guessing_grouping() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let target = catalogue().resolve_surface(Notation::Call, "FIXED").unwrap();
    for (value, places, no_commas, expected) in [
        (-0.08094972, 2.0, false, "-0.08"),
        (1234.567, 2.0, true, "1234.57"),
        (0.75, 1.0, false, "0.8"),
        (0.0, 2.0, false, "0.00"),
        (-913.2312911517463, 2.0, true, "-913.23"),
        (-775.0742253257873, 1.0, true, "-775.1"),
        (-497.9144014035945, 2.0, true, "-497.91"),
        (126.60956256671375, 5.0, true, "126.60956"),
        (532.5360989077642, 5.0, true, "532.53610"),
        (112.94462000278281, -1.0, true, "110"),
    ] {
        let mut services =
            EvalServices::new(&NumericMode::Fast).with_number_separators(".", "\u{a0}");
        text(
            invoke(
                target,
                &mut Given(vec![n(value), n(places), b(no_commas)]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
    let mut partial = EvalServices::new(&NumericMode::Fast).with_number_separators(".", "\u{a0}");
    refused(invoke(
        target,
        &mut Given(vec![n(1234.567), n(2.0), b(false)]),
        &mut partial,
        &mut FunctionCallScratch::new(),
    ));
    let mut unknown = EvalServices::new(&NumericMode::Fast);
    refused(invoke(
        target,
        &mut Given(vec![n(12.0), n(2.0), b(true)]),
        &mut unknown,
        &mut FunctionCallScratch::new(),
    ));
}

/// Excel 20527 uses the tolerant integer boundary on the magnitude of places.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fixed_and_dollar_use_tolerant_places_and_argument_order() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::CurrentExcelHost)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let edge = 1.0_f64 - (2.0_f64.powi(-22) + 2.0_f64.powi(-33));
    let below = f64::from_bits(edge.to_bits() - 1);
    for (places, fixed, dollar) in [
        (edge, "12345.7", "R12 345.7"),
        (below, "12346", "R12 346"),
        (-edge, "12350", "R12 350"),
        (-below, "12346", "R12 346"),
    ] {
        text(call_in(&env, None, None, "FIXED", vec![n(12345.6789), n(places), b(true)]), fixed);
        text(call_in(&env, None, None, "DOLLAR", vec![n(12345.6789), n(places)]), dollar);
    }
    error(call_in(&env, None, None, "FIXED", vec![n(12.0), n(128.0), e(Div0)]), Div0);
    error(call_in(&env, None, None, "FIXED", vec![n(12.0), n(127.9999999), b(true)]), Value);
    error(call_in(&env, None, None, "DOLLAR", vec![n(12.0), n(127.9999999)]), Value);
}

/// Excel 20527 rejects comparison-prefixed numbers as numeric arguments (under en-ZA).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn comparison_text_is_not_numeric_under_recorded_separators() {
    for name in ["T.INV", "GAMMA.INV", "F.INV", "BETA.INV", "VALUE"] {
        for input in [
            ">1", "<=0", "<1", ">=1", "<>1", "=1", "  >1  ",
            ">1e3", "<=-0.5", ">+1", " < 3.5 ", "==1", "<> 123",
        ] {
            let args = match name {
                "VALUE" => vec![t(input)],
                "T.INV" => vec![n(0.5), t(input)],
                _ => vec![n(0.5), n(2.0), t(input)],
            };
            error(host_call(name, args, "\u{a0}"), Value);
        }
    }
    refused(call("VALUE", vec![t(">1")]));
}

/// A point in number text is the decimal point only where the host's decimal separator is one.
/// Under de-DE ("," decimal, "." group) VALUE and a number argument read "1.234" by the host's
/// grammar, as 1234, and "1.5" not as 1.5; NUMBERVALUE writes a number with the host's decimal
/// before reading it, so NUMBERVALUE(1.5) is 1.5. Best effort: only en-ZA is measured.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_point_is_the_decimal_point_only_under_a_point_decimal() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let under = |id: LocaleId| CalcEnvironment {
        profile: Some(format_profile(id)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let (point, comma) = (under(LocaleId::EnUs), under(LocaleId::DeDe));
    for name in ["VALUE", "ABS"] {
        assert_eq!(number(call_in(&point, None, None, name, vec![t("1.5")])), 1.5, "{name}");
        assert_eq!(number(call_in(&point, None, None, name, vec![t("15")])), 15.0, "{name}");
        assert_eq!(number(call_in(&comma, None, None, name, vec![t("15")])), 15.0, "{name}");
        assert_eq!(number(call_in(&comma, None, None, name, vec![t("1,5")])), 1.5, "{name}");
        assert_eq!(number(call_in(&comma, None, None, name, vec![t("1.234")])), 1234.0, "{name}");
        let read = call_in(&comma, None, None, name, vec![t("1.5")]);
        assert_ne!(read.ok().and_then(|value| value.as_number()), Some(1.5), "{name}");
    }
    assert_eq!(number(call_in(&comma, None, None, "NUMBERVALUE", vec![n(1.5)])), 1.5);
    assert_eq!(number(call_in(&point, None, None, "NUMBERVALUE", vec![n(1.5)])), 1.5);
}

/// Excel 16.0.20625 under nine Windows regions (docs/research/locale-regions-2026-12-23): numbers as text, a code
/// in the region's letters, FIXED and DOLLAR.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_is_written_as_the_region_writes_it() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId::*, format_profile};
    for (id, name, value, code, expected) in [
        (DeDe, "TEXT", 46000.75, Some("T.M.JJJJ"), "9.12.2025"),
        (DeDe, "TEXT", 46000.75, Some("d mmmm yyyy"), "d 00 yyyy"),
        (DeDe, "TEXT", 46000.75, Some("m/d/yyyy"), "0/d/yyyy"),
        // The minute beside the hour, in a public workbook saved under de-CH.
        (DeCh, "TEXT", 0.378472222222222, Some("HH:MM"), "09:05"),
        (DeDe, "TEXT", 46000.75, Some("TT.MM.JJJJ hh:mm"), "09.12.2025 18:00"),
        (DeDe, "TEXT", 46000.75, Some("dd/mm/yyyy"), "#VALUE!"),
        (DeDe, "TEXT", 1234.5, Some("Standard"), "1234,5"),
        (DeDe, "TEXT", 1234.5, Some("General"), "#VALUE!"),
        (EnUs, "TEXT", 1234.5, Some("Standard"), "#VALUE!"),
        (FrFr, "TEXT", 46000.0, Some("jj/mm/aaaa"), "09/12/2025"),
        (FrFr, "TEXT", 46000.0, Some("mmm"), "déc"),
        (TrTr, "TEXT", 46000.75, Some("yyyy/mm/dd"), "2025/mm/00"),
        (TrTr, "TEXT", 46000.75, Some("h:mm AM/PM"), "h:mm ÖS"),
        (JaJp, "TEXT", 46000.75, Some("h:mm AM/PM"), "6:00 午後"),
        (DeCh, "TEXT", 46000.75, Some("[$-F800]dddd, mmmm dd, yyyy"), "Dienstag, 9. Dezember 2025"),
        // The letters of other languages, as Microsoft documents TEXT, and values that Excel saved in
        // public workbooks (`region_codes.rs`): "set/25" in Brazil, 2016 in Sweden, "sáb" in Mexico.
        (PtBr, "TEXT", 45901.0, Some("mmm/aa"), "set/25"),
        (PtBr, "TEXT", 44044.0, Some("AAAA"), "2020"),
        (PtPt, "TEXT", 46332.0, Some("dd/mm/aaaa"), "06/11/2026"),
        (EsMx, "TEXT", 46284.0, Some("dd/mm/aaaa"), "19/09/2026"),
        (EsMx, "TEXT", 46235.0, Some("DDD"), "sáb"),
        (ItIt, "TEXT", 0.0, Some("gg/mm/aaaa"), "00/01/1900"),
        (PlPl, "TEXT", 45831.0, Some("d.mm.rrrr"), "23.06.2025"),
        (CsCz, "TEXT", 41124.0, Some("m/d/rr hh:mm"), "8/3/12 00:00"),
        (SvSe, "TEXT", 42522.0, Some("ÅÅÅÅ-MM"), "2016-06"),
        (HrHr, "TEXT", 43466.0, Some("d.mmmm yyyy."), "1.siječanj 2019."),
        (NlNl, "TEXT", 46000.75, Some("dd-mm-jjjj uu:mm"), "09-12-2025 18:00"),
        (FiFi, "TEXT", 46000.75, Some("p.k.vvvv t:mm"), "9.12.2025 18.00"),
        (HuHu, "TEXT", 46000.75, Some("éééé.hh.nn óó:pp"), "2025.12.09 18:00"),
        (RuRu, "TEXT", 46000.75, Some("ДД.ММ.ГГГГ чч:мм"), "09.12.2025 18:00"),
        (DaDk, "TEXT", 9.807, Some("0,00"), "9,81"),
        (DaDk, "FIXED", 50.0, None, "50,00"),
        (EnIn, "TEXT", 12345678.9, Some("#,##0"), "1,23,45,679"),
        (EnIn, "FIXED", 1234567.891, None, "12,34,567.89"),
        (DeCh, "DOLLAR", -1234.567, None, "CHF -1’234.57"),
        (EnUs, "DOLLAR", -1234.567, None, "($1,234.57)"),
        (TrTr, "DOLLAR", -1234.567, None, "-₺1.234,57"),
        (FrFr, "LEFT", 1.5, None, "1"),
        (FrFr, "CONCAT", 1.5, None, "1,5"),
        (DeDe, "IMSQRT", 2.25, None, "1,5"),
    ] {
        let env = CalcEnvironment { profile: Some(format_profile(id)), ..CalcEnvironment::dates(DateSystem::System1900) };
        let mut arguments = vec![n(value)];
        arguments.extend(code.map(t));
        let result = call_in(&env, None, None, name, arguments);
        if expected == "#VALUE!" {
            error(result, Value);
        } else {
            text(result, expected);
        }
    }
}

/// Excel 16.0.20527 numeric-format controls, without a supplied locale.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_digit_only_format_needs_no_locale() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    let env = CalcEnvironment::dates(DateSystem::System1900);
    for (value, code, expected) in [
        (-12.34, 0.0, "-12"),
        (0.5, 0.0, "1"),
        (-12.34, 1.0, "-1"),
        (12.34, 10.0, "112"),
        (-1.0, 45000.0, "-45001"),
        (0.0, 365.0, "365"),
        (-0.1, 365.0, "365"),
        (-0.5, 365.0, "-365"),
        (-12.34, -10.0, "--112"),
        (-0.1, -365.0, "-365"),
        (-0.5, -365.0, "--365"),
    ] {
        text(
            call_in(&env, None, None, "TEXT", vec![n(value), n(code)]),
            expected,
        );
    }
    text(
        call_in(&env, None, None, "TEXT", vec![n(12.34), t("0000")]),
        "0012",
    );
    assert!(call_in(&env, None, None, "TEXT", vec![n(12.34), t("0.00")]).is_err());
    let with_locale = CalcEnvironment {
        profile: Some(calc_func::locale::format_profile(
            calc_func::locale::LocaleId::EnZa,
        )),
        ..env
    };
    text(
        call_in(&with_locale, None, None, "TEXT", vec![n(-0.1), t("365")]),
        "365",
    );
    text(
        call_in(
            &with_locale,
            None,
            None,
            "TEXT",
            vec![n(-0.1), t("\"abc\"")],
        ),
        "-abc",
    );
}

/// Excel 16.0.20625.20142, dc-j9k.820, with "." as decimal and "," as grouping.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_literal_digit_formats_use_the_active_group_token() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    let env = CalcEnvironment::dates(DateSystem::System1900);
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mode = NumericMode::Fast;
    for (number, code, separator, expected) in [
        (f64::from_bits(0x4045_4161_84b0_1859), "12,2", ",", "122"),
        (-42.5, "12,,2", ",", "-122"),
        (-0.001, "12,2", ",", "122"),
        (42.5, "2-,,2", ",", "2-,2"),
        (42.5, ",,12,,2,,", ",", ",122"),
        (42.5, "12,2", "\u{00a0}", "12,2"),
        (1234.5, "12,0", ",", "121,235"),
        (1234.5, "0,12", ",", "1,23512"),
        (1234.5, "1,000", ",", "11,235"),
        (1234.5, "12,2.0", ",", "1221,234.5"),
        (1234.5, "0,2#,#,2", ",", "1,22352"),
        (42.5, "012,2", ",", "43122"),
        (1234.5, "0,2,", ",", "12"),
        (1234.5, r#"0,"2""#, ",", "12"),
        (1234.5, "0,.0", ",", "1.2"),
        (1234.5, "12.0,2", ",", "121234.52"),
        (1234.5, "0, 0", ",", "123 5"),
        (1234.5, "0x,2", ",", "1235x,2"),
        (42.5, r#"2,"3""#, ",", "23"),
        (42.5, "a12,2+", ",", "a122+"),
        (42.5, "?,???", ",", "   43"),
        (42.5, "0,##0", ",", "0,43"),
        (1234.5, "0,0 ?/2", ",", "1,234 1/2"),
        (-499.99, "2,", ",", "2"),
        (-500.0, "2,", ",", "-2"),
        (-499_999.99, "2,,", ",", "2"),
        (-500_000.0, "2,,", ",", "-2"),
        (-499.5, "2,,%", ",", "2%"),
        (-500.0, "2,%", ",", "-2%"),
        (-42.5, r#"2,"2""#, ",", "22"),
        (42.51, ".0", ",", "42.5"),
        (0.0, ".00", ",", ".00"),
        (42.51, ".2", ",", "43.2"),
        (-42.5, "-.0", ",", "--42.5"),
        (-42.5, ".", ",", "-43."),
        (0.1, "0.", ",", "0."),
    ] {
        // Excel answered on its en-ZA host. A literal letter reads the host's currency symbol (TEXT(5,"0r")
        // is 5R there, sweep280 numbers/TEXT-currency.txt), so rows with one need the host's settings,
        // not only its separators; without settings they are refused (text_letters_need_the_currency).
        let host = CalcEnvironment {
            profile: calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", separator),
            ..env.clone()
        };
        let mut services = EvalServices::new(&mode)
            .with_environment(&host)
            .with_number_separators(".", separator);
        text(
            invoke(target, &mut Given(vec![n(number), t(code)]), &mut services, &mut FunctionCallScratch::new()),
            expected,
        );
    }
    let mut services = EvalServices::new(&mode)
        .with_environment(&env)
        .with_number_separators(".", ",");
    for code in ["1e2", "1e-7", "1E2", "1e+2", "0e0"] {
        error(
            invoke(target, &mut Given(vec![n(0.5), t(code)]), &mut services, &mut FunctionCallScratch::new()),
            Value,
        );
    }
}

/// Excel 16.0.20625.20174 through Touchstone (jk1, dc-j9k.824): the code "General" (in any letter
/// case) is the General format, not a date code, so a negative number renders as it does under
/// General and needs no locale beyond its decimal separator. The fuzz sweep's 64 negative rows
/// were #VALUE! and the positive ones refused. Excel answers alike for "General", "general" and
/// "GENERAL" with comma or no-break-space grouping.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_general_code_needs_only_the_decimal_separator() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    let env = CalcEnvironment::dates(DateSystem::System1900);
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let rows: &[(u64, &str)] = &[
        (0xbff0_0000_0000_0000, "-1"),
        (0xbff0_28f5_c28f_5c29, "-1.01"),
        (0xbfef_f7ce_d916_872b, "-0.999"),
        (0xbee4_f8b5_88e3_68f1, "-0.00001"),
        (0xbf20_2c9d_edbc_309d, "-0.0001234"),
        (0xc132_d687_e418_9375, "-1234567.891"),
        (0xc23c_be99_1a14_0000, "-1.23457E+11"),
        (0xc415_af1d_78b5_8c40, "-1E+20"),
        (0xbbc7_9ca1_0c92_4223, "-1E-20"),
        (0xffef_ffff_ffff_ffff, "-1.7977E+308"),
        (0x8010_0000_0000_0000, "-2.2251E-308"),
        (0xbfe0_0000_0000_0000, "-0.5"),
        (0xbfd5_5555_5555_5555, "-0.333333333"),
        (0xbfe5_5555_5555_5555, "-0.666666667"),
        (0xc206_fee0_e1a8_0000, "-12345678901"),
        (0xc1d2_6580_b4a0_0000, "-1234567891"),
        (0xc237_4876_e7ff_8000, "-1E+11"),
        (0xbfd3_3333_3333_3334, "-0.3"),
        (0x3ff0_0000_0000_0000, "1"),
        (0x0000_0000_0000_0000, "0"),
        (0x3fd5_5555_5555_5555, "0.333333333"),
        (0x4415_af1d_78b5_8c40, "1E+20"),
        (0x3bc7_9ca1_0c92_4223, "1E-20"),
        (0x423c_be99_1a14_0000, "1.23457E+11"),
        (0x3ee9_e0fc_af93_80fc, "0.00001234"),
        (0x4132_d687_e418_9375, "1234567.891"),
        (0x4237_4876_e7ff_8000, "1E+11"),
        (0x7fef_ffff_ffff_ffff, "1.7977E+308"),
        (0xbc3e_ea80_c1ef_1ab6, "-1.67596E-18"),
        (0x433a_2615_a866_4c42, "7.36022E+15"),
        (0x447b_32d2_b1c1_ec39, "8.02759E+21"),
        (0x3c81_7341_687c_87b8, "3.02713E-17"),
        (0xbe8d_4781_82ba_6dcb, "-2.18148E-07"),
        (0x3d92_f41a_7359_5eeb, "4.30953E-12"),
        (0xc008_5384_9b84_6f14, "-3.040780272"),
        (0x42a8_dd03_c54b_d580, "1.36688E+13"),
    ];
    for group in [",", "\u{a0}"] {
        let mut services = EvalServices::new(&NumericMode::Fast)
            .with_environment(&env)
            .with_number_separators(".", group);
        for code in ["General", "general", "GENERAL"] {
            for &(bits, expected) in rows {
                text(
                    invoke(
                        target,
                        &mut Given(vec![n(f64::from_bits(bits)), t(code)]),
                        &mut services,
                        &mut FunctionCallScratch::new(),
                    ),
                    expected,
                );
            }
        }
    }
}

/// Excel 16.0.20625.20142 scientific layouts with the recorded decimal and group separators.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_scientific_uses_the_grouped_mantissa_width() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    // Excel answered on its en-ZA host. A literal letter reads the host's currency symbol (TEXT(5,"0r")
    // is 5R there, sweep280 numbers/TEXT-currency.txt), so rows with one need the host's settings,
    // not only its separators; without settings they are refused (text_letters_need_the_currency).
    let env = CalcEnvironment {
        profile: calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mut services = EvalServices::new(&NumericMode::Fast)
        .with_environment(&env)
        .with_number_separators(".", ",");
    for (number, code, expected) in [
        (0.0, "0,0E+00", "0,000E+00"),
        (0.001, "0,0E+00", "10E-04"),
        (9999.5, "0,0E+00", "01E+04"),
        (1234567.89, "0,0000E+00", "00,012E+05"),
        (1234.5, "0,2E+00", "1,2352E+00"),
        (0.1, "0,0.0,E+00%", "1,000.0E-04%"),
        (0.1, "0,.0E+00", "1.0E-01"),
        (1234.5, "0,0.2E+00", "1,235.2E+00"),
        (0.1, r#"0,0.#"x"0E+00"#, "1,000.x0E-04"),
        (12.05, r#"0,0.#"x"0E+00"#, "12.0x5E+00"),
        (0.1, r#"0,0E+0"z"0"#, "1,000E-0z4"),
        (0.1, "0,0E+,00", "1,000E,-04"),
        (0.1, "0,0E+20", "1,000E-24"),
        (0.1, "2,2E+2", "22E-2"),
        (0.1, "00E+00", "10E-02"),
        (-0.1, "1E-7", "-1E7"),
    ] {
        text(
            invoke(target, &mut Given(vec![n(number), t(code)]), &mut services, &mut FunctionCallScratch::new()),
            expected,
        );
    }
    for code in ["0,0E+00,2", "0,0E+", "0,0e+00"] {
        error(
            invoke(target, &mut Given(vec![n(0.5), t(code)]), &mut services, &mut FunctionCallScratch::new()),
            Value,
        );
    }
}

/// Excel 16.0.20625.20142 fraction punctuation with dot decimal and comma grouping.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_fractions_keep_their_literal_punctuation() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    // Excel answered on its en-ZA host. A literal letter reads the host's currency symbol (TEXT(5,"0r")
    // is 5R there, sweep280 numbers/TEXT-currency.txt), so rows with one need the host's settings,
    // not only its separators; without settings they are refused (text_letters_need_the_currency).
    let env = CalcEnvironment {
        profile: calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mut services = EvalServices::new(&NumericMode::Fast)
        .with_environment(&env)
        .with_number_separators(".", ",");
    for (number, code, expected) in [
        (0.5, "0 ?/,2", "0 1/,2"),
        (0.0, "0 ?/,2", "0     "),
        (0.5, r#"0 ?/,"x"2"#, "0 1/,x2"),
        (0.5, "0 ?, /2", "0 1 /2"),
        (1234.5, "2,0 ?/2", "21,234 1/2"),
        (1234.5, "0,2,0 ?/2", "1,2324 1/2"),
        (0.0, "0,2 ?/2", "0     "),
        (0.5, "?,2 ?/2", "   1/2"),
        (1234.5, "2,2 0/2", "22 2,469/2"),
        (-0.49, "1/,2", "-1/,2"),
        (-0.001, "1/,2", "1/,2"),
        (0.5, "#1/2", "11/2"),
        (1.5, "?/?", "3/2"),
        (-0.1, r#""1E-7""#, "-1E-7"),
        (f64::from_bits(0x0b6d_5384_4ee4_7dd1), "0 ?/2,", "1    "),
        (1.25, "0 ?/2", "1 1/2"),
        (2.675, "# ?/100", "2 68/100"),
    ] {
        text(
            invoke(target, &mut Given(vec![n(number), t(code)]), &mut services, &mut FunctionCallScratch::new()),
            expected,
        );
    }
    for (number, code) in [
        (0.5, "2,1/2"), (0.5, "2,1/x"), (1e9, "1/,2"),
        (42.5, "0,0B"), (42.5, "b,0"), (0.5, r#"?/?","#),
    ] {
        error(
            invoke(target, &mut Given(vec![n(number), t(code)]), &mut services, &mut FunctionCallScratch::new()),
            Value,
        );
    }
}

/// Excel 16.0.20625.20142 moves a different number of decimal places for each
/// comma after a fraction denominator, then applies the ordinary fraction limits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_fraction_trailing_commas_scale_the_fraction() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    // Excel answered on its en-ZA host. A literal letter reads the host's currency symbol (TEXT(5,"0r")
    // is 5R there, sweep280 numbers/TEXT-currency.txt), so rows with one need the host's settings,
    // not only its separators; without settings they are refused (text_letters_need_the_currency).
    let env = CalcEnvironment {
        profile: calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mut services = EvalServices::new(&NumericMode::Fast)
        .with_environment(&env)
        .with_number_separators(".", ",");
    let mut render = |number, code: &str| {
        invoke(target, &mut Given(vec![n(number), t(code)]), &mut services, &mut FunctionCallScratch::new())
    };
    for (number, code, expected) in [
        (0.0, "0 ?/2,", "0    "),
        (-1e-300, "0 ?/2,", "-0    "),
        (1e-250, "0 ?/2,", "1000    "),
        (1e-250, "0 ?/2,,", "1    "),
        (1e-250, "0 ?/2,,,", "0    "),
        (2.5e-254, "0 ?/,2,", "0 1/,2"),
        (1.5e-253, "?/?,", "3/2"),
        (1.5e-253, "0 ?/2,%", "150    %"),
        (1.0, "0 ?/2,%%", "10    %%"),
        (-1.8e55, "0 ?/2,", "-0    "),
        (1e55, "?/2,", "0/2"),
        (f64::from_bits(0x0c04_9eb9_0778_a878), "?/?,,", "8/9"),
        (f64::from_bits(0x0df6_e93f_5d74_afcd), "?/?,,", "2147483647/1"),
        (f64::from_bits(0x0cb3_93ce_e542_9cd5), "0 ?/2,,,", "1 1/2"),
        (f64::from_bits(0x0cb3_93ce_e542_9cd6), "0 ?/2,,,", "2    "),
        (f64::from_bits(0x0b80_56c2_6677_fcf4), "0 ?/7,", "2 5/7"),
        (f64::from_bits(0x0b80_56c2_6677_fcf5), "0 ?/7,", "2 6/7"),
    ] {
        text(render(number, code), expected);
    }
    let long_value = format!("1{}    ", "0".repeat(250));
    text(render(0.001, "0 ?/2,"), &long_value);
    error(render(0.01, "0 ?/2,"), Value);
    error(render(1e-250, "?/2,3"), Value);
    error(render(0.01, "# #/2,"), Value);
    error(render(0.001, "# #/20,"), Value);
    text(render(0.001, r#"# #/2,"xyz""#), &format!("1{}xyz", "0".repeat(250)));
    text(render(1.0, &format!("0 ?/2{}", ",".repeat(85))), "10    ");
    text(render(1e-250, &format!("0 ?/2{}", ",".repeat(86))), "10000    ");
}

/// Excel 16.0.20625.20142 readbacks at adjacent fixed-fraction midpoints.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_fixed_fraction_rounds_at_the_improper_or_whole_field() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    let env = calc_func::locale::CalcEnvironment::dates(calc_func::locale::DateSystem::System1900);
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mut services = EvalServices::new(&NumericMode::Fast)
        .with_environment(&env)
        .with_number_separators(".", ",");
    for (number, code, expected) in [
        (0x3fdf_ffff_ffff_fffd, "?/1", "0/1"),
        (0x3fdf_ffff_ffff_fffe, "?/1", "1/1"),
        (0x3fe7_ffff_ffff_fffd, "?/2", "1/2"),
        (0x3fe7_ffff_ffff_fffe, "?/2", "2/2"),
        (0x3ff3_ffff_ffff_fffe, "?/2", "2/2"),
        (0x3ff3_ffff_ffff_ffff, "?/2", "3/2"),
        (0x4003_ffff_ffff_fffe, "0 ?/1", "3    "),
        (0x4003_ffff_ffff_fffe, "0 0/1", "3 0/1"),
        (0x0b7d_5384_4ee4_7dce, "0 ?/1,", "3    "),
        (0x0b7d_e9aa_cb59_b389, "0 ?/10,", "2 5/10"),
    ] {
        text(
            invoke(
                target,
                &mut Given(vec![n(f64::from_bits(number)), t(code)]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
}

/// Excel 16.0.20625.20142 reads numeric denominator fields through a signed 16-bit value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_numeric_fraction_denominator_limits() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnUs)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let render = |number, code| call_in(&env, None, None, "TEXT", vec![n(number), t(code)]);
    for (number, code, expected) in [
        (0.5, "?/32768", "16384/32768"),
        (0.1, "?/32769", "1/32   "),
        (0.1, "?/65535", "0/6    "),
        (0.1, "?/65536", "1/65   "),
        (1.5, "0 ?/65537", "2        "),
        (0.1, "?/66000", "46/660  "),
        (0.5, "?/98304", "16384/98304"),
        (0.5, "0 ?/00002", "0 1/0    "),
        (1e-8, "?/????????????????????", "0/1                   "),
        (f64::from_bits(0x4070_1000_0020_1fff), "?/???????", "257/1      "),
        (f64::from_bits(0x4070_1000_0020_2000), "?/???????", "2147483777/8355968"),
        (f64::from_bits(0x40e0_0000_0020_0000), "?/???????", "32768/1      "),
        (f64::from_bits(0x40e0_0000_0020_0001), "?/???????", "2147483649/65536  "),
        (f64::from_bits(0x0d3d_7f46_03d6_749f), "?/52664,,,", "675/5    "),
    ] {
        text(render(number, code), expected);
    }
    error(render(0.5, "?/100000"), Value);
    error(render(0.5, "?/000002"), Value);
}

/// Excel 16.0.20625.20142 uses separate rules for calculation and display across denominator fields.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_split_fraction_denominator_fields() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnUs)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (0.5, "0 ?/2x4", "0 2/2x4"),
        (0.5, "0 ?/12x5", "0 3/1 x5"),
        (0.0, "0 ?/12x05", "0       5"),
        (0.0625, "0 ?/#x?", "0      "),
        (0.0625, "0 ?/??x?", "0 1/16x "),
        (0.5, "0 ?/??x?", "0 1/2 x0"),
        (0.5, "0 ?/?x?z?", "0 1/2x z0"),
        (0.0625, "0 ?/2x?", "0 1/2x6"),
        (0.5, "0 ?/?x2", "0 1/2x2"),
        (0.0625, "0 ?/%2", "6 1/%2"),
        (0.5, "0 ?/2,x4", "0 2/2x4"),
        (0.5, "0 0/65536", "0 1/6"),
        (0.0625, "0 0/2x?", "0 1/26x "),
        (0.0, "0 #/2x?", "0  "),
        (0.5, "0 ?/###xx#", "0 1/2xx0"),
        (0.5, "0 ?/?x?z#", "0 1/2x z0"),
        (0.5, "0 ?/?x0z?", "0 1/2x0z0"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
}

/// Excel 16.0.20527 readings with a blank format, plain numeric text and
/// decimal separators supplied without a full locale profile.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_without_locale_uses_only_known_format_facts() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    use calc_func::value::{CalcValue, NumericMode};
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let env = CalcEnvironment::dates(DateSystem::System1900);
    for (value, format, expected) in [(-0.1, "", "-"), (0.5, "", "")] {
        text(
            call_in(&env, None, None, "TEXT", vec![n(value), t(format)]),
            expected,
        );
    }
    text(
        call_in(&env, None, None, "TEXT", vec![n(-12.0), CalcValue::empty()]),
        "-",
    );
    let with_locale = CalcEnvironment {
        profile: Some(calc_func::locale::format_profile(
            calc_func::locale::LocaleId::EnZa,
        )),
        ..env
    };
    text(
        call_in(&with_locale, None, None, "TEXT", vec![n(-0.1), t("")]),
        "-",
    );
    // Plain numeric text reads as a number once the decimal separator is known to be the point.
    let mut point = EvalServices::new(&NumericMode::Fast)
        .with_environment(&env)
        .with_number_separators(".", " ");
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    text(
        invoke(target, &mut Given(vec![t("-0.76574825"), n(-1.0)]), &mut point, &mut FunctionCallScratch::new()),
        "--1",
    );
    refused(call_in(&env, None, None, "TEXT", vec![t("-0.76574825"), n(-1.0)]));
    text(call_in(&env, None, None, "TEXT", vec![t(""), n(0.5)]), "");
    for (value, code) in [
        ("hello", 1e100),
        ("TRUE", 0.0),
        ("March", -1.0),
        ("abc def", 0.5),
    ] {
        text(
            call_in(&env, None, None, "TEXT", vec![t(value), n(code)]),
            value,
        );
    }
    assert!(call_in(&env, None, None, "TEXT", vec![t("1,234"), n(0.0)]).is_err());
    assert!(call_in(&env, None, None, "TEXT", vec![t("2026-01-02"), n(0.0)]).is_err());
    // Excel 20527: an unrecognised comma in numeric-only text is not a number
    // when the recorded decimal and group separators are dot and NBSP.
    for value in ["1,234", "12,345", "123,456"] {
        text(host_call("TEXT", vec![t(value), n(0.0)], "\u{00a0}"), value);
    }
    let mut comma_group = EvalServices::new(&NumericMode::Fast)
        .with_environment(&env)
        .with_number_separators(".", ",");
    let text_target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    refused(invoke(
        text_target,
        &mut Given(vec![t("1,234"), n(0.0)]),
        &mut comma_group,
        &mut FunctionCallScratch::new(),
    ));
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mode = NumericMode::Fast;
    for (value, code, expected) in [
        (-12.34, 0.5, "-12.5"),
        (0.5, -0.5, "-1.5"),
        (12.34, 10.25, "112.25"),
    ] {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(".", ",");
        text(
            invoke(
                target,
                &mut Given(vec![n(value), n(code)]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
    let mut services = EvalServices::new(&mode)
        .with_environment(&env)
        .with_number_separators(".", ",");
    text(
        invoke(
            target,
            &mut Given(vec![n(0.1), t("0.0")]),
            &mut services,
            &mut FunctionCallScratch::new(),
        ),
        "0.1",
    );
    for (value, code, expected) in [
        (0.48343425755440994, "1.0", "1.5"),
        (4186.0, "1.0", "14186.0"),
        (0.08839343501527819, "12.34", "12.34"),
        (0.5977337408497776, "12.34", "121.34"),
        (-0.7591400564284259, "-2.0", "--2.8"),
    ] {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(".", "\u{00A0}");
        text(
            invoke(
                target,
                &mut Given(vec![n(value), t(code)]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
    for (value, code, expected) in [
        (-12.34, "1,234", "-1,234"),
        (-0.1, "1,234", "1,234"),
        (12.34, "10,2", "112,2"),
    ] {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(".", "\u{00A0}");
        text(
            invoke(
                target,
                &mut Given(vec![n(value), t(code)]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
    // With "," as the decimal separator a code reads as it does with ".", the two separators
    // trading roles (no Excel with comma decimals answers here: sweep280 numbers/DONE.md).
    let mut swap = |decimal: &str, group: &str, code: &str| {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(decimal, group);
        invoke(target, &mut Given(vec![n(12.34), t(code)]), &mut services, &mut FunctionCallScratch::new())
    };
    let dot = swap(".", ",", "1.234").expect("an answer with the decimal point");
    let comma = swap(",", ".", "1,234").expect("an answer with the decimal comma");
    assert_eq!(
        comma.as_text().map(|text| text.to_string_lossy()),
        dot.as_text().map(|text| text.to_string_lossy().replace('.', ","))
    );
}

/// Excel 16.0.20527: literal mantissas, exponent literals, carry boundaries,
/// signs and a numeric format converted to scientific text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_scientific_literal_mantissa() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    let env = CalcEnvironment::dates(DateSystem::System1900);
    for (value, code, expected) in [
        (0.0, "1E+00", "1E+00"),
        (4.9, "1E+00", "1E+01"),
        (4.99999999999999, "1E+00", "1E+01"),
        (4.999999999999999, "1E+00", "1E+02"),
        (5.0, "1E+00", "1E+02"),
        (49.0, "1E+00", "1E+01"),
        (99.0, "1E+00", "1E+03"),
        (0.005, "1E+00", "1E-01"),
        (0.005, "1E-201", "1E-211"),
        (-5.0, "-1E+100", "--1E+102"),
        (5.0, "12E+3400", "12E+3402"),
        (5e50, "1E+00", "1E+52"),
    ] {
        text(
            call_in(&env, None, None, "TEXT", vec![n(value), t(code)]),
            expected,
        );
    }
    text(
        call_in(&env, None, None, "TEXT", vec![n(0.5), n(1e-100)]),
        "1E101",
    );
    text(
        call_in(&env, None, None, "TEXT", vec![n(12.34), n(1e100)]),
        "1E+101",
    );

    // Excel 20527 bank2-more-TEXT-0305 and bank2-scalar-TEXT-1029:
    // numeric codes become scientific format text before rendering.
    use calc_func::value::{CalcValue, NumericMode};
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mode = NumericMode::Fast;
    for (value, code, expected) in [
        (0.5, f64::from_bits(0x398daa22f02e1330), "1.82822185543783E31"),
        (
            f64::from_bits(0x3fd5712f01a17496),
            f64::from_bits(0x4ea5c4cf23f3d7f0),
            "7.51213186318725E+71",
        ),
    ] {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(".", "\u{00A0}");
        text(
            invoke(
                target,
                &mut Given(vec![n(value), n(code)]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
    // Recorded placeholder cases cover signs, a negative exponent and a blank value.
    for (value, code, expected) in [
        (t("-1"), 0x3225c9a77f0d2600, "-4.14075577552457E67"),
        (
            n(f64::from_bits(0x36ed27a8c689e724)),
            0x2f56d2cd1df017a8,
            "1.24304623427929E-843",
        ),
        (CalcValue::empty(), 0xd049f2a9f32eef1c, "-6.00912443166741E+78"),
    ] {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(".", "\u{00A0}");
        text(
            invoke(
                target,
                &mut Given(vec![value, n(f64::from_bits(code))]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
    assert!(call_in(
        &env,
        None,
        None,
        "TEXT",
        vec![n(0.5), n(f64::from_bits(0x398daa22f02e1330))],
    )
    .is_err());
}

/// Excel 20527 bank2 TEXT rows: literal letters and negative date codes can
/// be decided with recorded separators, while positive date rendering needs locale.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_partial_locale_literal_and_negative_date() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let env = CalcEnvironment::dates(DateSystem::System1900);
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mode = NumericMode::Fast;
    for (bits, expected) in [
        (0x3f8b33dcdb340840, "i"),
        (0xaff28fbe97f89608, "-i"),
    ] {
        // Excel answered on its en-ZA host. A literal letter reads the host's currency symbol (TEXT(5,"0r")
        // is 5R there, sweep280 numbers/TEXT-currency.txt), so rows with one need the host's settings,
        // not only its separators; without settings they are refused (text_letters_need_the_currency).
        let host = CalcEnvironment {
            profile: calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", "\u{00A0}"),
            ..env.clone()
        };
        let mut services = EvalServices::new(&mode)
            .with_environment(&host)
            .with_number_separators(".", "\u{00A0}");
        text(
            invoke(
                target,
                &mut Given(vec![n(f64::from_bits(bits)), t("i")]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            expected,
        );
    }
    for (bits, code) in [
        (0xc033000000000001, "abc def"),
        (0xc054c00000000001, "hello"),
    ] {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(".", "\u{00A0}");
        error(
            invoke(
                target,
                &mut Given(vec![n(f64::from_bits(bits)), t(code)]),
                &mut services,
                &mut FunctionCallScratch::new(),
            ),
            Value,
        );
    }
    // Excel 20527: uppercase E without scientific syntax and lowercase
    // scientific-looking codes are invalid, including under several locale tags.
    for code in ["E", "TRUE", "1E2", "1e2", "1e+100", "-1e+100"] {
        let mut services = EvalServices::new(&mode)
            .with_environment(&env)
            .with_number_separators(".", "\u{00A0}");
        error(invoke(target, &mut Given(vec![n(0.5), t(code)]), &mut services, &mut FunctionCallScratch::new()), Value);
    }
    let mut services = EvalServices::new(&mode)
        .with_environment(&env)
        .with_number_separators(".", "\u{00A0}");
    text(
        invoke(target, &mut Given(vec![n(0.5), t("1E+0")]), &mut services, &mut FunctionCallScratch::new()),
        "1E+1",
    );
    let mut services = EvalServices::new(&mode)
        .with_environment(&env)
        .with_number_separators(".", "\u{00A0}");
    refused(invoke(
        target,
        &mut Given(vec![n(1.0), t("hello")]),
        &mut services,
        &mut FunctionCallScratch::new(),
    ));
}

/// Excel 16.0.20430, recorded typed Value2 observations, not legacy expected values:
/// OxFunc-Evidence/runs/w111-broad-typed-20260929-002/outcomes/excel.jsonl.gz, cases
/// w111typed-00266-textafter-arg1-empty-text, -00274-textbefore-arg1-empty-text and
/// -00282-textsplit-arg1-empty-text. Raw source SHA-256:
/// bd0276ca12ea325000d5ef4ec3536071a53b4efa8a0c9f0518b866634db6d671.
/// These scalar inputs have no compatibility-version ambiguity.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn empty_text_delimiter_errors_match_the_recorded_excel_values() {
    error(call("TEXTBEFORE", vec![t(""), t("-")]), NA);
    error(call("TEXTAFTER", vec![t(""), t("-")]), NA);
    error(call("TEXTSPLIT", vec![t(""), t(",")]), Value);
}

/// Excel 16.0.20527, en-ZA: the catalogue's recorded iteration-mark prefix comparison. The
/// enclosing operator reaches the same kernel as a formula; the corpus also exercises the
/// workbook through calc-host, calc-engine and calc-fml.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn iteration_prefix_and_measured_han_repeat_order() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    use calc_verdict::{CaptureRecord, Observation};

    let capture = CaptureRecord::decode(include_bytes!(
        "captures/catalogue/sections/dczsn2_collation.capture.json"
    ))
    .expect("the committed Excel capture");
    let observed = capture
        .observations
        .iter()
        .find(|o| {
            o.cell.sheet() == "dczsn2_collation" && o.cell.row() == 61 && o.cell.column() == 4
        })
        .expect("D61 was read from Excel");
    let Observation::ExcelRaw(value) = &observed.observation else {
        panic!("this test needs an Excel Value2 observation");
    };
    let expected = value.as_logical().expect("Excel returned a logical");
    assert!(expected);
    let target = catalogue().resolve_surface(Notation::Infix, ">").unwrap();
    let mode = NumericMode::Fast;
    let result = invoke(
        target,
        &mut Given(vec![t("時々"), t("時")]),
        &mut EvalServices::new(&mode),
        &mut FunctionCallScratch::new(),
    )
    .expect("the strict primary prefix decides this comparison");
    assert_eq!(result.as_logical(), Some(expected));
    // Fn1 D2 now measures the Han repeat order separately from the earlier prefix reading.
    // Fn3 records the exact bare-prefix comparison too. Fn7 later measures the
    // punctuation primary that decides different prefixes with completed primaries.
    let order = |a: &str, b: &str| {
        calc_func::text_order(
            &a.encode_utf16().collect::<Vec<_>>(),
            &b.encode_utf16().collect::<Vec<_>>(),
        )
    };
    assert_eq!(order("時々", "時時"), Some(std::cmp::Ordering::Less));
    let fn3 = CaptureRecord::decode(include_bytes!("captures/fn3_questions/oracle.capture.json"))
        .expect("the retained fn3 Excel capture");
    let relation = fn3
        .formulas
        .iter()
        .find(|f| f.formula.as_deref() == Some("=\"カ-\"<\"カ-ゝ\""))
        .expect("the same prefix has a measured reverse relation");
    let observed = fn3
        .observations
        .iter()
        .find(|o| o.cell == relation.cell)
        .unwrap();
    let Observation::ExcelRaw(value) = &observed.observation else {
        panic!("a raw reading");
    };
    assert_eq!(value.as_logical(), Some(true));
    assert_eq!(order("カ-ゝ", "カ-"), Some(std::cmp::Ordering::Greater));
    assert_eq!(
        order("カ-ゝ", "カゝ"),
        Some(std::cmp::Ordering::Less),
        "fn7 measures the punctuation primary before the repeated kana"
    );
}

/// dc-zsn.2: the unassigned units of the Hangul jamo blocks (U+A97D-U+A97F, U+D7C7-U+D7CA,
/// U+D7FC-U+D7FF) are ignorable, as Excel 16.0.20527 compares them (3132 measured relations,
/// tests/fixtures/fn5_hangul_gaps). Seven rows put an ignorable unit before archaic jamo, which
/// the collation does not model (collation.rs); Excel gives them the relation it gives with U+00AD
/// in each such unit's place, and so must calc-func (one of them, an iteration mark after a
/// hyphen, stays refused either way).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unassigned_hangul_block_units_are_ignorable() {
    use std::cmp::Ordering;
    let units = |s: &str| -> Vec<u16> {
        s.split(' ')
            .filter(|x| !x.is_empty())
            .map(|x| u16::from_str_radix(x, 16).unwrap())
            .collect()
    };
    let relation = |r: &str| match r {
        "<" => Ordering::Less,
        "=" => Ordering::Equal,
        ">" => Ordering::Greater,
        other => panic!("relation {other}"),
    };
    let gap = |c: u16| matches!(c, 0xA97D..=0xA97F | 0xD7C7..=0xD7CA | 0xD7FC..=0xD7FF);
    let soft =
        |t: &[u16]| -> Vec<u16> { t.iter().map(|&c| if gap(c) { 0x00AD } else { c }).collect() };
    let (mut exact, mut through_soft_hyphen) = (0, 0);
    for line in include_str!("fixtures/fn5_hangul_gaps/excel-relations.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let (a, b) = (units(cols[0]), units(cols[1]));
        let excel = relation(cols[2]);
        let ours = calc_func::text_order(&a, &b);
        if let Some(with_soft_hyphen) = cols.get(3) {
            assert_eq!(relation(with_soft_hyphen), excel, "{line}");
            assert_eq!(ours, calc_func::text_order(&soft(&a), &soft(&b)), "{line}");
            through_soft_hyphen += 1;
        } else {
            assert_eq!(ours, Some(excel), "{line}");
            exact += 1;
        }
    }
    assert_eq!((exact, through_soft_hyphen), (3125, 7));
}

/// Excel 16.0.20527 under en-ZA, Touchstone environment 218a399794f8. The
/// ASCII pass can leave U+30A0 at the start of the weighted text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn double_hyphen_without_a_preceding_weight() {
    use calc_func::value::NumericMode;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    use std::cmp::Ordering;
    use std::cmp::Ordering::{Equal, Greater, Less};
    let cases = [
        ("゠", "ー", Equal),
        ("゠", "々", Equal),
        ("゠", "ゝ", Equal),
        ("゠", "〻", Equal),
        ("゠", "ヽ", Equal),
        ("゠", "ヾ", Equal),
        ("゠", "ゞ", Equal),
        ("゠", "ｰ", Equal),
        ("゠", "a", Greater),
        ("゠", "é", Greater),
        ("゠", "α", Greater),
        ("゠", "か", Greater),
        ("゠", "中", Greater),
        ("゠", "가", Greater),
        ("゠", "😀", Greater),
        ("゠", "💥", Greater),
        ("゠", "Ａ", Greater),
        ("゠", "-", Greater),
        ("゠", "／", Greater),
        ("゠", "\u{00ad}", Greater),
        ("゠", "\u{0301}", Greater),
        ("゠", "\u{e000}", Greater),
        ("a゠", "aー", Equal),
        ("A゠", "a々", Equal),
        ("ab゠", "abゝ", Equal),
        ("a゠", "aa", Greater),
        ("x゠", "xb", Greater),
        ("゠a", "ーa", Equal),
        ("゠é", "々é", Equal),
        ("゠か", "ゝか", Equal),
        ("゠あ", "゠い", Less),
        ("゠a", "゠b", Less),
        ("゠", "ーa", Less),
        ("a゠b", "aーb", Equal),
        ("a゠b", "aーa", Greater),
        ("゠\u{00ad}", "ー", Equal),
        ("゠\u{0301}", "ー", Greater),
        ("゠-", "ー", Greater),
        ("゠゠", "ーー", Equal),
        ("゠゠", "ー゠", Equal),
        ("゠ー", "ーー", Equal),
        ("゠々", "ーー", Equal),
        ("゠か々", "ーか々", Equal),
        ("゠a\u{0301}", "ーá", Equal),
        ("ー", "゠", Equal),
        ("é", "゠", Less),
        ("-", "゠", Less),
        ("a々", "A゠", Equal),
        ("ーa", "゠a", Equal),
        ("゠い", "゠あ", Greater),
    ];
    for (operator, holds) in [
        ("=", Ordering::is_eq as fn(Ordering) -> bool),
        ("<", Ordering::is_lt),
    ] {
        let target = catalogue().resolve_surface(Notation::Infix, operator).unwrap();
        for (left, right, expected) in cases {
            let result = invoke(
                target,
                &mut Given(vec![t(left), t(right)]),
                &mut EvalServices::new(&NumericMode::Fast),
                &mut FunctionCallScratch::new(),
            );
            assert_eq!(
                result.unwrap(),
                b(holds(expected)),
                "{left:?} {operator} {right:?}"
            );
        }
    }
}

/// dc-zsn.4: month and weekday names under an explicit locale tag are Excel's for that tag's LCID
/// (de-AT writes Jänner, es-ES ene., zh-TW 一月), 6528 dates read from Excel 16.0.20527
/// (tests/fixtures/fn5_tagged_names, held-out formats included).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tagged_date_names_follow_the_tag_lcid() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let mut dates = 0;
    for line in include_str!("fixtures/fn5_tagged_names/excel-text.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let (format, serials, answers) = (cols[0], cols[1].split(','), cols[2].split('|'));
        for (serial, expected) in serials.zip(answers) {
            let serial: f64 = serial.parse().unwrap();
            text(call_in(&env, None, None, "TEXT", vec![n(serial), t(format)]), expected);
            dates += 1;
        }
    }
    assert_eq!(dates, 2542 + 3444);
}

/// dc-zsn.4: under every LCID tag (primary languages 0x01 to 0xFF with sublanguages 0 to 16 and 0x3E, the
/// sublanguages 17 to 22, 0x1E and 0x1F of the languages 0x3E names, and the pseudo-locales) and the BCP 47 tags
/// Excel names, the month and weekday names and the AM/PM
/// designators are Excel's; an LCID Excel does not name writes the host's, as LCID 0 does
/// (tests/fixtures/fn5_tagged_names/excel-lcids.tsv; sublanguages 0, 17 to 22, 0x1E, 0x1F, 0x3E and the names
/// without a country merged from sweep280 text/r9).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tagged_names_for_every_lcid_are_excels() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    // 1 January 2023 is serial 44927, a Sunday.
    // A tab in a name is written \t (Catalan's January under F803 is its whole genitive list).
    let check = |tag: &str, lists: &[&str]| {
        for (serial, expected) in [0.25, 0.75].iter().zip(lists[4].split('|')) {
            let format = format!("[$-{tag}]AM/PM");
            text(call_in(&env, None, None, "TEXT", vec![n(*serial), t(&format)]), &expected.replace("\\t", "\t"));
        }
        for (field, (code, names)) in ["mmmm", "mmm", "dddd", "ddd"].iter().zip(lists).enumerate() {
            for (i, expected) in names.split('|').map(|name| name.replace("\\t", "\t")).enumerate() {
                let serial = if field < 2 {
                    [44927, 44958, 44986, 45017, 45047, 45078, 45108, 45139, 45170, 45200, 45231, 45261][i]
                } else {
                    44927 + i as i32
                };
                let format = format!("[$-{tag}]{code}");
                text(
                    call_in(&env, None, None, "TEXT", vec![n(f64::from(serial)), t(&format)]),
                    &expected,
                );
            }
        }
    };
    let (mut fallback, mut named) = (Vec::new(), 0);
    let mut host: Vec<&str> = Vec::new();
    for line in include_str!("fixtures/fn5_tagged_names/excel-lcids.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols[0] == "fallback" {
            fallback = cols[1].split(',').collect();
            continue;
        }
        if cols[0] == "0" {
            host = cols[1..].to_vec();
        }
        check(cols[0], &cols[1..]);
        named += 1;
    }
    for tag in &fallback {
        check(tag, &host);
    }
    // LCID 0, the LCIDs Excel names, the names that write an LCID's lists and those with their own
    // (sweep280 text/r13 pm1 added 0x0800 and the sublanguages 0x17 to 0x1D Excel names, and 0x0400,
    // 0x0C00, 0x1000 and 0x1400 to the fallback).
    assert_eq!((named, fallback.len()), (1 + 567 + 338 + 6, 5113));
}

/// dc-gev3i: a locale number's sublanguage changes the first UTF-16 unit of a long month name Excel reads from
/// Windows (0x3D plus 0x20, 0x3E less 0x20, 0x3F Windows' list as it is), the calendar byte is read without bit
/// 7, and the Korean, Thai and Japanese era calendars write their names and eras by the tag's names (Excel
/// 16.0.20625, en-ZA host, 2026-12-20, sweep280 text/r16; kept as functions-text15-*).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sublanguages_calendar_bytes_and_calendar_names_are_excels() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let cases: [(f64, &str, &str); 22] = [
        (45358.0, "[$-1F807]mmmm", "-ärz"),
        (45358.0, "[$-1F807]mmmmm mmmm", "- -ärz"),
        (45358.0, "[$-1F815]mmmm", "Marca"),
        (45358.0, "[$-1FC15]mmmm", "marca"),
        (45358.0, "[$-1F407]mmmm", "märz"),
        (45358.0, "[$-1F811]mmmm", "\u{13}月"),
        (45358.0, "[$-1F801]mmmm", "مارس"),
        (45358.0, "[$-1F465]mmmm", "މާރޗް"),
        (45358.0, "[$-1F865]mmmm", "ݩާރޗް"),
        (45358.0, "[$-1F87B]mmmm", "March"),
        (45358.0, "[$-9F502]mmmm", "\u{8d}ars"),
        (45358.0, "[$-9F801]mmmm", "Mars"),
        (45358.0, "[$-F422]mmmm", "ёерезень"),
        (45358.0, "[$-FC19]mmmm", "марта"),
        (45358.0, "[$-F807]mmmm", "März"),
        (32999.0, "[$-86F807]mmmm yyyy", "Shawwal 1410"),
        (32999.0, "[$-98F422]mmmm", "Ѣравень"),
        (45358.0, "[$-50407]mmmm|ddd", "March|Thu"),
        (45358.0, "[$-5F812]mmmm|ddd", "3월|목"),
        (45358.0, "[$-70000]mmmm|ddd", "มีนาคม|พฤ."),
        (45358.0, "[$-F811]ggge", "令和6"),
        (32999.0, "[$-705FE]ggg yyyy", " 2533"),
    ];
    for (serial, format, expected) in cases {
        text(call_in(&env, None, None, "TEXT", vec![n(serial), t(format)]), expected);
    }
}

/// dc-zsn.4: aaa and AAA write the short weekday name, four or more the long one; aa, a and mixed-case
/// runs are literal; a weekday run in a number format is not a number format. Excel 16.0.20527 (en-ZA host,
/// Touchstone sheet cases, env 145016f4397d, 2026-11-16).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weekday_a_runs_and_tagged_designators() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let text_of = |x: f64, code: &str| call_in(&env, None, None, "TEXT", vec![n(x), t(code)]);
    for (x, code, expected) in [
        (44927.0, "aaa", "Sun"),
        (44927.0, "aaaa", "Sunday"),
        (44927.0, "AAA", "Sun"),
        (44927.0, "aaaaaaa", "Sunday"),
        (44927.0, "Aaa", "Aaa"),
        (44927.0, "aAaA", "aAaA"),
        (44927.0, "a", "a"),
        (44927.0, "aa d", "aa 1"),
        (44928.0, "aaa d", "Mon 2"),
        (1.5, "aaa", "Sun"),
        (0.0, "aaa", "Sat"),
        (0.75, "aaa h AM/PM", "Sat 6 pm"),
        (0.75, "h aaa", "18 Sat"),
        (44927.0, "\"aaa\"", "aaa"),
        (44927.0, "\\aaaa", "aSun"),
        (44927.0, "aaam", "Sun1"),
        (44927.0, "[$-407]aaa", "So"),
        (44927.0, "[$-411]aaa", "日"),
        (44927.0, "[$-404]aaaa", "星期日"),
        (44927.0, "aaa;@", "Sun"),
        (0.75, "h am/pm", "6 pm"),
        (0.75, "h Am/Pm", "6 pm"),
        (0.75, "[$-409]h am/pm", "6 PM"),
        (0.75, "[$-407]hh:mm AM/PM", "06:00 PM"),
        (0.25, "[$-407]h:mm:ss AM/PM", "6:00:00 AM"),
        (0.75, "[$-411]AM/PM h", "午後 6"),
        (44927.75, "[$-411]aaa h AM/PM", "日 6 午後"),
        (0.5, "[$-412]h AM/PM", "12 오후"),
        (0.0, "[$-412]h AM/PM", "12 오전"),
        (0.75, "[$-9999]h AM/PM", "6 pm"),
        (0.75, "[$-de-AT]h AM/PM", "6 PM"),
    ] {
        text(text_of(x, code), expected);
    }
    error(text_of(-1.0, "aaa"), Value);
    error(text_of(44927.0, "0 aaa"), Value);
}

/// Excel 16.0.20527, en-ZA, Touchstone environment 218a399794f8.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_distinguishes_date_names_and_numeric_placeholders() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::CurrentExcelHost)),
        compatibility_version: 2,
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let cases = [
        ("0 aaa", None),
        ("aaa 0", None),
        ("0 AAAA", None),
        ("# aaa", None),
        ("? aaa", None),
        ("[$-407]0 aaa", None),
        ("[$-411]aaaa 0", None),
        ("0 mmm", None),
        ("0 \"aaa\"", Some("45aaa")),
        ("0 Aaa", Some("45Aaa")),
        ("aaa \"0\"", Some("Sun 0")),
        ("[$-411]aaa ss.00", Some("日 00.00")),
        ("[$-407]0;aaa", Some("44928")),
        ("aaa_0", Some("Sun ")),
        ("aaa*0", Some("Sun")),
        ("aaa\\0", Some("Sun0")),
        ("0;0 aaa", None),
        ("0;aaa 0", None),
        ("aaa \"?\"", Some("Sun ?")),
        ("ddd 0", None),
        ("[$-407]mmmm #", None),
        ("hh:mm.0", Some("18:00.0")),
        ("aaa 1", None),
        ("aaa 0E+00", None),
        ("0;0;0;0 aaa", None),
        ("0;0;0;aaa \"0\"", None),
        ("aaa \"1\"", Some("Sun 1")),
        ("aaa 2024", None),
        ("aaa 0.00", None),
        ("aaa m.0", Some("Sun 0.0")),
        ("aaa ss.01", None),
        ("aaa ss.0", Some("Sun 00.0")),
        ("0 aaa;0", None),
        ("[$-407]mmm 1", None),
        ("ddd 1", None),
    ];
    let mut mismatches = Vec::new();
    for (code, expected) in cases {
        let expected = expected.map_or_else(|| e(Value), t);
        match call_in(&env, None, None, "TEXT", vec![n(44927.75), t(code)]) {
            Ok(got) if got == expected => {}
            got => mismatches.push(format!("{code}: expected {expected:?}, got {got:?}")),
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} mismatched:\n{}",
        mismatches.len(),
        cases.len(),
        mismatches.join("\n")
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_rejects_numeric_digits_with_active_calendar_and_time_tokens() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for code in ["0 ?/2x??z4y", "dd 0", "yyyy1", "0 h", "0;0 bb", "0;0;0;yyyy", "[$-407]0 m"] {
        error(call_in(&env, None, None, "TEXT", vec![n(1.25), t(code)]), Value);
    }
    error(call_in(&plain, None, None, "TEXT", vec![n(1.25), t("0 ?/2x??z4y")]), Value);
    for (code, expected) in [(r#"0 ?/2x??z4"y""#, "1 1/2x  z4y"), ("hh:mm.0", "06:00.0")] {
        text(call_in(&env, None, None, "TEXT", vec![n(1.25), t(code)]), expected);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_gregorian_switches_and_buddhist_year_widths() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (45000.5, "B1yyyy-mm-dd", "2023-03-15"),
        (60.0, "b1B1yyyy-mm-dd", "1900-02-29"),
        (-1.25, r#"B1"word""#, "-word"),
        (45000.5, "[$-9999]b.00", "23.00"),
        (45000.5, "bbbbb", "2566"),
        (45000.5, "[$-41E]B1bbbb", "2023"),
        (45000.5, r#"B1yyyy "B2""#, "2023 B2"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    text(call_in(&plain, None, None, "TEXT", vec![n(45000.5), t("b1yyyy-mm-dd")]), "2023-03-15");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_the_hijri_calendar_switch() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (0.0, "B2yyyy-mm-dd dddd", "1317-08-29 السبت"),
        (0.0, "B2 dddd", " الإثنين"),
        (251167.0, "b2yyyy-mm-dd", "2026-06-07"),
        (45000.5, "B2dddd, d mmmm yyyy", "الأربعاء, 23 الأربعاء 1444"),
        (45000.5, "B2dd ddd mmmm", "23 الأربعاء شعبان"),
        (45000.5, "B2mmm ddd", "شعبان السبت"),
        (45000.5, "[$-411]B2yyyy-mm-dd", "2023-03-15"),
        (45000.5, "B2[$-411]e", "1444"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    for code in ["B2yyyy-mm-dd", "B2bb.0", "B2hh:mm", "B2G"] {
        error(call_in(&env, None, None, "TEXT", vec![n(60.0), t(code)]), Value);
    }
    text(call_in(&plain, None, None, "TEXT", vec![n(45000.5), t("B2yyyy-mm-dd")]), "1444-08-23");
}

/// Excel 16.0.20625.20142 uses the packed calendar ID 06 for the
/// tabular Hijri calendar and takes the name locale from the low word.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_the_packed_hijri_calendar() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for code in [
        "[$-60401]yyyy-mm-dd",
        "B1[$-60401]yyyy-mm-dd",
        "[$-60401]B1yyyy-mm-dd",
        "yyyy[$-60401]-mm-dd",
        "[$-1060401]yyyy-mm-dd",
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(45000.5), t(code)]), "1444-08-23");
    }
    for (code, expected) in [
        ("[$-60401]mmmm dddd", "شعبان الأربعاء"),
        ("[$-60409]yyyy mmmm dddd", "1444 Sha'ban AlArbia'a"),
        ("[$-60401]0.00", "45000.50"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(45000.5), t(code)]), expected);
    }
    error(call_in(&env, None, None, "TEXT", vec![n(60.0), t("[$-60401]yyyy-mm-dd")]), Value);
}

/// Excel 16.0.20625.20142 uses the Um Al Qura month sequence within its
/// supported dates and the tabular Hijri calendar outside that range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_packed_um_al_qura_dates() {
    use calc_func::locale::{CalcEnvironment, DateSystem};

    let env = CalcEnvironment::dates(DateSystem::System1900);
    for (number, expected) in [
        (120.0, "1317-12-29"),
        (121.0, "1318-01-01"),
        (732.0, "1319-09-21"),
        (15_470.0, "1361-04-24"),
        (64_969.0, "1500-12-29"),
        (64_970.0, "1501-01-01"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t("[$-170401]yyyy-mm-dd")]), expected);
    }
}

/// Excel 16.0.20625.20142 rounds the serial before extracting date and
/// time fields. The neighboring inputs straddle midnight.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_rounds_the_serial_before_splitting_date_and_time() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (bits, code, expected) in [
        (0x40ef_b93f_fff3_dd1b, "[$-170401]yyyy-mm-dd hh:mm:ss", "1500-12-29 23:59:59"),
        (0x40ef_b93f_fff3_dd1c, "[$-170401]yyyy-mm-dd hh:mm:ss", "1501-01-01 00:00:00"),
        (0x405e_3fff_fff9_c945, "[$-170401]yyyy-mm-dd hh:mm:ss.000", "1318-01-01 00:00:00.000"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(f64::from_bits(bits)), t(code)]), expected);
    }
}

/// Excel 16.0.20625.20142 switches to Arabic names after a short month
/// field when B2 is before the packed Hijri tag.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_switches_packed_hijri_b2_names_at_the_short_month() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (45000.5, "B2[$-060409]mmm ddd mmmm", "شعبان السبت شعبان"),
        (45000.5, "B2[$-170409]ddd mmm dddd", "AlArbia'a شعبان السبت"),
        (45000.5, "B2mmm [$-170409]ddd mmmm", "شعبان السبت شعبان"),
        (45000.5, "[$-170409]B2mmm ddd mmmm", "Sha'ban AlArbia'a Sha'ban"),
        (44783.75, "B2[$-170409]mmm AM/PM h:mm ddd", "محرم PM 6:00 الأحد"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
}

/// Excel 16.0.20625.20142 reads packed Hijri month and weekday names
/// from the locale's calendar lists.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_the_packed_hijri_name_lists() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment::dates(DateSystem::System1900);
    for (number, code, expected) in [
        (45000.5, "[$-60401]mmm ddd", "شعبان الأربعاء"),
        (45000.5, "[$-60409]mmm ddd", "Sha'ban AlArbia'a"),
        (45000.5, "[$-6040c]mmmm ddd dddd", "Chaaban mer. mercredi"),
        (45000.5, "[$-6043e]mmm mmmm ddd", "Syb Syaaban Rab"),
        (0.0, "[$-6ffff]mmmm dddd", "شعبان السبت"),
        (f64::from_bits(0x40dd_4390_0000_0000), "[$-173809]ddd dddd mmm mmmm mmmmm", "AlJumaa AlJumaa Rabi' Awwal Rabi' Awwal R"),
        (f64::from_bits(0x40dd_4390_0000_0000), "[$-17040C]ddd dddd mmm mmmm mmmmm", "Vendredi Vendredi Rabi' Aoual Rabi' Aoual R"),
        (f64::from_bits(0x40dd_4390_0000_0000), "[$-170429]ddd dddd mmm mmmm mmmmm", "جمعه جمعه ربيع الأول ربيع الأول ر"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }

    let fixture = std::str::from_utf8(include_bytes!("fixtures/fn5_tagged_names/excel-packed-hijri.tsv")).unwrap();
    let mut rows = fixture.lines().filter(|line| !line.starts_with('#'));
    let serials = |row: &str| {
        row.split_once('\t').unwrap().1.split(',').map(|serial| serial.parse::<f64>().unwrap()).collect::<Vec<_>>()
    };
    let mut months = serials(rows.next().unwrap());
    let mut weekdays = serials(rows.next().unwrap());
    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..env
    };
    let mut calendar = 6;
    while let Some(row) = rows.next() {
        if let Some(id) = row.strip_prefix("calendar\t") {
            calendar = u32::from_str_radix(id, 16).unwrap();
            months = serials(rows.next().unwrap());
            weekdays = serials(rows.next().unwrap());
            continue;
        }
        let fields: Vec<&str> = row.split('\t').collect();
        let packed = (calendar << 16) | u32::from_str_radix(fields[0], 16).unwrap();
        for (code, dates, long, short) in [
            ("mmm\"|\"mmmm", &months, fields[1], fields[2]),
            ("ddd\"|\"dddd", &weekdays, fields[3], fields[4]),
        ] {
            let code = format!("[$-{packed:x}]{code}");
            for (&number, (short, long)) in dates.iter().zip(short.split('|').zip(long.split('|'))) {
                text(call_in(&env, None, None, "TEXT", vec![n(number), t(&code)]), &format!("{short}|{long}"));
            }
        }
    }
}

/// Excel 16.0.20625.20232 writes the Hebrew (8), lunisolar (14, 15, 17 to 19), Korean-month (20)
/// and Persian (22) packed calendars with their own month and weekday names, per locale
/// (excel-packed-calendars.tsv, every LCID asked; sweep280 text/r11 nm).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_the_packed_calendar_name_lists() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let fixture = std::str::from_utf8(include_bytes!("fixtures/fn5_tagged_names/excel-packed-calendars.tsv")).unwrap();
    let mut rows = fixture.lines().filter(|line| !line.starts_with('#'));
    let serials = |row: &str| {
        row.split_once('\t').unwrap().1.split(',').map(|serial| serial.parse::<f64>().unwrap()).collect::<Vec<_>>()
    };
    let (mut calendar, mut months, mut weekdays, mut checked) = (0, Vec::new(), Vec::new(), 0);
    while let Some(row) = rows.next() {
        if let Some(id) = row.strip_prefix("calendar\t") {
            calendar = u32::from_str_radix(id, 16).unwrap();
            months = serials(rows.next().unwrap());
            weekdays = serials(rows.next().unwrap());
            continue;
        }
        let fields: Vec<&str> = row.split('\t').collect();
        let packed = (calendar << 16) | u32::from_str_radix(fields[0], 16).unwrap();
        for (code, dates, long, short) in [
            ("mmm\"|\"mmmm", &months, fields[1], fields[2]),
            ("ddd\"|\"dddd", &weekdays, fields[3], fields[4]),
        ] {
            let code = format!("[$-{packed:x}]{code}");
            for (&number, (short, long)) in dates.iter().zip(short.split('|').zip(long.split('|'))) {
                text(call_in(&env, None, None, "TEXT", vec![n(number), t(&code)]), &format!("{short}|{long}"));
            }
        }
        let (am, pm) = fields[5].split_once('|').unwrap();
        for (time, designator) in [(0.25, am), (0.75, pm)] {
            text(call_in(&env, None, None, "TEXT", vec![n(time), t(&format!("[$-{packed:x}]AM/PM"))]), designator);
        }
        checked += 1;
    }
    // Round 9's 563 LCIDs, and the 19 Excel knows that text/r13 va1 and un1 found (cal1, cal2).
    assert_eq!(checked, 8 * 582);
}

/// Excel 16.0.20625.20232 dates of the Hebrew, Persian and lunisolar packed calendars (sweep280
/// text/r11, r12): the arithmetic Hebrew calendar to 2238 and its 654-year repetition after (2300
/// counts a 29 February; 5999's Heshvan is 5345's; no month name in a Hebrew year from 8263, or in
/// Hebrew in 6000), the Persian new year at the first apparent noon at 52.5 degrees east after the
/// equinox, and the lunisolar table of 1960 to 2050 and its 91-year repetition after (the month
/// before a new year counts through the year before; 2051 and 2233 begin on the 19th of month 12).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_writes_hebrew_persian_and_lunisolar_dates() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (45000.875, "[$-8040D]dddd, d mmmm yyyy hh:mm AM/PM", "יום\u{a0}רביעי, 22 אדר 5783 09:00 PM"),
        (45376.0, "[$-8040D]yyyy-mm-dd mmm|mmmm|mmmmm", "5784-07-15 אדר ב|אדר ב|אדר ב"),
        (45000.875, "[$-80409]yy|yyy|e|ddd|mmmmm", "83|5783|5783|Yom Revi'i|Adar"),
        (0.0, "[$-8040D]yyyy-mm-dd", "5660-05-01"),
        (61.0, "[$-8040D]yyyy-mm-dd", "5660-06-30"),
        (123_758.0, "[$-80409]yyyy-mm-dd", "5999-02-23"),
        (123_765.0, "[$-80409]yyyy-mm-dd", "5999-03-01"),
        (146_157.0, "[$-80409]yyyy-mm-dd", "6060-06-13"),
        (146_158.0, "[$-80409]yyyy-mm-dd", "6060-06-15"),
        (124_623.0, "[$-80409]yyyy-mm-dd mmmm", "6001-07-05 AdarII"),
        (2_958_465.0, "[$-8040D]yyyy-mm-dd", "13760-04-22"),
        (45000.875, "[$-160429]dddd, d mmmm yyyy hh:mm AM/PM", "چهارشنبه, 24 اسفند 1401 09:00 ب.ظ"),
        // 1404 began on 21 March 2025 (the arithmetic calendar has 20 March), 1470 on 21 March 2091.
        (45_736.0, "[$-160409]yyyy-mm-dd", "1403-12-30"),
        (45_737.0, "[$-160409]yyyy-mm-dd", "1404-01-01"),
        (69_842.0, "[$-160409]yyyy-mm-dd", "1469-12-30"),
        (69_843.0, "[$-160409]yyyy-mm-dd", "1470-01-01"),
        (2_958_465.0, "[$-160429]yyyy-mm-dd", "9378-10-13"),
        (31.0, "[$-F0409]yyyy-mm-dd", "1899-13-16"),
        (55_154.0, "[$-F0409]yyyy-mm-dd", "2051-12-19"),
        (55_519.0, "[$-F0409]yyyy-mm-dd", "2051-12-14"),
        (121_628.0, "[$-E0409]yyyy-mm-dd", "2233-12-19"),
        (2_333_580.0, "[$-E0409]yyyy-mm-dd", "8288-14-01"),
        (45017.0, "[$-E0411]yyyy-mm-dd mmmm", "2023-03-11 三月"),
        (45017.0, "[$-140412]dddd yyyy-mm-dd mmmm", "토요일 2023-04-01 사월"),
        (45000.875, "[$-14040D]yyyy-mm-dd mmmm", "2023-03-15 삼월"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    for (number, code) in [
        (60.0, "[$-8040D]yyyy"),
        (124_198.0, "[$-8040D]mmm"),
        (950_635.0, "[$-80409]mmm"),
        (60.0, "[$-160429]yyyy"),
        (-1.0, "[$-160429]yyyy"),
    ] {
        error(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), Value);
    }
}

/// Excel 16.0.20625.20142 uses distinct year fields in the packed Thai and
/// Korean calendars. When B2 comes first, the tag's position affects each y field.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_packed_thai_and_dangi_years() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (45000.5, "[$-7041e]yyyy-mm-dd", "2566-03-15"),
        (45000.5, "[$-50412]yyyy-mm-dd", "4356-03-15"),
        (45000.5, "[$-70411]e ggg", "2023 "),
        (0.0, "B2[$-7041e]yyyy-mm-dd dddd", "2986-01-01 เสาร์"),
        (60.0, "[$-7041e]B2yyyy-mm-dd", "2443-02-29"),
        (45000.5, "B2yyyy[$-7041e]yyyy", "25663109"),
        (45000.5, "B2y[$-7041e]y", "6609"),
        (45000.5, "B2e[$-7041e] yyyy", "2566 3109"),
        (2958465.0, "B2[$-50412]b bb bbb bbbb", "33 33 12332 12332"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    for (number, code) in [(60.0, "B2[$-50412]yyyy"), (45000.5, "B2[$-7041e]B2yyyy")] {
        error(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), Value);
    }
    text(call_in(&plain, None, None, "TEXT", vec![n(45000.5), t("[$-50000]yyyy")]), "4356");
}

/// Excel 16.0.20625.20142 selects Japanese era years with packed calendar
/// ID 03 and uses Japanese date names for the two Japanese locale tags.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_packed_japanese_era_fields() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let known = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (45000.5, "[$-30411]yyyy-mm-dd", "05-03-15"),
        (45000.5, "[$-30407]g gg ggg gggg", "R 令 令和 令和"),
        (45000.5, "[$-30401]e ee eee eeee", "5 05 05 05"),
        (45000.5, "[$-30407]mmmm dddd", "March Wednesday"),
        (45103.0, "[$-30011]mmm mmmm mmmmm ddd dddd aaa aaaa", "6 6月 6 月 月曜日 月 月曜日"),
        (60.0, "[$-30411]B2yyyy-mm-dd", "33-02-29"),
        (45000.75, "B2[$-30411]yyyy-mm-dd", "4294965434-03-15"),
        (45000.75, "yyyy[$-30411]yyyy", "0505"),
        (79990.0, "[$-30411]yyyy", "101"),
    ] {
        text(call_in(&known, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    error(call_in(&known, None, None, "TEXT", vec![n(60.0), t("B2[$-30411]yyyy-mm-dd")]), Value);
    error(call_in(&plain, None, None, "TEXT", vec![n(45000.5), t("[$-30411]E")]), Value);
    text(call_in(&plain, None, None, "TEXT", vec![n(45000.5), t("[$-30000]mmmm dddd")]), "March Wednesday");
}

/// Excel 16.0.20625.20142 switches year fields at packed date tags and
/// uses the B2 weekday fallback when the Japanese tag has an unnamed LCID.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_buddhist_fields_and_weekdays_around_packed_tags() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (45000.5, "y[$-50412]yy yyyy", "2356 4356"),
        (45000.5, "B2y[$-50412]yy yyyy", "5689 6689"),
        (45000.5, "yyyy-mm[$-7041e]-dd yyyy", "2023-03-15 2566"),
        (45000.5, "B2yy yyy[$-7041e] y yy yyyy", "66 2566 09 09 3109"),
        (45000.5, "B2bb[$-50412]bbb", "994356"),
        (45000.5, "B1b[$-50412] b bb bbb bbbb", "66 23 23 2023 2023"),
        (45000.0, "B2bbb[$-30411] bbb", "05 05"),
        (774390.0, "B2[$-30411]b", "02"),
        (43586.0, "B2[$-38004]ddd dddd", "الأربعاء الأربعاء"),
        (45000.5, "B2[$-30000]mmm ddd", "Mar الأربعاء"),
        (45000.5, "B2[$-3007F]mmm ddd", "Mar Tue"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
}

/// Excel 16.0.20625.20142 checks the currency and locale tags in every section.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_rejects_repeated_currency_tags_in_a_section() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let known = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for env in [&known, &plain] {
        for code in [
            "[$-60401][$-409]yyyy-mm-dd",
            "0.0;[$-60401][$-409]0.0",
            "0.0;0.0;0.0;[$R][$€]@",
            "[>0][$-60401][$-409]0.0;0.0",
        ] {
            for value in [n(45000.5), t("not a number"), b(true)] {
                error(call_in(env, None, None, "TEXT", vec![value, t(code)]), Value);
            }
        }
    }
    for (code, expected) in [
        ("[$-60401]0.0;[$-409]0.0", "45000.5"),
        ("[$-60401]0.0\"[$-409]\"", "45000.5[$-409]"),
    ] {
        text(call_in(&known, None, None, "TEXT", vec![n(45000.5), t(code)]), expected);
    }
}

/// Excel 16.0.20625.20142 readbacks with the en-ZA host profile, alongside
/// the same formats evaluated without the host's date and time settings.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_tagged_dates_require_the_host_separator_when_used() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let unknown = CalcEnvironment::dates(DateSystem::System1900);
    let known = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..unknown.clone()
    };
    for (code, expected) in [
        ("[$-407]m/d", "3/15"),
        ("[$-407]hh:mm AM/PM", "12:00 PM"),
        ("[$-407]   ", "   "),
        ("B2yyyy/mm/dd", "1444/08/23"),
        ("B2hh:mm", "12:00"),
    ] {
        refused(call_in(&unknown, None, None, "TEXT", vec![n(45000.5), t(code)]));
        text(call_in(&known, None, None, "TEXT", vec![n(45000.5), t(code)]), expected);
    }
    text(
        call_in(&unknown, None, None, "TEXT", vec![n(45000.5), t("[$-407]mmm dddd")]),
        "Mrz Mittwoch",
    );
    text(
        call_in(&unknown, None, None, "TEXT", vec![n(45000.5), t("B2yyyy-mm-dd")]),
        "1444-08-23",
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn char_code_unichar_unicode() {
    assert_excel_capture(
        call("CHAR", vec![n(65.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        252,
        1,
    );
    // Excel: CHAR(128) is the euro sign, CHAR(150) an en dash (code page 1252).
    text(call("CHAR", vec![n(128.0)]), "\u{20AC}");
    text(call("CHAR", vec![n(150.0)]), "\u{2013}");
    text(call("CHAR", vec![n(129.0)]), "\u{0081}");
    text(call("CHAR", vec![n(255.9)]), "\u{00FF}");
    assert_excel_capture(
        call("CHAR", vec![n(0.0)]),
        include_bytes!("captures/jnt/sections/jnt_text_formats.capture.json"),
        "jnt_text_formats",
        120,
        4,
    );
    assert_excel_capture(
        call("CHAR", vec![n(256.0)]),
        include_bytes!("captures/jnt/sections/jnt_text_formats.capture.json"),
        "jnt_text_formats",
        121,
        4,
    );
    // Excel: CODE(UNICHAR(8364)) is 128, CODE(UNICHAR(1000)) 63, CODE(UNICHAR(233)) 233.
    exact(call("CODE", vec![t("\u{20AC}")]), 128.0);
    exact(call("CODE", vec![t("\u{03E8}")]), 63.0);
    exact(call("CODE", vec![t("\u{00E9}")]), 233.0);
    exact(call("CODE", vec![t("\u{1F600}")]), 63.0);
    assert_excel_capture(
        call("CODE", vec![t("")]),
        include_bytes!("captures/catalogue/sections/f2_rows.capture.json"),
        "f2_rows",
        4,
        4,
    );
    assert_excel_capture(
        call("UNICHAR", vec![n(9731.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        333,
        1,
    );
    assert_excel_capture(
        call("UNICHAR", vec![n(0.0)]),
        include_bytes!("captures/jnt/sections/jnt_text_formats.capture.json"),
        "jnt_text_formats",
        182,
        4,
    );
    error(call("UNICHAR", vec![n(55296.0)]), NA);
    exact(call("UNICODE", vec![t("\u{20AC}")]), 8364.0);
    exact(call("UNICODE", vec![t("\u{1F600}x")]), 128512.0);
    assert_excel_capture(
        call("UNICODE", vec![t("")]),
        include_bytes!("captures/jnt/sections/jnt_text_formats.capture.json"),
        "jnt_text_formats",
        185,
        4,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn slices_and_lengths() {
    assert_excel_capture(
        call("LEN", vec![t("abc")]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        294,
        1,
    );
    exact(call("LEN", vec![n(12.5)]), 4.0);
    // Excel 16.0.20527 (dc-fl2, the catalogue's sheet dcfl2_text, a workbook of CompatibilityVersion 1): LEN
    // counts UTF-16 code units, so a surrogate pair is 2. A workbook of version 2 (Excel 20625's new
    // workbooks) counts it once: surrogate_pairs_count_once_under_compatibility_version_2 (dc-u3mch).
    exact(call("LEN", vec![t("\u{1F600}")]), 2.0);
    exact(call("LENB", vec![t("\u{1F600}")]), 2.0);
    text(call("LEFT", vec![t("abc")]), "a");
    assert_excel_capture(
        call("LEFT", vec![t("abc"), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        292,
        1,
    );
    assert_excel_capture(
        call("RIGHT", vec![t("abc"), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        313,
        1,
    );
    text(call("LEFT", vec![b(true), n(2.0)]), "TR");
    error(call("LEFT", vec![t("abc"), n(-1.0)]), Value);
    assert_excel_capture(
        call("MID", vec![t("abcdef"), n(2.0), n(3.0)]),
        include_bytes!("captures/jnt/sections/jnt_text_formats.capture.json"),
        "jnt_text_formats",
        138,
        4,
    );
    text(call("MID", vec![t("abc"), n(5.0), n(3.0)]), "");
    error(call("MID", vec![t("abc"), n(0.0), n(1.0)]), Value);
    assert_excel_capture(
        call("LEFTB", vec![t("abc"), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        293,
        1,
    );
    assert_excel_capture(
        call("RIGHTB", vec![t("abc"), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        314,
        1,
    );
    assert_excel_capture(
        call("MIDB", vec![t("abc"), n(2.0), n(1.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        298,
        1,
    );
    error(call("LEN", vec![e(Div0)]), Div0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn casing_trim_clean_rept_exact() {
    text(call("UPPER", vec![t("straße")]), "STRAßE");
    assert_excel_capture(
        call("LOWER", vec![t("ABC")]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        296,
        1,
    );
    // Excel: LOWER("ΑΣ") ends in a final sigma.
    text(call("LOWER", vec![t("ΑΣ")]), "ας");
    text(call("PROPER", vec![t("ab cd-ef")]), "Ab Cd-Ef");
    text(call("TRIM", vec![t("  a   b  ")]), "a b");
    // Excel: CLEAN removes 129 as well as the controls below 32.
    text(call("CLEAN", vec![t("\u{0081}a\u{0009}b")]), "ab");
    text(call("REPT", vec![t("ab"), n(3.0)]), "ababab");
    error(call("REPT", vec![t("ab"), n(-1.0)]), Value);
    error(call("REPT", vec![t("ab"), n(20000.0)]), Value);
    let exact_result = call("EXACT", vec![t("a"), t("A")]).unwrap();
    assert_eq!(exact_result.as_logical(), Some(false));
    let same = call("EXACT", vec![n(1.0), t("1")]).unwrap();
    assert_eq!(same.as_logical(), Some(true));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_search_replace_substitute() {
    assert_excel_capture(
        call("FIND", vec![t("y"), t("xyz")]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        282,
        1,
    );
    error(call("FIND", vec![t("Y"), t("xyz")]), Value);
    exact(call("FIND", vec![t(""), t("xyz"), n(2.0)]), 2.0);
    exact(call("SEARCH", vec![t("Y"), t("xyz")]), 2.0);
    // Excel: SEARCH folds case beyond ASCII.
    exact(call("SEARCH", vec![t("é"), t("XÉ")]), 2.0);
    exact(call("SEARCH", vec![t("σ"), t("ΑΣ")]), 2.0);
    exact(call("SEARCH", vec![t("b?d"), t("abcde")]), 2.0);
    exact(call("SEARCH", vec![t("~?"), t("a?b")]), 2.0);
    error(call("SEARCH", vec![t("q"), t("abc")]), Value);
    exact(call("FINDB", vec![t("c"), t("abc")]), 3.0);
    exact(call("SEARCHB", vec![t("C"), t("abc")]), 3.0);
    text(
        call("REPLACE", vec![t("abcdef"), n(2.0), n(3.0), t("X")]),
        "aXef",
    );
    assert_excel_capture(
        call("REPLACEB", vec![t("abc"), n(2.0), n(1.0), t("x")]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        311,
        1,
    );
    text(
        call("SUBSTITUTE", vec![t("a-b-c"), t("-"), t("+")]),
        "a+b+c",
    );
    text(
        call("SUBSTITUTE", vec![t("a-b-c"), t("-"), t("+"), n(2.0)]),
        "a-b+c",
    );
    error(
        call("SUBSTITUTE", vec![t("a-b-c"), t("-"), t("+"), n(0.0)]),
        Value,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn joins_and_t() {
    text(
        call("CONCATENATE", vec![t("a"), n(1.0), b(false)]),
        "a1FALSE",
    );
    error(call("CONCATENATE", vec![t("a"), e(NA)]), NA);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("x"), t("y")]);
    sheet.column(4, 1, vec![t("z")]);
    let range = sheet.area(1, 1, 4, 1);
    text(
        call_on(&mut sheet, "CONCAT", vec![range.clone(), t("!")]),
        "xyz!",
    );
    text(
        call_on(&mut sheet, "TEXTJOIN", vec![t("-"), b(true), range.clone()]),
        "x-y-z",
    );
    text(
        call_on(&mut sheet, "TEXTJOIN", vec![t("-"), b(false), range]),
        "x-y--z",
    );
    let long = "a".repeat(20000);
    error(call("CONCAT", vec![t(&long), t(&long)]), Calc);
    assert_excel_capture(
        call("T", vec![t("x")]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        322,
        1,
    );
    assert_excel_capture(
        call("T", vec![n(1.0)]),
        include_bytes!("captures/catalogue/sections/f2_rows.capture.json"),
        "f2_rows",
        32,
        4,
    );
    error(call("T", vec![e(Div0)]), Div0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ifs_and_switch() {
    exact(call("IFS", vec![b(false), n(1.0), b(true), n(2.0)]), 2.0);
    error(call("IFS", vec![b(false), n(1.0)]), NA);
    error(call("IFS", vec![t("x"), n(1.0)]), Value);
    error(call("IFS", vec![e(Div0), n(1.0)]), Div0);
    text(
        call("SWITCH", vec![n(2.0), n(1.0), t("a"), n(2.0), t("b")]),
        "b",
    );
    text(call("SWITCH", vec![n(3.0), n(1.0), t("a"), t("z")]), "z");
    error(call("SWITCH", vec![n(3.0), n(1.0), t("a")]), NA);
    text(
        call("SWITCH", vec![t("A"), t("a"), t("hit"), t("miss")]),
        "hit",
    );
    error(call("SWITCH", vec![e(Div0), n(1.0), t("a")]), Div0);
    // Excel 16.0.20527: a number whose fifteen-digit reading overflows matches every number,
    // from DBL_MAX less three units up; less four units does not; text does not match.
    let max = f64::MAX;
    let three_below = f64::from_bits(max.to_bits() - 3);
    let four_below = f64::from_bits(max.to_bits() - 4);
    text(
        call("SWITCH", vec![n(max), n(1.0), t("hit"), t("miss")]),
        "hit",
    );
    text(
        call("SWITCH", vec![n(-max), n(-1.0), t("hit"), t("miss")]),
        "hit",
    );
    text(
        call("SWITCH", vec![n(1.0), n(three_below), t("hit"), t("miss")]),
        "hit",
    );
    text(
        call("SWITCH", vec![n(four_below), n(1.0), t("hit"), t("miss")]),
        "miss",
    );
    text(
        call("SWITCH", vec![n(max), t("a"), t("hit"), t("miss")]),
        "miss",
    );
}

/// Folded in from dc-fwpz and cfunc-m1.2: digit text in a logical position is #VALUE! (Excel:
/// NOT("1") and IF("1",1,2) are #VALUE! in the committed captures).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn digit_text_is_no_logical() {
    assert_excel_capture(
        call("NOT", vec![t("1")]),
        include_bytes!("captures/jnt/sections/jnt_w111_text_dates.capture.json"),
        "jnt_w111_text_dates",
        4988,
        4,
    );
    error(call("NOT", vec![t("2020/01/02")]), Value);
    error(call("IFS", vec![t("1"), n(1.0)]), Value);
}

/// Folded in from dc-tt73: #BLOCKED! and #CONNECT! are errors like any other to the IS
/// functions, TYPE, N, ERROR.TYPE and IFERROR.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn blocked_and_connect_are_errors() {
    for code in [Blocked, Connect] {
        assert_eq!(
            call("ISERROR", vec![e(code)]).unwrap().as_logical(),
            Some(true)
        );
        assert_eq!(
            call("ISERR", vec![e(code)]).unwrap().as_logical(),
            Some(true)
        );
        assert_eq!(
            call("ISNA", vec![e(code)]).unwrap().as_logical(),
            Some(false)
        );
        assert_eq!(
            call("ISBLANK", vec![e(code)]).unwrap().as_logical(),
            Some(false)
        );
        exact(call("TYPE", vec![e(code)]), 16.0);
        error(call("N", vec![e(code)]), code);
    }
    exact(call("ERROR.TYPE", vec![e(Blocked)]), 11.0);
    exact(call("ERROR.TYPE", vec![e(Connect)]), 10.0);
}

/// Folded in from dc-uhdh: a blank cell's value given directly (IFNA over a blank cell gives it
/// as it is) is read as Excel reads it. Excel: COUNT(IFNA(Z7,0)) 1, COUNTA 1, AVERAGE(1,..) 0.5,
/// MIN(5,..) 0, MAX(-5,..) 0, PRODUCT(3,..) 0, SUM(3,..) 3, SUMPRODUCT(..) #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_direct_blank_in_the_sum_and_count_family() {
    let blank = calc_func::value::CalcValue::empty();
    exact(call("COUNT", vec![blank.clone()]), 1.0);
    exact(call("COUNTA", vec![blank.clone()]), 1.0);
    exact(call("AVERAGE", vec![n(1.0), blank.clone()]), 0.5);
    exact(call("MIN", vec![n(5.0), blank.clone()]), 0.0);
    exact(call("MAX", vec![n(-5.0), blank.clone()]), 0.0);
    exact(call("MAXA", vec![n(-1.0), blank.clone()]), 0.0);
    exact(call("MINA", vec![n(5.0), blank.clone()]), 0.0);
    exact(call("AVERAGEA", vec![n(1.0), blank.clone()]), 0.5);
    exact(call("PRODUCT", vec![n(3.0), blank.clone()]), 0.0);
    exact(call("SUM", vec![n(3.0), blank.clone()]), 3.0);
    exact(call("SUMSQ", vec![n(3.0), blank.clone()]), 9.0);
    error(call("SUMPRODUCT", vec![blank]), Value);
}

/// Excel 16.0.20527, en-ZA, fn1 LOWER/UPPER/PROPER Value2 readings and input audits,
/// preserved in OxFunc-Evidence/probes/2026-11-03-fn1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fn1_excel_case_mapping_controls() {
    for (input, expected) in [("ΑΣ", "ας"), ("ΑΣ́", "ασ́"), ("ΑΣ́Α", "ασ́α"), ("ΆΣ", "άς")]
    {
        text(call("LOWER", vec![t(input)]), expected);
    }
    text(call("UPPER", vec![t("𐐨")]), "𐐨");
    text(call("UPPER", vec![t("éßǆİςσΣﬀ")]), "ÉßǄİΣΣΣﬀ");
    text(call("PROPER", vec![t("άβ Σ́Σ")]), "ΆΒ Σ́Σ");
    text(call("PROPER", vec![t("ßstraße ǆemal")]), "ßstraße Ǆemal");
}

/// The fn1 wildcard readings count UTF-16 code units and compare simple Unicode case,
/// without accent removal or multi-character case expansions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fn1_excel_unicode_lookup_wildcards() {
    for (pattern, value, found) in [
        ("é*", "Élan", true),
        ("ασ*", "ΑΣ", true),
        ("ǆ*", "ǅemal", true),
        ("*SSE", "Straße", false),
        ("nai*", "naïve", false),
        ("e*", "é", false),
        ("?", "😀", false),
        ("??", "😀", true),
        ("*", "😀", true),
        ("*", "", true),
        ("Σ*", "ς", true),
        ("i*", "İ", false),
        ("a~*", "a*", true),
    ] {
        for (function, mode) in [("MATCH", 0.0), ("XMATCH", 2.0)] {
            let mut sheet = Sheet::new();
            sheet.column(1, 1, vec![t(value)]);
            let source = sheet.area(1, 1, 1, 1);
            let result = call_on(&mut sheet, function, vec![t(pattern), source, n(mode)]);
            if found {
                exact(result, 1.0);
            } else {
                error(result, NA);
            }
        }
    }
    for (function, mode) in [("MATCH", 0.0), ("XMATCH", 2.0)] {
        exact(
            call(
                function,
                vec![
                    t("?"),
                    arr_values(vec![vec![t("😀")], vec![t("a")], vec![t("ab")]]),
                    n(mode),
                ],
            ),
            2.0,
        );
    }
}

/// fn1 REGEXTEST raw readings. The sharp-s control forbids full case expansions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fn1_excel_regex_unicode_and_newline_controls() {
    for (input, pattern, mode, expected) in [
        ("Élan", "é", 1.0, true),
        ("Straße", "STRASSE", 1.0, false),
        ("ΑΣ", "ας", 1.0, true),
        ("😀", ".", 0.0, true),
        ("a\nb", "a.b", 0.0, false),
        ("中", "\\w", 0.0, true),
        // docs/reviews/smart-fuzzer/flag-pairs.md, Excel 16.0.20729: flags pair from the start of their run.
        ("🇿🇦🇳🇱", "^.\\X.\\X$", 0.0, true),
        ("🇿🇦🇳", "^.\\X$", 0.0, false),
    ] {
        let result = call("REGEXTEST", vec![t(input), t(pattern), n(mode)]).unwrap();
        assert_eq!(
            result.as_logical(),
            Some(expected),
            "{input:?} / {pattern:?}"
        );
    }
}

/// Fn3 retains É in [é-é]. The other singleton ranges use the same simple-fold
/// equivalence as the retained fn3 long-s and Kelvin literal controls; they are consequences
/// of singleton range membership, not additional captured Excel questions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unicode_regex_singleton_ranges_use_the_measured_literal_equivalence() {
    for (input, pattern) in [("É", "[é-é]"), ("ſ", "[s-s]"), ("K", "[K-K]")] {
        let result = call("REGEXTEST", vec![t(input), t(pattern), n(1.0)]).unwrap();
        assert_eq!(result.as_logical(), Some(true), "{input:?} / {pattern:?}");
    }
    // A range over the whole BMP is read like any other (Excel 16.0.20625, 2026-12-16,
    // text/r2/limits3.txt: REGEXTEST("A","["&UNICHAR(1)&"-"&UNICHAR(65533)&"]",1) is TRUE, an
    // emoji is outside it, and "k" is not in its negation).
    for (input, expected) in [("a", true), ("A", true), ("\u{FFFD}", true), ("\u{1F600}", false)] {
        let result = call("REGEXTEST", vec![t(input), t("[\u{0001}-\u{FFFD}]"), n(1.0)]).unwrap();
        assert_eq!(result.as_logical(), Some(expected), "{input:?}");
    }
    let result = call("REGEXTEST", vec![t("k"), t("[^\u{0001}-\u{FFFD}]"), n(1.0)]).unwrap();
    assert_eq!(result.as_logical(), Some(false));
    // A range out of order does not compile (Excel 16.0.20625.20174, dc-zmk.12).
    for pattern in ["[ω-α]", "[^ω-α]"] {
        error(call("REGEXTEST", vec![t("a"), t(pattern), n(1.0)]), Value);
    }
}

/// Explicit instance_num changes the empty-text validation route in Excel's fn1 readings.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fn1_excel_empty_text_with_explicit_instance() {
    for function in ["TEXTBEFORE", "TEXTAFTER"] {
        error(call(function, vec![t(""), t("-")]), NA);
        for instance in [1.0, -1.0, 2.0, -2.0, 0.0] {
            error(call(function, vec![t(""), t("-"), n(instance)]), Value);
        }
        text(call(function, vec![t(""), t(""), n(1.0)]), "");
        error(
            call(
                function,
                vec![t(""), t("-"), n(1.0), n(0.0), n(0.0), t("fallback")],
            ),
            Value,
        );
    }
}

/// Excel 16.0.20527 fn1 TEXT readings: locale tags choose names while the workbook's
/// separators remain in effect. The expected language strings are the raw Value2 answers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fn1_excel_text_locale_names() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (code, expected) in [
        ("[$-407]mmmm dddd", "März Mittwoch"),
        ("[$-40C]mmmm dddd", "mars mercredi"),
        ("[$-411]mmmm dddd", "3月 水曜日"),
        ("[$-419]mmmm dddd", "Март среда"),
        ("[$-407]mmm", "Mrz"),
        ("[$-de-DE]mmmm", "März"),
        ("[$-411]ggge", "令和5"),
    ] {
        text(
            call_in(&env, None, None, "TEXT", vec![n(45000.0), t(code)]),
            expected,
        );
    }
}

/// The Japanese region writes eras without a tag, as workbooks saved there show.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ztvv__japanese_region_writes_eras() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::JaJp)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (serial, code, expected) in [
        (45000.0, "e", "5"),
        (45000.0, "yyyy", "2023"),
        (0.0, "ggge年m月d日", "明治33年1月0日"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(serial), t(code)]), expected);
    }
}

/// Excel 20527 reports the older Japanese era names under LCID and language tags.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tagged_japanese_eras_before_heisei() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (serial, code, expected) in [
        (0.0, "ggge/mm/dd", "明治33/01/00"),
        (60.0, "ggge/mm/dd", "明治33/02/29"),
        (4594.0, "g e", "M 45"),
        (4594.0, "ggge", "明治45"),
        (4595.0, "gg ee", "大 01"),
        (9855.0, "ggge", "大正15"),
        (9856.0, "gg ee", "昭 01"),
        (32515.0, "ggge", "昭和64"),
        (32516.0, "ggge", "平成1"),
    ] {
        for tag in ["411", "ja-JP"] {
            let format = format!("[$-{tag}]{code}");
            text(
                call_in(&env, None, None, "TEXT", vec![n(serial), t(&format)]),
                expected,
            );
        }
    }
}

/// dc-ztvv.26.14 (cb28 S1f/S2d/S3c): TEXT, FIXED, and DOLLAR reject formatted
/// outputs exceeding 255 UTF-16 code units with `#VALUE!`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ztvv_26_14_text_fixed_dollar_enforce_255_utf16_output_cap() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::EnZa)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let run = |func: &str, args: Vec<calc_func::value::CalcValue>| {
        call_in(&env, None, None, func, args)
    };

    // fuzz-TEXT-r03-000409 (267-char formatted output -> #VALUE!)
    error(
        run(
            "TEXT",
            vec![
                n(f64::from_bits(0xf65c_22ac_63b0_6eb5)),
                n(f64::from_bits(0xc178_527e_c801_4541)),
            ],
        ),
        Value,
    );
    // cb28 numeric TEXT 255 ok vs 256 #VALUE!
    let ok255 = run(
        "TEXT",
        vec![
            n(f64::from_bits(0x7441_7571_ddf6_c814)),
            n(f64::from_bits(0xc024_0000_0000_0000)),
        ],
    )
    .expect("255-char TEXT output succeeds");
    assert_eq!(ok255.as_text().unwrap().utf16_code_units().len(), 255);
    error(
        run("TEXT", vec![n(f64::from_bits(0x74e1_0cb1_32c2_ff63)), t("0")]),
        Value,
    );
    error(
        run(
            "TEXT",
            vec![
                n(f64::from_bits(0x7475_d2ce_5574_7a18)),
                n(f64::from_bits(0xc024_0000_0000_0000)),
            ],
        ),
        Value,
    );

    // UTF-16 code unit boundary across ASCII, BMP ('é'), and surrogate pairs ('😀'):
    let ascii250 = "a".repeat(250);
    assert_eq!(
        run("TEXT", vec![t(&ascii250), t("@\"12345\"")])
            .unwrap()
            .as_text()
            .unwrap()
            .utf16_code_units()
            .len(),
        255
    );
    error(run("TEXT", vec![t(&ascii250), t("@\"123456\"")]), Value);
    error(run("TEXT", vec![t(&"a".repeat(128)), t("@@")]), Value);

    let bmp250 = "é".repeat(250);
    assert_eq!(
        run("TEXT", vec![t(&bmp250), t("@\"12345\"")])
            .unwrap()
            .as_text()
            .unwrap()
            .utf16_code_units()
            .len(),
        255
    );
    error(run("TEXT", vec![t(&bmp250), t("@\"123456\"")]), Value);

    let emoji127 = "😀".repeat(127);
    assert_eq!(
        run("TEXT", vec![t(&emoji127), t("@\"a\"")])
            .unwrap()
            .as_text()
            .unwrap()
            .utf16_code_units()
            .len(),
        255
    );
    error(run("TEXT", vec![t(&emoji127), t("@\"ab\"")]), Value);

    // Siblings FIXED and DOLLAR share the same 255 UTF-16 code unit cap:
    assert_eq!(
        run("FIXED", vec![n(1e254), n(0.0), b(true)])
            .unwrap()
            .as_text()
            .unwrap()
            .utf16_code_units()
            .len(),
        255
    );
    error(
        run(
            "FIXED",
            vec![n(f64::from_bits(0x75ea_03fd_e214_caf1)), n(0.0), b(true)],
        ),
        Value,
    );
    error(
        run(
            "DOLLAR",
            vec![n(f64::from_bits(0x6796_71b2_5aec_1d89)), n(0.0)],
        ),
        Value,
    );
}

/// Excel 20527 (standing fuzz sweep, dc-j9k.192-.197): TEXTSPLIT reads ignore_empty and
/// match_mode as logicals, so any non-zero number is TRUE rather than #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textsplit_flags_take_any_number_as_logical() {
    let b = |bits: u64| n(f64::from_bits(bits));
    one_text(
        call("TEXTSPLIT", vec![b(0xc02a_0010_0000_0000), b(0x4077_0000_0000_0000), b(0x4055_8000_0000_0002), b(0x4074_c000_0000_0020)]),
        "-13.0001220703125",
    );
    one_text(call("TEXTSPLIT", vec![t("ba."), t("|"), t("b-0\nZ"), b(0xbff0_0000_0000_0000)]), "ba.");
    one_text(call("TEXTSPLIT", vec![t("123"), t("x"), t("y"), b(0xc014_0000_0000_0000), b(0x3ff0_0000_0000_0000)]), "123");
    one_text(call("TEXTSPLIT", vec![t("single"), t("\n"), t("3b.b3105,."), b(0xc000_0000_0000_0000), b(0), t("")]), "single");
}

/// Excel 16.0.20625 (2026-12-22, text1-one-cell-arrays): an array of one cell stays an array.
/// TEXTSPLIT with one piece and REGEXEXTRACT with one match (mode 1) or one group (mode 2) answer
/// what `{"77"}` does in every caller: `=TYPE(TEXTSPLIT("solo",","))` is 64,
/// `=SUM(TEXTSPLIT("77",","))` 0 and `=EXPAND({5},2,2,TEXTSPLIT("solo",","))` #VALUE!. REGEXEXTRACT's
/// mode 0 gives a value, `=SUM(REGEXEXTRACT("a77b","[0-9]+"))` 77.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_array_of_one_cell_stays_an_array() {
    let whole = || t("a77b");
    let made = [
        ("TEXTSPLIT", vec![t("77"), t(",")]),
        ("TEXTSPLIT", vec![t("77"), missing(), t(";")]),
        ("TEXTSPLIT", vec![t("77"), t(","), t(";")]),
        ("TEXTSPLIT", vec![t("77,"), t(","), missing(), b(true)]),
        ("TEXTSPLIT", vec![t(",;77;"), t(","), t(";"), b(true)]),
        ("REGEXEXTRACT", vec![whole(), t("[0-9]+"), n(1.0)]),
        ("REGEXEXTRACT", vec![whole(), t("([0-9]+)"), n(2.0)]),
        ("REGEXEXTRACT", vec![whole(), t("a([0-9]+)"), n(2.0)]),
    ];
    for (name, arguments) in made {
        let one = call(name, arguments).unwrap();
        one_text(Ok(one.clone()), "77");
        exact(call("TYPE", vec![one.clone()]), 64.0);
        exact(call("COUNT", vec![one.clone()]), 0.0);
        exact(call("COUNTA", vec![one.clone()]), 1.0);
        exact(call("SUM", vec![n(1.0), one.clone()]), 1.0);
        error(call("AVERAGE", vec![one.clone()]), Div0);
        error(call("EXPAND", vec![arr(vec![vec![5.0]]), n(2.0), n(2.0), one.clone()]), Value);
        error(call("TEXTSPLIT", vec![t("h,i"), t(","), t(";"), b(false), n(0.0), one]), Value);
    }
    let value = call("REGEXEXTRACT", vec![whole(), t("[0-9]+")]).unwrap();
    text(Ok(value.clone()), "77");
    exact(call("SUM", vec![value]), 77.0);
}

/// Excel 20527 (standing fuzz sweep, dc-j9k.159, .160, .173, .174): an explicit instance with
/// delimiters all longer than the text is #VALUE!, for a one-cell array and for several delimiters.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textbefore_after_long_array_delimiters_are_value() {
    let b = |bits: u64| n(f64::from_bits(bits));
    let long = |bits: u64| arr_values(vec![vec![b(bits)]]);
    error(call("TEXTAFTER", vec![t("_3..3.c/"), long(0x3fe9_b204_8379_0b65), b(0x4014_0000_0000_0000)]), Value);
    error(
        call(
            "TEXTAFTER",
            vec![t("/,12,YY"), long(0xc0c8_e5fa_ca46_7cc2), b(0xbff0_0000_0000_0000), b(0), b(0x3fe0_0000_0000_0000)],
        ),
        Value,
    );
    let row = arr_values(vec![vec![b(0xc00e_6bb0_fba3_d478), b(0xc095_6880_894d_6220), b(0x3f36_b6c3_fd3d_1660)]]);
    error(call("TEXTBEFORE", vec![t("123"), row, b(0x4000_0000_0000_0000), b(0x3ff0_0000_0000_0000)]), Value);
    let grid = arr_values(vec![
        vec![b(0xc038_8629_0244_f1f6), b(0x3f44_6e9e_e424_432f)],
        vec![b(0x4075_5b1a_7212_ae5c), b(0xc0c2_55b1_d428_ff58)],
    ]);
    error(
        call(
            "TEXTBEFORE",
            vec![t("Hello\nWorld"), grid, b(0xc008_0000_0000_0000), b(0x3ff0_0000_0000_0000), b(0x3fe0_0000_0000_0000), calc_func::value::CalcValue::logical(true)],
        ),
        Value,
    );
}

/// Excel 16.0.20625 (Touchstone, lt2, dc-6hlvj; 1,512 probes over one to three delimiters, both
/// functions, both signs and match_end): with several delimiters an explicit instance beyond
/// len(text) - len(shortest delimiter) + 1 is #VALUE!, whatever the order of the delimiters. An
/// empty member, also a one-cell {""}, removes the bound: BEFORE answers "" for a positive instance
/// and the whole text for a negative one, AFTER the reverse.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textbefore_after_several_delimiters_bound_instance_by_the_shortest() {
    let set = |items: &[&str]| arr_values(vec![items.iter().map(|s| t(s)).collect()]);
    let text_ = || t("abcdefghij");
    for function in ["TEXTBEFORE", "TEXTAFTER"] {
        for (items, last) in [
            (&["zzz", "yyyyy"][..], 8.0),
            (&["yyyyy", "zzz"][..], 8.0),
            (&["yyyy", "zzzzzzz", "xx"][..], 9.0),
            (&["d", "zzzz"][..], 10.0),
        ] {
            for sign in [1.0, -1.0] {
                for match_end in [0.0, 1.0] {
                    let args = |instance: f64| vec![text_(), set(items), n(sign * instance), n(0.0), n(match_end), t("NF")];
                    let inside = call(function, args(last));
                    assert!(matches!(&inside, Ok(v) if v.as_error().is_none()), "{function} {items:?} {}", sign * last);
                    error(call(function, args(last + 1.0)), Value);
                }
            }
        }
        for items in [&["zz", "", "yyyyy"][..], &[""][..]] {
            for instance in [11.0, 12.0, -11.0] {
                let found = call(function, vec![text_(), set(items), n(instance), n(0.0), n(0.0), t("NF")]);
                let whole = (function == "TEXTAFTER") == (instance > 0.0);
                text(found, if whole { "abcdefghij" } else { "" });
            }
        }
    }
    // The lane intake's sweep row: three numeric delimiters, shortest 17 units, in a 22-unit text.
    let numbers = arr_values(vec![vec![
        n(f64::from_bits(0xbf89_fe62_f81e_243e)),
        n(f64::from_bits(0xbf67_b3f8_b7ae_4d3c)),
        n(f64::from_bits(0xc058_a043_7e20_3fe2)),
    ]]);
    let sweep = |instance: f64| {
        call("TEXTBEFORE", vec![t("Red riding hood's hood"), numbers.clone(), n(instance), n(0.0), n(0.1), b(false)])
    };
    text(sweep(5.0), "FALSE");
    error(sweep(10.0), Value);
}

/// Excel 20527 (standing fuzz sweep, dc-j9k.166): SEARCH of empty text in empty text is #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn search_empty_in_empty_is_value() {
    error(call("SEARCH", vec![t(""), t("")]), Value);
}

/// Excel 20527 (standing fuzz sweep, dc-j9k.198): UNICHAR(1114111) is #N/A.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unichar_last_code_point_is_na() {
    error(call("UNICHAR", vec![n(f64::from_bits(0x4130_ffff_0000_0000))]), NA);
}

/// Live Excel, bit-exact cells (dc-j9k.362): MID reads a start up to 2147483648.99; MIDB stops at the signed
/// 32-bit bound, so a start that truncates to 2147483648 or more is #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn midb_start_stops_at_the_signed_32_bit_bound() {
    text(call("MIDB", vec![t("abcd"), n(2147483647.9999995), n(1.0)]), "");
    error(call("MIDB", vec![t("abcd"), n(2147483648.0), n(1.0)]), Value);
    error(call("MIDB", vec![t("abcd"), n(2147483648.5), n(1.0)]), Value);
    text(call("MID", vec![t("abcd"), n(2147483648.5), n(1.0)]), "");
    error(call("MID", vec![t("abcd"), n(2147483649.0), n(1.0)]), Value);
}

/// Excel 16.0.20625 (dc-j9k.540-545 representatives, asked again through Touchstone): match_mode that
/// truncates outside 0 or 1 is #VALUE!, a column delimiter equal to the row delimiter splits columns
/// only, and an ignore_empty split with nothing left is #CALC!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textsplit_fuzz_representatives_540_to_545() {
    let h = |bits: u64| n(f64::from_bits(bits));
    error(call("TEXTSPLIT", vec![h(0xc010000000000000), h(0x8031fa182c40c60d), h(0x403e000000000000), h(0xc08f400000000000), h(0xc076800000000000), h(0)]), Value);
    error(call("TEXTSPLIT", vec![h(0x406bf00000000000), h(0x4340000000000000), h(0x40615fffe0000000), h(0xbfeffffffffffffe), h(0xbff7ffffffff8000)]), Value);
    error(call("TEXTSPLIT", vec![h(0xbfe8000000000000), h(0x3fe0000000000000), h(0xbfc0000000000000), missing(), h(0x405e000000000000)]), Value);
    error(call("TEXTSPLIT", vec![t(".3Y/b"), t("21bcac,3"), t("\n"), h(0xc014000000000000), h(0xc000000000000000), t("-")]), Value);
    let (rows, cols, _) = {
        let v = call("TEXTSPLIT", vec![n(0.0), n(0.0), n(0.0)]).unwrap();
        let a = v.as_array().unwrap();
        (a.shape().rows, a.shape().cols, ())
    };
    assert_eq!((rows, cols), (1, 2));
    // Nothing left after ignore_empty is #CALC! (Excel 16.0.20625: asked 5 layouts).
    error(call("TEXTSPLIT", vec![t(";;"), t(","), t(";"), n(1.0)]), Calc);
    error(call("TEXTSPLIT", vec![t(",;,"), t(","), t(";"), n(1.0)]), Calc);
    error(call("TEXTSPLIT", vec![t("x"), t("x"), t("y"), n(1.0)]), Calc);
    let kept = call("TEXTSPLIT", vec![t("a,;,b"), t(","), t(";"), n(1.0)]).unwrap();
    assert_eq!((kept.as_array().unwrap().shape().rows, kept.as_array().unwrap().shape().cols), (2, 1));
    error(call("TEXTSPLIT", vec![h(0), h(0), h(0xbffb2f31c3e0d72f), h(0x40773ef8a55fec49), h(0x3f11c8a749cd7b73), h(0xbfa63aa8e6feeb65)]), Calc);
}

/// Excel 16.0.20625 (2026-12-22, textsplit-next): TEXTSPLIT splits a text as long as a cell holds and
/// answers #VALUE! one unit further, after an error in a delimiter or ignore_empty and whatever
/// pad_with holds. A longer delimiter is accepted, and TEXTBEFORE takes a longer text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn textsplit_refuses_a_text_longer_than_a_cell_holds() {
    let long = |units: usize| {
        let text = format!("a,{}", "b".repeat(units - 2));
        calc_func::value::CalcValue::text(calc_func::value::ExcelText::from_utf16_code_units(text.encode_utf16().collect()))
    };
    let split = call("TEXTSPLIT", vec![long(32_767), t(",")]).unwrap();
    assert_eq!(split.as_array().unwrap().shape().cols, 2);
    error(call("TEXTSPLIT", vec![long(32_768), t(",")]), Value);
    error(call("TEXTSPLIT", vec![long(32_768), e(Div0)]), Div0);
    error(call("TEXTSPLIT", vec![long(32_768), t(","), e(NA)]), NA);
    error(call("TEXTSPLIT", vec![long(32_768), t(","), missing(), e(Div0)]), Div0);
    error(call("TEXTSPLIT", vec![long(32_768), t(","), missing(), missing(), missing(), e(Div0)]), Value);
    assert_eq!(call("TEXTSPLIT", vec![t("a,b"), long(32_768)]).unwrap().as_array().unwrap().shape().cols, 1);
    text(call("TEXTBEFORE", vec![long(32_768), t(",")]), "a");
}

/// dc-7fjrd: USDOLLAR (BIFF 204) answers as DOLLAR does; Excel 20625 en-ZA, gt2 bank rows:
/// `=USDOLLAR(1)` is "R1.00" and `=USDOLLAR(-1234.567,1)` is "-R1 234.6".
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn usdollar_answers_as_dollar() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::CurrentExcelHost)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    text(call_in(&env, None, None, "USDOLLAR", vec![n(1.0)]), "R1.00");
    text(call_in(&env, None, None, "USDOLLAR", vec![n(-1234.567), n(1.0)]), "-R1 234.6");
}

/// dc-0ufsf, Excel 16.0.20625 en-ZA (deep fuzz seed 1, each row confirmed alone): from
/// -2147483647 places down a negative number whose 15 digits are subnormal has no minus, as
/// zero; one whose 15-digit magnitude is below 0.01 keeps it (dc-7ofm, Excel 20527).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dollar_huge_negative_places_of_a_subnormal_fifteen_digit_value() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::CurrentExcelHost)),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (x, places) in [
        (-2.225073858507203e-308, -9007199254740990.0),
        (-2.2250738585072014e-308, -1.1517219314030583e+164),
        (-2.2250738585072014e-308, -7.515336264876266e+109),
        (-2.2250738585072014e-308, -9999999999.999998),
    ] {
        for name in ["USDOLLAR", "DOLLAR"] {
            text(call_in(&env, None, None, name, vec![n(x), n(places)]), "R0");
        }
    }
    text(call_in(&env, None, None, "DOLLAR", vec![n(-1e-300), n(-1e10)]), "-R0");
    text(call_in(&env, None, None, "DOLLAR", vec![n(-0.4), n(-1e10)]), "R0");
}

/// Excel 16.0.20625 (Touchstone env 08b9a38a9bc7, a workbook of CompatibilityVersion 2; dc-u3mch): the
/// text functions count a surrogate pair once. The same rows in the dcfl2_text capture
/// (20527, CompatibilityVersion 1) count its two units, which the tests above keep. The 32,767-unit
/// limit of a text value is unchanged: REPT of 16,384 pairs is #VALUE!, and & stops at 32,767 units
/// without keeping half a pair.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn surrogate_pairs_count_once_under_compatibility_version_2() {
    use calc_func::locale::{CalcEnvironment, DateSystem};
    let env = CalcEnvironment {
        compatibility_version: 2,
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let f = |name: &str, args: Vec<calc_func::value::CalcValue>| {
        call_in(&env, None, None, name, args).unwrap_or_else(|fault| panic!("{name}: {fault:?}"))
    };
    let emoji = || f("UNICHAR", vec![n(128512.0)]);
    let amp = |a: calc_func::value::CalcValue, b: calc_func::value::CalcValue| {
        f("CONCATENATE", vec![a, b])
    };
    let len = |v: calc_func::value::CalcValue| number(Ok(f("LEN", vec![v])));
    let e = emoji();
    // LEFT, RIGHT and MID take a whole pair, so no row builds a lone surrogate.
    assert_eq!(len(f("LEFT", vec![e.clone(), n(1.0)])), 1.0);
    assert_eq!(len(f("RIGHT", vec![e.clone(), n(1.0)])), 1.0);
    assert_eq!(f("MID", vec![e.clone(), n(1.0), n(1.0)]), e);
    assert_eq!(f("MID", vec![e.clone(), n(2.0), n(1.0)]), t(""));
    let a_e_b = amp(amp(t("a"), e.clone()), t("b"));
    assert_eq!(f("MID", vec![a_e_b.clone(), n(2.0), n(1.0)]), e);
    assert_eq!(f("MID", vec![a_e_b, n(3.0), n(1.0)]), t("b"));
    assert_eq!(len(amp(t("ab"), e.clone())), 3.0);
    assert_eq!(len(amp(e.clone(), e.clone())), 2.0);
    assert_eq!(len(amp(amp(e.clone(), e.clone()), e.clone())), 3.0);
    assert_eq!(len(amp(amp(t("a"), e.clone()), amp(t("b"), e.clone()))), 4.0);
    // LENB still counts units.
    assert_eq!(number(Ok(f("LENB", vec![amp(t("ab"), e.clone())]))), 4.0);
    // The limit: 16,383 pairs are 32,766 units.
    let big = f("REPT", vec![e.clone(), n(16383.0)]);
    assert_eq!(len(big.clone()), 16383.0);
    error(call_in(&env, None, None, "REPT", vec![e.clone(), n(16384.0)]), Value);
    assert_eq!(len(amp(big.clone(), t("a"))), 16384.0);
    assert_eq!(len(amp(big.clone(), t("ab"))), 16384.0);
    assert_eq!(number(Ok(f("LENB", vec![amp(big.clone(), t("ab"))]))), 32767.0);
    assert_eq!(len(amp(big.clone(), e.clone())), 16383.0);
    assert_eq!(len(amp(t("a"), big.clone())), 16384.0);
    assert_eq!(len(f("TEXTJOIN", vec![t(""), b(true), big, t("a")])), 16384.0);
}

/// Excel 16.0.20625 (Touchstone env 08b9a38a9bc7, dc-7lbnz): a supplementary-plane character in a number
/// format is a literal, as any other character that is not a format token.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_format_literal_supplementary_character() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    let env = CalcEnvironment {
        profile: Some(format_profile(LocaleId::CurrentExcelHost)),
        compatibility_version: 2,
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    text(call_in(&env, None, None, "TEXT", vec![n(1.5), t("\u{1F600}0")]), "\u{1F600}2");
}

/// Excel 16.0.20625.20142 uses Taiwanese names with packed calendar ID 04.
/// A preceding B2 switches years to the calendar starting in 1912.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_packed_taiwan_years_and_names() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let known = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (45000.5, "[$-40409]y yy yyyy e", "2023 2023 2023 2023"),
        (45000.5, "[$-40409]mmmm dddd", "三月 星期三"),
        (45000.5, "[$-40000]mmmm dddd", "March Wednesday"),
        (45000.5, "[$-40ceb]mmmm dddd", "March Wednesday"),
        (45000.75, "bbb[$-40404]bbb", "25662023"),
        (45000.75, "B2bbb[$-40404]bbb", "0601"),
        (45000.75, "B2[$-40404]yyyy-mm-dd", "01-03-15"),
        (45000.75, "B2mmm [$-40404]mmmm dddd", "三月 三月 星期二"),
        (45000.75, "B2mmm [$-40000]mmmm dddd", "三月 三月 الأربعاء"),
        (45000.75, "m[$-40404]m", "33"),
        (60.0, "[$-40404]B2yyyy-mm-dd", "1900-02-29"),
        (4384.0, "B2[$-40404]yyyy-mm-dd", "01-01-01"),
        (2958465.0, "B2[$-40404]yyyy-mm-dd", "8088-12-31"),
    ] {
        text(call_in(&plain, None, None, "TEXT", vec![n(number), t(code)]), expected);
        text(call_in(&known, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    text(call_in(&known, None, None, "TEXT", vec![n(45000.75), t("[$-40404]h:mm AM/PM")]), "6:00 下午");
    error(call_in(&known, None, None, "TEXT", vec![n(60.0), t("B2[$-40404]yyyy-mm-dd")]), Value);
}

/// Excel 16.0.20625.20142 uses the low locale for Gregorian calendar ID 01
/// and English date names for ID 02. Only ID 01 preserves serial 60 under B2.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_packed_gregorian_dates_and_names() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let known = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (45000.5, "[$-010407]mmm mmmm ddd dddd", "Mrz März Mi Mittwoch"),
        (45000.5, "[$-020407]mmm mmmm ddd dddd", "Mar March Wed Wednesday"),
        (45000.5, "[$-010411]g e yyyy", " 2023 2023"),
        (85721.75, "[$-010400]mmm mmmm ddd dddd", "Sept September Fri Friday"),
        (85721.75, "[$-010ceb]mmm mmmm ddd dddd", "Sept September Fri Friday"),
        (60.0, "B2[$-010409]yyyy-mm-dd", "1900-02-29"),
        (45000.75, "B2[$-010409]mmm ddd mmmm dddd", "مارس الثلاثاء مارس الثلاثاء"),
        (45000.75, "B2[$-010000]mmmm dddd", "مارس الأربعاء"),
        (45000.75, "B2[$-020409]mmm ddd mmmm dddd", "Mar Tue March Tuesday"),
    ] {
        text(call_in(&plain, None, None, "TEXT", vec![n(number), t(code)]), expected);
        text(call_in(&known, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    text(call_in(&known, None, None, "TEXT", vec![n(45000.5), t("[$-020411]h:mm AM/PM")]), "12:00 午後");
    error(call_in(&known, None, None, "TEXT", vec![n(60.0), t("B2[$-020409]yyyy-mm-dd")]), Value);
}

/// Excel 16.0.20625.20142 selects fixed regional names for Gregorian IDs 09
/// through 0C. IDs 0D and 15 retain host names and reject a leading B2.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_regional_packed_gregorian_dates() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let known = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (45000.5, "[$-090000]mmmm dddd", "mars mercredi"),
        (45000.5, "[$-0a0409]mmmm dddd", "آذار الأربعاء"),
        (45000.5, "[$-0b0409]mmmm dddd", "مارس الأربعاء"),
        (45000.5, "B2[$-090409]ddd mmm dddd", "mer. mars mardi"),
        (45000.5, "[$-090409]B2ddd mmm dddd", "mer. mars mercredi"),
        (44938.75, "B2[$-0c0409]mmm mmmm mmmmm ddd dddd", "جانفييه جانفييه ج الأحد الأحد"),
        (0.0, "[$-090000]yyyy-mm-dd", "1900-01-01"),
        (60.0, "[$-0d0401]yyyy-mm-dd", "1900-02-29"),
        (60.0, "[$-150409]B2yyyy-mm-dd", "1900-02-29"),
    ] {
        text(call_in(&plain, None, None, "TEXT", vec![n(number), t(code)]), expected);
        text(call_in(&known, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    for (number, code) in [
        (60.0, "[$-090409]yyyy-mm-dd"),
        (45000.5, "B2[$-0d0409]yyyy-mm-dd"),
        (45000.5, "B2[$-150409]hhhh:mm"),
    ] {
        error(call_in(&known, None, None, "TEXT", vec![n(number), t(code)]), Value);
    }
    text(call_in(&known, None, None, "TEXT", vec![n(60.0), t("B2[$-150409][h]")]), "1440");
}

/// Excel 16.0.20625.20142 converts packed calendar ID 10 to the Saka
/// calendar, using the start of the corresponding Gregorian spring.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_renders_packed_saka_dates_and_era_fields() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let plain = CalcEnvironment::dates(DateSystem::System1900);
    let known = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..plain.clone()
    };
    for (number, code, expected) in [
        (45000.5, "[$-100409]yyyy-mm-dd", "1944-12-24"),
        (0.0, "[$-100409]yyyy-mm-dd", "1821-10-11"),
        (45372.0, "[$-100409]yyyy-mm-dd", "1946-01-01"),
        (45000.5, "[$-100439]mmmm dddd", "फल्गुण बुधवार"),
        (45000.5, "[$-100409]mmmm dddd", "Phalguna Budhavara"),
        (45000.5, "B2[$-100409]mmm mmmm ddd dddd", "फल्गुण फल्गुण शनिवार शनिवार"),
        (45000.5, "B2[$-100000]mmmm dddd", "फल्गुण الأربعاء"),
        (45000.5, "[$-100411]yy g yy", "44  1944"),
        (45000.5, "[$-090411]yy g yy", "23  2023"),
        (45000.5, "[$-050411]yy g yy", "56  2023"),
    ] {
        text(call_in(&plain, None, None, "TEXT", vec![n(number), t(code)]), expected);
        text(call_in(&known, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
    error(call_in(&known, None, None, "TEXT", vec![n(60.0), t("[$-100409]yyyy-mm-dd")]), Value);
}

/// Excel 16.0.20625.20142 writes the packed decimal digits in date fields.
/// Named month and weekday text and quoted digits keep their original spelling.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_packed_decimal_digits_in_date_fields() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (f64::from_bits(0x40e5_fa11_61f9_f01c), "[$-82000411]dddd mmmm yyyy \"L123\"", "木曜日 3月 ٢٠٢٣ L123"),
        (f64::from_bits(0x40e5_fa11_61f9_f01c), "[$-9030411]ggge yyyy mm dd \"L123\"", "令和௫ 0௫ 0௩ ௨௩ L123"),
        (f64::from_bits(0x3ffa_0000_0000_0000), "[$-91010409][h]:mm:ss.000 \"L123\"", "፫፱:00:00.000 L123"),
        (f64::from_bits(0x40e5_fa11_61f9_f01c), "[$-d07041e]yyyy-mm-dd bbbb \"L123\"", "๒๕๖๖-๐๓-๒๓ ๒๕๖๖ L123"),
        (f64::from_bits(0x40e5_fa11_61f9_f01c), "B2[$-13170409]ddd mmm yyyy h:mm AM/PM \"L123\"", "AlKhamis رمضان ᠑᠔᠔᠔ ᠑:᠐᠒ PM L123"),
        (f64::from_bits(0x40e5_fa11_61f9_f01c), "[$-ff000411]dddd mmmm yyyy \"L123\"", "木曜日 3月 2023 L123"),
        (f64::from_bits(0x40e5_fa11_61f9_f01c), "yyyy-mm-dd hh:mm:ss.000[$-2010409]", "٢٠٢٣-٠٣-٢٣ ١٣:٠٢:١٣.٣٤٤"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
        assert_eq!(calc_func::cell_text(env.profile.as_ref().unwrap(), DateSystem::System1900, &n(number), code).unwrap(), expected);
    }
}

/// Excel 16.0.20625.20142 uses the packed decimal style from the first
/// section for generated fields across the format code.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_first_sections_packed_digits_in_numeric_fields() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (9876543.321, "[$-2000409]#,##0.000", "٩,٨٧٦,٥٤٣.٣٢١"),
        (5.25, "[$-2000409]12.30", "12٥.3٣"),
        (5.25, "[$-2000409]0\"12\"0.0\"4\"0", "٠12٥.٢4٥"),
        (12345.0, "[$-2000409]0.00E+05 \"X123\"", "١.٢٣E+٤5 X123"),
        (1234.5, "[$-2010409]General", "١٢٣٤.٥"),
        (-1234.125, "[$-2000409]0.0;[$-3000409]0.00;[$-4000409]0.000", "١٢٣٤.١٣"),
        (-1234.125, "0.0;[$-2000409]0.00;0.000", "1234.13"),
        (45008.0, "[<1][$-2000409]0.0;[>=1]yyyy-mm-dd", "٢٠٢٣-٠٣-٢٣"),
        (45008.0, "[<1]0.0;[>=1][$-2000409]yyyy-mm-dd", "2023-03-23"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
        assert_eq!(calc_func::cell_text(env.profile.as_ref().unwrap(), DateSystem::System1900, &n(number), code).unwrap(), expected);
    }
}

/// Excel 16.0.20625.20142 applies packed decimal digits to fraction
/// fields, including fixed denominators and generated padding zeros.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_packed_digits_in_fraction_fields() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (12.375, "[$-2000409]# 0/16", "١٢ ٦/١٦"),
        (2134.375, "[$-2000409]#,##0 ??/?? \"X24\"", "٢,١٣٤  ٣/٨  X24"),
        (0.5, "[$-2000409]0/2\" 33\"0", "١/٢ 33٠"),
        (5.5, "[$-2000409]# 0/2\" 33\"8", "٥ ٤/٢ 338"),
        (0.625, "[$-2000409]0/16\\2", "١٠/١٦2"),
        (0.0, "[$-2000409]0 0/16\" 02\"", "٠ ٠/١٦ 02"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
        assert_eq!(calc_func::cell_text(env.profile.as_ref().unwrap(), DateSystem::System1900, &n(number), code).unwrap(), expected);
    }
}

/// Excel 16.0.20625.20142 takes the name locale and calendar from the
/// first section. The active section supplies the tag position for year fields.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_first_sections_locale_and_active_calendar_position() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (code, expected) in [
        ("[<1][$-0407]0.0;[>=1][$-0411]dddd mmmm yyyy", "Donnerstag März 2023"),
        ("[<1]0.0;[>=1][$-170409]yyyy-mm-dd", "2023-03-23"),
        ("[<1][$-9030411]0.0;[>=1]dddd mmmm yyyy", "木曜日 3月 0௫"),
        ("[<1]0.0[$-050412];[>=1]yyyy [$-0411]yyyy mm dddd mmmm", "2023 4356 03 목요일 3월"),
        ("[<1]0.0[$-050412];[>=1]B2yyyy [$-0411]yyyy mm dddd mmmm", "4356 6689 03 목요일 3월"),
        ("[<1]0.0[$-050412];[>=1]B2yyyy yyyy mm dddd mmmm", "4356 4356 03 목요일 3월"),
        ("[<1]0.0[$-0407];[>=1][$-0411]B2yyyy yyyy mm dddd mmmm", "2023 2023 03 Donnerstag März"),
    ] {
        let value = n(45008.0);
        text(call_in(&env, None, None, "TEXT", vec![value.clone(), t(code)]), expected);
        assert_eq!(calc_func::cell_text(env.profile.as_ref().unwrap(), DateSystem::System1900, &value, code).unwrap(), expected);
    }
}

/// Excel 16.0.20625.20142 writes East Asian digits in explicit numeric
/// fields and spells the integer part of a fixed-notation General value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_packed_east_asian_numbering() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (1_234_567_890.0, "[$-1b000409]General", "十二億三千四百五十六万七千八百九十"),
        (100_000_101.0, "[$-1e000409]General", "一亿○一百○一"),
        (1_000_001_001.0, "[$-1f000409]General", "壹拾亿壹仟零壹"),
        (1_234_567_890.0, "[$-22000409]0.000E+00", "壹.貳參伍E+零玖"),
        (12.375, "[$-9b000409]# 0/16", "一二 六/一六"),
        (-1234.125, "[$-27000409]0.000;\"(21)\"0.000", "(21)일이삼사.일이오"),
        (45008.0, "[$-20000409]yyyy-mm-dd", "２０２３-０３-２３"),
    ] {
        let value = n(number);
        text(call_in(&env, None, None, "TEXT", vec![value.clone(), t(code)]), expected);
        assert_eq!(calc_func::cell_text(env.profile.as_ref().unwrap(), DateSystem::System1900, &value, code).unwrap(), expected);
    }
}

/// Excel 16.0.20625.20142 splits the fractional day before converting
/// its remaining fractional second to the display precision.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_splits_fractional_day_at_each_time_unit() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (f64::from_bits(0x3fd8_2be6_35da_d525), "[$-170401][h]:mm:ss", "9:03:51"),
        (f64::from_bits(0x3fe5_50e9_0452_d489), "yyyy-mm-dd HH:mm:ss.0", "1900-01-00 15:59:13.3"),
        (f64::from_bits(0x3fee_6239_504b_f924), "[h]:mm:ss.00", "22:47:15.95"),
        (f64::from_bits(0x3fec_8c31_8a55_214b), "yyyy-mm-dd HH:mm:ss.000", "1900-01-00 21:24:38.603"),
    ] {
        text(call_in(&env, None, None, "TEXT", vec![n(number), t(code)]), expected);
    }
}

/// Excel 16.0.20625.20142 uses positional East Asian digits in short
/// date fields and elapsed time, with different leading-one rules for each.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_uses_packed_east_asian_date_and_elapsed_units() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (45008.0, "[$-1b000409]yy-m-d", "二十三-三-二十三"),
        (45008.0, "[$-1b000409]yyyy-mm-dd", "二〇二三-〇三-二十三"),
        (f64::from_bits(0x3fe1_8ec0_d0be_8a34), "[$-1b000409]hh:mm:ss.000", "十三:十:〇五.六〇〇"),
        (10.0 / 24.0, "[$-1e000409][hhh]", "○一十"),
        (100_000_000.0, "[$-1b000409][s]", "八兆六千四百億"),
        (1_000_000_000_000.5, "[$-1b000409][s]", "八六四〇〇兆四万三千二百"),
        (f64::from_bits(0x40e8_3c40_0000_0000), "[$-1b030411]ggge yyyy yy y m mm d dd", "令和十七 十七 十七 十七 十一 十一 二十一 二十一"),
        (f64::from_bits(0x40e8_3c40_0000_0000), "[$-1b07041e]yyyy yy y bbbb m mm d dd", "二五七八 三十五 三十五 二五七八 十一 十一 二十一 二十一"),
    ] {
        let value = n(number);
        text(call_in(&env, None, None, "TEXT", vec![value.clone(), t(code)]), expected);
        assert_eq!(calc_func::cell_text(env.profile.as_ref().unwrap(), DateSystem::System1900, &value, code).unwrap(), expected);
    }
}

/// Excel 16.0.20625.20142 writes large elapsed fields beyond a signed
/// integer's range and rejects a plain TEXT output longer than 255 units.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_writes_large_elapsed_fields_without_saturating() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};

    let env = CalcEnvironment {
        profile: format_profile(LocaleId::EnZa).with_separators(".", ","),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    for (number, code, expected) in [
        (1e20, "[s]", "8640000000000000000000000"),
        (-1e20, "[h]", "-2400000000000000000000"),
        (123456789012345.5, "[m]", "177777776177778000"),
        (1e20, "[$-1b000409][s]", "八六四〇〇〇〇〇〇〇〇〇〇兆"),
    ] {
        let value = n(number);
        text(call_in(&env, None, None, "TEXT", vec![value.clone(), t(code)]), expected);
        assert_eq!(calc_func::cell_text(env.profile.as_ref().unwrap(), DateSystem::System1900, &value, code).unwrap(), expected);
    }
    error(call_in(&env, None, None, "TEXT", vec![n(1e300), t("[s]")]), Value);
}

/// Without regional settings a literal letter is refused: it may be the currency symbol in
/// another case, as "r" is on Excel's en-ZA host (Excel 16.0.20625, sweep280
/// numbers/TEXT-currency.txt: TEXT(5,"0r") is 5R, TEXT(5,"0\r") 5r, TEXT(5,"[$r]0") r5). An
/// escaped letter, a currency tag's symbol and a text too long for any symbol are settled.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_letters_need_the_currency() {
    use calc_func::locale::{CalcEnvironment, DateSystem, LocaleId, format_profile};
    use calc_func::value::{CalcValue, NumericMode};
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let env = CalcEnvironment::dates(DateSystem::System1900);
    let host = CalcEnvironment { profile: format_profile(LocaleId::EnZa).with_separators(".", ","), ..env.clone() };
    let target = catalogue().resolve_surface(Notation::Call, "TEXT").unwrap();
    let mut ask = |environment: &CalcEnvironment, value: CalcValue, code: &str| {
        let mut services = EvalServices::new(&NumericMode::Fast)
            .with_environment(environment)
            .with_number_separators(".", ",");
        invoke(target, &mut Given(vec![value, t(code)]), &mut services, &mut FunctionCallScratch::new())
    };
    for (code, excel) in [("0r", "5R"), ("0\"r\"", "5R"), ("r0", "R5"), ("0x", "5x")] {
        text(ask(&host, n(5.0), code), excel);
        refused(ask(&env, n(5.0), code));
    }
    for (code, excel) in [("0\\r", "5r"), ("[$r]0", "r5"), ("0", "5")] {
        text(ask(&host, n(5.0), code), excel);
        text(ask(&env, n(5.0), code), excel);
    }
    error(ask(&env, t(&"a".repeat(250)), "@\"123456\""), Value);
    error(ask(&env, t(&"a".repeat(250)), "@\"ab\"ab"), Value);
}

/// VALUETOTEXT and ARRAYTOTEXT write at most 32,767 UTF-16 units and are #CALC! past them
/// (Excel 16.0.20625, sweep280 numbers/VALUETOTEXT-long.txt).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn value_text_is_calc_past_the_text_limit() {
    let len = |result: Result<calc_func::value::CalcValue, _>| {
        result.expect("an answer").as_text().map(|text| text.len_utf16_code_units())
    };
    assert_eq!(len(call("VALUETOTEXT", vec![t(&"a".repeat(32765)), n(1.0)])), Some(32767));
    assert_eq!(len(call("VALUETOTEXT", vec![t(&"a".repeat(32767))])), Some(32767));
    error(call("VALUETOTEXT", vec![t(&"a".repeat(32766)), n(1.0)]), Calc);
    error(call("VALUETOTEXT", vec![t(&"\"".repeat(16383)), n(1.0)]), Calc);
    assert_eq!(len(call("VALUETOTEXT", vec![t(&"\"".repeat(16382)), n(1.0)])), Some(32766));
    let pair = |n: usize| arr_values(vec![vec![t(&format!("a{}", "a".repeat(n))), t(&format!("b{}", "a".repeat(n)))]]);
    assert_eq!(len(call("ARRAYTOTEXT", vec![pair(16380)])), Some(32764));
    error(call("ARRAYTOTEXT", vec![pair(16382)]), Calc);
    error(call("ARRAYTOTEXT", vec![pair(16381), n(1.0)]), Calc);
    error(call("ARRAYTOTEXT", vec![t(&"a".repeat(32766)), n(1.0)]), Calc);
    assert_eq!(len(call("ARRAYTOTEXT", vec![t(&"a".repeat(32767))])), Some(32767));
    // The errors that came with spills stand in quotes in the strict text (16.0.20729, engine cases ms-numtxt-*).
    let errors = || arr_values(vec![vec![e(NA), e(Calc), e(Spill)]]);
    assert_eq!(call("ARRAYTOTEXT", vec![errors(), n(1.0)]).unwrap(), t("{#N/A,\"#CALC!\",\"#SPILL!\"}"));
    assert_eq!(call("ARRAYTOTEXT", vec![errors()]).unwrap(), t("#N/A, #CALC!, #SPILL!"));
}

/// ENCODEURL reads what a cell holds, and its result is shorter than a cell's text (Excel
/// 16.0.20625, sweep280 cfr2 S26: `ENCODEURL(REGEXREPLACE("a"&C4&REPT("b",20000),"b","bb"))` with
/// C4 a U+0000 is #VALUE!, `LEN(ENCODEURL(REPT("a",32764)&" "))` is #VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn encodeurl_reads_a_cell_and_returns_less_than_a_cell() {
    // A computed text longer than a cell holds, as REGEXREPLACE builds one (t cuts its text to
    // 32,767 units).
    let mut units = vec![0x61, 0];
    units.extend(vec![0x62; 40000]);
    let long = calc_value::CalcValue::text(calc_value::ExcelText::from_utf16_code_units(units));
    error(call("ENCODEURL", vec![long]), Value);
    error(call("ENCODEURL", vec![t(&format!("{} ", "a".repeat(32764)))]), Value);
    text(call("ENCODEURL", vec![t("a\u{0}b")]), "a");
}

/// Excel 16.0.20625, 2026-12-20 (sweep280 text/round17 lt1 and rp1; cfr2 S25): LEFT, RIGHT, LEFTB,
/// RIGHTB and MIDB give #VALUE! for a piece longer than 32,767 UTF-16 units, MID does not.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn side_pieces_past_the_text_limit_are_value() {
    let units = |result: Result<calc_value::CalcValue, _>| match result {
        Ok(value) => value.as_text().map(|text| text.len_utf16_code_units()),
        Err(fault) => panic!("{fault:?}"),
    };
    // A text longer than a cell holds, as REGEXREPLACE builds one (t cuts its text to 32,767 units).
    let long = calc_value::CalcValue::text(calc_value::ExcelText::from_utf16_code_units(vec![
        0x61; 40000
    ]));
    assert_eq!(units(call("LEFT", vec![long.clone(), n(32767.0)])), Some(32767));
    error(call("LEFT", vec![long.clone(), n(32768.0)]), Value);
    error(call("LEFT", vec![long.clone(), n(35000.0)]), Value);
    error(call("RIGHT", vec![long.clone(), n(35000.0)]), Value);
    assert_eq!(units(call("RIGHT", vec![long.clone(), n(32767.0)])), Some(32767));
    error(call("LEFTB", vec![long.clone(), n(32768.0)]), Value);
    error(call("RIGHTB", vec![long.clone(), n(32768.0)]), Value);
    assert_eq!(units(call("MID", vec![long.clone(), n(1.0), n(40000.0)])), Some(40000));
    error(call("MIDB", vec![long.clone(), n(5000.0), n(32768.0)]), Value);
    assert_eq!(units(call("MIDB", vec![long.clone(), n(39000.0), n(32768.0)])), Some(1001));
    assert_eq!(units(call("LEFT", vec![t(&"a".repeat(32767)), n(40000.0)])), Some(32767));
}

/// Paths as Excel reads them (16.0.20729, docs/reviews/smart-fuzzer/: xml-any-tag, xml-later-value,
/// xml-numeric-filter, xml-attributes, xml-language, xml-code-position and xml-timestamp).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn filterxml_compares_and_orders_as_excel() {
    let grid = |result: Result<calc_func::value::CalcValue, _>, expected: &[f64]| {
        assert_eq!(result.expect("an answer"), arr(expected.iter().map(|&v| vec![v]).collect()));
    };
    let filter = |xml: &str, path: &str| call("FILTERXML", vec![t(xml), t(path)]);
    let tags = "<r><o p='10'><x>A</x><x>B</x></o><o p='20'><x>B</x></o></r>";
    grid(filter(tags, "//o[x!='A']/@p"), &[10.0, 20.0]);
    exact(filter(tags, "//o[not(x='A')]/@p"), 20.0);
    exact(filter(tags, "//o[x='A']/@p"), 10.0);
    error(filter("<o>1</o>", "/o[x!='A']"), Value);
    let quantities = "<r><o p='10'><x>1</x><x>5</x></o><o p='20'><x>6</x></o></r>";
    grid(filter(quantities, "//o[x>3]/@p"), &[10.0, 20.0]);
    grid(filter(quantities, "//o[3<x]/@p"), &[10.0, 20.0]);
    exact(filter(quantities, "//o[x=5]/@p"), 10.0);
    exact(filter(quantities, "//o[x[1]>3]/@p"), 20.0);
    exact(filter("<r><x>+2</x><x>3</x></r>", "//x[.>0]"), 3.0);
    exact(filter("<r><x>2E1</x><x>3</x></r>", "//x[number(.)>0]"), 3.0);
    error(filter("<x>+2</x>", "//x[.>0]"), Value);
    grid(filter("<x a='1' b='2'/>", "//@*"), &[1.0, 2.0]);
    let sales = "<sales><i amount='45' id='12'/><i amount='75' id='34'/></sales>";
    grid(filter(sales, "//i/@id | //i/@amount"), &[45.0, 12.0, 75.0, 34.0]);
    exact(filter("<x xml:lang='en'>5</x>", "/x[lang('en')]"), 5.0);
    let names = "<p xml:lang='en-GB'><n>1</n><n xml:lang='fr'>2</n></p>";
    exact(filter(names, "//n[lang('en')]"), 1.0);
    exact(filter(names, "//n[lang('fr')]"), 2.0);
    let codes = "<r><i n='3' s='\u{1F600}A'/><i n='5' s='XA'/></r>";
    exact(filter(codes, "//i[substring(@s,2)='A']/@n"), 5.0);
    exact(filter(codes, "//i[substring(@s,3)='A']/@n"), 3.0);
    grid(filter(codes, "//i[string-length(@s)=2]/@n"), &[3.0, 5.0]);
}

/// Text from anywhere as FILTERXML's document and path: `#VALUE!` or a refusal, never a stop of the program.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn filterxml_takes_any_document_and_path() {
    let filter = |xml: &str, path: &str| call("FILTERXML", vec![t(xml), t(path)]);
    for xml in ["<a b=é>", "<a b=é/>", "<a b=\u{1F600}x\u{1F600}/>", "<a b=>", "<a b=", "<a b='"] {
        error(filter(xml, "//a"), Value);
    }
    // Characters of the private area, which the reader marks texts with, are characters as others are.
    let same = |a: &str, read: &str| filter(&format!("<r><a>{a}</a><b>1</b></r>"), &format!("//b[../a=\"{read}\"]"));
    exact(same("\u{e000}0\u{e001}&amp;", "\u{e000}0\u{e001}&"), 1.0);
    exact(same("\u{e000}0\u{e001}C<![CDATA[ x ]]>\u{e000}1\u{e001}", "\u{e000}0\u{e001}C x \u{e000}1\u{e001}"), 1.0);
    // A long run of them no longer lengthens each mark.
    let marks = format!("<r><!--{}-->{}</r>", "\u{e000}".repeat(16_000), "<a>1</a>&amp;".repeat(1_200));
    error(filter(&marks, "//b"), Value);
    let deep = |depth: usize| format!("{}1{}", "<a>".repeat(depth), "</a>".repeat(depth));
    exact(filter(&deep(256), "//a[text()]"), 1.0);
    refused(filter(&deep(257), "//a[text()]"));
    refused(filter(&deep(4_600), "//a[.=1]"));
    let bracketed = |depth: usize| format!("//a[{}1{}]", "(".repeat(depth), ")".repeat(depth));
    exact(filter("<a>1</a>", &bracketed(60)), 1.0);
    refused(filter("<a>1</a>", &bracketed(10_000)));
    exact(filter("<a>1</a>", &format!("//a[1{}]", "+0".repeat(500))), 1.0);
    refused(filter("<a>1</a>", &format!("//a[1{}]", "+0".repeat(10_000))));
    refused(filter("<a>1</a>", &format!("//a[{}1]", "-".repeat(20_000))));
}
