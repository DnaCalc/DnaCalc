//! The workbook part: the inverse of [`crate::xlsb::workbook`]. Formulas name sheets, names and functions by their
//! place in this part's lists, so a list never loses or reorders a record that a formula may name: a deleted name
//! stays without a formula, as Excel keeps a name that formulas use and nobody defined, and what is new comes last.

use super::super::encode::Missing;
use super::super::formula::{Origin, SupBook, Xti};
use super::super::parts::Shared;
use super::super::workbook::{
    BRT_BOOK_VIEW, BRT_BUNDLE_SH, BRT_CALC_PROP, BRT_EXTERN_SHEET, BRT_NAME, BRT_SUP_SELF, BRT_WB_PROP, Book,
};
use super::super::write::{Span, spans};
use super::formulas::{Formulas, Place, Tokens};
use super::sheet::put_formula;
use super::{Body, Node, Written};

const BEGIN_EXTERNALS: u16 = 353;
const END_EXTERNALS: u16 = 354;
const END_SHEETS: u16 = 144;
const END_FUNCTION_GROUPS: u16 = 666;
const USER_VIEW: u16 = 397;
const AC_BEGIN: u16 = 37;
const AC_END: u16 = 38;

/// A record of the list of names.
struct Slot {
    /// The name of the opened file it was, by its place in the list.
    held: Option<usize>,
    /// What the workbook says of it now.
    node: Option<Node>,
    /// The body of a name that no `definedName` lists, or of one that is deleted.
    own: Option<Vec<u8>>,
}

/// The workbook part of a save.
pub(super) struct Workbook<'a> {
    part: &'a [u8],
    spans: Vec<Span>,
    book: &'a Book,
    old: Node,
    new: Node,
    /// The tab that each sheet of the opened file has now.
    tabs: Vec<Option<u32>>,
    names: Vec<Slot>,
    xti: Vec<Xti>,
    /// Whether the workbook holds a VBA project.
    vba: bool,
}

fn children<'n>(node: &'n Node, list: &str) -> &'n [Node] {
    node.child(list).map_or(&[], |list| &list.children)
}

/// The string field at `at` of a record's body, with its length, `None` past the body's end.
fn string_end(body: &[u8], at: usize) -> Option<usize> {
    let count = u32::from_le_bytes(body.get(at..at + 4)?.try_into().ok()?);
    let end = if count == u32::MAX { at + 4 } else { at + 4 + count as usize * 2 };
    (end <= body.len()).then_some(end)
}

impl<'a> Workbook<'a> {
    pub(super) fn new(part: &'a [u8], book: &'a Book, old: &[u8], new: &[u8], vba: bool) -> Written<Self> {
        let (old, new) = (Node::document(old)?, Node::document(new)?);
        let ids = |node: &Node| -> Written<Vec<u32>> {
            children(node, "sheets").iter().map(|sheet| Ok(sheet.number("sheetId")?.ok_or("a sheet without its id")?)).collect()
        };
        let (before, after) = (ids(&old)?, ids(&new)?);
        let tabs: Vec<Option<u32>> =
            before.iter().map(|id| after.iter().position(|other| other == id).map(|tab| tab as u32)).collect();
        let mut out = Workbook { part, spans: spans(part)?, book, tabs, names: Vec::new(), xti: Vec::new(), old, new, vba };
        out.xti = book.xti.iter().map(|xti| out.moved(*xti)).collect();
        out.place_names()?;
        Ok(out)
    }

    /// Whether what a formula names by its place may be another than before.
    pub(super) fn moves(&self) -> bool {
        let list = |node: &Node, name: &str| children(node, name).to_vec();
        ["sheets", "definedNames"].iter().any(|name| {
            let (old, new) = (list(&self.old, name), list(&self.new, name));
            // What is only added has a place of its own.
            old.iter().any(|item| !new.contains(item))
        })
    }

    /// The tab of the sheet whose relationship has the id `id`.
    pub(super) fn tab_of(&self, id: &str) -> Option<u32> {
        children(&self.new, "sheets").iter().position(|sheet| sheet.get("r:id") == Some(id)).map(|tab| tab as u32)
    }

