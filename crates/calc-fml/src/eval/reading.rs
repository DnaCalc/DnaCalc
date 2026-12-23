//! The notation Excel's entry reads a typed formula in: A1 and, when the formula does not read in
//! A1, R1C1 at the cell it is entered in; a formula that reads in neither is refused (sweep280
//! money r17 NM2 to NM4 and r18 RA to RG, Excel 16.0.20625 through `Range.Formula2`, at D!AC1 and
//! in cells of the sheet). Each reading fails on a name it cannot take:
//! - A1: a LET name or LAMBDA parameter that is an A1 cell (`=LET(B2,5,R1C1)` is 3,
//!   `=LET(x1,R2C1,x1)` 10), a name outside every LET and LAMBDA that declares it which is an
//!   R1C1 reference and no A1 cell (`=R1C1+1` 4, `=ROWS(R)` 1, `=R[1]C[-28]` 10, `=D!R1C1` 3, while
//!   `=LET(R1C1,2,R1C1)` is 2 and `=RC1` is the A1 cell RC1), and a quoted name (`='abc'`);
//! - R1C1: a LET name or LAMBDA parameter that is an R1C1 reference, a `$` (`=LET(B2,5,$A$1)` is
//!   refused), a range of row numbers (`=LET(B2,5,SUM(1:1))`), and a quoted name.
//!
//! Two columns are a range in A1 only where the second has no sheet of its own. With one, each is a name
//! (`=SUM(Data!A:Data!B)` is #NAME?, `=SUM(C:Data!C)` and `=SUM(Data!C:Data!C)` are read in R1C1), a `$`
//! makes it none (`=SUM(Data!$C:Data!$C)` and `=SUM(Data!$A:Data!B)` are refused), and no trimmed range has a
//! sheet at its second end there or in R1C1 (`=SUM(Data!A:.Data!B)`, `=SUM(Data!C:.Data!C)` and
//! `=SUM(Data!R1C1:.Data!R2C3)` are refused; Excel 16.0.20625, dc-qm205).
//!
//! In the R1C1 reading an A1 cell is a name: `=LET(B2,5,A1)` is #NAME? and `=A1+R1C1` too, while
//! `=LET(A1,R1C2,A1)` is 20 (B1). Both readings fail on `=LET(R1C1,2,R1C1+R2C1)` and on
//! `=LET(AB1,1,LET(c,R1C1,c+AB1))` (`c` is a column in R1C1).

use super::compile::{BindingCall, binding_call, file_unprefixed, only_token, parameter_key};
use crate::reference::{ReferenceNotation, a1_cell, a1_column, r1c1_reference};
use crate::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, SyntaxTree, TextSpan, Token, TokenKind};

/// A name a formula writes where a value is taken.
pub(crate) struct Leaf<'t> {
    pub(crate) span: TextSpan,
    pub(crate) text: &'t str,
    /// Written in quotes (`'A1'`).
    pub(crate) quoted: bool,
    /// Declared by a LET or LAMBDA around it.
    pub(crate) bound: bool,
    /// An end of a range of two A1 columns (`C:C`, `$A:B`), a reference in A1.
    a1_range: bool,
}

/// The names of a formula as its LET and LAMBDA scopes declare them.
pub(crate) struct Names<'t> {
    /// The LET names and LAMBDA parameters, each token as written (`x`, `[y]`, `_xlpm.x`).
    pub(crate) declared: Vec<&'t Token>,
    pub(crate) leaves: Vec<Leaf<'t>>,
    /// The name tokens of calls of a LET name or LAMBDA parameter (`f` in `f(2)`).
    pub(crate) bound_calls: Vec<&'t Token>,
    /// The ranges that R1C1 does not read: of row numbers (`1:3`), and trimmed ones whose second end has a
    /// sheet (`Data!R1C1:.Data!R2C3`).
    row_ranges: Vec<TextSpan>,
    /// The ranges of two columns whose second has a sheet that A1 does not read either: trimmed ones
    /// (`Data!A:.Data!B`), and those with a `$` (`Data!$A:Data!B`).
    refused: Vec<TextSpan>,
    /// The right operands of ranges of two names that A1 would read as columns (`A:B`).
    pub(crate) column_pairs: Vec<TextSpan>,
}

