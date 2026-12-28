//! A worksheet's conditional formats (`<conditionalFormatting>`, dc-6yw), read as the part states
//! them: each block's areas (`sqref`) and its rules (`<cfRule>`): the rule's type, priority,
//! stop-if-true flag, differential format (`dxfId`), operator and formulas, and a colour scale's,
//! data bar's or icon set's thresholds (`<cfvo>`) and colours. A data bar's lengths and fill come
//! from the Excel 2010 extension Excel writes beside it (`x14:dataBar`, found by the rule's
//! `x14:id`); a rule that only the extension holds (one that asks for cells of another sheet, or an
//! icon set of Excel 2010) is read as an [`ExtensionRule`]. What a rule shows is calc-host's to work out.

use super::{Events, LoadError, MAIN_NAMESPACE, address};
use crate::xml::{XmlElement, XmlEvent};
use calc_doc_model::{DifferentialFormat, StyleColor, StyleTable};
use std::collections::BTreeMap;

/// The namespace of Excel 2010's worksheet extensions.
const XM_NAMESPACE: &str = "http://schemas.microsoft.com/office/excel/2006/main";
pub(crate) const X14_NAMESPACE: &str =
    "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";

/// One `<conditionalFormatting>` block: its areas, as (top, left, bottom, right), in the order
/// `sqref` lists them, and its rules in document order.
#[derive(Clone, Debug, PartialEq)]
pub struct ConditionalFormat {
    /// Whether the container has content the loader cannot interpret.
    pub unread_container: bool,
    /// Inclusive worksheet rectangles covered by this group.
    pub areas: Vec<(u32, u32, u32, u32)>,
    /// Rules applied to those rectangles.
    pub rules: Vec<ConditionalRule>,
}

/// A threshold of a colour scale, data bar or icon set (`<cfvo>`): its type (`min`, `max`,
/// `num`, `percent`, `percentile`, `formula`), its value or formula, and whether a value equal
/// to it reaches it (`gte`, true unless the file says 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Threshold {
    /// OOXML threshold kind.
    pub kind: String,
    /// Threshold's stored value or formula, if present.
    pub value: Option<String>,
    /// Whether the threshold includes equality.
    pub gte: bool,
}

impl Threshold {
    /// The formula that gives the threshold its value, if it is no plain number. Excel also writes one under the
    /// other kinds, as `$B$1` with the kind `num`.
    pub(crate) fn formula(&self) -> Option<&str> {
        threshold_formula(&self.kind, self.value.as_deref()?)
    }
}

/// `value`, of a threshold of this kind, when it is a formula.
pub(crate) fn threshold_formula<'a>(kind: &str, value: &'a str) -> Option<&'a str> {
    let plain = || value.trim().is_empty() || value.trim().parse::<f64>().is_ok();
    (kind == "formula" || matches!(kind, "num" | "percent" | "percentile") && !plain()).then_some(value)
}

/// A colour scale's thresholds and their colours.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorScale {
    /// Thresholds delimiting the color scale.
    pub thresholds: Vec<Threshold>,
    /// Colors corresponding to the thresholds.
    pub colors: Vec<StyleColor>,
}

/// A data bar's two thresholds, colour and how it is drawn: the bar of the lowest value is
/// `min_length` percent of the cell's width and the highest `max_length` percent (SpreadsheetML
/// 2006's defaults are 10 and 90; Excel 2010's extension, which Excel writes, 0 and 100), filled
/// with a gradient or solid, the value shown or not.
#[derive(Clone, Debug, PartialEq)]
pub struct DataBar {
    /// Thresholds delimiting the data bar's value range.
    pub thresholds: Vec<Threshold>,
    /// Color used to draw the bar.
    pub color: StyleColor,
    /// Minimum bar length as a percentage of the cell width.
    pub min_length: u32,
    /// Maximum bar length as a percentage of the cell width.
    pub max_length: u32,
    /// Whether the fill uses a gradient.
    pub gradient: bool,
    /// Whether the cell value is shown alongside the bar.
    pub show_value: bool,
    /// What Excel 2010's extension adds, for a rule that has one.
    pub extension: Option<BarExtension>,
}

