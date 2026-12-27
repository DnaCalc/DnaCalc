//! Select Data Source: the range a chart is drawn from, or its series one by one.

use super::chart_design::{NAME, edit, facts, family, one_tab};
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Picks, State};
use crate::Live;
use calc_skin::{ChartChoice, ChartEdit, ChartFacts, ChartSeriesEntry, ChartSeriesTexts};
use serde::{Deserialize, Serialize};

const RANGE: FieldId = "chart.range";
const LIST: FieldId = "chart-data.series";
const ADD: FieldId = "chart-data.add";
const REMOVE: FieldId = "chart-data.remove";
const UP: FieldId = "chart-data.up";
const DOWN: FieldId = "chart-data.down";
const SHOWN: FieldId = "chart-data.shown";
const SERIES_NAME: FieldId = "chart-data.name";
const VALUES: FieldId = "chart-data.values";
/// The labels of the categories, which all series share.
const LABELS: FieldId = "chart-data.labels";
/// The X values of one series of a scatter or bubble chart.
const ACROSS: FieldId = "chart-data.across";
/// The sizes of the bubbles of one series.
const SIZES: FieldId = "chart-data.sizes";
/// Never shown: the series as the dialog has them now.
const DRAFT: FieldId = "chart-data.draft";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Draft {
    /// Every series has X values of its own.
    points: bool,
    /// And sizes.
    #[serde(default)]
    bubbles: bool,
    rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Row {
    /// The name the chart shows, while the row's own name stays as it was.
    known: Option<String>,
    entry: ChartSeriesEntry,
}

impl Draft {
    fn of(facts: &ChartFacts) -> Self {
        let rows = facts.series.iter().enumerate().map(|(at, series)| Row {
            known: Some(series.name.clone()),
            entry: ChartSeriesEntry { was: Some(at as u32), texts: series.texts.clone(), shown: !series.hidden },
        }).collect();
        Self {
            points: matches!(facts.kind, Some(ChartChoice::Scatter | ChartChoice::Bubble)),
            bubbles: facts.kind == Some(ChartChoice::Bubble),
            rows,
        }
    }

    fn read(state: &State) -> Self {
        serde_json::from_str(state.text(DRAFT)).unwrap_or_default()
    }

    fn entries(self) -> Vec<ChartSeriesEntry> {
        self.rows.into_iter().map(|row| row.entry).collect()
    }
}

/// What the box shows of a part of a `SERIES` formula.
fn shown_text(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!("={text}") }
}

/// The part of a `SERIES` formula that the box says.
fn part_of(text: &str) -> String {
    let text = text.trim();
    text.strip_prefix('=').unwrap_or(text).trim().to_owned()
}

/// The same for a name, where words without an equals sign are the name itself.
fn name_of(text: &str) -> String {
    let text = text.trim();
    match text.strip_prefix('=') {
        Some(part) => part.trim().to_owned(),
        None if text.is_empty() => String::new(),
        None => format!("\"{}\"", text.replace('"', "\"\"")),
    }
}

fn label(row: &Row, at: usize) -> String {
    let name = &row.entry.texts.name;
    let words = name.strip_prefix('"').and_then(|name| name.strip_suffix('"')).map(|name| name.replace("\"\"", "\""));
    let name = row.known.clone().filter(|known| !known.is_empty()).or(words)
        .unwrap_or_else(|| if name.is_empty() { format!("Series{}", at + 1) } else { shown_text(name) });
    format!("{}{}", name.replace('&', "&&"), if row.entry.shown { "" } else { " (not shown)" })
}

/// Lists the series and shows the one at `at` in the boxes.
fn show(state: &mut State, draft: &Draft, at: usize) {
    list(state, draft, at);
    let texts = draft.rows.get(at).map(|row| row.entry.texts.clone()).unwrap_or_default();
    state.set_text(SERIES_NAME, shown_text(&texts.name));
    state.set_text(VALUES, shown_text(&texts.values));
    state.set_text(ACROSS, shown_text(&texts.categories));
    state.set_text(SIZES, shown_text(&texts.sizes));
    state.set_flag(SHOWN, draft.rows.get(at).is_some_and(|row| row.entry.shown));
}

fn list(state: &mut State, draft: &Draft, at: usize) {
    state.set_choices(LIST, draft.rows.iter().enumerate().map(|(at, row)| Choice::new(at.to_string(), label(row, at))).collect());
    state.set_choice(LIST, if at < draft.rows.len() { at.to_string() } else { String::new() });
    state.set_text(DRAFT, serde_json::to_string(draft).unwrap_or_default());
}

fn place(state: &State) -> Option<usize> {
    state.choice(LIST)?.parse().ok()
}

