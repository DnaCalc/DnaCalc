//! Copy, paste and duplicate for the charts, pictures and shapes of a worksheet, as one edit.
use crate::shapes::CopiedShape;
use crate::{CellEdit, HostSession, HostState, ShapeChange, chart, shapes};
use calc_doc_model::{AxisEdit, Chart, ChartAnchor, SheetName};
use calc_value::{CellKey, SheetId};

/// How far beside its source a copy lands on the same sheet when no cell says where, in points.
const BESIDE: f64 = 12.0;

/// Drawing objects as they were when they were copied: a later change to them, or their removal, leaves the copy.
#[derive(Clone, Debug)]
pub struct ObjectCopy {
    sheet: SheetId,
    objects: Vec<Copied>,
    /// What the references of the copied charts read by: the row and column edits until then, and the sheets' names.
    basis: Basis,
}

type Basis = (Vec<AxisEdit>, Vec<(SheetId, SheetName)>);

fn basis(host: &HostState) -> Basis {
    (host.axis_edits.clone(), host.model().sheets().iter().map(|sheet| (sheet.id(), sheet.name().clone())).collect())
}

#[derive(Clone, Debug)]
enum Copied {
    /// `source` is the part of the chart it was copied from.
    Chart { source: String, chart: Box<Chart>, place: [f64; 4] },
    Shape(CopiedShape),
}

impl Copied {
    fn place(&self) -> [f64; 4] {
        match self {
            Copied::Chart { place, .. } => *place,
            Copied::Shape(shape) => shape.place(),
        }
    }
}

impl ObjectCopy {
    /// How many objects were copied.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Whether nothing was copied.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

/// The chart `source` once more on `sheet`: its own part, and the next free name when it had a default one.
fn chart_copy(host: &HostState, sheet: SheetId, source: &Chart, [left, top, width, height]: [f64; 4]) -> Result<Vec<CellEdit>, String> {
    chart::editable(host, sheet, &|reason| reason.to_owned())?;
    let definitions = host.model().definitions();
    let reserved: Vec<String> = definitions.all_charts().flat_map(|(_, held)| held.iter().map(|chart| chart.part.clone())).collect();
    let mut charts = definitions.charts(sheet).to_vec();
    let mut copy = source.clone();
    copy.part = host.loaded().available_part_name("charts/dnaChart", "xml", &reserved);
    copy.anchor = ChartAnchor::TwoCell {
        from: host.point_at(sheet, left, top),
        to: host.point_at(sheet, left + width, top + height),
    };
    let numbered = source.name.rsplit_once(' ').is_some_and(|(base, number)| base == "Chart" && number.parse::<u32>().is_ok());
    if copy.drawing_id.is_some() {
        let id = host.next_drawing_id(sheet);
        copy.drawing_id = Some(id);
        if numbered {
            copy.name = format!("Chart {}", id - 1);
        }
    } else if numbered {
        copy.name = (1..).map(|number| format!("Chart {number}"))
            .find(|name| !charts.iter().any(|chart| chart.name == *name)).expect("a free number");
    }
    // The page names an object by its name, so a name that is taken gets a number.
    let shapes = host.shapes(sheet);
    let taken = |name: &str| charts.iter().any(|chart| chart.name == name) || shapes.iter().any(|shape| shape.name == name);
    if taken(&copy.name) {
        copy.name = (2..).map(|number| format!("{} {number}", copy.name)).find(|name| !taken(name)).expect("a free name");
    }
    charts.push(copy);
    host.loaded().check_chart_set_on(sheet, &charts, false).map_err(|error| error.to_string())?;
    Ok(vec![CellEdit::Charts { sheet, charts }])
}

/// The step to the first free place at least `least` steps beside the copied objects moved by `(dx, dy)`, so that a second
/// copy does not cover the first.
fn beside(host: &HostState, sheet: SheetId, copy: &ObjectCopy, (dx, dy): (f64, f64), least: usize) -> (f64, f64) {
    let definitions = host.model().definitions();
    let charts = definitions.charts(sheet).iter().map(|chart| host.frame_rectangle(sheet, chart));
    let shapes = host.shapes(sheet).iter().filter_map(|shape| Some(CopiedShape::take(host, sheet, shape.id).ok()?.place()));
    let corners: Vec<(f64, f64)> = charts.map(|(left, top, ..)| (left, top)).chain(shapes.map(|[left, top, ..]| (left, top))).collect();
    let taken = |step: f64| copy.objects.iter().any(|object| {
        let [left, top, ..] = object.place();
        corners.iter().any(|corner| (corner.0 - left - dx - step).abs() < 1.0 && (corner.1 - top - dy - step).abs() < 1.0)
    });
    let step = (least..=corners.len() + least).map(|count| BESIDE * count as f64).find(|step| !taken(*step)).unwrap_or(BESIDE);
    (dx + step, dy + step)
}

impl HostSession {
    /// Copy the objects of these names, all of them or none.
    pub fn copy_objects(&self, sheet: SheetId, names: &[String]) -> Result<ObjectCopy, String> {
        let host = self.host();
        let definitions = host.model().definitions();
        if names.is_empty() {
            return Err("Select an object first.".into());
        }
        let mut objects = Vec::new();
        for name in names {
            if let Some(held) = crate::chart_design::named(host, sheet, name) {
                if chart::is_chart_sheet(host, sheet) {
                    return Err("Copy the chart sheet and not its chart.".into());
                }
                let (left, top, width, height) = host.frame_rectangle(sheet, held);
                let chart = Box::new(chart::own_copy(host, sheet, held));
                objects.push(Copied::Chart { source: held.part.clone(), chart, place: [left, top, width, height] });
            } else if definitions.controls(sheet).iter().any(|control| control.name == *name) {
                return Err("A form control cannot be copied yet (dc-sei2d).".into());
            } else {
                let id = crate::drawing_edit::shape_named(host, sheet, name)?.id;
                objects.push(Copied::Shape(CopiedShape::take(host, sheet, id)?));
            }
        }
        // The copies lie over one another as their sources do.
        let above = |object: &Copied| match object {
            Copied::Chart { source, .. } => (1, definitions.charts(sheet).iter().position(|held| held.part == *source)),
            Copied::Shape(shape) => (0, host.shapes(sheet).iter().position(|held| held.name == shape.name())),
        };
        objects.sort_by_key(above);
        Ok(ObjectCopy { sheet, objects, basis: basis(host) })
    }

