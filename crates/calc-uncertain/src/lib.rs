//! `DNACALC.UNCERTAIN(name, low, middle, high, run)`: what an uncertain input is in one run of a model.
//!
//! A person says that an input is `middle`, and that 8 times in 10 it lies between `low` and `high`. Run 0 is the
//! middle. Every other run is one possible world, and the same arguments always give the same answer, bit for bit on
//! every machine: nothing here is random, and nothing has to be kept.
//!
//! **The spread.** Below the middle and above it lies half of a normal distribution each, wide enough that one tenth is
//! beyond `low` and one tenth beyond `high`. So it takes any three values in order, also lopsided ones. It ends at
//! twice the distance to `low` and to `high`, where 1 run in 100 would be, and an input with a range from zero up never
//! goes below zero.
//!
//! **The luck.** The name decides the order in which an input visits its values, so inputs with different names move
//! apart from each other and inputs with one name move together. Each hundred runs has one value in every hundredth of
//! the spread (Latin hypercube sampling; McKay, Beckman, Conover, 1979), in an order of its own. A few hundred runs
//! then tell what takes thousands of rolls of a die, and any number of runs can be added later.

/// The function's name in a formula.
pub const FUNCTION: &str = "DNACALC.UNCERTAIN";
/// What the function wizard says about it.
pub const DESCRIPTION: &str = "The value of an uncertain input in one run of a model. Run 0 gives the middle value.";
/// Its arguments, each with what it is for.
pub const ARGUMENTS: [(&str, &str); 5] = [
    ("name", "What the input is called. Inputs with the same name move together."),
    ("low", "One time in ten the input is lower than this."),
    ("middle", "As often higher as lower."),
    ("high", "One time in ten the input is higher than this."),
    ("run", "The number of the run, from 1. Run 0 gives the middle value."),
];

/// How far the tenth part of a normal distribution begins from its middle, in standard deviations.
const TENTH: f64 = 1.281_551_565_544_600_4;
/// The spread ends at this many times the distance to `low` or `high`.
const END: f64 = 2.0;

/// The three values of an uncertain input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    low: f64,
    middle: f64,
    high: f64,
}

impl Range {
    /// `None` when they are not in order, or not numbers.
    pub fn new(low: f64, middle: f64, high: f64) -> Option<Self> {
        (low <= middle && middle <= high && low.is_finite() && high.is_finite()).then_some(Self { low, middle, high })
    }

    /// The value that the part `share` of all worlds stays below. `share` lies between 0 and 1.
    pub fn at(self, share: f64) -> f64 {
        let far = normal(share) / TENTH;
        let value = if far < 0.0 {
            self.middle + (self.middle - self.low) * far.max(-END)
        } else {
            self.middle + (self.high - self.middle) * far.min(END)
        };
        if self.low >= 0.0 { value.max(0.0) } else if self.high <= 0.0 { value.min(0.0) } else { value }
    }

    /// The value of the input called `name` in `run`.
    pub fn value(self, name: &str, run: u32) -> f64 {
        run.checked_sub(1).map_or(self.middle, |index| self.at(share(name, index)))
    }
}

/// What a cell gives the function, in DNA Calc and in Excel. `E` is an error of the caller's kind.
#[derive(Clone, Debug, PartialEq)]
pub enum Given<E> {
    /// A number.
    Number(f64),
    /// TRUE or FALSE.
    Truth(bool),
    /// Text.
    Text(String),
    /// An empty cell, or an argument that was left out.
    Empty,
    /// An error, which the function gives back.
    Error(E),
    /// Anything else, such as several cells where one is wanted.
    Other,
}

/// Why the function has no number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault<E> {
    /// `#VALUE!`: an argument is not what is wanted.
    Value,
    /// `#NUM!`: the three values are not in order, or the run is below 0.
    Number,
    /// An error that an argument holds.
    Given(E),
}

/// The five arguments of the function, looked at once for all runs asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    name: String,
    range: Range,
}

impl Call {
    /// The first four arguments.
    pub fn new<E>(name: Given<E>, low: Given<E>, middle: Given<E>, high: Given<E>) -> Result<Self, Fault<E>> {
        let name = match name {
            Given::Text(name) => name,
            Given::Number(number) => number.to_string(),
            Given::Error(error) => return Err(Fault::Given(error)),
            _ => return Err(Fault::Value),
        };
        let range = Range::new(number(low)?, number(middle)?, number(high)?).ok_or(Fault::Number)?;
        Ok(Self { name, range })
    }

