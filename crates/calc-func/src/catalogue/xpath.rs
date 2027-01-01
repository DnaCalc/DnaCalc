//! What FILTERXML's paths do in Excel and not in the XPath library this crate uses: comparisons with every
//! node of a set, numbers that XPath's own grammar takes, `lang()`, and `substring` in UTF-16 units (Excel
//! 16.0.20729, docs/reviews/smart-fuzzer/xml-any-tag.md, xml-later-value.md, xml-numeric-filter.md,
//! xml-language.md and xml-code-position.md).

use super::text_format::{FILTERXML_WHITE_SPACE, FILTERXML_XML_NAMESPACE};
use sxd_xpath::context::Evaluation;
use sxd_xpath::function::{Args, Error, Function};
use sxd_xpath::{Context, Value};

/// A comparison operator of a path and the function that stands for it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Comparison {
    Equal,
    Unequal,
    Less,
    AtMost,
    Greater,
    AtLeast,
}

const COMPARISONS: [(&str, &str, Comparison); 6] = [
    ("=", "xl-equal", Comparison::Equal),
    ("!=", "xl-unequal", Comparison::Unequal),
    ("<", "xl-less", Comparison::Less),
    ("<=", "xl-at-most", Comparison::AtMost),
    (">", "xl-greater", Comparison::Greater),
    (">=", "xl-at-least", Comparison::AtLeast),
];

impl Comparison {
    fn is_equality(self) -> bool {
        matches!(self, Self::Equal | Self::Unequal)
    }

    fn numbers(self, left: f64, right: f64) -> bool {
        match self {
            Self::Equal => left == right,
            Self::Unequal => left != right,
            Self::Less => left < right,
            Self::AtMost => left <= right,
            Self::Greater => left > right,
            Self::AtLeast => left >= right,
        }
    }

    fn equal(self, same: bool) -> bool {
        same == (self == Self::Equal)
    }

    /// The comparison of two values as XPath 1.0 has it: a set of nodes compares when one of its nodes does.
    fn holds(self, left: &Value<'_>, right: &Value<'_>) -> bool {
        use Value::{Boolean, Nodeset, Number};
        let truth = |value: &Value<'_>| f64::from(u8::from(value.boolean()));
        match (left, right) {
            (Boolean(_), _) | (_, Boolean(_)) => self.numbers(truth(left), truth(right)),
            (Nodeset(nodes), Nodeset(others)) => {
                let others: Vec<String> = others.iter().map(|node| node.string_value()).collect();
                nodes.iter().any(|node| {
                    let text = node.string_value();
                    others.iter().any(|other| {
                        if self.is_equality() { self.equal(text == *other) } else { self.numbers(number_of(&text), number_of(other)) }
                    })
                })
            }
            (Nodeset(nodes), other) => nodes.iter().any(|node| self.with_text(&node.string_value(), other, false)),
            (other, Nodeset(nodes)) => nodes.iter().any(|node| self.with_text(&node.string_value(), other, true)),
            (Number(_), _) | (_, Number(_)) => self.numbers(number(left), number(right)),
            _ if self.is_equality() => self.equal(left.string() == right.string()),
            _ => self.numbers(number(left), number(right)),
        }
    }

    /// A node's text compared with a number or a text; `turned` when the node stands on the right.
    fn with_text(self, text: &str, other: &Value<'_>, turned: bool) -> bool {
        if self.is_equality() && !matches!(other, Value::Number(_)) {
            return self.equal(text == other.string());
        }
        let (node, other) = (number_of(text), number(other));
        if turned { self.numbers(other, node) } else { self.numbers(node, other) }
    }
}

