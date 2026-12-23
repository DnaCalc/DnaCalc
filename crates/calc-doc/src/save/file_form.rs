//! The file form of a formula a user authored: the text an `<f>` element holds, and whether Excel
//! stores the formula as a dynamic array. Both rules are measured on Excel 16.0 build 20430
//! (`tests/fixtures/d1/`: `measure-prefixes.ps1`, `measure-array-positions.ps1` and
//! `measure-file-form.ps1`, whose outputs the d1_file_form tests compare with this module).
//!
//! Text:
//! - a function Excel added after its 2007 file format is written with `_xlfn.` before its name,
//!   and the worksheet-only dynamic-array functions FILTER and SORT with `_xlfn._xlws.`;
//! - a LET or LAMBDA parameter is written with `_xlpm.` (at its declaration, at each use in its
//!   scope, and before a call of a LET-bound function whose name is no built-in function's); an
//!   optional LAMBDA parameter `[y]` as `_xlop.y`;
//! - the spilled-range operator `A1#` is written `_xlfn.ANCHORARRAY(A1)`, and the implicit
//!   intersection operator `@x` is written `_xlfn.SINGLE(x)`, except at the top of the formula,
//!   where it is dropped and the formula is stored as an ordinary one (Excel's legacy formulas
//!   intersect implicitly);
//! - a function named where a LAMBDA value is taken (`GROUPBY(A1:A3,B1:B3,SUM)`, `=SUM` alone) is
//!   written `_xleta.` before its name and no other prefix (`_xleta.STDEV.S`, `_xleta.CONCAT`),
//!   and is no array (dc-h9u, Excel 16.0.20527 through COM on 2026-10-30, 11 formulas entered
//!   through `Range.Formula2` and saved);
//! - a name that already carries a file prefix (`_xlfn.`, `_xlpm.`) is left as written;
//! - a reference to another workbook named by its file name, with or without its folder
//!   (`[Book2.xlsx]Sheet1!A1`, `'C:\Data\[Book2.xlsx]Sheet1'!A1`), is written by the number of
//!   the workbook's link to that file (`[1]Sheet1!A1`), as Excel 16.0.20527 stores a formula typed
//!   so (dc-ylr, 2026-10-30), when such a link exists ([`file_form_with_links`]); otherwise it is
//!   left as written.
//!
//! Dynamic array: Excel stores an entered formula as a dynamic-array formula when the formula
//! could give more than one value: when its value is a multi-cell reference or an array (a range,
//! a union or intersection, an array constant, a spilled range, a name that is not a constant), or
//! when such an operand meets an operator, a function argument that takes a single value (the
//! measured positions), or a function that returns an array whatever its arguments (SEQUENCE,
//! FILTER, INDIRECT, OFFSET with a height or width, ...; the measured base calls). INDEX with a
//! row or column number of 0 and a call of a LAMBDA are dynamic too. A function Excel does not
//! know is stored as a dynamic array (measured on unknown names).

use calc_catalogue::{BindingForm, FileShapeRule, FunctionFileForm};
use calc_doc_model::{DefinedName, FormulaText};
use calc_fml::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, Token, TokenKind, parse_formula};
use std::collections::BTreeMap;

fn function(name: &str) -> Option<&'static FunctionFileForm> {
    calc_catalogue::file_form(&name.to_ascii_uppercase())
}

/// Whether a call named `name` calls a built-in function: one the catalogue declares and Excel on
/// Windows holds. A name Excel on Windows does not hold (JIS) is a name it does not know, so a LET
/// name or LAMBDA parameter of that name is called (Excel 16.0.20625, sweep280 text/r15 s26.txt:
/// `=LET(JIS,LAMBDA(x,x+1),JIS(5))` is 6).
fn is_function(name: &str) -> bool {
    calc_catalogue::named(&calc_catalogue::invariant_call_spelling(name).to_ascii_uppercase())
        .is_some_and(|entry| entry.availability() != calc_catalogue::Availability::AbsentOnWindows)
}

/// Whether `name` is a catalogue function Excel on Windows does not hold (JIS): typed bare it is a
/// name Excel does not know, not a function's value (Excel 16.0.20625, sweep280 text/r15 s26.txt:
/// `=TYPE(JIS)` is 16, `=LET(JIS,LAMBDA(x,x+1),JIS(5))` 6).
fn absent_on_windows(name: &str) -> bool {
    calc_catalogue::named(&name.to_ascii_uppercase())
        .is_some_and(|entry| entry.availability() == calc_catalogue::Availability::AbsentOnWindows)
}

/// A formula in file form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileForm {
    /// The text an `<f>` element holds.
    pub text: Vec<u16>,
    /// Whether Excel stores the formula as a dynamic-array formula.
    pub dynamic: bool,
}

/// Why a formula has no file form here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileFormError {
    /// The text is not valid UTF-16 or the parser reads it with a diagnostic.
    Unreadable,
    /// The formula exceeds the converter's syntax nesting limit.
    TooDeep,
}

/// The deepest nesting of the syntax tree the converter walks.
pub const MAX_DEPTH: usize = 512;

