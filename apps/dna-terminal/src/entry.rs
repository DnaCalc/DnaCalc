//! The open draft: its caret, and pointing at cells with the arrow keys. The text itself is the client's.

use crate::window::Window;
use calc_formula_kernel::references::{cycle_anchors, expects_reference};
use calc_skin::address::address;
use calc_skin::editor::replace_text;
use calc_skin::grid::{Direction, Key};
use calc_skin::query;
use dna_skin_runtime::client::Client;
use dna_skin_runtime::commands::InputMode;
use dna_skin_runtime::movement::{rectangle, step};

/// The reference that the arrow keys move, and where it stands in the draft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pointing {
    pub anchor: Key,
    pub cursor: Key,
    start: usize,
    end: usize,
}

impl Window {
    /// Begins a draft at the active cell: `text` typed over the entry, or the entry itself with the caret at its end.
    pub(crate) fn begin(&self, text: Option<String>) {
        let Some(at) = self.active() else { return };
        self.show(at);
        let current = self.entry().unwrap_or_default();
        self.update(|client| match text {
            Some(text) => client.begin_edit(at, Some(text), &current),
            None => client.open_cell_edit(at, &current, None),
        });
        let end = self.draft().map_or(0, |text| units(&text));
        self.view(|view| {
            view.caret = end;
            view.pointing = None;
        });
    }

    pub(crate) fn draft(&self) -> Option<String> {
        self.peek(|client| client.edit().map(|edit| edit.text.clone()))
    }

    /// Writes `text` where the caret is. It ends pointing.
    pub(crate) fn type_text(&self, text: &str) {
        self.update(Client::resume_entry_after_point);
        self.replace(|_, caret, over| (caret, if over { caret + units(text) } else { caret }, text.to_owned()));
    }

    /// Puts another text in place of a part of the draft, and the caret after it.
    fn replace(&self, part: impl FnOnce(&str, usize, bool) -> (usize, usize, String)) {
        let Some((draft, over)) = self.peek(|client| client.edit().map(|edit| (edit.text.clone(), edit.overtype))) else { return };
        let (start, end, insert) = part(&draft, self.view(|view| view.caret), over);
        let (text, caret) = replace_text(&draft, start, end, &insert);
        self.set_draft(text, caret);
    }

    pub(crate) fn set_draft(&self, text: String, caret: usize) {
        self.update(|client| client.edit_text(text));
        self.view(|view| {
            view.caret = caret;
            view.pointing = None;
        });
    }

    pub(crate) fn rub_out(&self, forward: bool) {
        self.update(Client::resume_entry_after_point);
        self.replace(|draft, caret, _| {
            let to = beside(draft, caret, forward);
            (caret.min(to), caret.max(to), String::new())
        });
    }

    pub(crate) fn delete_to_line_end(&self) {
        self.replace(|draft, caret, _| (caret, line_end(draft, caret), String::new()));
    }

    pub(crate) fn line_break(&self) {
        let Some(draft) = self.draft() else { return };
        let caret = self.view(|view| view.caret);
        let (text, caret) = replace_text(&draft, caret, caret, "\n");
        self.update(|client| client.edit_with_line_break(text));
        self.view(|view| view.caret = caret);
    }

    pub(crate) fn cycle_reference(&self) {
        let Some(draft) = self.draft() else { return };
        let (caret, pointing) = self.view(|view| (view.caret, view.pointing));
        // Both ends of a range that was just pointed at, and the cell alone at the caret anywhere else.
        let pointing = pointing.filter(|pointing| pointing.end == caret);
        let start = pointing.map_or(caret, |pointing| pointing.start);
        if let Some((text, _, end)) = cycle_anchors(&draft, start, caret) {
            self.set_draft(text, end);
            // The next F4 goes on with the same range.
            self.view(|view| view.pointing = pointing.map(|pointing| Pointing { end, ..pointing }));
        }
    }

    /// An arrow key in a draft: it moves the pointed cell where the formula can take one, moves the caret in Edit
    /// mode, and otherwise ends the entry and moves on.
    pub(crate) fn arrow(&self, direction: Direction, extend: bool, edge: bool) {
        if self.point(direction, extend, edge) {
            return;
        }
        if self.mode() == InputMode::Enter && !extend && !edge {
            let window = self.clone();
            return self.commit_then(move |_| window.move_by(direction));
        }
        self.update(Client::resume_entry_after_point);
        self.update(Client::start_caret_edit);
        let Some(draft) = self.draft() else { return };
        self.view(|view| {
            view.pointing = None;
            view.caret = match direction {
                Direction::Left if edge => word(&draft, view.caret, false),
                Direction::Right if edge => word(&draft, view.caret, true),
                Direction::Left => beside(&draft, view.caret, false),
                Direction::Right => beside(&draft, view.caret, true),
                Direction::Up => line_above(&draft, view.caret),
                Direction::Down => line_below(&draft, view.caret),
            };
        });
    }

    pub(crate) fn caret_to_line(&self, end: bool) {
        self.update(Client::start_caret_edit);
        let Some(draft) = self.draft() else { return };
        self.view(|view| {
            view.pointing = None;
            view.caret = if end { line_end(&draft, view.caret) } else { line_start(&draft, view.caret) };
        });
    }

