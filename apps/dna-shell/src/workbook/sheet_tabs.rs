//! The sheet tabs as a part any layout can place.
//!
//! The chrome mounts them through [`sheet_tabs`], and [`install_blocks`] registers the same function against
//! its descriptor. Renaming, the tab menu and the reference badges stay bound to the session, so the tab a
//! menu was opened on is the tab it acts on wherever the tabs are placed.

use super::{click_tab, select_tab, sheet_rename, sheet_tab_menu, visible_tab};
use calc_skin::grid::Sheet;
use calc_skin::{Batch, Change, ModelChange, SheetSummary};
use dna_forms::{Control, Event, Form, Kind, Place, SheetTab, Value};
use dna_kit::page::blocks::{BlockCommand, BlockFocus, BlockSpec, Cardinality, Region, props};
use dna_kit::{InputMode, Registry, Session, dialogs::protection};
use dna_kit::pane_form::mark;
use leptos::{prelude::*, wasm_bindgen::JsCast};
use serde_json::json;

/// The chrome's stage element, kept with the session so a part outside it can hand the keys back when it
/// closes. It is empty in a layout that has no such element.
#[derive(Clone, Copy)]
pub(super) struct StageNode(pub(super) NodeRef<leptos::html::Main>);

impl Default for StageNode {
    fn default() -> Self {
        Self(NodeRef::new())
    }
}

/// What a layout asks of the tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetTabs {
    /// The New Sheet button after the last tab.
    pub show_add: bool,
    /// The marks on a tab whose sheet an open formula refers to.
    pub badges: bool,
    /// The tab menu, by right-click and by keyboard.
    pub context_menu: bool,
}

impl Default for SheetTabs {
    fn default() -> Self {
        Self { show_add: true, badges: true, context_menu: true }
    }
}

/// Whether Excel writes an inactive tab's name in dark or light on `rgb`. It weighs the plain channel values, not
/// their contrast: this fits all 72 colors measured (dc-e0v7r.2).
fn ink(rgb: &str) -> &'static str {
    let channel = |at: usize| {
        f64::from(rgb.get(at..at + 2).and_then(|part| u8::from_str_radix(part, 16).ok()).unwrap_or(255))
    };
    let luma = 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
    if luma < 128.0 { "light" } else { "dark" }
}

/// The colors of the references of an open formula by their slot, and that of the one being changed.
const REFERENCES: [u32; 5] = [0x1B5F6B, 0x2D6A8A, 0x2E6E5B, 0x4A5D7A, 0x6E4775];
const REFERENCE_NOW: u32 = 0x8A5A00;
/// How high the tabs are, in points.
const HEIGHT: f64 = 21.;

fn id_of(sheet: Sheet) -> String {
    format!("{}:{}", sheet.0, sheet.1)
}

/// The element of a tab, or of the New Sheet button, that an event came from.
fn element_at(event: &leptos::web_sys::Event, selector: &str) -> Option<leptos::web_sys::Element> {
    event.target()?.dyn_into::<leptos::web_sys::Element>().ok()?.closest(selector).ok().flatten()
}

/// The sheet whose tab an event came from.
fn entry_at(session: Session, event: &leptos::web_sys::Event) -> Option<SheetSummary> {
    let id = element_at(event, "[data-sheet-tab]")?.get_attribute("data-sheet-tab")?;
    session.summary()?.sheets.into_iter().find(|entry| id_of(entry.sheet) == id)
}

