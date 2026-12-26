//! The members of a PivotTable, its fields and items that the changes of `pivot_macros` don't need: where they stand on
//! the worksheet, what rarely differs from a new PivotTable, and the filters by labels and values (`PivotFilters`,
//! `AutoShow`). The answers are Excel's (16.0.20625, dc-2y7n7.1; calc-host-vba tests/fixtures/pivot-answers).
use super::pivot_macros::{NOT_AVAILABLE, boolean_arg, cache_index, cache_of, find_field, flag, name_of, orientation, refused, set_flag, unable};
use super::pivot_tables::{OWNER, gone};
use super::*;
use crate::HostState;
use crate::pivot_cell::{path, row_label_columns};
use calc_doc_model::pivot::{PivotAxisItem, PivotCondition, PivotFilter, PivotFilterKind, PivotTable, PivotTest, PivotTop};
use calc_object_model::{PivotFieldKey, PivotFieldSet, ReportItem};

/// The Boolean properties of a field that are one attribute of its file each, with the value a file without it means
/// (ECMA-376 18.10.1.69).
const FIELD_FLAGS: [(&str, &str, bool); 8] = [
    ("DragToRow", "dragToRow", true),
    ("DragToColumn", "dragToCol", true),
    ("DragToPage", "dragToPage", true),
    ("DragToData", "dragToData", true),
    ("DragToHide", "dragOff", true),
    ("LayoutPageBreak", "insertPageBreak", false),
    ("IncludeNewItemsInFilter", "includeNewItemsInFilter", false),
    ("EnableItemSelection", "showDropDowns", true),
];

/// `XlPivotFilterType` of the tests of values, labels and dates, each run in its own order.
const VALUE_TESTS: [PivotTest; 8] = [
    PivotTest::Equal, PivotTest::NotEqual, PivotTest::Greater, PivotTest::GreaterOrEqual, PivotTest::Less, PivotTest::LessOrEqual,
    PivotTest::Between, PivotTest::NotBetween,
];
const LABEL_TESTS: [PivotTest; 14] = [
    PivotTest::Equal, PivotTest::NotEqual, PivotTest::Begins, PivotTest::NotBegins, PivotTest::Ends, PivotTest::NotEnds, PivotTest::Contains,
    PivotTest::NotContains, PivotTest::Greater, PivotTest::GreaterOrEqual, PivotTest::Less, PivotTest::LessOrEqual, PivotTest::Between,
    PivotTest::NotBetween,
];
const DATE_TESTS: [PivotTest; 8] = [
    PivotTest::Equal, PivotTest::NotEqual, PivotTest::Less, PivotTest::LessOrEqual, PivotTest::Greater, PivotTest::GreaterOrEqual,
    PivotTest::Between, PivotTest::NotBetween,
];
const PERIODS: [&str; 32] = [
    "tomorrow", "today", "yesterday", "nextWeek", "thisWeek", "lastWeek", "nextMonth", "thisMonth", "lastMonth", "nextQuarter", "thisQuarter",
    "lastQuarter", "nextYear", "thisYear", "lastYear", "yearToDate", "Q1", "Q2", "Q3", "Q4", "M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8",
    "M9", "M10", "M11", "M12",
];
/// `xlTopCount` and those after it.
const TOPS: [(PivotTop, bool); 6] = [
    (PivotTop::Items, false), (PivotTop::Items, true), (PivotTop::Percent, false), (PivotTop::Percent, true), (PivotTop::Sum, false), (PivotTop::Sum, true),
];
const FIRST_VALUE: usize = 7;
const FIRST_LABEL: usize = 15;
const FIRST_DATE: usize = 29;
const FIRST_PERIOD: usize = 37;

/// `xlAutomatic` and `xlManual`, `xlTop` and `xlBottom`.
const AUTOMATIC: i32 = -4105;
const MANUAL: i32 = -4135;
const TOP: i32 = -4160;
const BOTTOM: i32 = -4107;

fn bad_value() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

fn filter_type(kind: &PivotFilterKind) -> Option<usize> {
    let place = |tests: &[PivotTest], first: usize, test: PivotTest| tests.iter().position(|known| *known == test).map(|place| place + first);
    match kind {
        PivotFilterKind::Top { by, smallest, .. } => TOPS.iter().position(|top| *top == (*by, *smallest)).map(|place| place + 1),
        PivotFilterKind::Value(condition) => place(&VALUE_TESTS, FIRST_VALUE, condition.test),
        PivotFilterKind::Label(condition) => place(&LABEL_TESTS, FIRST_LABEL, condition.test),
        PivotFilterKind::Date(condition) => place(&DATE_TESTS, FIRST_DATE, condition.test),
        PivotFilterKind::Period { period, .. } => PERIODS.iter().position(|known| known == period).map(|place| place + FIRST_PERIOD),
        PivotFilterKind::Unsupported => None,
    }
}

fn number_arg(value: &AutoValue) -> Result<f64, AutoError> {
    match value {
        AutoValue::Date(serial) => Ok(*serial),
        AutoValue::Missing | AutoValue::Empty => Err(bad_value()),
        value => super::report_draw::number(value).map_err(|_| bad_value()),
    }
}

