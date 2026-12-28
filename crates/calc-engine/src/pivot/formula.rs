//! Calculated pivot fields use CalcFml's evaluator, with source-field totals supplied as reads.
use super::*;
use calc_fml::reference::{
    CellRun, ExternalBookRef, FormulaAnchor, NameDefinition, NameScope, ReferenceCatalog,
    ReferenceNotation, ReferenceReader, SpillExtent, TableLookup,
};
use calc_fml::{
    EvalFrame, EvalScratch, FactRead, FormulaEvaluationContext, PlanCache, ReadDenial, ReadRequest,
};
use std::ops::ControlFlow;

struct FieldCatalog {
    names: BTreeMap<String, String>,
}
impl ReferenceCatalog for FieldCatalog {
    fn sheet_named(&self, _: &str) -> Option<calc_value::SheetId> {
        None
    }
    fn defined_name(&self, name: &str, _: NameScope) -> NameDefinition {
        self.names
            .get(&calc_value::fold_workbook_name(name))
            .cloned()
            .map_or(NameDefinition::NotModelled, NameDefinition::Formula)
    }
    fn table(&self, _: &str) -> TableLookup {
        TableLookup::NotModelled
    }
    fn table_containing(&self, _: CellKey) -> TableLookup {
        TableLookup::NotModelled
    }
    fn sheet_span(
        &self,
        _: calc_value::SheetId,
        _: calc_value::SheetId,
    ) -> Option<Vec<calc_value::SheetId>> {
        None
    }
    fn unknown_calls_are_names(&self) -> bool {
        false
    }
    fn workbook_name(&self) -> Option<&str> {
        None
    }
    fn external_sheet(&self, _: &ExternalBookRef, _: &str) -> Option<calc_value::SheetId> {
        None
    }
    fn external_function_target(&self, _: &ExternalBookRef) -> Option<String> {
        None
    }
}
struct TotalsReader<'a> {
    sheet: calc_value::SheetId,
    values: &'a [CalcValue],
}
impl ReferenceReader for TotalsReader<'_> {
    fn read_denial(&self) -> Option<ReadDenial> {
        None
    }
    fn read_fact(&mut self, _: FactRead) {}
    fn read_area(
        &mut self,
        _: ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        if area.cell_count() != 1 || area.first().sheet() != self.sheet || area.first().row() != 1 {
            let _ = sink(CellRun::Missing(area.cell_count()));
            return;
        }
        match area
            .first()
            .column()
            .checked_sub(1)
            .and_then(|i| self.values.get(i as usize))
        {
            Some(value) => {
                let _ = sink(CellRun::Values(std::slice::from_ref(value)));
            }
            None => {
                let _ = sink(CellRun::Missing(1));
            }
        }
    }
    fn spill_extent(&mut self, _: CellKey) -> SpillExtent {
        SpillExtent::NotModelled
    }
    fn subtotal_exclusions(&mut self, _: GridArea) -> Option<calc_fml::SubtotalExclusions> {
        None
    }
}

fn column_name(mut number: usize) -> String {
    let mut name = String::new();
    while number > 0 {
        number -= 1;
        name.push((b'A' + (number % 26) as u8) as char);
        number /= 26;
    }
    name.chars().rev().collect()
}

/// Whether the formula, with placeholders for its fields, is one that needs no cells.
fn check_syntax(tree: &calc_fml::syntax::SyntaxTree) -> Result<(), FormulaIssue> {
    use calc_fml::syntax::{SyntaxKind, TokenKind};
    let mut nodes = vec![tree.root()];
    while let Some(node) = nodes.pop() {
        match node.kind() {
            SyntaxKind::FormulaRoot
            | SyntaxKind::NumberLiteralExpr
            | SyntaxKind::StringLiteralExpr
            | SyntaxKind::ErrorLiteralExpr
            | SyntaxKind::IdentifierExpr
            | SyntaxKind::ArgumentList
            | SyntaxKind::OmittedArgExpr
            | SyntaxKind::BinaryExpr
            | SyntaxKind::PrefixExpr
            | SyntaxKind::PostfixExpr
            | SyntaxKind::GroupingExpr => {}
            SyntaxKind::CallExpr => {
                check_function(node.tokens().first().map_or("", |token| token.text()))?
            }
            SyntaxKind::ArrayLiteralExpr => {
                return Err(FormulaIssue::NotModelled(
                    "Arrays in the formula of a calculated field are not modelled",
                ));
            }
            _ => return Err(FormulaIssue::Wrong),
        }
        nodes.extend(node.child_nodes());
    }
    let stray = |token: &&calc_fml::syntax::Token| {
        matches!(
            token.kind(),
            TokenKind::At | TokenKind::Hash | TokenKind::Unknown
        )
    };
    if tree.root().tokens().iter().any(stray) {
        Err(FormulaIssue::Wrong)
    } else {
        Ok(())
    }
}