    fn moved(&self, xti: Xti) -> Xti {
        use super::super::workbook::Link;
        let own = matches!(self.book.links.get(xti.supbook as usize), Some(Link::This | Link::Same));
        if !own || xti.first < 0 || xti.last < xti.first {
            return xti;
        }
        let now = (xti.first..=xti.last).filter_map(|tab| *self.tabs.get(tab as usize)?);
        let (first, last) = now.fold((i32::MAX, -1), |(first, last), tab| (first.min(tab as i32), last.max(tab as i32)));
        // -1 is a sheet that is deleted.
        if last < 0 { Xti { first: -1, last: -1, ..xti } } else { Xti { first, last, ..xti } }
    }

    /// Finds the record of each name.
    fn place_names(&mut self) -> Written<()> {
        let scope = |node: &Node| node.number::<u32>("localSheetId");
        let fold = |node: &Node| node.get("name").unwrap_or_default().to_lowercase();
        let mut held: Vec<(&Node, usize)> = Vec::new();
        let mut listed = children(&self.old, "definedNames").iter();
        for (at, name) in self.book.names.iter().enumerate() {
            if name.listed() {
                held.push((listed.next().ok_or("a name that the workbook doesn't list")?, at));
            }
        }
        let mut wanted: Vec<Option<&Node>> = children(&self.new, "definedNames").iter().map(Some).collect();
        let mut found: Vec<Option<Node>> = vec![None; self.book.names.len()];
        let now = |node: &Node| -> Written<Option<Option<u32>>> {
            Ok(match scope(node)? {
                None => Some(None),
                // A name of a deleted sheet goes with it.
                Some(tab) => self.tabs.get(tab as usize).copied().flatten().map(Some),
            })
        };
        let mut left = Vec::new();
        for (node, at) in held {
            let place = now(node)?;
            let same = wanted.iter().position(|other| {
                other.is_some_and(|other| fold(other) == fold(node) && scope(other).ok() == place)
            });
            match same {
                Some(same) => found[at] = wanted[same].take().cloned(),
                None => left.push((node, place, at)),
            }
        }
        // A name that says the same under another spelling was renamed.
        for (node, place, at) in left {
            let same = wanted
                .iter()
                .position(|other| other.is_some_and(|other| other.text == node.text && scope(other).ok() == place));
            if let Some(same) = same {
                found[at] = wanted[same].take().cloned();
            }
        }
        let records: Vec<Vec<u8>> =
            self.spans.iter().filter(|span| span.kind == BRT_NAME).map(|span| self.part[span.body..span.end].to_vec()).collect();
        if records.len() != found.len() {
            return Err("the records of names".to_owned());
        }
        let mut slots: Vec<Slot> = Vec::new();
        let mut free = Vec::new();
        for (at, (node, record)) in found.into_iter().zip(records).enumerate() {
            let name = &self.book.names[at];
            let own = match (&node, name.listed()) {
                (Some(_), _) => None,
                (None, true) => {
                    let tab = name.scope.map(|tab| self.tabs.get(tab as usize).copied().flatten());
                    free.push((at, name.name.clone(), tab.flatten()));
                    Some(Vec::new())
                }
                (None, false) => {
                    let mut record = record;
                    if let Some(tab) = name.scope {
                        let now = self.tabs.get(tab as usize).copied().flatten().unwrap_or(u32::MAX);
                        record[5..9].copy_from_slice(&now.to_le_bytes());
                    }
                    Some(record)
                }
            };
            slots.push(Slot { held: Some(at), node, own });
        }
        for node in wanted.into_iter().flatten() {
            // A name that formulas used before anybody defined it has its record.
            let own = |slot: &Slot| {
                let Some(name) = slot.held.map(|held| &self.book.names[held]) else { return false };
                slot.node.is_none()
                    && !name.future_function()
                    && name.rgce.is_empty()
                    && name.flags & 0xE == 0
                    && name.scope.is_none()
                    && scope(node) == Ok(None)
                    && name.name.to_lowercase() == fold(node)
            };
            match slots.iter_mut().find(|slot| own(slot)) {
                Some(slot) => (slot.node, slot.own) = (Some(node.clone()), None),
                None => slots.push(Slot { held: None, node: Some(node.clone()), own: None }),
            }
        }
        // No two records have one name: a deleted name may have the name of another by now.
        let mut taken: std::collections::BTreeSet<(String, Option<u32>)> = std::collections::BTreeSet::new();
        for slot in &slots {
            if let Some(node) = &slot.node {
                taken.insert((fold(node).trim_start_matches("_xlnm.").to_owned(), scope(node)?));
            } else if let Some(held) = slot.held.map(|held| &self.book.names[held]).filter(|held| !held.listed()) {
                taken.insert((held.name.to_lowercase(), held.scope));
            }
        }
        for (at, name, tab) in free {
            let mut own = name.clone();
            let mut next = 1;
            while !taken.insert((own.to_lowercase(), tab)) {
                own = format!("{name}_{next}");
                next += 1;
            }
            slots[at].own = Some(undefined(&own, tab, 1));
        }
        self.names = slots;
        Ok(())
    }

