//! Classic's dialog families, each a fill of the one dialog frame.

pub mod axis_size;
pub mod conditional_formatting;
mod create_names;
pub mod data_validation;
pub mod define_name;
pub mod fill_series;
pub mod find_replace;
pub mod format_cells;
pub mod go_to;
pub mod hyperlink;
pub mod insert_delete;
pub mod merge;
pub mod create_table;
pub mod outline_group;
pub mod number_format;
pub mod page_setup;
mod paste_name;
pub mod zoom;

use crate::dialog::Family;
use crate::{Session, ViewCommand, name_manager, paste_special, scenario_manager, sort_dialog};
use calc_skin::ViewId;

/// Every family, in the order their commands register.
pub const FAMILIES: &[&Family] = &[
    &format_cells::FAMILY,
    &axis_size::ROWS,
    &axis_size::COLUMNS,
    &insert_delete::INSERT_FAMILY,
    &insert_delete::DELETE_FAMILY,
    &create_table::FAMILY,
    &outline_group::GROUP_FAMILY,
    &outline_group::UNGROUP_FAMILY,
    &outline_group::SHOW_DETAIL_FAMILY,
    &outline_group::HIDE_DETAIL_FAMILY,
    &go_to::FAMILY,
    &hyperlink::FAMILY,
    &go_to::SPECIAL_FAMILY,
    &paste_name::FAMILY,
    &create_names::FAMILY,
    &define_name::FAMILY,
    &find_replace::FIND_FAMILY,
    &find_replace::REPLACE_FAMILY,
    &page_setup::FAMILY,
    &data_validation::FAMILY,
    &conditional_formatting::MANAGER,
    &conditional_formatting::NEW_RULE_DIALOG,
    &conditional_formatting::EDIT_RULE_DIALOG,
    &paste_special::FAMILY,
    &sort_dialog::FAMILY,
    &name_manager::FAMILY,
    &scenario_manager::FAMILY,
    &fill_series::FAMILY,
    &zoom::FAMILY,
];

/// The commands of every family: each dialog's open command, OK and Cancel, and the commands
/// that reach a dialog another way (a named tab, or at once when no question is needed).
pub fn commands(view: &ViewId, session: Session) -> Vec<ViewCommand> {
    let mut commands = crate::dialog::commands(view, session, FAMILIES);
    commands.extend(format_cells::commands(view, session));
    commands.extend(insert_delete::commands(view, session));
    commands.extend(merge::commands(view, session));
    commands.extend(page_setup::area_commands(view, session));
    commands.push(find_replace::repeat_command(view, session));
    commands.extend(name_manager::commands(view, session));
    commands.extend(scenario_manager::commands(view, session));
    commands
}

/// An absolute A1 reference within the selection's worksheet.
fn absolute_area(area: calc_skin::grid::Area) -> String {
    let cell = |at: calc_skin::grid::Key| format!("${}${}", calc_skin::address::column_letters(at.3), at.2);
    if area.0 == area.1 { cell(area.0) } else { format!("{}:{}", cell(area.0), cell(area.1)) }
}