/// What the walk learnt of an expression.
#[derive(Clone, Copy, Default)]
struct Shape {
    /// The expression may hold more than one value.
    multi: bool,
    /// Cells of a grouping result can hold arrays that INDEX can expose.
    group_cells: bool,
    /// It is an array constant, or the one-element row INDEX takes from one.
    constant_array: bool,
    vector: VectorShape,
    /// A function can return an array of values without lifting an argument.
    array_result: bool,
    /// It is a reference to more than one cell, written as such (`B2:C2`, `Sheet2!B2:C2`).
    range: bool,
    /// It is an array constant of more than one row and one column (`{3;2}`).
    column: bool,
    /// It is an array of one element: alone at the formula's root it shows its one value, as a
    /// legacy formula does, so it does not make the formula a dynamic array there.
    one_element: bool,
    /// It is a value, never a reference: a literal, an operator's result (`1+1`, `-A1`, `A1%`),
    /// or a call of a function that returns no reference.
    value: bool,
}

/// A one-cell key array can select either axis in XLOOKUP.
#[derive(Clone, Copy, Default, PartialEq)]
enum VectorShape {
    #[default]
    UnknownOrMatrix,
    Single,
    Multiple,
}

impl VectorShape {
    fn from_axes(more_rows: bool, more_columns: bool) -> Self {
        match (more_rows, more_columns) {
            (false, false) => Self::Single,
            (true, true) => Self::UnknownOrMatrix,
            _ => Self::Multiple,
        }
    }
}

fn vector_address(text: &str) -> VectorShape {
    let address = text.rsplit('!').next().unwrap_or(text).trim().trim_start_matches('=');
    crate::load::address::area(&address.replace('$', ""))
        .map(|(top, left, bottom, right)| VectorShape::from_axes(top != bottom, left != right))
        .unwrap_or_default()
}

struct Walk<'n, 'd> {
    name_formula: &'n dyn Fn(Option<&str>, &str) -> Option<&'d str>,
    /// The workbook's links to other workbooks: each link's number and its target's file name in
    /// upper case (dc-ylr).
    links: &'n [(u32, String)],
    /// The formula took its file form when it was entered ([`held_file_form`]).
    held: bool,
    /// Edits of the `=`-prefixed source, as (start, end, replacement) in UTF-16 code units.
    edits: Vec<(usize, usize, String)>,
    dynamic: bool,
    /// A range meets an operator or a parameter that takes one value: a legacy formula would
    /// intersect it with the formula's row or column there.
    intersects: bool,
    /// The LET and LAMBDA parameters in scope, innermost last, with the shape of each value.
    scopes: Vec<BTreeMap<String, Shape>>,
}

/// Whether `text` is a single-cell A1 reference (`B3`, `$B$3`).
fn is_cell(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    if bytes.get(at) == Some(&b'$') {
        at += 1;
    }
    let letters = bytes[at..]
        .iter()
        .take_while(|b| b.is_ascii_alphabetic())
        .count();
    if !(1..=3).contains(&letters) {
        return false;
    }
    at += letters;
    if bytes.get(at) == Some(&b'$') {
        at += 1;
    }
    let digits = &bytes[at..];
    !digits.is_empty() && digits.iter().all(u8::is_ascii_digit) && digits[0] != b'0'
}

/// Whether a defined name's formula is a constant (a number, a text, a logical or an error).
fn is_constant(formula: &str) -> bool {
    let text = formula.trim();
    let text = text.strip_prefix('=').unwrap_or(text);
    text.parse::<f64>().is_ok()
        || (text.starts_with('"') && text.ends_with('"') && text.len() >= 2)
        || text.eq_ignore_ascii_case("TRUE")
        || text.eq_ignore_ascii_case("FALSE")
        || text.starts_with('#')
}

/// Whether `name` starts with the first five letters of a file prefix ([`calc_catalogue::FILE_NAME_PREFIXES`]),
/// in any ASCII case.
fn has_prefix(name: &str) -> bool {
    let lower = name.get(..5).map(str::to_ascii_lowercase);
    lower.is_some_and(|lower| {
        calc_catalogue::FILE_NAME_PREFIXES
            .iter()
            .any(|prefix| prefix[..5] == lower)
    })
}

fn first_token(node: &SyntaxNode) -> Option<&Token> {
    node.children().iter().find_map(|child| match child {
        SyntaxChild::Token(token) => Some(token),
        SyntaxChild::Node(_) => None,
    })
}

/// The argument nodes of an argument list.
fn arguments(list: &SyntaxNode) -> Vec<&SyntaxNode> {
    list.child_nodes().collect()
}

