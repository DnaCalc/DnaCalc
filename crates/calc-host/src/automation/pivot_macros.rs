//! Making and arranging PivotTables from macros (dc-2y7n7): `PivotCaches.Create`, `CreatePivotTable`, the fields and
//! items of a PivotTable, and its settings. Every change is one that the page makes too: this module names it as
//! Microsoft's documentation of the members does.
use super::pivot_tables::{OWNER, gone, pivot_tables_on};
use super::*;
use crate::{PivotBaseItem, PivotDesign, PivotFieldSubtotals, PivotForm, PivotShowAs, PivotSort, PivotSubtotals, PivotValueChange, PivotValueField, SessionCommand, CellEdit, HostState};
use calc_doc_model::pivot::{PivotCache, PivotItem, PivotTable};
use calc_object_model::{BookPart, PivotFieldKey, PivotFieldSet, PivotItemSet, ReportItem};

/// `XlPivotFieldOrientation`.
const HIDDEN: i64 = 0;
const ROW: i64 = 1;
const COLUMN: i64 = 2;
const PAGE: i64 = 3;
const DATA: i64 = 4;
/// `xlManual`, the order of a field that is not sorted.
const MANUAL: i64 = -4135;

/// `XlConsolidationFunction` and the summary's name in a file.
const FUNCTIONS: [(i32, &str); 11] = [
    (-4157, "sum"), (-4112, "count"), (-4106, "average"), (-4136, "max"), (-4139, "min"), (-4149, "product"),
    (-4113, "countNums"), (-4155, "stdDev"), (-4156, "stdDevp"), (-4164, "var"), (-4165, "varp"),
];

/// `XlPivotFieldCalculation`.
const CALCULATIONS: [(i32, PivotShowAs); 15] = [
    (-4143, PivotShowAs::Normal), (2, PivotShowAs::Difference), (3, PivotShowAs::PercentOf), (4, PivotShowAs::PercentDifference),
    (5, PivotShowAs::RunningTotal), (6, PivotShowAs::PercentOfRow), (7, PivotShowAs::PercentOfColumn), (8, PivotShowAs::PercentOfTotal),
    (9, PivotShowAs::Index), (10, PivotShowAs::PercentOfParentRow), (11, PivotShowAs::PercentOfParentColumn),
    (12, PivotShowAs::PercentOfParent), (13, PivotShowAs::PercentOfRunningTotal), (14, PivotShowAs::RankAscending),
    (15, PivotShowAs::RankDescending),
];

/// The Boolean properties of a PivotTable that are one attribute of its file each, with the value a file without the
/// attribute means (ECMA-376 18.10.1.73).
const FLAGS: [(&str, &str, bool); 26] = [
    ("ColumnGrand", "rowGrandTotals", true),
    ("RowGrand", "colGrandTotals", true),
    ("HasAutoFormat", "useAutoFormatting", false),
    ("DisplayErrorString", "showError", false),
    ("DisplayNullString", "showMissing", true),
    ("EnableDrilldown", "enableDrill", true),
    ("EnableFieldDialog", "enableFieldProperties", true),
    ("EnableWizard", "enableWizard", true),
    ("EnableDataValueEditing", "editData", false),
    ("MergeLabels", "mergeItem", false),
    ("PreserveFormatting", "preserveFormatting", true),
    ("PrintTitles", "fieldPrintTitles", false),
    ("RepeatItemsOnEachPrintedPage", "itemPrintTitles", false),
    ("PrintDrillIndicators", "printDrill", false),
    ("TotalsAnnotation", "asteriskTotals", false),
    ("SubtotalHiddenPageItems", "subtotalHiddenItems", false),
    ("ShowPageMultipleItemLabel", "showMultipleLabel", true),
    ("VisualTotals", "visualTotals", true),
    ("DisplayFieldCaptions", "showHeaders", true),
    ("DisplayContextTooltips", "showDataTips", true),
    ("DisplayMemberPropertyTooltips", "showMemberPropertyTips", true),
    ("ShowDrillIndicators", "showDrill", true),
    ("InGridDropZones", "gridDropZones", false),
    ("AllowMultipleFilters", "multipleFieldFilters", true),
    ("SortUsingCustomLists", "customListSort", true),
    ("FieldListSortAscending", "fieldListSortAscending", false),
];

/// Its texts, with what Excel says where the file has none.
const TEXTS: [(&str, &str, &str); 6] = [
    ("ErrorString", "errorCaption", ""),
    ("NullString", "missingCaption", ""),
    ("GrandTotalName", "grandTotalCaption", "Grand Total"),
    ("CompactLayoutRowHeader", "rowHeaderCaption", "Row Labels"),
    ("CompactLayoutColumnHeader", "colHeaderCaption", "Column Labels"),
    ("Tag", "tag", ""),
];

/// PivotTable Style Options.
const STYLE_FLAGS: [(&str, &str); 5] = [
    ("ShowTableStyleRowHeaders", "showRowHeaders"),
    ("ShowTableStyleColumnHeaders", "showColHeaders"),
    ("ShowTableStyleRowStripes", "showRowStripes"),
    ("ShowTableStyleColumnStripes", "showColStripes"),
    ("ShowTableStyleLastColumn", "showLastColumn"),
];

pub(super) fn flag(value: Option<&String>, default: bool) -> bool {
    value.map_or(default, |value| value != "0" && value != "false")
}

/// Excel's answer where a property has no value: the error value #N/A, and no error to trap.
pub(super) const NOT_AVAILABLE: AutoValue = AutoValue::Error(2042);

/// What a refused change says: the sentence of ours that names why, for a member that Excel has.
pub(super) fn refused(call: &Call<'_>) -> impl Fn(String) -> AutoError + use<> {
    let label = call.label();
    move |reason| {
        if crate::pivot_calculated::is_told(&reason) { AutoError::excel(1004, reason) } else { AutoError::not_modelled(format!("{label}: {reason}"), OWNER) }
    }
}

/// Excel's own refusal to set a property, or to read one.
pub(super) fn unable(call: &Call<'_>, class: &str) -> AutoError {
    let verb = if call.member.invoke == InvokeKind::Get || call.member.invoke == InvokeKind::Method { "get" } else { "set" };
    AutoError::excel(1004, format!("Unable to {verb} the {} property of the {class} class", call.member.name))
}

pub(super) fn cache_of<'a>(host: &'a HostState, table: &PivotTable) -> Result<&'a PivotCache, AutoError> {
    host.model().definitions().pivots().caches.caches.get(&table.cache_id).map(|cache| &**cache).ok_or_else(gone)
}

/// The name a source field shows: its own, or its column's.
fn source_name<'a>(table: &'a PivotTable, cache: &'a PivotCache, field: usize) -> Option<&'a str> {
    table.fields.get(field).and_then(|field| field.attributes.get("name")).or_else(|| cache.fields.get(field).map(|field| &field.name))
        .map(String::as_str)
}

pub(super) fn name_of(table: &PivotTable, cache: &PivotCache, key: PivotFieldKey) -> Option<String> {
    match key {
        PivotFieldKey::Source(field) => source_name(table, cache, field as usize).map(str::to_owned),
        PivotFieldKey::Data(place) => {
            let data = table.data_fields.get(place as usize)?;
            data.name.clone().or_else(|| source_name(table, cache, data.field as usize).map(str::to_owned))
        }
        PivotFieldKey::Values => Some(table.attributes.get("dataCaption").cloned().unwrap_or_else(|| "Values".into())),
    }
}

/// Stands for the field in the lists of items of a value field, which has none that show or that do not.
const NO_ITEMS: u32 = u32::MAX;

/// Stands for the field in an item that is a value field, which `Range.PivotItem` answers for the cells of its values.
pub(super) const VALUE_ITEMS: u32 = u32::MAX - 1;

/// Where a field stands: the rows, the columns, the report filters or the values, and its place there from zero.
pub(super) fn orientation(table: &PivotTable, key: PivotFieldKey) -> (i64, Option<usize>) {
    let axis = match key {
        PivotFieldKey::Data(place) => return (DATA, Some(place as usize)),
        PivotFieldKey::Values => -2,
        PivotFieldKey::Source(field) => field as i32,
    };
    let place = |fields: &[i32]| fields.iter().position(|&field| field == axis);
    if let Some(at) = place(&table.row_fields) {
        (ROW, Some(at))
    } else if let Some(at) = place(&table.column_fields) {
        (COLUMN, Some(at))
    } else if let Some(at) = table.page_fields.iter().position(|page| page.field as i32 == axis) {
        (PAGE, Some(at))
    } else if table.data_fields.iter().any(|data| data.field as i32 == axis) {
        (DATA, None)
    } else {
        (HIDDEN, None)
    }
}

/// The fields of a collection, in its order.
pub(super) fn fields_in(table: &PivotTable, cache: &PivotCache, set: PivotFieldSet) -> Vec<PivotFieldKey> {
    let axis = |fields: &[i32]| -> Vec<PivotFieldKey> {
        fields.iter().map(|&field| u32::try_from(field).map_or(PivotFieldKey::Values, PivotFieldKey::Source)).collect()
    };
    let sources = |shown: Option<bool>| (0..table.fields.len() as u32).map(PivotFieldKey::Source)
        .filter(move |&key| shown.is_none_or(|shown| (orientation(table, key).0 != HIDDEN) == shown));
    match set {
        PivotFieldSet::Row => axis(&table.row_fields),
        PivotFieldSet::Column => axis(&table.column_fields),
        PivotFieldSet::Page => table.page_fields.iter().map(|page| PivotFieldKey::Source(page.field)).collect(),
        PivotFieldSet::Data => (0..table.data_fields.len() as u32).map(PivotFieldKey::Data).collect(),
        PivotFieldSet::All => sources(None).chain((table.data_fields.len() > 1).then_some(PivotFieldKey::Values)).collect(),
        // A field that stands in the values alone is neither: its value fields are the ones that show.
        PivotFieldSet::Visible => sources(Some(true)).filter(|&key| orientation(table, key).0 != DATA)
            .chain((table.data_fields.len() > 1).then_some(PivotFieldKey::Values))
            .chain((0..table.data_fields.len() as u32).map(PivotFieldKey::Data)).collect(),
        PivotFieldSet::Hidden => sources(Some(false)).collect(),
        PivotFieldSet::Calculated => sources(None)
            .filter(|key| matches!(key, PivotFieldKey::Source(field) if crate::pivot_calculated::is_calculated(cache, *field as usize))).collect(),
    }
}

/// The field that `index` names among those of `set`: by its number, or by the name that it shows: a field with a
/// caption of its own isn't found by the name of its column any more.
pub(super) fn find_field(table: &PivotTable, cache: &PivotCache, set: PivotFieldSet, index: &AutoValue) -> Option<PivotFieldKey> {
    let fields = fields_in(table, cache, set);
    let Some(name) = index.as_text() else {
        return fields.get(usize::try_from(geometry::integer(index).ok()?.checked_sub(1)?).ok()?).copied();
    };
    let same = |other: &str| calc_value::workbook_names_equal(other, &name);
    let values = (0..table.data_fields.len() as u32).map(PivotFieldKey::Data).chain([PivotFieldKey::Values]);
    let more: Vec<_> = if set == PivotFieldSet::All { values.collect() } else { Vec::new() };
    fields.iter().chain(&more).copied().find(|&key| name_of(table, cache, key).is_some_and(|shown| same(&shown)))
}

/// The fields of a table as a change of its layout takes them.
struct Arrangement {
    rows: Vec<i32>,
    columns: Vec<i32>,
    pages: Vec<u32>,
    values: Vec<PivotValueField>,
}

impl Arrangement {
    fn of(table: &PivotTable) -> Self {
        Self {
            rows: table.row_fields.clone(),
            columns: table.column_fields.clone(),
            pages: table.page_fields.iter().map(|page| page.field).collect(),
            values: table.data_fields.iter().enumerate().map(|(place, data)| PivotValueField {
                existing: Some(place as u32),
                field: data.field,
                subtotal: data.subtotal.clone(),
                caption: data.name.clone().unwrap_or_default(),
            }).collect(),
        }
    }

    /// Takes a field off the rows, columns and report filters.
    fn remove(&mut self, axis: i32) {
        self.rows.retain(|&field| field != axis);
        self.columns.retain(|&field| field != axis);
        self.pages.retain(|&field| field as i32 != axis);
    }

    /// Adds a value field; `subtotal` and `caption` are Excel's own when they are not given.
    fn add_value(&mut self, cache: &PivotCache, field: u32, subtotal: Option<&str>, caption: Option<String>) {
        let subtotal = subtotal.unwrap_or(if crate::pivot_field_is_numeric(cache, field as usize) { "sum" } else { "count" });
        self.values.push(PivotValueField { existing: None, field, subtotal: subtotal.into(), caption: caption.unwrap_or_default() });
    }

    fn edits(mut self, host: &HostState, table: &PivotTable) -> Result<Vec<CellEdit>, String> {
        // Values stands among the fields while there are several value fields, in the columns unless it was moved.
        let several = self.values.len() > 1;
        if !several {
            self.remove(-2);
        } else if !self.rows.contains(&-2) && !self.columns.contains(&-2) {
            self.columns.push(-2);
        }
        crate::pivot::prepare_set_layout(
            host, table.area.sheet(), host.revision().get(), &table.part, self.rows, self.columns, self.pages, Some(self.values),
        )
    }
}

