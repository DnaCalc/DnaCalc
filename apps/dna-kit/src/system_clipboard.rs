//! Classic's cells on the system clipboard (dc-drsgm): Copy and Cut also put the cells' shown text
//! there, tab-separated as Excel writes it, and Ctrl+V pastes text copied in another program.
//!
//! The shell attaches a [`Bridge`] to the browser or WebView2 clipboard. Ctrl+V hands the
//! worksheet either an external HTML table through [`paste_table_event`] or plain text through
//! [`paste_event`]. Text from the workbook's own copy preserves formulas and formats. External
//! fields are entered as typed, one field per cell, in one edit that Undo takes back.

use crate::dialog::Target;
use crate::paste_special;
use crate::commands::CommandId;
use crate::{Invocation, Session};
use calc_skin::clipboard::{COPY_CELL_LIMIT, Separator, field, grouped};
use calc_skin::grid::{Area, Key};
use calc_skin::{Batch, Budget, Change, Interest, ModelChange, Refusal, Selection, SourceRef, SpecialCells, query};
use leptos::prelude::*;
use std::collections::VecDeque;
use std::rc::Rc;

/// Puts text on the system clipboard and says whether the clipboard took it.
pub type Write = Rc<dyn Fn(String, Box<dyn FnOnce(bool)>)>;
/// Reads the system clipboard's text: `None` when the browser or the user refused.
pub type Read = Rc<dyn Fn(Box<dyn FnOnce(Option<String>)>)>;

/// The browser table decoder. Only the absence of a table permits a plain text fallback.
pub type ReadTable = fn(&str) -> Result<Option<Vec<Vec<String>>>, String>;

/// The page's way to the system clipboard.
#[derive(Clone)]
pub struct Bridge {
    pub write: Write,
    /// For Paste from a button or a menu, which has no paste event to carry the text.
    pub read: Option<Read>,
}

#[derive(Clone, Copy)]
struct System {
    bridge: StoredValue<Option<Bridge>, LocalStorage>,
    /// A Ctrl+V left to the browser whose paste event has not arrived yet.
    deferred: StoredValue<bool>,
}

impl Default for System {
    fn default() -> Self {
        Self { bridge: StoredValue::new_local(None), deferred: StoredValue::new(false) }
    }
}

/// Joins the page to the system clipboard. Until a page calls this, copy and paste stay inside the
/// workbook, and Ctrl+V runs Paste directly.
pub fn attach(session: Session, bridge: Bridge) {
    session.local::<System>().bridge.set_value(Some(bridge));
}

fn bridge(session: Session) -> Option<Bridge> {
    session.local::<System>().bridge.get_value()
}

/// Whether a Ctrl+V that would run Paste is left to the browser: the session then does not take
/// the key, and the browser's paste event brings the clipboard's text to [`paste_event`].
pub(crate) fn defer_paste(session: Session, command: &CommandId) -> bool {
    if command.as_str() != paste_special::PASTE || bridge(session).is_none() || crate::dialog::open(session).is_some() {
        return false;
    }
    session.local::<System>().deferred.set_value(true);
    true
}

/// Whether a Ctrl+V is waiting for the browser's paste event.
pub fn paste_deferred(session: Session) -> bool {
    session.local::<System>().deferred.get_value()
}

fn take_deferred(session: Session) -> bool {
    let deferred = session.local::<System>().deferred;
    let was = deferred.get_value();
    deferred.set_value(false);
    was
}

/// The browser's paste event with the clipboard's text. False when no Ctrl+V of the worksheet is
/// waiting for it: the paste belongs to a text field, which keeps it.
pub fn paste_event(session: Session, text: String) -> bool {
    if !take_deferred(session) {
        return false;
    }
    let _ = session.run(&Invocation {
        command: CommandId::new(paste_special::PASTE),
        args: serde_json::json!({ TEXT_ARG: text }),
    });
    true
}

