//! The rules of the What-if view: which values to try, and how the answers are drawn. What a value leads to is always
//! the engine's answer; nothing of the workbook is calculated here.

use calc_skin::grid::Key;
use calc_skin::{RawValue, TrialAnswer};

/// How many values of an input make its curve.
pub(crate) const POINTS: usize = 21;
/// How many values of each of two inputs make their map.
pub(crate) const FIELD: usize = 17;

/// A number that formulas read, and how far it goes in the picture.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Input {
    pub at: Key,
    pub label: String,
    /// What the worksheet holds, and how it shows it.
    pub now: f64,
    pub text: String,
    pub low: f64,
    pub high: f64,
    /// The person gave the range.
    pub own: bool,
    /// The cell's data validation takes whole numbers alone.
    pub whole: bool,
}

/// What a cell shows in one state.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    pub number: Option<f64>,
    pub text: String,
    /// Why it has no value, where the engine can't tell one.
    pub why: Option<String>,
}

impl Shown {
    pub(crate) fn of(answer: &TrialAnswer) -> Self {
        match answer {
            TrialAnswer::Shows { value: RawValue::Number { bits }, text } => {
                Self { number: Some(f64::from_bits(*bits)).filter(|number| number.is_finite()), text: text.trim().to_owned(), why: None }
            }
            TrialAnswer::Shows { text, .. } => Self { number: None, text: text.clone(), why: None },
            TrialAnswer::Withheld { reason } => Self { number: None, text: "?".into(), why: Some(reason.clone()) },
        }
    }
}

fn whole(number: f64) -> bool {
    number.fract() == 0.0 && number.abs() < 1e15
}

/// Whether a cell shows its number with decimals: 22.00 is a price, and 22 can be people. The digits after the last
/// sign are decimals unless there are three of them, which are thousands.
fn decimals(text: &str) -> bool {
    let number = text.trim_end_matches(|letter: char| !letter.is_ascii_digit());
    number.rfind(['.', ',']).is_some_and(|sign| {
        let after = &number[sign + 1..];
        after.len() != 3 && !after.is_empty() && after.bytes().all(|digit| digit.is_ascii_digit())
    })
}

/// How far an input goes when the person has not said: a tenth each way. A whole number goes in whole steps, at least
/// one, because three people do not become 3.3. A number that is called a year goes three years each way, and a date
/// thirty days.
pub(crate) fn usual_range(now: f64, text: &str, label: &str) -> (f64, f64) {
    // A tenth of a year or of a date would be another age.
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let step = if text.len() == 4 && (1900.0..=2200.0).contains(&now) && typed(text) == Some(now) && names_a_year(label) {
        3.0
    } else if (20_000.0..=80_000.0).contains(&now) && !digits.is_empty() && !digits.starts_with(&now.trunc().to_string()) && !text.contains(['%', 'E']) {
        30.0
    } else if whole(now) && (now == 0.0 || !decimals(text)) { (now.abs() / 10.0).round().max(1.0) } else { now.abs() / 10.0 };
    // A share or a count that is not below nothing now stays so.
    let low = now - step;
    (if now >= 0.0 { low.max(0.0) } else { low }, tidy(now + step))
}

/// Whether a label is about a year. A rent of 2000 looks like one and is none.
fn names_a_year(label: &str) -> bool {
    label.split(|letter: char| !letter.is_alphabetic()).any(|word| {
        ["year", "jaar", "jahr", "année", "annee", "año", "anno", "ano"].contains(&word.to_lowercase().as_str())
    })
}

/// The text of an input's value with the digits that its cell rounds away: the cell shows 12% and holds 12.49%.
pub(crate) fn exact(shown: &Shown) -> String {
    let Some(number) = shown.number else { return shown.text.clone() };
    match typed(&shown.text) {
        Some(read) if (read - number).abs() > number.abs() * 1e-9 => {
            let part = if shown.text.ends_with('%') { 100.0 } else { 1.0 };
            let short = format!("{:.5e}", number * part).parse().unwrap_or(number * part);
            crate::answers::said(short / part, &shown.text)
        }
        _ => shown.text.clone(),
    }
}

