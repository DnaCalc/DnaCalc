//! What Excel showed for the controls of Microsoft's list, from the files of `tools/excel-ribbon-capture`.
//!
//! `labels.tsv` has the caption Excel gives an identifier, `states.tsv` whether it is visible with each kind of
//! selection, and `ribbon.jsonl` every element drawn: its name, its key tip, its place and, for most
//! commands, its identifier. An entry of a menu has no identifier there, so it is found by the keys of its menu
//! and its name. What is drawn counts for more than what a label says: Excel names one place `Unmerge Cells`
//! where its label is `Split Cells...`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::Value;

use super::{Line, PUBLISHED, lines};

/// One element Excel drew.
struct Element {
    context: String,
    tab: String,
    menu: String,
    depth: i64,
    name: String,
    id: String,
    kind: String,
    /// The keys after Alt, one entry for each place on the way.
    keys: Vec<String>,
    top: i64,
    height: i64,
}

/// What was observed of one place.
#[derive(Clone, Default)]
struct Observed {
    caption: Option<String>,
    /// All keys from Alt.
    keys: Vec<String>,
    look: Option<&'static str>,
}

struct Capture {
    labels: BTreeMap<String, String>,
    visible: BTreeMap<(String, String), bool>,
    elements: Vec<Element>,
}

fn table(path: &Path) -> Result<Vec<Vec<String>>, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(text.trim_start_matches('\u{feff}').lines().skip(1).map(|line| line.split('\t').map(str::to_owned).collect()).collect())
}

/// A name as text to compare and to show: Excel writes some with odd spaces and hyphens.
fn plain(name: &str) -> String {
    let text: String = name.chars().filter(|each| !matches!(each, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'))
        .map(|each| match each { '\u{2011}' => '-', '\u{2026}' => '…', each if each.is_whitespace() => ' ', each => each }).collect();
    text.replace('…', "...").split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

impl Capture {
    fn read(folder: &Path) -> Result<Self, String> {
        let labels = table(&folder.join("labels.tsv"))?.into_iter()
            .filter(|row| row.len() > 2 && row[1] == "True" && !plain(&row[2]).is_empty())
            .map(|row| (row[0].clone(), plain(&row[2])))
            .collect();
        let visible = table(&folder.join("states.tsv"))?.into_iter().filter(|row| row.len() > 2 && !row[2].is_empty())
            .map(|row| ((row[0].clone(), row[1].clone()), row[2] == "True"))
            .collect();
        let path = folder.join("ribbon.jsonl");
        let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut elements = Vec::new();
        for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let row: Value = serde_json::from_str(line).map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))?;
            let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
            let place = |at: usize| row["place"][at].as_f64().unwrap_or_default() as i64;
            elements.push(Element {
                context: text("context"),
                tab: text("tab"),
                menu: text("menu"),
                depth: row["depth"].as_i64().unwrap_or_default(),
                name: plain(&text("name")),
                id: text("id"),
                kind: text("type"),
                keys: text("keytip").strip_prefix("Alt, ")
                    .map(|keys| keys.split(", ").map(str::to_uppercase).collect()).unwrap_or_default(),
                top: place(1),
                height: place(3),
            });
        }
        Ok(Self { labels, visible, elements })
    }
}

/// The children of the row at `parent`: the rows one step deeper before the next row that is not inside it.
fn children(lines: &[Line<'_>], parent: usize) -> Vec<usize> {
    let depth = |at: usize| lines[at].columns[1].parse::<usize>().unwrap_or(0);
    (parent + 1..lines.len())
        .take_while(|at| lines[*at].columns[0] == lines[parent].columns[0] && depth(*at) > depth(parent))
        .filter(|at| depth(*at) == depth(parent) + 1)
        .collect()
}

struct Matching<'a> {
    capture: &'a Capture,
    lines: &'a [Line<'a>],
    found: Vec<Observed>,
    report: String,
}

