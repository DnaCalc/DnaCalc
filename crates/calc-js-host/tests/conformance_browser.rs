//! The synchronous conformance suite against the browser Worker backend, in a dedicated worker
//! (the backend blocks in Atomics.wait, legal only there) under wasm-bindgen-test-runner.
//! A browser starts a Worker only while its parent thread is free, so each case first awaits
//! `BrowserWorker::warm`, then runs the shared synchronous body from `suite`.
#![cfg(all(target_arch = "wasm32", feature = "engine-browser"))]

use calc_js_host::{BrowserGuest, BrowserWorker, ExecLimits, FunctionsMetadata, JsArgument, JsEngine, JsHostError, JsInvocation, JsSettled, JsStart};
use calc_value::{CalcValue, WorksheetErrorCode};
use std::time::Duration;

wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_dedicated_worker);

/// The browser Worker enforces the wall deadline; the heap ceiling is dc-25yvy and its assertion is native-only.
const ENFORCES_LIMITS: bool = true;

fn engine(limits: ExecLimits) -> Box<dyn JsEngine> {
    Box::new(BrowserWorker::new(limits))
}

#[path = "suite/mod.rs"]
mod suite;

/// One browser test per suite case (the count is checked below against the suite's own list).
macro_rules! browser_cases {
    ($($name:ident),* $(,)?) => {
        $(
            #[wasm_bindgen_test::wasm_bindgen_test]
            async fn $name() {
                // Up to three engines per case, two Workers each.
                BrowserWorker::warm(6).await.unwrap();
                suite::$name();
            }
        )*
    };
}

browser_cases!(
    classic_script_uses_global_this_and_sloppy_mode,
    explicit_module_source_uses_module_syntax,
    registers_office_ids_and_publishes_descriptors,
    value_round_trip_preserves_matrix_order_utf16_and_signed_zero,
    packs_optional_repeating_and_matrix_parameters,
    handles_nonfinite_numbers_error_values_and_script_exceptions,
    preserves_all_office_error_codes_from_returns_and_throws,
    limits_module_and_function_execution_and_recovers,
    refuses_deferred_shapes_and_unassociated_functions,
    matrix_results_must_be_rectangular_and_nonrecursive,
    worksheet_matrices_are_ordinary_javascript_arrays,
    metadata_admits_underscores_in_associations_names_and_namespaces,
    invocation_addresses_quote_sheet_names_as_excel_references,
);

/// A Worker with one function, `RUN(what)`, whose Promise `script` makes.
async fn waiting_worker(script: &str) -> (BrowserWorker, impl Fn(&mut BrowserWorker, &str, u64) -> Result<JsStart, JsHostError>) {
    worker_with(script, "cancelable").await
}

/// A Worker with one function, `RUN(what)`, that has this option.
async fn worker_with(script: &str, option: &str) -> (BrowserWorker, impl Fn(&mut BrowserWorker, &str, u64) -> Result<JsStart, JsHostError>) {
    let mut worker = BrowserWorker::start(ExecLimits { time: Duration::from_millis(500), ..Default::default() }).await.unwrap();
    let json = r#"{"functions":[{"id":"RUN","name":"RUN","parameters":[{"name":"what"}],"result":{},"options":{"OPTION":true}}]}"#;
    let metadata = FunctionsMetadata::parse("Probe", &json.replace("OPTION", option)).unwrap();
    worker.load_module("probe", script).unwrap();
    worker.register_functions(&metadata).unwrap();
    let spec = metadata.functions[0].clone();
    (worker, move |worker: &mut BrowserWorker, what: &str, request| {
        let argument = JsArgument::Value(CalcValue::text(calc_value::ExcelText::from_interop_assignment(what)));
        worker.invoke_async(&spec, &[argument], &JsInvocation::default(), request)
    })
}

/// What settles until `count` calls have, in their order.
async fn settled(worker: &mut BrowserWorker, count: usize) -> Vec<JsSettled> {
    let mut all = Vec::new();
    for _ in 0..200 {
        all.extend(worker.take_settled());
        if all.len() >= count {
            break;
        }
        pause(10).await;
    }
    all
}

async fn pause(ms: i32) {
    let wait = js_sys::Function::new_with_args("done", &format!("setTimeout(done, {ms})"));
    let promise = js_sys::Promise::new(&mut |done, _| drop(wait.call1(&wasm_bindgen::JsValue::NULL, &done)));
    wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
}

const SLOW: &str = "let ended = 'none';
    const later = (ms, value) => new Promise(done => setTimeout(done, ms, value));
    CustomFunctions.associate('RUN', async (what, invocation) => {
        invocation.onCanceled = () => { ended = what; };
        switch (what) {
            case 'ended': return ended;
            case 'na': await later(5); throw new CustomFunctions.Error(CustomFunctions.ErrorCode.notAvailable);
            case 'fail': await later(5); throw new Error('no such row');
            case 'long': return await later(5, 'x'.repeat(30000));
            case 'spin': for (;;);
        }
        return await later(Number(what), Number(what));
    });";