/// Excel takes the functions of a worksheet that need neither cells nor a new value at each calculation: `NOW()` and
/// `RAND()` are refused as `A1` is (dc-2y7n7.1).
fn check_function(spelling: &str) -> Result<(), FormulaIssue> {
    /// These look at the reference that stands in the formula, and not at its value.
    const OF_REFERENCES: [&str; 6] = ["CELL", "COLUMNS", "ISREF", "ROWS", "SHEET", "SHEETS"];
    let name = calc_fml::assist::unprefixed(spelling).to_ascii_uppercase();
    match calc_catalogue::named(&name) {
        Some(calc_catalogue::DeclarationRef::Worksheet(function)) => {
            let of_references = function.traits.shaped_by_reference
                || OF_REFERENCES.contains(&name.as_str())
                || function
                    .parameters
                    .iter()
                    .any(|parameter| parameter.class == calc_catalogue::ParameterClass::Reference);
            if function.traits.volatile || of_references {
                Err(FormulaIssue::Wrong)
            } else {
                Ok(())
            }
        }
        Some(_) => Err(FormulaIssue::NotModelled(
            "This function in the formula of a calculated field is not modelled",
        )),
        None => Err(FormulaIssue::Wrong),
    }
}

/// Why a formula can't be the one of a calculated field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormulaIssue {
    /// Excel refuses it: it names what is no field, needs cells, or can't be read at all.
    Wrong,
    /// Excel refuses the formula of a calculated item, and says why.
    Item(&'static str),
    NotModelled(&'static str),
}

/// Excel's words for the formulas of calculated items (16.0.20729, dc-2y7n7).
const UNKNOWN_ITEM: &str = "An item name cannot be found. Check that you've typed the name correctly and the item is present in the PivotTable report.";
const OTHER_FIELD: &str =
    "PivotTable formulas can only refer to items in the same field as the calculated item.";
const NEEDS_CELLS: &str = "References, names, and arrays are not supported in PivotTable formulas.";
const INCOMPLETE: &str = "This is an incomplete formula. It has an operator, like + or -, not followed by an operand. Try one of the following: \
    • Add the missing operand to the formula, or delete the extra operator. \
    • If this isn't a formula, don't use an equal sign (\"=\") or a minus sign (\"-\") at the start of the text, or precede it with a single quote (').";

impl FormulaIssue {
    /// What [`FormulaIssue::Item`] says.
    pub const ITEM_WORDS: [&str; 4] = [UNKNOWN_ITEM, OTHER_FIELD, NEEDS_CELLS, INCOMPLETE];

    pub const fn text(self) -> &'static str {
        match self {
            Self::Wrong => {
                "The formula of a calculated field can use the names of other fields, numbers, texts and functions that need no cells"
            }
            Self::Item(why) | Self::NotModelled(why) => why,
        }
    }
}

/// How many leading fields of the cache come from the source. Calculated and grouped fields follow them.
pub(super) fn source_count(cache: &PivotCache) -> usize {
    cache
        .fields
        .iter()
        .take_while(|field| {
            !matches!(
                field.attributes.get("databaseField").map(String::as_str),
                Some("0" | "false")
            )
        })
        .count()
}

/// The formula of a calculated field, ready for the totals of the source's fields.
pub(super) struct FieldFormula {
    /// The source fields that it reads, whose totals `value` takes in this order.
    pub(super) reads: Vec<usize>,
    ready: ReadyFormula,
}

impl FieldFormula {
    /// Reads the formula; unknown names and references refuse. Another calculated field takes part with its own formula.
    pub(super) fn of(
        cache: &PivotCache,
        field: usize,
        anchor: CellKey,
    ) -> Result<Self, PivotIssue> {
        Self::read(cache, field, anchor).map_err(|issue| refusal(&cache.part, issue.text()))
    }

