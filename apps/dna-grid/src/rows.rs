//! What each worksheet row draws, so that a table that moves or changes draws again only the rows that are
//! new or show something else. Building a row costs far more than comparing one: a wheel's scroll moves the
//! window by a few rows at a time, and an entry changes one row.

use super::{VisibleWorksheet, merged};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::metrics::GridMetrics;
use calc_skin::{Provenance, RawValue, WorkbookCell, WorksheetGeometry};
use leptos::prelude::*;
use leptos::tachys::html::attribute::{Attribute, any_attribute::AnyAttribute};
use leptos::tachys::hydration::Cursor;
use leptos::tachys::view::{Mountable, Position, PositionState, Render, RenderHtml, add_attr::AddAnyAttr};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{self, Element};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

/// What all rows of the table share. Another one draws the whole table again.
#[derive(Clone, PartialEq)]
pub(super) struct Frame {
    pub sheet: Sheet,
    pub geometry: Option<WorksheetGeometry>,
    pub frozen_rows: u32,
    pub frozen_columns: u32,
    pub column_bands: Vec<(u32, u32)>,
    /// The largest row number with as many digits as the last row drawn, which the row headings fit.
    pub widest_row: u32,
}

/// The headings leave room for three digits at least ([`super::headings::excel_headings`]).
fn widest(last_row: u32) -> u32 {
    10_u32.pow(last_row.max(100).ilog10() + 1) - 1
}

impl Frame {
    pub fn of(shown: &VisibleWorksheet) -> Self {
        let Area(first, last) = shown.area;
        let last_row = shown.row_bands.iter().map(|&(_, bottom)| bottom).max().unwrap_or(last.2);
        Self {
            sheet: Sheet(first.0, first.1),
            geometry: shown.geometry.clone(),
            frozen_rows: shown.frozen_rows,
            frozen_columns: shown.frozen_columns,
            column_bands: shown.column_bands.clone(),
            widest_row: widest(last_row),
        }
    }

    /// Whether `shown` is drawn in this frame.
    pub fn frames(&self, shown: &VisibleWorksheet) -> bool {
        let Area(first, last) = shown.area;
        let last_row = shown.row_bands.iter().map(|&(_, bottom)| bottom).max().unwrap_or(last.2);
        self.sheet == Sheet(first.0, first.1)
            && (self.frozen_rows, self.frozen_columns) == (shown.frozen_rows, shown.frozen_columns)
            && self.column_bands == shown.column_bands
            && self.widest_row == widest(last_row)
            && self.geometry == shown.geometry
    }
}

/// Everything one row draws beside its [`Frame`].
#[derive(Debug)]
pub(super) struct RowContent {
    /// The row's cells, and those of the rows its borders are shared with.
    pub cells: Vec<WorkbookCell>,
    /// The merged areas' parts in the same rows.
    pub slots: BTreeMap<(u32, u32), merged::Slot>,
    /// Whether a cell in those rows has a border, a fill or a mark.
    pub decorated: bool,
    /// The rows drawn right before and after what this row draws, where its borders need to know them.
    pub above: Option<u32>,
    pub below: Option<u32>,
}

impl RowContent {
    /// Whether both rows are alike in all but their cells.
    fn frames_as(&self, other: &Self) -> bool {
        (&self.slots, self.decorated, self.above, self.below) == (&other.slots, other.decorated, other.above, other.below)
    }

    pub fn cell(&self, at: Key) -> Option<&WorkbookCell> {
        self.cells.iter().find(|cell| cell.at == at)
    }

    /// Whether the cell holds anything, a blank result included.
    pub fn occupies(&self, at: Key) -> bool {
        self.cell(at).is_some_and(|cell| !cell.input.is_empty() || !matches!(cell.shown.value, RawValue::Blank))
    }
}

