//! Build the linked harness in the default workspace target, then run a private copy from
//! target/xtask/run after cargo releases its lock. The child inherits a concrete executable so
//! acceptance subprocesses never start cargo inside a target directory whose outer test run
//! still owns the lock.
use crate::cargo::{self, Workspace};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HARNESS_ENV: &str = "DNACALC_XTASK_HARNESS";

fn executable(ws: &Workspace) -> Result<PathBuf, String> {
    if let Some(exe) = std::env::var_os(HARNESS_ENV) {
        let exe = PathBuf::from(exe);
        return if exe.is_file() {
            Ok(exe)
        } else {
            Err(format!(
                "{HARNESS_ENV} names no executable: {}",
                exe.display()
            ))
        };
    }
    profile_executable(ws, "dev")
}

/// Build into Cargo's standard profile directory and return a runnable copy. The caller owns
/// the copy's directory until its subprocesses exit; workspace builds may replace the original.
pub fn profile_executable(ws: &Workspace, profile: &str) -> Result<PathBuf, String> {
    build_runnable(ws, "xtask-harness", profile)
}

pub(crate) fn build_runnable(
    ws: &Workspace,
    binary: &str,
    profile: &str,
) -> Result<PathBuf, String> {
    build_with_features(ws, binary, profile, &[], &[])
}

/// The harness that compares with Excel's kept answers. Those come from an AMD machine, so on any other processor the four x87
/// instructions that differ between makers are answered by the AMD model (crates/calc-func/Cargo.toml, `x87-amd`).
pub fn comparing_executable(ws: &Workspace, profile: &str) -> Result<PathBuf, String> {
    let processor = std::fs::read_to_string("/proc/cpuinfo").or_else(|_| std::env::var("PROCESSOR_IDENTIFIER"));
    let features: &[&str] =
        if processor.is_ok_and(|p| p.contains("AuthenticAMD")) { &[] } else { &["--features", "calc-func/x87-amd"] };
    build_with_features(ws, "xtask-harness", profile, features, &[])
}

/// The same with settings for cargo, such as another target folder.
pub(crate) fn build_in(
    ws: &Workspace,
    binary: &str,
    profile: &str,
    environment: &[(&str, std::ffi::OsString)],
) -> Result<PathBuf, String> {
    build_with_features(ws, binary, profile, &[], environment)
}

/// Only the growth child includes cell and compilation counters.
pub fn growth_executable(ws: &Workspace) -> Result<PathBuf, String> {
    build_with_features(
        ws,
        "xtask-harness",
        "perf",
        &["--features", "growth-counts"],
        &[],
    )
}

fn build_with_features(
    ws: &Workspace,
    binary: &str,
    profile: &str,
    features: &[&str],
    environment: &[(&str, std::ffi::OsString)],
) -> Result<PathBuf, String> {
    let mut build = Command::new(cargo::cargo_program());
    build.arg("build").args(features);
    build.envs(environment.iter().map(|(name, value)| (name, value)));
    build.current_dir(&ws.root).args([
        "--locked",
        "-p",
        binary,
        "--bin",
        binary,
        "--message-format=json",
        "--profile",
        profile,
    ]);
    let out = cargo::output(&mut build)?;
    eprint!("{}", cargo::text(&out.stderr));
    let stdout = cargo::text(&out.stdout);
    for message in stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
    {
        if message["reason"] == "compiler-message"
            && let Some(rendered) = message["message"]["rendered"].as_str()
        {
            eprint!("{rendered}");
        }
    }
    if !out.status.success() {
        return Err(format!("building {binary} exited with {}", out.status));
    }
    let built = built_executable(&stdout, binary)
        .ok_or_else(|| format!("cargo built no {binary} executable"))?;
    runnable_copy(ws, &built, profile)
}

