//! The one way `cells ask` and `cells work` put a formula to the Excel service: each formula in a
//! workbook of its own and a request of its own, so that a bad formula spoils no other answer.
//!
//! A reply counts only when it holds exactly the answers asked for, names the Excel build, the
//! worker and the calculation threading, and gives back the marker of the book it was asked in.
//! The marker is the book's hash, on a second sheet and read by the one other formula of the
//! workbook; a formula that can see the number of sheets is asked without it (`marked` is false).
//! Everything else is a named [`Failure`], never an answer.
use crate::cell_ask::{ANCHOR, book_sha, probe_answer, sees_its_sheets, wire_cell};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};
use touchstone_client::{Answer, Arg, Client, Error, Priority, ProbeAnswer, Reply, Request};

const MARKER: &str = "Book";

/// One formula and the cells of its sheet.
#[derive(Clone, Copy)]
pub struct Question<'a> {
    pub cells: &'a Map<String, Value>,
    pub formula: &'a str,
}

/// Excel's answer with where it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub answer: Value,
    /// The hash of the cells, the formula and its place ([`book_sha`]).
    pub book: String,
    /// Whether Excel gave the book's marker back with the answer.
    pub marked: bool,
    pub excel_build: String,
    pub worker: String,
    /// The worker's multithreaded calculation: `off` or its thread count.
    pub threading: String,
    pub answered_at: String,
    /// The worker's whole environment entry, for the settings a kept set records.
    #[serde(skip)]
    pub environment: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "failure", content = "detail")]
pub enum Failure {
    /// The service could not be reached or the link was lost.
    NoConnection(String),
    /// No answer within the time we wait; one that comes later is dropped.
    Timeout,
    WorkerDown(String),
    /// Six slow or fatal questions within the hour: the service takes no more of this kind now.
    /// Or somebody has reserved Excel ([`reserved`]).
    Busy(String),
    /// The formula kept Excel busy past the service's limit.
    Deadline(String),
    /// Excel ended while it calculated this formula.
    ExcelEnded(String),
    /// The reply does not hold exactly the answers asked for.
    Partial,
    /// The marker is that of another workbook.
    WrongBook,
    /// The reply does not name the Excel build, the worker or the threading.
    NoSource,
    /// Excel answered, but the service could not read the value.
    Unread(String),
    /// Any other error code of the service.
    Refused(String),
}

impl Failure {
    /// The service's trouble, which says nothing about the formula.
    pub fn of_the_service(&self) -> bool {
        matches!(
            self,
            Failure::NoConnection(_) | Failure::Timeout | Failure::WorkerDown(_) | Failure::Busy(_)
        )
    }

    /// Sending the formula again would cost another Excel.
    pub fn never_again(&self) -> bool {
        matches!(self, Failure::ExcelEnded(_))
    }