/// One row of the table. The number of its content changes when the content does.
#[derive(Clone)]
pub(super) struct Row {
    pub row: u32,
    pub version: u64,
    pub content: Arc<RowContent>,
    /// Only its heading and its frozen cells are drawn yet; the picture shows the others ([`Waiting`]).
    pub bare: bool,
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        (self.row, self.version, self.bare) == (other.row, other.version, other.bare)
    }
}

fn decorates(cell: &WorkbookCell) -> bool {
    !cell.borders.is_empty() || cell.display_fill().is_some() || cell.fill_art.is_some() || cell.mark.is_some()
}

/// Whether both cells draw the same. Which calculation gave the value is not drawn, and is another at every step.
fn draws_same(a: &WorkbookCell, b: &WorkbookCell) -> bool {
    a == b
        || match (&a.shown.provenance, &b.shown.provenance) {
            (Provenance::Calculated { .. }, Provenance::Calculated { .. }) | (Provenance::Stale { .. }, Provenance::Stale { .. }) => {
                let mut dated = a.clone();
                dated.shown.provenance = b.shown.provenance.clone();
                dated == *b
            }
            _ => false,
        }
}

/// The rows of `shown`, with the content and number of those in `previous` that draw the same.
pub(super) fn rows(
    shown: &VisibleWorksheet,
    layout: &GridMetrics,
    merges: &[Area],
    column_segments: &[(u32, usize)],
    previous: &[Row],
) -> Vec<Row> {
    let segments: Vec<(u32, usize)> = shown.row_bands.iter().copied().enumerate()
        .flat_map(|(band, (a, b))| layout.shown_rows(a, b, 0).into_iter().flat_map(|(a, b)| a..=b).map(move |row| (row, 2 * band + usize::from(row <= shown.frozen_rows)))).collect();
    let slots = merged::slots(merges, &segments, column_segments);
    let mut cells: BTreeMap<u32, Vec<&WorkbookCell>> = BTreeMap::new();
    let mut decorated: BTreeMap<u32, bool> = BTreeMap::new();
    for cell in &shown.window.cells {
        cells.entry(cell.at.2).or_default().push(cell);
        *decorated.entry(cell.at.2).or_default() |= decorates(cell);
    }
    let before: BTreeMap<u32, &Row> = previous.iter().map(|row| (row.row, row)).collect();
    let mut next = previous.iter().map(|row| row.version).max().unwrap_or(0) + 1;
    segments.iter().enumerate().map(|(index, &(row, _))| {
        // A merged area that starts here reaches down to a later row.
        let bottom = slots.range((row, 0)..=(row, u32::MAX)).filter_map(|(_, slot)| match slot {
            merged::Slot::Host(piece) => Some(piece.last.0),
            merged::Slot::Covered => None,
        }).max().unwrap_or(row);
        let above = index.checked_sub(1).map(|index| segments[index].0);
        let below = segments[index..].iter().map(|&(row, _)| row).find(|&row| row > bottom);
        let near = above.unwrap_or(row)..=below.unwrap_or(bottom);
        let decorated = decorated.range(near.clone()).any(|(_, &decorated)| decorated);
        let reach = if decorated { near } else { row..=row };
        let found = || cells.range(reach.clone()).flat_map(|(_, cells)| cells.iter().copied());
        let content = RowContent {
            cells: Vec::new(),
            slots: slots.range((*reach.start(), 0)..=(*reach.end(), u32::MAX)).map(|(&at, &slot)| (at, slot)).collect(),
            decorated,
            above: above.filter(|_| decorated),
            below: below.filter(|_| decorated),
        };
        match before.get(&row) {
            Some(same) if same.content.frames_as(&content) && same.content.cells.len() == found().count()
                && same.content.cells.iter().zip(found()).all(|(held, cell)| draws_same(held, cell)) => (*same).clone(),
            _ => {
                next += 1;
                let cells = found().cloned().collect();
                Row { row, version: next, content: Arc::new(RowContent { cells, ..content }), bare: false }
            }
        }
    }).collect()
}

