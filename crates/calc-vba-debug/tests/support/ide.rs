//! The IDE's side of a debug adapter (`calcvba_dap::serve`, what `calcvba-cli dap` runs for DNA
//! Kode) on threads of the test's own process, speaking DAP to it over pipes. Shared by the tests
//! that debug DNA Calc's VBA through the real adapter (calc-vba-debug's, dna-calc-desktop's).
use std::io::{BufReader, PipeWriter};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use calcvba_dap::framing::{read_dap, write_dap};
use serde_json::{Value, json};

/// The IDE's side of an adapter running on a thread of this process.
pub struct Client {
    input: PipeWriter,
    messages: Receiver<Value>,
    seq: i64,
    pub events: Vec<Value>,
}

impl Client {
    pub fn start() -> Self {
        let (adapter_in, input) = std::io::pipe().unwrap();
        let (output, adapter_out) = std::io::pipe().unwrap();
        std::thread::spawn(move || {
            let config = calcvba_dap::AdapterConfig {
                host: "calcvba-cli".into(),
                host_args: vec!["debug".into()],
            };
            let _ = calcvba_dap::serve(adapter_in, adapter_out, config);
        });
        let (tx, messages) = mpsc::channel();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Ok(Some(message)) = read_dap(&mut output) {
                if tx.send(message).is_err() {
                    return;
                }
            }
        });
        Self {
            input,
            messages,
            seq: 0,
            events: Vec::new(),
        }
    }

    pub fn next(&mut self) -> Value {
        self.messages
            .recv_timeout(Duration::from_secs(60))
            .expect("a message from the adapter")
    }

    /// The whole response to `command`, whether it succeeded or not.
    pub fn respond(&mut self, command: &str, arguments: Value) -> Value {
        self.seq += 1;
        let seq = self.seq;
        write_dap(
            &mut self.input,
            &json!({"seq": seq, "type": "request", "command": command, "arguments": arguments}),
        )
        .unwrap();
        loop {
            let message = self.next();
            if message["type"] == "response" && message["request_seq"] == seq {
                return message;
            }
            self.events.push(message);
        }
    }

    pub fn request(&mut self, command: &str, arguments: Value) -> Value {
        let message = self.respond(command, arguments);
        assert_eq!(message["success"], true, "{command}: {message}");
        message["body"].clone()
    }

    pub fn event(&mut self, name: &str) -> Value {
        if let Some(index) = self.events.iter().position(|e| e["event"] == name) {
            return self.events.remove(index)["body"].clone();
        }
        loop {
            let message = self.next();
            if message["type"] == "event" && message["event"] == name {
                return message["body"].clone();
            }
            self.events.push(message);
        }
    }
}

/// Attach by process id and set a breakpoint at `line` of `module`.
pub fn attached(module: &str, line: u32) -> Client {
    attached_to(&json!({"name": module}), line)
}

/// As [`attached`], for a module the IDE names by `source` (a file: its `path`).
pub fn attached_to(source: &Value, line: u32) -> Client {
    let mut client = Client::start();
    client.request(
        "initialize",
        json!({"adapterID": "calcvba", "linesStartAt1": true}),
    );
    client.request("attach", json!({"processId": std::process::id()}));
    client.event("initialized");
    let breakpoints = client.request(
        "setBreakpoints",
        json!({"source": source, "breakpoints": [{"line": line}]}),
    );
    assert_eq!(
        breakpoints["breakpoints"][0]["verified"], true,
        "{breakpoints}"
    );
    client.request("configurationDone", json!({}));
    client
}
