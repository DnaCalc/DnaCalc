//! `Range.AutoFilter`, `Worksheet.AutoFilterMode`, `Worksheet.FilterMode` and `Worksheet.ShowAllData`
//! (dc-oxh8w.43), one handler each, over the host's own AutoFilter command (`WorkbookCommand::AutoFilter`:
//! criteria evaluation, hidden rows and the undo step are the host's). `Range.AutoFilter` with no Field
//! switches the filter on over the range (a single cell: its current region) or off when the sheet has
//! one; with a Field (counted from the filter's first column) it sets that column's criterion, enabling
//! the filter first when there is none. Criteria1 is a number (equals), a text with an optional
//! comparison prefix (`>5`, `<>x`, `=` for blanks, `<>` for non-blanks, wildcards as typed), an array
//! with xlFilterValues, or the item count of xlTop10Items and its three siblings; Criteria2 joins a
//! second comparison by xlAnd or xlOr. A color filter takes the RGB number in Criteria1, an icon filter an `Icon` of
//! `Workbook.IconSets`, a dynamic one an XlDynamicFilterCriteria, and xlFilterValues also dates in Criteria2.
use super::*;
use crate::{
    FilterChange, FilterCriteria, FilterOperator, FilterPredicate, SessionCommand, WorkbookCommand,
};

use calc_object_model::command_bars::SelectedCellFilter;

const OWNER: &str = "dc-oxh8w.43";
const XL_AND: i64 = 1;
const XL_OR: i64 = 2;
const XL_TOP10_ITEMS: i64 = 3;
const XL_BOTTOM10_ITEMS: i64 = 4;
const XL_TOP10_PERCENT: i64 = 5;
const XL_BOTTOM10_PERCENT: i64 = 6;
const XL_FILTER_VALUES: i64 = 7;
const XL_FILTER_CELL_COLOR: i64 = 8;
const XL_FILTER_FONT_COLOR: i64 = 9;
const XL_FILTER_ICON: i64 = 10;
const XL_FILTER_DYNAMIC: i64 = 11;
const XL_FILTER_NO_FILL: i64 = 12;
const XL_FILTER_AUTOMATIC_FONT_COLOR: i64 = 13;
const XL_FILTER_NO_ICON: i64 = 14;

#[derive(Clone, Copy)]
enum FilterField {
    Toggle,
    Relative(i64),
    SelectedCell,
}

enum CriteriaRequest {
    Comparison(Option<FilterCriteria>),
    SelectedColor { fill: bool },
    /// Empty for no fill, or for the automatic font color.
    Color { fill: bool, color: String },
}

fn error_1004() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn refused() -> AutoError {
    super::range_facts::failed("Range", "AutoFilter")
}

/// One comparison from a Criteria argument: the operator prefix of a text, else equality.
fn predicate(value: &AutoValue) -> Result<FilterPredicate, AutoError> {
    let text = match value {
        AutoValue::Text(t) => t.to_string_lossy(),
        AutoValue::R8(n) | AutoValue::Date(n) => n.to_string(),
        AutoValue::R4(n) => n.to_string(),
        AutoValue::I4(n) => n.to_string(),
        AutoValue::I2(n) => n.to_string(),
        AutoValue::Currency(n) => (*n as f64 / 10_000.0).to_string(),
        AutoValue::Bool(true) => "TRUE".to_owned(),
        AutoValue::Bool(false) => "FALSE".to_owned(),
        _ => return Err(geometry::type_mismatch()),
    };
    if !matches!(value, AutoValue::Text(_)) {
        return Ok(FilterPredicate {
            operator: FilterOperator::Equal,
            value: text,
        });
    }
    // Longest prefixes first.
    for (prefix, operator) in [
        ("<>", FilterOperator::NotEqual),
        ("<=", FilterOperator::LessEqual),
        (">=", FilterOperator::GreaterEqual),
        ("<", FilterOperator::Less),
        (">", FilterOperator::Greater),
        ("=", FilterOperator::Equal),
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return Ok(FilterPredicate {
                operator,
                value: rest.to_owned(),
            });
        }
    }
    Ok(FilterPredicate {
        operator: FilterOperator::Equal,
        value: text,
    })
}

