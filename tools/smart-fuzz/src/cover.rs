//! Which places of our own code a case reached. A build with LLVM's 8-bit counters (`cargo xtask fuzz smart`,
//! `cargo xtask workbook-fuzz --cover`) hands its counters over here before `main`; any other build has none,
//! and a fuzzer then goes by what a case showed alone.
//!
//! The numbers say nothing from one build to the next: a kept case is run again to learn what it reaches.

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

/// Hands every counter that is not 0 to `visit`, with the number of its place.
fn each(mut visit: impl FnMut(usize, &mut u8)) {
    let held = COUNTERS.lock().expect("no panic under the lock");
    let mut first = 0;
    for (start, length) in held.iter() {
        // SAFETY: the counters live as long as the process, and the fuzzer runs cases on one thread at a time.
        // A calculation's helper threads have ended when its call returns.
        let counters = unsafe { std::slice::from_raw_parts_mut(*start as *mut u8, *length) };
        // Nearly all are 0, so eight are looked at together.
        for (group, eight) in counters.chunks_mut(8).enumerate() {
            if eight.iter().all(|counter| *counter == 0) {
                continue;
            }
            for (at, counter) in eight.iter_mut().enumerate().filter(|(_, counter)| **counter != 0) {
                visit(first + group * 8 + at, counter);
            }
        }
        first += length;
    }
}

/// The number of places this build counts; 0 in a build without counters.
pub fn places() -> usize {
    COUNTERS.lock().expect("no panic under the lock").iter().map(|(_, length)| length).sum()
}

/// Sets every counter to 0.
pub fn clear() {
    each(|_, counter| *counter = 0);
}

/// The places reached since [`clear`], each with how often in steps: once, twice, three times, up to 7, 15, 31, 127
/// and more, so that a loop run ten times differs from one run twice. [`place`] gives the place alone.
pub fn reached() -> Vec<u64> {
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

/// The place of one of [`reached`]'s numbers, however often it was reached.
pub fn place(reached: u64) -> u64 {
    reached >> 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_handed_over_are_read_and_cleared() {
        let counters: &'static mut [u8] = Box::leak(vec![0u8; 21].into_boxed_slice());
        let start = counters.as_mut_ptr();
        // SAFETY: the box is never freed, and only this test touches it.
        unsafe {
            __sanitizer_cov_8bit_counters_init(start, start.add(21));
            __sanitizer_cov_8bit_counters_init(start, start.add(21));
            *start.add(3) = 1;
            *start.add(20) = 200;
        }
        assert_eq!(places(), 21);
        let seen = reached();
        assert_eq!(seen, [3 << 4 | 1, 20 << 4 | 8]);
        assert_eq!(place(seen[1]), 20);
        clear();
        assert!(reached().is_empty());
    }
}
