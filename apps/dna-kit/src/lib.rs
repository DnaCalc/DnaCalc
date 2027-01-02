//! Strand components, the workbook session as signals, and the registration surface for views.

pub mod addin_menus;
pub mod agent_mark;
pub mod agent_page;
pub mod addin_ribbon;
pub mod arrange;
pub mod array_text;
mod assistant;
pub mod border_pen;
pub mod shapes;
pub mod changes;
pub mod charts;
pub mod checkboxes;
pub mod pivots;
pub mod sparklines;
pub mod command_bar;
pub mod dialog;
pub mod dialogs;
pub mod edits;
pub mod icons;
mod circular;
pub mod windows;
mod samples;
mod style_gallery;
pub mod dock;
#[cfg(target_arch = "wasm32")]
mod extension;
pub mod files;
pub mod workshop;
pub mod fill_lists;
pub mod excel_version;
pub mod fonts;
pub mod notice;
pub mod processor;
pub mod report;
pub mod steps;
pub mod table_typing;
pub mod unsent;
pub mod workbook_open;
pub mod worksheet_menu;
pub mod focus_cell;
pub mod form_panes;
mod form_picks;
pub mod addin_dialog;
mod pane_place;
mod pane_web;
pub mod formula_bar;
pub mod kept;
pub mod live_tree;
pub mod mac;
pub mod functions;
pub mod macro_editor;
pub mod name_box;
pub mod name_manager;
pub mod named_line;
pub mod note_display;
pub mod office_panes;
pub mod page;
mod page_key;
pub mod paste_special;
pub mod range_pick;
pub mod userform_picks;
pub mod menu_form;
pub mod pane_form;
mod ribbon_form;
pub mod recovery;
pub mod search;
pub mod services;
pub mod scenario_manager;
pub mod session;
pub mod sort_dialog;
pub mod stale_values;
pub mod system_clipboard;
pub mod view;
pub mod view_pictures;
pub use calc_formula_kernel::assist;
pub use session::{Focus, Following, Session, Slot};
pub use view::{
    Composition, Contribution, DockSide, DockSpec, Fit, Located, MountedView, PageSpec, StripContents, ToolSpec, View,
    ViewCommand, ViewLayout, ViewSpec, WayForward,
};
/// The runtime types a view meets through the session, so a view crate needs no second import.
pub use dna_skin_runtime::{Live, chart_parts};
pub use dna_skin_runtime::client::{DRAWING_BUDGET, EditSession, EditSurface, LIST_BUDGET, PAGE_BUDGET, Seam, Watch, refusal_text};
pub use dna_skin_runtime::commands::{self, InputMode, Invocation, KeyInput};
/// The command surface of an Office build as data: tabs, groups, key tips and Office identifiers.
pub use dna_skin_runtime::ribbon;
pub use dna_skin_runtime::totals;

use calc_skin::{
    ARRAY_PAGE_COLUMNS, ARRAY_PAGE_ROWS, ArrayPosition, FormulaPort, Provenance, RawValue, Shown,
    Trial, TrialCell, TrialValue,
};
use leptos::prelude::*;
use std::rc::Rc;

pub struct FormulaContext {
    pub port: Rc<dyn FormulaPort>,
    pub draft: Trial,
    pub auto_preview: bool,
    pub persist: Option<fn(Trial)>,
    pub clock: fn() -> Option<f64>,
    pub status: RwSignal<&'static str>,
    pub apply: Option<Callback<String>>,
    /// The link the page opened with (its context: where it came from, a view to open, a daily
    /// puzzle's guess), when it had one. A site mount also follows later `hashchange`s.
    pub link: Option<calc_skin::ExplorerLink>,
    /// Mounted in a site page: the page draws the title and the status, so the mount draws no
    /// mast, no `<main>` and no status strip of its own (fxi1 pick 22).
    pub site: bool,
    /// The small box for a page about something else: the formula and its answer only, with a
    /// link into the full Explorer (fxi1 pick 18).
    pub compact: bool,
    /// The functions of the workbook that the formula is for, none until they are known. The view explains them. It does
    /// not calculate with them, because the trial runs apart from the workbook.
    pub workbook_functions: Option<Signal<Option<std::sync::Arc<calc_skin::FunctionList>>>>,
}

