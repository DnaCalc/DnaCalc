//! `cargo xtask tuned --target <triple> --out <file> -- <arguments of cargo build>`: a recording of the calculation
//! at work, for a release build that the compiler tunes with it (profile-guided optimisation).
//!
//! The compiler then knows which way each branch mostly goes and which functions are called most. It lays the
//! program out for that and changes nothing it calculates. In December 2026 recalculation took 10 to 20% less time.
//!
//! 1. The same build is made once more in `<target dir>/tuned`, with counters in it, together with the C library
//!    and `model-drive`.
//! 2. `model-drive` runs the small workbooks of `cargo xtask bench --models` through that library.
//! 3. `llvm-profdata` joins the counts into `<file>`.
//!
//! The build itself then takes [`PACKAGES`] too and `-Cprofile-use=<file>`: other packages could choose other
//! features, and a function is found in the recording by a name that holds them. A Windows build on another system
//! runs its programs with Wine. `rustup component add llvm-tools` brings `llvm-profdata`.
//!
//! `cargo xtask package onecalc --recording <file>` takes a recording made elsewhere, such as one from a Windows
//! computer for a build on Linux. It must come from the same commit and the same packages.

use crate::cargo::{self, Workspace};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub const USAGE: &str = "usage: cargo xtask tuned --target <triple> --out <file> -- <arguments of cargo build, without --target and --target-dir>";

/// What the recording needs beside the program to build.
pub const PACKAGES: [&str; 4] = ["-p", "calc-hosting-ffi", "-p", "model-drive"];

/// The compiler's flags for a build that uses the recording `file`.
pub fn flags(flags: &str, file: &Path) -> String {
    format!("{flags} -Cprofile-use={}", file.display()).trim_start().to_owned()
}

/// Crates that are compiled without the recording. With it the compiler spent an hour on calc-skin-host, instead of
/// 91 seconds, and the recording holds nothing of that crate: the workbooks run without a window.
const WITHOUT: [&str; 1] = ["calc_skin_host"];

/// Makes `build` a build that uses the recording, except in the crates [`WITHOUT`] it. Cargo can't give one crate
/// other flags, so this program stands between cargo and the compiler ([`rustc`]). It takes the place of sccache,
/// which a new recording would leave without a hit anyway.
pub fn except(build: &mut Command) -> Result<(), String> {
    build.env("RUSTC_WRAPPER", std::env::current_exe().map_err(|why| format!("this program's own file: {why}"))?);
    Ok(())
}

/// Whether cargo called this program in the compiler's place: the first argument is then the compiler.
pub fn is_rustc(command: &str) -> bool {
    Path::new(command).file_stem() == Some(OsStr::new("rustc"))
}

/// Runs the compiler for cargo.
pub fn rustc(compiler: &str, args: &[String]) -> ExitCode {
    match Command::new(compiler).args(for_crate(args)).status() {
        Ok(status) => ExitCode::from(status.code().and_then(|code| u8::try_from(code).ok()).unwrap_or(1)),
        Err(why) => {
            eprintln!("{compiler}: {why}");
            ExitCode::from(1)
        }
    }
}

fn for_crate(args: &[String]) -> Vec<&String> {
    let without = args.windows(2).any(|pair| pair[0] == "--crate-name" && WITHOUT.contains(&pair[1].as_str()));
    args.iter().filter(|arg| !(without && arg.starts_with("-Cprofile-use="))).collect()
}

