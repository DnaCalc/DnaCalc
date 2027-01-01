//! The status strip as an ordered list of keyed items.
//!
//! Each view has its own strip, and a layout can place one more as the `status-strip` block. What a strip
//! shows is a [`StripLayout`]: its items in order and the selection figures it starts with. Classic's items are
//! Excel's and stay as they are; its figures are the person's choice, as in Excel's Customize Status Bar. Any
//! other view can order, leave out or hide its strip. A refusal is never lost with it: while no strip on the
//! page has the notice item, [`refusal_overlay`] says it.

use super::strip_form::{self, Part};
use super::status_bar;
pub use super::status_bar::{Figure, SelectionFigures};
use calc_skin::grid::Key;
use calc_skin::query::{self, Census};
use calc_skin::{SourceRef, ViewId};
use dna_kit::commands::{Args, Invocation};
use dna_forms::{Event, Value};
use dna_kit::page::blocks::{BlockFocus, BlockSpec, Region};
use dna_kit::pane_form::{self, mark};
use dna_kit::view::PartContext;
use dna_kit::{InputMode, Live, Located, Registry, Session, Slot, ViewCommand};
use dna_skin_runtime::view::status_part;
use leptos::{ev::MouseEvent, prelude::*};
use serde_json::json;
use std::collections::BTreeMap;

pub const ARRANGE: &str = "strip.arrange";
pub const RESET: &str = "strip.reset";
pub const HIDE: &str = "strip.hide";
pub const SHOW: &str = "strip.show";
pub const BLOCK: &str = "status-strip";

/// One thing a strip can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StripItem {
    /// `Application.StatusBar`, which stands in the place of Ready.
    ApplicationStatus,
    Mode,
    GroupedSheets,
    /// Overtype, Extend, Add, End and Scroll Lock.
    Flags,
    Calculation,
    /// What the view works out while a person explores, which a click suspends.
    Background,
    /// How many cells show an error value now.
    Errors,
    /// Where the selection is when the view shows something coarser, or not at all.
    Location,
    /// The difference of two compared cells.
    Difference,
    HeldEdits,
    Clipboard,
    /// The last refusal or the last notice.
    Notice,
    /// The RTD topics the workbook listens to.
    LiveData,
    /// What the macros of the workbook may do, which opens the Macro security dialog.
    Macros,
    /// Agent proposals that wait for the person.
    Agent,
    Figures,
    SheetView,
    ZoomSlider,
    /// The zoom percentage, which opens the Zoom dialog.
    Zoom,
    /// The zoom percentage to read.
    ZoomLevel,
}

impl StripItem {
    pub const ALL: [(Self, &'static str); 20] = [
        (Self::ApplicationStatus, "application-status"),
        (Self::Mode, "mode"),
        (Self::GroupedSheets, "grouped-sheets"),
        (Self::Flags, "flags"),
        (Self::Calculation, "calculation"),
        (Self::Background, "background"),
        (Self::Errors, "errors"),
        (Self::Location, "location"),
        (Self::Difference, "difference"),
        (Self::HeldEdits, "held-edits"),
        (Self::Clipboard, "clipboard"),
        (Self::Notice, "notice"),
        (Self::LiveData, "live-data"),
        (Self::Macros, "macros"),
        (Self::Agent, "agent"),
        (Self::Figures, "figures"),
        (Self::SheetView, "sheet-view"),
        (Self::ZoomSlider, "zoom-slider"),
        (Self::Zoom, "zoom"),
        (Self::ZoomLevel, "zoom-level"),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL.iter().find(|(item, _)| *item == self).expect("every item is listed").1
    }

    fn named(id: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, known)| *known == id).map(|(item, _)| *item)
    }
}

/// What one strip shows, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripLayout {
    pub items: Vec<StripItem>,
    pub figures: Vec<Figure>,
}

impl StripLayout {
    /// Excel's status bar, with DNA Calc's notices.
    pub fn classic() -> Self {
        use StripItem as Item;
        let mut layout = Self::general();
        layout.items.retain(|item| *item != Item::ZoomLevel);
        layout.items.extend([Item::SheetView, Item::ZoomSlider, Item::Zoom]);
        layout
    }

    /// What every other view starts with.
    pub fn general() -> Self {
        use StripItem as Item;
        Self {
            items: vec![
                Item::ApplicationStatus,
                Item::Mode,
                Item::GroupedSheets,
                Item::Flags,
                Item::Calculation,
                Item::Background,
                Item::Macros,
                Item::Location,
                Item::Difference,
                Item::HeldEdits,
                Item::Clipboard,
                Item::Notice,
                Item::Figures,
                Item::ZoomLevel,
            ],
            figures: Figure::usual(),
        }
    }

