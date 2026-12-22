//! Conditional Formatting reads and prepares changes on the workbook's authored rules.

use crate::{State, batch, grid_area, invalid, query};
use calc_doc_model::{Border, BorderEdge, DifferentialFormat, Font, NumberFormat, StyleColor};
use calc_host::{
    CellEdit, ConditionalChange, WorkbookCommand, conditional_rule,
    value::{GridArea, SheetId},
};
use calc_skin::{
    BorderLine, ConditionalComparison, ConditionalLook, ConditionalRuleEdit,
    ConditionalRuleSummary, ConditionalTest, FormatColor, NewConditionalRule, Refusal, Revision,
    address,
    grid::{Area, Sheet},
};

pub(crate) fn facts(state: &State, sheet: Sheet) -> Result<Vec<ConditionalRuleSummary>, Refusal> {
    let held = state.session(); let host = held.host();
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

/// The differential format of a rule, without its fill.
fn differential(look: &ConditionalLook) -> Result<DifferentialFormat, Refusal> {
    let color = |[red, green, blue]: [u8; 3]| StyleColor {
        rgb: Some(format!("FF{red:02X}{green:02X}{blue:02X}")),
        ..Default::default()
    };
    let font = Font {
        color: look.font_rgb.map(color),
        bold: look.bold == Some(true),
        bold_off: look.bold == Some(false),
        italic: look.italic == Some(true),
        italic_off: look.italic == Some(false),
        underline: look.underline.then(|| "single".to_owned()),
        strike: look.strikethrough,
        ..Default::default()
    };
    let border = look.outline.map(|stroke| {
        if !matches!(
            stroke.line,
            BorderLine::Hair | BorderLine::Dotted | BorderLine::DashDotDot | BorderLine::DashDot
                | BorderLine::Dashed | BorderLine::Thin
        ) {
            return Err(invalid("A conditional format can draw thin border lines only"));
        }
        let edge = Some(BorderEdge {
            style: Some(stroke.line.name().into()),
            color: Some(match stroke.color {
                FormatColor::Automatic => StyleColor { auto: true, ..Default::default() },
                FormatColor::Rgb(rgb) => color(rgb),
            }),
        });
        Ok(Border { left: edge.clone(), right: edge.clone(), top: edge.clone(), bottom: edge, ..Default::default() })
    }).transpose()?;
    let number_format = look.number_format.clone().map(|code| {
        calc_host::FormatPatch { number_format: Some(code.clone()), ..Default::default() }
            .validate().map_err(invalid)?;
        // The edit gives the code its place in the workbook's list.
        Ok(NumberFormat { id: 0, code })
    }).transpose()?;
    Ok(DifferentialFormat {
        number_format,
        font: (font != Font::default()).then_some(font),
        border,
        ..Default::default()
    })
}

pub(crate) fn prepare(
    state: &State,
    sheet: Sheet,
    rule: &NewConditionalRule,
    revision: Revision,
) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let held = state.session(); let host = held.host();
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
    let (mut rank, mut percentage) = (0, false);
    // Where the relative references of the stored formula start.
    let origin = areas.first().map(|area| address::local_area(GridArea::cell(area.first())))
        .ok_or_else(|| invalid("Select cells to format"))?;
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
        ConditionalTest::Ranked { bottom, count, percent } => {
            (rank, percentage) = (*count, *percent);
            (if *bottom { "bottom10" } else { "top10" }, "", Vec::new())
        }
        ConditionalTest::Average { below, or_equal, deviations } => {
            rank = u32::from(*deviations);
            let bound = match (or_equal, deviations) {
                (true, 0) => "orEqual",
                (true, _) => return Err(invalid("Choose either the average itself or a number of standard deviations")),
                (false, 0) => "",
                (false, _) => "stdDev",
            };
            (if *below { "belowAverage" } else { "aboveAverage" }, bound, Vec::new())
        }
        ConditionalTest::Contains(text) if text.is_empty() => return Err(invalid("Enter the text to look for")),
        ConditionalTest::Contains(text) => {
            ("containsText", text.as_str(), vec![calc_formula_host::cf::contains_formula(text, &origin)])
        }
        ConditionalTest::Dates(period) => {
            ("timePeriod", period.name(), vec![calc_formula_host::cf::period_formula(period.name(), &origin)])
        }
        ConditionalTest::Repeated { unique } => {
            (if *unique { "uniqueValues" } else { "duplicateValues" }, "", Vec::new())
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
        rank,
        percent: percentage,
        format: Box::new(differential(&rule.look)?),
        stop: rule.stop_if_true,
    };
    Ok((prepare_change(state, sheet, revision, None, change)?, areas))
}

pub(crate) fn arrange(
    state: &State,
    sheet: Sheet,
    order: &[u32],
    revision: Revision,
) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let held = state.session(); let host = held.host();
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
    Ok((prepare_change(state, sheet, revision, None, change)?, areas))
}

pub(crate) fn edit(
    state: &State,
    sheet: Sheet,
    edit: &ConditionalRuleEdit,
    revision: Revision,
) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let held = state.session(); let host = held.host();
    let sheet = query::checked_sheet(host, sheet)?;
    let index = edit.source_index as usize;
    let source = host
        .model()
        .definitions()
        .conditional_rules(sheet)
        .get(index)
        .ok_or_else(|| invalid("Select a current conditional rule"))?;
    let mut areas = source.areas.clone();
    let change = ConditionalChange::Update {
        applies: edit.applies_to.clone(),
        formulas: edit.formulas.clone(),
        stop: edit.stop_if_true,
    };
    let edits = prepare_change(state, sheet, revision, Some(edit.source_index), change)?;
    for edit in &edits {
        if let CellEdit::ConditionalRules { rules, .. } = edit
            && let Some(updated) = rules.get(index)
        {
            areas.extend(updated.areas.iter().copied());
        }
    }
    Ok((edits, areas))
}

fn prepare_change(
    state: &State,
    sheet: SheetId,
    revision: Revision,
    index: Option<u32>,
    change: ConditionalChange,
) -> Result<Vec<CellEdit>, Refusal> {
    let command = WorkbookCommand::Conditional {
        sheet,
        revision: revision.0,
        index,
        change,
    };
    state
        .session()
        .prepare_workbook_command(command)
        .map_err(batch::refusal)
}