fn press(state: &mut State, button: FieldId) {
    let mut draft = Draft::read(state);
    let at = place(state);
    let next = match (button, at) {
        (ADD, _) => {
            // One value, as Excel begins a series with; the labels are those of the others.
            let categories = if draft.points { String::new() } else { part_of(state.text(LABELS)) };
            let texts = ChartSeriesTexts { name: String::new(), categories, values: "{1}".into(), sizes: if draft.bubbles { "{1}".into() } else { String::new() } };
            draft.rows.push(Row { known: None, entry: ChartSeriesEntry { was: None, texts, shown: true } });
            draft.rows.len() - 1
        }
        (REMOVE, Some(at)) if at < draft.rows.len() => {
            draft.rows.remove(at);
            at.min(draft.rows.len().saturating_sub(1))
        }
        (UP, Some(at)) if at > 0 && at < draft.rows.len() => {
            draft.rows.swap(at, at - 1);
            at - 1
        }
        (DOWN, Some(at)) if at + 1 < draft.rows.len() => {
            draft.rows.swap(at, at + 1);
            at + 1
        }
        _ => return,
    };
    show(state, &draft, next);
}

fn changed(state: &mut State, field: FieldId) {
    let mut draft = Draft::read(state);
    let Some(at) = place(state) else {
        if field == LABELS {
            share_labels(state, &mut draft);
        }
        return;
    };
    if field == LIST {
        return show(state, &draft, at);
    }
    let (name, values, across) = (name_of(state.text(SERIES_NAME)), part_of(state.text(VALUES)), part_of(state.text(ACROSS)));
    let sizes = part_of(state.text(SIZES));
    let shown = state.flag(SHOWN) == Some(true);
    let Some(row) = draft.rows.get_mut(at) else { return };
    match field {
        SERIES_NAME if name != row.entry.texts.name => {
            row.known = None;
            row.entry.texts.name = name;
        }
        VALUES => row.entry.texts.values = values,
        ACROSS => row.entry.texts.categories = across,
        SIZES => row.entry.texts.sizes = sizes,
        SHOWN => row.entry.shown = shown,
        LABELS => return share_labels(state, &mut draft),
        _ => return,
    }
    list(state, &draft, at);
}

fn share_labels(state: &mut State, draft: &mut Draft) {
    let labels = part_of(state.text(LABELS));
    draft.rows.iter_mut().for_each(|row| row.entry.texts.categories.clone_from(&labels));
    let at = place(state).unwrap_or(0);
    list(state, draft, at);
}

/// Whether the series differ from those the chart has.
fn edited(state: &State) -> bool {
    state.changed(DRAFT)
}

const PART: &str = "Legend entries (series)";

