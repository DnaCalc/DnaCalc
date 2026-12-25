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

fn supported_syntax(tree: &calc_fml::syntax::SyntaxTree) -> bool {
    use calc_fml::syntax::{SyntaxKind, TokenKind};
    let if_name = calc_catalogue::declaration(calc_catalogue::logical::IF)
        .expect("IF declaration")
        .spelling();
    let mut nodes = vec![tree.root()];
    while let Some(node) = nodes.pop() {
        if !matches!(
            node.kind(),
            SyntaxKind::FormulaRoot
                | SyntaxKind::NumberLiteralExpr
                | SyntaxKind::IdentifierExpr
                | SyntaxKind::CallExpr
                | SyntaxKind::ArgumentList
                | SyntaxKind::BinaryExpr
                | SyntaxKind::PrefixExpr
                | SyntaxKind::GroupingExpr
        ) {
            return false;
        }
        if node.kind() == SyntaxKind::CallExpr
            && node
                .tokens()
                .first()
                .is_none_or(|token| !token.text().eq_ignore_ascii_case(if_name))
        {
            return false;
        }
        nodes.extend(node.child_nodes());
    }
    tree.root().tokens().iter().all(|token| {
        matches!(
            token.kind(),
            TokenKind::Equals
                | TokenKind::NotEqual
                | TokenKind::Less
                | TokenKind::LessEqual
                | TokenKind::Greater
                | TokenKind::GreaterEqual
                | TokenKind::Number
                | TokenKind::Identifier
                | TokenKind::LParen
                | TokenKind::RParen
                | TokenKind::Comma
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::Star
                | TokenKind::Slash
                | TokenKind::Whitespace
                | TokenKind::Eof
        )
    })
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
        let bad = |why: &str| refusal(&cache.part, why);
        let mut fields = BTreeMap::new();
        for (at, field) in cache.fields.iter().enumerate() {
            if fields.insert(calc_value::fold_workbook_name(&field.name), at).is_some() {
                return Err(bad("Ambiguous calculated-field names"));
            }
        }
        let mut reads = Vec::new();
        let mut text = String::new();
        expand(cache, &fields, field, &mut vec![field], &mut reads, &mut text).map_err(bad)?;
        let names = (0..reads.len()).map(|at| (calc_value::fold_workbook_name(&placeholder(at)), format!("${}$1", column_name(at + 1)))).collect();
        Ok(Self { reads, ready: ReadyFormula::of(cache, &text, FieldCatalog { names }, anchor)? })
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

    /// What the field shows at `place`. Without records every sum is zero (Excel, m1-calculation calc-field-if).
    pub(super) fn total(&self, place: &K, cache: &PivotCache, numeric: &calc_value::NumericMode) -> Result<Total, PivotIssue> {
        let sums = self.totals.get(place);
        // How the last bit of a sum of other decimals enters a formula is asked of Excel (dc-2y7n7.1).
        if sums.into_iter().flatten().any(|sum| sum.source_error().is_some() || !sum.supports_calculated_inputs()) {
            return Err(refusal(&cache.part, "These calculated-field source values are not modelled"));
        }
        let values: Vec<_> = (0..self.formula.reads.len()).map(|at| {
            sums.map(|sums| sums[at].result("sum")).filter(|sum| !matches!(sum.core_ref(), calc_value::CoreRef::Empty))
                .unwrap_or_else(|| CalcValue::number(0.0))
        }).collect();
        self.formula.value(cache, &values, numeric).map(Total::calculated)
    }
}

/// The name that stands for a field in the formula that is evaluated; the fields' own names can hold any character.
fn placeholder(at: usize) -> String {
    format!("PivotTotal_{at}")
}

/// Writes the formula of `field` to `out` with a placeholder for each source field.
fn expand(
    cache: &PivotCache,
    fields: &BTreeMap<String, usize>,
    field: usize,
    open: &mut Vec<usize>,
    reads: &mut Vec<usize>,
    out: &mut String,
) -> Result<(), &'static str> {
    let formula = cache.fields.get(field).and_then(|field| field.attributes.get("formula")).ok_or("A calculated field has no formula")?;
    let source = source_count(cache);
    let letters: Vec<char> = formula.chars().collect();
    let mut at = 0;
    while let Some(&letter) = letters.get(at) {
        let start = at;
        let name = match letter {
            '"' => {
                at += 1;
                while letters.get(at).is_some_and(|&letter| letter != '"') {
                    at += 1;
                }
                at += 1;
                None
            }
            '\'' => {
                let mut name = String::new();
                loop {
                    at += 1;
                    match letters.get(at) {
                        Some('\'') if letters.get(at + 1) == Some(&'\'') => at += 1,
                        Some('\'') => break,
                        Some(_) => {}
                        None => return Err("A calculated field's formula has a name without its end"),
                    }
                    name.push(letters[at]);
                }
                at += 1;
                Some(name)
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
                None
            }
            _ if letter.is_alphabetic() || letter == '_' || letter == '\\' => {
                while letters.get(at).is_some_and(|&letter| letter.is_alphanumeric() || matches!(letter, '_' | '.' | '?' | '\\')) {
                    at += 1;
                }
                let next = letters[at..].iter().find(|letter| !letter.is_whitespace());
                (next != Some(&'(')).then(|| letters[start..at].iter().collect())
            }
            _ => {
                at += 1;
                None
            }
        };
        match name {
            None => out.extend(&letters[start..at.min(letters.len())]),
            Some(name) => match fields.get(&calc_value::fold_workbook_name(&name)) {
                Some(&named) if named < source => {
                    let place = reads.iter().position(|&read| read == named).unwrap_or_else(|| {
                        reads.push(named);
                        reads.len() - 1
                    });
                    out.push_str(&placeholder(place));
                }
                Some(named) if open.contains(named) => return Err("A calculated field's formula goes round in a circle"),
                Some(&named) => {
                    open.push(named);
                    out.push('(');
                    expand(cache, fields, named, open, reads, out)?;
                    out.push(')');
                    open.pop();
                }
                None => return Err("References in calculated pivot fields are not modelled"),
            },
        }
        if out.len() > 32_768 {
            return Err("A calculated field's formula is too long");
        }
    }
    Ok(())
}

/// A formula over totals, compiled once for all cells.
struct ReadyFormula {
    instance: calc_fml::FormulaInstance,
    catalog: FieldCatalog,
    sheet: calc_value::SheetId,
}

impl ReadyFormula {
    fn of(cache: &PivotCache, formula: &str, catalog: FieldCatalog, anchor: CellKey) -> Result<Self, PivotIssue> {
        let bad = |why: &str| refusal(&cache.part, why);
        let origin = FormulaAnchor::new(anchor);
        let tree = calc_fml::parse_formula(&format!("={formula}"));
        if !tree.diagnostics().is_empty()
            || !supported_syntax(&tree)
            || !calc_fml::bind_references(&tree, ReferenceNotation::A1, origin, &catalog).is_empty()
        {
            return Err(bad("References in calculated pivot fields are not modelled"));
        }
        let plan = calc_fml::compile_loaded(&tree, ReferenceNotation::A1, origin, &catalog, &mut PlanCache::new())
            .map_err(|_| bad("This calculated-field formula is not modelled"))?;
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
    ReadyFormula::of(cache, &transformed, FieldCatalog { names }, anchor)?.value(cache, values, numeric)
}
