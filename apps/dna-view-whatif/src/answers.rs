//! The five questions that a person has for a model, and the answer to each in a sentence. Every number in them is the
//! text of a cell in a state that the engine calculated.

use crate::model::{self, Curve};
use crate::reading::Drawn;
use crate::sure::{RUNS, Spread, Which};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Question { Act, Matters, Takes, Sure, Best }

impl Question {
    pub(crate) const ALL: [Self; 5] = [Self::Act, Self::Matters, Self::Takes, Self::Sure, Self::Best];

    pub(crate) fn id(self) -> &'static str {
        match self { Self::Act => "act", Self::Matters => "matters", Self::Takes => "takes", Self::Sure => "sure", Self::Best => "best" }
    }

    pub(crate) fn asked(self) -> &'static str {
        match self {
            Self::Act => "What if we do this?",
            Self::Matters => "What matters?",
            Self::Takes => "What does it take?",
            Self::Sure => "How sure?",
            Self::Best => "What is best?",
        }
    }
}

fn listed(mut parts: Vec<String>, most: usize) -> String {
    if parts.len() > most {
        let rest = parts.split_off(most).len();
        parts.push(format!("{rest} more"));
    }
    let last = parts.pop().unwrap_or_default();
    if parts.is_empty() { last } else { format!("{} and {last}", parts.join(", ")) }
}

/// A number that no cell shows, written like `like`, the text of a cell of its kind.
pub(crate) fn said(number: f64, like: &str) -> String {
    let (number, sign) = if like.ends_with('%') { (model::tidy(number * 100.0), "%") } else { (number, "") };
    let plain = number.to_string();
    // Thousands stand apart where the cell sets them apart, with the comma of an English region. Another region's
    // signs are not guessed at.
    let (whole, rest) = plain.split_once('.').map_or((plain.as_str(), String::new()), |(whole, rest)| (whole, format!(".{rest}")));
    let digits = whole.trim_start_matches('-');
    let apart = like.split_once(',').is_some_and(|(_, after)| after.len() >= 3 && after.bytes().take(3).all(|digit| digit.is_ascii_digit()) && after.as_bytes().get(3).is_none_or(|next| !next.is_ascii_digit()));
    if !apart || digits.len() < 4 {
        return format!("{plain}{sign}");
    }
    let grouped: String = digits.char_indices().flat_map(|(at, digit)| {
        let comma = at > 0 && (digits.len() - at) % 3 == 0;
        comma.then_some(',').into_iter().chain([digit])
    }).collect();
    format!("{}{grouped}{rest}{sign}", if number < 0.0 { "-" } else { "" })
}

fn act(drawn: &Drawn) -> String {
    let Some(line) = drawn.trial.as_ref().or_else(|| drawn.cases.iter().find(|case| case.name.is_some() && case.name == drawn.about.case)) else {
        return "Type a value under You try, or drag in the picture. The cells of the worksheet stay as they are.".into();
    };
    if line.changes.is_empty() {
        return "These values are those of the worksheet.".into();
    }
    let with = listed(line.changes.iter().map(|(name, value)| format!("{name} {value}")).collect(), 3);
    let goes = drawn.about.results.iter().zip(&line.results).zip(&drawn.now.results).map(|((result, own), now)| {
        if own == now { format!("{} stays {}", result.label, now.text) } else { format!("{} goes from {} to {}", result.label, now.text, own.text) }
    }).collect();
    format!("With {with}, {}.", listed(goes, 3))
}

/// How a result moves over the values of an input, from the input's lowest value to its highest.
pub(crate) fn moved(curve: &Curve) -> Option<String> {
    let (first, last) = (curve.0.first()?, curve.0.last()?);
    let numbers = || curve.0.iter().filter(|(_, _, shown)| shown.number.is_some());
    let by = |a: &&(f64, model::Shown, model::Shown), b: &&(f64, model::Shown, model::Shown)| a.2.number.unwrap_or(0.0).total_cmp(&b.2.number.unwrap_or(0.0));
    let (low, high) = (numbers().min_by(by)?, numbers().max_by(by)?);
    let ends = [first.2.number, last.2.number];
    // A result that turns on the way goes further than its two ends say.
    Some(if low.2.text == high.2.text {
        // It moves in digits that the cell does not show.
        format!("hardly from {}", low.2.text)
    } else if ends.contains(&low.2.number) && ends.contains(&high.2.number) {
        format!("from {} to {}", first.2.text, last.2.text)
    } else {
        format!("between {} and {}", low.2.text, high.2.text)
    })
}