/// Lays `table` out again after a change of its own settings.
pub(super) fn relayout(host: &HostState, table: &PivotTable, change: impl FnOnce(&mut PivotTable)) -> Result<Vec<CellEdit>, String> {
    crate::pivot::relayout_one(host, host.model().definitions().pivots(), table, None, None, |changed, _| {
        change(changed);
        crate::pivot::room_above(changed)
    })
}

/// Sets a Boolean attribute; the value that a file without it means takes it away.
pub(super) fn set_flag(values: &mut std::collections::BTreeMap<String, String>, name: &str, on: bool, default: bool) {
    if on == default {
        values.remove(name);
    } else {
        values.insert(name.into(), if on { "1" } else { "0" }.into());
    }
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_macros(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("Workbook", "PivotCaches", Method, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, meta| Ok(book_part("PivotCaches", meta.workbook, BookPart::PivotCaches)))
        });
        handlers.on("PivotCaches", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, meta| Ok(AutoValue::I4(caches_in_use(meta).count() as i32)))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("PivotCaches", member, kind, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let index = geometry::integer(index)?;
                m.with_target(t, |_, meta| {
                    let id = usize::try_from(index - 1).ok().and_then(|index| caches_in_use(meta).nth(index))
                        .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                    Ok(AutoValue::Object(object("PivotCache", ObjectKey::PivotCache { workbook: meta.workbook, cache: id })))
                })
            });
        }
        handlers.on("PivotCaches", "Create", Method, Self::pivot_caches_create);
        handlers.on("PivotCaches", "Add", Method, Self::pivot_caches_create);
        handlers.on("PivotCache", "CreatePivotTable", Method, Self::create_pivot_table);
        handlers.on("PivotCache", "SourceType", Get, |m, t, c| m.read_cache(t, c, |_, cache| match cache.source_type.as_str() {
            "worksheet" => Ok(AutoValue::I4(1)),
            _ => Err(AutoError::not_modelled("PivotCache.SourceType of another source", OWNER)),
        }));
        handlers.on("PivotCache", "SourceData", Get, |m, t, c| m.read_cache(t, c, |meta, cache| source_text(meta, cache)));
        handlers.on("PivotCache", "Index", Get, |m, t, c| m.read_cache(t, c, |meta, cache| {
            Ok(AutoValue::I4(cache_index(meta, cache.id)))
        }));
        handlers.on("PivotCache", "RecordCount", Get, |m, t, c| m.read_cache(t, c, |_, cache| {
            let count = cache.snapshot.as_ref().map(|snapshot| snapshot.records.len() as u64).or(cache.record_count).unwrap_or(0);
            Ok(AutoValue::I4(i32::try_from(count).unwrap_or(i32::MAX)))
        }));
        handlers.on("PivotCache", "OLAP", Get, |m, t, c| m.read_cache(t, c, |_, cache| Ok(AutoValue::Bool(cache.source_type != "worksheet"))));
        handlers.on("PivotCache", "RefreshOnFileOpen", Get, |m, t, c| m.read_cache(t, c, |_, cache| Ok(AutoValue::Bool(flag(cache.attributes.get("refreshOnLoad"), false)))));
        handlers.on("PivotCache", "RefreshOnFileOpen", Put, |m, t, c| m.keep_cache(t, c, "refreshOnLoad", false));
        handlers.on("PivotCache", "EnableRefresh", Get, |m, t, c| m.read_cache(t, c, |_, cache| Ok(AutoValue::Bool(flag(cache.attributes.get("enableRefresh"), true)))));
        handlers.on("PivotCache", "EnableRefresh", Put, |m, t, c| m.keep_cache(t, c, "enableRefresh", true));
        handlers.on("PivotCache", "MissingItemsLimit", Get, |m, t, c| m.read_cache(t, c, |_, cache| {
            Ok(AutoValue::I4(cache.attributes.get("missingItemsLimit").and_then(|limit| limit.parse().ok()).unwrap_or(-1)))
        }));
        handlers.on("PivotCache", "MissingItemsLimit", Put, Self::put_missing_items);

        for (member, ..) in FLAGS {
            handlers.on("PivotTable", member, Get, |m, t, c| {
                let (_, attribute, default) = named(FLAGS, c, |entry| entry.0)?;
                m.read_table(t, c, |_, table| Ok(AutoValue::Bool(flag(table.attributes.get(attribute), default))))
            });
            handlers.on("PivotTable", member, Put, |m, t, c| {
                let (_, attribute, default) = named(FLAGS, c, |entry| entry.0)?;
                let on = boolean_arg(c)?;
                m.set_table(t, c, |table| flag(table.attributes.get(attribute), default) != on, |table| set_flag(&mut table.attributes, attribute, on, default))
            });
        }
        for (member, ..) in TEXTS {
            handlers.on("PivotTable", member, Get, |m, t, c| {
                let (_, attribute, default) = named(TEXTS, c, |entry| entry.0)?;
                m.read_table(t, c, |_, table| Ok(AutoValue::text(table.attributes.get(attribute).map_or(default, String::as_str))))
            });
            handlers.on("PivotTable", member, Put, |m, t, c| {
                let (_, attribute, default) = named(TEXTS, c, |entry| entry.0)?;
                let text = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
                if text.encode_utf16().count() > 255 {
                    return Err(unable(c, "PivotTable"));
                }
                m.set_table(t, c, |table| table.attributes.get(attribute).map_or(default, String::as_str) != text, |table| {
                    if text == default {
                        table.attributes.remove(attribute);
                    } else {
                        table.attributes.insert(attribute.into(), text.clone());
                    }
                })
            });
        }
        fn shown(table: &PivotTable, attribute: &str) -> bool {
            flag(table.style.as_ref().and_then(|style| style.attributes.get(attribute)), false)
        }
        for (member, _) in STYLE_FLAGS {
            handlers.on("PivotTable", member, Get, |m, t, c| {
                let (_, attribute) = named(STYLE_FLAGS, c, |entry| entry.0)?;
                m.read_table(t, c, |_, table| Ok(AutoValue::Bool(shown(table, attribute))))
            });
            handlers.on("PivotTable", member, Put, |m, t, c| {
                let (_, attribute) = named(STYLE_FLAGS, c, |entry| entry.0)?;
                let on = boolean_arg(c)?;
                m.set_table(t, c, |table| shown(table, attribute) != on, |table| {
                    let style = table.style.get_or_insert_with(Default::default);
                    style.attributes.insert(attribute.into(), if on { "1" } else { "0" }.into());
                })
            });
        }
        // The TableStyle object, whose default member is its name.
        handlers.on("PivotTable", "TableStyle2", Get, |m, t, c| m.read_table(t, c, |meta, table| {
            Ok(table.style.as_ref().and_then(|style| style.attributes.get("name")).filter(|name| !name.is_empty()).map_or(AutoValue::text(""), |name| {
                AutoValue::Object(object("TableStyle", ObjectKey::BookPart { workbook: meta.workbook, part: BookPart::TableStyle(name.clone()) }))
            }))
        }));
        handlers.on("PivotTable", "TableStyle2", Put, |m, t, c| {
            let name = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
            m.edit_table(t, c, |host, table| {
                let known = calc_doc::pivot_style::built_in_pivot_styles().find(|known| calc_value::workbook_names_equal(known, &name))
                    .map(str::to_owned)
                    .or_else(|| host.styles().table_styles.iter().flat_map(|styles| &styles.custom).map(|style| &style.name).find(|known| calc_value::workbook_names_equal(known, &name)).cloned());
                // Excel takes the name of a style that isn't there. The table then has none (16.0.20729, dc-2y7n7.1).
                crate::prepare_pivot_design(host, table.area.first(), &PivotDesign::Style(known)).map_err(refused(c))
            })
        });
        handlers.on("PivotTable", "CompactRowIndent", Get, |m, t, c| m.read_table(t, c, |_, table| Ok(AutoValue::I4(crate::pivot_settings(table).indent as i32))));
        handlers.on("PivotTable", "CompactRowIndent", Put, |m, t, c| m.put_settings(t, c, 127, |settings, value| settings.indent = value));
        handlers.on("PivotTable", "PageFieldWrapCount", Get, |m, t, c| m.read_table(t, c, |_, table| Ok(AutoValue::I4(crate::pivot_settings(table).filters_per_line as i32))));
        handlers.on("PivotTable", "PageFieldWrapCount", Put, |m, t, c| m.put_settings(t, c, 255, |settings, value| settings.filters_per_line = value));
        handlers.on("PivotTable", "PageFieldOrder", Get, |m, t, c| m.read_table(t, c, |_, table| {
            Ok(AutoValue::I4(if crate::pivot_settings(table).filters_across { 2 } else { 1 }))
        }));
        // xlDownThenOver is 1 and xlOverThenDown 2, as documented and as Excel reads them.
        handlers.on("PivotTable", "PageFieldOrder", Put, |m, t, c| m.put_settings(t, c, 2, |settings, value| settings.filters_across = value == 2));
        // These have no attribute that we read; a recorded macro writes them with the value Excel has anyway.
        for member in ["ShowValuesRow", "CalculatedMembersInFilters"] {
            handlers.on("PivotTable", member, Get, |m, t, c| m.read_table(t, c, |_, _| Ok(AutoValue::Bool(false))));
            handlers.on("PivotTable", member, Put, |m, t, c| {
                if boolean_arg(c)? {
                    return Err(AutoError::not_modelled(format!("{} = True", c.label()), OWNER));
                }
                m.read_table_any(t, |_, _| Ok(AutoValue::Empty))
            });
        }
        handlers.on("PivotTable", "SaveData", Get, |m, t, c| m.read_table(t, c, |_, _| Ok(AutoValue::Bool(true))));
        handlers.on("PivotTable", "SaveData", Put, |m, t, c| {
            if !boolean_arg(c)? {
                return Err(AutoError::not_modelled("PivotTable.SaveData = False", OWNER));
            }
            m.read_table_any(t, |_, _| Ok(AutoValue::Empty))
        });
        // A table is laid out again at each change; with ManualUpdate Excel waits for the last, whose result is the same.
        handlers.on("PivotTable", "ManualUpdate", Get, |m, t, c| m.read_table(t, c, |_, _| Ok(AutoValue::Bool(false))));
        handlers.on("PivotTable", "ManualUpdate", Put, |m, t, c| {
            boolean_arg(c)?;
            m.read_table_any(t, |_, _| Ok(AutoValue::Empty))
        });
        handlers.on("PivotTable", "Update", Method, |m, t, c| m.read_table(t, c, |_, _| Ok(AutoValue::Empty)));
        handlers.on("PivotTable", "Name", Put, |m, t, c| {
            let name = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
            m.edit_table(t, c, |host, table| crate::prepare_pivot_rename(host, table.area.first(), &name).map_err(|_| unable(c, "PivotTable")))
        });
        handlers.on("PivotTable", "SourceData", Put, Self::change_pivot_source);
        handlers.on("PivotTable", "ChangePivotCache", Method, Self::change_pivot_source);
        handlers.on("PivotTable", "SourceData", Get, |m, t, c| m.read_table(t, c, |meta, table| {
            let cache = meta.model.definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(gone)?;
            source_text(meta, cache)
        }));
        handlers.on("PivotTable", "RowAxisLayout", Method, |m, t, c| {
            let form = match one_number(c)? {
                0 => PivotForm::Compact,
                1 => PivotForm::Tabular,
                2 => PivotForm::Outline,
                _ => return Err(AutoError::excel(1004, "RowAxisLayout method of PivotTable class failed")),
            };
            m.design_table(t, c, PivotDesign::Form(form))
        });
        handlers.on("PivotTable", "SubtotalLocation", Method, |m, t, c| {
            let place = match one_number(c)? {
                1 => PivotSubtotals::Top,
                2 => PivotSubtotals::Bottom,
                _ => return Err(AutoError::excel(1004, "SubtotalLocation method of PivotTable class failed")),
            };
            // It moves the subtotals that there are, and adds none.
            m.edit_table(t, c, |host, table| relayout(host, table, |table| for field in &mut table.fields {
                set_flag(&mut field.attributes, "subtotalTop", place == PivotSubtotals::Top, true);
            }).map_err(refused(c)))
        });
        handlers.on("PivotTable", "RepeatAllLabels", Method, |m, t, c| {
            let repeat = match one_number(c)? {
                1 => false,
                2 => true,
                _ => return Err(AutoError::excel(1004, "RepeatAllLabels method of PivotTable class failed")),
            };
            m.design_table(t, c, PivotDesign::RepeatLabels(repeat))
        });
        handlers.on("PivotTable", "ClearTable", Method, |m, t, c| {
            no_args(c)?;
            m.edit_table(t, c, |host, table| {
                let mut edits = Arrangement { rows: Vec::new(), columns: Vec::new(), pages: Vec::new(), values: Vec::new() }.edits(host, table).map_err(refused(c))?;
                // The captions and the layout go too. The style and the settings stay.
                if let Some(CellEdit::Pivots(state)) = edits.iter_mut().rev().find(|edit| matches!(edit, CellEdit::Pivots(_)))
                    && let Some(cleared) = std::sync::Arc::make_mut(state).sheets.values_mut().flat_map(|sheet| &mut sheet.tables).find(|other| other.part == table.part)
                {
                    let items: Vec<_> = cleared.fields.iter().map(|field| field.items.clone()).collect();
                    let (style, area, settings) = (cleared.style.clone(), cleared.area, cleared.attributes.clone());
                    *cleared = crate::pivot::empty_table(&table.name, &table.part, table.cache_id, area.first(), items.len());
                    (cleared.style, cleared.area) = (style, area);
                    let gone = |name: &str| name.ends_with("Caption") || ["compact", "outline", "compactData", "outlineData", "gridDropZones"].contains(&name);
                    cleared.attributes.extend(settings.into_iter().filter(|(name, _)| !gone(name)));
                    for (field, items) in cleared.fields.iter_mut().zip(items) {
                        field.items = items;
                        for item in &mut field.items {
                            (item.caption, item.hidden, item.collapsed) = (None, false, false);
                        }
                    }
                }
                Ok(edits)
            })
        });
        handlers.on("PivotTable", "ClearAllFilters", Method, |m, t, c| {
            no_args(c)?;
            m.edit_table(t, c, |host, table| clear_filters(host, table, None, |_| true, true).map_err(refused(c)))
        });
        for member in ["RowRange", "ColumnRange", "DataBodyRange", "PageRange"] {
            handlers.on("PivotTable", member, Get, |m, t, c| {
                let pick = match c.member.name.as_str() {
                    "RowRange" => row_range as fn(&PivotTable) -> Option<GridArea>,
                    "ColumnRange" => column_range,
                    "DataBodyRange" => data_range,
                    _ => page_range,
                };
                let mut area = None;
                m.read_table(t, c, |_, table| {
                    area = Some(pick(table).ok_or_else(|| unable(c, "PivotTable"))?);
                    Ok(AutoValue::Empty)
                })?;
                let area = area.ok_or_else(gone)?;
                m.with_target(t, |access, _| m.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells))
            });
        }

        for member in ["PivotFields", "RowFields", "ColumnFields", "PageFields", "DataFields", "VisibleFields", "HiddenFields"] {
            let kind = if member == "PivotFields" { Method } else { Get };
            handlers.on("PivotTable", member, kind, |m, t, c| m.pivot_fields(t, c, match c.member.name.as_str() {
                "RowFields" => PivotFieldSet::Row,
                "ColumnFields" => PivotFieldSet::Column,
                "PageFields" => PivotFieldSet::Page,
                "DataFields" => PivotFieldSet::Data,
                "VisibleFields" => PivotFieldSet::Visible,
                "HiddenFields" => PivotFieldSet::Hidden,
                _ => PivotFieldSet::All,
            }));
        }
        handlers.on("PivotTable", "DataPivotField", Get, |m, t, c| {
            no_args(c)?;
            m.field_reply(t, |_, _| Ok(PivotFieldKey::Values))
        });
        for class in ["PivotFields", "CalculatedFields"] {
            handlers.on(class, "Count", Get, |m, t, c| {
                no_args(c)?;
                let ReportItem::PivotFields(_, set) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                m.read_table_any(t, |meta, table| {
                    let cache = meta.model.definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(gone)?;
                    Ok(AutoValue::I4(fields_in(table, cache, set).len() as i32))
                })
            });
        }
        handlers.on("PivotFields", "Item", Method, |m, t, c| {
            let ReportItem::PivotFields(_, set) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            m.pivot_fields(t, c, set)
        });
        handlers.on("PivotTable", "AddDataField", Method, Self::add_data_field);
        handlers.on("PivotTable", "AddFields", Method, Self::add_fields);
        Self::register_pivot_field(handlers);
        Self::register_pivot_members(handlers);
        Self::register_pivot_cells(handlers);
        Self::register_pivot_groups(handlers);
        Self::register_pivot_calculated(handlers);
        Self::register_pivot_select(handlers);
        Self::register_pivot_items(handlers);
    }

    fn register_pivot_field(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        for member in ["Name", "Caption", "Value", "_Default"] {
            handlers.on("PivotField", member, Get, |m, t, c| m.read_field(t, c, |_, table, cache, key| {
                name_of(table, cache, key).map(|name| AutoValue::text(&name)).ok_or_else(gone)
            }));
            handlers.on("PivotField", member, Put, Self::put_field_name);
        }
        handlers.on("PivotField", "SourceName", Get, |m, t, c| m.read_field(t, c, |_, table, cache, key| {
            let field = match key {
                PivotFieldKey::Source(field) => field,
                PivotFieldKey::Data(place) => table.data_fields.get(place as usize).ok_or_else(gone)?.field,
                PivotFieldKey::Values => return Ok(NOT_AVAILABLE),
            };
            cache.fields.get(field as usize).map(|field| AutoValue::text(&field.name)).ok_or_else(gone)
        }));
        handlers.on("PivotField", "Orientation", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| Ok(AutoValue::I4(match (key, orientation(table, key).0) {
            // Its value fields stand there, not the field itself.
            (PivotFieldKey::Source(_), DATA) => HIDDEN,
            (_, place) => place,
        } as i32))));
        handlers.on("PivotField", "Orientation", Put, Self::put_field_place);
        handlers.on("PivotField", "Position", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| {
            Ok(orientation(table, key).1.map_or(NOT_AVAILABLE, |place| AutoValue::I4(place as i32 + 1)))
        }));
        handlers.on("PivotField", "Position", Put, Self::put_position);
        handlers.on("PivotField", "Function", Get, |m, t, c| m.read_value(t, c, |look| {
            // A count of the numbers reads back as 11, though it is set with -4113 (Excel 16.0.20729).
            FUNCTIONS.iter().find(|(_, token)| *token == look.subtotal)
                .map(|(number, _)| AutoValue::I4(if *number == -4113 { 11 } else { *number })).ok_or_else(|| unable(c, "PivotField"))
        }));
        handlers.on("PivotField", "Function", Put, |m, t, c| {
            let subtotal = function(one_number(c)?).ok_or_else(|| unable(c, "PivotField"))?;
            // Beside calculated items there are no averages, and here Excel says no more than this.
            m.change_value(t, c, |_| Ok(PivotValueChange { subtotal: Some(subtotal.into()), ..PivotValueChange::default() })).map_err(|error| match error {
                AutoError::Excel { .. } => unable(c, "PivotField"),
                other => other,
            })
        });
        handlers.on("PivotField", "NumberFormat", Get, |m, t, c| {
            let ReportItem::PivotField(_, PivotFieldKey::Source(_)) = Self::report_key(t)?.2 else {
                return m.read_value(t, c, |look| Ok(AutoValue::text(&look.number_format)));
            };
            m.read_field(t, c, |_, table, cache, key| match key {
                PivotFieldKey::Source(field) if crate::pivot_field_is_numeric(cache, field as usize) => {
                    match table.fields.get(field as usize).and_then(|field| field.attributes.get("numFmtId")) {
                        None => Ok(AutoValue::text("General")),
                        Some(id) if id == "0" => Ok(AutoValue::text("General")),
                        Some(_) => Err(AutoError::not_modelled("PivotField.NumberFormat of a row, column or filter field with a format of its own", OWNER)),
                    }
                }
                _ => Err(unable(c, "PivotField")),
            })
        });
        handlers.on("PivotField", "NumberFormat", Put, |m, t, c| {
            let code = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
            m.change_value(t, c, |_| Ok(PivotValueChange { number_format: Some(code.clone()), ..PivotValueChange::default() }))
        });
        handlers.on("PivotField", "Calculation", Get, |m, t, c| m.read_value(t, c, |look| {
            CALCULATIONS.iter().find(|(_, show)| *show == look.show.0).map(|(number, _)| AutoValue::I4(*number)).ok_or_else(|| unable(c, "PivotField"))
        }));
        handlers.on("PivotField", "Calculation", Put, |m, t, c| {
            let number = one_number(c)?;
            let show = CALCULATIONS.iter().find(|(known, _)| i64::from(*known) == number).map(|(_, show)| *show).ok_or_else(|| unable(c, "PivotField"))?;
            m.change_value(t, c, |look| {
                // The base is named after the calculation, so it begins with the one there was, or the first there is.
                let first = look.show.1.and_then(|field| look.bases.iter().find(|base| base.0 == field)).or(look.bases.first());
                let field = first.map(|base| base.0).filter(|_| show.has_base_field());
                let item = look.show.2.or_else(|| first.and_then(|base| base.2.first()).map(|item| PivotBaseItem::Item(item.0))).filter(|_| show.has_base_item());
                Ok(PivotValueChange { show: Some((show, field, item)), ..PivotValueChange::default() })
            })
        });
        handlers.on("PivotField", "BaseField", Get, |m, t, c| m.read_value(t, c, |look| {
            look.show.1.ok_or_else(|| unable(c, "PivotField"))?;
            Ok(AutoValue::text(look.show.1.and_then(|field| look.bases.iter().find(|base| base.0 == field)).map_or("", |base| base.1.as_str())))
        }));
        handlers.on("PivotField", "BaseField", Put, |m, t, c| {
            let name = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
            m.change_value(t, c, |look| {
                let base = look.bases.iter().find(|base| calc_value::workbook_names_equal(&base.1, &name)).ok_or_else(|| unable(c, "PivotField"))?;
                let item = base.2.first().map(|item| PivotBaseItem::Item(item.0)).filter(|_| look.show.0.has_base_item());
                Ok(PivotValueChange { show: Some((look.show.0, Some(base.0), item)), ..PivotValueChange::default() })
            })
        });
        handlers.on("PivotField", "BaseItem", Get, |m, t, c| m.read_value(t, c, |look| Ok(AutoValue::text(match look.show {
            (_, _, None) => return Err(unable(c, "PivotField")),
            (_, _, Some(PivotBaseItem::Previous)) => "(previous)",
            (_, _, Some(PivotBaseItem::Next)) => "(next)",
            (_, Some(field), Some(PivotBaseItem::Item(item))) => look.bases.iter().find(|base| base.0 == field)
                .and_then(|base| base.2.iter().find(|held| held.0 == item)).map_or("", |item| item.1.as_str()),
            _ => "",
        }))));
        handlers.on("PivotField", "BaseItem", Put, |m, t, c| {
            let name = label_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
            m.change_value(t, c, |look| {
                let base = look.bases.iter().find(|base| Some(base.0) == look.show.1).ok_or_else(|| unable(c, "PivotField"))?;
                let item = match name.as_str() {
                    "(previous)" => PivotBaseItem::Previous,
                    "(next)" => PivotBaseItem::Next,
                    name => PivotBaseItem::Item(base.2.iter().find(|item| calc_value::workbook_names_equal(&item.1, name)).ok_or_else(|| unable(c, "PivotField"))?.0),
                };
                Ok(PivotValueChange { show: Some((look.show.0, look.show.1, Some(item))), ..PivotValueChange::default() })
            })
        });
        handlers.on("PivotField", "DataType", Get, |m, t, c| m.read_field(t, c, |_, table, cache, key| {
            // A calculated field says text, with its value fields (Excel 16.0.20729).
            if super::pivot_calculated_members::calculated(table, cache, key).is_some() {
                return Ok(AutoValue::I4(-4158));
            }
            let field = match key {
                PivotFieldKey::Source(field) => field,
                PivotFieldKey::Data(_) => return Ok(AutoValue::I4(-4145)),
                PivotFieldKey::Values => return Ok(AutoValue::I4(-4158)),
            };
            let kinds = |is: fn(&PivotItem) -> bool| {
                let mut items = field_values(cache, field as usize).filter(|item| !matches!(item, PivotItem::Missing)).peekable();
                items.peek().is_some() && items.all(is)
            };
            Ok(AutoValue::I4(if kinds(|item| matches!(item, PivotItem::Number(_))) { -4145 } else if kinds(|item| matches!(item, PivotItem::Date(_))) { 2 } else { -4158 }))
        }));
        handlers.on("PivotField", "Subtotals", Get, |m, t, c| {
            let index = one_number(c)?;
            m.read_field_look(t, c, |look| Ok(AutoValue::Bool(match (&look.subtotals, index) {
                (PivotFieldSubtotals::Automatic, 1) => true,
                (PivotFieldSubtotals::Chosen(chosen), 2..=12) => chosen.contains(&FUNCTIONS[index as usize - 2].1),
                (_, 1..=12) => false,
                _ => return Err(unable(c, "PivotField")),
            })))
        });
        handlers.on("PivotField", "Subtotals", Put, Self::put_subtotals);
        handlers.on("PivotField", "LayoutForm", Get, |m, t, c| if Self::is_source(t)? { m.read_field_look(t, c, |look| Ok(AutoValue::I4(i32::from(look.form != PivotForm::Tabular)))) } else { m.read_table_any(t, |_, _| Ok(AutoValue::I4(0))) });
        handlers.on("PivotField", "LayoutForm", Put, |m, t, c| {
            let tabular = match one_number(c)? {
                0 => true,
                1 => false,
                _ => return Err(unable(c, "PivotField")),
            };
            m.change_field(t, c, |look| look.form = match (tabular, look.form) {
                (true, _) => PivotForm::Tabular,
                (false, PivotForm::Tabular) => PivotForm::Outline,
                (false, form) => form,
            })
        });
        handlers.on("PivotField", "LayoutSubtotalLocation", Get, |m, t, c| m.read_field_look(t, c, |look| Ok(AutoValue::I4(if look.subtotals_on_top { 1 } else { 2 }))));
        handlers.on("PivotField", "LayoutSubtotalLocation", Put, |m, t, c| {
            let top = match one_number(c)? {
                1 => true,
                2 => false,
                _ => return Err(unable(c, "PivotField")),
            };
            m.change_field(t, c, |look| look.subtotals_on_top = top)
        });
        fn held<'a>(look: &'a mut crate::PivotFieldLook, member: &str) -> &'a mut bool {
            match member {
                "LayoutBlankLine" => &mut look.blank_rows,
                "RepeatLabels" => &mut look.repeats_labels,
                _ => &mut look.shows_empty,
            }
        }
        for member in ["LayoutBlankLine", "RepeatLabels", "ShowAllItems"] {
            handlers.on("PivotField", member, Get, |m, t, c| {
                // Excel's odd answers for the fields that have no items.
                if let ReportItem::PivotField(_, key @ (PivotFieldKey::Data(_) | PivotFieldKey::Values)) = Self::report_key(t)?.2 && c.member.name == "ShowAllItems" {
                    return m.read_table_any(t, |_, _| Ok(if key == PivotFieldKey::Values { NOT_AVAILABLE } else { AutoValue::Bool(false) }));
                }
                m.read_field_look(t, c, |look| Ok(AutoValue::Bool(*held(&mut look.clone(), &c.member.name))))
            });
            handlers.on("PivotField", member, Put, |m, t, c| {
                let on = boolean_arg(c)?;
                m.change_field(t, c, |look| *held(look, &c.member.name) = on)
            });
        }
        handlers.on("PivotField", "LayoutCompactRow", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Ok(AutoValue::Bool(true)) };
            Ok(AutoValue::Bool(flag(table.fields.get(field as usize).and_then(|field| field.attributes.get("compact")), true)))
        }));
        handlers.on("PivotField", "LayoutCompactRow", Put, |m, t, c| {
            let on = boolean_arg(c)?;
            m.edit_field(t, c, |host, table, _, key| {
                let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                relayout(host, table, |table| set_flag(&mut table.fields[field as usize].attributes, "compact", on, true)).map_err(refused(c))
            })
        });
        handlers.on("PivotField", "AutoSort", Method, Self::auto_sort);
        handlers.on("PivotField", "_AutoSort", Method, Self::auto_sort);
        handlers.on("PivotField", "AutoSortOrder", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| {
            Ok(AutoValue::I4(match key {
                PivotFieldKey::Source(field) => match table.fields.get(field as usize).map(crate::pivot_filter::sorted_by) {
                    Some(PivotSort::Sorted { descending, .. }) => 1 + i32::from(descending),
                    _ => MANUAL as i32,
                },
                _ => return Err(unable(c, "PivotField")),
            }))
        }));
        handlers.on("PivotField", "AutoSortField", Get, |m, t, c| m.read_field(t, c, |_, table, cache, key| {
            let by = match key {
                PivotFieldKey::Source(field) => match table.fields.get(field as usize).map(crate::pivot_filter::sorted_by) {
                    Some(PivotSort::Sorted { by: Some(by), .. }) => PivotFieldKey::Data(by),
                    _ => key,
                },
                _ => return Err(unable(c, "PivotField")),
            };
            name_of(table, cache, by).map(|name| AutoValue::text(&name)).ok_or_else(gone)
        }));
        handlers.on("PivotField", "IsCalculated", Get, |m, t, c| m.read_field(t, c, |_, _, cache, key| {
            let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
            Ok(AutoValue::Bool(cache.fields.get(field as usize).is_some_and(|field| field.attributes.contains_key("formula"))))
        }));
        for member in ["ClearAllFilters", "ClearManualFilter", "ClearLabelFilters", "ClearValueFilters"] {
            handlers.on("PivotField", member, Method, |m, t, c| {
                no_args(c)?;
                // The filters by labels, those by values, and the ticks.
                let (rules, ticks) = match c.member.name.as_str() {
                    "ClearAllFilters" => ([true, true], true),
                    "ClearManualFilter" => ([false, false], true),
                    "ClearLabelFilters" => ([true, false], false),
                    _ => ([false, true], false),
                };
                m.edit_field(t, c, |host, table, _, key| {
                    let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                    clear_filters(host, table, Some(field), |by_value| rules[usize::from(by_value)], ticks).map_err(refused(c))
                })
            });
        }
        handlers.on("PivotField", "CurrentPage", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, ReportItem::PivotField(part, key)) = Self::report_key(t)? else { return Err(geometry::type_mismatch()) };
            m.read_field(t, c, |_, table, _, _| {
                let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                let page = table.page_fields.iter().find(|page| page.field == field).ok_or_else(|| unable(c, "PivotField"))?;
                Ok(report::report(workbook, sheet, "PivotItem", ReportItem::PivotItem(part.clone(), field, page.selected_item.and_then(|place| number_of(table, field, place as usize)))))
            })
        });
        for member in ["CurrentPage", "CurrentPageName"] {
            handlers.on("PivotField", member, Put, Self::put_current_page);
        }
        handlers.on("PivotField", "EnableMultiplePageItems", Get, |m, t, c| m.read_field(t, c, |_, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
            Ok(AutoValue::Bool(flag(table.fields.get(field as usize).and_then(|field| field.attributes.get("multipleItemSelectionAllowed")), false)))
        }));
        handlers.on("PivotField", "EnableMultiplePageItems", Put, |m, t, c| {
            let on = boolean_arg(c)?;
            m.edit_field(t, c, |host, table, _, key| {
                let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                let Some(page) = table.page_fields.iter().position(|page| page.field == field) else { return Err(unable(c, "PivotField")) };
                let saved = &table.fields[field as usize];
                if flag(saved.attributes.get("multipleItemSelectionAllowed"), false) == on {
                    return Ok(Vec::new());
                }
                if !on && saved.items.iter().any(|item| item.hidden) {
                    return Err(AutoError::not_modelled("PivotField.EnableMultiplePageItems = False with items hidden", OWNER));
                }
                relayout(host, table, |table| {
                    set_flag(&mut table.fields[field as usize].attributes, "multipleItemSelectionAllowed", on, false);
                    // The one item that was chosen stays the only one shown.
                    if let Some(only) = table.page_fields[page].selected_item.take() {
                        for (place, item) in table.fields[field as usize].items.iter_mut().enumerate().filter(|(_, item)| item.kind == "data") {
                            item.hidden = place != only as usize;
                        }
                    }
                }).map_err(refused(c))
            })
        });
    }

    fn register_pivot_items(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        for (member, kind) in [("PivotItems", Method), ("VisibleItems", Get), ("HiddenItems", Get), ("CalculatedItems", Method)] {
            handlers.on("PivotField", member, kind, |m, t, c| {
                let shown = match c.member.name.as_str() {
                    "VisibleItems" => PivotItemSet::Visible,
                    "HiddenItems" => PivotItemSet::Hidden,
                    "CalculatedItems" => PivotItemSet::Calculated,
                    _ => PivotItemSet::All,
                };
                let (workbook, sheet, ReportItem::PivotField(part, key)) = Self::report_key(t)? else { return Err(geometry::type_mismatch()) };
                let field = match key {
                    PivotFieldKey::Source(field) => field,
                    PivotFieldKey::Data(_) if shown != PivotItemSet::All => NO_ITEMS,
                    _ => return Err(AutoError::not_modelled("PivotItems of a value field", OWNER)),
                };
                if c.arg(0).is_missing() {
                    return m.read_table_any(t, |_, _| Ok(report::report(workbook, sheet, if shown == PivotItemSet::Calculated { "CalculatedItems" } else { "PivotItems" }, ReportItem::PivotItems(part.clone(), field, shown))));
                }
                m.pivot_item(t, c, field, shown)
            });
        }
        for class in ["PivotItems", "CalculatedItems"] {
            // PivotItems lists no default member of its own.
            for (member, kind) in [("Item", Method), ("_Default", Get)].into_iter().take(if class == "PivotItems" { 1 } else { 2 }) {
                handlers.on(class, member, kind, |m, t, c| {
                    let ReportItem::PivotItems(_, field, shown) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                    m.pivot_item(t, c, field, shown)
                });
            }
            handlers.on(class, "Count", Get, |m, t, c| {
                no_args(c)?;
                let ReportItem::PivotItems(_, field, shown) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                m.read_pivot_host(t, |host, table| Ok(AutoValue::I4(match (field, shown) {
                    (NO_ITEMS, _) => 0,
                    (_, PivotItemSet::Calculated) => cache_of(host, table)?.calculated_items.iter().filter(|own| own.field == field).count() as i32,
                    _ => listed(host, table, field, items_of(host, table, field)?, shown)?.len() as i32,
                })))
            });
        }
        for member in ["Name", "Caption", "Value", "_Default"] {
            handlers.on("PivotItem", member, Get, |m, t, c| m.read_item(t, c, |_, item| Ok(AutoValue::text(&item.1))));
            handlers.on("PivotItem", member, Put, |m, t, c| {
                let text = label_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
                m.edit_item(t, c, |host, table, field, item| {
                    crate::pivot::rename_item(host, host.model().definitions().pivots(), table, field as usize, item, &text).map_err(refused(c))
                })
            });
        }
        handlers.on("PivotItem", "SourceName", Get, |m, t, c| {
            let ReportItem::PivotItem(_, field, _) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            m.read_item(t, c, |(host, table), item| {
                let mut plain = table.clone();
                if let Some(item) = plain.fields[field as usize].items.get_mut(item.0) { item.caption = None; }
                Ok(AutoValue::text(&calc_engine::pivot::item_label(&plain, cache_of(host, table)?, field as usize, item.0).map_err(|_| gone())?))
            })
        });
        handlers.on("PivotItem", "Visible", Get, |m, t, c| m.read_item(t, c, |_, item| Ok(AutoValue::Bool(item.2))));
        handlers.on("PivotItem", "Visible", Put, |m, t, c| {
            let show = boolean_arg(c)?;
            m.edit_item(t, c, |host, table, field, at| {
                let choices = choices_of(host, table, field)?;
                let shown: Vec<_> = choices.items.iter().filter(|item| if item.0 == at { show } else { item.2 }).map(|item| item.0).collect();
                if shown.is_empty() {
                    return Err(unable(c, "PivotItem"));
                }
                crate::pivot_filter::tick_items(host, table, field as usize, &shown, &choices).map(Option::unwrap_or_default).map_err(refused(c))
            })
        });
        handlers.on("PivotItem", "Position", Get, |m, t, c| {
            let ReportItem::PivotItem(_, field, _) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            m.read_item(t, c, |(host, table), item| {
                // Only the items that a field on an axis shows are counted (Excel 16.0.20729).
                let on_axis = table.row_fields.iter().chain(&table.column_fields).any(|own| *own == field as i32);
                let place = items_of(host, table, field)?.iter().filter(|other| on_axis && other.2).position(|other| other.0 == item.0);
                Ok(place.map_or(NOT_AVAILABLE, |place| AutoValue::I4(place as i32 + 1)))
            })
        });
        handlers.on("PivotItem", "Position", Put, Self::put_item_position);
        for member in ["ShowDetail", "DrilledDown"] {
            handlers.on("PivotItem", member, Get, |m, t, c| {
                // That one is for OLAP sources.
                if c.member.name == "DrilledDown" {
                    return m.read_item(t, c, |_, _| Err(unable(c, "PivotItem")));
                }
                let ReportItem::PivotItem(_, field, _) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                m.read_item(t, c, |(_, table), item| Ok(AutoValue::Bool(!table.fields[field as usize].items.get(item.0).is_some_and(|item| item.collapsed))))
            });
            handlers.on("PivotItem", member, Put, |m, t, c| {
                let show = boolean_arg(c)?;
                m.edit_item(t, c, |host, table, field, at| expand(host, table, field, |place| place == at, show).map_err(refused(c)))
            });
            handlers.on("PivotField", member, Put, |m, t, c| {
                let show = boolean_arg(c)?;
                m.edit_field(t, c, |host, table, _, key| {
                    let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                    expand(host, table, field, |_| true, show).map_err(refused(c))
                })
            });
        }
    }

    /// The part of the PivotTable that `target` is or belongs to.
    fn pivot_part(target: &ObjectRef) -> Result<String, AutoError> {
        match Self::report_key(target)?.2 {
            ReportItem::PivotTable(part) | ReportItem::PivotFields(part, _) | ReportItem::PivotField(part, _) | ReportItem::PivotItems(part, ..)
            | ReportItem::PivotItem(part, ..) | ReportItem::PivotFilters(part, _) | ReportItem::PivotFilter(part, ..)
            | ReportItem::PivotCell(part, _) | ReportItem::PivotItemList(part, ..) | ReportItem::PivotLine(part, ..) => Ok(part),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// A read of the PivotTable that `target` is or belongs to.
    pub(super) fn read_table_any(&self, target: &ObjectRef, mut read: impl FnMut(&BookView, &PivotTable) -> Reply) -> Reply {
        let part = Self::pivot_part(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_target(target, |_, meta| {
            read(meta, pivot_tables_on(meta.model.definitions().pivots(), sheet)?.iter().find(|table| table.part == part).ok_or_else(gone)?)
        })
    }

    pub(super) fn read_table(&self, target: &ObjectRef, call: &Call<'_>, read: impl FnMut(&BookView, &PivotTable) -> Reply) -> Reply {
        no_args(call)?;
        self.read_table_any(target, read)
    }

    /// The same with the state of the host, for what the labels of dates need.
    pub(super) fn read_pivot_host(&self, target: &ObjectRef, mut read: impl FnMut(&HostState, &PivotTable) -> Reply) -> Reply {
        let part = Self::pivot_part(target)?;
        self.read_host(target, |session, sheet, _| {
            let host = session.host();
            read(host, pivot_tables_on(host.model().definitions().pivots(), sheet)?.iter().find(|table| table.part == part).ok_or_else(gone)?)
        })
    }

    pub(super) fn read_field(
        &self, target: &ObjectRef, call: &Call<'_>, mut read: impl FnMut(&BookView, &PivotTable, &PivotCache, PivotFieldKey) -> Reply,
    ) -> Reply {
        let ReportItem::PivotField(_, key) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        if call.member.invoke == InvokeKind::Get && call.member.name != "Subtotals" {
            no_args(call)?;
        }
        self.read_table_any(target, |meta, table| {
            read(meta, table, meta.model.definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(gone)?, key)
        })
    }

    /// What Value Field Settings holds of a value field.
    fn read_value(&self, target: &ObjectRef, call: &Call<'_>, mut read: impl FnMut(&crate::PivotValueLook) -> Reply) -> Reply {
        let ReportItem::PivotField(_, PivotFieldKey::Data(place)) = Self::report_key(target)?.2 else { return Err(unable(call, "PivotField")) };
        self.read_pivot_host(target, |host, table| read(&crate::pivot_value_look(host, table.area.first(), place).ok_or_else(gone)?))
    }

    /// What Field Settings holds of a source field.
    fn read_field_look(&self, target: &ObjectRef, call: &Call<'_>, mut read: impl FnMut(&crate::PivotFieldLook) -> Reply) -> Reply {
        self.read_field(target, call, |_, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Err(unable(call, "PivotField")) };
            read(&crate::pivot_field_look(table, field as usize).ok_or_else(gone)?)
        })
    }

    pub(super) fn read_item(
        &self, target: &ObjectRef, call: &Call<'_>, mut read: impl FnMut((&HostState, &PivotTable), &(usize, String, bool)) -> Reply,
    ) -> Reply {
        no_args(call)?;
        let ReportItem::PivotItem(_, field, item) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        let Some(item) = item else {
            return match call.member.name.as_str() {
                "Visible" => Ok(AutoValue::Bool(true)),
                "Name" | "Caption" | "Value" | "_Default" | "SourceName" => Ok(AutoValue::text("(All)")),
                _ => Err(unable(call, "PivotItem")),
            };
        };
        self.read_pivot_host(target, |host, table| {
            let named = matches!(call.member.name.as_str(), "Name" | "Caption" | "Value" | "_Default");
            if field == VALUE_ITEMS {
                let name = name_of(table, cache_of(host, table)?, PivotFieldKey::Data(item)).filter(|_| named).ok_or_else(|| unable(call, "PivotItem"))?;
                return Ok(AutoValue::text(&name));
            }
            let items = if named { items_of(host, table, field)? } else { unnamed_items(host, table, field)? };
            read((host, table), items.iter().find(|held| number_of(table, field, held.0) == Some(item)).ok_or_else(gone)?)
        })
    }

    /// Change the PivotTable that `target` is or belongs to. No edits are no change, and no step to undo.
    pub(super) fn edit_table(
        &self, target: &ObjectRef, call: &Call<'_>, mut plan: impl FnMut(&HostState, &PivotTable) -> Result<Vec<CellEdit>, AutoError>,
    ) -> Reply {
        let part = Self::pivot_part(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.edit_pivots(target, call, |session| {
            let host = session.host();
            let table = pivot_tables_on(host.model().definitions().pivots(), sheet)?.iter().find(|table| table.part == part).ok_or_else(gone)?;
            plan(host, table)
        })
    }

    /// Carries out a plan that puts a worksheet left of the active one, and shows that worksheet.
    pub(super) fn make_pivot_sheet(
        &self, target: &ObjectRef, call: &Call<'_>, mut plan: impl FnMut(&HostSession, &PivotTable, SheetId) -> Result<crate::PivotSheet, AutoError>,
    ) -> Reply {
        let part = Self::pivot_part(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let active = self.book_active(&meta).ok_or_else(gone)?;
            let table = pivot_tables_on(session.host().model().definitions().pivots(), sheet)?.iter().find(|table| table.part == part).ok_or_else(gone)?;
            let made = plan(session, table, active.sheet())?;
            let receipt = session.execute(SessionCommand::Edit { edits: made.edits });
            if let Some(error) = receipt.error {
                return Err(refused(call)(error.to_string()));
            }
            self.select_announced(session, calc_value::Selection { active: Some(made.at), areas: vec![made.selected] });
            Self::settle(session, receipt.recalc, call)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    fn edit_pivots(&self, target: &ObjectRef, call: &Call<'_>, mut plan: impl FnMut(&HostSession) -> Result<Vec<CellEdit>, AutoError>) -> Reply {
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let edits = plan(session)?;
            if edits.is_empty() {
                return Ok(AutoValue::Empty);
            }
            let receipt = session.execute(SessionCommand::Edit { edits });
            if let Some(error) = receipt.error {
                return Err(refused(call)(error.to_string()));
            }
            Self::settle(session, receipt.recalc, call)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    pub(super) fn set_table(&self, target: &ObjectRef, call: &Call<'_>, differs: impl Fn(&PivotTable) -> bool, change: impl Fn(&mut PivotTable)) -> Reply {
        self.edit_table(target, call, |host, table| {
            if !differs(table) {
                return Ok(Vec::new());
            }
            relayout(host, table, &change).map_err(refused(call))
        })
    }

    fn design_table(&self, target: &ObjectRef, call: &Call<'_>, design: PivotDesign) -> Reply {
        self.edit_table(target, call, |host, table| crate::prepare_pivot_design(host, table.area.first(), &design).map_err(refused(call)))
    }

    /// A number of PivotTable Options, up to `most`.
    fn put_settings(&self, target: &ObjectRef, call: &Call<'_>, most: u32, set: impl Fn(&mut crate::PivotSettings, u32)) -> Reply {
        let value = u32::try_from(one_number(call)?).ok().filter(|value| *value <= most).ok_or_else(|| unable(call, "PivotTable"))?;
        self.edit_table(target, call, |host, table| {
            let mut settings = crate::pivot_settings(table);
            set(&mut settings, value);
            crate::prepare_pivot_settings(host, table.area.first(), &settings).map_err(refused(call))
        })
    }

    pub(super) fn edit_field(
        &self, target: &ObjectRef, call: &Call<'_>,
        mut plan: impl FnMut(&HostState, &PivotTable, &PivotCache, PivotFieldKey) -> Result<Vec<CellEdit>, AutoError>,
    ) -> Reply {
        let ReportItem::PivotField(_, key) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        self.edit_table(target, call, |host, table| plan(host, table, cache_of(host, table)?, key))
    }

    fn change_value(
        &self, target: &ObjectRef, call: &Call<'_>, mut change: impl FnMut(&crate::PivotValueLook) -> Result<PivotValueChange, AutoError>,
    ) -> Reply {
        self.edit_field(target, call, |host, table, _, key| {
            let PivotFieldKey::Data(place) = key else { return Err(unable(call, "PivotField")) };
            let at = table.area.first();
            let look = crate::pivot_value_look(host, at, place).ok_or_else(gone)?;
            crate::prepare_pivot_value(host, at, place, &change(&look)?).map_err(refused(call))
        })
    }

    fn change_field(&self, target: &ObjectRef, call: &Call<'_>, mut change: impl FnMut(&mut crate::PivotFieldLook)) -> Reply {
        self.edit_field(target, call, |host, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Err(unable(call, "PivotField")) };
            let held = crate::pivot_field_look(table, field as usize).ok_or_else(gone)?;
            let mut look = held.clone();
            change(&mut look);
            if look == held {
                return Ok(Vec::new());
            }
            crate::prepare_pivot_field(host, table.area.first(), field, &look).map_err(refused(call))
        })
    }

    fn edit_item(
        &self, target: &ObjectRef, call: &Call<'_>, mut plan: impl FnMut(&HostState, &PivotTable, u32, usize) -> Result<Vec<CellEdit>, AutoError>,
    ) -> Reply {
        let ReportItem::PivotItem(_, field, Some(item)) = Self::report_key(target)?.2 else { return Err(unable(call, "PivotItem")) };
        self.edit_table(target, call, |host, table| {
            plan(host, table, field, place_of(table, field, item).ok_or_else(gone)?)
        })
    }

    // --- caches ------------------------------------------------------------------------------

    /// `PivotCaches.Create(SourceType, SourceData, Version)`, and `Add` of Excel 2003. The records are read when a
    /// PivotTable is made of them.
    fn pivot_caches_create(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 3 {
            return Err(geometry::bad_count());
        }
        match geometry::integer(call.arg(0))? {
            1 => {}
            2 | 3 | 4 | -4148 => return Err(AutoError::not_modelled("PivotCaches.Create of a source other than xlDatabase", OWNER)),
            _ => return Err(AutoError::excel(5, "Invalid procedure call or argument")),
        }
        let source = call.arg(1).clone();
        self.with_target(target, |access, meta| {
            let active = self.book_active(meta).ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))?;
            let text = match &source {
                AutoValue::Object(_) => {
                    let range = self.range_argument(access, meta, &source, None)?;
                    let [area] = range.areas() else { return Err(geometry::type_mismatch()) };
                    let sheet = meta.model.sheet_by_id(area.sheet()).ok_or_else(gone)?.name().text().to_string_lossy();
                    qualified_address(&sheet, &[*area])
                }
                text => {
                    let text = report::text_arg(text)?;
                    a1_text(meta, &text, active)
                }
            };
            let number = self.with_book_state(|state| {
                state.pivot_records += 1;
                state.pivot_records
            });
            Ok(book_part("PivotCache", meta.workbook, BookPart::PivotRecords(text, active.sheet(), number)))
        })
    }

    /// `PivotTable.ChangePivotCache(PivotCache)` and `SourceData = `: other records for the PivotTable, named by a text or
    /// by a cache. It gets a cache of its own, also where it is given that of another PivotTable.
    fn change_pivot_source(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [source] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let mut made = None;
        let mut named = None;
        self.with_target(target, |_, meta| {
            let (_, sheet, _) = Self::report_key(target)?;
            let corner = CellKey::new(sheet, 1, 1).map_err(|_| gone())?;
            named = Some(match source {
                AutoValue::Object(ObjectRef { key: ObjectKey::BookPart { part: BookPart::PivotRecords(text, active, number), .. }, .. }) => {
                    made = Some(*number);
                    (text.clone(), *active)
                }
                AutoValue::Object(cache @ ObjectRef { key: ObjectKey::PivotCache { .. }, .. }) => {
                    let id = self.cache_id(meta, cache)?.ok_or_else(gone)?;
                    let held = meta.model.definitions().pivots().caches.caches.get(&id).ok_or_else(gone)?;
                    (a1_text(meta, &source_words(&meta.model, held)?, corner), sheet)
                }
                AutoValue::Object(_) => return Err(geometry::type_mismatch()),
                text => (a1_text(meta, &report::text_arg(text)?, corner), sheet),
            });
            Ok(AutoValue::Empty)
        })?;
        let (text, sheet) = named.ok_or_else(gone)?;
        self.edit_table(target, call, |host, table| {
            crate::pivot_design::prepare_pivot_source(host, table.area.first(), records(&text, sheet)?).map_err(refused(call))
        })?;
        if let Some(number) = made {
            let mut id = None;
            self.read_table_any(target, |_, table| {
                id = Some(table.cache_id);
                Ok(AutoValue::Empty)
            })?;
            self.with_book_state(|state| state.pivot_caches.extend(id.map(|id| (number, id))));
        }
        Ok(AutoValue::Empty)
    }

    /// The cache that `target` names. One from `PivotCaches.Create` is the cache of the first PivotTable made of it.
    fn cache_id(&self, meta: &BookView, target: &ObjectRef) -> Result<Option<u32>, AutoError> {
        match &target.key {
            ObjectKey::PivotCache { cache, .. } => Ok(Some(*cache)),
            ObjectKey::BookPart { part: BookPart::PivotRecords(_, _, number), .. } => {
                Ok(self.with_book_state(|state| state.pivot_caches.get(number).copied())
                    .filter(|id| meta.model.definitions().pivots().caches.caches.contains_key(id)))
            }
            _ => Err(geometry::type_mismatch()),
        }
    }

    pub(super) fn read_cache(&self, target: &ObjectRef, call: &Call<'_>, mut read: impl FnMut(&BookView, &PivotCache) -> Reply) -> Reply {
        no_args(call)?;
        self.with_target(target, |access, meta| {
            if let Some(id) = self.cache_id(meta, target)? {
                return read(meta, meta.model.definitions().pivots().caches.caches.get(&id).ok_or_else(gone)?);
            }
            // Before a PivotTable is made of it, it holds the name of its records and nothing else.
            let (Access::Session(session, _), ObjectKey::BookPart { part: BookPart::PivotRecords(text, sheet, _), .. }) = (access, &target.key) else {
                return Err(AutoError::not_modelled(format!("{} before a PivotTable was made", call.label()), OWNER));
            };
            let (_, (source_sheet, source_range, source_name)) = records(text, *sheet)?.of(session.host()).map_err(|_| unable(call, "PivotCache"))?;
            read(meta, &PivotCache {
                id: 0, part: String::new(), records_part: None, record_count: None, source_type: "worksheet".into(), source_connection_id: None,
                source_sheet, source_range, source_name, source_part: None, calculated_items: Vec::new(), fields: Vec::new(),
                attributes: Default::default(), unsupported: Vec::new(), slicer_id: None,
                snapshot: None,
            })
        })
    }

    /// A setting of a cache, saved with it.
    fn keep_cache(&self, target: &ObjectRef, call: &Call<'_>, attribute: &'static str, default: bool) -> Reply {
        let on = boolean_arg(call)?;
        self.edit_cache(target, call, |cache| {
            let differs = flag(cache.attributes.get(attribute), default) != on;
            set_flag(&mut cache.attributes, attribute, on, default);
            Ok(differs)
        })
    }

    fn edit_cache(&self, target: &ObjectRef, call: &Call<'_>, mut change: impl FnMut(&mut PivotCache) -> Result<bool, AutoError>) -> Reply {
        self.edit_pivots(target, call, |session| {
            let host = session.host();
            let mut state = (**host.model().definitions().pivots()).clone();
            let id = match &target.key {
                ObjectKey::PivotCache { cache, .. } => Some(*cache),
                _ => self.cache_id(&*self.metadata()?, target)?,
            }.ok_or_else(|| AutoError::not_modelled(format!("{} before a PivotTable was made", call.label()), OWNER))?;
            let cache = state.caches.caches.get_mut(&id).ok_or_else(gone)?;
            if !change(std::sync::Arc::make_mut(cache))? {
                return Ok(Vec::new());
            }
            Ok(vec![CellEdit::Pivots(std::sync::Arc::new(state))])
        })
    }

    /// `PivotCache.MissingItemsLimit`: `xlMissingItemsDefault` is no limit of its own.
    fn put_missing_items(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let limit = match one_number(call)? {
            -1 => None,
            0 => Some("0"),
            // xlMissingItemsMax, and xlMissingItemsMax2 of the newer files.
            32_500 | 1_048_576 => Some("32500"),
            _ => return Err(unable(call, "PivotCache")),
        };
        self.edit_cache(target, call, |cache| {
            let differs = cache.attributes.get("missingItemsLimit").map(String::as_str) != limit;
            match limit {
                Some(limit) => cache.attributes.insert("missingItemsLimit".into(), limit.into()),
                None => cache.attributes.remove("missingItemsLimit"),
            };
            Ok(differs)
        })
    }

    /// `PivotCache.CreatePivotTable(TableDestination, TableName, ReadData, DefaultVersion)`: an empty PivotTable. Without
    /// a destination it stands on a worksheet of its own.
    fn create_pivot_table(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let failed = || AutoError::excel(1004, "Application-defined or object-defined error");
        let (workbook, text, active, number) = &match &target.key {
            ObjectKey::BookPart { workbook, part: BookPart::PivotRecords(text, active, number) } => (*workbook, text.to_string(), *active, Some(*number)),
            // The cache that another PivotTable reads: the new one shares it.
            ObjectKey::PivotCache { workbook, cache } => {
                let meta = self.metadata()?;
                self.validate(target, &meta)?;
                let active = self.book_active(&meta).ok_or_else(failed)?;
                let cache = meta.model.definitions().pivots().caches.caches.get(cache).ok_or_else(gone)?;
                (*workbook, a1_text(&meta, &source_words(&meta.model, cache)?, active), active.sheet(), None)
            }
            _ => return Err(geometry::type_mismatch()),
        };
        let name = match call.arg(1) {
            AutoValue::Missing | AutoValue::Empty => None,
            name => Some(report::text_arg(name)?).filter(|name| !name.is_empty()),
        };
        let destination = call.arg(0).clone();
        let new_sheet = matches!(&destination, AutoValue::Missing | AutoValue::Empty) || destination.as_text().is_some_and(|text| text.is_empty());
        let place = if new_sheet {
            None
        } else {
            let mut place = None;
            self.with_target(target, |access, meta| {
                let value = match &destination {
                    AutoValue::Text(_) => {
                        let active = self.book_active(meta).ok_or_else(failed)?;
                        let text = report::text_arg(&destination)?;
                        let own = a1_text(meta, &text, active);
                        // Excel takes the place in R1C1 form only; the records may be in either (16.0.20729, dc-2y7n7.1).
                        if own == text && matches!(crate::resolve_reference_text(&meta.model, active, &text), calc_fml::reference::TextReference::Area(_)) {
                            return Err(AutoError::excel(5, "Invalid procedure call or argument"));
                        }
                        AutoValue::text(&own)
                    }
                    other => other.clone(),
                };
                let range = self.range_argument(access, meta, &value, None).map_err(|_| failed())?;
                place = range.areas().first().map(|area| area.first());
                Ok(AutoValue::Empty)
            })?;
            place
        };
        let mut made = None;
        let shared = self.cache_id(&*self.metadata()?, target)?;
        self.edit_pivots(target, call, |session| {
            let host = session.host();
            let records = records(text, *active)?;
            // Excel's own sentence for a source it cannot read.
            records.of(host).map_err(|_| AutoError::excel(1004, "The PivotTable field name is not valid. To create a PivotTable report, you must use data that is organized as a list with labeled columns. If you are changing the name of a PivotTable field, you must type a new name for the field."))?;
            let mut edits = match place {
                Some(at) => session.prepare_pivot_on_cache(&records, at, shared).map_err(|reason| {
                    // Excel's own words, as `prepare_create_layout` has them.
                    if reason.starts_with("We couldn't insert") { AutoError::excel(1004, reason) } else { refused(call)(reason) }
                })?,
                None if shared.is_some() => {
                    return Err(AutoError::not_modelled("PivotCache.CreatePivotTable on a new worksheet from a cache in use", OWNER));
                }
                None => session.prepare_pivot_on_new_sheet(records, *active, &crate::PivotFields::default()).map(|plan| plan.edits).map_err(refused(call))?,
            };
            let known: Vec<_> = host.model().definitions().pivots().tables().map(|table| table.part.clone()).collect();
            let Some(CellEdit::Pivots(state)) = edits.iter_mut().rev().find(|edit| matches!(edit, CellEdit::Pivots(_))) else { return Err(gone()) };
            let table = std::sync::Arc::make_mut(state).sheets.values_mut().flat_map(|sheet| &mut sheet.tables).find(|table| !known.contains(&table.part))
                .ok_or_else(gone)?;
            made = Some((table.area.sheet(), table.part.clone(), table.cache_id));
            if let Some(name) = &name {
                let sheet = table.area.sheet();
                if host.model().definitions().pivots().sheet(sheet).is_some_and(|sheet| sheet.tables.iter().any(|other| calc_value::workbook_names_equal(&other.name, name))) {
                    return Err(failed());
                }
                table.name = name.clone();
                table.attributes.insert("name".into(), name.clone());
            }
            Ok(edits)
        })?;
        let (sheet, part, cache) = made.ok_or_else(gone)?;
        if let Some(number) = number {
            self.with_book_state(|state| state.pivot_caches.insert(*number, cache));
        }
        Ok(report::report(*workbook, sheet, "PivotTable", ReportItem::PivotTable(part)))
    }

    // --- fields ------------------------------------------------------------------------------

    /// The field that `find` names, as an object of the table that `target` is or belongs to.
    pub(super) fn field_reply(&self, target: &ObjectRef, mut find: impl FnMut(&PivotTable, &PivotCache) -> Result<PivotFieldKey, AutoError>) -> Reply {
        let part = Self::pivot_part(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        self.read_table_any(target, |meta, table| {
            let cache = meta.model.definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(gone)?;
            Ok(report::report(workbook, sheet, "PivotField", ReportItem::PivotField(part.clone(), find(table, cache)?)))
        })
    }

    pub(super) fn pivot_fields(&self, target: &ObjectRef, call: &Call<'_>, set: PivotFieldSet) -> Reply {
        let index = match call.args.as_slice() {
            [] | [AutoValue::Missing] => None,
            [index] => Some(index),
            _ => return Err(geometry::bad_count()),
        };
        let Some(index) = index else {
            let (workbook, sheet, _) = Self::report_key(target)?;
            let part = Self::pivot_part(target)?;
            let class = if set == PivotFieldSet::Calculated { "CalculatedFields" } else { "PivotFields" };
            return self.read_table_any(target, |_, _| Ok(report::report(workbook, sheet, class, ReportItem::PivotFields(part.clone(), set))));
        };
        if let AutoValue::Array(_) = index {
            return Err(AutoError::not_modelled("PivotTable.PivotFields with an array", OWNER));
        }
        self.field_reply(target, |table, cache| {
            find_field(table, cache, set, index).ok_or_else(|| {
                let list = if super::ownership::class_name(target) == "PivotTable" { call.member.name.as_str() } else { "PivotFields" };
                AutoError::excel(1004, format!("Unable to get the {list} property of the PivotTable class"))
            })
        })
    }

    /// The source field that an argument names: a PivotField, or a name.
    fn field_arg(table: &PivotTable, cache: &PivotCache, value: &AutoValue) -> Option<PivotFieldKey> {
        match value {
            AutoValue::Object(ObjectRef { key: ObjectKey::Report { item: ReportItem::PivotField(part, key), .. }, .. }) => (*part == table.part).then_some(*key),
            value => find_field(table, cache, PivotFieldSet::All, value),
        }
    }

    fn add_data_field(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 3 {
            return Err(geometry::bad_count());
        }
        let failed = || AutoError::excel(1004, "AddDataField method of PivotTable class failed");
        let caption = match call.arg(1) {
            AutoValue::Missing | AutoValue::Empty => None,
            caption => Some(report::text_arg(caption)?).filter(|caption| !caption.is_empty()),
        };
        let subtotal = match call.arg(2) {
            AutoValue::Missing | AutoValue::Empty => None,
            number => Some(function(geometry::integer(number)?).ok_or_else(failed)?),
        };
        let mut place = 0;
        self.edit_table(target, call, |host, table| {
            let cache = cache_of(host, table)?;
            let Some(PivotFieldKey::Source(field)) = Self::field_arg(table, cache, call.arg(0)) else { return Err(failed()) };
            let mut next = Arrangement::of(table);
            next.add_value(cache, field, subtotal, caption.clone());
            free_caption(table, cache, None, caption.as_deref()).map_err(|_| AutoError::excel(1004, "Application-defined or object-defined error"))?;
            place = next.values.len() as u32 - 1;
            next.edits(host, table).map_err(refused(call))
        })?;
        self.field_reply(target, |_, _| Ok(PivotFieldKey::Data(place)))
    }

    /// `PivotTable.AddFields(RowFields, ColumnFields, PageFields, AddToTable)`: a name or an array of names each. Without
    /// `AddToTable` they take the place of the fields that stand there, and the value fields stay.
    fn add_fields(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let failed = || AutoError::excel(1004, "AddFields method of PivotTable class failed");
        let add = !matches!(call.arg(3), AutoValue::Missing | AutoValue::Empty) && geometry::boolean(call.arg(3))?;
        self.edit_table(target, call, |host, table| {
            let cache = cache_of(host, table)?;
            let mut next = Arrangement::of(table);
            if !add {
                next.rows.retain(|&field| field == -2);
                next.columns.retain(|&field| field == -2);
                next.pages.clear();
            }
            for (place, axis) in [ROW, COLUMN, PAGE].into_iter().enumerate() {
                let names = match call.arg(place) {
                    AutoValue::Missing | AutoValue::Empty => Vec::new(),
                    AutoValue::Array(names) => names.values.clone(),
                    name => vec![name.clone()],
                };
                for name in &names {
                    let axis_field = match Self::field_arg(table, cache, name) {
                        Some(PivotFieldKey::Source(field)) => field as i32,
                        Some(PivotFieldKey::Values) if axis != PAGE => -2,
                        // "Data" is the name of Values in the documentation of the member.
                        None if axis != PAGE && name.as_text().is_some_and(|name| name.eq_ignore_ascii_case("data")) => -2,
                        _ => return Err(failed()),
                    };
                    next.remove(axis_field);
                    match axis {
                        ROW => next.rows.push(axis_field),
                        COLUMN => next.columns.push(axis_field),
                        _ => next.pages.push(axis_field as u32),
                    }
                }
            }
            next.edits(host, table).map_err(refused(call))
        })?;
        Ok(AutoValue::Bool(true))
    }

    fn put_field_place(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let wanted = one_number(call)?;
        if !(HIDDEN..=DATA).contains(&wanted) {
            return Err(unable(call, "PivotField"));
        }
        self.edit_field(target, call, |host, table, cache, key| {
            let mut next = Arrangement::of(table);
            let now = orientation(table, key).0;
            if let PivotFieldKey::Source(field) = key && wanted != DATA && crate::pivot_calculated::is_calculated(cache, field as usize) {
                return Err(unable(call, "PivotField"));
            }
            if let PivotFieldKey::Source(field) = key && wanted == PAGE && crate::pivot_calculated::has_items(cache, field as usize) {
                return Err(unable(call, "PivotField"));
            }
            match (key, wanted) {
                (PivotFieldKey::Data(place), HIDDEN) => { next.values.remove(place as usize); }
                (PivotFieldKey::Data(_), DATA) => return Ok(Vec::new()),
                (PivotFieldKey::Values, HIDDEN) => next.values.clear(),
                (PivotFieldKey::Values, ROW | COLUMN) if now == wanted => return Ok(Vec::new()),
                (PivotFieldKey::Values, ROW | COLUMN) if next.values.len() > 1 => {
                    next.remove(-2);
                    if wanted == ROW { next.rows.push(-2) } else { next.columns.push(-2) }
                }
                (PivotFieldKey::Source(field), DATA) => next.add_value(cache, field, None, None),
                // It is hidden already, also when it stands in the values: there its value fields are to be hidden.
                (PivotFieldKey::Source(_), HIDDEN) if now == DATA || now == HIDDEN => return Err(unable(call, "PivotField")),
                (PivotFieldKey::Source(_), _) if now == wanted => return Ok(Vec::new()),
                (PivotFieldKey::Source(field), _) => {
                    next.remove(field as i32);
                    match wanted {
                        ROW => next.rows.push(field as i32),
                        COLUMN => next.columns.push(field as i32),
                        // A report filter comes before the others, a row or column field after them.
                        PAGE => next.pages.insert(0, field),
                        _ => {}
                    }
                }
                _ => return Err(unable(call, "PivotField")),
            }
            next.edits(host, table).map_err(refused(call))
        })
    }

    fn put_position(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let wanted = one_number(call)?;
        self.edit_field(target, call, |host, table, _, key| {
            fn moved<T>(fields: &mut Vec<T>, from: usize, to: i64) -> Option<bool> {
                let to = usize::try_from(to - 1).ok().filter(|to| *to < fields.len())?;
                let field = fields.remove(from);
                fields.insert(to, field);
                Some(to != from)
            }
            let (axis, Some(from)) = orientation(table, key) else { return Err(unable(call, "PivotField")) };
            let mut next = Arrangement::of(table);
            let changed = match axis {
                ROW => moved(&mut next.rows, from, wanted),
                COLUMN => moved(&mut next.columns, from, wanted),
                PAGE => moved(&mut next.pages, from, wanted),
                _ => moved(&mut next.values, from, wanted),
            }.ok_or_else(|| unable(call, "PivotField"))?;
            if !changed {
                return Ok(Vec::new());
            }
            next.edits(host, table).map_err(refused(call))
        })
    }

    fn put_field_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let name = report::text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
        if name.trim().is_empty() || name.encode_utf16().count() > 255 {
            return Err(unable(call, "PivotField"));
        }
        self.edit_field(target, call, |host, table, cache, key| {
            if name_of(table, cache, key).as_deref() == Some(&name) {
                return Ok(Vec::new());
            }
            if matches!(key, PivotFieldKey::Source(field) if crate::pivot_calculated::is_calculated(cache, field as usize)) {
                return Err(unable(call, "PivotField"));
            }
            free_caption(table, cache, Some(key), Some(&name))?;
            let at = table.area.first();
            match key {
                PivotFieldKey::Data(place) => {
                    crate::prepare_pivot_value(host, at, place, &PivotValueChange { caption: Some(name.clone()), ..PivotValueChange::default() })
                }
                PivotFieldKey::Values => relayout(host, table, |table| { table.attributes.insert("dataCaption".into(), name.clone()); }),
                PivotFieldKey::Source(field) => relayout(host, table, |table| {
                    let saved = &mut table.fields[field as usize].attributes;
                    if name == cache.fields[field as usize].name {
                        saved.remove("name");
                    } else {
                        saved.insert("name".into(), name.clone());
                    }
                }),
            }.map_err(refused(call))
        })
    }

    /// `PivotField.Subtotals = Array(...)` with twelve Booleans, or `Subtotals(index) = Boolean`: 1 is the automatic
    /// subtotal, which goes with no other.
    fn put_subtotals(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let mut chosen = [None; 12];
        match call.args.as_slice() {
            [AutoValue::Array(all)] | [AutoValue::Missing, AutoValue::Array(all)] => {
                for (place, value) in all.values.iter().enumerate().take(12) {
                    chosen[place] = Some(geometry::boolean(value)?);
                }
            }
            [index, value] => {
                let place = usize::try_from(geometry::integer(index)? - 1).ok().filter(|place| *place < 12).ok_or_else(|| unable(call, "PivotField"))?;
                chosen[place] = Some(geometry::boolean(value)?);
            }
            _ => return Err(geometry::type_mismatch()),
        }
        self.change_field(target, call, |look| {
            let held = |place: usize| match &look.subtotals {
                PivotFieldSubtotals::Automatic => place == 0,
                PivotFieldSubtotals::Off => false,
                PivotFieldSubtotals::Chosen(chosen) => place > 0 && chosen.contains(&FUNCTIONS[place - 1].1),
            };
            // Choosing a function takes the automatic subtotal away, unless the automatic one is what was asked for.
            let functions: Vec<_> = (1..12).filter(|&place| chosen[place].unwrap_or_else(|| held(place))).map(|place| FUNCTIONS[place - 1].1).collect();
            look.subtotals = if chosen[0] == Some(true) || functions.is_empty() && chosen[0].unwrap_or_else(|| held(0)) {
                PivotFieldSubtotals::Automatic
            } else if functions.is_empty() {
                PivotFieldSubtotals::Off
            } else {
                PivotFieldSubtotals::Chosen(functions)
            };
        })
    }

    /// `PivotField.AutoSort(Order, Field, PivotLine, CustomSubtotal)`.
    fn auto_sort(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() < 2 || call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        if !call.arg(2).is_missing() || !call.arg(3).is_missing() {
            return Err(AutoError::not_modelled("PivotField.AutoSort by one line or subtotal", OWNER));
        }
        let failed = || AutoError::excel(1004, "AutoSort method of PivotField class failed");
        let descending = match geometry::integer(call.arg(0))? {
            1 => Some(false),
            2 => Some(true),
            MANUAL => None,
            _ => return Err(failed()),
        };
        let name = report::text_arg(call.arg(1))?;
        self.edit_field(target, call, |host, table, cache, key| {
            let PivotFieldKey::Source(field) = key else { return Err(failed()) };
            let same = |key| name_of(table, cache, key).is_some_and(|own| calc_value::workbook_names_equal(&own, &name));
            let by = (0..table.data_fields.len() as u32).find(|&place| same(PivotFieldKey::Data(place)));
            let own = same(key) || cache.fields.get(field as usize).is_some_and(|field| calc_value::workbook_names_equal(&field.name, &name));
            // Excel takes a name that no value field has, and the order stays as it was.
            if by.is_none() && !own {
                return Ok(Vec::new());
            }
            let sort = descending.map_or(PivotSort::Manual, |descending| PivotSort::Sorted { descending, by });
            crate::pivot_filter::set_sort(host, table, field as usize, sort, Vec::new()).map(Option::unwrap_or_default).map_err(refused(call))
        })
    }

    /// `PivotField.CurrentPage = "East"`: the one item a report filter shows, or `"(All)"`.
    fn put_current_page(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let value = call.args.last().ok_or_else(geometry::bad_count)?;
        let wanted = match value {
            AutoValue::Object(ObjectRef { key: ObjectKey::Report { item: ReportItem::PivotItem(_, _, item), .. }, .. }) => Err(*item),
            value => Ok(label_arg(value)?),
        };
        self.edit_field(target, call, |host, table, _, key| {
            let PivotFieldKey::Source(field) = key else { return Err(unable(call, "PivotField")) };
            if !table.page_fields.iter().any(|page| page.field == field) {
                return Err(unable(call, "PivotField"));
            }
            let choices = choices_of(host, table, field)?;
            let shown: Vec<_> = match &wanted {
                Err(None) => choices.items.iter().map(|item| item.0).collect(),
                Err(Some(item)) => vec![place_of(table, field, *item).ok_or_else(gone)?],
                Ok(name) => match choices.items.iter().find(|item| calc_value::workbook_names_equal(&item.1, name)) {
                    Some(item) => vec![item.0],
                    None if name.eq_ignore_ascii_case("(All)") => choices.items.iter().map(|item| item.0).collect(),
                    // Excel gives the item that shows this caption (16.0.20625, dc-2y7n7.1).
                    // With all the items chosen it has none to give it to.
                    None => match table.page_fields.iter().find(|page| page.field == field).and_then(|page| page.selected_item) {
                        Some(only) => {
                            return crate::pivot::rename_item(host, host.model().definitions().pivots(), table, field as usize, only as usize, name).map_err(refused(call));
                        }
                        None => return Err(AutoError::excel(1004, "Application-defined or object-defined error")),
                    },
                },
            };
            crate::pivot_filter::show_items(host, table, field as usize, &shown, &choices).map(Option::unwrap_or_default).map_err(refused(call))
        })
    }

    // --- items -------------------------------------------------------------------------------

    fn pivot_item(&self, target: &ObjectRef, call: &Call<'_>, field: u32, shown: PivotItemSet) -> Reply {
        let [index] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let part = Self::pivot_part(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        self.read_pivot_host(target, |host, table| {
            let name = index.as_text();
            let items = match () {
                () if field == NO_ITEMS => Vec::new(),
                () if name.is_some() => listed(host, table, field, items_of(host, table, field)?, shown)?,
                () => listed(host, table, field, unnamed_items(host, table, field)?, shown)?,
            };
            let item = match name {
                Some(name) => items.iter().find(|item| calc_value::workbook_names_equal(item.as_ref().map_or("(All)", |item| &item.1), &name)),
                None => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|index| items.get(index)),
            }.ok_or_else(|| {
                let list = match shown {
                    PivotItemSet::All => "PivotItems",
                    PivotItemSet::Visible => "VisibleItems",
                    PivotItemSet::Hidden => "HiddenItems",
                    PivotItemSet::Calculated => "CalculatedItems",
                };
                if super::ownership::class_name(target) == "PivotItems" {
                    return AutoError::excel(1004, "Unable to get the Item property of the PivotItems class");
                }
                AutoError::excel(1004, format!("Unable to get the {list} property of the PivotField class"))
            })?;
            let number = item.as_ref().map(|item| number_of(table, field, item.0).ok_or_else(gone)).transpose()?;
            Ok(report::report(workbook, sheet, "PivotItem", ReportItem::PivotItem(part.clone(), field, number)))
        })
    }

    /// `PivotItem.Position`: the place among the items of a field that is not sorted.
    fn put_item_position(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let wanted = one_number(call)?;
        self.edit_item(target, call, |host, table, field, from| {
            let places: Vec<_> = items_of(host, table, field)?.iter().map(|item| item.0).collect();
            let to = usize::try_from(wanted - 1).ok().and_then(|place| places.get(place).copied()).ok_or_else(|| unable(call, "PivotItem"))?;
            if to == from {
                return Ok(Vec::new());
            }
            if crate::pivot_items::is_held(table, field as usize) {
                return Err(AutoError::not_modelled("PivotItem.Position in a filtered or formatted field", OWNER));
            }
            crate::pivot_items::move_item(host, table, field as usize, from, to).map_err(refused(call))
        })
    }
}