    pub(super) fn read(
        cache: &PivotCache,
        field: usize,
        anchor: CellKey,
    ) -> Result<Self, FormulaIssue> {
        let mut reads = Vec::new();
        let mut text = String::new();
        expand(
            cache,
            &FieldNames::of(cache)?,
            field,
            &mut vec![field],
            &mut reads,
            &mut text,
        )?;
        let names = (0..reads.len())
            .map(|at| {
                (
                    calc_value::fold_workbook_name(&placeholder(at)),
                    format!("${}$1", column_name(at + 1)),
                )
            })
            .collect();
        Ok(Self {
            reads,
            ready: ReadyFormula::of(&text, FieldCatalog { names }, anchor)?,
        })
    }

    pub(super) fn value(
        &self,
        cache: &PivotCache,
        totals: &[CalcValue],
        numeric: &calc_value::NumericMode,
    ) -> Result<CalcValue, PivotIssue> {
        self.ready.value(cache, totals, numeric)
    }
}

/// The sums that a calculated field reads, for each place `K` that shows it.
pub(super) struct Sums<K> {
    formula: FieldFormula,
    totals: BTreeMap<K, Vec<Total>>,
}

impl<K: Ord> Sums<K> {
    /// `None` for a field that is not calculated.
    pub(super) fn of(
        table: &PivotTable,
        cache: &PivotCache,
        field: usize,
    ) -> Result<Option<Self>, PivotIssue> {
        if !cache
            .fields
            .get(field)
            .is_some_and(|field| field.attributes.contains_key("formula"))
        {
            return Ok(None);
        }
        Ok(Some(Self {
            formula: FieldFormula::of(cache, field, table.area.first())?,
            totals: BTreeMap::new(),
        }))
    }

    pub(super) fn add(
        &mut self,
        place: K,
        cache: &PivotCache,
        record: &[PivotItem],
    ) -> Result<(), PivotIssue> {
        let sums = self
            .totals
            .entry(place)
            .or_insert_with(|| vec![Total::default(); self.formula.reads.len()]);
        for (sum, &field) in sums.iter_mut().zip(&self.formula.reads) {
            sum.push(resolve(cache, record, field)?)?;
        }
        Ok(())
    }

    /// The sums at `place`, in the formula's order; `None` without records.
    pub(super) fn held(&self, place: &K) -> Option<&[Total]> {
        self.totals.get(place).map(Vec::as_slice)
    }

    /// What the field shows at `place`. Without records every sum is zero (Excel, m1-calculation calc-field-if).
    pub(super) fn total(
        &self,
        place: &K,
        cache: &PivotCache,
        numeric: &calc_value::NumericMode,
    ) -> Result<Total, PivotIssue> {
        self.of_sums(self.held(place).unwrap_or_default(), cache, numeric)
    }

    pub(super) fn of_sums(
        &self,
        sums: &[Total],
        cache: &PivotCache,
        numeric: &calc_value::NumericMode,
    ) -> Result<Total, PivotIssue> {
        let values: Vec<_> = (0..self.formula.reads.len())
            .map(|at| {
                sums.get(at)
                    .map(|sum| sum.result("sum"))
                    .filter(|sum| !matches!(sum.core_ref(), calc_value::CoreRef::Empty))
                    .unwrap_or_else(|| CalcValue::number(0.0))
            })
            .collect();
        self.formula
            .value(cache, &values, numeric)
            .map(Total::calculated)
    }
}

/// The name that stands for a field in the formula that is evaluated; the fields' own names can hold any character.
fn placeholder(at: usize) -> String {
    format!("PivotTotal_{at}")
}

/// What a formula can name. The number that a name stands for goes into [`Part::Named`].
trait Names {
    /// What `name` alone stands for.
    fn find(&self, name: &str) -> Option<usize>;
    /// What `name[inside]` stands for; the text inside can stand in quotes.
    fn within(&self, _name: &str, _inside: &str, _quoted: bool) -> Result<usize, FormulaIssue> {
        Err(FormulaIssue::Wrong)
    }
    /// Why `name` can't stand in the formula.
    fn unknown(&self, _name: &str) -> FormulaIssue {
        FormulaIssue::Wrong
    }
}

