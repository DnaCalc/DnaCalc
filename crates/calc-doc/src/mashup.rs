//! The queries of a workbook in their own language: the `DataMashup` item that `Workbook.Queries` lists (dc-3zb90),
//! after [MS-QDEFF] 8.1. The item holds a package with one text, `Formulas/Section1.m`, and facts about each query. A
//! change writes that text and the queries it adds, renames or drops, and leaves the rest as it is.
mod language;

use crate::source::MemorySource;
use crate::xml::{XmlEvent, XmlLimits, XmlPart};
use crate::zip::{self, crc32::crc32};

/// The namespace of the item's document element.
pub const MASHUP: &str = "http://schemas.microsoft.com/DataMashup";
const WALL_UP: &str = "<FirewallEnabled>true</FirewallEnabled>";
const WALL_DOWN: &str = "<FirewallEnabled>false</FirewallEnabled>";
const SECTION: &str = "Formulas/Section1.m";

/// One query: its name, its formula and what its author says of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MashupQuery {
    pub name: String,
    pub formula: String,
    pub description: String,
}

/// The queries of an item, with everything else it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mashup {
    pub queries: Vec<MashupQuery>,
    /// The attributes of each query's section member other than its description, as the text has them.
    kept: Vec<Vec<String>>,
    parts: Vec<(String, Vec<u8>)>,
    permissions: Vec<u8>,
    metadata: String,
    /// The package that the metadata refers to.
    content: Vec<u8>,
    /// The attributes of the document element.
    root: Vec<(String, String)>,
}

impl Default for Mashup {
    fn default() -> Self {
        let part = |name: &str, text: &str| (name.to_owned(), [b"\xef\xbb\xbf", text.as_bytes()].concat());
        Self {
            queries: Vec::new(),
            kept: Vec::new(),
            parts: vec![
                part("Config/Package.xml", "<?xml version=\"1.0\" encoding=\"utf-8\"?><Package xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><Version>2.72.0.0</Version><MinVersion>2.21.0.0</MinVersion><Culture>en-US</Culture></Package>"),
                part("[Content_Types].xml", "<?xml version=\"1.0\" encoding=\"utf-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"xml\" ContentType=\"text/xml\" /><Default Extension=\"m\" ContentType=\"application/x-ms-m\" /></Types>"),
                (SECTION.to_owned(), Vec::new()),
            ],
            permissions: b"\xef\xbb\xbf<?xml version=\"1.0\" encoding=\"utf-8\"?><PermissionList xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\"><CanEvaluateFuturePackages>false</CanEvaluateFuturePackages><FirewallEnabled>true</FirewallEnabled></PermissionList>".to_vec(),
            metadata: "<?xml version=\"1.0\" encoding=\"utf-8\"?><LocalPackageMetadataFile xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\"><Items><Item><ItemLocation><ItemType>AllFormulas</ItemType><ItemPath /></ItemLocation><StableEntries><Entry Type=\"Relationships\" Value=\"sAAAAAA==\" /></StableEntries></Item></Items></LocalPackageMetadataFile>".to_owned(),
            content: stored(&[]),
            root: Vec::new(),
        }
    }
}

impl Mashup {
    /// Whether `content` is an item with queries.
    pub fn holds(content: &[u8]) -> bool {
        let xml = XmlPart::new("customXml/item.xml".into(), crate::custom_xml::as_utf8(content), XmlLimits::default());
        matches!(xml.reader().next_event(), Ok(Some(XmlEvent::Start(root))) if root.name.is(MASHUP, "DataMashup"))
    }

