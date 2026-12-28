//! No answer comes from the system's mathematics library: Windows, Linux and macOS each have their own, whose sines,
//! logarithms and powers differ in the last bits (dc-mnq7u; tools/mac-numerics collects them). Calculated values use the
//! ported kernels of `calc-func`, everything else the crate `libm`, which is Rust code with the same bits everywhere.
//! Whole powers and the larger or smaller of two numbers come from `calc_value::SameBits`.

use crate::rust_source::{self, SourceFile};
use proc_macro2::{Delimiter, TokenTree};
use quote::ToTokens;
use std::path::{Path, PathBuf};

/// What `f64` hands to the system's library.
const FUNCTIONS: [&str; 26] = [
    "sin", "cos", "tan", "sin_cos", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "exp", "exp2",
    "exp_m1", "ln", "ln_1p", "log", "log2", "log10", "powf", "cbrt", "hypot", "gamma",
];

/// What `f64` leaves to the machine: which of 0 and -0 is the larger.
const OF_TWO_ZEROS: [&str; 2] = ["max", "min"];

/// The crates that calculate, where the sign of a zero counts. As a method, `max` may be one of a whole number, so only
/// `f64::max` and a call with a number such as `0.0` are seen.
const CALCULATE: [&str; 4] = ["crates/calc-value/", "crates/calc-func/", "crates/calc-fml/", "crates/calc-engine/"];

/// The crates whose values reach a cell, a file or a macro. The painters are not among them.
const CRATES: [&str; 6] = ["calc-value", "calc-func", "calc-fml", "calc-engine", "calc-doc", "calc-host"];

/// Methods of our own number types that have the same names.
const OWN: [(&str, &str); 1] = [("crates/calc-func/src/catalogue/engineering.rs", "complex numbers")];

/// `token` is written as a number with a point, such as `0.0` or `2f64`.
fn is_float(token: Option<&TokenTree>) -> bool {
    matches!(token, Some(TokenTree::Literal(literal)) if literal.to_string().starts_with(|c: char| c.is_ascii_digit())
        && syn::parse_str::<syn::LitFloat>(&literal.to_string()).is_ok())
}

/// Each place in `file` that calls one of [`FUNCTIONS`] or [`OF_TWO_ZEROS`] as a method or as `f64::name`, or raises
/// anything but 2, whose powers are exact, with `powi`.
fn uses(file: &SourceFile) -> Vec<String> {
    let calculates = CALCULATE.iter().any(|folder| file.rel.starts_with(folder));
    let mut out = Vec::new();
    rust_source::each_level(file.syntax.to_token_stream(), &mut |tokens| {
        for (i, token) in tokens.iter().enumerate() {
            let Some(name) = rust_source::ident_text(Some(token)) else { continue };
            let zeros = calculates && OF_TWO_ZEROS.contains(&name.as_str());
            if !zeros && name != "powi" && !FUNCTIONS.contains(&name.as_str()) {
                continue;
            }
            let method = i > 0
                && matches!(&tokens[i - 1], TokenTree::Punct(dot) if dot.as_char() == '.')
                && matches!(tokens.get(i + 1), Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis);
            let path = i > 2 && rust_source::is_path_separator(tokens, i - 2) && ["f64", "f32"].iter().any(|float| rust_source::ident_text(tokens.get(i - 3)).as_deref() == Some(float));
            let argument = || match tokens.get(i + 1) {
                Some(TokenTree::Group(group)) => group.stream().into_iter().next(),
                _ => None,
            };
            let of_two = || matches!(&tokens[i - 2], TokenTree::Literal(two) if matches!(two.to_string().as_str(), "2f64" | "2.0_f64" | "2.0f64"));
            let method = method
                && match name.as_str() {
                    "powi" => i < 2 || !of_two(),
                    "max" | "min" => is_float(argument().as_ref()),
                    _ => true,
                };
            if method || path {
                out.push(format!("{}:{}: {name}", file.rel, rust_source::line_of(token)));
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_value_comes_from_the_systems_mathematics() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
        let mut found = Vec::new();
        for name in CRATES {
            let lib: PathBuf = root.join("crates").join(name).join("src/lib.rs");
            let files = rust_source::crate_sources(root, &[lib]).unwrap();
            assert!(files.len() > 5, "{name}");
            found.extend(files.iter().filter(|file| !OWN.iter().any(|(own, _)| *own == file.rel)).flat_map(uses));
        }
        assert!(found.is_empty(), "use `libm`, or calc-func's kernels for a calculated value:\n{}", found.join("\n"));
    }

    #[test]
    fn the_sign_of_a_zero_counts_where_values_are_calculated() {
        let text = "fn a(x: f64, n: i32) -> f64 { x.max(0.0) + f64::min(x, 1.0) + n.max(0) as f64 + 10f64.powi(n) + 2f64.powi(n) }";
        let found = |rel: &str| uses(&SourceFile { rel: rel.into(), syntax: syn::parse_file(text).unwrap() });
        assert_eq!(found("crates/calc-func/src/a.rs"), ["max", "min", "powi"].map(|name| format!("crates/calc-func/src/a.rs:1: {name}")));
        assert_eq!(found("crates/calc-host/src/a.rs"), ["crates/calc-host/src/a.rs:1: powi"]);
    }

    #[test]
    fn a_method_and_a_path_are_found_and_a_test_is_not() {
        let mut syntax = syn::parse_file(
            "fn a(x: f64) -> f64 { x.ln() + [x].map(f64::exp)[0] + libm::sin(x) + x.sqrt() }\n#[cfg(test)] mod tests { fn b() { 1f64.tan(); } }",
        )
        .unwrap();
        rust_source::strip_tests(&mut syntax.items);
        assert_eq!(uses(&SourceFile { rel: "a.rs".into(), syntax }), ["a.rs:1: ln", "a.rs:1: exp"]);
    }
}
