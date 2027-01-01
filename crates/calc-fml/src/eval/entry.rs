//! Formula entry: the check Excel makes when a formula is entered, before it stores anything
//! (dc-mx3x). The grid's cell entry, the file loader and the compiler ask it, so the three agree.
//!
//! The check reads syntax only, never a workbook: it needs no names, no references and no
//! values. Its rules are of two kinds.
//!
//! - **Grammar**, held here ([`GrammarRule`]): the parser's diagnostics; the argument counts of
//!   LET and LAMBDA; a name declared twice by one LET or one LAMBDA, compared by the fold Excel
//!   matches parameters by; a call postfix after an operand that cannot be called.
//! - **Each function's entry signature**, held by the catalogue
//!   ([`calc_func::FunctionCallTarget::check_entry`]): this module builds the [`OperandForm`] of
//!   each argument from its syntax and asks the call's entry once. No function's spelling is
//!   tested here.
//!
//! Measured on Excel 16.0 build 20527 on 2026-11-07 through `Range.Formula2` and `Range.Formula`
//! (both agreed on every formula; COM's `0x800A03EC` is the refusal). A LET refuses a name it
//! already declared, in any case and anywhere among its names: `=LET(xx,1,XX,2,xx)`,
//! `=LET(xx,1,xx,xx+1,xx)`, `=LET(x,1,y,2,x,3,x)`, `=LET(x1,1,X1,2,x1)` and `=LET(é,1,É,2,é)` are
//! refused. Another LET or LAMBDA is another scope: `=LET(x,1,LET(x,2,x))` is 2,
//! `=LET(x,1,y,LAMBDA(x,x),y(2))` 2, `=LAMBDA(x,LET(x,2,x))(1)` 2, `=LET(x,LAMBDA(x,x),x(1))` 1 and
//! `=LAMBDA(x,LAMBDA(x,x))(1)(2)` 2. A LAMBDA refuses a parameter it already declared:
//! `=LAMBDA(xx,XX,xx)(1,2)`, `=LAMBDA(x,x,1)` and `=LAMBDA(x,y,x,1)` are refused,
//! `=LAMBDA(x,X)(1)` is 1. LET needs pairs and a calculation: `=LET()`, `=LET(x)`, `=LET(x,1)` and
//! `=LET(x,1,y,2)` are refused; LAMBDA needs a calculation: `=LAMBDA()` is refused, while
//! `=LAMBDA(1)`, `=LAMBDA(x)` and `=LAMBDA(x,1)` enter (#CALC!). A call postfix needs an operand
//! that may be called: `=(1)(3)`, `={1}(3)` and `="a"(3)` are refused; `=A1(3)` and
//! `=nm(3)` enter (#REF!, #NAME?), as do `=(LAMBDA(x,x))(3)`, `=LET(f,LAMBDA(x,x),f)(3)` and
//! `=LAMBDA(x,LAMBDA(y,x+y))(1)(2)`.

use super::compile::{
    BindingCall, binding_call, file_function, file_unprefixed, only_token, parameter_key,
    unknown_on_load, without_prefix,
};
use crate::reference::ReferenceNotation;
use crate::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, SyntaxTree, TextSpan, Token, TokenKind};
use calc_func::value::WorksheetErrorCode;
use calc_func::{EntryRule, FunctionCallTarget, FunctionId, Notation, OperandForm, catalogue};
use std::{collections::BTreeMap, fmt};

