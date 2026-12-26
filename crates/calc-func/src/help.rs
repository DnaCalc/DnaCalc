//! The catalogue's shared help text, selected for a resolved function.

use crate::{FunctionCallTarget, Notation};
#[cfg(test)]
use calc_catalogue::HELP;
pub use calc_catalogue::{FunctionHelp, description_of, help_of};

/// The description of a named function (see [`FunctionHelp::description`]), or `None` for an
/// operator and for a function the table does not describe.
pub fn description(target: FunctionCallTarget<'_>) -> Option<&'static str> {
    help(target).map(|h| h.description())
}

/// The help of a named function, or `None` for an operator and for a function the table does not
/// describe.
pub fn help(target: FunctionCallTarget<'_>) -> Option<&'static FunctionHelp> {
    if target.notation() != Notation::Call
        || matches!(target.kind(), crate::EntryKind::AddIn { .. })
    {
        return None;
    }
    calc_catalogue::declaration(target.id()).and_then(calc_catalogue::DeclarationRef::help)
}

/// What an argument of a named function is for, by the argument's name in the signature.
pub fn argument_description(target: FunctionCallTarget<'_>, argument: &str) -> Option<&'static str> {
    help(target).and_then(|help| calc_catalogue::argument_help(help.spelling, argument))
}

#[cfg(test)]
mod tests {
    use super::{HELP, description, description_of, help_of};
    use crate::{Notation, catalogue};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_table_is_in_byte_order_without_duplicates() {
        for pair in HELP.windows(2) {
            assert!(
                pair[0].spelling.as_bytes() < pair[1].spelling.as_bytes(),
                "{:?}",
                pair
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn named_functions_are_described_and_operators_are_not() {
        let sum = catalogue()
            .resolve_surface(Notation::Call, "SUM")
            .expect("SUM is in the catalogue");
        assert_eq!(description(sum), Some("Total of the numbers"));
        let plus = catalogue()
            .resolve_surface(Notation::Infix, "+")
            .expect("+ is in the catalogue");
        assert_eq!(description(plus), None);
        assert_eq!(description_of("NOSUCHFUNCTION"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn id_lookup_preserves_every_previous_help_result() {
        for target in catalogue().entries() {
            let previous = if target.notation() == Notation::Call {
                help_of(target.spelling())
            } else {
                None
            };
            assert_eq!(super::help(target), previous, "{}", target.spelling());
        }
    }

    /// The shown description is our own line, never Microsoft's text; a function's source is a
    /// link to its Microsoft article.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn description_is_our_own_and_source_is_a_link() {
        for h in HELP {
            assert!(!h.own.is_empty(), "{}", h.spelling);
            assert_eq!(h.description(), h.own, "{}", h.spelling);
            if let Some(source) = h.source {
                assert!(
                    source.starts_with("https://support.microsoft.com/"),
                    "{}",
                    h.spelling
                );
            }
        }
        let sum = help_of("SUM").unwrap();
        assert_eq!(sum.description(), "Total of the numbers");
        assert_eq!(
            description_of("ABS"),
            Some("Absolute value: the number without its sign, its distance from zero")
        );
        assert_eq!(help_of("OP_IMPLICIT_INTERSECTION").unwrap().source, None);
    }
}