#[wasm_bindgen_test::wasm_bindgen_test]
async fn promises_settle_while_other_calls_run() {
    let (mut worker, start) = waiting_worker(SLOW).await;
    for (request, what) in [(1, "80"), (2, "20"), (3, "na"), (4, "fail"), (5, "long")] {
        assert_eq!(start(&mut worker, what, request).unwrap(), JsStart::Pending);
    }
    assert_eq!(worker.take_settled(), []);
    let mut all = settled(&mut worker, 5).await;
    assert_eq!(all.last().unwrap().request, 1);
    all.sort_by_key(|call| call.request);
    assert_eq!(all[0].result, Ok(CalcValue::number(80.)));
    assert_eq!(all[1].result, Ok(CalcValue::number(20.)));
    assert_eq!(all[2].result, Ok(CalcValue::error(WorksheetErrorCode::NA)));
    assert!(matches!(&all[3].result, Err(JsHostError::Execution(why)) if why.contains("no such row")), "{:?}", all[3]);
    assert!(all[4].result.is_ok(), "{:?}", all[4]);
}

#[wasm_bindgen_test::wasm_bindgen_test]
async fn a_cancelled_promise_is_told_and_never_settles() {
    let (mut worker, start) = waiting_worker(SLOW).await;
    start(&mut worker, "30", 1).unwrap();
    worker.cancel(1);
    start(&mut worker, "ended", 2).unwrap();
    pause(100).await;
    let all = settled(&mut worker, 1).await;
    let text = CalcValue::text(calc_value::ExcelText::from_interop_assignment("30"));
    assert_eq!(all, [JsSettled { request: 2, result: Ok(text) }]);
}

#[wasm_bindgen_test::wasm_bindgen_test]
async fn a_worker_stopped_at_its_deadline_ends_the_calls_that_wait() {
    let (mut worker, start) = waiting_worker(SLOW).await;
    start(&mut worker, "5000", 1).unwrap();
    assert_eq!(start(&mut worker, "spin", 2), Err(JsHostError::Timeout));
    let all = settled(&mut worker, 1).await;
    assert!(matches!(&all[..], [JsSettled { request: 1, result: Err(_) }]), "{all:?}");
    pause(300).await;
    start(&mut worker, "1", 3).unwrap();
    assert_eq!(settled(&mut worker, 1).await, [JsSettled { request: 3, result: Ok(CalcValue::number(1.)) }]);
}

#[wasm_bindgen_test::wasm_bindgen_test]
async fn a_streaming_function_gives_values_until_it_is_cancelled() {
    let script = "let ended = 'none';
        CustomFunctions.associate('RUN', (what, invocation) => {
            let count = 0;
            if (what === 'ended') return invocation.setResult(ended);
            if (what === 'throws') throw new CustomFunctions.Error(CustomFunctions.ErrorCode.notAvailable);
            if (what === 'burst') { while (count < 1000) invocation.setResult(++count); return; }
            if (what === 'mixed') {
                invocation.setResult({});
                setTimeout(() => invocation.setResult(new CustomFunctions.Error(CustomFunctions.ErrorCode.divisionByZero)), 5);
                setTimeout(() => invocation.setResult(99), 10);
                return;
            }
            const timer = setInterval(() => invocation.setResult(++count), 5);
            invocation.onCanceled = () => { clearInterval(timer); ended = what; invocation.setResult(-1); throw new Error('late'); };
        });";
    let (mut worker, start) = worker_with(script, "stream").await;
    let number = |value: f64| Ok(CalcValue::number(value));
    assert_eq!(start(&mut worker, "ticks", 1).unwrap(), JsStart::Pending);
    let ticks = settled(&mut worker, 3).await;
    for (index, tick) in ticks.iter().enumerate() {
        assert_eq!(*tick, JsSettled { request: 1, result: number(index as f64 + 1.) });
    }
    worker.cancel(1);
    start(&mut worker, "ended", 2).unwrap();
    pause(50).await;
    let text = CalcValue::text(calc_value::ExcelText::from_interop_assignment("ticks"));
    assert_eq!(settled(&mut worker, 1).await, [JsSettled { request: 2, result: Ok(text) }]);
    // What one turn of the function gives arrives as one value, the last.
    start(&mut worker, "burst", 3).unwrap();
    pause(50).await;
    assert_eq!(settled(&mut worker, 1).await, [JsSettled { request: 3, result: number(1000.) }]);
    // An error is a value like another, and a value that no cell can hold is one too.
    start(&mut worker, "mixed", 4).unwrap();
    let mixed: Vec<_> = settled(&mut worker, 3).await.into_iter().map(|value| value.result).collect();
    assert!(mixed[0].is_err(), "{mixed:?}");
    assert_eq!(mixed[1..], [Ok(CalcValue::error(WorksheetErrorCode::Div0)), number(99.)]);
    start(&mut worker, "throws", 5).unwrap();
    assert_eq!(settled(&mut worker, 1).await, [JsSettled { request: 5, result: Ok(CalcValue::error(WorksheetErrorCode::NA)) }]);
}

/// An add-in's macro sets a formula, the host calculates it with the add-in's own function, and that function reads
/// cells: a question inside a request inside a question.
#[wasm_bindgen_test::wasm_bindgen_test]
async fn a_guest_asks_while_an_earlier_question_of_its_own_waits() {
    BrowserWorker::warm(1).await.unwrap();
    // It answers with what it was told, and its own number after that.
    let script = "(bytes, ask) => ({ request: call => new Uint8Array([...ask(call), call[0]]) })";
    let second = Duration::from_secs(1);
    let guest = BrowserGuest::load(script, &[], second, second).unwrap();
    for _ in 0..20 {
        let answer = guest.request(&[1], &mut |question| {
            assert_eq!(question, [1]);
            let mut inner = guest.request(&[2], &mut |question| {
                assert_eq!(question, [2]);
                vec![7]
            }).unwrap();
            inner.push(8);
            inner
        });
        assert_eq!(answer.unwrap(), [7, 2, 8, 1]);
    }
}
