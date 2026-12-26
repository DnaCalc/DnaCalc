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
            SyntaxKind::CallExpr => check_function(node.tokens().first().map_or("", |token| token.text()))?,
            SyntaxKind::ArrayLiteralExpr => {
                return Err(FormulaIssue::NotModelled("Arrays in the formula of a calculated field are not modelled"));
            }
            _ => return Err(FormulaIssue::Wrong),
        }
        nodes.extend(node.child_nodes());
    }
    let stray = |token: &&calc_fml::syntax::Token| matches!(token.kind(), TokenKind::At | TokenKind::Hash | TokenKind::Unknown);
    if tree.root().tokens().iter().any(stray) { Err(FormulaIssue::Wrong) } else { Ok(()) }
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
                || function.parameters.iter().any(|parameter| parameter.class == calc_catalogue::ParameterClass::Reference);
            if function.traits.volatile || of_references { Err(FormulaIssue::Wrong) } else { Ok(()) }
        }
        Some(_) => Err(FormulaIssue::NotModelled("This function in the formula of a calculated field is not modelled")),
        None => Err(FormulaIssue::Wrong),
    }
}

/// Why a formula can't be the one of a calculated field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormulaIssue {
    /// Excel refuses it: it names what is no field, needs cells, or can't be read at all.
    Wrong,
    NotModelled(&'static str),
}

impl FormulaIssue {
    pub const fn text(self) -> &'static str {
        match self {
            Self::Wrong => "The formula of a calculated field can use the names of other fields, numbers, texts and functions that need no cells",
            Self::NotModelled(why) => why,
        }
    }
}

/// How many leading fields of the cache come from the source. Calculated and grouped fields follow them.
pub(super) fn source_count(cache: &PivotCache) -> usize {
    cache.fields.iter().take_while(|field| !matches!(field.attributes.get("databaseField").map(String::as_str), Some("0" | "false"))).count()
}

/// The formula of a calculated field, ready for the totals of the source's fields.
pub(super) struct FieldFormula {
    /// The source fields that it reads, whose totals `value` takes in this order.
    pub(super) reads: Vec<usize>,
    ready: ReadyFormula,
}

impl FieldFormula {
    /// Reads the formula; unknown names and references refuse. Another calculated field takes part with its own formula.
    pub(super) fn of(cache: &PivotCache, field: usize, anchor: CellKey) -> Result<Self, PivotIssue> {
        Self::read(cache, field, anchor).map_err(|issue| refusal(&cache.part, issue.text()))
    }

    pub(super) fn read(cache: &PivotCache, field: usize, anchor: CellKey) -> Result<Self, FormulaIssue> {
        let mut reads = Vec::new();
        let mut text = String::new();
        expand(cache, &FieldNames::of(cache)?, field, &mut vec![field], &mut reads, &mut text)?;
        let names = (0..reads.len()).map(|at| (calc_value::fold_workbook_name(&placeholder(at)), format!("${}$1", column_name(at + 1)))).collect();
        Ok(Self { reads, ready: ReadyFormula::of(&text, FieldCatalog { names }, anchor)? })
    }