/// The number without the dust that adding leaves in its last digits.
pub(crate) fn tidy(number: f64) -> f64 {
    format!("{number:.12e}").parse().unwrap_or(number)
}

/// Whether the input moves in whole steps.
pub(crate) fn steps_whole(input: &Input) -> bool {
    input.whole || !decimals(&input.text) && [input.now, input.low, input.high].into_iter().all(whole) && input.high - input.low >= 1.0
}

/// A value of the input that a person can point at: on whole steps, or on one of about 200 round ones.
pub(crate) fn pointed(input: &Input, value: f64) -> f64 {
    let value = value.clamp(input.low, input.high);
    if steps_whole(input) {
        return value.round();
    }
    let span = input.high - input.low;
    if span <= 0.0 {
        return value;
    }
    let step = 10_f64.powf((span / 200.0).log10().floor());
    tidy((value / step).round() * step).clamp(input.low, input.high)
}

/// The values of an input that its curve asks for: evenly from low to high, the one it has, and `more`.
pub(crate) fn points(input: &Input, has: f64, more: &[f64]) -> Vec<f64> {
    let span = input.high - input.low;
    let mut all: Vec<f64> = (0..POINTS).map(|at| {
        let value = input.low + span * at as f64 / (POINTS - 1) as f64;
        if steps_whole(input) { value.round() } else { tidy(value) }
    }).collect();
    all.push(has);
    all.extend_from_slice(more);
    all.retain(|value| value.is_finite());
    all.sort_by(f64::total_cmp);
    all.dedup();
    all
}

/// One result against one input: for each value tried, from the lowest, what both cells show.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Curve(pub Vec<(f64, Shown, Shown)>);

impl Curve {
    fn numbers(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.0.iter().filter_map(|(input, _, result)| Some((*input, result.number?)))
    }

    /// The lowest and the highest result.
    pub(crate) fn reach(&self) -> Option<(f64, f64)> {
        self.numbers().map(|(_, result)| (result, result)).reduce(|(low, high), (own, _)| (low.min(own), high.max(own)))
    }

    /// The parts without a gap. A value without a number, such as an error, makes one.
    pub(crate) fn parts(&self) -> Vec<Vec<(f64, f64)>> {
        self.0.split(|(_, _, result)| result.number.is_none())
            .map(|part| part.iter().filter_map(|(input, _, result)| Some((*input, result.number?))).collect::<Vec<_>>())
            .filter(|part: &Vec<_>| !part.is_empty()).collect()
    }

    /// The outline of what lies between a curve and `level`, for one part of the curve: the side above the level, and
    /// the side below it. Each point is an input and a result.
    pub(crate) fn sides(part: &[(f64, f64)], level: f64) -> [Vec<(f64, f64)>; 2] {
        let mut way: Vec<(f64, f64)> = part.first().copied().into_iter().collect();
        for pair in part.windows(2) {
            let ((a, from), (b, to)) = (pair[0], pair[1]);
            if (from - level) * (to - level) < 0.0 {
                way.push((a + (b - a) * (level - from) / (to - from), level));
            }
            way.push((b, to));
        }
        let (Some(first), Some(last)) = (part.first(), part.last()) else { return Default::default() };
        [f64::max as fn(f64, f64) -> f64, f64::min].map(|side| {
            let own: Vec<_> = way.iter().map(|(input, result)| (*input, side(*result, level))).collect();
            if own.iter().all(|(_, result)| *result == level) {
                return Vec::new();
            }
            own.into_iter().chain([(last.0, level), (first.0, level)]).collect()
        })
    }

    /// Where the result is the target, for each time the curve goes through it: the point nearest to it among those
    /// tried, and the one on the other side.
    pub(crate) fn turns(&self, target: f64) -> Vec<[&(f64, Shown, Shown); 2]> {
        self.0.windows(2).filter_map(|pair| {
            let (from, to) = (pair[0].2.number?, pair[1].2.number?);
            // A turn on a tried value belongs to the step that begins there.
            let through = from == target || (from - target) * (to - target) < 0.0;
            through.then(|| if (from - target).abs() <= (to - target).abs() { [&pair[0], &pair[1]] } else { [&pair[1], &pair[0]] })
        }).chain(self.0.last().filter(|last| last.2.number == Some(target)).map(|last| [last, last])).collect()
    }

