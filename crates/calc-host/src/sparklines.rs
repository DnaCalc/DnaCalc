//! A sheet's sparklines with their values now (dc-zjsg.7): each group as the file states it, and each sparkline's
//! cell and the numbers of its data range, read as a chart series reads its data (the reference rewritten through
//! the session's row and column inserts and deletes, then evaluated). A value that is not a number (text, an
//! error, a blank cell) is an empty point. A value in a hidden row or column (by hand, by a filter or in a collapsed
//! group) is left out unless the group shows hidden cells (`displayHidden`), as Excel leaves out a chart's hidden points; on a date axis each point stands at
//! its date (the group's own date range, read the same way), a point without a date left out.

use crate::state::HostState;
use calc_doc_model::value::{CalcValue, CellKey, CoreRef, GridArea, SheetId};
use calc_doc_model::{Axis, AxisChange, ChartData, FormControl, Sparkline, SparklineGroup};

fn sheet_of(area: calc_doc_model::value::GridArea) -> SheetId {
    area.first().sheet()
}

/// One sparkline: the cell it is drawn in and its values in order.
#[derive(Clone, Debug, PartialEq)]
pub struct SparklineView {
    /// Worksheet cell where the sparkline is drawn.
    pub cell: CellKey,
    /// Numeric data points in reading order. A missing value denotes an empty point.
    pub values: Vec<Option<f64>>,
    /// On a date axis, the date each value stands at (the same length as `values`); empty otherwise.
    pub dates: Vec<Option<f64>>,
}

/// Whether `cells`, without a sheet, are written as cells (`C5`, `$C$5:$D$6`), rows (`5:6`) or columns (`C:D`). The name
/// `Choice2` is not.
fn is_address(cells: &str) -> bool {
    cells.split(':').all(|corner| {
        let plain = corner.trim_start_matches('$');
        if cells.contains(':') && (1..=3).contains(&plain.len()) && plain.bytes().all(|b| b.is_ascii_alphabetic()) {
            return true;
        }
        // With a `$` in front `LOG10` is the cell and not the function.
        !plain.is_empty() && plain.bytes().all(|b| b.is_ascii_digit())
            || calc_fml::reference::is_cell_callee(&format!("${plain}"), calc_fml::reference::ReferenceNotation::A1)
    })
}

/// A reference to another workbook with quotes around the workbook and sheet.
pub(crate) fn quoted_book(text: &str) -> String {
    match text.rsplit_once('!') {
        Some((book, cells)) if !book.starts_with('\'') => format!("'{book}'!{cells}"),
        _ => text.to_owned(),
    }
}

impl HostState {
    fn form_control_link_area(&self, sheet: SheetId, control: &FormControl) -> Option<GridArea> {
        self.control_area(control.link.as_deref()?, sheet)
    }

    /// The cells that a list of whole columns shows: those down to the last one that its sheet uses.
    fn listed(&self, area: GridArea) -> GridArea {
        if (area.first().row(), area.last().row()) != (1, Axis::Rows.size()) {
            return area;
        }
        let last = self.used_area(area.sheet()).map_or(1, |used| used.last().row());
        CellKey::new(area.sheet(), last, area.last().column()).ok().and_then(|last| GridArea::new(area.first(), last).ok()).unwrap_or(area)
    }

    /// The cells that a form control on `sheet` names with `text`. Those of another workbook are on the sheet of the link.
    fn control_area(&self, text: &str, sheet: SheetId) -> Option<GridArea> {
        let area = |sheet, text: &str| match self.resolve_reference_text(CellKey::new(sheet, 1, 1).ok()?, text) {
            crate::ReferenceTarget::Area(area) => Some(area),
            _ => None,
        };
        if let Some((number, name)) = calc_fml::array_form::numbered_books(&format!("={text}")).first() {
            let book = self.model().definitions().external_book(*number)?;
            let there = book.sheets.iter().find(|own| calc_value::workbook_names_equal(&own.name, name))?.id?;
            let on = |at: CellKey| CellKey::new(there, at.row(), at.column()).ok();
            let cells = area(sheet, text.rsplit_once('!').map(|(_, cells)| cells).filter(|cells| is_address(cells))?)?;
            return GridArea::new(on(cells.first())?, on(cells.last())?).ok();
        }
        area(sheet, &self.current_reference(text, sheet))
    }

    /// The cells of other workbooks that the form controls read.
    pub(crate) fn linked_control_areas(&self) -> Vec<GridArea> {
        let linked = |text: &&String| text.contains('[');
        self.model().sheets().iter().flat_map(|own| {
            let texts = self.model().definitions().controls(own.id()).iter().flat_map(|control| [&control.link, &control.range]);
            texts.flatten().filter(linked).filter_map(|text| self.control_area(text, own.id())).collect::<Vec<_>>()
        }).collect()
    }

    /// What a form control on `sheet` names, as Excel shows it: `Results!$C$5`, and `'[Book.xlsx]Results'!$C$5` in another
    /// workbook (Excel 16.0.20729, 1 January 2027).
    pub(crate) fn shown_control_reference(&self, text: &str, sheet: SheetId) -> String {
        let shown = self.current_reference(text, sheet);
        if !shown.contains('[') {
            return shown;
        }
        let named = calc_engine::shown_books(self.model(), format!("={shown}"), true);
        quoted_book(named.trim_start_matches('='))
    }

    /// What a form control on `sheet` keeps for the cells `formula` names now: the text that this session's inserted and
    /// deleted rows and columns lead to them. `None` where a corner lies in inserted cells. A name stays as it is.
    pub(crate) fn stored_reference(&self, formula: &str, sheet: SheetId) -> Option<String> {
        let area = match self.resolve_reference_text(CellKey::new(sheet, 1, 1).ok()?, formula) {
            crate::ReferenceTarget::Area(area) if self.axis_edits.iter().any(|edit| edit.sheet() == area.sheet()) => area,
            _ => return Some(formula.to_owned()),
        };
        // Whole columns stay whole when rows go in or out, and whole rows when columns do.
        let whole = |axis: Axis| match axis {
            Axis::Rows => area.row_count() == calc_value::MAX_ROWS,
            Axis::Columns => area.column_count() == calc_value::MAX_COLUMNS,
        };
        let back = |at: CellKey| {
            self.axis_edits.iter().rev().filter(|edit| edit.sheet() == area.sheet() && !whole(edit.axis())).try_fold((at.row(), at.column()), |(row, column), edit| {
                let from = |index: u32| match edit.change() {
                    AxisChange::Insert if (edit.first()..=edit.last()).contains(&index) => None,
                    AxisChange::Insert if index > edit.last() => Some(index - edit.count()),
                    AxisChange::Delete if index >= edit.first() => index.checked_add(edit.count()),
                    _ => Some(index),
                };
                Some(if edit.axis() == Axis::Rows { (from(row)?, column) } else { (row, from(column)?) })
            })
        };
        let stored = area_text(back(area.first())?, back(area.last())?);
        // A name is not one reference: it follows its cells itself.
        let (qualifier, cells) = formula.rsplit_once('!').map_or((None, formula), |(sheet, cells)| (Some(sheet), cells));
        if !is_address(cells) || self.current_reference(&stored, area.sheet()) != area_text(
            (area.first().row(), area.first().column()), (area.last().row(), area.last().column()),
        ) {
            return Some(formula.to_owned());
        }
        Some(qualifier.map_or_else(|| stored.clone(), |qualifier| format!("{qualifier}!{stored}")))
    }

    /// The statically linked single cells of this sheet's Form Controls.
    pub fn form_control_links(
        &self,
        sheet: SheetId,
    ) -> impl Iterator<Item = (&FormControl, CellKey)> {
        self.loaded
            .sheet(sheet)
            .into_iter()
            .flat_map(move |loaded| {
                loaded.shapes().controls.iter().filter_map(move |control| {
                    let area = self.form_control_link_area(sheet, control)?;
                    (area.cell_count() == 1 && self.model().sheet_by_id(area.sheet()).is_some()).then(|| (control, area.first()))
                })
            })
    }

    /// A sparkline group's colour against the workbook's theme (a theme colour with its tint as cells take it).
    pub fn sparkline_colour(&self, color: &calc_doc_model::StyleColor) -> Option<crate::LookColor> {
        crate::conditional::resolve(self, color)
    }

    /// The sparkline groups of `sheet` with their sparklines' cells and values; a sparkline whose cell does not
    /// resolve is left out.
    pub fn sparklines(&self, sheet: SheetId) -> Vec<(SparklineGroup, Vec<SparklineView>)> {
        self.model
            .definitions()
            .sparklines(sheet)
            .iter()
            .map(|group| {
                let views = group
                    .sparklines
                    .iter()
                    .filter_map(|line| self.sparkline_view(sheet, group, line))
                    .collect();
                (group.clone(), views)
            })
            .collect()
    }

