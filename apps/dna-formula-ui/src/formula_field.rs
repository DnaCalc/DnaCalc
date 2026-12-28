//! The formula field, shared by DNA OneCalc's surface and DNA Calc's formula bar: a text field with
//! calc-fml's syntax highlighting behind it, the bracket pair at the caret, the completion popup of
//! calc-func's function names, signature help for the call at the caret, and the function help
//! panel. Nothing here calculates: the assistance is calc-fml's ([`calc_fml::assist`]) and the help
//! text calc-func's ([`calc_func::help`]).
//!
//! [`FormulaAssist`] holds the field's state as signals over a text signal its owner keeps, so an
//! owner can set the text (DNA Calc shows the active cell's formula in it) and read it back. Each
//! part is its own view, placed by the owner: [`FormulaAssist::field`], [`FormulaAssist::popup`] and
//! [`FormulaAssist::help`]. Every element a person uses carries a
//! `data-onecalc` attribute naming its role, in both applications.
//!
//! Moved out of DNA OneCalc's surface (D3, `apps/dna-onecalc/src/surface.rs`) into this library,
//! which both apps depend on. It was ported there from DnaTreeCalc's
//! Leptos formula skin (`src/dnacalc-formula-skin-leptos/src/lib.rs` at DnaTreeCalc c68ecaa: the
//! editor, completion list, signature and help elements and their CSS) and DnaOneCalc's editor (at
//! 61e3979: the highlighted overlay behind the text field from
//! `src/dnaonecalc-host/src/ui/editor/render_projection.rs`, whose runs must reproduce the field's
//! text exactly so the caret does not drift), so DNA Calc uses the same field (dc-rif).
//!
//! The popup is reconciled in the event handlers that change the text or the caret.

use crate::editor::{
    BracketPair, Popup, PopupKey, bracket_pair_at, expects_reference, insert_call, popup_key,
    reference_span,
};
use calc_fml::assist::{self, CallSite, HighlightRun, TokenRole};
use calc_fml::parse_formula;
use calc_fml::syntax::TextSpan;
use calc_func::{FunctionCallTarget, help};
use calc_skin::{address::column_letters, grid::{Area, Direction}};
use leptos::prelude::*;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};

/// The worksheet direction that a browser arrow key names.
pub fn point_arrow_direction(key: &str) -> Option<Direction> {
    match key {
        "ArrowUp" => Some(Direction::Up),
        "ArrowDown" => Some(Direction::Down),
        "ArrowLeft" => Some(Direction::Left),
        "ArrowRight" => Some(Direction::Right),
        _ => None,
    }
}

/// The visible text under a pointer and its UTF-16 caret offset within the target.
pub fn caret_at_pointer(event: &leptos::ev::MouseEvent) -> Option<(String, u32)> {
    let document = document();
    if !js_sys::Reflect::has(document.as_ref(), &JsValue::from_str("caretPositionFromPoint")).ok()? {
        return None;
    }
    let hit = document.caret_position_from_point(event.client_x() as f32, event.client_y() as f32)?;
    let node = hit.offset_node()?;
    let target = event.target()?.dyn_into::<web_sys::Node>().ok()?;
    if !target.contains(Some(&node)) {
        return None;
    }
    Some((node.node_value()?, hit.offset()))
}

/// A text field can edit either an ordinary signal or one field of a portable model.
/// The binding holds reactive accessors; the owning application retains the text.
#[derive(Clone, Copy)]
pub struct TextBinding {
    read: Signal<String>,
    write: Callback<String>,
}
impl TextBinding {
    pub fn new(read: Signal<String>, write: impl Fn(String) + Send + Sync + 'static) -> Self {
        Self {
            read,
            write: Callback::new(write),
        }
    }
    pub fn get(self) -> String {
        self.read.get()
    }
    pub fn get_untracked(self) -> String {
        self.read.get_untracked()
    }
    pub fn with<U>(self, f: impl FnOnce(&String) -> U) -> U {
        self.read.with(f)
    }
    pub fn track(self) {
        self.read.track();
    }
    pub fn set(self, text: String) {
        self.write.run(text);
    }
}
impl From<RwSignal<String>> for TextBinding {
    fn from(text: RwSignal<String>) -> Self {
        Self::new(text.into(), move |next| text.set(next))
    }
}

/// Reactive access to a small value owned by the application model.
type StateMutation<T> = Box<dyn Fn(&mut dyn FnMut(&mut T)) + Send + Sync>;
pub struct StateBinding<T: Send + Sync + 'static> {
    read: Signal<T>,
    write: Callback<T>,
    mutate: StoredValue<StateMutation<T>>,
}
impl<T: Send + Sync> Copy for StateBinding<T> {}
impl<T: Send + Sync> Clone for StateBinding<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: Clone + Send + Sync + 'static> StateBinding<T> {
    pub fn new(read: Signal<T>, write: impl Fn(T) + Send + Sync + 'static) -> Self {
        let write = Callback::new(write);
        Self {
            read,
            write,
            mutate: StoredValue::new(Box::new(move |change| {
                let mut value = read.get_untracked();
                change(&mut value);
                write.run(value);
            })),
        }
    }
    pub fn new_with_update(
        read: Signal<T>,
        write: impl Fn(T) + Send + Sync + 'static,
        mutate: impl Fn(&mut dyn FnMut(&mut T)) + Send + Sync + 'static,
    ) -> Self {
        Self {
            read,
            write: Callback::new(write),
            mutate: StoredValue::new(Box::new(mutate)),
        }
    }
    pub fn with<U>(self, f: impl FnOnce(&T) -> U) -> U {
        self.read.with(f)
    }
    pub fn with_untracked<U>(self, f: impl FnOnce(&T) -> U) -> U {
        self.read.with_untracked(f)
    }
    pub fn try_update<U>(self, f: impl FnOnce(&mut T) -> U) -> Option<U> {
        let mut f = Some(f);
        let mut result = None;
        self.mutate.try_with_value(|mutate| {
            mutate(&mut |value| {
                result = Some(f.take().expect("one state update")(value));
            })
        });
        result
    }
    pub fn update(self, f: impl FnOnce(&mut T)) {
        self.try_update(f);
    }
    pub fn get(self) -> T {
        self.read.get()
    }
    pub fn get_untracked(self) -> T {
        self.read.get_untracked()
    }
    pub fn set(self, value: T) {
        self.write.run(value)
    }
    pub fn track(self) {
        self.read.track()
    }
}
/// The journal remains with its owner; edits do not clone the journal to change one entry.
pub trait HistoryStore: Send + Sync {
    fn available(&self, redo: bool) -> bool;
    fn start(&self, original: String, text: String, end: usize);
    fn record(&self, text: String, caret: usize);
    fn step(&self, redo: bool) -> Option<(String, usize)>;
}
#[derive(Clone, Copy)]
pub struct HistoryBinding(StoredValue<Box<dyn HistoryStore>>);
impl HistoryBinding {
    pub fn new(store: impl HistoryStore + 'static) -> Self {
        Self(StoredValue::new(Box::new(store)))
    }
    fn available(self, redo: bool) -> bool {
        self.0.with_value(|h| h.available(redo))
    }
    fn start(self, original: String, text: String, end: usize) {
        self.0.with_value(|h| h.start(original, text, end))
    }
    fn record(self, text: String, caret: usize) {
        self.0.with_value(|h| h.record(text, caret))
    }
    fn step(self, redo: bool) -> Option<(String, usize)> {
        self.0.try_with_value(|h| h.step(redo)).flatten()
    }
}
pub struct AssistBindings {
    pub caret: StateBinding<usize>,
    pub dismissed: StateBinding<Option<String>>,
    pub composing: StateBinding<bool>,
    pub readonly: StateBinding<bool>,
    pub history: HistoryBinding,
    pub popup: StateBinding<Popup>,
}
struct LocalHistory(RwSignal<calc_skin::editor::EditorState>);
impl HistoryStore for LocalHistory {
    fn available(&self, redo: bool) -> bool {
        self.0.with_untracked(|s| s.history.available(redo))
    }
    fn start(&self, original: String, text: String, end: usize) {
        self.0.update(|s| s.history.start(original, text, end));
    }
    fn record(&self, text: String, caret: usize) {
        self.0.update(|s| s.history.record(text, caret));
    }
    fn step(&self, redo: bool) -> Option<(String, usize)> {
        self.0.try_update(|s| s.history.step(redo)).flatten()
    }
}

/// What an owner gives the field to evaluate a selected part (F9): the part's start and length in
/// UTF-16 code units of the text, and the continuation for the formula text that gives its value,
/// or the reason there is none.
pub type PartEvaluator = Rc<dyn Fn(usize, usize, Box<dyn FnOnce(Result<String, String>)>)>;

/// The text before an F9 replaced a part, to restore with Escape.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PartUndo {
    before: String,
    after: String,
    start: usize,
    end: usize,
}

