//! A person's own agent at the workbook's door (dc-uzzx8): the protocol, the tools and what stays with the person.
#![allow(non_snake_case)]
use calc_func::UserFunction;
use calc_func::value::CalcValue;
use calc_host::{CallableProvider, CallableTable, HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::Key;
use calc_skin::query::{AgentChatOf, AgentPageOf, Query};
use calc_skin::{
    AgentAccess, AgentChat, AgentDoor, AgentPage, AgentPartBody, AgentRules, Batch, Budget, Change, Envelope, Message, ModelChange, Operation, Origin, Packet, PreviewDepth, ProposalStatus, Refusal,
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

fn let_read(person: &Connection, access: AgentAccess) {
    person.run(Operation::SetAgentRules { rules: AgentRules { access, calls: false } }).unwrap();
}

/// The door stands open, and the agent may read everything.
fn admitted(host: &SkinHost, person: &Connection) {
    doors(host);
    let_read(person, AgentAccess::Workbook);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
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
        name: params["name"].as_str().or(params["uri"].as_str()).map(str::to_owned),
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
    admitted(&host, &person);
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
    admitted(&host, &person);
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
    admitted(&host, &person);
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
    admitted(&host, &person);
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
    admitted(&host, &person);
    let plain = |body: Value| AgentMessage { body: body.to_string(), ..AgentMessage::default() };

    let (_, hello) = sent(&host, &plain(json!({
        "jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "older", "version": "1" } },
    })), true);
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(chat(&person).agent.as_deref(), Some("older"));
    assert_eq!(host.agent_message(&plain(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })), true), AgentReply::Accepted);
    let (_, tools) = sent(&host, &plain(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })), true);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 9);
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
    assert_eq!(fault(&message("resources/subscribe", json!({}))), (404, -32601));
    assert_eq!(fault(&message("tools/call", json!({ "name": "delete_everything" }))), (200, -32602));

    // The ready-made requests, which the guide for agents names one by one.
    assert_eq!(hello["result"]["capabilities"], json!({ "tools": {}, "prompts": {}, "resources": {}, "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } } }));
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
    admitted(&host, &person);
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
    admitted(&host, &person);
    assert_eq!(tool(&host, "read_macros", json!({})).unwrap()["note"], "This workbook has no macros.");
}

/// Everything the agent hears in Build only, for one workbook.
fn heard(numbers: [&str; 3], names: bool) -> Vec<String> {
    let (host, person) = workbook();
    doors(&host);
    enter(&host, &person, 1, &[(1, 1, "Salary"), (2, 1, numbers[0]), (3, 1, numbers[1]), (4, 1, numbers[2])]);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    if names {
        let_read(&person, AgentAccess::BuildOnly { names: true });
    }
    let offer = |entry: &str, range: &str| ("propose_changes", json!({ "why": "x", "changes": [{ "range": range, "enter": entry }] }));
    let mut asked = vec![
        ("look_at_workbook", json!({})),
        ("read_cells", json!({ "range": "Sheet1!A2" })),
        ("read_macros", json!({})),
        ("find_functions", json!({})),
        ("try_values", json!({ "formula": "=Sheet1!A2" })),
        ("show_page", json!({ "title": "x", "parts": [{ "value": "Sheet1!A2" }] })),
        ("try_values", json!({ "tries": [{ "Sheet1!B1": 1 }], "show": ["Sheet1!A4"] })),
        offer("=IF(A2>50000,1,NA())", "Sheet1!B1"),
        // The cell may hold this already, which can't be prepared.
        offer("50000", "Sheet1!A2"),
        offer("=A2", "Sheet1!A2"),
        offer("=1+*2", "Sheet1!B9"),
        ("wait_for_message", json!({})),
    ];
    // Guesses that couldn't be prepared count towards the most that may wait, as the others do.
    asked.extend((0..20).map(|_| offer("50000", "Sheet1!A2")));
    let heard = asked.into_iter().map(|(name, arguments)| format!("{:?}", tool(&host, name, arguments))).collect();
    let told = chat(&person).lines.iter().filter(|line| line.text.contains("could not prepare")).count();
    // The circular one is refused whatever the cells hold.
    assert_eq!(told > 1, numbers[0] == "50000");
    heard
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__an_agent_that_only_builds_hears_the_same_whatever_the_cells_hold() {
    for names in [false, true] {
        let heard_of = heard(["50000", "1", "=A2+A3"], names);
        assert_eq!(heard_of, heard(["70000", "#N/A", "=A3*2"], names));
        let all = heard_of.join(" ");
        assert_eq!(all.contains("Sheet1"), names, "{all}");
        for secret in ["50001", "Salary", "#N/A", "A1:A4"] {
            assert!(!all.contains(secret), "{secret}: {all}");
        }
        assert!(all.contains("there's a problem with this formula"), "{all}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__an_agent_with_chosen_sheets_learns_nothing_of_the_others() {
    let (host, person) = workbook();
    admitted(&host, &person);
    enter(&host, &person, 1, &[(1, 1, "7"), (1, 2, "=A1*2"), (2, 1, "=PI()")]);
    tool(&host, "propose_changes", json!({ "why": "x", "changes": [{ "add_sheet": "Pay" }, { "range": "Pay!A1", "enter": "81234" }, { "range": "Pay!A1", "define_name": "Top" }] })).unwrap();
    let proposal = chat(&person).lines.pop().unwrap().proposal.unwrap();
    person.run(Operation::Decide { proposal: proposal.id, accept: proposal.units.into_iter().map(|(id, _)| id).collect(), reject: Vec::new() }).unwrap();
    while host.advance() {}
    let first = host.with_session(SelectionCause::Open, |session| calc_skin::grid::Sheet::of(session.host().sheets()[0].id()));
    let_read(&person, AgentAccess::Sheets { sheets: vec![first] });
    let agent = host.connect(Origin::Agent { agent: "stand-in".into(), proposal: "p".into() }, WritePolicy::Propose);
    assert_eq!(agent.run(Operation::SetAgentRules { rules: AgentRules { access: AgentAccess::Workbook, calls: true } }), Err(Refusal::PolicyRefused));

    let look = tool(&host, "look_at_workbook", json!({})).unwrap();
    assert_eq!((look["sheets"].as_array().unwrap().len(), &look["names"]), (1, &json!([])), "{look}");
    let read = tool(&host, "read_cells", json!({ "range": "Sheet1!A2" })).unwrap();
    assert_eq!(read["cells"][0], json!({ "cell": "A2", "shows": "3.141592654", "entered": "=PI()", "number": std::f64::consts::PI }), "{read}");
    // A sheet that is there and one that isn't get the same answer.
    let refusal = |range: &str| tool(&host, "read_cells", json!({ "range": range })).unwrap_err().replace(range, "");
    assert_eq!(refusal("Pay!A1"), refusal("Nowhere!A1"));
    assert_eq!(refusal("Top"), refusal("Bottom"));
    for formula in ["=Pay!A1", "=Top", "=INDIRECT(\"Pay!A1\")", "=SUM(Sheet1:Pay!A1)", "='Pay'!A1+1", "=LET(a,Top,a)"] {
        let said = tool(&host, "try_values", json!({ "formula": formula })).unwrap_err();
        assert!(said.contains("beside the sheets"), "{formula}: {said}");
        let offered = tool(&host, "propose_changes", json!({ "why": "x", "changes": [{ "range": "Sheet1!C1", "enter": formula }] })).unwrap();
        assert_eq!(offered["results"], json!([]), "{formula}: {offered}");
        assert!(!offered.to_string().contains("81234"), "{offered}");
    }
    assert_eq!(tool(&host, "try_values", json!({ "formula": "=SUM(Sheet1!$A$1:B1,A:A)*2" })).unwrap()["gives"], "62.283185307179586");
    assert!(tool(&host, "read_macros", json!({})).unwrap_err().contains("Whole workbook"));
    let tried = tool(&host, "try_values", json!({ "tries": [{ "Sheet1!A1": 10 }, { "Sheet1!A1": 0.25 }], "show": ["Sheet1!B1"] })).unwrap();
    assert_eq!((&tried["tries"][0]["shows"]["Sheet1!B1"]["number"], &tried["tries"][1]["shows"]["Sheet1!B1"]["text"]), (&json!(20.0), &json!("0.5")), "{tried}");
    assert!(tool(&host, "try_values", json!({ "tries": [{ "Pay!A1": 10 }], "show": ["Sheet1!B1"] })).is_err());
    assert_eq!(tool(&host, "read_cells", json!({ "range": "Sheet1!A1" })).unwrap()["cells"][0]["shows"], "7");
    let sent = chat(&person).sent;
    assert!(sent.iter().any(|sent| sent.what == "Sheet1!A2" && sent.times == 1), "{sent:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__an_agent_finds_an_add_ins_functions_and_what_is_not_described() {
    let (host, person) = workbook();
    let mut functions = CallableTable::new();
    functions.register_provider(CallableProvider::Xll, None, "PRICE.JOB", Rc::new(Price), Some(calc_host::CallableDescriptor {
        name: "PRICE.JOB".into(), origin: "xll C:\\Add ins\\Pricing64.xll".into(), description: "The price of a job.".into(),
        parameters: vec![
            calc_host::CallableParameter { name: "hours".into(), description: "How long it takes.".into(), ..Default::default() },
            calc_host::CallableParameter { name: "risk".into(), ..Default::default() },
        ],
        ..Default::default()
    })).unwrap();
    host.set_external_functions(functions).unwrap();
    admitted(&host, &person);
    enter(&host, &person, 1, &[(1, 1, "3"), (1, 2, "=PRICE.JOB(A1)+1")]);
    let found = tool(&host, "find_functions", json!({ "text": "prices of jobs" })).unwrap();
    let one = &found["functions"][0];
    assert_eq!((&one["name"], &one["from"], &one["not_described"]), (&json!("PRICE.JOB"), &json!("the add-in Pricing64.xll"), &json!(["the argument risk"])), "{found}");
    assert_eq!(one["used_in"], json!([{ "cell": "Sheet1!B1", "formula": "=PRICE.JOB(A1)+1" }]));
    assert_eq!(tool(&host, "find_functions", json!({ "text": "weather" })).unwrap()["functions"], json!([]));
    assert_eq!(tool(&host, "look_at_workbook", json!({})).unwrap()["addins"][1], json!({ "name": "Pricing64.xll", "functions": 1 }));

    // The person allows calls.
    let call = json!({ "formula": "=PRICE.JOB(21)" });
    let said = tool(&host, "try_values", call.clone()).unwrap_err();
    assert!(said.contains("The person can allow it"), "{said}");
    person.run(Operation::SetAgentRules { rules: AgentRules { access: AgentAccess::Workbook, calls: true } }).unwrap();
    assert_eq!(tool(&host, "try_values", call).unwrap()["gives"], "42");

    // To build, an agent needs the functions and no cells.
    let_read(&person, AgentAccess::BuildOnly { names: false });
    let one = &tool(&host, "find_functions", json!({ "text": "job" })).unwrap()["functions"][0];
    assert_eq!((&one["name"], &one["used_in"]), (&json!("PRICE.JOB"), &Value::Null));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__a_page_shows_cells_and_what_they_would_show() {
    let (host, person) = workbook();
    admitted(&host, &person);
    enter(&host, &person, 1, &[
        (1, 1, "4%"), (1, 2, "1000"), (2, 1, "=A1*B1"),
        (4, 1, "Year"), (4, 2, "Cost"), (5, 1, "2027"), (5, 2, "=A2"), (6, 1, "2028"), (6, 2, "=B5*2"),
    ]);
    // The tool names the page, and the page is there, asking for nothing outside.
    let (_, tools) = sent(&host, &message("tools/list", json!({})), true);
    let tool_of_it = tools["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "show_page").unwrap();
    let address = tool_of_it["_meta"]["ui"]["resourceUri"].clone();
    let (_, listed) = sent(&host, &message("resources/list", json!({})), true);
    assert_eq!(listed["result"]["resources"][0]["uri"], address);
    let (_, page) = sent(&host, &message("resources/read", json!({ "uri": address })), true);
    let page = &page["result"]["contents"][0];
    assert_eq!((&page["mimeType"], &page["_meta"]), (&json!("text/html;profile=mcp-app"), &json!({ "ui": { "prefersBorder": true } })));
    let text = page["text"].as_str().unwrap();
    assert!(text.starts_with("<!DOCTYPE html>") && !text.contains("https://") && !text.contains("innerHTML") && !text.contains("fetch("));
    assert_eq!(sent(&host, &message("resources/read", json!({ "uri": "ui://dnacalc/other" })), true).1["error"]["code"], -32602);

    let parts = json!([{ "text": "Rent" }, { "input": "Sheet1!A1", "label": "Rate", "min": 0, "max": 0.1 }, { "value": "Sheet1!A2", "label": "Costs" },
        { "table": "Sheet1!A4:B6" }, { "chart": "Sheet1!A4:B6", "as": "bar" }]);
    let shown = tool(&host, "show_page", json!({ "window": "yours", "title": "Rent", "parts": parts })).unwrap();
    assert_eq!(shown["parts"][1], json!({ "kind": "input", "at": "Sheet1!A1", "label": "Rate", "shows": "4%", "number": 0.04, "min": 0.0, "max": 0.1 }));
    assert_eq!(shown["parts"][2]["shows"], "40");
    assert_eq!(shown["parts"][3]["rows"], json!([["Year", "Cost"], [{ "n": "2027" }, { "n": "40" }], [{ "n": "2028" }, { "n": "80" }]]));
    assert_eq!((&shown["parts"][4]["labels"], &shown["parts"][4]["lines"]), (&json!(["2027", "2028"]), &json!([{ "name": "Cost", "points": [40.0, 80.0], "texts": ["40", "80"] }])));

    // What a person types on the page is read as the workbook would, and nothing is written.
    for set in [json!({ "Sheet1!A1": "5%" }), json!({ "Sheet1!A1": 0.05 })] {
        let tried = tool(&host, "show_page", json!({ "window": "yours", "title": "Rent", "parts": parts, "set": set })).unwrap();
        assert_eq!((&tried["trying"], &tried["parts"][1]["shows"], &tried["parts"][2]["shows"]), (&json!(true), &json!("5%"), &json!("50")), "{tried}");
        assert_eq!(tried["parts"][4]["lines"][0]["points"], json!([50.0, 100.0]));
    }
    assert_eq!(tool(&host, "read_cells", json!({ "range": "Sheet1!A2" })).unwrap()["cells"][0]["shows"], "40");
    let refused = |parts: Value, set: Value| tool(&host, "show_page", json!({ "window": "yours", "title": "x", "parts": parts, "set": set })).unwrap_err();
    assert!(refused(json!([{ "input": "Sheet1!A2" }]), json!({})).contains("holds a formula"));
    assert!(refused(json!([{ "value": "Sheet1!A2" }]), json!({ "Sheet1!A1": "=1+1" })).contains("not a formula"));
    assert!(refused(json!([{ "chart": "Sheet1!A4:A4" }]), json!({})).contains("no numbers"));
    assert!(refused(json!([{ "value": "Sheet1!A2", "text": "x" }]), json!({})).contains("exactly one"));

    // What was tried becomes a proposal, a number without a detour over text.
    let offered = tool(&host, "propose_changes", json!({ "why": "Tried", "changes": [{ "range": "Sheet1!A1", "enter": 0.05 }] })).unwrap();
    assert_eq!(offered["results"][0]["after"], "50", "{offered}");
    let_read(&person, AgentAccess::Sheets { sheets: Vec::new() });
    assert!(refused(json!([{ "value": "Sheet1!A2" }]), json!({})).contains("There is no range"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__a_page_beside_the_workbook_shows_the_person_what_the_agent_may_not_read() {
    let (host, person) = workbook();
    doors(&host);
    enter(&host, &person, 1, &[(1, 1, "4%"), (1, 2, "1000"), (2, 1, "=A1*B1")]);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    let page = |tried: Option<Vec<(String, String)>>| AgentPageOf::decode(person.ask(AgentPageOf { tried }.request(), BUDGET).unwrap()).unwrap().body;
    assert_eq!(page(None), None);
    let parts = json!([{ "input": "Sheet1!A1", "label": "Rate" }, { "value": "Sheet1!A2" }, { "input": "Sheet1!A2" }, { "value": "Nowhere!A1" }]);
    let heard = tool(&host, "show_page", json!({ "title": "Rent", "window": "yours", "parts": parts })).unwrap();
    assert_eq!(heard, json!({ "title": "Rent", "beside_the_workbook": true }));
    assert!(chat(&person).sent.is_empty());

    let entries = |page: &AgentPage| page.tried.iter().map(|one| (one.place.clone(), one.entry.clone())).collect::<Vec<_>>();
    let shown = page(None).unwrap();
    let number = shown.number;
    let text = |page: &AgentPage, at: usize| match &page.parts[at].body {
        AgentPartBody::Value { cell } | AgentPartBody::Input { cell, .. } => cell.text.clone(),
        AgentPartBody::Missing { reason } => reason.clone(),
        other => format!("{other:?}"),
    };
    assert_eq!((text(&shown, 0), text(&shown, 1)), ("4%".into(), "40".into()));
    assert!(text(&shown, 2).contains("holds a formula") && text(&shown, 3).contains("There is no range"));
    let tried = vec![("Sheet1!A1".to_owned(), "5%".to_owned())];
    let other = page(Some(tried.clone())).unwrap();
    assert_eq!((text(&other, 1), entries(&other), other.trouble), ("50".into(), tried, None));
    assert!(page(Some(vec![("Sheet1!A1".into(), "=1+1".into())])).unwrap().trouble.unwrap().contains("not a formula"));

    // It follows the workbook, and an agent that may read hears what it shows.
    enter(&host, &person, 2, &[(1, 2, "2000")]);
    assert_eq!(text(&page(None).unwrap(), 1), "80");
    let_read(&person, AgentAccess::Workbook);
    assert!(tool(&host, "show_page", json!({ "title": "Rent", "parts": parts })).unwrap_err().contains("holds a formula"));
    tool(&host, "show_page", json!({ "title": "Rent", "parts": [{ "value": "Sheet1!A2" }], "set": { "Sheet1!A1": 0.1 } })).unwrap();
    let began = page(None).unwrap();
    assert!(began.number > number);
    assert_eq!((text(&began, 0), entries(&began)), ("200".into(), vec![("Sheet1!A1".into(), "0.1".into())]));
    person.run(Operation::CloseAgentPage).unwrap();
    assert_eq!(page(None), None);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_uzzx8__a_page_compares_cases_shows_a_list_as_a_board_and_says_what_happened() {
    let (host, person) = workbook();
    doors(&host);
    enter(&host, &person, 1, &[
        (1, 1, "4%"), (1, 2, "1000"), (2, 1, "=A1*B1"),
        (4, 1, "Job"), (4, 2, "Stage"), (4, 3, "Price"), (5, 1, "Roof"), (5, 2, "Open"), (5, 3, "=A2"),
        (6, 1, "Gate"), (6, 2, "Done"), (6, 3, "7"), (7, 1, "Wall"), (7, 2, "Open"), (7, 3, "9"),
    ]);
    person.run(Operation::AdmitAgent { admit: true }).unwrap();
    let parts = json!([
        { "compare": [{ "value": "Sheet1!A2", "label": "Costs" }], "cases": [{ "name": "Higher", "set": { "Sheet1!A1": "6%" } }, { "name": "Larger", "set": { "Sheet1!B1": 2000 } }] },
        { "board": "Sheet1!A4:C7", "lanes": "stage" },
        { "record": true },
    ]);
    // An agent that may not read hears nothing of it, also not that a part can't be shown.
    let wrong = json!([{ "board": "Sheet1!A4:C7", "lanes": "Nowhere" }]);
    for parts in [&parts, &wrong] {
        assert_eq!(tool(&host, "show_page", json!({ "title": "Jobs", "parts": parts })).unwrap(), json!({ "title": "Jobs", "beside_the_workbook": true }));
    }
    assert!(chat(&person).sent.is_empty());
    let page = |tried: Option<Vec<(String, String)>>| AgentPageOf::decode(person.ask(AgentPageOf { tried }.request(), BUDGET).unwrap()).unwrap().body.unwrap();
    assert!(matches!(&page(None).parts[0].body, AgentPartBody::Missing { reason } if reason.contains("The columns are Job, Stage, Price")));

    let_read(&person, AgentAccess::Workbook);
    assert!(tool(&host, "show_page", json!({ "title": "Jobs", "parts": wrong })).unwrap_err().contains("There is no column Nowhere"));
    tool(&host, "propose_changes", json!({ "why": "Raise the rate", "changes": [{ "range": "Sheet1!A1", "enter": 0.05 }] })).unwrap();
    let shown = tool(&host, "show_page", json!({ "window": "yours", "title": "Jobs", "parts": parts })).unwrap();
    assert_eq!(shown["parts"][0]["cases"], json!([{ "name": "Workbook", "set": {} }, { "name": "Higher", "set": { "Sheet1!A1": "6%" } }, { "name": "Larger", "set": { "Sheet1!B1": "2000" } }]));
    assert_eq!(shown["parts"][0]["rows"], json!([{ "at": "Sheet1!A2", "label": "Costs", "cells": ["40", "60", "80"] }]));
    assert_eq!(shown["parts"][1]["lanes"], json!([
        { "name": "Open", "count": 2, "cards": [{ "title": "Roof", "facts": [["Price", "40"]] }, { "title": "Wall", "facts": [["Price", "9"]] }] },
        { "name": "Done", "count": 1, "cards": [{ "title": "Gate", "facts": [["Price", "7"]] }] },
    ]));
    assert_eq!(shown["parts"][2]["offered"], json!([{ "why": "Raise the rate", "accepted": 0, "dismissed": 0, "waiting": 1 }]));

    // What the person tries holds in every case that says nothing else of that cell.
    tool(&host, "show_page", json!({ "window": "dnacalc", "title": "Jobs", "parts": parts })).unwrap();
    let tried = page(Some(vec![("Sheet1!B1".into(), "3000".into())]));
    let AgentPartBody::Compare { cases, rows } = &tried.parts[0].body else { panic!("{tried:?}") };
    assert_eq!((cases[0].name.as_str(), rows[0].cells.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>()), ("What you try", vec!["120", "180", "80"]));
}