/// A formula rule of the grammar that Excel's entry refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GrammarRule {
    /// The parser refused the formula, or it holds syntax the parser accepts and Excel does not
    /// (a LET or LAMBDA name that is no name, an array constant element that is no constant).
    Syntax,
    /// LET without a name, a value and a calculation, or with a name left without its value;
    /// LAMBDA without a calculation.
    BindingArguments,
    /// A LET declares one name twice.
    DuplicateLetName,
    /// A LAMBDA declares one parameter twice.
    DuplicateLambdaParameter,
    /// A LET name or LAMBDA parameter that Excel's name grammar for them does not take
    /// (`compile::declarable`: `a.b`, `TRUE`, `RC1`, a name of 250 units, `a¬b`).
    DeclaredName,
    /// A call postfix after an operand that cannot be called: a constant, an array constant or
    /// an operation of values.
    NotCallable,
    /// A call of an operator's name that entry does not take: `ANCHORARRAY` and the trim
    /// references `_TRO_ALL`, `_TRO_LEADING` and `_TRO_TRAILING`, which only a file stores (for
    /// `B1#` and `A1:.A2`), and `SINGLE` (`@`) with other than one argument.
    OperatorCall,
    /// A row range written with a space at its colon: `=1 : 3` (`=1:3` enters). Measured on
    /// Excel 16.0.20527 by the hjd capture (dc-ctfy6).
    SpacedRowRange,
    /// An intersection with an operand that is no reference: a constant (`=LAMBDA(x,x+1) (2)`),
    /// a call of a function whose result is never a reference (`=SUM(A1) (A1)`), or a function's
    /// name with no call (`=SUM (A1)`, `=@SUM (A1)`); `=INDEX(A1:A3,1) (A1)` enters (dc-ctfy6).
    IntersectionOperand,
    /// A numeric literal whose decimal scale lies outside Excel's readable range (`-308..=308`,
    /// below `1E-309` or at/above `1E308`), such as `=1E-310`, `=0E-309`, `=0.0E-308` or
    /// `=1E308` (Excel 16.0.20625.20142, `0x800A03EC`, dc-g6j42).
    NumberLiteral,
    /// An error a formula cannot write: Excel's formula language spells #NULL!, #DIV/0!,
    /// #VALUE!, #REF!, #NAME?, #NUM!, #N/A and #GETTING_DATA, and none of the errors that came
    /// with dynamic arrays and connected data, in a formula or its array constant (Excel 16.0.20625,
    /// sweep280 heldlam and whole/w6-groupby: `=#CALC!`, `=#SPILL!`, `=#FIELD!`, `=#BUSY!`,
    /// `=#BLOCKED!`, `=#CONNECT!`, `={#CALC!}`, `=ISERROR(#SPILL!)` and `=HSTACK(#CALC!,1)` are
    /// refused, `=#GETTING_DATA`, `=#NULL!` and `=#N/A` give their error).
    ErrorLiteral,
    /// A formula that does not read in A1 notation ([`super::reading`]): a LET name or LAMBDA
    /// parameter that is an A1 cell, a name no LET or LAMBDA declares that is an R1C1 reference,
    /// or a quoted name. Excel's entry then reads it in R1C1 notation at its cell, and refuses it
    /// only when that fails too ([`check_entry_in`]).
    A1Reading,
    /// A formula that does not read in R1C1 notation either: a LET name or LAMBDA parameter that
    /// is an R1C1 reference, a `$`, a range of row numbers or a quoted name.
    R1C1Reading,
}

/// Why Excel's entry refuses a formula: a rule of the grammar, or a rule of one function's entry
/// signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rejection {
    /// The formula violates a grammar or binding rule.
    Grammar(GrammarRule),
    /// A worksheet function call violates its entry signature.
    Function {
        /// Function whose entry signature refused the call.
        function: FunctionId,
        /// Specific entry rule that refused the call.
        rule: EntryRule,
    },
}

impl Rejection {
    /// Whether the rule is one the entry measurements of dc-mx3x name, rather than a parser
    /// diagnostic, which may also be syntax this parser does not hold.
    pub fn is_measured(self) -> bool {
        !matches!(self, Rejection::Grammar(GrammarRule::Syntax))
    }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rejection::Grammar(rule) => f.write_str(match rule {
                GrammarRule::Syntax => "syntax Excel does not accept",
                GrammarRule::BindingArguments => "LET or LAMBDA without its arguments",
                GrammarRule::DuplicateLetName => "a LET declares a name twice",
                GrammarRule::DuplicateLambdaParameter => "a LAMBDA declares a parameter twice",
                GrammarRule::DeclaredName => "a LET or LAMBDA name Excel does not take",
                GrammarRule::NotCallable => "a call of an operand that cannot be called",
                GrammarRule::OperatorCall => "a call of an operator's name",
                GrammarRule::SpacedRowRange => "a row range with a space at its colon",
                GrammarRule::IntersectionOperand => "an intersection of an operand that is no reference",
                GrammarRule::NumberLiteral => "a number literal outside Excel's range",
                GrammarRule::ErrorLiteral => "an error a formula cannot write",
                GrammarRule::A1Reading => "a formula that does not read in A1 notation",
                GrammarRule::R1C1Reading => "a formula that does not read in R1C1 notation",
            }),
            Rejection::Function { function, rule } => {
                let spelling = catalogue()
                    .resolve(*function)
                    .map(|target| target.spelling())
                    .unwrap_or("a function");
                write!(f, "{spelling}: {rule}")
            }
        }
    }
}

/// A formula Excel's entry refuses: the rule, at the span of the call or name it refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryRejection {
    /// The refused call or name’s UTF-16 source span.
    pub span: TextSpan,
    /// The rule responsible for the rejection.
    pub rule: Rejection,
}

/// Whether Excel's entry takes the formula `tree`. `loaded` reads it as a file stores it, where a
/// function a file stores with the prefix `_xlfn.` written without it is an unknown name, which
/// enters; typed, it is read in A1 notation ([`check_entry_in`]). The first refused construct in
/// source order is reported.
pub fn check_entry(tree: &SyntaxTree, loaded: bool) -> Result<(), EntryRejection> {
    if loaded {
        check_rules(tree, true)
    } else {
        check_entry_in(tree, ReferenceNotation::A1)
    }
}

/// Whether Excel's entry takes the typed formula `tree` read in `notation`: its rules, then the
/// names the notation reads ([`super::reading`]; a formula failing in A1 is
/// [`GrammarRule::A1Reading`], whose R1C1 reading the caller may try at the formula's cell).
pub fn check_entry_in(tree: &SyntaxTree, notation: ReferenceNotation) -> Result<(), EntryRejection> {
    check_rules(tree, false)?;
    match super::reading::names(tree).fails(notation) {
        Some(span) => Err(EntryRejection {
            span,
            rule: Rejection::Grammar(match notation {
                ReferenceNotation::A1 => GrammarRule::A1Reading,
                ReferenceNotation::R1C1 => GrammarRule::R1C1Reading,
            }),
        }),
        None => Ok(()),
    }
}

