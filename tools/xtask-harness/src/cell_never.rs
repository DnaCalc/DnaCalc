//! The formulas `cells work` never sends to the shared Excel, because their kind has stopped it or
//! kept it busy past its deadline (the function sweep's never.py, 2026-12-16 to 2026-12-19, and
//! `cells ask`'s own list): the functions that loop over a size, a count or a period, given a
//! very large number, and a LAMBDA given itself, which can recurse past Excel's budget and leave
//! a state behind that changes other people's answers (dc-2g7y8).
use crate::cell_ask::{OUTSIDE, called};
use serde_json::{Map, Value};

/// Functions whose work grows with their arguments; one that ends with `*` stands for every name
/// that starts so.
const GROWS: &str = "BETA.INV BETAINV BETA.DIST BETADIST NEGBINOM.DIST NEGBINOMDIST DB BINOM* \
    CRITBINOM HYPGEOM* POISSON* GAMMA* CHI* F.INV* FINV* F.DIST* FDIST* T.INV* TINV* TEXTBEFORE \
    TEXTAFTER REGEX* AMOR* RATE IRR XIRR ODD* YIELD PRICE MDURATION DURATION COUP* NPER CUMIPMT \
    CUMPRINC REPT SEQUENCE VDB ACCRINT* NETWORKDAYS* WORKDAY* RANDARRAY MAKEARRAY MUNIT EXPAND \
    GROUPBY PIVOTBY WRAPROWS WRAPCOLS COMBIN* MULTINOMIAL FACT* SERIESSUM BASE DECIMAL";
/// Functions that make an array or a text of a given size: 1,000 is already too much.
const SIZED: &str = "MUNIT SEQUENCE EXPAND MAKEARRAY RANDARRAY WRAPROWS WRAPCOLS REPT CHOOSEROWS \
    CHOOSECOLS TAKE DROP";

fn in_list(list: &str, name: &str) -> bool {
    let name = name.trim_start_matches("_XLFN.").trim_start_matches("_XLWS.");
    list.split_whitespace().any(|entry| match entry.strip_suffix('*') {
        Some(start) => name.starts_with(start),
        None => name == entry,
    })
}

/// The numbers written in `text`, each with its count of digits before any point or exponent.
fn numbers(text: &str) -> Vec<(f64, usize)> {
    let (bytes, mut at, mut out) = (text.as_bytes(), 0, Vec::new());
    let digits = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let (start, whole) = (at, digits(at));
        at += whole;
        if bytes.get(at) == Some(&b'.') && digits(at + 1) > 0 {
            at += 1 + digits(at + 1);
        }
        if matches!(bytes.get(at), Some(b'E' | b'e')) {
            let sign = usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
            if at + 1 + sign < bytes.len() && digits(at + 1 + sign) > 0 {
                at += 1 + sign + digits(at + 1 + sign);
            }
        }
        out.push((text[start..at].parse().unwrap_or(f64::INFINITY), whole));
    }
    out
}

/// Whether `text` writes a very large number: 1E+10 or eight digits, or a power of 2 or 10 with an
/// exponent of two digits or in brackets.
fn holds_a_large_number(text: &str) -> bool {
    let large = numbers(text).iter().any(|(value, digits)| *value >= 1e10 || *digits >= 8);
    let power = text.match_indices('^').any(|(at, _)| {
        let exponent = &text[at + 1..];
        (text[..at].ends_with('2') || text[..at].ends_with("10"))
            && (exponent.starts_with('(')
                || exponent.bytes().take_while(u8::is_ascii_digit).count() >= 2)
    });
    large || power
}

/// The cells a formula names (`B12`, `$B$12`), the ends of a range among them.
fn named_cells(formula: &str) -> Vec<String> {
    let plain = formula.replace('$', "");
    plain
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .map(str::to_ascii_uppercase)
        .filter(|word| crate::cell_context::a1(word).is_some())
        .collect()
}

