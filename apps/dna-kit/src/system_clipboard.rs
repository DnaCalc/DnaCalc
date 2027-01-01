//! Classic's cells on the system clipboard (dc-drsgm). Copy and Cut publish both
//! tab-separated text and a table. Ctrl+V and the Paste command share one input
//! path. An external table is entered as typed, in one edit that Undo takes back.

use crate::dialog::Target;
use crate::paste_special;
use crate::commands::CommandId;
use crate::{Invocation, Session};
pub use calc_skin::clipboard::decode_text;
use calc_skin::clipboard::{COPY_CELL_LIMIT, Separator, TableStyles, field, grouped};
use calc_skin::grid::{Area, Key};
use calc_skin::{Batch, Budget, Change, Interest, ModelChange, Refusal, Selection, SourceRef, SpecialCells, query};
use leptos::prelude::*;
use std::collections::VecDeque;
use std::rc::Rc;

/// Shown cells and the identity of their workbook copy or cut.
pub struct Output {
    pub id: u64,
    pub text: String,
    pub rows: Vec<Vec<String>>,
}

/// A browser read or paste event. `copy` is the number in a table that a page of DNA Calc wrote. A rejected table cannot fall through to its plain text.
pub enum Input {
    Text(String),
    Table { rows: Vec<Vec<String>>, styles: TableStyles, copy: Option<u64> },
    Rejected(String),
}

impl Input {
    fn args(self) -> serde_json::Value {
        match self {
            Self::Text(text) => serde_json::json!({ TEXT_ARG: text }),
            Self::Table { rows, styles, copy } => serde_json::json!({
                TABLE_ARG: rows, STYLES_ARG: styles, COPY_ARG: copy,
            }),
            Self::Rejected(reason) => serde_json::json!({ ERROR_ARG: reason }),
        }
    }
}

pub type Write = Rc<dyn Fn(Output, Box<dyn FnOnce(bool)>)>;
/// A refused browser read yields None, leaving only the workbook's own copy.
pub type Read = Rc<dyn Fn(Box<dyn FnOnce(Option<Input>)>)>;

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

/// Numbers the page's copies from `first` on, so that no two pages give a copy the same number: a table on the system
/// clipboard tells by its number who wrote it.
pub fn number_copies_from(session: Session, first: u64) {
    paste_special::number_copies_from(session, first);
}

fn bridge(session: Session) -> Option<Bridge> {
    session.local::<System>().bridge.get_value()
}

/// Whether a Ctrl+V that would run Paste is left to the browser: the session then does not take
/// the key, and the browser's paste event brings the clipboard contents to [`paste_event`].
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
pub fn paste_event(session: Session, input: Input) -> bool {
    if !take_deferred(session) {
        return false;
    }
    let _ = session.run(&Invocation { command: CommandId::new(paste_special::PASTE), args: input.args() });
    true
}

pub(crate) const COPY_ARG: &str = "system_copy";
pub(crate) const STYLES_ARG: &str = "system_styles";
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
    let members = session.selection().map(|selection| selection.grouped);
    read(Box::new(session.before_browser_read(move |input: Option<Input>| {
        if target != Target::selection(session)
            || members != session.selection().map(|selection| selection.grouped)
            || crate::dialog::open(session).is_some()
        {
            session.refuse(Refusal::StaleSelection);
            return;
        }
        let args = input.map_or_else(|| serde_json::json!({ UNREAD_ARG: true }), Input::args);
        let _ = session.run(&Invocation { command: CommandId::new(paste_special::PASTE), args });
    })));
    true
}

/// Set on a Paste whose system clipboard could not be read.
pub(crate) const UNREAD_ARG: &str = "system_unread";

