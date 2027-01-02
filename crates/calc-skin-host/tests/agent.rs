//! A person's own agent at the workbook's door (dc-uzzx8): the protocol, the tools and what stays with the person.
#![allow(non_snake_case)]
use calc_func::UserFunction;
use calc_func::value::CalcValue;
use calc_host::{CallableProvider, CallableTable, HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::Key;
use calc_skin::query::{AgentChatOf, Query};
use calc_skin::{
    AgentChat, AgentDoor, Batch, Budget, Change, Envelope, Message, ModelChange, Operation, Origin, Packet, PreviewDepth, ProposalStatus, Refusal,
    SelectionCause, ViewId, WorkbookPort, WorkbookReply, WorkbookRequest, WritePolicy,
};
use calc_skin_host::{AgentMessage, AgentReply, Connection, SkinHost};
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
#[allow(dead_code)]
mod vba_project;

const MACROS: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
const GUIDE: &str = include_str!("../../../docs/user/agents.md");
const DOOR_GUIDE: &str = include_str!("../../../docs/user/your-own-agent.md");

const BUDGET: Budget = Budget { cells: 65_536, nodes: 65_536, edges: 65_536, bytes: 4 * 1024 * 1024, millis: 1_000 };

fn workbook() -> (SkinHost, Connection) {
    opened(blank_package())
}

fn opened(package: Vec<u8>) -> (SkinHost, Connection) {
    let session = HostSession::open(Arc::new(MemorySource::new(package)), &OpenPolicy::default(), HostOptions {
        locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default()
    }).unwrap();
    let host = SkinHost::new(session);
    let person = host.connect(Origin::User { view: ViewId("agentic".into()) }, WritePolicy::Commit);
    person.welcome().unwrap();
    (host, person)
}

fn doors(host: &SkinHost) {
    let made = Cell::new(0);
    host.offer_agent_door(Rc::new(move || {
        made.set(made.get() + 1);
        Ok(format!("http://127.0.0.1:1/agent/{}", made.get()))
    }));
}

fn chat(person: &Connection) -> AgentChat {
    AgentChatOf::decode(person.ask(AgentChatOf {}.request(), BUDGET).unwrap()).unwrap().body
}

fn enter(host: &SkinHost, person: &Connection, id: u32, cells: &[(u32, u32, &str)]) {
    let sheet = host.with_session(SelectionCause::Open, |session| calc_skin::grid::Sheet::of(session.host().sheets()[0].id()));
    person.commit(Batch {
        id: id.to_string(), workbook: None, base: None, expects: Vec::new(), selection_seq: None, label: None,
        changes: cells.iter().map(|(row, column, text)| {
            Change::Model(ModelChange::Enter { at: Key(sheet.0, sheet.1, *row, *column), text: (*text).into(), over: false })
        }).collect(),
    }).unwrap();
    while host.advance() {}
}

fn message(method: &str, params: Value) -> AgentMessage {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "stand-in" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    AgentMessage {
        version: Some("2026-07-28".into()),
        method: Some(method.into()),
        name: params["name"].as_str().map(str::to_owned),
        body: json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string(),
    }
}

fn sent(host: &SkinHost, message: &AgentMessage, last: bool) -> (u16, Value) {
    match host.agent_message(message, last) {
        AgentReply::Answer(status, body) => (status, serde_json::from_str(&body).unwrap()),
        other => panic!("{other:?}"),
    }
}

/// The tool's result, or its refusal in words.
fn tool(host: &SkinHost, name: &str, arguments: Value) -> Result<Value, String> {
    let (status, reply) = sent(host, &message("tools/call", json!({ "name": name, "arguments": arguments })), true);
    assert_eq!((status, &reply["result"]["resultType"]), (200, &json!("complete")), "{reply}");
    if reply["result"]["isError"] == true {
        return Err(reply["result"]["content"][0]["text"].as_str().unwrap().into());
    }
    Ok(reply["result"]["structuredContent"].clone())
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__the_door_is_the_persons_and_each_opening_has_its_own_address() {
    let (host, person) = workbook();
    let look = message("tools/call", json!({ "name": "look_at_workbook" }));
    assert_eq!(chat(&person).door, AgentDoor::Unavailable);
    assert!(matches!(person.run(Operation::AdmitAgent { admit: true }), Err(Refusal::NotAvailableHere { .. })));
    doors(&host);
    assert_eq!(chat(&person).door, AgentDoor::Closed);
    assert_eq!(host.agent_message(&look, true), AgentReply::Refused);
    let agent = host.connect(Origin::Agent { agent: "stand-in".into(), proposal: "p".into() }, WritePolicy::Propose);
    assert_eq!(agent.run(Operation::AdmitAgent { admit: true }), Err(Refusal::PolicyRefused));

    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    assert_eq!(chat(&person).door, AgentDoor::Open { address: "http://127.0.0.1:1/agent/1".into() });
    assert_eq!(sent(&host, &look, true).0, 200);
    assert_eq!(chat(&person).agent.as_deref(), Some("stand-in"));
    person.run(Operation::AdmitAgent { admit: false }).unwrap();
    assert_eq!((host.agent_door(), chat(&person).agent), (None, None));
    assert_eq!(host.agent_message(&look, true), AgentReply::Refused);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    assert_eq!(host.agent_door().as_deref(), Some("http://127.0.0.1:1/agent/2"));

    // Another workbook in the same window is not the one the person opened the door of.
    person.run(Operation::Say { text: "About the first workbook".into() }).unwrap();
    let opened = person.handle(Packet {
        envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Open { name: "Other.xlsx".into() })), bytes: Some(blank_package()),
    });
    assert!(matches!(opened.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{opened:?}");
    assert_eq!(chat(&person), AgentChat { door: AgentDoor::Closed, ..AgentChat::default() });
    assert_eq!(host.agent_message(&look, true), AgentReply::Refused);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__an_agent_reads_and_proposes_and_only_the_person_writes() {
    let (host, person) = workbook();
    doors(&host);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    enter(&host, &person, 1, &[(1, 1, "Item"), (1, 2, "Cost"), (2, 1, "Desk"), (2, 2, "100"), (3, 1, "Lamp"), (3, 2, "20"), (4, 2, "=SUM(B2:B3)")]);

    let seen = tool(&host, "look_at_workbook", json!({})).unwrap();
    assert_eq!((&seen["sheets"][0]["name"], &seen["sheets"][0]["used"]), (&json!("Sheet1"), &json!("A1:B4")), "{seen}");
    let read = tool(&host, "read_cells", json!({ "range": "Sheet1!B2:B4" })).unwrap();
    assert_eq!(read["cells"], json!([
        { "cell": "B2", "shows": "100" }, { "cell": "B3", "shows": "20" }, { "cell": "B4", "shows": "120", "entered": "=SUM(B2:B3)" },
    ]));

    let before = person.ask(calc_skin::WorkbookQuery::Summary, BUDGET).unwrap().stamp.model;
    let offered = tool(&host, "propose_changes", json!({
        "why": "Add 15% tax beside each cost.",
        "changes": [
            { "range": "Sheet1!C1", "enter": "With tax" }, { "range": "Sheet1!C2:C3", "enter": "=B2*1.15" },
            { "range": "Sheet1!B2", "enter": "200" }, { "range": "Sheet1!B2:B3", "define_name": "Costs" },
        ],
    })).unwrap();
    assert!(offered["writes"].as_array().unwrap().contains(&json!({ "cell": "Sheet1!C3", "before": null, "after": "=B3*1.15" })), "{offered}");
    assert!(offered["results"].as_array().unwrap().contains(&json!({ "cell": "Sheet1!B4", "before": "120", "after": "220" })), "{offered}");
    assert_eq!(person.ask(calc_skin::WorkbookQuery::Summary, BUDGET).unwrap().stamp.model, before);

    let line = chat(&person).lines.pop().unwrap();
    assert_eq!((line.agent.as_deref(), line.text.as_str()), (Some("stand-in"), "Add 15% tax beside each cost."));
    let proposal = line.proposal.unwrap();
    let units: Vec<_> = proposal.units.iter().map(|(id, _)| id.clone()).collect();
    let preview = person.handle(Packet {
        envelope: Envelope::new(2, Message::WorkbookRequest(WorkbookRequest::PreviewProposal {
            proposal: proposal.id.clone(), units: units.clone(), depth: PreviewDepth::WithEffects { budget: BUDGET },
        })), bytes: None,
    });
    assert!(matches!(preview.envelope.message, Message::WorkbookReply(WorkbookReply::Preview(preview)) if preview.refusal.is_none()));
    person.run(Operation::Decide { proposal: proposal.id, accept: units, reject: Vec::new() }).unwrap();
    while host.advance() {}
    assert_eq!(chat(&person).lines.pop().unwrap().proposal.unwrap().units[0].1, ProposalStatus::Accepted);
    let read = tool(&host, "read_cells", json!({ "range": "Costs" })).unwrap();
    assert_eq!(read["cells"][0]["shows"], "200");
    let news = tool(&host, "wait_for_message", json!({})).unwrap();
    assert_eq!(news["news"][0]["decision"], "accepted", "{news}");

    // A sheet and what is on it are one proposal.
    let offered = tool(&host, "propose_changes", json!({
        "why": "A place for the rates.",
        "changes": [{ "add_sheet": "Tax rates" }, { "range": "'Tax rates'!A1", "enter": "15%" }],
    })).unwrap();
    assert_eq!(offered["writes"][0]["cell"], "'Tax rates'!A1", "{offered}");
    assert_eq!(chat(&person).lines.pop().unwrap().proposal.unwrap().units.len(), 2);
    for (arguments, words) in [
        (json!({ "why": "", "changes": [{ "range": "A1", "enter": "1" }] }), "Say in why"),
        (json!({ "why": "x", "changes": [] }), "Give 1 to"),
        (json!({ "why": "x", "changes": [{ "range": "Nowhere!A1", "enter": "1" }] }), "There is no range Nowhere!A1"),
        (json!({ "why": "x", "changes": [{ "range": "A1", "enter": "1", "clear": true }] }), "exactly one"),
        (json!({ "why": "x", "changes": [{ "range": "Sheet1!A1", "enter": "Item" }] }), "reversible model change"),
    ] {
        let said = tool(&host, "propose_changes", arguments).unwrap_err();
        assert!(said.contains(words), "{said}");
    }
}

/// An add-in's function that gives back twice its argument.
#[derive(Debug)]
struct Price;

impl UserFunction for Price {
    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        Ok(CalcValue::number(arguments[0].as_number().ok_or("a number")? * 2.0))
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__a_proposal_says_that_results_through_an_add_in_are_not_known() {
    let (host, person) = workbook();
    let mut functions = CallableTable::new();
    functions.register_provider(CallableProvider::Xll, None, "PRICE.JOB", Rc::new(Price), None).unwrap();
    host.set_external_functions(functions).unwrap();
    doors(&host);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    enter(&host, &person, 1, &[
        (1, 1, "3"), (1, 2, "=PRICE.JOB(A1)"), (1, 3, "=B1+1"), (1, 4, "=IFERROR(B1,0)+A1"),
        (2, 1, "5"), (2, 2, "=A2*2"),
    ]);
    assert_eq!(tool(&host, "read_cells", json!({ "range": "Sheet1!C1:D1" })).unwrap()["cells"][1]["shows"], "9");
    let offer = |range: &str, text: &str| tool(&host, "propose_changes", json!({
        "why": "Another input.", "changes": [{ "range": range, "enter": text }],
    })).unwrap();
    for (range, text) in [("Sheet1!A1", "4"), ("Sheet1!E1", "=PRICE.JOB(7)"), ("Sheet1!E1", "=SUM(MAP(A1:A2,LAMBDA(x,PRICE.JOB(x))))")] {
        let offered = offer(range, text);
        assert_eq!(offered["note"], "The results are known only after the person accepts.", "{offered}");
        assert_eq!((offered["writes"].as_array().unwrap().len(), &offered["results"]), (1, &json!([])), "{offered}");
    }
    // What no add-in calculates is known, and the rest is said to be open.
    let offered = offer("Sheet1!E2", "=B2*3");
    assert_eq!((&offered["note"], &offered["results"][0]["after"]), (&Value::Null, &json!("30")), "{offered}");
    assert!(offered["warnings"][0].as_str().unwrap().contains("Others may change too"), "{offered}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_8ic61__an_agent_proposes_a_number_format_with_the_formulas_it_is_for() {
    let (host, person) = workbook();
    doors(&host);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    enter(&host, &person, 1, &[(1, 2, "Sales"), (2, 2, "335"), (3, 2, "665"), (4, 2, "=SUM(B2:B3)")]);
    let accept = || {
        let proposal = chat(&person).lines.pop().unwrap().proposal.unwrap();
        let units = proposal.units.into_iter().map(|(id, _)| id).collect();
        person.run(Operation::Decide { proposal: proposal.id, accept: units, reject: Vec::new() })
    };

    let offered = tool(&host, "propose_changes", json!({
        "why": "Add each region's share as a percentage.",
        "changes": [
            { "range": "Sheet1!C1", "enter": "Share" }, { "range": "Sheet1!C2:C3", "enter": "=B2/B$4" },
            { "range": "Sheet1!C2:C3", "number_format": "0.0%" }, { "range": "Sheet1!B2:B4", "number_format": "#,##0.00" },
        ],
    })).unwrap();
    assert!(offered["number_formats"].as_array().unwrap().contains(&json!({ "range": "Sheet1!C2:C3", "after": "0.0%" })), "{offered}");
    assert!(offered["results"].as_array().unwrap().contains(&json!({ "cell": "Sheet1!C2", "before": "", "after": "0.335" })), "{offered}");
    accept().unwrap();
    while host.advance() {}
    let read = tool(&host, "read_cells", json!({ "range": "Sheet1!B2:C3" })).unwrap();
    let shown: Vec<_> = read["cells"].as_array().unwrap().iter().map(|cell| cell["shows"].as_str().unwrap()).collect();
    assert_eq!(shown, ["335.00", "33.5%", "665.00", "66.5%"], "{read}");

    // A format alone still stands after an edit elsewhere, and a new sheet's cells can be formatted too.
    tool(&host, "propose_changes", json!({ "why": "Whole percentages.", "changes": [{ "range": "Sheet1!C2:C3", "number_format": "0%" }] })).unwrap();
    enter(&host, &person, 2, &[(9, 9, "Elsewhere")]);
    accept().unwrap();
    tool(&host, "propose_changes", json!({ "why": "A rate.", "changes": [
        { "add_sheet": "Rates" }, { "range": "Rates!A1", "enter": "0.155" }, { "range": "Rates!A1", "number_format": "0.0%" },
    ] })).unwrap();
    accept().unwrap();
    while host.advance() {}
    for (range, shows) in [("Sheet1!C2", "34%"), ("Rates!A1", "15.5%")] {
        assert_eq!(tool(&host, "read_cells", json!({ "range": range })).unwrap()["cells"][0]["shows"], shows);
    }
    // Each step is an Undo of its own: the format, what the sheet holds, the sheet.
    let sheets = || tool(&host, "look_at_workbook", json!({})).unwrap()["sheets"].as_array().unwrap().len();
    let rate = || tool(&host, "read_cells", json!({ "range": "Rates!A1" })).unwrap()["cells"].clone();
    person.run(Operation::Undo).unwrap();
    assert_eq!(rate()[0]["shows"], "0.155");
    person.run(Operation::Undo).unwrap();
    assert_eq!((rate(), sheets()), (json!([]), 2));
    person.run(Operation::Undo).unwrap();
    assert_eq!(sheets(), 1);
    for _ in 0..3 {
        person.run(Operation::Redo).unwrap();
    }
    assert_eq!(rate()[0]["shows"], "15.5%");
    let said = tool(&host, "propose_changes", json!({ "why": "x", "changes": [{ "range": "Sheet1!A1", "number_format": "" }] })).unwrap_err();
    assert!(said.contains("such as 0.0%"), "{said}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__a_waiting_agent_hears_the_person_once_and_can_ask_again() {
    let (host, person) = workbook();
    doors(&host);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    let wait = message("tools/call", json!({ "name": "wait_for_message", "arguments": { "seconds": 9 } }));
    assert_eq!(host.agent_message(&wait, false), AgentReply::Later { seconds: 9 });
    assert!(chat(&person).listening);
    let watch = person.watch(AgentChatOf {}.request(), BUDGET).unwrap();
    let _ = watch;
    while person.next_frame().unwrap().is_some() {}
    // Waiting on is no news for the page.
    assert_eq!(host.agent_message(&wait, false), AgentReply::Later { seconds: 9 });
    assert!(person.next_frame().unwrap().is_none());

    person.run(Operation::Say { text: " Add up the costs ".into() }).unwrap();
    assert!(person.next_frame().unwrap().is_some());
    let news = sent(&host, &wait, false).1["result"]["structuredContent"].clone();
    assert_eq!(news["news"][0]["person_said"], "Add up the costs");
    assert!(!chat(&person).listening);
    assert_eq!(host.agent_message(&wait, false), AgentReply::Later { seconds: 9 });
    assert_eq!(tool(&host, "wait_for_message", json!({})).unwrap()["news"], json!([]));
    assert_eq!(tool(&host, "wait_for_message", json!({ "after": 0 })).unwrap()["news"][0]["person_said"], "Add up the costs");
    tool(&host, "say", json!({ "text": "Done." })).unwrap();
    let said: Vec<_> = chat(&person).lines.into_iter().map(|line| (line.agent, line.text)).collect();
    assert_eq!(said, [(None, "Add up the costs".into()), (Some("stand-in".to_owned()), "Done.".to_owned())]);
    // Its own words are not news to it.
    assert_eq!(tool(&host, "wait_for_message", json!({})).unwrap()["news"], json!([]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__both_generations_of_the_protocol_are_spoken() {
    let (host, person) = workbook();
    doors(&host);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    let plain = |body: Value| AgentMessage { body: body.to_string(), ..AgentMessage::default() };

    let (_, hello) = sent(&host, &plain(json!({
        "jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "older", "version": "1" } },
    })), true);
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(chat(&person).agent.as_deref(), Some("older"));
    assert_eq!(host.agent_message(&plain(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })), true), AgentReply::Accepted);
    let (_, tools) = sent(&host, &plain(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })), true);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 6);
    assert!(tools["result"].get("resultType").is_none());

    let (_, found) = sent(&host, &message("server/discover", json!({})), true);
    assert_eq!(found["result"]["supportedVersions"], json!(["2026-07-28"]));
    let list = message("tools/list", json!({}));
    assert_eq!(sent(&host, &list, true).1["result"]["cacheScope"], "private");
    let fault = |message: &AgentMessage| {
        let (status, reply) = sent(&host, message, true);
        (status, reply["error"]["code"].as_i64().unwrap())
    };
    assert_eq!(fault(&AgentMessage { method: Some("tools/call".into()), ..list.clone() }), (400, -32020));
    assert_eq!(fault(&AgentMessage { version: None, ..list.clone() }), (400, -32020));
    let later = AgentMessage { version: Some("2030-01-01".into()), body: list.body.replace("2026-07-28", "2030-01-01"), ..list };
    assert_eq!(fault(&later), (400, -32022));
    assert_eq!(fault(&message("resources/list", json!({}))), (404, -32601));
    assert_eq!(fault(&message("tools/call", json!({ "name": "delete_everything" }))), (200, -32602));

    // The ready-made requests, which the guide for agents names one by one.
    assert_eq!(hello["result"]["capabilities"], json!({ "tools": {}, "prompts": {} }));
    let (_, older) = sent(&host, &plain(json!({ "jsonrpc": "2.0", "id": 2, "method": "prompts/list" })), true);
    let (_, listed) = sent(&host, &message("prompts/list", json!({})), true);
    assert_eq!(older["result"]["prompts"], listed["result"]["prompts"]);
    assert_eq!((&listed["result"]["cacheScope"], &listed["result"]["resultType"]), (&json!("private"), &json!("complete")));
    for prompt in listed["result"]["prompts"].as_array().unwrap() {
        let name = prompt["name"].as_str().unwrap();
        assert!(GUIDE.contains(&format!("| `{name}` | {} |", prompt["title"].as_str().unwrap())), "docs/user/agents.md does not name {name}");
        let (_, asked) = sent(&host, &message("prompts/get", json!({ "name": name, "arguments": { "goal": "add a tax" } })), true);
        let text = asked["result"]["messages"][0]["content"]["text"].as_str().unwrap();
        assert_eq!(text.ends_with("What I want: add a tax"), prompt.get("arguments").is_some(), "{text}");
    }
    let list = sent(&host, &message("tools/list", json!({})), true).1;
    for tool in list["result"]["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(DOOR_GUIDE.contains(&format!("| `{name}` |")), "docs/user/your-own-agent.md does not name {name}");
    }
    assert_eq!(fault(&message("prompts/get", json!({ "name": "format_my_disk" }))), (200, -32602));
    assert_eq!(fault(&AgentMessage { body: "{".into(), ..AgentMessage::default() }), (400, -32700));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__an_agent_reads_the_macros_and_nothing_runs() {
    let code = "Public total As Double\n\nPrivate Static Sub Fill(rows As Long)\n    Set cell = Range(\"A1\")\n    cell.Value = 1\nEnd Sub\n\n\
        Property Get Rate() As Double\nEnd Property\nProperty Let Rate(value As Double)\nEnd Property\n";
    let (host, person) = opened(vba_project::minimal_control(&vba_project::replace_sources(MACROS, &[
        ("Module1", code), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", ""),
    ])));
    doors(&host);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    let all = tool(&host, "read_macros", json!({})).unwrap();
    assert_eq!(all["macro_security"], "Off");
    let module = all["modules"].as_array().unwrap().iter().find(|module| module["module"] == "Module1").unwrap();
    assert_eq!(module["procedures"], json!(["Fill", "Rate"]), "{all}");
    let read = tool(&host, "read_macros", json!({ "module": "module1" })).unwrap();
    assert_eq!(read["module"], "Module1");
    let read = read["code"].as_str().unwrap();
    assert!(read.contains("cell.Value = 1") && !read.contains("Attribute VB_Name"), "{read}");
    assert!(tool(&host, "read_macros", json!({ "module": "Nowhere" })).unwrap_err().contains("There is no module Nowhere"));

    let (host, person) = workbook();
    doors(&host);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    assert_eq!(tool(&host, "read_macros", json!({})).unwrap()["note"], "This workbook has no macros.");
}