fn book_part(interface: &str, workbook: u64, part: BookPart) -> AutoValue {
    AutoValue::Object(object(interface, ObjectKey::BookPart { workbook, part }))
}

/// A reference that a program wrote in A1 or R1C1 form, in A1 form; every other text as it is.
fn a1_text(meta: &BookView, text: &str, active: CellKey) -> String {
    if matches!(crate::resolve_reference_text(&meta.model, active, text), calc_fml::reference::TextReference::Area(_)) {
        return text.to_owned();
    }
    formula::convert_text(&meta.model, text, active, true).map_or_else(|_| text.to_owned(), |text| text.trim_start_matches('=').to_owned())
}

fn records(text: &str, sheet: SheetId) -> Result<crate::PivotRecords, AutoError> {
    let at = CellKey::new(sheet, 1, 1).map_err(|_| gone())?;
    Ok(crate::PivotRecords::Named { text: text.to_owned(), at })
}

/// `SourceData`: the name of a table or range, or the cells as `Data!R1C1:R7C6`.
pub(super) fn source_words(model: &ModelRoot, cache: &PivotCache) -> Result<String, AutoError> {
    if let Some(name) = &cache.source_name {
        return Ok(name.clone());
    }
    let (Some(sheet), Some(range)) = (&cache.source_sheet, &cache.source_range) else {
        return Err(AutoError::not_modelled("SourceData of a source outside the worksheets", OWNER));
    };
    let absolute: String = range.split(':').map(|cell| {
        let split = cell.find(|c: char| c.is_ascii_digit()).unwrap_or(cell.len());
        format!("${}${}", &cell[..split], &cell[split..])
    }).collect::<Vec<_>>().join(":");
    let at = model.sheets().first().and_then(|sheet| CellKey::new(sheet.id(), 1, 1).ok()).ok_or_else(gone)?;
    let plain = formula::convert_text(model, &absolute, at, false)?;
    let quoted = application::quoted_sheet(sheet);
    Ok(format!("{quoted}!{}", plain.trim_start_matches('=')))
}

