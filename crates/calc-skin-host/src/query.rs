use crate::{
    AnswerResult, State, batch, cell, contributions, dependencies, grid_area, invalid, inventory,
    issues, structure, survey, unavailable,
};
use calc_doc_model::{CellInput, SheetKind, SheetVisibility};
use calc_host::value::{CalcValue, CellKey, CoreValue, GridArea};
use calc_host::{HostSession, HostState, ProjectedCell, ProjectedValue, ProjectionRequest, search::{edited_text, entry_text}};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::print::PrintLimits;
use calc_skin::query::Query;
use calc_skin::*;
use crate::sheet_controls::SheetControls;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_QUERY_CELLS: u64 = 65_536;
/// The cells of one window: a large screen at a very small zoom shows that many (dc-bh2hz).
const MAX_WINDOW_CELLS: u64 = 262_144;

pub(crate) fn capabilities(state: &State) -> Capabilities {
    use calc_host::portability::{Need, Provision};

    let profile = &state.host_profile;
    let mut supported = vec![Capability::Workbook];
    for (capability, need) in [
        (Capability::NativeAddins, Need::Xll),
        (Capability::ComRtd, Need::OsCom),
        (Capability::NativeFileDialogs, Need::FileDialog),
        (Capability::Printing, Need::Print),
    ] {
        if profile.provision(need) != Provision::Reject {
            supported.push(capability);
        }
    }
    if matches!(profile.provision(Need::Clipboard), Provision::Native | Provision::Host) {
        supported.push(Capability::ExcelClipboardFormats);
    }
    if state.shelf.knows_others() {
        supported.push(Capability::WorkbooksBeside);
    }
    Capabilities {
        read_only: state.read_only,
        supported,
        platform_reserved_chords: Vec::new(),
        // Who a connection is and what it may write is the connection's to say, in its Welcome.
        origin: None,
        write: None,
    }
}

pub(crate) fn chart_image(
    state: &State,
    object: &SourceRef,
    bound: Option<&Bound>,
    meter: &mut QueryWork,
) -> Result<ChartImage, Refusal> {
    let SourceRef::Object { sheet, name } = object else {
        return Err(invalid("Choose a worksheet chart"));
    };
    let chart = state.session().host().chart_named(sheet.id(), name)
        .ok_or_else(|| invalid("Source missing"))?;
    let previous = bound.and_then(|bound| crate::comparison::chart(state, bound, object));
    render_chart_image(&chart, previous, false, meter)
}

pub(crate) fn render_chart_image(
    chart: &calc_host::ChartView,
    previous: Option<&calc_host::ChartView>,
    printing: bool,
    meter: &mut QueryWork,
) -> Result<ChartImage, Refusal> {
    use base64::Engine as _;
    // A chart is laid out at its own size, so its text is as large as in Excel.
    let (width, height) = chart.size.map_or((640., 360.), |(width, height)| (width * 96. / 72., height * 96. / 72.));
    let mut uses_saved_values = false;
    for series in chart.plots.iter().flat_map(|plot| &plot.series) {
        let points = series.values.len().max(series.categories.len()).max(series.sizes.len());
        meter.work(points as u64, 1, 0)?;
        uses_saved_values |= series.cached;
    }
    let overlay = if let Some(previous) = previous {
        for series in previous.plots.iter().flat_map(|plot| &plot.series) {
            meter.work(series.values.len().max(series.categories.len()) as u64, 1, 0)?;
        }
        calc_chart_render::chart_comparison_svg(chart, previous, width, height)
    } else {
        None
    };
    let compares_baseline = overlay.is_some();
    let svg = overlay.unwrap_or_else(|| calc_chart_render::chart_svg(chart, width, height));
    if printing && (uses_saved_values || svg.contains("data-dnacalc=\"chart-notice\"")) {
        return Err(unavailable("dc-971p.57", "Printing charts with saved data or unsupported plots"));
    }
    let prefix = "data:image/svg+xml;base64,";
    meter.charge_payload(prefix.len() as u64 + (svg.len().div_ceil(3) as u64) * 4)?;
    let data = base64::engine::general_purpose::STANDARD.encode(svg);
    Ok(ChartImage {
        label: chart.title.as_ref().filter(|title| !title.is_empty()).unwrap_or(&chart.name).clone(),
        data_url: format!("{prefix}{data}"),
        uses_saved_values,
        compares_baseline,
    })
}

pub(crate) fn checked_sheet(
    host: &HostState,
    sheet: Sheet,
) -> Result<calc_host::value::SheetId, Refusal> {
    let id = sheet.id();
    host.model()
        .sheet_by_id(id)
        .ok_or_else(|| invalid("The worksheet is unavailable"))?;
    Ok(id)
}

fn validation_editor(
    host: &calc_host::HostState,
    at: CellKey,
    allow_blank: bool,
    meter: &mut QueryWork,
) -> Result<query::InputEditor, Refusal> {
    let Some(list) = host.validation_list(at) else {
        return Ok(query::InputEditor::Field);
    };
    // Excel enters a choice from a list written in the rule as if it had been typed, and copies the value
    // of a list of cells, so there text stays text (dc-w8t2e).
    let typed = host.validation_list_is_typed(at);
    let mut choices = Vec::with_capacity(list.len());
    for value in list {
        meter.work(1, 0, 0)?;
        let value = raw(&value);
        // A field's own choice for nothing comes last.
        if value == RawValue::Blank {
            continue;
        }
        let RawValue::Text(value) = value else {
            return Ok(query::InputEditor::Field);
        };
        let Ok(label) = String::from_utf16(&value) else {
            return Ok(query::InputEditor::Field);
        };
        choices.push(query::InputChoice { entry: if typed { label.clone() } else { format!("'{label}") }, label });
    }
    if allow_blank {
        choices.push(query::InputChoice { label: "Blank".into(), entry: String::new() });
    }
    Ok(if choices.is_empty() { query::InputEditor::Field } else { query::InputEditor::Choices(choices) })
}

fn column_entries(
    host: &HostState,
    at: CellKey,
    use_validation: bool,
    meter: &mut QueryWork,
) -> Result<query::ColumnEntryChoices, Refusal> {
    if use_validation && let Some((functions, chosen)) = calc_host::total_choices(host, at) {
        let functions = functions.into_iter().map(|(name, formula)| (name.to_owned(), formula)).collect();
        let totals = Some(query::TotalChoices { functions, chosen: chosen.map(|chosen| chosen as u32) });
        meter.charge_bytes(&totals)?;
        return Ok(query::ColumnEntryChoices { validation: false, typed: true, entries: Vec::new(), filter: None, totals });
    }
    if use_validation && host.validation(at).is_some_and(|rule| rule.dropdown) {
        let mut entries = Vec::new();
        for value in host.validation_list(at).unwrap_or_default() {
            let value = raw(&value);
            meter.work(1, 0, 0)?;
            meter.charge_bytes(&value)?;
            if !matches!(value, RawValue::Other { .. }) {
                entries.push(value);
            }
        }
        return Ok(query::ColumnEntryChoices {
            validation: true, typed: host.validation_list_is_typed(at), entries, filter: None, totals: None,
        });
    }

    if use_validation && let Some(area) = calc_host::filter_header_area(host, at) {
        batch::may_filter(host, at, false)?;
        meter.work(u64::from(area.row_count() - 1), 0, 0)?;
        let filter = crate::column_filter::choices(host, at, meter)?;
        return Ok(query::ColumnEntryChoices { validation: false, typed: false, entries: Vec::new(), filter: Some(filter), totals: None });
    }

    let area = calc_host::adjacent_column_area(host, at);
    meter.check()?;
    let mut entries = BTreeMap::new();
    for (key, input) in host.model().cells(area).into_iter().flatten() {
        meter.work(1, 0, 0)?;
        if key == at {
            continue;
        }
        if let CellInput::Text(value) = input {
            let text = value.text().utf16_code_units();
            if !text.is_empty() {
                let folded = String::from_utf16_lossy(text).to_lowercase();
                if let std::collections::btree_map::Entry::Vacant(entry) = entries.entry(folded) {
                    let value = RawValue::Text(text.to_vec());
                    meter.charge_bytes(&value)?;
                    entry.insert(value);
                }
            }
        }
    }
    Ok(query::ColumnEntryChoices { validation: false, typed: false, entries: entries.into_values().collect(), filter: None, totals: None })
}

fn pivot_items(
    host: &HostState,
    at: CellKey,
    field: Option<u32>,
    meter: &mut QueryWork,
) -> Result<query::PivotFilterChoices, Refusal> {
    batch::allowed(host, calc_host::value::GridArea::cell(at), calc_host::ProtectedEdit::PivotFilter)?;
    let choices = calc_host::pivot_field_choices(host, at, field.map(|field| field as usize))
        .map_err(|reason| Refusal::Excel { reason })?;
    meter.work(choices.items.len() as u64, 0, 0)?;
    let choices = query::PivotFilterChoices {
        fields: choices.fields.into_iter().map(|(field, name)| (field as u32, name)).collect(),
        field: choices.field as u32,
        items: choices.items.into_iter().map(|(position, text, shown)| (position as u32, text, shown)).collect(),
        content: crate::column_filter::content(choices.content),
        sort: choices.sort.map(|sort| match sort {
            calc_host::PivotSort::Manual => PivotSort::Manual,
            calc_host::PivotSort::Sorted { descending, by } => PivotSort::Sorted { descending, by },
        }),
        measures: choices.measures,
        by_label: choices.by_label,
        by_date: choices.by_date,
        by_value: choices.by_value,
        rules: choices.rules.into_iter().map(|rule| crate::pivot_rule::from_host(rule, |number| {
            let decimal = host.options().locale.as_ref().map_or(".", |profile| profile.decimal_separator);
            number.replacen('.', decimal, 1)
        })).collect(),
    };
    meter.charge_bytes(&choices)?;
    Ok(choices)
}

fn pivot_detail(host: &HostState, at: CellKey, meter: &mut QueryWork) -> Result<Option<PivotDetailColumns>, Refusal> {
    // Without "Use PivotTable" a double-click on a protected sheet does nothing, and says nothing.
    if batch::allowed(host, calc_host::value::GridArea::cell(at), calc_host::ProtectedEdit::PivotDetail).is_err() {
        return Ok(None);
    }
    let detail = match calc_host::pivot_detail(host, at) {
        Ok(detail) => detail,
        Err(calc_host::DetailRefusal::NoValue) => return Ok(None),
        Err(refused) => return Err(batch::detail_refusal(refused)),
    };
    meter.work((detail.rows.len() * detail.columns.len()) as u64, 0, 0)?;
    let contents = |texts: Vec<(u32, String)>| AutoFitContents {
        default_row_height: 15.0,
        normal_face: crate::cell_format::normal_face(host),
        samples: texts.into_iter().map(|(band, text)| AutoFitSample {
            band,
            text,
            font: Default::default(),
            face: None,
            borders: Default::default(),
            wrap_width: None,
            icon: false,
            arrow: None,
            turn: None,
            script: None,
            line: None,
        }).collect(),
    };
    let headers = detail.columns.iter().zip(1..).map(|(name, band)| (band, name.clone())).collect();
    let rows = (0..detail.columns.len()).zip(1..)
        .flat_map(|(column, band)| detail.longest_texts(host, column, 8).into_iter().map(move |text| (band, text)))
        .collect();
    let columns = PivotDetailColumns { headers: contents(headers), rows: contents(rows), empty: detail.rows.is_empty() };
    meter.charge_bytes(&columns)?;
    Ok(Some(columns))
}

pub(crate) fn raw(value: &CalcValue) -> RawValue {
    match value.core() {
        CoreValue::Number(value) => RawValue::Number {
            bits: value.to_bits(),
        },
        CoreValue::Text(value) => RawValue::Text(value.utf16_code_units().to_vec()),
        CoreValue::Logical(value) => RawValue::Logical(*value),
        CoreValue::Error(code) => RawValue::Error(code.excel_spelling().into()),
        CoreValue::Empty | CoreValue::Missing => RawValue::Blank,
        CoreValue::Array(array) => array.get(0, 0).map_or(RawValue::Blank, raw),
        CoreValue::Reference(_) => RawValue::Other {
            kind: "reference".into(),
            display: String::new(),
        },
    }
}

pub(crate) fn result_observation(result: Option<&calc_host::FormulaResult>) -> query::FormulaObservation {
    use calc_host::FormulaResult::{Calculated, FileCached, NotModeled};
    use query::ResultOrigin;

    let (value, origin) = match result {
        None => (None, ResultOrigin::None),
        Some(FileCached(cache)) => (Some(raw(&cache.value().to_value())), ResultOrigin::AsSaved),
        Some(Calculated { value, calculation }) => {
            let tick = calculation.tick().get();
            let origin = if calculation.held_by_circular_rule() {
                ResultOrigin::CircularHold { tick }
            } else if calculation.reads_external_links() {
                ResultOrigin::ExternalCache { tick }
            } else {
                ResultOrigin::Calculated { tick }
            };
            (Some(raw(value)), origin)
        }
        Some(NotModeled { calculation, .. }) => (
            None,
            ResultOrigin::Refused { tick: calculation.tick().get() },
        ),
    };
    query::FormulaObservation { value, origin }
}

pub(crate) fn anchor_source(state: &State, id: AnchorId) -> Result<SourceRef, Refusal> {
    let held = state.session(); let host = held.host();
    let anchor = host.model()
        .view_part()
        .anchor(id)
        .ok_or_else(|| invalid("The anchor does not exist"))?;
    if let Some((key, name)) = anchor.object_target() {
        let sheet = host.model().sheet_by_key(key)
            .filter(|sheet| host.has_named_chart(sheet.id(), name))
            .ok_or_else(|| invalid("The chart is unavailable"))?;
        return Ok(SourceRef::Object { sheet: Sheet::of(sheet.id()), name: name.into() });
    }
    if let Some(named) = anchor.named_target() {
        return named_anchor_source(host, named);
    }
    let area = anchor.area().ok_or_else(|| {
        invalid(match anchor.saved_area() {
            Some(_) => "The anchor is orphaned: its content is gone or matches more than one place",
            None => "The anchor is orphaned",
        })
    })?;
    Ok(if anchor.spill {
        SourceRef::Spill {
            anchor: Key::of(area.first()),
        }
    } else {
        batch::source_area(area)
    })
}

/// The source a name or table anchor follows, while it still exists in the workbook.
fn named_anchor_source(
    host: &calc_host::HostState,
    named: &calc_doc_model::NamedTarget,
) -> Result<SourceRef, Refusal> {
    use calc_doc_model::NamedTarget;
    match named {
        NamedTarget::Name { scope, name } => {
            let (model_scope, scope) = match scope {
                None => (calc_host::NameScope::Workbook, NameScope::Workbook),
                Some(key) => {
                    let sheet = host
                        .model()
                        .sheet_by_key(*key)
                        .ok_or_else(|| invalid("The name's sheet is unavailable"))?;
                    (
                        calc_host::NameScope::Sheet(sheet.id()),
                        NameScope::Sheet(Sheet::of(sheet.id())),
                    )
                }
            };
            host.model()
                .definitions()
                .name_table()
                .lookup(model_scope, name)
                .ok_or_else(|| invalid("The defined name is unavailable"))?;
            Ok(SourceRef::Name { scope, name: name.clone() })
        }
        NamedTarget::Table { name } => {
            let folded = calc_host::value::fold_workbook_name(name);
            host.model()
                .definitions()
                .tables()
                .iter()
                .find(|table| calc_host::value::fold_workbook_name(&table.display_name) == folded)
                .ok_or_else(|| invalid("The table is unavailable"))?;
            Ok(SourceRef::Table { name: name.clone(), part: TablePart::All })
        }
    }
}

pub(crate) fn verify_page_bindings(state: &State, page: &Page) -> Result<(), Refusal> {
    page.root.try_for_each_part(&mut |part, _, slots| {
        for (slot, bound) in slots {
            bound_source(state, bound).map_err(|error| match error {
                Refusal::Invalid { reason } => invalid(format!(
                    "{part} · {slot} · {} · {reason}",
                    bound.address
                )),
                error => error,
            })?;
        }
        Ok(())
    })
}

pub(crate) fn bound_source(state: &State, bound: &Bound) -> Result<SourceRef, Refusal> {
    let mut book = address_book(state);
    // A stored binding cannot take its sheet from the current selection.
    book.active = None;
    let source = anchor_source(state, bound.anchor).map_err(|_| invalid("Source missing"))?;
    // A relocated anchor stands at an address nobody confirmed: a page bound to the saved
    // address must not follow it silently (SKIN_ARCHITECTURE 12.2 step 3).
    if state
        .session()
        .host()
        .model()
        .view_part()
        .anchor(bound.anchor)
        .is_some_and(|anchor| matches!(anchor.resolution(), calc_doc_model::AnchorResolution::Relocated { .. }))
    {
        return Err(invalid("Source relocated: confirm its new location"));
    }
    if SourceRef::parse(&bound.address, Notation::A1, &book).ok().as_ref() != Some(&source) {
        return Err(invalid("Source missing"));
    }
    Ok(source)
}

/// What a page's value or input is bound to.
pub(crate) enum BoundSlot {
    Cell(CellKey),
    /// A defined name that calculates a value and stands for no cell.
    Name { scope: NameScope, name: String },
}

pub(crate) fn bound_slot(state: &State, bound: &Bound) -> Result<BoundSlot, Refusal> {
    match bound_source(state, bound)? {
        SourceRef::Cells { areas, .. } => {
            if let [area] = areas.as_slice()
                && area.0 == area.1
            {
                return cell(area.0).map(BoundSlot::Cell);
            }
        }
        SourceRef::Name { scope, name } => {
            let held = state.session(); let host = held.host();
            let id = crate::dependencies::lookup_name(host, &scope, &name)?;
            match host.stable_name_source(id) {
                Some((area, false)) if area.first() == area.last() => return Ok(BoundSlot::Cell(area.first())),
                Some(_) => {}
                None => return Ok(BoundSlot::Name { scope, name }),
            }
        }
        _ => {}
    }
    Err(invalid("A page input must bind to one cell"))
}

pub(crate) fn bound_cell(state: &State, bound: &Bound) -> Result<CellKey, Refusal> {
    match bound_slot(state, bound)? {
        BoundSlot::Cell(at) => Ok(at),
        BoundSlot::Name { .. } => Err(invalid("This needs a cell. The name stands for no cell.")),
    }
}

/// The entry a page's control starts from, and whether the page may change it.
fn bound_input(state: &State, bound: &Bound) -> Result<query::BoundInputFacts, Refusal> {
    let held = state.session(); let host = held.host();
    match bound_slot(state, bound)? {
        BoundSlot::Cell(at) => {
            let cell = host.model().cell(at);
            // A control works on the number: a range slider cannot stand at `50%`.
            let input = entry_text(cell);
            let is_formula = matches!(cell, Some(calc_doc_model::CellInput::Formula(_)));
            let writable = !state.read_only && !is_formula && batch::rules(&state.session(), at).is_ok();
            Ok(query::BoundInputFacts {
                input: if is_formula { host.shown_formula_text(at, &input) } else { input },
                writable,
            })
        }
        BoundSlot::Name { scope, name } => {
            let definition = crate::names::facts(host, &scope, &name)?.definition;
            let constant = crate::names::constant_entry(&definition.formula);
            // What the entry would write is prepared here and thrown away: the rules that refuse a change
            // to the name refuse it now.
            let writable = !state.read_only && constant.as_ref().is_some_and(|entry| {
                crate::names::constant_formula(entry)
                    .and_then(|formula| crate::names::prepare(state, scope.clone(), &calc_skin::NameChange::SetFormula {
                        name: name.clone(), formula, comment: None,
                    }, &[]))
                    .is_ok()
            });
            Ok(query::BoundInputFacts {
                input: constant.unwrap_or_else(|| calc_host::shown_name(host.model(), &definition.formula)),
                writable,
            })
        }
    }
}

