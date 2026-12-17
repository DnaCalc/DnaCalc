//! Unicode 16.0.0 lookups over the generated tables: general category, script and script
//! extensions, bidi class, binary properties, grapheme cluster break and the caseless sets.

use std::sync::OnceLock;

use super::tables;

fn run_value<T: Copy>(runs: &[(u32, T)], ch: char) -> T {
    let at = runs.partition_point(|&(start, _)| start <= ch as u32);
    runs[at - 1].1
}

fn in_bounds(bounds: &[u32], ch: char) -> bool {
    bounds.partition_point(|&start| start <= ch as u32) % 2 == 1
}

/// The general category of a character, as an index into [`tables::GC_NAMES`].
pub(super) fn category(ch: char) -> u8 {
    run_value(tables::GC_RUNS, ch)
}

/// The general category's two-letter name.
pub(super) fn category_name(ch: char) -> &'static str {
    tables::GC_NAMES[usize::from(category(ch))]
}

/// A mask over [`tables::GC_NAMES`] of the categories whose names start with `prefix`.
pub(super) fn category_mask(prefix: &str) -> u32 {
    tables::GC_NAMES
        .iter()
        .enumerate()
        .filter(|(_, name)| name.starts_with(prefix))
        .fold(0, |mask, (index, _)| mask | 1 << index)
}

pub(super) fn in_categories(ch: char, mask: u32) -> bool {
    mask & 1 << category(ch) != 0
}

pub(super) fn script(ch: char) -> u8 {
    run_value(tables::SCRIPT_RUNS, ch)
}

/// Whether a character's script is `script`, or its script extensions hold it.
pub(super) fn has_script_extension(ch: char, script_index: u8) -> bool {
    script(ch) == script_index || tables::SCX_SETS[usize::from(run_value(tables::SCX_RUNS, ch))].contains(&script_index)
}

/// A character's bidi class. The table gives L for every unassigned code point; Unicode gives
/// unassigned code points the default of their block (DerivedBidiClass.txt, its @missing lines):
/// BN for noncharacters and default ignorables, R and AL in the right-to-left blocks, ET in the
/// currency symbols (Excel: U+0590 matches \p{bc=R}, U+070E \p{bc=AL}, U+20CF \p{bc=ET}, U+2065
/// \p{bc=BN}).
pub(super) fn bidi_class(ch: char) -> u8 {
    if category_name(ch) != "Cn" {
        return run_value(tables::BIDI_RUNS, ch);
    }
    static IGNORABLE: OnceLock<(usize, usize)> = OnceLock::new();
    let (ignorable, noncharacter) = *IGNORABLE.get_or_init(|| {
        let index = |name| binary_index(name).expect("in the table");
        (index("Default_Ignorable_Code_Point"), index("Noncharacter_Code_Point"))
    });
    let name = if binary_property(ignorable, ch) || binary_property(noncharacter, ch) {
        "BN"
    } else {
        const DEFAULTS: &[(u32, u32, &str)] = &[
            (0x0590, 0x05FF, "R"),
            (0x0600, 0x07BF, "AL"),
            (0x07C0, 0x085F, "R"),
            (0x0860, 0x08FF, "AL"),
            (0x20A0, 0x20CF, "ET"),
            (0xFB1D, 0xFB4F, "R"),
            (0xFB50, 0xFDCF, "AL"),
            (0xFDF0, 0xFDFF, "AL"),
            (0xFE70, 0xFEFF, "AL"),
            (0x10800, 0x10CFF, "R"),
            (0x10D00, 0x10D3F, "AL"),
            (0x10D40, 0x10EBF, "R"),
            (0x10EC0, 0x10EFF, "AL"),
            (0x10F00, 0x10F2F, "R"),
            (0x10F30, 0x10F6F, "AL"),
            (0x10F70, 0x10FFF, "R"),
            (0x1E800, 0x1EC6F, "R"),
            (0x1EC70, 0x1ECBF, "AL"),
            (0x1ECC0, 0x1ECFF, "R"),
            (0x1ED00, 0x1ED4F, "AL"),
            (0x1ED50, 0x1EDFF, "R"),
            (0x1EE00, 0x1EEFF, "AL"),
            (0x1EF00, 0x1EFFF, "R"),
        ];
        let code = ch as u32;
        DEFAULTS.iter().find(|(from, to, _)| (*from..=*to).contains(&code)).map_or("L", |&(_, _, name)| name)
    };
    tables::BIDI_NAMES.iter().position(|known| *known == name).expect("a bidi class") as u8
}

