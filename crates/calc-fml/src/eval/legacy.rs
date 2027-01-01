//! Where a legacy formula takes one value by implicit intersection, and where it lifts.
//!
//! A legacy formula (see [`super::FormulaForm::Legacy`]) evaluates a range or an array that meets
//! a single-value place (a parameter that takes one value, or an operator's operand) by the place
//! the argument holds in the formula. Excel 365 shows the result as an `@` it writes into the
//! formula's `Formula2` text. Measured on Excel 16.0 through COM on 2026-10-23, each formula
//! entered through `Range.Formula` in row 2 over A1:A3 = 1, 2, 3 and B1:B3 = 10, 20, 30, then read
//! back through `Range.Formula2` and `Range.Value2`:
//!
//! | entered | `Formula2` | value |
//! |---|---|---|
//! | `=A1:A3*1` | `=@A1:A3*1` | 2 |
//! | `={1,2}*2` | `=@{1,2}*2` | 2 |
//! | `=ABS({-1,-2})` | `=ABS(@{-1,-2})` | 1 |
//! | `=IFERROR(A1:A3,0)` | `=IFERROR(@A1:A3,0)` | 2 |
//! | `=SUM(A1:A3*2)` | `=SUM(@A1:A3*2)` | 4 |
//! | `=SUM(ABS(A1:A3))` | `=SUM(ABS(@A1:A3))` | 2 |
//! | `=SUM({1,2}*2)` | unchanged | 6 |
//! | `=SUM(ABS({-1,-2}))` | unchanged | 3 |
//! | `=SUM({1,2}*A1:A2)` | `=SUM({1,2}*@A1:A2)` | 6 |
//! | `=SUM(IF(TRUE,A1:A3*1))` | `=SUM(IF(TRUE,@A1:A3*1))` | 2 |
//! | `=SUM(IF(TRUE,A1:A3))` | unchanged | 6 |
//! | `=COUNT(A1:A3*1)`, `=MAX(A1:A3*1)`, `=AND(A1:A3>0)` | `@` before `A1:A3` | 1, 2, TRUE |
//! | `=MATCH(2,A1:A3*1,0)`, `=VLOOKUP(2,A1:B3*1,2,0)` | `@` before the range | #N/A, #VALUE! |
//! | `=SUMPRODUCT(A1:A3*2)`, `=SUMPRODUCT((A1:A3>1)*B1:B3)` | unchanged | 12, 50 |
//! | `=SUMPRODUCT(ABS(A1:A3))` | unchanged | 6 |
//! | `=SUMPRODUCT(IF(A1:A3>1,1,0))`, `=SUMPRODUCT(IFERROR(A1:A3,0))` | `@` before `A1:A3` | 1, 2 |
//! | `=LOOKUP(2,1/(A1:A3=2),B1:B3)` | unchanged | 20 |
//! | `=INDEX(A1:A3*2,2)`, `=SUM(INDEX(A1:A3*2,0))` | `@` before INDEX at the root only | 4, 12 |
//! | `=ROWS(A1:A3*1)` | unchanged | 3 |
//!
//! L3 (dc-m3u) measured more parameters the same way on 2026-10-23 (Excel 16.0.20430, `Range.Formula`
//! entry in rows 5 to 91 over the same A1:B3, `Range.Formula2` read back). Excel wrote no `@` before
//! the range expression at these array parameters: XLOOKUP's lookup and return arrays
//! (`=XLOOKUP(2,A1:A3*1,B1:B3)` 20, `=XLOOKUP(2,A1:A3,B1:B3*1)` 20), XMATCH's lookup array (2),
//! MMULT's (`=@MMULT(A1:A3*1,1)` 1), IRR's values (#NUM!), CORREL's, SLOPE's, INTERCEPT's,
//! FORECAST's known values, SUMX2MY2's, SUMXMY2's, COVAR's, PEARSON's, RSQ's and STEYX's arrays (1,
//! 10, 0, 20, -1386, 1134, 6.666667, 1, 1, 0), FREQUENCY's (`=@FREQUENCY(A1:A3*1,2)` 2) and MODE's
//! numbers (#N/A). It wrote `@` before the range expression, intersected, at these: MEDIAN's,
//! STDEV's, VAR's, STDEVP's, VARP's, MINA's, GEOMEAN's, HARMEAN's, DEVSQ's, AVEDEV's, KURT's and
//! SKEW's numbers, LARGE's and SMALL's array, PERCENTILE's, QUARTILE's, PERCENTRANK's and
//! TRIMMEAN's array, CONCAT's and TEXTJOIN's texts, NPV's values and TRANSPOSE's array
//! (`=@TRANSPOSE(@A1:A3*1)`); each is #VALUE! in those rows, below A1:A3. dc-10y measured every
//! parameter of the catalogue that takes a reference the same way on 2026-10-25,
//! CHISQ.TEST's among them (no `@`: its ranges lift).
//!
//! From these rows a place is one of four kinds ([`Place`]). The formula's root, and every
//! single-value parameter and operand on the way down from it, is a [`Place::Value`]: a range
//! there gives the cell implicit intersection picks, and an array its first element. A parameter
//! that takes a reference and does not spill (SUM's, MATCH's lookup array) makes a
//! [`Place::Aggregate`] below it: a range is intersected there, while an array lifts. An array
//! parameter (SUMPRODUCT's, LOOKUP's vectors, INDEX's array, ROWS's) makes a [`Place::Array`] below
//! it, where both lift, down through operators and single-value parameters of eager functions;
//! IF, IFERROR and the other lazy functions intersect a range there again. Every other place is
//! [`Place::Unknown`], where a range or an array that meets a single-value place is refused,
//! since the measurements above do not say what Excel does there. A LAMBDA's body is a
//! [`Place::Lambda`]: no legacy reading reaches into it. Entering an ordinary formula writes its `@` there
//! ([`with_lambda_intersections`]).

use super::Admission;
use crate::syntax::{SyntaxChild, SyntaxKind, SyntaxNode};
use calc_func::ParameterClass;

/// The kind of place an argument holds in a legacy formula. See the module documentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Value,
    Aggregate,
    Array,
    /// The arguments of an aggregate function called at an array place
    /// (dc-b1l): an operator over a range lifts there, and a function
    /// called there takes its arguments as at a formula's root.
    ArrayAggregate,
    Unknown,
    /// A LAMBDA's body, and everything below it: Excel works it out as a dynamic-array formula,
    /// also in a formula it stores in the legacy form, with nothing intersected (Excel 16.0.20625,
    /// sweep280 money r10 P1: `=SUM(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,ABS(x)),0,0))` is 6,
    /// `=ROWS(GROUPBY(..))` 2, `=AND(GROUPBY(..LAMBDA(x,x+0)..))` #N/A).
    Lambda,
}

/// The parameters whose range expression a legacy formula intersects wherever the call is, an
/// array place included, while an array there lifts (dc-o9r). Measured on Excel 16.0.20527:
/// `=SUMPRODUCT(TRANSPOSE(A101:A103*1))` is written back `=SUMPRODUCT(TRANSPOSE(@A101:A103*1))`,
/// #VALUE!, and `=ROWS(TRANSPOSE(A101:A103*1))` likewise, while `=SUMPRODUCT(TRANSPOSE({1,2,3}*1))`
/// keeps no `@`, 6, and `=ROWS(TRANSPOSE({1,2,3}*1))` is 3.
/// The parameters at which a legacy formula intersects an argument whose value is a reference
/// (Excel writes `@` before it), outside an array place or (`true`) everywhere (dc-o9r, dc-b1l).
/// Measured on Excel 16.0.20527: `=TRANSPOSE(A101:A103)` is written back
/// `=@TRANSPOSE(@A101:A103)` and gives #VALUE!, and `=ROWS(TRANSPOSE(A101:A103))`,
/// `=SUMPRODUCT(TRANSPOSE(A101:A103))`, `=SUM(TRANSPOSE(OFFSET(A101,0,0,3,1)))`,
/// `=SUM(TRANSPOSE(Rng))`, `=INDEX(TRANSPOSE(D101:D103),1,3)` and
/// `=HLOOKUP("b",TRANSPOSE(D101:D103),1,FALSE)` each take `@` before the reference, #VALUE! below
/// it; `=TYPE(A101:A103)` is `=TYPE(@A101:A103)`, 16, and `TYPE(@OFFSET(A101,0,0,3,1))`,
/// `TYPE(@Rng)`, `TYPE(@A:A)` (1, in row 3) likewise, while `=SUMPRODUCT(TYPE(A101:A103))` keeps
/// no `@`, 64, and `=ROWS(TYPE(A101:A103))` is 1. `=TRANSPOSE({1,2,3})` and `=TYPE((A101,A102))`
/// (a union) take no `@` before the argument.
#[cfg(test)]
pub(super) fn intersects_reference(place: Place, spelling: &str, index: usize) -> bool {
    let target = calc_func::catalogue().resolve_surface(calc_func::Notation::Call, spelling);
    target
        .ok()
        .and_then(|target| target.legacy_place(index))
        .is_some_and(|legacy| legacy.intersects_reference(place == Place::Array))
}

