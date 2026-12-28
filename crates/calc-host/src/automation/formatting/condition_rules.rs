//! The conditional formats beside formulas and comparisons (dc-jiaqa): top and bottom, averages, unique values, text,
//! color scales, data bars and icon sets, each with the class and members Excel gives it.
use super::super::report::report;
use super::conditions::{applies_text, condition_index, refused, rule_at, text_of};
use super::interior::{color_bgr, color_index};
use super::*;
use crate::ConditionalChange;
use calc_doc::{BarAxis, BarExtension, BarRule, ConditionalRule, Threshold, VisualRule, VisualThreshold};
use calc_doc_model::StyleColor;
use calc_object_model::{BookPart, ReportItem, VisualPart};

const OWNER: &str = "dc-jiaqa";

/// A choice that an enumeration does not have.
fn no_choice() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

/// The icons of each set from the lowest value to the highest, as XlIcon numbers them.
const ICONS: [&[i32]; 20] = [
    &[3, 2, 1], &[6, 5, 4], &[9, 8, 7], &[12, 11, 10], &[16, 15, 14], &[18, 17, 10], &[21, 20, 19], &[24, 23, 22],
    &[3, 26, 25, 1], &[6, 28, 27, 4], &[32, 31, 30, 29], &[38, 39, 40, 41], &[13, 12, 11, 10], &[3, 26, 2, 25, 1],
    &[6, 28, 5, 27, 4], &[37, 38, 39, 40, 41], &[36, 35, 34, 33, 32], &[44, 43, 42], &[47, 46, 45], &[52, 51, 50, 49, 48],
];

/// `xlIconNoCellIcon`.
const NO_CELL_ICON: i64 = -1;

/// The icons of the set a file calls `name`, as XlIcon numbers.
fn icons_named(name: &str) -> Option<&'static [i32]> {
    ICON_SETS.iter().position(|set| *set == name).map(|set| ICONS[set])
}

/// The XlIcon number of the icon a rule shows from its threshold `at`: the set's own, or the one `chosen` for it.
fn icon_number(name: &str, reverse: bool, chosen: &[(String, u8)], at: usize) -> Option<i32> {
    if let Some((set, own)) = chosen.get(at) {
        return if set == calc_doc::NO_ICON { Some(NO_CELL_ICON as i32) } else { icons_named(set)?.get(usize::from(*own)).copied() };
    }
    let own = icons_named(name)?;
    own.get(if reverse { own.len().checked_sub(at + 1)? } else { at }).copied()
}

/// Stands for the set of a rule whose icons were chosen one by one.
const CHOSEN_ICONS: u8 = 0;

/// The class of a rule of that kind.
pub(super) fn class_of(kind: &str) -> &'static str {
    match kind {
        "top10" => "Top10",
        "aboveAverage" => "AboveAverage",
        "duplicateValues" | "uniqueValues" => "UniqueValues",
        "colorScale" => "ColorScale",
        "dataBar" => "Databar",
        "iconSet" => "IconSetCondition",
        _ => "FormatCondition",
    }
}

/// The icon sets in the order of XlIconSet from 1, with the names a file has.
pub(in crate::automation) const ICON_SETS: [&str; 20] = [
    "3Arrows", "3ArrowsGray", "3Flags", "3TrafficLights1", "3TrafficLights2", "3Signs", "3Symbols", "3Symbols2", "4Arrows",
    "4ArrowsGray", "4RedToBlack", "4Rating", "4TrafficLights", "5Arrows", "5ArrowsGray", "5Rating", "5Quarters", "3Stars",
    "3Triangles", "5Boxes",
];

/// A rule on a cell's text, blanks or errors: its kind, the text and the formula over the first cell `at`.
/// A `text` that begins with an equals sign names the cell that holds the words.
pub(super) fn text_rule(kind: i32, at: &str, text: &AutoValue, how: &AutoValue) -> Result<(&'static str, String, String), AutoError> {
    Ok(match kind {
        10 => ("containsBlanks", String::new(), format!("LEN(TRIM({at}))=0")),
        13 => ("notContainsBlanks", String::new(), format!("LEN(TRIM({at}))>0")),
        16 => ("containsErrors", String::new(), format!("ISERROR({at})")),
        17 => ("notContainsErrors", String::new(), format!("NOT(ISERROR({at}))")),
        _ => {
            let text = text_of(text)?.unwrap_or_default();
            let (text, sought) = match text.strip_prefix('=') {
                Some(formula) => (String::new(), formula.to_owned()),
                None => (text.clone(), format!("\"{}\"", text.replace('"', "\"\""))),
            };
            // XlContainsOperator.
            let operator = if how.is_missing() { 0 } else { geometry::integer(how).map_err(|_| refused())? };
            let (kind, formula) = match operator {
                0 => ("containsText", format!("NOT(ISERROR(SEARCH({sought},{at})))")),
                1 => ("notContainsText", format!("ISERROR(SEARCH({sought},{at}))")),
                2 => ("beginsWith", format!("LEFT({at},LEN({sought}))={sought}")),
                3 => ("endsWith", format!("RIGHT({at},LEN({sought}))={sought}")),
                _ => return Err(refused()),
            };
            (kind, text, formula)
        }
    })
}

/// The formula in which a text rule over the first cell `at` holds the words it looks for.
fn sought_words(formula: &str, at: &str) -> Option<String> {
    let of = |start: &str, end: &str| {
        let from = formula.find(start)? + start.len();
        let to = formula[from..].rfind(end)? + from;
        Some(formula[from..to].to_owned())
    };
    of("SEARCH(", &format!(",{at})")).or_else(|| of(",LEN(", "))="))
}

/// The first cell of a rule, as its formulas name it.
fn first_cell(areas: &[calc_doc_model::value::GridArea]) -> Result<String, AutoError> {
    let cell = applies_text(areas.get(..1).ok_or_else(refused)?);
    Ok(cell.split(':').next().unwrap_or_default().replace('$', ""))
}

/// A rule that tests each cell, without a format of its own.
pub(super) fn new_condition(kind: &str, applies: String, formulas: Vec<String>, operator: String) -> ConditionalChange {
    ConditionalChange::Condition {
        kind: kind.into(),
        applies,
        color: String::new(),
        formulas,
        operator,
        rank: 10,
        percent: false,
        stop: false,
        format: Box::default(),
    }
}

/// XlTimePeriods, with the names a file has.
const PERIODS: [&str; 10] =
    ["today", "yesterday", "last7Days", "thisWeek", "lastWeek", "lastMonth", "tomorrow", "nextWeek", "nextMonth", "thisMonth"];