    /// Reads the item `content`, or tells what of it is not as the format says.
    pub fn read(content: &[u8]) -> Result<Self, String> {
        let xml = XmlPart::new("customXml/item.xml".into(), crate::custom_xml::as_utf8(content), XmlLimits::default());
        let mut reader = xml.reader();
        let (mut root, mut text) = (None, String::new());
        while let Some(event) = reader.next_event().map_err(|error| error.to_string())? {
            match event {
                XmlEvent::Start(element) if root.is_none() => {
                    if !element.name.is(MASHUP, "DataMashup") {
                        return Err("the item holds no queries".into());
                    }
                    root = Some(element.attributes.iter().filter(|own| own.name.namespace.is_none())
                        .map(|own| (own.name.local.to_string(), own.value.to_string())).collect());
                }
                XmlEvent::Text(piece) => text.push_str(&piece),
                _ => {}
            }
        }
        let bytes = decode(&text).ok_or("the queries are not in base64")?;
        let mut rest = Fields(&bytes);
        if rest.number() != Some(0) {
            return Err("the queries are of an unknown version".into());
        }
        let short = || "the queries end too soon".to_owned();
        let package = rest.field().ok_or_else(short)?;
        let permissions = rest.field().ok_or_else(short)?.to_vec();
        let mut facts = Fields(rest.field().ok_or_else(short)?);
        let (metadata, held) = if facts.0.is_empty() {
            (Self::default().metadata, Vec::new())
        } else {
            facts.number().ok_or_else(short)?;
            let text = facts.field().ok_or_else(short)?;
            let text = std::str::from_utf8(text).map_err(|error| error.to_string())?.trim_start_matches('\u{feff}').to_owned();
            (text, facts.field().unwrap_or_default().to_vec())
        };
        let source = MemorySource::new(package.to_vec());
        let archive = zip::read_archive(&source, &crate::PackageLimits::default()).map_err(|error| error.to_string())?;
        let mut parts = Vec::new();
        for entry in archive.entries.iter().filter(|entry| !entry.is_directory()) {
            parts.push((entry.name.clone(), zip::read_content(&source, entry).map_err(|error| error.to_string())?));
        }
        let section = parts.iter().find(|(name, _)| name == SECTION).ok_or("the queries have no text")?;
        let section = std::str::from_utf8(&section.1).map_err(|error| error.to_string())?.trim_start_matches('\u{feff}');
        let (queries, kept) = members(section)?.into_iter().unzip();
        // `write` makes it anew.
        parts.iter_mut().filter(|(name, _)| name == SECTION).for_each(|(_, text)| text.clear());
        Ok(Self { queries, kept, parts, permissions, metadata, content: held, root: root.unwrap_or_default() })
    }

    /// Whether a query may have this name.
    pub fn name_is_allowed(name: &str) -> bool {
        !name.is_empty() && !name.contains(['.', '"'])
    }

