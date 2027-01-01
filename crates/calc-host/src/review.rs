//! Authored review operations share the workbook transaction, history and save route.
use crate::{CellEdit, HostState};
use calc_doc_model::{NoteFrame, NoteStylePatch, ReviewNote, ReviewSource};
use calc_value::{CellKey, ReferenceLike, SheetId};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
/// An authored change to a cell note or threaded comment.
pub enum ReviewAction {
    /// Create a note, start a comment thread, or reply to a thread.
    Create {
        /// Index of the parent comment in the sheet review records, if replying.
        parent: Option<u32>,
        /// Create a threaded comment when true or a legacy note when false.
        threaded: bool,
        /// Display name of the author.
        author: String,
        /// Text to store in the note or comment.
        text: String,
        /// Application-supplied ISO date and time for a threaded comment.
        timestamp: String,
    },
    /// Apply rich-text formatting to part of a legacy note.
    Format {
        /// Index of the record in the sheet review records.
        index: u32,
        /// Replacement note text to which the formatting span applies.
        text: String,
        /// Start of the formatting span in UTF-16 code units.
        start: u32,
        /// End of the formatting span in UTF-16 code units, exclusive.
        end: u32,
        /// Style changes to apply within the span.
        patch: NoteStylePatch,
    },
    /// Resolve or reopen a comment thread.
    Resolve {
        /// Index of the record in the sheet review records.
        index: u32,
        /// Resolve the thread when true or reopen it when false.
        resolved: bool,
    },
    /// Remove a comment thread by its first comment, or one of its replies.
    Remove {
        /// Index of the record in the sheet review records.
        index: u32,
    },
    /// Leave a note open beside its cell, or close it.
    Show {
        /// Index of the record in the sheet review records.
        index: u32,
        /// Open when true.
        shown: bool,
    },
    /// Put a note's box at another place, or give it another size.
    Place {
        /// Index of the record in the sheet review records.
        index: u32,
        /// The column, the offset in it, the row and the offset in it of the top left corner and then of the bottom right
        /// one, counted from 0, the offsets in pixels at 100 %.
        anchor: [u32; 8],
    },
    /// Replace the text of an existing note or comment.
    Edit {
        /// Index of the record in the sheet review records.
        index: u32,
        /// Replacement text.
        text: String,
    },
}
/// The edit that gives `at` a note of `text`, which may be empty.
pub(crate) fn new_note(host: &HostState, at: CellKey, author: &str, text: &str) -> Result<Vec<CellEdit>, String> {
    editable(host, at.sheet())?;
    check_text(text)?;
    let mut notes = host.model().definitions().review_notes(at.sheet()).to_vec();
    if notes.len() >= 5000 {
        return Err("This worksheet already has 5,000 review records (dc-971p)".into());
    }
    let source = ReviewSource::NewNote { part: part_for(host, at.sheet(), &notes, false)?, id: fresh_guid(host, &[]) };
    notes.push(ReviewNote {
        at,
        author: author.to_owned(),
        text: text.to_owned(),
        spans: Vec::new(),
        source_xml: None,
        source: Some(source),
        editable: true,
        annotated: false,
        compatibility: false,
        shown: false,
        frame: Some(new_frame(host, at)),
        serial: Default::default(),
    });
    refresh_compatibility(&mut notes, at);
    validate(host, at.sheet(), &notes)?;
    Ok(vec![CellEdit::ReviewNotes { sheet: at.sheet(), notes }])
}

