//! Per-position lifting for operands supplied to a catalogue call.

use crate::{
    ArgumentDemand, Availability, DeclarationRef, FunctionId, HeldReferences, Implementation,
    LegacyPlace, Notation, ParameterClass,
};

/// The enclosing expression's placement for a legacy call. Use `Value` for a root call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyContext {
    /// A single-value position, including the formula root.
    Value,
    /// A position below a reference-taking aggregate.
    Aggregate,
    /// A position below a parameter that permits array evaluation.
    Array,
    /// An aggregate's argument evaluated in an enclosing array position.
    ArrayAggregate,
    /// An unclassified enclosing position.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Evaluation mode used to interpret an argument's enclosing position.
pub enum LiftingMode {
    /// Dynamic-array evaluation.
    Dynamic,
    /// Legacy evaluation with the enclosing expression's placement.
    Legacy(LegacyContext),
}

/// The evaluated argument's origin before admission. Arrays are ordinary, unboxed arrays;
/// ranges are single-area references with more than one cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiftingOrigin {
    /// An ordinary value array.
    Array,
    /// A multi-cell reference to one area.
    Range,
    /// An array whose elements are references.
    ReferenceArray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// The call's treatment of an argument at one position.
pub enum Lifting {
    /// This argument does not trigger or extend lifting and is passed as a single operand.
    Whole,
    /// The call can run once per element. Reference elements may supply worksheet errors.
    Elementwise,
    /// The call can run once per reference, supplying that reference or reading its value.
    PerReference,
    /// Legacy implicit intersection supplies a single cell or array element.
    Intersect,
    /// The first element of an array that holds references supplies the argument.
    FirstReference,
    /// A measured input-origin restriction produces a worksheet error before lifting.
    Rejected,
    /// A lazy branch is consumed elementwise only when the selector lifts.
    ElementwiseWhenLifted,
    /// A lazy branch can be taken whole, but a lifted selector makes this input a typed fault.
    RefusedWhenLifted,
    /// The evaluator has no measured route for this case.
    Unmeasured,
    /// The entry is unavailable as a worksheet call.
    Unavailable,
    /// Formula binding, reference operators and provider-specific forms have their own routes.
    SpecialForm,
}

impl Lifting {
    /// Stable spelling used by the handbook and bindings export.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Elementwise => "elementwise",
            Self::PerReference => "per-reference",
            Self::Intersect => "intersect",
            Self::FirstReference => "first-reference",
            Self::Rejected => "rejected",
            Self::ElementwiseWhenLifted => "elementwise-when-lifted",
            Self::RefusedWhenLifted => "refused-when-lifted",
            Self::Unmeasured => "unmeasured",
            Self::Unavailable => "unavailable",
            Self::SpecialForm => "special-form",
        }
    }
}

