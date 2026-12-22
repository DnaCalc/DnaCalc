//! The conversation between a person and the agent they connected to this workbook (dc-uzzx8). DNA Calc asks no
//! AI service anything: an agent the person runs comes in through a door of this computer, reads the workbook
//! and offers proposals, which wait for the person.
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

/// What was said in this workbook and who listens. It is not kept in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChat {
    pub door: AgentDoor,
    /// The name the agent gave itself when it last came in through this door.
    pub agent: Option<String>,
    /// The agent is waiting for the person's next message.
    pub listening: bool,
    pub lines: Vec<ChatLine>,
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
