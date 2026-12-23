# calc-js-host

This crate attaches Office.js custom functions to CalcFml's `CallableTable`.
Pass the namespace from the manifest, the contents of `functions.json`, and a
classic JavaScript script containing the add-in's `CustomFunctions.associate`
calls. Use a source ID ending in `.mjs` to load an ECMAScript module.
Use the metadata's ID for the association and namespace plus name in formulas.
The owner retains the `JsAddin` while it publishes its table. Dropping the
owner revokes execution through previously published tables.

The native backend is `engine-quickjs`, enabled by default. It uses the MIT
licensed rquickjs and bundled QuickJS sources from Cargo dependencies.
`engine-v8` (the `v8` crate, prebuilt V8, native only, off by default) runs the same
conformance suite (`tests/suite`, run by `tests/conformance_v8.rs`): a watchdog thread
terminates at the wall deadline, the heap ceiling is V8's old-space limit (never below 16 MiB,
the least V8 starts a context in) with a near-limit callback that terminates, and ArrayBuffer
memory comes from an allocator that refuses past `heap_bytes`. `engine-boa` (pure Rust, `Boa`) runs the same
conformance suite except the limits case (`tests/conformance_boa.rs`): Boa 0.22 has loop-iteration
and recursion limits but no heap ceiling and no wall-clock interrupt, so it cannot honour
`ExecLimits`. Coordinator decision 2026-12-02 (dc-0oju0): it runs only under the Unguarded policy.
`calc-addin-host` (`JsBackend::admit`, `load_js_addin_on`) refuses Boa under Guarded with a typed
reason; Guarded picks QuickJS or V8. `engine-browser` (wasm32 only; `BrowserWorker`) runs each add-in in a dedicated sub-Worker and blocks the
calling thread in `Atomics.wait` on a shared buffer, so it must itself run in a dedicated worker on a
cross-origin-isolated page. `terminate()` enforces `ExecLimits::time`; the add-in then restarts from its
source on a standby Worker. A browser starts a Worker only while its parent thread is free: await
`BrowserWorker::warm(n)` first (each engine takes two). Without `BrowserWorker::serve_from(url)` the Worker starts from a blob
of its script; with it, from the page's own copy of `browser_worker.js`, whose response can carry a content policy for
add-ins alone: `script-src 'unsafe-eval' blob:` to run them and `default-src 'none'` to close the network, `import()`
included. `BrowserGuest` runs an add-in that is not Office.js in the same kind of Worker: a script the host sends makes
the guest, and bytes then go both ways, also in the middle of a request (`crates/calc-xll-page`). It has one Worker
and no standby: ended at its deadline, it stays ended. Not enforced: the heap ceiling (a Worker has none;
`heap_bytes` bounds script size and the decoded result, and results are capped by the 16 MiB reply buffer)
and, from a blob, a guest's dynamic `import()` of a URL (`fetch` and other I/O globals are removed). Tests:
`tests/conformance_browser.rs` runs the shared suite in Chrome and Firefox under wasm-bindgen-test-runner
(`CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner`, `--features engine-browser`). On wasm the adapter and metadata compile without a native runtime.
Each backend implements `JsEngine` and runs the same conformance cases.

The synchronous boundary passes scalar and rectangular matrix worksheet
values, packs repeating arguments, and maps omitted optional arguments to
JavaScript null. Invocation metadata comes from the existing CalcFml caller
and argument references. Volatile functions report the evaluator's normal
volatility effect. JavaScript receives values and invocation metadata through
a bounded runtime with no I/O, module resolver, or workbook bridge. The
native loader in `calc-addin-host` rejects Off before parsing or starting code.
Guarded and Unguarded use the same embedded runtime capabilities.

The QuickJS heap limit applies to the full runtime and the wall deadline
uses QuickJS's interpreter interrupt plus checks during value conversion.
The host also bounds decoded results. Limits apply at module initialization
and invocation. Exhausting a limit produces an execution diagnostic.
A completed worksheet value survives deadline cleanup.

A function that returns a Promise calculates where the engine runs the script's jobs between
calls, which today is the browser Worker (`waits_for_promises`). `UserFunction::begin_call` starts
it with `invoke_async` and leaves the cell waiting; the host asks `JsAddin::take_settled` when
`BrowserWorker::on_settled` says so, and completes the calculation with each result. A rejected
Promise is `#VALUE!`, or the `CustomFunctions.Error` it was rejected with. A call nobody waits for
any more is cancelled: its `onCanceled` runs and its result is dropped. When a Worker is ended at
its deadline, the calls that waited in it are `#VALUE!`. The deadline bounds each entry into the
script, not how long a Promise takes. The embedded engines, and any call outside a calculation,
still refuse a Promise by name (dc-26wtr.6).

A streaming function runs on the same engine when the add-in is loaded with `JsAddin::load_with_streams`.
Its call stays open and settles once for each value of `setResult`. `JsStreams` holds the running
streams, one for equal arguments of one function, and is the connector the workbook reads them through:
the host moves `take_news` into the calculation and calls `release` while nothing calculates, which ends
the streams no formula reads and runs their `onCanceled`. A value that no cell can hold is `#VALUE!`.
Everywhere else streaming is refused by name (dc-26wtr.7). A function that is both streaming and
volatile is refused when the add-in loads.
The shared-runtime webview and manifest
discovery are part of the Office.js add-in host (dc-17spk.5). Excel-backed
cross-UDF parity, including coercions and edge cases, belongs to dc-17spk.22.

The metadata and call conventions follow Microsoft's
[functions.json documentation](https://learn.microsoft.com/en-us/office/dev/add-ins/excel/custom-functions-json)
and [parameter options](https://learn.microsoft.com/en-us/office/dev/add-ins/excel/custom-functions-parameter-options).
The error API follows the documented
[custom function error types](https://learn.microsoft.com/en-us/office/dev/add-ins/excel/custom-functions-errors).
