//! Copy a worksheet within its book (dc-e0v7r.1): one plan for the tab menu's Move or Copy and for
//! `Worksheet.Copy`. The plan inserts the new sheet and fills it in one batch, so one Undo removes the
//! whole copy and a refusal leaves the book as it was. The copy reads itself, as Excel's does (dc-99tlz): a
//! reference without a sheet name keeps its text, one that names the source names the copy, and a workbook name
//! that refers to the source gets a twin local to the copy. Sheet content the copy could not hold refuses the
//! plan before anything changes; it never leaves something out without saying so.
use crate::{CellEdit, HostState, Selection};
use calc_doc_model::value::{CellKey, GridArea, SheetId};
use calc_doc_model::{Axis, AxisFormatEdit, CellInput, ModelRoot, NameScope, SheetEdit, SheetVisibility};
use std::sync::Arc;

/// The bead that owns sheet content a copy does not carry.
const OWNER: &str = "dc-oxh8w.43";
/// A sheet name has at most 31 UTF-16 code units.
const NAME_LIMIT: usize = 31;

/// A planned copy: the edits of one batch, and what the session holds beside the document.
#[derive(Clone, Debug)]
pub struct SheetCopy {
    source: SheetId,
    sheet: SheetId,
    name: String,
    edits: Vec<CellEdit>,
    selection: Selection,
    hidden: bool,
    /// Its ActiveX controls; each has its drawing object among the edits.
    active_x: Vec<calc_doc::SheetActiveXControl>,
}

impl SheetCopy {
    /// The identity the new sheet gets when the plan is committed.
    pub fn sheet(&self) -> SheetId {
        self.sheet
    }
    /// The new sheet's name.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// The batch: the insertion first, then what fills the sheet.
    pub fn edits(&self) -> &[CellEdit] {
        &self.edits
    }
    /// What the window selects on the copy: the cells it has selected on the source.
    pub fn selection(&self) -> &Selection {
        &self.selection
    }
    /// Whether the copy is hidden, as its source is. The window then stays on the sheet it shows.
    pub fn hidden(&self) -> bool {
        self.hidden
    }
}

/// Excel's answer to copying a very hidden sheet (16.0.20625, 2026-12-22).
pub(crate) const VERY_HIDDEN: &str = "Unable to get the Copy property of the Worksheet class";

/// Why a worksheet cannot be copied. Nothing has changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetCopyRefusal {
    /// The sheet holds something the copy would lose.
    NotModelled {
        /// What the sheet has, in words that follow "a sheet with".
        what: String,
        /// The bead that will carry it.
        owner: &'static str,
    },
    /// The workbook refuses the copy.
    Refused(String),
}

impl std::fmt::Display for SheetCopyRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SheetCopyRefusal::NotModelled { what, .. } => {
                write!(f, "This sheet cannot be copied yet: it has {what}. Nothing was changed.")
            }
            SheetCopyRefusal::Refused(why) => f.write_str(why),
        }
    }
}
impl std::error::Error for SheetCopyRefusal {}

fn refused(why: impl ToString) -> SheetCopyRefusal {
    SheetCopyRefusal::Refused(why.to_string())
}

/// The part of a sheet name before its copy number, and that number: `Sheet1 (4)` is `Sheet1 ` and 4, `(2)` is
/// nothing and 2, and empty brackets count as 0.
fn numbered(name: &str) -> Option<(&str, u32)> {
    let (base, number) = name.strip_suffix(')')?.rsplit_once('(')?;
    if !number.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((base, if number.is_empty() { 0 } else { number.parse().ok()? }))
}

/// Excel's name for a copy (16.0.20625, 2026-12-22, dc-99tlz): `Sheet1 (2)` for `Sheet1`, and a name that ends in
/// a number in brackets counts up from that number, with a space before the bracket only when it had one. A number
/// in use is passed over, and the text before the bracket is cut so that the whole name fits.
pub(crate) fn copy_name(model: &ModelRoot, source: &str) -> String {
    let (base, space, first) = match numbered(source) {
        Some((base, number)) => match base.strip_suffix(' ') {
            Some(base) => (base, " ", number.saturating_add(1)),
            None => (base, "", number.saturating_add(1)),
        },
        None => (source, " ", 2),
    };
    (first..=u32::MAX)
        .map(|n| {
            let suffix = format!("{space}({n})");
            let room = NAME_LIMIT - suffix.encode_utf16().count();
            let mut kept = String::new();
            for ch in base.chars() {
                if kept.encode_utf16().count() + ch.len_utf16() > room {
                    break;
                }
                kept.push(ch);
            }
            kept + &suffix
        })
        .find(|name| {
            !model.sheets().iter().any(|s| {
                calc_value::workbook_names_equal(&s.name().text().to_string_lossy(), name)
            })
        })
        .expect("a free sheet name")
}

