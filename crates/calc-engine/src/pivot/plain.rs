//! The layout of a PivotTable from what every field says for itself: any number of row, column and value fields, Values
//! on either axis, each row field in compact, outline or tabular form, subtotals on top, below or off, blank rows and
//! grand totals. `axis.rs` holds the shapes that were measured one by one with their special values (dc-8wp); this
//! lays out what it leaves (dc-2y7n7).
use super::axis::{
    CUSTOM_SUBTOTALS, CustomSubtotal, axis_item, field_items, plain_text, positions, put_label,
};
use super::*;
use std::collections::BTreeSet;

/// One field of an axis, or Values.
struct Level {
    /// `None` is Values, whose items are the value fields.
    field: Option<usize>,
    groups: Vec<Group>,
    /// The place of each shown item in the field's saved list.
    positions: Vec<Option<u32>>,
    /// The items whose inner fields are not shown.
    collapsed: Vec<bool>,
    subtotal: bool,
    /// The chosen subtotals, which take the place of the automatic one.
    chosen: Vec<CustomSubtotal>,
    /// The subtotal stands on the item's own line, which only outline and compact forms have.
    top: bool,
    outline: bool,
    blank_after: bool,
    /// Items without a record under an outer item show too.
    show_all: bool,
    repeats: bool,
    /// The label column of a row field, or the header row of a column field.
    place: u32,
    sort: Option<ValueSort>,
}

/// The items inside each outer item in the order of a value.
struct ValueSort {
    measure: usize,
    descending: bool,
    /// The line of the other axis whose values decide, as its source items from the outermost; empty for the totals.
    across: Vec<usize>,
}

/// One row or column of the output.
struct Line {
    item: PivotAxisItem,
    /// The levels that show their label, with their groups.
    labels: Vec<(usize, usize)>,
    /// The caption of a total, and its place.
    caption: Option<(u32, String)>,
    /// The source items whose total it shows, and the value field where the axis decides it.
    shows: Option<(Vec<usize>, Option<usize>)>,
    /// The function of a chosen subtotal, in place of the value field's own.
    function: Option<&'static str>,
}

/// The totals by the source items of the rows and of the columns, from the outermost, and by value field.
type Totals = BTreeMap<(Vec<usize>, Vec<usize>, usize), Total>;

/// A value field that shows its totals as a calculation (Show Values As).
struct ShowAs<'a> {
    measure: usize,
    kind: &'a str,
    /// The base field: whether it is on the rows, its depth among the source fields of its axis, and its shown items.
    base: Option<(bool, usize, Vec<usize>)>,
    /// The base field's items inside each outer item, where a sort by a value gives each an order of its own.
    inside: BTreeMap<Vec<usize>, Vec<usize>>,
    item: BaseItem,
    /// The table has fields on the columns.
    crossed: bool,
}
enum BaseItem {
    Previous,
    Next,
    At(usize),
    /// The item is not in the table: with `true` because it was unticked, else because a filter leaves it out or no
    /// record has it any more.
    Absent(bool),
}
impl<'a> ShowAs<'a> {
    fn of(
        table: &PivotTable,
        data: &'a PivotDataField,
        measure: usize,
        rows: &[Level],
        columns: &[Level],
    ) -> Result<Option<Self>, PivotIssue> {
        let bad = |why: &str| refusal(&table.part, why);
        let kind = match (
            data.extended_show.as_deref(),
            data.attributes.get("showDataAs").map(String::as_str),
        ) {
            (Some(_), Some(show)) if show != "normal" => {
                return Err(bad("Conflicting value calculations are not modelled"));
            }
            (Some(show), _) => show,
            (None, None | Some("normal")) => return Ok(None),
            (None, Some(show)) => show,
        };
        let mut show = ShowAs {
            measure,
            kind,
            base: None,
            inside: BTreeMap::new(),
            item: BaseItem::Previous,
            crossed: columns.iter().any(|level| level.field.is_some()),
        };
        match kind {
            "percentOfTotal" | "percentOfRow" | "percentOfCol" | "percentOfParentRow"
            | "percentOfParentCol" | "index" => return Ok(Some(show)),
            "difference"
            | "percent"
            | "percentDiff"
            | "runTotal"
            | "percentOfParent"
            | "percentOfRunningTotal"
            | "rankAscending"
            | "rankDescending" => {}
            _ => return Err(bad("This value calculation is not modelled")),
        }
        let number = |name: &str| {
            data.attributes
                .get(name)
                .and_then(|number| number.parse::<usize>().ok())
                .ok_or_else(|| bad("A value calculation has no base"))
        };
        let field = number("baseField")?;
        let level = [(true, rows), (false, columns)]
            .into_iter()
            .find_map(|(on_rows, levels)| {
                levels
                    .iter()
                    .filter(|level| level.field.is_some())
                    .enumerate()
                    .find(|(_, level)| level.field == Some(field))
                    .map(|(depth, level)| (on_rows, depth, level))
            });
        let (on_rows, depth, level) = level
            .ok_or_else(|| bad("The base field of a value calculation is not in the table"))?;
        if level.sort.is_some() && matches!(kind, "difference" | "percent" | "percentDiff") {
            return Err(bad(
                "A comparison along an inner field sorted by a value is not modelled",
            ));
        }
        let shown: Vec<usize> = (0..level.groups.len())
            .filter(|&group| !level.groups[group].hidden)
            .collect();
        if matches!(kind, "difference" | "percent" | "percentDiff") {
            show.item = match number("baseItem")? {
                1_048_828 => BaseItem::Previous,
                1_048_829 => BaseItem::Next,
                item => {
                    let shared = table.fields[field]
                        .items
                        .get(item)
                        .and_then(|item| item.index);
                    let group = shown
                        .iter()
                        .copied()
                        .find(|&group| Some(level.groups[group].shared) == shared);
                    group.map_or_else(
                        || {
                            BaseItem::Absent(
                                level
                                    .groups
                                    .iter()
                                    .any(|group| group.hidden && Some(group.shared) == shared),
                            )
                        },
                        BaseItem::At,
                    )
                }
            };
        }
        show.base = Some((on_rows, depth, shown));
        Ok(Some(show))
    }

