//! DNA Calc's host of the CalcVBA debug agent (dc-jz14k.16; CalcVBA docs/design/vm3-debugger.md,
//! "Debugger process architecture" > Hosts). The code being debugged is the code DNA Calc runs: a
//! workbook project loaded for the debugger (`calc_host_vba::prepare_for_debugging`, or the file
//! project's `prepare_file_project_for_debugging`) hands its [`DebugSession`] to [`DebugHost::listen`].
//! The host then listens on a loopback port and writes the rendezvous file
//! (`<temp>/calcvba-debug/<pid>.json`), so a debug adapter (`calcvba-cli dap`, which DNA Kode
//! starts) attaches by process id, and installs the agent in the session's VM.
//!
//! A recalculation that calls one of the project's worksheet functions stops in place at a
//! breakpoint on the owner thread: the agent runs its command loop there, below the
//! calculation, which publishes the formula's result only after the call returns. While the
//! session is stopped, the agent runs the host's pump ([`Options::pump`]) between requests; work
//! that would run VBA in the stopped session is refused by the session (`Reentry`) and stays
//! with the host. While no VBA runs, requests reach the owner thread through the host's waker
//! ([`Options::wake`]), and the host's idle handler ([`DebugHost::idle`]) lets the agent answer.
//! Watch expressions and Immediate lines compile in the stopped procedure against the libraries
//! the project was compiled with. An edit the IDE applies at a stop compiles the same way; the run
//! takes it when only the bodies of procedures not on the stack change (CalcVBA's
//! `Vm3::debug_replace_program`), and the host gets the new module text ([`Options::on_edit`]).
//! The VBE's Reset (DAP `terminate`) ends the stopped call as `End` does, so its formula gets
//! `#VALUE!` as in Excel; the session then resets the project's module-level and Static state and
//! keeps the agent, its breakpoints and the attached IDE.
//!
//! Native only: the agent listens on a socket and the rendezvous file lives in the temp folder.

#[cfg(target_arch = "wasm32")]
compile_error!(
    "calc-vba-debug is native-only and must not be built for wasm32; portable and browser builds exclude it"
);

use std::cell::RefCell;
use std::io;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use calc_vba::debug::{
    DebugInstall, DebugInstaller, DebugModule, DebugSession, DebugTarget, FrameCompiler,
    module_code,
};
use calcvba_bind::frame_code::{FrameCompileError, FrameInput};
use calcvba_debug_agent::{
    AgentHost, AttachPoint, DebugCompiler, ModuleSource, Session, Waker, module_infos,
};
use calcvba_debug_wire::{Hello, PROTOCOL, RunState};
use calcvba_hal::{HostOutputTap, ThreadOutputTapGuard, install_thread_output_tap};
use calcvba_ir::source_map::{FrameCode, SourceMap};
use calcvba_ir::{CalcProgram, FuncId};
use calcvba_vm3::Vm3;
use calcvba_vm3::debug::DebugPauseHandle;

/// What the host names as `Hello::host`.
pub const HOST: &str = "dna-calc";

/// How the owner thread is reached and kept alive.
#[derive(Default)]
pub struct Options {
    /// What the handshake names as the debuggee: the workbook.
    pub program: String,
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

/// The agent in one project session, listening for adapters.
pub struct DebugHost {
    session: DebugSession,
    /// The listener and this process's rendezvous file (removed when it drops).
    point: AttachPoint,
    _tap: ThreadOutputTapGuard,
}

impl std::fmt::Debug for DebugHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugHost")
            .field("addr", &self.point.local_addr())
            .field("rendezvous", &self.point.path())
            .finish_non_exhaustive()
    }
}

/// What the installer leaves for the host, written on the owner thread.
#[derive(Default)]
struct Installed {
    point: Option<AttachPoint>,
    tap: Option<Arc<dyn HostOutputTap>>,
    error: Option<io::Error>,
}

/// The agent's compiler: watches, Immediate lines and edits compile against the project.
struct Compiler<'a> {
    frame: FrameCompiler<'a>,
    /// The project's modules as compiled, for the code of an edited text.
    modules: Vec<DebugModule>,
    on_edit: Option<Box<dyn FnMut(&str, &str)>>,
}

impl DebugCompiler for Compiler<'_> {
    fn compile_in_frame(
        &mut self,
        unit: usize,
        program: &CalcProgram,
        map: &SourceMap,
        func: FuncId,
        input: FrameInput<'_>,
    ) -> Result<FrameCode, FrameCompileError> {
        self.frame.compile_in_frame(unit, program, map, func, input)
    }

    fn compile_edit(
        &mut self,
        unit: usize,
        edits: &[(&str, &str)],
        linked: &CalcProgram,
    ) -> Result<(CalcProgram, SourceMap), String> {
        self.frame.compile_edit(unit, edits, linked)
    }

    fn edited(&mut self, unit: usize, edits: &[(&str, &str)]) {
        self.frame.edited(unit, edits);
        if let Some(on_edit) = self.on_edit.as_mut() {
            for (module, text) in edits {
                let code = self
                    .modules
                    .iter()
                    .find(|compiled| compiled.name.eq_ignore_ascii_case(module))
                    .map_or_else(|| module_code(text), |compiled| compiled.code(text));
                on_edit(module, &code);
            }
        }
    }
}

