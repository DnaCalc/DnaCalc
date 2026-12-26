//! What each argument of the built-in functions is for, in DNA Calc's own words.

const TEXTS: &str = include_str!("../data/argument-help.tsv");

/// The lines of the table: an argument, the functions it is described for, and the text.
fn lines() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    TEXTS.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let mut parts = line.splitn(3, '\t');
        Some((parts.next()?, parts.next()?, parts.next()?))
    })
}

/// What an argument of the function spelt `function` is for, by the argument's name in the signature.
pub fn argument_help(function: &str, argument: &str) -> Option<&'static str> {
    let mut general = None;
    for (_, functions, text) in lines().filter(|(name, _, _)| *name == argument) {
        if functions == "*" {
            general = Some(text);
        } else if functions.split(' ').any(|name| name == function) {
            return Some(text);
        }
    }
    general
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HELP, declaration, named};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_argument_of_a_described_function_has_its_text() {
        let mut missing = Vec::new();
        for help in HELP.iter() {
            let Some(function) = declaration(help.id) else { continue };
            for parameter in function.signature_help().parameters {
                if argument_help(help.spelling, parameter.name).is_none() {
                    missing.push(format!("{} {}", help.spelling, parameter.name));
                }
            }
        }
        assert!(missing.is_empty(), "add to data/argument-help.tsv: {missing:?}");
        assert_eq!(argument_help("TRUNC", "num_digits"), Some("How many decimals to keep. 0 when left out."));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_line_is_for_arguments_that_exist() {
        for (argument, functions, _) in lines().filter(|(_, functions, _)| *functions != "*") {
            for name in functions.split(' ') {
                let function = named(name).unwrap_or_else(|| panic!("no function {name}"));
                assert!(function.signature_help().parameters.iter().any(|held| held.name == argument), "{name} has no {argument}");
            }
        }
    }
}
