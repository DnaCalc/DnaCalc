//! Identity-bound name changes, prepared through the canonical formula compiler.
use crate::{DetachedFormula, EngineState, read::SnapshotCatalog};
use calc_doc_model::{CellInput, FormulaText, ModelRoot, OpBatch, WorkbookOp};
use calc_fml::reference::{FormulaAnchor, ReferenceNotation};
use calc_fml::{NameAnalysis, PlanCache};
use calc_value::{CellKey, ExcelText, NameId, NameKey, NameScope};
use std::collections::{BTreeMap, BTreeSet};

/// Check defined-name syntax independently of any workbook namespace.
pub fn valid_defined_name(name: &str) -> bool {
    let first = name.chars().next();
    if name.encode_utf16().count() > 255
        || !first.is_some_and(|c| c.is_alphabetic() || c == '_' || c == '\\')
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\'))
    {
        return false;
    }
    if matches!(
        name.to_ascii_uppercase().as_str(),
        "R" | "C" | "TRUE" | "FALSE"
    ) {
        return false;
    }
    let split = name
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(name.len());
    if split > 0 && split < name.len() {
        let column = name[..split].bytes().try_fold(0u32, |n, c| {
            n.checked_mul(26)?
                .checked_add(u32::from(c.to_ascii_uppercase() - b'A' + 1))
        });
        if column.is_some_and(|c| c <= calc_value::MAX_COLUMNS)
            && name[split..]
                .parse::<u32>()
                .is_ok_and(|r| (1..=calc_value::MAX_ROWS).contains(&r))
        {
            return false;
        }
    }
    let upper = name.to_ascii_uppercase();
    if let Some(rest) = upper.strip_prefix('R')
        && let Some((row, column)) = rest.split_once('C')
        && row.bytes().all(|c| c.is_ascii_digit())
        && column.bytes().all(|c| c.is_ascii_digit())
    {
        return false;
    }
    let parsed = calc_fml::parse_formula(&format!("={name}"));
    parsed.diagnostics().is_empty()
        && parsed
            .expression()
            .is_some_and(|n| n.kind() == calc_fml::syntax::SyntaxKind::IdentifierExpr)
}

/// Requested identity, scope and spelling for an existing name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameChangeRequest {
    /// Stable identity of the definition to change.
    pub id: NameId,
    /// Expected version of the definition.
    pub version: u64,
    /// Destination scope of the name.
    pub scope: NameScope,
    /// Requested spelling.
    pub name: String,
}

/// Reason the name change cannot be prepared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameChangeFailure {
    /// The definition identity or version is stale.
    StaleIdentity,
    /// The requested spelling fails defined-name validation.
    InvalidName,
    /// The requested sheet scope is unavailable.
    UnavailableSheet,
    /// Another definition conflicts in the destination namespace.
    Conflict,
    /// The required transform is unsupported.
    NotModelled(&'static str),
}
impl std::fmt::Display for NameChangeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let reason = match self {
            Self::InvalidName => "Use a valid Excel name with no spaces or cell-reference spelling",
            Self::StaleIdentity => "The selected name changed; refresh before editing it",
            Self::UnavailableSheet => "The destination worksheet is unavailable",
            Self::Conflict => "The destination name already exists in that scope",
            Self::NotModelled(reason) => reason,
        };
        write!(f, "{reason} (dc-hsa5.6)")
    }
}
impl std::error::Error for NameChangeFailure {}

/// Candidate text only, never computed INDIRECT strings or cell addresses.
pub fn mentions_name(text: &str, spelling: &str) -> bool {
    calc_fml::syntax::lex(text).iter().any(|token| {
        token.kind() == calc_fml::syntax::TokenKind::Identifier
            && calc_value::defined_names_equal(token.text(), spelling)
    })
}

