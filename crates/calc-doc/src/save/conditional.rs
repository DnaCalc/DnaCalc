//! Conditional-rule source preservation, editing and serialization through one XML route.
use super::{
    SaveRefusal,
    conditional_bars::{self, BarFill, attribute_text},
    reader::Reader,
    text::{RawTag, Splice, xstring, xstring_attribute},
};
use crate::{
    load::{self, BarExtension, Events, MAIN_NAMESPACE, conditional::X14_NAMESPACE},
    xml::{XmlEvent, XmlLimits, XmlPart},
};
use std::collections::BTreeSet;
use calc_doc_model::{
    ConditionalRuleSource, StyleColor,
    value::{CellKey, GridArea, SheetId},
};

pub(super) fn sqref(areas: &[GridArea]) -> String {
    areas
        .iter()
        .map(|a| {
            let first = super::text::a1(a.first().row(), a.first().column());
            if a.cell_count() == 1 {
                first
            } else {
                format!(
                    "{first}:{}",
                    super::text::a1(a.last().row(), a.last().column())
                )
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Capture one source fragment per standard rule, including its original namespace context.
pub(crate) fn sources(
    xml: &XmlPart,
    sheet: SheetId,
) -> Result<Vec<ConditionalRuleSource>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let (_, root) = reader.root("worksheet")?;
    let root_tag = RawTag::parse(&xml.bytes()[root.0..root.1]);
    let opening = root_tag.rebuilt(&[], false);
    let closing = format!("</{}worksheet>", String::from_utf8_lossy(root_tag.prefix()));
    let mut held = Vec::new();
    let mut extensions = Vec::new();
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(e) = event else {
            continue;
        };
        if e.name.is(MAIN_NAMESPACE, "conditionalFormatting") {
            let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
            let start = tag.rebuilt(&[], false);
            let end = format!(
                "</{}conditionalFormatting>",
                String::from_utf8_lossy(tag.prefix())
            );
            let mut rule_parts = Vec::new();
            let mut container = Vec::new();
            loop {
                match reader.expect()? {
                    (XmlEvent::Start(child), at) => {
                        let tail = reader.element_end()?;
                        if child.name.is(MAIN_NAMESPACE, "cfRule") {
                            rule_parts.push(xml.bytes()[at.0..tail].to_vec());
                        } else {
                            container.extend_from_slice(&xml.bytes()[at.0..tail]);
                        }
                    }
                    (XmlEvent::End(_), _) => break,
                    _ => {}
                }
            }
            for rule in rule_parts {
                let mut fragment = opening.clone();
                fragment.extend_from_slice(&start);
                fragment.extend_from_slice(&rule);
                fragment.extend_from_slice(&container);
                fragment.extend_from_slice(end.as_bytes());
                held.push(fragment);
            }
        } else if e.name.is(MAIN_NAMESPACE, "extLst") {
            let end = reader.element_end()?;
            extensions.extend_from_slice(&xml.bytes()[span.0..end]);
        } else {
            // Only worksheet children carry worksheet rules and rule extensions.
            // In particular, AutoFilter has its own unrelated extension list.
            reader.element_end()?;
        }
    }
    let only_there = parse_sheet(xml)
        .map_err(|detail| SaveRefusal::InvalidPart { part: xml.name().into(), detail })?
        .1;
    let written = if only_there.is_empty() {
        Vec::new()
    } else {
        super::reader::element_sources(xml, |element| element.name.is(X14_NAMESPACE, "cfRule"))?
    };
    held.into_iter()
        .map(|mut fragment| {
            fragment.extend_from_slice(&extensions);
            fragment.extend_from_slice(closing.as_bytes());
            let part = XmlPart::new(
                "conditional-source.xml".into(),
                fragment.clone(),
                XmlLimits::default(),
            );
            let blocks = parse(&part).map_err(|detail| SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail,
            })?;
            let block = blocks.first().ok_or_else(|| SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail: "empty conditional source".into(),
            })?;
            let rule = &block.rules[0];
            let areas = block
                .areas
                .iter()
                .filter_map(|&(t, l, b, r)| {
                    GridArea::new(
                        CellKey::new(sheet, t, l).ok()?,
                        CellKey::new(sheet, b, r).ok()?,
                    )
                    .ok()
                })
                .collect();
            Ok(ConditionalRuleSource {
                source: fragment.clone().into(),
                areas,
                priority: rule.priority,
                stop: rule.stop_if_true,
                formulas: rule.formulas.clone(),
                threshold_formulas: threshold_formulas(&XmlPart::new(
                    "conditional-threshold-source.xml".into(),
                    fragment.clone(),
                    XmlLimits::default(),
                ))?,
                authored: false,
                serial: Default::default(),
            })
        })
        .chain(only_there.iter().map(|rule| extension_source(rule, written.get(rule.ordinal), sheet)))
        .collect()
}