    /// The groups of `sheet` with a sparkline in `areas`. A group whose sparklines share an end of their axis comes
    /// whole, for the others only the sparklines in `areas` are read.
    pub fn sparklines_in(
        &self,
        sheet: SheetId,
        areas: &[GridArea],
    ) -> Vec<(&SparklineGroup, Vec<SparklineView>)> {
        let inside = |line: &Sparkline| {
            self.sparkline_cell(sheet, &line.cell)
                .is_some_and(|cell| areas.iter().any(|area| area.contains(cell)))
        };
        self.model
            .definitions()
            .sparklines(sheet)
            .iter()
            .filter_map(|group| {
                let shared = [&group.min_axis, &group.max_axis]
                    .into_iter()
                    .any(|axis| axis.as_deref() == Some("group"));
                let mut wanted: Vec<_> = group.sparklines.iter().filter(|line| inside(line)).collect();
                if wanted.is_empty() {
                    return None;
                }
                if shared {
                    wanted = group.sparklines.iter().collect();
                }
                let views = wanted
                    .into_iter()
                    .filter_map(|line| self.sparkline_view(sheet, group, line))
                    .collect();
                Some((group, views))
            })
            .collect()
    }

    fn sparkline_view(
        &self,
        sheet: SheetId,
        group: &SparklineGroup,
        line: &Sparkline,
    ) -> Option<SparklineView> {
        let cell = self.sparkline_cell(sheet, &line.cell)?;
        // A data area is read cell by cell, so a blank cell is an empty point (a reference's
        // evaluation gives it as 0); anything else is evaluated as a chart series is.
        let data_text = self.sparkline_formula(sheet, &line.cell, &line.data);
        if let crate::ReferenceTarget::Area(data) =
            self.resolve_reference_text(cell, &data_text)
            && data.cell_count() <= 10_000
        {
            let points = self.sparkline_numbers(data, group.hidden);
            let mut dates = Vec::new();
            if group.date_axis
                && let Some(text) = group.dates.as_deref()
                && let crate::ReferenceTarget::Area(range) = self
                    .resolve_reference_text(
                        cell,
                        // The group's own formula, as the save moves it: at the sheet's A1.
                        &self.sparkline_formula(sheet, "A1", text),
                    )
                && range.cell_count() <= 10_000
            {
                // Each point has the date at its own place in the range, whichever other points are hidden.
                let mut every = self.sparkline_numbers(range, group.hidden).into_iter().map(Option::flatten);
                dates = points.iter().map(|point| (point, every.next().flatten())).filter(|(point, _)| point.is_some()).map(|(_, date)| date).collect();
            }
            let values = points.into_iter().flatten().collect();
            return Some(SparklineView {
                cell,
                values,
                dates,
            });
        }
        let data = ChartData {
            formula: Some(data_text),
            cache: Vec::new(),
            numeric: true,
        };
        let (values, cached) = self.data_values(&data, cell);
        let values = if cached {
            Vec::new()
        } else {
            values
                .iter()
                .map(|v| match v.as_ref().map(|v| v.core_ref()) {
                    Some(CoreRef::Number(n)) => Some(n),
                    _ => None,
                })
                .collect()
        };
        Some(SparklineView {
            cell,
            values,
            dates: Vec::new(),
        })
    }
}

impl HostState {
    /// Where the sparkline whose cell the file writes as `cell` (its `xm:sqref`, a cell of `sheet` with no sheet
    /// name) is now: moved through the session's row and column inserts and deletes on `sheet`, in order; `None`
    /// when an edit deleted it.
    pub fn sparkline_cell(&self, sheet: SheetId, cell: &str) -> Option<CellKey> {
        let origin = CellKey::new(sheet, 1, 1).ok()?;
        let crate::ReferenceTarget::Area(area) = self.resolve_reference_text(origin, cell) else {
            return None;
        };
        let (mut row, mut column) = (area.first().row(), area.first().column());
        for edit in self.axis_edits.iter().filter(|e| e.sheet() == sheet) {
            match edit.axis() {
                calc_doc_model::Axis::Rows => row = calc_doc_model::moved_position(*edit, row)?,
                calc_doc_model::Axis::Columns => {
                    column = calc_doc_model::moved_position(*edit, column)?
                }
            }
        }
        CellKey::new(sheet, row, column).ok()
    }

    /// A formula of the sparkline whose cell the file writes as `cell` (its data, or its group's dates) as it reads now:
    /// rewritten through each of the session's row and column inserts and deletes in order as a formula in the
    /// sparkline's cell (where it was at that edit), as the save moves the stored extension. A relative reference
    /// (`Spark!A3:E3`, as Excel writes a sparkline's data) moves with its cells this way, as Excel moves it.
    pub(crate) fn sparkline_formula(&self, sheet: SheetId, cell: &str, formula: &str) -> String {
        use calc_doc_model::{FormulaRewriter, FormulaText, StructuralChange, value::ExcelText};
        let origin = CellKey::new(sheet, 1, 1).ok();
        let Some(mut at) =
            origin.and_then(|origin| match self.resolve_reference_text(origin, cell) {
                crate::ReferenceTarget::Area(area) => Some(area.first()),
                _ => None,
            })
        else {
            return formula.to_owned();
        };
        let mut text = formula.to_owned();
        for edit in &self.axis_edits {
            let change = StructuralChange::Axis(*edit);
            if let Ok(current) = FormulaText::new(ExcelText::from_utf16_code_units(
                text.encode_utf16().collect(),
            )) && let Some(next) =
                // The model's text names the sheets as they are called now, with those added since the file was opened.
                calc_engine::ReferenceRewriter.formula(self.model(), &current, at, &change)
            {
                text = next.text().to_string_lossy();
            }
            if edit.sheet() == sheet {
                let moved = match edit.axis() {
                    calc_doc_model::Axis::Rows => calc_doc_model::moved_position(*edit, at.row())
                        .and_then(|row| CellKey::new(sheet, row, at.column()).ok()),
                    calc_doc_model::Axis::Columns => {
                        calc_doc_model::moved_position(*edit, at.column())
                            .and_then(|column| CellKey::new(sheet, at.row(), column).ok())
                    }
                };
                // What stands at A1 for its sheet (a control's link, a group's dates) goes on when that cell is deleted.
                at = moved.unwrap_or(at);
            }
        }
        text
    }

    /// The numbers of `area` cell by cell in reading order (anything else an empty point); `None` for a cell in a hidden
    /// row or column unless `hidden` (the group's `displayHidden`).
    fn sparkline_numbers(
        &self,
        area: calc_doc_model::value::GridArea,
        hidden: bool,
    ) -> Vec<Option<Option<f64>>> {
        let sheet = sheet_of(area);
        let definitions = self.model.definitions();
        let (first, last) = (area.first(), area.last());
        let rows = definitions.bands_hidden(sheet, calc_doc_model::Axis::Rows, first.row(), last.row());
        let columns = definitions.bands_hidden(sheet, calc_doc_model::Axis::Columns, first.column(), last.column());
        (first.row()..=last.row())
            .flat_map(|row| (first.column()..=last.column()).map(move |column| (row, column)))
            .filter_map(|(row, column)| CellKey::new(sheet, row, column).ok())
            .map(|at| {
                if !hidden && (rows[(at.row() - first.row()) as usize] || columns[(at.column() - first.column()) as usize]) {
                    return None;
                }
                Some(crate::conditional::cell_value(self, at).as_ref().and_then(|v| match v.core_ref() {
                    CoreRef::Number(n) => Some(n),
                    _ => None,
                }))
            })
            .collect()
    }
}

/// A legacy form control with what it shows now (dc-zjsg.8): its linked cell and that cell's value, and the texts of
/// its input range (a list or combo box's items).
#[derive(Clone, Debug, PartialEq)]
pub struct FormControlView {
    /// Imported form control definition.
    pub control: calc_doc_model::FormControl,
    /// First cell of the resolved linked range, when available.
    pub link: Option<CellKey>,
    /// Current value of the linked cell, when available.
    pub linked: Option<calc_doc_model::value::CalcValue>,
    /// Input range values converted to display text in reading order.
    pub items: Vec<String>,
}

/// What a person does with a Forms control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlUse {
    /// A click on a button, a check box or an option button.
    Press,
    /// This item of a list, from 1.
    Choose(u32),
    /// An arrow: up by one step where it is positive, else down.
    Step(i8),
    /// The bar beside a scroll bar's thumb.
    Page(i8),
    /// The thumb, put at this value.
    Value(i64),
}