/// The lifting policy for one zero-based call position, including optional and repeated positions.
/// `None` means the entry's maximum arity excludes the position.
///
/// This describes the call before result publication, combining CalcFml argument preparation with
/// declared kernel-lifted parameters (such as COUNTIF/SUMIF/AVERAGEIF and `*IFS` criteria, which
/// accept references at the call boundary and lift ordinary arrays and multi-cell ranges
/// elementwise inside the kernel). Argument acceptance, 3-D references, boxed arrays, callable
/// operands and the selected result of a scalar IFS/SWITCH use their own rules.
/// For IFS/SWITCH, also consult the entry's `whole_result_policy`: a result they do not choose is
/// not read, and repeats the call only where another argument already does.
pub fn parameter_lifting(
    entry: DeclarationRef,
    index: usize,
    mode: LiftingMode,
    origin: LiftingOrigin,
) -> Option<Lifting> {
    use Lifting::*;

    if index >= entry.arity().max {
        return None;
    }
    if entry.implementation() != Implementation::Held
        && matches!(
            entry.availability(),
            Availability::AbsentOnWindows | Availability::MacroSheetOnly
        )
    {
        return Some(Unavailable);
    }
    match entry.implementation() {
        Implementation::Binding => return Some(SpecialForm),
        Implementation::NotHeld { .. } | Implementation::Deferred { .. } => {
            return Some(Unmeasured);
        }
        Implementation::Held => {}
    }

    let traits = entry.traits();
    let context = match mode {
        LiftingMode::Dynamic => None,
        LiftingMode::Legacy(context) => Some(context),
    };
    let takes_value = value_slot(entry, index);
    let lifts_in_kernel = kernel_lifts(entry, index);
    let ref_array = origin == LiftingOrigin::ReferenceArray;
    let lazy = entry.demand().is_lazy();
    let lifts_references = mode.lifts_references(entry);
    let position_lifts_references =
        lifts_references && index >= usize::from(traits.lift_references_from);

    if !lazy && ref_array && context.is_some() && !lifts_references {
        return Some(FirstReference);
    }

    if origin == LiftingOrigin::Range {
        // Legacy call lowering inserts @ on a reference at these slots, including reference slots.
        if !lazy && context.is_some_and(|place| intersects_reference(entry, index, place)) {
            return Some(Intersect);
        }
        if takes_value
            && (rejects_multi_cell_reference(entry, index) || entry.id().is_database_field(index))
        {
            return Some(Rejected);
        }
    }

    // The lazy selector admits its scalar operands as though placed below an aggregate, even
    // in a legacy array context. Eager named calls use the first parameter's SingleValue rule.
    let admission = match context {
        Some(LegacyContext::Array) if lazy => Some(LegacyContext::Aggregate),
        Some(LegacyContext::ArrayAggregate) if entry.notation() == Notation::Call => {
            Some(LegacyContext::Value)
        }
        Some(place)
            if !lazy
                && place != LegacyContext::Unknown
                && entry.notation() == Notation::Call
                && legacy_place(entry, 0) == LegacyPlace::SingleValue =>
        {
            Some(LegacyContext::Value)
        }
        other => other,
    };

    if takes_value {
        match (admission, origin) {
            (Some(LegacyContext::Unknown), _) => return Some(Unmeasured),
            (Some(LegacyContext::Value), LiftingOrigin::ReferenceArray) => {
                return Some(FirstReference);
            }
            (Some(LegacyContext::Value), _)
            | (Some(LegacyContext::Aggregate), LiftingOrigin::Range) => return Some(Intersect),
            _ => {}
        }
    } else if lifts_in_kernel && !ref_array {
        // Legacy implicit intersection and unclassified legacy contexts on kernel-lifted
        // ValueOrReference criteria are unmeasured (dc-b1l); only dynamic, legacy-array, and
        // legacy-aggregate ordinary-array criteria are measured elementwise.
        match (admission, origin) {
            (Some(LegacyContext::Unknown), _)
            | (Some(LegacyContext::Value), _)
            | (Some(LegacyContext::Aggregate), LiftingOrigin::Range) => return Some(Unmeasured),
            _ => {}
        }
    }

    if entry.demand() == ArgumentDemand::BranchOnCondition && index > 0 {
        return Some(match (context, origin) {
            (
                Some(LegacyContext::Value | LegacyContext::ArrayAggregate | LegacyContext::Unknown),
                _,
            ) => Whole,
            (Some(LegacyContext::Aggregate), LiftingOrigin::Range) => RefusedWhenLifted,
            _ => ElementwiseWhenLifted,
        });
    }

    // Only a reference is taken here, so the function runs once for each element of a computed array
    // and refuses it as it refuses a value (Excel 16.0.20625, sweep280 reflift:
    // `=SUBTOTAL(9,IF(TRUE,{1,2}))` spills two #VALUE!), in a formula stored in the older form too
    // (onecell: `=TYPE(ROW(INDEX({1;2;3},1)))` is 64, the type of an array).
    if origin == LiftingOrigin::Array
        && entry
            .parameter(index)
            .is_some_and(|parameter| parameter.entry == crate::EntryClass::Reference)
    {
        return Some(Elementwise);
    }

    if origin == LiftingOrigin::Range {
        return Some(if takes_value || lifts_in_kernel {
            Elementwise
        } else {
            Whole
        });
    }

    if !lazy
        && ref_array
        && !takes_value
        && !position_lifts_references
        && !traits.take_reference_array
        && entry.held_references(index) == HeldReferences::Refuse
    {
        return Some(Unmeasured);
    }

    if traits.lifts_admitted_array(
        index,
        mode == LiftingMode::Dynamic,
        takes_value || lifts_arrays(entry, index),
        || ref_array,
        || lifts_references,
    ) {
        Some(
            if ref_array && (!takes_value || !lazy && lifts_references) {
                PerReference
            } else {
                Elementwise
            },
        )
    } else if lifts_in_kernel {
        Some(Elementwise)
    } else {
        Some(Whole)
    }
}