    /// The query of this name. Capital letters count.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.queries.iter().position(|query| query.name == name)
    }

    /// Adds a query. Its formula may be any text, as in Excel.
    pub fn add(&mut self, mut query: MashupQuery) {
        query.formula = query.formula.trim().to_owned();
        self.add_item(&query.name);
        self.queries.push(query);
        self.kept.push(Vec::new());
    }

    pub fn remove(&mut self, at: usize) {
        let query = self.queries.remove(at);
        self.kept.remove(at);
        self.items(|path| if owns(path, &query.name) { None } else { Some(path.to_owned()) });
    }

    pub fn set_formula(&mut self, at: usize, formula: &str) {
        self.queries[at].formula = formula.trim().to_owned();
    }

    /// Renames a query, also where the formulas of the others read it.
    pub fn rename(&mut self, at: usize, name: &str) {
        let was = std::mem::replace(&mut self.queries[at].name, name.to_owned());
        if was == name {
            return;
        }
        for query in &mut self.queries {
            for (place, read) in language::names_read(&query.formula).unwrap_or_default().into_iter().rev() {
                if read == was {
                    query.formula.replace_range(place, &identifier(name));
                }
            }
        }
        let (from, to) = (item_path(&was), item_path(name));
        self.items(|path| Some(if owns(path, &was) { format!("{to}{}", &path[from.len()..]) } else { path.to_owned() }));
        // What Excel notes of a renamed query, on its own item.
        const RENAMED: &str = "<Entry Type=\"NameUpdatedAfterFill\"";
        let place = format!("<ItemPath>{}</ItemPath>", escaped(&to));
        if let Some(start) = self.metadata.find(&place) {
            let end = self.metadata[start..].find("</Item>").map_or(self.metadata.len(), |end| start + end);
            let item = &self.metadata[start..end];
            if let Some(entries) = item.find("</StableEntries>").filter(|_| !item.contains(RENAMED)) {
                self.metadata.insert_str(start + entries, &format!("{RENAMED} Value=\"l1\" />"));
            }
        }
    }

    /// Whether sources are combined without asking for their privacy levels.
    pub fn combines_freely(&self) -> bool {
        self.permissions.windows(WALL_DOWN.len()).any(|part| part == WALL_DOWN.as_bytes())
    }

    pub fn combine_freely(&mut self, on: bool) {
        let (from, to) = if on { (WALL_UP, WALL_DOWN) } else { (WALL_DOWN, WALL_UP) };
        self.permissions = String::from_utf8_lossy(&self.permissions).replace(from, to).into_bytes();
    }

    fn add_item(&mut self, name: &str) {
        // Excel shows no query whose item says nothing of it. This one is a connection only, as `Queries.Add` makes it.
        let number = |salt: &str| crc32(format!("{salt}{}{name}", self.metadata).as_bytes());
        let (a, b, c, d) = (number("a"), number("b"), number("c"), number("d"));
        let id = format!("{a:08x}-{:04x}-4{:03x}-8{:03x}-{c:08x}{:04x}", b >> 16, b & 0xfff, d >> 20, d & 0xffff);
        let item = format!(
            "<Item><ItemLocation><ItemType>Formula</ItemType><ItemPath>{}</ItemPath></ItemLocation><StableEntries>\
             <Entry Type=\"IsPrivate\" Value=\"l0\" /><Entry Type=\"FillEnabled\" Value=\"l0\" />\
             <Entry Type=\"FillObjectType\" Value=\"sConnectionOnly\" /><Entry Type=\"FillToDataModelEnabled\" Value=\"l0\" />\
             <Entry Type=\"QueryID\" Value=\"s{id}\" /></StableEntries></Item>",
            escaped(&item_path(name))
        );
        if let Some(at) = self.metadata.rfind("</Items>") {
            self.metadata.insert_str(at, &item);
        }
    }

    /// Gives each item of the metadata the path that `path` makes of its own, or drops it.
    fn items(&mut self, path: impl Fn(&str) -> Option<String>) {
        let (mut out, mut rest) = (String::new(), self.metadata.as_str());
        while let Some(start) = rest.find("<Item>") {
            let Some(end) = rest[start..].find("</Item>").map(|at| start + at + "</Item>".len()) else { break };
            out.push_str(&rest[..start]);
            let item = &rest[start..end];
            let place = item.find("<ItemPath>").map(|at| at + "<ItemPath>".len())
                .and_then(|from| Some((from, from + item[from..].find("</ItemPath>")?)));
            match place {
                Some((from, to)) => {
                    let own = item[from..to].replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
                    if let Some(new) = path(&own) {
                        out.push_str(&item[..from]);
                        out.push_str(&if new == own { item[from..to].to_owned() } else { escaped(&new) });
                        out.push_str(&item[to..]);
                    }
                }
                None => out.push_str(item),
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        self.metadata = out;
    }

    /// The text of the queries.
    fn section(&self) -> String {
        let mut section = String::from("section Section1;\r\n");
        for (query, kept) in self.queries.iter().zip(&self.kept) {
            let mut attributes = kept.clone();
            if !query.description.is_empty() {
                attributes.push(format!("Description = {}", quoted(&query.description)));
            }
            section.push_str("\r\n");
            if !attributes.is_empty() {
                section.push_str(&format!("[ {} ]\r\n", attributes.join(", ")));
            }
            section.push_str(&format!("shared {} = {};\r\n", identifier(&query.name), held_as(&query.formula)));
        }
        section
    }

    /// The item's document. What the person's Excel had sealed for the package it held before no longer fits, so the
    /// seal is the empty one, with which Excel takes its own privacy settings for the workbook.
    pub fn write(&self) -> Vec<u8> {
        let mut parts = self.parts.clone();
        for (name, content) in &mut parts {
            if name == SECTION {
                *content = self.section().into_bytes();
            }
        }
        let mut facts = 0u32.to_le_bytes().to_vec();
        field(&mut facts, &[b"\xef\xbb\xbf", self.metadata.as_bytes()].concat());
        field(&mut facts, &self.content);
        let mut bytes = 0u32.to_le_bytes().to_vec();
        field(&mut bytes, &stored(&parts));
        field(&mut bytes, &self.permissions);
        field(&mut bytes, &facts);
        field(&mut bytes, &[0]);
        let root: String = self.root.iter().map(|(name, value)| format!(" {name}=\"{}\"", escaped(value))).collect();
        format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><DataMashup{root} xmlns=\"{MASHUP}\">{}</DataMashup>", encode(&bytes)).into_bytes()
    }
}

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn number(&mut self) -> Option<u32> {
        let (number, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*number))
    }

    fn field(&mut self) -> Option<&'a [u8]> {
        let size = self.number()? as usize;
        let (field, rest) = self.0.split_at_checked(size)?;
        self.0 = rest;
        Some(field)
    }
}

