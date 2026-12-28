//! Host surfaces: what a host asks a view to show on its behalf, and what the view sends back
//! (UI_PLAN U0.02, dc-yxxe8).
//!
//! A posted event cannot answer a suspended call. A surface can: the host opens it with
//! [`SurfaceMessage::Open`], the view answers once with [`crate::WorkbookRequest::AnswerSurface`]
//! or sends live input with [`crate::WorkbookRequest::SurfaceInput`], and either side can end it.
//! Every message names the surface by its id, the host runtime's incarnation and the surface's
//! revision, apart from the envelope's request number, so an answer for an older state or
//! another runtime is refused ([`crate::Refusal::SurfaceRefused`]).
//!
//! Two kinds exist. A prompt, a file prompt, an alert, a modal form and a service job take one
//! answer and are gone. A modeless form, a contribution and a pane persist: the host patches
//! them, the view sends input, and a view that attaches later is sent them again, keyed by
//! provider and generation. A modal answer is never replayed.
//!
//! The whole family is the `surfaces` feature of contract 1.1.

use crate::grid::{Area, Sheet};
use crate::{Refusal, SourceRef, Stamp, WorkbookId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The feature name both sides list to use surfaces.
pub const SURFACES: &str = "surfaces";

/// A surface's identity within one host runtime incarnation. The host assigns it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SurfaceId(pub u64);

/// One surface the host opens on a view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceRequest {
    pub id: SurfaceId,
    /// The surface this one was opened from: a prompt raised by a form's event, for example.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<SurfaceId>,
    /// The host runtime that opened it, as its Welcome named it.
    pub incarnation: u64,
    /// The workbook window it belongs to.
    pub window: u32,
    pub workbook: WorkbookId,
    pub owner: SurfaceOwner,
    /// Counts the surface's states. A patch raises it, and an answer must name the current one.
    pub revision: u64,
    /// Whether the view must answer it before anything else in its window. Only the top modal
    /// surface, its children and its answer are admitted while one is open.
    pub modal: bool,
    pub body: SurfaceBody,
}

/// Who a surface is shown for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceOwner {
    /// A running macro.
    Macro { procedure: String },
    /// An add-in or extension, by its provider id. Its surfaces end when it unloads.
    Provider { provider: String },
    /// The application itself.
    Application,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SurfaceBody {
    Prompt(Prompt),
    FilePrompt(FilePrompt),
    Alert(Alert),
    Form(Form),
    Contribution(Contribution),
    Pane(Pane),
    Service(Service),
}

impl SurfaceBody {
    /// Whether the surface stays until its owner or the person closes it, in place of taking
    /// one answer.
    pub fn persists(&self, modal: bool) -> bool {
        match self {
            Self::Prompt(_) | Self::FilePrompt(_) | Self::Alert(_) | Self::Service(_) => false,
            Self::Form(_) => !modal,
            Self::Contribution(_) | Self::Pane(_) => true,
        }
    }

    /// Bring this body up to `patch`, so that a copy of a persistent surface stays as its view shows it.
    pub fn apply(&mut self, patch: &SurfacePatch) {
        match (self, patch) {
            (Self::Form(form), SurfacePatch::Form { caption, controls, removed, focus, visible: _ }) => {
                if let Some(caption) = caption {
                    form.caption.clone_from(caption);
                }
                form.controls.retain(|control| !removed.contains(&control.id));
                for control in controls {
                    match form.controls.iter_mut().find(|shown| shown.id == control.id) {
                        Some(shown) => *shown = control.clone(),
                        None => form.controls.push(control.clone()),
                    }
                }
                if focus.is_some() {
                    form.focus.clone_from(focus);
                }
            }
            (Self::Pane(pane), SurfacePatch::Pane { title, size, visible, focus }) => {
                if let Some(title) = title {
                    pane.title.clone_from(title);
                }
                pane.size = size.unwrap_or(pane.size);
                pane.visible = visible.unwrap_or(pane.visible);
                pane.focus = focus.unwrap_or(pane.focus);
            }
            (Self::Contribution(shown), SurfacePatch::Contribution(next)) => *shown = next.clone(),
            _ => {}
        }
    }

    /// The provider and generation a persistent item is reconciled by when a view attaches.
    pub fn generation(&self) -> Option<(&str, u64)> {
        match self {
            Self::Contribution(contribution) => Some((&contribution.provider, contribution.generation)),
            _ => None,
        }
    }
}

