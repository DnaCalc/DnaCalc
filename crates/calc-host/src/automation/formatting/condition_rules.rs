//! The conditional formats beside formulas and comparisons (dc-jiaqa): top and bottom, averages, unique values, text,
//! color scales, data bars and icon sets, each with the class and members Excel gives it.
use super::super::report::report;
use super::conditions::{applies_text, condition_index, refused, rule_at, text_of};
use super::interior::color_bgr;
use super::*;
use crate::ConditionalChange;
use calc_doc::{ConditionalRule, Threshold, VisualRule, VisualThreshold};
use calc_object_model::{BookPart, ReportItem, VisualPart};

const OWNER: &str = "dc-jiaqa";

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
const ICON_SETS: [&str; 20] = [
    "3Arrows", "3ArrowsGray", "3Flags", "3TrafficLights1", "3TrafficLights2", "3Signs", "3Symbols", "3Symbols2", "4Arrows",
    "4ArrowsGray", "4RedToBlack", "4Rating", "4TrafficLights", "5Arrows", "5ArrowsGray", "5Rating", "5Quarters", "3Stars",
    "3Triangles", "5Boxes",
];

/// A rule on a cell's text, blanks or errors: its kind, the text and the formula over the first cell `at`.
pub(super) fn text_rule(kind: i32, at: &str, call: &Call<'_>) -> Result<(&'static str, String, String), AutoError> {
    Ok(match kind {
        10 => ("containsBlanks", String::new(), format!("LEN(TRIM({at}))=0")),
        13 => ("notContainsBlanks", String::new(), format!("LEN(TRIM({at}))>0")),
        16 => ("containsErrors", String::new(), format!("ISERROR({at})")),
        17 => ("notContainsErrors", String::new(), format!("NOT(ISERROR({at}))")),
        _ => {
            let text = text_of(call.arg(4))?.filter(|text| !text.is_empty()).ok_or_else(refused)?;
            let quoted = text.replace('"', "\"\"");
            // XlContainsOperator.
            let operator = if call.arg(5).is_missing() { 0 } else { geometry::integer(call.arg(5)).map_err(|_| refused())? };
            let (kind, formula) = match operator {
                0 => ("containsText", format!("NOT(ISERROR(SEARCH(\"{quoted}\",{at})))")),
                1 => ("notContainsText", format!("ISERROR(SEARCH(\"{quoted}\",{at}))")),
                2 => ("beginsWith", format!("LEFT({at},LEN(\"{quoted}\"))=\"{quoted}\"")),
                3 => ("endsWith", format!("RIGHT({at},LEN(\"{quoted}\"))=\"{quoted}\"")),
                _ => return Err(refused()),
            };
            (kind, text, formula)
        }
    })
}

fn rgb_of(color: i32) -> [u8; 3] {
    [color as u8, (color >> 8) as u8, (color >> 16) as u8]
}

/// XlConditionValueTypes with its value.
fn threshold(kind: i64, value: &str) -> Result<VisualThreshold, AutoError> {
    Ok(match kind {
        0 => VisualThreshold::Number(value.into()),
        1 => VisualThreshold::Lowest,
        2 => VisualThreshold::Highest,
        3 => VisualThreshold::Percent(value.into()),
        5 => VisualThreshold::Percentile(value.into()),
        6 | 7 => VisualThreshold::Automatic,
        4 => return Err(AutoError::not_modelled("A conditional format's threshold given by a formula", OWNER)),
        _ => return Err(refused()),
    })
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
    Scale(Vec<(VisualThreshold, [u8; 3])>),
    Bar { points: [VisualThreshold; 2], rgb: [u8; 3], show_value: bool },
    Icons { name: String, reverse: bool, show_value: bool, thresholds: Vec<(VisualThreshold, bool)> },
}