fn field(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
}

/// A package of `parts`, not compressed.
fn stored(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, content) in parts {
        let at = out.len() as u32;
        // Version 2.0, UTF-8 names, stored, 1 January 1980.
        let mut facts = Vec::new();
        for number in [20u16, 0x0800, 0, 0, 0x0021] {
            facts.extend(number.to_le_bytes());
        }
        for number in [crc32(content), content.len() as u32, content.len() as u32, name.len() as u32] {
            facts.extend(number.to_le_bytes());
        }
        out.extend(b"PK\x03\x04");
        out.extend(&facts);
        out.extend(name.as_bytes());
        out.extend(content);
        directory.extend(b"PK\x01\x02\x14\x00");
        directory.extend(&facts);
        directory.extend([0; 10]);
        directory.extend(at.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let (start, count) = (out.len() as u32, (parts.len() as u16).to_le_bytes());
    out.extend(&directory);
    out.extend(b"PK\x05\x06\x00\x00\x00\x00");
    out.extend([count, count].concat());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// Where the statements of `text` end (its semicolons outside texts and comments), and how many brackets stay open;
/// `None` where a text or comment does not end.
fn pieces(text: &str) -> Option<(Vec<usize>, i32)> {
    let bytes = text.as_bytes();
    let (mut at, mut ends, mut depth) = (0, Vec::new(), 0);
    while at < bytes.len() {
        match bytes[at] {
            b'"' => loop {
                at += 1;
                match bytes.get(at)? {
                    b'"' if bytes.get(at + 1) == Some(&b'"') => at += 1,
                    b'"' => break,
                    _ => {}
                }
            },
            b'/' if bytes.get(at + 1) == Some(&b'/') => at = text[at..].find(['\r', '\n']).map_or(bytes.len(), |end| at + end),
            b'/' if bytes.get(at + 1) == Some(&b'*') => at += 3 + text[at + 2..].find("*/")?,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b';' => ends.push(at),
            _ => {}
        }
        at += 1;
    }
    Some((ends, depth))
}

/// The text after white space and comments.
fn start(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        if text.starts_with("//") {
            text = text.find(['\r', '\n']).map_or("", |end| &text[end..]);
        } else if let Some(rest) = text.strip_prefix("/*") {
            text = rest.find("*/").map_or("", |end| &rest[end + 2..]);
        } else {
            return text;
        }
    }
}

/// A quoted text at the start of `text`, and what follows it.
fn unquoted(text: &str) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut rest = text.strip_prefix('"')?;
    loop {
        let end = rest.find('"')?;
        value.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix('"') {
            Some(more) => {
                value.push('"');
                rest = more;
            }
            None => return Some((unescape(&value), rest)),
        }
    }
}

