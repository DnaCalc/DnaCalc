//! What the CalcDoc codec and the COM add-in host both read of XML: the bounded pull reader
//! ([`XmlReader`]) and the RibbonX grammar ([`RibbonDocument`]). The add-in host sits below the codec
//! (`tools/xtask/architecture.json`), so neither can take these from the other (dc-251t0).

mod ribbon;
mod tree;
mod xml;

pub use ribbon::{RibbonDocument, RibbonElement, RibbonKind};
pub use tree::{DOCUMENT, XmlNode, XmlNodeKind, XmlTree, is_xml_name};
pub use xml::{
    XmlAttribute, XmlElement, XmlError, XmlEvent, XmlLimits, XmlName, XmlPart, XmlReader, XmlStr,
};
