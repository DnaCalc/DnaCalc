//! The A1 references in a formula that is being typed: which one is at the caret, where a pointed cell can go in, and
//! F4. Offsets are UTF-16 units, as a browser's text field and the formula's spans count.

use calc_fml::syntax::{TextSpan, TokenKind, lex};

fn cell_reference_spans(text: &str) -> Vec<TextSpan> {
    let tokens: Vec<_> = lex(text)
        .into_iter()
        .filter(|t| t.kind() != TokenKind::Whitespace)
        .collect();
    tokens
        .iter()
        .enumerate()
        .filter_map(|(i, token)| {
            let next = tokens[i + 1..]
                .iter()
                .find(|t| t.kind() != TokenKind::Whitespace);
            let axis = axis_endpoint(token.text());
            let whole_axis = axis.is_some()
                && [i.checked_sub(1), Some(i + 1)]
                    .into_iter()
                    .flatten()
                    .any(|colon| {
                        if tokens
                            .get(colon)
                            .is_none_or(|t| t.kind() != TokenKind::Colon)
                        {
                            return false;
                        }
                        let other = if colon < i {
                            colon.checked_sub(1)
                        } else {
                            Some(colon + 1)
                        };
                        other
                            .and_then(|other| tokens.get(other))
                            .is_some_and(|other| axis_endpoint(other.text()) == axis)
                    });
            ((crate::display::parse_address(token.text()).is_some() || whole_axis)
                && !next.is_some_and(|t| matches!(t.kind(), TokenKind::Bang | TokenKind::LParen)))
            .then_some(token.span())
        })
        .collect()
}

/// Whole rows and columns have one anchor bit; a colon distinguishes them from names/numbers.
fn axis_endpoint(text: &str) -> Option<bool> {
    let text = text.strip_prefix('$').unwrap_or(text);
    if text.bytes().all(|b| b.is_ascii_alphabetic())
        && crate::display::parse_address(&format!("{text}1")).is_some()
    {
        Some(true)
    } else if !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit())
        && text
            .parse::<u32>()
            .is_ok_and(|r| (1..=1_048_576).contains(&r))
    {
        Some(false)
    } else {
        None
    }
}

/// The A1 reference at the caret, or the complete cell/range selection around it.
/// Strings, function names and sheet qualifiers are never editable reference endpoints.
pub fn reference_span(text: &str, start: usize, end: usize) -> Option<TextSpan> {
    if !calc_skin::drafts_formula(text) {
        return None;
    }
    let spans = cell_reference_spans(text);
    if start == end {
        spans
            .iter()
            .find(|s| s.start < start && start <= s.end())
            .or_else(|| spans.iter().find(|s| s.start == start))
            .copied()
    } else {
        let selected: Vec<_> = spans
            .into_iter()
            .filter(|s| start <= s.start && s.end() <= end)
            .collect();
        Some(TextSpan::covering(*selected.first()?, *selected.last()?))
    }
}

/// The reference being replaced by a point gesture includes its sheet qualifier.
pub fn point_reference_span(text: &str, start: usize, end: usize) -> Option<TextSpan> {
    let mut span = reference_span(text, start, end)?;
    let tokens: Vec<_> = lex(text)
        .into_iter()
        .filter(|t| t.kind() != TokenKind::Whitespace)
        .collect();
    let i = tokens.iter().position(|t| t.span().start == span.start)?;
    if i >= 2 && tokens[i - 1].kind() == TokenKind::Bang {
        let mut first = i - 2;
        if first >= 2 && tokens[first - 1].kind() == TokenKind::Colon {
            first -= 2;
        }
        if first > 0 && tokens[first - 1].kind() == TokenKind::BracketedQualifier {
            first -= 1;
        }
        span = TextSpan::new(
            tokens[first].span().start,
            span.end() - tokens[first].span().start,
        );
    }
    Some(span)
}

/// A formula caret where a pointed reference can be inserted without joining two operands.
pub fn expects_reference(text: &str, start: usize, end: usize) -> bool {
    if !calc_skin::drafts_formula(text) {
        return false;
    }
    let tokens = lex(text);
    if tokens.iter().any(|t| {
        matches!(
            t.kind(),
            TokenKind::StringLiteral | TokenKind::QuotedIdentifier | TokenKind::BracketedQualifier
        ) && t.span().start < start
            && start < t.span().end()
    }) {
        return false;
    }
    if start != end {
        return reference_span(text, start, end).is_some();
    }
    tokens
        .iter()
        .rev()
        .find(|t| {
            t.span().end() <= start && !matches!(t.kind(), TokenKind::Whitespace | TokenKind::Eof)
        })
        .is_some_and(|t| {
            matches!(
                t.kind(),
                TokenKind::Equals
                    | TokenKind::Plus
                    | TokenKind::Minus
                    | TokenKind::Star
                    | TokenKind::Slash
                    | TokenKind::Caret
                    | TokenKind::Ampersand
                    | TokenKind::LParen
                    | TokenKind::Comma
                    | TokenKind::Semicolon
                    | TokenKind::Less
                    | TokenKind::LessEqual
                    | TokenKind::Greater
                    | TokenKind::GreaterEqual
                    | TokenKind::NotEqual
                    | TokenKind::Colon
            )
        })
}

/// F4's relative → absolute → row-absolute → column-absolute cycle, at a cell or
/// over selected A1 endpoints. Qualifiers and text outside those endpoints stay exact.
pub fn cycle_anchors(text: &str, start: usize, end: usize) -> Option<(String, usize, usize)> {
    let span = reference_span(text, start, end)?;
    let units: Vec<u16> = text.encode_utf16().collect();
    let selected = cell_reference_spans(text)
        .into_iter()
        .filter(|s| span.start <= s.start && s.end() <= span.end());
    let mut out = units[..span.start].to_vec();
    let mut from = span.start;
    for at in selected {
        out.extend_from_slice(&units[from..at.start]);
        let endpoint = String::from_utf16_lossy(&units[at.start..at.end()]);
        if crate::display::parse_address(&endpoint).is_none() {
            let next = if endpoint.starts_with('$') {
                endpoint[1..].to_owned()
            } else {
                format!("${endpoint}")
            };
            out.extend(next.encode_utf16());
            from = at.end();
            continue;
        }
        let split = endpoint.find(|c: char| c.is_ascii_digit())?;
        let column_absolute = endpoint.starts_with('$');
        let row_absolute = endpoint[..split].ends_with('$');
        let column = endpoint[..split].trim_matches('$');
        let row = &endpoint[split..];
        let (next_col, next_row) = match (column_absolute, row_absolute) {
            (false, false) => (true, true),
            (true, true) => (false, true),
            (false, true) => (true, false),
            (true, false) => (false, false),
        };
        let next = format!(
            "{}{}{}{}",
            if next_col { "$" } else { "" },
            column,
            if next_row { "$" } else { "" },
            row
        );
        out.extend(next.encode_utf16());
        from = at.end();
    }
    out.extend_from_slice(&units[from..span.end()]);
    let new_end = out.len();
    out.extend_from_slice(&units[span.end()..]);
    Some((
        String::from_utf16_lossy(&out),
        if start == end { new_end } else { span.start },
        new_end,
    ))
}
