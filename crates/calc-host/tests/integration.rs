//! Integration suites for this package.
//! xtask accept selects named cases under acceptance_cases.

#[path = "acceptance.rs"]
mod acceptance_cases;

#[path = "automation.rs"]
mod automation;

#[path = "charts.rs"]
mod charts;

#[path = "charts_ui28.rs"]
mod charts_ui28;

#[path = "circular.rs"]
mod circular;

#[path = "circular_game.rs"]
mod circular_game;
#[path = "settles.rs"]
mod settles;
#[path = "undo_values.rs"]
mod undo_values;
#[path = "uncalculated.rs"]
mod uncalculated;
#[path = "kept_in_saves.rs"]
mod kept_in_saves;
#[path = "size_limits.rs"]
mod size_limits;
#[path = "binary_saves.rs"]
mod binary_saves;
#[path = "kept_in_charts.rs"]
mod kept_in_charts;

#[path = "conditional.rs"]
mod conditional;

#[path = "cube.rs"]
mod cube;

#[path = "dc_1nbp_12_edit_time_refusals.rs"]
mod dc_1nbp_12_edit_time_refusals;

#[path = "euroconvert.rs"]
mod euroconvert;
#[path = "entry_formats.rs"]
mod entry_formats;

#[path = "lotus_evaluation.rs"]
mod lotus_evaluation;

#[path = "events.rs"]
mod events;

#[path = "external_links.rs"]
mod external_links;

#[path = "fetch.rs"]
mod fetch;

#[path = "formula_policy.rs"]
mod formula_policy;

#[path = "entered_again.rs"]
mod entered_again;
#[path = "held_arrays.rs"]
mod held_arrays;

#[path = "overlapping_calls.rs"]
mod overlapping_calls;

#[path = "import.rs"]
mod import;

#[path = "incremental.rs"]
mod incremental;

#[path = "protection.rs"]
mod protection;
#[path = "sheet_copy.rs"]
mod sheet_copy;

#[path = "sheet_move_refs.rs"]
mod sheet_move_refs;
#[path = "manual_range_ops.rs"]
mod manual_range_ops;
#[path = "manual_calculation.rs"]
mod manual_calculation;
#[path = "manual_entry.rs"]
mod manual_entry;
#[path = "manual_spill_collapse.rs"]
mod manual_spill_collapse;

#[path = "names.rs"]
mod names;

#[path = "numbers_at_the_edges.rs"]
mod numbers_at_the_edges;

#[path = "pivot_detail.rs"]
mod pivot_detail;

#[path = "pivot_answers.rs"]
mod pivot_answers;

#[path = "pivot_edits.rs"]
mod pivot_edits;
#[path = "rules_edits.rs"]
mod rules_edits;

#[path = "pivot_groups.rs"]
mod pivot_groups;

#[path = "pivot_filters.rs"]
mod pivot_filters;

#[path = "pivot_forms.rs"]
mod pivot_forms;
mod pivot_styles;

mod pivot_calculated_items;

#[path = "pivot_slicers.rs"]
mod pivot_slicers;

#[path = "pivot_m5.rs"]
mod pivot_m5;

#[path = "pivot_ui28.rs"]
mod pivot_ui28;

#[path = "pivot_ui28_refresh.rs"]
mod pivot_ui28_refresh;

#[path = "print_members.rs"]
mod print_members;

#[path = "reference_arrays.rs"]
mod reference_arrays;

#[path = "report_objects.rs"]
mod report_objects;

#[path = "round_trip.rs"]
mod round_trip;

#[path = "processor.rs"]
mod processor;

#[path = "runtime.rs"]
mod runtime;

#[path = "stepping.rs"]
mod stepping;

#[path = "threads.rs"]
mod threads;
mod trials;
mod solver;
mod gradients;
mod uncertain;

#[path = "validation.rs"]
mod validation;

#[path = "addin_object_calls.rs"]
mod addin_object_calls;

#[path = "whole_columns.rs"]
mod whole_columns;
