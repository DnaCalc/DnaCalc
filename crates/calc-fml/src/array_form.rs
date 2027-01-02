//! The walk over a formula's syntax that says what Excel makes of it before it calculates. It answers
//! two questions ([`Question`]) by one decision:
//!
//! - whether Excel stores the formula as a dynamic array, with the edits that turn the text a user
//!   typed into the text a file holds (calc-doc `save::file_form`, which documents both);
//! - whether it is an array formula: one in which an array held in a cell of an array (GROUPBY's and
//!   PIVOTBY's cells can hold one) is read as the array it is, where any other formula reads it as a
//!   legacy formula reads a reference ([`crate::eval::CompiledPlan::reads_whole`]).
//!
//! A formula is an array formula when its answer is more than one value, or when anywhere in it,
//! a LAMBDA's body and a LET value never used included, a place that takes one value is given more:
//! an operand of an operator, a value parameter, or a place where a legacy formula intersects a
//! reference (TRANSPOSE's, TYPE's) given what may be one. A place that takes the array whole
//! (SORT's, VSTACK's, IF's branches) does not make it one, nor does an array constant that selects
//! (IF's condition, CHOOSE's index) or a call of a LAMBDA by itself. A parameter that reads one value
//! though a range reaches it whole (TEXTSPLIT's delimiters, CHOOSEROWS' row numbers, EXPAND's
//! pad_with) makes one with a range and not with an array, and an array given to a parameter that
//! takes only a reference (SUMIF's range) makes one.
//!
//! What is stored differs from what is read whole in two places, each measured (dc-i2k9s): INDEX of a
//! value with a 0 (`=EDATE(INDEX(1,0,0),0)` is stored as an array formula) and XLOOKUP over array constants
//! of one row or column (stored as an ordinary one). An array given to a parameter that takes a reference is stored
//! as one (`=COUNTBLANK(IF(TRUE,{1,2}))` spills two errors); how it reads a held array is not measured.
//!
//! Three kinds of call take an array whole below a place that takes one (ROWS's, SORT's, passed
//! down through operators and value parameters, not into LET), and make an array formula anywhere else:
//!
//! - IFERROR and IFNA, over a fallback or over what cannot be a reference;
//! - ROW and COLUMN over several cells, and a function that takes only a reference (ISFORMULA);
//! - N, T and the ToolPak's kind, which take a range whole, over what may be one: a name, or a call
//!   that may return a reference. Operators and value parameters take what these give whole too.
//!
//! What is more than one value, and what may be a reference:
//!
//! - INDEX gives one value where its row and column are whole numbers of at least 1 written as such,
//!   and with a 0 more than one only where its array does. OFFSET gives one cell where its height and
//!   width are written as 1. XLOOKUP gives one where both its arrays are references of one row
//!   or column: written ranges, whole rows and columns, table columns, or names for them (dc-lugja).
//! - A LET name, a LAMBDA parameter and a call of either may give an array or a reference, and IF,
//!   CHOOSE, INDEX, OFFSET and INDIRECT a reference. TAKE, DROP, XLOOKUP, SWITCH and IFS count as
//!   references for N's kind alone.
//!
//! eval1 q21 and q22 asked this of 481 functions, each with single values and with a range, an array
//! constant and TAKE of a range at the parameters that can take one: 1,394 of the 1,406 calls agree.
//! The other 12 are T.DIST and its kind beside a LET name `t`, which Excel reads as a field of `t`.
//!
//! Excel 16.0.20625, eval1 q5 to q7, q11, q12 and q14 to q17, read off `=LET(t,TRANSPOSE(INDEX(GROUPBY(
//! {"m";"n"},{4;6},LAMBDA(x,{3,9,4}),0,0),1,2)),z,E,SUM(t))`, 16 in an array formula and 3 in any other:
//! 16 with E `A1:A2+1`, `SUM(TRANSPOSE({1;2}*1))`, `ROWS(N({1;2}))`, `ROW(A1:A2)`, `ROWS(-ROW(A1:A2))`,
//! `SUM(IFERROR({1;2},0))`, `ROWS(IFERROR({1;2},0)*1)` or `SUM(N(IF(TRUE,{1;2})))`, 3 with `A1:A2`,
//! `SORT({1;2})`, `ROWS(IFERROR({1;2},0))`, `SORT(ROW(A1:A2))`, `N(A1:A2)`, `ROWS(N(IF(TRUE,{1;2}))*2)`,
//! `IF({TRUE;FALSE},1,2)`, `INDEX({1;2},1,1)+0` or `INDEX(5,0,0)+0`.

use crate::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TextSpan, Token, TokenKind};
use calc_catalogue::{BindingForm, FileShapeRule, FunctionFileForm};
use crate::reference::a1_cell as is_cell;
use std::collections::BTreeMap;

/// What [`walk`] is asked of a formula; see the module documentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// Whether Excel stores the formula as a dynamic array.
    Stored,
    /// The file text of a formula the model holds, which took its stored form when it was entered: a bare name in
    /// it that is a function's too is a name, and no function's value (dc-v3ikr.10).
    Held,
    /// Whether the formula is an array formula, which reads an array held in a cell whole.
    ReadsWhole,
}

/// What [`walk`] learnt of a formula.
#[derive(Clone, Debug, Default)]
pub struct Walked {
    /// The edits that turn the `=`-prefixed text into file text, as (start, end, replacement) in
    /// UTF-16 code units.
    pub edits: Vec<(usize, usize, String)>,
    /// Something inside the formula makes the answer to the question yes.
    pub inside: bool,
    /// The formula may show more than one value.
    pub several: bool,
    /// Each `@` Excel leaves out of the text of an ordinary formula, which intersects there by
    /// itself, as the `@` and the end of what it takes. `edits` holds nothing for them.
    pub implied: Vec<(TextSpan, usize)>,
}

