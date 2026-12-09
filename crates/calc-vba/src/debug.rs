//! A workbook project under the VBA debugger (dc-jz14k.16; CalcVBA docs/design/vm3-debugger.md,
//! "Debugger process architecture" > Hosts). When the user turns debugging on, the host loads the
//! project for the debugger ([`crate::events::load_project_for_debugging`]): it compiles with a
//! source map and runs on VM3, every call in frames. The project's [`DebugSession`] takes the
//! host's debug agent; a worksheet function a recalculation calls, a macro or an event handler
//! then stops in place on the owner thread, and the formula's result is published only after the
//! call returns. This crate is portable and has no transport: the native host
//! (`calc-vba-debug`) links the agent and listens for the adapter.
use crate::OwnedSession;
pub use calcvba_host::{DebugInstall, DebugInstaller, DebugTarget, FrameCompiler};
use std::rc::Rc;

/// One module as the project compiled it: the text breakpoints and the adapter's source view
/// refer to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugModule {
    pub name: String,
    pub text: String,
}

/// The session of a project loaded for the debugger.
#[derive(Clone)]
pub struct DebugSession {
    pub(crate) session: Rc<OwnedSession>,
}

impl std::fmt::Debug for DebugSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugSession")
            .field("modules", &self.modules().len())
            .field("attached", &self.attached())
            .finish()
    }
}

impl DebugSession {
    /// The project's modules as compiled, in project order.
    pub fn modules(&self) -> &[DebugModule] {
        self.session.debug_modules()
    }

    /// Enable debugging on the session's VM and install the agent `installer` builds. Refused
    /// while the project's VBA runs.
    pub fn attach(&self, installer: Box<dyn DebugInstaller>) -> Result<(), String> {
        self.session.attach_debugger(installer)
    }

    /// Remove the agent and its breakpoints. Calls go on running in VM3 frames.
    pub fn detach(&self) -> Result<(), String> {
        self.session.detach_debugger()
    }

    /// Whether an agent is installed.
    pub fn attached(&self) -> bool {
        self.session.debugger_attached()
    }

    /// The host's idle handler: the agent answers what its adapter sent while no VBA of the
    /// project runs. `false` while VBA runs or is stopped, where the agent answers itself.
    pub fn idle(&self) -> bool {
        self.session.debug_idle()
    }
}