/// The fields by the names that a formula finds them by.
struct FieldNames(BTreeMap<String, usize>);

impl FieldNames {
    fn of(cache: &PivotCache) -> Result<Self, FormulaIssue> {
        let mut names = BTreeMap::new();
        for (at, field) in cache.fields.iter().enumerate() {
            if names
                .insert(calc_value::fold_workbook_name(&field.name), at)
                .is_some()
            {
                return Err(FormulaIssue::NotModelled(
                    "Ambiguous calculated-field names",
                ));
            }
        }
        Ok(Self(names))
    }
}

impl Names for FieldNames {
    fn find(&self, name: &str) -> Option<usize> {
        self.0.get(&calc_value::fold_workbook_name(name)).copied()
    }
}

/// A formula in parts: the number of what a name stands for, or the text that stands between names.
enum Part {
    Named(usize),
    Text(String),
}

fn in_name(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '_' | '.' | '?' | '\\')
}

/// Finds the names in a formula. One needs no quotes when it is made of words, and then the spaces after it go with it
/// (Excel keeps `=amount * 2` as `=Amount* 2`).
fn parts(formula: &str, names: &dyn Names) -> Result<Vec<Part>, FormulaIssue> {
    let letters: Vec<char> = formula.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    let mut text = String::new();
    let mut named = |named: usize, text: &mut String| {
        if !text.is_empty() {
            found.push(Part::Text(std::mem::take(text)));
        }
        found.push(Part::Named(named));
    };
    // The text in quotes from `at`, and where it ends.
    let quoted = |mut at: usize| {
        let mut name = String::new();
        loop {
            at += 1;
            match letters.get(at) {
                Some('\'') if letters.get(at + 1) == Some(&'\'') => at += 1,
                Some('\'') => return Ok((name, at + 1)),
                Some(_) => {}
                None => return Err(FormulaIssue::Wrong),
            }
            name.push(letters[at]);
        }
    };
    let spaces = |mut at: usize| {
        while letters.get(at).is_some_and(|letter| letter.is_whitespace()) {
            at += 1;
        }
        at
    };
    // What stands in square brackets from `at`, whether in quotes, and where it ends.
    let inside = |at: usize| {
        let start = spaces(at + 1);
        let (name, end, quotes) = if letters.get(start) == Some(&'\'') {
            let (name, end) = quoted(start)?;
            (name, spaces(end), true)
        } else {
            let end = letters[start..]
                .iter()
                .position(|&letter| letter == ']')
                .map_or(letters.len(), |length| start + length);
            (
                letters[start..end]
                    .iter()
                    .collect::<String>()
                    .trim_end()
                    .to_owned(),
                end,
                false,
            )
        };
        if letters.get(end) == Some(&']') {
            Ok((name, quotes, end + 1))
        } else {
            Err(FormulaIssue::Wrong)
        }
    };
    while let Some(&letter) = letters.get(at) {
        let start = at;
        match letter {
            '"' => {
                at += 1;
                while letters.get(at).is_some_and(|&letter| letter != '"') {
                    at += 1;
                }
                at += 1;
            }
            '\'' => {
                let (name, end) = quoted(at)?;
                at = end;
                let own = if letters.get(at) == Some(&'[') {
                    let (within, quotes, end) = inside(at)?;
                    at = end;
                    names.within(&name, &within, quotes)?
                } else {
                    names.find(&name).ok_or_else(|| names.unknown(&name))?
                };
                named(own, &mut text);
                continue;
            }
            '#' => {
                // An error, as `#NAME?` where a field was deleted.
                at += 1;
                while letters.get(at).is_some_and(|letter| {
                    letter.is_ascii_alphanumeric() || matches!(letter, '/' | '_')
                }) {
                    at += 1;
                }
                at += usize::from(matches!(letters.get(at), Some('!' | '?')));
            }
            '0'..='9' | '.' => {
                while letters
                    .get(at)
                    .is_some_and(|letter| letter.is_ascii_digit() || *letter == '.')
                {
                    at += 1;
                }
                if matches!(letters.get(at), Some('e' | 'E')) {
                    let signed =
                        at + 1 + usize::from(matches!(letters.get(at + 1), Some('+' | '-')));
                    if letters.get(signed).is_some_and(char::is_ascii_digit) {
                        at = signed;
                        while letters.get(at).is_some_and(char::is_ascii_digit) {
                            at += 1;
                        }
                    }
                }
            }
            _ if letter.is_alphabetic() || letter == '_' || letter == '\\' => {
                // The longest run of words that is a name.
                let mut words = Vec::new();
                let mut end = start;
                while letters.get(end).is_some_and(|&letter| in_name(letter)) {
                    while letters.get(end).is_some_and(|&letter| in_name(letter)) {
                        end += 1;
                    }
                    words.push(end);
                    while letters
                        .get(end)
                        .is_some_and(|letter| letter.is_whitespace())
                    {
                        end += 1;
                    }
                }
                at = words[0];
                let next = letters.get(spaces(at));
                let run = |end: usize| letters[start..end].iter().collect::<String>();
                let last = *words.last().unwrap_or(&at);
                if letters.get(spaces(last)) == Some(&'[') {
                    let (within, quotes, end) = inside(spaces(last))?;
                    at = end;
                    named(names.within(&run(last), &within, quotes)?, &mut text);
                    continue;
                }
                if next != Some(&'(') {
                    if let Some((end, own)) = words
                        .iter()
                        .rev()
                        .find_map(|&end| Some((end, names.find(&run(end))?)))
                    {
                        at = spaces(end);
                        named(own, &mut text);
                        continue;
                    }
                    let word = run(at);
                    if !word.eq_ignore_ascii_case("TRUE") && !word.eq_ignore_ascii_case("FALSE") {
                        return Err(names.unknown(&word));
                    }
                }
            }
            _ => at += 1,
        }
        text.extend(&letters[start..at.min(letters.len())]);
    }
    if !text.is_empty() {
        found.push(Part::Text(text));
    }
    Ok(found)
}