/// The notation Excel's entry reads the typed formula `tree` in: A1, or R1C1 when it does not
/// read in A1 ([`super::reading`]); the A1 reading's rejection when it reads in neither.
pub fn entry_notation(tree: &SyntaxTree) -> Result<ReferenceNotation, EntryRejection> {
    match check_entry_in(tree, ReferenceNotation::A1) {
        Ok(()) => Ok(ReferenceNotation::A1),
        Err(rejection) if rejection.rule == Rejection::Grammar(GrammarRule::A1Reading) => {
            check_entry_in(tree, ReferenceNotation::R1C1)
                .map(|()| ReferenceNotation::R1C1)
                .map_err(|_| rejection)
        }
        Err(rejection) => Err(rejection),
    }
}

/// The rules of Excel's entry that do not depend on the notation.
fn check_rules(tree: &SyntaxTree, loaded: bool) -> Result<(), EntryRejection> {
    if let Some(first) = tree.diagnostics().first() {
        return Err(EntryRejection {
            span: first.span,
            rule: Rejection::Grammar(GrammarRule::Syntax),
        });
    }
    let Some(expression) = tree.expression() else {
        return Err(EntryRejection {
            span: tree.root().span(),
            rule: Rejection::Grammar(GrammarRule::Syntax),
        });
    };
    if let Some(token) = tree.tokens().into_iter().find(|token| {
        token.error_code().is_some_and(|code| !written_error(code))
    }) {
        return Err(EntryRejection {
            span: token.span(),
            rule: Rejection::Grammar(GrammarRule::ErrorLiteral),
        });
    }
    // A walk on a stack of its own, as the compiler's: a formula nests as deep as its length
    // allows. Children are pushed in reverse so they are visited in source order.
    let mut pending = vec![expression];
    while let Some(node) = pending.pop() {
        check_node(node, loaded).map_err(|rule| EntryRejection {
            span: node.span(),
            rule,
        })?;
        let children: Vec<&SyntaxNode> = node.child_nodes().collect();
        pending.extend(children.into_iter().rev());
    }
    Ok(())
}

/// Whether a formula may write the error as a literal ([`GrammarRule::ErrorLiteral`]).
fn written_error(code: WorksheetErrorCode) -> bool {
    use WorksheetErrorCode::*;
    matches!(code, Null | Div0 | Value | Ref | Name | Num | NA | GettingData)
}

/// A typed formula with each call written `_xludf.X(...)` stored as `_xludf._xludf.X(...)`, when
/// it has one. Excel gives a typed `=_xludf.SUM(2)` #NAME? (it is a literal name), where a loaded
/// file's `_xludf.SUM(2)` runs the user function SUM (VBA_UDF_NAMES_IN_FILES.md section 3). The
/// stored spelling is a forced call of a procedure named `_xludf.X`, which no VBA project defines;
/// display ([`crate::assist::display_formula`]) and save write it back as `_xludf.X` (dc-snz.10).
pub fn literal_forced_calls(text: &str) -> Option<String> {
    let prefix = calc_catalogue::USER_DEFINED_FUNCTION_PREFIX;
    if !text
        .as_bytes()
        .windows(prefix.len())
        .any(|window| window.eq_ignore_ascii_case(prefix.as_bytes()))
    {
        return None;
    }
    let tree = crate::parse_formula(text);
    let mut starts = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::CallExpr
            && let Some(SyntaxChild::Token(name)) = node.children().first()
            && without_prefix(name.text(), prefix).is_some()
        {
            starts.push(name.span().start);
        }
        pending.extend(node.child_nodes());
    }
    if starts.is_empty() {
        return None;
    }
    let edits = starts.into_iter().map(|start| (start, start, prefix));
    super::legacy::apply_readback_edits(text, edits.collect())
}

/// A stored formula with each literal-name call ([`literal_forced_calls`], `_xludf._xludf.X(...)`)
/// written back as Excel's XML save writes the typed call, `_xludf.X(...)`, when it has one
/// (local.xlsm B10: typed `=_xludf.SUM(2)`, saved `_xludf.SUM(2)`).
pub fn saved_forced_calls(text: &str) -> Option<String> {
    let prefix = calc_catalogue::USER_DEFINED_FUNCTION_PREFIX;
    let doubled = format!("{prefix}{prefix}");
    if !text
        .as_bytes()
        .windows(doubled.len())
        .any(|window| window.eq_ignore_ascii_case(doubled.as_bytes()))
    {
        return None;
    }
    let tree = crate::parse_formula(text);
    let mut starts = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::CallExpr
            && let Some(SyntaxChild::Token(name)) = node.children().first()
            && without_prefix(name.text(), prefix)
                .and_then(|rest| without_prefix(rest, prefix))
                .is_some()
        {
            starts.push(name.span().start);
        }
        pending.extend(node.child_nodes());
    }
    if starts.is_empty() {
        return None;
    }
    let edits = starts.into_iter().map(|start| (start, start + prefix.len(), ""));
    super::legacy::apply_readback_edits(text, edits.collect())
}

