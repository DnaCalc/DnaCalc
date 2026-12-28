//! The part of a data bar that a file keeps in the worksheet's extension list (dc-coi23): the bar's fill, its line
//! and the bars below zero. The rule in the worksheet names it by an id (`x14:id`). The list also holds the whole
//! rule for an icon set of Excel 2010 (dc-q4i5y).
use super::{
    SaveRefusal,
    reader::{Reader, element_sources},
    conditional::{BarRule, VisualThreshold},
    text::{RawTag, Splice, xstring},
};
use crate::{
    load::{BarAxis, BarExtension, ConditionalRule, IconSet, MAIN_NAMESPACE},
    xml::{XmlEvent, XmlPart},
};
use calc_doc_model::StyleColor;
use std::collections::BTreeSet;

const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const XM: &str = "http://schemas.microsoft.com/office/excel/2006/main";
const RULES_EXT: &str = "{78C0D931-6437-407d-A8EE-F0AAD7539E65}";
const RULE_ID_EXT: &str = "{B025F937-C7B1-47D3-B67F-A62EFF666E3E}";
/// The id of a rule that no file holds yet. Saving gives each such rule its own.
const UNSAVED: &str = "{D4A00000-0000-4000-8000-000000000000}";

/// How a data bar is filled, as Excel's gallery offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarFill {
    /// A gradient with a line around it in the bar's color.
    Gradient,
    /// One color, without a line.
    Solid,
}

/// What a new rule holds for its bar's extension: the end of the `cfRule`, and the worksheet's extension list. The
/// values are those Excel saves for the choices of its gallery.
pub(super) fn authored(fill: BarFill, rgb: &str, low: &str, high: &str) -> (String, String) {
    let (attributes, line, below) = match fill {
        BarFill::Gradient => (
            "border=\"1\" negativeBarBorderColorSameAsPositive=\"0\"",
            format!("<x14:borderColor rgb=\"{rgb}\"/>"),
            "<x14:negativeBorderColor rgb=\"FFFF0000\"/>",
        ),
        BarFill::Solid => ("gradient=\"0\"", String::new(), ""),
    };
    parts(&format!("minLength=\"0\" maxLength=\"100\" {attributes}"),
        &format!("{low}{high}{line}<x14:negativeFillColor rgb=\"FFFF0000\"/>{below}<x14:axisColor rgb=\"FF000000\"/>"))
}

/// The end of the `cfRule`, and the worksheet's extension list with a bar of these attributes and children.
fn parts(attributes: &str, children: &str) -> (String, String) {
    let rule = format!(
        "<extLst><ext uri=\"{RULE_ID_EXT}\" xmlns:x14=\"{X14}\"><x14:id>{UNSAVED}</x14:id></ext></extLst>"
    );
    let list = format!(
        "<extLst><ext uri=\"{RULES_EXT}\" xmlns:x14=\"{X14}\"><x14:conditionalFormattings>\
         <x14:conditionalFormatting><x14:cfRule type=\"dataBar\" id=\"{UNSAVED}\">\
         <x14:dataBar {attributes}>{children}</x14:dataBar></x14:cfRule>\
         </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"
    );
    (rule, list)
}

/// A color of a rule as the element `name`.
pub(super) fn color_xml(name: &str, color: &StyleColor) -> String {
    let mut out = format!("<{name}");
    for (key, value) in [("rgb", &color.rgb), ("indexed", &color.indexed), ("theme", &color.theme), ("tint", &color.tint)] {
        if let Some(value) = value {
            out.push_str(&format!(" {key}=\"{}\"", attribute_text(value)));
        }
    }
    out.push_str(if color.auto { " auto=\"1\"/>" } else { "/>" });
    out
}

