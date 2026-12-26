use super::*;

// Field flag, saved item type, Excel caption, aggregation.
/// The flag of a chosen subtotal in a field's attributes, its kind among the field's items, its name in a caption and
/// its function.
pub(super) type CustomSubtotal = (&'static str, &'static str, &'static str, &'static str);
pub(super) const CUSTOM_SUBTOTALS: [CustomSubtotal; 11] = [
    ("sumSubtotal", "sum", "Sum", "sum"),
    ("countASubtotal", "countA", "Count", "count"),
    ("avgSubtotal", "avg", "Average", "average"),
    ("maxSubtotal", "max", "Max", "max"),
    ("minSubtotal", "min", "Min", "min"),
    ("productSubtotal", "product", "Product", "product"),
    ("countSubtotal", "count", "Count", "countNums"),
    ("stdDevSubtotal", "stdDev", "StdDev", "stdDev"),
    ("stdDevPSubtotal", "stdDevP", "StdDevp", "stdDevp"),
    ("varSubtotal", "var", "Var", "var"),
    ("varPSubtotal", "varP", "Varp", "varp"),
];

pub(super) fn plain_text(s: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_utf16_code_units(s.encode_utf16().collect()))
}
pub(super) fn axis_item(kind: &str, repeat: u32, indexes: Vec<u32>) -> PivotAxisItem {
    PivotAxisItem {
        kind: kind.into(),
        repeat,
        indexes,
        ..Default::default()
    }
}
/// Write a group's label, and note the number format of its cell where the label is a number or a date.
pub(super) fn put_label(
    cells: &mut BTreeMap<(u32, u32), CalcValue>,
    formats: &mut BTreeMap<(u32, u32), u32>,
    at: (u32, u32),
    group: &Group,
) -> Result<(), PivotIssue> {
    let value = group_label(group)?;
    if let Some(format) = group.format.filter(|_| matches!(value.core_ref(), calc_value::CoreRef::Number(_))) {
        formats.insert(at, format);
    }
    cells.insert(at, value);
    Ok(())
}
fn group_label(group: &Group) -> Result<CalcValue, PivotIssue> {
    if let Some(caption) = &group.caption {
        return Ok(plain_text(caption));
    }
    match &group.key {
        PivotItem::Missing => Ok(plain_text("(blank)")),
        PivotItem::Text(value) if value.is_empty() => Ok(CalcValue::empty()),
        PivotItem::Boolean(value) => Ok(plain_text(if *value { "TRUE" } else { "FALSE" })),
        PivotItem::Error(value) => Ok(plain_text(value)),
        _ => item_value(&group.key),
    }
}
/// Traverse either axis in field-item order. Visitors decide how each node is rendered.
trait AxisVisitor {
    fn children(&self, prefix: &[usize]) -> Vec<usize>;
    fn enter(&mut self, path: &[usize]) -> Result<bool, PivotIssue>;
    fn leave(&mut self, path: &[usize]) -> Result<(), PivotIssue>;
}
fn walk_axis<V: AxisVisitor>(visitor: &mut V, path: &mut Vec<usize>) -> Result<(), PivotIssue> {
    for child in visitor.children(path) {
        path.push(child);
        if visitor.enter(path)? {
            walk_axis(visitor, path)?;
        }
        visitor.leave(path)?;
        path.pop();
    }
    Ok(())
}

/// The rows of a pivot with several row fields, written depth first: a group's own row (compact
/// and outline) or its first leaf row (tabular), its children, then its total row if it has one.
pub(super) struct Walk<'a> {
    pub(super) levels: &'a [Vec<Group>],
    /// `totals[k]` holds the total of each path of `k + 1` groups.
    pub(super) totals: &'a [BTreeMap<Vec<usize>, Total>],
    pub(super) position: &'a [Vec<Option<u32>>],
    pub(super) form: Form,
    pub(super) subtotal_top: bool,
    pub(super) subtotal_on: &'a [bool],
    pub(super) blank_after: &'a [bool],
    /// The groups of each level whose inner fields are not shown.
    pub(super) collapsed: &'a [Vec<bool>],
    pub(super) fill_down: bool,
    pub(super) kind: &'a str,
    pub(super) value_column: u32,
    pub(super) r: u32,
    /// Tabular: how many leading levels of the current path already show their labels.
    pub(super) printed: usize,
    pub(super) cells: BTreeMap<(u32, u32), CalcValue>,
    label_formats: BTreeMap<(u32, u32), u32>,
    pub(super) axis: Vec<PivotAxisItem>,
    /// Output rows that carry a value and the field-item path defining their total.
    pub(super) row_paths: Vec<(u32, Vec<usize>, Option<usize>, Option<&'static str>)>,
    custom_subtotals: &'a [CustomSubtotal],
    custom_level: usize,
    subtotal_source_names: Option<&'a [&'a str]>,
    /// For each level that is sorted by value inside its outer items: whether from the largest down.
    pub(super) inner_sorts: &'a [Option<bool>],
    pub(super) collect_paths: bool,
    pub(super) values_level: Option<usize>,
    pub(super) value_captions: &'a [String],
    pub(super) value_kinds: &'a [&'a str],
}
impl<'a> Walk<'a> {
    pub(super) fn visit(&mut self, path: &mut Vec<usize>) -> Result<(), PivotIssue> {
        walk_axis(self, path)
    }
    fn measure_for(&self, path: &[usize]) -> usize {
        self.values_level
            .and_then(|index| path.get(index))
            .copied()
            .unwrap_or(0)
    }
    fn kind_for(&self, path: &[usize]) -> &'a str {
        self.value_kinds
            .get(self.measure_for(path))
            .copied()
            .unwrap_or(self.kind)
    }
}
impl AxisVisitor for Walk<'_> {
    /// The groups present under `prefix`, in the order of the next field's items.
    fn children(&self, prefix: &[usize]) -> Vec<usize> {
        let level = prefix.len();
        let mut low = prefix.to_vec();
        low.push(0);
        let mut found: Vec<usize> = self.totals[level]
            .range(low..)
            .take_while(|(k, _)| k[..level] == *prefix)
            .map(|(k, _)| k[level])
            .collect();
        found.dedup();
        if let Some(descending) = self.inner_sorts.get(level).copied().flatten() {
            let mut path = prefix.to_vec();
            let mut scored: Vec<(usize, f64)> = found.into_iter().map(|child| {
                path.push(child);
                let total = match self.totals[level][&path].result(self.kind).core_ref() {
                    calc_value::CoreRef::Number(number) => number,
                    _ => unreachable!("validated inner sort total"),
                };
                path.pop();
                (child, total)
            }).collect();
            // Every sort by value starts from the order by hand.
            scored.sort_by_key(|&(child, _)| (self.levels[level][child].old, self.levels[level][child].first));
            super::records::by_value(&mut scored, |&(_, total)| total, descending);
            found = scored.into_iter().map(|(child, _)| child).collect();
        }
        found
    }
    fn enter(&mut self, path: &[usize]) -> Result<bool, PivotIssue> {
        let level = path.len() - 1;
        let depth = self.levels.len();
        let g = path[level];
        let group = &self.levels[level][g];
        let x = self.position[level][g].expect("visible group");
        let total = self.totals[level][&*path].result(self.kind_for(path));
        let label_column = if self.form == Form::Compact {
            0
        } else {
            level as u32
        };
        let data_index = self.measure_for(path) as u32;
        if level + 1 == depth {
            match self.form {
                Form::Compact | Form::Outline => {
                    put_label(&mut self.cells, &mut self.label_formats, (self.r, label_column), group)?;
                    self.cells.insert((self.r, self.value_column), total);
                    let mut item = axis_item("data", level as u32, vec![x]);
                    item.data_index = data_index;
                    self.axis.push(item);
                }
                Form::Tabular => {
                    // Labels print from the first level not yet shown (or every level when the
                    // labels repeat); the row item names the same levels.
                    let from = self.printed.min(level);
                    let mut indexes = Vec::new();
                    for (l, &gl) in path.iter().enumerate() {
                        if l >= from {
                            indexes.push(self.position[l][gl].expect("visible group"));
                        }
                        if l >= from || self.fill_down {
                            put_label(&mut self.cells, &mut self.label_formats, (self.r, l as u32), &self.levels[l][gl])?;
                        }
                    }
                    self.cells.insert((self.r, self.value_column), total);
                    let mut item = axis_item("data", from as u32, indexes);
                    item.data_index = data_index;
                    self.axis.push(item);
                    self.printed = depth;
                }
            }
            if self.collect_paths {
                self.row_paths.push((self.r, path.to_vec(), None, None));
            }
            self.r += 1;
            return Ok(false);
        }
        match self.form {
            Form::Compact | Form::Outline => {
                put_label(&mut self.cells, &mut self.label_formats, (self.r, label_column), group)?;
                if self.subtotal_top
                    && self.subtotal_on[level]
                    && (self.custom_subtotals.is_empty() || level != self.custom_level)
                    && !self.values_level.is_some_and(|v| level <= v)
                {
                    self.cells.insert((self.r, self.value_column), total);
                    if self.collect_paths {
                        self.row_paths.push((self.r, path.to_vec(), None, None));
                    }
                }
                let mut item = axis_item("data", level as u32, vec![x]);
                item.data_index = data_index;
                self.axis.push(item);
                self.r += 1;
            }
            Form::Tabular => self.printed = self.printed.min(level),
        }
        Ok(!self.collapsed[level][g])
    }
    fn leave(&mut self, path: &[usize]) -> Result<(), PivotIssue> {
        let level = path.len() - 1;
        if level + 1 == self.levels.len() {
            return Ok(());
        }
        let g = path[level];
        let x = self.position[level][g].expect("visible group");
        if !self.custom_subtotals.is_empty() && level == self.custom_level {
            let group = label_text(&self.levels[level][g])?;
            let label_column = if self.form == Form::Compact {
                0
            } else {
                level as u32
            };
            for &(_, item_kind, caption, calculation) in self.custom_subtotals {
                let measures = if self.subtotal_source_names.is_some() {
                    0..self.value_captions.len()
                } else {
                    let measure = self
                        .values_level
                        .and_then(|index| path.get(index))
                        .copied()
                        .unwrap_or(0);
                    measure..measure + 1
                };
                for measure in measures {
                    let label = match self.subtotal_source_names {
                        Some(sources) => format!("{group} {caption} of {}", sources[measure]),
                        None => format!("{group} {caption}"),
                    };
                    self.cells
                        .insert((self.r, label_column), plain_text(&label));
                    let mut item = axis_item(item_kind, level as u32, vec![x]);
                    item.data_index = measure as u32;
                    self.axis.push(item);
                    if self.collect_paths {
                        let measure = self.values_level.map(|_| measure);
                        self.row_paths
                            .push((self.r, path.to_vec(), measure, Some(calculation)));
                    }
                    self.r += 1;
                }
            }
            self.printed = level;
        } else if self.subtotal_on[level] && self.values_level.is_some_and(|v| level < v) {
            let group = &self.levels[level][g];
            for (measure, caption) in self.value_captions.iter().enumerate() {
                self.cells.insert(
                    (self.r, level as u32),
                    plain_text(&format!("{} {}", label_text(group)?, caption)),
                );
                let mut item = axis_item("default", level as u32, vec![x]);
                item.data_index = measure as u32;
                self.axis.push(item);
                if self.collect_paths {
                    self.row_paths
                        .push((self.r, path.to_vec(), Some(measure), None));
                }
                self.r += 1;
            }
            self.printed = level;
        } else if self.subtotal_on[level] {
            let label_column = if self.form == Form::Compact {
                0
            } else {
                level as u32
            };
            let group = &self.levels[level][g];
            let data_index = self.measure_for(path) as u32;
            let total = self.totals[level][&*path].result(self.kind_for(path));
            let total_label = plain_text(&format!("{} Total", label_text(group)?));
            match self.form {
                Form::Compact | Form::Outline if !self.subtotal_top => {
                    self.cells.insert((self.r, label_column), total_label);
                    self.cells.insert((self.r, self.value_column), total);
                    let mut item = axis_item("default", level as u32, vec![x]);
                    item.data_index = data_index;
                    self.axis.push(item);
                    if self.collect_paths {
                        self.row_paths.push((self.r, path.to_vec(), None, None));
                    }
                    self.r += 1;
                }
                Form::Tabular => {
                    self.cells.insert((self.r, level as u32), total_label);
                    self.cells.insert((self.r, self.value_column), total);
                    let mut item = axis_item("default", level as u32, vec![x]);
                    item.data_index = data_index;
                    self.axis.push(item);
                    if self.collect_paths {
                        self.row_paths.push((self.r, path.to_vec(), None, None));
                    }
                    self.r += 1;
                    self.printed = level;
                }
                _ => {}
            }
        }
        if self.blank_after[level] {
            self.axis.push(axis_item("blank", 0, vec![x]));
            self.r += 1;
        }
        Ok(())
    }
}
/// A column axis level. The Values level contains the data fields in their declared order.
struct ColumnLevel {
    field: Option<usize>,
    groups: Vec<Group>,
    positions: Vec<Option<u32>>,
    /// The groups whose inner fields are not shown.
    collapsed: Vec<bool>,
}
struct ColumnEntry {
    /// The groups from the outermost level; a collapsed item's path ends at it.
    path: Vec<usize>,
    measure: usize,
    kind: &'static str,
}