/// A rule on the dates of a period, as [`text_rule`].
pub(super) fn period_rule(period: &AutoValue, at: &str) -> Result<(&'static str, String, String), AutoError> {
    let period = usize::try_from(geometry::integer(period).map_err(|_| refused())?).ok().and_then(|at| PERIODS.get(at)).ok_or_else(no_choice)?;
    Ok(("timePeriod", (*period).to_owned(), calc_doc::period_formula(period, at)))
}

fn style_rgb([red, green, blue]: [u8; 3]) -> StyleColor {
    StyleColor { rgb: Some(format!("FF{red:02X}{green:02X}{blue:02X}")), ..StyleColor::default() }
}

fn rgb_of(color: i32) -> [u8; 3] {
    [color as u8, (color >> 8) as u8, (color >> 16) as u8]
}

/// XlConditionValueTypes with its value.
fn threshold(kind: i64, value: &str) -> Result<VisualThreshold, AutoError> {
    let value = value.strip_prefix('=').unwrap_or(value);
    Ok(match kind {
        0 => VisualThreshold::Number(value.into()),
        1 => VisualThreshold::Lowest,
        2 => VisualThreshold::Highest,
        3 => VisualThreshold::Percent(value.into()),
        5 => VisualThreshold::Percentile(value.into()),
        6 | 7 => VisualThreshold::Automatic,
        4 => VisualThreshold::Formula(value.into()),
        _ => return Err(no_choice()),
    })
}

/// The value of an end of a scale, bar or icon set that is not a formula and not a number: a text.
fn as_formula(session: &HostSession, sheet: SheetId, value: &str) -> Result<String, AutoError> {
    let Some(formula) = value.strip_prefix('=') else {
        return Ok(if value.parse::<f64>().is_ok() { value.to_owned() } else { format!("\"{}\"", value.replace('"', "\"\"")) });
    };
    // Only references that stay the same for every cell.
    let corner = |at| CellKey::new(sheet, at, at).map_err(|_| refused());
    if copied(session, formula, corner(1)?, corner(2)?)? == formula { Ok(formula.to_owned()) } else { Err(refused()) }
}

/// The formula as a copy of it from one cell to another has it.
fn copied(session: &HostSession, formula: &str, from: CellKey, to: CellKey) -> Result<String, AutoError> {
    let held = crate::FormulaText::new(crate::value::ExcelText::from_utf16_code_units(formula.encode_utf16().collect())).map_err(|_| refused())?;
    let moved = calc_engine::relocate_formula(session.host().model(), &held, from, to).ok_or_else(refused)?;
    Ok(moved.text().to_string_lossy().trim_start_matches('=').to_owned())
}

fn threshold_kind(held: &Threshold, automatic: Option<i32>) -> i32 {
    automatic.unwrap_or(match held.kind.as_str() {
        "num" => 0,
        "min" => 1,
        "max" => 2,
        "percent" => 3,
        "formula" => 4,
        "percentile" => 5,
        "autoMin" => 6,
        "autoMax" => 7,
        _ => -1,
    })
}

fn threshold_value(held: &Threshold) -> AutoValue {
    match held.value.as_deref() {
        // The lowest and the highest value answer 0 (Excel 16.0.20625).
        None if matches!(held.kind.as_str(), "min" | "max") => AutoValue::R8(0.0),
        None => AutoValue::Empty,
        Some(text) => text.parse().map_or_else(|_| AutoValue::text(&format!("={text}")), AutoValue::R8),
    }
}

/// The threshold a rule holds, as the rule is written again.
fn held_threshold(held: &Threshold) -> Result<VisualThreshold, AutoError> {
    let value = held.value.as_deref().unwrap_or("0");
    threshold(i64::from(threshold_kind(held, None)), value)
}

/// What a color scale, data bar or icon set is, as it is written again after a change.
#[derive(Clone)]
enum Visual {
    Scale(Vec<(VisualThreshold, StyleColor)>),
    Bar(Box<BarRule>),
    Icons { name: String, reverse: bool, show_value: bool, thresholds: Vec<(VisualThreshold, bool)>, icons: Vec<(String, u8)> },
}

impl Visual {
    fn of(rule: &ConditionalRule) -> Result<Self, AutoError> {
        if let Some(scale) = &rule.color_scale {
            return scale.thresholds.iter().zip(&scale.colors).map(|(at, color)| Ok((held_threshold(at)?, color.clone())))
                .collect::<Result<_, AutoError>>().map(Self::Scale);
        }
        if let Some(bar) = &rule.data_bar {
            let [low, high] = bar.thresholds.as_slice() else { return Err(refused()) };
            let (first, last) = bar.extension.as_ref().map_or((false, false), |held| held.automatic);
            let end = |automatic, at| if automatic { Ok(VisualThreshold::Automatic) } else { held_threshold(at) };
            return Ok(Self::Bar(Box::new(BarRule {
                low: end(first, low)?,
                high: end(last, high)?,
                color: bar.color.clone(),
                show_value: bar.show_value,
                lengths: (bar.min_length, bar.max_length),
                gradient: bar.gradient,
                extension: bar.extension.clone(),
            })));
        }
        let icons = rule.icon_set.as_ref().ok_or_else(refused)?;
        Ok(Self::Icons {
            name: icons.name.clone(),
            reverse: icons.reverse,
            show_value: icons.show_value,
            icons: icons.icons.clone(),
            thresholds: icons.thresholds.iter().map(|at| Ok((held_threshold(at)?, at.gte))).collect::<Result<_, AutoError>>()?,
        })
    }

    fn rule(self) -> VisualRule {
        match self {
            Self::Scale(points) => VisualRule::ColorScaleAt(points),
            Self::Bar(look) => VisualRule::DataBarAt(look),
            Self::Icons { name, reverse, show_value, thresholds, icons } => VisualRule::IconSetAt { name, reverse, show_value, thresholds, icons },
        }
    }
}

/// What only a data bar of Excel 2010 has. A bar of Excel 2007 becomes one that looks the same.
fn extended(look: &mut BarRule) -> &mut BarExtension {
    look.extension.get_or_insert_with(|| BarExtension {
        automatic: (false, false),
        axis: BarAxis::None,
        axis_color: None,
        negative: None,
        border: None,
        hidden_border: None,
        negative_border: None,
        right_to_left: false,
        left_to_right: false,
    })
}