/// The rows of `bands` to read: those that show, the hidden ones beside them, whose lines they share, and the first row of
/// each merged area. Without the rest, rows that a filter left far apart are read together.
pub(super) fn to_read(bands: &[(u32, u32)], layout: &GridMetrics, merges: &[Area]) -> Vec<(u32, u32)> {
    const GAP: u32 = 8;
    let mut read = Vec::new();
    for &(first, last) in bands {
        let shown = layout.shown_rows(first, last, GAP);
        if let [(top, bottom)] = shown[..] && (top, bottom) == (first, last) {
            read.push((first, last));
            continue;
        }
        let mut runs: Vec<_> = shown.iter().map(|&(top, bottom)| (top.saturating_sub(1).max(first), (bottom + 1).min(last))).collect();
        runs.extend(merges.iter().filter(|area| area.1.2 > area.0.2 && (first..=last).contains(&area.0.2)).map(|area| (area.0.2, area.0.2)));
        if runs.is_empty() {
            runs.push((first, first));
        }
        runs.sort_unstable();
        let start = read.len();
        for (top, bottom) in runs {
            match read[start..].last_mut() {
                Some((_, end)) if top <= *end + 1 => *end = bottom.max(*end),
                _ => read.push((top, bottom)),
            }
        }
    }
    read
}

/// Changes when the table has all its cells again after a scroll, for what is placed over single cells.
#[derive(Clone, Copy, Default)]
pub(super) struct Filled(pub RwSignal<u64>);

/// The rows whose cells wait while the picture shows them (painted.rs). To make and lay out a row's cells takes far longer
/// than to paint them, and a scroll passes most rows before anyone can use them. When it rests they are made, a few at
/// each frame: those that have waited longest first, and of these the ones in the middle. While a calculation changes the
/// rows again and again, those at the edge have their turn too.
#[derive(Default)]
pub(super) struct Waiting {
    /// The rows drawn whole, with their versions.
    whole: BTreeMap<u32, u64>,
    /// When each of the rows was last made, counted in frames.
    made: BTreeMap<u32, u64>,
    frame: u64,
}

impl Waiting {
    /// How many rows are made at one frame. The table's rows cost up to a millisecond each.
    const AT_ONCE: usize = 8;

    /// Marks those of `rows` that wait. `None` for `pace` when no row may; `Some(false)` while a scroll goes on.
    /// `needed` are rows that something uses at once. Without `all` only those are ever made: there are too many cells for
    /// the table. The answer says whether any waits.
    pub fn mark(&mut self, rows: &mut [Row], pace: Option<bool>, all: bool, needed: impl Fn(&Row) -> bool) -> bool {
        let before = std::mem::take(&mut self.whole);
        let mut left = if all && pace == Some(true) { Self::AT_ONCE } else { 0 };
        let middle = rows.get(rows.len() / 2).map_or(0, |row| row.row);
        let made = std::mem::take(&mut self.made);
        self.frame += 1;
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by_key(|&index| (made.get(&rows[index].row), rows[index].row.abs_diff(middle)));
        let mut waits = false;
        for index in order {
            let row = &mut rows[index];
            row.bare = pace.is_some() && before.get(&row.row) != Some(&row.version) && !needed(row) && {
                let now = left > 0;
                left = left.saturating_sub(1);
                !now
            };
            let last = made.get(&row.row).copied();
            if row.bare {
                waits = true;
                self.made.extend(last.map(|last| (row.row, last)));
            } else {
                let kept = last.filter(|_| before.get(&row.row) == Some(&row.version));
                self.made.insert(row.row, kept.unwrap_or(self.frame));
                self.whole.insert(row.row, row.version);
            }
        }
        waits && (all || pace == Some(false))
    }
}

/// What the selection, and what lies over the cells, mark in one row.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Marks {
    /// The active cell's column.
    pub active: Option<u32>,
    /// The selected columns, by ranges.
    pub selected: Vec<(u32, u32)>,
    /// See [`touches`].
    pub touched: Vec<(u32, u32)>,
}

