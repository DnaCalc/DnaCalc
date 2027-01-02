//! The conversation between a person and the agent they connected to this workbook (dc-uzzx8). DNA Calc asks no
//! AI service anything: an agent the person runs comes in through a door of this computer, reads the workbook
//! and offers proposals, which wait for the person.
use crate::grid::Sheet;
use crate::{ProposalId, ProposalStatus, UnitId};
use serde::{Deserialize, Serialize};

/// Whether an agent of the person's can come in to this workbook.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentDoor {
    /// This program has no way in for an agent. A page on a website has none.
    #[default]
    Unavailable,
    Closed,
    /// The address to give to the agent. Whoever has it can read this workbook and offer changes, so it is new
    /// each time the door is opened and ends when it is closed or another workbook opens.
    Open { address: String },
}

/// How much of this workbook an agent may read. New in 1.125.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentAccess {
    /// It proposes and never sees: nothing that depends on the workbook's data goes back to it, so no result, error or
    /// count either. With `names` it learns what sheets, tables, columns, defined names and the workbook's own functions
    /// are called.
    BuildOnly { names: bool },
    /// These worksheets, and the results on them.
    Sheets { sheets: Vec<Sheet> },
    /// Everything in it, the macros and hidden worksheets too.
    Workbook,
}

impl Default for AgentAccess {
    fn default() -> Self {
        Self::BuildOnly { names: false }
    }
}

/// What the person lets an agent do in this workbook. New in 1.125.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRules {
    pub access: AgentAccess,
    /// It may call add-in functions and macros when it tries values. Such a call can be slow, cost money or reach out
    /// of the computer.
    #[serde(default)]
    pub calls: bool,
}

/// Something that went to the agent. New in 1.125.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentSent {
    /// What it was, for a person to read: `Sheet1!A1:D20`.
    pub what: String,
    /// When it last went, as Excel counts days, on the computer's own clock. `None` where the host has no clock.
    pub at: Option<f64>,
    /// How many times it went.
    pub times: u64,
}

/// What was said in this workbook and who listens. It is not kept in the file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentChat {
    pub door: AgentDoor,
    /// The name the agent gave itself when it last came in through this door.
    pub agent: Option<String>,
    /// The agent is waiting for the person's next message.
    pub listening: bool,
    pub lines: Vec<ChatLine>,
    /// What the person lets it do. It holds from one opening of the door to the next, while the workbook is open.
    #[serde(default)]
    pub rules: AgentRules,
    /// What of this workbook went to an agent since it was opened, the latest last.
    #[serde(default)]
    pub sent: Vec<AgentSent>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLine {
    /// Rises through the conversation, with gaps.
    pub number: u64,
    /// The agent's name, or `None` for the person.
    pub agent: Option<String>,
    pub text: String,
    /// The changes the agent offered with this line.
    pub proposal: Option<ChatProposal>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatProposal {
    pub id: ProposalId,
    pub units: Vec<(UnitId, ProposalStatus)>,
}