pub(super) fn binary_property(index: usize, ch: char) -> bool {
    in_bounds(tables::BINARY[index].1, ch)
}

pub(super) fn binary_index(name: &str) -> Option<usize> {
    tables::BINARY.iter().position(|(known, _)| *known == name)
}

/// Grapheme cluster break values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gcb {
    Other,
    Cr,
    Lf,
    Control,
    Extend,
    Zwj,
    RegionalIndicator,
    Prepend,
    SpacingMark,
    L,
    V,
    T,
    Lv,
    Lvt,
}

pub(super) fn grapheme_break(ch: char) -> Gcb {
    match tables::GCB_NAMES[usize::from(run_value(tables::GCB_RUNS, ch))] {
        "CR" => Gcb::Cr,
        "LF" => Gcb::Lf,
        "Control" => Gcb::Control,
        "Extend" => Gcb::Extend,
        "ZWJ" => Gcb::Zwj,
        "Regional_Indicator" => Gcb::RegionalIndicator,
        "Prepend" => Gcb::Prepend,
        "SpacingMark" => Gcb::SpacingMark,
        "L" => Gcb::L,
        "V" => Gcb::V,
        "T" => Gcb::T,
        "LV" => Gcb::Lv,
        "LVT" => Gcb::Lvt,
        _ => Gcb::Other,
    }
}

pub(super) fn is_extended_pictographic(ch: char) -> bool {
    static INDEX: OnceLock<usize> = OnceLock::new();
    binary_property(*INDEX.get_or_init(|| binary_index("Extended_Pictographic").expect("in the table")), ch)
}

/// The least member of a character's caseless set (Unicode 16.0 simple case folding, closed),
/// or the character itself when it has no other case. Turkish casing pairs i with U+0130 and I
/// with U+0131 instead (Excel: "(*TURKISH_CASING)(?i)i" matches U+0130).
pub(super) fn caseless_key(ch: char, turkish: bool) -> char {
    if turkish {
        match ch {
            'i' | '\u{130}' => return 'i',
            'I' | '\u{131}' => return 'I',
            _ => {}
        }
    }
    let code = ch as u32;
    match tables::CASE_SETS.binary_search_by_key(&code, |&(member, _)| member) {
        Ok(at) => char::from_u32(tables::CASE_SETS[at].1).expect("a character"),
        Err(_) => ch,
    }
}

/// Every member of a character's caseless set, the character among them.
pub(super) fn caseless_set(ch: char, turkish: bool) -> impl Iterator<Item = char> {
    static BY_KEY: OnceLock<Vec<(u32, u32)>> = OnceLock::new();
    let by_key = BY_KEY.get_or_init(|| {
        let mut pairs: Vec<(u32, u32)> = tables::CASE_SETS.iter().map(|&(member, key)| (key, member)).collect();
        pairs.sort_unstable();
        pairs
    });
    let members: Vec<char> = match ch {
        'i' | '\u{130}' if turkish => vec!['i', '\u{130}'],
        'I' | '\u{131}' if turkish => vec!['I', '\u{131}'],
        _ => {
            let key = caseless_key(ch, false) as u32;
            let from = by_key.partition_point(|&(k, _)| k < key);
            by_key[from..]
                .iter()
                .take_while(|&&(k, _)| k == key)
                .filter_map(|&(_, member)| char::from_u32(member))
                .filter(|&member| !(turkish && matches!(member, 'i' | 'I')))
                .collect()
        }
    };
    let alone = members.is_empty().then_some(ch);
    members.into_iter().chain(alone)
}

/// Whether two characters match caselessly; with `restrict` (PCRE2's caseless restrict) an ASCII
/// character matches no other character but its ASCII case partner.
pub(super) fn caseless_equal(a: char, b: char, caseless: super::class::Caseless) -> bool {
    a == b
        || (caseless_key(a, caseless.turkish) == caseless_key(b, caseless.turkish)
            && !(caseless.restrict && a.is_ascii() != b.is_ascii()))
}