/// How a worksheet click changes the reference in a formula draft.
#[derive(Clone, Copy)]
pub enum PointClick {
    Replace,
    Extend,
    Append,
}

/// A worksheet heading used to pick an entire row, column or sheet in a formula.
#[derive(Clone, Copy)]
pub enum PointBand {
    Row(u32),
    Column(u32),
    Worksheet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointShape {
    Cells,
    Rows,
    Columns,
}

/// A worksheet-specific spelling for an exact pointed rectangle.
pub enum PointedCellReference {
    /// A table name resolves directly in the workbook.
    Table(String),
    /// A dynamic array uses the address of its anchor and the current worksheet qualifier.
    Spill(String),
    /// A defined name and the exact range the workbook resolved for it.
    Name { spelling: String, area: Area },
    /// A GETPIVOTDATA call for a clicked data cell, with its own worksheet qualifier.
    Pivot(String),
}

type PickedCellRange = dyn Fn((u32, u32, u32, u32), bool) -> Option<PointedCellReference>;
type PointingSheetNames = dyn Fn() -> Option<(String, Option<String>)>;

/// The worksheet or smaller grid a formula field points into.
#[derive(Clone)]
struct PointConfig {
    rows: u32,
    columns: u32,
    origin: Rc<dyn Fn() -> (u32, u32)>,
    keyboard_enabled: Option<Signal<bool>>,
    pointer_enabled: Option<Signal<bool>>,
    picked: Option<Rc<dyn Fn()>>,
    sheet_names: Option<Rc<PointingSheetNames>>,
    cell_range: Option<Rc<PickedCellRange>>,
    /// While this holds an arrow starts a reference at the caret even where none is expected
    /// (Excel's Point mode after F2).
    anywhere: Option<Signal<bool>>,
}

/// The reference point mode last wrote: where it is in the text, and the cells it spans.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pointing {
    span: TextSpan,
    anchor: (u32, u32),
    cursor: (u32, u32),
    shape: PointShape,
    named: Option<(String, Area)>,
}

impl Pointing {
    fn bounds(&self) -> (u32, u32, u32, u32) {
        (
            self.anchor.0.min(self.cursor.0),
            self.anchor.1.min(self.cursor.1),
            self.anchor.0.max(self.cursor.0),
            self.anchor.1.max(self.cursor.1),
        )
    }
}

/// The handles of the state only some owners use.
#[derive(Clone, Copy)]
struct Ext {
    scope: RwSignal<assist::Scope>,
    /// Whether the scope holds every function of the workbook, so that another name is one nobody has.
    known: RwSignal<bool>,
    /// The field has the keyboard.
    focused: RwSignal<bool>,
    /// While this doesn't hold, the owner has no use for completion and argument help.
    wanted: StoredValue<Option<Signal<bool>>>,
    focus: RwSignal<Option<TextSpan>>,
    part_status: RwSignal<String>,
    part: StoredValue<Option<PartEvaluator>, LocalStorage>,
    part_key: RwSignal<bool>,
    part_undo: RwSignal<Option<PartUndo>>,
    point: StoredValue<Option<PointConfig>, LocalStorage>,
    pointing: RwSignal<Option<Pointing>>,
    point_armed: RwSignal<bool>,
    literal_suggestion: StoredValue<Option<Signal<Option<String>>>>,
    automatic_suffix: StoredValue<Option<Signal<Option<&'static str>>>>,
    /// The field is a cell's own editor: what is typed is text or a number until it starts a formula.
    cell_entry: StoredValue<bool>,
    /// The field's element id, when the owner gives it one (a skip link's target); the
    /// completion list and its options take ids from it, for `aria-controls` and
    /// `aria-activedescendant`.
    dom_id: StoredValue<Option<&'static str>>,
}

/// The formula field's state over its owner's text signal. Every part is a signal, a memo or a node
/// reference, so the whole is `Copy` and its views can be placed anywhere in the owner's view.
#[derive(Clone, Copy)]
pub struct FormulaAssist {
    /// The field's text, kept by the owner.
    pub text: TextBinding,
    /// The caret, in UTF-16 code units.
    pub caret: StateBinding<usize>,
    pub popup: StateBinding<Popup>,
    /// The prefix whose completion the person dismissed, which stays hidden until it changes.
    dismissed: StateBinding<Option<String>>,
    /// The text field.
    pub field: NodeRef<leptos::html::Textarea>,
    pub composing: StateBinding<bool>,
    pub readonly: StateBinding<bool>,
    history: HistoryBinding,
    /// The state only some owners use (completion scope, F9, point mode, the trace focus), behind
    /// one handle: views copy this struct into every closure, so it stays small.
    ext: StoredValue<Ext, LocalStorage>,
    /// The function call the caret is in.
    pub call: Memo<Option<CallSite>>,
}

impl FormulaAssist {
    /// The field's state over `text`, with the caret at the start and the popup hidden.
    pub fn new(text: impl Into<TextBinding>) -> FormulaAssist {
        let text = text.into();
        let state = RwSignal::new(calc_skin::editor::EditorState::default());
        let popup = RwSignal::new(Popup::default());
        Self::new_with_state(
            text,
            AssistBindings {
                caret: StateBinding::new(
                    Signal::derive(move || state.with(|s| s.caret)),
                    move |v| state.update(|s| s.caret = v),
                ),
                dismissed: StateBinding::new(
                    Signal::derive(move || state.with(|s| s.dismissed.clone())),
                    move |v| state.update(|s| s.dismissed = v),
                ),
                composing: StateBinding::new(
                    Signal::derive(move || state.with(|s| s.composing)),
                    move |v| state.update(|s| s.composing = v),
                ),
                readonly: StateBinding::new(
                    Signal::derive(move || state.with(|s| s.readonly)),
                    move |v| state.update(|s| s.readonly = v),
                ),
                history: HistoryBinding::new(LocalHistory(state)),
                popup: StateBinding::new_with_update(
                    popup.into(),
                    move |p| popup.set(p),
                    move |f| {
                        popup.try_update(|p| f(p));
                    },
                ),
            },
        )
    }
    pub fn new_with_state(text: impl Into<TextBinding>, state: AssistBindings) -> FormulaAssist {
        let text = text.into();
        let AssistBindings {
            caret,
            dismissed,
            composing,
            readonly,
            history,
            popup,
        } = state;
        history.start(text.get_untracked(), text.get_untracked(), 0);
        let scope = RwSignal::new(assist::Scope::default());
        let call = Memo::new(move |_| {
            let caret = caret.get();
            scope
                .with(|scope| text.with(|text| assist::call_in(&parse_formula(text), caret, scope)))
        });
        FormulaAssist {
            text,
            caret,
            popup,
            dismissed,
            field: NodeRef::new(),
            composing,
            readonly,
            history,
            ext: StoredValue::new_local(Ext {
                scope,
                known: RwSignal::new(true),
                focused: RwSignal::new(false),
                wanted: StoredValue::new(None),
                focus: RwSignal::new(None),
                part_status: RwSignal::new(String::new()),
                part: StoredValue::new_local(None),
                part_key: RwSignal::new(true),
                part_undo: RwSignal::new(None),
                point: StoredValue::new_local(None),
                pointing: RwSignal::new(None),
                point_armed: RwSignal::new(true),
                literal_suggestion: StoredValue::new(None),
                automatic_suffix: StoredValue::new(None),
                cell_entry: StoredValue::new(false),
                dom_id: StoredValue::new(None),
            }),
            call,
        }
    }

    fn ext(self) -> Ext {
        self.ext.get_value()
    }

    /// Gives the field an element id (one field per page may take it: a skip link lands on it). The
    /// textarea keeps its own textbox role; `aria-controls` names the completion list and
    /// `aria-activedescendant` its selected option while the list is open.
    pub fn set_dom_id(self, id: &'static str) {
        self.ext().dom_id.set_value(Some(id));
    }

    /// Draw an optional suffix after the field text, without adding it to the draft.
    pub fn set_inline_literal_suggestion(self, suffix: Signal<Option<String>>) {
        self.ext().literal_suggestion.set_value(Some(suffix));
    }

    /// Shows what the workbook adds behind the text when it is entered, such as the percent sign of a percent cell.
    pub fn set_automatic_suffix(self, suffix: Signal<Option<&'static str>>) {
        self.ext().automatic_suffix.set_value(Some(suffix));
    }

    /// The field edits a cell: only a formula gets the colours of a formula's parts. Text and numbers are one plain run,
    /// and the field says so with `data-plain`, for the owner's stylesheet.
    pub fn edit_cell_entry(self) {
        self.ext().cell_entry.set_value(true);
    }

    /// The caller's defined names and registered functions, offered beside the catalogue; the
    /// owner sets it (DNA Calc from the workbook, OneCalc from its session).
    pub fn scope(self) -> RwSignal<assist::Scope> {
        self.ext().scope
    }

