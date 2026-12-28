//! The parts of the chart that is selected. A second drawing of it that is not seen lies over the picture and takes the
//! clicks, so that a part answers where it is painted: a title, the legend, an axis, a series. A second click on a series
//! or on the legend takes the point or the entry, and one on a title writes in it. Delete takes the part away.

use calc_skin::{ChartEdit, ChartFacts, ChartPart, ObjectRect, SourceRef};
use dna_formula_ui::style::styled;
use dna_kit::charts::{ActiveChart, choose_part, chosen_part};
use dna_kit::{Invocation, Session, commands::CommandId};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::Element;

use super::object_drag::{self, Grip};
use super::objects::pixels;

/// What a click takes: the part, and what a second click takes within it.
type Hit = (ChartPart, Option<ChartPart>);

/// A title that is written in.
#[derive(Clone, PartialEq)]
struct Entry {
    part: ChartPart,
    before: String,
    /// What is written so far, for a sheet that is drawn again meanwhile.
    draft: String,
}

#[derive(Clone, Copy, Default)]
struct TitleEntry(RwSignal<Option<Entry>>);

/// How the chosen part is marked, in pixels of the chart.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    Frame([f64; 4]),
    Dot(f64, f64),
}

/// A series with more marks than this has dots on the first ones only.
const MOST: usize = 400;

fn facts(session: Session) -> Option<ChartFacts> {
    session.local::<ActiveChart>().0.get_untracked().map(|chart| chart.facts.clone())
}

/// The markup inside of the picture's `data:` address.
fn markup(url: &str) -> Option<String> {
    let bytes = window().atob(url.split_once("base64,")?.1).ok()?;
    // Each character stands for one byte of the text.
    String::from_utf8(bytes.chars().map(|byte| byte as u8).collect()).ok()
}

/// The part an element of the drawing belongs to.
fn part_of(element: &Element, facts: &ChartFacts) -> Option<Hit> {
    let number = |name: &str| element.get_attribute(name)?.parse::<u32>().ok();
    let series = || {
        let drawn = number("data-series").unwrap_or(0);
        facts.series.iter().position(|series| series.drawn == Some(drawn)).map(|at| at as u32)
    };
    if let Some(text) = element.get_attribute("data-chart-text") {
        return match text.as_str() {
            "title" => Some((ChartPart::Title, None)),
            "legend" => {
                let entry = element.closest("[data-entry]").ok().flatten().and_then(|entry| entry.get_attribute("data-entry")?.parse().ok());
                Some((ChartPart::Legend, entry.map(ChartPart::LegendEntry)))
            }
            text => match text.split_once(':')? {
                ("axis", id) => Some((ChartPart::Axis(id.parse().ok()?), None)),
                ("axis-title", id) => Some((ChartPart::AxisTitle(id.parse().ok()?), None)),
                _ => None,
            },
        };
    }
    let kind = element.get_attribute("data-dnacalc").unwrap_or_default();
    match kind.as_str() {
        "chart-legend" => Some((ChartPart::Legend, number("data-entry").map(ChartPart::LegendEntry))),
        "chart-gridline" | "chart-radar-ring" | "chart-radar-spoke" => {
            let minor = element.get_attribute("data-minor").as_deref() == Some("true");
            Some((ChartPart::Gridlines { axis: number("data-axis")?, minor }, None))
        }
        "chart-axis-line" | "chart-axis-ticks" => Some((ChartPart::Axis(number("data-axis")?), None)),
        "chart-value-label" | "chart-data-label" => {
            let series = series()?;
            Some((ChartPart::Labels(series), number("data-point").map(|point| ChartPart::Label { series, point })))
        }
        "chart-error-bar" => Some((ChartPart::ErrorBars(series()?), None)),
        "chart-trendline" => Some((ChartPart::Trendline { series: series()?, line: number("data-line")? }, None)),
        "chart-up-down-bar" => Some((ChartPart::UpDownBars, None)),
        "chart-high-low" => Some((ChartPart::HighLowLines, None)),
        "chart-drop-line" => Some((ChartPart::DropLines, None)),
        "chart-data-table" => Some((ChartPart::DataTable, None)),
        kind if kind.starts_with("chart-table-") => Some((ChartPart::DataTable, None)),
        kind if kind == "chart-mark" || element.has_attribute("data-series") => {
            let series = series()?;
            Some((ChartPart::Series(series), number("data-point").map(|point| ChartPart::Point { series, point })))
        }
        _ => None,
    }
}

