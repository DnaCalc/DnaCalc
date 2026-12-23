//! The contract handshake over packets (UI_PLAN U0.01, dc-gu3wk): what a connection refuses before a Hello,
//! what two versions settle on, and what a refused client cannot change.

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::Query;
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost, WireSession};
use std::sync::Arc;

const BUDGET: Budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1024 * 1024, millis: 10_000 };

fn workbook() -> (SkinHost, Sheet) {
    let session =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    (SkinHost::new(session), sheet)
}

fn user() -> Origin {
    Origin::User { view: ViewId("classic".into()) }
}

fn send(page: &Connection, request: u64, message: WorkbookRequest, bytes: Option<Vec<u8>>) -> Message {
    let reply = page.handle(Packet { envelope: Envelope::new(request, Message::WorkbookRequest(message)), bytes });
    assert_eq!(reply.envelope.request, request);
    reply.envelope.message
}

fn hello(page: &Connection, major: u32, minor: u32, features: &[&str]) -> Message {
    let features = features.iter().map(|name| (*name).to_owned()).collect();
    send(page, 1, WorkbookRequest::Hello { major, minor, features }, None)
}

/// The workbook's stamp, read on the typed route, which needs no Hello.
fn stamp(page: &Connection) -> Stamp {
    page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp
}

