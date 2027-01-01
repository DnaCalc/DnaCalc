//! Authored note and threaded-comment text with the source identity retained for lossless saves.
use crate::value::{CellKey, GridArea};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReviewSource {
    NewNote {
        part: String,
        id: String,
    },
    Note {
        part: String,
        origin: CellKey,
        uid: Option<String>,
    },
    Thread {
        part: String,
        id: String,
        parent: Option<String>,
        person: String,
        timestamp: Option<String>,
        resolved: bool,
    },
}
impl ReviewSource {
    pub fn part(&self) -> &str {
        match self {
            Self::Note { part, .. } | Self::Thread { part, .. } | Self::NewNote { part, .. } => {
                part
            }
        }
    }
    pub fn threaded(&self) -> bool {
        matches!(self, Self::Thread { .. })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReviewNote {
    pub at: CellKey,
    pub author: String,
    pub text: String,
    pub spans: Vec<NoteSpan>,
    pub source_xml: Option<std::sync::Arc<[u8]>>,
    pub source: Option<ReviewSource>,
    /// Text carrying mentions or unsupported annotations is preserved until their offsets can move.
    pub editable: bool,
    /// Text annotations whose offsets this editor cannot transform.
    pub annotated: bool,
    /// Legacy compatibility text for a threaded comment, retained but not a second annotation.
    pub compatibility: bool,
    /// The note stands open beside its cell.
    pub shown: bool,
    /// Where the note's box stands and its color; `None` for the box Excel gives a new note.
    pub frame: Option<NoteFrame>,
    /// Which note this is, wherever a sort or a cut takes it.
    pub serial: crate::Serial,
}

/// The box of a note. Its corners count from the note's cell, so the box goes along when the note moves.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NoteFrame {
    pub from: NoteCorner,
    pub to: NoteCorner,
    /// `RRGGBB`, `none` for a box without a fill, or `None` for the color of a new note.
    pub fill: Option<String>,
    /// The box keeps the size of its text (`TextFrame.AutoSize`).
    pub auto_size: bool,
    /// A protected sheet keeps the box (`Shape.Locked`).
    pub locked: bool,
}

/// A corner of a note's box: the cell it is in, counted from the note's cell, and the offset in that cell in pixels at
/// 100 %.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoteCorner {
    pub columns: i32,
    pub dx: u32,
    pub rows: i32,
    pub dy: u32,
}

impl NoteFrame {
    /// The box a note is saved with when nothing states one.
    pub fn unstated(at: CellKey) -> Self {
        let top = (at.row() - 1).min(crate::value::MAX_ROWS - 4);
        let left = at.column().min(crate::value::MAX_COLUMNS - 4);
        Self::of_anchor(at, [left, 15, top, 2, left + 3, 31, top + 3, 9], None)
    }

    /// The box of the note at `at` from the eight numbers of its `x:Anchor`: column, offset, row and offset of the top
    /// left corner and then of the bottom right one, counted from 0.
    pub fn of_anchor(at: CellKey, [left, dx, top, dy, right, dx2, bottom, dy2]: [u32; 8], fill: Option<String>) -> Self {
        let corner = |column: u32, dx, row: u32, dy| NoteCorner {
            columns: column as i32 + 1 - at.column() as i32,
            dx,
            rows: row as i32 + 1 - at.row() as i32,
            dy,
        };
        Self { from: corner(left, dx, top, dy), to: corner(right, dx2, bottom, dy2), fill, auto_size: false, locked: true }
    }

    /// The numbers of `x:Anchor` for the note at `at`, kept inside the worksheet.
    pub fn anchor(&self, at: CellKey) -> [u32; 8] {
        use crate::value::{MAX_COLUMNS, MAX_ROWS};
        let place = |from: u32, by: i32, max: u32| (i64::from(from) - 1 + i64::from(by)).clamp(0, i64::from(max) - 1) as u32;
        let corner = |corner: NoteCorner| [
            place(at.column(), corner.columns, MAX_COLUMNS), corner.dx,
            place(at.row(), corner.rows, MAX_ROWS), corner.dy,
        ];
        let ([a, b, c, d], [e, f, g, h]) = (corner(self.from), corner(self.to));
        [a, b, c, d, e, f, g, h]
    }

    /// The box after rows or columns were inserted or deleted, for the note that went from `at` to `to`: each corner
    /// goes with its cell, as Excel writes it.
    pub(crate) fn moved(&self, edit: crate::AxisEdit, at: CellKey, to: CellKey) -> Self {
        let mut anchor = self.anchor(at);
        for corner in match edit.axis() {
            crate::Axis::Columns => [0, 4],
            crate::Axis::Rows => [2, 6],
        } {
            anchor[corner] = crate::structural::kept_position(edit, anchor[corner] + 1) - 1;
        }
        Self { auto_size: self.auto_size, locked: self.locked, ..Self::of_anchor(to, anchor, self.fill.clone()) }
    }
}