/// The parts that are chosen by their whole place, by the names the drawing gives these.
fn place_name(part: ChartPart) -> Option<String> {
    match part {
        ChartPart::Title => Some("title".into()),
        ChartPart::Legend => Some("legend".into()),
        ChartPart::PlotArea => Some("plot".into()),
        ChartPart::AxisTitle(id) => Some(format!("axis-title:{id}")),
        _ => None,
    }
}

fn all(root: &Element, selector: &str) -> Vec<Element> {
    let Ok(found) = root.query_selector_all(selector) else { return Vec::new() };
    (0..found.length()).filter_map(|at| found.get(at)?.dyn_into().ok()).collect()
}

/// The place of an element in the chart.
fn place(root: &Element, element: &Element) -> [f64; 4] {
    let (whole, own) = (root.get_bounding_client_rect(), element.get_bounding_client_rect());
    [own.left() - whole.left(), own.top() - whole.top(), own.width(), own.height()]
}

fn place_of(root: &Element, name: &str) -> Option<[f64; 4]> {
    let found = root.query_selector(&format!("[data-place='{name}']")).ok()??;
    Some(place(root, &found))
}

/// What a click at this point of the window takes: the part that is painted there, or the one whose place it is.
fn hit(root: &Element, target: Option<Element>, x: f64, y: f64, facts: &ChartFacts) -> Option<Hit> {
    let painted = target.and_then(|target| target.closest("[data-chart-text], [data-series], [data-dnacalc]").ok().flatten())
        .and_then(|element| part_of(&element, facts));
    if painted.is_some() {
        return painted;
    }
    let whole = root.get_bounding_client_rect();
    let (x, y) = (x - whole.left(), y - whole.top());
    let inside = |name: &str| place_of(root, name)
        .is_some_and(|[left, top, width, height]| (left..=left + width).contains(&x) && (top..=top + height).contains(&y));
    let titles = facts.axes.iter().map(|axis| ChartPart::AxisTitle(axis.id));
    let parts = [ChartPart::Title, ChartPart::Legend].into_iter().chain(titles);
    parts.into_iter().find(|part| place_name(*part).is_some_and(|name| inside(&name)))
        .or_else(|| inside("plot-inside").then_some(ChartPart::PlotArea))
        .map(|part| (part, None))
}

/// The marks of the chosen part.
fn marks(root: &Element, part: ChartPart, facts: &ChartFacts) -> Vec<Mark> {
    if let Some(name) = place_name(part) {
        return place_of(root, &name).map(Mark::Frame).into_iter().collect();
    }
    let around = |[x, y, w, h]: [f64; 4]| Mark::Frame([x - 2., y - 2., w + 4., h + 4.]);
    // Not by its group's own box: Firefox adds the place of the drawing inside a group twice.
    if let ChartPart::LegendEntry(entry) = part {
        return place_of(root, &format!("legend-entry:{entry}")).map(around).into_iter().collect();
    }
    let own: Vec<([f64; 4], bool)> = all(root, "[data-chart-text], [data-series], [data-dnacalc], [data-entry]").into_iter()
        .filter(|element| part_of(element, facts).is_some_and(|(whole, one)| whole == part || one == Some(part)))
        .filter(|element| element.get_attribute("visibility").is_none())
        // The line of a series has no dots beside those of its points.
        .filter(|element| !matches!(part, ChartPart::Series(_)) || element.has_attribute("data-point"))
        .take(MOST)
        .map(|element| (place(root, &element), element.tag_name() == "rect"))
        .collect();
    let all_of_them = || own.iter().map(|(place, _)| *place).reduce(|[x, y, w, h], [x2, y2, w2, h2]| {
        let (left, top) = (x.min(x2), y.min(y2));
        [left, top, (x + w).max(x2 + w2) - left, (y + h).max(y2 + h2) - top]
    });
    match part {
        ChartPart::Axis(_) | ChartPart::DataTable => all_of_them().map(around).into_iter().collect(),
        ChartPart::Labels(_) | ChartPart::Label { .. } => own.into_iter().map(|(place, _)| Mark::Frame(place)).collect(),
        ChartPart::Gridlines { .. } => own.into_iter().flat_map(|([x, y, w, h], _)| {
            if w > h { [Mark::Dot(x, y + h / 2.), Mark::Dot(x + w, y + h / 2.)] } else { [Mark::Dot(x + w / 2., y), Mark::Dot(x + w / 2., y + h)] }
        }).collect(),
        _ => own.into_iter().flat_map(|([x, y, w, h], corners)| {
            if corners {
                vec![Mark::Dot(x, y), Mark::Dot(x + w, y), Mark::Dot(x, y + h), Mark::Dot(x + w, y + h)]
            } else {
                vec![Mark::Dot(x + w / 2., y + h / 2.)]
            }
        }).collect(),
    }
}

