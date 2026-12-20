//! IMPORTCSV and IMPORTTEXT as the catalogue holds them: what Excel gives when the file cannot be
//! read, for a host with no [`crate::ImportRoute`]. A host with a route binds these names to
//! [`crate::ImportFunction`] instead; the rules and their measurements are in [`crate::import`].
//! Both routes read and check the arguments by the same rule ([`crate::import::without_file`]):
//! the answer they decide, or #VALUE! for the file.

use super::kit::grid;
use crate::call::EvalServices;
use crate::kernel::{Exit, Site, Step};
use crate::value::{ArrayShape, CalcArray, CalcValue, CoreRef, WorksheetErrorCode};
use crate::ImportKind;

use calc_catalogue::ported::importing::{CODE, ENTRIES as DECLARATIONS};

fn no_route(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    kind: ImportKind,
) -> Step<CalcValue> {
    let mut read = arguments.to_vec();
    // IMPORTTEXT's delimiter reaches the call whole, an array of widths as one argument; a range
    // it names gives its values, as the routed call reads them, and a reference that cannot be
    // read so (several areas) is #VALUE! in its place.
    if kind == ImportKind::Text
        && matches!(arguments.get(1).map(CalcValue::core_ref), Some(CoreRef::Reference(_)))
    {
        read[1] = match grid(site, arguments, 1, services) {
            Ok(cells) if cells.rows == 1 && cells.cols == 1 => {
                cells.cells.into_iter().next().expect("one cell")
            }
            Ok(cells) => CalcArray::new(ArrayShape { rows: cells.rows, cols: cells.cols }, cells.cells)
                .map_or_else(|| CalcValue::error(WorksheetErrorCode::Value), CalcValue::array),
            Err(Exit::Error(code)) => CalcValue::error(code),
            Err(fault) => return Err(fault),
        };
    }
    crate::import::without_file(site, kind, &read)
}

ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 importcsv_fn |s, a, sv| { no_route(s, a, sv, ImportKind::Csv) }
    2 importtext_fn |s, a, sv| { no_route(s, a, sv, ImportKind::Text) }
}
