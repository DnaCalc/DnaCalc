//! Classic's dialog families, each a fill of the one dialog frame.

pub mod add_ins;
pub mod advanced_filter;
mod add_watch;
pub mod alt_text;
mod apply_names;
pub mod axis_size;
pub mod colors;
mod cell_read;
pub mod column_filter;
pub mod conditional_formatting;
mod convert_notes;
mod create_names;
pub mod custom_lists;
pub mod customize_ribbon;
pub mod customize_toolbar;
pub mod settings_file;
pub mod data_validation;
pub mod define_name;
pub mod fill_series;
pub mod find_replace;
pub mod format_cells;
pub mod go_to;
mod data_table;
mod goal_seek;
mod remove_duplicates;
mod error_checking;
pub mod edit_ranges;
mod new_cell_style;
mod consolidate;
mod subtotal;
mod fill_across;
mod symbol;
mod text_to_columns;
mod workbook_statistics;
pub mod highlight_rules;
pub mod hyperlink;
pub mod insert_delete;
mod insert_chart;
pub(crate) mod insert_function;
mod insert_pivot;
pub mod merge;
pub mod create_table;
pub mod table_design;
pub mod chart_design;
pub mod outline_group;
pub mod pivot_detail;
pub mod pivot_filter;
pub mod pivot_sort;
pub mod pivot_value;
pub mod number_format;
pub mod page_setup;
pub(crate) mod paste_name;
pub mod sparklines;
pub mod protection;
pub mod review;
pub mod sheet_tabs;
pub mod zoom;

use crate::dialog::Family;
use crate::{Session, ViewCommand, name_manager, paste_special, scenario_manager, sort_dialog};
use calc_skin::{address::parse_address, grid::{Area, Key}};
use leptos::prelude::*;

/// Every family, in the order their commands register.
pub const FAMILIES: &[&Family] = &[
    &format_cells::FAMILY,
    &axis_size::ROWS,
    &axis_size::COLUMNS,
    &axis_size::DEFAULT,
    &insert_delete::INSERT_FAMILY,
    &insert_delete::DELETE_FAMILY,
    &create_table::FAMILY,
    &table_design::RESIZE,
    &table_design::CONVERT,
    &chart_design::FAMILIES[0],
    &chart_design::FAMILIES[1],
    &chart_design::FAMILIES[2],
    &chart_design::FAMILIES[3],
    &chart_design::FAMILIES[4],
    &outline_group::GROUP_FAMILY,
    &outline_group::UNGROUP_FAMILY,
    &outline_group::SHOW_DETAIL_FAMILY,
    &outline_group::HIDE_DETAIL_FAMILY,
    &outline_group::SETTINGS_FAMILY,
    &pivot_detail::FAMILY,
    &pivot_filter::FAMILIES[0],
    &pivot_filter::FAMILIES[1],
    &pivot_filter::FAMILIES[2],
    &pivot_filter::FAMILIES[3],
    &pivot_sort::FAMILY,
    &go_to::FAMILY,
    &hyperlink::FAMILY,
    &review::NOTE,
    &review::COMMENT,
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
    &highlight_rules::FAMILIES[0],
    &highlight_rules::FAMILIES[1],
    &highlight_rules::FAMILIES[2],
    &highlight_rules::FAMILIES[3],
    &highlight_rules::FAMILIES[4],
    &highlight_rules::FAMILIES[5],
    &highlight_rules::FAMILIES[6],
    &highlight_rules::FAMILIES[7],
    &highlight_rules::FAMILIES[8],
    &highlight_rules::FAMILIES[9],
    &highlight_rules::FAMILIES[10],
    &highlight_rules::FAMILIES[11],
    &highlight_rules::FAMILIES[12],
    &paste_special::FAMILY,
    &sort_dialog::FAMILY,
    &name_manager::FAMILY,
    &scenario_manager::FAMILY,
    &fill_series::FAMILY,
    &zoom::FAMILY,
    &custom_lists::FAMILY,
    &customize_toolbar::FAMILY,
    &customize_ribbon::FAMILY,
    &sheet_tabs::MOVE_COPY_FAMILY,
    &sheet_tabs::UNHIDE_FAMILY,
    &sheet_tabs::TAB_COLOR_FAMILY,
    &colors::FILL,
    &colors::FONT,
    &colors::BORDER,
    &colors::SPARKLINES[0],
    &colors::SPARKLINES[1],
    &colors::SPARKLINES[2],
    &colors::SPARKLINES[3],
    &colors::SPARKLINES[4],
    &colors::SPARKLINES[5],
    &colors::SPARKLINES[6],
    &colors::OBJECT_COLORS[0],
    &colors::OBJECT_COLORS[1],
    &insert_function::FAMILY,
    &goal_seek::FAMILY,
    &data_table::FAMILY,
    &add_watch::FAMILY,
    &remove_duplicates::FAMILY,
    &advanced_filter::FAMILY,
    &subtotal::FAMILY,
    &apply_names::FAMILY,
    &fill_across::FAMILY,
    &error_checking::FAMILY,
    &new_cell_style::FAMILY,
    &consolidate::FAMILY,
    &symbol::FAMILY,
    &text_to_columns::FAMILY,
    &workbook_statistics::FAMILY,
    &add_ins::FAMILY,
    &sparklines::FAMILIES[0],
    &sparklines::FAMILIES[1],
    &sparklines::FAMILIES[2],
    &sparklines::EDITS[0],
    &sparklines::EDITS[1],
    &sparklines::EDITS[2],
    &sparklines::EDITS[3],
    &sparklines::EDITS[4],
    &sparklines::EDITS[5],
    &sparklines::EDITS[6],
    &column_filter::FAMILIES[0],
    &column_filter::FAMILIES[1],
    &convert_notes::FAMILY,
    &alt_text::FAMILY,
    &edit_ranges::FAMILY,
    &insert_pivot::FAMILY,
    &insert_pivot::MOVE,
    &insert_pivot::SOURCE,
    &pivot_value::FAMILY,
];

