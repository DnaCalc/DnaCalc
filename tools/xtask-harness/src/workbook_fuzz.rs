//! `cargo xtask workbook-fuzz`: builds the workbook fuzzer (`tools/workbook-cases`,
//! docs/design/workbook-fuzzer.md) optimised, with the engine's own checks on, and runs it.
//!
//! `--cover` builds it a second time, in a target folder of its own, with a counter in every branch of
//! this workspace's code and its dependencies, so that a case is also kept for reaching new code.

use std::path::Path;
use std::process::{Command, ExitCode};

pub const USAGE: &str = "cargo xtask workbook-fuzz [--cover] run [--seconds <S>] [--jobs <N>] [--seed <N>] \
[--out <dir>] [--corpus <dir>]... | check <case.json>... [--property <name>] | shrink <case.json> \
[--property <name>] [--out <case.json>] | questions --corpus <dir>... --out <dir> \
[--count <N>] | files [--target all|xlsx|xlsb|xls|vba] [--seconds <S>] [--out <dir>]";

/// LLVM's own coverage pass, with a one-byte counter for each edge.
const COUNTERS: &str = "-Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=3 \
-Cllvm-args=-sanitizer-coverage-inline-8bit-counters";

/// The triple this compiler builds for. Naming it keeps `RUSTFLAGS` off build scripts and macros.
fn host() -> Option<String> {
    let output = Command::new("rustc").arg("-vV").output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(str::to_owned)
}

pub fn run(args: &[String]) -> ExitCode {
    // The readers need no optimised build, and a nightly step runs them.
    if args.first().is_some_and(|verb| verb == "files") {
        return workbook_cases::readers::run(&args[1..]);
    }
    let (cover, args) = match args.split_first() {
        Some((first, rest)) if first == "--cover" => (true, rest),
        _ => (false, args),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), Into::into);
    let mut build = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    build.args([
        "build",
        "--profile",
        "fuzz",
        "-p",
        "workbook-cases",
        "--bin",
        "workbook-fuzz",
    ]);
    let mut program = target.clone();
    if cover {
        let Some(host) = host() else {
            eprintln!("workbook-fuzz: rustc -vV names no host");
            return ExitCode::from(2);
        };
        program.push("cover");
        build
            .args(["--target", &host])
            .arg("--target-dir")
            .arg(&program)
            .env("RUSTFLAGS", COUNTERS);
        program.push(host);
    }
    program.push("fuzz");
    program.push(format!("workbook-fuzz{}", std::env::consts::EXE_SUFFIX));
    match build.status() {
        Ok(status) if status.success() => {}
        Ok(_) => return ExitCode::from(2),
        Err(why) => {
            eprintln!("workbook-fuzz: cargo: {why}");
            return ExitCode::from(2);
        }
    }
    match Command::new(&program).args(args).status() {
        Ok(status) => ExitCode::from(
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(2),
        ),
        Err(why) => {
            eprintln!("workbook-fuzz: {}: {why}", program.display());
            ExitCode::from(2)
        }
    }
}