    /// Whether the scope holds every function there is, so that the help can say that nobody has a name. True at first.
    pub fn set_knows_functions(self, known: bool) {
        self.ext().known.set(known);
    }

    pub(crate) fn knows_functions(self) -> bool {
        self.ext().known.get()
    }

    /// The owner shows completion and argument help only while `wanted` holds, such as while its draft is open.
    pub fn show_help_while(self, wanted: Signal<bool>) {
        self.ext().wanted.set_value(Some(wanted));
    }

    /// Whether completion and argument help have a place now: the field has the keyboard and its owner a draft.
    pub(crate) fn help_wanted(self) -> bool {
        self.ext().focused.get() && self.ext().wanted.get_value().is_none_or(|wanted| wanted.get())
    }

    /// The field got or lost the keyboard. A field that leaves the page loses it when its state is gone already.
    pub fn set_focused(self, focused: bool) {
        if let Some(ext) = self.ext.try_get_value() {
            ext.focused.try_set(focused);
        }
    }

    /// Whether the formula's end is a reference that is being pointed at.
    pub(crate) fn points(self) -> bool {
        self.pointing().with(Option::is_some)
    }

    /// The part of the formula a trace step or an evaluated selection points at, drawn behind
    /// the text.
    pub fn focus(self) -> RwSignal<Option<TextSpan>> {
        self.ext().focus
    }

    /// What the last F9 said: the part evaluated, or why it was not.
    pub fn part_status(self) -> RwSignal<String> {
        self.ext().part_status
    }

    fn part(self) -> StoredValue<Option<PartEvaluator>, LocalStorage> {
        self.ext().part
    }

    fn part_undo(self) -> RwSignal<Option<PartUndo>> {
        self.ext().part_undo
    }

    fn point(self) -> StoredValue<Option<PointConfig>, LocalStorage> {
        self.ext().point
    }

    fn pointing(self) -> RwSignal<Option<Pointing>> {
        self.ext().pointing
    }

    /// Typing arms point mode (Excel's Enter mode); a click or a caret key disarms it (Edit mode).
    fn point_armed(self) -> RwSignal<bool> {
        self.ext().point_armed
    }

    /// Another field over the same text, completion, caret and local undo session.
    pub fn history_available(self, redo: bool) -> bool {
        self.text.track();
        self.caret.track();
        self.history.available(redo)
    }

    pub fn another_field(self) -> Self {
        Self {
            field: NodeRef::new(),
            ..self
        }
    }

    pub fn start_edit(self, original: String) {
        let text = self.text.get_untracked();
        let end = text.encode_utf16().count();
        self.caret.set(end);
        self.history.start(original, text, end);
        self.composing.set(false);
        self.pointing().set(None);
        self.point_armed().set(true);
        self.reset();
    }

    /// Reads the field's text and caret after an edit or a caret move, and reconciles the popup.
    pub fn sync_from_field(self, text_changed: bool) {
        let Some(field) = self.field.get_untracked() else {
            return;
        };
        let text = field.value();
        let at = field
            .selection_start()
            .ok()
            .flatten()
            .map_or(text.encode_utf16().count(), |at| at as usize);
        if text_changed {
            self.text.set(text.clone());
            self.history.record(text.clone(), at);
            self.part_undo().set(None);
            self.pointing().set(None);
            self.point_armed().set(true);
            self.focus().set(None);
        }
        self.caret.set(at);
        self.complete_at(&text, at, text_changed);
    }

    /// The list of completions for the caret at `at`, for an owner that keeps the text itself.
    pub fn complete_at(self, text: &str, at: usize, text_changed: bool) {
        if self.composing.get_untracked() {
            return;
        }
        let inside_reference = !text_changed && reference_span(text, at, at)
            .is_some_and(|span| span.start < at && at < span.end());
        let completion = if inside_reference {
            None
        } else {
            self.scope().with_untracked(|scope| assist::complete_in(text, at, scope))
        };
        let prefix_now = completion.as_ref().map(|c| c.prefix.clone());
        if self.dismissed.get_untracked() != prefix_now {
            self.dismissed.set(None);
        }
        let dismissed_prefix = self.dismissed.get_untracked();
        self.popup
            .update(|popup| popup.sync(completion, dismissed_prefix.as_deref()));
    }

    /// Accepts the popup's selected proposal into the text, with the caret after it.
    pub fn accept(self) {
        let text = self.text.get_untracked();
        let Some((next, at)) = self.popup.try_update(|popup| popup.accept(&text)).flatten() else {
            return;
        };
        self.place(next, at);
    }

    /// Inserts a call of `name` at the field's selection (a click in a function list).
    pub fn insert_function(self, name: &str) {
        let text = self.text.get_untracked();
        let (start, end) = match self.field.get_untracked() {
            Some(field) => (
                field.selection_start().ok().flatten().unwrap_or(0) as usize,
                field.selection_end().ok().flatten().unwrap_or(0) as usize,
            ),
            None => (0, 0),
        };
        let (next, at) = insert_call(&text, start, end, name);
        self.popup.set(Popup::Hidden);
        self.place(next, at);
    }

    /// Sets the text and puts the caret at `at`, in the field and in the signals.
    pub fn place(self, next: String, at: usize) {
        self.history.record(next.clone(), at);
        self.restore(next, at);
    }

    /// Replace the Range Finder operand and keep the active pointing cursor on the moved area.
    pub fn place_reference_range(
        self,
        text: String,
        replaced: (usize, usize),
        caret: usize,
        (top, left, bottom, right): (u32, u32, u32, u32),
    ) {
        let pointed = self.pointing().get_untracked().filter(|point| {
            point.shape == PointShape::Cells && (point.span.start, point.span.end()) == replaced
        });
        self.place(text, caret);
        if let Some(point) = pointed {
            let oriented = |first, last, before_first, before_last| {
                if before_first <= before_last { (first, last) } else { (last, first) }
            };
            let (anchor_row, cursor_row) = oriented(top, bottom, point.anchor.0, point.cursor.0);
            let (anchor_column, cursor_column) = oriented(left, right, point.anchor.1, point.cursor.1);
            self.pointing().set(Some(Pointing {
                span: TextSpan::new(replaced.0, caret - replaced.0),
                anchor: (anchor_row, anchor_column),
                cursor: (cursor_row, cursor_column),
                ..point
            }));
        }
    }

    /// Reflects an accepted model edit into the mounted field without writing its journal again.
    pub fn reflect(self, text: &str, at: usize) {
        if let Some(field) = self.field.get_untracked() {
            field.set_value(text);
            let _ = field.focus();
            let _ = field.set_selection_range(at as u32, at as u32);
        }
    }

    fn restore(self, next: String, at: usize) {
        self.reflect(&next, at);
        self.text.set(next);
        self.caret.set(at);
    }

    pub fn undo(self, redo: bool) {
        if self.readonly.get_untracked() || self.composing.get_untracked() {
            return;
        }
        if let Some((text, at)) = self.history.step(redo) {
            self.restore(text, at);
            self.sync_from_field(false);
        }
    }

    /// Include draft edits made by the owner in the field's undo history.
    pub fn record_bound_edits(self) {
        Effect::new(move |_| {
            let text = self.text.get();
            self.history.record(text, self.selection().1);
        });
    }

    /// Closes the popup and keeps it closed until the prefix changes.
    pub fn dismiss(self) {
        let prefix = self.popup.with_untracked(|popup| match popup {
            Popup::Open { completion, .. } => Some(completion.prefix.clone()),
            Popup::Hidden => None,
        });
        self.dismissed.set(prefix);
        self.popup.set(Popup::Hidden);
    }

    /// Hides the popup without remembering a dismissal (the owner replaced the text).
    pub fn reset(self) {
        self.dismissed.set(None);
        self.popup.set(Popup::Hidden);
    }

    /// Reopen the suggestions for the current caret after an explicit completion command.
    pub fn open_completion(self) {
        self.dismissed.set(None);
        self.sync_from_field(false);
    }

    /// Takes a key the open popup uses (arrows, Enter, Tab, Escape); `true` when it took it.
    pub fn popup_keydown(self, ev: &leptos::ev::KeyboardEvent) -> bool {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || ev.shift_key() {
            return false;
        }
        if !self.popup.with_untracked(Popup::is_open) {
            return false;
        }
        let Some(key) = popup_key(&ev.key()) else {
            return false;
        };
        ev.prevent_default();
        match key {
            PopupKey::Next => self.popup.update(|popup| popup.move_selection(1)),
            PopupKey::Previous => self.popup.update(|popup| popup.move_selection(-1)),
            PopupKey::Accept => self.accept(),
            PopupKey::Dismiss => self.dismiss(),
        }
        true
    }