/// The filter that `PivotFilters.Add2(Type, DataField, Value1, Value2, Order, Name, Description, MemberPropertyField,
/// WholeDayFilter)` names.
fn asked_filter(host: &HostState, kind: i64, call: &Call<'_>) -> Result<PivotFilterKind, AutoError> {
    let given = |place: usize| !matches!(call.arg(place), AutoValue::Missing | AutoValue::Empty);
    let kind = usize::try_from(kind).map_err(|_| bad_value())?;
    let condition = |test: PivotTest, read: &dyn Fn(&AutoValue) -> Result<String, AutoError>, whole_days: bool| {
        Ok::<_, AutoError>(PivotCondition {
            test,
            operand: if given(2) { read(call.arg(2))? } else { return Err(bad_value()) },
            upper: match (test.is_range(), given(3)) {
                (true, true) => Some(read(call.arg(3))?),
                (true, false) => return Err(bad_value()),
                (false, _) => None,
            },
            whole_days,
        })
    };
    let number = |value: &AutoValue| number_arg(value).map(|number| number.to_string());
    Ok(match kind {
        1..FIRST_VALUE => {
            let (by, smallest) = TOPS[kind - 1];
            let amount = number_arg(call.arg(2))?;
            let fits = match by {
                PivotTop::Items => amount.fract() == 0.0 && (1.0..=2_147_483_647.0).contains(&amount),
                PivotTop::Percent => (0.0..=100.0).contains(&amount),
                PivotTop::Sum => true,
            };
            if !fits {
                return Err(bad_value());
            }
            PivotFilterKind::Top { by, smallest, amount: amount.to_string() }
        }
        FIRST_VALUE..FIRST_LABEL => PivotFilterKind::Value(condition(VALUE_TESTS[kind - FIRST_VALUE], &number, false)?),
        FIRST_LABEL..FIRST_DATE => {
            PivotFilterKind::Label(condition(LABEL_TESTS[kind - FIRST_LABEL], &super::pivot_macros::label_arg, false)?)
        }
        FIRST_DATE..FIRST_PERIOD => {
            let whole = !matches!(call.arg(8), AutoValue::Missing | AutoValue::Empty) && geometry::boolean(call.arg(8))?;
            let date = |value: &AutoValue| {
                let serial = match value.as_text() {
                    Some(text) => crate::pivot_filter::typed_date(host, &text).ok_or_else(bad_value)?,
                    None => number_arg(value)?,
                };
                Ok(if whole { serial.floor() } else { serial }.to_string())
            };
            PivotFilterKind::Date(condition(DATE_TESTS[kind - FIRST_DATE], &date, whole)?)
        }
        FIRST_PERIOD.. => {
            let period = PERIODS.get(kind - FIRST_PERIOD).ok_or_else(bad_value)?;
            PivotFilterKind::Period { period: (*period).to_owned(), days: None }
        }
        _ => return Err(bad_value()),
    })
}

/// The filter by the largest or smallest totals that `AutoShow` makes.
fn auto_show(table: &PivotTable, field: u32) -> Option<(&PivotFilter, bool, &str)> {
    table.filters.iter().filter(|filter| filter.field == field).find_map(|filter| match &filter.kind {
        PivotFilterKind::Top { by: PivotTop::Items, smallest, amount } => Some((filter, *smallest, amount.as_str())),
        _ => None,
    })
}

/// The lines of an axis that are no grand total, by their places.
fn plain(items: &[PivotAxisItem]) -> Vec<u32> {
    (0..items.len() as u32).filter(|&at| items[at as usize].kind != "grand").collect()
}

/// The parts of a PivotTable that hold no numbers of their own: the place of its first value, and of its column labels.
struct Places<'a> {
    table: &'a PivotTable,
    header: u32,
    row: u32,
    column: u32,
}

impl<'a> Places<'a> {
    fn of(table: &'a PivotTable) -> Option<Self> {
        let number = |name: &str| table.location.get(name)?.parse().ok();
        (!table.collapsed && !table.is_frame())
            .then(|| Some(Self { table, header: number("firstHeaderRow")?, row: number("firstDataRow")?, column: number("firstDataCol")? }))?
    }

    fn area(&self, rows: (u32, u32), columns: (u32, u32)) -> Option<GridArea> {
        let first = self.table.area.first();
        let at = |row, column| CellKey::new(first.sheet(), first.row() + row, first.column() + column).ok();
        GridArea::new(at(rows.0, columns.0)?, at(rows.1, columns.1)?).ok()
    }

    /// The cells where these lines of the rows and of the columns cross, as few areas as there are. Areas go down first.
    fn crossing(&self, rows: &[u32], columns: &[u32]) -> Vec<GridArea> {
        let runs = |lines: &[u32]| {
            let mut runs: Vec<(u32, u32)> = Vec::new();
            for &line in lines {
                match runs.last_mut() {
                    Some(run) if run.1 + 1 == line => run.1 = line,
                    _ => runs.push((line, line)),
                }
            }
            runs
        };
        let rows = runs(rows);
        runs(columns).into_iter().flat_map(|columns| rows.iter().filter_map(move |rows| self.area(*rows, columns))).collect()
    }

