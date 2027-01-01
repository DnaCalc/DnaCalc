//! The screen: the formula bar, the headings and the cells, the sheet tabs, the status bar, and what is open over them.

use crate::ask::Ask;
use crate::cells::{Side, cut, shown, style};
use crate::entry::byte_of;
use crate::sheet::{ABOVE, BELOW, Column, Layout};
use crate::window::Window;
use calc_skin::address::{address, column_letters};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Provenance, WorkbookCell, WorkbookSummary};
use dna_skin_runtime::client::{Client, Seam};
use dna_skin_runtime::movement::merge_at;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Clear, Widget};
use std::collections::BTreeMap;
use unicode_width::UnicodeWidthStr;

/// The characters of the Name Box, with its line.
const NAME_BOX: u16 = 12;
const QUIET: Style = Style::new().add_modifier(Modifier::DIM);
const MARKED: Style = Style::new().add_modifier(Modifier::REVERSED);

/// The least screen that shows a worksheet.
const LEAST: (u16, u16) = (20, 6);

/// Draws the window onto a screen of the size it was told ([`Window::resize`]).
pub fn draw(window: &Window, frame: &mut Frame) {
    let area = frame.area();
    let out = frame.buffer_mut();
    if area.width < LEAST.0 || area.height < LEAST.1 {
        put(out, 0, 0, area.width, "Make this window larger.", Style::new());
        return;
    }
    if window.in_app() {
        let caret = app(window, out, area);
        status_bar(window, out, area.width, area.height - 1);
        return over(window, frame, caret);
    }
    let layout = window.layout();
    let mut caret = formula_bar(window, out, area.width);
    if let Some(layout) = &layout {
        let areas = window.areas();
        headings(out, layout, &areas);
        // Under the cells, because a long text may run on over a line.
        frozen_lines(out, layout, area);
        cells(window, out, layout, &areas);
        caret = entry_in_cell(window, out, layout, area.width).or(caret);
    } else {
        put(out, 0, ABOVE, area.width, "Reading the workbook…", QUIET);
    }
    if let Some(book) = window.summary() {
        let on = window.active_sheet();
        for (tab, x, text) in tabs(&book, on, area.width) {
            put(out, x, area.height - BELOW, area.width - x, &text, if Some(tab) == on { MARKED.add_modifier(Modifier::BOLD) } else { QUIET });
        }
    }
    status_bar(window, out, area.width, area.height - 1);
    over(window, frame, caret);
}

/// What is open over the sheet or the App, and the caret.
fn over(window: &Window, frame: &mut Frame, mut caret: Option<(u16, u16)>) {
    let area = frame.area();
    let out = frame.buffer_mut();
    if let Some(ask) = window.view(|view| view.ask.clone()) {
        caret = question(window, out, area, &ask);
    } else if let Some(preview) = window.peek(|client| match client.seam() {
        Seam::Review(preview) => Some(preview.clone()),
        _ => None,
    }) {
        let mut lines = preview.warnings;
        lines.extend(preview.refusal.map(dna_skin_runtime::client::refusal_text));
        if lines.is_empty() {
            lines = preview.writes.iter().take(8).map(|write| {
                format!("{}  {}", address(write.at.2, write.at.3), write.after.as_deref().unwrap_or("(empty)"))
            }).collect();
        }
        // A message of a validation rule can take several lines.
        let lines: Vec<String> = lines.iter().flat_map(|line| crate::app::wrapped(line, (area.width - 4).min(64) - 4)).collect();
        let inside = boxed(out, area, "Enter applies this change, Esc leaves it", lines.len() as u16);
        for (line, y) in lines.iter().zip(inside.top()..inside.bottom()) {
            put(out, inside.x, y, inside.width, line, Style::new());
        }
        caret = None;
    }
    if let Some((x, y)) = caret {
        frame.set_cursor_position(Position::new(x.min(area.width - 1), y));
    }
}

/// The lines of the App's frame: its title, the line of keys and the status bar.
pub(crate) const APP_FRAME: u16 = 3;