/// A Forms control with its linked or stored display state resolved.
pub struct DisplayedFormControl {
    /// Original definition and input range.
    pub view: FormControlView,
    /// The effective link, shared by option buttons in a group.
    pub link: Option<CellKey>,
    /// One-based option button position, zero for other controls.
    pub position: usize,
    /// The group box that an option button stands in.
    pub group: Option<u32>,
    /// Checked, Unchecked or Mixed.
    pub checked: String,
    /// Zero-based selection for a list or combo box.
    pub selected: Option<usize>,
    /// Current spinner or scroll bar value.
    pub value: i64,
}

impl FormControlView {
    /// State of a Forms checkbox after applying its linked cell, if any.
    pub fn checkbox_state(&self) -> &str {
        checkbox_state(&self.control, self.linked.as_ref())
    }
}

fn checkbox_state<'a>(control: &'a FormControl, linked: Option<&CalcValue>) -> &'a str {
    match linked.map(CalcValue::core_ref) {
        Some(CoreRef::Logical(true)) => "Checked",
        Some(CoreRef::Logical(false)) => "Unchecked",
        Some(CoreRef::Error(_)) => "Mixed",
        Some(CoreRef::Number(n)) if n != 0.0 => "Checked",
        Some(CoreRef::Number(_)) => "Unchecked",
        _ => control.checked.as_deref().unwrap_or("Unchecked"),
    }
}

impl HostState {
    /// What a person's `used` of the Forms control `id` changes: its linked cell, or its own state where it has none.
    /// `None` for a control that is not there, nothing for one without a value.
    pub fn use_form_control(&self, sheet: SheetId, id: u32, used: ControlUse) -> Option<Vec<crate::CellEdit>> {
        let own = self.model().definitions().controls(sheet).iter().find(|control| control.id == id && !control.hidden)?;
        if own.disabled { Some(Vec::new()) } else { self.set_form_control(sheet, id, used) }
    }

    /// [`Self::use_form_control`] for a macro, which also sets a hidden control and one that is off for a person.
    pub(crate) fn set_form_control(&self, sheet: SheetId, id: u32, used: ControlUse) -> Option<Vec<crate::CellEdit>> {
        let shown = self.displayed_controls_of(sheet, |_| true);
        let control = shown.iter().find(|shown| shown.view.control.id == id)?;
        let own = &control.view.control;
        // MS-XLSX 2.6.65 gives the defaults.
        let (min, max) = (own.min.unwrap_or(0), own.max.unwrap_or(100));
        let moved = |by: i64, step: i64| control.value.saturating_add(by.signum() * step).clamp(min, max.max(min));
        enum State {
            Checked(bool),
            Number(i64),
        }
        let state = match (own.kind.as_str(), used) {
            ("CheckBox", ControlUse::Press) => State::Checked(control.checked != "Checked"),
            ("Radio", ControlUse::Press) => State::Number(control.position as i64),
            // Several may be chosen: the item is added to them or taken from them, and the linked cell stays as it is.
            ("List", ControlUse::Choose(item)) if own.list.choice.is_some() && (1..=control.view.items.len()).contains(&(item as usize)) => {
                let mut controls = self.model().definitions().controls(sheet).to_vec();
                let own = controls.iter_mut().find(|other| other.id == id)?;
                if own.list.chosen.contains(&item) {
                    own.list.chosen.retain(|chosen| *chosen != item);
                } else {
                    own.list.chosen.push(item);
                    own.list.chosen.sort_unstable();
                }
                return Some(vec![crate::CellEdit::Controls { sheet, controls }]);
            }
            ("List" | "Drop", ControlUse::Choose(item)) if item as usize <= control.view.items.len() => {
                State::Number(i64::from(item))
            }
            ("Scroll" | "Spin", ControlUse::Step(by)) => State::Number(moved(by.into(), own.increment.unwrap_or(1))),
            ("Scroll", ControlUse::Page(by)) => State::Number(moved(by.into(), own.page.unwrap_or(10))),
            ("Scroll", ControlUse::Value(value)) => State::Number(value.clamp(min, max.max(min))),
            _ => return Some(Vec::new()),
        };
        if let Some(at) = control.link {
            let input = match state {
                State::Checked(on) => calc_doc_model::CellInput::Logical(on),
                State::Number(number) => {
                    calc_doc_model::CellInput::Number(crate::FiniteNumber::new(number as f64).expect("a control's number is finite"))
                }
            };
            return Some(vec![crate::CellEdit::Set { at, input }]);
        }
        let mut controls = self.model().definitions().controls(sheet).to_vec();
        let group: Vec<u32> = shown.iter()
            .filter(|other| own.kind == "Radio" && other.view.control.kind == "Radio" && other.group == control.group)
            .map(|other| other.view.control.id)
            .collect();
        for other in &mut controls {
            if group.contains(&other.id) {
                other.checked = (other.id == id).then(|| "Checked".into());
            } else if other.id == id {
                match (&state, other.kind.as_str()) {
                    (State::Checked(on), _) => other.checked = on.then(|| "Checked".into()),
                    (State::Number(item), "List" | "Drop") => other.selected = Some(*item),
                    (State::Number(value), _) => other.value = Some(*value),
                }
            }
        }
        Some(vec![crate::CellEdit::Controls { sheet, controls }])
    }

    /// Both worksheet views use the same radio groups and linked-cell precedence.
    pub fn displayed_form_controls(&self, sheet: SheetId) -> Vec<DisplayedFormControl> {
        let mut shown = self.displayed_controls_of(sheet, |_| true);
        shown.retain(|shown| !shown.view.control.hidden);
        shown
    }

    /// One of the sheet's controls, a hidden one too, without the cells of the others: only option buttons share a state.
    pub fn displayed_form_control(&self, sheet: SheetId, id: u32) -> Option<DisplayedFormControl> {
        let radio = self.model().definitions().controls(sheet).iter().any(|control| control.id == id && control.kind == "Radio");
        self.displayed_controls_of(sheet, |control| control.id == id || radio && matches!(control.kind.as_str(), "Radio" | "GBox"))
            .into_iter()
            .find(|shown| shown.view.control.id == id)
    }

    fn displayed_controls_of(&self, sheet: SheetId, wanted: impl Fn(&FormControl) -> bool) -> Vec<DisplayedFormControl> {
        use std::collections::BTreeMap;
        let views = self.form_controls_of(sheet, wanted);
        let number = |view: &FormControlView| match view.linked.as_ref().map(CalcValue::core_ref) {
            Some(CoreRef::Number(n)) => Some(n),
            Some(CoreRef::Logical(b)) => Some(if b { 1.0 } else { 0.0 }),
            _ => None,
        };
        // As in the original worker, assume the smallest enclosing group box
        // owns each option button. The rest form one group on the sheet.
        let rect = |v: &FormControlView| self.control_rectangle(sheet, &v.control);
        let boxes: Vec<_> = views.iter().filter(|v| v.control.kind == "GBox")
            .map(|v| (v.control.id, rect(v))).collect();
        let mut groups = BTreeMap::<_, Vec<usize>>::new();
        for (index, view) in views.iter().enumerate().filter(|(_, v)| v.control.kind == "Radio") {
            let (x, y, w, h) = rect(view);
            let owner = boxes.iter()
                .filter(|(_, (l, t, bw, bh))| x >= *l && y >= *t && x + w <= l + bw && y + h <= t + bh)
                .min_by(|a, b| (a.1.2 * a.1.3).total_cmp(&(b.1.2 * b.1.3)))
                .map(|(id, _)| *id);
            groups.entry(owner).or_default().push(index);
        }
        let mut options = vec![None; views.len()];
        for (group, members) in &mut groups {
            members.sort_by_key(|&i| views[i].control.id);
            let linked = members.iter().map(|&i| &views[i]).find(|v| v.link.is_some());
            for (index, &i) in members.iter().enumerate() {
                options[i] = Some((index + 1, linked.and_then(|v| v.link), linked.and_then(number), *group));
            }
        }
        views.into_iter().zip(options).map(|(view, option)| {
            let c = &view.control;
            let (position, link, group_value, group) = option.unwrap_or((0, view.link, None, None));
            let checked = match c.kind.as_str() {
                "CheckBox" => view.checkbox_state(),
                "Radio" => match group_value {
                    Some(n) if n == position as f64 => "Checked",
                    Some(_) => "Unchecked",
                    None => c.checked.as_deref().unwrap_or("Unchecked"),
                },
                _ => "Unchecked",
            }.to_owned();
            let linked = number(&view).map(|n| n as i64);
            let selected = match c.kind.as_str() {
                "List" | "Drop" => linked.or(c.selected).filter(|&n| n >= 1).map(|n| (n - 1) as usize),
                _ => None,
            };
            let value = linked.or(c.value).unwrap_or(0);
            DisplayedFormControl { view, link, position, group, checked, selected, value }
        }).collect()
    }