/// A help file and topic a prompt offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpTopic {
    pub file: String,
    pub context: u32,
}

/// Where a prompt was asked to appear, in the units its caller gave.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptPosition {
    pub left: f64,
    pub top: f64,
}

/// A question that suspends its caller until the person answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Prompt {
    /// VBA `MsgBox`. Answered with [`SurfaceAnswer::Button`].
    MsgBox {
        /// `None` shows the application's own title.
        title: Option<String>,
        text: String,
        buttons: MsgBoxButtons,
        icon: Option<MsgBoxIcon>,
        /// Which button is the default, counted from 1.
        default_button: u8,
        help: Option<HelpTopic>,
    },
    /// VBA `InputBox`: always text. Cancel is [`SurfaceAnswer::Cancelled`], which is not the
    /// same answer as empty text.
    InputBox {
        title: Option<String>,
        prompt: String,
        default: String,
        position: Option<PromptPosition>,
        help: Option<HelpTopic>,
    },
    /// `Application.InputBox`: `type_mask` is its `Type` argument, the sum of the kinds of
    /// value it accepts. Answered with [`SurfaceAnswer::Value`].
    ApplicationInput {
        title: Option<String>,
        prompt: String,
        default: Option<PromptValue>,
        position: Option<PromptPosition>,
        help: Option<HelpTopic>,
        type_mask: u16,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MsgBoxButtons {
    Ok,
    OkCancel,
    AbortRetryIgnore,
    YesNoCancel,
    YesNo,
    RetryCancel,
}

impl MsgBoxButtons {
    /// The VBA results of the buttons shown, in their order: `vbOK` is 1, `vbCancel` 2,
    /// `vbAbort` 3, `vbRetry` 4, `vbIgnore` 5, `vbYes` 6 and `vbNo` 7.
    pub fn results(self) -> &'static [i32] {
        match self {
            Self::Ok => &[1],
            Self::OkCancel => &[1, 2],
            Self::AbortRetryIgnore => &[3, 4, 5],
            Self::YesNoCancel => &[6, 7, 2],
            Self::YesNo => &[6, 7],
            Self::RetryCancel => &[4, 2],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MsgBoxIcon {
    Critical,
    Question,
    Exclamation,
    Information,
}

/// A value a prompt carries or returns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PromptValue {
    Text(String),
    Number(f64),
    Boolean(bool),
    /// An error value, as its text: `#N/A`.
    Error(String),
    /// Rows of values.
    Array(Vec<Vec<PromptValue>>),
    /// An empty cell the answer names.
    Empty,
    /// A range the person picked.
    Range(SourceRef),
    /// What the person typed in an `Application.InputBox`, or the reference picked in the grid as text. The host
    /// reads it as an entry of the workbook's locale and refuses what the prompt's `Type` does not take.
    Entry(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileKind {
    Open,
    SaveAs,
    /// A folder: every file in it is granted under its path from the folder, which begins the path (`Data/2026/a.csv`).
    /// New in 1.85.
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFilter {
    pub label: String,
    /// Patterns such as `*.xlsx`.
    pub patterns: Vec<String>,
}

/// A file picker on the host's behalf. The answer is granted handles and display names, never
/// a path: the host resolves what a handle means in its own file namespace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePrompt {
    pub kind: FileKind,
    pub filters: Vec<FileFilter>,
    /// Which filter is chosen at first, counted from 1.
    pub filter_index: u32,
    pub suggested_name: Option<String>,
    pub multi_select: bool,
    pub title: Option<String>,
}

/// A file the person granted, by an opaque handle the granting side issued.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantedFile {
    pub handle: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertChoice {
    pub code: i32,
    pub label: String,
}

/// An application alert: a confirmation the host needs before it goes on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alert {
    pub text: String,
    pub choices: Vec<AlertChoice>,
    /// The code of the default choice.
    pub default: i32,
    /// Why the host asks, for the record: `overwrite`, `delete-sheet`.
    pub reason: String,
    /// The web or mail address that the page opens when the person takes the default choice, since minor 114.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
}

/// A property or value of a control.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SurfaceValue {
    Empty,
    Text(String),
    Number(f64),
    Boolean(bool),
}

/// Left, top, width and height in points, each as set by the owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceBounds {
    pub left: Option<f32>,
    pub top: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormControl {
    pub id: String,
    /// The control's kind as its owner names it: `CommandButton`, `TextBox`.
    pub kind: String,
    pub props: BTreeMap<String, SurfaceValue>,
    pub value: Option<SurfaceValue>,
    pub tab_index: Option<u32>,
}

/// A form with its controls in their order. Whether it is modal is the request's `modal`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Form {
    /// One shown instance of the form.
    pub instance: u64,
    /// The form's name in its project.
    pub form: String,
    pub caption: String,
    pub bounds: SurfaceBounds,
    pub controls: Vec<FormControl>,
    /// The control that has the focus.
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContributionPlacement {
    Ribbon,
    QuickAccess,
    File,
    /// A context menu, by its name.
    Context { menu: String },
    CommandBars,
}

/// What a view sends back to invoke a contributed control. Only its provider can read it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActionToken(pub String);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContributedControl {
    pub id: String,
    pub kind: String,
    pub props: BTreeMap<String, SurfaceValue>,
    pub action: Option<ActionToken>,
    pub children: Vec<ContributedControl>,
}

/// Controls a provider adds to the application's command surfaces. A later generation of the
/// same provider and placement replaces an earlier one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contribution {
    pub provider: String,
    pub generation: u64,
    pub placement: ContributionPlacement,
    pub controls: Vec<ContributedControl>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaneSide {
    Left,
    Right,
    Top,
    Bottom,
    Floating,
}

/// What a pane shows, as a handle its provider issued. It is never script, raw HTML, a native
/// pointer or an arbitrary URL: the view resolves the handle through its own trusted route.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ContentHandle(pub String);

/// A task pane a provider opens beside the workbook.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pane {
    pub instance: u64,
    pub provider: String,
    pub title: String,
    pub side: PaneSide,
    /// Its width, or its height at the top or bottom, in points.
    pub size: f32,
    pub content: ContentHandle,
    pub visible: bool,
    pub focus: bool,
}