    fn values(&self, rows: Vec<u32>, columns: Vec<u32>) -> Vec<GridArea> {
        let from = |first: u32, lines: Vec<u32>| lines.into_iter().map(|line| line + first).collect::<Vec<_>>();
        self.crossing(&from(self.row, rows), &from(self.column, columns))
    }

    /// `PivotField.LabelRange`, or its `DataRange`: the items of a field, or the values of a value field.
    fn field(&self, key: PivotFieldKey, label: bool) -> Option<Vec<GridArea>> {
        let table = self.table;
        let axis = match key {
            PivotFieldKey::Source(field) => field as i32,
            PivotFieldKey::Values => -2,
            PivotFieldKey::Data(place) => return self.value_field(place, label),
        };
        if let Some(level) = table.row_fields.iter().position(|field| *field == axis) {
            let column = *row_label_columns(table).get(level)?;
            return Some(if label {
                vec![self.area((self.row.checked_sub(1)?, self.row - 1), (column, column))?]
            } else {
                let rows: Vec<_> = plain(&table.row_items).into_iter().map(|row| row + self.row).collect();
                self.crossing(&rows, &[column])
            });
        }
        if let Some(level) = table.column_fields.iter().position(|field| *field == axis) {
            let level = level as u32;
            return Some(if label {
                vec![self.area((0, 0), (self.column + level, self.column + level))?]
            } else {
                let columns: Vec<_> = plain(&table.col_items).into_iter().map(|column| column + self.column).collect();
                self.crossing(&[self.header + level], &columns)
            });
        }
        None
    }

    fn value_field(&self, place: u32, label: bool) -> Option<Vec<GridArea>> {
        let table = self.table;
        if let Some(level) = table.row_fields.iter().position(|field| *field == -2) {
            // Beside the names of the values in the rows, without the subtotals.
            let rows: Vec<_> = plain(&table.row_items).into_iter().filter(|&at| {
                let line = &table.row_items[at as usize];
                line.kind == "data" && line.data_index == place && (line.repeat as usize..line.repeat as usize + line.indexes.len()).contains(&level)
            }).collect();
            return Some(if label {
                self.crossing(&rows.iter().map(|row| row + self.row).collect::<Vec<_>>(), &[*row_label_columns(table).get(level)?])
            } else {
                self.values(rows, if table.column_fields.is_empty() { vec![0] } else { plain(&table.col_items) })
            });
        }
        let mine = |items: &[PivotAxisItem]| plain(items).into_iter().filter(|&at| items[at as usize].data_index == place).collect::<Vec<_>>();
        let level = table.column_fields.iter().position(|field| *field == -2);
        if table.data_fields.len() > 1 && level.is_none() {
            return None;
        }
        // Without fields in the columns the one column of values is the grand total's own.
        let columns = if table.column_fields.is_empty() { vec![0] } else { mine(&table.col_items) };
        if !label {
            return Some(self.values(plain(&table.row_items), columns));
        }
        let columns: Vec<_> = columns.into_iter().map(|column| column + self.column).collect();
        match level {
            Some(level) => Some(self.crossing(&[self.header + level as u32], &columns)),
            None if table.column_fields.is_empty() => Some(self.crossing(&[self.row.checked_sub(1)?], &columns)),
            None => Some(vec![self.area((0, 0), (0, 0))?]),
        }
    }

    /// `PivotItem.LabelRange`, or its `DataRange`: the values of the item without the grand totals.
    fn item(&self, field: u32, place: u32, label: bool) -> Option<Vec<GridArea>> {
        let table = self.table;
        let shown = |items: &'a [PivotAxisItem], level: usize| {
            plain(items).into_iter().filter(move |&at| items[at as usize].kind == "data" && path(items, at as usize).and_then(|path| path.get(level).copied()) == Some(place))
        };
        if let Some(level) = table.row_fields.iter().position(|own| *own == field as i32) {
            let begins = |at: &u32| {
                let line = &table.row_items[*at as usize];
                (line.repeat as usize..line.repeat as usize + line.indexes.len()).contains(&level)
            };
            let on = |name: &str| table.fields.get(field as usize).is_some_and(|field| flag(field.attributes.get(name), true));
            // In compact form an item is its own line; in the others all the lines beside its label are its own
            // (Excel 16.0.20729, dc-2y7n7.1).
            let compact = on("compact") && on("outline");
            let rows: Vec<_> = shown(&table.row_items, level).filter(|at| !compact || begins(at)).collect();
            if label {
                let column = *row_label_columns(table).get(level)?;
                return Some(self.crossing(&rows.iter().map(|row| row + self.row).collect::<Vec<_>>(), &[column]));
            }
            // Without its subtotal on top an outer item in compact form has no values beside its label.
            return (level + 1 == table.row_fields.len() || !compact || on("subtotalTop") && on("defaultSubtotal"))
                .then(|| self.values(rows, if table.column_fields.is_empty() { vec![0] } else { plain(&table.col_items) }));
        }
        let level = table.column_fields.iter().position(|own| *own == field as i32)?;
        let columns: Vec<_> = shown(&table.col_items, level).collect();
        Some(if label {
            self.crossing(&[self.header + level as u32], &columns.iter().map(|column| column + self.column).collect::<Vec<_>>())
        } else {
            self.values(plain(&table.row_items), columns)
        })
    }
}