/// Column visitor for the same depth-first walk used by rows.
struct ColumnWalk<'a> {
    paths: &'a std::collections::BTreeSet<Vec<usize>>,
    levels: &'a [ColumnLevel],
    measures: usize,
    output: &'a mut Vec<ColumnEntry>,
}
impl ColumnWalk<'_> {
    /// Whether `path` ends at an item whose inner fields are not shown: one column holds its total, under its
    /// plain label (Excel 16.0.20625, dc-b4k8c).
    fn is_collapsed(&self, path: &[usize]) -> bool {
        let depth = path.len() - 1;
        self.levels[depth].collapsed.get(path[depth]).copied().unwrap_or(false)
    }
}
impl AxisVisitor for ColumnWalk<'_> {
    fn children(&self, prefix: &[usize]) -> Vec<usize> {
        let depth = prefix.len();
        self.paths
            .range(prefix.to_vec()..)
            .take_while(|path| path.starts_with(prefix))
            .map(|path| path[depth])
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    fn enter(&mut self, path: &[usize]) -> Result<bool, PivotIssue> {
        if path.len() != self.levels.len() && !self.is_collapsed(path) {
            return Ok(true);
        }
        let measure = self
            .levels
            .iter()
            .position(|l| l.field.is_none())
            .map_or(0, |i| path[i]);
        self.output.push(ColumnEntry {
            path: path.to_vec(),
            measure,
            kind: "data",
        });
        Ok(false)
    }
    fn leave(&mut self, path: &[usize]) -> Result<(), PivotIssue> {
        let depth = path.len() - 1;
        if self.levels[depth].field.is_some()
            && !self.is_collapsed(path)
            && self.levels[depth + 1..].iter().any(|l| l.field.is_some())
        {
            let measure = self
                .levels
                .iter()
                .position(|l| l.field.is_none())
                .filter(|&i| i <= depth)
                .map(|i| path[i]);
            match measure {
                Some(measure) => self.output.push(ColumnEntry {
                    path: path.to_vec(),
                    measure,
                    kind: "default",
                }),
                None => {
                    for measure in 0..self.measures {
                        self.output.push(ColumnEntry {
                            path: path.to_vec(),
                            measure,
                            kind: "default",
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

/// The groups in the order of the saved item list, which a sort by value leaves as it is.
fn by_hand(groups: &[Group]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|&i| (groups[i].old, groups[i].first));
    order
}

/// The index of each shown group's item in the field's saved item list. A hidden item keeps its slot there (m5
/// out-del-cells-partial-up: Excel saves East, North hidden, South and its rows name South as item 2).
pub(super) fn positions(groups: &[Group], preserve_items: bool) -> Vec<Option<u32>> {
    let mut result = vec![None; groups.len()];
    if preserve_items {
        for (position, i) in by_hand(groups).into_iter().enumerate() {
            if !groups[i].hidden {
                result[i] = Some(position as u32);
            }
        }
    } else {
        for (slot, group) in groups.iter().enumerate() {
            if !group.hidden {
                result[slot] = Some(slot as u32);
            }
        }
    }
    result
}

/// Whether the fields inside this item are not shown.
pub(super) fn item_collapsed(field: &PivotField, shared: u32) -> bool {
    field.items.iter().any(|item| item.collapsed && item.kind == "data" && item.index == Some(shared))
}

/// The item list of an axis field after a layout: shown items in their positions, a hidden item in its own slot; hidden
/// items of no current group follow, then retained ones, then the subtotals.
#[allow(clippy::too_many_arguments)]
pub(super) fn field_items(
    table: &PivotTable,
    cache: &PivotCache,
    field: usize,
    groups: &[Group],
    positions: &[Option<u32>],
    retains_missing: bool,
    keeps_subtotals: bool,
    add_default: bool,
) -> Vec<PivotFieldItem> {
    let saved = &table.fields[field];
    let saved_hidden = |shared: u32| {
        saved.items.iter().find(|item| item.hidden && item.kind == "data" && item.index == Some(shared))
    };
    let mut order: Vec<_> = (0..groups.len())
        .filter(|&i| positions[i].is_some() || groups[i].hidden)
        .collect();
    let mut slots: Vec<usize> = (0..groups.len()).collect();
    if saved.sort_measure.is_some() {
        for (slot, i) in by_hand(groups).into_iter().enumerate() {
            slots[i] = slot;
        }
    }
    order.sort_by_key(|&i| positions[i].unwrap_or(slots[i] as u32));
    let mut out = order
        .iter()
        .map(|&i| match saved_hidden(groups[i].shared) {
            Some(hidden) if positions[i].is_none() => hidden.clone(),
            _ => PivotFieldItem {
                index: Some(groups[i].shared),
                kind: "data".into(),
                hidden: false,
                missing: false,
                calculated: cache.fields[field].formula_items.contains(&groups[i].shared),
                collapsed: item_collapsed(saved, groups[i].shared),
                caption: groups[i].caption.clone(),
            },
        })
        .collect::<Vec<_>>();
    out.extend(
        saved
            .items
            .iter()
            .filter(|item| {
                item.hidden
                    && !(item.kind == "data"
                        && item.index.is_some_and(|shared| {
                            order.iter().any(|&i| groups[i].hidden && groups[i].shared == shared)
                        }))
            })
            .cloned(),
    );
    if retains_missing {
        let present: std::collections::BTreeSet<_> = groups.iter().map(|group| group.shared).collect();
        out.extend(
            saved
                .items
                .iter()
                .filter(|item| item.kind == "data" && item.index.is_some_and(|index| !present.contains(&index)))
                .cloned()
                .map(|mut item| {
                    item.missing = true;
                    item
                }),
        );
    }
    if keeps_subtotals {
        out.extend(saved.items.iter().filter(|item| item.kind != "data").cloned());
    } else if add_default {
        out.push(PivotFieldItem {
            index: None,
            kind: "default".into(),
            hidden: false,
            missing: false,
            calculated: false,
            // Excel closes this item with the others when it closes a whole field, and leaves it so.
            collapsed: saved.items.iter().any(|item| item.kind == "default" && item.collapsed),
            caption: None,
        });
    }
    out
}

/// Column combinations and their row paths use the shared depth-first axis walk.
pub(super) fn render_axes(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
) -> Result<PivotLayout, PivotIssue> {
    use std::collections::{BTreeMap, BTreeSet};
    let bad = |why: &str| refusal(&table.part, why);
    // usize::MAX denotes Values; the other sentinel is the root of an empty row axis.
    const ROOT: usize = usize::MAX - 1;
    let root_only = table.row_fields.is_empty();
    let mut row_fields = table
        .row_fields
        .iter()
        .map(|&field| {
            if field == -2 {
                Ok(usize::MAX)
            } else {
                usize::try_from(field).map_err(|_| bad("Invalid row field"))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if root_only {
        // Two measured shapes: Values alone on the columns (a sum and a product of one field), and source
        // fields on the columns with one value (the row field of a pivot was dropped, dc-8wp.16, or Show Detail
        // moved it to the columns, dc-b4k8c).
        let values_alone = table.column_fields == [-2]
            && table.data_fields.len() == 2
            && table.data_fields[0].subtotal == "sum"
            && table.data_fields[1].subtotal == "product"
            && table.data_fields[0].field == table.data_fields[1].field;
        let source_columns = !table.column_fields.is_empty()
            && table.column_fields.iter().all(|&field| field >= 0)
            && table.data_fields.len() == 1;
        if !(values_alone || source_columns)
            || !table.page_fields.is_empty()
            || !table.filters.is_empty()
            || cache
                .fields
                .iter()
                .any(|field| field.group.is_some() || field.attributes.contains_key("formula"))
            || !cache.calculated_items.is_empty()
        {
            return Err(bad("This empty row axis is not modelled"));
        }
        row_fields.push(ROOT);
    }
    let row_values = row_fields.iter().position(|&field| field == usize::MAX);
    let row = if root_only {
        table.data_fields[0].field as usize
    } else {
        row_fields
            .iter()
            .copied()
            .find(|&field| field != usize::MAX)
            .ok_or_else(|| bad("A source row field is required"))?
    };
    let multiple_rows = row_fields.len() > 1;
    if row_fields.len() > 64
        || row_fields
            .iter()
            .any(|&field| field != usize::MAX && field != ROOT && field >= cache.fields.len())
        || row_fields
            .iter()
            .enumerate()
            .any(|(i, field)| row_fields[..i].contains(field))
    {
        return Err(bad("Invalid or repeated row field"));
    }
    let value_level = table.column_fields.iter().filter(|&&f| f == -2).count();
    let values_only = table.column_fields == [-2];
    let rows_only = table.column_fields.is_empty();
    let classic = truthy(table.attributes.get("gridDropZones"), false);
    let classic_rows_only =
        classic && rows_only && row_values.is_none() && table.data_fields.len() == 1;
    if classic_rows_only && multiple_rows {
        return Err(PivotIssue {
            part: table.part.clone(),
            detail: "Classic layouts with multiple row fields are not modelled".into(),
            owner: "dc-q05bw",
        });
    }
    if classic
        && values_only
        && table
            .location
            .get("firstDataRow")
            .and_then(|offset| offset.parse::<u32>().ok())
            .is_some_and(|offset| offset > 1)
    {
        return Err(PivotIssue {
            part: table.part.clone(),
            detail: "Refresh would remove a saved header row from this classic layout with Values on columns".into(),
            owner: "dc-q05bw",
        });
    }
    let compact_rows = table
        .fields
        .get(row)
        .is_some_and(|field| truthy(field.attributes.get("compact"), true));
    // Two sums beside each other, alone or under each item of one column field (tests/fixtures/pivot/filters).
    let compact_column_values = (values_only
        || matches!(table.column_fields.as_slice(), [field, -2] if *field >= 0))
        && row_values.is_none()
        && row_fields.len() == 2
        && compact_rows
        && table.data_fields.len() == 2
        && table.data_fields.iter().all(|data| data.subtotal == "sum");
    if table.data_fields.iter().any(|data| {
        data.extended_show.is_some()
            && data
                .attributes
                .get("showDataAs")
                .is_some_and(|show| show != "normal")
    }) {
        return Err(bad("Conflicting value calculations are not modelled"));
    }
    let multiple_displays = values_only
        && row_fields.len() == 1
        && table.data_fields.len() == 2
        && table.page_fields.is_empty()
        && table.filters.is_empty()
        && cache.fields[row].group.is_none()
        && table.fields.get(row).is_some_and(|field| {
            field.sort_measure.is_none() && field.items.iter().all(|item| !item.hidden)
        })
        && table
            .data_fields
            .iter()
            .all(|data| data.subtotal == "sum" && data.extended_show.is_none())
        && table.data_fields[0]
            .attributes
            .get("showDataAs")
            .is_some_and(|show| show == "percentOfTotal")
        && table.data_fields[1]
            .attributes
            .get("showDataAs")
            .is_some_and(|show| show == "runTotal")
        && table.data_fields[1]
            .attributes
            .get("baseField")
            .and_then(|base| base.parse::<usize>().ok())
            == Some(row);
    // Several value fields that are shown in other ways are laid out field by field.
    let calculated = |data: &PivotDataField| {
        data.extended_show.is_some() || data.attributes.get("showDataAs").is_some_and(|show| show != "normal")
    };
    if !multiple_displays && table.data_fields.len() > 1 && table.data_fields.iter().any(calculated) {
        return Err(bad("Value calculations over several value fields are not modelled"));
    }
    let show = if multiple_displays {
        "normal"
    } else {
        match table
            .data_fields
            .first()
            .and_then(|d| d.extended_show.as_deref())
        {
            Some("percentOfParentRow") => "percentOfCol",
            Some("percentOfParentCol") => "percentOfRow",
            Some("percentOfParent") => "percentOfParent",
            Some("percentOfRunningTotal") => "percentRunTotal",
            Some("rankAscending") => "rankAscending",
            Some("rankDescending") => "rankDescending",
            Some(_) => return Err(bad("This extended value calculation is not modelled")),
            None => table
                .data_fields
                .first()
                .and_then(|d| d.attributes.get("showDataAs"))
                .map(String::as_str)
                .unwrap_or("normal"),
        }
    };
    let percent = matches!(show, "percentOfCol" | "percentOfRow" | "percentOfTotal");
    let indexed = show == "index";
    let relative = matches!(
        show,
        "difference"
            | "percent"
            | "percentDiff"
            | "runTotal"
            | "percentRunTotal"
            | "rankAscending"
            | "rankDescending"
    );
    let parent_percent = show == "percentOfParent";
    if parent_percent
        && (row_fields.len() != 2
            || !rows_only
            || row_values.is_some()
            || table.data_fields.len() != 1
            || table.data_fields[0].subtotal != "sum"
            || !table.page_fields.is_empty()
            || !table.filters.is_empty()
            || table.data_fields[0]
                .attributes
                .get("baseField")
                .and_then(|base| base.parse::<usize>().ok())
                .is_none_or(|base| !row_fields.contains(&base))
            || row_fields.iter().any(|&field| {
                table.fields.get(field).is_none_or(|field| {
                    truthy(field.attributes.get("compact"), true)
                        || truthy(field.attributes.get("outline"), true)
                        || field.sort_measure.is_some()
                        || field.items.iter().any(|item| item.hidden)
                })
            }))
    {
        return Err(bad("This parent percentage layout is not modelled"));
    }
    if show != "normal"
        && !parent_percent
        && (!(percent || indexed || relative)
            || table.column_fields.len() != 1
            || values_only
            || table.data_fields.len() != 1)
    {
        return Err(bad("This value calculation layout is not modelled"));
    }
    let custom_subtotal = |field: usize| {
        table.fields[field].attributes.iter().any(|(name, value)| {
            name.ends_with("Subtotal") && name != "defaultSubtotal" && truthy(Some(value), false)
        })
    };
    let selected_subtotals = |field: usize| {
        table.fields[field]
            .items
            .iter()
            .filter(|item| item.kind != "data")
            .map(|item| item.kind.as_str())
            .collect::<Vec<_>>()
    };
    // With Values on noncompact rows, each row level has its own label column.
    // A column field adds a header above those labels and supplies the intersections.
    let crossed_row_values = row_values.is_some() && !compact_rows && !rows_only;
    let custom_level = usize::from(row_values == Some(0));
    let subtotal_list: Vec<_> = CUSTOM_SUBTOTALS
        .iter()
        .copied()
        .filter(|(flag, _, _, _)| {
            table
                .fields
                .get(row)
                .is_some_and(|field| truthy(field.attributes.get(*flag), false))
        })
        .collect();
    let crossed_column_values =
        value_level == 1 && !compact_rows && table.column_fields.len() > 1 && row_values.is_none();
    let custom = table.fields.len() == cache.fields.len()
        && (crossed_column_values
            || (crossed_row_values
                && row_fields[custom_level + 1..]
                    .iter()
                    .any(|&field| field != usize::MAX))
            || (row_fields.len() == 2
                && row_values.is_none()
                && ((rows_only && table.data_fields.len() == 1)
                    || (values_only && table.data_fields.len() == 2))
                && table.data_fields.iter().all(|data| data.subtotal == "sum")))
        && show == "normal"
        && table.page_fields.is_empty()
        && table.filters.is_empty()
        && row_fields
            .iter()
            .filter(|&&field| field < cache.fields.len())
            .all(|&field| {
                let field_options = &table.fields[field];
                field_options.sort_measure.is_none()
                    && field_options.items.iter().all(|item| !item.hidden)
                    && !truthy(field_options.attributes.get("insertBlankRow"), false)
                    && (field == row || !custom_subtotal(field))
            })
        && !subtotal_list.is_empty()
        && (rows_only || !subtotal_list.iter().any(|entry| entry.3 == "product"))
        && selected_subtotals(row)
            .into_iter()
            .eq(subtotal_list.iter().map(|&(_, item, _, _)| item));
    let custom_subtotals = if custom {
        subtotal_list.as_slice()
    } else {
        &[]
    };
    let product_subtotals = custom_subtotals.iter().any(|entry| entry.3 == "product");
    if (multiple_rows && show != "normal" && !parent_percent)
        || (multiple_rows
            && row_values.is_none()
            && table.data_fields.len() != 1
            && !custom
            && !compact_column_values
            && !crossed_column_values)
        || (row_values.is_some()
            && ((table.column_fields.len() > 1 && !crossed_row_values)
                || (!crossed_row_values
                    && (row_fields.len() > 3
                        || table.data_fields.iter().any(|d| d.subtotal != "sum")))
                || table.data_fields.iter().any(|d| d.extended_show.is_some())))
        || row >= cache.fields.len()
        || table.fields.len() != cache.fields.len()
        || value_level + usize::from(row_values.is_some()) > 1
        || (table.data_fields.len() > 1) != (value_level + usize::from(row_values.is_some()) == 1)
        || table.data_fields.iter().any(|d| {
            d.field as usize >= cache.fields.len()
                || !matches!(
                    d.subtotal.as_str(),
                    "sum"
                        | "count"
                        | "countNums"
                        | "min"
                        | "max"
                        | "average"
                        | "product"
                        | "stdDev"
                        | "stdDevp"
                        | "var"
                        | "varp"
                )
                || d.attributes.get("showDataAs").is_some_and(|v| {
                    v != "normal" && !(percent || indexed || relative || multiple_displays)
                })
        })
    {
        return Err(bad("This pivot axis or value aggregation is not modelled"));
    }
    let source_count = cache
        .fields
        .iter()
        .take_while(|field| {
            !matches!(
                field.attributes.get("databaseField").map(String::as_str),
                Some("0" | "false")
            )
        })
        .count();
    let calculated_fields = cache
        .fields
        .iter()
        .any(|field| field.attributes.contains_key("formula"));
    if calculated_fields
        && (source_count == 0
            || source_count > 64
            || cache.fields.len() > 128
            || row_fields.len() != 1
            || row >= source_count
            || table.column_fields.len() > 1
            || !table.page_fields.is_empty()
            || !table.filters.is_empty()
            || show != "normal"
            || cache.fields.iter().any(|field| field.group.is_some())
            || cache.fields[source_count..]
                .iter()
                .any(|field| !field.attributes.contains_key("formula"))
            || table
                .column_fields
                .iter()
                .any(|&field| field >= 0 && field as usize >= source_count)
            || table
                .data_fields
                .iter()
                .any(|data| !matches!(data.subtotal.as_str(), "sum" | "average"))
            || table.fields.iter().any(|field| {
                field.sort_measure.is_some() || field.items.iter().any(|item| item.hidden)
            }))
    {
        return Err(bad("This calculated-field layout is not modelled"));
    }
    let calculated_item = cache.calculated_items.first();
    if calculated_item.is_some_and(|item| {
        cache.calculated_items.len() != 1
            || calculated_fields
            || row_fields.len() != 1
            || item.field as usize != row
            || table.column_fields.len() > 1
            || !table.page_fields.is_empty()
            || !table.filters.is_empty()
            || show != "normal"
            || cache.fields.iter().any(|field| field.group.is_some())
            || table.data_fields.iter().any(|data| data.subtotal != "sum")
            || table.fields.iter().enumerate().any(|(index, field)| {
                field.sort_measure.is_some()
                    || field.items.iter().any(|field_item| {
                        field_item.hidden
                            || (field_item.calculated
                                && (index != row || field_item.index != Some(item.item)))
                    })
            })
            || table.fields[row]
                .items
                .iter()
                .filter(|field_item| field_item.calculated)
                .count()
                != 1
    }) {
        return Err(bad("This calculated-item layout is not modelled"));
    }
    if calculated_item.is_none()
        && table
            .fields
            .iter()
            .any(|field| field.items.iter().any(|item| item.calculated))
    {
        return Err(bad("The calculated item definition is unavailable"));
    }
    let numeric_groups: Vec<_> = cache
        .fields
        .iter()
        .enumerate()
        .filter_map(|(index, field)| {
            field
                .group
                .as_ref()
                .and_then(|group| group.numeric_items.as_ref())
                .map(|_| index)
        })
        .collect();
    if !numeric_groups.is_empty()
        && (numeric_groups.len() != 1
            || row_fields != numeric_groups
            || !values_only
            || table.data_fields.len() != 2
            || !table.page_fields.is_empty()
            || !table.filters.is_empty()
            || show != "normal"
            || table.data_fields[0].subtotal != "sum"
            || table.data_fields[1].subtotal != "count"
            || table.data_fields[0].field != table.data_fields[1].field
            || table.data_fields[0].field as usize == row_fields[0]
            || table.fields.iter().any(|field| {
                field.sort_measure.is_some() || field.items.iter().any(|item| item.hidden)
            }))
    {
        return Err(bad("This numeric grouping layout is not modelled"));
    }
    let value_sorts: Vec<_> = table
        .fields
        .iter()
        .enumerate()
        .filter_map(|(field, value)| value.sort_measure.map(|measure| (field, measure as usize)))
        .collect();
    let source_columns = table.column_fields.iter().filter(|&&field| field != -2).count();
    if !value_sorts.is_empty()
        && (row_values.is_some()
            || !table.filters.is_empty()
            || show != "normal"
            || value_sorts.iter().any(|&(field, measure)| {
                let on_axis = match row_fields.iter().position(|&row| row == field) {
                    // Inside an outer item the totals of one value field are at hand.
                    Some(level) => level == 0 || table.data_fields.len() == 1,
                    None => table.column_fields.contains(&(field as i32)) && source_columns == 1,
                };
                !on_axis || measure >= table.data_fields.len()
            }))
    {
        return Err(bad("This value sort layout is not modelled"));
    }
    if row_fields
        .iter()
        .filter(|&&field| field < cache.fields.len())
        .any(|&field| {
            (custom_subtotal(field) && !custom)
                || (!rows_only
                    && !crossed_row_values
                    && !truthy(table.fields[field].attributes.get("defaultSubtotal"), true))
        })
        || table
            .fields
            .iter()
            .enumerate()
            .any(|(field, _)| custom_subtotal(field) && !row_fields.contains(&field))
    {
        return Err(bad(
            "These custom subtotals are not modelled in this layout",
        ));
    }
    let retains_missing = table
        .fields
        .iter()
        .any(|field| field.items.iter().any(|item| item.missing));
    if retains_missing
        && (!matches!(
            cache
                .attributes
                .get("missingItemsLimit")
                .map(String::as_str),
            Some("32500" | "0") | None
        ) || row_fields.len() != 1
            || table.column_fields.len() != 1
            || table.column_fields[0] < 0
            || !table.page_fields.is_empty()
            || !table.filters.is_empty()
            || table.data_fields.len() != 1
            || table.data_fields[0].subtotal != "sum"
            || show != "normal"
            || table.fields.iter().any(|field| {
                field.sort_measure.is_some() || field.items.iter().any(|item| item.hidden)
            })
            || table.fields.iter().enumerate().any(|(index, field)| {
                field.items.iter().any(|item| {
                    item.missing
                        && (item.kind != "data"
                            || item.index.is_none()
                            || (index != row && table.column_fields[0] as usize != index))
                })
            }))
    {
        return Err(bad("This retained-item layout is not modelled"));
    }
    let outline_rows = truthy(table.fields[row].attributes.get("outline"), true);
    let tabular_values = row_values.is_some()
        && row_fields.len() == 3
        && rows_only
        && !compact_rows
        && !outline_rows
        && row_values == Some(2);
    if row_values.is_some() && row_fields.len() == 3 && !tabular_values && !crossed_row_values {
        return Err(bad(
            "Values with two row fields are only modelled in tabular form",
        ));
    }
    if multiple_rows
        && ((!compact_rows
            && !tabular_values
            && !rows_only
            && !crossed_row_values
            && !(custom && (values_only || crossed_column_values)))
            || row_fields
                .iter()
                .filter(|&&field| field < cache.fields.len())
                .any(|&field| {
                    truthy(table.fields[field].attributes.get("compact"), true) != compact_rows
                        || ((rows_only || tabular_values || crossed_row_values || custom)
                            && truthy(table.fields[field].attributes.get("outline"), true)
                                != outline_rows)
                }))
    {
        return Err(bad("This multi-field row form is not modelled"));
    }
    let form = if compact_rows {
        Form::Compact
    } else if outline_rows {
        Form::Outline
    } else {
        Form::Tabular
    };
    let raw_subtotal_top = truthy(table.fields[row].attributes.get("subtotalTop"), true);
    let subtotal_top = raw_subtotal_top
        && form != Form::Tabular
        && (!custom || crossed_row_values || crossed_column_values);
    if multiple_rows
        && row_fields
            .iter()
            .filter(|&&field| field < cache.fields.len())
            .any(|&field| {
                truthy(table.fields[field].attributes.get("subtotalTop"), true) != raw_subtotal_top
            })
    {
        return Err(bad(
            "Row fields with different subtotal positions are not modelled",
        ));
    }
    let mut subtotal_on: Vec<_> = row_fields
        .iter()
        .map(|&field| {
            field >= cache.fields.len()
                || truthy(table.fields[field].attributes.get("defaultSubtotal"), true)
        })
        .collect();
    if rows_only
        && row_values.is_none()
        && row_fields.len() == 2
        && subtotal_on.iter().any(|on| !on)
        && !(form == Form::Outline && !subtotal_on[0] && subtotal_on[1])
    {
        return Err(bad(
            "Row fields without a subtotal remain unmeasured in this layout",
        ));
    }
    if let Some(level) = row_values {
        if crossed_row_values {
            subtotal_on[level] = false;
        }
        if level > 0 {
            // Excel keeps the subtotal of the field above Values when more row fields follow Values (ww10 axis).
            let keeps =
                crossed_row_values && level + 1 < row_fields.len() && level - 1 != custom_level;
            if !keeps {
                subtotal_on[level - 1] = false;
            }
        } else {
            subtotal_on[0] = false;
        }
    }
    let fill_down = truthy(table.fields[row].attributes.get("fillDownLabels"), false);
    let blank_after: Vec<_> = row_fields
        .iter()
        .map(|&field| {
            field < cache.fields.len()
                && truthy(table.fields[field].attributes.get("insertBlankRow"), false)
        })
        .collect();
    if (row_values.is_some() && blank_after.iter().any(|&blank| blank))
        || (!multiple_rows && blank_after[0])
        || (1..row_fields.len().saturating_sub(1)).any(|i| blank_after[i])
    {
        return Err(bad("Blank rows at this field depth are not modelled"));
    }
    let measure = table.data_fields.first().map(|data| data.field as usize);
    let value_captions: Vec<String> = table
        .data_fields
        .iter()
        .map(|data| {
            data.name
                .clone()
                .unwrap_or_else(|| cache.fields[data.field as usize].name.clone())
        })
        .collect();
    let row_levels = row_fields
        .iter()
        .map(|&field| {
            if field == ROOT {
                Ok(vec![Group {
                    key: PivotItem::Missing,
                    shared: 0,
                    first: 0,
                    total: Total::default(),
                    old: 0,
                    hidden: false,
                    caption: None,
                    text: None,
                    format: None,
                }])
            } else if field == usize::MAX {
                Ok(table
                    .data_fields
                    .iter()
                    .enumerate()
                    .map(|(i, data)| Group {
                        key: PivotItem::Text(
                            data.name
                                .clone()
                                .unwrap_or_else(|| cache.fields[data.field as usize].name.clone()),
                        ),
                        shared: i as u32,
                        first: i,
                        total: Total::default(),
                        old: i,
                        hidden: false,
                        caption: None,
                        text: None,
                        format: None,
                    })
                    .collect())
            } else {
                field_groups(table, cache, snapshot, field, measure)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let rows = &row_levels[0];
    let row_positions: Vec<_> = row_levels
        .iter()
        .enumerate()
        .map(|(level, groups)| {
            let field = row_fields[level];
            positions(
                groups,
                field < table.fields.len() && table.fields[field].sort_measure.is_some(),
            )
        })
        .collect();
    let is_collapsed = |field: usize, shared: u32| item_collapsed(&table.fields[field], shared);
    // The innermost field has nothing under it to hide.
    let collapsed: Vec<Vec<bool>> = row_levels
        .iter()
        .enumerate()
        .map(|(level, groups)| {
            let field = row_fields[level];
            let inner = level + 1 < row_fields.len() && field < table.fields.len();
            groups.iter().map(|group| inner && is_collapsed(field, group.shared)).collect()
        })
        .collect();
    if collapsed.iter().zip(&subtotal_on).zip(&blank_after).any(|((groups, &subtotal), &blank)| {
        groups.contains(&true) && (!subtotal || blank)
    }) || (collapsed.iter().flatten().any(|&collapsed| collapsed)
        && (form != Form::Compact || !subtotal_top || custom || row_values.is_some()))
    {
        return Err(bad("Collapsed items are only modelled in compact rows with their subtotals on top"));
    }
    let collapsed_columns = table.column_fields.iter().rev().skip(1).any(|&field| {
        usize::try_from(field).is_ok_and(|field| {
            table.fields.get(field).is_some_and(|field| {
                field.items.iter().any(|item| item.collapsed && item.kind == "data")
            })
        })
    });
    if collapsed_columns && (value_level > 0 || row_values.is_some() || show != "normal" || custom) {
        return Err(bad("Collapsed column items are only modelled with one plain value"));
    }
    let mut levels = Vec::new();
    let mut fields = row_fields.clone();
    for &field in &table.column_fields {
        if field == -2 {
            levels.push(ColumnLevel {
                field: None,
                groups: Vec::new(),
                positions: Vec::new(),
                collapsed: Vec::new(),
            });
        } else {
            let field = usize::try_from(field).map_err(|_| bad("Invalid column field"))?;
            if field >= cache.fields.len() || fields.contains(&field) {
                return Err(bad("Invalid or repeated column field"));
            }
            fields.push(field);
            if custom_subtotal(field)
                || !truthy(table.fields[field].attributes.get("defaultSubtotal"), true)
            {
                return Err(bad(
                    "Column fields without automatic subtotals are not modelled",
                ));
            }
            let groups = field_groups(table, cache, snapshot, field, measure)?;
            let positions = positions(&groups, table.fields[field].sort_measure.is_some());
            // The innermost field has nothing under it to hide.
            let inner = levels.len() + 1 < table.column_fields.len();
            let collapsed = groups.iter().map(|group| inner && is_collapsed(field, group.shared)).collect();
            levels.push(ColumnLevel {
                field: Some(field),
                groups,
                positions,
                collapsed,
            });
        }
    }
    if levels.len() > 64 {
        return Err(bad("More than 64 column levels are not modelled"));
    }
    if !retains_missing
        && fields
            .iter()
            .filter_map(|&field| cache.fields.get(field))
            .any(|field| !field.unused_items.is_empty())
    {
        return Err(bad(
            "Unused axis items without retained field markers are not modelled",
        ));
    }
    if retains_missing {
        for (field, groups) in std::iter::once((row, row_levels[0].as_slice())).chain(
            levels
                .iter()
                .filter_map(|level| level.field.map(|field| (field, level.groups.as_slice()))),
        ) {
            let present: BTreeSet<_> = groups.iter().map(|group| group.shared).collect();
            let mut absent = false;
            for item in table.fields[field]
                .items
                .iter()
                .filter(|item| item.kind == "data")
            {
                let index = item
                    .index
                    .ok_or_else(|| bad("A retained item has no cache index"))?;
                if present.contains(&index) {
                    if absent {
                        return Err(bad("Retained items before present items are not modelled"));
                    }
                } else {
                    if !cache.fields[field].unused_items.contains(&index) {
                        return Err(bad("A retained item has no unused cache marker"));
                    }
                    absent = true;
                }
            }
        }
    }
    let sorted = |groups: &[Group]| {
        let mut indexes: Vec<usize> = (0..groups.len()).collect();
        indexes
            .sort_by(|&a, &b| compare(&groups[a].key, &groups[b].key).unwrap_or(Ordering::Equal));
        indexes
    };
    let row_sorted: Vec<_> = row_levels.iter().map(|groups| sorted(groups)).collect();
    let level_sorted: Vec<_> = levels.iter().map(|level| sorted(&level.groups)).collect();
    let find = |groups: &[Group], sorted: &[usize], key: &PivotItem| {
        sorted
            .binary_search_by(|&i| compare(&groups[i].key, key).unwrap_or(Ordering::Equal))
            .map(|at| sorted[at])
            .map_err(|_| bad("A source label is missing from its field"))
    };
    let mut paths = BTreeSet::new();
    let mut label_rows = BTreeSet::new();
    let mut totals = BTreeMap::<(usize, Vec<usize>, usize), Total>::new();
    let mut field_totals = BTreeMap::<(usize, Vec<usize>, usize), Total>::new();
    let mut row_ids = BTreeMap::<Vec<usize>, usize>::new();
    let mut row_totals: Vec<BTreeMap<Vec<usize>, Total>> =
        (0..row_fields.len()).map(|_| BTreeMap::new()).collect();
    let source_row_levels: Vec<usize> = row_fields
        .iter()
        .enumerate()
        .filter(|&(_, &field)| field != usize::MAX && field != ROOT)
        .map(|(level, _)| level)
        .collect();
    let source_col_levels: Vec<usize> = levels
        .iter()
        .enumerate()
        .filter(|&(_, level)| level.field.is_some())
        .map(|(depth, _)| depth)
        .collect();
    // With one source field on each axis, these aggregations visit the intersections
    // in display order. The grand total combines the rounded row accumulators.
    let ordered_axes = if source_row_levels.len() == 1 && source_col_levels.len() == 1 {
        Some((source_row_levels[0], source_col_levels[0]))
    } else {
        None
    };
    let ordered_column = ordered_axes.map(|(_, col_depth)| col_depth);
    let ordered_measure = |measure: usize| {
        ordered_axes.is_some()
            && matches!(
                table.data_fields[measure].subtotal.as_str(),
                "product" | "stdDev" | "stdDevp" | "var" | "varp"
            )
    };
    let mut ordered_records =
        BTreeMap::<(usize, usize, usize), (Vec<usize>, Vec<&PivotItem>)>::new();
    let mut subtotal_records = BTreeMap::<Vec<usize>, Vec<&PivotItem>>::new();
    for record in &snapshot.records {
        if !page_allows(table, cache, record)? {
            continue;
        }
        let mut row_path = Vec::with_capacity(row_fields.len());
        for (level, &field) in row_fields.iter().enumerate() {
            row_path.push(if field == usize::MAX || field == ROOT {
                0
            } else {
                find(
                    &row_levels[level],
                    &row_sorted[level],
                    super::records::axis_value(cache, record, field)?.0,
                )?
            });
        }
        if row_path
            .iter()
            .enumerate()
            .any(|(level, &i)| row_levels[level][i].hidden)
        {
            continue;
        }
        let mut indexes = Vec::with_capacity(levels.len());
        let mut hidden = false;
        for (depth, level) in levels.iter().enumerate() {
            if let Some(field) = level.field {
                let index = find(
                    &level.groups,
                    &level_sorted[depth],
                    super::records::axis_value(cache, record, field)?.0,
                )?;
                hidden |= level.groups[index].hidden;
                indexes.push(index);
            } else {
                indexes.push(0);
            }
        }
        if hidden {
            continue;
        }
        if measure.is_none() {
            label_rows.insert(row_path[0]);
            paths.insert(indexes);
            if paths.len() > 16_384 {
                return Err(bad("The pivot has too many column combinations"));
            }
            continue;
        }
        for (m, data) in table.data_fields.iter().enumerate() {
            if let Some(i) = row_values {
                row_path[i] = m;
            }
            if let Some(i) = levels.iter().position(|level| level.field.is_none()) {
                indexes[i] = m;
            }
            paths.insert(indexes.clone());
            if paths.len() > 16_384 {
                return Err(bad("The pivot has too many column combinations"));
            }
            let value = resolve(cache, record, data.field as usize)?;
            if product_subtotals {
                subtotal_records
                    .entry(row_path.clone())
                    .or_default()
                    .push(value);
            }
            let mut row_keys = Vec::with_capacity(row_path.len());
            if multiple_rows {
                for (depth, totals) in row_totals.iter_mut().enumerate() {
                    let path = row_path[..=depth].to_vec();
                    // Above Values, the node is a label only; its total is not displayed.
                    if row_values.is_none_or(|index| depth >= index) || m == 0 {
                        totals.entry(path.clone()).or_default().push(value)?;
                    }
                    let next = row_ids.len();
                    row_keys.push(*row_ids.entry(path).or_insert(next));
                }
            } else {
                row_keys.push(row_path[0]);
            }
            if let Some((row_level, col_depth)) = ordered_axes.filter(|_| ordered_measure(m)) {
                ordered_records
                    .entry((m, row_path[row_level], indexes[col_depth]))
                    .or_insert_with(|| (row_keys.clone(), Vec::new()))
                    .1
                    .push(value);
            }
            for depth in 0..=indexes.len() {
                let path = indexes[..depth].to_vec();
                for &key in &row_keys {
                    totals
                        .entry((key, path.clone(), m))
                        .or_default()
                        .push(value)?;
                }
                totals
                    .entry((usize::MAX, path.clone(), m))
                    .or_default()
                    .push(value)?;
                if calculated_fields && (m == 0 || depth > 0) {
                    for field in 0..source_count {
                        let source = resolve(cache, record, field)?;
                        for key in row_keys.iter().copied().chain(std::iter::once(usize::MAX)) {
                            field_totals
                                .entry((key, path.clone(), field))
                                .or_default()
                                .push(source)?;
                        }
                    }
                }
            }
        }
        if row_ids.len() > 1_000_000 || totals.len() > 1_000_000 || field_totals.len() > 1_000_000 {
            return Err(bad("The pivot has too many row and column combinations"));
        }
    }
    if let Some((_, depth)) = ordered_axes {
        // Replay individual factors in source order inside each intersection.
        let mut ordered = BTreeMap::<_, Total>::new();
        let mut row_accumulators = BTreeMap::<(usize, usize), (Vec<usize>, Total)>::new();
        for ((measure, source_row, column), (keys, records)) in ordered_records {
            let mut column_path = vec![measure; levels.len()];
            column_path[depth] = column;
            let column_total = (usize::MAX, column_path.clone(), measure);
            let (_, row_total) = row_accumulators
                .entry((measure, source_row))
                .or_insert_with(|| (keys.clone(), Total::default()));
            for value in records {
                row_total.push(value)?;
                ordered
                    .entry(column_total.clone())
                    .or_default()
                    .push(value)?;
            }
            if row_values == Some(0)
                && let Some(&measure_key) = keys.first()
                && let Some(col_acc) = ordered.get(&column_total).cloned()
            {
                ordered.insert((measure_key, column_path, measure), col_acc);
            }
        }
        for ((measure, _), (keys, total)) in row_accumulators {
            ordered
                .entry((usize::MAX, Vec::new(), measure))
                .or_default()
                .merge_ordered_row(&total);
            let leaf_key = *keys.last().expect("row key");
            ordered.insert((leaf_key, Vec::new(), measure), total.clone());
            if row_values == Some(1)
                && let Some(&parent_key) = keys.first()
            {
                ordered.insert((parent_key, Vec::new(), measure), total);
            }
        }
        if row_values == Some(0) {
            for measure in 0..table.data_fields.len() {
                if let Some(&measure_key) = row_ids.get(&vec![measure])
                    && let Some(grand) = ordered.get(&(usize::MAX, Vec::new(), measure)).cloned()
                {
                    ordered.insert((measure_key, Vec::new(), measure), grand);
                }
            }
        }
        totals.extend(ordered);
    }
    if custom && !crossed_row_values && totals.values().any(|total| total.source_error().is_some())
    {
        return Err(bad("Source errors with custom subtotals are not modelled"));
    }
    if custom
        && !crossed_row_values
        && row_totals[0].values().any(|total| {
            custom_subtotals
                .iter()
                .any(|&(_, _, _, kind)| kind != "product" && !total.supports(kind))
        })
    {
        return Err(bad(
            "This numeric input for custom subtotals is not modelled",
        ));
    }
    // The captured Product subtotal visits the children in displayed order,
    // multiplying the individual records within each child in source order.
    let mut subtotal_products = BTreeMap::<usize, Total>::new();
    for (path, records) in subtotal_records {
        let total = subtotal_products.entry(path[0]).or_default();
        for value in records {
            total.push(value)?;
        }
    }
    if subtotal_products
        .values()
        .any(|total| !total.supports("product"))
    {
        return Err(bad(
            "This numeric input for Product subtotals is not modelled",
        ));
    }
    // The direction of each inner row field that is sorted by value, inside the items of the fields before it.
    let inner_sorts: Vec<Option<bool>> = row_fields.iter().enumerate().map(|(level, &field)| {
        let saved = table.fields.get(field).filter(|saved| level > 0 && saved.sort_measure.is_some())?;
        Some(saved.attributes.get("sortType").is_some_and(|sort| sort == "descending"))
    }).collect();
    for (level, _) in inner_sorts.iter().enumerate().filter(|(_, sort)| sort.is_some()) {
        // Its totals are those of the only value field.
        let shown = table.data_fields[0].subtotal.as_str();
        let finite = |total: &Total| matches!(total.result(shown).core_ref(), calc_value::CoreRef::Number(n) if n.is_finite());
        if !row_totals[level].values().all(finite) {
            return Err(bad("Nonnumeric inner value-sort totals are not modelled"));
        }
    }
    if super::records::show_all_rows_mode(table) {
        if totals.is_empty() {
            return Err(bad("No selected source records are not modelled"));
        }
        let combinations = row_levels[1]
            .len()
            .checked_add(1)
            .and_then(|width| row_levels[0].len().checked_mul(width))
            .filter(|&count| count <= 1_000_000)
            .ok_or_else(|| bad("The pivot has too many row combinations"))?;
        if combinations > 0 {
            for outer in 0..row_levels[0].len() {
                let prefix = vec![outer];
                row_totals[0].entry(prefix.clone()).or_default();
                let next = row_ids.len();
                let key = *row_ids.entry(prefix).or_insert(next);
                totals.entry((key, Vec::new(), 0)).or_default();
                for inner in 0..row_levels[1].len() {
                    let path = vec![outer, inner];
                    row_totals[1].entry(path.clone()).or_default();
                    let next = row_ids.len();
                    let key = *row_ids.entry(path).or_insert(next);
                    totals.entry((key, Vec::new(), 0)).or_default();
                }
            }
        }
    }
    let show_all = super::records::show_all_mode(table);
    if show_all {
        if totals.is_empty() {
            return Err(bad("No selected source records are not modelled"));
        }
        for index in 0..levels[0].groups.len() {
            paths.insert(vec![index]);
        }
    }
    if parent_percent {
        let base = table.data_fields[0].attributes["baseField"]
            .parse::<usize>()
            .unwrap();
        let level = usize::from(base == row_fields[1]);
        if row_totals[level].values().any(|total| {
            !matches!(total.result("sum").core_ref(),
            calc_value::CoreRef::Number(n) if n.is_finite() && n != 0.0)
        }) || totals.values().any(|total| total.source_error().is_some())
        {
            return Err(bad(
                "Parent percentages with zero or error totals are not modelled",
            ));
        }
    }
    if row_values.is_some()
        && !crossed_row_values
        && totals.values().any(|total| total.source_error().is_some())
    {
        return Err(bad("Source errors with Values on rows are not modelled"));
    }
    // The ww10 precision reports have one populated intersection per row. Their overflow
    // results cover source fields with an overflowing intersection in every used column.
    let has_any_variance_overflow = totals.iter().any(|((_, _, measure), total)| {
        total.source_error().is_none()
            && total.variance_overflows(&table.data_fields[*measure].subtotal)
    });
    let one_d_variance_allowed = !multiple_rows && (values_only || rows_only);
    let mut variance_overflow_rows = BTreeSet::new();
    let mut variance_overflow_columns = BTreeSet::new();
    let mut variance_column = if has_any_variance_overflow && !one_d_variance_allowed {
        ordered_column.filter(|_| !multiple_rows && show == "normal")
    } else {
        None
    };
    if let Some(depth) = variance_column {
        let mut row_columns = BTreeMap::new();
        for ((row, column, measure), total) in &totals {
            if total.source_error().is_some() {
                variance_column = None;
                break;
            }
            if *row == usize::MAX || column.len() != levels.len() {
                continue;
            }
            if row_columns
                .insert(*row, column[depth])
                .is_some_and(|previous| previous != column[depth])
            {
                variance_column = None;
                break;
            }
            let data = &table.data_fields[*measure];
            if total.variance_overflows(&data.subtotal) {
                variance_overflow_rows.insert((*row, data.field));
                variance_overflow_columns.insert((column[depth], data.field));
            }
        }
    }
    let variance_overflow_fields: BTreeSet<_> = variance_overflow_columns
        .iter()
        .map(|&(_, field)| field)
        .collect();
    if variance_column.is_some()
        && (variance_overflow_fields.is_empty()
            || table.data_fields.iter().any(|data| {
                variance_overflow_fields.contains(&data.field)
                    && !matches!(
                        data.subtotal.as_str(),
                        "sum"
                            | "average"
                            | "var"
                            | "varp"
                            | "stdDev"
                            | "stdDevp"
                            | "count"
                            | "countNums"
                    )
            }))
    {
        variance_column = None;
    }
    if variance_column.is_none() {
        variance_overflow_rows.clear();
        variance_overflow_columns.clear();
        if has_any_variance_overflow && !one_d_variance_allowed {
            return Err(bad(
                "Variance overflow in this layout needs Excel measurements",
            ));
        }
    }
    if let Some(depth) = variance_column
        && totals.keys().any(|(row, column, measure)| {
            let field = table.data_fields[*measure].field;
            *row == usize::MAX
                && column.len() == levels.len()
                && variance_overflow_fields.contains(&field)
                && !variance_overflow_columns.contains(&(column[depth], field))
        })
    {
        return Err(bad(
            "Variance overflow in only some columns needs Excel measurements",
        ));
    }
    let variance_overflow = |row, column: &[usize], field| {
        if variance_column.is_none() {
            return false;
        }
        if row == usize::MAX {
            if column.is_empty() {
                variance_overflow_fields.contains(&field)
            } else {
                variance_column
                    .and_then(|depth| column.get(depth))
                    .is_some_and(|&index| variance_overflow_columns.contains(&(index, field)))
            }
        } else {
            column.is_empty() && variance_overflow_rows.contains(&(row, field))
        }
    };
    let unmeasured_grouped_product_axes =
        source_row_levels.len() > 1 || !source_col_levels.is_empty();
    if totals.iter().any(|((row, column, measure), total)| {
        let data = &table.data_fields[*measure];
        let kind = data.subtotal.as_str();
        if variance_column.is_some()
            && matches!(kind, "var" | "varp" | "stdDev" | "stdDevp")
        {
            !variance_overflow(*row, column, data.field)
                && !total.supports_variance(kind, variance_overflow_fields.contains(&data.field))
        } else if ordered_measure(*measure) {
            !total.supports_ordered(kind)
        } else {
            !total.supports(kind)
                || (unmeasured_grouped_product_axes && !total.supports_grouped_product(kind))
        }
    }) {
        return Err(bad(
            "This numeric input for the value function is not modelled",
        ));
    }
    let mut columns = Vec::new();
    if rows_only {
        columns.push(ColumnEntry {
            path: Vec::new(),
            measure: 0,
            kind: "data",
        });
    } else {
        walk_axis(
            &mut ColumnWalk {
                paths: &paths,
                levels: &levels,
                measures: if row_values.is_some() || measure.is_none() {
                    1
                } else {
                    table.data_fields.len()
                },
                output: &mut columns,
            },
            &mut Vec::new(),
        )?;
    }
    // The file names each setting for the axis its line stands on: `rowGrandTotals` is the row at the bottom, which Excel's
    // menu calls the grand totals for columns (tests/fixtures/pivot/forms, dc-2y7n7).
    let row_grand = !root_only && truthy(table.attributes.get("rowGrandTotals"), true);
    if !values_only && !rows_only && truthy(table.attributes.get("colGrandTotals"), true) {
        let column_measures = if row_values.is_some() || measure.is_none() {
            1
        } else {
            table.data_fields.len()
        };
        for measure in 0..column_measures {
            columns.push(ColumnEntry {
                path: Vec::new(),
                measure,
                kind: "grand",
            });
        }
    }
    let first = table.area.first();
    let header = if classic_rows_only {
        2
    } else if values_only || rows_only {
        1
    } else {
        levels.len() as u32 + 1
    };
    // Source fields on the columns and no row field: a label column holds the value's caption on the one row.
    let column_root = root_only && !values_only;
    let label_width = if column_root {
        1
    } else if root_only {
        0
    } else if ((rows_only || (custom && values_only)) && form != Form::Compact)
        || tabular_values
        || crossed_row_values
        || crossed_column_values
    {
        row_fields.len() as u32
    } else {
        1
    };
    let mut cells = BTreeMap::<(u32, u32), CalcValue>::new();
    let mut label_formats = BTreeMap::new();
    let caption = |m: usize| {
        table.data_fields[m].name.clone().unwrap_or_else(|| {
            cache.fields[table.data_fields[m].field as usize]
                .name
                .clone()
        })
    };
    let compact = truthy(table.attributes.get("compact"), true);
    let row_caption = if compact {
        table
            .attributes
            .get("rowHeaderCaption")
            .map(String::as_str)
            .unwrap_or("Row Labels")
    } else {
        super::render::field_name(table, cache, row)
    };
    let grand_caption = table
        .attributes
        .get("grandTotalCaption")
        .map(String::as_str)
        .unwrap_or("Grand Total");
    if rows_only || crossed_row_values || crossed_column_values {
        let row_header = if classic_rows_only || crossed_row_values || crossed_column_values {
            header - 1
        } else {
            0
        };
        if form == Form::Compact {
            cells.insert(
                (u32::from(classic_rows_only), 0),
                plain_text(
                    table
                        .attributes
                        .get("rowHeaderCaption")
                        .map(String::as_str)
                        .unwrap_or("Row Labels"),
                ),
            );
        } else {
            for (level, &field) in row_fields.iter().enumerate() {
                let label = if field == usize::MAX {
                    table
                        .attributes
                        .get("dataCaption")
                        .map(String::as_str)
                        .unwrap_or("Values")
                } else {
                    super::render::field_name(table, cache, field)
                };
                cells.insert((row_header, level as u32), plain_text(label));
            }
        }
        if classic_rows_only {
            // ECMA-376 Classic layout places the measure above the row field labels.
            cells.insert((0, 0), plain_text(&caption(0)));
            cells.insert((row_header, label_width), plain_text("Total"));
        } else if row_values.is_none() {
            cells.insert((0, label_width), plain_text(&caption(0)));
        }
    }
    if values_only {
        if root_only { /* The axis root has no row label. */
        } else if custom && form != Form::Compact {
            for (level, &field) in row_fields.iter().enumerate() {
                cells.insert((0, level as u32), plain_text(super::render::field_name(table, cache, field)));
            }
        } else {
            cells.insert((0, 0), plain_text(row_caption));
        }
    } else if !rows_only {
        if table.data_fields.len() == 1 && !column_root {
            cells.insert((0, 0), plain_text(&caption(0)));
        }
        let column_caption = table
            .attributes
            .get("colHeaderCaption")
            .map(String::as_str)
            .unwrap_or_else(|| {
                if compact {
                    "Column Labels"
                } else {
                    let field = levels
                        .iter()
                        .find_map(|level| level.field)
                        .expect("column axis has a source field");
                    super::render::field_name(table, cache, field)
                }
            });
        cells.insert((0, label_width), plain_text(column_caption));
        if !compact && levels.len() > 1 {
            // Without compact form every column level names itself on the first header row.
            for (depth, level) in levels.iter().enumerate() {
                let name = level.field.map_or_else(
                    || {
                        table
                            .attributes
                            .get("dataCaption")
                            .map(String::as_str)
                            .unwrap_or("Values")
                    },
                    |field| super::render::field_name(table, cache, field),
                );
                cells.insert((0, label_width + depth as u32), plain_text(name));
            }
        }
        if !column_root && !crossed_row_values && !crossed_column_values {
            cells.insert((header - 1, 0), plain_text(row_caption));
        }
    }
    let mut col_items = Vec::new();
    if rows_only {
        col_items.push(axis_item("data", 0, Vec::new()));
    }
    let mut previous = Vec::new();
    for (i, entry) in columns.iter().enumerate() {
        if rows_only {
            continue;
        }
        let column = i as u32 + label_width;
        let repeat = if entry.kind == "data" {
            previous
                .iter()
                .zip(&entry.path)
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            0
        };
        if values_only {
            cells.insert((0, column), plain_text(&caption(entry.measure)));
        } else if entry.kind == "grand" {
            let label = if table.data_fields.len() <= 1 || row_values.is_some() {
                grand_caption.to_owned()
            } else {
                format!("Total {}", caption(entry.measure))
            };
            cells.insert((1, column), plain_text(&label));
        } else if entry.kind == "default" {
            let depth = entry.path.len() - 1;
            let level = &levels[depth];
            // A subtotal above the Values level is drawn once per measure and carries its caption.
            let suffix = if levels
                .iter()
                .position(|l| l.field.is_none())
                .is_some_and(|v| v > depth)
            {
                caption(entry.measure)
            } else {
                "Total".to_owned()
            };
            cells.insert(
                (1 + depth as u32, column),
                plain_text(&format!(
                    "{} {suffix}",
                    label_text(&level.groups[entry.path[depth]])?
                )),
            );
        } else {
            for depth in repeat..entry.path.len() {
                let level = &levels[depth];
                let at = (1 + depth as u32, column);
                match level.field {
                    Some(_) => put_label(&mut cells, &mut label_formats, at, &level.groups[entry.path[depth]])?,
                    None => {
                        cells.insert(at, plain_text(&caption(entry.path[depth])));
                    }
                }
            }
        }
        let indexes = if entry.kind == "grand" {
            vec![0]
        } else {
            entry
                .path
                .iter()
                .enumerate()
                .skip(repeat)
                .map(|(depth, &g)| {
                    levels[depth]
                        .field
                        .map_or(g as u32, |_| levels[depth].positions[g].unwrap())
                })
                .collect()
        };
        col_items.push(PivotAxisItem {
            kind: entry.kind.into(),
            repeat: repeat as u32,
            data_index: entry.measure as u32,
            indexes,
        });
        previous = match entry.kind {
            "data" => entry.path.clone(),
            // A subtotal of one level leaves the labels above it standing.
            "default" => entry.path[..entry.path.len() - 1].to_vec(),
            _ => Vec::new(),
        };
    }
    // baseItem names a position in the pivot field's saved item list, or the reserved
    // previous/next item identities. Restrict this calculation to the measured two-axis case.
    let relative_base = if relative {
        let attrs = &table.data_fields[0].attributes;
        let base = attrs
            .get("baseField")
            .and_then(|v| v.parse::<usize>().ok())
            .ok_or_else(|| bad("Missing value calculation base field"))?;
        let item = attrs
            .get("baseItem")
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or_else(|| bad("Missing value calculation base item"))?;
        if item == 1_048_829 && matches!(show, "percent" | "percentDiff") {
            return Err(bad("Percentage of the next item is not modelled"));
        }
        let is_row = base == row;
        if !is_row && levels[0].field != Some(base) {
            return Err(bad("Unsupported value calculation base field"));
        }
        if !is_row && matches!(show, "rankAscending" | "rankDescending") {
            return Err(bad("Column-based ranks are not modelled"));
        }
        let groups = if is_row { &rows } else { &levels[0].groups };
        if matches!(show, "runTotal" | "percentRunTotal") && table.data_fields[0].subtotal != "sum"
        {
            return Err(bad(
                "Running totals for this value function are not modelled",
            ));
        }
        let base_index = match item {
            _ if matches!(
                show,
                "runTotal" | "percentRunTotal" | "rankAscending" | "rankDescending"
            ) =>
            {
                None
            }
            1_048_828 | 1_048_829 => None,
            _ => {
                let shared = table.fields[base]
                    .items
                    .get(item as usize)
                    .and_then(|item| item.index)
                    .ok_or_else(|| bad("Invalid value calculation base item"))?;
                Some(
                    groups
                        .iter()
                        .position(|group| group.shared == shared && !group.hidden)
                        .ok_or_else(|| bad("Hidden or missing value calculation base item"))?,
                )
            }
        };
        if totals.values().any(|total| {
            matches!(
                total.result(&table.data_fields[0].subtotal).core_ref(),
                calc_value::CoreRef::Error(_)
            )
        }) {
            return Err(bad("Value calculation with errors is not modelled"));
        }
        if matches!(show, "percent" | "percentDiff")
            && totals.values().any(|total| {
                matches!(
                    total.result(&table.data_fields[0].subtotal).core_ref(),
                    calc_value::CoreRef::Number(0.0)
                )
            })
        {
            return Err(bad(
                "Relative percentages with zero totals are not modelled",
            ));
        }
        Some((is_row, item, base_index))
    } else {
        None
    };
    let visible_rows: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(i, group)| !group.hidden && totals.contains_key(&(*i, Vec::new(), 0)))
        .map(|(i, _)| i)
        .collect();
    let visible_columns: Vec<_> = levels
        .first()
        .into_iter()
        .flat_map(|level| level.groups.iter().enumerate())
        .filter(|(i, group)| !group.hidden && totals.contains_key(&(usize::MAX, vec![*i], 0)))
        .map(|(i, _)| i)
        .collect();
    let row_order: BTreeMap<_, _> = visible_rows
        .iter()
        .enumerate()
        .map(|(n, &i)| (i, n))
        .collect();
    let column_order: BTreeMap<_, _> = visible_columns
        .iter()
        .enumerate()
        .map(|(n, &i)| (i, n))
        .collect();
    let mut calculated = BTreeMap::<(usize, Vec<usize>, usize), CalcValue>::new();
    if calculated_fields {
        let results = visible_rows
            .len()
            .checked_add(1)
            .and_then(|rows| rows.checked_mul(columns.len()))
            .filter(|&count| count <= 1_000)
            .ok_or_else(|| bad("The calculated pivot has too many output cells"))?;
        if results == 0 {
            return Err(bad("The calculated pivot has no output cells"));
        }
        if field_totals
            .values()
            .any(|total| total.source_error().is_some() || !total.supports_calculated_inputs())
        {
            return Err(bad("These calculated-field source values are not modelled"));
        }
        let mut formulas = BTreeMap::new();
        for row in visible_rows
            .iter()
            .copied()
            .chain(std::iter::once(usize::MAX))
        {
            for entry in &columns {
                let data = &table.data_fields[entry.measure];
                if data.field as usize >= source_count {
                    let formula = match formulas.entry(data.field) {
                        std::collections::btree_map::Entry::Occupied(held) => held.into_mut(),
                        std::collections::btree_map::Entry::Vacant(free) => {
                            free.insert(super::formula::FieldFormula::of(cache, data.field as usize, table.area.first())?)
                        }
                    };
                    let values = formula.reads.iter()
                        .map(|&field| {
                            let value = field_totals
                                .get(&(row, entry.path.clone(), field))
                                .map(|total| total.result("sum"))
                                .unwrap_or_else(CalcValue::empty);
                            if matches!(value.core_ref(), calc_value::CoreRef::Empty) {
                                CalcValue::number(0.0)
                            } else {
                                value
                            }
                        })
                        .collect::<Vec<_>>();
                    let value = formula.value(cache, &values, &snapshot.numeric)?;
                    calculated.insert((row, entry.path.clone(), entry.measure), value);
                }
            }
        }
    }
    if let Some(item) = calculated_item {
        if rows
            .len()
            .checked_mul(columns.len())
            .is_none_or(|count| count > 1_000)
            || totals
                .values()
                .any(|total| total.source_error().is_some() || !total.supports_calculated_inputs())
        {
            return Err(bad("This calculated-item input is not modelled"));
        }
        if table.fields[row]
            .items
            .iter()
            .filter(|field_item| field_item.kind == "data" && !field_item.calculated)
            .any(|field_item| {
                field_item
                    .index
                    .is_none_or(|index| !rows.iter().any(|group| group.shared == index))
            })
        {
            return Err(bad(
                "A removed calculated-item source member is not modelled",
            ));
        }
        let calculated_row = rows
            .iter()
            .position(|group| group.shared == item.item)
            .ok_or_else(|| bad("The calculated item is absent from its axis"))?;
        let exact = |value: &CalcValue| match value.core_ref() {
            calc_value::CoreRef::Number(n)
                if n.is_finite()
                    && (n * 8.0).fract() == 0.0
                    && n.abs() * 8.0 <= 9_007_199_254_740_992.0 =>
            {
                Some(n)
            }
            calc_value::CoreRef::Empty => Some(0.0),
            _ => None,
        };
        for entry in &columns {
            let values = cache.fields[row]
                .items
                .iter()
                .enumerate()
                .map(|(shared, _)| {
                    let value = rows
                        .iter()
                        .position(|group| group.shared as usize == shared)
                        .and_then(|index| totals.get(&(index, entry.path.clone(), entry.measure)))
                        .map(|total| total.result("sum"))
                        .unwrap_or_else(CalcValue::empty);
                    exact(&value)
                        .map(CalcValue::number)
                        .ok_or_else(|| bad("This calculated-item numeric input is not modelled"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let value = super::formula::evaluate_item(
                cache,
                item,
                &values,
                table.area.first(),
                &snapshot.numeric,
            )?;
            let number =
                exact(&value).ok_or_else(|| bad("This calculated-item result is not modelled"))?;
            let grand = totals
                .get(&(usize::MAX, entry.path.clone(), entry.measure))
                .map(|total| total.result("sum"))
                .ok_or_else(|| bad("A calculated-item grand total is unavailable"))?;
            let original = exact(&grand)
                .ok_or_else(|| bad("This calculated-item grand total is not modelled"))?;
            let sum = CalcValue::number(original + number);
            if exact(&sum).is_none() {
                return Err(bad("This calculated-item grand total is not modelled"));
            }
            calculated.insert((calculated_row, entry.path.clone(), entry.measure), value);
            calculated.insert((usize::MAX, entry.path.clone(), entry.measure), sum);
        }
    }
    let mut multiple_running = BTreeMap::<usize, CalcValue>::new();
    if multiple_displays {
        let denominator = totals
            .get(&(usize::MAX, Vec::new(), 0))
            .map(|total| total.result("sum"));
        if !denominator.as_ref().is_some_and(|value| {
            matches!(value.core_ref(),
            calc_value::CoreRef::Number(n) if n.is_finite() && n != 0.0)
        }) || totals.values().any(|total| total.source_error().is_some())
        {
            return Err(bad(
                "Multiple displays with zero or error totals are not modelled",
            ));
        }
        let mut sum = 0.0;
        for &row in &visible_rows {
            let value = totals
                .get(&(row, vec![1], 1))
                .map(|total| total.result("sum"));
            match value.as_ref().map(CalcValue::core_ref) {
                Some(calc_value::CoreRef::Number(n)) if n.is_finite() => sum += n,
                _ => return Err(bad("A nonnumeric running total is not modelled")),
            }
            if !sum.is_finite() {
                return Err(bad("A nonfinite running total is not modelled"));
            }
            multiple_running.insert(row, CalcValue::number(sum));
        }
    }
    let mut running = BTreeMap::<(usize, Vec<usize>), CalcValue>::new();
    if let Some((base_is_row, _, _)) =
        relative_base.filter(|_| matches!(show, "runTotal" | "percentRunTotal"))
    {
        let numeric = |row, path: Vec<usize>| {
            totals
                .get(&(row, path, 0))
                .map(|total| total.result("sum"))
                .and_then(|value| match value.core_ref() {
                    calc_value::CoreRef::Number(n) => Some(n),
                    _ => None,
                })
                .unwrap_or(0.0)
        };
        if base_is_row {
            for entry in &columns {
                let mut sum = 0.0;
                for &row in &visible_rows {
                    sum += numeric(row, entry.path.clone());
                    running.insert(
                        (row, entry.path.clone()),
                        if sum.is_finite() {
                            CalcValue::number(sum)
                        } else {
                            CalcValue::error(WorksheetErrorCode::Num)
                        },
                    );
                }
            }
        } else {
            for row in visible_rows
                .iter()
                .copied()
                .chain(std::iter::once(usize::MAX))
            {
                let mut sum = 0.0;
                for &col in &visible_columns {
                    let path = vec![col];
                    sum += numeric(row, path.clone());
                    running.insert(
                        (row, path),
                        if sum.is_finite() {
                            CalcValue::number(sum)
                        } else {
                            CalcValue::error(WorksheetErrorCode::Num)
                        },
                    );
                }
            }
        }
    }
    if matches!(show, "rankAscending" | "rankDescending") {
        for entry in &columns {
            let mut values = Vec::new();
            for &row in &visible_rows {
                if let Some(total) = totals.get(&(row, entry.path.clone(), 0)) {
                    match total.result(&table.data_fields[0].subtotal).core_ref() {
                        calc_value::CoreRef::Number(n) if n.is_finite() => values.push(n),
                        calc_value::CoreRef::Empty => {}
                        _ => return Err(bad("Nonnumeric rank values are not modelled")),
                    }
                }
            }
            values.sort_by(f64::total_cmp);
            if values.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(bad("Tied ranks are not modelled"));
            }
        }
    }
    if show == "percentRunTotal" {
        let (base_is_row, _, _) = relative_base.ok_or_else(|| bad("Missing running-total base"))?;
        let keys: Vec<_> = if base_is_row {
            columns
                .iter()
                .map(|entry| (usize::MAX, entry.path.clone(), 0))
                .collect()
        } else {
            visible_rows
                .iter()
                .copied()
                .chain(std::iter::once(usize::MAX))
                .map(|row| (row, Vec::new(), 0))
                .collect()
        };
        if keys.iter().any(|key| {
            totals.get(key).is_none_or(|total| {
                !matches!(total.result("sum").core_ref(),
            calc_value::CoreRef::Number(n) if n.is_finite() && n != 0.0)
            })
        }) {
            return Err(bad(
                "Running percentages with zero or nonnumeric totals are not modelled",
            ));
        }
    }
    if percent || indexed {
        let valid = |total: &Total| {
            matches!(total.result(&table.data_fields[0].subtotal).core_ref(),
            calc_value::CoreRef::Number(n) if n != 0.0)
        };
        let grand = totals
            .get(&(usize::MAX, Vec::new(), 0))
            .ok_or_else(|| bad("Missing grand total"))?;
        if ((show != "percentOfCol" || columns.iter().any(|entry| entry.kind == "grand"))
            && !valid(grand))
            || ((show == "percentOfCol" || indexed)
                && columns
                    .iter()
                    .filter(|entry| entry.kind != "grand")
                    .any(|entry| {
                        totals
                            .get(&(usize::MAX, entry.path.clone(), 0))
                            .is_none_or(|total| !valid(total))
                    }))
            || ((show == "percentOfRow" || indexed)
                && rows
                    .iter()
                    .enumerate()
                    .filter(|(_, group)| !group.hidden)
                    .any(|(i, _)| {
                        totals
                            .get(&(i, Vec::new(), 0))
                            .is_some_and(|total| !valid(total))
                    }))
            || totals.values().any(|total| {
                matches!(
                    total.result(&table.data_fields[0].subtotal).core_ref(),
                    calc_value::CoreRef::Error(_)
                )
            })
        {
            return Err(bad("Percentage with zero or error totals is not modelled"));
        }
    }
    let displayed = |total: &Total, row: usize, entry: &ColumnEntry| -> CalcValue {
        let data = &table.data_fields[entry.measure];
        if variance_overflow(row, &entry.path, data.field) {
            return CalcValue::error(WorksheetErrorCode::Num);
        }
        if total.is_empty() && variance_column.is_some() {
            return CalcValue::empty();
        }
        let value = total.result(&data.subtotal);
        if ordered_measure(entry.measure)
            && table.data_fields[entry.measure].subtotal == "product"
            && matches!(value.core_ref(), calc_value::CoreRef::Number(0.0))
        {
            return CalcValue::number(0.0);
        }
        if parent_percent {
            return CalcValue::empty();
        }
        if multiple_displays {
            if entry.measure == 1 {
                return multiple_running
                    .get(&row)
                    .cloned()
                    .unwrap_or_else(CalcValue::empty);
            }
            return match (
                value.core_ref(),
                totals[&(usize::MAX, Vec::new(), 0)]
                    .result("sum")
                    .core_ref(),
            ) {
                (calc_value::CoreRef::Number(n), calc_value::CoreRef::Number(d)) => {
                    let ratio = n / d;
                    if ratio.is_finite() {
                        CalcValue::number(ratio)
                    } else {
                        CalcValue::error(WorksheetErrorCode::Num)
                    }
                }
                _ => CalcValue::empty(),
            };
        }
        if let Some((base_is_row, base_item, fixed)) = relative_base {
            if (base_is_row && row == usize::MAX) || (!base_is_row && entry.kind == "grand") {
                return CalcValue::empty();
            }
            if matches!(show, "rankAscending" | "rankDescending") {
                let n = match value.core_ref() {
                    calc_value::CoreRef::Number(n) => n,
                    _ => return CalcValue::empty(),
                };
                let rank = 1 + visible_rows
                    .iter()
                    .filter(|&&other| {
                        totals
                            .get(&(other, entry.path.clone(), 0))
                            .is_some_and(|total| {
                                match total.result(&table.data_fields[0].subtotal).core_ref() {
                                    calc_value::CoreRef::Number(candidate) => {
                                        if show == "rankAscending" {
                                            candidate < n
                                        } else {
                                            candidate > n
                                        }
                                    }
                                    _ => false,
                                }
                            })
                    })
                    .count();
                return CalcValue::number(rank as f64);
            }
            if matches!(show, "runTotal" | "percentRunTotal") {
                let sum = running
                    .get(&(row, entry.path.clone()))
                    .cloned()
                    .unwrap_or_else(CalcValue::empty);
                if show == "runTotal" {
                    return sum;
                }
                let denominator = if base_is_row {
                    (usize::MAX, entry.path.clone(), 0)
                } else {
                    (row, Vec::new(), 0)
                };
                return match (
                    sum.core_ref(),
                    totals[&denominator].result("sum").core_ref(),
                ) {
                    (calc_value::CoreRef::Number(n), calc_value::CoreRef::Number(d)) => {
                        let ratio = n / d;
                        if ratio.is_finite() {
                            CalcValue::number(ratio)
                        } else {
                            CalcValue::error(WorksheetErrorCode::Num)
                        }
                    }
                    _ => CalcValue::empty(),
                };
            }
            let current = if base_is_row { row } else { entry.path[0] };
            let visible = if base_is_row {
                &visible_rows
            } else {
                &visible_columns
            };
            let reference = fixed.or_else(|| {
                let position = *if base_is_row {
                    row_order.get(&current)
                } else {
                    column_order.get(&current)
                }?;
                match base_item {
                    1_048_828 => position.checked_sub(1).map(|i| visible[i]),
                    1_048_829 => visible.get(position + 1).copied(),
                    _ => None,
                }
            });
            let reference = match reference {
                Some(reference) => reference,
                None if show == "percent" && base_item == 1_048_828 => current,
                None => return CalcValue::empty(),
            };
            if matches!(show, "difference" | "percentDiff") && reference == current {
                return CalcValue::empty();
            }
            let key = if base_is_row {
                (reference, entry.path.clone(), 0)
            } else {
                (row, vec![reference], 0)
            };
            let base = totals
                .get(&key)
                .map(|total| total.result(&table.data_fields[0].subtotal));
            let current_number = match value.core_ref() {
                calc_value::CoreRef::Number(n) => Some(n),
                calc_value::CoreRef::Empty => None,
                _ => return CalcValue::empty(),
            };
            let base_number = base.as_ref().and_then(|v| match v.core_ref() {
                calc_value::CoreRef::Number(n) => Some(n),
                _ => None,
            });
            if show != "difference" && (current_number.is_none() || base_number.is_none()) {
                return CalcValue::error(WorksheetErrorCode::Null);
            }
            let n = current_number.unwrap_or(0.0);
            let b = base_number.unwrap_or(0.0);
            let result = match show {
                "difference" => n - b,
                "percent" if b != 0.0 => n / b,
                "percentDiff" if b != 0.0 => (n - b) / b,
                _ => return CalcValue::error(WorksheetErrorCode::Div0),
            };
            return if result.is_finite() {
                CalcValue::number(result)
            } else {
                CalcValue::error(WorksheetErrorCode::Num)
            };
        }
        if indexed {
            let kind = &table.data_fields[0].subtotal;
            let row_value = totals[&(row, Vec::new(), 0)].result(kind);
            let col_value = totals[&(usize::MAX, entry.path.clone(), 0)].result(kind);
            let grand_value = totals[&(usize::MAX, Vec::new(), 0)].result(kind);
            if let (
                calc_value::CoreRef::Number(n),
                calc_value::CoreRef::Number(r),
                calc_value::CoreRef::Number(c),
                calc_value::CoreRef::Number(g),
            ) = (
                value.core_ref(),
                row_value.core_ref(),
                col_value.core_ref(),
                grand_value.core_ref(),
            ) {
                let result = ((n * g) / r) / c;
                return if result.is_finite() {
                    CalcValue::number(result)
                } else {
                    CalcValue::error(WorksheetErrorCode::Num)
                };
            }
            return CalcValue::empty();
        }
        if !percent {
            return value;
        }
        let denominator = match show {
            "percentOfRow" => (row, Vec::new(), 0),
            "percentOfTotal" => (usize::MAX, Vec::new(), 0),
            _ => (usize::MAX, entry.path.clone(), 0),
        };
        match (
            value.core_ref(),
            totals[&denominator]
                .result(&table.data_fields[0].subtotal)
                .core_ref(),
        ) {
            (calc_value::CoreRef::Number(n), calc_value::CoreRef::Number(d)) => {
                let ratio = n / d;
                if ratio.is_finite() {
                    CalcValue::number(ratio)
                } else {
                    CalcValue::error(WorksheetErrorCode::Num)
                }
            }
            (calc_value::CoreRef::Error(e), _) => CalcValue::error(e),
            _ => CalcValue::empty(),
        }
    };
    let empty_total = Total::default();
    let mut axis = Vec::new();
    let mut r = header;
    if multiple_rows {
        let value_sources: Vec<_> = table
            .data_fields
            .iter()
            .map(|data| cache.fields[data.field as usize].name.as_str())
            .collect();
        let value_kinds: Vec<_> = table
            .data_fields
            .iter()
            .map(|data| data.subtotal.as_str())
            .collect();
        let mut walk = Walk {
            levels: &row_levels,
            totals: &row_totals,
            position: &row_positions,
            form,
            subtotal_top,
            subtotal_on: &subtotal_on,
            blank_after: &blank_after,
            collapsed: &collapsed,
            fill_down,
            kind: &table.data_fields[0].subtotal,
            value_column: label_width,
            r: header,
            printed: 0,
            cells: BTreeMap::new(),
            label_formats: BTreeMap::new(),
            axis: Vec::new(),
            row_paths: Vec::new(),
            collect_paths: true,
            custom_subtotals,
            custom_level,
            subtotal_source_names: (crossed_row_values && row_values != Some(0))
                .then_some(value_sources.as_slice()),
            inner_sorts: &inner_sorts,
            values_level: row_values,
            value_captions: &value_captions,
            value_kinds: &value_kinds,
        };
        walk.visit(&mut Vec::new())?;
        label_formats.append(&mut walk.label_formats);
        for ((row, column), value) in walk.cells {
            if column < label_width {
                cells.insert((row, column), value);
            }
        }
        for (output_row, path, subtotal_measure, subtotal_kind) in walk.row_paths {
            let key = row_ids[&path];
            for (col, entry) in columns.iter().enumerate() {
                let measure = subtotal_measure
                    .or_else(|| row_values.and_then(|level| path.get(level)).copied())
                    .unwrap_or(entry.measure);
                if let Some(total) = totals.get(&(key, entry.path.clone(), measure)) {
                    let kind = subtotal_kind.unwrap_or(&table.data_fields[measure].subtotal);
                    if crossed_row_values
                        && subtotal_kind.is_some()
                        && !total.is_empty()
                        && !total.supports(kind)
                    {
                        return Err(bad(
                            "This numeric input for custom subtotals is not modelled",
                        ));
                    }
                    let value = if crossed_row_values && total.is_empty() {
                        CalcValue::empty()
                    } else if parent_percent {
                        let base = table.data_fields[0].attributes["baseField"]
                            .parse::<usize>()
                            .unwrap();
                        let level = usize::from(base == row_fields[1]);
                        if path.len() <= level {
                            CalcValue::empty()
                        } else {
                            let denominator = row_totals[level][&path[..=level]].result("sum");
                            match (total.result("sum").core_ref(), denominator.core_ref()) {
                                (
                                    calc_value::CoreRef::Number(n),
                                    calc_value::CoreRef::Number(d),
                                ) => {
                                    let ratio = n / d;
                                    if ratio.is_finite() {
                                        CalcValue::number(ratio)
                                    } else {
                                        CalcValue::error(WorksheetErrorCode::Num)
                                    }
                                }
                                _ => CalcValue::empty(),
                            }
                        }
                    } else if crossed_row_values
                        && (entry.kind == "grand"
                            || (subtotal_kind.is_none() && path.len() < row_levels.len())
                            || (subtotal_kind.is_some() && total.only_errors()))
                        && let Some(error) = total.source_error()
                    {
                        CalcValue::error(error)
                    } else if subtotal_kind == Some("product") {
                        let product = subtotal_products[&path[0]].result("product");
                        if matches!(product.core_ref(), calc_value::CoreRef::Number(0.0)) {
                            CalcValue::number(0.0)
                        } else {
                            product
                        }
                    } else {
                        total.result(kind)
                    };
                    cells.insert((output_row, col as u32 + label_width), value);
                }
            }
        }
        axis = walk.axis;
        r = walk.r;
    } else {
        for (i, group) in rows.iter().enumerate().filter(|(_, g)| !g.hidden) {
            if !totals.contains_key(&(i, Vec::new(), 0))
                && !show_all
                && !label_rows.contains(&i)
                && calculated_item.is_none_or(|item| group.shared != item.item)
            {
                continue;
            }
            if !root_only {
                put_label(&mut cells, &mut label_formats, (r, 0), group)?;
            } else if column_root {
                cells.insert((r, 0), plain_text(&caption(0)));
            }
            for (col, entry) in columns.iter().enumerate() {
                if let Some(value) = calculated.get(&(i, entry.path.clone(), entry.measure)) {
                    cells.insert((r, col as u32 + label_width), value.clone());
                } else if let Some(total) = totals.get(&(i, entry.path.clone(), entry.measure)) {
                    cells.insert((r, col as u32 + label_width), displayed(total, i, entry));
                } else if relative {
                    cells.insert(
                        (r, col as u32 + label_width),
                        displayed(&empty_total, i, entry),
                    );
                } else if percent || indexed {
                    cells.insert((r, col as u32 + label_width), CalcValue::number(0.));
                }
            }
            axis.push(axis_item(
                "data",
                0,
                if root_only {
                    Vec::new()
                } else {
                    vec![row_positions[0][i].unwrap()]
                },
            ));
            r += 1;
        }
    }
    if row_grand {
        // With several value functions on the same source field, Excel's captured grand row
        // carries the source error from Sum into its Count and Count Numbers cells as well.
        let common_error = if values_only
            && table.data_fields[0].subtotal == "sum"
            && table
                .data_fields
                .iter()
                .all(|d| d.field == table.data_fields[0].field)
        {
            totals.get(&(usize::MAX, Vec::new(), 0)).and_then(|total| {
                match total.result("sum").core_ref() {
                    calc_value::CoreRef::Error(error) => Some(error),
                    _ => None,
                }
            })
        } else {
            None
        };
        let grand_measures = if row_values.is_some() {
            table.data_fields.len()
        } else {
            1
        };
        for measure in 0..grand_measures {
            let label = if row_values.is_some() {
                format!("Total {}", caption(measure))
            } else {
                grand_caption.to_owned()
            };
            cells.insert((r, 0), plain_text(&label));
            for (col, entry) in columns.iter().enumerate() {
                let m = if row_values.is_some() {
                    measure
                } else {
                    entry.measure
                };
                if let Some(value) = calculated.get(&(usize::MAX, entry.path.clone(), m)) {
                    cells.insert((r, col as u32 + label_width), value.clone());
                } else if let Some(total) = totals.get(&(usize::MAX, entry.path.clone(), m)) {
                    let error = common_error.or_else(|| {
                        if crossed_row_values {
                            total.source_error()
                        } else {
                            None
                        }
                    });
                    let value = error.map(CalcValue::error).unwrap_or_else(|| {
                        if crossed_row_values && total.is_empty() {
                            CalcValue::empty()
                        } else if row_values.is_some() {
                            total.result(&table.data_fields[m].subtotal)
                        } else {
                            displayed(total, usize::MAX, entry)
                        }
                    });
                    cells.insert((r, col as u32 + label_width), value);
                }
            }
            let mut item = axis_item("grand", 0, vec![0]);
            item.data_index = measure as u32;
            axis.push(item);
            r += 1;
        }
    }
    if u64::from(r) * (columns.len() as u64 + u64::from(label_width)) > 1_000_000 {
        return Err(bad("The pivot output exceeds one million cells"));
    }
    let last = CellKey::new(
        first.sheet(),
        first
            .row()
            .checked_add(r - 1)
            .ok_or_else(|| bad("Pivot output exceeds worksheet"))?,
        first
            .column()
            .checked_add(
                label_width
                    .checked_add(columns.len() as u32)
                    .and_then(|width| width.checked_sub(1))
                    .ok_or_else(|| bad("Pivot output exceeds worksheet"))?,
            )
            .ok_or_else(|| bad("Pivot output exceeds worksheet"))?,
    )
    .map_err(|_| bad("Pivot output exceeds worksheet"))?;
    let mut next = table.clone();
    next.area = GridArea::new(first, last).map_err(|_| bad("Invalid pivot output area"))?;
    next.collapsed = false;
    next.location.insert(
        "firstHeaderRow".into(),
        if classic_rows_only {
            "2"
        } else if values_only {
            "0"
        } else {
            "1"
        }
        .into(),
    );
    next.location
        .insert("firstDataRow".into(), header.to_string());
    next.location
        .insert("firstDataCol".into(), label_width.to_string());
    for (level, &field) in row_fields.iter().enumerate() {
        if field < cache.fields.len() {
            let add_default = if crossed_row_values {
                truthy(table.fields[field].attributes.get("defaultSubtotal"), true)
            } else if row_values.is_some() || !rows_only {
                true
            } else if row_fields.len() == 1 {
                row_grand
            } else {
                subtotal_on[level]
            };
            next.fields[field].items = field_items(
                table,
                cache,
                field,
                &row_levels[level],
                &row_positions[level],
                retains_missing,
                custom && field == row,
                add_default,
            );
        }
    }
    for level in &levels {
        if let Some(field) = level.field {
            next.fields[field].items = field_items(
                table, cache, field, &level.groups, &level.positions, retains_missing, custom && field == row, true,
            );
        }
    }
    // Excel states the format of every date field, also of one that is not in the table.
    for (field, changed) in next.fields.iter_mut().enumerate() {
        if let Some(format) = super::records::label_format(table, cache, field) {
            changed.attributes.insert("numFmtId".into(), format.to_string());
        }
    }
    next.row_items = axis;
    // A rows-only layout has the one empty column item Excel writes (`<colItems count="1"><i/></colItems>`), also
    // when a layout change took the column fields away (m5 lay-clean-two-rows). A definition saved without the
    // container keeps none.
    if !rows_only || !table.col_items.is_empty() {
        next.col_items = col_items;
    }
    // The measured Sum layout exposes zero in Value2 for empty intersections when
    // a custom missing-value caption is enabled. The caption is display metadata.
    let missing_as_zero = super::render::empty_cell(table, "sum").is_some();
    for row in 0..r {
        for col in 0..(label_width + columns.len() as u32) {
            let value = cells.entry((row, col)).or_insert_with(CalcValue::empty);
            if missing_as_zero
                && row >= header
                && col >= label_width
                && matches!(value.core_ref(), calc_value::CoreRef::Empty)
            {
                *value = CalcValue::number(0.0);
            }
        }
    }
    let cells = cells
        .into_iter()
        .map(|((row, col), value)| {
            (
                CellKey::new(first.sheet(), first.row() + row, first.column() + col)
                    .expect("validated bounds"),
                value,
            )
        })
        .collect();
    let mut number_formats: BTreeMap<_, _> = label_formats
        .into_iter()
        .map(|((row, col), format)| {
            (CellKey::new(first.sheet(), first.row() + row, first.column() + col).expect("validated bounds"), format)
        })
        .filter(|&(at, _)| next.area.contains(at))
        .collect();
    let Some(measure) = measure else {
        return Ok(PivotLayout {
            table: next,
            cells,
            number_formats,
        });
    };
    let mut row_path = Vec::new();
    for (row, item) in next.row_items.iter().enumerate() {
        if item.kind == "blank" {
            continue;
        }
        if row_values.is_some() && item.kind != "grand" {
            let repeat = item.repeat as usize;
            if repeat > row_path.len() {
                return Err(bad("Invalid formatted row path"));
            }
            row_path.truncate(repeat);
            row_path.extend_from_slice(&item.indexes);
            // Parent labels in a Values-on-rows layout do not carry a value field unless an
            // outline top subtotal sits below Values.
            let has_top_subtotal = subtotal_top
                && custom_subtotals.is_empty()
                && !row_path.is_empty()
                && subtotal_on[row_path.len() - 1]
                && row_values.is_some_and(|v| row_path.len() > v);
            if item.kind == "data" && row_path.len() < next.row_fields.len() && !has_top_subtotal {
                continue;
            }
        }
        for (column, entry) in columns.iter().enumerate() {
            let measure = if row_values.is_some() {
                item.data_index as usize
            } else {
                entry.measure
            };
            let data = table
                .data_fields
                .get(measure)
                .ok_or_else(|| bad("Invalid value-field index"))?;
            if let Some(id) = data.attributes.get("numFmtId") {
                let id = id
                    .parse::<u32>()
                    .map_err(|_| bad("Invalid value-field number format"))?;
                let at = CellKey::new(
                    first.sheet(),
                    first.row() + header + row as u32,
                    first.column() + label_width + column as u32,
                )
                .map_err(|_| bad("Invalid formatted cell"))?;
                if next.area.contains(at) {
                    number_formats.insert(at, id);
                }
            }
        }
    }
    page_field_items(table, cache, snapshot, Some(measure), &mut next)?;
    Ok(PivotLayout {
        table: next,
        cells,
        number_formats,
    })
}
