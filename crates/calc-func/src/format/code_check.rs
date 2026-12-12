//! Whether Excel accepts a format code at all (lane fxc2, dc-l9ro1; Excel 16.0.20625 en-ZA through
//! Touchstone, 2026-12-12). Excel reads the whole code before it formats anything: a code it
//! rejects is #VALUE! for every value, a number, a text or a logical (TEXT("a", "0Y") is #VALUE!,
//! as is TEXT(1, "0Y")). Measured on every code of one to three characters over
//! `0 # ? 1 . , space / _ - % E e @ ; " \ * a b c X Y Z` (14,424 codes, 2,623 more drawn by the
//! deep fuzzer), with text, numbers and logicals.
//!
//! The rule is one pass over each section. The section takes a kind from its first typed token: a
//! number token (`0 # ? 1-9`, the decimal point, `%`, `E+` `E-`), a date token (`y`, `b`, `e`,
//! `d`, `m`, `h`, `s`, `aaa`, `AM/PM`, `A/P`, an elapsed `[h]`) or the text placeholder `@`, and a
//! token of another kind rejects the code. After a date token the decimal point is a literal or
//! starts fractional seconds, which take `0`s only (`Y.0`; `Y.#` and `Y.1` are rejected), and `/` is
//! a date separator. In a number section `/` is a fraction: a digit or the point must stand before
//! it and a digit after it (`./0` and `0/a0` are accepted, `%/0`, `-/0` and `0/a` are not); a `/`
//! with no kind before it is rejected (`/0`, `X/Y`). An exponent takes a digit before it and one
//! after it (`E-0` and `0E-` are rejected). A calendar prefix (`B1`, `B2` first in the section, one
//! after another allowed) takes no digit after it. A `_`, `*` or `\` with nothing after it, an
//! unclosed quote, a bare `E` and a text section that is not the last one are rejected. The
//! fraction readers add their own rejections (`# ?/?`, `0 0/0`, `0//0`), which TEXT of a text
//! value applies too.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Date,
    Text,
}

/// Whether Excel rejects `code`, whose decimal point is `decimal`.
pub(crate) fn rejected(code: &str, decimal: char) -> bool {
    let chars: Vec<char> = code.chars().collect();
    let mut sections: Vec<&[char]> = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '"' => match chars[at + 1..].iter().position(|&c| c == '"') {
                Some(close) => at += close + 2,
                None => return true,
            },
            '\\' | '_' | '*' => at += 2,
            '[' => match chars[at + 1..].iter().position(|&c| c == ']') {
                Some(close) => at += close + 2,
                None => at += 1,
            },
            ';' => {
                sections.push(&chars[start..at]);
                at += 1;
                start = at;
            }
            _ => at += 1,
        }
    }
    sections.push(&chars[start.min(chars.len())..]);
    let last = sections.len() - 1;
    sections.iter().enumerate().any(|(index, section)| match section_kind(section, decimal) {
        Err(()) => true,
        Ok(kind) => kind == Some(Kind::Text) && index < last,
    })
}