impl Marks {
    pub fn selects(&self, column: u32) -> bool {
        self.active == Some(column) || self.selected.iter().any(|&(left, right)| (left..=right).contains(&column))
    }

    /// Marks the cells of the drawn row that are marked otherwise than `before`.
    pub fn repaint(&self, before: &Self, row: &Element) {
        if (self.active, &self.selected) == (before.active, &before.selected) {
            return;
        }
        let mut next = row.first_element_child();
        while let Some(cell) = next {
            next = cell.next_element_sibling();
            let Some(column) = cell.get_attribute("aria-colindex").and_then(|column| column.parse().ok()) else { continue };
            let selected = self.selects(column);
            if selected != before.selects(column) {
                let _ = cell.set_attribute("aria-selected", if selected { "true" } else { "false" });
                let _ = cell.class_list().toggle_with_force("dna-selected", selected);
            }
            let active = self.active == Some(column);
            if active != (before.active == Some(column)) {
                let _ = cell.class_list().toggle_with_force("dna-active", active);
            }
        }
    }
}

/// The rows on the page, each with what brings its marks up to date.
#[derive(Default)]
pub(super) struct Drawn(BTreeMap<u32, (u64, Rc<dyn Fn()>)>);

impl Drawn {
    pub fn enter(&mut self, row: u32, version: u64, mark: Rc<dyn Fn()>) {
        self.0.insert(row, (version, mark));
    }

    /// The row's next drawing can have entered before this one leaves.
    pub fn leave(&mut self, row: u32, version: u64) {
        if self.0.get(&row).is_some_and(|(drawn, _)| *drawn == version) {
            self.0.remove(&row);
        }
    }

    pub fn rows(&self) -> Vec<Rc<dyn Fn()>> {
        self.0.values().map(|(_, mark)| mark.clone()).collect()
    }
}

/// The parts of a row that something over the cells touches, by columns: the copy outline, the fill handle, a
/// drag's preview, a formula's references and the in-cell editor. A cell outside them has nothing of these.
pub(super) fn touches(ranges: &mut Vec<(u32, u32)>, area: Area, rows: (u32, u32)) {
    let Area(first, last) = area;
    if first.2 <= rows.1 && rows.0 <= last.2 {
        ranges.push((first.3, last.3));
    }
}

/// The views that lie over a row's cells, by column, each in its cell while something touches that.
#[derive(Default)]
pub(super) struct Overlays(BTreeMap<u32, (Owner, <AnyView as Render>::State)>);

impl Overlays {
    /// Leaves the views of the `touched` columns that have one, makes the missing ones with `view` and takes the
    /// others away. They belong to `home`, the row, and not to the effect that runs again at each change.
    pub fn show(&mut self, touched: &[(u32, u32)], row: &Element, home: &Owner, view: impl Fn(u32) -> AnyView) {
        let touches = |from: u32, to: u32| touched.iter().any(|&(left, right)| left <= to && from <= right);
        if self.0.is_empty() && touched.is_empty() {
            return;
        }
        let mut cells = BTreeMap::new();
        let mut next = row.first_element_child();
        while let Some(cell) = next {
            next = cell.next_element_sibling();
            let number = |name| cell.get_attribute(name).and_then(|number| number.parse::<u32>().ok());
            if let Some(column) = number("aria-colindex")
                && touches(column, column + number("colspan").unwrap_or(1) - 1)
            {
                cells.insert(column, cell);
            }
        }
        self.0.retain(|column, (owner, state)| {
            let stays = cells.contains_key(column);
            if !stays {
                state.unmount();
                owner.cleanup();
            }
            stays
        });
        for (column, cell) in cells {
            self.0.entry(column).or_insert_with(|| {
                let owner = home.with(Owner::new);
                let mut state = owner.with(|| view(column).build());
                state.mount(&cell, None);
                (owner, state)
            });
        }
    }
}