    /// Whether the result jumps between two values that were tried, so that nothing between them is a way through.
    /// A tariff is 75 up to ten kilograms and 125 above.
    pub(crate) fn jumps(&self, from: f64, to: f64) -> bool {
        let Some(at) = self.0.windows(2).position(|pair| [pair[0].0, pair[1].0] == [from.min(to), from.max(to)]) else { return false };
        let steep = |at: usize| {
            let pair = self.0.get(at..at + 2)?;
            Some(((pair[1].2.number? - pair[0].2.number?) / (pair[1].0 - pair[0].0)).abs())
        };
        let beside = [at.checked_sub(1).and_then(steep), steep(at + 1)].into_iter().flatten().reduce(f64::max);
        steep(at).zip(beside).is_some_and(|(own, beside)| own > beside * 10.0)
    }

    /// The first and the last point with a number.
    pub(crate) fn tips(&self) -> Option<[(f64, f64); 2]> {
        Some([self.numbers().next()?, self.numbers().last()?])
    }

    /// More values worth trying: where the curve goes through the target, and where it bends or jumps between two
    /// values. Nothing when it is known well enough. `span` is the reach of the picture.
    pub(crate) fn unsure(&self, target: Option<f64>, span: f64, whole: bool) -> Vec<f64> {
        let mut more = Vec::new();
        if let (Some(target), true) = (target, span > 0.0) {
            for pair in self.0.windows(2) {
                let (Some(from), Some(to)) = (pair[0].2.number, pair[1].2.number) else { continue };
                if (from - target) * (to - target) < 0.0 && (from - target).abs().min((to - target).abs()) > span * 1e-6 {
                    let through = tidy(pair[0].0 + (pair[1].0 - pair[0].0) * (target - from) / (to - from));
                    // In whole steps, the two that the target lies between.
                    if whole { more.extend([through.floor(), through.ceil()]) } else { more.push(through) }
                }
            }
        }
        for four in self.0.windows(4) {
            let [Some(before), Some(from), Some(to), Some(after)] = [0, 1, 2, 3].map(|at| four[at].2.number) else { continue };
            let slope = |a: usize, b: usize, rise: f64| rise / (four[b].0 - four[a].0);
            let (left, middle, right) = (slope(0, 1, from - before), slope(1, 2, to - from), slope(2, 3, after - to));
            let width = four[2].0 - four[1].0;
            // The step in between is not on the way from the slope before it to the one after.
            let off = (middle - left.max(right)).max(left.min(right) - middle);
            if off * width > span * 0.01 {
                more.push(tidy((four[1].0 + four[2].0) / 2.0));
            }
        }
        if whole {
            more.iter_mut().for_each(|value| *value = value.round());
        }
        more.retain(|value| !self.0.iter().any(|(own, _, _)| own == value));
        more.sort_by(f64::total_cmp);
        more.dedup();
        more
    }

    /// Whether the result moves at all.
    pub(crate) fn moves(&self) -> bool {
        self.reach().is_some_and(|(low, high)| low != high) || self.parts().len() > 1
            || self.0.windows(2).any(|pair| pair[0].2.number.is_none() != pair[1].2.number.is_none())
    }
}

/// Where a scale begins, and as far from the other edge it ends.
pub(crate) const ENDS: f64 = 15.0;

/// The one scale of a result, for its cases and all its curves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale {
    pub low: f64,
    pub high: f64,
}

