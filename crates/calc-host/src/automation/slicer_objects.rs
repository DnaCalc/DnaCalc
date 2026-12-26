//! `Workbook.SlicerCaches` and what is in it, for the slicers of tables and of PivotTables (dc-3zb90). What is chosen is the
//! filter of the table's column, or what the PivotTables show. As Excel 16.0.20729 answered (pivot-slicers.tsv).
use super::chart_parts::one;
use super::drawing_facts::truth;
use super::report::{report, text_arg};
use super::report_draw::number;
use super::*;
use crate::pivot_slicers::{pivot_slicer, pivot_slicer_items, pivot_slicer_tables, prepare_slicer_choice, prepare_slicer_connection};
use crate::slicers::{every_slicer, free_cache, new_slicer, slicer_items};
use crate::{CellEdit, Points, ShapeChange};
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{CrossFilter, Slicer};
use calc_object_model::{BookPart, ReportItem, SlicerPlace};

const SLICERS: &str = "dc-3zb90";
const EMU: f64 = 12_700.0;

pub(super) const SLICER_STYLES: [&str; 14] = [
    "SlicerStyleLight1", "SlicerStyleLight2", "SlicerStyleLight3", "SlicerStyleLight4", "SlicerStyleLight5", "SlicerStyleLight6",
    "SlicerStyleOther1", "SlicerStyleOther2",
    "SlicerStyleDark1", "SlicerStyleDark2", "SlicerStyleDark3", "SlicerStyleDark4", "SlicerStyleDark5", "SlicerStyleDark6",
];

fn refused(call: &Call<'_>) -> AutoError {
    AutoError::excel(1004, format!("Application-defined or object-defined error ({})", call.label()))
}

fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

fn subscript() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

fn made(class: &str, workbook: u64, place: SlicerPlace) -> AutoValue {
    AutoValue::Object(object(class, ObjectKey::BookPart { workbook, part: BookPart::Slicers(place) }))
}

fn place(target: &ObjectRef) -> Result<(u64, &SlicerPlace), AutoError> {
    match &target.key {
        ObjectKey::BookPart { workbook, part: BookPart::Slicers(place) } => Ok((*workbook, place)),
        _ => Err(geometry::type_mismatch()),
    }
}

/// The object that one of these belongs to. `None` for `SlicerCaches`, a cache, a table's slicers and a slicer: those need a look.
pub(super) fn parent_of(place: &SlicerPlace) -> Option<(&'static str, SlicerPlace)> {
    Some(match place {
        SlicerPlace::Items(cache, _) | SlicerPlace::Item(cache, _) | SlicerPlace::OfCache(cache) | SlicerPlace::PivotTables(cache) => ("SlicerCache", SlicerPlace::Cache(cache.clone())),
        SlicerPlace::Cache(_) | SlicerPlace::Caches | SlicerPlace::OfTable(_) | SlicerPlace::OfPivot(_) | SlicerPlace::Slicer(_) => return None,
    })
}

/// A slicer cache: its name and what it filters.
#[derive(Clone, Debug)]
pub(crate) struct HeldCache {
    name: String,
    of: Filters,
}

/// What a cache filters.
#[derive(Clone, Debug)]
enum Filters {
    /// The column of a table.
    Column(u32, u32),
    /// A field of PivotTables, by its name.
    Field(String),
    /// The same before a slicer uses it: the part of the PivotTable, and the field with its number.
    NewField(String, usize, String),
}

/// The caches of a workbook in the order of their slicers.
fn caches(session: &HostSession) -> Vec<HeldCache> {
    let mut held: Vec<HeldCache> = Vec::new();
    for (_, _, slicer) in every_slicer(session.host()) {
        if !held.iter().any(|own| own.name == slicer.cache) {
            let of = slicer.pivot.as_ref().map_or(Filters::Column(slicer.table, slicer.column), |pivot| Filters::Field(pivot.field.clone()));
            held.push(HeldCache { name: slicer.cache.clone(), of });
        }
    }
    held
}

/// The PivotTable with this part as an object.
fn pivot_object(session: &HostSession, workbook: u64, part: &str) -> Option<AutoValue> {
    let table = session.host().model().definitions().pivots().tables().find(|table| table.part == part)?;
    Some(report(workbook, table.area.sheet(), "PivotTable", ReportItem::PivotTable(part.to_owned())))
}

/// The name of an item as macros read it.
fn item_name(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("(blank)")
}

