//! The objects a drawing part stores, as a session edited them (dc-zjsg.4): moved, resized, turned, flipped, given
//! new text, fill or outline, put in another place of the drawing order, or deleted; and their elements carried
//! into a group a session made or out of a group it took apart. Everything the session did not change stays byte
//! for byte as the file stores it.

use super::super::{SaveRefusal, reader::Reader, shapes};
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::{ChartAnchor, DrawingPoint, ParagraphLook, Shape, ShapeKind, ShapeLine, ShapeTextRun};
use std::collections::{BTreeMap, BTreeSet};

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const CX: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn refuse(detail: &str) -> SaveRefusal {
    SaveRefusal::ChartNotModelled { part: "drawing".into(), detail: detail.into(), owner: "dc-zjsg.4" }
}

/// What the session did to an object the drawing part stores at its top level.
pub(crate) enum StoredEdit<'a> {
    /// Changed in place: the shape as it was and as it is now.
    Changed(&'a Shape, &'a Shape),
    Deleted,
}

/// One place of the drawing order the session leaves: a stored top-level object (by identity) or the `n`th new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Stored(u32),
    New(usize),
}

/// What a save does to a sheet's drawing objects.
pub(crate) struct StoredPlan<'a> {
    pub(crate) edits: BTreeMap<u32, StoredEdit<'a>>,
    /// The objects to write anew, in drawing order (made by the session, or a stored object's element in a new
    /// place: a group the session made, a child of a group it took apart).
    pub(crate) new: Vec<Shape>,
    /// The drawing order when it is not the stored objects in their order followed by the new ones.
    pub(crate) layout: Option<Vec<Slot>>,
    /// The stored objects (at any depth, by identity, as the file stores them) whose elements the new objects carry:
    /// each one not still in place, found once among the new objects. A new object that only reuses a stored
    /// identity is written from the model.
    pub(crate) originals: BTreeMap<u32, &'a Shape>,
    /// Every stored object at any depth, by identity, as the file stores it: what a copy is written from.
    pub(crate) sources: BTreeMap<u32, &'a Shape>,
    /// What the sheet is called in the file that is written.
    pub(crate) sheet_name: Option<String>,
}

impl StoredPlan<'_> {
    pub(crate) fn is_empty(&self) -> bool {
        self.edits.is_empty() && self.new.is_empty() && self.layout.is_none()
    }
}

fn flatten<'a>(shapes: &'a [Shape], out: &mut BTreeMap<u32, &'a Shape>) {
    for shape in shapes {
        out.insert(shape.id, shape);
        flatten(&shape.children, out);
    }
}

/// The plan for the stored objects `original` now that the sheet holds `shapes`: a stored top-level object still
/// at the top level (the same identity and kind) is kept, changed in place if it changed; one no longer there is
/// deleted (its element may live on in a new group or out of its group: `originals`); the rest are new. A stored
/// object changed outside its editable geometry, visibility, name, text, fill and outline is refused, as is any edit of a
/// kept object (ink, SmartArt, OLE object: it stays as stored).
pub(crate) fn plan<'a>(original: &'a [Shape], shapes: &'a [Shape]) -> Result<StoredPlan<'a>, SaveRefusal> {
    // What an add-in's control stands on lives as long as the program.
    let saved = |all: &'a [Shape]| all.iter().filter(|shape| shape.control.is_none());
    let mut originals = BTreeMap::new();
    for shape in saved(original) {
        flatten(std::slice::from_ref(shape), &mut originals);
    }
    let sources = originals.clone();
    let top: BTreeMap<u32, &Shape> = saved(original).map(|s| (s.id, s)).collect();
    let mut edits = BTreeMap::new();
    let mut new = Vec::new();
    let mut order = Vec::new();
    let mut kept_ids = BTreeSet::new();
    for now in saved(shapes) {
        match top.get(&now.id) {
            Some(stored) if stored.kind == now.kind && !kept_ids.contains(&now.id) => {
                kept_ids.insert(now.id);
                order.push(Slot::Stored(now.id));
                if now == *stored {
                    continue;
                }
                // How a control follows its cells is said beside the control: `controls_edit::place_active_x` writes it.
                if stored.kept.as_deref() == Some("ActiveX control")
                    && *now == (Shape { edit_as: now.edit_as.clone(), ..(*stored).clone() })
                {
                    continue;
                }
                if !rewritable(stored, now) || stored.kept.is_some() {
                    return Err(refuse("Editing an imported drawing object outside its place, name, visibility, texts, macro, font, fill, outline, shadow or crop is not modelled"));
                }
                edits.insert(stored.id, StoredEdit::Changed(stored, now));
            }
            // One that a macro made: `controls_new::add` writes it.
            _ if now.kept.as_deref() == Some("ActiveX control") => {}
            _ => {
                order.push(Slot::New(new.len()));
                new.push(now.clone());
            }
        }
    }
    for stored in saved(original) {
        if !kept_ids.contains(&stored.id) {
            // Its element is the worksheet's: `controls_edit::drop_active_x` takes it away.
            if stored.kept.as_deref() == Some("ActiveX control") {
                continue;
            }
            if stored.kept.is_some() {
                return Err(refuse("Removing a kept drawing object is not modelled"));
            }
            edits.insert(stored.id, StoredEdit::Deleted);
        }
    }
    // The order is the plain one when the stored objects keep theirs and every new one comes after them.
    let stored_order: Vec<u32> = saved(original).map(|s| s.id).filter(|id| kept_ids.contains(id)).collect();
    let plain: Vec<Slot> = stored_order.iter().map(|&id| Slot::Stored(id)).chain((0..new.len()).map(Slot::New)).collect();
    let layout = (order != plain).then_some(order);
    let mut found: BTreeMap<u32, usize> = BTreeMap::new();
    fn count(shapes: &[Shape], found: &mut BTreeMap<u32, usize>) {
        for shape in shapes {
            *found.entry(shape.id).or_default() += 1;
            count(&shape.children, found);
        }
    }
    count(&new, &mut found);
    let in_place: BTreeSet<u32> = kept_ids.iter().flat_map(|id| {
        let mut ids = BTreeMap::new();
        if let Some(shape) = top.get(id) {
            flatten(std::slice::from_ref(*shape), &mut ids);
        }
        ids.into_keys()
    }).collect();
    originals.retain(|id, stored| {
        !in_place.contains(id) && found.get(id) == Some(&1) && find_kind(&new, *id) == Some(stored.kind)
    });
    Ok(StoredPlan { edits, new, layout, originals, sources, sheet_name: None })
}

/// Whether `now` differs from the stored `stored` only in what [`object_patches`] writes, and so for the objects of a group.
fn rewritable(stored: &Shape, now: &Shape) -> bool {
    let mut same = now.clone();
    (same.anchor, same.offset, same.extent, same.rotation) = (stored.anchor, stored.offset, stored.extent, stored.rotation);
    if matches!(stored.anchor, ChartAnchor::TwoCell { .. }) {
        same.edit_as = stored.edit_as.clone();
    }
    (same.child_offset, same.child_extent) = (stored.child_offset, stored.child_extent);
    (same.flip_horizontal, same.flip_vertical) = (stored.flip_horizontal, stored.flip_vertical);
    (same.fill, same.line, same.shadow) = (stored.fill.clone(), stored.line.clone(), stored.shadow.clone());
    (same.style, same.effects) = (stored.style.clone(), stored.effects.clone());
    (same.text, same.body) = (stored.text.clone(), stored.body.clone());
    (same.name, same.description, same.title) = (stored.name.clone(), stored.description.clone(), stored.title.clone());
    same.link = stored.link.clone();
    (same.macro_name, same.text_link, same.text_link_now) = (stored.macro_name.clone(), stored.text_link.clone(), stored.text_link_now);
    (same.hidden, same.lock_aspect) = (stored.hidden, stored.lock_aspect);
    (same.prints, same.locked, same.locks_text) = (stored.prints, stored.locked, stored.locks_text);
    // `save/slicers.rs` writes what a slicer shows.
    same.slicer = stored.slicer.clone();
    if let (Some(same), Some(stored)) = (&mut same.media, &stored.media)
        && now.kind == ShapeKind::Picture
    {
        same.crop = stored.crop;
    }
    // The image that fills a shape comes and goes with its fill.
    if now.kind != ShapeKind::Picture {
        (same.media, same.picture) = (stored.media.clone(), stored.picture.clone());
    }
    (same.decorative, same.black_white) = (stored.decorative, stored.black_white.clone());
    // A connector unglued (its shape deleted) or glued anew.
    (same.begin, same.end) = (stored.begin, stored.end);
    // The points of a freeform.
    if stored.custom_geometry.is_some() {
        same.custom_geometry = stored.custom_geometry.clone();
    }
    // An elbow rerouted to another class takes other adjust values with it, and a shape can become another one.
    if matches!(stored.kind, ShapeKind::Connector | ShapeKind::Shape | ShapeKind::TextBox) {
        (same.geometry, same.adjust) = (stored.geometry.clone(), stored.adjust.clone());
    }
    let children = stored.children.len() == now.children.len()
        && stored.children.iter().zip(&now.children).all(|(stored, now)| {
            stored == now || stored.id == now.id && stored.kept.is_none() && rewritable(stored, now)
        });
    same.children.clone_from(&stored.children);
    children && same == *stored
}

fn find_kind(shapes: &[Shape], id: u32) -> Option<ShapeKind> {
    shapes.iter().find_map(|s| if s.id == id { Some(s.kind) } else { find_kind(&s.children, id) })
}

/// One element of the drawing part.
#[derive(Clone, Debug)]
struct El {
    start: usize,
    /// The end of its start tag; equal to `end` for an empty element.
    tag_end: usize,
    end: usize,
    local: String,
    /// Its qualified name as written.
    name: String,
    parent: Option<usize>,
    /// `id` of a `cNvPr`.
    id: Option<u32>,
    /// `r:id` of a `c:chart` or `cx:chart` element.
    chart_rel: Option<String>,
}

impl El {
    fn empty(&self) -> bool {
        self.tag_end >= self.end
    }
    fn prefix(&self) -> &str {
        self.name.rsplit_once(':').map_or("", |(p, _)| p)
    }
    /// The start of its end tag.
    fn close(&self) -> usize {
        if self.empty() { self.end } else { self.end - self.name.len() - 3 }
    }
}

struct Index<'s> {
    source: &'s [u8],
    els: Vec<El>,
}

fn index(xml: &XmlPart) -> Result<Index<'_>, SaveRefusal> {
    let source = xml.bytes();
    let mut reader = Reader::new(xml);
    let mut els: Vec<El> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let qualified = |at: usize| -> String {
        let tail = &source[at + 1..];
        let end = tail.iter().position(|b| matches!(b, b' ' | b'>' | b'/' | b'\t' | b'\r' | b'\n')).unwrap_or(tail.len());
        String::from_utf8_lossy(&tail[..end]).into_owned()
    };
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) => {
                let local = e.name.local.as_str().to_owned();
                let id = (local == "cNvPr").then(|| e.attribute("id").and_then(|v| v.parse().ok())).flatten();
                let chart_rel = (e.name.is(C, "chart") || e.name.is(CX, "chart"))
                    .then(|| {
                        e.attributes
                            .iter()
                            .find(|a| a.name.is(REL, "id"))
                            .map(|a| a.value.as_str().to_owned())
                    })
                    .flatten();
                els.push(El { start: span.0, tag_end: span.1, end: span.1, local, name: qualified(span.0), parent: open.last().copied(), id, chart_rel });
                open.push(els.len() - 1);
            }
            XmlEvent::End(_) => {
                let Some(at) = open.pop() else { break };
                els[at].end = span.1.max(els[at].start).max(els[at].tag_end);
            }
            XmlEvent::Text(_) => {}
        }
    }
    Ok(Index { source, els })
}