/// Walks `expression`. `name_formula` gives the text of a defined name (by sheet qualifier and
/// spelling), and `links` the number and target file name, in upper case and after its folder where that is known, of each of the workbook's
/// links to other workbooks (dc-ylr).
pub fn walk<'d>(
    expression: &SyntaxNode,
    question: Question,
    name_formula: &dyn Fn(Option<&str>, &str) -> Option<&'d str>,
    links: &[(u32, String)],
) -> Result<Walked, FileFormError> {
    let mut walk = Walk {
        question,
        name_formula,
        links,
        edits: Vec::new(),
        dynamic: false,
        intersected: false,
        array_place: false,
        implied: Vec::new(),
        scopes: Vec::new(),
    };
    walk.intersected = expression.kind() == SyntaxKind::PrefixExpr
        && first_token(expression).is_some_and(|token| token.kind() == TokenKind::At);
    let shape = walk.operand(expression, 0)?;
    Ok(Walked {
        edits: walk.edits,
        inside: walk.dynamic,
        implied: walk.implied,
        several: shape.multi && !shape.one_element,
    })
}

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

/// Why a formula has no file form here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileFormError {
    /// The text is not valid UTF-16 or the parser reads it with a diagnostic.
    Unreadable,
    /// The formula exceeds the converter's syntax nesting limit.
    TooDeep,
}

/// The deepest nesting of the syntax tree the converter walks.
const MAX_DEPTH: usize = 512;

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
    /// It is a LET name, a LAMBDA parameter, or a call of LET or of a LAMBDA, which may give an array
    /// or a reference.
    named: bool,
    /// It is a LAMBDA parameter, whose `@` is always written.
    given: bool,
    /// It is a call of a function that may return a reference (INDEX, IF, TAKE, SWITCH).
    returned: bool,
    /// It is more than one value that a formula works out by itself below a place that takes an array
    /// ([`Walk::array_place`]), so that a parameter that takes one value runs over it there.
    worked_below: bool,
    /// It is a whole number of at least 1, written as such, in brackets or as the value of a LET
    /// name (`2`, `(2)`, `+2`, `LET(k,2,k)`), which selects one row or column in INDEX; a 1 is one
    /// row or column in OFFSET's size.
    position: Option<f64>,
    /// It is a call of MATCH that gives one position.
    matched: bool,
    /// It is a call of IF or CHOOSE.
    chosen: bool,
}