pub(crate) fn prepare(
    host: &HostState,
    at: CellKey,
    revision: u64,
    action: ReviewAction,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err("The workbook changed; reopen this note or comment".into());
    }
    editable(host, at.sheet())?;
    let mut notes = host.model().definitions().review_notes(at.sheet()).to_vec();
    match action {
        ReviewAction::Create {
            parent,
            threaded,
            author,
            text,
            timestamp,
        } => {
            if notes.len() >= 5000 {
                return Err("This worksheet already has 5,000 review records (dc-971p)".into());
            }
            let author = author.trim().to_owned();
            if author.is_empty() || author.encode_utf16().count() > 255 || text.trim().is_empty() {
                return Err("Enter an author and some note or comment text".into());
            }
            check_text(&text)?;
            let parent = if let Some(index) = parent {
                let note = notes
                    .get(index as usize)
                    .filter(|n| n.at == at)
                    .ok_or("The parent comment no longer belongs to this cell")?;
                match &note.source {
                    Some(ReviewSource::Thread {
                        id,
                        parent,
                        resolved,
                        ..
                    }) if threaded => {
                        let root = root_id(&notes, id)?;
                        if *resolved
                            || notes.iter().any(|n| {
                                matches!(&n.source, Some(ReviewSource::Thread { id, resolved: true, .. }) if id == &root)
                            })
                        {
                            return Err("Reopen the resolved thread before replying".into());
                        }
                        Some(root)
                    }
                    _ => return Err("Replies need a threaded comment".into()),
                }
            } else {
                if notes.iter().any(|n| n.at == at && !n.compatibility) {
                    return Err(
                        "This cell already has a note or comment; edit it or reply to its thread"
                            .into(),
                    );
                }
                None
            };
            let part = part_for(host, at.sheet(), &notes, threaded)?;
            let id = fresh_guid(host, &[]);
            if threaded {
                if timestamp.is_empty()
                    || timestamp.len() > 40
                    || !timestamp
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b"-:TZ.+".contains(&b))
                {
                    return Err(
                        "A comment needs an ISO date and time supplied by the application".into(),
                    );
                }
                let person = host
                    .model()
                    .definitions()
                    .all_review_notes()
                    .flat_map(|(_, n)| n)
                    .find_map(|n| match &n.source {
                        Some(ReviewSource::Thread { person, .. }) if n.author == author => {
                            Some(person.clone())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| fresh_guid(host, &[&id]));
                let root = parent.is_none();
                notes.push(ReviewNote {
                    at,
                    author,
                    text,
                    spans: Vec::new(),
                    source_xml: None,
                    source: Some(ReviewSource::Thread {
                        part,
                        id: id.clone(),
                        parent,
                        person,
                        timestamp: Some(timestamp),
                        resolved: false,
                    }),
                    editable: true,
                    annotated: false,
                    compatibility: false,
                    shown: false,
                    frame: None,
                    serial: Default::default(),
                });
                if root {
                    let part = part_for(host, at.sheet(), &notes, false)?;
                    let used = notes
                        .iter()
                        .filter_map(|n| n.source.as_ref())
                        .flat_map(|s| match s {
                            ReviewSource::Thread { id, person, .. } => {
                                vec![id.as_str(), person.as_str()]
                            }
                            ReviewSource::NewNote { id, .. } => vec![id.as_str()],
                            _ => vec![],
                        })
                        .collect::<Vec<_>>();
                    let fallback_id = fresh_guid(host, &used);
                    notes.push(ReviewNote {
                        at,
                        author: format!("tc={id}"),
                        text: String::new(),
                        spans: Vec::new(),
                        source_xml: None,
                        source: Some(ReviewSource::NewNote {
                            part,
                            id: fallback_id,
                        }),
                        editable: false,
                        annotated: false,
                        compatibility: true,
                        shown: false,
                        frame: None,
                        serial: Default::default(),
                    });
                }
            } else {
                notes.push(ReviewNote {
                    at,
                    author,
                    text,
                    spans: Vec::new(),
                    source_xml: None,
                    source: Some(ReviewSource::NewNote { part, id }),
                    editable: true,
                    annotated: false,
                    compatibility: false,
                    shown: false,
                    frame: Some(new_frame(host, at)),
                    serial: Default::default(),
                });
            }
        }
        ReviewAction::Show { index, shown } => {
            let note = notes
                .get_mut(index as usize)
                .filter(|n| n.at == at && !n.compatibility)
                .ok_or("The note no longer belongs to this cell")?;
            if note.source.as_ref().is_some_and(ReviewSource::threaded) {
                return Err("Only a note can stay open".into());
            }
            note.shown = shown;
        }
        ReviewAction::Place { index, anchor } => {
            use calc_doc_model::value::{MAX_COLUMNS, MAX_ROWS};
            let note = notes
                .get_mut(index as usize)
                .filter(|n| n.at == at && !n.compatibility)
                .ok_or("The note no longer belongs to this cell")?;
            if note.source.as_ref().is_some_and(ReviewSource::threaded) {
                return Err("Only a note has a box".into());
            }
            let [left, dx, top, dy, right, dx2, bottom, dy2] = anchor;
            if (left, dx) > (right, dx2) || (top, dy) > (bottom, dy2) || right >= MAX_COLUMNS || bottom >= MAX_ROWS {
                return Err("Choose a place on the worksheet for the note".into());
            }
            let fill = note_frame(note).fill;
            note.frame = Some(NoteFrame::of_anchor(at, anchor, fill));
        }
        ReviewAction::Edit { index, text } => {
            check_text(&text)?;
            let note = notes
                .get_mut(index as usize)
                .filter(|n| n.at == at)
                .ok_or("The note no longer belongs to this cell")?;
            if !note.editable {
                return Err("This comment has annotations whose text offsets cannot be edited yet (dc-971p)".into());
            }
            note.replace_text(text);
        }
        ReviewAction::Format {
            index,
            text,
            start,
            end,
            mut patch,
        } => {
            check_text(&text)?;
            if let Some(color) = &patch.color {
                patch.color = crate::format::color(color)?.and_then(|c| c.rgb);
            }
            let note = notes
                .get_mut(index as usize)
                .filter(|n| n.at == at)
                .ok_or("The note no longer belongs to this cell")?;
            if !note.editable || note.source.as_ref().is_some_and(ReviewSource::threaded) {
                return Err("Rich text formatting applies to legacy notes".into());
            }
            note.replace_text(text);
            note.format(start, end, &patch).map_err(str::to_owned)?;
        }
        ReviewAction::Remove { index } => {
            let note = notes
                .get(index as usize)
                .filter(|n| n.at == at)
                .ok_or("The comment no longer belongs to this cell")?;
            let id = match &note.source {
                Some(ReviewSource::Thread { id, .. }) => id.clone(),
                _ => return Err("Choose a threaded comment".into()),
            };
            if root_id(&notes, &id)? == id {
                notes.retain(|n| n.at != at);
            } else {
                notes.remove(index as usize);
            }
        }
        ReviewAction::Resolve { index, resolved } => {
            let note = notes
                .get(index as usize)
                .filter(|n| n.at == at)
                .ok_or("The comment no longer belongs to this cell")?;
            let root = match &note.source {
                Some(ReviewSource::Thread { id, .. }) => root_id(&notes, id)?,
                _ => return Err("Choose a threaded comment".into()),
            };
            let root = notes
                .iter_mut()
                .find(|n| matches!(&n.source,Some(ReviewSource::Thread{id,..})if id==&root))
                .ok_or("The root comment is unavailable")?;
            if let Some(ReviewSource::Thread { resolved: old, .. }) = &mut root.source {
                *old = resolved;
            }
        }
    }
    refresh_compatibility(&mut notes, at);
    validate(host, at.sheet(), &notes)?;
    if notes == host.model().definitions().review_notes(at.sheet()) {
        Ok(Vec::new())
    } else {
        Ok(vec![CellEdit::ReviewNotes {
            sheet: at.sheet(),
            notes,
        }])
    }
}
/// The box of a note. One that no box was stated for gets the box it is saved with.
pub fn note_frame(note: &ReviewNote) -> NoteFrame {
    note.frame.clone().unwrap_or_else(|| NoteFrame::unstated(note.at))
}