    /// The sheet's form controls as the file states them, each with its linked cell's current value and its input
    /// range's texts (references rewritten through the session's inserts and deletes).
    pub fn form_controls(&self, sheet: SheetId) -> Vec<FormControlView> {
        self.form_controls_of(sheet, |control| !control.hidden)
    }

    fn form_controls_of(&self, sheet: SheetId, wanted: impl Fn(&FormControl) -> bool) -> Vec<FormControlView> {
        let controls: Vec<_> = self.model().definitions().controls(sheet)
            .iter()
            .filter(|control| wanted(control))
            .map(|control| {
                let link = self.form_control_link_area(sheet, control).map(GridArea::first);
                let list = control.range.as_deref().and_then(|text| self.control_area(text, sheet)).map(|area| self.listed(area)).filter(|area| area.cell_count() <= 10_000);
                (control, link, list)
            })
            .collect();
        // All their cells in one question: each question looks at the state of the whole calculation.
        let cells_of = |area: GridArea| {
            let (first, last) = (area.first(), area.last());
            (first.row()..=last.row())
                .flat_map(move |row| (first.column()..=last.column()).map(move |column| (row, column)))
                .filter_map(move |(row, column)| CellKey::new(area.sheet(), row, column).ok())
        };
        let mut cells: Vec<CellKey> = controls.iter()
            .flat_map(|(_, link, list)| link.iter().copied().chain(list.iter().flat_map(|area| cells_of(*area))))
            .collect();
        cells.sort_unstable();
        cells.dedup();
        let (own, linked): (Vec<_>, Vec<_>) = cells.into_iter().partition(|at| self.model().sheet_by_id(at.sheet()).is_some());
        let mut values = crate::conditional::cell_values(self, own);
        values.extend(linked.into_iter().filter_map(|at| {
            let there = self.model().definitions().external_sheet(at.sheet())?;
            Some((at, there.cells.get(&(at.row(), at.column()))?.to_value()))
        }));
        // A list whose entries stand in a workbook that isn't open is empty and has no choice (Excel 16.0.20729, 1 January 2027).
        let closed = |area: &GridArea| {
            let mut books = self.model().definitions().external_books();
            books.any(|(_, book)| book.folder.is_some() && book.sheets.iter().any(|sheet| sheet.id == Some(area.sheet())))
        };
        controls.into_iter().map(|(control, link, list)| if matches!(control.kind.as_str(), "List" | "Drop") && list.as_ref().is_some_and(closed) {
            FormControlView { control: FormControl { selected: None, ..control.clone() }, link, linked: None, items: Vec::new() }
        } else { FormControlView {
            control: control.clone(),
            link,
            linked: link.and_then(|at| values.get(&at).cloned()),
            items: list.map_or_else(
                || control.list.items.clone(),
                |area| cells_of(area).map(|at| values.get(&at).map(crate::chart::text_of).unwrap_or_default()).collect(),
            ),
        } }).collect()
    }
}

/// One change to a sheet's sparklines (dc-zjsg.7), each one undoable edit. A sparkline is found by its cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SparklineChange {
    /// A new sparkline group of one sparkline in `cell` over `data` (one row or one column), `kind` `line` (the
    /// default), `column` or `stacked` (win/loss), with the look Excel gives a sparkline it inserts.
    Add {
        /// Data range, one row or one column.
        data: calc_doc_model::value::GridArea,
        /// Destination cell for the new sparkline.
        cell: CellKey,
        /// Sparkline kind. Omit it to use a line.
        kind: Option<String>,
    },
    /// Insert > Sparklines: one group with a sparkline in each of `cells` (one row or one column), each over its own
    /// row or column of `data`. A cell that holds a sparkline gets the new one instead.
    AddGroup {
        /// The data of all the sparklines.
        data: calc_doc_model::value::GridArea,
        /// Where they go, on the sheet the command names.
        cells: calc_doc_model::value::GridArea,
        /// Sparkline kind. Omit it to use a line.
        kind: Option<String>,
    },
    /// The type of the group holding the sparkline in `cell` (Excel changes the whole group).
    Kind {
        /// Cell identifying the group to update.
        cell: CellKey,
        /// New sparkline kind. Omit it to use a line.
        kind: Option<String>,
    },
    /// Which points the group holding the sparkline in `cell` shows apart: `markers`, `high`, `low`, `first`,
    /// `last` or `negative`.
    Show {
        /// Cell identifying the group to update.
        cell: CellKey,
        /// Point category whose display changes.
        point: String,
        /// Show the chosen category when true.
        on: bool,
    },
    /// The colour of one part of the group holding the sparkline in `cell` (Excel colours a whole group): `series`,
    /// `negative`, `axis`, `markers`, `first`, `last`, `high` or `low`, given as six hexadecimal digits (`RRGGBB`) and
    /// written as Excel writes a colour chosen by its value (`rgb="FFRRGGBB"`).
    Colour {
        /// Cell whose sparkline group is coloured.
        cell: CellKey,
        /// The part coloured.
        part: String,
        /// The colour, `RRGGBB`.
        rgb: String,
    },
    /// One of the group's options on Excel's Sparkline tab, for the group holding the sparkline in `cell`:
    /// `empty` (`gap`, `zero`, `span`: how empty cells show), `hidden` (`on`/`off`: values in hidden rows and columns
    /// shown), `axis` (`on`/`off`: the horizontal axis shown), `rightToLeft` (`on`/`off`), `weight` (a line weight in
    /// points, 0 to 1584), `min` and `max` (`individual`, `group`, or a number for a custom value), `dates` (a range
    /// of dates the points stand at, Excel's Date Axis Type; empty for an evenly spaced axis).
    Option {
        /// Cell whose sparkline group changes.
        cell: CellKey,
        /// The option.
        name: String,
        /// Its new value.
        value: String,
    },
    /// The data of the sparkline in `cell` alone (Excel's Edit Single Sparkline's Data): one row or one column.
    Data {
        /// Cell whose sparkline takes the data.
        cell: CellKey,
        /// The new data range.
        data: calc_doc_model::value::GridArea,
    },
    /// The group holding the sparkline in `cell` taken apart (Excel's Ungroup): one group per sparkline, in its place,
    /// each with the group's settings.
    Ungroup {
        /// Cell whose sparkline's group is taken apart.
        cell: CellKey,
    },
    /// The sparklines in the selection made one group, with the settings of the group that holds the sparkline
    /// in `cell`, or of the first where it holds none. Only inside [`SparklineChange::Selected`].
    Group {
        /// The active cell.
        cell: CellKey,
    },
    /// The group holding the sparkline in `cell` deleted whole.
    DeleteGroup {
        /// Cell whose sparkline's group is deleted.
        cell: CellKey,
    },
    /// The color of one part of a group, as [`SparklineChange::Colour`] names the parts, also a color of the theme.
    Paint {
        /// Cell whose sparkline group is colored.
        cell: CellKey,
        /// The part colored.
        part: String,
        /// The color.
        color: calc_doc_model::StyleColor,
    },
    /// The colors of a style of the Sparkline Style gallery for the group holding the sparkline in `cell`.
    Style {
        /// Cell whose sparkline group is colored.
        cell: CellKey,
        /// The style's place in [`crate::sparkline_styles`], from 1.
        style: u8,
    },
    /// The group holding the sparkline in `cell` given other data and other cells (Excel's Edit Group Location &
    /// Data), with its settings kept. Sparklines of other groups in those cells go.
    Place {
        /// Cell whose sparkline's group is placed anew.
        cell: CellKey,
        /// The data of the whole group.
        data: calc_doc_model::value::GridArea,
        /// One row or one column of cells.
        cells: calc_doc_model::value::GridArea,
    },
    /// The group holding the sparkline in `cell` shows the columns of its data instead of the rows, or the rows
    /// again: its data has as many rows as columns.
    Switch {
        /// Cell whose sparkline's group changes.
        cell: CellKey,
    },
    /// Some changes as one edit.
    Several(Vec<SparklineChange>),
    /// `change` made to every group with a sparkline in `areas`, as one edit: Excel's Sparkline tab works on them all.
    /// [`SparklineChange::Delete`] takes the selected sparklines alone. The cell inside `change` is the active one.
    Selected {
        /// The selected cells.
        areas: Vec<calc_doc_model::value::GridArea>,
        /// What changes.
        change: Box<SparklineChange>,
    },
    /// The sparkline in `cell` deleted (its group with it when it was the last).
    Delete {
        /// Cell whose sparkline should be removed.
        cell: CellKey,
    },
}

fn refusal(s: &str) -> String {
    format!("{s} (dc-zjsg.7); nothing changed")
}

fn inserted() -> String {
    refusal("Save and reopen before putting a sparkline or its data in inserted rows or columns")
}

