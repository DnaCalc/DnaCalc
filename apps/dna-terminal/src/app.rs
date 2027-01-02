//! The workbook's App in the terminal: the page of inputs and results that the App view shows, read from the same
//! document. A part that needs a drawing or a macro says so in its place.

use crate::cells::{Colors, cut, style};
use crate::entry::{byte_of, units};
use crate::window::Window;
use calc_skin::clipboard::decode_text;
use calc_skin::editor::replace_text;
use calc_skin::query::{self, InputChoice, InputEditor, ViewPartFacts};
use calc_skin::{
    AnchorId, BindingKind, BindingRead, BindingSnapshot, BindingValue, Bound, InputPolicy, ModelChange, Page, PageNode, PageTab, Provenance, RawValue,
    RowPage, WorkbookCell, narrow_general,
};
use dna_skin_runtime::client::{Client, Seam};
use dna_skin_runtime::commands::KeyInput;
use ratatui::style::{Modifier, Style};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use unicode_width::UnicodeWidthStr;

type Done = Result<(), String>;

/// The view that the document belongs to.
pub(crate) const VIEW: &str = "app";
/// The rows of a table that are read for the page at first. Its line of more rows doubles them.
const TABLE_ROWS: u32 = 200;
/// The most rows of a table on the page.
const MOST_ROWS: u32 = 6_400;
/// The rows of a notebook excerpt, as many as the App view shows.
const EXCERPT_ROWS: u32 = 12;
/// A column narrower than this goes below the one before it.
const NARROWEST: u16 = 30;
/// The characters between two columns.
const GAP: u16 = 3;
/// The widest field of an input or a result.
const FIELD: u16 = 24;

const PLAIN: Style = Style::new();
const QUIET: Style = Style::new().add_modifier(Modifier::DIM);
const STRONG: Style = Style::new().add_modifier(Modifier::BOLD);
const FIELD_STYLE: Style = Style::new().add_modifier(Modifier::UNDERLINED);

/// What this window keeps for an open App.
pub(crate) struct App {
    /// The program was started for the App alone.
    pub alone: bool,
    /// The sheet shows, and the page waits behind it with what was typed there.
    pub aside: bool,
    /// The rows that are read of each table.
    rows: u32,
    /// The drafts are on their way into the workbook.
    applying: bool,
    /// The one of the page's [`Item`]s that takes the keys.
    focus: usize,
    /// The first line of the page on the screen.
    from: u16,
    /// What is being typed into the input with the focus, and its caret in UTF-16 units.
    typing: Option<(String, usize)>,
    /// What stood there before each change of it, and what Undo took back.
    typed: (Vec<(String, usize)>, Vec<(String, usize)>),
    /// What the input held when it was opened. Leaving it as it was writes nothing: what a cell shows of a date or a
    /// number can be less than it holds.
    opened: Option<String>,
    /// What was typed on a page that waits for Apply.
    drafts: BTreeMap<AnchorId, (Bound, String)>,
    /// The tab that shows of each set, by the set's place on the page.
    tabs: BTreeMap<Vec<usize>, usize>,
    /// The sections that are not as the document has them, by their place on the page.
    turned: BTreeSet<Vec<usize>>,
    /// The values drawn last, shown while the next ones are read.
    held: Option<Rc<BindingSnapshot>>,
    /// The rows of each table that `held` was asked for.
    held_rows: u32,
}

impl App {
    fn new(alone: bool) -> Self {
        Self {
            alone, aside: false, rows: TABLE_ROWS, applying: false, focus: 0, from: 0, typing: None, typed: (Vec::new(), Vec::new()), opened: None, drafts: BTreeMap::new(),
            tabs: BTreeMap::new(), turned: BTreeSet::new(), held: None, held_rows: TABLE_ROWS,
        }
    }

    /// Where the draft for an input is kept. Two parts of the page for one cell, such as a name and an address for it,
    /// share one draft.
    fn draft_of(&self, bound: &Bound) -> Option<AnchorId> {
        if self.drafts.contains_key(&bound.anchor) {
            return Some(bound.anchor);
        }
        let cell = |bound: &Bound| match self.held.as_ref()?.get(bound, BindingKind::Value)? {
            BindingValue::Cell(cell) => Some(cell.at),
            _ => None,
        };
        let at = cell(bound)?;
        self.drafts.iter().find(|(_, (other, _))| cell(other) == Some(at)).map(|(anchor, _)| *anchor)
    }

    fn draft(&self, bound: &Bound) -> Option<&String> {
        self.drafts.get(&self.draft_of(bound)?).map(|(_, text)| text)
    }

    /// Whether something was typed that the workbook does not have yet.
    pub fn waits(&self) -> bool {
        !self.drafts.is_empty()
    }
}

/// A place on the page that the focus goes to.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Input(Bound),
    Button { label: String },
    Section(Vec<usize>),
    Tab(Vec<usize>, usize),
    /// The line under a table that is longer than what was read of it.
    More,
    Apply,
    Discard,
}