impl Place {
    /// How a call made at this place admits a range or an array given to a single-value
    /// parameter.
    pub(super) fn admission(self) -> Admission {
        match self {
            Place::Value => Admission::IntersectAll,
            Place::Aggregate => Admission::IntersectReferences,
            Place::Array | Place::ArrayAggregate | Place::Lambda => Admission::Lift,
            Place::Unknown => Admission::Refuse,
        }
    }

    /// The place of an operator's operand made at this place: the same place.
    pub(super) fn operand(self) -> Place {
        self
    }

    /// The place of argument `index` of a call of the catalogue function `spelling`, made at this
    /// place, whose parameter there is of `class`; `lazy` when the function's arguments are
    /// lazy (IF, IFERROR, IFNA, CHOOSE).
    pub(super) fn argument(
        self,
        spelling: &str,
        index: usize,
        class: Option<ParameterClass>,
        lazy: bool,
    ) -> Place {
        if matches!(self, Place::Unknown | Place::Lambda) {
            return self;
        }
        if self == Place::ArrayAggregate {
            return Place::Value.argument(spelling, index, class, lazy);
        }
        if lazy {
            // IF's, IFERROR's and CHOOSE's arguments keep the place of the call, except in an
            // array place, where a range at their single-value parameters is intersected again.
            // The fallback of IFERROR and IFNA keeps its range: `=ROWS(IFNA(A1,B1:B3))` over #N/A is 3 and shows
            // no `@` (Excel 16.0.20729, engine cases ms-emptybranch-positions and -size).
            return match self {
                Place::Array if index == 1 && ["IFERROR", "IFNA"].contains(&spelling) => Place::Array,
                // At the root too an array, and what fills from a cell, goes through them whole and the result is
                // intersected: `=@IF(B2#>0,1,0)`, `=@IFERROR(B2#,99)`, `=@IF({TRUE,FALSE},1,2)`, while a range is
                // intersected where it stands, `=IFERROR(@B2:B4,99)` (Excel 16.0.20729, engine cases shown-spill and
                // ms-typehash-fallback).
                Place::Array | Place::Value => Place::Aggregate,
                other => other,
            };
        }
        let legacy = calc_func::catalogue()
            .resolve_surface(calc_func::Notation::Call, spelling)
            .ok()
            .and_then(|target| target.legacy_place(index));
        match class {
            Some(ParameterClass::Value) if legacy == Some(calc_func::LegacyPlace::SingleValue) => {
                Place::Value
            }
            Some(ParameterClass::Value) => self,
            Some(ParameterClass::ValueOrReference | ParameterClass::Reference) | None => {
                // T can run once per reference, but at a value place its
                // argument still intersects OFFSET's numeric selectors.
                // Excel's Formula2 for dcb1l_language!D123 (dc-mlhgn)
                // is =T(OFFSET(Data!B1,@{0;1},0)).
                if self == Place::Value && legacy == Some(calc_func::LegacyPlace::LiftReferences) {
                    return Place::Value;
                }
                // A criterion (COUNTIF's, SUMIFS's) is a single value that may also be a reference:
                // below it the place is the call's own, as at a single-value parameter. Saved by
                // Excel in ordinary formulas: `=SUMPRODUCT((COUNTIF(r,ROW(INDIRECT(s)))>0)*1)`
                // counts every row, not the first one.
                if legacy == Some(calc_func::LegacyPlace::IntersectReference) {
                    return self;
                }
                // N's range arithmetic intersects at an aggregate place (dc_10y
                // Lg!D124). An enclosing array place still lifts it, including
                // generated arrays of references below SUMPRODUCT.
                if matches!(
                    legacy,
                    Some(
                        calc_func::LegacyPlace::ArrayAlways
                            | calc_func::LegacyPlace::ArrayAlwaysRepeated
                            | calc_func::LegacyPlace::ArrayAlwaysLiftReferences
                            | calc_func::LegacyPlace::ArrayAlwaysLiftReferencesRepeated
                    )
                ) || (self == Place::Array
                    && matches!(
                        legacy,
                        Some(
                            calc_func::LegacyPlace::AggregateRootArrayNested
                                | calc_func::LegacyPlace::AggregateRootArrayNestedLiftReferences
                        )
                    ))
                {
                    Place::Array
                } else if legacy == Some(calc_func::LegacyPlace::AggregateAlwaysIntersectReference)
                {
                    Place::Aggregate
                } else if matches!(
                    legacy,
                    Some(
                        calc_func::LegacyPlace::ArrayAtRoot
                            | calc_func::LegacyPlace::ArrayAtRootRepeated
                    )
                ) {
                    match self {
                        // `=ROWS(VSTACK(IFERROR(SEQUENCE(A1),0)))` counts all rows (Excel 16.0.20729, engine cases
                        // ms-numtxt-consumers and -select).
                        Place::Value | Place::Aggregate | Place::Array => Place::Array,
                        _ => Place::Unknown,
                    }
                } else if matches!(
                    legacy,
                    Some(
                        calc_func::LegacyPlace::AggregateAtRoot
                            | calc_func::LegacyPlace::AggregateAtRootRepeated
                            | calc_func::LegacyPlace::AggregateUnderArray
                            | calc_func::LegacyPlace::AggregateUnderArrayRepeated
                            | calc_func::LegacyPlace::AggregateAtRootTwice
                            | calc_func::LegacyPlace::AggregateRootArrayNested
                            | calc_func::LegacyPlace::AggregateRootArrayNestedLiftReferences
                            | calc_func::LegacyPlace::AggregateIntersectReference
                    )
                ) {
                    match self {
                        Place::Value | Place::Aggregate => Place::Aggregate,
                        Place::Array
                            if matches!(
                                legacy,
                                Some(
                                    calc_func::LegacyPlace::AggregateUnderArray
                                        | calc_func::LegacyPlace::AggregateUnderArrayRepeated
                                )
                            ) =>
                        {
                            Place::ArrayAggregate
                        }
                        _ => Place::Unknown,
                    }
                } else {
                    Place::Unknown
                }
            }
        }
    }
}

/// Show the measured intersections a legacy formula makes explicit in Formula2.
/// The caller tells whether a name shows an `@` ([`name_shows_intersection`]). A missing shape or
/// unmodelled syntax returns None, so the caller can report a typed readback refusal.
pub fn explicit_legacy_intersections(
    text: &str,
    name_shows: impl Fn(&str) -> Option<bool>,
) -> Option<String> {
    let read = Readback::of(text, name_shows, false)?;
    apply_readback_edits(text, read.intersections.into_iter().map(|at| (at, at, "@")).collect())
}

/// The ordinary formula `text`, as it is entered, with the `@` of its LAMBDA bodies. Excel keeps these in the formula and
/// writes them to the file, so that a body without them in a file takes all values: `=SUM(BYROW(B2:D4,LAMBDA(r,SUM(r*2))))`
/// is entered as `=SUM(BYROW(B2:D4,LAMBDA(r,SUM(@r*2))))` (Excel 16.0.20729, engine case shown-lambda-helpers).
/// `None` when it has none.
pub fn with_lambda_intersections(text: &str, name_shows: impl Fn(&str) -> Option<bool>) -> Option<String> {
    if !text.to_ascii_uppercase().contains("LAMBDA") {
        return None;
    }
    let mut read = Readback::of(text, name_shows, true)?;
    read.in_bodies.sort_unstable();
    read.in_bodies.dedup();
    if read.in_bodies.is_empty() {
        return None;
    }
    apply_readback_edits(text, read.in_bodies.into_iter().map(|at| (at, at, "@")).collect())
}

/// The ordinary formula `text` without the `@` of its LAMBDA bodies, as `Range.Formula` gives it.
pub fn without_lambda_intersections(text: &str) -> Option<String> {
    if !text.contains('@') || !text.to_ascii_uppercase().contains("LAMBDA") {
        return None;
    }
    let tree = crate::parse_formula(text);
    let mut todo = vec![(tree.root(), false)];
    let mut edits = Vec::new();
    while let Some((node, inside)) = todo.pop() {
        if let [SyntaxChild::Token(operator), SyntaxChild::Node(_)] = node.children()
            && inside
            && node.kind() == SyntaxKind::PrefixExpr
            && operator.text() == "@"
        {
            edits.push((operator.span().start, operator.span().end(), ""));
        }
        let inside = inside || is_lambda(node);
        todo.extend(node.child_nodes().map(|child| (child, inside)));
    }
    apply_readback_edits(text, edits)
}

