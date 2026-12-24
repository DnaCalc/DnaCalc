//! Declaration data moved from the existing CalcFunc catalogue.
use super::ContextFacility as Uses;
use super::{ArgumentDemand, FunctionId, Notation, Parameter, WorksheetDeclaration};
use calc_value::CallableArityShape;
/// Stable family code used by the entries in this fragment.
pub const CODE: u16 = 320;

/// Stable ID for `PERCENTOF`.
pub const PERCENTOF: FunctionId = FunctionId::new(CODE, 1);

/// Worksheet declarations in this family's member order.
pub const ENTRIES: &[WorksheetDeclaration] = &[WorksheetDeclaration {
    localized_names: None,
    context_facilities: Some(&[Uses::NumericMode, Uses::Cells, Uses::Environment, Uses::NumberSeparators]),
    id: PERCENTOF,
    spelling: "PERCENTOF",
    notation: Notation::Call,
    kind: super::EntryKind::Worksheet,
    availability: super::Availability::Unspecified,
    arity: CallableArityShape::exact(2),
    groups: None,
    parameters: &[
        // Excel stores a range under an operator here as an array formula, so an ordinary formula has only
        // whole ranges and arrays to take, as SUM's has (`=PERCENTOF(CHOOSE({1,2},K1,K2),3)` 1, dc-i2k9s).
        Parameter::value_or_reference("data_subset").legacy(super::LegacyPlace::AggregateAtRoot),
        Parameter::value_or_reference("data_all").legacy(super::LegacyPlace::AggregateAtRoot),
    ],
    result: super::ResultForm::Value,
    demand: ArgumentDemand::Eager,
    traits: super::EntryTraits::NONE.first_cell_references(),
}
// dc-b1l (Touchstone 2026-11-16, three-d): `=PERCENTOF(Ja:Ma!A1,1)` is #VALUE!, either argument.
.with_three_d(super::ThreeD::new(None, Some(&[]), None))];