/// Every kind of request that could change the workbook or what the page is sent.
fn writes(sheet: Sheet, at: Stamp) -> Vec<(WorkbookRequest, Option<Vec<u8>>)> {
    vec![
        (WorkbookRequest::Open { name: "Other.xlsx".into() }, Some(blank_package())),
        (WorkbookRequest::Run(Operation::ToggleGridlines { workbook: at.workbook, sheet }), None),
        (WorkbookRequest::Run(Operation::Undo), None),
        (
            WorkbookRequest::Watch {
                query: WorkbookQuery::Cells {
                    interest: Interest::Area(Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 4, 4))),
                },
                budget: BUDGET,
            },
            None,
        ),
        (WorkbookRequest::Ask { query: WorkbookQuery::Summary, budget: BUDGET }, None),
    ]
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_request_before_hello_is_refused_and_changes_nothing() {
    let (host, sheet) = workbook();
    let page = host.connect(user(), WritePolicy::Commit);
    let before = stamp(&page);
    for (number, (request, bytes)) in writes(sheet, before).into_iter().enumerate() {
        assert_eq!(
            send(&page, number as u64 + 1, request, bytes),
            Message::Failure(Refusal::HelloRequired { major: CONTRACT_MAJOR, minor: CONTRACT_MINOR })
        );
    }
    assert_eq!(stamp(&page), before);
    assert!(page.agreement().is_none());
    // Nothing is published to a client that has not said Hello.
    assert!(page.next_packets().unwrap().is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn another_major_is_refused_before_any_edit() {
    let (host, sheet) = workbook();
    let page = host.connect(user(), WritePolicy::Commit);
    let before = stamp(&page);
    assert_eq!(
        hello(&page, CONTRACT_MAJOR + 1, 0, &[]),
        Message::Failure(Refusal::ContractMismatch { expected: CONTRACT_MAJOR, received: CONTRACT_MAJOR + 1 })
    );
    for (number, (request, bytes)) in writes(sheet, before).into_iter().enumerate() {
        assert!(matches!(
            send(&page, number as u64 + 2, request, bytes),
            Message::Failure(Refusal::HelloRequired { .. })
        ));
    }
    assert_eq!(stamp(&page), before);

    // A refused Hello also ends an agreement the connection had.
    assert!(matches!(hello(&page, CONTRACT_MAJOR, CONTRACT_MINOR, &[]), Message::WorkbookReply(WorkbookReply::Welcome { .. })));
    assert!(matches!(hello(&page, 0, 9, &[]), Message::Failure(Refusal::ContractMismatch { received: 0, .. })));
    assert!(page.agreement().is_none());
    assert!(matches!(
        send(&page, 9, WorkbookRequest::Run(Operation::Undo), None),
        Message::Failure(Refusal::HelloRequired { .. })
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn framing_major_and_missing_hello_are_three_different_refusals() {
    let wire = WireSession::open_blank(HostOptions::default()).unwrap();
    let before = wire.host().with_session(SelectionCause::Open, |session| session.host().skin_stamp());
    let failure = |control: String| {
        let out = wire.handle_text(&control, None);
        assert_eq!(out.len(), 1, "a refused client is sent its refusal and nothing else");
        match decode(out[0].0.as_bytes(), None).unwrap().envelope.message {
            Message::Failure(reason) => reason,
            other => panic!("expected a refusal, got {other:?}"),
        }
    };
    let undo = Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Run(Operation::Undo)));

    let mut framed = serde_json::to_value(&undo).unwrap();
    framed["schema"] = (SCHEMA_VERSION + 1).into();
    let framing = failure(framed.to_string());
    assert_eq!(framing, Refusal::SchemaMismatch { expected: SCHEMA_VERSION, received: SCHEMA_VERSION + 1 });

    let missing = failure(serde_json::to_string(&undo).unwrap());
    assert_eq!(missing, Refusal::HelloRequired { major: CONTRACT_MAJOR, minor: CONTRACT_MINOR });

    let other = Envelope::new(
        2,
        Message::WorkbookRequest(WorkbookRequest::Hello { major: 7, minor: 0, features: Vec::new() }),
    );
    let major = failure(serde_json::to_string(&other).unwrap());
    assert_eq!(major, Refusal::ContractMismatch { expected: CONTRACT_MAJOR, received: 7 });

    assert!([&framing, &missing, &major].iter().all(|reason| reason.offers_reload()));
    assert_eq!(wire.host().with_session(SelectionCause::Open, |session| session.host().skin_stamp()), before);
    assert!(wire.drain_packets().is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_hello_with_fields_this_host_does_not_know_is_welcomed() {
    let wire = WireSession::open_blank(HostOptions::default()).unwrap();
    // A newer page: a later minor, a feature and two fields this build has never heard of. It also leaves out
    // `features`, as a page may.
    let control = format!(
        r#"{{"schema":{SCHEMA_VERSION},"request":1,"trace":"abc","message":{{"WorkbookRequest":{{"Hello":{{"major":{CONTRACT_MAJOR},"minor":{},"locale":"en-ZA"}}}}}}}}"#,
        CONTRACT_MINOR + 1
    );
    let out = wire.handle_text(&control, None);
    let welcome = decode(out[0].0.as_bytes(), None).unwrap().envelope.message;
    let Message::WorkbookReply(WorkbookReply::Welcome { major, minor, features, capabilities, window, .. }) = welcome
    else {
        panic!("expected a Welcome, got {welcome:?}");
    };
    assert_eq!((major, minor, features.len(), window), (CONTRACT_MAJOR, CONTRACT_MINOR, 0, 1));
    assert_eq!(capabilities.origin, Some(user()));
    assert_eq!(capabilities.write, Some(WritePolicy::Commit));
    assert!(capabilities.supported.contains(&Capability::Workbook));
    // The first frame follows the Welcome.
    assert!(out[1..].iter().any(|(control, _)| matches!(
        decode(control.as_bytes(), None).unwrap().envelope.message,
        Message::Frame(_)
    )));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_older_client_and_a_newer_host_work_on_what_both_speak() {
    let (host, sheet) = workbook();
    host.set_offer(Offer { major: CONTRACT_MAJOR, minor: 3, features: vec!["surfaces".into(), "ink".into()] });
    let agent = host.connect(Origin::Agent { agent: "a".into(), proposal: "p".into() }, WritePolicy::Propose);
    let page = host.connect(user(), WritePolicy::Commit);

    let Message::WorkbookReply(WorkbookReply::Welcome { minor, features, capabilities, incarnation, .. }) =
        hello(&page, CONTRACT_MAJOR, 1, &["ink", "unknown"])
    else {
        panic!("expected a Welcome");
    };
    assert_eq!((minor, features), (1, vec!["ink".to_owned()]));
    assert_eq!(capabilities.write, Some(WritePolicy::Commit));
    assert_eq!(page.agreement().unwrap(), Agreement { major: CONTRACT_MAJOR, minor: 1, features: vec!["ink".into()] });

    // Each connection hears who it is, and the same runtime by the same incarnation.
    let Message::WorkbookReply(WorkbookReply::Welcome { minor, features, capabilities, incarnation: same, .. }) =
        hello(&agent, CONTRACT_MAJOR, 9, &[])
    else {
        panic!("expected a Welcome");
    };
    assert_eq!((minor, features.len(), same), (3, 0, incarnation));
    assert_eq!(capabilities.write, Some(WritePolicy::Propose));
    assert!(matches!(capabilities.origin, Some(Origin::Agent { .. })));
    let (other, _) = workbook();
    let elsewhere = other.connect(user(), WritePolicy::Commit);
    let Message::WorkbookReply(WorkbookReply::Welcome { incarnation: another, .. }) =
        hello(&elsewhere, CONTRACT_MAJOR, CONTRACT_MINOR, &[])
    else {
        panic!("expected a Welcome");
    };
    assert_ne!(another, incarnation);

    // What 1.0 holds works between them: a write, its frame and a read.
    let before = stamp(&page);
    let ran = send(&page, 2, WorkbookRequest::Run(Operation::ToggleGridlines { workbook: before.workbook, sheet }), None);
    assert!(matches!(ran, Message::WorkbookReply(WorkbookReply::Stamp(after)) if after != before), "{ran:?}");
    let frames = page.next_packets().unwrap();
    assert!(frames.iter().any(|packet| matches!(packet.envelope.message, Message::Frame(_))));
    assert!(matches!(
        send(&page, 3, WorkbookRequest::Ask { query: WorkbookQuery::Summary, budget: BUDGET }, None),
        Message::WorkbookReply(WorkbookReply::Answer(_))
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_second_hello_starts_the_connection_afresh() {
    let (host, _) = workbook();
    let page = host.connect(user(), WritePolicy::Commit);
    hello(&page, CONTRACT_MAJOR, CONTRACT_MINOR, &[]);
    let Message::WorkbookReply(WorkbookReply::Watching(first)) =
        send(&page, 2, WorkbookRequest::Watch { query: WorkbookQuery::Summary, budget: BUDGET }, None)
    else {
        panic!("expected a watch");
    };
    let updates = |packets: Vec<Packet>| -> Vec<WatchId> {
        packets
            .into_iter()
            .filter_map(|packet| match packet.envelope.message {
                Message::Frame(frame) => Some(frame.updates),
                _ => None,
            })
            .flatten()
            .map(|update| match update {
                Update::Ready { watch, .. }
                | Update::Tiles { watch, .. }
                | Update::Outdated { watch, .. }
                | Update::Refused { watch, .. } => watch,
            })
            .collect()
    };
    assert_eq!(updates(page.next_packets().unwrap()), [first]);

    // The page reloads: its new client knows none of the old watches and is told the selection again.
    hello(&page, CONTRACT_MAJOR, CONTRACT_MINOR, &[]);
    let frames = page.next_packets().unwrap();
    assert!(frames.iter().any(|packet| matches!(&packet.envelope.message,
        Message::Frame(frame) if frame.events.iter().any(|event| matches!(event, Event::Selection { .. })))));
    assert!(updates(frames).is_empty());
    let Message::WorkbookReply(WorkbookReply::Watching(second)) =
        send(&page, 2, WorkbookRequest::Watch { query: WorkbookQuery::Summary, budget: BUDGET }, None)
    else {
        panic!("expected a watch");
    };
    assert_ne!(second, first);
    assert_eq!(updates(page.next_packets().unwrap()), [second]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_28yxi__a_query_added_in_a_later_minor_is_refused_to_a_client_that_agreed_an_earlier_one() {
    let (host, sheet) = workbook();
    let at = Key(sheet.0, sheet.1, 1, 1);
    let ask = || WorkbookRequest::Ask { query: WorkbookQuery::EditPermissions { areas: vec![Area(at, at)], active: at }, budget: BUDGET };
    // A 1.1 page: the query is from 1.2.
    let older = host.connect(user(), WritePolicy::Commit);
    assert!(matches!(hello(&older, CONTRACT_MAJOR, 1, &[]), Message::WorkbookReply(WorkbookReply::Welcome { minor: 1, .. })));
    assert_eq!(
        send(&older, 2, ask(), None),
        Message::Failure(Refusal::NotNegotiated { what: "WorkbookQuery::EditPermissions".into(), minor: 2, feature: None })
    );
    // A current page is answered.
    let current = host.connect(user(), WritePolicy::Commit);
    hello(&current, CONTRACT_MAJOR, CONTRACT_MINOR, &[]);
    let Message::WorkbookReply(WorkbookReply::Answer(answer)) = send(&current, 2, ask(), None) else {
        panic!("the query is answered at 1.2");
    };
    assert_eq!(
        query::EditPermissionsFor::decode(answer).unwrap().body,
        EditPermissions { read_only: false, protected: false, entry: true, format: true }
    );
}
