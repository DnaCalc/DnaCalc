//! Reading the workbook's feature property bags (MS-XLSX 2.1.22): which complements of cell formats are checkboxes.

use super::{Events, LoadError, read_xml};
use crate::opc::Package;
use crate::xml::{XmlElement, XmlEvent};

pub(crate) const RELATIONSHIP: &str = "http://schemas.microsoft.com/office/2022/11/relationships/FeaturePropertyBag";
pub(crate) const NAMESPACE: &str = "http://schemas.microsoft.com/office/spreadsheetml/2022/featurepropertybag";
/// The type of the bag that lists the complements, and the key of its list.
pub(crate) const COMPLEMENTS: &str = "XFComplements";
pub(crate) const MAPPED: &str = "MappedFeaturePropertyBags";

/// The complements an `xf` can name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Complements {
    /// How many bags the part holds.
    pub bags: usize,
    /// For each complement, whether it puts a checkbox in the cell.
    pub checkboxes: Vec<bool>,
}

impl Complements {
    /// The first complement that is a checkbox.
    pub fn checkbox(&self) -> Option<u32> {
        self.checkboxes.iter().position(|is| *is).map(|index| index as u32)
    }

    pub fn is_checkbox(&self, index: u32) -> bool {
        self.checkboxes.get(index as usize).copied().unwrap_or(false)
    }
}

fn text(element: &XmlElement, name: &str) -> Option<String> {
    element.attribute(name).map(str::to_owned)
}

/// One bag: its type, the bags it names by a key, and the list of complements.
#[derive(Default)]
struct Bag {
    kind: String,
    names: Vec<(String, usize)>,
    mapped: Vec<usize>,
}

pub(crate) fn read(package: &Package, part: &str) -> Result<Complements, LoadError> {
    let xml = read_xml(package, part)?;
    let mut events = Events::new(&xml);
    events.root(NAMESPACE, "FeaturePropertyBags", "the document element is not a list of feature property bags")?;
    let mut bags: Vec<Bag> = Vec::new();
    // The open elements below the document element, each with its key.
    let mut path: Vec<(String, Option<String>)> = Vec::new();
    let mut content = String::new();
    loop {
        match events.next()?.ok_or_else(|| events.invalid("the part ends inside the feature property bags"))? {
            XmlEvent::Text(piece) => content.push_str(&piece),
            XmlEvent::Start(element) => {
                content.clear();
                let local = String::from(element.name.local.clone());
                if path.is_empty() && local == "bag" {
                    bags.push(Bag { kind: text(&element, "type").unwrap_or_default(), ..Bag::default() });
                }
                path.push((local, text(&element, "k")));
            }
            XmlEvent::End(_) => {
                let Some((local, key)) = path.pop() else { break };
                if local == "bagId" && let (Ok(index), Some(bag)) = (content.trim().parse(), bags.last_mut()) {
                    match (path.as_slice(), key) {
                        ([(outer, _)], Some(key)) if outer == "bag" => bag.names.push((key, index)),
                        ([(outer, _), (list, Some(key))], _) if outer == "bag" && list == "a" && key == MAPPED => {
                            bag.mapped.push(index);
                        }
                        _ => {}
                    }
                }
                content.clear();
            }
        }
    }
    events.end()?;
    let named = |bag: usize, kind: &str, key: &str| {
        let bag = bags.get(bag).filter(|bag| bag.kind == kind)?;
        bag.names.iter().find(|(name, _)| name == key).map(|(_, index)| *index)
    };
    let is_checkbox = |complement: &usize| {
        named(*complement, "XFComplement", "XFControls")
            .and_then(|controls| named(controls, "XFControls", "CellControl"))
            .and_then(|control| bags.get(control))
            .is_some_and(|bag| bag.kind == "Checkbox")
    };
    let mapped = bags.iter().find(|bag| bag.kind == COMPLEMENTS).map(|bag| bag.mapped.as_slice()).unwrap_or_default();
    Ok(Complements { bags: bags.len(), checkboxes: mapped.iter().map(is_checkbox).collect() })
}