/// The workbook's App in place of the sheet.
fn app(window: &Window, out: &mut Buffer, area: Rect) -> Option<(u16, u16)> {
    let height = area.height - APP_FRAME;
    let (title, laid) = match window.laid_app(area.width) {
        Ok(laid) => laid,
        Err(reason) => {
            put(out, 0, 1, area.width, &reason, QUIET);
            return None;
        }
    };
    put(out, 0, 0, area.width, &title, Style::new().add_modifier(Modifier::BOLD));
    let from = window.app_from(&laid, height);
    let line = |y: u16| y.checked_sub(from).filter(|y| *y < height).map(|y| y + 1);
    for piece in &laid.pieces {
        if let Some(y) = line(piece.y) {
            put(out, piece.x, y, piece.width, &piece.text, piece.style);
        }
    }
    let mut keys = String::from("Tab next  Enter edits  / commands");
    if window.view(|view| view.app.as_ref().is_some_and(|app| !app.alone)) {
        keys.push_str("  Esc the sheet");
    }
    if laid.height > from + height {
        keys.push_str("  PgDn more");
    }
    put(out, 0, area.height - 2, area.width, &keys, QUIET);
    laid.caret.and_then(|(x, y)| Some((x, line(y)?)))
}

impl Window {
    /// What the screen shows, line by line, without its colors: for a script or a test.
    pub fn screen(&self) -> String {
        let (width, height) = self.view(|view| view.size);
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).expect("a buffer has room");
        let shown = terminal.draw(|frame| draw(self, frame)).expect("a buffer takes all");
        let line = |y| {
            let line: String = (0..width).map(|x| shown.buffer[(x, y)].symbol()).collect();
            line.trim_end().to_owned()
        };
        (0..height).map(line).collect::<Vec<_>>().join("\n")
    }
}

/// Writes `text` from `x` on in at most `width` characters, and gives the place after it.
fn put(out: &mut Buffer, x: u16, y: u16, width: u16, text: &str, style: Style) -> u16 {
    if x >= out.area.right() || y >= out.area.bottom() {
        return x;
    }
    out.set_stringn(x, y, text, width.into(), style).0
}

fn fill(out: &mut Buffer, x: u16, y: u16, width: u16, style: Style) {
    out.set_style(Rect::new(x, y, width, 1).intersection(out.area), style);
}

/// The Name Box, and the active cell's entry or the open draft. The caret's place when a draft is open.
fn formula_bar(window: &Window, out: &mut Buffer, width: u16) -> Option<(u16, u16)> {
    let name = match (window.areas().as_slice(), window.active()) {
        ([Area(first, last)], Some(_)) if first != last && window.view(|view| view.mouse.dragging()) => {
            format!("{}R x {}C", last.2 - first.2 + 1, last.3 - first.3 + 1)
        }
        (_, Some(at)) => address(at.2, at.3),
        _ => String::new(),
    };
    put(out, 0, 0, NAME_BOX - 2, &name, Style::new().add_modifier(Modifier::BOLD));
    put(out, NAME_BOX - 2, 0, 1, "│", QUIET);
    let line = |text: &str| text.replace('\n', "↵");
    let room = usize::from(width - NAME_BOX);
    let Some(draft) = window.draft() else {
        put(out, NAME_BOX, 0, room as u16, &line(&window.entry().unwrap_or_default()), Style::new());
        return None;
    };
    let at = byte_of(&draft, window.view(|view| view.caret));
    let (before, after) = (line(&draft[..at]), line(&draft[at..]));
    // A long draft shows the part around its caret.
    let mut skipped = before.width().saturating_sub(room.saturating_sub(1));
    let before: String = before.chars().skip_while(|c| {
        let skip = skipped > 0;
        skipped = skipped.saturating_sub(c.to_string().width());
        skip
    }).collect();
    let x = put(out, NAME_BOX, 0, room as u16, &before, Style::new());
    put(out, x, 0, width - x, &after, Style::new());
    Some((x, 0))
}

fn headings(out: &mut Buffer, layout: &Layout, areas: &[Area]) {
    fill(out, 0, 1, out.area.width, QUIET);
    let crosses = |rows: bool, index: u32| areas.iter().any(|area| {
        if rows { (area.0.2..=area.1.2).contains(&index) } else { (area.0.3..=area.1.3).contains(&index) }
    });
    let look = |on: bool| if on { Style::new().remove_modifier(Modifier::DIM).add_modifier(Modifier::BOLD | Modifier::UNDERLINED) } else { QUIET };
    for column in &layout.columns {
        let name = column_letters(column.index);
        let style = look(crosses(false, column.index));
        fill(out, column.x, 1, column.width, style);
        let before = usize::from(column.width).saturating_sub(name.len()) / 2;
        put(out, column.x + before as u16, 1, column.width - before as u16, &name, style);
    }
    for row in &layout.rows {
        let digits = usize::from(layout.heading) - 1;
        put(out, 0, row.y, layout.heading, &format!("{:>digits$}", row.index), look(crosses(true, row.index)));
    }
}