pub(super) fn attribute_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// An end of the bar in the extension. `automatic` is the name of its own automatic end.
pub(super) fn extended_end(at: &VisualThreshold, automatic: &str) -> String {
    let (kind, value) = match at {
        VisualThreshold::Automatic => return format!("<x14:cfvo type=\"{automatic}\"/>"),
        VisualThreshold::Lowest => return "<x14:cfvo type=\"min\"/>".to_owned(),
        VisualThreshold::Highest => return "<x14:cfvo type=\"max\"/>".to_owned(),
        VisualThreshold::Number(value) => ("num", value),
        VisualThreshold::Percent(value) => ("percent", value),
        VisualThreshold::Percentile(value) => ("percentile", value),
        VisualThreshold::Formula(value) => ("formula", value),
    };
    format!("<x14:cfvo type=\"{kind}\"><xm:f xmlns:xm=\"{XM}\">{}</xm:f></x14:cfvo>", attribute_text(value))
}

/// The two parts of [`authored`] for a bar with everything a file says of it.
pub(super) fn written(look: &BarRule, extension: &BarExtension, low: &str, high: &str) -> (String, String) {
    let mut attributes = format!("minLength=\"{}\" maxLength=\"{}\"", look.lengths.0, look.lengths.1);
    for (on, text) in [
        (extension.border.is_some(), " border=\"1\""),
        (!look.gradient, " gradient=\"0\""),
        (extension.right_to_left, " direction=\"rightToLeft\""),
        (extension.left_to_right, " direction=\"leftToRight\""),
        (extension.negative.is_none(), " negativeBarColorSameAsPositive=\"1\""),
        (extension.negative_border.is_some(), " negativeBarBorderColorSameAsPositive=\"0\""),
        (extension.axis == BarAxis::Middle, " axisPosition=\"middle\""),
        (extension.axis == BarAxis::None, " axisPosition=\"none\""),
    ] {
        if on {
            attributes.push_str(text);
        }
    }
    let colors: String = [
        ("x14:borderColor", if extension.border.is_some() { &extension.border } else { &extension.hidden_border }),
        ("x14:negativeFillColor", &extension.negative),
        ("x14:negativeBorderColor", &extension.negative_border),
        ("x14:axisColor", &extension.axis_color),
    ].into_iter().filter_map(|(name, color)| Some(color_xml(name, color.as_ref()?))).collect();
    parts(&attributes, &format!("{low}{high}{colors}"))
}

/// The extension blocks of the rules a save writes.
#[derive(Default)]
pub(super) struct Bars {
    ids: BTreeSet<String>,
    blocks: Vec<u8>,
}

impl Bars {
    fn new_id(&self) -> String {
        (1u64..).map(|number| format!("{}{number:012X}}}", &UNSAVED[..UNSAVED.len() - 13]))
            .find(|candidate| !self.ids.contains(candidate)).expect("there are more ids than rules")
    }

    /// Adds a rule that only the extension list can hold, for the cells `sqref`.
    pub(super) fn add_icons(&mut self, rule: &ConditionalRule, icons: &IconSet, sqref: &str) {
        let id = self.new_id();
        let mut block = format!(
            "<x14:conditionalFormatting xmlns:x14=\"{X14}\" xmlns:xm=\"{XM}\"><x14:cfRule type=\"iconSet\" priority=\"{}\"{} id=\"{id}\">\
             <x14:iconSet iconSet=\"{}\"{}{}{}>",
            rule.priority,
            if rule.stop_if_true { " stopIfTrue=\"1\"" } else { "" },
            icons.name,
            if icons.show_value { "" } else { " showValue=\"0\"" },
            if icons.reverse { " reverse=\"1\"" } else { "" },
            if icons.icons.is_empty() { "" } else { " custom=\"1\"" },
        ).into_bytes();
        for at in &icons.thresholds {
            block.extend(format!("<x14:cfvo type=\"{}\"{}>", at.kind, if at.gte { "" } else { " gte=\"0\"" }).as_bytes());
            if let Some(value) = &at.value {
                block.extend(b"<xm:f>");
                xstring(&value.encode_utf16().collect::<Vec<_>>(), &mut block);
                block.extend(b"</xm:f>");
            }
            block.extend(b"</x14:cfvo>");
        }
        for (set, at) in &icons.icons {
            block.extend(format!("<x14:cfIcon iconSet=\"{set}\" iconId=\"{at}\"/>").as_bytes());
        }
        block.extend(format!("</x14:iconSet></x14:cfRule><xm:sqref>{sqref}</xm:sqref></x14:conditionalFormatting>").as_bytes());
        self.ids.insert(id);
        self.blocks.extend(block);
    }