pub fn run(raw: &[String]) -> ExitCode {
    let (mut target, mut out) = (None, None);
    let mut args = raw.iter();
    let build = loop {
        match (args.next().map(String::as_str), args.next()) {
            (Some("--target"), Some(name)) => target = Some(name.clone()),
            (Some("--out"), Some(file)) => out = Some(PathBuf::from(file)),
            (Some("--"), Some(first)) => break std::iter::once(first).chain(args).collect::<Vec<_>>(),
            _ => break Vec::new(),
        }
    };
    let (Some(target), Some(out), false) = (target, out, build.is_empty()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let recorded = std::env::current_dir().map_err(|why| why.to_string()).and_then(|cwd| Workspace::load(&cwd)).and_then(|ws| {
        let flags = std::env::var("RUSTFLAGS").unwrap_or_default();
        let file = record(&ws, &target, &flags, |dir, flags| {
            let mut command = Command::new(cargo::cargo_program());
            command.current_dir(&ws.root).args(["build", "--release", "--locked", "--target", &target]).args(&build);
            command.args(PACKAGES).arg("--target-dir").arg(dir).env("RUSTFLAGS", flags);
            command
        })?;
        std::fs::copy(&file, &out).map_err(|why| format!("{}: {why}", out.display()))
    });
    match recorded {
        Ok(_) => {
            println!("TUNED {}", out.display());
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("TUNED failed: {why}");
            ExitCode::from(1)
        }
    }
}

/// Makes the recording and gives its file. `build` is the release build for `target`, into a folder and with the
/// compiler's flags, [`PACKAGES`] among its packages.
pub fn record(ws: &Workspace, target: &str, flags: &str, build: impl Fn(&Path, &str) -> Command) -> Result<PathBuf, String> {
    let dir = ws.target_dir().join("tuned");
    let (counts, models, file) = (dir.join("counts"), dir.join("models"), dir.join("recording.profdata"));
    for old in [&counts, &models] {
        if old.exists() {
            std::fs::remove_dir_all(old).map_err(|why| format!("{}: {why}", old.display()))?;
        }
    }
    let join = joins_counts()?;
    println!("TUNED building with counters");
    succeeds(&mut build(&dir, format!("{flags} -Cprofile-generate").trim_start()), "the build with counters")?;
    crate::bench::models::main(&["--save".into(), models.display().to_string(), "--sizes".into(), "s".into()])?;

    let windows = target.contains("windows");
    let built = dir.join(target).join("release");
    let driver = built.join(if windows { "model-drive.exe" } else { "model-drive" });
    let library = built.join(match () {
        () if windows => "dnacalc.dll",
        () if target.contains("apple") => "libdnacalc.dylib",
        () => "libdnacalc.so",
    });
    println!("TUNED running the workbooks");
    let mut drive = if windows && !cfg!(windows) {
        let mut wine = Command::new("wine");
        wine.arg(driver);
        wine
    } else {
        Command::new(driver)
    };
    drive.arg("run").arg(&models).args(["--route", "lib", "--threads", "1", "--repeat", "10", "--library"]).arg(library);
    drive.arg("--out").arg(dir.join("answers")).env("LLVM_PROFILE_FILE", counts.join("%m-%p.profraw"));
    succeeds(&mut drive, "the run of the workbooks")?;
    succeeds(Command::new(join).args([OsStr::new("merge"), OsStr::new("-o"), file.as_os_str(), counts.as_os_str()]), "llvm-profdata")?;
    Ok(file)
}

/// `llvm-profdata` of the compiler in use: another version may not read its counts.
fn joins_counts() -> Result<PathBuf, String> {
    let said = cargo::output(Command::new(cargo::rustc_program()).args(["--print", "target-libdir"]))?;
    let path = Path::new(cargo::text(&said.stdout).trim()).with_file_name("bin").join(format!("llvm-profdata{}", std::env::consts::EXE_SUFFIX));
    if path.is_file() { Ok(path) } else { Err(format!("{} is not there: rustup component add llvm-tools", path.display())) }
}

fn succeeds(command: &mut Command, what: &str) -> Result<(), String> {
    let done = cargo::output(command)?;
    if done.status.success() { Ok(()) } else { Err(format!("{what} failed:\n{}\n{}", cargo::tail(&done.stdout, 10), cargo::tail(&done.stderr, 40))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_excepted_crate_is_compiled_without_the_recording() {
        let args = |name: &str| ["--crate-name", name, "-Ctarget-feature=+crt-static", "-Cprofile-use=/r.profdata"].map(String::from);
        assert_eq!(for_crate(&args("calc_skin_host")), ["--crate-name", "calc_skin_host", "-Ctarget-feature=+crt-static"]);
        assert_eq!(for_crate(&args("calc_engine")).len(), 4);
        assert!(is_rustc("/home/u/.rustup/bin/rustc") && !is_rustc("package"));
    }
}