/// The box Excel gives a new note: 144 by 79 pixels, 15 pixels to the right of the cell, and 10 pixels below the top of the
/// row above it, or 2 below the top of the first row (read from notes in workbooks Excel saved, dc-971p.57).
fn new_frame(host: &HostState, at: CellKey) -> NoteFrame {
    use calc_doc_model::value::{MAX_COLUMNS, MAX_ROWS};
    const PIXELS_PER_POINT: f64 = 96.0 / 72.0;
    let walk = |start: u32, offset: u32, length: u32, max: u32, size: &dyn Fn(u32) -> f64| {
        let (mut index, mut left) = (start, f64::from(offset + length));
        while index < max && left >= size(index) {
            left -= size(index);
            index += 1;
        }
        (index, left.round() as u32)
    };
    let sheet = at.sheet();
    let left = (at.column() + 1).min(MAX_COLUMNS - 3);
    let (top, dy) = if at.row() == 1 { (1, 2) } else { ((at.row() - 1).min(MAX_ROWS - 4), 10) };
    let (right, dx2) = walk(left, 15, 144, MAX_COLUMNS, &|column| (host.column_points(sheet, column) * PIXELS_PER_POINT).round());
    let (bottom, dy2) = walk(top, dy, 79, MAX_ROWS, &|row| (host.row_points(sheet, row) * PIXELS_PER_POINT).round());
    NoteFrame::of_anchor(at, [left - 1, 15, top - 1, dy, right - 1, dx2, bottom - 1, dy2], None)
}
/// The size a note's text has when nothing states another.
pub(crate) const NOTE_POINTS: f64 = 9.;

/// The box of a note as left, top, width and height in points.
pub(crate) fn note_rectangle(host: &HostState, note: &ReviewNote) -> [f64; 4] {
    let [left, dx, top, dy, right, dx2, bottom, dy2] = note_frame(note).anchor(note.at);
    let corner = |column: u32, dx: u32, row: u32, dy: u32| {
        let (x, y) = host.cell_corner(note.at.sheet(), row + 1, column + 1);
        (x + f64::from(dx) * 0.75, y + f64::from(dy) * 0.75)
    };
    let ((x, y), (x2, y2)) = (corner(left, dx, top, dy), corner(right, dx2, bottom, dy2));
    [x, y, x2 - x, y2 - y]
}

/// Puts the box of a note at a rectangle in points, on whole pixels.
pub(crate) fn place_note(host: &HostState, note: &mut ReviewNote, [left, top, width, height]: [f64; 4]) {
    const EMU_PER_PIXEL: f64 = 9525.;
    let whole = |points: f64| (points / 0.75).round() * 0.75;
    let (left, top) = (whole(left.max(0.)), whole(top.max(0.)));
    let from = host.point_at(note.at.sheet(), left, top);
    let to = host.point_at(note.at.sheet(), left + whole(width).max(0.75), top + whole(height).max(0.75));
    let pixels = |emu: i64| (emu as f64 / EMU_PER_PIXEL).round() as u32;
    let held = note_frame(note);
    let anchor = [
        from.column, pixels(from.column_offset), from.row, pixels(from.row_offset),
        to.column, pixels(to.column_offset), to.row, pixels(to.row_offset),
    ];
    note.frame = Some(NoteFrame { auto_size: held.auto_size, locked: held.locked, ..NoteFrame::of_anchor(note.at, anchor, held.fill) });
}