/// Whether parameter `index` of `entry` answers #VALUE! for a reference of more than one cell
/// instead of lifting over it: the entries that say so (MROUND, QUOTIENT), and a value parameter
/// at a position where Excel's file form does not store a range as a dynamic array
/// ([`file_form_lifts_range`]) and so passes it to the function as a reference. Those are the
/// Analysis ToolPak's functions: Excel 16.0.20625 (lane fxc1, 2026-12-11, Formula2) gives each of
/// 91 of them #VALUE! for a two-cell range at every such argument (EOMONTH(A1:A2,0),
/// SUM(EOMONTH(A1:A2,0)), COUPDAYS(A1,B1,C1,D2:D3); 245 of 245 probes) and lifts over an array
/// constant there ([`lifts_only_array_constants`]). T, which runs once per reference, reads the
/// reference instead (Excel: T(A2:A3) is A2's text).
pub fn rejects_multi_cell_reference(entry: DeclarationRef, index: usize) -> bool {
    let traits = entry.traits();
    traits.reject_multi_cell_reference
        || (!traits.lift_dynamic_references
            && single_value_slot(entry, index)
            && lifts_only_array_constants(entry, index))
}

/// Whether a range at parameter `index` of `entry`, which refuses one
/// ([`rejects_multi_cell_reference`]), is #VALUE! only the first time the function reads it in a
/// call that an array beside it repeats: the next element reads the range's first cell and the
/// later ones its last (Excel 16.0.20625, sweep280 multi2 and order1, 2026-12-17, every such
/// function and position: `=EDATE({1;2;3},A2:A4)` over 2, 3, 4 is #VALUE!|62|124). The functions of
/// [`ALWAYS_REFUSE_RANGES`] give #VALUE! for every element.
pub fn refuses_range_by_turns(entry: DeclarationRef, index: usize) -> bool {
    rejects_multi_cell_reference(entry, index)
        && !ALWAYS_REFUSE_RANGES.contains(&entry.spelling())
        && !entry.spelling().starts_with("IM")
}

/// The functions that give #VALUE! for a range at every element of a repeated call, beside the
/// complex-number functions (IMSUB, IMDIV and the like); see [`refuses_range_by_turns`].
const ALWAYS_REFUSE_RANGES: [&str; 22] = [
    "ACCRINT", "BIN2DEC", "BIN2HEX", "BIN2OCT", "COMPLEX", "CONVERT", "COUPNUM", "DEC2BIN",
    "DEC2HEX", "DEC2OCT", "ERF", "HEX2BIN", "HEX2DEC", "HEX2OCT", "MROUND", "OCT2BIN", "OCT2DEC",
    "OCT2HEX", "RANDBETWEEN", "TBILLEQ", "TBILLPRICE", "TBILLYIELD",
];

/// Whether value parameter `index` of `entry` is one where Excel's file form does not store a
/// range as a dynamic array ([`file_form_lifts_range`]) yet an array constant there is lifted
/// elementwise, so the formula is stored as a dynamic array (Excel 16.0.20625:
/// EOMONTH({40000;41000},0) spills 40025|41029, COUPDAYBS(A1,B1,{2;2},D1) spills, T({0;0}) spills
/// two empty texts). MATCH's match_type, which reads a range itself, does so too
/// (MATCH(6,B1:B5,{0,-1,1}) spills #N/A|2|5).
pub fn lifts_only_array_constants(entry: DeclarationRef, index: usize) -> bool {
    (single_value_slot(entry, index) || lifts_arrays(entry, index))
        && crate::declaration(entry.id()).is_some()
        && entry.file_form().is_some_and(|form| {
            !form.positions.is_empty() && !file_form_lifts_range(entry, form, index)
        })
}