/// A sparkline's data range `data` (a range now) as the file writes it: in the loaded workbook's positions (refused
/// inside rows or columns the session inserted), with its sheet's name, quoted only when it has to be.
fn data_reference(
    host: &HostState,
    data: calc_doc_model::value::GridArea,
) -> Result<String, String> {
    let data = loaded_cell(host, data.first())
        .zip(loaded_cell(host, data.last()))
        .and_then(|(first, last)| GridArea::new(first, last).ok())
        .ok_or_else(inserted)?;
    let name = host
        .model()
        .sheet_by_id(data.sheet())
        .ok_or_else(|| refusal("The data's worksheet is unavailable"))?
        .name()
        .text()
        .to_string_lossy()
        .replace('\'', "''");
    let range = if data.first() == data.last() {
        a1(data.first())
    } else {
        format!("{}:{}", a1(data.first()), a1(data.last()))
    };
    Ok(crate::chart::excel_reference(&format!("'{name}'!{range}")))
}

/// The cell of the loaded workbook that `at` (a cell now) was, undoing the session's row and column inserts and
/// deletes on its sheet, last first; `None` for a cell inside inserted rows or columns, or one a delete shifted in at
/// the sheet's end (neither was in the file).
fn loaded_cell(host: &HostState, at: CellKey) -> Option<CellKey> {
    use calc_doc_model::{Axis, AxisChange};
    let (mut row, mut column) = (at.row(), at.column());
    for edit in host
        .axis_edits
        .iter()
        .rev()
        .filter(|e| e.sheet() == at.sheet())
    {
        let x = match edit.axis() {
            Axis::Rows => &mut row,
            Axis::Columns => &mut column,
        };
        *x = match edit.change() {
            AxisChange::Insert if *x < edit.first() => *x,
            AxisChange::Insert if *x <= edit.last() => return None,
            AxisChange::Insert => *x - edit.count(),
            AxisChange::Delete if *x < edit.first() => *x,
            AxisChange::Delete => x
                .checked_add(edit.count())
                .filter(|&b| b <= edit.axis().size())?,
        };
    }
    CellKey::new(at.sheet(), row, column).ok()
}

/// The part of `data` each of `cells` shows: a row of it when there are as many cells as rows, a column when as many
/// as columns. A square range goes the way the cells lie.
fn shares(data: GridArea, cells: GridArea) -> Result<Vec<(CellKey, GridArea)>, String> {
    if cells.row_count() > 1 && cells.column_count() > 1 {
        return Err("Location reference is not valid because the cells are not all in the same column or row. Select cells that are all in a single column or row.".into());
    }
    let count = cells.row_count().max(cells.column_count());
    let (rows, columns) = (count == data.row_count(), count == data.column_count());
    if !rows && !columns {
        return Err("The reference for the location or data range is not valid.".into());
    }
    let by_rows = rows && (!columns || cells.column_count() == 1);
    let key = |sheet, row, column| CellKey::new(sheet, row, column).expect("a cell of a range");
    Ok((0..count)
        .map(|i| {
            let down = u32::from(cells.row_count() > 1) * i;
            let cell = key(cells.sheet(), cells.first().row() + down, cells.first().column() + i - down);
            (cell, share(data, i, by_rows))
        })
        .collect())
}

/// Row `i` of `data`, or its column `i`.
fn share(data: GridArea, i: u32, by_rows: bool) -> GridArea {
    let key = |row, column| CellKey::new(data.sheet(), row, column).expect("a cell of a range");
    let (first, last) = (data.first(), data.last());
    let (first, last) = if by_rows {
        (key(first.row() + i, first.column()), key(first.row() + i, last.column()))
    } else {
        (key(first.row(), first.column() + i), key(last.row(), first.column() + i))
    };
    GridArea::new(first, last).expect("a row or column of a range")
}

/// The smallest range that holds all of `areas`, which lie on one sheet.
fn around(areas: &[GridArea]) -> Option<GridArea> {
    let first = areas.first()?;
    areas.iter().try_fold(*first, |whole, area| {
        let key = |row, column| CellKey::new(whole.sheet(), row, column).ok();
        (area.sheet() == whole.sheet()).then_some(())?;
        GridArea::new(
            key(whole.first().row().min(area.first().row()), whole.first().column().min(area.first().column()))?,
            key(whole.last().row().max(area.last().row()), whole.last().column().max(area.last().column()))?,
        ).ok()
    })
}

/// The data range of a sparkline as it stands now.
fn data_of(host: &HostState, sheet: SheetId, line: &calc_doc_model::Sparkline) -> Option<GridArea> {
    let origin = CellKey::new(sheet, 1, 1).ok()?;
    match host.resolve_reference_text(origin, &host.sparkline_formula(sheet, &line.cell, &line.data)) {
        crate::ReferenceTarget::Area(area) => Some(area),
        _ => None,
    }
}

/// The one range whose rows, or columns, the sparklines of a group show in their order.
fn whole_data(host: &HostState, sheet: SheetId, group: &SparklineGroup) -> Option<(GridArea, bool)> {
    let each: Vec<_> = group.sparklines.iter().map(|line| data_of(host, sheet, line)).collect::<Option<_>>()?;
    let whole = around(&each)?;
    [true, false].into_iter().find(|by_rows| {
        let count = if *by_rows { whole.row_count() } else { whole.column_count() };
        count as usize == each.len() && (0..count).zip(&each).all(|(i, area)| share(whole, i, *by_rows) == *area)
    }).map(|by_rows| (whole, by_rows))
}

/// What Excel's Sparkline dialogs show of the sparkline in a cell: references as a person types them on its sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparklineSources {
    /// The data of this sparkline.
    pub data: Option<String>,
    /// The one range that holds the data of the group, when there is one.
    pub group_data: Option<String>,
    /// The data of each sparkline of the group, one after the other: what a macro reads where there is no one range.
    pub group_list: Option<String>,
    /// The one row or column of cells the group stands in, when there is one.
    pub cells: Option<String>,
    /// The dates its points stand at.
    pub dates: Option<String>,
    /// The group's data has as many rows as columns.
    pub square: bool,
}

impl HostState {
    /// The references of the sparkline in `cell` and of its group.
    pub fn sparkline_sources(&self, cell: CellKey) -> Option<SparklineSources> {
        let sheet = cell.sheet();
        let (group, line) = self.model.definitions().sparklines(sheet).iter().find_map(|group| {
            group.sparklines.iter().find(|line| cell_of(self, sheet, line) == Some(cell)).map(|line| (group, line))
        })?;
        // Excel shows the data relative and the location absolute.
        let shown = |area: GridArea, absolute: bool| {
            let at = |at: CellKey| {
                let plain = a1(at);
                if !absolute {
                    return plain;
                }
                let letters = plain.trim_end_matches(|letter: char| letter.is_ascii_digit());
                format!("${letters}${}", at.row())
            };
            let range = if area.first() == area.last() { at(area.first()) } else { format!("{}:{}", at(area.first()), at(area.last())) };
            if area.sheet() == sheet {
                return Some(range);
            }
            let name = self.model.sheet_by_id(area.sheet())?.name().text().to_string_lossy().replace('\'', "''");
            Some(crate::chart::excel_reference(&format!("'{name}'!{range}")))
        };
        let text = |area| shown(area, false);
        let whole = whole_data(self, sheet, group);
        let cells: Option<Vec<_>> = group.sparklines.iter()
            .map(|line| cell_of(self, sheet, line).and_then(|cell| GridArea::new(cell, cell).ok())).collect();
        let cells = cells.and_then(|each| {
            around(&each).filter(|whole| {
                (whole.row_count() == 1 || whole.column_count() == 1)
                    && (whole.row_count() * whole.column_count()) as usize == each.len()
            })
        });
        let dates = group.dates.as_deref().filter(|_| group.date_axis).and_then(|dates| {
            match self.resolve_reference_text(CellKey::new(sheet, 1, 1).ok()?, &self.sparkline_formula(sheet, "A1", dates)) {
                crate::ReferenceTarget::Area(area) => Some(area),
                _ => None,
            }
        });
        Some(SparklineSources {
            data: data_of(self, sheet, line).and_then(text),
            group_data: whole.and_then(|(data, _)| text(data)),
            group_list: group.sparklines.iter().map(|line| data_of(self, sheet, line).and_then(text)).collect::<Option<Vec<_>>>()
                .map(|each| each.join(",")),
            cells: cells.and_then(|cells| shown(cells, true)),
            dates: dates.and_then(text),
            square: whole.is_some_and(|(data, _)| data.row_count() == data.column_count()),
        })
    }
}

/// Excel's look for a sparkline it inserts: the first style of the gallery (excel-answers, sparklines.xlsx).
fn new_group(kind: Option<String>, sparklines: Vec<calc_doc_model::Sparkline>) -> SparklineGroup {
    let style = crate::sparkline_styles().swap_remove(0);
    SparklineGroup {
        kind,
        empty_cells: Some("gap".into()),
        colours: style_colors(style),
        sparklines,
        ..Default::default()
    }
}