/// A text at its place on the page.
pub(crate) struct Piece {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub text: String,
    pub style: Style,
    item: Option<usize>,
}

/// The page laid out for a width.
#[derive(Default)]
pub(crate) struct Laid {
    pub pieces: Vec<Piece>,
    pub height: u16,
    items: Vec<Item>,
    pub focus: usize,
    /// The caret's place on the page while something is typed.
    pub caret: Option<(u16, u16)>,
}

/// The App of a workbook, or why it can't be shown.
pub(crate) fn page_of(part: &ViewPartFacts) -> Result<Page, String> {
    let document = part.documents.iter().find(|document| document.sheet.is_none() && document.view.0 == VIEW)
        .ok_or("This workbook has no App.")?;
    if document.schema != 1 {
        return Err("This App was made by a newer DNA Calc.".into());
    }
    serde_json::from_value(document.body.clone()).map_err(|why| format!("The App cannot be read: {why}"))
}

/// Every value that the page shows, for one question whose answers belong to one calculation.
pub(crate) fn reads(page: &Page, app: &App) -> query::ConsistentBindings {
    let mut reads = Vec::new();
    page.root.for_each_part(&mut |_, component, slots| {
        let mut read = |bound: &Bound, kind| {
            let read = BindingRead { bound: bound.clone(), kind };
            if !reads.contains(&read) {
                reads.push(read);
            }
        };
        match component {
            "input" | "value" => slots.get("value").into_iter().for_each(|bound| read(bound, BindingKind::Value)),
            "rich-prose" => slots.values().for_each(|bound| read(bound, BindingKind::Value)),
            "data-frame" | "notebook-excerpt" => {
                slots.get("rows").into_iter().for_each(|bound| read(bound, BindingKind::Rows { limit: Some(rows_of(component, app.rows)) }));
            }
            _ => {}
        }
    });
    query::ConsistentBindings { reads }
}

fn rows_of(component: &str, rows: u32) -> u32 {
    if component == "data-frame" { rows } else { EXCERPT_ROWS }
}

/// A value as the page shows it.
#[derive(Default)]
struct Told {
    text: String,
    /// It is a number, which stands at the right and is never cut.
    number: bool,
    /// It is a number without a format of its own, which can be written shorter.
    general: bool,
    /// The color of its text, such as the red a number format gives a loss.
    ink: Style,
    /// What to say of where it comes from.
    from: Option<&'static str>,
}

impl Told {
    fn says(text: &str) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    /// The text in `width` characters. Half a number would be another number.
    fn fitted(self, width: u16) -> String {
        let width = usize::from(width);
        if self.text.width() <= width {
            return self.text;
        }
        if self.number {
            let narrower = self.general.then(|| narrow_general(&self.text, width as f64, &|text| text.width() as f64)).flatten();
            return narrower.unwrap_or_else(|| "#".repeat(width));
        }
        format!("{}…", cut(&self.text, width.saturating_sub(1)))
    }
}

/// The color of a cell's text. The ground of the page is the page's own.
fn ink(cell: &WorkbookCell, colors: Colors) -> Style {
    let text = WorkbookCell { conditional_fill: None, solid_fill: None, ..cell.clone() };
    Style { fg: style(&text, colors).fg, ..Style::new() }
}

fn told(snapshot: Option<&BindingSnapshot>, bound: Option<&Bound>, colors: Colors) -> Told {
    let (Some(snapshot), Some(bound)) = (snapshot, bound) else {
        return Told::says(if bound.is_some() { "…" } else { "Source missing" });
    };
    match snapshot.get(bound, BindingKind::Value) {
        Some(BindingValue::Cell(cell)) => {
            let from = match cell.shown.provenance {
                Provenance::AsSaved => Some("saved value"),
                Provenance::Stale { .. } => Some("previous calculation"),
                Provenance::Refused { .. } => Some("calculation refused"),
                _ => None,
            };
            let number = matches!(cell.shown.value, RawValue::Number { .. });
            Told { text: one_line(&cell.text), number, general: number && cell.general_number, ink: ink(cell, colors), from }
        }
        Some(BindingValue::Name(name)) => {
            let number = matches!(name.values[..], [RawValue::Number { .. }]);
            Told { text: name.values.iter().map(calc_skin::clipboard::value_text).collect::<Vec<_>>().join("  "), number, general: number, ..Told::default() }
        }
        _ => Told::says("Source missing"),
    }
}

fn one_line(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// `text` in lines of at most `width` characters, broken at spaces.
pub(crate) fn wrapped(text: &str, width: u16) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.width() + 1 + word.width() > width.into() {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines
}

/// Lays a page out: every part gets its lines, one below the other or side by side where there is room.
struct Layouter<'a> {
    app: &'a App,
    /// The pages of the App, where it has more than one.
    pages: &'a [PageTab],
    snapshot: Option<&'a BindingSnapshot>,
    colors: Colors,
    /// Where each part of the tree is: the numbers of the children on the way to it.
    path: Vec<usize>,
    laid: Laid,
}