/// What Excel 2010's extension of a data bar (`x14:dataBar`) says beyond its lengths and gradient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarExtension {
    /// Whether the shortest and the longest bar take in zero (`autoMin`, `autoMax`).
    pub automatic: (bool, bool),
    /// Where zero stands.
    pub axis: BarAxis,
    /// The axis line's color, if the file gives one.
    pub axis_color: Option<StyleColor>,
    /// The color of the bars below zero; `None` when they have the bar's own.
    pub negative: Option<StyleColor>,
    /// The line around the bar, for a bar with one.
    pub border: Option<StyleColor>,
    /// The color its line gets once it is drawn, for a bar without one.
    pub hidden_border: Option<StyleColor>,
    /// The line around the bars below zero; `None` when they have the bar's own.
    pub negative_border: Option<StyleColor>,
    /// Whether the bars run from right to left.
    pub right_to_left: bool,
    /// Whether they run from left to right also in a worksheet that runs from right to left.
    pub left_to_right: bool,
}

/// Where a data bar's axis stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarAxis {
    /// After the lowest value, when there are values below zero.
    Automatic,
    /// In the middle of the cell.
    Middle,
    /// No axis: every bar starts at the same edge.
    None,
}

/// An icon set: its name (`3Arrows`, `3TrafficLights1`, ...), thresholds, whether its icons run
/// in reverse, whether the value is shown, and the icons chosen one by one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSet {
    /// Name of the built-in icon set.
    pub name: String,
    /// Thresholds that select an icon.
    pub thresholds: Vec<Threshold>,
    /// Whether icon order is reversed.
    pub reverse: bool,
    /// Whether the cell value is shown alongside the icon.
    pub show_value: bool,
    /// The icon of each threshold where the person chose them one by one, each by its set and its place in it from 0;
    /// [`NO_ICON`] is a set too. Empty for the set's own icons.
    pub icons: Vec<(String, u8)>,
}

/// The set that stands for no icon (`No Cell Icon`).
pub const NO_ICON: &str = "NoIcons";

impl IconSet {
    /// Whether a file can hold the rule in the worksheet's extension list only.
    pub(crate) fn is_extension(&self) -> bool {
        !self.icons.is_empty() || EXTENSION_ICON_SETS.contains(&self.name.as_str())
    }
}

/// The icon a file names by `cfIcon`, if there is one.
fn chosen_icon(element: &XmlElement) -> Option<(String, u8)> {
    let set = element.attribute("iconSet")?;
    let at = element.attribute("iconId")?.trim().parse::<u8>().ok()?;
    let count = if set == NO_ICON { 1 } else { crate::save::icon_count(set)? };
    (usize::from(at) < count).then(|| (set.to_owned(), at))
}

/// One rule (`<cfRule>`).
#[derive(Clone, Debug, PartialEq)]
pub struct ConditionalRule {
    /// Source fields outside the interpreted standard rule; consumers needing a complete look
    /// must refuse rather than treating an unrecognised colour or condition as absent.
    pub unread: bool,
    /// The rule's `type`: `cellIs`, `expression`, `colorScale`, `dataBar`, `iconSet`, `top10`,
    /// `aboveAverage`, `duplicateValues`, `uniqueValues`, `containsText`, `notContainsText`,
    /// `beginsWith`, `endsWith`, `containsBlanks`, `notContainsBlanks`, `containsErrors`,
    /// `notContainsErrors`, `timePeriod`.
    pub kind: String,
    /// Worksheet priority used to order rules.
    pub priority: i64,
    /// Whether a match prevents lower-priority rules from applying.
    pub stop_if_true: bool,
    /// The differential format the rule applies (the styles part's `dxfs`).
    pub dxf: Option<u32>,
    /// The differential format the rule itself holds. Only a rule of the worksheet's extension list
    /// (`x14:cfRule`) has one, in place of `dxf`.
    pub format: Option<Box<DifferentialFormat>>,
    /// Comparison operator for the rule, if supplied.
    pub operator: Option<String>,
    /// The rule's formulas (`<formula>`), as written: relative to the top-left cell of the
    /// block's first area.
    pub formulas: Vec<String>,
    /// Text operand for a text-matching rule.
    pub text: Option<String>,
    /// Rank cutoff for a top or bottom rule.
    pub rank: Option<u32>,
    /// Whether the rank is interpreted as a percentage.
    pub percent: bool,
    /// Whether ranking starts from the bottom.
    pub bottom: bool,
    /// `aboveAverage`: above the average (true, the default) or below it.
    pub above_average: bool,
    /// Whether an average rule includes values equal to its cutoff.
    pub equal_average: bool,
    /// Standard-deviation offset for an average rule, if specified.
    pub std_dev: Option<u32>,
    /// Relative date period for a time-period rule.
    pub time_period: Option<String>,
    /// Color-scale settings, if present.
    pub color_scale: Option<ColorScale>,
    /// Data-bar settings, if present.
    pub data_bar: Option<DataBar>,
    /// Icon-set settings, if present.
    pub icon_set: Option<IconSet>,
    /// The rule's Excel 2010 extension id (`x14:id`), which a data bar's lengths come from.
    pub extension_id: Option<String>,
}

