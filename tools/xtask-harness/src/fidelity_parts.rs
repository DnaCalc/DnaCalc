//! What a save changed in a package, part by part (`cargo xtask fidelity`): each part of the opened
//! package compared with the saved one's, XML by element, attribute and text, everything else by its
//! bytes. The order of attributes, the prefixes and the white space between elements don't count;
//! the order of elements does.
//!
//! A difference is a line `<part>: <path> <what>`: the part's name with its number taken out
//! (`xl/worksheets/sheet#.xml`), the path of local names, and what became of it, so that the same
//! loss in many workbooks counts as one line.

use calc_doc::{MemorySource, OpenPolicy, Package, PackageRead, XmlEvent, XmlPart};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The most changed places of one part that are looked at.
const MOST: usize = 5000;

/// Element, attributes in name order, text, children.
struct Node {
    name: String,
    attributes: BTreeMap<String, String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn same(&self, other: &Node) -> bool {
        self.name == other.name
            && self.attributes == other.attributes
            && self.text == other.text
            && self.children.len() == other.children.len()
            && self.children.iter().zip(&other.children).all(|(a, b)| a.same(b))
    }

    /// What tells this element from its siblings of the same name: the first of its identifying attributes.
    fn key(&self) -> String {
        let id = ["r", "ref", "sqref", "uri", "Id", "PartName", "Extension", "id", "name", "min", "idx", "numFmtId"]
            .iter()
            .find_map(|key| self.attributes.get(*key).map(|value| format!("{key}={value}")));
        format!("{} {}", self.name, id.unwrap_or_default())
    }
}

fn read(part: &XmlPart) -> Result<Node, String> {
    let mut reader = part.reader();
    let mut open = vec![Node { name: String::new(), attributes: BTreeMap::new(), text: String::new(), children: Vec::new() }];
    while let Some(event) = reader.next_event().map_err(|e| e.to_string())? {
        match event {
            XmlEvent::Start(element) => open.push(Node {
                name: element.name.local.as_str().to_owned(),
                attributes: element
                    .attributes
                    .iter()
                    .map(|a| {
                        // The prefix a qualified attribute usually has says enough here.
                        let short = a.name.namespace.as_deref().map_or("", |space| space.rsplit('/').next().unwrap_or(""));
                        let name = a.name.local.as_str();
                        (if short.is_empty() { name.to_owned() } else { format!("{short}:{name}") }, a.value.clone())
                    })
                    .collect(),
                text: String::new(),
                children: Vec::new(),
            }),
            XmlEvent::End(_) => {
                let mut node = open.pop().expect("an end after its start");
                let keeps = node.attributes.get("namespace:space").is_some_and(|v| v == "preserve");
                if !keeps && node.text.trim().is_empty() {
                    node.text.clear();
                }
                open.last_mut().expect("the document").children.push(node);
            }
            XmlEvent::Text(text) => open.last_mut().expect("the document").text.push_str(&text),
        }
    }
    Ok(open.swap_remove(0))
}

fn compare(a: &Node, b: &Node, path: &str, out: &mut Vec<String>) {
    if out.len() >= MOST {
        return;
    }
    for (name, value) in &a.attributes {
        match b.attributes.get(name) {
            None => out.push(format!("{path}@{name} lost")),
            Some(other) if other != value => out.push(format!("{path}@{name} changed")),
            Some(_) => {}
        }
    }
    for name in b.attributes.keys().filter(|name| !a.attributes.contains_key(*name)) {
        out.push(format!("{path}@{name} added"));
    }
    if a.text != b.text {
        out.push(format!("{path} text changed"));
    }
    // Children pair up by their key and, among equal keys, by their order.
    let keyed = |node: &Node| {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        node.children
            .iter()
            .map(|child| {
                let key = child.key();
                let count = seen.entry(key.clone()).or_default();
                *count += 1;
                format!("{key} {count}")
            })
            .collect::<Vec<_>>()
    };
    let same_names = a.children.len() == b.children.len()
        && a.children.iter().zip(&b.children).all(|(x, y)| x.name == y.name);
    let (ka, kb) = (keyed(a), keyed(b));
    if same_names && ka != kb && !matches!(a.name.as_str(), "sheetData" | "row") {
        for (x, y) in a.children.iter().zip(&b.children).filter(|(x, y)| !x.same(y)) {
            compare(x, y, &format!("{path}/{}", x.name), out);
        }
        return;
    }
    let places: BTreeMap<&String, usize> = kb.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let (mut last, mut moved) = (0, BTreeSet::new());
    for (child, key) in a.children.iter().zip(&ka) {
        let below = format!("{path}/{}", child.name);
        match places.get(key) {
            None => out.push(format!("{below} lost")),
            Some(&at) => {
                if at < last {
                    moved.insert(below.clone());
                }
                last = last.max(at);
                if !child.same(&b.children[at]) {
                    compare(child, &b.children[at], &below, out);
                }
            }
        }
    }
    out.extend(moved.into_iter().map(|below| format!("{below} moved")));
    let had: BTreeSet<&String> = ka.iter().collect();
    for (child, _) in b.children.iter().zip(&kb).filter(|(_, key)| !had.contains(key)) {
        out.push(format!("{path}/{} added", child.name));
    }
}

fn numberless(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

/// Every difference between the packages `opened` and `saved`, with how often it is there.
pub fn differences(opened: &[u8], saved: &[u8]) -> Result<BTreeMap<String, u64>, String> {
    let open = |bytes: &[u8], which: &str| {
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
        calc_doc::open(source, &OpenPolicy::default()).map_err(|e| format!("{which}: {e}"))
    };
    let (a, b) = (open(opened, "opened")?, open(saved, "saved")?);
    Ok(packages(a.package(), b.package()))
}

fn packages(a: &Package, b: &Package) -> BTreeMap<String, u64> {
    let mut found: BTreeMap<String, u64> = BTreeMap::new();
    let mut add = |line: String| *found.entry(line).or_default() += 1;
    for part in a.parts() {
        let short = numberless(part.name());
        let Some(other) = b.part(part.name()) else {
            add(format!("{short}: part lost"));
            continue;
        };
        if part.content_type() != other.content_type() {
            add(format!("{short}: content type changed"));
        }
        if part.size() == other.size() && part.crc32() == other.crc32() {
            continue;
        }
        let lower = part.name().to_ascii_lowercase();
        if ![".xml", ".rels", ".vml"].iter().any(|end| lower.ends_with(end)) {
            add(format!("{short}: bytes changed"));
            continue;
        }
        let tree = |package: &Package| {
            package.read_xml(part.name()).map_err(|e| e.to_string()).and_then(|xml| read(&xml))
        };
        match (tree(a), tree(b)) {
            (Ok(x), Ok(y)) => {
                let mut lines = Vec::new();
                compare(&x, &y, "", &mut lines);
                lines.into_iter().for_each(|line| add(format!("{short}: {line}")));
            }
            (Err(_), _) => add(format!("{short}: bytes changed, the opened part is no XML")),
            (_, Err(why)) => add(format!("{short}: the saved part can't be read: {why}")),
        }
    }
    for part in b.parts().iter().filter(|part| a.part(part.name()).is_none()) {
        add(format!("{}: part added", numberless(part.name())));
    }
    found
}
