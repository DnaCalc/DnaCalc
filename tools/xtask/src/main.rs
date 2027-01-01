//! The product-independent command. Checks run here; other commands use the separately built
//! harness in the same target directory as the workspace builds and tests.
use xtask::harness;

use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(status) = xtask::covered::as_compiler() {
        return status;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((command, rest)) if command == "check" => xtask::check::run(rest),
        Some((command, rest)) if command == "prune" => xtask::prune::run(rest),
        Some((command, rest)) if command == "nightly" => xtask::nightly::run(rest),
        Some((command, rest)) if command == "libraries" => xtask::libraries::run_command(rest),
        Some((command, rest)) if command == "systems" => xtask::systems::run(rest),
        Some((command, rest)) if command == "health" => xtask::health::run(rest),
        Some((command, rest)) if command == "refusal-owners" => xtask::refusal_owners::run(rest),
        Some((command, rest)) if command == "findings" => xtask::findings::run(rest),
        Some((command, rest)) if command == "tests" => xtask::tests::run(rest),
        Some((command, rest)) if command == "fuzz" && rest.first().is_some_and(|a| a == "smart") => {
            xtask::covered::run(&args)
        }
        _ => harness::run(&args),
    }
}