    fn of_code(code: &str, detail: String) -> Failure {
        match code {
            "worker-down" => Failure::WorkerDown(detail),
            "excel-deadline-budget" | "excel-crash-budget" => Failure::Busy(detail),
            "excel-deadline" => Failure::Deadline(detail),
            "excel-crashed" => Failure::ExcelEnded(detail),
            _ => Failure::Refused(format!("{code}: {detail}")),
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        match error {
            Error::Service { code, detail } => Failure::of_code(&code, detail),
            Error::Timeout => Failure::Timeout,
            Error::Protocol(_) => Failure::Partial,
            other => Failure::NoConnection(other.to_string()),
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::NoConnection(why) => write!(f, "no connection to the Excel service: {why}"),
            Failure::Timeout => write!(f, "no answer within the time we wait"),
            Failure::WorkerDown(why) => write!(f, "Excel has no worker now: {why}"),
            Failure::Busy(why) => write!(f, "the service takes no such question now: {why}"),
            Failure::Deadline(why) => write!(f, "it keeps Excel busy past its deadline: {why}"),
            Failure::ExcelEnded(why) => write!(f, "Excel ended on it: {why}"),
            Failure::Partial => write!(f, "only a part of the answer came"),
            Failure::WrongBook => write!(f, "the answer was for another workbook"),
            Failure::NoSource => write!(f, "the answer does not say which Excel gave it"),
            Failure::Unread(why) => write!(f, "the service could not read the answer: {why}"),
            Failure::Refused(why) => write!(f, "the service refused it: {why}"),
        }
    }
}

/// The workbook sent for `question`, and its hash when Excel gives that back.
fn workbook(question: Question) -> (Value, Option<String>) {
    let cells: Map<String, Value> = question
        .cells
        .iter()
        .map(|(at, form)| (at.clone(), wire_cell(form.as_str().unwrap_or_default())))
        .collect();
    let mut sheets = vec![json!({"name": "D", "cells": cells})];
    let mut probes = vec![json!({"at": format!("D!{ANCHOR}"), "formula": question.formula})];
    let mut formulas = question.cells.values().filter_map(Value::as_str);
    let sees = sees_its_sheets(question.formula) || formulas.any(sees_its_sheets);
    let marker = (!sees).then(|| book_sha(question.cells, question.formula));
    if let Some(marker) = &marker {
        sheets.push(json!({"name": MARKER,
            "cells": {"A1": {"type": "text", "value": marker, "mode": "cell"}}}));
        probes.push(json!({"at": format!("{MARKER}!B1"), "formula": "=A1"}));
    }
    (json!({"sheets": sheets, "names": {}, "probes": probes}), marker)
}

/// The answers of the one case of `reply`, without the marker's, once everything about them is in order.
fn answers<'r>(reply: &'r Reply, count: usize, marker: Option<&str>) -> Result<&'r [ProbeAnswer], Failure> {
    let [row] = reply.rows.as_slice() else {
        return Err(Failure::Partial);
    };
    let probes = match row {
        Answer::Case(probes) => probes.as_slice(),
        Answer::Crashed { detail } => return Err(Failure::ExcelEnded(detail.clone())),
        Answer::Unread { reason } if reason.starts_with("excel-deadline") => {
            return Err(Failure::Deadline(reason.clone()));
        }
        Answer::Unread { reason } => return Err(Failure::Unread(reason.clone())),
        _ => return Err(Failure::Partial),
    };
    match (probes.split_at_checked(count), marker) {
        (Some((probes, [])), None) => Ok(probes),
        (Some((probes, [ProbeAnswer::Value { value: Answer::Text(given), .. }])), Some(marker)) => {
            if given == marker { Ok(probes) } else { Err(Failure::WrongBook) }
        }
        _ => Err(Failure::Partial),
    }
}

/// The worker's environment, once it names the build, the threading and the worker.
fn source(reply: &Reply) -> Result<(&Value, String), Failure> {
    let environment = reply.env.as_ref().ok_or(Failure::NoSource)?;
    let named = |key: &str| environment[key].as_str().is_some_and(|text| !text.is_empty());
    let worker = reply.pieces.last().and_then(|piece| piece.worker.clone());
    match worker {
        Some(worker) if named("file_version") && named("mt_calc") => Ok((environment, worker)),
        _ => Err(Failure::NoSource),
    }
}

fn reading(question: Question, marker: Option<&str>, reply: Reply) -> Result<Reading, Failure> {
    let answer = probe_answer(&answers(&reply, 1, marker)?[0]);
    if let Some(why) = unread(&answer) {
        return Err(Failure::Unread(why.to_owned()));
    }
    let (environment, worker) = source(&reply)?;
    let named = |key: &str| environment[key].as_str().unwrap_or_default().to_owned();
    Ok(Reading {
        answer,
        book: book_sha(question.cells, question.formula),
        marked: marker.is_some(),
        excel_build: named("file_version"),
        worker,
        threading: named("mt_calc"),
        answered_at: crate::accept::utc_now(),
        environment: environment.clone(),
    })
}