impl Matching<'_> {
    fn id(&self, at: usize) -> &str {
        self.lines[at].columns[2]
    }

    fn label(&self, at: usize) -> Option<&String> {
        self.capture.labels.get(self.id(at))
    }

    /// A drawn tab: its groups by name, and in each group its controls by identifier or name.
    fn tab(&mut self, at: usize, context: &str, name: &str) {
        let drawn: Vec<&Element> = self.capture.elements.iter()
            .filter(|each| each.context == context && each.tab == name && each.depth >= 0 && each.menu.is_empty())
            .skip_while(|each| each.name != "Lower Ribbon")
            .collect();
        // The first group is the tab itself; the groups inside it hold the controls.
        let Some(whole) = drawn.iter().find(|each| each.kind == "Group" && !each.keys.is_empty()) else { return };
        let keys = whole.keys.clone();
        let mut groups: Vec<(&Element, Vec<&Element>)> = Vec::new();
        for each in drawn.iter().skip_while(|each| each.keys != whole.keys).skip(1).take_while(|each| each.depth > whole.depth) {
            if each.depth == whole.depth + 1 {
                groups.push((*each, Vec::new()));
            } else if let Some((_, held)) = groups.last_mut() {
                held.push(*each);
            }
        }
        self.found[at] = Observed { caption: Some(name.to_owned()), keys: keys.clone(), look: None };
        // Two groups can have one name; the one with these controls is meant, so the best pairs go first.
        let own = children(self.lines, at);
        let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
        for group in &own {
            let controls = children(self.lines, *group);
            for (index, (head, held)) in groups.iter().enumerate() {
                let shared = controls.iter().filter(|child| held.iter().any(|each| is(&each.id, self.id(**child)))).count();
                if shared > 0 || Some(&head.name) == self.label(*group) {
                    pairs.push((shared, *group, index));
                }
            }
        }
        pairs.sort_by_key(|(shared, group, index)| (std::cmp::Reverse(*shared), *group, *index));
        let mut taken = BTreeSet::new();
        let mut placed = BTreeSet::new();
        for (_, group, index) in pairs {
            if placed.contains(&group) || !taken.insert(index) {
                continue;
            }
            placed.insert(group);
            let (head, held) = &groups[index];
            self.found[group].caption = Some(head.name.clone());
            self.group(group, head, held, &keys);
        }
        for group in own.into_iter().filter(|group| !placed.contains(group)) {
            self.found[group].look = Some("h");
        }
        for (index, (head, _)) in groups.iter().enumerate() {
            if !taken.contains(&index) {
                let _ = writeln!(self.report, "not in the list: group {name} / {}", head.name);
            }
        }
    }

    fn group(&mut self, at: usize, head: &Element, held: &[&Element], tab: &[String]) {
        let own = children(self.lines, at);
        let mut found: Vec<Option<usize>> = own.iter().map(|child| held.iter().position(|each| is(&each.id, self.id(*child)))).collect();
        for (index, child) in own.iter().enumerate() {
            if found[index].is_none() && let Some(label) = self.label(*child) {
                found[index] = held.iter().enumerate()
                    .position(|(at, each)| each.id.is_empty() && !each.keys.is_empty() && each.name == *label && !found.contains(&Some(at)));
            }
        }
        // Excel draws a few controls under another identifier.
        let open: Vec<bool> = own.iter().map(|child| self.visible(*child, &head.context) == Some(true)).collect();
        let known: Vec<&str> = own.iter().map(|child| self.id(*child)).collect();
        let named: Vec<bool> = held.iter().enumerate().map(|(index, each)| {
            // The parts of one control have its keys again.
            each.depth == head.depth + 1 && !each.keys.is_empty() && !each.name.is_empty()
                && !held[index..].iter().enumerate().take_while(|(after, part)| *after == 0 || part.depth > each.depth)
                    .any(|(_, part)| known.iter().any(|id| is(&part.id, id)))
        }).collect();
        for (child, element) in left_over(&mut found, &open, &named) {
            let known = format!("{} {}", self.id(own[child]), self.label(own[child]).map_or("", String::as_str)).to_lowercase();
            if held[element].name.to_lowercase().split(' ').all(|word| known.contains(word.trim_end_matches('.'))) {
                self.by_position(own[child], &held[element].name);
            } else {
                found[child] = None;
                self.report += &format!("not in the list: {}\n", held[element].name);
            }
        }
        let mut drawn: Vec<(&str, &[String])> = Vec::new();
        for (child, element) in own.into_iter().zip(found) {
            // One control can stand in the list twice, for builds that show one or the other.
            let once = element.filter(|element| {
                let (each, _) = whole(held, *element);
                let place = (each.name.as_str(), each.keys.as_slice());
                let first = place.1.is_empty() || !drawn.contains(&place);
                drawn.push(place);
                first
            });
            match once {
                Some(element) => self.control(child, held, element, head.top, tab),
                None => self.found[child].look = Some("h"),
            }
        }
    }

    fn control(&mut self, at: usize, held: &[&Element], index: usize, top: i64, tab: &[String]) {
        let (element, split) = whole(held, index);
        let look = match (element.height, element.top - top) {
            (60.., _) => Some("L"),
            (_, 0..=5) => Some("1"),
            (_, 24..=31) => Some("2"),
            (_, 50..=57) => Some("3"),
            (_, 6..=16) => Some("a"),
            (_, 38..=46) => Some("b"),
            _ => None,
        };
        let keys = if element.keys.len() > tab.len() && element.keys.starts_with(tab) { element.keys.clone() } else { Vec::new() };
        self.found[at] = Observed { caption: Some(element.name.clone()), keys: keys.clone(), look };
        let (context, tab_name) = (element.context.clone(), element.tab.clone());
        let menu = element.name.clone();
        // The other half of the split, just before its arrow.
        let pressed = split.and_then(|_| index.checked_sub(1)).map(|before| held[before].id.clone()).filter(|id| !id.is_empty());
        self.menu(at, (&context, &tab_name), &menu, &keys, pressed.as_deref());
    }

    /// The entries of an open menu: those under its keys or its name, matched by name and then by what is
    /// between two entries that were matched.
    fn menu(&mut self, parent: usize, (context, tab): (&str, &str), menu: &str, keys: &[String], pressed: Option<&str>) {
        let own = children(self.lines, parent);
        if own.is_empty() {
            return;
        }
        let mut entries: Vec<&Element> = Vec::new();
        for each in self.capture.elements.iter().filter(|each| each.context == context && each.tab == tab) {
            let under = !keys.is_empty() && each.keys.len() == keys.len() + 1 && each.keys.starts_with(keys);
            let inside = each.menu == menu && !each.name.is_empty() && !matches!(each.kind.as_str(), "Menu" | "Group" | "Text");
            if (under || inside) && !each.menu.is_empty() && !entries.iter().any(|known| known.name == each.name) {
                entries.push(each);
            }
        }
        if entries.is_empty() {
            return;
        }
        // Each entry is one control. The half of a split that a press runs has a name of its own there, and only
        // gets an entry that no other control has.
        let mut at: Vec<Option<usize>> = vec![None; own.len()];
        let (last, first): (Vec<usize>, Vec<usize>) = (0..own.len()).partition(|index| pressed == Some(self.id(own[*index])));
        for index in first.into_iter().chain(last) {
            let Some(label) = self.label(own[index]) else { continue };
            at[index] = entries.iter().enumerate().position(|(entry, each)| each.name == *label && !at.contains(&Some(entry)));
        }
        // A gallery inside the menu has its entries among the menu's, and no place of its own.
        let open: Vec<bool> = own.iter()
            .map(|child| pressed != Some(self.id(*child)) && self.visible(*child, context) == Some(true) && children(self.lines, *child).is_empty()).collect();
        let named: Vec<bool> = entries.iter().map(|each| each.keys.len() > keys.len()).collect();
        for (child, entry) in left_over(&mut at, &open, &named) {
            self.by_position(own[child], &entries[entry].name);
        }
        for (index, child) in own.iter().enumerate() {
            if at[index].is_none() && self.lines[*child].columns[3] == "gallery" && !children(self.lines, *child).is_empty()
                && self.visible(*child, context) == Some(true)
            {
                self.menu(*child, (context, tab), menu, keys, None);
                self.found[*child] = Observed { caption: Some("-".into()), keys: Vec::new(), look: Some("-") };
            }
        }
        for (child, entry) in own.into_iter().zip(at) {
            let Some(entry) = entry.map(|entry| entries[entry]) else {
                self.found[child].look.get_or_insert("h");
                continue;
            };
            self.found[child] = Observed { caption: Some(entry.name.clone()), keys: entry.keys.clone(), look: None };
            self.menu(child, (context, tab), &format!("{menu} > {}", entry.name), &entry.keys, None);
        }
    }

    fn by_position(&mut self, at: usize, name: &str) {
        let label = self.label(at).map_or("-", String::as_str);
        self.report += &format!("by position: {} is {name} ({label})\n", self.id(at));
    }

    fn visible(&self, at: usize, context: &str) -> Option<bool> {
        self.capture.visible.get(&(context.to_owned(), self.id(at).to_owned())).copied()
    }
}

