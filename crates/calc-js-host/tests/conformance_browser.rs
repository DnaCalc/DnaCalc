//! The synchronous conformance suite against the browser Worker backend, in a dedicated worker
//! (the backend blocks in Atomics.wait, legal only there) under wasm-bindgen-test-runner.
//! A browser starts a Worker only while its parent thread is free, so each case first awaits
//! `BrowserWorker::warm`, then runs the shared synchronous body from `suite`.
#![cfg(all(target_arch = "wasm32", feature = "engine-browser"))]

use calc_js_host::{BrowserWorker, ExecLimits, JsEngine};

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
