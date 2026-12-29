//! The worksheet, chart and print stages as blocks any layout can place.
//!
//! Classic mounts its stage through [`mount`], and [`install_blocks`] registers the same functions against
//! their descriptors, so a page that places `grid` gets the stage Classic shows.

use calc_skin::SourceRef;
use calc_skin::Target;
use calc_skin::grid::Sheet;
use dna_kit::view::{Located, PartContext};
use dna_kit::{Live, Registry, Session};
use dna_kit::page::blocks::{BlockCommand, BlockFocus, BlockSpec, Cardinality, Region, props};
use leptos::prelude::*;
use serde_json::json;

/// Which sheet a stage shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageSheet {
    /// The window's active sheet, whichever it is.
    Active,
    /// One sheet by name. While another sheet is active it is live and read-only, because cells are entered
    /// where the window's one selection is. It offers to go there, and changes nothing until that is pressed.
    Fixed(String),
}

/// A worksheet stage as a layout asks for it.
#[derive(Clone)]
pub struct SheetStage {
    pub sheet: StageSheet,
    pub provenance_tints: Signal<bool>,
    /// Whether cells can be entered. Without it the surface selects and scrolls only.
    pub interactive: bool,
}

impl SheetStage {
    /// The active sheet, entered as Classic enters it.
    pub fn active(provenance_tints: Signal<bool>) -> Self {
        Self {
            sheet: StageSheet::Active,
            provenance_tints,
            interactive: true,
        }
    }

    fn fixed(&self, session: Session) -> Option<Option<Sheet>> {
        match &self.sheet {
            StageSheet::Active => None,
            StageSheet::Fixed(name) => Some(session.summary().and_then(|summary| {
                summary.sheets.iter().find(|sheet| sheet.name.eq_ignore_ascii_case(name)).map(|sheet| sheet.sheet)
            })),
        }
    }

    /// Where the selection is in this stage. A stage on the active sheet shows every cell selection
    /// exactly; a fixed one shows only its own sheet's.
    pub fn located(&self, session: Session, selection: &calc_skin::Selection) -> Located {
        let sheet = match &selection.target {
            SourceRef::Cells { sheet, .. } | SourceRef::Sheet(sheet) => *sheet,
            _ => return Located::Absent,
        };
        match self.fixed(session) {
            None => Located::Exact,
            Some(fixed) if fixed == Some(sheet) => Located::Exact,
            Some(_) => Located::Absent,
        }
    }
}

/// Mounts the stage: the chart when the active sheet is a chart sheet, else the worksheet.
pub fn mount(session: Session, stage: SheetStage) -> AnyView {
    let chart = Signal::derive(move || session.summary().and_then(|summary| summary.chart_sheet));
    let SheetStage { sheet, provenance_tints, interactive } = stage.clone();
    let surface = move || {
        if interactive {
            crate::mount_with_tints(session, move || provenance_tints.get()).into_any()
        } else {
            crate::picker(session).into_any()
        }
    };
    let active = move || {
        view! {
            <Show when=move || chart.get().is_some() fallback=surface.clone()>
                {chart_stage(session, chart)}
            </Show>
        }
    };
    let StageSheet::Fixed(name) = sheet else {
        return active().into_any();
    };
    let wanted = Memo::new(move |_| stage.fixed(session).flatten());
    let shown = Memo::new(move |_| wanted.get().is_some() && wanted.get() == session.active_sheet());
    view! {
        <Show when=move || shown.get() fallback=move || excerpt(session, name.clone(), provenance_tints)>
            {active()}
        </Show>
    }.into_any()
}