    /// Plan the copies on `sheet`: the top left corner of all of them at the cell `at`, or without one where they were
    /// copied, on the same sheet a little beside it.
    pub fn prepare_paste_objects(&self, copy: &ObjectCopy, sheet: SheetId, at: Option<CellKey>) -> Result<Vec<CellEdit>, String> {
        let host = self.host();
        if host.model().sheet_by_id(sheet).is_none_or(|entry| entry.kind() != calc_doc_model::SheetKind::Worksheet) {
            return Err("Paste objects on a worksheet.".into());
        }
        let corner = |side: usize| copy.objects.iter().map(|object| object.place()[side]).fold(f64::INFINITY, f64::min);
        let (dx, dy) = match at {
            Some(cell) if cell.sheet() == sheet => {
                let to = (host.column_left(sheet, cell.column() - 1) - corner(0), host.row_top(sheet, cell.row() - 1) - corner(1));
                beside(host, sheet, copy, to, 0)
            }
            Some(_) => return Err("Select a cell of the worksheet.".into()),
            None if sheet == copy.sheet => beside(host, sheet, copy, (0.0, 0.0), 1),
            None => (0.0, 0.0),
        };
        let moved = |[left, top, width, height]: [f64; 4]| [(left + dx).max(0.0), (top + dy).max(0.0), width, height];
        let definitions = host.model().definitions();
        let same_basis = basis(host) == copy.basis;
        let mut shapes = Vec::new();
        let mut steps = Vec::new();
        for object in &copy.objects {
            match object {
                Copied::Shape(shape) => {
                    shapes.push((if sheet == copy.sheet { shape.clone() } else { shape.elsewhere(self.host(), copy.sheet)? }, moved(shape.place()).map(crate::Points::new)));
                }
                Copied::Chart { source, chart, place } => {
                    // Its cells have moved, or their sheet has another name: the chart itself knows where they are.
                    let now = || definitions.all_charts()
                        .find_map(|(on, held)| Some((on, held.iter().find(|held| held.part == *source)?)));
                    let chart = if same_basis { (**chart).clone() } else {
                        let (on, held) = now().ok_or("The worksheet's cells have moved since the chart was copied. Copy it again.")?;
                        chart::own_copy(host, on, held)
                    };
                    steps.push(Step::Chart(chart, moved(*place)));
                }
            }
        }
        if !shapes.is_empty() {
            steps.insert(0, Step::Shapes(shapes));
        }
        self.prepare_steps(steps, |host, step| match step {
            Step::Chart(chart, place) => chart_copy(host, sheet, &chart, place),
            Step::Shapes(copies) => shapes::prepare(host, sheet, host.revision().get(), ShapeChange::Paste { copies }),
        })
    }
}

enum Step {
    Chart(Chart, [f64; 4]),
    Shapes(Vec<(CopiedShape, [crate::Points; 4])>),
}

/// Where Move Chart puts a chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartDestination {
    /// On a chart sheet of its own with this name, before the sheet the chart is on.
    NewSheet(String),
    /// As an object on that worksheet.
    Object(SheetId),
}

