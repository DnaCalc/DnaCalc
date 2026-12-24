//! A command that is one change to the workbook is in `dna_skin_runtime::edits`, where the page and the terminal both find
//! it. This finds one that is written into the page instead.

/// The files of commands, and the changes that each may make itself.
const FILES: [(&str, &str, &[&str]); 8] = [
    ("lib.rs", include_str!("lib.rs"), &[]),
    ("formatting.rs", include_str!("formatting.rs"), &[]),
    ("styles.rs", include_str!("styles.rs"), &[]),
    ("autosum.rs", include_str!("autosum.rs"), &[]),
    // The rows that Advanced Filter hid are in the page's memory.
    ("clear.rs", include_str!("clear.rs"), &["AdvancedFilter"]),
    // Tab from the last cell of a table.
    ("tables.rs", include_str!("tables.rs"), &["ShiftTable"]),
    // Space, and a click on a checkbox.
    ("checkboxes.rs", include_str!("checkboxes.rs"), &["Checkboxes"]),
    // The filter list of the column that was clicked.
    ("cell_menu.rs", include_str!("cell_menu.rs"), &["SetColumnFilter"]),
];

#[test]
fn an_edit_of_the_selection_is_in_the_table_that_all_windows_share() {
    for (file, source, own) in FILES {
        for (at, line) in source.lines().enumerate() {
            for change in line.split("ModelChange::").skip(1) {
                let name: String = change.chars().take_while(char::is_ascii_alphanumeric).collect();
                assert!(
                    own.contains(&name.as_str()),
                    "{file}:{}: {name} belongs in apps/dna-skin-runtime/src/edits, so that the terminal has it too",
                    at + 1,
                );
            }
        }
    }
}