struct Installer {
    program: String,
    sources: Vec<ModuleSource>,
    pause: Arc<Mutex<Option<DebugPauseHandle>>>,
    waker: Waker,
    pump: Option<(Box<dyn FnMut()>, Duration)>,
    modules: Vec<DebugModule>,
    on_edit: Option<Box<dyn FnMut(&str, &str)>>,
    installed: Rc<RefCell<Installed>>,
}

impl DebugInstaller for Installer {
    fn install<'a>(self: Box<Self>, target: DebugTarget<'a>) -> DebugInstall<'a> {
        let this = *self;
        if let Ok(mut pause) = this.pause.lock() {
            *pause = Some(target.pause.clone());
        }
        let hello = Hello {
            protocol: PROTOCOL,
            pid: std::process::id(),
            host: HOST.into(),
            program: this.program,
            token: None,
            state: RunState::Idle,
            modules: module_infos(&target.programs, &this.sources),
        };
        let mut session = Session::new(
            None,
            target.programs,
            target.maps,
            this.sources,
            target.pause,
        );
        session.set_compiler(Box::new(Compiler {
            frame: target.compiler,
            modules: this.modules,
            on_edit: this.on_edit,
        }));
        match AttachPoint::open(hello, this.waker) {
            Ok((point, incoming)) => {
                session.adopt_from(incoming);
                this.installed.borrow_mut().point = Some(point);
            }
            Err(error) => this.installed.borrow_mut().error = Some(error),
        }
        if let Some((pump, interval)) = this.pump {
            session.set_pump(pump, interval);
        }
        this.installed.borrow_mut().tap = Some(session.output_tap());
        let session = Rc::new(RefCell::new(session));
        let idle = Rc::clone(&session);
        let reset = Rc::clone(&session);
        DebugInstall {
            host: Box::new(AgentHost(session)),
            idle: Box::new(move |vm: &mut Vm3<'a>| {
                // A pause or terminate request has nothing to stop while no VBA runs.
                let _ = idle.borrow_mut().attention(vm);
            }),
            // The VBE's Reset (DAP terminate): the session resets the project once the call has
            // returned, or after the idle handler, and keeps the agent.
            take_reset: Box::new(move || reset.borrow_mut().take_reset()),
        }
    }
}

impl DebugHost {
    /// Turn debugging on for `session`: install the agent, listen on a free loopback port with a
    /// fresh token and write the rendezvous file. The calling thread is the owner thread: it
    /// runs the project's VBA, stops there and must call [`Self::idle`] when woken.
    pub fn listen(session: DebugSession, options: Options) -> io::Result<Self> {
        let pause: Arc<Mutex<Option<DebugPauseHandle>>> = Arc::default();
        let waker: Waker = {
            let pause = Arc::clone(&pause);
            let wake = options.wake.clone();
            Arc::new(move || {
                // Running VBA looks at its next statement entry; an idle owner is woken.
                if let Ok(pause) = pause.lock()
                    && let Some(pause) = pause.as_ref()
                {
                    pause.request();
                }
                if let Some(wake) = &wake {
                    wake();
                }
            })
        };
        let sources = session
            .modules()
            .iter()
            .map(|module| ModuleSource {
                unit: 0,
                name: module.name.clone(),
                path: None,
                text: module.text.clone(),
            })
            .collect();
        let installed = Rc::new(RefCell::new(Installed::default()));
        session
            .attach(Box::new(Installer {
                program: options.program,
                sources,
                pause,
                waker,
                pump: options.pump,
                modules: session.modules().to_vec(),
                on_edit: options.on_edit,
                installed: Rc::clone(&installed),
            }))
            .map_err(io::Error::other)?;
        let installed = installed.take();
        let (Some(point), Some(tap)) = (installed.point, installed.tap) else {
            let _ = session.detach();
            return Err(installed
                .error
                .unwrap_or_else(|| io::Error::other("the session did not install the agent")));
        };
        Ok(Self {
            session,
            point,
            _tap: install_thread_output_tap(tap),
        })
    }

    /// The loopback address adapters connect to.
    pub fn local_addr(&self) -> std::net::SocketAddr {
        self.point.local_addr()
    }

    /// The rendezvous file an adapter reads to attach by process id.
    pub fn rendezvous(&self) -> &std::path::Path {
        self.point.path()
    }

    /// The owner thread's idle handler: the agent adopts an adapter that attached and answers
    /// what it sent. `false` while the project's VBA runs or is stopped (the agent answers
    /// there).
    pub fn idle(&self) -> bool {
        self.session.idle()
    }
}

impl Drop for DebugHost {
    fn drop(&mut self) {
        // The agent goes with its link (an attached adapter sees the connection close); the
        // attach point then removes the rendezvous file.
        let _ = self.session.detach();
    }
}