/// A rule of the extension list, written as a rule of the worksheet. A condition keeps its own format (`x14:dxf`), by
/// which saving knows where it belongs. `written` is the element of the file.
fn extension_source(
    extension: &load::conditional::ExtensionRule, written: Option<&Vec<u8>>, sheet: SheetId,
) -> Result<ConditionalRuleSource, SaveRefusal> {
    let areas: Vec<GridArea> = extension.areas.iter()
        .filter_map(|&(t, l, b, r)| GridArea::new(CellKey::new(sheet, t, l).ok()?, CellKey::new(sheet, b, r).ok()?).ok())
        .collect();
    let rule = &extension.rule;
    let mut source = format!("<worksheet xmlns=\"{MAIN_NAMESPACE}\"><conditionalFormatting sqref=\"{}\"><cfRule{}>", sqref(&areas), attributes(rule)).into_bytes();
    if let Some(icons) = &rule.icon_set {
        let thresholds: String = icons.thresholds.iter().map(|at| {
            let value = at.value.as_deref().map(|value| format!(" val={}", quoted(value))).unwrap_or_default();
            format!("<cfvo type=\"{}\"{value}{}/>", at.kind, if at.gte { "" } else { " gte=\"0\"" })
        }).collect();
        source.extend(format!(
            "<iconSet iconSet=\"{}\" reverse=\"{}\" showValue=\"{}\">{thresholds}{}</iconSet>",
            icons.name, u8::from(icons.reverse), u8::from(icons.show_value), chosen_icons(&icons.icons),
        ).as_bytes());
    } else {
        for formula in &rule.formulas {
            write_formula(b"", formula, &mut source);
        }
        let own = match written {
            Some(written) => {
                let part = XmlPart::new("conditional-extension.xml".into(), written.clone(), XmlLimits::default());
                own_format(&part)?
            }
            None => None,
        };
        source.extend(own.unwrap_or_else(|| format!("<x14:dxf xmlns:x14=\"{X14_NAMESPACE}\"/>").into_bytes()));
    }
    source.extend(b"</cfRule></conditionalFormatting></worksheet>");
    Ok(ConditionalRuleSource {
        threshold_formulas: threshold_formulas(&XmlPart::new(
            "conditional-threshold-source.xml".into(), source.clone(), XmlLimits::default(),
        ))?,
        source: source.into(),
        areas,
        priority: rule.priority,
        stop: rule.stop_if_true,
        formulas: rule.formulas.clone(),
        authored: false,
        serial: Default::default(),
    })
}

/// The format that a rule of the extension list holds, with the namespaces it needs.
fn own_format(part: &XmlPart) -> Result<Option<Vec<u8>>, SaveRefusal> {
    Ok(super::reader::element_sources(part, |element| element.name.is(X14_NAMESPACE, "dxf"))?.into_iter().next())
}

fn quoted(text: &str) -> String {
    let mut out = Vec::new();
    xstring_attribute(&text.encode_utf16().collect::<Vec<_>>(), &mut out);
    String::from_utf8(out).expect("an escaped attribute is UTF-8")
}

/// What the start tag of a rule says, without the number of its format.
pub(super) fn attributes(rule: &load::ConditionalRule) -> String {
    let mut out = format!(" type={} priority=\"{}\"", quoted(&rule.kind), rule.priority);
    for (on, text) in [
        (rule.stop_if_true, " stopIfTrue=\"1\""), (rule.percent, " percent=\"1\""), (rule.bottom, " bottom=\"1\""),
        (!rule.above_average, " aboveAverage=\"0\""), (rule.equal_average, " equalAverage=\"1\""),
    ] {
        if on {
            out.push_str(text);
        }
    }
    for (name, value) in [("operator", &rule.operator), ("text", &rule.text), ("timePeriod", &rule.time_period)] {
        if let Some(value) = value {
            out.push_str(&format!(" {name}={}", quoted(value)));
        }
    }
    for (name, value) in [("rank", rule.rank), ("stdDev", rule.std_dev)] {
        if let Some(value) = value {
            out.push_str(&format!(" {name}=\"{value}\""));
        }
    }
    out
}