impl WorkbookAutomation {
    pub(super) fn register_autofilter(handlers: &mut Handlers<Self>) {
        handlers.on(
            "Range",
            "AutoFilter",
            InvokeKind::Method,
            Self::range_auto_filter,
        );
        handlers.on(
            "Worksheet",
            "AutoFilterMode",
            InvokeKind::Get,
            Self::worksheet_auto_filter_mode,
        );
        handlers.on(
            "Worksheet",
            "AutoFilterMode",
            InvokeKind::Put,
            Self::worksheet_set_auto_filter_mode,
        );
        handlers.on(
            "Worksheet",
            "FilterMode",
            InvokeKind::Get,
            Self::worksheet_filter_mode,
        );
        handlers.on(
            "Worksheet",
            "ShowAllData",
            InvokeKind::Method,
            Self::worksheet_show_all_data,
        );
    }

    /// The groups of dates an array of `level, date, level, date` names: 0 for a whole year, to 5 for a second.
    fn date_groups(value: &AutoValue) -> Result<Vec<Vec<u16>>, AutoError> {
        let AutoValue::Array(array) = value else { return Err(refused()) };
        let mut groups = Vec::new();
        for pair in array.values.chunks(2) {
            let [level, date] = pair else { return Err(refused()) };
            let level = usize::try_from(geometry::integer(level)?).ok().filter(|level| *level <= 5).ok_or_else(refused)?;
            // Dates are written as in the United States, whatever the region.
            let text = match date {
                AutoValue::Text(text) => text.to_string_lossy(),
                AutoValue::Date(serial) => {
                    let (year, month, day) = calc_func::locale::ymd_from_excel_serial(calc_func::locale::DateSystem::System1900, *serial).ok_or_else(refused)?;
                    let seconds = (serial.fract() * 86_400.0).round() as i64;
                    format!("{month}/{day}/{year} {}:{}:{}", seconds / 3600, seconds / 60 % 60, seconds % 60)
                }
                _ => return Err(refused()),
            };
            let mut words = text.split_whitespace();
            let numbers = |word: &str, sign: char| word.split(sign).map(|part| part.parse::<u16>().map_err(|_| refused())).collect::<Result<Vec<_>, _>>();
            let day = numbers(words.next().unwrap_or_default(), '/')?;
            let clock = words.next().map_or(Ok(Vec::new()), |word| numbers(word, ':'))?;
            let [month, date, year] = day[..] else { return Err(refused()) };
            let mut parts = vec![year, month, date];
            parts.extend(clock);
            parts.resize(6, 0);
            parts.truncate(level + 1);
            groups.push(parts);
        }
        Ok(groups)
    }

