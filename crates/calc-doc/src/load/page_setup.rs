//! Read print metadata beside cells; unrecognised XML stays in the original package.
use super::{Events, LoadError, MAIN_NAMESPACE, strings::decode};
use crate::xml::{XmlElement, XmlEvent, XmlPart};
use calc_doc_model::{HEADER_FIELDS, PAGE_SECTIONS, PageBreak, PageSetup};

fn attributes(setup: &mut PageSetup, element: &XmlElement) {
    if let Some((section, names)) = PAGE_SECTIONS
        .iter()
        .find(|(s, _)| element.name.is(MAIN_NAMESPACE, s))
    {
        let fields = setup.sections.entry((*section).into()).or_default();
        for name in *names {
            if let Some(value) = element.attribute(name) {
                fields.insert((*name).into(), value.into());
            }
        }
    }
}
pub(crate) fn page_break(element: &XmlElement) -> Option<PageBreak> {
    let number = |name| element.attribute(name).and_then(|n| n.parse().ok());
    Some(PageBreak {
        id: number("id")?,
        min: number("min").unwrap_or(0),
        max: number("max").unwrap_or(0),
        manual: super::manifest::is_true(element.attribute("man")),
        pivot: super::manifest::is_true(element.attribute("pt")),
    })
}

/// Reads the print settings of the current XML during a save that edits them.
pub(crate) fn read(xml: &XmlPart) -> Result<PageSetup, LoadError> {
    let mut events = Events::new(xml);
    let Some(XmlEvent::Start(root)) = events.next()? else {
        return Err(events.invalid("print metadata source has no document element"));
    };
    let worksheet = root.name.local == "worksheet";
    let mut setup = PageSetup::default();
    while let Some(event) = events.next()? {
        if let XmlEvent::Start(element) = event {
            read_section(&mut events, &element, &mut setup, &mut None, worksheet)?;
        }
    }
    Ok(setup)
}