/// `#(cr)`, `#(lf)`, `#(tab)`, `#(#)` and character numbers, several of them in one pair of brackets.
fn unescape(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find("#(") {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find(')') else { break };
        for name in rest[at + 2..at + end].split(',') {
            match name.trim() {
                "cr" => out.push('\r'),
                "lf" => out.push('\n'),
                "tab" => out.push('\t'),
                "#" => out.push('#'),
                number => out.extend(u32::from_str_radix(number, 16).ok().and_then(char::from_u32)),
            }
        }
        rest = &rest[at + end + 1..];
    }
    out + rest
}

fn quoted(text: &str) -> String {
    let text = text.replace("#(", "#(#)(").replace('"', "\"\"").replace("\r\n", "#(cr,lf)");
    format!("\"{}\"", text.replace('\r', "#(cr)").replace('\n', "#(lf)").replace('\t', "#(tab)"))
}

/// How the section holds a formula: one that Excel could not read as a text, or it would read none of them.
fn held_as(formula: &str) -> String {
    if language::names_read(formula).is_none() {
        format!("#!{}", quoted(formula))
    } else if pieces(&format!("{formula};")).is_some_and(|(ends, _)| ends.is_empty()) {
        // The last line is a comment, which the semicolon must not become part of.
        format!("{formula}\r\n")
    } else {
        formula.to_owned()
    }
}

fn identifier(name: &str) -> String {
    if language::is_plain(name) { name.to_owned() } else { format!("#{}", quoted(name)) }
}

type Member = (MashupQuery, Vec<String>);

/// The members of the text of a section.
fn members(section: &str) -> Result<Vec<Member>, String> {
    let (ends, _) = pieces(section).ok_or("a query's text does not end")?;
    let mut out = Vec::new();
    let mut from = 0;
    for (index, end) in ends.into_iter().enumerate() {
        let text = start(&section[from..end]);
        from = end + 1;
        if index == 0 {
            continue;
        }
        out.push(member(text).ok_or("a query is not written as Excel writes it")?);
    }
    Ok(out)
}

fn member(text: &str) -> Option<Member> {
    let (mut query, mut kept, mut text) = (MashupQuery::default(), Vec::new(), text);
    if text.starts_with('[') {
        // The attributes: a record with one line of names and values.
        let end = closing(text)?;
        for attribute in split(&text[1..end])? {
            match attribute.split_once('=') {
                Some((name, value)) if name.trim() == "Description" && start(value).starts_with('"') => query.description = unquoted(start(value))?.0,
                _ => kept.push(attribute.trim().to_owned()),
            }
        }
        kept.retain(|attribute| !attribute.is_empty());
        text = start(&text[end + 1..]);
    }
    if let Some(rest) = text.strip_prefix("shared").filter(|rest| rest.starts_with([' ', '\t', '\r', '\n', '/'])) {
        text = start(rest);
    }
    let rest = match text.strip_prefix('#') {
        Some(rest) if rest.starts_with('"') => {
            let (name, rest) = unquoted(rest)?;
            query.name = name;
            rest
        }
        _ => {
            let end = text.find(|c: char| c == '=' || c.is_whitespace())?;
            query.name = text[..end].to_owned();
            &text[end..]
        }
    };
    let formula = start(rest).strip_prefix('=')?.trim();
    query.formula = match formula.strip_prefix("#!").and_then(unquoted) {
        Some((text, "")) => text,
        _ => formula.to_owned(),
    };
    Some((query, kept))
}

/// Where the bracket that `text` begins with closes.
fn closing(text: &str) -> Option<usize> {
    text.char_indices().filter(|(_, c)| *c == ']').map(|(at, _)| at).find(|at| pieces(&text[..=*at]).is_some_and(|(_, depth)| depth == 0))
}

/// The attributes between their commas.
fn split(text: &str) -> Option<Vec<&str>> {
    let (mut out, mut from) = (Vec::new(), 0);
    for (at, _) in text.match_indices(',') {
        if pieces(&text[from..at]).is_some_and(|(_, depth)| depth == 0) {
            out.push(&text[from..at]);
            from = at + 1;
        }
    }
    pieces(&text[from..])?;
    out.push(&text[from..]);
    Some(out)
}