    /// Lists what a formula names for the first time.
    pub(super) fn add(&mut self, missing: &Missing, shared: &mut Shared) -> Written<()> {
        match missing {
            Missing::Function(name) => {
                if name.starts_with('_') && name.contains('.') {
                    return Err(format!("the function {name}"));
                }
                // fHidden, fFunc, fOB and fProc, as Excel lists a macro that formulas call. Excel refuses a file with
                // one and without a VBA project; there the function is a name that nobody defines.
                let flags = if self.vba { 0x0F } else { 1 };
                self.names.push(Slot { held: None, node: None, own: Some(undefined(name, None, flags)) });
                shared.names.push(super::super::formula::NameRef { name: name.clone(), sheet: None });
            }
            Missing::Name(name) => {
                let function = calc_catalogue::strip_ascii_prefix(name, "_xlfn.").is_some();
                // The names that a LET or a LAMBDA gives.
                let future = function || calc_catalogue::strip_ascii_prefix(name, "_xlpm.").is_some();
                if !future && name.starts_with('_') && name.contains('.') {
                    return Err(format!("the name {name}"));
                }
                let own = if future {
                    let mut body = Body::default();
                    // fHidden, fFunc, fProc and fFutureFunction, or fHidden, fProc, fCalcExp and fFutureFunction; the
                    // formula #NAME?.
                    body.u32(if function { 0x0002_000B } else { 0x0002_0019 }).u8(0).u32(u32::MAX).wide(name);
                    put_formula(&mut body, &(vec![0x1C, 0x1D], Vec::new()));
                    for _ in 0..5 {
                        body.nullable(None);
                    }
                    body.0
                } else {
                    undefined(name, None, 1)
                };
                self.names.push(Slot { held: None, node: None, own: Some(own) });
                shared.names.push(super::super::formula::NameRef { name: name.clone(), sheet: None });
            }
            Missing::Sheets(first, last) => {
                let own = shared.supbooks.iter().position(|book| matches!(book, SupBook::This)).unwrap_or_else(|| {
                    shared.supbooks.push(SupBook::This);
                    shared.supbooks.len() - 1
                });
                let xti = Xti { supbook: own as u32, first: *first as i32, last: *last as i32 };
                self.xti.push(xti);
                shared.xti.push(xti);
            }
        }
        Ok(())
    }

    /// The formulas of names, which a formula of theirs may need something new for.
    pub(super) fn formulas(&self) -> Vec<(Option<u32>, String)> {
        let held: Vec<&str> = children(&self.old, "definedNames").iter().map(|node| node.text.as_str()).collect();
        let nodes = self.names.iter().filter_map(|slot| slot.node.as_ref());
        nodes
            .filter(|node| !held.contains(&node.text.as_str()))
            .map(|node| (node.number("localSheetId").unwrap_or(None), node.text.clone()))
            .collect()
    }

