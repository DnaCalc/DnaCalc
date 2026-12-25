//! The parts' names, relationships and content types of a binary save: the package of the opened file, with what the
//! planned SpreadsheetML package adds and leaves out.

use super::super::{Kind, Xml, binary_content_type, kind_of, relationships_part, xml_name};
use super::workbook::Workbook;
use super::{Node, Parts, Plan, Written};
use crate::opc::{CONTENT_TYPES_ENTRY, Package, resolve_target};
use std::collections::BTreeMap;

/// The binary part that a part of the converted package is.
pub(super) struct Place {
    pub(super) name: String,
    pub(super) kind: Kind,
    /// Whether the opened file has no such part.
    pub(super) new: bool,
}

pub(super) struct Names {
    places: BTreeMap<String, Place>,
    /// The binary content types of the new parts.
    types: BTreeMap<String, String>,
}

/// The content type that `[Content_Types].xml` gives a part.
fn content_type<'a>(types: &'a Node, part: &str) -> Option<&'a str> {
    let named = |node: &&Node| {
        node.name == "Override"
            && node.get("PartName").and_then(|name| name.strip_prefix('/')).is_some_and(|name| name.eq_ignore_ascii_case(part))
    };
    let extension = part.rsplit_once('.').map_or("", |(_, extension)| extension);
    let like = |node: &&Node| {
        node.name == "Default" && node.get("Extension").is_some_and(|held| held.eq_ignore_ascii_case(extension))
    };
    types.children.iter().find(named).or_else(|| types.children.iter().find(like))?.get("ContentType")
}

impl Names {
    pub(super) fn new(original: &Package, plan: &Plan<'_>) -> Written<Names> {
        let mut out = Names { places: BTreeMap::new(), types: BTreeMap::new() };
        for part in original.parts().iter().filter(|part| !part.name().ends_with(".rels")) {
            let kind = part.content_type().map_or(Ok(Kind::Kept), kind_of).map_err(str::to_owned)?;
            let name = if matches!(kind, Kind::Kept) { part.name().to_owned() } else { xml_name(part.name()) };
            if matches!(kind, Kind::Dropped) {
                continue;
            }
            out.places.insert(name, Place { name: part.name().to_owned(), kind, new: false });
        }
        let types = plan.content_types.map(Node::document).transpose()?;
        for (name, _) in plan.added.iter().filter(|(name, _)| !name.ends_with(".rels")) {
            let held = types.as_ref().and_then(|types| content_type(types, name));
            let held = held.ok_or_else(|| format!("the part {name} without a content type"))?;
            let (binary, kind, of) = match binary_content_type(held) {
                Some((kind, of)) => {
                    let stem = name.strip_suffix(".xml").unwrap_or(name);
                    let mut binary = format!("{stem}.bin");
                    let mut next = 1;
                    while original.part(&binary).is_some() || out.types.contains_key(&binary) {
                        binary = format!("{stem}_{next}.bin");
                        next += 1;
                    }
                    (binary, kind, of)
                }
                None => (name.clone(), Kind::Kept, held),
            };
            out.types.insert(binary.clone(), of.to_owned());
            out.places.insert(name.clone(), Place { name: binary, kind, new: true });
        }
        Ok(out)
    }

    /// The binary part that `name` is, a relationships part's by the part whose relationships it holds.
    pub(super) fn of(&self, name: &str) -> Option<&Place> {
        self.places.get(name).or_else(|| {
            let place = self.places.iter().find(|(held, _)| held.eq_ignore_ascii_case(name))?;
            Some(place.1)
        })
    }

    /// The part of the converted package that the binary part `name` became.
    pub(super) fn converted(&self, name: &str) -> Option<&str> {
        self.places.iter().find(|(_, place)| place.name.eq_ignore_ascii_case(name)).map(|(held, _)| held.as_str())
    }

    /// The tab that the worksheet part `name` of the planned package has.
    pub(super) fn tab(&self, name: &str, original: &Package, plan: &Plan<'_>, book: &Workbook<'_>) -> Option<u32> {
        let place = self.of(name)?;
        let workbook = super::super::binary_workbook(original)?;
        if place.new {
            let source = self.converted(&workbook)?;
            let items = Node::document(plan.rewritten.get(&relationships_part(source))?).ok()?;
            let own = items.children.iter().find(|item| {
                let target = item.get("Target").and_then(|target| resolve_target(Some(source), target));
                target.is_some_and(|target| target.eq_ignore_ascii_case(name))
            })?;
            return book.tab_of(own.get("Id")?);
        }
        let items = original.relationships_of(Some(&workbook))?.items();
        let own = items.iter().filter(|item| item.resolved.as_deref().is_some_and(|part| part.eq_ignore_ascii_case(&place.name)));
        own.filter_map(|item| book.tab_of(&item.id)).next()
    }

    /// The worksheet part (by its converted name) that the table part `name` belongs to.
    pub(super) fn table_sheet(&self, name: &str, original: &Package, plan: &Plan<'_>) -> Option<&str> {
        let table = &self.of(name)?.name;
        let sheets = self.places.iter().filter(|(_, place)| place.kind == Kind::Worksheet);
        for (sheet, place) in sheets {
            let relationships = relationships_part(sheet);
            let added = plan.added.iter().find(|(name, _)| *name == relationships).map(|(_, bytes)| bytes);
            let own = match plan.rewritten.get(&relationships).or(added) {
                Some(bytes) => Node::document(bytes).ok()?.children.iter().any(|item| {
                    let target = item.get("Target").and_then(|target| resolve_target(Some(sheet), target));
                    target.is_some_and(|target| target.eq_ignore_ascii_case(name))
                }),
                None => original.relationships_of(Some(&place.name)).is_some_and(|held| {
                    held.items().iter().any(|item| item.resolved.as_deref().is_some_and(|part| part.eq_ignore_ascii_case(table)))
                }),
            };
            if own {
                return Some(sheet);
            }
        }
        None
    }