/// Materialize the editable fields while retaining the source rule's other fields and extensions.
pub(crate) fn materialize(source: &ConditionalRuleSource) -> Result<XmlPart, SaveRefusal> {
    let xml = XmlPart::new(
        "conditional-source.xml".into(),
        source.source.to_vec(),
        XmlLimits::default(),
    );
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    let mut formula_index = 0usize;
    let mut threshold_index = 0usize;
    let mut in_rule = false;
    let mut formula_prefix = Vec::new();
    let mut empty_rule = false;
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "conditionalFormatting") => {
                let value = sqref(&source.areas);
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                splice.replace(
                    span,
                    &tag.rebuilt(&[("sqref", Some(&value))], tag.is_empty()),
                );
            }
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "cfRule") => {
                in_rule = true;
                let priority = source.priority.to_string();
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                formula_prefix = tag.prefix().to_vec();
                empty_rule = tag.is_empty();
                splice.replace(
                    span,
                    &tag.rebuilt(
                        &[
                            ("priority", Some(&priority)),
                            ("stopIfTrue", Some(if source.stop { "1" } else { "0" })),
                        ],
                        false,
                    ),
                );
            }
            XmlEvent::Start(e)
                if in_rule
                    && e.name.is(MAIN_NAMESPACE, "cfvo")
                    && holds_formula(&e) =>
            {
                let value = source
                    .threshold_formulas
                    .get(threshold_index)
                    .ok_or_else(|| reader.invalid("A conditional threshold formula is missing"))?;
                threshold_index += 1;
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                splice.replace(
                    span,
                    &tag.rebuilt_xstring(
                        "val",
                        &value.encode_utf16().collect::<Vec<_>>(),
                        tag.is_empty(),
                    ),
                );
            }
            XmlEvent::Start(e) if in_rule && e.name.is(MAIN_NAMESPACE, "formula") => {
                let end = reader.element_end()?;
                let mut replacement = Vec::new();
                if let Some(formula) = source.formulas.get(formula_index) {
                    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                    replacement.extend(tag.rebuilt(&[], false));
                    xstring(
                        &formula.encode_utf16().collect::<Vec<_>>(),
                        &mut replacement,
                    );
                    replacement.extend_from_slice(b"</");
                    replacement.extend_from_slice(tag.prefix());
                    replacement.extend_from_slice(b"formula>");
                }
                formula_index += 1;
                splice.replace((span.0, end), &replacement);
            }
            XmlEvent::End(e) if in_rule && e.is(MAIN_NAMESPACE, "cfRule") => {
                let mut replacement = Vec::new();
                for formula in source.formulas.iter().skip(formula_index) {
                    write_formula(&formula_prefix, formula, &mut replacement);
                }
                if empty_rule {
                    replacement.extend_from_slice(b"</");
                    replacement.extend_from_slice(&formula_prefix);
                    replacement.extend_from_slice(b"cfRule>");
                }
                splice.replace((span.0, span.0), &replacement);
                in_rule = false;
            }
            _ => {}
        }
    }
    if threshold_index != source.threshold_formulas.len() {
        return Err(reader.invalid("A conditional threshold formula has no source field"));
    }
    Ok(xml.with_bytes(splice.finish()))
}
fn write_formula(prefix: &[u8], text: &str, out: &mut Vec<u8>) {
    out.push(b'<');
    out.extend_from_slice(prefix);
    out.extend_from_slice(b"formula>");
    xstring(&text.encode_utf16().collect::<Vec<_>>(), out);
    out.extend_from_slice(b"</");
    out.extend_from_slice(prefix);
    out.extend_from_slice(b"formula>");
}

fn parse(xml: &XmlPart) -> Result<Vec<load::ConditionalFormat>, String> {
    Ok(parse_sheet(xml)?.0)
}