/// Capture HTML on the browser event, before a pending entry can delay the
/// command. A rejected table follows the same queue and never pastes its TSV.
pub fn paste_table_event(session: Session, table: Result<Vec<Vec<String>>, String>) -> bool {
    if !take_deferred(session) {
        return false;
    }
    let args = match table {
        Ok(rows) => serde_json::json!({ TABLE_ARG: rows }),
        Err(reason) => serde_json::json!({ ERROR_ARG: reason }),
    };
    let _ = session.run(&Invocation { command: CommandId::new(paste_special::PASTE), args });
    true
}

pub(crate) const TABLE_ARG: &str = "system_table";
pub(crate) const ERROR_ARG: &str = "system_table_error";

/// The paste event for a deferred Ctrl+V never came (a browser that does not raise one): Paste
/// runs as it would without the system clipboard. False when nothing was waiting.
pub fn paste_event_missed(session: Session) -> bool {
    if !take_deferred(session) {
        return false;
    }
    let _ = session.run(&Invocation::of(CommandId::new(paste_special::PASTE)));
    true
}

/// The argument of Paste that holds the system clipboard's text.
pub(crate) const TEXT_ARG: &str = "system_text";

/// Paste from a button or menu: reads the system clipboard when the page can, then pastes as
/// Ctrl+V does. False when the page has no reader, and Paste goes on inside the workbook.
pub(crate) fn read_then_paste(session: Session) -> bool {
    let Some(read) = bridge(session).and_then(|bridge| bridge.read) else { return false };
    let target = Target::selection(session);
    read(Box::new(session.before_next_input(move |text| {
        if target != Target::selection(session) || crate::dialog::open(session).is_some() {
            session.refuse(Refusal::StaleSelection);
            return;
        }
        let invocation = match text {
            Some(text) => Invocation {
                command: CommandId::new(paste_special::PASTE),
                args: serde_json::json!({ TEXT_ARG: text }),
            },
            // Refused: the workbook's own copy is all Paste can reach.
            None => Invocation {
                command: CommandId::new(paste_special::PASTE),
                args: serde_json::json!({ UNREAD_ARG: true }),
            },
        };
        let _ = session.run(&invocation);
    })));
    true
}

/// Set on a Paste whose system clipboard could not be read.
pub(crate) const UNREAD_ARG: &str = "system_unread";

/// Whether the clipboard's text is the text the workbook wrote there: line ends and the last line
/// end can differ by platform.
pub(crate) fn same_text(written: &str, read: &str) -> bool {
    let plain = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n").trim_end_matches('\n').to_owned();
    plain(written) == plain(read)
}

/// Copied cells' shown text: tab-separated fields, a field quoted when it holds a tab, a line
/// break or a quote (the quote doubled), and every row ending in CR LF, as Excel copies cells.
pub fn copy_text(rows: &[Vec<String>]) -> String {
    let mut text = String::new();
    for row in rows {
        let fields: Vec<String> = row.iter().map(|value| field(value, Separator::Tab)).collect();
        text.push_str(&fields.join("\t"));
        text.push_str("\r\n");
    }
    text
}

