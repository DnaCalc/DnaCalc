use super::PatternError::{Invalid, TooLong, Unsupported};
use super::*;

fn all(text: &str, pattern: &str) -> Result<Vec<String>, PatternError> {
    let found = regex_matches(text, pattern, true, false)?;
    Ok(found.found.iter().map(|m| found.chars[m.whole.0..m.whole.1].iter().collect()).collect())
}

fn first(text: &str, pattern: &str) -> Result<Option<String>, PatternError> {
    let found = regex_matches(text, pattern, true, true)?;
    Ok(found.found.first().map(|m| found.chars[m.whole.0..m.whole.1].iter().collect()))
}

fn texts(items: &[&str]) -> Result<Vec<String>, PatternError> {
    Ok(items.iter().map(|s| s.to_string()).collect())
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regex_basics_match_in_pcre2_order() {
    assert_eq!(all("ab12cd345", "[0-9]+"), texts(&["12", "345"]));
    // Alternation reads in order (Excel 16.0.20527, dc-zmk.12: REGEXEXTRACT("ab","(a|ab)") is "a").
    assert_eq!(regex_matches("ab", "(a|ab)", true, true).unwrap().found[0].whole, (0, 1));
    assert_eq!(regex_matches("abc", "^a", true, true).unwrap().found[0].whole, (0, 1));
    assert_eq!(regex_matches("bab", "^a", true, true).unwrap().found, []);
    // Excel 16.0.20527: REGEXTEST("","^$") is TRUE (the jnt oracle, jnt_text_formats).
    assert_eq!(regex_matches("", "^$", true, true).unwrap().found[0].whole, (0, 0));
    assert_eq!(regex_matches("ab", "b$", true, false).unwrap().found[0].whole, (1, 2));
    // `$` before a final newline (Excel 16.0.20625: REGEXEXTRACT("ab\n","b$") is "b").
    assert_eq!(regex_matches("ab\n", "b$", true, true).unwrap().found[0].whole, (1, 2));
    // An unclosed class does not compile: #VALUE! (REGEXTEST("hello","[") in Excel).
    assert_eq!(regex_matches("hello", "[", true, true), Err(Invalid));
    assert_eq!(regex_matches("hello", "a[bc", true, true), Err(Invalid));
    assert_eq!(regex_matches("hello", "[^", true, true), Err(Invalid));
    assert!(regex_matches("ABC", "b", false, true).unwrap().found.len() == 1);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_unbalanced_group_does_not_compile() {
    assert_eq!(regex_matches("a", "(", true, true), Err(Invalid));
    assert_eq!(regex_matches("a", "a)", true, true), Err(Invalid));
    assert!(regex_matches("a", "(a)", true, true).is_ok());
}

/// Excel 16.0.20625 through Touchstone (lane fxc1, 2026-12-11, dc-mnvil): every match as PCRE2's
/// global loop finds them, Excel's CR LF steps and the UTF-16 step into a pair.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn all_matches_retry_an_empty_match_and_step_as_excel() {
    assert_eq!(all("ab", ".*?"), texts(&["", "a", "", "b", ""]));
    assert_eq!(all("aab", "a*?"), texts(&["", "a", "", "a", "", ""]));
    assert_eq!(all("ab", "a*"), texts(&["a", "", ""]));
    assert_eq!(all("a\u{1F600}b", ".*?"), texts(&["", "a", "", "\u{1F600}", "", "b", ""]));
    // A step onto the second unit of a surrogate pair is #VALUE! (Invalid).
    assert_eq!(all("a\u{1F600}b", "a*"), Err(Invalid));
    assert_eq!(all("\u{1F600}", ""), Err(Invalid));
    // The CR LF step reads one unit late; before the text it reads the length unit.
    assert_eq!(all("a\r\nb", "x*").map(|m| m.len()), Ok(4));
    assert_eq!(all("a\r\nb", "b*?"), texts(&["", "", "", ""]));
    assert_eq!(all("\r\n", "x*").map(|m| m.len()), Ok(3));
    assert_eq!(all("ab\r\n", "x*").map(|m| m.len()), Ok(5));
    assert_eq!(all("\nbbbbbbbbbbbb", "x*").map(|m| m.len()), Ok(13));
    assert_eq!(all("\nbbbbbbbbbbb", "x*").map(|m| m.len()), Ok(13));
    // PCRE2's bump-along passes over the LF of a CR LF.
    assert_eq!(all("c\r\n_", "\\B").map(|m| m.len()), Ok(0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn long_texts_match_without_deep_recursion() {
    let long = "a".repeat(32_767);
    assert_eq!(first(&long, "a*").map(|m| m.map(|m| m.len())), Ok(Some(32_767)));
    assert_eq!(first(&long, "(a|b)*").map(|m| m.map(|m| m.len())), Ok(Some(32_767)));
    assert_eq!(first(&long, "(?:ab|a)*$").map(|m| m.map(|m| m.len())), Ok(Some(32_767)));
    assert_eq!(first(&long, ".*?$").map(|m| m.map(|m| m.len())), Ok(Some(32_767)));
    assert_eq!(first(&format!("{long}b"), "a*b").map(|m| m.map(|m| m.len())), Ok(Some(32_768)));
    let _ = Unsupported;
}

/// A subroutine call costs what it changes, not the whole capture list: 32,767 nested calls end in
/// a few steps a level, and with 900 more groups PCRE2's heap allowance ends the match early
/// (Excel 16.0.20625, 2026-12-17, text/r4/heap.txt: REGEXTEST(REPT("a",32767),"^(a(?1)?)$") is
/// TRUE, with &REPT("()",900) #VALUE!, from 1,000 characters on).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn deep_calls_end_within_a_step_budget() {
    let text: Vec<char> = "a".repeat(32_767).chars().collect();
    let budget = 40 * text.len();
    let plain = parse_regex_pattern("^(a(?1)?)$", true).unwrap();
    assert_eq!(find_within(&plain.program, &text, Some(1), budget).map(|found| found[0].whole), Ok((0, 32_767)));
    let wide = parse_regex_pattern(&format!("^(a(?1)?)${}", "()".repeat(900)), true).unwrap();
    assert_eq!(find_within(&wide.program, &text, Some(1), budget).map(|found| found.len()), Err(Invalid));
    let short: Vec<char> = "a".repeat(100).chars().collect();
    assert_eq!(find_within(&wide.program, &short, Some(1), budget).map(|found| found.len()), Ok(1));
}

/// PCRE2's frames: 136 bytes and 16 a group each, 32,000 KiB in all (Excel 16.0.20625,
/// text/r4/heap2.txt, heap3.txt and frames.txt).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_heap_allowance_holds_excels_frames() {
    let test = |n: usize, groups: usize| {
        let text = "a".repeat(n);
        regex_matches(&text, &format!("{}{}", "a?".repeat(n), "()".repeat(groups)), true, true).map(|found| found.found.len())
    };
    assert_eq!(test(12_769, 150), Ok(1));
    assert_eq!(test(12_770, 150), Err(Invalid));
    assert_eq!(test(4_611, 400), Ok(1));
    assert_eq!(test(4_612, 400), Err(Invalid));
    assert_eq!(test(1_028, 1_000), Ok(1));
    assert_eq!(test(1_029, 1_000), Err(Invalid));
    let groups = |n: usize| regex_matches("a", &format!("(a){}", "()".repeat(n)), true, true).map(|found| found.found.len());
    assert_eq!(groups(1_424), Ok(1));
    assert_eq!(groups(1_425), Err(Invalid));
    // The match limit: "^.*.*=" makes about n squared over 2 calls.
    let calls = |n: usize| regex_matches(&format!("={}", "a".repeat(n)), "^.*.*=", true, true).map(|found| found.found.len());
    assert_eq!(calls(1_411), Ok(1));
    assert_eq!(calls(1_412), Err(Invalid));
}

/// Whatever is typed as a pattern or replacement gives matches, `#VALUE!` or a refusal, never a
/// panic, which would stop the whole calculation. `REGEX_FUZZ` sets how many to try (20,000).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn random_patterns_and_replacements_never_panic() {
    const PIECES: &[&str] = &[
        "a", "b", "A", "1", "é", "\u{1F600}", "\r", "\n", " ", "#", "-", ",", "=", "!", ":", "<", ">", "'", "_", "&", "~",
        ".", "^", "$", "|", "(", ")", "(", ")", "[", "]", "[^", "{", "}", "*", "+", "?", "*?", "++", "{2}", "{1,3}", "{,2}", "{0}",
        "(?:", "(?=", "(?!", "(?<=", "(?<!", "(?>", "(?|", "(?<n>", "(?'m'", "(?i)", "(?x)", "(?^", "(?-s", "(?s:", "(?R)", "(?1)", "(?+1)",
        "(?-1)", "(?&n)", "(?P>n)", "(?P=n)", "(?(1)", "(?(<n>)", "(?(?=", "(?(DEFINE)", "(?(R", "(?#", "(?C1)", "(*ACCEPT)", "(*FAIL)",
        "(*COMMIT)", "(*SKIP)", "(*SKIP:m)", "(*MARK:m)", "(*PRUNE)", "(*THEN)", "(*UTF)", "(*ANY)", "(*LF)", "(*LIMIT_MATCH=9)", "(*atomic:",
        "(*scs:(1)", "(*sr:", "(*napla:", "\\", "\\d", "\\W", "\\s", "\\h", "\\R", "\\X", "\\N", "\\b", "\\B", "\\A", "\\z", "\\Z", "\\G", "\\K",
        "\\Q", "\\E", "\\1", "\\2", "\\g{-1}", "\\g<1>", "\\k<n>", "\\x41", "\\x{", "\\x{d800}", "\\x{10ffff}", "\\o{101}", "\\0", "\\377",
        "\\cA", "\\p{L}", "\\P{^Lu}", "\\p{Greek}", "\\p{bidi_class:", "\\pN", "\\N{U+41}", "[:alpha:]", "[:^digit:]", "[[:<:]]", "a-z", "&&",
        "$0", "$1", "${1}", "${n:+a:b}", "${2:-x}", "\\U", "\\L", "\\u", "$*MARK", "$",
    ];
    let count = std::env::var("REGEX_FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(20_000_u64);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for _ in 0..count {
        let mut text = || (0..1 + next(9)).map(|_| PIECES[next(PIECES.len())]).collect::<String>();
        let (pattern, replacement) = (text(), text());
        let subject = "aAb1 é\u{1F600}\r\nab-ab";
        let outcome = std::panic::catch_unwind(|| {
            for case_sensitive in [true, false] {
                let chars: Vec<char> = subject.chars().collect();
                let parsed = parse_regex_pattern(&pattern, case_sensitive)?;
                let _ = find_within(&parsed.program, &chars, None, 20_000);
            }
            let _ = parse_replacement(&replacement);
            Ok::<(), PatternError>(())
        });
        assert!(outcome.is_ok(), "{pattern:?} with {replacement:?} panicked");
    }
}

/// An iteration that matches nothing ends the repeat once the least number is reached, as in PCRE2 10.45; a multiline
/// `^` stands after a newline that ends the text, as it does not in PCRE2 without PCRE2_ALT_CIRCUMFLEX (Excel
/// 16.0.20729, 2 January 2027, functions-regex-pcre2-oddities-2).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_empty_iteration_ends_a_repeat_and_a_line_starts_at_the_end() {
    assert_eq!(first("a", "(\\1a|)+"), Ok(Some(String::new())));
    assert_eq!(first("aa", "((?(1)a))+"), Ok(Some(String::new())));
    assert_eq!(first("aa", "((?(1)a)){2}"), Ok(Some("a".to_string())));
    assert_eq!(all("a\n", "(?m)^"), texts(&["", ""]));
    assert_eq!(first("a\n", "(?m)a\n^"), texts(&["a\n"]).map(|found| found.into_iter().next()));
    assert_eq!(first("\n", "(?m)(?!^)"), Ok(None));
}

