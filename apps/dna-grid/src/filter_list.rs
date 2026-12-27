//! The list of values of a filter arrow with its search field, for a column and for a PivotTable. Dates stand in it by
//! year, month and day (Excel, dc-2y7n7).

use super::column_entries::APPLY_FILTER;
use calc_skin::query::ColumnFilterChoices;
use dna_forms::{Control, Event, Form, FormView, Handle, Kind, Place, TreeRow, Value};
use dna_kit::Session;
use dna_skin_runtime::commands::KeyInput;
use leptos::prelude::*;
use std::collections::BTreeMap;

pub(super) const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

/// Whether the search finds this label, small letters and capitals alike: anywhere in it, or with a wildcard the whole
/// of it (Excel, dc-2y7n7). `*` stands for any text, `?` for one character, and `~` before them for the sign itself.
fn found(label: &str, search: &str) -> bool {
    #[derive(PartialEq)]
    enum Part {
        Any,
        One,
        Sign(char),
    }
    let mut parts = Vec::new();
    let search = search.to_lowercase();
    let mut signs = search.chars().peekable();
    while let Some(sign) = signs.next() {
        parts.push(match sign {
            '*' => Part::Any,
            '?' => Part::One,
            '~' => Part::Sign(signs.next_if(|next| matches!(next, '*' | '?' | '~')).unwrap_or('~')),
            sign => Part::Sign(sign),
        });
    }
    let label = label.to_lowercase();
    if parts.iter().all(|part| matches!(part, Part::Sign(_))) {
        let plain: String = parts.iter().map(|part| if let Part::Sign(sign) = part { *sign } else { ' ' }).collect();
        return label.contains(&plain);
    }
    // Which beginnings of the label the parts so far can stand for.
    let label: Vec<char> = label.chars().collect();
    let mut ends = vec![false; label.len() + 1];
    ends[0] = true;
    for part in parts {
        let mut next = vec![false; ends.len()];
        for at in 0..ends.len() {
            next[at] = match part {
                Part::Any => ends[at] || at > 0 && next[at - 1],
                Part::One => at > 0 && ends[at - 1],
                Part::Sign(sign) => at > 0 && ends[at - 1] && label[at - 1] == sign,
            };
        }
        ends = next;
    }
    ends[label.len()]
}

/// A year, month, day, hour, minute or second of the dates.
#[derive(Clone)]
struct Node {
    label: String,
    /// 0 for a year to 5 for a second.
    level: usize,
    /// The places of its dates among the values.
    values: Vec<usize>,
    children: Vec<usize>,
}

/// What a search makes of a node.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Gone,
    /// Something under it is found.
    Above,
    /// It is found, or it stands under one that is.
    Found,
}

/// The list as the person has it now.
#[derive(Clone, Default)]
pub(super) struct Draft {
    pub(super) choices: ColumnFilterChoices,
    nodes: Vec<Node>,
    /// The years, newest first.
    years: Vec<usize>,
    search: String,
    /// The one level of the dates that is searched.
    level: Option<usize>,
    /// While something is searched: which values it finds, which of them are ticked, and its mark on each node.
    listed: Vec<bool>,
    found: Vec<bool>,
    marks: Vec<Mark>,
    /// The nodes the person opened or closed.
    open: BTreeMap<usize, bool>,
    add: bool,
    /// The id of the row of the list with the keys.
    marked: String,
}