/// The sheet of this name, live and read-only, whichever sheet is active, with a button that goes to it.
pub fn excerpt(session: Session, name: String, provenance_tints: Signal<bool>) -> AnyView {
    let found = {
        let name = name.clone();
        // Its identity and whether it is a chart sheet.
        Memo::new(move |_| session.summary().and_then(|summary| {
            summary.sheets.iter().find(|sheet| sheet.name.eq_ignore_ascii_case(&name)).map(|sheet| (sheet.sheet, sheet.chart))
        }))
    };
    let sheet = Signal::derive(move || found.get().map(|(sheet, _)| sheet));
    let chart = Memo::new(move |_| found.get().map(|(_, chart)| chart));
    let body = move || match chart.get() {
        Some(chart) => view! {
            // An action field: the arrow and page keys scroll it and leave the window's selection alone.
            <section class="dna-sheet-excerpt" data-dnacalc="sheet-stage-elsewhere" data-dna-action-field aria-label=name.clone()>
                <header>
                    <span>{format!("{name}, read only")}</span>
                    <button type="button" data-dnacalc="sheet-stage-show" on:click=move |_| {
                        if let Some(sheet) = sheet.get_untracked() {
                            session.navigate(Target::Sheet(sheet));
                        }
                    }>{format!("Go to {name}")}</button>
                </header>
                {if chart {
                    chart_stage(session, sheet).into_any()
                } else {
                    crate::excerpt(session, sheet, move || provenance_tints.get()).into_any()
                }}
            </section>
        }.into_any(),
        None => view! {
            <p role="alert" data-dnacalc="sheet-stage-missing">{format!("This workbook has no sheet {name}.")}</p>
        }.into_any(),
    };
    body.into_any()
}

/// The active chart sheet's charts. It reads nothing while no chart sheet is active.
pub fn chart_stage(session: Session, chart: Signal<Option<Sheet>>) -> impl IntoView {
    use calc_skin::{ObjectFrame, query::Objects};

    // A chart sheet renders all series together. Give it room for a full chart's points.
    let objects = session.following_with_budget::<Objects>(calc_skin::Budget {
        cells: 16_384,
        millis: 500,
        ..dna_kit::PAGE_BUDGET
    });
    let active = session.local::<dna_kit::charts::ActiveChart>().0;
    Effect::new(move |_| {
        let Some(sheet) = chart.get() else { return };
        let Live::Ready(answer) = objects.at(Some(Objects { sheet })) else { return };
        let held = crate::charts::of_chart_sheet(&answer.body, sheet).map(std::sync::Arc::new);
        session.set_selection_targets(held.iter().map(|_| "chart".to_owned()).collect());
        if active.with_untracked(|now| *now != held) {
            active.set(held);
        }
    });
    on_cleanup(move || {
        session.set_selection_targets(Vec::new());
        active.set(None);
    });
    // The parts of the sheet's own chart can be chosen while it is the active sheet.
    let own = Memo::new(move |_| chart.get().is_some() && session.summary().and_then(|summary| summary.chart_sheet) == chart.get());
    let parts = move |object: &calc_skin::ChartObject| {
        let (source, url) = (object.source.clone(), object.image.data_url.clone());
        let named = source.clone();
        let held = Memo::new(move |_| own.get() && active.with(|held| held.as_ref()
            .is_some_and(|held| matches!(&named, calc_skin::SourceRef::Object { name, .. } if *name == held.name))));
        move || held.get().then(|| crate::chart_parts::sheet_layer(session, source.clone(), &url))
    };
    view! {
        <section class="dna-classic-chart-sheet" data-dnacalc="chart-sheet" aria-label="Chart sheet">
            {move || match objects.at(chart.get().map(|sheet| Objects { sheet })) {
                Live::Ready(answer) if session.stamp().is_some_and(|stamp| stamp.workbook == answer.stamp.workbook) => {
                    if answer.body.charts.is_empty() {
                        let label = if answer.body.unread_charts == 0 { "This chart sheet is empty." }
                            else { "This chart sheet could not be displayed." };
                        view! { <p role="status">{label}</p> }.into_any()
                    } else {
                        // Shown at a zoom of its own, the page keeps its size and the window scrolls over it.
                        let zoom = answer.body.chart_zoom.map(|percent| f64::from(percent) / 100.);
                        answer.body.charts.into_iter().map(|object| match (zoom, object.frame) {
                            (Some(zoom), ObjectFrame::Absolute { width, height, .. }) => view! {
                                <div class="dna-chart-page" data-dnacalc="chart-page"
                                    style:inline-size=format!("{}px", width * zoom) style:block-size=format!("{}px", height * zoom)>
                                    {parts(&object)}
                                    {dna_kit::page::render_chart(object.image)}
                                </div>
                            }.into_any(),
                            (None, ObjectFrame::Absolute { width, height, .. }) if width > 0. && height > 0. => view! {
                                <div class="dna-chart-window">
                                    <div class="dna-chart-fit" data-dnacalc="chart-fit"
                                        style:--dna-chart-width=width.to_string() style:--dna-chart-height=height.to_string()>
                                        {parts(&object)}
                                        {dna_kit::page::render_chart(object.image)}
                                    </div>
                                </div>
                            }.into_any(),
                            _ => dna_kit::page::render_chart(object.image),
                        }).collect_view().into_any()
                    }
                }
                Live::Refused(_) => view! { <p role="alert">"This chart sheet could not be displayed."</p> }.into_any(),
                Live::Idle => view! { <p role="status">"No chart sheet is active."</p> }.into_any(),
                _ => view! { <p role="status">"Loading chart sheet…"</p> }.into_any(),
            }}
        </section>
    }
}

