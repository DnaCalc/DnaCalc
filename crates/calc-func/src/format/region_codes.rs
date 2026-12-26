//! A format code as a region writes it. TEXT reads its code in the letters of the Windows region: `T.M.JJJJ` in
//! Germany and Switzerland, `jj/mm/aaaa` in France, `gg.aa.yyyy` in Turkey, where the letters of the invariant code
//! that the region does not use are literals (`d mmmm yyyy` is "d 00 yyyy" in Germany, whose `m` is the minute alone).
//! Excel 16.0.20625 under nine regions, docs/research/locale-regions-2026-12-23. Eleven more languages have the letters
//! that Microsoft documents ([`letters`]). The other regions are read as the invariant code is.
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
    /// The words that write the General format. The first is the region's own; where Excel has not been asked
    /// whether it reads the invariant word too, that one is kept.
    general: &'static [&'static str],
    /// Each letter and the invariant letter it writes. A small letter alone stands for both cases.
    fields: &'static [(char, char)],
}

impl Letters {
    fn field(&self, c: char) -> Option<char> {
        let find = |c| self.fields.iter().find(|&&(letter, _)| letter == c).map(|&(_, field)| field);
        find(c).or_else(|| find(c.to_lowercase().next()?))
    }
}

/// The letters of a region, where they are known. Germany, Switzerland, France, Turkey and Japan are Excel's own answers
/// (docs/research/locale-regions-2026-12-23). The others are the codes of Microsoft's page of the TEXT function in
/// the region's language (support.microsoft.com, read 2026-12-24): `DD/MM/AA` in Portuguese and Spanish, `GG/MM/AA`
/// in Italian, `RR-MM-DD` and `GG:MM` in Polish, `DD-MM-JJ` and `UU:MM` in Dutch, `ÅÅÅÅ-MM-DD` in Swedish, `DD-MM-ÅÅ` and
/// `TT:MM` in Danish and Norwegian, `P.K.VVVV` in Finnish, `DD. MM. RRRR` in Czech, `ÉÉÉÉ.HH.NN.` and `ÓÓ:PP` in
/// Hungarian, `ДД.ММ.ГГ` and `ЧЧ:ММ` in Russian. Values that Excel saved in public workbooks agree: `mmm/aa` is
/// "set/25" in Brazil, `dd/mm/aaaa` "06/11/2026" in Portugal and "19/09/2026" in Mexico, `gg/mm/aaaa` "00/01/1900"
/// in Italy, `d.mm.rrrr` "23.06.2025" in Poland and `ÅÅÅÅ` "2016" in Sweden. The Swedish and Finnish pages write the hour
/// as `T` in one place and `H` in another; both are read.
///
/// The German page writes the minute as `MM` beside the hour or the second (`H:MM AM/PM`), and a workbook saved under
/// de-CH shows "09:05" for `HH:MM`: a German `M` is the month or the minute as the invariant letter is. `m` is the
/// minute alone.
fn letters(id: LocaleId) -> Option<Letters> {
    let (general, fields): (&[&str], &[(char, char)]) = match id {
        LocaleId::DeDe | LocaleId::DeCh => {
            (&["Standard"], &[('t', 'd'), ('M', 'm'), ('m', MINUTE), ('j', 'y'), ('h', 'h'), ('s', 's')])
        }
        LocaleId::FrFr => (&["Standard"], &[('j', 'd'), ('m', 'm'), ('a', 'y'), ('h', 'h'), ('s', 's')]),
        LocaleId::TrTr => {
            (&["Genel"], &[('g', 'd'), ('a', MONTH), ('y', 'y'), ('s', 'h'), ('d', MINUTE), ('n', 's')])
        }
        LocaleId::JaJp => (&["G/標準"], &[('d', 'd'), ('m', 'm'), ('y', 'y'), ('h', 'h'), ('s', 's')]),
        LocaleId::PtBr | LocaleId::PtPt => {
            (&["Geral", "General"], &[('d', 'd'), ('m', 'm'), ('a', 'y'), ('h', 'h'), ('s', 's')])
        }
        LocaleId::EsEs | LocaleId::EsMx => {
            (&["Estándar", "General"], &[('d', 'd'), ('m', 'm'), ('a', 'y'), ('h', 'h'), ('s', 's')])
        }
        // A workbook saved in Colombia shows "30-noviembre-2026" for `dd-mmmm-yyyy`; whether `a` is the year there too
        // has not been asked, so both are read.
        LocaleId::EsCo | LocaleId::EsCl | LocaleId::EsAr => (
            &["Estándar", "General"],
            &[('d', 'd'), ('m', 'm'), ('y', 'y'), ('a', 'y'), ('h', 'h'), ('s', 's')],
        ),
        LocaleId::ItIt => (&["Standard", "General"], &[('g', 'd'), ('m', 'm'), ('a', 'y'), ('h', 'h'), ('s', 's')]),
        LocaleId::PlPl => (&["Standardowy", "General"], &[('d', 'd'), ('m', 'm'), ('r', 'y'), ('g', 'h'), ('s', 's')]),
        LocaleId::NlNl => (&["Standaard", "General"], &[('d', 'd'), ('m', 'm'), ('j', 'y'), ('u', 'h'), ('s', 's')]),
        LocaleId::SvSe => {
            (&["Standard", "General"], &[('d', 'd'), ('m', 'm'), ('å', 'y'), ('t', 'h'), ('h', 'h'), ('s', 's')])
        }
        LocaleId::DaDk | LocaleId::NbNo | LocaleId::NnNo => {
            (&["Standard", "General"], &[('d', 'd'), ('m', 'm'), ('å', 'y'), ('t', 'h'), ('s', 's')])
        }
        LocaleId::FiFi => (
            &["Yleinen", "General"],
            &[('p', 'd'), ('k', MONTH), ('v', 'y'), ('t', 'h'), ('h', 'h'), ('m', MINUTE), ('s', 's')],
        ),
        LocaleId::CsCz => (&["Všeobecný", "General"], &[('d', 'd'), ('m', 'm'), ('r', 'y'), ('h', 'h'), ('s', 's')]),
        LocaleId::HuHu => (
            &["Normál", "General"],
            &[('n', 'd'), ('h', MONTH), ('é', 'y'), ('ó', 'h'), ('p', MINUTE), ('m', 's')],
        ),
        LocaleId::RuRu => (&["Основной", "General"], &[('д', 'd'), ('м', 'm'), ('г', 'y'), ('ч', 'h'), ('с', 's')]),
        _ => return None,
    };
    Some(Letters { general, fields })
}

