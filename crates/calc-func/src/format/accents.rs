//! The characters a format code takes for its own. Excel compares a character that is neither quoted nor escaped with
//! the tokens of a code as it compares texts, but without the diacritics: `\u{fd}` is the year, `\u{111}` the day, and
//! `\u{e9}` an `E`, which a code takes only before a sign, so "0.00\u{e9}" is #VALUE!. Excel 16.0.20729 en-ZA, asked for
//! every character of the first plane in nine codes, and in a cell's number format, which follows the same rule and
//! keeps the token (`yyyy\u{fd}` is saved as `yyyy`); dc-x5k0n.
//!
//! The words are not compared so: `\u{c0}M/PM`, `[R\u{e9}d]` and `G\u{e9}n\u{e9}ral` are no tokens. An `a` with a mark is one in a
//! run of three or more of itself (`\u{e0}\u{e0}\u{e0}`).
//!
//! Two more facts of a code's characters, asked with them: a run of `:` is one (`h::mm`), no digit follows one in a number (`0:0`), and a `B` that ends the code with
//! another character before it, or alone, is refused (`B`, `yyyyB`, `bB`; `BB`, `Bb` and `B;0` are the Buddhist year).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

use super::Failure;
use crate::catalogue::text_bucket;

/// The token `c` stands for, where it stands for one.
fn token(c: char) -> Option<char> {
    static TOKENS: OnceLock<HashMap<Vec<u8>, char>> = OnceLock::new();
    let weights = |c: char| (c <= '\u{ffff}').then(|| text_bucket(c.encode_utf16(&mut [0; 2])))?;
    let tokens = TOKENS.get_or_init(|| "\"#%*;?0. aBdEgHmnsy[".chars().filter_map(|c| Some((weights(c)?, c))).collect());
    match c {
        // The raised `r`s are the `r` of the era; the others with a mark are literals.
        '\u{2b3}' | '\u{1d3f}' => Some('r'),
        // The space that groups digits in a region is no character of the code's own.
        '\u{a0}' => None,
        // Zeros that Excel writes as they are.
        '\u{e50}' => None,
        _ => tokens.get(&weights(c)?).copied(),
    }
}

/// The letter of a date or an unquoted `n` that `c` stands for with a mark.
pub(super) fn letter(c: char) -> Option<char> {
    if c.is_ascii() { None } else { token(c).filter(|c| "dmynhs".contains(c.to_ascii_lowercase())) }
}

/// Whether `c` is `letter` with a mark or in the other case.
pub(super) fn marks(c: char, letter: char) -> bool {
    let weights = |c: char| (c <= '\u{ffff}').then(|| text_bucket(c.encode_utf16(&mut [0; 2])))?;
    weights(c).is_some_and(|weight| weights(letter) == Some(weight))
}

/// `shown` with the exponent's letter and the percent sign as `code` writes them: "0.00\u{c9}+00" writes 1.50\u{c9}+00.
pub(super) fn as_written(shown: String, code: &str) -> String {
    if code.is_ascii() {
        return shown;
    }
    // The one other character that is a token and is written as it is.
    let shown = if code.contains('\u{204f}') && !code.contains('%') { shown.replace('%', "\u{204f}") } else { shown };
    let letter = code.chars().zip(code.chars().skip(1)).find(|&(c, next)| matches!(next, '+' | '-') && !c.is_ascii() && token(c) == Some('E'));
    match (letter, shown.find("E+").or_else(|| shown.find("E-"))) {
        (Some((letter, _)), Some(at)) => format!("{}{letter}{}", &shown[..at], &shown[at + 1..]),
        _ => shown,
    }
}

