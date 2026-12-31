//! Workbook collections and Range geometry, resolved against the current session on every call.
use super::*;
use calc_object_model::ReportItem;

const XL_CELL_TYPE_LAST_CELL: i64 = 11;
const XL_CELL_TYPE_ALL_VALIDATION: i64 = -4174;

impl WorkbookAutomation {
    pub(super) fn register_navigation(handlers: &mut Handlers<Self>) {
        handlers.on("Workbook", "Worksheets", InvokeKind::Get, Self::worksheets);
        handlers.on("Workbook", "Charts", InvokeKind::Get, Self::charts);
        handlers.on(
            "Workbook",
            "DialogSheets",
            InvokeKind::Get,
            Self::dialog_sheets,
        );
        handlers.on(
            "Application",
            "DialogSheets",
            InvokeKind::Get,
            Self::dialog_sheets,
        );
        for class in ["Workbook", "Application"] {
            handlers.on(class, "Excel4MacroSheets", InvokeKind::Get, Self::macro_sheets);
        }
        handlers.on("Workbook", "Sheets", InvokeKind::Get, Self::sheets);
        handlers.on("Workbook", "Names", InvokeKind::Get, Self::names);
        handlers.on("Worksheet", "Names", InvokeKind::Get, Self::worksheet_names);
        handlers.on("Worksheet", "Range", InvokeKind::Get, Self::worksheet_range);
        handlers.on("Worksheet", "Cells", InvokeKind::Get, Self::worksheet_cells);
        handlers.on(
            "Worksheet",
            "UsedRange",
            InvokeKind::Get,
            Self::worksheet_used_range,
        );
        handlers.on("Worksheet", "Index", InvokeKind::Get, Self::worksheet_index);
        handlers.on("Range", "Cells", InvokeKind::Get, Self::range_cells);
        handlers.on("Range", "Item", InvokeKind::Get, Self::range_item);
        handlers.on("Range", "_Default", InvokeKind::Get, Self::range_default);
        handlers.on("Range", "Offset", InvokeKind::Get, Self::range_offset);
        handlers.on("Range", "Resize", InvokeKind::Get, Self::range_resize);
        handlers.on("Range", "Areas", InvokeKind::Get, Self::range_areas);
        handlers.on(
            "Range",
            "EntireRow",
            InvokeKind::Get,
            Self::range_entire_row,
        );
        handlers.on(
            "Range",
            "EntireColumn",
            InvokeKind::Get,
            Self::range_entire_column,
        );
        handlers.on("Sheets", "Count", InvokeKind::Get, Self::sheets_count);
        handlers.on(
            "Sheets",
            "Application",
            InvokeKind::Get,
            Self::sheets_application,
        );
        handlers.on("Sheets", "Parent", InvokeKind::Get, Self::sheets_parent);
        handlers.on("Sheets", "Item", InvokeKind::Get, Self::sheets_item);
        handlers.on("Sheets", "_Default", InvokeKind::Get, Self::sheets_item);
        handlers.on("Areas", "Count", InvokeKind::Get, Self::areas_count);
        handlers.on(
            "Areas",
            "Application",
            InvokeKind::Get,
            Self::areas_application,
        );
        handlers.on("Areas", "Parent", InvokeKind::Get, Self::areas_parent);
        handlers.on("Areas", "Item", InvokeKind::Get, Self::areas_item);
        handlers.on("Areas", "_Default", InvokeKind::Get, Self::areas_item);
        handlers.on("Names", "Count", InvokeKind::Get, Self::names_count);
        handlers.on(
            "Names",
            "Application",
            InvokeKind::Get,
            Self::names_application,
        );
        handlers.on("Names", "Parent", InvokeKind::Get, Self::names_parent);
        handlers.on("Names", "Item", InvokeKind::Method, Self::names_item);
        handlers.on("Names", "_Default", InvokeKind::Method, Self::names_item);
        handlers.on("Name", "Name", InvokeKind::Get, Self::name_text);
        handlers.on("Name", "Delete", InvokeKind::Method, Self::name_delete);
        handlers.on("Name", "Visible", InvokeKind::Get, Self::name_visible);
        handlers.on("Name", "Visible", InvokeKind::Put, Self::put_name_visible);
        handlers.on("Name", "RefersTo", InvokeKind::Get, Self::name_formula);
        handlers.on("Name", "RefersToLocal", InvokeKind::Get, Self::name_formula);
        handlers.on("Name", "RefersToR1C1", InvokeKind::Get, Self::name_formula);
        handlers.on("Name", "RefersToR1C1Local", InvokeKind::Get, Self::name_formula);
        for member in ["RefersTo", "RefersToLocal", "Value", "RefersToR1C1", "RefersToR1C1Local"] {
            handlers.on("Name", member, InvokeKind::Put, Self::put_name_formula);
        }
        for member in ["Value", "_Default"] {
            handlers.on("Name", member, InvokeKind::Get, |m, t, c| m.invoke_named(t, "RefersTo", InvokeKind::Get, &c.args));
        }
        for member in ["Name", "NameLocal"] {
            handlers.on("Name", member, InvokeKind::Put, Self::put_name_text);
        }
        handlers.on("Name", "NameLocal", InvokeKind::Get, Self::name_text);
        handlers.on("Name", "Index", InvokeKind::Get, |m, t, c| {
            no_args(c)?;
            let AutoValue::Object(book) = m.invoke_named(t, "Parent", InvokeKind::Get, &[])? else { return Err(geometry::type_mismatch()) };
            let AutoValue::Object(names) = m.invoke_named(&book, "Names", InvokeKind::Get, &[])? else { return Err(geometry::type_mismatch()) };
            let count = geometry::integer(&m.invoke_named(&names, "Count", InvokeKind::Get, &[])?)? as i32;
            for index in 1..=count {
                if matches!(m.invoke_named(&names, "Item", InvokeKind::Method, &[AutoValue::I4(index)])?, AutoValue::Object(held) if held.key == t.key) {
                    return Ok(AutoValue::I4(index));
                }
            }
            Err(AutoError::excel(1004, ""))
        });
        handlers.on("Name", "RefersToRange", InvokeKind::Get, Self::name_range);
        handlers.on(
            "Name",
            "Application",
            InvokeKind::Get,
            Self::name_application,
        );
        handlers.on("Name", "Parent", InvokeKind::Get, Self::name_parent);
    }
    fn sheets(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::Object(object(
                "Sheets",
                ObjectKey::Sheets(meta.workbook),
            )))
        })
    }
    /// The Chart a chart sheet is (dc-oxh8w.23).
    pub(super) fn chart_of_sheet(meta: &BookView, sheet: SheetId) -> Reply {
        let part = meta
            .chart_parts
            .iter()
            .find(|(id, _)| *id == sheet)
            .map(|(_, part)| part.clone());
        Ok(super::report::report(
            meta.workbook,
            sheet,
            "Chart",
            part.map_or(ReportItem::ChartSheet, ReportItem::Chart),
        ))
    }

    /// Project a workbook tab through the interface of its loaded sheet kind.
    pub(super) fn project_sheet(meta: &BookView, sheet: SheetId) -> Reply {
        if meta.chart_sheets.contains(&sheet) {
            return Self::chart_of_sheet(meta, sheet);
        }
        let interface = if meta.dialog_sheets.contains(&sheet) {
            "DialogSheet"
        } else {
            "Worksheet"
        };
        Ok(AutoValue::Object(object(
            interface,
            ObjectKey::Worksheet {
                workbook: meta.workbook,
                sheet,
            },
        )))
    }
    fn worksheets(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::Object(object(
                "Sheets",
                ObjectKey::Worksheets(meta.workbook),
            )))
        })
    }
    fn charts(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::Object(object(
                "Sheets",
                ObjectKey::Charts(meta.workbook),
            )))
        })
    }
    fn macro_sheets(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let workbook = match target.key {
                ObjectKey::Application => self.active_book_id(meta.workbook)?,
                _ => meta.workbook,
            };
            Ok(AutoValue::Object(object("Sheets", ObjectKey::MacroSheets(workbook))))
        })
    }
    fn dialog_sheets(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let workbook = match target.key {
                ObjectKey::Application => self.active_book_id(meta.workbook)?,
                _ => meta.workbook,
            };
            Ok(AutoValue::Object(object(
                "Sheets",
                ObjectKey::DialogSheets(workbook),
            )))
        })
    }

    /// The sheets a Sheets-typed collection lists, in workbook order.
    pub(super) fn listed<'a>(
        &self,
        target: &ObjectRef,
        meta: &'a BookView,
    ) -> Vec<&'a calc_doc_model::SheetEntry> {
        let chart = |s: &&calc_doc_model::SheetEntry| meta.chart_sheets.contains(&s.id());
        let dialog = |s: &&calc_doc_model::SheetEntry| meta.dialog_sheets.contains(&s.id());
        let program = |s: &&calc_doc_model::SheetEntry| meta.macro_sheets.contains(&s.id());
        let all = meta.model.sheets().iter();
        match &target.key {
            ObjectKey::SheetGroup { sheets, .. } => {
                all.filter(|s| sheets.contains(&s.id())).collect()
            }
            ObjectKey::Charts(_) => all.filter(chart).collect(),
            ObjectKey::DialogSheets(_) => all.filter(dialog).collect(),
            ObjectKey::MacroSheets(_) => all.filter(program).collect(),
            ObjectKey::Worksheets(_) => all.filter(|s| !chart(s) && !dialog(s) && !program(s)).collect(),
            _ => all.collect(),
        }
    }
    fn names(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::Object(object(
                "Names",
                ObjectKey::Names(meta.workbook),
            )))
        })
    }
    /// Worksheet.Names: the names scoped to this worksheet.
    fn worksheet_names(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let ObjectKey::Worksheet { sheet, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            Ok(AutoValue::Object(object(
                "Names",
                ObjectKey::SheetNames {
                    workbook: meta.workbook,
                    sheet,
                },
            )))
        })
    }
    /// The sheet a name or a one-based position picks among `sheets`.
    fn find_sheet<'a>(
        sheets: &[&'a calc_doc_model::SheetEntry],
        key: &AutoValue,
    ) -> Result<&'a calc_doc_model::SheetEntry, AutoError> {
        match key {
            AutoValue::Text(text) => sheets.iter().copied().find(|s| {
                calc_value::workbook_names_equal(
                    &s.name().text().to_string_lossy(),
                    &text.to_string_lossy(),
                )
            }),
            other => usize::try_from(geometry::integer(other)? - 1)
                .ok()
                .and_then(|n| sheets.get(n).copied()),
        }
        .ok_or_else(|| AutoError::Status(0x8002_000Bu32 as i32))
    }
    fn sheets_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            if call.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            if let ObjectKey::SheetGroup { sheets, selection_snapshot: true, .. } = &target.key
                && !matches!(call.arg(0), AutoValue::Text(_) | AutoValue::Array(_))
            {
                let slot = geometry::integer(call.arg(0))?.checked_sub(1)
                    .and_then(|position| usize::try_from(position).ok())
                    .and_then(|position| sheets.get(position))
                    .ok_or(AutoError::Status(0x8002_000Bu32 as i32))?;
                return Self::project_sheet(meta, *slot);
            }
            let sheets = self.listed(target, meta);
            if let AutoValue::Array(array) = call.arg(0) {
                if matches!(target.key, ObjectKey::DialogSheets(_)) {
                    return Err(AutoError::not_modelled(
                        "DialogSheets.Item with an array",
                        "dc-oxh8w.57",
                    ));
                }
                // Worksheets(Array(...)): the named or numbered sheets, as one collection.
                let mut chosen = Vec::new();
                for item in &array.values {
                    let sheet = Self::find_sheet(&sheets, item)?;
                    if !chosen.contains(&sheet.id()) {
                        chosen.push(sheet.id());
                    }
                }
                if chosen.is_empty() {
                    return Err(geometry::type_mismatch());
                }
                return Ok(AutoValue::Object(object(
                    "Sheets",
                    ObjectKey::SheetGroup {
                        workbook: meta.workbook,
                        sheets: chosen,
                        selection_snapshot: false,
                    },
                )));
            }
            let sheet = Self::find_sheet(&sheets, call.arg(0))?;
            Self::project_sheet(meta, sheet.id())
        })
    }
    fn sheets_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let count = match &target.key {
                ObjectKey::SheetGroup { sheets, selection_snapshot: true, .. } => sheets.len(),
                _ => self.listed(target, meta).len(),
            };
            Ok(AutoValue::I4(count as i32))
        })
    }
    fn sheets_application(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, _| {
            self.fallback.application_member(target, call)
        })
    }
    fn sheets_parent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.current_book(target, call)
    }
    fn worksheet_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, meta| {
            let ObjectKey::Worksheet { sheet, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            self.get_range(access, meta, Some(sheet), call)
        })
    }
    fn worksheet_cells(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, _| {
            no_args(call)?;
            let ObjectKey::Worksheet { sheet, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            self.acquire(
                access,
                &ReferenceLike::area(GridArea::full_sheet(sheet)),
                RangeAxis::Cells,
            )
        })
    }
    /// `Worksheet.UsedRange`: the smallest area holding every occupied cell, A1 on a sheet with none.
    fn worksheet_used_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, _| {
            no_args(call)?;
            let ObjectKey::Worksheet { sheet, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            let Access::Session(session, _) = &access else {
                return Err(AutoError::not_modelled(
                    "Worksheet.UsedRange inside a worksheet invocation",
                    "dc-17spk.12",
                ));
            };
            let area = session.host().used_extent(sheet).unwrap_or_else(|| {
                GridArea::cell(CellKey::new(sheet, 1, 1).expect("A1 is on the grid"))
            });
            self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells)
        })
    }
    fn worksheet_index(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let ObjectKey::Worksheet { sheet, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            Ok(AutoValue::I4(
                meta.model
                    .sheets()
                    .iter()
                    .position(|s| s.id() == sheet)
                    .expect("validated sheet") as i32
                    + 1,
            ))
        })
    }
    fn range_cells(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, _| {
            no_args(call)?;
            self.acquire(access, range, RangeAxis::Cells)
        })
    }
    fn range_areas(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, _| {
            no_args(call)?;
            let AutoValue::Object(acquired) = self.acquire(access, range, RangeAxis::Cells)? else {
                unreachable!()
            };
            let ObjectKey::Range(reference) = acquired.key else {
                unreachable!()
            };
            Ok(AutoValue::Object(object(
                "Areas",
                ObjectKey::Areas(reference),
            )))
        })
    }
    fn range_default(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            if call.args.len() > 2 {
                return Err(geometry::bad_count());
            }
            if call.arg(0).is_missing() && call.arg(1).is_missing() {
                return self.read(access, meta, range, false);
            }
            self.index_range(access, range, axis, call)
        })
    }
    fn range_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, axis| {
            self.index_range(access, range, axis, call)
        })
    }
    fn index_range(
        &self,
        access: &mut Access<'_>,
        range: &ReferenceLike,
        axis: RangeAxis,
        call: &Call<'_>,
    ) -> Reply {
        if call.args.len() > 2 || call.arg(0).is_missing() {
            return Err(geometry::bad_count());
        }
        // Rows stay rows: `Range.Rows(2)` counts one row, and so does what Offset and Resize make of it.
        let range = geometry::item(range, axis, call.arg(0), call.arg(1))?;
        self.acquire(access, &range, axis)
    }
    fn range_offset(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, axis| {
            if call.args.len() > 2 {
                return Err(geometry::bad_count());
            }
            self.acquire(
                access,
                &geometry::offset(range, call.arg(0), call.arg(1))?,
                axis,
            )
        })
    }
    fn range_resize(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, axis| {
            if call.args.len() > 2 {
                return Err(geometry::bad_count());
            }
            self.acquire(
                access,
                &geometry::resize(range, call.arg(0), call.arg(1))?,
                axis,
            )
        })
    }
    fn range_entire_row(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, _| {
            no_args(call)?;
            let whole = geometry::entire_row(range, call.arg(0), call.arg(1))?;
            self.acquire(access, &whole, RangeAxis::Rows)
        })
    }
    fn range_entire_column(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, _| {
            no_args(call)?;
            let whole = geometry::entire_column(range, call.arg(0), call.arg(1))?;
            self.acquire(access, &whole, RangeAxis::Columns)
        })
    }

    fn areas_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, _, range, _| {
            if call.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            let index = usize::try_from(geometry::integer(call.arg(0))? - 1).ok();
            let area = index
                .and_then(|i| range.areas().get(i))
                .ok_or_else(|| AutoError::excel(1004, ""))?;
            self.acquire(access, &ReferenceLike::area(*area), RangeAxis::Cells)
        })
    }
    fn areas_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |_, _, range, _| {
            no_args(call)?;
            Ok(AutoValue::I4(range.area_count() as i32))
        })
    }
    fn areas_parent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.range_cells(target, call)
    }
    fn areas_application(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.range_application(target, call)
    }
    fn with_names(
        &self,
        target: &ObjectRef,
        mut f: impl FnMut(&BookView, &[(String, &calc_doc_model::NameNode)]) -> Reply,
    ) -> Reply {
        self.with_target(target, |_, meta| {
            // Workbook.Names lists every name, worksheet-scoped ones as "Sheet1!Local", ordered by that text.
            // The order of local names among global ones is unmeasured (RUN-ON-WINDOWS, dc-oxh8w.43).
            let mut names = meta
                .model
                .definitions()
                .name_table()
                .nodes()
                .map(|n| (Self::name_display(meta, n.definition()), n))
                .collect::<Vec<_>>();
            let unknown_order = Cell::new(false);
            names.sort_by(|a, b| {
                match calc_func::text_order(
                    &a.0.encode_utf16().collect::<Vec<_>>(),
                    &b.0.encode_utf16().collect::<Vec<_>>(),
                ) {
                    Some(order) => order,
                    None => {
                        unknown_order.set(true);
                        std::cmp::Ordering::Equal
                    }
                }
            });
            if unknown_order.get() {
                return Err(AutoError::not_modelled(
                    "Names.Item name ordering",
                    "dc-zsn.2",
                ));
            }
            if let ObjectKey::SheetNames { sheet, .. } = target.key {
                names.retain(|(_, n)| {
                    n.definition().scope == calc_doc_model::NameScope::Sheet(sheet)
                });
            }
            f(meta, &names)
        })
    }
    fn names_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_names(target, |meta, names| {
            if call.args.len() > 3 {
                return Err(geometry::bad_count());
            }
            if !call.arg(1).is_missing() || !call.arg(2).is_missing() {
                return Err(AutoError::not_modelled(
                    "Names.Item IndexLocal/RefersTo",
                    "dc-1nbp.6",
                ));
            }
            let sheet_scoped = matches!(target.key, ObjectKey::SheetNames { .. });
            let node = match call.arg(0) {
                AutoValue::Text(text) => {
                    let wanted = text.to_string_lossy();
                    // `Names("Print_Area")` of the workbook finds the one that a sheet has (Excel 16.0.20729).
                    let built_in = stored_built_in_name(&wanted);
                    let mut of_sheets = names.iter().filter(|(_, node)| {
                        built_in.as_deref().is_some_and(|name| calc_value::defined_names_equal(&node.definition().name, name))
                    });
                    let only = of_sheets.next();
                    if !sheet_scoped && of_sheets.next().is_some() {
                        return Err(AutoError::not_modelled("Names.Item for a name that several sheets have", OWNER));
                    }
                    names
                        .iter()
                        .find(|(shown, node)| {
                            calc_value::defined_names_equal(shown, &wanted)
                                || (sheet_scoped
                                    && calc_value::defined_names_equal(
                                        node.definition().name.strip_prefix("_xlnm.").unwrap_or(&node.definition().name),
                                        &wanted,
                                    ))
                        })
                        .or(only)
                        .map(|(_, n)| *n)
                }
                other => usize::try_from(geometry::integer(other)? - 1)
                    .ok()
                    .and_then(|i| names.get(i).map(|(_, n)| *n)),
            }
            .ok_or_else(|| AutoError::excel(1004, ""))?;
            Ok(AutoValue::Object(object(
                "Name",
                ObjectKey::Name {
                    workbook: meta.workbook,
                    id: node.id(),
                },
            )))
        })
    }
    /// The Name property: the name, prefixed `Sheet1!` (quoted when needed) for a worksheet-scoped name.
    fn name_display(meta: &BookView, definition: &calc_doc_model::DefinedName) -> String {
        let name = definition.name.strip_prefix("_xlnm.").unwrap_or(&definition.name);
        let calc_doc_model::NameScope::Sheet(sheet) = definition.scope else {
            return name.to_owned();
        };
        let Some(entry) = meta.model.sheet_by_id(sheet) else {
            return name.to_owned();
        };
        let sheet_name = entry.name().text().to_string_lossy();
        let plain = !sheet_name.is_empty()
            && sheet_name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
            && !sheet_name.starts_with(|c: char| c.is_ascii_digit());
        if plain {
            format!("{sheet_name}!{name}")
        } else {
            format!("'{}'!{name}", sheet_name.replace('\'', "''"))
        }
    }
    fn names_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_names(target, |_, names| {
            no_args(call)?;
            Ok(AutoValue::I4(names.len() as i32))
        })
    }
    fn names_parent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_names(target, |meta, _| {
            no_args(call)?;
            if let ObjectKey::SheetNames { workbook, sheet } = target.key {
                return Ok(AutoValue::Object(object(
                    "Worksheet",
                    ObjectKey::Worksheet { workbook, sheet },
                )));
            }
            Ok(AutoValue::Object(object(
                "Workbook",
                ObjectKey::Workbook(meta.workbook),
            )))
        })
    }
    fn names_application(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_names(target, |_, _| {
            self.fallback.application_member(target, call)
        })
    }
    pub(super) fn with_name(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        mut f: impl FnMut(&mut Access<'_>, &BookView, &calc_doc_model::DefinedName) -> Reply,
    ) -> Reply {
        self.with_target(target, |access, meta| {
            no_args(call)?;
            let ObjectKey::Name { id, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            let node = meta
                .model
                .definitions()
                .name_table()
                .get(id)
                .ok_or_else(|| AutoError::excel(1004, ""))?;
            f(access, meta, node.definition())
        })
    }
    fn name_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_name(target, call, |_, meta, definition| {
            Ok(AutoValue::text(&Self::name_display(meta, definition)))
        })
    }

    fn name_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.mutate_with_owner(target, call, "dc-hv1sx", |session, _| {
            let ObjectKey::Name { id, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            let names = session.host().model().definitions().name_table();
            let node = names.get(id).ok_or_else(|| AutoError::excel(1004, ""))?;
            let definition = node.definition();
            Ok(crate::SessionCommand::Command(crate::WorkbookCommand::Name(crate::NameEdit {
                id: Some(id),
                version: Some(node.binding_version()),
                scope: definition.scope,
                name: definition.name.clone(),
                formula: None,
            })))
        })
    }

    fn put_name_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let formula = self.formula_argument(value).ok_or_else(geometry::type_mismatch)??;
        let formula = if call.member.name.ends_with("Local") { self.formula_of_region(&formula)? } else { formula };
        if call.member.name.contains("R1C1") && !matches!(value, AutoValue::Object(_)) {
            // Its relative references are kept from A1, as those of a name that `Names.Add` makes.
            let formula = self.with_name(target, &call.with(Vec::new()), |_, meta, definition| {
                let sheet = match definition.scope {
                    calc_doc_model::NameScope::Sheet(sheet) => Some(sheet),
                    calc_doc_model::NameScope::Workbook => self.book_active(meta).map(CellKey::sheet).or_else(|| meta.model.sheets().first().map(|sheet| sheet.id())),
                };
                sheet.and_then(|sheet| calc_engine::convert_defined_name_r1c1(&meta.model, formula.strip_prefix('=').unwrap_or(&formula), sheet))
                    .map(|formula| AutoValue::text(&formula))
                    .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))
            })?;
            let formula = formula.as_text().unwrap_or_default();
            return self.change_name(target, call, |definition| definition.formula.clone_from(&formula));
        }
        let formula = self.with_name(target, &call.with(Vec::new()), |_, meta, _| {
            Ok(AutoValue::text(&self.book_active(meta).map_or_else(|| formula.clone(), |at| super::structure::own_sheet(&meta.model, &formula, at.sheet()))))
        })?;
        let formula = formula.as_text().unwrap_or_default();
        self.change_name(target, call, |definition| definition.formula.clone_from(&formula))
    }

    /// `formula` in US English, given as the region writes it.
    pub(super) fn formula_of_region(&self, formula: &str) -> Result<String, AutoError> {
        super::local_text::read(self.metadata()?.formats.profile, formula)
            .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))
    }

    fn put_name_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let text = value.as_text().ok_or_else(geometry::type_mismatch)?;
        self.change_name(target, call, |definition| definition.name.clone_from(&text))
    }

    fn change_name(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut calc_doc_model::DefinedName)) -> Reply {
        self.mutate_with_owner(target, call, "dc-jiaqa", |session, _| {
            let ObjectKey::Name { id, .. } = target.key else { return Err(geometry::type_mismatch()) };
            let names = session.host().model().definitions().name_table();
            let node = names.get(id).ok_or_else(|| AutoError::excel(1004, ""))?;
            let mut definition = node.definition().clone();
            change(&mut definition);
            Ok(crate::SessionCommand::Command(crate::WorkbookCommand::Name(crate::NameEdit {
                id: Some(id),
                version: Some(node.binding_version()),
                scope: definition.scope,
                name: definition.name,
                formula: Some(definition.formula),
            })))
        })
    }

    fn name_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_name(target, call, |_, _, definition| {
            Ok(AutoValue::Bool(!definition.hidden))
        })
    }

    fn put_name_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let hidden = !geometry::boolean(call.arg(0))?;
        self.mutate(target, call, |session, _| {
            let ObjectKey::Name { id, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            let table = session.host().model().definitions().name_table();
            let name = table.get(id).ok_or_else(|| AutoError::excel(1004, ""))?;
            let mut snapshots = table.snapshot_keys(std::slice::from_ref(name.key()), false);
            let record = snapshots[0].records.iter_mut()
                .find(|record| record.origin == name.origin())
                .ok_or(AutoError::Disconnected)?;
            record.definition.hidden = hidden;
            Ok(crate::SessionCommand::Edit {
                edits: vec![crate::CellEdit::RestoreNames(snapshots)],
            })
        })
    }

    fn name_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_name(target, call, |_, meta, definition| {
            let member = call.member.name.as_str();
            let region = meta.formats.profile.filter(|_| member.ends_with("Local"));
            let text = |text: String| Ok(AutoValue::text(&super::local_text::shown(region, text)));
            // As people write it: the document keeps the function prefixes of a file.
            let written = calc_fml::assist::display_formula(&format!("={}", definition.formula.strip_prefix('=').unwrap_or(&definition.formula)));
            if matches!(member, "RefersToR1C1" | "RefersToR1C1Local") {
                use calc_fml::reference::ReferenceNotation::{A1, R1C1};

                let sheet = match definition.scope {
                    calc_doc_model::NameScope::Sheet(sheet) => Some(sheet),
                    calc_doc_model::NameScope::Workbook => self.book_active(meta)
                        .map(CellKey::sheet)
                        .or_else(|| meta.model.sheets().first().map(|sheet| sheet.id())),
                }
                .ok_or_else(|| AutoError::not_modelled(format!("{} without a worksheet", call.label()), OWNER))?;
                // Defined names in the document store offsets relative to A1,
                // regardless of the active cell where the name is evaluated.
                let origin = CellKey::new(sheet, 1, 1).expect("A1 is within the sheet");
                let formula = calc_engine::convert_formula_notation(
                    &meta.model, &written[1..], origin, A1, R1C1,
                )
                .ok_or_else(|| AutoError::not_modelled(format!("{} formula syntax", call.label()), OWNER))?;
                return text(crate::shown_name(&meta.model, &formula));
            }
            text(crate::shown_name(&meta.model, &written))
        })
    }
    fn name_application(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_name(target, call, |_, _, _| {
            self.fallback.application_member(target, call)
        })
    }
    fn name_parent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_name(target, call, |_, meta, definition| {
            if let calc_doc_model::NameScope::Sheet(sheet) = definition.scope {
                return Ok(AutoValue::Object(object(
                    "Worksheet",
                    ObjectKey::Worksheet {
                        workbook: meta.workbook,
                        sheet,
                    },
                )));
            }
            Ok(AutoValue::Object(object(
                "Workbook",
                ObjectKey::Workbook(meta.workbook),
            )))
        })
    }
    fn name_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_name(target, call, |access, meta, definition| {
            let at = self.book_active(&meta).ok_or_else(|| {
                AutoError::not_modelled("Name.RefersToRange without active worksheet", OWNER)
            })?;
            // Read from a sheet on which the name's text means this name and no other of the same text.
            let names = meta.model.definitions().name_table();
            let own = |sheet| names.lookup(calc_doc_model::NameScope::Sheet(sheet), &definition.name).is_none();
            let sheet = match definition.scope {
                calc_doc_model::NameScope::Sheet(sheet) => Some(sheet),
                calc_doc_model::NameScope::Workbook if own(at.sheet()) => Some(at.sheet()),
                calc_doc_model::NameScope::Workbook => meta.model.sheets().iter().map(|sheet| sheet.id()).find(|sheet| own(*sheet)),
            };
            let Some(at) = sheet.and_then(|sheet| CellKey::new(sheet, at.row(), at.column()).ok()) else {
                return Err(AutoError::not_modelled("Name.RefersToRange of a name that every worksheet has too", "dc-hsa5.6"));
            };
            let result = match &access {
                Access::Session(session, _) => {
                    session.host().resolve_reference_text(at, &definition.name)
                }
                _ => crate::resolve_reference_text(&meta.model, at, &definition.name),
            };
            match result {
                ReferenceTarget::Area(area) => {
                    self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells)
                }
                ReferenceTarget::Invalid => Err(AutoError::excel(1004, "")),
                // Several areas, or a formula: its value may be a range. A constant has none.
                _ => {
                    let session = Self::session_of(access, call)?;
                    let refused = |why: String| AutoError::not_modelled(format!("Name.RefersToRange: {why}"), "dc-hsa5.6");
                    let open = session.host().inspect_formula(at).map_err(|why| refused(why.to_string()))?;
                    let value = open
                        .evaluate_reference(&format!("={}", definition.name))
                        .map_err(|why| refused(crate::inspection_reason(&why).to_string()))?;
                    match value.as_reference().cloned() {
                        Some(range) => self.acquire(access, &range, RangeAxis::Cells),
                        None => Err(AutoError::excel(1004, "")),
                    }
                }
            }
        })
    }
}

/// The names that Excel makes itself, which its files hold with the prefix `_xlnm.` (ECMA-376 18.2.5).
const BUILT_IN_NAMES: [&str; 8] = [
    "Print_Area", "Print_Titles", "Criteria", "Extract", "Database", "_FilterDatabase", "Consolidate_Area", "Sheet_Title",
];

/// `Sheet1!Print_Area` as the file spells it; `None` where the text is no such name.
pub(super) fn stored_built_in_name(text: &str) -> Option<String> {
    let text = text.trim();
    let at = text.rfind('!').map_or(0, |at| at + 1);
    let name = BUILT_IN_NAMES.iter().find(|name| name.eq_ignore_ascii_case(&text[at..]))?;
    Some(format!("{}_xlnm.{name}", &text[..at]))
}