/// A cell that is only written: no style, nothing in it but text and nothing that answers for itself.
pub(super) struct Written<'a> {
    pub column: u32,
    pub selected: &'a str,
    pub classes: &'a str,
    pub location: &'a str,
    pub provenance: &'a str,
    /// "true" on a filter's header, "pivot" on a cell with a PivotTable's filter arrow, else "false".
    pub filter_header: &'static str,
    pub text: &'a str,
}

/// Written cells next to each other, made together from one text.
#[derive(Default)]
pub(super) struct Plain(String);

impl Plain {
    pub fn cell(&mut self, cell: &Written<'_>) {
        let Written { column, selected, classes, location, provenance, filter_header, text } = cell;
        // Only the text is the workbook's own; the rest are the grid's words.
        let _ = write!(self.0, "<td role=\"gridcell\" aria-colindex=\"{column}\" aria-selected=\"{selected}\" \
            class=\"{classes}\" data-cell=\"{location}\" data-provenance=\"{provenance}\" \
            data-filter-header=\"{filter_header}\">");
        for letter in text.chars() {
            match letter {
                '&' => self.0.push_str("&amp;"),
                '<' => self.0.push_str("&lt;"),
                '>' => self.0.push_str("&gt;"),
                // The parser would make a line feed of it.
                '\r' => self.0.push_str("&#13;"),
                // The parser drops it, or puts a replacement character.
                '\0' => {}
                letter => self.0.push(letter),
            }
        }
        self.0.push_str("</td>");
    }

    /// The cells written since the last call, if there are any.
    pub fn take(&mut self) -> Option<AnyView> {
        (!self.0.is_empty()).then(|| Markup(std::mem::take(&mut self.0)).into_any())
    }
}

/// Elements made from markup and left alone afterwards.
struct Markup(String);

struct MarkupState {
    markup: String,
    elements: Vec<Element>,
}

impl MarkupState {
    fn new(markup: String) -> Self {
        let mut elements = Vec::new();
        if let Some(template) = document().create_element("template").ok()
            .and_then(|template| template.dyn_into::<web_sys::HtmlTemplateElement>().ok())
        {
            template.set_inner_html(&markup);
            let mut next = template.content().first_element_child();
            while let Some(element) = next {
                next = element.next_element_sibling();
                elements.push(element);
            }
        }
        Self { markup, elements }
    }
}

impl Mountable for MarkupState {
    fn unmount(&mut self) {
        self.elements.iter().for_each(|element| element.remove());
    }

    fn mount(&mut self, parent: &Element, marker: Option<&web_sys::Node>) {
        for element in &self.elements {
            let _ = parent.insert_before(element, marker);
        }
    }

    fn insert_before_this(&self, child: &mut dyn Mountable) -> bool {
        self.elements.first().is_some_and(|first| first.insert_before_this(child))
    }

    fn elements(&self) -> Vec<Element> {
        self.elements.clone()
    }
}

impl Render for Markup {
    type State = MarkupState;

    fn build(self) -> Self::State {
        MarkupState::new(self.0)
    }

    fn rebuild(self, state: &mut Self::State) {
        if self.0 != state.markup {
            let mut next = MarkupState::new(self.0);
            state.insert_before_this(&mut next);
            state.unmount();
            *state = next;
        }
    }
}

impl AddAnyAttr for Markup {
    type Output<SomeNewAttr: Attribute> = Self;

    fn add_any_attr<NewAttr: Attribute>(self, _: NewAttr) -> Self::Output<NewAttr>
    where
        Self::Output<NewAttr>: RenderHtml,
    {
        self
    }
}

/// The page draws in the browser only; a server's markup is the markup itself.
impl RenderHtml for Markup {
    type AsyncOutput = Self;
    type Owned = Self;

    const MIN_LENGTH: usize = 0;

    fn dry_resolve(&mut self) {}

    async fn resolve(self) -> Self {
        self
    }