/// The cells a defined name refers to, in the order its definition lists them.
fn name_areas(state: &State, scope: &NameScope, name: &str) -> Result<Vec<GridArea>, Refusal> {
    let held = state.session(); let host = held.host();
    let id = crate::dependencies::lookup_name(host, scope, name)?;
    if let Some((area, spill)) = host.stable_name_source(id) {
        let spilled = spill.then(|| host.spill_area(area.first())).flatten();
        return Ok(vec![spilled.unwrap_or(area)]);
    }
    // A name may also list several areas of one worksheet.
    let written = host.name_node(id).map(|node| node.definition().formula.clone()).unwrap_or_default();
    host.sheets()
        .iter()
        .find_map(|sheet| calc_host::print_references(host, sheet.id(), &written).ok())
        .ok_or_else(|| invalid(format!("{name} does not refer to a range of cells")))
}

pub(crate) fn source_areas(state: &State, source: &SourceRef) -> Result<Vec<GridArea>, Refusal> {
    let held = state.session(); let host = held.host();
    match source {
        SourceRef::Cells { sheet, areas } => {
            let id = checked_sheet(host, *sheet)?;
            let result = areas
                .iter()
                .copied()
                .map(grid_area)
                .collect::<Result<Vec<_>, _>>()?;
            if result.is_empty() || result.iter().any(|area| area.sheet() != id) {
                return Err(invalid("The source must specify areas on its worksheet"));
            }
            Ok(result)
        }
        SourceRef::Spill { anchor } => {
            let at = cell(*anchor)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            Ok(vec![
                host.spill_area(at).unwrap_or_else(|| GridArea::cell(at)),
            ])
        }
        SourceRef::Sheet(sheet) => Ok(vec![GridArea::full_sheet(checked_sheet(host, *sheet)?)]),
        SourceRef::Table { .. } => Ok(crate::rows::table_area(state, source)?
            .into_iter()
            .collect()),
        SourceRef::Name { scope, name } => name_areas(state, scope, name),
        SourceRef::Workbook => Ok(host
            .sheets()
            .iter()
            .map(|sheet| GridArea::full_sheet(sheet.id()))
            .collect()),
        _ => Err(unavailable(
            "dc-b67gh",
            "Resolving this source to worksheet cells",
        )),
    }
}

pub(crate) fn interest_areas(state: &State, interest: &Interest) -> Result<Vec<GridArea>, Refusal> {
    let held = state.session(); let host = held.host();
    match interest {
        Interest::Sheet(sheet) => Ok(host
            .used_area(checked_sheet(host, *sheet)?)
            .into_iter()
            .collect()),
        Interest::Selection => Ok(state.selection.areas.clone()),
        Interest::Anchors(ids) => {
            let areas = ids
                .iter()
                .map(|&id| source_areas(state, &anchor_source(state, id)?))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(areas.into_iter().flatten().collect())
        }
        _ => {
            let list = match interest {
                Interest::Area(area) => std::slice::from_ref(area),
                Interest::Areas(areas) => areas.as_slice(),
                _ => unreachable!("handled above"),
            };
            list.iter()
                .map(|&area| {
                    let area = grid_area(area)?;
                    checked_sheet(host, Sheet::of(area.sheet()))?;
                    Ok(area)
                })
                .collect()
        }
    }
}

pub(crate) fn invalidated(
    state: &State,
    query: &WorkbookQuery,
    footprint: Option<GridArea>,
    prior: Option<Stamp>,
    selection_changed: bool,
    rtd_changed: bool,
) -> bool {
    let Some(prior) = prior else { return true };
    let now = state.stamp();
    if now.workbook != prior.workbook {
        return true;
    }
    let authored = prior.model != now.model;
    let recalculated = prior.calc != now.calc;
    let presentation = prior.view != now.view;
    let intersects = |areas: &[GridArea], pending: bool| {
        let mut touches = state
            .touches
            .iter()
            .filter(|touch| touch.revision > prior.model)
            .peekable();
        if touches
            .peek()
            .is_none_or(|touch| touch.revision.0 != prior.model.0 + 1)
        {
            return authored;
        }
        // Under Manual calculation nothing follows that would tell of the formulas further on: they too are old now.
        let manual = pending && state.session().host().calc_mode() == calc_host::CalcMode::Manual;
        touches.any(|touch| {
            manual && !touch.pending.is_empty() || touch.areas.as_ref().is_none_or(|writes| {
                writes
                    .iter()
                    .any(|write| areas.iter().any(|area| area.intersection(*write).is_some()))
                    || (pending
                        && touch.pending.iter().any(|dirty| {
                            areas.iter().any(|area| area.intersection(*dirty).is_some())
                        }))
            })
        })
    };
    let scope_touched = || footprint.is_none_or(|area| intersects(&[area], false));
    let pending = || {
        state
            .touches
            .iter()
            .any(|touch| touch.revision > prior.model && !touch.pending.is_empty())
    };
    match query {
        WorkbookQuery::Rows { .. } | WorkbookQuery::Placement { .. } => {
            footprint.map_or(recalculated || authored, |area| {
                (authored && intersects(&[area], true))
                    || (recalculated && calculation_intersects(state, prior.calc, area))
            })
        }
        WorkbookQuery::NewSheetPlacement { .. } => authored,
        WorkbookQuery::Cells { interest } => {
            recalculated
                || (selection_changed && matches!(interest, Interest::Selection))
                || (presentation && matches!(interest, Interest::Anchors(_)))
                || (authored
                    && match interest_areas(state, interest) {
                        Ok(areas) if !matches!(interest, Interest::Sheet(_)) => {
                            intersects(&areas, true)
                                || areas.iter().any(|area| {
                                    let session = state.session();
                                    let definitions = session.host().model().definitions();
                                    // A rule, or the style of a table, can dress cells that the change did not write.
                                    definitions.conditional_rules(area.sheet()).iter()
                                        .any(|rule| rule.areas.iter().any(|range| area.intersection(*range).is_some()))
                                        // So does a sparkline whose numbers changed elsewhere.
                                        || definitions.sparklines(area.sheet()).iter().flat_map(|group| &group.sparklines)
                                            .filter_map(|line| session.host().sparkline_cell(area.sheet(), &line.cell))
                                            .any(|cell| area.contains(cell))
                                        || definitions.tables().iter().any(|table| area.intersection(table.area).is_some())
                                        || definitions.pivots().sheet(area.sheet()).is_some_and(|sheet| {
                                            sheet.tables.iter().any(|table| area.intersection(table.area).is_some())
                                        })
                                })
                        }
                        _ => true,
                    })
        }
        WorkbookQuery::Formula { at } => {
            authored
                && at.cell().is_none_or(|at| {
                    intersects(&[GridArea::cell(at)], false)
                        // A PivotTable's output changes without a write to its cells.
                        || state.session().host().model().definitions().pivots().sheet(at.sheet())
                            .is_some_and(|sheet| !sheet.tables.is_empty())
                })
        }
        WorkbookQuery::ReferenceOperands { .. } => authored,
        WorkbookQuery::DataEdge { .. } | WorkbookQuery::ColumnEntries { .. } | WorkbookQuery::PivotItems { .. }
        | WorkbookQuery::Pivot { .. } | WorkbookQuery::PivotItemFormulas { .. } | WorkbookQuery::PivotPages { .. } | WorkbookQuery::PivotCell { .. } | WorkbookQuery::PivotValue { .. } | WorkbookQuery::PivotDetail { .. } | WorkbookQuery::PivotColumns | WorkbookQuery::PivotLabel { .. } => authored || recalculated,
        WorkbookQuery::ExpressionTree { .. }
        | WorkbookQuery::TrialFor { .. }
        | WorkbookQuery::EvaluateDraftPart { .. } => {
            authored || recalculated || rtd_changed
        }
        WorkbookQuery::Geometry { .. } => authored || presentation,
        WorkbookQuery::AutomaticRowContents { .. } | WorkbookQuery::AutoFitContents { .. } => authored || presentation || recalculated || rtd_changed,
        WorkbookQuery::PrintPlan { .. } => authored,
        WorkbookQuery::PrintPreview { .. } | WorkbookQuery::PrintIgnoringArea { .. }
        | WorkbookQuery::PrintSelection { .. } => authored || presentation || recalculated || rtd_changed,
        WorkbookQuery::ViewPart => presentation || recalculated,
        WorkbookQuery::Notes { .. } => presentation,
        WorkbookQuery::Resolve { .. } => authored || selection_changed,
        WorkbookQuery::ResolveBound { .. } => authored || presentation,
        WorkbookQuery::ConsistentBindings { .. } => authored || presentation || recalculated || rtd_changed,
        WorkbookQuery::BoundInput { .. } => authored || presentation || recalculated,
        // A program can choose the processor, which only calculates.
        WorkbookQuery::Summary => authored || presentation || recalculated,
        WorkbookQuery::CloseSummary | WorkbookQuery::History => authored || presentation,
        WorkbookQuery::Proposals | WorkbookQuery::AgentChat => false,
        WorkbookQuery::AgentPage { .. } => authored || presentation || recalculated || rtd_changed,
        WorkbookQuery::Census { .. } | WorkbookQuery::Issues { .. } => {
            recalculated || rtd_changed || (authored && (scope_touched() || pending()))
        }
        WorkbookQuery::Inventory { .. } => authored && intersects(&[], false),
        WorkbookQuery::DefinedName { .. } => authored,
        WorkbookQuery::NameValue { .. } => authored || recalculated || rtd_changed,
        WorkbookQuery::ValidationSettings { .. } => authored,
        WorkbookQuery::CellFormat { .. } => authored || recalculated,
        // Protection can change without an authored edit (a macro's Protect), and the answer is two lookups.
        WorkbookQuery::EditPermissions { .. } => true,
        WorkbookQuery::FormatSample { .. } => authored || recalculated,
        WorkbookQuery::SpecialCells { .. } => authored || recalculated,
        WorkbookQuery::Find { .. } | WorkbookQuery::FindNext { .. } => authored || recalculated,
        WorkbookQuery::PageSetup { .. } => authored,
        // The theme is the file's.
        WorkbookQuery::ColorPalette => false,
        WorkbookQuery::TableStyles { .. } | WorkbookQuery::PivotStyles { .. } | WorkbookQuery::CellStyles { .. } | WorkbookQuery::ChartColors { .. } => authored,
        WorkbookQuery::ChartStyles { .. } | WorkbookQuery::ChartLayouts { .. } => authored || recalculated,
        WorkbookQuery::ReviewedCells | WorkbookQuery::Comments { .. } | WorkbookQuery::SparklineSources { .. } | WorkbookQuery::SparklineStyles { .. } => authored,
        WorkbookQuery::DuplicateRows { .. } | WorkbookQuery::InvalidCells { .. } => authored || recalculated,
        WorkbookQuery::Statistics { .. } => authored,
        // It is asked once, when a key puts it into an entry.
        WorkbookQuery::NowText { .. } => false,
        // Any of them may have changed.
        WorkbookQuery::OpenWorkbooks => true,
        WorkbookQuery::WatchedCells => authored || recalculated || rtd_changed,
        // So are the properties, and nothing here edits them.
        WorkbookQuery::Properties => false,
        // `Connection::next_frame` watches the add-ins' own revision.
        WorkbookQuery::Addins => false,
        // `Connection::next_frame` watches the functions' own revision. Names, macros and descriptions are the workbook's.
        WorkbookQuery::Functions => authored,
        WorkbookQuery::ConditionalRules { .. } => authored,
        WorkbookQuery::ValidationRule { .. } => authored,
        WorkbookQuery::FormulaNames { .. } => authored,
        WorkbookQuery::SpillBlockers { .. } => authored || recalculated,
        WorkbookQuery::Structure { scope } => {
            (authored && scope_touched())
                || (recalculated && matches!(scope, SourceRef::Spill { .. }))
        }
        WorkbookQuery::InputCandidates { .. } | WorkbookQuery::OutputCandidates { .. } => {
            authored || recalculated
        }
        WorkbookQuery::CalculationScope { .. } => authored || presentation || recalculated,
        WorkbookQuery::Objects { .. } => authored || recalculated || rtd_changed,
        WorkbookQuery::ChartImage { comparison, .. } => {
            authored || recalculated || rtd_changed || (comparison.is_some() && presentation)
        }
        WorkbookQuery::NumericComparison { .. } => authored || presentation || recalculated || rtd_changed,
        WorkbookQuery::Sources | WorkbookQuery::Contributions { .. } => {
            authored || recalculated || rtd_changed
        }
        WorkbookQuery::Deps { .. } => authored || recalculated,
        WorkbookQuery::DependencyAtlas | WorkbookQuery::CompareCells { .. } => authored || recalculated,
        WorkbookQuery::SelectionStats { .. } => authored || recalculated || rtd_changed,
        WorkbookQuery::PivotFreshness { .. } => authored || recalculated,
        WorkbookQuery::CalcState => true,
        WorkbookQuery::CalcChanges | WorkbookQuery::CalcIteration | WorkbookQuery::CalcExecution => recalculated,
        WorkbookQuery::Responses { .. } | WorkbookQuery::Trials { .. } | WorkbookQuery::FastCalc { .. } | WorkbookQuery::GoalSeek { .. } => authored || recalculated || rtd_changed,
        WorkbookQuery::Drivers { .. } => authored || recalculated,
        WorkbookQuery::ScenarioCases { .. } => authored,
        WorkbookQuery::Rules { .. } => authored || recalculated,
    }
}

fn calculation_intersects(state: &State, prior: CalcGeneration, area: GridArea) -> bool {
    let mut next = prior.0 + 1;
    for touch in state
        .calc_touches
        .iter()
        .filter(|touch| touch.generation > prior)
    {
        if touch.generation.0 != next
            || touch.areas.as_ref().is_none_or(|areas| {
                areas
                    .iter()
                    .any(|&changed| area.intersection(changed).is_some())
            })
        {
            return true;
        }
        next += 1;
    }
    next != state.stamp().calc.0 + 1
}

pub(crate) fn own_processor(chosen: calc_skin::Processor) -> calc_func::Processor {
    match chosen {
        calc_skin::Processor::This => calc_func::Processor::This,
        calc_skin::Processor::Intel => calc_func::Processor::Intel,
        calc_skin::Processor::Amd => calc_func::Processor::Amd,
    }
}

fn processor(state: &State) -> calc_skin::ProcessorFacts {
    use calc_func::Processor as Own;
    let shown = |own| match own {
        Own::Intel => calc_skin::Processor::Intel,
        Own::Amd => calc_skin::Processor::Amd,
        Own::This | Own::Default => calc_skin::Processor::This,
    };
    calc_skin::ProcessorFacts {
        in_use: shown(state.runtime.processor()),
        this_available: Own::This.numeric_mode().is_ok(),
        default: Own::Default.numeric_mode().ok().map(|mode| shown(Own::in_use(&mode))),
    }
}

