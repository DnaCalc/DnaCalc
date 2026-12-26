//! Blocking client of the touchstone/1 answer broker (see `tools/excel-service/touchstone/protocol.py`).
//!
//! Questions are typed function calls; the broker answers them from its pool of Excel engines.  This
//! crate speaks the same length-prefixed JSON frames as the Python client over std sockets: the Linux
//! relay's unix socket (`~/.excel-service/excel.sock`) or the Windows broker's local TCP endpoint
//! (`endpoint.json`: port and token).  No async runtime: one reader thread per connection routes the
//! answer frames to the request that asked.
//!
//! ```no_run
//! use touchstone_client::{Arg, Client};
//! let client = Client::connect()?;
//! let reply = client.ask("ERF.PRECISE", vec![vec![Arg::number_bits(0x3e47bc15e9263272)]])?;
//! println!("{:?} on Excel build {:?}", reply.rows[0], reply.env_id);
//! # Ok::<(), touchstone_client::Error>(())
//! ```
//!
//! Native only: it refuses to compile for wasm32. After a connection drop the client resends
//! unfinished requests with their original IDs and piece numbers. A running broker can replay
//! those pieces from its answer cache. A broker restart loses that cache and can recalculate them.

#[cfg(target_arch = "wasm32")]
compile_error!("touchstone-client is native-only and must not be built for wasm32");

use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::net::UnixStream;

pub const VERSION: &str = "touchstone/1";
const FRAME_BUDGET: usize = 40 * 1024;
const MAX_SPILL_GROUP_CALLS: usize = 1000;
const MAX_FRAME: usize = 64 * 1024 * 1024;
const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);
const RECONNECT_WINDOW: Duration = Duration::from_secs(90);

/// One typed cell inside a rectangular worksheet range (`rRxC`).
#[derive(Clone, Debug, PartialEq)]
pub enum RangeCell {
    Number(u64),
    Text(String),
    Boolean(bool),
    Error(String),
    Blank,
}

impl RangeCell {
    fn to_wire_json(&self) -> Value {
        match self {
            RangeCell::Number(bits) => json!({"type": "number", "bits": format!("{bits:016x}")}),
            RangeCell::Text(s) => json!({"type": "text", "value": s}),
            RangeCell::Boolean(b) => json!({"type": "boolean", "value": b}),
            RangeCell::Error(code) => json!({"type": "error", "code": code}),
            RangeCell::Blank => json!({"type": "blank"}),
        }
    }
}

/// One typed argument of a call.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    /// The binary64 bits of a number.
    Number(u64),
    /// Text through a worksheet cell.
    Text(String),
    /// Text as a formula literal.
    TextLiteral(String),
    Boolean(bool),
    /// A logical as a formula literal (`TRUE`, `FALSE`).
    BooleanLiteral(bool),
    /// A worksheet error such as `#N/A`.
    Error(String),
    Blank,
    /// A numeric array (row-major bits) of `rows` x `cols`, for the regression and ETS functions.
    Array {
        rows: usize,
        cols: usize,
        bits: Vec<u64>,
    },
    /// A real rectangular worksheet range (`rRxC`, row-major typed cells) placed on sheet `Q`.
    Range {
        rows: usize,
        cols: usize,
        cells: Vec<RangeCell>,
    },
    /// An array expression (`mRxC`): the same typed cells, written to cells and gathered by
    /// `CHOOSE({1,2;...},...)` in the formula rather than passed as a reference.
    ArrayExpr {
        rows: usize,
        cols: usize,
        cells: Vec<RangeCell>,
    },
    /// A sheet case (`L`, function `_CASE`; PROTOCOL.md): a small workbook laid out once per batch
    /// and the probe formulas asked in it, `{"sheets": [...], "names": {...}, "probes": [...]}`.
    SheetCase(Value),
}

/// The answer to one probe of a sheet case.
#[derive(Clone, Debug, PartialEq)]
pub enum ProbeAnswer {
    /// The probe cell's value, and the whole spill range when the probe spilled.
    Value {
        value: Answer,
        spill: Option<Answer>,
    },
    /// Excel refused the probe formula (Formula2 raised), with the worker's message.
    Refused(String),
}

impl Arg {
    pub fn number(value: f64) -> Arg {
        Arg::Number(value.to_bits())
    }
    pub fn number_bits(bits: u64) -> Arg {
        Arg::Number(bits)
    }
    fn token(&self) -> String {
        match self {
            Arg::Number(_) => "n".into(),
            Arg::Text(_) => "s".into(),
            Arg::TextLiteral(_) => "S".into(),
            Arg::Boolean(_) => "b".into(),
            Arg::BooleanLiteral(_) => "B".into(),
            Arg::Error(_) => "e".into(),
            Arg::Blank => "z".into(),
            Arg::Array { rows, cols, .. } => format!("a{rows}x{cols}"),
            Arg::Range { rows, cols, .. } => format!("r{rows}x{cols}"),
            Arg::ArrayExpr { rows, cols, .. } => format!("m{rows}x{cols}"),
            Arg::SheetCase(_) => "L".into(),
        }
    }
    fn push_values(&self, out: &mut Vec<Value>) {
        match self {
            Arg::Number(bits) => out.push(Value::String(format!("{bits:016x}"))),
            Arg::Text(s) | Arg::TextLiteral(s) => out.push(Value::String(s.clone())),
            Arg::Boolean(b) | Arg::BooleanLiteral(b) => out.push(Value::Bool(*b)),
            Arg::Error(code) => out.push(Value::String(code.clone())),
            Arg::Blank => out.push(Value::Null),
            Arg::Array { bits, .. } => {
                out.extend(bits.iter().map(|b| Value::String(format!("{b:016x}"))))
            }
            Arg::Range { cells, .. } | Arg::ArrayExpr { cells, .. } => {
                out.extend(cells.iter().map(RangeCell::to_wire_json));
            }
            Arg::SheetCase(case) => out.push(case.clone()),
        }
    }
    fn width(&self) -> usize {
        match self {
            Arg::Array { rows, cols, .. }
            | Arg::Range { rows, cols, .. }
            | Arg::ArrayExpr { rows, cols, .. } => rows * cols,
            _ => 1,
        }
    }
    /// Whether it holds as many values as its rows and columns say.
    fn is_whole(&self) -> bool {
        match self {
            Arg::Array { rows, cols, bits } => rows.checked_mul(*cols) == Some(bits.len()),
            Arg::Range { rows, cols, cells } | Arg::ArrayExpr { rows, cols, cells } => {
                rows.checked_mul(*cols) == Some(cells.len())
            }
            _ => true,
        }
    }
}

