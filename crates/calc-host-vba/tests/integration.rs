//! Integration suites for this package.

#[path = "excel_recalculation.rs"]
mod excel_recalculation;

#[path = "opened_projects.rs"]
mod opened_projects;

#[path = "commands.rs"]
mod commands;

#[path = "workbook_sheet_events.rs"]
mod workbook_sheet_events;

#[path = "userforms.rs"]
mod userforms;

#[cfg(not(target_arch = "wasm32"))]
#[path = "calcforms_workbooks.rs"]
mod calcforms_workbooks;

#[path = "function_descriptions.rs"]
mod function_descriptions;

#[path = "event_answers.rs"]
mod event_answers;

#[path = "program_application.rs"]
mod program_application;

#[cfg(not(target_arch = "wasm32"))]
#[path = "ordinary_macros.rs"]
mod ordinary_macros;

#[cfg(not(target_arch = "wasm32"))]
#[path = "table_changes.rs"]
mod table_changes;
#[path = "pivot_answers.rs"]
mod pivot_answers;
#[path = "fast_calc.rs"]
mod fast_calc;
#[path = "table_follow.rs"]
mod table_follow;
#[path = "between_books.rs"]
mod between_books;
#[path = "guarded_writes.rs"]
mod guarded_writes;
#[path = "format_answers.rs"]
mod format_answers;
#[path = "chart_style_answers.rs"]
mod chart_style_answers;

#[cfg(not(target_arch = "wasm32"))]
#[path = "after_edits.rs"]
mod after_edits;
mod excel_answers_20270101;
mod closed_files;