/// Where a shortcut of PCRE2's misses a match, Excel misses it too (16.0.20729, 2 January 2027,
/// functions-regex-pcre2-oddities, -2; the last three as PCRE2 10.45 answers).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_match_that_pcre2_misses_is_missed() {
    let found = |text: &str, pattern: &str| first(text, pattern).map(|found| found.is_some());
    for (text, pattern) in [
        ("c", "c*(a)?+c"),
        ("c", "c*(?:a)?+c"),
        ("a", "a*(?>|c)a"),
        ("ab", "(a{2}|b\\1*|ac$)"),
        ("b", "(a|\\1{0,2}?)."),
        ("a", "(.*(?1)a)aa"),
        ("aabbcb", "a(\\w(?1)?+)b"),
        ("bA", "(a|^b){0}A"),
        ("ac", "(|^){0}(c)"),
        ("bb", "b+($)?+b"),
        ("a", "(a*)(|b){2}+a"),
    ] {
        assert_eq!(found(text, pattern), Ok(false), "{pattern} in {text}");
    }
    for (text, pattern) in [("c", "c*(a)*+c"), ("c", "c*(a)?c"), ("bb", "(a|\\1{0,2}?)."), ("A", "(a|^b){0}A"), ("c", "(*NO_AUTO_POSSESS)c*(a)?+c")] {
        assert_eq!(found(text, pattern), Ok(true), "{pattern} in {text}");
    }
}