impl ConditionalRule {
    /// The differential format the rule applies, out of the workbook's `styles` or its own.
    pub fn differential<'a>(&'a self, styles: &'a StyleTable) -> Option<&'a DifferentialFormat> {
        self.format.as_deref().or_else(|| styles.differential_formats.get(self.dxf? as usize))
    }

    /// Marks a comparison or a formula rule without the formulas it needs as unread.
    fn check_formulas(&mut self) {
        if matches!(self.kind.as_str(), "expression" | "cellIs") {
            let count = if self.kind == "cellIs"
                && matches!(self.operator.as_deref(), Some("between" | "notBetween"))
            {
                2
            } else {
                1
            };
            self.unread |= self.formulas.len() != count
                || self.color_scale.is_some()
                || self.data_bar.is_some()
                || self.icon_set.is_some();
        }
    }

    /// Whether the worksheet's extension list holds something of the rule that the rule itself does not say. Such a rule
    /// stays as the file has it; a data bar brings all of its extension along and is edited like any other rule.
    pub fn has_unheld_extension(&self) -> bool {
        self.extension_id.is_some() && self.data_bar.as_ref().is_none_or(|bar| bar.extension.is_none())
    }
}

/// What Excel 2010's extension says of a data bar, by its rule's id.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DataBarExtension {
    min_length: u32,
    max_length: u32,
    gradient: bool,
    bordered: bool,
    same_border: bool,
    thresholds: usize,
    more: BarExtension,
}

impl DataBarExtension {
    fn read(element: &XmlElement) -> Self {
        Self {
            min_length: number(element, "minLength").unwrap_or(0),
            max_length: number(element, "maxLength").unwrap_or(100),
            gradient: flag(element, "gradient", true),
            bordered: flag(element, "border", false),
            same_border: flag(element, "negativeBarBorderColorSameAsPositive", true),
            thresholds: 0,
            more: BarExtension {
                automatic: (false, false),
                axis: match element.attribute("axisPosition") {
                    Some("middle") => BarAxis::Middle,
                    Some("none") => BarAxis::None,
                    _ => BarAxis::Automatic,
                },
                axis_color: None,
                negative: None,
                border: None,
                hidden_border: None,
                negative_border: None,
                right_to_left: element.attribute("direction") == Some("rightToLeft"),
                left_to_right: element.attribute("direction") == Some("leftToRight"),
            },
        }
    }

    /// Takes one child of the bar's extension.
    fn part(&mut self, element: &XmlElement) {
        if element.name.namespace.as_ref().map(|name| name.as_str()) != Some(X14_NAMESPACE) {
            return;
        }
        match element.name.local.as_str() {
            "cfvo" => {
                match (self.thresholds, element.attribute("type")) {
                    (0, Some("autoMin")) => self.more.automatic.0 = true,
                    (1, Some("autoMax")) => self.more.automatic.1 = true,
                    _ => {}
                }
                self.thresholds += 1;
            }
            "axisColor" => self.more.axis_color = Some(color(element)),
            "negativeFillColor" => self.more.negative = Some(color(element)),
            "borderColor" if self.bordered => self.more.border = Some(color(element)),
            "borderColor" => self.more.hidden_border = Some(color(element)),
            "negativeBorderColor" if self.bordered && !self.same_border => {
                self.more.negative_border = Some(color(element));
            }
            _ => {}
        }
    }

    /// Gives a rule's bar what its extension says.
    pub(crate) fn apply(&self, bar: &mut DataBar) {
        bar.min_length = self.min_length;
        bar.max_length = self.max_length;
        bar.gradient = self.gradient;
        bar.extension = Some(self.more.clone());
    }
}

fn flag(element: &XmlElement, name: &str, default: bool) -> bool {
    match element.attribute(name).map(str::trim) {
        Some("1" | "true") => true,
        Some("0" | "false") => false,
        _ => default,
    }
}