/// Why the service could not read an answer.
fn unread(answer: &Value) -> Option<&str> {
    answer["value"].as_str()?.strip_prefix("unread:")
}

/// The sheet the formulas of [`ask_sheet`] stand on; their cells are on `D`.
pub const PROBES: &str = "P";

/// Many formulas over one sheet `D`, each at its place on sheet `P`, in one request behind all other work.
/// The reading of each, or why it could not be read. Any other failure is that of the whole sheet.
pub fn ask_sheet(
    client: &Client,
    cells: &Map<String, Value>,
    formulas: &[(String, String)],
    wait: Duration,
) -> Result<(Vec<Result<Value, String>>, Value), Failure> {
    let wired: Map<String, Value> =
        cells.iter().map(|(at, form)| (at.clone(), wire_cell(form.as_str().unwrap_or_default()))).collect();
    let mut probes: Vec<Value> =
        formulas.iter().map(|(at, formula)| json!({"at": format!("{PROBES}!{at}"), "formula": formula})).collect();
    let marker = calc_verdict::sha256_hex(json!([cells, probes]).to_string().as_bytes());
    probes.push(json!({"at": format!("{MARKER}!B1"), "formula": "=A1"}));
    let book = json!({"sheets": [{"name": "D", "cells": wired}, {"name": PROBES, "cells": {}},
        {"name": MARKER, "cells": {"A1": {"type": "text", "value": marker, "mode": "cell"}}}],
        "names": {}, "probes": probes});
    let mut request = Request::new("_CASE", vec![vec![Arg::SheetCase(book)]]);
    request.priority = Some(Priority::Bulk);
    let reply = client.submit(request)?.wait_timeout(wait)?;
    let given = answers(&reply, formulas.len(), Some(&marker))?.iter().map(probe_answer);
    let given = given.map(|answer| match unread(&answer) {
        Some(why) => Err(why.to_owned()),
        None => Ok(answer),
    });
    let given = given.collect();
    Ok((given, source(&reply)?.0.clone()))
}

/// Why nobody may use Excel now, by the text of `~/codex-runs/EXCEL-RESERVED`: a planned slot that
/// needs a quiet PC, as a timing does. Small questions may go on in any other slot.
fn reserved(slot: &str) -> Option<String> {
    let words = slot.to_lowercase();
    let quiet = words
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| ["jit", "quiet", "timing", "timings"].contains(&word));
    quiet.then(|| format!("Excel is reserved: {}", slot.trim()))
}

/// The text of the reservation. The tests have an Excel of their own, which nobody reserves.
fn slot() -> Option<String> {
    let home = std::env::var_os("HOME").filter(|_| cfg!(not(test)))?;
    std::fs::read_to_string(std::path::Path::new(&home).join("codex-runs/EXCEL-RESERVED")).ok()
}

/// Sends every question at once and waits up to `wait` for all of them together. Sends none while
/// Excel is [`reserved`].
pub fn ask(
    client: &Client,
    questions: &[Question],
    wait: Duration,
) -> Vec<Result<Reading, Failure>> {
    if let Some(why) = slot().as_deref().and_then(reserved) {
        return questions.iter().map(|_| Err(Failure::Busy(why.clone()))).collect();
    }
    let started = Instant::now();
    let sent: Vec<_> = questions
        .iter()
        .map(|question| {
            let (book, marker) = workbook(*question);
            (client.submit(Request::new("_CASE", vec![vec![Arg::SheetCase(book)]])), marker)
        })
        .collect();
    questions
        .iter()
        .zip(sent)
        .map(|(question, (handle, marker))| {
            let reply = handle?.wait_timeout(wait.saturating_sub(started.elapsed()))?;
            reading(*question, marker.as_deref(), reply)
        })
        .collect()
}