impl Layouter<'_> {
    fn put(&mut self, x: u16, y: u16, width: u16, text: impl Into<String>, style: Style, item: Option<usize>) {
        let focused = item.is_some_and(|item| item == self.app.focus);
        let style = if focused { style.add_modifier(Modifier::REVERSED) } else { style };
        self.laid.pieces.push(Piece { x, y, width, text: text.into(), style, item });
    }

    fn item(&mut self, item: Item) -> usize {
        self.laid.items.push(item);
        self.laid.items.len() - 1
    }

    /// Lays `node` out from line `y` on, and gives the line after it.
    fn node(&mut self, node: &PageNode, x: u16, y: u16, width: u16) -> u16 {
        match node {
            PageNode::Stack { children } => self.side_by_side(children, 1, x, y, width),
            PageNode::Row { children } => self.side_by_side(children, children.len(), x, y, width),
            PageNode::Grid { columns, children } => self.side_by_side(children, columns.get().into(), x, y, width),
            PageNode::Section { title, folded, children } => {
                let open = *folded == self.app.turned.contains(&self.path);
                let item = self.item(Item::Section(self.path.clone()));
                self.put(x, y, width, format!("{} {title}", if open { "▾" } else { "▸" }), STRONG, Some(item));
                if open { self.side_by_side(children, 1, x + 2, y + 1, width.saturating_sub(2)) + 1 } else { y + 1 }
            }
            PageNode::Tabs { tabs } => {
                let shown = self.app.tabs.get(&self.path).copied().unwrap_or(0).min(tabs.len().saturating_sub(1));
                let (mut at, mut line) = (x, y);
                for (index, tab) in tabs.iter().enumerate() {
                    let text = format!(" {} ", tab.label);
                    let wide = text.width() as u16;
                    if at > x && at + wide > x + width {
                        (at, line) = (x, line + 1);
                    }
                    let item = self.item(Item::Tab(self.path.clone(), index));
                    self.put(at, line, wide, text, if index == shown { STRONG.add_modifier(Modifier::UNDERLINED) } else { QUIET }, Some(item));
                    at += wide + 1;
                }
                let Some(tab) = tabs.get(shown) else { return y };
                self.path.push(shown);
                let end = self.node(&tab.body, x, line + 1, width);
                self.path.pop();
                end
            }
            PageNode::Part { id, component, bind, props } => {
                let text = |name: &str| props.get(name).and_then(|value| value.as_str());
                let label = text("label").unwrap_or(id);
                match component.as_str() {
                    "input" => self.input(label, bind.get("value"), x, y, width),
                    "value" => {
                        let told = told(self.snapshot, bind.get("value"), self.colors);
                        let from = told.from;
                        self.labelled(label, told, STRONG, None, x, y, width);
                        let Some(from) = from else { return y + 1 };
                        self.put(x + 2, y + 1, width.saturating_sub(2), from, QUIET, None);
                        y + 2
                    }
                    "rich-prose" => self.prose(text("text").unwrap_or_default(), bind, x, y, width),
                    "data-frame" | "notebook-excerpt" => self.table(label, component, bind.get("rows"), x, y, width),
                    "action-button" => {
                        let item = self.item(Item::Button { label: label.into() });
                        self.put(x, y, width, format!("[ {label} ]"), PLAIN, Some(item));
                        y + 1
                    }
                    "page-link" => {
                        let to = text("page").and_then(|name| self.pages.iter().position(|page| page.label.eq_ignore_ascii_case(name)));
                        let item = to.map(|to| self.item(Item::Tab(Vec::new(), to)));
                        self.put(x, y, width, format!("[ {label} ]"), if item.is_some() { PLAIN } else { QUIET }, item);
                        y + 1
                    }
                    "chart" | "range-chart" => {
                        self.put(x, y, width, format!("{label}: a chart, which shows in a window"), QUIET, None);
                        y + 1
                    }
                    _ => {
                        self.put(x, y, width, format!("{label}: not in the terminal yet"), QUIET, None);
                        y + 1
                    }
                }
            }
        }
    }

    /// Lays `children` out in `columns`, or in as many as there is room for.
    fn side_by_side(&mut self, children: &[PageNode], columns: usize, x: u16, y: u16, width: u16) -> u16 {
        let room = usize::from((width + GAP) / (NARROWEST + GAP)).max(1);
        let columns = columns.clamp(1, room);
        let each = (width + GAP) / columns as u16 - GAP;
        let mut top = y;
        for (row, children_of_row) in children.chunks(columns).enumerate() {
            let mut bottom = top;
            for (column, child) in children_of_row.iter().enumerate() {
                self.path.push(row * columns + column);
                bottom = bottom.max(self.node(child, x + column as u16 * (each + GAP), top, each));
                self.path.pop();
            }
            top = bottom;
        }
        top
    }

    /// A label and its value, in the same two columns for every part of a stack.
    #[allow(clippy::too_many_arguments)]
    fn labelled(&mut self, label: &str, told: Told, style: Style, item: Option<usize>, x: u16, y: u16, width: u16) -> (u16, u16) {
        let field = (width / 2).min(FIELD);
        let at = x + width.min(NARROWEST + FIELD) - field;
        self.put(x, y, at - x - 1, label, PLAIN, None);
        let (right, style) = (told.number, style.patch(told.ink));
        let text = told.fitted(field);
        let spare = usize::from(field).saturating_sub(text.width());
        let text = if right { format!("{}{text}", " ".repeat(spare)) } else { format!("{text}{}", " ".repeat(spare)) };
        self.put(at, y, field, text, style, item);
        (at, field)
    }

    fn input(&mut self, label: &str, bound: Option<&Bound>, x: u16, y: u16, width: u16) -> u16 {
        let shown = told(self.snapshot, bound, self.colors);
        let Some(bound) = bound else {
            self.labelled(label, shown, QUIET, None, x, y, width);
            return y + 1;
        };
        let item = self.item(Item::Input(bound.clone()));
        if let Some((text, caret)) = self.app.typing.as_ref().filter(|_| item == self.app.focus) {
            let text = &text.replace('\n', "↵");
            let before = text[..byte_of(text, *caret)].width();
            // A long text shows the part before its caret.
            let room = usize::from((width / 2).min(FIELD)).saturating_sub(1);
            let mut skipped = before.saturating_sub(room);
            let after = before - skipped;
            let part: String = text.chars().skip_while(|c| {
                let skip = skipped > 0;
                skipped = skipped.saturating_sub(c.to_string().width());
                skip
            }).collect();
            let part = cut(&part, room + 1);
            let (at, _) = self.labelled(label, Told::says(part), FIELD_STYLE, Some(item), x, y, width);
            self.laid.caret = Some((at + after as u16, y));
        } else if let Some(draft) = self.app.draft(bound) {
            // The star stays in sight behind a long draft.
            let room = (width / 2).min(FIELD).saturating_sub(2);
            let draft = Told::says(&one_line(draft)).fitted(room);
            self.labelled(label, Told::says(&format!("{draft} *")), FIELD_STYLE, Some(item), x, y, width);
        } else {
            self.labelled(label, shown, FIELD_STYLE, Some(item), x, y, width);
        }
        y + 1
    }

    /// A text with the workbook's values in the place of `{=name}`.
    fn prose(&mut self, text: &str, bind: &BTreeMap<String, Bound>, x: u16, y: u16, width: u16) -> u16 {
        let (mut whole, mut rest) = (String::new(), text);
        while let Some((before, (name, after))) = rest.split_once("{=").and_then(|(before, after)| Some((before, after.split_once('}')?))) {
            whole.push_str(before);
            whole.push_str(&told(self.snapshot, bind.get(name.trim()), self.colors).text);
            rest = after;
        }
        whole.push_str(rest);
        let lines = wrapped(&whole, width);
        let end = y + lines.len() as u16;
        for (line, y) in lines.into_iter().zip(y..) {
            self.put(x, y, width, line, PLAIN, None);
        }
        end + 1
    }

    fn table(&mut self, label: &str, component: &str, bound: Option<&Bound>, x: u16, y: u16, width: u16) -> u16 {
        self.put(x, y, width, label, STRONG, None);
        let rows = bound.zip(self.snapshot)
            .and_then(|(bound, snapshot)| snapshot.get(bound, BindingKind::Rows { limit: Some(rows_of(component, self.app.held_rows)) }));
        let Some(BindingValue::Rows(page)) = rows else {
            self.put(x + 2, y + 1, width.saturating_sub(2), if self.snapshot.is_some() { "Source missing" } else { "…" }, QUIET, None);
            return y + 2;
        };
        let lines = lines_of(page, self.colors);
        let mut at = x;
        for column in 0..page.columns as usize {
            let cells = || lines.iter().filter_map(|line| line.get(column));
            let wide = cells().map(|cell| cell.text.width()).max().unwrap_or(0) as u16;
            // A column that does not fit is not cut: half a number would be another number.
            if at + wide > x + width {
                self.put(at.min(x + width - 1), y + 1, 1, "›", QUIET, None);
                break;
            }
            let first = y + 1;
            for (cell, y) in cells().zip(y + 1..) {
                let pad = if cell.number { wide - cell.text.width() as u16 } else { 0 };
                self.put(at + pad, y, wide - pad, cell.text.clone(), if y == first && page.headers.is_some() { QUIET } else { cell.ink }, None);
            }
            at += wide + 2;
        }
        let end = y + 1 + lines.len() as u16;
        if page.hidden_rows > 0 {
            self.put(x, end, width, format!("Rows in gray ({}) are hidden on the sheet; a total can leave them out", page.hidden_rows), QUIET, None);
        }
        let end = end + u16::from(page.hidden_rows > 0);
        let more = page.matched_rows.saturating_sub(page.rows.len() as u32);
        if more > 0 {
            // An excerpt is short on purpose.
            let on = component == "data-frame" && self.app.rows < MOST_ROWS;
            let item = on.then(|| self.item(Item::More));
            self.put(x, end, width, format!("and {more} more rows{}", if on { ": Enter shows more" } else { "" }), QUIET, item);
        }
        end + 1 + u16::from(more > 0)
    }
}