    /// The reference being moved, or the place where one can begin.
    fn pointed(&self) -> Option<Pointing> {
        let (draft, mode, at) = self.peek(|client| client.edit().map(|edit| (edit.text.clone(), edit.mode, edit.at)))?;
        let (caret, pointing) = self.view(|view| (view.caret, view.pointing));
        if let Some(pointing) = pointing.filter(|pointing| pointing.end == caret) {
            return Some(pointing);
        }
        (mode != InputMode::Edit && expects_reference(&draft, caret, caret))
            .then_some(Pointing { anchor: at, cursor: at, start: caret, end: caret })
    }

    fn point(&self, direction: Direction, extend: bool, edge: bool) -> bool {
        let Some(from) = self.pointed() else { return false };
        if edge {
            self.ask(query::DataEdgeFrom { at: from.cursor, direction }, move |window, answer| {
                if window.pointed() == Some(from) {
                    window.point_to(from, answer.body, extend);
                }
            });
            return true;
        }
        let (rows, columns) = match direction {
            Direction::Up => (-1, 0),
            Direction::Down => (1, 0),
            Direction::Left => (0, -1),
            Direction::Right => (0, 1),
        };
        self.point_to(from, step(from.cursor, rows, columns), extend);
        true
    }

    /// A click on a cell while a formula is typed. `false` when the formula has no place for it.
    pub(crate) fn point_at(&self, at: Key, extend: bool) -> bool {
        // In Edit mode a click points too, unlike an arrow key.
        let from = self.pointed().or_else(|| {
            let (draft, caret) = (self.draft()?, self.view(|view| view.caret));
            expects_reference(&draft, caret, caret).then_some(Pointing { anchor: at, cursor: at, start: caret, end: caret })
        });
        from.map(|from| self.point_to(from, at, extend)).is_some()
    }

    fn point_to(&self, from: Pointing, cursor: Key, extend: bool) {
        let Some(draft) = self.draft() else { return };
        let anchor = if extend { from.anchor } else { cursor };
        let area = rectangle(anchor, cursor);
        let mut reference = address(area.0.2, area.0.3);
        if anchor != cursor {
            reference = format!("{reference}:{}", address(area.1.2, area.1.3));
        }
        let (text, end) = replace_text(&draft, from.start, from.end, &reference);
        self.update(Client::start_pointing_from_draft);
        self.update(|client| client.edit_text(text));
        self.view(|view| {
            view.caret = end;
            view.pointing = Some(Pointing { anchor, cursor, start: from.start, end });
        });
        self.show(cursor);
    }
}

pub(crate) fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Where a UTF-16 offset is in the bytes of `text`.
pub(crate) fn byte_of(text: &str, unit: usize) -> usize {
    let mut seen = 0;
    text.char_indices().find(|(_, c)| {
        let here = seen;
        seen += c.len_utf16();
        here >= unit
    }).map_or(text.len(), |(at, _)| at)
}

/// The offset one character on from `caret`, or back.
fn beside(text: &str, caret: usize, forward: bool) -> usize {
    let at = byte_of(text, caret);
    if forward {
        caret + text[at..].chars().next().map_or(0, char::len_utf16)
    } else {
        caret - text[..at].chars().next_back().map_or(0, char::len_utf16)
    }
}

/// The start of the next word, or of this one or the one before.
fn word(text: &str, caret: usize, forward: bool) -> usize {
    let at = byte_of(text, caret);
    let part = |c: char| c.is_alphanumeric();
    if forward {
        let rest = &text[at..];
        let after = rest.trim_start_matches(part).trim_start_matches(|c| !part(c));
        caret + units(&rest[..rest.len() - after.len()])
    } else {
        units(text[..at].trim_end_matches(|c| !part(c)).trim_end_matches(part))
    }
}

fn line_start(text: &str, caret: usize) -> usize {
    let before = &text[..byte_of(text, caret)];
    before.rfind('\n').map_or(0, |at| units(&before[..=at]))
}

fn line_end(text: &str, caret: usize) -> usize {
    let rest = &text[byte_of(text, caret)..];
    caret + units(rest.split('\n').next().unwrap_or_default())
}

/// The same place in the line above; the start of the text when there is none.
fn line_above(text: &str, caret: usize) -> usize {
    let start = line_start(text, caret);
    if start == 0 {
        return 0;
    }
    let above = line_start(text, start - 1);
    (above + caret - start).min(start - 1)
}

fn line_below(text: &str, caret: usize) -> usize {
    let end = line_end(text, caret);
    if end == units(text) {
        return end;
    }
    (end + 1 + caret - line_start(text, caret)).min(line_end(text, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_moves_by_characters_words_and_lines() {
        let text = "a😀b\nlong line";
        assert_eq!((beside(text, 1, true), beside(text, 3, false)), (3, 1));
        assert_eq!((line_below(text, 1), line_above(text, 12), line_end(text, 0), line_start(text, 7)), (6, 4, 4, 5));
        assert_eq!((word("=SUM(A1)", 8, false), word("=SUM(A1)", 1, true), word("=SUM", 0, false)), (5, 5, 0));
    }
}
