//! Test programs that no longer answer. A program that waits for ever, or that Windows keeps after a crash for a message
//! nobody will close, held a whole machine until its job was given up, and nothing said which program it was.
use crate::cargo;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

/// A running program: its number, the number of the one that started it, and its command.
#[derive(Clone, Debug, PartialEq)]
struct Running {
    id: u32,
    parent: u32,
    command: String,
}

/// Reads `number number command` lines.
fn read(text: &str) -> Vec<Running> {
    text.lines()
        .filter_map(|line| {
            let (id, rest) = line.trim().split_once(char::is_whitespace)?;
            let (parent, command) = rest.trim_start().split_once(char::is_whitespace).unwrap_or((rest.trim(), ""));
            Some(Running { id: id.parse().ok()?, parent: parent.parse().ok()?, command: command.trim().to_owned() })
        })
        .collect()
}

/// All that `above` started, and what those started.
fn below(all: &[Running], above: u32) -> Vec<Running> {
    let mut found: Vec<Running> = Vec::new();
    let mut from = vec![above];
    while let Some(parent) = from.pop() {
        for one in all.iter().filter(|one| one.parent == parent && one.id != parent) {
            if !found.contains(one) {
                from.push(one.id);
                found.push(one.clone());
            }
        }
    }
    found
}

/// Whether it is a test program that cargo made: they stand in `deps`.
fn is_test(one: &Running) -> bool {
    let command = one.command.replace('\\', "/");
    let program = command.split(" --").next().unwrap_or("");
    program.contains("/deps/") && !program.contains("rustc")
}

fn said(command: &mut Command) -> String {
    command.output().map(|output| cargo::text(&output.stdout)).unwrap_or_default()
}

fn running() -> Vec<Running> {
    read(&if cfg!(windows) {
        said(Command::new("powershell").args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_Process | ForEach-Object { \"$($_.ProcessId) $($_.ParentProcessId) $($_.CommandLine)\" }",
        ]))
    } else {
        said(Command::new("ps").args(["-A", "-ww", "-o", "pid=,ppid=,args="]))
    })
}

/// What every thread of the program is doing, where the machine has a tool that tells.
fn stacks(test: &Running) -> String {
    let id = test.id.to_string();
    if cfg!(windows) {
        // The names of our functions are in the file beside the program.
        let program = test.command.trim_start_matches('"').split(".exe").next().unwrap_or("");
        let symbols = Path::new(program).parent().unwrap_or(Path::new("."));
        said(Command::new(r"C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe").arg("-y").arg(symbols).args(["-pv", "-p", &id, "-lines", "-c", "~*kc 60; q"]))
    } else if cfg!(target_os = "macos") {
        said(Command::new("sample").args([&id, "2"]))
    } else {
        said(Command::new("gdb").args(["-p", &id, "-batch", "-ex", "thread apply all bt 60"]))
    }
}

fn stop(id: u32) {
    let id = id.to_string();
    let _ = if cfg!(windows) {
        Command::new("taskkill").args(["/F", "/T", "/PID", &id]).output()
    } else {
        Command::new("kill").args(["-9", &id]).output()
    };
}

/// Waits for `child`, which writes to `log`. When nothing has been written for `quiet` and a test program runs, what it is
/// doing goes to `file`, and it is stopped, so that the other test programs still run. Cargo then reports it as failed.
pub fn wait(child: &mut Child, log: &Path, file: &mut File, quiet: Duration) -> std::io::Result<ExitStatus> {
    let mut size = 0;
    let mut since = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(500));
        let now = fs::metadata(log)?.len();
        if now != size {
            (size, since) = (now, Instant::now());
        } else if since.elapsed() >= quiet {
            let started = below(&running(), child.id());
            for test in started.iter().filter(|one| is_test(one)) {
                writeln!(file, "STUCK {} wrote nothing for {} minutes. It started {:?}", test.command, quiet.as_secs() / 60, below(&started, test.id))?;
                writeln!(file, "{}", stacks(test))?;
                stop(test.id);
            }
            since = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_program_is_found_below_cargo() {
        let all = read(
            "  10 1 cargo test\n 11 10 C:\\x\\cargo.exe test -p a\n12 11 D:\\a\\target\\debug\\deps\\it-0a1b.exe --show-output\n13 12 powershell.exe -File x.ps1\n\
             14 11 /t/bin/rustc --crate-name a -L dependency=/a/target/debug/deps\n15 1 /b/target/debug/deps/other-1\n16 11\n",
        );
        assert_eq!(all.len(), 7);
        let started = below(&all, 10);
        assert_eq!(started.iter().map(|one| one.id).collect::<std::collections::BTreeSet<_>>(), [11, 12, 13, 14, 16].into());
        assert_eq!(started.iter().filter(|one| is_test(one)).map(|one| one.id).collect::<Vec<_>>(), [12]);
        assert_eq!(below(&started, 12).len(), 1);
    }

    /// Native-only: starts a shell script, as cargo starts a test program.
    #[cfg(unix)]
    #[test]
    fn a_program_that_waits_for_ever_is_stopped_and_named() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("dnacalc-stuck-{}", std::process::id()));
        fs::create_dir_all(folder.join("deps")).unwrap();
        let program = folder.join("deps/waits");
        fs::write(&program, "#!/bin/sh\necho begins\nwhile :; do sleep 1; done\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let log = folder.join("log");
        let mut file = fs::OpenOptions::new().create(true).append(true).open(&log).unwrap();
        let mut child = Command::new("sh")
            .args(["-c", &format!("sh {}; echo ended $?", program.display())])
            .stdout(file.try_clone().unwrap())
            .spawn()
            .unwrap();
        assert!(wait(&mut child, &log, &mut file, Duration::from_secs(2)).unwrap().success());
        let text = fs::read_to_string(&log).unwrap();
        assert!(text.contains("begins") && text.contains("STUCK") && text.contains("deps/waits") && text.contains("ended 137"), "{text}");
        fs::remove_dir_all(folder).unwrap();
    }
}
