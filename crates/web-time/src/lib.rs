//! The `web-time` that our dependencies get (`[patch.crates-io]` in the workspace's Cargo.toml). Ours asks no browser.
//!
//! `std::time::Instant` panics in WebAssembly. The `web-time` of crates.io asks the browser through wasm-bindgen, and a
//! library with its imports loads only in a page that wasm-bindgen made. Here the program gives its clock with
//! [`set_clock`]: the JavaScript library the one it gets from library.js, the page's Worker the browser's. Without a clock
//! the time stands still, and a limit of time never comes.
//!
//! It has what microlp uses: [`Instant`] and [`Duration`]. Outside WebAssembly they are the standard library's.
pub use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

#[cfg(target_arch = "wasm32")]
pub use given::{Instant, set_clock};

#[cfg(any(target_arch = "wasm32", test))]
mod given {
    use std::cell::Cell;
    use std::ops::{Add, Sub};
    use std::time::Duration;

    thread_local! {
        static CLOCK: Cell<Option<fn() -> f64>> = const { Cell::new(None) };
        /// What the clock said last, and how long it has gone on since the first time.
        static SEEN: Cell<(f64, Duration)> = const { Cell::new((f64::INFINITY, Duration::ZERO)) };
    }

    /// Gives this thread its clock, in seconds from any beginning. It may be the time of day: when that is put back, the
    /// time here stands still and then goes on.
    pub fn set_clock(clock: fn() -> f64) {
        CLOCK.set(Some(clock));
        SEEN.set((f64::INFINITY, SEEN.get().1));
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct Instant(Duration);

    impl Instant {
        pub fn now() -> Self {
            let (last, mut gone) = SEEN.get();
            if let Some(clock) = CLOCK.get() {
                let now = clock();
                gone = gone
                    .saturating_add(Duration::try_from_secs_f64(now - last).unwrap_or_default());
                SEEN.set((now, gone));
            }
            Self(gone)
        }

        pub fn elapsed(&self) -> Duration {
            Self::now() - *self
        }

        pub fn duration_since(&self, earlier: Self) -> Duration {
            *self - earlier
        }

        pub fn checked_add(&self, duration: Duration) -> Option<Self> {
            self.0.checked_add(duration).map(Self)
        }
    }

    impl Add<Duration> for Instant {
        type Output = Self;
        fn add(self, duration: Duration) -> Self {
            Self(self.0 + duration)
        }
    }

    impl Sub for Instant {
        type Output = Duration;
        /// Nothing when `earlier` is later, as in the standard library.
        fn sub(self, earlier: Self) -> Duration {
            self.0.saturating_sub(earlier.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::given::{Instant, set_clock};
    use std::cell::Cell;
    use std::time::Duration;

    thread_local!(static TIME: Cell<f64> = const { Cell::new(0.0) });

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn time_goes_on_with_the_clock_and_never_back() {
        let start = Instant::now();
        assert_eq!(start.elapsed(), Duration::ZERO, "no clock yet");
        TIME.set(4e9);
        set_clock(|| TIME.get());
        assert_eq!(
            start.elapsed(),
            Duration::ZERO,
            "the time of day is no time gone by"
        );
        let end = start.checked_add(Duration::from_secs(2)).unwrap();
        for (time, gone) in [
            (4e9 + 1.5, 1.5),
            (4e9 - 3600.0, 1.5),
            (4e9 - 3599.0, 2.5),
            (f64::NAN, 2.5),
        ] {
            TIME.set(time);
            assert_eq!(start.elapsed(), Duration::from_secs_f64(gone), "{time}");
            assert_eq!(Instant::now() >= end, gone > 2.0);
        }
        assert_eq!(start - Instant::now(), Duration::ZERO);
        assert_eq!(end.checked_add(Duration::MAX), None);
    }
}
