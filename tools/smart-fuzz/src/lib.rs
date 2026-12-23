//! What the function fuzzer and the workbook fuzzer share (dc-ztvv.26, docs/design/workbook-fuzzer.md).
//!
//! The two fuzzers ask different questions and are judged differently: a function's answer by Excel, asked in
//! large batches, and a workbook's by properties that need no Excel. So nothing here runs a case or knows
//! what one is. Each part is a state machine that proposes work and is told what came of it, whether that
//! takes a microsecond or a day:
//!
//! - [`rng`]: repeatable random draws, the same on every platform;
//! - [`choices`]: a case as the list of the choices that made it, for generators that have no better form;
//! - [`corpus`]: the cases that showed new behaviour, and which of them to change next;
//! - [`cover`]: which places of our own code a case reached, in a build that counts them;
//! - [`learn`]: which generators find things for their cost, with what a parent knows passed to its children;
//! - [`shrink`]: from a failing case to a small one;
//! - [`finding`]: the record of a finding and the count of its repeats.
//!
//! No file, clock or process is touched here, and no function of the platform's maths library is called.

pub mod choices;
pub mod corpus;
pub mod cover;
pub mod finding;
pub mod learn;
pub mod rng;
pub mod shrink;

pub use choices::Choices;
pub use corpus::Corpus;
pub use finding::{Finding, Findings};
pub use learn::{Arms, Observation};
pub use rng::Rng;
pub use shrink::{Reduce, Shrinker, Verdict};

/// FNV-1a over `bytes`: a stable 64-bit name for a behaviour or a case.
pub fn hash64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}
