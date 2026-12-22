//! Repeatable random draws: xoshiro256** seeded through splitmix64. The stream of a state is the one
//! `cargo xtask fuzz` has always drawn, so a seed recorded there keeps its cases ([`Rng::from_state`]).

/// A generator of repeatable draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    state: [u64; 4],
}

fn splitmix64(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Rng {
    pub fn from_seed(seed: u64) -> Self {
        let mut sm = seed ^ 0x517c_c1b7_2722_0a95;
        Self::from_state(std::array::from_fn(|_| splitmix64(&mut sm)))
    }

    /// The generator of a stored state. All zeros is no state of xoshiro and is read as `[1, 0, 0, 0]`.
    pub fn from_state(state: [u64; 4]) -> Self {
        Self {
            state: if state == [0; 4] { [1, 0, 0, 0] } else { state },
        }
    }

    /// An independent stream for `tag` under `seed`.
    pub fn tagged(seed: u64, tag: &str) -> Self {
        Self::from_seed(seed ^ super::hash64(tag.as_bytes()))
    }

    pub fn next_u64(&mut self) -> u64 {
        let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.state[1] << 17;
        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];
        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);
        result
    }

    /// Uniform in `0..upper`; 0 when `upper` is 0 or 1, which draws nothing.
    pub fn below(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        let upper = upper as u64;
        let zone = u64::MAX - (u64::MAX % upper);
        loop {
            let value = self.next_u64();
            if value < zone {
                return (value % upper) as usize;
            }
        }
    }

    /// Uniform in `low..=high`.
    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        debug_assert!(low <= high && high.abs_diff(low) < u64::MAX / 2);
        low + self.below(high.abs_diff(low) as usize + 1) as i64
    }

    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
    }

    /// True in `percent` of a hundred draws.
    pub fn percent(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    /// One of `items`, which is not empty.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// The place of one of `weights`, each as likely as its weight; `None` when they are all zero.
    pub fn weighted(&mut self, weights: &[f64]) -> Option<usize> {
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let mut left = self.unit() * total;
        for (index, weight) in weights.iter().enumerate() {
            left -= weight;
            if left < 0.0 {
                return Some(index);
            }
        }
        weights.iter().rposition(|weight| *weight > 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first draws of a seed, written down: a change here changes every recorded case.
    #[test]
    fn a_seed_keeps_its_stream() {
        let mut state = Rng::from_state([1, 2, 3, 4]);
        // xoshiro256** 1.0 from the state 1, 2, 3, 4 (the generator's reference vector).
        let expected = [11520, 0, 1_509_978_240, 1_215_971_899_390_074_240];
        assert_eq!(expected, std::array::from_fn(|_| state.next_u64()));
        assert_ne!(Rng::tagged(1, "a"), Rng::tagged(1, "b"));
    }

    #[test]
    fn draws_stay_in_their_range() {
        let mut rng = Rng::from_seed(7);
        for _ in 0..1000 {
            assert!(rng.below(3) < 3);
            assert!((-2..=2).contains(&rng.between(-2, 2)));
            assert_eq!(rng.weighted(&[0.0, 2.0, 0.0]), Some(1));
        }
        assert_eq!(rng.weighted(&[0.0]), None);
    }
}