/// Refuses a sheet with content the copy cannot hold.
pub(crate) fn check_copyable(
    host: &HostState,
    source: SheetId,
) -> Result<(), SheetCopyRefusal> {
    let refuse = |what: &str| {
        Err(SheetCopyRefusal::NotModelled { what: what.to_owned(), owner: OWNER })
    };
    let model = host.model();
    let defs = model.definitions();
    let Some(entry) = model.sheet_by_id(source) else {
        return Err(refused("The worksheet is unavailable"));
    };
    if entry.visibility() == SheetVisibility::VeryHidden {
        return Err(refused(VERY_HIDDEN));
    }
    let chart_sheet = entry.kind() == calc_doc_model::SheetKind::Chart;
    if chart_sheet && defs.charts(source).len() != 1 {
        return refuse("a chart that could not be read in place of cells");
    }
    if crate::shapes::for_sheet_copy(host, source).is_err() {
        return refuse("SmartArt, ink, a slicer or another object that cannot be copied");
    }
    if defs.scenarios(source).is_some() {
        return refuse("scenarios");
    }
    if defs.pivots().tables().any(|table| table.area.sheet() == source) {
        return refuse("PivotTables");
    }
    if defs.unloaded_cells().any(|(at, _)| at.sheet() == source && defs.data_table_containing(at).is_none()) {
        return refuse("cells that could not be read");
    }
    let links = defs.review_links(source);
    if links.iter().any(|link| link.target.is_none() && link.location.is_none())
        || !links.is_empty()
            && host.loaded().check_sorted_links(model, source, links).is_err()
    {
        return refuse("hyperlinks with unread fields");
    }
    let unread = |filter: &calc_doc_model::AutoFilter| filter.unsupported;
    if defs.auto_filter(source).is_some_and(unread) {
        return refuse("an AutoFilter the host does not model");
    }
    let tables = || defs.tables().iter().filter(|table| table.sheet == source);
    if tables().any(|table| table.source.is_some()) {
        return refuse("a table that a query fills");
    }
    if tables().any(|table| table.axis_opaque || table.filter.as_ref().is_some_and(unread)) {
        return refuse("a table with records the host does not model");
    }
    if defs.conditional_rules(source).iter().any(|rule| {
        calc_doc::conditional_rule(rule).map_or(true, |read| read.has_unheld_extension())
    }) {
        return refuse("conditional formats the host does not model");
    }
    if let Some(loaded) = host.loaded().sheet(source) {
        if loaded.is_macro_sheet() || loaded.preserved_kind().is_some() && !chart_sheet {
            return refuse("something other than worksheet cells");
        }
        if loaded.lotus_evaluation() {
            return refuse("transition formula evaluation");
        }
        if loaded.shapes().unread != 0 || loaded.charts().unread != 0 {
            return refuse("drawing objects");
        }
        if !loaded.review().unsupported.is_empty() {
            // Rules of the extension list stand in the same list as notes and comments.
            let rules = loaded.review().unsupported.iter().all(|what| what.contains("conditional rules"));
            return refuse(if rules { "conditional formats the host does not model" } else { "notes or comments that could not be read" });
        }
        if loaded.conditional_formats().iter().any(|format| format.unread_container) {
            return refuse("conditional formats the host does not model");
        }
        if loaded.geometry().outline_unsupported {
            return refuse("outline settings the host does not model");
        }
        if let Some(what) = host.loaded().sheet_content_outside_model(source) {
            return refuse(what);
        }
    }
    let macros = |n: &calc_doc_model::DefinedName| n.function || n.vb_procedure || n.xlm;
    if defs.names().iter().any(|n| n.scope == NameScope::Sheet(source) && macros(n)) {
        return refuse("sheet-local names of macros");
    }
    Ok(())
}

/// `area` at the same place on `sheet`.
fn on_sheet(area: GridArea, sheet: SheetId) -> GridArea {
    let at = |at: CellKey| CellKey::new(sheet, at.row(), at.column()).expect("a cell of a sheet");
    GridArea::new(at(area.first()), at(area.last())).expect("both corners are on one sheet")
}