impl Function for Comparison {
    fn evaluate<'c, 'd>(&self, _: &Evaluation<'c, 'd>, args: Vec<Value<'d>>) -> Result<Value<'d>, Error> {
        let args = Args(args);
        args.exactly(2)?;
        Ok(Value::Boolean(self.holds(&args[0], &args[1])))
    }
}

/// A text as an XPath number: digits with a point and a minus before them, white space around; no plus sign
/// and no exponent.
fn number_of(text: &str) -> f64 {
    let text = text.trim_matches(FILTERXML_WHITE_SPACE);
    let digits = text.strip_prefix('-').unwrap_or(text);
    let written = digits.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.') && digits.bytes().any(|byte| byte.is_ascii_digit());
    if written { text.parse().unwrap_or(f64::NAN) } else { f64::NAN }
}

fn number(value: &Value<'_>) -> f64 {
    match value {
        Value::String(_) | Value::Nodeset(_) => number_of(&value.string()),
        _ => value.number(),
    }
}

/// `number()`, of the node the path is at without an argument.
struct NumberOf;

impl Function for NumberOf {
    fn evaluate<'c, 'd>(&self, context: &Evaluation<'c, 'd>, args: Vec<Value<'d>>) -> Result<Value<'d>, Error> {
        let args = Args(args);
        args.at_most(1)?;
        Ok(Value::Number(args.0.first().map_or_else(|| number_of(&context.node.string_value()), number)))
    }
}

/// `lang('en')`: whether the nearest `xml:lang` around the node is that language or one of its variants.
struct Lang;

impl Function for Lang {
    fn evaluate<'c, 'd>(&self, context: &Evaluation<'c, 'd>, args: Vec<Value<'d>>) -> Result<Value<'d>, Error> {
        let mut args = Args(args);
        args.exactly(1)?;
        let asked = args.pop_string()?;
        let mut at = Some(context.node);
        while let Some(node) = at {
            if let Some(held) = node.element().and_then(|element| element.attribute_value((FILTERXML_XML_NAMESPACE, "lang"))) {
                let same = held.get(..asked.len()).is_some_and(|head| head.eq_ignore_ascii_case(&asked));
                return Ok(Value::Boolean(same && matches!(held.as_bytes().get(asked.len()), None | Some(b'-'))));
            }
            at = node.parent();
        }
        Ok(Value::Boolean(false))
    }
}

/// `substring`, its positions counted in UTF-16 units.
struct Substring;

impl Function for Substring {
    fn evaluate<'c, 'd>(&self, _: &Evaluation<'c, 'd>, args: Vec<Value<'d>>) -> Result<Value<'d>, Error> {
        let args = Args(args);
        args.at_least(2)?;
        args.at_most(3)?;
        let rounded = |value: &Value<'_>| (number(value) + 0.5).floor();
        let start = rounded(&args[1]);
        let end = start + args.0.get(2).map_or(f64::INFINITY, rounded);
        let taken: Vec<u16> = args[0]
            .string()
            .encode_utf16()
            .zip(1u32..)
            .filter(|(_, at)| f64::from(*at) >= start && f64::from(*at) < end)
            .map(|(unit, _)| unit)
            .collect();
        Ok(Value::String(String::from_utf16_lossy(&taken)))
    }
}

/// Gives `context` the functions a [`rewritten`] path calls and those Excel has otherwise.
pub(super) fn register(context: &mut Context<'_>) {
    for (_, name, comparison) in COMPARISONS {
        context.set_function(name, comparison);
    }
    context.set_function("number", NumberOf);
    context.set_function("lang", Lang);
    context.set_function("substring", Substring);
}

/// How many comparisons one after another (`a=b=c`) are rewritten: each nests a call.
const CHAIN: usize = 4;

/// The path with each comparison written as a call of its function: `//o[x>3]` as `//o[xl-greater(x,3)]`.
pub(super) fn rewritten(path: &str) -> String {
    let tokens = tokens(path);
    let compares = |token: &&str| COMPARISONS.iter().any(|(sign, ..)| sign == token);
    if !tokens.iter().any(|token| compares(&token.trim_start())) {
        return path.to_owned();
    }
    group(&tokens).unwrap_or_else(|| path.to_owned())
}

/// The path's tokens, the white space before each kept with it.
fn tokens(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = path;
    while !rest.is_empty() {
        let space = rest.len() - rest.trim_start().len();
        let body = &rest[space..];
        let Some(first) = body.chars().next() else { break };
        let part_of_a_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':');
        let len = match first {
            '\'' | '"' => body[1..].find(first).map_or(body.len(), |end| end + 2),
            '!' | '<' | '>' if body[1..].starts_with('=') => 2,
            c if part_of_a_name(c) && c != '-' => body.find(|c| !part_of_a_name(c)).unwrap_or(body.len()),
            c => c.len_utf8(),
        };
        out.push(&rest[..space + len]);
        rest = &rest[space + len..];
    }
    out
}

/// The end of the bracket that opens at `open`, or `None` when it does not close.
fn closing(tokens: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    (open..tokens.len()).find(|&at| {
        match tokens[at].trim_start() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0
    })
}

/// The places at the top level of `tokens` where `wanted` holds of the token there.
fn top_level(tokens: &[&str], wanted: impl Fn(usize, &str) -> bool) -> Option<Vec<usize>> {
    let (mut at, mut found) = (0, Vec::new());
    while at < tokens.len() {
        let token = tokens[at].trim_start();
        if matches!(token, "(" | "[") {
            at = closing(tokens, at)?;
        } else if wanted(at, token) {
            found.push(at);
        }
        at += 1;
    }
    Some(found)
}

/// One expression rewritten; `None` when it is no expression, which the library then says of the path as written.
fn group(tokens: &[&str]) -> Option<String> {
    for word in ["or", "and"] {
        // The word is an operator after an operand, and a name otherwise.
        let after_operand = |at: usize| {
            at > 0
                && !matches!(
                    tokens[at - 1].trim_start(),
                    "@" | "/" | "|" | "+" | "-" | "=" | "!=" | "<" | "<=" | ">" | ">=" | "," | "or" | "and"
                )
        };
        let found = top_level(tokens, |at, token| token == word && after_operand(at))?;
        if !found.is_empty() {
            let (mut start, mut pieces) = (0, Vec::new());
            for at in found.into_iter().chain([tokens.len()]) {
                pieces.push(group(tokens.get(start..at)?)?);
                start = at + 1;
            }
            return Some(pieces.join(&format!(" {word} ")));
        }
    }
    let sign = |token: &str| COMPARISONS.iter().find(|(sign, ..)| *sign == token).map(|(_, name, comparison)| (*name, *comparison));
    let found = top_level(tokens, |_, token| sign(token).is_some())?;
    if (1..=CHAIN).contains(&found.len()) {
        let comparison = |at: usize| sign(tokens[at].trim_start());
        let last = found.iter().rev().copied().find(|&at| comparison(at).is_some_and(|(_, held)| held.is_equality()));
        let at = last.or(found.last().copied())?;
        if at == 0 || at + 1 == tokens.len() {
            return None;
        }
        let (name, _) = comparison(at)?;
        return Some(format!(" {name}({},{})", group(&tokens[..at])?, group(&tokens[at + 1..])?));
    }
    let (mut at, mut out) = (0, String::new());
    while at < tokens.len() {
        out.push_str(tokens[at]);
        if matches!(tokens[at].trim_start(), "(" | "[") {
            let end = closing(tokens, at)?;
            let inside = &tokens[at + 1..end];
            let commas = top_level(inside, |_, token| token == ",")?;
            let mut start = 0;
            for comma in commas.into_iter().chain([inside.len()]) {
                if start > 0 {
                    out.push(',');
                }
                out.push_str(&group(inside.get(start..comma)?)?);
                start = comma + 1;
            }
            out.push_str(tokens[end]);
            at = end;
        }
        at += 1;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn comparisons_become_calls() {
        for (path, expected) in [
            ("//o[x>3]/@p", "//o[ xl-greater(x,3)]/@p"),
            ("//o[x!='a=b']", "//o[ xl-unequal(x,'a=b')]"),
            ("//and[or=1 and @or]", "//and[ xl-equal(or,1) and  @or]"),
            ("//a[1<2=true()]", "//a[ xl-equal( xl-less(1,2),true())]"),
            ("//a[contains(@s,'>') or not(b<=c)]|//d", "//a[contains(@s,'>') or  not( xl-at-most(b,c))]|//d"),
            ("//a[b=]", "//a[b=]"),
            ("//a[1]", "//a[1]"),
        ] {
            assert_eq!(super::rewritten(path), expected, "{path}");
        }
    }
}
