//! The status strip as an ordered list of keyed items.
//!
//! Each view has its own strip, and a layout can place one more as the `status-strip` block. What a strip
//! shows is a [`StripLayout`]: its items in order and the selection figures it starts with. Classic's items are
//! Excel's and stay as they are; its figures are the person's choice, as in Excel's Customize Status Bar. Any
//! other view can order, leave out or hide its strip. A refusal is never lost with it: while no strip on the
//! page has the notice item, [`refusal_overlay`] says it.

use super::status_bar;
pub use super::status_bar::{Figure, SelectionFigures};
use calc_skin::grid::Key;
use calc_skin::query::{self, Census};
use calc_skin::{SourceRef, ViewId};
use dna_kit::commands::{Args, Invocation};
use dna_kit::page::blocks::{BlockFocus, BlockSpec, Region};
use dna_kit::view::PartContext;
use dna_kit::{InputMode, Live, Located, Registry, Session, Slot, ViewCommand};
use dna_skin_runtime::view::status_part;
use leptos::{ev::MouseEvent, prelude::*};
use serde_json::{Value, json};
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
    pub const ALL: [(Self, &'static str); 18] = [
        (Self::ApplicationStatus, "application-status"),
        (Self::Mode, "mode"),
        (Self::GroupedSheets, "grouped-sheets"),
        (Self::Flags, "flags"),
        (Self::Calculation, "calculation"),
        (Self::Errors, "errors"),
        (Self::Location, "location"),
        (Self::Difference, "difference"),
        (Self::HeldEdits, "held-edits"),
        (Self::Clipboard, "clipboard"),
        (Self::Notice, "notice"),
        (Self::LiveData, "live-data"),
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

fn items_of(value: &Value) -> Result<Vec<StripItem>, String> {
    listed(value, StripItem::named)
}

fn figures_of(value: &Value) -> Result<Vec<Figure>, String> {
    listed(value, Figure::named)
}

fn listed<T>(value: &Value, named: fn(&str) -> Option<T>) -> Result<Vec<T>, String> {
    value.as_array().ok_or("Give a list")?.iter()
        .map(|id| id.as_str().and_then(named).ok_or_else(|| format!("The status strip has no {id}")))
        .collect()
}

/// The two lists as a command and the block take them.
fn members() -> Value {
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
    if session.local::<NoticeSlots>().0.get() > 0 {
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
    view! {
        <footer class="dna-book-strip" role="status" data-dnacalc="strip"
            on:contextmenu=move |event: MouseEvent| {
                if items.with_untracked(|items| items.contains(&StripItem::Figures)) {
                    status_bar::open_chooser(session, place, &event);
                }
            }>
            // An item that moves keeps its element and what it reads.
            <For each=move || items.get() key=|item| *item children=move |item| draw(session, place, items, item)/>
        </footer>
    }
}

fn draw(session: Session, place: Place, items: Memo<Vec<StripItem>>, item: StripItem) -> AnyView {
    match item {
        StripItem::ApplicationStatus => status_bar::application_status(session).into_any(),
        StripItem::Mode => view! {
            <span data-dnacalc="mode" hidden=move || {
                items.with(|items| items.contains(&StripItem::ApplicationStatus))
                    && session.mode() == InputMode::Ready && session.application_status().is_some()
            }>{move || session.mode().label()}</span>
        }
        .into_any(),
        StripItem::GroupedSheets => (move || session.selection().filter(|s| !s.grouped.is_empty()).map(|s| view! {
            <span data-dnacalc="grouped-sheets">{format!("Grouped: {} sheets", s.grouped.len())}</span>
        }))
        .into_any(),
        StripItem::Flags => flags(session).into_any(),
        StripItem::Calculation => calculation(session).into_any(),
        StripItem::Errors => errors(session).into_any(),
        StripItem::Location => {
            let locator = session.local::<Locator>();
            view! { <span>{move || locator.text(session)}</span> }.into_any()
        }
        StripItem::Difference => difference(session).into_any(),
        StripItem::HeldEdits => view! {
            <span>{move || match session.held_edits() {
                0 => String::new(),
                1 => "1 Notebook cell edited, not run".into(),
                count => format!("{count} Notebook cells edited, not run"),
            }}</span>
        }
        .into_any(),
        StripItem::Clipboard => view! { <span>{move || dna_kit::paste_special::clipboard_notice(session)}</span>
            <span data-dnacalc="border-pen">{move || session.local::<dna_kit::border_pen::BorderPen>().notice()}</span>
            <span data-dnacalc="object-pen">{move || session.local::<dna_kit::shapes::ObjectPen>().notice()}</span>
            <span data-dnacalc="object-picker">{move || session.local::<dna_kit::shapes::ObjectPicker>().notice()}</span> }.into_any(),
        StripItem::Notice => {
            claim_notice(session);
            view! { <span data-dnacalc="notice">{move || session.notice()}</span> }.into_any()
        }
        StripItem::LiveData => live_data(session).into_any(),
        StripItem::Agent => agent(session).into_any(),
        StripItem::Figures => status_bar::figures(session, place).into_any(),
        StripItem::SheetView => status_bar::sheet_views(session).into_any(),
        StripItem::ZoomSlider => status_bar::zoom_slider(session).into_any(),
        StripItem::Zoom => status_bar::zoom_button(session).into_any(),
        StripItem::ZoomLevel => status_bar::zoom_level(session).into_any(),
    }
}

fn flags(session: Session) -> impl IntoView {
    let flag = move |on: fn(Session) -> bool, id: &'static str, title: &'static str, text: &'static str| {
        move || on(session).then(|| view! { <span data-dnacalc=id title=title>{text}</span> })
    };
    view! {
        {flag(Session::overtype, "overtype", "Overtype", "OVR")}
        {flag(Session::extending_selection, "extend-selection", "Extend Selection", "EXT")}
        {flag(Session::adding_selection, "add-selection", "Add to Selection", "ADD")}
        {flag(Session::end_mode, "end-mode", "End Mode", "END")}
        {flag(Session::scroll_lock, "scroll-lock", "Scroll Lock", "SCRL")}
    }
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

fn calculation(session: Session) -> impl IntoView {
    let read = session.following::<query::CalcState>();
    let status = Memo::new(move |_| match read.at(Some(query::CalcState)) {
        Live::Ready(answer) => Some(answer.body),
        _ => None,
    });
    view! {
        <span data-dnacalc="calculation" data-running=move || status.get().map(|status| {
            (status.activity == query::CalcActivity::Pending
                && (status.running.is_some() || status.mode != query::CalcMode::Manual)).to_string()
        })>{move || status.get().map(|status| status_word(&status, session.active()))}</span>
    }
}

/// The error values in a workbook, or `None` when there are none.
fn error_count(census: &Census) -> Option<String> {
    match census.sheets.iter().flat_map(|sheet| sheet.errors.values()).sum::<u64>() {
        0 => None,
        1 => Some("1 error".into()),
        count => Some(format!("{count} errors")),
    }
}

fn errors(session: Session) -> impl IntoView {
    let read = session.following::<query::CensusOf>();
    move || match read.at(Some(query::CensusOf { scope: SourceRef::Workbook })) {
        Live::Ready(answer) => error_count(&answer.body),
        _ => None,
    }
    .map(|text| view! { <span data-dnacalc="error-count">{text}</span> })
}

fn live_data(session: Session) -> impl IntoView {
    let read = session.following::<query::SourceInventory>();
    move || {
        let Live::Ready(answer) = read.at(Some(query::SourceInventory)) else { return None };
        let text = match answer.body.topics.len() {
            0 => return None,
            1 => "1 live topic".to_owned(),
            count => format!("{count} live topics"),
        };
        Some(view! { <span data-dnacalc="live-data">{text}</span> })
    }
}

fn agent(session: Session) -> impl IntoView {
    move || {
        let text = match session.summary()?.pending_proposals {
            0 => return None,
            1 => "1 agent proposal".to_owned(),
            count => format!("{count} agent proposals"),
        };
        Some(view! {
            <button type="button" data-dnacalc="agent-state" data-command="proposal.open"
                on:click=move |_| { let _ = session.command("proposal.open"); }>{text}</button>
        })
    }
}

fn difference(session: Session) -> impl IntoView {
    let comparison = session.following::<query::CompareCells>();
    move || {
        let compared = session.compared_cells().map(|(left, right)| query::CompareCells { left, right });
        let Live::Ready(answer) = comparison.at(compared) else { return None };
        let calc_skin::Evidence::Derived { body, .. } = answer.body else { return None };
        body.difference.map(|bits| view! {
            <span data-dnacalc="compare-difference">
                "Difference " {calc_skin::RawValue::Number { bits }.display()}
            </span>
        })
    }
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