fn frozen_lines(out: &mut Buffer, layout: &Layout, area: Rect) {
    if let Some(y) = layout.frozen_y {
        put(out, 0, y, area.width, &"─".repeat(area.width.into()), QUIET);
    }
    if let Some(x) = layout.frozen_x {
        for y in ABOVE..area.height - BELOW {
            put(out, x, y, 1, if Some(y) == layout.frozen_y { "┼" } else { "│" }, QUIET);
        }
    }
}

fn cells(window: &Window, out: &mut Buffer, layout: &Layout, areas: &[Area]) {
    let colors = window.view(|view| view.colors);
    let read = window.cells();
    let by_place: BTreeMap<(u32, u32), &WorkbookCell> = read.iter().map(|cell| ((cell.at.2, cell.at.3), cell)).collect();
    let copied = window.peek(Client::copy_mark).filter(|mark| mark.sheet == layout.sheet);
    let pointed = window.view(|view| view.pointing).map(|pointing| dna_skin_runtime::movement::rectangle(pointing.anchor, pointing.cursor));
    let (active, editing) = (window.active(), window.mode().editing());
    let several = areas.len() > 1 || areas.iter().any(|area| merge_at(&layout.merges, area.0).unwrap_or(Area(area.0, area.0)) != *area);
    let holds = |area: &Area, row, column| (area.0.2..=area.1.2).contains(&row) && (area.0.3..=area.1.3).contains(&column);
    for row in &layout.rows {
        let y = row.y;
        // The cell that a place shows: a merged area shows its first cell everywhere.
        let shown_at = |column: u32| {
            let merged = merge_at(&layout.merges, Key(layout.sheet.0, layout.sheet.1, row.index, column));
            (merged, merged.map_or((row.index, column), |area| (area.0.2, area.0.3)))
        };
        for column in &layout.columns {
            if let Some(cell) = by_place.get(&shown_at(column.index).1) {
                let mut ground = style(cell, colors);
                // Lines under and through belong to the text alone.
                ground.add_modifier &= Modifier::REVERSED | Modifier::DIM;
                fill(out, column.x, y, column.width, ground);
            }
        }
        for (place, column) in layout.columns.iter().enumerate() {
            let (merged, at) = shown_at(column.index);
            let Some(cell) = by_place.get(&at) else { continue };
            // A merged area writes its text once: in its first row, from its first column on the screen on.
            let first_shown = place == 0 || shown_at(layout.columns[place - 1].index).1 != at;
            if merged.is_some_and(|area| area.0.2 != row.index || !first_shown) {
                continue;
            }
            write(out, layout, place, y, cell, merged, style(cell, colors), |column| {
                let (merged, at) = shown_at(column);
                merged.is_none() && by_place.get(&at).is_none_or(|cell| cell.text.is_empty() && cell.mark.is_none())
            });
        }
        for column in &layout.columns {
            let at = Key(layout.sheet.0, layout.sheet.1, row.index, column.index);
            let is_active = active.is_some_and(|active| {
                merge_at(&layout.merges, active).map_or(active == at, |area| holds(&area, row.index, column.index))
            });
            let mut mark = Style::new();
            if copied.is_some_and(|mark| (mark.top..=mark.bottom).contains(&row.index) && (mark.left..=mark.right).contains(&column.index)) {
                mark = mark.add_modifier(Modifier::UNDERLINED);
            }
            if pointed.is_some_and(|area| holds(&area, row.index, column.index)) {
                mark = mark.fg(Color::Cyan).bg(Color::Reset).remove_modifier(Modifier::DIM).patch(MARKED);
            } else if areas.iter().any(|area| holds(area, row.index, column.index)) && !editing {
                // In a selection of several cells the active one is the one that is not marked, as in Excel.
                if !(several && is_active) {
                    // Without the cell's own colors, so that the mark is the same one everywhere.
                    mark = Style::new().fg(Color::Reset).bg(Color::Reset).remove_modifier(Modifier::DIM).patch(mark).patch(MARKED);
                }
            }
            fill(out, column.x, y, column.width, mark);
        }
    }
}