/// Whether a function is handed itself: `f(f,...)`.
fn given_itself(formula: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    formula.match_indices('(').any(|(at, _)| {
        let before = &formula[..at];
        let name = &before[before.trim_end_matches(word).len()..];
        let first = formula[at + 1..].trim_start();
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && first.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name))
            && first[name.len()..].trim_start().starts_with([',', ')'])
    })
}

/// Why `formula` over `cells` is never sent, or None. A formula in a cell counts as the question
/// does: Excel calculates both.
pub fn never(cells: &Map<String, Value>, formula: &str) -> Option<String> {
    let held = cells.values().filter_map(Value::as_str).filter(|form| form.starts_with('='));
    std::iter::once(formula).chain(held).find_map(|formula| judge(cells, formula))
}

fn judge(cells: &Map<String, Value>, formula: &str) -> Option<String> {
    let names = called(formula);
    if let Some(name) = names.iter().find(|name| OUTSIDE.contains(&name.as_str())) {
        return Some(format!("{name} reads files, the web or other programs"));
    }
    if given_itself(formula) {
        return Some("a LAMBDA is given itself".to_owned());
    }
    let grows = names.iter().find(|name| in_list(GROWS, name))?;
    // What the formula reads: its own text and the cells it names, and the cells those name.
    let (mut texts, mut wanted) = (vec![formula.to_owned()], named_cells(formula));
    let mut seen = std::collections::BTreeSet::new();
    while let Some(at) = wanted.pop() {
        let Some(form) = cells.get(&at).and_then(Value::as_str).filter(|_| seen.insert(at.clone()))
        else {
            continue;
        };
        if form.starts_with('=') {
            wanted.extend(named_cells(form));
        }
        texts.push(match form.strip_prefix("0x").map(|hex| u64::from_str_radix(hex, 16)) {
            Some(Ok(bits)) => format!("{:.0}", f64::from_bits(bits)),
            _ => form.to_owned(),
        });
    }
    if texts.iter().any(|text| holds_a_large_number(text)) {
        return Some(format!("{grows} with a very large number"));
    }
    let sized = names.iter().find(|name| in_list(SIZED, name))?;
    let size = texts.iter().flat_map(|text| numbers(text)).any(|(value, _)| value >= 1000.0);
    size.then(|| format!("{sized} with a size of 1,000 or more"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(cells: &[(&str, &str)], formula: &str) -> Option<String> {
        let cells = cells.iter().map(|(at, form)| ((*at).to_owned(), Value::from(*form)));
        never(&cells.collect(), formula)
    }

    #[test]
    fn what_has_stopped_excel_is_never_sent() {
        for formula in [
            "=NEGBINOM.DIST(1E+300,1E300,0.5,TRUE)", "=DB(1000,100,2147483647,1)",
            "=_xlfn.BETA.INV(0.5,2^1000,3)", "=BASE(2^(53),2)", "=GAMMA.INV(0.5,10^200,1)",
            "=MUNIT(1048576)", "=REPT(\"a\",20000)", "=SEQUENCE(1000)",
            "=LET(f,LAMBDA(g,n,g(g,n-1)),f(f,3))", "=IF(1,WEBSERVICE(\"x\"))",
        ] {
            assert!(over(&[], formula).is_some(), "{formula}");
        }
        assert!(over(&[("A1", "0x4341c37937e08000")], "=POISSON(3,$A$1,1)").is_some());
        assert!(over(&[("A1", "=B1"), ("B1", "=2^1000")], "=T.INV(A1,3)").is_some());
        assert!(over(&[("B1", "=MUNIT(5000)")], "=1+1").is_some());
    }

    #[test]
    fn ordinary_questions_are_sent() {
        for formula in [
            "=BINOM.DIST(3,10,0.5,TRUE)", "=NORM.S.DIST(1E+300,TRUE)", "=REPT(\"ab\",3)",
            "=MAP({1,2},LAMBDA(x,x+1))", "=VDB(1000,100,5,0,1)", "=T.INV(1E-300,5)",
        ] {
            assert_eq!(over(&[("A1", "0x7e37e43c8800759c")], formula), None, "{formula}");
        }
    }
}