/// Plain compatibility text for readers that do not understand threaded comments.
pub fn review_thread_text(notes: &[ReviewNote], at: CellKey) -> String {
    notes
        .iter()
        .filter(|n| n.at == at && n.source.as_ref().is_some_and(ReviewSource::threaded))
        .map(|n| format!("{}: {}", n.author, n.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}
// Rich note spans use UTF-16 offsets.

use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NoteStyle {
    /// Unedited run properties, including properties the renderer does not understand.
    pub source: Option<Arc<[u8]>>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<String>,
    pub size: Option<String>,
    pub font: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NoteSpan {
    pub start: u32,
    pub end: u32,
    pub style: NoteStyle,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteStylePatch {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub color: Option<String>,
    pub strike: Option<bool>,
    pub size: Option<String>,
    pub font: Option<String>,
    pub clear: bool,
}
impl NoteStyle {
    fn patched(&self, patch: &NoteStylePatch) -> Self {
        let mut next = if patch.clear {
            Self::default()
        } else {
            self.clone()
        };
        if let Some(v) = patch.bold {
            next.bold = v;
        }
        if let Some(v) = patch.italic {
            next.italic = v;
        }
        if let Some(v) = patch.underline {
            next.underline = v;
        }
        if let Some(v) = &patch.color {
            next.color = Some(v.clone());
        }
        if let Some(v) = patch.strike {
            next.strike = v;
        }
        if let Some(v) = &patch.size {
            next.size = Some(v.clone());
        }
        if let Some(v) = &patch.font {
            next.font = Some(v.clone());
        }
        next
    }
}
impl ReviewNote {
    pub fn valid_spans(&self) -> bool {
        let len = self.text.encode_utf16().count() as u32;
        let mut last = 0;
        self.spans.iter().all(|span| {
            let valid = span.start >= last
                && span.start < span.end
                && span.end <= len
                && boundary(&self.text, span.start)
                && boundary(&self.text, span.end);
            last = span.end;
            valid
        })
    }
    pub fn style_at(&self, offset: u32) -> NoteStyle {
        self.spans
            .iter()
            .find(|s| s.start <= offset && offset < s.end)
            .map(|s| s.style.clone())
            .unwrap_or_default()
    }
    /// Existing style survives unchanged prefixes/suffixes; replacement text takes the style at
    /// its first replaced character (or the preceding character when appended).
    pub fn replace_text(&mut self, text: String) {
        if self.text == text {
            return;
        }
        let old: Vec<_> = self.text.encode_utf16().collect();
        let new: Vec<_> = text.encode_utf16().collect();
        let mut prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        while !boundary(&self.text, prefix as u32) || !boundary(&text, prefix as u32) {
            prefix -= 1;
        }
        let mut suffix = old[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        while !boundary(&self.text, (old.len() - suffix) as u32)
            || !boundary(&text, (new.len() - suffix) as u32)
        {
            suffix -= 1;
        }
        let inherit = self.style_at((prefix as u32).min((old.len() as u32).saturating_sub(1)));
        let mut spans = Vec::new();
        for span in &self.spans {
            if span.start < prefix as u32 {
                push_span(
                    &mut spans,
                    span.start,
                    span.end.min(prefix as u32),
                    span.style.clone(),
                );
            }
        }
        push_span(
            &mut spans,
            prefix as u32,
            (new.len() - suffix) as u32,
            inherit,
        );
        let delta = new.len() as i64 - old.len() as i64;
        for span in &self.spans {
            let start = span.start.max((old.len() - suffix) as u32);
            if start < span.end {
                push_span(
                    &mut spans,
                    (i64::from(start) + delta) as u32,
                    (i64::from(span.end) + delta) as u32,
                    span.style.clone(),
                );
            }
        }
        self.text = text;
        self.spans = spans;
    }
    pub fn format(
        &mut self,
        start: u32,
        end: u32,
        patch: &NoteStylePatch,
    ) -> Result<(), &'static str> {
        let len = self.text.encode_utf16().count() as u32;
        if start >= end || end > len || !boundary(&self.text, start) || !boundary(&self.text, end) {
            return Err("Select complete characters within the note");
        }
        let mut boundaries = vec![0, len, start, end];
        for span in &self.spans {
            boundaries.extend([span.start, span.end]);
        }
        boundaries.sort_unstable();
        boundaries.dedup();
        let mut spans = Vec::new();
        for pair in boundaries.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let style = self.style_at(a);
            let style = if a >= start && b <= end {
                style.patched(patch)
            } else {
                style
            };
            push_span(&mut spans, a, b, style);
        }
        self.spans = spans;
        Ok(())
    }
}
pub fn note_segments(note: &ReviewNote) -> Vec<(String, NoteStyle)> {
    if !note.valid_spans() {
        return vec![(note.text.clone(), NoteStyle::default())];
    }
    let units: Vec<_> = note.text.encode_utf16().collect();
    let mut out = Vec::new();
    let mut at = 0usize;
    for span in &note.spans {
        let (a, b) = (span.start as usize, span.end as usize);
        if a > at {
            out.push((
                String::from_utf16_lossy(&units[at..a]),
                NoteStyle::default(),
            ));
        }
        out.push((String::from_utf16_lossy(&units[a..b]), span.style.clone()));
        at = b;
    }
    if at < units.len() {
        out.push((String::from_utf16_lossy(&units[at..]), NoteStyle::default()));
    }
    out
}
fn push_span(spans: &mut Vec<NoteSpan>, start: u32, end: u32, style: NoteStyle) {
    if start >= end || style == NoteStyle::default() {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.end == start
        && last.style == style
    {
        last.end = end;
    } else {
        spans.push(NoteSpan { start, end, style });
    }
}
fn boundary(text: &str, offset: u32) -> bool {
    let mut at = 0;
    for c in text.chars() {
        if at == offset {
            return true;
        }
        at += c.len_utf16() as u32;
    }
    at == offset
}

/// A hyperlink placement; its target and other fields retain their source identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReviewLink {
    pub area: GridArea,
    /// Index of the retained hyperlink element in its source worksheet, when loaded from a file.
    pub source: Option<u32>,
    pub target: Option<String>,
    pub location: Option<String>,
    pub display: Option<String>,
    pub tooltip: Option<String>,
}