    /// The editor: the highlighted runs behind a transparent text field. `diagnostics` are the
    /// spans of the text to underline. A key the popup does not take goes to `on_key`.
    pub fn field(
        self,
        diagnostics: Signal<Vec<TextSpan>>,
        on_key: Option<Callback<leptos::ev::KeyboardEvent>>,
        rows: u32,
        placeholder: &'static str,
    ) -> impl IntoView {
        self.field_named(diagnostics, on_key, rows, placeholder, None)
    }

    /// The same editor with native read-only behavior for a displayed value.
    pub fn field_with_read_only(
        self,
        diagnostics: Signal<Vec<TextSpan>>,
        on_key: Option<Callback<leptos::ev::KeyboardEvent>>,
        rows: u32,
        placeholder: &'static str,
        read_only: Signal<bool>,
    ) -> impl IntoView {
        self.field_inner(
            diagnostics,
            on_key,
            rows,
            placeholder,
            None,
            "Formula".into(),
            false,
            Some(read_only),
        )
    }

    /// The same field with an application role for an in-cell editor.
    pub fn field_named(
        self,
        diagnostics: Signal<Vec<TextSpan>>,
        on_key: Option<Callback<leptos::ev::KeyboardEvent>>,
        rows: u32,
        placeholder: &'static str,
        cell_role: Option<&'static str>,
    ) -> impl IntoView {
        self.field_labelled(
            diagnostics,
            on_key,
            rows,
            placeholder,
            cell_role,
            "Formula".into(),
        )
    }

    pub fn field_labelled(
        self,
        diagnostics: Signal<Vec<TextSpan>>,
        on_key: Option<Callback<leptos::ev::KeyboardEvent>>,
        rows: u32,
        placeholder: &'static str,
        cell_role: Option<&'static str>,
        label: String,
    ) -> impl IntoView {
        self.field_inner(
            diagnostics,
            on_key,
            rows,
            placeholder,
            cell_role,
            label,
            false,
            None,
        )
    }

    /// The same field with the completion list and the signature help drawn as a pop-up anchored
    /// at the caret, inside the field, as Excel draws them under its formula bar. The keys are the
    /// field's own: arrows choose, Tab or Enter accept, Escape closes.
    pub fn anchored_field(
        self,
        diagnostics: Signal<Vec<TextSpan>>,
        on_key: Option<Callback<leptos::ev::KeyboardEvent>>,
        rows: u32,
        placeholder: &'static str,
    ) -> impl IntoView {
        self.field_inner(
            diagnostics,
            on_key,
            rows,
            placeholder,
            None,
            "Formula".into(),
            true,
            None,
        )
    }

