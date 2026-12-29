//! Range members that change cells as Home and Data commands do: Replace, the Clear and Fill menus, outlines, notes and
//! links (dc-jiaqa). Each prepares the edit the command of the same name prepares for a person.
use super::range_facts::{RANGES, failed};
use super::*;
use crate::{CellEdit, ClearWhat, FillHandleChoice, OutlineChange, SessionCommand, SpecialKind, WorkbookCommand};
use calc_doc_model::Axis;

pub(super) fn optional_bool(value: &AutoValue, default: bool) -> Result<bool, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(default),
        value => geometry::boolean(value),
    }
}

pub(super) fn optional_number(value: &AutoValue, default: i64) -> Result<i64, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(default),
        value => geometry::integer(value),
    }
}

#[derive(Clone, Copy)]
enum Fill {
    Down,
    Up,
    Right,
    Left,
}

/// The rectangles of cells given by rows: neighbours in a row, and rows that hold the same columns.
fn joined(cells: &[CellKey]) -> Vec<GridArea> {
    let mut areas: Vec<(CellKey, CellKey)> = Vec::new();
    for &at in cells {
        match areas.last_mut() {
            Some((_, last)) if last.row() == at.row() && last.column() + 1 == at.column() => *last = at,
            _ => areas.push((at, at)),
        }
    }
    let mut joined: Vec<(CellKey, CellKey)> = Vec::new();
    for (first, last) in areas {
        let above = joined.iter_mut().rev().take_while(|(_, end)| end.row() + 1 >= first.row())
            .find(|(start, end)| end.row() + 1 == first.row() && start.column() == first.column() && end.column() == last.column());
        match above {
            Some((_, end)) => *end = last,
            None => joined.push((first, last)),
        }
    }
    joined.into_iter().filter_map(|(first, last)| GridArea::new(first, last).ok()).collect()
}

/// The part of `range` whose notes may go: all of it, but on a sheet with protected objects, for macros under
/// `UserInterfaceOnly` too, only the cells of notes whose box isn't locked (Excel 16.0.20729).
pub(super) fn open_notes(host: &crate::HostState, range: &ReferenceLike) -> Option<ReferenceLike> {
    if !host.held_protection(range.sheet()).is_some_and(|held| held.objects) {
        return Some(range.clone());
    }
    let notes = host.model().definitions().review_notes(range.sheet()).iter()
        .filter(|note| !crate::review::note_frame(note).locked && range.areas().iter().any(|area| area.contains(note.at)))
        .map(|note| GridArea::cell(note.at));
    ReferenceLike::from_areas(notes.collect()).ok()
}

impl WorkbookAutomation {
    /// `Range.Justify`: the texts of the first column run on over the rows, each line as wide as the range. An empty cell
    /// parts one text from the next. Compared with Excel 16.0.20729 for one text; the widths are close, not Excel's own.
    fn range_justify(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let mut lines = Vec::new();
        let mut asked = 0;
        self.with_range(target, |access, _, range, _| {
            let host = Self::session_of(access, call)?.host();
            let [area] = range.areas() else { return Err(failed("Range", "Justify")) };
            let (first, last) = (area.first(), area.last());
            let width: f64 = (first.column()..=last.column()).map(|column| host.column_points(area.sheet(), column)).sum();
            let size = host.style_font(host.cell_style(first)).and_then(|font| font.size.as_deref()?.parse::<f64>().ok()).unwrap_or(11.0);
            asked = last.row() - first.row() + 1;
            let mut words: Vec<String> = Vec::new();
            let end = |words: &mut Vec<String>, lines: &mut Vec<String>| {
                if !words.is_empty() {
                    lines.extend(crate::print_plan::lines_within(&words.join(" "), width, size));
                    words.clear();
                }
            };
            for row in first.row()..=last.row().min(first.row() + 9_999) {
                let at = CellKey::new(area.sheet(), row, first.column()).map_err(|_| failed("Range", "Justify"))?;
                match host.model().cell(at) {
                    None => {
                        end(&mut words, &mut lines);
                        lines.push(String::new());
                    }
                    Some(calc_doc_model::CellInput::Text(text)) => words.push(text.text().to_string_lossy().trim().to_owned()),
                    // Numbers and formulas do not run on.
                    Some(_) => return Err(failed("Range", "Justify")),
                }
            }
            end(&mut words, &mut lines);
            Ok(AutoValue::Empty)
        })?;
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        let cell = |row: usize| match self.invoke_named(target, "Item", InvokeKind::Get, &[AutoValue::I4(row as i32 + 1), AutoValue::I4(1)])? {
            AutoValue::Object(cell) => Ok(cell),
            _ => Err(failed("Range", "Justify")),
        };
        for row in 0..lines.len().max(asked.min(10_000) as usize) {
            match lines.get(row).filter(|line| !line.is_empty()) {
                Some(line) => self.invoke_named(&cell(row)?, "Value", InvokeKind::Put, &[AutoValue::text(line)])?,
                None => self.invoke_named(&cell(row)?, "ClearContents", InvokeKind::Method, &[])?,
            };
        }
        Ok(AutoValue::Bool(true))
    }

