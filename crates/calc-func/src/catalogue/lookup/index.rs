//! An index of one searched line (dc-69lqt): what the exact searches of one row or column of cells
//! have read of it so far, so that the next of them need not read it again.
//!
//! The index holds the line's cells from its start to where a search has read ([`LineIndex::push`]):
//! for each number, logical and plain text the first and the last position that holds it. A plain
//! text is one of code units from the space to `z`, ignoring the case of its letters: two of them
//! are equal to every search exactly when they are the same after folding a-z (the comparison's
//! first pass, and a pattern's literal run, compare them so). Every other text is kept as it is, and
//! compared with the lookup value by the search's own comparison.
//!
//! What it cannot answer it leaves to the search: wildcards, regular expressions, a lookup value
//! that is blank, a function or a text beyond the plain ones, a number past Excel's largest, a line
//! holding a value the search refuses, and a text the comparison cannot decide.
//!
//! The index knows nothing of the workbook. Its owner keeps it only while the cells it was made
//! from hold the values they had.

use super::{Item, Target, item};
use crate::kernel::Site;
use crate::value::{CalcValue, CoreRef};
use std::collections::HashMap;

/// The lookup value of an exact search an index can answer, as MATCH, VLOOKUP, HLOOKUP, XMATCH and
/// XLOOKUP compare it.
pub struct ExactKey<'k> {
    site: &'k Site<'k>,
    target: &'k Target<'k>,
    key: Key,
    from_end: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    /// The number's bits, -0 as 0: the search compares numbers by value.
    Number(u64),
    Logical(bool),
    Text(Box<[u8]>),
}

impl Key {
    fn number(n: f64) -> Self {
        Key::Number(if n == 0.0 { 0 } else { n.to_bits() })
    }
}

/// `text` with a-z folded, when it is plain (the module documentation).
fn plain(text: &[u16]) -> Option<Box<[u8]>> {
    text.iter()
        .map(|&unit| match unit {
            0x20..=0x7A => Some((unit as u8).to_ascii_uppercase()),
            _ => None,
        })
        .collect()
}

impl<'k> ExactKey<'k> {
    /// The search for `target` from the line's start, or its end; `None` when an index cannot
    /// answer it.
    pub(super) fn new(site: &'k Site<'k>, target: &'k Target<'k>, from_end: bool) -> Option<Self> {
        let key = match target {
            Target::Value(Item::Number(n)) => Key::number(*n),
            Target::Value(Item::Logical(b)) => Key::Logical(*b),
            Target::Value(Item::Text(text)) => Key::Text(plain(text)?),
            Target::Pattern(pattern, longest) => {
                let text = pattern.literal()?;
                if longest.is_some_and(|longest| text.len() > longest) {
                    return None;
                }
                Key::Text(plain(text)?)
            }
            Target::Value(_) | Target::Regex(_) => return None,
        };
        Some(ExactKey { site, target, key, from_end })
    }

    /// Whether the search takes the last equal cell of the line, not the first.
    pub fn from_end(&self) -> bool {
        self.from_end
    }
}

/// What an index says of a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indexed {
    /// The search ends at this position (from 0).
    At(u64),
    /// No cell the index holds is equal.
    Absent,
    /// The index cannot say: the caller searches the line.
    Undecided,
}

/// The index of one line's cells, from its start.
#[derive(Debug, Default)]
pub struct LineIndex {
    /// The first and the last position of each value.
    places: HashMap<Key, (u64, u64)>,
    /// The texts that are not plain, in order.
    others: Vec<(u64, CalcValue)>,
}

impl LineIndex {
    /// How many values the index holds: what its memory grows with.
    pub fn held(&self) -> usize {
        self.places.len() + self.others.len()
    }

    /// Adds the cell at `at`, which follows every cell added before, and says whether `key` ends
    /// there in a search from the start. [`Indexed::Undecided`] when the line cannot be indexed.
    pub fn push(&mut self, at: u64, value: &CalcValue, key: &ExactKey<'_>) -> Indexed {
        let Ok(cell) = item(key.site, 1, value) else {
            return Indexed::Undecided;
        };
        let held = match cell {
            Item::Number(n) => Key::number(n),
            Item::Logical(b) => Key::Logical(b),
            Item::Text(text) => match plain(text) {
                Some(text) => Key::Text(text),
                None => {
                    self.others.push((at, value.clone()));
                    return match key.target.hits(key.site, cell) {
                        Ok(true) => Indexed::At(at),
                        Ok(false) => Indexed::Absent,
                        Err(_) => Indexed::Undecided,
                    };
                }
            },
            // No lookup value of an [`ExactKey`] is equal to one of these.
            Item::Overflow(_) | Item::Error(_) | Item::Blank => return Indexed::Absent,
            Item::Callable(_) => return Indexed::Undecided,
        };
        let hit = held == key.key;
        self.places.entry(held).and_modify(|(_, last)| *last = at).or_insert((at, at));
        if hit { Indexed::At(at) } else { Indexed::Absent }
    }

    /// Where the search for `key` ends among the cells the index holds.
    pub fn find(&self, key: &ExactKey<'_>) -> Indexed {
        let place = self.places.get(&key.key).map(|&(first, last)| if key.from_end { last } else { first });
        if matches!(key.key, Key::Text(_)) && !self.others.is_empty() {
            // The other texts the search meets before that place, as it compares them.
            let met = |value: &CalcValue| match value.core_ref() {
                CoreRef::Text(text) => key.target.hits(key.site, Item::Text(text.utf16_code_units())),
                _ => Ok(false),
            };
            let mut before: Box<dyn Iterator<Item = &(u64, CalcValue)>> = if key.from_end {
                Box::new(self.others.iter().rev().take_while(|(at, _)| place.is_none_or(|place| *at > place)))
            } else {
                Box::new(self.others.iter().take_while(|(at, _)| place.is_none_or(|place| *at < place)))
            };
            if let Some(decided) = before.find_map(|(at, value)| match met(value) {
                Ok(true) => Some(Indexed::At(*at)),
                Ok(false) => None,
                Err(_) => Some(Indexed::Undecided),
            }) {
                return decided;
            }
        }
        place.map_or(Indexed::Absent, Indexed::At)
    }
}