/// Whether a range at argument `index` of a call of `entry` makes Excel store the call as a
/// dynamic array: the position measured with the function's shortest call (Excel 16.0.20430,
/// measure-array-positions.ps1), and past it the last measured position's answer, except that a
/// value parameter whose 3-D reference class differs from that position's lifts a range where
/// the measured positions do not (Excel 16.0.20625, Formula2: WORKDAY.INTL(40000,5,E2:E3) and
/// NETWORKDAYS.INTL(40000,40100,E2:E3) spill over the weekend, which answers #REF! for a 3-D
/// reference where the dates answer #VALUE!; COUPDAYS's basis, #REF! as its frequency is, gives
/// #VALUE! for a range as the frequency does), and a parameter that takes only a reference never
/// does (Excel's files hold SUMIF(A1:A3,1,B1:B3) and SUMIFS with a second pair as ordinary formulas).
pub fn file_form_lifts_range(entry: DeclarationRef, form: &crate::FunctionFileForm, index: usize) -> bool {
    let Some(last) = form.positions.len().checked_sub(1) else {
        return false;
    };
    let measured = form.positions[index.min(last)];
    if index <= last {
        return measured;
    }
    if measured {
        return entry.parameter(index).is_none_or(|parameter| parameter.class != ParameterClass::Reference);
    }
    let (three_d, max) = (entry.traits().three_d, entry.arity().max);
    value_slot(entry, index) && three_d.at(index, max) != three_d.at(last, max)
}

/// A parameter that takes one value: a value parameter, or the value-or-reference parameter of a
/// function that runs once per reference (T and N), which reads a reference at its first cell.
fn single_value_slot(entry: DeclarationRef, index: usize) -> bool {
    value_slot(entry, index)
        || (entry.traits().lift_dynamic_references
            && entry.parameter(index).is_some_and(|parameter| {
                parameter.class == ParameterClass::ValueOrReference && parameter.legacy.lifts_references()
            }))
}

fn value_slot(entry: DeclarationRef, index: usize) -> bool {
    entry
        .parameter(index)
        .is_some_and(|parameter| parameter.class == ParameterClass::Value)
}

/// Whether an array at `index` lifts as at a value parameter though a reference there reaches
/// the entry whole ([`crate::Parameter::lifts_arrays`]).
fn lifts_arrays(entry: DeclarationRef, index: usize) -> bool {
    entry
        .parameter(index)
        .is_some_and(|parameter| parameter.lifts_arrays)
}

fn kernel_lifts(entry: DeclarationRef, index: usize) -> bool {
    entry
        .parameter(index)
        .is_some_and(|parameter| parameter.kernel_lifts)
}

fn legacy_place(entry: DeclarationRef, index: usize) -> LegacyPlace {
    LegacyPlace::for_grouped_position(entry.parameters(), entry.groups(), index)
}

fn intersects_reference(entry: DeclarationRef, index: usize, place: LegacyContext) -> bool {
    legacy_place(entry, index).intersects_reference(place == LegacyContext::Array)
}

impl LiftingMode {
    fn lifts_references(self, entry: DeclarationRef) -> bool {
        match self {
            Self::Dynamic => entry.traits().lift_dynamic_references,
            Self::Legacy(_) => entry
                .parameters()
                .iter()
                .any(|parameter| parameter.legacy.lifts_references()),
        }
    }
}

impl FunctionId {
    /// The database family admits only a single referenced cell as its field.
    pub fn is_database_field(self, index: usize) -> bool {
        index == 1 && self.family() == crate::ported::database::CODE
    }
}

const MODES: [(&str, LiftingMode); 6] = [
    ("dynamic", LiftingMode::Dynamic),
    ("legacy-root", LiftingMode::Legacy(LegacyContext::Value)),
    (
        "legacy-aggregate",
        LiftingMode::Legacy(LegacyContext::Aggregate),
    ),
    ("legacy-array", LiftingMode::Legacy(LegacyContext::Array)),
    (
        "legacy-array-aggregate",
        LiftingMode::Legacy(LegacyContext::ArrayAggregate),
    ),
    (
        "legacy-unknown",
        LiftingMode::Legacy(LegacyContext::Unknown),
    ),
];
const ORIGINS: [(&str, LiftingOrigin); 3] = [
    ("array", LiftingOrigin::Array),
    ("range", LiftingOrigin::Range),
    ("reference-array", LiftingOrigin::ReferenceArray),
];

