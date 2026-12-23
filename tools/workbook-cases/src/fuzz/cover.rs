//! Which places of the engine a case reached. A build with LLVM's 8-bit counters
//! (`cargo xtask workbook-fuzz --cover`) hands its counters over here before `main`; any other build
//! has none, and the fuzzer then goes by what a case showed alone.

use std::sync::Mutex;

/// The counters of each module, as an address and a length. They live as long as the process.
static COUNTERS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// Called by every instrumented module as it is loaded.
///
/// # Safety
///
/// `start..stop` is the module's own array of counters, which is never freed. LLVM writes the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __sanitizer_cov_8bit_counters_init(start: *mut u8, stop: *mut u8) {
    let place = (start as usize, stop as usize - start as usize);
    if let Ok(mut held) = COUNTERS.lock()
        && place.1 > 0
        && !held.contains(&place)
    {
        held.push(place);
    }
}

/// Called beside the counters' own call; the table of addresses is not used.
///
/// # Safety
///
/// Nothing is read through the pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __sanitizer_cov_pcs_init(_start: *const usize, _stop: *const usize) {}

fn each(mut visit: impl FnMut(usize, &mut u8)) {
    let held = COUNTERS.lock().expect("no panic under the lock");
    let mut place = 0;
    for (start, length) in held.iter() {
        // SAFETY: the counters live as long as the process, and the fuzzer runs cases on one thread at a time.
        // A calculation's helper threads have ended when its call returns.
        let counters = unsafe { std::slice::from_raw_parts_mut(*start as *mut u8, *length) };
        for counter in counters {
            if *counter != 0 {
                visit(place, counter);
            }
            place += 1;
        }
    }
}

/// Whether this build counts.
pub(crate) fn counts() -> bool {
    !COUNTERS.lock().expect("no panic under the lock").is_empty()
}

/// Sets every counter to 0.
pub(crate) fn clear() {
    each(|_, counter| *counter = 0);
}

/// The places reached since [`clear`], each with how often in steps: once, twice, three times, up to 7, 15, 31, 127
/// and more.
pub(crate) fn reached() -> Vec<u64> {
    let mut out = Vec::new();
    each(|place, counter| {
        let step = match *counter {
            0..=3 => u64::from(*counter),
            4..=7 => 4,
            8..=15 => 5,
            16..=31 => 6,
            32..=127 => 7,
            _ => 8,
        };
        // Far from the hashed behaviours, which fill the whole range evenly.
        out.push((place as u64) << 4 | step);
    });
    out
}