    fn criterion(call: &Call<'_>) -> Result<Option<CriteriaRequest>, AutoError> {
        use CriteriaRequest::{Color, Comparison};
        let given = |index: usize| !call.arg(index).is_missing() && !matches!(call.arg(index), AutoValue::Empty);
        let icon = |set: &str, index| Ok(Some(Comparison(Some(FilterCriteria::Icon { set: set.to_owned(), index }))));
        match if given(2) { geometry::integer(call.arg(2))? } else { XL_AND } {
            operator @ (XL_FILTER_CELL_COLOR | XL_FILTER_FONT_COLOR) => {
                // -1 is white, and a number that is no color finds nothing.
                let color = match geometry::integer(call.arg(1)).map_err(|_| refused())? {
                    -1 => "FFFFFF".to_owned(),
                    number => super::chart_elements::color_text(&AutoValue::R8(number as f64)).unwrap_or_else(|_| "000000".into()),
                };
                Ok(Some(Color { fill: operator == XL_FILTER_CELL_COLOR, color: format!("#{color}") }))
            }
            operator @ (XL_FILTER_NO_FILL | XL_FILTER_AUTOMATIC_FONT_COLOR) => {
                Ok(Some(Color { fill: operator == XL_FILTER_NO_FILL, color: String::new() }))
            }
            XL_FILTER_ICON => match call.arg(1) {
                AutoValue::Object(ObjectRef { key: ObjectKey::BookPart { part: calc_object_model::BookPart::Icon(set, index), .. }, .. }) => {
                    icon(super::formatting::ICON_SETS[usize::from(*set) - 1], Some(u32::from(*index) - 1))
                }
                _ => Err(refused()),
            },
            // The file needs the name of a set here too; which one does not matter.
            XL_FILTER_NO_ICON => icon("3Arrows", None),
            XL_FILTER_DYNAMIC => {
                if matches!(call.arg(1), AutoValue::Text(_)) {
                    return Err(refused());
                }
                let kind = geometry::integer(call.arg(1)).map_err(|_| refused())?;
                Ok(Some(Comparison(Some(match kind {
                    33 | 34 => FilterCriteria::Average { above: kind == 33, val: None },
                    _ => {
                        let period = usize::try_from(kind - 1).ok().and_then(|at| calc_doc_model::CALENDAR_PERIODS.get(at)).ok_or_else(refused)?;
                        FilterCriteria::Calendar { period: (*period).to_owned(), val: None, max_val: None }
                    }
                }))))
            }
            XL_FILTER_VALUES if given(3) => {
                let (mut values, mut blank) = (Vec::new(), false);
                if let Some(FilterCriteria::Values { values: texts, blank: empty }) = Self::comparison(call)? {
                    (values, blank) = (texts, empty);
                }
                Ok(Some(Comparison(Some(FilterCriteria::Dates { groups: Self::date_groups(call.arg(3))?, values, blank }))))
            }
            _ => Ok(Some(Comparison(Self::comparison(call)?))),
        }
    }

    fn comparison(call: &Call<'_>) -> Result<Option<FilterCriteria>, AutoError> {
        let given = |index: usize| {
            !call.arg(index).is_missing() && !matches!(call.arg(index), AutoValue::Empty)
        };
        let operator = if given(2) {
            geometry::integer(call.arg(2))?
        } else {
            XL_AND
        };
        if !(XL_AND..=XL_FILTER_NO_ICON).contains(&operator) {
            return Err(error_1004());
        }
        if !given(1) {
            // A Field alone shows everything in the column.
            return Ok(None);
        }
        let first = call.arg(1);
        Ok(Some(match operator {
            XL_AND | XL_OR => {
                let mut predicates = vec![predicate(first)?];
                if given(3) {
                    predicates.push(predicate(call.arg(3))?);
                }
                FilterCriteria::Custom {
                    and: operator == XL_AND || predicates.len() == 1,
                    predicates,
                }
            }
            XL_TOP10_ITEMS..=XL_BOTTOM10_PERCENT => {
                let count = match first {
                    AutoValue::Text(t) => t
                        .to_string_lossy()
                        .trim()
                        .parse::<f64>()
                        .map_err(|_| error_1004())?,
                    AutoValue::R8(n) => *n,
                    other => geometry::integer(other)? as f64,
                };
                if !(1.0..=500.0).contains(&count) || count.fract() != 0.0 {
                    return Err(error_1004());
                }
                let percent = operator >= XL_TOP10_PERCENT;
                if percent && count > 100.0 {
                    return Err(error_1004());
                }
                FilterCriteria::Top {
                    top: operator == XL_TOP10_ITEMS || operator == XL_TOP10_PERCENT,
                    percent,
                    value: (count as u32).to_string(),
                }
            }
            _ => {
                let AutoValue::Array(array) = first else {
                    return Err(geometry::type_mismatch());
                };
                let mut values = Vec::new();
                let mut blank = false;
                for item in &array.values {
                    let text = Self::entry_of(item)?;
                    // `=` alone asks for the blank cells, as with one criterion.
                    if text.is_empty() || text == "=" {
                        blank = true;
                    } else {
                        values.push(text);
                    }
                }
                FilterCriteria::Values { values, blank }
            }
        }))
    }