    /// An invisible copy of the text up to where the help belongs, laid out exactly as the field lays out its
    /// own, and a zero-width anchor after it: the help is placed from the anchor, so it
    /// follows the text through wrapped lines.
    fn caret_overlay(self, mirror: NodeRef<leptos::html::Div>) -> impl IntoView {
        let text = self.text;
        let before = move || {
            let at = self.card_start();
            text.with(|text| {
                let mut units = 0;
                text.chars()
                    .take_while(|c| {
                        let more = units < at;
                        units += c.len_utf16();
                        more
                    })
                    .collect::<String>()
            })
        };
        let anchor = NodeRef::<leptos::html::Span>::new();
        let place = move || {
            let at = anchor.get_untracked()?.get_bounding_client_rect();
            Some((at.left(), at.top(), at.bottom()))
        };
        view! {
            <div class="oc-mirror" data-onecalc="caret-overlay" node_ref=mirror>
                <span aria-hidden="true">{before}</span>
                <span class="oc-anchor" node_ref=anchor></span>
                {self.floating(place)}
            </div>
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn field_inner(
        self,
        diagnostics: Signal<Vec<TextSpan>>,
        on_key: Option<Callback<leptos::ev::KeyboardEvent>>,
        rows: u32,
        placeholder: &'static str,
        cell_role: Option<&'static str>,
        label: String,
        anchored: bool,
        read_only: Option<Signal<bool>>,
    ) -> impl IntoView {
        // The highlight and the bracket pair are this field's own: kept out of the struct, which
        // views copy into every closure (DNA Calc's command bar mounts near the wasm stack's size).
        let (caret, text_binding) = (self.caret, self.text);
        let cell_entry = self.ext().cell_entry.get_value();
        let plain = Memo::new(move |_| cell_entry && text_binding.with(|text| !shows_formula(text)));
        let runs = Memo::new(move |_| if plain.get() { Vec::new() } else { text_binding.with(|text| assist::highlight(text)) });
        let brackets = Memo::new(move |_| {
            let caret = caret.get();
            text_binding.with(|text| bracket_pair_at(text, caret))
        });
        let highlight = move || {
            let diagnostics = diagnostics.get();
            let pair = brackets.get();
            let focus = self.focus().get();
            if plain.get() {
                return view! { <span data-role="entry">{text_binding.with(String::clone)}</span> }.into_any();
            }
            runs.with(|runs| {
                runs.iter()
                    .map(|run| {
                        let mut classes = run_classes(run, &diagnostics, pair);
                        if let Some(focus) = focus
                            && focus.start < run.span.end()
                            && run.span.start < focus.end()
                        {
                            classes.push_str(" oc-focus");
                        }
                        let role = role_name(run.role);
                        let text = run.text.clone();
                        view! {
                            <span class=classes data-role=role>
                                {text}
                            </span>
                        }
                    })
                    .collect_view()
            })
            .into_any()
        };
        let text = self.text;
        let suffix = self.ext().literal_suggestion.get_value();
        let automatic = self.ext().automatic_suffix.get_value();
        let dom_id = self.ext().dom_id.get_value();
        let popup = self.popup;
        let controls = dom_id.map(|id| format!("{id}-completions"));
        let active = move || {
            let id = dom_id?;
            popup.with(|state| match state {
                Popup::Open { selected, .. } => Some(format!("{id}-completion-{selected}")),
                Popup::Hidden => None,
            })
        };
        let highlight_ref = NodeRef::<leptos::html::Pre>::new();
        let mirror_ref = NodeRef::<leptos::html::Div>::new();
        // The highlight and the caret mirror scroll with the text (a long formula in a short box).
        let sync_scroll = move || {
            if let Some(field) = self.field.get_untracked() {
                let top = field.scroll_top();
                if let Some(pre) = highlight_ref.get_untracked() {
                    pre.set_scroll_top(top);
                }
                if let Some(mirror) = mirror_ref.get_untracked() {
                    mirror.set_scroll_top(top);
                }
            }
        };
        view! {
            <div class="oc-editor" data-plain=move || plain.get().then_some("true")>
                <pre data-onecalc="highlight" aria-hidden="true" node_ref=highlight_ref>
                    {highlight}
                    {move || suffix.and_then(|suffix| suffix.get()).map(|suffix| view! {
                        <span class="oc-inline-literal-suggestion"
                            data-onecalc="inline-literal-suggestion">{suffix}</span>
                    })}
                    {move || automatic.and_then(|suffix| suffix.get()).map(|suffix| view! {
                        <span data-onecalc="automatic-suffix">{suffix}</span>
                    })}
                    "\n"
                </pre>
                <textarea
                    data-onecalc="formula"
                    data-dnacalc=cell_role
                    node_ref=self.field
                    rows=rows.to_string()
                    spellcheck="false"
                    autocomplete="off"
                    aria-label=label
                    id=dom_id
                    aria-controls=controls
                    aria-activedescendant=active
                    on:scroll=move |_| sync_scroll()
                    placeholder=placeholder
                    prop:value=move || text.get()
                    prop:readOnly=move || self.readonly.get() || read_only.is_some_and(|r| r.get())
                    on:focus=move |_| self.set_focused(true)
                    on:blur=move |_| self.set_focused(false)
                    on:input=move |_| self.sync_from_field(true)
                    on:compositionstart=move |_| {
                        self.composing.set(true);
                        self.reset();
                    }
                    on:compositionend=move |_| {
                        self.composing.set(false);
                        self.sync_from_field(true);
                    }
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if read_only.is_some_and(|r| r.get_untracked()) {
                            return;
                        }
                        if self.readonly.get_untracked() {
                            ev.prevent_default();
                            ev.stop_propagation();
                            return;
                        }
                        if self.composing.get_untracked() || ev.is_composing()
                            || ev.key_code() == 229
                        {
                            ev.stop_propagation();
                            return;
                        }
                        let key = ev.key();
                        if key.chars().count() == 1
                            || matches!(
                                key.as_str(),
                                "Backspace" | "Delete" | "Enter" | "Home" | "End" | "Tab" | "Insert"
                            )
                            || matches!(key.as_str(), "PageUp" | "PageDown") && !ev.ctrl_key()
                        {
                            self.pointing().set(None);
                        }
                        if self.ext().part_key.get_untracked() && ev.key() == "F9"
                            && !ev.ctrl_key() && !ev.alt_key() && !ev.meta_key()
                        {
                            ev.prevent_default();
                            ev.stop_propagation();
                            self.evaluate_selection();
                            return;
                        }
                        if ev.key() == "Escape" && self.restore_part() {
                            ev.prevent_default();
                            ev.stop_propagation();
                            return;
                        }
                        let ctrl = ev.ctrl_key() || ev.meta_key();
                        if ctrl && !ev.alt_key()
                            && matches!(ev.key().to_ascii_lowercase().as_str(), "z" | "y")
                        {
                            ev.prevent_default();
                            ev.stop_propagation();
                            let redo = ev.key().eq_ignore_ascii_case("y") || ev.shift_key();
                            self.undo(redo);
                            return;
                        }
                        if anchored && ev.key() == "Enter"
                            && !(ev.ctrl_key() || ev.meta_key() || ev.alt_key() || ev.shift_key())
                            && self.popup.with_untracked(Popup::is_open)
                        {
                            ev.prevent_default();
                            ev.stop_propagation();
                            self.accept();
                            return;
                        }
                        if self.popup_keydown(&ev) || self.point_keydown(&ev) {
                            ev.stop_propagation();
                        } else {
                            if matches!(
                                ev.key().as_str(),
                                "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Home"
                                | "End" | "PageUp" | "PageDown"
                            ) {
                                self.point_armed().set(false);
                            }
                            if let Some(on_key) = on_key {
                                on_key.run(ev);
                            }
                        }
                    }
                    on:keyup=move |ev: leptos::ev::KeyboardEvent| {
                        if !matches!(
                            ev.key().as_str(),
                            "ArrowDown" | "ArrowUp" | "Enter" | "Tab" | "Escape"
                        ) {
                            self.sync_from_field(false)
                        }
                    }
                    on:click=move |_| {
                        self.pointing().set(None);
                        self.point_armed().set(false);
                        self.sync_from_field(false)
                    }
                ></textarea>
                {anchored.then(|| self.caret_overlay(mirror_ref))}
            </div>
        }
    }

    /// The field's selection in UTF-16 code units.
    pub fn selection(self) -> (usize, usize) {
        match self.field.get_untracked() {
            Some(field) => (
                field.selection_start().ok().flatten().unwrap_or(0) as usize,
                field.selection_end().ok().flatten().unwrap_or(0) as usize,
            ),
            None => {
                let at = self.caret.get_untracked();
                (at, at)
            }
        }
    }

    /// Lets F9 evaluate the selected part, through the owner's evaluator.
    pub fn enable_part_evaluation(
        self,
        evaluate: impl Fn(usize, usize, Box<dyn FnOnce(Result<String, String>)>) + 'static,
    ) {
        self.part().set_value(Some(Rc::new(evaluate)));
    }

    /// The owning workbook registers the part-evaluation shortcut in its command table.
    pub fn use_part_keymap(self) {
        self.ext().part_key.set(false);
    }

    /// F9: replaces the selected part with its value, selected, and keeps the text before it for
    /// Escape. Without a selection it says to select one.
    pub fn evaluate_selection(self) {
        let Some(evaluate) = self.part().try_get_value().flatten() else {
            return;
        };
        let (start, end) = self.selection();
        if start >= end {
            self.part_status()
                .set("Select the part of the formula to evaluate, then press F9.".to_owned());
            return;
        }
        let before = self.text.get_untracked();
        let units: Vec<u16> = before.encode_utf16().collect();
        let end = end.min(units.len());
        let part = String::from_utf16_lossy(&units[start..end]);
        evaluate(
            start,
            end - start,
            Box::new(move |answer| match answer {
                Ok(literal) => {
                    let mut out = units[..start].to_vec();
                    out.extend(literal.encode_utf16());
                    let stop = out.len();
                    out.extend_from_slice(&units[end..]);
                    let after = String::from_utf16_lossy(&out);
                    self.place(after.clone(), stop);
                    self.part_undo().set(Some(PartUndo {
                        before,
                        after,
                        start,
                        end,
                    }));
                    if let Some(field) = self.field.get_untracked() {
                        let _ = field.set_selection_range(start as u32, stop as u32);
                    }
                    self.part_status().set(format!(
                        "{} evaluated to {literal}. Escape restores the formula.",
                        part.trim()
                    ));
                }
                Err(reason) => self.part_status().set(reason),
            }),
        );
    }

    /// Escape after F9: puts the text back as it was and selects the part again. `false` when no
    /// F9 is waiting to be undone (or the text was edited since).
    pub fn restore_part(self) -> bool {
        let Some(undo) = self.part_undo().get_untracked() else {
            return false;
        };
        self.part_undo().set(None);
        if self.text.get_untracked() != undo.after {
            return false;
        }
        self.place(undo.before, undo.end);
        if let Some(field) = self.field.get_untracked() {
            let _ = field.set_selection_range(undo.start as u32, undo.end as u32);
        }
        self.part_status().set("Formula restored.".to_owned());
        true
    }

    /// Lets arrow keys and clicks on the owner's grid insert and replace references at the caret.
    /// The grid is `rows` by `columns`; `origin` gives the cell a first arrow key moves from.
    pub fn enable_point_mode(
        self,
        rows: u32,
        columns: u32,
        origin: impl Fn() -> (u32, u32) + 'static,
    ) {
        self.point().set_value(Some(PointConfig {
            rows,
            columns,
            origin: Rc::new(origin),
            keyboard_enabled: None,
            pointer_enabled: None,
            picked: None,
            sheet_names: None,
            cell_range: None,
            anywhere: None,
        }));
    }

    /// Start keyboard range pointing on a full Excel worksheet.
    pub fn enable_worksheet_pointing(self, origin: impl Fn() -> (u32, u32) + 'static) {
        self.enable_point_mode(calc_func::value::MAX_ROWS, calc_func::value::MAX_COLUMNS, origin);
    }

    /// Remove the worksheet context and any reference being pointed at.
    pub fn disable_point_mode(self) {
        self.pointing().set(None);
        self.point().set_value(None);
    }

    /// Let the worksheet owner enable reference picking and respond to the first accepted pick.
    pub fn enable_worksheet_pointing_while(
        self,
        origin: impl Fn() -> (u32, u32) + 'static,
        keyboard_enabled: Signal<bool>,
        pointer_enabled: Signal<bool>,
        picked: impl Fn() + 'static,
    ) {
        self.point().set_value(Some(PointConfig {
            rows: calc_func::value::MAX_ROWS,
            columns: calc_func::value::MAX_COLUMNS,
            origin: Rc::new(origin),
            keyboard_enabled: Some(keyboard_enabled),
            pointer_enabled: Some(pointer_enabled),
            picked: Some(Rc::new(picked)),
            sheet_names: None,
            cell_range: None,
            anywhere: None,
        }));
        Effect::new(move |_| {
            if !keyboard_enabled.get() {
                self.pointing().set(None);
            }
        });
    }

    /// The reference's first worksheet and optional final worksheet, supplied by the tab picker.
    pub fn set_pointing_sheet_names(
        self,
        names: impl Fn() -> Option<(String, Option<String>)> + 'static,
    ) {
        self.point().update_value(|config| {
            if let Some(config) = config {
                config.sheet_names = Some(Rc::new(names));
            }
        });
    }

    /// Apply the tab picker's worksheet span to the reference at the active pointing caret.
    pub fn refresh_pointed_reference(self) {
        let Some(config) = self.point().try_get_value().flatten() else {
            return;
        };
        let (start, end) = self.selection();
        if let Some(point) = self.pointing_at(&config, start, end) {
            self.point_to(&config, &self.text.get_untracked(), point, false, false);
        }
    }

    /// Let the worksheet owner recognize exact table ranges, spills, names and individual
    /// clicks on PivotTable values. The second argument identifies a non-extending click.
    pub fn set_pointing_cell_range(
        self,
        reference: impl Fn((u32, u32, u32, u32), bool) -> Option<PointedCellReference> + 'static,
    ) {
        self.point().update_value(|config| {
            if let Some(config) = config {
                config.cell_range = Some(Rc::new(reference));
            }
        });
    }

    /// Let arrows start a reference at any caret while `anywhere` holds (Excel's Point mode).
    pub fn set_pointing_anywhere(self, anywhere: Signal<bool>) {
        self.point().update_value(|config| {
            if let Some(config) = config {
                config.anywhere = Some(anywhere);
            }
        });
    }

    /// Whether the caret can accept a reference or replace the current pointed reference.
    pub fn can_pick_reference(self) -> bool {
        let Some(config) = self.point().try_get_value().flatten() else {
            return false;
        };
        let (start, end) = self.selection();
        self.pointing_at(&config, start, end).is_some()
            || expects_reference(&self.text.get_untracked(), start, end)
    }

    /// The name last pointed at, while its spelling is still present in the field.
    pub fn pointed_name(self) -> Option<((usize, usize), Area)> {
        let point = self.pointing().get()?;
        let (spelling, area) = point.named?;
        let span = point.span;
        let text = self.text.get();
        text.encode_utf16().skip(span.start).take(span.len)
            .eq(spelling.encode_utf16()).then_some(((span.start, span.end()), area))
    }

    /// The cells (first row, first column, last row, last column) the pointed reference spans.
    pub fn pointed_cells(self) -> Option<(u32, u32, u32, u32)> {
        let point = self.pointing().get()?;
        let (top, left, bottom, right) = point.bounds();
        match point.shape {
            PointShape::Cells => Some((top, left, bottom, right)),
            PointShape::Rows => {
                let config = self.point().try_get_value().flatten()?;
                Some((top, 1, bottom, config.columns))
            }
            PointShape::Columns => {
                let config = self.point().try_get_value().flatten()?;
                Some((1, left, config.rows, right))
            }
        }
    }

    fn pointing_at(self, config: &PointConfig, start: usize, end: usize) -> Option<Pointing> {
        self.pointing().get_untracked().filter(|p| {
            config.keyboard_enabled.is_none() || (start == end && end == p.span.end())
        })
    }

    /// An arrow key in point mode: moves the pointed cell (Shift extends a range), starting a
    /// reference where the caret expects one. `true` when it took the key.
    fn point_keydown(self, ev: &leptos::ev::KeyboardEvent) -> bool {
        let handled = !ev.ctrl_key() && !ev.meta_key() && !ev.alt_key()
            && self.point_arrow(&ev.key(), ev.shift_key());
        if handled {
            ev.prevent_default();
        }
        handled
    }

    /// Move or extend the reference from the shared worksheet editor.
    pub fn point_arrow(self, key: &str, extend: bool) -> bool {
        let Some(direction) = point_arrow_direction(key) else {
            return false;
        };
        let Some((config, text, point)) = self.point_move(direction, extend) else {
            return false;
        };
        let (row, column) = match direction {
            Direction::Up => (-1i64, 0i64),
            Direction::Down => (1, 0),
            Direction::Left => (0, -1),
            Direction::Right => (0, 1),
        };
        let moved = (
            (i64::from(point.cursor.0) + row).clamp(1, i64::from(config.rows)) as u32,
            (i64::from(point.cursor.1) + column).clamp(1, i64::from(config.columns)) as u32,
        );
        self.move_point_to(&config, &text, point, moved, extend);
        true
    }

    /// Points at the cell that `to` makes of the one pointed at, or of the draft's own: Home and the page keys.
    pub fn point_from(self, extend: bool, to: impl FnOnce((u32, u32)) -> (u32, u32)) -> bool {
        let Some((config, text, point)) = self.point_move(Direction::Down, extend) else { return false };
        let (row, column) = to(point.cursor);
        self.move_point_to(&config, &text, point, (row.clamp(1, config.rows), column.clamp(1, config.columns)), extend);
        true
    }

    /// The reference cursor to start the worksheet's Ctrl+arrow data-edge query from.
    pub fn point_edge_origin(self, direction: Direction, extend: bool) -> Option<(u32, u32)> {
        self.point_move(direction, extend).map(|(_, _, point)| point.cursor)
    }

    /// Apply a queried data edge if the reference cursor still matches its starting point.
    pub fn point_edge(
        self,
        direction: Direction,
        extend: bool,
        from: (u32, u32),
        to: (u32, u32),
    ) -> bool {
        let Some((config, text, point)) = self.point_move(direction, extend) else {
            return false;
        };
        if point.cursor != from {
            return false;
        }
        self.move_point_to(&config, &text, point, to, extend);
        true
    }

    fn point_move(self, direction: Direction, extend: bool) -> Option<(PointConfig, String, Pointing)> {
        let config = self.point().try_get_value().flatten()?;
        if config.keyboard_enabled.is_some_and(|enabled| !enabled.get_untracked()) {
            return None;
        }
        let text = self.text.get_untracked();
        let (start, end) = self.selection();
        let ready_to_pick = config.keyboard_enabled.is_some() || (!extend && self.point_armed().get_untracked());
        let point = match self.pointing_at(&config, start, end) {
            Some(point) => point,
            None if ready_to_pick && (expects_reference(&text, start, end)
                || config.anywhere.is_some_and(|anywhere| anywhere.get_untracked())) => {
                let origin = (config.origin)();
                Pointing { anchor: origin, cursor: origin, span: TextSpan::new(start, end - start),
                    shape: PointShape::Cells, named: None }
            }
            None => return None,
        };
        if matches!((point.shape, direction),
            (PointShape::Rows, Direction::Left | Direction::Right)
            | (PointShape::Columns, Direction::Up | Direction::Down))
        {
            return None;
        }
        Some((config, text, point))
    }

    fn move_point_to(self, config: &PointConfig, text: &str, point: Pointing, to: (u32, u32), extend: bool) {
        let anchor = if extend { point.anchor } else { to };
        self.point_to(config, text, Pointing { anchor, cursor: to, ..point }, false, false);
    }

    /// Whether this editor's textarea currently has the caret.
    pub fn has_focus(self) -> bool {
        self.field.get_untracked().is_some_and(|field| {
            let element: &web_sys::Element = field.as_ref();
            document().active_element().is_some_and(|active| active.is_same_node(Some(element)))
        })
    }

    /// Hand the active draft's caret and pointed span to another mounted editor of the same text.
    pub fn transfer_point_focus(self, target: Self) -> bool {
        let Some(field) = target.field.get_untracked() else {
            return false;
        };
        let (start, end) = self.selection();
        field.set_value(&self.text.get_untracked());
        if field.focus().is_err() {
            return false;
        }
        let _ = field.set_selection_range(start as u32, end as u32);
        target.caret.set(end);
        target.pointing().set(self.pointing().get_untracked());
        true
    }

    /// Insert, extend or append a clicked reference. Return `true` when the field took the click.
    pub fn point_click(self, row: u32, column: u32, gesture: PointClick) -> bool {
        self.point_click_at((row, column), (row, column), PointShape::Cells, gesture)
    }

    /// Insert, extend or append a whole-band reference from a worksheet heading.
    pub fn point_band(self, band: PointBand, gesture: PointClick) -> bool {
        match band {
            PointBand::Row(row) => self.point_click_at((row, 1), (row, 1), PointShape::Rows, gesture),
            PointBand::Column(column) =>
                self.point_click_at((1, column), (1, column), PointShape::Columns, gesture),
            PointBand::Worksheet => {
                let gesture = match gesture {
                    PointClick::Extend => PointClick::Replace,
                    gesture => gesture,
                };
                self.point_click_at((1, 1), (1, calc_func::value::MAX_COLUMNS), PointShape::Columns, gesture)
            }
        }
    }

    fn point_click_at(
        self,
        first: (u32, u32),
        last: (u32, u32),
        shape: PointShape,
        gesture: PointClick,
    ) -> bool {
        let Some(config) = self.point().try_get_value().flatten() else {
            return false;
        };
        if config.pointer_enabled.is_some_and(|enabled| !enabled.get_untracked()) {
            return false;
        }
        if !self.has_focus() {
            return false;
        }
        let text = self.text.get_untracked();
        let (start, end) = self.selection();
        let (span, anchor, prepend_comma) = match self.pointing_at(&config, start, end) {
            Some(p) => match gesture {
                PointClick::Replace => (p.span, first, false),
                PointClick::Extend if p.shape == shape => (p.span, p.anchor, false),
                PointClick::Extend => return false,
                PointClick::Append => (TextSpan::new(p.span.end(), 0), first, true),
            },
            None if expects_reference(&text, start, end) => {
                (TextSpan::new(start, end - start), first, false)
            }
            None => return false,
        };
        self.point_to(
            &config, &text, Pointing { span, anchor, cursor: last, shape, named: None },
            prepend_comma, !matches!(gesture, PointClick::Extend),
        );
        true
    }

    /// Writes a worksheet reference and remembers its editable extent.
    fn point_to(self, config: &PointConfig, text: &str, point: Pointing, prepend_comma: bool, click: bool) {
        if let Some(picked) = config.picked.as_ref() {
            picked();
        }
        let (top, left, bottom, right) = point.bounds();
        let address = crate::display::address;
        let special = config.cell_range.as_ref()
            .filter(|_| point.shape == PointShape::Cells)
            .and_then(|reference| reference((top, left, bottom, right), click));
        let (reference, qualify, named) = match special {
            Some(PointedCellReference::Table(text) | PointedCellReference::Pivot(text)) => (text, false, None),
            Some(PointedCellReference::Spill(text)) => (text, true, None),
            Some(PointedCellReference::Name { spelling, area }) =>
                (spelling.clone(), false, Some((spelling, area))),
            None => (match point.shape {
                PointShape::Cells if point.anchor == point.cursor => address(top, left),
                PointShape::Cells => format!("{}:{}", address(top, left), address(bottom, right)),
                PointShape::Rows => format!("{top}:{bottom}"),
                PointShape::Columns => format!("{}:{}", column_letters(left), column_letters(right)),
            }, true, None),
        };
        let span = point.span;
        let units: Vec<u16> = text.encode_utf16().collect();
        let start = span.start.min(units.len());
        let end = span.end().min(units.len()).max(start);
        let mut out = units[..start].to_vec();
        if prepend_comma {
            out.push(u16::from(b','));
        }
        let reference_start = out.len();
        if qualify && let Some((first, last)) = config.sheet_names.as_ref().and_then(|names| names()) {
            use calc_fml::reference::{format_sheet_qualifier, format_sheet_span_qualifier};
            let qualifier = last.as_deref().map_or_else(
                || format_sheet_qualifier(&first),
                |last| format_sheet_span_qualifier(&first, last),
            );
            out.extend(qualifier.encode_utf16());
            out.push(u16::from(b'!'));
        }
        out.extend(reference.encode_utf16());
        let stop = out.len();
        out.extend_from_slice(&units[end..]);
        self.popup.set(Popup::Hidden);
        self.place(String::from_utf16_lossy(&out), stop);
        self.pointing().set(Some(Pointing {
            span: TextSpan::new(reference_start, stop - reference_start),
            named,
            ..point
        }));
    }

    /// The completion popup, while it is open.
    pub fn popup(self) -> impl IntoView {
        let popup = self.popup;
        move || {
            popup.with(|state| match state {
                Popup::Hidden => None,
                Popup::Open {
                    completion,
                    selected,
                } => {
                    let selected = *selected;
                    let list_id = self.ext().dom_id.get_value();
                    let items = completion
                        .proposals
                        .iter()
                        .enumerate()
                        .map(|(index, proposal)| {
                            let label = proposal.label().to_owned();
                            let about = match (&proposal.target, &proposal.descriptor) {
                                (Some(target), _) => help::description(*target).unwrap_or_default().to_owned(),
                                (None, Some(descriptor)) if descriptor.description.is_empty() => descriptor.origin.clone(),
                                (None, Some(descriptor)) => descriptor.description.clone(),
                                (None, None) => proposal.kind_name().to_owned(),
                            };
                            let class = if index == selected { "oc-sel" } else { "" };
                            let option_id = list_id.map(|id| format!("{id}-completion-{index}"));
                            view! {
                                <li
                                    id=option_id
                                    class=class
                                    data-onecalc="completion"
                                    role="option"
                                    aria-selected=if index == selected { "true" } else { "false" }
                                    on:mousedown=move |ev| {
                                        ev.prevent_default();
                                        popup.update(|popup| popup.select(index));
                                        self.accept();
                                    }
                                >
                                    <span data-onecalc="completion-label">{label}</span>
                                    <small>{about}</small>
                                </li>
                            }
                        })
                        .collect_view();
                    Some(view! {
                        <ul class="oc-pop" data-onecalc="completions" role="listbox"
                            id=list_id.map(|id| format!("{id}-completions")) aria-label="Completions">
                            {items}
                        </ul>
                    })
                }
            })
        }
    }

    /// The help panel of the popup's selected function, or else of the call the caret is in.
    pub fn help(self) -> impl IntoView {
        let (popup, call) = (self.popup, self.call);
        move || {
            let selected = popup.with(Popup::selected);
            let described = selected
                .as_ref()
                .and_then(|proposal| proposal.descriptor.clone())
                .or_else(|| {
                    call.with(|site| {
                        site.as_ref()
                            .filter(|site| site.target.is_none())
                            .and_then(|site| site.registered.clone())
                    })
                });
            if let Some(descriptor) = described {
                return Some(registered_help_view(descriptor).into_any());
            }
            let target = selected
                .and_then(|proposal| proposal.target)
                .or_else(|| call.with(|site| site.as_ref().and_then(|site| site.target)))?;
            Some(help_view(target).into_any())
        }
    }
}

/// Whether a cell's entry is shown in a formula's colours. A sign starts a formula too, but not while only a number follows it.
fn shows_formula(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('=')
        || calc_skin::drafts_formula(text)
            && text[1..].chars().any(|c| !(c.is_ascii_digit() || c.is_whitespace() || matches!(c, '.' | ',' | '%')))
}

/// A highlighted run as the overlay shows it: its classes.
pub fn run_classes(
    run: &HighlightRun,
    diagnostics: &[TextSpan],
    brackets: Option<BracketPair>,
) -> String {
    let mut classes = String::from(match run.role {
        TokenRole::Function => "oc-r-function",
        TokenRole::Name => "oc-r-name",
        TokenRole::Number => "oc-r-number",
        TokenRole::Text => "oc-r-text",
        TokenRole::Error => "oc-r-error",
        TokenRole::Operator => "oc-r-operator",
        TokenRole::Delimiter => "oc-r-delimiter",
        TokenRole::Whitespace => "oc-r-space",
        TokenRole::Unknown => "oc-r-unknown",
    });
    let span = run.span;
    let overlaps = |d: &TextSpan| {
        if d.len == 0 {
            d.start >= span.start && d.start < span.end()
        } else {
            d.start < span.end() && span.start < d.end()
        }
    };
    if diagnostics.iter().any(overlaps) {
        classes.push_str(" oc-diag");
    }
    if let Some(pair) = brackets
        && span.len == 1
        && (span.start == pair.open || span.start == pair.close)
    {
        classes.push_str(" oc-bracket");
    }
    classes
}

/// One run of a formula that is only shown, with the colour it has in the field.
pub struct ShownRun {
    /// UTF-16 code units of the text.
    pub start: usize,
    pub end: usize,
    pub class: String,
}

/// The coloured runs of a formula that is only shown. Text that is no formula has none.
pub fn shown_runs(text: &str) -> Vec<ShownRun> {
    if !text.starts_with('=') {
        return Vec::new();
    }
    assist::highlight(text).iter().map(|run| ShownRun {
        start: run.span.start, end: run.span.end(), class: run_classes(run, &[], None),
    }).collect()
}

fn role_name(role: TokenRole) -> &'static str {
    match role {
        TokenRole::Function => "function",
        TokenRole::Name => "name",
        TokenRole::Number => "number",
        TokenRole::Text => "text",
        TokenRole::Error => "error",
        TokenRole::Operator => "operator",
        TokenRole::Delimiter => "delimiter",
        TokenRole::Whitespace => "whitespace",
        TokenRole::Unknown => "unknown",
    }
}

