//! `Range.CopyFromRecordset`: the records of an ADO or DAO recordset, read with the members both libraries have
//! (`EOF` and `GetRows`), for the workbook object model, which knows no object outside itself (dc-3zb90).
use calc_object_model::{InvokeKind, Member};
use calcvba_com::call::{ComArg, ComCallKind, ComMember};
use calcvba_hal::{HostServices, error::HalResult, traits::ComHal};
use calcvba_runtime::{ObjectRef, VarType, Variant};

/// The rows of a sheet: more records than this cannot be copied.
const MOST_RECORDS: i32 = 1_048_576;

pub(crate) fn is_copy(member: &Member) -> bool {
    member.name == "CopyFromRecordset" && member.invoke == InvokeKind::Method
}

/// The call's arguments with the recordset replaced by its records, as `GetRows` answers them: fields by records, or
/// Empty when none is left. `Err` holds the number and text of the error Excel's VBA gives.
pub(crate) fn with_records(values: &[Variant], names: &[Option<&str>], outside: Option<&dyn HostServices>) -> Result<Vec<Variant>, (i32, String)> {
    let named = |name: &str| names.iter().position(|given| given.is_some_and(|given| given.eq_ignore_ascii_case(name)));
    let place = |index: usize, name: &str| {
        named(name).or_else(|| (index < values.len() && names.get(index).copied().flatten().is_none()).then_some(index))
    };
    let no_recordset = || (430, "Class does not support Automation or does not support expected interface".to_owned());
    let data = place(0, "Data").ok_or((449, "Argument not optional".to_owned()))?;
    let recordset = match values[data].vtype() {
        // Excel's own answers, 16.0.20625.
        VarType::Object => values[data].as_object_ref().ok_or((5, "Invalid procedure call or argument".to_owned()))?,
        _ => return Err((424, "Object required".to_owned())),
    };
    if crate::projection::unwrap_host_document(&recordset).is_some() || crate::projection::unwrap_model_object(&recordset).is_some() {
        return Err(no_recordset());
    }
    let most = match place(1, "MaxRows").map(|at| &values[at]) {
        Some(most) if !matches!(most.vtype(), VarType::Empty | VarType::Error) => {
            let most = calcvba_runtime::coerce::coerce_to(most, VarType::Long).map_err(|_| (13, "Type mismatch".to_owned()))?;
            most.as_i32().expect("Long coercion").min(MOST_RECORDS)
        }
        _ => MOST_RECORDS,
    };
    let services = outside.ok_or_else(no_recordset)?;
    let records = records(services.com(), &recordset, most)
        .map_err(|error| (error.host_error_code.unwrap_or(430), error.to_string()))?;
    let mut values = values.to_vec();
    values[data] = records;
    Ok(values)
}

fn records(com: &dyn ComHal, recordset: &ObjectRef, most: i32) -> HalResult<Variant> {
    let at_end = com.invoke_object(recordset, ComMember::Name("EOF"), ComCallKind::Get, &[])?;
    if most <= 0 || at_end.as_bool() == Some(true) {
        return Ok(Variant::empty());
    }
    com.invoke_object(recordset, ComMember::Name("GetRows"), ComCallKind::Method, &[ComArg::value(&Variant::from_i32(most))])
}