/// PCRE2's two shortcuts, the known first character and the required unit, save work and never change an answer: each
/// small random pattern gives the same matches with them and without. From 20 December 2026 to 2 January 2027 the
/// required unit was looked for one place too far on, so `a*a` found nothing in "a". A search that runs into endless
/// recursion without them may end before it with them, in PCRE2 as here. `REGEX_FUZZ` sets how many to try (20,000).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_shortcuts_never_change_an_answer() {
    const ATOMS: &[&str] = &[
        "a", "a", "a", "b", "b", "A", "é", "k", ".", "[ab]", "[^a]", "^", "$", "\\b", "(a)", "(b|a)", "(?:ab)", "(?:a|a)", "(?:b?a)", "(?:|b)",
        "(?>a*)", "(?=a)", "(?!b)", "(?<=a)", "(?i:a)", "\\1", "(?(1)a|b)", "(?1)", "|",
    ];
    const REPEATS: &[&str] = &["", "", "", "", "*", "+", "?", "*?", "??", "?+", "{2}", "{0,2}", "{2,}", "{0}"];
    const TEXTS: &[&str] = &["", "a", "b", "A", "aa", "ab", "ba", "aab", "bab", "abab", "ék", "kaé", "baAa", "a\nb"];
    let count = std::env::var("REGEX_FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(20_000_u64);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for _ in 0..count {
        let pattern: String = (0..1 + next(5))
            .map(|_| match ATOMS[next(ATOMS.len())] {
                plain @ ("|" | "^" | "$" | "\\b") => plain.to_string(),
                atom => format!("{atom}{}", REPEATS[next(REPEATS.len())]),
            })
            .collect();
        for case_sensitive in [true, false] {
            let Ok(with) = parse_regex_pattern(&pattern, case_sensitive) else { continue };
            let mut without = parse_regex_pattern(&pattern, case_sensitive).unwrap();
            without.program.first = None;
            without.program.required = None;
            for text in TEXTS {
                let chars: Vec<char> = text.chars().collect();
                let whole = find_within(&without.program, &chars, None, 20_000);
                if whole.is_ok() {
                    assert_eq!(find_within(&with.program, &chars, None, 20_000), whole, "{pattern:?} in {text:?}, case {case_sensitive}");
                }
            }
        }
    }
}