pub(crate) fn footprint(state: &State, query: &WorkbookQuery) -> Option<GridArea> {
    match query {
        WorkbookQuery::Rows { source, .. } => crate::rows::footprint(state, source).ok(),
        WorkbookQuery::Placement { sheet, kind, .. } => {
            Some(crate::placement::footprint(*sheet, *kind))
        }
        WorkbookQuery::Census { scope }
        | WorkbookQuery::Issues { scope }
        | WorkbookQuery::InputCandidates { scope }
        | WorkbookQuery::OutputCandidates { scope }
        | WorkbookQuery::Structure { scope } => {
            let areas = source_areas(state, scope).ok()?;
            match areas.as_slice() {
                [area] => Some(*area),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Admission and checkpoints for queries that scan beyond the returned window.
pub(crate) struct QueryWork {
    limit: Budget,
    pub(crate) counts: Budget,
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
    #[cfg(target_arch = "wasm32")]
    started: f64,
    alternative: &'static str,
}

impl QueryWork {
    pub(crate) fn new(limit: Budget, alternative: &'static str) -> Self {
        Self::scan(
            Budget {
                cells: limit.cells.min(MAX_QUERY_CELLS),
                nodes: limit.nodes.min(MAX_QUERY_CELLS),
                ..limit
            },
            alternative,
        )
    }

    pub(crate) fn scan(limit: Budget, alternative: &'static str) -> Self {
        Self {
            limit: Budget {
                bytes: limit
                    .bytes
                    .min(calc_skin::tiles::MAX_PUBLICATION_BYTES as u64),
                ..limit
            },
            counts: Budget {
                cells: 0,
                nodes: 0,
                edges: 0,
                bytes: 0,
                millis: 0,
            },
            #[cfg(not(target_arch = "wasm32"))]
            started: std::time::Instant::now(),
            #[cfg(target_arch = "wasm32")]
            started: js_sys::Date::now(),
            alternative,
        }
    }

    pub(crate) fn check(&mut self) -> Result<(), Refusal> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.counts.millis = self.started.elapsed().as_millis() as u64;
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.counts.millis = (js_sys::Date::now() - self.started) as u64;
        }
        if self.counts.cells > self.limit.cells
            || self.counts.nodes > self.limit.nodes
            || self.counts.edges > self.limit.edges
            || self.counts.bytes > self.limit.bytes
            || self.limit.millis == 0
            || self.counts.millis > self.limit.millis
        {
            return Err(Refusal::OverBudget {
                counts: self.counts,
                alternatives: vec![self.alternative.into()],
            });
        }
        Ok(())
    }

    pub(crate) fn charge_bytes(&mut self, value: &impl Serialize) -> Result<(), Refusal> {
        let bytes = serde_json::to_vec(value)
            .map_err(|error| Refusal::Transport(error.to_string()))?.len() as u64;
        self.charge_payload(bytes)
    }

    pub(crate) fn charge_payload(&mut self, bytes: u64) -> Result<(), Refusal> {
        self.counts.bytes = self.counts.bytes.saturating_add(bytes);
        self.check()
    }

    pub(crate) fn remaining(&mut self) -> Result<Budget, Refusal> {
        self.check()?;
        Ok(Budget {
            cells: self.limit.cells - self.counts.cells,
            nodes: self.limit.nodes - self.counts.nodes,
            edges: self.limit.edges - self.counts.edges,
            bytes: self.limit.bytes - self.counts.bytes,
            millis: self.limit.millis - self.counts.millis,
        })
    }

    pub(crate) fn work(&mut self, cells: u64, nodes: u64, edges: u64) -> Result<(), Refusal> {
        self.counts.cells = self.counts.cells.saturating_add(cells);
        self.counts.nodes = self.counts.nodes.saturating_add(nodes);
        self.counts.edges = self.counts.edges.saturating_add(edges);
        self.check()
    }
}

pub(crate) fn over_budget(cells: u64, bytes: u64) -> Refusal {
    Refusal::OverBudget {
        counts: Budget {
            cells,
            nodes: 0,
            edges: 0,
            bytes,
            millis: 0,
        },
        alternatives: vec!["Choose a smaller worksheet area".into()],
    }
}

pub(crate) fn area_size(areas: &[GridArea], budget: Budget) -> Result<(), Refusal> {
    let count = areas
        .iter()
        .fold(0u64, |n, area| n.saturating_add(area.cell_count()));
    if count > budget.cells.min(MAX_WINDOW_CELLS) {
        return Err(over_budget(count, 0));
    }
    Ok(())
}

/// What a cell's note, or its comment with the replies, says. The text takes its size from `left`; one that is too long
/// is left out.
fn cell_review(notes: &[&calc_host::ReviewNote], left: &mut usize) -> CellReview {
    let look = note_look(notes[0]);
    let bytes = notes.iter().fold(64 + look.as_ref().map_or(0, |look| look.retained_bytes()), |n, note| {
        n.saturating_add(CellReview::message_bytes(&note.author, &note.text))
    });
    let messages = if bytes <= (*left).min(calc_skin::tiles::MAX_TILE_BYTES / 2) {
        *left -= bytes;
        notes.iter().map(|note| ReviewMessage { author: note.author.clone(), text: note.text.clone() }).collect()
    } else {
        Vec::new()
    };
    CellReview {
        threaded: notes[0].source.as_ref().is_some_and(calc_host::ReviewSource::threaded),
        look: look.filter(|_| !messages.is_empty()).map(Box::new),
        messages,
        shown: notes[0].shown,
    }
}

/// The box of a note on the sheet; `None` for a comment, which has none.
pub(crate) fn note_look(note: &calc_host::ReviewNote) -> Option<calc_skin::NoteLook> {
    if note.source.as_ref().is_some_and(calc_host::ReviewSource::threaded) {
        return None;
    }
    let frame = calc_host::note_frame(note);
    let [left, dx, top, dy, right, dx2, bottom, dy2] = frame.anchor(note.at);
    let corner = |column: u32, dx, row: u32, dy| {
        let Key(sheet, generation, ..) = Key::of(note.at);
        calc_skin::NoteCorner { cell: Key(sheet, generation, row + 1, column + 1), dx, dy }
    };
    // A new note's text is 9 points; the color of a run is a fixed one.
    let plain = |style: &calc_host::NoteStyle| calc_skin::NoteRun {
        bold: style.bold,
        italic: style.italic,
        underline: style.underline,
        strike: style.strike,
        color: style.color.as_deref().and_then(rgb_of),
        size: style.size.clone().filter(|size| size != "9" && size.parse::<f64>().is_ok_and(|size| size > 0.)),
        ..Default::default()
    };
    let spans = if note.valid_spans() { &note.spans[..] } else { &[] };
    let runs = spans.iter()
        .map(|span| calc_skin::NoteRun { start: span.start, end: span.end, ..plain(&span.style) })
        .filter(|run| *run != calc_skin::NoteRun { start: run.start, end: run.end, ..Default::default() })
        .collect();
    Some(calc_skin::NoteLook { from: corner(left, dx, top, dy), to: corner(right, dx2, bottom, dy2), fill: frame.fill, runs })
}

/// `RRGGBB` of a color a file states with or without its opacity.
fn rgb_of(color: &str) -> Option<String> {
    let hex = color.trim_start_matches('#');
    let hex = hex.get(hex.len().checked_sub(6)?..)?;
    hex.bytes().all(|digit| digit.is_ascii_hexdigit()).then(|| hex.to_ascii_uppercase())
}

fn project_window(
    state: &State,
    interest: &Interest,
    budget: Budget,
) -> Result<CellWindow, Refusal> {
    let areas = interest_areas(state, interest)?;
    let held = state.session(); let host = held.host();
    let page = project_areas(host, &areas, budget)?;
    Ok(display_window(host, areas, &page, budget))
}

fn display_window(host: &HostState, areas: Vec<GridArea>, page: &calc_host::ProjectionPage, budget: Budget) -> CellWindow {
    let mut conditional = BTreeMap::new();
    let mut table_looks = BTreeMap::new();
    let pivots = host.model().definitions().pivots();
    let includes_pivot = areas.iter().any(|area| {
        pivots.sheet(area.sheet()).is_some_and(|sheet| {
            sheet.tables.iter().any(|table| table.area.intersection(*area).is_some())
        })
    });
    // The reference describes the retained layout, even before the host publishes a pivot value.
    // Keep room in the query budget for ordinary cell contents.
    let mut pivot_bytes = if includes_pivot {
        (budget.bytes / 2).min(2 * 1024 * 1024) as usize
    } else {
        0
    };
    let links: Vec<_> = host.model().definitions().all_review_links()
        .flat_map(|(_, links)| links)
        .filter(|link| areas.iter().any(|area| area.intersection(link.area).is_some()))
        .collect();
    let mut link_bytes = (budget.bytes / 4).min(1024 * 1024) as usize;
    let mut reviews = BTreeMap::<_, Vec<_>>::new();
    for (_, notes) in host.model().definitions().all_review_notes() {
        for note in notes {
            if !note.compatibility && areas.iter().any(|area| area.contains(note.at)) {
                reviews.entry(note.at).or_default().push(note);
            }
        }
    }
    let mut review_bytes = (budget.bytes / 4).min(1024 * 1024) as usize;
    let low_rows = low_rows(host, &areas);
    let mut sparklines = crate::sparklines::shown(host, &areas);
    let cells = page
        .cells()
        .iter()
        .filter_map(|projected| {
            let at = projected.at();
            let formats = conditional.entry(at.sheet()).or_insert_with(|| host.conditional_formats(at.sheet()));
            let look = formats.look(host, at);
            let style = table_looks.entry(at.sheet()).or_insert_with(|| host.table_looks(at.sheet())).look(host, at);
            let visible = !matches!(projected.value(), ProjectedValue::Empty)
                || host.cell_style(at) != 0 || look.is_some() || style.is_some();
            let pivot_reference = (pivot_bytes > 0)
                .then(|| calc_host::pivot_data_reference(host, at))
                .flatten()
                .map(|reference| PivotReference {
                    anchor: Key::of(reference.anchor),
                    measure: reference.measure,
                    items: reference.items.into_iter().map(|(field, item)| (field, raw(&item))).collect(),
                })
                .filter(|reference| {
                    let bytes = reference.retained_bytes();
                    if bytes > pivot_bytes.min(calc_skin::tiles::MAX_TILE_BYTES / 8) {
                        return false;
                    }
                    pivot_bytes -= bytes;
                    true
                });
            let hyperlink = (link_bytes > 0)
                .then(|| links.iter().find(|link| link.area.contains(at)))
                .flatten()
                .and_then(|link| {
                    let target = match (&link.target, &link.location) {
                        (Some(address), location) => calc_skin::HyperlinkTarget::External {
                            address: address.clone(), location: location.clone(),
                        },
                        (None, Some(location)) => calc_skin::HyperlinkTarget::Internal(location.clone()),
                        (None, None) => return None,
                    };
                    let hyperlink = calc_skin::CellHyperlink { target, tooltip: link.tooltip.clone() };
                    let bytes = hyperlink.retained_bytes();
                    if bytes > link_bytes.min(calc_skin::tiles::MAX_TILE_BYTES / 8) {
                        return None;
                    }
                    link_bytes -= bytes;
                    Some(hyperlink)
                });
            let review = reviews.remove(&at).map(|notes| Box::new(cell_review(&notes, &mut review_bytes)));
            let sparkline = sparklines.remove(&at);
            (visible || sparkline.is_some() || pivot_reference.is_some() || hyperlink.is_some() || review.is_some()).then(|| {
                let mut cell = show_cell_with(host, projected, style.as_ref(), look.as_ref());
                cell.hyperlink = hyperlink;
                cell.review = review;
                if sparkline.is_some() {
                    cell.mark.get_or_insert_default().sparkline = sparkline;
                }
                if includes_pivot && let Some(expander) = expander(host, at) {
                    cell.mark.get_or_insert_default().expander = Some(expander);
                }
                cell.pivot_reference = pivot_reference;
                cell.row_face = low_rows.get(&(at.sheet(), at.row())).filter(|face| {
                    cell.alignment.vertical == calc_skin::VerticalAlignment::Bottom
                        && cell.face.as_ref().is_none_or(|own| own.descent(1.) < face.descent(1.))
                }).cloned().map(Box::new);
                cell
            })
        })
        .collect();
    CellWindow {
        areas: areas.into_iter().map(Area::of).collect(),
        cells,
    }
}

/// The rows of `areas` with bottom-aligned content whose face reaches lower than the Normal style's, and the lowest
/// such face. Every cell of the row counts, also outside the areas: the text must not move as the sheet scrolls.
fn low_rows(host: &HostState, areas: &[GridArea]) -> BTreeMap<(calc_host::value::SheetId, u32), calc_skin::CellFace> {
    let mut rows = BTreeMap::new();
    let normal = crate::cell_format::normal_face(host).map_or(4., |face| face.descent(1.));
    let low: Vec<_> = (0..host.styles().cell_formats.len())
        .map(|style| crate::cell_format::cell_face(host, style as u32).filter(|face| face.descent(1.) > normal))
        .collect();
    if low.iter().all(Option::is_none) {
        return rows;
    }
    let wanted: BTreeSet<_> = areas.iter()
        .flat_map(|area| (area.first().row()..=area.last().row()).map(|row| (area.sheet(), row)))
        .collect();
    for (sheet, row) in wanted {
        let whole = GridArea::full_sheet(sheet);
        let (Ok(first), Ok(last)) = (
            CellKey::new(sheet, row, whole.first().column()), CellKey::new(sheet, row, whole.last().column()),
        ) else { continue };
        let Ok(line) = GridArea::new(first, last) else { continue };
        let mut lowest: Option<&calc_skin::CellFace> = None;
        for (at, _) in host.model().cells(line).into_iter().flatten() {
            let Some(face) = low.get(host.cell_style(at) as usize).and_then(Option::as_ref) else { continue };
            let bottom = host.cell_alignment(at).and_then(|alignment| alignment.vertical.as_deref()).is_none_or(|v| v == "bottom");
            if bottom && lowest.is_none_or(|other| face.descent(1.) > other.descent(1.)) {
                lowest = Some(face);
            }
        }
        if let Some(face) = lowest {
            rows.insert((sheet, row), face.clone());
        }
    }
    rows
}

pub(crate) fn project_areas(
    host: &HostState,
    areas: &[GridArea],
    budget: Budget,
) -> Result<calc_host::ProjectionPage, Refusal> {
    area_size(areas, budget)?;
    project_checked(host, areas)
}

/// The cells of areas whose size the caller has checked.
fn project_checked(host: &HostState, areas: &[GridArea]) -> Result<calc_host::ProjectionPage, Refusal> {
    let mut keys = BTreeSet::new();
    for area in areas {
        for row in area.first().row()..=area.last().row() {
            for column in area.first().column()..=area.last().column() {
                keys.insert(
                    CellKey::new(area.sheet(), row, column).expect("within the checked area"),
                );
            }
        }
    }
    calc_host::project(
        host,
        &ProjectionRequest {
            cells: keys.into_iter().collect(),
        },
    )
    .map_err(|error| invalid(error.to_string()))
}

fn trial_for(state: &State, at: Key, budget: Budget) -> Result<Trial, Refusal> {
    let held = state.session(); let host = held.host();
    let cell = cell(at)?;
    checked_sheet(host, Sheet::of(cell.sheet()))?;
    let input = host.model().cell(cell);
    let mut trial = Trial::default();
    if let Some(profile) = host.options().locale {
        trial.culture = profile.id.stable_name().into();
    }
    if let Some(format) = host.number_format(cell) {
        trial.number_format = format.into();
    }
    let precedents = if matches!(input, Some(calc_doc_model::CellInput::Formula(_))) {
        trial.formula = host.shown_formula_text(cell, &entry_text(input));
        let areas = host.precedents(cell)
            .ok_or_else(|| invalid("Calculate the workbook to capture this formula's inputs."))?;
        if areas.iter().any(|area| area.contains(cell)) {
            return Err(unavailable("dc-s2xup", "Explorer trial with a circular caller"));
        }
        if areas.len() as u64 > budget.edges {
            return Err(over_budget(areas.len() as u64, 0));
        }
        let page = project_areas(host, &areas, budget)?;
        page.cells()
            .iter()
            .map(|cell| {
                let (value, provenance) = shown_value(state, cell.value());
                SnapshotCell {
                    at: Key::of(cell.at()),
                    shown: Shown {
                        value: value.as_ref().map_or(RawValue::Blank, raw),
                        provenance,
                    },
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    trial.caller = Some(CallerSnapshot {
        at,
        stamp: state.stamp(),
        date_1904: host.declared_date1904(),
        precedents,
        sheets: host.sheets().iter().filter(|sheet| sheet.kind() == SheetKind::Worksheet)
            .map(|sheet| CallerSheet {
                sheet: Sheet::of(sheet.id()),
                name: sheet.name().text().to_string_lossy(),
            })
            .collect(),
    });
    Ok(trial)
}

pub(crate) fn shown_value(
    state: &State,
    value: &ProjectedValue,
) -> (Option<CalcValue>, Provenance) {
    shown_value_for(state.session().host(), value)
}

pub(crate) fn shown_value_for(
    host: &calc_host::HostState,
    value: &ProjectedValue,
) -> (Option<CalcValue>, Provenance) {
    let stamp = host.skin_stamp();
    match value {
        ProjectedValue::Empty => (None, Provenance::Empty),
        ProjectedValue::Literal(value) => (Some(value.clone()), Provenance::Literal),
        ProjectedValue::FileCached(cache) => (Some(cache.value().to_value()), Provenance::AsSaved),
        ProjectedValue::Calculated { value, calculation } => {
            let provenance = if calculation.held_by_circular_rule() {
                Provenance::Stale {
                    since: stamp.model,
                    cause: StaleCause::CircularHold,
                }
            } else if calculation.reads_external_links() {
                Provenance::External {
                    source: "Workbook link cache".into(),
                    observed_at: None,
                }
            } else {
                Provenance::Calculated { calc: stamp.calc }
            };
            (Some(value.clone()), provenance)
        }
        ProjectedValue::NotModeled { refusal, .. } => (
            None,
            Provenance::Refused {
                owner: "dc-b67gh".into(),
                reason: calc_host::calculation_reason(refusal),
            },
        ),
        ProjectedValue::Stale(stale) => {
            let cause = if matches!(stale.cause(), calc_host::StaleCause::RecalcFailed | calc_host::StaleCause::InterruptedAsync) {
                StaleCause::CalcFailed
            } else if host.calc_mode() == calc_host::CalcMode::Manual
                || host.calc_mode() == calc_host::CalcMode::AutomaticExceptTables && !host.has_pending_calculation() && host.pending_async().is_empty()
            {
                StaleCause::ManualMode
            } else {
                StaleCause::Calculating
            };
            (
                stale.displayed_value(),
                Provenance::Stale {
                    since: stamp.model,
                    cause,
                },
            )
        }
    }
}

pub(crate) fn rgb_channels(color: &str) -> Option<[u8; 3]> {
    let hex = color.trim_start_matches('#');
    if !matches!(hex.len(), 6 | 8) {
        return None;
    }
    let [_, red, green, blue] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    Some([red, green, blue])
}

fn cell_borders(host: &HostState, style: u32) -> CellBorders {
    calc_host::border_for_style(host.styles(), style).ok().flatten()
        .map(|border| shown_borders(host, &border)).unwrap_or_default()
}

fn shown_borders(host: &HostState, border: &calc_doc_model::Border) -> CellBorders {
    let stroke = |edge: &Option<calc_doc_model::BorderEdge>| {
        let edge = edge.as_ref()?;
        let style = edge.style.as_deref()?;
        let line = calc_skin::BorderLine::named(style).filter(|line| *line != calc_skin::BorderLine::None)?;
        let rgb = if let Some(color) = edge.color.as_ref().filter(|color| !color.auto) {
            Some(rgb_channels(&host.resolved_style_color(color)?)?)
        } else {
            None
        };
        Some(match (line, rgb) {
            (calc_skin::BorderLine::Thick, rgb) => CellBorder::Thick { rgb },
            (calc_skin::BorderLine::Double, rgb) => CellBorder::Double { rgb },
            (calc_skin::BorderLine::Thin, Some(rgb)) => CellBorder::Rgb(rgb),
            (calc_skin::BorderLine::Thin, None) => CellBorder::Automatic,
            (line, rgb) => CellBorder::Line { line, rgb },
        })
    };
    CellBorders {
        top: stroke(&border.top),
        right: stroke(&border.right),
        bottom: stroke(&border.bottom),
        left: stroke(&border.left),
    }
}

/// The sides of `upper`, and those of `lower` where it has none.
fn over(upper: CellBorders, lower: CellBorders) -> CellBorders {
    CellBorders {
        top: upper.top.or(lower.top),
        right: upper.right.or(lower.right),
        bottom: upper.bottom.or(lower.bottom),
        left: upper.left.or(lower.left),
    }
}

pub(crate) fn dress_font(font: &mut CellFontEffects, look: &calc_host::CellLook) {
    font.bold = look.bold.unwrap_or(font.bold);
    font.italic = look.italic.unwrap_or(font.italic);
    font.strikethrough = look.strike.unwrap_or(font.strikethrough);
    match look.underline {
        Some(calc_host::LookUnderline::Single) => font.underline = Some(calc_skin::UnderlineStyle::Single),
        Some(calc_host::LookUnderline::Double) => font.underline = Some(calc_skin::UnderlineStyle::Double),
        Some(calc_host::LookUnderline::None) => font.underline = None,
        None => {}
    }
}

pub(crate) fn show_cell(state: &State, projected: &ProjectedCell) -> WorkbookCell {
    show_cell_with(state.session().host(), projected, None, None)
}

/// Shows cells outside the worksheet, on a page or in a list: as their conditional formats have them, because a currency
/// or a color that a rule gives belongs to what the cell says.
pub(crate) struct Shower<'a> {
    host: &'a calc_host::HostState,
    conditional: BTreeMap<calc_host::value::SheetId, calc_host::ConditionalFormats>,
}

impl<'a> Shower<'a> {
    pub(crate) fn new(host: &'a calc_host::HostState) -> Self {
        Self { host, conditional: BTreeMap::new() }
    }

    pub(crate) fn show(&mut self, projected: &ProjectedCell) -> WorkbookCell {
        let at = projected.at();
        let formats = self.conditional.entry(at.sheet()).or_insert_with(|| self.host.conditional_formats(at.sheet()));
        show_cell_with(self.host, projected, None, formats.look(self.host, at).as_ref())
    }
}

/// The cell as `table`, the style of its table, and `look`, its conditional formats, dress it.
fn show_cell_with(
    host: &calc_host::HostState,
    projected: &ProjectedCell,
    table: Option<&calc_host::StyleLook>,
    look: Option<&calc_host::CellLook>,
) -> WorkbookCell {
    let at = projected.at();
    let (value, mut provenance) = shown_value_for(host, projected.value());
    // Only what the person sees: sorting, for one, takes a saved value as it is.
    if provenance == Provenance::AsSaved
        && host.calc_mode() == calc_host::CalcMode::Manual
        && host.saved_value_is_stale(at)
    {
        provenance = Provenance::Stale { since: host.skin_stamp().model, cause: StaleCause::ManualMode };
    }
    // A page tells a formula by its `=`, so a text that reads as something else has its apostrophe here.
    let input = match projected.input() {
        text @ Some(calc_doc_model::CellInput::Text(_)) if host.number_format(at) != Some("@") => entry_text(text),
        input => edited_text(host, at, input),
    };
    let formula = matches!(
        projected.input(),
        Some(calc_doc_model::CellInput::Formula(_))
    );
    let input = if formula {
        host.shown_formula_text(at, &input)
    } else if projected.input().is_none() {
        // What a data table fills shows its `=TABLE(…)`.
        host.shown_formula(at).unwrap_or(input)
    } else {
        input
    };
    let locale = host.options().locale.as_ref();
    let number_format = look.and_then(|look| look.number_format.as_deref()).or_else(|| host.number_format(at));
    // The colour a number format's section names (`[Red]`) is drawn over the font's own.
    let section_color = value.as_ref().zip(number_format).and_then(|(value, code)| calc_func::cell_color(code, value))
        .and_then(|color| match color {
            calc_func::FormatColor::Palette(index) => host.indexed_color(u32::from(index) + 7).as_deref().and_then(rgb_channels),
            named => rgb_channels(named.rgb().trim_start_matches('#')),
        });
    let text = value.as_ref().map_or_else(String::new, |value| {
        if let Some(alt) = value.image_value() {
            return alt.alt_text.clone().unwrap_or_default();
        }
        let Some((profile, code)) = locale.zip(number_format) else {
            return calc_formula_kernel::result::shown(value, locale);
        };
        let system = if host.declared_date1904() {
            calc_func::locale::DateSystem::System1904
        } else {
            calc_func::locale::DateSystem::System1900
        };
        match calc_func::cell_text(profile, system, value, code) {
            Ok(text) => text,
            Err(calc_func::CellFormatError::Unshowable) => "#####".into(),
            Err(calc_func::CellFormatError::NotModelled) => {
                calc_formula_kernel::result::shown(value, locale)
            }
        }
    });
    let spill = projected.spill().map(|spill| match spill {
        calc_host::ProjectedSpill::Filled(area) => SpillExtent::Filled(Area::of(area)),
        calc_host::ProjectedSpill::Blocked(area) => SpillExtent::Blocked(Area::of(area)),
    });
    let style = host.cell_style(at);
    let alignment = host.cell_alignment(at);
    let value = value.as_ref().map_or(RawValue::Blank, raw);
    let (mut font_effects, mut font_color, mut solid_fill) = crate::cell_format::grid_style(host, style);
    let mut fill_art = crate::cell_format::fill_art(host, style);
    let channels = |color: &calc_host::LookColor| match color {
        calc_host::LookColor::Rgb(rgb) => rgb_channels(rgb),
        calc_host::LookColor::Indexed(index) => host.indexed_color(*index).as_deref().and_then(rgb_channels),
    };
    let mut borders = cell_borders(host, style);
    match table {
        Some(calc_host::StyleLook::Under(look)) => {
            // What the cell's font shares with the Normal style is not its own: the table decides that.
            let (normal, normal_color, _) = crate::cell_format::grid_style(host, 0);
            let mut dressed = font_effects;
            dress_font(&mut dressed, look);
            if font_effects.bold == normal.bold { font_effects.bold = dressed.bold; }
            if font_effects.italic == normal.italic { font_effects.italic = dressed.italic; }
            if font_effects.underline == normal.underline { font_effects.underline = dressed.underline; }
            if font_effects.strikethrough == normal.strikethrough { font_effects.strikethrough = dressed.strikethrough; }
            if font_color == normal_color {
                font_color = look.font_color.as_ref().and_then(channels).or(font_color);
            }
            if solid_fill.is_none() && fill_art.is_none() {
                solid_fill = look.fill.as_ref().and_then(channels);
            }
            if let Some(border) = &look.border {
                borders = over(borders, shown_borders(host, border));
            }
        }
        Some(calc_host::StyleLook::Over(look)) => {
            dress_font(&mut font_effects, look);
            font_color = look.font_color.as_ref().and_then(channels).or(font_color);
            if let Some(fill) = look.fill.as_ref().and_then(channels) {
                solid_fill = Some(fill);
                fill_art = None;
            }
            if let Some(border) = &look.border {
                borders = over(shown_borders(host, border), borders);
            }
        }
        None => {}
    }
    if let Some(look) = look {
        dress_font(&mut font_effects, look);
        if let Some(border) = &look.border {
            borders = over(shown_borders(host, border), borders);
        }
    }
    let conditional_ink = look.and_then(|look| look.font_color.as_ref()).and_then(channels);
    let font_color = conditional_ink.or(section_color).or(font_color);
    let mut mark = look.and_then(|look| {
        let bar = look.bar.as_ref().and_then(|bar| {
            Some(calc_skin::DataBar {
                fraction: bar.fraction as f32,
                rgb: bar.color.as_ref().and_then(channels)?,
                gradient: bar.gradient,
                axis: bar.axis.map(|at| at as f32),
                axis_rgb: bar.axis_color.as_ref().and_then(channels),
                negative: bar.negative,
                border: bar.border.as_ref().and_then(channels),
                right_to_left: bar.right_to_left,
            })
        });
        let icon = look.icon.as_ref().filter(|icon| icon.is_drawn()).map(|icon| calc_skin::CellIcon {
            set: icon.set.clone(),
            index: icon.index as u8,
        });
        let hides_text = look.bar.as_ref().is_some_and(|bar| !bar.show_value) || look.icon.as_ref().is_some_and(|icon| !icon.show_value);
        (bar.is_some() || icon.is_some() || hides_text).then(|| {
            Box::new(calc_skin::CellMark {
                hides_text,
                bar,
                icon,
                sparkline: None,
                checkbox: None,
                expander: None,
            })
        })
    });
    // A value that is neither TRUE nor FALSE shows as it is.
    if host.style_checkbox(style)
        && let Some(ticked) = match value { RawValue::Logical(value) => Some(value), RawValue::Blank => Some(false), _ => None }
    {
        let mark = mark.get_or_insert_with(Default::default);
        mark.checkbox = Some(ticked);
        mark.hides_text = true;
    }
    let conditional_fill = look.and_then(|look| look.fill.as_ref()).and_then(channels);
    let general_number = matches!(value, RawValue::Number { .. })
        && number_format.is_none_or(|code| code.eq_ignore_ascii_case("general"));
    let entered_date = !formula && matches!(value, RawValue::Number { .. })
        && number_format.is_some_and(calc_host::shows_date);
    let mut alignment_shown = alignment.map(crate::cell_format::grid_alignment).unwrap_or_default();
    // Excel puts a number under the Text format at the left, like text (16.0.20625, dc-a5pyx).
    if alignment_shown.horizontal == calc_skin::HorizontalAlignment::General
        && matches!(value, RawValue::Number { .. }) && number_format == Some("@")
    {
        alignment_shown.horizontal = calc_skin::HorizontalAlignment::Left;
    }
    // The parts of a text that have looks of their own, where the cell shows the text as it is.
    let pieces = match projected.input() {
        Some(calc_doc_model::CellInput::Text(own)) if own.text().utf16_code_units().iter().copied().eq(text.encode_utf16()) => {
            crate::cell_format::text_pieces(host, at, style, &text, conditional_ink.or(section_color), look)
        }
        _ => Vec::new(),
    };
    WorkbookCell {
        at: Key::of(at),
        input,
        showable_formula: formula
            && !(host.sheet_contents_protected(at.sheet()) && host.style_formula_is_hidden(style)),
        shown: Shown { value, provenance },
        text,
        spill,
        style,
        borders,
        alignment: alignment_shown,
        general_number,
        entered_date,
        wrap_text: alignment.is_some_and(|alignment| alignment.wrap_text),
        font_effects,
        face: crate::cell_format::cell_face(host, style).map(Box::new),
        pieces,
        row_face: None,
        font_color,
        solid_fill,
        fill_art: fill_art.map(Box::new),
        conditional_fill,
        mark,
        pivot_reference: None,
        hyperlink: None,
        review: None,
    }
}

pub(crate) fn address_book(state: &State) -> AddressBook {
    let held = state.session(); let host = held.host();
    AddressBook {
        sheets: host
            .sheets()
            .iter()
            .map(|sheet| (Sheet::of(sheet.id()), sheet.name().text().to_string_lossy()))
            .collect(),
        names: host
            .defined_names()
            .iter()
            .map(|name| {
                let scope = match name.scope {
                    calc_doc_model::NameScope::Workbook => NameScope::Workbook,
                    calc_doc_model::NameScope::Sheet(sheet) => NameScope::Sheet(Sheet::of(sheet)),
                };
                (scope, name.name.clone())
            })
            .collect(),
        tables: host
            .model()
            .definitions()
            .tables()
            .iter()
            .map(|table| table.display_name.clone())
            .collect(),
        active: state.selection.active.map(Key::of),
    }
}

pub(crate) struct SurveyAnswer {
    budget: Budget,
    rtd: u64,
    selection: u64,
    answer: Answer<Value>,
}

pub(crate) fn answer(state: &State, query: &WorkbookQuery, budget: Budget) -> AnswerResult {
    let held = state.session(); let host = held.host();
    let stamp = state.stamp();
    // Reopening a view can use a completed workbook survey at the same cut.
    // Pending graph binding or calculation can change the answer without a new stamp.
    let retained = match query {
        WorkbookQuery::Census { scope: SourceRef::Workbook } => Some(&state.workbook_census),
        WorkbookQuery::DependencyAtlas => Some(&state.dependency_atlas),
        _ => None,
    }.filter(|_| stamp.calc.0 != 0
        && host.calculation_state() == 0
        && !state.session().has_unfinished_calculation());
    let rtd = host.rtd_revision();
    if let Some(retained) = retained
        && let Some(prior) = retained.borrow().as_ref()
        && prior.answer.stamp == stamp
        && prior.rtd == rtd
        && prior.selection == state.selection_seq
        && prior.budget == budget
    {
        return Ok(prior.answer.clone());
    }
    let mut coverage = Coverage::Complete;
    let alternative = match query {
        WorkbookQuery::Census { .. }
        | WorkbookQuery::Issues { .. }
        | WorkbookQuery::Structure { .. }
        | WorkbookQuery::OutputCandidates { .. } => Some("Choose a smaller worksheet area"),
        WorkbookQuery::InputCandidates { .. } => Some("Choose a smaller worksheet area or open the App builder"),
        WorkbookQuery::CalculationScope { .. } => Some("Show fewer results on the page"),
        WorkbookQuery::Objects { .. } => Some("Choose a sheet with fewer objects or increase the budget"),
        WorkbookQuery::ChartImage { .. } => Some("Choose a chart with fewer points"),
        WorkbookQuery::Deps { .. } => Some("Choose a smaller area or dependency depth"),
        WorkbookQuery::DependencyAtlas => Some("Increase the sheet dependency budget"),
        WorkbookQuery::CompareCells { .. } => Some("Increase the dependency comparison budget"),
        WorkbookQuery::SelectionStats { .. } => Some("Select fewer cells"),
        WorkbookQuery::Inventory { .. } => Some("Choose fewer workbook object kinds"),
        WorkbookQuery::Notes { .. } => Some("Choose one anchor"),
        WorkbookQuery::Sources => Some("Increase the source inventory budget"),
        WorkbookQuery::PivotFreshness { .. } => Some("Increase the PivotTable source budget"),
        WorkbookQuery::Contributions { .. } => Some("Increase the contribution scan budget"),
        WorkbookQuery::TrialFor { .. } => Some("Choose a formula that reads fewer cells"),
        WorkbookQuery::FormulaNames { .. } => Some("Choose fewer formula cells"),
        WorkbookQuery::AutomaticRowContents { .. } | WorkbookQuery::AutoFitContents { .. } => Some("Choose fewer cells to fit"),
        WorkbookQuery::PivotDetail { .. } => Some("Show the details of a value with fewer rows"),
        WorkbookQuery::PivotColumns => Some("Choose fewer cells to fit"),
        WorkbookQuery::CloseSummary => Some("Review remaining edits before closing"),
        _ => None,
    };
    let mut meter = QueryWork::scan(
        budget,
        alternative.unwrap_or("Choose a smaller worksheet area"),
    );
    if alternative.is_some() {
        meter.check()?;
    }
    let body = match query {
        WorkbookQuery::Summary => {
            let visible = |sheet: &calc_doc_model::SheetEntry| sheet.visibility() == SheetVisibility::Visible;
            let sheets = host.sheets();
            query::Summary::encode(&WorkbookSummary {
                name: host
                    .model()
                    .definitions()
                    .workbook_name()
                    .unwrap_or("Book1")
                    .to_owned(),
                sheets: sheets.iter().map(|sheet| SheetSummary {
                    sheet: Sheet::of(sheet.id()),
                    name: sheet.name().text().to_string_lossy(),
                    visible: visible(sheet),
                    worksheet: sheet.kind() == SheetKind::Worksheet,
                    chart: sheet.kind() == SheetKind::Chart,
                    visibility: Some(crate::inventory::visibility(sheet.visibility())),
                    tab_color: host.model().definitions().tab_color(sheet.id())
                        .and_then(|color| crate::palette::tab_color(host, color)),
                    protection: crate::protection::sheet(host, sheet.id()),
                    edit_ranges: crate::protection::edit_ranges(host, sheet.id()),
                }).collect(),
                chart_sheet: held.active_chart().map(Sheet::of),
                structure: crate::protection::structure(host),
                calculation: Some(match host.calc_mode() {
                    calc_host::CalcMode::Automatic => calc_skin::CalculationMode::Automatic,
                    calc_host::CalcMode::AutomaticExceptTables => calc_skin::CalculationMode::ExceptTables,
                    calc_host::CalcMode::Manual => calc_skin::CalculationMode::Manual,
                }),
                iteration: Some({
                    let settings = host.model().definitions().iteration();
                    calc_skin::IterationChoice {
                        enabled: settings.enabled(),
                        max_iterations: settings.max_iterations(),
                        max_change_bits: settings.max_change().to_bits(),
                    }
                }),
                processor: Some(processor(state)),
                excel_version: Some(calc_skin::ExcelVersionFacts {
                    in_use: state.runtime.excel_version().name(),
                    known: calc_func::ExcelVersion::known().rev().map(calc_func::ExcelVersion::name).collect(),
                }),
                table_typing: Some({
                    let typing = held.table_typing();
                    calc_skin::TableTyping { grow: typing.grow, fill: typing.fill }
                }),
                macro_keys: state.runtime.shortcuts(),
                heard_clicks: calc_skin::HeardClicks { double: held.hears_clicks(false), right: held.hears_clicks(true), links: held.hears_links() },
                edited: state.own_entry().unsaved,
                layout_edited: stamp.view != state.saved_at.view,
                date1904: host.declared_date1904(),
                macros: host.model().definitions().macro_enabled(),
                file_macros: state.macro_status(),
                pending_proposals: state.proposals.values().filter(|proposal| {
                    proposal.review.units.iter().any(|unit| unit.status == ProposalStatus::Pending)
                }).count() as u64,
                capabilities: capabilities(state),
            })?
        }
        WorkbookQuery::CloseSummary => query::CloseSummaryOf::encode(
            &close_summary(state, &mut meter)?
        )?,
        WorkbookQuery::Census { scope } => {
            query::CensusOf::encode(&survey::census(state, scope, &mut meter)?)?
        }
        WorkbookQuery::Inventory { kinds } => {
            query::Inventory::encode(&inventory::inventory(host, kinds, &mut meter)?)?
        }
        WorkbookQuery::DefinedName { scope, name } => {
            meter.work(0, 1, 0)?;
            query::DefinedName::encode(&crate::names::facts(host, scope, name)?)?
        }
        WorkbookQuery::NameValue { scope, name, at } => {
            if host.has_pending_calculation() {
                return Err(invalid("Wait for calculation before reading the name."));
            }
            let at = at.map(cell).transpose()?;
            let value = crate::names::value(host, scope, name, at, &mut meter)?;
            meter.charge_bytes(&value)?;
            query::NameValue::encode(&value)?
        }
        WorkbookQuery::FormulaNames { cells } => {
            let mut entries = Vec::new();
            for at in cells {
                meter.work(0, 1, 0)?;
                if let Some((text, names)) = host.formula_name_sources(cell(*at)?) {
                    let mut links = Vec::new();
                    for (span, id) in names {
                        meter.work(0, 0, 1)?;
                        if let Some(source) = crate::names::stable_source(host, id) {
                            links.push(query::FormulaNameLink { start: span.start, end: span.end(), source });
                        }
                    }
                    links.sort_by_key(|link| (link.start, link.end));
                    if !links.is_empty() {
                        entries.push(query::FormulaNamesOf { at: *at, text, links });
                    }
                }
            }
            query::FormulaNames::encode(&entries)?
        }
        WorkbookQuery::SpillBlockers { anchor } => {
            let anchor = cell(*anchor)?;
            let desired = host.blocked_spill_area(anchor)
                .ok_or_else(|| invalid("The spill no longer has a current blocked extent"))?;
            let limit = budget.cells.min(64) as usize;
            let (areas, more) = host.spill_blockers(anchor, limit);
            let mut blockers = Vec::new();
            for area in areas {
                meter.work(1, 0, 0)?;
                let at = area.first();
                let cell_to_move = (area.cell_count() == 1 && host.model().cell(at).is_some()
                    && host.spill_area(at).is_none_or(|spill| spill.cell_count() == 1)
                    && batch::rules(&state.session(), at).is_ok())
                    .then(|| Key::of(at));
                blockers.push(SpillBlocker { area: Area::of(area), cell_to_move });
            }
            query::SpillBlockers::encode(&calc_skin::SpillBlockers {
                desired: Area::of(desired),
                blockers,
                more,
            })?
        }
        WorkbookQuery::Structure { scope } => query::StructureOf::encode(&Evidence::Derived {
            from: Derivation::Structure,
            at: stamp,
            body: structure::structure(state, scope, &mut meter)?,
        })?,
        WorkbookQuery::ReferenceOperands { at } => {
            query::ReferenceOperandsOf::encode(&crate::references::operands(host, cell(*at)?, &mut meter)?)?
        }
        WorkbookQuery::DataEdge { at, direction } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            meter.work(1, 0, 0)?;
            let destination = calc_host::data_edge(host, at, *direction);
            meter.check()?;
            query::DataEdgeFrom::encode(&Key::of(destination))?
        }
        WorkbookQuery::ColumnEntries { at, use_validation } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            query::ColumnEntries::encode(&column_entries(host, at, *use_validation, &mut meter)?)?
        }
        WorkbookQuery::PivotItems { at, field } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            query::PivotItemsAt::encode(&pivot_items(host, at, *field, &mut meter)?)?
        }
        WorkbookQuery::PivotItemFormulas { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            let formulas = crate::pivot_facts::item_formulas(host, at).map_err(|reason| Refusal::Excel { reason })?;
            meter.charge_bytes(&formulas)?;
            query::PivotItemFormulasAt::encode(&formulas)?
        }
        WorkbookQuery::PivotPages { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            let pages = crate::pivot_facts::pages(host, at);
            meter.charge_bytes(&pages)?;
            query::PivotPagesAt::encode(&pages)?
        }
        WorkbookQuery::Pivot { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            query::PivotAt::encode(&crate::pivot_facts::facts(host, at))?
        }
        WorkbookQuery::PivotCell { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            let area = calc_host::value::GridArea::cell(at);
            let sorts = batch::allowed(host, area, calc_host::ProtectedEdit::PivotFilter).is_ok();
            query::PivotCellAt::encode(&crate::pivot_facts::cell(host, at, sorts))?
        }
        WorkbookQuery::PivotValue { at, value } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            let facts = crate::pivot_facts::value_facts(host, at, *value);
            meter.charge_bytes(&facts)?;
            query::PivotValueAt::encode(&facts)?
        }
        WorkbookQuery::PivotDetail { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            query::PivotDetailAt::encode(&pivot_detail(host, at, &mut meter)?)?
        }
        WorkbookQuery::PivotColumns => {
            let mut columns = Vec::new();
            for (sheet, keys) in state.session().pivot_cells_to_fit() {
                columns.extend(pivot_columns(state.session().host(), sheet, keys, &mut meter)?);
            }
            query::PivotColumnsToFit::encode(&columns)?
        }
        WorkbookQuery::PivotLabel { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            let area = calc_host::value::GridArea::cell(at);
            let label = batch::allowed(host, area, calc_host::ProtectedEdit::PivotDetail).ok()
                .and_then(|()| calc_host::pivot_label(host, at))
                .map(|label| PivotLabel {
                    expanded: label.expanded,
                    fields: label.fields.into_iter().map(|(field, name)| (field as u32, name)).collect(),
                });
            meter.charge_bytes(&label)?;
            query::PivotLabelAt::encode(&label)?
        }
        WorkbookQuery::InputCandidates { scope } => {
            query::InputCandidates::encode(&structure::inputs(state, scope, &mut meter)?)?
        }
        WorkbookQuery::OutputCandidates { scope } => {
            query::OutputCandidates::encode(&structure::outputs(state, scope, &mut meter)?)?
        }
        WorkbookQuery::CalculationScope { inputs, outputs } => {
            query::CalculationScopeOf::encode(&crate::calculation::scope(state, inputs, outputs, &mut meter)?)?
        }
        WorkbookQuery::Objects { sheet } => {
            query::Objects::encode(&crate::objects::worksheet_objects(host, *sheet, None, &state.controls, &mut meter)?)?
        }
        WorkbookQuery::ChartImage { object, comparison } => {
            if let Some(bound) = comparison && &bound_source(state, bound)? != object {
                return Err(invalid("Source missing"));
            }
            query::ChartImageOf::encode(&chart_image(state, object, comparison.as_ref(), &mut meter)?)?
        }
        WorkbookQuery::NumericComparison { bound } => {
            meter.work(1, 1, 0)?;
            query::NumericComparisonOf::encode(&crate::comparison::scalar(state, bound)?)?
        }
        WorkbookQuery::Sources => {
            query::SourceInventory::encode(&inventory::sources(host, &mut meter)?)?
        }
        WorkbookQuery::PivotFreshness { at } => {
            meter.work(0, 1, 0)?;
            let mut refused = None;
            let report = calc_host::inspect_pivot_cache(host, cell(*at)?, |cells| {
                refused = meter.work(cells, 0, 0).err();
                refused.is_none()
            }).map_err(invalid)?;
            if let Some(refused) = refused {
                return Err(refused);
            }
            query::PivotFreshnessAt::encode(&calc_skin::PivotCacheFacts {
                name: report.name,
                source: report.source.map(Area::of),
                saved_refresh: report.saved_refresh,
                observed_refresh_unix_ms: report.observed_refresh_unix_ms,
                freshness: match report.source_matches {
                    Some(true) => calc_skin::PivotFreshness::Current,
                    Some(false) => calc_skin::PivotFreshness::Stale,
                    None => calc_skin::PivotFreshness::Unassessed,
                },
                unavailable: report.unavailable,
            })?
        }
        WorkbookQuery::Deps {
            of,
            dir,
            depth,
            group,
        } => {
            let body = dependencies::deps(state, of, *dir, *depth, *group, &mut meter)?;
            if !body.unbound.is_empty() {
                coverage = Coverage::Partial {
                    done: body.edges.len() as u64,
                    total: None,
                    why: PartialWhy::Pending,
                };
            }
            query::Deps::encode(&Evidence::Derived {
                from: Derivation::Dependencies,
                at: stamp,
                body,
            })?
        }
        WorkbookQuery::Issues { scope } => query::IssuesIn::encode(&Evidence::Derived {
            from: Derivation::Dependencies,
            at: stamp,
            body: issues::issues(state, scope, &mut meter)?,
        })?,
        WorkbookQuery::DependencyAtlas => query::DependencyAtlasOf::encode(&Evidence::Derived {
            from: Derivation::Dependencies,
            at: stamp,
            body: dependencies::atlas(host, &mut meter)?,
        })?,
        WorkbookQuery::CompareCells { left, right } => {
            let body = crate::comparison::cells(state, *left, *right, &mut meter)?;
            if !body.unbound.is_empty() {
                coverage = Coverage::Partial {
                    done: (body.common + body.left_only.len() + body.right_only.len()) as u64,
                    total: None,
                    why: PartialWhy::Pending,
                };
            }
            query::CompareCells::encode(&Evidence::Derived {
                from: Derivation::Dependencies, at: stamp, body,
            })?
        }
        WorkbookQuery::SelectionStats { areas } => {
            let areas = areas.iter().copied().map(grid_area).collect::<Result<Vec<_>, _>>()?;
            query::SelectionStatsOf::encode(&crate::selection_stats::stats(state, &areas, &mut meter)?)?
        }
        WorkbookQuery::Contributions { at } => {
            query::ContributionsAt::encode(&Evidence::Derived {
                from: Derivation::Contributions,
                at: stamp,
                body: contributions::contributions(state, *at, &mut meter)?,
            })?
        }
        WorkbookQuery::Cells { interest } => {
            query::Cells::encode(&project_window(state, interest, budget)?)?
        }
        WorkbookQuery::ValidationSettings { selected } => {
            let target = crate::validation::target(host, grid_area(*selected)?, || meter.work(1, 0, 0))?;
            query::ValidationFor::encode(&target.settings)?
        }
        WorkbookQuery::CellFormat { areas, active } => {
            query::CellFormatFor::encode(&crate::cell_format::facts(state, areas, *active, budget, || meter.work(1, 0, 0))?)?
        }
        WorkbookQuery::EditPermissions { areas, active } => {
            meter.work(1, 0, 0)?;
            query::EditPermissionsFor::encode(&crate::batch::edit_permissions(state, areas, *active)?)?
        }
        WorkbookQuery::ValidationRule { selected } => {
            let rule = crate::validation_rule::facts(host, grid_area(*selected)?, || meter.work(1, 0, 0))?;
            query::ValidationRuleFor::encode(&rule)?
        }
        WorkbookQuery::ColorPalette => {
            meter.work(1, 0, 0)?;
            query::PaletteOf::encode(&crate::palette::palette(host))?
        }
        WorkbookQuery::SparklineSources { at } => {
            meter.work(1, 0, 0)?;
            query::SparklineSourcesAt::encode(&crate::sparklines::sources(host, cell(*at)?))?
        }
        WorkbookQuery::SparklineStyles { at } => {
            meter.work(1, 0, 0)?;
            query::SparklineStylesAt::encode(&crate::style_gallery::sparklines(host, cell(*at)?))?
        }
        WorkbookQuery::TableStyles { at } => {
            meter.work(1, 0, 0)?;
            query::TableStylesAt::encode(&crate::style_gallery::tables(host, cell(*at)?))?
        }
        WorkbookQuery::ChartStyles { sheet, name } => {
            query::ChartStylesOf::encode(&crate::style_gallery::chart_styles(host, checked_sheet(host, *sheet)?, name, &mut meter)?)?
        }
        WorkbookQuery::ChartLayouts { sheet, name } => {
            query::ChartLayoutsOf::encode(&crate::style_gallery::chart_layouts(host, checked_sheet(host, *sheet)?, name, &mut meter)?)?
        }
        WorkbookQuery::ChartColors { sheet, name } => {
            meter.work(1, 0, 0)?;
            query::ChartColorsOf::encode(&crate::style_gallery::chart_colors(host, checked_sheet(host, *sheet)?, name))?
        }
        WorkbookQuery::PivotStyles { at } => {
            meter.work(1, 0, 0)?;
            query::PivotStylesAt::encode(&crate::style_gallery::pivots(host, cell(*at)?))?
        }
        WorkbookQuery::CellStyles { at } => {
            meter.work(1, 0, 0)?;
            query::CellStylesAt::encode(&crate::style_gallery::cells(host, cell(*at)?))?
        }
        WorkbookQuery::ReviewedCells => {
            let mut cells = Vec::new();
            for sheet in host.sheets().iter().filter(|sheet| sheet.visibility() == calc_doc_model::SheetVisibility::Visible) {
                let notes = host.model().definitions().review_notes(sheet.id());
                meter.work(1 + notes.len() as u64, 0, 0)?;
                let mut on_sheet: std::collections::BTreeMap<_, bool> = Default::default();
                for note in notes.iter().filter(|note| !note.compatibility) {
                    let threaded = note.source.as_ref().is_some_and(calc_doc_model::ReviewSource::threaded);
                    *on_sheet.entry((note.at.row(), note.at.column())).or_default() |= threaded;
                }
                cells.extend(on_sheet.into_iter().filter_map(|((row, column), threaded)| {
                    let at = calc_host::value::CellKey::new(sheet.id(), row, column).ok()?;
                    Some(calc_skin::ReviewedCell { at: Key::of(at), threaded })
                }));
            }
            query::AllReviewedCells::encode(&calc_skin::ReviewedCells { cells })?
        }
        WorkbookQuery::OpenWorkbooks => {
            let answer = state.window_list();
            meter.work(1 + answer.workbooks.len() as u64, 0, 0)?;
            meter.charge_bytes(&answer)?;
            query::OpenWorkbooksOf::encode(&answer)?
        }
        WorkbookQuery::WatchedCells => {
            let answer = crate::watched::watched(host)?;
            meter.work(1 + answer.cells.len() as u64, 0, 0)?;
            meter.charge_bytes(&answer)?;
            query::WatchedCellsOf::encode(&answer)?
        }
        WorkbookQuery::Comments { sheet } => {
            let id = checked_sheet(host, *sheet)?;
            let notes = host.model().definitions().review_notes(id);
            meter.work(1 + notes.len() as u64, 0, 0)?;
            let mut on_sheet = BTreeMap::<_, Vec<_>>::new();
            for note in notes.iter().filter(|note| !note.compatibility) {
                on_sheet.entry((note.at.row(), note.at.column())).or_default().push(note);
            }
            let mut left = (budget.bytes / 2).min(1024 * 1024) as usize;
            let comments = on_sheet.into_values()
                .map(|notes| calc_skin::SheetComment { at: Key::of(notes[0].at), review: cell_review(&notes, &mut left) })
                .filter(|comment| comment.review.threaded)
                .collect();
            let answer = calc_skin::SheetComments { comments };
            meter.charge_bytes(&answer)?;
            query::CommentsOf::encode(&answer)?
        }
        WorkbookQuery::DuplicateRows { selected, columns, header } => {
            let selected = grid_area(*selected)?;
            let found = calc_host::find_duplicates(host, selected, columns, *header)
                .map_err(|reason| Refusal::Excel { reason })?;
            meter.work(found.area.cell_count(), 0, 0)?;
            let top = found.area.first();
            let first_row = (top.column()..=found.area.last().column())
                .map(|column| calc_host::value::CellKey::new(top.sheet(), top.row(), column).expect("inside the range"))
                .collect();
            let first_row = calc_host::project(host, &calc_host::ProjectionRequest { cells: first_row })
                .map_err(|error| Refusal::Excel { reason: error.to_string() })?;
            let answer = calc_skin::DuplicateSummary {
                area: Area(Key::of(found.area.first()), Key::of(found.area.last())),
                header: found.header,
                table: found.table.is_some(),
                first_row: first_row.cells().iter().map(|cell| calc_host::shown_text(host, cell)).collect(),
                removed: found.removed(),
                remaining: found.kept,
            };
            meter.charge_bytes(&answer)?;
            query::DuplicatesIn::encode(&answer)?
        }
        WorkbookQuery::InvalidCells { sheet } => {
            let scan = host.scan_validation(checked_sheet(host, *sheet)?);
            meter.work(1 + u64::from(scan.checked), 0, 0)?;
            let cells = scan.invalid.into_iter().map(Key::of).collect();
            query::InvalidCellsOf::encode(&calc_skin::InvalidCells { cells, truncated: scan.truncated })?
        }
        WorkbookQuery::Statistics { sheet } => {
            let found = crate::statistics::statistics(host, checked_sheet(host, *sheet)?);
            meter.work(1 + u64::from(found.book.cells), 0, 0)?;
            query::StatisticsOf::encode(&found)?
        }
        WorkbookQuery::NowText { time } => {
            meter.work(1, 0, 0)?;
            let now = state.wall_clock.and_then(|source| source()).ok_or_else(|| invalid("This program has no clock."))?;
            let text = calc_host::search::now_text(host, now, *time).ok_or_else(|| invalid("The region of this workbook has no form for it."))?;
            query::NowTextOf::encode(&text)?
        }
        WorkbookQuery::Properties => {
            meter.work(1, 0, 0)?;
            let properties = crate::properties::facts(host)?;
            meter.charge_bytes(&properties)?;
            query::PropertiesOf::encode(&properties)?
        }
        WorkbookQuery::Addins => {
            meter.work(1, 0, 0)?;
            let mut addins = state.addins.as_ref().map_or_else(crate::AddinDesk::nothing, |desk| desk.list());
            for security in addins.addins.iter_mut().filter_map(|addin| addin.security.as_mut()) {
                security.default = Some(state.macros.policy().default_level());
            }
            meter.charge_bytes(&addins)?;
            query::AddinsOf::encode(&addins)?
        }
        WorkbookQuery::Functions => {
            meter.work(1, 0, 0)?;
            let functions = crate::functions::list(state);
            meter.charge_bytes(&functions)?;
            query::FunctionsOf::encode(&functions)?
        }
        WorkbookQuery::PageSetup { sheet } => {
            meter.work(1, 0, 0)?;
            query::PageSetupOf::encode(&crate::page_setup::facts(state, *sheet)?)?
        }
        WorkbookQuery::ConditionalRules { sheet } => {
            query::ConditionalRulesOf::encode(&crate::conditional::facts(state, *sheet)?)?
        }
        WorkbookQuery::Find { scope, options, offset } => {
            meter.work(1, 0, 0)?;
            query::FindIn::encode(&crate::find::find(state, scope, options, *offset)?)?
        }
        WorkbookQuery::FindNext { scope, options, active } => {
            meter.work(1, 0, 0)?;
            query::FindNext::encode(&crate::find::next(state, scope, options, *active)?)?
        }
        WorkbookQuery::SpecialCells { areas, active, kind } => {
            query::SpecialCellsOf::encode(&crate::special_cells::find(state, areas, *active, *kind, budget, &mut meter)?)?
        }
        WorkbookQuery::FormatSample { at, number_format } => {
            query::FormatSampleFor::encode(&crate::cell_format::sample(state, *at, number_format, budget)?)?
        }
        WorkbookQuery::Rows {
            source,
            filter,
            sort,
            window,
        } => {
            let (page, completeness) =
                crate::rows::read(state, source, filter, sort, *window, budget)?;
            coverage = completeness;
            query::Rows::encode(&page)?
        }
        WorkbookQuery::Placement {
            sheet,
            kind,
            shape,
            reserved,
        } => query::Placement::encode(&crate::placement::find(
            state, crate::placement::BackingSheet::Existing(*sheet), *kind, *shape, reserved, budget,
        )?)?,
        WorkbookQuery::NewSheetPlacement { name, kind, shape } => query::NewSheetPlacement::encode(&crate::placement::find(
            state, crate::placement::BackingSheet::New(name), *kind, *shape, &[], budget,
        )?)?,
        WorkbookQuery::Geometry { sheet } => {
            let id = checked_sheet(host, *sheet)?;
            query::Geometry::encode(&geometry(host, id))?
        }
        WorkbookQuery::AutomaticRowContents { sheet } => {
            let area = GridArea::full_sheet(checked_sheet(host, *sheet)?);
            query::AutomaticRowContents::encode(&fit_contents(state.session().host(), area, true, true, &[], &mut meter)?)?
        }
        WorkbookQuery::AutoFitContents { area, rows, bands } => {
            query::AutoFitContentsFor::encode(&fit_contents(state.session().host(), grid_area(*area)?, *rows, false, bands, &mut meter)?)?
        }
        WorkbookQuery::Formula { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            let input = host.model().cell(at);
            let formula = matches!(input, Some(calc_doc_model::CellInput::Formula(_)));
            let text = entry_text(input);
            let precedents = host.precedents(at).unwrap_or_default();
            if precedents.len() as u64 > budget.edges {
                return Err(over_budget(precedents.len() as u64, 0));
            }
            let loaded = host.loaded();
            let as_saved = loaded.sheets().iter().find(|sheet| sheet.id() == at.sheet())
                .and_then(|sheet| sheet.formula(at.row(), at.column()))
                .and_then(|formula| formula.cache())
                .map(|cache| query::AsSavedFormula {
                    entry: calc_host::shown_formula(loaded.model(), at).unwrap_or_default(),
                    value: raw(&cache.value().to_value()),
                });
            let authored = formula.then(|| text.clone());
            query::Formula::encode(&query::FormulaFacts {
                input: if formula {
                    host.shown_formula_text(at, &text)
                } else if let Some(filled) = input.is_none().then(|| host.shown_formula(at)).flatten() {
                    // A data table's `=TABLE(…)`.
                    filled
                } else {
                    calc_host::search::formula_bar_text(host, at)
                },
                formula,
                percent: host.number_format(at).is_some_and(calc_host::shows_percent),
                precedents: precedents.into_iter().map(Area::of).collect(),
                authored,
                as_saved,
            })?
        }
        WorkbookQuery::ExpressionTree { at } => {
            let at = cell(*at)?;
            let evidence = expression_tree(host, at, stamp, &mut meter)?;
            query::ExpressionTree::encode(&evidence)?
        }
        WorkbookQuery::TrialFor { at } => query::TrialFor::encode(&trial_for(state, *at, budget)?)?,
        WorkbookQuery::EvaluateDraftPart { at, formula, start, len, calls } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            if host.has_pending_calculation() {
                return Err(invalid("Wait for calculation before evaluating the formula selection."));
            }
            if !formula.starts_with('=') || formula.encode_utf16().count() > 8192 {
                return Err(invalid("Select part of an Excel formula of at most 8192 UTF-16 units."));
            }
            let mut evaluator = WorkbookExpression::new(host, at, &mut meter).map_err(invalid)?;
            if *calls {
                evaluator.formula = evaluator.formula.with_calls();
            }
            let result = calc_formula_kernel::parts::evaluate_part(&mut evaluator, formula, *start, *len);
            meter.check()?;
            query::EvaluateDraftPart::encode(&result.map_err(invalid)?)?
        }
        WorkbookQuery::Rules { at } => {
            let at = cell(*at)?;
            checked_sheet(host, Sheet::of(at.sheet()))?;
            let refusal = if state.read_only {
                Some(Refusal::ReadOnly)
            } else {
                batch::rules(&state.session(), at).err()
            };
            let validation = host.validation(at);
            let input_editor = if let Some(rule) = validation.as_ref().filter(|rule| {
                rule.dropdown && rule.show_error && rule.style == calc_host::ErrorStyle::Stop
            }) {
                validation_editor(host, at, rule.allow_blank, &mut meter)?
            } else {
                crate::objects::input_editor(host, at, &mut meter)?
            };
            query::Rules::encode(&query::CellRules {
                refusal,
                required: validation.as_ref().is_some_and(|rule| !rule.allow_blank),
                hint: validation.as_ref().and_then(|rule| rule.prompt.as_ref()).map(|(_, text)| text.clone()).filter(|text| !text.is_empty()),
                validation: validation.map(|rule| format!("{rule:?}")),
                input_editor,
            })?
        }
        WorkbookQuery::CalcState => query::CalcState::encode(&query::CalcStatus {
            mode: match host.calc_mode() {
                calc_host::CalcMode::Automatic => query::CalcMode::Automatic,
                calc_host::CalcMode::AutomaticExceptTables => {
                    query::CalcMode::AutomaticExceptTables
                }
                calc_host::CalcMode::Manual => query::CalcMode::Manual,
            },
            // The host reports Excel's CalculationState: 0 is xlDone.
            // It can be that while values wait, as a data table's under Automatic Except Tables.
            activity: if host.calculation_state() == 0 && !host.values_wait() {
                query::CalcActivity::Done
            } else {
                query::CalcActivity::Pending
            },
            circular: host.circular_reported().map(Key::of),
            running: host.calculation_percent().or_else(|| host.has_pending_calculation().then_some(0)),
        })?,
        WorkbookQuery::CalcChanges => {
            let evidence = match &state.calculation_changes {
                Some(changes) => {
                    coverage = changes.coverage.clone();
                    let mut body = changes.values.clone();
                    if changes.stamp.model == stamp.model && !body.is_empty() {
                        attach_result_aliases(host, &mut body, &mut meter)?;
                    }
                    Evidence::Observed {
                        observer: "Formula result publication".into(),
                        at: changes.stamp,
                        body,
                    }
                }
                None => Evidence::Unavailable {
                    reason: "No observed formula result publication".into(),
                },
            };
            query::CalcChanges::encode(&evidence)?
        }
        WorkbookQuery::CalcExecution => {
            let evidence = match &state.execution {
                Some((stamp, trace)) => {
                    let retained = trace.bands.iter().map(|band| band.cells.len() as u64).sum();
                    if retained < trace.total_entries {
                        coverage = Coverage::Partial {
                            done: retained, total: Some(trace.total_entries), why: PartialWhy::Budget,
                        };
                    }
                    Evidence::Observed {
                        observer: "DNA Calc evaluator dispatch".into(),
                        at: *stamp,
                        body: trace.clone(),
                    }
                }
                None => Evidence::Unavailable { reason: "Not observed".into() },
            };
            query::CalcExecution::encode(&evidence)?
        }
        WorkbookQuery::CalcIteration => {
            let evidence = match &state.iteration {
                Some((observed_at, report)) => {
                    if report.omitted_members > 0 {
                        coverage = Coverage::Partial {
                            done: report.members.len() as u64,
                            total: Some((report.members.len() + report.omitted_members) as u64),
                            why: PartialWhy::Budget,
                        };
                    }
                    Evidence::Observed {
                        observer: "Calculation iteration scheduler".into(),
                        at: *observed_at,
                        body: report.clone(),
                    }
                }
                None => Evidence::Unavailable { reason: "No iteration was observed at the latest publication.".into() },
            };
            query::CalcIteration::encode(&evidence)?
        }
        WorkbookQuery::Responses { of } => {
            if of.len() > calc_skin::MOST_RESPONSES {
                return Err(over_budget(of.len() as u64, 0));
            }
            let answers = of.iter().map(|&(reader, input)| {
                let (reader, input) = (cell(reader)?, cell(input)?);
                checked_sheet(host, Sheet::of(input.sheet()))?;
                meter.work(1, 0, 0)?;
                Ok(match host.response(reader, input) {
                    Some(std::cmp::Ordering::Greater) => calc_skin::Response::Rises,
                    Some(std::cmp::Ordering::Less) => calc_skin::Response::Falls,
                    Some(std::cmp::Ordering::Equal) => calc_skin::Response::Stays,
                    None => calc_skin::Response::Unknown,
                })
            }).collect::<Result<Vec<_>, Refusal>>()?;
            query::ResponsesOf::encode(&answers)?
        }
        WorkbookQuery::Drivers { scope } => {
            query::DriversOf::encode(&crate::what_if::drivers(state, scope, &mut meter)?)?
        }
        WorkbookQuery::FastCalc { inputs, results, calls } => {
            query::FastCalcOf::encode(&crate::what_if::fast_calc(host, inputs, results, *calls, &mut meter)?)?
        }
        WorkbookQuery::GoalSeek { target, goal, changing, gave } => {
            query::GoalSeekOf::encode(&crate::what_if::goal_seek(state, *target, goal, *changing, gave, &mut meter)?)?
        }
        WorkbookQuery::Trials { states, results, calls, anyway } => {
            query::TrialsOf::encode(&crate::what_if::trials(host, states, results, crate::what_if::Calls { made: *calls, anyway: *anyway }, &mut meter)?)?
        }
        WorkbookQuery::ScenarioCases { sheet } => {
            query::ScenarioCasesOf::encode(&crate::what_if::cases(state, *sheet, &mut meter)?)?
        }
        WorkbookQuery::ViewPart => {
            let part = host.model().view_part();
            let anchors = part
                .anchors()
                .map(|anchor| {
                    let source = anchor_source(state, anchor.id).ok();
                    let area = source
                        .as_ref()
                        .and_then(|source| source_areas(state, source).ok())
                        .and_then(|areas| areas.first().copied())
                        .map(Area::of);
                    query::AnchorFacts {
                        id: anchor.id,
                        source,
                        area,
                    }
                })
                .collect();
            let mut documents = Vec::new();
            for doc in part.documents() {
                meter.check()?;
                documents.push(query::ViewDocumentFacts {
                    id: doc.id,
                    view: ViewId(doc.view.clone()),
                    sheet: doc
                        .sheet
                        .and_then(|key| host.model().sheet_by_key(key))
                        .map(|sheet| Sheet::of(sheet.id())),
                    schema: doc.schema,
                    body: serde_json::from_str(&doc.body)
                        .map_err(|error| invalid(format!("Invalid view declaration: {error}")))?,
                });
            }
            meter.check()?;
            let (skin, skin_issue) = part.skin().map_or((None, None), |stored| {
                match serde_json::from_str::<calc_skin::SkinManifest>(&stored.body) {
                    Ok(skin) if skin.id == stored.id => (Some(skin), None),
                    Ok(_) => (None, Some("The workbook skin ID differs from its declaration".into())),
                    Err(error) => (None, Some(format!("Unreadable workbook skin · {error}"))),
                }
            });
            query::ViewPartOf::encode(&query::ViewPartFacts {
                trail: part.trail().map_or_else(TrailFacts::default, trail_facts),
                skin,
                skin_issue,
                opaque: part.is_opaque(),
                preferred: part.preferred().map(|name| ViewId(name.into())),
                anchors,
                documents,
            })?
        }
        WorkbookQuery::Notes { anchor } => {
            let part = host.model().view_part();
            if part.is_opaque() {
                return Err(unavailable("dc-b67gh", "Notes in an unreadable view part"));
            }
            let mut notes = Vec::new();
            for note in part.notes() {
                meter.check()?;
                if anchor.is_none_or(|anchor| anchor == note.anchor) {
                    meter.work(0, 1, 0)?;
                    notes.push(AnchoredNote {
                        id: note.id,
                        anchor: note.anchor,
                        text: note.text.clone(),
                        source: anchor_source(state, note.anchor).ok(),
                    });
                }
            }
            query::NotesOf::encode(&notes)?
        }
        WorkbookQuery::History => {
            let (undo, redo) = state.session().history_depth();
            let (undo_entries, redo_entries) = state.session().skin_history();
            query::History::encode(&query::HistoryList {
                undo: undo_entries,
                redo: redo_entries,
                undo_depth: undo as u64,
                redo_depth: redo as u64,
            })?
        }
        WorkbookQuery::Proposals => {
            let mut proposals = Vec::new();
            for proposal in state.proposals.values() {
                meter.work(0, proposal.review.units.len() as u64, 0)?;
                meter.charge_bytes(&proposal.review)?;
                proposals.push(proposal.review.clone());
            }
            query::Proposals::encode(&proposals)?
        }
        WorkbookQuery::AgentChat => {
            let chat = crate::agent::facts(state);
            meter.charge_bytes(&chat)?;
            query::AgentChatOf::encode(&chat)?
        }
        WorkbookQuery::AgentPage { tried } => {
            let page = crate::agent::page_beside(state, tried.as_deref());
            meter.charge_bytes(&page)?;
            query::AgentPageOf::encode(&page)?
        }
        WorkbookQuery::Resolve { address } => {
            let source = SourceRef::parse(address, Notation::A1, &address_book(state))
                .map_err(|error| invalid(format!("Cannot resolve the address ({error:?})")))?;
            query::Resolve::encode(&source)?
        }
        WorkbookQuery::ResolveBound { bound } => query::ResolveBound::encode(&bound_source(state, bound)?)?,
        WorkbookQuery::ConsistentBindings { reads } => {
            let (snapshot, completeness) = crate::snapshot::capture(state, reads, budget)?;
            coverage = completeness;
            query::ConsistentBindings::encode(&snapshot)?
        }
        WorkbookQuery::BoundInput { bound } => query::BoundInput::encode(&bound_input(state, bound)?)?,
        WorkbookQuery::PrintPreview { sheet } | WorkbookQuery::PrintIgnoringArea { sheet }
        | WorkbookQuery::PrintSelection { sheet, .. } => {
            let selected = match query {
                WorkbookQuery::PrintSelection { areas, .. } => PrintScope::Selection(areas),
                WorkbookQuery::PrintIgnoringArea { .. } => PrintScope::IgnoreArea,
                _ => PrintScope::Sheet,
            };
            query::PrintPreviewOf::encode(&print_preview(&state.controls, &state.session(), host, *sheet, selected, PrintLimits::PREVIEW, &mut meter)?)?
        }
        WorkbookQuery::PrintPlan { source } => {
            let (sheet, selected) = match source {
                SourceRef::Sheet(sheet) => (*sheet, PrintScope::Sheet),
                SourceRef::Cells { sheet, areas } => (*sheet, PrintScope::Selection(areas)),
                _ => return Err(unavailable("dc-971p.57", "Print plan outside a worksheet or cell selection")),
            };
            query::PrintPlanOf::encode(&print_plan(host, checked_sheet(host, sheet)?, selected, PrintLimits::PREVIEW)?)?
        }
    };
    let bytes = serde_json::to_vec(&body)
        .map_err(|error| Refusal::Transport(error.to_string()))?
        .len() as u64;
    if alternative.is_some() {
        meter.counts.bytes = bytes;
        meter.check()?;
    } else if bytes > budget.bytes {
        return Err(over_budget(0, bytes));
    }
    let answer = Answer {
        stamp,
        coverage,
        body,
    };
    if let Some(retained) = retained && answer.coverage == Coverage::Complete {
        *retained.borrow_mut() = Some(SurveyAnswer {
            budget,
            rtd,
            selection: state.selection_seq,
            answer: answer.clone(),
        });
    }
    Ok(answer)
}