fn source_text(meta: &BookView, cache: &PivotCache) -> Reply {
    source_words(&meta.model, cache).map(|own| AutoValue::text(&own))
}

fn function(number: i64) -> Option<&'static str> {
    // Excel 16.0.20729 takes 6 for numbers only as well.
    let number = if number == 6 { -4113 } else { number };
    FUNCTIONS.iter().find(|(known, _)| i64::from(*known) == number).map(|(_, token)| *token)
}

pub(super) fn boolean_arg(call: &Call<'_>) -> Result<bool, AutoError> {
    let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
    geometry::boolean(value)
}

fn one_number(call: &Call<'_>) -> Result<i64, AutoError> {
    let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
    geometry::integer(value)
}

/// The entry of a list of members that the call names.
pub(super) fn named<T: Copy, const N: usize>(entries: [T; N], call: &Call<'_>, name: fn(&T) -> &str) -> Result<T, AutoError> {
    entries.into_iter().find(|entry| name(entry) == call.member.name).ok_or_else(gone)
}

/// The label of an item, which a program may write as a number.
pub(super) fn label_arg(value: &AutoValue) -> Result<String, AutoError> {
    Ok(match value {
        AutoValue::I2(number) => number.to_string(),
        AutoValue::I4(number) => number.to_string(),
        AutoValue::R8(number) => number.to_string(),
        other => report::text_arg(other)?,
    })
}