/// Writes the formula of `field` to `out` with a placeholder for each source field.
fn expand(
    cache: &PivotCache,
    names: &FieldNames,
    field: usize,
    open: &mut Vec<usize>,
    reads: &mut Vec<usize>,
    out: &mut String,
) -> Result<(), FormulaIssue> {
    let formula = cache
        .fields
        .get(field)
        .and_then(|field| field.attributes.get("formula"))
        .ok_or(FormulaIssue::NotModelled(
            "A calculated field has no formula",
        ))?;
    for part in parts(formula, names)? {
        match part {
            Part::Text(text) => out.push_str(&text),
            Part::Named(named) if named < source_count(cache) => {
                let place = reads
                    .iter()
                    .position(|&read| read == named)
                    .unwrap_or_else(|| {
                        reads.push(named);
                        reads.len() - 1
                    });
                out.push_str(&placeholder(place));
            }
            Part::Named(named) if open.contains(&named) => {
                return Err(FormulaIssue::NotModelled(
                    "A calculated field's formula goes round in a circle",
                ));
            }
            Part::Named(named) => {
                open.push(named);
                out.push('(');
                expand(cache, names, named, open, reads, out)?;
                out.push(')');
                open.pop();
            }
        }
        if out.len() > 32_768 {
            return Err(FormulaIssue::NotModelled(
                "A calculated field's formula is too long",
            ));
        }
    }
    Ok(())
}

/// The formula as Excel keeps it: the fields as their names are written, functions in capitals, numbers in full.
/// `typed` is without its equal sign. Fields for which `gone` holds become `#NAME?`, as when they are deleted.
pub fn kept_formula(
    cache: &PivotCache,
    typed: &str,
    gone: impl Fn(usize) -> bool,
) -> Result<String, FormulaIssue> {
    written(parts(typed.trim(), &FieldNames::of(cache)?)?, |field| {
        if gone(field) {
            "#NAME?".to_owned()
        } else {
            calc_fml::reference::format_sheet_qualifier(&cache.fields[field].name)
        }
    })
}

