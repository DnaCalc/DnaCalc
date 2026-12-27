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

/// The seven Thai letters that write a date's fields in every region, in Thai digits and names, and the marks
/// that stand for them behind [`invariant`]: day, month, year of the Buddhist and of the common era, hour, minute and
/// second. Excel 16.0.20729 under fourteen regions, asked for one and for four of each (dc-57tm1). A cell's number
/// format has not been asked and keeps them as literals.
const THAI: [char; 7] = ['ว', 'ด', 'ป', 'ค', 'ช', 'น', 'ท'];
/// The first of the marks of the Thai fields, [`THAI`]'s order.
const THAI_MARK: u32 = 0xE010;

/// Whether the region decides what an unquoted character of `code` is: a Thai letter of a date's field, and a letter
/// with a mark that some languages have as a letter of their own.
pub(crate) fn reads_region(code: &str) -> bool {
    !code.contains(['"', '\\'])
        && code.chars().any(|c| THAI.contains(&c) || c.to_lowercase().any(|c| "ñğşęńśšêđếềểễệ".contains(c)))
}

/// Which of the [`THAI`] fields `c` marks.
pub(super) fn thai_field(c: char) -> Option<u8> {
    u32::from(c).checked_sub(THAI_MARK).filter(|&at| at < 7).map(|at| at as u8)
}

/// The letters with a mark that are letters of their own in the region's language, and so no token of a code
/// (Excel 16.0.20729 under each of these regions, asked for 1,158 characters).
fn own_letters(id: LocaleId) -> &'static str {
    match id {
        LocaleId::EsEs => "ñ",
        LocaleId::DaDk | LocaleId::SvSe => "åä",
        LocaleId::TrTr => "ğş",
        LocaleId::HuHu => "öő",
        LocaleId::PlPl => "ąęńś",
        LocaleId::CsCz => "řš",
        _ => "",
    }
}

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
        // `N` is no field where `n` is one (Turkey's second, Hungary's day).
        find(c).or_else(|| if c == 'N' { None } else { find(c.to_lowercase().next()?) })
    }

    /// The field of a letter with a mark, or of the letter without the mark that the region's has: `ä` is the
    /// Spanish year, `ţ` the German day, `ḿ` the German month (never the minute) and `o` the Hungarian hour.
    fn marked(&self, c: char, own: &str) -> Option<char> {
        if matches!(c, 'N' | 'e' | 'E' | 'b' | 'B' | 'g' | 'G') {
            return None;
        }
        self.fields.iter().find(|&&(letter, _)| !own.contains(letter) && super::accents::marks(c, letter)).map(|&(_, field)| field)
    }
}

/// The letters of a region, where they are known. Germany, Switzerland, France, Turkey and Japan are Excel's own answers
/// (docs/research/locale-regions-2026-12-23). The others are the codes of Microsoft's page of the TEXT function in
/// the region's language (support.microsoft.com, read 2026-12-24): `DD/MM/AA` in Portuguese and Spanish, `GG/MM/AA`
/// in Italian, `RR-MM-DD` and `GG:MM` in Polish, `DD-MM-JJ` and `UU:MM` in Dutch, `ÅÅÅÅ-MM-DD` in Swedish, `DD-MM-ÅÅ` and
/// `TT:MM` in Danish and Norwegian, `P.K.VVVV` in Finnish, `DD. MM. RRRR` in Czech, `ÉÉÉÉ.HH.NN.` and `ÓÓ:PP` in
/// Hungarian, `ДД.ММ.ГГ` and `ЧЧ:ММ` in Russian. Values that Excel saved in public workbooks agree: `mmm/aa` is
/// "set/25" in Brazil, `dd/mm/aaaa` "06/11/2026" in Portugal and "19/09/2026" in Mexico, `gg/mm/aaaa` "00/01/1900"
/// in Italy, `d.mm.rrrr` "23.06.2025" in Poland and `ÅÅÅÅ` "2016" in Sweden. The Finnish page writes the hour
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
        // Excel itself (16.0.20729): `h` is a literal, and `m` the minute alone, as in Germany.
        LocaleId::SvSe => {
            (&["Standard", "General"], &[('d', 'd'), ('M', 'm'), ('m', MINUTE), ('å', 'y'), ('t', 'h'), ('s', 's')])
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
    let mark = |c: char| matches!(c, MONTH | MINUTE | SLASH) || thai_field(c).is_some();
    if region.is_none() && !code.contains(|c| matches!(c, 'n' | 'N') || THAI.contains(&c) || mark(c)) {
        return Ok(Cow::Borrowed(code));
    }
    let general = region.as_ref().map_or(&["General"][..], |region| region.general);
    let own = own_letters(profile.id);
    let is_own = |c: char| !c.is_ascii() && c.to_lowercase().all(|c| own.contains(c));
    let field = region.as_ref().map(|region| move |c| {
        region.field(c).or_else(|| if is_own(c) { None } else { region.marked(c, own) })
    });
    // Where the point is the date separator it is what `:` is: a run of it is one and no digit follows it, so
    // "0.00" is #VALUE! in Hungary, Poland and Czechia, whatever the number.
    let date_point = profile.date_separator == "."
        && profile.format_code_decimal_token != "."
        && profile.format_code_group_token != ".";
    // Japan's own escape is `!`, and its `\\` is the yen sign, as it was in the Japanese character set.
    let japan = profile.id == LocaleId::JaJp;
    let mut after_point = false;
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
            '!' if japan => {
                out.push('\\');
                out.extend(chars.get(at + 1));
                at += 2;
                continue;
            }
            '\\' if japan => {
                out.extend(['\\', '\u{a5}']);
                at += 1;
                continue;
            }
            '\\' | '_' | '*' => 2,
            '.' if date_point => {
                after_point = true;
                out.push('.');
                at += chars[at..].iter().take_while(|&&x| x == '.').count();
                continue;
            }
            '0'..='9' | '#' | '?' if after_point => return Err(Failure::Value),
            // A character of the marks' own is a literal.
            _ if mark(c) => {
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
        if let Some(thai) = THAI.iter().position(|&letter| letter == c) {
            in_date = true;
            out.extend(std::iter::repeat_n(char::from_u32(THAI_MARK + thai as u32).expect("a private character"), run));
            at += run;
            continue;
        }
        // Spain, whose `a` is the year, writes the weekday with `o`: "oooo" is miércoles. That three write the short
        // name, as three `a` do elsewhere, has not been asked.
        if profile.id == LocaleId::EsEs && run >= 3 && super::accents::marks(c, 'o') {
            in_date = true;
            out.extend(std::iter::repeat_n('a', run));
            at += run;
            continue;
        }
        after_point &= c != ';';
        in_date = c != ';' && (in_date || field.is_some_and(|field| field(c).is_some()));
        match field.and_then(|field| field(c)) {
            // A run of minutes shows two digits at most: "mmmm" is 00.
            Some(MINUTE) => out.extend(std::iter::repeat_n(MINUTE, run.min(2))),
            Some(letter) => out.extend(std::iter::repeat_n(letter, run)),
            None if matches!(c, 'n' | 'N') => return Err(Failure::Value),
            None if own_slash && in_date && c == '/' => out.extend(std::iter::repeat_n(SLASH, run)),
            None if field.is_some()
                && (is_own(c) || "dmyhsDMYHS".contains(super::accents::letter(c).filter(|_| !c.is_ascii()).unwrap_or(c))) =>
            {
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