    fn range_auto_filter(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 6 {
            return Err(geometry::bad_count());
        }
        let given = |index: usize| index < call.args.len() && !matches!(call.arg(index), AutoValue::Missing | AutoValue::Empty);
        if given(5) {
            return Err(AutoError::not_modelled("Range.AutoFilter with a field of a data type (SubField)", "dc-3zb90"));
        }
        // Without a field there is no arrow to hide.
        if given(4) && !given(0) {
            return Err(refused());
        }
        let button = if given(4) { geometry::boolean(call.arg(4))? } else { true };
        let (field, criteria) = match call.arg(0) {
            AutoValue::Missing => (FilterField::Toggle, None),
            // Empty counts as 0, which is no field, and a part of a number is cut off (Excel 16.0.20729).
            AutoValue::Empty => return Err(refused()),
            other => {
                let field = match other {
                    AutoValue::R8(number) => geometry::integer(&AutoValue::R8(number.trunc()))?,
                    other => geometry::integer(other)?,
                };
                if field < 1 {
                    return Err(refused());
                }
                (FilterField::Relative(field), Self::criterion(call)?)
            }
        };
        self.apply_range_filter(target, call, field, criteria.unwrap_or(CriteriaRequest::Comparison(None)), button)
    }

    fn apply_range_filter(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        field: FilterField,
        criteria: CriteriaRequest,
        button: bool,
    ) -> Reply {
        // On a protected sheet Excel refuses a macro every Range.AutoFilter (on, off or a criterion), AllowFiltering or
        // not; AllowFiltering is for a person's drop-down arrows. Only UserInterfaceOnly lets it through (ww24/b case 1;
        // mvf1 W4, docs/plan/windows-evidence/mvf1; dc-l74t0, dc-irelq).
        let guard = |session: &HostSession, area: GridArea| {
            self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Sheet, super::protection::protected_command)
        };
        self.mutate_range_guarded(target, call, OWNER, guard, |session, range| {
            let mut area = range.areas()[0];
            let selected = area.first();
            let sheet = area.sheet();
            let definitions = session.host().model().definitions();
            // Cells within a table mean the table: `Range("Sales")` is its rows without the header.
            let table = definitions.tables().iter().find(|table| table.area.contains(area.first()) && table.area.contains(area.last()));
            let existing = table.map_or_else(
                || definitions.auto_filter(sheet),
                |table| table.filter.as_ref(),
            ).map(|filter| filter.area);
            if let Some(table) = table {
                area = crate::filter::table_filter_area(table).ok_or_else(error_1004)?;
            } else if area.cell_count() == 1 && existing.is_none() {
                area = crate::filter::current_region(session.host().model(), area.first());
            }
            // Cells of which only some are a table's have no filter (Excel 16.0.20729).
            if table.is_none() && definitions.tables().iter().any(|table| table.area.intersection(area).is_some()) {
                return Err(refused());
            }
            let change = match field {
                FilterField::Toggle if existing.is_some() => FilterChange::Remove,
                FilterField::Toggle => FilterChange::Enable { area },
                field => {
                    let base = existing.unwrap_or(area);
                    let column = match field {
                        FilterField::Relative(field) if (1..=i64::from(base.column_count())).contains(&field) => {
                            base.first().column() + field as u32 - 1
                        }
                        FilterField::SelectedCell if base.contains(selected) && selected.row() > base.first().row() => {
                            selected.column()
                        }
                        _ => return Err(refused()),
                    };
                    let change = match &criteria {
                        CriteriaRequest::Comparison(criteria) => FilterChange::EnableColumn {
                            area,
                            column,
                            criteria: criteria.clone(),
                        },
                        CriteriaRequest::Color { fill, color } => FilterChange::EnableColor { area, column, cell_color: *fill, color: color.clone() },
                        CriteriaRequest::SelectedColor { fill } => FilterChange::SelectedColor {
                            area: base,
                            at: selected,
                            cell_color: *fill,
                        },
                    };
                    match field {
                        FilterField::Relative(_) => FilterChange::WithButton { column, shown: button, change: Box::new(change) },
                        _ => change,
                    }
                }
            };
            let revision = session.host().revision().get();
            let command = match table {
                Some(table) => WorkbookCommand::TableFilter {
                    sheet,
                    revision,
                    part: table.part.clone(),
                    change,
                },
                None => WorkbookCommand::AutoFilter { sheet, revision, change },
            };
            Ok(SessionCommand::Command(command))
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// Run a Cell context menu filter against the active workbook.
    pub(super) fn execute_selected_cell_filter(&self, call: &Call<'_>, action: SelectedCellFilter) -> Reply {
        let dispatch_get = |target: &ObjectRef, name| {
            let interface = target.interface;
            let member = Descriptor::get().member(interface, name, InvokeKind::Get)
                .ok_or_else(error_1004)?;
            self.invoke(target, &Call { interface, member, args: Vec::new(), lcid: call.lcid })
        };
        let AutoValue::Object(cell) = dispatch_get(&self.application(), "ActiveCell")? else {
            return Err(error_1004());
        };
        let criteria = match action {
            SelectedCellFilter::Value => {
                let value = dispatch_get(&cell, "Value2")?;
                let text = Self::entry_of(&value).map_err(|_| {
                    AutoError::not_modelled("Filter by selected cell for this value", "dc-rclfe")
                })?;
                let blank = text.is_empty();
                let values = if blank { Vec::new() } else { vec![text] };
                CriteriaRequest::Comparison(Some(FilterCriteria::Values { values, blank }))
            }
            SelectedCellFilter::Fill => CriteriaRequest::SelectedColor { fill: true },
            SelectedCellFilter::Font => CriteriaRequest::SelectedColor { fill: false },
        };
        self.apply_range_filter(&cell, call, FilterField::SelectedCell, criteria, true)?;
        Ok(AutoValue::Empty)
    }

    fn worksheet_auto_filter_mode(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let sheet = Self::worksheet_sheet(target)?;
            Ok(AutoValue::Bool(
                meta.model.definitions().auto_filter(sheet).is_some(),
            ))
        })
    }