/// The lines of a table with its headings and totals.
fn lines_of(page: &RowPage, colors: Colors) -> Vec<Vec<Told>> {
    let line = |cells: &[WorkbookCell]| {
        let mut line: Vec<Told> = (0..page.columns).map(|_| Told::default()).collect();
        for cell in cells {
            if let Some(place) = cell.at.3.checked_sub(page.bounds.0.3).and_then(|column| line.get_mut(column as usize)) {
                *place = Told { text: one_line(&cell.text), number: matches!(cell.shown.value, RawValue::Number { .. }), ink: ink(cell, colors), ..Told::default() };
            }
        }
        line
    };
    let mut lines: Vec<_> = page.rows.iter().map(|row| {
        let mut line = line(&row.cells);
        line.iter_mut().filter(|_| row.hidden).for_each(|cell| cell.ink = QUIET);
        line
    }).collect();
    if let Some(headers) = &page.headers {
        // A heading stands over its numbers.
        let right = |column: usize| lines.iter().any(|line: &Vec<Told>| line.get(column).is_some_and(|cell| cell.number));
        let headers = headers.iter().enumerate().map(|(column, text)| Told { number: right(column), ..Told::says(&one_line(text)) }).collect();
        lines.insert(0, headers);
    }
    lines.extend(page.totals.as_deref().map(line));
    lines
}