fn number<T: std::str::FromStr>(element: &XmlElement, name: &str) -> Option<T> {
    element
        .attribute(name)
        .and_then(|value| value.trim().parse().ok())
}

fn color(element: &XmlElement) -> StyleColor {
    StyleColor {
        rgb: element.attribute("rgb").map(str::to_owned),
        indexed: element.attribute("indexed").map(str::to_owned),
        theme: element.attribute("theme").map(str::to_owned),
        tint: element.attribute("tint").map(str::to_owned),
        auto: flag(element, "auto", false),
    }
}

fn threshold(element: &XmlElement) -> Threshold {
    Threshold {
        kind: element.attribute("type").unwrap_or("num").to_owned(),
        value: element
            .attribute("val")
            .map(|s| String::from_utf16_lossy(&super::strings::decode(s))),
        gte: flag(element, "gte", true),
    }
}

/// The areas of a `sqref`: its space-separated cells and ranges.
pub(crate) fn areas(sqref: &str) -> Vec<(u32, u32, u32, u32)> {
    sqref
        .split_whitespace()
        .filter_map(|part| {
            address::area(part)
                .or_else(|| address::cell(part).map(|(row, column)| (row, column, row, column)))
        })
        .collect()
}

fn complete_areas(sqref: &str) -> Option<Vec<(u32, u32, u32, u32)>> {
    sqref
        .split_whitespace()
        .map(|part| address::area(part).or_else(|| address::cell(part).map(|(r, c)| (r, c, r, c))))
        .collect::<Option<Vec<_>>>()
        .filter(|areas| !areas.is_empty())
}

/// Reads the `<conditionalFormatting>` element whose start tag `element` was just read.
pub(crate) fn read_block(
    events: &mut Events<'_>,
    element: &XmlElement,
) -> Result<ConditionalFormat, LoadError> {
    let areas = element.attribute("sqref").and_then(complete_areas);
    let mut block = ConditionalFormat {
        unread_container: areas.is_none()
            || element.attributes.iter().any(|a| {
                a.name.namespace.is_some()
                    || !(a.name.local.as_str() == "sqref"
                        || (a.name.local.as_str() == "pivot"
                            && matches!(a.value.as_str(), "0" | "false")))
            }),
        areas: areas.unwrap_or_default(),
        rules: Vec::new(),
    };
    loop {
        match events.next()? {
            Some(XmlEvent::Start(rule)) if rule.name.is(MAIN_NAMESPACE, "cfRule") => {
                block.rules.push(read_rule(events, &rule)?);
            }
            Some(XmlEvent::Start(_)) => {
                block.unread_container = true;
                events.skip()?;
            }
            Some(XmlEvent::Text(_)) => {}
            Some(XmlEvent::End(_)) => return Ok(block),
            None => return Err(events.invalid("the part ends inside conditionalFormatting")),
        }
    }
}

/// What the start tag of a rule says. `also` names attributes beyond those of a rule of the worksheet.
fn rule_start(element: &XmlElement, also: &[&str]) -> ConditionalRule {
    let bad_priority = number::<u32>(element, "priority").is_none_or(|n| n == 0);
    let bad_unsigned = ["dxfId", "rank", "stdDev"]
        .iter()
        .any(|key| element.attribute(key).is_some() && number::<u32>(element, key).is_none());
    let bad_flags = [
        "stopIfTrue",
        "percent",
        "bottom",
        "aboveAverage",
        "equalAverage",
    ]
    .iter()
    .any(|key| {
        element
            .attribute(key)
            .is_some_and(|v| !matches!(v.trim(), "0" | "1" | "true" | "false"))
    });
    ConditionalRule {
        unread: bad_priority
            || bad_unsigned
            || bad_flags
            || element.attributes.iter().any(|a| {
                a.name.namespace.is_some()
                    || !also.contains(&a.name.local.as_str()) && !matches!(
                        a.name.local.as_str(),
                        "type"
                            | "priority"
                            | "stopIfTrue"
                            | "dxfId"
                            | "operator"
                            | "text"
                            | "rank"
                            | "percent"
                            | "bottom"
                            | "aboveAverage"
                            | "equalAverage"
                            | "stdDev"
                            | "timePeriod"
                    )
            }),
        kind: element.attribute("type").unwrap_or_default().to_owned(),
        priority: number(element, "priority").unwrap_or(i64::MAX),
        stop_if_true: flag(element, "stopIfTrue", false),
        dxf: number(element, "dxfId"),
        format: None,
        operator: element.attribute("operator").map(str::to_owned),
        formulas: Vec::new(),
        text: element.attribute("text").map(str::to_owned),
        rank: number(element, "rank"),
        percent: flag(element, "percent", false),
        bottom: flag(element, "bottom", false),
        above_average: flag(element, "aboveAverage", true),
        equal_average: flag(element, "equalAverage", false),
        std_dev: number(element, "stdDev"),
        time_period: element.attribute("timePeriod").map(str::to_owned),
        color_scale: None,
        data_bar: None,
        icon_set: None,
        extension_id: None,
    }
}

