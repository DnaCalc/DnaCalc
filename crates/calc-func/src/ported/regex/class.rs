//! Character sets: bracketed classes, the shorthand escapes and Unicode properties, read as PCRE2
//! reads them with UTF and UCP set (pcre2pattern, "Generic character types", "Unicode character
//! properties" and "POSIX character classes").

use super::unicode;

/// A test of one character that needs no list: a shorthand escape, a property or a POSIX class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Any,
    /// General categories, as a mask over the table's category order.
    Categories(u32),
    Script(u8),
    /// A script named alone or with `scx:`: the character's script, or one of its extensions
    /// (Excel: U+0964 matches `\p{Common}` and `\p{Bengali}`, not `\p{sc=Bengali}`).
    ScriptExtension(u8),
    Bidi(u8),
    Binary(usize),
    /// `\d`: Nd, or 0-9 only when ASCII.
    Digit { ascii: bool },
    /// `\s`, `[:space:]`, `\p{Xps}` and `\p{Xsp}`: what `\h` or `\v` match, and Z (Excel: U+180E
    /// and U+0085 match all four).
    Space { ascii: bool },
    /// `\w`: L, N, Mn and Pc (PCRE2 10.43 and later), or ASCII letters, digits and `_`.
    Word { ascii: bool },
    HorizontalSpace,
    VerticalSpace,
    /// `\p{Xan}`: L or N.
    Alnum,
    /// `\p{Xuc}`: `$`, `@`, `` ` `` and U+00A0 onwards.
    UniversalName,
    /// `[:graph:]` in UCP: L, M, N, P, S and Cf but for U+061C, U+180E and U+2066 to U+2069.
    Graph,
    /// `[:print:]` in UCP: what `[:graph:]` matches, and Zs.
    Print,
    /// `[:punct:]` in UCP: P, and the ASCII symbols (Excel: `$` and `+` match, U+00AC and U+00A9
    /// do not).
    Punct,
    /// `[:xdigit:]`: ASCII hexadecimal digits and their fullwidth forms (PCRE2 10.43 and later).
    HexDigit { fullwidth: bool },
    /// A POSIX class that matches ASCII characters only.
    Ascii(AsciiClass),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AsciiClass {
    Alnum,
    Alpha,
    Ascii,
    Blank,
    Cntrl,
    Digit,
    Graph,
    Lower,
    Print,
    Punct,
    Space,
    Upper,
    Word,
}