/// The worksheet's rules, and the rules that only its extension list holds.
fn parse_sheet(xml: &XmlPart) -> Result<(Vec<load::ConditionalFormat>, Vec<load::conditional::ExtensionRule>), String> {
    let mut events = Events::new(xml);
    let mut blocks = Vec::new();
    let mut extensions = std::collections::BTreeMap::new();
    let mut icons = Vec::new();
    while let Some(event) = events.next().map_err(|e| e.to_string())? {
        if let XmlEvent::Start(e) = event {
            if e.name.is(MAIN_NAMESPACE, "conditionalFormatting") {
                blocks.push(
                    load::conditional::read_block(&mut events, &e).map_err(|e| e.to_string())?,
                );
            } else if e.name.is(MAIN_NAMESPACE, "extLst") {
                load::conditional::read_extensions(&mut events, &mut extensions, &mut icons, &mut Vec::new(), &mut Vec::new())
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    for block in &mut blocks {
        for rule in &mut block.rules {
            if let Some(ext) = rule.extension_id.as_ref().and_then(|id| extensions.get(id)) {
                if let Some(bar) = rule.data_bar.as_mut() {
                    ext.apply(bar);
                }
            }
        }
    }
    Ok((blocks, icons))
}

/// Convert an authored conditional rule to its worksheet representation.
pub fn conditional_rule(source: &ConditionalRuleSource) -> Result<load::ConditionalRule, String> {
    // Materialization writes current priority/stop fields. Preserve the original spelling's
    // validity before those defaults can conceal an unread imported value or formula count.
    let original = XmlPart::new(
        "conditional-original.xml".into(),
        source.source.to_vec(),
        XmlLimits::default(),
    );
    let unread = parse(&original)?
        .into_iter()
        .any(|b| b.unread_container || b.rules.iter().any(|r| r.unread));
    let xml = materialize(source).map_err(|e| e.to_string())?;
    let mut rule = parse(&xml)?
        .into_iter()
        .flat_map(|b| b.rules)
        .next()
        .ok_or_else(|| "No conditional rule was read".to_owned())?;
    rule.unread |= unread;
    Ok(rule)
}

/// A color scale, data bar or icon set to write as a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VisualRule {
    /// Two or three thresholds with their RGB colors.
    ColorScale(Vec<(VisualThreshold, [u8; 3])>),
    /// A bar between two thresholds, with or without the cell's value. Without a `fill` it is a gradient, and the
    /// file says nothing of values below zero.
    DataBar { low: VisualThreshold, high: VisualThreshold, rgb: [u8; 3], show_value: bool, fill: Option<BarFill> },
    /// A color scale with colors as a file has them.
    ColorScaleAt(Vec<(VisualThreshold, StyleColor)>),
    /// A data bar with everything a file says of it.
    DataBarAt(Box<BarRule>),
    /// One of Excel's sets, whose icons split the range in equal shares.
    IconSet { name: String, reverse: bool, show_value: bool },
    /// The same with a threshold for each icon, and whether the icon starts at the threshold (`true`) or above it.
    /// `icons` are the icons chosen one by one, as in [`IconSet::icons`](load::IconSet::icons), or nothing.
    IconSetAt { name: String, reverse: bool, show_value: bool, thresholds: Vec<(VisualThreshold, bool)>, icons: Vec<(String, u8)> },
}

/// The formula Excel stores with a `timePeriod` rule whose first cell is `at`. An unknown period reads as today.
pub fn period_formula(period: &str, at: &str) -> String {
    match period {
        "yesterday" => "FLOOR(A1,1)=TODAY()-1",
        "tomorrow" => "FLOOR(A1,1)=TODAY()+1",
        "last7Days" => "AND(TODAY()-FLOOR(A1,1)<=6,FLOOR(A1,1)<=TODAY())",
        "thisWeek" => "AND(TODAY()-ROUNDDOWN(A1,0)<=WEEKDAY(TODAY())-1,ROUNDDOWN(A1,0)-TODAY()<=7-WEEKDAY(TODAY()))",
        "lastWeek" => "AND(TODAY()-ROUNDDOWN(A1,0)>=(WEEKDAY(TODAY())),TODAY()-ROUNDDOWN(A1,0)<(WEEKDAY(TODAY())+7))",
        "nextWeek" => "AND(ROUNDDOWN(A1,0)-TODAY()>(7-WEEKDAY(TODAY())),ROUNDDOWN(A1,0)-TODAY()<(15-WEEKDAY(TODAY())))",
        "thisMonth" => "AND(MONTH(A1)=MONTH(TODAY()),YEAR(A1)=YEAR(TODAY()))",
        "lastMonth" => "AND(MONTH(A1)=MONTH(EDATE(TODAY(),0-1)),YEAR(A1)=YEAR(EDATE(TODAY(),0-1)))",
        "nextMonth" => "AND(MONTH(A1)=MONTH(EDATE(TODAY(),0+1)),YEAR(A1)=YEAR(EDATE(TODAY(),0+1)))",
        _ => "FLOOR(A1,1)=TODAY()",
    }
    .replace("A1", at)
}

/// A data bar as a file has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarRule {
    pub low: VisualThreshold,
    pub high: VisualThreshold,
    pub color: StyleColor,
    pub show_value: bool,
    /// The shortest and the longest bar, in percent of the cell.
    pub lengths: (u32, u32),
    pub gradient: bool,
    /// `None` for a bar of Excel 2007. The thresholds say whether an end is automatic.
    pub extension: Option<BarExtension>,
}

/// Icons chosen one by one, as a rule's own part holds them (`x14:cfIcon`).
fn chosen_icons(icons: &[(String, u8)]) -> String {
    icons.iter().map(|(set, at)| format!("<x14:cfIcon xmlns:x14=\"{X14_NAMESPACE}\" iconSet=\"{set}\" iconId=\"{at}\"/>")).collect()
}

/// How many icons a set of that name has.
pub fn icon_count(name: &str) -> Option<usize> {
    icon_shares(name).map(<[u8]>::len)
}

/// Excel's starting thresholds for a set, in percent.
fn icon_shares(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "3Arrows" | "3ArrowsGray" | "3Flags" | "3TrafficLights1" | "3TrafficLights2" | "3Signs" | "3Symbols"
        | "3Symbols2" | "3Stars" | "3Triangles" => &[0, 33, 67],
        "4Arrows" | "4ArrowsGray" | "4RedToBlack" | "4Rating" | "4TrafficLights" => &[0, 25, 50, 75],
        "5Arrows" | "5ArrowsGray" | "5Rating" | "5Quarters" | "5Boxes" => &[0, 20, 40, 60, 80],
        _ => return None,
    })
}

/// A threshold: its `cfvo` type and the number it takes, if any, as the file writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VisualThreshold {
    Lowest,
    Highest,
    /// Excel's own end of a data bar with a [`BarFill`]: zero, or the values' end beyond it.
    Automatic,
    Number(String),
    Percent(String),
    Percentile(String),
    /// A formula, without its equals sign.
    Formula(String),
}