/// How many arguments a function takes, in words.
pub fn arity_text(target: FunctionCallTarget<'_>) -> String {
    let arity = target.arity();
    match (arity.min, arity.max) {
        (0, 0) => "takes no arguments".to_owned(),
        (min, max) if min == max => {
            format!("takes {min} argument{}", if min == 1 { "" } else { "s" })
        }
        (min, max) => format!("takes {min} to {max} arguments"),
    }
}

/// The signature help line's pieces: the text before the active parameter, the active one, and
/// the rest.
pub fn signature_pieces(target: FunctionCallTarget<'_>, active: usize) -> (String, String, String) {
    let help = target.signature_help();
    let count = help.parameters.len();
    let repeats = help.parameters.last().is_some_and(|p| p.repeats);
    let active = if active >= count && repeats {
        count - 1
    } else {
        active
    };
    let label = |index: usize| {
        let parameter = help.parameters[index];
        if parameter.optional {
            format!("[{}]", parameter.name)
        } else {
            parameter.name.to_owned()
        }
    };
    let mut before = format!("{}(", target.spelling());
    let mut current = String::new();
    let mut after = String::new();
    for index in 0..count {
        let text = label(index);
        let separator = if index > 0 { ", " } else { "" };
        if index < active {
            before.push_str(separator);
            before.push_str(&text);
        } else if index == active {
            before.push_str(separator);
            current = text;
        } else {
            after.push_str(separator);
            after.push_str(&text);
        }
    }
    if repeats {
        after.push_str(", ...");
    }
    after.push(')');
    (before, current, after)
}