/// The color of `part` of the rule, if it has one.
fn part_color(visual: &Visual, part: VisualPart) -> Option<&StyleColor> {
    match (visual, part) {
        (Visual::Scale(points), VisualPart::Color(at)) => points.get(usize::from(at)).map(|(_, color)| color),
        (Visual::Bar(look), VisualPart::BarColor) => Some(&look.color),
        (Visual::Bar(look), part) => {
            let held = look.extension.as_ref();
            let line = held.and_then(|held| held.border.as_ref().or(held.hidden_border.as_ref()));
            match part {
                VisualPart::BorderColor => line,
                VisualPart::AxisColor => held?.axis_color.as_ref(),
                VisualPart::NegativeColor => held.and_then(|held| held.negative.as_ref()).or(Some(&look.color)),
                VisualPart::NegativeBorder => held.and_then(|held| held.negative_border.as_ref()).or(line),
                _ => None,
            }
        }
        _ => None,
    }
}

fn set_part_color(visual: &mut Visual, part: VisualPart, color: StyleColor) -> Result<(), AutoError> {
    match (visual, part) {
        (Visual::Scale(points), VisualPart::Color(at)) => points.get_mut(usize::from(at)).ok_or_else(refused)?.1 = color,
        (Visual::Bar(look), VisualPart::BarColor) => look.color = color,
        (Visual::Bar(look), part) => {
            let held = extended(look);
            *match part {
                // The color of a line does not draw it.
                VisualPart::BorderColor if held.border.is_none() => &mut held.hidden_border,
                VisualPart::BorderColor => &mut held.border,
                VisualPart::AxisColor => &mut held.axis_color,
                // While the bars below zero look like the others, they take no color.
                VisualPart::NegativeColor if held.negative.is_some() => &mut held.negative,
                VisualPart::NegativeBorder if held.negative_border.is_some() => &mut held.negative_border,
                _ => return Err(refused()),
            } = Some(color);
        }
        _ => return Err(refused()),
    }
    Ok(())
}