impl Index<'_> {
    fn children(&self, of: usize) -> impl Iterator<Item = usize> + '_ {
        (of + 1..self.els.len()).take_while(move |&i| self.els[i].start < self.els[of].end).filter(move |&i| self.els[i].parent == Some(of))
    }
    fn child(&self, of: usize, local: &str) -> Option<usize> {
        self.children(of).find(|&i| self.els[i].local == local)
    }
    fn bytes(&self, at: usize) -> &[u8] {
        &self.source[self.els[at].start..self.els[at].end]
    }
    fn ancestors(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.els[at].parent, move |&p| self.els[p].parent)
    }
    /// The object elements (`sp`, `pic`, `cxnSp`, `grpSp`, `graphicFrame`) whose own identity is `id`.
    fn objects(&self, id: u32) -> Vec<usize> {
        self.els
            .iter()
            .enumerate()
            .filter(|(_, e)| e.local == "cNvPr" && e.id == Some(id))
            .filter_map(|(i, _)| self.els[i].parent.and_then(|nv| self.els[nv].parent))
            .filter(|&o| matches!(self.els[o].local.as_str(), "sp" | "pic" | "cxnSp" | "grpSp" | "graphicFrame"))
            .collect()
    }
    /// The top-level children of the root, each with the first identity in it.
    fn top(&self) -> Vec<(usize, Option<u32>)> {
        self.els
            .iter()
            .enumerate()
            .filter(|(_, e)| e.parent == Some(0))
            .map(|(i, e)| (i, self.els[i + 1..].iter().take_while(|d| d.start < e.end).find_map(|d| d.id)))
            .collect()
    }
}

type Patch = ((usize, usize), Vec<u8>);

fn apply(source: &[u8], (from, to): (usize, usize), mut patches: Vec<Patch>) -> Vec<u8> {
    patches.sort_by_key(|p| p.0.0);
    let mut out = Vec::with_capacity(to - from + 64);
    let mut at = from;
    for ((s, e), bytes) in patches {
        if s < at {
            continue;
        }
        out.extend_from_slice(&source[at..s]);
        out.extend(bytes);
        at = e;
    }
    out.extend_from_slice(&source[at..to]);
    out
}

fn point_xml(prefix: &str, tag: &str, p: &DrawingPoint) -> String {
    let p_ = if prefix.is_empty() { String::new() } else { format!("{prefix}:") };
    format!(
        "<{p_}{tag}><{p_}col>{}</{p_}col><{p_}colOff>{}</{p_}colOff><{p_}row>{}</{p_}row><{p_}rowOff>{}</{p_}rowOff></{p_}{tag}>",
        p.column, p.column_offset, p.row, p.row_offset
    )
}

/// The anchor `at`'s corners, size or position as `anchor` gives them.
fn anchor_patches(ix: &Index<'_>, at: usize, anchor: &ChartAnchor, out: &mut Vec<Patch>) {
    for c in ix.children(at).collect::<Vec<_>>() {
        let e = &ix.els[c];
        let prefix = e.prefix();
        let bytes = match (e.local.as_str(), anchor) {
            ("from", ChartAnchor::TwoCell { from, .. } | ChartAnchor::OneCell { from, .. }) => point_xml(prefix, "from", from),
            ("to", ChartAnchor::TwoCell { to, .. }) => point_xml(prefix, "to", to),
            ("ext", ChartAnchor::OneCell { width, height, .. } | ChartAnchor::Absolute { width, height, .. }) => {
                format!("<{} cx=\"{width}\" cy=\"{height}\"/>", e.name)
            }
            ("pos", ChartAnchor::Absolute { x, y, .. }) => format!("<{} x=\"{x}\" y=\"{y}\"/>", e.name),
            _ => continue,
        };
        out.push(((e.start, e.end), bytes.into_bytes()));
    }
}