    fn of(session: Session, view: &ViewId) -> Self {
        if let Some(document) = session.view_document(view) {
            let status = &document.manifest.chrome.status;
            let items = status.iter().filter_map(|part| StripItem::named(status_part(part))).collect();
            return Self { items, figures: Figure::usual() };
        }
        if excel_owns(session, view) { Self::classic() } else { Self::general() }
    }
}

/// A view that declares Excel's strip has Excel's contents, and only Excel's own customization changes them.
fn excel_owns(session: Session, view: &ViewId) -> bool {
    session.layout_of(view).strip == dna_kit::StripContents::Excel
}

#[derive(Clone)]
struct Choice {
    layout: StripLayout,
    hidden: bool,
}

/// What a person or a layout chose for each strip that is not as it starts.
#[derive(Clone, Copy, Default)]
struct Choices(RwSignal<BTreeMap<String, Choice>>);

/// Whose strip it is. A view's strip follows the view on the stage.
#[derive(Clone, Copy)]
pub(super) enum Place {
    View,
    Block(StoredValue<(String, StripLayout)>),
}

impl Place {
    fn key(self, session: Session) -> String {
        match self {
            Self::View => view_key(&session.view()),
            Self::Block(block) => block.with_value(|(id, _)| format!("block:{id}")),
        }
    }

    fn start(self, session: Session) -> StripLayout {
        match self {
            Self::View => StripLayout::of(session, &session.view()),
            Self::Block(block) => block.with_value(|(_, layout)| layout.clone()),
        }
    }

    pub(super) fn layout(self, session: Session) -> StripLayout {
        let key = self.key(session);
        session.local::<Choices>().0
            .with(|choices| choices.get(&key).map(|choice| choice.layout.clone()))
            .unwrap_or_else(|| self.start(session))
    }

    /// Shows or hides one figure, in Excel's place among the ones already there.
    pub(super) fn toggle_figure(self, session: Session, figure: Figure) {
        let (key, mut layout) = untrack(|| (self.key(session), self.layout(session)));
        if layout.figures.contains(&figure) {
            layout.figures.retain(|shown| *shown != figure);
        } else {
            let at = layout.figures.iter().position(|shown| *shown > figure).unwrap_or(layout.figures.len());
            layout.figures.insert(at, figure);
        }
        change(session, key, layout);
    }
}

fn view_key(view: &ViewId) -> String {
    format!("view:{}", view.0)
}

fn change(session: Session, key: String, layout: StripLayout) {
    session.local::<Choices>().0.update(|choices| {
        let hidden = choices.get(&key).is_some_and(|choice| choice.hidden);
        choices.insert(key, Choice { layout, hidden });
    });
}

/// What a view's strip shows, or `None` while the view leaves it out.
pub fn layout(session: Session, view: &ViewId) -> Option<StripLayout> {
    session.local::<Choices>().0.with(|choices| match choices.get(&view_key(view)) {
        Some(choice) if choice.hidden => None,
        Some(choice) => Some(choice.layout.clone()),
        // A document that names no part has no strip.
        None => Some(StripLayout::of(session, view)).filter(|layout| !layout.items.is_empty()),
    })
}

/// Orders a view's items and figures. `None` leaves that list as it is.
pub fn arrange(
    session: Session,
    view: &ViewId,
    items: Option<Vec<StripItem>>,
    figures: Option<Vec<Figure>>,
) -> Result<(), String> {
    let own = excel_owns(session, view);
    let key = view_key(view);
    let mut layout = untrack(|| {
        session.local::<Choices>().0.with(|choices| choices.get(&key).map(|choice| choice.layout.clone()))
    })
    .unwrap_or_else(|| StripLayout::of(session, view));
    if let Some(items) = items {
        once(&items, StripItem::id)?;
        if own && items != layout.items {
            return Err("Classic keeps the items of Excel's status bar".into());
        }
        layout.items = items;
    }
    if let Some(mut figures) = figures {
        once(&figures, Figure::id)?;
        if own {
            figures.sort();
        }
        layout.figures = figures;
    }
    change(session, key, layout);
    Ok(())
}

