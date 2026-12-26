//! DNA Calc's host of the CalcVBA debug agent (dc-jz14k.16; CalcVBA docs/design/vm3-debugger.md,
//! "Debugger process architecture" > Hosts). The code being debugged is the code DNA Calc runs: a
//! workbook project loaded for the debugger (`calc_host_vba::prepare_for_debugging`, or the file
//! project's `prepare_file_project_for_debugging`) hands its [`DebugSession`] to [`DebugHost::listen`].
//! The host is CalcVBA's own (`calcvba_debug_agent::SessionDebugger`, which the Excel XLL host
//! uses too): it listens on a loopback port and writes the rendezvous file
//! (`<pid>.json`, in the user's folder that CalcVBA's `calcvba_debug_wire::rendezvous_path` names), so a debug adapter (`calcvba-cli dap`, which DNA Kode
//! starts) attaches by process id, and installs the agent in the session's VM.
//!
//! A recalculation that calls one of the project's worksheet functions stops in place at a
//! breakpoint on the owner thread: the agent runs its command loop there, below the
//! calculation, which publishes the formula's result only after the call returns. While the
//! session is stopped, the agent runs the host's pump ([`Options::pump`]) between requests; work
//! that would run VBA in the stopped session is refused by the session (`Reentry`) and stays
//! with the host. While no VBA runs, requests reach the owner thread through the host's waker
//! ([`Options::wake`]), and the host's idle handler ([`DebugHost::idle`]) lets the agent answer;
//! watches and Immediate lines then run in the project (the VBE's design mode). At a stop they
//! compile in the stopped procedure against the libraries the project was compiled with. An edit
//! the IDE applies compiles the same way; the run takes it when only the bodies of procedures
//! not on the stack change (CalcVBA's `Vm3::debug_replace_program`), and the host gets the new
//! module code ([`Options::on_edit`]). The VBE's Reset (DAP `terminate`) ends the stopped call as
//! `End` does, so its formula gets `#VALUE!` as in Excel; the session then resets the project's
//! module-level and Static state and keeps the agent, its breakpoints and the attached IDE.
//!
//! Native only: the agent listens on a socket and the rendezvous file lives in a folder of the user's.

#[cfg(target_arch = "wasm32")]
compile_error!(
    "calc-vba-debug is native-only and must not be built for wasm32; portable and browser builds exclude it"
);

use std::io;
use std::sync::Arc;
use std::time::Duration;

use calc_vba::debug::{DebugSession, file_code, module_code};
use calcvba_debug_agent::SessionDebugger;
use calcvba_debug_agent::hosted;

/// What the host names as `Hello::host`.
pub const HOST: &str = "dna-calc";

/// How the owner thread is reached and kept alive.
#[derive(Default)]
pub struct Options {
    /// What the handshake names as the debuggee: the workbook.
    pub program: String,
    /// Modules an editor has open as files: the module's name, the file's path and its text. A
    /// breakpoint in such a file stops the module, and a stop is shown in the file. A file whose
    /// lines are not the module's ([`calc_vba::debug::DebugModule::has_lines_of`]) is left out:
    /// that module is shown by its reference, as one without a file.
    pub files: Vec<(String, String, String)>,
    /// Called on a transport thread when an adapter attaches or sends a request: the host wakes
    /// its owner thread, which calls [`DebugHost::idle`] when no VBA runs.
    pub wake: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Run every interval while VBA is stopped and no request arrives (the window's message
    /// loop). It must not start VBA in the stopped session.
    pub pump: Option<(Box<dyn FnMut()>, Duration)>,
    /// Called on the owner thread when the run takes an edit, with each edited module's name and
    /// its code as the VBE shows it ([`calc_vba::debug::DebugModule::code`]: without its
    /// `Attribute` lines and what the compile appended): the host carries it into the workbook's
    /// VBA project (`calc_host_vba::take_debugger_edit`) once the run's recalculation returned.
    pub on_edit: Option<Box<dyn FnMut(&str, &str)>>,
}

/// The agent in one project session, listening for adapters. Dropping it removes the agent (an
/// attached adapter sees its connection close) and the rendezvous file.
pub struct DebugHost {
    debugger: SessionDebugger,
}

impl std::fmt::Debug for DebugHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugHost")
            .field("debugger", &self.debugger)
            .finish()
    }
}

impl DebugHost {
    /// Turn debugging on for `session`: install the agent, listen on a free loopback port with a
    /// fresh token and write the rendezvous file. The calling thread is the owner thread: it
    /// runs the project's VBA, stops there and must call [`Self::idle`] when woken.
    pub fn listen(session: DebugSession, options: Options) -> io::Result<Self> {
        let modules = session.modules().to_vec();
        let files: Vec<_> = options
            .files
            .into_iter()
            .filter(|(name, _, text)| {
                modules.iter().any(|compiled| compiled.name.eq_ignore_ascii_case(name) && compiled.has_lines_of(text))
            })
            .collect();
        let (paths, texts): (Vec<_>, Vec<_>) =
            files.into_iter().map(|(name, path, text)| ((name.clone(), path), (name, text))).unzip();
        let in_files: Vec<String> = paths.iter().map(|(name, _)| name.clone()).collect();
        // The agent gives an edited module's whole text; the workbook keeps its code.
        let on_edit = options.on_edit.map(|mut on_edit| {
            Box::new(move |module: &str, text: &str| {
                let code = if in_files.iter().any(|name| name.eq_ignore_ascii_case(module)) {
                    file_code(text)
                } else {
                    modules
                        .iter()
                        .find(|compiled| compiled.name.eq_ignore_ascii_case(module))
                        .map_or_else(|| module_code(text), |compiled| compiled.code(text))
                };
                on_edit(module, &code);
            }) as hosted::OnEdit
        });
        let debugger = SessionDebugger::listen(
            session.host_session(),
            hosted::Options {
                host: HOST.into(),
                program: options.program,
                paths,
                texts,
                wake: options.wake,
                pump: options.pump,
                on_edit,
            },
        )?;
        Ok(Self { debugger })
    }

    /// The loopback address adapters connect to.
    pub fn local_addr(&self) -> std::net::SocketAddr {
        self.debugger.local_addr()
    }

    /// The rendezvous file an adapter reads to attach by process id.
    pub fn rendezvous(&self) -> &std::path::Path {
        self.debugger.rendezvous()
    }

    /// The owner thread's idle handler: the agent adopts an adapter that attached and answers
    /// what it sent. `false` while the project's VBA runs or is stopped (the agent answers
    /// there).
    pub fn idle(&self) -> bool {
        self.debugger.idle()
    }
}
