//! The formulas `cells work` and `cells sweep` never send to the shared Excel: only the kinds with a
//! record of ending it, of keeping it busy past its deadline, or of leaving a state behind that
//! changes other people's answers (the function sweep's strict.py, 2026-12-21). A large number is
//! no reason by itself (owner, 2026-12-21): RATE with 1E+300 is asked. A formula that once kept
//! Excel busy stands in `slow-formulas.txt`; the service ends any other after its deadline.
use crate::cell_ask::{OUTSIDE, called};
use serde_json::{Map, Value};

/// The numbers written in `text`; not the row in the name of a cell.
fn numbers(text: &str) -> Vec<f64> {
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
        if start == 0 || !(bytes[start - 1].is_ascii_alphanumeric() || b"_$.".contains(&bytes[start - 1])) {
            out.push(text[start..at].parse().unwrap_or(f64::INFINITY));
        }
    }
    out
}

/// The largest number `text` works with: one it writes, or a power of two it writes.
fn largest(text: &str) -> f64 {
    let written = numbers(text).into_iter().fold(0.0, f64::max);
    let powers = text.match_indices('^').filter_map(|(at, _)| {
        let base = text[..at].trim_end_matches([')', ' ']);
        let base = &base[base.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len()..];
        let exponent = text[at + 1..].trim_start_matches(['(', ' ']);
        let end = exponent.bytes().take_while(u8::is_ascii_digit).count();
        Some(base.parse::<f64>().ok()?.powf(exponent[..end].parse().ok()?))
    });
    powers.fold(written, f64::max)
}

/// Whether `text` makes a number past Excel's largest, which its cells can hold as a result.
fn overflows(text: &str) -> bool {
    largest(text) >= 1.79e308 || text.contains('*') && largest(text) >= 1e307
}

/// The arguments of each call of `name` in `formula`.
fn calls<'a>(formula: &'a str, name: &str) -> Vec<Vec<&'a str>> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = formula.as_bytes();
    let mut out = Vec::new();
    for at in 0..bytes.len() {
        let start = at + name.len();
        let named = bytes.get(at..start).is_some_and(|text| text.eq_ignore_ascii_case(name.as_bytes()));
        let prefixed = at >= 6 && ["_xlfn.", "_xlws."].iter().any(|p| formula.get(at - 6..at) == Some(p));
        if !named || bytes.get(start) != Some(&b'(')
            || at > 0 && !prefixed && (word(bytes[at - 1]) || bytes[at - 1] == b'.')
        {
            continue;
        }
        let (mut from, mut depth, mut quoted, mut arguments) = (start + 1, 1, false, Vec::new());
        for (i, b) in bytes.iter().enumerate().skip(start + 1) {
            match b {
                b'"' => quoted = !quoted,
                _ if quoted => {}
                b'(' | b'{' => depth += 1,
                b')' | b'}' => depth -= 1,
                _ => {}
            }
            if !quoted && (depth == 0 || depth == 1 && *b == b',') {
                arguments.push(&formula[from..i]);
                from = i + 1;
            }
            if depth == 0 {
                break;
            }
        }
        out.push(arguments);
    }
    out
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
    let read = |argument: &str| read(cells, argument);
    let over = |argument: &&str, limit: f64| read(argument).iter().any(|text| largest(text) >= limit);
    let any = |name: &str, places: std::ops::Range<usize>, limit: f64| {
        calls(formula, name).iter().any(|a| a.iter().take(places.end).skip(places.start).any(|x| over(x, limit)))
    };
    // A life or period near 2^31, counts near 1E+300 and shapes above 1E+290 ran past the deadline.
    for (functions, places, limit, why) in [
        (&["DB", "VDB"][..], 2..4, 1_073_741_824.0, "a life or period near 2^31"),
        (&["NEGBINOM.DIST", "NEGBINOMDIST"], 0..2, 1e290, "counts near 1E+300"),
        (&["BETA.DIST", "BETADIST", "BETA.INV", "BETAINV"], 1..3, 1e290, "a shape above 1E+290"),
    ] {
        if let Some(name) = functions.iter().find(|name| any(name, places.clone(), limit)) {
            return Some(format!("{name} with {why}"));
        }
    }
    let long = |text: &str, limit: f64| {
        calls(text, "REPT").iter().any(|a| a.get(1).is_some_and(|times| over(times, limit)))
    };
    if calls(formula, "TEXTBEFORE").iter().any(|a| a.first().is_some_and(|text| long(text, 16_384.0))) {
        return Some("TEXTBEFORE on a very long text ends Excel".to_owned());
    }
    for name in ["REGEXTEST", "REGEXEXTRACT", "REGEXREPLACE"] {
        let grouped = |pattern: &&str| {
            [")*", ")+", "){", ")?", "(?=", "(?!", "(?<"].iter().any(|mark| pattern.contains(mark))
        };
        if calls(formula, name).iter().any(|a| long(a[0], 1000.0) && a.get(1).is_some_and(grouped)) {
            return Some(format!("{name} with a quantified group over a long text"));
        }
    }
    let bounds = |a: &Vec<&str>| a.iter().take(4).skip(2).any(|x| read(x).iter().any(|t| overflows(t)));
    if calls(formula, "RANDARRAY").iter().any(bounds) {
        return Some("RANDARRAY with a bound past Excel's largest number ends Excel".to_owned());
    }
    // An array of ten million cells; MUNIT's size counts twice.
    let sized = [("SEQUENCE", [0, 1]), ("MAKEARRAY", [0, 1]), ("RANDARRAY", [0, 1]), ("EXPAND", [1, 2]),
        ("MUNIT", [0, 0]), ("WRAPROWS", [1, 1]), ("WRAPCOLS", [1, 1])];
    for (name, places) in sized {
        let side = |a: &Vec<&str>, at: usize| {
            a.get(at).map_or(1.0, |x| read(x).iter().map(|text| largest(text)).fold(1.0, f64::max))
        };
        let size = |a: &Vec<&str>| {
            side(a, places[0]) * if name.starts_with("WRAP") { 1.0 } else { side(a, places[1]) }
        };
        if calls(formula, name).iter().any(|a| size(a) >= 1e7) {
            return Some(format!("{name} makes ten million cells or more"));
        }
    }
    None
}

