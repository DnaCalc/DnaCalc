//! Native-only: the synchronous conformance suite against the Boa backend (Unguarded policy only).
#![cfg(all(not(target_arch = "wasm32"), feature = "engine-boa"))]

use calc_js_host::{Boa, ExecLimits, JsEngine};

/// Boa has no heap ceiling and no wall-clock interrupt, so the limits case does not apply.
const ENFORCES_LIMITS: bool = false;

fn engine(limits: ExecLimits) -> Box<dyn JsEngine> {
    Box::new(Boa::new(limits))
}

#[path = "suite/mod.rs"]
mod suite;
