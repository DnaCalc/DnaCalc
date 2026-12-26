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
    /// What the compile appended to the authored text, including worksheet control properties
    /// and forwarding entries for private worksheet functions.
    pub(crate) generated: String,
}

impl DebugModule {
    /// The code, as the VBE shows it, of `text`, this module's text as the IDE edited it: without
    /// what the compile appended ([`Self::text`] ends with it) and without the `Attribute` lines
    /// ([`module_code`]).
    pub fn code(&self, text: &str) -> String {
        module_code(text.strip_suffix(self.generated.as_str()).unwrap_or(text))
    }

    /// Whether each line of `file`, the module's exported file, is the same line of
    /// [`Self::text`]: then a line there is a line here. The compile leaves a blank line where an
    /// `Attribute` line of a procedure stood. A class file with a header above its code is not.
    pub fn has_lines_of(&self, file: &str) -> bool {
        let mut compiled = self.text.lines();
        file.lines().all(|line| {
            compiled.next().is_some_and(|own| {
                own == line || (own.trim().is_empty() && line.trim_start().starts_with("Attribute "))
            })
        })
    }
}

/// The code of a module as the VBE shows it, from its text as the project compiled it
/// ([`DebugModule::text`], which the IDE shows and edits): without its `Attribute` lines and the
/// blank lines the procedure attributes left where they stood. What
/// [`crate::OfficeProject::with_module`] takes; the project keeps the module's attributes.
pub fn module_code(text: &str) -> String {
    crate::runtime::module_code(text)
}

/// The code of a module as the VBE shows it, from its exported file without the lines above the
/// code that only a file has: its `Attribute` lines still stand in their procedures.
pub fn file_code(text: &str) -> String {
    crate::runtime::file_code(text)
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

    /// The CalcVBA host session the project runs in, for the debug agent's host
    /// (`calcvba_debug_agent::SessionDebugger`), which installs the agent in it and answers there.
    pub fn host_session(&self) -> Rc<calcvba_host::OwnedSession> {
        self.session.host_session()
    }
}
