//! Picking cells for a question that is not a cell's draft: `Application.InputBox` (UI_PLAN U3.03, dc-6jmhe).
//!
//! While a pick is on, the pointer over the worksheet writes a reference into the question's field, and a sheet tab
//! shows that sheet without selecting it: the host's selection and the workbook stay as they are. Everything else
//! outside the question takes no input.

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
}

impl Default for RangePick {
    fn default() -> Self {
        Self { areas: RwSignal::new(None) }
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

/// Pick for the question drawn in `dialog` until the owner that called this goes away. `write` gets the reference
/// text of each pick, or the sheet's name alone when a tab is clicked.
pub fn start(session: Session, dialog: NodeRef<leptos::html::Dialog>, write: impl Fn(String) + 'static) {
    let pick = session.local::<RangePick>();
    let bar = session.local::<FormulaBar>();
    pick.areas.set(Some(Vec::new()));
    let write = StoredValue::new_local(write);
    let anchor = StoredValue::new(None::<Spot>);
    let dragging = StoredValue::new(false);
    let shown = move || bar.point_sheet().or_else(|| session.active_sheet());
    let set = move |spot: Spot, add: bool| {
        let Some(Sheet(slot, generation)) = untrack(shown) else { return };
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
        write.with_value(|write| write(reference(&areas, name.as_deref())));
        pick.areas.set(Some(areas));
    };
    let listener = move |event: Event| {
        let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        let Some(shown_in) = dialog.try_get_untracked().flatten().filter(|dialog| dialog.open()) else { return };
        let kind = event.type_();
        if kind == "pointerup" || kind == "pointercancel" {
            dragging.set_value(false);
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
                if let Ok(Some(field)) = shown_in.query_selector("[data-prompt-text]")
                    && let Some(field) = field.dyn_ref::<leptos::web_sys::HtmlElement>()
                {
                    let _ = field.focus();
                }
            }
            "pointermove" => {
                let Some(event) = event.dyn_ref::<PointerEvent>() else { return };
                if !dragging.get_value() || event.buttons() & 1 == 0 {
                    return;
                }
                // A touch keeps its first target, so ask what is under the pointer.
                let under = document().element_from_point(event.client_x() as f32, event.client_y() as f32);
                if let (Some(from), Some(to)) = (anchor.get_value(), under.as_ref().and_then(spot)) {
                    let area = join(from, to);
                    let last = pick.areas.with_untracked(|areas| areas.as_ref()?.last().copied());
                    if last.is_none_or(|last| (last.0.2, last.0.3, last.1.2, last.1.3) != area) {
                        pick.areas.update(|areas| { areas.as_mut().map(Vec::pop); });
                        set(area, true);
                    }
                }
            }
            "pointerdown" => {
                let Some(pointer) = event.dyn_ref::<PointerEvent>().filter(|event| event.button() == 0) else { return };
                let Some(at) = spot(&target) else { return };
                event.prevent_default();
                dragging.set_value(true);
                match anchor.get_value().filter(|_| pointer.shift_key()) {
                    Some(from) => set(join(from, at), false),
                    None => {
                        anchor.set_value(Some(at));
                        set(at, pointer.ctrl_key() || pointer.meta_key());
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
                if let Some(entry) = tab {
                    anchor.set_value(None);
                    pick.areas.set(Some(Vec::new()));
                    write.with_value(|write| write(sheet_prefix(&entry.name)));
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
}
