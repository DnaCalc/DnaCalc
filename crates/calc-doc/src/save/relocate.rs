//! Rewrite workbook-relative external file hyperlinks for an XML Save As.

use super::author::Changes;
use super::parts;
use super::reader::Reader;
use super::text::{RawTag, Splice};
use super::{SaveRefusal, strings};
use crate::opc::{Package, RELATIONSHIPS_NAMESPACE, TargetMode};
use crate::xml::XmlEvent;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// The source and destination directories of a save on the same filesystem root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRelocation {
    source: Vec<String>,
    destination: Vec<String>,
    /// The links that are relative to another folder than `source`, by target; `None` for one on another root.
    held: BTreeMap<String, Option<Vec<String>>>,
}

impl SaveRelocation {
    /// Describe a move between two distinct absolute directories on the same filesystem root.
    /// The caller supplies the directories. Planning a save performs no filesystem lookups.
    pub fn between(source: &Path, destination: &Path) -> Option<Self> {
        let (source_root, source) = directory(source)?;
        let (destination_root, destination) = directory(destination)?;
        (same_component(&source_root, &destination_root) && source != destination).then_some(Self {
            source,
            destination,
            held: BTreeMap::new(),
        })
    }

    /// Describe the save of a workbook whose links are not all relative to the folder it is in now. `held` gives the
    /// folder that each of those targets belongs to; every other link belongs to `source`.
    pub fn with_links(source: &Path, destination: &Path, held: &BTreeMap<String, PathBuf>) -> Option<Self> {
        let (root, to) = directory(destination)?;
        let folder = |path: &Path| directory(path).filter(|(own, _)| same_component(own, &root)).map(|(_, parts)| parts);
        let held: BTreeMap<_, _> = held.iter().map(|(target, path)| (target.clone(), folder(path))).collect();
        let source = folder(source).unwrap_or_else(|| to.clone());
        (source != to || !held.is_empty()).then_some(Self { source, destination: to, held })
    }

    fn target(&self, value: &str) -> Option<String> {
        let source = match self.held.get(value) {
            Some(folder) => folder.as_ref()?,
            None => &self.source,
        };
        // The file moves and the place in it stays: Excel takes `notes.html#cost` along as `../notes.html` with the
        // location `cost` (16.0.20729.20116, 26 Dec 2026), which a target with a fragment says too.
        match value.split_once('#') {
            Some((file, place)) => Some(format!("{}#{place}", self.file(file, source)?)),
            None => self.file(value, source),
        }
    }

    /// The path of the file `value`, which is relative to `source`, from the destination.
    fn file(&self, value: &str, source: &[String]) -> Option<String> {
        // An absolute URI, an absolute filesystem path or a fragment alone has its own base.
        if value.is_empty() || value.starts_with(['/', '\\']) || value.contains([':', '?']) {
            return None;
        }
        let mut target: Vec<_> = source.iter().map(String::as_str).collect();
        for piece in value.split(['/', '\\']) {
            match piece {
                "" | "." => {}
                ".." => {
                    target.pop()?;
                }
                name => target.push(name),
            }
        }
        let mut relative = relative_to(&target, &self.destination);
        if relative == relative_to(&target, source) {
            // Excel keeps the incoming spelling when moving does not change the relative path.
            return None;
        }
        if value.ends_with(['/', '\\']) {
            relative.push('/');
        }
        Some(relative)
    }
}

fn directory(path: &Path) -> Option<(String, Vec<String>)> {
    if !path.is_absolute() {
        return None;
    }
    let mut root = String::new();
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => root = prefix.as_os_str().to_str()?.to_owned(),
            Component::Normal(name) => parts.push(name.to_str()?.to_owned()),
            Component::ParentDir => {
                parts.pop();
            }
            Component::RootDir | Component::CurDir => {}
        }
    }
    Some((root, parts))
}

fn same_component(first: &str, second: &str) -> bool {
    if cfg!(windows) {
        first.eq_ignore_ascii_case(second)
    } else {
        first == second
    }
}

fn relative_to(target: &[&str], directory: &[String]) -> String {
    let common = target
        .iter()
        .zip(directory)
        .take_while(|(a, b)| same_component(a, b))
        .count();
    if common == target.len() && common == directory.len() {
        return ".".into();
    }
    std::iter::repeat_n("..", directory.len() - common)
        .chain(target[common..].iter().copied())
        .collect::<Vec<_>>()
        .join("/")
}

fn uses_workbook_directory(package: &Package) -> bool {
    let props = package.relationships_of(None).and_then(|relationships| {
        relationships
            .items()
            .iter()
            .find(|item| item.kind.ends_with("/extended-properties"))
            .and_then(|item| item.resolved.as_deref())
    });
    let Some(props) = props else { return true };
    let Ok(xml) = strings::read_part(package, props) else {
        return false;
    };
    crate::load::manifest::tree(&xml).is_ok_and(|root| {
        !root
            .children
            .iter()
            .any(|node| node.element.name.local == "HyperlinkBase" && node.text)
    })
}

pub(super) fn links(
    package: &Package,
    changes: &mut Changes,
    relocation: &SaveRelocation,
) -> Result<(), SaveRefusal> {
    if !uses_workbook_directory(package) {
        return Ok(());
    }
    let mut names: BTreeSet<_> = package
        .relationships()
        .iter()
        .filter(|rels| {
            rels.items()
                .iter()
                .any(|link| link.mode == TargetMode::External && link.kind.ends_with("/hyperlink"))
        })
        .map(|rels| rels.part().to_owned())
        .collect();
    names.extend(
        changes
            .rewritten
            .keys()
            .chain(changes.added.iter().map(|(name, _)| name))
            .filter(|name| name.ends_with(".rels"))
            .cloned(),
    );
    for name in names {
        if changes.removed.contains(&name) {
            continue;
        }
        let xml = parts::current_part(package, changes, &name, b"")?;
        let mut reader = Reader::new(&xml);
        let source = xml.bytes();
        let mut splice = Splice::new(source);
        let mut changed = false;
        while let Some((event, span)) = reader.next()? {
            if let XmlEvent::Start(element) = event
                && element.name.is(RELATIONSHIPS_NAMESPACE, "Relationship")
                && element.attribute("TargetMode") == Some("External")
                && element
                    .attribute("Type")
                    .is_some_and(|kind| kind.ends_with("/hyperlink"))
                && let Some(target) = element
                    .attribute("Target")
                    .and_then(|value| relocation.target(value))
            {
                let tag = RawTag::parse(&source[span.0..span.1]);
                splice.replace(
                    span,
                    &tag.rebuilt(&[("Target", Some(&target))], tag.is_empty()),
                );
                changed = true;
            }
        }
        if changed {
            parts::put_part(package, changes, &name, splice.finish());
        }
    }
    Ok(())
}