impl Visual {
    fn of(host: &HostState, rule: &ConditionalRule) -> Result<Self, AutoError> {
        let rgb = |color: &calc_doc_model::StyleColor| color_bgr(host, Some(color), 0).map(rgb_of);
        if let Some(scale) = &rule.color_scale {
            return scale.thresholds.iter().zip(&scale.colors).map(|(at, color)| Ok((held_threshold(at)?, rgb(color)?)))
                .collect::<Result<_, AutoError>>().map(Self::Scale);
        }
        if let Some(bar) = &rule.data_bar {
            let [low, high] = bar.thresholds.as_slice() else { return Err(refused()) };
            return Ok(Self::Bar { points: [held_threshold(low)?, held_threshold(high)?], rgb: rgb(&bar.color)?, show_value: bar.show_value });
        }
        let icons = rule.icon_set.as_ref().ok_or_else(refused)?;
        Ok(Self::Icons {
            name: icons.name.clone(),
            reverse: icons.reverse,
            show_value: icons.show_value,
            thresholds: icons.thresholds.iter().map(|at| Ok((held_threshold(at)?, at.gte))).collect::<Result<_, AutoError>>()?,
        })
    }

    fn rule(self) -> VisualRule {
        match self {
            Self::Scale(points) => VisualRule::ColorScale(points),
            Self::Bar { points: [low, high], rgb, show_value } => {
                // Without the 2010 extension an automatic end is the lowest or highest value.
                let plain = |at, end| if at == VisualThreshold::Automatic { end } else { at };
                VisualRule::DataBar { low: plain(low, VisualThreshold::Lowest), high: plain(high, VisualThreshold::Highest), rgb, show_value, fill: None }
            }
            Self::Icons { name, reverse, show_value, thresholds } => VisualRule::IconSetAt { name, reverse, show_value, thresholds },
        }
    }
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
            ("FormatCondition", &["Text", "TextOperator"]),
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
        for (class, member) in [("Databar", "BarFillType"), ("Databar", "AxisPosition"), ("DataBarBorder", "Type")] {
            handlers.on(class, member, Get, |m, t, c| {
                format_arity(c, 0)?;
                let index = condition_index(t)?;
                let bar = m.read_host(t, |session, sheet, _| Ok(rule_at(session, sheet, index)?.1))?.data_bar.ok_or_else(refused)?;
                let extension = bar.extension.as_ref();
                Ok(AutoValue::I4(match c.member.name.as_str() {
                    // xlDataBarFillSolid 0, xlDataBarFillGradient 1.
                    "BarFillType" => i32::from(bar.gradient),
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
        for class in ["ColorScaleCriteria", "IconCriteria"] {
            handlers.on(class, "Count", Get, |m, t, c| {
                format_arity(c, 0)?;
                Ok(AutoValue::I4(match m.visual(t)? {
                    Visual::Scale(points) => points.len(),
                    Visual::Icons { thresholds, .. } => thresholds.len(),
                    Visual::Bar { .. } => 2,
                } as i32))
            });
            for member in ["Item", "_Default"] {
                handlers.on(class, member, Get, |m, t, c| {
                    format_arity(c, 1)?;
                    let index = geometry::integer(c.arg(0))?;
                    let (count, class) = match m.visual(t)? {
                        Visual::Scale(points) => (points.len(), "ColorScaleCriterion"),
                        Visual::Icons { thresholds, .. } => (thresholds.len(), "IconCriterion"),
                        Visual::Bar { .. } => return Err(refused()),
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
            let point = threshold(kind, &text_of(c.arg(1))?.unwrap_or_else(|| "0".into()))?;
            m.change_visual(t, |visual| {
                if let Visual::Bar { points, .. } = visual { points[usize::from(high)] = point }
                Ok(())
            })
        });
        for member in ["Color", "TintAndShade"] {
            handlers.on("FormatColor", member, Get, |m, t, c| {
                if matches!(Self::report_key(t)?.2, ReportItem::Sparklines(_)) {
                    return m.spark_paint(t, c);
                }
                format_arity(c, 0)?;
                if c.member.name == "TintAndShade" {
                    return Ok(AutoValue::R8(0.0));
                }
                let [red, green, blue] = match (m.visual(t)?, Self::report_key(t)?.2) {
                    (Visual::Scale(points), ReportItem::ConditionVisual(_, VisualPart::Color(at))) => points.get(usize::from(at)).ok_or_else(refused)?.1,
                    (Visual::Bar { rgb, .. }, _) => rgb,
                    _ => return Err(refused()),
                };
                Ok(AutoValue::I4(i32::from(red) | i32::from(green) << 8 | i32::from(blue) << 16))
            });
            handlers.on("FormatColor", member, Put, |m, t, c| {
                if matches!(Self::report_key(t)?.2, ReportItem::Sparklines(_)) {
                    return m.spark_paint(t, c);
                }
                format_arity(c, 1)?;
                if c.member.name == "TintAndShade" {
                    return if super::super::report_draw::number(c.arg(0))? == 0.0 { Ok(AutoValue::Empty) } else {
                        Err(AutoError::not_modelled("FormatColor.TintAndShade other than 0", OWNER))
                    };
                }
                let color = integral_format_arg(c)?;
                if !(0..=0x00FF_FFFF).contains(&color) {
                    return Err(refused());
                }
                let item = Self::report_key(t)?.2;
                m.change_visual(t, |visual| {
                    match (visual, &item) {
                        (Visual::Scale(points), ReportItem::ConditionVisual(_, VisualPart::Color(at))) => {
                            points.get_mut(usize::from(*at)).ok_or_else(refused)?.1 = rgb_of(color);
                        }
                        (Visual::Bar { rgb, .. }, _) => *rgb = rgb_of(color),
                        _ => return Err(refused()),
                    }
                    Ok(())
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
                Ok(AutoValue::I4(if c.member.name == "ID" { i32::from(id) } else { icons_of(id) as i32 }))
            });
        }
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

    fn visual(&self, target: &ObjectRef) -> Result<Visual, AutoError> {
        let index = condition_index(target)?;
        self.read_host(target, |session, sheet, _| Visual::of(session.host(), &rule_at(session, sheet, index)?.1))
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
            // xlContext.
            "Direction" => AutoValue::I4(-5002),
            "ReverseOrder" => icons(&|icons| AutoValue::Bool(icons.reverse))?,
            "ShowIconOnly" => icons(&|icons| AutoValue::Bool(!icons.show_value))?,
            "IconSet" => {
                let (workbook, _, _) = Self::report_key(target)?;
                let name = &rule.icon_set.as_ref().ok_or_else(refused)?.name;
                let id = ICON_SETS.iter().position(|held| held == name).ok_or_else(refused)? as u8 + 1;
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
        if member == "Direction" {
            return if geometry::integer(value)? == -5002 { Ok(AutoValue::Empty) } else {
                Err(AutoError::not_modelled("Databar.Direction other than xlContext", OWNER))
            };
        }
        if let AutoValue::Object(ObjectRef { key: ObjectKey::BookPart { part: BookPart::IconSet(id), .. }, .. }) = value {
            let count = icons_of(*id);
            return self.change_visual(target, |visual| {
                let Visual::Icons { name, thresholds, .. } = visual else { return Err(refused()) };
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
                    Visual::Bar { show_value, .. } => *show_value = on,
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
            "Type" => AutoValue::I4(threshold_kind(held, automatic)),
            // xlGreaterEqual 7, xlGreater 5.
            "Operator" => AutoValue::I4(if held.gte { 7 } else { 5 }),
            _ => threshold_value(held),
        })
    }

    fn put_rule_criterion(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let ReportItem::ConditionVisual(_, VisualPart::Criterion(at)) = Self::report_key(target)?.2 else { return Err(refused()) };
        let member = call.member.name.as_str();
        let value = call.arg(0);
        self.change_visual(target, |visual| {
            let (point, includes) = match visual {
                Visual::Scale(points) => (&mut points.get_mut(usize::from(at)).ok_or_else(refused)?.0, None),
                Visual::Icons { thresholds, .. } => {
                    let (point, includes) = thresholds.get_mut(usize::from(at)).ok_or_else(refused)?;
                    (point, Some(includes))
                }
                Visual::Bar { .. } => return Err(refused()),
            };
            match member {
                "Type" => {
                    let kept = match &*point {
                        VisualThreshold::Number(value) | VisualThreshold::Percent(value) | VisualThreshold::Percentile(value) => value.clone(),
                        _ => "0".into(),
                    };
                    *point = threshold(geometry::integer(value)?, &kept)?;
                }
                "Value" => {
                    let text = text_of(value)?.ok_or_else(refused)?;
                    match point {
                        VisualThreshold::Number(held) | VisualThreshold::Percent(held) | VisualThreshold::Percentile(held) => *held = text,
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