/// Reads print metadata from the worksheet child's start tag and, where needed, its children. `sheetPr` holds the
/// sheet's tab color too, which every kind of sheet has.
pub(super) fn read_section(
    events: &mut Events<'_>,
    element: &XmlElement,
    setup: &mut PageSetup,
    tab_color: &mut Option<calc_doc_model::StyleColor>,
    worksheet: bool,
) -> Result<(), LoadError> {
    let section = element.name.local.as_str();
    attributes(setup, element);
    if !matches!(section, "headerFooter" | "rowBreaks" | "colBreaks" | "sheetPr") {
        return events.skip();
    }
    loop {
        match events.next()? {
            Some(XmlEvent::Start(child)) => {
                if child.name.namespace.as_deref() == Some(MAIN_NAMESPACE) {
                    let local = child.name.local.as_str();
                    match section {
                        "sheetPr" if local == "tabColor" => *tab_color = Some(super::styles::color(&child)),
                        "sheetPr" if worksheet => attributes(setup, &child),
                        "headerFooter" if HEADER_FIELDS.contains(&local) => {
                            let text = calc_doc_model::value::ExcelText::from_utf16_code_units(
                                decode(&events.text()?),
                            );
                            setup.headers.insert(local.into(), text);
                            continue;
                        }
                        "rowBreaks" | "colBreaks" if local == "brk" => {
                            if let Some(break_) = page_break(&child) {
                                if section == "rowBreaks" {
                                    setup.row_breaks.push(break_);
                                } else {
                                    setup.column_breaks.push(break_);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                events.skip()?;
            }
            Some(XmlEvent::Text(_)) => {}
            Some(XmlEvent::End(_)) => return Ok(()),
            None => return Err(events.invalid("the part ends inside print metadata")),
        }
    }
}

impl super::LoadedWorkbook {
    /// Inspect original drawing objects before printing; preserve unsupported objects in XLSX.
    pub fn check_print_objects(&self, sheet: calc_doc_model::value::SheetId) -> Result<(), String> {
        // A newly authored sheet has no retained package part yet. The caller checks that
        // the sheet exists in the current model; there are no source objects to inspect.
        let Some(source) = self.sheet(sheet) else {
            return Ok(());
        };
        let fail = || {
            "Diagrams, embedded objects or controls without a picture, ink or charts in groups are preserved; their browser printing is not modelled (dc-971p.57)".to_owned()
        };
        let rels = self.package.relationships_of(Some(source.part().name()));
        let target = |e: &XmlElement, kind: &str| -> Result<String, String> {
            let id = e
                .attributes
                .iter()
                .find(|a| a.name.is(super::RELATIONSHIP_ATTRIBUTES, "id"))
                .ok_or_else(fail)?;
            rels.and_then(|r| {
                r.items().iter().find(|r| {
                    r.id == id.value
                        && r.kind.ends_with(kind)
                        && r.mode == crate::opc::TargetMode::Internal
                })
            })
            .and_then(|r| r.resolved.clone())
            .ok_or_else(fail)
        };
        let xml = self
            .package
            .read_xml(source.part().name())
            .map_err(|_| fail())?;
        let mut events = Events::new(&xml);
        let mut drawings = 0;
        // Embedded objects and ActiveX controls print as their pictures (dc-zjsg.11): each has to be read, and to have
        // a picture unless it stays off the paper.
        let pictured = |kind: &str| -> Result<usize, String> {
            let shapes = source.shapes().shapes.iter().filter(|shape| shape.kept.as_deref() == Some(kind));
            let held = |shape: &calc_doc_model::Shape| !shape.prints || shape.media.as_ref().is_some_and(|media| media.image.is_some());
            let (count, held) = shapes.fold((0, true), |(count, all), shape| (count + 1, all && held(shape)));
            if held { Ok(count) } else { Err(fail()) }
        };
        let (embedded, active_x) = (pictured("OLE object")?, pictured("ActiveX control")?);
        while let Some(event) = events.next().map_err(|_| fail())? {
            if let XmlEvent::Start(e) = event {
                if e.name.is(MAIN_NAMESPACE, "sheetData") {
                    events.skip().map_err(|_| fail())?;
                    continue;
                }
                if e.name.is(MAIN_NAMESPACE, "oleObjects") {
                    if listed(&mut events, "oleObject").map_err(|()| fail())? != embedded {
                        return Err(fail());
                    }
                    continue;
                }
                // Legacy form controls print as the grid draws them (dc-zjsg.8).
                if e.name.is(MAIN_NAMESPACE, "controls") {
                    let count = listed(&mut events, "control").map_err(|()| fail())?;
                    if count != source.shapes().controls.len() + active_x {
                        return Err(fail());
                    }
                    continue;
                }
                if e.name.is(MAIN_NAMESPACE, "drawing") {
                    drawings += 1;
                    let part = target(&e, "/drawing")?;
                    // Charts, shapes, text boxes, connectors, groups and pictures print as the grid draws
                    // them (dc-zjsg.2); an object the drawing reader does not hold (SmartArt, OLE, ink, a
                    // control) is refused, and so is a chart frame in a group.
                    if drawings > 1
                        || source.shapes().unread > 0
                        || super::chart::unprinted_objects(&self.package, &part).map_err(|_| fail())? > 0
                    {
                        return Err(fail());
                    }
                }
                if e.name.is(MAIN_NAMESPACE, "legacyDrawing") {
                    let part = target(&e, "/vmlDrawing")?;
                    let xml = self.package.read_xml(&part).map_err(|_| fail())?;
                    let controls = source.shapes().controls.len() + embedded + active_x;
                    if controls > 0 {
                        // The VML beside controls and embedded objects holds their legacy shapes (and notes, which do not print).
                        if vml_controls(&xml).map_err(|_| fail())? != controls {
                            return Err(fail());
                        }
                    } else {
                        let notes = self.model().definitions().review_notes(sheet);
                        if crate::save::review::check_note_shapes(&xml, notes, notes).map_err(|_| fail())? > 0 {
                            return Err(fail());
                        }
                    }
                }
            }
        }
        if rels.map_or(0, |r| {
            r.items()
                .iter()
                .filter(|r| r.kind.ends_with("/drawing"))
                .count()
        }) != drawings
        {
            return Err(fail());
        }
        Ok(())
    }
}

/// The items named `item` in the list that `events` stands in, up to its end, each once where the file has it in two
/// forms.
fn listed(events: &mut Events<'_>, item: &str) -> Result<usize, ()> {
    let mut depth = 1usize;
    let (mut count, mut fallback) = (0usize, 0usize);
    while depth > 0 {
        match events.next().map_err(|_| ())?.ok_or(())? {
            XmlEvent::Start(c) => {
                depth += 1;
                if c.name.local == "Fallback" {
                    fallback = depth;
                }
                if c.name.is(MAIN_NAMESPACE, item) && fallback == 0 {
                    count += 1;
                }
            }
            XmlEvent::End(_) => {
                if depth == fallback {
                    fallback = 0;
                }
                depth -= 1;
            }
            XmlEvent::Text(_) => {}
        }
    }
    Ok(count)
}

/// The number of shapes of form controls and embedded objects in a legacy VML drawing (`x:ClientData ObjectType`);
/// an error for a shape of any other client data than those and a note.
fn vml_controls(xml: &crate::xml::XmlPart) -> Result<usize, String> {
    let mut events = Events::new(xml);
    let mut count = 0;
    while let Some(event) = events.next().map_err(|e| e.to_string())? {
        if let XmlEvent::Start(e) = event
            && e.name.is("urn:schemas-microsoft-com:office:excel", "ClientData")
        {
            match e.attribute("ObjectType") {
                Some("Note") => {}
                Some("Button" | "Checkbox" | "Radio" | "List" | "Drop" | "Scroll" | "Spin" | "GBox" | "Label" | "Pict") => count += 1,
                _ => return Err("A legacy drawing shape is not a note, a form control or an embedded object".into()),
            }
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use calc_doc_model::value::IdAllocator;

    use crate::load::COUNTED_READERS;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn worksheet_load_reads_print_metadata_in_the_cell_pass() {
        let bytes = include_bytes!("../../tests/fixtures/cdoc_m1_2/cells.xlsx");
        let package = crate::open(
            Arc::new(crate::MemorySource::new(bytes.to_vec())),
            &crate::OpenPolicy::default(),
        )
        .unwrap();
        let part = "xl/worksheets/sheet2.xml";
        COUNTED_READERS.with(|readers| readers.set(Some((part, 0))));
        let workbook = crate::load(&package, &mut IdAllocator::new()).unwrap();
        let sheet = workbook
            .sheets()
            .iter()
            .find(|sheet| sheet.part().name() == part)
            .unwrap();
        let setup = workbook.model().definitions().page_setup(sheet.id());
        assert_eq!(setup.get("pageMargins", "left"), Some("0.7"));
        let (_, count) = COUNTED_READERS.with(|readers| readers.take()).unwrap();
        assert!(count <= 2, "{count} XML readers opened for {part}");
    }
}