fn once<T: Copy + PartialEq>(list: &[T], id: fn(T) -> &'static str) -> Result<(), String> {
    match list.iter().enumerate().find(|(at, item)| list[..*at].contains(item)) {
        Some((_, item)) => Err(format!("{} is listed twice", id(*item))),
        None => Ok(()),
    }
}

/// Leaves a view's strip out, or brings it back as it was.
pub fn set_hidden(session: Session, view: &ViewId, hidden: bool) -> Result<(), String> {
    if hidden && excel_owns(session, view) {
        return Err("Classic keeps its status bar".into());
    }
    session.local::<Choices>().0.update(|choices| {
        choices
            .entry(view_key(view))
            .or_insert_with(|| Choice { layout: StripLayout::of(session, view), hidden })
            .hidden = hidden;
    });
    Ok(())
}

fn items_of(value: &serde_json::Value) -> Result<Vec<StripItem>, String> {
    listed(value, StripItem::named)
}

fn figures_of(value: &serde_json::Value) -> Result<Vec<Figure>, String> {
    listed(value, Figure::named)
}

fn listed<T>(value: &serde_json::Value, named: fn(&str) -> Option<T>) -> Result<Vec<T>, String> {
    value.as_array().ok_or("Give a list")?.iter()
        .map(|id| id.as_str().and_then(named).ok_or_else(|| format!("The status strip has no {id}")))
        .collect()
}

/// The two lists as a command and the block take them.
fn members() -> serde_json::Value {
    let items: Vec<&str> = StripItem::ALL.iter().map(|(_, id)| *id).collect();
    let figures: Vec<&str> = Figure::ALL.iter().map(|(figure, _)| figure.id()).collect();
    json!({
        "items": { "type": "array", "items": { "type": "string", "enum": items } },
        "figures": { "type": "array", "items": { "type": "string", "enum": figures } },
    })
}

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    let hide = move |hidden| move |_: &Invocation| set_hidden(session, &untrack(|| session.view()), hidden);
    vec![
        ViewCommand::global(ARRANGE, "Arrange the status strip", &[], move |invocation| {
            let items = invocation.args.get("items").map(items_of).transpose()?;
            let figures = invocation.args.get("figures").map(figures_of).transpose()?;
            arrange(session, &untrack(|| session.view()), items, figures)
        })
        .args(Args::Schema(json!({
            "type": "object", "additionalProperties": false, "properties": members(),
        }))),
        ViewCommand::global(RESET, "Reset the status strip", &[], move |_| {
            let key = view_key(&untrack(|| session.view()));
            session.local::<Choices>().0.update(|choices| {
                choices.remove(&key);
            });
            Ok(())
        }),
        ViewCommand::global(HIDE, "Hide the status strip", &[], hide(true)),
        ViewCommand::global(SHOW, "Show the status strip", &[], hide(false)),
    ]
}

/// How many mounted strips have the notice item.
#[derive(Clone, Copy, Default)]
struct NoticeSlots(RwSignal<usize>);

/// Says that a part mounted here shows [`Session::notice`], for as long as it is mounted.
pub fn claim_notice(session: Session) {
    let slots = session.local::<NoticeSlots>().0;
    slots.update(|slots| *slots += 1);
    on_cleanup(move || {
        slots.try_update(|slots| *slots -= 1);
    });
}

/// The refusal nothing on the page shows, for the shell's overlay.
pub fn uncovered_refusal(session: Session) -> Option<String> {
    if session.local::<NoticeSlots>().0.get() > 0 && super::host_desktop::small_form(session).is_none() {
        return None;
    }
    session.last_refusal()?;
    Some(session.notice()).filter(|text| !text.is_empty())
}

pub(super) fn refusal_overlay(session: Session) -> impl IntoView {
    move || uncovered_refusal(session).map(|text| view! {
        <p class="dna-refusal-overlay" role="alert" data-dnacalc="refusal">{text}</p>
    })
}

/// Where the mounted view has the selection. The stage sets it with each view it mounts.
#[derive(Clone, Copy)]
pub(super) struct Locator {
    /// By slot: the stage, then the view beside it.
    locate: StoredValue<[Option<Locate>; 2], LocalStorage>,
    mounted: RwSignal<u64>,
}

pub(super) type Locate = Box<dyn Fn(&calc_skin::Selection) -> Located>;

impl Default for Locator {
    fn default() -> Self {
        Self { locate: StoredValue::new_local([None, None]), mounted: RwSignal::new(0) }
    }
}

