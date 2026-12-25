//! The tokens of formulas in a binary save: a formula that is the same keeps the tokens it had, one whose references
//! alone differ (cells moved) keeps every other token, and only a new formula is written anew.

use super::super::encode::{self, Corner, corner};
use super::super::formula::{MARKS, Origin, print, print_marked};
use super::super::parts::Shared;
use super::Written;

/// The tokens of a formula and their extra data.
pub(super) type Tokens = (Vec<u8>, Vec<u8>);

pub(super) struct Formulas<'a> {
    pub(super) shared: &'a Shared,
    /// The tab of the sheet the formulas are on.
    pub(super) sheet: Option<u32>,
}

/// What a formula is of, which decides how its references are written.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Place {
    Cell,
    /// An array formula, a dynamic one too.
    Array,
    /// A formula that cells share: its relative references are offsets.
    Shared,
    /// A rule for cells (a condition, a validation), with offsets as well.
    Rule,
    /// The list of a validation: as a rule, and the formula gives cells.
    List,
    /// A defined name.
    Name,
}

const WHOLE: (u32, u32) = (1_048_575, 16_383);

impl Formulas<'_> {
    pub(super) fn text(&self, tokens: &Tokens, origin: Origin) -> Option<String> {
        print(&tokens.0, &tokens.1, &self.shared.context(self.sheet), origin).ok()?.ok()
    }

    /// The tokens of `text` for `origin`; `held` are those of the formula there before, and where that was.
    pub(super) fn tokens(
        &self,
        text: &str,
        origin: Origin,
        held: Option<(&Tokens, Origin)>,
        place: Place,
    ) -> Written<Tokens> {
        let text = &as_read(text.to_owned());
        let says = |tokens: &Tokens| self.text(tokens, origin).map(as_read).as_deref() == Some(text.as_str());
        if let Some((tokens, from)) = held {
            if says(tokens) {
                return Ok(tokens.clone());
            }
            if let Some(moved) = self.retargeted(text, origin, tokens, from).filter(says) {
                return Ok(moved);
            }
        }
        let context = self.shared.context(self.sheet);
        let form = match place {
            Place::Cell | Place::Shared => encode::Form::Cell,
            Place::Array => encode::Form::Array,
            Place::Rule => encode::Form::Rule,
            Place::List => encode::Form::List,
            Place::Name => encode::Form::Name,
        };
        let mut tokens = (encode::encode(text, &context, form).ok_or_else(|| format!("the formula {text}"))?, Vec::new());
        if matches!(place, Place::Shared | Place::Rule | Place::List) {
            self.make_relative(&mut tokens, origin).ok_or_else(|| format!("the formula {text}"))?;
        }
        if says(&tokens) { Ok(tokens) } else { Err(format!("the formula {text}, which reads {:?}", self.text(&tokens, origin))) }
    }

    /// `held` with its references as in `text`, when that is all that differs.
    fn retargeted(&self, text: &str, origin: Origin, held: &Tokens, from: Origin) -> Option<Tokens> {
        let mut marks = Vec::new();
        let context = self.shared.context(self.sheet);
        let template = print_marked(&held.0, &held.1, &context, from, Some(&mut marks)).ok()?.ok()?;
        let mut out = held.clone();
        let (mut template, mut text) = (template.as_str(), text);
        while let Some(open) = template.find(MARKS.0) {
            text = text.strip_prefix(&template[..open])?;
            let close = template.find(MARKS.1)?;
            let at = *marks.get(template[open + MARKS.0.len_utf8()..close].parse::<usize>().ok()?)?;
            template = &template[close + MARKS.1.len_utf8()..];
            let kind = held.0[at];
            let area = matches!(kind & 0x1F | 0x20, 0x25 | 0x2B | 0x2D | 0x3B | 0x3D);
            text = match text.strip_prefix("#REF!") {
                Some(rest) => {
                    clear(&mut out.0, at, area);
                    rest
                }
                None => {
                    let end = address_end(text, area)?;
                    point(&mut out.0, at, &text[..end], origin)?;
                    &text[end..]
                }
            };
        }
        (template == text).then_some(out)
    }

    /// The tokens of a shared formula as the cell `origin` would have them: no reference is an offset.
    pub(super) fn of_cell(&self, tokens: &Tokens, origin: Origin) -> Option<Tokens> {
        let mut marks = Vec::new();
        print_marked(&tokens.0, &tokens.1, &self.shared.context(self.sheet), origin, Some(&mut marks)).ok()?.ok()?;
        let mut out = tokens.clone();
        for at in marks {
            let kind = out.0[at];
            let corners: &[(usize, usize)] = match kind & 0x1F | 0x20 {
                0x2C => &[(1, 5)],
                0x2D => &[(1, 9), (5, 11)],
                _ => continue,
            };
            out.0[at] = kind - 8;
            for (row, column) in corners {
                let (row, column) = (at + row, at + column);
                let word = u16::from_le_bytes(out.0[column..column + 2].try_into().ok()?);
                if word & 0x8000 != 0 {
                    let away = u32::from_le_bytes(out.0[row..row + 4].try_into().ok()?);
                    out.0[row..row + 4].copy_from_slice(&(origin.row.wrapping_add(away) & WHOLE.0).to_le_bytes());
                }
                if word & 0x4000 != 0 {
                    let to = u32::from(word & 0x3FFF).wrapping_add(origin.column) & WHOLE.1;
                    out.0[column..column + 2].copy_from_slice(&(word & 0xC000 | to as u16).to_le_bytes());
                }
            }
        }
        Some(out)
    }

    /// Makes the relative references offsets from `origin` (PtgRefN, PtgAreaN).
    fn make_relative(&self, tokens: &mut Tokens, origin: Origin) -> Option<()> {
        let mut marks = Vec::new();
        print_marked(&tokens.0, &tokens.1, &self.shared.context(self.sheet), origin, Some(&mut marks)).ok()?.ok()?;
        for at in marks {
            let kind = tokens.0[at];
            let relative = |column: usize| tokens.0.get(column + 1).is_some_and(|byte| byte & 0xC0 != 0);
            match kind & 0x1F | 0x20 {
                0x24 if relative(at + 5) => {
                    tokens.0[at] = kind + 8;
                    offset(&mut tokens.0, at + 1, at + 5, origin)?;
                }
                0x25 if relative(at + 9) || relative(at + 11) => {
                    tokens.0[at] = kind + 8;
                    offset(&mut tokens.0, at + 1, at + 9, origin)?;
                    offset(&mut tokens.0, at + 5, at + 11, origin)?;
                }
                _ => {}
            }
        }
        Some(())
    }
}

