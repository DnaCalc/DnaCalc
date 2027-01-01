use crate::{Area, State, batch::refusal, invalid, query::checked_sheet};
use calc_host::value::CellKey;
use calc_doc_model::{DefinedName, ModelRoot, NameScope as ModelScope};
use calc_host::{CellEdit, NameEdit};
use calc_skin::{DefinedNameText, ModelChange, ModelPropertyDiff, NameChange, NameScope, Refusal, SourceRef};

pub(crate) struct NamePlan {
    scope: NameScope,
    model_scope: ModelScope,
    before: Option<DefinedNameText>,
    name: String,
}

impl NamePlan {
    pub(crate) fn diff(self, after: &ModelRoot) -> Option<ModelPropertyDiff> {
        let whole = after;
        let after = whole
            .definitions()
            .name_table()
            .lookup(self.model_scope, &self.name)
            .map(|node| name_text(whole, node.definition()));
        (self.before != after).then_some(ModelPropertyDiff::DefinedName {
            scope: self.scope,
            before: self.before,
            after,
        })
    }
}

fn name_text(model: &ModelRoot, definition: &DefinedName) -> DefinedNameText {
    DefinedNameText {
        name: definition.name.clone(),
        comment: definition.comment.clone(),
        formula: calc_formula_kernel::display::formula(&calc_host::shown_name(model, &definition.formula)),
    }
}

fn model_scope(host: &calc_host::HostState, scope: &NameScope) -> Result<ModelScope, Refusal> {
    match scope {
        NameScope::Workbook => Ok(ModelScope::Workbook),
        NameScope::Sheet(sheet) => Ok(ModelScope::Sheet(checked_sheet(host, *sheet)?)),
    }
}

pub(crate) fn facts(
    host: &calc_host::HostState,
    scope: &NameScope,
    name: &str,
) -> Result<calc_skin::DefinedNameFacts, Refusal> {
    let scope = model_scope(host, scope)?;
    let node = host
        .model()
        .definitions()
        .name_table()
        .lookup(scope, name)
        .ok_or_else(|| invalid("The defined name is unavailable"))?;
    let definition = name_text(host.model(), node.definition());
    let parameters = calc_host::lambda_parameters(&definition.formula);
    Ok(calc_skin::DefinedNameFacts {
        definition,
        parameters,
        source: stable_source(host, node.id()),
    })
}

/// The entry of a name whose whole definition is one constant: a number, TRUE or FALSE, or a text.
pub(crate) fn constant_entry(formula: &str) -> Option<String> {
    let written = formula.trim().trim_start_matches('=').trim();
    if plain_number(written) {
        return Some(written.to_owned());
    }
    if written.eq_ignore_ascii_case("TRUE") || written.eq_ignore_ascii_case("FALSE") {
        return Some(written.to_ascii_uppercase());
    }
    let inner = written.strip_prefix('"')?.strip_suffix('"')?;
    // Inside a text every quote is written twice.
    (!inner.replace("\"\"", "").contains('"')).then(|| inner.replace("\"\"", "\""))
}

/// The definition an entry typed into a page gives a name: what reads as a plain number, TRUE or FALSE is
/// that, and anything else is the text. An apostrophe in front makes a text of anything. A name has no
/// cell format, so a date or a percentage is not read here.
pub(crate) fn constant_formula(text: &str) -> Result<String, Refusal> {
    if text.starts_with('=') {
        return Err(invalid("A page input accepts literal values"));
    }
    let trimmed = text.trim();
    if plain_number(trimmed) {
        return Ok(format!("={trimmed}"));
    }
    if trimmed.eq_ignore_ascii_case("TRUE") || trimmed.eq_ignore_ascii_case("FALSE") {
        return Ok(format!("={}", trimmed.to_ascii_uppercase()));
    }
    Ok(format!("=\"{}\"", text.strip_prefix('\'').unwrap_or(text).replace('"', "\"\"")))
}