impl Walk<'_, '_> {
    fn parameter(&self, name: &str) -> Option<Shape> {
        let upper = name.to_uppercase();
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(&upper).copied())
    }

    fn insert(&mut self, at: usize, text: &str) {
        self.edits.push((at, at, text.to_owned()));
    }

    /// dc-ylr: the qualifier of `node` written with the number of the workbook's link to the
    /// book it names by file name (`[Book2.xlsx]Sheet1` as `[1]Sheet1`, a folder before it
    /// dropped); quoted when the sheet's name needs it, as Excel writes `'[1]My Sheet'!A1`.
    fn number_external_book(&mut self, node: &SyntaxNode) {
        let Some(SyntaxChild::Token(qualifier)) = node.children().first() else {
            return;
        };
        let (quoted, text) = match qualifier.kind() {
            TokenKind::BracketedQualifier => (false, qualifier.text().to_owned()),
            TokenKind::QuotedIdentifier => {
                let inner = qualifier.text();
                let inner = inner
                    .strip_prefix('\'')
                    .and_then(|t| t.strip_suffix('\''))
                    .unwrap_or(inner);
                (true, inner.to_owned())
            }
            _ => return,
        };
        let Some((folder, rest)) = text.split_once('[') else {
            return;
        };
        let Some((book, sheet)) = rest.split_once(']') else {
            return;
        };
        if sheet.is_empty() || (folder.is_empty() && book.parse::<u32>().is_ok()) {
            return;
        }
        let wanted = book.to_uppercase();
        let Some(&(number, _)) = self.links.iter().find(|(_, name)| *name == wanted) else {
            return;
        };
        let plain = sheet
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
            && sheet
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
        let written = if plain {
            // A quoted name doubles its quotes; a plain one holds none.
            format!("[{number}]{sheet}")
        } else if quoted {
            format!("'[{number}]{sheet}'")
        } else {
            format!("'[{number}]{}'", sheet.replace('\'', "''"))
        };
        let span = qualifier.span();
        self.edits.push((span.start, span.end(), written));
    }

    fn name_shape(&self, sheet: Option<&str>, text: &str) -> Shape {
        if sheet.is_none()
            && (text.eq_ignore_ascii_case("TRUE") || text.eq_ignore_ascii_case("FALSE") || is_cell(text))
        {
            let value = !is_cell(text);
            return Shape { value, ..Shape::default() };
        }
        let formula = (self.name_formula)(sheet, text);
        Shape {
            multi: formula.is_none_or(|formula| !is_constant(formula)),
            vector: formula.map(vector_address).unwrap_or_default(),
            ..Shape::default()
        }
    }

    fn walk(&mut self, node: &SyntaxNode, depth: usize) -> Result<Shape, FileFormError> {
        if depth > MAX_DEPTH {
            return Err(FileFormError::TooDeep);
        }
        let multi = |multi| Ok(Shape { multi, ..Shape::default() });
        let value = |multi| Ok(Shape { multi, value: true, ..Shape::default() });
        match node.kind() {
            SyntaxKind::NumberLiteralExpr | SyntaxKind::StringLiteralExpr | SyntaxKind::ErrorLiteralExpr => {
                value(false)
            }
            SyntaxKind::OmittedArgExpr | SyntaxKind::MissingExpr => multi(false),
            SyntaxKind::ArrayLiteralExpr => {
                for child in node.child_nodes() {
                    self.walk(child, depth + 1)?;
                }
                // Keep the literal's dimensions through parentheses and LET
                // bindings, including a second name bound to the first (dc-mlhgn).
                let separators = |kind| {
                    node.children()
                        .iter()
                        .any(|child| matches!(child, SyntaxChild::Token(t) if t.kind() == kind))
                };
                let (rows, columns) = (separators(TokenKind::Semicolon), separators(TokenKind::Comma));
                let vector = VectorShape::from_axes(rows, columns);
                Ok(Shape { multi: true, constant_array: true, vector, column: rows && !columns, ..Shape::default() })
            }
            SyntaxKind::IdentifierExpr | SyntaxKind::QuotedIdentifierExpr => {
                let tokens = node.tokens();
                if tokens
                    .iter()
                    .any(|token| token.kind() == TokenKind::BracketedQualifier)
                {
                    return multi(true);
                }
                let Some(token) = tokens.first() else {
                    return multi(false);
                };
                // A cell's spelling is the cell: Excel reads a formula that declares a cell as a
                // LET name in R1C1 notation, and its file form writes each use of the name with
                // `_xlpm.` (calc_fml::reference::read_entry_in_r1c1; sweep280 money r18 RG:
                // `=LET(A1,2,A1+R[-6]C[-4])` in E7 is 5).
                if token.kind() == TokenKind::Identifier
                    && !is_cell(token.text())
                    && let Some(parameter) = self.parameter(token.text())
                {
                    self.insert(token.span().start, calc_catalogue::PARAMETER_PREFIX);
                    return Ok(parameter);
                }
                if token.kind() == TokenKind::Identifier
                    && tokens.len() == 1
                    && !is_cell(token.text())
                    && !token.text().eq_ignore_ascii_case("TRUE")
                    && !token.text().eq_ignore_ascii_case("FALSE")
                    && function(token.text()).is_some()
                    && !absent_on_windows(token.text())
                    && !self.held
                    && (self.name_formula)(None, token.text()).is_none()
                {
                    self.insert(token.span().start, calc_catalogue::FUNCTION_VALUE_PREFIX);
                    return multi(false);
                }
                Ok(self.name_shape(None, token.text()))
            }
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => {
                if node.kind() == SyntaxKind::QualifiedReferenceExpr {
                    self.number_external_book(node);
                    if let Some((sheet, name)) = calc_fml::reference::qualified_name(node)
                        && !is_cell(name.text())
                    {
                        // A sheet-qualified identifier is a name, never a bare function value.
                        return Ok(self.name_shape(Some(&sheet), name.text()));
                    }
                }
                let mut shape = Shape::default();
                for child in node.child_nodes() {
                    shape = self.walk(child, depth + 1)?;
                }
                // A qualified name or cell keeps its own shape.
                Ok(Shape {
                    multi: shape.multi,
                    vector: shape.vector,
                    range: shape.range,
                    ..Shape::default()
                })
            }
            SyntaxKind::RangeExpr | SyntaxKind::UnionExpr | SyntaxKind::IntersectionExpr => {
                for child in node.child_nodes() {
                    self.walk(child, depth + 1)?;
                }
                let vector = if node.kind() == SyntaxKind::RangeExpr {
                    vector_address(&node.text())
                } else {
                    VectorShape::default()
                };
                Ok(Shape { multi: true, vector, range: true, ..Shape::default() })
            }
            SyntaxKind::GroupingExpr => {
                let mut shape = Shape::default();
                for child in node.child_nodes() {
                    shape = self.walk(child, depth + 1)?;
                }
                Ok(shape)
            }
            SyntaxKind::BinaryExpr => {
                // A chain of left-associative operators (`1+1+...+1`) is walked along its left
                // spine, not by recursion, so a long chain is not a deep walk.
                let mut rights = Vec::new();
                let mut current = node;
                while current.kind() == SyntaxKind::BinaryExpr {
                    let mut operands = current.child_nodes();
                    let (left, right) = (operands.next(), operands.next());
                    rights.extend(right);
                    match left {
                        Some(left) => current = left,
                        None => break,
                    }
                }
                let mut any = false;
                for operand in (current.kind() != SyntaxKind::BinaryExpr)
                    .then_some(&current)
                    .into_iter()
                    .chain(rights.iter().rev())
                {
                    let shape = self.walk(operand, depth + 1)?;
                    any |= shape.multi;
                    self.intersects |= shape.range;
                }
                if any {
                    self.dynamic = true;
                }
                value(any)
            }
            SyntaxKind::PrefixExpr => {
                let operator = first_token(node).map(|token| (token.kind(), token.span()));
                let operand = node.child_nodes().next();
                match (operator, operand) {
                    (Some((TokenKind::At, span)), Some(operand)) => {
                        let shape = self.walk(operand, depth + 1)?;
                        let _ = shape;
                        let file_name = calc_catalogue::unheld::operator_file_spelling(
                            calc_catalogue::unheld::IMPLICIT_INTERSECTION_ID,
                        )
                        .expect("the implicit-intersection file spelling");
                        self.edits
                            .push((span.start, span.end(), format!("{file_name}(")));
                        self.insert(operand.span().end(), ")");
                        multi(false)
                    }
                    (operator, Some(operand)) => {
                        let shape = self.walk(operand, depth + 1)?;
                        if shape.multi {
                            self.dynamic = true;
                        }
                        self.intersects |= shape.range;
                        // A prefix operator's result is a value, a unary `+` too: it reads the
                        // cell it is given (cfr2 fx-fn-e5f-4: `=ISREF(+A1)` FALSE, and
                        // `=DELTA(INDEX(+A1,0,0),2)` #VALUE! as `=DELTA(INDEX(-A1,0,0),-2)` is).
                        value(shape.multi)
                    }
                    (_, None) => multi(false),
                }
            }
            SyntaxKind::PostfixExpr => {
                let operand = node.child_nodes().next();
                let operator = node.children().iter().rev().find_map(|child| match child {
                    SyntaxChild::Token(token) => Some((token.kind(), token.span())),
                    SyntaxChild::Node(_) => None,
                });
                let Some(operand) = operand else {
                    return multi(false);
                };
                if let Some((TokenKind::Hash, span)) = operator {
                    // Inserted before the operand's own edits at the same place.
                    let file_name = calc_catalogue::unheld::operator_file_spelling(
                        calc_catalogue::unheld::SPILL_ID,
                    )
                    .expect("the spill file spelling");
                    self.insert(operand.span().start, &format!("{file_name}("));
                    self.walk(operand, depth + 1)?;
                    self.edits.push((span.start, span.end(), ")".to_owned()));
                    return multi(true);
                }
                let shape = self.walk(operand, depth + 1)?;
                self.intersects |= shape.range;
                match operator {
                    _ => {
                        if shape.multi {
                            self.dynamic = true;
                        }
                        value(shape.multi)
                    }
                }
            }
            SyntaxKind::InvokeExpr => {
                for child in node.child_nodes() {
                    match child.kind() {
                        SyntaxKind::ArgumentList => {
                            for argument in arguments(child) {
                                self.walk(argument, depth + 1)?;
                            }
                        }
                        _ => {
                            self.walk(child, depth + 1)?;
                        }
                    }
                }
                self.dynamic = true;
                multi(true)
            }
            SyntaxKind::CallExpr => self.call(node, depth),
            // A trim reference (dc-h9u) as Excel 16.0.20527 saves it: `C1:.C20` as
            // `_xlfn._TRO_TRAILING(C1:C20)`, `C1.:C20` as `_xlfn._TRO_LEADING(C1:C20)` and
            // `C1.:.C20` as `_xlfn._TRO_ALL(C1:C20)`.
            SyntaxKind::TrimRangeExpr => {
                let tokens: Vec<&calc_fml::syntax::Token> = node
                    .children()
                    .iter()
                    .filter_map(|child| match child {
                        SyntaxChild::Token(token) => Some(token),
                        SyntaxChild::Node(_) => None,
                    })
                    .collect();
                let operator: String = tokens.iter().map(|token| token.text()).collect();
                let (prefix, name) =
                    calc_catalogue::unheld::trim_reference_file_spelling(&operator)
                        .ok_or(FileFormError::Unreadable)?;
                let function = format!("{}{name}(", prefix.text());
                let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else {
                    return Err(FileFormError::Unreadable);
                };
                self.insert(node.span().start, &function);
                for child in node.child_nodes() {
                    self.walk(child, depth + 1)?;
                }
                self.edits
                    .push((first.span().start, last.span().end(), ":".to_owned()));
                self.insert(node.span().end(), ")");
                multi(true)
            }
            SyntaxKind::ArgumentList => {
                for argument in arguments(node) {
                    self.walk(argument, depth + 1)?;
                }
                multi(false)
            }
            SyntaxKind::FormulaRoot | SyntaxKind::UnsupportedExpr => {
                let mut shape = Shape::default();
                for child in node.child_nodes() {
                    shape = self.walk(child, depth + 1)?;
                }
                Ok(shape)
            }
        }
    }

    fn call(&mut self, node: &SyntaxNode, depth: usize) -> Result<Shape, FileFormError> {
        let Some(name) = first_token(node) else {
            return Ok(Shape { multi: true, ..Shape::default() });
        };
        let list = node
            .child_nodes()
            .next()
            .expect("a call holds its argument list");
        let arguments = arguments(list);
        let text = name.text();
        // A call of a LET-bound function. A call's name is a built-in function's first, as Excel
        // resolves it (Excel 16.0.20625, sweep280 whole r15 nm2: `=LET(t,7,T(t))` is "",
        // `=LET(abs,LAMBDA(x,x*10),abs(-5))` 5, `=LET(f,LAMBDA(x,x*10),F(5))` 50).
        if self.parameter(text).is_some() && !is_function(text) {
            self.insert(name.span().start, calc_catalogue::PARAMETER_PREFIX);
            for argument in &arguments {
                self.walk(argument, depth + 1)?;
            }
            self.dynamic = true;
            return Ok(Shape { multi: true, ..Shape::default() });
        }
        let prefixed = has_prefix(text);
        let plain = if prefixed {
            text.rsplit('.').next().unwrap_or(text)
        } else {
            text
        };
        let upper = plain.to_ascii_uppercase();
        // A file prefix is part of a call's identity: in particular, a forced UDF
        // with the spelling of a language function has ordinary arguments. Only
        // the built-in's measured file spelling can introduce parameter bindings.
        let entry = function(plain);
        let binding_form = calc_catalogue::binding_form(&upper);
        let language_binding = binding_form.is_some()
            && (!prefixed
                || entry.is_some_and(|entry| {
                    format!(
                        "{}{}",
                        calc_catalogue::file_prefix(entry.name)
                            .expect("measured function prefix")
                            .text(),
                        entry.name
                    )
                    .eq_ignore_ascii_case(text)
                }));
        if let Some(form) = binding_form.filter(|_| language_binding) {
            if !prefixed {
                self.insert(name.span().start, calc_catalogue::FUTURE_FUNCTION_PREFIX);
            }
            return self.binding(form, &arguments, depth);
        }
        // Prefix and array-shape measurements are independent: a function may have a
        // measured file spelling even when its array positions have not been measured.
        if !prefixed && let Some(prefix) = calc_catalogue::file_prefix(&upper) {
            let prefix = prefix.text();
            if !prefix.is_empty() {
                self.insert(name.span().start, prefix);
            }
        }
        let mut shapes = Vec::with_capacity(arguments.len());
        for argument in &arguments {
            shapes.push(self.walk(argument, depth + 1)?);
        }
        let Some(entry) = entry else {
            // A function Excel does not know may return an array (measured: an unknown
            // function's call alone is stored as a dynamic array).
            return Ok(Shape { multi: true, ..Shape::default() });
        };
        let count = arguments.len();
        let base = if entry.bases.is_empty() {
            false
        } else {
            let at = count.saturating_sub(entry.first_count);
            entry.bases[at.min(entry.bases.len() - 1)]
        };
        let mut multi = base;
        let rule = calc_catalogue::file_shape_rule(&upper);
        let grouped_index = rule == FileShapeRule::IndexNumbers
            && shapes.first().is_some_and(|shape| shape.group_cells);
        // A selected group cell can expose an array even with scalar row and column selectors.
        // Keep array evaluation inside scalar consumers such as SUM too (dc-h9u.2).
        if grouped_index {
            multi = true;
            self.dynamic = true;
        }
        // Excel 20625 (dc-mlhgn): INDEX(A5:B6,0.5,1) spills the whole
        // first column. Only selectors of at least one are sure to
        // select a single position. Leave rounding near one to INDEX.
        let literal_index = rule == FileShapeRule::IndexNumbers
            && arguments.len() >= 2
            && arguments.iter().skip(1).take(2).all(|argument| {
                argument.kind() == SyntaxKind::NumberLiteralExpr
                    && argument
                        .text()
                        .trim()
                        .parse::<f64>()
                        .is_ok_and(|n| n >= 1.0)
            });
        // Excel 20625 (dc-mlhgn): INDEX(matrix, 1) returns a whole row
        // from a value array, even under T. A range uses reference
        // selection instead. Keep two positive integer selectors scalar.
        if literal_index && count == 2
            && (shapes[0].array_result || (shapes[0].constant_array && shapes[0].vector == VectorShape::UnknownOrMatrix))
        {
            multi = true;
            self.dynamic = true;
        }
        // INDEX with a row number alone over an array of more than one row gives that row, an
        // array also when the array has one column: a value parameter runs over its one element
        // as over `{2}` (Excel 16.0.20625, sweep280 money r13 IX2: `=TYPE(INDEX({3;2},2))` 64, and
        // `WEEKNUM(45000,INDEX({3;2},2))`, `INDEX({2;3},1.5)` or `INDEX(LET(m,{3;2},m),2)` leaves a
        // later WEEKNUM no week start; over one row, or with both numbers, INDEX gives the element:
        // `=TYPE(INDEX({2,3},1))` and `=TYPE(INDEX({3;2},2,1))` 1).
        let one_row = literal_index && count == 2 && shapes[0].constant_array && shapes[0].column;
        // Excel 20625 (dc-mlhgn): XLOOKUP(1,{1},{1;2}) spills both
        // values. Only multiple keys constrain a return vector to one
        // value. A computed key array may have just one element.
        let lookup_vector = rule == FileShapeRule::LookupRange
            && shapes.get(1).is_some_and(|shape| shape.vector == VectorShape::Multiple)
            && shapes.get(2).is_some_and(|shape| shape.vector != VectorShape::UnknownOrMatrix);
        let takes_ranges = rule == FileShapeRule::TakesRanges;
        let declaration = calc_catalogue::named(&upper);
        for (position, shape) in shapes.iter().enumerate() {
            // A value parameter of these functions (TRIMRANGE's trim_rows and trim_cols, GROUPBY's
            // and PIVOTBY's field_headers and depths) takes one value: an array there runs the call
            // once per element, though their ranges make no dynamic array (Excel 16.0.20625,
            // sweep280 money r9 TRIM1, r11 TR1, GBV: `=ROWS(INDEX(TRIMRANGE(B1:B10,{1,2}),2))` 5,
            // `=COLUMNS(TRIMRANGE(B1:B10,{1,2}))` 2, `=ROWS(GROUPBY({"a";"b";"c"},{1;2;3},SUM,{0;0}))` 2).
            let lifts_value = takes_ranges
                && (shape.constant_array || shape.array_result)
                && declaration.is_some_and(|declaration| {
                    declaration
                        .parameter(position)
                        .is_some_and(|parameter| parameter.class == calc_catalogue::ParameterClass::Value)
                });
            if lifts_value {
                self.dynamic = true;
                multi = true;
                continue;
            }
            if !shape.multi
                || takes_ranges
                || entry.positions.is_empty()
                || (literal_index && position == 0)
                || (lookup_vector && position == 2)
            {
                continue;
            }
            let lifts_range = declaration.map_or(
                entry.positions[position.min(entry.positions.len() - 1)],
                |declaration| calc_catalogue::file_form_lifts_range(declaration, entry, position),
            );
            // A value parameter whose range is not stored as a dynamic array still lifts over an
            // array constant (Excel 16.0.20625: EOMONTH({40000;41000},0) spills 40025|41029).
            // So does one over the array a function makes (EDATE(45000,SEQUENCE(2)),
            // LET(x,SEQUENCE(2),EDATE(x,1)) and IMABS(HSTACK(1,2)) spill); one that may give a
            // reference (TAKE, INDEX) is left to the range rule above.
            let lifts_constant = (shape.constant_array || shape.array_result)
                && declaration.is_some_and(|declaration| {
                    calc_catalogue::lifts_only_array_constants(declaration, position)
                });
            // AGGREGATE runs once for each element of an array constant given as ref2 or later
            // (the catalogue's lift_references_after_ref1), where a legacy formula passes the
            // array whole: Excel 16.0.20625 (cell-context reference-arrays) spills
            // AGGREGATE(9,0,A1:A2,{1;2}) as #VALUE!|#VALUE! and AGGREGATE(14,0,A1:A6,{1;2}) as 6|5.
            let lifts_after_ref1 = shape.constant_array
                && declaration.is_some_and(|declaration| {
                    let from = usize::from(declaration.traits().lift_references_from);
                    from > 0 && position >= from
                });
            // The CUBE functions run once per cell of a range or an array at these arguments and
            // spill the answers (Excel 16.0.20625, sweep280 cube1: `=CUBESETCOUNT(D2:D3)`), though
            // the table, measured without a cube, has no such position for them.
            let lifts_in_kernel = declaration
                .and_then(|declaration| declaration.parameter(position))
                .is_some_and(|parameter| parameter.kernel_lifts);
            if lifts_range || lifts_constant || lifts_after_ref1 || lifts_in_kernel {
                // A range where the function takes one value: evaluated elementwise, which a
                // legacy formula would intersect instead.
                self.intersects |= lifts_range && shape.range;
                self.dynamic = true;
                multi = true;
            }
        }
        // INDEX with a row or column number of 0 gives a whole column or row: of a reference a
        // reference, and of a value an array the function makes, which a value parameter lifts
        // over as over SEQUENCE's, so the formula is a dynamic array (Excel 16.0.20625, sweep280
        // whole r16 bx1: `=EDATE(INDEX(1,0,0),0)` #VALUE!, the dynamic answer, where cfr2
        // fx-fn-pxt-1's `=@EDATE(INDEX(1,0,0),0)`, stored without its `@` as a legacy formula, is 1).
        // Any value is so, a worked-out one too (cfr2 fx-fn-e5f-2: `=DELTA(INDEX(1+1,0,0),2)`
        // #VALUE! as `=DELTA(INDEX(2,0,0),2)` is, while `=DELTA(INDEX(A1,0,0),2)` is 1).
        let mut index_array = false;
        if rule == FileShapeRule::IndexNumbers
            && arguments.iter().skip(1).take(2).any(|argument| {
                argument.kind() == SyntaxKind::NumberLiteralExpr && argument.text().trim() == "0"
            })
        {
            multi = true;
            index_array = shapes
                .first()
                .is_some_and(|shape| shape.constant_array || shape.array_result || shape.value);
        }
        let group_cells = matches!(upper.as_str(), "GROUPBY" | "PIVOTBY")
            || (grouped_index && !(literal_index && arguments.len() >= 3));
        let one_element = one_row && !multi;
        let gives_value = declaration.is_some_and(|d| !d.result().may_be_reference_or_callable());
        let array_result = index_array || (base && gives_value);
        // IF and CHOOSE give one of their branches as the operand it is, so the call is a value
        // where a branch it may give is one (cfr2 fx-fn-e5f-4: `=DELTA(INDEX(IF(1,2),0,0),2)` and
        // `=DELTA(INDEX(CHOOSE(1,2),0,0),2)` #VALUE!, `=DELTA(INDEX(IF(1,A1),0,0),2)` 1).
        let chosen_value = declaration.is_some_and(|d| d.result() == calc_catalogue::ResultForm::Chosen)
            && shapes.iter().skip(1).any(|shape| shape.value);
        let vector = if one_element { VectorShape::Single } else { VectorShape::default() };
        Ok(Shape {
            multi: multi || one_element,
            group_cells,
            constant_array: one_element,
            vector,
            array_result,
            one_element,
            value: gives_value || chosen_value,
            ..Shape::default()
        })
    }

    /// LET (`name, value, ..., body`) or LAMBDA (`parameter, ..., body`): each parameter gets
    /// `_xlpm.` (an optional LAMBDA parameter `[y]` becomes `_xlop.y`) and is in scope after its
    /// declaration.
    fn binding(
        &mut self,
        form: BindingForm,
        arguments: &[&SyntaxNode],
        depth: usize,
    ) -> Result<Shape, FileFormError> {
        self.scopes.push(BTreeMap::new());
        let last = arguments.len().saturating_sub(1);
        let mut shape = Shape::default();
        let mut index = 0;
        while index < arguments.len() {
            let argument = arguments[index];
            let declares = index < last && (form == BindingForm::Lambda || index % 2 == 0);
            if declares {
                let token = argument.tokens().into_iter().next().cloned();
                match token {
                    Some(token) if token.kind() == TokenKind::BracketedQualifier => {
                        let inner = token.text().trim_start_matches('[').trim_end_matches(']');
                        let span = token.span();
                        self.edits
                            .push((span.start, span.end(), format!("{}{inner}", calc_catalogue::OPTIONAL_PARAMETER_PREFIX)));
                        self.scopes
                            .last_mut()
                            .expect("a scope")
                            .insert(inner.to_uppercase(), Shape::default());
                    }
                    Some(token)
                        if token.kind() == TokenKind::Identifier && !has_prefix(token.text()) =>
                    {
                        self.insert(token.span().start, calc_catalogue::PARAMETER_PREFIX);
                        let value = if form == BindingForm::Let {
                            match arguments.get(index + 1) {
                                Some(value) => {
                                    let shape = self.walk(value, depth + 1)?;
                                    index += 1;
                                    shape
                                }
                                None => Shape::default(),
                            }
                        } else {
                            Shape::default()
                        };
                        self.scopes
                            .last_mut()
                            .expect("a scope")
                            .insert(token.text().to_uppercase(), value);
                    }
                    Some(token) if token.kind() == TokenKind::Identifier => {
                        let name = token
                            .text()
                            .split_once('.')
                            .map_or(token.text(), |(_, name)| name);
                        let value = if form == BindingForm::Let {
                            match arguments.get(index + 1) {
                                Some(value) => {
                                    let shape = self.walk(value, depth + 1)?;
                                    index += 1;
                                    shape
                                }
                                None => Shape::default(),
                            }
                        } else {
                            Shape::default()
                        };
                        self.scopes
                            .last_mut()
                            .expect("a scope")
                            .insert(name.to_uppercase(), value);
                    }
                    _ => {
                        self.walk(argument, depth + 1)?;
                    }
                }
            } else {
                shape = self.walk(argument, depth + 1)?;
            }
            index += 1;
        }
        self.scopes.pop();
        if form == BindingForm::Lambda {
            // A LAMBDA's value is a function, which only a call (an InvokeExpr) applies.
            return Ok(Shape::default());
        }
        Ok(shape)
    }
}