    pub(super) fn register_range_edits(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("Range", "Replace", Method, Self::range_replace);
        handlers.on("Range", "ClearFormats", Method, |m, t, c| {
            m.clear(t, c, ClearWhat::Formats)?;
            m.looks_changed(t, c, false)
        });
        handlers.on("Range", "ClearNotes", Method, |m, t, c| m.clear(t, c, ClearWhat::Notes));
        handlers.on("Range", "ClearHyperlinks", Method, |m, t, c| m.clear(t, c, ClearWhat::Links));
        handlers.on("Range", "FillDown", Method, |m, t, c| m.fill(t, c, Fill::Down));
        handlers.on("Range", "FillUp", Method, |m, t, c| m.fill(t, c, Fill::Up));
        handlers.on("Range", "FillRight", Method, |m, t, c| m.fill(t, c, Fill::Right));
        handlers.on("Range", "FillLeft", Method, |m, t, c| m.fill(t, c, Fill::Left));
        handlers.on("Range", "AutoFill", Method, Self::range_auto_fill);
        handlers.on("Range", "DataSeries", Method, Self::range_data_series);
        handlers.on("Range", "Justify", Method, Self::range_justify);
        handlers.on("Range", "InsertIndent", Method, Self::range_insert_indent);
        handlers.on("Range", "Group", Method, |m, t, c| m.group(t, c, true));
        handlers.on("Range", "Ungroup", Method, |m, t, c| m.group(t, c, false));
        handlers.on("Range", "OutlineLevel", Get, Self::outline_level);
        handlers.on("Range", "OutlineLevel", Put, Self::put_outline_level);
        handlers.on("Range", "ClearOutline", Method, Self::clear_outline);
        handlers.on("Range", "AutoOutline", Method, Self::auto_outline);
        handlers.on("Range", "Dirty", Method, Self::range_dirty);
        handlers.on("Range", "UseStandardWidth", Put, |m, t, c| m.standard_size(t, c, Axis::Columns));
        handlers.on("Range", "UseStandardHeight", Put, |m, t, c| m.standard_size(t, c, Axis::Rows));
        handlers.on("Range", "CreateNames", Method, Self::create_names);
        handlers.on("Range", "ApplyNames", Method, Self::apply_names);
        handlers.on("Range", "Consolidate", Method, Self::consolidate);
    }