fn read_rule(events: &mut Events<'_>, element: &XmlElement) -> Result<ConditionalRule, LoadError> {
    let mut rule = rule_start(element, &[]);
    loop {
        match events.next()? {
            Some(XmlEvent::Start(child)) if child.name.is(MAIN_NAMESPACE, "formula") => {
                rule.unread |= !child.attributes.is_empty();
                rule.formulas
                    .push(String::from_utf16_lossy(&super::strings::decode(
                        &events.text()?,
                    )));
            }
            Some(XmlEvent::Start(child)) if child.name.is(MAIN_NAMESPACE, "colorScale") => {
                let (thresholds, colors) = read_scale(events, |_| {})?;
                rule.color_scale = Some(ColorScale { thresholds, colors });
            }
            Some(XmlEvent::Start(child)) if child.name.is(MAIN_NAMESPACE, "dataBar") => {
                let (thresholds, colors) = read_scale(events, |_| {})?;
                rule.data_bar = Some(DataBar {
                    thresholds,
                    color: colors.into_iter().next().unwrap_or_default(),
                    min_length: number(&child, "minLength").unwrap_or(10),
                    max_length: number(&child, "maxLength").unwrap_or(90),
                    gradient: true,
                    show_value: flag(&child, "showValue", true),
                    extension: None,
                });
            }
            Some(XmlEvent::Start(child)) if child.name.is(MAIN_NAMESPACE, "iconSet") => {
                let mut icons = Vec::new();
                let (thresholds, _) = read_scale(events, |child| icons.extend(chosen_icon(child)))?;
                rule.icon_set = Some(IconSet {
                    name: child
                        .attribute("iconSet")
                        .unwrap_or("3TrafficLights1")
                        .to_owned(),
                    thresholds,
                    reverse: flag(&child, "reverse", false),
                    show_value: flag(&child, "showValue", true),
                    icons,
                });
            }
            Some(XmlEvent::Start(child)) if child.name.is(X14_NAMESPACE, "dxf") => {
                rule.format = Some(Box::new(super::styles::read_differential(events)?));
            }
            Some(XmlEvent::Start(child)) if child.name.is(MAIN_NAMESPACE, "extLst") => {
                rule.unread = true;
                rule.extension_id = read_rule_extension_id(events)?;
            }
            Some(XmlEvent::Start(_)) => {
                rule.unread = true;
                events.skip()?;
            }
            Some(XmlEvent::Text(_)) => {}
            Some(XmlEvent::End(_)) => {
                rule.check_formulas();
                return Ok(rule);
            }
            None => return Err(events.invalid("the part ends inside cfRule")),
        }
    }
}

/// The `<cfvo>` and `<color>` children of a colour scale, data bar or icon set.
fn read_scale(events: &mut Events<'_>, mut other: impl FnMut(&XmlElement)) -> Result<(Vec<Threshold>, Vec<StyleColor>), LoadError> {
    let (mut thresholds, mut colors) = (Vec::new(), Vec::new());
    loop {
        match events.next()? {
            Some(XmlEvent::Start(child)) if child.name.local == "cfvo" => {
                thresholds.push(threshold(&child));
                events.skip()?;
            }
            Some(XmlEvent::Start(child)) if child.name.local == "color" => {
                colors.push(color(&child));
                events.skip()?;
            }
            Some(XmlEvent::Start(child)) => {
                other(&child);
                events.skip()?;
            }
            Some(XmlEvent::Text(_)) => {}
            Some(XmlEvent::End(_)) => return Ok((thresholds, colors)),
            None => return Err(events.invalid("the part ends inside a conditional format's scale")),
        }
    }
}