/// A stand-in for the Excel service that fails in the ways the real one has. It speaks the
/// touchstone/1 frames over a local socket, so the tests run the client the program runs.
#[cfg(test)]
pub(crate) mod pretend {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    /// What the service does with one question.
    #[derive(Clone, Debug)]
    pub enum Does {
        /// Answers with this number.
        Number(f64),
        /// Says nothing.
        Nothing,
        /// Fails the request with this code.
        Fails(&'static str),
        /// Excel ended on this call when it ran alone.
        Crashes,
        /// Excel ran past the deadline on this call.
        PastDeadline,
        /// Says it is done and has sent no answer.
        DoneWithoutAnswer,
        /// Gives the answer without the marker.
        Partial(f64),
        /// Gives an answer with the marker of another book.
        OtherBook(f64),
        /// Leaves this question; answers it with this number after the next question's answer.
        Late(f64),
        /// Ends the connection without an answer; the client connects again and sends it again.
        HangsUp,
        /// Answers without saying which Excel did.
        NoSource(f64),
        /// Answers from an Excel that started under another region.
        OtherRegion(f64),
    }

    pub struct Service {
        pub client: Client,
        /// The formulas sent, in order.
        pub asked: Arc<Mutex<Vec<String>>>,
    }

    fn read_frame(stream: &mut TcpStream) -> Option<(u8, Value)> {
        let mut size = [0u8; 4];
        stream.read_exact(&mut size).ok()?;
        let mut body = vec![0u8; u32::from_be_bytes(size) as usize];
        stream.read_exact(&mut body).ok()?;
        Some((body[0], serde_json::from_slice(&body[1..]).ok()?))
    }

    fn write_frame(stream: &mut TcpStream, kind: u8, body: &Value) {
        let text = serde_json::to_vec(body).unwrap();
        let mut frame = ((text.len() + 1) as u32).to_be_bytes().to_vec();
        frame.push(kind);
        frame.extend(text);
        let _ = stream.write_all(&frame);
    }

    /// The frames that answer request `id` for `case`.
    fn reply(id: &Value, case: &Value, does: &Does) -> Vec<(u8, Value)> {
        let number = |n: f64| json!({"ty": "n", "v": format!("{:016x}", n.to_bits()), "spill": null});
        let marker = |other: bool| {
            let sheets = case["sheets"].as_array().unwrap();
            let given = sheets[1..].last()?["cells"]["A1"]["value"].as_str()?;
            let given = if other { "0".repeat(64) } else { given.to_owned() };
            Some(json!({"ty": "t", "v": given, "spill": null}))
        };
        let answer = |n: f64, second: Option<Value>, env: &str| {
            let asked = case["probes"].as_array().unwrap().iter();
            let asked = asked.filter(|probe| probe["at"] != format!("{MARKER}!B1")).count();
            let probes: Vec<Value> = vec![number(n); asked].into_iter().chain(second).collect();
            let group = json!({"ty": "c", "o": 0, "v": [{"probes": probes}]});
            vec![(b'A', json!({"id": id, "seq": 0, "env": env, "w": "w1", "b": 1, "g": [group]})),
                (b'D', json!({"id": id, "calls": 1}))]
        };
        let failed = |reason: &str| {
            let group = json!({"ty": "x", "o": 0, "v": [{"reason": reason, "detail": ""}]});
            vec![(b'A', json!({"id": id, "seq": 0, "env": "e1", "w": "w1", "g": [group]})),
                (b'D', json!({"id": id, "calls": 1}))]
        };
        match does {
            Does::Number(n) | Does::Late(n) => answer(*n, marker(false), "e1"),
            Does::Partial(n) => answer(*n, None, "e1"),
            Does::OtherBook(n) => answer(*n, marker(true), "e1"),
            Does::OtherRegion(n) => answer(*n, marker(false), "e2"),
            Does::NoSource(n) => answer(*n, marker(false), "unknown"),
            Does::Fails(code) => vec![(b'X', json!({"id": id, "code": code, "detail": "pretend"}))],
            Does::Crashes => failed("excel-crashed"),
            Does::PastDeadline => failed("excel-deadline"),
            Does::DoneWithoutAnswer => vec![(b'D', json!({"id": id, "calls": 0}))],
            Does::Nothing | Does::HangsUp => Vec::new(),
        }
    }