/// Gives the box of a note the size of its text: a line for each line of the text, none broken. The height is Excel's for
/// Tahoma (16.0.20729): each line the letters' own height in whole pixels and one more, and three round them. The widths are
/// those of the notes on printed pages, not measured in the note's own font. An empty note keeps its size.
pub(crate) fn fit_note(host: &HostState, note: &mut ReviewNote) {
    if note.text.is_empty() {
        return;
    }
    let pixels = |points: f64| ((points * 96. / 72.).round() * 1.207).round() + 1.;
    let (mut width, mut height) = (0f64, 0f64);
    let (mut line, mut tallest) = (0f64, 0f64);
    for (text, style) in calc_doc_model::note_segments(note) {
        let size = style.size.as_deref().and_then(|size| size.parse().ok()).unwrap_or(NOTE_POINTS);
        for c in text.chars() {
            tallest = tallest.max(pixels(size));
            if c == '\n' {
                (width, height) = (width.max(line), height + tallest);
                (line, tallest) = (0., 0.);
            } else if c != '\r' {
                line += crate::print_plan::character_width(c, size) * if style.bold { 1.08 } else { 1. };
            }
        }
    }
    (width, height) = (width.max(line), height + if tallest > 0. { tallest } else { pixels(NOTE_POINTS) });
    let [left, top, ..] = note_rectangle(host, note);
    place_note(host, note, [left, top, width + 5.25, (height + 3.) * 0.75]);
}
fn check_text(text: &str) -> Result<(), String> {
    if text.encode_utf16().count() > 32767 {
        Err("Use at most 32,767 characters".into())
    } else {
        Ok(())
    }
}

/// Remove the notes and the comment threads in the selected areas through the workbook's review edit.
pub(crate) fn prepare_clear_legacy_notes(
    host: &HostState,
    range: &ReferenceLike,
) -> Result<Vec<CellEdit>, String> {
    let sheet = range.sheet();
    let original = host.model().definitions().review_notes(sheet);
    let mut notes = Vec::with_capacity(original.len());
    for note in original {
        if !range.areas().iter().any(|area| area.contains(note.at)) {
            notes.push(note.clone());
        }
    }
    if notes.len() == original.len() {
        // Nothing to remove: no edit, so protection has nothing to refuse (Range.Clear of unlocked cells on a protected
        // sheet, mvf1 protection matrix, dc-irelq).
        readable(host, sheet)?;
        return Ok(Vec::new());
    }
    validate(host, sheet, &notes)?;
    Ok(vec![CellEdit::ReviewNotes { sheet, notes }])
}

fn editable(host: &HostState, sheet: SheetId) -> Result<(), String> {
    if host.objects_are_protected(sheet) {
        return Err(
            "Review editing needs an editable worksheet with readable review metadata".into(),
        );
    }
    readable(host, sheet)
}

/// A worksheet whose review metadata (notes) this host reads and writes.
fn readable(host: &HostState, sheet: SheetId) -> Result<(), String> {
    if host.model().sheet_by_id(sheet).is_none()
        || host.loaded().sheet(sheet).is_some_and(|s| {
            s.is_macro_sheet() || !s.review().unsupported.is_empty()
        })
    {
        return Err(
            "Review editing needs an editable worksheet with readable review metadata".into(),
        );
    }
    if host
        .model()
        .definitions()
        .review_notes(sheet)
        .iter()
        .filter_map(|n| n.source.as_ref())
        .any(|source| {
            host.loaded()
                .sheets()
                .iter()
                .filter(|s| {
                    s.review()
                        .notes
                        .iter()
                        .any(|n| n.source.as_ref().is_some_and(|v| v.part() == source.part()))
                })
                .count()
                > 1
        })
    {
        return Err("Editing shared review parts is unavailable (dc-971p); nothing changed".into());
    }
    Ok(())
}
pub(crate) fn fresh_guid(host: &HostState, extra: &[&str]) -> String {
    let mut used = used_guids(host);
    used.extend(extra.iter().map(|id| id.to_ascii_uppercase()));
    next_guid(&mut used, &mut 0)
}

/// The first free identity after the `last` one, which joins `used`.
fn next_guid(used: &mut BTreeSet<String>, last: &mut u64) -> String {
    loop {
        *last += 1;
        let id = format!("{{D1ACA118-0000-4000-8000-{last:012X}}}");
        if used.insert(id.clone()) {
            return id;
        }
    }
}

