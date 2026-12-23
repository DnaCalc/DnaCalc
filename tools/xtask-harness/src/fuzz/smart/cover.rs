//! Which places in our own code a call reached. The covered build (`cargo xtask fuzz smart`, see
//! `xtask::harness::covered`) compiles CalcFunc and CalcFml with one counter for every edge between two
//! pieces of code. The compiler calls [`__sanitizer_cov_8bit_counters_init`] with where they are.
//!
//! The numbers say nothing from one build to the next: a kept case is run again to learn what it reaches.

#[cfg(calc_covered)]
mod counters {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static START: AtomicUsize = AtomicUsize::new(0);
    static END: AtomicUsize = AtomicUsize::new(0);

    /// Called once for every compiled part before `main`, with the bounds of the one section that holds the
    /// counters of all of them.
    #[unsafe(no_mangle)]
    extern "C" fn __sanitizer_cov_8bit_counters_init(start: *mut u8, end: *mut u8) {
        START.store(start as usize, Ordering::Relaxed);
        END.store(end as usize, Ordering::Relaxed);
    }

    pub fn len() -> usize {
        END.load(Ordering::Relaxed) - START.load(Ordering::Relaxed)
    }

    /// Hands every counter that is not zero to `each` and sets it to zero.
    pub fn drain(mut each: impl FnMut(usize, u8)) {
        let start = START.load(Ordering::Relaxed) as *mut u8;
        let (length, mut at) = (len(), 0);
        while at < length {
            // SAFETY: `at` stays below the length of the section the compiler named, which lives as long
            // as the program. Only the thread that runs the calls counts (`smart` runs them on one).
            unsafe {
                if at + 8 <= length && start.add(at).cast::<u64>().read_unaligned() == 0 {
                    at += 8;
                    continue;
                }
                let count = start.add(at).read();
                if count != 0 {
                    each(at, count);
                    start.add(at).write(0);
                }
            }
            at += 1;
        }
    }
}

/// The number of places counted; 0 in a build without counters.
pub fn places() -> usize {
    #[cfg(calc_covered)]
    return counters::len();
    #[cfg(not(calc_covered))]
    0
}

/// Forgets what was reached so far.
pub fn clear() {
    #[cfg(calc_covered)]
    counters::drain(|_, _| {});
}

/// What was reached since the last call: each place with how often, in eight steps (once, twice, three times,
/// up to 7, 15, 31, 127 and more), so that a loop run ten times differs from one run twice.
pub fn reached() -> Vec<u64> {
    #[allow(unused_mut)]
    let mut out = Vec::new();
    #[cfg(calc_covered)]
    counters::drain(|place, count| {
        let step = match count {
            1..=3 => u64::from(count) - 1,
            4..=7 => 3,
            8..=15 => 4,
            16..=31 => 5,
            32..=127 => 6,
            _ => 7,
        };
        out.push(place as u64 * 8 + step);
    });
    out
}