/// Writes one cell's text, over its empty neighbours when it is a long one.
#[allow(clippy::too_many_arguments, reason = "one cell and where it stands")]
fn write(
    out: &mut Buffer, layout: &Layout, place: usize, y: u16, cell: &WorkbookCell, merged: Option<Area>, style: Style,
    empty: impl Fn(u32) -> bool,
) {
    let column = layout.columns[place];
    // The width of the whole cell, also where the screen ends inside it.
    let whole = match merged {
        Some(area) => layout.columns[place..].iter().take_while(|each| each.index <= area.1.3).map(|each| layout.width(each.index)).sum(),
        None => layout.width(column.index),
    };
    let text = shown(cell, whole);
    let wide = text.text.width() as u16;
    if wide == 0 {
        return;
    }
    let on_screen = |x: u16, last: &Column| last.x + last.width - x;
    let last = layout.columns[place..].iter().take_while(|each| merged.is_some_and(|area| each.index <= area.1.3)).last().unwrap_or(&column);
    let visible = on_screen(column.x, last);
    // A number whose column ends outside the screen moves into the part that is on it.
    let full = if !text.runs_on && wide >= whole { whole } else { whole.saturating_sub(1).max(1) };
    let room = full.min(if wide <= visible { visible } else { whole });
    let (mut from, mut width) = (column.x, visible.min(room));
    if !text.runs_on && visible < whole && wide > visible {
        // Half a number would be another number.
        put(out, column.x, y, visible, "›", style.patch(QUIET));
        return;
    }
    if text.runs_on && wide > room {
        let adjoins = |before: &Column, after: &Column| layout.adjoin(before, after);
        if text.side != Side::Right {
            for pair in layout.columns[place..].windows(2) {
                if from + width >= column.x + wide || !adjoins(&pair[0], &pair[1]) || !empty(pair[1].index) {
                    break;
                }
                width = pair[1].x + pair[1].width - from;
            }
        }
        if text.side != Side::Left {
            for pair in layout.columns[..=place].windows(2).rev() {
                if width >= wide || !adjoins(&pair[0], &pair[1]) || !empty(pair[0].index) {
                    break;
                }
                (width, from) = (width + from - pair[0].x, pair[0].x);
            }
        }
    }
    let shown_width = wide.min(width);
    let x = match text.side {
        Side::Left => from,
        Side::Right => (column.x + room).saturating_sub(shown_width).max(from),
        Side::Center => (column.x + room.saturating_sub(wide.min(room)) / 2).saturating_sub(shown_width.saturating_sub(room) / 2).max(from),
    };
    let mut style = style;
    if wide > room {
        // Text that runs on keeps the ground of the cells under it.
        style.bg = None;
        if style.add_modifier.contains(Modifier::REVERSED) {
            // Its color was the ground's, not the text's.
            style.fg = None;
        }
        style.add_modifier -= Modifier::REVERSED | Modifier::DIM;
    }
    put(out, x, y, (from + width).saturating_sub(x), cut(&text.text, width.into()), style);
}

/// The open draft in its cell, over the cells to its right. Its caret when all of it is on the screen.
fn entry_in_cell(window: &Window, out: &mut Buffer, layout: &Layout, width: u16) -> Option<(u16, u16)> {
    let at = window.peek(|client| client.edit().map(|edit| edit.at))?;
    let draft = window.draft()?.replace('\n', "↵");
    let (y, column) = layout.place_of(at)?;
    let taken = (draft.width() as u16 + 1).max(column.width).min(width - column.x);
    fill(out, column.x, y, taken, Style::reset());
    put(out, column.x, y, taken, &" ".repeat(taken.into()), Style::new());
    put(out, column.x, y, taken, &draft, Style::new().add_modifier(Modifier::UNDERLINED));
    let before = draft[..byte_of(&draft, window.view(|view| view.caret))].width() as u16;
    (draft.width() < usize::from(taken)).then_some((column.x + before, y))
}