/// The identities of the workbook's notes, comments and people, as it is now and as its file has them.
fn used_guids(host: &HostState) -> BTreeSet<String> {
    let mut used: BTreeSet<String> = host
        .loaded()
        .review_people()
        .keys()
        .map(|id| id.to_ascii_uppercase())
        .collect();
    for (_, notes) in host
        .model()
        .definitions()
        .all_review_notes()
        .chain(host.loaded().model().definitions().all_review_notes())
    {
        for note in notes {
            match &note.source {
                Some(ReviewSource::Thread { id, person, .. }) => {
                    used.insert(id.to_ascii_uppercase());
                    used.insert(person.to_ascii_uppercase());
                }
                Some(ReviewSource::NewNote { id, .. }) => {
                    used.insert(id.to_ascii_uppercase());
                }
                Some(ReviewSource::Note { uid: Some(id), .. }) => {
                    used.insert(id.to_ascii_uppercase());
                }
                _ => {}
            }
        }
    }
    used
}

/// Show All Notes: every note of the workbook stands open, or all are closed, also those left open one by one. A
/// sheet's protection does not count, as it changes nothing but what shows (Excel 16.0.20625, dc-971p.57).
pub fn prepare_show_notes(host: &HostState, shown: bool) -> Vec<CellEdit> {
    let sheets: Vec<SheetId> = host.model().definitions().all_review_notes().map(|(sheet, _)| sheet).collect();
    sheets.into_iter().filter_map(|sheet| {
        readable(host, sheet).ok()?;
        let mut notes = host.model().definitions().review_notes(sheet).to_vec();
        let mut changed = false;
        for note in notes.iter_mut().filter(|note| !note.compatibility && !note.source.as_ref().is_some_and(ReviewSource::threaded)) {
            changed |= note.shown != shown;
            note.shown = shown;
        }
        changed.then_some(CellEdit::ReviewNotes { sheet, notes })
    }).collect()
}

/// The edits that make every note of the worksheet a comment, in its place. A comment has no formatted text and no box
/// of its own, and the note does not say when it was written.
pub fn prepare_convert_notes(host: &HostState, sheet: SheetId) -> Result<Vec<CellEdit>, String> {
    editable(host, sheet)?;
    let mut notes = host.model().definitions().review_notes(sheet).to_vec();
    let is_note = |note: &ReviewNote| !note.compatibility && !note.source.as_ref().is_some_and(ReviewSource::threaded);
    if !notes.iter().any(is_note) {
        return Err("This worksheet has no notes.".into());
    }
    let mut people: std::collections::BTreeMap<String, String> = host
        .model()
        .definitions()
        .all_review_notes()
        .flat_map(|(_, notes)| notes)
        .filter_map(|note| match &note.source {
            Some(ReviewSource::Thread { person, .. }) => Some((note.author.clone(), person.clone())),
            _ => None,
        })
        .collect();
    let (mut used, mut last) = (used_guids(host), 0);
    let (comments, legacy) = (part_for(host, sheet, &notes, true)?, part_for(host, sheet, &notes, false)?);
    let mut copies = Vec::new();
    for note in notes.iter_mut().filter(|note| is_note(note)) {
        if note.author.trim().is_empty() {
            note.author = "Author".into();
        }
        let id = next_guid(&mut used, &mut last);
        let person = people.entry(note.author.clone()).or_insert_with(|| next_guid(&mut used, &mut last)).clone();
        copies.push(ReviewNote {
            at: note.at,
            author: format!("tc={id}"),
            text: format!("{}: {}", note.author, note.text),
            spans: Vec::new(),
            source_xml: None,
            source: Some(ReviewSource::NewNote { part: legacy.clone(), id: next_guid(&mut used, &mut last) }),
            editable: false,
            annotated: false,
            compatibility: true,
            shown: false,
            frame: None,
            serial: Default::default(),
        });
        *note = ReviewNote {
            at: note.at,
            author: std::mem::take(&mut note.author),
            text: std::mem::take(&mut note.text),
            spans: Vec::new(),
            source_xml: None,
            source: Some(ReviewSource::Thread { part: comments.clone(), id, parent: None, person, timestamp: None, resolved: false }),
            editable: true,
            annotated: false,
            compatibility: false,
            shown: false,
            frame: None,
            serial: Default::default(),
        };
    }
    notes.extend(copies);
    validate(host, sheet, &notes)?;
    Ok(vec![CellEdit::ReviewNotes { sheet, notes }])
}
pub(crate) fn part_for(
    host: &HostState,
    sheet: SheetId,
    notes: &[ReviewNote],
    threaded: bool,
) -> Result<String, String> {
    if let Some(part) = notes
        .iter()
        .filter_map(|n| n.source.as_ref())
        .find(|s| s.threaded() == threaded)
        .map(|s| s.part().to_owned())
    {
        return Ok(part);
    }
    if let Some(part) = host.loaded().review_part(sheet, threaded) {
        return Ok(part);
    }
    let stem = if threaded {
        "threadedComments/dnaReview"
    } else {
        "comments/dnaReview"
    };
    let reserved = host
        .model()
        .definitions()
        .all_review_notes()
        .flat_map(|(_, n)| n)
        .filter_map(|n| n.source.as_ref().map(|s| s.part().to_owned()))
        .collect::<Vec<_>>();
    Ok(host.loaded().available_part_name(stem, "xml", &reserved))
}

