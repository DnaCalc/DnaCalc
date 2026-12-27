//! `Workbook.CustomXMLParts` and its parts, nodes and prefixes (dc-3zb90): data that add-ins keep in a workbook.
//!
//! A part is read into a tree when a macro first asks for it. A change is written back to the workbook at once and saved
//! with it; Undo does not take it back. Compared with Excel 16.0 build 20625 on 25 Dec 2026 (CustomXmlQuestions.bas and
//! custom-xml.tsv, dc-3zb90): the built-in parts, prefixes, white space, error numbers and what a deleted part answers.
//! The text of an error from the XML or XPath reader is ours, and a cover page's own values are not read.
use super::*;
use calc_doc::CustomXmlPart;
use calc_object_model::{BookPart, XmlPlace};
use calc_xml::{DOCUMENT, XmlNode, XmlNodeKind, XmlTree, is_xml_name};
use sxd_xpath::nodeset::Node as Found;

const XML: &str = "dc-3zb90";

/// A part as a tree, with the content of the workbook it was read from or written to.
#[derive(Clone)]
pub(crate) struct OpenItem {
    content: Vec<u8>,
    tree: XmlTree,
    prefixes: Vec<(String, String)>,
}

/// The parts Excel makes from the document properties, by the IDs that content controls bind to.
const BUILT_IN: [&str; 3] = [
    "{6C3C8BC8-F283-45AE-878A-BAB7291924A1}",
    "{6668398D-A668-4E3E-A5EB-62B293D839F1}",
    "{55AF091B-3C7A-41E3-B477-F2FDAA23CFDA}",
];

fn failed() -> AutoError {
    AutoError::excel(-2_147_467_259, "Automation error\nUnspecified error")
}

fn in_use() -> AutoError {
    AutoError::excel(-536_602_624, "This prefix is already in use and cannot be modified.")
}

fn no_value() -> AutoError {
    AutoError::excel(-536_602_612, "You cannot set the NodeValue parameter for element nodes.")
}

fn kept() -> AutoError {
    AutoError::excel(-536_602_603, "This custom XML part is required for Office to function properly and cannot be deleted.")
}

fn no_subtree() -> AutoError {
    AutoError::excel(-536_602_613, "To add an XML subtree to your document, it must contain valid, well-formed XML.")
}

fn loaded() -> AutoError {
    AutoError::excel(-536_602_616, "This custom XML part has already been loaded.")
}

fn text_arg(call: &Call<'_>, at: usize) -> Result<Option<String>, AutoError> {
    match call.arg(at) {
        AutoValue::Missing => Ok(None),
        value => value.as_text().map(Some).ok_or_else(geometry::type_mismatch),
    }
}

fn wanted(call: &Call<'_>, at: usize) -> Result<String, AutoError> {
    text_arg(call, at)?.ok_or_else(|| AutoError::excel(449, "Argument not optional"))
}

fn xml(interface: &str, workbook: u64, place: XmlPlace) -> AutoValue {
    AutoValue::Object(object(interface, ObjectKey::BookPart { workbook, part: BookPart::Xml(place) }))
}

fn place(target: &ObjectRef) -> Result<(u64, &XmlPlace), AutoError> {
    match &target.key {
        ObjectKey::BookPart { workbook, part: BookPart::Xml(place) } => Ok((*workbook, place)),
        _ => Err(geometry::type_mismatch()),
    }
}

/// The part the object is, or is in.
fn part_id(target: &ObjectRef) -> Result<(u64, &str), AutoError> {
    let (workbook, place) = place(target)?;
    match place {
        XmlPlace::Part(id) | XmlPlace::Nodes(id, _) | XmlPlace::Node(id, _) | XmlPlace::Prefixes(id) | XmlPlace::Prefix(id, _) => Ok((workbook, id)),
        XmlPlace::Parts(_) => Err(geometry::type_mismatch()),
    }
}

fn node_id(target: &ObjectRef) -> Result<u32, AutoError> {
    match place(target)?.1 {
        XmlPlace::Node(_, node) => Ok(*node),
        _ => Err(geometry::type_mismatch()),
    }
}

/// The node an argument names; it must be of the same part.
fn node_arg(target: &ObjectRef, call: &Call<'_>, at: usize) -> Result<Option<u32>, AutoError> {
    match call.arg(at) {
        AutoValue::Missing | AutoValue::Empty | AutoValue::Null | AutoValue::I4(0) => Ok(None),
        AutoValue::Object(node) if part_id(node)? == part_id(target)? => node_id(node).map(Some),
        AutoValue::Object(_) => Err(failed()),
        _ => Err(geometry::type_mismatch()),
    }
}