/// The tabs that fit, the active one among them: the sheet, where its tab starts and its text.
fn tabs(book: &WorkbookSummary, active: Option<Sheet>, width: u16) -> Vec<(Sheet, u16, String)> {
    let all: Vec<(Sheet, String)> = book.sheets.iter()
        // A hidden sheet that Go To led to has its tab for as long as it shows.
        .filter(|sheet| (sheet.visible && sheet.worksheet) || Some(sheet.sheet) == active)
        .map(|sheet| (sheet.sheet, format!(" {}{} ", sheet.name, if sheet.visible { "" } else { " (hidden)" }))).collect();
    let on = all.iter().position(|(sheet, _)| Some(*sheet) == active).unwrap_or(0);
    let mut first = 0;
    while first < on && all[first..=on].iter().map(|(_, text)| text.width() + 1).sum::<usize>() > usize::from(width) {
        first += 1;
    }
    let mut x = 0;
    let mut shown = Vec::new();
    for (sheet, text) in all.into_iter().skip(first) {
        if x >= width {
            break;
        }
        let next = x + text.width() as u16 + 1;
        shown.push((sheet, x, text));
        x = next;
    }
    shown
}

/// The sheet whose tab is at a place on the screen.
pub(crate) fn tab_at(window: &Window, x: u16, y: u16) -> Option<Sheet> {
    let (width, height) = window.view(|view| view.size);
    let tabs = tabs(&window.summary()?, window.active_sheet(), width);
    tabs.into_iter().filter(|_| y + BELOW == height).find(|(_, from, text)| (*from..from + text.width() as u16).contains(&x)).map(|(sheet, ..)| sheet)
}

/// The mode and what the workbook last said on the left, the figures of the selection and the calculation on the right.
fn status_bar(window: &Window, out: &mut Buffer, width: u16, y: u16) {
    put(out, 0, y, width, &" ".repeat(width.into()), MARKED);
    let mut right = Vec::new();
    if let Some(stats) = window.figures() {
        if stats.numbers > 0 && !stats.errors {
            right.push(format!("Average: {}", stats.text.average));
        }
        if stats.count > 0 {
            right.push(format!("Count: {}", stats.count));
        }
        if stats.numbers > 0 && !stats.errors {
            right.push(format!("Sum: {}", stats.text.sum));
        }
    }
    if let Some(status) = window.calculation() {
        let word = status.word();
        match status.running {
            Some(done) if !word.is_empty() => right.push(format!("{word} {done}%")),
            _ if !word.is_empty() => right.push(word.into()),
            _ => {}
        }
    }
    window.peek(|client| {
        for (on, word) in [(client.extending_selection(), "Extend"), (client.end_mode(), "End mode")] {
            if on {
                right.push(word.into());
            }
        }
    });
    let mode = window.mode().label();
    let said = window.peek(|client| Some(client.notice()).filter(|notice| !notice.is_empty()).or(client.application_status()).map(str::to_owned))
        .or_else(|| {
            let at = window.active().filter(|_| !window.in_app())?;
            window.cells().iter().find(|cell| cell.at == at).and_then(|cell| match &cell.shown.provenance {
                Provenance::Refused { reason, .. } => Some(format!("{}: {reason}", address(at.2, at.3))),
                _ => None,
            })
        });
    if right.is_empty() && said.is_none() {
        right.push(if window.mode().editing() { "Enter commits  Esc cancels" } else { "/ commands  F1 keys" }.into());
    }
    let mut right = right.join("  ");
    // What was said goes before the figures where both don't fit.
    let left = said.map_or_else(|| mode.to_owned(), |said| format!("{mode}  {}", said.replace('\n', " ")));
    if left.width() + right.width() + 4 > usize::from(width) {
        right.clear();
    }
    put(out, 1, y, width - 1, &left, MARKED);
    let x = width.saturating_sub(right.width() as u16 + 1);
    put(out, x, y, width - x, &right, MARKED);
}

/// An empty box with a title, near the top of the screen. Gives its inside.
fn boxed(out: &mut Buffer, area: Rect, title: &str, lines: u16) -> Rect {
    let width = (area.width - 4).min(64);
    let height = (lines + 2).min(area.height - 2);
    let place = Rect::new((area.width - width) / 2, 1, width, height);
    Clear.render(place, out);
    let block = Block::bordered().title(format!(" {title} "));
    let inside = block.inner(place);
    block.render(place, out);
    Rect { x: inside.x + 1, width: inside.width - 2, ..inside }
}