/// A sheet to print to a file, within the limits of one and not of a query from a window.
pub(crate) fn print_sheet(state: &State, sheet: Sheet) -> Result<WorksheetPrint, Refusal> {
    print_part(&state.session(), &state.controls, sheet, PrintScope::Sheet)
}

/// The pages of a part of a worksheet, for a file of its own (`Worksheet.ExportAsFixedFormat`).
pub fn print_pages(session: &HostSession, sheet: calc_host::value::SheetId, part: &calc_host::page_export::PagePart) -> Result<WorksheetPrint, Refusal> {
    use calc_host::page_export::PagePart;
    let areas: Vec<Area>;
    let scope = match part {
        PagePart::Sheet => PrintScope::Sheet,
        PagePart::IgnoreArea => PrintScope::IgnoreArea,
        PagePart::Object(object) => return object_as_page(session, sheet, object).map(|(print, _)| print),
        PagePart::Areas(cells) => {
            areas = cells.iter().copied().map(Area::of).collect();
            PrintScope::Selection(&areas)
        }
    };
    print_part(session, &SheetControls::default(), Sheet::of(sheet), scope)
}

/// These cells as one page of their own size at 100%, without margins, headings or anything else around them. `screen`
/// shows the grid lines where the window shows them; otherwise they are there where the sheet prints them.
pub fn cells_as_page(session: &HostSession, cells: calc_host::value::GridArea, screen: bool) -> Result<WorksheetPrint, Refusal> {
    print_part(session, &SheetControls::default(), Sheet::of(cells.sheet()), PrintScope::Picture(Area::of(cells), screen))
}

