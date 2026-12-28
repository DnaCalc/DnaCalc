//! `Worksheet.Scenarios` and `Scenario` (dc-3zb90): sets of values for the same cells, as Excel's Scenario Manager keeps
//! them. Compared with Excel 16.0.20729.
use super::chart_parts::one;
use super::drawing_facts::truth;
use super::report::{report, text_arg};
use super::*;
use crate::CellEdit;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::value::{ExcelText, fold_workbook_name};
use calc_doc_model::{ScenarioInput, WorksheetScenario, WorksheetScenarios};
use calc_object_model::ReportItem;

const SCENARIOS: &str = "dc-3zb90";

/// A scenario has at most this many changing cells.
const MOST: u64 = 32;

fn refused(member: &str) -> AutoError {
    AutoError::excel(1004, format!("{member} method of Scenarios class failed"))
}

/// A value as the file keeps it: as a person would type it.
fn typed(value: &AutoValue) -> Result<ExcelText, AutoError> {
    let text = match value {
        AutoValue::Empty | AutoValue::Null | AutoValue::Missing => String::new(),
        AutoValue::Bool(on) => if *on { "TRUE" } else { "FALSE" }.to_owned(),
        AutoValue::Text(text) => text.to_string_lossy(),
        number => super::report_draw::number(number)?.to_string(),
    };
    if text.encode_utf16().count() > 255 {
        return Err(refused("Add"));
    }
    Ok(ExcelText::from_utf16_code_units(text.encode_utf16().collect()))
}