/// Whether the clipboard's text is the text the workbook wrote there: line ends and the last line
/// end can differ by platform. Any other line end at the end is a blank row.
pub(crate) fn same_text(written: &str, read: &str) -> bool {
    let plain = |text: &str| {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        text.strip_suffix('\n').map(str::to_owned).unwrap_or(text)
    };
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

/// Text from another program entered at the top-left cell of the selection, one field to a cell as
/// if typed: a number is a number, `=A1*2` a formula, an empty field an empty cell. One edit,
/// which one Undo takes back; the pasted cells are selected afterwards, as in Excel.
pub(crate) fn enter_rows(session: Session, rows: &[Vec<String>], styles: &TableStyles) -> Result<(), String> {
    let target = Target::selection(session)?;
    let [area] = target.areas.as_slice() else {
        return Err("This action won't work on multiple selections.".into());
    };
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return Err("The clipboard holds no text to paste.".into());
    }
    let count: usize = rows.iter().map(Vec::len).sum();
    if styles.keys().next_back().is_some_and(|&offset| offset >= count) {
        return Err("A clipboard style is outside the table.".into());
    }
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
                let at = Key(slot, generation, top + row as u32, left + column as u32);
                let text = text.clone();
                Change::Model(match styles.get(&(row * width + column)) {
                    Some(style) => ModelChange::EnterStyled { at, text, style: style.clone() },
                    None => ModelChange::PasteText { at, text },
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
    session.paste_external_then(batch, *area, move || {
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
/// it. Nothing happens on a page without a [`Bridge`]. Cells the person did not copy here (`quiet`) are left out
/// without a word when they cannot go there.
pub(crate) fn publish(session: Session, id: u64, areas: Vec<Area>, quiet: bool, written: impl FnOnce(String) + 'static) {
    if bridge(session).is_none() {
        return;
    }
    gather(session, areas, move |result| match result {
        Ok(rows) => publish_rows(session, id, rows, written),
        Err(_) if quiet => {}
        Err(reason) => session.refuse(Refusal::Invalid {
            reason: format!("The cells are copied inside the workbook only: {reason}"),
        }),
    });
}

/// These rows of text go to the system clipboard as the page's copy or cut `id`.
pub(crate) fn publish_rows(session: Session, id: u64, mut rows: Vec<Vec<String>>, written: impl FnOnce(String) + 'static) {
    let Some(bridge) = bridge(session) else { return };
    let text = copy_text(&rows);
    // The line for hidden rows is of the text alone.
    rows.retain(|row| !row.is_empty());
    (bridge.write)(Output { id, text: text.clone(), rows }, Box::new(move |taken| {
        if taken {
            written(text);
        }
    }));
}

/// Whether `written` is the text we wrote beside the table with these `rows`: it can have one more line, for hidden rows.
pub(crate) fn is_text_of(written: &str, rows: &[Vec<String>]) -> bool {
    let text = copy_text(rows);
    written == text || written.strip_prefix("\r\n") == Some(&text)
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

type Gathered = Result<Vec<Vec<String>>, String>;

/// The parts of `bands` that are not in one of the `hidden` ones, both in order.
fn shown_bands(bands: Vec<(u32, u32)>, hidden: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut shown = Vec::new();
    for (mut first, last) in bands {
        // A filtered list has as many hidden bands as rows, and a selection of what it shows has thousands of areas.
        let next = hidden.partition_point(|&(_, to)| to < first);
        for &(from, to) in hidden[next..].iter().take_while(|&&(from, _)| from <= last) {
            if from > first {
                shown.push((first, from - 1));
            }
            first = to + 1;
        }
        if first <= last {
            shown.push((first, last));
        }
    }
    shown
}

/// Whether hidden rows come before the first of `bands` that shows.
fn begins_hidden(bands: Vec<(u32, u32)>, hidden: &[(u32, u32)]) -> bool {
    let first = bands.first().map(|band| band.0);
    shown_bands(bands, hidden).first().is_some_and(|band| Some(band.0) != first)
}

/// The hidden rows and the hidden columns of a sheet.
fn hidden_bands(geometry: &calc_skin::WorksheetGeometry) -> [Vec<(u32, u32)>; 2] {
    let mut rows: Vec<_> = geometry.rows.iter().filter(|row| row.2 != geometry.rows_hidden).map(|row| (row.0, row.0)).collect();
    rows.sort_unstable();
    if geometry.rows_hidden {
        // `rows` names the ones that show.
        rows = shown_bands(vec![(1, ROWS)], &rows);
    }
    let mut columns: Vec<_> = geometry.columns.iter().filter(|column| column.3).map(|column| (column.0, column.1)).collect();
    columns.sort_unstable();
    [rows, columns]
}

/// Gather the displayed cells of a single area or an accepted multi-area copy.
fn gather(session: Session, areas: Vec<Area>, done: impl FnOnce(Gathered) + 'static) {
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
    done: Box<dyn FnOnce(Gathered)>,
}

fn read_cells(
    session: Session,
    areas: &[Area],
    last: Option<Option<Key>>,
    done: impl FnOnce(Gathered) + 'static,
) {
    let Key(slot, generation, ..) = areas[0].0;
    // CopyAreas has already checked that every selected row intersects
    // every selected column. Project the same axes as the sizing dialogs.
    let key = |row, column| Key(slot, generation, row, column);
    let placed: Vec<_> = areas.iter()
        .filter_map(|area| bounds(area, last.flatten()))
        .map(|(top, left, bottom, right)| Area(key(top, left), key(bottom, right)))
        .collect();
    if placed.is_empty() {
        return done(Ok(Vec::new()));
    }
    // Excel gives another program only the cells that are not hidden.
    session.ask_once(query::Geometry { sheet: calc_skin::grid::Sheet(slot, generation) }, move |answer| {
        match answer {
            Ok(answer) => {
                // Excel's text has one empty line for hidden rows before the first that shows, and none for rows that a
                // filter hides (Excel 16.0.20729, 1 January 2027).
                let filtered = !answer.body.filtered_headers.is_empty();
                let hidden = hidden_bands(&answer.body);
                let bands = crate::dialogs::axis_size::area_bands(&placed, true);
                let line = !filtered && begins_hidden(bands, &hidden[0]);
                read_shown(session, &placed, hidden, move |rows| {
                    done(rows.map(|mut rows| {
                        if line {
                            rows.insert(0, Vec::new());
                        }
                        rows
                    }));
                });
            }
            Err(refusal) => done(Err(crate::refusal_text(refusal))),
        }
    });
}

/// Reads the cells of `placed` that are in none of the hidden rows and columns.
fn read_shown(
    session: Session,
    placed: &[Area],
    [hidden_rows, hidden_columns]: [Vec<(u32, u32)>; 2],
    done: impl FnOnce(Gathered) + 'static,
) {
    let Key(slot, generation, ..) = placed[0].0;
    let key = |row, column| Key(slot, generation, row, column);
    let row_bands = shown_bands(crate::dialogs::axis_size::area_bands(placed, true), &hidden_rows);
    let column_bands = shown_bands(crate::dialogs::axis_size::area_bands(placed, false), &hidden_columns);
    if row_bands.is_empty() || column_bands.is_empty() {
        // Cells that are all hidden give the text of one empty cell (Excel 16.0.20729, 1 January 2027).
        return done(Ok(vec![vec![String::new()]]));
    }
    let count = |bands: &[(u32, u32)]| bands.iter().map(|(a, b)| (b - a + 1) as usize).sum::<usize>();
    let (rows, columns) = (count(&row_bands), count(&column_bands));
    if rows.saturating_mul(columns) > COPY_CELL_LIMIT {
        return done(Err(format!("more than {} cells.", grouped(COPY_CELL_LIMIT))));
    }
    let mut bands = VecDeque::new();
    let mut row_at = 0;
    for (first, last) in row_bands {
        let mut column_at = 0;
        for &(left, right) in &column_bands {
            let width = right - left + 1;
            let band_rows = (BAND_CELLS / u64::from(width)).max(1) as u32;
            let mut top = first;
            while top <= last {
                let bottom = (top + band_rows - 1).min(last);
                let band = Area(key(top, left), key(bottom, right));
                bands.push_back((band, row_at + top - first, column_at));
                top = bottom + 1;
            }
            column_at += width;
        }
        row_at += last - first + 1;
    }
    step(session, Job { bands, columns, cells: vec![String::new(); rows * columns], done: Box::new(done) });
}

fn step(session: Session, mut job: Job) {
    let Some((band, row_at, column_at)) = job.bands.pop_front() else {
        let mut cells = job.cells.into_iter();
        let rows = (0..cells.len() / job.columns).map(|_| cells.by_ref().take(job.columns).collect()).collect();
        return (job.done)(Ok(rows));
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
        assert!(same_text("7\r\n\r\n", "7\n\n"));
        assert!(!same_text("7\r\n\r\n", "7"));
        assert!(!same_text("7\r\n\r\n", "7\r\n"));
        assert!(!same_text("7\r\n", "7\r\n\r\n"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hidden_bands_are_cut_out_of_the_copied_ones() {
        let shown = |hidden: &[(u32, u32)]| shown_bands(vec![(2, 6), (9, 9)], hidden);
        assert_eq!(shown(&[]), [(2, 6), (9, 9)]);
        assert_eq!(shown(&[(1, 2), (4, 4), (6, 9)]), [(3, 3), (5, 5)]);
        assert_eq!(shown(&[(3, 3), (4, 4)]), [(2, 2), (5, 6), (9, 9)]);
        assert_eq!(shown(&[(1, 20)]), []);
        // Every second row of a long filtered list, with as many areas selected as Alt+; gives.
        let hidden: Vec<_> = (1..=500_000).map(|row| (row * 2, row * 2)).collect();
        let areas: Vec<_> = (0..8192).map(|row| (row * 2 + 1, row * 2 + 1)).collect();
        assert_eq!(shown_bands(areas.clone(), &hidden), areas);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hidden_rows_before_the_first_one_that_shows_are_one_line() {
        assert!(begins_hidden(vec![(1, 3)], &[(1, 2)]));
        assert!(!begins_hidden(vec![(1, 3)], &[(2, 2)]));
        assert!(!begins_hidden(vec![(1, 3)], &[(1, 3)]));
        let row = vec!["23".to_owned(), "z".to_owned()];
        assert_eq!(copy_text(&[Vec::new(), row.clone()]), "\r\n23\tz\r\n");
        assert!(is_text_of("\r\n23\tz\r\n", &[row.clone()]) && is_text_of("23\tz\r\n", &[row]));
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