/// Windows cannot replace a running executable. Each launcher runs its own copy, leaving the
/// Cargo artifact available for a workspace build, including commands nested inside the harness.
fn runnable_copy(ws: &Workspace, built: &Path, profile: &str) -> Result<PathBuf, String> {
    let dir = ws
        .root
        .join("target/xtask/run")
        .join(format!("{}-{profile}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let copy = dir.join(
        built
            .file_name()
            .ok_or("the harness executable has no file name")?,
    );
    std::fs::copy(built, &copy)
        .map_err(|e| format!("cannot copy {} to {}: {e}", built.display(), copy.display()))?;
    Ok(copy)
}

/// Cargo reports the actual executable, including any configured target triple and suffix.
fn built_executable(output: &str, binary: &str) -> Option<PathBuf> {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|artifact| {
            if artifact["reason"] == "compiler-artifact"
                && artifact["target"]["name"] == binary
            {
                artifact["executable"].as_str().map(PathBuf::from)
            } else {
                None
            }
        })
}

/// Removes an owned profile copy after all its subprocesses have exited.
pub struct CopyCleanup(pub PathBuf);

impl Drop for CopyCleanup {
    fn drop(&mut self) {
        if let Some(dir) = self.0.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Run a prebuilt harness and preserve it for nested commands.
pub fn command(exe: &Path, args: &[String]) -> Command {
    let mut command = Command::new(exe);
    command.args(args).env(HARNESS_ENV, exe);
    command
}

/// Runs a harness built for this one command and removes its copy.
pub(crate) fn run_built(exe: &Path, args: &[String]) -> ExitCode {
    let copy = CopyCleanup(exe.to_owned());
    match command(&copy.0, args).status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).try_into().unwrap_or(1)),
        Err(e) => {
            eprintln!("xtask: cannot run {}: {e}", exe.display());
            ExitCode::FAILURE
        }
    }
}

pub fn run(args: &[String]) -> ExitCode {
    let result = std::env::current_dir()
        .map_err(|e| format!("no current directory: {e}"))
        .and_then(|cwd| Workspace::load(&cwd))
        .and_then(|ws| executable(&ws))
        .and_then(|exe| {
            let result = command(&exe, args)
                .status()
                .map_err(|e| format!("cannot run {}: {e}", exe.display()));
            // A nested launcher reuses the parent's copy; only its owner removes it, after exit.
            if std::env::var_os(HARNESS_ENV).is_none() {
                let _ = std::fs::remove_dir_all(exe.parent().expect("the run directory"));
            }
            result
        });
    match result {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).try_into().unwrap_or(1)),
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
    fn cargo_artifacts_name_the_configured_target_executable() {
        let output = r#"{"reason":"compiler-artifact","target":{"name":"xtask"},"executable":"wrong"}
{"reason":"compiler-artifact","target":{"name":"xtask-harness"},"executable":null}
{"reason":"compiler-artifact","target":{"name":"xtask-harness"},"executable":"C:\\build with spaces\\x86_64-pc-windows-msvc\\debug\\xtask-harness.exe"}
{"reason":"build-finished","success":true}"#;
        assert_eq!(
            built_executable(output, "xtask-harness"),
            Some(PathBuf::from(
                r"C:\build with spaces\x86_64-pc-windows-msvc\debug\xtask-harness.exe"
            ))
        );
        assert_eq!(built_executable("not a cargo artifact", "xtask-harness"), None);
        let root = std::env::temp_dir().join(format!("xtask-copy-{}", std::process::id()));
        let ws = Workspace {
            root: root.clone(),
            members: Vec::new(),
        };
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join(format!("xtask-harness{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&source, b"first build").unwrap();
        let copy = runnable_copy(&ws, &source, "dev").unwrap();
        assert!(copy.starts_with(root.join("target/xtask/run")));
        std::fs::write(&source, b"next build").unwrap();
        assert_eq!(std::fs::read(copy).unwrap(), b"first build");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_child_gets_literal_arguments_and_the_prebuilt_harness_for_nested_commands() {
        let args = vec![
            "app".into(),
            "smoke".into(),
            "calc".into(),
            "--case".into(),
            "a block's entry".into(),
        ];
        let exe = Path::new("/some path/xtask-harness");
        let child = command(exe, &args);
        assert_eq!(
            child.get_args().collect::<Vec<_>>(),
            args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>()
        );
        assert!(
            child
                .get_envs()
                .any(|(name, value)| name == HARNESS_ENV && value == Some(exe.as_os_str()))
        );
    }
}