/// One typed answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Number(u64),
    Text(String),
    Boolean(bool),
    Error(String),
    Blank,
    /// A rectangular matrix of typed cells (array input echo or spilled array answer).
    Array {
        rows: usize,
        cols: usize,
        cells: Vec<Answer>,
    },
    /// Excel crashed on this call when run alone; recorded, never retried.
    Crashed {
        detail: String,
    },
    /// Excel changed this input on entry, so its reading is not of the input asked for.
    Unread {
        reason: String,
    },
    /// A sheet case's probes, in the order asked (`c`).
    Case(Vec<ProbeAnswer>),
}

impl Answer {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Answer::Number(bits) => Some(f64::from_bits(*bits)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Priority {
    Interactive,
    Bulk,
    Sweep,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Order {
    #[default]
    Any,
    Serial,
}

/// A question: one function over many calls.
#[derive(Debug)]
pub struct Request {
    pub function: String,
    pub rows: Vec<Vec<Arg>>,
    /// `(row, column)` of the one output of a regression function.
    pub result_index: Option<(u32, u32)>,
    pub priority: Option<Priority>,
    pub order: Order,
    pub echo_inputs: bool,
    /// Ask for full spill results at isolated worksheet anchors.
    pub spill: bool,
}

impl Request {
    pub fn new(function: &str, rows: Vec<Vec<Arg>>) -> Request {
        Request {
            function: function.to_string(),
            rows,
            result_index: None,
            priority: None,
            order: Order::Any,
            echo_inputs: false,
            spill: false,
        }
    }
}

/// Provenance carried by one answer frame.
#[derive(Debug)]
pub struct AnswerPiece {
    pub sequence: Option<u64>,
    pub worker: Option<String>,
    pub batch: Option<u64>,
    pub env_id: Option<String>,
    pub order: Option<Order>,
    pub calls: usize,
}

/// The answers to a request, in the order of its calls, and the environment that produced them.
#[derive(Debug)]
pub struct Reply {
    pub request_id: String,
    pub pieces: Vec<AnswerPiece>,
    pub rows: Vec<Answer>,
    /// The inputs Excel read back, when `echo_inputs` asked for them.
    pub inputs: Option<Vec<Vec<Answer>>>,
    /// A representative `env_id` for the request (for single-worker compatibility).
    pub env_id: Option<String>,
    /// Representative environment entry for `env_id`.
    pub env: Option<Value>,
    /// The exact `env_id` of the worker that answered each call, in request order.
    pub env_by_row: Vec<Option<String>>,
    /// Every distinct worker environment seen in this reply, keyed by `env_id`.
    pub envs: BTreeMap<String, Value>,
    /// Calls answered per worker name (e.g. `w1`, `w2`, `w3`).
    pub worker_calls: BTreeMap<String, usize>,
    pub seconds: f64,
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The broker refused or failed the request: a code (`refused`, `excel-crashed`, ...) and detail.
    Service {
        code: String,
        detail: String,
    },
    Connection(String),
    Timeout,
    Protocol(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Service { code, detail } => write!(f, "{code}: {detail}"),
            Error::Connection(m) => write!(f, "connection lost: {m}"),
            Error::Timeout => write!(f, "timed out"),
            Error::Protocol(m) => write!(f, "protocol error: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

// ---- frames -----------------------------------------------------------------------------------

fn pack(kind: u8, body: &Value) -> Vec<u8> {
    let text = serde_json::to_vec(body).expect("a JSON value serialises");
    let mut out = Vec::with_capacity(text.len() + 5);
    out.extend_from_slice(&((text.len() + 1) as u32).to_be_bytes());
    out.push(kind);
    out.extend_from_slice(&text);
    out
}

/// Parses whole frames off the front of `buffer`; a compressed frame (type byte >= 0x80) is refused:
/// local connections are not compressed, and this crate has no zlib.
fn take_frames(buffer: &mut Vec<u8>) -> Result<Vec<(u8, Value)>, Error> {
    let mut frames = Vec::new();
    let mut at = 0;
    while buffer.len() - at >= 4 {
        let size = u32::from_be_bytes(buffer[at..at + 4].try_into().unwrap()) as usize;
        if size == 0 || size > MAX_FRAME {
            return Err(Error::Protocol(format!("frame of {size} bytes")));
        }
        if buffer.len() - at - 4 < size {
            break;
        }
        let kind = buffer[at + 4];
        if kind & 0x80 != 0 {
            return Err(Error::Protocol(
                "compressed frame on a local connection".into(),
            ));
        }
        let raw = &buffer[at + 5..at + 4 + size];
        let body: Value = match serde_json::from_slice(raw) {
            Ok(body) => body,
            Err(first) => serde_json::from_slice(&neutralise_lone_surrogates(raw))
                .map_err(|_| Error::Protocol(first.to_string()))?,
        };
        frames.push((kind, body));
        at += 4 + size;
    }
    buffer.drain(..at);
    Ok(frames)
}

/// Marks a text answer whose Excel string held a lone UTF-16 surrogate. A Rust `String` cannot hold one
/// and serde_json refuses the escape, so the frame's escape is swapped for this marker and the answer
/// becomes `Unread`: the call is not compared and the connection stays up.
const LONE_SURROGATE_MARK: &str = "\u{FDD0}lone-utf16-surrogate\u{FDD0}";

/// Rewrites each unpaired `\uD800`..`\uDFFF` escape in a frame's JSON to `LONE_SURROGATE_MARK`.
fn neutralise_lone_surrogates(raw: &[u8]) -> Vec<u8> {
    let hex = |at: usize| -> Option<u32> {
        let digits = raw.get(at + 2..at + 6)?;
        if raw.get(at) != Some(&b'\\') || raw.get(at + 1) != Some(&b'u') {
            return None;
        }
        u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    };
    let mut out = Vec::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        if raw[at] != b'\\' {
            out.push(raw[at]);
            at += 1;
            continue;
        }
        match hex(at) {
            Some(0xD800..=0xDBFF) if matches!(hex(at + 6), Some(0xDC00..=0xDFFF)) => {
                out.extend_from_slice(&raw[at..at + 12]);
                at += 12;
            }
            Some(0xD800..=0xDFFF) => {
                for unit in LONE_SURROGATE_MARK.encode_utf16() {
                    out.extend_from_slice(format!("\\u{unit:04x}").as_bytes());
                }
                at += 6;
            }
            _ => {
                out.extend_from_slice(&raw[at..(at + 2).min(raw.len())]);
                at += 2;
            }
        }
    }
    out
}

enum Stream {
    Tcp(TcpStream),
    #[cfg(unix)]
    Unix(UnixStream),
}

impl Stream {
    fn try_clone(&self) -> io::Result<Stream> {
        Ok(match self {
            Stream::Tcp(s) => Stream::Tcp(s.try_clone()?),
            #[cfg(unix)]
            Stream::Unix(s) => Stream::Unix(s.try_clone()?),
        })
    }

    fn set_timeouts(&self, read: Option<Duration>, write: Option<Duration>) -> io::Result<()> {
        match self {
            Stream::Tcp(s) => {
                s.set_read_timeout(read)?;
                s.set_write_timeout(write)
            }
            #[cfg(unix)]
            Stream::Unix(s) => {
                s.set_read_timeout(read)?;
                s.set_write_timeout(write)
            }
        }
    }

    fn shutdown(&self) {
        let _ = match self {
            Stream::Tcp(s) => s.shutdown(Shutdown::Both),
            #[cfg(unix)]
            Stream::Unix(s) => s.shutdown(Shutdown::Both),
        };
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Tcp(s) => s.read(buf),
            #[cfg(unix)]
            Stream::Unix(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Tcp(s) => s.write(buf),
            #[cfg(unix)]
            Stream::Unix(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Tcp(s) => s.flush(),
            #[cfg(unix)]
            Stream::Unix(s) => s.flush(),
        }
    }
}

// ---- grouping ---------------------------------------------------------------------------------

struct Group {
    function: String,
    key: String,
    n: usize,
    values: Vec<Value>,
    positions: Vec<usize>,
    index: Option<(u32, u32)>,
    width: usize,
}

fn group_rows(request: &Request) -> Vec<Group> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Group> = HashMap::new();
    for (position, row) in request.rows.iter().enumerate() {
        let key = row.iter().map(Arg::token).collect::<Vec<_>>().join(",");
        let group = groups.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            Group {
                function: request.function.clone(),
                key: key.clone(),
                n: 0,
                values: Vec::new(),
                positions: Vec::new(),
                index: request.result_index,
                width: row.iter().map(Arg::width).sum(),
            }
        });
        group.n += 1;
        for arg in row {
            arg.push_values(&mut group.values);
        }
        group.positions.push(position);
    }
    order
        .into_iter()
        .map(|k| groups.remove(&k).unwrap())
        .collect()
}

fn group_json(group: &Group, start: usize, n: usize) -> Value {
    let mut g = json!({
        "f": group.function,
        "k": group.key,
        "n": n,
        "v": group.values[start * group.width..(start + n) * group.width].to_vec(),
    });
    if let Some((r, c)) = group.index {
        g["x"] = json!([r, c]);
    }
    let positions = &group.positions[start..start + n];
    if positions.windows(2).all(|w| w[1] == w[0] + 1) {
        g["o"] = json!(positions[0]);
    } else {
        g["i"] = json!(positions);
    }
    g
}

/// Cuts a request into submit frames under `FRAME_BUDGET` bytes.
fn submit_frames(id: &str, request: &Request) -> Vec<Value> {
    let groups = group_rows(request);
    let mut frames: Vec<Vec<Value>> = Vec::new();
    let mut current: Vec<Value> = Vec::new();
    let mut size = 0usize;
    for group in &groups {
        let per_call = (group.width * 20).max(8);
        let max_calls = if request.spill {
            MAX_SPILL_GROUP_CALLS
        } else {
            usize::MAX
        };
        let initial_step = (FRAME_BUDGET / per_call).clamp(1, max_calls);
        let mut pending: std::collections::VecDeque<(usize, usize)> =
            std::collections::VecDeque::new();
        let mut start = 0;
        while start < group.n {
            let n = initial_step.min(group.n - start);
            pending.push_back((start, n));
            start += n;
        }
        while let Some((off, n)) = pending.pop_front() {
            let mut part = group_json(group, off, n);
            if request.spill {
                part["spill"] = json!(true);
            }
            let encoded = serde_json::to_vec(&part).map_or(0, |v| v.len());
            if encoded > FRAME_BUDGET && n > 1 {
                let half = (n / 2).max(1);
                pending.push_front((off + half, n - half));
                pending.push_front((off, half));
                continue;
            }
            if !current.is_empty() && size + encoded > FRAME_BUDGET {
                frames.push(std::mem::take(&mut current));
                size = 0;
            }
            current.push(part);
            size += encoded;
            if size >= FRAME_BUDGET {
                frames.push(std::mem::take(&mut current));
                size = 0;
            }
        }
    }
    if !current.is_empty() || frames.is_empty() {
        frames.push(current);
    }
    let count = frames.len();
    frames
        .into_iter()
        .enumerate()
        .map(|(seq, groups)| {
            let mut frame =
                json!({"id": id, "seq": seq, "last": seq + 1 == count, "groups": groups});
            if seq == 0 {
                let order = match request.order {
                    Order::Any => "any",
                    Order::Serial => "serial",
                };
                let mut opts =
                    json!({"echo": request.echo_inputs, "order": order, "calls": request.rows.len()});
                match request.priority {
                    Some(Priority::Interactive) => opts["priority"] = json!("interactive"),
                    Some(Priority::Bulk) => opts["priority"] = json!("bulk"),
                    Some(Priority::Sweep) => opts["priority"] = json!("sweep"),
                    None => {}
                }
                frame["opts"] = opts;
            }
            frame
        })
        .collect()
}

/// The service's answer is not what its letter says. It is no answer of Excel's then.
fn broken(kind: &str, value: &Value) -> Answer {
    let mut shown = value.to_string();
    if let Some((end, _)) = shown.char_indices().nth(40) {
        shown.truncate(end);
    }
    Answer::Unread { reason: format!("the service sent {shown} as a {kind}") }
}

fn answer_from(letter: char, value: &Value) -> Answer {
    match letter {
        'n' => match value.as_str().filter(|bits| bits.len() == 16).map(|bits| u64::from_str_radix(bits, 16)) {
            Some(Ok(bits)) => Answer::Number(bits),
            _ => broken("number", value),
        },
        't' => {
            let text = value.as_str().unwrap_or("");
            if text.contains(LONE_SURROGATE_MARK) {
                Answer::Unread {
                    reason: "Excel text holds a lone UTF-16 surrogate".into(),
                }
            } else {
                Answer::Text(text.to_string())
            }
        }
        'b' => value.as_bool().map_or_else(|| broken("boolean", value), Answer::Boolean),
        'e' => match value.as_str() {
            Some(code) if !code.is_empty() => Answer::Error(code.to_string()),
            _ => broken("error", value),
        },
        'z' => Answer::Blank,
        'm' => {
            let rows = value["r"].as_u64().unwrap_or(0) as usize;
            let cols = value["c"].as_u64().unwrap_or(0) as usize;
            let ty: Vec<char> = value["ty"].as_str().unwrap_or("").chars().collect();
            let vals = value["v"].as_array().cloned().unwrap_or_default();
            let cells = ty
                .into_iter()
                .zip(vals.iter())
                .map(|(l, v)| answer_from(l, v))
                .collect();
            Answer::Array { rows, cols, cells }
        }
        'c' => Answer::Case(
            value["probes"]
                .as_array()
                .map(|probes| {
                    probes
                        .iter()
                        .map(|probe| {
                            if let Some(message) = probe.get("refused") {
                                return ProbeAnswer::Refused(
                                    message.as_str().unwrap_or("refused").to_owned(),
                                );
                            }
                            let letter = probe["ty"].as_str().and_then(|t| t.chars().next());
                            let value = letter.map_or_else(
                                || Answer::Unread {
                                    reason: "probe without a type".into(),
                                },
                                |l| answer_from(l, &probe["v"]),
                            );
                            let spill = match probe.get("spill") {
                                Some(spill) if spill.get("unread").is_some() => {
                                    Some(Answer::Unread {
                                        reason: spill["unread"]
                                            .as_str()
                                            .unwrap_or("spill unread")
                                            .to_owned(),
                                    })
                                }
                                Some(spill) if spill.is_object() => Some(answer_from('m', spill)),
                                _ => None,
                            };
                            ProbeAnswer::Value { value, spill }
                        })
                        .collect()
                })
                .unwrap_or_default(),
        ),
        'x' => {
            let reason = value
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("excel-crashed");
            let detail = value
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or(reason);
            if reason == "excel-deadline" {
                Answer::Unread {
                    reason: if detail.is_empty() || detail == reason {
                        reason.to_string()
                    } else if detail.starts_with(reason) {
                        detail.to_string()
                    } else {
                        format!("{reason}: {detail}")
                    },
                }
            } else {
                Answer::Crashed {
                    detail: detail.to_string(),
                }
            }
        }
        _ => Answer::Unread {
            reason: value
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("unread")
                .to_string(),
        },
    }
}

fn client_lane() -> Option<String> {
    if let Ok(lane) = std::env::var("DNACALC_LANE")
        && !lane.is_empty()
    {
        return Some(lane);
    }
    let log = std::env::var("DNACALC_AGENT_LOG").ok()?;
    let (_, path) = log.split_once(':')?;
    let normalized = path.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    if parts.len() >= 3 && parts[parts.len() - 3] == "codex-runs" {
        Some(parts[parts.len() - 2].to_string())
    } else {
        None
    }
}

// ---- connection -------------------------------------------------------------------------------

type RequestResult = Result<Reply, (Error, Option<Box<Reply>>)>;

struct Slot {
    request_id: String,
    frames: Arc<[Vec<u8>]>,
    answers: Vec<Option<Answer>>,
    inputs: Option<Vec<Option<Vec<Answer>>>>,
    env_id: Option<String>,
    env_by_row: Vec<Option<String>>,
    worker_calls: BTreeMap<String, usize>,
    pieces: Vec<AnswerPiece>,
    sender: Sender<RequestResult>,
    sweep: bool,
    started: std::time::Instant,
    echo: bool,
}

struct Shared {
    // None while reconnecting; Err once the client is closed.
    writer: Mutex<Result<Option<Stream>, String>>,
    slots: Mutex<HashMap<String, Slot>>,
    envs: Mutex<HashMap<String, Value>>,
    sweep_supported: AtomicBool,
    sweep_required: AtomicBool,
}

pub struct Client {
    shared: Arc<Shared>,
    next: Mutex<u64>,
}

enum Connector {
    Endpoint(PathBuf),
    #[cfg(unix)]
    Unix(PathBuf),
}

impl Connector {
    fn open(&self, name: &str, shared: &Shared) -> Result<Stream, Error> {
        let (mut stream, token) = match self {
            #[cfg(unix)]
            Self::Unix(path) => (Stream::Unix(UnixStream::connect(path)?), None),
            Self::Endpoint(path) => {
                let text = std::fs::read_to_string(path)?;
                let info: Value =
                    serde_json::from_str(&text).map_err(|e| Error::Protocol(e.to_string()))?;
                let host = info["host"].as_str().unwrap_or("127.0.0.1");
                let port = info["port"]
                    .as_u64()
                    .and_then(|port| u16::try_from(port).ok())
                    .ok_or_else(|| Error::Protocol("endpoint has no valid port".into()))?;
                let stream = TcpStream::connect((host, port))?;
                stream.set_nodelay(true)?;
                (
                    Stream::Tcp(stream),
                    info["token"].as_str().map(str::to_string),
                )
            }
        };
        stream.set_timeouts(Some(SOCKET_TIMEOUT), Some(SOCKET_TIMEOUT))?;
        let mut hello = json!({"v": VERSION, "name": name, "token": token});
        if let Some(lane) = client_lane() {
            hello["lane"] = json!(lane);
        }
        stream.write_all(&pack(b'H', &hello))?;
        let started = Instant::now();
        loop {
            // The socket's own limit starts again with each frame.
            if started.elapsed() > SOCKET_TIMEOUT {
                return Err(Error::Timeout);
            }
            let mut header = [0; 4];
            stream.read_exact(&mut header)?;
            let size = u32::from_be_bytes(header) as usize;
            if !(1..=MAX_FRAME).contains(&size) {
                return Err(Error::Protocol(format!("frame of {size} bytes")));
            }
            let mut frame = header.to_vec();
            frame.resize(4 + size, 0);
            stream.read_exact(&mut frame[4..])?;
            let (kind, body) = take_frames(&mut frame)?.pop().expect("one complete frame");
            if kind == b'H' && body["v"] == VERSION {
                shared
                    .sweep_supported
                    .store(body["sweep"] == json!(true), Ordering::Relaxed);
                if let Some(envs) = body["envs"].as_object() {
                    held(&shared.envs).extend(envs.clone());
                }
                stream.set_timeouts(None, Some(SOCKET_TIMEOUT))?;
                return Ok(stream);
            }
            if kind != b'E' {
                return Err(Error::Protocol("expected hello from the service".into()));
            }
            route(shared, kind, body);
        }
    }
}

impl Shared {
    fn close(&self, reason: String) {
        let mut writer = held(&self.writer);
        if let Ok(Some(stream)) = std::mem::replace(&mut *writer, Err(reason.clone())) {
            stream.shutdown();
        }
        for (_, slot) in held(&self.slots).drain() {
            self.fail(slot, Error::Connection(reason.clone()));
        }
    }

    fn fail(&self, slot: Slot, error: Error) {
        let sender = slot.sender.clone();
        let partial = self.partial_reply(slot);
        let _ = sender.send(Err((error, partial)));
    }

    fn partial_reply(&self, slot: Slot) -> Option<Box<Reply>> {
        (slot.sweep && slot.answers.iter().any(Option::is_some)).then(|| Box::new(self.reply(slot)))
    }

    fn reply(&self, slot: Slot) -> Reply {
        let known_envs = held(&self.envs);
        let env = slot
            .env_id
            .as_ref()
            .and_then(|id| known_envs.get(id).cloned());
        let envs = slot
            .env_by_row
            .iter()
            .flatten()
            .chain(slot.env_id.iter())
            .filter_map(|id| known_envs.get(id).map(|env| (id.clone(), env.clone())))
            .collect();
        Reply {
            request_id: slot.request_id,
            pieces: slot.pieces,
            rows: slot
                .answers
                .into_iter()
                .enumerate()
                .map(|(index, answer)| {
                    if slot.sweep
                        && !matches!(answer, Some(Answer::Crashed { .. } | Answer::Unread { .. }))
                        && slot
                            .inputs
                            .as_ref()
                            .and_then(|rows| rows[index].as_ref())
                            .is_none()
                    {
                        return Answer::Unread {
                            reason: "service supplied no input readback".into(),
                        };
                    }
                    answer.unwrap_or_else(|| Answer::Unread {
                        reason: "service did not answer this call".into(),
                    })
                })
                .collect(),
            inputs: slot
                .inputs
                .map(|inputs| inputs.into_iter().map(Option::unwrap_or_default).collect()),
            env_id: slot.env_id,
            env,
            env_by_row: slot.env_by_row,
            envs,
            worker_calls: slot.worker_calls,
            seconds: slot.started.elapsed().as_secs_f64(),
        }
    }

    fn replay(&self, mut stream: Stream) {
        if self.sweep_required.load(Ordering::Relaxed) {
            stream.shutdown();
            self.close("sweep broker connection ended".into());
            return;
        }
        let mut writer = held(&self.writer);
        let Ok(connection) = &mut *writer else {
            stream.shutdown();
            return;
        };
        let pending: Vec<_> = held(&self.slots)
            .values_mut()
            .map(|slot| {
                // The new stream supplies the entire reply, from cache or a restarted broker.
                slot.answers.fill(None);
                if let Some(inputs) = &mut slot.inputs {
                    inputs.fill(None);
                }
                slot.env_id = None;
                slot.env_by_row.fill(None);
                slot.worker_calls.clear();
                slot.pieces.clear();
                Arc::clone(&slot.frames)
            })
            .collect();
        if write_pieces(&mut stream, pending.iter().flat_map(|pieces| pieces.iter())).is_ok() {
            *connection = Some(stream);
        }
    }

    fn reconnect(&self, connector: &Connector, name: &str) -> Result<Stream, String> {
        let started = Instant::now();
        let mut delay = Duration::from_millis(50);
        loop {
            thread::sleep(delay);
            if held(&self.writer).is_err() {
                return Err("the client was dropped".into());
            }
            match connector.open(name, self) {
                Ok(stream) => return Ok(stream),
                Err(error) if started.elapsed() >= RECONNECT_WINDOW => {
                    return Err(error.to_string());
                }
                Err(_) => delay = (delay * 2).min(Duration::from_secs(2)),
            }
        }
    }

    fn read(&self, stream: &mut Stream) -> Result<(), Error> {
        let mut buffer = Vec::new();
        let mut chunk = vec![0; 1 << 16];
        loop {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Ok(());
            }
            buffer.extend_from_slice(&chunk[..n]);
            for (kind, body) in take_frames(&mut buffer)? {
                route(self, kind, body);
            }
        }
    }
}

fn write_pieces<'a>(
    stream: &mut Stream,
    pieces: impl IntoIterator<Item = &'a Vec<u8>>,
) -> io::Result<()> {
    for piece in pieces {
        if let Err(error) = stream.write_all(piece) {
            stream.shutdown();
            return Err(error);
        }
    }
    Ok(())
}

impl Drop for Client {
    fn drop(&mut self) {
        self.shared.close("the client was dropped".into());
    }
}

/// A request in flight.
pub struct Handle {
    receiver: Receiver<RequestResult>,
    /// Where the request stands until it is answered.
    slot: (Arc<Shared>, String),
}

impl Handle {
    /// Waits for the whole answer.
    pub fn wait(self) -> Result<Reply, Error> {
        self.receiver
            .recv()
            .map_err(|_| Error::Connection("the client was dropped".into()))?
            .map_err(|(error, _)| error)
    }