impl Draft {
    pub(super) fn new(choices: ColumnFilterChoices) -> Self {
        let mut nodes: Vec<Node> = Vec::new();
        let mut places: BTreeMap<&[u16], usize> = BTreeMap::new();
        for (value, date) in choices.dates.iter().enumerate() {
            let mut above = None;
            for level in 0..date.len().min(6) {
                let place = *places.entry(&date[..=level]).or_insert_with(|| {
                    let part = date[level];
                    nodes.push(Node {
                        label: match level {
                            0 => part.to_string(),
                            1 => MONTHS[usize::from(part.clamp(1, 12)) - 1].into(),
                            2 | 3 => format!("{part:02}"),
                            _ => format!(":{part:02}"),
                        },
                        level,
                        values: Vec::new(),
                        children: Vec::new(),
                    });
                    if let Some(above) = above {
                        let place = nodes.len() - 1;
                        let above: &mut Node = &mut nodes[above];
                        above.children.push(place);
                    }
                    nodes.len() - 1
                });
                nodes[place].values.push(value);
                above = Some(place);
            }
        }
        // The values come by size, so months and days stand oldest first already.
        let years = (0..nodes.len()).rev().filter(|&node| nodes[node].level == 0).collect();
        Self { choices, nodes, years, ..Self::default() }
    }

    fn label(&self, index: usize) -> &str {
        self.choices.labels.get(index).unwrap_or(&self.choices.values[index].0)
    }

    fn is_date(&self, index: usize) -> bool {
        self.choices.dates.get(index).is_some_and(|date| !date.is_empty())
    }

    fn searching(&self) -> bool {
        !self.search.is_empty()
    }

    /// Searches again. Everything found is ticked at first.
    fn seek(&mut self) {
        self.found = vec![true; self.choices.values.len()];
        self.listed = (0..self.choices.values.len())
            .map(|index| !self.is_date(index) && self.level.is_none() && found(self.label(index), &self.search))
            .collect();
        self.marks = vec![Mark::Gone; self.nodes.len()];
        self.open.clear();
        // A node comes before those under it, so from the front a find goes down and from the back it goes up.
        for node in 0..self.nodes.len() {
            let Node { label, level, values, children } = &self.nodes[node];
            if self.marks[node] == Mark::Found || self.level.is_none_or(|only| only == *level) && found(label, &self.search) {
                self.marks[node] = Mark::Found;
                children.iter().for_each(|&child| self.marks[child] = Mark::Found);
                values.iter().for_each(|&value| self.listed[value] = true);
            }
        }
        for node in (0..self.nodes.len()).rev() {
            if self.marks[node] == Mark::Gone && self.nodes[node].children.iter().any(|&child| self.marks[child] != Mark::Gone) {
                self.marks[node] = Mark::Above;
            }
        }
    }

    fn listed(&self, index: usize) -> bool {
        !self.searching() || self.listed.get(index) == Some(&true)
    }

    fn shown(&self, node: usize) -> bool {
        !self.searching() || self.marks.get(node).is_some_and(|mark| *mark != Mark::Gone)
    }

    fn is_open(&self, node: usize) -> bool {
        self.open.get(&node).copied().unwrap_or(self.searching() && self.marks.get(node) == Some(&Mark::Above))
    }

    /// Whether the search finds nothing.
    fn nothing(&self) -> bool {
        self.searching() && !self.listed.contains(&true)
    }

    fn chosen(&self, index: usize) -> bool {
        if self.searching() {
            self.found.get(index) == Some(&true)
        } else {
            self.choices.values.get(index).is_some_and(|value| value.1)
        }
    }

    fn choose(&mut self, index: usize, chosen: bool) {
        if self.searching() {
            self.found[index] = chosen;
        } else {
            self.choices.values[index].1 = chosen;
        }
    }

    /// Whether all, none or some of the listed dates under a node are ticked.
    fn node(&self, node: usize) -> Option<bool> {
        one(self.nodes.get(node)?.values.iter().filter(|&&index| self.listed(index)).map(|&index| self.chosen(index)))
    }

    fn choose_node(&mut self, node: usize, chosen: bool) {
        for index in self.nodes[node].values.clone() {
            if self.listed(index) {
                self.choose(index, chosen);
            }
        }
    }

    /// Whether all, none or some of the listed entries are ticked.
    fn all(&self) -> Option<bool> {
        let blank = self.choices.blank.filter(|_| !self.searching());
        one((0..self.choices.values.len()).filter(|&index| self.listed(index)).map(|index| self.chosen(index)).chain(blank))
    }