    /// Adds a condition that only the extension list can hold, with its own `format` (`x14:dxf`), for the cells `sqref`.
    pub(super) fn add_condition(&mut self, rule: &ConditionalRule, format: &[u8], sqref: &str) {
        let id = self.new_id();
        let mut block = format!(
            "<x14:conditionalFormatting xmlns:x14=\"{X14}\" xmlns:xm=\"{XM}\"><x14:cfRule{} id=\"{id}\">", super::conditional::attributes(rule),
        ).into_bytes();
        for formula in &rule.formulas {
            block.extend(b"<xm:f>");
            xstring(&formula.encode_utf16().collect::<Vec<_>>(), &mut block);
            block.extend(b"</xm:f>");
        }
        block.extend(format);
        block.extend(format!("</x14:cfRule><xm:sqref>{sqref}</xm:sqref></x14:conditionalFormatting>").as_bytes());
        self.ids.insert(id);
        self.blocks.extend(block);
    }

    /// Takes the extension of the rule in `part`, for its cells `sqref`, with its formulas `moved` from the first to the
    /// second of each pair. The result is the id the rule had and the
    /// one it is saved with, when they differ: each rule of a worksheet has its own.
    pub(super) fn take<'a>(&mut self, part: &XmlPart, id: &str, sqref: &str, moved: impl Iterator<Item = (&'a str, &'a str)>) -> Result<Option<(String, String)>, SaveRefusal> {
        let source = element_sources(part, |element| {
            element.name.is(X14, "cfRule")
                && element.attribute("type") == Some("dataBar")
                && element.attribute("id").map(str::trim) == Some(id)
        })?;
        let Some(source) = source.into_iter().next() else {
            return Ok(None);
        };
        let saved = if id == UNSAVED || self.ids.contains(id) {
            self.new_id()
        } else {
            id.to_owned()
        };
        self.ids.insert(saved.clone());
        self.blocks.extend(format!("<x14:conditionalFormatting xmlns:x14=\"{X14}\" xmlns:xm=\"{XM}\">").as_bytes());
        self.blocks.extend(with_formulas(renamed(&source, id, &saved), moved));
        self.blocks.extend(format!("<xm:sqref>{sqref}</xm:sqref></x14:conditionalFormatting>").as_bytes());
        Ok((saved != id).then(|| (id.to_owned(), saved)))
    }

    /// The worksheet `xml` with these blocks in place of the blocks of the rules `replaced`. Rules that only the
    /// extension list holds stay.
    pub(super) fn write(self, xml: &XmlPart, replaced: &BTreeSet<String>) -> Result<Vec<u8>, SaveRefusal> {
        let source = xml.bytes();
        let mut reader = Reader::new(xml);
        let (_, root) = reader.root("worksheet")?;
        let prefix = String::from_utf8_lossy(RawTag::parse(&source[root.0..root.1]).prefix()).into_owned();
        let mut splice = Splice::new(source);
        let mut blocks = Some(self.blocks).filter(|blocks| !blocks.is_empty());
        let wrapped = |blocks: Vec<u8>| {
            let mut out = format!("<{prefix}ext uri=\"{RULES_EXT}\" xmlns:x14=\"{X14}\"><x14:conditionalFormattings>").into_bytes();
            out.extend(blocks);
            out.extend(format!("</x14:conditionalFormattings></{prefix}ext>").as_bytes());
            out
        };
        loop {
            match reader.expect()? {
                (XmlEvent::Start(element), span) if element.name.is(MAIN_NAMESPACE, "extLst") => {
                    let list = List::read(&mut reader, span, replaced)?;
                    if source[span.0..span.1].ends_with(b"/>") {
                        if let Some(blocks) = blocks.take() {
                            let mut out = format!("<{prefix}extLst>").into_bytes();
                            out.extend(wrapped(blocks));
                            out.extend(format!("</{prefix}extLst>").as_bytes());
                            splice.replace(span, &out);
                        }
                        continue;
                    }
                    let kept = list.rules.as_ref().is_some_and(|rules| rules.kept > 0);
                    match (list.rules, blocks.take()) {
                        (None, None) => {}
                        (None, Some(blocks)) => splice.replace((span.1, span.1), &wrapped(blocks)),
                        (Some(rules), blocks) if kept => {
                            for gone in rules.gone {
                                splice.replace(gone, &[]);
                            }
                            splice.replace((rules.end, rules.end), &blocks.unwrap_or_default());
                        }
                        (Some(rules), Some(blocks)) => splice.replace(rules.ext, &wrapped(blocks)),
                        (Some(_), None) if list.others == 0 => splice.replace(list.span, &[]),
                        (Some(rules), None) => splice.replace(rules.ext, &[]),
                    }
                }
                (XmlEvent::Start(_), _) => {
                    reader.element_end()?;
                }
                (XmlEvent::End(_), span) => {
                    if let Some(blocks) = blocks.take() {
                        let mut out = format!("<{prefix}extLst>").into_bytes();
                        out.extend(wrapped(blocks));
                        out.extend(format!("</{prefix}extLst>").as_bytes());
                        splice.replace((span.0, span.0), &out);
                    }
                    return Ok(splice.finish());
                }
                (XmlEvent::Text(_), _) => {}
            }
        }
    }
}