/// A class in brackets holding a negated nested class compiles as the Perl extended class of the
/// same sets, each run of items between nested classes one operand; a Perl class's operand is a
/// plain class, where `[` is a character (Excel 16.0.20625, 2026-12-20, sweep280 text/round17/rx).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn nested_negated_classes_compile_as_expressions() {
    // 5 + 2 for each b + 27 for the class: 65,536 compiles, 65,538 does not (cfr2 S15:
    // REGEXTEST("a",REPT("b",32750)&"[^\d[^a]]") is FALSE).
    let filled = |bs: usize, class: &str| parse_regex_pattern(&format!("{}{class}", "b".repeat(bs)), true).map(|_| ());
    assert_eq!(filled(32_752, "[^\\d[^a]]"), Ok(()));
    assert_eq!(filled(32_753, "[^\\d[^a]]"), Err(Invalid));
    // `(?:[bc]){3117}` and the class X compile when X + 2k + d is at most 74.
    let length = |class: &str| {
        (0..80).find(|&x: &u64| {
            let (k, d) = ((74u64.saturating_sub(x)) / 2, (74u64.saturating_sub(x)) % 2);
            let pattern = format!("(?:[bc]){{3117}}{class}{}{}", "b".repeat(k as usize), if d == 1 { "$" } else { "" });
            parse_regex_pattern(&pattern, true).is_ok()
        })
    };
    assert_eq!(length("[[^a]]"), Some(20));
    assert_eq!(length("[a[^b]]"), Some(37));
    assert_eq!(length("[\\x{100}[^a]]"), Some(26));
    assert_eq!(length("[a[b][^c]]"), Some(54));
    assert_eq!(length("[b[^\\x{101}]c]"), Some(43));
    assert_eq!(length("[x[^y]&&[^z]]"), Some(54));
    assert_eq!(all("[a", "(?[[a[b]])"), texts(&["[", "a"]));
    assert_eq!(all("&", "(?[[a&&b]])"), texts(&["&"]));
    assert_eq!(regex_matches("a", "(?[[a[b]]])", true, true).map(|_| ()), Err(Invalid));
    assert_eq!(regex_matches("-", "(?[[a--]])", true, true).map(|_| ()), Err(Invalid));
}