    fn to_html_with_buf(self, buf: &mut String, position: &mut Position, _: bool, _: bool, _: Vec<AnyAttribute>) {
        buf.push_str(&self.0);
        *position = Position::NextChild;
    }

    fn hydrate<const FROM_SERVER: bool>(self, _: &Cursor, _: &PositionState) -> Self::State {
        self.build()
    }

    fn into_owned(self) -> Self {
        self
    }
}

/// Draws one row.
pub(super) type DrawRow = Arc<dyn Fn(Row) -> AnyView + Send + Sync>;

/// The table's rows, in the order of their numbers. Leptos's own keyed list takes the rows out and puts them back
/// that follow the ones added before them: with a scroll upwards it lays out and styles twice the rows it needs to.
pub(super) struct RowList {
    /// Rows of another frame are never kept.
    pub frame: u64,
    pub rows: Vec<Row>,
    pub draw: DrawRow,
    /// Owns each row for as long as it is drawn.
    pub home: Owner,
}

type RowKey = (u64, u32, u64, bool);

struct DrawnRow {
    key: RowKey,
    owner: Owner,
    state: <AnyView as Render>::State,
}

impl DrawnRow {
    fn new(key: RowKey, row: Row, home: &Owner, draw: &DrawRow) -> Self {
        let owner = home.with(Owner::new);
        let state = owner.with(|| untrack(|| draw(row).build()));
        Self { key, owner, state }
    }

    fn element(&self) -> Option<Element> {
        self.state.elements().into_iter().next()
    }

    fn remove(&mut self) {
        self.state.unmount();
        self.owner.cleanup();
    }
}

pub(super) struct RowListState {
    rows: Vec<DrawnRow>,
    end: <() as Render>::State,
}

impl Mountable for RowListState {
    fn unmount(&mut self) {
        self.rows.iter_mut().for_each(|row| row.state.unmount());
        self.end.unmount();
    }

    fn mount(&mut self, parent: &Element, marker: Option<&web_sys::Node>) {
        self.rows.iter_mut().for_each(|row| row.state.mount(parent, marker));
        self.end.mount(parent, marker);
    }

    fn insert_before_this(&self, child: &mut dyn Mountable) -> bool {
        match self.rows.first() {
            Some(row) => row.state.insert_before_this(child),
            None => self.end.insert_before_this(child),
        }
    }

    fn elements(&self) -> Vec<Element> {
        self.rows.iter().flat_map(|row| row.state.elements()).collect()
    }
}

impl Render for RowList {
    type State = RowListState;

    fn build(self) -> Self::State {
        let Self { frame, rows, draw, home } = self;
        RowListState {
            rows: rows.into_iter().map(|row| DrawnRow::new((frame, row.row, row.version, row.bare), row, &home, &draw)).collect(),
            end: Render::build(()),
        }
    }

    fn rebuild(self, state: &mut Self::State) {
        let Self { frame, rows, draw, home } = self;
        let keys: std::collections::BTreeSet<_> = rows.iter().map(|row| (frame, row.row, row.version, row.bare)).collect();
        let mut held = BTreeMap::new();
        for mut row in std::mem::take(&mut state.rows) {
            if keys.contains(&row.key) {
                held.insert(row.key, row);
            } else {
                row.remove();
            }
        }
        let parent = state.end.parent_element();
        let mut added = Vec::new();
        state.rows = rows.into_iter().enumerate().map(|(index, row)| {
            let key = (frame, row.row, row.version, row.bare);
            held.remove(&key).unwrap_or_else(|| {
                added.push(index);
                DrawnRow::new(key, row, &home, &draw)
            })
        }).collect();
        // From the last one, so that what a row goes before stands in its place.
        let Some(parent) = parent else { return };
        for index in added.into_iter().rev() {
            let next = state.rows.get(index + 1).and_then(DrawnRow::element);
            let next = next.as_deref().unwrap_or(&state.end);
            state.rows[index].state.mount(&parent, Some(next));
        }
    }
}