/// `xml` with one rule id in place of another.
pub(super) fn renamed(xml: &[u8], from: &str, to: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = (from != to).then(|| rest.windows(from.len()).position(|part| part == from.as_bytes())).flatten() {
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(to.as_bytes());
        rest = &rest[at + from.len()..];
    }
    out.extend_from_slice(rest);
    out
}

/// The `xml` with the text of its elements replaced, in their order, by the second of each pair.
fn with_formulas<'a>(mut xml: Vec<u8>, moved: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<u8> {
    let mut from = 0;
    for (before, after) in moved {
        let (before, after) = (format!(">{}</", attribute_text(before)), format!(">{}</", attribute_text(after)));
        if let Some(at) = xml[from..].windows(before.len()).position(|part| part == before.as_bytes()) {
            xml.splice(from + at..from + at + before.len(), after.bytes());
            from += at + after.len();
        }
    }
    xml
}

type Span = (usize, usize);

/// The worksheet's extension list as it stands.
struct List {
    span: Span,
    rules: Option<Rules>,
    others: usize,
}

/// The extension of conditional rules: what leaves it, how many blocks stay, and where another one goes.
struct Rules {
    ext: Span,
    gone: Vec<Span>,
    kept: usize,
    end: usize,
}

impl List {
    fn read(reader: &mut Reader<'_>, opening: Span, replaced: &BTreeSet<String>) -> Result<Self, SaveRefusal> {
        let mut list = Self { span: opening, rules: None, others: 0 };
        loop {
            match reader.expect()? {
                (XmlEvent::Start(element), span) => {
                    if !element.attribute("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(RULES_EXT)) {
                        list.others += 1;
                        reader.element_end()?;
                        continue;
                    }
                    let mut rules = Rules { ext: span, gone: Vec::new(), kept: 0, end: span.1 };
                    loop {
                        match reader.expect()? {
                            (XmlEvent::Start(element), _) if element.name.is(X14, "conditionalFormattings") => {
                                rules.read(reader, replaced)?;
                            }
                            (XmlEvent::Start(_), _) => {
                                rules.kept += 1;
                                reader.element_end()?;
                            }
                            (XmlEvent::End(_), span) => {
                                rules.ext.1 = span.1;
                                break;
                            }
                            (XmlEvent::Text(_), _) => {}
                        }
                    }
                    list.rules = Some(rules);
                }
                (XmlEvent::End(_), span) => {
                    list.span.1 = span.1;
                    return Ok(list);
                }
                (XmlEvent::Text(_), _) => {}
            }
        }
    }
}