/// One object of a sheet on a page of its cells, without the cells and the other objects; and its box in pixels from the
/// page's corner, with its rotation.
pub fn object_as_page(
    session: &HostSession, sheet: calc_host::value::SheetId, object: &calc_host::page_export::PagedObject,
) -> Result<(WorksheetPrint, calc_skin::ObjectRect), Refusal> {
    use calc_host::page_export::PagedObject;
    use calc_host::value::{MAX_COLUMNS, MAX_ROWS};
    let host = session.host();
    let layout = worksheet_metrics(&geometry_with_plan(host, sheet, None));
    let missing = || Refusal::Excel { reason: "The object was not found.".into() };
    let (place, turned) = match object {
        PagedObject::Shape(id) => {
            let shape = host.shapes(sheet).iter().find(|shape| shape.id == *id).ok_or_else(missing)?;
            (host.frame_place(sheet, &shape.anchor, shape.edit_as.as_deref(), shape.made), shape.rotation)
        }
        PagedObject::Chart(name) => {
            let chart = host.model().definitions().charts(sheet).iter().find(|chart| chart.name == *name).ok_or_else(missing)?;
            (host.frame_place(sheet, &chart.anchor, chart.edit_as.as_deref(), chart.made), 0)
        }
    };
    let degrees = turned as f64 / 60_000.;
    let bounds = crate::objects::frame(place.ok_or_else(missing)?).rect(&layout, 1.).unturned(degrees).turned_extent(degrees);
    let end = |start: f64, size: f64| (start + size - 1e-6).max(start);
    let (left, right) = (layout.col_at(bounds.x.max(0.), MAX_COLUMNS), layout.col_at(end(bounds.x, bounds.width).max(0.), MAX_COLUMNS));
    let (top, bottom) = (layout.row_at(bounds.y.max(0.), MAX_ROWS), layout.row_at(end(bounds.y, bounds.height).max(0.), MAX_ROWS));
    let sheet = Sheet::of(sheet);
    let area = Area(Key(sheet.0, sheet.1, top, left), Key(sheet.0, sheet.1, bottom, right));
    let print = print_part(session, &SheetControls::default(), sheet, PrintScope::Object(area, object))?;
    let place = calc_skin::ObjectRect { x: bounds.x - layout.col_start(left), y: bounds.y - layout.row_start(top), ..bounds };
    Ok((print, place))
}

