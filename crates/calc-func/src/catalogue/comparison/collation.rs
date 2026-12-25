//! Excel's comparison of two texts, as the comparison operators give it under the Windows locale
//! en-ZA (another locale may collate differently).
//!
//! The comparison reads the two texts' UTF-16 code units in two passes.
//!
//! The first pass walks both texts from the start while both code units are at most `z`
//! (U+007A), the letters compared ignoring case and every other code unit as itself. Where they
//! differ, or where either code unit is above `z`, the second pass decides. When the shorter text
//! runs out first it is the lesser, and texts of the same length are equal: so `w` is less than
//! `w` followed by a soft hyphen, while the second pass, which ignores a soft hyphen, holds e with
//! an acute accent (U+00E9) equal to itself followed by one.
//!
//! The second pass is Windows' comparison `CompareStringEx` under en-ZA with `NORM_IGNORECASE`
//! (beads dc-zsn.1 and dc-zsn.2) of what follows the units the first pass passed, not of the
//! whole texts: so a prolonged-sound mark after `a` weighs as it does alone, and `a` followed by
//! U+30FC is greater than `ab` (Excel 16.0.20527, the catalogue's sheet dczsn2_collation), while
//! `CompareStringEx` of the whole texts holds it equal to `aa`. calc-func builds its own weights ([`super::sort_key`]: the
//! Unicode Collation Algorithm's default order with Windows' measured departures from it), which
//! order texts as Windows does. Primary weights first (a ligature such as U+00E6, U+00DF or U+00DE weighs as ae, ss or th; e followed
//! by a combining acute weighs as U+00E9), then diacritics, then case (which ignores upper and
//! lower case but keeps width), then kana, then the special characters (the apostrophe, the hyphen
//! and the dashes, the minus sign, the control characters) by their positions. So `a-b` follows
//! `ab` and precedes `ac`, `co-op` follows `coop`, Greek follows Latin and CJK follows both.
//! Measured: every text row of the catalogue's comparison oracle (cdoc_jpha) is this rule.
//!
//! The diacritics are compared as `CompareStringEx` walks them, which a sort key's sums of marks
//! do not always give: a combining mark at the start, after a special or after an ignorable unit,
//! and marks past one byte ([`super::sort_key::diacritic_order`]).
//!
//! The weights cover every UTF-16 code unit but a few (dc-zsn.2). A text holding one of those is
//! not decided ([`Beyond`]) when the second pass needs its weights; U+0000 weighs nothing there, and
//! an isolated or medial form of Arabic marks weighs as its marks ([`weighed`]). The unassigned
//! units of the Hangul jamo blocks (U+A97D to U+A97F, U+D7C7 to U+D7CA, U+D7FC to U+D7FF) are
//! ignorable, as Excel compares them (3132 measured relations).
//! The Hangul conjoining jamo are weighed as Windows' keys write them (dc-8wp): one primary and three
//! extension bytes for a run of jamo, the Hangul syllables, compatibility jamo and jamo sharing one
//! scale of primaries ([`super::hangul_collation`]). The comparison walks the weights in turn and
//! compares the extension bytes of two weights when it passed as many ignorable units, marks and
//! specials before them on one side as on the other; a syllable equals the leading and trailing
//! consonants that spell it.
//! Iteration after Han uses the measured repeat primary,
//! confirmed by fn1's comparison and ordering controls. Fn3's previously measured strict
//! prefixes also follow from fn7's positive punctuation primary.

use super::Beyond;
use super::sort_key::{diacritic_order, marks_expanded, parts, primary_order};
use std::cmp::Ordering;

/// The last code unit the first pass reads itself.
const FIRST_PASS_LAST: u16 = 0x007A;

/// The order of two texts as the comparison operators give it, or [`Beyond`] naming the first of
/// them whose weights are not built here.
pub(super) fn compare(a: &[u16], b: &[u16]) -> Result<Ordering, Beyond> {
    let fold = |code: u16| {
        if (0x0061..=FIRST_PASS_LAST).contains(&code) {
            code - 0x20
        } else {
            code
        }
    };
    for (at, (&x, &y)) in a.iter().zip(b).enumerate() {
        if x > FIRST_PASS_LAST || y > FIRST_PASS_LAST || fold(x) != fold(y) {
            // The second pass reads the texts from there on, not from their starts.
            let (a, b) = (&a[at..], &b[at..]);
            // Two ASCII letters or digits that differ have the first primary weights there, in the
            // order of their codes, and in ASCII no later unit changes or refuses them.
            let plain = |unit: u16| (0x30..=0x39).contains(&unit) || (0x41..=0x5A).contains(&unit);
            if plain(fold(x)) && plain(fold(y)) && a.iter().chain(b).all(|&unit| unit < 0x80) {
                return Ok(fold(x).cmp(&fold(y)));
            }
            return weighed(a, b);
        }
    }
    Ok(a.len().cmp(&b.len()))
}