/// The caches of the workbook that a PivotTable reads. One whose last PivotTable was deleted is gone for Excel; the host
/// drops it when it saves.
fn caches_in_use(meta: &BookView) -> impl Iterator<Item = u32> + '_ {
    let state = meta.model.definitions().pivots();
    state.caches.caches.keys().copied().filter(|id| state.tables().any(|table| table.cache_id == *id))
}

/// The place of a cache among the workbook's, from 1.
pub(super) fn cache_index(meta: &BookView, id: u32) -> i32 {
    caches_in_use(meta).position(|cache| cache == id).map_or(0, |place| place as i32 + 1)
}

/// Excel's refusal of a caption that another field of the table has.
pub(super) fn free_caption(table: &PivotTable, cache: &PivotCache, own: Option<PivotFieldKey>, caption: Option<&str>) -> Result<(), AutoError> {
    let Some(caption) = caption else { return Ok(()) };
    let sources = (0..cache.fields.len() as u32).map(PivotFieldKey::Source);
    let values = (0..table.data_fields.len() as u32).map(PivotFieldKey::Data);
    let column = |key| match key {
        PivotFieldKey::Source(field) => cache.fields.get(field as usize).map(|field| field.name.as_str()),
        _ => None,
    };
    let taken = sources.chain(values).filter(|key| Some(*key) != own).any(|key| {
        name_of(table, cache, key).as_deref().into_iter().chain(column(key)).any(|other| calc_value::workbook_names_equal(other, caption))
    });
    if taken { Err(AutoError::excel(1004, "PivotTable field name already exists.")) } else { Ok(()) }
}