impl Shape {
    /// Whether the operand may be a reference, which a legacy formula intersects where it takes one
    /// value: a range, a name, or a call that may return a reference.
    fn may_be_reference(self) -> bool {
        self.named || !(self.constant_array || self.value)
    }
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

/// The shape of a cell, a range of cells or whole columns or rows (`S!$A:$B`), written as such.
fn vector_address(text: &str) -> VectorShape {
    address_axes(text).map_or_else(VectorShape::default, |(rows, columns)| VectorShape::from_axes(rows, columns))
}

/// Whether the reference written as `text` has more than one row, and more than one column.
pub(crate) fn address_axes(text: &str) -> Option<(bool, bool)> {
    let address = text.trim().trim_start_matches('=').replace('$', "");
    let (first, last) = address.split_once(':').unwrap_or((&address, &address));
    let alone = |side: &str| side.rsplit('!').next().unwrap_or(side).trim().to_ascii_uppercase();
    let (first, last) = (alone(first), alone(last));
    if let (Some(first), Some(last)) = (cell(&first), cell(&last)) {
        return Some((first.0 != last.0, first.1 != last.1));
    }
    let row = |side: &str| side.parse().is_ok_and(|row: u32| (1..=calc_func::value::MAX_ROWS).contains(&row));
    if !address.contains(':') {
        None
    } else if crate::reference::a1_column(&first) && crate::reference::a1_column(&last) {
        Some((true, first != last))
    } else if row(&first) && row(&last) {
        Some((first != last, true))
    } else {
        None
    }
}

/// The shape of what a defined name's formula names, where that is one reference written as such.
fn named_vector(formula: &str) -> VectorShape {
    let formula = formula.trim();
    let tree = crate::parse_formula(&format!("={}", formula.strip_prefix('=').unwrap_or(formula)));
    let written = tree.expression().is_some_and(|expression| {
        matches!(
            expression.kind(),
            SyntaxKind::IdentifierExpr | SyntaxKind::QualifiedReferenceExpr | SyntaxKind::RangeExpr
        )
    });
    if written { vector_address(formula) } else { VectorShape::default() }
}

/// The row and column of a cell's address without `$`; `None` for anything outside the grid.
fn cell(text: &str) -> Option<(u32, u32)> {
    if !is_cell(text) {
        return None;
    }
    let (letters, digits) = text.split_at(text.find(|c: char| c.is_ascii_digit())?);
    let column = letters.bytes().fold(0, |column, b| column * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1);
    Some((digits.parse().ok()?, column))
}

struct Walk<'n, 'd> {
    question: Question,
    name_formula: &'n dyn Fn(Option<&str>, &str) -> Option<&'d str>,
    /// The workbook's links to other workbooks: each link's number and its target's file name in
    /// upper case (dc-ylr).
    links: &'n [(u32, String)],
    /// Edits of the `=`-prefixed source, as (start, end, replacement) in UTF-16 code units.
    edits: Vec<(usize, usize, String)>,
    dynamic: bool,
    /// The whole formula stands under an `@`.
    intersected: bool,
    /// The expression walked is below a place that takes an array, through operators and parameters
    /// that take one value only: what is worked out there for each element needs no array formula.
    array_place: bool,
    /// See [`Walked::implied`].
    implied: Vec<(TextSpan, usize)>,
    /// The LET and LAMBDA parameters in scope, innermost last.
    scopes: Vec<BTreeMap<String, Parameter>>,
}

/// The folder, workbook and sheet that the qualifier `token` names (`'C:\Data\[Book2.xlsx]Sheet1'`), if it names those.
fn book_of(token: &Token) -> Option<(String, String, String)> {
    let text = match token.kind() {
        TokenKind::BracketedQualifier => token.text().to_owned(),
        TokenKind::QuotedIdentifier => token.text().strip_prefix('\'')?.strip_suffix('\'')?.replace("''", "'"),
        _ => return None,
    };
    let (folder, rest) = text.split_once('[')?;
    let (book, sheet) = rest.split_once(']')?;
    (!book.is_empty() && !sheet.is_empty()).then(|| (folder.to_owned(), book.to_owned(), sheet.to_owned()))
}

/// The folder, file and sheet of each workbook that a formula names by its file.
pub fn named_books(formula: &str) -> Vec<(String, String, String)> {
    if !formula.contains('[') {
        return Vec::new();
    }
    let tree = crate::parse_formula(formula);
    tree.tokens().iter().filter_map(|token| book_of(token)).filter(|(folder, book, _)| !folder.is_empty() || book.parse::<u32>().is_err()).collect()
}

/// The link and sheet of each workbook that a stored formula names by the number of a link.
pub fn numbered_books(formula: &str) -> Vec<(u32, String)> {
    if !formula.contains('[') {
        return Vec::new();
    }
    let tree = crate::parse_formula(formula);
    let numbered = |(folder, book, sheet): (String, String, String)| Some((folder.is_empty().then(|| book.parse().ok()).flatten()?, sheet));
    tree.tokens().iter().filter_map(|token| book_of(token)).filter_map(numbered).collect()
}

/// A stored formula with the workbooks that it names by the number of a link written as Excel shows them, `book` giving
/// the folder (none for an open workbook) and file of each. `None` when nothing changes.
pub fn with_book_names(formula: &str, book: &dyn Fn(u32) -> Option<(String, String)>) -> Option<String> {
    if !formula.contains('[') {
        return None;
    }
    let source = if formula.starts_with('=') { formula.to_owned() } else { format!("={formula}") };
    let tree = crate::parse_formula(&source);
    let mut units: Vec<u16> = source.encode_utf16().collect();
    let mut changed = false;
    for token in tree.tokens().iter().rev() {
        let Some((own, number, sheet)) = book_of(token) else { continue };
        let Some((folder, file)) = own.is_empty().then(|| number.parse().ok()).flatten().and_then(book) else { continue };
        let simple = |text: &str, more: &[char]| text.chars().all(|c| c.is_alphanumeric() || more.contains(&c));
        let plain = folder.is_empty()
            && simple(&file, &['_', '.'])
            && sheet.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
            && simple(&sheet, &['_', '.', ':']);
        let written = format!("{folder}[{file}]{sheet}");
        let written = if plain { written } else { format!("'{}'", written.replace('\'', "''")) };
        let span = token.span();
        units.splice(span.start..span.end(), written.encode_utf16());
        changed = true;
    }
    let shown = String::from_utf16(&units).ok()?;
    changed.then(|| if formula.starts_with('=') { shown } else { shown[1..].to_owned() })
}

/// A LET name or LAMBDA parameter in scope.
#[derive(Clone, Copy)]
struct Parameter {
    /// The shape of its value.
    shape: Shape,
    /// It is declared with its file prefix (`_xlpm.x`), so its uses carry one too, and a bare name
    /// spelt like a cell is the cell ([`crate::reference::read_entry_in_r1c1`]).
    prefixed: bool,
}

/// Whether a defined name's formula is one constant (a number, a text, a logical or an error). `Inf` is
/// a name, and `"q"&"r"` two texts joined (dc-otkr6).
fn is_constant(formula: &str) -> bool {
    let text = formula.trim();
    let text = text.strip_prefix('=').unwrap_or(text);
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let quoted = text.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
    digits.starts_with(|c: char| c == '.' || c.is_ascii_digit()) && text.parse::<f64>().is_ok()
        || quoted.is_some_and(|inside| !inside.replace("\"\"", "").contains('"'))
        || text.eq_ignore_ascii_case("TRUE")
        || text.eq_ignore_ascii_case("FALSE")
        || (text.starts_with('#') && !is_lost_area(text))
}

/// Whether a name's formula is a reference that has lost its sheet, `#REF!` or `#REF!$B$2:$C$3`. It makes a
/// dynamic array formula as the area did. One cell, `#REF!$B$2`, does not, nor does another error (Excel
/// 16.0.20625; dc-v3ikr.35).
fn is_lost_area(text: &str) -> bool {
    let head = text.get(..5).filter(|head| head.eq_ignore_ascii_case("#REF!"));
    head.is_some_and(|_| cell(&text[5..].replace('$', "")).is_none())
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

/// The edits that write an `@` and what it takes, up to `end`, as a file does: `_xlfn.SINGLE(x)`.
pub fn intersection_edits(at: TextSpan, end: usize) -> [(usize, usize, String); 2] {
    let name = calc_catalogue::unheld::operator_file_spelling(calc_catalogue::unheld::IMPLICIT_INTERSECTION_ID)
        .expect("the implicit-intersection file spelling");
    [(at.start, at.end(), format!("{name}(")), (end, end, ")".to_owned())]
}

/// The argument nodes of an argument list.
fn arguments(list: &SyntaxNode) -> Vec<&SyntaxNode> {
    list.child_nodes().collect()
}

impl Walk<'_, '_> {
    /// Whether the walk asks which formulas read an array held in a cell whole. Excel decides that as it
    /// decides what to store, but for INDEX and XLOOKUP over a value (see [`Walk::call`]), and there too
    /// under an `@` before the whole formula: `=@EDATE(INDEX(1,0,0),0)` is stored as an ordinary formula
    /// that keeps its `@` (Excel 16.0.20625).
    fn reads(&self) -> bool {
        self.question == Question::ReadsWhole || self.intersected
    }

    /// Whether the walk asks how Excel stores the formula, which is how it calculates it.
    fn stores(&self) -> bool {
        self.question != Question::ReadsWhole
    }

    /// Whether `shape` is an array given to a parameter that takes a reference, which makes a formula an array
    /// formula as Excel stores and calculates it: it answers for each element (`=DSUM(IF(TRUE,{1,2}),1,D1:D2)`
    /// and `=COUNTBLANK(IF(TRUE,{1,2}))` spill two errors).
    fn stands_for_a_reference(&self, d: calc_catalogue::DeclarationRef, position: usize, shape: Shape) -> bool {
        self.stores()
            && (shape.constant_array || shape.array_result)
            && d.parameter(position).is_some_and(|parameter| {
                parameter.class == calc_catalogue::ParameterClass::Reference
                    || parameter.entry == calc_catalogue::EntryClass::Reference
                    || d.traits().lift_computed_array && parameter.class != calc_catalogue::ParameterClass::Value
            })
    }

    /// The shape of a LAMBDA's parameter. It may be given an array, whatever the LAMBDA is called with
    /// and also where it is never called.
    fn lambda_parameter(&self) -> Shape {
        Shape { multi: true, named: true, array_result: true, given: true, ..Shape::default() }
    }

    /// The LET name or LAMBDA parameter in scope that `name` is, written with its file prefix or not.
    /// The scope comes before the grid: `=LET(tax2026,2,tax2026+1)` is 3 (Excel 16.0.20625), where
    /// TAX2026 is a cell.
    fn parameter(&self, name: &str) -> Option<Shape> {
        let plain = calc_catalogue::strip_ascii_prefix(name, calc_catalogue::PARAMETER_PREFIX);
        // As the compiler compares them: GRÖSSE is not the parameter Größe (Excel 16.0.20625).
        let key = crate::eval::parameter_key(name);
        let parameter = self.scopes.iter().rev().find_map(|scope| scope.get(&key))?;
        (plain.is_some() || !parameter.prefixed || !is_cell(name)).then_some(parameter.shape)
    }

    fn declare(&mut self, name: &str, shape: Shape, prefixed: bool) {
        let parameter = Parameter { shape, prefixed };
        self.scopes.last_mut().expect("a scope").insert(crate::eval::parameter_key(name), parameter);
    }

    /// Writes the file prefix before the use of a parameter, unless the text has it.
    fn prefix_parameter(&mut self, token: &Token) {
        if !has_prefix(token.text()) {
            self.insert(token.span().start, calc_catalogue::PARAMETER_PREFIX);
        }
    }

    /// Walks `node` at a place that takes an array, or not.
    fn walk_at(&mut self, node: &SyntaxNode, depth: usize, array_place: bool) -> Result<Shape, FileFormError> {
        let outer = std::mem::replace(&mut self.array_place, array_place);
        let shape = self.walk(node, depth);
        self.array_place = outer;
        shape
    }

    /// Walks a whole formula, an operand of an operator or an argument that takes one value. An ordinary
    /// formula intersects there by itself, so an `@` over what may be several values is implied, unless that is in brackets
    /// (Excel 16.0.20625: `=@Rng`, `=@SORT(A1:A3)`, `=@OFFSET(A1,0,0,3)` and `=1+@A1:A3` are stored
    /// without it, `=@(Rng)`, `=@A1`, `=@SUM(A1:A3)` and `=SUM(@A1:A3)` with it).
    fn operand(&mut self, node: &SyntaxNode, depth: usize) -> Result<Shape, FileFormError> {
        let at = first_token(node).filter(|token| node.kind() == SyntaxKind::PrefixExpr && token.kind() == TokenKind::At);
        let (Some(at), Some(taken)) = (at, node.child_nodes().next()) else {
            return self.walk(node, depth);
        };
        let shape = self.walk(taken, depth + 1)?;
        let (at, end) = (at.span(), taken.span().end());
        if shape.multi && !shape.given && taken.kind() != SyntaxKind::GroupingExpr {
            self.implied.push((at, end));
        } else {
            self.edits.extend(intersection_edits(at, end));
        }
        Ok(Shape::default())
    }

    /// Whether argument `position` of a call of `declaration` made here is at such a place.
    fn argument_place(&self, declaration: calc_catalogue::DeclarationRef, position: usize) -> bool {
        use calc_catalogue::LegacyPlace as P;
        if declaration.demand().is_lazy() {
            return false;
        }
        let place = P::for_grouped_position(declaration.parameters(), declaration.groups(), position);
        if place.takes_array() {
            return true;
        }
        let value = declaration.parameter(position).is_none_or(|p| p.class == calc_catalogue::ParameterClass::Value);
        self.array_place && (value && place != P::SingleValue || place.lifts_references())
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
        // Of several links to files with that name the one to the folder that the formula writes.
        let places = |text: &str| text.to_uppercase().replace('\\', "/");
        let folder = places(folder);
        let named = self.links.iter().filter_map(|(number, path)| {
            let (place, name) = path.split_at(path.rfind(['/', '\\']).map_or(0, |at| at + 1));
            (name == wanted).then(|| (*number, places(place)))
        });
        let named: Vec<(u32, String)> = named.collect();
        let there = named.iter().find(|(_, place)| !place.is_empty() && folder.ends_with(place.as_str()));
        let Some(&(number, _)) = there.or(named.first()) else {
            return;
        };
        // Number 0 is the workbook itself, whose name Excel leaves out.
        let book = if number == 0 { String::new() } else { format!("[{number}]") };
        let plain = sheet
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
            && sheet
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
        let written = if plain {
            // A quoted name doubles its quotes; a plain one holds none.
            format!("{book}{sheet}")
        } else if quoted {
            format!("'{book}{sheet}'")
        } else {
            format!("'{book}{}'", sheet.replace('\'', "''"))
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
        // `Sales[[#This Row],[Qty]]` and `Sales[[#Totals],[Qty]]` are one cell, `Sales[Qty]` a column.
        if let Some((more_rows, more_columns)) = crate::reference::structured_axes(text) {
            let vector = VectorShape::from_axes(more_rows, more_columns);
            return Shape { multi: vector != VectorShape::Single, vector, ..Shape::default() };
        }
        let formula = (self.name_formula)(sheet, text);
        let vector = formula.map(named_vector).unwrap_or_default();
        Shape {
            // One cell written as a range, `$B$12:$B$12`, is a range (Excel 16.0.20625, dc-v3ikr.50).
            multi: formula.is_none_or(|formula| {
                (vector != VectorShape::Single || formula.contains(':')) && !is_constant(formula)
            }),
            vector,
            ..Shape::default()
        }
    }

    /// Whether `node` is a function's name alone (`SUM` in `GROUPBY(A1:A3,B1:B3,SUM)`), and not a
    /// LET or LAMBDA name or a defined name.
    fn names_function(&self, node: &SyntaxNode) -> bool {
        let tokens = node.tokens();
        let [token] = tokens.as_slice() else {
            return false;
        };
        self.question != Question::Held
            && node.kind() == SyntaxKind::IdentifierExpr
            && token.kind() == TokenKind::Identifier
            && !is_cell(token.text())
            && !token.text().eq_ignore_ascii_case("TRUE")
            && !token.text().eq_ignore_ascii_case("FALSE")
            && function(token.text()).is_some()
            && !absent_on_windows(token.text())
            && self.parameter(token.text()).is_none()
            && (self.name_formula)(None, token.text()).is_none()
    }

    /// Walks the sides of a range. A side spelled as a function is the column of that name
    /// (`SUM(N:N)`, dc-rypkt), which has nothing to write.
    fn walk_sides(&mut self, node: &SyntaxNode, depth: usize) -> Result<(), FileFormError> {
        for side in node.child_nodes() {
            if !self.names_function(side) {
                self.walk(side, depth + 1)?;
            }
        }
        Ok(())
    }

    fn walk(&mut self, node: &SyntaxNode, depth: usize) -> Result<Shape, FileFormError> {
        if depth > MAX_DEPTH {
            return Err(FileFormError::TooDeep);
        }
        let multi = |multi| Ok(Shape { multi, ..Shape::default() });
        match node.kind() {
            SyntaxKind::NumberLiteralExpr | SyntaxKind::StringLiteralExpr | SyntaxKind::ErrorLiteralExpr => {
                let number = (node.kind() == SyntaxKind::NumberLiteralExpr)
                    .then(|| node.text().trim().parse::<f64>().ok())
                    .flatten();
                let position = number.filter(|n| *n >= 1.0 && n.fract() == 0.0);
                Ok(Shape { value: true, position, ..Shape::default() })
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
                if token.kind() == TokenKind::Identifier
                    && let Some(parameter) = self.parameter(token.text())
                {
                    self.prefix_parameter(token);
                    return Ok(Shape { named: true, ..parameter });
                }
                if self.names_function(node) {
                    self.insert(token.span().start, calc_catalogue::FUNCTION_VALUE_PREFIX);
                    return multi(false);
                }
                // A function's value in a compiled formula's text (`_xleta.SUM`).
                if token
                        .text()
                        .get(..calc_catalogue::FUNCTION_VALUE_PREFIX.len())
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(calc_catalogue::FUNCTION_VALUE_PREFIX))
                {
                    return multi(false);
                }
                Ok(self.name_shape(None, token.text()))
            }
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => {
                if node.kind() == SyntaxKind::QualifiedReferenceExpr {
                    self.number_external_book(node);
                    // So is one after the workbook itself.
                    if let Some(name) = crate::eval::own_workbook_name(node) {
                        return Ok(self.name_shape(Some("[0]"), name.text()));
                    }
                    if let Some((sheet, name)) = crate::reference::qualified_name(node)
                    {
                        // A sheet-qualified identifier is a cell or a defined name, never a bare
                        // function value or a parameter.
                        let sheet = (!is_cell(name.text())).then_some(sheet.as_str());
                        return Ok(self.name_shape(sheet, name.text()));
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
                if node.kind() == SyntaxKind::RangeExpr {
                    self.walk_sides(node, depth)?;
                } else {
                    for child in node.child_nodes() {
                        self.walk(child, depth + 1)?;
                    }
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
                let (mut any, mut worked_below) = (false, true);
                for operand in (current.kind() != SyntaxKind::BinaryExpr)
                    .then_some(&current)
                    .into_iter()
                    .chain(rights.iter().rev())
                {
                    let shape = self.operand(operand, depth + 1)?;
                    any |= shape.multi;
                    worked_below &= !shape.multi || shape.worked_below;
                }
                self.dynamic |= any && !worked_below;
                Ok(Shape { multi: any, value: true, worked_below: any && worked_below, ..Shape::default() })
            }
            SyntaxKind::PrefixExpr => {
                let operator = first_token(node).map(|token| (token.kind(), token.span()));
                let operand = node.child_nodes().next();
                match (operator, operand) {
                    (Some((TokenKind::At, span)), Some(operand)) => {
                        self.walk(operand, depth + 1)?;
                        self.edits.extend(intersection_edits(span, operand.span().end()));
                        multi(false)
                    }
                    (operator, Some(operand)) => {
                        let shape = self.operand(operand, depth + 1)?;
                        let position = shape.position.filter(|_| matches!(operator, Some((TokenKind::Plus, _))));
                        self.dynamic |= shape.multi && !shape.worked_below;
                        // A prefix operator's result is a value, a unary `+` too: it reads the
                        // cell it is given (cfr2 fx-fn-e5f-4: `=ISREF(+A1)` FALSE, and
                        // `=DELTA(INDEX(+A1,0,0),2)` #VALUE! as `=DELTA(INDEX(-A1,0,0),-2)` is).
                        Ok(Shape { multi: shape.multi, value: true, worked_below: shape.worked_below, position, ..Shape::default() })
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
                let shape = self.operand(operand, depth + 1)?;
                self.dynamic |= shape.multi && !shape.worked_below;
                Ok(Shape { multi: shape.multi, value: true, worked_below: shape.worked_below, ..Shape::default() })
            }
            SyntaxKind::InvokeExpr => {
                for child in node.child_nodes() {
                    match child.kind() {
                        SyntaxKind::ArgumentList => {
                            for argument in arguments(child) {
                                self.walk_at(argument, depth + 1, false)?;
                            }
                        }
                        _ => {
                            self.walk_at(child, depth + 1, false)?;
                        }
                    }
                }
                Ok(Shape { multi: true, named: true, array_result: true, ..Shape::default() })
            }
            SyntaxKind::CallExpr => self.call(node, depth),
            // A trim reference (dc-h9u) as Excel 16.0.20527 saves it: `C1:.C20` as
            // `_xlfn._TRO_TRAILING(C1:C20)`, `C1.:C20` as `_xlfn._TRO_LEADING(C1:C20)` and
            // `C1.:.C20` as `_xlfn._TRO_ALL(C1:C20)`.
            SyntaxKind::TrimRangeExpr => {
                let tokens: Vec<&Token> = node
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
                self.walk_sides(node, depth)?;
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
            self.prefix_parameter(name);
            for argument in &arguments {
                self.walk_at(argument, depth + 1, false)?;
            }
            return Ok(Shape { multi: true, named: true, array_result: true, ..Shape::default() });
        }
        let prefixed = has_prefix(text);
        let mut plain = text;
        while let Some(rest) = calc_catalogue::FILE_NAME_PREFIXES
            .iter()
            .find_map(|prefix| calc_catalogue::strip_ascii_prefix(plain, prefix))
        {
            plain = rest;
        }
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
        let own = calc_catalogue::named(&upper);
        for (position, argument) in arguments.iter().enumerate() {
            let array_place = own.is_some_and(|d| self.argument_place(d, position));
            // An ordinary formula intersects by itself at a parameter that takes one value and runs over a
            // range in an array formula, too: `=ABS(@A1:A3)` is stored as `ABS(A1:A3)` (Excel 16.0.20625).
            // Below a place that takes an array it may not, so there the `@` stays.
            let intersects = !self.array_place
                && !array_place
                && own.zip(entry).is_some_and(|(d, entry)| {
                    !entry.positions.is_empty()
                        && d.parameter(position).is_some_and(|p| p.class == calc_catalogue::ParameterClass::Value)
                        && calc_catalogue::file_form_lifts_range(d, entry, position)
                });
            let shape = if intersects {
                self.operand(argument, depth + 1)?
            } else {
                self.walk_at(argument, depth + 1, array_place)?
            };
            shapes.push(shape);
        }
        // `@x` in a compiled formula's text (`_xlfn.SINGLE(x)`).
        if calc_catalogue::unheld::operator_file_spelling(calc_catalogue::unheld::IMPLICIT_INTERSECTION_ID)
                .is_some_and(|spelling| spelling.eq_ignore_ascii_case(text))
        {
            return Ok(Shape::default());
        }
        let Some(entry) = entry else {
            // A function of the catalogue whose file form is not measured (PHONETIC, FORECAST.ETS):
            // it gives one value, or runs over an array at a parameter that takes one.
            if let Some(d) = own {
                let runs = shapes.iter().enumerate().any(|(position, shape)| {
                    self.stands_for_a_reference(d, position, *shape) || shape.multi
                        && !shape.worked_below
                        && d.parameter(position).is_some_and(|parameter| {
                            parameter.class == calc_catalogue::ParameterClass::Value
                                || parameter.kernel_lifts
                        })
                });
                self.dynamic |= runs;
                return Ok(Shape { multi: runs, value: true, ..Shape::default() });
            }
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
        let grouped_index = !self.reads()
            && rule == FileShapeRule::IndexNumbers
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
        // An array formula is one also with 2.9, and not with `(2)` or a LET name for 2 (Excel
        // 16.0.20625, eval1 q5, T the box {3;9;4} turned: `=INDEX(T,2.9,1)` 9, `=INDEX(T,(2),1)`
        // and `=LET(k,2,INDEX(T,k,1))` #REF!, T being one value there).
        let literal_index = rule == FileShapeRule::IndexNumbers
            && arguments.len() >= 2
            && shapes.iter().skip(1).take(2).all(|shape| shape.position.is_some() || !self.reads() && shape.matched);
        // Excel 20625 (dc-mlhgn): INDEX(matrix, 1) returns a whole row
        // from a value array, even under T. A range uses reference
        // selection instead. Keep two positive integer selectors scalar.
        if literal_index && count == 2
            && (shapes[0].array_result || (shapes[0].constant_array && shapes[0].vector == VectorShape::UnknownOrMatrix))
        {
            multi = true;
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
            && shapes.get(2).is_some_and(|shape| shape.vector != VectorShape::UnknownOrMatrix)
            // Whether the formula is an array formula, only references of known size are known to be so.
            && (!self.reads() || shapes[1..=2].iter().all(|shape| !shape.constant_array && !shape.named));
        let takes_ranges = rule == FileShapeRule::TakesRanges;
        let declaration = calc_catalogue::named(&upper);
        // The functions that choose one of their arguments, and which arguments those are.
        let paired = declaration.map_or(calc_catalogue::PairedResult::None, |d| d.traits().paired_result);
        let gives_value = declaration.is_some_and(|d| !d.result().may_be_reference_or_callable());
        let selects = paired != calc_catalogue::PairedResult::None
            || declaration.is_some_and(|d| d.demand() == calc_catalogue::ArgumentDemand::BranchOnCondition);
        let chosen = |position: usize| match paired {
            calc_catalogue::PairedResult::None => false,
            calc_catalogue::PairedResult::Odd => position % 2 == 1,
            calc_catalogue::PairedResult::EvenAfterSelector => position >= 2 && position % 2 == 0,
        };
        // What was worked out below, and what else makes the answer more than one value.
        let (mut worked_below, mut others) = (false, false);
        for (position, shape) in shapes.iter().enumerate() {
            // A value parameter of these functions (TRIMRANGE's trim_rows and trim_cols, GROUPBY's
            // and PIVOTBY's field_headers and depths) takes one value: an array there runs the call
            // once per element, though their ranges make no dynamic array (Excel 16.0.20625,
            // sweep280 money r9 TRIM1, r11 TR1, GBV: `=ROWS(INDEX(TRIMRANGE(B1:B10,{1,2}),2))` 5,
            // `=COLUMNS(TRIMRANGE(B1:B10,{1,2}))` 2, `=ROWS(GROUPBY({"a";"b";"c"},{1;2;3},SUM,{0;0}))` 2), and so does a range there:
            // `=SUM(TRIMRANGE(J1:J2,K1:K2))` is 0 over two rows of 0, not the 1 in J2 (16.0.20729, fuzz-20270101T1955).
            let lifts_value = takes_ranges
                && (shape.constant_array || shape.array_result || shape.multi)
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
            if declaration.is_some_and(|d| self.stands_for_a_reference(d, position, *shape)) {
                multi = true;
                self.dynamic = true;
                continue;
            }
            if !(shape.multi || shape.array_result)
                || takes_ranges
                || entry.positions.is_empty()
                || (literal_index && position == 0)
                || (lookup_vector && position == 2)
            {
                continue;
            }
            let lifts_range = shape.multi && declaration.map_or(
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
            // A computed array there is one too (`AGGREGATE(1,1,A1,TAKE(A1:A3,2))`, `TREND(y,x,n,SORT(A1:A2))`),
            // but TREND's const, which a reference reaches whole, takes TAKE's whole.
            let lifts_after_ref1 = declaration.is_some_and(|declaration| {
                let from = usize::from(declaration.traits().lift_references_from);
                from > 0
                    && position >= from
                    && (shape.constant_array
                        || shape.array_result
                            && declaration.parameter(position).is_some_and(|parameter| !parameter.lifts_arrays || !shape.returned))
            });
            // The CUBE functions run once per cell of a range or an array at these arguments and
            // spill the answers (Excel 16.0.20625, sweep280 cube1: `=CUBESETCOUNT(D2:D3)`), though
            // the table, measured without a cube, has no such position for them.
            let lifts_in_kernel = declaration
                .and_then(|declaration| declaration.parameter(position))
                .is_some_and(|parameter| parameter.kernel_lifts);
            // An array given to a parameter that takes only a reference (SUMIF's range) gives an error
            // for each element.
            let refused = (shape.constant_array || shape.array_result)
                && declaration
                    .and_then(|declaration| declaration.parameter(position))
                    .is_some_and(|parameter| parameter.class == calc_catalogue::ParameterClass::Reference);
            if !(lifts_range || lifts_constant || lifts_after_ref1 || lifts_in_kernel || refused) {
                continue;
            }
            // The formula is an array formula where a place that takes one value is given more: a
            // value parameter, or one a legacy formula intersects a reference at (TRANSPOSE's,
            // TYPE's), there only what may be a reference. A place that takes the array whole
            // (SORT's, VSTACK's, IF's branches) only makes the call's answer more than one value,
            // and so does an array constant that selects (IF's condition, CHOOSE's index, IFS'); one
            // that draws one value from it (TEXTBEFORE's delimiter, COVARIANCE.P's arrays) not even that.
            let Some(d) = declaration else {
                multi = true;
                self.dynamic = true;
                continue;
            };
            let place = calc_catalogue::LegacyPlace::for_grouped_position(d.parameters(), d.groups(), position);
            let crosses = place.intersects_reference(false);
            let class = d.parameter(position).map(|parameter| parameter.class);
            let runs = lifts_constant || lifts_after_ref1 || lifts_in_kernel;
            let reads_whole = class == Some(calc_catalogue::ParameterClass::ValueOrReference)
                && !crosses
                && !runs
                && !d.traits().intersect_legacy_result
                && gives_value;
            let draws_one = reads_whole && place != calc_catalogue::LegacyPlace::Default;
            // A range there is worked cell by cell all the same (TEXTAFTER's delimiter, CHOOSEROWS'
            // row numbers) unless the place takes an array or the function takes references itself (MAP).
            let cell_by_cell = draws_one
                && lifts_range
                && !place.takes_array()
                && !d.traits().take_reference_array
                && shape.may_be_reference();
            // VLOOKUP's column number is one value though a reference reaches it.
            let one_value = reads_whole && !draws_one && lifts_range && !base;
            let one_choice = shape.chosen && calc_catalogue::arguments::takes_one_choice(d.spelling(), position);
            if crosses && !runs && !shape.may_be_reference() && !one_choice || draws_one && !cell_by_cell {
                continue;
            }
            multi = true;
            if shape.worked_below {
                worked_below |= !place.takes_array();
                continue;
            }
            if chosen(position) {
                others |= !place.takes_array();
                continue;
            }
            // Below a place that takes an array these take one whole: IFERROR and IFNA unless
            // their first argument may be a reference, N, T and the parameters that take a range
            // whole too where the argument may be one, and a function that takes only a reference
            // (ISFORMULA) its cells. Only what N's kind makes is taken whole by the operators and
            // value parameters above it too.
            let falls_back = d.demand() == calc_catalogue::ArgumentDemand::FallbackOnError
                && (position > 0 || !shape.may_be_reference());
            let range_too = lifts_constant && (shape.returned || shape.may_be_reference());
            let cells = !d.result().may_be_reference_or_callable()
                && class == Some(calc_catalogue::ParameterClass::Reference);
            if range_too && self.array_place {
                worked_below = true;
                continue;
            }
            others |= !place.takes_array();
            if falls_back || range_too || cells {
                self.dynamic |= !self.array_place;
                continue;
            }
            self.dynamic |= runs
                || cell_by_cell
                || one_value
                || crosses
                || class == Some(calc_catalogue::ParameterClass::Value) && !(shape.constant_array && selects);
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
            index_array = !self.reads()
                && shapes.first().is_some_and(|shape| shape.constant_array || shape.array_result || shape.value);
            multi |= index_array || shapes.first().is_none_or(|shape| shape.multi);
        }
        let group_cells = matches!(upper.as_str(), "GROUPBY" | "PIVOTBY")
            || (grouped_index && !(literal_index && arguments.len() >= 3));
        // A legacy formula takes the first of ROW's and COLUMN's numbers except below a place that
        // takes an array.
        if multi && declaration.is_some_and(|d| d.traits().intersect_legacy_result) {
            self.dynamic |= !self.array_place;
        }
        // One cell where the height and width are written as 1, or not given over one cell (Excel
        // 16.0.20625, eval1 q17: `OFFSET(A1,1,0,1,1)+1`, `OFFSET(A1:A2,1,0,1,1)+1` and
        // `OFFSET(A1,1,0,(1),1)+1` make no array formula, `OFFSET(A1,1,0,,1)+1` and
        // `OFFSET(A1,1,0,0+1,1)+1` do).
        if rule == FileShapeRule::OffsetSize {
            let one = |size: usize| shapes.get(size).map_or(!shapes[0].multi, |shape| shape.position == Some(1.0));
            multi = shapes.iter().skip(1).any(|shape| shape.multi) || !(one(3) && one(4));
        }
        let one_element = one_row && !multi;
        // Whether Excel reads the call as a reference (IF, CHOOSE, INDEX, OFFSET, INDIRECT), not as a
        // value, as it reads one of TAKE, DROP, XLOOKUP, SWITCH or IFS, which may return one.
        let read_as_value = declaration.is_some_and(|d| !d.result().is_reference_operand());
        // IF, CHOOSE and INDEX give an array where they are handed one.
        let hands_on = shapes.iter().any(|shape| shape.constant_array || shape.array_result);
        let array_result = index_array
            || multi && (gives_value || read_as_value || hands_on);
        // IF and CHOOSE give one of their branches as the operand it is, so the call is a value
        // where a branch it may give is one (cfr2 fx-fn-e5f-4: `=DELTA(INDEX(IF(1,2),0,0),2)` and
        // `=DELTA(INDEX(CHOOSE(1,2),0,0),2)` #VALUE!, `=DELTA(INDEX(IF(1,A1),0,0),2)` 1).
        let chosen_value = !self.reads() && declaration.is_some_and(|d| d.result() == calc_catalogue::ResultForm::Chosen)
            && shapes.iter().skip(1).any(|shape| shape.value);
        let vector = if one_element { VectorShape::Single } else { VectorShape::default() };
        Ok(Shape {
            multi: multi || one_element,
            group_cells,
            constant_array: one_element,
            vector,
            array_result,
            one_element,
            value: gives_value || chosen_value || read_as_value,
            returned: !gives_value,
            matched: rule == FileShapeRule::GivesPosition && !multi,
            worked_below: worked_below && !others,
            chosen: declaration.is_some_and(|d| d.result() == calc_catalogue::ResultForm::Chosen),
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
                        let shape = self.lambda_parameter();
                        self.declare(inner, shape, false);
                    }
                    Some(token)
                        if token.kind() == TokenKind::Identifier && !has_prefix(token.text()) =>
                    {
                        self.insert(token.span().start, calc_catalogue::PARAMETER_PREFIX);
                        let value = if form == BindingForm::Let {
                            match arguments.get(index + 1) {
                                Some(value) => {
                                    let shape = self.walk_at(value, depth + 1, false)?;
                                    index += 1;
                                    shape
                                }
                                None => Shape::default(),
                            }
                        } else {
                            self.lambda_parameter()
                        };
                        self.declare(token.text(), value, false);
                    }
                    Some(token) if token.kind() == TokenKind::Identifier => {
                        let name = token
                            .text()
                            .split_once('.')
                            .map_or(token.text(), |(_, name)| name);
                        let value = if form == BindingForm::Let {
                            match arguments.get(index + 1) {
                                Some(value) => {
                                    let shape = self.walk_at(value, depth + 1, false)?;
                                    index += 1;
                                    shape
                                }
                                None => Shape::default(),
                            }
                        } else {
                            self.lambda_parameter()
                        };
                        self.declare(name, value, true);
                    }
                    _ => {
                        self.walk(argument, depth + 1)?;
                    }
                }
            } else {
                shape = self.walk_at(argument, depth + 1, false)?;
            }
            index += 1;
        }
        self.scopes.pop();
        if form == BindingForm::Lambda {
            // A LAMBDA's value is a function, which only a call (an InvokeExpr) applies.
            return Ok(Shape::default());
        }
        Ok(Shape { named: true, given: false, ..shape })
    }
}