/// `code` with its tokens in the letters of ASCII; `decimal` and `group` are the tokens of the point and of the groups.
pub(super) fn plain(code: &str, decimal: char, group: Option<char>) -> Result<Cow<'_, str>, Failure> {
    if code.is_ascii() && !code.contains('B') && (!code.contains(':') || code.contains(['h', 's']) && !code.contains("::")) {
        return Ok(Cow::Borrowed(code));
    }
    let chars: Vec<char> = code.chars().collect();
    let mut out = String::with_capacity(code.len());
    let (mut date, mut colon) = (false, false);
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let own = if c.is_ascii() { Some(c) } else { token(c) };
        let run = chars[at..].iter().take_while(|&&x| x == c).count();
        let mut taken = 1;
        match own {
            Some('"') => {
                let is_quote = |c: &char| *c == '"' || token(*c) == Some('"');
                taken = chars[at + 1..].iter().position(is_quote).map_or(chars.len() - at, |end| end + 2);
                let closed = at + taken <= chars.len() && taken > 1 && is_quote(&chars[at + taken - 1]);
                out.push('"');
                out.extend(&chars[at + 1..at + taken - usize::from(closed)]);
                if closed {
                    out.push('"');
                }
            }
            Some(sign @ ('\\' | '_' | '*')) => {
                out.push(sign);
                out.extend(chars.get(at + 1));
                taken = 2;
            }
            Some('[') => {
                taken = chars[at..].iter().position(|&c| c == ']').map_or(chars.len() - at, |end| end + 1);
                let inner = &chars[at + 1..(at + taken).saturating_sub(1).max(at + 1)];
                let elapsed: Option<Vec<char>> =
                    inner.iter().map(|&c| token(c).or(Some(c)).filter(|c| "hmsHMS".contains(*c))).collect();
                match elapsed {
                    Some(field) if !field.is_empty() => {
                        date = true;
                        out.push('[');
                        out.extend(field);
                        out.push(']');
                    }
                    _ => {
                        out.push('[');
                        out.extend(&chars[at + 1..at + taken]);
                    }
                }
            }
            Some(':') => {
                taken = run;
                colon = true;
                out.push(':');
            }
            Some('b' | 'B') => {
                if at + 1 == chars.len() && c != 'b' && (at == 0 || chars[at - 1] != c) {
                    return Err(Failure::Value);
                }
                date = true;
                out.push('b');
            }
            // Behind a `:` that no date is before, the point and the slash are literals, but for the parts of a second.
            _ if colon && !date && (c == '/' || c == decimal && chars.get(at + 1) != Some(&'0')) => out.extend(['\\', c]),
            Some(own) if c.is_ascii() => {
                colon &= own != ';';
                date = own != ';' && (date || "dmyhsDMYHS".contains(own));
                out.push(own);
            }
            Some('a') => {
                taken = run;
                out.extend(std::iter::repeat_n(if run > 2 { 'a' } else { c }, run));
            }
            Some('n') => return Err(Failure::Value),
            // A space groups digits only behind one, where the region's own does; elsewhere it is written as it is.
            Some(' ') => match group.filter(|group| matches!(group, ' ' | '\u{a0}') && out.ends_with(['0', '#', '?', *group])) {
                Some(group) => out.push(group),
                None => {
                    taken = run;
                    out.push(c);
                }
            },
            Some('.') if date => out.push(c),
            Some(own) => {
                date = own != ';' && (date || "dmyhs".contains(own.to_ascii_lowercase()));
                out.push(own);
            }
            None => {
                date |= super::thai_letters::field(c).is_some();
                out.push(c);
            }
        }
        at += taken;
    }
    Ok(Cow::Owned(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{invariant_code, text, text_of_text};
    use crate::locale::{DateSystem, LocaleId, format_profile};

    const EXCEL: &str = include_str!("accents_excel.tsv");

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_characters_of_the_first_plane_are_the_tokens_excel_takes_them_for() {
        let mut excel = HashMap::new();
        for line in EXCEL.lines().filter_map(|line| line.strip_prefix("T\t")) {
            let (own, ranges) = line.split_once('\t').unwrap();
            for range in ranges.split(' ') {
                let (first, last) = range.split_once('-').unwrap_or((range, range));
                let code = |text| u32::from_str_radix(text, 16).unwrap();
                excel.extend((code(first)..=code(last)).map(|c| (char::from_u32(c).unwrap(), own.chars().next().unwrap())));
            }
        }
        // A marked `a` is no token alone, which is how Excel was asked.
        // An `n` and a `[` are refused wherever an `E` is.
        let ours: HashMap<char, char> =
            ('\u{80}'..='\u{ffff}').filter_map(|c| Some((c, token(c)?)))
            .map(|(c, own)| (c, if matches!(own, 'n' | '[') { 'E' } else { own }))
            .filter(|&(_, own)| own != 'a').collect();
        let mut different: Vec<_> = excel.iter().filter(|&(c, own)| ours.get(c) != Some(own)).collect();
        different.extend(ours.iter().filter(|&(c, _)| !excel.contains_key(c)));
        assert!(different.is_empty() && excel.len() > 400, "{} of {}: {different:?}", different.len(), excel.len());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn codes_with_such_characters_colons_and_the_buddhist_year_write_as_in_excel() {
        let profile = format_profile(LocaleId::EnZa).with_separators(".", "\u{a0}").unwrap();
        let mut wrong = Vec::new();
        for line in EXCEL.lines().filter_map(|line| line.strip_prefix("F\t")) {
            let fields: Vec<&str> = line.split('\t').collect();
            let shown = |value: Option<f64>| {
                let code = invariant_code(&profile, fields[0])?;
                match value {
                    Some(value) => text(&profile, DateSystem::System1900, value, &code),
                    None => text_of_text("t", &code, &profile),
                }
            };
            let ours = [Some(1.5), Some(45000.5), Some(-3.0), None].map(|value| match shown(value) {
                Err(Failure::Value) => "#".to_owned(),
                other => other.unwrap_or_else(|_| "not modelled".to_owned()),
            });
            if ours[..] != fields[1..] {
                wrong.push(format!("{line:?}, ours {ours:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