/// The file form of `formula`, which a user authored: its text with the prefixes Excel writes,
/// and whether Excel stores it as a dynamic array. `names` are the workbook's defined names,
/// which tell a constant name from one that may hold several values.
pub fn file_form(formula: &FormulaText, names: &[DefinedName]) -> Result<FileForm, FileFormError> {
    file_form_with_links(formula, names, &[])
}

/// [`file_form`] in a workbook with links to other workbooks, `links` giving each link's number
/// and the file name of the book it targets (dc-ylr): a reference naming such a book by file name
/// is written by the link's number.
pub fn file_form_with_links(
    formula: &FormulaText,
    names: &[DefinedName],
    links: &[(u32, String)],
) -> Result<FileForm, FileFormError> {
    file_form_with_lookup(
        formula,
        &|_, text| {
            names
                .iter()
                .find(|name| calc_doc_model::value::defined_names_equal(&name.name, text))
                .map(|name| name.formula.as_str())
        },
        links,
    )
}

/// [`file_form_with_links`] of a formula the model holds, for the save. One entered in this session took its file
/// form then, so a bare name in it that is a function's too (`Rate`, once the name is deleted) is that name and no
/// function's value (dc-v3ikr.10).
pub(super) fn held_file_form(
    formula: &FormulaText,
    names: &[DefinedName],
    links: &[(u32, String)],
) -> Result<FileForm, FileFormError> {
    walked_file_form(
        formula,
        &|_, text| {
            names
                .iter()
                .find(|name| calc_doc_model::value::defined_names_equal(&name.name, text))
                .map(|name| name.formula.as_str())
        },
        links,
        formula.is_form_explicit(),
    )
}

