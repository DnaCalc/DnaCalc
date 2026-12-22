//! The sheet tabs as a part any layout can place.
//!
//! The chrome mounts them through [`sheet_tabs`], and [`install_blocks`] registers the same function against
//! its descriptor. Renaming, the tab menu and the reference badges stay bound to the session, so the tab a
//! menu was opened on is the tab it acts on wherever the tabs are placed.

use super::{click_tab, select_tab, sheet_rename, sheet_tab_menu, visible_tab};
use dna_kit::page::blocks::{BlockCommand, BlockFocus, BlockSpec, Cardinality, Region, props};
use dna_kit::{InputMode, Registry, Session, dialogs::protection};
use leptos::prelude::*;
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

pub fn sheet_tabs(session: Session, options: SheetTabs) -> impl IntoView {
    let formula_bar = session.local::<dna_kit::formula_bar::FormulaBar>();
    let sheet_rename = session.local::<sheet_rename::SheetRename>();
    let sheet_tab_menu = session.local::<sheet_tab_menu::SheetTabMenu>();
    let stage_node = session.local::<StageNode>().0;
    let sheet = move || formula_bar.point_sheet().or_else(|| session.active_sheet());
    let reference_tabs = Memo::new(move |_| {
        let Some(book) = session.summary() else { return Vec::new() };
        formula_bar.point_sheet_extent(&book.sheets).unwrap_or_default()
            .iter().map(|sheet| sheet.sheet).collect::<Vec<_>>()
    });
    view! {
    <nav class="dna-book-sheets" aria-label="Worksheets">
        {move || session.summary().into_iter().flat_map(|book| book.sheets)
            .filter(|entry| visible_tab(session, entry)).map(|entry| {
                let id = entry.sheet;
                let worksheet = entry.worksheet;
                let chart = entry.chart;
                let name = entry.name.clone();
                let context_entry = entry.clone();
                let select_context_tab = move || {
                    if session.active_sheet() != Some(id) {
                        select_tab(session, &context_entry, false);
                    }
                };
                let select_keyboard_tab = select_context_tab.clone();
                let color = entry.tab_color.as_ref().map(|tab| tab.rgb.clone());
                let renaming = move || sheet_rename.showing(session, id);
                let badges = Memo::new(move |_| {
                    if !options.badges || sheet() == Some(id) { Vec::new() } else { formula_bar.reference_badges(id) }
                });
                view! {
                    <button type="button" aria-current=move || (sheet() == Some(id)).to_string()
                        hidden=renaming
                        data-worksheet-slot=worksheet.then_some(id.0)
                        data-worksheet-generation=worksheet.then_some(id.1)
                        data-sheet-tab=format!("{}:{}", id.0, id.1)
                        aria-haspopup=move || {
                            let context = session.context();
                            (options.context_menu && session.layout().places("grid") && !context.read_only).then_some("menu")
                        }
                        data-dnacalc=chart.then_some("chart-tab")
                        data-tab-color=color.as_deref().map(ink)
                        style:--dna-tab-color=color.as_ref().map(|rgb| format!("#{rgb}"))
                        disabled=move || chart && session.mode().editing()
                        data-point-span=move || reference_tabs.with(|tabs| tabs.contains(&id)).then_some("true")
                        data-grouped=move || session.selection().is_some_and(|s| s.grouped.contains(&id)).then_some("true")
                        aria-description=move || badges.with(|badges| (!badges.is_empty()).then(|| {
                            let numbers = badges.iter().map(|badge| (badge.slot + 1).to_string()).collect::<Vec<_>>();
                            format!("Formula references {}", numbers.join(", "))
                        }))
                        on:pointerdown=move |event: leptos::ev::PointerEvent| {
                            if event.button() == 0 && formula_bar.can_point_on_sheet() {
                                event.prevent_default();
                            }
                        }
                        on:click=move |event: leptos::ev::MouseEvent| click_tab(session, &entry, event.ctrl_key(), event.shift_key())
                        on:contextmenu=move |event: leptos::ev::MouseEvent| {
                            if options.context_menu && sheet_tab_menu.mouse(session, id, &event) {
                                select_context_tab();
                            }
                        }
                        on:keydown=move |event: leptos::ev::KeyboardEvent| {
                            if options.context_menu && sheet_tab_menu.keyboard(session, id, &event) {
                                select_keyboard_tab();
                            }
                        }
                        on:dblclick=move |_| {
                            if protection::structure_protected(session) {
                                session.say(protection::STRUCTURE_LOCKED);
                            } else {
                                let _ = sheet_rename.open(session, id);
                            }
                        }>
                        {name}
                        {move || badges.get().into_iter().map(|badge| view! {
                            <span class="dna-sheet-reference" data-dnacalc="sheet-reference"
                                data-slot=badge.slot data-label=badge.label
                                data-active=badge.current.to_string() aria-hidden="true"></span>
                        }).collect_view()}
                    </button>
                    <Show when=renaming>
                        {sheet_rename.input(session, stage_node)}
                    </Show>
                }
            }).collect_view()}
        // Excel's New Sheet button: a worksheet after the active one (dc-e0v7r).
        <button type="button" class="dna-book-new-sheet" data-dnacalc="new-sheet"
            aria-label="New sheet" title="New sheet"
            hidden=move || {
                let context = session.context();
                !options.show_add || !session.layout().places("grid") || context.read_only
            }
            disabled=move || session.mode() != InputMode::Ready || protection::structure_protected(session)
            on:click=move |_| { let _ = session.command("grid.new-worksheet"); }>"+"</button>
    </nav>
    {options.context_menu.then(|| sheet_tab_menu.view(session))}
    }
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