/// Writes a formula of `parts` in full, each name as `spelled` has it.
fn written(parts: Vec<Part>, spelled: impl Fn(usize) -> String) -> Result<String, FormulaIssue> {
    let mut named = Vec::new();
    let mut plain = String::from("=");
    for part in parts {
        match part {
            Part::Text(text) => plain.push_str(&text),
            Part::Named(name) => {
                plain.push_str(&placeholder(named.len()));
                named.push(name);
            }
        }
    }
    let tree = calc_fml::parse_formula(&plain);
    if !tree.diagnostics().is_empty() {
        return Err(FormulaIssue::Wrong);
    }
    check_syntax(&tree)?;
    let mut names = Vec::new();
    let mut nodes = vec![tree.root()];
    while let Some(node) = nodes.pop() {
        if matches!(node.kind(), calc_fml::syntax::SyntaxKind::CallExpr)
            && let Some(name) = node.tokens().first()
        {
            names.push((name.span().start, name.text().to_ascii_uppercase()));
        }
        nodes.extend(node.child_nodes());
    }
    let mut written = plain.clone();
    for (start, name) in names {
        written.replace_range(start..start + name.len(), &name);
    }
    let mut written =
        calc_fml::eval::canonicalize_entry_numbers(&calc_fml::parse_formula(&written))
            .unwrap_or(written)
            .split_off(1);
    // From the last to the first, so that `PivotTotal_1` is never found in `PivotTotal_12`, nor in a name put in before.
    for (at, &name) in named.iter().enumerate().rev() {
        written = written.replacen(&placeholder(at), &spelled(name), 1);
    }
    Ok(written.trim().to_owned())
}

/// A formula over totals, compiled once for all cells.
struct ReadyFormula {
    instance: calc_fml::FormulaInstance,
    catalog: FieldCatalog,
    sheet: calc_value::SheetId,
}

impl ReadyFormula {
    fn of(formula: &str, catalog: FieldCatalog, anchor: CellKey) -> Result<Self, FormulaIssue> {
        let origin = FormulaAnchor::new(anchor);
        let tree = calc_fml::parse_formula(&format!("={formula}"));
        if !tree.diagnostics().is_empty() {
            return Err(FormulaIssue::Wrong);
        }
        check_syntax(&tree)?;
        if !calc_fml::bind_references(&tree, ReferenceNotation::A1, origin, &catalog).is_empty() {
            return Err(FormulaIssue::Wrong);
        }
        let plan = calc_fml::compile_loaded(
            &tree,
            ReferenceNotation::A1,
            origin,
            &catalog,
            &mut PlanCache::new(),
        )
        .map_err(|_| FormulaIssue::NotModelled("This calculated-field formula is not modelled"))?;
        Ok(Self {
            instance: calc_fml::instantiate(&plan, origin),
            catalog,
            sheet: anchor.sheet(),
        })
    }

    fn value(
        &self,
        cache: &PivotCache,
        values: &[CalcValue],
        numeric: &calc_value::NumericMode,
    ) -> Result<CalcValue, PivotIssue> {
        let bad = |why: &str| refusal(&cache.part, why);
        let mut reader = TotalsReader {
            sheet: self.sheet,
            values,
        };
        let mut scratch = EvalScratch::new();
        let mut services = FormulaEvaluationContext::new(
            numeric,
            &mut reader,
            None,
            None,
            ReadRequest::DEPENDENCY,
        )
        .with_catalog(&self.catalog);
        let value = calc_fml::evaluate(EvalFrame::new(&self.instance, &mut scratch), &mut services)
            .map_err(|_| bad("This calculated-field evaluation is not modelled"))?;
        match value.core_ref() {
            calc_value::CoreRef::Number(_) | calc_value::CoreRef::Error(_) => Ok(value),
            // Excel shows `=Amount>40` as 1 or 0, and a text as #VALUE! (dc-2y7n7.1).
            calc_value::CoreRef::Logical(yes) => Ok(CalcValue::number(f64::from(u8::from(yes)))),
            calc_value::CoreRef::Text(_) => Ok(CalcValue::error(WorksheetErrorCode::Value)),
            _ => Err(bad("This calculated-field result is not modelled")),
        }
    }
}

/// What the formula of a calculated item reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ItemRead {
    /// An item of its own field.
    Item(u32),
    /// The item at a place of the list that is shown, `Region[1]`.
    Place(i64),
    /// The item so many places before or after the calculated one, `Region[-1]`.
    Beside(i64),
}

/// The items of one field by the names that a formula finds them by.
struct ItemNames<'a> {
    cache: &'a PivotCache,
    field: usize,
    items: BTreeMap<String, usize>,
    /// What the formula names, by the numbers of its parts.
    reads: std::cell::RefCell<Vec<ItemRead>>,
}

