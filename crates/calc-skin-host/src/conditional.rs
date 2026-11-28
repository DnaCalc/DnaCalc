//! Conditional Formatting reads and prepares changes on the workbook's authored rules.

use crate::{State, batch, grid_area, invalid, query};
use calc_host::{
    CellEdit, ConditionalChange, WorkbookCommand, conditional_rule,
    value::{GridArea, SheetId},
};
use calc_skin::{
    ConditionalComparison, ConditionalRuleSummary, ConditionalTest, NewConditionalRule, Refusal,
    Revision, address,
    grid::{Area, Sheet},
};

pub(crate) fn facts(state: &State, sheet: Sheet) -> Result<Vec<ConditionalRuleSummary>, Refusal> {
    let host = state.session.host();
    let sheet = query::checked_sheet(host, sheet)?;
    let mut rules: Vec<_> = host
        .model()
        .definitions()
        .conditional_rules(sheet)
        .iter()
        .enumerate()
        .map(|(index, source)| ConditionalRuleSummary {
            source_index: index as u32,
            priority: source.priority,
            kind: conditional_rule(source).map_or_else(|_| "Unavailable".into(), |rule| rule.kind),
            areas: source.areas.iter().copied().map(Area::of).collect(),
            formulas: source.formulas.clone(),
            stop_if_true: source.stop,
        })
        .collect();
    rules.sort_by_key(|rule| rule.priority);
    Ok(rules)
}

fn operator(comparison: ConditionalComparison) -> &'static str {
    match comparison {
        ConditionalComparison::Between => "between",
        ConditionalComparison::NotBetween => "notBetween",
        ConditionalComparison::Equal => "equal",
        ConditionalComparison::NotEqual => "notEqual",
        ConditionalComparison::GreaterThan => "greaterThan",
        ConditionalComparison::LessThan => "lessThan",
        ConditionalComparison::GreaterThanOrEqual => "greaterThanOrEqual",
        ConditionalComparison::LessThanOrEqual => "lessThanOrEqual",
    }
}

pub(crate) fn prepare(
    state: &State,
    sheet: Sheet,
    rule: &NewConditionalRule,
    revision: Revision,
) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let host = state.session.host();
    let sheet = query::checked_sheet(host, sheet)?;
    let areas: Vec<_> = rule
        .areas
        .iter()
        .map(|area| grid_area(*area))
        .collect::<Result<_, _>>()?;
    if areas.iter().any(|area| area.sheet() != sheet) {
        return Err(invalid(
            "A conditional rule's ranges must be on its worksheet",
        ));
    }
    let (kind, operator, formulas) = match &rule.test {
        ConditionalTest::Formula(formula) => ("expression", "", vec![formula.clone()]),
        ConditionalTest::CellValue {
            comparison,
            first,
            second,
        } => {
            let mut formulas = vec![first.clone()];
            formulas.extend(second.iter().cloned());
            ("cellIs", operator(*comparison), formulas)
        }
    };
    let applies = areas
        .iter()
        .copied()
        .map(address::local_area)
        .collect::<Vec<_>>()
        .join(" ");
    let change = ConditionalChange::Condition {
        kind: kind.into(),
        applies,
        color: rule.fill_rgb.clone().unwrap_or_default(),
        formulas,
        operator: operator.into(),
        rank: 0,
        percent: false,
        stop: rule.stop_if_true,
    };
    Ok((prepare_change(state, sheet, revision, change)?, areas))
}

pub(crate) fn arrange(
    state: &State,
    sheet: Sheet,
    order: &[u32],
    revision: Revision,
) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let host = state.session.host();
    let sheet = query::checked_sheet(host, sheet)?;
    let areas = host
        .model()
        .definitions()
        .conditional_rules(sheet)
        .iter()
        .flat_map(|rule| rule.areas.iter().copied())
        .collect();
    let change = ConditionalChange::Arrange {
        order: order.to_vec(),
    };
    Ok((prepare_change(state, sheet, revision, change)?, areas))
}

fn prepare_change(
    state: &State,
    sheet: SheetId,
    revision: Revision,
    change: ConditionalChange,
) -> Result<Vec<CellEdit>, Refusal> {
    let command = WorkbookCommand::Conditional {
        sheet,
        revision: revision.0,
        index: None,
        change,
    };
    state
        .session
        .prepare_workbook_command(command)
        .map_err(batch::refusal)
}