    fn worksheet_filter_mode(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let sheet = Self::worksheet_sheet(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let filtering = meta
                .model
                .definitions()
                .auto_filter(sheet)
                .is_some_and(|f| !f.columns.is_empty());
            // An in-place AdvancedFilter is a filter too (ww24 e/: FilterMode True, AutoFilterMode False), and so is that of
            // the table around the active cell.
            Ok(AutoValue::Bool(
                filtering
                    || self.in_place_rows(session.host(), sheet).is_some()
                    || Self::table_filtered_at_active_cell(session, sheet).is_some(),
            ))
        })
    }

    /// The table around the active cell, where its filter has a condition (Excel 16.0.20729, 1 January 2027).
    fn table_filtered_at_active_cell(session: &HostSession, sheet: SheetId) -> Option<String> {
        let part = session.filtered_table_at_active_cell(sheet)?;
        let mut tables = session.host().model().definitions().tables().iter();
        let filter = tables.find(|table| table.part == part)?.filter.as_ref()?;
        (!filter.columns.is_empty()).then_some(part)
    }

    /// Setting AutoFilterMode False removes the filter; setting it True is an error in Excel.
    fn worksheet_set_auto_filter_mode(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [AutoValue::Bool(on)] = call.args.as_slice() else {
            return Err(geometry::type_mismatch());
        };
        if *on {
            return Err(error_1004());
        }
        let sheet = Self::worksheet_sheet(target)?;
        self.mutate_with_owner(target, call, OWNER, |session, _| {
            self.guard_filter_mode(session, sheet)?;
            Ok(SessionCommand::Command(WorkbookCommand::AutoFilter {
                sheet,
                revision: session.host().revision().get(),
                change: FilterChange::Remove,
            }))
        })?;
        Ok(AutoValue::Empty)
    }

    /// Execute the ribbon's Clear command for an active worksheet filter.
    pub(super) fn execute_sort_clear(&self, lcid: u32) -> Reply {
        // ExecuteMso returns E_FAIL when its control is unavailable.
        let disabled = || AutoError::Status(0x8000_4005_u32 as i32);
        let dispatch = |target: &ObjectRef, name, kind| {
            let interface = target.interface;
            let member = Descriptor::get().member(interface, name, kind).ok_or_else(disabled)?;
            self.invoke(target, &Call { interface, member, args: Vec::new(), lcid })
        };
        let AutoValue::Object(sheet) = dispatch(&self.application(), "ActiveSheet", InvokeKind::Get)? else {
            return Err(disabled());
        };
        // Clear takes the sort that the list remembers too, also where nothing is filtered (Excel 16.0.20729).
        let member = Descriptor::get().member(sheet.interface, "ShowAllData", InvokeKind::Method).ok_or_else(disabled)?;
        let call = Call { interface: sheet.interface, member, args: Vec::new(), lcid };
        let sorted = |session: &HostSession| {
            let at = session.selection().active?;
            let definitions = session.host().model().definitions();
            let table = definitions.tables().iter().find(|table| table.filter.is_some() && table.area.contains(at));
            let sorted = table.map(|table| &table.sorted).or_else(|| definitions.auto_filter(at.sheet()).map(|filter| &filter.sorted))?;
            (!sorted.is_empty()).then_some(at)
        };
        if let ObjectKey::Worksheet { .. } = sheet.key
            && matches!(
                self.with_target(&sheet, |access, _| Ok(AutoValue::Bool(matches!(access, Access::Session(session, _) if sorted(session).is_some()))))?,
                AutoValue::Bool(true)
            )
        {
            return self.mutate_with_owner(&sheet, &call, OWNER, |session, _| {
                let at = sorted(session).ok_or_else(disabled)?;
                self.guard_show_all(session, at.sheet())?;
                crate::filter::prepare_filter_clear(session.host(), at)
                    .map(|edits| SessionCommand::Edit { edits })
                    .map_err(|why| super::mutation::refused_edit(why, OWNER))
            });
        }
        if !matches!(dispatch(&sheet, "FilterMode", InvokeKind::Get)?, AutoValue::Bool(true)) {
            return Err(disabled());
        }
        dispatch(&sheet, "ShowAllData", InvokeKind::Method)
    }

    /// Shows every row in the worksheet's filtered list.
    fn worksheet_show_all_data(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let sheet = Self::worksheet_sheet(target)?;
        self.mutate_with_owner(target, call, OWNER, |session, _| {
            self.guard_show_all(session, sheet)?;
            let host = session.host();
            let definitions = host.model().definitions();
            let revision = host.revision().get();
            if let Some(part) = Self::table_filtered_at_active_cell(session, sheet) {
                return Ok(SessionCommand::Command(WorkbookCommand::TableFilter { sheet, revision, part, change: FilterChange::Clear }));
            }
            if definitions
                .auto_filter(sheet)
                .is_some_and(|filter| !filter.columns.is_empty())
            {
                return Ok(SessionCommand::Command(WorkbookCommand::AutoFilter {
                    sheet,
                    revision,
                    change: FilterChange::Clear,
                }));
            }
            // An in-place AdvancedFilter: show its rows again (ww24 e/).
            if let Some(rows) = self.in_place_rows(host, sheet) {
                let edits = Self::row_visibility_edits(host, sheet, Vec::new(), &rows);
                self.with_book_state(|state| state.in_place.remove(&sheet));
                return Ok(SessionCommand::Edit { edits });
            }
            Err(AutoError::excel(1004, "Unable to get the ShowAllData property of the Worksheet class"))
        })?;
        Ok(AutoValue::Empty)
    }
}
