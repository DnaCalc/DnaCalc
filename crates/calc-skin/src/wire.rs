use crate::{
    Answer, Batch, Budget, FormulaAnswer, FormulaOperation, FormulaQuery, Frame, Operation,
    Preview, PreviewDepth, Refusal, Selection, Stamp, Target, WatchId, WorkbookQuery,
};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

/// Version of the envelope framing: `{ schema, request, message }` beside an optional binary payload.
/// [`decode`] checks it before reading the body. The messages inside are versioned by the contract
/// two sides negotiate with [`WorkbookRequest::Hello`] ([`crate::CONTRACT_MAJOR`]).
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Message {
    WorkbookRequest(WorkbookRequest),
    WorkbookReply(WorkbookReply),
    Frame(Frame),
    Tile(crate::tiles::TileStamp),
    Failure(Refusal),
    /// A host surface opens, changes or ends (`surfaces`). Sent with request number 0, ahead of frames and
    /// also while screen updating is off.
    Surface(crate::SurfaceMessage),
    /// A macro wrote the file the person granted with a save dialog. The packet's bytes are the file; the page
    /// gives it to the person under its name (`surfaces`).
    FileWritten(crate::GrantedFile),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WorkbookRequest {
    /// The first request on a connection: the contract version and features the client speaks.
    /// The host answers [`WorkbookReply::Welcome`], or refuses a different major with
    /// [`Refusal::ContractMismatch`]. Until then every other request is [`Refusal::HelloRequired`].
    /// A later Hello on the same connection starts it afresh: its watches end.
    Hello {
        major: u32,
        minor: u32,
        #[serde(default)]
        features: Vec<String>,
    },
    /// Open the workbook in the packet's bytes. A workbook that needs a password to open is refused with
    /// [`crate::Refusal::PasswordNeeded`]: hold the password ([`WorkbookRequest::HoldSecret`]) and ask again. An
    /// Open uses up the held password, needed or not; a wrong one is [`crate::Refusal::WrongPassword`].
    Open {
        name: String,
    },
    /// Serialize a copy of the open workbook. Its package travels in the reply's binary payload.
    SaveCopy { workbook: crate::WorkbookId },
    /// Make an empty workbook to open with [`WorkbookRequest::Open`]. The reply is
    /// [`WorkbookReply::SaveCopy`] with its name and package. The open workbook stays as it is.
    BlankWorkbook,
    Ask {
        query: WorkbookQuery,
        budget: Budget,
    },
    Watch {
        query: WorkbookQuery,
        budget: Budget,
    },
    Unwatch(WatchId),
    AcknowledgeTiles {
        transaction: u64,
    },
    ResetTiles,
    Select {
        selection: Selection,
        client_seq: u64,
    },
    Navigate(Target),
    /// The page's settled scroll position of `sheet` (HOST_LAYERS 5.7): the 1-based top left cell, sequenced by
    /// the client. The runtime keeps it, so a reload finds the sheet where the person left it.
    ReportScroll {
        sheet: crate::grid::Sheet,
        row: u32,
        column: u32,
        client_seq: u64,
        /// The workbook the page showed. Another one can open before the report arrives, and its sheets have the
        /// same keys, so a report for a workbook that is gone is refused.
        #[serde(default)]
        workbook: Option<crate::WorkbookId>,
    },
    /// Ask where the runtime holds this connection's window scrolled on `sheet` (a reloaded page restores it).
    AskScroll { sheet: crate::grid::Sheet },
    /// The person double-clicked a cell or right-clicked cells, and the page has done nothing about it yet: the macros and
    /// add-ins hear of it first, and may do something else instead. A page asks when [`crate::WorkbookSummary::heard_clicks`]
    /// says that somebody listens. The reply is [`WorkbookReply::Clicked`]. New in 1.91.
    TellClick {
        workbook: crate::WorkbookId,
        /// The cell that was double-clicked, or what is selected after the right click.
        areas: Vec<crate::grid::Area>,
        right: bool,
    },
    /// The person's mouse button went down on cells, headings or a sheet tab (`down`), or is up again. The page selects as
    /// the button goes down and as it drags. Macros and add-ins hear of the outcome once, at the release. New in 1.108.
    Press { down: bool },
    /// The person followed the link of a cell, and the page has shown its place or handed over its address: the macros and
    /// add-ins hear of it. A page tells when [`crate::HeardClicks::links`] says that somebody listens. New in 1.97.
    TellLinkFollowed { workbook: crate::WorkbookId, at: crate::grid::Key },
    ReviewMacro { procedure: Option<String> },
    Preview {
        batch: Batch,
        depth: PreviewDepth,
    },
    PreviewProposal {
        proposal: crate::ProposalId,
        units: Vec<crate::UnitId>,
        depth: PreviewDepth,
    },
    Commit(Batch),
    Run(Operation),
    FormulaQuery(FormulaQuery),
    FormulaOperation(FormulaOperation),
    /// The one answer to a surface that takes one (`surfaces`). It names the surface's id, incarnation and
    /// revision as the host last sent them. The host replies [`WorkbookReply::Accepted`] or refuses with
    /// [`Refusal::SurfaceRefused`]; a refused answer resumes nothing.
    AnswerSurface {
        id: crate::SurfaceId,
        incarnation: u64,
        revision: u64,
        answer: crate::SurfaceAnswer,
    },
    /// Grant a file for the open file prompt it names (`surfaces`), before the prompt is answered with it. For a
    /// file to read, the packet's bytes are its content; a name to save under has none. The host replies
    /// [`WorkbookReply::Granted`]. A grant that the answer does not name ends with the prompt.
    GrantFile { id: crate::SurfaceId, incarnation: u64, revision: u64, name: String },
    /// Read a person's ribbon settings file: the packet's bytes are the file. The host keeps the file whole
    /// and replies [`WorkbookReply::Customization`] with what it says. A file that is refused leaves the
    /// one kept before as it was.
    ReadCustomization { format: crate::CustomizationFormat },
    /// Write the kept settings file with `edits` applied, everything else as it was read. `base` is the
    /// revision the edits were made against. The reply is [`WorkbookReply::CustomizationFile`] with the
    /// file in the packet's bytes; the edited file is the kept one from then on. If one edit is refused,
    /// none is applied.
    WriteCustomization { base: String, edits: Vec<crate::UiEdit>, format: crate::CustomizationFormat },
    /// What the person did on a surface that stays open (`surfaces`).
    SurfaceInput {
        id: crate::SurfaceId,
        incarnation: u64,
        revision: u64,
        input: crate::SurfaceInput,
    },
    /// Hold a password for one operation of this connection. The packet's bytes are its UTF-8 text, so the message
    /// itself can be logged. The host replies [`WorkbookReply::SecretHeld`]. It keeps one at a time: the next takes
    /// its place, and [`Operation::Protect`] or [`Operation::Unprotect`] uses it up, refused or not.
    HoldSecret,
    /// Give the program an add-in's file, the packet's bytes, to list and load. The host replies
    /// [`WorkbookReply::Accepted`], or refuses a kind that it cannot load and a file that is loaded already.
    /// New in 1.45.
    OfferAddin { name: String },
    /// Ask for the files of the page an open pane shows (`surfaces`). The reply is [`WorkbookReply::PaneContent`].
    /// New in 1.56.
    PaneContent { id: crate::SurfaceId, incarnation: u64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WorkbookReply {
    /// The agreement for this connection: the client's major, the lesser minor and the features
    /// both sides listed. `capabilities` are the connection's, with its origin and write policy.
    /// `incarnation` names the host runtime, so a client that reconnects knows whether it reached
    /// the same one. `window` is the workbook window the connection shows.
    Welcome {
        major: u32,
        minor: u32,
        #[serde(default)]
        features: Vec<String>,
        #[serde(default)]
        capabilities: crate::Capabilities,
        incarnation: u64,
        window: u32,
    },
    Answer(Answer<serde_json::Value>),
    Watching(WatchId),
    Preview(Preview),
    MacroReview(crate::MacroReview),
    MacroRun(crate::MacroRun),
    Stamp(Stamp),
    /// The reply to a commit that changed the workbook's sheets, in place of `Stamp`.
    Receipt(crate::EditReceipt),
    /// A workbook's package, in the packet's bytes: the reply to `SaveCopy` and to `BlankWorkbook`.
    SaveCopy { name: String },
    Accepted,
    /// Whether the page does what the click does by itself: edit the cell, or open the menu. When a macro waits at a question,
    /// the page does nothing yet, and [`crate::ViewRequest::FinishClick`] follows if it has to.
    Clicked { goes_on: bool },
    /// The handle the prompt is answered with.
    Granted(crate::GrantedFile),
    /// The handle an operation names the held password by.
    SecretHeld(crate::SecretHandle),
    /// The window's settled scroll of a sheet: 1-based top left cell and zoom in percent (1, 1 and 100 when unset).
    Scroll { sheet: crate::grid::Sheet, row: u32, column: u32, zoom: u16 },
    Formula(FormulaAnswer),
    /// What a ribbon settings file says: the reply to `ReadCustomization`.
    Customization(crate::UiCustomization),
    /// A ribbon settings file, in the packet's bytes: the reply to `WriteCustomization`. `revision` names
    /// the file the host keeps now.
    CustomizationFile { name: String, revision: String },
    PaneContent(crate::PaneContent),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub schema: u32,
    pub request: u64,
    pub message: Message,
}

impl Envelope {
    pub fn new(request: u64, message: Message) -> Self {
        Self {
            schema: SCHEMA_VERSION,
            request,
            message,
        }
    }

    /// The Hello of this build: its contract version and features.
    pub fn hello(request: u64) -> Self {
        let crate::Offer { major, minor, features } = crate::Offer::current();
        Self::new(request, Message::WorkbookRequest(WorkbookRequest::Hello { major, minor, features }))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    pub envelope: Envelope,
    pub bytes: Option<Vec<u8>>,
}

pub trait Carrier {
    fn send(&self, packet: &Packet) -> Result<(), Refusal>;
    fn receive(&self) -> Result<Option<Packet>, Refusal>;
}

struct Encoded {
    control: Vec<u8>,
    bytes: Option<Vec<u8>>,
}

type Queue = Rc<RefCell<VecDeque<Encoded>>>;

/// A bounded, FIFO carrier with separate control and binary payloads. Uses the same JSON control
/// encoding as remote carriers so in-process callers exercise the wire representation.
pub struct InProcess {
    incoming: Queue,
    outgoing: Queue,
    capacity: usize,
}

impl InProcess {
    pub fn pair(capacity: usize) -> (Self, Self) {
        let front = Queue::default();
        let back = Queue::default();
        (
            Self {
                incoming: front.clone(),
                outgoing: back.clone(),
                capacity,
            },
            Self {
                incoming: back,
                outgoing: front,
                capacity,
            },
        )
    }
}

impl Carrier for InProcess {
    fn send(&self, packet: &Packet) -> Result<(), Refusal> {
        let mut outgoing = self.outgoing.borrow_mut();
        if outgoing.len() >= self.capacity {
            return Err(Refusal::Transport("carrier queue is full".into()));
        }
        let control = serde_json::to_vec(&packet.envelope)
            .map_err(|error| Refusal::Transport(error.to_string()))?;
        outgoing.push_back(Encoded {
            control,
            bytes: packet.bytes.clone(),
        });
        Ok(())
    }

    fn receive(&self) -> Result<Option<Packet>, Refusal> {
        let Some(Encoded { control, bytes }) = self.incoming.borrow_mut().pop_front() else {
            return Ok(None);
        };
        decode(&control, bytes).map(Some)
    }
}

pub fn decode(control: &[u8], bytes: Option<Vec<u8>>) -> Result<Packet, Refusal> {
    #[derive(Deserialize)]
    struct Header {
        schema: u32,
    }
    let parse_error = |error: serde_json::Error| Refusal::Transport(error.to_string());
    let Header { schema } = serde_json::from_slice(control).map_err(parse_error)?;
    if schema != SCHEMA_VERSION {
        return Err(Refusal::SchemaMismatch {
            expected: SCHEMA_VERSION,
            received: schema,
        });
    }
    let envelope = serde_json::from_slice(control).map_err(parse_error)?;
    Ok(Packet { envelope, bytes })
}