/// Plan a copy of `source` before the sheet `before`, or at the end. The sheet is one of the workbook `from`, or of the
/// workbook itself. The worksheets `with` of `from` come at the same time, and `leave` it.
pub(crate) fn prepare(
    session: &crate::HostSession,
    from: Option<&crate::HostSession>,
    source: SheetId,
    before: Option<SheetId>,
    with: &[SheetId],
    leave: bool,
) -> Result<SheetCopy, SheetCopyRefusal> {
    // After a move everything here reads the sheets here, so nothing has to be kept for it.
    let together = if leave { &[] } else { with };
    let own = session.host();
    let host = from.map_or(own, |from| from.host());
    let model = host.model();
    let defs = model.definitions();
    check_copyable(host, source)?;
    let entry = model.sheet_by_id(source).expect("a checked worksheet");
    let hidden = entry.visibility() != SheetVisibility::Visible;
    let name = entry.name().text().to_string_lossy();
    // In another workbook it keeps its name when that is free.
    let taken = |name: &str| own.model().sheets().iter().any(|s| calc_value::workbook_names_equal(&s.name().text().to_string_lossy(), name));
    let name = if from.is_some() && !taken(&name) { name } else { copy_name(own.model(), &name) };
    let chart_sheet = entry.kind() == calc_doc_model::SheetKind::Chart;
    let (added, insert) = if chart_sheet {
        session.prepare_sheet_insert(crate::SheetChange::AddChart { name: name.clone() }, name.clone(), before)
    } else {
        session.prepare_worksheet_insert_at(name.clone(), before)
    }
    .map_err(refused)?;
    let mut edits = vec![insert];
    let moved = |at: CellKey| CellKey::new(added, at.row(), at.column()).expect("a cell of a sheet");

    let source_name = host.full_name();
    let (mut tables, renamed) = tables(host, own, source, added);
    let between = from.map(|_| crate::between_books::Between::new(own, added, model, &source_name, source).tables(&renamed).whole_sheet(&name, together));
    let of_tables = |text: &str| of_copied_tables(text, &renamed);
    let copied = |text: &str| {
        let moved = match &between {
            Some(between) => between.text(text),
            None => calc_engine::copied_sheet_text(model, text, source, &name),
        };
        of_tables(moved.as_deref().unwrap_or(text)).or(moved)
    };
    if hidden {
        edits.push(CellEdit::Sheet(SheetEdit::SetVisibility { sheet: added, visibility: entry.visibility() }));
    }

    let looks = styles(host, own, source, added, &mut edits)?;
    if let Some(looks) = &looks {
        for table in &mut tables {
            let sorted = table.sorted.iter_mut().filter_map(calc_doc_model::SortedKey::format_mut);
            sorted.chain(table.filter.iter_mut().flat_map(|filter| filter.formats_mut())).for_each(|format| looks.renumber(format));
        }
    }

    // Cells: a formula reads the copy where it read the source. A legacy array is entered once, over its area.
    for (at, input) in model.sheet_cells(source).into_iter().flatten() {
        let read = match input {
            CellInput::Formula(formula) => {
                let moved = match &between {
                    Some(between) => Some(between.formula(formula, at)),
                    None => calc_engine::copied_sheet_formula(model, formula, source, &name),
                };
                let now = moved.as_ref().unwrap_or(formula);
                let named = of_tables(&now.text().to_string_lossy())
                    .and_then(|text| now.rewritten(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())).ok());
                named.or(moved).map(CellInput::Formula)
            }
            _ => None,
        };
        let input = read.as_ref().unwrap_or(input);
        let array = defs
            .array_containing(at)
            .filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy);
        edits.push(match (array, input) {
            (Some(array), CellInput::Formula(formula)) if array.anchor() == at => {
                CellEdit::SetArray {
                    array: calc_doc_model::ArrayFormula::new(
                        on_sheet(array.area(), added),
                        array.kind(),
                    ),
                    formula: formula.clone(),
                }
            }
            _ => CellEdit::Set { at: moved(at), input: input.clone() },
        });
    }
    for table in defs.data_tables().iter().filter(|table| table.area().sheet() == source) {
        edits.extend(table.moved(|area| Some(on_sheet(area, added)), |at| Some(moved(at))).map(CellEdit::SetDataTable));
    }
    if !tables.is_empty() {
        let copies = tables.into_iter().map(|mut table| {
            for formula in table.column_formulas.iter_mut().chain(&mut table.totals_formulas).flatten() {
                if let Some(next) = copied(formula) {
                    *formula = next;
                }
            }
            table
        });
        edits.push(CellEdit::Tables(own.model().definitions().tables().iter().cloned().chain(copies).collect()));
    }
    // The original rich and phonetic text of cells, after the cells it belongs to.
    let texts = defs.text_sources();
    if texts.keys().any(|at| at.sheet() == source) {
        let mut next = own.model().definitions().text_sources().clone();
        next.extend(
            texts
                .iter()
                .filter(|(at, _)| at.sheet() == source)
                .filter_map(|(at, _)| Some((moved(*at), crate::rich_text::copied(model, *at, from.is_some())?))),
        );
        edits.push(CellEdit::TextSources(next));
    }
    crate::copy_metadata::copy_sheet_notes(own, host, source, added, &mut edits).map_err(refused)?;

    layout(host, source, added, &mut edits);

    let merges: Vec<GridArea> =
        host.merged_areas(source).into_iter().map(|area| on_sheet(area, added)).collect();
    if !merges.is_empty() {
        edits.push(CellEdit::Merges { sheet: added, areas: merges });
    }
    let stays_behind = |texts: Vec<&String>| from.is_some() && crate::between_books::rule_stays_behind(model, with, texts.into_iter());
    let mut validations = defs.validations(source).to_vec();
    validations.retain(|rule| !stays_behind(rule.formula1.iter().chain(&rule.formula2).collect()));
    if !validations.is_empty() {
        for rule in &mut validations {
            if from.is_some() {
                *rule = calc_doc::copied_validation_source(rule).map_err(|_| refused("A validation rule cannot be copied"))?;
            } else {
                rule.authored_copy = rule.source.is_some();
            }
            for formula in [&mut rule.formula1, &mut rule.formula2].into_iter().flatten() {
                if let Some(next) = copied(formula) {
                    *formula = next;
                }
            }
        }
        edits.push(CellEdit::Validations { sheet: added, rules: validations });
    }
    let mut rules = defs.conditional_rules(source).to_vec();
    rules.retain(|rule| !stays_behind(rule.formulas.iter().chain(&rule.threshold_formulas).collect()));
    if !rules.is_empty() {
        for rule in &mut rules {
            for area in &mut rule.areas {
                *area = on_sheet(*area, added);
            }
            for formula in rule.formulas.iter_mut().chain(&mut rule.threshold_formulas) {
                if let Some(next) = copied(formula) {
                    *formula = next;
                }
            }
            if let Some(looks) = &looks {
                *rule = looks.rule(rule)?;
            }
        }
        edits.push(CellEdit::ConditionalRules { sheet: added, rules });
    }
    if let Some(color) = defs.tab_color(source).cloned() {
        edits.push(CellEdit::TabColor { sheet: added, color: Some(color) });
    }
    let setup = defs.page_setup(source);
    if setup != Default::default() {
        edits.push(CellEdit::PageSetup { sheet: added, setup });
    }
    if let Some(mut filter) = defs.auto_filter(source).cloned() {
        filter.area = on_sheet(filter.area, added);
        if let Some(looks) = &looks {
            filter.formats_mut().for_each(|format| looks.renumber(format));
        }
        edits.push(CellEdit::AutoFilter { sheet: added, filter: Some(filter) });
    }
    if let Some(panes) = defs.frozen_panes(source) {
        edits.push(CellEdit::FrozenPanes { sheet: added, panes: Some(panes) });
    }
    if let Some(layout) = defs.pane_layout(source) {
        edits.push(CellEdit::PaneLayout { sheet: added, layout: Some(layout) });
    }
    let charts = defs.charts(source);
    if !charts.is_empty() {
        // A chart on the sheet reads the copy's cells: series formulas that name the source sheet name the copy.
        let mut parts: Vec<String> = own
            .model()
            .definitions()
            .all_charts()
            .flat_map(|(_, held)| held.iter().map(|chart| chart.part.clone()))
            .collect();
        let charts = charts
            .iter()
            .map(|chart| {
                let mut chart = retarget_chart(crate::chart::own_copy(host, source, chart), &copied);
                if from.is_some() {
                    // The file it is in is not this one: it is written as the chart it is known to be.
                    chart.copy_of = None;
                }
                chart.part = own.loaded().available_part_name("charts/dnaChart", "xml", &parts);
                parts.push(chart.part.clone());
                chart
            })
            .collect::<Vec<_>>();
        if own.loaded().check_chart_set_on(added, &charts, chart_sheet).is_err() {
            return Err(SheetCopyRefusal::NotModelled { what: "a chart that cannot be copied".into(), owner: OWNER });
        }
        edits.push(CellEdit::Charts { sheet: added, charts });
    }
    let mut shapes = crate::shapes::for_sheet_copy(host, source).map_err(refused)?;
    // The controls of a sheet are numbered in a block that no other sheet has.
    let block = own.next_active_x_id(added) / 1024;
    let first = defs.controls(source).iter().map(|control| control.id).chain(host.active_x_controls(source).iter().map(|control| control.id)).min();
    let numbered = |id: u32| block * 1024 + id - first.map_or(0, |first| first / 1024 * 1024);
    for shape in shapes.iter_mut().filter(|shape| shape.kept.is_some()) {
        // The copy of a control stands where code moved the running control.
        if let Some(anchor) = host.active_x_place(source, shape.id).and_then(|place| place.anchor) {
            shape.anchor = anchor;
        }
        shape.id = numbered(shape.id);
    }
    // A button's macro stays that of the source where this has macros. Else it is looked for in the workbook of the copy.
    if from.is_some() {
        if shapes.iter().any(calc_doc_model::Shape::holds_equation) {
            return Err(SheetCopyRefusal::NotModelled { what: "an equation that goes to another workbook".into(), owner: OWNER });
        }
        let home = host.model().definitions().macro_enabled().then_some(source_name.as_str());
        shapes.iter_mut().for_each(|shape| crate::shapes::without_file(shape, home));
    }
    // A shape with the text of a cell of the sheet shows the copy's cell.
    for text in shapes.iter_mut().flat_map(calc_doc_model::Shape::text_links_mut) {
        if let Some(next) = copied(text) {
            *text = next;
        }
    }
    if !shapes.is_empty() {
        edits.push(CellEdit::Shapes { sheet: added, shapes });
    }
    let mut controls = crate::sparklines::controls_for_sheet_copy(host, source, &name);
    if from.is_some() {
        let home = host.model().definitions().macro_enabled().then_some(source_name.as_str());
        controls.iter_mut().for_each(|control| crate::shapes::macro_of_book(&mut control.macro_name, home));
        // Those of sheets that come along are read there, once all have come.
        if together.len() < 2 {
            crate::sparklines::controls_read_from(host, source, &mut controls, source_name.rsplit(['\\', '/']).next().unwrap_or(&source_name));
        }
    }
    for control in &mut controls {
        control.id = numbered(control.id);
    }
    if !controls.is_empty() {
        edits.push(CellEdit::Controls { sheet: added, controls });
    }
    // The order that the file or a session gave the objects goes along.
    if !defs.stacking(source).is_empty() || host.loaded().sheet(source).is_some_and(|sheet| sheet.shapes().layers.len() > 1) {
        use calc_doc_model::DrawnObject;
        let parts: Vec<String> = edits.iter().filter_map(|edit| if let CellEdit::Charts { charts, .. } = edit { Some(charts) } else { None })
            .flatten().map(|chart| chart.part.clone()).collect();
        let order = host.drawing_order(source).into_iter().map(|item| match item {
            crate::DrawingItem::Chart(at) => DrawnObject::Chart(parts[at].clone()),
            crate::DrawingItem::Shape(id) if host.shapes(source).iter().any(|shape| shape.id == id && shape.kept.is_some()) => DrawnObject::Shape(numbered(id)),
            crate::DrawingItem::Shape(id) => DrawnObject::Shape(id),
            crate::DrawingItem::Control(id) => DrawnObject::Control(numbered(id)),
        }).collect();
        edits.push(CellEdit::Stacking { sheet: added, order });
    }
    let groups = crate::sparklines::for_sheet_copy(host, source, &name);
    if !groups.is_empty() {
        edits.push(CellEdit::Sparklines { sheet: added, groups });
    }
    let mut links = defs.review_links(source).to_vec();
    if !links.is_empty() {
        for link in &mut links {
            link.area = on_sheet(link.area, added);
            // The new worksheet needs its own hyperlink element and relationship.
            link.source = None;
        }
        edits.push(CellEdit::ReviewLinks { sheet: added, links });
    }
    // The sheet's own names, then a twin of each workbook name that refers to the sheet: the copy's formulas
    // keep such a name and read the twin.
    let local = |name: &calc_doc_model::DefinedName| name.scope == NameScope::Sheet(source);
    let names = defs.names();
    for own in names.iter().filter(|name| local(name)) {
        let formula = copied(&own.formula).unwrap_or_else(|| own.formula.clone());
        edits.push(name_edit(own, formula, added));
    }
    for shared in names.iter().filter(|name| name.scope == NameScope::Workbook) {
        if from.is_some() || shared.function || shared.vb_procedure || shared.xlm {
            continue;
        }
        let shadowed = |own: &calc_doc_model::DefinedName| {
            local(own) && calc_value::workbook_names_equal(&own.name, &shared.name)
        };
        if let Some(formula) = copied(&shared.formula)
            && !names.iter().any(shadowed)
        {
            edits.push(name_edit(shared, formula, added));
        }
    }
    let active_x = host
        .active_x_controls(source)
        .into_iter()
        .map(|mut control| {
            [control.linked_cell, control.list_fill_range] = host
                .active_x_cells(source, &control)
                .map(|cells| copied(&cells).unwrap_or(cells));
            if let Some(state) = control.data_part.as_deref().and_then(|part| host.active_x_state(part)) {
                control.data = Some(state.to_vec());
            }
            if let Some(place) = host.active_x_place(source, control.id) {
                control.prints = place.prints.unwrap_or(control.prints);
                control.auto_load = place.auto_load.unwrap_or(control.auto_load);
                control.hidden = place.hidden.unwrap_or(control.hidden);
            }
            control.id = numbered(control.id);
            control.data_part = Some(crate::state::new_active_x_part(added, control.id));
            control
        })
        .collect();
    if let Some(between) = between {
        // The names stand before the formulas that use them.
        edits.splice(1..1, between.names());
    }
    let selection = selection_on_copy(from.unwrap_or(session), source, added);
    Ok(SheetCopy { source, sheet: added, name, edits, selection, hidden, active_x })
}