pub trait FormulaView {
    fn mount(context: FormulaContext) -> AnyView;
}

#[derive(Default)]
pub struct Registry {
    formula: Option<fn(FormulaContext) -> AnyView>,
    views: Vec<Rc<dyn View>>,
    tools: Vec<ToolSpec>,
    block_commands: Vec<(String, fn(&view::Scope, Session) -> Vec<ViewCommand>)>,
    block_cancels: Vec<(String, fn(Session) -> bool)>,
    pages: Vec<PageSpec>,
    blocks: view::InstalledBlocks,
    custom: Option<session::CustomView>,
    compositions: Vec<view::Composition>,
    block_panels: view::BlockPanels,
    block_fits: view::BlockFits,
    block_docks: Vec<view::DockSpec>,
}

impl Registry {
    pub fn formula<V: FormulaView>(&mut self) {
        self.formula = Some(V::mount);
    }

    pub fn mount_formula(&self, context: FormulaContext) -> Option<AnyView> {
        self.formula.map(|mount| mount(context))
    }
}

#[component]
pub fn ValueView(shown: Shown<TrialValue>, page: Callback<ArrayPosition>) -> impl IntoView {
    let provenance = match shown.provenance {
        Provenance::Empty => "Empty",
        Provenance::Literal => "Literal",
        Provenance::Calculated { .. } => "Calculated",
        Provenance::AsSaved => "Saved value",
        Provenance::External { .. } => "External",
        Provenance::Stale { .. } => "Out of date",
        Provenance::Refused { .. } => "Refused",
    };
    let provenance_note = match shown.provenance {
        Provenance::External { source, .. } => Some(source),
        Provenance::Refused { reason, .. } => Some(reason),
        _ => None,
    };
    let body = match shown.value {
        TrialValue::Scalar(cell) => {
            let raw = cell.raw.display();
            let is_error = matches!(cell.raw, RawValue::Error(_));
            let matched = cell.conditional_match;
            view! {
                <dl class="dna-fe-value" class:dna-fe-error=is_error>
                    <div><dt>"Raw value"</dt><dd data-skin0="raw">{raw}</dd></div>
                    <div><dt>"Formatted"</dt><dd data-skin0="formatted">{cell.formatted}</dd></div>
                    {matched.then(|| view! { <div class="dna-fe-rule-match" data-skin0="rule-match">"Rule matched"</div> })}
                </dl>
            }
            .into_any()
        }
        TrialValue::Array {
            rows,
            columns,
            position,
            cells,
        } => view! {
            <DataFrame rows columns position cells page/>
        }
        .into_any(),
    };
    view! {
        <div class="dna-fe-result" data-skin0="result">
            <p class="dna-fe-provenance">{provenance} {provenance_note}</p>
            {body}
        </div>
    }
}

/// A cell longer than this many characters is cut short with an ellipsis; hovering shows it whole
/// and focusing it (it takes focus) opens it in place.
pub const ARRAY_CELL_CHARS: usize = 24;

use calc_skin::clipboard::grouped;

