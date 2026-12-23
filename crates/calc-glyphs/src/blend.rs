//! Windows' rule for mixing text with what lies under it: byte values raised to the smoothing contrast (1.2 unless the
//! person changed it), rounded to bytes on the way in, after mixing, and on the way back.

/// The two tables of the rule. A painter mixes with whole numbers, so that every graphics chip gives the same bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Blend {
    pub raised: [u8; 256],
    pub lowered: [u8; 256],
}

impl Blend {
    pub fn new(contrast: f64) -> Self {
        let table = |power: f64| std::array::from_fn(|v| ((v as f64 / 255.).powf(power) * 255.).round() as u8);
        Self { raised: table(contrast), lowered: table(1. / contrast) }
    }

    /// The colour of a pixel that `level` of 6 samples cover.
    pub fn mix(&self, ink: u8, paper: u8, level: u8) -> u8 {
        match level {
            0 => paper,
            1..=5 => {
                let [ink, paper] = [ink, paper].map(|v| u32::from(self.raised[usize::from(v)]));
                let level = u32::from(level);
                self.lowered[((2 * (paper * (6 - level) + ink * level) + 6) / 12) as usize]
            }
            _ => ink,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_text_mixes_with_its_paper_as_in_excels_pictures() {
        let blend = Blend::new(1.2);
        // Black, dark red, grey on a heading and black on dark blue, read from Excel's pictures.
        for (ink, paper, seen) in [
            (0, 255, [219, 182, 144, 102, 58]),
            (6, 255, [219, 183, 145, 104, 60]),
            (156, 255, [239, 223, 207, 190, 173]),
            (68, 240, [213, 186, 159, 130, 100]),
            (0, 51, [44, 37, 29, 20, 11]),
        ] {
            for (level, seen) in (1..).zip(seen) {
                assert_eq!(blend.mix(ink, paper, level), seen, "{ink} on {paper}, step {level}");
            }
            assert_eq!((blend.mix(ink, paper, 0), blend.mix(ink, paper, 6)), (paper, ink));
        }
    }
}