/// The inputs of the picture from the one that moves a result most, in the state that is shown. The rows of the
/// picture keep their places while a person tries values, so their order can be an older one.
pub(crate) fn ranked(drawn: &Drawn) -> Vec<usize> {
    let mut order: Vec<(usize, f64)> = drawn.curves.iter().map(|curves| model::swing(curves, &drawn.scales)).enumerate().collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    order.into_iter().map(|(at, _)| at).collect()
}

fn matters(drawn: &Drawn) -> String {
    let order = ranked(drawn);
    let moving = |at: &&usize| drawn.curves[**at].iter().any(Curve::moves);
    let Some(first) = order.first().filter(moving) else {
        // Where the engine has told no value, because functions are called only later, nothing is known.
        let untold = drawn.curves.iter().flatten().flat_map(|curve| &curve.0).any(|(_, _, result)| result.why.is_some());
        return if untold { "Not known: some results have no value yet." } else { "None of these inputs moves a result." }.into();
    };
    let curves = &drawn.curves[*first];
    let swing = |at: &usize| model::swing(std::slice::from_ref(&curves[*at]), &drawn.scales[*at..=*at]);
    let Some(widest) = (0..curves.len()).filter(|at| curves[*at].moves()).max_by(|a, b| swing(a).total_cmp(&swing(b)).then(b.cmp(a))) else { return String::new() };
    let curve = &curves[widest];
    let ends = curve.0.first().zip(curve.0.last()).map(|(low, high)| format!("between {} and {}", model::exact(&low.1), model::exact(&high.1))).unwrap_or_default();
    let next = order.get(1).filter(moving).map(|at| format!(" Next is {}.", drawn.about.inputs[*at].label)).unwrap_or_default();
    format!("{} matters most: {ends} it moves {} {}.{next}", drawn.about.inputs[*first].label, drawn.about.results[widest].label, moved(curve).unwrap_or_default())
}

/// The value at which an input alone brings a result to its target, as text; the two whole steps around it where no
/// step meets it.
pub(crate) fn turn(drawn: &Drawn, input: usize, result: usize) -> Vec<(f64, String)> {
    let (Some(curve), Some(own)) = (drawn.curves.get(input).and_then(|curves| curves.get(result)), drawn.about.inputs.get(input)) else { return vec![] };
    let (Some(target), Some(scale)) = (drawn.about.targets.get(result).copied().flatten(), drawn.scales.get(result).copied().flatten()) else { return vec![] };
    curve.turns(target).into_iter().filter(|[(value, _, shown), (next, _, _)]| {
        // Between two whole steps the person sees both. Elsewhere a jump past the target is no way to it.
        let near = shown.number.is_some_and(|shown| (shown - target).abs() <= (scale.high - scale.low) * 1e-6);
        near || model::steps_whole(own) || !curve.jumps(*value, *next)
    }).take(4).map(|[(value, text, shown), (next, beyond, _)]| {
        // Whole steps can pass the target without meeting it.
        let met = !model::steps_whole(own) || (next - value).abs() > 1.0
            || shown.number.is_some_and(|shown| (shown - target).abs() <= (scale.high - scale.low) * 1e-6);
        let (text, beyond) = (model::exact(text), model::exact(beyond));
        (*value, if met { text } else {
            let (low, high) = if next > value { (text, beyond) } else { (beyond, text) };
            format!("{low} to {high}")
        })
    }).collect()
}

fn takes(drawn: &Drawn) -> String {
    let all: Vec<String> = drawn.about.results.iter().enumerate().filter_map(|(at, result)| {
        let target = said(drawn.about.targets.get(at).copied().flatten()?, &drawn.now.results.get(at)?.text);
        let ways: Vec<String> = drawn.about.inputs.iter().enumerate()
            .filter_map(|(input, own)| Some(format!("{} {}", own.label, turn(drawn, input, at).first()?.1))).take(3).collect();
        Some(if ways.is_empty() {
            format!("No input alone brings {} to {target} within its range.", result.label)
        } else {
            format!("For {} to be {target}: {}.", result.label, ways.join(", or "))
        })
    }).collect();
    if all.is_empty() { "Type what a result should come to, and see which value of each input brings it there.".into() } else { all.join(" ") }
}