fn style_colors(style: crate::SparklineStyle) -> Vec<(String, calc_doc_model::StyleColor)> {
    crate::SPARKLINE_COLORS.iter().map(|name| (*name).to_owned()).zip(style.colors).collect()
}

fn a1(at: CellKey) -> String {
    let mut n = at.column();
    let mut letters = String::new();
    while n > 0 {
        n -= 1;
        letters.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    format!("{letters}{}", at.row())
}

/// Where the sparkline `line` of `sheet` is drawn, as `sparklines` resolves it.
fn cell_of(host: &HostState, sheet: SheetId, line: &calc_doc_model::Sparkline) -> Option<CellKey> {
    host.sparkline_cell(sheet, &line.cell)
}

/// `area` of a sheet called `name`, as a file writes it.
fn named_area(name: &str, area: GridArea) -> String {
    let range = if area.first() == area.last() { a1(area.first()) } else { format!("{}:{}", a1(area.first()), a1(area.last())) };
    crate::chart::excel_reference(&format!("'{}'!{range}", name.replace('\'', "''")))
}

/// The sparklines of `sheet` for its copy, which is called `name`: those that show its cells show the copy's.
pub(crate) fn for_sheet_copy(host: &HostState, sheet: SheetId, name: &str) -> Vec<SparklineGroup> {
    let mut groups = host.model().definitions().sparklines(sheet).to_vec();
    for line in groups.iter_mut().flat_map(|group| &mut group.sparklines) {
        if let Some(cell) = cell_of(host, sheet, line) {
            line.cell = a1(cell);
        }
    }
    sparklines_read(host, sheet, &mut groups, &|read| (read == sheet).then_some(name));
    groups
}

/// Has `groups`, which are those of `sheet` or a copy of them, read the cells of each sheet that `named` gives a name on the
/// sheet of that name.
fn sparklines_read<'n>(host: &HostState, sheet: SheetId, groups: &mut [SparklineGroup], named: &dyn Fn(SheetId) -> Option<&'n str>) {
    let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
    let read = |area: Option<GridArea>, text: &mut String| {
        if let Some((area, name)) = area.and_then(|area| Some((area, named(area.sheet())?))) {
            *text = named_area(name, area);
        }
    };
    for (group, held) in groups.iter_mut().zip(host.model().definitions().sparklines(sheet)) {
        for (line, held) in group.sparklines.iter_mut().zip(&held.sparklines) {
            read(data_of(host, sheet, held), &mut line.data);
        }
        if let (Some(dates), Some(held)) = (&mut group.dates, &held.dates) {
            let area = match host.resolve_reference_text(origin, &host.current_reference(held, sheet)) {
                crate::ReferenceTarget::Area(area) => Some(area),
                _ => None,
            };
            read(area, dates);
        }
    }
}

/// The cells between two corners, each a row and a column, as a control names them.
fn area_text(first: (u32, u32), last: (u32, u32)) -> String {
    let column = calc_fml::reference::column_letters;
    if (first.0, last.0) == (1, calc_value::MAX_ROWS) {
        return format!("${}:${}", column(first.1), column(last.1));
    }
    if (first.1, last.1) == (1, calc_value::MAX_COLUMNS) {
        return format!("${}:${}", first.0, last.0);
    }
    let corner = |(row, column): (u32, u32)| format!("${}${row}", calc_fml::reference::column_letters(column));
    if first == last { corner(first) } else { format!("{}:{}", corner(first), corner(last)) }
}

/// The form controls of `sheet` for its copy, which is called `name`: the cells of the sheet they name are the copy's.
pub(crate) fn controls_for_sheet_copy(host: &HostState, sheet: SheetId, name: &str) -> Vec<FormControl> {
    let mut controls = host.model().definitions().controls(sheet).to_vec();
    for control in &mut controls {
        if let Some(anchor) = host.current_anchor(sheet, &control.anchor, control.edit_as.as_deref(), false) {
            control.anchor = anchor;
        }
    }
    controls_read(host, sheet, &mut controls, &|read| (read == sheet).then_some(name));
    controls
}

/// Has `controls`, a copy of those of `sheet` for another workbook, name the cells of the other sheets in `book`, which they
/// come from. A name stays as it is, and is then one of the workbook that they go to.
pub(crate) fn controls_read_from(host: &HostState, sheet: SheetId, controls: &mut [FormControl], book: &str) {
    let name = |read: SheetId| host.model().sheet_by_id(read).filter(|own| own.id() != sheet).map(|own| own.name().text().to_string_lossy());
    for (control, held) in controls.iter_mut().zip(host.model().definitions().controls(sheet)) {
        for (text, held) in [(&mut control.link, &held.link), (&mut control.range, &held.range)] {
            let Some(held) = held else { continue };
            if held.contains('[') {
                *text = Some(host.shown_control_reference(held, sheet));
            } else if let Some(area) = host.control_area(held, sheet)
                && let Some(name) = name(area.sheet())
                && held.rsplit_once('!').is_some_and(|(_, cells)| is_address(cells))
            {
                let cells = area_text((area.first().row(), area.first().column()), (area.last().row(), area.last().column()));
                *text = Some(format!("'[{}]{}'!{cells}", book.replace('\'', "''"), name.replace('\'', "''")));
            }
        }
    }
}

/// Has `controls`, which are those of `sheet` or a copy of them, name the cells of each sheet that `named` gives a name on
/// the sheet of that name.
fn controls_read<'n>(host: &HostState, sheet: SheetId, controls: &mut [FormControl], named: &dyn Fn(SheetId) -> Option<&'n str>) {
    let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
    let read = |held: &Option<String>, text: &mut Option<String>| {
        let Some(held) = held else { return };
        let crate::ReferenceTarget::Area(area) = host.resolve_reference_text(origin, &host.current_reference(held, sheet)) else { return };
        let Some(name) = named(area.sheet()) else { return };
        let range = area_text((area.first().row(), area.first().column()), (area.last().row(), area.last().column()));
        let own = area.sheet() == sheet && !held.contains('!');
        *text = Some(if own { range } else { format!("{}!{range}", calc_fml::reference::format_sheet_qualifier(name)) });
    };
    for (control, held) in controls.iter_mut().zip(host.model().definitions().controls(sheet)) {
        read(&held.link, &mut control.link);
        read(&held.range, &mut control.range);
    }
}

/// A sheet that came from another workbook together with others: what it was there, and what it is here.
pub(crate) struct Came {
    pub(crate) there: SheetId,
    pub(crate) here: SheetId,
    pub(crate) name: String,
}

/// Has the controls and sparklines of the sheets `came`, copied from `source` into `host`, read those sheets here.
pub(crate) fn read_each_other(host: &HostState, source: &HostState, came: &[Came]) -> Vec<crate::CellEdit> {
    let named = |sheet: SheetId| came.iter().find(|came| came.there == sheet).map(|came| came.name.as_str());
    let definitions = host.model().definitions();
    let mut edits = Vec::new();
    for sheet in came {
        let mut controls = definitions.controls(sheet.here).to_vec();
        controls_read(source, sheet.there, &mut controls, &named);
        if controls != definitions.controls(sheet.here) {
            edits.push(crate::CellEdit::Controls { sheet: sheet.here, controls });
        }
        let mut groups = definitions.sparklines(sheet.here).to_vec();
        sparklines_read(source, sheet.there, &mut groups, &named);
        if groups != definitions.sparklines(sheet.here) {
            edits.push(crate::CellEdit::Sparklines { sheet: sheet.here, groups });
        }
    }
    edits
}

pub(crate) fn prepare(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    change: SparklineChange,
) -> Result<Vec<crate::CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(refusal("The workbook changed; read the sparklines again"));
    }
    // A worksheet added since the file was opened has no loaded part; the save writes it from the model.
    let source = host.loaded().sheet(sheet);
    if source.is_none() && host.model().sheet_by_id(sheet).is_none_or(|s| s.kind() != calc_doc_model::SheetKind::Worksheet) {
        return Err(refusal("Sparklines need an editable worksheet"));
    }
    if source.is_some_and(|source| source.is_macro_sheet()) || host.sheet_edit_refused(sheet) {
        return Err(refusal("Sparklines need an editable worksheet"));
    }
    if host.loaded().workbook_part().ends_with(".bin") {
        return Err(refusal("Save as XLSX and reopen before editing sparklines"));
    }
    let mut groups = host.model.definitions().sparklines(sheet).to_vec();
    match change {
        SparklineChange::Selected { areas, change } => apply_to_selected(host, sheet, &mut groups, &areas, &change)?,
        change => apply(host, sheet, &mut groups, change)?,
    }
    Ok(vec![crate::CellEdit::Sparklines { sheet, groups }])
}