    /// A service that does `script` in turn, one entry a question, and then answers every
    /// question with what `rest` says for its formula.
    pub fn service(script: Vec<Does>, rest: fn(&str) -> f64) -> Service {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        std::thread::spawn(move || {
            let mut script = VecDeque::from(script);
            let mut late: Vec<(u8, Value)> = Vec::new();
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                while let Some((kind, body)) = read_frame(&mut stream) {
                    if kind == b'H' {
                        let env = json!({"file_version": "16.0.1", "mt_calc": "off",
                            "user_culture": "en-ZA", "decimal_separator": ".",
                            "thousands_separator": " "});
                        let mut us = env.clone();
                        us["user_culture"] = json!("en-US");
                        us["thousands_separator"] = json!(",");
                        write_frame(&mut stream, b'H',
                            &json!({"v": "touchstone/1", "envs": {"e1": env, "e2": us}}));
                    }
                    if kind != b'S' {
                        continue;
                    }
                    let case = &body["groups"][0]["v"][0];
                    let formula = case["probes"][0]["formula"].as_str().unwrap().to_owned();
                    // The clock is asked beside the questions and is not one of the script.
                    let does = if formula == "=NOW()" {
                        Does::Number(46378.25)
                    } else {
                        seen.lock().unwrap().push(formula.clone());
                        script.pop_front().unwrap_or(Does::Number(rest(&formula)))
                    };
                    let frames = reply(&body["id"], case, &does);
                    if let Does::Late(_) = does {
                        late = frames;
                        continue;
                    }
                    if let Does::HangsUp = does {
                        break;
                    }
                    for (kind, body) in frames.into_iter().chain(late.drain(..)) {
                        write_frame(&mut stream, kind, &body);
                    }
                }
            }
        });
        let path = std::env::temp_dir().join(format!("cell-service-{port}.json"));
        std::fs::write(&path, json!({"host": "127.0.0.1", "port": port, "token": ""}).to_string())
            .unwrap();
        let client = Client::connect_endpoint(&path).expect("the pretend service");
        // A reconnect reads the endpoint again, so the file stays for the test's life.
        Service { client, asked }
    }
}

#[cfg(test)]
mod tests {
    use super::pretend::{Does, service};
    use super::*;

    const WAIT: Duration = Duration::from_secs(20);
    const SHORT: Duration = Duration::from_millis(300);

    fn cells() -> Map<String, Value> {
        Map::from_iter([("A1".to_owned(), Value::from("0x4000000000000000"))])
    }

    /// The outcome of one question to a service that does `does`.
    fn one(does: Does, wait: Duration) -> Result<Reading, Failure> {
        let service = service(vec![does], |_| 0.0);
        let cells = cells();
        let question = Question { cells: &cells, formula: "=A1*2" };
        ask(&service.client, &[question], wait).remove(0)
    }

    #[test]
    fn a_slot_that_needs_a_quiet_pc_keeps_every_question_back() {
        let why = reserved("JIT timing until 04:00, planning thread\n").unwrap();
        assert_eq!(why, "Excel is reserved: JIT timing until 04:00, planning thread");
        assert!(reserved("Windows tests; then a quiet PC").is_some());
        assert_eq!(reserved("Windows tests until 03:00"), None);
        assert_eq!(reserved(""), None);
    }

    #[test]
    fn an_answer_names_its_book_build_worker_threading_and_time() {
        let reading = one(Does::Number(4.0), WAIT).unwrap();
        assert_eq!(reading.answer["value"], "0x4010000000000000");
        assert_eq!(reading.book, book_sha(&cells(), "=A1*2"));
        assert!(reading.marked);
        assert_eq!(
            (reading.excel_build.as_str(), reading.worker.as_str(), reading.threading.as_str()),
            ("16.0.1", "w1", "off")
        );
        assert!(reading.answered_at.starts_with("20"));
    }