/// The tables of `source` on its copy `added`, and the names that formulas know the old and the new ones by. A copy is
/// called after its table with a number: `Table1` gives `Table13` and then `Table14` (Excel 16.0.20729).
fn tables(host: &HostState, own: &HostState, source: SheetId, added: SheetId) -> (Vec<calc_doc_model::Table>, Vec<(String, String)>) {
    let foreign = !std::ptr::eq(host, own);
    let mut all = own.model().definitions().tables().to_vec();
    let (mut copies, mut renamed) = (Vec::new(), Vec::new());
    for held in host.model().definitions().tables().iter().filter(|table| table.sheet == source) {
        let id = own.next_table_id(&all);
        let free = |name: &str| foreign && !all.iter().any(|table| crate::tables::table_has_name(table, name)) && !names_hold(own, name);
        let named = |name: &str| if free(name) { name.to_owned() } else { crate::tables::name_of_copy(own, &all, id, name) };
        let mut table = held.clone();
        (table.id, table.sheet, table.area) = (id, added, on_sheet(held.area, added));
        (table.name, table.display_name) = (named(&held.name), named(&held.display_name));
        if let Some(filter) = &mut table.filter {
            filter.area = on_sheet(filter.area, added);
        }
        let reserved: Vec<_> = all.iter().map(|table| table.part.clone()).collect();
        if foreign {
            table.column_formats = vec![None; table.columns.len()];
        }
        table.part = own.loaded().available_part_name("tables/dnaTable", "xml", &reserved);
        renamed.push((held.display_name.clone(), table.display_name.clone()));
        all.push(table.clone());
        copies.push(table);
    }
    (copies, renamed)
}