impl Window {
    /// Shows the workbook's App in place of the sheet. `alone` when the program was started for it.
    pub fn open_app(&self, alone: bool) -> Result<(), String> {
        self.app_page()?;
        self.view(|view| match &mut view.app {
            Some(app) => app.aside = false,
            none => *none = Some(App::new(alone)),
        });
        self.aim_again();
        Ok(())
    }

    pub(crate) fn close_app(&self) {
        self.view(|view| {
            // What was typed there waits for the person to come back.
            view.app = view.app.take().filter(App::waits).map(|app| App { aside: true, alone: false, typing: None, ..app });
        });
        if self.app_waits() {
            self.say("What you typed in the App waits there: Show App, then Apply.");
        }
        self.aim_again();
    }

    pub(crate) fn in_app(&self) -> bool {
        self.view(|view| view.app.as_ref().is_some_and(|app| !app.aside))
    }

    /// Whether the App holds entries that wait for Apply.
    pub(crate) fn app_waits(&self) -> bool {
        self.view(|view| view.app.as_ref().is_some_and(App::waits))
    }

    fn app<T>(&self, call: impl FnOnce(&mut App) -> T) -> Option<T> {
        self.view(|view| view.app.as_mut().map(call))
    }

    /// The App laid out for the screen, with its title.
    pub(crate) fn laid_app(&self, width: u16) -> Result<(String, Laid), String> {
        let page = self.app_page()?;
        let read = self.app_values();
        let colors = self.view(|view| view.colors);
        let laid = self.app(|app| {
            if let Some(read) = read {
                app.held = Some(Rc::new(read));
                app.held_rows = app.rows;
            }
            let held = app.held.clone();
            let mut layouter = Layouter { app, pages: if let PageNode::Tabs { tabs } = &page.root { tabs } else { &[] }, snapshot: held.as_deref(), colors, path: Vec::new(), laid: Laid::default() };
            let mut height = layouter.node(&page.root, 0, 0, width);
            if page.input == InputPolicy::Batched {
                let apply = layouter.item(Item::Apply);
                layouter.put(0, height + 1, 9, "[ Apply ]", STRONG, Some(apply));
                let discard = layouter.item(Item::Discard);
                layouter.put(11, height + 1, 11, "[ Discard ]", PLAIN, Some(discard));
                height += 2;
            }
            let mut laid = layouter.laid;
            laid.height = height;
            app.focus = app.focus.min(laid.items.len().saturating_sub(1));
            laid.focus = app.focus;
            laid
        });
        Ok((page.title, laid.unwrap_or_default()))
    }

    /// The first line of the page to draw on a screen of `height` lines, so that the focus shows.
    pub(crate) fn app_from(&self, laid: &Laid, height: u16) -> u16 {
        let focus = laid.pieces.iter().find(|piece| piece.item == Some(laid.focus)).map(|piece| piece.y);
        self.app(|app| {
            app.from = app.from.min(laid.height.saturating_sub(height));
            if let Some(y) = focus.filter(|_| app.typing.is_some()) {
                app.from = app.from.clamp(y.saturating_sub(height - 1), y);
            }
            app.from
        }).unwrap_or(0)
    }

    fn items(&self) -> Vec<Item> {
        let width = self.view(|view| view.size.0);
        self.laid_app(width).map(|(_, laid)| laid.items).unwrap_or_default()
    }

    fn focused(&self) -> Option<Item> {
        let focus = self.app(|app| app.focus)?;
        self.items().into_iter().nth(focus)
    }