/// The line that the picture is drawn around.
pub(crate) fn here(drawn: &Drawn) -> Which {
    if !drawn.about.trial.is_empty() { Which::Trial } else { drawn.about.case.clone().map_or(Which::Now, Which::Case) }
}

/// The line whose runs the picture shows. A trial that sets every unsure input, such as one future, leaves nothing
/// to be unsure of, so the runs around it stay.
pub(crate) fn unsure(drawn: &Drawn) -> Which {
    let base = drawn.about.case.clone().map_or(Which::Now, Which::Case);
    match (here(drawn), &drawn.sure) {
        (Which::Trial, Some(sure)) if sure.about.inputs.iter().all(|input| drawn.about.trial.iter().any(|(at, _)| *at == input.at)) => base,
        (which, _) => which,
    }
}

/// The spreads of a line. Those of a trial are only for the values that were tried.
pub(crate) fn spreads<'a>(drawn: &'a Drawn, which: &Which) -> Option<&'a [Spread]> {
    let sure = drawn.sure.as_ref()?;
    if *which == Which::Trial && (sure.about.trial != drawn.about.trial || sure.about.case != drawn.about.case) {
        return None;
    }
    sure.line(which)
}

fn sure(drawn: &Drawn, ranged: bool) -> String {
    if !ranged {
        return "Not known: every input counts as sure. Give the inputs a low, a most likely and a high value.".into();
    }
    let Some(spreads) = spreads(drawn, &unsure(drawn)) else { return format!("Calculating the workbook {RUNS} times.") };
    drawn.about.results.iter().zip(spreads).enumerate().map(|(at, (result, spread))| {
        let target = drawn.about.targets.get(at).copied().flatten();
        let mut text = match spread.most().filter(|_| spread.moves()) {
            Some([low, high]) if spread.without > 0 => format!("Where {} is a number, it lies between {} and {} 8 times in 10.", result.label, low.1, high.1),
            Some([low, high]) => format!("8 times in 10, {} lies between {} and {}.", result.label, low.1, high.1),
            None => format!("{} does not follow these inputs.", result.label),
        };
        if let Some(share) = target.filter(|_| spread.moves()).and_then(|target| spread.reaching(target)) {
            text += &format!(" It is {} or more in {share} of 100.", said(target.unwrap_or_default(), &drawn.now.results[at].text));
        }
        if spread.without > 0 {
            text += &format!(" {} of {RUNS} runs gave no number.", spread.without);
        }
        text
    }).collect::<Vec<_>>().join(" ")
}

pub(crate) fn answer(question: Question, drawn: &Drawn, ranged: bool) -> String {
    match question {
        Question::Act => act(drawn),
        Question::Matters => matters(drawn),
        Question::Takes => takes(drawn),
        Question::Sure => sure(drawn, ranged),
        Question::Best => "DNA Calc cannot look for the best values by itself yet. Until then, compare cases, or pair two inputs in the picture.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Shown;

    #[test]
    fn a_number_is_written_like_the_cell_it_is_for() {
        for (number, like, text) in [
            (17000.0, "15,512", "17,000"), (1234567.5, "1,200.0", "1,234,567.5"), (0.095, "11.00%", "9.5%"),
            (17000.0, "15512", "17000"), (-1500.0, "2,000", "-1,500"), (950.0, "2,000", "950"), (1500.0, "22,00", "1500"),
        ] {
            assert_eq!(said(number, like), text);
        }
    }

    #[test]
    fn a_result_that_turns_is_told_by_its_reach() {
        let point = |input: f64, result: f64| (input, Shown { number: Some(input), text: input.to_string(), why: None }, Shown { number: Some(result), text: result.to_string(), why: None });
        assert_eq!(moved(&Curve(vec![point(1.0, 5.0), point(2.0, 3.0)])).unwrap(), "from 5 to 3");
        assert_eq!(moved(&Curve(vec![point(1.0, 5.0), point(2.0, 9.0), point(3.0, 4.0)])).unwrap(), "between 4 and 9");
    }

    #[test]
    fn a_long_list_is_cut() {
        let all = |count: usize| (1..=count).map(|at| at.to_string()).collect::<Vec<_>>();
        assert_eq!(listed(all(1), 3), "1");
        assert_eq!(listed(all(3), 3), "1, 2 and 3");
        assert_eq!(listed(all(6), 3), "1, 2, 3 and 3 more");
    }
}