/// The same file-form walk with a caller's scoped name lookup. This lets authored
/// snapshots and pending batches use the canonical name table without flattening it.
/// The first callback argument is an explicit sheet qualifier, or `None` for the caller's scope.
pub fn file_form_with_lookup<'d>(
    formula: &FormulaText,
    name_formula: &dyn Fn(Option<&str>, &str) -> Option<&'d str>,
    links: &[(u32, String)],
) -> Result<FileForm, FileFormError> {
    walked_file_form(formula, name_formula, links, false)
}

fn walked_file_form<'d>(
    formula: &FormulaText,
    name_formula: &dyn Fn(Option<&str>, &str) -> Option<&'d str>,
    links: &[(u32, String)],
    held: bool,
) -> Result<FileForm, FileFormError> {
    let links: Vec<(u32, String)> = links
        .iter()
        .map(|(number, name)| (*number, name.to_uppercase()))
        .collect();
    let units = formula.text().utf16_code_units();
    let text = String::from_utf16(units).map_err(|_| FileFormError::Unreadable)?;
    let source = format!("={text}");
    let tree = parse_formula(&source);
    if !tree.diagnostics().is_empty() {
        return Err(FileFormError::Unreadable);
    }
    let mut walk = Walk {
        name_formula,
        held,
        links: &links,
        edits: Vec::new(),
        dynamic: false,
        intersects: false,
        scopes: Vec::new(),
    };
    let Some(expression) = tree.expression() else {
        return Err(FileFormError::Unreadable);
    };
    // A top-level @ can be dropped when choosing legacy intersection. An explicitly
    // dynamic formula retains SINGLE: removing it would change the expression into a spill.
    // So does one whose operand holds a place where a legacy formula would intersect a range
    // (a range meeting an operator or a single-value argument): there @ takes the first element of
    // the computed array, not the intersection (Excel 16.0.20625, batch c12 of 2026-12-18:
    // `=@(B2:C2*1)` at AC1 is B2's value where legacy intersection gives #VALUE!, and in E110 over
    // B110:E110 it is B110's). An operand that only may give an array (`@(AsyncEcho(A1)+2)`, a
    // UDF's result) drops it: legacy evaluation and @ both take the first element there.
    let (expression, dropped) = match (expression.kind(), first_token(expression)) {
        (SyntaxKind::PrefixExpr, Some(token))
            if token.kind() == TokenKind::At
                && !(formula.is_form_explicit()
                    && formula.form() == calc_doc_model::FormulaForm::Dynamic) =>
        {
            let span = token.span();
            match expression.child_nodes().next() {
                Some(operand) => {
                    let mut inside = Walk {
                        name_formula,
                        held,
                        links: &links,
                        edits: Vec::new(),
                        dynamic: false,
                        intersects: false,
                        scopes: Vec::new(),
                    };
                    inside.walk(operand, 0)?;
                    if inside.intersects {
                        (expression, None)
                    } else {
                        (operand, Some(span))
                    }
                }
                None => (expression, None),
            }
        }
        _ => (expression, None),
    };
    let shape = walk.walk(expression, 0)?;
    if dropped.is_none() && shape.multi && !shape.one_element {
        walk.dynamic = true;
    }
    if dropped.is_some() {
        walk.dynamic = false;
    }
    if let Some(span) = dropped {
        walk.edits.push((span.start, span.end(), String::new()));
    }
    // Apply the edits to the source's UTF-16 code units, then drop the leading `=`.
    let source_units: Vec<u16> = source.encode_utf16().collect();
    let mut edits = walk.edits;
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    let mut out = Vec::with_capacity(source_units.len() + 16);
    let mut at = 0;
    for (start, end, replacement) in edits {
        if start < at {
            continue;
        }
        out.extend_from_slice(&source_units[at..start]);
        out.extend(replacement.encode_utf16());
        at = end;
    }
    out.extend_from_slice(&source_units[at..]);
    out.remove(0);
    Ok(FileForm {
        text: out,
        dynamic: walk.dynamic,
    })
}
