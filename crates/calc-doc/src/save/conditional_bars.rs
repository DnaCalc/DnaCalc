//! The part of a data bar that a file keeps in the worksheet's extension list (dc-coi23): the bar's fill, its line
//! and the bars below zero. The rule in the worksheet names it by an id (`x14:id`).
use super::{
    SaveRefusal,
    reader::{Reader, element_sources},
    text::{RawTag, Splice},
};
use crate::{
    load::MAIN_NAMESPACE,
    xml::{XmlEvent, XmlPart},
};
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
    let rule = format!(
        "<extLst><ext uri=\"{RULE_ID_EXT}\" xmlns:x14=\"{X14}\"><x14:id>{UNSAVED}</x14:id></ext></extLst>"
    );
    let list = format!(
        "<extLst><ext uri=\"{RULES_EXT}\" xmlns:x14=\"{X14}\"><x14:conditionalFormattings>\
         <x14:conditionalFormatting><x14:cfRule type=\"dataBar\" id=\"{UNSAVED}\">\
         <x14:dataBar minLength=\"0\" maxLength=\"100\" {attributes}>{low}{high}{line}\
         <x14:negativeFillColor rgb=\"FFFF0000\"/>{below}<x14:axisColor rgb=\"FF000000\"/></x14:dataBar></x14:cfRule>\
         </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"
    );
    (rule, list)
}

/// The extension blocks of the rules a save writes.
#[derive(Default)]
pub(super) struct Bars {
    ids: BTreeSet<String>,
    blocks: Vec<u8>,
}

impl Bars {
    /// Takes the extension of the rule in `part`, for its cells `sqref`. The result is the id the rule had and the
    /// one it is saved with, when they differ: each rule of a worksheet has its own.
    pub(super) fn take(&mut self, part: &XmlPart, id: &str, sqref: &str) -> Result<Option<(String, String)>, SaveRefusal> {
        let source = element_sources(part, |element| {
            element.name.is(X14, "cfRule")
                && element.attribute("type") == Some("dataBar")
                && element.attribute("id").map(str::trim) == Some(id)
        })?;
        let Some(source) = source.into_iter().next() else {
            return Ok(None);
        };
        let saved = if id == UNSAVED || self.ids.contains(id) {
            (1u64..).map(|number| format!("{}{number:012X}}}", &UNSAVED[..UNSAVED.len() - 13]))
                .find(|candidate| !self.ids.contains(candidate)).expect("there are more ids than rules")
        } else {
            id.to_owned()
        };
        self.ids.insert(saved.clone());
        self.blocks.extend(format!("<x14:conditionalFormatting xmlns:x14=\"{X14}\" xmlns:xm=\"{XM}\">").as_bytes());
        self.blocks.extend(renamed(&source, id, &saved));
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