    /// The part whose relationships the part `name` holds, in the converted package.
    fn source(name: &str) -> Option<String> {
        let (folder, file) = name.rsplit_once('/')?;
        let folder = folder.strip_suffix("_rels")?;
        Some(format!("{folder}{}", file.strip_suffix(".rels")?))
    }

    /// The name of the relationships part that `name` is; `None` for one of a part that is not kept.
    fn relationships_name(&self, name: &str) -> Option<String> {
        match Self::source(name)?.as_str() {
            "" => Some(name.to_owned()),
            source => Some(relationships_part(&self.of(source)?.name)),
        }
    }

    /// Writes a changed or new relationships part: a relationship that is the same keeps its target, and those that
    /// the conversion left out (what only speeds up Excel's reading) stay where their id is free.
    pub(super) fn relationships(
        &self,
        out: &mut Parts,
        original: &Package,
        converted: &Package,
        name: &str,
        new: &[u8],
    ) -> Written<()> {
        let source = Self::source(name).ok_or("a part of relationships without its part")?;
        let binary = self.relationships_name(name).ok_or("the relationships of an unknown part")?;
        let items = |package: &Package, name: &str| -> Written<Vec<Node>> {
            match package.part(name) {
                Some(part) => {
                    let bytes = package.read_part(part.name()).map_err(|error| error.to_string())?;
                    Ok(Node::document(&bytes)?.children)
                }
                None => Ok(Vec::new()),
            }
        };
        let (held, old, new) = (items(original, &binary)?, items(converted, name)?, Node::document(new)?.children);
        let id = |node: &Node| node.get("Id").map(str::to_owned);
        let mut written: Vec<Node> = Vec::new();
        for item in &held {
            let before = old.iter().find(|old| id(old) == id(item));
            let after = new.iter().find(|new| id(new) == id(item));
            match (before, after) {
                (Some(before), Some(after)) if before.attributes == after.attributes => written.push(item.clone()),
                (None, None) => written.push(item.clone()),
                _ => {}
            }
        }
        for item in &new {
            if written.iter().any(|written| id(written) == id(item)) {
                continue;
            }
            let mut item = item.clone();
            if item.get("TargetMode") != Some("External") {
                let target = item.get("Target").unwrap_or_default().to_owned();
                let part = Some(source.as_str()).filter(|source| !source.is_empty());
                let place = resolve_target(part, &target).and_then(|part| self.of(&part));
                if let Some(place) = place.filter(|place| !matches!(place.kind, Kind::Kept)) {
                    let file = place.name.rsplit('/').next().unwrap_or(&place.name);
                    let folder = target.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
                    item.attributes.insert("Target".to_owned(), format!("{folder}{file}"));
                }
            }
            written.push(item);
        }
        let mut x = Xml::new();
        let namespace = "http://schemas.openxmlformats.org/package/2006/relationships".to_owned();
        x.open("Relationships", &[("xmlns", namespace)]);
        for item in &written {
            let attributes: Vec<(&str, String)> = ["Id", "Type", "Target", "TargetMode"]
                .into_iter()
                .filter_map(|name| Some((name, item.get(name)?.to_owned())))
                .collect();
            x.empty("Relationship", &attributes);
        }
        x.close("Relationships");
        match original.part(&binary) {
            Some(_) if written == held => {}
            Some(part) => _ = out.rewritten.insert(part.name().to_owned(), x.out),
            None => out.added.push((binary, x.out)),
        }
        Ok(())
    }

    /// Leaves out the parts that the plan leaves out, and gives the content types of what is new.
    pub(super) fn finish(&self, out: &mut Parts, original: &Package, plan: &Plan<'_>) -> Written<()> {
        for name in plan.removed {
            let part = if name.ends_with(".rels") {
                self.relationships_name(name)
            } else {
                // What only speeds up the reading of a part goes with it.
                let place = self.of(name);
                for item in place.iter().filter_map(|place| original.relationships_of(Some(&place.name))).flat_map(|r| r.items()) {
                    let target = item.resolved.as_deref().and_then(|target| original.part(target));
                    if let Some(target) = target
                        && target.content_type().is_some_and(|held| kind_of(held) == Ok(Kind::Dropped))
                    {
                        out.removed.push(target.name().to_owned());
                    }
                }
                place.map(|place| place.name.clone())
            };
            // A calculation chain and the like are not in the converted package.
            if let Some(part) = part.and_then(|part| original.part(&part)) {
                out.removed.push(part.name().to_owned());
            }
        }
        if self.types.is_empty() && out.removed.is_empty() {
            return Ok(());
        }
        let mut types = original.content_types_xml().map_err(|error| error.to_string())?;
        let mut change = |remove: Option<&str>, add: &[(&str, &str)]| -> Written<()> {
            let bytes = crate::save::parts::content_types(&types, remove, add).map_err(|error| error.to_string())?;
            types = crate::xml::XmlPart::new(CONTENT_TYPES_ENTRY.into(), bytes, crate::xml::XmlLimits::default());
            Ok(())
        };
        for part in &out.removed {
            change(Some(part), &[])?;
        }
        let add: Vec<(&str, &str)> = self.types.iter().map(|(part, of)| (part.as_str(), of.as_str())).collect();
        change(None, &add)?;
        out.content_types = Some(types.bytes().to_vec());
        Ok(())
    }
}