pub(super) const FAMILY: Family = Family {
    poll: |session, target, state| {
        let plain = family("chart-data", "classic.chart-data", "Select Data", |_| one_tab("chart-data", "", Vec::new()));
        let ready = (plain.poll)(session, target, state);
        if ready == Live::Ready(()) && let Ok(facts) = facts(session) {
            let draft = Draft::of(&facts);
            state.set_text(LABELS, draft.rows.first().map(|row| shown_text(&row.entry.texts.categories)).unwrap_or_default());
            show(state, &draft, 0);
            state.settle();
        }
        ready
    },
    // The range and the series are two ways to say the same: the one that is not being changed rests.
    enabled: |state, field| {
        let (at, count) = (place(state), state.list_choices(LIST).len());
        let series = !state.changed(RANGE);
        match field {
            RANGE => !edited(state),
            LIST | ADD | LABELS => series,
            REMOVE => series && at.is_some() && count > 1,
            UP => series && at.is_some_and(|at| at > 0),
            DOWN => series && at.is_some_and(|at| at + 1 < count),
            SHOWN | SERIES_NAME | VALUES | ACROSS | SIZES => series && at.is_some(),
            _ => true,
        }
    },
    shown: |state, field| match field {
        LABELS => !Draft::read(state).points,
        ACROSS => Draft::read(state).points,
        SIZES => Draft::read(state).bubbles,
        _ => field != NAME && field != DRAFT,
    },
    changed,
    press,
    commit: |state, target| {
        if state.changed(RANGE) {
            let area = state.area(RANGE, target.sheet).ok_or("The reference is not valid.")?;
            return Ok(edit(state, target, "Select Data", ChartEdit::Source(area)));
        }
        if !edited(state) {
            return Ok(Commit::Nothing);
        }
        let entries = Draft::read(state).entries();
        if entries.iter().any(|entry| entry.texts.values.is_empty()) {
            return Err("Every series needs values.".into());
        }
        Ok(edit(state, target, "Select Data", ChartEdit::Data(entries)))
    },
    ..family("chart-data", "classic.chart-data", "Select Data", |_| one_tab("chart-data", "Select Data Source", vec![
        Field::new(RANGE, "Chart &data range:", Kind::Edit { max_length: 255 }).picks(Picks::Reference),
        Field::new(LIST, "&Series:", Kind::List(Vec::new(), 6)).in_group(PART),
        Field::new(ADD, "&Add", Kind::Button).in_group(PART).beside(),
        Field::new(REMOVE, "&Remove", Kind::Button).in_group(PART),
        Field::new(UP, "Move &Up", Kind::Button).in_group(PART),
        Field::new(DOWN, "Move Do&wn", Kind::Button).in_group(PART),
        Field::new(SERIES_NAME, "Series &name:", Kind::Edit { max_length: 255 }).picks(Picks::Reference).in_group(PART),
        Field::new(VALUES, "Series &values:", Kind::Edit { max_length: 1024 }).picks(Picks::Reference).in_group(PART),
        Field::new(ACROSS, "Series &X values:", Kind::Edit { max_length: 1024 }).picks(Picks::Reference).in_group(PART),
        Field::new(SIZES, "Series &bubble size:", Kind::Edit { max_length: 1024 }).picks(Picks::Reference).in_group(PART),
        Field::new(SHOWN, "S&how this series in the chart", Kind::Check).in_group(PART),
        Field::new(LABELS, "Horizontal (category) axis &labels:", Kind::Edit { max_length: 1024 }).picks(Picks::Reference),
        Field::new(DRAFT, "", Kind::Edit { max_length: 0 }),
    ]))
};

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::ChartSeriesFacts;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, ModelChange, Revision, WorkbookId};
    use crate::dialog::Target;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_series_are_added_moved_and_named_before_ok() {
        let at = Key(0, 1, 1, 1);
        let target = Target { workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1), areas: vec![Area(at, at)], active: at };
        let mut state = State::new((FAMILY.spec)(&target), []);
        let series = |name: &str, column: &str| ChartSeriesFacts {
            name: name.into(),
            texts: ChartSeriesTexts { name: format!("Sheet1!${column}$1"), categories: "Sheet1!$A$2:$A$4".into(), values: format!("Sheet1!${column}$2:${column}$4"), ..Default::default() },
            ..Default::default()
        };
        let facts = ChartFacts { series: vec![series("North", "B"), series("South", "C")], ..Default::default() };
        state.set_text(LABELS, "=Sheet1!$A$2:$A$4");
        show(&mut state, &Draft::of(&facts), 0);
        state.settle();
        assert!(matches!((FAMILY.commit)(&state, &target), Ok(Commit::Nothing)));
        assert_eq!(state.text(SERIES_NAME), "=Sheet1!$B$1");

        press(&mut state, DOWN);
        press(&mut state, ADD);
        assert_eq!(state.text(VALUES), "={1}");
        state.set_text(SERIES_NAME, "Plan & more");
        changed(&mut state, SERIES_NAME);
        state.set_text(VALUES, "=D2:D4");
        changed(&mut state, VALUES);
        let names: Vec<_> = state.list_choices(LIST).iter().map(|row| row.label.to_string()).collect();
        assert_eq!(names, ["South", "North", "Plan && more"]);
        assert!(!(FAMILY.enabled)(&state, RANGE));

        let Ok(Commit::Edit(batch)) = (FAMILY.commit)(&state, &target) else { panic!("a change") };
        let [Change::Model(ModelChange::ChangeChart { change: ChartEdit::Data(entries), .. })] = &batch.changes[..] else { panic!("the series") };
        assert_eq!(entries.iter().map(|entry| entry.was).collect::<Vec<_>>(), [Some(1), Some(0), None]);
        assert_eq!(entries[2].texts, ChartSeriesTexts { name: "\"Plan & more\"".into(), categories: "Sheet1!$A$2:$A$4".into(), values: "D2:D4".into(), ..Default::default() });
    }

    /// Only a bubble chart asks for sizes, and a new series of it begins with one.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__bubbles_have_sizes() {
        let at = Key(0, 1, 1, 1);
        let target = Target { workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1), areas: vec![Area(at, at)], active: at };
        for (kind, sized) in [(ChartChoice::Scatter, false), (ChartChoice::Bubble, true)] {
            let mut state = State::new((FAMILY.spec)(&target), []);
            show(&mut state, &Draft::of(&ChartFacts { kind: Some(kind), ..Default::default() }), 0);
            state.settle();
            assert_eq!((FAMILY.shown)(&state, SIZES), sized, "{kind:?}");
            press(&mut state, ADD);
            let new = |state: &State| Draft::read(state).rows[0].entry.texts.sizes.clone();
            assert_eq!((state.text(SIZES), new(&state).as_str()), if sized { ("={1}", "{1}") } else { ("", "") });
            if sized {
                state.set_text(SIZES, "=D2:D4");
                changed(&mut state, SIZES);
                assert_eq!(new(&state), "D2:D4");
            }
        }
    }
}