    /// The part. Without `formulas` the names have no formula of their own: enough to read the lists from.
    pub(super) fn write(&self, formulas: Option<&Formulas<'_>>) -> Written<Vec<u8>> {
        let known = ["fileVersion", "fileSharing", "workbookPr", "AlternateContent", "workbookProtection", "bookViews", "sheets",
            "externalReferences", "definedNames", "functionGroups", "calcPr", "extLst"];
        self.new.only(&[], &known)?;
        let changed = |name: &str| self.old.child(name) != self.new.child(name);
        for name in ["fileVersion", "fileSharing", "workbookProtection", "externalReferences", "functionGroups", "extLst"] {
            if changed(name) {
                return Err(format!("a change of {name}"));
            }
        }
        let moved = self.tabs.iter().enumerate().any(|(tab, now)| *now != Some(tab as u32));
        if moved && self.spans.iter().any(|span| span.kind == USER_VIEW) {
            return Err("moved or deleted sheets beside custom views".to_owned());
        }
        let mut out = Vec::with_capacity(self.part.len() + 1024);
        let find = |kind: u16| self.spans.iter().position(|span| span.kind == kind);
        let calculation = find(BRT_CALC_PROP);
        // What leads into the calculation's record: new names go before it.
        // In a part without that record they go after the last of the lists that come before it.
        let lists = [BRT_NAME, END_EXTERNALS, END_FUNCTION_GROUPS, END_SHEETS];
        let after_lists = || Some(lists.iter().find_map(|kind| self.spans.iter().rposition(|span| span.kind == *kind))? + 1);
        let mut before = calculation.or_else(after_lists).ok_or("no list of sheets")?;
        while before > 0 && self.spans[before - 1].kind == AC_END {
            before = self.spans[..before].iter().rposition(|span| span.kind == AC_BEGIN).ok_or("alternate content")?;
        }
        let last_name = self.spans.iter().rposition(|span| span.kind == BRT_NAME);
        let first_name = find(BRT_NAME).unwrap_or(before);
        let links = find(BEGIN_EXTERNALS);
        let (mut names, mut views, mut sheets) = (self.names.iter(), 0, false);
        for (at, span) in self.spans.iter().enumerate() {
            if at == first_name && links.is_none() && !self.xti.is_empty() {
                out.extend(Body::default().record(BEGIN_EXTERNALS));
                self.externals(&mut out);
                out.extend(Body::default().record(END_EXTERNALS));
            }
            if at == before && last_name.is_none() {
                for slot in names.by_ref() {
                    self.name(&mut out, slot, formulas)?;
                }
            }
            if at == before
                && calculation.is_none()
                && let Some(properties) = self.new.child("calcPr")
            {
                out.extend(calculation_properties(properties, &[])?);
            }
            let held = &self.part[span.start..span.end];
            let body = &self.part[span.body..span.end];
            match span.kind {
                BRT_NAME => {
                    self.name(&mut out, names.next().ok_or("a name")?, formulas)?;
                    if Some(at) == last_name {
                        for slot in names.by_ref() {
                            self.name(&mut out, slot, formulas)?;
                        }
                    }
                }
                BRT_EXTERN_SHEET => self.externals(&mut out),
                // Links to other files alone: the sheets of this workbook come with them.
                END_EXTERNALS if find(BRT_EXTERN_SHEET).is_none() && !self.xti.is_empty() => {
                    self.externals(&mut out);
                    out.extend_from_slice(held);
                }
                BRT_BUNDLE_SH if changed("sheets") => {
                    if !std::mem::replace(&mut sheets, true) {
                        for sheet in children(&self.new, "sheets") {
                            out.extend(bundle(sheet)?);
                        }
                    }
                }
                BRT_BOOK_VIEW if changed("bookViews") => {
                    let (before, after) = (children(&self.old, "bookViews"), children(&self.new, "bookViews"));
                    if before.len() != after.len() {
                        return Err("another number of windows".to_owned());
                    }
                    out.extend(if before[views] == after[views] { held.to_vec() } else { window(&after[views], body)? });
                    views += 1;
                }
                BRT_CALC_PROP if changed("calcPr") => {
                    out.extend(calculation_properties(self.new.child("calcPr").ok_or("no calcPr")?, body)?);
                }
                BRT_WB_PROP if changed("workbookPr") => {
                    out.extend(properties(self.new.child("workbookPr").ok_or("no workbookPr")?, body)?);
                }
                _ => out.extend_from_slice(held),
            }
        }
        Ok(out)
    }