/// `Name`, `NamespaceURI`, `NodeType` and `NodeValue` as a node that is in no tree yet.
fn new_node(call: &Call<'_>, name: usize, namespace: usize, kind: usize, value: usize) -> Result<XmlNode, AutoError> {
    let kind = match call.arg(kind) {
        AutoValue::Missing => XmlNodeKind::Element,
        number => match geometry::integer(number)? {
            1 => XmlNodeKind::Element,
            2 => XmlNodeKind::Attribute,
            3 => XmlNodeKind::Text,
            4 => XmlNodeKind::CData,
            7 => XmlNodeKind::ProcessingInstruction,
            8 => XmlNodeKind::Comment,
            _ => return Err(failed()),
        },
    };
    let [name, namespace, value] = [name, namespace, value].map(|at| text_arg(call, at).map(Option::unwrap_or_default));
    let (name, namespace, value) = (name?, namespace?, value?);
    let named = matches!(kind, XmlNodeKind::Element | XmlNodeKind::Attribute | XmlNodeKind::ProcessingInstruction);
    let broken = match kind {
        XmlNodeKind::Comment => value.contains("--") || value.ends_with('-'),
        XmlNodeKind::ProcessingInstruction => value.contains("?>") || name.eq_ignore_ascii_case("xml"),
        _ => false,
    };
    if named != is_xml_name(&name) && named || broken {
        return Err(failed());
    }
    let namespace = if kind == XmlNodeKind::Element || kind == XmlNodeKind::Attribute { namespace } else { String::new() };
    Ok(XmlNode::new(kind, if named { &name } else { "" }, &namespace, &value))
}

/// A new element's value becomes text inside it.
fn add_node(tree: &mut XmlTree, mut node: XmlNode) -> u32 {
    let inner = if node.kind == XmlNodeKind::Element { std::mem::take(&mut node.value) } else { String::new() };
    let id = tree.add(node);
    if !inner.is_empty() {
        tree.set_text(id, &inner);
    }
    id
}

fn insert(tree: &mut XmlTree, parent: u32, id: u32, before: Option<u32>) -> Result<(), AutoError> {
    if tree.is_in(parent) && tree.insert(parent, id, before) { Ok(()) } else { Err(failed()) }
}

/// Puts `new` where the child `old` of `parent` is.
fn replace(tree: &mut XmlTree, parent: u32, old: u32, new: u32) -> Result<(), AutoError> {
    let held = tree.node(parent);
    let Some(at) = held.children.iter().position(|child| *child == old) else { return Err(failed()) };
    let next = held.children.get(at + 1).copied();
    tree.take_out(old);
    insert(tree, parent, new, next)
}

/// Every namespace of the document's elements and attributes gets a prefix, in document order.
fn starting_prefixes(tree: &XmlTree) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut next = tree.root().into_iter().collect::<Vec<_>>();
    while let Some(id) = next.pop() {
        let node = tree.node(id);
        for held in std::iter::once(node).chain(node.attributes.iter().map(|at| tree.node(*at))) {
            if !held.namespace.is_empty() && held.prefix != "xml" && !found.iter().any(|(_, uri)| *uri == held.namespace) {
                found.push((format!("ns{}", found.len()), held.namespace.clone()));
            }
        }
        next.extend(node.children.iter().rev());
    }
    found
}

/// The prefixes a part has when it is loaded, `xml` last.
fn all_prefixes(tree: &XmlTree) -> Vec<(String, String)> {
    let mut prefixes = starting_prefixes(tree);
    prefixes.push(("xml".into(), "http://www.w3.org/XML/1998/namespace".into()));
    prefixes
}

fn opened(content: &[u8]) -> Result<OpenItem, AutoError> {
    let tree = if content.is_empty() { XmlTree::default() } else { XmlTree::parse(&calc_doc::as_utf8(content)).map_err(|_| failed())? };
    let prefixes = all_prefixes(&tree);
    Ok(OpenItem { content: content.to_vec(), tree, prefixes })
}

fn written(tree: &XmlTree) -> Vec<u8> {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\r\n{}", tree.xml(DOCUMENT)).into_bytes()
}

/// XML of a macro is text, whatever encoding its declaration names.
fn source(xml: &str) -> &str {
    let xml = xml.trim_start_matches('\u{feff}');
    match xml.strip_prefix("<?xml").filter(|rest| rest.starts_with([' ', '\t', '\r', '\n'])).and_then(|rest| rest.split_once("?>")) {
        Some((_, rest)) => rest.trim_start(),
        None => xml,
    }
}

/// The XPath that leads to the node.
fn path(item: &OpenItem, id: u32) -> String {
    let (tree, node) = (&item.tree, item.tree.node(id));
    let Some(parent) = node.parent else { return "/".into() };
    let prefixed = |node: &XmlNode| match item.prefixes.iter().find(|(_, uri)| *uri == node.namespace) {
        Some((prefix, _)) => format!("{prefix}:{}", node.name),
        None if node.prefix == "xml" => format!("xml:{}", node.name),
        None => node.name.clone(),
    };
    let before = if parent == DOCUMENT { String::new() } else { path(item, parent) };
    let text = |kind| matches!(kind, XmlNodeKind::Text | XmlNodeKind::CData);
    let place = 1 + tree.node(parent).children.iter().take_while(|child| **child != id).map(|child| tree.node(*child))
        .filter(|other| (other.kind == node.kind || text(other.kind) && text(node.kind)) && other.name == node.name && other.namespace == node.namespace)
        .count();
    match node.kind {
        XmlNodeKind::Attribute => format!("{before}/@{}", prefixed(node)),
        XmlNodeKind::Text | XmlNodeKind::CData => format!("{before}/text()[{place}]"),
        XmlNodeKind::Comment => format!("{before}/comment()[{place}]"),
        XmlNodeKind::ProcessingInstruction => format!("{before}/processing-instruction()[{place}]"),
        _ => format!("{before}/{}[{place}]", prefixed(node)),
    }
}