    /// A key while the App shows. `false` when the keymap should have it.
    pub(crate) fn app_key(&self, input: &KeyInput) -> bool {
        if self.peek(|client| matches!(client.seam(), Seam::Review(_))) {
            // The workbook asks before it takes the value.
            match input.key.as_str() {
                "Enter" => {
                    let before = self.stamp().map(|stamp| stamp.model);
                    self.update(Client::apply_review);
                    if self.stamp().map(|stamp| stamp.model) != before {
                        self.applied();
                    }
                    self.app(|app| app.applying = false);
                }
                "Escape" => {
                    self.update(Client::cancel);
                    self.app(|app| app.applying = false);
                }
                _ => {}
            }
            return true;
        }
        if input.ctrl && !input.alt && !input.meta && self.app(|app| app.typing.is_some()).unwrap_or(false) {
            // Undo first takes back what is being typed. It never reaches past an open input into the workbook.
            match input.key.to_ascii_lowercase().as_str() {
                "z" => return self.step_typing(!input.shift),
                "y" => return self.step_typing(false),
                _ => {}
            }
        }
        if input.ctrl || input.alt || input.meta {
            // A command finds what was typed in the workbook. A value that is refused stays open.
            return !self.finish_typing() || self.peek(|client| matches!(client.seam(), Seam::Review(_)));
        }
        if let Some((text, caret)) = self.app(|app| app.typing.clone()).flatten() {
            self.type_in_app(input, &text, caret);
            return true;
        }
        let focused = self.focused();
        match input.key.as_str() {
            "Tab" if input.shift => self.move_focus(-1),
            "Tab" | "ArrowDown" => self.move_focus(1),
            "ArrowUp" => self.move_focus(-1),
            "ArrowLeft" | "ArrowRight" => match focused {
                Some(Item::Input(bound)) => self.step(bound, input.key == "ArrowRight"),
                _ => self.move_focus(if input.key == "ArrowRight" { 1 } else { -1 }),
            },
            "Home" => self.focus_on(0),
            "End" => self.focus_on(usize::MAX),
            "PageDown" => self.scroll_app(1),
            "PageUp" => self.scroll_app(-1),
            "Enter" | "F2" | " " => self.act(focused),
            "Escape" => {
                if !self.app(|app| app.alone).unwrap_or(true) {
                    self.close_app();
                }
            }
            "Backspace" | "Delete" => {
                if let Some(Item::Input(bound)) = focused {
                    self.edit_input(bound, Some(String::new()));
                }
            }
            // As on the sheet, it opens the list of commands.
            "/" => return false,
            _ => match (input.text(), focused) {
                (Some(text), Some(Item::Input(bound))) => self.edit_input(bound, Some(text.to_owned())),
                (Some(_), _) => {}
                (None, _) => return false,
            },
        }
        true
    }

    fn focus_on(&self, item: usize) {
        let last = self.items().len().saturating_sub(1);
        self.app(|app| app.focus = item.min(last));
        self.show_focus();
    }

    fn move_focus(&self, by: isize) {
        let count = self.items().len();
        if count == 0 {
            return self.scroll_app(by);
        }
        self.app(|app| app.focus = (app.focus as isize + by).rem_euclid(count as isize) as usize);
        self.show_focus();
    }

    fn page_height(&self) -> u16 {
        self.view(|view| view.size.1).saturating_sub(crate::draw::APP_FRAME)
    }

    fn show_focus(&self) {
        let (width, height) = (self.view(|view| view.size.0), self.page_height());
        let Ok((_, laid)) = self.laid_app(width) else { return };
        if let Some(y) = laid.pieces.iter().find(|piece| piece.item == Some(laid.focus)).map(|piece| piece.y) {
            self.app(|app| app.from = app.from.clamp(y.saturating_sub(height.saturating_sub(1)), y));
        }
    }

    pub(crate) fn scroll_app(&self, pages: isize) {
        let (width, height) = (self.view(|view| view.size.0), self.page_height());
        let Ok((_, laid)) = self.laid_app(width) else { return };
        let last = laid.height.saturating_sub(height);
        let by = height.saturating_sub(2).max(1);
        self.app(|app| app.from = if pages > 0 { (app.from + by).min(last) } else { app.from.saturating_sub(by) });
    }

    pub(crate) fn click_app(&self, x: u16, y: u16) {
        let Ok((_, laid)) = self.laid_app(self.view(|view| view.size.0)) else { return };
        let y = y.saturating_sub(1) + self.app(|app| app.from).unwrap_or(0);
        let hit = laid.pieces.iter().find(|piece| piece.y == y && (piece.x..piece.x + piece.width).contains(&x)).and_then(|piece| piece.item);
        let Some(hit) = hit else { return };
        if self.app(|app| app.typing.is_some() && app.focus != hit).unwrap_or(false) {
            self.finish_typing();
        }
        let again = self.app(|app| std::mem::replace(&mut app.focus, hit) == hit).unwrap_or(false);
        let item = laid.items.into_iter().nth(hit);
        if again || !matches!(item, Some(Item::Input(_))) {
            self.act(item);
        }
    }

