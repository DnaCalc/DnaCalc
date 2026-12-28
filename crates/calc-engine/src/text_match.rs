//! Excel's `*`, `?` and `~` patterns, shared by Find and the filters of PivotTables.

/// Whether two characters are the same, with or without regard to case.
pub fn same(a: char, b: char, case: bool) -> bool {
    if case {
        a == b
    } else {
        a.to_lowercase().eq(b.to_lowercase())
    }
}
/// One element of a pattern.
#[derive(Clone, Copy)]
pub enum Token {
    /// `*`: any number of characters.
    Star,
    /// `?`: one character.
    Any,
    /// The character itself.
    Char(char),
    /// The character after `~`, taken literally; `None` at the end of the pattern.
    Escape(Option<char>),
}

impl Token {
    /// Whether the element stands for the character `actual`.
    pub fn matches_char(self, actual: char, case: bool) -> bool {
        match self {
            Token::Any => true,
            Token::Char(expected) => same(actual, expected, case),
            Token::Escape(expected) => same(actual, expected.unwrap_or('~'), case),
            Token::Star => false,
        }
    }

    /// Whether Replace knows the element.
    pub fn supported_for_replacement(self) -> bool {
        match self {
            Token::Escape(escaped) => matches!(escaped, Some('*' | '?' | '~')),
            _ => true,
        }
    }
}

/// The elements of `pattern`.
pub fn tokens(pattern: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '*' => Token::Star,
            '?' => Token::Any,
            '~' => Token::Escape(chars.next()),
            c => Token::Char(c),
        });
    }
    out
}

/// Returns the literal text of a Find pattern with only text and documented wildcard escapes.
pub fn literal_pattern(pattern: &str) -> Option<String> {
    tokens(pattern)
        .into_iter()
        .map(|token| match token {
            Token::Char(c) | Token::Escape(Some(c @ ('*' | '?' | '~'))) => Some(c),
            _ => None,
        })
        .collect()
}

/// Whether the pattern uses only the documented tilde escapes for Replace.
pub fn replacement_pattern_supported(pattern: &str) -> bool {
    tokens(pattern)
        .into_iter()
        .all(Token::supported_for_replacement)
}

/// Excel's documented *, ? and ~ pattern syntax, with explicit case and whole-cell options.
pub fn matches(text: &str, needle: &str, case: bool, whole: bool, wildcards: bool) -> bool {
    if needle.is_empty() {
        return false;
    }
    if !wildcards {
        if case {
            return if whole {
                text == needle
            } else {
                text.contains(needle)
            };
        }
        let text = text.chars().collect::<Vec<_>>();
        let needle = needle.chars().collect::<Vec<_>>();
        return if whole {
            text.len() == needle.len() && text.iter().zip(&needle).all(|(a, b)| same(*a, *b, false))
        } else {
            text.windows(needle.len())
                .any(|w| w.iter().zip(&needle).all(|(a, b)| same(*a, *b, false)))
        };
    }
    let mut pattern = tokens(needle);
    if !whole {
        pattern.insert(0, Token::Star);
        pattern.push(Token::Star);
    }
    let text = text.chars().collect::<Vec<_>>();
    let (mut at, mut p, mut star, mut retry) = (0usize, 0usize, None, 0usize);
    while at < text.len() {
        if p < pattern.len() && pattern[p].matches_char(text[at], case) {
            at += 1;
            p += 1;
        } else if p < pattern.len() && matches!(pattern[p], Token::Star) {
            star = Some(p);
            p += 1;
            retry = at;
        } else if let Some(previous) = star {
            retry += 1;
            at = retry;
            p = previous + 1;
        } else {
            return false;
        }
    }
    while p < pattern.len() && matches!(pattern[p], Token::Star) {
        p += 1;
    }
    p == pattern.len()
}
