//! The custom views of a workbook (ECMA-376 18.2.3 and 18.3.1.27, dc-yw6b7): a list in the workbook, and in every sheet how
//! each view shows it. The rows and columns a view hides, its print area, print titles and filtered cells are names of the
//! sheet, `Z_…_.wvu.Rows` and the like, so that they follow the cells.
use std::collections::BTreeMap;

use calc_doc_model::value::SheetId;
use calc_doc_model::{AutoFilter, Definitions, HEADER_FIELDS, PAGE_SECTIONS, PageSetup};

use crate::load::{Events, LoadedSheet, MAIN_NAMESPACE};
use crate::opc::Package;
use crate::save::text::{attribute_value, xstring};
use crate::xml::{XmlElement, XmlEvent, XmlLimits, XmlPart};

type Attributes = BTreeMap<String, String>;

/// A custom view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomView {
    /// The name people see.
    pub name: String,
    /// Its identity, in braces.
    pub guid: String,
    /// Whether it keeps the print settings.
    pub print: bool,
    /// Whether it keeps hidden rows and columns and filters.
    pub rows_and_columns: bool,
    /// The sheet that is active in it.
    pub active: Option<SheetId>,
    /// The window's size and the rest of `customWorkbookView`.
    pub attributes: Attributes,
    /// How it shows the sheets.
    pub sheets: BTreeMap<SheetId, SheetLook>,
}

/// How a custom view shows a sheet: a `customSheetView`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetLook {
    /// Its attributes without the view's identity.
    pub attributes: Attributes,
    /// The attributes of `pane`.
    pub pane: Option<Attributes>,
    /// The attributes of each `selection`.
    pub selections: Vec<Attributes>,
    /// The print settings and page breaks.
    pub page: PageSetup,
    /// The AutoFilter.
    pub filter: Option<AutoFilter>,
    /// The element as the file has it. A save writes this one where there is one.
    pub(crate) source: Option<Vec<u8>>,
}

impl SheetLook {
    /// The same look, as the next save is to write it.
    pub fn new(attributes: Attributes, pane: Option<Attributes>, selections: Vec<Attributes>, page: PageSetup, filter: Option<AutoFilter>) -> Self {
        Self { attributes, pane, selections, page, filter, source: None }
    }
}

impl CustomView {
    /// The start of the names that a view has on its sheets: `Z_6A7B…_.wvu.`.
    pub fn name_stem(&self) -> String {
        format!("Z_{}_.wvu.", self.guid.trim_matches(['{', '}']).replace('-', "_"))
    }
}

fn is_true(value: Option<&str>, default: bool) -> bool {
    value.map_or(default, |value| matches!(value, "1" | "true"))
}

fn attributes_of(element: &XmlElement, without: &[&str]) -> Attributes {
    element.attributes.iter()
        .filter(|own| own.name.namespace.is_none() && !without.contains(&own.name.local.as_str()))
        .map(|own| (own.name.local.as_str().to_owned(), own.value.clone())).collect()
}

/// The views of the workbook in `workbook`, in their order.
pub(crate) fn held(
    package: &Package, workbook: &str, sheets: &[impl std::borrow::Borrow<LoadedSheet>],
) -> Result<Vec<CustomView>, crate::PartReadError> {
    let mut views: Vec<CustomView> = Vec::new();
    let mut numbers: BTreeMap<String, SheetId> = BTreeMap::new();
    let mut active = Vec::new();
    let xml = package.read_xml(workbook)?;
    let mut reader = xml.reader();
    while let Ok(Some(event)) = reader.next_event() {
        let XmlEvent::Start(element) = event else { continue };
        if element.name.is(MAIN_NAMESPACE, "sheet") {
            let link = element.attributes.iter().find(|own| own.name.local == "id" && own.name.namespace.is_some());
            let sheet = link.and_then(|link| sheets.iter().map(|sheet| sheet.borrow()).find(|sheet| sheet.relationship() == link.value));
            if let (Some(sheet), Some(number)) = (sheet, element.attribute("sheetId")) {
                numbers.insert(number.to_owned(), sheet.id());
            }
        } else if element.name.is(MAIN_NAMESPACE, "customWorkbookView") {
            active.push(element.attribute("activeSheetId").map(str::to_owned));
            views.push(CustomView {
                name: element.attribute("name").unwrap_or_default().to_owned(),
                guid: element.attribute("guid").unwrap_or_default().to_owned(),
                print: is_true(element.attribute("includePrintSettings"), true),
                rows_and_columns: is_true(element.attribute("includeHiddenRowCol"), true),
                active: None,
                attributes: attributes_of(&element, &["name", "guid", "includePrintSettings", "includeHiddenRowCol", "activeSheetId"]),
                sheets: BTreeMap::new(),
            });
        }
    }
    for (view, number) in views.iter_mut().zip(active) {
        view.active = number.and_then(|number| numbers.get(&number).copied());
    }
    if views.is_empty() {
        return Ok(views);
    }
    for sheet in sheets.iter().map(|sheet| sheet.borrow()) {
        let xml = package.read_xml(sheet.part().name())?;
        let Ok(sources) = crate::save::element_sources(&xml, |element| element.name.is(MAIN_NAMESPACE, "customSheetView")) else { continue };
        for source in sources {
            if let Some((guid, look)) = look(source, sheet.id())
                && let Some(view) = views.iter_mut().find(|view| view.guid.eq_ignore_ascii_case(&guid))
            {
                view.sheets.insert(sheet.id(), look);
            }
        }
    }
    Ok(views)
}

