//! The Thai letters of a date. Excel 16.0.20729 en-ZA reads seven Thai letters that are neither quoted nor escaped as the
//! fields of a date and a time, among the letters of the invariant code or alone: `วว/ดด/ปปปป` writes ๐๙/๐๕/๒๕๖๖ for
//! 9 May 2023. Asked for 309 codes with seven numbers and a text each on 2026-12-27 (`thai_excel.tsv`), and for one and four
//! of each letter under 13 regions, which all write the same (the kept sets functions-text-letters-*); dc-57tm1. A cell's number
//! format follows the same rules.
//!
//! - `ว` day, `ด` month (the minute where an `m` would be), `ป` year of the Buddhist era, `ค` year of the common era, `ช`
//!   hour, `น` minute and never a month, `ท` second. `[ช]` is the elapsed hour; `[น]` and `[ท]` are refused.
//! - Without a tag their digits and names are Thai, under B1 and B2 and beside `[DBNum1]` too; the digits of a second's parts
//!   are not. With any `[$...]` tag, a currency's too, they are the tag's, and the Buddhist year is the tag's own year.
//! - Four letters or more write the long name; five are no first letter as `mmmmm` is.
//! - An hour that AM/PM makes one of twelve writes nothing.
//! - The fields that `[ช]` makes elapsed have its digits, whatever their letter.

use super::numerals::NumberingStyle;

/// The language of the names without a tag.
pub(super) const THAI: u32 = 0x041e;

/// The invariant letter of the field that `c` writes.
pub(super) fn field(c: char) -> Option<char> {
    Some(match c {
        'ว' => 'd',
        'ด' => 'm',
        'ป' => 'b',
        'ค' => 'y',
        'ช' => 'h',
        'น' => super::region_codes::MINUTE,
        'ท' => 's',
        _ => return None,
    })
}

/// Whether the inside of a bracket is the elapsed hour.
pub(super) fn is_elapsed(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|c| c == 'ช')
}

pub(super) fn digits() -> Option<NumberingStyle> {
    NumberingStyle::from_locale(0x0d00_0000)
}

#[cfg(test)]
mod tests {
    use crate::format::{Failure, invariant_code, text, text_of_text};
    use crate::locale::{DateSystem, LocaleId, format_profile};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_thai_letters_of_a_date_write_as_in_excel() {
        let profile = format_profile(LocaleId::EnZa).with_separators(".", "\u{a0}").unwrap();
        let (mut values, mut wrong, mut asked, mut not_modelled) = (Vec::new(), Vec::new(), 0, 0);
        for line in include_str!("thai_excel.tsv").lines().filter(|line| !line.starts_with("# ")) {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields[0] == "V" {
                values = fields[1..].iter().map(|value| value.parse::<f64>().unwrap()).collect();
                continue;
            }
            let shown = |value: Option<f64>| {
                let code = invariant_code(&profile, fields[0])?;
                match value {
                    Some(value) => text(&profile, DateSystem::System1900, value, &code),
                    None => text_of_text("t", &code, &profile),
                }
            };
            for (value, excel) in values.iter().copied().map(Some).chain([None]).zip(&fields[1..]) {
                asked += 1;
                match shown(value) {
                    Err(Failure::NotModelled) => not_modelled += 1,
                    ours => {
                        let ours = ours.unwrap_or_else(|_| "#".to_owned());
                        if ours != *excel {
                            wrong.push(format!("{} of {value:?}: Excel {excel:?}, ours {ours:?}", fields[0]));
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty() && asked > 2000 && not_modelled <= 24, "{asked} asked, {not_modelled} not modelled\n{}", wrong.join("\n"));
    }
}
