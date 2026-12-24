//! The covered build of the harness: CalcFunc and CalcFml compiled with a counter for every edge in their
//! code, so that `cargo xtask fuzz smart` sees which parts of a function a question reaches. It has a target
//! folder of its own and leaves every other build as it is.
//!
//! Cargo calls the compiler for this workspace's packages through a wrapper, which is this launcher again
//! ([`as_compiler`]): it adds the compiler's own coverage pass for the two crates, whose counters
//! `smart_fuzz::cover` reads. The pass works with the stable compiler. Linux and Mac builds are covered;
//! elsewhere the fuzzer runs without counters. The Mac's is untried: on Linux the compiler was seen to write the
//! same counters and the same call for `aarch64-apple-darwin`, but nobody has linked them.
use crate::cargo::Workspace;
use crate::harness;
use std::process::{Command, ExitCode};

const AS_COMPILER: &str = "DNACALC_COVERED_COMPILER";
const COVERED: [&str; 2] = ["calc_func", "calc_fml"];
const COUNTERS: [&str; 3] = [
    "-Cpasses=sancov-module",
    "-Cllvm-args=-sanitizer-coverage-level=3",
    "-Cllvm-args=-sanitizer-coverage-inline-8bit-counters",
];

/// What to add to the compiler's arguments for one crate.
fn added(args: &[String]) -> Vec<&'static str> {
    let name = args
        .iter()
        .position(|arg| arg == "--crate-name")
        .and_then(|at| args.get(at + 1));
    match name.map(String::as_str) {
        Some(name) if COVERED.contains(&name) => COUNTERS.to_vec(),
        _ => Vec::new(),
    }
}

/// Runs the compiler when cargo started this program in its place.
pub fn as_compiler() -> Option<ExitCode> {
    std::env::var_os(AS_COMPILER)?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (compiler, rest) = args.split_first()?;
    let status = Command::new(compiler)
        .args(rest)
        .args(added(rest))
        .env_remove(AS_COMPILER)
        .status();
    Some(match status {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).try_into().unwrap_or(1)),
        Err(error) => {
            eprintln!("cannot run {compiler}: {error}");
            ExitCode::FAILURE
        }
    })
}

/// Builds the covered harness and runs it.
pub fn run(args: &[String]) -> ExitCode {
    let built = std::env::current_dir()
        .map_err(|e| format!("no current directory: {e}"))
        .and_then(|cwd| Workspace::load(&cwd))
        .and_then(|ws| {
            let mut environment = Vec::new();
            if cfg!(any(target_os = "linux", target_os = "macos")) {
                let launcher = std::env::current_exe().map_err(|e| e.to_string())?;
                environment = vec![
                    ("RUSTC_WORKSPACE_WRAPPER", launcher.into_os_string()),
                    (AS_COMPILER, "1".into()),
                    ("CARGO_TARGET_DIR", ws.root.join("target/covered").into()),
                ];
            }
            harness::build_in(&ws, "xtask-harness", "release", &environment)
        });
    match built {
        Ok(exe) => harness::run_built(&exe, args),
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_function_and_formula_crates_are_counted() {
        let args = |name: &str| ["--crate-name", name, "--edition=2024"].map(str::to_owned);
        assert_eq!(added(&args("calc_func")), COUNTERS);
        assert!(added(&args("xtask_harness")).is_empty() && added(&[]).is_empty());
    }
}