impl Scale {
    /// Over these values. A single value stands in the middle.
    pub(crate) fn over(values: impl IntoIterator<Item = f64>) -> Option<Self> {
        let (low, high) = values.into_iter().filter(|value| value.is_finite()).fold(None, |reach: Option<(f64, f64)>, value| {
            Some(reach.map_or((value, value), |(low, high)| (low.min(value), high.max(value))))
        })?;
        if low == high {
            let room = if low == 0.0 { 1.0 } else { low.abs() * 0.1 };
            return Some(Self { low: low - room, high: high + room });
        }
        Some(Self { low, high })
    }

    /// Where a value stands, from 0 to 100, with room at both ends for the text beside a mark.
    pub(crate) fn place(self, value: f64) -> f64 {
        let part = if self.high > self.low { (value - self.low) / (self.high - self.low) } else { 0.5 };
        ENDS + part.clamp(-0.05, 1.05) * (100.0 - 2.0 * ENDS)
    }
}

/// How much an input moves the results: the widest of its curves as a part of the scale.
pub(crate) fn swing(curves: &[Curve], scales: &[Option<Scale>]) -> f64 {
    curves.iter().zip(scales).filter_map(|(curve, scale)| {
        let ((low, high), scale) = (curve.reach()?, (*scale)?);
        Some((high - low) / (scale.high - scale.low))
    }).fold(0.0, f64::max)
}

/// A number a person typed, in any of the usual ways: 7,5% and 7.5% and 1 200 and 1,200.50.
pub(crate) fn typed(text: &str) -> Option<f64> {
    let text: String = text.chars().filter(|letter| !letter.is_whitespace() && *letter != '\'' && *letter != '\u{a0}').collect();
    let (text, part) = match text.strip_suffix('%') { Some(text) => (text.to_owned(), 100.0), None => (text, 1.0) };
    let text = text.trim_start_matches(|letter: char| !letter.is_ascii_digit() && !matches!(letter, '-' | '+' | '.' | ','));
    let (commas, points) = (text.matches(',').count(), text.matches('.').count());
    let plain = match (commas, points) {
        (0, 0 | 1) => text.to_owned(),
        // Both: the last one is the decimal sign.
        (_, 1..) if text.rfind('.') > text.rfind(',') => text.replace(',', ""),
        (_, 1..) => text.replace('.', "").replace(',', "."),
        (1, 0) => text.replace(',', "."),
        _ => text.replace(',', ""),
    };
    plain.parse::<f64>().ok().filter(|number| number.is_finite()).map(|number| tidy(number / part))
}

/// A number typed for a cell that shows `text`. As in Excel, 9.5 typed for a percentage is 9.5%.
pub(crate) fn typed_for(text: &str, entry: &str) -> Option<f64> {
    let number = typed(entry)?;
    Some(if text.ends_with('%') && !entry.contains('%') && number.abs() >= 1.0 { tidy(number / 100.0) } else { number })
}

/// The results worth showing when the person has not chosen: those that most inputs move, where a name counts double,
/// and among equals the ones that the engine told first. `moved[result]` counts the inputs that move it.
pub(crate) fn chosen_results(moved: &[(usize, bool)], most: usize) -> Vec<usize> {
    let weight = |at: &usize| moved[*at].0 * if moved[*at].1 { 2 } else { 1 };
    let top = (0..moved.len()).map(|at| weight(&at)).max().unwrap_or(0);
    let mut order: Vec<usize> = (0..moved.len()).filter(|at| weight(at) > 0 && weight(at) * 2 >= top).collect();
    order.sort_by_key(|at| (std::cmp::Reverse(weight(at)), *at));
    order.truncate(most);
    order
}