fn choices_of(host: &HostState, table: &PivotTable, field: u32) -> Result<crate::PivotFieldChoices, AutoError> {
    let mut choices = crate::pivot_filter::field_choices(host, table, field as usize, &[field as usize])
        .map_err(|reason| AutoError::not_modelled(format!("PivotItems: {reason}"), OWNER))?;
    // A macro names dates in the English form, whatever the labels show.
    let cache = cache_of(host, table)?;
    if unlisted(table, field) {
        if crate::pivot_groups::macro_names(cache, field as usize).is_some() {
            return Err(AutoError::not_modelled("PivotItems of dates or groups that are not in the PivotTable", OWNER));
        }
        choices.items = calc_engine::pivot::cache_items(cache, field as usize)
            .map_err(|issue| AutoError::not_modelled(format!("PivotItems: {}", issue.detail), OWNER))?
            .into_iter().map(|(number, name)| (number as usize, name, true)).collect();
        return Ok(choices);
    }
    let Some(names) = crate::pivot_groups::macro_names(cache, field as usize) else { return Ok(choices) };
    for item in &mut choices.items {
        let Some(held) = table.fields.get(field as usize).and_then(|own| own.items.get(item.0)).filter(|held| held.caption.is_none()) else { continue };
        if let Some(name) = held.index.and_then(|index| names.get(index as usize)).filter(|name| !name.is_empty()) {
            item.1 = name.clone();
        }
    }
    Ok(choices)
}