/// Whether an ordinary formula shows `@` before a name with this formula, where it takes one value; `None` when the
/// formula is not read. Only one cell and one
/// constant show none: `=Grid!$A$1*2`, OFFSET, several areas and the name of another name show it, whatever they give
/// (Excel 16.0.20729, engine cases nametext-kinds-*).
pub fn name_shows_intersection(formula: &str) -> Option<bool> {
    let tree = crate::parse_formula(formula);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let mut formula = tree.expression()?;
    // A deleted cell is an error on its sheet.
    if formula.kind() == SyntaxKind::QualifiedReferenceExpr
        && let Some(cell) = formula.child_nodes().last()
        && cell.kind() == SyntaxKind::ErrorLiteralExpr
    {
        formula = cell;
    }
    let constant = match formula.kind() {
        SyntaxKind::NumberLiteralExpr | SyntaxKind::StringLiteralExpr | SyntaxKind::ErrorLiteralExpr => true,
        SyntaxKind::IdentifierExpr => ["TRUE", "FALSE"].iter().any(|word| formula.text().eq_ignore_ascii_case(word)),
        _ => false,
    };
    Some(!constant && spelled_reference_is_range(formula) != Some(false))
}

/// Read a cell or rectangle's syntactic shape without evaluating its values.
/// A one-cell rectangle still takes an explicit intersection in Formula2.
pub(super) fn spelled_reference_is_range(node: &SyntaxNode) -> Option<bool> {
    use crate::reference::{ReferenceNotation, is_cell_callee};
    // `A!A!A!A1` holds each qualifier in the next.
    let mut node = node;
    while node.kind() == SyntaxKind::QualifiedReferenceExpr {
        node = node.child_nodes().last()?;
    }
    match node.kind() {
        SyntaxKind::IdentifierExpr if is_cell_callee(&node.text(), ReferenceNotation::A1) => {
            Some(false)
        }
        SyntaxKind::RangeExpr
            if node.child_nodes().count() == 2
                && node
                    .child_nodes()
                    .all(|part| spelled_reference_is_range(part) == Some(false)) =>
        {
            Some(true)
        }
        // Whole columns or rows: `=TYPE(@A:A)`, and `=INDEX(B:B,MATCH("k3",A:A,0))/7` without one (Excel 16.0.20527 and
        // capture dc_l10u).
        SyntaxKind::RangeExpr => crate::array_form::address_axes(&node.text()).map(|_| true),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Scalar,
    Range,
    Array,
    /// One value or several, which no answer of Excel's tells: `=INDEX(B1:B3,MATCH(..))` where one value is taken. As
    /// an argument that takes several it shows no `@` either way.
    Untold,
}

impl Shape {
    fn reference(range: bool) -> Self {
        if range { Self::Range } else { Self::Scalar }
    }

    fn intersects(self, admission: Admission) -> Option<bool> {
        match (self, admission) {
            (Self::Scalar, _) | (_, Admission::Lift | Admission::LiftUnlessHeld) => Some(false),
            (Self::Range, Admission::IntersectAll | Admission::IntersectReferences)
            | (Self::Array, Admission::IntersectAll) => Some(true),
            (Self::Array, Admission::IntersectReferences) => Some(false),
            (Self::Untold, _) | (_, Admission::Refuse) => None,
        }
    }
}

/// Excel 20625 (dc-mlhgn). For INDIRECT("A1#") the expression's
/// potential to spill can differ from its saved form. Follow the same
/// shape walk without inserting legacy intersections. Unresolved names
/// and other unknown shapes leave the authored form in charge.
pub(super) fn indirect_spill_anchor(expression: &SyntaxNode) -> Option<bool> {
    let mut reader = Readback {
        indirect: true,
        name_is_range: |_: &str| None,
        variables: Vec::new(),
        intersections: Vec::new(),
        entered: false,
        in_bodies: Vec::new(),
        visits: 0,
    };
    let shape = reader.visit(expression, Place::Array, Admission::Lift, 0)?;
    Some(shape != Shape::Scalar)
}

struct Readback<F> {
    indirect: bool,
    name_is_range: F,
    /// The LET variables in scope, the innermost last, what each holds, and whether that is sure to select one row
    /// or column of INDEX.
    variables: Vec<(String, Shape, bool)>,
    intersections: Vec<usize>,
    /// Whether the formula is entered, so that its LAMBDA bodies get an `@` where they take one value, and where those are.
    /// Later each has its own in the text.
    entered: bool,
    in_bodies: Vec<usize>,
    /// How many parts were looked at.
    visits: usize,
}

impl<F: Fn(&str) -> Option<bool>> Readback<F> {
    /// The ordinary formula `text` read; `None` when it is not known for all of it.
    fn of(text: &str, name_is_range: F, entered: bool) -> Option<Self> {
        let tree = crate::parse_formula(text);
        if !tree.diagnostics().is_empty() {
            return None;
        }
        let mut read = Self {
            indirect: false,
            name_is_range,
            variables: Vec::new(),
            intersections: Vec::new(),
            entered,
            in_bodies: Vec::new(),
            visits: 0,
        };
        read.visit(tree.expression()?, Place::Value, Admission::IntersectAll, 0)?;
        Some(read)
    }

    /// The shape of what `node` gives at its place, with the `@` of the parts below it noted.
    ///
    /// A part whose shape isn't known here shows none itself and takes none from the rest of the formula.
    fn visit(
        &mut self,
        node: &SyntaxNode,
        place: Place,
        admission: Admission,
        depth: usize,
    ) -> Option<Shape> {
        if depth > 128 {
            return None;
        }
        self.visits += 1;
        let before = self.visits;
        if let Some(shape) = self.known(node, place, admission, depth) {
            return Some(shape);
        }
        if self.indirect {
            return None;
        }
        // The parts of a call are seen before its own shape is asked; those of any other part aren't yet.
        if self.visits == before {
            let parts = match node.children() {
                [SyntaxChild::Token(_), SyntaxChild::Node(arguments)] if node.kind() == SyntaxKind::CallExpr => arguments,
                _ => node,
            };
            for part in parts.child_nodes() {
                self.visit(part, place, Admission::Lift, depth + 1)?;
            }
        }
        Some(Shape::Untold)
    }

    fn known(
        &mut self,
        node: &SyntaxNode,
        place: Place,
        admission: Admission,
        depth: usize,
    ) -> Option<Shape> {
        use SyntaxKind::*;
        if depth > 128 {
            return None;
        }
        // `Sales[Qty]` is a range and `Sales[@Qty]` one cell.
        let table = matches!(node.kind(), IdentifierExpr | PostfixExpr).then(|| crate::reference::structured_axes(&node.text())).flatten();
        let shape = match node.kind() {
            _ if table.is_some() => Shape::reference(table != Some((false, false))),
            NumberLiteralExpr | StringLiteralExpr | ErrorLiteralExpr | OmittedArgExpr => {
                Shape::Scalar
            }
            ArrayLiteralExpr => Shape::Array,
            IdentifierExpr => {
                let name = node.text();
                if name.eq_ignore_ascii_case("TRUE") || name.eq_ignore_ascii_case("FALSE") {
                    Shape::Scalar
                } else if let Some((_, held, _)) =
                    self.variables.iter().rev().find(|(variable, ..)| variable.eq_ignore_ascii_case(&name))
                {
                    *held
                } else {
                    Shape::reference(
                        spelled_reference_is_range(node).or_else(|| (self.name_is_range)(&name))?,
                    )
                }
            }
            // What a function gives as an end, `A1:INDEX(A1:A3,3)`, is a range too.
            RangeExpr if !self.indirect && spelled_reference_is_range(node).is_none() => {
                for end in node.child_nodes() {
                    self.visit(end, place, Admission::Lift, depth + 1)?;
                }
                Shape::Range
            }
            RangeExpr | QualifiedReferenceExpr => {
                Shape::reference(spelled_reference_is_range(node)?)
            }
            PostfixExpr if node.text().ends_with('#') => {
                spelled_reference_is_range(node.child_nodes().next()?)?;
                // Taken whole, without `@`: `=SUM(B2#*D2#)`, `=TYPE(B2#)`, `=SUM(TRANSPOSE(B2#))` (Excel 16.0.20729,
                // engine cases ms-typehash-*). At the root it is a range, `=@B2#`.
                if admission == Admission::IntersectReferences { Shape::Array } else { Shape::Range }
            }
            GroupingExpr if self.indirect => {
                self.visit(node.child_nodes().next()?, place, admission, depth + 1)?
            }
            // Several areas and what two ranges share, as an argument that takes them.
            UnionExpr | IntersectionExpr if !self.indirect => {
                for part in node.child_nodes() {
                    self.visit(part, place, Admission::Lift, depth + 1)?;
                }
                Shape::Untold
            }
            // `=@CELL("address",(B1:B3 B2:B3))` and `=@CELL("address",INDIRECT("B"&(C1-1)))` (Excel 16.0.20729, engine
            // cases ms-reftext-reference and -lookup). Where Excel puts an `@` for a range in parentheses isn't asked.
            GroupingExpr => {
                let inner = node.child_nodes().next()?;
                // Several areas are no range that is intersected: `=TYPE((A101,A102))`.
                let areas = inner.kind() == UnionExpr && admission == Admission::IntersectReferences;
                let shape = self.visit(inner, place, if areas { Admission::Lift } else { admission }, depth + 1)?;
                return Some(shape);
            }
            CallExpr => self.call(node, place, depth)?,
            InvokeExpr if !self.indirect => self.invoked(node, place, depth)?,
            PrefixExpr if matches!(node.children().first(), Some(SyntaxChild::Token(op)) if op.text() == "@") =>
            {
                self.visit(
                    node.child_nodes().next()?,
                    place,
                    Admission::Lift,
                    depth + 1,
                )?;
                Shape::Scalar
            }
            BinaryExpr | PrefixExpr | PostfixExpr => {
                let mut shape = Shape::Scalar;
                for operand in node.child_nodes() {
                    match self.visit(operand, place.operand(), place.admission(), depth + 1)? {
                        Shape::Scalar => {}
                        Shape::Untold if shape == Shape::Scalar => shape = Shape::Untold,
                        Shape::Untold => {}
                        Shape::Range | Shape::Array => shape = Shape::Array,
                    }
                }
                shape
            }
            _ => return None,
        };
        if shape.intersects(admission)? {
            self.intersections.push(node.span().start);
            return Some(Shape::Scalar);
        }
        Some(shape)
    }

    /// The shape of what a LET gives. A variable keeps the range it is given, and each use of it as one
    /// value is intersected: `=LET(x,Block,x+1)` shows `x` as `@x`, `=LET(x,Block,SUM(x))` stays, and a
    /// LET that gives a range is intersected itself, `=@LET(x,Block,x)` (Excel 16.0.20625; dc-v3ikr.27).
    fn variables_and_result(&mut self, args: &SyntaxNode, place: Place, depth: usize) -> Option<Shape> {
        let args: Vec<_> = args.child_nodes().collect();
        let (result, pairs) = args.split_last()?;
        if pairs.is_empty() || pairs.len() % 2 != 0 {
            return None;
        }
        for pair in pairs.chunks_exact(2) {
            let held = self.visit(pair[1], place, Admission::Lift, depth + 1)?;
            let one = self.selects_one(pair[1]);
            self.variables.push((pair[0].text().trim().to_owned(), held, one));
        }
        self.visit(result, place, Admission::Lift, depth + 1)
    }

    /// What a LAMBDA called where it is written gives: several values for all that is known, `=@LAMBDA(x,@x+1)(B2#)`.
    /// Its body is read with each parameter a range: `=@LAMBDA(x,SUM(@x+1))(B2:B4)` and
    /// `=@LAMBDA(x,TYPE(@x))(B2#)` (Excel 16.0.20729, engine cases shown-spill, ms-typehash-parameter and -lambda).
    fn invoked(&mut self, node: &SyntaxNode, place: Place, depth: usize) -> Option<Shape> {
        let [SyntaxChild::Node(callee), SyntaxChild::Node(args)] = node.children() else {
            return None;
        };
        if !self.lambda_body(callee, depth)? {
            self.visit(callee, Place::Unknown, Admission::Lift, depth + 1)?;
        }
        for argument in args.child_nodes() {
            self.visit(argument, place, Admission::Lift, depth + 1)?;
        }
        // It may be cells: `=SUM(@LAMBDA(x,x)(B2:B4)*2)`, and `=SUMPRODUCT(LAMBDA(x,@x*2)(B2:B4))`.
        Some(Shape::Range)
    }

    /// Read the body of the LAMBDA `node` as a formula of its own, whatever takes what it gives; false when `node` is no
    /// LAMBDA.
    fn lambda_body(&mut self, node: &SyntaxNode, depth: usize) -> Option<bool> {
        let [SyntaxChild::Token(name), SyntaxChild::Node(args)] = node.children() else {
            return Some(false);
        };
        if node.kind() != SyntaxKind::CallExpr || !name.text().eq_ignore_ascii_case("LAMBDA") {
            return Some(false);
        }
        let args: Vec<_> = args.child_nodes().collect();
        let (body, parameters) = args.split_last()?;
        let before = self.intersections.len();
        let scope = self.variables.len();
        for parameter in parameters {
            let name = parameter.text();
            let name = name.trim().trim_start_matches('[').trim_end_matches(']').to_owned();
            // In a formula that is held, the `@` of a parameter is in its text, and that of a range is not.
            self.variables.push((name, if self.entered { Shape::Range } else { Shape::Scalar }, false));
        }
        let read = self.visit(body, Place::Value, Admission::Lift, depth + 1);
        self.variables.truncate(scope);
        self.in_bodies.extend_from_slice(&self.intersections[before..]);
        read.map(|_| true)
    }

    /// Whether the one value `node` gives is sure to be a row or column of its own for INDEX: a number of at least 1,
    /// what MATCH gives, or a LET variable that holds one of these.
    fn selects_one(&self, node: &SyntaxNode) -> bool {
        match node.kind() {
            SyntaxKind::GroupingExpr => node.child_nodes().next().is_some_and(|inner| self.selects_one(inner)),
            SyntaxKind::NumberLiteralExpr => {
                calc_func::number_literal(node.text().trim()).is_some_and(|number| number >= 1.0)
            }
            SyntaxKind::IdentifierExpr => {
                let name = node.text();
                self.variables.iter().rev().find(|(variable, ..)| variable.eq_ignore_ascii_case(&name)).is_some_and(|held| held.2)
            }
            SyntaxKind::CallExpr => matches!(node.children(), [SyntaxChild::Token(name), SyntaxChild::Node(_)]
                if calc_catalogue::file_shape_rule(&name.text().to_ascii_uppercase()) == calc_catalogue::FileShapeRule::GivesPosition),
            _ => false,
        }
    }

    /// A call of an add-in's or a VBA function can give an array, and takes its own arguments whole:
    /// `=@Own(D1:D2)`, `=1+@Own()`, `=SUM(Own(2,2))` (Excel 16.0.20729).
    fn own_function(&mut self, name: &str, args: &SyntaxNode, depth: usize) -> Option<Shape> {
        if self.indirect || name.starts_with("_XLFN.") {
            return None;
        }
        for argument in args.child_nodes() {
            self.visit(argument, Place::Unknown, Admission::Lift, depth + 1)?;
        }
        Some(Shape::Array)
    }

    fn call(&mut self, node: &SyntaxNode, place: Place, depth: usize) -> Option<Shape> {
        use calc_catalogue::{
            FileShapeRule, LegacyPlace, Lifting, LiftingMode, LiftingOrigin, file_shape_rule, parameter_lifting,
        };
        let [SyntaxChild::Token(name), SyntaxChild::Node(args)] = node.children() else {
            return None;
        };
        let name = name.text().to_ascii_uppercase();
        if name == "LET" && !self.indirect {
            let scope = self.variables.len();
            let shape = self.variables_and_result(args, place, depth);
            self.variables.truncate(scope);
            return shape;
        }
        let Some(entry) = calc_catalogue::named(&name) else {
            return self.own_function(&name, args, depth);
        };
        let file_form = entry.file_form()?;
        let lazy = entry.demand().is_lazy();
        let args: Vec<_> = args.child_nodes().collect();
        let mut shapes = Vec::with_capacity(args.len());
        for (position, argument) in args.iter().enumerate() {
            if self.indirect {
                shapes.push(self.visit(argument, Place::Array, Admission::Lift, depth + 1)?);
                continue;
            }
            // What a function hands to a LAMBDA is a parameter there: `=@REDUCE(0,A1:A3,LAMBDA(a,b,@a+@b))`,
            // `=CONCAT(MAP({1,2,3},LAMBDA(x,@x*2)))`, `=SUM(BYROW(B2:D4,LAMBDA(r,SUM(@r*2))))` (Excel 16.0, captures
            // f3_arrays and dc_10y, engine case shown-lambda-helpers).
            if self.lambda_body(argument, depth + 1)? {
                shapes.push(Shape::Scalar);
                continue;
            }
            let class = entry.parameter(position).map(|parameter| parameter.class);
            let under = place.argument(&name, position, class, lazy);
            let legacy =
                LegacyPlace::for_grouped_position(entry.parameters(), entry.groups(), position);
            // What SWITCH and IFS choose is not intersected where several values are taken:
            // `=COUNT(SWITCH(ISNA(A1),TRUE,B1:B3,A1))` (Excel 16.0.20729, engine case ms-emptybranch-different).
            let chosen = match entry.traits().paired_result {
                calc_catalogue::PairedResult::None => false,
                calc_catalogue::PairedResult::Odd => position % 2 == 1,
                calc_catalogue::PairedResult::EvenAfterSelector => {
                    position >= 2 && (position % 2 == 0 || position + 1 == args.len())
                }
            };
            let admission = if chosen && matches!(place, Place::Aggregate | Place::Array) {
                Admission::Lift
            } else if is_xlookup(argument) && class != Some(ParameterClass::Value) {
                // `=TYPE(XLOOKUP(A2,A1:A3,B1:C3))` is 64 and `=SUM(TRANSPOSE(XLOOKUP(A2,A1:A3,B1:C3)))` adds both
                // (Excel 16.0.20729, both without `@`).
                Admission::Lift
            } else if legacy == LegacyPlace::IntersectReference && place == Place::Value && fills_from_cell(argument) {
                // `=COUNTIF(B2#,@B2#)`, `=SUM(COUNTIF(B2#,B2#))` (Excel 16.0.20729, engine cases shown-spill and
                // shown-lambda-helpers).
                Admission::IntersectAll
            } else if !lazy && legacy.intersects_reference(place == Place::Array) {
                Admission::IntersectReferences
            } else if class == Some(ParameterClass::Value) {
                under.admission()
            } else {
                Admission::Lift
            };
            // An Analysis ToolPak function answers #VALUE! for a range where it takes one value and
            // intersects nothing, so Excel shows no `@` there: `=EDATE(A1:A3,B1)`,
            // `=EOMONTH(A1:A3,B1)` (16.0.20729, engine cases creator-lift-edate and -eomonth).
            let refused = class == Some(ParameterClass::Value)
                && parameter_lifting(entry, position, LiftingMode::Dynamic, LiftingOrigin::Range)
                    == Some(Lifting::Rejected);
            let one_choice = admission == Admission::IntersectReferences
                && calc_catalogue::arguments::takes_one_choice(entry.spelling(), position)
                && gives_a_choice(argument);
            let shape = self.visit(argument, under, if refused || one_choice { Admission::Lift } else { admission }, depth + 1)?;
            shapes.push(match shape {
                Shape::Range if refused => Shape::Scalar,
                // Nor before a call that gives a range: `=EDATE(OFFSET(A1,0,0,3),B1)` (engine case toolpak-shown).
                Shape::Array if refused && gives_reference(argument) => Shape::Scalar,
                Shape::Array if refused && shape.intersects(admission)? => {
                    self.intersections.push(argument.span().start);
                    Shape::Scalar
                }
                Shape::Range if is_xlookup(argument) => Shape::Array,
                Shape::Range | Shape::Array | Shape::Untold if one_choice => {
                    self.intersections.push(argument.span().start);
                    Shape::Scalar
                }
                shape => shape,
            });
        }
        if self.indirect && name == "OFFSET" {
            // A cell with literal unit dimensions stays scalar. A computed
            // dimension can resize even if its present value is one.
            let fixed = shapes.iter().all(|s| *s == Shape::Scalar)
                && args.iter().skip(3).all(|arg| {
                    let mut dimension = *arg;
                    while dimension.kind() == SyntaxKind::GroupingExpr {
                        let Some(inner) = dimension.child_nodes().next() else { return false };
                        dimension = inner;
                    }
                    dimension.kind() == SyntaxKind::NumberLiteralExpr
                        && calc_func::number_literal(dimension.text().trim()) == Some(1.0)
                });
            return Some(Shape::reference(!fixed));
        }
        if file_shape_rule(&name) == FileShapeRule::IndexNumbers {
            if self.indirect && shapes.first() == Some(&Shape::Array) {
                // A single selector on an array constant can return a row,
                // even for a vector. Arithmetic on a range already lifts.
                if args.first()?.kind() != SyntaxKind::ArrayLiteralExpr {
                    return None;
                }
                if args.len() == 2 {
                    return Some(Shape::Array);
                }
            }
            // One selector over a computed array gives a row of it: `=@INDEX(D1:D3+0,2)` (Excel 16.0.20729, engine
            // case ms-criteriaform-index).
            if args.len() == 2 && shapes[0] == Shape::Array && args[0].kind() != SyntaxKind::ArrayLiteralExpr
                // TRIMRANGE gives cells: `=ROW(INDEX(TRIMRANGE(A1:A6),1))` (engine case creator-trim-ref).
                && !gives_trimmed_range(args[0])
            {
                return Some(Shape::Array);
            }
            if self.indirect {
                let numbers = args
                    .get(1..)?
                    .iter()
                    .map(|arg| arg.text().parse::<f64>().ok())
                    .collect::<Option<Vec<_>>>()?;
                if numbers.iter().any(|n| *n < 1.0) {
                    return None;
                }
                return Some(Shape::Scalar);
            }
            // Only a number of at least 1 and MATCH are sure to select one row or column, as for the form a file
            // stores (see `array_form`). `=INDEX(B:B,MATCH("k3",A:A,0))/7` shows no `@`, and
            // `=@INDEX(A1:C3,INDEX(A1:C3,1,2),1)` and `=@INDEX(A1:A4,0)` do (Excel 16.0, capture dc_l10u).
            let selectors = 1..args.len().min(3);
            let one = |at: usize| shapes[at] == Shape::Scalar && self.selects_one(args[at]);
            if selectors.clone().all(one) {
                return Some(Shape::Scalar);
            }
            if selectors.clone().any(|at| shapes[at] == Shape::Array) {
                return Some(Shape::Untold);
            }
            let areas = matches!(args[0].kind(), SyntaxKind::UnionExpr | SyntaxKind::IntersectionExpr | SyntaxKind::GroupingExpr);
            return Some(if shapes[0] == Shape::Untold && areas { Shape::Range } else { shapes[0] });
        }
        if self.indirect {
            let array = file_form.base(args.len())? || shapes.iter().enumerate().any(|(i, shape)| {
                *shape != Shape::Scalar && calc_catalogue::file_form_lifts_range(entry, file_form, i)
            });
            return Some(if array { Shape::Array } else { Shape::Scalar });
        }
        // IF gives the range of its branch: `=@IF(TRUE,Block)` (Excel 16.0.20625; dc-v3ikr.27), and CHOOSE that of
        // its choice. What IFS and SWITCH give is taken whole (`gives_a_value` in compile.rs).
        if matches!(&*name, "IF" | "CHOOSE")
            && shapes.first() == Some(&Shape::Scalar)
            && shapes.contains(&Shape::Range)
            && !shapes.contains(&Shape::Array)
        {
            return Some(Shape::Range);
        }
        if entry.traits().intersect_legacy_result && shapes.contains(&Shape::Range) {
            if place != Place::Array {
                self.intersections.push(node.span().start);
                return Some(Shape::Scalar);
            }
            return Some(Shape::Array);
        }
        // A trimmed range is a range. What TAKE and DROP give is taken whole: `=SUM(TAKE(B2:B4,3)+1)` adds three cells
        // and shows no `@` (Excel 16.0.20729, engine cases ms-typehash-take and -drop).
        if name == "TRIMRANGE" && shapes.first() == Some(&Shape::Range)
            && shapes[1..].iter().all(|shape| *shape == Shape::Scalar)
        {
            return Some(Shape::Range);
        }
        let several = file_form.base(args.len())?;
        // OFFSET and INDIRECT give cells: `=TYPE(@OFFSET(A101,0,0,3,1))`,
        // `=SUM(TRANSPOSE(@OFFSET(A101,0,0,3,1)))` (Excel 16.0.20527). An array of rows or of texts gives an array.
        if gives_reference(node) {
            let offset = file_shape_rule(&name) == FileShapeRule::OffsetSize;
            let block = if offset {
                // One cell where the height and the width are written as 1, or not given over one cell (measured,
                // see `array_form`).
                let one = |size: usize| {
                    args.get(size).map_or(shapes.first() == Some(&Shape::Scalar), |size| written_number(size) == Some(1.0))
                };
                !(one(3) && one(4))
            } else {
                several
            };
            if shapes[usize::from(offset)..].iter().all(|shape| *shape == Shape::Scalar) {
                return Some(Shape::reference(block));
            }
        }
        if several {
            return Some(Shape::Array);
        }
        let mut lifted = shapes.iter().enumerate().filter(|(index, shape)| {
            **shape != Shape::Scalar && calc_catalogue::file_form_lifts_range(entry, file_form, *index)
                // TYPE intersects a range there and takes a computed array whole, for one answer.
                && !(**shape == Shape::Array
                    && LegacyPlace::for_grouped_position(entry.parameters(), entry.groups(), *index).intersects_reference(false)
                    && parameter_lifting(entry, *index, LiftingMode::Dynamic, LiftingOrigin::Array) == Some(Lifting::Whole)
                    && (is_xlookup(args[*index]) || !may_give_reference(args[*index])))
        });
        if let Some((index, first)) = lifted.next() {
            // XLOOKUP over a line of keys gives one cell of a line, whichever way the two lie, and a line of a block.
            if index > 0 && calc_catalogue::file_shape_rule(&name) == calc_catalogue::FileShapeRule::LookupRange {
                let axes = |at: usize| args.get(at).filter(|_| shapes[at] == Shape::Range).and_then(|arg| crate::array_form::address_axes(&arg.text()));
                return Some(match (axes(1), axes(2)) {
                    // `=@XLOOKUP(A1,A1:A4,D1:D4,E1:E4)` (Excel 16.0.20729, engine case shown-kinds).
                    _ if shapes[3..].iter().any(|shape| matches!(shape, Shape::Range | Shape::Array)) => Shape::Array,
                    _ if shapes[3..].contains(&Shape::Untold) => Shape::Untold,
                    (Some((rows, columns)), Some((down, across))) if rows != columns => Shape::reference(down && across),
                    _ => Shape::Untold,
                });
            }
            return Some(if *first == Shape::Untold || lazy && *first != Shape::Array { Shape::Untold } else { Shape::Array });
        }
        Some(if lazy && shapes.contains(&Shape::Untold) { Shape::Untold } else { Shape::Scalar })
    }
}

/// The number `node` is written as, in parentheses or not.
fn written_number(node: &SyntaxNode) -> Option<f64> {
    match node.kind() {
        SyntaxKind::GroupingExpr => written_number(node.child_nodes().next()?),
        SyntaxKind::NumberLiteralExpr => calc_func::number_literal(node.text().trim()),
        _ => None,
    }
}

/// Whether `node`, which has more than one value, may be a reference and not a computed array.
fn may_give_reference(node: &SyntaxNode) -> bool {
    match (node.kind(), node.children()) {
        (SyntaxKind::GroupingExpr, _) => node.child_nodes().any(may_give_reference),
        (SyntaxKind::BinaryExpr | SyntaxKind::PrefixExpr | SyntaxKind::PostfixExpr | SyntaxKind::ArrayLiteralExpr, _) => false,
        (SyntaxKind::CallExpr, [SyntaxChild::Token(name), SyntaxChild::Node(_)]) => {
            calc_catalogue::named(name.text()).is_none_or(|entry| entry.result().may_be_reference_or_callable())
        }
        _ => true,
    }
}

/// Whether `node` is a LAMBDA that an ordinary formula gives to a function.
pub(super) fn is_lambda(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::CallExpr
        && matches!(node.children(), [SyntaxChild::Token(name), SyntaxChild::Node(_)]
            if name.text().to_ascii_uppercase().trim_start_matches("_XLFN.") == "LAMBDA")
}

/// Whether `node` is the spill of a cell, `B2#`.
pub(super) fn fills_from_cell(node: &SyntaxNode) -> bool {
    match node.kind() {
        SyntaxKind::GroupingExpr => node.child_nodes().next().is_some_and(fills_from_cell),
        SyntaxKind::PostfixExpr => node.text().ends_with('#'),
        SyntaxKind::CallExpr => matches!(node.children(), [SyntaxChild::Token(name), SyntaxChild::Node(_)]
            if name.text().to_ascii_uppercase().ends_with("ANCHORARRAY")),
        _ => false,
    }
}

/// Whether `node` is a call of XLOOKUP. Its range is taken as an array is where another function intersects references.
fn is_xlookup(node: &SyntaxNode) -> bool {
    matches!(node.children(), [SyntaxChild::Token(name), SyntaxChild::Node(_)]
        if node.kind() == SyntaxKind::CallExpr
            && super::without_prefix(name.text(), calc_catalogue::FUTURE_FUNCTION_PREFIX).unwrap_or(name.text()).eq_ignore_ascii_case("XLOOKUP"))
}

/// Whether `node` is a call of IF or CHOOSE.
pub(super) fn gives_a_choice(node: &SyntaxNode) -> bool {
    match (node.kind(), node.children()) {
        (SyntaxKind::GroupingExpr, _) => node.child_nodes().next().is_some_and(gives_a_choice),
        (SyntaxKind::CallExpr, [SyntaxChild::Token(name), SyntaxChild::Node(_)]) => {
            ["IF", "CHOOSE"].iter().any(|function| name.text().eq_ignore_ascii_case(function))
        }
        _ => false,
    }
}

/// Whether `node` is a call of OFFSET or INDIRECT, whose result is a reference.
fn gives_reference(node: &SyntaxNode) -> bool {
    matches!(node.children(), [SyntaxChild::Token(name), SyntaxChild::Node(_)]
        if node.kind() == SyntaxKind::CallExpr
            && ["OFFSET", "INDIRECT"].iter().any(|function| name.text().eq_ignore_ascii_case(function)))
}

/// Whether what `node` gives is a range that TRIMRANGE trimmed, also as the choice of a function that hands on a range.
fn gives_trimmed_range(node: &SyntaxNode) -> bool {
    match (node.kind(), node.children()) {
        (SyntaxKind::GroupingExpr, _) => node.child_nodes().any(gives_trimmed_range),
        (SyntaxKind::CallExpr, [SyntaxChild::Token(name), SyntaxChild::Node(args)]) => {
            let is = |function: &str| name.text().eq_ignore_ascii_case(function);
            is("TRIMRANGE")
                || ["IF", "IFS", "IFERROR", "IFNA", "CHOOSE", "SWITCH", "LET"].into_iter().any(is)
                    && args.child_nodes().any(gives_trimmed_range)
        }
        _ => false,
    }
}

/// The range operator of a trimmed range a file stores as a call: `C1:.C20` as `_xlfn._TRO_TRAILING(C1:C20)`.
fn trim_operator(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_uppercase().as_str() {
        "_XLFN._TRO_LEADING" => ".:",
        "_XLFN._TRO_TRAILING" => ":.",
        "_XLFN._TRO_ALL" => ".:.",
        _ => return None,
    })
}

