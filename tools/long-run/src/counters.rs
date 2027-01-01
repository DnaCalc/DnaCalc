//! What Windows counts of a program and of the browser processes it started, read from outside.
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use windows_sys::Wdk::System::Threading::NtQueryInformationProcess;
use windows_sys::Win32::Foundation::{CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, INVALID_HANDLE_VALUE, UNICODE_STRING};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GetProcessTimes, OpenProcess, PROCESS_DUP_HANDLE,
    PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};

/// One process that belongs to the program.
#[derive(Clone, Debug)]
pub struct Process {
    pub id: u32,
    threads: u32,
    started: u64,
    /// `program`, or what the browser uses it for: `browser`, `renderer`, `gpu-process`, `utility`…
    pub role: String,
}

struct Open(HANDLE);

impl Open {
    fn process(id: u32, rights: u32) -> Option<Open> {
        // SAFETY: a plain call; a handle that comes back is closed in `drop`.
        let handle = unsafe { OpenProcess(rights, 0, id) };
        (!handle.is_null()).then_some(Open(handle))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the handle is ours.
        unsafe { CloseHandle(self.0) };
    }
}

fn every_process() -> Vec<(u32, u32, u32)> {
    let mut all = Vec::new();
    // SAFETY: the entry says its own size, and the snapshot is closed at the end.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return all;
        }
        let snapshot = Open(snapshot);
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot.0, &mut entry) != 0;
        while more {
            all.push((entry.th32ProcessID, entry.th32ParentProcessID, entry.cntThreads));
            more = Process32NextW(snapshot.0, &mut entry) != 0;
        }
    }
    all
}

/// The time a process started, in Windows' units. A number of an ended process can come back as another's.
fn started(process: &Open) -> u64 {
    // SAFETY: four places for four times.
    unsafe {
        let mut times = [zeroed(), zeroed(), zeroed(), zeroed()];
        let [made, ended, kernel, user] = &mut times;
        if GetProcessTimes(process.0, made, ended, kernel, user) == 0 {
            return 0;
        }
        (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime)
    }
}

fn start_of(id: u32) -> u64 {
    Open::process(id, PROCESS_QUERY_INFORMATION).map_or(0, |process| started(&process))
}

/// Whether this process, and not a later one with its number, still runs.
pub fn runs(process: &Process) -> bool {
    every_process().iter().any(|one| one.0 == process.id) && start_of(process.id) == process.started
}

/// An answer whose length only Windows knows, as the words it is made of.
fn information(process: &Open, what: i32) -> Option<Vec<u64>> {
    let mut answer = vec![0u64; 1024];
    for _ in 0..12 {
        let mut needs = 0;
        // SAFETY: the buffer has the length that is given.
        let status = unsafe {
            NtQueryInformationProcess(process.0, what, answer.as_mut_ptr().cast(), (answer.len() * 8) as u32, &mut needs)
        };
        match status {
            0 => return Some(answer),
            // STATUS_INFO_LENGTH_MISMATCH, STATUS_BUFFER_TOO_SMALL, STATUS_BUFFER_OVERFLOW.
            -1073741820 | -1073741789 | -2147483643 => answer.resize((needs as usize / 8 + 512).max(answer.len() * 2), 0),
            _ => return None,
        }
    }
    None
}

const COMMAND_LINE: i32 = 60;
const HANDLES: i32 = 51;

fn command_line(process: &Open) -> String {
    let Some(answer) = information(process, COMMAND_LINE) else { return String::new() };
    // SAFETY: Windows wrote a UNICODE_STRING at the start, whose text lies in the same buffer.
    unsafe {
        let text = &*answer.as_ptr().cast::<UNICODE_STRING>();
        if text.Buffer.is_null() {
            return String::new();
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text.Buffer, usize::from(text.Length) / 2))
    }
}