/// `code` in the letters of the profile's region as the invariant code. `n` or `N` that is neither quoted nor
/// escaped is #VALUE! where it is no field ("0 n", and "Standard" under the English regions, "General" under the others;
/// Excel 16.0.20625, kept set functions-text-letter-n).
pub(crate) fn invariant<'a>(profile: &FormatProfile, code: &'a str) -> Result<Cow<'a, str>, Failure> {
    let region = letters(profile.id);
    if region.is_none() && !code.contains(['n', 'N', MONTH, MINUTE, SLASH]) {
        return Ok(Cow::Borrowed(code));
    }
    let general = region.as_ref().map_or(&["General"][..], |region| region.general);
    let field = region.as_ref().map(|region| |c| region.field(c));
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
            // A character of the marks' own is a literal.
            MONTH | MINUTE | SLASH => {
                out.extend(['\\', c]);
                at += 1;
                continue;
            }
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
            _ => {
                if let Some(general) = general.iter().find(|&general| begins(at, general)) {
                    out.push_str("General");
                    at += general.chars().count();
                    continue;
                }
                0
            }
        };
        if taken > 0 {
            let end = (at + taken).min(chars.len());
            out.extend(&chars[at..end]);
            at = end;
            continue;
        }
        let run = chars[at..].iter().take_while(|&&x| x == c).count();
        // A letter with a mark is the region's letter without it.
        let unmarked = field.is_some_and(|field| field(c).is_none()).then(|| super::accents::letter(c)).flatten();
        let c = unmarked.unwrap_or(c);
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