/// Closes what a stage has open, innermost first: the print preview, then a worksheet gesture. The shell's
/// Escape reaches it through the view on stage.
pub fn cancel(session: Session) -> bool {
    crate::printing::cancel(session) || crate::cancel_interaction(session)
}

/// What the `grid` block's properties ask for.
fn stage_of(part: &PartContext) -> SheetStage {
    let flag = |name: &str, default: bool| part.props.get(name).and_then(|value| value.as_bool()).unwrap_or(default);
    let tints = flag("provenance_tints", false);
    SheetStage {
        sheet: match part.props.get("sheet").and_then(|value| value.as_str()) {
            Some(name) => StageSheet::Fixed(name.to_owned()),
            None => StageSheet::Active,
        },
        provenance_tints: Signal::derive(move || tints),
        interactive: flag("interactive", true),
    }
}

/// The descriptors of the stage blocks, in the order they are registered.
pub fn block_specs() -> [BlockSpec; 4] {
    let places = [Region::Stage, Region::Page];
    let mut grid = BlockSpec::new("grid", "Worksheet", &places)
        .states(&["loading", "chart-sheet", "elsewhere", "missing"])
        .focus(BlockFocus::Owns)
        .capability("write", false, "Cells are shown and cannot be entered")
        .example(json!({}), json!({ "sheet": "Sheet1", "interactive": false }));
    grid.props_schema = props(
        &[("label", "string"), ("sheet", "string"), ("provenance_tints", "boolean"), ("interactive", "boolean")],
        &[],
    );
    // The worksheet surface follows the window's one selection and holds its one cell editor.
    grid.cardinality = Cardinality::One;
    let chart = BlockSpec::new("chart-sheet", "Chart sheet", &places)
        .states(&["loading", "empty", "refused", "idle"])
        .example(json!({}), json!({}));
    let mut print = BlockSpec::new("print-preview", "Print preview", &[Region::Stage, Region::Overlay, Region::Page])
        .states(&["closed", "open"])
        .focus(BlockFocus::Owns)
        .example(json!({}), json!({}));
    print.cardinality = Cardinality::One;
    print.commands = [crate::printing::OPEN, crate::printing::SELECTION]
        .into_iter()
        .map(|id| BlockCommand { id: id.into(), args: None })
        .collect();
    let mut excerpt = BlockSpec::new("sheet-excerpt", "Worksheet, read only", &places)
        .states(&["loading", "chart-sheet", "missing"])
        .example(json!({}), json!({ "sheet": "Sheet1", "provenance_tints": true }));
    excerpt.props_schema = props(&[("label", "string"), ("sheet", "string"), ("provenance_tints", "boolean")], &["sheet"]);
    [grid, chart, print, excerpt]
}

