//! The rest of a table a program works with (dc-jiaqa): `ListColumn.Range`, `Resize`, the style's switches, totals, and
//! the `AutoFilter` object of a table or a worksheet with its `Filters`.
use super::range_facts::{RANGES, failed};
use super::report::{TableOptions, report};
use super::*;
use crate::{FilterChange, SessionCommand, TableChange, WorkbookCommand};
use calc_doc_model::{FilterCriteria, FilterOperator, Table};
use calc_object_model::ReportItem;

/// In the order of XlTotalsCalculation from 1, with the names the file has.
const TOTALS: [&str; 9] = ["sum", "average", "count", "countNums", "min", "max", "stdDev", "var", "custom"];

fn cells(table: &Table, rows: (u32, u32), columns: (u32, u32)) -> Option<GridArea> {
    let cell = |row, column| CellKey::new(table.sheet, row, column).ok();
    (rows.0 <= rows.1).then_some(())?;
    GridArea::new(cell(rows.0, columns.0)?, cell(rows.1, columns.1)?).ok()
}

fn columns(table: &Table) -> (u32, u32) {
    (table.area.first().column(), table.area.last().column())
}

fn totals_row(table: &Table) -> Option<u32> {
    (table.totals_rows > 0).then(|| table.area.last().row())
}

