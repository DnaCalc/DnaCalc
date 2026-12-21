//! The seven CUBE functions as the catalogue holds them. The model and the measured rules are in
//! [`crate::cube`]; this file reads the arguments and shapes the results.

use super::kit::{fail, grid};
use crate::call::EvalServices;
use crate::coerce;
use crate::cube::{CubeFailure, CubeLookup, CubeMember, CubeModel};
use crate::kernel::{Exit, Site, Step};
use crate::value::{CalcValue, CoreRef, CubeValue, ExcelText, WorksheetErrorCode};
use std::sync::Arc;

use calc_catalogue::ported::cube_functions::{CODE, ENTRIES as DECLARATIONS};

fn failed<T>(site: &Site<'_>, failure: CubeFailure) -> Step<T> {
    match failure {
        CubeFailure::Error(code) => Err(Exit::Error(code)),
        CubeFailure::NotModelled => Err(site.not_modelled(None)),
        CubeFailure::CrossTableNotModelled => Err(Exit::Fault(crate::FunctionFault::NotHeld {
            id: site.id(),
            owner: "dc-8wp.19",
        })),
    }
}

/// Argument `index` as its cells: one value, or every cell of an array or range.
fn cells(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<Vec<CalcValue>> {
    Ok(grid(site, arguments, index, services)?.cells)
}

fn single(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    let held = cells(site, arguments, index, services)?;
    Ok(held.into_iter().next().unwrap_or_else(CalcValue::empty))
}

/// Resolve a workbook connection to the local cube or a typed refusal.
fn model(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<Arc<CubeModel>> {
    let connection = single(site, arguments, 0, services)?;
    if let CoreRef::Error(code) = connection.core_ref() {
        return fail(code);
    }
    let CoreRef::Text(name) = connection.core_ref() else {
        return fail(WorksheetErrorCode::NA);
    };
    let facts = services.host().and_then(|host| host.workbook_facts());
    match facts.map(|facts| facts.cube_model(&name.to_string_lossy())) {
        Some(CubeLookup::Model(model)) => Ok(model),
        Some(CubeLookup::NotReadable) => Err(site.not_modelled(Some(0))),
        Some(CubeLookup::ServerOlap) => Err(Exit::Fault(crate::FunctionFault::NotHeld {
            id: site.id(),
            owner: "dc-8wp.21",
        })),
        Some(CubeLookup::NoConnection) | None => fail(WorksheetErrorCode::NA),
    }
}

fn text_value(text: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(text.encode_utf16().collect())
}

/// The caption argument `index` read as text, as the worksheet reads any text argument: a number
/// as its General text, a logical as TRUE or FALSE, a blank as empty text.
fn caption(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<String> {
    let value = single(site, arguments, index, services)?;
    let units = site.argument(index, coerce::text(&value))?;
    Ok(String::from_utf16_lossy(&units))
}

fn held_value(model: &CubeModel, tuples: &[Vec<CubeMember>], set: bool) -> CubeValue {
    CubeValue {
        connection: model.connection.clone(),
        tuples: tuples
            .iter()
            .map(|tuple| {
                tuple
                    .iter()
                    .map(|member| model.unique_name(member))
                    .collect()
            })
            .collect(),
        set,
    }
}

fn given(arguments: &[CalcValue], index: usize) -> bool {
    arguments
        .get(index)
        .is_some_and(|value| !value.is_missing())
}

fn is_single(value: &CalcValue) -> bool {
    match value.core_ref() {
        CoreRef::Reference(reference) => matches!(reference.areas(), [area] if area.cell_count() == 1),
        CoreRef::Array(array) => array.shape().rows == 1 && array.shape().cols == 1,
        _ => true,
    }
}

/// What Excel reads before it looks up the connection: the connection's own error, then every
/// later argument left to right. An argument the function runs once per cell of (every one but the
/// member or set expression of CUBEMEMBER, CUBEVALUE and CUBESET) is read as one value: what is no
/// one value there, a union or a LAMBDA, is #VALUE!, an error given is the result, and the numeric
/// argument `numeric` (a rank, a KPI property, a sort order) reads text as the worksheet reads a
/// number. A member or set expression keeps a reference (of any size) or a LAMBDA for later, and
/// only an error given there as one value is the result.
///
/// Excel (sweep280 lookup r12 and r14, cfr2 fx-fn-9zd-2), connection "bad", M1 and D4 holding
/// #DIV/0!: per cell, a LAMBDA is #VALUE!
/// (`=CUBEMEMBER("bad","m",LAMBDA(x,x))`, `=CUBESET("bad","s",LAMBDA(x,x),1,M1)`,
/// `=CUBERANKEDMEMBER("bad",LAMBDA(x,x),1,#DIV/0!)`, `=CUBEKPIMEMBER("bad",LAMBDA(x,x),1,#DIV/0!)`,
/// `=CUBEMEMBERPROPERTY("bad",LAMBDA(x,x),#DIV/0!)`) and so is a union
/// (`=CUBESET("bad","s",(G4,G5),#DIV/0!)`, `=CUBEKPIMEMBER("bad","k",(G4,G5),#NUM!)`,
/// `=CUBESET("bad",(G4,G5),(G4,G5))`); in a member or set expression they pass
/// (`=CUBEMEMBER("bad",LAMBDA(x,x),M1)` #DIV/0!, `=CUBEVALUE("bad","m",LAMBDA(x,x))`,
/// `=CUBESET("bad",LAMBDA(x,x))`, `=CUBEMEMBER("bad",D4,"c")`, `=CUBEVALUE("bad",D1:D2)` and
/// `=CUBEMEMBER("bad",(D4,D5))` #N/A). Errors given: `=CUBEMEMBER("bad",#DIV/0!,"c")`,
/// `=CUBEVALUE("bad",1,#DIV/0!)`, `=CUBEKPIMEMBER("bad","k","200%",#DIV/0!)` and
/// `=CUBESET("bad","s","c","100%",#DIV/0!)` are #DIV/0!, `=CUBEMEMBER("bad",D4:D5,#NAME?)` #NAME?;
/// a range of several cells read per cell is lifted before this, one call per cell
/// (`=CUBERANKEDMEMBER("bad",D1:D2,"bad",#DIV/0!)` #VALUE! in each).
fn before_connection(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    numeric: Option<usize>,
) -> Step<()> {
    let connection = single(site, arguments, 0, services)?;
    if let CoreRef::Error(code) = connection.core_ref() {
        return fail(code);
    }
    let declaration = calc_catalogue::declaration(site.id()).expect("a CUBE function is declared");
    for index in 1..arguments.len() {
        if !given(arguments, index) {
            continue;
        }
        let argument = &arguments[index];
        let per_cell = declaration.parameter(index).is_some_and(|parameter| parameter.kernel_lifts);
        let held = argument.as_reference().is_some() || argument.callable_value().is_some();
        if !per_cell && held {
            // A member or set expression keeps a reference or a LAMBDA: read after the connection.
            continue;
        }
        let union = argument.as_reference().is_some_and(|reference| reference.area_count() > 1);
        if per_cell && (union || argument.callable_value().is_some()) {
            return fail(WorksheetErrorCode::Value);
        }
        if !is_single(argument) {
            continue;
        }
        let value = single(site, arguments, index, services)?;
        if let CoreRef::Error(code) = value.core_ref() {
            return fail(code);
        }
        if Some(index) == numeric && matches!(value.core_ref(), CoreRef::Text(_)) {
            site.whole_number_argument(index, &value)?;
        }
    }
    Ok(())
}

/// The numeric argument `index` (a rank or a sort order) as a whole number, truncated: text as the
/// worksheet reads it, a blank 0, Excel's overflow number the most negative whole number.
fn whole_argument(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<f64> {
    let value = single(site, arguments, index, services)?;
    match value.core_ref() {
        CoreRef::Empty | CoreRef::Missing => Ok(0.0),
        _ if value.callable_value().is_some() => fail(WorksheetErrorCode::Value),
        CoreRef::Array(_) | CoreRef::Reference(_) => fail(WorksheetErrorCode::Value),
        _ => Ok(site.whole_number_argument(index, &value)?.trunc()),
    }
}

fn cubemember(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    before_connection(site, a, sv, None)?;
    let model = model(site, a, sv)?;
    let mut tuple: Vec<CubeMember> = Vec::new();
    for cell in cells(site, a, 1, sv)? {
        let members = match (cell.cube_value(), cell.core_ref()) {
            (Some(held), _) => model
                .held(held)
                .or_else(|failure| failed(site, failure))?
                .into_iter()
                .flatten()
                .collect(),
            (None, CoreRef::Text(text)) => vec![
                model
                    .member(&text.to_string_lossy())
                    .or_else(|failure| failed(site, failure))?,
            ],
            (None, CoreRef::Error(code)) => return fail(code),
            _ => return fail(WorksheetErrorCode::NA),
        };
        for member in members {
            if tuple
                .iter()
                .any(|held| CubeModel::same_hierarchy(held, &member))
            {
                return fail(WorksheetErrorCode::NA);
            }
            tuple.push(member);
        }
    }
    let shown = if given(a, 2) {
        caption(site, a, 2, sv)?
    } else {
        tuple
            .last()
            .map(|member| model.caption(member))
            .unwrap_or_default()
    };
    let held = held_value(&model, &[tuple], false);
    Ok(CalcValue::cube(text_value(&shown), held))
}

/// One CUBEVALUE argument: `None` for what Excel passes over (a blank or a logical), else its
/// alternative tuples. An error is the result, as it is in every other place of every CUBE
/// function: a cell of a member or set expression read after the connection (CUBEMEMBER's,
/// CUBESET's, a range or array of them) gives its error too, and only what is no member (a
/// number, a blank) is #N/A. Before the connection an error held in a referenced cell waits, so
/// over an unknown connection it is #N/A (`=CUBEMEMBER("bad",D4,"c")` with D4 #DIV/0!).
fn value_argument(
    site: &Site<'_>,
    model: &CubeModel,
    cell: &CalcValue,
) -> Step<Option<Vec<Vec<CubeMember>>>> {
    if let Some(held) = cell.cube_value() {
        return model
            .held(held)
            .map(Some)
            .or_else(|failure| failed(site, failure));
    }
    match cell.core_ref() {
        CoreRef::Text(text) => match model.member(&text.to_string_lossy()) {
            Ok(member) => Ok(Some(vec![vec![member]])),
            Err(failure) => failed(site, failure),
        },
        CoreRef::Number(_) => fail(WorksheetErrorCode::NA),
        CoreRef::Error(code) => fail(code),
        _ => Ok(None),
    }
}

fn cubevalue(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    before_connection(site, a, sv, None)?;
    let model = model(site, a, sv)?;
    let mut filters = Vec::new();
    for index in 1..a.len() {
        let held = grid(site, a, index, sv)?;
        if held.rows * held.cols > 1 {
            // A range of more than one cell is a tuple only for CUBEMEMBER.
            return fail(WorksheetErrorCode::Value);
        }
        for cell in held.cells {
            if let Some(tuples) = value_argument(site, &model, &cell)? {
                filters.push(tuples);
            }
        }
    }
    model
        .value_over(&filters)
        .or_else(|failure| failed(site, failure))
}

fn cubeset(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    before_connection(site, a, sv, Some(3))?;
    let model = model(site, a, sv)?;
    let mut tuples = Vec::new();
    for cell in cells(site, a, 1, sv)? {
        match (cell.cube_value(), cell.core_ref()) {
            (Some(held), _) => {
                tuples.extend(model.held(held).or_else(|failure| failed(site, failure))?);
            }
            (None, CoreRef::Text(text)) => tuples.extend(
                model
                    .set(&text.to_string_lossy())
                    .or_else(|failure| failed(site, failure))?,
            ),
            (None, CoreRef::Error(code)) => return fail(code),
            _ => return fail(WorksheetErrorCode::NA),
        }
    }
    let order = if given(a, 3) {
        whole_argument(site, a, 3, sv)?.clamp(i64::MIN as f64, i64::MAX as f64) as i64
    } else {
        0
    };
    let sort_by = if given(a, 4) {
        let value = single(site, a, 4, sv)?;
        match (value.cube_value(), value.core_ref()) {
            (Some(held), _) => held.tuples.first().and_then(|tuple| tuple.first()).cloned(),
            (None, CoreRef::Text(text)) => Some(text.to_string_lossy()),
            _ => None,
        }
    } else {
        None
    };
    let ordered = model
        .ordered(tuples, order, sort_by.as_deref())
        .or_else(|failure| failed(site, failure))?;
    let shown = if given(a, 2) {
        caption(site, a, 2, sv)?
    } else {
        String::new()
    };
    let held = held_value(&model, &ordered, true);
    Ok(CalcValue::cube(text_value(&shown), held))
}

fn cubesetcount(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let value = single(site, a, 0, sv)?;
    if let CoreRef::Error(code) = value.core_ref() {
        return fail(code);
    }
    match value.cube_value() {
        Some(held) if held.set => Ok(CalcValue::number(held.tuples.len() as f64)),
        Some(_) => fail(WorksheetErrorCode::Value),
        None => fail(WorksheetErrorCode::NA),
    }
}

fn cuberankedmember(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    before_connection(site, a, sv, Some(2))?;
    let model = model(site, a, sv)?;
    let set = single(site, a, 1, sv)?;
    let tuples = match (set.cube_value(), set.core_ref()) {
        (Some(held), _) if held.set => model.held(held).or_else(|failure| failed(site, failure))?,
        (None, CoreRef::Text(text)) => model
            .set(&text.to_string_lossy())
            .or_else(|failure| failed(site, failure))?,
        _ => return fail(WorksheetErrorCode::NA),
    };
    let rank = whole_argument(site, a, 2, sv)?;
    if !(rank >= 1.0 && rank <= tuples.len() as f64) {
        return fail(WorksheetErrorCode::NA);
    }
    let tuple = tuples[rank as usize - 1].clone();
    let shown = if given(a, 3) {
        caption(site, a, 3, sv)?
    } else {
        tuple
            .last()
            .map(|member| model.caption(member))
            .unwrap_or_default()
    };
    let held = held_value(&model, &[tuple], false);
    Ok(CalcValue::cube(text_value(&shown), held))
}

/// A member of the workbook's data model has no property CUBEMEMBERPROPERTY reads: every one is
/// #N/A, a column's name, an intrinsic property and an unknown name alike, on a known or unknown
/// member and on a measure (Excel 16.0.20527, calc-host pivot_cube rows 94 and 112 to 119:
/// `=CUBEMEMBERPROPERTY("ThisWorkbookDataModel","[Table1].[Region].&[East]","MEMBER_CAPTION")`,
/// `...,"Region")`, `...,"MEMBER_KEY")`, `...,"NOT_A_PROPERTY")`,
/// `=CUBEMEMBERPROPERTY("ThisWorkbookDataModel","[Measures].[TotalAmount]","MEMBER_CAPTION")`).
/// [`CubeModel`] is only ever the workbook's data model: a server OLAP connection, whose members
/// can carry properties, is refused in [`model`] before this point, as is a connection this host
/// cannot read, so the #N/A below is the data model's answer and never an OLAP cube's.
fn cubememberproperty(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    before_connection(site, a, sv, None)?;
    model(site, a, sv)?;
    fail(WorksheetErrorCode::NA)
}

/// The KPI components CUBEKPIMEMBER can name: 1 xlKPIValue, 2 xlKPIGoal, 3 xlKPIStatus,
/// 4 xlKPITrend, 5 xlKPIWeight and 6 xlKPICurrentTimeMember (Microsoft's CUBEKPIMEMBER page).
const KPI_PROPERTIES: std::ops::RangeInclusive<f64> = 1.0..=6.0;

/// A KPI is the component `kpi_property` of a KPI named `kpi_name`; Microsoft documents #N/A when
/// either is invalid. The property is a number, read as the rank of CUBERANKEDMEMBER is, and one
/// that names no component is #N/A whatever the name. A KPI of a data model belongs to one measure
/// and bears its name, so a KPI name that names no measure of the model is #N/A (Excel 16.0.20527,
/// `=CUBEKPIMEMBER("ThisWorkbookDataModel","KPI1",1)`). Whether a measure carries a KPI is not in
/// [`CubeModel`]: a measure's name with a valid property is refused as not modelled.
fn cubekpimember(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    before_connection(site, a, sv, Some(2))?;
    let model = model(site, a, sv)?;
    let property = whole_argument(site, a, 2, sv)?;
    let name = caption(site, a, 1, sv)?;
    if KPI_PROPERTIES.contains(&property) && model.measure(name.trim()).is_some() {
        return Err(site.not_modelled(Some(1)));
    }
    fail(WorksheetErrorCode::NA)
}

/// The function once per cell of every argument the catalogue declares so.
fn each(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kernel: fn(&Site<'_>, &[CalcValue], &mut EvalServices<'_>) -> Step<CalcValue>,
) -> Step<CalcValue> {
    super::conditional::lift(site.id(), a, sv, |a, sv| Site::finish(kernel(site, a, sv)))
        .map_err(Exit::Fault)
}

ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 cubemember_fn |s, a, sv| { each(s, a, sv, cubemember) }
    2 cubevalue_fn |s, a, sv| { each(s, a, sv, cubevalue) }
    3 cubeset_fn |s, a, sv| { each(s, a, sv, cubeset) }
    4 cubesetcount_fn |s, a, sv| { each(s, a, sv, cubesetcount) }
    5 cuberankedmember_fn |s, a, sv| { each(s, a, sv, cuberankedmember) }
    6 cubememberproperty_fn |s, a, sv| { each(s, a, sv, cubememberproperty) }
    7 cubekpimember_fn |s, a, sv| { each(s, a, sv, cubekpimember) }
}