    /// The sheets that formulas name, after a link to this workbook where the opened file had none.
    fn externals(&self, out: &mut Vec<u8>) {
        if self.xti.iter().any(|xti| xti.supbook as usize == self.book.links.len()) {
            out.extend(Body::default().record(BRT_SUP_SELF));
        }
        let mut body = Body::default();
        body.u32(self.xti.len() as u32);
        for xti in &self.xti {
            body.u32(xti.supbook).u32(xti.first as u32).u32(xti.last as u32);
        }
        out.extend(body.record(BRT_EXTERN_SHEET));
    }

    fn name(&self, out: &mut Vec<u8>, slot: &Slot, formulas: Option<&Formulas<'_>>) -> Written<()> {
        let record = |body: Vec<u8>| Body(body).record(BRT_NAME);
        let Some(node) = &slot.node else {
            out.extend(record(slot.own.clone().ok_or("a name of nothing")?));
            return Ok(());
        };
        node.only(
            &[
                "name", "comment", "description", "help", "localSheetId", "hidden", "function", "vbProcedure", "xlm",
                "functionGroupId", "shortcutKey", "publishToServer", "workbookParameter",
            ],
            &[],
        )?;
        let held = slot.held.map(|held| &self.book.names[held]);
        let scope = node.number::<u32>("localSheetId")?;
        let name = node.get("name").ok_or("a name without its name")?;
        let (name, built_in) = name.strip_prefix("_xlnm.").map_or((name, false), |name| (name, true));
        let was: Option<Tokens> = held.filter(|held| !held.rgce.is_empty()).map(|held| (held.rgce.clone(), held.rgcb.clone()));
        let tokens = match formulas {
            Some(formulas) => {
                let formulas = Formulas { shared: formulas.shared, sheet: scope };
                let origin = Origin::default();
                formulas
                    .tokens(&node.text, origin, was.as_ref().map(|was| (was, origin)), Place::Name)
                    .map_err(|why| format!("the name {name}: {why}"))?
            }
            // #NAME?, so that the name counts as defined.
            None => was.clone().unwrap_or((vec![0x1C, 0x1D], Vec::new())),
        };
        let procedure = node.flag("vbProcedure", false) || node.flag("xlm", false);
        let mut flags = 0u32;
        for (name, bit) in
            [("hidden", 0), ("function", 1), ("vbProcedure", 2), ("publishToServer", 15), ("workbookParameter", 16)]
        {
            flags |= u32::from(node.flag(name, false)) << bit;
        }
        flags |= u32::from(procedure) << 3 | u32::from(built_in) << 5;
        flags |= (node.number::<u32>("functionGroupId")?.unwrap_or(0) & 0x1FF) << 6;
        // fCalcExp says that the formula calls a function that gives an array: as it was while the formula is.
        if let (Some(held), Some(was)) = (held, &was)
            && was.0.len() == tokens.0.len()
        {
            flags |= held.flags & 1 << 4;
        }
        let mut body = Body::default();
        let key = node.get("shortcutKey").and_then(|key| key.bytes().next()).unwrap_or(0);
        body.u32(flags).u8(key).u32(scope.unwrap_or(u32::MAX)).wide(name);
        put_formula(&mut body, &tokens);
        body.nullable(node.get("comment"));
        if procedure {
            body.nullable(None).nullable(node.get("description")).nullable(node.get("help")).nullable(None);
        }
        out.extend(body.record(BRT_NAME));
        Ok(())
    }