/// Spell the saved worksheet calls for intersection, spill and trimmed ranges as their display operators.
pub fn display_saved_reference_operators(text: &str) -> String {
    let has_operator = |prefix: &[u8]| {
        text.as_bytes()
            .windows(prefix.len())
            .any(|w| w.eq_ignore_ascii_case(prefix))
    };
    if ![&b"_xlfn.SINGLE"[..], b"_xlfn.ANCHORARRAY", b"_xlfn._TRO_"].into_iter().any(has_operator) {
        return text.to_owned();
    }
    let tree = crate::parse_formula(text);
    if !tree.diagnostics().is_empty() {
        return text.to_owned();
    }
    let mut edits = Vec::new();
    let mut todo = vec![tree.root()];
    while let Some(node) = todo.pop() {
        todo.extend(node.child_nodes());
        let [SyntaxChild::Token(name), SyntaxChild::Node(args)] = node.children() else {
            continue;
        };
        if node.kind() != SyntaxKind::CallExpr {
            continue;
        }
        let [
            SyntaxChild::Token(open),
            SyntaxChild::Node(operand),
            SyntaxChild::Token(close),
        ] = args.children()
        else {
            continue;
        };
        if name.text().eq_ignore_ascii_case("_xlfn.SINGLE")
            && takes_intersection_mark(operand)
        {
            edits.push((name.span().start, open.span().end(), "@"));
            edits.push((close.span().start, close.span().end(), ""));
        } else if name.text().eq_ignore_ascii_case("_xlfn.ANCHORARRAY")
            && takes_spill_mark(operand)
        {
            edits.push((name.span().start, open.span().end(), ""));
            edits.push((close.span().start, close.span().end(), "#"));
        } else if let Some(trimmed) = trim_operator(name.text())
            && operand.kind() == SyntaxKind::RangeExpr
            && let [SyntaxChild::Node(_), SyntaxChild::Token(colon), SyntaxChild::Node(_)] = operand.children()
        {
            edits.push((name.span().start, open.span().end(), ""));
            edits.push((colon.span().start, colon.span().end(), trimmed));
            edits.push((close.span().start, close.span().end(), ""));
        }
    }
    apply_readback_edits(text, edits).unwrap_or_else(|| text.to_owned())
}