/// Creates a rule that formats all cells by their values.
pub fn new_visual_rule(areas: Vec<GridArea>, rule: &VisualRule) -> Result<ConditionalRuleSource, String> {
    let threshold = |at: &VisualThreshold| {
        let (kind, value) = match at {
            VisualThreshold::Automatic => return Err("Only a data bar with a solid or gradient fill has automatic ends".into()),
            VisualThreshold::Lowest => return Ok("<cfvo type=\"min\"/>".to_owned()),
            VisualThreshold::Highest => return Ok("<cfvo type=\"max\"/>".to_owned()),
            VisualThreshold::Number(value) => ("num", value),
            VisualThreshold::Percent(value) => ("percent", value),
            VisualThreshold::Percentile(value) => ("percentile", value),
            VisualThreshold::Formula(value) => ("formula", value),
        };
        if crate::load::conditional::threshold_formula(kind, value).is_some() {
            return Ok(format!("<cfvo type=\"{kind}\" val=\"{}\"/>", attribute_text(value)));
        }
        let number = value.parse::<f64>().ok().filter(|number| number.is_finite());
        if !number.is_some_and(|number| kind == "num" || (0.0..=100.0).contains(&number)) {
            return Err("Enter a number, and a percentage from 0 to 100".to_owned());
        }
        Ok(format!("<cfvo type=\"{kind}\" val=\"{value}\"/>"))
    };
    let color = |[red, green, blue]: [u8; 3]| format!("<color rgb=\"FF{red:02X}{green:02X}{blue:02X}\"/>");
    let (kind, body) = match rule {
        VisualRule::ColorScale(points) => {
            if !matches!(points.len(), 2 | 3) {
                return Err("A color scale has two or three colors".into());
            }
            let thresholds = points.iter().map(|(at, _)| threshold(at)).collect::<Result<String, _>>()?;
            let colors: String = points.iter().map(|(_, rgb)| color(*rgb)).collect();
            ("colorScale", format!("<colorScale>{thresholds}{colors}</colorScale>"))
        }
        VisualRule::ColorScaleAt(points) => {
            if !matches!(points.len(), 2 | 3) {
                return Err("A color scale has two or three colors".into());
            }
            let thresholds = points.iter().map(|(at, _)| threshold(at)).collect::<Result<String, _>>()?;
            let colors: String = points.iter().map(|(_, color)| conditional_bars::color_xml("color", color)).collect();
            ("colorScale", format!("<colorScale>{thresholds}{colors}</colorScale>"))
        }
        VisualRule::DataBarAt(look) => {
            let extended = look.extension.is_some();
            let plain = |at: &VisualThreshold, end| threshold(if extended && *at == VisualThreshold::Automatic { &end } else { at });
            let bar = format!("<dataBar minLength=\"{}\" maxLength=\"{}\" showValue=\"{}\">{}{}{}</dataBar>",
                look.lengths.0, look.lengths.1, u8::from(look.show_value), plain(&look.low, VisualThreshold::Lowest)?,
                plain(&look.high, VisualThreshold::Highest)?, conditional_bars::color_xml("color", &look.color));
            let Some(extension) = &look.extension else {
                return visual_source(areas, "dataBar", &bar, "");
            };
            let end = |at: &VisualThreshold, automatic| conditional_bars::extended_end(at, automatic);
            let (rule, list) = conditional_bars::written(look, extension, &end(&look.low, "autoMin"), &end(&look.high, "autoMax"));
            return visual_source(areas, "dataBar", &(bar + &rule), &list);
        }
        VisualRule::DataBar { low, high, rgb, show_value, fill } => {
            // An older reader of the file takes the lowest and highest value for an automatic end.
            let plain = |at: &VisualThreshold, end| threshold(if fill.is_some() && *at == VisualThreshold::Automatic { &end } else { at });
            let bar = format!("<dataBar minLength=\"0\" maxLength=\"100\" showValue=\"{}\">{}{}{}</dataBar>",
                u8::from(*show_value), plain(low, VisualThreshold::Lowest)?, plain(high, VisualThreshold::Highest)?, color(*rgb));
            let Some(fill) = fill else {
                return visual_source(areas, "dataBar", &bar, "");
            };
            let [red, green, blue] = rgb;
            let (rule, list) = conditional_bars::authored(
                *fill, &format!("FF{red:02X}{green:02X}{blue:02X}"), &conditional_bars::extended_end(low, "autoMin"), &conditional_bars::extended_end(high, "autoMax"));
            return visual_source(areas, "dataBar", &(bar + &rule), &list);
        }
        VisualRule::IconSet { name, reverse, show_value } => {
            let shares = icon_shares(name).ok_or("Choose one of the listed icon sets")?;
            let thresholds: String = shares.iter().map(|share| format!("<cfvo type=\"percent\" val=\"{share}\"/>")).collect();
            ("iconSet", format!("<iconSet iconSet=\"{name}\" reverse=\"{}\" showValue=\"{}\">{thresholds}</iconSet>",
                u8::from(*reverse), u8::from(*show_value)))
        }
        VisualRule::IconSetAt { name, reverse, show_value, thresholds, icons } => {
            if icon_count(name) != Some(thresholds.len()) || !icons.is_empty() && icons.len() != thresholds.len() {
                return Err("An icon set has a threshold for each icon".into());
            }
            let thresholds = thresholds.iter()
                .map(|(at, includes)| Ok(threshold(at)?.replace("/>", if *includes { "/>" } else { " gte=\"0\"/>" })))
                .collect::<Result<String, String>>()?;
            ("iconSet", format!("<iconSet iconSet=\"{name}\" reverse=\"{}\" showValue=\"{}\">{thresholds}{}</iconSet>",
                u8::from(*reverse), u8::from(*show_value), chosen_icons(icons)))
        }
    };
    visual_source(areas, kind, &body, "")
}

