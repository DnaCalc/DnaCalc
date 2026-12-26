//! The styles part: the inverse of [`crate::xlsb::styles`].

use super::super::styles::{self as reader, BORDER_STYLES, HORIZONTAL, PATTERNS, VERTICAL};
use super::super::write::{Span, spans};
use super::{Body, Node, Written};

/// One list of the part: its element, its Begin record (End is the next number) and its items' record.
struct List {
    name: &'static str,
    begin: u16,
    item: u16,
    write: fn(&Node) -> Written<Body>,
}

/// The lists in the part's order.
const LISTS: [List; 8] = [
    List { name: "numFmts", begin: 615, item: 44, write: number_format },
    List { name: "fonts", begin: 611, item: 43, write: |node| font(node, "name") },
    List { name: "fills", begin: 603, item: 45, write: fill },
    List { name: "borders", begin: 613, item: 46, write: border },
    List { name: "cellStyleXfs", begin: 626, item: 47, write: |node| xf(node, true) },
    List { name: "cellXfs", begin: 617, item: 47, write: |node| xf(node, false) },
    List { name: "cellStyles", begin: 619, item: 48, write: style },
    List { name: "dxfs", begin: 505, item: 507, write: dxf },
];
const BRT_BEGIN_STYLE_SHEET: u16 = 278;

/// The fonts that the texts of cells (`<rPr>` in an `<is>`) name in the new worksheets and the styles `new` lacks.
pub(super) fn fonts_of_texts<'a>(new: &[u8], sheets: impl Iterator<Item = &'a [u8]>) -> Written<Vec<Node>> {
    let mut held = Vec::new();
    let mut added = Vec::new();
    for sheet in sheets.filter(|sheet| sheet.windows(4).any(|part| part == b"rPr>")) {
        if held.is_empty() {
            held = Node::document(new)?.child("fonts").map(|fonts| fonts.children.clone()).unwrap_or_default();
            held.iter_mut().for_each(|font| *font = tidy(std::mem::take(font)));
        }
        let sheet = Node::document(sheet)?;
        let cells = sheet.child("sheetData").into_iter().flat_map(|data| &data.children).flat_map(|row| &row.children);
        for run in cells.filter_map(|cell| cell.child("is")).flat_map(|text| &text.children) {
            let Some(look) = run.child("rPr") else { continue };
            let font = font_of_text(look);
            if !held.contains(&font) {
                held.push(font.clone());
                added.push(font);
            }
        }
    }
    Ok(added)
}

/// The font of a stretch of a text, as the styles name it.
fn font_of_text(look: &Node) -> Node {
    let mut font = look.clone();
    font.name = "font".into();
    for child in font.children.iter_mut().filter(|child| child.name == "rFont") {
        child.name = "name".into();
    }
    tidy(font)
}

/// The place of the font of a stretch of a text among `fonts`.
pub(super) fn text_font(fonts: &[Node], look: &Node) -> Option<u16> {
    let font = font_of_text(look);
    fonts.iter().position(|held| *held == font).and_then(|place| place.try_into().ok())
}

/// The fonts of the styles, to find those of texts in.
pub(super) fn font_nodes(styles: &Node) -> Vec<Node> {
    styles.child("fonts").map(|fonts| fonts.children.iter().cloned().map(tidy).collect()).unwrap_or_default()
}

/// The styles `new` with the fonts `added` after their own.
pub(super) fn with_fonts(new: &[u8], added: &[Node]) -> Written<Node> {
    let mut new = Node::document(new)?;
    if !added.is_empty() {
        new.children.iter_mut().find(|child| child.name == "fonts").ok_or("styles without fonts")?.children.extend_from_slice(added);
    }
    Ok(new)
}

