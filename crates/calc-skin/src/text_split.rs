//! Text to Columns: how one text becomes several fields, and how each field is read.

use serde::{Deserialize, Serialize};

/// Why a split stops when it would write over cells that hold something.
pub const SPLIT_REPLACES: &str = "There's already data here.";

/// Where the texts are cut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextSplit {
    Delimited {
        /// Each of these characters ends a field.
        delimiters: String,
        /// Delimiters beside each other end one field together.
        join: bool,
        /// A field between two of these keeps the delimiters inside it; two together inside it stand for one.
        qualifier: Option<char>,
    },
    /// After these numbers of characters, in ascending order.
    Fixed { breaks: Vec<u16> },
}

/// What becomes of one of the fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SplitColumn {
    /// Read as if it were pasted.
    #[default]
    General,
    /// Kept as it is, in a cell with the Text format.
    Text,
    Date(DateOrder),
    /// Left out.
    Skip,
}

/// The order of year, month and day in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DateOrder {
    Mdy,
    Dmy,
    Ymd,
    Myd,
    Dym,
    Ydm,
}

impl DateOrder {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Mdy, "MDY"),
        (Self::Dmy, "DMY"),
        (Self::Ymd, "YMD"),
        (Self::Myd, "MYD"),
        (Self::Dym, "DYM"),
        (Self::Ydm, "YDM"),
    ];

    /// The date as `2026-12-23`, when the text holds three numbers in this order: apart, or run together as six or
    /// eight digits. A year of two digits lies between 1930 and 2029.
    pub fn read(self, text: &str) -> Option<String> {
        let text = text.trim();
        let name = Self::ALL.iter().find(|(order, _)| *order == self)?.1;
        let parts: Vec<&str> = if text.bytes().all(|byte| byte.is_ascii_digit()) {
            let year = text.len().checked_sub(4).filter(|year| matches!(year, 2 | 4))?;
            let mut rest = text;
            name.chars().map(|part| {
                let (head, tail) = rest.split_at(if part == 'Y' { year } else { 2 });
                rest = tail;
                head
            }).collect()
        } else {
            text.split(|c: char| matches!(c, '/' | '-' | '.' | ' ')).filter(|part| !part.is_empty()).collect()
        };
        let [a, b, c] = parts[..] else { return None };
        let (mut year, mut month, mut day) = (0u32, 0u32, 0u32);
        for (part, text) in name.chars().zip([a, b, c]) {
            let value = text.parse().ok()?;
            match part {
                'Y' if text.len() <= 2 => year = value + if value < 30 { 2000 } else { 1900 },
                'Y' => year = value,
                'M' => month = value,
                _ => day = value,
            }
        }
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            2 => 28 + u32::from(leap),
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        ((1900..=9999).contains(&year) && (1..=days).contains(&day)).then(|| format!("{year:04}-{month:02}-{day:02}"))
    }
}

impl TextSplit {
    /// The fields of one text.
    pub fn fields(&self, text: &str) -> Vec<String> {
        match self {
            Self::Delimited { delimiters, join, qualifier } => {
                let mut fields = vec![String::new()];
                let mut chars = text.chars().peekable();
                let (mut started, mut quoted) = (false, false);
                while let Some(c) = chars.next() {
                    let field = fields.last_mut().expect("one field");
                    if quoted {
                        if Some(c) != *qualifier {
                            field.push(c);
                        } else if chars.peek() == Some(&c) {
                            field.push(c);
                            chars.next();
                        } else {
                            quoted = false;
                        }
                    } else if !started && Some(c) == *qualifier {
                        (started, quoted) = (true, true);
                    } else if delimiters.contains(c) {
                        while *join && chars.peek().is_some_and(|next| delimiters.contains(*next)) {
                            chars.next();
                        }
                        fields.push(String::new());
                        started = false;
                    } else {
                        field.push(c);
                        started = true;
                    }
                }
                fields
            }
            Self::Fixed { breaks } => {
                let mut fields = vec![String::new()];
                for (index, c) in text.chars().enumerate() {
                    if breaks.iter().any(|&at| usize::from(at) == index && at > 0) {
                        fields.push(String::new());
                    }
                    fields.last_mut().expect("one field").push(c);
                }
                fields.into_iter().map(|field| field.trim().to_owned()).collect()
            }
        }
    }

    /// The breaks between columns of text that blanks line up: where each text is blank and a word begins after it.
    pub fn lined_up<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<u16> {
        let texts: Vec<Vec<char>> = texts.filter(|text| !text.trim().is_empty()).map(|text| text.chars().collect()).collect();
        let blank = |index: usize| texts.iter().all(|text| text.get(index).is_none_or(|c| *c == ' '));
        let longest = texts.iter().map(Vec::len).max().unwrap_or(0);
        let first = (0..longest).find(|&index| !blank(index)).unwrap_or(longest);
        (first + 1..longest).filter(|&index| blank(index - 1) && !blank(index)).filter_map(|index| u16::try_from(index).ok()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delimited(delimiters: &str, join: bool) -> TextSplit {
        TextSplit::Delimited { delimiters: delimiters.into(), join, qualifier: Some('"') }
    }

    #[test]
    fn a_text_is_cut_at_its_delimiters_outside_the_qualifier() {
        assert_eq!(delimited(",", false).fields("a,,b"), ["a", "", "b"]);
        assert_eq!(delimited(", ", true).fields("a, b  c"), ["a", "b", "c"]);
        assert_eq!(delimited(",", false).fields(r#""Smith, J","say ""no""",5" x"#), ["Smith, J", r#"say "no""#, "5\" x"]);
        assert_eq!(delimited(",", false).fields(""), [""]);
        assert_eq!(TextSplit::Delimited { delimiters: ",".into(), join: false, qualifier: None }.fields("\"a,b\""), ["\"a", "b\""]);
    }

    #[test]
    fn a_fixed_width_text_is_cut_after_so_many_characters() {
        let texts = ["Ann   12 Paris", "Bernd  7 Rome", "Cy    9"];
        let breaks = TextSplit::lined_up(texts.into_iter());
        assert_eq!(breaks, [6, 9]);
        assert_eq!(TextSplit::Fixed { breaks }.fields(texts[1]), ["Bernd", "7", "Rome"]);
        assert_eq!(TextSplit::Fixed { breaks: vec![2] }.fields("a"), ["a"]);
    }

    #[test]
    fn a_date_is_read_in_the_order_given() {
        assert_eq!(DateOrder::Dmy.read("3/4/2026").as_deref(), Some("2026-04-03"));
        assert_eq!(DateOrder::Mdy.read("3/4/26").as_deref(), Some("2026-03-04"));
        assert_eq!(DateOrder::Ymd.read("19991231").as_deref(), Some("1999-12-31"));
        assert_eq!(DateOrder::Dmy.read("311299").as_deref(), Some("1999-12-31"));
        assert_eq!(DateOrder::Mdy.read("31/12/1999"), None);
        assert_eq!(DateOrder::Dmy.read("29.2.2025"), None);
        assert_eq!(DateOrder::Dmy.read("soon"), None);
    }
}