    fn choose_all(&mut self, chosen: bool) {
        for index in 0..self.choices.values.len() {
            if self.listed(index) {
                self.choose(index, chosen);
            }
        }
        if !self.searching() && self.choices.blank.is_some() {
            self.choices.blank = Some(chosen);
        }
    }

    /// The values the filter lets through after OK, and whether it lets blank cells through.
    pub(super) fn result(&self) -> (Vec<bool>, Option<bool>) {
        if !self.searching() {
            return (self.choices.values.iter().map(|value| value.1).collect(), self.choices.blank);
        }
        let kept = |index: usize| self.add && self.choices.values[index].1;
        (
            (0..self.choices.values.len()).map(|index| if self.listed(index) { self.chosen(index) } else { kept(index) }).collect(),
            self.choices.blank.map(|blank| blank && self.add),
        )
    }
}

/// The one state of all ticks, if they share one.
fn one(mut ticks: impl Iterator<Item = bool>) -> Option<bool> {
    let first = ticks.next()?;
    ticks.all(|tick| tick == first).then_some(first)
}

const ALL: &str = "select-all";
const ADD: &str = "add";
const BLANK: &str = "blank";
/// The ids of other rows begin with this and go on with their number.
const DATE: &str = "date ";
const VALUE: &str = "value ";

/// The rows of the list that show.
fn rows(draft: &Draft) -> Vec<TreeRow> {
    let entry = |id: &str, text: &str, checked: Option<bool>| TreeRow {
        id: id.into(), text: text.into(), open: true, enabled: true, checked,
        marks: vec![("data-filter-entry".into(), id.into())],
        ..TreeRow::default()
    };
    let row = |id: String, value: &str, text: &str, checked: Option<bool>| TreeRow {
        marks: vec![("value".into(), value.into())], ..entry(&id, text, checked)
    };
    if draft.nothing() {
        return Vec::new();
    }
    let all = if draft.searching() { "(Select All Search Results)" } else { "(Select All)" };
    let mut rows = vec![entry(ALL, all, draft.all())];
    if draft.searching() {
        rows.push(entry(ADD, "Add current selection to filter", Some(draft.add)));
    }
    let mut open: Vec<usize> = draft.years.iter().rev().copied().collect();
    while let Some(at) = open.pop() {
        if !draft.shown(at) {
            continue;
        }
        let Node { label, level, children, .. } = &draft.nodes[at];
        let open_now = draft.is_open(at);
        let more = !open_now && children.iter().any(|&child| draft.shown(child));
        rows.push(TreeRow {
            level: *level,
            open: !more,
            more,
            ..row(format!("{DATE}{at}"), label, label, draft.node(at))
        });
        if open_now {
            open.extend(children.iter().rev());
        }
    }
    let values = (0..draft.choices.values.len()).filter(|&index| !draft.is_date(index) && draft.listed(index));
    rows.extend(values.map(|index| row(format!("{VALUE}{index}"), &draft.choices.values[index].0, draft.label(index), Some(draft.chosen(index)))));
    if let Some(blank) = draft.choices.blank.filter(|_| !draft.searching()) {
        rows.push(row(BLANK.into(), "", "(Blanks)", Some(blank)));
    }
    rows
}

impl Draft {
    fn is_checked(&self, id: &str) -> bool {
        rows(self).iter().any(|row| row.id == id && row.checked == Some(true))
    }

    fn check(&mut self, id: &str, on: bool) {
        let number = |kind: &str| id.strip_prefix(kind)?.parse::<usize>().ok();
        match id {
            ALL => self.choose_all(on),
            ADD => self.add = on,
            BLANK => self.choices.blank = Some(on),
            _ => {
                if let Some(node) = number(DATE) {
                    self.choose_node(node, on);
                } else if let Some(index) = number(VALUE) {
                    self.choose(index, on);
                }
            }
        }
    }
}

const LEVELS: [&str; 6] = ["Year", "Month", "Date", "Hour", "Minute", "Second"];