/// The files of a pane's page: the reply to [`crate::WorkbookRequest::PaneContent`]. Their content is in the
/// packet's bytes, one after the other. They run in a frame that reaches neither the page around it nor a network.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneContent {
    /// The name of the file to show.
    pub start: String,
    /// A script to run before any of the page's own: what the page reaches its provider with.
    pub client: String,
    pub files: Vec<PaneFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneFile {
    /// Its path, with `/` between folders.
    pub name: String,
    pub length: u64,
}

/// One job of a service, stamped with the workbook state it was asked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceJob {
    pub id: u64,
    pub stamp: Stamp,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    pub font: String,
    /// In points.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
}

/// Work only the view's platform can do, with bounded inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Service {
    Print { job: ServiceJob, areas: Vec<Area>, copies: u32 },
    Preview { job: ServiceJob, areas: Vec<Area> },
    MeasureText { job: ServiceJob, runs: Vec<TextRun>, wrap_width: Option<f32> },
    /// `Range.AutoFit`: measure the rows or columns of `area`, whose text the view asks for with
    /// [`crate::query::AutoFitContentsFor`].
    FitContents { job: ServiceJob, area: Area, rows: bool },
    /// `Worksheet.PrintOut` and `PrintPreview`: the sheet as [`crate::query::PrintPreviewOf`] lays it out.
    PrintSheet { job: ServiceJob, sheet: Sheet, preview: bool },
    /// `PrintOut` and `PrintPreview` of several sheets as one job, or of some pages (new in 1.113). The page numbers
    /// count on from sheet to sheet. `from` and `to` are places in the whole job, and what lies past its end is left out.
    PrintSheets {
        job: ServiceJob,
        sheets: Vec<Sheet>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<u32>,
        /// How many times the job prints (new in 1.114), one whole copy after another.
        #[serde(default = "one_copy", skip_serializing_if = "is_one")]
        copies: u32,
        preview: bool,
    },
}

fn one_copy() -> u32 {
    1
}

fn is_one(copies: &u32) -> bool {
    *copies == 1
}

impl Service {
    /// The most areas or text runs one job may carry.
    pub const MAX_INPUTS: usize = 256;

    pub fn job(&self) -> ServiceJob {
        match self {
            Self::Print { job, .. } | Self::Preview { job, .. } | Self::MeasureText { job, .. }
            | Self::FitContents { job, .. } | Self::PrintSheet { job, .. } | Self::PrintSheets { job, .. } => *job,
        }
    }