impl Rules {
    fn read(&mut self, reader: &mut Reader<'_>, replaced: &BTreeSet<String>) -> Result<(), SaveRefusal> {
        loop {
            match reader.expect()? {
                (XmlEvent::Start(_), block) => {
                    let (mut gone, mut stays) = (Vec::new(), false);
                    let end = loop {
                        match reader.expect()? {
                            (XmlEvent::Start(rule), span) => {
                                let end = reader.element_end()?;
                                if rule.name.is(X14, "cfRule") {
                                    if rule.attribute("id").is_some_and(|id| replaced.contains(id.trim())) {
                                        gone.push((span.0, end));
                                    } else {
                                        stays = true;
                                    }
                                }
                            }
                            (XmlEvent::End(_), span) => break span.1,
                            (XmlEvent::Text(_), _) => {}
                        }
                    };
                    if stays || gone.is_empty() {
                        self.kept += 1;
                        self.gone.extend(gone);
                    } else {
                        self.gone.push((block.0, end));
                    }
                }
                (XmlEvent::End(_), span) => {
                    self.end = span.0;
                    return Ok(());
                }
                (XmlEvent::Text(_), _) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        VisualRule, VisualThreshold, load::MAIN_NAMESPACE, new_visual_rule,
        save::{BarFill, conditional}, xml::{XmlLimits, XmlPart},
    };
    use calc_doc_model::{ConditionalRuleSource, value::{CellKey, GridArea, IdAllocator, SheetId}};

    fn part(bytes: Vec<u8>) -> XmlPart {
        XmlPart::new("sheet.xml".into(), bytes, XmlLimits::default())
    }

    /// A rule with stars, triangles or boxes is read from the extension list, changed and put back there.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_q4i5y__icon_rules_of_the_extension_list_are_rules_like_the_others() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let area = |row| GridArea::new(CellKey::new(sheet, row, 1).unwrap(), CellKey::new(sheet, row, 3).unwrap()).unwrap();
        let block = |set: &str, id: u8, more: &str| format!(
            "<x14:conditionalFormatting xmlns:xm=\"{}\"><x14:cfRule type=\"iconSet\" priority=\"{id}\" id=\"{{{id}}}\"><x14:iconSet iconSet=\"{set}\" showValue=\"0\"{more}>\
             <x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo><x14:cfvo type=\"num\" gte=\"0\"><xm:f>3</xm:f></x14:cfvo>\
             <x14:cfvo type=\"formula\"><xm:f>$F$1&lt;2</xm:f></x14:cfvo></x14:iconSet></x14:cfRule><xm:sqref>A{id}:C{id}</xm:sqref></x14:conditionalFormatting>", super::XM);
        let custom = block("3Stars", 3, " custom=\"1\"");
        let sheet_xml = part(format!(
            "<worksheet xmlns=\"{MAIN_NAMESPACE}\"><sheetData/><extLst><ext uri=\"{}\" xmlns:x14=\"{}\"><x14:conditionalFormattings>{}{custom}</x14:conditionalFormattings></ext></extLst></worksheet>",
            super::RULES_EXT, super::X14, block("3Stars", 2, " reverse=\"1\""),
        ).into_bytes());
        let held = conditional::sources(&sheet_xml, sheet).unwrap();
        assert_eq!(held.len(), 1, "a set of chosen icons that names none stays unread");
        let read = crate::conditional_rule(&held[0]).unwrap();
        let icons = read.icon_set.clone().unwrap();
        assert!(!read.unread && read.priority == 2 && icons.reverse && !icons.show_value && icons.name == "3Stars");
        assert_eq!(held[0].areas, [area(2)]);
        assert_eq!(held[0].threshold_formulas, ["$F$1<2"]);
        assert_eq!(icons.thresholds.iter().map(|at| (at.kind.as_str(), at.value.as_deref().unwrap(), at.gte)).collect::<Vec<_>>(),
            [("percent", "0", true), ("num", "3", false), ("formula", "$F$1<2", true)]);

        let mut moved = held[0].clone();
        moved.areas = vec![area(9)];
        moved.threshold_formulas = vec!["$F$8<2".into()];
        let boxes = new_visual_rule(vec![area(1)], &VisualRule::IconSet { name: "5Boxes".into(), reverse: false, show_value: true }).unwrap();
        let bar = new_visual_rule(vec![area(4)], &VisualRule::DataBar {
            low: VisualThreshold::Automatic, high: VisualThreshold::Automatic, rgb: [1, 2, 3], show_value: true, fill: Some(BarFill::Solid),
        }).unwrap();
        let saved = part(conditional::rewrite(&sheet_xml, &[boxes, moved, bar]).unwrap());
        let text = String::from_utf8(saved.bytes().to_vec()).unwrap();
        assert_eq!(text.matches("<conditionalFormatting ").count(), 1, "only the bar is in the worksheet itself: {text}");
        assert!(text.contains(&custom) && !text.contains("A2:C2") && text.contains("<xm:f>$F$8&lt;2</xm:f>"), "{text}");
        let again = conditional::sources(&saved, sheet).unwrap();
        let sets: Vec<_> = again.iter().map(|rule| (rule.areas[0], crate::conditional_rule(rule).unwrap().icon_set.map(|icons| icons.name))).collect();
        assert_eq!(sets, [(area(4), None), (area(1), Some("5Boxes".into())), (area(9), Some("3Stars".into()))]);
        let none = part(conditional::rewrite(&saved, &[]).unwrap());
        let text = String::from_utf8(none.bytes().to_vec()).unwrap();
        assert!(text.contains(&custom) && text.matches("<x14:cfRule").count() == 1, "{text}");
    }

    /// Icons chosen one by one, one of them none, are read from the extension list, changed and put back there.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_3zb90__icons_chosen_one_by_one_are_kept() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let area = |row| GridArea::new(CellKey::new(sheet, row, 1).unwrap(), CellKey::new(sheet, row, 3).unwrap()).unwrap();
        // Excel leaves out the name of its usual set.
        let block = "<x14:cfRule type=\"iconSet\" priority=\"2\" id=\"{2}\"><x14:iconSet custom=\"1\">\
             <x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo><x14:cfvo type=\"num\"><xm:f>0</xm:f></x14:cfvo>\
             <x14:cfvo type=\"num\" gte=\"0\"><xm:f>30</xm:f></x14:cfvo><x14:cfIcon iconSet=\"NoIcons\" iconId=\"0\"/>\
             <x14:cfIcon iconSet=\"3Symbols\" iconId=\"1\"/><x14:cfIcon iconSet=\"5Boxes\" iconId=\"4\"/></x14:iconSet></x14:cfRule>";
        let sheet_xml = |block: &str| part(format!(
            "<worksheet xmlns=\"{MAIN_NAMESPACE}\"><sheetData/><extLst><ext uri=\"{}\" xmlns:x14=\"{}\"><x14:conditionalFormattings>\
             <x14:conditionalFormatting xmlns:xm=\"{}\">{block}<xm:sqref>A2:C2</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>",
            super::RULES_EXT, super::X14, super::XM,
        ).into_bytes());
        assert!(conditional::sources(&sheet_xml(&block.replace("iconId=\"1\"", "iconId=\"3\"")), sheet).unwrap().is_empty(), "a set of three has no fourth icon");
        let sheet_xml = sheet_xml(block);
        let held = conditional::sources(&sheet_xml, sheet).unwrap();
        let icons = crate::conditional_rule(&held[0]).unwrap().icon_set.unwrap();
        let chosen = [(crate::NO_ICON.to_owned(), 0), ("3Symbols".to_owned(), 1), ("5Boxes".to_owned(), 4)];
        assert_eq!((icons.name.as_str(), icons.icons.as_slice(), icons.thresholds.len()), ("3TrafficLights1", chosen.as_slice(), 3));

        let mut moved = held[0].clone();
        moved.areas = vec![area(9)];
        let new = new_visual_rule(vec![area(1)], &VisualRule::IconSetAt {
            name: "3Arrows".into(), reverse: false, show_value: false, icons: chosen.to_vec(),
            thresholds: ["0", "1", "2"].map(|at| (VisualThreshold::Number(at.into()), true)).to_vec(),
        }).unwrap();
        let saved = part(conditional::rewrite(&sheet_xml, &[new, moved]).unwrap());
        let text = String::from_utf8(saved.bytes().to_vec()).unwrap();
        assert!(!text.contains("<conditionalFormatting ") && !text.contains("A2:C2") && text.matches(" custom=\"1\"").count() == 2, "{text}");
        let again: Vec<_> = conditional::sources(&saved, sheet).unwrap().iter()
            .map(|rule| (rule.areas[0], crate::conditional_rule(rule).unwrap().icon_set.unwrap())).collect();
        assert_eq!((again.len(), again[0].0, again[1].0, &again[1].1), (2, area(1), area(9), &icons));
        assert!(again[0].1.icons == chosen && !again[0].1.show_value && again[0].1.name == "3Arrows");
    }