/// A formula with the copy's tables where it named the sheet's own.
pub(crate) fn of_copied_tables(text: &str, renamed: &[(String, String)]) -> Option<String> {
    // The last table first: a copy can get the name that a later table of the sheet had, never that of an earlier one.
    renamed.iter().rev().fold(None, |now: Option<String>, (old, new)| {
        calc_fml::reference::rename_table(now.as_deref().unwrap_or(text), old, new).ok().flatten().or(now)
    })
}

pub(crate) fn names_hold(host: &HostState, name: &str) -> bool {
    host.model().definitions().names().iter().any(|own| calc_value::workbook_names_equal(&own.name, name))
}

/// What the formats of another workbook are here: this workbook's style table with them added.
struct Looks {
    table: calc_doc_model::StyleTable,
    /// Where each cell format went.
    cells: Vec<u32>,
    /// Where the formats of the conditional rules went, and those of the colors that filters and sorts go by.
    rules: std::collections::BTreeMap<u32, u32>,
}

impl Looks {
    fn new(
        before: &calc_doc_model::StyleTable, after: &calc_doc_model::StyleTable, used: &std::collections::BTreeSet<u32>,
        conditions: &[calc_doc_model::ConditionalRuleSource], colors: &[u32],
    ) -> Result<Self, SheetCopyRefusal> {
        let (mut table, cells) = crate::copy::styles_of_another_book(before, after, &|format| used.contains(&format)).map_err(refused)?;
        let mut rules = std::collections::BTreeMap::new();
        for rule in conditions {
            let Some(id) = calc_doc::conditional_rule(rule).map_err(refused)?.dxf else { continue };
            let value = before.differential_formats.get(id as usize).ok_or_else(|| refused("A conditional rule has no format"))?;
            rules.entry(id).or_insert_with(|| {
                table.differential_formats.push(value.clone());
                table.differential_formats.len() as u32 - 1
            });
        }
        for &id in colors {
            let Some(value) = before.differential_formats.get(id as usize) else { continue };
            rules.entry(id).or_insert_with(|| {
                table.differential_formats.push(value.clone());
                table.differential_formats.len() as u32 - 1
            });
        }
        Ok(Self { table, cells, rules })
    }

