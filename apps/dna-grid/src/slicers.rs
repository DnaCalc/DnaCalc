//! The slicers of tables and PivotTables on the sheet (dc-p1ef1.11, .17): the frame with its header, and over it the buttons that filter.

use calc_skin::grid::Sheet;
use calc_skin::{Batch, Change, ModelChange, SlicerItemLook, SlicerObject};
use dna_formula_ui::style::css;
use dna_kit::Session;
use leptos::ev::MouseEvent;
use leptos::html::Div;
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// The height of the header in pixels at 100%, the space around the buttons, under the header and between two buttons, as
/// Excel 16.0.20625 has them.
const HEADER: f64 = 30.0;
const EDGE: f64 = 9.0;
const UNDER: f64 = 4.0;
const GAP: f64 = 3.0;
const EMU_PER_PIXEL: f64 = 9_525.0;

/// What a slicer keeps between two pictures of it, by its sheet and its name.
#[derive(Clone, Copy)]
pub(super) struct Slicers {
    /// Those where every click adds an item to the choice or takes it away.
    several: RwSignal<BTreeSet<(Sheet, String)>>,
    scrolled: StoredValue<BTreeMap<(Sheet, String), i32>>,
}

impl Default for Slicers {
    fn default() -> Self {
        Self { several: RwSignal::new(BTreeSet::new()), scrolled: StoredValue::new(BTreeMap::new()) }
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn caption_of(label: &str, blank: bool) -> &str {
    if blank { "(blank)" } else { label }
}

fn item_look(slicer: &SlicerObject, chosen: bool, has_data: bool) -> &SlicerItemLook {
    &slicer.look.items[match (chosen, has_data) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (false, false) => 3,
    }]
}

fn item_style(look: &SlicerItemLook, height: f64, scale: f64) -> String {
    let fill = match &look.fill_to {
        Some(to) => format!("linear-gradient(#{},#{to})", look.fill),
        None => format!("#{}", look.fill),
    };
    format!(
        "box-sizing:border-box;height:{height}px;padding:0 {}px;border:1px solid #{};background:{fill};color:#{};text-align:left;\
         overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font:{}px/{}px Calibri,Carlito,sans-serif;border-radius:{}px;margin:0",
        8.0 * scale, look.border, look.text, 14.667 * scale, (height - 2.0).max(1.0), 3.0 * scale,
    )
}

fn list_style(slicer: &SlicerObject, scale: f64) -> String {
    let top = if slicer.caption.is_some() { HEADER + UNDER } else { EDGE };
    format!(
        "position:absolute;left:{0}px;right:{0}px;top:{1}px;bottom:{0}px;display:grid;align-content:start;gap:{2}px;\
         grid-template-columns:repeat({3},minmax(0,1fr))",
        EDGE * scale, top * scale, GAP * scale, slicer.columns.max(1),
    )
}

fn button_height(slicer: &SlicerObject, scale: f64) -> f64 {
    f64::from(slicer.row_height) / EMU_PER_PIXEL * scale
}

/// The frame with the header; `printed` with the buttons too, as many as there is room for.
pub(super) fn markup(slicer: &SlicerObject, scale: f64, printed: bool) -> String {
    let look = &slicer.look;
    let mut out = format!(
        "<div style=\"position:absolute;inset:0;overflow:hidden\"><div style=\"position:absolute;inset:0;box-sizing:border-box;background:#fff;\
         border:1px solid #{}\"></div>",
        look.border,
    );
    if let Some(caption) = &slicer.caption {
        out += &format!(
            "<div style=\"position:absolute;left:{0}px;right:{0}px;top:0;height:{1}px;box-sizing:border-box;border-bottom:1px solid #{2};\
             color:#{3};text-align:left;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;padding-right:{4}px;\
             font:bold {5}px/{1}px Calibri,Carlito,sans-serif\">{6}</div>",
            EDGE * scale, HEADER * scale, look.header_line, look.header_text,
            if printed { 0.0 } else { 54.0 * scale }, 14.667 * scale, escaped(caption),
        );
    }
    if printed {
        let height = button_height(slicer, scale);
        out += &format!("<div style=\"{};overflow:hidden\">", list_style(slicer, scale));
        for item in &slicer.items {
            out += &format!(
                "<div style=\"{}\">{}</div>",
                item_style(item_look(slicer, item.chosen, item.has_data), height, scale), escaped(caption_of(&item.label, item.value.is_none())),
            );
        }
        out += "</div>";
    } else if let Some(reason) = &slicer.reason {
        out += &format!("<div style=\"position:absolute;left:{0}px;right:{0}px;top:{1}px;white-space:normal;font-size:{2}px;line-height:1.3;color:#666\">{3}</div>",
            EDGE * scale, (HEADER + UNDER) * scale, 12.0 * scale, escaped(reason));
    }
    out + "</div>"
}

/// Let only these items through, by their places in the list. All of them, or none, clears the filter.
fn choose(session: Session, sheet: Sheet, id: u32, slicer: &SlicerObject, chosen: &[bool]) {
    let Some(stamp) = session.stamp() else { return };
    let clear = chosen.iter().all(|chosen| *chosen) || !chosen.iter().any(|chosen| *chosen);
    if clear && !slicer.filtered {
        return;
    }
    let submit = move |change| session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(if clear { "Clear Filter" } else { "Slicer" }.into()),
        changes: vec![Change::Model(change)],
    });
    let Some(at) = slicer.header else {
        let items = slicer.items.iter().zip(chosen).filter(|(_, chosen)| **chosen && !clear).filter_map(|(item, _)| item.item).collect();
        submit(ModelChange::ChooseSlicerItems { sheet, slicer: id, items });
        return;
    };
    let mut values = Vec::new();
    let mut blank = false;
    for item in slicer.items.iter().zip(chosen).filter_map(|(item, chosen)| chosen.then_some(item)) {
        match &item.value {
            Some(value) => values.push(value.clone()),
            None => blank = true,
        }
    }
    if clear {
        (values, blank) = (Vec::new(), false);
    }
    submit(ModelChange::SetColumnFilter { at, values, blank, clear });
}

