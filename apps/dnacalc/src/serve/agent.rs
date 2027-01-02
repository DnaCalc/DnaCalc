//! The way in for a person's own agent (dc-uzzx8): each open door has an address of its own on this loopback
//! server, and takes the messages of the Model Context Protocol over HTTP there. The address is the capability. It
//! holds nothing of the page's own address, which can do everything, and it ends when the person closes the door.
use super::{Policy, ToOwner};
use calc_platform_desktop::loopback::{Asked, Posted, answer_post};
use calc_skin_host::{AgentMessage, AgentReply};
use std::net::TcpStream;
use std::{sync::mpsc, time::Duration};

pub(super) const PATH: &str = "/agent/";

/// How long one look at the owner's answer takes. Between two looks the agent's connection is seen to be there still.
const LOOK: Duration = Duration::from_millis(250);
/// How long an agent waits, in seconds, while a macro or a form of a page holds the owner.
const OWNER_HELD: u64 = 300;

pub(super) fn connection(stream: TcpStream, request: &httparse::Request<'_, '_>, complete: bool, policy: &Policy) -> Result<(), String> {
    let owner = policy.owner.lock().map_err(|_| "owner unavailable")?.clone();
    let mut waited: Option<mpsc::Receiver<AgentReply>> = None;
    answer_post(stream, request, complete, &policy.authority, |post, asked| {
        if asked == Asked::Gone {
            waited = None;
        }
        let answer = if let Some(answer) = waited.take() { answer } else {
        let message = (asked != Asked::Gone)
            .then(|| AgentMessage::new(post.body.clone(), |name| post.header(name).map(str::to_owned)));
        let (send, answer) = mpsc::channel();
        owner.send(ToOwner::Agent(format!("{}{}", policy.origin, post.path), message, asked == Asked::Last, send))
            .map_err(|_| "owner unavailable")?;
        answer
        };
        // Nobody reads the answer to one who has gone.
        if asked == Asked::Gone {
            return Ok(Posted::Accepted);
        }
        let reply = match answer.recv_timeout(LOOK) {
            Ok(reply) => reply,
            Err(mpsc::RecvTimeoutError::Timeout) if asked == Asked::Now => {
                waited = Some(answer);
                return Ok(Posted::Later { seconds: OWNER_HELD });
            }
            Err(_) => return Err("owner unavailable".into()),
        };
        Ok(match reply {
            AgentReply::Answer(status, body) => Posted::Answer(status, body),
            AgentReply::Accepted => Posted::Accepted,
            AgentReply::Later { seconds } => Posted::Later { seconds },
            AgentReply::Refused => Posted::Refused,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::{connection as serve, tests::runner, STACK};
    use super::*;
    use std::io::{Read, Write};
    use calc_skin::{AgentAccess, AgentChat, AgentDoor, AgentRules, Envelope, Message, Operation, Packet, WorkbookQuery, WorkbookReply, WorkbookRequest, decode};
    use tungstenite::client::IntoClientRequest;

    fn sent(at: std::net::SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(at).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    fn post(host: &str, path: &str, extra: &str, body: &str) -> String {
        format!("POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}\r\n{body}", body.len())
    }

    fn call(id: u32, name: &str, arguments: serde_json::Value) -> String {
        serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }).to_string()
    }

    /// Native-only: a real page socket and real agent connections on the loopback server.
    #[test]
    fn dc_uzzx8__an_agent_comes_in_by_the_doors_own_address_only() {
        let runner = runner();
        let (at, authority) = (runner.listener.local_addr().unwrap(), runner.policy.authority.clone());
        let mut request = format!("ws://{authority}{}socket", runner.policy.prefix).into_client_request().unwrap();
        request.headers_mut().insert("Origin", runner.policy.origin.parse().unwrap());
        let page_secret = runner.policy.prefix.trim_matches('/').to_owned();
        let (listener, policy) = (runner.listener.try_clone().unwrap(), runner.policy.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (stream, policy) = (stream.unwrap(), policy.clone());
                std::thread::Builder::new().stack_size(STACK).spawn(move || serve(stream, &policy)).unwrap();
            }
        });
        let (mut page, _) = tungstenite::client(request, TcpStream::connect(at).unwrap()).unwrap();
        let mut ask = |message: Message| {
            page.send(tungstenite::Message::Text(serde_json::to_string(&Envelope::new(5, message)).unwrap().into())).unwrap();
            loop {
                let tungstenite::Message::Text(text) = page.read().unwrap() else { continue };
                let Packet { envelope, .. } = decode(text.split('\u{1}').next().unwrap().as_bytes(), None).unwrap();
                if envelope.request == 5 {
                    return envelope.message;
                }
            }
        };
        ask(Envelope::hello(5).message);
        let budget = calc_skin::Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 65_536, millis: 1000 };
        let chat = |ask: &mut dyn FnMut(Message) -> Message| -> AgentChat {
            match ask(Message::WorkbookRequest(WorkbookRequest::Ask { query: WorkbookQuery::AgentChat, budget })) {
                Message::WorkbookReply(WorkbookReply::Answer(answer)) => serde_json::from_value(answer.body).unwrap(),
                other => panic!("{other:?}"),
            }
        };
        let run = |ask: &mut dyn FnMut(Message) -> Message, operation| {
            let reply = ask(Message::WorkbookRequest(WorkbookRequest::Run(operation)));
            assert!(matches!(reply, Message::WorkbookReply(_)), "{reply:?}");
        };
        assert_eq!(chat(&mut ask).door, AgentDoor::Closed);
        run(&mut ask, Operation::AdmitAgent { admit: true });
        // Until the person says more, it learns nothing of what is in the workbook.
        run(&mut ask, Operation::SetAgentRules { rules: AgentRules { access: AgentAccess::Workbook, calls: false } });
        let AgentDoor::Open { address } = chat(&mut ask).door else { panic!("the door is open") };
        let path = address.strip_prefix(&format!("http://{authority}")).unwrap().to_owned();
        assert!(path.starts_with(PATH) && path.len() == PATH.len() + 64 && !path.contains(&page_secret));

        let look = call(1, "look_at_workbook", serde_json::json!({}));
        let answer = sent(at, &post(&authority, &path, "", &look));
        assert!(answer.starts_with("HTTP/1.1 200") && answer.contains("Sheet1"), "{answer}");
        for (request, status) in [
            (post(&authority, &format!("{PATH}{page_secret}"), "", &look), "404"),
            (post("attacker.example", &path, "", &look), "403"),
            (post(&authority, &path, "Origin: https://attacker.example\r\n", &look), "403"),
            (post(&authority, &path, &format!("Origin: {}\r\n", runner.policy.origin), &look), "403"),
            (post(&authority, &path, "Sec-Fetch-Site: none\r\n", &look), "403"),
            (post(&authority, &path, "", &look).replace("application/json", "text/plain"), "400"),
            (format!("GET {path} HTTP/1.1\r\nHost: {authority}\r\n\r\n"), "405"),
        ] {
            let answer = sent(at, &request);
            assert!(answer.starts_with(&format!("HTTP/1.1 {status}")), "{status}: {answer}");
        }

        // The agent waits while the person goes on, and hears the person.
        let waits = post(&authority, &path, "", &call(2, "wait_for_message", serde_json::json!({ "seconds": 20 })));
        let agent = std::thread::spawn(move || sent(at, &waits));
        while !chat(&mut ask).listening {}
        run(&mut ask, Operation::Say { text: "Add up the costs".into() });
        assert!(agent.join().unwrap().contains("Add up the costs"));
        // One that hangs up is no longer listening, and misses nothing.
        let mut away = TcpStream::connect(at).unwrap();
        away.write_all(post(&authority, &path, "", &call(3, "wait_for_message", serde_json::json!({ "seconds": 20 }))).as_bytes()).unwrap();
        while !chat(&mut ask).listening {}
        drop(away);
        while chat(&mut ask).listening {}
        run(&mut ask, Operation::Say { text: "And the tax".into() });
        let news = sent(at, &post(&authority, &path, "", &call(4, "wait_for_message", serde_json::json!({}))));
        assert!(news.contains("And the tax") && !news.contains("Add up"), "{news}");

        run(&mut ask, Operation::AdmitAgent { admit: false });
        assert!(sent(at, &post(&authority, &path, "", &look)).starts_with("HTTP/1.1 404"));
    }
}