    /// Converts the written part again and compares it with the planned one.
    pub(super) fn verify(&self, again: &[u8]) -> Written<()> {
        match tidy(Node::document(again)?).difference(&tidy(self.new.clone())) {
            None => Ok(()),
            Some(difference) => Err(difference),
        }
    }
}

/// The body of a name without a formula: one that formulas use and nobody defines, which Excel hides (flags 1).
fn undefined(name: &str, scope: Option<u32>, flags: u32) -> Vec<u8> {
    let mut body = Body::default();
    body.u32(flags).u8(0).u32(scope.unwrap_or(u32::MAX)).wide(name).u32(0).u32(0).nullable(None);
    body.0
}

fn bundle(sheet: &Node) -> Written<Vec<u8>> {
    sheet.only(&["name", "sheetId", "state", "r:id"], &[])?;
    let mut body = Body::default();
    body.u32(sheet.one_of("state", &["visible", "hidden", "veryHidden"])?.unwrap_or(0) as u32);
    body.u32(sheet.number("sheetId")?.ok_or("a sheet without its id")?);
    body.wide(sheet.get("r:id").ok_or("a sheet without its part")?).wide(sheet.get("name").ok_or("a sheet without its name")?);
    Ok(body.record(BRT_BUNDLE_SH))
}

fn window(view: &Node, held: &[u8]) -> Written<Vec<u8>> {
    view.only(
        &[
            "xWindow", "yWindow", "windowWidth", "windowHeight", "tabRatio", "firstSheet", "activeTab", "visibility",
            "minimized", "showHorizontalScroll", "showVerticalScroll", "showSheetTabs", "autoFilterDateGrouping", "xr2:uid",
        ],
        &[],
    )?;
    let mut body = Body::default();
    for name in ["xWindow", "yWindow"] {
        body.u32(view.number::<i32>(name)?.unwrap_or(0) as u32);
    }
    for (name, absent) in [("windowWidth", 0), ("windowHeight", 0), ("tabRatio", 600), ("firstSheet", 0), ("activeTab", 0)] {
        body.u32(view.number::<u32>(name)?.unwrap_or(absent));
    }
    let mut flags = held.get(28).copied().unwrap_or(0) & 0x80;
    flags |= view.one_of("visibility", &["visible", "hidden", "veryHidden"])?.unwrap_or(0) as u8;
    for (name, bit, absent) in [
        ("minimized", 2, false),
        ("showHorizontalScroll", 3, true),
        ("showVerticalScroll", 4, true),
        ("showSheetTabs", 5, true),
        ("autoFilterDateGrouping", 6, true),
    ] {
        flags |= u8::from(view.flag(name, absent)) << bit;
    }
    body.u8(flags);
    body.0.extend_from_slice(held.get(29..).unwrap_or_default());
    Ok(body.record(BRT_BOOK_VIEW))
}

fn calculation_properties(node: &Node, held: &[u8]) -> Written<Vec<u8>> {
    node.only(
        &[
            "calcId", "calcMode", "fullCalcOnLoad", "refMode", "iterate", "iterateCount", "iterateDelta", "fullPrecision",
            "calcCompleted", "calcOnSave", "concurrentCalc", "concurrentManualCount", "forceFullCalc",
        ],
        &[],
    )?;
    let mut body = Body::default();
    body.u32(node.number("calcId")?.unwrap_or(0));
    body.u32(match node.get("calcMode").unwrap_or("auto") {
        "manual" => 0,
        "auto" => 1,
        "autoNoTable" => 2,
        other => return Err(format!("the calculation mode {other}")),
    });
    body.u32(node.number("iterateCount")?.unwrap_or(100)).f64(node.number("iterateDelta")?.unwrap_or(0.001));
    let threads = node.number::<u32>("concurrentManualCount")?;
    let was = held.get(20..24).map_or(1, |b| u32::from_le_bytes(b.try_into().expect("four bytes")));
    body.u32(threads.unwrap_or(was));
    let was = held.get(24..26).map_or(0, |b| u16::from_le_bytes(b.try_into().expect("two bytes")));
    let mut flags = was & !0x1FF | u16::from(threads.is_some()) << 7;
    flags |= u16::from(node.get("refMode") != Some("R1C1")) << 1;
    for (name, bit, absent) in [
        ("fullCalcOnLoad", 0, false),
        ("iterate", 2, false),
        ("fullPrecision", 3, true),
        ("calcOnSave", 5, true),
        ("concurrentCalc", 6, true),
        ("forceFullCalc", 8, false),
    ] {
        flags |= u16::from(node.flag(name, absent)) << bit;
    }
    flags |= u16::from(!node.flag("calcCompleted", true)) << 4;
    Ok(body.u16(flags).record(BRT_CALC_PROP))
}

