//! Formula text as the region writes it (`FormulaLocal`, `RefersToLocal`): `=SUM(1,5;A1;{1,5\2;3\4})` where the comma is the
//! decimal separator. The names of functions are English, as in an English Excel under any region.
use calc_fml::FormatProfile;
use calc_fml::syntax::{TokenKind, lex};

/// The separators of the region in a formula.
#[derive(Clone, Copy)]
struct Marks {
    decimal: char,
    list: char,
    column: char,
}

fn marks(profile: Option<FormatProfile>) -> Option<Marks> {
    let profile = profile?;
    let of = |text: &str| text.chars().next();
    let own = Marks { decimal: of(profile.decimal_separator)?, list: of(profile.list_separator)?, column: column_separator(&profile) };
    (own.decimal != '.' || own.list != ',').then_some(own)
}

/// What stands between the columns of an array constant.
pub(super) fn column_separator(profile: &FormatProfile) -> char {
    if profile.decimal_separator == "," { '\\' } else { ',' }
}

/// The formula `text` as the region writes it.
pub(super) fn shown(profile: Option<FormatProfile>, text: String) -> String {
    let Some(marks) = marks(profile).filter(|_| text.starts_with('=')) else { return text };
    let mut inside = false;
    lex(&text).iter().map(|token| match token.kind() {
        TokenKind::Number => token.text().replace('.', &marks.decimal.to_string()),
        TokenKind::Comma => if inside { marks.column } else { marks.list }.to_string(),
        // `[[#Totals],[Qty]]` alone, or in one token with the table's name before it.
        kind if !matches!(kind, TokenKind::StringLiteral | TokenKind::QuotedIdentifier) && token.text().contains("],[") => {
            token.text().replace("],[", &format!("]{}[", marks.list))
        }
        kind => {
            inside = (inside || kind == TokenKind::LBrace) && kind != TokenKind::RBrace;
            token.text().to_owned()
        }
    }).collect()
}

/// What `text`, a formula as the region writes it, says in US English. `None`: it is no formula in this region.
pub(super) fn read(profile: Option<FormatProfile>, text: &str) -> Option<String> {
    let Some(marks) = marks(profile).filter(|_| text.starts_with('=')) else { return Some(text.to_owned()) };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut inside = false;
    while let Some(c) = rest.chars().next() {
        let digits = |text: &str| text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
        let taken = match c {
            '"' | '\'' => {
                // A doubled quote ends one text and begins the next, which comes to the same.
                let end = rest[1..].find(c)? + 2;
                out.push_str(&rest[..end]);
                end
            }
            '[' => {
                let mut depth = 0;
                let end = rest.char_indices().find_map(|(at, c)| {
                    depth += i32::from(c == '[') - i32::from(c == ']');
                    (depth == 0).then_some(at + 1)
                })?;
                out.push_str(&rest[..end].replace(&format!("]{}[", marks.list), "],["));
                end
            }
            _ if c.is_alphabetic() || matches!(c, '_' | '$') || (c == '\\' && !inside) => {
                let end = rest.char_indices().skip(1).find(|(_, c)| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '$' | '\\' | '?')))
                    .map_or(rest.len(), |(at, _)| at);
                out.push_str(&rest[..end]);
                end
            }
            _ if c.is_ascii_digit() || (c == marks.decimal && rest[c.len_utf8()..].starts_with(|c: char| c.is_ascii_digit())) => {
                let mut end = digits(rest);
                out.push_str(&rest[..end]);
                if let Some(fraction) = rest[end..].strip_prefix(marks.decimal) {
                    out.push('.');
                    out.push_str(&fraction[..digits(fraction)]);
                    end = rest.len() - fraction.len() + digits(fraction);
                }
                let power = rest[end..].strip_prefix(['e', 'E']).map(|rest| rest.strip_prefix(['+', '-']).unwrap_or(rest));
                if let Some(power) = power.filter(|power| power.starts_with(|c: char| c.is_ascii_digit())) {
                    let last = rest.len() - power.len() + digits(power);
                    out.push_str(&rest[end..last]);
                    end = last;
                }
                end
            }
            _ if inside && c == marks.column => {
                out.push(',');
                c.len_utf8()
            }
            _ if !inside && c == marks.list => {
                out.push(',');
                c.len_utf8()
            }
            // `1.5` and `1,5;2` where they are no number and no list.
            '.' | ',' | ';' if !(inside && c == ';') => return None,
            _ => {
                inside = (inside || c == '{') && c != '}';
                out.push(c);
                c.len_utf8()
            }
        };
        rest = &rest[taken..];
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{read, shown};

    #[test]
    fn a_formula_in_the_region_s_separators() {
        let region = calc_fml::FormatProfile::for_culture("en-ZA").unwrap().with_separators(",", ".");
        for (own, us) in [
            ("=SUM(1,5;A1;{1,5\\2;3\\4})", "=SUM(1.5,A1,{1.5,2;3,4})"),
            ("=NORM.DIST(A1;,5;1,5E-3;TRUE)&\"1.5,2\"", "=NORM.DIST(A1,.5,1.5E-3,TRUE)&\"1.5,2\""),
            ("='a,b.c'!A1+Sales[[#Totals];[Qty]]", "='a,b.c'!A1+Sales[[#Totals],[Qty]]"),
            ("=1:3 (A1;B2)", "=1:3 (A1,B2)"),
        ] {
            assert_eq!(read(region, own).as_deref(), Some(us), "{own}");
            assert_eq!(shown(region, us.to_owned()), own, "{us}");
        }
        // Excel 16.0.20729: `=SUM(1,2)` is the sum of one number, and `=1.5+1` no formula.
        assert_eq!(read(region, "=SUM(1,2)").as_deref(), Some("=SUM(1.2)"));
        assert_eq!(read(region, "=1.5+1"), None);
        let point = calc_fml::FormatProfile::for_culture("en-US");
        assert_eq!(read(point, "=SUM(1;2)").as_deref(), Some("=SUM(1;2)"));
    }
}
