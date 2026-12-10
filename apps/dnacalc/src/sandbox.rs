//! Install the Linux filesystem rules before the command creates its workbook-owner thread.

use crate::{Cli, Failure, cells, fail, mounts::SandboxMounts};

use std::fs::OpenOptions;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

// Linux UAPI, linux/landlock.h. Read-only and read-write directories both permit native loads.
const EXECUTE: u64 = 1 << 0;
const WRITE_FILE: u64 = 1 << 1;
const READ_FILE: u64 = 1 << 2;
const READ_DIR: u64 = 1 << 3;
const REMOVE_DIR: u64 = 1 << 4;
const REMOVE_FILE: u64 = 1 << 5;
const MAKE_CHAR: u64 = 1 << 6;
const MAKE_DIR: u64 = 1 << 7;
const MAKE_REG: u64 = 1 << 8;
const MAKE_SOCK: u64 = 1 << 9;
const MAKE_FIFO: u64 = 1 << 10;
const MAKE_BLOCK: u64 = 1 << 11;
const MAKE_SYM: u64 = 1 << 12;
const REFER: u64 = 1 << 13;
const TRUNCATE: u64 = 1 << 14;
const IOCTL_DEV: u64 = 1 << 15;
const CREATE_VERSION: libc::c_uint = 1;
const PATH_BENEATH: libc::c_int = 1;
const READ: u64 = EXECUTE | READ_FILE | READ_DIR;
const WRITE: u64 = WRITE_FILE
    | REMOVE_DIR
    | REMOVE_FILE
    | MAKE_DIR
    | MAKE_REG
    | MAKE_SOCK
    | MAKE_FIFO
    | MAKE_SYM
    | REFER
    | TRUNCATE;
const HANDLED: u64 = READ | WRITE | MAKE_CHAR | MAKE_BLOCK;

#[repr(C, packed)]
struct Beneath {
    allowed_access: u64,
    parent_fd: libc::c_int,
}

fn abi_version() -> Result<libc::c_long, String> {
    // SAFETY: the documented version query requires a null pointer and a zero size.
    let version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<u64>(),
            0usize,
            CREATE_VERSION,
        )
    };
    if version < 0 {
        return Err(format!(
            "--sandbox requires Linux Landlock: {}",
            io::Error::last_os_error()
        ));
    }
    if version < 3 {
        return Err(format!(
            "--sandbox needs Landlock ABI 3 for truncation control (kernel has {version})"
        ));
    }
    Ok(version)
}

/// Restrict the initial thread and every thread or subprocess it starts.
fn restrict<'a>(
    abi: libc::c_long,
    directories: impl IntoIterator<Item = (&'a Path, bool)>,
) -> Result<(), String> {
    // The CLI inherits its standard streams. Drop any other inherited handles before confinement.
    // SAFETY: the command has no other threads or live nonstandard descriptors at this point.
    if unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) } < 0 {
        return Err(format!(
            "cannot close inherited descriptors for --sandbox: {}",
            io::Error::last_os_error()
        ));
    }
    let handled = HANDLED | if abi >= 5 { IOCTL_DEV } else { 0 };
    // SAFETY: a pointer to the handled_access_fs field of the Linux ruleset attribute. The
    // kernel accepts the original eight-byte struct because later fields are optional.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &handled,
            size_of::<u64>(),
            0u32,
        )
    };
    if fd < 0 {
        return Err(format!(
            "cannot create Landlock rules: {}",
            io::Error::last_os_error()
        ));
    }
    // SAFETY: a successful create_ruleset returned a new FD owned by this invocation.
    let rules = unsafe { OwnedFd::from_raw_fd(fd as libc::c_int) };
    for (path, write) in directories {
        let parent = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
            .open(path)
            .map_err(|error| format!("cannot open Landlock mount {}: {error}", path.display()))?;
        let attr = Beneath {
            allowed_access: READ | if write { WRITE } else { 0 },
            parent_fd: parent.as_raw_fd(),
        };
        // SAFETY: both FDs and the repr(C, packed) argument stay live through the syscall.
        if unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                rules.as_raw_fd(),
                PATH_BENEATH,
                &attr,
                0u32,
            )
        } < 0
        {
            return Err(format!(
                "cannot add Landlock mount {}: {}",
                path.display(),
                io::Error::last_os_error()
            ));
        }
    }
    // SAFETY: PR_SET_NO_NEW_PRIVS takes a 1 and three zero arguments. The rules FD is live.
    if unsafe {
        libc::prctl(
            libc::PR_SET_NO_NEW_PRIVS,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    } < 0
        || unsafe { libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0u32) } < 0
    {
        return Err(format!(
            "cannot activate Landlock: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(())
}

pub(crate) struct Prepared {
    pub(crate) answers: calc_host_vba::DialogAnswers,
    pub(crate) mounts: SandboxMounts,
}

/// Freeze the configuration and install Landlock on the process's initial thread.
///
/// The caller must meet the process-entry preconditions of `run_process`.
pub(crate) unsafe fn prepare(args: &[String]) -> Result<Option<Cli>, Failure> {
    if !args.iter().any(|arg| arg == "--sandbox")
        || args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--help" | "-h" | "help" | "--version" | "-V"))
        || args.first().is_none_or(|arg| arg != "run")
    {
        return Ok(None);
    }
    let mut cli = crate::parse(args)?;
    if !cli.sandbox {
        return Ok(None);
    }
    let abi = abi_version().map_err(fail)?;
    let answers = cells::read_answers(cli.dialog_answers.as_deref())?;
    let mounts = SandboxMounts::prepare(&cli, &answers)?;
    restrict(abi, mounts.directories()).map_err(fail)?;
    cli.sandbox_plan = Some(Prepared { answers, mounts });
    Ok(Some(cli))
}