/// The buttons of `slicer` over its frame, at `place` in its pane: left, top, width and height.
pub(super) fn buttons(
    session: Session, (sheet, id, name): (Sheet, u32, &str), slicer: &SlicerObject, scale: f64,
    place: impl Fn() -> [f64; 4] + Clone + Send + Sync + 'static, menu: impl Fn(MouseEvent) + 'static,
) -> AnyView {
    let kept = session.mounted::<Slicers>();
    let key = (sheet, name.to_owned());
    let several = {
        let key = key.clone();
        Signal::derive(move || kept.several.with(|held| held.contains(&key)))
    };
    let height = button_height(slicer, scale);
    let now: Vec<bool> = slicer.items.iter().map(|item| item.chosen).collect();
    let whole = StoredValue::new(slicer.clone());
    let items = slicer.items.iter().enumerate().map(|(index, item)| {
        let now = now.clone();
        let caption = caption_of(&item.label, item.value.is_none()).to_owned();
        view! {
            <button type="button" class="dna-slicer-item" data-slicer-item=caption.clone() title=caption.clone()
                aria-pressed=item.chosen.to_string() data-has-data=item.has_data.to_string()
                use:css=item_style(item_look(slicer, item.chosen, item.has_data), height, scale)
                on:click=move |event: MouseEvent| {
                    let mut chosen = now.clone();
                    if event.ctrl_key() || event.meta_key() || several.get_untracked() {
                        chosen[index] = !chosen[index];
                    } else {
                        chosen.fill(false);
                        chosen[index] = true;
                    }
                    if chosen != now {
                        whole.with_value(|slicer| choose(session, sheet, id, slicer, &chosen));
                    }
                }>
                {caption.clone()}
            </button>
        }
    }).collect_view();
    let list = NodeRef::<Div>::new();
    let (scroll_key, restore_key) = (key.clone(), key.clone());
    list.on_load(move |list| {
        let from = kept.scrolled.with_value(|held| held.get(&restore_key).copied()).unwrap_or(0);
        if from > 0 {
            // The list has its height once it stands in the page.
            request_animation_frame(move || list.set_scroll_top(from));
        }
    });
    let filtered = slicer.filtered;
    let heads = slicer.caption.is_some().then(|| {
        let size = 24.0 * scale;
        let icon = move |right: f64| format!("right:{}px;top:{}px;width:{size}px;height:{size}px", right * scale, 3.0 * scale);
        view! {
            <button type="button" class="dna-slicer-tool" title="Multi-Select" aria-label="Multi-Select" data-slicer-several=""
                aria-pressed=move || several.get().to_string() use:css=icon(39.0)
                on:click=move |_| kept.several.update(|held| if !held.remove(&key) { held.insert(key.clone()); })>
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1 3l1.5 1.5L5 2M1 8l1.5 1.500L5 7M1 13l1.500 1.500L5 12M7 3.500h8M7 8.500h8M7 13.500h8"/></svg>
            </button>
            <button type="button" class="dna-slicer-tool" title="Clear Filter" aria-label="Clear Filter" data-slicer-clear=""
                disabled=!filtered use:css=icon(8.0)
                on:click=move |_| whole.with_value(|slicer| choose(session, sheet, id, slicer, &vec![true; slicer.items.len()]))>
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1.5 2h13L9.500 7.500v6L6.500 11.500v-4z"/><path class="dna-slicer-cross" d="M10 9.500l5 5M15 9.500l-5 5"/></svg>
            </button>
        }
    });
    let at = move |side: usize| { let place = place.clone(); move || super::objects::pixels(place()[side]) };
    view! {
        <div class="dna-slicer" role="group" aria-label=slicer.caption.clone().unwrap_or_else(|| name.to_owned()) data-slicer=name.to_owned()
            style:left=at(0) style:top=at(1) style:width=at(2) style:height=at(3) on:contextmenu=menu
            on:keydown=move |event| if matches!(event.key().as_str(), "Enter" | " ") { event.stop_propagation(); }>
            {heads}
            <div class="dna-slicer-list" node_ref=list use:css=list_style(slicer, scale)
                on:scroll=move |_| if let Some(list) = list.get_untracked() {
                    kept.scrolled.update_value(|held| { held.insert(scroll_key.clone(), list.scroll_top()); });
                }>
                {items}
            </div>
        </div>
    }.into_any()
}
