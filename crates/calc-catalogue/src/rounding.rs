//! Declaration data for the existing rounding worksheet functions.
use super::ContextFacility as Uses;
use super::{
    ArgumentDemand, Availability, EntryKind, FunctionId, Notation, Parameter, ResultForm,
    WorksheetDeclaration,
};
use calc_value::CallableArityShape;
/// Stable family code used by the entries in this fragment.
pub const CODE: u16 = 6;

/// Stable ID for `ABS`.
pub const ABS: FunctionId = FunctionId::new(CODE, 1);
/// Stable ID for `SIGN`.
pub const SIGN: FunctionId = FunctionId::new(CODE, 2);
/// Stable ID for `INT`.
pub const INT: FunctionId = FunctionId::new(CODE, 3);
/// Stable ID for `TRUNC`.
pub const TRUNC: FunctionId = FunctionId::new(CODE, 4);
/// Stable ID for `ROUND`.
pub const ROUND: FunctionId = FunctionId::new(CODE, 5);
/// Stable ID for `ROUNDUP`.
pub const ROUNDUP: FunctionId = FunctionId::new(CODE, 6);
/// Stable ID for `ROUNDDOWN`.
pub const ROUNDDOWN: FunctionId = FunctionId::new(CODE, 7);
/// Stable ID for `MROUND`.
pub const MROUND: FunctionId = FunctionId::new(CODE, 8);
/// Stable ID for `CEILING`.
pub const CEILING: FunctionId = FunctionId::new(CODE, 9);
/// Stable ID for `FLOOR`.
pub const FLOOR: FunctionId = FunctionId::new(CODE, 10);
/// Stable ID for `MOD`.
pub const MOD: FunctionId = FunctionId::new(CODE, 11);
/// Stable ID for `QUOTIENT`.
pub const QUOTIENT: FunctionId = FunctionId::new(CODE, 12);
/// Stable ID for `EVEN`.
pub const EVEN: FunctionId = FunctionId::new(CODE, 13);
/// Stable ID for `ODD`.
pub const ODD: FunctionId = FunctionId::new(CODE, 14);
/// Stable ID for `ECMA.CEILING`.
pub const ECMA_CEILING: FunctionId = FunctionId::new(CODE, 15);

const NUMBER: &[Parameter] = &[Parameter::value("number")];
const DIGITS: &[Parameter] = &[Parameter::value("number"), Parameter::value("num_digits")];
const MULTIPLE: &[Parameter] = &[Parameter::value("number"), Parameter::value("multiple")];
const SIGNIFICANCE: &[Parameter] = &[Parameter::value("number"), Parameter::value("significance")];
const DIVISOR: &[Parameter] = &[Parameter::value("number"), Parameter::value("divisor")];
const FRACTION: &[Parameter] = &[
    Parameter::value("numerator"),
    Parameter::value("denominator"),
];

/// An eager named call that takes from `min` to as many arguments as it names parameters.
const fn call(
    id: FunctionId,
    spelling: &'static str,
    min: usize,
    parameters: &'static [Parameter],
) -> WorksheetDeclaration {
    WorksheetDeclaration {
        localized_names: None,
        context_facilities: None,
        id,
        spelling,
        notation: Notation::Call,
        kind: EntryKind::Worksheet,
        availability: Availability::Unspecified,
        arity: CallableArityShape::range(min, parameters.len()),
        groups: None,
        parameters,
        result: ResultForm::Value,
        demand: ArgumentDemand::Eager,
        traits: super::EntryTraits::NONE,
    }
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
/// Worksheet declarations in this family's member order.
pub const ENTRIES: &[WorksheetDeclaration] = &[
    // ABS keeps a computed subnormal (its own sign removed).
    call(ABS, "ABS", 1, NUMBER)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[])))
        .with_traits(super::EntryTraits::NONE.retain_subnormal_output()),
    call(SIGN, "SIGN", 1, NUMBER)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[]))),
    call(INT, "INT", 1, NUMBER)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[]))),
    // A computed subnormal argument reaches these entries as it is (Excel 16.0.20625.20142, na5
    // rounding1-3): TRUNC, ROUNDUP and ROUNDDOWN return it, ROUND below 2^-1026 too.
    call(TRUNC, "TRUNC", 1, DIGITS)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[])))
        .with_traits(
            super::EntryTraits::NONE
                .retain_overflow_number()
                .retain_subnormal_output(),
        ),
    call(ROUND, "ROUND", 2, DIGITS)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[])))
        .with_traits(
            super::EntryTraits::NONE
                .retain_overflow_number()
                .retain_subnormal_output(),
        ),
    // W111 directed-rounding padding and multi-cell reference controls.
    call(ROUNDUP, "ROUNDUP", 2, DIGITS)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[])))
        .with_traits(
            super::EntryTraits::NONE
                .padding_precedes_call()
                .retain_subnormal_output(),
        ),
    call(ROUNDDOWN, "ROUNDDOWN", 2, DIGITS)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[])))
        .with_traits(
            super::EntryTraits::NONE
                .padding_precedes_call()
                .retain_overflow_number()
                .retain_subnormal_output(),
        ),
    call(MROUND, "MROUND", 2, MULTIPLE)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators])
        .with_three_d(super::ThreeD::new(None, Some(&[]), None))
        .with_traits(
            super::EntryTraits::NONE
                .reject_multi_cell_reference()
                .strict_number_arguments(),
        ),
    call(CEILING, "CEILING", 2, SIGNIFICANCE)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(
        None,
        None,
        Some(&[]),
    )),
    call(FLOOR, "FLOOR", 2, SIGNIFICANCE)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[]))),
    call(MOD, "MOD", 2, DIVISOR)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(None, None, Some(&[]))),
    call(QUOTIENT, "QUOTIENT", 2, FRACTION)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators])
        .with_three_d(super::ThreeD::new(None, Some(&[]), None))
        .with_traits(
            super::EntryTraits::NONE
                .reject_multi_cell_reference()
                .strict_number_arguments(),
        ),
    call(EVEN, "EVEN", 1, NUMBER)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators])
        .with_three_d(super::ThreeD::new(None, None, Some(&[]))),
    call(ODD, "ODD", 1, NUMBER)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators])
        .with_three_d(super::ThreeD::new(None, None, Some(&[]))),
    // dc-b1l (Touchstone 2026-11-16, three-d): `=ECMA.CEILING(Ja:Ma!A1,1)` is #REF!, either argument.
    call(ECMA_CEILING, "ECMA.CEILING", 2, SIGNIFICANCE)
        .with_context(&[Uses::NumericMode, Uses::Environment, Uses::NumberSeparators])
        .with_three_d(super::ThreeD::new(
        None,
        None,
        Some(&[]),
    )),
];
