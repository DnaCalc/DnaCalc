//! The way in for a person's own agent (dc-h4a7g): the app has no server, so it listens on the loopback address
//! only while the person has a door open for the workbook on show. The door, its address and what an agent may do
//! are `calc_skin_host`'s, as with `dnacalc serve`. Compiled and tested on Linux too, like the carrier that serves it.
#![cfg_attr(not(windows), allow(dead_code))]

use calc_platform_desktop::doors;
use calc_platform_desktop::loopback::{Asked, LoopbackDoor, Posted, secret};
use calc_skin_host::{AgentMessage, AgentReply, WireSession};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;

const PATH: &str = "/agent/";

/// One message for the door with this path. `None` says that the agent hung up.
struct Knock {
    path: String,
    message: Option<AgentMessage>,
    last: bool,
    reply: mpsc::Sender<AgentReply>,
}

/// What listens for the open door, and what came to it. The workbook answers on its own thread, in
/// [`AgentDoors::serve`].
struct Open {
    address: String,
    /// Dropped to stop listening.
    listener: LoopbackDoor,
    knocks: mpsc::Receiver<Knock>,
}

#[derive(Default)]
pub(crate) struct AgentDoors(Rc<RefCell<Option<Open>>>);

impl AgentDoors {
    /// Lets the person open a door to this workbook.
    pub(crate) fn offer(&self, session: &WireSession) {
        let place = self.0.clone();
        session.host().offer_agent_door(Rc::new(move || {
            let (send, knocks) = mpsc::channel();
            let listener = LoopbackDoor::open(move |post, asked| knock(&send, post, asked))?;
            let address = format!("{}{PATH}{}", listener.origin(), secret()?);
            // So that `dnacalc mcp` finds it. Without that the person can still give the address to their agent.
            let _ = doors::announce(&doors::place(), &address);
            *place.borrow_mut() = Some(Open { address: address.clone(), listener, knocks });
            Ok(address)
        }));
    }

    /// Answers what came since, and stops listening once the door is shut.
    pub(crate) fn serve(&self, primary: Option<&WireSession>) {
        let mut place = self.0.borrow_mut();
        let Some(open) = place.as_ref() else { return };
        let Some(host) = primary.map(WireSession::host).filter(|host| host.agent_door().as_ref() == Some(&open.address)) else {
            doors::withdraw(&doors::place(), &open.address);
            // Whoever still waits for an answer gets none.
            *place = None;
            return;
        };
        for Knock { path, message, last, reply } in open.knocks.try_iter() {
            let answer = if open.address != format!("{}{path}", open.listener.origin()) {
                AgentReply::Refused
            } else if let Some(message) = message {
                host.agent_message(&message, last)
            } else {
                host.agent_left();
                AgentReply::Accepted
            };
            let _ = reply.send(answer);
        }
    }
}

fn knock(send: &mpsc::Sender<Knock>, post: &calc_platform_desktop::loopback::Post, asked: Asked) -> Result<Posted, String> {
    let (reply, answer) = mpsc::channel();
    let message = (asked != Asked::Gone)
        .then(|| AgentMessage::new(post.body.clone(), |name| post.header(name).map(str::to_owned)));
    let knock = Knock { path: post.path.clone(), message, last: asked == Asked::Last, reply };
    // A door shut meanwhile is no door.
    if send.send(knock).is_err() {
        return Ok(Posted::Refused);
    }
    Ok(match answer.recv() {
        Ok(AgentReply::Answer(status, body)) => Posted::Answer(status, body),
        Ok(AgentReply::Accepted) => Posted::Accepted,
        Ok(AgentReply::Later { seconds }) => Posted::Later { seconds },
        Ok(AgentReply::Refused) | Err(_) => Posted::Refused,
    })
}

#[cfg(test)]
mod tests {
    use crate::carrier::{SkinCarrier, regional_options};
    use calc_skin::{AgentAccess, AgentChat, AgentDoor, AgentRules, Envelope, Message, Operation, WorkbookQuery, WorkbookReply, WorkbookRequest, decode};
    use calc_skin_host::WireSession;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    fn ask(carrier: &mut SkinCarrier, request: WorkbookRequest) -> Message {
        let request = serde_json::to_string(&Envelope::new(5, Message::WorkbookRequest(request))).unwrap();
        carrier.handle_message(0, &request, None).unwrap().into_iter()
            .map(|(control, bytes)| decode(control.as_bytes(), bytes).unwrap().envelope)
            .find(|envelope| envelope.request == 5).unwrap().message
    }