/// Whether `@operand` reads as the one value of the whole operand: a reference, a name, a call or anything in
/// parentheses, as in `=@(Rng*1)` and `=@LAMBDA(x,x+1)(2)` (Excel 16.0.20625; dc-vpp2p).
fn takes_intersection_mark(operand: &SyntaxNode) -> bool {
    match operand.kind() {
        SyntaxKind::IdentifierExpr
        | SyntaxKind::QualifiedReferenceExpr
        | SyntaxKind::SheetSpan3DReferenceExpr
        | SyntaxKind::RangeExpr
        | SyntaxKind::TrimRangeExpr
        | SyntaxKind::CallExpr
        | SyntaxKind::InvokeExpr
        | SyntaxKind::GroupingExpr => true,
        SyntaxKind::PostfixExpr => operand.text().ends_with('#'),
        _ => false,
    }
}

/// Whether `operand#` reads as the operand's spill: one cell, a name, a call of a function, or `#REF!` where the
/// cell was deleted, which Excel 16.0.20625 shows as `#REF!#` (dc-v3ikr.8).
fn takes_spill_mark(operand: &SyntaxNode) -> bool {
    let mut last = operand;
    while last.kind() == SyntaxKind::QualifiedReferenceExpr {
        let Some(inner) = last.child_nodes().last() else { return false };
        last = inner;
    }
    match last.kind() {
        SyntaxKind::ErrorLiteralExpr => last.text().eq_ignore_ascii_case("#REF!"),
        SyntaxKind::IdentifierExpr => !last.text().contains('['),
        SyntaxKind::CallExpr => !last.text().to_ascii_uppercase().starts_with("_XLFN."),
        _ => false,
    }
}