/// The nodes the expression finds from `from`, in document order.
fn select(item: &OpenItem, from: u32, expression: &str) -> Result<Vec<u32>, AutoError> {
    let expression = sxd_xpath::Factory::new().build(expression).ok().flatten().ok_or_else(failed)?;
    let package = sxd_document::Package::new();
    let document = package.as_document();
    let mut known: Vec<(Found<'_>, u32)> = vec![(Found::Root(document.root()), DOCUMENT)];
    let mut next = vec![(DOCUMENT, None::<sxd_document::dom::Element<'_>>)];
    while let Some((id, into)) = next.pop() {
        for child in &item.tree.node(id).children {
            let node = item.tree.node(*child);
            let found = match node.kind {
                XmlNodeKind::Element => {
                    let name = sxd_document::QName::with_namespace_uri(Some(node.namespace.as_str()).filter(|uri| !uri.is_empty()), &node.name);
                    let element = document.create_element(name);
                    for at in &node.attributes {
                        let held = item.tree.node(*at);
                        let name = sxd_document::QName::with_namespace_uri(Some(held.namespace.as_str()).filter(|uri| !uri.is_empty()), &held.name);
                        known.push((Found::Attribute(element.set_attribute_value(name, &held.value)), *at));
                    }
                    match into {
                        Some(parent) => parent.append_child(element),
                        None => document.root().append_child(element),
                    }
                    next.push((*child, Some(element)));
                    Found::Element(element)
                }
                XmlNodeKind::Comment => {
                    let comment = document.create_comment(&node.value);
                    match into {
                        Some(parent) => parent.append_child(comment),
                        None => document.root().append_child(comment),
                    }
                    Found::Comment(comment)
                }
                XmlNodeKind::ProcessingInstruction => {
                    let held = document.create_processing_instruction(&node.name, Some(&node.value));
                    match into {
                        Some(parent) => parent.append_child(held),
                        None => document.root().append_child(held),
                    }
                    Found::ProcessingInstruction(held)
                }
                _ => {
                    let held = document.create_text(&node.value);
                    if let Some(parent) = into {
                        parent.append_child(held);
                    }
                    Found::Text(held)
                }
            };
            known.push((found, *child));
        }
    }
    let mut context = sxd_xpath::Context::new();
    context.set_namespace("xml", "http://www.w3.org/XML/1998/namespace");
    for (prefix, uri) in &item.prefixes {
        context.set_namespace(prefix, uri);
    }
    let start = known.iter().find(|(_, id)| *id == from).map(|(node, _)| *node).ok_or_else(failed)?;
    let sxd_xpath::Value::Nodeset(nodes) = expression.evaluate(&context, start).map_err(|_| failed())? else { return Err(failed()) };
    let numbers: std::collections::HashMap<Found<'_>, u32> = known.into_iter().collect();
    Ok(nodes.document_order().into_iter().filter_map(|node| numbers.get(&node).copied()).collect())
}

impl WorkbookAutomation {
    pub(super) fn register_custom_xml(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method};
        handlers.on("Workbook", "CustomXMLParts", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, meta| Ok(xml("CustomXMLParts", meta.workbook, XmlPlace::Parts(None))))
        });
        handlers.on("CustomXMLParts", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.listed_parts(t)?.len() as i32))
        });
        handlers.on("CustomXMLParts", "Item", Get, |m, t, c| {
            let parts = m.listed_parts(t)?;
            let found = match c.arg(0) {
                // A text is the namespace of the part, as Microsoft's examples use it.
                AutoValue::Text(namespace) => {
                    let namespace = namespace.to_string_lossy();
                    let mut found = None;
                    for part in &parts {
                        if found.is_none() && m.namespace_of_part(t, part)? == namespace {
                            found = Some(part);
                        }
                    }
                    found
                }
                index => usize::try_from(geometry::integer(index)?).ok().and_then(|at| parts.get(at.checked_sub(1)?)),
            };
            let part = found.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
            Ok(xml("CustomXMLPart", place(t)?.0, XmlPlace::Part(part.id.clone())))
        });
        handlers.on("CustomXMLParts", "SelectByID", Method, |m, t, c| {
            let id = wanted(c, 0)?;
            let found = m.listed_parts(t)?.into_iter().find(|part| part.id.eq_ignore_ascii_case(&id));
            Ok(found.map_or(AutoValue::Empty, |part| xml("CustomXMLPart", place(t).map_or(0, |at| at.0), XmlPlace::Part(part.id))))
        });
        handlers.on("CustomXMLParts", "SelectByNamespace", Method, |m, t, c| {
            let namespace = wanted(c, 0)?;
            m.with_target(t, |_, meta| Ok(xml("CustomXMLParts", meta.workbook, XmlPlace::Parts(Some(namespace.clone())))))
        });
        handlers.on("CustomXMLParts", "Add", Method, Self::add_xml_part);

        handlers.on("CustomXMLPart", "Id", Get, |m, t, c| {
            no_args(c)?;
            m.with_item(t, |_| Ok(AutoValue::text(part_id(t)?.1)))
        });
        handlers.on("CustomXMLPart", "BuiltIn", Get, |m, t, c| {
            no_args(c)?;
            m.with_item(t, |_| Ok(AutoValue::Bool(BUILT_IN.contains(&part_id(t)?.1))))
        });
        handlers.on("CustomXMLPart", "NamespaceURI", Get, |m, t, c| {
            no_args(c)?;
            m.with_item(t, |item| Ok(AutoValue::text(item.tree.root().map_or("", |root| &item.tree.node(root).namespace))))
        });
        handlers.on("CustomXMLPart", "XML", Get, |m, t, c| {
            no_args(c)?;
            m.with_item(t, |item| Ok(AutoValue::text(&item.tree.xml(DOCUMENT))))
        });
        handlers.on("CustomXMLPart", "DocumentElement", Get, |m, t, c| {
            no_args(c)?;
            m.with_item(t, |item| m.node_or_nothing(t, item.tree.root()))
        });
        handlers.on("CustomXMLPart", "NamespaceManager", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, id) = part_id(t)?;
            m.with_item(t, |_| Ok(xml("CustomXMLPrefixMappings", workbook, XmlPlace::Prefixes(id.to_owned()))))
        });
        handlers.on("CustomXMLPart", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let (_, id) = part_id(t)?;
            m.with_item(t, |_| Ok(AutoValue::Empty))?;
            if BUILT_IN.contains(&id) {
                return Err(kept());
            }
            m.change_parts(|parts| parts.retain(|part| part.id != id))
        });
        handlers.on("CustomXMLPart", "LoadXML", Method, |m, t, c| {
            let text = wanted(c, 0)?;
            m.with_item(t, |item| if item.tree.root().is_some() { Err(loaded()) } else { Ok(AutoValue::Empty) })?;
            if XmlTree::parse(source(&text).as_bytes()).is_err() {
                return Ok(AutoValue::Bool(false));
            }
            m.change_item(t, |item| {
                item.tree.load(source(&text).as_bytes()).map_err(|_| failed())?;
                item.prefixes = all_prefixes(&item.tree);
                Ok(AutoValue::Bool(true))
            })
        });
        handlers.on("CustomXMLPart", "AddNode", Method, |m, t, c| {
            let parent = node_arg(t, c, 0)?.ok_or_else(failed)?;
            let (node, next) = (new_node(c, 1, 2, 4, 5)?, node_arg(t, c, 3)?);
            m.change_item(t, |item| {
                let next = next.filter(|_| node.kind != XmlNodeKind::Attribute);
                let id = add_node(&mut item.tree, node.clone());
                insert(&mut item.tree, parent, id, next).map(|()| AutoValue::Empty)
            })
        });
        for class in ["CustomXMLPart", "CustomXMLNode"] {
            for member in ["SelectNodes", "SelectSingleNode"] {
                handlers.on(class, member, Method, |m, t, c| {
                    let expression = wanted(c, 0)?;
                    let from = node_id(t).unwrap_or(DOCUMENT);
                    m.with_item(t, |item| {
                        let found = select(item, from, &expression)?;
                        if c.member.name == "SelectNodes" { m.nodes(t, found) } else { m.node_or_nothing(t, found.first().copied()) }
                    })
                });
            }
        }

        handlers.on("CustomXMLNodes", "Count", Get, |m, t, c| {
            no_args(c)?;
            let XmlPlace::Nodes(_, nodes) = place(t)?.1 else { return Err(geometry::type_mismatch()) };
            m.with_item(t, |_| Ok(AutoValue::I4(nodes.len() as i32)))
        });
        handlers.on("CustomXMLNodes", "Item", Get, |m, t, c| {
            let XmlPlace::Nodes(_, nodes) = place(t)?.1 else { return Err(geometry::type_mismatch()) };
            let at = usize::try_from(geometry::integer(c.arg(0))?).ok().and_then(|at| nodes.get(at.checked_sub(1)?).copied());
            let at = at.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
            m.with_item(t, |_| m.node_or_nothing(t, Some(at)))
        });

        Self::register_xml_nodes(handlers);

        handlers.on("CustomXMLPrefixMappings", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_item(t, |item| Ok(AutoValue::I4(item.prefixes.len() as i32)))
        });
        handlers.on("CustomXMLPrefixMappings", "Item", Get, |m, t, c| {
            let (workbook, id) = part_id(t)?;
            m.with_item(t, |item| {
                let at = match c.arg(0) {
                    AutoValue::Text(prefix) => item.prefixes.iter().position(|(held, _)| *held == prefix.to_string_lossy()),
                    index => usize::try_from(geometry::integer(index)?).ok().and_then(|at| at.checked_sub(1)).filter(|at| *at < item.prefixes.len()),
                };
                let at = at.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                Ok(xml("CustomXMLPrefixMapping", workbook, XmlPlace::Prefix(id.to_owned(), at as u32)))
            })
        });
        handlers.on("CustomXMLPrefixMappings", "AddNamespace", Method, |m, t, c| {
            let (prefix, uri) = (wanted(c, 0)?, wanted(c, 1)?);
            if !is_xml_name(&prefix) || prefix.eq_ignore_ascii_case("xml") || prefix.eq_ignore_ascii_case("xmlns") {
                return Err(failed());
            }
            m.with_item(t, |item| {
                match item.prefixes.iter_mut().find(|(held, _)| *held == prefix) {
                    // The prefixes a part starts with are the store's own.
                    Some((_, held)) if *held != uri && prefix.strip_prefix("ns").is_some_and(|n| n.parse::<u32>().is_ok()) => return Err(in_use()),
                    Some((_, held)) => held.clone_from(&uri),
                    None => item.prefixes.push((prefix.clone(), uri.clone())),
                }
                Ok(AutoValue::Empty)
            })
        });
        for member in ["LookupNamespace", "LookupPrefix"] {
            handlers.on("CustomXMLPrefixMappings", member, Method, |m, t, c| {
                let asked = wanted(c, 0)?;
                m.with_item(t, |item| {
                    let found = item.prefixes.iter().find_map(|(prefix, uri)| {
                        let (key, answer) = if c.member.name == "LookupPrefix" { (uri, prefix) } else { (prefix, uri) };
                        (*key == asked).then_some(answer.as_str())
                    });
                    Ok(AutoValue::text(found.unwrap_or("")))
                })
            });
        }
        for member in ["Prefix", "NamespaceURI"] {
            handlers.on("CustomXMLPrefixMapping", member, Get, |m, t, c| {
                no_args(c)?;
                let XmlPlace::Prefix(_, at) = place(t)?.1 else { return Err(geometry::type_mismatch()) };
                m.with_item(t, |item| {
                    let (prefix, uri) = item.prefixes.get(*at as usize).ok_or_else(failed)?;
                    Ok(AutoValue::text(if c.member.name == "Prefix" { prefix } else { uri }))
                })
            });
        }
    }

    fn register_xml_nodes(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        for member in ["BaseName", "NamespaceURI", "NodeType", "NodeValue", "Text", "XML", "XPath", "HasChildNodes"] {
            let kind = if member == "HasChildNodes" { Method } else { Get };
            handlers.on("CustomXMLNode", member, kind, |m, t, c| {
                no_args(c)?;
                let id = node_id(t)?;
                m.with_item(t, |item| {
                    let node = item.tree.node(id);
                    Ok(match c.member.name.as_str() {
                        "BaseName" => AutoValue::text(match node.kind {
                            XmlNodeKind::Text => "#text",
                            XmlNodeKind::CData => "#cdata-section",
                            XmlNodeKind::Comment => "#comment",
                            XmlNodeKind::Document => "#document",
                            _ => &node.name,
                        }),
                        "NamespaceURI" => AutoValue::text(&node.namespace),
                        "NodeType" => AutoValue::I4(node.kind as i32),
                        // Of an element Excel gives its XML.
                        "NodeValue" if matches!(node.kind, XmlNodeKind::Element | XmlNodeKind::Document) => AutoValue::text(&item.tree.xml(id)),
                        "NodeValue" => AutoValue::text(&node.value),
                        "Text" => AutoValue::text(&item.tree.text(id)),
                        "XML" => AutoValue::text(&item.tree.xml(id)),
                        "XPath" if !item.tree.is_in(id) => return Err(AutoError::excel(424, "Object required")),
                        "XPath" => AutoValue::text(&path(item, id)),
                        _ => AutoValue::Bool(node.kind == XmlNodeKind::Element && !node.children.is_empty()),
                    })
                })
            });
        }
        for member in ["NodeValue", "Text"] {
            handlers.on("CustomXMLNode", member, Put, |m, t, c| {
                let (id, value) = (node_id(t)?, wanted(c, 0)?);
                m.change_item(t, |item| {
                    let kind = item.tree.node(id).kind;
                    // An element has text and no value of its own.
                    if kind == XmlNodeKind::Element && c.member.name == "NodeValue" {
                        return Err(no_value());
                    }
                    if kind == XmlNodeKind::Document || (kind == XmlNodeKind::Comment && (value.contains("--") || value.ends_with('-')))
                        || (kind == XmlNodeKind::ProcessingInstruction && value.contains("?>"))
                    {
                        return Err(failed());
                    }
                    item.tree.set_text(id, &value);
                    Ok(AutoValue::Empty)
                })
            });
        }
        for member in ["Attributes", "ChildNodes"] {
            handlers.on("CustomXMLNode", member, Get, |m, t, c| {
                no_args(c)?;
                let id = node_id(t)?;
                m.with_item(t, |item| {
                    let node = item.tree.node(id);
                    m.nodes(t, if c.member.name == "Attributes" { node.attributes.clone() } else { node.children.clone() })
                })
            });
        }
        for member in ["FirstChild", "LastChild", "NextSibling", "PreviousSibling", "ParentNode"] {
            handlers.on("CustomXMLNode", member, Get, |m, t, c| {
                no_args(c)?;
                let id = node_id(t)?;
                m.with_item(t, |item| {
                    let node = item.tree.node(id);
                    let beside = |step: isize| {
                        let children = &item.tree.node(node.parent?).children;
                        let at = children.iter().position(|child| *child == id)?;
                        children.get(at.checked_add_signed(step)?).copied()
                    };
                    m.node_or_nothing(t, match c.member.name.as_str() {
                        "FirstChild" => node.children.first().copied(),
                        "LastChild" => node.children.last().copied(),
                        "NextSibling" => beside(1),
                        "PreviousSibling" => beside(-1),
                        _ => node.parent,
                    })
                })
            });
        }
        handlers.on("CustomXMLNode", "OwnerPart", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, id) = part_id(t)?;
            m.with_item(t, |_| Ok(xml("CustomXMLPart", workbook, XmlPlace::Part(id.to_owned()))))
        });
        handlers.on("CustomXMLNode", "OwnerDocument", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, _) = part_id(t)?;
            m.with_item(t, |_| Ok(AutoValue::Object(object("Workbook", ObjectKey::Workbook(workbook)))))
        });
        // The members that put something in: a node from its name and value, or the element some XML is.
        for member in ["AppendChildNode", "InsertNodeBefore", "ReplaceChildNode", "AppendChildSubtree", "InsertSubtreeBefore", "ReplaceChildSubtree"] {
            handlers.on("CustomXMLNode", member, Method, |m, t, c| {
                let (parent, member) = (node_id(t)?, c.member.name.as_str());
                let subtree = if member.contains("Subtree") { Some(wanted(c, 0)?) } else { None };
                let node = match (&subtree, member) {
                    (Some(_), _) => None,
                    (None, "ReplaceChildNode") => Some(new_node(c, 1, 2, 3, 4)?),
                    (None, _) => Some(new_node(c, 0, 1, 2, 3)?),
                };
                let beside = match member {
                    "InsertNodeBefore" => node_arg(t, c, 4)?,
                    "InsertSubtreeBefore" | "ReplaceChildSubtree" => node_arg(t, c, 1)?,
                    "ReplaceChildNode" => node_arg(t, c, 0)?,
                    _ => None,
                };
                m.change_item(t, |item| {
                    let id = match (&subtree, &node) {
                        (Some(text), _) => item.tree.fragment(source(text)).map_err(|_| no_subtree())?,
                        (None, Some(node)) => add_node(&mut item.tree, node.clone()),
                        (None, None) => return Err(failed()),
                    };
                    if member.starts_with("Replace") {
                        replace(&mut item.tree, parent, beside.ok_or_else(failed)?, id)?;
                    } else {
                        insert(&mut item.tree, parent, id, beside)?;
                    }
                    Ok(AutoValue::Empty)
                })
            });
        }
        for member in ["Delete", "RemoveChild"] {
            handlers.on("CustomXMLNode", member, Method, |m, t, c| {
                let held = node_id(t)?;
                let child = if c.member.name == "Delete" {
                    no_args(c)?;
                    None
                } else {
                    Some(node_arg(t, c, 0)?.ok_or_else(failed)?)
                };
                m.change_item(t, |item| {
                    let gone = child.unwrap_or(held);
                    if item.tree.root() == Some(gone) {
                        return Err(AutoError::excel(
                            -2_147_024_809,
                            "This operation failed because one or more changes made during events were invalid.",
                        ));
                    }
                    if !item.tree.is_in(gone) || child.is_some_and(|child| item.tree.node(child).parent != Some(held)) {
                        return Err(failed());
                    }
                    item.tree.take_out(gone);
                    Ok(AutoValue::Empty)
                })
            });
        }
    }

    /// `Parent` inside a part. The document element belongs to the part, another node to the list of the nodes beside it,
    /// and that list to the node it is of; the prefixes, and nodes an XPath found, belong to the part.
    pub(super) fn xml_parent(&self, target: &ObjectRef) -> Reply {
        let (workbook, id) = part_id(target)?;
        self.with_item(target, |item| {
            let beside = |node: u32| {
                let parent = item.tree.node(item.tree.node(node).parent?);
                Some(if parent.attributes.contains(&node) { parent.attributes.clone() } else { parent.children.clone() })
            };
            match place(target)?.1 {
                XmlPlace::Node(_, node) if *node != DOCUMENT && item.tree.root() != Some(*node) => {
                    return self.nodes(target, beside(*node).unwrap_or_else(|| vec![*node]));
                }
                XmlPlace::Nodes(_, nodes) => {
                    if let Some(first) = nodes.first().filter(|first| beside(**first).as_ref() == Some(nodes))
                        && let Some(owner) = item.tree.node(*first).parent.filter(|owner| *owner != DOCUMENT)
                    {
                        return self.node_or_nothing(target, Some(owner));
                    }
                }
                XmlPlace::Prefix(id, _) => return Ok(xml("CustomXMLPrefixMappings", workbook, XmlPlace::Prefixes(id.clone()))),
                _ => {}
            }
            Ok(xml("CustomXMLPart", workbook, XmlPlace::Part(id.to_owned())))
        })
    }

    fn node_or_nothing(&self, target: &ObjectRef, node: Option<u32>) -> Reply {
        let (workbook, id) = part_id(target)?;
        Ok(node.map_or(AutoValue::Empty, |node| xml("CustomXMLNode", workbook, XmlPlace::Node(id.to_owned(), node))))
    }

    fn nodes(&self, target: &ObjectRef, nodes: Vec<u32>) -> Reply {
        let (workbook, id) = part_id(target)?;
        Ok(xml("CustomXMLNodes", workbook, XmlPlace::Nodes(id.to_owned(), nodes)))
    }

    /// The parts of the workbook, the built-in ones first.
    fn xml_parts(&self, target: &ObjectRef) -> Result<Vec<CustomXmlPart>, AutoError> {
        let mut found = None;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("CustomXMLParts inside a worksheet function", XML));
            };
            let host = session.host();
            let unread = |why: String| AutoError::not_modelled(format!("The custom XML parts of this file: {why}"), XML);
            let properties = host.document_properties().map_err(|why| unread(why.to_string()))?;
            let mut parts = built_in_parts(&properties);
            parts.extend(host.custom_xml_parts().map_err(|why| unread(why.to_string()))?);
            found = Some(parts);
            Ok(AutoValue::Empty)
        })?;
        found.ok_or_else(failed)
    }

    /// The parts of a `CustomXMLParts` object.
    fn listed_parts(&self, target: &ObjectRef) -> Result<Vec<CustomXmlPart>, AutoError> {
        let mut parts = self.xml_parts(target)?;
        if let XmlPlace::Parts(Some(namespace)) = place(target)?.1 {
            let mut kept = Vec::new();
            for part in parts {
                if self.namespace_of_part(target, &part)? == *namespace {
                    kept.push(part);
                }
            }
            parts = kept;
        }
        Ok(parts)
    }

    fn namespace_of_part(&self, target: &ObjectRef, part: &CustomXmlPart) -> Result<String, AutoError> {
        self.open_item(place(target)?.0, part, |item| Ok(item.tree.root().map_or(String::new(), |root| item.tree.node(root).namespace.clone())))
    }

    /// The part as a tree: the one that is open, or read again where the workbook has other content.
    fn open_item<T>(&self, workbook: u64, part: &CustomXmlPart, work: impl FnOnce(&mut OpenItem) -> Result<T, AutoError>) -> Result<T, AutoError> {
        let runtime = self.runtime();
        let mut open = runtime.app.custom_xml.borrow_mut();
        let key = (workbook, part.id.clone());
        if open.get(&key).is_none_or(|item| item.content != part.content) {
            open.insert(key.clone(), opened(&part.content)?);
        }
        work(open.get_mut(&key).ok_or_else(failed)?)
    }

    fn with_item(&self, target: &ObjectRef, work: impl FnOnce(&mut OpenItem) -> Reply) -> Reply {
        // The tree of a part that was read again (after an undo) can hold fewer nodes than one an object still names.
        let named = match place(target)?.1 {
            XmlPlace::Node(_, node) => vec![*node],
            XmlPlace::Nodes(_, nodes) => nodes.clone(),
            _ => Vec::new(),
        };
        let work = |item: &mut OpenItem| {
            if named.iter().all(|node| item.tree.has(*node)) { work(item) } else { Err(failed()) }
        };
        let (workbook, id) = part_id(target)?;
        if let Some(part) = self.xml_parts(target)?.into_iter().find(|part| part.id == id) {
            return self.open_item(workbook, &part, work);
        }
        // A deleted part can still be read.
        let runtime = self.runtime();
        let mut open = runtime.app.custom_xml.borrow_mut();
        work(open.get_mut(&(workbook, id.to_owned())).ok_or_else(failed)?)
    }

    /// Changes the tree of a part and the workbook with it; where the change fails neither is changed.
    fn change_item(&self, target: &ObjectRef, change: impl FnOnce(&mut OpenItem) -> Reply) -> Reply {
        let (workbook, id) = part_id(target)?;
        if BUILT_IN.contains(&id) {
            return Err(AutoError::not_modelled("Changing a built-in CustomXMLPart", XML));
        }
        let mut changed = None;
        let reply = self.with_item(target, |item| {
            let mut item = item.clone();
            let reply = change(&mut item)?;
            for (_, uri) in starting_prefixes(&item.tree) {
                if !item.prefixes.iter().any(|(_, held)| *held == uri) {
                    let name = (0..).map(|n| format!("ns{n}")).find(|name| !item.prefixes.iter().any(|(held, _)| held == name));
                    item.prefixes.push((name.unwrap_or_default(), uri));
                }
            }
            item.content = written(&item.tree);
            changed = Some(item);
            Ok(reply)
        })?;
        let item = changed.ok_or_else(failed)?;
        self.change_parts(|parts| {
            if let Some(part) = parts.iter_mut().find(|part| part.id == id) {
                part.content.clone_from(&item.content);
            }
        })?;
        self.runtime().app.custom_xml.borrow_mut().insert((workbook, id.to_owned()), item);
        Ok(reply)
    }

    fn change_parts(&self, change: impl Fn(&mut Vec<CustomXmlPart>)) -> Reply {
        self.with_write(|session| {
            let mut parts = session.host().custom_xml_parts()
                .map_err(|why| AutoError::not_modelled(format!("The custom XML parts of this file: {why}"), XML))?;
            change(&mut parts);
            session.set_custom_xml_parts(parts);
            Ok(AutoValue::Empty)
        })
    }

    /// `CustomXMLParts.Add(XML, SchemaCollection)`.
    fn add_xml_part(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !matches!(call.arg(1), AutoValue::Missing | AutoValue::Empty) {
            return Err(AutoError::not_modelled("CustomXMLParts.Add SchemaCollection", XML));
        }
        // A part without XML is loaded later (`LoadXML`).
        let text = text_arg(call, 0)?.unwrap_or_default();
        let tree = if text.is_empty() { XmlTree::default() } else { XmlTree::parse(source(&text).as_bytes()).map_err(|_| failed())? };
        let held: Vec<String> = self.xml_parts(target)?.into_iter().map(|part| part.id.to_ascii_uppercase()).collect();
        let namespace = tree.root().map_or(String::new(), |root| tree.node(root).namespace.clone());
        let id = new_id(&text, &held);
        let part = CustomXmlPart {
            id: id.clone(),
            content: if text.is_empty() { Vec::new() } else { written(&tree) },
            schemas: Some(namespace).filter(|uri| !uri.is_empty()).into_iter().collect(),
        };
        self.change_parts(|parts| parts.push(part.clone()))?;
        Ok(xml("CustomXMLPart", place(target)?.0, XmlPlace::Part(id)))
    }
}