/// Reads a `customSheetView` that stands alone, and the view it belongs to.
fn look(source: Vec<u8>, sheet: SheetId) -> Option<(String, SheetLook)> {
    let xml = XmlPart::new("custom-sheet-view.xml".into(), source.clone(), XmlLimits::default());
    let mut events = Events::new(&xml);
    let Ok(Some(XmlEvent::Start(root))) = events.next() else { return None };
    let guid = root.attribute("guid")?.to_owned();
    let mut look = SheetLook { attributes: attributes_of(&root, &["guid"]), page: crate::load::page_setup::read(&xml).ok()?, ..SheetLook::default() };
    while let Ok(Some(event)) = events.next() {
        let XmlEvent::Start(element) = event else { continue };
        match element.name.local.as_str() {
            "pane" => look.pane = Some(attributes_of(&element, &[])),
            "selection" => look.selections.push(attributes_of(&element, &[])),
            "autoFilter" => {
                look.filter = crate::load::filter::read(&mut events, &element, sheet).ok()?.0;
                continue;
            }
            _ => {}
        }
        events.skip().ok()?;
    }
    look.source = Some(source);
    Some((guid, look))
}

fn tag(prefix: &str, name: &str, attributes: &Attributes, out: &mut Vec<u8>) {
    out.extend_from_slice(format!("<{prefix}{name}").as_bytes());
    for (name, value) in attributes {
        out.extend_from_slice(format!(" {name}=").as_bytes());
        attribute_value(value, out);
    }
}

fn whole(prefix: &str, name: &str, attributes: &Attributes, out: &mut Vec<u8>) {
    tag(prefix, name, attributes, out);
    out.extend_from_slice(b"/>");
}

fn breaks(prefix: &str, name: &str, breaks: &[calc_doc_model::PageBreak], out: &mut Vec<u8>) {
    if breaks.is_empty() {
        return;
    }
    let manual = breaks.iter().filter(|own| own.manual).count();
    out.extend_from_slice(format!("<{prefix}{name} count=\"{}\" manualBreakCount=\"{manual}\">", breaks.len()).as_bytes());
    for own in breaks {
        let marks = [(own.manual, " man=\"1\""), (own.pivot, " pt=\"1\"")].iter().filter(|(on, _)| *on).map(|(_, mark)| *mark).collect::<String>();
        out.extend_from_slice(format!("<{prefix}brk id=\"{}\" min=\"{}\" max=\"{}\"{marks}/>", own.id, own.min, own.max).as_bytes());
    }
    out.extend_from_slice(format!("</{prefix}{name}>").as_bytes());
}

/// The `customSheetView` of a sheet.
pub(crate) fn look_xml(prefix: &str, guid: &str, look: &SheetLook, definitions: &Definitions, out: &mut Vec<u8>) {
    if let Some(source) = &look.source {
        out.extend_from_slice(source);
        return;
    }
    let mut attributes = look.attributes.clone();
    attributes.insert("guid".into(), guid.into());
    tag(prefix, "customSheetView", &attributes, out);
    out.push(b'>');
    if let Some(pane) = &look.pane {
        whole(prefix, "pane", pane, out);
    }
    for selection in &look.selections {
        whole(prefix, "selection", selection, out);
    }
    breaks(prefix, "rowBreaks", &look.page.row_breaks, out);
    breaks(prefix, "colBreaks", &look.page.column_breaks, out);
    for section in ["pageMargins", "printOptions", "pageSetup"] {
        debug_assert!(PAGE_SECTIONS.iter().any(|(name, _)| *name == section));
        if let Some(own) = look.page.sections.get(section).filter(|own| !own.is_empty()) {
            whole(prefix, section, own, out);
        }
    }
    let settings = look.page.sections.get("headerFooter").cloned().unwrap_or_default();
    if !settings.is_empty() || !look.page.headers.is_empty() {
        tag(prefix, "headerFooter", &settings, out);
        out.push(b'>');
        for field in HEADER_FIELDS {
            if let Some(text) = look.page.headers.get(*field) {
                out.extend_from_slice(format!("<{prefix}{field}>").as_bytes());
                xstring(text.utf16_code_units(), out);
                out.extend_from_slice(format!("</{prefix}{field}>").as_bytes());
            }
        }
        out.extend_from_slice(format!("</{prefix}headerFooter>").as_bytes());
    }
    if let Some(filter) = &look.filter {
        out.extend_from_slice(&crate::save::filter_xml(prefix, filter, definitions));
    }
    out.extend_from_slice(format!("</{prefix}customSheetView>").as_bytes());
}

/// The `customWorkbookView` of a view whose active sheet has the number `active` in the file.
pub(crate) fn view_xml(prefix: &str, view: &CustomView, active: &str, out: &mut Vec<u8>) {
    let mut attributes = view.attributes.clone();
    attributes.insert("name".into(), view.name.clone());
    attributes.insert("guid".into(), view.guid.clone());
    attributes.insert("activeSheetId".into(), active.into());
    for (name, on) in [("includePrintSettings", view.print), ("includeHiddenRowCol", view.rows_and_columns)] {
        if !on {
            attributes.insert(name.into(), "0".into());
        }
    }
    for name in ["windowWidth", "windowHeight"] {
        attributes.entry(name.into()).or_insert_with(|| "0".into());
    }
    whole(prefix, "customWorkbookView", &attributes, out);
}