pub(super) fn rewrite(part: &[u8], old: &[u8], new: Node) -> Written<Vec<u8>> {
    let old = Node::document(old)?;
    let spans = spans(part)?;
    let other = |node: &Node| -> Vec<Node> {
        node.children.iter().filter(|child| LISTS.iter().all(|list| list.name != child.name)).cloned().collect()
    };
    if other(&old) != other(&new) {
        return Err("a change beside the lists of formats".to_owned());
    }
    let at = |kind: u16| spans.iter().position(|span| span.kind == kind);
    let mut out = Vec::with_capacity(part.len() + 256);
    // How far the part is copied, and where a list that it does not have goes.
    let mut copied = 0;
    let mut place = at(BRT_BEGIN_STYLE_SHEET).map(|at| spans[at].end).ok_or("no BrtBeginStyleSheet")?;
    for list in &LISTS {
        let items = |node: &Node| node.child(list.name).map(|list| list.children.clone()).unwrap_or_default();
        let (before, after) = (items(&old), items(&new));
        let held = match (at(list.begin), at(list.begin + 1)) {
            (Some(begin), Some(end)) if begin < end => Some((begin, end)),
            (None, None) => None,
            _ => return Err(format!("{} without its end", list.name)),
        };
        if before != after {
            let (from, to) = held.map_or((place, place), |(begin, end)| (spans[begin].start, spans[end].end));
            out.extend_from_slice(&part[copied..from]);
            copied = to;
            write_list(&mut out, part, held.map_or(&[][..], |(begin, end)| &spans[begin + 1..end]), list, &before, &after)?;
        }
        if let Some((_, end)) = held {
            place = spans[end].end;
        }
    }
    out.extend_from_slice(&part[copied..]);
    let again = reader::convert("styles", &out).map_err(|error| error.to_string())?;
    match tidy(Node::document(&again)?).difference(&tidy(new)) {
        Some(difference) => Err(difference),
        None => Ok(out),
    }
}

fn write_list(
    out: &mut Vec<u8>,
    part: &[u8],
    held: &[Span],
    list: &List,
    before: &[Node],
    after: &[Node],
) -> Written<()> {
    // The records of each item with what leads into it (a cell style's identity in an alternate-content block), and
    // what follows the last one.
    let mut records = Vec::new();
    let mut from = held.first().map_or(0, |span| span.start);
    for span in held.iter().filter(|span| span.kind == list.item) {
        records.push((from, span.start, span.end));
        from = span.end;
    }
    if records.len() != before.len() {
        return Err(format!("{} items for {} records of {}", before.len(), records.len(), list.name));
    }
    let count = u32::try_from(after.len()).map_err(|_| format!("too many {}", list.name))?;
    out.extend(Body::default().u32(count).record(list.begin));
    for (index, item) in after.iter().enumerate() {
        match records.get(index) {
            Some(&(lead, _, end)) if before[index] == *item => out.extend_from_slice(&part[lead..end]),
            held => {
                if let Some(&(lead, start, _)) = held {
                    out.extend_from_slice(&part[lead..start]);
                }
                out.extend((list.write)(item)?.record(list.item));
            }
        }
    }
    out.extend_from_slice(&part[from..held.last().map_or(from, |span| span.end)]);
    out.extend(Body::default().record(list.begin + 1));
    Ok(())
}

/// The styles as the conversion says them: without what stands for a default, and with numbers as the records keep them.
fn tidy(mut node: Node) -> Node {
    let list = LISTS.iter().any(|list| list.name == node.name);
    if list {
        node.attributes.remove("count");
    }
    match node.name.as_str() {
        "styleSheet" => node.children.retain(|child| !(child.children.is_empty() && LISTS.iter().any(|list| list.name == child.name))),
        "cellStyleXfs" | "cellXfs" => {
            let absent = if node.name == "cellXfs" { "0" } else { "1" };
            for xf in &mut node.children {
                xf.attributes.retain(|name, value| {
                    !(name.starts_with("apply") && value == absent || matches!(name.as_str(), "quotePrefix" | "pivotButton") && value == "0")
                });
            }
        }
        // A cell's border has every side; one of a differential format says only what it changes.
        "borders" => {
            for border in &mut node.children {
                border.children.retain(|side| !(side.children.is_empty() && side.get("style").is_none_or(|style| style == "none")));
            }
        }
        _ => {}
    }
    super::tidy_look(&mut node);
    node.children = node.children.into_iter().map(tidy).collect();
    let empty = |child: &Node| child.children.is_empty() && child.attributes.is_empty();
    match node.name.as_str() {
        "xf" | "dxf" => node.children.retain(|child| !(empty(child) && matches!(child.name.as_str(), "alignment" | "protection"))),
        "patternFill" => node.children.retain(|child| {
            !(child.name == "fgColor" && child.get("indexed") == Some("64")
                || child.name == "bgColor" && child.get("indexed") == Some("65"))
        }),
        _ => {}
    }
    node
}