impl Locator {
    pub(super) fn set(self, slot: Slot, locate: Option<Locate>) {
        self.locate.update_value(|held| held[slot as usize] = locate);
        self.mounted.update(|count| *count += 1);
    }

    fn text(self, session: Session) -> Option<String> {
        self.mounted.track();
        let selection = session.selection()?;
        let slot = session.focused_slot() as usize;
        self.locate.with_value(|locate| match locate[slot].as_ref()?(&selection) {
            Located::Exact => None,
            Located::Within { label } => Some(format!("In {label}")),
            Located::Absent => Some("The selection is not in this view".to_owned()),
        })
    }
}

/// The strip of the view on the stage, while the view has one.
pub(super) fn of_view(session: Session) -> impl IntoView {
    let shown = Memo::new(move |_| layout(session, &session.view()).is_some());
    view! { <Show when=move || shown.get()>{strip(session, Place::View)}</Show> }
}

fn strip(session: Session, place: Place) -> impl IntoView {
    let items = Memo::new(move |_| place.layout(session).items);
    let held = RwSignal::new(BTreeMap::<&'static str, Memo<Vec<Part>>>::new());
    let footer = NodeRef::<leptos::html::Footer>::new();
    let size = pane_form::watched(footer);
    let form = Memo::new(move |_| {
        let held = held.get();
        let parts = |item: &StripItem| held.get(item.id()).map(|parts| parts.get()).unwrap_or_default();
        let items = items.get();
        // The figures, the view buttons and the zoom stand at the right, with all that follows them.
        let ends = items.iter().position(|item| {
            matches!(item, StripItem::Figures | StripItem::SheetView | StripItem::ZoomSlider | StripItem::Zoom | StripItem::ZoomLevel)
        });
        let (left, right) = items.split_at(ends.unwrap_or(items.len()));
        // The sign that steps are kept stands at the end of the bar.
        let sign = if matches!(place, Place::View) && dna_kit::steps::on(session) { 18. } else { 0. };
        strip_form::form((size.get().0 - sign).max(0.), left.iter().flat_map(parts).collect(), right.iter().flat_map(parts).collect())
    });
    let on_event = Callback::new(move |event: Event| match event {
        Event::Pressed { id } if id == AGENT => {
            let _ = session.command("proposal.open");
        }
        Event::Pressed { id } if id == MACROS => {
            let _ = session.command(dna_kit::dialogs::macro_security::OPEN);
        }
        Event::Pressed { id } if id == CALCULATION => {
            let _ = session.command("calc.calculate");
        }
        Event::Pressed { id } if id == BACKGROUND => {
            if let Some(work) = session.local::<dna_kit::view::InBackground>().0.get_untracked() {
                let _ = session.command(work.command);
            }
        }
        Event::Pressed { id } => status_bar::press(session, &id),
        Event::Changed { value: Value::Number(percent), .. } => status_bar::zoom_to(session, percent),
        _ => {}
    });
    let ready = pane_form::ready();
    view! {
        <footer class="dna-book-strip" role="status" data-dnacalc="strip" node_ref=footer
            on:contextmenu=move |event: MouseEvent| {
                if items.with_untracked(|items| items.contains(&StripItem::Figures)) {
                    status_bar::open_chooser(session, place, &event);
                }
            }>
            // An item that moves keeps what it reads.
            <For each=move || items.get() key=|item| *item children=move |item| {
                let read = reader(session, place, items, item);
                held.update(|held| {
                    held.insert(item.id(), read);
                });
                on_cleanup(move || {
                    held.try_update(|held| held.remove(item.id()));
                });
            }/>
            <Show when=move || ready.get() && size.with(|size| size.0 > 0.)>
                {dna_kit::menu_form::drawn(form.into(), on_event)}
            </Show>
        </footer>
    }
}

const AGENT: &str = "agent-state";
const MACROS: &str = "macro-security";
const CALCULATION: &str = "calculation";
const BACKGROUND: &str = "background";

/// What an item shows, read for as long as the strip has it.
fn reader(session: Session, place: Place, items: Memo<Vec<StripItem>>, item: StripItem) -> Memo<Vec<Part>> {
    let one = |name: &'static str, text: Option<String>| -> Vec<Part> {
        text.filter(|text| !text.is_empty()).map(|text| Part::text(name, text)).into_iter().collect()
    };
    match item {
        StripItem::ApplicationStatus => Memo::new(move |_| one("application-status", session.application_status())),
        StripItem::Mode => Memo::new(move |_| {
            let replaced = items.with(|items| items.contains(&StripItem::ApplicationStatus))
                && session.mode() == InputMode::Ready && session.application_status().is_some();
            let text = match session.mode() {
                InputMode::Ready if session.working() => "Working",
                InputMode::NotebookCommand if session.local::<dna_kit::view::FieldEntry>().0.get() => InputMode::Edit.label(),
                mode => mode.label(),
            };
            vec![Part { shown: !replaced, ..Part::text("mode", text) }]
        }),
        StripItem::GroupedSheets => Memo::new(move |_| {
            let grouped = session.selection().map_or(0, |selection| selection.grouped.len());
            let text = (grouped > 0).then(|| Part { bold: true, ..Part::text("grouped-sheets", format!("Grouped: {grouped} sheets")) });
            text.into_iter().collect()
        }),
        StripItem::Flags => Memo::new(move |_| flags(session)),
        StripItem::Calculation => calculation(session),
        StripItem::Background => Memo::new(move |_| {
            let work = session.local::<dna_kit::view::InBackground>().0.get();
            work.map(|work| Part { marks: vec![mark("data-command", work.command)], ..Part::button(BACKGROUND, &work.tip, work.text) }).into_iter().collect()
        }),
        StripItem::Errors => {
            let read = session.following::<query::CensusOf>();
            Memo::new(move |_| match read.at(Some(query::CensusOf { scope: SourceRef::Workbook })) {
                Live::Ready(answer) => one("error-count", error_count(&answer.body)),
                _ => Vec::new(),
            })
        }
        StripItem::Location => {
            let locator = session.local::<Locator>();
            Memo::new(move |_| one("location", locator.text(session)))
        }
        StripItem::Difference => difference(session),
        StripItem::HeldEdits => Memo::new(move |_| one("held-edits", match session.held_edits() {
            0 => None,
            1 => Some("1 Notebook cell edited, not run".into()),
            count => Some(format!("{count} Notebook cells edited, not run")),
        })),
        StripItem::Clipboard => Memo::new(move |_| [
            one("clipboard", dna_kit::paste_special::clipboard_notice(session).map(Into::into)),
            vec![Part::text("border-pen", session.local::<dna_kit::border_pen::BorderPen>().notice().map(String::from).unwrap_or_default())],
            vec![Part::text("object-pen", session.local::<dna_kit::shapes::ObjectPen>().notice().map(String::from).unwrap_or_default())],
            vec![Part::text("object-picker", session.local::<dna_kit::shapes::ObjectPicker>().notice().map(String::from).unwrap_or_default())],
        ].concat()),
        StripItem::Notice => {
            claim_notice(session);
            Memo::new(move |_| one("notice", Some(session.notice())))
        }
        StripItem::LiveData => {
            let read = session.following::<query::SourceInventory>();
            Memo::new(move |_| {
                let Live::Ready(answer) = read.at(Some(query::SourceInventory)) else { return Vec::new() };
                one("live-data", match answer.body.topics.len() {
                    0 => None,
                    1 => Some("1 live topic".to_owned()),
                    count => Some(format!("{count} live topics")),
                })
            })
        }
        StripItem::Macros => Memo::new(move |_| {
            let file = session.summary().and_then(|book| book.file_macros).filter(|file| !file.levels.is_empty());
            let Some(file) = file else { return Vec::new() };
            let level = file.runs_at();
            let marks = vec![mark("data-command", dna_kit::dialogs::macro_security::OPEN)];
            vec![Part { marks, ..Part::button(MACROS, level.meaning(), format!("Macros: {}", level.label())) }]
        }),
        StripItem::Agent => Memo::new(move |_| {
            let text = match session.summary().map_or(0, |book| book.pending_proposals) {
                0 => return Vec::new(),
                1 => "1 agent proposal".to_owned(),
                count => format!("{count} agent proposals"),
            };
            vec![Part { marks: vec![mark("data-command", "proposal.open")], ..Part::button(AGENT, &text, text.clone()) }]
        }),
        StripItem::Figures => status_bar::figures(session, place),
        StripItem::SheetView => Memo::new(move |_| status_bar::sheet_views(session)),
        StripItem::ZoomSlider => Memo::new(move |_| status_bar::zoom_slider(session)),
        StripItem::Zoom => Memo::new(move |_| status_bar::zoom_button(session)),
        StripItem::ZoomLevel => Memo::new(move |_| one("zoom", status_bar::zoom_level(session))),
    }
}

