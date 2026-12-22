//! The tab color (`sheetPr/tabColor`) of a chart or dialog sheet, which is kept as its part. A worksheet's is read
//! with its cells.
use super::{Events, MAIN_NAMESPACE, page_setup::read_section, read_xml};
use crate::opc::Package;
use crate::xml::XmlEvent;
use calc_doc_model::StyleColor;

/// `sheetPr` is the first element of the part, so nothing after it is read. A part that cannot be read this far has
/// no color.
pub(super) fn read_part(package: &Package, part: &str) -> Option<StyleColor> {
    let xml = read_xml(package, part).ok()?;
    let mut events = Events::new(&xml);
    events.next().ok()??;
    loop {
        match events.next().ok()?? {
            XmlEvent::Start(element) if element.name.is(MAIN_NAMESPACE, "sheetPr") => {
                let mut color = None;
                read_section(&mut events, &element, &mut Default::default(), &mut color, false).ok()?;
                return color;
            }
            XmlEvent::Text(_) => {}
            XmlEvent::Start(_) | XmlEvent::End(_) => return None,
        }
    }
}
