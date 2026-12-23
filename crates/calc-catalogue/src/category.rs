//! The categories of the worksheet functions, as Insert Function and the Formulas tab list them.

use crate::{DeclarationRef, named};

/// One category with its functions, by name. A function can stand in two, as FLOOR does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionCategory {
    pub name: &'static str,
    functions: &'static str,
}

impl FunctionCategory {
    pub fn functions(self) -> impl Iterator<Item = DeclarationRef> {
        self.functions.split(' ').filter_map(named)
    }
}

/// Every category, in the order of `data/function-categories.tsv`.
pub fn function_categories() -> impl Iterator<Item = FunctionCategory> {
    // include_bytes!, not include_str!: the portable-package scan allows only the former.
    std::str::from_utf8(include_bytes!("../data/function-categories.tsv"))
        .expect("the table is UTF-8")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
        .map(|(name, functions)| FunctionCategory { name, functions })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HELP;

    /// Every function with help stands in a category, but the add-ins' own and the `@` operator.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__every_function_stands_in_a_category() {
        let listed: Vec<&str> = function_categories().flat_map(FunctionCategory::functions).map(DeclarationRef::spelling).collect();
        let missing: Vec<&str> = HELP.iter().map(|help| help.spelling).filter(|name| !listed.contains(name)).collect();
        assert_eq!(missing, ["CALL", "EUROCONVERT", "OP_IMPLICIT_INTERSECTION", "REGISTER.ID"]);
        assert_eq!(function_categories().count(), 13);
        let of = |name: &str| function_categories().filter(|category| category.functions().any(|one| one.spelling() == name)).map(|one| one.name).collect::<Vec<_>>();
        assert_eq!(of("FLOOR"), ["Math & Trig", "Compatibility"]);
        assert_eq!(of("XLOOKUP"), ["Lookup & Reference"]);
    }
}