fn flags(session: Session) -> Vec<Part> {
    let flags: [(fn(Session) -> bool, &str, &str, &str); 5] = [
        (Session::overtype, "overtype", "Overtype", "OVR"),
        (Session::extending_selection, "extend-selection", "Extend Selection", "EXT"),
        (Session::adding_selection, "add-selection", "Add to Selection", "ADD"),
        (Session::end_mode, "end-mode", "End Mode", "END"),
        (Session::scroll_lock, "scroll-lock", "Scroll Lock", "SCRL"),
    ];
    flags.into_iter().filter(|flag| flag.0(session)).map(|(_, id, title, text)| Part { tip: title.to_owned(), ..Part::text(id, text) }).collect()
}

/// The state of calculation in words. As Excel does, it names the cell of a circular reference on the active sheet, and
/// says only that there is one when it is on another.
fn status_word(status: &query::CalcStatus, active: Option<Key>) -> String {
    match status.circular.filter(|_| status.activity == query::CalcActivity::Done) {
        Some(at) if active.is_some_and(|active| (active.0, active.1) == (at.0, at.1)) => format!("Circular References: {}", super::a1(at)),
        Some(_) => "Circular References".into(),
        None => match status.running {
            Some(done) => format!("{}: {done}%", status.word()),
            None => status.word().into(),
        },
    }
}