pub fn sheet_tabs(session: Session, options: SheetTabs) -> impl IntoView {
    let formula_bar = session.local::<dna_kit::formula_bar::FormulaBar>();
    let sheet_rename = session.local::<sheet_rename::SheetRename>();
    let sheet_tab_menu = session.local::<sheet_tab_menu::SheetTabMenu>();
    let stage_node = session.local::<StageNode>().0;
    let nav = NodeRef::<leptos::html::Nav>::new();
    let size = dna_kit::pane_form::watched(nav);
    let form = Memo::new(move |_| {
        let sheets = session.summary().map(|book| book.sheets).unwrap_or_default();
        let shown = formula_bar.point_sheet().or_else(|| session.active_sheet());
        let span: Vec<Sheet> = formula_bar.point_sheet_extent(&sheets).unwrap_or_default().iter().map(|sheet| sheet.sheet).collect();
        let grouped = session.selection().map(|selection| selection.grouped).unwrap_or_default();
        let context = session.context();
        let places = session.layout().places("grid");
        let editing = session.mode().editing();
        let ready = session.mode() == InputMode::Ready && !protection::structure_protected(session);
        let shown_sheets: Vec<&SheetSummary> = sheets.iter().filter(|entry| visible_tab(session, entry)).collect();
        let tab = |entry: &&SheetSummary| {
            let id = entry.sheet;
            let current = shown == Some(id);
            let (selected, in_span) = (grouped.contains(&id), span.contains(&id));
            let color = entry.tab_color.as_ref().map(|tab| tab.rgb.as_str());
            let badges = if !options.badges || current { Vec::new() } else { formula_bar.reference_badges(id) };
            let mut marks = vec![mark("aria-current", current.to_string()), mark("data-sheet-tab", id_of(id))];
            if entry.worksheet {
                marks.extend([mark("data-worksheet-slot", id.0.to_string()), mark("data-worksheet-generation", id.1.to_string())]);
            }
            marks.extend((options.context_menu && places && !context.read_only).then(|| mark("aria-haspopup", "menu")));
            marks.extend(entry.chart.then(|| mark("data-dnacalc", "chart-tab")));
            marks.extend(color.into_iter().flat_map(|rgb| [mark("data-tab-color", ink(rgb)), mark("data-tab-rgb", rgb)]));
            marks.extend(in_span.then(|| mark("data-point-span", "true")));
            marks.extend(selected.then(|| mark("data-grouped", "true")));
            marks.extend((!badges.is_empty()).then(|| {
                let numbers: Vec<_> = badges.iter().map(|badge| (badge.slot + 1).to_string()).collect();
                mark("aria-description", format!("Formula references {}", numbers.join(", ")))
            }));
            let note = |badge: &dna_kit::formula_bar::ReferenceBadge| {
                let ink = if badge.current { REFERENCE_NOW } else { REFERENCES[badge.slot % REFERENCES.len()] };
                (badge.label.to_owned(), ink, vec![
                    mark("data-dnacalc", "sheet-reference"), mark("data-slot", badge.slot.to_string()), mark("data-label", badge.label),
                    mark("data-active", badge.current.to_string()), mark("aria-hidden", "true"),
                ])
            };
            SheetTab {
                id: id_of(id),
                text: entry.name.clone(),
                color: color.and_then(|rgb| Some((u32::from_str_radix(rgb, 16).ok()?, ink(rgb) == "light"))),
                selected,
                in_span,
                enabled: !(entry.chart && editing),
                vacant: sheet_rename.showing(session, id),
                notes: badges.iter().map(note).collect(),
                marks,
            }
        };
        let tabs: Vec<SheetTab> = shown_sheets.iter().map(tab).collect();
        let active = shown_sheets.iter().position(|entry| shown == Some(entry.sheet));
        // Excel's New Sheet button: a worksheet after the active one (dc-e0v7r).
        let add = (options.show_add && places && !context.read_only).then_some(ready);
        let width = size.get().0;
        Form {
            title: "Worksheets".to_owned(),
            width,
            height: HEIGHT,
            controls: vec![Control {
                sheets: tabs,
                value: Value::Rows(active.into_iter().collect()),
                arrow_marks: vec![mark("data-dnacalc", "new-sheet"), mark("aria-label", "New sheet"), mark("title", "New sheet")],
                ..Control::new(
                    "tabs",
                    Kind::SheetTabs { add, moves: places && ready && !context.read_only && grouped.is_empty() },
                    Place { x: 0., y: 0., w: width, h: HEIGHT },
                )
            }],
        }
    });
    let on_event = Callback::new(move |event: Event| if let Event::Dropped { tab, before, copies, .. } = event {
        drop_tab(session, &tab, before.as_deref(), copies);
    });
    // The tab a menu acts on is the active one.
    let select_context_tab = move |entry: &SheetSummary| {
        if session.active_sheet() != Some(entry.sheet) {
            select_tab(session, entry, false);
        }
    };
    let renaming = Memo::new(move |_| {
        let sheets = session.summary().map(|book| book.sheets).unwrap_or_default();
        sheets.into_iter().map(|entry| entry.sheet).find(|sheet| sheet_rename.showing(session, *sheet))
    });
    let ready = dna_kit::pane_form::ready();
    // The sheet a press has shown, so that the click after it does nothing more.
    let pressed = StoredValue::new(None::<Sheet>);
    // The press can end anywhere: a tab may be dragged.
    let ended = [
        window_event_listener(leptos::ev::pointerup, move |_| session.press_ended()),
        window_event_listener(leptos::ev::pointercancel, move |_| session.press_ended()),
    ];
    on_cleanup(move || ended.into_iter().for_each(|listener| listener.remove()));
    view! {
    <nav class="dna-book-sheets" aria-label="Worksheets" node_ref=nav
        on:pointerdown=move |event: leptos::ev::PointerEvent| {
            if event.button() == 0 && formula_bar.can_point_on_sheet() && element_at(&event, "[data-sheet-tab]").is_some() {
                event.prevent_default();
            }
            pressed.set_value(None);
            // As in Excel, a sheet is shown as the button goes down on its tab. A modifier and a group of sheets wait for
            // the click, because a drag moves or copies what is selected.
            let plain = !event.ctrl_key() && !event.meta_key() && !event.shift_key() && !event.alt_key();
            if event.button() == 0 && event.pointer_type() == "mouse" && plain
                && session.selection().is_none_or(|selection| selection.grouped.is_empty())
                && let Some(entry) = entry_at(session, &event)
            {
                pressed.set_value(Some(entry.sheet));
                session.press_began();
                click_tab(session, &entry, false, false);
            }
        }
        on:click=move |event: leptos::ev::MouseEvent| {
            let pressed = pressed.try_update_value(Option::take).flatten();
            if element_at(&event, "[data-dnacalc=new-sheet]").is_some() {
                let _ = session.command("grid.new-worksheet");
            } else if let Some(entry) = entry_at(session, &event).filter(|entry| pressed != Some(entry.sheet)) {
                click_tab(session, &entry, dna_kit::mac::control_held(&event), event.shift_key());
            }
        }
        on:contextmenu:capture=move |event: leptos::ev::MouseEvent| {
            if options.context_menu
                && let Some(entry) = entry_at(session, &event)
                && sheet_tab_menu.mouse(session, entry.sheet, &event)
            {
                select_context_tab(&entry);
            }
        }
        on:keydown=move |event: leptos::ev::KeyboardEvent| {
            if options.context_menu
                && let Some(entry) = entry_at(session, &event)
                && sheet_tab_menu.keyboard(session, entry.sheet, &event)
            {
                select_context_tab(&entry);
            }
        }
        on:dblclick=move |event: leptos::ev::MouseEvent| {
            let Some(entry) = entry_at(session, &event) else { return };
            if protection::structure_protected(session) {
                session.say(protection::STRUCTURE_LOCKED);
            } else {
                let _ = sheet_rename.open(session, entry.sheet);
            }
        }>
        <Show when=move || ready.get() && size.with(|size| size.0 > 0.)>
            {dna_kit::menu_form::drawn(form.into(), on_event)}
        </Show>
        {move || renaming.get().map(|sheet| {
            let left = RwSignal::new(String::new());
            request_animation_frame(move || {
                // The tab keeps its place in the form while the field covers it.
                let tab = document().query_selector(&format!("[data-sheet-tab='{}']", id_of(sheet))).ok().flatten();
                let place = tab.and_then(|tab| tab.dyn_into::<leptos::web_sys::HtmlElement>().ok())
                    .and_then(|tab| tab.style().get_property_value("left").ok());
                left.try_set(place.unwrap_or_default());
            });
            view! { <div class="dna-sheet-rename" style:left=move || left.get()>{sheet_rename.input(session, stage_node)}</div> }
        })}
    </nav>
    {options.context_menu.then(|| sheet_tab_menu.view(session))}
    }
}

