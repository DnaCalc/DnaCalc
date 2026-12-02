//! Native-only: the synchronous conformance suite against the V8 backend.
#![cfg(all(not(target_arch = "wasm32"), feature = "engine-v8"))]

use calc_js_host::{ExecLimits, JsEngine, V8};

const ENFORCES_LIMITS: bool = true;

fn engine(limits: ExecLimits) -> Box<dyn JsEngine> {
    Box::new(V8::new(limits))
}

#[path = "suite/mod.rs"]
mod suite;