/// The `x14:id` inside a rule's `<extLst>`.
fn read_rule_extension_id(events: &mut Events<'_>) -> Result<Option<String>, LoadError> {
    let mut id = None;
    let mut depth = 1u32;
    while depth > 0 {
        match events.next()? {
            Some(XmlEvent::Start(child)) if child.name.is(X14_NAMESPACE, "id") => {
                id = Some(events.text()?.trim().to_owned());
            }
            Some(XmlEvent::Start(_)) => depth += 1,
            Some(XmlEvent::End(_)) => depth -= 1,
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("the part ends inside extLst")),
        }
    }
    Ok(id)
}

/// The icon sets of Excel 2010. A file holds a rule with one of them in the worksheet's extension list only.
pub(crate) const EXTENSION_ICON_SETS: [&str; 3] = ["3Stars", "3Triangles", "5Boxes"];

/// A rule that only the worksheet's extension list holds (`x14:cfRule`): an icon set of Excel 2010, or a condition
/// that asks for cells of another sheet. The model holds it as a rule of the worksheet like any other, and saving puts
/// it back.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ExtensionRule {
    pub(crate) id: String,
    pub(crate) areas: Vec<(u32, u32, u32, u32)>,
    /// How many `x14:cfRule` elements stand before it.
    pub(crate) ordinal: usize,
    pub(crate) rule: ConditionalRule,
}

/// The conditions that a rule of the extension list may have. Its formulas stand in it one by one (`xm:f`).
pub(crate) const CONDITIONS: [&str; 15] = [
    "expression", "cellIs", "containsText", "notContainsText", "beginsWith", "endsWith", "containsBlanks", "notContainsBlanks",
    "containsErrors", "notContainsErrors", "timePeriod", "top10", "aboveAverage", "duplicateValues", "uniqueValues",
];

impl ExtensionRule {
    /// Reads the condition whose start tag was just read. `None` for one that says more than this version knows.
    fn read_condition(events: &mut Events<'_>, element: &XmlElement, ordinal: usize) -> Result<Option<Self>, LoadError> {
        let mut rule = rule_start(element, &["id"]);
        // A rule without a format keeps its place in the extension list by an empty one.
        rule.format = Some(Box::default());
        loop {
            match events.next()? {
                Some(XmlEvent::Start(child)) if child.name.is(XM_NAMESPACE, "f") => {
                    rule.formulas.push(String::from_utf16_lossy(&super::strings::decode(&events.text()?)));
                }
                Some(XmlEvent::Start(child)) if child.name.is(X14_NAMESPACE, "dxf") => {
                    rule.format = Some(Box::new(super::styles::read_differential(events)?));
                }
                Some(XmlEvent::Start(_)) => {
                    rule.unread = true;
                    events.skip()?;
                }
                Some(XmlEvent::Text(_)) => {}
                Some(XmlEvent::End(_)) => break,
                None => return Err(events.invalid("the part ends inside cfRule")),
            }
        }
        rule.check_formulas();
        let id = element.attribute("id").map(str::trim).filter(|id| !id.is_empty());
        Ok(id.filter(|_| !rule.unread).map(|id| Self { id: id.to_owned(), areas: Vec::new(), ordinal, rule }))
    }