/// The program and every process below it that runs now.
pub fn family(program: u32) -> Vec<Process> {
    let all = every_process();
    let mut found: Vec<Process> = all.iter().filter(|one| one.0 == program)
        .map(|one| Process { id: one.0, threads: one.2, started: start_of(one.0), role: "program".into() }).collect();
    let mut at = 0;
    while at < found.len() {
        let (parent, since) = (found[at].id, found[at].started);
        for (id, above, threads) in &all {
            if *above != parent || found.iter().any(|one| one.id == *id) {
                continue;
            }
            let Some(process) = Open::process(*id, PROCESS_QUERY_INFORMATION) else { continue };
            let began = started(&process);
            if began < since {
                continue;
            }
            let line = command_line(&process);
            let role = line.split("--type=").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap_or(
                if line.contains("msedgewebview2") { "browser" } else { "other" },
            );
            found.push(Process { id: *id, threads: *threads, started: began, role: role.trim_matches('"').to_owned() });
        }
        at += 1;
    }
    found
}

/// The counts of one process, by name. `None`: it has ended.
pub fn read(process: &Process) -> Option<BTreeMap<&'static str, f64>> {
    let open = Open::process(process.id, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let mut counts = BTreeMap::new();
    // SAFETY: each call writes into a place of its own, whose size it is told.
    unsafe {
        let mut handles = 0;
        if GetProcessHandleCount(open.0, &mut handles) == 0 {
            return None;
        }
        counts.insert("handles", f64::from(handles));
        counts.insert("gdi", f64::from(GetGuiResources(open.0, 0)));
        counts.insert("user", f64::from(GetGuiResources(open.0, 1)));
        counts.insert("threads", f64::from(process.threads));
        let mut memory: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        memory.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if K32GetProcessMemoryInfo(open.0, (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(), memory.cb) != 0 {
            let kb = |bytes: usize| bytes as f64 / 1024.0;
            counts.insert("private_kb", kb(memory.PrivateUsage));
            counts.insert("working_kb", kb(memory.WorkingSetSize));
            counts.insert("paged_pool_kb", kb(memory.QuotaPagedPoolUsage));
            counts.insert("nonpaged_pool_kb", kb(memory.QuotaNonPagedPoolUsage));
        }
    }
    Some(counts)
}

#[repr(C)]
struct HandleLine {
    handle: HANDLE,
    count: usize,
    pointers: usize,
    access: u32,
    kind: u32,
    attributes: u32,
    reserved: u32,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryObject(handle: HANDLE, what: i32, answer: *mut c_void, length: u32, needs: *mut u32) -> i32;
}

/// The names of Windows' kinds of handle, learned as they are met.
#[derive(Default)]
pub struct Kinds(BTreeMap<u32, String>);

impl Kinds {
    /// How many handles of each kind the process has: `Event` 120, `File` 41…
    pub fn count(&mut self, process: u32) -> BTreeMap<String, u32> {
        let mut counts = BTreeMap::new();
        let Some(open) = Open::process(process, PROCESS_QUERY_INFORMATION | PROCESS_DUP_HANDLE) else { return counts };
        let Some(answer) = information(&open, HANDLES) else { return counts };
        let lines = answer[0] as usize;
        // SAFETY: Windows wrote the number of lines, a reserved word, and then the lines.
        let lines = unsafe { std::slice::from_raw_parts(answer.as_ptr().add(2).cast::<HandleLine>(), lines) };
        for line in lines {
            let name = self.0.get(&line.kind).cloned().or_else(|| {
                let name = kind_of(&open, line.handle)?;
                self.0.insert(line.kind, name.clone());
                Some(name)
            });
            *counts.entry(name.unwrap_or_else(|| format!("kind {}", line.kind))).or_default() += 1;
        }
        counts
    }
}

fn kind_of(process: &Open, handle: HANDLE) -> Option<String> {
    // SAFETY: the copy is ours and closed; the answer begins with a UNICODE_STRING into the same buffer. The type is
    // asked for and never the name, which can wait for ever on a pipe.
    unsafe {
        let mut copy = std::ptr::null_mut();
        if DuplicateHandle(process.0, handle, GetCurrentProcess(), &mut copy, 0, 0, DUPLICATE_SAME_ACCESS) == 0 {
            return None;
        }
        let copy = Open(copy);
        let mut answer = vec![0u64; 256];
        let mut needs = 0;
        if NtQueryObject(copy.0, 2, answer.as_mut_ptr().cast(), 2048, &mut needs) != 0 {
            return None;
        }
        let text = &*answer.as_ptr().cast::<UNICODE_STRING>();
        (!text.Buffer.is_null())
            .then(|| String::from_utf16_lossy(std::slice::from_raw_parts(text.Buffer, usize::from(text.Length) / 2)))
    }
}