fn print_part(session: &HostSession, controls: &SheetControls, sheet: Sheet, scope: PrintScope<'_>) -> Result<WorksheetPrint, Refusal> {
    let none = Budget { cells: 0, nodes: 0, edges: 0, bytes: 0, millis: 0 };
    let mut meter = QueryWork {
        limit: Budget { cells: u64::MAX, nodes: u64::MAX, edges: u64::MAX, bytes: u64::MAX, millis: u64::MAX },
        alternative: "Print a smaller area",
        ..QueryWork::scan(none, "")
    };
    print_preview(controls, session, session.host(), sheet, scope, PrintLimits::FILE, &mut meter)
}

enum PrintScope<'a> {
    Sheet,
    IgnoreArea,
    Selection(&'a [Area]),
    /// The cells of [`cells_as_page`], and whether they look as on the screen.
    Picture(Area, bool),
    /// The object of [`object_as_page`] over these cells.
    Object(Area, &'a calc_host::page_export::PagedObject),
}

/// The plan of [`cells_as_page`].
fn picture_plan(host: &HostState, id: calc_host::value::SheetId, area: Area) -> calc_skin::print::PrintPlan {
    let layout = worksheet_metrics(&geometry_with_plan(host, id, None));
    let width = layout.col_start(area.1.3 + 1) - layout.col_start(area.0.3);
    let height = layout.row_start(area.1.2 + 1) - layout.row_start(area.0.2);
    let page = calc_skin::print::PrintPage {
        number: 1, body: area, width, height, offset_x: 0., offset_y: 0., manual_bottom: false, manual_right: false,
        regions: vec![calc_skin::print::PrintRegion { area, x: 0., y: 0., width, height }],
    };
    // One pixel more holds the lines at the right and the bottom.
    let (paper_width, paper_height) = (width + 1., height + 1.);
    calc_skin::print::PrintPlan {
        paper_width, paper_height, margins: [0.; 6], scale: 1., pages: vec![page], note_pages: Vec::new(), breaks: Default::default(),
    }
}

fn print_plan(
    host: &HostState,
    id: calc_host::value::SheetId,
    scope: PrintScope<'_>,
    limits: PrintLimits,
) -> Result<calc_skin::print::PrintPlan, Refusal> {
    let layout = calc_host::print_plan::print_geometry(host, id);
    match scope {
        PrintScope::Picture(area, _) | PrintScope::Object(area, _) => Ok(picture_plan(host, id, area)),
        PrintScope::Selection(areas) => {
            if areas.is_empty() || areas.len() > calc_skin::print::MAX_PRINT_PAGES {
                return Err(invalid("Choose between 1 and 200 worksheet areas to print."));
            }
            let ranges = areas.iter().copied().map(grid_area).collect::<Result<Vec<_>, _>>()?;
            calc_host::print_plan::plan_for_areas(host, id, &layout, &ranges, limits)
        }
        PrintScope::IgnoreArea => calc_host::print_plan::chart_page(host, id, &layout).unwrap_or_else(|| calc_host::print_plan::print_areas(host, id, "", &layout, (0, 0))
            .and_then(|ranges| calc_host::print_plan::plan_for_areas(host, id, &layout, &ranges, limits))),
        PrintScope::Sheet => calc_host::print_plan::print_plan(host, id, &layout, (0, 0), limits),
    }
    .map_err(|reason| match reason.strip_suffix(" (dc-971p.57)") {
        Some(what) => unavailable("dc-971p.57", what),
        None => Refusal::Excel { reason },
    })
}

/// The pictures of the sheet's headers and footers as an image for the page.
fn header_pictures(host: &HostState, sheet: calc_host::value::SheetId, meter: &mut QueryWork) -> Result<Vec<calc_skin::PrintHeaderPicture>, Refusal> {
    use base64::Engine as _;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let setup = host.model().definitions().page_setup(sheet);
    let mut out = Vec::new();
    for (place, picture) in &setup.pictures {
        let (width, height) = (picture.width as f64 / 9_525., picture.height as f64 / 9_525.);
        let image = calc_doc_model::ShapePicture { image: Some(picture.image.clone()), ..Default::default() };
        let svg = calc_chart_render::picture::source(&image).ok()
            .and_then(|(kind, bytes)| picture.svg(width, height, &format!("data:{kind};base64,{}", encode(&bytes))))
            .ok_or_else(|| unavailable("dc-3zb90", "Printing a header or footer picture of this kind"))?;
        meter.charge_payload((svg.len().div_ceil(3) as u64) * 4)?;
        out.push(calc_skin::PrintHeaderPicture {
            place: place.clone(), width, height, image: format!("data:image/svg+xml;base64,{}", encode(svg.as_bytes())),
        });
    }
    Ok(out)
}

/// A picture, or a shape filled with one, at any depth.
fn holds_image(drawing: &calc_skin::DrawingObject) -> bool {
    drawing.picture.is_some() || drawing.children.iter().any(holds_image)
}

/// A cell as Draft quality prints it: its text, without fill, borders, sparkline or the drawing of a conditional format.
fn leave_values(cell: &mut calc_skin::WorkbookCell) {
    cell.borders = Default::default();
    cell.solid_fill = None;
    cell.fill_art = None;
    cell.conditional_fill = None;
    cell.mark = cell.mark.take().filter(|mark| mark.hides_text)
        .map(|_| Box::new(calc_skin::CellMark { hides_text: true, ..Default::default() }));
}

/// Held values need a visible warning. Never silently print an incomplete or stale projection.
fn print_preview(
    controls: &SheetControls,
    session: &HostSession,
    host: &HostState,
    sheet: Sheet,
    scope: PrintScope<'_>,
    limits: PrintLimits,
    meter: &mut QueryWork,
) -> Result<WorksheetPrint, Refusal> {
    let id = checked_sheet(host, sheet)?;
    if session.has_pending_calculation() {
        return Err(invalid("Wait for calculation to finish before printing."));
    }
    let mut settings = calc_host::print_plan::page_settings(host, id);
    if let PrintScope::Picture(_, screen) = scope {
        let view = host.sheet_view(id).and_then(|view| view.show_grid_lines).unwrap_or(true);
        let lines = if screen { view } else { settings.print_gridlines() };
        settings = Default::default();
        settings.sections.entry("printOptions".into()).or_default().insert("gridLines".into(), if lines { "1" } else { "0" }.into());
    }
    let alone = if let PrintScope::Object(_, object) = scope {
        settings = Default::default();
        Some(object)
    } else {
        None
    };
    let comments = settings.get("pageSetup", "cellComments").unwrap_or("none");
    if comments != "none" && host.loaded().sheet(id).is_some_and(|source| !source.review().unsupported.is_empty()) {
        return Err(unavailable("dc-971p.57", "Printing unread review fields"));
    }
    let explicit = match scope {
        PrintScope::Selection(_) | PrintScope::Picture(..) | PrintScope::Object(..) => true,
        PrintScope::Sheet => calc_host::print_name(host, id, "_xlnm.Print_Area").is_some_and(|area| !area.is_empty()),
        PrintScope::IgnoreArea => false,
    };
    let plan = print_plan(host, id, scope, limits)?;
    let geometry = geometry_with_plan(host, id, Some(&plan));
    let layout = worksheet_metrics(&geometry);
    let chart_sheet = host.model().sheet_by_id(id).is_some_and(|sheet| sheet.kind() == calc_doc_model::SheetKind::Chart);
    let fills = plan.pages.first().filter(|_| chart_sheet && !explicit).map(|page| (page.width, page.height));
    let regions = crate::objects::PrintRegions { layout: &layout, plan: &plan, explicit, fills };
    // Draft quality prints the values alone, and hidden objects stay off the paper; objects shown as placeholders print
    // as usual (Excel, dc-971p.57). Do not fetch or render images for pages without them.
    let draft = settings.flag("pageSetup", "draft", false);
    let (charts, drawings, controls) = if draft || host.display_objects() == calc_host::DisplayObjects::Hidden {
        (Vec::new(), Vec::new(), Vec::new())
    } else {
        host.loaded().check_print_objects(id).map_err(|reason| unavailable("dc-971p.57", &reason))?;
        let mut objects = crate::objects::worksheet_objects(host, sheet, Some(&regions), controls, meter)?;
        if let Some(object) = alone {
            use calc_host::page_export::PagedObject;
            objects.charts.retain(|chart| matches!((object, &chart.source), (PagedObject::Chart(wanted), SourceRef::Object { name, .. }) if wanted == name));
            objects.drawings.retain(|drawing| *object == PagedObject::Shape(drawing.id));
            objects.controls.clear();
            if objects.charts.is_empty() && objects.drawings.is_empty() {
                return Err(unavailable("dc-3zb90", "A picture of this object"));
            }
        }
        if objects.unread_charts + objects.unread_drawings > 0 {
            return Err(unavailable("dc-971p.57", "Classic printing of worksheet objects"));
        }
        // An embedded object or an ActiveX control is its picture; without one that can be drawn, paper would miss it (dc-zjsg.11).
        let embedded = |drawing: &DrawingObject| host.loaded().sheet(id).is_some_and(|source| source.shapes().shapes.iter().any(|shape| shape.id == drawing.id && matches!(shape.kept.as_deref(), Some("OLE object" | "ActiveX control"))));
        if let Some(object) = objects.drawings.iter().find(|drawing| drawing.picture.as_ref().is_some_and(|picture| picture.data_url.is_none()) && embedded(drawing)) {
            return Err(unavailable("dc-971p.57", &format!("Printing the picture of {}", object.name)));
        }
        if let Some(control) = objects.controls.iter().find(|control| control.frame.is_none()) {
            return Err(unavailable("dc-971p.57", &format!("Printing form control {}", control.name)));
        }
        (objects.charts, objects.drawings, objects.controls)
    };
    // A note prints on the sheet only where its box stays open there; the others show at the pointer and print nothing.
    let mut open_notes = Vec::new();
    if comments == "asDisplayed" && !draft && host.display_objects() != calc_host::DisplayObjects::Hidden {
        let held = host.model().definitions().review_notes(id);
        meter.work(0, held.len() as u64, 0)?;
        for note in held.iter().filter(|note| note.shown) {
            let Some(look) = note_look(note) else { continue };
            let bounds = look.frame().rect(&layout, 1.);
            if plan.pages.iter().flat_map(|page| &page.regions).any(|region| bounds.intersects(&layout, region)) {
                meter.charge_payload((note.text.len() + look.retained_bytes()) as u64)?;
                open_notes.push(calc_skin::OpenNote { at: Key::of(note.at), text: note.text.clone(), look });
            }
        }
    }
    let budget = meter.limit;
    let (mut notes, mut note_marks) = (Vec::new(), Vec::new());
    if comments == "atEnd" {
        meter.work(0, host.model().definitions().review_notes(id).len() as u64, 0)?;
        let printed = plan.note_pages.iter().flatten().copied().collect::<BTreeSet<_>>();
        let pages = calc_host::print_plan::note_pages(host, id, &plan, limits, |at| printed.contains(&Key::of(at)))
            .map_err(|reason| Refusal::Excel { reason })?;
        for entry in pages.into_iter().flatten() {
            let mut marks = PrintNoteMarks { continued: entry.continued, ..Default::default() };
            let mut text = String::new();
            for (index, line) in entry.lines.iter().enumerate() {
                if index > 0 {
                    text.push('\n');
                }
                text += &line.text;
                marks.labels.extend(line.label.map(|label| (index as u32, label.to_owned())));
                marks.times.extend(line.time.is_some().then_some(index as u32));
            }
            meter.charge_payload(text.len() as u64)?;
            notes.push(text);
            note_marks.push(marks);
        }
    }
    for drawing in &drawings {
        let printable = drawing.frame.is_some() && if drawing.slicer.is_some() {
            true
        } else if drawing.kind == DrawingKind::Picture {
            // An embedded object's picture has no outline of its own.
            drawing.geometry.as_deref().is_none_or(|outline| outline == "rect")
                && drawing.picture.as_ref().is_some_and(|picture| picture.data_url.is_some())
        } else {
            // The page counts the images it waits for before printing, and not those inside a shape.
            drawing.appearance.is_some() && !holds_image(drawing)
        };
        if !printable {
            return Err(unavailable("dc-971p.57", &format!("Printing worksheet object {}", drawing.name)));
        }
    }
    let areas = plan.pages.iter().flat_map(|page| &page.regions).filter(|_| alone.is_none())
        .map(|region| grid_area(region.area)).collect::<Result<Vec<_>, _>>()?;
    let count = areas.iter().fold(0u64, |count, area| count.saturating_add(area.cell_count()));
    if count > budget.cells.min(limits.cells) {
        return Err(over_budget(count, 0));
    }
    let page = project_checked(host, &areas)?;
    let mut circular_holds = false;
    let mut external_caches = false;
    for cell in page.cells() {
        match cell.value() {
            ProjectedValue::Empty | ProjectedValue::Literal(_) => {}
            ProjectedValue::Calculated { calculation, .. } => {
                if calculation.stamp().is_some_and(|stamp| stamp.reads.uses_boundary_cache || stamp.reads.uses_imported_cache) {
                    return Err(invalid("Refresh cached inputs and recalculate before printing."));
                }
                circular_holds |= calculation.held_by_circular_rule();
                external_caches |= calculation.reads_external_links();
            }
            other => {
                let at = cell.at();
                let (sheet, place) = (host.model().sheet_by_id(at.sheet()).map(|sheet| sheet.name().text().to_string_lossy()), Key::of(at));
                let place = format!("{}!{}{}", sheet.unwrap_or_default(), calc_host::value::column_letters(place.3), place.2);
                return Err(invalid(&match other {
                    ProjectedValue::NotModeled { refusal, .. } => format!("{place} has no value to print: {refusal}"),
                    _ => format!("{place} has no current value. Calculate the workbook before printing."),
                }));
            }
        }
    }
    let mut cells = display_window(host, areas, &page, budget);
    if draft {
        cells.cells.iter_mut().for_each(leave_values);
    }
    let sheet = host.model().sheet_by_id(id).ok_or_else(|| invalid("Select a worksheet to print."))?;
    let print_area = crate::page_setup::print_area(host, id);
    let print_titles = crate::page_setup::print_titles(host, id);
    meter.charge_payload(print_area.len() as u64 + print_titles.len() as u64)?;
    // A picture of cells has no headers, and draft quality leaves pictures out.
    let header_pictures = if draft || settings.headers.is_empty() { Vec::new() } else { header_pictures(host, id, meter)? };
    let path = session.file_location().and_then(|name| Some(name[..=name.rfind(['/', '\\'])?].to_owned())).unwrap_or_default();
    Ok(WorksheetPrint {
        header_pictures,
        path,
        theme: host.theme_colours().to_vec(),
        text_ends: !explicit,
        print_area,
        print_titles,
        notes,
        note_marks,
        chart_layers: charts.iter().map(|chart| chart.layer).collect(),
        charts: charts.into_iter().map(|chart| (chart.frame, chart.image)).collect(),
        pictures: drawings,
        controls,
        open_notes,
        geometry,
        plan,
        settings,
        cells,
        sheet: sheet.name().text().to_string_lossy(),
        book: host.model().definitions().workbook_name().unwrap_or("Book1").to_owned(),
        circular_holds,
        external_caches,
    })
}

/// A table's rectangle and its data rows, without the header and totals.
pub(crate) fn table_bounds(table: &calc_doc_model::Table) -> (Area, Option<Area>) {
    let whole = Area::of(table.area);
    let Area(mut first, mut last) = whole;
    first.2 = first.2.saturating_add(table.header_rows);
    last.2 = last.2.saturating_sub(table.totals_rows);
    (whole, (first.2 <= last.2).then_some(Area(first, last)))
}

pub(crate) fn table_facts(table: &calc_doc_model::Table) -> calc_skin::TableFacts {
    use calc_skin::TableOption as Of;
    let look = &table.style;
    let options = [
        (Of::HeaderRow, table.header_rows > 0),
        (Of::TotalRow, table.totals_rows > 0),
        (Of::BandedRows, look.row_stripes),
        (Of::FirstColumn, look.first_column),
        (Of::LastColumn, look.last_column),
        (Of::BandedColumns, look.column_stripes),
        (Of::FilterButton, table.filter.is_some()),
    ];
    calc_skin::TableFacts {
        name: table.display_name.clone(),
        area: Area::of(table.area),
        options: options.into_iter().filter(|(_, on)| *on).map(|(option, _)| option).collect(),
        columns: table.columns.clone(),
    }
}

fn geometry(host: &HostState, id: calc_host::value::SheetId) -> WorksheetGeometry {
    let paged = matches!(host.sheet_view(id).and_then(|v| v.mode),
        Some(calc_host::SheetViewMode::PageBreakPreview | calc_host::SheetViewMode::PageLayout));
    let plan = if paged {
        let print = calc_host::print_plan::print_geometry(host, id);
        calc_host::print_plan::print_plan(host, id, &print, (0, 0), PrintLimits::PREVIEW).ok()
    } else {
        None
    };
    geometry_with_plan(host, id, plan.as_ref())
}

/// Whether the page measures the letters in a cell for its row: they are larger than the Normal style's, or wrap.
fn measured_letters(host: &HostState) -> impl Fn(CellKey) -> bool + '_ {
    let normal = crate::cell_format::normal_face(host).map_or(20., |face| face.line());
    move |at| {
        host.cell_alignment(at).is_some_and(|alignment| alignment.wrap_text)
            || crate::cell_format::cell_face(host, host.cell_style(at)).is_some_and(|face| face.line() > normal)
    }
}