/// Generate the handbook and binding table. Consecutive positions with the same name and
/// policies share one row; the counts include every position covered by the row.
pub fn export_tsv() -> String {
    use std::fmt::Write;

    let mut body =
        String::from("id\tspelling\tnotation\tavailability\tfirst\tlast\tparameter\twhole-result");
    for (mode, _) in MODES {
        for (origin, _) in ORIGINS {
            write!(body, "\t{mode}/{origin}").unwrap();
        }
    }
    body.push('\n');

    let mut entries = 0;
    let mut positions = 0;
    let mut counts = std::collections::BTreeMap::new();
    for entry in crate::declarations() {
        entries += 1;
        let max = entry.arity().max;
        positions += max;
        let row = |index| {
            let name = entry
                .parameter(index)
                .map_or("", |parameter| parameter.name);
            let policies = MODES.map(|(_, mode)| {
                ORIGINS.map(|(_, origin)| parameter_lifting(entry, index, mode, origin).unwrap())
            });
            (name, policies)
        };
        let prefix = format!(
            "{}\t{}\t{:?}\t{:?}",
            entry.id().raw(),
            entry.spelling(),
            entry.notation(),
            entry.availability()
        );
        if max == 0 {
            writeln!(
                body,
                "{prefix}\t\t\t\t{:?}{}",
                entry.traits().whole_result_policy,
                "\t".repeat(MODES.len() * ORIGINS.len())
            )
            .unwrap();
        }
        let mut first = 0;
        while first < max {
            let (name, policies) = row(first);
            let last = ((first + 1)..max)
                .find(|index| row(*index) != (name, policies))
                .unwrap_or(max);
            write!(
                body,
                "{prefix}\t{}\t{last}\t{name}\t{:?}",
                first + 1,
                entry.traits().whole_result_policy
            )
            .unwrap();
            for policy in policies.into_iter().flatten() {
                *counts.entry(policy.name()).or_insert(0) += last - first;
                write!(body, "\t{}", policy.name()).unwrap();
            }
            body.push('\n');
            first = last;
        }
    }
    let mut tsv = format!(
        "# Generated by cargo run -q -p calc-catalogue --example export_parameter_lifting\n\
         # First/last are inclusive one-based call positions. Empty positions mark a zero-argument entry.\n\
         # Combines CalcFml argument preparation with declared kernel-lifted parameters (Parameter::kernel_lifts).\n\
         # Counts are over argument positions, modes and origins.\n\
         # Entries: {entries}\n# Positions: {positions}\n"
    );
    for (policy, count) in counts {
        writeln!(tsv, "# {policy}: {count}").unwrap();
    }
    tsv.push_str(&body);
    tsv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ArgumentGroups, EntryKind, EntryTraits, Parameter, ResultForm, WorksheetDeclaration, named,
    };
    use calc_value::CallableArityShape;

    /// A position that takes only a reference: the function runs once for each element of a computed
    /// array, in a formula stored in either form (Excel 16.0.20625, sweep280 reflift, reflift2 and
    /// onecell).
    fn at_a_range_position(origin: LiftingOrigin) -> Option<Lifting> {
        Some(if origin == LiftingOrigin::Array {
            Lifting::Elementwise
        } else {
            Lifting::Whole
        })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn conditional_criteria_lift_elementwise_including_repeated_groups() {
        let single_cases = [
            ("COUNTIF", 2, &[0usize][..], &[1usize][..], true),
            ("SUMIF", 3, &[0, 2][..], &[1][..], true),
            ("AVERAGEIF", 3, &[0, 2][..], &[1][..], false),
        ];
        for (spelling, max, ranges, criteria, legacy_lifts_refs) in single_cases {
            let entry = named(spelling).unwrap();
            assert_eq!(entry.arity().max, max);
            for &index in ranges {
                for (_, mode) in MODES {
                    for origin in [LiftingOrigin::Array, LiftingOrigin::Range] {
                        assert_eq!(
                            parameter_lifting(entry, index, mode, origin),
                            at_a_range_position(origin),
                            "{spelling} range position {} at {mode:?} / {origin:?}",
                            index + 1,
                        );
                    }
                }
            }
            for &index in criteria {
                assert_kernel_lifted_modes(entry, spelling, index, legacy_lifts_refs);
            }
        }

        // COUNTIFS: pairs from 0 (even = criteria_range, odd = criteria).
        // SUMIFS/AVERAGEIFS/MAXIFS/MINIFS: target at 0, pairs from 1 (odd = criteria_range, even >= 2 = criteria).
        let group_cases = [
            ("COUNTIFS", 0usize),
            ("SUMIFS", 1usize),
            ("AVERAGEIFS", 1usize),
            ("MAXIFS", 1usize),
            ("MINIFS", 1usize),
        ];
        for (spelling, pair_start) in group_cases {
            let entry = named(spelling).unwrap();
            if pair_start == 1 {
                for (_, mode) in MODES {
                    for origin in [LiftingOrigin::Array, LiftingOrigin::Range] {
                        assert_eq!(
                            parameter_lifting(entry, 0, mode, origin),
                            at_a_range_position(origin),
                            "{spelling} target range at {mode:?} / {origin:?}",
                        );
                    }
                }
            }
            // Check named pairs (1..=2) and repeated group pairs (3, 4, last).
            for pair in [0usize, 1, 2, 3, 126] {
                let range_index = pair_start + pair * 2;
                let criterion_index = range_index + 1;
                for (_, mode) in MODES {
                    for origin in [LiftingOrigin::Array, LiftingOrigin::Range] {
                        assert_eq!(
                            parameter_lifting(entry, range_index, mode, origin),
                            at_a_range_position(origin),
                            "{spelling} criteria_range at {} at {mode:?} / {origin:?}",
                            range_index + 1,
                        );
                    }
                }
                assert_kernel_lifted_modes(entry, spelling, criterion_index, false);
            }
        }
    }

    fn assert_kernel_lifted_modes(
        entry: DeclarationRef,
        spelling: &str,
        index: usize,
        legacy_lifts_refs: bool,
    ) {
        let legacy_ref_array = if legacy_lifts_refs {
            Lifting::PerReference
        } else {
            Lifting::FirstReference
        };
        let expected = [
            (
                LiftingMode::Dynamic,
                Lifting::Elementwise,
                Lifting::Elementwise,
                Lifting::PerReference,
            ),
            (
                LiftingMode::Legacy(LegacyContext::Value),
                Lifting::Unmeasured,
                // dc-b1l, Excel 16.0.20625 (ww13 criteria rows): a range at a criterion is
                // intersected at the root and below SUM, and lifts below SUMPRODUCT.
                Lifting::Intersect,
                legacy_ref_array,
            ),
            (
                LiftingMode::Legacy(LegacyContext::Aggregate),
                Lifting::Elementwise,
                Lifting::Intersect,
                legacy_ref_array,
            ),
            (
                LiftingMode::Legacy(LegacyContext::Array),
                Lifting::Elementwise,
                Lifting::Elementwise,
                legacy_ref_array,
            ),
            (
                LiftingMode::Legacy(LegacyContext::ArrayAggregate),
                Lifting::Unmeasured,
                Lifting::Intersect,
                legacy_ref_array,
            ),
            (
                LiftingMode::Legacy(LegacyContext::Unknown),
                Lifting::Unmeasured,
                Lifting::Intersect,
                legacy_ref_array,
            ),
        ];
        for (mode, array, range, ref_array) in expected {
            for (origin, want) in [
                (LiftingOrigin::Array, array),
                (LiftingOrigin::Range, range),
                (LiftingOrigin::ReferenceArray, ref_array),
            ] {
                assert_eq!(
                    parameter_lifting(entry, index, mode, origin),
                    Some(want),
                    "{spelling} criterion position {} at {mode:?} / {origin:?}",
                    index + 1,
                );
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn value_slot_and_legacy_place_follow_repeating_argument_groups() {
        static MIXED_GROUP: WorksheetDeclaration = WorksheetDeclaration {
            localized_names: None,
            context_facilities: None,
            id: FunctionId::new(999, 1),
            kind: EntryKind::Worksheet,
            spelling: "SYNTHETIC_GROUPED",
            notation: Notation::Call,
            availability: Availability::Unspecified,
            arity: CallableArityShape::range(3, 11),
            groups: Some(ArgumentGroups::new(1, 2, 0)),
            parameters: &[
                Parameter::reference("target"),
                Parameter::reference("range1").legacy(LegacyPlace::IntersectReference),
                Parameter::value("value1"),
                Parameter::reference("range2").legacy(LegacyPlace::IntersectReference),
                Parameter::value("value2"),
            ],
            result: ResultForm::Value,
            demand: ArgumentDemand::Eager,
            traits: EntryTraits::NONE,
        };
        let entry = DeclarationRef::Worksheet(&MIXED_GROUP);

        // Positions 5, 7, 9 are repeated `range1` (Reference + IntersectReference, NOT Value);
        // positions 6, 8, 10 are repeated `value1` (Value + Default).
        assert_eq!(legacy_place(entry, 0), LegacyPlace::Default);
        assert_eq!(
            parameter_lifting(
                entry,
                0,
                LiftingMode::Legacy(LegacyContext::Value),
                LiftingOrigin::Range,
            ),
            Some(Lifting::Whole),
        );
        for index in [1usize, 3, 5, 7, 9] {
            assert!(
                !value_slot(entry, index),
                "position {index} must map to Reference, not Value"
            );
            assert_eq!(
                legacy_place(entry, index),
                LegacyPlace::IntersectReference,
                "position {index} must inherit range1's LegacyPlace via ArgumentGroups"
            );
            assert_eq!(
                parameter_lifting(entry, index, LiftingMode::Dynamic, LiftingOrigin::Array),
                Some(Lifting::Whole),
                "dynamic array at grouped reference position {index}"
            );
            assert_eq!(
                parameter_lifting(
                    entry,
                    index,
                    LiftingMode::Legacy(LegacyContext::Value),
                    LiftingOrigin::Range,
                ),
                Some(Lifting::Intersect),
                "legacy root range at grouped IntersectReference position {index}"
            );
            assert_eq!(
                parameter_lifting(
                    entry,
                    index,
                    LiftingMode::Legacy(LegacyContext::Array),
                    LiftingOrigin::Range,
                ),
                Some(Lifting::Whole),
                "legacy array range at grouped IntersectReference position {index}"
            );
        }
        for index in [2usize, 4, 6, 8, 10] {
            assert!(
                value_slot(entry, index),
                "position {index} must map to Value"
            );
            assert_eq!(
                legacy_place(entry, index),
                LegacyPlace::Default,
                "position {index} must inherit value1's LegacyPlace via ArgumentGroups"
            );
            assert_eq!(
                parameter_lifting(entry, index, LiftingMode::Dynamic, LiftingOrigin::Array),
                Some(Lifting::Elementwise),
                "dynamic array at grouped value position {index}"
            );
            assert_eq!(
                parameter_lifting(
                    entry,
                    index,
                    LiftingMode::Legacy(LegacyContext::Value),
                    LiftingOrigin::Range,
                ),
                Some(Lifting::Intersect),
                "legacy root range at grouped value position {index}"
            );
        }
    }

    /// Excel 16.0.20625 through Touchstone (lane fxc1, 2026-12-11, Formula2; the cell-context
    /// family toolpak-ranges): a ToolPak value argument answers #VALUE! for a two-cell range and
    /// lifts over an array constant; the .INTL weekend lifts a range; T and N read its first cell.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn toolpak_value_arguments_refuse_ranges_and_lift_array_constants() {
        let range = |spelling: &str, index| {
            parameter_lifting(named(spelling).unwrap(), index, LiftingMode::Dynamic, LiftingOrigin::Range)
        };
        let lifts_range = |spelling: &str, index| {
            let entry = named(spelling).unwrap();
            file_form_lifts_range(entry, entry.file_form().unwrap(), index)
        };
        for (spelling, index) in [("EOMONTH", 0), ("EOMONTH", 1), ("COUPDAYS", 2), ("COUPDAYS", 3), ("WORKDAY.INTL", 1)] {
            assert_eq!(range(spelling, index), Some(Lifting::Rejected), "{spelling} {index}");
            assert!(lifts_only_array_constants(named(spelling).unwrap(), index), "{spelling} {index}");
            assert!(!lifts_range(spelling, index), "{spelling} {index}");
        }
        // COUPDAYS's basis is past the measured positions; its 3-D class is the frequency's.
        assert_eq!(named("COUPDAYS").unwrap().file_form().unwrap().positions.len(), 3);
        for spelling in ["WORKDAY.INTL", "NETWORKDAYS.INTL"] {
            assert_eq!(range(spelling, 2), Some(Lifting::Elementwise), "{spelling}");
            assert!(lifts_range(spelling, 2), "{spelling}");
        }
        for spelling in ["T", "N"] {
            assert_eq!(range(spelling, 0), Some(Lifting::Whole), "{spelling}");
            assert!(lifts_only_array_constants(named(spelling).unwrap(), 0), "{spelling}");
        }
        assert_eq!(range("ABS", 0), Some(Lifting::Elementwise));
        assert!(lifts_range("ABS", 0));
        assert!(!lifts_only_array_constants(named("ABS").unwrap(), 0));
    }
}
