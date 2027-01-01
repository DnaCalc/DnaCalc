//! The `Sort` object of a worksheet, its filter or a table (dc-jiaqa), as the macro recorder writes a sort: keys collected in
//! `SortFields`, the range, then `Apply`.
use super::range_facts::{RANGES, failed};
use super::report::report;
use super::*;
use calc_doc_model::SortedKey;
use crate::{SessionCommand, SortKey, SortMark, SortOptions, WorkbookCommand};
use calc_object_model::{BookPart, ReportItem, SortPlace};
use super::formatting::ICON_SETS;

/// Excel's own custom lists, in the order `OrderCustom` counts them.
pub(super) const BUILT_IN_ORDERS: [&str; 4] = [
    "Sun,Mon,Tue,Wed,Thu,Fri,Sat",
    "Sunday,Monday,Tuesday,Wednesday,Thursday,Friday,Saturday",
    "Jan,Feb,Mar,Apr,May,Jun,Jul,Aug,Sep,Oct,Nov,Dec",
    "January,February,March,April,May,June,July,August,September,October,November,December",
];

/// The workbook, sheet and place a sort belongs to.
pub(crate) type SortHome = (u64, SheetId, SortPlace);

#[derive(Clone)]
struct Field {
    id: u64,
    key: ObjectRef,
    /// XlSortOn: values 0, cell color 1, font color 2, icon 3.
    on: i32,
    order: i32,
    custom: Option<String>,
    option: i32,
    /// The color it puts first, as `RRGGBB`; None before any is given, empty for the automatic font color.
    color: Option<String>,
    /// The icon it puts first: its set and its place there, both from one.
    icon: Option<(u8, u8)>,
}

impl Field {
    /// The color or icon it puts first, None where it compares values.
    fn mark(&self) -> Option<SortMark> {
        let color = || self.color.as_ref().map(|color| format!("#{color}"));
        Some(match self.on {
            1 => SortMark::Fill(color()),
            2 => SortMark::Font(match self.color.as_deref() {
                Some("") => None,
                // Before a color is given it is black.
                None => Some("#000000".into()),
                Some(color) => Some(format!("#{color}")),
            }),
            3 => SortMark::Icon(self.icon.map(|(set, icon)| (ICON_SETS[usize::from(set) - 1].to_owned(), usize::from(icon) - 1))),
            _ => return None,
        })
    }
}

#[derive(Clone)]
pub(crate) struct SortState {
    fields: Vec<Field>,
    next: u64,
    range: Option<ObjectRef>,
    /// XlYesNoGuess.
    header: i32,
    match_case: bool,
    orientation: i32,
    method: i32,
    /// What the table or the filter remembered of its sort when a macro last saw or changed this one.
    remembered: Vec<SortedKey>,
}

impl Default for SortState {
    fn default() -> Self {
        Self { fields: Vec::new(), next: 0, range: None, header: 0, match_case: false, orientation: 1, method: 1, remembered: Vec::new() }
    }
}

impl SortState {
    /// Every range the sort holds a lease of.
    fn ranges(&self) -> Vec<calc_func::StoredReference> {
        let stored = |range: &ObjectRef| match &range.key {
            ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. } => Some(held.clone()),
            _ => None,
        };
        self.fields.iter().map(|field| &field.key).chain(&self.range).filter_map(stored).collect()
    }
}

fn wrong(member: &str, class: &str) -> AutoError {
    AutoError::excel(1004, format!("Unable to set the {member} property of the {class} class"))
}

fn undefined() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn is_range(value: &AutoValue) -> bool {
    matches!(value, AutoValue::Object(ObjectRef { key: ObjectKey::Range(_) | ObjectKey::RangeView { .. }, .. }))
}

fn one_of(value: &AutoValue, allowed: std::ops::RangeInclusive<i64>, refused: impl Fn() -> AutoError) -> Result<i32, AutoError> {
    let number = geometry::integer(value)?;
    if allowed.contains(&number) { Ok(number as i32) } else { Err(refused()) }
}