/// The definition that an entry gives a name that was `held` until now. A name that holds a number takes a number in any
/// form that a cell reads (`1,000`, `10%`, a date), and 0 when it is emptied, which an empty cell counts as: as a text it
/// would be larger than every number.
pub(crate) fn entered_formula(host: &calc_host::HostState, held: &str, text: &str) -> Result<String, Refusal> {
    let number = |entry: Option<String>| entry.is_some_and(|entry| plain_number(&entry));
    if number(constant_entry(held)) && !held.trim_start_matches(['=', ' ']).starts_with('"') {
        if text.is_empty() {
            return Ok("=0".to_owned());
        }
        let read = calc_host::interpret_entry_in(text, Some(&host.entry_environment()));
        if let Ok(Some(calc_doc_model::CellInput::Number(number))) = read {
            return Ok(format!("={}", number.get()));
        }
    }
    constant_formula(text)
}

/// A number as a formula writes it: digits with a point, a sign in front, an exponent.
fn plain_number(text: &str) -> bool {
    text.bytes().any(|byte| byte.is_ascii_digit())
        && text.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+' | b'e' | b'E'))
        && text.parse::<f64>().is_ok_and(f64::is_finite)
}

/// What the name calculates to, read from `at` or from the first cell of its scope.
pub(crate) fn value(
    host: &calc_host::HostState,
    scope: &NameScope,
    name: &str,
    at: Option<calc_host::value::CellKey>,
    meter: &mut crate::query::QueryWork,
) -> Result<calc_skin::DefinedNameValue, Refusal> {
    use calc_host::value::CoreValue;
    let facts = facts(host, scope, name)?;
    if facts.parameters.is_some() {
        return Err(invalid("The name is a function. It has a value only where a formula calls it."));
    }
    let sheet = match (at, scope) {
        (Some(at), NameScope::Workbook) => at.sheet(),
        (Some(at), NameScope::Sheet(own)) if at.sheet() == own.id() => at.sheet(),
        (Some(_), NameScope::Sheet(_)) => return Err(invalid("The name belongs to another worksheet")),
        (None, NameScope::Sheet(own)) => checked_sheet(host, *own)?,
        (None, NameScope::Workbook) => host
            .sheets()
            .iter()
            .find(|sheet| sheet.kind() == calc_doc_model::SheetKind::Worksheet)
            .map(|sheet| sheet.id())
            .ok_or_else(|| invalid("The workbook has no worksheet to read the name from"))?,
    };
    let at = match at {
        Some(at) => at,
        None => calc_host::value::CellKey::new(sheet, 1, 1).map_err(|_| invalid("The worksheet is unavailable"))?,
    };
    meter.work(0, 1, 0)?;
    let inspection = host.inspect_formula(at).map_err(|reason| invalid(&reason))?;
    let calculated = inspection
        .evaluate(&format!("={}", facts.definition.name))
        .map_err(|refusal| invalid(calc_host::inspection_reason(&refusal)))?;
    meter.check()?;
    let (rows, columns, all): (usize, usize, Vec<calc_skin::RawValue>) = match calculated.as_array() {
        Some(array) => {
            let shape = array.shape();
            let whole = (calc_skin::MAX_NAME_VALUES / shape.cols.max(1)).max(1) * shape.cols.max(1);
            (shape.rows, shape.cols, array.iter_row_major().take(whole).map(crate::query::raw).collect())
        }
        None if matches!(calculated.core(), CoreValue::Reference(_)) => {
            return Err(invalid("The name stands for cells. Read them from its source."));
        }
        None => (1, 1, vec![crate::query::raw(&calculated)]),
    };
    Ok(calc_skin::DefinedNameValue {
        rows: u32::try_from(rows).unwrap_or(u32::MAX),
        columns: u32::try_from(columns).unwrap_or(u32::MAX),
        complete: all.len() == rows.saturating_mul(columns),
        values: all,
        source: facts.source,
    })
}

pub(crate) fn stable_source(host: &calc_host::HostState, id: calc_doc_model::value::NameId) -> Option<SourceRef> {
    host.stable_name_source(id).map(|(area, spill)| {
        if spill {
            SourceRef::Spill { anchor: calc_skin::grid::Key::of(area.first()) }
        } else {
            crate::batch::source_area(area)
        }
    })
}