const FILLS: &[&str] = &["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

/// The patches that make the object element `at` (stored as `stored`) state `now`: its transform, and its fill,
/// outline and text where they changed.
/// `remap` gives the identity a new object is written with when the drawing already uses its own (the save's remap
/// of new objects); an identity it does not hold is written as it is.
fn object_patches(
    ix: &Index<'_>,
    at: usize,
    stored: &Shape,
    now: &Shape,
    remap: &shapes::Names,
    out: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let id = remap.get(&now.id).copied().unwrap_or(now.id);
    let obj = &ix.els[at];
    let props = ix.child(at, "spPr").or_else(|| ix.child(at, "grpSpPr"));
    let Some(props) = props else {
        // A slicer's frame stands where its anchor puts it.
        return if stored.kind == ShapeKind::Slicer {
            if (&now.name, now.hidden, &now.description) != (&stored.name, stored.hidden, &stored.description) {
                frame_c_nv_pr_patch(
                    ix, at, (now.name != stored.name).then_some(now.name.as_str()), None, (now.hidden != stored.hidden).then_some(now.hidden),
                    (now.description != stored.description).then(|| now.description.as_deref().unwrap_or_default()), None, out,
                )?;
            }
            Ok(())
        } else if now.offset != stored.offset || now.extent != stored.extent || now.rotation != stored.rotation || now.fill != stored.fill || now.line != stored.line {
            Err(refuse("This stored object has no shape properties to change"))
        } else {
            Ok(())
        };
    };
    let p = &ix.els[props];
    let xfrm = ix.child(props, "xfrm");
    let a = xfrm.map_or_else(|| "a".to_owned(), |x| ix.els[x].prefix().to_owned());
    if a != "a" || !ix.source.windows(A.len()).any(|w| w == A.as_bytes()) {
        return Err(refuse("A drawing that does not bind the DrawingML prefix `a` is not rewritten"));
    }
    let mut tag = String::from("<a:xfrm");
    if now.rotation != 0 {
        tag.push_str(&format!(" rot=\"{}\"", now.rotation));
    }
    if now.flip_horizontal {
        tag.push_str(" flipH=\"1\"");
    }
    if now.flip_vertical {
        tag.push_str(" flipV=\"1\"");
    }
    let mut whole = format!("{tag}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/>", now.offset.0, now.offset.1, now.extent.0, now.extent.1);
    if now.kind == ShapeKind::Group {
        whole.push_str(&format!(
            "<a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{}\" cy=\"{}\"/>",
            now.child_offset.0, now.child_offset.1, now.child_extent.0, now.child_extent.1
        ));
    }
    whole.push_str("</a:xfrm>");
    let placed = (now.offset, now.extent, now.rotation, now.flip_horizontal, now.flip_vertical, now.child_offset, now.child_extent)
        != (stored.offset, stored.extent, stored.rotation, stored.flip_horizontal, stored.flip_vertical, stored.child_offset, stored.child_extent);
    // What goes inside the properties when it has no element yet, in schema order: the transform, the geometry, the
    // fill, the outline.
    let mut inserts: Vec<u8> = Vec::new();
    let fill_changed = now.fill != stored.fill;
    let line_changed = now.line != stored.line;
    let mut fill_bytes = Vec::new();
    if fill_changed {
        shapes::fill(&now.fill, remap.fills.get(&now.id), &mut fill_bytes).map_err(refuse)?;
    }
    let effects_el = ix.child(props, "effectLst");
    let effects_bytes = if (&now.shadow, &now.effects) == (&stored.shadow, &stored.effects) {
        None
    } else {
        Some(effects_element(ix, effects_el, stored, now)?)
    };
    let line_bytes = if line_changed && now.line == ShapeLine::default() {
        // Back to the outline of the object's style.
        Some(Vec::new())
    } else if line_changed {
        Some(line_element(ix, props, &now.line)?)
    } else {
        None
    };
    if p.empty() {
        // `<xdr:spPr/>`: written whole.
        let mut body = with_attributes(&format!("<{}>", p.name), &[("bwMode", now.black_white.clone())]).into_bytes();
        if placed {
            body.extend(whole.as_bytes());
        }
        body.extend(&fill_bytes);
        body.extend(line_bytes.unwrap_or_default());
        body.extend(effects_bytes.unwrap_or_default());
        body.extend(format!("</{}>", p.name).as_bytes());
        out.push(((p.start, p.end), body));
    } else {
        match xfrm {
            Some(x) if placed => {
                let x = &ix.els[x];
                out.push(((x.start, x.end), whole.into_bytes()));
            }
            None if placed => out.push(((p.tag_end, p.tag_end), whole.into_bytes())),
            _ => {}
        }
        if now.black_white != stored.black_white {
            let tag = String::from_utf8_lossy(&ix.source[p.start..p.tag_end]);
            out.push(((p.start, p.tag_end), with_attributes(&tag, &[("bwMode", now.black_white.clone())]).into_bytes()));
        }
        let geometry = ix.child(props, "prstGeom").or_else(|| ix.child(props, "custGeom")).or(xfrm);
        let after = geometry.map_or(p.tag_end, |g| ix.els[g].end);
        let fill_el = ix.children(props).find(|&c| FILLS.contains(&ix.els[c].local.as_str()));
        let ln = ix.child(props, "ln");
        // A new outline where the properties have none goes right after the fill.
        let mut new_line = Vec::new();
        if let Some(bytes) = line_bytes {
            match ln {
                Some(l) => out.push(((ix.els[l].start, ix.els[l].end), bytes)),
                None => new_line = bytes,
            }
        }
        if let Some(bytes) = effects_bytes {
            match (effects_el, ln) {
                (Some(list), _) => out.push(((ix.els[list].start, ix.els[list].end), bytes)),
                // After the outline, or what stands in for it.
                (None, Some(ln)) => out.push(((ix.els[ln].end, ix.els[ln].end), bytes)),
                (None, None) => new_line.extend(bytes),
            }
        }
        match fill_el {
            Some(f) if fill_changed => {
                fill_bytes.extend(new_line);
                out.push(((ix.els[f].start, ix.els[f].end), fill_bytes));
            }
            Some(f) => {
                if !new_line.is_empty() {
                    out.push(((ix.els[f].end, ix.els[f].end), new_line));
                }
            }
            None => {
                inserts.extend(fill_bytes);
                inserts.extend(new_line);
            }
        }
        if !inserts.is_empty() {
            out.push(((after, after), inserts));
        }
    }
    if (&now.geometry, &now.adjust) != (&stored.geometry, &stored.adjust) {
        let held = ix.child(props, "prstGeom").or_else(|| ix.child(props, "custGeom"));
        let (Some(name), Some(g)) = (&now.geometry, held) else {
            return Err(refuse("A shape's geometry is rewritten only where the file states a preset"));
        };
        let mut element = format!("<a:prstGeom prst=\"{name}\"><a:avLst>");
        for (guide, value) in &now.adjust {
            element.push_str(&format!("<a:gd name=\"{guide}\" fmla=\"val {value}\"/>"));
        }
        element.push_str("</a:avLst></a:prstGeom>");
        out.push(((ix.els[g].start, ix.els[g].end), element.into_bytes()));
    }
    if now.custom_geometry != stored.custom_geometry && now.geometry.is_none() {
        let (Some(own), Some(g)) = (&now.custom_geometry, ix.child(props, "custGeom")) else {
            return Err(refuse("The points of a shape are rewritten only where the file states them"));
        };
        out.push(((ix.els[g].start, ix.els[g].end), shapes::own_geometry(own).into_bytes()));
    }
    if now.text != stored.text {
        text_patches(ix, at, obj, stored, now, out)?;
    } else if now.body != stored.body {
        font_patches(ix, at, stored, now, out)?;
    }
    if now.body != stored.body
        && let Some(properties) = ix.child(at, "txBody").and_then(|body| ix.child(body, "bodyPr"))
    {
        let (was, is) = (&stored.body, &now.body);
        let number = |value: Option<i64>| value.map(|value| value.to_string());
        let centre = |body: &calc_doc_model::ShapeBody| Some(if body.anchor_centre { "1" } else { "0" }.to_owned());
        let wanted: Vec<(&str, Option<String>)> = [
            ("lIns", number(was.left_inset), number(is.left_inset)),
            ("tIns", number(was.top_inset), number(is.top_inset)),
            ("rIns", number(was.right_inset), number(is.right_inset)),
            ("bIns", number(was.bottom_inset), number(is.bottom_inset)),
            ("anchor", was.anchor.clone(), is.anchor.clone()),
            ("anchorCtr", centre(was), centre(is)),
            ("wrap", was.wrap.clone(), is.wrap.clone()),
            ("vertOverflow", was.vertical_overflow.clone(), is.vertical_overflow.clone()),
            ("horzOverflow", was.horizontal_overflow.clone(), is.horizontal_overflow.clone()),
        ].into_iter().filter(|(_, was, is)| was != is).map(|(name, _, is)| (name, is)).collect();
        let e = &ix.els[properties];
        let tag = String::from_utf8_lossy(&ix.source[e.start..e.tag_end]);
        if !wanted.is_empty() {
            out.push(((e.start, e.tag_end), with_attributes(&tag, &wanted).into_bytes()));
        }
    }
    if now.style != stored.style {
        let bytes = now.style.as_ref().map_or(Ok(Vec::new()), shapes::style_element).map_err(refuse)?;
        let place = match (ix.child(at, "style"), ix.child(at, "spPr")) {
            (Some(held), _) => (ix.els[held].start, ix.els[held].end),
            (None, Some(properties)) => (ix.els[properties].end, ix.els[properties].end),
            (None, None) => return Err(refuse("The stored object has no properties to follow with a style")),
        };
        out.push((place, bytes));
    }
    if now.lock_aspect != stored.lock_aspect {
        lock_patch(ix, at, now.lock_aspect, out)?;
    }
    let crop = |shape: &Shape| shape.media.as_ref().map_or([0; 4], |media| media.crop);
    if now.kind == ShapeKind::Picture && crop(now) != crop(stored) {
        let fill = ix.child(at, "blipFill").ok_or_else(|| refuse("Only a picture is cropped"))?;
        let [l, t, r, b] = crop(now);
        let element = format!("<a:srcRect l=\"{l}\" t=\"{t}\" r=\"{r}\" b=\"{b}\"/>").into_bytes();
        let place = match (ix.child(fill, "srcRect"), ix.child(fill, "blip")) {
            (Some(held), _) => (ix.els[held].start, ix.els[held].end),
            (None, Some(blip)) => (ix.els[blip].end, ix.els[blip].end),
            (None, None) => return Err(refuse("Only a picture is cropped")),
        };
        out.push((place, element));
    }
    if now.name != stored.name || id != stored.id || now.hidden != stored.hidden || now.description != stored.description || now.title != stored.title {
        frame_c_nv_pr_patch(
            ix,
            at,
            (now.name != stored.name || id != stored.id).then_some(now.name.as_str()),
            (id != stored.id).then_some(id),
            (now.hidden != stored.hidden).then_some(now.hidden),
            (now.description != stored.description).then(|| now.description.as_deref().unwrap_or_default()),
            (now.title != stored.title).then(|| now.title.as_deref().unwrap_or_default()),
            out,
        )?;
    }
    if now.link != stored.link {
        link_patch(ix, at, now, remap, out)?;
    }
    if now.decorative != stored.decorative {
        decorative_patch(ix, at, now.decorative, out)?;
    }
    let name = |shape: &Shape| calc_doc_model::file_macro(shape.macro_name.as_deref().unwrap_or_default()).to_string();
    let link = |shape: &Shape| shape.text_link.clone().unwrap_or_default();
    let locks = |shape: &Shape| if shape.locks_text { "1" } else { "0" }.to_owned();
    for (name, was, is) in [("macro", name(stored), name(now)), ("textlink", link(stored), link(now)), ("fLocksText", locks(stored), locks(now))] {
        // The drawing may have been moved through the session's rows and columns already.
        if was != is || name == "textlink" && now.text_link_now {
            out.push(attribute_patch(ix, obj, name, &is));
        }
    }
    if (now.begin, now.end) != (stored.begin, stored.end) {
        glue_patches(ix, at, now, remap, out)?;
    }
    Ok(())
}

/// Gives the object `obj` the attribute.
fn attribute_patch(ix: &Index<'_>, obj: &El, name: &str, text: &str) -> Patch {
    let tag = String::from_utf8_lossy(&ix.source[obj.start..obj.tag_end]).into_owned();
    let mut value = Vec::new();
    super::super::text::attribute_value(text, &mut value);
    let held = tag_attributes(&tag).into_iter().find(|(held, _)| *held == name).map(|(_, span)| span);
    match held {
        Some(span) => ((obj.start + span.start, obj.start + span.end), value),
        None => {
            let at = obj.start + 1 + obj.name.len();
            ((at, at), [format!(" {name}=").as_bytes(), &value].concat())
        }
    }
}

/// The drawing, moved through the session's rows and columns, with the links that name their cells where those are now.
pub(crate) fn with_current_links(xml: &XmlPart, edits: &BTreeMap<u32, StoredEdit<'_>>) -> Result<Vec<u8>, SaveRefusal> {
    let mut left: Vec<&Shape> = edits.values().filter_map(|edit| if let StoredEdit::Changed(_, now) = edit { Some(*now) } else { None }).collect();
    let mut linked = Vec::new();
    while let Some(shape) = left.pop() {
        left.extend(&shape.children);
        linked.extend(shape.text_link.as_ref().filter(|_| shape.text_link_now).map(|link| (shape.id, link)));
    }
    if linked.is_empty() {
        return Ok(xml.bytes().to_vec());
    }
    let ix = index(xml)?;
    let patches = linked.into_iter()
        .flat_map(|(id, link)| ix.objects(id).into_iter().map(move |at| (at, link)))
        .map(|(at, link)| attribute_patch(&ix, &ix.els[at], "textlink", link)).collect();
    Ok(apply(ix.source, (0, ix.source.len()), patches))
}

/// The object's `a:effectLst` as `now` has it, in the schema's order: an effect that changed is written anew, the others,
/// also those the model doesn't hold, stay as the file has them. An empty list puts the effects of the object's style aside.
fn effects_element(ix: &Index<'_>, list: Option<usize>, stored: &Shape, now: &Shape) -> Result<Vec<u8>, SaveRefusal> {
    if now.shadow.is_none() && now.effects == Default::default() && now.style != stored.style {
        return Ok(Vec::new());
    }
    let mut out = b"<a:effectLst>".to_vec();
    for name in ["blur", "fillOverlay", "glow", "innerShdw", "outerShdw", "prstShdw", "reflection", "softEdge"] {
        let same = match name {
            "glow" => now.effects.glow == stored.effects.glow,
            "outerShdw" => now.shadow == stored.shadow,
            "reflection" => now.effects.reflection == stored.effects.reflection,
            "softEdge" => now.effects.soft_edge == stored.effects.soft_edge,
            _ => true,
        };
        if same {
            if let Some(held) = list.and_then(|list| ix.child(list, name)) {
                out.extend(ix.bytes(held));
            }
        } else {
            shapes::effect(name, now, &mut out).map_err(refuse)?;
        }
    }
    out.extend(b"</a:effectLst>");
    Ok(out)
}

/// A connector's ends (`a:stCxn`, `a:endCxn` in its `xdr:cNvCxnSpPr`) written as `now` states them: an end it no
/// longer has removed, one glued anew written, the locks beside them kept.
fn glue_patches(ix: &Index<'_>, at: usize, now: &Shape, remap: &shapes::Names, out: &mut Vec<Patch>) -> Result<(), SaveRefusal> {
    let properties = ix
        .child(at, "nvCxnSpPr")
        .and_then(|nv| ix.child(nv, "cNvCxnSpPr"))
        .ok_or_else(|| refuse("Only a connector has ends to glue"))?;
    let p = &ix.els[properties];
    let mut ends = String::new();
    for (tag, end) in [("stCxn", now.begin), ("endCxn", now.end)] {
        if let Some(end) = end {
            let glued = remap.get(&end.shape).copied().unwrap_or(end.shape);
            ends.push_str(&format!("<a:{tag} id=\"{glued}\" idx=\"{}\"/>", end.site));
        }
    }
    let locks: Vec<u8> = ix.children(properties).filter(|&c| ix.els[c].local == "cxnSpLocks").flat_map(|c| ix.bytes(c).to_vec()).collect();
    let mut body = format!("<{}>", p.name).into_bytes();
    body.extend(locks);
    body.extend(ends.as_bytes());
    body.extend(ix.children(properties).filter(|&c| ix.els[c].local == "extLst").flat_map(|c| ix.bytes(c).to_vec()));
    body.extend(format!("</{}>", p.name).as_bytes());
    out.push(((p.start, p.end), body));
    Ok(())
}

fn frame_c_nv_pr_patch(
    ix: &Index<'_>,
    at: usize,
    name: Option<&str>,
    copy_id: Option<u32>,
    hidden: Option<bool>,
    description: Option<&str>,
    title: Option<&str>,
    out: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let quoted_name = match name {
        Some(name) => {
            if name.is_empty() || !shapes::valid_text(name) {
                return Err(refuse("Use a shape name of 1 to 255 characters"));
            }
            let mut value = Vec::new();
            super::super::text::attribute_value(name, &mut value);
            Some(String::from_utf8(value).expect("names are UTF-8"))
        }
        None => None,
    };
    let description = description.map(|text| {
        let mut value = Vec::new();
        super::super::text::attribute_value(text, &mut value);
        String::from_utf8(value).expect("descriptions are UTF-8")
    });
    let id = ix
        .children(at)
        .find(|&c| ix.els[c].local.starts_with("nv"))
        .and_then(|nv| ix.child(nv, "cNvPr"))
        .ok_or_else(|| refuse("The stored object has no cNvPr to change"))?;
    let e = &ix.els[id];
    let tag = String::from_utf8_lossy(&ix.source[e.start..e.tag_end]).into_owned();
    let rewritten = rewrite_c_nv_pr_tag(&tag, quoted_name.as_deref(), copy_id, hidden, description.as_deref())?;
    let rewritten = match title {
        Some(title) => with_attributes(&rewritten, &[("title", Some(title.to_owned()))]),
        None => rewritten,
    };
    out.push(((e.start, e.tag_end), rewritten.into_bytes()));
    Ok(())
}

/// The link of the object in its `cNvPr`, whose tag may be patched already.
fn link_patch(ix: &Index<'_>, at: usize, now: &Shape, names: &shapes::Names, out: &mut Vec<Patch>) -> Result<(), SaveRefusal> {
    let link = match &now.link {
        Some(link) => names.link(link).ok_or_else(|| refuse("The link of a stored object has no relationship"))?,
        None => Vec::new(),
    };
    let own = ix.children(at).find(|&c| ix.els[c].local.starts_with("nv")).and_then(|nv| ix.child(nv, "cNvPr"))
        .ok_or_else(|| refuse("The stored object has no cNvPr to change"))?;
    if let Some(held) = ix.child(own, "hlinkClick") {
        out.push(((ix.els[held].start, ix.els[held].end), link));
        return Ok(());
    }
    let e = &ix.els[own];
    let place = (e.start, e.tag_end);
    let mut tag = match out.iter().position(|(held, _)| *held == place) {
        Some(at) => out.remove(at).1,
        None => ix.source[place.0..place.1].to_vec(),
    };
    if !link.is_empty() && tag.ends_with(b"/>") {
        tag.truncate(tag.len() - 2);
        tag.push(b'>');
        tag.extend(&link);
        tag.extend(format!("</{}>", e.name).as_bytes());
    } else {
        tag.extend(&link);
    }
    out.push((place, tag));
    Ok(())
}

/// Whether the object is only decoration, in the extensions of its `cNvPr`. It follows what [`link_patch`] wrote.
fn decorative_patch(ix: &Index<'_>, at: usize, on: bool, out: &mut Vec<Patch>) -> Result<(), SaveRefusal> {
    let own = ix.children(at).find(|&c| ix.els[c].local.starts_with("nv")).and_then(|nv| ix.child(nv, "cNvPr"))
        .ok_or_else(|| refuse("The stored object has no cNvPr to change"))?;
    let list = ix.child(own, "extLst");
    let held = list.and_then(|list| ix.children(list).find_map(|ext| ix.child(ext, "decorative")));
    if let Some(held) = held {
        let e = &ix.els[held];
        let tag = String::from_utf8_lossy(&ix.source[e.start..e.tag_end]);
        out.push(((e.start, e.tag_end), with_attributes(&tag, &[("val", Some(u8::from(on).to_string()))]).into_bytes()));
        return Ok(());
    }
    if !on {
        return Ok(());
    }
    if let Some(end) = list.and_then(|list| ix.children(list).last()).map(|last| ix.els[last].end) {
        out.push(((end, end), shapes::DECORATIVE.as_bytes().to_vec()));
        return Ok(());
    }
    let whole = format!("<a:extLst>{}</a:extLst>", shapes::DECORATIVE);
    let e = &ix.els[own];
    if let Some(end) = ix.children(own).last().map(|last| ix.els[last].end) {
        out.push(((end, end), whole.into_bytes()));
        return Ok(());
    }
    let place = (e.start, e.tag_end);
    let mut tag = match out.iter().position(|(held, _)| *held == place) {
        Some(at) => String::from_utf8(out.remove(at).1).expect("the tag is UTF-8"),
        None => String::from_utf8_lossy(&ix.source[place.0..place.1]).into_owned(),
    };
    let close = format!("</{}>", e.name);
    if tag.ends_with("/>") {
        tag.truncate(tag.len() - 2);
        tag.push_str(&format!(">{whole}{close}"));
    } else if e.empty() {
        // The link has opened it.
        tag.insert_str(tag.len() - close.len(), &whole);
    } else {
        tag.push_str(&whole);
    }
    out.push((place, tag.into_bytes()));
    Ok(())
}

/// The start tag `tag` with these attributes: `None` takes one away.
fn with_attributes(tag: &str, wanted: &[(&str, Option<String>)]) -> String {
    let mut out = tag.to_owned();
    for (name, value) in wanted {
        let held = tag_attributes(&out).into_iter().find(|(held, _)| held == name).map(|(_, span)| span);
        let quoted = value.as_ref().map(|value| {
            let mut quoted = Vec::new();
            super::super::text::attribute_value(value, &mut quoted);
            String::from_utf8(quoted).expect("attributes are UTF-8")
        });
        match (held, quoted) {
            (Some(span), Some(quoted)) => out.replace_range(span, &quoted),
            (Some(span), None) => {
                let start = out[..span.start].rfind(*name).expect("the attribute's name stands before its value");
                out.replace_range(start..span.end, "");
            }
            (None, Some(quoted)) => {
                let close = if out.ends_with("/>") { out.len() - 2 } else { out.len() - 1 };
                out.insert_str(close, &format!(" {name}={quoted}"));
            }
            (None, None) => {}
        }
    }
    out
}

/// Each attribute of a start tag as (name, the span of its quoted value including the quotes), read by the XML
/// attribute grammar (any whitespace between attributes, either quote) so a value containing ` id="` is not taken
/// for an attribute.
fn tag_attributes(tag: &str) -> Vec<(&str, std::ops::Range<usize>)> {
    let bytes = tag.as_bytes();
    let mut at = 1;
    while at < bytes.len() && !bytes[at].is_ascii_whitespace() && bytes[at] != b'>' && bytes[at] != b'/' {
        at += 1;
    }
    let mut found = Vec::new();
    while at < bytes.len() {
        while at < bytes.len() && (bytes[at].is_ascii_whitespace() || bytes[at] == b'/') {
            at += 1;
        }
        let start = at;
        while at < bytes.len() && !bytes[at].is_ascii_whitespace() && !matches!(bytes[at], b'=' | b'>' | b'/') {
            at += 1;
        }
        let name = &tag[start..at];
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if name.is_empty() || at >= bytes.len() || bytes[at] != b'=' {
            break;
        }
        at += 1;
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let Some(&quote) = bytes.get(at).filter(|q| matches!(q, b'"' | b'\'')) else { break };
        let Some(len) = tag[at + 1..].find(quote as char) else { break };
        found.push((name, at..at + len + 2));
        at += len + 2;
    }
    found
}

/// The start tag `tag` with its `name`, `id`, `hidden` and/or `descr` attributes rewritten, everything else kept as written.
fn rewrite_c_nv_pr_tag(
    tag: &str,
    quoted_name: Option<&str>,
    copy_id: Option<u32>,
    hidden: Option<bool>,
    quoted_description: Option<&str>,
) -> Result<String, SaveRefusal> {
    let attributes = tag_attributes(tag);
    let span = |wanted: &str| attributes.iter().find(|(n, _)| *n == wanted).map(|(_, r)| r.clone());
    let close = if tag.ends_with("/>") { tag.len() - 2 } else { tag.len() - 1 };
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut appends = String::new();
    if let Some(quoted_name) = quoted_name {
        match span("name") {
            Some(range) => edits.push((range, quoted_name.to_string())),
            None => appends.push_str(&format!(" name={quoted_name}")),
        }
    }
    if let Some(id) = copy_id {
        let range = span("id").ok_or_else(|| refuse("The stored object has no identity to copy"))?;
        edits.push((range, format!("\"{id}\"")));
    }
    if let Some(is_hidden) = hidden {
        match (span("hidden"), is_hidden) {
            (Some(range), true) => edits.push((range, "\"1\"".to_string())),
            (Some(range), false) => edits.push((range, "\"0\"".to_owned())),
            (None, true) => appends.push_str(" hidden=\"1\""),
            (None, false) => {}
        }
    }
    if let Some(text) = quoted_description {
        match span("descr") {
            Some(range) => edits.push((range, text.to_owned())),
            None => appends.push_str(&format!(" descr={text}")),
        }
    }
    if !appends.is_empty() {
        edits.push((close..close, appends));
    }
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    let mut out = tag.to_string();
    for (range, text) in edits {
        out.replace_range(range, &text);
    }
    Ok(out)
}

/// The outline `line` as an `a:ln` element, keeping what the stored one states that the model does not hold (its
/// cap and compound attributes, a join, a custom dash, extensions).
fn line_element(ix: &Index<'_>, props: usize, line: &ShapeLine) -> Result<Vec<u8>, SaveRefusal> {
    let mut modelled = Vec::new();
    shapes::line(line, &mut modelled).map_err(refuse)?;
    let Some(ln) = ix.child(props, "ln") else { return Ok(modelled) };
    // Excel's attributes beside `w` (cap, cmpd, algn) and the children the model does not read.
    let tag = &ix.source[ix.els[ln].start..ix.els[ln].tag_end];
    let tag = String::from_utf8_lossy(tag);
    let mut attributes = String::new();
    for name in ["cap", "cmpd", "algn"] {
        if let Some(at) = tag.find(&format!(" {name}=\"")) {
            let rest = &tag[at + name.len() + 3..];
            if let Some(end) = rest.find('"') {
                attributes.push_str(&format!(" {name}=\"{}\"", &rest[..end]));
            }
        }
    }
    let keep = |names: &[&str]| -> Vec<u8> {
        ix.children(ln).filter(|&c| names.contains(&ix.els[c].local.as_str())).flat_map(|c| ix.bytes(c).to_vec()).collect()
    };
    let join = keep(&["round", "bevel", "miter"]);
    let custom_dash = if line.dash.is_none() { keep(&["custDash"]) } else { Vec::new() };
    let ext = keep(&["extLst"]);
    let stored_fill = if line.colour.is_none() && !line.hidden { keep(&["gradFill", "pattFill", "solidFill"]) } else { Vec::new() };
    let mut out = b"<a:ln".to_vec();
    if let Some(w) = line.weight {
        out.extend(format!(" w=\"{w}\"").as_bytes());
    }
    out.extend(attributes.as_bytes());
    out.push(b'>');
    // The modelled element's children, with what is kept placed in schema order.
    let inner = modelled
        .strip_prefix(b"<a:ln")
        .and_then(|rest| rest.iter().position(|&b| b == b'>').map(|i| rest[i + 1..].to_vec()))
        .and_then(|rest| rest.strip_suffix(b"</a:ln>").map(<[u8]>::to_vec))
        .unwrap_or_default();
    let split = |inner: &[u8], tags: &[&str]| -> usize {
        tags.iter().filter_map(|t| find(inner, t.as_bytes())).min().unwrap_or(inner.len())
    };
    let ends_at = split(&inner, &["<a:headEnd", "<a:tailEnd"]);
    let (body, ends) = inner.split_at(ends_at);
    out.extend(&stored_fill);
    out.extend(body);
    out.extend(&custom_dash);
    out.extend(&join);
    out.extend(ends);
    out.extend(&ext);
    out.extend(b"</a:ln>");
    Ok(out)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The text body of the object `at` written with `now`'s paragraphs, each paragraph in the first stored
/// paragraph's properties and its runs in the first stored run's (a session edits plain text).
fn text_patches(ix: &Index<'_>, at: usize, obj: &El, stored: &Shape, now: &Shape, out: &mut Vec<Patch>) -> Result<(), SaveRefusal> {
    if !matches!(obj.local.as_str(), "sp") {
        return Err(refuse("Only a shape or text box holds text"));
    }
    if !stored.equations.is_empty() {
        return Err(refuse("The text of a shape with an equation in it cannot be changed yet"));
    }
    let paragraphs = match now.text.clone() {
        Some(text) if !text.is_empty() => text,
        _ => vec![String::new()],
    };
    let body = ix.child(at, "txBody");
    let ps: Vec<usize> = body.map_or_else(Vec::new, |body| ix.children(body).filter(|&c| ix.els[c].local == "p").collect());
    let held = ps
        .iter()
        .flat_map(|&p| ix.children(p).filter(|&c| ix.els[c].local == "r").collect::<Vec<_>>())
        .find_map(|r| ix.child(r, "rPr"));
    let whole = whole_font(stored, now)?;
    let plain = run_properties(ix, held, &whole);
    let rich = now.body.rich_runs_for(&paragraphs);
    let first = stored.body.run_of("");
    let own = ps.first().and_then(|&first| ix.child(first, "pPr"));
    let mut written = Vec::new();
    for (index, paragraph) in paragraphs.iter().enumerate() {
        if !shapes::valid_text(paragraph) {
            return Err(refuse("The text holds a character a drawing cannot store"));
        }
        written.extend(b"<a:p>");
        written.extend(match paragraph_properties(ix, own, paragraph_of(stored, 0), paragraph_of(now, index)) {
            Some(changed) => changed,
            None => own.map_or_else(Vec::new, |own| ix.bytes(own).to_vec()),
        });
        match rich.map(|runs| &runs[index]) {
            Some(runs) => {
                for run in runs {
                    let font = font_changes(&first, run, (stored.body.size, size_beside(stored.body.size, run)), false)?;
                    write_run(&run_properties(ix, held, &font), &run.text, &mut written);
                }
            }
            None if !paragraph.is_empty() => write_run(&plain, paragraph, &mut written),
            None => {}
        }
        written.extend(b"</a:p>");
    }
    match body {
        Some(body) => {
            let b = &ix.els[body];
            match (ps.first(), ps.last()) {
                (Some(&f), Some(&l)) => out.push(((ix.els[f].start, ix.els[l].end), written)),
                _ if b.empty() => {
                    let mut whole = format!("<{}><a:bodyPr/><a:lstStyle/>", b.name).into_bytes();
                    whole.extend(written);
                    whole.extend(format!("</{}>", b.name).as_bytes());
                    out.push(((b.start, b.end), whole));
                }
                _ => out.push(((b.close(), b.close()), written)),
            }
        }
        None => {
            let prefix = obj.prefix();
            let tag = if prefix.is_empty() { "txBody".to_owned() } else { format!("{prefix}:txBody") };
            let body = &now.body;
            let number = |value: Option<i64>| value.map(|value| value.to_string());
            let properties = with_attributes("<a:bodyPr rtlCol=\"0\" anchor=\"t\"/>", &[
                ("anchor", Some(body.anchor.clone().unwrap_or_else(|| "t".into()))), ("wrap", body.wrap.clone()),
                ("anchorCtr", body.anchor_centre.then(|| "1".to_owned())),
                ("lIns", number(body.left_inset)), ("tIns", number(body.top_inset)),
                ("rIns", number(body.right_inset)), ("bIns", number(body.bottom_inset)),
            ]);
            let mut whole = format!("<{tag}>{properties}<a:lstStyle/>").into_bytes();
            whole.extend(written);
            whole.extend(format!("</{tag}>").as_bytes());
            if obj.empty() {
                return Err(refuse("An empty stored object cannot take text"));
            }
            out.push(((obj.close(), obj.close()), whole));
        }
    }
    Ok(())
}

/// What differs between two fonts: the attributes of `a:rPr`, its fill and its typefaces (`latin`, `ea`, `cs`), where those
/// differ (`None` for none).
struct Font {
    attributes: Vec<(&'static str, Option<String>)>,
    fill: Option<Option<Vec<u8>>>,
    faces: Vec<(&'static str, Option<Vec<u8>>)>,
}

impl Font {
    fn is_empty(&self) -> bool {
        self.attributes.is_empty() && self.fill.is_none() && self.faces.is_empty()
    }
}

/// The font of the whole text. Where the runs differed among themselves and now are one, all of it.
fn whole_font(stored: &Shape, now: &Shape) -> Result<Font, SaveRefusal> {
    let (was, is) = (&stored.body, &now.body);
    font_changes(&was.run_of(""), &is.run_of(""), (was.size, is.size), !was.runs.is_empty() && is.runs.is_empty())
}

/// The size `run` is to state where the file has `stored`: none where neither says more than the usual size.
fn size_beside(stored: Option<i64>, run: &ShapeTextRun) -> Option<i64> {
    if stored.is_none() && run.size == calc_doc_model::DEFAULT_TEXT_SIZE { None } else { Some(run.size) }
}

/// What `is` has otherwise than `was`, or `all` of it. The sizes are those the two state.
fn font_changes(was: &ShapeTextRun, is: &ShapeTextRun, sizes: (Option<i64>, Option<i64>), all: bool) -> Result<Font, SaveRefusal> {
    fn stated(run: &ShapeTextRun, size: Option<i64>) -> [(&'static str, Option<String>); 9] {
        let look = shapes::look_attributes(&run.look);
        let own = |name: &str| look.iter().find(|(held, _)| *held == name).map(|(_, value)| value.clone());
        let flag = |on: bool| Some(u8::from(on).to_string());
        [
            ("sz", size.map(|size| size.to_string())),
            ("b", flag(run.bold)),
            ("i", flag(run.italic)),
            ("u", own("u").or_else(|| Some(if run.underline { "sng" } else { "none" }.to_owned()))),
            ("strike", own("strike")),
            ("kern", own("kern")),
            ("cap", own("cap")),
            ("spc", own("spc")),
            ("baseline", own("baseline")),
        ]
    }
    let attributes = stated(was, sizes.0).into_iter().zip(stated(is, sizes.1)).filter(|(was, is)| all || was != is).map(|(_, is)| is).collect();
    let fill = (all || was.colour != is.colour).then(|| is.colour.as_ref().map(|colour| {
        let mut bytes = b"<a:solidFill>".to_vec();
        shapes::colour(colour, &mut bytes).map_err(refuse)?;
        bytes.extend(b"</a:solidFill>");
        Ok::<_, SaveRefusal>(bytes)
    }).transpose()).transpose()?;
    let mut faces = Vec::new();
    for (element, was, is) in [
        ("latin", &was.face, &is.face), ("ea", &was.look.east_asian, &is.look.east_asian), ("cs", &was.look.complex, &is.look.complex),
        ("sym", &was.look.symbol, &is.look.symbol),
    ] {
        if all || was != is {
            faces.push((element, is.as_ref().map(|face| shapes::typeface(element, face)).transpose().map_err(refuse)?));
        }
    }
    Ok(Font { attributes, fill, faces })
}

/// The run properties at `held` with `font`, or new ones; none where they would say nothing.
fn run_properties(ix: &Index<'_>, held: Option<usize>, font: &Font) -> Vec<u8> {
    if let Some(held) = held {
        let mut patches = Vec::new();
        run_patches(ix, held, font, &mut patches);
        return apply(ix.source, (ix.els[held].start, ix.els[held].end), patches);
    }
    let attributes: Vec<_> = font.attributes.iter().filter(|(_, value)| value.is_some()).cloned().collect();
    let inside = inside_of(font);
    if attributes.is_empty() && inside.is_empty() {
        return Vec::new();
    }
    [with_attributes("<a:rPr>", &attributes).as_bytes(), &inside, b"</a:rPr>"].concat()
}

/// The elements in the run properties that `font` sets, in the schema's order.
fn inside_of(font: &Font) -> Vec<u8> {
    font.fill.iter().chain(font.faces.iter().map(|(_, face)| face)).flatten().flatten().copied().collect()
}

fn write_run(properties: &[u8], text: &str, out: &mut Vec<u8>) {
    out.extend(b"<a:r>");
    out.extend(properties);
    out.extend(b"<a:t>");
    shapes::element_text(text, out);
    out.extend(b"</a:t></a:r>");
}

/// The run properties at `at` (`a:rPr`, `a:endParaRPr`) with `font`.
fn run_patches(ix: &Index<'_>, at: usize, font: &Font, out: &mut Vec<Patch>) {
    let e = &ix.els[at];
    let tag = String::from_utf8_lossy(&ix.source[e.start..e.tag_end]);
    let tag = with_attributes(&tag, &font.attributes);
    if e.empty() {
        let inside = inside_of(font);
        let whole = match inside.is_empty() {
            true => tag.into_bytes(),
            false => [tag.trim_end_matches("/>").as_bytes(), b">", &inside, format!("</{}>", e.name).as_bytes()].concat(),
        };
        out.push(((e.start, e.end), whole));
        return;
    }
    if !font.attributes.is_empty() {
        out.push(((e.start, e.tag_end), tag.into_bytes()));
    }
    const AFTER_THE_FILL: [&str; 15] = [
        "effectLst", "effectDag", "highlight", "uLnTx", "uLn", "uFillTx", "uFill", "latin", "ea", "cs", "sym", "hlinkClick", "hlinkMouseOver", "rtl", "extLst",
    ];
    let fill = font.fill.iter().map(|fill| (FILLS, &AFTER_THE_FILL[..], fill));
    let faces = font.faces.iter().map(|(element, face)| {
        let own = AFTER_THE_FILL.iter().position(|name| name == element).expect("a typeface's element is in the list");
        (std::slice::from_ref(&AFTER_THE_FILL[own]), &AFTER_THE_FILL[own + 1..], face)
    });
    for (held, before, wanted) in fill.chain(faces) {
        let find = |names: &[&str]| ix.children(at).find(|&c| names.contains(&ix.els[c].local.as_str()));
        let place = match find(held) {
            Some(held) => (ix.els[held].start, ix.els[held].end),
            None => {
                let next = find(before).map_or(e.close(), |next| ix.els[next].start);
                (next, next)
            }
        };
        out.push((place, wanted.clone().unwrap_or_default()));
    }
}

/// The alignment of a shape's paragraph and what else it states. Past the last one that says something, it is the first's.
fn paragraph_of(shape: &Shape, index: usize) -> (Option<&str>, ParagraphLook) {
    let body = &shape.body;
    (
        body.alignment.get(index).or(body.alignment.first()).and_then(|align| align.as_deref()),
        body.paragraphs.get(index).or(body.paragraphs.first()).cloned().unwrap_or_default(),
    )
}

/// The paragraph properties at `held`, or new ones, that state `is`; `None` where nothing changes.
fn paragraph_properties(ix: &Index<'_>, held: Option<usize>, was: (Option<&str>, ParagraphLook), is: (Option<&str>, ParagraphLook)) -> Option<Vec<u8>> {
    if was == is {
        return None;
    }
    let mut wanted: Vec<_> = shapes::paragraph_attributes(&was.1).into_iter().zip(shapes::paragraph_attributes(&is.1))
        .filter(|(was, is)| was != is).map(|(_, is)| is).collect();
    if was.0 != is.0 {
        wanted.push(("algn", is.0.map(str::to_owned)));
    }
    let spaces: Vec<_> = shapes::paragraph_spaces(&was.1).into_iter().zip(shapes::paragraph_spaces(&is.1)).collect();
    let tag = held.map_or_else(|| "<a:pPr/>".into(), |held| String::from_utf8_lossy(&ix.source[ix.els[held].start..ix.els[held].tag_end]));
    let name = held.map_or("a:pPr", |held| &ix.els[held].name);
    let mut out = with_attributes(&tag, &wanted);
    // The distances stand before all else in the element.
    let mut inside = Vec::new();
    for ((element, was), (_, is)) in &spaces {
        let stored = held.and_then(|held| ix.child(held, element));
        match (was == is, stored) {
            (true, Some(stored)) => inside.extend(ix.bytes(stored)),
            _ => inside.extend(is.as_deref().unwrap_or_default().as_bytes()),
        }
    }
    for child in held.iter().flat_map(|&held| ix.children(held)) {
        if !spaces.iter().any(|((element, _), _)| *element == ix.els[child].local) {
            inside.extend(ix.bytes(child));
        }
    }
    if out.ends_with("/>") {
        out.truncate(out.len() - 2);
        out.push('>');
    }
    if inside.is_empty() {
        out.truncate(out.len() - 1);
        out.push_str("/>");
        return Some(out.into_bytes());
    }
    Some([out.as_bytes(), &inside, format!("</{name}>").as_bytes()].concat())
}

/// The font, alignment and distances of a text that itself is as the file has it.
fn font_patches(ix: &Index<'_>, at: usize, stored: &Shape, now: &Shape, out: &mut Vec<Patch>) -> Result<(), SaveRefusal> {
    let Some(body) = ix.child(at, "txBody") else { return text_patches(ix, at, &ix.els[at], stored, now, out) };
    let text = now.text.as_deref().unwrap_or_default();
    let parts = now.body.rich_runs_for(text).filter(|_| now.body.runs != stored.body.runs);
    let font = whole_font(stored, now)?;
    let fresh = run_properties(ix, None, &font);
    let paragraphs: Vec<usize> = ix.children(body).filter(|&c| ix.els[c].local == "p").collect();
    for (index, &paragraph) in paragraphs.iter().enumerate() {
        let p = &ix.els[paragraph];
        let held = ix.child(paragraph, "pPr");
        if let Some(changed) = paragraph_properties(ix, held, paragraph_of(stored, index), paragraph_of(now, index)) {
            match held {
                Some(held) => out.push(((ix.els[held].start, ix.els[held].end), changed)),
                None if p.empty() => {
                    out.push(((p.start, p.end), [format!("<{}>", p.name).as_bytes(), &changed, format!("</{}>", p.name).as_bytes()].concat()));
                }
                None => out.push(((p.tag_end, p.tag_end), changed)),
            }
        }
        if let Some(parts) = parts {
            parts_patch(ix, paragraph, stored, index, &parts[index], out)?;
            continue;
        }
        if font.is_empty() {
            continue;
        }
        for run in ix.children(paragraph).collect::<Vec<_>>() {
            let e = &ix.els[run];
            match e.local.as_str() {
                "endParaRPr" => run_patches(ix, run, &font, out),
                "r" | "fld" | "br" => match ix.child(run, "rPr") {
                    Some(held) => run_patches(ix, held, &font, out),
                    None if e.empty() => {}
                    None => out.push(((e.tag_end, e.tag_end), fresh.clone())),
                },
                _ => {}
            }
        }
    }
    Ok(())
}

/// The runs of the stored `paragraph` written as `runs`: each from the properties of the stored run that its text begins in.
fn parts_patch(ix: &Index<'_>, paragraph: usize, stored: &Shape, index: usize, runs: &[ShapeTextRun], out: &mut Vec<Patch>) -> Result<(), SaveRefusal> {
    let held: Vec<usize> = ix.children(paragraph).filter(|&c| ix.els[c].local == "r").collect();
    let (Some(&first), Some(&last)) = (held.first(), held.last()) else { return Ok(()) };
    let plain = stored.body.run_of("");
    // Where the stored fonts don't differ, the model has no list of the runs, and all have the one font.
    let was = |at: usize| stored.body.runs.get(index).and_then(|runs| runs.get(at));
    let lengths: Vec<usize> = match stored.body.runs.get(index) {
        Some(runs) => runs.iter().map(|run| run.text.len()).collect(),
        None => Vec::new(),
    };
    let (mut written, mut at) = (Vec::new(), 0);
    for run in runs {
        let mut end = 0;
        let own = lengths.iter().position(|length| {
            end += length;
            at < end
        }).unwrap_or(0);
        let base = was(own).unwrap_or(&plain);
        let size = if was(own).is_some() { Some(base.size) } else { stored.body.size };
        let font = font_changes(base, run, (size, size_beside(size, run)), false)?;
        write_run(&run_properties(ix, held.get(own).and_then(|&run| ix.child(run, "rPr")), &font), &run.text, &mut written);
        at += run.text.len();
    }
    out.push(((ix.els[first].start, ix.els[last].end), written));
    Ok(())
}

/// The lock on the proportions of the object at `at`.
fn lock_patch(ix: &Index<'_>, at: usize, on: bool, out: &mut Vec<Patch>) -> Result<(), SaveRefusal> {
    let own = ix.children(at).find(|&c| ix.els[c].local.starts_with("nv")).and_then(|nv| {
        ix.children(nv).find(|&c| ix.els[c].local.starts_with("cNv") && ix.els[c].local != "cNvPr")
    }).ok_or_else(|| refuse("The stored object has no locks to change"))?;
    let e = &ix.els[own];
    let tag_of = |e: &El| String::from_utf8_lossy(&ix.source[e.start..e.tag_end]).into_owned();
    if let Some(held) = ix.children(own).find(|&c| ix.els[c].local.ends_with("Locks")) {
        let held = &ix.els[held];
        out.push(((held.start, held.tag_end), with_attributes(&tag_of(held), &[("noChangeAspect", on.then(|| "1".to_owned()))]).into_bytes()));
        return Ok(());
    }
    if !on {
        return Ok(());
    }
    let locks = match e.local.as_str() {
        "cNvPicPr" => "picLocks",
        "cNvCxnSpPr" => "cxnSpLocks",
        "cNvGrpSpPr" => "grpSpLocks",
        "cNvGraphicFramePr" => "graphicFrameLocks",
        _ => "spLocks",
    };
    let locks = format!("<a:{locks} noChangeAspect=\"1\"/>");
    out.push(match e.empty() {
        true => ((e.start, e.end), format!("{}>{locks}</{}>", tag_of(e).trim_end_matches("/>"), e.name).into_bytes()),
        false => ((e.tag_end, e.tag_end), locks.into_bytes()),
    });
    Ok(())
}

/// The drawing part with the stored top-level objects `edits` names rewritten: a deleted one's anchor (or the block of
/// alternatives around it) dropped; a changed one's anchor and its object element (in every alternative alike)
/// written as it is now. Everything else stays byte for byte.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn edit(xml: &XmlPart, edits: &BTreeMap<u32, StoredEdit<'_>>) -> Result<Vec<u8>, SaveRefusal> {
    edit_with_charts(xml, edits, &BTreeMap::new(), &BTreeSet::new(), &shapes::Names::default())
}

/// The attributes of an anchor's `clientData` that change; one that is on is left out, as the file does.
fn client_flags(locked: Option<bool>, prints: Option<bool>) -> Vec<(&'static str, Option<String>)> {
    [("fLocksWithSheet", locked), ("fPrintsWithSheet", prints)].into_iter()
        .filter_map(|(name, on)| Some((name, (!on?).then(|| "0".to_owned())))).collect()
}

/// What the session changed about a chart frame the file holds: its anchor, its `cNvPr` name, or its `hidden` flag.
pub(crate) struct FrameEdit {
    pub anchor: Option<ChartAnchor>,
    pub name: Option<String>,
    pub hidden: Option<bool>,
    /// The alternative text; empty to have none.
    pub description: Option<String>,
    /// The anchor's `editAs`; none inside for the ordinary one.
    pub edit_as: Option<Option<String>>,
    /// Whether the frame prints with the sheet.
    pub prints: Option<bool>,
    /// Whether the sheet's protection covers it.
    pub locked: Option<bool>,
}

/// Like [`edit`], also rewriting the anchors and names of chart frames whose `c:chart` / `cx:chart` relationship id appears in
/// `chart_anchors` (dc-zjsg.14), preserving `editAs` and every other byte of the frame and any alternatives around it.
pub(crate) fn edit_with_charts(
    xml: &XmlPart,
    edits: &BTreeMap<u32, StoredEdit<'_>>,
    chart_anchors: &BTreeMap<String, FrameEdit>,
    deleted_charts: &BTreeSet<String>,
    names: &shapes::Names,
) -> Result<Vec<u8>, SaveRefusal> {
    let ix = index(xml)?;
    let mut patches = Vec::new();
    let mut matched_charts: BTreeSet<String> = BTreeSet::new();
    let mut matched_deleted: BTreeSet<String> = BTreeSet::new();
    for (child, id) in ix.top() {
        let c = &ix.els[child];
        if let Some(edit) = id.and_then(|id| edits.get(&id)) {
            match edit {
                StoredEdit::Deleted => patches.push(((c.start, c.end), Vec::new())),
                StoredEdit::Changed(stored, now) => {
                    let inside = |i: usize| ix.els[i].start >= c.start && ix.els[i].end <= c.end;
                    if now.anchor != stored.anchor {
                        for anchor in (child..ix.els.len()).take_while(|&i| ix.els[i].start < c.end) {
                            if matches!(ix.els[anchor].local.as_str(), "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor") {
                                anchor_patches(&ix, anchor, &now.anchor, &mut patches);
                            }
                        }
                    }
                    if now.edit_as != stored.edit_as {
                        for anchor in (child..ix.els.len()).take_while(|&i| ix.els[i].start < c.end).filter(|&i| ix.els[i].local == "twoCellAnchor") {
                            let e = &ix.els[anchor];
                            let tag = String::from_utf8_lossy(&ix.source[e.start..e.tag_end]);
                            patches.push(((e.start, e.tag_end), with_attributes(&tag, &[("editAs", now.edit_as.clone())]).into_bytes()));
                        }
                    }
                    let flags = client_flags(
                        (now.locked != stored.locked).then_some(now.locked),
                        (now.prints != stored.prints).then_some(now.prints),
                    );
                    if !flags.is_empty() {
                        for client in (child..ix.els.len()).take_while(|&i| ix.els[i].start < c.end).filter(|&i| ix.els[i].local == "clientData") {
                            let e = &ix.els[client];
                            let tag = String::from_utf8_lossy(&ix.source[e.start..e.tag_end]);
                            patches.push(((e.start, e.tag_end), with_attributes(&tag, &flags).into_bytes()));
                        }
                    }
                    for object in ix.objects(now.id).into_iter().filter(|&o| inside(o)) {
                        object_patches(&ix, object, stored, now, names, &mut patches)?;
                        child_patches(&ix, object, stored, now, names, &mut patches)?;
                    }
                }
            }
            continue;
        }
        if chart_anchors.is_empty() && deleted_charts.is_empty() {
            continue;
        }
        // A chart frame whose chart the session moved to another sheet goes (dc-oxh8w.48).
        let gone: BTreeSet<&str> = (child..ix.els.len())
            .take_while(|&i| ix.els[i].start < c.end)
            .filter_map(|i| ix.els[i].chart_rel.as_deref())
            .filter(|rel| deleted_charts.contains(*rel))
            .collect();
        if !gone.is_empty() {
            patches.push(((c.start, c.end), Vec::new()));
            matched_deleted.extend(gone.iter().map(|r| (*r).to_owned()));
            continue;
        }
        let mut found: BTreeSet<&str> = BTreeSet::new();
        for i in (child..ix.els.len()).take_while(|&i| ix.els[i].start < c.end) {
            if let Some(rel) = ix.els[i].chart_rel.as_deref()
                && chart_anchors.contains_key(rel)
            {
                found.insert(rel);
            }
        }
        if found.is_empty() {
            continue;
        }
        if found.len() > 1 {
            return Err(refuse("Multiple chart anchors inside one drawing element are not modelled"));
        }
        let rel = *found.iter().next().unwrap();
        let edit = &chart_anchors[rel];
        let mut patched_anchor = edit.anchor.is_none();
        if let Some(new_anchor) = &edit.anchor {
            for anchor in (child..ix.els.len()).take_while(|&i| ix.els[i].start < c.end) {
                let local = ix.els[anchor].local.as_str();
                if matches!(local, "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor") {
                    let kind_matches = matches!(
                        (local, new_anchor),
                        ("twoCellAnchor", ChartAnchor::TwoCell { .. })
                            | ("oneCellAnchor", ChartAnchor::OneCell { .. })
                            | ("absoluteAnchor", ChartAnchor::Absolute { .. })
                    );
                    if !kind_matches {
                        return Err(refuse("Changing a chart anchor kind is not modelled"));
                    }
                    anchor_patches(&ix, anchor, new_anchor, &mut patches);
                    patched_anchor = true;
                }
            }
        }
        if !patched_anchor {
            return Err(refuse("A chart anchor to rewrite has no supported anchor element"));
        }
        for i in (child..ix.els.len()).take_while(|&i| ix.els[i].start < c.end) {
            let e = &ix.els[i];
            let wanted = match (e.local.as_str(), &edit.edit_as) {
                ("twoCellAnchor", Some(edit_as)) => vec![("editAs", edit_as.clone())],
                ("clientData", _) => client_flags(edit.locked, edit.prints),
                _ => continue,
            };
            if !wanted.is_empty() {
                let tag = String::from_utf8_lossy(&ix.source[e.start..e.tag_end]);
                patches.push(((e.start, e.tag_end), with_attributes(&tag, &wanted).into_bytes()));
            }
        }
        if edit.name.is_some() || edit.hidden.is_some() || edit.description.is_some() {
            let frame = (child..ix.els.len())
                .take_while(|&i| ix.els[i].start < c.end)
                .find(|&i| ix.els[i].local == "graphicFrame")
                .ok_or_else(|| refuse("A chart frame to rewrite has no graphic frame"))?;
            frame_c_nv_pr_patch(&ix, frame, edit.name.as_deref(), None, edit.hidden, edit.description.as_deref(), None, &mut patches)?;
        }
        matched_charts.insert(rel.to_owned());
    }
    if matched_deleted.len() != deleted_charts.len() {
        return Err(refuse("A chart frame to remove was not found in its drawing"));
    }
    if matched_charts.len() != chart_anchors.len() {
        return Err(refuse("A chart anchor to rewrite was not found in its drawing"));
    }
    Ok(apply(ix.source, (0, ix.source.len()), patches))
}

/// The element of the stored object `stored` (at any depth of the original part `xml`) as `now` states it, to be
/// written in a new place: into a group the session made, or out of a group it took apart. One that the part holds in
/// each branch of a block of alternatives (a shape with an equation) goes with its block.
pub(crate) fn element(xml: &XmlPart, stored: &Shape, now: &Shape, remap: &shapes::Names) -> Result<Vec<u8>, SaveRefusal> {
    let ix = index(xml)?;
    let objects = ix.objects(stored.id);
    // The block whose branches hold the object itself.
    let block = |object: usize| {
        ix.els[object].parent.and_then(|branch| ix.els[branch].parent).filter(|&block| ix.els[block].local == "AlternateContent")
    };
    let whole = match objects[..] {
        [] => return Err(refuse("A stored object is not in its drawing")),
        [object] => block(object).unwrap_or(object),
        [first, ..] => block(first).filter(|_| objects.iter().all(|&object| block(object) == block(first)))
            .ok_or_else(|| refuse("A stored object held more than once in its drawing cannot be grouped or ungrouped"))?,
    };
    // Around whole anchors the block has no place among the objects of a group.
    if ix.ancestors(whole).any(|a| ix.els[a].local == "AlternateContent") {
        return Err(refuse("A stored object kept with alternatives cannot be grouped or ungrouped yet"));
    }
    let mut patches = Vec::new();
    for object in objects {
        object_patches(&ix, object, stored, now, remap, &mut patches)?;
        child_patches(&ix, object, stored, now, remap, &mut patches)?;
    }
    let o = &ix.els[whole];
    Ok(apply(ix.source, (o.start, o.end), patches))
}

/// The element of an object that another sheet's drawing stores, for the drawing `to`: what it names by relationships
/// (pictures, links) gets relationships of `to`. `renamed` is the sheet it came along with, as the file calls it, and what
/// the copy of that sheet is called.
pub(crate) fn from_another_drawing(
    package: &crate::opc::Package, out: &mut super::super::author::Changes, from: &str, to: &str, stored: &Shape, now: &Shape,
    remap: &shapes::Names, renamed: Option<(&str, &str)>,
) -> Result<Vec<u8>, SaveRefusal> {
    use super::super::parts;
    if stored.link != now.link {
        return Err(refuse("A copied object whose link was changed cannot be written to another sheet yet"));
    }
    use crate::opc::TargetMode;
    let xml = super::super::strings::read_part(package, from)?;
    let body = element(&xml, stored, now, remap)?;
    // The names the element uses are bound where it stands in its own drawing.
    let mut bound: BTreeMap<String, String> = BTreeMap::new();
    let ix = index(&xml)?;
    let object = ix.objects(stored.id)[0];
    for at in ix.ancestors(object) {
        let tag = String::from_utf8_lossy(&ix.source[ix.els[at].start..ix.els[at].tag_end]);
        for (name, value) in tag_attributes(&tag).into_iter().filter(|(name, _)| *name == "xmlns" || name.starts_with("xmlns:")) {
            bound.entry(name.to_owned()).or_insert_with(|| tag[value].to_owned());
        }
    }
    let names: String = bound.iter().map(|(name, value)| format!(" {name}={value}")).collect();
    let open = format!("<whole{names}>");
    let whole = XmlPart::new(to.to_owned(), [open.as_bytes(), &body, b"</whole>"].concat(), crate::xml::XmlLimits::default());
    let own = package.relationships_of(Some(from));
    let mut patches: Vec<Patch> = Vec::new();
    let mut reader = Reader::new(&whole);
    let mut first = true;
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(start) = event else { continue };
        if span.0 < open.len() {
            continue;
        }
        let tag = String::from_utf8_lossy(&whole.bytes()[span.0..span.1]).into_owned();
        let attributes = tag_attributes(&tag);
        if std::mem::take(&mut first) {
            let missing: String = bound.iter().filter(|(name, _)| !attributes.iter().any(|(held, _)| held == name))
                .map(|(name, value)| format!(" {name}={value}")).collect();
            let at = span.0 + 1 + tag[1..].find(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/')).unwrap_or(0);
            patches.push(((at, at), missing.into_bytes()));
        }
        for (name, value) in attributes {
            let (prefixed, local) = name.split_once(':').map_or((false, name), |(_, local)| (true, local));
            let attribute = start.attributes.iter().find(|own| own.name.local == local && own.name.namespace.is_some() == prefixed);
            let Some(attribute) = attribute else { continue };
            let place = (span.0 + value.start, span.0 + value.end);
            if attribute.name.is(REL, local) && !attribute.value.is_empty() {
                let link = own.and_then(|own| own.items().iter().find(|link| link.id == attribute.value))
                    .ok_or_else(|| refuse("A copied object names a relationship its drawing does not have"))?;
                if !["/image", "/hyperlink"].iter().any(|kind| link.kind.ends_with(kind)) {
                    return Err(refuse("An object with a part of its own cannot be copied to another sheet yet"));
                }
                let id = match &link.resolved {
                    Some(part) if link.mode == TargetMode::Internal && package.part(part).is_some() => parts::ensure_relationship(package, out, to, &link.kind, part)?,
                    _ => parts::ensure_relationship_target(package, out, to, &link.kind, &link.target, link.mode)?,
                };
                patches.push((place, format!("\"{id}\"").into_bytes()));
            } else if local == "textlink"
                && let Some((was, is)) = renamed
                && let Some((sheet, cell)) = attribute.value.rsplit_once('!')
                && calc_doc_model::value::workbook_names_equal(sheet.trim_matches('\'').replace("''", "'").as_str(), was)
            {
                let mut text = Vec::new();
                super::super::text::attribute_value(&format!("{}!{cell}", calc_fml::reference::format_sheet_qualifier(is)), &mut text);
                patches.push((place, text));
            }
        }
    }
    let end = whole.bytes().len() - b"</whole>".len();
    Ok(apply(whole.bytes(), (open.len(), end), patches))
}

/// A stored group's children as `now` holds them (dc-zjsg.4): each child's own element, inside the group's, patched
/// as [`object_patches`] patches an object (a copy's children take their new identities and glue); children the
/// session left alone stay byte for byte. Children added, removed or of another kind are refused.
fn child_patches(
    ix: &Index<'_>,
    group: usize,
    stored: &Shape,
    now: &Shape,
    remap: &shapes::Names,
    out: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    if stored.children == now.children {
        return Ok(());
    }
    if stored.children.len() != now.children.len() || stored.children.iter().zip(&now.children).any(|(s, n)| s.kind != n.kind) {
        return Err(refuse("A stored group whose children were added, removed or replaced is not rewritten (dc-zjsg.4)"));
    }
    for (s, n) in stored.children.iter().zip(&now.children) {
        let inside: Vec<usize> = ix.objects(s.id).into_iter().filter(|&o| ix.ancestors(o).any(|a| a == group)).collect();
        // A shape with an equation is in both branches of its block of alternatives.
        let block = |at: usize| ix.els[at].parent.and_then(|branch| ix.els[branch].parent);
        let once = match inside[..] {
            [_] => true,
            [first, ..] => inside.iter().all(|&at| block(at) == block(first)) && block(first).is_some_and(|at| ix.els[at].local == "AlternateContent"),
            [] => false,
        };
        if !once {
            return Err(refuse("A stored group's child is not held once in it"));
        }
        for at in inside {
            object_patches(ix, at, s, n, remap, out)?;
            child_patches(ix, at, s, n, remap, out)?;
        }
    }
    Ok(())
}

/// The drawing part with its shape anchors put in the order `layout` gives: each stored top-level object's place
/// in the part takes the object next in that order, a new one written where it comes (`new[n]`); what else the
/// part holds (charts, controls) keeps its place; one of `legacy` may be missing. New ones after the last stored one, and `tail`, go at the end.
pub(crate) fn arrange(xml: &XmlPart, layout: &[Slot], legacy: &BTreeSet<u32>, new: &[Vec<u8>], tail: &[u8]) -> Result<Vec<u8>, SaveRefusal> {
    let ix = index(xml)?;
    // Controls and embedded objects may stand in the legacy drawing only, which has no order with this one.
    let held: BTreeSet<u32> = ix.top().iter().filter_map(|&(_, id)| id).collect();
    let layout: Vec<Slot> = layout.iter().copied().filter(|slot| !matches!(slot, Slot::Stored(id) if legacy.contains(id) && !held.contains(id))).collect();
    let stored: BTreeSet<u32> = layout.iter().filter_map(|s| if let Slot::Stored(id) = s { Some(*id) } else { None }).collect();
    let top = ix.top();
    let by_id: BTreeMap<u32, usize> = top.iter().filter_map(|&(c, id)| id.filter(|id| stored.contains(id)).map(|id| (id, c))).collect();
    if by_id.len() != stored.len() {
        return Err(refuse("A stored drawing object to put in order is not in its drawing"));
    }
    let mut patches = Vec::new();
    let mut slots = layout.iter().peekable();
    for &(child, id) in &top {
        if !id.is_some_and(|id| stored.contains(&id)) {
            continue;
        }
        let mut bytes = Vec::new();
        while let Some(Slot::New(n)) = slots.peek() {
            bytes.extend(&new[*n]);
            slots.next();
        }
        if let Some(Slot::Stored(id)) = slots.next() {
            bytes.extend(ix.bytes(by_id[id]));
        }
        let c = &ix.els[child];
        patches.push(((c.start, c.end), bytes));
    }
    let mut rest = Vec::new();
    for slot in slots {
        if let Slot::New(n) = slot {
            rest.extend(&new[*n]);
        }
    }
    rest.extend(tail);
    let root = &ix.els[0];
    if root.empty() {
        return Err(refuse("An empty drawing has nothing to put in order"));
    }
    patches.push(((root.close(), root.close()), rest));
    Ok(apply(ix.source, (0, ix.source.len()), patches))
}

/// One object of a drawing part's order.
pub(crate) enum Placed<'a> {
    /// The shape, picture or control of this identity.
    Object(u32),
    /// The chart whose frame links to one of these relationships.
    Chart(&'a BTreeSet<String>),
}

/// The drawing part with its top-level objects in the order of `order`, those that it does not name over them in the order
/// they have. `missing` are the elements of objects that the part does not hold yet, by their places in `order`.
pub(crate) fn restack(xml: &XmlPart, order: &[Placed<'_>], missing: impl Fn(usize) -> Option<Vec<u8>>) -> Result<Vec<u8>, SaveRefusal> {
    let ix = index(xml)?;
    let top = ix.top();
    let place = |&(child, id): &(usize, Option<u32>)| {
        let end = ix.els[child].end;
        let chart = ix.els[child..].iter().take_while(|e| e.start < end).find_map(|e| e.chart_rel.as_ref());
        order.iter().position(|placed| match placed {
            Placed::Object(own) => chart.is_none() && id == Some(*own),
            Placed::Chart(links) => chart.is_some_and(|link| links.contains(link)),
        })
    };
    let mut all: Vec<(usize, Vec<u8>)> = top.iter().map(|top| (place(top).unwrap_or(order.len()), ix.bytes(top.0).to_vec())).collect();
    for at in 0..order.len() {
        if !all.iter().any(|(held, _)| *held == at) && let Some(element) = missing(at) {
            all.push((at, element));
        }
    }
    all.sort_by_key(|(at, _)| *at);
    let all: Vec<u8> = all.into_iter().flat_map(|(_, bytes)| bytes).collect();
    let Some((&(first, _), rest)) = top.split_first() else {
        return super::super::parts::append_root(xml, &all);
    };
    let span = |child: usize| (ix.els[child].start, ix.els[child].end);
    let mut patches = vec![(span(first), all)];
    patches.extend(rest.iter().map(|&(child, _)| (span(child), Vec::new())));
    Ok(apply(ix.source, (0, ix.source.len()), patches))
}

#[cfg(test)]
mod tests {
    use super::rewrite_c_nv_pr_tag;

    /// dw3 review (c): the attributes are read, not searched for: tabs or newlines between them, and a `descr` or
    /// `title` that holds ` id="` or ` name="`, do not mislead the rename.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rename_tag_reads_attributes_not_substrings() {
        let tag = "<xdr:cNvPr\tid=\"5\"\nname=\"Old\" descr='a id=\"9\" name=\"x\"' title='t id=\"7\"'/>";
        let quoted = "\"New &amp; name\"";
        let renamed = rewrite_c_nv_pr_tag(tag, Some(quoted), Some(12), None, None).unwrap();
        assert_eq!(renamed, "<xdr:cNvPr\tid=\"12\"\nname=\"New &amp; name\" descr='a id=\"9\" name=\"x\"' title='t id=\"7\"'/>");
        // An id inside a description is not the identity, and a missing name is added.
        let tag = "<xdr:cNvPr descr='x id=\"3\"' id=\"4\"/>";
        assert_eq!(rewrite_c_nv_pr_tag(tag, Some("\"N\""), None, None, None).unwrap(), "<xdr:cNvPr descr='x id=\"3\"' id=\"4\" name=\"N\"/>");
        assert_eq!(rewrite_c_nv_pr_tag(tag, Some("\"N\""), Some(8), None, None).unwrap(), "<xdr:cNvPr descr='x id=\"3\"' id=\"8\" name=\"N\"/>");
        let hidden = rewrite_c_nv_pr_tag(tag, None, None, Some(true), None).unwrap();
        assert_eq!(hidden, "<xdr:cNvPr descr='x id=\"3\"' id=\"4\" hidden=\"1\"/>");
        assert_eq!(rewrite_c_nv_pr_tag(tag, None, None, None, Some("\"New\"")).unwrap(), "<xdr:cNvPr descr=\"New\" id=\"4\"/>");
        assert_eq!(rewrite_c_nv_pr_tag("<xdr:cNvPr id=\"4\"/>", None, None, None, Some("\"New\"")).unwrap(), "<xdr:cNvPr id=\"4\" descr=\"New\"/>");
        assert_eq!(rewrite_c_nv_pr_tag(&hidden, None, None, Some(false), None).unwrap(), hidden.replace("hidden=\"1\"", "hidden=\"0\""));
    }

    /// dc-zjsg.14: rewriting chart anchors updates `<xdr:from>`/`<xdr:to>` on both `c:chart` and `mc:AlternateContent`
    /// `cx:chart` frames while keeping `editAs="oneCell"` and every other byte unchanged.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dw5_dc_zjsg_14__chart_anchor_rewrite_preserves_edit_as_and_alternatives() {
        use super::{ChartAnchor, DrawingPoint, XmlPart, edit_with_charts};
        use std::collections::BTreeSet;
        use std::collections::BTreeMap;
        let xdr = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
        let a = "http://schemas.openxmlformats.org/drawingml/2006/main";
        let c = "http://schemas.openxmlformats.org/drawingml/2006/chart";
        let cx = "http://schemas.microsoft.com/office/drawing/2014/chartex";
        let mc = "http://schemas.openxmlformats.org/markup-compatibility/2006";
        let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let xml = format!(
            concat!(
                "<xdr:wsDr xmlns:xdr=\"{xdr}\" xmlns:a=\"{a}\" xmlns:r=\"{rel}\" xmlns:mc=\"{mc}\">",
                "<xdr:twoCellAnchor editAs=\"oneCell\">",
                "<xdr:from><xdr:col>7</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>8</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>",
                "<xdr:to><xdr:col>14</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>19</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>",
                "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"12\" name=\"Column sd\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>",
                "<xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm>",
                "<a:graphic><a:graphicData uri=\"{c}\"><c:chart xmlns:c=\"{c}\" r:id=\"rId2\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/>",
                "</xdr:twoCellAnchor>",
                "<xdr:twoCellAnchor editAs=\"oneCell\">",
                "<xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>19</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>",
                "<xdr:to><xdr:col>7</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>30</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>",
                "<mc:AlternateContent><mc:Choice Requires=\"cx1\" xmlns:cx1=\"http://schemas.microsoft.com/office/drawing/2015/9/8/chartex\">",
                "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"15\" name=\"Waterfall\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>",
                "<a:graphic><a:graphicData uri=\"{cx}\"><cx:chart xmlns:cx=\"{cx}\" r:id=\"rId3\"/></a:graphicData></a:graphic></xdr:graphicFrame>",
                "</mc:Choice><mc:Fallback><xdr:sp/></mc:Fallback></mc:AlternateContent><xdr:clientData/>",
                "</xdr:twoCellAnchor>",
                "</xdr:wsDr>"
            ),
            xdr = xdr, a = a, c = c, cx = cx, mc = mc, rel = rel
        );
        let part = XmlPart::from_bytes("xl/drawings/drawing1.xml", xml.clone().into_bytes());
        let anchors = BTreeMap::from([
            (
                "rId2".to_owned(),
                ChartAnchor::TwoCell {
                    from: DrawingPoint { column: 7, column_offset: 0, row: 8, row_offset: 0 },
                    to: DrawingPoint { column: 14, column_offset: 0, row: 17, row_offset: 0 },
                },
            ),
            (
                "rId3".to_owned(),
                ChartAnchor::TwoCell {
                    from: DrawingPoint { column: 0, column_offset: 0, row: 19, row_offset: 0 },
                    to: DrawingPoint { column: 7, column_offset: 0, row: 28, row_offset: 127000 },
                },
            ),
        ]);
        let frames = |m: BTreeMap<String, ChartAnchor>| -> BTreeMap<String, super::FrameEdit> {
            m.into_iter().map(|(k, a)| (k, super::FrameEdit { anchor: Some(a), name: None, hidden: None, description: None, edit_as: None, prints: None, locked: None })).collect()
        };
        let out = String::from_utf8(edit_with_charts(&part, &BTreeMap::new(), &frames(anchors), &BTreeSet::new(), &super::shapes::Names::default()).unwrap()).unwrap();
        let expected = xml
            .replace("<xdr:row>19</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>", "<xdr:row>17</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>")
            .replace("<xdr:row>30</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>", "<xdr:row>28</xdr:row><xdr:rowOff>127000</xdr:rowOff></xdr:to>");
        assert_eq!(out, expected);
        // A missing relationship id is refused rather than silently skipped.
        let missing = BTreeMap::from([(
            "rId99".to_owned(),
            ChartAnchor::TwoCell {
                from: DrawingPoint::default(),
                to: DrawingPoint::default(),
            },
        )]);
        assert!(edit_with_charts(&part, &BTreeMap::new(), &frames(missing), &BTreeSet::new(), &super::shapes::Names::default()).is_err());
    }
}