/// Canonical numeric spellings in an admitted worksheet formula, when its text changes.
/// The syntax walk keeps row references, string contents and nonliteral operators intact.
pub fn canonicalize_entry_numbers(tree: &SyntaxTree) -> Option<String> {
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let mut edits = BTreeMap::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        match node.kind() {
            SyntaxKind::NumberLiteralExpr => {
                if let Some(token) = only_token(node) {
                    canonicalize_number(token, None, &mut edits);
                }
                continue;
            }
            SyntaxKind::PrefixExpr => {
                if let [SyntaxChild::Token(sign), SyntaxChild::Node(number)] = node.children()
                    && matches!(sign.kind(), TokenKind::Plus | TokenKind::Minus)
                    && number.kind() == SyntaxKind::NumberLiteralExpr
                    && let Some(token) = only_token(number)
                {
                    canonicalize_number(token, Some(sign), &mut edits);
                    continue;
                }
            }
            SyntaxKind::RangeExpr | SyntaxKind::TrimRangeExpr => {
                // Bare numbers here denote whole rows.
                pending.extend(
                    node.child_nodes()
                        .filter(|child| child.kind() != SyntaxKind::NumberLiteralExpr),
                );
                continue;
            }
            SyntaxKind::ArrayLiteralExpr => {
                // Excel reprints array constants without whitespace between their elements.
                for token in node.tokens().into_iter().skip(1) {
                    omit_leading_trivia(token, &mut edits);
                }
            }
            SyntaxKind::ArgumentList => {
                // Excel keeps space after an argument separator and drops space before it.
                for child in node.children() {
                    if let SyntaxChild::Token(token) = child
                        && token.kind() == TokenKind::Comma
                    {
                        omit_leading_trivia(token, &mut edits);
                    }
                }
            }
            _ => {}
        }
        pending.extend(node.child_nodes());
    }

    if edits.is_empty() {
        return None;
    }
    let mut text = String::new();
    for token in tree.tokens() {
        for trivia in token.leading_trivia() {
            text.push_str(
                edits
                    .get(&trivia.span().start)
                    .map_or(trivia.text(), String::as_str),
            );
        }
        text.push_str(
            edits
                .get(&token.span().start)
                .map_or(token.text(), String::as_str),
        );
    }
    Some(text)
}

/// `text`, a formula as a file stores it, without a sign directly before a zero: Excel makes that sign
/// part of the number each time it reads the text, so `=--0` is `=-0` once opened and `=0` once opened
/// again (Excel 20729, signed-zeros). A sign with a space behind it stays. `None` where nothing changes.
pub fn without_signed_zeros(text: &str) -> Option<String> {
    let tree = crate::parse_formula(text);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let mut signs = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::PrefixExpr
            && let [SyntaxChild::Token(sign), SyntaxChild::Node(number)] = node.children()
            && matches!(sign.kind(), TokenKind::Plus | TokenKind::Minus)
            && number.kind() == SyntaxKind::NumberLiteralExpr
            && let Some(token) = only_token(number)
            && sign.span().end() == token.span().start
            && calc_func::number_literal(token.text()) == Some(0.0)
        {
            signs.push((sign.span().start, sign.span().end(), ""));
        }
        pending.extend(node.child_nodes());
    }
    if signs.is_empty() { None } else { super::legacy::apply_readback_edits(text, signs) }
}

fn omit_leading_trivia(token: &Token, edits: &mut BTreeMap<usize, String>) {
    edits.extend(
        token
            .leading_trivia()
            .iter()
            .map(|trivia| (trivia.span().start, String::new())),
    );
}

fn canonicalize_number(token: &Token, sign: Option<&Token>, edits: &mut BTreeMap<usize, String>) {
    let Some(value) = calc_func::number_literal(token.text()) else {
        return;
    };
    if let Some(sign) = sign
        && sign.span().end() == token.span().start
        && (sign.kind() == TokenKind::Plus || value == 0.0)
    {
        // An adjacent sign is part of Excel's stored literal. Other signs remain operators.
        edits.insert(sign.span().start, String::new());
    }
    let printed = if value == 0.0 {
        "0".to_owned()
    } else {
        format_entry_number(value)
    };
    if printed != token.text() {
        edits.insert(token.span().start, printed);
    }
}

pub(crate) const MAX_ENTRY_NUMBER_DISPLAY_LEN: usize = 21;