/// What the quiet line under a paged array says is not on screen (dc-zr6e1): `and 968 more rows
/// · 4 more columns`, or the place of the page when the rest lies before it. `None` when the
/// whole array is on screen.
pub fn array_more(
    rows: usize,
    columns: usize,
    position: ArrayPosition,
    visible_rows: usize,
    visible_columns: usize,
) -> Option<String> {
    let below = rows.saturating_sub(position.row + visible_rows);
    let right = columns.saturating_sub(position.column + visible_columns);
    let mut parts = Vec::new();
    if position.row > 0 || position.column > 0 {
        let mut place = format!(
            "Rows {}–{} of {}",
            grouped(position.row + 1),
            grouped(position.row + visible_rows),
            grouped(rows)
        );
        if columns > visible_columns {
            place.push_str(&format!(
                ", columns {}–{} of {}",
                grouped(position.column + 1),
                grouped(position.column + visible_columns),
                grouped(columns)
            ));
        }
        parts.push(place);
    }
    let plural = |n: usize, one: &str, many: &str| if n == 1 { one.to_owned() } else { format!("{} {many}", grouped(n)) };
    match (below, right) {
        (0, 0) => {}
        (below, 0) => parts.push(format!("and {}", plural(below, "1 more row", "more rows"))),
        (0, right) => parts.push(format!("and {}", plural(right, "1 more column", "more columns"))),
        (below, right) => parts.push(format!(
            "and {} · {}",
            plural(below, "1 more row", "more rows"),
            plural(right, "1 more column", "more columns")
        )),
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// How a cell's value lines up, as Excel lines up an unformatted cell: numbers to the right, text
/// to the left, logicals and errors in the middle.
fn cell_class(raw: &RawValue) -> &'static str {
    match raw {
        RawValue::Number { .. } => "dna-fe-num",
        RawValue::Logical(_) => "dna-fe-bool",
        RawValue::Error(_) => "dna-fe-error",
        RawValue::Text(_) | RawValue::Blank | RawValue::Other { .. } => "dna-fe-text",
    }
}

/// An array result (dc-zr6e1): by default a plain array, its values set apart by space and type
/// with no row or column numbers; `headers` (a Display option) adds them. One page of a large
/// array is drawn, with a quiet line saying what else there is and paging only when it is needed.
#[component]
pub fn DataFrame(
    rows: usize,
    columns: usize,
    position: ArrayPosition,
    cells: Vec<Vec<TrialCell>>,
    page: Callback<ArrayPosition>,
    /// Row and column numbers around the values; off, the array is plain.
    #[prop(optional, into)]
    headers: MaybeProp<bool>,
) -> impl IntoView {
    let visible_rows = cells.len();
    let visible_columns = cells.first().map_or(0, Vec::len);
    let headers = move || headers.get().unwrap_or(false);
    let offset = move || usize::from(headers());
    let column_numbers = move || {
        headers().then(|| {
            let numbers = (position.column + 1..=position.column + visible_columns)
                .map(|column| view! { <th scope="col" aria-colindex=column + 1>{column}</th> })
                .collect_view();
            view! { <thead><tr><td aria-colindex="1"></td>{numbers}</tr></thead> }
        })
    };
    let body = cells
        .into_iter()
        .enumerate()
        .map(|(row, cells)| {
            let contents = cells
                .into_iter()
                .enumerate()
                .map(|(column, cell)| {
                    let raw = cell.raw.display();
                    let long = cell.formatted.chars().count() > ARRAY_CELL_CHARS
                        || cell.formatted.contains('\n');
                    let differs = raw != cell.formatted;
                    let title = match (differs, long) {
                        (true, _) => Some(format!("{}\nStored value: {raw}", cell.formatted)),
                        (false, true) => Some(cell.formatted.clone()),
                        (false, false) => None,
                    };
                    let matched = cell.conditional_match;
                    view! {
                        <td aria-colindex=move || position.column + column + 1 + offset()
                            class=cell_class(&cell.raw) class:dna-fe-match=matched
                            data-skin0=matched.then_some("rule-match")
                            title=title tabindex=long.then_some("0")>
                            <span class="dna-fe-cell">{cell.formatted}</span>
                            {matched.then(|| view! { <span class="fx-sr">", rule holds"</span> })}
                        </td>
                    }
                })
                .collect_view();
            let row = position.row + row + 1;
            view! {
                <tr aria-rowindex=move || row + offset()>
                    {move || headers().then(|| view! { <th scope="row">{row}</th> })}
                    {contents}
                </tr>
            }
        })
        .collect_view();
    let paged_rows = rows > visible_rows;
    let paged_columns = columns > visible_columns;
    let more = array_more(rows, columns, position, visible_rows, visible_columns);
    let pager = (paged_rows || paged_columns).then(|| {
        view! {
            <div class="dna-fe-more" data-skin0="array-more">
                <span data-skin0="array-more-text">{more}</span>
                <span class="dna-fe-pager" role="group" aria-label="Array pages">
                    {paged_rows.then(|| view! {
                        <button type="button" data-skin0="prev-rows" disabled=position.row == 0
                            on:click=move |_| page.run(ArrayPosition { row: position.row.saturating_sub(ARRAY_PAGE_ROWS), ..position })>"Previous rows"</button>
                        <button type="button" data-skin0="next-rows" disabled={position.row + visible_rows >= rows}
                            on:click=move |_| page.run(ArrayPosition { row: position.row + visible_rows, ..position })>"Next rows"</button>
                    })}
                    {paged_columns.then(|| view! {
                        <button type="button" data-skin0="prev-columns" disabled=position.column == 0
                            on:click=move |_| page.run(ArrayPosition { column: position.column.saturating_sub(ARRAY_PAGE_COLUMNS), ..position })>"Previous columns"</button>
                        <button type="button" data-skin0="next-columns" disabled={position.column + visible_columns >= columns}
                            on:click=move |_| page.run(ArrayPosition { column: position.column + visible_columns, ..position })>"Next columns"</button>
                    })}
                </span>
            </div>
        }
    });
    let size = format!("{} × {} array", grouped(rows), grouped(columns));
    let label = size.clone();
    view! {
        <div class="dna-fe-array" data-skin0="array" data-headers=move || headers().to_string()>
            <div class="dna-fe-array-scroll" data-skin0="array-scroll" role="region" aria-label=label tabindex="0">
                <table aria-rowcount=move || (rows + offset()).to_string()
                       aria-colcount=move || (columns + offset()).to_string()>
                    <caption class="fx-sr">{size}</caption>
                    {column_numbers}
                    <tbody>{body}</tbody>
                </table>
            </div>
            {pager}
        </div>
    }
}

#[cfg(test)]
mod array_tests {
    use super::*;

    fn at(row: usize, column: usize) -> ArrayPosition {
        ArrayPosition { row, column }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_quiet_line_says_what_is_not_on_screen() {
        assert_eq!(array_more(3, 4, at(0, 0), 3, 4), None);
        assert_eq!(array_more(1000, 20, at(0, 0), 32, 16).as_deref(), Some("and 968 more rows · 4 more columns"));
        assert_eq!(array_more(1000, 3, at(0, 0), 32, 3).as_deref(), Some("and 968 more rows"));
        assert_eq!(array_more(33, 3, at(0, 0), 32, 3).as_deref(), Some("and 1 more row"));
        assert_eq!(array_more(2, 17, at(0, 0), 2, 16).as_deref(), Some("and 1 more column"));
        assert_eq!(
            array_more(1000, 20, at(32, 0), 32, 16).as_deref(),
            Some("Rows 33–64 of 1,000, columns 1–16 of 20 · and 936 more rows · 4 more columns")
        );
        assert_eq!(array_more(35, 18, at(32, 16), 3, 2).as_deref(), Some("Rows 33–35 of 35, columns 17–18 of 18"));
        assert_eq!(array_more(40, 3, at(32, 0), 8, 3).as_deref(), Some("Rows 33–40 of 40"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn values_line_up_by_type() {
        assert_eq!(cell_class(&RawValue::Number { bits: 1f64.to_bits() }), "dna-fe-num");
        assert_eq!(cell_class(&RawValue::Text(vec![97])), "dna-fe-text");
        assert_eq!(cell_class(&RawValue::Logical(true)), "dna-fe-bool");
        assert_eq!(cell_class(&RawValue::Error("#N/A".into())), "dna-fe-error");
        assert_eq!(cell_class(&RawValue::Blank), "dna-fe-text");
    }
}

/// Render a captured Unix timestamp as an ISO 8601 UTC time in the browser.
#[cfg(target_arch = "wasm32")]
pub fn format_utc_millis(unix_ms: u64) -> Option<String> {
    use leptos::web_sys::js_sys::Date;
    let date = Date::new(&leptos::wasm_bindgen::JsValue::from_f64(unix_ms as f64));
    if date.get_time().is_finite() {
        date.to_iso_string().as_string()
    } else {
        None
    }
}

/// ISO 8601 browser rendering is unavailable in native unit tests.
#[cfg(not(target_arch = "wasm32"))]
pub fn format_utc_millis(_: u64) -> Option<String> {
    None
}