/// Registers the worksheet stage, the chart stage and the print preview as blocks.
pub fn install_blocks(registry: &mut Registry) {
    let [grid, chart, print, excerpts] = block_specs();
    registry.block(excerpts, |part| {
        let SheetStage { sheet, provenance_tints, .. } = stage_of(&part);
        let StageSheet::Fixed(name) = sheet else { return ().into_any() };
        excerpt(part.session, name, provenance_tints)
    });
    registry.block(grid, |part| mount(part.session, stage_of(&part)));
    registry.block(chart, |part| {
        let session = part.session;
        let active = Signal::derive(move || session.summary().and_then(|summary| summary.chart_sheet));
        chart_stage(session, active).into_any()
    });
    registry.block(print, |part| crate::printing::mount(part.session).into_any());
    registry.block_locate("grid", |part, selection| stage_of(part).located(part.session, selection));
    // What Escape closes, innermost first: the print preview, a cell dialog, then a worksheet gesture.
    registry.block_cancel("print-preview", crate::printing::cancel);
    registry.block_cancel("grid", |session| dna_kit::dialog::close(session) || crate::cancel_interaction(session));
    // The worksheet's commands come with its block: cells, paste, the cell dialogs and printing.
    registry.block_commands("grid", |scope, session| {
        let mut commands = crate::commands(scope, session);
        commands.extend(dna_kit::paste_special::commands(scope, session));
        commands.extend(dna_kit::dialogs::commands(scope, session));
        commands
    });
    registry.block_commands("print-preview", |scope, session| crate::printing::commands(scope, session).into());
    // The selection pane goes with the worksheet: a view that places it may take the pane as its own panel.
    registry.block_panel("grid", crate::selection_dock());
    registry.block_dock(crate::comments_pane::spec());
    registry.block_dock(crate::watch_pane::spec());
    registry.block_dock(crate::navigation_pane::spec());
    registry.block_dock(crate::pivot_fields::spec());
}

#[cfg(test)]
mod tests {
    use super::*;
    use dna_kit::page::blocks::{Blocks, Fault, Placement};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_5rng3__the_stage_blocks_register_and_their_examples_pass_the_check() {
        let mut registry = Registry::default();
        install_blocks(&mut registry);
        let blocks: Blocks = registry.blocks();
        assert_eq!(blocks.iter().count(), 25);
        for spec in block_specs() {
            let page: calc_skin::Page = serde_json::from_value(json!({
                "schema": "dna.page/1", "title": "T", "root": spec.example
            }))
            .expect("a page");
            assert_eq!(blocks.page_faults(&page, Placement::page()), Vec::<Fault>::new(), "{}", spec.id);
        }
        // One worksheet surface in a document, and only the properties the stage reads.
        let page: calc_skin::Page = serde_json::from_value(json!({
            "schema": "dna.page/1", "title": "T", "root": { "kind": "row", "children": [
                { "kind": "part", "id": "a", "component": "grid" },
                { "kind": "part", "id": "b", "component": "grid", "props": { "sheet": 2, "zoom": 80 } },
                { "kind": "part", "id": "c", "component": "chart-sheet" },
                { "kind": "part", "id": "d", "component": "chart-sheet" },
            ] }
        }))
        .expect("a page");
        let faults: Vec<String> =
            blocks.page_faults(&page, Placement::page()).iter().map(ToString::to_string).collect();
        assert_eq!(faults, [
            "root.children[1].component · Page part b · a document takes one grid",
            "root.children[1].props.sheet · Page part b · sheet must be string",
            "root.children[1].props.zoom · Page part b · grid has no zoom property",
        ]);
    }
}