impl WorkbookAutomation {
    pub(super) fn register_slicer_objects(handlers: &mut Handlers<Self>) {
        handlers.on("Workbook", "SlicerCaches", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, meta| Ok(made("SlicerCaches", meta.workbook, SlicerPlace::Caches)))
        });
        handlers.on("Workbook", "DefaultSlicerStyle", Get, |m, t, c| {
            no_args(c)?;
            let part = BookPart::TableStyle("SlicerStyleLight1".to_owned());
            m.with_target(t, |_, meta| Ok(AutoValue::Object(object("TableStyle", ObjectKey::BookPart { workbook: meta.workbook, part: part.clone() }))))
        });
        handlers.on("ListObject", "Slicers", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, ReportItem::ListObject(part)) = Self::report_key(t)? else { return Err(gone()) };
            let table = m.read_host(t, |session, _, _| Ok(Self::table_of(session, sheet, &part)?.id))?;
            Ok(made("Slicers", workbook, SlicerPlace::OfTable(table)))
        });
        handlers.on("PivotTable", "Slicers", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, _, ReportItem::PivotTable(part)) = Self::report_key(t)? else { return Err(gone()) };
            m.with_target(t, |_, _| Ok(made("Slicers", workbook, SlicerPlace::OfPivot(part.clone()))))
        });
        handlers.on("SlicerPivotTables", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.sliced_pivots(t, c)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("SlicerPivotTables", member, Get, |m, t, c| {
                let parts = m.sliced_pivots(t, c)?;
                let part = m.sliced_pivot(t, c, &parts, one(c)?)?;
                let workbook = place(t)?.0;
                m.on_slicers(t, c, |session| pivot_object(session, workbook, &part).ok_or_else(gone))
            });
        }
        for member in ["AddPivotTable", "RemovePivotTable"] {
            handlers.on("SlicerPivotTables", member, Method, Self::connect_pivot);
        }
        handlers.on("SlicerCaches", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.slicer_caches(t, c)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("SlicerCaches", member, Get, |m, t, c| {
                let held = m.slicer_caches(t, c)?;
                let found = match one(c)? {
                    name @ AutoValue::Text(_) => {
                        let name = text_arg(name)?;
                        held.into_iter().find(|own| own.name.eq_ignore_ascii_case(&name))
                    }
                    index => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|at| held.into_iter().nth(at)),
                };
                Ok(made("SlicerCache", place(t)?.0, SlicerPlace::Cache(found.ok_or_else(subscript)?.name)))
            });
        }
        for member in ["Add", "Add2"] {
            handlers.on("SlicerCaches", member, Method, Self::add_slicer_cache);
        }
        for member in [
            "Name", "Index", "OLAP", "SourceType", "SourceName", "ShowAllItems", "SlicerCacheType", "FilterCleared", "List", "CrossFilterType",
            "SortItems", "SortUsingCustomLists", "ListObject", "Slicers", "SlicerItems", "VisibleSlicerItems", "RequireManualUpdate",
            "PivotTables",
        ] {
            handlers.on("SlicerCache", member, Get, Self::slicer_cache_fact);
        }
        for member in ["Name", "CrossFilterType", "SortItems", "SortUsingCustomLists", "ShowAllItems"] {
            handlers.on("SlicerCache", member, Put, Self::put_slicer_cache);
        }
        for member in ["ClearManualFilter", "ClearAllFilters"] {
            handlers.on("SlicerCache", member, Method, |m, t, c| {
                no_args(c)?;
                m.choose_items(t, c, |_, _| true)
            });
        }
        handlers.on("SlicerCache", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let name = m.slicer_cache(t, c)?.name;
            m.change_slicers(c, |slicer| slicer.cache == name, None)?;
            m.runtime().app.new_slicer_caches.borrow_mut().retain(|own| own.1.name != name);
            Ok(AutoValue::Empty)
        });

        handlers.on("SlicerItems", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.slicer_item_list(t, c)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("SlicerItems", member, Get, |m, t, c| {
                let held = m.slicer_item_list(t, c)?;
                let found = match one(c)? {
                    name @ AutoValue::Text(_) => {
                        let name = text_arg(name)?;
                        held.into_iter().find(|item| item_name(&item.value).eq_ignore_ascii_case(&name))
                    }
                    index => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|at| held.into_iter().nth(at)),
                };
                let (workbook, SlicerPlace::Items(cache, _)) = place(t)? else { return Err(gone()) };
                Ok(made("SlicerItem", workbook, SlicerPlace::Item(cache.clone(), found.ok_or_else(subscript)?.value)))
            });
        }
        for member in ["Name", "Caption", "Value", "SourceName", "SourceNameStandard", "Selected", "HasData"] {
            handlers.on("SlicerItem", member, Get, |m, t, c| {
                no_args(c)?;
                let (_, SlicerPlace::Item(_, value)) = place(t)? else { return Err(gone()) };
                let item = m.slicer_item_list(t, c)?.into_iter().find(|item| item.value == *value).ok_or_else(gone)?;
                Ok(match c.member.name.as_str() {
                    "Selected" => AutoValue::Bool(item.chosen),
                    "HasData" => AutoValue::Bool(item.has_data),
                    "Caption" if item.value.is_some() => AutoValue::text(&item.label),
                    _ => AutoValue::text(item_name(&item.value)),
                })
            });
        }
        handlers.on("SlicerItem", "Selected", Put, |m, t, c| {
            let (_, SlicerPlace::Item(_, value)) = place(t)? else { return Err(gone()) };
            let (value, on) = (value.clone(), truth(one(c)?)?);
            m.choose_items(t, c, |item, chosen| if *item == value { on } else { chosen })
        });

        handlers.on("Slicers", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.slicer_list(t, c)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("Slicers", member, Get, |m, t, c| {
                let held = m.slicer_list(t, c)?;
                let found = match one(c)? {
                    name @ AutoValue::Text(_) => {
                        let name = text_arg(name)?;
                        held.into_iter().find(|(_, _, slicer)| slicer.name.eq_ignore_ascii_case(&name))
                    }
                    index => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|at| held.into_iter().nth(at)),
                };
                Ok(made("Slicer", place(t)?.0, SlicerPlace::Slicer(found.ok_or_else(subscript)?.2.name)))
            });
        }
        handlers.on("Slicers", "Add", Method, Self::add_slicer);
        for member in ["Name", "Caption", "NumberOfColumns", "RowHeight", "DisplayHeader", "DisableMoveResizeUI", "Style", "SlicerCache", "SlicerCacheType", "Shape", "ColumnWidth"] {
            handlers.on("Slicer", member, Get, Self::slicer_fact);
        }
        for member in ["Name", "Caption", "NumberOfColumns", "RowHeight", "DisplayHeader", "DisableMoveResizeUI", "Style"] {
            handlers.on("Slicer", member, Put, Self::put_slicer);
        }
        for member in ["Left", "Top", "Width", "Height", "Locked"] {
            handlers.on("Slicer", member, Get, Self::slicer_shape_member);
            handlers.on("Slicer", member, Put, Self::slicer_shape_member);
        }
        for member in ["Delete", "Copy", "Cut"] {
            handlers.on("Slicer", member, Method, Self::slicer_shape_member);
        }
    }

    /// `Slicer.Parent` is its sheet, and that of `ListObject.Slicers` the table.
    pub(super) fn slicer_parent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        match place(target)? {
            (_, SlicerPlace::Slicer(_)) => {
                let shape = self.slicer_shape(target, call)?;
                self.invoke_named(&shape, "Parent", Get, &[])
            }
            (_, SlicerPlace::OfTable(table)) => self.slicer_table(target, call, *table),
            (workbook, SlicerPlace::OfPivot(part)) => self.on_slicers(target, call, |session| pivot_object(session, workbook, part).ok_or_else(gone)),
            (workbook, _) => self.book_parent(target, workbook),
        }
    }

    fn on_slicers<T>(&self, target: &ObjectRef, call: &Call<'_>, mut read: impl FnMut(&HostSession) -> Result<T, AutoError>) -> Result<T, AutoError> {
        let mut out = None;
        self.with_target(target, |access, _| {
            out = Some(read(Self::session_of(access, call)?)?);
            Ok(AutoValue::Empty)
        })?;
        out.ok_or_else(busy)
    }

    /// The caches with slicers, and then those that a program added and gave no slicer yet.
    fn slicer_caches(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Vec<HeldCache>, AutoError> {
        let mut held = self.on_slicers(target, call, |session| Ok(caches(session)))?;
        let workbook = place(target)?.0;
        for (book, cache) in self.runtime().app.new_slicer_caches.borrow().iter() {
            if *book == workbook && !held.iter().any(|own| own.name == cache.name) {
                held.push(cache.clone());
            }
        }
        Ok(held)
    }

    /// The cache that `target` is or belongs to.
    fn slicer_cache(&self, target: &ObjectRef, call: &Call<'_>) -> Result<HeldCache, AutoError> {
        let (SlicerPlace::Cache(name) | SlicerPlace::Items(name, _) | SlicerPlace::Item(name, _) | SlicerPlace::OfCache(name) | SlicerPlace::PivotTables(name)) =
            place(target)?.1 else { return Err(gone()) };
        self.slicer_caches(target, call)?.into_iter().find(|own| own.name == *name).ok_or_else(gone)
    }

    /// The parts of the PivotTables that a cache filters.
    fn sliced_pivots(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Vec<String>, AutoError> {
        let cache = self.slicer_cache(target, call)?;
        if let Filters::NewField(part, ..) = cache.of {
            return Ok(vec![part]);
        }
        self.on_slicers(target, call, |session| Ok(pivot_slicer_tables(session.host(), &cache.name).map(|table| table.part.clone()).collect()))
    }

    /// The part among `parts` that a PivotTable, its number or its name says.
    fn sliced_pivot(&self, target: &ObjectRef, call: &Call<'_>, parts: &[String], which: &AutoValue) -> Result<String, AutoError> {
        match which {
            AutoValue::Object(ObjectRef { key: ObjectKey::Report { item: ReportItem::PivotTable(part), .. }, .. }) => Ok(part.clone()),
            AutoValue::Object(_) => Err(geometry::type_mismatch()),
            AutoValue::Text(_) => {
                let name = text_arg(which)?;
                self.on_slicers(target, call, |session| {
                    session.host().model().definitions().pivots().tables()
                        .find(|table| table.name.eq_ignore_ascii_case(&name) && parts.contains(&table.part))
                        .map(|table| table.part.clone()).ok_or_else(subscript)
                })
            }
            index => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|at| parts.get(at).cloned()).ok_or_else(subscript),
        }
    }

    /// `SlicerPivotTables.AddPivotTable(PivotTable)` and `RemovePivotTable(PivotTable)`.
    fn connect_pivot(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (cache, parts) = (self.slicer_cache(target, call)?, self.sliced_pivots(target, call)?);
        let on = call.member.name.as_str() == "AddPivotTable";
        if on && !matches!(one(call)?, AutoValue::Object(_)) {
            return Err(geometry::type_mismatch());
        }
        let part = self.sliced_pivot(target, call, &parts, one(call)?)?;
        if matches!(cache.of, Filters::NewField(..)) {
            return Err(AutoError::not_modelled(format!("{} before the cache has a slicer", call.label()), SLICERS));
        }
        self.drawing_edits(call, |session| prepare_slicer_connection(session.host(), &cache.name, &part, on).map_err(|_| refused(call)))
    }

    /// One slicer of the cache, or one as a new one would be.
    fn cache_slicer(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Slicer, AutoError> {
        let HeldCache { name, of } = self.slicer_cache(target, call)?;
        self.on_slicers(target, call, |session| {
            let host = session.host();
            if let Some((_, _, held)) = every_slicer(host).find(|(_, _, slicer)| slicer.cache == name) {
                return Ok(held.clone());
            }
            match &of {
                Filters::Column(table, column) => {
                    let sheet = host.model().definitions().tables().iter().find(|own| own.id == *table).ok_or_else(gone)?.sheet;
                    Ok(new_slicer(host, sheet, &name, name.clone(), (*table, *column)))
                }
                Filters::NewField(part, field, _) => {
                    let sheet = host.model().definitions().pivots().tables().find(|table| table.part == *part).ok_or_else(gone)?.area.sheet();
                    Ok(pivot_slicer(host, sheet, part, *field, Some(name.clone())).map_err(|_| refused(call))?.0)
                }
                Filters::Field(_) => Err(gone()),
            }
        })
    }

    fn add_slicer_cache(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(2..=4).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        let workbook = place(target)?.0;
        if let Some(part) = self.slicer_pivot(target, call)? {
            return self.add_pivot_cache(target, call, &part);
        }
        // The table itself, or its name.
        let source = match call.arg(0) {
            AutoValue::Object(table) => match &table.key {
                ObjectKey::Report { item: ReportItem::ListObject(_), .. } => text_arg(&self.invoke_named(table, "Name", Get, &[])?)?,
                _ => return Err(geometry::type_mismatch()),
            },
            name => text_arg(name)?,
        };
        let field = text_arg(call.arg(1))?;
        let wanted = match call.arg(2) { AutoValue::Missing => None, name => Some(text_arg(name)?) };
        let others: Vec<String> = self.runtime().app.new_slicer_caches.borrow().iter().map(|own| own.1.name.clone()).collect();
        let (name, table, column, there) = self.on_slicers(target, call, |session| {
            let host = session.host();
            let table = host.model().definitions().tables().iter()
                .find(|table| calc_value::workbook_names_equal(&table.name, &source)).ok_or_else(|| refused(call))?;
            let at = table.columns.iter().position(|column| calc_value::workbook_names_equal(column, &field)).ok_or_else(subscript)?;
            let column = *table.column_ids.get(at).ok_or_else(|| refused(call))?;
            // A column has one cache.
            if let Some((_, _, held)) = every_slicer(host).find(|(_, _, slicer)| slicer.pivot.is_none() && (slicer.table, slicer.column) == (table.id, column)) {
                return Ok((held.cache.clone(), table.id, column, true));
            }
            Ok((wanted.clone().unwrap_or_else(|| free_cache(host, &table.columns[at], &others)), table.id, column, false))
        })?;
        if !there {
            self.runtime().app.new_slicer_caches.borrow_mut().push((workbook, HeldCache { name: name.clone(), of: Filters::Column(table, column) }));
        }
        Ok(made("SlicerCache", workbook, SlicerPlace::Cache(name)))
    }

    /// The part of the PivotTable that `SlicerCaches.Add2` is given, itself or by its name.
    fn slicer_pivot(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Option<String>, AutoError> {
        match call.arg(0) {
            AutoValue::Object(ObjectRef { key: ObjectKey::Report { item: ReportItem::PivotTable(part), .. }, .. }) => Ok(Some(part.clone())),
            name @ AutoValue::Text(_) => {
                let name = text_arg(name)?;
                self.on_slicers(target, call, |session| {
                    let definitions = session.host().model().definitions();
                    let table = definitions.tables().iter().any(|table| calc_value::workbook_names_equal(&table.name, &name));
                    Ok(definitions.pivots().tables().find(|own| !table && own.name.eq_ignore_ascii_case(&name)).map(|own| own.part.clone()))
                })
            }
            _ => Ok(None),
        }
    }

    fn add_pivot_cache(&self, target: &ObjectRef, call: &Call<'_>, part: &str) -> Reply {
        let workbook = place(target)?.0;
        let field = match call.arg(1) {
            AutoValue::Object(field) => text_arg(&self.invoke_named(field, "SourceName", Get, &[])?)?,
            name => text_arg(name)?,
        };
        let wanted = match call.arg(2) { AutoValue::Missing => None, name => Some(text_arg(name)?) };
        let exists = || AutoError::excel(1004, "This slicer cache already exists");
        let others: Vec<HeldCache> = self.runtime().app.new_slicer_caches.borrow().iter().filter(|own| own.0 == workbook).map(|own| own.1.clone()).collect();
        let cache = self.on_slicers(target, call, |session| {
            let host = session.host();
            let state = host.model().definitions().pivots();
            let table = state.tables().find(|table| table.part == part).ok_or_else(gone)?;
            let fields = &state.caches.caches.get(&table.cache_id).ok_or_else(|| refused(call))?.fields;
            // TYPE_E_ELEMENTNOTFOUND
            let at = fields.iter().position(|own| calc_value::workbook_names_equal(&own.name, &field)).ok_or(AutoError::excel(0x8002_802B_u32 as i32, "Automation error\nElement not found."))?;
            if fields[at].attributes.contains_key("formula") {
                // E_UNEXPECTED
                return Err(AutoError::excel(0x8000_FFFF_u32 as i32, "Automation error\nCatastrophic failure"));
            }
            let new = others.iter().any(|own| matches!(&own.of, Filters::NewField(held, field, _) if held == part && *field == at));
            if new || table.slicers.iter().any(|(own, _)| *own as usize == at) {
                return Err(exists());
            }
            let taken: Vec<String> = others.iter().map(|own| own.name.clone()).collect();
            let name = match &wanted {
                Some(name) if taken.contains(name) || caches(session).iter().any(|own| own.name.eq_ignore_ascii_case(name)) => return Err(exists()),
                Some(name) => name.clone(),
                None => free_cache(host, &fields[at].name, &taken),
            };
            Ok(HeldCache { name, of: Filters::NewField(part.to_owned(), at, fields[at].name.clone()) })
        })?;
        self.runtime().app.new_slicer_caches.borrow_mut().push((workbook, cache.clone()));
        Ok(made("SlicerCache", workbook, SlicerPlace::Cache(cache.name)))
    }

    fn slicer_cache_fact(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let HeldCache { name, of } = self.slicer_cache(target, call)?;
        let workbook = place(target)?.0;
        let pivots = !matches!(of, Filters::Column(..));
        Ok(match call.member.name.as_str() {
            "Name" => AutoValue::text(&name),
            "Index" => {
                let at = self.slicer_caches(target, call)?.iter().position(|own| own.name == name).ok_or_else(gone)?;
                AutoValue::I4(at as i32 + 1)
            }
            "OLAP" | "RequireManualUpdate" => AutoValue::Bool(false),
            "List" => AutoValue::Bool(!pivots),
            "ShowAllItems" if !pivots => AutoValue::Bool(true),
            "PivotTables" if pivots => made("SlicerPivotTables", workbook, SlicerPlace::PivotTables(name)),
            "PivotTables" => return Err(refused(call)),
            // xlDatabase
            "SourceType" => AutoValue::I4(1),
            // Not xlSlicer (1) for the cache of a table (Excel 16.0.20729).
            "SlicerCacheType" => AutoValue::I4(i32::from(pivots)),
            "Slicers" => made("Slicers", workbook, SlicerPlace::OfCache(name)),
            "SlicerItems" => made("SlicerItems", workbook, SlicerPlace::Items(name, false)),
            "VisibleSlicerItems" => made("SlicerItems", workbook, SlicerPlace::Items(name, true)),
            "ListObject" => match of {
                Filters::Column(table, _) => return self.slicer_table(target, call, table),
                _ => return Err(refused(call)),
            },
            "SourceName" => self.on_slicers(target, call, |session| {
                let (table, column) = match &of {
                    Filters::Column(table, column) => (*table, *column),
                    Filters::Field(field) | Filters::NewField(_, _, field) => return Ok(AutoValue::text(field)),
                };
                let tables = session.host().model().definitions().tables();
                let table = tables.iter().find(|own| own.id == table).ok_or_else(gone)?;
                let at = table.column_ids.iter().position(|id| *id == column).ok_or_else(gone)?;
                Ok(AutoValue::text(&table.columns[at]))
            })?,
            "FilterCleared" => {
                let slicer = self.cache_slicer(target, call)?;
                if let Some(pivot) = &slicer.pivot {
                    return Ok(AutoValue::Bool(pivot.items.iter().all(|item| item.chosen)));
                }
                let items = self.on_slicers(target, call, |session| slicer_items(session.host(), &slicer).map_err(|_| refused(call)))?;
                // A condition such as "begins with" chooses no item, and does not count.
                AutoValue::Bool(!items.filtered || items.items.iter().all(|item| !item.chosen))
            }
            member => {
                let slicer = self.cache_slicer(target, call)?;
                match member {
                    "ShowAllItems" => AutoValue::Bool(slicer.pivot.is_none_or(|pivot| pivot.show_missing)),
                    "SortItems" => AutoValue::I4(if slicer.descending { 3 } else { 2 }),
                    "SortUsingCustomLists" => AutoValue::Bool(slicer.custom_lists),
                    _ => AutoValue::I4(match (slicer.hide_without_data, slicer.cross_filter) {
                        (true, _) => 4,
                        (_, CrossFilter::None) => 1,
                        (_, CrossFilter::DataFirst) => 2,
                        (_, CrossFilter::InPlace) => 3,
                    }),
                }
            }
        })
    }

    fn put_slicer_cache(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let HeldCache { name, of } = self.slicer_cache(target, call)?;
        let value = one(call)?;
        let pivots = !matches!(of, Filters::Column(..));
        let mut change: Box<dyn Fn(&mut Slicer)> = Box::new(|_| {});
        match call.member.name.as_str() {
            "Name" => {
                let new = text_arg(value)?;
                if !new.eq_ignore_ascii_case(&name) && self.slicer_caches(target, call)?.iter().any(|own| own.name.eq_ignore_ascii_case(&new)) {
                    return Err(refused(call));
                }
                if pivots {
                    return Err(AutoError::not_modelled(format!("{} for a PivotTable", call.label()), SLICERS));
                }
                change = Box::new(move |slicer| slicer.cache.clone_from(&new));
            }
            "SortUsingCustomLists" => {
                let on = truth(value)?;
                change = Box::new(move |slicer| slicer.custom_lists = on);
            }
            "ShowAllItems" => {
                let on = truth(value)?;
                if pivots {
                    change = Box::new(move |slicer| slicer.pivot.iter_mut().for_each(|pivot| pivot.show_missing = on));
                } else if !on {
                    return Err(AutoError::not_modelled(format!("{} = False", call.label()), SLICERS));
                }
            }
            "SortItems" => {
                let descending = match geometry::integer(value)? {
                    2 => false,
                    3 => true,
                    _ => return Err(subscript()),
                };
                change = Box::new(move |slicer| slicer.descending = descending);
            }
            _ => {
                let (cross, hide) = match geometry::integer(value)? {
                    1 => (CrossFilter::None, false),
                    2 => (CrossFilter::DataFirst, false),
                    3 => (CrossFilter::InPlace, false),
                    4 => (CrossFilter::DataFirst, true),
                    _ => return Err(refused(call)),
                };
                change = Box::new(move |slicer| (slicer.cross_filter, slicer.hide_without_data) = (cross, hide));
            }
        }
        self.change_slicers(call, |slicer| slicer.cache == name, Some(&*change))
    }

    /// The table that a cache filters.
    fn slicer_table(&self, target: &ObjectRef, call: &Call<'_>, table: u32) -> Reply {
        let workbook = place(target)?.0;
        self.on_slicers(target, call, |session| {
            let tables = session.host().model().definitions().tables();
            let table = tables.iter().find(|own| own.id == table).ok_or_else(gone)?;
            Ok(report(workbook, table.sheet, "ListObject", ReportItem::ListObject(table.part.clone())))
        })
    }

    fn slicer_item_list(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Vec<crate::SlicerItem>, AutoError> {
        let slicer = self.cache_slicer(target, call)?;
        let chosen = matches!(place(target)?.1, SlicerPlace::Items(_, true));
        self.on_slicers(target, call, |session| {
            if slicer.pivot.is_some() {
                let items = pivot_slicer_items(session.host(), &slicer).map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), SLICERS))?.0;
                return Ok(items.into_iter().map(|(_, item)| item).filter(|item| !chosen || item.chosen).map(|item| crate::SlicerItem {
                    // Without a mark for them, Excel says that no item has data.
                    has_data: item.has_data && slicer.cross_filter != CrossFilter::None,
                    ..item
                }).collect());
            }
            let mut items = slicer_items(session.host(), &slicer).map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), SLICERS))?.items;
            items.retain(|item| !chosen || item.chosen);
            Ok(items)
        })
    }

    /// Chooses the items for which `choose` says so of their value and of whether they are chosen now. All of them, or none,
    /// is no filter.
    fn choose_items(&self, target: &ObjectRef, call: &Call<'_>, choose: impl Fn(&Option<String>, bool) -> bool) -> Reply {
        let slicer = self.cache_slicer(target, call)?;
        if let Some(pivot) = &slicer.pivot {
            return self.drawing_edits(call, |session| {
                let shown = pivot_slicer_items(session.host(), &slicer).map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), SLICERS))?.0;
                let wants = |item: u32, now: bool| shown.iter().find(|own| own.0 == item).map_or(now, |(_, own)| choose(&own.value, now));
                let next: Vec<bool> = pivot.items.iter().map(|item| wants(item.item, item.chosen)).collect();
                // The last one that is taken away brings all back.
                let clear = next.iter().all(|on| !on) || next.iter().all(|on| *on);
                if pivot.items.iter().zip(&next).all(|(item, next)| item.chosen == (*next || clear)) {
                    return Ok(Vec::new());
                }
                let chosen: Vec<u32> = pivot.items.iter().zip(&next).filter(|(_, on)| **on && !clear).map(|(item, _)| item.item).collect();
                prepare_slicer_choice(session.host(), &slicer.cache, &chosen).map_err(|why| AutoError::excel(1004, why))
            });
        }
        self.drawing_edits(call, |session| {
            let held = slicer_items(session.host(), &slicer).map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), SLICERS))?;
            let chosen: Vec<_> = held.items.iter().filter(|item| choose(&item.value, item.chosen)).collect();
            let clear = chosen.is_empty() || chosen.len() == held.items.len();
            if clear && !held.filtered {
                return Ok(Vec::new());
            }
            let (values, blank) = if clear {
                (Vec::new(), false)
            } else {
                (chosen.iter().filter_map(|item| item.value.clone()).collect(), chosen.iter().any(|item| item.value.is_none()))
            };
            crate::prepare_filter_header(session.host(), held.header, values, blank, clear).map_err(|_| refused(call))
        })
    }

    fn slicer_list(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Vec<(SheetId, u32, Slicer)>, AutoError> {
        let wanted = place(target)?.1.clone();
        self.on_slicers(target, call, |session| {
            let host = session.host();
            Ok(every_slicer(host).filter(|(_, _, slicer)| match &wanted {
                SlicerPlace::OfPivot(part) => slicer.pivot.is_some() && pivot_slicer_tables(host, &slicer.cache).any(|table| table.part == *part),
                SlicerPlace::OfCache(name) => slicer.cache == *name,
                SlicerPlace::OfTable(table) => slicer.pivot.is_none() && slicer.table == *table,
                SlicerPlace::Slicer(name) => slicer.name == *name,
                _ => false,
            }).map(|(sheet, id, slicer)| (sheet, id, slicer.clone())).collect())
        })
    }

    /// `Slicers.Add(SlicerDestination, Level, Name, Caption, Top, Left, Width, Height)`.
    fn add_slicer(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(1..=8).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        let workbook = place(target)?.0;
        let SlicerPlace::OfCache(cache) = place(target)?.1.clone() else { return Err(refused(call)) };
        let of = self.slicer_cache(target, call)?.of;
        let sheet = match call.arg(0) {
            AutoValue::Object(ObjectRef { key: ObjectKey::Worksheet { sheet, .. }, .. }) => *sheet,
            name => {
                let AutoValue::Object(caches) = self.invoke_named(target, "Parent", Get, &[])? else { return Err(busy()) };
                let AutoValue::Object(book) = self.book_parent(&caches, workbook)? else { return Err(busy()) };
                let AutoValue::Object(sheets) = self.invoke_named(&book, "Worksheets", Get, &[])? else { return Err(busy()) };
                match self.invoke_named(&sheets, "Item", Get, std::slice::from_ref(name))? {
                    AutoValue::Object(ObjectRef { key: ObjectKey::Worksheet { sheet, .. }, .. }) => sheet,
                    _ => return Err(refused(call)),
                }
            }
        };
        let words = |at: usize| match call.arg(at) { AutoValue::Missing => Ok(None), text => text_arg(text).map(Some) };
        let (name, caption) = (words(2)?, words(3)?);
        let side = |at: usize| match call.arg(at) { AutoValue::Missing => Ok(None), side => number(side).map(Some) };
        let [top, left, width, height] = [side(4)?, side(5)?, side(6)?, side(7)?];
        let mut own = String::new();
        self.drawing_edits(call, |session| {
            self.guard_drawing_objects(session, sheet)?;
            let host = session.host();
            let field = match &of {
                Filters::Column(table, column) => {
                    let held = host.model().definitions().tables().iter().find(|own| own.id == *table).ok_or_else(gone)?;
                    let at = held.column_ids.iter().position(|id| id == column).ok_or_else(gone)?;
                    &held.columns[at]
                }
                Filters::Field(field) | Filters::NewField(_, _, field) => field,
            };
            if name.as_ref().is_some_and(|name| every_slicer(host).any(|(_, _, slicer)| slicer.name.eq_ignore_ascii_case(name))) {
                return Err(refused(call));
            }
            let ids = match &of { Filters::Column(table, column) => (*table, *column), _ => (0, 0) };
            let mut slicer = new_slicer(host, sheet, name.as_deref().unwrap_or(field), cache.clone(), ids);
            let mut edits = Vec::new();
            if let Filters::NewField(part, at, _) = &of {
                // The PivotTable first: the slicer's own edits read the workbook as it is.
                let new = pivot_slicer(host, sheet, part, *at, Some(cache.clone())).map_err(|_| refused(call))?;
                (slicer.pivot, edits) = (new.0.pivot, new.1);
            }
            slicer.caption = Some(caption.clone().unwrap_or_else(|| field.clone()));
            // A cache's settings are the same for all its slicers.
            if let Some((_, _, other)) = every_slicer(host).find(|(_, _, other)| other.cache == cache) {
                (slicer.descending, slicer.custom_lists, slicer.cross_filter, slicer.hide_without_data) =
                    (other.descending, other.custom_lists, other.cross_filter, other.hide_without_data);
                slicer.pivot.clone_from(&other.pivot);
            }
            own.clone_from(&slicer.name);
            edits.extend(crate::shapes::prepare(host, sheet, host.revision().get(), ShapeChange::AddSlicer {
                slicer: Box::new(slicer), // Excel puts it in the middle of the window; this is its place in the window that was measured
                // (16.0.20729).
                left: Points::new(left.unwrap_or(453.75)), top: Points::new(top.unwrap_or(72.75)),
            }).map_err(|_| refused(call))?);
            Ok(edits)
        })?;
        self.runtime().app.new_slicer_caches.borrow_mut().retain(|held| held.0 != workbook || held.1.name != cache);
        let AutoValue::Object(slicer) = made("Slicer", workbook, SlicerPlace::Slicer(own)) else { return Err(busy()) };
        for (member, side) in [("Width", width), ("Height", height)] {
            if let Some(side) = side {
                self.invoke_named(&slicer, member, Put, &[AutoValue::R8(side)])?;
            }
        }
        Ok(AutoValue::Object(slicer))
    }

    fn slicer_of(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(SheetId, u32, Slicer), AutoError> {
        self.slicer_list(target, call)?.into_iter().next().ok_or_else(gone)
    }

    fn slicer_shape(&self, target: &ObjectRef, call: &Call<'_>) -> Result<ObjectRef, AutoError> {
        let (sheet, id, _) = self.slicer_of(target, call)?;
        match report(place(target)?.0, sheet, "Shape", ReportItem::Shape(id)) {
            AutoValue::Object(shape) => Ok(shape),
            _ => Err(busy()),
        }
    }

    /// What a slicer has as a shape on its sheet.
    fn slicer_shape_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let shape = self.slicer_shape(target, call)?;
        self.invoke_named(&shape, call.member.name.as_str(), call.member.invoke, &call.args)
    }

    fn slicer_fact(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, _, slicer) = self.slicer_of(target, call)?;
        let workbook = place(target)?.0;
        Ok(match call.member.name.as_str() {
            "Name" => AutoValue::text(&slicer.name),
            "Caption" => AutoValue::text(slicer.caption.as_deref().unwrap_or(&slicer.name)),
            "NumberOfColumns" => AutoValue::I4(slicer.columns as i32),
            "RowHeight" => AutoValue::R8(f64::from(slicer.row_height) / EMU),
            "DisplayHeader" => AutoValue::Bool(slicer.show_caption),
            "DisableMoveResizeUI" => AutoValue::Bool(slicer.locked),
            "ColumnWidth" => {
                if slicer.columns != 1 {
                    return Err(AutoError::not_modelled(format!("{} of a slicer with several columns", call.label()), SLICERS));
                }
                // The slicer without its frame: 18 pixels.
                let shape = self.slicer_shape(target, call)?;
                AutoValue::R8((number(&self.invoke_named(&shape, "Width", Get, &[])?)? - 13.5).max(0.0))
            }
            "Style" => {
                let part = BookPart::TableStyle(slicer.style.unwrap_or_else(|| "SlicerStyleLight1".to_owned()));
                AutoValue::Object(object("TableStyle", ObjectKey::BookPart { workbook, part }))
            }
            "SlicerCache" => made("SlicerCache", workbook, SlicerPlace::Cache(slicer.cache)),
            "SlicerCacheType" => AutoValue::I4(1),
            _ => AutoValue::Object(self.slicer_shape(target, call)?),
        })
    }

    fn put_slicer(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (_, _, held) = self.slicer_of(target, call)?;
        let value = one(call)?;
        let change: Box<dyn Fn(&mut Slicer)> = match call.member.name.as_str() {
            "Name" => {
                let name = text_arg(value)?;
                let taken = self.on_slicers(target, call, |session| {
                    Ok(every_slicer(session.host()).any(|(_, _, slicer)| slicer.name != held.name && slicer.name.eq_ignore_ascii_case(&name)))
                })?;
                if name.is_empty() || taken {
                    return Err(refused(call));
                }
                Box::new(move |slicer| slicer.name.clone_from(&name))
            }
            "Caption" => {
                let caption = text_arg(value)?;
                Box::new(move |slicer| slicer.caption = Some(caption.clone()))
            }
            "NumberOfColumns" => {
                let columns = u32::try_from(geometry::integer(value)?).ok().filter(|columns| (1..=20_000).contains(columns)).ok_or_else(|| refused(call))?;
                Box::new(move |slicer| slicer.columns = columns)
            }
            "RowHeight" => {
                let height = number(value)?;
                if !(1.0..=1584.0).contains(&height) {
                    return Err(refused(call));
                }
                Box::new(move |slicer| slicer.row_height = (height * EMU).round() as u32)
            }
            "Style" => {
                let style = match value {
                    AutoValue::Object(style) => text_arg(&self.invoke_named(style, "Name", Get, &[])?)?,
                    name => text_arg(name)?,
                };
                if !SLICER_STYLES.iter().any(|own| *own == style) && !self.on_slicers(target, call, |session| Ok(session.host().has_table_style(&style)))? {
                    return Err(geometry::bad_count());
                }
                Box::new(move |slicer| slicer.style = Some(style.clone()))
            }
            member => {
                let (on, header) = (truth(value)?, member == "DisplayHeader");
                Box::new(move |slicer| if header { slicer.show_caption = on } else { slicer.locked = on })
            }
        };
        self.change_slicers(call, |slicer| slicer.name == held.name, Some(&*change))
    }

    /// Changes the slicers for which `which` says so, or takes them away.
    fn change_slicers(&self, call: &Call<'_>, which: impl Fn(&Slicer) -> bool, change: Option<&dyn Fn(&mut Slicer)>) -> Reply {
        loop {
            // One slicer at a time: each edit is made on the sheet as the one before left it.
            let mut left = false;
            self.drawing_edits(call, |session| {
                left = false;
                let host = session.host();
                for (sheet, id, slicer) in every_slicer(host).filter(|(_, _, slicer)| which(slicer)) {
                    let shape = match change {
                        None => ShapeChange::Delete { id },
                        Some(change) => {
                            let mut new = slicer.clone();
                            change(&mut new);
                            if new == *slicer {
                                continue;
                            }
                            ShapeChange::Slicer { id, slicer: Box::new(new) }
                        }
                    };
                    self.guard_drawing_objects(session, sheet)?;
                    left = true;
                    return crate::shapes::prepare(host, sheet, host.revision().get(), shape).map_err(|_| refused(call));
                }
                Ok(Vec::<CellEdit>::new())
            })?;
            if !left {
                return Ok(AutoValue::Empty);
            }
        }
    }
}