/// `list` is the worksheet's extension list for the rule, or nothing.
fn visual_source(areas: Vec<GridArea>, kind: &str, body: &str, list: &str) -> Result<ConditionalRuleSource, String> {
    if areas.is_empty() {
        return Err("Choose a rule range".into());
    }
    let source=format!("<worksheet xmlns=\"{MAIN_NAMESPACE}\"><conditionalFormatting xmlns=\"{MAIN_NAMESPACE}\" sqref=\"{}\"><cfRule type=\"{kind}\" priority=\"1\">{body}</cfRule></conditionalFormatting>{list}</worksheet>",sqref(&areas)).into_bytes();
    let threshold_formulas = threshold_formulas(&XmlPart::new("conditional-new.xml".into(), source.clone(), XmlLimits::default()))
        .map_err(|error| error.to_string())?;
    Ok(ConditionalRuleSource {
        source: source.into(),
        areas,
        priority: 1,
        stop: false,
        formulas: Vec::new(),
        threshold_formulas,
        authored: true,
        serial: Default::default(),
    })
}

/// Creates one of the supported visual rules, with original application artwork supplied by UI.
pub fn new_conditional_rule(
    areas: Vec<GridArea>,
    kind: &str,
    color: &str,
) -> Result<ConditionalRuleSource, String> {
    if areas.is_empty() || color.len() != 6 || !color.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Choose a range and a six-digit RGB colour".into());
    }
    let body=match kind {
        "dataBar"=>format!("<dataBar minLength=\"0\" maxLength=\"100\"><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF{color}\"/></dataBar>"),
        "colorScale"=>format!("<colorScale><cfvo type=\"min\"/><cfvo type=\"percentile\" val=\"50\"/><cfvo type=\"max\"/><color rgb=\"FFF2F4F8\"/><color rgb=\"FFCFDEEB\"/><color rgb=\"FF{color}\"/></colorScale>"),
        "iconSet"=>"<iconSet iconSet=\"3Arrows\"><cfvo type=\"percent\" val=\"0\"/><cfvo type=\"percent\" val=\"33\"/><cfvo type=\"percent\" val=\"67\"/></iconSet>".into(),
        _=>return Err("This rule type cannot be authored yet (dc-971p)".into())
    };
    visual_source(areas, kind, &body, "")
}

/// A standard non-visual rule, whose formulas have already passed the host formula route.
/// `operator` is what the kind tests with: a comparison, the text of `containsText`, the period of `timePeriod`.
pub fn new_condition_rule(
    areas: Vec<GridArea>,
    kind: &str,
    operator: &str,
    formulas: Vec<String>,
    rank: u32,
    percent: bool,
    dxf: u32,
) -> Result<ConditionalRuleSource, String> {
    let (kind, extra) = match kind {
        "cellIs" => {
            if !matches!(
                operator,
                "between"
                    | "notBetween"
                    | "equal"
                    | "notEqual"
                    | "greaterThan"
                    | "lessThan"
                    | "greaterThanOrEqual"
                    | "lessThanOrEqual"
            ) {
                return Err("Choose a supported comparison".into());
            }
            let count = if matches!(operator, "between" | "notBetween") {
                2
            } else {
                1
            };
            if formulas.len() != count {
                return Err(format!("This comparison needs {count} formula(s)"));
            }
            (kind, format!(" operator=\"{operator}\""))
        }
        "expression" | "containsBlanks" | "notContainsBlanks" | "containsErrors" | "notContainsErrors" if formulas.len() == 1 => {
            (kind, String::new())
        }
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" if formulas.len() == 1 => {
            let mut text = Vec::new();
            super::text::xstring_attribute(&operator.encode_utf16().collect::<Vec<_>>(), &mut text);
            let text = String::from_utf8(text).expect("XML writer emits UTF-8");
            let operator = if kind == "notContainsText" { "notContains" } else { kind };
            (kind, format!(" operator=\"{operator}\" text={text}"))
        }
        "timePeriod" if formulas.len() == 1 && operator.bytes().all(|b| b.is_ascii_alphanumeric()) => {
            (kind, format!(" timePeriod=\"{operator}\""))
        }
        "top10" | "bottom10"
            if formulas.is_empty() && (1..=if percent { 100 } else { 1000 }).contains(&rank) =>
        {
            (
                "top10",
                format!(
                    " rank=\"{rank}\" percent=\"{}\" bottom=\"{}\"",
                    u8::from(percent),
                    u8::from(kind == "bottom10")
                ),
            )
        }
        "aboveAverage" | "belowAverage" if formulas.is_empty() => (
            "aboveAverage",
            format!(" aboveAverage=\"{}\"{}", u8::from(kind == "aboveAverage"), match operator {
                "orEqual" => " equalAverage=\"1\"".to_owned(),
                "stdDev" if (1..=3).contains(&rank) => format!(" stdDev=\"{rank}\""),
                "stdDev" => return Err("Choose 1 to 3 standard deviations".into()),
                _ => String::new(),
            }),
        ),
        "duplicateValues" | "uniqueValues" if formulas.is_empty() => (kind, String::new()),
        _ => {
            return Err(
                "Choose a supported rule and its required formulas or rank (dc-971p)".into(),
            );
        }
    };
    if areas.is_empty() {
        return Err("Choose a rule range".into());
    }
    let mut body = Vec::new();
    for formula in &formulas {
        write_formula(b"", formula, &mut body);
    }
    let body = String::from_utf8(body).expect("XML writer emits UTF-8");
    let source=format!("<worksheet xmlns=\"{MAIN_NAMESPACE}\"><conditionalFormatting sqref=\"{}\"><cfRule type=\"{kind}\" dxfId=\"{dxf}\" priority=\"1\"{extra}>{body}</cfRule></conditionalFormatting></worksheet>",sqref(&areas)).into_bytes();
    Ok(ConditionalRuleSource {
        source: source.into(),
        areas,
        priority: 1,
        stop: false,
        formulas,
        threshold_formulas: Vec::new(),
        authored: true,
        serial: Default::default(),
    })
}

