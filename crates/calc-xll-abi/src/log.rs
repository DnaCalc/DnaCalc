//! The add-in call log. `DNACALC_ADDIN_LOG` names a file; every C API callback, object model
//! call and refusal of this process is then written there, one line each. Without it nothing runs.
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static LOG: OnceLock<Option<(Mutex<std::fs::File>, Instant)>> = OnceLock::new();

/// Whether the log is on.
pub fn log_is_on() -> bool {
    std::env::var_os("DNACALC_ADDIN_LOG").is_some_and(|path| !path.is_empty())
}

/// Write one line, which is made only when the log is on.
pub fn log(line: impl FnOnce() -> String) {
    let log = LOG.get_or_init(|| {
        let path = std::env::var_os("DNACALC_ADDIN_LOG").filter(|path| !path.is_empty())?;
        let file = std::fs::File::options().create(true).append(true).open(&path);
        file.map_err(|why| eprintln!("DNACALC_ADDIN_LOG {}: {why}", path.display()))
            .ok()
            .map(|file| (Mutex::new(file), Instant::now()))
    });
    if let Some((file, started)) = log {
        let line = line().replace(['\r', '\n'], " ");
        let thread = std::thread::current().id();
        if let Ok(mut file) = file.lock() {
            let _ = writeln!(file, "{:9.3} {thread:?} {line}", started.elapsed().as_secs_f64());
        }
    }
}

/// One operand in a few words. The operand must be live.
///
/// # Safety
/// `oper` is null or points at a readable operand whose text, if it is one, is readable.
pub unsafe fn brief(oper: *const crate::XlOper12) -> String {
    if oper.is_null() {
        return "null".into();
    }
    let own = unsafe { oper.read_unaligned() };
    unsafe {
        match own.xltype & crate::TYPE_MASK {
            crate::XL_NUM => own.value.number.to_string(),
            crate::XL_INT => own.value.integer.to_string(),
            crate::XL_STR if !own.value.string.is_null() => {
                let length = usize::from(own.value.string.read_unaligned()).min(120);
                let units: Vec<u16> = (1..=length).map(|at| own.value.string.add(at).read_unaligned()).collect();
                format!("{:?}", String::from_utf16_lossy(&units))
            }
            other => format!("type {other:#x}"),
        }
    }
}
