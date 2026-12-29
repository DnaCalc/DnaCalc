//! Outline commands use the existing axis edit, history and visibility path.
use crate::{CellEdit, CellInput, HostState};
use calc_doc_model::{Axis, AxisFormatEdit};
use calc_value::{CellKey, GridArea, SheetId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
/// Change the grouping or visibility of rows or columns on one worksheet.
pub enum OutlineChange {
    /// Add one level of grouping to a contiguous range.
    Group {
        /// First row or column, using one-based coordinates.
        first: u32,
        /// Last row or column, inclusive.
        last: u32,
    },
    /// Remove one level of grouping while preserving hidden detail.
    Ungroup {
        /// First row or column, using one-based coordinates.
        first: u32,
        /// Last row or column, inclusive.
        last: u32,
    },
    /// Expand or collapse one group identified by detail or its summary band.
    Detail {
        /// First selected row or column, using one-based coordinates.
        first: u32,
        /// Last selected row or column, inclusive.
        last: u32,
        /// Limit the selection to groups at this level when provided.
        level: Option<u8>,
        /// Expand the group when true and collapse it when false.
        show: bool,
    },
    /// Expand groups below the requested level and collapse groups at or above it.
    /// The display level ranges from 1 through 8.
    ShowLevel(u8),
    /// Remove every group while preserving hidden detail.
    Clear,
    /// Replace every group by those the formulas inside this area show, as [`detail_of_formulas`] finds them.
    Auto(GridArea),
    /// Put summaries after the detail when true or before it when false.
    SummaryAfter(bool),
}
/// The most levels of groups a worksheet has.
const LEVELS: u8 = 7;

/// Data > Group > Auto Outline: the level of each row or column that is detail of a summary formula. Microsoft's page
/// "Outline (group) data in a worksheet" asks for summary formulas beside their detail. Here a formula is one when
/// everything it reads stands in its own column (for rows; in its own row for columns), all on the side where the
/// outline has its detail, and reaches the cell next to it. Its detail is everything from there to the farthest cell it
/// reads; where that is itself a summary, its own detail belongs to it, so a total of subtotals takes in all of it.
fn detail_of_formulas(host: &HostState, rows: bool, within: GridArea, after: bool) -> BTreeMap<u32, u8> {
    let along = |at: CellKey| if rows { at.row() } else { at.column() };
    let across = |at: CellKey| if rows { at.column() } else { at.row() };
    let sheet = within.sheet();
    let mut found = BTreeSet::new();
    for (at, input) in host.model().sheet_cells(sheet).into_iter().flatten() {
        if !matches!(input, CellInput::Formula(_)) || !within.contains(at) {
            continue;
        }
        let read = host.precedents(at).unwrap_or_default();
        let beside = |area: &GridArea| {
            area.sheet() == sheet && across(area.first()) == across(at) && across(area.last()) == across(at)
        };
        let (Some(first), Some(last)) = (
            read.iter().map(|area| along(area.first())).min(), read.iter().map(|area| along(area.last())).max(),
        ) else { continue };
        let reaches = if after { last + 1 == along(at) } else { first == along(at) + 1 };
        if reaches && read.iter().all(beside) {
            found.insert((first, last));
        }
    }
    // A summary stands at the open end of its detail. Each round reaches one level of summaries further.
    for _ in 0..LEVELS {
        let all = found.clone();
        let farthest = |edge: u32| if after {
            all.iter().filter(|(_, last)| last + 1 == edge).map(|(first, _)| *first).min()
        } else {
            all.iter().filter(|(first, _)| *first == edge + 1).map(|(_, last)| *last).max()
        };
        found = all.iter().map(|&(first, last)| if after {
            (farthest(first).unwrap_or(first), last)
        } else {
            (first, farthest(last).unwrap_or(last))
        }).collect();
        if found == all {
            break;
        }
    }
    let mut levels = BTreeMap::new();
    for index in found.iter().flat_map(|&(first, last)| first..=last) {
        let level = levels.entry(index).or_insert(0);
        *level = (*level + 1).min(LEVELS);
    }
    levels
}

pub(crate) fn prepare(
    host: &HostState,
    sheet: SheetId,
    rows: bool,
    revision: u64,
    change: OutlineChange,
) -> Result<Vec<CellEdit>, String> {
    if host.revision().get() != revision {
        return Err("The workbook changed before outlining (dc-971p)".into());
    }
    // A program has met the object model's own rules, which let some of it through on a protected sheet.
    if !host.edited_by_a_program() || host.loaded().sheet(sheet).is_some_and(|held| held.is_macro_sheet()) {
        crate::can_edit(host, CellKey::new(sheet, 1, 1).map_err(|_| "Invalid worksheet")?)?;
    }
    let axis = if rows { Axis::Rows } else { Axis::Columns };
    let old = host.model().definitions().axis_layouts();
    let mut next = old.clone();
    let groups = old.outline_groups(sheet, axis);
    let range = |first: u32, last: u32| -> Result<(), String> {
        if first < 1 || first > last || last > axis.size() || last - first >= crate::actions::MOST_BANDS {
            Err(crate::actions::too_many_bands())
        } else {
            Ok(())
        }
    };
    let put = |next: &mut calc_doc_model::AxisLayouts, index: u32, level: u8, mask: u8| {
        let f = next
            .get(sheet, axis, index)
            .with_outline(level, mask)
            .expect("checked outline level");
        next.set(AxisFormatEdit::new(sheet, axis, index, f).expect("outline coordinate"));
    };
    match change {
        OutlineChange::Group { first, last } | OutlineChange::Ungroup { first, last } => {
            range(first, last)?;
            let add = matches!(change, OutlineChange::Group { .. });
            if add && (first..=last).any(|i| old.get(sheet, axis, i).outline_level() == 7) {
                return Err("Excel outlines have at most seven grouped levels (dc-971p)".into());
            }
            for index in first..=last {
                let level = old.get(sheet, axis, index).outline_level();
                put(
                    &mut next,
                    index,
                    if add {
                        level + 1
                    } else {
                        level.saturating_sub(1)
                    },
                    0,
                );
            }
            // Rebuild control bits from surviving groups, keeping independently collapsed children.
            for (index, f) in old.bands(sheet, axis) {
                if f.collapsed() != 0 {
                    let level = next.get(sheet, axis, index).outline_level();
                    put(&mut next, index, level, 0);
                }
            }
            for group in next.outline_groups(sheet, axis) {
                if group.summary < 1 || group.summary > axis.size() {
                    return Err("An outline needs an adjacent summary row or column inside the worksheet (dc-971p)".into());
                }
                if groups.iter().any(|g| {
                    let level = if first <= g.first && last >= g.last {
                        if add {
                            g.level + 1
                        } else {
                            g.level.saturating_sub(1)
                        }
                    } else {
                        g.level
                    };
                    g.first == group.first
                        && g.last == group.last
                        && g.collapsed
                        && level == group.level
                }) {
                    let f = next.get(sheet, axis, group.summary);
                    put(
                        &mut next,
                        group.summary,
                        f.outline_level(),
                        f.collapsed() | (1 << (group.level - 1)),
                    );
                }
            }
            if !add {
                // Documented Excel behaviour: removing outline structure keeps hidden detail.
                // https://support.microsoft.com/en-au/excel/outline-group-data-in-a-worksheet
                let before = old.outlined();
                let after = next.outlined();
                let hidden: Vec<_> = before
                    .bands(sheet, axis)
                    .filter(|(i, f)| f.hidden() && !after.get(sheet, axis, *i).hidden())
                    .map(|(i, _)| i)
                    .collect();
                for index in hidden {
                    let f = next.get(sheet, axis, index).with_hidden(true);
                    next.set(AxisFormatEdit::new(sheet, axis, index, f).unwrap());
                }
            }
        }
        // Documented Excel behaviour: hidden rows and columns stay hidden.
        // https://support.microsoft.com/en-us/office/outline-group-data-in-a-worksheet-08ce98c4-0063-4d42-8ac7-8278c49e9aff
        OutlineChange::Clear | OutlineChange::Auto(_) => {
            let hidden = old.outlined();
            for (index, f) in old.bands(sheet, axis) {
                if f.outline_level() > 0 || f.collapsed() != 0 {
                    put(&mut next, index, 0, 0);
                    if hidden.get(sheet, axis, index).hidden() {
                        let f = next.get(sheet, axis, index).with_hidden(true);
                        next.set(AxisFormatEdit::new(sheet, axis, index, f).expect("outline coordinate"));
                    }
                }
            }
            if let OutlineChange::Auto(within) = change {
                for (index, level) in detail_of_formulas(host, rows, within, old.summary_after(sheet, axis)) {
                    put(&mut next, index, level, 0);
                }
            }
        }
        OutlineChange::Detail {
            first,
            last,
            level,
            show,
        } => {
            range(first, last)?;
            let mut candidates: Vec<_> = groups
                .iter()
                .filter(|g| {
                    level.is_none_or(|l| l == g.level)
                        && ((first >= g.first && last <= g.last)
                            || (first == last && first == g.summary))
                })
                .collect();
            candidates.sort_by_key(|g| (g.last - g.first, std::cmp::Reverse(g.level)));
            let group = candidates
                .first()
                .ok_or("Select grouped detail or its summary band (dc-971p)")?;
            if group.summary < 1 || group.summary > axis.size() {
                return Err(
                    "The outline has no summary band inside the worksheet (dc-971p)".into(),
                );
            }
            let f = next.get(sheet, axis, group.summary);
            let bit = 1 << (group.level - 1);
            put(
                &mut next,
                group.summary,
                f.outline_level(),
                if show {
                    f.collapsed() & !bit
                } else {
                    f.collapsed() | bit
                },
            );
        }
        OutlineChange::ShowLevel(level) => {
            if !(1..=8).contains(&level) {
                return Err("Choose an outline level from 1 to 8 (dc-971p)".into());
            }
            for group in &groups {
                if group.summary < 1 || group.summary > axis.size() {
                    return Err(
                        "The outline has no summary band inside the worksheet (dc-971p)".into(),
                    );
                }
                let f = next.get(sheet, axis, group.summary);
                let bit = 1 << (group.level - 1);
                put(
                    &mut next,
                    group.summary,
                    f.outline_level(),
                    if group.level >= level {
                        f.collapsed() | bit
                    } else {
                        f.collapsed() & !bit
                    },
                );
            }
        }
        OutlineChange::SummaryAfter(after) => {
            let f = next.get(sheet, axis, 1);
            next.set(
                AxisFormatEdit::new(sheet, axis, 1, f)
                    .unwrap()
                    .with_summary_after(after),
            );
            for (index, f) in old.bands(sheet, axis) {
                if f.collapsed() != 0 {
                    let level = f.outline_level();
                    put(&mut next, index, level, 0);
                }
            }
            for group in next.outline_groups(sheet, axis) {
                if group.summary < 1 || group.summary > axis.size() {
                    return Err("This summary direction would put a control outside the worksheet (dc-971p)".into());
                }
                if groups.iter().any(|g| {
                    g.first == group.first
                        && g.last == group.last
                        && g.level == group.level
                        && g.collapsed
                }) {
                    let f = next.get(sheet, axis, group.summary);
                    put(
                        &mut next,
                        group.summary,
                        f.outline_level(),
                        f.collapsed() | (1 << (group.level - 1)),
                    );
                }
            }
        }
    }
    let indices: BTreeSet<_> = old
        .bands(sheet, axis)
        .chain(next.bands(sheet, axis))
        .map(|(i, _)| i)
        .chain([1])
        .collect();
    let mut edits = Vec::new();
    for index in indices {
        let (a, b) = (old.get(sheet, axis, index), next.get(sheet, axis, index));
        let summary =
            index == 1 && old.summary_after(sheet, axis) != next.summary_after(sheet, axis);
        if a != b || summary {
            let edit = AxisFormatEdit::new(sheet, axis, index, b).unwrap();
            edits.push(CellEdit::AxisFormat(if summary {
                edit.with_summary_after(next.summary_after(sheet, axis))
            } else {
                edit
            }));
        }
    }
    // Reuse visibility preflight so opaque imported filters cannot lose their hidden state.
    for edit in &edits {
        if let CellEdit::AxisFormat(e) = edit {
            crate::actions::axis_format_edits(
                host,
                sheet,
                rows,
                e.index(),
                1,
                None,
                Some(e.format().hidden()),
            )?;
        }
    }
    edits.extend(crate::shapes::kept_sizes(host, sheet, &edits));
    Ok(edits)
}