/// Replaces standard blocks in the same worksheet, retaining all unrelated elements.
pub(super) fn rewrite(
    xml: &XmlPart,
    rules: &[ConditionalRuleSource],
) -> Result<Vec<u8>, SaveRefusal> {
    let (bytes, bars, replaced) = rewrite_rules(xml, rules)?;
    bars.write(&xml.with_bytes(bytes), &replaced)
}

fn rewrite_rules(
    xml: &XmlPart,
    rules: &[ConditionalRuleSource],
) -> Result<(Vec<u8>, conditional_bars::Bars, BTreeSet<String>), SaveRefusal> {
    let (held, icons) = parse_sheet(xml)
        .map_err(|detail| SaveRefusal::InvalidPart {
            part: xml.name().into(),
            detail,
        })?;
    if held.iter().any(|b| b.unread_container) {
        return Err(SaveRefusal::InvalidPart {
            part: xml.name().into(),
            detail: "Conditional container extensions cannot be rewritten (dc-971p)".into(),
        });
    }
    let ids = held.iter().flat_map(|block| &block.rules).filter_map(|rule| rule.extension_id.clone())
        .chain(icons.into_iter().map(|rule| rule.id)).collect();
    let mut replacement = Vec::new();
    let mut bars = conditional_bars::Bars::default();
    for source in rules {
        let part = materialize(source)?;
        let blocks = parse(&part)
            .map_err(|detail| SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail,
            })?;
        if let Some((rule, icons)) = blocks.iter().flat_map(|block| &block.rules)
            .find_map(|rule| rule.icon_set.as_ref().filter(|icons| icons.is_extension()).map(|icons| (rule, icons)))
        {
            bars.add_icons(rule, icons, &sqref(&source.areas));
            continue;
        }
        if let Some(rule) = blocks.iter().flat_map(|block| &block.rules).find(|rule| rule.format.is_some())
            && let Some(format) = own_format(&part)?
        {
            bars.add_condition(rule, &format, &sqref(&source.areas));
            continue;
        }
        let extension = blocks.iter().flat_map(|block| &block.rules).find_map(|rule| rule.extension_id.as_deref());
        let renamed = match extension {
            // The bar's ends by formula stand in the extension too, and there as they were when the rule was read.
            Some(id) => {
                let before = threshold_formulas(&XmlPart::new(xml.name().into(), source.source.to_vec(), XmlLimits::default()))?;
                bars.take(&part, id, &sqref(&source.areas), before.iter().map(String::as_str).zip(source.threshold_formulas.iter().map(String::as_str)))?
            }
            None => None,
        };
        if blocks.iter().any(|b| b.unread_container) {
            return Err(SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail: "Conditional container extensions cannot be rewritten (dc-971p)".into(),
            });
        }
        let mut reader = Reader::new(&part);
        let (_, root_span) = reader.root("worksheet")?;
        let root = RawTag::parse(&part.bytes()[root_span.0..root_span.1]);
        while let Some((event, span)) = reader.next()? {
            if let XmlEvent::Start(e) = event
                && e.name.is(MAIN_NAMESPACE, "conditionalFormatting")
            {
                let end = reader.element_end()?;
                let tag = RawTag::parse(&part.bytes()[span.0..span.1]);
                replacement.extend_from_slice(&tag.with_inherited_namespaces(&root));
                let body = &part.bytes()[span.1..end];
                match &renamed {
                    Some((from, to)) => replacement.extend(conditional_bars::renamed(body, from, to)),
                    None => replacement.extend_from_slice(body),
                }
            }
        }
    }
    let mut reader = Reader::new(xml);
    let (_, span) = reader.root("worksheet")?;
    let root = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let mut splice = Splice::new(xml.bytes());
    if root.is_empty() {
        let mut body = root.rebuilt(&[], false);
        body.extend_from_slice(&replacement);
        body.extend_from_slice(
            format!("</{}worksheet>", String::from_utf8_lossy(root.prefix())).as_bytes(),
        );
        splice.replace(span, &body);
        return Ok((splice.finish(), bars, ids));
    }
    let mut inserted = false;
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "conditionalFormatting") => {
                let end = reader.element_end()?;
                splice.replace(
                    (span.0, end),
                    if inserted {
                        &[]
                    } else {
                        inserted = true;
                        &replacement
                    },
                );
            }
            // ECMA-376 worksheet order: after merges/phonetics and before validations/hyperlinks.
            XmlEvent::Start(e)
                if !inserted
                    && e.name.namespace.as_deref() == Some(MAIN_NAMESPACE)
                    && matches!(
                        e.name.local.as_ref(),
                        "dataValidations"
                            | "hyperlinks"
                            | "printOptions"
                            | "pageMargins"
                            | "pageSetup"
                            | "headerFooter"
                            | "rowBreaks"
                            | "colBreaks"
                            | "customProperties"
                            | "cellWatches"
                            | "ignoredErrors"
                            | "smartTags"
                            | "drawing"
                            | "legacyDrawing"
                            | "legacyDrawingHF"
                            | "picture"
                            | "oleObjects"
                            | "controls"
                            | "webPublishItems"
                            | "tableParts"
                            | "extLst"
                    ) =>
            {
                splice.replace((span.0, span.0), &replacement);
                inserted = true;
                reader.element_end()?;
            }
            XmlEvent::End(e) if !inserted && e.is(MAIN_NAMESPACE, "worksheet") => {
                splice.replace((span.0, span.0), &replacement);
                inserted = true;
            }
            XmlEvent::Start(_) => {
                // An insertion anchor belongs to the worksheet, never to a nested
                // element such as AutoFilter's visibility extension list.
                reader.element_end()?;
            }
            _ => {}
        }
    }
    Ok((splice.finish(), bars, ids))
}