fn format_entry_number(value: f64) -> String {
    // Recover the 15 decimal digits already read by the compiler. Every admitted nonzero
    // magnitude is normal, so binary64 precision is sufficient to recover those digits.
    let precision = super::compile::SIGNIFICANT_DIGITS - 1;
    let scientific = format!("{value:.precision$E}");
    let (mantissa, exponent) = scientific.split_once('E').expect("scientific notation");
    let exponent: i32 = exponent.parse().expect("integer exponent");
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    let digits = mantissa.replace('.', "");
    let point = exponent + 1;
    let width = if point <= 0 {
        (2 - point) as usize + digits.len()
    } else if point as usize >= digits.len() {
        point as usize
    } else {
        digits.len() + 1
    };

    // Excel writes up to 21 characters in fixed notation, then uses a signed exponent.
    if width > MAX_ENTRY_NUMBER_DISPLAY_LEN {
        return format!("{mantissa}E{exponent:+03}");
    }
    if point <= 0 {
        let mut text = String::from("0.");
        text.extend(std::iter::repeat_n('0', (-point) as usize));
        text.push_str(&digits);
        return text;
    }
    let point = point as usize;
    let mut text = digits;
    if point < text.len() {
        text.insert(point, '.');
    } else {
        text.extend(std::iter::repeat_n('0', point - text.len()));
    }
    text
}