    /// Enter or a click on what has the focus.
    fn act(&self, item: Option<Item>) {
        match item {
            Some(Item::Input(bound)) => self.edit_input(bound, None),
            Some(Item::Button { label }) => self.say(format!("{label} runs a macro, which the terminal does not do yet.")),
            Some(Item::Section(path)) => {
                self.app(|app| if !app.turned.remove(&path) { app.turned.insert(path); });
            }
            Some(Item::Tab(path, index)) => {
                self.app(|app| app.tabs.insert(path, index));
            }
            Some(Item::Apply) => {
                if let Err(reason) = self.apply_app() {
                    self.say(reason);
                }
            }
            Some(Item::Discard) => self.discard_app(),
            Some(Item::More) => {
                self.app(|app| app.rows = (app.rows * 2).min(MOST_ROWS));
                self.aim_again();
            }
            None => {}
        }
    }

    /// What the input holds and how a person edits it, for `then`. Nothing when it can't be written.
    fn input_facts(&self, bound: Bound, then: impl FnOnce(&Self, String, InputEditor) + 'static) {
        let cell = self.app(|app| match app.held.as_ref()?.get(&bound, BindingKind::Value)? {
            BindingValue::Cell(cell) => Some(cell.at),
            _ => None,
        }).flatten();
        self.ask(query::BoundInput { bound: bound.clone() }, move |window, facts| {
            let draft = window.app(|app| app.draft(&bound).cloned()).flatten();
            let facts = facts.body;
            if !facts.writable || facts.input.starts_with('=') {
                return window.say("This input cannot be changed.");
            }
            let input = draft.unwrap_or(facts.input);
            // A defined name that stands for no cell has no validation rule.
            let Some(at) = cell else { return then(window, input, InputEditor::Field) };
            window.ask(query::Rules { at }, move |window, rules| match rules.body.refusal {
                Some(_) => window.say("This input cannot be changed."),
                None => then(window, input, rules.body.input_editor),
            });
        });
    }

    /// Opens the input for typing, with `text` in place of what it holds. One that has a list offers it.
    fn edit_input(&self, bound: Bound, text: Option<String>) {
        self.input_facts(bound.clone(), move |window, input, editor| match editor {
            InputEditor::Choices(choices) => {
                // A rule takes an entry in any case, so the list has to find it in any.
                let same = |choice: &InputChoice| choice.entry == input || choice.entry.strip_prefix('\'') == Some(&input);
                let alike = |choice: &InputChoice| choice.entry.trim_start_matches('\'').to_lowercase() == input.to_lowercase();
                let now = choices.iter().position(same).or_else(|| choices.iter().position(alike));
                let labels: Vec<_> = choices.iter().map(|choice| choice.label.as_str()).collect();
                let entries: Vec<_> = choices.iter().map(|choice| choice.entry.clone()).collect();
                window.ask_item("Choose: Enter takes it", &labels, now.unwrap_or(0), text, move |window, chosen| window.enter(&bound, entries[chosen].clone()));
            }
            InputEditor::Checkbox if text.is_none() => {
                let on = input.eq_ignore_ascii_case("TRUE");
                if let Err(reason) = window.enter(&bound, if on { "FALSE" } else { "TRUE" }.into()) {
                    window.say(reason);
                }
            }
            _ => {
                let before = text.is_some().then(|| (input.clone(), units(&input)));
                let typed = text.unwrap_or_else(|| input.clone());
                window.app(|app| {
                    app.typing = Some((typed.clone(), units(&typed)));
                    app.typed = (before.into_iter().collect(), Vec::new());
                    app.opened = Some(input);
                });
            }
        });
    }

    /// Left and Right on a number that has steps.
    fn step(&self, bound: Bound, up: bool) {
        self.input_facts(bound.clone(), move |window, input, editor| {
            let (InputEditor::Slider { min, max, step } | InputEditor::Stepper { min, max, step }) = editor else { return };
            let Ok(now) = input.parse::<i64>() else { return };
            let next = now.saturating_add(if up { step } else { -step });
            if (min..=max).contains(&next) && let Err(reason) = window.enter(&bound, next.to_string()) {
                window.say(reason);
            }
        });
    }

    fn type_in_app(&self, input: &KeyInput, text: &str, caret: usize) {
        let back = || units(&text[..byte_of(text, caret)].chars().rev().skip(1).collect::<String>());
        let on = || caret + text[byte_of(text, caret)..].chars().next().map_or(0, char::len_utf16);
        let next = match input.key.as_str() {
            "Escape" => {
                self.app(|app| app.typing = None);
                return;
            }
            "Enter" | "Tab" | "ArrowDown" | "ArrowUp" => {
                if self.finish_typing() && input.key != "Enter" {
                    self.move_focus(if input.shift || input.key == "ArrowUp" { -1 } else { 1 });
                }
                return;
            }
            "ArrowLeft" => (text.to_owned(), back()),
            "ArrowRight" => (text.to_owned(), on()),
            "Home" => (text.to_owned(), 0),
            "End" => (text.to_owned(), units(text)),
            "Backspace" => replace_text(text, back(), caret, ""),
            "Delete" => replace_text(text, caret, on(), ""),
            _ => match input.text() {
                Some(typed) => replace_text(text, caret, caret, typed),
                None => return,
            },
        };
        self.type_next(next);
    }