/// The commands of every family: each dialog's open command, OK and Cancel, and the commands
/// that reach a dialog another way (a named tab, or at once when no question is needed).
pub fn commands(view: &crate::view::Scope, session: Session) -> Vec<ViewCommand> {
    let mut commands: Vec<_> = crate::dialog::commands(view, session, FAMILIES).into_iter().map(sparklines::stated).map(chart_design::stated).collect();
    commands.extend(format_cells::commands(view, session));
    commands.extend(insert_delete::commands(view, session));
    commands.extend(merge::commands(view, session));
    commands.extend(sort_dialog::commands(view, session));
    commands.extend(page_setup::page_commands(view, session));
    commands.push(find_replace::repeat_command(view, session));
    commands.push(crate::functions::command(view, session));
    commands.push(insert_chart::command(view, session));
    commands.push(paste_name::command(view, session));
    commands.push(crate::circular::command(view, session));
    commands.extend(name_manager::commands(view, session));
    commands.extend(scenario_manager::commands(view, session));
    commands.extend(sheet_tabs::commands(view, session));
    commands.extend(protection::commands(view, session));
    commands
}

/// A box for each column of a list. `chosen` says which are ticked.
fn column_boxes(legend: &'static str, name: &'static str, names: Memo<Vec<String>>, chosen: RwSignal<Vec<bool>>) -> AnyView {
    view! {
        <fieldset class="dna-column-choices">
            <legend>{legend}</legend>
            {move || names.get().into_iter().enumerate().map(|(index, label)| view! {
                <label>
                    <input type="checkbox" data-dnacalc=name
                        prop:checked=move || chosen.with(|chosen| chosen.get(index).copied().unwrap_or(false))
                        on:change=move |event| {
                            let on = event_target_checked(&event);
                            chosen.update(|chosen| if let Some(one) = chosen.get_mut(index) { *one = on; });
                        }/>
                    {label}
                </label>
            }).collect_view()}
        </fieldset>
    }.into_any()
}

/// A range typed in the dialog: `A1`, `$A$1:$B$3`, with or without a leading `=`, on the sheet the dialog opened over.
pub fn parse_range(text: &str, sheet: calc_skin::grid::Sheet) -> Option<Area> {
    let text = text.trim();
    let text = text.strip_prefix('=').unwrap_or(text).trim();
    let (first, last) = text.split_once(':').unwrap_or((text, text));
    let (r1, c1) = parse_address(first)?;
    let (r2, c2) = parse_address(last)?;
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    Some(Area(key(r1.min(r2), c1.min(c2)), key(r1.max(r2), c1.max(c2))))
}

/// An absolute A1 reference within the selection's worksheet.
pub fn absolute_area(area: Area) -> String {
    let cell = |at: calc_skin::grid::Key| format!("${}${}", calc_skin::address::column_letters(at.3), at.2);
    if area.0 == area.1 { cell(area.0) } else { format!("{}:{}", cell(area.0), cell(area.1)) }
}

#[cfg(test)]
mod layout_tests {
    use crate::dialog::{State, Target, layout::{layout, tests::{SIZES, sound}}};
    use calc_skin::grid::{Area, Key, Sheet};

    #[test]
    fn dc_sei2d__every_dialog_has_a_place_for_each_control() {
        let at = Key(0, 1, 1, 1);
        let target = Target {
            workbook: calc_skin::WorkbookId(1),
            revision: calc_skin::Revision(1),
            sheet: Sheet(0, 1),
            areas: vec![Area(at, at)],
            active: at,
        };
        for family in super::FAMILIES {
            let spec = (family.spec)(&target);
            let state = State::new(spec.clone(), []);
            let placed = layout(&spec, &|id| (family.shown)(&state, id), SIZES);
            sound(family.id, &placed);
            assert!(placed.width < 1000. && placed.height < 560., "{}: {} by {}", family.id, placed.width, placed.height);
        }
    }
}