impl WorkbookAutomation {
    pub(super) fn register_condition_rules(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        Self::register_shared_rule_members(handlers);
        for member in ["AddTop10", "AddAboveAverage", "AddUniqueValues", "AddColorScale", "AddDatabar", "AddIconSetCondition"] {
            handlers.on("FormatConditions", member, Method, |m, t, c| m.conditions_add_rule(t, c, &c.member.name, &c.args));
        }
        for (class, members) in [
            ("Top10", &["TopBottom", "Rank", "Percent"][..]),
            ("AboveAverage", &["AboveBelow", "NumStdDev"]),
            ("UniqueValues", &["DupeUnique"]),
            ("Databar", &["ShowValue", "Direction"]),
            ("IconSetCondition", &["ReverseOrder", "ShowIconOnly", "IconSet"]),
            ("Databar", &["PercentMin", "PercentMax"]),
            ("FormatCondition", &["Text", "TextOperator", "DateOperator"]),
        ] {
            for member in members {
                handlers.on(class, member, Get, Self::rule_part);
                handlers.on(class, member, Put, Self::put_rule_part);
            }
        }
        for (class, member, part, made) in [
            ("ColorScale", "ColorScaleCriteria", VisualPart::Criteria, "ColorScaleCriteria"),
            ("IconSetCondition", "IconCriteria", VisualPart::Criteria, "IconCriteria"),
            ("Databar", "BarColor", VisualPart::BarColor, "FormatColor"),
            ("Databar", "MinPoint", VisualPart::BarPoint(false), "ConditionValue"),
            ("Databar", "MaxPoint", VisualPart::BarPoint(true), "ConditionValue"),
        ] {
            let _ = (part, made);
            handlers.on(class, member, Get, |m, t, c| {
                format_arity(c, 0)?;
                let (part, class) = match c.member.name.as_str() {
                    "ColorScaleCriteria" => (VisualPart::Criteria, "ColorScaleCriteria"),
                    "IconCriteria" => (VisualPart::Criteria, "IconCriteria"),
                    "BarColor" => (VisualPart::BarColor, "FormatColor"),
                    "MinPoint" => (VisualPart::BarPoint(false), "ConditionValue"),
                    _ => (VisualPart::BarPoint(true), "ConditionValue"),
                };
                m.visual_part(t, part, class)
            });
        }
        // How the bar is drawn. A new bar is one of Excel 2007: a gradient without a line or an axis.
        for (class, member) in [
            ("Databar", "BarFillType"), ("Databar", "AxisPosition"), ("DataBarBorder", "Type"),
            ("NegativeBarFormat", "ColorType"), ("NegativeBarFormat", "BorderColorType"),
        ] {
            handlers.on(class, member, Put, |m, t, c| {
                format_arity(c, 1)?;
                let choice = geometry::integer(c.arg(0)).map_err(|_| refused())?;
                m.change_visual(t, |visual| {
                    let Visual::Bar(look) = visual else { return Err(refused()) };
                    let own = look.color.clone();
                    let black = || style_rgb([0, 0, 0]);
                    match (c.member.name.as_str(), choice) {
                        ("BarFillType", 0 | 1) => {
                            extended(look);
                            look.gradient = choice == 1;
                        }
                        ("AxisPosition", 0..=2) => {
                            let held = extended(look);
                            held.axis = [BarAxis::Automatic, BarAxis::Middle, BarAxis::None][choice as usize];
                            if choice < 2 {
                                held.axis_color.get_or_insert_with(|| style_rgb([0, 0, 0]));
                            }
                        }
                        ("Type", 0) => {
                            let held = extended(look);
                            held.hidden_border = held.border.take().or(held.hidden_border.take());
                            held.negative_border = None;
                        }
                        ("Type", 1) => {
                            let held = extended(look);
                            let line = held.hidden_border.take().unwrap_or_else(black);
                            held.border.get_or_insert(line);
                        }
                        ("ColorType", 1) => extended(look).negative = None,
                        ("ColorType", 0) => {
                            let held = extended(look);
                            held.negative.get_or_insert(own);
                        }
                        ("BorderColorType", 1) => extended(look).negative_border = None,
                        ("BorderColorType", 0) => {
                            let held = extended(look);
                            let line = held.border.clone().or(held.hidden_border.clone()).unwrap_or_else(black);
                            held.negative_border.get_or_insert(line);
                        }
                        _ => return Err(no_choice()),
                    }
                    Ok(())
                })
            });
            handlers.on(class, member, Get, |m, t, c| {
                format_arity(c, 0)?;
                let index = condition_index(t)?;
                let bar = m.read_host(t, |session, sheet, _| Ok(rule_at(session, sheet, index)?.1))?.data_bar.ok_or_else(refused)?;
                let extension = bar.extension.as_ref();
                Ok(AutoValue::I4(match c.member.name.as_str() {
                    // xlDataBarFillSolid 0, xlDataBarFillGradient 1.
                    "BarFillType" => i32::from(bar.gradient),
                    // xlDataBarColor 0, xlDataBarSameAsPositive 1.
                    "ColorType" => i32::from(extension.is_none_or(|held| held.negative.is_none())),
                    "BorderColorType" => i32::from(extension.is_none_or(|held| held.negative_border.is_none())),
                    // xlDataBarAxisAutomatic 0, xlDataBarAxisMidpoint 1, xlDataBarAxisNone 2.
                    "AxisPosition" => extension.map_or(2, |held| match held.axis {
                        calc_doc::BarAxis::Automatic => 0,
                        calc_doc::BarAxis::Middle => 1,
                        calc_doc::BarAxis::None => 2,
                    }),
                    // xlDataBarBorderNone 0, xlDataBarBorderSolid 1.
                    _ => i32::from(extension.is_some_and(|held| held.border.is_some())),
                }))
            });
        }
        handlers.on("Databar", "BarBorder", Get, |m, t, c| {
            format_arity(c, 0)?;
            m.visual_part(t, VisualPart::BarBorder, "DataBarBorder")
        });
        for (class, member) in [
            ("DataBarBorder", "Color"), ("Databar", "AxisColor"), ("Databar", "NegativeBarFormat"),
            ("NegativeBarFormat", "Color"), ("NegativeBarFormat", "BorderColor"),
        ] {
            handlers.on(class, member, Get, |m, t, c| {
                format_arity(c, 0)?;
                let part = match (Self::report_key(t)?.2, c.member.name.as_str()) {
                    (ReportItem::ConditionVisual(_, VisualPart::Negative), "Color") => VisualPart::NegativeColor,
                    (_, "Color") => VisualPart::BorderColor,
                    (_, "AxisColor") => VisualPart::AxisColor,
                    (_, "BorderColor") => VisualPart::NegativeBorder,
                    _ => return m.visual_part(t, VisualPart::Negative, "NegativeBarFormat"),
                };
                m.visual_part(t, part, "FormatColor")
            });
        }
        for class in ["ColorScaleCriteria", "IconCriteria"] {
            handlers.on(class, "Count", Get, |m, t, c| {
                format_arity(c, 0)?;
                Ok(AutoValue::I4(match m.visual(t)? {
                    Visual::Scale(points) => points.len(),
                    Visual::Icons { thresholds, .. } => thresholds.len(),
                    Visual::Bar(_) => 2,
                } as i32))
            });
            for member in ["Item", "_Default"] {
                handlers.on(class, member, Get, |m, t, c| {
                    format_arity(c, 1)?;
                    let index = geometry::integer(c.arg(0))?;
                    let (count, class) = match m.visual(t)? {
                        Visual::Scale(points) => (points.len(), "ColorScaleCriterion"),
                        Visual::Icons { thresholds, .. } => (thresholds.len(), "IconCriterion"),
                        Visual::Bar(_) => return Err(refused()),
                    };
                    if !(1..=count as i64).contains(&index) {
                        return Err(refused());
                    }
                    m.visual_part(t, VisualPart::Criterion(index as u8 - 1), class)
                });
            }
        }
        for class in ["ColorScaleCriterion", "IconCriterion"] {
            for member in ["Index", "Type", "Value"] {
                handlers.on(class, member, Get, Self::rule_criterion);
            }
            for member in ["Type", "Value"] {
                handlers.on(class, member, Put, Self::put_rule_criterion);
            }
        }
        handlers.on("IconCriterion", "Icon", Get, Self::rule_criterion);
        handlers.on("IconCriterion", "Icon", Put, Self::put_rule_icon);
        for class in ["Top10", "AboveAverage"] {
            // Only the rules of a PivotTable count by its groups.
            handlers.on(class, "CalcFor", Get, |_, _, c| format_arity(c, 0).map(|()| AutoValue::I4(0)));
            handlers.on(class, "CalcFor", Put, |_, _, _| Err(no_choice()));
        }
        for class in ["ColorScale", "Databar", "IconSetCondition"] {
            handlers.on(class, "Formula", Get, |m, t, c| {
                format_arity(c, 0)?;
                let index = condition_index(t)?;
                let source = m.read_host(t, |session, sheet, _| Ok(rule_at(session, sheet, index)?.0))?;
                source.formulas.first().map(|formula| AutoValue::text(&format!("={formula}"))).ok_or_else(refused)
            });
        }
        handlers.on("IconSetCondition", "PercentileValues", Get, |_, _, c| format_arity(c, 0).map(|()| AutoValue::Bool(false)));
        handlers.on("IconCriterion", "Operator", Get, Self::rule_criterion);
        handlers.on("IconCriterion", "Operator", Put, Self::put_rule_criterion);
        handlers.on("ColorScaleCriterion", "FormatColor", Get, |m, t, c| {
            format_arity(c, 0)?;
            let ReportItem::ConditionVisual(_, VisualPart::Criterion(at)) = Self::report_key(t)?.2 else { return Err(refused()) };
            m.visual_part(t, VisualPart::Color(at), "FormatColor")
        });
        for member in ["Type", "Value"] {
            handlers.on("ConditionValue", member, Get, Self::rule_criterion);
        }
        handlers.on("ConditionValue", "Modify", Method, |m, t, c| {
            let ReportItem::ConditionVisual(_, VisualPart::BarPoint(high)) = Self::report_key(t)?.2 else { return Err(refused()) };
            let kind = geometry::integer(c.arg(0))?;
            let point = threshold(kind, &m.as_formula(t, &text_of(c.arg(1))?.unwrap_or_else(|| "0".into()))?)?;
            // Each end has its own automatic value, and the lowest value is not the highest.
            if matches!((kind, high), (2 | 7, false) | (1 | 6, true)) {
                return Err(refused());
            }
            m.change_visual(t, |visual| {
                if let Visual::Bar(look) = visual {
                    if point == VisualThreshold::Automatic {
                        extended(look);
                    }
                    *if high { &mut look.high } else { &mut look.low } = point;
                }
                Ok(())
            })
        });
        for member in ["Color", "TintAndShade", "ThemeColor", "ColorIndex"] {
            handlers.on("FormatColor", member, Get, |m, t, c| {
                let ReportItem::ConditionVisual(index, part) = Self::report_key(t)?.2 else { return m.spark_paint(t, c) };
                format_arity(c, 0)?;
                m.read_host(t, |session, sheet, _| {
                    let visual = Visual::of(&rule_at(session, sheet, index)?.1)?;
                    let color = part_color(&visual, part);
                    Ok(match c.member.name.as_str() {
                        "Color" => AutoValue::I4(color_bgr(session.host(), color, 0)?),
                        "ColorIndex" => AutoValue::I4(if color.is_some() { color_index(session.host(), color)? } else { 1 }),
                        "TintAndShade" => AutoValue::R8(color.and_then(|color| color.tint.as_deref()?.trim().parse().ok()).unwrap_or(0.0)),
                        _ => AutoValue::I4(color.and_then(|color| color.theme.as_deref()?.trim().parse::<i32>().ok()).map_or(0, |at| at + 1)),
                    })
                })
            });
            handlers.on("FormatColor", member, Put, |m, t, c| {
                let ReportItem::ConditionVisual(_, part) = Self::report_key(t)?.2 else { return m.spark_paint(t, c) };
                format_arity(c, 1)?;
                let value = c.arg(0);
                m.change_visual(t, |visual| {
                    let mut color = StyleColor::default();
                    match c.member.name.as_str() {
                        "Color" => {
                            let rgb = integral_format_arg(c)?;
                            if !(0..=0x00FF_FFFF).contains(&rgb) {
                                return Err(refused());
                            }
                            color = style_rgb(rgb_of(rgb));
                        }
                        "TintAndShade" => {
                            let tint = tint_value(c).map_err(|_| no_choice())?;
                            // A part without a color of its own takes no tint.
                            let Some(held) = part_color(visual, part) else { return Ok(()) };
                            color = StyleColor { tint: (tint != 0.0).then(|| tint.to_string()), ..held.clone() };
                        }
                        "ColorIndex" => {
                            let index = geometry::integer(value).map_err(|_| refused())?;
                            if !(1..=56).contains(&index) {
                                return Err(AutoError::excel(9, "Subscript out of range"));
                            }
                            color.indexed = Some((index + 7).to_string());
                        }
                        _ => {
                            let index = geometry::integer(value).map_err(|_| refused())?;
                            if !(1..=12).contains(&index) {
                                return Err(AutoError::excel(9, "Subscript out of range"));
                            }
                            color.theme = Some((index - 1).to_string());
                        }
                    }
                    set_part_color(visual, part, color)
                })
            });
        }
        handlers.on("Workbook", "IconSets", Get, |m, t, c| {
            let ObjectKey::Workbook(workbook) = t.key else { return Err(geometry::type_mismatch()) };
            let sets = object("IconSets", ObjectKey::BookPart { workbook, part: BookPart::IconSets });
            match c.args.as_slice() {
                [] | [AutoValue::Missing] => Ok(AutoValue::Object(sets)),
                args => m.invoke_named(&sets, "Item", Get, args),
            }
        });
        for member in ["Item", "_Default"] {
            handlers.on("IconSets", member, Get, |_, t, c| {
                format_arity(c, 1)?;
                let ObjectKey::BookPart { workbook, .. } = t.key else { return Err(geometry::type_mismatch()) };
                let index = geometry::integer(c.arg(0))?;
                if !(1..=ICON_SETS.len() as i64).contains(&index) {
                    return Err(AutoError::excel(9, "Subscript out of range"));
                }
                Ok(AutoValue::Object(object("IconSet", ObjectKey::BookPart { workbook, part: BookPart::IconSet(index as u8) })))
            });
        }
        handlers.on("IconSets", "Count", Get, |_, _, c| format_arity(c, 0).map(|()| AutoValue::I4(ICON_SETS.len() as i32)));
        for member in ["ID", "Count"] {
            handlers.on("IconSet", member, Get, |_, t, c| {
                format_arity(c, 0)?;
                let ObjectKey::BookPart { part: BookPart::IconSet(id), .. } = t.key else { return Err(geometry::type_mismatch()) };
                Ok(AutoValue::I4(match (c.member.name.as_str(), id) {
                    // The icons of a rule that were chosen one by one: `xlCustomSet`.
                    ("ID", CHOSEN_ICONS) => -1,
                    ("ID", _) => i32::from(id),
                    (_, CHOSEN_ICONS) => return Err(refused()),
                    _ => icons_of(id) as i32,
                }))
            });
        }
        for member in ["Item", "_Default"] {
            handlers.on("IconSet", member, Get, |_, t, c| {
                format_arity(c, 1)?;
                let ObjectKey::BookPart { workbook, part: BookPart::IconSet(set) } = t.key else { return Err(geometry::type_mismatch()) };
                let index = geometry::integer(c.arg(0))?;
                if set == CHOSEN_ICONS {
                    return Err(refused());
                }
                if !(1..=icons_of(set) as i64).contains(&index) {
                    return Err(AutoError::excel(9, "Subscript out of range"));
                }
                Ok(AutoValue::Object(object("Icon", ObjectKey::BookPart { workbook, part: BookPart::Icon(set, index as u8) })))
            });
        }
        // Its place in the set, from one.
        handlers.on("Icon", "Index", Get, |_, t, c| {
            format_arity(c, 0)?;
            let ObjectKey::BookPart { part: BookPart::Icon(_, index), .. } = t.key else { return Err(geometry::type_mismatch()) };
            Ok(AutoValue::I4(i32::from(index)))
        });
    }