/// The text of a title as the chart shows it.
fn text_of(facts: &ChartFacts, part: ChartPart) -> Option<String> {
    match part {
        ChartPart::Title => facts.title.clone(),
        ChartPart::AxisTitle(id) => facts.axes.iter().find(|axis| axis.id == id)?.title.clone(),
        _ => None,
    }
}

/// The label of a point as it is drawn.
fn label_of(root: &Element, facts: &ChartFacts, part: ChartPart) -> Option<Element> {
    matches!(part, ChartPart::Label { .. }).then_some(())?;
    all(root, "[data-dnacalc=chart-value-label], [data-dnacalc=chart-data-label]").into_iter()
        .find(|element| part_of(element, facts).is_some_and(|(_, one)| one == Some(part)))
}

/// Writes in the title, or the label, that was clicked.
fn write_in(session: Session, root: Option<Element>, part: ChartPart) {
    let entry = session.mounted::<TitleEntry>().0;
    let writable = session.command_state(&CommandId::new("grid.delete-objects")).is_some_and(|state| state.enabled);
    if entry.with_untracked(Option::is_none) && writable && let Some(before) = facts(session).and_then(|facts| text_of(&facts, part).or_else(|| label_of(&root?, &facts, part)?.text_content())) {
        entry.set(Some(Entry { part, draft: before.clone(), before }));
    }
}

/// Takes what is written, if anything is.
fn written(session: Session) -> bool {
    let Some(entry) = session.mounted::<TitleEntry>().0.try_update(Option::take).flatten() else { return false };
    if entry.draft != entry.before {
        let _ = super::charts::design(session, "Edit Text", |_| ChartEdit::Text { part: entry.part, text: entry.draft });
    }
    true
}

/// A title, the legend or the plot area while a person drags it or one of its edges.
#[derive(Clone, Copy)]
struct Pull {
    part: ChartPart,
    /// None once it is let go: the part's frame stays where it was put until the chart is drawn so.
    pointer: Option<i32>,
    from: (f64, f64),
    /// Which edges move: left or top, none, right or bottom. Neither where the whole part moves.
    grip: (i8, i8),
    frame: [f64; 4],
    whole: (f64, f64),
    now: Option<[f64; 4]>,
}

#[derive(Clone, Copy, Default)]
struct Pulling {
    pull: RwSignal<Option<Pull>>,
    /// The click that comes after a drag chooses nothing.
    ended: RwSignal<bool>,
}

/// The least size of a part, in pixels.
const LEAST: f64 = 12.;

impl Pull {
    /// The part's place once the pointer went this far. It stays within the chart.
    fn moved(&self, dx: f64, dy: f64) -> [f64; 4] {
        let along = |at: f64, size: f64, whole: f64, by: f64, grip: i8, grips: bool| match (grips, grip) {
            (false, _) => ((at + by).clamp(0., (whole - size).max(0.)), size),
            (true, 0) => (at, size),
            (true, 1) => (at, (size + by).clamp(LEAST, (whole - at).max(LEAST))),
            (true, _) => {
                let left = (at + by).clamp(0., (at + size - LEAST).max(0.));
                (left, at + size - left)
            }
        };
        let grips = self.grip != (0, 0);
        let ([x, y, width, height], (whole, high)) = (self.frame, self.whole);
        let ((x, width), (y, height)) = (along(x, width, whole, dx, self.grip.0, grips), along(y, height, high, dy, self.grip.1, grips));
        [x, y, width, height]
    }
}

