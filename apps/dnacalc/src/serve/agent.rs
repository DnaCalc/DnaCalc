//! The way in for a person's own agent (dc-uzzx8): each open door has an address of its own on this loopback
//! server, and takes the messages of the Model Context Protocol over HTTP there. The address is the capability. It
//! holds nothing of the page's own address, which can do everything, and it ends when the person closes the door.
use super::{Policy, ToOwner};
use calc_skin_host::{AgentMessage, AgentReply};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub(super) const PATH: &str = "/agent/";
/// The longest message: a proposal of five hundred changes is far below it.
const MAX_BODY: usize = 1024 * 1024;
/// How often a message that waits for the person asks again.
const AGAIN: Duration = Duration::from_millis(100);

pub(super) fn connection(
    mut stream: TcpStream, request: &httparse::Request<'_, '_>, complete: bool, path: &str, policy: &Policy,
) -> Result<(), String> {
    let all = |name: &str| {
        request.headers.iter().filter(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| std::str::from_utf8(header.value).unwrap_or("\0")).collect::<Vec<_>>()
    };
    let one = |name: &str| match all(name).as_slice() { [value] => Some((*value).to_owned()), _ => None };
    let length = one("content-length").and_then(|length| length.parse::<usize>().ok());
    let refuse = |stream: &mut TcpStream, status: &str| {
        // What was sent is read first: a connection closed on unread bytes loses the answer.
        let _ = std::io::copy(&mut Read::by_ref(stream).take(length.unwrap_or(0).min(MAX_BODY) as u64), &mut std::io::sink());
        reply(stream, status, "")
    };
    // A page in a browser always says where it comes from. No page has business here.
    if !complete || one("host").as_deref() != Some(policy.authority.as_str()) || !all("origin").is_empty() || !all("sec-fetch-site").is_empty() {
        return refuse(&mut stream, "403 Forbidden");
    }
    if request.method != Some("POST") {
        return refuse(&mut stream, "405 Method Not Allowed");
    }
    let json = one("content-type").is_some_and(|kind| kind.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("application/json"));
    let Some(length) = length.filter(|_| json && all("transfer-encoding").is_empty()) else {
        return refuse(&mut stream, "400 Bad Request");
    };
    if length > MAX_BODY {
        return reply(&mut stream, "413 Content Too Large", "");
    }
    if one("expect").is_some_and(|expect| expect.eq_ignore_ascii_case("100-continue")) {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|error| error.to_string())?;
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).map_err(|_| "incomplete agent message")?;
    let Ok(body) = String::from_utf8(body) else { return reply(&mut stream, "400 Bad Request", "") };
    let message = AgentMessage { body, version: one("mcp-protocol-version"), method: one("mcp-method"), name: one("mcp-name") };

    let address = format!("{}{path}", policy.origin);
    let owner = policy.owner.lock().map_err(|_| "owner unavailable")?.clone();
    let ask = |message: Option<AgentMessage>, last| {
        let (send, answer) = mpsc::channel();
        owner.send(ToOwner::Agent(address.clone(), message, last, send)).map_err(|_| "owner unavailable")?;
        answer.recv().map_err(|_| "owner unavailable")
    };
    let arrived = Instant::now();
    let mut last = false;
    loop {
        match ask(Some(message.clone()), last)? {
            AgentReply::Answer(status, body) => {
                let status = match status { 200 => "200 OK", 404 => "404 Not Found", _ => "400 Bad Request" };
                return reply(&mut stream, status, &body);
            }
            AgentReply::Accepted => return reply(&mut stream, "202 Accepted", ""),
            AgentReply::Refused => return reply(&mut stream, "404 Not Found", ""),
            AgentReply::Later { seconds } => {
                if gone(&stream) {
                    ask(None, true)?;
                    return Ok(());
                }
                last = arrived.elapsed() >= Duration::from_secs(seconds);
                std::thread::sleep(AGAIN);
            }
        }
    }
}

/// Whether the agent hung up. What the person says next is then kept for its next question.
fn gone(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let gone = match stream.peek(&mut [0]) {
        Ok(count) => count == 0,
        Err(error) => error.kind() != std::io::ErrorKind::WouldBlock,
    };
    stream.set_nonblocking(false).is_err() || gone
}

fn reply(stream: &mut TcpStream, status: &str, body: &str) -> Result<(), String> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\r\n{body}",
        body.len()
    ).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::{connection as serve, tests::runner, STACK};
    use super::*;
    use calc_skin::{AgentChat, AgentDoor, Envelope, Message, Operation, Packet, WorkbookQuery, WorkbookReply, WorkbookRequest, decode};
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