fn calculation(session: Session) -> Memo<Vec<Part>> {
    let read = session.following::<query::CalcState>();
    Memo::new(move |_| {
        let Live::Ready(answer) = read.at(Some(query::CalcState)) else { return Vec::new() };
        let status = answer.body;
        let running = status.activity == query::CalcActivity::Pending && status.running.is_some();
        let word = status_word(&status, session.active());
        // As in Excel, the word that says formulas are waiting is also what calculates them.
        let waits = status.activity == query::CalcActivity::Pending && !running;
        let (part, mut marks) = if waits {
            (Part::button(CALCULATION, "Calculate the formulas that are waiting (F9)", word), vec![mark("data-command", "calc.calculate")])
        } else {
            (Part::text(CALCULATION, word), Vec::new())
        };
        marks.push(mark("data-running", running.to_string()));
        vec![Part { marks, ..part }]
    })
}

/// The error values in a workbook, or `None` when there are none.
fn error_count(census: &Census) -> Option<String> {
    match census.sheets.iter().flat_map(|sheet| sheet.errors.values()).sum::<u64>() {
        0 => None,
        1 => Some("1 error".into()),
        count => Some(format!("{count} errors")),
    }
}

fn difference(session: Session) -> Memo<Vec<Part>> {
    let comparison = session.following::<query::CompareCells>();
    Memo::new(move |_| {
        let compared = session.compared_cells().map(|(left, right)| query::CompareCells { left, right });
        let Live::Ready(answer) = comparison.at(compared) else { return Vec::new() };
        let calc_skin::Evidence::Derived { body, .. } = answer.body else { return Vec::new() };
        let text = body.difference.map(|bits| format!("Difference {}", calc_skin::RawValue::Number { bits }.display()));
        text.map(|text| Part::text("compare-difference", text)).into_iter().collect()
    })
}

/// The strip as a block. Without properties it starts as a general view's strip does.
pub fn block_spec() -> BlockSpec {
    let mut spec = BlockSpec::new(BLOCK, "Status strip", &[Region::Status, Region::Chrome, Region::Page])
        .states(&["ready", "editing", "calculating", "refused"])
        .focus(BlockFocus::Tab)
        .example(json!({}), json!({ "items": ["mode", "calculation", "notice", "figures"], "figures": ["sum", "count"] }));
    let mut members = members();
    members["label"] = json!({ "type": "string" });
    spec.props_schema = json!({
        "type": "object", "additionalProperties": false, "required": [], "properties": members,
    });
    spec
}

pub(super) fn install_blocks(registry: &mut Registry) {
    registry.block(block_spec(), |part: PartContext| {
        let start = StripLayout::general();
        let items = part.props.get("items").map_or(Ok(start.items), items_of);
        let figures = part.props.get("figures").map_or(Ok(start.figures), figures_of);
        match (items, figures) {
            (Ok(items), Ok(figures)) => {
                let place = Place::Block(StoredValue::new((part.id, StripLayout { items, figures })));
                strip(part.session, place).into_any()
            }
            (Err(reason), _) | (_, Err(reason)) => view! { <p role="alert">{reason}</p> }.into_any(),
        }
    });
}
