//! The list of values of a filter arrow with its search field, for a column and for a PivotTable. Dates stand in it by
//! year, month and day (Excel, dc-2y7n7).

use super::column_entries::APPLY_FILTER;
use calc_skin::query::ColumnFilterChoices;
use dna_kit::Session;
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
}

/// The rows of the list just replaced are drawn once more from the new one, which may be shorter: `listed`, `shown`,
/// `is_open`, `chosen` and `node` answer "no" for a row that is gone.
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

/// The search field over the list.
pub(super) fn view(draft: RwSignal<Draft>) -> impl IntoView {
    const LEVELS: [&str; 6] = ["Year", "Month", "Date", "Hour", "Minute", "Second"];
    let timed = draft.with_untracked(|draft| draft.nodes.iter().any(|node| node.level > 2));
    let dated = draft.with_untracked(|draft| !draft.nodes.is_empty());
    let placeholder = move || match draft.with(|draft| draft.level) {
        _ if !dated => "Search".to_owned(),
        level => format!("Search ({})", level.map_or("All", |level| LEVELS[level])),
    };
    let levels = dated.then(|| view! {
        <select aria-label="Search in" data-filter-entry="level" on:change=move |event| draft.update(|draft| {
            draft.level = event_target_value(&event).parse().ok();
            draft.seek();
        })>
            {LEVELS.into_iter().take(if timed { 6 } else { 3 }).enumerate().map(|(level, name)| view! { <option value=level.to_string()>{name}</option> }).collect_view()}
            <option value="" selected>"All"</option>
        </select>
    });
    view! {
        <div class="dna-filter-search">
            <input type="search" placeholder=placeholder aria-label="Search" data-key="E" autocomplete="off"
                prop:value=move || draft.with(|draft| draft.search.clone())
                on:input=move |event| draft.update(|draft| {
                    draft.search = event_target_value(&event);
                    draft.seek();
                })/>
            {levels}
        </div>
        {values(draft)}
    }
}

fn values(draft: RwSignal<Draft>) -> impl IntoView {
    let searching = Memo::new(move |_| draft.with(Draft::searching));
    let nothing = Memo::new(move |_| draft.with(Draft::nothing));
    let (years, others) = draft.with_untracked(|draft| {
        let others: Vec<usize> = (0..draft.choices.values.len()).filter(|&index| !draft.is_date(index)).collect();
        (draft.years.clone(), others)
    });
    let entry = move |index: usize| {
        let (value, label) = draft.with_untracked(|draft| (draft.choices.values[index].0.clone(), draft.label(index).to_owned()));
        view! {
            <label hidden=move || !draft.with(|draft| draft.listed(index))>
                <input type="checkbox" value=value prop:checked=move || draft.with(|draft| draft.chosen(index))
                    on:change=move |event| draft.update(|draft| draft.choose(index, event_target_checked(&event)))/>
                <span>{label}</span>
            </label>
        }
    };
    let blank = draft.with_untracked(|draft| draft.choices.blank.is_some());
    view! {
        <div class="dna-filter-value-list">
            <p class="dna-filter-nothing" hidden=move || !nothing.get()>"No matches"</p>
            <label hidden=move || nothing.get()>
                <input type="checkbox" data-filter-entry="select-all"
                    prop:checked=move || draft.with(|draft| draft.all() == Some(true))
                    prop:indeterminate=move || draft.with(|draft| !draft.nothing() && draft.all().is_none())
                    on:change=move |event| draft.update(|draft| draft.choose_all(event_target_checked(&event)))/>
                <span>{move || if searching.get() { "(Select All Search Results)" } else { "(Select All)" }}</span>
            </label>
            <label hidden=move || !searching.get() || nothing.get()>
                <input type="checkbox" data-filter-entry="add" prop:checked=move || draft.with(|draft| draft.add)
                    on:change=move |event| draft.update(|draft| draft.add = event_target_checked(&event))/>
                <span>"Add current selection to filter"</span>
            </label>
            <div role="group" aria-label="Filter values">
                {years.into_iter().map(|year| date(draft, year)).collect_view()}
                {others.into_iter().map(entry).collect_view()}
                {blank.then(|| view! {
                    <label hidden=move || searching.get()>
                        <input type="checkbox" value=""
                            prop:checked=move || draft.with(|draft| draft.choices.blank == Some(true))
                            on:change=move |event| draft.update(|draft| draft.choices.blank = Some(event_target_checked(&event)))/>
                        <span>"(Blanks)"</span>
                    </label>
                })}
            </div>
        </div>
    }
}

/// A year, month or shorter time with its box, and what is under it once it is open.
fn date(draft: RwSignal<Draft>, node: usize) -> AnyView {
    let Node { label, children, .. } = draft.with_untracked(|draft| draft.nodes[node].clone());
    let open = Memo::new(move |_| draft.with(|draft| draft.is_open(node)));
    let toggle = (!children.is_empty()).then(|| view! {
        <button type="button" tabindex="-1" aria-label=format!("Dates in {label}") aria-expanded=move || open.get().to_string()
            on:click=move |_| draft.update(|draft| {
                let open = !draft.is_open(node);
                draft.open.insert(node, open);
            })>{move || if open.get() { "−" } else { "+" }}</button>
    });
    view! {
        <div class="dna-filter-dates" hidden=move || !draft.with(|draft| draft.shown(node))>
            <div class="dna-filter-date">
                {toggle}
                <label>
                    <input type="checkbox" value=label.clone()
                        prop:checked=move || draft.with(|draft| draft.node(node) == Some(true))
                        prop:indeterminate=move || draft.with(|draft| draft.shown(node) && draft.node(node).is_none())
                        on:change=move |event| draft.update(|draft| draft.choose_node(node, event_target_checked(&event)))/>
                    <span>{label}</span>
                </label>
            </div>
            {move || open.get().then(|| children.iter().map(|&child| date(draft, child)).collect_view())}
        </div>
    }
    .into_any()
}

/// OK, gray while nothing is ticked, and Cancel.
pub(super) fn buttons(session: Session, draft: RwSignal<Draft>) -> impl IntoView {
    let nothing = move || draft.with(|draft| {
        let (chosen, blank) = draft.result();
        chosen.iter().all(|chosen| !chosen) && blank != Some(true)
    });
    view! {
        <div class="dna-filter-list-buttons">
            <button type="button" data-command=APPLY_FILTER disabled=nothing
                on:click=move |_| { let _ = session.command(APPLY_FILTER); }>"OK"</button>
            <button type="button" on:click=move |_| { let _ = session.command("edit.cancel"); }>"Cancel"</button>
        </div>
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
        fn walk(draft: &Draft, nodes: &[usize], out: &mut Vec<String>) {
            for &node in nodes.iter().filter(|&&node| draft.shown(node)) {
                let Node { label, children, .. } = &draft.nodes[node];
                let closed = !children.is_empty() && !draft.is_open(node);
                out.push(format!("{label}{}", if closed { "+" } else { "" }));
                if draft.is_open(node) {
                    walk(draft, children, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(draft, &draft.years, &mut out);
        out.join(" ")
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dates_stand_by_year_and_the_search_looks_at_each_level_by_itself() {
        let mut draft = dates();
        assert_eq!(drawn(&draft), "2027+ 2026+ 2025+");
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