/// The path of a query in the metadata.
fn item_path(name: &str) -> String {
    let mut out = String::from("Section1/");
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Whether `path` is that of the query or of one of its steps.
fn owns(path: &str, name: &str) -> bool {
    path.strip_prefix(&item_path(name)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let number = group.iter().fold(0u32, |number, byte| number << 8 | u32::from(*byte)) << (8 * (3 - group.len()));
        for place in 0..4 {
            let letter = LETTERS[(number >> (18 - 6 * place)) as usize & 63];
            out.push(if place <= group.len() { char::from(letter) } else { '=' });
        }
    }
    out
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        if byte == b'=' {
            break;
        }
        held = held << 6 | LETTERS.iter().position(|letter| *letter == byte)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(name: &str, formula: &str, description: &str) -> MashupQuery {
        MashupQuery { name: name.into(), formula: formula.into(), description: description.into() }
    }

    #[test]
    fn what_is_written_is_read() {
        let mut held = Mashup::default();
        held.add(query("Plain", "let\r\n    Source = 1 // a comment; with one\r\nin\r\n    Source", ""));
        held.add(query("Two words & more", "\"a;b \"\"c\"\"\" & #\"Plain\" /* ; */", "Says \"this\", and\r\n#(that)"));
        let mut read = Mashup::read(&held.write()).unwrap();
        assert_eq!(read, held);
        let wide = String::from_utf8(held.write()).unwrap().replace("utf-8", "utf-16");
        let wide: Vec<u8> = std::iter::once(0xfeff).chain(wide.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        assert!(Mashup::holds(&wide) && Mashup::read(&wide).unwrap() == held);
        assert!(read.metadata.contains("<ItemPath>Section1/Two%20words%20%26%20more</ItemPath>"), "{}", read.metadata);
        read.rename(1, "Other");
        read.remove(0);
        let read = Mashup::read(&read.write()).unwrap();
        assert_eq!(read.queries, [query("Other", &held.queries[1].formula, &held.queries[1].description)]);
        assert_eq!(read.metadata.matches("<Item>").count(), 2);
        assert!(read.metadata.contains("<ItemPath>Section1/Other</ItemPath>"));
    }

    #[test]
    fn the_text_as_excel_writes_it() {
        let read = members("section Section1;\r\n\r\n[ Description = \"Sales\", Other = [A = 1, B = 2] ]\r\nshared Query1 = let\r\n    Source = 1+1\r\nin\r\n    Source;\r\n\r\nshared #\"In 2\" = Query1 + 1;").unwrap();
        assert_eq!(read[0], (query("Query1", "let\r\n    Source = 1+1\r\nin\r\n    Source", "Sales"), vec!["Other = [A = 1, B = 2]".to_owned()]));
        assert_eq!(read[1].0, query("In 2", "Query1 + 1", ""));
    }

    #[test]
    fn a_formula_that_cannot_be_read_is_held_as_a_text() {
        let mut held = Mashup::default();
        for (name, formula) in [("Open", "(2"), ("Empty", ""), ("Semi", "1; shared Other = \"2\""), (" C ", " 2 "), ("plain", "Open + #\"Empty\""), ("Said", "1 // one")] {
            held.add(query(name, formula, ""));
        }
        let read = Mashup::read(&held.write()).unwrap();
        assert_eq!(read, held);
        let section = read.section();
        for line in ["shared Open = #!\"(2\";", "shared Empty = #!\"\";", "shared Semi = #!\"1; shared Other = \"\"2\"\"\";", "shared #\" C \" = 2;"] {
            assert!(section.contains(line), "{section}");
        }
        held.rename(0, "Two words");
        held.rename(1, "Plain");
        assert_eq!(held.queries[4].formula, "#\"Two words\" + Plain");
        assert_eq!(held.metadata.matches("NameUpdatedAfterFill").count(), 2);
    }
}