/// The rules of one node: a call's or a call postfix's.
fn check_node(node: &SyntaxNode, loaded: bool) -> Result<(), Rejection> {
    match node.kind() {
        SyntaxKind::CallExpr => {
            let (name, list) = match node.children() {
                [SyntaxChild::Token(name), SyntaxChild::Node(list)] => (name, list),
                _ => return Ok(()),
            };
            let arguments: Vec<&SyntaxNode> = list.child_nodes().collect();
            let spelling = file_unprefixed(name.text());
            match binding_call(spelling) {
                Some(BindingCall::Let) => return check_let(&arguments),
                Some(BindingCall::Lambda) => return check_lambda(&arguments),
                None => {}
            }
            if let Some(operator) = operator_call(name.text(), loaded) {
                return match operator {
                    Operator::FileOnly if !loaded => {
                        Err(Rejection::Grammar(GrammarRule::OperatorCall))
                    }
                    _ if arguments.len() != 1 => Err(Rejection::Grammar(GrammarRule::OperatorCall)),
                    _ => Ok(()),
                };
            }
            let Some(target) = catalogue_call(name.text(), loaded) else {
                return Ok(());
            };
            let operands: Vec<OperandForm> = arguments
                .iter()
                .map(|argument| operand_form(argument, loaded))
                .collect();
            target
                .check_entry(&operands)
                .map_err(|rule| Rejection::Function {
                    function: target.id(),
                    rule,
                })
        }
        SyntaxKind::InvokeExpr => {
            let Some(callee) = node.child_nodes().next() else {
                return Ok(());
            };
            match operand_form(callee, loaded) {
                OperandForm::Call(function) => match catalogue().resolve(function) {
                    Ok(target) => target
                        .check_called()
                        .map_err(|rule| Rejection::Function { function, rule }),
                    Err(_) => Ok(()),
                },
                OperandForm::Constant
                | OperandForm::ArrayConstant
                | OperandForm::Expression
                | OperandForm::Missing => Err(Rejection::Grammar(GrammarRule::NotCallable)),
                OperandForm::Reference
                | OperandForm::Lambda
                | OperandForm::Let
                | OperandForm::Name
                | OperandForm::Invocation => Ok(()),
            }
        }
        SyntaxKind::RangeExpr => {
            // Whitespace around a range colon is taken between references (`=A1 : A3`), not
            // between row numbers.
            let [SyntaxChild::Node(left), SyntaxChild::Token(colon), SyntaxChild::Node(right)] =
                node.children()
            else {
                return Ok(());
            };
            let spaced = left.span().start + left.span().len != colon.span().start
                || colon.span().start + colon.span().len != right.span().start;
            let number = |n: &SyntaxNode| n.kind() == SyntaxKind::NumberLiteralExpr;
            if spaced && (number(left) || number(right)) {
                return Err(Rejection::Grammar(GrammarRule::SpacedRowRange));
            }
            Ok(())
        }
        SyntaxKind::IntersectionExpr => {
            let opens = node.child_nodes().nth(1).is_some_and(|right| right.kind() == SyntaxKind::GroupingExpr);
            for (index, operand) in node.child_nodes().enumerate() {
                // `=SUM (A1)` is a call with a space in it, which entry refuses. Any other word that names a function is
                // a name there: `=SUM(Band Rate)` (Excel 16.0.20729, engine cases ms-lineedit-*).
                let mut inner = operand;
                while matches!(inner.kind(), SyntaxKind::GroupingExpr | SyntaxKind::PrefixExpr) {
                    match inner.child_nodes().next() {
                        Some(next) => inner = next,
                        None => break,
                    }
                }
                let bare_function = index == 0
                    && opens
                    && inner.kind() == SyntaxKind::IdentifierExpr
                    && only_token(inner)
                        .is_some_and(|name| catalogue_call(name.text(), loaded).is_some());
                let refused = bare_function
                    || match operand_form(operand, loaded) {
                        OperandForm::Constant | OperandForm::ArrayConstant => true,
                        OperandForm::Call(id) => catalogue().resolve(id).is_ok_and(|target| {
                            !target.result_form().may_be_reference_or_callable()
                        }),
                        _ => false,
                    };
                if refused {
                    return Err(Rejection::Grammar(GrammarRule::IntersectionOperand));
                }
            }
            Ok(())
        }
        SyntaxKind::NumberLiteralExpr => {
            if let Some(text) = only_token(node).map(|token| token.text())
                && !calc_func::number_literal_scale_is_readable(text)
            {
                return Err(Rejection::Grammar(GrammarRule::NumberLiteral));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// `LET(name1, value1, [name2, value2, ...], calculation)`: an odd count of at least 3, and no
/// name declared twice.
fn check_let(arguments: &[&SyntaxNode]) -> Result<(), Rejection> {
    let count = arguments.len();
    if count < 3 || count.is_multiple_of(2) {
        return Err(Rejection::Grammar(GrammarRule::BindingArguments));
    }
    let names = arguments[..count - 1].iter().step_by(2);
    if names.clone().any(|name| !declares_a_name(name)) {
        return Err(Rejection::Grammar(GrammarRule::DeclaredName));
    }
    if declares_twice(names.copied()) {
        return Err(Rejection::Grammar(GrammarRule::DuplicateLetName));
    }
    Ok(())
}

/// `LAMBDA([parameter1, ...], calculation)`: at least the calculation, and no parameter declared
/// twice.
fn check_lambda(arguments: &[&SyntaxNode]) -> Result<(), Rejection> {
    let Some((_, parameters)) = arguments.split_last() else {
        return Err(Rejection::Grammar(GrammarRule::BindingArguments));
    };
    if parameters.iter().any(|parameter| !declares_a_name(parameter)) {
        return Err(Rejection::Grammar(GrammarRule::DeclaredName));
    }
    if declares_twice(parameters.iter().copied()) {
        return Err(Rejection::Grammar(GrammarRule::DuplicateLambdaParameter));
    }
    Ok(())
}

/// Whether a declaration node that is a name declares one Excel takes ([`super::compile::declarable`]).
/// A node that is no name is the compiler's to refuse; it passes here.
fn declares_a_name(node: &SyntaxNode) -> bool {
    if node.kind() != SyntaxKind::IdentifierExpr {
        return true;
    }
    only_token(node).is_none_or(|token| super::compile::declarable(super::compile::declared_spelling(token.text()).0))
}

/// Whether two of `names` declare the same name. A node that is no name is the compiler's to
/// refuse; it is skipped here.
fn declares_twice<'t>(names: impl Iterator<Item = &'t SyntaxNode>) -> bool {
    let mut keys: Vec<String> = Vec::new();
    for node in names {
        if node.kind() != SyntaxKind::IdentifierExpr {
            continue;
        }
        let Some(text) = only_token(node).map(|token| token.text()) else {
            continue;
        };
        let key = parameter_key(super::compile::declared_spelling(text).0);
        if keys.contains(&key) {
            return true;
        }
        keys.push(key);
    }
    false
}

/// An operator written as a call.
enum Operator {
    /// `SINGLE` (`@`): entered with or without `_xlfn.` (`=SINGLE(A1)` enters as `=@A1`), read
    /// from a file with it.
    Single,
    /// `ANCHORARRAY` (`#`) and the trim references `_TRO_LEADING`, `_TRO_TRAILING` and
    /// `_TRO_ALL`: a file's spellings, with `_xlfn.`. Entry refuses them however written
    /// (dc-mx3x: `=_xlfn.ANCHORARRAY(B1)`, `=ANCHORARRAY(B1)`, `=_xlfn._xlws.ANCHORARRAY(B1)`,
    /// `=COUNTBLANK(_xlfn.ANCHORARRAY(B1))`, `=_xlfn._TRO_ALL(A1:A2)`, `=_TRO_ALL(A1:A2)`,
    /// `=_xlfn._TRO_LEADING(A1:A2)` and `=_xlfn._TRO_TRAILING(A1:A2)` are refused).
    FileOnly,
}

/// The operator a call written `written` writes, if any. Read from a file, only the spelling
/// with `_xlfn.` is one; a bare spelling there is a name.
fn operator_call(written: &str, loaded: bool) -> Option<Operator> {
    let spelling = file_unprefixed(written);
    let prefixed = spelling.len() != written.len();
    // `@`'s file call (`_xlfn.SINGLE`) is read without its prefix too.
    let single = calc_catalogue::unheld::operator_file_spelling(
        calc_catalogue::unheld::IMPLICIT_INTERSECTION_ID,
    )
    .map(file_unprefixed);
    if loaded && !prefixed && single.is_none_or(|single| !spelling.eq_ignore_ascii_case(single)) {
        return None;
    }
    if let Some(operator) = catalogue().resolve_operator_alias(spelling) {
        match operator.notation() {
            Notation::Prefix => Some(Operator::Single),
            Notation::Postfix => Some(Operator::FileOnly),
            _ => None,
        }
    } else if calc_catalogue::unheld::trim_reference_file_mode(spelling).is_some() {
        Some(Operator::FileOnly)
    } else {
        None
    }
}

/// The catalogue entry a named call written `written` calls, or `None` for a name that is no
/// catalogue entry (a LET name, a defined name, a user function, a name nothing defines), which
/// enters whatever its arguments, as does a loaded call of an entry a file stores with a prefix
/// written without it.
fn catalogue_call(written: &str, loaded: bool) -> Option<FunctionCallTarget<'static>> {
    let target = catalogue()
        .resolve_surface(Notation::Call, file_function(written))
        .ok()?;
    // An unheld entry's signature is no Excel measurement, except that a macro-sheet-only name is
    // refused whatever it is called with.
    if matches!(
        target.implementation(),
        calc_func::Implementation::NotHeld { .. } | calc_func::Implementation::Deferred { .. }
    ) && target.availability() != calc_func::Availability::MacroSheetOnly
    {
        return None;
    }
    if loaded && unknown_on_load(written, super::Target(target)) {
        return None;
    }
    Some(target)
}

/// The form of an operand, from its syntax: parentheses are transparent.
pub(crate) fn operand_form(node: &SyntaxNode, loaded: bool) -> OperandForm {
    let mut node = node;
    loop {
        return match node.kind() {
            SyntaxKind::GroupingExpr => match node.child_nodes().next() {
                Some(inner) => {
                    node = inner;
                    continue;
                }
                None => OperandForm::Expression,
            },
            // `#REF!` is a reference that refers to nothing: `=COUNTBLANK(#REF!)`, `=ROW(#REF!)`,
            // `=COUNTIF(#REF!,1)` and `=#REF!(3)` enter (#REF!), `=COUNTBLANK(#NULL!)`,
            // `=COUNTBLANK(#DIV/0!)` and `=#N/A(3)` are refused (dc-mx3x).
            SyntaxKind::ErrorLiteralExpr => match only_token(node).and_then(|t| t.error_code()) {
                Some(WorksheetErrorCode::Ref) => OperandForm::Reference,
                _ => OperandForm::Constant,
            },
            SyntaxKind::NumberLiteralExpr | SyntaxKind::StringLiteralExpr => OperandForm::Constant,
            SyntaxKind::ArrayLiteralExpr => OperandForm::ArrayConstant,
            SyntaxKind::OmittedArgExpr => OperandForm::Missing,
            SyntaxKind::IdentifierExpr => {
                let text = only_token(node)
                    .map(|token| token.text())
                    .unwrap_or_default();
                if text.eq_ignore_ascii_case("TRUE") || text.eq_ignore_ascii_case("FALSE") {
                    OperandForm::Constant
                } else {
                    // A cell reference or a name: binding decides, and both fill a reference
                    // place.
                    OperandForm::Name
                }
            }
            SyntaxKind::QuotedIdentifierExpr => OperandForm::Name,
            SyntaxKind::QualifiedReferenceExpr
            | SyntaxKind::SheetSpan3DReferenceExpr
            | SyntaxKind::RangeExpr
            | SyntaxKind::TrimRangeExpr
            | SyntaxKind::IntersectionExpr
            | SyntaxKind::UnionExpr => OperandForm::Reference,
            SyntaxKind::PrefixExpr => match node.children() {
                [SyntaxChild::Token(operator), _] if operator.kind() == TokenKind::At => {
                    OperandForm::Reference
                }
                _ => OperandForm::Expression,
            },
            SyntaxKind::PostfixExpr => match node.children() {
                [_, SyntaxChild::Token(operator)] if operator.kind() == TokenKind::Hash => {
                    OperandForm::Reference
                }
                _ => OperandForm::Expression,
            },
            SyntaxKind::BinaryExpr => OperandForm::Expression,
            SyntaxKind::InvokeExpr => OperandForm::Invocation,
            SyntaxKind::CallExpr => match node.children() {
                [SyntaxChild::Token(name), _] => match binding_call(file_unprefixed(name.text())) {
                    Some(BindingCall::Let) => OperandForm::Let,
                    Some(BindingCall::Lambda) => OperandForm::Lambda,
                    None if operator_call(name.text(), loaded).is_some() => OperandForm::Reference,
                    None => match catalogue_call(name.text(), loaded) {
                        Some(target) => OperandForm::Call(target.id()),
                        None => OperandForm::Invocation,
                    },
                },
                _ => OperandForm::Invocation,
            },
            // Only a formula with a diagnostic holds these, and that is refused first.
            SyntaxKind::MissingExpr
            | SyntaxKind::UnsupportedExpr
            | SyntaxKind::FormulaRoot
            | SyntaxKind::ArgumentList => OperandForm::Name,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_formula;

    /// See [`without_signed_zeros`].
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_stored_sign_before_a_zero_goes() {
        for (stored, read) in [
            ("-0", "0"), ("--0", "-0"), ("-0+1", "0+1"), ("+0", "0"), ("1--0", "1-0"), ("-(-0)", "-(0)"),
            ("2^-0", "2^0"), ("-0%", "0%"), ("{-0,1}", "{0,1}"),
        ] {
            assert_eq!(without_signed_zeros(stored).as_deref(), Some(read), "{stored}");
        }
        for kept in ["- 0", "--1", "--0.5", "A1-0", "1-0.5", "\"-0\""] {
            assert_eq!(without_signed_zeros(kept), None, "{kept}");
        }
    }

    /// Excel's answers to 3,822 formula entries (dc-mx3x; the file's header says how they were
    /// taken).
    const ANSWERS: &str = include_str!("../../tests/fixtures/entry/excel-entry.tsv");

    /// Native and browser: [`entry_notation`] takes exactly the formulas Excel took, and refuses
    /// exactly those it refused, for every measured formula.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn entry_matches_excel() {
        let mut differ = Vec::new();
        let mut count = 0;
        for line in ANSWERS.lines().filter(|line| !line.starts_with('#')) {
            let (answer, formula) = line.split_once('\t').expect("an answer and a formula");
            let taken = answer == "1";
            let checked = entry_notation(&parse_formula(formula));
            if checked.is_ok() != taken {
                differ.push(format!("{formula}: Excel {answer}, here {checked:?}"));
            }
            count += 1;
        }
        assert_eq!(count, 3822);
        assert!(
            differ.is_empty(),
            "{} differ:\n{}",
            differ.len(),
            differ.join("\n")
        );
    }

    /// Excel's entry answers in `answers` (a `1` or `0` and a formula on each line) that
    /// [`entry_notation`] does not give, and the number of answers.
    fn entry_differences(answers: &str) -> (Vec<String>, usize) {
        let mut differ = Vec::new();
        let mut count = 0;
        for line in answers.lines().filter(|line| !line.starts_with('#')) {
            let (answer, formula) = line.split_once('\t').expect("an answer and a formula");
            let checked = entry_notation(&parse_formula(formula));
            if checked.is_ok() != (answer == "1") {
                differ.push(format!("{formula}: Excel {answer}, here {checked:?}"));
            }
            count += 1;
        }
        (differ, count)
    }

    /// Native and browser: [`entry_notation`] takes and refuses LET names and LAMBDA parameters
    /// as Excel 16.0.20625 did, 282 formulas of sweep280 money r14 (the fixture's header says how
    /// they were asked): the name classes, no `.`, at most 249 units, not TRUE or FALSE, no
    /// reference in both notations (a cell in A1 and a reference in R1C1, which fails both
    /// readings).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn declared_names_enter_as_in_excel() {
        let (differ, count) = entry_differences(include_str!("../../tests/fixtures/entry/money-r14-names.tsv"));
        assert_eq!(count, 282);
        assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ.join("\n"));
    }

    /// Native and browser: [`entry_notation`] takes and refuses the formulas of sweep280 money
    /// r18 as Excel 16.0.20625 did (the fixture's header says how they were asked): a formula is
    /// read in A1, else in R1C1, and refused when it reads in neither ([`super::super::reading`]).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_enter_in_the_notation_they_read_in() {
        let (differ, count) = entry_differences(include_str!("../../tests/fixtures/entry/money-r15-readings.tsv"));
        assert!(count > 200, "{count}");
        assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ.join("\n"));
    }

    /// Native and browser: the hjd workbook's capture (Excel 16.0.20527, `Formula2`, dc-ctfy6)
    /// holds 32 formulas, five of which Excel refused at entry (`=1 : 3`, `=SUM (A1)`,
    /// `=@SUM (A1)`, `=LAMBDA(x,x+1) (2)`, `=SUM(A1) (A1)`) and 27 it took, among them
    /// `=SUM(A1 : A3)`, `=INDEX(A1:A3,1) (A1)` and `=_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1)(2)`. Read as a
    /// file stores them, entry refuses exactly the five.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn entry_matches_the_hjd_capture() {
        let capture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../calc-func/tests/captures/hjd/oracle.capture.json"
        ))
        .expect("the capture");
        let observations = capture["observations"].as_array().expect("observations");
        let mut refused = 0;
        let mut differ = Vec::new();
        for formula in capture["formulas"].as_array().expect("formulas") {
            let row = &formula["row"];
            let text = formula["formula"].as_str().expect("a formula");
            let excel_refused = observations
                .iter()
                .any(|o| o["row"] == *row && o.get("entry_rejected").is_some());
            refused += usize::from(excel_refused);
            let body = text.strip_prefix('=').expect("a formula starts with =");
            let checked = check_entry(&parse_formula(body), true);
            if checked.is_err() != excel_refused || checked.is_err_and(|r| !r.rule.is_measured()) {
                differ.push(format!("{text}: Excel refused {excel_refused}, here {checked:?}"));
            }
        }
        assert_eq!(refused, 5);
        assert!(differ.is_empty(), "{}", differ.join("\n"));
    }

    /// Native and browser: Excel 16.0.20527 refused every formula holding CALL or REGISTER.ID at
    /// entry (`Range.Formula2` threw 0x800A03EC, dc-gh22), whatever its operands, and took the
    /// neighbour `=ISNUMBER(A1)`. The fixture holds Excel's answers to 39 formulas.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn macro_sheet_functions_are_refused_at_entry() {
        let answers: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/host_functions/call-register-id-excel.json"
        ))
        .expect("the measurement");
        let rows = answers["worksheet_entry"]
            .as_array()
            .expect("entry answers");
        assert_eq!(rows.len(), 39);
        for row in rows {
            let formula = row["formula"].as_str().expect("a formula");
            let entered = row["entered"].as_bool().expect("an answer");
            assert_eq!(
                check_entry(&parse_formula(formula), false).is_ok(),
                entered,
                "{formula}"
            );
        }
    }
}