/// See [`SparklineChange::Selected`]. Group and Ungroup take the selected sparklines alone out of their groups; the
/// others stay behind as they were (Excel 16.0.20625).
fn apply_to_selected(
    host: &HostState,
    sheet: SheetId,
    groups: &mut Vec<SparklineGroup>,
    areas: &[calc_doc_model::value::GridArea],
    change: &SparklineChange,
) -> Result<(), String> {
    let chosen = |line: &calc_doc_model::Sparkline| {
        cell_of(host, sheet, line).is_some_and(|cell| areas.iter().any(|area| area.contains(cell)))
    };
    let selected = |group: &SparklineGroup| -> Vec<CellKey> {
        group.sparklines.iter().filter_map(|line| cell_of(host, sheet, line))
            .filter(|cell| areas.iter().any(|area| area.contains(*cell))).collect()
    };
    let touched: Vec<Vec<CellKey>> = groups.iter().map(selected).filter(|cells| !cells.is_empty()).collect();
    if touched.is_empty() {
        return Err(refusal("Select a cell that holds a sparkline"));
    }
    if let SparklineChange::Group { cell } = change {
        if touched.iter().map(Vec::len).sum::<usize>() < 2 {
            return Err(refusal("Select more than one sparkline to group"));
        }
        let first = touched.iter().position(|cells| cells.contains(cell)).unwrap_or(0);
        let (mut sparklines, mut settings) = (Vec::new(), None);
        let mut rest = Vec::with_capacity(groups.len() + 1);
        let mut seen = 0;
        for mut group in groups.drain(..) {
            let (inside, outside) = std::mem::take(&mut group.sparklines).into_iter().partition(chosen);
            let any = !Vec::is_empty(&inside);
            sparklines.extend(inside);
            if any && seen == first {
                settings = Some((rest.len(), group.clone()));
            }
            seen += usize::from(any);
            if !Vec::is_empty(&outside) {
                rest.push(SparklineGroup { sparklines: outside, ..group });
            }
        }
        let (at, group) = settings.expect("a group with a selected sparkline");
        rest.insert(at, SparklineGroup { sparklines, ..group });
        *groups = rest;
        return Ok(());
    }
    if let SparklineChange::Ungroup { .. } = change {
        let mut apart = Vec::with_capacity(groups.len());
        for mut group in groups.drain(..) {
            let (inside, outside) = std::mem::take(&mut group.sparklines).into_iter().partition(chosen);
            let alone = Vec::into_iter(inside).map(|line| SparklineGroup { sparklines: vec![line], ..group.clone() });
            apart.extend(alone.collect::<Vec<_>>());
            if !Vec::is_empty(&outside) {
                apart.push(SparklineGroup { sparklines: outside, ..group });
            }
        }
        *groups = apart;
        return Ok(());
    }
    match change {
        SparklineChange::Several(changes) => {
            return changes.iter().try_for_each(|change| apply_to_selected(host, sheet, groups, areas, change));
        }
        // These two are about the active cell's sparkline alone.
        SparklineChange::Data { .. } | SparklineChange::Place { .. } => return apply(host, sheet, groups, change.clone()),
        _ => {}
    }
    for cells in touched {
        let each = if matches!(change, SparklineChange::Delete { .. }) { &cells[..] } else { &cells[..1] };
        for cell in each {
            apply(host, sheet, groups, change.clone().at(*cell))?;
        }
    }
    Ok(())
}

impl SparklineChange {
    /// The same change to the sparkline in another cell.
    fn at(mut self, to: CellKey) -> Self {
        match &mut self {
            Self::Kind { cell, .. } | Self::Show { cell, .. } | Self::Colour { cell, .. } | Self::Option { cell, .. }
            | Self::Data { cell, .. } | Self::Ungroup { cell } | Self::Group { cell } | Self::DeleteGroup { cell }
            | Self::Place { cell, .. } | Self::Switch { cell } | Self::Paint { cell, .. } | Self::Style { cell, .. } | Self::Delete { cell } | Self::Add { cell, .. } => *cell = to,
            Self::AddGroup { .. } | Self::Selected { .. } | Self::Several(_) => {}
        }
        self
    }
}