/// An ID no part of the workbook has. The same XML in the same workbook gets the same one.
fn new_id(text: &str, held: &[String]) -> String {
    for turn in 0u64.. {
        let mut halves = [0u64; 2];
        for (index, half) in halves.iter_mut().enumerate() {
            // FNV-1a.
            *half = 0xcbf2_9ce4_8422_2325 ^ (turn << 8) ^ (held.len() as u64) << 1 ^ index as u64;
            for byte in text.bytes() {
                *half = (*half ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        let [high, low] = halves;
        let id = format!(
            "{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}",
            high >> 32, (high >> 16) & 0xFFFF, high & 0xFFF, 0x8000 | (low >> 48) & 0x3FFF, low & 0xFFFF_FFFF_FFFF
        );
        if !held.contains(&id) {
            return id;
        }
    }
    String::new()
}

fn built_in_parts(properties: &calc_doc::DocumentProperties) -> Vec<CustomXmlPart> {
    let element = |name: &str, value: &Option<String>| match value {
        Some(value) => format!("<{name}>{}</{name}>", value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")),
        None => format!("<{name}/>"),
    };
    let core = format!(
        "<cp:coreProperties xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\">{}</cp:coreProperties>",
        [
            element("dc:creator", &properties.author), element("cp:keywords", &properties.keywords),
            element("dc:description", &properties.description), element("dc:subject", &properties.subject),
            element("dc:title", &properties.title), element("cp:category", &properties.category),
            element("cp:contentStatus", &properties.status),
        ].concat(),
    );
    let extended = format!(
        "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">{}{}</Properties>",
        element("Company", &properties.company), element("Manager", &properties.manager),
    );
    let cover = "<CoverPageProperties xmlns=\"http://schemas.microsoft.com/office/2006/coverPageProps\"><PublishDate/><Abstract/><CompanyAddress/><CompanyPhone/><CompanyFax/><CompanyEmail/></CoverPageProperties>".to_owned();
    BUILT_IN.into_iter().zip([core, extended, cover])
        .map(|(id, content)| CustomXmlPart { id: id.into(), content: content.into_bytes(), schemas: Vec::new() })
        .collect()
}