/// Drop an explicit intersection on a whole-formula rectangle for the legacy Formula getter.
pub fn display_legacy_formula(text: &str) -> String {
    let shown = display_saved_reference_operators(text);
    if let Some(body) = shown.strip_prefix('=')
        && body.trim_start().starts_with('@')
    {
        let tree = crate::parse_formula(&shown);
        if let Some(node) = tree.expression()
            && node.kind() == SyntaxKind::PrefixExpr
            && let [SyntaxChild::Token(operator), SyntaxChild::Node(operand)] = node.children()
            && operator.text() == "@"
            && spelled_reference_is_range(operand) == Some(true)
        {
            return apply_readback_edits(
                &shown,
                vec![(operator.span().start, operator.span().end(), "")],
            )
            .unwrap_or(shown);
        }
    }
    shown
}

/// `text` with each edit's units, from its first to the one before its second, replaced. The
/// positions are a syntax token's: UTF-16 units, not bytes of `text`.
pub(super) fn apply_readback_edits(
    text: &str,
    mut edits: Vec<(usize, usize, &str)>,
) -> Option<String> {
    if edits.is_empty() {
        return Some(text.to_owned());
    }
    let mut units: Vec<_> = text.encode_utf16().collect();
    edits.sort_unstable_by_key(|&(start, _, _)| start);
    for (start, end, replacement) in edits.into_iter().rev() {
        units.splice(start..end, replacement.encode_utf16());
    }
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Entering an ordinary formula writes the `@` of its LAMBDA bodies, and `Range.Formula` leaves them out again
    /// (Excel 16.0.20729, engine case shown-lambda-helpers).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_entered_lambda_gets_its_intersections() {
        for (text, entered) in [
            ("SUM(BYROW(B2:D4,LAMBDA(r,SUM(r*2))))", "SUM(BYROW(B2:D4,LAMBDA(r,SUM(@r*2))))"),
            ("SUM(MAP(B2:B4,LAMBDA(x,x+C2:C4)))", "SUM(MAP(B2:B4,LAMBDA(x,@x+@C2:C4)))"),
            ("LAMBDA(x,LAMBDA(y,x+y)(B2:B4))(C2:C4)", "LAMBDA(x,LAMBDA(y,@x+@y)(B2:B4))(C2:C4)"),
        ] {
            assert_eq!(with_lambda_intersections(text, |_| None).as_deref(), Some(entered));
            assert_eq!(with_lambda_intersections(entered, |_| None), None);
            assert_eq!(without_lambda_intersections(entered).as_deref(), Some(text));
        }
        for text in ["SUM(B2:B4*2)", "SUM(LAMBDA(x,x)(B2:B4)*2)", "REDUCE({1,2},B2:B4,LAMBDA(a,b,VSTACK(a,b*2)))"] {
            assert_eq!(with_lambda_intersections(text, |_| None), None, "{text}");
        }
    }

    /// Several keys leave one row or column of the block that XLOOKUP returns from, and one cell of a line. A row of keys
    /// over a column of results counts as one cell too, as it does where a formula is entered.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn xlookup_gives_one_cell_or_a_line_as_its_ranges_lie() {
        let shown = |text: &str| explicit_legacy_intersections(text, |_| None);
        for (text, expected) in [
            ("XLOOKUP(A2,A1:A2,B1:B2)", "XLOOKUP(A2,A1:A2,B1:B2)"),
            ("XLOOKUP(A1:A2,A1:A2,B1:B2)", "XLOOKUP(@A1:A2,A1:A2,B1:B2)"),
            ("XLOOKUP(A1:A2,$A$1:$A$2,Data!B1:B2,0)*2", "XLOOKUP(@A1:A2,$A$1:$A$2,Data!B1:B2,0)*2"),
            ("XLOOKUP(A1:B1,A1:B1,A2:B2)", "XLOOKUP(@A1:B1,A1:B1,A2:B2)"),
            ("XLOOKUP(E2,C1:E1,$C$7:C11)", "XLOOKUP(E2,C1:E1,$C$7:C11)"),
            ("XLOOKUP(A2,A1:A3,B1:D1)", "XLOOKUP(A2,A1:A3,B1:D1)"),
            ("XLOOKUP(A1:A2,A1:A2,B1:C2)", "@XLOOKUP(@A1:A2,A1:A2,B1:C2)"),
            ("XLOOKUP(A1:B1,A1:B1,A2:B3)", "@XLOOKUP(@A1:B1,A1:B1,A2:B3)"),
            ("SUM(XLOOKUP(A2,A1:A2,B1:C2))", "SUM(XLOOKUP(A2,A1:A2,B1:C2))"),
            ("TYPE(XLOOKUP(A2,A1:A3,B1:C3))", "TYPE(XLOOKUP(A2,A1:A3,B1:C3))"),
            ("SUM(TRANSPOSE(XLOOKUP(A2,A1:A3,B1:C3)))", "SUM(TRANSPOSE(XLOOKUP(A2,A1:A3,B1:C3)))"),
        ] {
            assert_eq!(shown(text).as_deref(), Some(expected), "{text}");
        }
        // One key gives the whole of either direction, and a computed range has no direction here: what such a call gives
        // isn't known, so it is shown as it is written.
        for text in ["XLOOKUP(A2,A1,B1:B2)", "XLOOKUP(A2,A1:A2*1,B1:B2)", "XLOOKUP(A2,A1:B2,C1:D2)"] {
            assert_eq!(shown(text).as_deref(), Some(text));
        }
    }

    /// A part whose shape isn't known takes no `@` from the rest of the formula.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_unknown_part_leaves_the_others_their_at() {
        let shown = |text: &str| explicit_legacy_intersections(text, |_| None);
        for (text, expected) in [
            ("SUM(CHOOSE(1,A1:A3,B1:B3)*2)", "SUM(@CHOOSE(1,A1:A3,B1:B3)*2)"),
            ("SUM(A1:INDEX(A1:A3,3)*2)", "SUM(@A1:INDEX(A1:A3,3)*2)"),
            ("SUM(TAKE(A1:A3,2)*2)", "SUM(TAKE(A1:A3,2)*2)"),
            ("SUM(TRIMRANGE(A1:A3)*2)", "SUM(@TRIMRANGE(A1:A3)*2)"),
            ("SUM(Unknown*2)+SUM(A1:A3*2)", "SUM(Unknown*2)+SUM(@A1:A3*2)"),
            ("SUM(A1:A3*2)+SUM(BYROW(B1:B3,LAMBDA(x,x+A1)))", "SUM(@A1:A3*2)+SUM(BYROW(B1:B3,LAMBDA(x,x+A1)))"),
            ("SUM(A1:A3*2)+SUM(MAP(B1:B3,LAMBDA(x,x+A1:A3)))", "SUM(@A1:A3*2)+SUM(MAP(B1:B3,LAMBDA(x,x+@A1:A3)))"),
            ("SUM(A1:A3*2)+XLOOKUP(1,Keys,Values)", "SUM(@A1:A3*2)+XLOOKUP(1,Keys,Values)"),
            ("Unknown+1", "Unknown+1"),
        ] {
            assert_eq!(shown(text).as_deref(), Some(expected), "{text}");
        }
    }

    /// Whole columns and rows are ranges, wherever they stand in the formula.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn whole_columns_and_rows_are_ranges() {
        let shown = |text: &str| explicit_legacy_intersections(text, |_| None);
        for (text, expected) in [
            ("TYPE(A:A)", "TYPE(@A:A)"),
            ("SUM(Data!$A:$A*2)", "SUM(@Data!$A:$A*2)"),
            ("SUM(1:3*2)", "SUM(@1:3*2)"),
            ("SUM(A:A)", "SUM(A:A)"),
            ("ROUND(INDEX(B:B,MATCH(\"k3\",A:A,0))/7,2)", "ROUND(INDEX(B:B,MATCH(\"k3\",A:A,0))/7,2)"),
            ("VLOOKUP(A1:A3,A:B,2,FALSE)", "VLOOKUP(@A1:A3,A:B,2,FALSE)"),
            ("SUMIFS(B:B,A:A,A1:A3)", "SUMIFS(B:B,A:A,@A1:A3)"),
            ("XLOOKUP(A1:A3,A:A,B:B)", "XLOOKUP(@A1:A3,A:A,B:B)"),
        ] {
            assert_eq!(shown(text).as_deref(), Some(expected), "{text}");
        }
    }

    /// See [`Readback::call`]: a range where a ToolPak function takes one value is not intersected.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_range_a_toolpak_function_refuses_shows_no_at() {
        let shown = |text: &str| explicit_legacy_intersections(text, |_| None);
        for text in ["EDATE(A1:A3,B1)", "EOMONTH(A1:A3,B1)", "EDATE(A1,B1:B3)", "EDATE(OFFSET(A1,0,0,3),B1)"] {
            assert_eq!(shown(text).as_deref(), Some(text));
        }
        assert_eq!(shown("ABS(A1:A3)").as_deref(), Some("ABS(@A1:A3)"));
        assert_eq!(shown("EDATE(ABS(A1:A3),B1)").as_deref(), Some("EDATE(ABS(@A1:A3),B1)"));
    }

    /// One position of a computed array gives a row, so INDEX is marked. TRIMRANGE gives cells, and its name in a text or
    /// below an operator changes nothing.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn index_is_marked_over_a_computed_array_and_not_over_a_trimmed_range() {
        let shown = |text: &str| explicit_legacy_intersections(text, |_| None);
        for text in [
            "INDEX(D1:D3+0,2)",
            "INDEX(D1:D3+N(\"Use TRIMRANGE() later\"),2)",
            "INDEX(TRIMRANGE(D1:D3)+0,2)",
            "INDEX(-TRIMRANGE(D1:D3),2)",
            "INDEX(D1:D3*ROWS(TRIMRANGE(D1:D3)),2)",
            "INDEX((TRIMRANGE(D1:D3)&\"\"),2)",
        ] {
            assert_eq!(shown(text), Some(format!("@{text}")));
        }
        for text in [
            "INDEX(TRIMRANGE(D1:D3),2)",
            "INDEX((TRIMRANGE(D1:D3)),2)",
            "INDEX(IF(TRUE,TRIMRANGE(D1:D3)),2)",
            "ROW(INDEX(TRIMRANGE(A1:A6),1))",
        ] {
            assert_eq!(shown(text).as_deref(), Some(text));
        }
    }

    /// TYPE takes a computed array whole and answers with one number: `=TYPE(VSTACK(B1,2))` (Excel 16.0.20729, engine
    /// case ms-histedit-stack-direct). It intersects a range, and the condition of COUNTIF runs once for each value.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn type_of_a_computed_array_is_one_value() {
        let shown = |text: &str| explicit_legacy_intersections(text, |_| None);
        for text in [
            "TYPE(VSTACK(B1,2))", "TYPE((HSTACK(B1,2)))", "TYPE(SEQUENCE(3))", "TYPE({1,2})", "TYPE({1,2}+1)",
            "TYPE(TRANSPOSE({1,2}))", "TYPE(VSTACK(B1,2))+1", "ABS(TYPE(SEQUENCE(3)))", "IF(TYPE(VSTACK(B1,2))=64,1,2)", "TYPE(B1)",
        ] {
            assert_eq!(shown(text).as_deref(), Some(text));
        }
        assert_eq!(shown("TYPE(B1:B3)").as_deref(), Some("TYPE(@B1:B3)"));
        assert_eq!(shown("COUNTIF(A1:A3,SEQUENCE(2))").as_deref(), Some("@COUNTIF(A1:A3,SEQUENCE(2))"));
        assert_eq!(shown("LEN(VSTACK(B1,2))").as_deref(), Some("LEN(@VSTACK(B1,2))"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn places_follow_the_measured_rows() {
        let r = Some(ParameterClass::ValueOrReference);
        let v = Some(ParameterClass::Value);
        // =SUM(A1:A3*2): intersected below SUM.
        assert_eq!(Place::Value.argument("SUM", 0, r, false), Place::Aggregate);
        assert_eq!(Place::Aggregate.admission(), Admission::IntersectReferences);
        // =SUMPRODUCT(ABS(A1:A3)): lifts below SUMPRODUCT, through ABS.
        let array = Place::Value.argument("SUMPRODUCT", 0, r, false);
        assert_eq!(array, Place::Array);
        assert_eq!(array.argument("ABS", 0, v, false), Place::Array);
        // =SUMPRODUCT(IF(A1:A3>1,1,0)): IF intersects again.
        assert_eq!(array.argument("IF", 0, v, true), Place::Aggregate);
        // =ABS({-1,-2}) at the root: intersected.
        assert_eq!(Place::Value.argument("ABS", 0, v, false), Place::Value);
        assert_eq!(Place::Value.admission(), Admission::IntersectAll);
        // dc-10y: CHISQ.TEST's ranges lift (no `@` written); a parameter not measured (a
        // function absent from both tables) is refused.
        assert_eq!(
            Place::Value.argument("CHISQ.TEST", 0, r, false),
            Place::Array
        );
        assert_eq!(
            Place::Value.argument("NO.SUCH.FUNCTION", 0, r, false),
            Place::Unknown
        );
        // L3: XLOOKUP's lookup array lifts; MEDIAN's numbers are intersected.
        assert_eq!(Place::Value.argument("XLOOKUP", 1, r, false), Place::Array);
        assert_eq!(
            Place::Value.argument("MEDIAN", 0, r, false),
            Place::Aggregate
        );
        assert_eq!(Place::Unknown.admission(), Admission::Refuse);
        // A function below an array place that is not measured there; dc-b1l: SUM there lifts an
        // operator and takes a function's arguments as at the root.
        assert_eq!(array.argument("STDEV", 0, r, false), Place::Unknown);
        let sum = array.argument("SUM", 0, r, false);
        assert_eq!(sum, Place::ArrayAggregate);
        assert_eq!(sum.admission(), Admission::Lift);
        assert_eq!(sum.argument("ABS", 0, v, false), Place::Value);
        assert_eq!(Place::Value.argument("lookup", 2, r, false), Place::Array);
        // dc-b1l: FIELDVALUE's value parameters are intersected below ROWS's array place.
        assert_eq!(array.argument("FIELDVALUE", 0, v, false), Place::Value);
        assert_eq!(array.argument("FIELDVALUE", 1, v, false), Place::Value);
        // dc-h9u: GROUPBY's filter lifts below ROWS's array place; dc-o9r: TRANSPOSE's range
        // expression is intersected there, and TRANSPOSE's and TYPE's references as measured.
        let reference = Some(ParameterClass::Reference);
        assert_eq!(array.argument("GROUPBY", 6, reference, false), Place::Array);
        assert_eq!(array.argument("PIVOTBY", 9, reference, false), Place::Array);
        assert_eq!(array.argument("TRANSPOSE", 0, r, false), Place::Aggregate);
        assert!(intersects_reference(Place::Array, "TRANSPOSE", 0));
        assert!(intersects_reference(Place::Value, "TYPE", 0));
        assert!(!intersects_reference(Place::Array, "TYPE", 0));
        assert!(!intersects_reference(Place::Value, "SUM", 0));
    }
}