/// The name a declaration token declares, without the brackets of an optional parameter.
fn declared_text(token: &Token) -> &str {
    let text = token.text();
    text.strip_prefix('[').and_then(|inner| inner.strip_suffix(']')).unwrap_or(text)
}

impl Names<'_> {
    /// Where the formula first fails to read in `notation`, in source order; `None` when it reads.
    pub(crate) fn fails(&self, notation: ReferenceNotation) -> Option<TextSpan> {
        let a1 = notation == ReferenceNotation::A1;
        let declared = self.declared.iter().filter_map(|token| {
            let name = declared_text(token);
            let fails = if a1 { a1_cell(name) } else { r1c1_reference(name) };
            fails.then(|| token.span())
        });
        let leaves = self.leaves.iter().filter_map(|leaf| {
            let fails = leaf.quoted
                || if a1 {
                    !leaf.bound && !leaf.a1_range && r1c1_reference(leaf.text) && !a1_cell(leaf.text)
                } else {
                    leaf.text.contains('$')
                };
            fails.then_some(leaf.span)
        });
        let ranges = self.row_ranges.iter().copied().filter(|_| !a1);
        let ranges = ranges.chain(self.refused.iter().copied());
        declared.chain(leaves).chain(ranges).min_by_key(|span| span.start)
    }

    /// Whether the name `leaf` is no reference in the R1C1 reading and would be one in A1 text: an
    /// A1 cell outside every LET and LAMBDA that declares it.
    pub(crate) fn a1_only_cell(leaf: &Leaf<'_>) -> bool {
        !leaf.quoted && !leaf.bound && a1_cell(leaf.text) && !r1c1_reference(leaf.text)
    }
}

/// The ends of a range of two A1 columns, each end's own name without the sheet that may qualify
/// it (`C:C`, `Data!C:C`, `Ja:Ma!C:C`); nothing for any other range.
fn a1_column_range(range: &SyntaxNode) -> impl Iterator<Item = TextSpan> {
    let ends = if second_has_sheet(range) { Vec::new() } else { column_ends(range) };
    ends.into_iter().map(Token::span)
}

/// Whether the second end of `range` has a sheet of its own (`C:Data!C`).
fn second_has_sheet(range: &SyntaxNode) -> bool {
    range.child_nodes().nth(1).is_some_and(|end| {
        matches!(end.kind(), SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr)
    })
}

/// The names of the ends of `range` where both are A1 columns, whatever sheets they are on.
fn column_ends(range: &SyntaxNode) -> Vec<&Token> {
    fn end(operand: &SyntaxNode) -> Option<&Token> {
        let name = match operand.kind() {
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => operand.child_nodes().next()?,
            _ => operand,
        };
        only_token(name).filter(|token| {
            name.kind() == SyntaxKind::IdentifierExpr && a1_column(token.text().trim_start_matches('$'))
        })
    }
    let ends: Option<Vec<&Token>> = range.child_nodes().map(end).collect();
    ends.filter(|ends| ends.len() == 2).unwrap_or_default()
}