    /// What the cell of the total at `down` and `across` shows; `None` leaves it empty. Measured on 34 PivotTables
    /// of Excel 16.0.20625 (tests/fixtures/pivot/forms, dc-2y7n7).
    fn value(
        &self,
        totals: &Totals,
        kind: &str,
        function: Option<&str>,
        down: &[usize],
        across: &[usize],
    ) -> Result<Option<CalcValue>, &'static str> {
        if function.is_some() && self.kind != "percentOfTotal" {
            return Err(
                "Chosen subtotals are only offered for values shown as such or as % of Grand Total",
            );
        }
        let result = |kind: &str, down: &[usize], across: &[usize]| match totals
            .get(&(down.to_vec(), across.to_vec(), self.measure))?
            .result(kind)
            .core_ref()
        {
            calc_value::CoreRef::Number(number) => Some(number),
            _ => None,
        };
        let error = |kind: &str, down: &[usize], across: &[usize]| match totals
            .get(&(down.to_vec(), across.to_vec(), self.measure))?
            .result(kind)
            .core_ref()
        {
            calc_value::CoreRef::Error(error) => Some(error),
            _ => None,
        };
        let unread = std::cell::Cell::new(false);
        let number = |down: &[usize], across: &[usize]| {
            unread.set(unread.get() || error(kind, down, across).is_some());
            result(kind, down, across)
        };
        let finite = |number: f64| {
            Ok(Some(if number.is_finite() {
                CalcValue::number(number)
            } else {
                CalcValue::error(WorksheetErrorCode::Num)
            }))
        };
        let divided = |part: f64, whole: f64| {
            if whole == 0.0 {
                Ok(Some(CalcValue::error(WorksheetErrorCode::Div0)))
            } else {
                finite(part / whole)
            }
        };
        // A share of a zero total is an error, also where the part itself is missing.
        let share = |part: Option<f64>, whole: Option<f64>| match whole {
            // A filter left no record, or every value is an empty cell (Excel 16.0.20729, every-layout.tsv).
            None => divided(0.0, 0.0),
            Some(whole) if whole != 0.0 && part.is_none() => finite(0.0),
            Some(whole) => divided(part.unwrap_or(0.0), whole),
        };
        // A share of a zero or missing parent stays empty.
        let of_parent = |part: Option<f64>, whole: Option<f64>| match whole {
            None | Some(0.0) => Ok(None),
            Some(whole) => part.map_or_else(|| finite(0.0), |part| finite(part / whole)),
        };
        let above = |path: &[usize]| path[..path.len().saturating_sub(1)].to_vec();
        // The part is what the chosen subtotal gives, the whole what the value field gives.
        let own = result(function.unwrap_or(kind), down, across);
        // An error stays what it is, but has no rank (Excel 16.0.20729, every-layout.tsv).
        let own_error = error(function.unwrap_or(kind), down, across);
        const OVER_ERROR: &str = "A value shown as a calculation over an error is not modelled";
        let shared = match self.kind {
            "percentOfTotal" | "percentOfRow" | "percentOfCol" | "percentOfParentRow"
            | "percentOfParentCol" | "index"
                if own_error.is_some() =>
            {
                return Ok(own_error.map(CalcValue::error));
            }
            "percentOfTotal" => Some(share(own, number(&[], &[]))),
            "percentOfRow" => Some(share(own, number(down, &[]))),
            "percentOfCol" => Some(share(own, number(&[], across))),
            "percentOfParentRow" => Some(of_parent(own, number(&above(down), across))),
            // Without column fields there is no parent (Excel 16.0.20729, every-layout.tsv).
            "percentOfParentCol" if !self.crossed => return Ok(None),
            "percentOfParentCol" => Some(of_parent(own, number(down, &above(across)))),
            "index" => Some(
                match (
                    own,
                    number(&[], &[]),
                    number(down, &[]),
                    number(&[], across),
                ) {
                    (_, Some(_), Some(row), Some(column)) if row == 0.0 || column == 0.0 => {
                        divided(0.0, 0.0)
                    }
                    (own, Some(all), Some(row), Some(column)) => {
                        finite(own.unwrap_or(0.0) * all / row / column)
                    }
                    _ => Err("An index over a missing total is not modelled"),
                },
            ),
            _ => None,
        };
        if let Some(shared) = shared {
            return if unread.get() {
                Err(OVER_ERROR)
            } else {
                shared
            };
        }
        let Some((on_rows, depth, shown)) = &self.base else {
            return Ok(None);
        };
        let path = if *on_rows { down } else { across };
        // Compared with an item that is not in the table every item is #N/A, and so is the total when the item was
        // unticked (Excel 16.0.20625, pivot-edges.tsv).
        if let BaseItem::Absent(unticked) = self.item {
            return Ok(
                (unticked || path.len() > *depth).then(|| CalcValue::error(WorksheetErrorCode::NA))
            );
        }
        // Totals over the base field show nothing.
        let Some(&here) = path.get(*depth) else {
            return Ok(None);
        };
        let along = |path: &[usize]| {
            if *on_rows {
                number(path, across)
            } else {
                number(down, path)
            }
        };
        let instead = |group: usize| {
            let mut path = path.to_vec();
            path[*depth] = group;
            along(&path)
        };
        // A running total follows the order shown (Excel 16.0.20729, dc-2y7n7).
        let shown = self.inside.get(&path[..*depth]).unwrap_or(shown);
        let Some(place) = shown.iter().position(|&group| group == here) else {
            return Ok(None);
        };
        let shown_as = match self.kind {
            "percentOfParent" if own_error.is_some() => return Ok(own_error.map(CalcValue::error)),
            "percentOfParent" => of_parent(own, along(&path[..=*depth])),
            "runTotal" | "percentOfRunningTotal" => {
                let values = |groups: &[usize]| {
                    groups
                        .iter()
                        .filter_map(|&group| instead(group))
                        .collect::<Vec<_>>()
                };
                let sum = |values: &[f64]| values.iter().fold(0.0, |sum, value| sum + value);
                let so_far = values(&shown[..=place]);
                if unread.get() {
                    return if own_error.is_some() {
                        Ok(own_error.map(CalcValue::error))
                    } else {
                        Err(OVER_ERROR)
                    };
                }
                if self.kind == "runTotal" {
                    return finite(sum(&so_far));
                }
                // The whole is what the value field gives over all items, which for an average or a maximum is no sum
                // of theirs (Excel 16.0.20729, every-layout.tsv).
                let whole = match kind {
                    "sum" | "count" | "countNums" => sum(&values(shown)),
                    _ if path.len() == depth + 1 => along(&path[..*depth])
                        .ok_or("A share of a missing total is not modelled")?,
                    _ => {
                        return Err(
                            "A running share inside another field is only modelled for sums and counts",
                        );
                    }
                };
                // Over a zero total nothing shows before the first item that is not zero itself.
                if whole == 0.0 && so_far.iter().all(|&value| value == 0.0) {
                    return Ok(None);
                }
                divided(sum(&so_far), whole)
            }
            "rankAscending" | "rankDescending" => {
                let Some(own) = own else { return Ok(None) };
                // Equal totals share a rank, and the next total has the next number.
                let mut before: Vec<f64> = shown
                    .iter()
                    .filter_map(|&group| instead(group))
                    .filter(|&other| {
                        if self.kind == "rankAscending" {
                            other < own
                        } else {
                            other > own
                        }
                    })
                    .collect();
                before.sort_by(f64::total_cmp);
                before.dedup();
                return finite(before.len() as f64 + 1.0);
            }
            _ => {
                // The item before or after is one that has a line under the same items of the other fields (Excel
                // 16.0.20729, dc-2y7n7).
                let has_line = |group: &usize| {
                    let mut path = path.to_vec();
                    path[*depth] = *group;
                    let key = if *on_rows {
                        (path, Vec::new(), self.measure)
                    } else {
                        (Vec::new(), path, self.measure)
                    };
                    totals.contains_key(&key)
                };
                let base = match self.item {
                    BaseItem::At(group) => Some(group),
                    BaseItem::Previous => shown[..place].iter().copied().rfind(has_line),
                    BaseItem::Next => shown[place + 1..].iter().copied().find(has_line),
                    BaseItem::Absent(_) => None,
                };
                if self.kind != "percent" && base.is_none_or(|base| base == here) {
                    return Ok(None);
                }
                let base = base.unwrap_or(here);
                // The item has no line beside these items of the outer fields (Excel 16.0.20729, every-layout.tsv).
                if matches!(self.item, BaseItem::At(_)) && !has_line(&base) {
                    return Ok(Some(CalcValue::error(WorksheetErrorCode::NA)));
                }
                if own_error.is_some() {
                    return Ok(own_error.map(CalcValue::error));
                }
                match (self.kind, own, instead(base)) {
                    ("difference", own, base) => finite(own.unwrap_or(0.0) - base.unwrap_or(0.0)),
                    // An empty cell is #NULL!, and a filled one beside an empty one shows nothing.
                    (_, None, _) if base != here => {
                        Ok(Some(CalcValue::error(WorksheetErrorCode::Null)))
                    }
                    (_, _, None) | (_, None, _) => Ok(None),
                    ("percent", Some(own), Some(base)) => divided(own, base),
                    (_, Some(own), Some(base)) => divided(own - base, base),
                }
            }
        };
        if unread.get() {
            Err(OVER_ERROR)
        } else {
            shown_as
        }
    }
}