/// The function help panel of a registered function: what its provider documented.
pub fn registered_help_view(descriptor: calc_fml::CallableDescriptor) -> impl IntoView {
    let signature = descriptor.signature();
    let description = if descriptor.description.is_empty() {
        "No description from the add-in.".to_owned()
    } else {
        descriptor.description.clone()
    };
    let category = if descriptor.category.is_empty() {
        "no category".to_owned()
    } else {
        format!("category {}", descriptor.category)
    };
    let mut traits = Vec::new();
    if descriptor.volatile {
        traits.push("volatile");
    }
    if descriptor.thread_safe {
        traits.push("thread-safe");
    }
    if descriptor.asynchronous {
        traits.push("asynchronous");
    }
    let traits = if traits.is_empty() {
        String::new()
    } else {
        format!("; {}", traits.join(", "))
    };
    let parameters = descriptor
        .parameters
        .iter()
        .map(|parameter| {
            let text = if parameter.description.is_empty() {
                parameter.label()
            } else {
                format!("{}: {}", parameter.label(), parameter.description)
            };
            view! { <li data-onecalc="help-parameter">{text}</li> }
        })
        .collect_view();
    view! {
        <aside class="oc-help" data-onecalc="function-help">
            <h3 data-onecalc="help-name">{descriptor.name.clone()}</h3>
            <code data-onecalc="help-signature">{signature}</code>
            <p data-onecalc="help-description">{description}</p>
            <ul data-onecalc="help-parameters">{parameters}</ul>
            {calc_skin::web_page(&descriptor.help_topic).map(|url| view! {
                <p class="oc-help-source" data-onecalc="help-handbook">
                    <a href=url.to_owned() target="_blank" rel="noopener noreferrer">"Read its author's help"</a>
                </p>
            })}
            <p data-onecalc="help-status">
                {format!("Registered function from {}; {category}{traits}.", descriptor.origin)}
            </p>
        </aside>
    }
}