    /// The differential format of the other workbook as it is numbered here.
    fn renumber(&self, format: &mut u32) {
        *format = self.rules.get(format).copied().unwrap_or(*format);
    }

    /// The conditional rule as a new one of this workbook.
    fn rule(&self, rule: &calc_doc_model::ConditionalRuleSource) -> Result<calc_doc_model::ConditionalRuleSource, SheetCopyRefusal> {
        let format = calc_doc::conditional_rule(rule).map_err(refused)?.dxf;
        let mut own = calc_doc::copied_conditional_source(rule).map_err(refused)?;
        own.authored = true;
        match format.and_then(|id| self.rules.get(&id)) {
            Some(id) => calc_doc::conditional_with_dxf(&own, *id).map_err(refused),
            None => Ok(own),
        }
    }
}

/// The differential formats with the colors that the filters and the remembered sorts of `source` go by.
fn colors(host: &HostState, source: SheetId) -> Vec<u32> {
    let definitions = host.model().definitions();
    let mut found = Vec::new();
    for table in definitions.tables().iter().filter(|table| table.sheet == source) {
        found.extend(table.sorted.iter().filter_map(calc_doc_model::SortedKey::format));
        found.extend(table.filter.clone().iter_mut().flat_map(|filter| filter.formats_mut()).map(|format| *format));
    }
    found.extend(definitions.auto_filter(source).cloned().iter_mut().flat_map(|filter| filter.formats_mut()).map(|format| *format));
    found
}

