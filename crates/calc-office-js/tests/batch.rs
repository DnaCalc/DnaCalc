use calc_func::UserFunctionContext;
use calc_host::automation::{AutomationHost, WorkbookAutomation};
use calc_host::{
    HostOptions, HostSession, MemorySource, OpenPolicy, SheetChange, SkinIntent, WorkbookCommand,
    blank_package,
};
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, Call, ObjectKey, ObjectModel, ObjectRef};
use calc_office_js::wire::{FromServer, ReleaseRequest, Reply, Request, ToServer};
use calc_office_js::{BatchReply, BatchRequest, Executor, Op, WireValue};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../calc-engine/tests/fixtures/seven_cell_async.rs"]
mod async_provider;

type Outcome = Result<AutoValue, AutoError>;

struct Headless(RefCell<HostSession>);

impl ApplicationHost for Headless {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Outcome {
        Err(AutoError::not_modelled("macro invocation", "dc-17spk.5"))
    }
    fn events_enabled(&self) -> bool {
        self.0.borrow().workbook_events_switch().get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.0.borrow().workbook_events_switch().set(enabled);
    }
}

impl AutomationHost for Headless {
    /// What a page that measures text would say.
    fn fit_contents(
        &self,
        area: calc_value::GridArea,
        rows: bool,
    ) -> Option<Result<Vec<(u32, f64)>, AutoError>> {
        let first = if rows {
            area.first().row()
        } else {
            area.first().column()
        };
        Some(Ok(vec![(first, 18.0)]))
    }
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn UserFunctionContext) -> Outcome,
    ) -> Option<Outcome> {
        None
    }
    fn with_session(&self, call: &mut dyn FnMut(&HostSession) -> Outcome) -> Outcome {
        call(&self.0.borrow())
    }
    fn with_session_mut(&self, call: &mut dyn FnMut(&mut HostSession) -> Outcome) -> Outcome {
        call(&mut self.0.borrow_mut())
    }
}

fn host() -> Executor<WorkbookAutomation> {
    host_with_extra_sheet(None)
}

fn host_with_extra_sheet(name: Option<&str>) -> Executor<WorkbookAutomation> {
    let mut session = blank_session();
    if let Some(name) = name {
        assert!(
            session
                .dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
                    sheet: None,
                    change: SheetChange::Add { name: name.into() },
                }))
                .accepted()
        );
    }
    executor_for_session(session).0
}

fn blank_session() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

fn executor_for_session(session: HostSession) -> (Executor<WorkbookAutomation>, Rc<Headless>) {
    let host = Rc::new(Headless(RefCell::new(session)));
    let model = WorkbookAutomation::new(host.clone());
    model.context_changed(&host.0.borrow());
    (Executor::new(model), host)
}

fn batch<M: ObjectModel>(host: &Executor<M>, id: u64, ops: Vec<Op>) -> BatchReply {
    let request = BatchRequest {
        batch_id: id,
        context: 1,
        ops,
        final_release: false,
    };
    let Reply::AutomationBatch(reply) =
        request_through_wire(host, id, Request::AutomationBatch(request))
    else {
        panic!("expected a batch reply")
    };
    reply
}