impl HostSession {
    /// Plan Move Chart for the chart `name` of a worksheet, and tell the sheet it goes to.
    pub fn prepare_move_chart(&self, sheet: SheetId, name: &str, to: &ChartDestination) -> Result<(SheetId, Vec<CellEdit>), String> {
        let host = self.host();
        let held = crate::chart_design::named(host, sheet, name).ok_or("Select one chart.")?;
        if chart::is_chart_sheet(host, sheet) {
            let change = |change| {
                self.prepare_workbook_command(crate::WorkbookCommand::Sheet { sheet: Some(sheet), change }).map_err(|error| error.to_string())
            };
            return match to {
                // The chart sheet takes the new name.
                ChartDestination::NewSheet(name) => Ok((sheet, change(crate::SheetChange::Rename { name: name.clone() })?)),
                ChartDestination::Object(to) => {
                    self.worksheet(*to)?;
                    let mut edits = chart::prepare_move(host, sheet, host.revision().get(), &held.part, *to, crate::automation::OBJECT_PLACE)?;
                    // The chart sheet goes once its chart is an object.
                    edits.extend(change(crate::SheetChange::Remove)?);
                    Ok((*to, edits))
                }
            };
        }
        chart::editable(host, sheet, &|reason| reason.to_owned())?;
        let (left, top, width, height) = host.frame_rectangle(sheet, held);
        let moved = |host: &HostState, to| {
            chart::prepare_move(host, sheet, host.revision().get(), &held.part, to, [left, top, width, height])
        };
        match to {
            ChartDestination::Object(to) if *to == sheet => Ok((sheet, Vec::new())),
            ChartDestination::Object(to) => {
                self.worksheet(*to)?;
                Ok((*to, moved(host, *to)?))
            }
            ChartDestination::NewSheet(name) => {
                let (id, insert, staged) = self.with_new_chart_sheet(sheet, name)?;
                let mut edits = vec![insert];
                edits.extend(moved(&staged, id)?);
                Ok((id, edits))
            }
        }
    }

    /// Plan F11: a chart of the cells `selected` on a chart sheet of its own, before their sheet, with that sheet's name.
    pub fn prepare_new_chart_sheet(&self, selected: calc_value::GridArea, kind: &str) -> Result<(SheetId, String, Vec<CellEdit>), String> {
        let sheet = selected.sheet();
        let title = self.next_chart_sheet_name();
        let (id, insert, host) = self.with_new_chart_sheet(sheet, &title)?;
        let create = chart::prepare_insert(&host, selected, kind, selected, None)?;
        let model = self.for_staged_edits(host.model().clone()).preview_edits(&create).map_err(|error| error.to_string())?;
        let staged = self.for_staged_edits(model);
        let host = staged.host();
        let chart = host.model().definitions().charts(sheet).last().ok_or("The chart was not made.")?;
        let (left, top, width, height) = host.frame_rectangle(sheet, chart);
        let mut edits = vec![insert];
        edits.extend(chart::prepare_move(host, sheet, host.revision().get(), &chart.part, id, [left, top, width, height])?);
        // The chart never lies on the worksheet.
        edits.retain(|edit| !matches!(edit, CellEdit::Charts { sheet: on, .. } if *on == sheet));
        Ok((id, title, edits))
    }

    fn worksheet(&self, sheet: SheetId) -> Result<(), String> {
        let entry = self.host().model().sheet_by_id(sheet);
        entry.is_some_and(|entry| entry.kind() == calc_doc_model::SheetKind::Worksheet).then_some(())
            .ok_or_else(|| "Choose a worksheet of this workbook.".into())
    }

    /// The insertion of a chart sheet before `sheet`, and the workbook with it.
    fn with_new_chart_sheet(&self, sheet: SheetId, name: &str) -> Result<(SheetId, CellEdit, HostState), String> {
        let change = crate::SheetChange::AddChart { name: name.to_owned() };
        let (id, insert) = self.prepare_sheet_insert(change, name.to_owned(), Some(sheet)).map_err(|error| error.to_string())?;
        let (staged, _) = crate::command::with_inserted_sheet(self.host(), &insert).map_err(|error| error.to_string())?;
        Ok((id, insert, staged))
    }

    /// The name Excel gives the next chart sheet: `Chart` and the first free number.
    pub fn next_chart_sheet_name(&self) -> String {
        crate::automation::new_chart_sheet_name(self.host().model())
    }
}