/// Whether the value of a `cfvo` is a formula.
fn holds_formula(threshold: &crate::xml::XmlElement) -> bool {
    threshold.attribute("val").is_some_and(|value| {
        crate::load::conditional::threshold_formula(threshold.attribute("type").unwrap_or(""), value).is_some()
    })
}

fn threshold_formulas(xml: &XmlPart) -> Result<Vec<String>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut out = Vec::new();
    while let Some((event, _)) = reader.next()? {
        if let XmlEvent::Start(e) = event
            && e.name.is(MAIN_NAMESPACE, "cfvo")
            && holds_formula(&e)
            && let Some(value) = e.attribute("val")
        {
            out.push(String::from_utf16_lossy(&crate::load::strings::decode(
                value,
            )));
        }
    }
    Ok(out)
}
/// Copies retain unknown rule fields; revision identifiers belong to the original instance.
pub fn copied_conditional_source(
    rule: &ConditionalRuleSource,
) -> Result<ConditionalRuleSource, String> {
    let mut rule = ConditionalRuleSource { serial: Default::default(), ..rule.clone() };
    let xml = XmlPart::new(
        "conditional-copy.xml".into(),
        rule.source.to_vec(),
        XmlLimits::default(),
    );
    rule.source = super::reader::without_revision_ids(&xml)
        .map_err(|e| e.to_string())?
        .into();
    Ok(rule)
}
/// Convert a conditional rule and resolve its differential style for saving.
pub fn conditional_with_dxf(
    rule: &ConditionalRuleSource,
    id: u32,
) -> Result<ConditionalRuleSource, String> {
    let mut rule = rule.clone();
    let xml = XmlPart::new(
        "conditional-copy.xml".into(),
        rule.source.to_vec(),
        XmlLimits::default(),
    );
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    let value = id.to_string();
    while let Some((event, span)) = reader.next().map_err(|e| e.to_string())? {
        let XmlEvent::Start(e) = event else { continue };
        if e.name.is(MAIN_NAMESPACE, "cfRule") {
            let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
            splice.replace(
                span,
                &tag.rebuilt(&[("dxfId", Some(&value))], tag.is_empty()),
            );
        } else if e.name.is(X14_NAMESPACE, "dxf") {
            // The rule moves from the extension list to the worksheet, whose text rules have one formula.
            let end = reader.element_end().map_err(|e| e.to_string())?;
            splice.replace((span.0, end), &[]);
            if conditional_rule(&rule)?.kind != "cellIs" {
                rule.formulas.truncate(1);
            }
        }
    }
    rule.source = splice.finish().into();
    Ok(rule)
}
