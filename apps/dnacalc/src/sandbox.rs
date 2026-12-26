//! Install the Linux sandbox before the command creates its workbook-owner thread: Landlock rules for the mounted
//! folders, TCP, signals and abstract UNIX sockets, and a seccomp filter that refuses new sockets, so native code the
//! run loads reaches neither files outside the mounts nor the network, other processes or local services.

use crate::{Cli, Failure, cells, fail, mounts};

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
// Landlock network rights (ABI 4) and scopes (ABI 6). No rule grants them, so every TCP bind and connect, every
// signal to a process outside the sandbox and every abstract UNIX socket outside it is refused.
const NET_BIND_TCP: u64 = 1 << 0;
const NET_CONNECT_TCP: u64 = 1 << 1;
const SCOPE_ABSTRACT_UNIX_SOCKET: u64 = 1 << 0;
const SCOPE_SIGNAL: u64 = 1 << 1;
/// The first Landlock ABI with scopes (Linux 6.12).
const SCOPED_ABI: libc::c_long = 6;

/// `struct landlock_ruleset_attr` as of ABI 6.
#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

// Classic BPF for the seccomp filter (linux/filter.h, linux/seccomp.h, linux/audit.h).
const BPF_LD_W_ABS: u16 = 0x20;
const BPF_JEQ_K: u16 = 0x15;
const BPF_JGE_K: u16 = 0x35;
const BPF_JSET_K: u16 = 0x45;
const BPF_RET_K: u16 = 0x06;
const SECCOMP_SET_MODE_FILTER: libc::c_uint = 1;
const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
/// x32 system calls carry this bit on x86-64; none exists on aarch64.
const X32_SYSCALL_BIT: u32 = 0x4000_0000;
#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: Option<u32> = Some(0xC000_003E);
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: Option<u32> = Some(0xC000_00B7);
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const AUDIT_ARCH: Option<u32> = None;

#[repr(C)]
#[derive(Clone, Copy)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

#[repr(C)]
struct SockFprog {
    len: libc::c_ushort,
    filter: *const SockFilter,
}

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
    if version < SCOPED_ABI {
        return Err(format!(
            "--sandbox needs Landlock ABI {SCOPED_ABI} (Linux 6.12) to close the network, signals and abstract \
             sockets as well as files (kernel has {version})"
        ));
    }
    if AUDIT_ARCH.is_none() {
        return Err("--sandbox filters system calls on x86-64 and aarch64 only".into());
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
    let attr = RulesetAttr {
        handled_access_fs: HANDLED | if abi >= 5 { IOCTL_DEV } else { 0 },
        handled_access_net: NET_BIND_TCP | NET_CONNECT_TCP,
        scoped: SCOPE_ABSTRACT_UNIX_SOCKET | SCOPE_SIGNAL,
    };
    // SAFETY: a live ruleset attribute of the size passed; the kernel (ABI 6 or later, checked by abi_version) reads
    // all three fields.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attr,
            size_of::<RulesetAttr>(),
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
    deny_system_calls()
}

/// System calls that reach another process, a local service or more of the kernel, and that neither a run nor what it
/// loads has a use for. Landlock covers none of the sockets but TCP (so a UNIX socket path such as the session bus
/// needs this), nor System V and POSIX queues and shared memory, nor the person's keys. It does refuse to trace
/// or read a process outside the sandbox; those calls are here as well because they cost nothing.
const REFUSED: [libc::c_long; 28] = [
    libc::SYS_socket,
    libc::SYS_io_uring_setup, libc::SYS_io_uring_enter, libc::SYS_io_uring_register,
    libc::SYS_ptrace, libc::SYS_process_vm_readv, libc::SYS_process_vm_writev,
    libc::SYS_pidfd_open, libc::SYS_pidfd_getfd, libc::SYS_kcmp,
    libc::SYS_shmget, libc::SYS_shmat, libc::SYS_shmctl,
    libc::SYS_msgget, libc::SYS_msgsnd, libc::SYS_msgrcv, libc::SYS_semget, libc::SYS_semtimedop,
    libc::SYS_mq_open,
    libc::SYS_keyctl, libc::SYS_add_key, libc::SYS_request_key,
    libc::SYS_unshare, libc::SYS_setns, libc::SYS_mount,
    libc::SYS_bpf, libc::SYS_userfaultfd, libc::SYS_perf_event_open,
];