/// The second pass: the two texts' primary weights, then their diacritics as `CompareStringEx`
/// walks them ([`diacritic_order`]), then the rest of their sort keys (case, kana, specials).
///
/// A U+0000 weighs nothing here, while the first pass counts it (Excel 16.0.20625, text12b.txt and
/// text12c.txt, with N for U+0000: N&"a"="a" and "é"&N="é" are TRUE, "a"&N="a" is FALSE).
pub(super) fn weighed(a: &[u16], b: &[u16]) -> Result<Ordering, Beyond> {
    if a.contains(&0) || b.contains(&0) {
        let without = |text: &[u16]| text.iter().copied().filter(|&unit| unit != 0).collect::<Vec<_>>();
        return weighed(&without(a), &without(b));
    }
    // An isolated or medial form of marks weighs as the marks it stands for, at every level
    // (Excel 16.0.20625, 2026-12-17, sweep280 text/r5 marks.txt: "a"&U+FC60&"b" equals
    // "a"&U+064E&U+0651&"b" and U+FC61 the marks U+064F U+0651, "a"&U+FC60 precedes "a"&U+FC61 and
    // "a"&U+FC5E "a"&U+FC5F, "a"&U+FC63 follows "a"&U+0651; text/r3/pslm.txt: "a"&U+FC5E&"bc" equals
    // "a"&U+064C&U+0651&"bc").
    let (x, y) = (marks_expanded(a), marks_expanded(b));
    if x.is_some() || y.is_some() {
        return weighed(x.as_deref().unwrap_or(a), y.as_deref().unwrap_or(b));
    }
    let left = parts(a).map_err(|_| Beyond { operand: 0 })?;
    let right = parts(b).map_err(|_| Beyond { operand: 1 })?;
    Ok(primary_order(&left, &right)
        .then_with(|| diacritic_order(a, &left, b, &right))
        .then_with(|| left.rest.cmp(&right.rest)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units_of(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_passes_decide_as_the_module_states() {
        let order = |a: &str, b: &str| compare(&units_of(a), &units_of(b));
        assert_eq!(order("w", "w\u{ad}"), Ok(Ordering::Less));
        assert_eq!(order("\u{e9}", "\u{e9}\u{ad}"), Ok(Ordering::Equal));
        assert_eq!(order("a-b", "ab"), Ok(Ordering::Greater));
        assert_eq!(order("a-b", "ac"), Ok(Ordering::Less));
        assert_eq!(order("co-op", "coop"), Ok(Ordering::Greater));
        assert_eq!(order("\u{e6}", "ae"), Ok(Ordering::Equal));
        assert_eq!(order("a", "\u{3b1}"), Ok(Ordering::Less));
        assert_eq!(order("e\u{301}", "\u{e9}"), Ok(Ordering::Equal));
        assert_eq!(order("\u{411}", "\u{410}"), Ok(Ordering::Greater));
        assert_eq!(order("a", "a\u{4e2d}"), Ok(Ordering::Less));
        assert_eq!(order("a\u{80}", "a"), Ok(Ordering::Greater));
        assert_eq!(order("\u{1100}\u{1161}", "a"), Ok(Ordering::Greater));
        assert_eq!(order("\u{1103}\u{1161}", "a"), Ok(Ordering::Greater));
    }

    /// The short way for ASCII texts that differ at a letter or a digit gives the second pass's order:
    /// for each two of them, before random units: mostly ASCII, some that weigh nothing, join the one
    /// before or have no weight here.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn plain_texts_order_as_their_weights_do() {
        let plain: Vec<u16> = (0x30..=0x39).chain(0x41..=0x5A).chain(0x61..=0x7A).collect();
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) % n
        };
        let refused = (0x80..=0xFFFF).find(|&unit| super::super::sort_key::refused(unit)).expect("a refused unit");
        let others = [0xAD, 0xE9, 0x301, 0x30FC, 0x1161, refused];
        let mut checked = 0;
        for &x in &plain {
            for &y in &plain {
                for _ in 0..12 {
                    let mut text = |first: u16| -> Vec<u16> {
                        let tail = below(6);
                        std::iter::once(first).chain((0..tail).map(|_| match below(0x90) {
                            other @ 0x80.. => others[other as usize % others.len()],
                            ascii => ascii as u16,
                        })).collect()
                    };
                    let (a, b) = (text(x), text(y));
                    let same = |unit: u16| char::from(unit as u8).to_ascii_uppercase();
                    if same(x) != same(y) {
                        assert_eq!(compare(&a, &b), weighed(&a, &b), "{a:?} {b:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 40_000);
    }

    /// Orders CompareStringEx gave under en-ZA with NORM_IGNORECASE (the generating machine) for
    /// random texts of conjoining jamo, syllables, compatibility jamo and the ignorable units
    /// and mark that end a run of jamo: code units in hexadecimal, then the order.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hangul_texts_order_as_windows_orders() {
        let units = |hex: &str| -> Vec<u16> {
            hex.split(' ')
                .map(|u| u16::from_str_radix(u, 16).unwrap())
                .collect()
        };
        let mut wrong = Vec::new();
        let mut count = 0;
        for line in include_str!("hangul_pairs.tsv").lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let expected = match fields[2] {
                "-1" => Ordering::Less,
                "0" => Ordering::Equal,
                _ => Ordering::Greater,
            };
            count += 1;
            let got = compare(&units(fields[0]), &units(fields[1]));
            if got != Ok(expected) {
                wrong.push(format!(
                    "{} against {}: Windows {expected:?}, here {got:?}",
                    fields[0], fields[1]
                ));
            }
        }
        assert!(count >= 1000);
        assert_eq!(wrong, Vec::<String>::new(), "{} of {count}", wrong.len());
    }
}
