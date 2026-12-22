//! Conditional Formatting reads and prepares changes on the workbook's authored rules.

use crate::{State, batch, grid_area, invalid, query};
use calc_doc_model::{Border, BorderEdge, DifferentialFormat, Font, NumberFormat, StyleColor};
use calc_host::{
    CellEdit, ConditionalChange, HostState, LookUnderline, VisualRule, VisualThreshold, WorkbookCommand, conditional_rule,
    value::{GridArea, SheetId},
};
use calc_skin::{
    BarFill, BorderLine, ConditionalComparison, ConditionalLook, ConditionalRuleEdit, ConditionalRuleFormat,
    ConditionalRuleSummary, ConditionalTest, EdgeStroke, FormatColor, NewConditionalRule, Refusal, Revision, ScaleValue, UnderlineStyle,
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
            format: conditional_rule(source).ok().and_then(|rule| rule.dxf)
                .and_then(|id| host.styles().differential_formats.get(id as usize))
                .map(|format| shown_format(host, format)).unwrap_or_default(),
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

/// The lines Excel offers for a conditional format.
fn thin(line: BorderLine) -> bool {
    matches!(
        line,
        BorderLine::Hair | BorderLine::Dotted | BorderLine::DashDotDot | BorderLine::DashDot
            | BorderLine::Dashed | BorderLine::Thin
    )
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
        underline: match look.underline {
            None => None,
            Some(UnderlineStyle::None) => Some("none".into()),
            Some(UnderlineStyle::Single) => Some("single".into()),
            Some(UnderlineStyle::Double) => Some("double".into()),
            Some(_) => return Err(invalid("A conditional format has no accounting underline")),
        },
        strike: look.strikethrough,
        ..Default::default()
    };
    let border = look.outline.map(|stroke| {
        if !thin(stroke.line) {
            return Err(invalid("A conditional format can draw thin border lines only"));
        }
        let edge = Some(BorderEdge {
            style: Some(stroke.line.name().into()),
            color: Some(match stroke.color {
                FormatColor::Automatic => StyleColor { auto: true, ..Default::default() },
                FormatColor::Rgb(rgb) => color(rgb),
                FormatColor::Theme { index, tint } => crate::palette::style_color(&calc_skin::PaletteColor::Theme { index, tint })?,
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

/// The rule types that format all cells by their values, which take no other format.
fn visual(test: &ConditionalTest) -> Option<VisualRule> {
    let at = |value: ScaleValue| match value {
        ScaleValue::Automatic => VisualThreshold::Automatic,
        ScaleValue::Lowest => VisualThreshold::Lowest,
        ScaleValue::Highest => VisualThreshold::Highest,
        ScaleValue::Number(value) => VisualThreshold::Number(value.to_string()),
        ScaleValue::Percent(value) => VisualThreshold::Percent(value.to_string()),
        ScaleValue::Percentile(value) => VisualThreshold::Percentile(value.to_string()),
    };
    Some(match test {
        ConditionalTest::ColorScale { points } => {
            VisualRule::ColorScale(points.iter().map(|(value, rgb)| (at(*value), *rgb)).collect())
        }
        ConditionalTest::DataBar { low, high, rgb, bar_only, fill } => {
            let fill = fill.map(|fill| match fill {
                BarFill::Gradient => calc_host::BarFill::Gradient,
                BarFill::Solid => calc_host::BarFill::Solid,
            });
            VisualRule::DataBar { low: at(*low), high: at(*high), rgb: *rgb, show_value: !bar_only, fill }
        }
        ConditionalTest::IconSet { set, reverse, icon_only } => {
            VisualRule::IconSet { name: set.clone(), reverse: *reverse, show_value: !icon_only }
        }
        _ => return None,
    })
}

/// What the dialog shows of a rule's stored format.
fn shown_format(host: &HostState, format: &DifferentialFormat) -> ConditionalRuleFormat {
    let rgb = |color: &StyleColor| query::rgb_channels(&host.resolved_style_color(color)?);
    let font = format.font.clone().unwrap_or_default();
    let flag = |on: bool, off: bool| if on { Some(true) } else { off.then_some(false) };
    let outline = format.border.as_ref().and_then(|border| {
        let edge = border.left.as_ref()?;
        if [&border.right, &border.top, &border.bottom].into_iter().any(|other| other.as_ref() != Some(edge)) {
            return None;
        }
        Some(EdgeStroke {
            line: BorderLine::named(edge.style.as_deref()?).filter(|line| thin(*line))?,
            color: edge.color.as_ref().filter(|color| !color.auto).and_then(rgb)
                .map_or(FormatColor::Automatic, FormatColor::Rgb),
        })
    });
    ConditionalRuleFormat {
        fill_rgb: format.fill.as_ref().and_then(|fill| fill.bg_color.as_ref()).and_then(rgb)
            .map(|[red, green, blue]| format!("{red:02X}{green:02X}{blue:02X}")),
        look: ConditionalLook {
            font_rgb: font.color.as_ref().and_then(rgb),
            bold: flag(font.bold, font.bold_off),
            italic: flag(font.italic, font.italic_off),
            underline: font.underline.as_deref().map(|name| match LookUnderline::named(name) {
                LookUnderline::None => UnderlineStyle::None,
                LookUnderline::Single => UnderlineStyle::Single,
                LookUnderline::Double => UnderlineStyle::Double,
            }),
            strikethrough: font.strike,
            number_format: format.number_format.as_ref().map(|format| format.code.clone()),
            outline,
        },
    }
}

/// `stored` with the parts that `wanted` changes. The others keep their theme colors and separate lines.
fn edited_format(
    host: &HostState,
    stored: &DifferentialFormat,
    wanted: &ConditionalRuleFormat,
) -> Result<DifferentialFormat, Refusal> {
    let shown = shown_format(host, stored);
    let given = differential(&wanted.look)?;
    let mut format = stored.clone();
    let (mut font, new) = (stored.font.clone().unwrap_or_default(), given.font.unwrap_or_default());
    let (old, look) = (&shown.look, &wanted.look);
    if look.font_rgb != old.font_rgb {
        font.color = new.color;
    }
    // The dialog has one list for both, so a file that states only one of them reads as the other being off.
    let style = |look: &ConditionalLook| (look.bold.is_some() || look.italic.is_some())
        .then_some((look.bold == Some(true), look.italic == Some(true)));
    if style(look) != style(old) {
        (font.bold, font.bold_off) = (new.bold, new.bold_off);
        (font.italic, font.italic_off) = (new.italic, new.italic_off);
    }
    if look.underline != old.underline {
        font.underline = new.underline;
    }
    font.strike = look.strikethrough;
    format.font = (font != Font::default()).then_some(font);
    if look.number_format != old.number_format {
        format.number_format = given.number_format;
    }
    if look.outline != old.outline {
        format.border = given.border;
    }
    if wanted.fill_rgb != shown.fill_rgb {
        format.fill = wanted.fill_rgb.as_deref().map(calc_host::conditional_fill).transpose().map_err(invalid)?.flatten();
    }
    Ok(format)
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
    let applies = areas
        .iter()
        .copied()
        .map(address::local_area)
        .collect::<Vec<_>>()
        .join(" ");
    let first = |change| ConditionalChange::First(Box::new(change));
    if let Some(rule) = visual(&rule.test) {
        let change = first(ConditionalChange::Visual { applies, rule });
        return Ok((prepare_change(state, sheet, revision, None, change)?, areas));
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
        ConditionalTest::ColorScale { .. } | ConditionalTest::DataBar { .. } | ConditionalTest::IconSet { .. } => {
            unreachable!("a visual rule")
        }
    };
    let change = first(ConditionalChange::Condition {
        kind: kind.into(),
        applies,
        color: rule.fill_rgb.clone().unwrap_or_default(),
        formulas,
        operator: operator.into(),
        rank,
        percent: percentage,
        format: Box::new(differential(&rule.look)?),
        stop: rule.stop_if_true,
    });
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
        format: edit.format.as_deref().map(|wanted| {
            let stored = conditional_rule(source).ok().and_then(|rule| rule.dxf)
                .and_then(|id| host.styles().differential_formats.get(id as usize)).cloned().unwrap_or_default();
            edited_format(host, &stored, wanted).map(Box::new)
        }).transpose()?,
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