/// The name of an item in a formula. Dates and unread items have none.
fn item_name(item: &PivotItem) -> Option<String> {
    match item {
        PivotItem::Text(name) | PivotItem::Number(name) | PivotItem::Error(name) => {
            Some(name.clone())
        }
        PivotItem::Boolean(yes) => Some(if *yes { "TRUE" } else { "FALSE" }.into()),
        PivotItem::Missing => Some("(blank)".into()),
        _ => None,
    }
}

/// The name as a formula of an item has it: `Quarter[Q1]` needs no quotes, as no cell can stand there.
fn plain_name(name: &str) -> String {
    let plain = name
        .starts_with(|first: char| first.is_alphabetic() || matches!(first, '_' | '\\'))
        && name.chars().all(in_name);
    if plain {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// Whether the name reads as a cell, `A1`.
fn names_a_cell(name: &str) -> bool {
    let (column, row) = name.split_at(
        name.find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(name.len()),
    );
    let column = column.bytes().take(4).fold(0, |number, letter| {
        number * 26 + u32::from(letter.to_ascii_uppercase() - b'A') + 1
    });
    (1..=calc_value::MAX_COLUMNS).contains(&column)
        && row.bytes().all(|digit| digit.is_ascii_digit())
        && row
            .parse()
            .is_ok_and(|row: u32| (1..=calc_value::MAX_ROWS).contains(&row))
}

impl<'a> ItemNames<'a> {
    /// `captions` are the items' own names in the table, which come first.
    fn of(
        cache: &'a PivotCache,
        field: usize,
        captions: &BTreeMap<u32, String>,
    ) -> Result<Self, FormulaIssue> {
        let source = cache
            .fields
            .get(field)
            .ok_or(FormulaIssue::NotModelled("Invalid calculated-item field"))?;
        let mut items = BTreeMap::new();
        for (item, caption) in captions {
            items
                .entry(calc_value::fold_workbook_name(caption))
                .or_insert(*item as usize);
        }
        for (item, name) in source
            .items
            .iter()
            .enumerate()
            .filter_map(|(item, own)| Some((item, item_name(own)?)))
        {
            items
                .entry(calc_value::fold_workbook_name(&name))
                .or_insert(item);
        }
        Ok(Self {
            cache,
            field,
            items,
            reads: Default::default(),
        })
    }

    fn number(&self, read: ItemRead) -> usize {
        let mut reads = self.reads.borrow_mut();
        reads.push(read);
        reads.len() - 1
    }

    fn read(&self, number: usize) -> ItemRead {
        self.reads.borrow()[number]
    }

    /// `Region[East]` as the file has it, or `East` as it is shown.
    fn spelled(&self, read: ItemRead, stored: bool, gone: Option<u32>) -> String {
        let source = &self.cache.fields[self.field];
        let field = plain_name(&source.name);
        match read {
            ItemRead::Item(item) if gone == Some(item) => "#NAME?".into(),
            ItemRead::Item(item) => {
                let name = source
                    .items
                    .get(item as usize)
                    .and_then(item_name)
                    .unwrap_or_default();
                let name = plain_name(&name);
                // Excel shows a name with an apostrophe as the file has it (16.0.20729, dc-2y7n7).
                if stored || name.contains("''") {
                    format!("{field}[{name}]")
                } else {
                    name
                }
            }
            ItemRead::Place(place) => format!("{field}[{place}]"),
            ItemRead::Beside(distance) => format!("{field}[{distance:+}]"),
        }
    }
}

impl Names for ItemNames<'_> {
    fn find(&self, name: &str) -> Option<usize> {
        let item = *self.items.get(&calc_value::fold_workbook_name(name))?;
        Some(self.number(ItemRead::Item(item as u32)))
    }

    fn within(&self, name: &str, inside: &str, quoted: bool) -> Result<usize, FormulaIssue> {
        let own = self
            .cache
            .fields
            .iter()
            .position(|field| calc_value::workbook_names_equal(&field.name, name));
        if own.ok_or(FormulaIssue::Item(NEEDS_CELLS))? != self.field {
            return Err(FormulaIssue::Item(OTHER_FIELD));
        }
        if !quoted && let Ok(place) = inside.parse::<i64>() {
            return Ok(self.number(if inside.starts_with(['+', '-']) {
                ItemRead::Beside(place)
            } else {
                ItemRead::Place(place)
            }));
        }
        self.find(inside).ok_or(FormulaIssue::Item(UNKNOWN_ITEM))
    }

    fn unknown(&self, name: &str) -> FormulaIssue {
        let elsewhere = |field: &PivotCacheField| {
            field
                .items
                .iter()
                .filter_map(item_name)
                .any(|item| calc_value::workbook_names_equal(&item, name))
        };
        // `Q1` is the item of another field before it is a cell.
        if self.cache.fields.iter().any(elsewhere) {
            return FormulaIssue::Item(OTHER_FIELD);
        }
        FormulaIssue::Item(if names_a_cell(name) {
            NEEDS_CELLS
        } else {
            UNKNOWN_ITEM
        })
    }
}

/// The formula of an item of `field` as the file keeps it, `Region[East]+Region[West]` for `East+West`, with `captions`
/// for the items that have a name of their own in the table. The item `gone` becomes `#NAME?`.
pub fn kept_item_formula(
    cache: &PivotCache,
    field: usize,
    typed: &str,
    captions: &BTreeMap<u32, String>,
    gone: Option<u32>,
) -> Result<String, FormulaIssue> {
    let names = ItemNames::of(cache, field, captions)?;
    item_text_of(typed, &names, |read| names.spelled(read, true, gone))
}

/// The formula of a calculated item as Excel shows it, `East+West`.
pub fn shown_item_formula(
    cache: &PivotCache,
    item: &PivotCalculatedItem,
) -> Result<String, FormulaIssue> {
    if item.formula.is_empty() {
        return Ok(String::new());
    }
    let names = ItemNames::of(cache, item.field as usize, &BTreeMap::new())?;
    item_text_of(&item.formula, &names, |read| {
        names.spelled(read, false, None)
    })
}

fn item_text_of(
    formula: &str,
    names: &ItemNames<'_>,
    spelled: impl Fn(ItemRead) -> String,
) -> Result<String, FormulaIssue> {
    let formula = formula.trim();
    let found = parts(formula, names)?;
    written(found, |name| spelled(names.read(name))).map_err(|issue| match issue {
        FormulaIssue::Wrong if formula.ends_with(['+', '-', '*', '/', '^', '&', '=', '<', '>']) => {
            FormulaIssue::Item(INCOMPLETE)
        }
        FormulaIssue::Wrong => FormulaIssue::Item(NEEDS_CELLS),
        other => other,
    })
}

/// The formula of a calculated item, ready for the values of the items it reads.
pub(super) struct ItemFormula {
    pub(super) reads: Vec<ItemRead>,
    ready: ReadyFormula,
}

impl ItemFormula {
    /// `None` for an item without a formula, as Excel's `Formula1` from inserting cells inside a PivotTable
    /// (m5 out-ins-cells-partial-down).
    pub(super) fn of(
        cache: &PivotCache,
        item: &PivotCalculatedItem,
        anchor: CellKey,
    ) -> Result<Option<Self>, PivotIssue> {
        if item.formula.is_empty() {
            return Ok(None);
        }
        let read = || {
            let names = ItemNames::of(cache, item.field as usize, &BTreeMap::new())?;
            let mut text = String::new();
            let mut used = Vec::new();
            for part in parts(&item.formula, &names)? {
                match part {
                    Part::Text(part) => text.push_str(&part),
                    Part::Named(name) => {
                        text.push_str(&placeholder(used.len()));
                        used.push(names.read(name));
                    }
                }
            }
            let catalog = FieldCatalog {
                names: (0..used.len())
                    .map(|at| {
                        (
                            calc_value::fold_workbook_name(&placeholder(at)),
                            format!("${}$1", column_name(at + 1)),
                        )
                    })
                    .collect(),
            };
            Ok(Self {
                reads: used,
                ready: ReadyFormula::of(&text, catalog, anchor)?,
            })
        };
        read()
            .map(Some)
            .map_err(|issue: FormulaIssue| refusal(&cache.part, issue.text()))
    }

    pub(super) fn value(
        &self,
        cache: &PivotCache,
        values: &[CalcValue],
        numeric: &calc_value::NumericMode,
    ) -> Result<CalcValue, PivotIssue> {
        self.ready.value(cache, values, numeric)
    }
}
