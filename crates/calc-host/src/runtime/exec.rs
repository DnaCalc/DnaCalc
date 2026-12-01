//! The runtime's command entry (HOST_LAYERS 5.5, dc-mjtfh): `HostRuntime::execute_view(actor, command)`
//! runs a view command against the session of the workbook it names. The ingress follows from the
//! actor, not from a field the caller picks (the bug of HOST_LAYERS 3.1): a person's gesture is
//! user-interface order, every other actor is automation order. Names are provisional.
//!
//! The runtime holds a shared handle to each workbook's session ([`HostRuntime::adopt_session`]);
//! the runtime's registry is the calculation domain: one set of sessions (dc-9cbv9).
use crate::automation::{HostRuntime, busy};
use calc_object_model::AutoError;
use std::{cell::RefCell, rc::Rc};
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
    /// Set the zoom of the window showing `sheet`, in percent (10 to 400).
    Zoom { workbook: u64, sheet: calc_value::SheetId, percent: u16 },
    /// Scroll the window showing `sheet` so that `row` and `column` (1-based) are its top left cell.
    Scroll { workbook: u64, sheet: calc_value::SheetId, row: u32, column: u32 },
}

impl ViewCommand {
    fn workbook(&self) -> u64 {
        match self {
            ViewCommand::Select { workbook, .. }
            | ViewCommand::Zoom { workbook, .. }
            | ViewCommand::Scroll { workbook, .. } => *workbook,
        }
    }
}

impl HostRuntime {
    /// Hold a shared handle to workbook `workbook`'s session, so runtime commands can reach it.
    pub fn adopt_session(&self, workbook: u64, session: Rc<RefCell<crate::HostSession>>) {
        // A workbook is a domain member from the moment the runtime holds its session. Busy (a domain
        // calculation in progress) cannot happen on the thread that is adopting.
        let _ = self.domain.borrow_mut().insert_shared(crate::DomainWorkbookId::of_book(workbook), session);
    }

    /// The shared session of workbook `workbook`, for a face that attaches to it (the skin host, HOST_LAYERS 4.10).
    pub fn session_of(&self, workbook: u64) -> Option<Rc<RefCell<crate::HostSession>>> {
        self.domain.borrow().shared(crate::DomainWorkbookId::of_book(workbook))
    }

    /// Tell every subscriber that `actor` changed workbook `workbook`'s selection.
    pub fn announce_selection(&self, actor: Actor, workbook: u64) {
        self.publish(actor, super::feed::RuntimeEvent::Selection { workbook });
    }

    /// Stop holding workbook `workbook`'s session (it closed).
    pub fn release_session(&self, workbook: u64) {
        let _ = self.domain.borrow_mut().remove(crate::DomainWorkbookId::of_book(workbook));
    }

    /// A face's `Select` on the session it holds (the same command as [`ViewCommand::Select`]), returning
    /// the receipt for callers that read its error.
    pub(crate) fn select_on(session: &mut crate::HostSession, selection: Selection) -> crate::IntentReceipt {
        session.dispatch_from(Actor::Face.ingress(), SkinIntent::Select(selection))
    }
    /// Apply a view command to a session the caller already holds: the one place a view command takes
    /// effect. A face running inside a frame (a macro's `Range.Select`, a `Window.Zoom` setter) uses the
    /// loan it holds, which is the child frame of HOST_LAYERS 5.8; [`HostRuntime::execute_view`] borrows the
    /// session itself. The ingress follows from the actor.
    pub fn apply_view(actor: Actor, session: &mut crate::HostSession, command: &ViewCommand) -> Result<(), AutoError> {
        match command {
            ViewCommand::Select { selection, .. } => {
                let receipt = session.dispatch_from(actor.ingress(), SkinIntent::Select(selection.clone()));
                match receipt.error {
                    None => Ok(()),
                    Some(IntentError::UnknownSheet(_)) => {
                        Err(AutoError::excel(1004, "Select method of Range class failed"))
                    }
                    Some(other) => Err(AutoError::excel(1004, other.to_string())),
                }
            }
            ViewCommand::Zoom { sheet, percent, .. } => {
                if !(10..=400).contains(percent) {
                    return Err(AutoError::excel(1004, "Zoom property of Window class failed"));
                }
                session.host.set_sheet_zoom(*sheet, *percent);
                Ok(())
            }
            ViewCommand::Scroll { sheet, row, column, .. } => {
                if !(1..=1_048_576).contains(row) || !(1..=16_384).contains(column) {
                    return Err(AutoError::excel(1004, "Scroll of Window class failed"));
                }
                session.host.sheet_view_overrides.entry(*sheet).or_default().top_left = Some((*row, *column));
                Ok(())
            }
        }
    }

    /// Run a view command as `actor`. A workbook the runtime does not hold, or whose session is lent to
    /// running code, is refused (`busy`) and nothing changes.
    pub fn execute_view(&self, actor: Actor, command: ViewCommand) -> Result<(), AutoError> {
        let workbook = command.workbook();
        let session = self
            .domain
            .borrow()
            .shared(crate::DomainWorkbookId::of_book(workbook))
            .ok_or_else(|| AutoError::excel(1004, "Select method failed: the workbook is not open"))?;
        {
            let mut held = session.try_borrow_mut().map_err(|_| busy())?;
            Self::apply_view(actor, &mut held, &command)?;
        }
        if matches!(command, ViewCommand::Select { .. }) {
            self.announce_selection(actor, workbook);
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
