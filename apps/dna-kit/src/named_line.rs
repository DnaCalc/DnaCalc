//! A cell written on one line with its name: `Name = value or formula`. The Model map and the Notebook read it.

use calc_skin::grid::Key;
use calc_skin::{Change, ModelChange, NameChange, NameScope};

/// One line as it is entered into the workbook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The words as typed, for the cell beside it.
    pub label: String,
    /// The workbook name.
    pub name: String,
    /// The entry of the cell: a value as typed, or a formula with its equals sign.
    pub entry: String,
}

impl Line {
    /// Reads the words before the first equals sign as the name.
    pub fn read(text: &str) -> Result<Self, String> {
        let (label, value) = text
            .split_once('=')
            .ok_or("Type a name, an equals sign, and a value or formula, such as Revenue = Price * Units.")?;
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        if label.is_empty() {
            return Err("Type a name before the equals sign.".into());
        }
        Ok(Self { name: label.replace(' ', "_"), label, entry: entry(value) })
    }
}

/// Whether what a cell holds is the label [`Line::read`] gives a cell of this name.
pub fn is_label(input: &str, name: &str) -> bool {
    let words = input.strip_prefix('\'').unwrap_or(input).split_whitespace().collect::<Vec<_>>().join("_");
    !input.starts_with('=') && !words.is_empty() && words.eq_ignore_ascii_case(name)
}

/// A number, date or text in quotes stays a value. Anything else is a formula.
pub fn entry(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() || text.starts_with('=') {
        return text.into();
    }
    if let Some(inside) = text.strip_prefix('"').and_then(|text| text.strip_suffix('"'))
        && !inside.replace("\"\"", "").contains('"')
    {
        // The apostrophe keeps text that looks like a number, or like a formula, as text.
        return format!("'{}", inside.replace("\"\"", "\""));
    }
    if is_value(text) { text.into() } else { format!("={text}") }
}

/// Whether typed text is a number, an amount, a percentage or a date.
pub fn is_value(text: &str) -> bool {
    let unsigned = text.trim_start_matches(['-', '+']).trim_start_matches(['$', '€', '£']).trim_start();
    let amount = unsigned.strip_suffix('%').unwrap_or(unsigned);
    let number = amount.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && amount.contains(|c: char| c.is_ascii_digit())
        && amount.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '\u{a0}'));
    let date: Vec<_> = text.split('-').collect();
    let date = matches!(date.as_slice(), [year, month, day] if year.len() == 4 && month.len() <= 2 && day.len() <= 2
        && [year, month, day].iter().all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())));
    number || date
}

/// The line that enters this cell again.
pub fn line(name: &str, input: &str) -> String {
    let value = input.strip_prefix('=').map_or_else(
        || if input.is_empty() || is_value(input) { input.to_owned() } else { format!("\"{}\"", input.replace('"', "\"\"")) },
        str::to_owned,
    );
    format!("{name} = {value}")
}

/// The change that names one worksheet cell for the whole workbook.
pub fn definition(name: &str, sheet: &str, at: Key) -> Change {
    let sheet = calc_skin::address::quoted_sheet(sheet);
    Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define {
            name: name.into(),
            formula: format!("={sheet}!${}${}", calc_skin::address::column_letters(at.3), at.2),
            comment: None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (String, String) {
        let line = Line::read(text).unwrap();
        (line.name, line.entry)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_line_is_a_value_or_a_formula() {
        for (text, name, entry) in [
            ("Price = 120", "Price", "120"),
            ("Store.Initial=400", "Store.Initial", "400"),
            ("Unit  price = $1,250.50", "Unit_price", "$1,250.50"),
            ("Margin = 12.5%", "Margin", "12.5%"),
            ("Start = 2026-12-23", "Start", "2026-12-23"),
            ("Loss = -40", "Loss", "-40"),
            ("Revenue = Price * Units", "Revenue", "=Price * Units"),
            ("Half = 1/2", "Half", "=1/2"),
            ("Left = 10-5", "Left", "=10-5"),
            ("Total = =SUM(B2:B4)", "Total", "=SUM(B2:B4)"),
            ("Same = Price=120", "Same", "=Price=120"),
            ("Region = \"West\"", "Region", "'West"),
            ("Joined = \"a\" & \"b\"", "Joined", "=\"a\" & \"b\""),
            ("Later =", "Later", ""),
        ] {
            assert_eq!(read(text), (name.to_owned(), entry.to_owned()), "{text}");
        }
        assert_eq!(Line::read("Unit  price = 1").unwrap().label, "Unit price");
        assert!(Line::read("Price 120").is_err());
        assert!(Line::read("= 120").is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_label_holds_the_words_of_the_name() {
        for text in ["Unit price = 120", "Unit  price = 120", "Unit_price = 120", "Kosten_für_Öl = 3"] {
            let line = Line::read(text).unwrap();
            assert!(is_label(&line.label, &line.name) && is_label(&format!("'{}", line.label), &line.name), "{text}");
        }
        for other in ["", "'", "120", "Price", "=Unit_price", "Unit price 2"] {
            assert!(!is_label(other, "Unit_price"), "{other}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_cell_can_be_typed_again() {
        for (input, text) in [
            ("120", "Price = 120"),
            ("=Price*Units", "Price = Price*Units"),
            ("West", "Price = \"West\""),
            ("", "Price = "),
        ] {
            assert_eq!(line("Price", input), text);
            let again = Line::read(text).unwrap().entry;
            assert_eq!(again.trim_start_matches('\''), input);
        }
    }
}
