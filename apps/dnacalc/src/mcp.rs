//! `dnacalc mcp`: a local server of the Model Context Protocol over standard input and output, which every agent
//! program can start (dc-uzzx8). It holds no workbook. What it is asked about one goes on to the door that the person
//! opened in DNA Calc's own window, the one opened last, and only the door answers it: what an agent may read and do
//! is decided there. With no door open the agent hears what to ask the person for.
use calc_platform_desktop::doors;
use calc_skin_host::{AgentMessage, AgentReply, agent_outside};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const USAGE: &str = "usage: dnacalc mcp
Run by an agent program, not by hand: it speaks the Model Context Protocol on standard input and output.
Claude Code:     claude mcp add dnacalc -- dnacalc mcp
Claude Desktop:  in its settings, Developer, Edit Config, with the whole path of this program:
  { \"mcpServers\": { \"dnacalc\": { \"command\": \"dnacalc\", \"args\": [\"mcp\"] } } }
Then open a workbook in DNA Calc and choose Connect your agent at the star in its title bar.";

const VERSION: &str = "io.modelcontextprotocol/protocolVersion";

struct Bridge<W> {
    doors: PathBuf,
    out: Mutex<W>,
    /// What the agent program said about itself when it began, for each door it comes to.
    hello: Mutex<Option<Value>>,
    /// The door that has heard it.
    met: Mutex<Option<String>>,
    /// The connections that wait for an answer, by the id of their request, to hang up on.
    waiting: Mutex<HashMap<String, TcpStream>>,
}

/// The headers that repeat parts of a message.
fn headers(message: &Value) -> Vec<(&'static str, String)> {
    let params = &message["params"];
    let Some(version) = params["_meta"][VERSION].as_str() else { return Vec::new() };
    let mut headers = vec![("MCP-Protocol-Version", coded(version)), ("Mcp-Method", coded(message["method"].as_str().unwrap_or_default()))];
    if let Some(name) = params["name"].as_str().or(params["uri"].as_str()) {
        headers.push(("Mcp-Name", coded(name)));
    }
    headers
}

/// A header's value, in base64 when it holds more than plain ASCII.
fn coded(value: &str) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if value.bytes().all(|byte| (b' '..=b'~').contains(&byte)) && !value.starts_with("=?") {
        value.to_owned()
    } else {
        format!("=?base64?{}?=", STANDARD.encode(value))
    }
}

/// What the protocol says without a workbook.
fn outside(message: &Value) -> Option<String> {
    let headers = headers(message);
    let sent = AgentMessage::new(message.to_string(), |name| {
        headers.iter().find(|(header, _)| header.eq_ignore_ascii_case(name)).map(|(_, value)| value.clone())
    });
    match agent_outside(&sent) {
        AgentReply::Answer(_, body) => Some(body),
        _ => None,
    }
}

impl<W: Write> Bridge<W> {
    fn say(&self, body: &str) {
        if let Ok(mut out) = self.out.lock() {
            let _ = writeln!(out, "{body}").and_then(|()| out.flush());
        }
    }

    /// Sends one message to this door. `None` when nobody is there, or the agent no longer wants the answer.
    fn send(&self, door: &str, message: &Value, waits: Option<&str>) -> Option<(u16, String)> {
        let stream = doors::knock(door)?;
        if let Some(id) = waits {
            self.waiting.lock().ok()?.insert(id.to_owned(), stream.try_clone().ok()?);
        }
        let answer = doors::send(stream, door, &headers(message), &message.to_string());
        if let Some(id) = waits {
            // Taken away already: the agent called the request off.
            self.waiting.lock().ok()?.remove(id)?;
        }
        answer
    }

    /// The door opened last that is still open. It has heard who comes.
    fn door(&self) -> Option<String> {
        let hello = self.hello.lock().ok()?.clone();
        let mut met = self.met.lock().ok()?;
        doors::open_at(&self.doors).into_iter().find(|door| {
            let known = met.as_ref() == Some(door);
            let begin = match &hello {
                Some(hello) if !known => hello.clone(),
                _ => json!({ "jsonrpc": "2.0", "id": 0, "method": "ping" }),
            };
            let open = self.send(door, &begin, None).is_some_and(|(status, _)| status == 200);
            if open {
                *met = Some(door.clone());
            } else {
                doors::withdraw(&self.doors, door);
            }
            open
        })
    }

    fn answer(&self, message: &Value) {
        let id = message["id"].to_string();
        let asks_workbook = message["method"] == "tools/call";
        let Some(door) = asks_workbook.then(|| self.door()).flatten() else {
            if message["method"] == "initialize" {
                if let Ok(mut hello) = self.hello.lock() {
                    *hello = Some(message.clone());
                }
                // A door that is open already shows at once who came.
                self.door();
            }
            if let Some(body) = outside(message) {
                self.say(&body);
            }
            return;
        };
        match self.send(&door, message, Some(&id)) {
            Some((404, body)) if body.is_empty() => if let Some(body) = outside(message) { self.say(&body) },
            Some((_, body)) if !body.is_empty() => self.say(&body),
            Some(_) => {}
            // Called off, and so without an answer, or DNA Calc was closed meanwhile.
            None => if doors::knock(&door).is_none() && let Some(body) = outside(message) { self.say(&body) },
        }
    }