/// The part that a press here would move, and by which of its edges.
fn pull(session: Session, root: &Element, facts: &ChartFacts, hit: Option<Hit>, event: &leptos::ev::PointerEvent) -> Option<Pull> {
    let allowed = session.command_state(&CommandId::new("grid.chart-element")).is_some_and(|state| state.enabled);
    if event.button() != 0 || dna_kit::mac::control_held(event) || !allowed {
        return None;
    }
    let grip = event.target().and_then(|target| target.dyn_into::<Element>().ok()).and_then(|target| target.get_attribute("data-grip"));
    let (part, grip) = match grip {
        Some(grip) => (untrack(|| chosen_part(session))?, serde_json::from_str(&grip).ok()?),
        // A label is dragged once it is chosen alone.
        None => match (hit?, untrack(|| chosen_part(session))) {
            ((_, Some(one @ ChartPart::Label { .. })), Some(held)) if held == one => (one, (0, 0)),
            ((whole, _), _) => (whole, (0, 0)),
        },
    };
    let frame = match part {
        ChartPart::Label { .. } => place(root, &label_of(root, facts, part)?),
        _ => place_of(root, &place_name(part)?)?,
    };
    let [.., wide, high] = place(root, root);
    let from = (f64::from(event.client_x()), f64::from(event.client_y()));
    Some(Pull { part, pointer: Some(event.pointer_id()), from, grip, frame, whole: (wide, high), now: None })
}

/// The drag is over: the part stands where it is drawn now.
fn put(session: Session, pull: Pull) -> Result<(), String> {
    let Some([x, y, width, height]) = pull.now else { return Ok(()) };
    if let ChartPart::Label { series, point } = pull.part {
        let part = |by: f64, whole: f64| (by / whole.max(1.) * 1e6).round() as i32;
        let by = [part(x - pull.frame[0], pull.whole.0), part(y - pull.frame[1], pull.whole.1)];
        return super::charts::design(session, "Move", |_| ChartEdit::MoveLabel { series, point, by });
    }
    let share = |at: f64, whole: f64| (at / whole.max(1.) * 1e6).round() as u32;
    let ((left, wide), (top, high)) = ((share(x, pull.whole.0), share(width, pull.whole.0)), (share(y, pull.whole.1), share(height, pull.whole.1)));
    let place = [left, top, wide.min(1_000_000u32.saturating_sub(left)), high.min(1_000_000u32.saturating_sub(top))];
    let label = if pull.grip == (0, 0) { "Move" } else { "Size" };
    super::charts::design(session, label, |_| ChartEdit::Place { part: pull.part, place })
}

/// Forgets a drag that was let go.
pub(super) fn settle(session: Session) {
    let pull = session.mounted::<Pulling>().pull;
    if pull.with_untracked(|pull| pull.is_some_and(|pull| pull.pointer.is_none())) {
        pull.set(None);
    }
}

/// Escape gives up the drag of a part, or goes back from the part to the chart.
pub(super) fn cancel(session: Session) -> bool {
    let pulling = session.mounted::<Pulling>();
    if pulling.pull.get_untracked().is_some_and(|pull| pull.pointer.is_some()) {
        pulling.pull.set(None);
        pulling.ended.set(true);
        return true;
    }
    let chosen = untrack(|| chosen_part(session)).is_some();
    if chosen {
        choose_part(session, None);
    }
    chosen
}