    /// A bar with all that a file can say of it is read back as it was written, and its formulas move in both places.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_3zb90__a_data_bar_is_written_with_everything_it_has() {
        use crate::load::{BarAxis, BarExtension};
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let area = GridArea::new(CellKey::new(sheet, 1, 1).unwrap(), CellKey::new(sheet, 5, 1).unwrap()).unwrap();
        let color = |rgb: &str| calc_doc_model::StyleColor { rgb: Some(rgb.into()), ..Default::default() };
        let themed = calc_doc_model::StyleColor { theme: Some("4".into()), tint: Some("0.4".into()), ..Default::default() };
        let look = super::BarRule {
            low: VisualThreshold::Automatic,
            high: VisualThreshold::Formula("$F$1<2".into()),
            color: themed.clone(),
            show_value: false,
            lengths: (20, 80),
            gradient: false,
            extension: Some(BarExtension {
                automatic: (true, false),
                axis: BarAxis::Middle,
                axis_color: Some(color("FF010203")),
                negative: Some(themed),
                border: Some(color("FF040506")),
                hidden_border: None,
                negative_border: Some(color("FF070809")),
                right_to_left: false,
                left_to_right: true,
            }),
        };
        let mut rule = new_visual_rule(vec![area], &VisualRule::DataBarAt(Box::new(look.clone()))).unwrap();
        assert_eq!(rule.threshold_formulas, ["$F$1<2"]);
        rule.threshold_formulas = vec!["$F$3<2".into()];
        let empty = part(format!("<worksheet xmlns=\"{MAIN_NAMESPACE}\"><sheetData/></worksheet>").into_bytes());
        let saved = part(conditional::rewrite(&empty, &[rule]).unwrap());
        let text = String::from_utf8(saved.bytes().to_vec()).unwrap();
        assert!(text.contains("<xm:f xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">$F$3&lt;2</xm:f>"), "{text}");
        let held = conditional::sources(&saved, sheet).unwrap();
        assert_eq!(held[0].threshold_formulas, ["$F$3<2"]);
        let bar = crate::conditional_rule(&held[0]).unwrap().data_bar.unwrap();
        assert_eq!((bar.min_length, bar.max_length, bar.gradient, bar.show_value), (20, 80, false, false));
        assert_eq!((bar.color, bar.extension), (look.color, look.extension));
    }

    /// Bars that a file, a save before it and the person made each keep one extension of their own.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__each_data_bar_keeps_one_extension_through_adding_moving_and_deleting() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let area = |row| GridArea::new(CellKey::new(sheet, row, 1).unwrap(), CellKey::new(sheet, row, 3).unwrap()).unwrap();
        let bar = |row, fill| new_visual_rule(vec![area(row)], &VisualRule::DataBar {
            low: VisualThreshold::Lowest, high: VisualThreshold::Highest, rgb: [1, 2, 3], show_value: true, fill,
        }).unwrap();
        let text = |xml: &XmlPart| String::from_utf8(xml.bytes().to_vec()).unwrap();
        let write = |xml: &XmlPart, rules: &[ConditionalRuleSource]| part(conditional::rewrite(xml, rules).unwrap());
        // An icon set that only the extension list holds stays, and so does the other extension.
        let icons = "<z:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><z:cfRule type=\"iconSet\" id=\"{1}\"/><xm:sqref>C1</xm:sqref></z:conditionalFormatting>";
        for (list, others) in [
            (String::new(), 0),
            ("<extLst/>".into(), 0),
            ("<extLst><ext uri=\"other\"/></extLst>".into(), 1),
            (format!("<extLst><ext uri=\"{}\" xmlns:z=\"{}\"><z:conditionalFormattings>{icons}</z:conditionalFormattings></ext><ext uri=\"other\"/></extLst>",
                super::RULES_EXT, super::X14), 1),
        ] {
            let empty = part(format!("<worksheet xmlns=\"{MAIN_NAMESPACE}\"><sheetData/>{list}</worksheet>").into_bytes());
            let first = write(&empty, &[bar(1, Some(BarFill::Solid)), bar(2, None), bar(3, Some(BarFill::Gradient))]);
            let bars = |xml: &XmlPart| text(xml).matches("<x14:dataBar ").count();
            let check = |xml: &XmlPart, expected| {
                let text = text(xml);
                assert_eq!(bars(xml), expected, "{text}");
                assert!(!text.contains(super::UNSAVED));
                assert_eq!(text.matches(super::RULES_EXT).count(), usize::from(expected > 0 || list.contains(icons)));
                assert_eq!(text.matches("uri=\"other\"").count(), others);
                assert_eq!(text.contains(icons), list.contains(icons));
                let held = conditional::sources(xml, sheet).unwrap();
                let mut ids: Vec<_> = held.iter().filter_map(|rule| crate::conditional_rule(rule).unwrap().extension_id).collect();
                ids.sort();
                ids.dedup();
                assert_eq!(ids.len(), expected);
                for id in ids {
                    assert_eq!(text.matches(&id).count(), 2, "{id} {text}");
                }
                held
            };
            let held = check(&first, 2);
            let solid = crate::conditional_rule(&held[0]).unwrap().data_bar.unwrap();
            assert!(!solid.gradient && solid.extension.unwrap().border.is_none());

            // One is added on top, one goes, one moves, and one is copied with its id.
            let mut moved = held[2].clone();
            moved.areas = vec![area(9)];
            let second = write(&first, &[bar(5, Some(BarFill::Solid)), moved.clone(), held[1].clone(), moved]);
            check(&second, 3);
            assert_eq!(text(&second).matches("<xm:sqref>A9:C9</xm:sqref>").count(), 2);
            assert!(!text(&second).contains("<xm:sqref>A3:C3"));

            let last = write(&second, &[]);
            check(&last, 0);
            assert_eq!(text(&last).contains("extLst"), others > 0);
        }
    }
}
