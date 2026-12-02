//! The format specimen: one value shown through many number-format codes side by side. Each row
//! is what the format engine computes for the code and nothing more: the text a cell shows, the
//! section of the code that applied, the colour that section names, or why the value cannot be
//! shown. The text is [`result::formatted_text`]'s (TEXT's renderer); the section and colour are
//! [`calc_func::cell_section`] and [`calc_func::cell_color`].

use crate::result;
use calc_func::locale::{DateSystem, FormatProfile};
use calc_func::value::CalcValue;
use serde::{Deserialize, Serialize};

/// The most codes one specimen shows.
pub const MAX_SPECIMEN_CODES: usize = 64;

/// One code applied to the specimen value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpecimenRow {
    pub code: String,
    /// What a cell shows; empty when `refusal` is set.
    pub text: String,
    /// The code split at `;`, for drawing with the applied section lit.
    pub sections: Vec<String>,
    /// The index in `sections` of the section that applied; none when no section applies.
    pub section: Option<usize>,
    /// `#rrggbb`: the colour the applied section names for the text, if it names one.
    pub color: Option<String>,
    /// Why the value has no text under the code (a typed refusal, never a guess).
    pub refusal: Option<String>,
}

/// `value` under each of `codes`, in order. A blank code is General.
pub fn specimen(
    value: &CalcValue,
    codes: &[String],
    profile: &FormatProfile,
    date_system: DateSystem,
) -> Vec<SpecimenRow> {
    codes
        .iter()
        .take(MAX_SPECIMEN_CODES)
        .map(|code| {
            let shown = if code.trim().is_empty() { "General" } else { code.as_str() };
            let general = shown.eq_ignore_ascii_case("General");
            let (text, refusal) = match result::formatted_text(value, profile, shown, date_system) {
                Ok(text) => (text, None),
                Err(why) => (String::new(), Some(why)),
            };
            SpecimenRow {
                code: code.clone(),
                text,
                sections: calc_func::format_sections(shown),
                section: if general { Some(0) } else { calc_func::cell_section(shown, value) },
                color: if general {
                    None
                } else {
                    calc_func::cell_color(shown, value).map(|c| c.rgb().to_owned())
                },
                refusal,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> FormatProfile {
        FormatProfile::for_culture("en-US").expect("en-US profile")
    }

    fn rows(x: f64, codes: &[&str]) -> Vec<SpecimenRow> {
        let codes: Vec<String> = codes.iter().map(|c| c.to_string()).collect();
        specimen(&CalcValue::number(x), &codes, &en(), DateSystem::System1900)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_applied_section_and_its_colour_are_named() {
        let code = "#,##0;[Red]-#,##0;[Blue]0";
        let negative = &rows(-1234.0, &[code])[0];
        assert_eq!(negative.text, "-1,234");
        assert_eq!(negative.section, Some(1));
        assert_eq!(negative.color.as_deref(), Some("#ff0000"));
        assert_eq!(negative.sections, vec!["#,##0", "[Red]-#,##0", "[Blue]0"]);
        let zero = &rows(0.0, &[code])[0];
        assert_eq!(zero.section, Some(2));
        assert_eq!(zero.color.as_deref(), Some("#0000ff"));
        let positive = &rows(1234.0, &[code])[0];
        assert_eq!((positive.section, positive.color.clone()), (Some(0), None));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn one_value_runs_through_many_codes_and_a_blank_code_is_general() {
        let out = rows(1234567.0, &["", "0.0,,\"M\"", "0.00E+00", "#,##0"]);
        assert_eq!(out[0].text, "1234567");
        assert_eq!(out[1].text, "1.2M");
        assert_eq!(out[2].text, "1.23E+06");
        assert_eq!(out[3].text, "1,234,567");
        assert!(out.iter().all(|r| r.refusal.is_none()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_value_a_code_cannot_show_is_a_refusal_not_a_guess() {
        let row = &rows(-1.0, &["yyyy-mm-dd"])[0];
        assert!(row.text.is_empty());
        assert_eq!(row.refusal.as_deref(), Some("This value cannot be shown in that format"));
    }
}
