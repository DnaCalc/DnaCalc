//! IMPORTCSV and IMPORTTEXT as the catalogue holds them: what Excel gives when the file cannot be
//! read, for a host with no [`crate::ImportRoute`]. A host with a route binds these names to
//! [`crate::ImportFunction`] instead; the rules and their measurements are in [`crate::import`].
//! Both routes read the arguments by the same rule ([`crate::import::typed`]): its answer, or
//! #VALUE! for the file.

use super::kit::{cell_at, fail};
use crate::kernel::{Site, Step};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};
use crate::call::EvalServices;
use crate::ImportKind;

use calc_catalogue::ported::importing::{CODE, ENTRIES as DECLARATIONS};

fn no_route(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    kind: ImportKind,
) -> Step<CalcValue> {
    let mut read = arguments.to_vec();
    // IMPORTTEXT's delimiter reaches the call whole, an array of widths as one argument; a cell
    // it names gives its value, as the routed call reads it.
    if kind == ImportKind::Text
        && let Some(CoreRef::Reference(reference)) = arguments.get(1).map(CalcValue::core_ref)
        && matches!(reference.areas(), [area] if area.cell_count() == 1)
    {
        read[1] = cell_at(site, arguments, 1, services, 0)?;
    }
    match crate::import::typed(kind, &read) {
        Err(answer) => Ok(answer),
        Ok(_) => fail(WorksheetErrorCode::Value),
    }
}

ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 importcsv_fn |s, a, sv| { no_route(s, a, sv, ImportKind::Csv) }
    2 importtext_fn |s, a, sv| { no_route(s, a, sv, ImportKind::Text) }
}