fn apply(
    host: &HostState,
    sheet: SheetId,
    groups: &mut Vec<SparklineGroup>,
    change: SparklineChange,
) -> Result<(), String> {
    let find = |groups: &[SparklineGroup], cell: CellKey| -> Option<(usize, usize)> {
        groups.iter().enumerate().find_map(|(g, group)| {
            group
                .sparklines
                .iter()
                .position(|line| cell_of(host, sheet, line) == Some(cell))
                .map(|l| (g, l))
        })
    };
    let kind_of = |kind: Option<String>| -> Result<Option<String>, String> {
        match kind.as_deref() {
            None | Some("line") => Ok(None),
            Some("column" | "stacked") => Ok(kind),
            Some(_) => Err(refusal("Use a line, column or win/loss sparkline")),
        }
    };
    match change {
        SparklineChange::Add { data, cell, kind } => {
            if cell.sheet() != sheet {
                return Err(refusal("Put the sparkline on this sheet"));
            }
            if data.row_count() > 1 && data.column_count() > 1 {
                return Err(refusal(
                    "A sparkline in one cell takes one row or one column of data",
                ));
            }
            if find(groups, cell).is_some() {
                return Err(refusal("The cell already holds a sparkline"));
            }
            // The model holds sparklines in the loaded workbook's positions (each read through the session's row and
            // column inserts and deletes), so a new one is written there too.
            let cell = loaded_cell(host, cell).ok_or_else(inserted)?;
            let data_text = data_reference(host, data)?;
            groups.push(new_group(kind_of(kind)?, vec![calc_doc_model::Sparkline { data: data_text, cell: a1(cell) }]));
        }
        SparklineChange::AddGroup { data, cells, kind } => {
            if cells.sheet() != sheet {
                return Err(refusal("Put the sparklines on this sheet"));
            }
            let mut sparklines = Vec::new();
            for (cell, data) in shares(data, cells)? {
                if let Some((g, l)) = find(groups, cell) {
                    groups[g].sparklines.remove(l);
                    if groups[g].sparklines.is_empty() {
                        groups.remove(g);
                    }
                }
                let at = loaded_cell(host, cell).ok_or_else(inserted)?;
                sparklines.push(calc_doc_model::Sparkline { data: data_reference(host, data)?, cell: a1(at) });
            }
            groups.push(new_group(kind_of(kind)?, sparklines));
        }
        SparklineChange::Kind { cell, kind } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            groups[g].kind = kind_of(kind)?;
        }
        SparklineChange::Show { cell, point, on } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            let group = &mut groups[g];
            let flag = match point.as_str() {
                "markers" => &mut group.markers,
                "high" => &mut group.high,
                "low" => &mut group.low,
                "first" => &mut group.first,
                "last" => &mut group.last,
                "negative" => &mut group.negative,
                _ => {
                    return Err(refusal(
                        "Show markers, high, low, first, last or negative points",
                    ));
                }
            };
            *flag = on;
        }
        SparklineChange::Colour { cell, part, rgb } => {
            let hex = rgb.trim().trim_start_matches('#');
            if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(refusal("Use a colour of six hexadecimal digits, RRGGBB"));
            }
            let color = calc_doc_model::StyleColor {
                rgb: Some(format!("FF{}", hex.to_ascii_uppercase())),
                ..Default::default()
            };
            return apply(host, sheet, groups, SparklineChange::Paint { cell, part, color });
        }
        SparklineChange::Paint { cell, part, color: colour } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            let name = match part.as_str() {
                "series" => "colorSeries",
                "negative" => "colorNegative",
                "axis" => "colorAxis",
                "markers" => "colorMarkers",
                "first" => "colorFirst",
                "last" => "colorLast",
                "high" => "colorHigh",
                "low" => "colorLow",
                _ => {
                    return Err(refusal(
                        "Colour the series, negative, axis, markers, first, last, high or low points",
                    ));
                }
            };
            let colours = &mut groups[g].colours;
            match colours.iter_mut().find(|(n, _)| n == name) {
                Some((_, c)) => *c = colour,
                None => colours.push((name.into(), colour)),
            }
        }
        SparklineChange::Style { cell, style } => {
            let (g, _) = find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            let style = usize::from(style).checked_sub(1).and_then(|place| crate::sparkline_styles().into_iter().nth(place))
                .ok_or_else(|| refusal("Choose a style from 1 to 36"))?;
            groups[g].colours = style_colors(style);
        }
        SparklineChange::Option { cell, name, value } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            let group = &mut groups[g];
            let switch = |value: &str| match value {
                "on" => Ok(true),
                "off" => Ok(false),
                _ => Err(refusal("Use on or off")),
            };
            match name.as_str() {
                "empty" => match value.as_str() {
                    "gap" | "zero" | "span" => group.empty_cells = Some(value),
                    _ => return Err(refusal("Show empty cells as gap, zero or span")),
                },
                "hidden" => group.hidden = switch(&value)?,
                "axis" => group.axis = switch(&value)?,
                "rightToLeft" => group.right_to_left = switch(&value)?,
                "weight" => match value.trim().parse::<f64>() {
                    Ok(points) if (0.0..=1584.0).contains(&points) => {
                        group.line_weight = Some(value.trim().to_owned())
                    }
                    _ => return Err(refusal("Use a line weight from 0 to 1584 points")),
                },
                // Excel's Date Axis Type: the dates the points stand at, one row or column; empty for an evenly
                // spaced axis.
                "dates" if value.trim().is_empty() => {
                    (group.date_axis, group.dates) = (false, None)
                }
                "dates" => {
                    let origin =
                        CellKey::new(sheet, 1, 1).map_err(|_| refusal("The sheet has no cells"))?;
                    let crate::ReferenceTarget::Area(dates) =
                        host.resolve_reference_text(origin, value.trim())
                    else {
                        return Err(refusal("Give the dates as a range, such as A9:E9"));
                    };
                    if dates.row_count() > 1 && dates.column_count() > 1 {
                        return Err("Date axis reference is not valid because the cells are not all in the same column or row. Select cells that are all in a single column or row.".into());
                    }
                    (group.date_axis, group.dates) = (true, Some(data_reference(host, dates)?));
                }
                "min" | "max" => {
                    let (kind, manual) = match value.as_str() {
                        "individual" => (None, None),
                        "group" => (Some("group".to_owned()), None),
                        number => match number.trim().parse::<f64>() {
                            Ok(v) if v.is_finite() => {
                                (Some("custom".to_owned()), Some(number.trim().to_owned()))
                            }
                            _ => {
                                return Err(refusal(
                                    "Use individual, group or a number for the axis end",
                                ));
                            }
                        },
                    };
                    if name == "min" {
                        (group.min_axis, group.manual_min) = (kind, manual);
                    } else {
                        (group.max_axis, group.manual_max) = (kind, manual);
                    }
                }
                // The number an axis end has once it is a custom one: a macro may set it before the kind.
                "minValue" | "maxValue" => {
                    let number = value.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| refusal("Use a number for the axis end"))?;
                    let held = if name == "minValue" { &mut group.manual_min } else { &mut group.manual_max };
                    *held = Some(number.to_string());
                }
                // The kind alone; the number is kept (Excel 16.0.20729).
                "minKind" | "maxKind" => {
                    let kind = matches!(value.as_str(), "group" | "custom").then(|| value.clone());
                    *(if name == "minKind" { &mut group.min_axis } else { &mut group.max_axis }) = kind;
                }
                _ => {
                    return Err(refusal(
                        "Set empty, hidden, axis, rightToLeft, weight, min, max or dates",
                    ));
                }
            }
        }
        SparklineChange::Data { cell, data } => {
            let (g, l) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            if data.row_count() > 1 && data.column_count() > 1 {
                return Err("Data source reference is not valid.".into());
            }
            groups[g].sparklines[l].data = data_reference(host, data)?;
        }
        SparklineChange::Ungroup { cell } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            let group = groups.remove(g);
            let apart: Vec<SparklineGroup> = group
                .sparklines
                .iter()
                .map(|line| SparklineGroup {
                    sparklines: vec![line.clone()],
                    ..group.clone()
                })
                .collect();
            groups.splice(g..g, apart);
        }
        SparklineChange::Delete { cell } => {
            let (g, l) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            groups[g].sparklines.remove(l);
            if groups[g].sparklines.is_empty() {
                groups.remove(g);
            }
        }
        SparklineChange::DeleteGroup { cell } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            groups.remove(g);
        }
        SparklineChange::Place { cell, data, cells } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            if cells.sheet() != sheet {
                return Err(refusal("Put the sparklines on this sheet"));
            }
            let placed = shares(data, cells)?;
            let mut group = groups.remove(g);
            group.sparklines = Vec::with_capacity(placed.len());
            for (cell, data) in placed {
                if let Some((g, l)) = find(groups, cell) {
                    groups[g].sparklines.remove(l);
                }
                let at = loaded_cell(host, cell).ok_or_else(inserted)?;
                group.sparklines.push(calc_doc_model::Sparkline { data: data_reference(host, data)?, cell: a1(at) });
            }
            groups.insert(g, group);
            groups.retain(|group| !group.sparklines.is_empty());
        }
        SparklineChange::Switch { cell } => {
            let (g, _) =
                find(groups, cell).ok_or_else(|| refusal("The cell holds no sparkline"))?;
            let (data, by_rows) = whole_data(host, sheet, &groups[g])
                .filter(|(data, _)| data.row_count() == data.column_count())
                .ok_or_else(|| refusal("The data of the group does not have as many rows as columns"))?;
            let count = data.row_count();
            for (i, line) in (0..count).zip(&mut groups[g].sparklines) {
                line.data = data_reference(host, share(data, i, !by_rows))?;
            }
        }
        SparklineChange::Several(changes) => {
            for change in changes {
                apply(host, sheet, groups, change)?;
            }
        }
        SparklineChange::Group { .. } | SparklineChange::Selected { .. } => {
            return Err(refusal("Give the selected cells once"));
        }
    }
    Ok(())
}

/// `groups`, the sparklines of the worksheet `on` after a paste, with those of the cells that it leaves alone as they are.
pub(crate) fn keep_lines(host: &HostState, on: SheetId, groups: &mut Vec<SparklineGroup>, pasted: &dyn Fn(CellKey) -> bool) {
    let under = |line: &calc_doc_model::Sparkline| cell_of(host, on, line).is_some_and(pasted);
    let mut next = host.model().definitions().sparklines(on).to_vec();
    next.iter_mut().for_each(|group| group.sparklines.retain(|line| !under(line)));
    groups.iter_mut().for_each(|group| group.sparklines.retain(under));
    next.append(groups);
    next.retain(|group| !group.sparklines.is_empty());
    *groups = next;
}

/// The sparkline groups of the sheet that `to` is on with those of the copied cells, whose data moves along as the cells of a
/// formula do. Each group gives one of its own for the copies. A cell without a sparkline takes away the one under it (Excel
/// 16.0.20729, 1 January 2027). `None` when nothing changes.
///
/// Only inside one workbook. A copy in rows or columns that were inserted since the file was opened stays without one, as
/// the file's places can't say where it is.
pub(crate) fn with_copies(
    host: &HostState,
    from: Option<SheetId>,
    target: GridArea,
    places: &dyn Fn(CellKey) -> Result<Vec<GridArea>, crate::CopyRefusal>,
) -> Result<Option<Vec<SparklineGroup>>, crate::CopyRefusal> {
    let definitions = host.model().definitions();
    let to = target.sheet();
    let mut copies = Vec::new();
    for (from, group) in from.into_iter().flat_map(|from| definitions.sparklines(from).iter().map(move |group| (from, group))) {
        let mut lines = Vec::new();
        for line in &group.sparklines {
            let Some(at) = cell_of(host, from, line) else { continue };
            let data = host.sparkline_formula(from, &line.cell, &line.data);
            for area in places(at)? {
                for (row, column) in (area.first().row()..=area.last().row()).flat_map(|row| (area.first().column()..=area.last().column()).map(move |column| (row, column))) {
                    let copy = CellKey::new(to, row, column).expect("a cell of the destination");
                    let moved = crate::copy_metadata::relocate(host.model(), &data, at, copy).ok()
                        .and_then(|text| match host.resolve_reference_text(copy, &text) {
                            crate::ReferenceTarget::Area(area) => data_reference(host, area).ok(),
                            _ => None,
                        });
                    if let Some((data, cell)) = moved.zip(loaded_cell(host, copy)) {
                        lines.push((copy, calc_doc_model::Sparkline { data, cell: a1(cell) }));
                    }
                }
            }
        }
        if !lines.is_empty() {
            copies.push((lines, group));
        }
    }
    let under = |line: &calc_doc_model::Sparkline| cell_of(host, to, line).is_some_and(|at| target.contains(at));
    if copies.is_empty() && !definitions.sparklines(to).iter().flat_map(|group| &group.sparklines).any(under) {
        return Ok(None);
    }
    let mut groups = definitions.sparklines(to).to_vec();
    for group in &mut groups {
        group.sparklines.retain(|line| !under(line));
    }
    groups.retain(|group| !group.sparklines.is_empty());
    groups.extend(copies.into_iter().map(|(lines, group)| SparklineGroup { sparklines: lines.into_iter().map(|(_, line)| line).collect(), ..group.clone() }));
    Ok(Some(groups))
}