/// The parts that are drawn, in the order the arrow keys take, each with its points or entries. The chart itself is
/// before the first.
fn drawn(root: &Element, facts: &ChartFacts) -> Vec<(ChartPart, Vec<ChartPart>)> {
    let mut parts: Vec<(ChartPart, Vec<ChartPart>)> = Vec::new();
    let mut add = |(whole, one): Hit| {
        let at = parts.iter().position(|(part, _)| *part == whole).unwrap_or_else(|| {
            parts.push((whole, Vec::new()));
            parts.len() - 1
        });
        parts[at].1.extend(one);
    };
    let named = [ChartPart::PlotArea, ChartPart::Title, ChartPart::Legend].into_iter().chain(facts.axes.iter().map(|axis| ChartPart::AxisTitle(axis.id)));
    named.filter(|part| place_name(*part).and_then(|name| place_of(root, &name)).is_some()).for_each(|part| add((part, None)));
    all(root, "[data-chart-text], [data-series], [data-dnacalc]").iter()
        .filter(|element| element.get_attribute("visibility").is_none())
        .filter_map(|element| part_of(element, facts)).for_each(add);
    let place = |part: &ChartPart| match *part {
        ChartPart::PlotArea => (0, 0, 0),
        ChartPart::Axis(_) => (1, 0, 0),
        ChartPart::AxisTitle(_) => (2, 0, 0),
        ChartPart::Gridlines { .. } => (3, 0, 0),
        ChartPart::Title => (4, 0, 0),
        ChartPart::Legend | ChartPart::LegendEntry(_) => (5, 0, 0),
        ChartPart::DataTable => (6, 0, 0),
        ChartPart::DropLines | ChartPart::HighLowLines | ChartPart::UpDownBars => (7, 0, 0),
        ChartPart::Series(series) | ChartPart::Point { series, .. } => (8, series, 0),
        ChartPart::Labels(series) | ChartPart::Label { series, .. } => (8, series, 1),
        ChartPart::ErrorBars(series) => (8, series, 2),
        ChartPart::Trendline { series, .. } => (8, series, 3),
    };
    parts.sort_by_key(|(part, _)| place(part));
    for (_, ones) in &mut parts {
        ones.sort_by_key(|one| match *one {
            ChartPart::Point { point, .. } | ChartPart::Label { point, .. } => point,
            ChartPart::LegendEntry(entry) => entry,
            _ => 0,
        });
        ones.dedup();
    }
    parts
}

/// Chooses the next part or the one before, and with `each` stops at every point of a series and entry of the legend.
/// Says whether a chart is there for it.
pub(super) fn step(session: Session, forward: bool, each: bool) -> bool {
    let root = document().query_selector("[data-dnacalc=chart-parts]").ok().flatten();
    let (Some(root), Some(facts)) = (root, facts(session)) else { return false };
    let mut stops = vec![(None, None)];
    for (whole, ones) in drawn(&root, &facts) {
        stops.push((Some(whole), None));
        if each {
            stops.extend(ones.into_iter().map(|one| (Some(whole), Some(one))));
        }
    }
    let now = untrack(|| chosen_part(session));
    // A point is left for the next part from its series.
    let held = match now {
        Some(ChartPart::Point { series, .. }) if !each => Some(ChartPart::Series(series)),
        Some(ChartPart::Label { series, .. }) if !each => Some(ChartPart::Labels(series)),
        Some(ChartPart::LegendEntry(_)) if !each => Some(ChartPart::Legend),
        now => now,
    };
    let at = stops.iter().position(|(whole, one)| one.or(*whole) == held).unwrap_or(0);
    let next = (at + if forward { 1 } else { stops.len() - 1 }) % stops.len();
    choose_part(session, stops[next].1.or(stops[next].0));
    true
}

/// Takes the chosen part away, and says whether there was one.
pub(super) fn remove(session: Session) -> Result<bool, String> {
    let Some(part) = untrack(|| chosen_part(session)) else { return Ok(false) };
    if part == ChartPart::PlotArea {
        return Err("The plot area cannot be deleted.".into());
    }
    super::charts::design(session, "Delete", |_| ChartEdit::Remove(part))?;
    choose_part(session, None);
    Ok(true)
}