/// The filter of system calls: [`REFUSED`] gives EACCES, as do a new user namespace and text put into the terminal
/// that the command was started from. A system call of another architecture ends the process.
fn system_call_filter(arch: u32) -> Vec<SockFilter> {
    let statement = |code, k| SockFilter { code, jt: 0, jf: 0, k };
    let refuse = statement(BPF_RET_K, SECCOMP_RET_ERRNO | libc::EACCES as u32);
    let load_number = statement(BPF_LD_W_ABS, 0); // seccomp_data.nr
    let mut filter = vec![
        statement(BPF_LD_W_ABS, 4), // seccomp_data.arch
        SockFilter { code: BPF_JEQ_K, jt: 1, jf: 0, k: arch },
        statement(BPF_RET_K, SECCOMP_RET_KILL_PROCESS),
        load_number,
        SockFilter { code: BPF_JGE_K, jt: 0, jf: 1, k: X32_SYSCALL_BIT },
        refuse,
    ];
    for call in REFUSED {
        filter.extend([SockFilter { code: BPF_JEQ_K, jt: 0, jf: 1, k: call as u32 }, refuse]);
    }
    // The flags of clone3 are behind a pointer. Without it the C library uses clone.
    filter.extend([
        SockFilter { code: BPF_JEQ_K, jt: 0, jf: 1, k: libc::SYS_clone3 as u32 },
        statement(BPF_RET_K, SECCOMP_RET_ERRNO | libc::ENOSYS as u32),
    ]);
    // The low half of the first argument, on a little-endian machine, as both architectures here are.
    filter.extend([
        SockFilter { code: BPF_JEQ_K, jt: 0, jf: 3, k: libc::SYS_clone as u32 },
        statement(BPF_LD_W_ABS, 16),
        SockFilter { code: BPF_JSET_K, jt: 0, jf: 1, k: libc::CLONE_NEWUSER as u32 },
        refuse,
        load_number,
    ]);
    filter.extend([
        SockFilter { code: BPF_JEQ_K, jt: 0, jf: 4, k: libc::SYS_ioctl as u32 },
        statement(BPF_LD_W_ABS, 24), // the second argument
        SockFilter { code: BPF_JEQ_K, jt: 1, jf: 0, k: libc::TIOCSTI as u32 },
        SockFilter { code: BPF_JEQ_K, jt: 0, jf: 1, k: libc::TIOCLINUX as u32 },
        refuse,
    ]);
    filter.push(statement(BPF_RET_K, SECCOMP_RET_ALLOW));
    filter
}

/// Installs [`system_call_filter`]. The run's own work needs none of what it refuses; inherited sockets were closed
/// above.
fn deny_system_calls() -> Result<(), String> {
    let arch = AUDIT_ARCH.ok_or("--sandbox filters system calls on x86-64 and aarch64 only")?;
    let filter = system_call_filter(arch);
    let program = SockFprog {
        len: filter.len() as libc::c_ushort,
        filter: filter.as_ptr(),
    };
    // SAFETY: the program and its filter array stay live through the call; no_new_privs is already set.
    if unsafe { libc::syscall(libc::SYS_seccomp, SECCOMP_SET_MODE_FILTER, 0u32, &program) } < 0 {
        return Err(format!(
            "cannot install the --sandbox system call filter: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(())
}

pub(crate) struct Prepared {
    pub(crate) answers: calc_host_vba::DialogAnswers,
    pub(crate) mounts: calc_host_vba::macro_files::MacroFilePlan,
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
    let mounts = mounts::plan(&cli, Some(&answers))?;
    restrict(abi, mounts.directories()).map_err(fail)?;
    cli.sandbox_plan = Some(Prepared { answers, mounts });
    Ok(Some(cli))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: the kernel's own filter, which holds for the thread that installs it.
    #[test]
    fn a_filtered_thread_reaches_no_other_process_and_still_starts_threads() {
        if AUDIT_ARCH.is_none() {
            return;
        }
        std::thread::spawn(|| {
            // SAFETY: plain system calls without pointers.
            let refused = |call: libc::c_long, first: libc::c_long, second: libc::c_long| {
                let made = unsafe { libc::syscall(call, first, second, 0, 0, 0, 0) };
                made < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EACCES)
            };
            // SAFETY: as in `restrict`.
            assert_eq!(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) }, 0);
            deny_system_calls().unwrap();
            for call in REFUSED {
                assert!(refused(call, 0, 0), "{call}");
            }
            assert!(refused(libc::SYS_clone, libc::c_long::from(libc::CLONE_NEWUSER | libc::SIGCHLD), 0));
            assert!(refused(libc::SYS_ioctl, 0, libc::TIOCSTI as libc::c_long));
            assert!(!refused(libc::SYS_ioctl, 0, libc::TIOCGWINSZ as libc::c_long));
            assert_eq!(std::thread::spawn(|| 7).join().unwrap(), 7);
        })
        .join()
        .unwrap();
    }
}