/// The workbook's properties, of which a change writes the date system and the switches with one bit.
fn properties(node: &Node, held: &[u8]) -> Written<Vec<u8>> {
    let end = string_end(held, 8).ok_or("a short BrtWbProp")?;
    let mut flags = u32::from_le_bytes(held.get(..4).ok_or("a short BrtWbProp")?.try_into().expect("four bytes"));
    for (name, bit, absent, inverse) in [
        ("date1904", 0, false, false),
        ("showBorderUnselectedTables", 2, true, true),
        ("filterPrivacy", 3, false, false),
        ("promptedSolutions", 4, false, false),
        ("showInkAnnotation", 5, true, false),
        ("backupFile", 6, false, false),
        ("saveExternalLinkValues", 7, true, true),
        ("publishItems", 11, false, false),
        ("checkCompatibility", 12, false, false),
        ("autoCompressPictures", 16, true, false),
        ("refreshAllConnections", 18, false, false),
    ] {
        let on = node.flag(name, absent) != inverse;
        flags = flags & !(1 << bit) | u32::from(on) << bit;
    }
    let mut body = Body::default();
    body.u32(flags);
    body.0.extend_from_slice(&held[4..8]);
    match node.get("codeName") {
        Some(name) => _ = body.wide(name),
        None => body.0.extend_from_slice(&held[8..end]),
    }
    body.0.extend_from_slice(&held[end..]);
    Ok(body.record(BRT_WB_PROP))
}

/// A workbook part as the conversion says it: without what stands for a default, its names in one order.
fn tidy(mut node: Node) -> Node {
    let defaults: &[(&str, &str)] = match node.name.as_str() {
        "sheet" => &[("state", "visible")],
        "definedName" => &[
            ("hidden", "0"), ("function", "0"), ("vbProcedure", "0"), ("xlm", "0"), ("publishToServer", "0"),
            ("workbookParameter", "0"), ("comment", ""), ("functionGroupId", "0"),
        ],
        "workbookView" => &[
            ("tabRatio", "600"), ("firstSheet", "0"), ("activeTab", "0"), ("visibility", "visible"), ("minimized", "0"),
            ("showHorizontalScroll", "1"), ("showVerticalScroll", "1"), ("showSheetTabs", "1"),
            ("autoFilterDateGrouping", "1"),
        ],
        "calcPr" => &[
            ("calcId", "0"), ("calcMode", "auto"), ("fullCalcOnLoad", "0"), ("refMode", "A1"), ("iterate", "0"), ("iterateCount", "100"),
            ("iterateDelta", "0.001"), ("fullPrecision", "1"), ("calcCompleted", "1"), ("calcOnSave", "1"), ("concurrentCalc", "1"),
            ("forceFullCalc", "0"),
        ],
        "workbookPr" => &[("date1904", "0")],
        _ => &[],
    };
    node.attributes.retain(|name, value| !defaults.contains(&(name.as_str(), value.as_str())));
    node.children = node.children.into_iter().map(tidy).collect();
    node.children.retain(|child| !(child.name == "definedNames" && child.children.is_empty()));
    if node.name == "definedNames" {
        node.children.sort_by_key(|name| {
            (name.get("name").unwrap_or_default().to_lowercase(), name.get("localSheetId").map(str::to_owned))
        });
    }
    node
}