    fn call_off(&self, id: &Value) {
        if let Some(stream) = self.waiting.lock().ok().and_then(|mut waiting| waiting.remove(&id.to_string())) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

/// Answers each line of `input` until it ends. Requests are answered side by side: one of them can wait for the person.
fn serve<W: Write + Send + 'static>(input: impl BufRead, out: W, doors: &Path) -> Result<(), String> {
    let bridge = Arc::new(Bridge {
        doors: doors.to_owned(), out: Mutex::new(out), hello: Mutex::default(), met: Mutex::default(), waiting: Mutex::default(),
    });
    for line in input.lines() {
        let line = line.map_err(|error| error.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            bridge.say(&json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "The line is not JSON" } }).to_string());
            continue;
        };
        if message["method"] == "notifications/cancelled" {
            bridge.call_off(&message["params"]["requestId"]);
        } else if message["method"] == "tools/call" {
            let bridge = bridge.clone();
            std::thread::spawn(move || bridge.answer(&message));
        } else {
            bridge.answer(&message);
        }
    }
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err(USAGE.into());
    }
    serve(std::io::stdin().lock(), std::io::stdout(), &doors::place())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_platform_desktop::loopback::{Asked, LoopbackDoor, Posted};
    use std::io::{BufReader, Read};
    use std::sync::mpsc;
    use std::time::Duration;

    struct Lines(mpsc::Sender<String>);
    impl Write for Lines {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.send(String::from_utf8_lossy(bytes).into_owned());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The pipe an agent program writes to.
    struct Pipe(mpsc::Receiver<String>, Vec<u8>);
    impl Read for Pipe {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            while self.1.is_empty() {
                let Ok(line) = self.0.recv() else { return Ok(0) };
                self.1 = line.into_bytes();
            }
            let count = into.len().min(self.1.len());
            into[..count].copy_from_slice(&self.1[..count]);
            self.1.drain(..count);
            Ok(count)
        }
    }

    /// Native-only: pipes, a file and real connections of this computer.
    #[test]
    fn dc_uzzx8__an_agent_program_reaches_the_door_that_was_opened_last() {
        let folder = std::env::temp_dir().join(format!("dnacalc-mcp-{}", std::process::id()));
        let file = folder.join("agent-doors");
        let (to, from) = mpsc::channel();
        let (said, heard) = mpsc::channel();
        let place = file.clone();
        let bridge = std::thread::spawn(move || serve(BufReader::new(Pipe(from, Vec::new())), Lines(said), &place));
        let tell = |message: Value| to.send(format!("{message}\n")).unwrap();
        let hear = || {
            let mut text = String::new();
            loop {
                text += &heard.recv_timeout(Duration::from_secs(20)).unwrap();
                if text.ends_with('\n') {
                    return serde_json::from_str::<Value>(&text).unwrap();
                }
            }
        };
        let look = |id: u32| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": "look_at_workbook", "arguments": {} } });
        // It starts and lists its tools while DNA Calc isn't there.
        tell(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "probe" } } }));
        assert_eq!(hear()["result"]["serverInfo"]["name"], "DNA Calc");
        tell(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        tell(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
        assert!(hear()["result"]["tools"].as_array().unwrap().len() > 5);
        tell(look(3));
        let none = hear();
        assert!(none["result"]["isError"] == true && none.to_string().contains("Connect your agent"), "{none}");

        // The person opens a door. The bridge says there who comes, and passes requests on.
        let (came, seen) = mpsc::channel();
        let door = LoopbackDoor::open(move |post, asked| {
            let message: Value = serde_json::from_str(&post.body).unwrap();
            let waits = message["params"]["name"] == "wait_for_message";
            if asked != Asked::Now || !waits {
                came.send((message["method"].as_str().unwrap().to_owned(), asked)).unwrap();
            }
            Ok(if waits { Posted::Later { seconds: 60 } } else {
                Posted::Answer(200, json!({ "jsonrpc": "2.0", "id": message["id"], "result": "from the door" }).to_string())
            })
        }).unwrap();
        doors::announce(&file, &format!("{}/agent/a", door.origin())).unwrap();
        doors::announce(&file, "http://127.0.0.1:1/agent/gone").unwrap();
        tell(look(4));
        assert_eq!(hear()["result"], "from the door");
        assert_eq!(seen.recv().unwrap().0, "initialize");
        assert_eq!(seen.recv().unwrap().0, "tools/call");
        assert_eq!(doors::open_at(&file).len(), 1, "the one that is gone was taken out");
        // A request that waits doesn't hold the others, and hangs up when it is called off.
        tell(json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "wait_for_message", "arguments": {} } }));
        tell(look(6));
        assert_eq!(hear()["id"], 6);
        std::thread::sleep(Duration::from_millis(300));
        tell(json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 5 } }));
        while seen.recv_timeout(Duration::from_secs(10)).unwrap().1 != Asked::Gone {}
        drop(to);
        bridge.join().unwrap().unwrap();
        assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn dc_uzzx8__what_a_message_says_is_repeated_in_its_headers() {
        let message = json!({ "method": "tools/call", "params": { "name": "zoë", "_meta": { VERSION: "2026-07-28" } } });
        assert_eq!(headers(&message), [("MCP-Protocol-Version", "2026-07-28".into()), ("Mcp-Method", "tools/call".into()), ("Mcp-Name", "=?base64?em/Dqw==?=".into())]);
        assert!(headers(&json!({ "method": "ping" })).is_empty());
    }
}