/// Row and column formats become style runs; a cell with a format record keeps one of its own.
fn styles(host: &HostState, own: &HostState, source: SheetId, added: SheetId, edits: &mut Vec<CellEdit>) -> Result<Option<Looks>, SheetCopyRefusal> {
    let (defaults, cells) = crate::format::sheet_format_records(host, source);
    let mut runs = defaults;
    runs.extend(host.styles().runs.iter().filter(|run| run.area.sheet() == source));
    let looks = if std::ptr::eq(host, own) {
        None
    } else {
        let used: std::collections::BTreeSet<u32> = runs.iter().map(|run| run.format).chain(cells.iter().map(|&at| host.cell_style(at))).collect();
        Some(Looks::new(host.model().definitions().styles(), own.styles(), &used, host.model().definitions().conditional_rules(source), &colors(host, source))?)
    };
    let format = |format: u32| looks.as_ref().and_then(|looks| looks.cells.get(format as usize).copied()).unwrap_or(format);
    if !runs.is_empty() || looks.is_some() {
        let mut table = looks.as_ref().map_or_else(|| (**own.styles()).clone(), |looks| looks.table.clone());
        table.runs = calc_doc_model::StyleRuns::from_layers(table.runs.iter().chain(
            runs.into_iter().map(|run| calc_doc_model::StyleRun {
                area: on_sheet(run.area, added),
                format: format(run.format),
            }),
        )).into();
        edits.push(CellEdit::Styles(Arc::new(table)));
    }
    edits.extend(cells.into_iter().map(|at| CellEdit::SetFormat {
        at: CellKey::new(added, at.row(), at.column()).expect("a cell of a sheet"),
        format: Some(format(host.cell_style(at))),
    }));
    Ok(looks)
}

/// Row heights, column widths, hidden bands and outlines.
fn layout(host: &HostState, source: SheetId, added: SheetId, edits: &mut Vec<CellEdit>) {
    let layouts = host.model().definitions().axis_layouts();
    // A new sheet has the workbook's ordinary column width. A width the source gives all its columns goes on
    // each column that states none.
    let width = host.default_column_width(source).or_else(|| {
        let geometry = host.loaded().sheet(source)?.geometry();
        {
            geometry
                .base_column_width
                .filter(|base| *base != 8.0)
                .map(|base| {
                    let digit = host.default_digit_px();
                    crate::facts::default_column_pixels(base, digit) / digit
                })
        }
    });
    if let Some(width) = width {
        for column in 1..=Axis::Columns.size() {
            let held = layouts.get(source, Axis::Columns, column);
            if held.size().is_none()
                && let Some(format) = held.with_size(Some(width), true)
                && let Some(edit) = AxisFormatEdit::new(added, Axis::Columns, column, format)
            {
                edits.push(CellEdit::AxisFormat(edit));
            }
        }
    }
    if layouts.rows_hidden_by_default(source) {
        edits.push(CellEdit::RowsHiddenByDefault { sheet: added, hidden: true });
    }
    for axis in [Axis::Rows, Axis::Columns] {
        for (index, format) in layouts.bands(source, axis) {
            if width.is_some() && axis == Axis::Columns && format.size().is_none() {
                continue;
            }
            if let Some(edit) = AxisFormatEdit::new(added, axis, index, format) {
                edits.push(CellEdit::AxisFormat(edit));
            }
        }
        if !layouts.summary_after(source, axis)
            && let Some(edit) = AxisFormatEdit::new(added, axis, 1, layouts.get(source, axis, 1))
        {
            edits.push(CellEdit::AxisFormat(edit.with_summary_after(false)));
        }
    }
    let height = layouts.default_row_height(source).or_else(|| {
        let height = host.loaded().sheet(source)?.geometry().default_row_height?;
        calc_doc_model::FiniteNumber::new(height)
            .filter(|_| height != host.default_font_row_points())
    });
    if let Some(height) = height {
        edits.push(CellEdit::DefaultRowHeight { sheet: added, height: Some(height) });
    }
}

