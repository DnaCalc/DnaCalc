use super::{append_decimal_digits, decimal_digit};

#[derive(Clone, Copy)]
pub(super) struct NumberingStyle {
    pub(super) digits: &'static str,
    positional: Option<Positional>,
}

#[derive(Clone, Copy)]
struct Positional {
    small_units: [char; 3],
    large_units: [char; 2],
    trillion_unit: char,
    fill_gaps: bool,
    omit_one_before_small_unit: bool,
    calendar_omit_one: Option<bool>,
}

impl NumberingStyle {
    /// Numbering styles selected by the high byte of an Excel locale tag.
    pub(super) fn from_locale(locale: u32) -> Option<Self> {
        const DECIMAL: [&str; 18] = [
            "٠١٢٣٤٥٦٧٨٩",
            "۰۱۲۳۴۵۶۷۸۹",
            "०१२३४५६७८९",
            "০১২৩৪৫৬৭৮৯",
            "੦੧੨੩੪੫੬੭੮੯",
            "૦૧૨૩૪૫૬૭૮૯",
            "୦୧୨୩୪୫୬୭୮୯",
            "0௧௨௩௪௫௬௭௮௯",
            "౦౧౨౩౪౫౬౭౮౯",
            "೦೧೨೩೪೫೬೭೮೯",
            "൦൧൨൩൪൫൬൭൮൯",
            "๐๑๒๓๔๕๖๗๘๙",
            "໐໑໒໓໔໕໖໗໘໙",
            "༠༡༢༣༤༥༦༧༨༩",
            "၀၁၂၃၄၅၆၇၈၉",
            "0፩፪፫፬፭፮፯፰፱",
            "០១២៣៤៥៦៧៨៩",
            "᠐᠑᠒᠓᠔᠕᠖᠗᠘᠙",
        ];
        const FULLWIDTH: &str = "０１２３４５６７８９";
        const EAST_ASIAN: [(&str, [char; 3], [char; 2]); 13] = [
            ("〇一二三四五六七八九", ['十', '百', '千'], ['万', '億']),
            ("〇壱弐参四伍六七八九", ['拾', '百', '阡'], ['萬', '億']),
            (FULLWIDTH, ['十', '百', '千'], ['万', '億']),
            ("○一二三四五六七八九", ['十', '百', '千'], ['万', '亿']),
            ("零壹贰叁肆伍陆柒捌玖", ['拾', '佰', '仟'], ['万', '亿']),
            (FULLWIDTH, ['十', '百', '千'], ['万', '亿']),
            ("○一二三四五六七八九", ['十', '百', '千'], ['萬', '億']),
            ("零壹貳參肆伍陸柒捌玖", ['拾', '佰', '仟'], ['萬', '億']),
            (FULLWIDTH, ['十', '百', '千'], ['萬', '億']),
            ("０一二三四五六七八九", ['十', '百', '千'], ['万', '億']),
            ("零壹貳參四伍六七八九", ['拾', '百', '阡'], ['萬', '億']),
            (FULLWIDTH, ['十', '百', '千'], ['万', '億']),
            ("영일이삼사오육칠팔구", ['십', '백', '천'], ['만', '억']),
        ];
        let code = (locale >> 24) as u8 & 0x7f;
        if let Some(&digits) = DECIMAL.get(usize::from(code.checked_sub(2)?)) {
            return Some(Self { digits, positional: None });
        }
        let (digits, small_units, large_units) = *EAST_ASIAN.get(usize::from(code.checked_sub(0x1b)?))?;
        Some(Self {
            digits,
            positional: Some(Positional {
                small_units,
                large_units,
                trillion_unit: if code == 0x27 { '조' } else { '兆' },
                fill_gaps: (0x1e..=0x23).contains(&code),
                omit_one_before_small_unit: matches!(code, 0x1b | 0x1d | 0x26),
                calendar_omit_one: match code {
                    0x1b | 0x1e | 0x21 | 0x24 | 0x27 => Some(true),
                    0x1c | 0x1f | 0x22 | 0x25 => Some(false),
                    _ => None,
                },
            }),
        })
    }

    pub(super) fn general(self, shown: &str, separator: &str) -> String {
        let mut out = String::new();
        if self.uses_positional_units() && !shown.contains('E') {
            let parts = shown.split_once(separator);
            let integer = parts.map_or(shown, |(whole, _)| whole);
            self.append_integer(&mut out, integer);
            if let Some((_, fraction)) = parts {
                out.push_str(separator);
                append_decimal_digits(&mut out, fraction, Some(self.digits));
            }
        } else {
            append_decimal_digits(&mut out, shown, Some(self.digits));
        }
        out
    }

    pub(super) fn uses_positional_units(self) -> bool {
        self.positional.is_some()
    }

    pub(super) fn calendar_uses_units(self) -> bool {
        self.positional.is_some_and(|style| style.calendar_omit_one.is_some())
    }

    pub(super) fn append_calendar_integer(style: Option<Self>, out: &mut String, number: &str) {
        let digits = style.map(|style| style.digits);
        if let Some(positional) = style.and_then(|style| style.positional)
            && let Some(omit_one) = positional.calendar_omit_one
            && let [tens @ b'1'..=b'9', ones @ b'0'..=b'9'] = *number.as_bytes()
        {
            if tens != b'1' || !omit_one {
                out.push(decimal_digit(char::from(tens), digits));
            }
            out.push(positional.small_units[0]);
            if ones != b'0' {
                out.push(decimal_digit(char::from(ones), digits));
            }
        } else {
            append_decimal_digits(out, number, digits);
        }
    }

    pub(super) fn append_integer(self, out: &mut String, number: &str) {
        let unsigned = number.strip_prefix('-').unwrap_or(number);
        let significant = unsigned.trim_start_matches('0');
        let Some(positional) = self.positional.filter(|_| unsigned.bytes().all(|digit| digit.is_ascii_digit())) else {
            append_decimal_digits(out, number, Some(self.digits));
            return;
        };
        if unsigned.len() < number.len() {
            out.push('-');
        }
        let zero = decimal_digit('0', Some(self.digits));
        out.extend(std::iter::repeat_n(zero, unsigned.len() - significant.len()));
        let significant = if significant.len() > 16 {
            let (leading, remainder) = significant.split_at(significant.len() - 12);
            append_decimal_digits(out, leading, Some(self.digits));
            out.push(positional.trillion_unit);
            remainder
        } else {
            significant
        };
        let groups = significant.as_bytes().rchunks(4);
        for (scale, group) in groups.enumerate().rev() {
            let mut written = false;
            let mut pending_zero = group[0] == b'0';
            for (index, &digit) in group.iter().enumerate() {
                if digit == b'0' {
                    pending_zero |= written;
                    continue;
                }
                if pending_zero && positional.fill_gaps {
                    out.push(zero);
                }
                let power = group.len() - 1 - index;
                if !(positional.omit_one_before_small_unit && digit == b'1' && power > 0) {
                    out.push(decimal_digit(char::from(digit), Some(self.digits)));
                }
                if power > 0 {
                    out.push(positional.small_units[power - 1]);
                }
                written = true;
                pending_zero = false;
            }
            if written && scale > 0 {
                let unit = positional.large_units.get(scale - 1).copied().unwrap_or(positional.trillion_unit);
                out.push(unit);
            }
        }
    }
}