/// Lies over a chart at `rect` while that one is selected alone. `dragged` is where a drag has it now.
pub(super) fn layer(
    session: Session,
    source: SourceRef,
    url: String,
    rect: ObjectRect,
    dragged: impl Fn() -> Option<ObjectRect> + Clone + Send + Sync + 'static,
) -> AnyView {
    let own = source.clone();
    let alone = Memo::new(move |_| session.selection().is_some_and(|selection| selection.target == own));
    let beside = { let (source, dragged) = (source.clone(), dragged.clone()); move || super::chart_buttons::beside(session, source.clone(), { let dragged = dragged.clone(); move || dragged().unwrap_or(rect) }) };
    view! { {move || alone.get().then(|| surface(session, Some(source.clone()), &url, Some(rect), dragged.clone()))} {move || alone.get().then(|| beside())} }.into_any()
}

/// Lies over the chart of a chart sheet, which is as large as its frame.
pub(super) fn sheet_layer(session: Session, source: SourceRef, url: &str) -> AnyView {
    view! {
        {surface(session, None, url, None, || None)}
        {super::chart_buttons::within(session, source)}
    }.into_any()
}

fn surface(
    session: Session,
    // The object on a worksheet, or none on a chart sheet.
    source: Option<SourceRef>,
    url: &str,
    rect: Option<ObjectRect>,
    dragged: impl Fn() -> Option<ObjectRect> + Clone + Send + Sync + 'static,
) -> AnyView {
    let Some(markup) = markup(url) else { return ().into_any() };
    let root = NodeRef::<leptos::html::Div>::new();
    let pressed = StoredValue::new(None::<Hit>);
    let shown = RwSignal::new(Vec::<Mark>::new());
    let object = source.is_some();
    let active = session.local::<ActiveChart>().0;
    let pulling = session.mounted::<Pulling>();
    let pulled = move || pulling.pull.get().and_then(|pull| pull.now);
    let sized = move || matches!(chosen_part(session), Some(ChartPart::Legend | ChartPart::PlotArea));
    Effect::new(move |_| {
        let part = chosen_part(session);
        let Some(root) = root.get() else { return };
        // The keys are the chart's while nothing else has them.
        if !object && document().active_element().is_none_or(|held| held.tag_name() == "BODY") {
            let _ = root.focus();
        }
        let next = part.and_then(|part| active.with(|chart| chart.as_ref().map(|chart| marks(&root, part, &chart.facts)))).unwrap_or_default();
        if shown.with_untracked(|now| *now != next) {
            shown.set(next);
        }
    });
    let under = move |event: &leptos::ev::MouseEvent| {
        let (root, facts) = (root.get_untracked()?, facts(session)?);
        let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        hit(&root, target, f64::from(event.client_x()), f64::from(event.client_y()), &facts)
    };
    // The keys go to the worksheet, or to the chart where there is none.
    let grid = move || match session.mounted::<super::autofit::GridElement>().0.get_untracked().filter(|_| object) {
        Some(grid) => drop(grid.focus()),
        None => root.get_untracked().into_iter().for_each(|root| drop(root.focus())),
    };
    let at = move || rect.map(|rect| dragged().filter(|at| at.width == rect.width && at.height == rect.height).unwrap_or(rect));
    let (left, top) = (at.clone(), at);
    let (press_target, click_target, menu_target) = (source.clone(), source.clone(), source);
    view! {
        <div class="dna-chart-parts" data-dnacalc="chart-parts" aria-hidden="true" node_ref=root
            class:dna-chart-parts-whole=!object tabindex=(!object).then_some("0")
            style:left=move || left().map(|at| pixels(at.x)) style:top=move || top().map(|at| pixels(at.y))
            style:width=rect.map(|rect| pixels(rect.width)) style:height=rect.map(|rect| pixels(rect.height))
            on:keydown=move |event| {
                if object || event.ctrl_key() || event.meta_key() || event.alt_key() || event.shift_key() {
                    return;
                }
                let taken = match event.key().as_str() {
                    "Delete" => remove(session) != Ok(false),
                    "ArrowUp" => step(session, true, false),
                    "ArrowDown" => step(session, false, false),
                    "ArrowRight" => step(session, true, true),
                    "ArrowLeft" => step(session, false, true),
                    _ => false,
                };
                if taken {
                    event.stop_propagation();
                    event.prevent_default();
                }
            }
            on:pointerdown=move |event| {
                let hit = under(&event);
                pressed.set_value(hit);
                pulling.ended.set(false);
                if let (Some(root), Some(facts)) = (root.get_untracked(), facts(session)) && let Some(pull) = pull(session, &root, &facts, hit, &event) && root.set_pointer_capture(event.pointer_id()).is_ok() {
                    return pulling.pull.set(Some(pull));
                }
                if let Some(target) = &press_target {
                    object_drag::press(session, target, Grip::Move, false, &event);
                }
            }
            on:pointermove=move |event| {
                let Some(mut pull) = pulling.pull.get_untracked().filter(|pull| pull.pointer == Some(event.pointer_id())) else { return };
                let (dx, dy) = (f64::from(event.client_x()) - pull.from.0, f64::from(event.client_y()) - pull.from.1);
                if pull.now.is_none() {
                    if dx.abs().max(dy.abs()) < 3. {
                        return;
                    }
                    choose_part(session, Some(pull.part));
                }
                event.prevent_default();
                pull.now = Some(pull.moved(dx, dy));
                pulling.pull.set(Some(pull));
            }
            on:pointerup=move |event| {
                let Some(pull) = pulling.pull.get_untracked().filter(|pull| pull.pointer == Some(event.pointer_id())) else { return };
                pulling.pull.set(pull.now.map(|_| Pull { pointer: None, ..pull }));
                pulling.ended.set(pull.now.is_some());
                if put(session, pull).is_err() {
                    settle(session);
                }
            }
            on:pointercancel=move |_| pulling.pull.set(None)
            on:click=move |event| {
                if pulling.ended.get_untracked() {
                    pulling.ended.set(false);
                    return grid();
                }
                if object && object_drag::ends(session) {
                    return;
                }
                if object && dna_kit::mac::control_held(&event) {
                    let _ = session.run(&Invocation { command: CommandId::new("grid.select-object"), args: serde_json::json!((&click_target, true)) });
                } else {
                    let now = untrack(|| chosen_part(session));
                    let next = pressed.get_value().map(|(whole, one)| {
                        let within = now.is_some_and(|now| now == whole || one.is_some_and(|one| std::mem::discriminant(&one) == std::mem::discriminant(&now)));
                        if within { one.unwrap_or(whole) } else { whole }
                    });
                    choose_part(session, next);
                    if let Some(part @ (ChartPart::Title | ChartPart::AxisTitle(_) | ChartPart::Label { .. })) = next.filter(|_| next == now) {
                        return write_in(session, root.get_untracked().map(Into::into), part);
                    }
                }
                grid();
            }
            on:dblclick=move |_| {
                let part = untrack(|| chosen_part(session));
                // The second click began to write in these.
                if !matches!(part, Some(ChartPart::Title | ChartPart::AxisTitle(_) | ChartPart::Label { .. })) && let Some(open) = super::charts::opened(part) {
                    let _ = session.command(open);
                }
            }
            on:contextmenu=move |event| {
                let now = untrack(|| chosen_part(session));
                match under(&event) {
                    Some((whole, one)) if now != Some(whole) && (one.is_none() || now != one) => choose_part(session, Some(whole)),
                    None => choose_part(session, None),
                    _ => {}
                }
                if let Some(target) = &menu_target {
                    super::object_menu::on_context(session, target, event);
                }
            }>
            <div class="dna-chart-parts-drawing" use:styled=markup></div>
            {move || shown.get().into_iter().map(|mark| match (mark, pulled()) {
                // The frame of a part that is dragged goes along, with its dots and grips.
                (Mark::Frame(_), Some(now)) => Mark::Frame(now),
                (mark, _) => mark,
            }).map(|mark| match mark {
                Mark::Frame([x, y, width, height]) => view! {
                    <span class="dna-chart-chosen" style:left=pixels(x) style:top=pixels(y) style:width=pixels(width) style:height=pixels(height)></span>
                    {[(x, y), (x + width, y), (x, y + height), (x + width, y + height)].map(|(x, y)| dot(x, y))}
                    // The legend and the plot area change their size by these.
                    {sized().then(|| GRIPS.map(|(across, down)| {
                        let at = |at: f64, size: f64, side: i8| pixels(at + size * f64::from(side + 1) / 2.);
                        view! {
                            <span class="dna-chart-dot dna-chart-grip" data-grip=format!("[{across},{down}]")
                                style:left=at(x, width, across) style:top=at(y, height, down)
                                style:cursor=match (across, down) { (0, _) => "ns-resize", (_, 0) => "ew-resize", (a, b) if a == b => "nwse-resize", _ => "nesw-resize" }></span>
                        }
                    }))}
                }.into_any(),
                Mark::Dot(x, y) => dot(x, y).into_any(),
            }).collect_view()}
            {move || pulled().map(|[x, y, width, height]| view! {
                <span class="dna-chart-chosen dna-chart-pulled" style:left=pixels(x) style:top=pixels(y) style:width=pixels(width) style:height=pixels(height)></span>
            })}
            {move || session.mounted::<TitleEntry>().0.with(|entry| entry.as_ref().map(|entry| entry.part)).map(|part| field(session, root, part, grid))}
        </div>
    }.into_any()
}

