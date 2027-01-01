//! `long-run`: works with DNA Calc on Windows for a long time and finds what grows. README.md says how to run it, what it
//! does and how to read what it finds.
#[cfg(target_arch = "wasm32")]
compile_error!("long-run is native-only");

// Off Windows only the judging runs, for its tests.
#[cfg_attr(not(windows), allow(dead_code))]
mod limits;
#[cfg_attr(not(windows), allow(dead_code))]
mod report;
#[cfg_attr(not(windows), allow(dead_code))]
mod trend;

#[cfg(windows)]
mod counters;
#[cfg(windows)]
mod page;
#[cfg(windows)]
mod planted;
#[cfg(windows)]
mod program;
#[cfg(windows)]
mod rounds;
#[cfg(windows)]
mod run;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    let done = run::main(&args);
    #[cfg(not(windows))]
    let done: Result<bool, String> = match args.as_slice() {
        [verb, rest @ ..] if verb == "report" => report::again(rest),
        _ => Err("long-run works with DNA Calc on Windows. Here it only writes a report again: long-run report <folder>".into()),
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