    /// Reads the rule whose start tag was just read. `None` for one that says more than an icon set of this version.
    fn read_icons(events: &mut Events<'_>, element: &XmlElement, ordinal: usize) -> Result<Option<Self>, LoadError> {
        let only = |element: &XmlElement, known: &[&str]| {
            element.attributes.iter().all(|a| a.name.namespace.is_none() && known.contains(&a.name.local.as_str()))
        };
        let mut known = only(element, &["type", "priority", "stopIfTrue", "id"]);
        let mut icons = None;
        loop {
            match events.next()? {
                Some(XmlEvent::Start(set)) if set.name.is(X14_NAMESPACE, "iconSet") => {
                    let custom = flag(&set, "custom", false);
                    known &= icons.is_none()
                        && only(&set, &["iconSet", "showValue", "reverse", "percent", "custom"])
                        && !(custom && flag(&set, "reverse", false));
                    let (mut thresholds, mut chosen) = (Vec::new(), Vec::new());
                    loop {
                        match events.next()? {
                            Some(XmlEvent::Start(at)) if at.name.is(X14_NAMESPACE, "cfvo") => {
                                let mut threshold = threshold(&at);
                                known &= only(&at, &["type", "gte"])
                                    && matches!(threshold.kind.as_str(), "num" | "percent" | "percentile" | "formula");
                                loop {
                                    match events.next()? {
                                        Some(XmlEvent::Start(formula)) if formula.name.is(XM_NAMESPACE, "f") => {
                                            threshold.value = Some(String::from_utf16_lossy(&super::strings::decode(&events.text()?)));
                                        }
                                        Some(XmlEvent::Start(_)) => {
                                            known = false;
                                            events.skip()?;
                                        }
                                        Some(XmlEvent::Text(_)) => {}
                                        Some(XmlEvent::End(_)) => break,
                                        None => return Err(events.invalid("the part ends inside cfvo")),
                                    }
                                }
                                thresholds.push(threshold);
                            }
                            Some(XmlEvent::Start(icon)) if icon.name.is(X14_NAMESPACE, "cfIcon") => {
                                known &= only(&icon, &["iconSet", "iconId"]);
                                chosen.extend(chosen_icon(&icon));
                                events.skip()?;
                            }
                            Some(XmlEvent::Start(_)) => {
                                known = false;
                                events.skip()?;
                            }
                            Some(XmlEvent::Text(_)) => {}
                            Some(XmlEvent::End(_)) => break,
                            None => return Err(events.invalid("the part ends inside iconSet")),
                        }
                    }
                    known &= chosen.len() == if custom { thresholds.len() } else { 0 };
                    icons = Some(IconSet {
                        name: set.attribute("iconSet").unwrap_or("3TrafficLights1").to_owned(),
                        icons: chosen,
                        thresholds,
                        reverse: flag(&set, "reverse", false),
                        show_value: flag(&set, "showValue", true),
                    });
                }
                Some(XmlEvent::Start(_)) => {
                    known = false;
                    events.skip()?;
                }
                Some(XmlEvent::Text(_)) => {}
                Some(XmlEvent::End(_)) => break,
                None => return Err(events.invalid("the part ends inside cfRule")),
            }
        }
        let id = element.attribute("id").map(str::trim).filter(|id| !id.is_empty());
        let priority = number::<u32>(element, "priority").filter(|priority| *priority > 0);
        Ok(match (id, priority, icons) {
            (Some(id), Some(priority), Some(icons))
                if known
                    && icons.is_extension()
                    && crate::save::icon_count(&icons.name) == Some(icons.thresholds.len()) =>
            {
                let mut rule = rule_start(element, &["id"]);
                rule.priority = priority.into();
                rule.icon_set = Some(icons);
                Some(Self { id: id.to_owned(), areas: Vec::new(), ordinal, rule })
            }
            _ => None,
        })
    }

    /// The rule as a block of the worksheet.
    pub(crate) fn block(&self) -> ConditionalFormat {
        ConditionalFormat { unread_container: false, areas: self.areas.clone(), rules: vec![self.rule.clone()] }
    }
}