/// Whether the table has no list of the field's items, because the field never stood on an axis: the numbers of the cache
/// are their places then.
fn unlisted(table: &PivotTable, field: u32) -> bool {
    table.fields.get(field as usize).is_some_and(|own| own.items.iter().all(|item| item.kind != "data"))
}

/// The number by which an item is known while its place in the field's list changes: its number in the cache.
pub(super) fn number_of(table: &PivotTable, field: u32, place: usize) -> Option<u32> {
    if unlisted(table, field) {
        return u32::try_from(place).ok();
    }
    table.fields.get(field as usize)?.items.get(place)?.index
}

pub(super) fn place_of(table: &PivotTable, field: u32, number: u32) -> Option<usize> {
    table.fields.get(field as usize)?.items.iter().position(|item| item.kind == "data" && item.index == Some(number))
}

/// The items of a field: place in its list, label, and whether it shows.
pub(super) fn items_of(host: &HostState, table: &PivotTable, field: u32) -> Result<Vec<(usize, String, bool)>, AutoError> {
    choices_of(host, table, field).map(|choices| choices.items)
}

/// All of them, or those that show or do not. `None` stands for "(All)", which a report filter without a choice of one
/// item shows in place of them all (Excel 16.0.20729, dc-2y7n7.1).
fn listed(
    host: &HostState, table: &PivotTable, field: u32, items: Vec<(usize, String, bool)>, shown: PivotItemSet,
) -> Result<Vec<Option<(usize, String, bool)>>, AutoError> {
    let page = table.page_fields.iter().any(|page| page.field == field && page.selected_item.is_none());
    Ok(match shown {
        PivotItemSet::All => items.into_iter().map(Some).collect(),
        PivotItemSet::Visible if page => vec![None],
        PivotItemSet::Hidden if page => items.into_iter().map(Some).collect(),
        PivotItemSet::Visible | PivotItemSet::Hidden => items.into_iter().filter(|item| item.2 == (shown == PivotItemSet::Visible)).map(Some).collect(),
        PivotItemSet::Calculated => {
            let calculated = &cache_of(host, table)?.calculated_items;
            items.into_iter().filter(|item| number_of(table, field, item.0).is_some_and(|item| calculated.iter().any(|own| own.field == field && own.item == item)))
                .map(Some).collect()
        }
    })
}

