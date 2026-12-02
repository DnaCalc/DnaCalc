//! Native-only: the synchronous conformance suite against the QuickJS backend.
#![cfg(all(not(target_arch = "wasm32"), feature = "engine-quickjs"))]

use calc_js_host::{ExecLimits, JsEngine, QuickJs};

const ENFORCES_LIMITS: bool = true;

fn engine(limits: ExecLimits) -> Box<dyn JsEngine> {
    Box::new(QuickJs::new(limits))
}

#[path = "suite/mod.rs"]
mod suite;