/// The kind of one section, or `Err` when Excel rejects it.
fn section_kind(section: &[char], decimal: char) -> Result<Option<Kind>, ()> {
    let mut kind: Option<Kind> = None;
    let mut calendar = false;
    // A date section's decimal point, then the `0`s of fractional seconds after it.
    let mut seconds_point = false;
    // A number token that can stand before a fraction's `/`: a digit or the point.
    let mut digit_or_point = false;
    // A fraction's `/` or an exponent waiting for a digit after it.
    let mut open_slash = false;
    let mut open_exponent = false;
    let mut digit_seen = false;
    let mut first = true;
    let mut at = 0;
    let n = section.len();
    let lower = |i: usize| section.get(i).map(|c| c.to_ascii_lowercase());
    while at < n {
        let c = section[at];
        let was_first = first;
        first = false;
        let mut point_now = false;
        match c {
            '"' => match section[at + 1..].iter().position(|&q| q == '"') {
                Some(close) => at += close + 2,
                None => return Err(()),
            },
            '\\' | '_' | '*' => {
                if at + 1 >= n {
                    return Err(());
                }
                at += 2;
            }
            '[' => {
                let close = section[at + 1..].iter().position(|&q| q == ']').map(|p| at + 1 + p);
                let Some(close) = close else {
                    at += 1;
                    continue;
                };
                let inner: String = section[at + 1..close].iter().collect::<String>().to_ascii_lowercase();
                if !inner.is_empty() && inner.chars().all(|c| matches!(c, 'h' | 'm' | 's')) {
                    date(&mut kind)?;
                }
                // Colors, conditions and locale tags leave the section's kind as it is.
                first = was_first;
                at = close + 1;
            }
            '0' | '#' | '?' | '1'..='9' => {
                if calendar {
                    return Err(());
                }
                if kind == Some(Kind::Date) && c == '0' && seconds_point {
                    point_now = true;
                } else {
                    number(&mut kind)?;
                    digit_or_point = true;
                    digit_seen = true;
                    open_slash = false;
                    open_exponent = false;
                }
                at += 1;
            }
            '%' => {
                number(&mut kind)?;
                at += 1;
            }
            _ if c == decimal => {
                if kind == Some(Kind::Date) || calendar {
                    point_now = kind == Some(Kind::Date);
                } else {
                    number(&mut kind)?;
                    digit_or_point = true;
                }
                at += 1;
            }
            // An exponent takes a digit before it and one after it (`E-0` and `0E-` are rejected).
            'E' => {
                if !matches!(section.get(at + 1), Some('+' | '-')) || !digit_seen {
                    return Err(());
                }
                number(&mut kind)?;
                open_exponent = true;
                at += 2;
            }
            '@' => {
                match kind {
                    Some(Kind::Number | Kind::Date) => return Err(()),
                    _ => kind = Some(Kind::Text),
                }
                at += 1;
            }
            '/' => {
                match kind {
                    Some(Kind::Text) => return Err(()),
                    Some(Kind::Number) => {
                        if !digit_or_point {
                            return Err(());
                        }
                        open_slash = true;
                    }
                    None if !calendar => return Err(()),
                    _ => {}
                }
                at += 1;
            }
            // A prefix may follow another (`b1B1yyyy-mm-dd`).
            'b' | 'B' if was_first && matches!(section.get(at + 1), Some('1' | '2')) => {
                calendar = true;
                first = true;
                at += 2;
            }
            _ if section[at..].iter().take(7).collect::<String>().eq_ignore_ascii_case("general") => {
                at += 7;
            }
            _ if lower(at) == Some('a') => {
                let run = section[at..].iter().take_while(|&&x| x == c).count();
                let am_pm = section[at..].iter().take(5).collect::<String>().eq_ignore_ascii_case("am/pm");
                let a_p = section[at..].iter().take(3).collect::<String>().eq_ignore_ascii_case("a/p");
                if am_pm || a_p || run >= 3 {
                    date(&mut kind)?;
                    at += if am_pm { 5 } else if a_p { 3 } else { run };
                } else {
                    at += 1;
                }
            }
            _ if matches!(lower(at), Some('y' | 'b' | 'e' | 'd' | 'm' | 'h' | 's')) => {
                date(&mut kind)?;
                at += 1;
            }
            _ => at += 1,
        }
        seconds_point = point_now;
    }
    if open_slash || open_exponent {
        return Err(());
    }
    Ok(kind)
}

fn number(kind: &mut Option<Kind>) -> Result<(), ()> {
    match kind {
        Some(Kind::Date | Kind::Text) => Err(()),
        _ => {
            *kind = Some(Kind::Number);
            Ok(())
        }
    }
}

fn date(kind: &mut Option<Kind>) -> Result<(), ()> {
    match kind {
        Some(Kind::Number | Kind::Text) => Err(()),
        _ => {
            *kind = Some(Kind::Date);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::rejected;

    // Excel 16.0.20625 en-ZA through Touchstone (lane fxc2, 2026-12-12): TEXT("a", code).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn codes_excel_rejects() {
        for code in [
            "_", "4_", "-_", "*", "\\", "\"", "/", "/0", "X/Y", "%/0", "-/0", "0/a", "0/", "E", "0E", "aE", "Y0", "0Y",
            "Y1", "1Y", "e0", "0e", ".Y", "Y.#", "Y.1", "b10", "b1#", "@0", "0@", "@.", "@%", "Y@", "@Y", "@;", "@;0",
            "c/ac./c", "1e2", "/4_YXZab-1", "E-0", "0E-", "%E-", "E-;", "Y2a", "5b", "40ab", " b1", "/Y", "/b",
        ] {
            assert!(rejected(code, '.'), "{code:?} is rejected by Excel");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn codes_excel_accepts() {
        for code in [
            "", " ", "a", "aa", "aaa", "0", "1", ".", "%", "@", "@@", ";@", ";;;", "Y.", "Y.0", "e.0", "b.0", "Y/", "b1",
            "b1%", "b1.", "b1/", "b1@", "b1Y", "./0", "0/0", "1/0", "_/0", "0_/", "43,-1/02", "34/ Z3014", ".5X32a/5",
            "_ b.c", "b,", "-__b_X.", "aY", "hh:mm:ss", "[h]:mm:ss", "0.00;-0.00;\"zero\";@", "yyyy-mm-dd", "General",
            "0.0E+0", "\"@\"", "0 \"h\"", "b1B1yyyy-mm-dd", "[$-41E]B1bbbb",
        ] {
            assert!(!rejected(code, '.'), "{code:?} is accepted by Excel");
        }
    }
}