impl AsciiClass {
    fn matches(self, ch: char) -> bool {
        ch.is_ascii()
            && match self {
                AsciiClass::Alnum => ch.is_ascii_alphanumeric(),
                AsciiClass::Alpha => ch.is_ascii_alphabetic(),
                AsciiClass::Ascii => true,
                AsciiClass::Blank => matches!(ch, ' ' | '\t'),
                AsciiClass::Cntrl => ch.is_ascii_control(),
                AsciiClass::Digit => ch.is_ascii_digit(),
                AsciiClass::Graph => ch.is_ascii_graphic(),
                AsciiClass::Lower => ch.is_ascii_lowercase(),
                AsciiClass::Print => ch.is_ascii_graphic() || ch == ' ',
                AsciiClass::Punct => ch.is_ascii_punctuation(),
                AsciiClass::Space => matches!(ch, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r'),
                AsciiClass::Upper => ch.is_ascii_uppercase(),
                AsciiClass::Word => ch.is_ascii_alphanumeric() || ch == '_',
            }
    }
}

pub(super) fn is_horizontal_space(ch: char) -> bool {
    matches!(
        ch,
        '\t' | ' ' | '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

pub(super) fn is_vertical_space(ch: char) -> bool {
    matches!(ch, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// `\w` under UCP, which word boundaries use too.
pub(super) fn is_word(ch: char, ascii: bool) -> bool {
    if ascii || ch.is_ascii() {
        return ch.is_ascii_alphanumeric() || ch == '_';
    }
    matches!(unicode::category_name(ch), "Mn" | "Pc") || matches!(&unicode::category_name(ch)[..1], "L" | "N")
}

impl Class {
    pub(super) fn matches(&self, ch: char) -> bool {
        let category = || unicode::category_name(ch);
        match *self {
            Class::Any => true,
            Class::Categories(mask) => unicode::in_categories(ch, mask),
            Class::Script(script) => unicode::script(ch) == script,
            Class::ScriptExtension(script) => unicode::has_script_extension(ch, script),
            Class::Bidi(class) => unicode::bidi_class(ch) == class,
            Class::Binary(index) => unicode::binary_property(index, ch),
            Class::Digit { ascii } => {
                if ascii || ch.is_ascii() {
                    ch.is_ascii_digit()
                } else {
                    category() == "Nd"
                }
            }
            Class::Space { ascii } => {
                if ascii || ch.is_ascii() {
                    matches!(ch, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
                } else {
                    is_horizontal_space(ch) || is_vertical_space(ch) || category().starts_with('Z')
                }
            }
            Class::Word { ascii } => is_word(ch, ascii),
            Class::HorizontalSpace => is_horizontal_space(ch),
            Class::VerticalSpace => is_vertical_space(ch),
            Class::Alnum => matches!(&category()[..1], "L" | "N"),
            Class::UniversalName => matches!(ch, '$' | '@' | '`') || ch >= '\u{a0}',
            Class::Graph => is_graph(ch),
            Class::Print => is_graph(ch) || category() == "Zs",
            Class::Punct => {
                let category = category();
                category.starts_with('P') || (category.starts_with('S') && ch.is_ascii())
            }
            Class::HexDigit { fullwidth } => {
                ch.is_ascii_hexdigit()
                    || (fullwidth && matches!(ch, '\u{ff10}'..='\u{ff19}' | '\u{ff21}'..='\u{ff26}' | '\u{ff41}'..='\u{ff46}'))
            }
            Class::Ascii(class) => class.matches(ch),
        }
    }
}

fn is_graph(ch: char) -> bool {
    let category = unicode::category_name(ch);
    match &category[..1] {
        "L" | "M" | "N" | "P" | "S" => true,
        _ => category == "Cf" && !matches!(ch, '\u{61c}' | '\u{180e}' | '\u{2066}'..='\u{2069}'),
    }
}

/// One member of a bracketed class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Char(char),
    Range(char, char),
    Class { class: Class, negated: bool },
    /// A nested class, or an operand of a Perl extended class.
    Nested(Box<Set>),
}

/// How a class combines its operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SetOp {
    Union,
    Intersection,
    Difference,
    SymmetricDifference,
}

/// How a pattern item compares letters: exactly, or caselessly (and then perhaps restricted, so
/// that an ASCII character matches only ASCII characters, or with Turkish casing).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) struct Caseless {
    pub(super) on: bool,
    pub(super) restrict: bool,
    pub(super) turkish: bool,
}

/// A set of characters: a bracketed class (its operands combined by one operator), or one escape
/// or property standing alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Set {
    /// Written in brackets: PCRE2 compiles it as a class (`[\d]` too), not as an escape's type.
    pub(super) bracketed: bool,
    pub(super) negated: bool,
    pub(super) operands: Vec<Vec<Item>>,
    pub(super) op: SetOp,
    pub(super) caseless: Caseless,
    /// A Perl extended class `(?[...])`, which PCRE2 compiles as an expression of classes: its root
    /// (one operand, the expression), and each of its operators and `!` (parse.rs `perl_class`).
    pub(super) extended: bool,
}

impl Set {
    pub(super) fn of(class: Class, negated: bool) -> Set {
        Set { bracketed: false, negated: false, operands: vec![vec![Item::Class { class, negated }]], op: SetOp::Union, caseless: Caseless::default(), extended: false }
    }

    pub(super) fn combine(op: SetOp, left: Set, right: Set, caseless: Caseless) -> Set {
        Set { bracketed: true, negated: false, operands: vec![vec![Item::Nested(Box::new(left))], vec![Item::Nested(Box::new(right))]], op, caseless, extended: true }
    }

    /// Caseless matching adds every character's other cases to the listed characters and ranges;
    /// properties and the shorthand escapes are not changed by it.
    fn operand_matches(&self, items: &[Item], ch: char) -> bool {
        let listed = |c: char| {
            items.iter().any(|item| match *item {
                Item::Char(x) => x == c,
                Item::Range(low, high) => (low..=high).contains(&c),
                _ => false,
            })
        };
        items.iter().any(|item| match item {
            Item::Class { class, negated } => class.matches(ch) != *negated,
            Item::Nested(set) => set.matches(ch),
            _ => false,
        }) || listed(ch)
            || (self.caseless.on
                && unicode::caseless_set(ch, self.caseless.turkish)
                    .any(|other| other != ch && !(self.caseless.restrict && other.is_ascii() != ch.is_ascii()) && listed(other)))
    }

    pub(super) fn matches(&self, ch: char) -> bool {
        let mut each = self.operands.iter().map(|items| self.operand_matches(items, ch));
        let found = match self.op {
            SetOp::Union => each.any(|hit| hit),
            SetOp::Intersection => each.all(|hit| hit),
            SetOp::Difference => each.next().unwrap_or(false) && !each.any(|hit| hit),
            SetOp::SymmetricDifference => each.fold(false, |acc, hit| acc != hit),
        };
        found != self.negated
    }

    /// Whether a set lists a character itself, in any operand (for a pattern's CR and LF test).
    pub(super) fn lists(&self, ch: char) -> bool {
        self.operands.iter().flatten().any(|item| match item {
            Item::Char(x) => *x == ch,
            Item::Range(low, high) => (*low..=*high).contains(&ch),
            Item::Nested(set) => set.lists(ch),
            Item::Class { .. } => false,
        })
    }
}