/// Give the copy its ActiveX controls. Their cells are those of now: only the rows and columns that go in or out from now
/// on move them.
fn add_active_x(session: &mut crate::HostSession, copy: &SheetCopy) {
    for control in &copy.active_x {
        let mut control = control.clone();
        let [linked_cell, list_fill_range] = [&mut control.linked_cell, &mut control.list_fill_range]
            .map(|cells| Some(std::mem::take(cells)).filter(|cells| !cells.is_empty()).map(|cells| session.host().control_cells(copy.sheet, cells)));
        if linked_cell.is_some() || list_fill_range.is_some() {
            session.set_active_x_place(copy.sheet, control.id, calc_doc::ActiveXPlace { linked_cell, list_fill_range, ..Default::default() });
        }
        session.add_active_x(copy.sheet, control);
    }
}

/// [`finish`] for a sheet of the workbook `from`.
pub(crate) fn finish_from(session: &mut crate::HostSession, from: &HostState, copy: &SheetCopy) {
    let host = &mut session.host;
    if host.model().sheet_by_id(copy.sheet).is_none() {
        return;
    }
    host.take_sheet_view(from, copy.source, copy.sheet);
    if let Some(protection) = from.held_protection(copy.source) {
        host.sheet_protection_saves.insert(copy.sheet, Some(protection.of_copy()));
    }
    host.take_edit_ranges(from, copy.source, copy.sheet);
    add_active_x(session, copy);
    session.remember_selection(copy.sheet, copy.selection.clone());
}

/// Give the committed copy what its source holds beside the document: the window's display settings, its
/// selection when the window does not show the copy, and the sheet's protection.
pub(crate) fn finish(session: &mut crate::HostSession, copy: &SheetCopy) {
    let host = &mut session.host;
    if host.model().sheet_by_id(copy.sheet).is_none() {
        return;
    }
    host.copy_sheet_view(copy.source, copy.sheet);
    if let Some(protection) = host.held_protection(copy.source) {
        host.sheet_protection_saves.insert(copy.sheet, Some(protection.of_copy()));
    }
    host.copy_edit_ranges(copy.source, copy.sheet);
    add_active_x(session, copy);
    // Excel leaves the sheet's custom properties behind.
    session.remember_selection(copy.sheet, copy.selection.clone());
}

/// A name of the copy: one of the source sheet's own, or one of the workbook's that refers to the source.
fn name_edit(name: &calc_doc_model::DefinedName, formula: String, added: SheetId) -> CellEdit {
    let scope = NameScope::Sheet(added);
    if !name.hidden && name.comment.is_none() {
        return CellEdit::SetName { name: name.name.clone(), scope, formula: Some(formula) };
    }
    kept_name(name, formula, scope)
}

/// The edit that defines `name` with its comment and whether people see it.
pub(crate) fn kept_name(name: &calc_doc_model::DefinedName, formula: String, scope: NameScope) -> CellEdit {
    let mut table = calc_doc_model::NameTable::default();
    table.set_formula(scope, &name.name, Some(&formula));
    let key = calc_value::NameKey::new(scope, &name.name);
    let mut records = table.snapshot_keys(&[key], false);
    let definition = &mut records[0].records[0].definition;
    definition.hidden = name.hidden;
    definition.comment = name.comment.clone();
    CellEdit::RestoreNames(records)
}

/// What the window has selected on `source`, on the same cells of `added`: the live selection, else the one the
/// sheet held when it was left, else the one its file saved.
fn selection_on_copy(session: &crate::HostSession, source: SheetId, added: SheetId) -> Selection {
    let on_source = |selection: &Selection| {
        selection.active.is_some_and(|at| at.sheet() == source)
            && selection.areas.iter().all(|area| area.sheet() == source)
    };
    let mut selection = Some(session.selection())
        .filter(on_source)
        .unwrap_or_else(|| session.selection_on(source));
    selection.active = selection.active.map(|at| on_sheet(GridArea::cell(at), added).first());
    for area in &mut selection.areas {
        *area = on_sheet(*area, added);
    }
    selection
}

/// The chart with each of its formulas as `copied` reads it.
fn retarget_chart(
    mut chart: calc_doc_model::Chart,
    copied: &impl Fn(&str) -> Option<String>,
) -> calc_doc_model::Chart {
    for formula in chart.formulas_mut() {
        if let Some(next) = copied(formula) {
            *formula = next;
        }
    }
    chart
}