impl WorkbookAutomation {
    pub(super) fn register_scenarios(handlers: &mut Handlers<Self>) {
        handlers.on("Worksheet", "Scenarios", Method, |m, t, c| {
            let AutoValue::Object(set) = m.collection(t, "Scenarios", ReportItem::Scenarios)? else { return Err(busy()) };
            match c.args.as_slice() {
                [] | [AutoValue::Missing] => Ok(AutoValue::Object(set)),
                [index] => m.invoke_named(&set, "Item", Method, std::slice::from_ref(index)),
                _ => Err(geometry::bad_count()),
            }
        });
        handlers.on("Scenarios", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.scenarios_held(t)?.entries.len() as i32))
        });
        handlers.on("Scenarios", "Item", Method, |m, t, c| {
            let held = m.scenarios_held(t)?;
            let index = one(c)?;
            let found = match index {
                AutoValue::Text(_) => {
                    let name = fold_workbook_name(&text_arg(index)?);
                    held.entries.iter().find(|entry| fold_workbook_name(&entry.name) == name)
                }
                _ => usize::try_from(geometry::integer(index)?).ok().and_then(|at| held.entries.get(at.checked_sub(1)?)),
            };
            let name = found.ok_or_else(|| AutoError::excel(1004, "Unable to get the Scenarios property of the Worksheet class"))?.name.clone();
            Self::scenario_object(t, name)
        });
        handlers.on("Scenarios", "Add", Method, |m, t, c| {
            if !(2..=6).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let name = text_arg(c.arg(0))?;
            let folded = fold_workbook_name(&name);
            if name.is_empty() || name.encode_utf16().count() > 255 {
                return Err(refused("Add"));
            }
            if m.scenarios_held(t)?.entries.iter().any(|entry| fold_workbook_name(&entry.name) == folded) {
                return Err(refused("Add"));
            }
            let inputs = m.scenario_inputs(t, c.arg(1), c.arg(2))?;
            let flag = |at, otherwise| match c.arg(at) { AutoValue::Missing => Ok(otherwise), stated => truth(stated) };
            // Excel 16.0.20729 deletes one that was added under protection, but none from before it: it isn't locked.
            let AutoValue::Bool(protected) = m.read_host(t, |session, sheet, _| {
                Ok(AutoValue::Bool(session.host().held_protection(sheet).is_some_and(|held| held.scenarios)))
            })? else { return Err(busy()) };
            let (locked, hidden) = (flag(4, !protected)?, flag(5, false)?);
            let user = m.invoke_named(&m.application(), "UserName", Get, &[])?.as_text();
            let comment = match c.arg(3) { AutoValue::Missing => m.made_by(user.as_deref().unwrap_or_default())?, words => Some(text_arg(words)?) };
            m.change_scenarios(t, c, |entries| {
                entries.push(WorksheetScenario {
                    source_index: None, name: name.clone(), user: user.clone(), comment: comment.clone(), hidden, locked, inputs: inputs.clone(),
                });
                Ok(())
            })?;
            Self::scenario_object(t, name)
        });
        for member in ["Name", "Comment", "Hidden", "Locked", "Index"] {
            handlers.on("Scenario", member, Get, |m, t, c| {
                no_args(c)?;
                let (at, held) = m.scenario(t)?;
                Ok(match c.member.name.as_str() {
                    "Name" => AutoValue::text(&held.name),
                    "Comment" => AutoValue::text(held.comment.as_deref().unwrap_or_default()),
                    "Hidden" => AutoValue::Bool(held.hidden),
                    "Locked" => AutoValue::Bool(held.locked),
                    _ => AutoValue::I4(at as i32 + 1),
                })
            });
        }
        for member in ["Name", "Comment", "Hidden", "Locked"] {
            handlers.on("Scenario", member, Put, |m, t, c| {
                let (at, _) = m.scenario(t)?;
                let value = one(c)?;
                m.change_scenarios(t, c, |entries| {
                    match c.member.name.as_str() {
                        "Name" => {
                            let name = text_arg(value)?;
                            let folded = fold_workbook_name(&name);
                            if name.is_empty() || entries.iter().enumerate().any(|(other, entry)| other != at && fold_workbook_name(&entry.name) == folded) {
                                return Err(AutoError::excel(1004, "Unable to set the Name property of the Scenario class"));
                            }
                            entries[at].name = name;
                        }
                        "Comment" => entries[at].comment = Some(text_arg(value)?),
                        "Hidden" => entries[at].hidden = truth(value)?,
                        _ => entries[at].locked = truth(value)?,
                    }
                    Ok(())
                })
            });
        }
        handlers.on("Scenario", "ChangingCells", Get, |m, t, c| {
            no_args(c)?;
            let (_, held) = m.scenario(t)?;
            let AutoValue::Object(sheet) = m.invoke_named(t, "Parent", Get, &[])? else { return Err(busy()) };
            m.invoke_named(&sheet, "Range", Get, &[AutoValue::text(&changing_cells(&held.inputs))])
        });
        handlers.on("Scenario", "Values", Get, |m, t, c| {
            let (_, held) = m.scenario(t)?;
            let value = |input: &ScenarioInput| AutoValue::text(&input.value.to_string_lossy());
            match c.args.as_slice() {
                [] | [AutoValue::Missing] => Ok(AutoValue::Array(Box::new(calc_object_model::AutoArray::vector(1, held.inputs.iter().map(value).collect())))),
                [index] => usize::try_from(geometry::integer(index)?).ok().and_then(|at| held.inputs.get(at.checked_sub(1)?)).map(value)
                    .ok_or_else(|| AutoError::excel(1004, "Unable to get the Values property of the Scenario class")),
                _ => Err(geometry::bad_count()),
            }
        });
        handlers.on("Scenario", "ChangeScenario", Method, |m, t, c| {
            let (at, _) = m.scenario(t)?;
            let inputs = m.scenario_inputs(t, c.arg(0), c.arg(1))?;
            m.change_scenarios(t, c, |entries| {
                entries[at].inputs = inputs.clone();
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });
        handlers.on("Scenario", "Show", Method, |m, t, c| {
            no_args(c)?;
            let (_, held) = m.scenario(t)?;
            let AutoValue::Object(sheet) = m.invoke_named(t, "Parent", Get, &[])? else { return Err(busy()) };
            // A cell with a formula stops it before any cell is changed.
            let formula = m.read_host(t, |session, _, _| {
                Ok(held.inputs.iter().any(|input| matches!(session.host().model().cell(input.at), Some(calc_doc_model::CellInput::Formula(..)))))
            })?;
            if formula {
                return Err(AutoError::excel(1004, "Show method of Scenario class failed"));
            }
            // What the sheet's protection locks stays as it is, without an error (Excel 16.0.20729).
            let locked = |at: CellKey| {
                let held = m.read_host(t, |session, _, _| {
                    let area = [calc_value::GridArea::cell(at)];
                    let held = session.host().protection_refuses_for(at.sheet(), crate::Editor::Program, crate::ProtectedEdit::Cells(&area));
                    Ok(AutoValue::Bool(held.unwrap_or(true)))
                })?;
                Ok::<_, AutoError>(matches!(held, AutoValue::Bool(true)))
            };
            for input in &held.inputs {
                if locked(input.at)? {
                    continue;
                }
                let AutoValue::Object(cell) = m.invoke_named(&sheet, "Range", Get, &[AutoValue::text(&changing_cells(std::slice::from_ref(input)))])? else {
                    return Err(busy());
                };
                m.invoke_named(&cell, "Formula", Put, &[AutoValue::text(&input.value.to_string_lossy())])?;
            }
            Ok(AutoValue::Bool(true))
        });
        // The scenarios of another sheet, for the same cells of this one.
        handlers.on("Scenarios", "Merge", Method, |m, t, c| {
            let source = match one(c)? {
                AutoValue::Object(sheet) => sheet.clone(),
                name => {
                    let AutoValue::Object(own) = m.invoke_named(t, "Parent", Get, &[])? else { return Err(busy()) };
                    let AutoValue::Object(book) = m.invoke_named(&own, "Parent", Get, &[])? else { return Err(busy()) };
                    let AutoValue::Object(sheet) = m.invoke_named(&book, "Sheets", Get, std::slice::from_ref(name))? else { return Err(busy()) };
                    sheet
                }
            };
            let AutoValue::Object(set) = m.invoke_named(&source, "Scenarios", Method, &[])? else { return Err(busy()) };
            let theirs = m.scenarios_held(&set)?.entries;
            let (_, sheet, _) = Self::report_key(t)?;
            m.change_scenarios(t, c, |entries| {
                for entry in &theirs {
                    if entries.iter().any(|own| fold_workbook_name(&own.name) == fold_workbook_name(&entry.name)) {
                        return Err(AutoError::not_modelled("Scenarios.Merge of a name that the sheet has already", SCENARIOS));
                    }
                    let mut entry = entry.clone();
                    entry.source_index = None;
                    for input in &mut entry.inputs {
                        input.at = CellKey::new(sheet, input.at.row(), input.at.column()).map_err(|_| refused("Merge"))?;
                    }
                    entries.push(entry);
                }
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });
        handlers.on("Scenarios", "CreateSummary", Method, Self::scenario_summary);
        handlers.on("Scenario", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let (at, _) = m.scenario(t)?;
            m.change_scenarios(t, c, |entries| {
                entries.remove(at);
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });
    }

    /// `CreateSummary`: a sheet of values with a column for each scenario, before the sheet itself.
    fn scenario_summary(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        match call.arg(0) {
            AutoValue::Missing => {}
            kind => match geometry::integer(kind)? {
                1 => {}
                -4148 => return Err(AutoError::not_modelled("Scenarios.CreateSummary as a PivotTable", SCENARIOS)),
                _ => return Err(refused("CreateSummary")),
            },
        }
        let held = self.scenarios_held(target)?.entries;
        if held.is_empty() {
            return Err(refused("CreateSummary"));
        }
        let AutoValue::Object(sheet) = self.invoke_named(target, "Parent", Get, &[])? else { return Err(busy()) };
        let AutoValue::Object(book) = self.invoke_named(&sheet, "Parent", Get, &[])? else { return Err(busy()) };
        let cells_of = |range: &AutoValue| -> Result<Vec<ObjectRef>, AutoError> {
            let range = match range {
                AutoValue::Object(range) => range.clone(),
                other => self.object_of(&sheet, "Range", &[AutoValue::text(&text_arg(other)?)])?,
            };
            let count = geometry::integer(&self.invoke_named(&range, "Count", Get, &[])?)?;
            if count > MOST as i64 {
                return Err(refused("CreateSummary"));
            }
            let (_, areas) = self.spark_areas(&range)?;
            let mut cells = Vec::new();
            for area in areas {
                for row in area.first().row()..=area.last().row() {
                    for column in area.first().column()..=area.last().column() {
                        cells.push(self.object_of(&sheet, "Range", &[AutoValue::text(&calc_doc::look::a1(row, column))])?);
                    }
                }
            }
            Ok(cells)
        };
        let results = match call.arg(1) { AutoValue::Missing => Vec::new(), range => cells_of(range)? };
        let mut places: Vec<CellKey> = Vec::new();
        for input in held.iter().flat_map(|entry| &entry.inputs) {
            if !places.contains(&input.at) {
                places.push(input.at);
            }
        }
        let changing = places.iter().map(|at| self.object_of(&sheet, "Range", &[AutoValue::text(&calc_doc::look::a1(at.row(), at.column()))])).collect::<Result<Vec<_>, _>>()?;
        // The cell's name, or else its address.
        let label = |cell: &ObjectRef| -> Reply {
            if let Ok(AutoValue::Object(name)) = self.invoke_named(cell, "Name", Get, &[]) {
                return self.invoke_named(&name, "Name", Get, &[]);
            }
            self.invoke_named(cell, "Address", Get, &[])
        };
        let read = |cells: &[ObjectRef], member: &str| cells.iter().map(|cell| self.invoke_named(cell, member, Get, &[])).collect::<Result<Vec<_>, _>>();
        let (before, held_text) = (read(&changing, "Value2")?, read(&changing, "Formula")?);
        let mut columns = vec![("Current Values:".to_owned(), String::new(), before, read(&results, "Value2")?)];
        let mut failed = None;
        for entry in &held {
            let shown = Self::scenario_object(target, entry.name.clone()).and_then(|scenario| match scenario {
                AutoValue::Object(scenario) => self.invoke_named(&scenario, "Show", Method, &[]),
                _ => Err(busy()),
            });
            match shown.and_then(|_| Ok((read(&changing, "Value2")?, read(&results, "Value2")?))) {
                Ok((changed, result)) => columns.push((entry.name.clone(), entry.comment.clone().unwrap_or_default(), changed, result)),
                Err(error) => failed = failed.or(Some(error)),
            }
            // The next scenario begins from what the cells held.
            for (cell, text) in changing.iter().zip(&held_text) {
                self.invoke_named(cell, "Formula", Put, std::slice::from_ref(text))?;
            }
        }
        if let Some(error) = failed {
            return Err(error);
        }
        let sheets = self.object_of(&book, "Sheets", &[])?;
        let AutoValue::Object(made) = self.invoke_named(&sheets, "Add", Method, &[AutoValue::Object(sheet.clone())])? else { return Err(busy()) };
        for number in 1..1000 {
            let name = if number == 1 { "Scenario Summary".to_owned() } else { format!("Scenario Summary {number}") };
            if self.invoke_named(&made, "Name", Put, &[AutoValue::text(&name)]).is_ok() {
                break;
            }
        }
        let put = |row: u32, column: u32, value: &AutoValue| -> Result<ObjectRef, AutoError> {
            let cell = self.object_of(&made, "Range", &[AutoValue::text(&calc_doc::look::a1(row + 1, column + 1))])?;
            self.invoke_named(&cell, "Value2", Put, std::slice::from_ref(value))?;
            Ok(cell)
        };
        let bold = |cell: ObjectRef| -> Result<(), AutoError> {
            self.invoke_named(&self.object_of(&cell, "Font", &[])?, "Bold", Put, &[AutoValue::Bool(true)]).map(|_| ())
        };
        bold(put(1, 1, &AutoValue::text("Scenario Summary"))?)?;
        bold(put(4, 1, &AutoValue::text("Changing Cells:"))?)?;
        let first_result = 5 + changing.len() as u32;
        if !results.is_empty() {
            bold(put(first_result, 1, &AutoValue::text("Result Cells:"))?)?;
        }
        for (at, cell) in changing.iter().enumerate() {
            put(5 + at as u32, 2, &label(cell)?)?;
        }
        for (at, cell) in results.iter().enumerate() {
            put(first_result + 1 + at as u32, 2, &label(cell)?)?;
        }
        for (at, (name, comment, changed, result)) in columns.iter().enumerate() {
            let column = 3 + at as u32;
            bold(put(2, column, &AutoValue::text(name))?)?;
            if !comment.is_empty() {
                put(3, column, &AutoValue::text(comment))?;
            }
            for (row, value) in changed.iter().enumerate() {
                let cell = put(5 + row as u32, column, value)?;
                if at > 0 && held[at - 1].inputs.iter().any(|input| input.at == places[row]) {
                    self.invoke_named(&self.object_of(&cell, "Interior", &[])?, "Color", Put, &[AutoValue::I4(0x00C0_C0C0)])?;
                }
            }
            for (row, value) in result.iter().enumerate() {
                put(first_result + 1 + row as u32, column, value)?;
            }
        }
        let notes = first_result + if results.is_empty() { 0 } else { 1 + results.len() as u32 };
        for (at, words) in [
            "Notes:  Current Values column represents values of changing cells at",
            "time Scenario Summary Report was created.  Changing cells for each",
            "scenario are highlighted in gray.",
        ].into_iter().enumerate() {
            put(notes + at as u32, 1, &AutoValue::text(words))?;
        }
        Ok(AutoValue::Bool(true))
    }

    fn object_of(&self, target: &ObjectRef, member: &str, args: &[AutoValue]) -> Result<ObjectRef, AutoError> {
        match self.invoke_named(target, member, Get, args)? {
            AutoValue::Object(object) => Ok(object),
            _ => Err(busy()),
        }
    }

    /// The comment of a scenario that is given none, as Excel writes it.
    fn made_by(&self, user: &str) -> Result<Option<String>, AutoError> {
        let Some(now) = self.host.local_time() else { return Ok(None) };
        let mut date = None;
        self.with_target(&self.application(), |access, _| {
            if let Access::Session(session, _) = access {
                let environment = session.host().entry_environment();
                date = environment.profile.and_then(|profile| {
                    // The month comes first in every region (compared under en-ZA).
                    let pattern = "m/d/yyyy";
                    calc_func::cell_text(&profile, calc_func::locale::DateSystem::System1900, &calc_value::CalcValue::number(now.trunc()), pattern).ok()
                });
            }
            Ok(AutoValue::Empty)
        })?;
        Ok(date.map(|date| format!("Created by {user} on {date}")))
    }

    fn scenario_object(target: &ObjectRef, name: String) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, "Scenario", ReportItem::Scenario(name)))
    }

    fn scenarios_held(&self, target: &ObjectRef) -> Result<WorksheetScenarios, AutoError> {
        self.read_host(target, |session, sheet, _| Ok(session.host().model().definitions().scenarios(sheet).cloned().unwrap_or_default()))
    }

    /// The scenario that `target` is, and its place among those of the sheet.
    fn scenario(&self, target: &ObjectRef) -> Result<(usize, WorksheetScenario), AutoError> {
        let ObjectKey::Report { item: ReportItem::Scenario(name), .. } = &target.key else { return Err(geometry::type_mismatch()) };
        self.scenarios_held(target)?.entries.into_iter().enumerate().find(|(_, entry)| entry.name == *name)
            .ok_or_else(|| AutoError::excel(424, "Object required"))
    }

    fn change_scenarios(
        &self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut Vec<WorksheetScenario>) -> Result<(), AutoError>,
    ) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        // A new one is allowed, and one that isn't locked may change and go (Excel 16.0.20729).
        let open = call.member.name == "Add" || self.scenario(target).is_ok_and(|(_, held)| !held.locked);
        self.drawing_edits(call, |session| {
            if !open && session.host().held_protection(sheet).is_some_and(|held| held.scenarios && !held.user_interface_only) {
                return Err(AutoError::excel(1004, match call.member.invoke {
                    Put => format!("Unable to set the {} property of the Scenario class", call.member.name),
                    _ => format!("{} method of Scenario class failed", call.member.name),
                }));
            }
            let mut records = session.host().model().definitions().scenarios(sheet).cloned().unwrap_or_default();
            change(&mut records.entries)?;
            Ok(vec![CellEdit::Scenarios { sheet, records: (records.unread > 0 || !records.entries.is_empty()).then_some(records) }])
        })
    }

    /// The cells of a range with the values stated for them, or else with what they hold now.
    fn scenario_inputs(&self, target: &ObjectRef, cells: &AutoValue, values: &AutoValue) -> Result<Vec<ScenarioInput>, AutoError> {
        let AutoValue::Object(sheet) = self.invoke_named(target, "Parent", Get, &[])? else { return Err(busy()) };
        let range = match cells {
            AutoValue::Object(range) => range.clone(),
            // An address as A1 is refused (Excel 16.0.20729).
            _ => return Err(AutoError::excel(1004, "There's a problem with this formula.")),
        };
        // A cell with a formula cannot change (Excel 16.0.20729).
        if !matches!(self.invoke_named(&range, "HasFormula", Get, &[])?, AutoValue::Bool(false)) {
            return Err(refused("Add"));
        }
        let (_, own, _) = Self::report_key(target)?;
        let (_, areas) = self.spark_areas(&range)?;
        let mut at = Vec::new();
        for area in areas {
            if area.sheet() != own || at.len() as u64 + u64::from(area.row_count()) * u64::from(area.column_count()) > MOST {
                return Err(refused("Add"));
            }
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    at.push(CellKey::new(own, row, column).map_err(|_| refused("Add"))?);
                }
            }
        }
        let stated = match values {
            AutoValue::Missing => None,
            AutoValue::Array(array) => Some(array.values.iter().map(typed).collect::<Result<Vec<_>, _>>()?),
            AutoValue::Object(range) => match self.invoke_named(range, "Value2", Get, &[])? {
                AutoValue::Array(array) => Some(array.values.iter().map(typed).collect::<Result<Vec<_>, _>>()?),
                one => Some(vec![typed(&one)?]),
            },
            // One value that is no array is refused, also for one cell (Excel 16.0.20729).
            _ => return Err(refused("Add")),
        };
        // Too few values are taken (Excel 16.0.20729): the other cells keep what they hold.
        if stated.as_ref().is_some_and(|stated| stated.len() > at.len()) {
            return Err(refused("Add"));
        }
        at.into_iter().enumerate().map(|(index, at)| {
            let value = match &stated {
                Some(stated) if index < stated.len() => stated[index].clone(),
                _ => {
                    let address = AutoValue::text(&changing_cells(&[ScenarioInput {
                        at, value: ExcelText::from_utf16_code_units(Vec::new()), number_format: 0, deleted: false, undone: false,
                    }]));
                    let AutoValue::Object(cell) = self.invoke_named(&sheet, "Range", Get, &[address])? else { return Err(busy()) };
                    typed(&self.invoke_named(&cell, "Formula", Get, &[])?)?
                }
            };
            Ok(ScenarioInput { at, value, number_format: 0, deleted: false, undone: false })
        }).collect()
    }
}

/// The address of the cells, neighbours in a row or column together.
fn changing_cells(inputs: &[ScenarioInput]) -> String {
    let mut areas: Vec<((u32, u32), (u32, u32))> = Vec::new();
    for input in inputs {
        let at = (input.at.row(), input.at.column());
        match areas.last_mut() {
            Some((from, to)) if from.1 == to.1 && at == (to.0 + 1, to.1) || from.0 == to.0 && at == (to.0, to.1 + 1) => *to = at,
            _ => areas.push((at, at)),
        }
    }
    let name = |(row, column): (u32, u32)| calc_doc::look::a1(row, column);
    areas.into_iter().map(|(from, to)| if from == to { name(from) } else { format!("{}:{}", name(from), name(to)) }).collect::<Vec<_>>().join(",")
}