    /// The value in the run that the last argument, or one value of its list, asks for.
    pub fn value<E>(&self, run: Given<E>) -> Result<f64, Fault<E>> {
        let run = number(run)?;
        if !(0.0..=f64::from(u32::MAX)).contains(&run) {
            return Err(Fault::Number);
        }
        Ok(self.range.value(&self.name, run as u32))
    }
}

/// An empty cell is 0, as Excel hands it to a function that asks for a number.
fn number<E>(given: Given<E>) -> Result<f64, Fault<E>> {
    match given {
        Given::Number(number) => Ok(number),
        Given::Truth(yes) => Ok(f64::from(u8::from(yes))),
        Given::Empty => Ok(0.0),
        Given::Error(error) => Err(Fault::Given(error)),
        Given::Text(_) | Given::Other => Err(Fault::Value),
    }
}

/// How many runs share out the spread among them.
const DECK: u32 = 100;

/// Where the input called `name` stands in its spread in the run after `index` others, strictly between 0 and 1.
fn share(name: &str, index: u32) -> f64 {
    let seed = seed(name);
    let key = |index: u32| mixed(seed.wrapping_add(u64::from(index).wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
    let first = index - index % DECK;
    // The runs of a hundred are put in the order of their numbers; the place in it is this run's hundredth.
    let own = (key(index), index);
    let place = (0..DECK).filter_map(|at| first.checked_add(at)).filter(|other| (key(*other), *other) < own).count();
    let within = (f64::from(own.0 as u32) + 0.5) / 4_294_967_296.0;
    (place as f64 + within) / f64::from(DECK)
}

/// A number for a name, the same for upper and lower case, as Excel compares names.
fn seed(name: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for letter in name.trim().chars().flat_map(char::to_lowercase) {
        for byte in u32::from(letter).to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    mixed(hash)
}

/// The last steps of SplitMix64: numbers that differ in one bit come out different everywhere.
fn mixed(mut number: u64) -> u64 {
    number = (number ^ (number >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    number = (number ^ (number >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    number ^ (number >> 31)
}

fn polynomial(of: f64, factors: [f64; 8]) -> f64 {
    factors.into_iter().fold(0.0, |sum, factor| sum * of + factor)
}

/// The inverse of the normal distribution, by Wichura's AS 241 (PPND16). Only for shares that are not nearer to 0 or 1
/// than about 1e-11, which `share` keeps to.
fn normal(share: f64) -> f64 {
    let off = share - 0.5;
    if off.abs() <= 0.425 {
        let near = 0.180_625 - off * off;
        return off * polynomial(near, [
            2_509.080_928_730_122_672_7, 33_430.575_583_588_128_105, 67_265.770_927_008_700_853, 45_921.953_931_549_871_457,
            13_731.693_765_509_461_125, 1_971.590_950_306_551_442_7, 133.141_667_891_784_377_45, 3.387_132_872_796_366_608,
        ]) / polynomial(near, [
            5_226.495_278_852_854_561, 28_729.085_735_721_942_674, 39_307.895_800_092_710_61, 21_213.794_301_586_595_867,
            5_394.196_021_424_751_107_7, 687.187_007_492_057_908_3, 42.313_330_701_600_911_252, 1.0,
        ]);
    }
    let tail = if off < 0.0 { share } else { 1.0 - share };
    let far = libm::sqrt(-libm::log(tail)) - 1.6;
    let size = polynomial(far, [
        7.745_450_142_783_414_076_4e-4, 0.022_723_844_989_269_184_583_3, 0.241_780_725_177_450_611_77, 1.270_458_252_452_368_382_58,
        3.647_848_324_763_204_605_04, 5.769_497_221_460_691_405_5, 4.630_337_846_156_545_295_9, 1.423_437_110_749_683_577_34,
    ]) / polynomial(far, [
        1.050_750_071_644_416_843_24e-9, 5.475_938_084_995_344_946e-4, 0.015_198_666_563_616_457_196_6, 0.148_103_976_427_480_074_59,
        0.689_767_334_985_100_004_55, 1.676_384_830_183_803_849_4, 2.053_191_626_637_758_821_87, 1.0,
    ]);
    if off < 0.0 { -size } else { size }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMAND: Range = Range { low: 8_000.0, middle: 10_000.0, high: 15_000.0 };

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_normal_distribution_is_that_of_the_tables() {
        for (share, known) in [
            (0.5, 0.0), (0.6, 0.253_347_103_135_799_7), (0.9, TENTH), (0.1, -TENTH), (0.975, 1.959_963_984_540_054),
            (0.995, 2.575_829_303_548_900_4), (0.999, 3.090_232_306_167_813_5), (1e-6, -4.753_424_308_822_899),
        ] {
            assert!((normal(share) - known).abs() < 1e-14 * (1.0 + known.abs()), "{share}: {}", normal(share));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_tenth_of_the_worlds_is_below_low_and_a_tenth_above_high() {
        assert_eq!(DEMAND.value("Demand", 0), 10_000.0);
        assert!((DEMAND.at(0.1) - 8_000.0).abs() < 1e-8 && (DEMAND.at(0.9) - 15_000.0).abs() < 1e-8 && DEMAND.at(0.5) == 10_000.0);
        let runs: Vec<f64> = (1..=1_000).map(|run| DEMAND.value("Demand", run)).collect();
        let count = |of: &dyn Fn(f64) -> bool| runs.iter().filter(|value| of(**value)).count();
        // 1,000 runs from a die would miss these by about 10.
        assert!(count(&|value| value < 8_000.0).abs_diff(100) <= 2 && count(&|value| value > 15_000.0).abs_diff(100) <= 2);
        assert!(count(&|value| value < 10_000.0).abs_diff(500) <= 2);
        assert!(runs.iter().all(|value| (6_000.0..=20_000.0).contains(value)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_hundred_runs_has_one_value_in_every_hundredth() {
        for deck in [0, 100, 4_900] {
            let mut seen: Vec<u32> = (deck..deck + 100).map(|index| (share("Price", index) * 100.0) as u32).collect();
            assert!(seen.windows(2).any(|pair| pair[0] > pair[1]));
            seen.sort_unstable();
            assert_eq!(seen, (0..100).collect::<Vec<_>>());
        }
        assert!((0.0..1.0).contains(&share("Price", u32::MAX - 1)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn one_name_moves_together_and_two_names_apart() {
        assert_eq!(share("Growth", 7), share(" GROWTH ", 7));
        let names = ["Price", "Unit cost", "Demand", "Growth", "Growth (2)", "a", "b", "Fixed costs a year"];
        for (at, one) in names.iter().enumerate() {
            for other in &names[at + 1..] {
                let together: f64 = (0..1_000).map(|index| (share(one, index) - 0.5) * (share(other, index) - 0.5) * 12.0).sum::<f64>() / 1_000.0;
                // Three times what independent rolls of dice differ from 0 by chance.
                assert!(together.abs() < 0.095, "{one} and {other}: {together}");
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_range_keeps_its_sign_and_its_order() {
        let wide = Range::new(1.0, 4.0, 10.0).unwrap();
        assert_eq!((wide.at(0.001), wide.at(0.999)), (0.0, 16.0));
        assert_eq!(Range::new(-10.0, -4.0, -1.0).unwrap().at(0.999), 0.0);
        assert_eq!(Range::new(5.0, 5.0, 5.0).unwrap().value("x", 9), 5.0);
        assert!(Range::new(2.0, 1.0, 3.0).is_none() && Range::new(f64::NAN, 1.0, 3.0).is_none() && Range::new(1.0, 2.0, f64::INFINITY).is_none());
    }

    /// The numbers a saved workbook holds. They must never change.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_answers_stay_the_same_to_the_last_bit() {
        let bits = |name, run| DEMAND.value(name, run).to_bits();
        assert_eq!([bits("Demand", 1), bits("Demand", 2), bits("Demand", 1_000), bits("Omzet é", 5)], [4_666_918_990_144_735_148, 4_669_305_354_785_590_710, 4_666_650_194_261_807_982, 4_668_329_133_180_056_220]);
    }
}
