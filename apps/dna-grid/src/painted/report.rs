//! What a check in the browser asks the picture: `dnacalcGrid.report()` says where everything was drawn, as JSON in the
//! page's pixels, and `dnacalcGrid.redraw()` draws the whole picture anew from the sheet. After anything a person does,
//! the picture has to be the one that a redraw gives.

use super::{Block, Desk, Pane};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use leptos::web_sys::Element;
use serde_json::{Value, json};

const NAME: &str = "dnacalcGrid";

/// The rows or columns of a block: number, start and size, from the block's own corner.
pub(super) type Places = Vec<(u32, f64, f64)>;

fn bounds(element: &Element) -> [f64; 4] {
    let bounds = element.get_bounding_client_rect();
    [bounds.x(), bounds.y(), bounds.width(), bounds.height()]
}

pub(super) fn blocks<'a>(blocks: impl Iterator<Item = (&'a (Pane, u32), &'a Block)>) -> Value {
    blocks.map(|((pane, _), block)| {
        let at = bounds(&block.canvas);
        let moved = |places: &Places, by: f64| places.iter().map(|&(number, start, size)| json!([number, start + by, size])).collect::<Vec<_>>();
        json!({ "pane": pane.name(), "bounds": at, "rows": moved(&block.rows, at[1]), "columns": moved(&block.columns, at[0]) })
    }).collect()
}

fn all(grid: &Element, selector: &str) -> Vec<Element> {
    let Ok(found) = grid.query_selector_all(selector) else { return Vec::new() };
    (0..found.length()).filter_map(|at| found.item(at)?.dyn_into().ok()).collect()
}

fn report(desk: Desk) -> Option<Value> {
    let grid = document().query_selector("[data-dnacalc=grid]").ok()??;
    let named = |element: &Element| json!({ "cell": element.get_attribute("data-cell"), "bounds": bounds(element) });
    let editor = all(&grid, ".dna-inline-editor").first().map(|editor| json!({
        "cell": editor.closest("td").ok().flatten().and_then(|cell| cell.get_attribute("data-cell")),
        "bounds": bounds(editor),
        "text": editor.query_selector("textarea").ok().flatten()
            .and_then(|field| field.dyn_into::<leptos::web_sys::HtmlTextAreaElement>().ok()).map(|field| field.value()),
    }));
    let drawn = desk.drawn.try_with_value(|drawn| drawn.as_ref().map(|drawn| drawn()))??;
    Some(json!({
        "bounds": bounds(&grid),
        "scroll": [grid.scroll_left(), grid.scroll_top()],
        "painted": desk.covers.get_untracked(),
        "settled": drawn["complete"] == json!(true) && !desk.waking.get_value() && !desk.moves.with_value(|moves| moves()),
        "zoom": drawn["zoom"],
        "left_out": drawn["editing"],
        "blocks": drawn["blocks"],
        "selection": all(&grid, ".dna-selection-box").iter().map(bounds).collect::<Vec<_>>(),
        "active": all(&grid, "td.dna-active").first().map(named),
        "editor": editor,
    }))
}

/// Puts the two functions on the page, for as long as the present owner lives.
pub(super) fn offer(desk: Desk) {
    let answer = Closure::<dyn Fn() -> JsValue>::new(move || {
        report(desk).and_then(|report| js_sys::JSON::parse(&report.to_string()).ok()).unwrap_or(JsValue::NULL)
    });
    let redraw = Closure::<dyn Fn()>::new(move || desk.redraw());
    let object = js_sys::Object::new();
    for (name, function) in [("report", answer.as_ref()), ("redraw", redraw.as_ref())] {
        let _ = js_sys::Reflect::set(&object, &name.into(), function);
    }
    let _ = js_sys::Reflect::set(&js_sys::global(), &NAME.into(), &object);
    let parts = StoredValue::new_local((object, answer, redraw));
    on_cleanup(move || {
        parts.try_with_value(|(object, ..)| {
            let global = js_sys::global();
            if js_sys::Reflect::get(&global, &NAME.into()).is_ok_and(|now| &now == object.as_ref() as &JsValue) {
                let _ = js_sys::Reflect::delete_property(&global, &NAME.into());
            }
        });
    });
}
