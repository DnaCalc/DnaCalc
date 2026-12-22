//! dc-3uddm, dc-6jmhe: a macro run from a page waits at its prompts under an attached debugger too. The IDE steps
//! over `MsgBox`, the page answers, the step stops on the next line, and Continue goes on to the next prompt.
//! Each statement runs once.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use calc_host::automation::HostRuntime;
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::{
    Envelope, MacroPolicy, MacroSecurity, Message, Operation, Origin, Packet, Prompt, PromptValue, SurfaceAnswer,
    SurfaceBody, SurfaceMessage, SurfaceRequest, ViewId, WorkbookReply, WorkbookRequest, WritePolicy,
};
use calc_skin_host::{Connection, MacroCarrier, SkinHost};
use calc_vba_debug::{DebugHost, Options};
use serde_json::{Value, json};

use crate::recalculation::{LOCAL, ONE_HOST, ide::attached, vba_project};

const SOURCE: &str = "Public Sub Ask()
 Range(\"A1\").Value2 = Range(\"A1\").Value2 + 1
 Range(\"B1\").Value2 = MsgBox(\"Go on?\", 4, \"First\")
 Range(\"A2\").Value2 = Range(\"A2\").Value2 + 1
 Range(\"B2\").Value2 = Application.InputBox(\"How many?\", Type:=1)
 Range(\"A3\").Value2 = Range(\"A3\").Value2 + 1
End Sub
";

const WAITS: &str = "Public Sub Ask()
 Range(\"A1\").Value2 = Range(\"A1\").Value2 + 1
 Stop
 Application.Wait Now() + TimeValue(\"0:00:02\")
 Range(\"A2\").Value2 = Range(\"A2\").Value2 + 1
 Range(\"A3\").Value2 = Range(\"A3\").Value2 + 1
End Sub
";

/// Attach with a breakpoint at `line`, give a command at each stop, and tell the lines the IDE stopped on.
fn ide(line: u32, commands: &[&str], ready: Sender<()>) -> Vec<Value> {
    let mut client = attached("Module1", line);
    ready.send(()).unwrap();
    let mut lines = Vec::new();
    for &command in commands {
        client.event("stopped");
        let stack = client.request("stackTrace", json!({"threadId": 1}));
        lines.push(stack["stackFrames"][0]["line"].clone());
        client.request(command, json!({"threadId": 1}));
    }
    client.request("disconnect", json!({}));
    lines
}

struct Page {
    connection: Connection,
    next: Cell<u64>,
}

impl Page {
    fn send(&self, request: WorkbookRequest) -> Option<Message> {
        let number = self.next.replace(self.next.get() + 1);
        let packet = Packet { envelope: Envelope::new(number, Message::WorkbookRequest(request)), bytes: None };
        self.connection.handle_later(packet).map(|reply| reply.envelope.message)
    }
    fn messages(&self) -> Vec<Message> {
        self.connection.next_packets().unwrap().into_iter().map(|packet| packet.envelope.message).collect()
    }
    fn prompt(&self) -> SurfaceRequest {
        let messages = self.messages();
        let prompt = messages.iter().find_map(|message| match message {
            Message::Surface(SurfaceMessage::Open(request)) => Some(request.clone()),
            _ => None,
        });
        prompt.unwrap_or_else(|| panic!("no prompt in {messages:?}"))
    }
    fn answer(&self, prompt: &SurfaceRequest, answer: SurfaceAnswer) {
        let SurfaceRequest { id, incarnation, revision, .. } = *prompt;
        let reply = self.send(WorkbookRequest::AnswerSurface { id, incarnation, revision, answer });
        assert_eq!(reply, Some(Message::WorkbookReply(WorkbookReply::Accepted)));
    }
}

/// Run `source`'s macro `Ask` from a page with an IDE attached that has a breakpoint at the first line holding `at` and
/// gives `commands` at its stops. `act` is the page while the macro waits. The lines the IDE stopped on, counted from the
/// breakpoint's, and the values of A1, A2, A3, B1 and B2.
fn debugged(source: &str, at: &str, commands: &'static [&'static str], act: impl FnOnce(&Page, &SkinHost, &DebugHost)) -> (Vec<i64>, [Option<f64>; 5]) {
    let _one = ONE_HOST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[("Module1", source), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")],
    );
    let bytes = vba_project::minimal_control(&bytes);
    let source = Arc::new(MemorySource::new(bytes));
    let session =
        HostSession::open_named(source, &OpenPolicy::default(), HostOptions::default(), "Ask.xlsm").unwrap();
    let runtime = HostRuntime::new();
    runtime.set_scheduled_macro_clock(calc_host_vba::files::native_vba_clock());
    let session = Rc::new(RefCell::new(session));
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime, issued, false, HostProfile::new(HostKind::local())).unwrap();
    let policy = MacroPolicy::stored(MacroSecurity::Unguarded);
    host.start_file_macros(MacroCarrier::Desktop, policy, calc_host_vba::FileOrigin::Local).unwrap();
    let connection = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    connection.welcome().unwrap();
    let page = Page { connection, next: Cell::new(1) };

    let debugged = host.begin_vba_debugging().unwrap();
    let text = debugged.modules().iter().find(|module| module.name == "Module1").unwrap().text.clone();
    let line = text.lines().position(|line| line.contains(at)).unwrap() as u32 + 1;
    let (wake, woken) = mpsc::channel();
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = wake.send(());
    });
    let agent = DebugHost::listen(debugged, Options { wake: Some(wake), ..Options::default() }).unwrap();
    let (ready, configured) = mpsc::channel();
    let ide = std::thread::spawn(move || ide(line, commands, ready));
    let deadline = Instant::now() + Duration::from_secs(60);
    let serve = || {
        assert!(Instant::now() < deadline, "the adapter did not finish");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            agent.idle();
        }
    };
    while configured.try_recv().is_err() {
        serve();
    }

    let review = page.send(WorkbookRequest::ReviewMacro { procedure: Some("Module1.Ask".into()) });
    let Some(Message::WorkbookReply(WorkbookReply::MacroReview(review))) = review else { panic!("{review:?}") };
    let run = page.send(WorkbookRequest::Run(Operation::RunMacro { approval: review.approval.unwrap() }));
    assert_eq!(run, None, "the run waits");
    // The owner's loop turns while the macro waits: the agent has nothing to do there.
    agent.idle();
    act(&page, &host, &agent);
    let runs: Vec<_> = page.messages().into_iter()
        .filter_map(|message| match message {
            Message::WorkbookReply(WorkbookReply::MacroRun(run)) => Some(run.error),
            _ => None,
        })
        .collect();
    assert_eq!(runs, [None]);
    while !ide.is_finished() {
        serve();
    }
    let stops = ide.join().unwrap().iter().map(|stop| stop.as_i64().unwrap() - i64::from(line)).collect();
    let value = |row, column| {
        let held = session.borrow();
        let at = calc_host::value::CellKey::new(held.host().sheets()[0].id(), row, column).unwrap();
        let shown = calc_host::project(held.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
        match shown.cells()[0].value() {
            calc_host::ProjectedValue::Literal(value) => value.as_number(),
            calc_host::ProjectedValue::Empty => None,
            other => panic!("{at:?}: {other:?}"),
        }
    };
    let values = [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2)].map(|(row, column)| value(row, column));
    assert!(host.open_surfaces().is_empty());
    drop(agent);
    host.end_vba_debugging().unwrap();
    (stops, values)
}

/// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous file in the temp folder.
#[test]
fn a_macro_waits_at_its_prompts_while_the_ide_steps_and_continues() {
    let (stops, values) = debugged(SOURCE, "MsgBox", &["next", "continue"], |page, _, _| {
        let first = page.prompt();
        assert!(matches!(&first.body, SurfaceBody::Prompt(Prompt::MsgBox { title: Some(title), .. }) if title == "First"));
        page.answer(&first, SurfaceAnswer::Button(6));
        let second = page.prompt();
        assert!(matches!(&second.body, SurfaceBody::Prompt(Prompt::ApplicationInput { type_mask: 1, .. })));
        page.answer(&second, SurfaceAnswer::Value(PromptValue::Entry("12".into())));
    });
    assert_eq!(stops, [0, 1]);
    assert_eq!(values, [1.0, 1.0, 1.0, 6.0, 12.0].map(Some));
}

/// dc-hgdyh: after `Stop`, the IDE steps over `Application.Wait`. The step stops on the next line once the time has come,
/// and the loop turns meanwhile. Native-only: as above.
#[test]
fn a_macro_stopped_at_stop_steps_over_a_wait() {
    let (stops, values) = debugged(WAITS, "Application.Wait", &["continue", "next", "continue"], |_, host, agent| {
        let began = Instant::now();
        while !host.advance_model_clock(Duration::from_millis(20)) {
            assert!(began.elapsed() < Duration::from_secs(30), "the wait did not end");
            agent.idle();
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    assert_eq!(stops, [-1, 0, 1]);
    assert_eq!(values, [Some(1.0), Some(1.0), Some(1.0), None, None]);
}