/// A tab was dragged to another place: its sheet moves there, or with Ctrl a copy of it is made there.
fn drop_tab(session: Session, tab: &str, before: Option<&str>, copies: bool) {
    let (Some(book), Some(stamp)) = (session.summary(), session.stamp()) else { return };
    let find = |id: &str| book.sheets.iter().find(|entry| id_of(entry.sheet) == id);
    let Some(moved) = find(tab).cloned() else { return };
    let before = before.and_then(find).map(|entry| entry.sheet);
    let sheet = moved.sheet;
    let change = if copies {
        ModelChange::CopySheet { sheet, before }
    } else {
        let order: Vec<Sheet> = book.sheets.iter().map(|entry| entry.sheet).collect();
        let Some(position) = dna_kit::dialogs::sheet_tabs::destination(&order, sheet, before) else { return };
        ModelChange::MoveSheet { sheet, position }
    };
    session.submit_then(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(if copies { "Copy Sheet" } else { "Move Sheet" }.into()),
        changes: vec![Change::Model(change)],
    }, move || if !copies && session.active_sheet() != Some(sheet) {
        select_tab(session, &moved, false);
    });
}

/// The descriptor of the tabs block.
pub fn block_spec() -> BlockSpec {
    let mut spec = BlockSpec::new("sheet-tabs", "Sheet tabs", &[Region::SheetTabs, Region::Chrome, Region::Page])
        .states(&["renaming", "menu-open", "pointing", "grouped"])
        .focus(BlockFocus::Tab)
        .capability("write", false, "The tabs select sheets and offer no changes")
        .example(json!({}), json!({ "show_add": false }));
    spec.props_schema = props(
        &[("label", "string"), ("show_add", "boolean"), ("badges", "boolean"), ("context_menu", "boolean")],
        &[],
    );
    // The rename field and the tab menu are the session's one of each.
    spec.cardinality = Cardinality::One;
    spec.commands = ["grid.new-worksheet", sheet_rename::COMMAND]
        .into_iter()
        .map(|id| BlockCommand { id: id.into(), args: None })
        .collect();
    spec
}

/// Registers the sheet tabs as a block.
pub fn install_blocks(registry: &mut Registry) {
    registry.block(block_spec(), |part| {
        let flag = |name: &str| part.props.get(name).and_then(|value| value.as_bool()).unwrap_or(true);
        let options = SheetTabs { show_add: flag("show_add"), badges: flag("badges"), context_menu: flag("context_menu") };
        sheet_tabs(part.session, options).into_any()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_e0v7r_2__the_name_on_a_colored_tab_is_light_where_excel_has_it_light() {
        for rgb in ["7C7C7C", "FF0000", "FF00FF", "0080FF", "00A000", "808000", "4472C4", "A06000"] {
            assert_eq!(ink(rgb), "light", "{rgb}");
        }
        for rgb in ["848484", "00B050", "0F9ED5", "4EA72E", "E97132", "FF6060"] {
            assert_eq!(ink(rgb), "dark", "{rgb}");
        }
    }
}