/// The width of the menu, in points.
pub(super) const WIDTH: f64 = 189.;

/// The search field, the list, OK and Cancel.
fn form(draft: &Draft) -> Form {
    const SIDE: f64 = 6.;
    const GAP: f64 = 5.;
    const ROW: f64 = 15.;
    let place = |x: f64, y: f64, w: f64, h: f64| Place { x, y, w, h };
    let mark = |name: &str, value: &str| vec![(name.to_owned(), value.to_owned())];
    let captioned = |id: &str, kind: Kind, caption: &str, at: Place| Control { caption: caption.into(), ..Control::new(id, kind, at) };
    let (dated, label) = (!draft.nodes.is_empty(), 38.);
    let level = if dated { 56. } else { 0. };
    let mut controls = vec![
        Control { key: Some('E'), ..captioned("search-label", Kind::Label { wrap: false }, "Search", place(SIDE, GAP + 3., label, 13.)) },
        Control {
            value: Value::Text(draft.search.clone()),
            marks: mark("data-key", "E"),
            ..Control::new(
                "search",
                Kind::Text { lines: false, secret: false, locked: false, most: 0 },
                place(SIDE + label, GAP, WIDTH - 2. * SIDE - label - if dated { level + 3. } else { 0. }, 18.),
            )
        },
    ];
    if dated {
        let count = if draft.nodes.iter().any(|node| node.level > 2) { 6 } else { 3 };
        let mut items: Vec<Vec<String>> = LEVELS[..count].iter().map(|name| vec![(*name).to_owned()]).collect();
        items.push(vec!["All".into()]);
        controls.push(Control {
            items,
            names: (0..count).map(|level| level.to_string()).chain([String::new()]).collect(),
            value: Value::Rows(vec![draft.level.unwrap_or(count)]),
            marks: mark("data-filter-entry", "level"),
            ..captioned("level", Kind::Drop, "Search in", place(WIDTH - SIDE - level, GAP, level, 18.))
        });
    }
    // As high as the whole list, which stays so while the person searches in it.
    let count = 1 + draft.nodes.len() + draft.choices.values.len() - draft.choices.dates.iter().filter(|date| !date.is_empty()).count()
        + usize::from(draft.choices.blank.is_some());
    let (top, height) = (GAP + 18. + GAP, count.clamp(4, 10) as f64 * ROW + 3.);
    let rows = rows(draft);
    let nothing = rows.is_empty();
    controls.push(Control {
        value: Value::Rows(vec![rows.iter().position(|row| row.id == draft.marked).unwrap_or(0)]),
        tree: rows,
        ..captioned("values", Kind::Tree { checks: true }, "Filter values", place(SIDE, top, WIDTH - 2. * SIDE, height))
    });
    controls.push(Control {
        shown: nothing,
        ..captioned("nothing", Kind::Label { wrap: false }, "No matches", place(SIDE + GAP, top + GAP, WIDTH - 3. * SIDE, 13.))
    });
    let (chosen, blank) = draft.result();
    let foot = top + height + GAP;
    let button = |id: &str, caption: &str, x: f64| captioned(id, Kind::Button { default: id == "ok" }, caption, place(x, foot, 54., 18.));
    controls.push(Control {
        enabled: chosen.contains(&true) || blank == Some(true),
        marks: vec![("data-command".into(), APPLY_FILTER.into()), ("data-filter-entry".into(), "ok".into())],
        ..button("ok", "OK", WIDTH - SIDE - 54. - GAP - 54.)
    });
    controls.push(Control { marks: mark("data-filter-entry", "cancel"), ..button("cancel", "Cancel", WIDTH - SIDE - 54.) });
    Form { title: "Values".into(), width: WIDTH, height: foot + 18. + SIDE, controls }
}