const GRIPS: [(i8, i8); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

fn dot(x: f64, y: f64) -> impl IntoView {
    view! { <span class="dna-chart-dot" style:left=pixels(x) style:top=pixels(y)></span> }
}

/// The field over a title. Escape, or a click elsewhere, keeps what is written, as in Excel.
fn field(session: Session, root: NodeRef<leptos::html::Div>, part: ChartPart, grid: impl Fn() + Copy + 'static) -> AnyView {
    let input = NodeRef::<leptos::html::Textarea>::new();
    let entry = session.mounted::<TitleEntry>().0;
    let place = root.get_untracked().and_then(|root| {
        let own = match place_name(part) {
            Some(name) => place_of(&root, &name)?,
            None => place(&root, &label_of(&root, &facts(session)?, part)?),
        };
        Some((place(&root, &root), own))
    });
    let Some(([.., whole, _], [x, y, width, height])) = place else { return ().into_any() };
    // The field lies level, over the middle of the title.
    let line = width.min(height);
    let room = (width.max(height) + 40.).max(140.).min(whole);
    let left = (x + width / 2. - room / 2.).clamp(0., (whole - room).max(0.));
    let top = (y + height / 2. - line / 2.).max(0.);
    Effect::new(move |_| {
        if let Some(field) = input.get() {
            request_animation_frame(move || {
                let _ = field.focus();
                field.select();
            });
        }
    });
    view! {
        <textarea node_ref=input class="dna-chart-title-entry" data-dnacalc="chart-title-text" aria-label="Text of the title" rows="1"
            prop:value=entry.with_untracked(|entry| entry.as_ref().map(|entry| entry.draft.clone()).unwrap_or_default())
            style:left=pixels(left) style:top=pixels(top) style:width=pixels(room) style:height=pixels(line + 4.) style:font-size=pixels(line * 0.62)
            on:pointerdown=move |event| event.stop_propagation()
            on:click=move |event| event.stop_propagation()
            on:contextmenu=move |event| event.stop_propagation()
            on:input=move |event| {
                let text = event_target_value(&event);
                entry.update_untracked(|entry| if let Some(entry) = entry { entry.draft = text });
            }
            on:blur=move |_| { written(session); }
            on:keydown=move |event| {
                event.stop_propagation();
                if event.key() == "Escape" {
                    event.prevent_default();
                    written(session);
                    grid();
                }
            }></textarea>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__a_part_stays_within_the_chart_while_it_is_dragged() {
        let pull = |grip| Pull { part: ChartPart::Legend, pointer: Some(1), from: (0., 0.), grip, frame: [300., 100., 80., 60.], whole: (400., 200.), now: None };
        assert_eq!(pull((0, 0)).moved(-50., 10.), [250., 110., 80., 60.]);
        assert_eq!(pull((0, 0)).moved(500., -500.), [320., 0., 80., 60.]);
        assert_eq!(pull((-1, 0)).moved(-100., 30.), [200., 100., 180., 60.]);
        assert_eq!(pull((-1, -1)).moved(500., -500.), [368., 0., LEAST, 160.]);
        assert_eq!(pull((1, 1)).moved(500., 500.), [300., 100., 100., 100.]);
    }
}