/// Round brackets in an extended class go as deep as Excel's (16.0.20729). What else nests or chains in one is read by
/// recursion, so it is held to this engine's limits: a longer one is refused, not read until the stack ends.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn deep_extended_classes_are_refused() {
    let compiled = |pattern: String| parse_regex_pattern(&pattern, true).map(|_| ());
    let nested = |open: &str, close: &str, count: usize| format!("(?[{}[a]{}])", open.repeat(count), close.repeat(count));
    assert_eq!(compiled(nested("(", ")", 13)), Ok(()));
    assert_eq!(compiled(nested("!", "", 200)), Ok(()));
    assert_eq!(compiled(nested("(", ")", 14)), Err(Invalid));
    assert_eq!(compiled(nested("!", "", 32_000)), Err(Unsupported));
    for operator in ["+", "&", "-", "^"] {
        assert_eq!(compiled(format!("(?[[a]{}])", format!("{operator}[a]").repeat(900))), Ok(()));
        assert_eq!(compiled(format!("(?[[a]{}])", format!("{operator}[a]").repeat(8_000))), Err(Unsupported));
    }
    // Each class starts anew.
    assert_eq!(all("ab", &"(?[[a]+[b]])".repeat(2)), texts(&["ab"]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_relative_group_past_every_number_does_not_compile() {
    for pattern in ["(a)(?+18446744073709551615)", "(a)(?+4294967295)", "(a)\\g{+18446744073709551615}"] {
        assert_eq!(parse_regex_pattern(pattern, true).map(|_| ()), Err(Invalid), "{pattern}");
    }
}

/// The width of a lookbehind over groups that each call the one before them twice, and one past every number.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn widths_of_doubling_groups_end_at_once() {
    let mut pattern = String::from("(?(DEFINE)(a)");
    for group in 1..=60 {
        pattern.push_str(&format!("((?{group})(?{group}))"));
    }
    pattern.push_str(")(?<=(?61))b");
    assert_eq!(parse_regex_pattern(&pattern, true).map(|_| ()), Err(Invalid));
    // 2^64 characters and more.
    let mut wide = String::from("(?(DEFINE)(a)");
    for group in 1..=70 {
        wide.push_str(&format!("((?{group})(?{group}))"));
    }
    wide.push_str(")(?<=(?71))b");
    assert_eq!(parse_regex_pattern(&wide, true).map(|_| ()), Err(Invalid));
    assert_eq!(all("aab", "(?(DEFINE)(a)((?1)(?1)))(?<=(?2))b"), texts(&["b"]));
    // Groups that call each other have no width.
    assert_eq!(parse_regex_pattern("(?<=(a(?2)?)(b(?1)?))c", true).map(|_| ()), Err(Invalid));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn replacements_are_held_to_a_depth_and_a_length() {
    let replaced = |text: &str, pattern: &str, replacement: &str| {
        let matches = regex_matches(text, pattern, true, false).unwrap();
        substitute(&matches, &matches.found, &parse_replacement(replacement)).map(|out| out.len())
    };
    let nested = |count: usize| format!("{}x{}", "${1:-".repeat(count), "}".repeat(count));
    assert_eq!(replaced("a", "a|(b)", &nested(10)), Ok(1));
    assert_eq!(replaced("a", "a|(b)", &nested(11)), Err(Invalid));
    let long = "a".repeat(32_000);
    assert_eq!(replaced(&long, "a", &"x".repeat(32_000)), Err(TooLong));
    assert_eq!(replaced(&long, "a", &format!("\\U{}", "x".repeat(32_000))), Err(TooLong));
    assert_eq!(replaced(&long, "a+", &format!("$0$0{}", "x".repeat(1_535))), Ok(65_535));
    assert_eq!(replaced(&long, "a+", &format!("$0$0{}", "x".repeat(1_536))), Err(TooLong));
}