pub(crate) fn moved(
    before: &ModelRoot,
    after: &ModelRoot,
    edits: &[CellEdit],
) -> Vec<ModelPropertyDiff> {
    edits.iter().filter_map(|edit| {
        let CellEdit::SetName { name, scope, .. } = edit else { return None };
        let prior = before.definitions().name_table().lookup(*scope, name)
            .map(|node| name_text(before, node.definition()));
        NamePlan {
            scope: crate::inventory::name_scope(*scope),
            model_scope: *scope,
            before: prior,
            name: name.clone(),
        }.diff(after)
    }).collect()
}

/// Whether `batch` itself empties the cell `at`, or enters a text there that does not say `name`.
fn rewritten(batch: &[calc_skin::Change], at: CellKey, name: &str) -> bool {
    batch.iter().any(|change| match change {
        calc_skin::Change::Model(ModelChange::ClearContents { areas }) => {
            areas.iter().any(|area| crate::grid_area(*area).is_ok_and(|area| area.contains(at)))
        }
        calc_skin::Change::Model(ModelChange::Enter { at: to, text, .. }) => {
            crate::grid_area(Area(*to, *to)).is_ok_and(|area| area.contains(at))
                && !text.to_lowercase().contains(&name.to_lowercase())
        }
        _ => false,
    })
}

pub(crate) fn prepare(
    state: &State,
    scope: NameScope,
    change: &NameChange,
    batch: &[calc_skin::Change],
) -> Result<(NamePlan, Vec<CellEdit>, bool), Refusal> {
    let held = state.session(); let host = held.host();
    let model_scope = model_scope(host, &scope)?;
    let table = host.model().definitions().name_table();
    let require = |name| {
        table
            .lookup(model_scope, name)
            .ok_or_else(|| invalid("The defined name is unavailable"))
    };
    let comment = match change {
        NameChange::Define { comment, .. } | NameChange::SetFormula { comment, .. } => comment.as_deref(),
        _ => None,
    };
    let (prior, name, formula) = match change {
        NameChange::Define { name, formula, .. } => (None, name, Some(formula.clone())),
        NameChange::DefineFunction { name, formula } => {
            if calc_host::lambda_parameters(formula).is_none() {
                return Err(invalid("Enter a workbook LAMBDA definition."));
            }
            (None, name, Some(formula.clone()))
        }
        NameChange::Rename { name, to } => {
            let node = require(name.as_str())?;
            (Some(node), to, Some(node.definition().formula.clone()))
        }
        NameChange::SetFormula { name, formula, .. } => {
            (Some(require(name.as_str())?), name, Some(formula.clone()))
        }
        NameChange::Remove { name } => (Some(require(name.as_str())?), name, None),
    };
    let used = matches!(change, NameChange::Remove { .. })
        && prior.is_some_and(|node| host.dependency_name_readers(node.id()).any(|at| !rewritten(batch, at, name)));
    // The other names this batch defines: a formula can use them before the workbook holds them.
    let together = batch.iter().filter_map(|other| match other {
        calc_skin::Change::Model(ModelChange::Name {
            scope,
            change: NameChange::Define { name, formula, .. } | NameChange::DefineFunction { name, formula },
        }) => Some(self::model_scope(host, scope).map(|scope| calc_host::NameTogether { scope, name, formula })),
        _ => None,
    }).collect::<Result<Vec<_>, _>>()?;
    let edits = state
        .session()
        .prepare_name_edit_with_comment(NameEdit {
            id: prior.map(|node| node.id()),
            version: prior.map(|node| node.binding_version()),
            scope: model_scope,
            name: name.clone(),
            formula,
        }, comment, &together)
        .map_err(refusal)?;
    let plan = NamePlan {
        scope,
        model_scope,
        before: prior.map(|node| name_text(host.model(), node.definition())),
        name: name.clone(),
    };
    Ok((plan, edits, used))
}
