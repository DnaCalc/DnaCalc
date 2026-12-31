//! Product-independent repository checks and process support shared with xtask-harness.
#[cfg(target_arch = "wasm32")]
compile_error!("xtask is native-only and must not be built for wasm32");

pub mod arch;
pub mod cargo;
pub mod check;
pub mod covered;
pub mod findings;
pub mod harness;
pub mod health;
pub mod libraries;
pub mod light;
pub mod licence;
pub mod nightly;
pub mod prune;
pub mod refusal_owners;
pub mod rust_source;
mod stuck;
pub mod systems;
pub mod tests;
#[cfg(test)]
mod system_mathematics;
pub mod test_output;
