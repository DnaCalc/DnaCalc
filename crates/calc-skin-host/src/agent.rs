//! The door through which a person's own agent reaches the open workbook (dc-uzzx8, SKIN_ARCHITECTURE 10). It is
//! shut until the person opens it, for this workbook only. The agent reads what the person lets it read
//! ([`reach`]), talks and offers proposals. It never writes: a person accepts each proposal. No AI service is called from here.
//!
//! A carrier that can take a local connection offers addresses with [`SkinHost::offer_agent_door`] and hands each
//! message to [`SkinHost::agent_message`]. The protocol itself is in [`protocol`].

mod page;
mod prompts;
pub(crate) mod protocol;
mod reach;
mod tools;

use crate::{SkinHost, State, invalid};
use calc_skin::{AgentAccess, AgentChat, AgentDoor, AgentRules, AgentSent, ChatLine, ChatProposal, Origin, ProposalId, ProposalStatus, Refusal, UnitId, WritePolicy};
use std::rc::Rc;

/// The longest text one line of the conversation holds.
const LINE: usize = 16_384;
/// Lines kept. The oldest leave first.
const LINES: usize = 500;

/// Gives a new address, which nobody can guess, each time a person opens the door.
pub type AgentAddress = Rc<dyn Fn() -> Result<String, String>>;

#[derive(Default)]
pub(crate) struct Chat {
    carrier: Option<AgentAddress>,
    address: Option<String>,
    agent: Option<String>,
    listening: bool,
    lines: Vec<Said>,
    last: u64,
    /// The last entry the agent has been given.
    given: u64,
    proposals: u64,
    /// What the person lets the agent do in this workbook.
    rules: AgentRules,
    sent: Vec<AgentSent>,
    /// Proposals that could not be prepared since the person last did something. An agent that may not see is not told.
    unprepared: usize,
    /// The agent's program can show pages in its own window.
    pages: bool,
    /// The page beside the workbook: its number, and what the agent asked for.
    page: Option<(u64, serde_json::Value)>,
}

struct Said {
    number: u64,
    what: What,
}

enum What {
    Line { agent: Option<String>, text: String, proposal: Option<ProposalId> },
    /// The person decided about a proposal. The agent hears of it; the page shows it on the proposal.
    Decided { proposal: ProposalId, accepted: Vec<UnitId>, rejected: Vec<UnitId> },
}

impl Chat {
    fn add(&mut self, what: What) {
        self.last += 1;
        self.lines.push(Said { number: self.last, what });
        if self.lines.len() > LINES {
            self.lines.remove(0);
        }
    }

    /// The conversation about the workbook that comes on show, or a new one; answers the one about the workbook that
    /// leaves. The door shuts: it was opened for that workbook.
    pub(crate) fn change_workbook(&mut self, held: Option<Self>) -> Self {
        let mut now = held.unwrap_or_default();
        now.carrier = self.carrier.take();
        now.last = now.last.max(self.last);
        now.given = now.last;
        (now.address, now.agent, now.listening) = (None, None, false);
        std::mem::replace(self, now)
    }

    /// Another workbook is here now: nothing said about the last one stands, and its agent is outside.
    pub(crate) fn replace_workbook(&mut self) {
        *self = Self { carrier: self.carrier.take(), last: self.last, ..Self::default() };
        self.given = self.last;
    }
}

pub(crate) fn facts(state: &State) -> AgentChat {
    let chat = &state.chat;
    AgentChat {
        door: match (&chat.address, &chat.carrier) {
            (Some(address), _) => AgentDoor::Open { address: address.clone() },
            (None, Some(_)) => AgentDoor::Closed,
            (None, None) => AgentDoor::Unavailable,
        },
        agent: chat.agent.clone(),
        listening: chat.listening,
        lines: chat.lines.iter().filter_map(|said| match &said.what {
            What::Line { agent, text, proposal } => Some(ChatLine {
                number: said.number,
                agent: agent.clone(),
                text: text.clone(),
                proposal: proposal.as_ref().map(|id| ChatProposal { id: id.clone(), units: units(state, id) }),
            }),
            What::Decided { .. } => None,
        }).collect(),
        rules: chat.rules.clone(),
        sent: chat.sent.clone(),
    }
}

fn units(state: &State, id: &ProposalId) -> Vec<(UnitId, ProposalStatus)> {
    state.proposals.get(id).into_iter().flat_map(|staged| &staged.review.units)
        .map(|unit| (unit.id.clone(), unit.status)).collect()
}

pub(crate) fn say(state: &mut State, origin: &Origin, text: &str) -> Result<(), Refusal> {
    let agent = match origin {
        Origin::User { .. } => None,
        Origin::Agent { agent, .. } => Some(agent.clone()),
        _ => return Err(Refusal::PolicyRefused),
    };
    let text = text.trim();
    if text.is_empty() || text.len() > LINE {
        return Err(invalid("Write between 1 and 16,384 characters"));
    }
    if agent.is_none() {
        state.chat.unprepared = 0;
    }
    state.chat.add(What::Line { agent, text: text.into(), proposal: None });
    state.proposal_revision += 1;
    Ok(())
}

/// Every proposal an agent makes is also a line of the conversation.
pub(crate) fn offered(state: &mut State, agent: &str, id: &ProposalId, intent: &str) {
    state.chat.add(What::Line { agent: Some(agent.into()), text: intent.into(), proposal: Some(id.clone()) });
}