/// The loose form of a property name: lower case, without spaces, hyphens and underscores.
pub(super) fn loose(name: &str) -> String {
    name.chars().filter(|ch| !matches!(ch, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect()
}

fn alias<'a>(aliases: &'a [(&'a str, &'a str)], loose_name: &str) -> Option<&'a str> {
    aliases.iter().find(|(alias, _)| loose(alias) == loose_name).map(|&(_, name)| name)
}

pub(super) fn property_name(loose_name: &str) -> Option<&'static str> {
    alias(tables::PROPERTY_ALIASES, loose_name)
}

pub(super) fn script_index(loose_name: &str) -> Option<u8> {
    let name = alias(tables::SCRIPT_ALIASES, loose_name)?;
    tables::SCRIPT_NAMES.iter().position(|known| *known == name).map(|at| at as u8)
}

fn script_named(name: &str) -> u8 {
    tables::SCRIPT_NAMES.iter().position(|known| *known == name).expect("a script") as u8
}

/// The zero of a decimal digit's set of ten (Unicode keeps each set of Nd digits together, 0 to 9).
fn digit_zero(ch: char) -> u32 {
    let at = tables::GC_RUNS.partition_point(|&(start, _)| start <= ch as u32) - 1;
    let start = tables::GC_RUNS[at].0;
    start + (ch as u32 - start) / 10 * 10
}

/// Whether text is a script run (pcre2pattern, "Script runs"): its characters share a script,
/// each counting as its script extensions where it has them, Common and Inherited characters
/// without extensions fitting any; Han goes with Hiragana and Katakana, Bopomofo or Hangul; no
/// character is of the Unknown script; and its decimal digits are all of one set of ten (Excel:
/// "a1" then α gives "a1", "あア中" and "中가" are runs, "1" then U+0661 gives "1", U+0964 क then
/// a Bengali letter gives U+0964 क).
pub(super) fn is_script_run(text: &[char]) -> bool {
    // An unassigned character is of the Unknown script, which runs with nothing, Common and
    // Inherited characters included (Excel: REGEXEXTRACT(UNICHAR(888)&"a","(*sr:.+)") and
    // ("1"&UNICHAR(888),"(*sr:.+)") take one character).
    let unknown = script_named("Unknown");
    if text.len() > 1 && text.iter().any(|&ch| script(ch) == unknown) {
        return false;
    }
    // Pseudo-scripts beyond the table for the combinations with Han.
    const JAPANESE: u8 = 253;
    const KOREAN: u8 = 254;
    const CHINESE: u8 = 255;
    let common = script_named("Common");
    let inherited = script_named("Inherited");
    let combined = |script: u8| -> &'static [u8] {
        match tables::SCRIPT_NAMES[usize::from(script)] {
            "Han" => &[JAPANESE, KOREAN, CHINESE],
            "Hiragana" | "Katakana" => &[JAPANESE],
            "Hangul" => &[KOREAN],
            "Bopomofo" => &[CHINESE],
            _ => &[],
        }
    };
    let mut allowed: Option<Vec<u8>> = None;
    let mut zero: Option<u32> = None;
    for &ch in text {
        if category_name(ch) == "Nd" {
            let this = digit_zero(ch);
            if zero.is_some_and(|known| known != this) {
                return false;
            }
            zero = Some(this);
        }
        let script = script(ch);
        let extensions = tables::SCX_SETS[usize::from(run_value(tables::SCX_RUNS, ch))];
        let mut scripts: Vec<u8> = if extensions.is_empty() {
            if script == common || script == inherited {
                continue;
            }
            vec![script]
        } else {
            extensions.to_vec()
        };
        let extra: Vec<u8> = scripts.iter().flat_map(|&s| combined(s).iter().copied()).collect();
        scripts.extend(extra);
        let kept: Vec<u8> = match allowed {
            None => scripts,
            Some(known) => known.into_iter().filter(|s| scripts.contains(s)).collect(),
        };
        if kept.is_empty() {
            return false;
        }
        allowed = Some(kept);
    }
    true
}