impl AddAnyAttr for RowList {
    type Output<SomeNewAttr: Attribute> = Self;

    fn add_any_attr<NewAttr: Attribute>(self, _: NewAttr) -> Self::Output<NewAttr>
    where
        Self::Output<NewAttr>: RenderHtml,
    {
        self
    }
}

/// Written out for tests of the markup; the page draws in the browser only.
impl RenderHtml for RowList {
    type AsyncOutput = Self;
    type Owned = Self;

    const MIN_LENGTH: usize = 0;

    fn dry_resolve(&mut self) {}

    async fn resolve(self) -> Self {
        self
    }

    fn to_html_with_buf(self, buf: &mut String, position: &mut Position, escape: bool, mark: bool, extra: Vec<AnyAttribute>) {
        let Self { rows, draw, home, .. } = self;
        for row in rows {
            home.with(|| draw(row)).to_html_with_buf(buf, position, escape, mark, extra.clone());
        }
    }

    fn hydrate<const FROM_SERVER: bool>(self, _: &Cursor, _: &PositionState) -> Self::State {
        self.build()
    }

    fn into_owned(self) -> Self {
        self
    }
}

pub(super) fn cell_map(content: &RowContent) -> BTreeMap<Key, &WorkbookCell> {
    content.cells.iter().map(|cell| (cell.at, cell)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HeldCells;
    use crate::alignment::tests::blank;

    fn drawn(rows: (u32, u32), cells: Vec<WorkbookCell>, previous: &[Row]) -> Vec<Row> {
        let stamp = calc_skin::Stamp { workbook: Default::default(), model: Default::default(),
            view: Default::default(), calc: Default::default() };
        let shown = VisibleWorksheet {
            area: Area(Key(1, 1, rows.0, 1), Key(1, 1, rows.1, 3)),
            geometry: None,
            frozen_rows: 0,
            frozen_columns: 0,
            row_bands: vec![rows],
            held_rows: vec![rows],
            column_bands: vec![(1, 3)],
            window: HeldCells { stamp, window: Arc::new(calc_skin::CellWindow { areas: Vec::new(), cells }) },
            current: true,
        };
        super::rows(&shown, &GridMetrics::default(), &[], &[(1, 0), (2, 0), (3, 0)], previous)
    }

    fn text(row: u32, text: &str) -> WorkbookCell {
        WorkbookCell { input: text.into(), ..blank(Key(1, 1, row, 2)) }
    }

    fn versions(rows: &[Row]) -> BTreeMap<u32, u64> {
        rows.iter().map(|row| (row.row, row.version)).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_rows_wait_during_a_scroll_and_are_made_from_the_middle_when_it_rests() {
        let bare = |rows: &[Row]| rows.iter().filter(|row| row.bare).map(|row| row.row).collect::<Vec<_>>();
        let mut waiting = Waiting::default();
        let mut rows = drawn((1, 20), Vec::new(), &[]);
        assert!(!waiting.mark(&mut rows, None, true, |_| false));
        assert_eq!(bare(&rows), Vec::<u32>::new());
        // Four new rows come into view: one is needed, and those drawn before stay.
        let mut rows = drawn((5, 24), Vec::new(), &rows);
        assert!(waiting.mark(&mut rows, Some(false), true, |row| row.row == 22));
        assert_eq!(bare(&rows), [21, 23, 24]);
        assert!(!waiting.mark(&mut rows, Some(true), true, |_| false));
        // Another place on the sheet: at rest the middle comes first.
        let mut rows = drawn((101, 120), Vec::new(), &rows);
        assert!(waiting.mark(&mut rows, Some(true), true, |_| false));
        assert_eq!(bare(&rows), [101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120]);
        // With too many cells for the table only the row that is needed is made, and nothing is awaited.
        let mut rows = drawn((201, 220), Vec::new(), &rows);
        assert!(!waiting.mark(&mut rows, Some(true), false, |row| row.row == 210));
        assert_eq!(bare(&rows).len(), 19);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_rows_that_change_all_the_time_have_their_turn_at_the_edge_too() {
        let mut waiting = Waiting::default();
        let mut rows = drawn((101, 120), Vec::new(), &[]);
        let mut made = std::collections::BTreeSet::new();
        for _ in 0..3 {
            rows.iter_mut().for_each(|row| row.version += 100);
            waiting.mark(&mut rows, Some(true), true, |_| false);
            made.extend(rows.iter().filter(|row| !row.bare).map(|row| row.row));
        }
        assert_eq!(made.len(), 20);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_moved_window_keeps_its_rows_and_an_entry_changes_one() {
        let cells = || vec![text(3, "a"), text(5, "b")];
        let first = drawn((1, 8), cells(), &[]);
        let moved = drawn((3, 10), cells(), &first);
        let (before, after) = (versions(&first), versions(&moved));
        assert!((3..=8).all(|row| before[&row] == after[&row]));
        let entered = versions(&drawn((3, 10), vec![text(3, "a"), text(5, "c")], &moved));
        assert_eq!((3..=10).filter(|row| after[row] != entered[row]).collect::<Vec<_>>(), [5]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_filled_cell_draws_its_neighbour_rows_again() {
        let first = drawn((1, 8), Vec::new(), &[]);
        let filled = WorkbookCell { solid_fill: Some([1, 2, 3]), ..blank(Key(1, 1, 5, 2)) };
        let (before, after) = (versions(&first), versions(&drawn((1, 8), vec![filled], &first)));
        // The rows next to it draw the lines they share with it.
        assert_eq!((1..=8).filter(|row| before[row] != after[row]).collect::<Vec<_>>(), [4, 5, 6]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn plain_cells_are_written_with_their_text_escaped() {
        let mut plain = Plain::default();
        plain.cell(&Written { column: 2, selected: "false", classes: "x", location: "B1", provenance: "literal",
            filter_header: "false", text: "<b> & \"q\"" });
        assert!(plain.0.contains(">&lt;b&gt; &amp; \"q\"</td>"), "{}", plain.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_area_touches_the_rows_it_crosses() {
        let area = Area(Key(1, 1, 4, 2), Key(1, 1, 6, 5));
        let touched = |rows| { let mut ranges = Vec::new(); touches(&mut ranges, area, rows); ranges };
        assert_eq!((touched((3, 3)), touched((6, 6)), touched((1, 9))), (vec![], vec![(2, 5)], vec![(2, 5)]));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_headings_fit_every_row_with_as_many_digits() {
        assert_eq!([1, 100, 999, 1000].map(widest), [999, 999, 999, 9999]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_2y7n7__rows_that_a_filter_left_far_apart_are_read_without_those_between() {
        let hidden: Vec<_> = (2..=100_000).filter(|row| *row != 90_000).map(|row| (row, None, true)).collect();
        let layout = |rows: &[(u32, Option<f64>, bool)]| calc_skin::metrics::sheet_metrics(Some(calc_skin::metrics::SheetBands { rows, ..Default::default() }));
        let area = |top, bottom| Area(Key(1, 1, top, 1), Key(1, 1, bottom, 2));
        let read = |merges: &[Area]| to_read(&[(1, 100_032)], &layout(&hidden), merges);
        assert_eq!(read(&[]), [(1, 2), (89_999, 90_001), (100_000, 100_032)]);
        assert_eq!(read(&[area(500, 90_000), area(7, 7)]), [(1, 2), (500, 500), (89_999, 90_001), (100_000, 100_032)]);
        assert_eq!(to_read(&[(1, 1), (5, 40)], &layout(&hidden), &[]), [(1, 1), (5, 5)]);
        assert_eq!(to_read(&[(1, 3), (65, 128)], &layout(&[(2, Some(30.), false)]), &[]), [(1, 3), (65, 128)]);
    }
}
