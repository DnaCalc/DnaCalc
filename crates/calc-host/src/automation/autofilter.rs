//! `Range.AutoFilter`, `Worksheet.AutoFilterMode`, `Worksheet.FilterMode` and `Worksheet.ShowAllData`
//! (dc-oxh8w.43), one handler each, over the host's own AutoFilter command (`WorkbookCommand::AutoFilter`:
//! criteria evaluation, hidden rows and the undo step are the host's). `Range.AutoFilter` with no Field
//! switches the filter on over the range (a single cell: its current region) or off when the sheet has
//! one; with a Field (counted from the filter's first column) it sets that column's criterion, enabling
//! the filter first when there is none. Criteria1 is a number (equals), a text with an optional
//! comparison prefix (`>5`, `<>x`, `=` for blanks, `<>` for non-blanks, wildcards as typed), an array
//! with xlFilterValues, or the item count of xlTop10Items and its three siblings; Criteria2 joins a
//! second comparison by xlAnd or xlOr. Colour, dynamic and icon filters refuse typed.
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
/// Highest valid XlAutoFilterOperator (12 xlFilterNoFill, 13 xlFilterAutomaticFontColor, 14 xlFilterNoIcon).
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
}

fn error_1004() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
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

    fn criterion(call: &Call<'_>) -> Result<Option<FilterCriteria>, AutoError> {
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
        if operator > XL_FILTER_VALUES {
            return Err(AutoError::not_modelled(
                "Range.AutoFilter colour, icon and dynamic filters",
                OWNER,
            ));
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
                    if text.is_empty() {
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
        let (field, criteria) = match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => (FilterField::Toggle, None),
            other => (FilterField::Relative(geometry::integer(other)?), Self::criterion(call)?),
        };
        self.apply_range_filter(target, call, field, CriteriaRequest::Comparison(criteria))
    }

    fn apply_range_filter(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        field: FilterField,
        criteria: CriteriaRequest,
    ) -> Reply {
        self.mutate_range_with_owner(target, call, OWNER, |session, range| {
            let mut area = range.areas()[0];
            let selected = area.first();
            let sheet = area.sheet();
            let definitions = session.host().model().definitions();
            let table = definitions.tables().iter().find(|table| {
                table.area == area || (area.cell_count() == 1 && table.area.contains(area.first()))
            });
            let existing = table.map_or_else(
                || definitions.auto_filter(sheet),
                |table| table.filter.as_ref(),
            ).map(|filter| filter.area);
            if let Some(table) = table {
                area = crate::filter::table_filter_area(table).ok_or_else(error_1004)?;
                self.guard_area(session, area)?;
            } else if area.cell_count() == 1 && existing.is_none() {
                area = crate::filter::current_region(session.host().model(), area.first());
                // The widened region is what the filter's header buttons and hidden rows touch.
                self.guard_area(session, area)?;
            }
            // On a protected sheet Excel refuses a macro every Range.AutoFilter (on, off or a criterion), AllowFiltering
            // or not; AllowFiltering is for a person's drop-down arrows. Only UserInterfaceOnly lets it through
            // (ww24/b case 1; mvf1 W4, docs/plan/windows-evidence/mvf1; dc-l74t0, dc-irelq).
            if session
                .host()
                .sheet_protection(sheet)
                .is_some_and(|held| !held.user_interface_only)
            {
                return Err(super::protection::protected_command());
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
                        _ => return Err(error_1004()),
                    };
                    match &criteria {
                        CriteriaRequest::Comparison(criteria) => FilterChange::EnableColumn {
                            area,
                            column,
                            criteria: criteria.clone(),
                        },
                        CriteriaRequest::SelectedColor { fill } => FilterChange::SelectedColor {
                            area: base,
                            at: selected,
                            cell_color: *fill,
                        },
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
        self.apply_range_filter(&cell, call, FilterField::SelectedCell, criteria)?;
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
            // An in-place AdvancedFilter is a filter too (ww24 e/: FilterMode True, AutoFilterMode False).
            Ok(AutoValue::Bool(
                filtering || self.in_place_rows(session.host(), sheet).is_some(),
            ))
        })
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
            let active = session.selection().active.filter(|cell| cell.sheet() == sheet);
            let table = active.and_then(|cell| {
                definitions.tables().iter().find(|table| {
                    table.area.contains(cell)
                        && table.filter.as_ref().is_some_and(|filter| !filter.columns.is_empty())
                })
            }).ok_or_else(error_1004)?;
            Ok(SessionCommand::Command(WorkbookCommand::TableFilter {
                sheet,
                revision,
                part: table.part.clone(),
                change: FilterChange::Clear,
            }))
        })?;
        Ok(AutoValue::Empty)
    }
}