/// Reads the worksheet's `<extLst>`, whose start tag was just read, for the data bars of Excel
/// 2010's conditional formats (`x14:cfRule type="dataBar" id`), by id, the rules only it
/// holds, and its data validations (`x14:dataValidation`).
pub(crate) fn read_extensions(
    events: &mut Events<'_>,
    bars: &mut BTreeMap<String, DataBarExtension>,
    rules: &mut Vec<ExtensionRule>,
    validations: &mut Vec<super::validation::Validation>,
    sparklines: &mut Vec<calc_doc_model::SparklineGroup>,
) -> Result<(usize, bool, Option<Vec<(u32, u32, u32, u32)>>), LoadError> {
    let mut unread = 0usize;
    let mut conditional = false;
    let mut depth = 1u32;
    let mut rule_id: Option<String> = None;
    let mut ranges = Vec::new();
    let mut scope: Option<(u32, Option<Vec<(u32, u32, u32, u32)>>)> = None;
    let mut collection_depth = None;
    let mut bar_depth = None;
    let mut unscoped = false;
    // The rules of the block being read that only the list holds, and whether it holds anything else.
    let (mut block_rules, mut others): (Vec<ExtensionRule>, bool) = (Vec::new(), false);
    let mut ordinal = 0;
    while depth > 0 {
        match events.next()? {
            Some(XmlEvent::Start(element))
                if element.name.is(X14_NAMESPACE, "conditionalFormatting")
                    || element.name.is(X14_NAMESPACE, "conditionalFormattings") =>
            {
                if element.name.local.as_str() == "conditionalFormatting" {
                    others = false;
                    unscoped |= scope.is_some();
                    unscoped |= !element.attributes.is_empty();
                    scope = Some((depth + 1, None));
                } else {
                    unscoped |= collection_depth.is_some();
                    unscoped |= !element.attributes.is_empty();
                    collection_depth = Some(depth + 1);
                }
                depth += 1;
            }
            Some(XmlEvent::Start(element))
                if element.name.is(XM_NAMESPACE, "sqref") && scope.is_some() =>
            {
                unscoped |= !element.attributes.is_empty();
                let text = events.text()?;
                let parsed = complete_areas(&text);
                let (_, held) = scope.as_mut().unwrap();
                unscoped |= held.is_some() || parsed.is_none();
                *held = parsed;
                unscoped |= scope.as_ref().is_some_and(|(at, _)| *at != depth);
            }
            Some(XmlEvent::Start(element)) if element.name.is(X14_NAMESPACE, "sparklineGroups") => {
                sparklines.extend(super::sparkline::read_groups(events)?);
            }
            Some(XmlEvent::Start(element)) if element.name.is(X14_NAMESPACE, "dataValidation") => {
                unscoped |= collection_depth.is_some();
                validations.push(super::validation::read_x14(events, &element)?);
            }
            Some(XmlEvent::Start(element))
                if element.name.is(X14_NAMESPACE, "cfRule")
                    && element.attribute("type").is_some_and(|kind| kind == "iconSet" || CONDITIONS.contains(&kind))
                    && scope.as_ref().is_some_and(|(at, _)| *at == depth) =>
            {
                let read = if element.attribute("type") == Some("iconSet") {
                    ExtensionRule::read_icons(events, &element, ordinal)?
                } else {
                    ExtensionRule::read_condition(events, &element, ordinal)?
                };
                ordinal += 1;
                match read {
                    Some(rule) => block_rules.push(rule),
                    None => {
                        unread += 1;
                        others = true;
                    }
                }
            }
            Some(XmlEvent::Start(element)) if element.name.is(X14_NAMESPACE, "cfRule") => {
                conditional = true;
                others = true;
                unscoped |= scope.as_ref().is_none_or(|(at, _)| *at != depth);
                if element.attribute("type") != Some("dataBar") {
                    unread += 1;
                }
                rule_id = element.attribute("id").map(|id| id.trim().to_owned());
                ordinal += 1;
                depth += 1;
            }
            Some(XmlEvent::Start(element)) if element.name.is(X14_NAMESPACE, "dataBar") => {
                conditional = true;
                unscoped |= scope.is_none();
                if let Some(id) = rule_id.clone() {
                    bars.insert(id, DataBarExtension::read(&element));
                    bar_depth = Some(depth + 1);
                }
                depth += 1;
            }
            Some(XmlEvent::Start(element)) => {
                others = true;
                if bar_depth == Some(depth)
                    && let Some(bar) = rule_id.as_ref().and_then(|id| bars.get_mut(id))
                {
                    bar.part(&element);
                }
                unscoped |= collection_depth.is_some() && scope.is_none();
                depth += 1;
            }
            Some(XmlEvent::End(_)) => {
                if scope.as_ref().is_some_and(|(at, _)| *at == depth) {
                    let alone = !block_rules.is_empty() && !others;
                    if let Some((_, Some(areas))) = scope.take() {
                        rules.extend(block_rules.drain(..).map(|rule| ExtensionRule { areas: areas.clone(), ..rule }));
                        if !alone {
                            conditional = true;
                            ranges.extend(areas);
                        }
                    } else {
                        unread += block_rules.drain(..).len();
                        unscoped = true;
                    }
                }
                if bar_depth == Some(depth) {
                    bar_depth = None;
                }
                if collection_depth == Some(depth) {
                    collection_depth = None;
                }
                depth -= 1;
            }
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("the part ends inside extLst")),
        }
    }
    conditional |= unscoped;
    let ranges = (!unscoped && !ranges.is_empty()).then_some(ranges);
    Ok((unread, conditional, ranges))
}

/// The blocks with each data bar's lengths and fill taken from Excel 2010's extension when it
/// holds the bar's rule.
pub(crate) fn with_extensions(
    mut blocks: Vec<ConditionalFormat>,
    bars: &BTreeMap<String, DataBarExtension>,
) -> Vec<ConditionalFormat> {
    for rule in blocks.iter_mut().flat_map(|block| block.rules.iter_mut()) {
        if let (Some(bar), Some(id)) = (rule.data_bar.as_mut(), rule.extension_id.as_ref())
            && let Some(extension) = bars.get(id)
        {
            extension.apply(bar);
        }
    }
    blocks
}
