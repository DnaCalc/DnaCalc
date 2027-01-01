//! `model-drive`: a workbook driven as a program drives one, many times over: inputs in, calculate, answers out.
//!
//! One case is a workbook and a `<case>.drive.json` beside it (tools/model-drive/README.md). The same case runs over
//! any of the routes below, and every answer is kept to its last bit, so that two runs can be compared for values
//! first and for time second.
//!
//! It is a library too, for its COM client: `tools/long-run` works with DNA Calc through it.
#[cfg(target_arch = "wasm32")]
compile_error!("model-drive is native-only");

pub mod case;
#[cfg(windows)]
pub mod com;
pub mod compare;
pub mod library;
pub mod run;
pub mod value;

pub const USAGE: &str = "usage:
  model-drive run <case.drive.json | folder> --route <lib|model|com:ProgID|excel:window> --out <folder>
                  [--library <dnacalc library>] [--processor <0-3>] [--threads <n>] [--repeat <n>] [--rounds <n>]
                  [--addins <folder of XLLs>]
  model-drive compare <folder> <folder> [--markdown <file>]";
