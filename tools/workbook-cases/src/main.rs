//! `cargo xtask workbook-fuzz`, as a program of its own: see [`workbook_cases::fuzz`].

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    workbook_cases::fuzz::main(&args)
}