/// The names of `tree`: each LET name and LAMBDA parameter, and each name written where a value
/// is taken, with whether a LET or LAMBDA around it declares it. The walk keeps its own stack, as
/// [`super::check_entry`] does, so a formula nested however deep is walked without recursion.
pub(crate) fn names(tree: &SyntaxTree) -> Names<'_> {
    let mut names = Names {
        declared: Vec::new(),
        leaves: Vec::new(),
        bound_calls: Vec::new(),
        row_ranges: Vec::new(),
        refused: Vec::new(),
        column_pairs: Vec::new(),
    };
    let Some(expression) = tree.expression() else {
        return names;
    };
    // The scopes: each declared key with the scope it was declared in.
    let mut scopes: Vec<(String, Option<usize>)> = Vec::new();
    let declares = |scopes: &[(String, Option<usize>)], mut scope: Option<usize>, key: &str| {
        while let Some(at) = scope {
            if scopes[at].0 == key {
                return true;
            }
            scope = scopes[at].1;
        }
        false
    };
    // The ends of ranges of two A1 columns, met before the ends themselves.
    let mut a1_ranges: Vec<TextSpan> = Vec::new();
    // Each node with its scope and whether a sheet qualifies it.
    let mut pending = vec![(expression, None::<usize>, false)];
    while let Some((node, scope, qualified)) = pending.pop() {
        match node.kind() {
            SyntaxKind::IdentifierExpr | SyntaxKind::QuotedIdentifierExpr => {
                let Some(token) = only_token(node) else {
                    continue;
                };
                let quoted = token.kind() == TokenKind::QuotedIdentifier;
                if token.kind() != TokenKind::Identifier && !quoted {
                    continue;
                }
                let bound = !qualified && !quoted && declares(&scopes, scope, &parameter_key(token.text()));
                let a1_range = a1_ranges.contains(&token.span());
                names.leaves.push(Leaf { span: token.span(), text: token.text(), quoted, bound, a1_range });
            }
            SyntaxKind::ArrayLiteralExpr => {}
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => {
                pending.extend(node.child_nodes().map(|child| (child, scope, true)));
            }
            SyntaxKind::RangeExpr => {
                let operands: Vec<&SyntaxNode> = node.child_nodes().collect();
                if operands.iter().any(|operand| operand.kind() == SyntaxKind::NumberLiteralExpr) {
                    names.row_ranges.push(node.span());
                }
                let column = |operand: &SyntaxNode| {
                    operand.kind() == SyntaxKind::IdentifierExpr
                        && only_token(operand).is_some_and(|token| {
                            a1_column(token.text())
                                && !r1c1_reference(token.text())
                                && !declares(&scopes, scope, &parameter_key(token.text()))
                        })
                };
                if let [left, right] = operands[..]
                    && column(left)
                    && column(right)
                {
                    names.column_pairs.push(right.span());
                }
                // `Data!$C:Data!$C` reads in neither notation.
                if second_has_sheet(node) && column_ends(node).iter().any(|end| end.text().starts_with('$')) {
                    names.refused.push(node.span());
                }
                a1_ranges.extend(a1_column_range(node));
                pending.extend(operands.into_iter().map(|child| (child, scope, qualified)));
            }
            // `C.:.C`, a range of columns as `C:C` is.
            SyntaxKind::TrimRangeExpr => {
                if second_has_sheet(node) {
                    names.row_ranges.push(node.span());
                    if !column_ends(node).is_empty() {
                        names.refused.push(node.span());
                    }
                }
                a1_ranges.extend(a1_column_range(node));
                pending.extend(node.child_nodes().map(|child| (child, scope, qualified)));
            }
            SyntaxKind::CallExpr => {
                let [SyntaxChild::Token(name), SyntaxChild::Node(list)] = node.children() else {
                    pending.extend(node.child_nodes().map(|child| (child, scope, false)));
                    continue;
                };
                let arguments: Vec<&SyntaxNode> = list.child_nodes().collect();
                let binding = binding_call(file_unprefixed(name.text()));
                let Some(binding) = binding else {
                    if declares(&scopes, scope, &parameter_key(name.text())) {
                        names.bound_calls.push(name);
                    }
                    pending.extend(arguments.into_iter().map(|child| (child, scope, false)));
                    continue;
                };
                let last = arguments.len().saturating_sub(1);
                let mut inner = scope;
                for (index, argument) in arguments.iter().copied().enumerate() {
                    let declaration = index < last && (binding == BindingCall::Lambda || index % 2 == 0);
                    let token = only_token(argument).filter(|token| {
                        matches!(token.kind(), TokenKind::Identifier | TokenKind::BracketedQualifier)
                    });
                    match token {
                        Some(token) if declaration && argument.kind() == SyntaxKind::IdentifierExpr => {
                            names.declared.push(token);
                            // A LET value sees the names declared before its own.
                            if let Some(value) = arguments.get(index + 1).filter(|_| binding == BindingCall::Let) {
                                pending.push((value, inner, false));
                            }
                            scopes.push((parameter_key(declared_text(token)), inner));
                            inner = Some(scopes.len() - 1);
                        }
                        // A LET value whose name was declared is walked with that declaration.
                        _ if binding == BindingCall::Let && index % 2 == 1 && index < last => {}
                        _ => pending.push((argument, inner, false)),
                    }
                }
            }
            _ => pending.extend(node.child_nodes().map(|child| (child, scope, false))),
        }
    }
    names
}