    /// `AddTop10`, `AddColorScale` and the others, with what Excel starts them with.
    pub(super) fn conditions_add_rule(&self, target: &ObjectRef, _: &Call<'_>, member: &str, args: &[AutoValue]) -> Reply {
        let condition = |kind: &str| {
            let kind = kind.to_owned();
            self.add_rule(target, move |applies| ConditionalChange::Condition {
                kind: kind.clone(),
                applies,
                color: String::new(),
                formulas: Vec::new(),
                operator: String::new(),
                rank: 10,
                percent: false,
                stop: false,
                format: Box::default(),
            })
        };
        let visual = |rule: VisualRule| self.add_rule(target, move |applies| ConditionalChange::Visual { applies, rule: rule.clone() });
        // The colors a recorded macro shows for a new rule.
        let percentile = VisualThreshold::Percentile("50".into());
        match member {
            "AddTop10" => condition("top10"),
            "AddAboveAverage" => condition("aboveAverage"),
            "AddUniqueValues" => condition("uniqueValues"),
            "AddColorScale" => match geometry::integer(args.first().unwrap_or(&AutoValue::Missing))? {
                2 => visual(VisualRule::ColorScale(vec![(VisualThreshold::Lowest, rgb_of(2_650_623)), (VisualThreshold::Highest, rgb_of(10_285_055))])),
                3 => visual(VisualRule::ColorScale(vec![
                    (VisualThreshold::Lowest, rgb_of(7_039_480)),
                    (percentile, rgb_of(8_711_167)),
                    (VisualThreshold::Highest, rgb_of(8_109_667)),
                ])),
                _ => Err(refused()),
            },
            "AddDatabar" => visual(VisualRule::DataBar {
                low: VisualThreshold::Lowest,
                high: VisualThreshold::Highest,
                rgb: rgb_of(13_012_579),
                show_value: true,
                fill: None,
            }),
            _ => visual(VisualRule::IconSet { name: "3TrafficLights1".into(), reverse: false, show_value: true }),
        }
    }