/// A formula as an element holds it, without the escapes of its characters.
pub(super) fn written_in(text: &str) -> String {
    as_read(String::from_utf16_lossy(&super::units(text)))
}

/// `text` as its tokens read: a reference to a deleted sheet is `#REF!` alone, where SpreadsheetML keeps the address
/// after it (`#REF!A1`), and every row of a column is the column (`A$1:A$1048576` is `A:A`), as with a whole row.
fn as_read(text: String) -> String {
    const ERROR: &str = "#REF!";
    if !text.contains(ERROR) && !text.contains("1048576") && !text.contains("XFD") {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let (mut rest, mut quote) = (text.as_str(), None);
    while let Some(c) = rest.chars().next() {
        if quote.is_none() && rest.starts_with(ERROR) {
            out.push_str(ERROR);
            // Deleted cells of a deleted sheet say it twice.
            rest = rest.trim_start_matches(ERROR);
            let end = address_end(rest, true).or_else(|| address_end(rest, false)).unwrap_or(0);
            let corner = |text: &str| corner(text).is_some_and(|corner| corner.row.is_some() || corner.column.is_some());
            if end > 0 && rest[..end].split(':').all(corner) {
                rest = &rest[end..];
            }
            continue;
        }
        let inside = out.ends_with(|c: char| c == '$' || c == '_' || c == '.' || c == ':' || c.is_alphanumeric());
        if quote.is_none() && !inside && let Some((whole, end)) = whole(rest) {
            out.push_str(&whole);
            rest = &rest[end..];
            continue;
        }
        match quote {
            Some(open) if open == c => quote = None,
            None if matches!(c, '"' | '\'') => quote = Some(c),
            _ => {}
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The columns or rows that the area at the start of `text` is all of, and where it ends.
fn whole(text: &str) -> Option<(String, usize)> {
    let end = address_end(text, true)?;
    let (first, last) = text[..end].split_once(':')?;
    if text[end..].starts_with(['_', '.', '(', ':']) {
        return None;
    }
    let (Some((top, _)), Some((left, _)), Some((bottom, _)), Some((right, _))) =
        (corner(first)?.row, corner(first)?.column, corner(last)?.row, corner(last)?.column)
    else {
        return None;
    };
    // Where the row of a corner starts, with its $.
    let row = |corner: &str| corner.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('$').len();
    let all = ((top, bottom) == (0, WHOLE.0), (u32::from(left), u32::from(right)) == (0, WHOLE.1));
    match all {
        (true, false) => Some((format!("{}:{}", &first[..row(first)], &last[..row(last)]), end)),
        (false, true) => Some((format!("{}:{}", &first[row(first)..], &last[row(last)..]), end)),
        _ => None,
    }
}

/// Where the address at the start of `text` ends: one corner, or two with a colon.
fn address_end(text: &str, area: bool) -> Option<usize> {
    let corner = |text: &str| text.find(|c: char| !(c == '$' || c.is_ascii_alphanumeric())).unwrap_or(text.len());
    let first = corner(text);
    if !area {
        return Some(first);
    }
    let rest = text[first..].strip_prefix(':')?;
    Some(first + 1 + corner(rest))
}

/// Makes the reference at `at` one to deleted cells.
pub(super) fn clear(tokens: &mut [u8], at: usize, area: bool) {
    let kind = tokens[at];
    let (error, skip) = match kind & 0x1F | 0x20 {
        0x24 | 0x2C => (0x2A, 1),
        0x25 | 0x2D => (0x2B, 1),
        0x3A => (0x3C, 3),
        0x3B => (0x3D, 3),
        // It was one before.
        _ => return,
    };
    tokens[at] = kind & 0x60 | error & 0x1F;
    let size = if area { 12 } else { 6 };
    tokens[at + skip..at + skip + size].fill(0);
}

/// Makes the reference at `at` the one that `address` names.
fn point(tokens: &mut [u8], at: usize, address: &str, origin: Origin) -> Option<()> {
    let base = tokens[at] & 0x1F | 0x20;
    let skip = if matches!(base, 0x3A | 0x3B) { 3 } else { 1 };
    let start = at + skip;
    match (base, address.split_once(':')) {
        (0x24 | 0x2C | 0x3A, None) => put(tokens, start, start + 4, corner(address)?, (0, 0))?,
        (0x25 | 0x2D | 0x3B, Some((first, last))) => {
            put(tokens, start, start + 8, corner(first)?, (0, 0))?;
            put(tokens, start + 4, start + 10, corner(last)?, WHOLE)?;
        }
        _ => return None,
    }
    match base {
        0x2C => offset(tokens, start, start + 4, origin),
        0x2D => offset(tokens, start, start + 8, origin).and_then(|()| offset(tokens, start + 4, start + 10, origin)),
        _ => Some(()),
    }
}

/// Puts a corner's row at `row` and its column at `column`; `whole` where it names none, whose flags stay.
fn put(tokens: &mut [u8], row: usize, column: usize, to: Corner, whole: (u32, u32)) -> Option<()> {
    let held = u16::from_le_bytes([*tokens.get(column)?, *tokens.get(column + 1)?]);
    let (at_row, row_relative) = to.row.unwrap_or((whole.0, held & 0x8000 != 0));
    let (at_column, column_relative) = to.column.unwrap_or((whole.1, held & 0x4000 != 0));
    tokens[row..row + 4].copy_from_slice(&at_row.to_le_bytes());
    let word = at_column as u16 | u16::from(column_relative) << 14 | u16::from(row_relative) << 15;
    tokens[column..column + 2].copy_from_slice(&word.to_le_bytes());
    Some(())
}

/// Turns the relative coordinates at `row` and `column` into offsets from `origin`.
pub(super) fn offset(tokens: &mut [u8], row: usize, column: usize, origin: Origin) -> Option<()> {
    let word = u16::from_le_bytes([*tokens.get(column)?, *tokens.get(column + 1)?]);
    if word & 0x8000 != 0 {
        let at = u32::from_le_bytes(tokens[row..row + 4].try_into().ok()?);
        tokens[row..row + 4].copy_from_slice(&(at as i32 - origin.row as i32).to_le_bytes());
    }
    if word & 0x4000 != 0 {
        let away = (word & 0x3FFF).wrapping_sub(origin.column as u16) & 0x3FFF;
        tokens[column..column + 2].copy_from_slice(&(word & 0xC000 | away).to_le_bytes());
    }
    Some(())
}

#[cfg(test)]
mod tests {
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_are_compared_as_their_tokens_read() {
        for (text, read) in [
            ("VLOOKUP(H2,A$1:$B$1048576,1,0)", "VLOOKUP(H2,A:$B,1,0)"),
            ("SUM(Data!$A3:$XFD$4)", "SUM(Data!3:$4)"),
            ("SUM(B1:C1048576)", "SUM(B:C)"),
            ("\"A$1:A$1048576\"&'A$1:A$1048576'!B1", "\"A$1:A$1048576\"&'A$1:A$1048576'!B1"),
            ("$A$1:$XFD$1048576", "$A$1:$XFD$1048576"),
            ("[2]#REF!$B$5:$L$20+#REF!A1", "[2]#REF!+#REF!"),
            ("OR(#REF!#REF!=1,A1)", "OR(#REF!=1,A1)"),
            ("A$1:A$1048575", "A$1:A$1048575"),
        ] {
            assert_eq!(super::as_read(text.to_owned()), read, "{text}");
        }
    }
}