fn geometry_with_plan(
    host: &HostState,
    id: calc_host::value::SheetId,
    plan: Option<&calc_skin::print::PrintPlan>,
) -> WorksheetGeometry {
    let geometry = host.sheet_geometry(id);
    let size = geometry.as_ref();
    let view = host.sheet_view(id);
    let definitions = host.model().definitions();
    let panes = definitions.frozen_panes(id);
    let tables = definitions.tables().iter().filter(|table| table.sheet == id);
    let table_bounds = tables.clone().map(table_bounds).collect();
    let table_facts = tables.clone().map(table_facts).collect();
    let filters = definitions.auto_filter(id).into_iter().chain(tables.filter_map(|table| table.filter.as_ref()));
    let mode = view.as_ref().and_then(|v| v.mode);
    let page_breaks = plan.filter(|_| mode == Some(calc_host::SheetViewMode::PageBreakPreview)).map(|plan| {
        let breaks = plan.breaks();
        calc_skin::PageBreaks { rows: breaks.rows, columns: breaks.columns }
    });
    let page_bodies = plan.filter(|_| matches!(mode,
        Some(calc_host::SheetViewMode::PageBreakPreview | calc_host::SheetViewMode::PageLayout)))
        .into_iter().flat_map(|plan| plan.pages.iter().map(|page| page.body)).collect();
    // Grid, AutoFit and print all take stored widths, including the cell padding.
    // The Column Width dialog displays 8.43 for the standard 64 px column.
    let digit = host.default_digit_px();
    let default_column_width = size.and_then(|g| g.default_column_width).unwrap_or_else(|| {
        metrics::sheet_metrics(Some(metrics::SheetBands {
            base_column_width: size.and_then(|g| g.base_column_width),
            default_digit_px: Some(digit),
            ..Default::default()
        })).col_width / digit
    });
    let measured = measured_letters(host);
    WorksheetGeometry {
        rows: size
            .into_iter()
            .flat_map(|g| g.rows.iter())
            // The page measures the letters of a row that grew itself, which is more exact than the host's estimate.
            .map(|(&row, format)| {
                let own = host.row_grew(id, row) && CellKey::new(id, row, 1).ok()
                    .zip(CellKey::new(id, row, calc_host::value::MAX_COLUMNS).ok())
                    .and_then(|(first, last)| GridArea::new(first, last).ok())
                    .is_some_and(|area| host.model().cells(area).into_iter().flatten().any(|(at, _)| measured(at)));
                (row, format.height.filter(|_| !own), format.hidden)
            })
            .collect(),
        rows_hidden: size.is_some_and(|g| g.rows_hidden),
        columns: size
            .into_iter()
            .flat_map(|g| &g.columns)
            .map(|span| (span.first, span.last, span.width, span.hidden))
            .collect(),
        default_row_height: size
            .and_then(|g| g.default_row_height)
            .unwrap_or_else(|| host.default_font_row_points()),
        default_column_width,
        default_digit_px: digit,
        normal_face: crate::cell_format::normal_face(host),
        merges: host.merged_areas(id).into_iter().map(Area::of).collect(),
        frozen_rows: panes.map_or(0, |p| p.rows()),
        frozen_columns: panes.map_or(0, |p| p.columns()),
        zoom: view.unwrap_or_default().display_zoom(),
        hide_drawing_objects: host.display_objects() == calc_host::DisplayObjects::Hidden,
        show_formulas: view.as_ref().and_then(|v| v.show_formulas).unwrap_or(false),
        show_outline_symbols: view.as_ref().and_then(|v| v.show_outline_symbols),
        view_mode: view.as_ref().and_then(|v| v.mode).map(|mode| match mode {
            calc_host::SheetViewMode::Normal => calc_skin::SheetViewMode::Normal,
            calc_host::SheetViewMode::PageLayout => calc_skin::SheetViewMode::PageLayout,
            calc_host::SheetViewMode::PageBreakPreview => calc_skin::SheetViewMode::PageBreakPreview,
        }),
        page_breaks,
        page_bodies,
        page: Some(Box::new(crate::page_setup::layout(host, id))),
        show_grid_lines: view.and_then(|v| v.show_grid_lines),
        hide_headings: view.as_ref().and_then(|v| v.show_row_col_headers) == Some(false),
        auto_filter_areas: filters.clone().map(|filter| Area::of(filter.area)).collect(),
        no_filter_arrows: filters.clone().flat_map(|filter| {
            let Key(slot, generation, row, _) = Key::of(filter.area.first());
            filter.hidden_buttons.union(&filter.merged_buttons).map(move |&col| Key(slot, generation, row, col))
        }).collect(),
        filtered_headers: filters.flat_map(|filter| {
            let Key(slot, generation, row, _) = Key::of(filter.area.first());
            filter.columns.keys().map(move |&col| Key(slot, generation, row, col))
        }).collect(),
        pivot_tables: host.model().definitions().pivots().sheet(id).into_iter().flat_map(|sheet| &sheet.tables)
            .map(|table| Area::of(table.area)).collect(),
        pivot_names: host.model().definitions().pivots().sheet(id).into_iter().flat_map(|sheet| &sheet.tables)
            .map(|table| calc_skin::PivotName { name: table.name.clone(), empty: table.is_frame() && !table.collapsed }).collect(),
        pivot_arrows: calc_host::pivot_arrows(host, id).into_iter().map(|arrow| Key::of(arrow.at)).collect(),
        table_bounds,
        tables: table_facts,
        entry_lists: entry_lists(definitions, id),
        row_groups: outline_bands(definitions, id, calc_doc_model::Axis::Rows),
        column_groups: outline_bands(definitions, id, calc_doc_model::Axis::Columns),
        summary_above: !definitions.axis_layouts().summary_after(id, calc_doc_model::Axis::Rows),
        summary_left: !definitions.axis_layouts().summary_after(id, calc_doc_model::Axis::Columns),
    }
}

fn entry_lists(definitions: &calc_doc_model::Definitions, sheet: calc_host::value::SheetId) -> Vec<Area> {
    let Sheet(slot, generation) = Sheet::of(sheet);
    let area = |(top, left, bottom, right): (u32, u32, u32, u32)| Area(Key(slot, generation, top, left), Key(slot, generation, bottom, right));
    let lists = definitions.validations(sheet).iter().filter(|rule| rule.kind == "list" && rule.in_cell_dropdown);
    let totals = definitions.tables().iter().filter(|table| table.sheet == sheet && table.totals_rows > 0);
    lists.flat_map(|rule| rule.areas.iter().copied().map(area)).chain(totals.map(|table| {
        let Area(first, last) = Area::of(table.area);
        Area(Key(first.0, first.1, last.2, first.3), last)
    })).collect()
}

fn outline_bands(
    definitions: &calc_doc_model::Definitions,
    sheet: calc_host::value::SheetId,
    axis: calc_doc_model::Axis,
) -> Vec<calc_skin::OutlineBand> {
    definitions
        .axis_layouts()
        .outline_groups(sheet, axis)
        .into_iter()
        .map(|group| calc_skin::OutlineBand {
            first: group.first,
            last: group.last,
            level: group.level,
            summary: group.summary,
            collapsed: group.collapsed,
        })
        .collect()
}

fn fit_metrics(geometry: &WorksheetGeometry) -> metrics::GridMetrics {
    metrics::sheet_metrics(Some(metrics::SheetBands {
        rows: &geometry.rows,
        columns: &geometry.columns,
        rows_hidden: geometry.rows_hidden,
        default_row_height: Some(geometry.default_row_height),
        default_column_width: Some(geometry.default_column_width),
        default_digit_px: Some(geometry.default_digit_px),
        ..Default::default()
    }))
}

fn fit_contents(
    host: &calc_host::HostState,
    target: GridArea,
    rows: bool,
    automatic: bool,
    bands: &[(u32, u32)],
    meter: &mut QueryWork,
) -> Result<AutoFitContents, Refusal> {
    let sheet = checked_sheet(host, Sheet::of(target.sheet()))?;
    let geometry = geometry(host, sheet);
    let unsupported = |what: &str| unavailable("dc-s2xup", what);
    let label = if rows { "AutoFit Row Height" } else { "AutoFit Column Width" };
    if geometry.show_formulas || (!rows && geometry.default_digit_px != 7.0) {
        return Err(unsupported(&format!("{label} in this worksheet display")));
    }
    let metrics = fit_metrics(&geometry);
    let visible = |at: CellKey| !rows || metrics.width(at.column()) > 0.0 && metrics.height(at.row()) > 0.0;
    let normal_line = geometry.normal_face.as_ref().map_or(20., calc_skin::CellFace::line);
    let merges = host.merged_areas(sheet);
    let keys = if automatic {
        // This is a read, including on protected sheets.
        let mut keys = Vec::new();
        let formats = host.styles();
        // A row also grows to hold a font larger than the Normal style's.
        let larger = |style| crate::cell_format::cell_face(host, style).is_some_and(|face| face.line() > normal_line);
        let larger: Vec<bool> = (0..formats.cell_formats.len()).map(|style| larger(style as u32)).collect();
        if larger.contains(&true) || formats.cell_formats.iter().chain(&formats.cell_style_formats)
            .any(|format| format.alignment.as_ref().is_some_and(|alignment| alignment.wrap_text))
        {
            let stored: BTreeSet<_> = geometry.rows.iter()
                .filter_map(|&(row, height, _)| height.map(|_| row)).collect();
            for (at, _) in host.model().sheet_cells(sheet).into_iter().flatten() {
                meter.work(1, 0, 0)?;
                if !stored.contains(&at.row()) && visible(at)
                    && (host.cell_alignment(at).is_some_and(|alignment| alignment.wrap_text)
                        || larger.get(host.cell_style(at) as usize) == Some(&true))
                    && merges.iter().find(|merge| merge.contains(at)).is_none_or(|merge| calc_host::merge_counts(*merge, at, true))
                {
                    keys.push(at);
                }
            }
        }
        keys
    } else {
        meter.work(0, bands.len() as u64, 0)?;
        let keys = calc_host::autofit_band_cells(host, target, rows, bands, visible)
            .map_err(|reason| unsupported(&reason))?;
        meter.work(keys.len() as u64, 0, 0)?;
        keys
    };
    fit_samples(host, sheet, rows, automatic, keys, meter)
}