/// The list of values with its search field and buttons. `leave` takes the keys to the entries of the menu: to the
/// last one, or on to the first.
pub(super) fn view(session: Session, draft: RwSignal<Draft>, leave: Callback<bool>) -> impl IntoView {
    let handle = Handle::default();
    let ready = Memo::new(|_| dna_forms::ready());
    let early = session.mounted::<super::filter_menu::Menu>().early;
    Effect::new(move |_| {
        if early.with(|early| !early.is_empty()) {
            handle.press(early.try_update_untracked(std::mem::take).unwrap_or_default());
        }
    });
    let size = session.mounted::<super::filter_menu::Menu>().size;
    let shown = Memo::new(move |_| {
        let form = draft.with(form);
        let (wide, high) = size.get().unwrap_or_default();
        form.grown(wide - form.width, high - form.height, &["ok", "cancel"])
    });
    let cancel = move || drop(session.command("edit.cancel"));
    let apply = move || drop(session.command(APPLY_FILTER));
    let on_event = Callback::new(move |event: Event| match event {
        Event::Changed { id, value: Value::Text(search) } if id == "search" => draft.update(|draft| {
            draft.search = search;
            draft.seek();
        }),
        Event::Changed { id, value: Value::Rows(rows) } if id == "level" => draft.update(|draft| {
            draft.level = rows.first().copied().filter(|&level| level < LEVELS.len() && shown.with_untracked(|form| {
                form.controls.iter().any(|control| control.id == "level" && level + 1 < control.items.len())
            }));
            draft.seek();
        }),
        Event::Changed { value: Value::Rows(rows), .. } => draft.update(|draft| {
            draft.marked = rows.first().and_then(|&row| Some(self::rows(draft).get(row)?.id.clone())).unwrap_or_default();
        }),
        Event::Checked { row, on, .. } => draft.update(|draft| draft.check(&row, on)),
        // A click on the text is one on its box.
        Event::Chosen { row, .. } => draft.update(|draft| {
            let on = !draft.is_checked(&row);
            draft.check(&row, on);
        }),
        Event::Expanded { row, open, .. } => if let Some(node) = row.strip_prefix(DATE).and_then(|node| node.parse().ok()) {
            draft.update(|draft| {
                draft.open.insert(node, open);
            });
        },
        Event::Pressed { id } if id == "ok" => apply(),
        Event::Pressed { .. } => cancel(),
        _ => {}
    });
    let on_key = Callback::new(move |(key, focused): (KeyInput, Option<String>)| {
        if key.ctrl || key.alt || key.meta {
            return false;
        }
        let first = || draft.with_untracked(|draft| rows(draft).iter().position(|row| row.id == draft.marked).unwrap_or(0) == 0);
        match (key.key.as_str(), focused.as_deref().unwrap_or_default()) {
            ("Escape", _) | ("Enter", "cancel") => cancel(),
            ("Enter", _) => apply(),
            ("ArrowDown", "search") => handle.focus("values"),
            ("ArrowUp", "values") if first() => handle.focus("search"),
            ("ArrowUp", "ok" | "cancel") => handle.focus("values"),
            ("ArrowDown", "ok" | "cancel") => leave.run(true),
            ("ArrowUp", "search") => leave.run(false),
            ("Tab", "search") if key.shift => leave.run(false),
            ("Tab", "cancel") if !key.shift => leave.run(true),
            _ => return false,
        }
        true
    });
    view! {
        <Show when=move || ready.get()>
            <div class="dna-filter-list">
                <FormView form=shown handle=handle on_event=on_event on_key=on_key/>
                {dna_kit::dialog::grips(move || shown.with_untracked(|form| (form.width, form.height)), || {}, move |now| size.set(now))}
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_search_looks_anywhere_and_a_wildcard_for_the_whole_value() {
        for (label, search, finds) in [
            ("Grape", "AP", true),
            ("apple", "a*e", true),
            ("grape", "a*e", false),
            ("grape", "*a*e", true),
            ("nut", "n?t", true),
            ("nuts", "n?t", false),
            ("what?", "~?", true),
            ("what", "~?", false),
            ("a*b", "a~*b", true),
            ("acb", "a~*b", false),
            ("~5", "~5", true),
        ] {
            assert_eq!(found(label, search), finds, "{label} by {search}");
        }
    }

    /// The dates of the pictures Excel's answers came with (dc-2y7n7).
    fn dates() -> Draft {
        let dates: Vec<Vec<u16>> = [
            [2025, 2, 11], [2025, 3, 12], [2026, 1, 5], [2026, 1, 6], [2026, 2, 5], [2026, 3, 17], [2027, 4, 20],
        ].iter().map(|date| date.to_vec()).collect();
        let values = dates.iter().map(|date| (format!("{date:?}"), true)).collect();
        Draft::new(ColumnFilterChoices { values, dates, ..Default::default() })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_row_of_a_longer_list_before_is_not_in_the_shorter_one() {
        let mut draft = Draft::new(ColumnFilterChoices { values: vec![("Apple".into(), true)], ..Default::default() });
        assert!(draft.chosen(0) && !draft.chosen(1) && !draft.is_open(0) && draft.node(0).is_none());
        draft.search = "A".into();
        draft.seek();
        assert!(draft.listed(0) && !draft.listed(1) && draft.chosen(0) && !draft.chosen(1));
        assert!(!draft.shown(0) && !draft.is_open(0) && draft.node(0).is_none());
    }

    /// The tree as it is drawn: a closed node ends in `+`, an open one is followed by what is under it.
    fn drawn(draft: &Draft) -> String {
        let rows = rows(draft);
        let dates = rows.iter().filter(|row| row.id.starts_with(DATE));
        dates.map(|row| format!("{}{}", row.text, if row.more { "+" } else { "" })).collect::<Vec<_>>().join(" ")
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dates_stand_by_year_and_the_search_looks_at_each_level_by_itself() {
        let mut draft = dates();
        assert_eq!(drawn(&draft), "2027+ 2026+ 2025+");
        draft.open.extend([(draft.years[2], true), (draft.years[1], true), (draft.years[1] + 1, true)]);
        assert_eq!(drawn(&draft), "2027+ 2026 January 05 06 February+ March+ 2025 February+ March+");
        for (search, tree) in [
            ("feb", "2026 February+ 2025 February+"),
            ("2026", "2026+"),
            ("02", "2027+ 2026+ 2025+"),
            ("0*", "2026 January 05 06 February 05"),
            ("2026/02", ""),
        ] {
            draft.search = search.into();
            draft.seek();
            assert_eq!(drawn(&draft), tree, "{search}");
            assert_eq!(draft.nothing(), tree.is_empty(), "{search}");
        }
        // Only what is found passes, and a tick on a year reaches no further.
        draft.search = "feb".into();
        draft.seek();
        assert_eq!(draft.result().0, [true, false, false, false, true, false, false]);
        let year = draft.years[1];
        draft.choose_node(year, false);
        assert_eq!((draft.node(year), draft.all()), (Some(false), None));
        assert_eq!(draft.result().0, [true, false, false, false, false, false, false]);
        draft.level = Some(0);
        draft.seek();
        assert!(draft.nothing(), "no year is named feb");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_day_with_times_opens_to_its_hours() {
        let dates = vec![vec![2026, 1, 5, 0, 0, 0], vec![2026, 1, 5, 9, 30, 0], vec![2026, 1, 6], vec![]];
        let values = (0..4).map(|value| (value.to_string(), true)).collect();
        let mut draft = Draft::new(ColumnFilterChoices { values, dates, ..Default::default() });
        for node in 0..draft.nodes.len() {
            draft.open.insert(node, !draft.nodes[node].children.is_empty());
        }
        assert_eq!(drawn(&draft), "2026 January 05 00 :00 :00 09 :30 :00 06");
        draft.choose_node(draft.years[0], false);
        assert_eq!(draft.result().0, [false, false, false, true]);
        assert_eq!(draft.all(), None);
    }
}