/// The lines of equal height through a field of results, `across` by `up` values, as pieces from edge to edge of its
/// cells. Places count in cells.
pub(crate) fn contour(field: &[Vec<Option<f64>>], level: f64) -> Vec<((f64, f64), (f64, f64))> {
    let mut lines = Vec::new();
    for up in 0..field.len().saturating_sub(1) {
        for across in 0..field[up].len().saturating_sub(1) {
            let corners = [(across, up), (across + 1, up), (across + 1, up + 1), (across, up + 1)];
            let Some(values) = corners.iter().map(|(across, up)| field[*up][*across]).collect::<Option<Vec<_>>>() else { continue };
            let mut cuts = Vec::new();
            for side in 0..4 {
                let (a, b) = (values[side], values[(side + 1) % 4]);
                if (a < level) != (b < level) {
                    let part = (level - a) / (b - a);
                    let (from, to) = (corners[side], corners[(side + 1) % 4]);
                    let between = |from: usize, to: usize| from as f64 + (to as f64 - from as f64) * part;
                    cuts.push((between(from.0, to.0), between(from.1, to.1)));
                }
            }
            lines.extend(cuts.chunks_exact(2).map(|pair| (pair[0], pair[1])));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(now: f64, low: f64, high: f64) -> Input {
        Input { at: Key(0, 0, 1, 1), label: String::new(), now, text: String::new(), low, high, own: false, whole: false }
    }

    fn curve(of: impl Fn(f64) -> Option<f64>, values: &[f64]) -> Curve {
        Curve(values.iter().map(|value| (*value, Shown::default(), Shown { number: of(*value), ..Shown::default() })).collect())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_input_goes_a_tenth_each_way_and_whole_numbers_in_whole_steps() {
        assert_eq!(usual_range(0.05, "5%", ""), (0.045000000000000005, 0.055));
        assert_eq!((usual_range(360.0, "360", ""), usual_range(3.0, "3", ""), usual_range(0.0, "0.00", "")), ((324.0, 396.0), (2.0, 4.0), (0.0, 1.0)));
        assert_eq!(usual_range(-20.0, "-20", ""), (-22.0, -18.0));
        assert_eq!((usual_range(2018.0, "2018", "First year"), usual_range(2018.0, "2,018", "")), ((2015.0, 2021.0), (1816.0, 2220.0)));
        assert_eq!(usual_range(2000.0, "2000", "Rent"), (1800.0, 2200.0));
        assert_eq!((usual_range(46023.0, "1 Jan 2026", ""), usual_range(46023.0, "R 46,023", "")), ((45993.0, 46053.0), (41421.0, 50625.0)));
        assert_eq!((usual_range(22.0, "22.00", ""), usual_range(12000.0, "12,000", "")), ((19.8, 24.2), (10800.0, 13200.0)));
        assert_eq!(["R 22.00", "1,5 %", "1.200", "3 yr", "."].map(decimals), [true, true, false, false, false]);
        assert_eq!(points(&input(3.0, 2.0, 4.0), 3.0, &[]), [2.0, 3.0, 4.0]);
        let rate = points(&input(0.05, 0.04, 0.06), 0.0512, &[]);
        assert_eq!((rate.len(), rate[0], rate[POINTS]), (POINTS + 1, 0.04, 0.06));
        assert_eq!((pointed(&input(0.05, 0.04, 0.06), 0.051234), pointed(&input(3.0, 2.0, 4.0), 3.4)), (0.0512, 3.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_curve_asks_for_more_where_it_turns_and_bends_and_then_is_done() {
        let at: Vec<f64> = (0..=10).map(f64::from).collect();
        // A straight line through the target is known after one more value.
        let straight = curve(|x| Some(3.0 * x - 10.0), &at);
        assert_eq!(straight.unsure(Some(0.0), 30.0, false), [tidy(10.0 / 3.0)]);
        let steps = curve(|x| Some(3.0 * x - 10.0), &[0.0, 10.0]);
        assert_eq!(steps.unsure(Some(0.0), 30.0, true), [3.0, 4.0]);
        assert_eq!(straight.unsure(Some(0.0), 30.0, true), Vec::<f64>::new(), "both steps are there");
        assert_eq!(straight.unsure(None, 30.0, false), Vec::<f64>::new());
        assert_eq!(curve(|x| Some(x * x), &at).unsure(None, 100.0, false), Vec::<f64>::new(), "a smooth curve is not a bend");
        // A step between 4 and 5.
        let step = |x: f64| Some(if x < 4.3 { 0.0 } else { 100.0 });
        assert_eq!(curve(step, &at).unsure(None, 100.0, false), [4.5]);
        assert_eq!(curve(step, &at).unsure(None, 100.0, true), Vec::<f64>::new(), "there is no whole number between");
        let turns = |curve: &Curve, target| curve.turns(target).iter().map(|turn| turn[0].0).collect::<Vec<_>>();
        assert_eq!(turns(&curve(|x| Some((x - 5.0).abs()), &at), 2.0), [3.0, 7.0]);
        assert_eq!(turns(&straight, 20.0), [10.0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_jump_reaches_nothing_between_and_a_rounded_text_gets_its_digits() {
        let tariff = curve(|x| Some(if x <= 10.0 { 75.0 } else { 125.0 }), &[9.0, 9.9, 9.99, 10.02, 10.5, 11.0]);
        assert!(tariff.jumps(10.02, 9.99));
        assert!(!curve(|x| Some(1.0 / x), &[1.0, 2.0, 3.0, 4.0]).jumps(2.0, 3.0));
        let shown = |number, text: &str| exact(&Shown { number: Some(number), text: text.into(), why: None });
        assert_eq!([shown(0.1249, "12%"), shown(0.12, "12%"), shown(1234.5678, "1,235"), shown(46023.0, "1 Jan 2026")], ["12.49%", "12%", "1,234.57", "1 Jan 2026"]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_error_makes_a_gap_and_a_still_result_has_no_swing() {
        let broken = curve(|x| (x != 2.0).then_some(x), &[0.0, 1.0, 2.0, 3.0]);
        assert_eq!(broken.parts(), [vec![(0.0, 0.0), (1.0, 1.0)], vec![(3.0, 3.0)]]);
        let still = curve(|_| Some(7.0), &[0.0, 1.0]);
        assert_eq!((still.moves(), broken.moves()), (false, true));
        let scale = Scale::over([0.0, 4.0]);
        assert_eq!((swing(&[still], &[scale]), swing(&[broken], &[scale])), (0.0, 0.75));
        let place = |value| scale.unwrap().place(value);
        assert_eq!((place(0.0), place(2.0), place(4.0)), (ENDS, 50.0, 100.0 - ENDS));
        assert_eq!(Scale::over([5.0]).unwrap().place(5.0), 50.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn what_lies_beside_a_level_is_cut_where_the_curve_goes_through_it() {
        let [above, below] = Curve::sides(&[(0.0, 10.0), (2.0, 30.0)], 20.0);
        assert_eq!(above, [(0.0, 20.0), (1.0, 20.0), (2.0, 30.0), (2.0, 20.0), (0.0, 20.0)]);
        assert_eq!(below, [(0.0, 10.0), (1.0, 20.0), (2.0, 20.0), (2.0, 20.0), (0.0, 20.0)]);
        assert_eq!(Curve::sides(&[(0.0, 5.0), (1.0, 6.0)], 5.0)[1], []);
        assert_eq!(Curve::sides(&[], 5.0), [Vec::new(), Vec::new()]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn numbers_are_read_as_people_type_them() {
        let read = ["7,5%", "7.5 %", "1 200", "1,200.50", "1.200,50", "R 12", "-3", "two", ""].map(typed);
        assert_eq!(read, [Some(0.075), Some(0.075), Some(1200.0), Some(1200.5), Some(1200.5), Some(12.0), Some(-3.0), None, None]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_results_are_those_that_most_inputs_move() {
        // A row's own product, a total, a named margin and a result that nothing moves.
        assert_eq!(chosen_results(&[(1, false), (6, false), (2, true), (0, true), (5, false)], 3), [1, 4, 2]);
        assert_eq!(chosen_results(&[(2, false); 6], 3), [0, 1, 2]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_contour_runs_where_the_field_has_its_height() {
        let slope = vec![vec![Some(0.0), Some(2.0)], vec![Some(0.0), Some(2.0)]];
        assert_eq!(contour(&slope, 1.0), [((0.5, 0.0), (0.5, 1.0))]);
        assert!(contour(&slope, 5.0).is_empty() && contour(&[vec![None, Some(2.0)], vec![Some(0.0), Some(2.0)]], 1.0).is_empty());
    }
}