    fn visual_part(&self, target: &ObjectRef, part: VisualPart, class: &str) -> Reply {
        let index = condition_index(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        self.read_host(target, |session, sheet, _| rule_at(session, sheet, index).map(drop))?;
        Ok(report(workbook, sheet, class, ReportItem::ConditionVisual(index, part)))
    }

    /// What an end of a scale, bar or icon set takes: a number, a text or a formula with fixed references.
    fn as_formula(&self, target: &ObjectRef, value: &str) -> Result<String, AutoError> {
        self.read_host(target, |session, sheet, _| as_formula(session, sheet, value))
    }

    fn visual(&self, target: &ObjectRef) -> Result<Visual, AutoError> {
        let index = condition_index(target)?;
        self.read_host(target, |session, sheet, _| Visual::of(&rule_at(session, sheet, index)?.1))
    }

    fn change_visual(&self, target: &ObjectRef, change: impl FnOnce(&mut Visual) -> Result<(), AutoError>) -> Reply {
        let mut visual = self.visual(target)?;
        change(&mut visual)?;
        self.replace_rule(target, |applies| ConditionalChange::Visual { applies, rule: visual.clone().rule() })
    }

    fn replace_rule(&self, target: &ObjectRef, change: impl Fn(String) -> ConditionalChange) -> Reply {
        let index = condition_index(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let areas = self.read_host(target, |session, sheet, _| Ok(rule_at(session, sheet, index)?.0.areas))?;
        self.rule_change(sheet, index, ConditionalChange::Replace(Box::new(change(applies_text(&areas)))))
    }

    fn rule_part(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let index = condition_index(target)?;
        let rule = self.read_host(target, |session, sheet, _| Ok(rule_at(session, sheet, index)?.1))?;
        let icons = |read: &dyn Fn(&calc_doc::IconSet) -> AutoValue| rule.icon_set.as_ref().map(read).ok_or_else(refused);
        Ok(match call.member.name.as_str() {
            "TopBottom" => AutoValue::I4(i32::from(!rule.bottom)),
            "Rank" => AutoValue::I4(rule.rank.unwrap_or(10) as i32),
            "Percent" => AutoValue::Bool(rule.percent),
            "AboveBelow" => AutoValue::I4(match (rule.std_dev, rule.equal_average, rule.above_average) {
                (Some(_), _, above) => if above { 4 } else { 5 },
                (None, true, above) => if above { 2 } else { 3 },
                (None, false, above) => i32::from(!above),
            }),
            "NumStdDev" => AutoValue::I4(rule.std_dev.unwrap_or(1) as i32),
            "DupeUnique" => AutoValue::I4(i32::from(rule.kind == "duplicateValues")),
            "ShowValue" => AutoValue::Bool(rule.data_bar.as_ref().is_none_or(|bar| bar.show_value)),
            // XlReadingOrder: xlContext, xlLTR, xlRTL.
            "Direction" => AutoValue::I4(match rule.data_bar.as_ref().and_then(|bar| bar.extension.as_ref()) {
                Some(held) if held.right_to_left => -5004,
                Some(held) if held.left_to_right => -5003,
                _ => -5002,
            }),
            "PercentMin" | "PercentMax" => {
                let bar = rule.data_bar.as_ref().ok_or_else(refused)?;
                AutoValue::I4(if call.member.name == "PercentMin" { bar.min_length } else { bar.max_length } as i32)
            }
            "DateOperator" => {
                let period = rule.time_period.as_deref().and_then(|held| PERIODS.iter().position(|name| *name == held));
                AutoValue::I4(period.ok_or_else(if rule.time_period.is_none() && rule.text.is_some() { no_choice } else { refused })? as i32)
            }
            "ReverseOrder" => icons(&|icons| AutoValue::Bool(icons.reverse))?,
            "ShowIconOnly" => icons(&|icons| AutoValue::Bool(!icons.show_value))?,
            "IconSet" => {
                let (workbook, _, _) = Self::report_key(target)?;
                let set = rule.icon_set.as_ref().ok_or_else(refused)?;
                let id = match set.icons.is_empty() {
                    true => ICON_SETS.iter().position(|held| *held == set.name).ok_or_else(refused)? as u8 + 1,
                    false => CHOSEN_ICONS,
                };
                AutoValue::Object(object("IconSet", ObjectKey::BookPart { workbook, part: BookPart::IconSet(id) }))
            }
            "Text" => rule.text.as_deref().map(AutoValue::text).ok_or_else(refused)?,
            _ => AutoValue::I4(match rule.kind.as_str() {
                "containsText" => 0,
                "notContainsText" => 1,
                "beginsWith" => 2,
                "endsWith" => 3,
                _ => return Err(refused()),
            }),
        })
    }

    fn put_rule_part(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let member = call.member.name.as_str();
        let value = call.arg(0);
        if matches!(member, "Direction" | "PercentMin" | "PercentMax") {
            let number = geometry::integer(value).map_err(|_| refused())?;
            return self.change_visual(target, |visual| {
                let Visual::Bar(look) = visual else { return Err(refused()) };
                match (member, number) {
                    ("PercentMin" | "PercentMax", at) if !(0..=100).contains(&at) => return Err(no_choice()),
                    ("PercentMin", at) if at > i64::from(look.lengths.1) => return Err(no_choice()),
                    ("PercentMax", at) if at < i64::from(look.lengths.0) => return Err(no_choice()),
                    ("Direction", -5002) if look.extension.is_none() => {}
                    ("Direction", -5004..=-5002) => {
                        let held = extended(look);
                        (held.right_to_left, held.left_to_right) = (number == -5004, number == -5003);
                    }
                    ("PercentMin", _) => look.lengths.0 = number as u32,
                    ("PercentMax", _) => look.lengths.1 = number as u32,
                    _ => return Err(no_choice()),
                }
                Ok(())
            });
        }
        if matches!(member, "Text" | "TextOperator" | "DateOperator") {
            return self.put_rule_words(target, call);
        }
        if let AutoValue::Object(ObjectRef { key: ObjectKey::BookPart { part: BookPart::IconSet(id), .. }, .. }) = value
            && *id != CHOSEN_ICONS
        {
            let count = icons_of(*id);
            return self.change_visual(target, |visual| {
                let Visual::Icons { name, thresholds, icons, .. } = visual else { return Err(refused()) };
                icons.clear();
                *name = ICON_SETS[usize::from(*id) - 1].to_owned();
                // A set starts with equal shares of the range.
                *thresholds = (0..count).map(|at| (VisualThreshold::Percent(((100 * at + count / 2) / count).to_string()), true)).collect();
                Ok(())
            });
        }
        if matches!(member, "ShowValue" | "ReverseOrder" | "ShowIconOnly") {
            let on = geometry::boolean(value).map_err(|_| refused())?;
            return self.change_visual(target, |visual| {
                match visual {
                    Visual::Bar(look) => look.show_value = on,
                    // Icons chosen one by one have no order to turn round (Excel 16.0.20729).
                    Visual::Icons { icons, .. } if member == "ReverseOrder" && !icons.is_empty() => return Err(no_choice()),
                    Visual::Icons { reverse, .. } if member == "ReverseOrder" => *reverse = on,
                    Visual::Icons { show_value, .. } => *show_value = !on,
                    Visual::Scale(_) => return Err(refused()),
                }
                Ok(())
            });
        }
        let index = condition_index(target)?;
        let rule = self.read_host(target, |session, sheet, _| Ok(rule_at(session, sheet, index)?.1))?;
        let number = || geometry::integer(value).map_err(|_| refused());
        let (mut kind, mut operator) = (rule.kind.clone(), String::new());
        let (mut rank, mut percent) = (rule.rank.unwrap_or(10), rule.percent);
        match rule.kind.as_str() {
            "top10" => {
                let mut bottom = rule.bottom;
                match member {
                    // XlTopBottom: bottom 0, top 1.
                    "TopBottom" => bottom = number()? == 0,
                    "Rank" => rank = u32::try_from(number()?).map_err(|_| refused())?,
                    _ => percent = geometry::boolean(value).map_err(|_| refused())?,
                }
                kind = if bottom { "bottom10" } else { "top10" }.into();
            }
            "aboveAverage" => {
                rank = rule.std_dev.unwrap_or(1);
                let mut which = match (rule.std_dev, rule.equal_average, rule.above_average) {
                    (Some(_), _, above) => if above { 4 } else { 5 },
                    (None, true, above) => if above { 2 } else { 3 },
                    (None, false, above) => i64::from(!above),
                };
                match member {
                    "AboveBelow" => which = number()?,
                    _ => rank = u32::try_from(number()?).map_err(|_| refused())?,
                }
                let (name, how) = match which {
                    0 => ("aboveAverage", ""),
                    1 => ("belowAverage", ""),
                    2 => ("aboveAverage", "orEqual"),
                    3 => ("belowAverage", "orEqual"),
                    4 => ("aboveAverage", "stdDev"),
                    5 => ("belowAverage", "stdDev"),
                    _ => return Err(refused()),
                };
                (kind, operator) = (name.into(), how.into());
            }
            "duplicateValues" | "uniqueValues" if member == "DupeUnique" => {
                kind = match number()? {
                    0 => "uniqueValues",
                    1 => "duplicateValues",
                    _ => return Err(refused()),
                }.into();
            }
            _ => return Err(AutoError::not_modelled(format!("{} of a rule already made", call.label()), OWNER)),
        }
        self.replace_rule(target, |applies| ConditionalChange::Condition {
            kind: kind.clone(),
            applies,
            color: String::new(),
            formulas: Vec::new(),
            operator: operator.clone(),
            rank,
            percent,
            stop: false,
            format: Box::default(),
        })
    }

    /// `Text`, `TextOperator` and `DateOperator` of a rule already made.
    fn put_rule_words(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let index = condition_index(target)?;
        let (source, rule) = self.read_host(target, |session, sheet, _| rule_at(session, sheet, index))?;
        let at = first_cell(&source.areas)?;
        let (kind, operator, formula) = if call.member.name == "DateOperator" {
            if rule.kind != "timePeriod" {
                return Err(refused());
            }
            period_rule(call.arg(0), &at)?
        } else {
            let held = match rule.kind.as_str() {
                "containsText" => 0,
                "notContainsText" => 1,
                "beginsWith" => 2,
                "endsWith" => 3,
                _ => return Err(refused()),
            };
            if call.member.name == "Text" {
                let words = self.words_at(&source.areas, call.arg(0))?;
                text_rule(9, &at, &words, &AutoValue::I4(held))?
            } else {
                let words = match rule.text.as_deref() {
                    Some(text) if !text.is_empty() => text.to_owned(),
                    _ => source.formulas.first().and_then(|formula| sought_words(formula, &at)).map_or_else(String::new, |held| format!("={held}")),
                };
                text_rule(9, &at, &AutoValue::text(&words), call.arg(0))?
            }
        };
        self.replace_rule(target, |applies| new_condition(kind, applies, vec![formula.clone()], operator.clone()))
    }

    /// The words a text rule looks for. A formula in their place counts from the active cell, unlike the formulas of the
    /// other rules (Excel 16.0.20729: `=B1` for B3:B9 with A1 active looks for C3).
    pub(super) fn words_at(&self, areas: &[calc_doc_model::value::GridArea], words: &AutoValue) -> Result<AutoValue, AutoError> {
        let text = text_of(words)?.unwrap_or_default();
        let Some(formula) = text.strip_prefix('=') else { return Ok(AutoValue::text(&text)) };
        let active = self.xl_selected(false)?.areas()[0].first();
        let first = areas.first().ok_or_else(refused)?.first();
        let mut moved = None;
        self.with_access(|access| {
            if let Access::Session(session, _) = access {
                moved = copied(session, formula, active, first).ok();
            }
            Ok(())
        })?;
        let moved = moved.ok_or_else(refused)?;
        Ok(AutoValue::text(&format!("={moved}")))
    }

    /// `FormatCondition.Modify`: another test in the place of the rule, which keeps its format and its priority.
    pub(super) fn condition_modify(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let index = condition_index(target)?;
        let source = self.read_host(target, |session, sheet, _| Ok(rule_at(session, sheet, index)?.0))?;
        let at = first_cell(&source.areas)?;
        // Modify has no text operator beside its text and no period.
        let kind = geometry::integer(call.arg(0)).map_err(|_| refused())? as i32;
        // Excel changes nothing for the kinds that it has other methods for, and says nothing of it (16.0.20729).
        if !matches!(kind, 1 | 2) {
            return if super::conditions::is_kind(kind) { Ok(AutoValue::Empty) } else { Err(no_choice()) };
        }
        let (kind, operator, formulas) = super::conditions::condition_of(kind, &at, call)?.ok_or_else(refused)?;
        let formulas = self.formulas_from_r1c1(formulas, &at)?;
        self.replace_rule(target, |applies| new_condition(kind, applies, formulas.clone(), operator.clone()))?;
        // The rule now stands after the others and stops at the first that holds.
        let last = object("FormatCondition", target.key.clone());
        self.invoke_named(&last, "StopIfTrue", InvokeKind::Put, &[AutoValue::Bool(true)])?;
        self.invoke_named(&last, "SetLastPriority", InvokeKind::Method, &[])
    }

    fn rule_criterion(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let ReportItem::ConditionVisual(index, part) = Self::report_key(target)?.2 else { return Err(refused()) };
        let rule = self.read_host(target, |session, sheet, _| Ok(rule_at(session, sheet, index)?.1))?;
        let (at, automatic) = match (part, &rule.data_bar) {
            (VisualPart::Criterion(at), _) => (usize::from(at), None),
            (VisualPart::BarPoint(high), Some(bar)) => {
                let automatic = bar.extension.as_ref().map(|held| if high { held.automatic.1 } else { held.automatic.0 });
                (usize::from(high), automatic.filter(|on| *on).map(|_| 6 + i32::from(high)))
            }
            _ => return Err(refused()),
        };
        let thresholds = rule.color_scale.as_ref().map(|scale| &scale.thresholds)
            .or(rule.data_bar.as_ref().map(|bar| &bar.thresholds))
            .or(rule.icon_set.as_ref().map(|icons| &icons.thresholds))
            .ok_or_else(refused)?;
        let held = thresholds.get(at).ok_or_else(refused)?;
        Ok(match call.member.name.as_str() {
            "Index" => AutoValue::I4(at as i32 + 1),
            "Icon" => {
                let icons = rule.icon_set.as_ref().ok_or_else(refused)?;
                AutoValue::I4(icon_number(&icons.name, icons.reverse, &icons.icons, at).ok_or_else(refused)?)
            }
            "Type" => AutoValue::I4(threshold_kind(held, automatic)),
            // xlGreaterEqual 7, xlGreater 5.
            "Operator" => AutoValue::I4(if held.gte { 7 } else { 5 }),
            // An end of a data bar answers its number as a text.
            _ => match (part, &held.value) {
                (VisualPart::BarPoint(_), Some(text)) => AutoValue::text(&format!("={text}")),
                _ => threshold_value(held),
            },
        })
    }

    /// Chooses the icon of one threshold. The others keep the icons they show.
    fn put_rule_icon(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let ReportItem::ConditionVisual(_, VisualPart::Criterion(at)) = Self::report_key(target)?.2 else { return Err(refused()) };
        let number = geometry::integer(call.arg(0))?;
        self.change_visual(target, |visual| {
            let Visual::Icons { name, reverse, thresholds, icons, .. } = visual else { return Err(refused()) };
            let at = usize::from(at);
            // An icon stands in several sets: the rule's own comes first.
            let chosen = if number == NO_CELL_ICON { (calc_doc::NO_ICON.to_owned(), 0) } else {
                std::iter::once(name.as_str()).chain(ICON_SETS)
                    .find_map(|set| Some((set.to_owned(), icons_named(set)?.iter().position(|icon| i64::from(*icon) == number)? as u8)))
                    .ok_or_else(refused)?
            };
            // From here on the rule has icons of its own, those of the set in their usual order (Excel 16.0.20729).
            if icons.is_empty() {
                *icons = (0..thresholds.len()).map(|own| (name.clone(), own as u8)).collect();
                *reverse = false;
            }
            *icons.get_mut(at).ok_or_else(refused)? = chosen;
            Ok(())
        })
    }

    fn put_rule_criterion(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let ReportItem::ConditionVisual(_, VisualPart::Criterion(at)) = Self::report_key(target)?.2 else { return Err(refused()) };
        let member = call.member.name.as_str();
        let value = call.arg(0);
        let written = if member == "Value" { self.as_formula(target, &text_of(value)?.ok_or_else(refused)?)? } else { String::new() };
        self.change_visual(target, |visual| {
            let scale = matches!(visual, Visual::Scale(_));
            let (point, includes) = match visual {
                Visual::Scale(points) => (&mut points.get_mut(usize::from(at)).ok_or_else(refused)?.0, None),
                Visual::Icons { thresholds, .. } => {
                    let (point, includes) = thresholds.get_mut(usize::from(at)).ok_or_else(refused)?;
                    (point, Some(includes))
                }
                Visual::Bar(_) => return Err(refused()),
            };
            match member {
                // Only a data bar has automatic ends.
                "Type" if matches!(geometry::integer(value)?, 6 | 7) => return Err(no_choice()),
                // The first criterion is not the highest value, the last not the lowest.
                "Type" if scale && matches!((at, geometry::integer(value)?), (0, 2) | (1.., 1)) => return Err(no_choice()),
                "Type" => {
                    let kept = match &*point {
                        VisualThreshold::Number(value) | VisualThreshold::Percent(value) | VisualThreshold::Percentile(value)
                        | VisualThreshold::Formula(value) => value.clone(),
                        _ => "0".into(),
                    };
                    *point = threshold(geometry::integer(value)?, &kept)?;
                }
                "Value" => {
                    let text = written;
                    let number = !matches!(value, AutoValue::Text(_));
                    match point {
                        // A number does not take the place of a formula, which goes on counting.
                        VisualThreshold::Number(held) | VisualThreshold::Percent(held) | VisualThreshold::Percentile(held)
                        | VisualThreshold::Formula(held) if number && held.parse::<f64>().is_err() => {}
                        VisualThreshold::Number(held) | VisualThreshold::Percent(held) | VisualThreshold::Percentile(held)
                        | VisualThreshold::Formula(held) => *held = text,
                        // The lowest and the highest value take none.
                        _ => return Err(refused()),
                    }
                }
                _ => *includes.ok_or_else(refused)? = match geometry::integer(value)? {
                    7 => true,
                    5 => false,
                    _ => return Err(refused()),
                },
            }
            Ok(())
        })
    }
}

fn icons_of(id: u8) -> usize {
    usize::from(ICON_SETS[usize::from(id) - 1].as_bytes()[0] - b'0')
}