    /// What is typed from now on. A caret that only moves is no step for Undo.
    fn type_next(&self, next: (String, usize)) {
        self.app(|app| {
            if let Some(before) = app.typing.replace(next.clone()).filter(|(text, _)| *text != next.0) {
                app.typed.0.push(before);
                app.typed.1.clear();
            }
        });
    }

    /// Undo or Redo within the open input. The key is used up, also when there is nothing to take back.
    fn step_typing(&self, back: bool) -> bool {
        self.app(|app| {
            let (from, to) = if back { (&mut app.typed.0, &mut app.typed.1) } else { (&mut app.typed.1, &mut app.typed.0) };
            if let Some(next) = from.pop() && let Some(now) = app.typing.replace(next) {
                to.push(now);
            }
        });
        true
    }

    /// Text that the terminal pasted, into the input with the focus.
    pub(crate) fn paste_into_app(&self, pasted: &str) {
        // One cell of a spreadsheet arrives in quotation marks when it holds some, or several lines.
        let mut rows = decode_text(pasted);
        rows.iter_mut().for_each(|row| row.truncate(row.iter().rposition(|text| !text.is_empty()).map_or(0, |last| last + 1)));
        rows.truncate(rows.iter().rposition(|row| !row.is_empty()).map_or(0, |last| last + 1));
        let line = match rows.as_mut_slice() {
            [] => String::new(),
            [row] if row.len() == 1 => std::mem::take(&mut row[0]),
            _ => return self.say("An input takes the text of one cell. What was pasted has several."),
        };
        if let Some((text, caret)) = self.app(|app| app.typing.clone()).flatten() {
            self.type_next(replace_text(&text, caret, caret, &line));
        } else if let Some(Item::Input(bound)) = self.focused() {
            self.edit_input(bound, Some(line));
        }
    }

    /// Enters what is typed. `false` when the workbook refused it: then it stays open to be corrected.
    fn finish_typing(&self) -> bool {
        let Some(Item::Input(bound)) = self.focused() else { return true };
        let Some(typing) = self.app(|app| app.typing.take()).flatten() else { return true };
        if self.app(|app| app.opened.take()).flatten().as_ref() == Some(&typing.0) {
            return true;
        }
        if let Err(reason) = self.enter(&bound, typing.0.clone()) {
            self.app(|app| app.typing = Some(typing));
            self.say(reason);
            return false;
        }
        true
    }

    /// A live page enters a value at once, another keeps it for Apply.
    fn enter(&self, bound: &Bound, text: String) -> Done {
        if self.app_page()?.input == InputPolicy::Batched {
            self.app(|app| {
                let (place, kept) = app.draft_of(bound).and_then(|place| Some((place, app.drafts.get(&place)?.0.clone())))
                    .unwrap_or_else(|| (bound.anchor, bound.clone()));
                app.drafts.insert(place, (kept, text));
            });
            return Ok(());
        }
        self.write(vec![(bound.clone(), text)])
    }

    fn write(&self, entries: Vec<(Bound, String)>) -> Done {
        let before = self.stamp().map(|stamp| stamp.model);
        self.submit("Apply page inputs", entries.into_iter().map(|(bound, text)| ModelChange::EnterBound { bound, text }).collect())?;
        if self.peek(|client| matches!(client.seam(), Seam::Review(_))) {
            return Ok(());
        }
        // The workbook is in this process and has answered.
        let refused = self.peek(|client| client.last_refusal().cloned());
        match refused.filter(|_| self.stamp().map(|stamp| stamp.model) == before) {
            Some(reason) => Err(dna_skin_runtime::client::refusal_text(reason)),
            None => Ok(()),
        }
    }

    /// Enters everything that was typed on a page that waits for it, as one change.
    pub(crate) fn apply_app(&self) -> Done {
        if !self.finish_typing() {
            return Ok(());
        }
        let entries: Vec<_> = self.app(|app| app.drafts.values().cloned().collect()).unwrap_or_default();
        if !entries.is_empty() {
            self.write(entries)?;
            self.app(|app| app.applying = true);
            self.applied();
        }
        Ok(())
    }

    /// Lets go of the drafts once the workbook has them. While it asks about one they stay.
    fn applied(&self) {
        let asks = self.peek(|client| matches!(client.seam(), Seam::Review(_)));
        if !asks && self.app(|app| std::mem::take(&mut app.applying)).unwrap_or(false) {
            self.discard_app();
        }
    }

    pub(crate) fn discard_app(&self) {
        self.app(|app| {
            app.drafts.clear();
            app.typing = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_broken_at_spaces() {
        assert_eq!(wrapped("one two three\n\nfour", 7), ["one two", "three", "", "four"]);
        assert_eq!(wrapped("unbreakable", 4), ["unbreakable"]);
    }
}