/// The name of a report filter, or the cell with its item.
fn page_cell(table: &PivotTable, field: u32, item: bool) -> Option<GridArea> {
    let index = table.page_fields.iter().position(|page| page.field == field)?;
    let (places, (rows, _)) = table.page_places(table.page_fields.len() as u32);
    let (row, column) = places[index];
    let first = table.area.first();
    let at = CellKey::new(first.sheet(), (first.row() + row).checked_sub(rows + 1)?, first.column() + column * 3 + u32::from(item)).ok()?;
    Some(GridArea::cell(at))
}

/// `DataLabelRange`: the names of the value fields over the values.
fn data_labels(table: &PivotTable) -> Option<Vec<GridArea>> {
    if table.data_fields.is_empty() {
        return None;
    }
    let places = Places::of(table)?;
    let last = table.area.last().column() - table.area.first().column();
    if let Some(level) = table.row_fields.iter().position(|field| *field == -2) {
        let column = *row_label_columns(table).get(level)?;
        return Some(vec![places.area((places.row.checked_sub(1)?, table.area.last().row() - table.area.first().row()), (column, column))?]);
    }
    if table.data_fields.len() == 1 && !table.column_fields.is_empty() {
        return Some(vec![places.area((0, 0), (0, 0))?]);
    }
    if table.column_fields.is_empty() || table.column_fields.last() == Some(&-2) {
        return Some(vec![places.area((places.row.checked_sub(1)?, places.row - 1), (places.column, last))?]);
    }
    None
}

impl WorkbookAutomation {
    /// Whether the field is one of the records, and not a value field or Values.
    pub(super) fn is_source(target: &ObjectRef) -> Result<bool, AutoError> {
        Ok(matches!(Self::report_key(target)?.2, ReportItem::PivotField(_, PivotFieldKey::Source(_))))
    }