fn request_through_wire<M: ObjectModel>(host: &Executor<M>, id: u64, request: Request) -> Reply {
    let encoded = serde_json::to_string(&ToServer { id, request }).unwrap();
    let message: ToServer = serde_json::from_str(&encoded).unwrap();
    let reply = host.handle(&message.request);
    let response = serde_json::to_string(&FromServer::Reply {
        id: message.id,
        reply,
    })
    .unwrap();
    let FromServer::Reply {
        id: response_id,
        reply,
    } = serde_json::from_str(&response).unwrap()
    else {
        panic!("expected a reply envelope")
    };
    assert_eq!(response_id, id);
    reply
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workbook_notification_has_an_independent_server_envelope() {
    let event = serde_json::json!({
        "Event": {
            "AutomationEvent": {
                "workbook": 17,
                "worksheet": [4, 2],
                "kind": { "Changed": { "address": { "t": "text", "v": "$A$1" } } }
            }
        }
    });
    let decoded: FromServer = serde_json::from_value(event.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), event);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn worksheet_notifications_stay_with_their_workbook_incarnation() {
    use calc_office_js::OfficeEventBuffer;
    use calc_office_js::wire::{Event, WorksheetEvent};

    let enter = |session: &mut HostSession, column, text: &str| {
        let sheet = session.host().sheets()[0].id();
        let at = calc_value::CellKey::new(sheet, 1, column).unwrap();
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at,
                    text: text.into()
                })
                .accepted()
        );
    };
    let mut workbook = blank_session();
    enter(&mut workbook, 1, "1");
    enter(&mut workbook, 2, "=A1+1");
    let sheet = workbook.host().sheets()[0].id();
    let host = Rc::new(Headless(RefCell::new(workbook)));
    let model = Rc::new(WorkbookAutomation::new(host.clone()));
    model.context_changed(&host.0.borrow());
    let workbook = model.workbook_identity().unwrap();
    let event_model = Rc::downgrade(&model);
    let events = Rc::new(OfficeEventBuffer::new(event_model, workbook));
    let observation = host
        .0
        .borrow_mut()
        .add_workbook_event_observer(model.observer(events.clone()));

    enter(&mut host.0.borrow_mut(), 1, "2");
    let packet = |kind| {
        FromServer::Event(Event::AutomationEvent {
            workbook,
            worksheet: [sheet.slot(), sheet.generation()],
            kind,
            subscriptions: Vec::new(),
        })
    };
    // The host raises a person's Change after the calculation it starts (Excel's COM order,
    // ww8, dc-1nbp.3.1); Office.js's own order is not measured (dc-1nbp.30).
    assert_eq!(
        events.drain(),
        vec![
            packet(WorksheetEvent::Calculated),
            packet(WorksheetEvent::Changed {
                address: WireValue::text("$A$1")
            }),
        ],
    );
    assert!(events.drain().is_empty());

    {
        let mut session = host.0.borrow_mut();
        assert!(session.remove_workbook_event_observer(observation));
        *session = blank_session();
        model.context_changed(&session);
    }
    assert_ne!(model.workbook_identity().unwrap(), workbook);
    // A connection retained past close can still hold its event buffer. It sees no events
    // from the new workbook even when the new sheet uses the same slot.
    let observation = host
        .0
        .borrow_mut()
        .add_workbook_event_observer(model.observer(events.clone()));
    enter(&mut host.0.borrow_mut(), 1, "3");
    assert!(
        host.0
            .borrow_mut()
            .remove_workbook_event_observer(observation)
    );
    assert!(events.drain().is_empty());
}

fn range() -> Vec<Op> {
    range_on("Sheet1", "A1")
}

fn range_on(sheet: &str, address: &str) -> Vec<Op> {
    vec![
        Op::Root {
            name: "workbook".into(),
            out: 1,
        },
        Op::Get {
            target: 1,
            name: "worksheets".into(),
            out: 2,
        },
        Op::Call {
            target: 2,
            name: "getItem".into(),
            args: vec![WireValue::text(sheet)],
            out: Some(3),
        },
        Op::Call {
            target: 3,
            name: "getRange".into(),
            args: vec![WireValue::text(address)],
            out: Some(4),
        },
    ]
}

fn load(prop: &str) -> Op {
    Op::Load {
        target: 4,
        props: vec![prop.into()],
    }
}

