//! The runtime's command entry (HOST_LAYERS 5.5, dc-mjtfh): `HostRuntime::execute_view(actor, command)`
//! runs a view command against the session of the workbook it names. The ingress follows from the
//! actor, not from a field the caller picks (the bug of HOST_LAYERS 3.1): a person's gesture is
//! user-interface order, every other actor is automation order. Names are provisional.
//!
//! The runtime holds a shared handle to each workbook's session ([`HostRuntime::adopt_session`]);
//! the owner of the construction (HOST_LAYERS 4.9) will hand it the only one (dc-9cbv9).
use super::*;
use crate::{CommandIngress, IntentError, Selection, SkinIntent};

/// Who issues a command. The origin decides the ingress and, later, the audit entry and the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    /// A person, through a view.
    User,
    /// A VBA macro.
    Macro,
    /// A COM client, the C API or an Office.js add-in.
    Face,
    /// A hosting caller (Rust, C, Python, .NET).
    Hosting,
    /// An agent or an extension.
    Agent,
}

impl Actor {
    /// A person's gesture is user-interface order; macro, COM, hosting and agent are automation order.
    pub fn ingress(self) -> CommandIngress {
        match self {
            Actor::User => CommandIngress::UserInterface,
            _ => CommandIngress::Automation,
        }
    }
}

/// A command on view state (HOST_LAYERS 5.5); more variants follow with the window table's selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewCommand {
    /// Select areas in the workbook, with the active cell.
    Select { workbook: u64, selection: Selection },
}

impl HostRuntime {
    /// Hold a shared handle to workbook `workbook`'s session, so runtime commands can reach it.
    pub fn adopt_session(&self, workbook: u64, session: Rc<RefCell<crate::HostSession>>) {
        self.sessions.borrow_mut().insert(workbook, session);
    }

    /// Stop holding workbook `workbook`'s session (it closed).
    pub fn release_session(&self, workbook: u64) {
        self.sessions.borrow_mut().remove(&workbook);
    }

    /// Run a view command as `actor`. A workbook the runtime does not hold, or whose session is lent to
    /// running code, is refused (`busy`) and nothing changes.
    pub fn execute_view(&self, actor: Actor, command: ViewCommand) -> Result<(), AutoError> {
        let ViewCommand::Select { workbook, selection } = command;
        let session = self
            .sessions
            .borrow()
            .get(&workbook)
            .cloned()
            .ok_or_else(|| AutoError::excel(1004, "Select method failed: the workbook is not open"))?;
        {
            let mut held = session.try_borrow_mut().map_err(|_| busy())?;
            let receipt = held.dispatch_from(actor.ingress(), SkinIntent::Select(selection));
            match receipt.error {
                None => {}
                Some(IntentError::UnknownSheet(_)) => {
                    return Err(AutoError::excel(1004, "Select method of Range class failed"));
                }
                Some(other) => return Err(AutoError::excel(1004, other.to_string())),
            }
        }
        // Bring the object model's snapshot of the workbook up to date.
        let automations = self.live_automations();
        let held = session.try_borrow().map_err(|_| busy())?;
        for automation in automations {
            if automation.workbook_identity().is_ok_and(|id| id == workbook) {
                automation.context_changed(&held);
            }
        }
        Ok(())
    }
}