/// An automatic color.
const AUTOMATIC: [u8; 8] = [1, 0, 0, 0, 0, 0, 0, 0];

/// A BrtColor (2.4.337) of a color element. The color a theme or a palette gives is left to the reader (fValidRGB 0).
pub(super) fn color(node: Option<&Node>) -> Written<[u8; 8]> {
    let Some(node) = node else { return Ok(AUTOMATIC) };
    let mut out = [0u8; 8];
    if let Some(index) = node.number::<u8>("theme")? {
        (out[0], out[1]) = (3 << 1, index);
    } else if let Some(rgb) = node.get("rgb") {
        let value = u32::from_str_radix(rgb, 16).map_err(|_| format!("the color {rgb}"))?;
        let [alpha, red, green, blue] = value.to_be_bytes();
        let alpha = if rgb.len() == 6 { 0xFF } else { alpha };
        out = [2 << 1 | 1, 0xFF, 0, 0, red, green, blue, alpha];
    } else if let Some(index) = node.number::<u8>("indexed")? {
        (out[0], out[1]) = (1 << 1, index);
    } else {
        out = AUTOMATIC;
    }
    if let Some(tint) = node.number::<f64>("tint")? {
        out[2..4].copy_from_slice(&((tint.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    Ok(out)
}

fn number_format(node: &Node) -> Written<Body> {
    node.only(&["numFmtId", "formatCode"], &[])?;
    let mut out = Body::default();
    out.u16(node.number("numFmtId")?.ok_or("a number format without a number")?);
    out.wide(node.get("formatCode").unwrap_or_default());
    Ok(out)
}

const FONT: [&str; 14] = [
    "b", "i", "strike", "condense", "extend", "outline", "shadow", "u", "vertAlign", "sz", "color", "family", "charset",
    "scheme",
];
const UNDERLINES: [(&str, u16); 5] =
    [("none", 0), ("single", 1), ("double", 2), ("singleAccounting", 0x21), ("doubleAccounting", 0x22)];
const SCRIPTS: [&str; 3] = ["baseline", "superscript", "subscript"];
const SCHEMES: [&str; 3] = ["none", "major", "minor"];

fn underline(node: &Node) -> Written<u16> {
    let name = node.get("val").unwrap_or("single");
    UNDERLINES.iter().find(|held| held.0 == name).map(|held| held.1).ok_or_else(|| format!("the underline {name}"))
}

/// The font size in twips.
fn twips(node: &Node) -> Written<u32> {
    let points = node.number::<f64>("val")?.ok_or("a font size without a value")?;
    Ok((points * 20.0).round().clamp(20.0, 8191.0) as u32)
}

/// A BrtFont (2.4.690); `name` is the element that names the font (a rich text run's is `rFont`).
fn font(node: &Node, name: &str) -> Written<Body> {
    let mut held: Vec<&str> = FONT.to_vec();
    held.push(name);
    node.only(&[], &held)?;
    let on = |name: &str| node.child(name).is_some_and(|child| child.flag("val", true));
    let number = |name: &str| node.child(name).map_or(Ok(None), |child| child.number::<u8>("val"));
    let flags = [("i", 0x02), ("strike", 0x08), ("outline", 0x10), ("shadow", 0x20), ("condense", 0x40), ("extend", 0x80)]
        .iter()
        .filter(|(name, _)| on(name))
        .fold(0u16, |flags, (_, bit)| flags | bit);
    let mut out = Body::default();
    out.u16(node.child("sz").map_or(Ok(220), twips)? as u16);
    out.u16(flags);
    out.u16(if on("b") { 700 } else { 400 });
    out.u16(node.child("vertAlign").map_or(Ok(None), |child| child.one_of("val", &SCRIPTS))?.unwrap_or(0) as u16);
    out.u8(node.child("u").map_or(Ok(0), underline)? as u8);
    out.u8(number("family")?.unwrap_or(0));
    out.u8(number("charset")?.unwrap_or(0));
    out.u8(0);
    out.0.extend(color(node.child("color"))?);
    out.u8(node.child("scheme").map_or(Ok(None), |child| child.one_of("val", &SCHEMES))?.unwrap_or(0) as u8);
    out.wide(node.child(name).and_then(|child| child.get("val")).unwrap_or_default());
    Ok(out)
}

/// The colors of a pattern that names none: the system's window text and window.
const FOREGROUND: [u8; 8] = [3, 64, 0, 0, 0, 0, 0, 0xFF];
const BACKGROUND: [u8; 8] = [3, 65, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];

fn fill(node: &Node) -> Written<Body> {
    node.only(&[], &["patternFill", "gradientFill"])?;
    let mut out = Body::default();
    if let Some(gradient) = node.child("gradientFill") {
        gradient.only(&["type", "degree", "left", "right", "top", "bottom"], &["stop"])?;
        out.u32(0x28);
        out.0.extend(FOREGROUND);
        out.0.extend(BACKGROUND);
        out.u32(gradient.one_of("type", &["linear", "path"])?.unwrap_or(0) as u32);
        for name in ["degree", "left", "right", "top", "bottom"] {
            out.f64(gradient.number(name)?.unwrap_or(0.0));
        }
        out.u32(gradient.children.len() as u32);
        for stop in &gradient.children {
            out.0.extend(color(stop.child("color"))?);
            out.f64(stop.number("position")?.unwrap_or(0.0));
        }
        return Ok(out);
    }
    let pattern = node.child("patternFill").ok_or("a fill of no kind")?;
    pattern.only(&["patternType"], &["fgColor", "bgColor"])?;
    let or = |name: &str, absent: [u8; 8]| pattern.child(name).map_or(Ok(absent), |node| color(Some(node)));
    out.u32(pattern.one_of("patternType", &PATTERNS)?.unwrap_or(0) as u32);
    out.0.extend(or("fgColor", FOREGROUND)?);
    out.0.extend(or("bgColor", BACKGROUND)?);
    out.u32(0);
    out.0.extend([0; 44]);
    Ok(out)
}

fn border(node: &Node) -> Written<Body> {
    node.only(&["diagonalUp", "diagonalDown", "outline"], &["left", "right", "top", "bottom", "diagonal"])?;
    let mut out = Body::default();
    out.u8(u8::from(node.flag("diagonalDown", false)) | u8::from(node.flag("diagonalUp", false)) << 1);
    for name in ["top", "bottom", "left", "right", "diagonal"] {
        let side = node.child(name);
        let style = side.map_or(Ok(None), |side| side.one_of("style", &BORDER_STYLES))?.unwrap_or(0);
        out.u8(style as u8).u8(0);
        out.0.extend(if style == 0 { AUTOMATIC } else { color(side.and_then(|side| side.child("color")))? });
    }
    Ok(out)
}

const APPLIED: [&str; 6] =
    ["applyNumberFormat", "applyFont", "applyAlignment", "applyBorder", "applyFill", "applyProtection"];

fn xf(node: &Node, style: bool) -> Written<Body> {
    let mut known = vec!["numFmtId", "fontId", "fillId", "borderId", "xfId", "quotePrefix", "pivotButton"];
    known.extend(APPLIED);
    node.only(&known, &["alignment", "protection"])?;
    let empty = Node::default();
    let alignment = node.child("alignment").unwrap_or(&empty);
    let known = [
        "horizontal", "vertical", "textRotation", "wrapText", "indent", "justifyLastLine", "shrinkToFit", "readingOrder",
    ];
    alignment.only(&known, &[])?;
    let protection = node.child("protection").unwrap_or(&empty);
    protection.only(&["locked", "hidden"], &[])?;
    let mut out = Body::default();
    out.u16(if style { u16::MAX } else { node.number("xfId")?.unwrap_or(0) });
    for name in ["numFmtId", "fontId", "fillId", "borderId"] {
        out.u16(node.number(name)?.unwrap_or(0));
    }
    out.u8(alignment.number("textRotation")?.unwrap_or(0));
    out.u8(alignment.number("indent")?.unwrap_or(0));
    let mut look = alignment.one_of("horizontal", &HORIZONTAL)?.unwrap_or(0) as u16;
    look |= (alignment.one_of("vertical", &VERTICAL)?.unwrap_or(2) as u16) << 3;
    look |= (alignment.number::<u16>("readingOrder")?.unwrap_or(0) & 3) << 10;
    for (set, bit) in [
        (alignment.flag("wrapText", false), 6),
        (alignment.flag("justifyLastLine", false), 7),
        (alignment.flag("shrinkToFit", false), 8),
        (protection.flag("locked", true), 12),
        (protection.flag("hidden", false), 13),
        (node.flag("pivotButton", false), 14),
        (node.flag("quotePrefix", false), 15),
    ] {
        look |= u16::from(set) << bit;
    }
    out.u16(look);
    // A cell's bit says that the property is its own, a style's that the style leaves it alone.
    let applied = APPLIED.iter().enumerate().filter(|(_, name)| node.flag(name, style) != style);
    out.u16(applied.fold(0, |bits, (bit, _)| bits | 1 << bit));
    Ok(out)
}

fn style(node: &Node) -> Written<Body> {
    node.only(&["name", "xfId", "builtinId", "iLevel", "hidden", "customBuiltin", "xr:uid"], &[])?;
    let builtin = node.number::<u8>("builtinId")?;
    let flags = u16::from(builtin.is_some())
        | u16::from(node.flag("hidden", false)) << 1
        | u16::from(node.flag("customBuiltin", false)) << 2;
    let mut out = Body::default();
    out.u32(node.number("xfId")?.unwrap_or(0));
    out.u16(flags);
    out.u8(builtin.unwrap_or(0));
    out.u8(node.number("iLevel")?.unwrap_or(if builtin.is_some() { 0 } else { 0xFF }));
    out.wide(node.get("name").unwrap_or_default());
    Ok(out)
}

/// The properties of a differential format (XFProps, 2.5.164).
#[derive(Default)]
struct Properties {
    count: u16,
    bytes: Vec<u8>,
}

impl Properties {
    fn put(&mut self, kind: u16, data: &[u8]) {
        self.count += 1;
        self.bytes.extend(kind.to_le_bytes());
        self.bytes.extend((data.len() as u16 + 4).to_le_bytes());
        self.bytes.extend(data);
    }

    fn text(&mut self, kind: u16, text: &str) {
        let units = super::units(text);
        let mut data = (units.len() as u16).to_le_bytes().to_vec();
        data.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        self.put(kind, &data);
    }
}

/// A BrtDXF (2.4.359), its properties in the order of their numbers.
fn dxf(node: &Node) -> Written<Body> {
    node.only(&[], &["font", "numFmt", "fill", "alignment", "border", "protection"])?;
    let empty = Node::default();
    let of = |name: &str| node.child(name).unwrap_or(&empty);
    let mut p = Properties::default();
    of("fill").only(&[], &["patternFill"])?;
    if let Some(pattern) = of("fill").child("patternFill") {
        pattern.only(&["patternType"], &["fgColor", "bgColor"])?;
        if let Some(kind) = pattern.one_of("patternType", &PATTERNS)? {
            p.put(0x00, &[kind as u8]);
        }
        for (kind, name) in [(0x01, "fgColor"), (0x02, "bgColor")] {
            if let Some(node) = pattern.child(name) {
                p.put(kind, &color(Some(node))?);
            }
        }
    }
    let font = of("font");
    let mut known = FONT.to_vec();
    known.push("name");
    font.only(&[], &known)?;
    if let Some(node) = font.child("color") {
        p.put(0x05, &color(Some(node))?);
    }
    let border = of("border");
    let sides = ["top", "bottom", "left", "right", "diagonal", "vertical", "horizontal"];
    border.only(&["diagonalUp", "diagonalDown"], &sides)?;
    for (kind, name) in (0x06..).zip(sides) {
        if let Some(side) = border.child(name) {
            let mut data = color(side.child("color"))?.to_vec();
            data.extend((side.one_of("style", &BORDER_STYLES)?.unwrap_or(0) as u16).to_le_bytes());
            p.put(kind, &data);
        }
    }
    let flag = |node: &Node, name: &str| node.get(name).map(|_| u8::from(node.flag(name, false)));
    for (kind, name) in [(0x0D, "diagonalUp"), (0x0E, "diagonalDown")] {
        if let Some(on) = flag(border, name) {
            p.put(kind, &[on]);
        }
    }
    let alignment = of("alignment");
    let known = [
        "horizontal", "vertical", "textRotation", "wrapText", "indent", "justifyLastLine", "shrinkToFit", "readingOrder",
        "relativeIndent",
    ];
    alignment.only(&known, &[])?;
    if let Some(at) = alignment.one_of("horizontal", &HORIZONTAL)? {
        p.put(0x0F, &[at as u8]);
    }
    if let Some(at) = alignment.one_of("vertical", &VERTICAL)? {
        p.put(0x10, &[at as u8]);
    }
    if let Some(turned) = alignment.number::<u8>("textRotation")? {
        p.put(0x11, &[turned]);
    }
    if let Some(steps) = alignment.number::<u16>("indent")? {
        p.put(0x12, &steps.to_le_bytes());
    }
    if let Some(order) = alignment.number::<u8>("readingOrder")? {
        p.put(0x13, &[order]);
    }
    for (kind, name) in [(0x14, "wrapText"), (0x15, "justifyLastLine"), (0x16, "shrinkToFit")] {
        if let Some(on) = flag(alignment, name) {
            p.put(kind, &[on]);
        }
    }
    let value = |name: &str| font.child(name).and_then(|child| child.get("val"));
    let on = |name: &str| font.child(name).map(|child| child.flag("val", true));
    if let Some(name) = value("name") {
        p.text(0x18, name);
    }
    if let Some(bold) = on("b") {
        p.put(0x19, &(if bold { 700u16 } else { 400 }).to_le_bytes());
    }
    if let Some(node) = font.child("u") {
        p.put(0x1A, &underline(node)?.to_le_bytes());
    }
    if let Some(node) = font.child("vertAlign") {
        p.put(0x1B, &(node.one_of("val", &SCRIPTS)?.unwrap_or(0) as u16).to_le_bytes());
    }
    for (kind, name) in
        [(0x1C, "i"), (0x1D, "strike"), (0x1E, "outline"), (0x1F, "shadow"), (0x20, "condense"), (0x21, "extend")]
    {
        if let Some(on) = on(name) {
            p.put(kind, &[u8::from(on)]);
        }
    }
    for (kind, name) in [(0x22, "charset"), (0x23, "family")] {
        if let Some(value) = font.child(name).map_or(Ok(None), |child| child.number::<u8>("val"))? {
            p.put(kind, &[value]);
        }
    }
    if let Some(node) = font.child("sz") {
        p.put(0x24, &twips(node)?.to_le_bytes());
    }
    if let Some(node) = font.child("scheme") {
        p.put(0x25, &[node.one_of("val", &SCHEMES)?.unwrap_or(0) as u8]);
    }
    if let Some(node) = node.child("numFmt") {
        p.text(0x26, node.get("formatCode").unwrap_or_default());
        p.put(0x29, &node.number::<u16>("numFmtId")?.unwrap_or(0).to_le_bytes());
    }
    if let Some(steps) = alignment.number::<i16>("relativeIndent")? {
        p.put(0x2A, &steps.to_le_bytes());
    }
    for (kind, name) in [(0x2B, "locked"), (0x2C, "hidden")] {
        if let Some(on) = flag(of("protection"), name) {
            p.put(kind, &[on]);
        }
    }
    let mut out = Body::default();
    // fNewBorder, as Excel writes it.
    out.u16(0x8000).u16(0).u16(p.count);
    out.0.extend(p.bytes);
    Ok(out)
}
