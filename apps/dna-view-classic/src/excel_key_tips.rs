//! Windows Excel 365 en-US sequences listed in the Classic conformance table.

use dna_kit::commands::{KeyTip, KeyTipAction};

const fn group(path: &'static str, label: &'static str) -> KeyTip {
    KeyTip {
        path,
        label,
        action: KeyTipAction::Group,
        hidden: false,
    }
}

const fn command(path: &'static str, label: &'static str, id: &'static str) -> KeyTip {
    KeyTip {
        path,
        label,
        action: KeyTipAction::Command(id),
        hidden: false,
    }
}

const fn quick_access(path: &'static str) -> KeyTip {
    KeyTip {
        path,
        label: "Quick Access",
        action: KeyTipAction::QuickAccess,
        hidden: false,
    }
}

const fn command_group(path: &'static str, label: &'static str, id: &'static str) -> KeyTip {
    KeyTip {
        path,
        label,
        action: KeyTipAction::CommandGroup(id),
        hidden: false,
    }
}

const fn pending(path: &'static str, label: &'static str) -> KeyTip {
    KeyTip {
        path,
        label,
        action: KeyTipAction::NotModelled { owner: "dc-s2xup" },
        hidden: false,
    }
}

pub const EXCEL_KEY_TIPS: &[KeyTip] = &[
    group("F", "File"),
    group("H", "Home"),
    group("N", "Insert"),
    group("P", "Page Layout"),
    group("M", "Formulas"),
    group("A", "Data"),
    group("R", "Review"),
    group("W", "View"),
    group("L", "Developer"),
    quick_access("1"),
    quick_access("2"),
    quick_access("3"),
    quick_access("4"),
    quick_access("5"),
    quick_access("6"),
    quick_access("7"),
    quick_access("8"),
    quick_access("9"),
    command("Q", "Command Search", "shell.search"),
    group("H V", "Paste"),
    command("H V V", "Paste Values", "classic.paste-values"),
    command("H V F", "Paste Formulas", "classic.paste-formulas"),
    command("H V T", "Paste Transpose", "classic.paste-transpose"),
    command("H V P", "Paste", "classic.paste-all"),
    command("H V A", "Paste Values and Number Formatting", "classic.paste-values-number-formats"),
    command("H V O", "Paste Formulas and Number Formatting", "classic.paste-formulas-number-formats"),
    command("H V R", "Paste Formatting", "classic.paste-formatting"),
    command("H V B", "Paste No Borders", "classic.paste-no-borders"),
    command("H V N", "Paste Link", dna_kit::paste_special::LINK),
    command("H V S", "Paste Special", dna_kit::paste_special::OPEN),
    command("H 1", "Bold", "grid.bold"),
    command("H 2", "Italic", "grid.italic"),
    command("H 3", "Underline", "grid.underline"),
    command("H W", "Wrap Text", "grid.wrap-text"),
    group("H E", "Clear"),
    command("H E C", "Clear Contents", "grid.clear-contents"),
    group("H O", "Format"),
    command("H O I", "AutoFit Column Width", "grid.autofit-columns"),
    command("H O A", "AutoFit Row Height", "grid.autofit-rows"),
    group("H O U", "Hide and Unhide"),
    command("H O U C", "Hide Columns", "grid.hide-columns"),
    command("H O U R", "Hide Rows", "grid.hide-rows"),
    command("H O U O", "Unhide Rows", "grid.unhide-rows"),
    command("H O U L", "Unhide Columns", "grid.unhide-columns"),
    group("H B", "Borders"),
    command("H B O", "Bottom Border", "grid.bottom-border"),
    command("H B P", "Top Border", "grid.top-border"),
    command("H B L", "Left Border", "grid.left-border"),
    command("H B R", "Right Border", "grid.right-border"),
    command("H B A", "All Borders", "grid.all-borders"),
    command("H B S", "Outside Borders", "grid.outline-border"),
    command("H B T", "Thick Outside Borders", "grid.thick-outside-borders"),
    command("H B N", "No Border", "grid.no-border"),
    command("H B B", "Bottom Double Border", "grid.double-bottom-border"),
    command("H B H", "Thick Bottom Border", "grid.thick-bottom-border"),
    command("H B D", "Top and Bottom Border", "grid.top-bottom-border"),
    command("H B C", "Top and Thick Bottom Border", "grid.top-thick-bottom-border"),
    command("H B U", "Top and Double Bottom Border", "grid.top-double-bottom-border"),
    group("H L", "Conditional Formatting"),
    command("H L N", "New Rule", dna_kit::dialogs::conditional_formatting::NEW),
    command("H L R", "Manage Rules", dna_kit::dialogs::conditional_formatting::MANAGE),
    group("H F", "Editing"),
    group("H F I", "Fill"),
    command("H F I D", "Down", "grid.fill-down"),
    command("H F I R", "Right", "grid.fill-right"),
    command("H F I U", "Up", "grid.fill-up"),
    command("H F I L", "Left", "grid.fill-left"),
    pending("H F I A", "Across Worksheets"),
    command("H F I S", "Series", dna_kit::dialogs::fill_series::OPEN),
    pending("H F I J", "Justify"),
    command("H F I F", "Flash Fill", "grid.flash-fill"),
    group("A V", "Data Tools"),
    command("A V V", "Data Validation", dna_kit::dialogs::data_validation::OPEN),
    group("A S", "Sort"),
    command("A S S", "Sort", dna_kit::sort_dialog::OPEN),
    command("A T", "Filter", "grid.toggle-filter"),
    group("A W", "What-If Analysis"),
    pending("A W G", "Goal Seek"),
    command("A W S", "Scenario Manager", dna_kit::scenario_manager::OPEN),
    command("M N", "Name Manager", dna_kit::name_manager::OPEN),
    command("M H", "Show Formulas", "grid.toggle-formulas"),
    command("M P", "Trace Precedents", "grid.trace-precedents"),
    command("M D", "Trace Dependents", "grid.trace-dependents"),
    group("M A", "Remove Arrows"),
    command("M A A", "Remove All Arrows", "grid.clear-traces"),
    command("M V", "Evaluate Formula", "explorer.dock"),
    group("W F", "Freeze Panes"),
    command("W F F", "Freeze Panes", "grid.freeze-panes"),
    command("W F R", "Freeze Top Row", "grid.freeze-top-row"),
    command("W F C", "Freeze First Column", "grid.freeze-first-column"),
    group("W V", "Show"),
    command("W V G", "Gridlines", "grid.toggle-gridlines"),
    pending("W L", "Normal View"),
    pending("W P", "Page Layout View"),
    command("W U", "Customisation Studio", "studio.open"),
    pending("W I", "Page Break Preview"),
    group("R P", "Protect"),
    pending("R P S", "Protect Sheet"),
    // Dialog launchers (lane m3d): each opens a dialog of dna_kit::dialogs.
    command("H O E", "Format Cells", dna_kit::dialogs::format_cells::OPEN),
    command("H F N", "Font Settings", dna_kit::dialogs::format_cells::OPEN_FONT),
    command("H F M", "Number Format", dna_kit::dialogs::format_cells::OPEN_NUMBER),
    command("H F A", "Alignment Settings", dna_kit::dialogs::format_cells::OPEN_ALIGNMENT),
    command("H O H", "Row Height", dna_kit::dialogs::axis_size::ROW_HEIGHT),
    command("H O W", "Column Width", dna_kit::dialogs::axis_size::COLUMN_WIDTH),
    group("H I", "Insert"),
    command("H I I", "Insert Cells", dna_kit::dialogs::insert_delete::INSERT_CELLS),
    command("H I R", "Insert Sheet Rows", dna_kit::dialogs::insert_delete::INSERT_ROWS),
    command("H I C", "Insert Sheet Columns", dna_kit::dialogs::insert_delete::INSERT_COLUMNS),
    group("H D", "Delete"),
    command("H D D", "Delete Cells", dna_kit::dialogs::insert_delete::DELETE_CELLS),
    command("H D R", "Delete Sheet Rows", dna_kit::dialogs::insert_delete::DELETE_ROWS),
    command("H D C", "Delete Sheet Columns", dna_kit::dialogs::insert_delete::DELETE_COLUMNS),
    group("H F D", "Find and Select"),
    command("H F D G", "Go To", dna_kit::dialogs::go_to::GO_TO),
    command("H F D S", "Go To Special", dna_kit::dialogs::go_to::GO_TO_SPECIAL),
    command("H F D F", "Find", dna_kit::dialogs::find_replace::FIND),
    command("H F D R", "Replace", dna_kit::dialogs::find_replace::REPLACE),
    group("P S", "Page Setup"),
    command("P S P", "Page Setup", dna_kit::dialogs::page_setup::OPEN),
    // Excel 2003 menu accelerators are accepted alongside the Deck's displayed paths.
    KeyTip {
        hidden: true,
        ..group("E", "Edit")
    },
    command_group("E S", "Paste Special", dna_kit::paste_special::OPEN),
    command_group("E S V", "Values", dna_kit::paste_special::SELECT_VALUES),
    command("E S V ENTER", "Paste Values", "classic.paste-values"),
];
