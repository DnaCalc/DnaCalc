//! The widths of the drawn columns, as the page's own style rules.
//!
//! The worksheet's elements take their places from its geometry alone: a row has the height, and a cell the width, that
//! the layout gives it, whatever stands in it. The browser's table layout let a cell's content make its row taller than
//! the selection, the picture and the scroll bars took it for.

use leptos::prelude::*;
use leptos::wasm_bindgen::JsValue;
use leptos::web_sys::CssStyleSheet;
use std::cell::Cell;
use std::fmt::Write as _;

/// The class of a cell in `column`. The row headings are column 0.
pub(super) fn class(column: u32) -> String {
    format!("dna-c{column} ")
}

/// The rules for a grid of the class `grid`, whose columns are `widths` wide.
fn rules(grid: &str, widths: &[(u32, f64)]) -> String {
    widths.iter().fold(String::new(), |mut rules, (column, width)| {
        let _ = write!(rules, ".{grid} .dna-c{column}{{inline-size:{width}px}}");
        rules
    })
}

/// Puts the widths on the page for as long as the present owner lives, and gives the class that a grid takes them by.
/// They are rules of a sheet made here, because the page takes no style from its markup.
pub(super) fn widths(widths: &[(u32, f64)]) -> String {
    thread_local!(static MADE: Cell<u32> = const { Cell::new(0) });
    let grid = format!("dna-columns-{}", MADE.replace(MADE.get().wrapping_add(1)));
    let sheet = CssStyleSheet::new().ok().filter(|sheet| sheet.replace_sync(&rules(&grid, widths)).is_ok());
    if let Some(sheet) = sheet {
        adopt(|sheets| { sheets.push(&sheet); });
        let sheet = StoredValue::new_local(sheet);
        on_cleanup(move || {
            sheet.try_with_value(|sheet| adopt(|sheets| {
                *sheets = sheets.filter(&mut |other, _, _| !js_sys::Object::is(&other, sheet));
            }));
        });
    }
    grid
}

fn adopt(change: impl FnOnce(&mut js_sys::Array)) {
    let (document, name) = (document(), JsValue::from_str("adoptedStyleSheets"));
    let Ok(now) = js_sys::Reflect::get(&document, &name) else { return };
    let mut sheets = js_sys::Array::from(&now);
    change(&mut sheets);
    let _ = js_sys::Reflect::set(&document, &name, &sheets);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_every_column_has_its_own_width() {
        assert_eq!(rules("g", &[(0, 26.), (3, 64.5)]), ".g .dna-c0{inline-size:26px}.g .dna-c3{inline-size:64.5px}");
        assert_eq!(class(3).trim(), "dna-c3");
    }
}
