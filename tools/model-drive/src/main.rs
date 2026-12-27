//! `model-drive`: a workbook driven as a program drives one, many times over: inputs in, calculate, answers out.
//!
//! One case is a workbook and a `<case>.drive.json` beside it (tools/model-drive/README.md). The same case runs over
//! any of the routes below, and every answer is kept to its last bit, so that two runs can be compared for values
//! first and for time second.
#[cfg(target_arch = "wasm32")]
compile_error!("model-drive is native-only");

mod case;
#[cfg(windows)]
mod com;
mod compare;
mod library;
mod run;
mod value;

const USAGE: &str = "usage:
  model-drive run <case.drive.json | folder> --route <lib|model|com:ProgID|excel:window> --out <folder>
                  [--library <dnacalc library>] [--processor <0-3>] [--threads <n>] [--repeat <n>] [--rounds <n>]
                  [--addins <folder of XLLs>]
  model-drive compare <folder> <folder> [--markdown <file>]";

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("run") => run::main(&args[1..]),
        Some("compare") => compare::main(&args[1..]),
        _ => Err(USAGE.to_owned()),
    };
    match done {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::from(1),
        Err(why) => {
            eprintln!("{why}");
            std::process::ExitCode::from(2)
        }
    }
}