    pub(super) fn value(&self, cache: &PivotCache, totals: &[CalcValue], numeric: &calc_value::NumericMode) -> Result<CalcValue, PivotIssue> {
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
    pub(super) fn of(table: &PivotTable, cache: &PivotCache, field: usize) -> Result<Option<Self>, PivotIssue> {
        if !cache.fields.get(field).is_some_and(|field| field.attributes.contains_key("formula")) {
            return Ok(None);
        }
        Ok(Some(Self { formula: FieldFormula::of(cache, field, table.area.first())?, totals: BTreeMap::new() }))
    }

    pub(super) fn add(&mut self, place: K, cache: &PivotCache, record: &[PivotItem]) -> Result<(), PivotIssue> {
        let sums = self.totals.entry(place).or_insert_with(|| vec![Total::default(); self.formula.reads.len()]);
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
    pub(super) fn total(&self, place: &K, cache: &PivotCache, numeric: &calc_value::NumericMode) -> Result<Total, PivotIssue> {
        self.of_sums(self.held(place).unwrap_or_default(), cache, numeric)
    }

    pub(super) fn of_sums(&self, sums: &[Total], cache: &PivotCache, numeric: &calc_value::NumericMode) -> Result<Total, PivotIssue> {
        let values: Vec<_> = (0..self.formula.reads.len()).map(|at| {
            sums.get(at).map(|sum| sum.result("sum")).filter(|sum| !matches!(sum.core_ref(), calc_value::CoreRef::Empty))
                .unwrap_or_else(|| CalcValue::number(0.0))
        }).collect();
        self.formula.value(cache, &values, numeric).map(Total::calculated)
    }
}

/// The name that stands for a field in the formula that is evaluated; the fields' own names can hold any character.
fn placeholder(at: usize) -> String {
    format!("PivotTotal_{at}")
}

/// The fields by the names that a formula finds them by.
struct FieldNames(BTreeMap<String, usize>);

impl FieldNames {
    fn of(cache: &PivotCache) -> Result<Self, FormulaIssue> {
        let mut names = BTreeMap::new();
        for (at, field) in cache.fields.iter().enumerate() {
            if names.insert(calc_value::fold_workbook_name(&field.name), at).is_some() {
                return Err(FormulaIssue::NotModelled("Ambiguous calculated-field names"));
            }
        }
        Ok(Self(names))
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.0.get(&calc_value::fold_workbook_name(name)).copied()
    }
}

/// A formula in parts: a field's number, or the text that stands between fields.
enum Part {
    Field(usize),
    Text(String),
}

fn in_name(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '_' | '.' | '?' | '\\')
}

/// Finds the fields in a formula. A name needs no quotes when it is made of words, and then the spaces after it go with it
/// (Excel keeps `=amount * 2` as `=Amount* 2`).
fn parts(formula: &str, names: &FieldNames) -> Result<Vec<Part>, FormulaIssue> {
    let letters: Vec<char> = formula.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    let mut text = String::new();
    let mut field = |field: usize, text: &mut String| {
        if !text.is_empty() {
            found.push(Part::Text(std::mem::take(text)));
        }
        found.push(Part::Field(field));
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
                let mut name = String::new();
                loop {
                    at += 1;
                    match letters.get(at) {
                        Some('\'') if letters.get(at + 1) == Some(&'\'') => at += 1,
                        Some('\'') => break,
                        Some(_) => {}
                        None => return Err(FormulaIssue::Wrong),
                    }
                    name.push(letters[at]);
                }
                at += 1;
                field(names.find(&name).ok_or(FormulaIssue::Wrong)?, &mut text);
                continue;
            }
            '#' => {
                // An error, as `#NAME?` where a field was deleted.
                at += 1;
                while letters.get(at).is_some_and(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '/' | '_')) {
                    at += 1;
                }
                at += usize::from(matches!(letters.get(at), Some('!' | '?')));
            }
            '0'..='9' | '.' => {
                while letters.get(at).is_some_and(|letter| letter.is_ascii_digit() || *letter == '.') {
                    at += 1;
                }
                if matches!(letters.get(at), Some('e' | 'E')) {
                    let signed = at + 1 + usize::from(matches!(letters.get(at + 1), Some('+' | '-')));
                    if letters.get(signed).is_some_and(char::is_ascii_digit) {
                        at = signed;
                        while letters.get(at).is_some_and(char::is_ascii_digit) {
                            at += 1;
                        }
                    }
                }
            }
            _ if letter.is_alphabetic() || letter == '_' || letter == '\\' => {
                // The longest run of words that is a field's name.
                let mut words = Vec::new();
                let mut end = start;
                while letters.get(end).is_some_and(|&letter| in_name(letter)) {
                    while letters.get(end).is_some_and(|&letter| in_name(letter)) {
                        end += 1;
                    }
                    words.push(end);
                    while letters.get(end).is_some_and(|letter| letter.is_whitespace()) {
                        end += 1;
                    }
                }
                at = words[0];
                let next = letters[at..].iter().find(|letter| !letter.is_whitespace());
                let named = |end: usize| names.find(&letters[start..end].iter().collect::<String>());
                if next != Some(&'(') {
                    if let Some((end, named)) = words.iter().rev().find_map(|&end| Some((end, named(end)?))) {
                        at = end;
                        while letters.get(at).is_some_and(|letter| letter.is_whitespace()) {
                            at += 1;
                        }
                        field(named, &mut text);
                        continue;
                    }
                    let word: String = letters[start..at].iter().collect();
                    if !word.eq_ignore_ascii_case("TRUE") && !word.eq_ignore_ascii_case("FALSE") {
                        return Err(FormulaIssue::Wrong);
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
    let formula = cache.fields.get(field).and_then(|field| field.attributes.get("formula"))
        .ok_or(FormulaIssue::NotModelled("A calculated field has no formula"))?;
    for part in parts(formula, names)? {
        match part {
            Part::Text(text) => out.push_str(&text),
            Part::Field(named) if named < source_count(cache) => {
                let place = reads.iter().position(|&read| read == named).unwrap_or_else(|| {
                    reads.push(named);
                    reads.len() - 1
                });
                out.push_str(&placeholder(place));
            }
            Part::Field(named) if open.contains(&named) => {
                return Err(FormulaIssue::NotModelled("A calculated field's formula goes round in a circle"));
            }
            Part::Field(named) => {
                open.push(named);
                out.push('(');
                expand(cache, names, named, open, reads, out)?;
                out.push(')');
                open.pop();
            }
        }
        if out.len() > 32_768 {
            return Err(FormulaIssue::NotModelled("A calculated field's formula is too long"));
        }
    }
    Ok(())
}

/// The formula as Excel keeps it: the fields as their names are written, functions in capitals, numbers in full.
/// `typed` is without its equal sign. Fields for which `gone` holds become `#NAME?`, as when they are deleted.
pub fn kept_formula(cache: &PivotCache, typed: &str, gone: impl Fn(usize) -> bool) -> Result<String, FormulaIssue> {
    let mut fields = Vec::new();
    let mut plain = String::from("=");
    for part in parts(typed.trim(), &FieldNames::of(cache)?)? {
        match part {
            Part::Text(text) => plain.push_str(&text),
            Part::Field(field) => {
                plain.push_str(&placeholder(fields.len()));
                fields.push(field);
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
            && let Some(name) = node.tokens().first() {
            names.push((name.span().start, name.text().to_ascii_uppercase()));
        }
        nodes.extend(node.child_nodes());
    }
    let mut written = plain.clone();
    for (start, name) in names {
        written.replace_range(start..start + name.len(), &name);
    }
    let mut written = calc_fml::eval::canonicalize_entry_numbers(&calc_fml::parse_formula(&written)).unwrap_or(written).split_off(1);
    // From the last to the first, so that `PivotTotal_1` is never found in `PivotTotal_12`, nor in a name put in before.
    for (at, &field) in fields.iter().enumerate().rev() {
        let name = if gone(field) { "#NAME?".to_owned() } else { calc_fml::reference::format_sheet_qualifier(&cache.fields[field].name) };
        written = written.replacen(&placeholder(at), &name, 1);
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
        let plan = calc_fml::compile_loaded(&tree, ReferenceNotation::A1, origin, &catalog, &mut PlanCache::new())
            .map_err(|_| FormulaIssue::NotModelled("This calculated-field formula is not modelled"))?;
        Ok(Self { instance: calc_fml::instantiate(&plan, origin), catalog, sheet: anchor.sheet() })
    }

    fn value(&self, cache: &PivotCache, values: &[CalcValue], numeric: &calc_value::NumericMode) -> Result<CalcValue, PivotIssue> {
        let bad = |why: &str| refusal(&cache.part, why);
        let mut reader = TotalsReader { sheet: self.sheet, values };
        let mut scratch = EvalScratch::new();
        let mut services = FormulaEvaluationContext::new(numeric, &mut reader, None, None, ReadRequest::DEPENDENCY)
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

/// Bind saved item references to actual per-item totals, then use the same formula evaluator.
pub(super) fn evaluate_item(
    cache: &PivotCache,
    item: &PivotCalculatedItem,
    values: &[CalcValue],
    anchor: CellKey,
    numeric: &calc_value::NumericMode,
) -> Result<CalcValue, PivotIssue> {
    let bad = |why: &str| refusal(&cache.part, why);
    let field = cache
        .fields
        .get(item.field as usize)
        .ok_or_else(|| bad("Invalid calculated-item field"))?;
    // An item with no formula (Excel's `Formula1` from inserting cells inside a pivot, m5
    // out-ins-cells-partial-down) shows blank cells and adds nothing to the totals.
    if item.formula.is_empty() {
        return Ok(CalcValue::empty());
    }
    if !item.formula.is_ascii() || values.len() != field.items.len() || values.len() > 256 {
        return Err(bad("This calculated-item formula is not modelled"));
    }
    let mut labels = BTreeMap::new();
    let mut names = BTreeMap::new();
    for (index, label) in field.items.iter().enumerate() {
        if let PivotItem::Text(label) = label {
            if labels
                .insert(calc_value::fold_workbook_name(label), index)
                .is_some()
            {
                return Err(bad("Ambiguous calculated-item labels"));
            }
            names.insert(
                calc_value::fold_workbook_name(&format!("PivotValue{index}")),
                format!("${}$1", column_name(index + 1)),
            );
        }
    }
    let bytes = item.formula.as_bytes();
    let mut at = 0;
    let mut transformed = String::new();
    while at < bytes.len() {
        if bytes[at].is_ascii_alphabetic() || bytes[at] == b'_' {
            let start = at;
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            let owner = &item.formula[start..at];
            if !owner.eq_ignore_ascii_case(&field.name) || bytes.get(at) != Some(&b'[') {
                return Err(bad("This calculated-item reference is not modelled"));
            }
            at += 1;
            let start = at;
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            if at == start || bytes.get(at) != Some(&b']') {
                return Err(bad("This calculated-item reference is not modelled"));
            }
            let label = calc_value::fold_workbook_name(&item.formula[start..at]);
            let index = *labels
                .get(&label)
                .ok_or_else(|| bad("Unknown calculated-item member"))?;
            if index == item.item as usize {
                return Err(bad("A self-referencing calculated item is not modelled"));
            }
            transformed.push_str(&format!("PivotValue{index}"));
            at += 1;
        } else {
            transformed.push(bytes[at] as char);
            at += 1;
        }
    }
    ReadyFormula::of(&transformed, FieldCatalog { names }, anchor).map_err(|issue| bad(issue.text()))?.value(cache, values, numeric)
}
