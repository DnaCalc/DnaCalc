//! Picking cells for a question that is not a cell's draft: `Application.InputBox` (UI_PLAN U3.03, dc-6jmhe), and the
//! boxes of a dialog that ask for cells (dc-p1ef1.18).
//!
//! While a pick is on, the pointer over the worksheet writes a reference into the question's field, and a sheet tab
//! shows that sheet without selecting it: the host's selection and the workbook stay as they are. Everything else
//! outside the question takes no input.

use crate::dialog::Picks;
use crate::{Live, Session, formula_bar::FormulaBar};
use calc_skin::address::{column_letters, parse_address};
use dna_skin_runtime::commands::KeyInput;
use calc_skin::{Coverage, query::DataEdgeFrom, grid::{Area, Direction, Key, Sheet}};
use leptos::{
    prelude::*,
    wasm_bindgen::{JsCast, closure::Closure},
    web_sys::{self, Element, Event, PointerEvent},
};
use std::rc::Rc;

const LAST_ROW: u32 = 1_048_576;
const LAST_COLUMN: u32 = 16_384;

/// The ranges picked so far, which the grid outlines.
#[derive(Clone, Copy)]
pub struct RangePick {
    areas: RwSignal<Option<Vec<Area>>>,
    /// The mouse button is down over the cells.
    held: RwSignal<bool>,
    /// Counts who picked, so that only the last one ends it.
    turn: StoredValue<u32>,
    /// The cell that an arrow key came to: the grid brings it into view.
    reached: RwSignal<Option<Key>>,
    /// Where the mouse is while its button is down.
    mouse: RwSignal<(i32, i32)>,
}

impl Default for RangePick {
    fn default() -> Self {
        Self { areas: RwSignal::new(None), held: RwSignal::new(false), turn: StoredValue::new(0), reached: RwSignal::new(None), mouse: RwSignal::new((0, 0)) }
    }
}

impl RangePick {
    /// Whether the pointer picks now.
    pub fn active(self) -> bool {
        self.areas.with(Option::is_some)
    }
    pub fn areas(self) -> Vec<Area> {
        self.areas.get().unwrap_or_default()
    }
    /// The cell that an arrow key came to last.
    pub fn reached(self) -> Option<Key> {
        self.reached.get()
    }
    /// Whether the mouse is drawing over more than one cell, when a dialog keeps out of its way.
    pub(crate) fn drawing(self) -> bool {
        self.held.get() && self.areas.with(|areas| areas.as_ref().and_then(|areas| areas.last()).is_some_and(|Area(first, last)| first != last))
    }
    /// How large the range is that the mouse is drawing, as Excel says it (`3R x 2C`), and where the mouse is.
    pub fn size(self) -> Option<(String, (i32, i32))> {
        if !self.drawing() {
            return None;
        }
        let Area(first, last) = self.areas.with(|areas| areas.as_ref()?.last().copied())?;
        Some((format!("{}R x {}C", last.2 - first.2 + 1, last.3 - first.3 + 1), self.mouse.get()))
    }
    /// Outlines what the box says, while the mouse is not over the cells.
    pub(crate) fn outline(self, areas: Vec<Area>) {
        if !self.held.get_untracked() && self.areas.with_untracked(|now| now.as_ref().is_some_and(|now| *now != areas)) {
            self.areas.set(Some(areas));
        }
    }
}

/// The boxes that take the cells, in a window of any kind.
pub(crate) struct Taker {
    /// The window stands beside the sheet for good: it takes the cells and the sheet tabs, and the rest of the page goes on.
    pub beside: bool,
    /// The window, while it is open. The mouse and the keys in it are its own.
    pub inside: Box<dyn Fn() -> Option<Element>>,
    /// The box with the focus and what it takes, or nothing while another control has the focus.
    pub takes: Box<dyn Fn() -> Option<(String, Picks)>>,
    /// The text of a box now.
    pub text: Box<dyn Fn(&str) -> Option<String>>,
    /// The caret or selection in the box with the focus, in UTF-16 units.
    pub caret: Box<dyn Fn() -> Option<(u32, u32)>>,
    /// Gives a box its text, and says where the caret stands in it then.
    pub put: Box<dyn Fn(&str, String, u32)>,
    /// Gives the box the focus again.
    pub focus: Box<dyn Fn()>,
}

/// The selection of the page's own box that has the focus, in UTF-16 units.
pub(crate) fn page_caret() -> Option<(u32, u32)> {
    let element = document().active_element()?;
    let (from, to) = match element.dyn_ref::<web_sys::HtmlInputElement>() {
        Some(input) => (input.selection_start(), input.selection_end()),
        None => {
            let area = element.dyn_ref::<web_sys::HtmlTextAreaElement>()?;
            (area.selection_start(), area.selection_end())
        }
    };
    Some((from.ok()??, to.ok()??))
}

/// Where the picks of one box go: the text around them, and what the last one made of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pointed {
    field: String,
    before: String,
    after: String,
    written: String,
}