fn question(window: &Window, out: &mut Buffer, area: Rect, ask: &Ask) -> Option<(u16, u16)> {
    let list = |out: &mut Buffer, inside: Rect, selected: Option<usize>, lines: Vec<(String, String)>| {
        let shown = usize::from(inside.height);
        let from = selected.unwrap_or(0).saturating_sub(shown.saturating_sub(1));
        for ((place, (left, right)), y) in lines.into_iter().enumerate().skip(from).zip(inside.top()..) {
            if y >= inside.bottom() {
                break;
            }
            let style = if Some(place) == selected { MARKED } else { Style::new() };
            fill(out, inside.x, y, inside.width, style);
            let keys = right.width() as u16;
            put(out, inside.x, y, inside.width.saturating_sub(keys + 1), &left, style);
            put(out, inside.right() - keys.min(inside.width), y, keys, &right, style);
        }
    };
    match ask {
        Ask::Palette { text, selected } => {
            let found = window.found(text);
            let inside = boxed(out, area, "Commands: type to find, Enter runs", area.height.saturating_sub(6).min(15));
            let x = put(out, inside.x, inside.y, inside.width, text, Style::new().add_modifier(Modifier::BOLD));
            if found.is_empty() {
                let known = window.unavailable(text);
                let none = ["No command has these words.".to_owned()];
                for (line, y) in (if known.is_empty() { &none[..] } else { &known[..] }).iter().zip(inside.y + 1..inside.bottom()) {
                    put(out, inside.x, y, inside.width, line, QUIET);
                }
            }
            let below = Rect { y: inside.y + 1, height: inside.height - 1, ..inside };
            list(out, below, Some(*selected), found.into_iter().map(|found| (found.label, found.keys)).collect());
            Some((x, inside.y))
        }
        Ask::Choice { title, choices, selected, .. } => {
            let inside = boxed(out, area, title, choices.len() as u16);
            list(out, inside, Some(*selected), choices.iter().map(|choice| (choice.clone(), String::new())).collect());
            None
        }
        Ask::Line { title, text, caret, secret, .. } => {
            let inside = boxed(out, area, title, 1);
            let text = if *secret { "*".repeat(text.chars().count()) } else { text.clone() };
            let before = text[..byte_of(&text, *caret)].width();
            let mut skipped = before.saturating_sub(usize::from(inside.width) - 1);
            let after = before - skipped;
            let shown: String = text.chars().skip_while(|c| {
                let skip = skipped > 0;
                skipped = skipped.saturating_sub(c.to_string().width());
                skip
            }).collect();
            put(out, inside.x, inside.y, inside.width, &shown, Style::new());
            Some((inside.x + after as u16, inside.y))
        }
        Ask::Help { from } => {
            let lines = help_lines(window);
            let inside = boxed(out, area, "Keys: arrows scroll, Esc closes", area.height.saturating_sub(4));
            list(out, inside, None, lines.into_iter().skip(*from).collect());
            None
        }
    }
}

/// The keys of this window: what each does, and the key.
pub(crate) fn help_lines(window: &Window) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = [
        ("Type to fill the cell; Enter or an arrow key moves on", ""),
        ("In a formula the arrow keys point at cells", ""),
        ("Every command, by name", "/ or F10 or Alt+Q"),
        ("Leave", "Ctrl+Q or Ctrl+W"),
    ].map(|(what, key)| (what.to_owned(), key.to_owned())).into();
    lines.push(Default::default());
    let context = window.context();
    window.commands(|commands, keymap| {
        let mut known: Vec<(String, String)> = commands.iter().filter(|spec| !commands.is_declared(&spec.id)).filter_map(|spec| {
            let mut chords = keymap.chords_for(&spec.id, &context);
            // Ctrl+B before Ctrl+2: few terminals send the second.
            chords.sort_by_key(|chord| chord.ctrl && chord.key.chars().all(|c| c.is_ascii_digit()));
            let keys: Vec<String> = chords.iter().take(2).map(|chord| crate::keys::shown(&chord.to_string())).collect();
            (!keys.is_empty() && spec.id.as_str() != crate::commands::PALETTE).then(|| (spec.label.to_string(), keys.join(", ")))
        }).collect();
        known.sort();
        lines.extend(known);
    });
    lines
}