/// Root occurrences of workbook names in one stored cell formula, from the canonical compiler.
pub fn cell_name_uses(
    inputs: &ModelRoot,
    at: CellKey,
    callables: &calc_fml::CallableBindings,
) -> Option<(String, Vec<calc_fml::reference::NameUse>)> {
    let CellInput::Formula(formula) = inputs.cell(at)? else {
        return None;
    };
    let text = format!("={}", formula.text().to_string_lossy());
    let analysis = calc_fml::analyze_loaded_names(
        &calc_fml::parse_formula(&text),
        ReferenceNotation::A1,
        FormulaAnchor::new(at),
        &SnapshotCatalog::new(inputs),
        &mut PlanCache::new(),
        formula.form(),
        callables,
    )
    .ok()?;
    let uses = analysis
        .uses
        .into_iter()
        .filter(|usage| usage.context.definition.is_none())
        .collect();
    Some((text, uses))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Cell(CellKey),
    Name(NameId),
    /// A conditional rule of a sheet and its formula: those of its thresholds count on after its conditions.
    Rule(calc_value::SheetId, usize, usize),
    /// A data validation of a sheet; the second formula with `true`.
    Validation(calc_value::SheetId, usize, bool),
    /// What an object on a sheet shows or is linked to, by its place in [`Drawn::texts`].
    Drawn(calc_value::SheetId, DrawnKind, usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DrawnKind {
    Controls,
    Sparklines,
    Shapes,
}
/// The objects of one kind on a sheet.
enum Drawn {
    Controls(Vec<calc_doc_model::FormControl>),
    Sparklines(Vec<calc_doc_model::SparklineGroup>),
    Shapes(Vec<calc_doc_model::Shape>),
}
impl Drawn {
    const KINDS: [DrawnKind; 3] = [DrawnKind::Controls, DrawnKind::Sparklines, DrawnKind::Shapes];

    fn of(model: &ModelRoot, sheet: calc_value::SheetId, kind: DrawnKind) -> Self {
        let definitions = model.definitions();
        match kind {
            DrawnKind::Controls => Self::Controls(definitions.controls(sheet).to_vec()),
            DrawnKind::Sparklines => Self::Sparklines(definitions.sparklines(sheet).to_vec()),
            DrawnKind::Shapes => Self::Shapes(definitions.shapes(sheet).to_vec()),
        }
    }

    /// The links and lists of the controls, the data and dates of the sparklines, or the links of the text boxes.
    fn texts(&mut self) -> Vec<&mut String> {
        match self {
            Self::Controls(controls) => {
                controls.iter_mut().flat_map(|control| [&mut control.link, &mut control.range]).flatten().collect()
            }
            Self::Sparklines(groups) => groups
                .iter_mut()
                .flat_map(|group| group.sparklines.iter_mut().map(|line| &mut line.data).chain(&mut group.dates))
                .collect(),
            Self::Shapes(shapes) => shapes.iter_mut().flat_map(calc_doc_model::Shape::text_links_mut).collect(),
        }
    }

    fn operation(self, sheet: calc_value::SheetId) -> WorkbookOp {
        match self {
            Self::Controls(controls) => WorkbookOp::SetControls { sheet, controls },
            Self::Sparklines(groups) => WorkbookOp::SetSparklines { sheet, groups },
            Self::Shapes(shapes) => WorkbookOp::SetShapes { sheet, shapes },
        }
    }
}
struct Checked {
    source: Source,
    anchor: CellKey,
    before: NameAnalysis,
}
fn push_source(
    sources: &mut Vec<(Source, CellKey)>,
    source: (Source, CellKey),
) -> Result<(), NameChangeFailure> {
    if sources.len() == 100_000 {
        return Err(NameChangeFailure::NotModelled(
            "This name change exceeds the bounded source analysis",
        ));
    }
    sources.push(source);
    Ok(())
}
fn owner(source: Source) -> Option<NameId> {
    match source {
        Source::Name(id) => Some(id),
        _ => None,
    }
}
fn rule_text(rule: &mut calc_doc_model::ConditionalRuleSource, formula: usize) -> Option<&mut String> {
    let conditions = rule.formulas.len();
    match formula.checked_sub(conditions) {
        None => rule.formulas.get_mut(formula),
        Some(threshold) => rule.threshold_formulas.get_mut(threshold),
    }
}
/// The texts of the objects on each sheet of one model, copied once for all their sources.
type DrawnTexts = BTreeMap<(calc_value::SheetId, DrawnKind), Vec<String>>;
fn drawn_texts(model: &ModelRoot) -> DrawnTexts {
    let kinds = model.sheets().iter().flat_map(|sheet| Drawn::KINDS.map(|kind| (sheet.id(), kind)));
    kinds.map(|(sheet, kind)| ((sheet, kind), Drawn::of(model, sheet, kind).texts().into_iter().map(|text| text.clone()).collect())).collect()
}
fn text_at(model: &ModelRoot, drawn: &DrawnTexts, source: Source) -> Option<String> {
    match source {
        Source::Cell(at) => match model.cell(at)? {
            CellInput::Formula(text) => String::from_utf16(text.rendered().utf16_code_units()).ok(),
            _ => None,
        },
        Source::Name(id) => Some(
            model
                .definitions()
                .name_table()
                .get(id)?
                .definition()
                .formula
                .clone(),
        ),
        Source::Rule(sheet, rule, formula) => {
            let rule = model.definitions().conditional_rules(sheet).get(rule)?;
            rule.formulas.iter().chain(&rule.threshold_formulas).nth(formula).cloned()
        }
        Source::Validation(sheet, rule, second) => {
            let rule = model.definitions().validations(sheet).get(rule)?;
            if second { rule.formula2.clone() } else { rule.formula1.clone() }
        }
        Source::Drawn(sheet, kind, text) => drawn.get(&(sheet, kind))?.get(text).cloned(),
    }
}
impl EngineState {
    /// Prepare one authored batch. Only compiler-resolved occurrences of this identity
    /// change. A context-dependent spelling that cannot preserve every binding refuses.
    pub fn prepare_name_change(
        &self,
        model: &ModelRoot,
        request: &NameChangeRequest,
    ) -> Result<Vec<WorkbookOp>, NameChangeFailure> {
        use NameChangeFailure as Error;
        if self.revision() != model.revision() {
            return Err(Error::StaleIdentity);
        }
        if !valid_defined_name(&request.name) {
            return Err(Error::InvalidName);
        }
        let table = model.definitions().name_table();
        let selected = table
            .get(request.id)
            .filter(|node| node.binding_version() == request.version)
            .ok_or(Error::StaleIdentity)?;
        if let NameScope::Sheet(sheet) = request.scope {
            if model.sheet_by_id(sheet).is_none() {
                return Err(Error::UnavailableSheet);
            }
        }
        let new_key = NameKey::new(request.scope, &request.name);
        if table
            .lookup_key(&new_key)
            .is_some_and(|node| node.id() != request.id)
            || model.definitions().tables().iter().any(|t| {
                calc_value::workbook_names_equal(&t.name, &request.name)
                    || calc_value::workbook_names_equal(&t.display_name, &request.name)
            })
        {
            return Err(Error::Conflict);
        }
        if model.definitions().tables().iter().any(|table| {
            table.opaque || table.axis_opaque || table.column_formulas.iter().any(Option::is_some)
        }) {
            return Err(Error::NotModelled(
                "Table formula metadata is not modelled for name rewriting",
            ));
        }
        if selected.definition().function
            || selected.definition().vb_procedure
            || selected.definition().xlm
        {
            return Err(Error::NotModelled(
                "A macro name cannot be renamed as an ordinary formula name",
            ));
        }
        let old_key = selected.key().clone();
        let old_name = &selected.definition().name;
        let relevant =
            |text: &str| mentions_name(text, old_name) || mentions_name(text, &request.name);
        let mut sources = Vec::new();
        for sheet in model.sheets() {
            for (at, input) in model.sheet_cells(sheet.id()).into_iter().flatten() {
                if let CellInput::Formula(text) = input {
                    let text =
                        String::from_utf16(text.rendered().utf16_code_units()).map_err(|_| {
                            Error::NotModelled("A formula source has unpaired UTF-16 units")
                        })?;
                    if relevant(&text) {
                        push_source(&mut sources, (Source::Cell(at), at))?;
                    }
                }
            }
            for (r, rule) in model
                .definitions()
                .conditional_rules(sheet.id())
                .iter()
                .enumerate()
            {
                for (f, text) in rule.formulas.iter().chain(&rule.threshold_formulas).enumerate() {
                    if relevant(text) {
                        push_source(
                            &mut sources,
                            (
                                Source::Rule(sheet.id(), r, f),
                                rule.origin().ok_or(Error::NotModelled(
                                    "A conditional rule has no evaluation anchor",
                                ))?,
                            ),
                        )?;
                    }
                }
            }
        }
        for sheet in model.sheets() {
            for (r, rule) in model.definitions().validations(sheet.id()).iter().enumerate() {
                for (second, text) in [(false, &rule.formula1), (true, &rule.formula2)] {
                    if text.as_deref().is_some_and(relevant) {
                        let anchor = rule.areas.first().and_then(|&(row, column, _, _)| CellKey::new(sheet.id(), row, column).ok());
                        let anchor = anchor.ok_or(Error::NotModelled("A data validation has no evaluation anchor"))?;
                        push_source(&mut sources, (Source::Validation(sheet.id(), r, second), anchor))?;
                    }
                }
            }
        }
        let own_texts = drawn_texts(model);
        for (&(sheet, kind), texts) in &own_texts {
            for (index, _) in texts.iter().enumerate().filter(|(_, text)| relevant(text)) {
                let anchor = CellKey::new(sheet, 1, 1).expect("A1 is in the grid");
                push_source(&mut sources, (Source::Drawn(sheet, kind, index), anchor))?;
            }
        }
        for node in table.nodes() {
            if node.id() != request.id && !relevant(&node.definition().formula) {
                continue;
            }
            for sheet in model.sheets() {
                if matches!(node.definition().scope, NameScope::Sheet(local) if local != sheet.id())
                {
                    continue;
                }
                push_source(
                    &mut sources,
                    (
                        Source::Name(node.id()),
                        CellKey::new(sheet.id(), 1, 1).expect("A1 is in the grid"),
                    ),
                )?;
            }
        }
        let mut cache = PlanCache::new();
        let analyze = |model: &ModelRoot,
                       texts: &DrawnTexts,
                       source: Source,
                       anchor: CellKey,
                       cache: &mut PlanCache|
         -> Result<NameAnalysis, Error> {
            if let Source::Name(id) = source {
                return DetachedFormula::analyze_name(model, id, anchor, &self.callables, cache)
                    .map_err(|_| {
                        Error::NotModelled("A name body cannot be checked in every nested scope")
                    });
            }
            let text = text_at(model, texts, source)
                .ok_or(Error::NotModelled("A formula source is unavailable"))?;
            let form = match source {
                Source::Cell(at) => match model.cell(at) {
                    Some(CellInput::Formula(text)) => text.form(),
                    _ => unreachable!(),
                },
                _ => calc_fml::FormulaForm::Legacy,
            };
            calc_fml::analyze_loaded_names(
                &calc_fml::parse_formula(&format!("={}", text.strip_prefix('=').unwrap_or(&text))),
                ReferenceNotation::A1,
                FormulaAnchor::new(anchor),
                &SnapshotCatalog::new(model),
                cache,
                form,
                &self.callables,
            )
            .map_err(|_| {
                Error::NotModelled("A referring formula cannot be checked for name capture")
            })
        };
        let mut checked = Vec::new();
        let mut occurrences: BTreeMap<Source, BTreeMap<(usize, usize), BTreeSet<Option<NameId>>>> =
            BTreeMap::new();
        for (source, anchor) in sources {
            let before = analyze(model, &own_texts, source, anchor, &mut cache)?;
            for usage in &before.uses {
                if usage.context.definition == owner(source) {
                    occurrences
                        .entry(source)
                        .or_default()
                        .entry((usage.span.start, usage.span.end()))
                        .or_default()
                        .insert(usage.resolved.map(|name| name.id));
                }
            }
            checked.push(Checked {
                source,
                anchor,
                before,
            });
        }
        let replacement = match request.scope {
            NameScope::Workbook => request.name.clone(),
            NameScope::Sheet(sheet) => format!(
                "'{}'!{}",
                model
                    .sheet_by_id(sheet)
                    .ok_or(Error::UnavailableSheet)?
                    .name()
                    .text()
                    .to_string_lossy()
                    .replace('\'', "''"),
                request.name
            ),
        };
        // A name that stays in its scope keeps the worksheet written before it, or none: that says where the lookup
        // starts, also when another name of that spelling comes later. Only a worksheet that has the new name already
        // has to go.
        let stays = selected.definition().scope == request.scope;
        let taken = |sheet: &str| {
            let sheet = sheet.trim_matches('\'').replace("''", "'");
            let sheet = model.sheets().iter().find(|own| calc_value::workbook_names_equal(&own.name().text().to_string_lossy(), &sheet));
            sheet.is_some_and(|sheet| {
                let held = table.lookup(NameScope::Sheet(sheet.id()), &request.name);
                held.is_some_and(|held| held.id() != request.id)
            })
        };
        let mut rewrites = BTreeMap::new();
        for (source, sites) in occurrences {
            let mut text: Vec<u16> = format!(
                "={}",
                text_at(model, &own_texts, source)
                    .ok_or(Error::NotModelled("A formula source is unavailable"))?
                    .trim_start_matches('=')
            )
            .encode_utf16()
            .collect();
            let mut changed = false;
            for ((start, end), bindings) in sites.into_iter().rev() {
                if !bindings.contains(&Some(request.id)) {
                    continue;
                }
                if bindings.len() != 1 {
                    return Err(Error::NotModelled(
                        "A nested name occurrence binds different identities in different caller scopes; qualify it before renaming",
                    ));
                }
                let written = String::from_utf16_lossy(&text[start..end]);
                let kept = written.rfind('!').map_or("", |at| &written[..=at]);
                if stays && !taken(kept.trim_end_matches('!')) {
                    text.splice(start..end, format!("{kept}{}", request.name).encode_utf16());
                } else {
                    text.splice(start..end, replacement.encode_utf16());
                }
                changed = true;
            }
            if changed {
                rewrites.insert(
                    source,
                    String::from_utf16(&text[1..])
                        .map_err(|_| Error::NotModelled("A rewritten name source is not UTF-16"))?,
                );
            }
        }
        let mut keys: Vec<_> = rewrites
            .keys()
            .filter_map(|source| match source {
                Source::Name(id) => table.get(*id).map(|node| node.key().clone()),
                _ => None,
            })
            .collect();
        keys.push(old_key.clone());
        keys.push(new_key.clone());
        keys.sort();
        keys.dedup();
        let mut names = table.snapshot_keys(&keys, true);
        let by_origin: std::collections::HashMap<_, _> = keys
            .iter()
            .flat_map(|key| table.matching(key))
            .map(|node| (node.origin(), node.id()))
            .collect();
        let mut moved = None;
        for snapshot in &mut names {
            for record in &mut snapshot.records {
                if let Some(id) = by_origin.get(&record.origin) {
                    if let Some(text) = rewrites.get(&Source::Name(*id)) {
                        record.definition.formula = text.clone();
                    }
                }
            }
            if snapshot.key == old_key {
                let position = snapshot
                    .records
                    .iter()
                    .position(|record| record.origin == selected.origin())
                    .ok_or(Error::StaleIdentity)?;
                let mut record = snapshot.records.remove(position);
                record.definition.name = request.name.clone();
                record.definition.scope = request.scope;
                moved = Some(record);
            }
        }
        names
            .iter_mut()
            .find(|snapshot| snapshot.key == new_key)
            .ok_or(Error::StaleIdentity)?
            .records
            .push(moved.ok_or(Error::StaleIdentity)?);
        for snapshot in &mut names {
            snapshot.records.sort_by_key(|record| record.position);
        }
        let mut operations = vec![WorkbookOp::RestoreNames(names)];
        let mut rules = BTreeMap::new();
        let mut validations = BTreeMap::new();
        let mut drawn = BTreeMap::new();
        for (source, text) in rewrites {
            match source {
                Source::Cell(at) => {
                    let Some(CellInput::Formula(held)) = model.cell(at) else {
                        return Err(Error::NotModelled("A referring cell lost its formula"));
                    };
                    let input = CellInput::Formula(
                        FormulaText::with_form(
                            ExcelText::from_utf16_code_units(text.encode_utf16().collect()),
                            held.form(),
                        )
                        .map_err(|_| Error::NotModelled("The rewritten formula is empty"))?,
                    );
                    operations.push(if let Some(array) = model.definitions().array(at) {
                        WorkbookOp::SetArray {
                            array: *array,
                            input,
                        }
                    } else {
                        WorkbookOp::SetCell { at, input }
                    });
                }
                Source::Rule(sheet, r, f) => {
                    let rules = rules
                        .entry(sheet)
                        .or_insert_with(|| model.definitions().conditional_rules(sheet).to_vec());
                    *rule_text(&mut rules[r], f).ok_or(Error::NotModelled("A conditional rule lost its formula"))? = text;
                    rules[r].authored = true;
                }
                Source::Validation(sheet, r, second) => {
                    let rules = validations
                        .entry(sheet)
                        .or_insert_with(|| model.definitions().validations(sheet).to_vec());
                    let slot = if second { &mut rules[r].formula2 } else { &mut rules[r].formula1 };
                    *slot = Some(text);
                }
                Source::Drawn(sheet, kind, index) => {
                    let objects = drawn.entry((sheet, kind)).or_insert_with(|| Drawn::of(model, sheet, kind));
                    let mut texts = objects.texts();
                    let slot = texts.get_mut(index).ok_or(Error::NotModelled("An object on a sheet lost its link"))?;
                    let sign = if slot.starts_with('=') { "=" } else { "" };
                    **slot = format!("{sign}{text}");
                }
                Source::Name(_) => {}
            }
        }
        operations.extend(
            rules
                .into_iter()
                .map(|(sheet, rules)| WorkbookOp::SetConditionalRules { sheet, rules }),
        );
        operations.extend(
            validations
                .into_iter()
                .map(|(sheet, rules)| WorkbookOp::SetValidations { sheet, rules }),
        );
        operations.extend(drawn.into_iter().map(|((sheet, _), objects)| objects.operation(sheet)));
        let candidate = model
            .apply(&OpBatch {
                base: model.revision(),
                operations: operations.clone(),
            })
            .map_err(|_| Error::NotModelled("The name change is not one valid authored batch"))?;
        let texts = drawn_texts(&candidate);
        for check in checked {
            let after = analyze(&candidate, &texts, check.source, check.anchor, &mut cache)?;
            // Each place by itself: two places that were written differently can have the same text now.
            let ids = |analysis: &NameAnalysis| {
                analysis.uses.iter().map(|usage| usage.resolved.map(|name| name.id)).collect::<Vec<_>>()
            };
            if ids(&check.before) != ids(&after) {
                return Err(Error::NotModelled(
                    "The name change would capture a different name in a nested scope",
                ));
            }
            let areas = |analysis: &NameAnalysis| {
                analysis
                    .plan
                    .references()
                    .iter()
                    .map(|reference| {
                        reference.instantiate_wrapped(FormulaAnchor::new(check.anchor))
                    })
                    .collect::<Vec<_>>()
            };
            if areas(&check.before) != areas(&after) {
                return Err(Error::NotModelled(
                    "The scope move would change cell references; qualify the definition before moving it",
                ));
            }
        }
        Ok(operations)
    }
}
