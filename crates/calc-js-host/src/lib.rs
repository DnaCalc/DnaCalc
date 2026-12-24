//! Office.js worksheet functions using CalcFml's callable registry.

mod callable;
mod engine;
mod metadata;
mod streams;
#[cfg(any(all(feature = "engine-quickjs", not(target_arch = "wasm32")), all(feature = "engine-v8", not(target_arch = "wasm32")), all(feature = "engine-browser", target_arch = "wasm32"), all(feature = "engine-boa", not(target_arch = "wasm32"))))]
mod office_api;

#[cfg(all(feature = "engine-quickjs", not(target_arch = "wasm32")))]
mod quickjs;

#[cfg(all(feature = "engine-v8", not(target_arch = "wasm32")))]
mod v8_engine;

#[cfg(all(feature = "engine-browser", target_arch = "wasm32"))]
mod browser_engine;

#[cfg(all(feature = "engine-browser", target_arch = "wasm32"))]
mod browser_guest;

#[cfg(all(feature = "engine-boa", not(target_arch = "wasm32")))]
mod boa_backend;

pub use callable::JsAddin;
pub use streams::{JsStreams, StreamNews, StreamsBeside};
pub use engine::{ExecLimits, JsArgument, JsEngine, JsHostError, JsInvocation, JsSettled, JsStart};
pub use metadata::{
    DataType, Dimensionality, FunctionOptions, FunctionResult, FunctionSpec, FunctionsMetadata,
    Parameter,
};
#[cfg(all(feature = "engine-quickjs", not(target_arch = "wasm32")))]
pub use quickjs::QuickJs;
#[cfg(all(feature = "engine-v8", not(target_arch = "wasm32")))]
pub use v8_engine::V8;
#[cfg(all(feature = "engine-browser", target_arch = "wasm32"))]
pub use browser_engine::BrowserWorker;
#[cfg(all(feature = "engine-browser", target_arch = "wasm32"))]
pub use browser_guest::BrowserGuest;
#[cfg(all(feature = "engine-boa", not(target_arch = "wasm32")))]
pub use boa_backend::Boa;