impl Pointed {
    /// Whether the next pick takes the place of this one: nothing was typed since, and no other text is selected.
    fn goes_on(&self, field: &str, text: &str, caret: Option<(u32, u32)>) -> bool {
        let place = self.place();
        self.field == field && self.written == text && caret.is_none_or(|(from, to)| from == to || place.0 <= from && to <= place.1)
    }

    /// A pick into `text`, whose selection is `caret` in UTF-16 units. A pick after another without typing between them
    /// takes its place, unless the person has selected something else for it to replace.
    fn begin(last: Option<Self>, field: &str, picks: Picks, text: &str, caret: Option<(u32, u32)>) -> Self {
        if let Some(last) = last.filter(|last| last.goes_on(field, text, caret)) {
            return last;
        }
        let around = caret.and_then(|(from, to)| {
            let units: Vec<u16> = text.encode_utf16().collect();
            let part = |range: std::ops::Range<usize>| units.get(range).map(String::from_utf16_lossy);
            Some((part(0..from as usize)?, part(to as usize..units.len())?))
        });
        // A formula that is a single reference gets another one, and one with more in it takes it at the caret.
        let single = text.trim_start_matches('=').chars().all(|letter| letter.is_alphanumeric() || "$:!'. _,".contains(letter));
        let open = |before: &str| before.trim_end().ends_with(['=', '+', '-', '*', '/', '^', '&', '<', '>', '(', ',', ';', ':', '{']);
        // Right after the equal sign only selected text gives way, and the rest of the formula stays.
        let selects = caret.is_some_and(|(from, to)| from < to);
        let fits = |before: &str| {
            if picks == Picks::Argument {
                return !text.trim().is_empty() && (open(before) || !single);
            }
            // After a comma another one is asked for. The RefEdit of a workbook's form takes the pick alone, as in Excel.
            picks != Picks::Sheet && before.trim_end().ends_with(',')
                || matches!(picks, Picks::Formula | Picks::Chart) && text.starts_with('=') && !before.is_empty() && (before != "=" && (open(before) || !single) || selects && !single)
        };
        let (before, after) = around.filter(|(before, _)| fits(before)).unwrap_or_else(|| {
            let sign = if matches!(picks, Picks::Reference | Picks::Formula | Picks::Chart) { "=" } else { "" };
            (sign.into(), String::new())
        });
        // The pick names its sheet, so the name that stood before the cells goes.
        let kept = if picks == Picks::Chart { without_sheet(&before).len() } else { before.len() };
        Self { field: field.into(), before: before[..kept].into(), after, written: text.into() }
    }

    /// The text with `reference` in it.
    fn write(&mut self, reference: &str) -> String {
        self.written = format!("{}{reference}{}", self.before, self.after);
        self.written.clone()
    }

    /// Where the last pick stands in it, in UTF-16 units.
    fn place(&self) -> (u32, u32) {
        let count = |text: &str| text.encode_utf16().count() as u32;
        (count(&self.before), count(&self.written) - count(&self.after))
    }

    /// Where `reference` ends in it, in UTF-16 units.
    fn end(&self, reference: &str) -> u32 {
        (self.before.encode_utf16().count() + reference.encode_utf16().count()) as u32
    }
}

/// `text` without the name of a sheet at its end: `=SERIES(Data!` is `=SERIES(`.
fn without_sheet(text: &str) -> &str {
    let Some(named) = text.strip_suffix('!') else { return text };
    let from = match named.strip_suffix('\'') {
        // An apostrophe in a name is written twice.
        Some(name) => {
            let mut from = name.len();
            loop {
                let Some(at) = name[..from].rfind('\'') else { return text };
                if !name[..at].ends_with('\'') {
                    break at;
                }
                from = at - 1;
            }
        }
        None => named.rfind(['(', ',', '=']).map_or(0, |at| at + 1),
    };
    &text[..from]
}

/// A cell, or a whole row, column or sheet, as its first and last row and column.
type Spot = (u32, u32, u32, u32);

fn spot(target: &Element) -> Option<Spot> {
    let closest = |selector| target.closest(selector).ok().flatten();
    let grid = closest("[role=grid][aria-label=Worksheet]")?;
    if let Some(cell) = closest("[data-cell]") {
        let (row, column) = parse_address(&cell.get_attribute("data-cell")?)?;
        return Some((row, column, row, column));
    }
    if let Some(heading) = closest("[data-sheet-column]") {
        let (_, column) = parse_address(&format!("{}1", heading.get_attribute("data-sheet-column")?))?;
        return Some((1, column, LAST_ROW, column));
    }
    if closest(".dna-sheet-corner").is_some() {
        return Some((1, 1, LAST_ROW, LAST_COLUMN));
    }
    closest("th[scope=row]").filter(|heading| grid.contains(Some(heading)))?;
    let row = closest("[aria-rowindex]")?.get_attribute("aria-rowindex")?.parse().ok()?;
    Some((row, 1, row, LAST_COLUMN))
}