    #[test]
    fn every_way_the_service_fails_has_its_name_and_gives_no_answer() {
        assert_eq!(one(Does::Nothing, SHORT), Err(Failure::Timeout));
        assert!(matches!(one(Does::Fails("worker-down"), WAIT), Err(Failure::WorkerDown(_))));
        assert!(matches!(one(Does::Fails("excel-deadline-budget"), WAIT), Err(Failure::Busy(_))));
        assert!(matches!(one(Does::Fails("anything"), WAIT), Err(Failure::Refused(_))));
        assert!(matches!(one(Does::Crashes, WAIT), Err(Failure::ExcelEnded(_))));
        assert!(matches!(one(Does::PastDeadline, WAIT), Err(Failure::Deadline(_))));
        assert_eq!(one(Does::DoneWithoutAnswer, WAIT), Err(Failure::Partial));
        assert_eq!(one(Does::Partial(4.0), WAIT), Err(Failure::Partial));
        assert_eq!(one(Does::OtherBook(4.0), WAIT), Err(Failure::WrongBook));
        assert_eq!(one(Does::NoSource(4.0), WAIT), Err(Failure::NoSource));
    }

    #[test]
    fn a_sheet_of_formulas_is_answered_whole_or_not_at_all() {
        let formulas = [("A1".to_owned(), "=D!A1*2".to_owned()), ("A71".to_owned(), "=D!A1".to_owned())];
        let one = |does| ask_sheet(&service(vec![does], |_| 0.0).client, &cells(), &formulas, WAIT);
        let (answers, environment) = one(Does::Number(4.0)).unwrap();
        assert_eq!(answers.len(), 2);
        assert_eq!(answers[1].as_ref().unwrap()["value"], "0x4010000000000000");
        assert_eq!(environment["user_culture"], "en-ZA");
        assert_eq!(one(Does::Partial(4.0)).unwrap_err(), Failure::Partial);
        assert_eq!(one(Does::OtherBook(4.0)).unwrap_err(), Failure::WrongBook);
        assert_eq!(one(Does::NoSource(4.0)).unwrap_err(), Failure::NoSource);
        assert!(matches!(one(Does::PastDeadline).unwrap_err(), Failure::Deadline(_)));
    }

    #[test]
    fn a_late_answer_is_not_taken_for_the_next_questions() {
        let service = service(vec![Does::Late(1.0), Does::Number(2.0)], |_| 0.0);
        let cells = cells();
        let one = |formula| ask(&service.client, &[Question { cells: &cells, formula }], SHORT).remove(0);
        assert_eq!(one("=A1*2"), Err(Failure::Timeout));
        assert_eq!(one("=A1").unwrap().answer["value"], "0x4000000000000000");
    }

    #[test]
    fn a_dropped_link_is_made_again_and_the_question_answered() {
        let service = service(vec![Does::HangsUp], |_| 4.0);
        let cells = cells();
        let question = Question { cells: &cells, formula: "=A1*2" };
        let answers = ask(&service.client, &[question], WAIT);
        assert_eq!(answers[0].as_ref().unwrap().answer["value"], "0x4010000000000000");
        assert_eq!(service.asked.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_formula_has_its_workbook_to_itself_and_no_marker_where_it_would_see_it() {
        let cells = cells();
        let (book, marker) = workbook(Question { cells: &cells, formula: "=A1*2" });
        assert_eq!(book["probes"].as_array().unwrap().len(), 2);
        assert_eq!(book["sheets"][1]["cells"]["A1"]["value"], marker.unwrap());
        let (book, marker) = workbook(Question { cells: &cells, formula: "=SHEETS()" });
        assert_eq!((book["sheets"].as_array().unwrap().len(), marker), (1, None));
        let counts = Map::from_iter([("A1".to_owned(), Value::from("=SHEETS()"))]);
        assert_eq!(workbook(Question { cells: &counts, formula: "=A1" }).1, None);
    }
}