    pub(super) fn register_pivot_members(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        Self::register_pivot_table_members(handlers);
        Self::register_pivot_filters(handlers);

        for (member, _, _) in FIELD_FLAGS {
            handlers.on("PivotField", member, Get, |m, t, c| {
                let (_, attribute, default) = super::pivot_macros::named(FIELD_FLAGS, c, |entry| entry.0)?;
                m.read_field(t, c, |_, table, _, key| match key {
                    PivotFieldKey::Source(field) => Ok(AutoValue::Bool(flag(table.fields.get(field as usize).ok_or_else(gone)?.attributes.get(attribute), default))),
                    PivotFieldKey::Values if attribute == "showDropDowns" => Ok(AutoValue::Bool(true)),
                    _ => Err(unable(c, "PivotField")),
                })
            });
            handlers.on("PivotField", member, Put, |m, t, c| {
                let (_, attribute, default) = super::pivot_macros::named(FIELD_FLAGS, c, |entry| entry.0)?;
                let on = boolean_arg(c)?;
                m.edit_field(t, c, |host, table, _, key| {
                    let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                    if flag(table.fields.get(field as usize).ok_or_else(gone)?.attributes.get(attribute), default) == on {
                        return Ok(Vec::new());
                    }
                    super::pivot_macros::relayout(host, table, |table| set_flag(&mut table.fields[field as usize].attributes, attribute, on, default)).map_err(refused(c))
                })
            });
        }
        handlers.on("PivotField", "SubtotalName", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
            Ok(AutoValue::text(table.fields.get(field as usize).and_then(|field| field.attributes.get("subtotalCaption")).map_or("", String::as_str)))
        }));
        handlers.on("PivotField", "DatabaseSort", Get, |m, t, c| m.read_field(t, c, |_, _, _, key| match key {
            PivotFieldKey::Source(_) => Ok(AutoValue::Bool(false)),
            _ => Err(unable(c, "PivotField")),
        }));
        for member in ["TotalLevels", "GroupLevel"] {
            handlers.on("PivotField", member, Get, |m, t, c| m.read_field(t, c, |_, _, cache, key| match key {
                PivotFieldKey::Values => Ok(NOT_AVAILABLE),
                PivotFieldKey::Source(field) if cache.fields.get(field as usize).is_some_and(|field| field.group.is_some()) => {
                    Err(AutoError::not_modelled(format!("{} of a grouped field", c.label()), OWNER))
                }
                _ => Ok(AutoValue::I4(1)),
            }));
        }
        // They belong to PivotTables of an OLAP source.
        for member in ["SourceCaption", "CurrentPageName", "StandardFormula", "ShowDetail", "DrilledDown", "Hidden"] {
            handlers.on("PivotField", member, Get, |m, t, c| m.read_field(t, c, |_, _, _, _| Err(unable(c, "PivotField"))));
        }
        handlers.on("PivotField", "ShowingInAxis", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| {
            Ok(AutoValue::Bool(orientation(table, key).0 != 0))
        }));
        handlers.on("PivotField", "AllItemsVisible", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
            let hidden = table.fields.get(field as usize).is_some_and(|field| field.items.iter().any(|item| item.hidden))
                || table.filters.iter().any(|filter| filter.field == field)
                || table.page_fields.iter().any(|page| page.field == field && page.selected_item.is_some());
            Ok(AutoValue::Bool(!hidden))
        }));
        for member in ["AutoShowType", "AutoShowRange", "AutoShowCount", "AutoShowField"] {
            handlers.on("PivotField", member, Get, |m, t, c| m.read_field(t, c, |_, table, cache, key| {
                let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                let shown = auto_show(table, field);
                Ok(match c.member.name.as_str() {
                    "AutoShowType" => AutoValue::I4(if shown.is_some() { AUTOMATIC } else { MANUAL }),
                    "AutoShowRange" => AutoValue::I4(if shown.is_some_and(|shown| shown.1) { BOTTOM } else { TOP }),
                    "AutoShowCount" => AutoValue::I4(shown.and_then(|shown| shown.2.parse().ok()).unwrap_or(10)),
                    _ => AutoValue::text(&shown.and_then(|shown| shown.0.measure).and_then(|measure| name_of(table, cache, PivotFieldKey::Data(measure))).unwrap_or_default()),
                })
            }));
        }
        handlers.on("PivotField", "AutoShow", Method, Self::pivot_auto_show);
        for member in ["LabelRange", "DataRange"] {
            handlers.on("PivotField", member, Get, |m, t, c| {
                let label = c.member.name == "LabelRange";
                let ReportItem::PivotField(_, key) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                m.pivot_areas(t, c, "PivotField", |table| {
                    if let PivotFieldKey::Source(field) = key && let Some(area) = page_cell(table, field, !label) {
                        return Ok(Some(vec![area]));
                    }
                    Ok(Places::of(table).and_then(|places| places.field(key, label)))
                })
            });
            handlers.on("PivotItem", member, Get, |m, t, c| {
                let label = c.member.name == "LabelRange";
                let ReportItem::PivotItem(_, field, item) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                m.pivot_areas(t, c, "PivotItem", |table| {
                    let on_axis = table.row_fields.iter().chain(&table.column_fields).any(|own| *own == field as i32);
                    let Some(place) = item.filter(|_| on_axis).and_then(|item| super::pivot_macros::place_of(table, field, item)) else { return Ok(None) };
                    let areas = Places::of(table).and_then(|places| places.item(field, place as u32, label));
                    if areas.is_none() && !label {
                        return Err(AutoError::not_modelled(format!("{} of an outer item with its subtotal below or off", c.label()), OWNER));
                    }
                    Ok(areas)
                })
            });
        }
        handlers.on("PivotItem", "IsCalculated", Get, |m, t, c| m.read_item(t, c, |(host, table), item| {
            let ReportItem::PivotItem(_, field, _) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            let number = super::pivot_macros::number_of(table, field, item.0);
            Ok(AutoValue::Bool(cache_of(host, table)?.calculated_items.iter().any(|own| own.field == field && Some(own.item) == number)))
        }));
        handlers.on("PivotItem", "RecordCount", Get, |m, t, c| m.read_item(t, c, |(host, table), item| {
            let ReportItem::PivotItem(_, field, _) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            let number = super::pivot_macros::number_of(table, field, item.0).ok_or_else(gone)?;
            let cache = cache_of(host, table)?;
            let saved = cache.fields.get(field as usize).ok_or_else(gone)?;
            let snapshot = cache.snapshot.as_ref().filter(|_| saved.group.is_none())
                .ok_or_else(|| AutoError::not_modelled("PivotItem.RecordCount of a grouped field or without the records", OWNER))?;
            let value = saved.items.get(number as usize);
            let count = snapshot.records.iter().filter(|record| match record.get(field as usize) {
                Some(calc_doc_model::pivot::PivotItem::Index(at)) => *at == number,
                own => own.is_some() && own == value,
            }).count();
            Ok(AutoValue::I4(i32::try_from(count).unwrap_or(i32::MAX)))
        }));
    }

    fn register_pivot_table_members(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Put};
        for member in ["Value", "_Default"] {
            handlers.on("PivotTable", member, Get, |m, t, _| m.invoke_named(t, "Name", Get, &[]));
        }
        handlers.on("PivotTable", "GetPivotData", InvokeKind::Method, Self::get_pivot_data);
        handlers.on("PivotTable", "CacheIndex", Get, |m, t, c| m.read_table(t, c, |meta, table| Ok(AutoValue::I4(cache_index(meta, table.cache_id)))));
        for interface in ["PivotTable", "PivotCache"] {
            handlers.on(interface, "Version", Get, |m, t, c| {
                // One that was made here is as new as Excel's own.
                let read = |attributes: &std::collections::BTreeMap<String, String>, name: &str| {
                    Ok(AutoValue::I4(attributes.get(name).and_then(|version| version.parse().ok()).unwrap_or(8)))
                };
                if matches!(t.key, ObjectKey::Report { .. }) {
                    m.read_table(t, c, |_, table| read(&table.attributes, "updatedVersion"))
                } else {
                    m.read_cache(t, c, |_, cache| read(&cache.attributes, "refreshedVersion"))
                }
            });
        }
        for member in ["OptimizeCache", "BackgroundQuery"] {
            handlers.on("PivotCache", member, Get, |m, t, c| m.read_cache(t, c, |_, _| Ok(AutoValue::Bool(false))));
        }
        for member in ["SmallGrid", "Hidden"] {
            handlers.on("PivotTable", member, Get, |m, t, c| m.read_table(t, c, |_, _| Ok(AutoValue::Bool(false))));
        }
        for member in ["TableStyle", "PageFieldStyle", "VacatedStyle"] {
            handlers.on("PivotTable", member, Get, |m, t, c| m.read_table(t, c, |_, _| Ok(AutoValue::text(""))));
        }
        for member in ["AlternativeText", "Summary"] {
            // The words of a table that a file holds are kept with it, and not read.
            handlers.on("PivotTable", member, Get, |m, t, c| m.read_table(t, c, |_, table| if table.part.contains("dnaPivot") {
                Ok(AutoValue::text(""))
            } else {
                Err(AutoError::not_modelled(format!("{} of a PivotTable of the file", c.label()), OWNER))
            }));
        }
        handlers.on("PivotTable", "LayoutRowDefault", Get, |m, t, c| m.read_table(t, c, |_, _| Ok(AutoValue::I4(0))));
        // Excel can't read them of a PivotTable without an OLAP source, or while it isn't selected.
        for member in ["InnerDetail", "SelectionMode", "DisplayEmptyRow", "DisplayEmptyColumn"] {
            handlers.on("PivotTable", member, Get, |m, t, c| m.read_table(t, c, |_, _| Err(unable(c, "PivotTable"))));
        }
        for member in ["DisplayEmptyRow", "DisplayEmptyColumn"] {
            handlers.on("PivotTable", member, Put, |m, t, c| m.read_table_any(t, |_, _| Err(unable(c, "PivotTable"))));
        }
        handlers.on("PivotTable", "EnableFieldList", Get, |m, t, c| m.read_table(t, c, |_, table| {
            Ok(AutoValue::Bool(!flag(table.attributes.get("disableFieldList"), false)))
        }));
        handlers.on("PivotTable", "EnableFieldList", Put, |m, t, c| {
            let on = boolean_arg(c)?;
            m.set_table(t, c, |table| flag(table.attributes.get("disableFieldList"), false) == on, |table| {
                set_flag(&mut table.attributes, "disableFieldList", !on, false);
            })
        });
        for (interface, member) in [("PivotTable", "RefreshName"), ("PivotTable", "RefreshDate"), ("PivotCache", "RefreshName"), ("PivotCache", "RefreshDate")] {
            handlers.on(interface, member, Get, |m, t, c| {
                let read = |cache: &calc_doc_model::pivot::PivotCache| if c.member.name == "RefreshName" {
                    Ok(AutoValue::text(cache.attributes.get("refreshedBy").map_or("", String::as_str)))
                } else {
                    let date = cache.attributes.get("refreshedDate").and_then(|date| date.parse().ok());
                    date.map(AutoValue::Date).ok_or_else(|| AutoError::not_modelled(format!("{} of records that were read here", c.label()), OWNER))
                };
                if matches!(t.key, ObjectKey::Report { .. }) {
                    m.read_table(t, c, |meta, table| read(meta.model.definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(gone)?))
                } else {
                    m.read_cache(t, c, |_, cache| read(cache))
                }
            });
        }
        handlers.on("PivotTable", "DataLabelRange", Get, |m, t, c| m.pivot_areas(t, c, "PivotTable", |table| {
            let labels = data_labels(table);
            if labels.is_none() && !table.data_fields.is_empty() {
                return Err(AutoError::not_modelled("PivotTable.DataLabelRange of this arrangement", OWNER));
            }
            Ok(labels)
        }));
        handlers.on("PivotTable", "PageRangeCells", Get, |m, t, c| {
            m.pivot_areas(t, c, "PivotTable", |table| Ok(super::pivot_macros::page_range(table).map(|area| vec![area])))
        });
    }

    /// `PivotTable.GetPivotData(DataField, Field1, Item1, ...)`: the cell that GETPIVOTDATA reads.
    fn get_pivot_data(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let refusal = || AutoError::excel(1004, "Application-defined or object-defined error");
        let given = call.args.iter().rposition(|arg| !arg.is_missing()).map_or(0, |last| last + 1);
        let (Some(measure), rest) = (call.args[..given].first(), call.args[..given].get(1..).unwrap_or_default()) else {
            return Err(AutoError::not_modelled("PivotTable.GetPivotData without a value field", OWNER));
        };
        if !rest.len().is_multiple_of(2) {
            return Err(refusal());
        }
        let measure = super::pivot_macros::label_arg(measure)?;
        let mut filters = Vec::new();
        for pair in rest.chunks(2) {
            let item = match &pair[1] {
                AutoValue::Date(serial) => CalcValue::number(*serial),
                value => match value.as_text() {
                    Some(text) => CalcValue::text(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())),
                    None => CalcValue::number(super::report_draw::number(value)?),
                },
            };
            filters.push((super::pivot_macros::label_arg(&pair[0])?, item));
        }
        let mut found = None;
        self.read_table_any(target, |meta, table| {
            let corner = GridArea::cell(table.area.first());
            let cache = meta.model.definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(gone)?;
            let named = |field: &calc_doc_model::pivot::PivotDataField| field.name.as_ref().into_iter()
                .chain(cache.fields.get(field.field as usize).map(|field| &field.name))
                .any(|name| calc_value::workbook_names_equal(name, &measure));
            if !table.data_fields.iter().any(named) {
                return Err(refusal());
            }
            found = Some(match calc_engine::pivot::data_cell(meta.model.definitions().pivots(), &measure, &[corner], &filters) {
                calc_fml::PivotLookup::Cell(at) => GridArea::cell(at),
                calc_fml::PivotLookup::NotModelled => return Err(AutoError::not_modelled("PivotTable.GetPivotData of this PivotTable", OWNER)),
                _ => return Err(refusal()),
            });
            Ok(AutoValue::Empty)
        })?;
        let area = found.ok_or_else(gone)?;
        self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells))
    }

    /// The range that `pick` finds of the PivotTable that `target` is or belongs to; nothing is Excel's own refusal.
    fn pivot_areas(
        &self, target: &ObjectRef, call: &Call<'_>, class: &str, mut pick: impl FnMut(&PivotTable) -> Result<Option<Vec<GridArea>>, AutoError>,
    ) -> Reply {
        let mut areas = Vec::new();
        self.read_table(target, call, |_, table| {
            areas = pick(table)?.filter(|areas| !areas.is_empty()).ok_or_else(|| unable(call, class))?;
            Ok(AutoValue::Empty)
        })?;
        let reference = ReferenceLike::from_areas(areas.clone()).map_err(|_| gone())?;
        self.with_target(target, |access, _| self.acquire(access, &reference, RangeAxis::Cells))
    }

    // --- filters by labels and values --------------------------------------------------------

    fn register_pivot_filters(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method};
        handlers.on("PivotField", "PivotFilters", Get, |m, t, c| {
            let (workbook, sheet, ReportItem::PivotField(part, key)) = Self::report_key(t)? else { return Err(geometry::type_mismatch()) };
            m.read_table(t, c, |_, _| match key {
                PivotFieldKey::Source(field) => Ok(report::report(workbook, sheet, "PivotFilters", ReportItem::PivotFilters(part.clone(), field))),
                _ => Err(unable(c, "PivotField")),
            })
        });
        handlers.on("PivotFilters", "Count", Get, |m, t, c| {
            let ReportItem::PivotFilters(_, field) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            m.read_table(t, c, |_, table| Ok(AutoValue::I4(table.filters.iter().filter(|filter| filter.field == field).count() as i32)))
        });
        for member in ["Item", "_Default"] {
            handlers.on("PivotFilters", member, Get, |m, t, c| {
                let (workbook, sheet, ReportItem::PivotFilters(part, field)) = Self::report_key(t)? else { return Err(geometry::type_mismatch()) };
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let index = usize::try_from(geometry::integer(index)? - 1).map_err(|_| AutoError::excel(9, "Subscript out of range"))?;
                m.read_table_any(t, |_, table| {
                    let filter = table.filters.iter().filter(|filter| filter.field == field).nth(index).ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                    Ok(report::report(workbook, sheet, "PivotFilter", ReportItem::PivotFilter(part.clone(), field, filter.id)))
                })
            });
        }
        handlers.on("PivotFilters", "Add", Method, Self::add_pivot_filter);
        handlers.on("PivotFilters", "Add2", Method, Self::add_pivot_filter);

        handlers.on("PivotFilter", "FilterType", Get, |m, t, c| m.read_filter(t, c, |_, _, filter| {
            filter_type(&filter.kind).map(|kind| AutoValue::I4(kind as i32)).ok_or_else(|| AutoError::not_modelled("PivotFilter.FilterType of an unread filter", OWNER))
        }));
        handlers.on("PivotFilter", "Active", Get, |m, t, c| m.read_filter(t, c, |_, _, _| Ok(AutoValue::Bool(true))));
        // Only the filters by values stand in an order.
        handlers.on("PivotFilter", "Order", Get, |m, t, c| m.read_filter(t, c, |_, table, filter| {
            let place = table.filters.iter().filter(|other| other.field == filter.field && other.measure.is_some()).position(|other| other.id == filter.id);
            Ok(AutoValue::I4(place.map_or(-1, |place| place as i32 + 1)))
        }));
        for member in ["Value1", "Value2"] {
            handlers.on("PivotFilter", member, Get, |m, t, c| m.read_filter(t, c, |_, _, filter| {
                let number = |text: &str| text.parse().map(AutoValue::R8).unwrap_or_else(|_| AutoValue::text(text));
                let second = c.member.name == "Value2";
                let of = |condition: &PivotCondition| if second { condition.upper.clone() } else { Some(condition.operand.clone()) };
                match &filter.kind {
                    PivotFilterKind::Label(condition) => of(condition).map(|text| AutoValue::text(&text)),
                    PivotFilterKind::Value(condition) => of(condition).map(|text| number(&text)),
                    PivotFilterKind::Date(condition) => of(condition).and_then(|text| text.parse().ok()).map(AutoValue::Date),
                    PivotFilterKind::Top { amount, .. } => (!second).then(|| number(amount)),
                    _ => None,
                }.ok_or_else(|| unable(c, "PivotFilter"))
            }));
        }
        handlers.on("PivotFilter", "WholeDayFilter", Get, |m, t, c| m.read_filter(t, c, |_, _, filter| {
            Ok(AutoValue::Bool(matches!(&filter.kind, PivotFilterKind::Date(condition) if condition.whole_days)))
        }));
        for member in ["DataField", "PivotField"] {
            handlers.on("PivotFilter", member, Get, |m, t, c| {
                let (workbook, sheet, ReportItem::PivotFilter(part, field, _)) = Self::report_key(t)? else { return Err(geometry::type_mismatch()) };
                m.read_filter(t, c, |_, _, filter| {
                    let key = if c.member.name == "PivotField" { PivotFieldKey::Source(field) } else {
                        PivotFieldKey::Data(filter.measure.ok_or_else(|| unable(c, "PivotFilter"))?)
                    };
                    Ok(report::report(workbook, sheet, "PivotField", ReportItem::PivotField(part.clone(), key)))
                })
            });
        }
        handlers.on("PivotFilter", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let ReportItem::PivotFilter(_, field, id) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            m.edit_table(t, c, |host, table| {
                table.filters.iter().find(|filter| filter.id == id).ok_or_else(gone)?;
                crate::pivot_filter::change_filters(host, table, field as usize, |filter| filter.id != id, None).map_err(refused(c))
            })
        });
    }

    fn read_filter(&self, target: &ObjectRef, call: &Call<'_>, mut read: impl FnMut(&BookView, &PivotTable, &PivotFilter) -> Reply) -> Reply {
        let ReportItem::PivotFilter(_, field, id) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        self.read_table(target, call, |meta, table| {
            read(meta, table, table.filters.iter().find(|filter| filter.field == field && filter.id == id).ok_or_else(gone)?)
        })
    }

    fn add_pivot_filter(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 9 {
            return Err(geometry::bad_count());
        }
        let (workbook, sheet, ReportItem::PivotFilters(part, field)) = Self::report_key(target)? else { return Err(geometry::type_mismatch()) };
        if [4, 5, 6, 7].iter().any(|&place| !matches!(call.arg(place), AutoValue::Missing | AutoValue::Empty)) {
            return Err(AutoError::not_modelled(format!("{} with an order, a name or a member property", call.label()), OWNER));
        }
        let kind = geometry::integer(call.arg(0))?;
        let mut id = 0;
        self.edit_table(target, call, |host, table| {
            let filter = asked_filter(host, kind, call)?;
            let measure = match &filter {
                PivotFilterKind::Value(_) | PivotFilterKind::Top { .. } => Some(self.measure_arg(host, table, call.arg(1))?),
                _ => None,
            };
            id = table.filters.iter().map(|filter| filter.id).max().unwrap_or(0) + 1;
            crate::pivot_filter::add_filter(host, table, field as usize, measure, filter).map_err(refused(call))
        })?;
        self.read_table_any(target, |_, table| {
            let filter = table.filters.iter().rfind(|filter| filter.field == field && filter.id <= id).ok_or_else(gone)?;
            Ok(report::report(workbook, sheet, "PivotFilter", ReportItem::PivotFilter(part.clone(), field, filter.id)))
        })
    }

    /// The value field that an argument names, by its place.
    fn measure_arg(&self, host: &HostState, table: &PivotTable, value: &AutoValue) -> Result<u32, AutoError> {
        let found = match value {
            AutoValue::Object(ObjectRef { key: ObjectKey::Report { item: ReportItem::PivotField(part, key), .. }, .. }) => (*part == table.part).then_some(*key),
            AutoValue::Missing | AutoValue::Empty => None,
            value => find_field(table, cache_of(host, table)?, PivotFieldSet::Data, value),
        };
        match found {
            Some(PivotFieldKey::Data(place)) => Ok(place),
            _ => Err(bad_value()),
        }
    }

    /// `PivotField.AutoShow(Type, Range, Count, Field)`: the first or last items by a value field, or all.
    fn pivot_auto_show(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 4 {
            return Err(geometry::bad_count());
        }
        let failed = || AutoError::excel(1004, "AutoShow method of PivotField class failed");
        let on = match geometry::integer(call.arg(0))? as i32 {
            AUTOMATIC => true,
            MANUAL => false,
            _ => return Err(failed()),
        };
        let smallest = match geometry::integer(call.arg(1))? as i32 {
            TOP => false,
            BOTTOM => true,
            _ => return Err(failed()),
        };
        let count = geometry::integer(call.arg(2))?;
        if !(1..=2_147_483_647).contains(&count) {
            return Err(failed());
        }
        self.edit_field(target, call, |host, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Err(failed()) };
            if !on {
                let Some((shown, ..)) = auto_show(table, field) else { return Ok(Vec::new()) };
                let id = shown.id;
                return crate::pivot_filter::change_filters(host, table, field as usize, |filter| filter.id != id, None).map_err(refused(call));
            }
            let measure = self.measure_arg(host, table, call.arg(3)).map_err(|_| failed())?;
            let filter = PivotFilterKind::Top { by: PivotTop::Items, smallest, amount: count.to_string() };
            crate::pivot_filter::add_filter(host, table, field as usize, Some(measure), filter).map_err(refused(call))
        })
    }
}