/// Between two controls that were found, as many elements as visible controls are left: they are the same.
/// Fills those in and returns them.
fn left_over(found: &mut [Option<usize>], open: &[bool], named: &[bool]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut index = 0;
    while index < found.len() {
        let run: Vec<usize> = (index..found.len()).take_while(|next| found[*next].is_none()).collect();
        index += run.len().max(1);
        let Some(first) = run.first() else { continue };
        let after = found[..*first].iter().rev().flatten().next().map_or(0, |before| before + 1);
        let before = found[index.min(found.len())..].iter().flatten().next().copied().unwrap_or(named.len());
        let left: Vec<usize> = (after..before).filter(|element| named[*element] && !found.contains(&Some(*element))).collect();
        let run: Vec<usize> = run.into_iter().filter(|control| open[*control]).collect();
        if run.len() == left.len() {
            for pair in run.into_iter().zip(left) {
                found[pair.0] = Some(pair.1);
                pairs.push(pair);
            }
        }
    }
    pairs
}

/// The control an element is drawn for, and the split it is part of. The arrow of a split has the identifier; the
/// split around it has the name and the keys.
fn whole<'a>(held: &[&'a Element], index: usize) -> (&'a Element, Option<&'a Element>) {
    let split = held[..=index].iter().rev().find(|each| each.depth < held[index].depth && each.kind == "SplitButton").copied();
    (if held[index].id.ends_with("_Dropdown") { split.unwrap_or(held[index]) } else { held[index] }, split)
}