/// The same without the labels, which take long to write for a field of many dates.
fn unnamed_items(host: &HostState, table: &PivotTable, field: u32) -> Result<Vec<(usize, String, bool)>, AutoError> {
    let Some(own) = table.fields.get(field as usize).filter(|own| own.items.iter().any(|item| item.kind == "data")) else {
        return items_of(host, table, field);
    };
    let only = table.page_fields.iter().find(|page| page.field == field).and_then(|page| page.selected_item);
    Ok(own.items.iter().enumerate().filter(|(_, item)| item.kind == "data")
        .map(|(place, item)| (place, String::new(), !item.hidden && only.is_none_or(|only| only as usize == place)))
        .collect())
}

/// The values that a field has in the records, or in the list of its items.
fn field_values(cache: &PivotCache, field: usize) -> impl Iterator<Item = &PivotItem> {
    let own = &cache.fields[field];
    let records = cache.snapshot.as_ref().map(|snapshot| &snapshot.records[..]);
    let read = move |item| match item {
        &PivotItem::Index(at) => own.items.get(at as usize),
        item => Some(item),
    };
    records.into_iter().flatten().filter_map(move |record| record.get(field)).chain(records.is_none().then_some(&own.items).into_iter().flatten())
        .filter_map(read)
}

/// Takes filters away: those by labels (`false`) or values (`true`) that `rules` names, and the ticks of the items.
fn clear_filters(host: &HostState, table: &PivotTable, field: Option<u32>, rules: impl Fn(bool) -> bool, ticks: bool) -> Result<Vec<CellEdit>, String> {
    let here = |at: u32| field.is_none_or(|field| field == at);
    let goes = |filter: &calc_doc_model::pivot::PivotFilter| here(filter.field) && rules(filter.measure.is_some());
    let ticked = |table: &PivotTable| table.fields.iter().enumerate().any(|(at, field)| here(at as u32) && field.items.iter().any(|item| item.hidden))
        || table.page_fields.iter().any(|page| here(page.field) && page.selected_item.is_some());
    if !table.filters.iter().any(goes) && !(ticks && ticked(table)) {
        return Ok(Vec::new());
    }
    relayout(host, table, |table| {
        table.filters.retain(|filter| !goes(filter));
        for (at, saved) in table.fields.iter_mut().enumerate().filter(|(at, _)| here(*at as u32)) {
            if !table.filters.iter().any(|filter| filter.field as usize == at && filter.measure.is_some()) {
                saved.attributes.remove("measureFilter");
            }
            if ticks {
                saved.items.iter_mut().for_each(|item| item.hidden = false);
            }
        }
        if ticks {
            table.page_fields.iter_mut().filter(|page| here(page.field)).for_each(|page| page.selected_item = None);
        }
    })
}

/// Shows or hides the items under the items of `field` that `which` names.
fn expand(host: &HostState, table: &PivotTable, field: u32, which: impl Fn(usize) -> bool, show: bool) -> Result<Vec<CellEdit>, String> {
    let axis = [&table.row_fields, &table.column_fields].into_iter().find(|axis| axis.contains(&(field as i32)))
        .ok_or("Only an item of the rows or columns can be expanded")?;
    // An item of the innermost field has nothing under it.
    let differs = table.fields[field as usize].items.iter().enumerate().any(|(at, item)| item.kind == "data" && which(at) && item.collapsed == show);
    if !differs || !show && axis.last() == Some(&(field as i32)) {
        return Ok(Vec::new());
    }
    relayout(host, table, |table| {
        table.fields[field as usize].items.iter_mut().enumerate().filter(|(at, item)| item.kind == "data" && which(*at)).for_each(|(_, item)| item.collapsed = !show);
    })
}

/// The cells of a table from `row` and `column` within it to its end.
fn part_of(table: &PivotTable, row: u32, column: u32, last_row: Option<u32>, last_column: Option<u32>) -> Option<GridArea> {
    let (first, last) = (table.area.first(), table.area.last());
    let at = |row, column| CellKey::new(first.sheet(), row, column).ok();
    let end = at(last_row.map_or(last.row(), |row| first.row() + row), last_column.map_or(last.column(), |column| first.column() + column))?;
    GridArea::new(at(first.row() + row, first.column() + column)?, end).ok()
}

fn location(table: &PivotTable, name: &str) -> Option<u32> {
    (!table.collapsed && !table.is_frame()).then(|| table.location.get(name)?.parse().ok())?
}

/// The values with their totals.
pub(super) fn data_range(table: &PivotTable) -> Option<GridArea> {
    // Of the empty frame it is everything under the first row.
    if table.is_frame() && !table.collapsed {
        return part_of(table, 1, 0, None, None);
    }
    if table.data_fields.is_empty() {
        return None;
    }
    part_of(table, location(table, "firstDataRow")?, location(table, "firstDataCol")?, None, None)
}

/// The row labels with their header.
pub(super) fn row_range(table: &PivotTable) -> Option<GridArea> {
    let labels = location(table, "firstDataCol")?.checked_sub(1)?;
    part_of(table, location(table, "firstDataRow")?.saturating_sub(1), 0, None, Some(labels))
}

/// The column labels with the header above them.
pub(super) fn column_range(table: &PivotTable) -> Option<GridArea> {
    if table.column_fields.is_empty() {
        return None;
    }
    part_of(table, 0, location(table, "firstDataCol")?, Some(location(table, "firstDataRow")?.saturating_sub(1)), None)
}

/// The report filters with their names.
pub(super) fn page_range(table: &PivotTable) -> Option<GridArea> {
    let (places, (rows, columns)) = table.page_places(table.page_fields.len() as u32);
    if places.is_empty() {
        return None;
    }
    let first = table.area.first();
    let top = first.row().checked_sub(rows + 1)?;
    let last = CellKey::new(first.sheet(), top + rows - 1, first.column() + (columns - 1) * 3 + 1).ok()?;
    GridArea::new(CellKey::new(first.sheet(), top, first.column()).ok()?, last).ok()
}
