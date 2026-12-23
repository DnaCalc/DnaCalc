//! How much a carrier calculates before it answers its page again.
use std::time::Duration;

/// How many formulas one step of a calculation evaluates ([`crate::SkinHost::advance_at_most`]). The host answers nothing
/// during a step, so where formulas are slow, as an add-in's calls to a database are, a step takes fewer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace(usize);

impl Default for Pace {
    fn default() -> Self {
        Self(Self::MOST)
    }
}

impl Pace {
    const MOST: usize = 64;

    /// How many formulas the next step evaluates at most.
    pub fn formulas(self) -> usize {
        self.0
    }

    /// The next step's pace, after one that took `step`.
    #[must_use]
    pub fn after(self, step: Duration) -> Self {
        if step > Duration::from_millis(8) {
            Self((self.0 / 2).max(1))
        } else if step < Duration::from_millis(3) {
            Self((self.0 * 2).min(Self::MOST))
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn slow_formulas_make_a_calculation_step_shorter_and_fast_ones_longer_again() {
        let (slow, fast) = (Duration::from_millis(2), Duration::from_micros(4));
        let mut pace = Pace::default();
        for _ in 0..10 {
            pace = pace.after(slow * pace.0 as u32);
        }
        assert_eq!(pace, Pace(4));
        for _ in 0..10 {
            pace = pace.after(fast * pace.0 as u32);
        }
        assert_eq!(pace, Pace::default());
        assert_eq!(Pace(1).after(Duration::from_secs(1)), Pace(1));
    }
}