pub(crate) fn refresh_compatibility(notes: &mut [ReviewNote], at: CellKey) {
    let text = calc_doc_model::review_thread_text(notes, at);
    for note in notes.iter_mut().filter(|n| n.at == at && n.compatibility) {
        note.replace_text(text.clone());
    }
}
fn same_identity(a: &ReviewSource, b: &ReviewSource) -> bool {
    match (a, b) {
        (
            ReviewSource::Note {
                part: a, origin: x, ..
            },
            ReviewSource::Note {
                part: b, origin: y, ..
            },
        ) => a == b && x == y,
        (ReviewSource::NewNote { id: a, .. }, ReviewSource::NewNote { id: b, .. }) => {
            a.eq_ignore_ascii_case(b)
        }
        (ReviewSource::Thread { id: a, .. }, ReviewSource::Thread { id: b, .. }) => {
            a.eq_ignore_ascii_case(b)
        }
        _ => false,
    }
}
pub(crate) fn validate(
    host: &HostState,
    sheet: SheetId,
    notes: &[ReviewNote],
) -> Result<(), String> {
    editable(host, sheet)?;
    if notes.len() > 10000 {
        return Err("Review metadata exceeds 10,000 records (dc-971p)".into());
    }
    let previous: Vec<_> = host
        .model()
        .definitions()
        .all_review_notes()
        .flat_map(|(_, n)| n)
        .chain(
            host.loaded()
                .model()
                .definitions()
                .all_review_notes()
                .flat_map(|(_, n)| n),
        )
        .collect();
    let spatial = |n: &[ReviewNote]| {
        n.iter()
            .filter(|n| !n.source.as_ref().is_some_and(ReviewSource::threaded))
            .map(|n| (n.at, n.shown))
            .collect::<BTreeSet<_>>()
    };
    if spatial(notes) != spatial(host.model().definitions().review_notes(sheet))
        && host.loaded().review_drawing_shared(sheet)
    {
        return Err("Moving review markers in a shared drawing is unavailable (dc-971p)".into());
    }
    let loaded_people = host.loaded().review_people();
    for (index, note) in notes.iter().enumerate() {
        check_text(&note.text)?;
        if note.at.sheet() != sheet || !note.valid_spans() {
            return Err("Review text spans or worksheet are invalid".into());
        }
        if note
            .spans
            .iter()
            .filter_map(|s| s.style.source.as_ref())
            .any(|xml| {
                !previous
                    .iter()
                    .flat_map(|n| &n.spans)
                    .any(|span| span.style.source.as_ref() == Some(xml))
            })
        {
            return Err("Note run properties must retain a readable imported source".into());
        }
        let source = note
            .source
            .as_ref()
            .ok_or("A review record needs a source identity")?;
        let threaded = source.threaded();
        if threaded && !note.spans.is_empty() {
            return Err("Threaded comment text cannot carry legacy note runs".into());
        }
        for span in &note.spans {
            let previous_style = span
                .style
                .source
                .as_ref()
                .and_then(|xml| {
                    previous
                        .iter()
                        .flat_map(|n| &n.spans)
                        .find(|s| s.style.source.as_ref() == Some(xml))
                })
                .map(|s| &s.style);
            if span.style.size != previous_style.and_then(|s| s.size.clone())
                && span.style.size.as_ref().is_some_and(|size| !size.parse::<f64>().is_ok_and(|size| (1.0..=409.0).contains(&size)))
            {
                return Err("A note's font size is from 1 to 409 points".into());
            }
            if span.style.color != previous_style.and_then(|s| s.color.clone())
                && span.style.color.as_ref().is_some_and(|c| {
                    !matches!(c.len(), 6 | 8) || !c.bytes().all(|b| b.is_ascii_hexdigit())
                })
            {
                return Err("Note colours need a six- or eight-digit RGB value".into());
            }
        }

        if threaded && note.compatibility {
            return Err("Threaded comments cannot be compatibility notes".into());
        }
        if note.compatibility
            && (note.editable
                || !note.author.strip_prefix("tc=").is_some_and(|root| {
                    notes.iter().any(|n| {
                        n.at == note.at
                            && matches!(
                                &n.source,
                                Some(ReviewSource::Thread { id, parent: None, .. })
                                    if id.eq_ignore_ascii_case(root)
                            )
                    })
                }))
        {
            return Err("A compatibility note needs its root comment identity".into());
        }

        let approved = host.loaded().review_part(sheet, threaded);
        if host.loaded().has_part(source.part()) {
            if approved.as_deref() != Some(source.part()) {
                return Err("Review records must use this worksheet's review part".into());
            }
        } else {
            let parent = host
                .loaded()
                .workbook_part()
                .rsplit_once('/')
                .map_or("", |(p, _)| p);
            let folder = if threaded {
                "threadedComments"
            } else {
                "comments"
            };
            let prefix = format!("{parent}/{folder}/dnaReview")
                .trim_start_matches('/')
                .to_owned();
            if !source
                .part()
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix(".xml"))
                .is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
            {
                return Err("New review parts need an authored package name".into());
            }
        }
        if notes[..index]
            .iter()
            .filter_map(|n| n.source.as_ref())
            .any(|s| same_identity(s, source))
        {
            return Err("Review source identities must be unique".into());
        }
        if let Some(old) = previous
            .iter()
            .find(|n| n.source.as_ref().is_some_and(|s| same_identity(s, source)))
        {
            let unchanged_source = match (&old.source, source) {
                (
                    Some(ReviewSource::Thread {
                        id: a,
                        parent: b,
                        person: c,
                        timestamp: d,
                        ..
                    }),
                    ReviewSource::Thread {
                        id: x,
                        parent: y,
                        person: z,
                        timestamp: t,
                        ..
                    },
                ) => a == x && b == y && c == z && d == t,
                (
                    Some(ReviewSource::NewNote { id: a, .. }),
                    ReviewSource::NewNote { id: b, .. },
                ) => a == b,
                (Some(old), new) => old == new,
                _ => false,
            };
            if old.author != note.author
                || old.editable != note.editable
                || old.compatibility != note.compatibility
                || old.annotated != note.annotated
                || old.source_xml != note.source_xml
                || !unchanged_source
                || ((!note.editable && !note.compatibility || note.annotated)
                    && (note.text != old.text || note.spans != old.spans))
            {
                return Err("Review edits must retain source identities, authors and unsupported annotations (dc-971p)".into());
            }
        } else {
            if note.source_xml.is_none()
                && (note.annotated
                    || threaded && !note.editable
                    || !threaded && !note.compatibility && !note.editable)
            {
                return Err("New review text must have editable plain content".into());
            }
            let id = match source {
                ReviewSource::Thread {
                    id,
                    person,
                    timestamp,
                    ..
                } => {
                    // A comment made from a note has no time: the note did not say one.
                    if !valid_id(person)
                        || timestamp.as_ref().is_some_and(|t| {
                            t.is_empty()
                                || t.len() > 40
                                || !t
                                    .bytes()
                                    .all(|b| b.is_ascii_digit() || b"-:TZ.+".contains(&b))
                        })
                    {
                        return Err("A new comment needs valid person and time fields".into());
                    }
                    id
                }
                ReviewSource::NewNote { id, .. } => id,
                _ => return Err("New legacy notes need an authored source identity".into()),
            };
            if !valid_id(id)
                || note.author.trim().is_empty()
                || note.author.encode_utf16().count() > 255
            {
                return Err("A new review record needs a valid identity and author".into());
            }
            if let Some(xml) = &note.source_xml
                && !previous.iter().any(|n| {
                    n.source_xml.as_ref() == Some(xml)
                        && n.source.as_ref().is_some_and(|s| s.threaded() == threaded)
                        && n.editable == note.editable
                        && n.compatibility == note.compatibility
                        && n.annotated == note.annotated
                        && (!threaded || n.editable)
                })
            {
                return Err("Copied review XML must retain a readable original record".into());
            }
        }
        if let ReviewSource::Thread { person, .. } = source {
            if loaded_people
                .get(&person.to_ascii_lowercase())
                .is_some_and(|author| author != &note.author)
                || notes.iter().any(|n| {
                    matches!(
                        &n.source,
                        Some(ReviewSource::Thread { person: p, .. })
                            if p.eq_ignore_ascii_case(person)
                    ) && n.author != note.author
                })
            {
                return Err("A person identity must retain its author".into());
            }
        }
        if let ReviewSource::Thread {
            parent: Some(parent),
            person,
            ..
        } = source
        {
            let root = root_id(notes, parent)?;
            if !notes.iter().any(|n| {
                n.at == note.at
                    && matches!(
                        &n.source,
                        Some(ReviewSource::Thread { id, parent: None, .. })
                            if id.eq_ignore_ascii_case(&root)
                    )
            }) {
                return Err("A reply needs a root comment on the same cell".into());
            }
            if previous.iter().any(|n| {
                matches!(&n.source,Some(ReviewSource::Thread{person:p,..})if p==person)
                    && n.author != note.author
            }) {
                return Err("A person identity must retain its author".into());
            }
        }
    }
    for note in notes.iter().filter(|n| n.compatibility) {
        let original = host.loaded().model().definitions().review_notes(sheet);
        let originals_unchanged = notes
            .iter()
            .filter(|n| n.at == note.at && n.source.as_ref().is_some_and(ReviewSource::threaded))
            .all(|n| {
                original
                    .iter()
                    .any(|o| o.source == n.source && o.text == n.text)
            });
        let original_fallback = original.iter().any(|o| {
            o.compatibility
                && o.source == note.source
                && o.author == note.author
                && o.text == note.text
        });
        if note.text != calc_doc_model::review_thread_text(notes, note.at)
            && !(originals_unchanged && original_fallback)
        {
            return Err("Thread compatibility text must follow the authoritative comments".into());
        }
    }
    Ok(())
}