/// What an argument reads: its own text and the cells it names, and the cells those name.
fn read(cells: &Map<String, Value>, argument: &str) -> Vec<String> {
    let (mut texts, mut wanted) = (vec![argument.to_owned()], named_cells(argument));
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
            Some(Ok(bits)) => format!("{:e}", f64::from_bits(bits)),
            _ => form.to_owned(),
        });
    }
    texts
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
            "=_xlfn.BETA.INV(0.5,2^1000,3)", "=MUNIT(1048576)", "=SEQUENCE(1048576,16384)",
            "=LET(f,LAMBDA(g,n,g(g,n-1)),f(f,3))", "=IF(1,WEBSERVICE(\"x\"))",
            "=LEN(TEXTBEFORE(REGEXREPLACE(REPT(\"a\",20000),\"a\",\"bb\")&\"@z\",\"@\"))",
            "=REGEXTEST(REPT(\"a\",5000),\"(a+)+b\")", "=RANDARRAY(1,1,0,8E+307*2)",
        ] {
            assert!(over(&[], formula).is_some(), "{formula}");
        }
        assert!(over(&[("J1", "=8E+307*2")], "=RANDARRAY(1,1,$J$1,J1,FALSE)").is_some());
        assert!(over(&[("A1", "=B1"), ("B1", "=2^1000")], "=BETADIST(0.5,A1,3)").is_some());
        assert!(over(&[("A1", "0x7e37e43c8800759c")], "=NEGBINOMDIST(A1,3,0.5)").is_some());
        assert!(over(&[("B1", "=MUNIT(5000)")], "=1+1").is_some());
    }

    #[test]
    fn a_large_number_alone_holds_nothing() {
        for formula in [
            "=RATE(1E+300,1,1)", "=RATE(A1,8E+307*2,1)", "=CHIINV(0.5,1E+300)", "=GAMMA.INV(0.5,10^200,1)",
            "=BINOM.DIST(3,10,0.5,TRUE)", "=NORM.S.DIST(1E+300,TRUE)", "=REPT(\"ab\",30000)",
            "=MAP({1,2},LAMBDA(x,x+1))", "=VDB(1000,100,5,0,1)", "=T.INV(1E-300,5)", "=SEQUENCE(1000)",
            "=RANDARRAY(1,1,0,1E+300)", "=DVARP(A1:C1048576,1,E1)", "=DB(1E+300,100,5,1)",
            "=TEXTBEFORE(\"a(20000\",\"(\")", "=ISODDB(2147483647,1,2147483647)",
        ] {
            assert_eq!(over(&[("A1", "0x7e37e43c8800759c")], formula), None, "{formula}");
        }
    }
}