/// What a reader needs to know about a function beyond its description (dc-404gp): whether DNA
/// Calc calculates it and where Excel holds it, in reader words. `None` when there is nothing to
/// say: DNA Calc calculates it and nothing limits where Excel runs it.
pub fn status_words(target: FunctionCallTarget<'_>) -> Option<String> {
    let name = target.spelling();
    let calculated = match target.implementation() {
        calc_func::Implementation::Held | calc_func::Implementation::Binding => None,
        calc_func::Implementation::NotHeld { .. } => Some(format!(
            "DNA Calc does not calculate {name} yet: a formula that uses it is refused."
        )),
        calc_func::Implementation::Deferred { class } => Some(match class {
            calc_func::Deferral::ExternalService => format!(
                "DNA Calc does not calculate {name}: it fetches data from an online service, which DNA Calc does not call."
            ),
            calc_func::Deferral::Python => format!(
                "DNA Calc does not calculate {name}: it runs in Excel's Python service, which DNA Calc does not have."
            ),
            calc_func::Deferral::ListsInCells => format!(
                "DNA Calc does not calculate {name} yet: it works on lists in cells, an Excel Insider Beta feature."
            ),
        }),
    };
    let excel = match target.availability() {
        calc_func::Availability::Unspecified => None,
        calc_func::Availability::ListsInCellsBeta => {
            Some("In Excel, only in the Insider Beta, for workbooks at compatibility version 3.")
        }
        calc_func::Availability::AbsentOnWindows => {
            Some("Excel for Windows does not have it: there the name gives #NAME?.")
        }
        calc_func::Availability::MacroSheetOnly => {
            Some("Excel runs it only on a macro sheet: a worksheet formula that uses it is refused.")
        }
    };
    match (calculated, excel) {
        (None, None) => None,
        (Some(words), None) => Some(words),
        (None, Some(excel)) => Some(excel.to_owned()),
        (Some(words), Some(excel)) => Some(format!("{words} {excel}")),
    }
}

/// How many arguments a function takes, as a sentence: "SUM takes 1 to 255 arguments."
pub fn arity_line(target: FunctionCallTarget<'_>) -> String {
    format!("{} {}.", target.spelling(), arity_text(target))
}

/// The function help panel for one function.
pub fn help_view(target: FunctionCallTarget<'static>) -> impl IntoView {
    let signature = target.signature_help().display;
    let status = status_words(target)
        .map(|words| view! { <p data-onecalc="help-status">{words}</p> });
    let description = help::description(target)
        .map(|text| view! { <p data-onecalc="help-description">{text}</p> });
    let arguments = target.signature_help().parameters.into_iter()
        .filter_map(|held| {
            let text = help::argument_description(target, held.name)?;
            Some(view! { <li data-onecalc="help-parameter">{format!("{}: {text}", held.name)}</li> })
        })
        .collect_view();
    let handbook = calc_skin::site::handbook_page(target.spelling()).map(|page| view! {
        <p class="oc-help-source" data-onecalc="help-handbook">
            <a href=page.url target="_blank" rel="noopener noreferrer">"Read about it in the Handbook"</a>
        </p>
    });
    // Our own description, with a link to Microsoft's article where there is one.
    let source = help::help(target)
        .and_then(|h| h.source)
        .map(|url| {
            view! {
                <p class="oc-help-source" data-onecalc="help-source">
                    "Microsoft's article: "
                    <a href=url target="_blank" rel="noopener noreferrer">
                        "Read on support.microsoft.com"
                    </a>
                </p>
            }
        });
    view! {
        <aside class="oc-help" data-onecalc="function-help">
            <h3 data-onecalc="help-name">{target.spelling()}</h3>
            <code data-onecalc="help-signature">{signature}</code>
            {description}
            <ul data-onecalc="help-parameters">{arguments}</ul>
            {status}
            {handbook}
            {source}
            <p data-onecalc="help-arity">{arity_line(target)}</p>
        </aside>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::{Notation, catalogue};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn signature_pieces_mark_the_active_parameter() {
        let sum = catalogue()
            .resolve_surface(Notation::Call, "SUM")
            .expect("SUM");
        let (before, current, after) = signature_pieces(sum, 0);
        assert_eq!(
            format!("{before}<{current}>{after}"),
            "SUM(<number1>, [number2], ...)"
        );
        // Past the named parameters, the repeating last one stays active.
        let (before, current, after) = signature_pieces(sum, 5);
        assert_eq!(
            format!("{before}<{current}>{after}"),
            "SUM(number1, <[number2]>, ...)"
        );
        let pi = catalogue()
            .resolve_surface(Notation::Call, "PI")
            .expect("PI");
        let (before, current, after) = signature_pieces(pi, 0);
        assert_eq!(format!("{before}<{current}>{after}"), "PI(<>)");
        assert_eq!(arity_text(pi), "takes no arguments");
        assert_eq!(arity_text(sum), "takes 1 to 255 arguments");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_a_formula_in_a_cell_has_a_formulas_colours() {
        for text in ["", "Hello World", "don't (yet)", "what?", "12.5", "-", "-5", "+1,000.5%", "'=A1"] {
            assert!(!shows_formula(text), "{text}");
        }
        for text in ["=", "=A1", " =SUM(1)", "-A1", "+5+3", "-(2)"] {
            assert!(shows_formula(text), "{text}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn highlight_classes_mark_diagnostics_and_brackets() {
        let runs = assist::highlight("=SUM(1,2)");
        let pair = bracket_pair_at("=SUM(1,2)", 4);
        let classes: Vec<String> = runs.iter().map(|run| run_classes(run, &[], pair)).collect();
        assert_eq!(classes[1], "oc-r-function");
        assert_eq!(classes[2], "oc-r-delimiter oc-bracket");
        assert_eq!(classes[6], "oc-r-delimiter oc-bracket");
        let runs = assist::highlight("=Sheet9!A1+1");
        let classes: Vec<String> = runs
            .iter()
            .map(|run| run_classes(run, &[TextSpan::new(1, 9)], None))
            .collect();
        assert!(classes[1].ends_with("oc-diag"));
        assert!(!classes[classes.len() - 1].ends_with("oc-diag"));
    }

    /// dc-404gp: the function card speaks to a reader. SUM, which DNA Calc calculates and Excel
    /// holds everywhere, needs no status line; no function's card shows tracker words (a bead
    /// id, "Held", "Availability", the crate's name or its catalogue).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_404gp_the_function_card_has_no_tracker_words() {
        let sum = catalogue()
            .resolve_surface(Notation::Call, "SUM")
            .expect("SUM");
        assert_eq!(status_words(sum), None, "nothing to say about SUM");
        assert_eq!(arity_line(sum), "SUM takes 1 to 255 arguments.");
        let call = catalogue()
            .resolve_surface(Notation::Call, "CALL")
            .expect("CALL");
        let words = status_words(call).expect("CALL is not calculated here");
        assert!(words.starts_with("DNA Calc does not calculate CALL"), "{words}");
        let jargon = ["dc-", "Held", "held", "Availability", "calc-func", "catalogue", "Deferred", "owned by"];
        let mut seen = Vec::new();
        for target in catalogue()
            .surfaces()
            .filter(|target| target.notation() == Notation::Call)
        {
            let lines = [status_words(target).unwrap_or_default(), arity_line(target)];
            for line in lines {
                if let Some(word) = jargon.iter().find(|word| line.contains(**word)) {
                    seen.push(format!("{}: {word} in {line:?}", target.spelling()));
                }
            }
        }
        assert!(seen.is_empty(), "{} lines with tracker words, first {:?}", seen.len(), seen.first());
    }
}