fn root_id(notes: &[ReviewNote], id: &str) -> Result<String, String> {
    let mut id = id.to_owned();
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(id.to_ascii_lowercase()) {
            return Err("The comment thread contains a parent cycle".into());
        }
        let source = notes
            .iter()
            .filter_map(|n| n.source.as_ref())
            .find(|s| matches!(s,ReviewSource::Thread{id:n,..}if n.eq_ignore_ascii_case(&id)))
            .ok_or("The parent comment is unavailable")?;
        match source {
            ReviewSource::Thread {
                id: current,
                parent: None,
                ..
            } => return Ok(current.clone()),
            ReviewSource::Thread {
                parent: Some(parent),
                ..
            } => id = parent.clone(),
            _ => unreachable!(),
        }
    }
}

pub(crate) fn validate_batch(
    host: &HostState,
    batch: &calc_doc_model::OpBatch,
) -> Result<(), String> {
    let mut sheets = host
        .model()
        .definitions()
        .all_review_notes()
        .map(|(s, n)| (s, n.to_vec()))
        .collect::<std::collections::BTreeMap<_, _>>();
    for op in &batch.operations {
        if let calc_doc_model::WorkbookOp::SetReviewNotes { sheet, notes } = op {
            validate(host, *sheet, notes)?;
            sheets.insert(*sheet, notes.clone());
        }
    }
    let mut identities = Vec::new();
    // A worksheet that Excel copied has the notes' numbers of its source; such a workbook keeps them (dc-p1ef1.16).
    let number = |note: &calc_doc_model::ReviewNote| match note.source.as_ref()? {
        ReviewSource::Note { uid, .. } => uid.as_ref().map(|id| id.to_ascii_lowercase()),
        ReviewSource::NewNote { id, .. } => Some(id.to_ascii_lowercase()),
        _ => None,
    };
    let mut held: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for id in host.model().definitions().all_review_notes().flat_map(|(_, notes)| notes).filter_map(number) {
        *held.entry(id).or_default() += 1;
    }
    let mut revision_ids: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut people = std::collections::BTreeMap::new();
    let mut parts = std::collections::BTreeMap::new();
    for notes in sheets.values() {
        let mut cells = BTreeSet::new();
        for note in notes {
            if let Some(id) = number(note) {
                let most = held.get(&id).copied().unwrap_or(0).max(1);
                let count = revision_ids.entry(id).or_default();
                *count += 1;
                if *count > most {
                    return Err("Legacy note revision IDs must be unique".into());
                }
            }
            if let Some(source) = &note.source {
                if parts
                    .insert(source.part().to_owned(), note.at.sheet())
                    .is_some_and(|s| s != note.at.sheet())
                {
                    return Err("A review part cannot be shared by authored worksheets".into());
                }
                if let ReviewSource::Thread { person, .. } = source {
                    if people
                        .insert(person.to_ascii_lowercase(), note.author.clone())
                        .is_some_and(|a| a != note.author)
                    {
                        return Err(
                            "A person identity must have one author across the workbook".into()
                        );
                    }
                }
            }
            if !note.compatibility
                && !note.source.as_ref().is_some_and(ReviewSource::threaded)
                && !cells.insert(note.at)
            {
                return Err("A cell cannot contain two legacy notes".into());
            }
            if let Some(source) = &note.source {
                if identities.iter().any(|s| same_identity(s, source)) {
                    return Err("Review identities must be unique across the workbook".into());
                }
                identities.push(source.clone());
            }
        }
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 38
        && b[0] == b'{'
        && b[37] == b'}'
        && (1..37).all(|i| {
            if [9, 14, 19, 24].contains(&i) {
                b[i] == b'-'
            } else {
                b[i].is_ascii_hexdigit()
            }
        })
}
/// The document currently replays axis edits before note reconciliation. Until that replay
/// records note-box permutations in order, do not let it act on an imported box's old row.
pub(crate) fn has_sorted_imported_notes(host: &HostState, sheet: SheetId) -> bool {
    host.model()
        .definitions()
        .review_notes(sheet)
        .iter()
        .any(|note| {
            if !matches!(note.source, Some(ReviewSource::Note { .. })) {
                return false;
            }
            let original = host
                .loaded()
                .model()
                .definitions()
                .review_notes(sheet)
                .iter()
                .find(|old| old.source == note.source);
            let Some(old) = original else {
                return true;
            };
            let expected = host
                .axis_edits
                .iter()
                .filter(|e| e.sheet() == sheet)
                .try_fold(old.at, |at, e| calc_doc_model::moved_cell(*e, at));
            expected != Some(note.at)
        })
}