    fn chat(carrier: &mut SkinCarrier) -> AgentChat {
        let budget = calc_skin::Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 65_536, millis: 1000 };
        match ask(carrier, WorkbookRequest::Ask { query: WorkbookQuery::AgentChat, budget }) {
            Message::WorkbookReply(WorkbookReply::Answer(answer)) => serde_json::from_value(answer.body).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn run(carrier: &mut SkinCarrier, operation: Operation) {
        let reply = ask(carrier, WorkbookRequest::Run(operation));
        assert!(matches!(reply, Message::WorkbookReply(_)), "{reply:?}");
    }

    /// The host and the path of the open door.
    fn door(carrier: &mut SkinCarrier) -> (String, String) {
        let AgentDoor::Open { address } = chat(carrier).door else { panic!("the door is open") };
        let (host, path) = address.strip_prefix("http://127.0.0.1:").unwrap().split_once('/').unwrap();
        (format!("127.0.0.1:{host}"), format!("/{path}"))
    }

    fn call(host: &str, path: &str, name: &str, arguments: serde_json::Value) -> String {
        let body = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } }).to_string();
        format!("POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    }

    /// Sends from another thread while this one ticks, as the window's timer does.
    fn sent(carrier: &SkinCarrier, host: &str, request: String) -> String {
        let host = host.to_owned();
        let agent = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(host).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        });
        while !agent.is_finished() {
            tick(carrier);
        }
        agent.join().unwrap()
    }

    fn tick(carrier: &SkinCarrier) {
        carrier.tick(Duration::ZERO, Duration::from_millis(6));
        std::thread::sleep(Duration::from_millis(2));
    }

    fn nothing_listens(host: &str) -> bool {
        (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            TcpStream::connect(host).is_err()
        })
    }

    /// Native-only: real connections to the app's carrier, which a timer drives.
    #[test]
    fn dc_h4a7g__the_app_listens_for_an_agent_only_while_the_person_has_the_door_open() {
        let mut carrier = SkinCarrier::new();
        carrier.set_primary(WireSession::open_blank(regional_options()).unwrap());
        carrier.handle_message(0, &serde_json::to_string(&Envelope::hello(1)).unwrap(), None).unwrap();
        assert_eq!(chat(&mut carrier).door, AgentDoor::Closed);

        run(&mut carrier, Operation::AdmitAgent { admit: true });
        run(&mut carrier, Operation::SetAgentRules { rules: AgentRules { access: AgentAccess::Workbook, calls: false } });
        let (host, path) = door(&mut carrier);
        assert!(path.starts_with(super::PATH) && path.len() == super::PATH.len() + 64);
        let look = sent(&carrier, &host, call(&host, &path, "look_at_workbook", serde_json::json!({})));
        assert!(look.starts_with("HTTP/1.1 200") && look.contains("Sheet1"), "{look}");
        let wrong = sent(&carrier, &host, call(&host, "/agent/0", "look_at_workbook", serde_json::json!({})));
        assert!(wrong.starts_with("HTTP/1.1 404"), "{wrong}");

        // A proposal waits for the person.
        let offer = serde_json::json!({ "why": "A cost", "changes": [{ "range": "A1", "enter": "100" }] });
        let offered = sent(&carrier, &host, call(&host, &path, "propose_changes", offer));
        assert!(offered.starts_with("HTTP/1.1 200"), "{offered}");
        assert!(chat(&mut carrier).lines.iter().any(|line| line.proposal.is_some()), "{offered}");
        let cells = sent(&carrier, &host, call(&host, &path, "read_cells", serde_json::json!({ "range": "A1" })));
        assert!(cells.starts_with("HTTP/1.1 200") && !cells.contains("100"), "{cells}");

        // The agent waits, the page goes on, and the agent hears the person.
        let request = call(&host, &path, "wait_for_message", serde_json::json!({ "seconds": 20 }));
        let at = host.clone();
        let agent = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(at).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        });
        while !chat(&mut carrier).listening {
            tick(&carrier);
        }
        run(&mut carrier, Operation::Say { text: "Add up the costs".into() });
        while !agent.is_finished() {
            tick(&carrier);
        }
        assert!(agent.join().unwrap().contains("Add up the costs"));

        run(&mut carrier, Operation::AdmitAgent { admit: false });
        tick(&carrier);
        assert!(nothing_listens(&host));

        // Another door has another address, and a new workbook shuts it.
        run(&mut carrier, Operation::AdmitAgent { admit: true });
        let (next, other) = door(&mut carrier);
        assert_ne!(path, other);
        carrier.set_primary(WireSession::open_blank(regional_options()).unwrap());
        tick(&carrier);
        assert!(nothing_listens(&next));
    }
}