    pub fn wait_timeout(self, timeout: Duration) -> Result<Reply, Error> {
        self.wait_timeout_with_partial(timeout)
            .map_err(|(error, _)| error)
    }

    /// Sweep runs can retain verified observations received before the request was interrupted.
    pub fn wait_timeout_with_partial(self, timeout: Duration) -> RequestResult {
        match self.receiver.recv_timeout(timeout) {
            Ok(result) => result,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Nobody waits any more, so it is not asked again on a new connection either.
                let (shared, id) = self.slot;
                let slot = held(&shared.slots).remove(&id);
                let partial = slot.and_then(|slot| shared.partial_reply(slot));
                self.receiver
                    .try_recv()
                    .unwrap_or(Err((Error::Timeout, partial)))
            }
            Err(_) => Err((Error::Connection("the client was dropped".into()), None)),
        }
    }
}

impl Client {
    /// The relay's unix socket when present, else the Windows broker's local endpoint.
    pub fn connect() -> Result<Client, Error> {
        #[cfg(unix)]
        {
            let path = match std::env::var_os("TOUCHSTONE_SOCKET") {
                Some(p) => PathBuf::from(p),
                None => PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                    .join(".excel-service")
                    .join("excel.sock"),
            };
            if path.exists() {
                return Client::connect_unix(&path);
            }
        }
        let endpoint = std::env::var_os("TOUCHSTONE_ENDPOINT")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(r"C:\Work\DnaCalc\codex-runs\excel-service-v2\endpoint.json")
            });
        Client::connect_endpoint(&endpoint)
    }

    #[cfg(unix)]
    pub fn connect_unix(path: &Path) -> Result<Client, Error> {
        Client::start(Connector::Unix(std::path::absolute(path)?))
    }

    /// The broker's local endpoint file: `{"host", "port", "token"}`.
    pub fn connect_endpoint(path: &Path) -> Result<Client, Error> {
        Client::start(Connector::Endpoint(std::path::absolute(path)?))
    }

    fn start(connector: Connector) -> Result<Client, Error> {
        let shared = Arc::new(Shared {
            writer: Mutex::new(Ok(None)),
            slots: Mutex::new(HashMap::new()),
            envs: Mutex::new(HashMap::new()),
            sweep_supported: AtomicBool::new(false),
            sweep_required: AtomicBool::new(false),
        });
        let name = format!("rust-{}", std::process::id());
        let mut reader = connector.open(&name, &shared)?;
        *held(&shared.writer) = Ok(Some(reader.try_clone()?));
        let reader_shared = Arc::clone(&shared);
        thread::spawn(move || {
            let mut result = reader_shared.read(&mut reader);
            loop {
                if reader_shared.sweep_required.load(Ordering::Relaxed) {
                    let cause = match &result {
                        Ok(()) => "the peer closed the stream".to_string(),
                        Err(error) => format!("{error:?}"),
                    };
                    reader_shared.close(format!("sweep broker connection ended ({cause})"));
                    break;
                }
                if let Err(Error::Protocol(error)) = result {
                    reader_shared.close(error);
                    break;
                }
                {
                    let mut writer = held(&reader_shared.writer);
                    let Ok(connection) = &mut *writer else {
                        break;
                    };
                    if let Some(stream) = connection.take() {
                        stream.shutdown();
                    }
                }
                let stream = reader_shared
                    .reconnect(&connector, &name)
                    .and_then(|stream| {
                        reader = stream.try_clone().map_err(|error| error.to_string())?;
                        Ok(stream)
                    });
                let stream = match stream {
                    Ok(stream) => stream,
                    Err(reason) => {
                        reader_shared.close(reason);
                        break;
                    }
                };
                // A large replay can fill both socket buffers. Read replies while sending it.
                result = thread::scope(|scope| {
                    scope.spawn(|| reader_shared.replay(stream));
                    let result = reader_shared.read(&mut reader);
                    reader.shutdown();
                    result
                });
            }
        });
        Ok(Client {
            shared,
            next: Mutex::new(0),
        })
    }

    /// Require broker-side sweep scheduling for this connection.
    pub fn require_sweep(&self) -> Result<(), Error> {
        if !self.shared.sweep_supported.load(Ordering::Relaxed) {
            return Err(Error::Protocol(
                "broker or relay does not advertise sweep priority".into(),
            ));
        }
        self.shared.sweep_required.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Sends a request and returns at once.
    pub fn submit(&self, request: Request) -> Result<Handle, Error> {
        let sweep = matches!(request.priority, Some(Priority::Sweep));
        if !request.rows.iter().flatten().all(Arg::is_whole) {
            return Err(Error::Protocol("an array or a range without a value for each of its cells".into()));
        }
        if sweep {
            self.require_sweep()?;
        }
        let id = {
            let mut next = held(&self.next);
            *next += 1;
            format!(
                "{:016x}{:08x}{:08x}",
                nanos() as u64,
                std::process::id(),
                *next as u32
            )
        };
        let frames: Arc<[Vec<u8>]> = submit_frames(&id, &request)
            .iter()
            .map(|frame| pack(b'S', frame))
            .collect();
        if frames.iter().any(|frame| frame.len() > MAX_FRAME) {
            return Err(Error::Protocol(format!("one call needs more than {MAX_FRAME} bytes")));
        }
        let (sender, receiver) = channel();
        let calls = request.rows.len();
        let mut writer = held(&self.shared.writer);
        let connection = writer
            .as_mut()
            .map_err(|reason| Error::Connection(reason.clone()))?;
        held(&self.shared.slots).insert(
            id.clone(),
            Slot {
                request_id: id.clone(),
                frames: Arc::clone(&frames),
                answers: vec![None; calls],
                inputs: if request.echo_inputs {
                    Some(vec![None; calls])
                } else {
                    None
                },
                env_id: None,
                env_by_row: vec![None; calls],
                worker_calls: BTreeMap::new(),
                pieces: Vec::new(),
                sender,
                sweep,
                started: Instant::now(),
                echo: request.echo_inputs,
            },
        );
        if let Some(stream) = connection
            && write_pieces(stream, frames.iter()).is_err()
        {
            *connection = None;
        }
        Ok(Handle {
            receiver,
            slot: (Arc::clone(&self.shared), id),
        })
    }

    /// One question, blocking until it is answered.
    pub fn ask(&self, function: &str, rows: Vec<Vec<Arg>>) -> Result<Reply, Error> {
        self.submit(Request::new(function, rows))?.wait()
    }

    /// Many questions at once; the replies come back in request order.
    pub fn ask_many(&self, requests: Vec<Request>) -> Vec<Result<Reply, Error>> {
        let handles: Vec<Result<Handle, Error>> =
            requests.into_iter().map(|r| self.submit(r)).collect();
        handles
            .into_iter()
            .map(|h| h.and_then(Handle::wait))
            .collect()
    }

    /// The environment entry (Excel version, build, CPU, calculation settings) for an `env_id`.
    pub fn env(&self, env_id: &str) -> Option<Value> {
        held(&self.shared.envs).get(env_id).cloned()
    }

    /// Environment entries advertised by the service, including historical workers.
    pub fn environments(&self) -> HashMap<String, Value> {
        held(&self.shared.envs).clone()
    }
}