impl WorkbookAutomation {
    pub(super) fn register_table_facts(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("ListObject", "_Default", Get, |m, t, c| m.table(t, c, |table| AutoValue::text(&table.display_name)));
        handlers.on("ListObject", "Active", Get, |m, t, c| {
            no_args(c)?;
            let part = Self::table_part(t)?;
            m.read_host(t, |session, sheet, _| {
                let table = Self::table_of(session, sheet, &part)?;
                Ok(AutoValue::Bool(session.selection().active.is_some_and(|at| table.area.contains(at))))
            })
        });
        handlers.on("ListObject", "TotalsRowRange", Get, |m, t, c| {
            no_args(c)?;
            m.table_area_reply(t, |table| totals_row(table).and_then(|row| cells(table, (row, row), columns(table))))
        });
        // The empty row a table without data shows; Nothing for one with data.
        // The empty row that a table without data rows shows.
        handlers.on("ListObject", "InsertRowRange", Get, |s, t, c| {
            no_args(c)?;
            s.table_area_reply(t, |table| table.insert_row.then(|| Self::table_row_cells(table, 0)).flatten())
        });
        handlers.on("ListObject", "Resize", Method, Self::table_resize);
        for member in ["Comment", "AlternativeText", "Summary"] {
            handlers.on("ListObject", member, Get, |m, t, c| {
                m.table(t, c, |table| {
                    let words = &table.words;
                    AutoValue::text(match c.member.name.as_str() {
                        "Comment" => &words.comment,
                        "AlternativeText" => &words.title,
                        _ => &words.description,
                    })
                })
            });
            handlers.on("ListObject", member, Put, |m, t, c| {
                let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let text = value.as_text().ok_or_else(geometry::type_mismatch)?;
                // The comment is a name's comment, of at most 255 letters.
                if c.member.name == "Comment" && text.encode_utf16().count() > 255 {
                    return Err(AutoError::excel(5, "Invalid procedure call or argument"));
                }
                let part = Self::table_part(t)?;
                m.command(c, |session| {
                    let words = session.host().model().definitions().tables().iter().find(|table| table.part == part)
                        .ok_or_else(|| AutoError::excel(424, "Object required"))?.words.clone();
                    let calc_doc_model::TableWords { mut comment, mut title, mut description } = words;
                    *match c.member.name.as_str() {
                        "Comment" => &mut comment,
                        "AlternativeText" => &mut title,
                        _ => &mut description,
                    } = text.clone();
                    let change = TableChange::Words { part: part.clone(), comment, title, description };
                    Ok(WorkbookCommand::Table { revision: session.host().revision().get(), change })
                })
            });
        }
        for (member, read, set) in SWITCHES {
            let _ = (read, set);
            handlers.on("ListObject", member, Get, |m, t, c| {
                let (_, read, _) = SWITCHES.iter().find(|(name, ..)| *name == c.member.name).expect("a registered switch");
                m.table(t, c, |table| AutoValue::Bool(read(table)))
            });
            handlers.on("ListObject", member, Put, |m, t, c| {
                let (_, _, set) = SWITCHES.iter().find(|(name, ..)| *name == c.member.name).expect("a registered switch");
                let on = geometry::boolean(c.arg(0))?;
                m.table_options(c, &Self::table_part(t)?, |options| set(options, on))
            });
        }
        handlers.on("ListObject", "ShowAutoFilter", Put, |m, t, c| m.show_table_filter(t, c));
        handlers.on("ListObject", "ShowAutoFilterDropDown", Get, |m, t, c| {
            m.table(t, c, |table| AutoValue::Bool(table.filter.as_ref().is_some_and(|filter| filter.hidden_buttons.is_empty())))
        });
        handlers.on("ListObject", "ShowAutoFilterDropDown", Put, |m, t, c| m.show_filter_arrows(t, c));

        handlers.on("ListColumn", "Range", Get, |m, t, c| {
            no_args(c)?;
            let index = Self::column_of(t)?;
            m.table_area_reply(t, |table| {
                let column = columns(table).0 + index;
                cells(table, (table.area.first().row(), table.area.last().row()), (column, column))
            })
        });
        handlers.on("ListColumn", "Total", Get, |m, t, c| {
            no_args(c)?;
            let index = Self::column_of(t)?;
            m.table_area_reply(t, |table| {
                let column = columns(table).0 + index;
                totals_row(table).and_then(|row| cells(table, (row, row), (column, column)))
            })
        });
        handlers.on("ListColumn", "Index", Get, |_, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(Self::column_of(t)? as i32 + 1))
        });
        handlers.on("ListColumn", "_Default", Get, |m, t, c| {
            let index = Self::column_of(t)? as usize;
            m.table(t, c, |table| AutoValue::text(table.columns.get(index).map_or("", String::as_str)))
        });
        handlers.on("ListColumn", "TotalsCalculation", Get, |m, t, c| {
            let index = Self::column_of(t)? as usize;
            m.table(t, c, |table| {
                let held = table.totals_functions.get(index).and_then(Option::as_deref);
                AutoValue::I4(held.and_then(|held| TOTALS.iter().position(|name| *name == held)).map_or(0, |at| at as i32 + 1))
            })
        });
        handlers.on("ListColumn", "TotalsCalculation", Put, |m, t, c| {
            let index = Self::column_of(t)?;
            let wrong = || AutoError::excel(1004, "Unable to set the TotalsCalculation property of the ListColumn class");
            let function = match geometry::integer(c.arg(0))? {
                0 => "",
                number @ 1..=8 => TOTALS[number as usize - 1],
                _ => return Err(wrong()),
            };
            let part = Self::table_part(t)?;
            let (_, sheet, _) = Self::report_key(t)?;
            m.command(c, |session| {
                let table = Self::table_of(session, sheet, &part)?;
                Ok(WorkbookCommand::Table {
                    revision: session.host().revision().get(),
                    change: TableChange::Total { part: part.clone(), column: columns(&table).0 + index, function: function.into() },
                })
            })
        });
        handlers.on("ListRow", "Index", Get, |_, t, c| {
            no_args(c)?;
            let ReportItem::ListRow(_, index) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            Ok(AutoValue::I4(index as i32 + 1))
        });

        handlers.on("ListObject", "AutoFilter", Get, |m, t, c| {
            no_args(c)?;
            let part = Self::table_part(t)?;
            m.filter_object(t, Some(part))
        });
        handlers.on("Worksheet", "AutoFilter", Get, |m, t, c| {
            no_args(c)?;
            m.filter_object(t, None)
        });
        handlers.on("AutoFilter", "Range", Get, |m, t, c| {
            no_args(c)?;
            let area = m.read_host(t, |session, sheet, item| Ok(held_filter(session, sheet, item)?.area))?;
            m.with_target(t, |access, _| m.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells))
        });
        handlers.on("AutoFilter", "FilterMode", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, item| Ok(AutoValue::Bool(!held_filter(session, sheet, item)?.columns.is_empty())))
        });
        handlers.on("AutoFilter", "ShowAllData", Method, |m, t, c| m.change_filter(t, c, FilterChange::Clear));
        handlers.on("AutoFilter", "ApplyFilter", Method, |m, t, c| m.change_filter(t, c, FilterChange::Reapply));
        handlers.on("AutoFilter", "Filters", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, item) = Self::report_key(t)?;
            let ReportItem::AutoFilter(part) = item else { return Err(geometry::type_mismatch()) };
            m.read_host(t, |_, _, _| Ok(report(workbook, sheet, "Filters", ReportItem::Filters(part.clone()))))
        });
        handlers.on("Filters", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, item| Ok(AutoValue::I4(held_filter(session, sheet, item)?.area.column_count() as i32)))
        });
        for member in ["Item", "_Default"] {
            handlers.on("Filters", member, Get, |m, t, c| {
                let index = geometry::integer(c.arg(0))?;
                let (workbook, sheet, item) = Self::report_key(t)?;
                let ReportItem::Filters(part) = item else { return Err(geometry::type_mismatch()) };
                m.read_host(t, |session, _, item| {
                    let count = i64::from(held_filter(session, sheet, item)?.area.column_count());
                    if !(1..=count).contains(&index) {
                        return Err(AutoError::excel(9, "Subscript out of range"));
                    }
                    Ok(report(workbook, sheet, "Filter", ReportItem::Filter(part.clone(), index as u32 - 1)))
                })
            });
        }
        handlers.on("Filter", "On", Get, |m, t, c| m.filter(t, c, |held| Ok(AutoValue::Bool(held.is_some()))));
        handlers.on("Filter", "Count", Get, |m, t, c| {
            m.filter(t, c, |held| Ok(AutoValue::I4(match held {
                Some(FilterCriteria::Color { .. } | FilterCriteria::Icon { .. } | FilterCriteria::Average { .. } | FilterCriteria::Calendar { .. }) => 1,
                Some(FilterCriteria::Dates { groups, values, blank }) => (groups.len() + values.len() + usize::from(*blank)) as i32,
                _ => criteria_of(held)?.len() as i32,
            })))
        });
        handlers.on("Filter", "Operator", Get, |m, t, c| {
            // XlAutoFilterOperator; 0 for a single criterion.
            let colored = m.color_of_filter(t).is_ok_and(|color| color.is_some());
            m.filter(t, c, |held| Ok(AutoValue::I4(match held {
                Some(FilterCriteria::Custom { and, predicates }) if predicates.len() > 1 => if *and { 1 } else { 2 },
                Some(FilterCriteria::Top { top, percent, .. }) => match (top, percent) {
                    (true, false) => 3,
                    (false, false) => 4,
                    (true, true) => 5,
                    (false, true) => 6,
                },
                Some(FilterCriteria::Values { values, .. }) if values.len() > 1 => 7,
                Some(FilterCriteria::Color { cell_color, .. }) => match (cell_color, colored) {
                    (true, true) => 8,
                    (false, true) => 9,
                    (true, false) => 12,
                    (false, false) => 13,
                },
                Some(FilterCriteria::Icon { index, .. }) => if index.is_some() { 10 } else { 14 },
                Some(FilterCriteria::Average { .. } | FilterCriteria::Calendar { .. }) => 11,
                _ => 0,
            })))
        });
        handlers.on("Filter", "Criteria1", Get, |m, t, c| {
            let (workbook, sheet, item) = Self::report_key(t)?;
            let color = m.color_of_filter(t).ok().flatten();
            m.filter(t, c, |held| {
                match held {
                    Some(FilterCriteria::Color { cell_color: true, .. }) => return Ok(report(workbook, sheet, "Interior", item.clone())),
                    // A font color is told as a number, an automatic one as black.
                    Some(FilterCriteria::Color { .. }) => {
                        return Ok(AutoValue::I4(color.as_deref().and_then(super::chart_format::bgr).unwrap_or(0)));
                    }
                    Some(FilterCriteria::Icon { index: None, .. }) => return Ok(AutoValue::Empty),
                    Some(FilterCriteria::Icon { set, index: Some(index) }) => {
                        let set = super::formatting::ICON_SETS.iter().position(|held| held == set).ok_or_else(no_criterion)?;
                        let part = calc_object_model::BookPart::Icon(set as u8 + 1, *index as u8 + 1);
                        return Ok(AutoValue::Object(object("Icon", ObjectKey::BookPart { workbook, part })));
                    }
                    // XlDynamicFilterCriteria.
                    Some(FilterCriteria::Average { above, .. }) => return Ok(AutoValue::I4(if *above { 33 } else { 34 })),
                    Some(FilterCriteria::Calendar { period, .. }) => {
                        let at = calc_doc_model::CALENDAR_PERIODS.iter().position(|held| held == period);
                        return at.map(|at| AutoValue::I4(at as i32 + 1)).ok_or_else(no_criterion);
                    }
                    _ => {}
                }
                let mut criteria = criteria_of(held)?;
                if matches!(held, Some(FilterCriteria::Values { .. })) && criteria.len() > 1 {
                    let count = criteria.len() as u32;
                    let values = criteria.iter().map(|text| AutoValue::text(text)).collect();
                    return Ok(AutoValue::Array(Box::new(calc_object_model::AutoArray::matrix(1, count, (1, 1), values))));
                }
                if criteria.is_empty() { return Err(no_criterion()) }
                Ok(AutoValue::text(&criteria.remove(0)))
            })
        });
        handlers.on("Filter", "Criteria2", Get, |m, t, c| {
            // Excel does not tell the dates that Range.AutoFilter took.
            m.filter(t, c, |held| {
                let criteria = criteria_of(held)?;
                if !matches!(held, Some(FilterCriteria::Custom { .. })) { return Err(no_criterion()) }
                criteria.get(1).map(|text| AutoValue::text(text)).ok_or_else(no_criterion)
            })
        });
    }

    fn column_of(target: &ObjectRef) -> Result<u32, AutoError> {
        match Self::report_key(target)?.2 {
            ReportItem::ListColumn(_, index) => Ok(index),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn table(&self, target: &ObjectRef, call: &Call<'_>, read: impl Fn(&Table) -> AutoValue) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |session, sheet, _| Ok(read(&Self::table_of(session, sheet, &part)?)))
    }

    /// `ListObject.Resize(Range)`: the header row stays where it is.
    fn table_resize(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [AutoValue::Object(range @ ObjectRef { key: ObjectKey::Range(_) | ObjectKey::RangeView { .. }, .. })] = call.args.as_slice()
        else {
            return Err(geometry::type_mismatch());
        };
        let part = Self::table_part(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let mut area = None;
        self.with_range(range, |_, _, range, _| {
            area = (range.area_count() == 1).then(|| range.areas()[0]);
            Ok(AutoValue::Empty)
        })?;
        let area = area.ok_or_else(|| failed("ListObject", "Resize"))?;
        self.command(call, |session| {
            let table = Self::table_of(session, sheet, &part)?;
            let overlaps = area.sheet() == sheet && area.first().row() == table.area.first().row()
                && area.intersection(table.area).is_some() && area.row_count() > table.header_rows + table.totals_rows;
            if !overlaps {
                return Err(failed("ListObject", "Resize"));
            }
            Ok(WorkbookCommand::Table {
                revision: session.host().revision().get(),
                change: TableChange::Resize { part: part.clone(), area },
            })
        })
    }

    fn show_table_filter(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let on = geometry::boolean(call.arg(0))?;
        let part = Self::table_part(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let held = self.read_host(target, |session, sheet, _| Ok(Self::table_of(session, sheet, &part)?))?;
        if held.filter.is_some() == on {
            return Ok(AutoValue::Empty);
        }
        self.command(call, |session| {
            Ok(WorkbookCommand::TableFilter {
                sheet,
                revision: session.host().revision().get(),
                part: part.clone(),
                change: if on { FilterChange::Enable { area: held.area } } else { FilterChange::Remove },
            })
        })
    }

    /// Without its arrows a table keeps its filter and the rows that it hides (Excel's answers in
    /// fixtures/filters-and-sheets).
    fn show_filter_arrows(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let shown = geometry::boolean(call.arg(0))?;
        let part = Self::table_part(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let held = self.read_host(target, |session, sheet, _| Ok(Self::table_of(session, sheet, &part)?))?;
        let Some(filter) = held.filter else {
            return if shown { self.show_table_filter(target, call) } else { Ok(AutoValue::Empty) };
        };
        for column in filter.area.first().column()..=filter.area.last().column() {
            if filter.hidden_buttons.contains(&column) != shown {
                continue;
            }
            self.command(call, |session| {
                let change = FilterChange::WithButton { column, shown, change: Box::new(FilterChange::Reapply) };
                Ok(WorkbookCommand::TableFilter { sheet, revision: session.host().revision().get(), part: part.clone(), change })
            })?;
        }
        Ok(AutoValue::Empty)
    }

    /// The `AutoFilter` object, Nothing where no filter is on.
    fn filter_object(&self, target: &ObjectRef, part: Option<String>) -> Reply {
        self.with_target(target, |access, meta| {
            let (ObjectKey::Worksheet { sheet, .. } | ObjectKey::Report { sheet, .. }) = target.key else {
                return Err(geometry::type_mismatch());
            };
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("AutoFilter inside a worksheet function", RANGES));
            };
            let item = ReportItem::AutoFilter(part.clone());
            Ok(held_filter(session, sheet, &item).map_or(AutoValue::Empty, |_| report(meta.workbook, sheet, "AutoFilter", item)))
        })
    }

    fn change_filter(&self, target: &ObjectRef, call: &Call<'_>, change: FilterChange) -> Reply {
        no_args(call)?;
        let (_, sheet, item) = Self::report_key(target)?;
        let ReportItem::AutoFilter(part) = &item else { return Err(geometry::type_mismatch()) };
        let reapply = matches!(change, FilterChange::Reapply);
        let (on, sorted) = self.read_host(target, |session, sheet, item| {
            let filter = held_filter(session, sheet, item)?;
            let sorted = match part {
                Some(part) => Self::table_of(session, sheet, part)?.sorted,
                None => filter.sorted,
            };
            Ok((!filter.columns.is_empty(), !sorted.is_empty()))
        })?;
        // With a sort alone ShowAllData has nothing to show, and keeps it (Excel 16.0.20729).
        if !on && sorted && !reapply {
            return Ok(AutoValue::Empty);
        }
        if !on && !sorted {
            // PyXLL applies the filter of every table it has written, with or without a criterion.
            return if reapply {
                Ok(AutoValue::Empty)
            } else {
                Err(failed("AutoFilter", &call.member.name))
            };
        }
        self.mutate_with_owner(target, call, RANGES, |session, _| {
            let revision = session.host().revision().get();
            // Reapply sorts as the table or the filter was sorted last.
            if reapply && sorted {
                let at = held_filter(session, sheet, &item)?.area.first();
                let (edits, from) = crate::filter::prepare_filter_reapply_from(session.host(), at)
                    .map_err(|why| super::mutation::refused_edit(why, RANGES))?;
                if !edits.is_empty() {
                    return Ok(SessionCommand::EditFrom { edits, sources: from.into_iter().collect() });
                }
            }
            Ok(SessionCommand::Command(match part {
                Some(part) => WorkbookCommand::TableFilter { sheet, revision, part: part.clone(), change: change.clone() },
                None => WorkbookCommand::AutoFilter { sheet, revision, change: change.clone() },
            }))
        })
    }

    /// The color a color filter keeps, as `RRGGBB`; None for no fill, or for the automatic font color.
    pub(super) fn color_of_filter(&self, target: &ObjectRef) -> Result<Option<String>, AutoError> {
        self.read_host(target, |session, sheet, item| {
            let ReportItem::Filter(_, index) = item else { return Err(geometry::type_mismatch()) };
            let filter = held_filter(session, sheet, item)?;
            let Some(FilterCriteria::Color { dxf_id, cell_color }) = filter.columns.get(&(filter.area.first().column() + index)) else {
                return Err(no_criterion());
            };
            let host = session.host();
            let color = host.styles().differential_formats.get(*dxf_id as usize).and_then(|format| {
                if *cell_color {
                    format.fill.as_ref().and_then(|fill| fill.fg_color.clone().or_else(|| fill.bg_color.clone()))
                } else {
                    format.font.as_ref().and_then(|font| font.color.clone())
                }
            });
            Ok(color.filter(|color| !color.auto).and_then(|color| host.resolved_style_color(&color)).map(|color| color.trim_start_matches('#').to_owned()))
        })
    }

    fn filter(&self, target: &ObjectRef, call: &Call<'_>, read: impl Fn(Option<&FilterCriteria>) -> Reply) -> Reply {
        no_args(call)?;
        self.read_host(target, |session, sheet, item| {
            let ReportItem::Filter(_, index) = item else { return Err(geometry::type_mismatch()) };
            let filter = held_filter(session, sheet, item)?;
            read(filter.columns.get(&(filter.area.first().column() + index)))
        })
    }
}

type Switch = (&'static str, fn(&Table) -> bool, fn(&mut TableOptions, bool));

const SWITCHES: [Switch; 5] = [
    ("ShowHeaders", |table| table.header_rows > 0, |options, on| options.headers = on),
    ("ShowTableStyleRowStripes", |table| table.style.row_stripes, |options, on| options.row_stripes = on),
    ("ShowTableStyleColumnStripes", |table| table.style.column_stripes, |options, on| options.column_stripes = on),
    ("ShowTableStyleFirstColumn", |table| table.style.first_column, |options, on| options.first_column = on),
    ("ShowTableStyleLastColumn", |table| table.style.last_column, |options, on| options.last_column = on),
];

fn no_criterion() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn held_filter(session: &HostSession, sheet: SheetId, item: &ReportItem) -> Result<calc_doc_model::AutoFilter, AutoError> {
    let (ReportItem::AutoFilter(part) | ReportItem::Filters(part) | ReportItem::Filter(part, _)) = item else {
        return Err(geometry::type_mismatch());
    };
    let definitions = session.host().model().definitions();
    let held = match part {
        Some(part) => definitions.tables().iter().find(|table| table.part == *part).and_then(|table| table.filter.as_ref()),
        None => definitions.auto_filter(sheet),
    };
    held.cloned().ok_or_else(|| AutoError::excel(424, "Object required"))
}

/// The criteria as `Range.AutoFilter` takes them.
fn criteria_of(held: Option<&FilterCriteria>) -> Result<Vec<String>, AutoError> {
    Ok(match held.ok_or_else(no_criterion)? {
        FilterCriteria::Values { values, blank } | FilterCriteria::Dates { values, blank, .. } => {
            values.iter().map(|text| format!("={text}")).chain(blank.then(|| "=".to_owned())).collect()
        }
        FilterCriteria::Custom { predicates, .. } => predicates.iter()
            .map(|predicate| {
                let sign = match predicate.operator {
                    FilterOperator::Equal => "=",
                    FilterOperator::NotEqual => "<>",
                    FilterOperator::Less => "<",
                    FilterOperator::LessEqual => "<=",
                    FilterOperator::Greater => ">",
                    FilterOperator::GreaterEqual => ">=",
                };
                format!("{sign}{}", predicate.value)
            })
            .collect(),
        FilterCriteria::Top { value, .. } => vec![value.clone()],
        FilterCriteria::Color { .. } | FilterCriteria::Icon { .. } | FilterCriteria::Average { .. } | FilterCriteria::Calendar { .. } => return Err(no_criterion()),
    })
}
