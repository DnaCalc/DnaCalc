//! A format code as a region writes it. TEXT reads its code in the letters of the Windows region: `T.M.JJJJ` in
//! Germany and Switzerland, `jj/mm/aaaa` in France, `gg.aa.yyyy` in Turkey, where the letters of the invariant code
//! that the region does not use are literals (`d mmmm yyyy` is "d 00 yyyy" in Germany, whose `m` is the minute alone).
//! Excel 16.0.20625 under nine regions, docs/research/locale-regions-2026-12-23. The other regions are read
//! as the invariant code is until their letters are asked.
//!
//! [`invariant`] writes the invariant code for it; where a region has separate letters for the month and the minute,
//! those are [`MONTH`] and [`MINUTE`], which no neighbour changes.

use std::borrow::Cow;

use super::Failure;
use crate::locale::{FormatProfile, LocaleId};

/// The month, whatever stands beside it.
pub(super) const MONTH: char = '\u{E000}';
/// The minute, whatever stands beside it.
pub(super) const MINUTE: char = '\u{E001}';

/// A slash that is no date separator.
pub(super) const SLASH: char = '\u{E002}';

struct Letters {
    general: &'static str,
    field: fn(char) -> Option<char>,
}

fn german(c: char) -> Option<char> {
    Some(match c {
        'T' | 't' => 'd',
        'M' => MONTH,
        'm' => MINUTE,
        'J' | 'j' => 'y',
        'H' | 'h' => 'h',
        'S' | 's' => 's',
        _ => return None,
    })
}

fn french(c: char) -> Option<char> {
    Some(match c {
        'J' | 'j' => 'd',
        'M' | 'm' => 'm',
        'A' | 'a' => 'y',
        'H' | 'h' => 'h',
        'S' | 's' => 's',
        _ => return None,
    })
}

fn turkish(c: char) -> Option<char> {
    Some(match c {
        'G' | 'g' => 'd',
        'A' | 'a' => MONTH,
        'Y' | 'y' => 'y',
        'S' | 's' => 'h',
        'D' | 'd' => MINUTE,
        'N' | 'n' => 's',
        _ => return None,
    })
}

fn letters(id: LocaleId) -> Option<Letters> {
    Some(match id {
        LocaleId::DeDe | LocaleId::DeCh => Letters { general: "Standard", field: german },
        LocaleId::FrFr => Letters { general: "Standard", field: french },
        LocaleId::TrTr => Letters { general: "Genel", field: turkish },
        LocaleId::JaJp => Letters { general: "G/標準", field: |c| "dmyhs".contains(c.to_ascii_lowercase()).then_some(c) },
        _ => return None,
    })
}

/// `code` in the letters of the profile's region as the invariant code. `n` or `N` that is neither quoted nor
/// escaped is #VALUE! where it is no field ("0 n", and "Standard" under the English regions, "General" under the others;
/// Excel 16.0.20625, kept set functions-text-letter-n).
pub(crate) fn invariant<'a>(profile: &FormatProfile, code: &'a str) -> Result<Cow<'a, str>, Failure> {
    let region = letters(profile.id);
    if region.is_none() && !code.contains(['n', 'N']) {
        return Ok(Cow::Borrowed(code));
    }
    let general = region.as_ref().map_or("General", |region| region.general);
    let field = region.as_ref().map(|region| region.field);
    let chars: Vec<char> = code.chars().collect();
    let begins = |at: usize, word: &str| {
        let mut rest = chars[at..].iter();
        word.chars().all(|c| rest.next().is_some_and(|r| r.to_lowercase().eq(c.to_lowercase())))
    };
    // `/` after a field is the date separator, but the character where the region has another ("0/d/yyyy" of `m/d/yyyy`
    // in Germany). Before one it is a fraction's, which no date can follow: "dd/mm/yyyy" is #VALUE! there.
    let own_slash = field.is_some() && profile.date_separator != "/";
    let mut in_date = false;
    let mut out = String::with_capacity(code.len());
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let taken = match c {
            '"' => chars[at + 1..].iter().position(|&c| c == '"').map_or(chars.len() - at, |end| end + 2),
            '\\' | '_' | '*' => 2,
            '[' => {
                let end = chars[at..].iter().position(|&c| c == ']').map_or(chars.len() - at, |end| end + 1);
                // [h], [mm] and [ss] in the region's letter.
                if let Some(field) = field
                    && end > 2
                    && chars[at + 1..at + end - 1].iter().all(|x| x.eq_ignore_ascii_case(&chars[at + 1]))
                    && let Some(unit) = field(chars[at + 1])
                {
                    let unit = if unit == MINUTE { 'm' } else { unit };
                    out.push('[');
                    out.extend(std::iter::repeat_n(unit, end - 2));
                    out.push(']');
                    at += end;
                    continue;
                }
                end
            }
            _ if begins(at, "AM/PM") => 5,
            _ if begins(at, "A/P") => 3,
            _ if begins(at, general) => {
                out.push_str("General");
                at += general.chars().count();
                continue;
            }
            _ => 0,
        };
        if taken > 0 {
            let end = (at + taken).min(chars.len());
            out.extend(&chars[at..end]);
            at = end;
            continue;
        }
        let run = chars[at..].iter().take_while(|&&x| x == c).count();
        in_date = c != ';' && (in_date || field.is_some_and(|field| field(c).is_some()));
        match field.and_then(|field| field(c)) {
            // A run of minutes shows two digits at most: "mmmm" is 00.
            Some(MINUTE) => out.extend(std::iter::repeat_n(MINUTE, run.min(2))),
            Some(letter) => out.extend(std::iter::repeat_n(letter, run)),
            None if matches!(c, 'n' | 'N') => return Err(Failure::Value),
            None if own_slash && in_date && c == '/' => out.extend(std::iter::repeat_n(SLASH, run)),
            None if field.is_some() && "dmyhsDMYHS".contains(c) => {
                for _ in 0..run {
                    out.extend(['\\', c]);
                }
            }
            None => out.extend(std::iter::repeat_n(c, run)),
        }
        at += run;
    }
    Ok(Cow::Owned(out))
}