pub(crate) fn decided(state: &mut State, id: &ProposalId, accepted: &[UnitId], rejected: &[UnitId]) {
    state.chat.unprepared = 0;
    state.chat.add(What::Decided { proposal: id.clone(), accepted: accepted.to_vec(), rejected: rejected.to_vec() });
}

pub(crate) fn admit(state: &mut State, origin: &Origin, open: bool) -> Result<(), Refusal> {
    if !matches!(origin, Origin::User { .. }) {
        return Err(Refusal::PolicyRefused);
    }
    if open == state.chat.address.is_some() {
        return Ok(());
    }
    state.chat.address = if open {
        let carrier = state.chat.carrier.clone().ok_or(Refusal::NotAvailableHere {
            capability: calc_skin::Capability::Workbook, route: None,
        })?;
        Some(carrier().map_err(|reason| Refusal::Excel { reason })?)
    } else {
        None
    };
    state.chat.agent = None;
    state.chat.listening = false;
    state.proposal_revision += 1;
    Ok(())
}

/// Only the person chooses what an agent may do. It holds at once, also for one that is connected.
pub(crate) fn set_rules(state: &mut State, origin: &Origin, rules: AgentRules) -> Result<(), Refusal> {
    if !matches!(origin, Origin::User { .. }) {
        return Err(Refusal::PolicyRefused);
    }
    if let AgentAccess::Sheets { sheets } = &rules.access {
        let own = crate::query::address_book(state).sheets;
        if sheets.iter().any(|sheet| own.iter().all(|(known, _)| known != sheet)) {
            return Err(invalid("Choose worksheets of this workbook"));
        }
    }
    if state.chat.rules != rules {
        state.chat.rules = rules;
        state.proposal_revision += 1;
    }
    Ok(())
}

pub(crate) fn page_beside(state: &State, tried: Option<&[(String, String)]>) -> Option<calc_skin::AgentPage> {
    page::beside(state, tried)
}

pub(crate) fn close_page(state: &mut State, origin: &Origin) -> Result<(), Refusal> {
    if !matches!(origin, Origin::User { .. }) {
        return Err(Refusal::PolicyRefused);
    }
    if state.chat.page.take().is_some() {
        state.proposal_revision += 1;
    }
    Ok(())
}

impl SkinHost {
    /// Lets the person open a door for their agent. `address` makes a new, unguessable address of this carrier.
    pub fn offer_agent_door(&self, address: AgentAddress) {
        let mut state = self.state.borrow_mut();
        state.chat.carrier = Some(address);
        state.proposal_revision += 1;
    }

    /// The address of the open door.
    pub fn agent_door(&self) -> Option<String> {
        self.state.borrow().chat.address.clone()
    }

    /// Answers one message that came to the open door's address. A message that waits for the person is
    /// answered with [`AgentReply::Later`]: the carrier brings it again after a moment, and says `last` when the
    /// time it may wait is over.
    pub fn agent_message(&self, message: &AgentMessage, last: bool) -> AgentReply {
        if self.state.borrow().chat.address.is_none() {
            return AgentReply::Refused;
        }
        protocol::answer(Some(self), message, last)
    }

    /// The agent that waited has gone.
    pub fn agent_left(&self) {
        self.listening(false);
    }

    fn listening(&self, listening: bool) {
        let mut state = self.state.borrow_mut();
        if state.chat.listening != listening {
            state.chat.listening = listening;
            state.proposal_revision += 1;
        }
    }

    fn agent_named(&self, name: &str) {
        let mut state = self.state.borrow_mut();
        let name: String = name.trim().chars().filter(|letter| !letter.is_control()).take(80).collect();
        if !name.is_empty() && state.chat.agent.as_deref() != Some(&name) {
            state.chat.agent = Some(name);
            state.proposal_revision += 1;
        }
    }

    fn agent_port(&self, proposal: &str) -> crate::Connection {
        let agent = self.state.borrow().chat.agent.clone().unwrap_or_else(|| "Agent".into());
        self.connect(Origin::Agent { agent, proposal: proposal.into() }, WritePolicy::Propose)
    }
}

/// Answers a message with no workbook at hand, for a program that agents start before the person opened a door: what it
/// offers is known, and a request about a workbook hears what the person has to do first.
pub fn agent_outside(message: &AgentMessage) -> AgentReply {
    protocol::answer(None, message, true)
}

/// One HTTP request of the protocol: its body and the headers that repeat parts of it.
#[derive(Clone, Debug, Default)]
pub struct AgentMessage {
    pub body: String,
    pub version: Option<String>,
    pub method: Option<String>,
    pub name: Option<String>,
}

impl AgentMessage {
    /// `header` gives the value of a header that the request holds once.
    pub fn new(body: String, header: impl Fn(&str) -> Option<String>) -> Self {
        Self { body, version: header("mcp-protocol-version"), method: header("mcp-method"), name: header("mcp-name") }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentReply {
    /// An HTTP status and a JSON body.
    Answer(u16, String),
    /// Taken in, with nothing to answer.
    Accepted,
    /// Nothing yet. Bring the message again, for at most this many seconds from its arrival.
    Later { seconds: u64 },
    /// The door is shut.
    Refused,
}