/// What `shared` holds, also after a thread that held it panicked.
fn held<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn route(shared: &Shared, kind: u8, body: Value) {
    match kind {
        b'E' => {
            if let Some(id) = body["env_id"].as_str() {
                held(&shared.envs)
                    .insert(id.to_string(), body["env"].clone());
            }
        }
        b'A' => {
            let id = body["id"].as_str().unwrap_or("").to_string();
            let mut slots = held(&shared.slots);
            let Some(slot) = slots.get_mut(&id) else {
                return;
            };
            let frame_env = body["env"].as_str().map(str::to_string);
            if let Some(env) = &frame_env {
                slot.env_id = Some(env.clone());
            }
            let worker_name = body["w"].as_str().map(str::to_string);
            let mut calls = 0;
            for g in body["g"].as_array().into_iter().flatten() {
                let ty: Vec<char> = g["ty"].as_str().unwrap_or("").chars().collect();
                let values = g["v"].as_array().cloned().unwrap_or_default();
                let positions: Vec<usize> = match (g["o"].as_u64(), g["i"].as_array()) {
                    (Some(o), _) => (o..=u64::MAX).take(ty.len()).filter_map(|p| usize::try_from(p).ok()).collect(),
                    (None, Some(list)) => list
                        .iter()
                        .filter_map(|p| p.as_u64().map(|p| p as usize))
                        .collect(),
                    _ => Vec::new(),
                };
                calls += positions.len();
                for (k, position) in positions.iter().enumerate() {
                    if let (Some(&letter), Some(value)) = (ty.get(k), values.get(k)) {
                        if *position < slot.answers.len() {
                            slot.answers[*position] = Some(answer_from(letter, value));
                            if let Some(env) = &frame_env {
                                slot.env_by_row[*position] = Some(env.clone());
                            }
                        }
                    }
                }
                if slot.echo {
                    if let (Some(ity), Some(iv)) = (g["ity"].as_str(), g["iv"].as_array()) {
                        let letters: Vec<char> = ity.chars().collect();
                        let width = if ty.is_empty() {
                            0
                        } else {
                            letters.len() / ty.len()
                        };
                        if let Some(inputs) = slot.inputs.as_mut() {
                            for (k, position) in positions.iter().enumerate() {
                                let cells = (0..width)
                                    .filter_map(|c| {
                                        Some(answer_from(
                                            *letters.get(k * width + c)?,
                                            iv.get(k * width + c)?,
                                        ))
                                    })
                                    .collect();
                                if *position < inputs.len() {
                                    inputs[*position] = Some(cells);
                                }
                            }
                        }
                    }
                }
            }
            if let Some(worker) = &worker_name {
                *slot.worker_calls.entry(worker.clone()).or_insert(0) += calls;
            }
            slot.pieces.push(AnswerPiece {
                sequence: body["seq"].as_u64(),
                worker: worker_name,
                batch: body["b"].as_u64(),
                env_id: frame_env,
                order: match body["order"].as_str() {
                    Some("any") => Some(Order::Any),
                    Some("serial") => Some(Order::Serial),
                    _ => None,
                },
                calls,
            });
        }
        b'D' => {
            let id = body["id"].as_str().unwrap_or("").to_string();
            let mut slots = held(&shared.slots);
            let Some(slot) = slots.remove(&id) else {
                return;
            };
            if slot.answers.iter().any(Option::is_none) {
                shared.fail(
                    slot,
                    Error::Protocol("the service finished without answering every call".into()),
                );
            } else {
                let sender = slot.sender.clone();
                let _ = sender.send(Ok(shared.reply(slot)));
            }
        }
        b'X' => {
            let id = body["id"].as_str().unwrap_or("").to_string();
            let mut slots = held(&shared.slots);
            let Some(slot) = slots.remove(&id) else {
                return;
            };
            shared.fail(
                slot,
                Error::Service {
                    code: body["code"].as_str().unwrap_or("error").to_string(),
                    detail: body["detail"].as_str().unwrap_or("").to_string(),
                },
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_surrogate_in_a_text_answer_is_unread_not_a_lost_connection() {
        let body =
            br#"{"id":"x","t":["t","t","m"],"v":["\ud800","ok\ud83d\ude00","x"],"s":"a\\ud800"}"#;
        let mut buffer = ((body.len() + 1) as u32).to_be_bytes().to_vec();
        buffer.push(b'r');
        buffer.extend_from_slice(body);
        let frames = take_frames(&mut buffer).expect("a lone surrogate must not break the stream");
        let value = &frames[0].1;
        assert!(matches!(
            answer_from('t', &value["v"][0]),
            Answer::Unread { .. }
        ));
        assert_eq!(
            answer_from('t', &value["v"][1]),
            Answer::Text("ok\u{1F600}".into())
        );
        // an escaped backslash followed by "ud800" is plain text
        assert_eq!(value["s"], "a\\ud800");
    }

    #[test]
    fn rows_group_by_shape_and_keep_positions() {
        let request = Request::new(
            "F",
            vec![
                vec![Arg::number_bits(1)],
                vec![Arg::Text("a".into())],
                vec![Arg::number_bits(2)],
                vec![Arg::TextLiteral("b".into())],
            ],
        );
        let groups = group_rows(&request);
        let keys: Vec<&str> = groups.iter().map(|g| g.key.as_str()).collect();
        assert_eq!(keys, ["n", "s", "S"]);
        assert_eq!(groups[0].positions, [0, 2]);
        let json = group_json(&groups[0], 0, 2);
        assert_eq!(json["i"], json!([0, 2]));
        assert_eq!(json["v"], json!(["0000000000000001", "0000000000000002"]));
        assert_eq!(group_json(&groups[1], 0, 1)["o"], json!(1));
    }

    #[test]
    fn spill_requests_keep_their_flag_and_positions_across_groups() {
        let rows = vec![vec![Arg::number(1.0)]; MAX_SPILL_GROUP_CALLS + 1];
        let mut request = Request::new("TRANSPOSE", rows);
        request.spill = true;
        let frames = submit_frames("a", &request);
        let groups: Vec<_> = frames
            .iter()
            .flat_map(|frame| frame["groups"].as_array().unwrap())
            .collect();
        assert_eq!(groups.len(), 2);
        assert!(groups.iter().all(|group| group["spill"] == json!(true)));
        assert_eq!(groups[0]["n"], json!(MAX_SPILL_GROUP_CALLS));
        assert_eq!(groups[0]["o"], json!(0));
        assert_eq!(groups[1]["n"], json!(1));
        assert_eq!(groups[1]["o"], json!(MAX_SPILL_GROUP_CALLS));
    }

    #[test]
    fn a_big_request_is_cut_into_small_frames_and_the_last_is_flagged() {
        let rows = vec![vec![Arg::number(1.0)]; 20000];
        let frames = submit_frames(&"a".repeat(32), &Request::new("ABS", rows));
        assert!(frames.len() > 3);
        assert!(
            frames
                .iter()
                .all(|f| serde_json::to_vec(f).unwrap().len() < 64 * 1024)
        );
        assert_eq!(frames.last().unwrap()["last"], json!(true));
        assert_eq!(frames[0]["opts"]["calls"], json!(20000));
        let calls: u64 = frames
            .iter()
            .flat_map(|f| f["groups"].as_array().unwrap())
            .map(|g| g["n"].as_u64().unwrap())
            .sum();
        assert_eq!(calls, 20000);
    }

    #[test]
    fn arrays_flatten_inline_with_their_shape_in_the_key() {
        let a = Arg::Array {
            rows: 2,
            cols: 2,
            bits: vec![1, 2, 3, 4],
        };
        let mut request = Request::new("LINEST", vec![vec![a.clone(), Arg::Boolean(true)]]);
        request.result_index = Some((4, 2));
        let groups = group_rows(&request);
        assert_eq!(groups[0].key, "a2x2,b");
        assert_eq!(groups[0].values.len(), 5);
        assert_eq!(group_json(&groups[0], 0, 1)["x"], json!([4, 2]));
    }

    #[test]
    fn frames_survive_arbitrary_chunking() {
        let mut data = pack(b'A', &json!({"id": "x", "g": []}));
        data.extend(pack(b'D', &json!({"id": "x"})));
        let mut buffer = Vec::new();
        let mut seen = Vec::new();
        for byte in data {
            buffer.push(byte);
            seen.extend(
                take_frames(&mut buffer)
                    .unwrap()
                    .into_iter()
                    .map(|(k, _)| k),
            );
        }
        assert_eq!(seen, [b'A', b'D']);
    }

    #[test]
    fn ranges_encode_as_typed_cells_with_r_shape_key() {
        let range = Arg::Range {
            rows: 2,
            cols: 2,
            cells: vec![
                RangeCell::Number(0x3ff0_0000_0000_0000),
                RangeCell::Text("hi".into()),
                RangeCell::Boolean(true),
                RangeCell::Blank,
            ],
        };
        let request = Request::new("COUNTIF", vec![vec![range, Arg::Text(">0".into())]]);
        let groups = group_rows(&request);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].key, "r2x2,s");
        assert_eq!(groups[0].width, 5);
        assert_eq!(groups[0].values.len(), 5);
        assert_eq!(
            groups[0].values[0],
            json!({"type": "number", "bits": "3ff0000000000000"})
        );
        assert_eq!(groups[0].values[1], json!({"type": "text", "value": "hi"}));
        assert_eq!(
            groups[0].values[2],
            json!({"type": "boolean", "value": true})
        );
        assert_eq!(groups[0].values[3], json!({"type": "blank"}));
        assert_eq!(groups[0].values[4], json!(">0"));
    }

    #[test]
    fn sheet_cases_encode_as_one_l_token_and_their_probes_decode() {
        let case = json!({"sheets": [{"name": "Sheet1", "cells": {"A1": {"type": "number", "bits": "3ff0000000000000"}}}],
                          "names": {}, "probes": [{"at": "Sheet1!B1", "formula": "=A1*2"}]});
        let request = Request::new("_CASE", vec![vec![Arg::SheetCase(case.clone())]]);
        let groups = group_rows(&request);
        assert_eq!(groups[0].key, "L");
        assert_eq!(groups[0].values, vec![case]);
        let answer = answer_from(
            'c',
            &json!({"probes": [{"ty": "n", "v": "4000000000000000"},
                               {"ty": "n", "v": "3ff0000000000000", "spill": {"r": 2, "c": 1, "ty": "nn", "v": ["3ff0000000000000", "4000000000000000"]}},
                               {"refused": "formula"}]}),
        );
        let Answer::Case(probes) = answer else {
            panic!("not a case")
        };
        assert_eq!(
            probes[0],
            ProbeAnswer::Value {
                value: Answer::Number(0x4000000000000000),
                spill: None
            }
        );
        assert!(matches!(
            &probes[1],
            ProbeAnswer::Value {
                spill: Some(Answer::Array {
                    rows: 2,
                    cols: 1,
                    ..
                }),
                ..
            }
        ));
        assert_eq!(probes[2], ProbeAnswer::Refused("formula".into()));
    }

    #[test]
    fn matrix_and_crashed_answers_decode_cleanly() {
        let matrix = answer_from(
            'm',
            &json!({"r": 2, "c": 1, "ty": "nn", "v": ["c059000000000000", "404e000000000000"]}),
        );
        assert_eq!(
            matrix,
            Answer::Array {
                rows: 2,
                cols: 1,
                cells: vec![
                    Answer::Number(0xc059000000000000),
                    Answer::Number(0x404e000000000000),
                ],
            }
        );
        let crashed = answer_from('x', &json!({"detail": "worker exited"}));
        assert_eq!(
            crashed,
            Answer::Crashed {
                detail: "worker exited".into()
            }
        );
    }

    #[test]
    fn single_call_excel_deadline_decodes_as_unread_not_crashed() {
        let deadline = answer_from(
            'x',
            &json!({"reason": "excel-deadline", "function": "DEADLINEON", "detail": "batch timed out"}),
        );
        assert_eq!(
            deadline,
            Answer::Unread {
                reason: "excel-deadline: batch timed out".into(),
            }
        );
        let deadline_bare = answer_from('x', &json!({"reason": "excel-deadline"}));
        assert_eq!(
            deadline_bare,
            Answer::Unread {
                reason: "excel-deadline".into(),
            }
        );
        let crashed = answer_from(
            'x',
            &json!({"reason": "excel-crashed", "detail": "worker exited"}),
        );
        assert_eq!(
            crashed,
            Answer::Crashed {
                detail: "worker exited".into(),
            }
        );
    }
}