    /// After ClearFormats, a paste of formats and a Replace that found nothing Excel calculates its volatile formulas,
    /// as it doesn't after other changes of looks (Excel 16.0.20729).
    pub(super) fn looks_changed(&self, target: &ObjectRef, call: &Call<'_>, nothing_found: bool) -> Reply {
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            if session.host().volatile_formulas_rest(nothing_found) {
                self.calculate_volatile(session, call)?;
            }
            Ok(AutoValue::Bool(true))
        })
    }

    /// The edits `prepare` makes of the range, as one step: nothing to change is no failure.
    pub(super) fn edit_range(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        prepare: impl Fn(&Self, &HostSession, &ReferenceLike) -> Result<Vec<CellEdit>, AutoError>,
    ) -> Reply {
        self.mutate_pre(
            target,
            call,
            RANGES,
            |session, range| {
                let range = range.ok_or_else(geometry::type_mismatch)?.clone();
                let edits = prepare(self, session, &range)?;
                if edits.is_empty() {
                    return Ok(super::mutation::PreWrite::Done);
                }
                let receipt = session.execute(SessionCommand::Edit { edits });
                if let Some(error) = receipt.error {
                    return Err(AutoError::not_modelled(format!("{}: {error}", call.label()), RANGES));
                }
                Self::settle(session, receipt.recalc, call)?;
                Ok(super::mutation::PreWrite::Done)
            },
            |_, _| Err(geometry::type_mismatch()),
        )
    }

    /// `Range.ApplyNames(Names, IgnoreRelativeAbsolute, UseRowColumnNames, OmitColumn, OmitRow, Order, AppendLast)`.
    /// One cell stands for the whole sheet, as in the dialog.
    fn apply_names(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 7 {
            return Err(geometry::bad_count());
        }
        let text = |value: &AutoValue| value.as_text().ok_or_else(geometry::type_mismatch);
        let asked = match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => None,
            AutoValue::Array(names) => Some(names.values.iter().map(text).collect::<Result<Vec<_>, _>>()?),
            name => Some(vec![text(name)?]),
        };
        let any_reference = optional_bool(call.arg(1), true)?;
        self.edit_range(target, call, |model, session, range| {
            let host = session.host();
            let whole = GridArea::new(CellKey::new(range.sheet(), 1, 1).expect("a cell"), CellKey::new(range.sheet(), calc_value::MAX_ROWS, calc_value::MAX_COLUMNS).expect("a cell")).expect("a sheet");
            let areas = if range.areas().iter().map(|area| area.cell_count()).sum::<u64>() == 1 { &[whole][..] } else { range.areas() };
            model.guard_edit(session, range.sheet(), crate::ProtectedEdit::Cells(areas))?;
            let names = asked.clone().unwrap_or_else(|| host.model().definitions().names().iter().map(|name| name.name.clone()).collect());
            crate::prepare_apply_names(host, areas, &names, !any_reference).map_err(|why| AutoError::excel(1004, why))
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// `Range.Consolidate(Sources, Function, TopRow, LeftColumn, CreateLinks)`: the sources are references as text in
    /// R1C1 notation, `Sheet1!R1C1:R37C6`.
    fn consolidate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        use calc_session_types::SubtotalFunction as Function;
        if call.args.len() > 5 {
            return Err(geometry::bad_count());
        }
        let AutoValue::Array(sources) = call.arg(0) else {
            return Err(AutoError::not_modelled("Range.Consolidate without its sources", RANGES));
        };
        if optional_bool(call.arg(4), false)? {
            return Err(AutoError::not_modelled("Range.Consolidate with links to its sources", RANGES));
        }
        // XlConsolidationFunction.
        let function = match optional_number(call.arg(1), -4157)? {
            -4106 => Function::Average,
            -4112 => Function::Count,
            -4113 => Function::CountNumbers,
            -4136 => Function::Max,
            -4139 => Function::Min,
            -4149 => Function::Product,
            -4155 => Function::StdDev,
            -4156 => Function::StdDevP,
            -4157 => Function::Sum,
            -4164 => Function::Var,
            -4165 => Function::VarP,
            _ => return Err(failed("Range", "Consolidate")),
        };
        let (top_labels, left_labels) = (optional_bool(call.arg(2), false)?, optional_bool(call.arg(3), false)?);
        let sources: Vec<_> = sources.values.iter().map(|source| source.as_text().ok_or_else(geometry::type_mismatch)).collect::<Result<_, _>>()?;
        let asked = std::cell::RefCell::new(Vec::new());
        self.edit_range(target, call, |model, session, range| {
            let host = session.host();
            let to = range.areas()[0].first();
            let area = |source: &String| {
                let text = calc_engine::convert_formula_reference_type(
                    host.model(), source, to, calc_fml::reference::ReferenceNotation::R1C1, calc_fml::reference::ReferenceNotation::A1, None,
                );
                if let Some(text) = &text {
                    asked.borrow_mut().push(text.clone());
                }
                match text.map(|text| host.resolve_reference_text(to, &text)) {
                    Some(calc_fml::reference::TextReference::Area(area)) => Ok(area),
                    _ => Err(failed("Range", "Consolidate")),
                }
            };
            asked.borrow_mut().clear();
            let sources = sources.iter().map(area).collect::<Result<Vec<_>, _>>()?;
            model.guard_edit(session, range.sheet(), crate::ProtectedEdit::Cells(range.areas()))?;
            session.prepare_consolidate(to, &crate::Consolidation { function, sources, top_labels, left_labels })
                .map_err(|why| AutoError::excel(1004, why))
        })?;
        let held = (optional_number(call.arg(1), -4157)? as i32, asked.into_inner(), [top_labels, left_labels, false]);
        if let AutoValue::Object(ObjectRef { key: ObjectKey::Worksheet { sheet, .. }, .. }) = self.invoke_named(target, "Worksheet", InvokeKind::Get, &[])? {
            self.with_book_state(|state| state.consolidated.insert(sheet, held));
        }
        Ok(AutoValue::Bool(true))
    }

    fn clear(&self, target: &ObjectRef, call: &Call<'_>, what: ClearWhat) -> Reply {
        no_args(call)?;
        self.edit_range(target, call, |model, session, range| {
            let edit = match what {
                // The open cells of a protected sheet lose their formats too, and are locked then (Excel 16.0.20729).
                ClearWhat::Formats if !session.host().protection_refuses_for(range.sheet(), crate::Editor::Program, crate::ProtectedEdit::Cells(range.areas())).unwrap_or(true) => {
                    crate::ProtectedEdit::Cells(range.areas())
                }
                ClearWhat::Formats => crate::ProtectedEdit::Format,
                _ => crate::ProtectedEdit::Cells(range.areas()),
            };
            // Notes stay without an error, and links with another one than contents and formats (Excel 16.0.20729).
            match what {
                ClearWhat::Notes => {
                    // `ClearNotes` minds locked cells too (mvf1), `ClearComments` doesn't.
                    model.guard_edit(session, range.sheet(), edit)?;
                    let Some(open) = open_notes(session.host(), range) else { return Ok(Vec::new()) };
                    return crate::prepare_clear(session.host(), &open, what).map_err(|why| {
                        AutoError::not_modelled(format!("{}: {why}", call.label()), RANGES)
                    });
                }
                ClearWhat::Links => model.guard_edit_as(session, range.sheet(), crate::ProtectedEdit::Links, || {
                    AutoError::excel(1004, "Application-defined or object-defined error")
                })?,
                _ => model.guard_edit(session, range.sheet(), edit)?,
            }
            crate::prepare_clear(session.host(), range, what)
                .map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), RANGES))
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// `Range.Replace(What, Replacement, LookAt, SearchOrder, MatchCase, MatchByte, SearchFormat, ReplaceFormat)`. It
    /// shares LookAt, SearchOrder and MatchCase with Find, as the dialog does.
    fn range_replace(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 9 || call.args.len() < 2 {
            return Err(geometry::bad_count());
        }
        if optional_bool(call.arg(5), false)? {
            return Err(AutoError::not_modelled("Range.Replace MatchByte", RANGES));
        }
        let (with_format, put_format) = (optional_bool(call.arg(6), false)?, optional_bool(call.arg(7), false)?);
        let text = Self::entry_of(call.arg(0))?;
        let replacement = Self::entry_of(call.arg(1))?;
        let mut settings = self.runtime().find_settings();
        settings.whole = match optional_number(call.arg(2), if settings.whole { 1 } else { 2 })? {
            1 => true,
            2 => false,
            _ => return Err(failed("Range", "Replace")),
        };
        settings.by_columns = match optional_number(call.arg(3), if settings.by_columns { 2 } else { 1 })? {
            1 => false,
            2 => true,
            _ => return Err(failed("Range", "Replace")),
        };
        settings.match_case = optional_bool(call.arg(4), false)?;
        settings.what = Some(text.clone());
        // On a protected sheet it replaces nothing and says True, in open cells and with UserInterfaceOnly too (Excel
        // 16.0.20729).
        let mut held = false;
        self.with_range(target, |access, _, range, _| {
            held = Self::session_of(access, call)?.host().sheet_contents_protected(range.sheet());
            Ok(AutoValue::Empty)
        })?;
        if held {
            self.runtime().remember_find(settings);
            return Ok(AutoValue::Bool(true));
        }
        let before = self.metadata()?.model.revision();
        // A format to look for or to give: the cells are found first, one after another.
        if with_format || put_format {
            if text.is_empty() && !with_format {
                return Err(AutoError::not_modelled("Range.Replace of cells with a format by a text", RANGES));
            }
            let cells = self.sought_cells(target, &settings, with_format)?;
            let areas: Vec<_> = joined(&cells);
            // Without a text every cell with the format is found, and gets the new text whole (Excel 16.0.20729).
            if text.is_empty() && !replacement.is_empty() && !cells.is_empty() {
                self.edit_range(target, call, |model, session, range| {
                    model.guard_locked(session, range)?;
                    session.prepare_program_entries(&areas, &replacement)
                        .map_err(|why| AutoError::not_modelled(format!("Range.Replace: {why}"), RANGES))
                })?;
            }
            if !text.is_empty() && !cells.is_empty() {
                self.edit_range(target, call, |model, session, range| {
                    model.guard_locked(session, range)?;
                    let options = crate::search::SearchOptions {
                        sheet: range.sheet(),
                        areas: areas.clone(),
                        text: text.clone(),
                        case_sensitive: settings.match_case,
                        whole: settings.whole,
                        wildcards: true,
                        formulas: true,
                        scope: crate::search::SearchScope::Selection,
                    };
                    crate::search::replace_edits(session.host(), &options, &replacement, None, true)
                        .map_err(|why| AutoError::not_modelled(format!("Range.Replace: {why}"), RANGES))
                })?;
            }
            if put_format {
                self.give_sought_format(target, &areas)?;
            }
            self.runtime().remember_find(settings);
            return Ok(AutoValue::Bool(true));
        }
        self.edit_range(target, call, |model, session, range| {
            let host = session.host();
            if text.is_empty() {
                // Excel replaces nothing by something in the empty cells of the used range and the row under it (16.0.20729).
                let Some(used) = host.used_area(range.sheet()).filter(|_| !replacement.is_empty()) else {
                    return Ok(Vec::new());
                };
                let within: Vec<_> = range.areas().iter().filter_map(|area| area.intersection(used)).collect();
                let mut blanks = match within.first() {
                    None => Vec::new(),
                    Some(area) => match Self::special_areas(session, &within, area.first(), SpecialKind::Blanks) {
                        Ok(blanks) => blanks,
                        Err(AutoError::Excel { .. }) => Vec::new(),
                        Err(other) => return Err(other),
                    },
                };
                let under = |column| CellKey::new(used.sheet(), used.last().row() + 1, column).ok();
                if let Some(row) = under(used.first().column()).zip(under(used.last().column())).and_then(|(first, last)| GridArea::new(first, last).ok()) {
                    blanks.extend(range.areas().iter().filter_map(|area| area.intersection(row)));
                }
                return session.prepare_program_entries(&blanks, &replacement)
                    .map_err(|why| AutoError::not_modelled(format!("Range.Replace: {why}"), RANGES));
            }
            let options = crate::search::SearchOptions {
                sheet: range.sheet(),
                areas: range.areas().to_vec(),
                text: text.clone(),
                case_sensitive: settings.match_case,
                whole: settings.whole,
                wildcards: true,
                formulas: true,
                scope: crate::search::SearchScope::Selection,
            };
            crate::search::replace_edits(host, &options, &replacement, None, true)
                .map_err(|why| AutoError::not_modelled(format!("Range.Replace: {why}"), RANGES))
        })?;
        self.runtime().remember_find(settings);
        let nothing_found = self.metadata()?.model.revision() == before;
        self.looks_changed(target, call, nothing_found)
    }

    /// Home > Fill > Down and the others: the first row or column of each area, copied over the rest. An area of one row
    /// takes the row above it.
    fn fill(&self, target: &ObjectRef, call: &Call<'_>, direction: Fill) -> Reply {
        no_args(call)?;
        let down = matches!(direction, Fill::Down | Fill::Up);
        self.mutate_range_with_owner(target, call, RANGES, |session, range| {
            let area = range.areas()[0];
            let sheet = area.sheet();
            let span = |rows: (u32, u32), columns: (u32, u32)| {
                let cell = |row, column| CellKey::new(sheet, row, column).map_err(|_| failed("Range", &call.member.name));
                GridArea::new(cell(rows.0, columns.0)?, cell(rows.1, columns.1)?).map_err(|_| failed("Range", &call.member.name))
            };
            let (rows, columns) = ((area.first().row(), area.last().row()), (area.first().column(), area.last().column()));
            let along = if down { rows } else { columns };
            // The band that is copied, and the bands it is copied to.
            let (from, to) = match direction {
                Fill::Down | Fill::Right if along.0 < along.1 => (along.0, (along.0 + 1, along.1)),
                Fill::Down | Fill::Right => (along.0.saturating_sub(1), along),
                Fill::Up | Fill::Left if along.0 < along.1 => (along.1, (along.0, along.1 - 1)),
                Fill::Up | Fill::Left => (along.1 + 1, along),
            };
            let (from, to) = if down {
                (span((from, from), columns)?, span(to, columns)?)
            } else {
                (span(rows, (from, from))?, span(rows, to)?)
            };
            crate::prepare_fill_handle_choice(session.host(), from, to, down, FillHandleChoice::Copy, &[])
                .map(|plan| SessionCommand::Command(WorkbookCommand::Paste(plan)))
                .map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), RANGES))
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// `Range.AutoFill(Destination, Type)`: Destination holds the source at one end.
    fn range_auto_fill(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        // XlAutoFillType.
        let choice = match optional_number(call.arg(1), 0)? {
            0 => None,
            1 => Some(FillHandleChoice::Copy),
            2 => Some(FillHandleChoice::Series),
            3 => Some(FillHandleChoice::FormatsOnly),
            4 => Some(FillHandleChoice::WithoutFormatting),
            5 => Some(FillHandleChoice::Days),
            6 => Some(FillHandleChoice::Weekdays),
            7 => Some(FillHandleChoice::Months),
            8 => Some(FillHandleChoice::Years),
            9 => Some(FillHandleChoice::LinearTrend),
            10 => Some(FillHandleChoice::GrowthTrend),
            11 => return Err(AutoError::not_modelled("Range.AutoFill Type", RANGES)),
            _ => return Err(failed("Range", "AutoFill")),
        };
        let AutoValue::Object(ObjectRef {
            key: ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. },
            ..
        }) = call.arg(0)
        else {
            return Err(geometry::type_mismatch());
        };
        self.mutate_with_owner(target, call, RANGES, |session, source| {
            let source = source.ok_or_else(geometry::type_mismatch)?;
            let destination = self.resolve(&mut Access::Session(session, false), held)?;
            let wrong = || failed("Range", "AutoFill");
            let ([source], [destination]) = (source.areas(), destination.areas()) else { return Err(wrong()) };
            let (a, b, c, d) = (source.first(), source.last(), destination.first(), destination.last());
            if source.sheet() != destination.sheet() || source == destination {
                return Err(wrong());
            }
            let same_columns = a.column() == c.column() && b.column() == d.column();
            let same_rows = a.row() == c.row() && b.row() == d.row();
            let cell = |row, column| CellKey::new(source.sheet(), row, column).expect("a cell of the destination");
            let (first, last, down) = if same_columns && a.row() == c.row() && b.row() < d.row() {
                (cell(b.row() + 1, a.column()), d, true)
            } else if same_rows && a.column() == c.column() && b.column() < d.column() {
                (cell(a.row(), b.column() + 1), d, false)
            } else if same_columns && b.row() == d.row() && a.row() > c.row() {
                (c, cell(a.row() - 1, b.column()), true)
            } else if same_rows && b.column() == d.column() && a.column() > c.column() {
                (c, cell(b.row(), a.column() - 1), false)
            } else {
                return Err(wrong());
            };
            let extension = GridArea::new(first, last).expect("the part of the destination outside the source");
            self.guard_area(session, extension)?;
            let lists = self.custom_lists();
            let plan = match choice {
                None => crate::prepare_fill_handle(session.host(), *source, extension, down, false, &lists),
                Some(choice) => {
                    crate::prepare_fill_handle_choice(session.host(), *source, extension, down, choice, &lists)
                }
            };
            plan.map(|plan| SessionCommand::Command(WorkbookCommand::Paste(plan)))
                .map_err(|why| AutoError::not_modelled(format!("Range.AutoFill: {why}"), RANGES))
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// `Range.DataSeries(Rowcol, Type, Date, Step, Stop, Trend)`: Home > Fill > Series.
    fn range_data_series(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 6 {
            return Err(geometry::bad_count());
        }
        if optional_bool(call.arg(5), false)? {
            return Err(AutoError::not_modelled("Range.DataSeries Trend", RANGES));
        }
        let number = |value: &AutoValue| match value {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            value => super::report_draw::number(value).map(Some),
        };
        let step = number(call.arg(3))?.unwrap_or(1.0);
        let stop = number(call.arg(4))?;
        // XlDataSeriesType and XlDataSeriesDate.
        let step = match (optional_number(call.arg(1), -4132)?, optional_number(call.arg(2), 1)?) {
            (-4132, _) | (3, 1) => crate::SeriesStep::Linear(step),
            (2, _) => crate::SeriesStep::Growth(step),
            (3, 2) => crate::SeriesStep::Weekdays(step),
            (3, 3) => crate::SeriesStep::Months(step),
            (3, 4) => crate::SeriesStep::Months(step * 12.0),
            (4, _) => return Err(AutoError::not_modelled("Range.DataSeries xlAutoFill", RANGES)),
            _ => return Err(failed("Range", "DataSeries")),
        };
        let direction = optional_number(call.arg(0), 0)?;
        self.edit_range(target, call, |model, session, range| {
            model.guard_locked(session, range)?;
            let area = range.areas()[0];
            // Without Rowcol the longer side is filled.
            let down = match direction {
                2 => true,
                1 => false,
                _ => area.row_count() >= area.column_count(),
            };
            crate::prepare_numeric_series(session.host(), area, down, step, stop).map_err(|why| match why {
                crate::SeriesRefusal::StartingValue => failed("Range", "DataSeries"),
                why => AutoError::not_modelled(format!("Range.DataSeries: {why:?}"), RANGES),
            })
        })?;
        Ok(AutoValue::Bool(true))
    }

    fn range_insert_indent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let amount = geometry::integer(call.arg(0))?;
        let step = i16::try_from(amount).map_err(|_| failed("Range", "InsertIndent"))?;
        self.mutate_format_areas(target, call, RANGES, |_, range| {
            Ok(SessionCommand::Command(WorkbookCommand::FormatCells {
                areas: range.areas().to_vec(),
                patch: crate::FormatPatch { indent_step: Some(step), ..Default::default() },
            }))
        })
    }

    /// The rows or columns an outline member is about: whole rows, else whole columns.
    fn outline_bands(target: &ObjectRef, area: GridArea, member: &str) -> Result<(Axis, u32, u32), AutoError> {
        let axis = match target.key {
            ObjectKey::RangeView { axis: RangeAxis::Rows, .. } => Axis::Rows,
            ObjectKey::RangeView { axis: RangeAxis::Columns, .. } => Axis::Columns,
            _ if area.column_count() == calc_value::MAX_COLUMNS => Axis::Rows,
            _ if area.row_count() == calc_value::MAX_ROWS => Axis::Columns,
            // Excel 16.0.20625 groups the columns of B2:C4.
            _ if matches!(member, "Group" | "Ungroup") => Axis::Columns,
            _ => return Err(failed("Range", member)),
        };
        Ok(match axis {
            Axis::Rows => (axis, area.first().row(), area.last().row()),
            Axis::Columns => (axis, area.first().column(), area.last().column()),
        })
    }

    fn outline(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        change: impl Fn(&HostSession, GridArea) -> Result<(SheetId, Axis, OutlineChange), AutoError>,
    ) -> Reply {
        // Levels are put on a protected sheet too, and AllowFormattingRows lets rows close (Excel 16.0.20729).
        let guard = |session: &HostSession, area: GridArea| match call.member.name.as_str() {
            "OutlineLevel" => Ok(()),
            "ShowDetail" => {
                let rows = !matches!(Self::outline_bands(target, area, "ShowDetail"), Ok((Axis::Columns, ..)));
                self.guard_dimension(session, area.sheet(), rows, "ShowDetail")
            }
            _ => self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Sheet, super::protection::protected_command),
        };
        self.mutate_range_guarded(target, call, RANGES, guard, |session, range| {
            let (sheet, axis, change) = change(session, range.areas()[0])?;
            Ok(SessionCommand::Command(WorkbookCommand::Outline {
                sheet,
                rows: axis == Axis::Rows,
                revision: session.host().revision().get(),
                change,
            }))
        })
    }

    fn group(&self, target: &ObjectRef, call: &Call<'_>, group: bool) -> Reply {
        let member = if group { "Group" } else { "Ungroup" };
        if let Some(done) = self.group_pivot_items(target, call, group)? {
            return Ok(done);
        }
        if call.args.iter().any(|value| !value.is_missing()) {
            return Err(AutoError::not_modelled("Range.Group with arguments outside a PivotTable", "dc-xki2a"));
        }
        self.outline(target, call, |_, area| {
            let (axis, first, last) = Self::outline_bands(target, area, member)?;
            let change = if group { OutlineChange::Group { first, last } } else { OutlineChange::Ungroup { first, last } };
            Ok((area.sheet(), axis, change))
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// 1 for a row or column in no group, 2 to 8 inside groups; Null where the bands differ.
    fn outline_level(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_range(target, |_, meta, range, _| {
            let area = range.areas()[0];
            let (axis, first, last) = Self::outline_bands(target, area, "OutlineLevel")
                .map_err(|_| super::range_facts::cannot_get("Range", "OutlineLevel"))?;
            let layouts = meta.model.definitions().axis_layouts();
            let level = layouts.get(area.sheet(), axis, first).outline_level();
            let same = (first..=last).all(|index| layouts.get(area.sheet(), axis, index).outline_level() == level);
            Ok(if same { AutoValue::I4(i32::from(level) + 1) } else { AutoValue::Null })
        })
    }

    fn put_outline_level(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let level = geometry::integer(call.arg(0))?;
        let refused = || AutoError::excel(1004, "Unable to set the OutlineLevel property of the Range class");
        if !(1..=8).contains(&level) {
            return Err(refused());
        }
        // One group in or out at a time, until every row has the level.
        for _ in 0..8 {
            let mut runs: Vec<(bool, u32, u32, Axis, SheetId)> = Vec::new();
            self.with_range(target, |_, meta, range, _| {
                runs.clear();
                for area in range.areas() {
                    let (axis, first, last) = Self::outline_bands(target, *area, "OutlineLevel").map_err(|_| refused())?;
                    let layouts = meta.model.definitions().axis_layouts();
                    for index in first..=last {
                        let held = i64::from(layouts.get(area.sheet(), axis, index).outline_level()) + 1;
                        let deeper = match held.cmp(&level) {
                            std::cmp::Ordering::Less => true,
                            std::cmp::Ordering::Greater => false,
                            std::cmp::Ordering::Equal => continue,
                        };
                        match runs.last_mut() {
                            Some(run) if run.0 == deeper && run.2 + 1 == index && run.3 == axis => run.2 = index,
                            _ => runs.push((deeper, index, index, axis, area.sheet())),
                        }
                    }
                }
                Ok(AutoValue::Empty)
            })?;
            if runs.is_empty() {
                break;
            }
            for (deeper, first, last, axis, sheet) in runs {
                self.outline(target, call, |_, _| {
                    let change = if deeper { OutlineChange::Group { first, last } } else { OutlineChange::Ungroup { first, last } };
                    Ok((sheet, axis, change))
                })?;
            }
        }
        Ok(AutoValue::Empty)
    }

    /// `Range.ClearOutline` takes every group off the sheet's rows and columns.
    fn clear_outline(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        for axis in [Axis::Rows, Axis::Columns] {
            self.outline(target, call, |_, area| Ok((area.sheet(), axis, OutlineChange::Clear)))?;
        }
        Ok(AutoValue::Bool(true))
    }

    fn auto_outline(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        for axis in [Axis::Rows, Axis::Columns] {
            self.outline(target, call, |session, area| {
                let area = if area.cell_count() == 1 {
                    session.host().used_area(area.sheet()).ok_or_else(|| failed("Range", "AutoOutline"))?
                } else {
                    area
                };
                Ok((area.sheet(), axis, OutlineChange::Auto(area)))
            })?;
        }
        self.with_range(target, |_, meta, range, _| {
            let layouts = meta.model.definitions().axis_layouts();
            let sheet = range.sheet();
            if [Axis::Rows, Axis::Columns].into_iter().all(|axis| layouts.outline_groups(sheet, axis).is_empty()) {
                return Err(AutoError::excel(1004, "Cannot create an outline."));
            }
            Ok(AutoValue::Bool(true))
        })
    }

    /// The one whole row or column of `Range.ShowDetail`, and whether the group is closed that it sums up, else the
    /// innermost one it is in. A cell and several rows have none (Excel 16.0.20729).
    fn detail_band(layouts: &calc_doc_model::AxisLayouts, target: &ObjectRef, area: GridArea) -> Option<(Axis, u32, Option<bool>)> {
        let (axis, first, last) = Self::outline_bands(target, area, "ShowDetail").ok()?;
        let whole = match axis {
            Axis::Rows => area.column_count() == calc_value::MAX_COLUMNS,
            Axis::Columns => area.row_count() == calc_value::MAX_ROWS,
        };
        let group = layouts.outline_groups(area.sheet(), axis).into_iter()
            .filter(|group| group.summary == first || (group.first..=group.last).contains(&first))
            .min_by_key(|group| group.last - group.first);
        (whole && first == last).then_some((axis, first, group.map(|group| group.collapsed)))
    }

    /// Whether the detail that a row or column is about stands open; True for one in no group.
    pub(super) fn range_show_detail(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_range(target, |_, meta, range, _| {
            let (_, _, closed) = Self::detail_band(meta.model.definitions().axis_layouts(), target, range.areas()[0])
                .ok_or_else(|| super::range_facts::cannot_get("Range", "ShowDetail"))?;
            Ok(AutoValue::Bool(closed != Some(true)))
        })
    }

    pub(super) fn put_range_show_detail(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let show = geometry::boolean(call.arg(0))?;
        self.outline(target, call, |session, area| {
            let layouts = session.host().model().definitions().axis_layouts();
            let Some((axis, at, Some(_))) = Self::detail_band(layouts, target, area) else {
                return Err(AutoError::excel(1004, "Unable to set the ShowDetail property of the Range class"));
            };
            Ok((area.sheet(), axis, OutlineChange::Detail { first: at, last: at, level: None, show }))
        })
    }

    /// `Range.Dirty`: the range's formulas are calculated again. In automatic mode that is at once, else with the next
    /// calculation. Jinx and PyXLL do it for the functions that a workbook wants called again when it opens.
    fn range_dirty(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let mut waits = None;
        self.with_range(target, |access, _, range, _| {
            let manual = Self::session_of(access, call)?.host().calc_mode() == crate::CalcMode::Manual;
            waits = manual.then(|| range.areas().to_vec());
            Ok(AutoValue::Empty)
        })?;
        let Some(areas) = waits else { return self.calculate_range(target, call) };
        self.with_write(|session| {
            let model = std::sync::Arc::clone(session.host.model());
            session.host.engine.mark_areas_pending(&model, &areas);
            Ok(AutoValue::Empty)
        })
    }

    fn standard_size(&self, target: &ObjectRef, call: &Call<'_>, axis: Axis) -> Reply {
        if !geometry::boolean(call.arg(0))? {
            return Ok(AutoValue::Empty);
        }
        let rows = axis == Axis::Rows;
        let property = call.member.name.clone();
        self.edit_range(target, call, |model, session, range| {
            let sheet = range.sheet();
            model.guard_dimension(session, sheet, rows, &property)?;
            let layouts = session.host().model().definitions().axis_layouts();
            let mut edits = Vec::new();
            for area in range.areas() {
                let (first, last) = if rows {
                    (area.first().row(), area.last().row())
                } else {
                    (area.first().column(), area.last().column())
                };
                for (index, format) in layouts.bands(sheet, axis).filter(|(index, _)| (first..=last).contains(index)) {
                    if format.size().is_some() {
                        let edit = format.with_size(None, false)
                            .and_then(|format| calc_doc_model::AxisFormatEdit::new(sheet, axis, index, format));
                        edits.push(CellEdit::AxisFormat(edit.ok_or_else(geometry::type_mismatch)?));
                    }
                }
            }
            Ok(edits)
        })
    }

    /// `Range.CreateNames(Top, Left, Bottom, Right)`: Formulas > Create from Selection.
    fn create_names(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let mut sides = [false; 4];
        for (index, side) in sides.iter_mut().enumerate() {
            *side = optional_bool(call.arg(index), false)?;
        }
        let [top, left, bottom, right] = sides;
        if sides == [false; 4] {
            return Err(AutoError::not_modelled("Range.CreateNames without a side", RANGES));
        }
        let mut names: Vec<(String, GridArea)> = Vec::new();
        let sheet = self.with_range(target, |access, meta, range, _| {
            names.clear();
            let host = Self::session_of(access, call)?.host();
            let area = range.areas()[0];
            let sheet = area.sheet();
            let rows = (area.first().row() + u32::from(top), area.last().row() - u32::from(bottom));
            let columns = (area.first().column() + u32::from(left), area.last().column() - u32::from(right));
            let label = |row, column| -> Option<String> {
                let at = CellKey::new(sheet, row, column).ok()?;
                let page = crate::project(host, &ProjectionRequest { cells: vec![at] }).ok()?;
                let text = Self::text_in_width(host, page.cells().first()?, at, None).ok()?;
                let name: String = text.trim().chars().map(|c| if c.is_alphanumeric() || "._\\".contains(c) { c } else { '_' }).collect();
                let name = if name.starts_with(|c: char| c.is_numeric() || c == '.') { format!("_{name}") } else { name };
                (!text.trim().is_empty()).then_some(name)
            };
            let body = |rows: (u32, u32), columns: (u32, u32)| {
                GridArea::new(CellKey::new(sheet, rows.0, columns.0).ok()?, CellKey::new(sheet, rows.1, columns.1).ok()?).ok()
            };
            for (used, row) in [(top, area.first().row()), (bottom, area.last().row())] {
                for column in (columns.0..=columns.1).filter(|_| used) {
                    names.extend(label(row, column).zip(body(rows, (column, column))));
                }
            }
            for (used, column) in [(left, area.first().column()), (right, area.last().column())] {
                for row in (rows.0..=rows.1).filter(|_| used) {
                    names.extend(label(row, column).zip(body((row, row), columns)));
                }
            }
            Ok(AutoValue::text(&sheet_name(meta, sheet)?))
        })?.as_text().unwrap_or_default();
        let book = object("Names", ObjectKey::Names(self.metadata()?.workbook));
        for (name, area) in names {
            self.define_name(&book, call, &name, &format!("={}", super::application::qualified_address(&sheet, &[area])))?;
        }
        Ok(AutoValue::Bool(true))
    }
}