    pub fn inputs(&self) -> usize {
        match self {
            Self::Print { areas, .. } | Self::Preview { areas, .. } => areas.len(),
            Self::MeasureText { runs, .. } => runs.len(),
            Self::PrintSheets { sheets, .. } => sheets.len(),
            Self::FitContents { .. } | Self::PrintSheet { .. } => 1,
        }
    }
}

/// What a host sends about a surface. It travels as [`crate::Message::Surface`] with request
/// number 0, ahead of frames, and is not held back while screen updating is off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SurfaceMessage {
    Open(SurfaceRequest),
    /// The surface changed. `revision` is its new revision.
    Update { id: SurfaceId, incarnation: u64, revision: u64, patch: SurfacePatch },
    /// The provider of a pane posts to the page the pane shows (new in 1.56): JSON text for that page alone.
    Posted { id: SurfaceId, incarnation: u64, text: String },
    /// The surface is over without the view's answer, or after it.
    Cancel { id: SurfaceId, incarnation: u64, revision: u64, reason: SurfaceEnd },
}

impl SurfaceMessage {
    pub fn id(&self) -> SurfaceId {
        match self {
            Self::Open(request) => request.id,
            Self::Update { id, .. } | Self::Posted { id, .. } | Self::Cancel { id, .. } => *id,
        }
    }
}

/// A change to a persistent surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SurfacePatch {
    /// Controls that changed, ids of controls that are gone, and what else moved.
    Form {
        caption: Option<String>,
        controls: Vec<FormControl>,
        removed: Vec<String>,
        focus: Option<String>,
        visible: Option<bool>,
    },
    Pane { title: Option<String>, size: Option<f32>, visible: Option<bool>, focus: Option<bool> },
    /// The provider's next generation, in place of the one shown.
    Contribution(Contribution),
    /// The named controls' state must be asked for again. Empty names all of them.
    Invalidate { controls: Vec<String> },
}

/// Why a surface ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceEnd {
    /// Its owner closed it.
    Closed,
    /// Its owner withdrew the question.
    Cancelled,
    /// The view it was shown on is gone.
    Disconnected,
    /// The connection opened another workbook.
    WorkbookReplaced,
    /// Its provider unloaded.
    ProviderUnloaded,
}

/// What a pane or a persistent form became in the view.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PaneOutcome {
    Opened,
    Resized { size: f32 },
    Hidden,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServiceOutcome {
    Printed { pages: u32 },
    Previewed { pages: u32 },
    /// The measured text's extent in points and its line count.
    Measured { width: f32, height: f32, lines: u32 },
    /// Points for each row that has text, or characters for each column.
    Fitted { sizes: Vec<(u32, f64)> },
    /// The person cancelled the job.
    Cancelled,
}

/// The one answer to a surface that takes one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SurfaceAnswer {
    /// A `MsgBox` result.
    Button(i32),
    /// The person cancelled or closed the prompt. Never the same as empty text.
    Cancelled,
    /// An `InputBox` text or an `Application.InputBox` value.
    Value(PromptValue),
    /// The files the person granted. Cancel is [`SurfaceAnswer::Cancelled`].
    Files(Vec<GrantedFile>),
    /// An alert's chosen code.
    Choice(i32),
    /// The person closed a modal form.
    Closed,
    Service(ServiceOutcome),
    /// The view cannot show the surface.
    Refused(Refusal),
}

/// How a contributed control was used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Invocation {
    Click,
    Toggle(bool),
    /// The chosen item's id.
    Select(String),
    Text(String),
}

/// What the person did on a surface that stays open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SurfaceInput {
    /// An event of a form's control, numbered by the view in the order it happened.
    Form { control: String, event: String, value: Option<SurfaceValue>, sequence: u64 },
    Invoke { action: ActionToken, how: Invocation },
    Pane(PaneOutcome),
    /// The page a pane shows posts to its provider (new in 1.56): JSON text. It is taken at any revision of the
    /// pane.
    Posted(String),
    /// The person closed the surface.
    Closed,
}

/// Why an answer or an input was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceFault {
    /// No such surface is open, or it was already answered.
    Unknown,
    /// The answer names another incarnation or an older revision.
    Stale,
    /// It was sent by a connection the surface was not opened on.
    Foreign,
    /// The answer does not fit the surface: text for a `MsgBox`, a button it does not show.
    WrongType,
    /// A modal surface above it must be answered first.
    NotTop,
    /// `Application.InputBox` does not take the entry and stays open. The page says so in a message box, or
    /// nothing when `silent` (`Application.DisplayAlerts` is off).
    Entry { why: EntryFault, silent: bool },
}

