//! Declaration data for the existing logical worksheet functions.
use super::ContextFacility as Uses;
use super::{
    ArgumentDemand, Availability, EntryKind, FunctionId, Notation, Parameter, ResultForm,
    WorksheetDeclaration,
};
use calc_value::CallableArityShape;
/// Stable family code used by the entries in this fragment.
pub const CODE: u16 = 5;

/// Stable ID for `IF`.
pub const IF: FunctionId = FunctionId::new(CODE, 1);
/// Stable ID for `AND`.
pub const AND: FunctionId = FunctionId::new(CODE, 2);
/// Stable ID for `OR`.
pub const OR: FunctionId = FunctionId::new(CODE, 3);
/// Stable ID for `XOR`.
pub const XOR: FunctionId = FunctionId::new(CODE, 4);
/// Stable ID for `NOT`.
pub const NOT: FunctionId = FunctionId::new(CODE, 5);
/// Stable ID for `TRUE`.
pub const TRUE: FunctionId = FunctionId::new(CODE, 6);
/// Stable ID for `FALSE`.
pub const FALSE: FunctionId = FunctionId::new(CODE, 7);

const LOGICALS: &[Parameter] = &[
    Parameter::value_or_reference("logical1").legacy(super::LegacyPlace::AggregateAtRoot),
    Parameter::value_or_reference("logical2").legacy(super::LegacyPlace::AggregateAtRootRepeated),
];

/// An eager named call that takes 1 to `most` logicals, values or references, the last parameter
/// repeating.
const fn logicals(id: FunctionId, spelling: &'static str, most: usize) -> WorksheetDeclaration {
    WorksheetDeclaration {
        localized_names: None,
        context_facilities: None,
        id,
        spelling,
        notation: Notation::Call,
        kind: EntryKind::Worksheet,
        availability: Availability::Unspecified,
        arity: CallableArityShape::range(1, most),
        groups: None,
        parameters: LOGICALS,
        result: ResultForm::Value,
        demand: ArgumentDemand::Eager,
        traits: super::EntryTraits::NONE,
    }
}

/// An eager named call that takes no argument.
const fn constant(id: FunctionId, spelling: &'static str) -> WorksheetDeclaration {
    WorksheetDeclaration {
        localized_names: None,
        context_facilities: None,
        id,
        spelling,
        notation: Notation::Call,
        kind: EntryKind::Worksheet,
        availability: Availability::Unspecified,
        arity: CallableArityShape::exact(0),
        groups: None,
        parameters: &[],
        result: ResultForm::Value,
        demand: ArgumentDemand::Eager,
        traits: super::EntryTraits::NONE,
    }
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
/// Worksheet declarations in this family's member order.
pub const ENTRIES: &[WorksheetDeclaration] = &[
    // A call gives one of its values, which may be a reference or a LAMBDA (dc-mx3x, Excel
    // 16.0.20527, 2026-11-07, Formula2 and Formula alike): `=COUNTBLANK(IF(TRUE,A1:A2))` is 1,
    // and `=IF(TRUE,LAMBDA(x,x))(3)` and `=(IF(TRUE,LAMBDA(x,x)))(3)` are 3.
    WorksheetDeclaration {
        localized_names: None,
        context_facilities: Some(&[Uses::LotusEvaluation]),
        id: IF,
        spelling: "IF",
        notation: Notation::Call,
        kind: EntryKind::Worksheet,
        availability: Availability::Unspecified,
        arity: CallableArityShape::range(2, 3),
        groups: None,
        parameters: &[
            Parameter::value("logical_test"),
            Parameter::value_or_reference("value_if_true"),
            Parameter::value_or_reference("value_if_false"),
        ],
        result: ResultForm::Chosen,
        demand: ArgumentDemand::BranchOnCondition,
        // W111: IF materializes selected array blanks and lifted blanks as zero.
        traits: super::EntryTraits::NONE.if_blanks(),
    }
    // dc-b1l (Touchstone 2026-11-16, three-d): a 3-D reference in a branch is a #VALUE! read
    // only when taken (`=IF(TRUE,1,Ja:Ma!A1)` 1, `=IF(FALSE,1,Ja:Ma!A1)` #VALUE!), and stays the
    // reference for a function that takes one (Excel 16.0.20729, engine cases ms-inorder-consumers
    // and -branches: `=IF(North!B1,North:East!A1,0)` #VALUE!, its SUM the sum of both sheets).
    // Without a third argument it is #REF! (calc-engine's workbook dc_10y: `=IF(1,Ja:Ma!A1)`).
    .with_three_d(super::ThreeD::new(None, None, Some(&[0])).value_arguments(&[1, 2]).reference_when_last(1)),
    logicals(AND, "AND", 255)
        .with_context(&[Uses::Cells, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(Some(&[]), None, None))
        .with_traits(super::EntryTraits::NONE.na_error_references()),
    logicals(OR, "OR", 255)
        .with_context(&[Uses::Cells, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(Some(&[]), None, None))
        .with_traits(super::EntryTraits::NONE.na_error_references()),
    // XOR takes one argument fewer than AND and OR: Microsoft's XOR page gives 1 to 254
    // conditions.
    logicals(XOR, "XOR", 254)
        .with_context(&[Uses::Cells, Uses::LotusEvaluation])
        .with_three_d(super::ThreeD::new(Some(&[]), None, None))
        .with_traits(super::EntryTraits::NONE.na_error_references()),
    WorksheetDeclaration {
        localized_names: None,
        context_facilities: Some(&[Uses::LotusEvaluation]),
        id: NOT,
        spelling: "NOT",
        notation: Notation::Call,
        kind: EntryKind::Worksheet,
        availability: Availability::Unspecified,
        arity: CallableArityShape::exact(1),
        groups: None,
        parameters: &[Parameter::value("logical")],
        result: ResultForm::Value,
        demand: ArgumentDemand::Eager,
        traits: super::EntryTraits::NONE,
    }
    .with_three_d(super::ThreeD::new(None, None, Some(&[]))),
    constant(TRUE, "TRUE")
        .with_context(&[]),
    constant(FALSE, "FALSE")
        .with_context(&[]),
];