/// `text` after F4 with this selection, and where the caret stands then. A box for cells has no equal sign.
fn other_anchors(text: &str, from: usize, to: usize) -> Option<(String, u32)> {
    let sign = usize::from(!text.starts_with('='));
    let formula = if sign == 1 { format!("={text}") } else { text.to_owned() };
    let (turned, _, end) = calc_formula_kernel::references::cycle_anchors(&formula, from + sign, to + sign)?;
    Some((turned[sign..].to_owned(), (end - sign) as u32))
}

/// The cell that an arrow key or Home goes to from `(row, column)`.
fn beside(key: &str, (row, column): (u32, u32)) -> Option<(u32, u32)> {
    Some(match key {
        "ArrowUp" => (row.saturating_sub(1).max(1), column),
        "ArrowDown" => ((row + 1).min(LAST_ROW), column),
        "ArrowLeft" => (row, column.saturating_sub(1).max(1)),
        "ArrowRight" => (row, (column + 1).min(LAST_COLUMN)),
        "Home" => (row, 1),
        _ => return None,
    })
}

fn join(a: Spot, b: Spot) -> Spot {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

/// `area` in absolute A1 notation, without its sheet.
fn absolute(Area(first, last): Area) -> String {
    let column = |at: u32| column_letters(at);
    if (first.3, last.3) == (1, LAST_COLUMN) {
        format!("${}:${}", first.2, last.2)
    } else if (first.2, last.2) == (1, LAST_ROW) {
        format!("${}:${}", column(first.3), column(last.3))
    } else if first == last {
        format!("${}${}", column(first.3), first.2)
    } else {
        format!("${}${}:${}${}", column(first.3), first.2, column(last.3), last.2)
    }
}

/// `name` as a formula writes it before a reference. Quotes are always valid, so only a name that plainly needs none
/// goes without.
fn sheet_prefix(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let row_column = |c: char| matches!(c, 'R' | 'C') || c.is_ascii_digit();
    let plain = name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        && parse_address(&upper).is_none()
        && !upper.chars().all(row_column)
        && !matches!(upper.as_str(), "TRUE" | "FALSE");
    if plain { format!("{name}!") } else { format!("'{}'!", name.replace('\'', "''")) }
}

/// The reference as `picks` writes it: an argument of a function moves with its formula, so it has no dollar signs.
fn written(picks: Option<Picks>, areas: &[Area], sheet: Option<&str>) -> String {
    match (picks, areas) {
        (Some(Picks::Argument), [.., area]) => sheet.map_or_else(String::new, sheet_prefix) + &absolute(*area).replace('$', ""),
        _ => reference(areas, sheet),
    }
}

/// The reference text of `areas`, each with its sheet when `sheet` names it.
fn reference(areas: &[Area], sheet: Option<&str>) -> String {
    let sheet = sheet.map_or_else(String::new, sheet_prefix);
    areas.iter().map(|area| format!("{sheet}{}", absolute(*area))).collect::<Vec<_>>().join(",")
}

/// The cells that a text of references names: `$B$2:$C$4`, `Data!A1`, `$1:$3` or `$A:$B`, more than one with commas
/// between them. `own` is the sheet of a reference without one.
pub(crate) fn read(text: &str, sheets: &[(Sheet, String)], own: Sheet) -> Option<Vec<Area>> {
    let text = text.trim();
    let text = text.strip_prefix('=').unwrap_or(text);
    let (mut parts, mut quoted, mut from) = (Vec::new(), false, 0);
    for (at, letter) in text.char_indices() {
        match letter {
            '\'' => quoted = !quoted,
            ',' if !quoted => {
                parts.push(&text[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts.into_iter().map(|part| one(part.trim(), sheets, own)).collect()
}

fn one(text: &str, sheets: &[(Sheet, String)], own: Sheet) -> Option<Area> {
    let (sheet, cells) = match text.rsplit_once('!') {
        Some((name, cells)) => (named(name, sheets)?, cells),
        None => (own, text),
    };
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let (first, last) = cells.split_once(':').unwrap_or((cells, cells));
    if let (Some((r1, c1)), Some((r2, c2))) = (parse_address(first), parse_address(last)) {
        return Some(Area(key(r1.min(r2), c1.min(c2)), key(r1.max(r2), c1.max(c2))));
    }
    cells.contains(':').then_some(())?;
    let row = |text: &str| text.strip_prefix('$').unwrap_or(text).parse().ok().filter(|row| (1..=LAST_ROW).contains(row));
    if let (Some(a), Some(b)) = (row(first), row(last)) {
        return Some(Area(key(a.min(b), 1), key(a.max(b), LAST_COLUMN)));
    }
    let column = |text: &str| {
        let letters = text.strip_prefix('$').unwrap_or(text);
        letters.chars().all(|letter| letter.is_ascii_alphabetic()).then(|| parse_address(&format!("{letters}1")))?.map(|(_, column)| column)
    };
    let (a, b) = (column(first)?, column(last)?);
    Some(Area(key(1, a.min(b)), key(LAST_ROW, a.max(b))))
}

fn named(name: &str, sheets: &[(Sheet, String)]) -> Option<Sheet> {
    let name = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\'')).map_or_else(|| name.to_owned(), |name| name.replace("''", "'"));
    sheets.iter().find(|(_, own)| own.to_lowercase() == name.to_lowercase()).map(|(sheet, _)| *sheet)
}

/// Pointing at cells for a formula of a chart, which the person writes in a field of the page: a click on a cell puts it
/// where the caret waits for one, or in the place of what is selected. Any other click is the page's own.
#[derive(Clone, Copy)]
pub struct FormulaPicks(StoredValue<Option<PickKeys>>);

impl FormulaPicks {
    /// `on`: the field has the focus and holds such a formula. `put` gives the field its text.
    pub fn new(session: Session, field: NodeRef<leptos::html::Textarea>, on: Memo<bool>, put: impl Fn(String) + Copy + 'static) -> Self {
        let keys = StoredValue::new(None);
        Effect::new(move |_| {
            keys.set_value(None);
            if !on.get() {
                return;
            }
            let written = StoredValue::new(None::<String>);
            let text = move || field.get_untracked().map(|field| field.value());
            keys.set_value(Some(start(session, Taker {
                beside: true,
                inside: Box::new(move || field.get_untracked().map(Into::into)),
                takes: Box::new(move || {
                    let text = text()?;
                    let (from, to) = page_caret()?;
                    let before = String::from_utf16_lossy(text.encode_utf16().take(from as usize).collect::<Vec<_>>().as_slice());
                    let waits = from < to || before.trim_end().ends_with(['=', '(', ',']);
                    (text.starts_with('=') && (waits || written.with_value(|written| written.as_ref() == Some(&text))))
                        .then(|| ("chart-formula".to_owned(), Picks::Chart))
                }),
                text: Box::new(move |_| text()),
                caret: Box::new(page_caret),
                put: Box::new(move |_, text, end| {
                    if let Some(field) = field.get_untracked() {
                        field.set_value(&text);
                        let _ = field.set_selection_range(end, end);
                    }
                    written.set_value(Some(text.clone()));
                    put(text);
                }),
                focus: Box::new(move || if let Some(field) = field.get_untracked() { let _ = field.focus(); }),
            })));
        });
        Self(keys)
    }

    /// F4 changes the dollar signs. The other keys stay with the text.
    pub fn key(self, input: &KeyInput) -> bool {
        input.key == "F4" && self.0.get_value().is_some_and(|keys| keys.key(input))
    }
}

/// Ctrl with an arrow key, while the workbook looks for the edge of the data.
#[derive(Clone, PartialEq)]
struct Far {
    edge: DataEdgeFrom,
    /// The text of the box when the key came, and the box.
    place: (String, String),
    from: (u32, u32),
    extends: bool,
    begins: bool,
}

/// The keys of a box that takes cells, as [`start`] gives them.
#[derive(Clone, Copy)]
pub(crate) struct PickKeys(Callback<KeyInput, bool>);

impl PickKeys {
    /// Whether the key was for the pointing: an arrow key goes to the next cell, with Shift it makes the range larger, with
    /// Ctrl it goes to the edge of the data, Ctrl+Page Down and Ctrl+Page Up show another sheet, F4 changes the dollar signs, and F2 gives the arrow keys to the text and takes them back.
    pub(crate) fn key(self, input: &KeyInput) -> bool {
        self.0.run(input.clone())
    }
}

/// Pick for the boxes of `taker` until the owner that called this goes away.
pub(crate) fn start(session: Session, taker: Taker) -> PickKeys {
    let pick = session.local::<RangePick>();
    let bar = session.local::<FormulaBar>();
    pick.areas.set(Some(Vec::new()));
    let turn = pick.turn.get_value() + 1;
    pick.turn.set_value(turn);
    let taker = StoredValue::new_local(taker);
    let takes = move || taker.with_value(|taker| (taker.takes)());
    let pointed = StoredValue::new(None::<Pointed>);
    let write = move |reference: String, begins: bool| {
        let Some((field, picks)) = takes() else { return };
        let Some(text) = taker.with_value(|taker| (taker.text)(&field)) else { return };
        let mut now = match pointed.get_value() {
            Some(last) if !begins && last.field == field => last,
            last => Pointed::begin(last, &field, picks, &text, taker.with_value(|taker| (taker.caret)())),
        };
        let text = now.write(&reference);
        let end = now.end(&reference);
        pointed.set_value(Some(now));
        taker.with_value(|taker| (taker.put)(&field, text, end));
    };
    let anchor = StoredValue::new(None::<Spot>);
    let shown = move || bar.point_sheet().or_else(|| session.active_sheet());
    let set = move |spot: Spot, add: bool, begins: bool| {
        let Some(Sheet(slot, generation)) = untrack(shown) else { return };
        let spot = takes().map_or(spot, |(_, picks)| picks.widened(spot));
        let area = Area(Key(slot, generation, spot.0, spot.1), Key(slot, generation, spot.2, spot.3));
        let mut areas = pick.areas.get_untracked().unwrap_or_default();
        // One reference names one sheet.
        if !add || areas.last().is_some_and(|last| (last.0.0, last.0.1) != (slot, generation)) {
            areas.clear();
        }
        areas.push(area);
        let sheet = Sheet(slot, generation);
        let named = takes().is_some_and(|(_, picks)| matches!(picks, Picks::Sheet | Picks::Chart));
        let name = (named || untrack(|| session.active_sheet()) != Some(sheet))
            .then(|| untrack(|| session.summary())?.sheets.into_iter().find(|entry| entry.sheet == sheet).map(|entry| entry.name))
            .flatten();
        write(written(takes().map(|(_, picks)| picks), &areas, name.as_deref()), begins);
        pick.areas.set(Some(areas));
    };
    // Where the arrow keys are, in the box and with the text that it had then.
    let corner = StoredValue::new(None::<(u32, u32)>);
    // F2 gave the arrow keys to the text of this box.
    let edits = StoredValue::new(None::<String>);
    // An arrow key came from the first cell to the next one.
    let go = move |from: (u32, u32), next: (u32, u32), extends: bool, begins: bool| {
        let first = if extends { from } else { next };
        anchor.set_value(Some((first.0, first.1, first.0, first.1)));
        corner.set_value(Some(next));
        set(join((first.0, first.1, first.0, first.1), (next.0, next.1, next.0, next.1)), false, begins);
        if let Some(Sheet(slot, generation)) = untrack(shown) {
            pick.reached.set(Some(Key(slot, generation, next.0, next.1)));
        }
    };
    // With Ctrl it goes to the edge of the data, which the workbook knows. Typing before the answer comes drops it.
    let far = RwSignal::new(None::<Far>);
    let edges = session.following::<DataEdgeFrom>();
    Effect::new(move |_| {
        let Some(asked) = far.get() else {
            edges.at(None);
            return;
        };
        let answer = match edges.at(Some(asked.edge.clone())) {
            answer @ (Live::Ready(_) | Live::Refused(_)) => answer,
            _ => return,
        };
        far.set(None);
        let now = untrack(takes).and_then(|(field, _)| Some((taker.with_value(|taker| (taker.text)(&field))?, field)));
        if now.as_ref() != Some(&asked.place) || untrack(shown) != Some(Sheet(asked.edge.at.0, asked.edge.at.1)) {
            return;
        }
        match answer {
            Live::Ready(answer) if answer.coverage == Coverage::Complete => {
                go(asked.from, (answer.body.2, answer.body.3), asked.extends, asked.begins);
            }
            Live::Refused(why) => session.refuse(why),
            _ => {}
        }
    });
    let keys = PickKeys(Callback::new(move |input: KeyInput| {
        if input.alt || input.meta || input.composing {
            return false;
        }
        let Some((field, picks)) = takes() else { return false };
        if input.ctrl {
            let sheets = match input.key.as_str() {
                "PageDown" | "PageUp" if !input.shift => untrack(|| session.summary()).map(|summary| summary.sheets),
                "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" => None,
                _ => return false,
            };
            // The next sheet shows and the text stays, until a cell there is picked.
            if let Some(sheets) = sheets {
                let open: Vec<_> = sheets.iter().filter(|entry| entry.visible && entry.worksheet).map(|entry| entry.sheet).collect();
                let at = untrack(shown).and_then(|sheet| open.iter().position(|other| *other == sheet));
                let next = at.and_then(|at| if input.key == "PageDown" { open.get(at + 1) } else { open.get(at.checked_sub(1)?) });
                if let Some(next) = next {
                    anchor.set_value(None);
                    corner.set_value(None);
                    let away = untrack(|| session.active_sheet()) != Some(*next);
                    bar.show_point_sheet(away.then_some(*next), None);
                }
                return true;
            }
        }
        // There F4 presses the button, and after F2 the arrow keys still point.
        if picks == Picks::Sheet && matches!(input.key.as_str(), "F2" | "F4") {
            return false;
        }
        let editing = edits.with_value(|edits| edits.as_ref() == Some(&field));
        match input.key.as_str() {
            "F2" => {
                edits.set_value((!editing).then_some(field));
                true
            }
            "F4" => {
                let text = taker.with_value(|taker| (taker.text)(&field));
                // All of what was just picked changes, and in typed or selected text the address at the caret.
                let caret = taker.with_value(|taker| (taker.caret)());
                let picked = pointed.with_value(|last| last.as_ref().filter(|last| text.as_ref().is_some_and(|text| last.goes_on(&field, text, caret))).map(Pointed::place));
                let caret = picked.or(caret);
                let turned = text.zip(caret).and_then(|(text, (from, to))| other_anchors(&text, from as usize, to as usize));
                if let Some((text, end)) = turned {
                    // The next pick still takes its place.
                    pointed.update_value(|last| if let Some(last) = last.as_mut().filter(|_| picked.is_some()) { last.written.clone_from(&text) });
                    taker.with_value(|taker| (taker.put)(&field, text, end));
                }
                true
            }
            key => {
                if editing {
                    return false;
                }
                // It goes on from the last pick while nothing was typed or selected, or else from the active cell.
                let (text, caret) = taker.with_value(|taker| ((taker.text)(&field), (taker.caret)()));
                let goes_on = pointed.with_value(|last| last.as_ref().zip(text.as_ref()).is_some_and(|(last, text)| last.goes_on(&field, text, caret)));
                let own = untrack(|| session.active()).map(|at| (at.2, at.3));
                let from = anchor.get_value().map(|spot| (spot.0, spot.1)).filter(|_| goes_on).or(own);
                let Some(from) = from else { return false };
                let extends = input.shift;
                let at = if extends && goes_on { corner.get_value().unwrap_or(from) } else { from };
                let Some(next) = beside(key, at) else { return false };
                if input.ctrl {
                    let direction = match key {
                        "ArrowUp" => Direction::Up,
                        "ArrowDown" => Direction::Down,
                        "ArrowLeft" => Direction::Left,
                        _ => Direction::Right,
                    };
                    let (Some(Sheet(slot, generation)), Some(text)) = (untrack(shown), text) else { return false };
                    let edge = DataEdgeFrom { at: Key(slot, generation, at.0, at.1), direction };
                    far.set(Some(Far { edge, place: (text, field), from, extends, begins: !goes_on }));
                    return true;
                }
                go(from, next, extends, !goes_on);
                true
            }
        }
    }));
    let listener = move |event: Event| {
        let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        let Some(shown_in) = taker.with_value(|taker| (taker.inside)()) else { return };
        let kind = event.type_();
        if kind == "pointerup" || kind == "pointercancel" {
            pick.held.set(false);
            return;
        }
        // A message box over the question has its own mouse and keys.
        let Some(target) = target.filter(|target| {
            !shown_in.contains(Some(target)) && target.closest(".dna-sheet-scrollbar, dialog:modal").ok().flatten().is_none()
        }) else {
            return;
        };
        if taker.with_value(|taker| taker.beside)
            && (takes().is_none() || kind == "focusin" || kind == "keydown" || kind != "pointermove" && spot(&target).is_none() && target.closest("[data-sheet-tab]").ok().flatten().is_none())
        {
            return;
        }
        event.stop_propagation();
        match kind.as_str() {
            "focusin" => {
                taker.with_value(|taker| (taker.focus)());
            }
            "pointermove" => {
                let Some(event) = event.dyn_ref::<PointerEvent>() else { return };
                if !pick.held.get_untracked() || event.buttons() & 1 == 0 {
                    return;
                }
                pick.mouse.set((event.client_x(), event.client_y()));
                // A touch keeps its first target, so ask what is under the pointer.
                let under = document().element_from_point(event.client_x() as f32, event.client_y() as f32);
                if let (Some(from), Some(to)) = (anchor.get_value(), under.as_ref().and_then(spot)) {
                    let area = takes().map_or(join(from, to), |(_, picks)| picks.widened(join(from, to)));
                    let last = pick.areas.with_untracked(|areas| areas.as_ref()?.last().copied());
                    if last.is_none_or(|last| (last.0.2, last.0.3, last.1.2, last.1.3) != area) {
                        pick.areas.update(|areas| { areas.as_mut().map(Vec::pop); });
                        set(area, true, false);
                    }
                }
            }
            "pointerdown" => {
                let Some(pointer) = event.dyn_ref::<PointerEvent>().filter(|event| event.button() == 0) else { return };
                let Some(at) = spot(&target) else { return };
                event.prevent_default();
                if takes().is_none() {
                    return;
                }
                pick.held.set(true);
                corner.set_value(None);
                match anchor.get_value().filter(|_| pointer.shift_key()) {
                    Some(from) => set(join(from, at), false, false),
                    None => {
                        anchor.set_value(Some(at));
                        // An argument is one reference: Ctrl gives it another one.
                        let add = (pointer.ctrl_key() || pointer.meta_key()) && takes().is_none_or(|(_, picks)| picks != Picks::Argument);
                        set(at, add, !add);
                    }
                }
            }
            "click" => {
                event.prevent_default();
                let tab = target.closest("[data-sheet-tab]").ok().flatten().and_then(|tab| {
                    let id = tab.get_attribute("data-sheet-tab")?;
                    untrack(|| session.summary())?.sheets.into_iter()
                        .find(|entry| entry.worksheet && format!("{}:{}", entry.sheet.0, entry.sheet.1) == id)
                });
                if let Some(entry) = tab.filter(|_| takes().is_some()) {
                    anchor.set_value(None);
                    pick.areas.set(Some(Vec::new()));
                    write(sheet_prefix(&entry.name), true);
                    let away = untrack(|| session.active_sheet()) != Some(entry.sheet);
                    bar.show_point_sheet(away.then_some(entry.sheet), None);
                }
            }
            // The scroll bar of the worksheet still takes the mouse.
            "mousedown" if spot(&target).is_none() && target.closest("button").ok().flatten().is_none() => {}
            _ => event.prevent_default(),
        }
    };
    let listener = Rc::new(Closure::<dyn Fn(Event)>::new(listener));
    const EVENTS: [&str; 10] = [
        "pointerdown", "pointermove", "pointerup", "pointercancel", "mousedown", "click", "dblclick", "contextmenu",
        "keydown", "focusin",
    ];
    let page = document();
    for name in EVENTS {
        let _ = page.add_event_listener_with_callback_and_bool(name, (*listener).as_ref().unchecked_ref(), true);
    }
    let listener = StoredValue::new_local(listener);
    on_cleanup(move || {
        if let Some(listener) = listener.try_get_value() {
            for name in EVENTS {
                let _ = document().remove_event_listener_with_callback_and_bool(name, (*listener).as_ref().unchecked_ref(), true);
            }
        }
        if pick.turn.try_get_value() != Some(turn) {
            return;
        }
        pick.areas.try_set(None);
        pick.held.try_set(false);
        pick.reached.try_set(None);
        bar.show_point_sheet(None, None);
    });
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pick_is_spelled_as_excel_spells_it() {
        let area = |top, left, bottom, right| Area(Key(0, 0, top, left), Key(0, 0, bottom, right));
        assert_eq!(reference(&[area(2, 2, 2, 2)], None), "$B$2");
        assert_eq!(reference(&[area(2, 2, 4, 3), area(7, 1, 7, 1)], None), "$B$2:$C$4,$A$7");
        assert_eq!(reference(&[area(1, 2, LAST_ROW, 3)], None), "$B:$C");
        assert_eq!(reference(&[area(3, 1, 5, LAST_COLUMN)], Some("Ann's data")), "'Ann''s data'!$3:$5");
        assert_eq!(["Two", "R1", "RC", "AB12", "True", "2025", "Q1 data", "Año"].map(sheet_prefix),
            ["Two!", "'R1'!", "'RC'!", "'AB12'!", "'True'!", "'2025'!", "'Q1 data'!", "Año!"]);
        assert_eq!(join((5, 5, 5, 5), (2, 7, 2, 7)), (2, 5, 5, 7));
        let kept = ["=SERIES(Data!", "=SERIES(A!$A$1,'Ann''s, too'!", "='It''s'!", "=Data!", "=SERIES(", "=!"].map(without_sheet);
        assert_eq!(kept, ["=SERIES(", "=SERIES(A!$A$1,", "=", "=", "=SERIES(", "="]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_p1ef1_18__a_box_that_names_cells_is_read_on_the_sheet_it_names() {
        let sheets = [(Sheet(0, 1), "Data".to_owned()), (Sheet(1, 1), "Ann's, too".to_owned())];
        let area = |sheet: u32, top, left, bottom, right| Area(Key(sheet, 1, top, left), Key(sheet, 1, bottom, right));
        let read = |text| read(text, &sheets, Sheet(0, 1));
        assert_eq!(read("=$C$4:$B$2"), Some(vec![area(0, 2, 2, 4, 3)]));
        assert_eq!(read(" 'Ann''s, too'!$A$1,data!B2 "), Some(vec![area(1, 1, 1, 1, 1), area(0, 2, 2, 2, 2)]));
        assert_eq!(read("$3:$1"), Some(vec![area(0, 1, 1, 3, LAST_COLUMN)]));
        assert_eq!(read("$A:C"), Some(vec![area(0, 1, 1, LAST_ROW, 3)]));
        assert_eq!([read("Missing!A1"), read("=A1+B2"), read("5"), read("")], [None, None, None, None]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_p1ef1_18__a_pick_takes_the_place_of_the_one_before_or_stands_in_the_formula() {
        let begin = |last, picks, text: &str, caret| Pointed::begin(last, "box", picks, text, caret);
        // A box for cells holds only the last pick.
        let mut plain = begin(None, Picks::Cells, "$A$1", Some((4, 4)));
        assert_eq!(plain.write("$B$2"), "$B$2");
        let mut signed = begin(None, Picks::Reference, "=$A$1", None);
        assert_eq!((signed.write("$B$2:$C$3"), signed.write("$B$2:$C$4")), ("=$B$2:$C$3".into(), "=$B$2:$C$4".into()));
        // In a formula it stands at the caret, and the next one takes its place while nothing was typed.
        let mut formula = begin(None, Picks::Formula, "=SUM(,2)", Some((5, 5)));
        assert_eq!(formula.write("$B$2"), "=SUM($B$2,2)");
        let mut next = begin(Some(formula), Picks::Formula, "=SUM($B$2,2)", Some((9, 9)));
        assert_eq!(next.write("$C$3"), "=SUM($C$3,2)");
        let mut typed = begin(Some(next), Picks::Formula, "=SUM($C$3,2)*", Some((13, 13)));
        assert_eq!(typed.write("Data!$A$1"), "=SUM($C$3,2)*Data!$A$1");
        // After a comma every box takes one more.
        assert_eq!(begin(None, Picks::Cells, "$B$5,", Some((5, 5))).write("$E$5"), "$B$5,$E$5");
        assert_eq!(begin(None, Picks::Sheet, "Data!$E$7,", Some((10, 10))).write("Data!$B$2"), "Data!$B$2");
        for (text, caret) in [("", (0, 0)), ("5", (1, 1)), ("Red,Green", (0, 9)), ("='My data'!$A$1", (15, 15)), ("=A1>5", (0, 5))] {
            assert_eq!(begin(None, Picks::Formula, text, Some(caret)).write("$B$2"), "=$B$2", "{text}");
        }
        // An argument of a function has no equal sign and moves with its formula.
        let area = Area(Key(0, 0, 2, 2), Key(0, 0, 4, 2));
        assert_eq!(written(Some(Picks::Argument), &[area], Some("My data")), "'My data'!B2:B4");
        for (text, caret, wants) in [("", 0, "B2"), ("A1:A5", 5, "B2"), ("A1*", 3, "A1*B2"), ("A1*2", 0, "B2A1*2"), ("SUM(,2)", 4, "SUM(B2,2)")] {
            assert_eq!(begin(None, Picks::Argument, text, Some((caret, caret))).write("B2"), wants, "{text}");
        }
    }

    /// What is highlighted after a pick is what the next one replaces (second-selection of the reviewer's findings).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pick_replaces_the_selected_text_and_not_the_pick_before() {
        let begin = |last, picks, text: &str, from, to| Pointed::begin(last, "box", picks, text, Some((from, to)));
        let after_d1 = || {
            let mut first = begin(None, Picks::Argument, "A1+B1", 3, 5);
            assert_eq!(first.write("D1"), "A1+D1");
            Some(first)
        };
        for (from, to, wants) in [
            (0, 2, "C1+D1"), (0, 5, "C1"), (0, 4, "C11"),
            // The caret alone, and the last pick or a part of it, leave the place where it was.
            (5, 5, "A1+C1"), (1, 1, "A1+C1"), (3, 5, "A1+C1"), (3, 4, "A1+C1"),
        ] {
            assert_eq!(begin(after_d1(), Picks::Argument, "A1+D1", from, to).write("C1"), wants, "{from} to {to}");
        }
        // The pick after that takes the new place.
        let mut second = begin(after_d1(), Picks::Argument, "A1+D1", 0, 2);
        let text = second.write("C1");
        assert_eq!(begin(Some(second), Picks::Argument, &text, 2, 2).write("E1:E9"), "E1:E9+D1");
        // A chart's formula and that of a rule.
        let mut values = begin(None, Picks::Chart, "=SERIES(,Data!$A$2:$A$3,Data!$B$2:$B$3,1)", 24, 38);
        let text = values.write("Data!$D$2:$D$3");
        assert_eq!(text, "=SERIES(,Data!$A$2:$A$3,Data!$D$2:$D$3,1)");
        for from in [9, 14] {
            let mut categories = begin(Some(values.clone()), Picks::Chart, &text, from, 23);
            assert_eq!(categories.write("Data!$C$2:$C$3"), "=SERIES(,Data!$C$2:$C$3,Data!$D$2:$D$3,1)", "{from}");
        }
        let mut rule = begin(None, Picks::Formula, "=A1>B1", 4, 6);
        let text = rule.write("$D$1");
        assert_eq!(begin(Some(rule), Picks::Formula, &text, 1, 3).write("$C$1"), "=$C$1>$D$1");
        assert_eq!(begin(None, Picks::Formula, "=A1>B1", 1, 3).write("$C$1"), "=$C$1>B1");
        assert_eq!(begin(None, Picks::Formula, "=A1>B1", 1, 1).write("$C$1"), "=$C$1");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_p1ef1__the_arrow_keys_stay_on_the_sheet() {
        assert_eq!((beside("ArrowDown", (1, 1)), beside("ArrowRight", (2, 1))), (Some((2, 1)), Some((2, 2))));
        assert_eq!((beside("ArrowUp", (1, 3)), beside("ArrowRight", (1, LAST_COLUMN))), (Some((1, 3)), Some((1, LAST_COLUMN))));
        assert_eq!(beside("Home", (4, 3)), Some((4, 1)));
        // F4 in a box without an equal sign.
        let turn = |text: &str| other_anchors(text, text.len(), text.len()).unwrap();
        assert_eq!(["$B$5", "B$5", "$B5", "B5"].map(turn), ["B$5", "$B5", "B5", "$B$5"].map(|text| (text.to_owned(), text.len() as u32)));
        assert_eq!(turn("=2*$B$5"), ("=2*B$5".to_owned(), 6));
        // Right after a pick all of it changes.
        let mut last = Pointed::begin(None, "box", Picks::Reference, "", None);
        let text = last.write("$A$1:$B$3");
        assert_eq!(last.place(), (1, 10));
        assert_eq!(other_anchors(&text, 1, 10), Some(("=A$1:B$3".to_owned(), 8)));
    }
}