/// Text from another program as rows of fields: rows end at CR LF, LF or CR, fields at a tab, and
/// a field that starts with a quote runs to its closing quote (a doubled quote inside is one
/// quote), so a quoted field can hold tabs and line breaks. The line end after the last row adds
/// no row. A quote that never closes is text, as the rest of its field is.
pub fn decode_text(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let chars: Vec<char> = text.chars().collect();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut at = 0;
    let mut row_open = false;
    while at < chars.len() {
        let ch = chars[at];
        if ch == '"' && field.is_empty() {
            if let Some((quoted, next)) = quoted_field(&chars, at) {
                field.push_str(&quoted);
                at = next;
                row_open = true;
                continue;
            }
        }
        match ch {
            '\t' => {
                row.push(std::mem::take(&mut field));
                row_open = true;
            }
            '\r' | '\n' => {
                if ch == '\r' && chars.get(at + 1) == Some(&'\n') {
                    at += 1;
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                row_open = false;
            }
            _ => {
                field.push(ch);
                row_open = true;
            }
        }
        at += 1;
    }
    if row_open {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// The quoted field starting at `start`, and where reading goes on: `None` when the quote never
/// closes before the end of the text.
fn quoted_field(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut at = start + 1;
    while at < chars.len() {
        if chars[at] == '"' {
            if chars.get(at + 1) == Some(&'"') {
                text.push('"');
                at += 2;
                continue;
            }
            return Some((text, at + 1));
        }
        text.push(chars[at]);
        at += 1;
    }
    None
}

/// Text from another program entered at the top-left cell of the selection, one field to a cell as
/// if typed: a number is a number, `=A1*2` a formula, an empty field an empty cell. One edit,
/// which one Undo takes back; the pasted cells are selected afterwards, as in Excel.
pub(crate) fn enter_rows(session: Session, rows: &[Vec<String>]) -> Result<(), String> {
    let target = Target::selection(session)?;
    let [area] = target.areas.as_slice() else {
        return Err("This action won't work on multiple selections.".into());
    };
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return Err("The clipboard holds no text to paste.".into());
    }
    let count: usize = rows.iter().map(Vec::len).sum();
    if count > COPY_CELL_LIMIT {
        return Err(format!(
            "The clipboard holds {} cells; paste at most {} at a time.",
            grouped(count),
            grouped(COPY_CELL_LIMIT)
        ));
    }
    let Key(slot, generation, ..) = area.0;
    let (top, left) = (area.0.2.min(area.1.2), area.0.3.min(area.1.3));
    let last = Key(slot, generation, top + rows.len() as u32 - 1, left + width as u32 - 1);
    if last.cell().is_none() {
        return Err("The pasted text would extend outside the worksheet.".into());
    }
    if !matches!(session.seam(), crate::Seam::Idle) {
        return Err("Finish the change in progress first.".into());
    }
    let changes = rows
        .iter()
        .enumerate()
        .flat_map(|(row, fields)| {
            fields.iter().enumerate().map(move |(column, text)| {
                Change::Model(ModelChange::Enter {
                    at: Key(slot, generation, top + row as u32, left + column as u32),
                    text: text.clone(),
                })
            })
        })
        .collect();
    let batch = Batch {
        id: String::new(),
        workbook: Some(target.workbook),
        base: Some(target.revision),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Paste".into()),
        changes,
    };
    let pasted = Area(Key(slot, generation, top, left), last);
    session.submit_then(batch, move || {
        if pasted.0 != pasted.1 {
            session.select(Selection {
                seq: 0,
                target: SourceRef::Cells { sheet: target.sheet, areas: vec![pasted] },
                active: Some(pasted.0),
                grouped: Vec::new(),
                item: None,
            });
        }
    });
    Ok(())
}

/// Copied cells' text reaches the system clipboard: `written` gets the text once the clipboard took
/// it. Nothing happens on a page without a [`Bridge`].
pub(crate) fn publish(session: Session, areas: Vec<Area>, written: impl FnOnce(String) + 'static) {
    let Some(bridge) = bridge(session) else { return };
    gather(session, areas, move |text| match text {
        Ok(text) => (bridge.write)(text.clone(), Box::new(move |taken| {
            if taken {
                written(text);
            }
        })),
        Err(reason) => session.refuse(Refusal::Invalid {
            reason: format!("The cells are copied inside the workbook only: {reason}"),
        }),
    });
}

const ROWS: u32 = 1_048_576;
const COLUMNS: u32 = 16_384;
/// The cells one answer carries while the copied text is read.
const BAND_CELLS: u64 = 16_384;
const BAND_BUDGET: Budget = Budget {
    cells: BAND_CELLS,
    nodes: 4096,
    edges: 4096,
    bytes: 16 * 1024 * 1024,
    millis: 2000,
};

fn whole_rows_or_columns(area: &Area) -> bool {
    let (top, bottom) = (area.0.2.min(area.1.2), area.0.2.max(area.1.2));
    let (left, right) = (area.0.3.min(area.1.3), area.0.3.max(area.1.3));
    (top == 1 && bottom == ROWS) || (left == 1 && right == COLUMNS)
}

/// An area as (top, left, bottom, right), cut to the last used cell where it takes whole rows or
/// whole columns: Excel's text of a copied column holds its used rows, not a million empty lines.
fn bounds(area: &Area, last: Option<Key>) -> Option<(u32, u32, u32, u32)> {
    let (top, bottom) = (area.0.2.min(area.1.2), area.0.2.max(area.1.2));
    let (left, right) = (area.0.3.min(area.1.3), area.0.3.max(area.1.3));
    if !whole_rows_or_columns(area) {
        return Some((top, left, bottom, right));
    }
    let last = last?;
    let bottom = if top == 1 && bottom == ROWS { bottom.min(last.2) } else { bottom };
    let right = if left == 1 && right == COLUMNS { right.min(last.3) } else { right };
    (bottom >= top && right >= left).then_some((top, left, bottom, right))
}

/// The copied areas' shown text. Several areas copy as one grid when they share their rows (side
/// by side, left to right) or their columns (one under another, top to bottom), as Excel allows.
fn gather(session: Session, areas: Vec<Area>, done: impl FnOnce(Result<String, String>) + 'static) {
    let Some(first) = areas.first().copied() else {
        return done(Err("Select worksheet cells first.".into()));
    };
    if !areas.iter().any(whole_rows_or_columns) {
        return read_cells(session, &areas, None, done);
    }
    session.ask_once(
        query::SpecialCellsOf { areas: areas.clone(), active: first.0, kind: SpecialCells::LastCell },
        move |answer| {
            let last = answer.ok().and_then(|answer| answer.body.areas.first().map(|area| area.1));
            read_cells(session, &areas, Some(last), done);
        },
    );
}

struct Job {
    bands: VecDeque<(Area, u32, u32)>,
    columns: usize,
    cells: Vec<String>,
    done: Box<dyn FnOnce(Result<String, String>)>,
}

fn read_cells(
    session: Session,
    areas: &[Area],
    last: Option<Option<Key>>,
    done: impl FnOnce(Result<String, String>) + 'static,
) {
    let Key(slot, generation, ..) = areas[0].0;
    let mut placed: Vec<(u32, u32, u32, u32)> =
        areas.iter().filter_map(|area| bounds(area, last.flatten())).collect();
    if placed.is_empty() {
        return done(Ok(String::new()));
    }
    let side_by_side = placed.iter().all(|b| (b.0, b.2) == (placed[0].0, placed[0].2));
    let stacked = placed.iter().all(|b| (b.1, b.3) == (placed[0].1, placed[0].3));
    if side_by_side {
        placed.sort_by_key(|b| b.1);
    } else if stacked {
        placed.sort_by_key(|b| b.0);
    } else {
        return done(Err("the selected areas do not share their rows or their columns.".into()));
    }
    let height = |b: &(u32, u32, u32, u32)| (b.2 - b.0 + 1) as usize;
    let width = |b: &(u32, u32, u32, u32)| (b.3 - b.1 + 1) as usize;
    let (rows, columns) = if side_by_side {
        (height(&placed[0]), placed.iter().map(width).sum::<usize>())
    } else {
        (placed.iter().map(height).sum::<usize>(), width(&placed[0]))
    };
    if rows.saturating_mul(columns) > COPY_CELL_LIMIT {
        return done(Err(format!("more than {} cells.", grouped(COPY_CELL_LIMIT))));
    }
    let mut bands = VecDeque::new();
    let (mut row_at, mut column_at) = (0u32, 0u32);
    for b in &placed {
        let band_rows = (BAND_CELLS / width(b) as u64).max(1) as u32;
        let mut top = b.0;
        while top <= b.2 {
            let bottom = (top + band_rows - 1).min(b.2);
            let band = Area(Key(slot, generation, top, b.1), Key(slot, generation, bottom, b.3));
            bands.push_back((band, row_at + top - b.0, column_at));
            top = bottom + 1;
        }
        if side_by_side {
            column_at += width(b) as u32;
        } else {
            row_at += height(b) as u32;
        }
    }
    step(session, Job { bands, columns, cells: vec![String::new(); rows * columns], done: Box::new(done) });
}

fn step(session: Session, mut job: Job) {
    let Some((band, row_at, column_at)) = job.bands.pop_front() else {
        let rows: Vec<Vec<String>> = job.cells.chunks(job.columns).map(<[String]>::to_vec).collect();
        return (job.done)(Ok(copy_text(&rows)));
    };
    session.ask_once_with_budget(query::Cells { interest: Interest::Area(band) }, BAND_BUDGET, move |answer| {
        match answer {
            Ok(answer) => {
                for cell in answer.body.cells {
                    let (row, column) = (cell.at.2, cell.at.3);
                    if (band.0.2..=band.1.2).contains(&row) && (band.0.3..=band.1.3).contains(&column) {
                        let index = (row_at + row - band.0.2) as usize * job.columns
                            + (column_at + column - band.0.3) as usize;
                        job.cells[index] = cell.text;
                    }
                }
                step(session, job);
            }
            Err(refusal) => (job.done)(Err(crate::refusal_text(refusal))),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Vec<&str>> {
        Vec::from_iter(text.split('|').map(|row| row.split(',').collect()))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn copied_text_is_tab_separated_with_every_row_ending_in_cr_lf() {
        let copied = copy_text(&[
            vec!["1".into(), "two words".into(), String::new()],
            vec!["a\tb".into(), "line\nbreak".into(), "say \"hi\"".into()],
        ]);
        assert_eq!(copied, "1\ttwo words\t\r\n\"a\tb\"\t\"line\nbreak\"\t\"say \"\"hi\"\"\"\r\n");
        assert_eq!(decode_text(&copied), vec![
            vec!["1", "two words", ""],
            vec!["a\tb", "line\nbreak", "say \"hi\""],
        ]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn text_from_another_program_splits_at_tabs_and_line_ends() {
        let expect = |text: &str, want: &str| {
            let got: Vec<Vec<String>> = decode_text(text);
            let want: Vec<Vec<String>> = rows(want).into_iter()
                .map(|row| row.into_iter().map(str::to_owned).collect()).collect();
            assert_eq!(got, want, "{text:?}");
        };
        expect("12345", "12345");
        expect("a\tb\nc\td\n", "a,b|c,d");
        expect("a\tb\r\nc\td", "a,b|c,d");
        expect("a\rb\r", "a|b");
        expect("\u{feff}=A1*2\t\t3", "=A1*2,,3");
        expect("1\n\n2\n", "1||2");
        expect("5\" pipe\t\"open", "5\" pipe,\"open");
        assert!(decode_text("").is_empty());
        assert_eq!(decode_text("\n"), vec![vec![String::new()]]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_workbook_knows_its_own_text_across_line_end_conventions() {
        assert!(same_text("1\t2\r\n3\t4\r\n", "1\t2\n3\t4"));
        assert!(same_text("x\r\n", "x"));
        assert!(!same_text("1\t2\r\n", "1\t3\r\n"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn whole_columns_copy_their_used_rows() {
        let at = |row, column| Key(0, 0, row, column);
        let column_b = Area(at(1, 2), at(ROWS, 2));
        assert_eq!(bounds(&column_b, Some(at(7, 4))), Some((1, 2, 7, 2)));
        assert_eq!(bounds(&column_b, None), None);
        let small = Area(at(3, 3), at(2, 1));
        assert_eq!(bounds(&small, None), Some((2, 1, 3, 3)));
        let row_2 = Area(at(2, 1), at(2, COLUMNS));
        assert_eq!(bounds(&row_2, Some(at(9, 5))), Some((2, 1, 2, 5)));
        assert_eq!(bounds(&row_2, Some(at(1, 1))), Some((2, 1, 2, 1)));
    }
}