/// What decides the widths of a PivotTable's columns: the longest texts of its cells `keys`. A worksheet whose widths
/// can't be measured keeps them.
fn pivot_columns(
    host: &HostState,
    sheet: calc_host::value::SheetId,
    keys: Vec<CellKey>,
    meter: &mut QueryWork,
) -> Result<Option<calc_skin::PivotColumns>, Refusal> {
    if geometry(host, sheet).default_digit_px != 7.0 {
        return Ok(None);
    }
    let merges = host.merged_areas(sheet);
    let keys: Vec<_> = keys.into_iter()
        .filter(|at| merges.iter().find(|merge| merge.contains(*at)).is_none_or(|merge| calc_host::merge_counts(*merge, *at, false)))
        .collect();
    meter.work(keys.len() as u64, 0, 0)?;
    let mut contents = match fit_samples(host, sheet, false, false, keys, meter) {
        Ok(contents) => contents,
        Err(Refusal::NotModelled { .. }) => return Ok(None),
        Err(refused) => return Err(refused),
    };
    keep_longest(&mut contents.samples, 8);
    Ok((!contents.samples.is_empty()).then(|| calc_skin::PivotColumns { sheet: Sheet::of(sheet), contents }))
}

/// Leaves the `most` longest of each column's texts that are drawn alike: only the longest can decide its width.
fn keep_longest(samples: &mut Vec<AutoFitSample>, most: usize) {
    let length = |sample: &AutoFitSample| {
        sample.text.bytes().map(|ch| calc_skin::normal_label_advance(ch).unwrap_or(8)).sum::<i32>() + sample.arrow.unwrap_or(0) as i32
    };
    samples.sort_by_cached_key(|sample| (sample.band, std::cmp::Reverse(length(sample))));
    let mut kept: Vec<AutoFitSample> = Vec::new();
    for sample in samples.drain(..) {
        let alike = kept.iter().rev().take_while(|other| other.band == sample.band)
            .filter(|other| other.font == sample.font && other.face == sample.face && other.icon == sample.icon && other.wrap_width == sample.wrap_width)
            .take(most).count();
        if alike < most {
            kept.push(sample);
        }
    }
    *samples = kept;
}

/// What stands before the text of a PivotTable's label at `at`.
fn expander(host: &HostState, at: CellKey) -> Option<calc_skin::PivotExpander> {
    Some(match calc_host::pivot_button(host, at)? {
        calc_host::PivotButton::Expanded => calc_skin::PivotExpander::Expanded,
        calc_host::PivotButton::Collapsed => calc_skin::PivotExpander::Collapsed,
        calc_host::PivotButton::Room => calc_skin::PivotExpander::Room,
    })
}

/// The texts of `keys` as their cells show them, for whoever measures them.
fn fit_samples(
    host: &calc_host::HostState,
    sheet: calc_host::value::SheetId,
    rows: bool,
    automatic: bool,
    keys: Vec<CellKey>,
    meter: &mut QueryWork,
) -> Result<AutoFitContents, Refusal> {
    let geometry = geometry(host, sheet);
    let metrics = fit_metrics(&geometry);
    let usual_width = fit_metrics(&WorksheetGeometry { columns: Vec::new(), ..geometry.clone() }).width(1);
    let merges = host.merged_areas(sheet);
    let normal_line = geometry.normal_face.as_ref().map_or(20., calc_skin::CellFace::line);
    let unsupported = |what: &str| unavailable("dc-s2xup", what);
    let label = if rows { "AutoFit Row Height" } else { "AutoFit Column Width" };
    let projection = calc_host::project(host, &ProjectionRequest { cells: keys })
        .map_err(|error| invalid(error.to_string()))?;
    let conditional = host.conditional_formats(sheet);
    let pivot_arrows: Vec<_> = calc_host::pivot_arrows(host, sheet).into_iter().map(|arrow| arrow.at).collect();
    let styles = host.table_looks(sheet);
    /// The page measures up to so many texts, of longer columns this many of each kind.
    const MANY_TEXTS: usize = 4_096;
    const LONGEST: usize = 64;
    let mut samples = Vec::new();
    let mut sorted_at = 2 * MANY_TEXTS;
    for projected in projection.cells() {
        let at = projected.at();
        // A PivotTable's bold labels are wider.
        let dress = styles.look(host, at).filter(|look| matches!(look, calc_host::StyleLook::Over(_)));
        let look = conditional.look(host, at);
        // A column is as wide as the bold letters or the number format of a conditional format want it.
        let mut cell = show_cell_with(host, projected, dress.as_ref(), look.as_ref().filter(|_| !rows));
        // A cell that shows its icon alone asks for no width.
        let icon_alone = !rows && look.as_ref().and_then(|look| look.icon.as_ref()).is_some_and(|icon| !icon.show_value);
        if cell.text.is_empty() || icon_alone {
            continue;
        }
        // Merged cells give their row one line's height, whether they wrap or hold several lines (dc-l3q7i).
        let merged = rows && merges.iter().any(|merge| merge.contains(at));
        if merged {
            cell.text = cell.text.replace(['\r', '\n'], " ");
        }
        let spread = host.cell_alignment(at).is_some_and(|alignment| matches!(alignment.horizontal.as_deref(), Some("justify" | "distributed")));
        let wrap = rows && !merged && (cell.wrap_text || spread) && matches!(cell.shown.value, RawValue::Text(_));
        if automatic && !wrap && !cell.face.as_ref().is_some_and(|face| face.line() > normal_line) {
            continue;
        }
        let alignment = host.cell_alignment(at);
        let number = matches!(cell.shown.value, RawValue::Number { .. });
        // The file counts 1 to 90 upwards, 91 to 180 downwards, and says 255 for letters below each other.
        let turn = alignment.and_then(|alignment| alignment.text_rotation.as_deref()?.trim().parse::<i16>().ok())
            .filter(|rotation| !merged && (1..=180).contains(rotation) || *rotation == 255 && !merged)
            .map(|rotation| calc_skin::TextTurn { degrees: if (91..=180).contains(&rotation) { 90 - rotation } else { rotation }, number });
        let unlike = turn.is_some() || alignment.is_some_and(|alignment| {
            alignment.shrink_to_fit || rows && alignment.indent.as_deref().is_some_and(|indent| indent != "0")
                || matches!(alignment.horizontal.as_deref(), Some("fill" | "justify" | "distributed"))
        }) || (!wrap && cell.text.contains('\n'))
            || crate::cell_format::has_unmeasured_font(host, cell.style)
            || matches!(cell.shown.value, RawValue::Other { .. })
            || look.as_ref().is_some_and(|look| {
                look.bold.is_some() || look.italic.is_some() || look.number_format.is_some()
                    || look.icon.as_ref().is_some_and(|icon| !icon.show_value)
            });
        // A row that nobody fitted keeps its height for a cell that is not measured to the pixel.
        if automatic && unlike {
            continue;
        }
        // Without wrapping, a line break inside a text shows no second line.
        let wraps = alignment.is_some_and(|alignment| alignment.wrap_text || matches!(alignment.horizontal.as_deref(), Some("justify" | "distributed")));
        let mut controls = 0;
        if turn.is_none() && !wrap && !(wraps && !rows) {
            // It takes the six pixels of a character that no font has, and so does a tab.
            controls = cell.text.chars().filter(|character| matches!(character, '\n' | '\t')).count() as u32;
            cell.text = cell.text.replace(['\r', '\n', '\t'], "");
        }
        // Excel gives a number with decimals in General three pixels more, unless its cell wraps.
        let general = number && !wraps && turn.is_none() && cell.text.contains(['.', ','])
            && host.number_format(at).is_none_or(|format| format.eq_ignore_ascii_case("General"))
            && look.as_ref().is_none_or(|look| look.number_format.is_none());
        // A column keeps wrapped text as it wraps now, so it gets no wider for it.
        let column_wrap = !rows && wraps && turn.is_none() && matches!(cell.shown.value, RawValue::Text(_));
        // Excel 16.0 widens a header with a filter arrow by 12 points, a centred one by 24, and covers the end of one
        // at the right (dc-l3q7i).
        let button = calc_host::filter_header_area(host, at).is_some() || pivot_arrows.contains(&at);
        let arrow = button.then_some(()).and_then(|()| {
            let horizontal = host.cell_alignment(at).and_then(|alignment| alignment.horizontal.clone());
            match (horizontal.as_deref().unwrap_or("general"), &cell.shown.value) {
                ("right", _) | ("general", RawValue::Number { .. }) => None,
                ("center" | "centerContinuous", _) | ("general", RawValue::Logical(_) | RawValue::Error(_)) => Some(32),
                _ => Some(16),
            }
        });
        let sample = AutoFitSample {
            band: if rows { at.row() } else { at.column() },
            text: cell.text,
            font: cell.font_effects,
            face: cell.face,
            borders: cell.borders,
            // In a narrower column than the sheet's usual one, Excel wraps for fitting as in the usual one (16.0.20729).
            wrap_width: (wrap && turn.is_none() || column_wrap).then(|| {
                let width = metrics.width(at.column());
                if rows { width } else { width.max(usual_width) }
            }),
            icon: !rows && look.is_some_and(|look| look.icon.is_some_and(|icon| icon.is_drawn())),
            // Excel's step of indent is nine pixels.
            arrow: if rows { None } else {
                let indent = host.cell_alignment(at).and_then(|alignment| alignment.indent.as_deref()?.parse::<u32>().ok()).unwrap_or(0);
                let button = expander(host, at).map_or(0, |_| calc_skin::PivotExpander::room(indent));
                let general = if general { 3 } else { 0 };
                Some(arrow.unwrap_or(0) + 9 * indent + button + general + 6 * controls).filter(|pixels| *pixels > 0)
            },
            turn,
            script: crate::cell_format::script(host, cell.style),
            line: crate::cell_format::measured_line(host, cell.style),
        };
        samples.push(sample);
        // A column of a long list is measured by its longest texts.
        if !rows && samples.len() == sorted_at {
            keep_longest(&mut samples, LONGEST);
            sorted_at = samples.len() + MANY_TEXTS;
        }
    }
    if !rows && samples.len() > MANY_TEXTS {
        keep_longest(&mut samples, LONGEST);
    }
    for sample in &samples {
        meter.charge_bytes(sample)?;
    }
    Ok(AutoFitContents { default_row_height: geometry.default_row_height, normal_face: geometry.normal_face, samples })
}

/// What `Range.AutoFit` measures in `cells` of a sheet, for a program without a page: the texts as the cells show
/// them, with their fonts, and the width that a wrapped text has.
pub fn autofit_contents(host: &calc_host::HostState, sheet: calc_host::value::SheetId, rows: bool, cells: Vec<CellKey>) -> Result<AutoFitContents, String> {
    let unlimited = Budget { cells: u64::MAX, nodes: u64::MAX, edges: u64::MAX, bytes: u64::MAX, millis: u64::MAX };
    let mut meter = QueryWork::scan(unlimited, "Choose fewer cells to fit");
    fit_samples(host, sheet, rows, false, cells, &mut meter).map_err(|refusal| match refusal {
        Refusal::NotModelled { what, .. } => what,
        other => format!("{other:?}"),
    })
}

/// A cell's formula as the evaluator of its own parts.
struct WorkbookExpression<'a> {
    host: &'a HostState,
    formula: calc_host::FormulaInspection<'a>,
    meter: &'a mut QueryWork,
    from_shown: bool,
}

impl<'a> WorkbookExpression<'a> {
    fn new(host: &'a HostState, at: CellKey, meter: &'a mut QueryWork) -> Result<Self, String> {
        Ok(Self { host, formula: host.inspect_formula(at)?, meter, from_shown: false })
    }
}

impl calc_formula_kernel::parts::PartEvaluator for WorkbookExpression<'_> {
    fn calculate(&mut self, text: &str) -> Result<CalcValue, String> {
        self.meter
            .check()
            .map_err(|_| "Not shown: the formula takes too long to work out part by part.".to_string())?;
        self.formula.evaluate(text).map_err(|refusal| calc_host::inspection_reason(&refusal).to_owned())
    }

    fn profile(&self) -> Option<calc_host::FormatProfile> {
        self.host.options().locale.clone()
    }

    // A formula that does not run again as a whole, such as one that calls VBA, is taken part by part.
    fn trace_pass(&mut self, formula: &str) -> Option<Result<calc_formula_kernel::parts::RecordedNodes, String>> {
        let (value, nodes) = self.formula.trace(formula).ok()?;
        self.from_shown = self.formula.published().is_some_and(|shown| same_result(&value, &shown));
        Some(Ok(nodes))
    }

    fn pass_is_shown(&self) -> bool {
        self.from_shown
    }

    fn shown_result(&self) -> Option<CalcValue> {
        self.formula.published()
    }
}

/// Whether a formula's value is the result its cells show.
fn same_result(value: &CalcValue, shown: &CalcValue) -> bool {
    let cells = |value: &CalcValue| match value.as_array() {
        Some(array) => (
            array.shape().rows,
            array.iter_row_major().map(CalcValue::shown_as_spill_cell).collect(),
        ),
        None => (1, vec![value.shown_as_spill_cell()]),
    };
    cells(value) == cells(shown)
}

fn expression_tree(
    host: &HostState,
    at: CellKey,
    stamp: Stamp,
    meter: &mut QueryWork,
) -> Result<Evidence<calc_skin::parts::Trace>, Refusal> {
    if host.has_pending_calculation() {
        return Ok(Evidence::Unavailable {
            reason: "The workbook is still calculating.".into(),
        });
    }
    let Some(input @ calc_doc_model::CellInput::Formula(_)) = host.model().cell(at) else {
        return Ok(Evidence::Unavailable {
            reason: "This cell has no formula.".into(),
        });
    };
    let mut evaluator = match WorkbookExpression::new(host, at, meter) {
        Ok(evaluator) => evaluator,
        Err(reason) => return Ok(Evidence::Unavailable { reason }),
    };
    let formula = host.shown_formula_text(at, &entry_text(Some(input)));
    let mut body = calc_formula_kernel::parts::trace(&mut evaluator, &formula);
    // Manual calculation: the parts read what the sheet shows now, the result may be older.
    if !evaluator.from_shown && host.calculation_state() != 0 {
        body.note.push_str(" The workbook has changes that are not calculated yet.");
    }
    meter.check()?;
    Ok(Evidence::Derived {
        from: Derivation::ExpressionStructure,
        at: stamp,
        body,
    })
}

fn attach_result_aliases(
    host: &HostState,
    changes: &mut [query::FormulaResultChange],
    meter: &mut QueryWork,
) -> Result<(), Refusal> {
    for name in host.model().definitions().name_table().nodes() {
        meter.work(0, 1, 0)?;
        let Some((area, spill)) = host.stable_name_source(name.id()) else { continue };
        let definition = name.definition();
        for change in changes.iter_mut() {
            let matches = if spill {
                change.spill_anchor.unwrap_or(change.at) == Key::of(area.first())
            } else {
                change.at.cell().is_some_and(|at| area.contains(at))
            };
            if matches {
                meter.work(0, 0, 1)?;
                change.aliases.push(query::ResultAlias {
                    name: definition.name.clone(),
                    scope: inventory::name_scope(definition.scope),
                });
            }
        }
    }
    Ok(())
}

fn close_summary(state: &State, meter: &mut QueryWork) -> Result<CloseSummary, Refusal> {
    let stamp = state.stamp();
    let held = state.session(); let host = held.host();
    let after = host.model();
    let before = host.loaded().model();
    // Once saved, the file no longer holds the model that was loaded: any later change counts.
    let resaved = state.saved_at.model != state.opened_at.model || state.saved_at.view != state.opened_at.view;
    let mut result = CloseSummary {
        layout_edited: stamp.view != state.saved_at.view
            && (resaved || after.view_part() != before.view_part()),
        ..CloseSummary::default()
    };
    result.has_changes = result.layout_edited;
    if stamp.model == state.saved_at.model {
        return Ok(result);
    }
    result.has_changes |= resaved;
    let literal = |input: &calc_doc_model::CellInput| !matches!(input, calc_doc_model::CellInput::Formula(_));
    let mut retained = BTreeSet::new();
    for sheet in after.sheets() {
        for (at, input) in after.sheet_cells(sheet.id()).into_iter().flatten() {
            meter.work(1, 0, 0)?;
            result.has_changes |= before.cell(at) != Some(input);
            if literal(input) {
                let original = host.source_at_open(at);
                if let Some(original) = original {
                    retained.insert(original);
                }
                let earlier = original.and_then(|at| before.cell(at));
                result.changed_inputs += u64::from(earlier != Some(input));
            }
        }
    }
    for sheet in before.sheets() {
        for (at, input) in before.sheet_cells(sheet.id()).into_iter().flatten() {
            meter.work(1, 0, 0)?;
            result.has_changes |= after.cell(at).is_none();
            if literal(input) && !retained.contains(&at) {
                result.changed_inputs += 1;
            }
        }
    }
    for (sheet, scenarios) in after.definitions().all_scenarios() {
        let prior = after.sheet_by_id(sheet)
            .and_then(|sheet| before.sheet_by_key(sheet.key()))
            .and_then(|sheet| before.definitions().scenarios(sheet.id()));
        let mut existing = BTreeSet::new();
        for scenario in prior.into_iter().flat_map(|record| &record.entries) {
            meter.work(0, 1, 0)?;
            existing.insert((scenario.source_index, scenario.source_index.is_none()
                .then(|| scenario.name.to_ascii_lowercase())));
        }
        for scenario in &scenarios.entries {
            meter.work(0, 1, 0)?;
            let identity = (scenario.source_index, scenario.source_index.is_none()
                .then(|| scenario.name.to_ascii_lowercase()));
            result.added_scenarios += u64::from(!existing.contains(&identity));
        }
    }
    result.has_changes |= result.changed_inputs != 0
        || result.added_scenarios != 0
        || after.sheets() != before.sheets()
        || after.definitions() != before.definitions()
        || after.layout() != before.layout();
    meter.check()?;
    Ok(result)
}

fn trail_facts(trail: &calc_doc_model::ViewTrail) -> TrailFacts {
    use calc_doc_model::ViewTrailOutcome;
    TrailFacts {
        enabled: trail.enabled,
        dropped: trail.dropped,
        events: trail
            .events()
            .iter()
            .map(|event| TrailEvent {
                timestamp_millis: event.timestamp_millis,
                agent: event.agent.clone(),
                proposal: ProposalId(event.proposal.clone()),
                unit: UnitId(event.unit.clone()),
                intent: event.intent.clone(),
                targets: event.targets.clone(),
                outcome: match event.outcome {
                    ViewTrailOutcome::Accepted => TrailOutcome::Accepted,
                    ViewTrailOutcome::Rejected => TrailOutcome::Rejected,
                    ViewTrailOutcome::Undone => TrailOutcome::Undone,
                },
            })
            .collect(),
    }
}
