//! `dnacalc`: see `dnacalc --help` and `lib.rs`.
fn main() -> std::process::ExitCode {
    calc_addin_host::prepare_process();
    let args = std::env::args().skip(1).collect();
    // SAFETY: this is the initial thread and the command has acquired no nonstandard descriptors.
    std::process::ExitCode::from(unsafe { dnacalc::run_process(args) })
}