/// Whether an element's identifier is a control's own or that of its arrow.
fn is(element: &str, id: &str) -> bool {
    element.strip_suffix("_Dropdown").unwrap_or(element) == id
}

/// The list with the observed columns of this capture, and what is worth a look.
pub(super) fn apply(text: &str, folder: &Path) -> Result<(String, String), String> {
    let capture = Capture::read(folder)?;
    let lines = lines(text);
    let mut matching = Matching { capture: &capture, lines: &lines, found: vec![Observed::default(); lines.len()], report: String::new() };
    // The tabs each kind of selection showed, by identifier.
    let mut tabs = BTreeMap::new();
    for each in capture.elements.iter().filter(|each| each.depth == -1) {
        tabs.entry(each.id.as_str()).or_insert((each.context.as_str(), each.name.as_str()));
    }
    let mut parents: Vec<Option<usize>> = Vec::with_capacity(lines.len());
    let mut open: Vec<usize> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        open.truncate(line.columns[1].parse().unwrap_or(0));
        parents.push(open.last().copied().filter(|parent| lines[*parent].columns[0] == line.columns[0]));
        open.push(at);
        if line.columns[3] != "tab" {
            continue;
        }
        match tabs.get(line.columns[2]) {
            Some((context, name)) => matching.tab(at, context, name),
            // A tab of its own object is hidden because nothing of the kind was selected.
            None if line.columns[0] == "tabs" => matching.found[at].look = Some("h"),
            None => {}
        }
    }
    let mut out: String = text.lines().filter(|line| line.starts_with('#')).map(|line| format!("{line}\n")).collect();
    for (at, line) in lines.iter().enumerate() {
        let found = &matching.found[at];
        let caption = found.caption.as_ref().filter(|name| !name.is_empty()).or_else(|| matching.label(at)).map_or("-", String::as_str);
        // A group's own keys open it when it is folded up, so what it holds is under the tab's.
        let mut above = parents[at];
        while let Some(parent) = above.filter(|parent| matching.found[*parent].keys.is_empty()) {
            above = parents[parent];
        }
        let above = above.map(|parent| &matching.found[parent]);
        let tip = match above {
            Some(above) if found.keys.len() > above.keys.len() && found.keys.starts_with(&above.keys) => found.keys[above.keys.len()..].join(" "),
            None if !found.keys.is_empty() => found.keys.join(" "),
            _ => "-".to_owned(),
        };
        let _ = writeln!(out, "{}\t{caption}\t{tip}\t{}", line.columns[..PUBLISHED].join("\t"), found.look.unwrap_or("-"));
    }
    Ok((out, matching.report))
}