fn put(value: f64) -> Op {
    Op::Set {
        target: 4,
        name: "values".into(),
        value: WireValue::Array {
            rows: 1,
            cols: 1,
            v: vec![WireValue::r8(value)],
        },
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tracked_range_fails_after_workbook_replacement() {
    let (executor, host) = executor_for_session(blank_session());
    let workbook = executor.model().workbook_identity().unwrap();
    let mut ops = range();
    ops.extend([put(11.0), Op::Track { target: 4 }]);
    assert!(batch(&executor, 1, ops).error.is_none());
    executor.release(1);
    assert_eq!(executor.live_handles(), 1);

    let values = |value| vec![("values".into(), WireValue::r8(value))];
    let original = batch(&executor, 2, vec![load("values")]);
    assert!(original.error.is_none());
    assert_eq!(original.results[0].loaded, values(11.0));

    let mut reopened = blank_session();
    let at = calc_value::CellKey::new(reopened.host().sheets()[0].id(), 1, 1).unwrap();
    assert!(
        reopened
            .dispatch(SkinIntent::EnterCell {
                at,
                text: "22".into()
            })
            .accepted()
    );
    {
        let mut session = host.0.borrow_mut();
        *session = reopened;
        executor.model().context_changed(&session);
    }
    assert_ne!(executor.model().workbook_identity().unwrap(), workbook);
    let old = batch(&executor, 3, vec![load("values")]);
    assert_eq!(old.error.unwrap().code, "InvalidObjectPath");

    let mut ops = range();
    ops.push(load("values"));
    let Reply::AutomationBatch(new) = request_through_wire(
        &executor,
        4,
        Request::AutomationBatch(BatchRequest {
            batch_id: 4,
            context: 2,
            ops,
            final_release: true,
        }),
    ) else {
        panic!("expected a batch reply");
    };
    assert!(new.error.is_none());
    assert_eq!(new.results.last().unwrap().loaded, values(22.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_12_failed_batch_edit_reports_its_committed_revision() {
    let mut session = blank_session();
    let before = session.host().revision().get();
    let mut functions = calc_fml::CallableTable::new();
    functions
        .register("AsyncEcho", Rc::new(async_provider::Echo(Rc::default())))
        .unwrap();
    session.set_user_functions(functions);
    let (executor, host) = executor_for_session(session);

    let mut ops = range();
    let failed = ops.len();
    ops.push(Op::Set {
        target: 4,
        name: "formulas".into(),
        value: WireValue::Array {
            rows: 1,
            cols: 1,
            v: vec![WireValue::text("=AsyncEcho(1)")],
        },
    });
    ops.push(put(42.0));
    let reply = batch(&executor, 1, ops);
    let error = reply.error.unwrap();

    let session = host.0.borrow();
    let revision = session.host().revision().get();
    let cell = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
    assert!(revision > before);
    assert!(matches!(
        session.host().model().cell(cell),
        Some(calc_host::CellInput::Formula(_))
    ));
    assert_eq!(reply.results.len(), failed);
    assert_eq!(error.ordinal, failed);
    assert!(
        error
            .message
            .contains("synchronous calculation is unfinished"),
        "{error:?}"
    );
    assert!(error.committed, "{error:?}");
    assert_eq!(error.committed_revision, Some(revision));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_5__ordered_snapshots_and_failure_keep_the_prefix() {
    let host = host();
    let mut ops = range();
    ops.extend([
        put(2.0),
        load("values"),
        put(3.0),
        load("values"),
        load("unknown"),
        put(99.0),
    ]);
    let reply = batch(&host, 1, ops);
    let failure = reply.error.unwrap();
    assert_eq!(
        (
            failure.ordinal,
            failure.code.as_str(),
            failure.owner.as_deref()
        ),
        (8, "ApiNotFound", Some("dc-17spk.5"))
    );
    assert_eq!(reply.results.len(), 8);
    assert_eq!(reply.results[5].loaded[0].1, WireValue::r8(2.0));
    assert_eq!(reply.results[7].loaded[0].1, WireValue::r8(3.0));
    assert!(batch(&host, 1, vec![put(99.0)]).error.is_some());
    let next = batch(
        &host,
        2,
        vec![load("values"), load("address"), load("rowIndex")],
    );
    assert_eq!(next.error, None);
    assert_eq!(next.results[0].loaded[0].1, WireValue::r8(3.0));
    assert_eq!(next.results[1].loaded[0].1, WireValue::text("Sheet1!A1"));
    assert_eq!(next.results[2].loaded[0].1, WireValue::I4 { v: 0 });
    assert_eq!(
        request_through_wire(
            &host,
            3,
            Request::AutomationRelease(ReleaseRequest { context: 1 })
        ),
        Reply::AutomationReleased
    );
    assert_eq!(host.live_handles(), 0);
    assert_eq!(
        batch(&host, 4, vec![load("values")]).error.unwrap().code,
        "InvalidObjectPath"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_5__only_item_not_found_becomes_a_null_object() {
    let host = host();
    let mut ops = range();
    ops.extend([
        Op::Call {
            target: 2,
            name: "getItemOrNullObject".into(),
            args: vec![WireValue::text("Missing")],
            out: Some(5),
        },
        Op::Load {
            target: 5,
            props: vec!["isNullObject".into()],
        },
        Op::Call {
            target: 2,
            name: "getItemOrNullObject".into(),
            args: vec![],
            out: Some(6),
        },
    ]);
    let reply = batch(&host, 1, ops);
    assert!(reply.results[4].null_object);
    assert_eq!(reply.results[5].loaded[0].1, WireValue::Bool { v: true });
    assert_eq!(reply.error.unwrap().ordinal, 6);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn loading_nullness_with_properties_skips_only_missing_objects() {
    let host = host();
    let mut ops = range();
    for (out, key, props) in [
        (5, "Missing", ["isNullObject", "name"]),
        (6, "Absent", ["name", "isNullObject"]),
        (7, "Sheet1", ["name", "isNullObject"]),
    ] {
        ops.extend([
            Op::Call {
                target: 2,
                name: "getItemOrNullObject".into(),
                args: vec![WireValue::text(key)],
                out: Some(out),
            },
            Op::Load {
                target: out,
                props: props.into_iter().map(String::from).collect(),
            },
        ]);
    }

    let reply = batch(&host, 1, ops);
    assert_eq!(reply.error, None);
    for ordinal in [4, 6] {
        assert!(reply.results[ordinal].null_object);
        assert_eq!(
            reply.results[ordinal + 1].loaded,
            [("isNullObject".into(), WireValue::Bool { v: true })]
        );
    }
    assert!(!reply.results[8].null_object);
    assert_eq!(
        reply.results[9].loaded,
        [
            ("name".into(), WireValue::text("Sheet1")),
            ("isNullObject".into(), WireValue::Bool { v: false }),
        ]
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn empty_load_validates_handle_liveness_before_returning() {
    let host = host();
    let mut ops = range();
    ops.extend([
        Op::Load {
            target: 4,
            props: vec![],
        },
        Op::Call {
            target: 2,
            name: "getItemOrNullObject".into(),
            args: vec![WireValue::text("Missing")],
            out: Some(5),
        },
        Op::Load {
            target: 5,
            props: vec![],
        },
    ]);
    let reply = batch(&host, 1, ops);
    assert_eq!(reply.error, None);
    assert!(reply.results[4].loaded.is_empty());
    assert!(reply.results[5].null_object);
    assert!(reply.results[6].loaded.is_empty());

    // An unbound handle fails with InvalidObjectPath even when props is empty.
    let unbound = batch(
        &host,
        2,
        vec![Op::Load {
            target: 99,
            props: vec![],
        }],
    );
    assert_eq!(unbound.error.unwrap().code, "InvalidObjectPath");

    // A released handle fails with InvalidObjectPath even when props is empty.
    host.release(1);
    let released = batch(
        &host,
        3,
        vec![Op::Load {
            target: 4,
            props: vec![],
        }],
    );
    assert_eq!(released.error.unwrap().code, "InvalidObjectPath");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workbook_roots_balance_temporary_application_acquisitions() {
    struct CountedModel<'a> {
        inner: &'a WorkbookAutomation,
        held: Cell<usize>,
        fail_active_workbook: Cell<bool>,
    }

    impl ObjectModel for CountedModel<'_> {
        fn application(&self) -> ObjectRef {
            self.held.set(self.held.get() + 1);
            self.inner.application()
        }

        fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Outcome {
            if call.member.name == "ActiveWorkbook" && self.fail_active_workbook.get() {
                return Err(AutoError::Status(0x8002_000Bu32 as i32));
            }
            self.inner.invoke(target, call)
        }

        fn released(&self, target: &ObjectRef) {
            if target.key == ObjectKey::Application {
                self.held.set(self.held.get() - 1);
            }
            self.inner.released(target);
        }
    }

    let real = host();
    let host = Executor::new(CountedModel {
        inner: real.model(),
        held: Cell::new(0),
        fail_active_workbook: Cell::new(false),
    });
    let root = |id, name: &str| {
        batch(
            &host,
            id,
            vec![Op::Root {
                name: name.into(),
                out: id,
            }],
        )
    };

    assert_eq!(root(1, "workbook").error, None);
    assert_eq!(host.model().held.get(), 0, "successful workbook lookup");
    host.model().fail_active_workbook.set(true);
    assert_eq!(root(2, "workbook").error.unwrap().code, "ItemNotFound");
    assert_eq!(host.model().held.get(), 0, "failed workbook lookup");
    assert_eq!(root(3, "unknown").error.unwrap().code, "ApiNotFound");
    assert_eq!(host.model().held.get(), 0, "unknown root");
    assert_eq!(root(4, "application").error, None);
    assert_eq!(host.model().held.get(), 1, "bound application root");
    host.release(1);
    assert_eq!(host.model().held.get(), 0, "released application root");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn loaded_addresses_quote_sheet_names_as_excel_references() {
    for (name, qualifier) in [
        ("A1", "'A1'"),
        ("R1C1", "'R1C1'"),
        ("TRUE", "'TRUE'"),
        ("7 North", "'7 North'"),
        ("Sheet_1", "Sheet_1"),
        ("Q.Quarter", "Q.Quarter"),
        ("L'été", "'L''été'"),
    ] {
        let host = host_with_extra_sheet(Some(name));
        let mut ops = range_on(name, "D4:E5");
        ops.push(load("address"));
        let reply = batch(&host, 1, ops);
        assert_eq!(reply.error, None, "{name}");
        assert_eq!(
            reply.results[4].loaded,
            [(
                "address".into(),
                WireValue::text(&format!("{qualifier}!D4:E5"))
            )],
            "{name}"
        );
    }
}

/// Native-only: runs `script` in QuickJS beside the real `client/office.js`, against `Executor`.
#[cfg(not(target_arch = "wasm32"))]
fn run_script(host: Rc<Executor<WorkbookAutomation>>, script: &str) {
    use rquickjs::{Context, Function, Runtime};

    const OFFICE_JS: &str = include_str!("../client/office.js");

    let runtime = Runtime::new().unwrap();
    let context = Context::full(&runtime).unwrap();

    let host_for_js = Rc::clone(&host);
    context.with(|ctx| {
        let transport = Function::new(ctx.clone(), move |request_json: String| -> String {
            let message: ToServer = serde_json::from_str(&request_json).expect("valid wire request");
            serde_json::to_string(&FromServer::Reply {
                id: message.id,
                reply: host_for_js.handle(&message.request),
            })
            .unwrap()
        })
        .unwrap();
        ctx.globals()
            .set("__dnaOfficeTransportSync", transport)
            .unwrap();
        ctx.eval::<(), _>(
            "globalThis.__dnaOfficeTransport = (json) => Promise.resolve(globalThis.__dnaOfficeTransportSync(json));",
        )
        .unwrap();
        ctx.eval::<(), _>(OFFICE_JS).unwrap();
        ctx.eval::<(), _>(format!(
            r#"
            globalThis.__outcome = null;
            (async () => {{
                {script}
            }})().then(
                v => {{ globalThis.__outcome = {{ ok: true, value: v }}; }},
                e => {{ globalThis.__outcome = {{ ok: false, message: (e && e.code ? e.code + ": " : "") + (e && e.message ? e.message : String(e)) }}; }}
            );
            "#
        ))
        .unwrap();
    });

    while runtime.is_job_pending() {
        runtime.execute_pending_job().unwrap();
    }

    context.with(|ctx| {
        let outcome: rquickjs::Object = ctx.globals().get("__outcome").unwrap();
        let ok: bool = outcome.get("ok").unwrap();
        if !ok {
            let message: String = outcome.get("message").unwrap();
            panic!("office.js against real Executor failed: {message}");
        }
    });
    assert_eq!(
        host.live_handles(),
        0,
        "all handles released after Excel.run"
    );
}

/// Native-only: QuickJS runs the client library.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn office_js_excel_run_reuse_runs_against_real_executor() {
    run_script(
        Rc::new(host_with_extra_sheet(Some("Sheet2"))),
        r#"
                // 1. Track two sheets in an initial Excel.run, then reuse the context via
                //    one object, an array of objects, and the RequestContext while calling ctx.workbook.
                let sheet1, sheet2;
                await Excel.run(async (ctx) => {
                    sheet1 = ctx.workbook.worksheets.getItem("Sheet1");
                    sheet2 = ctx.workbook.worksheets.getItem("Sheet2");
                    ctx.trackedObjects.add(sheet1);
                    ctx.trackedObjects.add(sheet2);
                    await ctx.sync();
                });

                await Excel.run(sheet1, async (ctx) => {
                    const range = ctx.workbook.worksheets.getItem("Sheet1").getRange("A1");
                    range.values = [[11]];
                    sheet1.load("name");
                    range.load("values");
                    await ctx.sync();
                    if (sheet1.name !== "Sheet1") throw new Error("unexpected sheet1 name: " + sheet1.name);
                    if (range.values[0][0] !== 11) throw new Error("unexpected A1 value: " + range.values[0][0]);
                });

                let sheet2Range;
                await Excel.run([sheet1, sheet2], async (ctx) => {
                    sheet2Range = ctx.workbook.worksheets.getItem("Sheet2").getRange("B2");
                    sheet2Range.values = [[22]];
                    sheet2Range.load("values");
                    sheet2.load("name");
                });
                if (sheet2.name !== "Sheet2") throw new Error("unexpected sheet2 name: " + sheet2.name);
                if (sheet2Range.values[0][0] !== 22) throw new Error("unexpected B2 value: " + sheet2Range.values[0][0]);

                const readBack = await Excel.run(sheet1.context, async (ctx) => {
                    const range = ctx.workbook.worksheets.getItem("Sheet1").getRange("A1");
                    range.load("values");
                    await ctx.sync();
                    return range.values[0][0];
                });
                if (readBack !== 11) throw new Error("unexpected readBack: " + readBack);

                // 2. A rejected reused Excel.run discards queued writes and still allows follow-up workbook access.
                let rejected = false;
                try {
                    await Excel.run(sheet1, async (ctx) => {
                        ctx.workbook.worksheets.getItem("Sheet1").getRange("A1").values = [[99]];
                        throw new Error("boom");
                    });
                } catch (e) {
                    rejected = e.message === "boom";
                }
                if (!rejected) throw new Error("expected boom rejection");

                const afterReject = await Excel.run(sheet1, async (ctx) => {
                    const range = ctx.workbook.worksheets.getItem("Sheet1").getRange("A1");
                    range.load("values");
                    await ctx.sync();
                    return range.values[0][0];
                });
                if (afterReject !== 11) throw new Error("discarded write leaked: " + afterReject);

                // 3. Catching a mid-run sync failure keeps ctx.workbook live for the rest of the same run.
                await Excel.run(sheet1, async (ctx) => {
                    let missingErr = null;
                    try {
                        ctx.workbook.worksheets.getItem("NoSuchSheet").load("name");
                        await ctx.sync();
                    } catch (e) {
                        missingErr = e.code;
                    }
                    if (missingErr !== "ItemNotFound") throw new Error("expected ItemNotFound, got " + missingErr);
                    const range = ctx.workbook.worksheets.getItem("Sheet1").getRange("A1");
                    range.load("values");
                    await ctx.sync();
                    if (range.values[0][0] !== 11) throw new Error("mid-run recovery value mismatch");
                });

                // 4. Explicitly tracking ctx.workbook survives exit without duplicate root binding on reuse.
                await Excel.run(sheet1, async (ctx) => {
                    ctx.trackedObjects.add(ctx.workbook);
                    await ctx.sync();
                });
                await Excel.run(sheet1.context.workbook, async (ctx) => {
                    const range = ctx.workbook.worksheets.getItem("Sheet1").getRange("A1");
                    range.load("values");
                    ctx.trackedObjects.remove(ctx.workbook);
                    ctx.trackedObjects.remove(sheet1);
                    ctx.trackedObjects.remove(sheet2);
                    await ctx.sync();
                    if (range.values[0][0] !== 11) throw new Error("tracked workbook reuse mismatch");
                });

                // 5. Untracked objects are released on exit, while ctx.workbook still re-roots on reuse.
                let untracked;
                await Excel.run(async (ctx) => {
                    untracked = ctx.workbook.worksheets.getItem("Sheet1");
                    await ctx.sync();
                });
                let staleCode = null;
                try {
                    await Excel.run(untracked, async (ctx) => {
                        untracked.load("name");
                        await ctx.sync();
                    });
                } catch (e) {
                    staleCode = e.code;
                }
                if (staleCode !== "InvalidObjectPath") throw new Error("expected InvalidObjectPath, got " + staleCode);
                let staleEmptyLoadCode = null;
                try {
                    await Excel.run(untracked, async (ctx) => {
                        untracked.load("");
                        await ctx.sync();
                    });
                } catch (e) {
                    staleEmptyLoadCode = e.code;
                }
                if (staleEmptyLoadCode !== "InvalidObjectPath") throw new Error("expected InvalidObjectPath on empty load, got " + staleEmptyLoadCode);
                await Excel.run(untracked.context, async (ctx) => {
                    const range = ctx.workbook.worksheets.getItem("Sheet1").getRange("A1");
                    range.load("values");
                    await ctx.sync();
                    if (range.values[0][0] !== 11) throw new Error("workbook re-root after untracked failure mismatch");
                });

            "#,
    );
}

/// Native-only: QuickJS runs the client library. The calls that Microsoft's sample add-ins make.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_add_in_page_builds_formats_and_reads_a_table() {
    run_script(
        Rc::new(host()),
        r##"
        const same = (what, got, want) => {
            if (JSON.stringify(got) !== JSON.stringify(want)) {
                throw new Error(what + ": " + JSON.stringify(got) + ", not " + JSON.stringify(want));
            }
        };
        await Excel.run(async ctx => {
            const sheet = ctx.workbook.worksheets.getActiveWorksheet();
            const cell = sheet.getRange("C4");
            cell.select();
            const selected = ctx.workbook.getSelectedRange().load("rowIndex,columnIndex,address");
            const block = sheet.getRangeByIndexes(3, 2, 2, 3);
            block.values = [[1, 2, 3], [4, 5, 6]];
            block.load("address,rowCount,columnCount");
            const corner = block.getCell(1, 2).load("values");
            const wider = cell.getResizedRange(1, 1).load("address");
            const below = cell.getOffsetRange(1, 0).load("values");
            const last = block.getColumn(2).load("values");
            await ctx.sync();
            same("selection", [selected.rowIndex, selected.columnIndex], [3, 2]);
            same("block", [block.address, block.rowCount, block.columnCount], ["Sheet1!C4:E5", 2, 3]);
            same("cells", [corner.values, wider.address, below.values, last.values], [[[6]], "Sheet1!C4:D5", [[4]], [[3], [6]]]);

            const sum = sheet.getRange("C6:E6");
            sum.formulasR1C1 = [["=SUM(R[-2]C:R[-1]C)", "=RC[-1]+1", "=R4C3"]];
            sum.load("values,formulas,formulasR1C1");
            await ctx.sync();
            same("R1C1 formulas", [sum.values, sum.formulas, sum.formulasR1C1], [[[5, 6, 1]],
                [["=SUM(C4:C5)", "=C6+1", "=$C$4"]], [["=SUM(R[-2]C:R[-1]C)", "=RC[-1]+1", "=R4C3"]]]);
            sum.clear();
            sheet.getRange("A1:C1").values = "Title";
            sheet.getRange("A1:C1").merge();
            block.format.fill.color = "#FFC000";
            block.format.font.bold = true;
            block.format.font.color = "white";
            block.format.columnWidth = 100;
            block.format.borders.getItem("EdgeBottom").style = "Continuous";
            sheet.getUsedRange().getEntireColumn().format.autofitColumns();
            sheet.getUsedRange().getEntireRow().format.autofitRows();
            const fill = block.format.fill.load("color"), font = cell.format.font.load("bold,color");
            const line = block.format.borders.getItem("EdgeBottom").load("style");
            await ctx.sync();
            same("format", [fill.color, font.bold, font.color, line.style], ["#FFC000", true, "#FFFFFF", "Continuous"]);
        });
        await Excel.run(async ctx => {
            ctx.workbook.worksheets.add("My list").getRange().format.fill.color = "white";
            const single = ctx.workbook.tables.add("'My list'!F6:F6", true);
            single.getHeaderRowRange().values = [["Agent"]];
            single.rows.add(null, [["Dee"]]);
            const table = ctx.workbook.tables.add("'My list'!B6:C6", true);
            table.name = "People";
            table.getHeaderRowRange().values = [["Name", "Age"]];
            table.rows.add(null, [["Ann", 41], ["Ben", 35]]);
            table.rows.add(null, [["Cor", 28]]);
            table.rows.add(0, [["Abe", 60]]);
            await ctx.sync();
        });
        await Excel.run(async ctx => {
            const sheets = ctx.workbook.worksheets.load("items/name");
            const table = ctx.workbook.tables.getItem("people");
            const body = table.getDataBodyRange().load("values,address");
            const ages = table.columns.getItem("Age").getDataBodyRange().load("values");
            const missing = ctx.workbook.tables.getItemOrNullObject("Nobody");
            await ctx.sync();
            same("sheets", sheets.items.map(sheet => sheet.name), ["Sheet1", "My list"]);
            same("body", [body.address, body.values], ["'My list'!B7:C10", [["Abe", 60], ["Ann", 41], ["Ben", 35], ["Cor", 28]]]);
            same("ages", ages.values, [[60], [41], [35], [28]]);
            same("missing", missing.isNullObject, true);
            sheets.items.find(sheet => sheet.name === "My list").delete();
            sheets.load("items/name");
            await ctx.sync();
            same("one sheet left", sheets.items.map(sheet => sheet.name), ["Sheet1"]);
        });
        "##,
    );
}

fn add_sheet_ops(args: Vec<WireValue>) -> Vec<Op> {
    vec![
        Op::Root {
            name: "workbook".into(),
            out: 1,
        },
        Op::Get {
            target: 1,
            name: "worksheets".into(),
            out: 2,
        },
        Op::Call {
            target: 2,
            name: "add".into(),
            args,
            out: Some(3),
        },
        Op::Load {
            target: 3,
            props: vec!["name".into()],
        },
        Op::Load {
            target: 2,
            props: vec!["count".into()],
        },
        Op::Get {
            target: 1,
            name: "activeWorksheet".into(),
            out: 4,
        },
        Op::Load {
            target: 4,
            props: vec!["name".into()],
        },
    ]
}

/// Office.js `worksheets.add(name)` names the new sheet; it is not COM's `Before`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_27__worksheets_add_name_names_the_new_sheet_and_keeps_the_active_sheet() {
    let host = host();
    let reply = batch(&host, 1, add_sheet_ops(vec![WireValue::text("Budget")]));
    assert_eq!(reply.error, None);
    assert_eq!(
        reply.results[3].loaded,
        [("name".into(), WireValue::text("Budget"))]
    );
    assert_eq!(
        reply.results[4].loaded,
        [("count".into(), WireValue::I4 { v: 2 })]
    );
    assert_eq!(
        reply.results[6].loaded,
        [("name".into(), WireValue::text("Sheet1"))]
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_27__worksheets_add_without_a_name_appends_a_default_sheet() {
    let host = host();
    let reply = batch(&host, 1, add_sheet_ops(vec![]));
    assert_eq!(reply.error, None);
    assert_eq!(
        reply.results[3].loaded,
        [("name".into(), WireValue::text("Sheet2"))]
    );
    assert_eq!(
        reply.results[4].loaded,
        [("count".into(), WireValue::I4 { v: 2 })]
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_27__worksheets_add_duplicate_name_fails_and_leaves_no_sheet() {
    let host = host();
    let reply = batch(&host, 1, add_sheet_ops(vec![WireValue::text("Sheet1")]));
    assert!(reply.error.is_some());
    let count = vec![
        Op::Root {
            name: "workbook".into(),
            out: 11,
        },
        Op::Get {
            target: 11,
            name: "worksheets".into(),
            out: 12,
        },
        Op::Load {
            target: 12,
            props: vec!["count".into()],
        },
    ];
    let reply = batch(&host, 2, count);
    assert_eq!(reply.error, None);
    assert_eq!(
        reply.results[2].loaded,
        [("count".into(), WireValue::I4 { v: 1 })]
    );
}

fn used_range_ops(call: &str, out: u64, set_b2: bool) -> Vec<Op> {
    let mut ops = range_on("Sheet1", "B2");
    if set_b2 {
        ops.push(put(5.0));
    }
    ops.extend([
        Op::Call {
            target: 3,
            name: call.into(),
            args: vec![],
            out: Some(out),
        },
        Op::Load {
            target: out,
            props: vec!["isNullObject".into(), "address".into()],
        },
    ]);
    ops
}

/// `getUsedRangeOrNullObject` is a null object on a sheet with nothing in it (COM `UsedRange` says A1).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_26__used_range_or_null_object_is_null_on_an_empty_sheet() {
    let host = host();
    let reply = batch(
        &host,
        1,
        used_range_ops("getUsedRangeOrNullObject", 5, false),
    );
    assert_eq!(reply.error, None);
    assert!(reply.results[4].null_object);
    assert_eq!(
        reply.results[5].loaded,
        [("isNullObject".into(), WireValue::Bool { v: true })]
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn failed_used_range_read_releases_the_acquired_range() {
    struct FailedCount<'a> {
        model: &'a WorkbookAutomation,
        held_ranges: Cell<usize>,
    }

    impl ObjectModel for FailedCount<'_> {
        fn application(&self) -> ObjectRef {
            self.model.application()
        }

        fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Outcome {
            if matches!(target.key, ObjectKey::Range(_)) && call.member.name == "Count" {
                return Err(AutoError::excel(1004, "failed to read the range count"));
            }
            let result = self.model.invoke(target, call);
            if matches!(
                &result,
                Ok(AutoValue::Object(ObjectRef {
                    key: ObjectKey::Range(_),
                    ..
                }))
            ) {
                self.held_ranges.set(self.held_ranges.get() + 1);
            }
            result
        }

        fn released(&self, target: &ObjectRef) {
            if matches!(target.key, ObjectKey::Range(_)) {
                self.held_ranges.set(self.held_ranges.get() - 1);
            }
            self.model.released(target);
        }
    }

    let real = host();
    let executor = Executor::new(FailedCount {
        model: real.model(),
        held_ranges: Cell::new(0),
    });
    let reply = batch(
        &executor,
        1,
        used_range_ops("getUsedRangeOrNullObject", 5, false),
    );
    let failure = reply.error.unwrap();
    assert_eq!(failure.code, "GeneralException");
    assert_eq!(failure.ordinal, 4);
    executor.release(1);
    assert_eq!(executor.model().held_ranges.get(), 0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_26__used_range_covers_the_occupied_cells() {
    let host = host();
    let reply = batch(
        &host,
        1,
        used_range_ops("getUsedRangeOrNullObject", 6, true),
    );
    assert_eq!(reply.error, None);
    assert!(!reply.results[5].null_object);
    assert_eq!(
        reply.results[6].loaded,
        [
            ("isNullObject".into(), WireValue::Bool { v: false }),
            ("address".into(), WireValue::text("Sheet1!B2")),
        ]
    );
}

/// `getUsedRange` (not the null-object form) on an empty sheet is A1, as COM `UsedRange`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_17spk_26__used_range_on_an_empty_sheet_is_a1() {
    let host = host();
    let mut ops = used_range_ops("getUsedRange", 5, false);
    ops.pop();
    ops.push(Op::Load {
        target: 5,
        props: vec!["address".into()],
    });
    let reply = batch(&host, 1, ops);
    assert_eq!(reply.error, None);
    assert_eq!(
        reply.results[5].loaded,
        [("address".into(), WireValue::text("Sheet1!A1"))]
    );
}