impl WorkbookAutomation {
    pub(super) fn register_sort_object(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("Worksheet", "Sort", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::Worksheet { workbook, sheet } = t.key else { return Err(geometry::type_mismatch()) };
            m.with_target(t, |_, _| Ok(report(workbook, sheet, "Sort", ReportItem::Sort(SortPlace::Sheet))))
        });
        handlers.on("ListObject", "Sort", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let part = Self::table_part(t)?;
            m.read_host(t, |_, _, _| Ok(report(workbook, sheet, "Sort", ReportItem::Sort(SortPlace::Table(part.clone())))))
        });
        handlers.on("AutoFilter", "Sort", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, item) = Self::report_key(t)?;
            let ReportItem::AutoFilter(part) = item else { return Err(geometry::type_mismatch()) };
            let place = part.map_or(SortPlace::Filter, SortPlace::Table);
            m.read_host(t, |_, _, _| Ok(report(workbook, sheet, "Sort", ReportItem::Sort(place.clone()))))
        });

        handlers.on("Sort", "SortFields", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, place) = Self::sort_home(t)?;
            m.read_host(t, |_, _, _| Ok(report(workbook, sheet, "SortFields", ReportItem::SortFields(place.clone()))))
        });
        handlers.on("Sort", "SetRange", Method, |m, t, c| {
            let [range] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let AutoValue::Object(range) = range else { return Err(geometry::type_mismatch()) };
            let range = m.keep_range(range)?;
            m.with_sort(t, move |sort| sort.range = Some(range))
        });
        handlers.on("Sort", "Rng", Get, |m, t, c| {
            no_args(c)?;
            let range = m.sort_state(t)?.range;
            range.map_or(Ok(AutoValue::Empty), |range| Ok(AutoValue::Object(m.keep_range(&range)?)))
        });
        for member in ["Header", "MatchCase", "Orientation", "SortMethod"] {
            handlers.on("Sort", member, Get, |m, t, c| {
                no_args(c)?;
                let sort = m.sort_state(t)?;
                Ok(match c.member.name.as_str() {
                    "Header" => AutoValue::I4(sort.header),
                    "MatchCase" => AutoValue::Bool(sort.match_case),
                    "Orientation" => AutoValue::I4(sort.orientation),
                    _ => AutoValue::I4(sort.method),
                })
            });
            handlers.on("Sort", member, Put, |m, t, c| {
                let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let refused = || wrong(&c.member.name, "Sort");
                match c.member.name.as_str() {
                    "Header" => one_of(value, 0..=2, refused).and_then(|header| m.with_sort(t, |sort| sort.header = header)),
                    "MatchCase" => geometry::boolean(value).and_then(|on| m.with_sort(t, |sort| sort.match_case = on)),
                    "Orientation" => one_of(value, 1..=2, refused).and_then(|way| m.with_sort(t, |sort| sort.orientation = way)),
                    _ => one_of(value, 1..=2, refused).and_then(|method| m.with_sort(t, |sort| sort.method = method)),
                }
            });
        }
        handlers.on("Sort", "Apply", Method, Self::sort_apply);

        handlers.on("SortFields", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.sort_state(t)?.fields.len() as i32))
        });
        handlers.on("SortFields", "Clear", Method, |m, t, c| {
            no_args(c)?;
            m.with_sort(t, |sort| sort.fields.clear())
        });
        for member in ["Add", "Add2"] {
            handlers.on("SortFields", member, Method, Self::sort_field_add);
        }
        for member in ["Item", "_Default"] {
            handlers.on("SortFields", member, Get, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let index = geometry::integer(index)?;
                let (workbook, sheet, place) = Self::sort_home(t)?;
                let sort = m.sort_state(t)?;
                let field = usize::try_from(index - 1).ok().and_then(|at| sort.fields.get(at))
                    .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                Ok(report(workbook, sheet, "SortField", ReportItem::SortField(place, field.id)))
            });
        }

        for member in ["Key", "Order", "SortOn", "DataOption", "CustomOrder", "Priority"] {
            handlers.on("SortField", member, Get, |m, t, c| {
                no_args(c)?;
                let sort = m.sort_state(t)?;
                let at = Self::sort_field(t, &sort)?;
                let field = &sort.fields[at];
                Ok(match c.member.name.as_str() {
                    "Key" => AutoValue::Object(m.keep_range(&field.key)?),
                    "Order" => AutoValue::I4(field.order),
                    "SortOn" => AutoValue::I4(field.on),
                    "DataOption" => AutoValue::I4(field.option),
                    "CustomOrder" => field.custom.as_deref().map_or(AutoValue::Empty, AutoValue::text),
                    _ => AutoValue::I4(at as i32 + 1),
                })
            });
        }
        for member in ["Order", "SortOn", "DataOption", "CustomOrder", "Priority"] {
            handlers.on("SortField", member, Put, |m, t, c| {
                let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let refused = || wrong(&c.member.name, "SortField");
                let mut sort = m.sort_state(t)?;
                let at = Self::sort_field(t, &sort)?;
                match c.member.name.as_str() {
                    "Order" => sort.fields[at].order = one_of(value, 1..=2, refused)?,
                    "SortOn" => sort.fields[at].on = one_of(value, 0..=3, refused)?,
                    "DataOption" => sort.fields[at].option = one_of(value, 0..=1, refused)?,
                    "CustomOrder" => sort.fields[at].custom = custom_order(value, &m.custom_lists())?,
                    _ => {
                        let to = one_of(value, 1..=sort.fields.len() as i64, refused)? as usize - 1;
                        let field = sort.fields.remove(at);
                        sort.fields.insert(to, field);
                    }
                }
                m.with_sort(t, move |held| *held = sort)
            });
        }
        // What it looks for: an object with the color, or the icon.
        handlers.on("SortField", "SortOnValue", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, item) = Self::report_key(t)?;
            let sort = m.sort_state(t)?;
            let field = &sort.fields[Self::sort_field(t, &sort)?];
            match field.on {
                1 => Ok(report(workbook, sheet, "Interior", item)),
                2 => Ok(report(workbook, sheet, "Font", item)),
                3 => match field.icon {
                    Some((set, icon)) => Ok(AutoValue::Object(object("Icon", ObjectKey::BookPart { workbook, part: BookPart::Icon(set, icon) }))),
                    None => Ok(AutoValue::Empty),
                },
                _ => Err(undefined()),
            }
        });
        handlers.on("SortField", "SetIcon", Method, |m, t, c| {
            let [AutoValue::Object(ObjectRef { key: ObjectKey::BookPart { part: BookPart::Icon(set, icon), .. }, .. })] = c.args.as_slice() else {
                return Err(geometry::type_mismatch());
            };
            let sort = m.sort_state(t)?;
            let at = Self::sort_field(t, &sort)?;
            if sort.fields[at].on != 3 {
                return Err(undefined());
            }
            m.with_sort(t, |sort| sort.fields[at].icon = Some((*set, *icon)))
        });
        handlers.on("SortField", "ModifyKey", Method, |m, t, c| {
            let [AutoValue::Object(key)] = c.args.as_slice() else { return Err(geometry::type_mismatch()) };
            let mut sort = m.sort_state(t)?;
            let at = Self::sort_field(t, &sort)?;
            sort.fields[at].key = m.keep_range(key)?;
            m.with_sort(t, move |held| *held = sort)
        });
        handlers.on("SortField", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let at = Self::sort_field(t, &m.sort_state(t)?)?;
            m.with_sort(t, |sort| drop(sort.fields.remove(at)))
        });
    }

    fn sort_home(target: &ObjectRef) -> Result<SortHome, AutoError> {
        let (workbook, sheet, item) = Self::report_key(target)?;
        match item {
            ReportItem::Sort(place) | ReportItem::SortFields(place) | ReportItem::SortField(place, _) => Ok((workbook, sheet, place)),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn sort_state(&self, target: &ObjectRef) -> Result<SortState, AutoError> {
        let home = Self::sort_home(target)?;
        let held = self.read_host(target, |_, _, _| Ok(self.runtime().app.sorts.borrow().get(&home).cloned()))?;
        let keys = self.remembered_keys(target, &home.2)?;
        let remembered: Vec<_> = keys.iter().map(|(_, key, _)| key.clone()).collect();
        // A sort from the arrow of a header, or Clear, takes the place of what a macro had set.
        if let Some(held) = held {
            // The macro's ranges move along with inserted columns as the remembered columns do.
            let moved = || -> Result<bool, AutoError> {
                let as_before = |(old, new): (&SortedKey, &SortedKey)| SortedKey { column: new.column, ..old.clone() } == *new;
                if held.fields.len() != keys.len() || held.remembered.len() != remembered.len() || !held.remembered.iter().zip(&remembered).all(as_before) {
                    return Ok(false);
                }
                for (field, (area, ..)) in held.fields.iter().zip(&keys) {
                    let mut same = false;
                    let read = self.with_range(&field.key, |_, _, range, _| {
                        same = range.areas()[0].first().column() == area.first().column();
                        Ok(AutoValue::Empty)
                    });
                    if read.is_err() || !same {
                        return Ok(false);
                    }
                }
                Ok(true)
            };
            if held.remembered == remembered || moved()? {
                return Ok(held);
            }
            for dropped in held.ranges() {
                self.release_stored(&dropped);
            }
            self.runtime().app.sorts.borrow_mut().remove(&home);
        }
        let mut sort = SortState { remembered, ..SortState::default() };
        for (area, by, mark) in keys {
            sort.match_case = by.case_sensitive;
            let AutoValue::Object(key) = self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells))? else {
                return Err(geometry::type_mismatch());
            };
            let (on, color, icon) = match mark {
                None => (0, None, None),
                Some(SortMark::Fill(color)) => (1, color, None),
                Some(SortMark::Font(color)) => (2, Some(color.unwrap_or_default()), None),
                Some(SortMark::Icon(icon)) => (3, None, icon.and_then(|(set, icon)| {
                    let set = ICON_SETS.iter().position(|own| *own == set)?;
                    Some((u8::try_from(set).ok()? + 1, u8::try_from(icon).ok()? + 1))
                })),
            };
            let color = color.map(|color| color.trim_start_matches('#').to_owned());
            sort.next += 1;
            sort.fields.push(Field { id: sort.next, key, on, order: if by.descending { 2 } else { 1 }, custom: (!by.list.is_empty()).then(|| by.list.join(",")), option: 0, color, icon });
        }
        if !sort.fields.is_empty() {
            self.runtime().app.sorts.borrow_mut().insert(home, sort.clone());
        }
        Ok(sort)
    }

    /// The cells below the header in each column that a table or a filter is sorted by, and how. `Range.Sort` and the
    /// sheet's own sort change nothing here (Excel 16.0.20729).
    fn remembered_keys(&self, target: &ObjectRef, place: &SortPlace) -> Result<Vec<(GridArea, SortedKey, Option<SortMark>)>, AutoError> {
        // None for a color that can't be told.
        let mark = |session: &HostSession, key: &SortedKey| {
            key.look.as_ref().map(|look| crate::filter::mark_of(session.host(), look)).transpose().ok()
        };
        self.read_host(target, |session, sheet, _| Ok(match place {
            SortPlace::Table(part) => {
                let table = Self::table_of(session, sheet, part)?;
                let left = table.area.first().column();
                table.sorted.iter().filter_map(|key| Some((Self::data_body_area(&table, left + key.column, left + key.column)?, key.clone(), mark(session, key)?))).collect()
            }
            SortPlace::Filter => session.host().model().definitions().auto_filter(sheet).map_or_else(Vec::new, |filter| {
                let (first, last) = (filter.area.first().row() + 1, filter.area.last().row());
                let column = |at: u32| GridArea::new(CellKey::new(sheet, first, at).ok()?, CellKey::new(sheet, last, at).ok()?).ok();
                filter.sorted.iter().filter(|_| first <= last).filter_map(|key| Some((column(key.column)?, key.clone(), mark(session, key)?))).collect()
            }),
            SortPlace::Sheet => Vec::new(),
        }))
    }

    /// A range the sort keeps: a lease of its own, since the macro may let go of its object at once.
    fn keep_range(&self, range: &ObjectRef) -> Result<ObjectRef, AutoError> {
        match self.with_range(range, |access, _, range, axis| self.acquire(access, range, axis))? {
            AutoValue::Object(kept) => Ok(kept),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn with_sort(&self, target: &ObjectRef, change: impl FnOnce(&mut SortState)) -> Reply {
        let mut sort = self.sort_state(target)?;
        let mut before = sort.ranges();
        change(&mut sort);
        for kept in sort.ranges() {
            if let Some(at) = before.iter().position(|range| *range == kept) {
                before.swap_remove(at);
            }
        }
        for dropped in &before {
            self.release_stored(dropped);
        }
        self.runtime().app.sorts.borrow_mut().insert(Self::sort_home(target)?, sort);
        Ok(AutoValue::Empty)
    }

    fn sort_field(target: &ObjectRef, sort: &SortState) -> Result<usize, AutoError> {
        let ReportItem::SortField(_, id) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        sort.fields.iter().position(|field| field.id == id).ok_or_else(|| AutoError::excel(424, "Object required"))
    }

    /// The color a sort key or a filter looks for, which programs reach as the fill or the font of `SortOnValue` and
    /// `Criteria1`. None for every other fill and font.
    pub(super) fn sought_color(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Option<AutoValue>, AutoError> {
        let ObjectKey::Report { item, .. } = &target.key else { return Ok(None) };
        let class = if super::ownership::class_name(target) == "Font" { "Font" } else { "Interior" };
        let member = call.member.name.as_str();
        let writes = call.member.invoke == InvokeKind::Put;
        let color = match item {
            ReportItem::SortField(..) => {
                let sort = self.sort_state(target)?;
                let at = Self::sort_field(target, &sort)?;
                if writes {
                    let color = match (member, call.arg(0)) {
                        ("Color", value) => Some(super::chart_elements::color_text(value)?),
                        ("ColorIndex", value) => match geometry::integer(value)? {
                            -4142 | -4105 | 0 => (class == "Font").then(String::new),
                            index => Some(super::chart_elements::palette_color(index).ok_or_else(|| wrong(member, class))?),
                        },
                        _ => return Err(AutoError::not_modelled(format!("SortField.SortOnValue.{member}"), RANGES)),
                    };
                    return self.with_sort(target, |sort| sort.fields[at].color = color).map(Some);
                }
                let color = sort.fields[at].color.clone().or_else(|| (class == "Font").then(|| "000000".to_owned()));
                color.filter(|color| !color.is_empty())
            }
            ReportItem::Filter(..) if !writes => self.color_of_filter(target)?,
            ReportItem::Filter(..) => return Err(wrong(member, class)),
            _ => return Ok(None),
        };
        // What a cell without a fill or a font color of its own answers.
        let (none, black_or_white) = if class == "Font" { (-4105, 0) } else { (-4142, 0xFF_FF_FF) };
        Ok(Some(AutoValue::I4(match (member, color) {
            ("Color", color) => color.as_deref().and_then(super::chart_format::bgr).unwrap_or(black_or_white),
            ("ColorIndex", Some(color)) => super::chart_format::palette_index(&color)?,
            ("ColorIndex", None) => none,
            ("Pattern", color) => if color.is_some() { 1 } else { -4142 },
            _ => return Err(AutoError::not_modelled(format!("{member} of the color a sort or filter looks for"), RANGES)),
        })))
    }

    /// `SortFields.Add(Key, SortOn, Order, CustomOrder, DataOption)`; `Add2` has a SubField more, for data types.
    fn sort_field_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 6 {
            return Err(geometry::bad_count());
        }
        let refused = || failed("SortFields", &call.member.name);
        let AutoValue::Object(key) = call.arg(0) else { return Err(geometry::type_mismatch()) };
        if !is_range(call.arg(0)) {
            return Err(geometry::type_mismatch());
        }
        self.with_range(key, |_, _, _, _| Ok(AutoValue::Empty))?;
        if !call.arg(5).is_missing() {
            return Err(AutoError::not_modelled("SortFields.Add2 with a SubField", RANGES));
        }
        let given = |index: usize, allowed, otherwise| {
            if call.arg(index).is_missing() { Ok(otherwise) } else { one_of(call.arg(index), allowed, refused) }
        };
        let (on, order, option) = (given(1, 0..=3, 0)?, given(2, 1..=2, 1)?, given(4, 0..=1, 0)?);
        let custom = custom_order(call.arg(3), &self.custom_lists())?;
        let mut sort = self.sort_state(target)?;
        if sort.fields.len() == 64 {
            return Err(refused());
        }
        sort.next += 1;
        let id = sort.next;
        sort.fields.push(Field { id, key: self.keep_range(key)?, on, order, custom, option, color: None, icon: None });
        self.with_sort(target, move |held| *held = sort)?;
        let (workbook, sheet, place) = Self::sort_home(target)?;
        Ok(report(workbook, sheet, "SortField", ReportItem::SortField(place, id)))
    }

    fn sort_apply(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let refuse = |what: &str| Err(AutoError::not_modelled(format!("Sort.Apply {what}"), RANGES));
        let bad = || AutoError::excel(1004, "The sort reference is not valid. Make sure that it's within the data you want to sort, and the first Sort By box isn't the same or blank.");
        let (_, sheet, place) = Self::sort_home(target)?;
        let sort = self.sort_state(target)?;
        let across = sort.orientation == 2;
        if across && (sort.match_case || sort.fields.iter().any(|field| field.custom.is_some() || field.on != 0 || field.option != 0)) {
            return refuse("from left to right with a color, a custom list, upper case or text as numbers");
        }
        if sort.method != 1 {
            return refuse("by stroke count");
        }
        let area_of = |range: &ObjectRef| {
            let mut area = None;
            self.with_range(range, |_, _, range, _| {
                area = Some(range.areas()[0]);
                Ok(AutoValue::Empty)
            })?;
            area.ok_or_else(bad)
        };
        let ranged = sort.range.as_ref().map(area_of).transpose()?;
        let keys = sort.fields.iter().map(|field| Ok((area_of(&field.key)?, field.order == 2))).collect::<Result<Vec<_>, AutoError>>()?;
        self.mutate_with_owner(target, call, RANGES, |session, _| {
            let host = session.host();
            let definitions = host.model().definitions();
            // A table and a filter sort their own rows below the header, whatever the range says.
            let (area, header) = match &place {
                SortPlace::Sheet => (ranged.ok_or_else(bad)?, None),
                SortPlace::Filter => (definitions.auto_filter(sheet).ok_or_else(bad)?.area, Some(true)),
                SortPlace::Table(part) => {
                    let table = Self::table_of(session, sheet, part)?;
                    let last = CellKey::new(sheet, table.area.last().row() - table.totals_rows, table.area.last().column()).map_err(|_| bad())?;
                    (GridArea::new(table.area.first(), last).map_err(|_| bad())?, Some(table.header_rows > 0))
                }
            };
            let mut area = area;
            if header.is_none() && area.cell_count() == 1 {
                area = crate::filter::current_region(host.model(), area.first());
            }
            self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Sort(area), || failed("Sort", "Apply"))?;
            if across {
                if !matches!(place, SortPlace::Sheet) || keys.is_empty() {
                    return Err(bad());
                }
                let rows = keys.iter()
                    .map(|(key, descending)| Ok((CellKey::new(area.sheet(), key.first().row(), key.first().column()).map_err(|_| bad())?, *descending)))
                    .collect::<Result<Vec<_>, AutoError>>()?;
                let (edits, from) = crate::sort_columns::prepare(host, area, &rows, false)
                    .map_err(|why| super::mutation::refused_edit(why, RANGES))?;
                return Ok(SessionCommand::EditFrom { edits, sources: vec![from] });
            }
            let header = match (header, sort.header) {
                (Some(header), _) => header,
                (None, 0) => super::cells::guess_sort_header(host, area)?,
                (None, header) => header == 1,
            };
            if keys.is_empty() {
                return Err(bad());
            }
            let keys = keys.iter()
                .map(|(key, descending)| {
                    let column = key.first().column();
                    // `Key:=Range("C1")` means the column, whichever sheet is the active one (Excel 16.0.20729).
                    let inside = (area.first().column()..=area.last().column()).contains(&column);
                    if inside { Ok(SortKey { column, descending: *descending }) } else { Err(bad()) }
                })
                .collect::<Result<Vec<_>, _>>()?;
            // A header alone is sorted already, as in a filter without rows (Excel 16.0.20729).
            if header && area.row_count() == 1 {
                return Ok(SessionCommand::Edit { edits: Vec::new() });
            }
            let custom = |field: &Field| field.custom.iter().flat_map(|list| list.split(',')).map(|item| item.trim().to_owned()).collect();
            Ok(SessionCommand::Command(WorkbookCommand::SortRowsWithOptions {
                area,
                keys,
                header,
                revision: host.revision().get(),
                options: SortOptions {
                    case_sensitive: sort.match_case,
                    custom_orders: sort.fields.iter().map(custom).collect(),
                    marks: sort.fields.iter().map(Field::mark).collect(),
                    texts_as_numbers: sort.fields.iter().map(|field| field.option == 1).collect(),
                    unremembered: matches!(place, SortPlace::Sheet),
                },
            }))
        })?;
        // The table or the filter remembers this sort now, and the macro's keys stay as they are.
        let home = Self::sort_home(target)?;
        let remembered = self.remembered_keys(target, &home.2)?.into_iter().map(|(_, key, _)| key).collect();
        if let Some(held) = self.runtime().app.sorts.borrow_mut().get_mut(&home) {
            held.remembered = remembered;
        }
        Ok(AutoValue::Empty)
    }
}

/// The items separated by commas, or the number of one of Excel's own lists.
fn custom_order(value: &AutoValue, lists: &[Vec<String>]) -> Result<Option<String>, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(None),
        AutoValue::Text(text) => Ok(Some(text.to_string_lossy()).filter(|text| !text.is_empty())),
        value => match geometry::integer(value)? {
            0 => Ok(None),
            list => usize::try_from(list - 1).ok().and_then(|at| lists.get(at)).map(|list| Some(list.join(",")))
                .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error")),
        },
    }
}
