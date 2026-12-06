//! Counter-addressed random words for dnacalc-gen/1.
use crate::sha256_hex;

#[derive(Clone, Copy, Debug)]
pub(super) struct Counter(u64);

impl Counter {
    pub(super) fn new(batch: &str, axis: &str, seed: impl std::fmt::Display, domain: &str) -> Self {
        let material = format!("dnacalc-gen/1\n{batch}\n{axis}\n{seed}{domain}");
        let digest = sha256_hex(material.as_bytes());
        Self(u64::from_str_radix(&digest[..16], 16).expect("SHA-256 hex"))
    }

    pub(super) fn word(self, index: u64) -> u64 {
        let offset = index.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        splitmix_output(self.0.wrapping_add(offset))
    }
}

/// SplitMix64 output permutation, shared with the discovery fuzzer's seed expansion.
pub fn splitmix_output(mut word: u64) -> u64 {
    word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    word ^ (word >> 31)
}

pub(super) fn position(word: u64, width: u64) -> u64 {
    ((u128::from(word) * u128::from(width)) >> 64) as u64
}

pub(super) fn unit(word: u64) -> f64 {
    ((word >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn streams_match_the_reference_at_u64_indices() {
        let golden: serde_json::Value = serde_json::from_slice(include_bytes!(
            "../../tests/fixtures/generator/golden-mix.json"
        ))
        .unwrap();
        for stream in golden["streams"].as_array().unwrap() {
            let key_text = stream["key_text_utf8"].as_str().unwrap();
            assert_eq!(&sha256_hex(key_text.as_bytes())[..16], stream["key"]);
            let counter = Counter::new(
                stream["batch"].as_str().unwrap(),
                stream["axis"].as_str().unwrap(),
                stream["seed"].as_i64().unwrap(),
                "",
            );
            assert_eq!(format!("{:016x}", counter.0), stream["key"]);
            for row in stream["mix"].as_array().unwrap() {
                assert_eq!(
                    format!("{:016x}", counter.word(row["i"].as_u64().unwrap())),
                    row["u"]
                );
            }
        }
        let reductions = &golden["reductions"];
        let counter = |suffix| Counter::new("binom.dist/large-n-sampled", "p", 1, suffix).word(5);
        let u = counter("");
        let mantissa = counter("\nmantissa");
        assert_eq!(format!("{u:016x}"), reductions["u"]);
        for (width, expected) in [
            (6, "mulhi(u, 6)"),
            (3999, "mulhi(u, 3999)"),
            (1 << 40, "mulhi(u, 2^40)"),
        ] {
            assert_eq!(position(u, width), reductions[expected].as_u64().unwrap());
        }
        use super::super::axis::Draw;
        for (draw, expected) in [
            (Draw::Uniform(0.0, 1.0), "uniform 0..1 bits"),
            (Draw::Mantissa, "mantissa bits"),
            (Draw::LogUniform(7, 31), "loguniform 2^7..2^31 bits"),
        ] {
            assert_eq!(draw.draw(u, mantissa, 5).token(), reductions[expected]);
        }
    }
}