/// What is wrong with an entry in `Application.InputBox`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryFault {
    Number,
    Text,
    Logical,
    Reference,
    Array,
    /// The grid refuses the formula too.
    Formula,
    /// The formula ends too soon.
    Incomplete,
}

/// Whether the debugger can attach here and where a macro is stopped: a published fact, not a
/// surface.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugFacts {
    pub available: bool,
    pub stopped: Option<DebugStop>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugStop {
    pub module: String,
    pub procedure: String,
    pub line: u32,
}

impl SurfaceAnswer {
    /// Whether this answer is one `body` takes.
    pub fn fits(&self, body: &SurfaceBody) -> bool {
        match (body, self) {
            (_, Self::Refused(_)) => true,
            (SurfaceBody::Prompt(Prompt::MsgBox { buttons, .. }), Self::Button(code)) => buttons.results().contains(code),
            (SurfaceBody::Prompt(Prompt::InputBox { .. }), Self::Value(PromptValue::Text(_)) | Self::Cancelled) => true,
            (SurfaceBody::Prompt(Prompt::ApplicationInput { type_mask, .. }), Self::Value(value)) => {
                value.fits_type_mask(*type_mask)
            }
            (SurfaceBody::Prompt(Prompt::ApplicationInput { .. }), Self::Cancelled) => true,
            (SurfaceBody::FilePrompt(prompt), Self::Files(files)) => {
                // A folder comes as its files.
                !files.is_empty() && (prompt.multi_select || prompt.kind == FileKind::Folder || files.len() == 1)
            }
            (SurfaceBody::FilePrompt(_), Self::Cancelled) => true,
            (SurfaceBody::Alert(alert), Self::Choice(code)) => alert.choices.iter().any(|choice| choice.code == *code),
            (SurfaceBody::Form(_), Self::Closed) => true,
            (SurfaceBody::Service(Service::Print { .. }), Self::Service(ServiceOutcome::Printed { .. } | ServiceOutcome::Cancelled)) => true,
            (SurfaceBody::Service(Service::Preview { .. }), Self::Service(ServiceOutcome::Previewed { .. } | ServiceOutcome::Cancelled)) => true,
            (SurfaceBody::Service(Service::FitContents { area: Area(first, last), rows, .. }), Self::Service(ServiceOutcome::Fitted { sizes })) => {
                let bands = if *rows { first.2..=last.2 } else { first.3..=last.3 };
                sizes.iter().all(|(band, size)| bands.contains(band) && size.is_finite() && *size > 0.0)
            }
            (SurfaceBody::Service(Service::PrintSheet { .. } | Service::PrintSheets { .. }),
                Self::Service(ServiceOutcome::Printed { .. } | ServiceOutcome::Previewed { .. } | ServiceOutcome::Cancelled)) => true,
            (SurfaceBody::Service(Service::MeasureText { .. }), Self::Service(ServiceOutcome::Measured { .. })) => true,
            _ => false,
        }
    }
}

impl PromptValue {
    /// Whether `Application.InputBox` with `Type:=mask` accepts this kind of value: 0 a formula
    /// (as text), 1 a number, 2 text, 4 a logical value, 8 a range, 16 an error value and 64
    /// an array, summed.
    pub fn fits_type_mask(&self, mask: u16) -> bool {
        match self {
            // A formula is returned as text when the mask is 0.
            Self::Text(_) => mask == 0 || mask & 2 != 0,
            Self::Number(_) => mask & 1 != 0,
            Self::Boolean(_) => mask & 4 != 0,
            Self::Range(_) => mask & 8 != 0,
            Self::Error(_) => mask & 16 != 0,
            Self::Array(_) | Self::Empty => mask & 64 != 0,
            // Only the host can read it.
            Self::Entry(_) => true,
        }
    }
}

impl SurfaceInput {
    /// Whether this input is one a persistent `body` takes.
    pub fn fits(&self, body: &SurfaceBody) -> bool {
        matches!(
            (body, self),
            (SurfaceBody::Form(_), Self::Form { .. } | Self::Closed)
                | (SurfaceBody::Contribution(_), Self::Invoke { .. })
                | (SurfaceBody::Pane(_), Self::Pane(_) | Self::Posted(_) | Self::Closed)
        )
    }
}
