//! Picking cells for a question that is not a cell's draft: `Application.InputBox` (UI_PLAN U3.03, dc-6jmhe), and the
//! boxes of a dialog that ask for cells (dc-p1ef1.18).
//!
//! While a pick is on, the pointer over the worksheet writes a reference into the question's field, and a sheet tab
//! shows that sheet without selecting it: the host's selection and the workbook stay as they are. Everything else
//! outside the question takes no input.

use crate::dialog::Picks;
use crate::{Session, formula_bar::FormulaBar};
use calc_skin::address::{column_letters, parse_address};
use calc_skin::grid::{Area, Key, Sheet};
use leptos::{
    prelude::*,
    wasm_bindgen::{JsCast, closure::Closure},
    web_sys::{Element, Event, PointerEvent},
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
}

impl Default for RangePick {
    fn default() -> Self {
        Self { areas: RwSignal::new(None), held: RwSignal::new(false) }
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
    /// Whether the mouse is drawing over more than one cell, when a dialog keeps out of its way.
    pub(crate) fn drawing(self) -> bool {
        self.held.get() && self.areas.with(|areas| areas.as_ref().and_then(|areas| areas.last()).is_some_and(|Area(first, last)| first != last))
    }
    /// Outlines what the box says, while the mouse is not over the cells.
    pub(crate) fn outline(self, areas: Vec<Area>) {
        if !self.held.get_untracked() && self.areas.with_untracked(|now| now.as_ref().is_some_and(|now| *now != areas)) {
            self.areas.set(Some(areas));
        }
    }
}

/// The question that takes the cells.
pub(crate) struct Taker {
    /// What the box with the focus takes, or nothing while another control has it.
    pub takes: Box<dyn Fn() -> Option<Picks>>,
    /// Gets the reference text of each pick, or the sheet's name alone when a tab is clicked, and whether it begins
    /// a pick or goes on with the one before.
    pub write: Box<dyn Fn(String, bool)>,
    /// Gives the box the focus again.
    pub focus: Box<dyn Fn()>,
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

/// Pick for the question drawn in `dialog` until the owner that called this goes away.
pub(crate) fn start(session: Session, dialog: NodeRef<leptos::html::Dialog>, taker: Taker) {
    let pick = session.local::<RangePick>();
    let bar = session.local::<FormulaBar>();
    pick.areas.set(Some(Vec::new()));
    let taker = StoredValue::new_local(taker);
    let takes = move || taker.with_value(|taker| (taker.takes)());
    let anchor = StoredValue::new(None::<Spot>);
    let shown = move || bar.point_sheet().or_else(|| session.active_sheet());
    let set = move |spot: Spot, add: bool, begins: bool| {
        let Some(Sheet(slot, generation)) = untrack(shown) else { return };
        let spot = takes().map_or(spot, |picks| picks.widened(spot));
        let area = Area(Key(slot, generation, spot.0, spot.1), Key(slot, generation, spot.2, spot.3));
        let mut areas = pick.areas.get_untracked().unwrap_or_default();
        // One reference names one sheet.
        if !add || areas.last().is_some_and(|last| (last.0.0, last.0.1) != (slot, generation)) {
            areas.clear();
        }
        areas.push(area);
        let sheet = Sheet(slot, generation);
        let name = (untrack(|| session.active_sheet()) != Some(sheet))
            .then(|| untrack(|| session.summary())?.sheets.into_iter().find(|entry| entry.sheet == sheet).map(|entry| entry.name))
            .flatten();
        taker.with_value(|taker| (taker.write)(reference(&areas, name.as_deref()), begins));
        pick.areas.set(Some(areas));
    };
    let listener = move |event: Event| {
        let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        let Some(shown_in) = dialog.try_get_untracked().flatten().filter(|dialog| dialog.open()) else { return };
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
                // A touch keeps its first target, so ask what is under the pointer.
                let under = document().element_from_point(event.client_x() as f32, event.client_y() as f32);
                if let (Some(from), Some(to)) = (anchor.get_value(), under.as_ref().and_then(spot)) {
                    let area = takes().map_or(join(from, to), |picks| picks.widened(join(from, to)));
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
                match anchor.get_value().filter(|_| pointer.shift_key()) {
                    Some(from) => set(join(from, at), false, false),
                    None => {
                        anchor.set_value(Some(at));
                        let add = pointer.ctrl_key() || pointer.meta_key();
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
                    taker.with_value(|taker| (taker.write)(sheet_prefix(&entry.name), true));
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
        pick.areas.try_set(None);
        pick.held.try_set(false);
        bar.show_point_sheet(None, None);
    });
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
}