struct Walker<'a> {
    levels: &'a [Level],
    /// The source items that occur together, of every length.
    present: &'a BTreeSet<Vec<usize>>,
    captions: &'a [String],
    /// The names of the value fields' columns in the source.
    sources: Vec<&'a str>,
    /// The levels are those of the columns.
    columns: bool,
    /// The totals, for items in the order of a value.
    totals: &'a Totals,
    kinds: Vec<&'a str>,
    /// How many leading levels already show the labels of the current path.
    printed: usize,
    lines: Vec<Line>,
}
impl Walker<'_> {
    fn children(&self, level: usize, source: &[usize]) -> Result<Vec<usize>, PivotIssue> {
        let here = &self.levels[level];
        if here.field.is_none() {
            return Ok((0..here.groups.len()).collect());
        }
        if here.show_all && here.sort.is_none() {
            return Ok((0..here.groups.len())
                .filter(|&group| !here.groups[group].hidden)
                .collect());
        }
        let mut low = source.to_vec();
        low.push(0);
        let mut found: Vec<usize> = self
            .present
            .range(low..)
            .take_while(|path| path.starts_with(source))
            .filter(|path| path.len() == source.len() + 1)
            .map(|path| path[source.len()])
            .collect();
        if let Some(ValueSort {
            measure,
            descending,
            across,
        }) = &here.sort
        {
            let totals = self.totals;
            let (measure, descending) = (*measure, *descending);
            found.sort_by_key(|&child| (here.groups[child].old, here.groups[child].first));
            let mut scored = found
                .into_iter()
                .map(|child| {
                    let path = [source, &[child]].concat();
                    let place = if self.columns {
                        (across.clone(), path, measure)
                    } else {
                        (path, across.clone(), measure)
                    };
                    let total = totals
                        .get(&place)
                        .map(|total| total.result(self.kinds[measure]));
                    match total.as_ref().map(CalcValue::core_ref) {
                        // An empty cell counts as zero (Excel 16.0.20625, dc-2y7n7).
                        None if !across.is_empty() => Ok((child, 0.0)),
                        Some(calc_value::CoreRef::Empty) if !across.is_empty() => Ok((child, 0.0)),
                        _ => total
                            .as_ref()
                            .and_then(|total| super::records::score(total, !descending))
                            .map(|score| (child, score))
                            .ok_or_else(|| {
                                refusal("pivot", "A nonnumeric value-sort total is not modelled")
                            }),
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            super::records::by_value(&mut scored, |&(_, total)| total, descending);
            found = scored.into_iter().map(|(child, _)| child).collect();
        }
        Ok(found)
    }

    fn walk(
        &mut self,
        path: &mut Vec<usize>,
        source: &mut Vec<usize>,
        measure: Option<usize>,
    ) -> Result<(), PivotIssue> {
        let level = path.len();
        let levels = self.levels;
        let here = &levels[level];
        let innermost = level + 1 == levels.len();
        // Values further in divides the item's own total by value field.
        let values_inside = levels[level + 1..]
            .iter()
            .any(|level| level.field.is_none());
        let divided = levels[level + 1..]
            .iter()
            .any(|level| level.field.is_some());
        for group in self.children(level, source)? {
            path.push(group);
            let measure = if here.field.is_none() {
                Some(group)
            } else {
                measure
            };
            if here.field.is_some() {
                source.push(group);
            }
            let place = here.positions[group]
                .ok_or_else(|| refusal("pivot", "A hidden item has records"))?;
            let whole = innermost || here.collapsed[group];
            if whole && !innermost && values_inside {
                return Err(refusal(
                    "pivot",
                    "Collapsed items over Values are not modelled",
                ));
            }
            let on_top = here.outline
                && here.top
                && here.subtotal
                && here.field.is_some()
                && !values_inside
                && here.chosen.len() < 2;
            self.printed = self.printed.min(level);
            if whole || here.outline {
                let mut item = axis_item("data", self.printed as u32, Vec::new());
                item.data_index = measure.unwrap_or(0) as u32;
                let mut labels = Vec::new();
                for (at, &group) in path.iter().enumerate() {
                    let shown = at >= self.printed;
                    if shown {
                        item.indexes.push(levels[at].positions[group].unwrap_or(0));
                    }
                    if shown || levels[at].repeats {
                        labels.push((at, group));
                    }
                }
                // One chosen subtotal stands there as the automatic one does.
                let function = here
                    .chosen
                    .first()
                    .filter(|_| !whole)
                    .map(|(.., function)| *function);
                let shows = (whole || on_top).then(|| (source.clone(), measure));
                self.lines.push(Line {
                    item,
                    labels,
                    caption: None,
                    shows,
                    function,
                });
                self.printed = level + 1;
            }
            if !whole {
                self.walk(path, source, measure)?;
                if here.subtotal && here.field.is_some() && divided && !on_top {
                    let label = label_text(&here.groups[group])?;
                    // Repeated labels stand beside the subtotals of the fields inside too (Excel 16.0.20729, every-layout.tsv).
                    let around: Vec<_> = path[..level]
                        .iter()
                        .copied()
                        .enumerate()
                        .filter(|&(at, _)| levels[at].repeats && levels[at].place != here.place)
                        .collect();
                    let measures: Vec<_> = if values_inside {
                        (0..self.captions.len()).map(Some).collect()
                    } else {
                        vec![measure]
                    };
                    // Two or more stand below the items, whatever the place of the automatic one (M1 of dc-8wp).
                    for (&(_, kind, name, function), &measure) in here
                        .chosen
                        .iter()
                        .flat_map(|chosen| measures.iter().map(move |measure| (chosen, measure)))
                    {
                        let mut item = axis_item(kind, level as u32, vec![place]);
                        item.data_index = measure.unwrap_or(0) as u32;
                        let of = measure
                            .filter(|_| values_inside)
                            .map(|measure| format!(" of {}", self.sources[measure]))
                            .unwrap_or_default();
                        self.lines.push(Line {
                            item,
                            labels: around.clone(),
                            caption: Some((here.place, format!("{label} {name}{of}"))),
                            shows: Some((source.clone(), measure)),
                            function: Some(function),
                        });
                    }
                    for measure in measures.into_iter().filter(|_| here.chosen.is_empty()) {
                        let mut item = axis_item("default", level as u32, vec![place]);
                        item.data_index = measure.unwrap_or(0) as u32;
                        let of = if values_inside {
                            measure.map_or("Total", |measure| &self.captions[measure])
                        } else {
                            "Total"
                        };
                        self.lines.push(Line {
                            item,
                            labels: around.clone(),
                            caption: Some((here.place, format!("{label} {of}"))),
                            shows: Some((source.clone(), measure)),
                            function: None,
                        });
                    }
                    self.printed = level;
                }
            }
            // A collapsed item keeps its blank line (Excel 16.0.20625, dc-2y7n7.1).
            if here.blank_after {
                self.lines.push(Line {
                    item: axis_item("blank", 0, vec![place]),
                    labels: Vec::new(),
                    caption: None,
                    shows: None,
                    function: None,
                });
                self.printed = level;
            }
            if here.field.is_some() {
                source.pop();
            }
            path.pop();
        }
        Ok(())
    }
}

/// For each level, the source items of the line of the other axis that its value sort names (`PivotField::sort_at`), from
/// the outermost field inwards.
fn sorted_lines(
    table: &PivotTable,
    levels: &[Level],
    others: &[Level],
) -> Result<Vec<Vec<usize>>, PivotIssue> {
    levels
        .iter()
        .map(|level| {
            let Some(field) = level.field.filter(|_| level.sort.is_some()) else {
                return Ok(Vec::new());
            };
            let named = &table.fields[field].sort_at;
            others
                .iter()
                .filter_map(|other| Some((other.field?, other)))
                .take(named.len())
                .map(|(field, other)| {
                    let item = named.iter().find(|(own, _)| *own as usize == field)?.1;
                    other
                        .groups
                        .iter()
                        .position(|group| group.shared == item && !group.hidden)
                })
                .collect::<Option<Vec<_>>>()
                .filter(|across| across.len() == named.len())
                .ok_or_else(|| {
                    refusal(
                        &table.part,
                        "The row or column that a field is sorted by is not shown",
                    )
                })
        })
        .collect()
}

/// The file's index of a field that a line of the innermost field's chosen subtotals stands over as a whole.
const EVERY: u32 = 1_048_832;

/// The key in [`Totals`] of the innermost field's item `group` over all items of the `outer` fields around it.
fn overall(outer: usize, group: usize) -> Vec<usize> {
    [vec![usize::MAX; outer], vec![group]].concat()
}

/// The lines of one axis, with its grand totals.
fn lines(
    shows: &mut [Option<ShowAs<'_>>],
    levels: &[Level],
    present: &BTreeSet<Vec<usize>>,
    columns: bool,
    totals: &Totals,
    table: &PivotTable,
    captions: &[String],
    cache: &PivotCache,
    grand: bool,
) -> Result<Vec<Line>, PivotIssue> {
    let mut walker = Walker {
        levels,
        present,
        captions,
        columns,
        totals,
        printed: 0,
        lines: Vec::new(),
        kinds: table
            .data_fields
            .iter()
            .map(|data| data.subtotal.as_str())
            .collect(),
        sources: table
            .data_fields
            .iter()
            .map(|data| cache.fields[data.field as usize].name.as_str())
            .collect(),
    };
    if levels.is_empty() {
        walker.lines.push(Line {
            item: axis_item("data", 0, Vec::new()),
            labels: Vec::new(),
            caption: None,
            shows: Some((Vec::new(), None)),
            function: None,
        });
        return Ok(walker.lines);
    }
    for show in shows.iter_mut().flatten() {
        let Some(depth) = show
            .base
            .as_ref()
            .filter(|(on_rows, ..)| *on_rows != columns)
            .map(|(_, depth, _)| *depth)
        else {
            continue;
        };
        let base = levels
            .iter()
            .enumerate()
            .filter(|(_, level)| level.field.is_some())
            .nth(depth);
        let Some((at, _)) = base.filter(|(_, level)| level.sort.is_some()) else {
            continue;
        };
        let outer: BTreeSet<&[usize]> = present
            .iter()
            .filter(|path| path.len() == depth + 1)
            .map(|path| &path[..depth])
            .collect();
        for path in outer {
            show.inside
                .insert(path.to_vec(), walker.children(at, path)?);
        }
    }
    walker.walk(&mut Vec::new(), &mut Vec::new(), None)?;
    // Chosen subtotals of the innermost field stand together at the end, for each of its items over all others.
    if let [_, .., last] = levels
        && !last.chosen.is_empty()
    {
        let outer = levels.len() - 1;
        let mut first = true;
        for group in 0..last.groups.len() {
            let source = overall(outer, group);
            if !totals.keys().any(|(path, ..)| *path == source) {
                continue;
            }
            let place = last.positions[group]
                .ok_or_else(|| refusal(&table.part, "A hidden item has records"))?;
            let label = label_text(&last.groups[group])?;
            for &(_, kind, name, function) in &last.chosen {
                let item = if first {
                    axis_item(kind, 0, [vec![EVERY; outer], vec![place]].concat())
                } else {
                    axis_item(kind, outer as u32, vec![place])
                };
                first = false;
                walker.lines.push(Line {
                    item,
                    labels: Vec::new(),
                    caption: Some((last.place, format!("{label} {name}"))),
                    shows: Some((source.clone(), None)),
                    function: Some(function),
                });
            }
        }
    }
    if grand && levels.iter().any(|level| level.field.is_some()) {
        let measures = if levels.iter().any(|level| level.field.is_none()) {
            (0..captions.len()).map(Some).collect()
        } else {
            vec![None]
        };
        for measure in measures {
            let mut item = axis_item("grand", 0, vec![0]);
            item.data_index = measure.unwrap_or(0) as u32;
            let label = match measure {
                Some(measure) => format!("Total {}", captions[measure]),
                None => table
                    .attributes
                    .get("grandTotalCaption")
                    .map_or("Grand Total", String::as_str)
                    .to_owned(),
            };
            walker.lines.push(Line {
                item,
                labels: Vec::new(),
                caption: Some((0, label)),
                shows: Some((Vec::new(), measure)),
                function: None,
            });
        }
    }
    Ok(walker.lines)
}

/// The empty PivotTable: Excel's frame of 3 columns by 18 rows (m7-names stub-*), or one cell without any output where
/// only report filters stand above it (dc-2y7n7).
pub(super) fn frame(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
) -> Result<PivotLayout, PivotIssue> {
    let invalid = |_| refusal(&table.part, "The empty pivot frame leaves the sheet");
    let first = table.area.first();
    let empty = table.page_fields.is_empty();
    let last = if empty {
        CellKey::new(
            first.sheet(),
            (first.row() + 17).min(calc_value::MAX_ROWS),
            (first.column() + 2).min(calc_value::MAX_COLUMNS),
        )
        .map_err(invalid)?
    } else {
        first
    };
    let mut next = table.clone();
    next.area = GridArea::new(first, last)
        .map_err(|_| refusal(&table.part, "The empty pivot frame leaves the sheet"))?;
    next.collapsed = false;
    next.row_items.clear();
    next.col_items.clear();
    let row = if empty { "1" } else { "0" };
    for (name, value) in [
        ("firstHeaderRow", row),
        ("firstDataRow", row),
        ("firstDataCol", "0"),
    ] {
        next.location.insert(name.into(), value.into());
    }
    page_field_items(table, cache, snapshot, None, &mut next)?;
    Ok(PivotLayout {
        table: next,
        cells: BTreeMap::new(),
        number_formats: BTreeMap::new(),
    })
}

pub(super) fn layout(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
) -> Result<PivotLayout, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let on = |name: &str, default: bool| truthy(table.attributes.get(name), default);
    if table.fields.len() != cache.fields.len()
        // The classic layout is measured with one value field and fields on the rows.
        || on("gridDropZones", false) && (table.data_fields.len() != 1 || table.row_fields.is_empty())
        || !cache.calculated_items.is_empty()
        || table.fields.iter().any(|field| field.items.iter().any(|item| item.calculated))
        || table.data_fields.iter().any(|data| {
            data.field as usize >= cache.fields.len()
        })
    {
        return Err(bad("This pivot layout is not modelled"));
    }
    // Which items are listed is decided here, not by the shapes that were measured with all items.
    let listed = {
        let mut listed = table.clone();
        for field in &mut listed.fields {
            field.attributes.insert("showAll".into(), "0".into());
        }
        listed
    };
    let measure = table.data_fields.first().map(|data| data.field as usize);
    let captions: Vec<String> = table
        .data_fields
        .iter()
        .map(|data| {
            data.name
                .clone()
                .unwrap_or_else(|| cache.fields[data.field as usize].name.clone())
        })
        .collect();
    let mut placed = BTreeSet::new();
    let mut levels = |axis: &[i32], rows: bool| -> Result<Vec<Level>, PivotIssue> {
        let first = axis
            .iter()
            .find_map(|&field| table.fields.get(usize::try_from(field).ok()?));
        let mut place = 0;
        let mut found = Vec::new();
        for (at, &field) in axis.iter().enumerate() {
            if !placed.insert(field) {
                return Err(bad("Invalid or repeated axis field"));
            }
            let inner = at + 1 < axis.len();
            // Values takes the form of the fields around it, but the next field gets a column of its own.
            let said = |name: &str, default: bool| {
                let saved = usize::try_from(field)
                    .ok()
                    .and_then(|field| table.fields.get(field))
                    .or(first);
                truthy(saved.and_then(|field| field.attributes.get(name)), default)
            };
            let mut level = Level {
                field: usize::try_from(field).ok(),
                groups: Vec::new(),
                positions: Vec::new(),
                collapsed: Vec::new(),
                subtotal: said("defaultSubtotal", true),
                chosen: Vec::new(),
                top: rows && said("subtotalTop", true),
                // Values stands on the line of its first inner item, whatever the form of the fields.
                outline: rows && field >= 0 && said("outline", true),
                show_all: field >= 0 && said("showAll", true),
                blank_after: rows && field >= 0 && inner && said("insertBlankRow", false),
                repeats: rows && field >= 0 && inner && said("fillDownLabels", false),
                place,
                sort: None,
            };
            // A tabular field has a column of its own, whatever its flag for the compact form says (Excel's P15).
            if !rows || field < 0 || !said("compact", true) || !said("outline", true) {
                place += 1;
            }
            match level.field {
                Some(field) => {
                    let saved = table
                        .fields
                        .get(field)
                        .ok_or_else(|| bad("Invalid axis field"))?;
                    if !cache.fields[field].unused_items.is_empty() {
                        return Err(bad("This axis field is not modelled in this layout"));
                    }
                    level.chosen = CUSTOM_SUBTOTALS
                        .into_iter()
                        .filter(|(flag, ..)| truthy(saved.attributes.get(*flag), false))
                        .collect();
                    if !level.chosen.is_empty() {
                        // What Excel was asked (tests/fixtures/pivot/forms/subtotals.xlsx, dc-2y7n7): outer fields of
                        // both axes, and the innermost of two row fields. One field alone shows none of them.
                        if !axis[at + 1..].iter().any(|&inner| inner >= 0)
                            && (!rows || axis.len() > 2 || axis.contains(&-2))
                        {
                            return Err(bad(
                                "Chosen subtotals of the innermost field are only offered with two row fields",
                            ));
                        }
                        level.subtotal = true;
                    }
                    level.groups = field_groups(&listed, cache, snapshot, field, measure)?;
                    level.positions = positions(&level.groups, saved.sort_measure.is_some());
                    level.collapsed = level
                        .groups
                        .iter()
                        .map(|group| {
                            inner
                                && saved.items.iter().any(|item| {
                                    item.collapsed
                                        && item.kind == "data"
                                        && item.index == Some(group.shared)
                                })
                        })
                        .collect();
                    // A collapsed item shows one total. Excel was asked with the value's own function among the chosen.
                    if !level.chosen.is_empty()
                        && level.collapsed.contains(&true)
                        && table.data_fields.iter().any(|data| {
                            level
                                .chosen
                                .iter()
                                .all(|(.., function)| *function != data.subtotal)
                        })
                    {
                        return Err(bad(
                            "A collapsed item needs the function of the values among the field's chosen subtotals",
                        ));
                    }
                    let one_column = !saved.sort_at.is_empty();
                    if (at > 0 || one_column)
                        && let Some(measure) = saved.sort_measure
                    {
                        if (!rows && !one_column) || (one_column && level.show_all) {
                            return Err(bad("This value sort layout is not modelled"));
                        }
                        level.sort = Some(ValueSort {
                            measure: measure as usize,
                            descending: saved
                                .attributes
                                .get("sortType")
                                .is_some_and(|sort| sort == "descending"),
                            across: Vec::new(),
                        });
                    }
                }
                None if field == -2 && table.data_fields.len() > 1 => {
                    level.groups = captions
                        .iter()
                        .enumerate()
                        .map(|(at, caption)| Group {
                            key: PivotItem::Text(caption.clone()),
                            shared: at as u32,
                            first: at,
                            total: Total::default(),
                            old: at,
                            hidden: false,
                            caption: None,
                            text: None,
                            format: None,
                        })
                        .collect();
                    level.positions = (0..captions.len() as u32).map(Some).collect();
                    level.collapsed = vec![false; captions.len()];
                }
                None => return Err(bad("Invalid axis field")),
            }
            found.push(level);
        }
        Ok(found)
    };
    let mut rows = levels(&table.row_fields, true)?;
    let mut columns = levels(&table.column_fields, false)?;
    let (row_lines, column_lines) = (
        sorted_lines(table, &rows, &columns)?,
        sorted_lines(table, &columns, &rows)?,
    );
    for (level, across) in rows
        .iter_mut()
        .zip(row_lines)
        .chain(columns.iter_mut().zip(column_lines))
    {
        if let Some(sort) = &mut level.sort {
            sort.across = across;
        }
    }
    let (rows, columns) = (rows, columns);
    let values_level = |levels: &[Level]| levels.iter().any(|level| level.field.is_none());
    if (captions.len() > 1) != (values_level(&rows) || values_level(&columns)) {
        return Err(bad("Invalid Values position"));
    }

    let mut calculated = table
        .data_fields
        .iter()
        .map(|data| super::formula::Sums::of(table, cache, data.field as usize))
        .collect::<Result<Vec<_>, _>>()?;

    // Each record counts for every item it stands under, on both axes.
    let (mut row_paths, mut column_paths, mut totals) =
        (BTreeSet::new(), BTreeSet::new(), Totals::new());
    let sorted = |levels: &[Level]| -> Vec<(usize, BTreeMap<u32, usize>)> {
        levels
            .iter()
            .filter_map(|level| {
                Some((
                    level.field?,
                    level
                        .groups
                        .iter()
                        .enumerate()
                        .map(|(at, group)| (group.shared, at))
                        .collect(),
                ))
            })
            .collect()
    };
    let (row_find, column_find) = (sorted(&rows), sorted(&columns));
    let hidden = |levels: &[Level], path: &[usize]| {
        levels
            .iter()
            .filter(|level| level.field.is_some())
            .zip(path)
            .any(|(level, &group)| level.groups[group].hidden)
    };
    for record in &snapshot.records {
        if !page_allows(table, cache, record)? {
            continue;
        }
        let path = |fields: &[(usize, BTreeMap<u32, usize>)]| {
            fields
                .iter()
                .map(|(field, groups)| {
                    let shared = super::records::axis_value(cache, record, *field)?.1;
                    groups
                        .get(&shared)
                        .copied()
                        .ok_or_else(|| bad("A source label is missing from its field"))
                })
                .collect::<Result<Vec<usize>, _>>()
        };
        let (row, column) = (path(&row_find)?, path(&column_find)?);
        if hidden(&rows, &row) || hidden(&columns, &column) {
            continue;
        }
        for depth in 1..=row.len() {
            row_paths.insert(row[..depth].to_vec());
        }
        for depth in 1..=column.len() {
            column_paths.insert(column[..depth].to_vec());
        }
        let apart = rows
            .last()
            .filter(|level| rows.len() > 1 && !level.chosen.is_empty())
            .and_then(|_| Some(overall(rows.len() - 1, *row.last()?)));
        for (measure, data) in table.data_fields.iter().enumerate() {
            if let Some(sums) = &mut calculated[measure] {
                for down in 0..=row.len() {
                    for across in 0..=column.len() {
                        sums.add(
                            (row[..down].to_vec(), column[..across].to_vec()),
                            cache,
                            record,
                        )?;
                    }
                }
                continue;
            }
            let value = resolve(cache, record, data.field as usize)?;
            if let Some(apart) = &apart {
                for across in 0..=column.len() {
                    totals
                        .entry((apart.clone(), column[..across].to_vec(), measure))
                        .or_default()
                        .push(value)?;
                }
            }
            for down in 0..=row.len() {
                for across in 0..=column.len() {
                    totals
                        .entry((row[..down].to_vec(), column[..across].to_vec(), measure))
                        .or_default()
                        .push(value)?;
                }
            }
        }
        if totals.len() > 1_000_000 || column_paths.len() > 16_384 {
            return Err(bad("The pivot has too many row and column combinations"));
        }
    }
    if calculated.iter().any(Option::is_some) {
        if (row_paths.len() as u64 + 1) * (column_paths.len() as u64 + 1) > 1_000_000 {
            return Err(bad("The pivot has too many row and column combinations"));
        }
    }
    // Every cell reads its own sums, those of subtotals and grand totals too (Excel, m1-calculation calc-field-*).
    let whole = Vec::new();
    for (measure, sums) in calculated.iter().enumerate() {
        let Some(sums) = sums else { continue };
        for down in row_paths.iter().chain([&whole]) {
            for across in column_paths.iter().chain([&whole]) {
                let place = (down.clone(), across.clone());
                let total = sums.total(&place, cache, &snapshot.numeric)?;
                totals.insert((place.0, place.1, measure), total);
            }
        }
        // A total over both axes adds up the lines of the innermost row items instead of the records, which shows in the
        // last bit, and is an error where one of them is, also when its own sums give a number (dc-2y7n7.1).
        let mut gathered = BTreeMap::<_, (Vec<Total>, Option<WorksheetErrorCode>)>::new();
        for line in row_paths.iter().filter(|line| line.len() == row_find.len()) {
            for across in column_paths
                .iter()
                .chain([&whole])
                .filter(|across| across.len() < column_find.len())
            {
                let own = (line.clone(), across.clone());
                let Some(held) = sums.held(&own) else {
                    continue;
                };
                let error = match totals
                    .get(&(own.0, own.1, measure))
                    .map(|total| total.result("sum"))
                    .as_ref()
                    .map(CalcValue::core_ref)
                {
                    Some(calc_value::CoreRef::Error(error)) => Some(error),
                    _ => None,
                };
                for down in 0..line.len() {
                    let (sums, first) = gathered
                        .entry((line[..down].to_vec(), across.clone()))
                        .or_default();
                    sums.resize(held.len(), Total::default());
                    sums.iter_mut()
                        .zip(held)
                        .for_each(|(sum, line)| sum.merge_ordered_row(line));
                    *first = first.or(error);
                }
            }
        }
        for ((down, across), (held, error)) in gathered {
            let total = match error {
                Some(error) => Total::calculated(CalcValue::error(error)),
                None => sums.of_sums(&held, cache, &snapshot.numeric)?,
            };
            totals.insert((down, across, measure), total);
        }
    }
    let grouped = rows.len() > 1 || !columns.is_empty();
    if totals.iter().any(|((.., measure), total)| {
        let kind = table.data_fields[*measure].subtotal.as_str();
        !total.supports(kind)
            || (grouped && !total.supports_grouped_product(kind))
            || (total.source_error().is_none() && total.variance_overflows(kind))
    }) {
        return Err(bad(
            "This numeric input for the value function is not modelled",
        ));
    }
    let mut shows = table
        .data_fields
        .iter()
        .enumerate()
        .map(|(measure, data)| ShowAs::of(table, data, measure, &rows, &columns))
        .collect::<Result<Vec<_>, _>>()?;
    let row_lines = lines(
        &mut shows,
        &rows,
        &row_paths,
        false,
        &totals,
        table,
        &captions,
        cache,
        on("rowGrandTotals", true),
    )?;
    let column_lines = lines(
        &mut shows,
        &columns,
        &column_paths,
        true,
        &totals,
        table,
        &captions,
        cache,
        on("colGrandTotals", true),
    )?;

    let source_columns = columns.iter().any(|level| level.field.is_some());
    // Without column fields the classic layout has the name of the values on a line of its own (Excel 16.0.20729,
    // every-layout.tsv); with them it is the ordinary one.
    let classic = on("gridDropZones", false) && !source_columns;
    let header = if source_columns {
        columns.len() as u32 + 1
    } else {
        1 + u32::from(classic)
    };
    let width = match rows.last() {
        Some(level) => level.place + 1,
        None => u32::from(source_columns && captions.len() == 1),
    };
    if row_lines.len() as u64 * (column_lines.len() as u64 + u64::from(width)) > 1_000_000 {
        return Err(bad("The pivot output exceeds one million cells"));
    }
    let mut cells = BTreeMap::<(u32, u32), CalcValue>::new();
    let mut formats = BTreeMap::<(u32, u32), u32>::new();
    let captioned = |name: &str, default: &str| {
        table
            .attributes
            .get(name)
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    };
    let level_name = |level: &Level| match level.field {
        Some(field) => super::render::field_name(table, cache, field).to_owned(),
        None => captioned("dataCaption", "Values"),
    };
    if on("showHeaders", true) {
        let compact = on("compact", true);
        for (at, level) in rows.iter().enumerate() {
            // The fields that share a column in compact form have one caption, which names no field in the first.
            if at > 0 && rows[at - 1].place == level.place {
                continue;
            }
            let shared = rows
                .get(at + 1)
                .map_or(compact, |next| next.place == level.place);
            let general =
                at == 0 && (shared || compact) && rows.iter().any(|level| level.field.is_some());
            let name = if general {
                captioned("rowHeaderCaption", "Row Labels")
            } else {
                level_name(level)
            };
            cells.insert((header - 1, level.place), plain_text(&name));
        }
        if source_columns && compact {
            cells.insert(
                (0, width),
                plain_text(&captioned("colHeaderCaption", "Column Labels")),
            );
        } else if source_columns {
            for level in &columns {
                cells.insert((0, width + level.place), plain_text(&level_name(level)));
            }
        }
    }
    if let [caption] = captions.as_slice() {
        if classic {
            cells.insert((0, 0), plain_text(caption));
            cells.insert((1, width), plain_text("Total"));
        } else if source_columns && !rows.is_empty() {
            cells.insert((0, 0), plain_text(caption));
        } else if !source_columns {
            cells.insert((0, width), plain_text(caption));
        } else {
            cells.insert((header, 0), plain_text(caption));
        }
    }
    let label_row = u32::from(source_columns);
    // With several summaries of one column beside each other, an error of the source that the first, a sum, shows in the
    // line of grand totals stands in all of that line, also where the others count (Excel, m1-calculation err-values).
    // Under values on the rows it stands in each of their lines.
    let one_source = !source_columns
        && table.data_fields.len() > 1
        && table.column_fields == [-2]
        && table.data_fields[0].subtotal == "sum"
        && table
            .data_fields
            .iter()
            .all(|data| data.field == table.data_fields[0].field);
    let common_error = totals
        .get(&(Vec::new(), Vec::new(), 0))
        .filter(|_| one_source)
        .and_then(|total| match total.result("sum").core_ref() {
            calc_value::CoreRef::Error(error) => Some(error),
            _ => None,
        });
    let crossed = source_columns
        && table.row_fields.contains(&-2)
        && rows
            .iter()
            .find_map(|level| level.field)
            .is_some_and(|field| !truthy(table.fields[field].attributes.get("compact"), true));
    for (at, line) in column_lines.iter().enumerate() {
        let column = width + at as u32;
        for &(level, group) in &line.labels {
            put_label(
                &mut cells,
                &mut formats,
                (label_row + columns[level].place, column),
                &columns[level].groups[group],
            )?;
        }
        if let Some((place, caption)) = &line.caption {
            cells.insert((label_row + place, column), plain_text(caption));
        }
    }
    for (at, line) in row_lines.iter().enumerate() {
        let row = header + at as u32;
        for &(level, group) in &line.labels {
            put_label(
                &mut cells,
                &mut formats,
                (row, rows[level].place),
                &rows[level].groups[group],
            )?;
        }
        if let Some((place, caption)) = &line.caption {
            cells.insert((row, *place), plain_text(caption));
        }
        let Some((down, by_row)) = &line.shows else {
            continue;
        };
        let function = line.function;
        for (at, line) in column_lines.iter().enumerate() {
            let Some((across, by_column)) = &line.shows else {
                continue;
            };
            let function = match (function, line.function) {
                (Some(_), Some(_)) => {
                    return Err(bad(
                        "Chosen subtotals across chosen subtotals are not modelled",
                    ));
                }
                (row, column) => row.or(column),
            };
            let measure = by_row.or(*by_column).unwrap_or(0);
            let Some(data) = table.data_fields.get(measure) else {
                continue;
            };
            let at = (row, width + at as u32);
            // A chosen subtotal of a calculated field is an empty cell in Excel (dc-2y7n7.1).
            if function.is_some() && calculated[measure].is_some() {
                continue;
            }
            if let Some(show) = &shows[measure] {
                if let Some(value) = show
                    .value(&totals, &data.subtotal, function, down, across)
                    .map_err(bad)?
                {
                    cells.insert(at, value);
                }
            } else if let Some(total) = totals.get(&(down.clone(), across.clone(), measure)) {
                let kind = function.unwrap_or(&data.subtotal);
                // Every chosen subtotal of values with an error is that error, a count too (Excel 16.0.20729, every-layout.tsv).
                let chosen_error = total.source_error().filter(|_| function.is_some());
                if chosen_error.is_none()
                    && function.is_some()
                    && (!total.supports(kind)
                        || !total.supports_grouped_product(kind)
                        || total.variance_overflows(kind))
                {
                    return Err(bad("This input for a chosen subtotal is not modelled"));
                }
                // A chosen maximum or minimum of empty cells is one too (Excel 16.0.20729, every-layout.tsv).
                if matches!(function, Some("max" | "min")) && total.is_empty() {
                    continue;
                }
                let error = common_error
                    .or_else(|| total.source_error().filter(|_| crossed))
                    .filter(|_| down.is_empty())
                    .or(chosen_error);
                cells.insert(
                    at,
                    error.map_or_else(|| total.result(kind), CalcValue::error),
                );
            } else if let Some(shown) =
                super::render::empty_cell(table, function.unwrap_or(&data.subtotal))
            {
                cells.insert(at, shown);
            }
            if let Some(format) = data.attributes.get("numFmtId") {
                formats.insert(
                    at,
                    format
                        .parse()
                        .map_err(|_| bad("Invalid value-field number format"))?,
                );
            }
        }
    }

    let first = table.area.first();
    let at = |row: u32, column: u32| {
        CellKey::new(first.sheet(), first.row() + row, first.column() + column)
            .map_err(|_| bad("Pivot output exceeds worksheet"))
    };
    // Without value fields an axis without fields has no line of its own.
    let height = header
        + if rows.is_empty() && captions.is_empty() {
            0
        } else {
            row_lines.len() as u32
        };
    let breadth = width
        + if columns.is_empty() && captions.is_empty() {
            0
        } else {
            column_lines.len() as u32
        };
    let mut next = table.clone();
    next.area = GridArea::new(first, at(height - 1, breadth - 1)?)
        .map_err(|_| bad("Invalid pivot output area"))?;
    next.collapsed = false;
    for (name, value) in [
        (
            "firstHeaderRow",
            if classic {
                header
            } else {
                u32::from(source_columns || columns.is_empty())
            },
        ),
        ("firstDataRow", header),
        ("firstDataCol", width),
    ] {
        next.location.insert(name.into(), value.to_string());
    }
    for level in rows.iter().chain(&columns) {
        if let Some(field) = level.field {
            next.fields[field].items = field_items(
                table,
                cache,
                field,
                &level.groups,
                &level.positions,
                false,
                false,
                level.subtotal && level.chosen.is_empty(),
            );
            next.fields[field]
                .items
                .extend(level.chosen.iter().map(|&(_, kind, ..)| PivotFieldItem {
                    index: None,
                    kind: kind.into(),
                    hidden: false,
                    missing: false,
                    calculated: false,
                    collapsed: false,
                    caption: None,
                }));
        }
    }
    for (field, changed) in next.fields.iter_mut().enumerate() {
        if let Some(format) = super::records::label_format(table, cache, field) {
            changed
                .attributes
                .insert("numFmtId".into(), format.to_string());
        }
    }
    next.row_items = row_lines.into_iter().map(|line| line.item).collect();
    next.col_items = column_lines.into_iter().map(|line| line.item).collect();
    page_field_items(&listed, cache, snapshot, measure, &mut next)?;
    let mut placed = BTreeMap::new();
    for row in 0..height {
        for column in 0..breadth {
            placed.insert(
                at(row, column)?,
                cells
                    .remove(&(row, column))
                    .unwrap_or_else(CalcValue::empty),
            );
        }
    }
    let number_formats = formats
        .into_iter()
        .map(|((row, column), format)| Ok((at(row, column)?, format)))
        .collect::<Result<BTreeMap<_, _>, PivotIssue>>()?;
    Ok(PivotLayout {
        table: next,
        cells: placed,
        number_formats,
    })
}
