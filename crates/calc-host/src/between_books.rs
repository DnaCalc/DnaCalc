//! Formulas on their way from one open workbook to another (dc-mlgfi): what they read there is named with its workbook
//! (`[Book3]Data!A1`), from which the workbook they go to makes its links (`linked_books.rs`), and the names they use come
//! along. Every rule here is from Excel 16.0.20729, 26 December 2026.
use crate::linked_books::{full_path, split};
use crate::automation::HostRuntime;
use crate::runtime::exec::OpenBook;
use crate::{CellEdit, CopyRefusal, CopySnapshot, HostState, SkinIntent};
use calc_doc_model::{ExternalBook, FormulaText, ModelRoot, NameScope};
use calc_fml::reference::{ExternalBookRef, StructuralEdit, WrittenQualifier};
use calc_value::{CellKey, GridArea, SheetId, workbook_names_equal};
use std::cell::RefCell;
use std::rc::Rc;

/// The full name of the workbook that `book` is a link to, in the workbook `own`.
fn linked_name(book: &ExternalBook, own: &str) -> Option<String> {
    let target = book.target.as_deref().or(book.absolute_target.as_deref())?;
    Some(full_path(target, own).unwrap_or_else(|| target.to_owned()))
}

/// The worksheet `sheet` of the workbook at `full` as `model`, the workbook at `own`, knows it from a link.
fn linked_sheet(model: &ModelRoot, own: &str, full: &str, sheet: &str) -> Option<SheetId> {
    let books = model.definitions().external_books();
    let mut books = books.filter(|(_, book)| linked_name(book, own).is_some_and(|name| workbook_names_equal(&name, full)));
    books.find_map(|(_, book)| book.sheets.iter().find(|held| workbook_names_equal(&held.name, sheet))?.id)
}

/// The identity of a worksheet that no formula of the workbook reads. A workbook gives its own from the other end.
fn unread_sheet() -> SheetId {
    SheetId::from_parts(u32::MAX - 1, 0)
}

fn sheet_name(model: &ModelRoot, sheet: SheetId) -> String {
    model.sheet_by_id(sheet).map(|sheet| sheet.name().text().to_string_lossy()).unwrap_or_default()
}

/// `written` with the open workbook at `full`, or with a closed one and its folder.
fn with_book(written: &WrittenQualifier, full: &str, closed: bool) -> String {
    let (folder, file) = split(full);
    let folder = if closed { folder } else { "" };
    let sheets = written.last.as_ref().map_or_else(|| written.sheet.clone(), |last| format!("{}:{last}", written.sheet));
    let plain = calc_fml::reference::format_sheet_qualifier(&written.sheet) == written.sheet;
    if plain && written.last.is_none() && folder.is_empty() && file.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_')) {
        return format!("[{file}]{sheets}");
    }
    format!("'{}'", format!("{folder}[{file}]{sheets}").replace('\'', "''"))
}

/// The cells `area` of the worksheet `source_name` go to `target` on the worksheet `target_name`.
fn moving(area: GridArea, source_name: String, target: CellKey, target_name: String) -> StructuralEdit {
    StructuralEdit::MoveCells { area, to: target, source_name, target_name }
}

/// Formulas on their way to the workbook `to`, and the names that go with them.
pub(crate) struct Between<'a> {
    to: &'a HostState,
    /// The worksheet of `to` that the cells go to.
    sheet: SheetId,
    source: &'a ModelRoot,
    source_name: &'a str,
    from: SheetId,
    /// The cut that takes the cells there, in the terms of `source`.
    moving: Option<StructuralEdit>,
    names: RefCell<Vec<(String, NameScope, String)>>,
    /// The names that are being brought, so that two that read each other end.
    bringing: RefCell<Vec<(NameScope, String)>>,
    /// The name of the worksheet that a whole copied one becomes: what reads the copied one reads this.
    whole: Option<String>,
    /// The names that the copied worksheet has for itself there, because the workbook means something else by them.
    localised: RefCell<Vec<String>>,
    /// The other worksheets of `source` that are copied at the same time: what reads them reads their copies in the end.
    together: Vec<String>,
    /// The tables of the copied worksheet, each with the name of its copy.
    tables: Vec<(String, String)>,
}

impl<'a> Between<'a> {
    pub(crate) fn new(to: &'a HostState, sheet: SheetId, source: &'a ModelRoot, source_name: &'a str, from: SheetId) -> Self {
        Self { to, sheet, source, source_name, from, moving: None, names: RefCell::default(), bringing: RefCell::default(), whole: None, localised: RefCell::default(), together: Vec::new(), tables: Vec::new() }
    }

    pub(crate) fn tables(mut self, renamed: &[(String, String)]) -> Self {
        self.tables = renamed.to_vec();
        self
    }

    /// Whether the formula of a name of the source reads one of its worksheets `sheets`.
    fn reads(&self, formula: &str, sheets: &[String]) -> bool {
        let found = std::cell::Cell::new(false);
        let _ = calc_engine::name_for_workbook(self.source, formula, NameScope::Workbook, None, &|written| {
            let own = written.book.is_none() && written.last.is_none();
            found.set(found.get() || own && sheets.iter().any(|sheet| workbook_names_equal(&written.sheet, sheet)));
            written.written(None)
        });
        found.get()
    }

    /// The whole worksheet is copied, and is called `name` there, and the worksheets `together` are copied with it. Its own
    /// names and tables go with it, not with a formula.
    pub(crate) fn whole_sheet(mut self, name: &str, together: &[SheetId]) -> Self {
        self.whole = Some(name.to_owned());
        self.together = together.iter().filter(|sheet| **sheet != self.from).map(|sheet| sheet_name(self.source, *sheet)).collect();
        let own = [sheet_name(self.source, self.from)];
        let tables: Vec<_> = self.source.definitions().tables().iter().filter(|table| table.sheet == self.from).collect();
        // Through a table of the sheet as well: `=Prices[[#Data],[Amount]]` (Excel 16.0.20729, 1 January 2027).
        let reads = |formula: &str| {
            self.reads(formula, &own)
                || !tables.is_empty() && words(formula).iter().any(|word| tables.iter().any(|table| workbook_names_equal(&table.display_name, word)))
        };
        for name in self.source.definitions().names() {
            if name.scope == NameScope::Workbook && !name.function && !name.vb_procedure && !name.xlm && reads(&name.formula) {
                self.bring_names(&name.name);
            }
        }
        self
    }

    /// Whether the target means by its name of this formula what the source's means. The names that it reads count too.
    fn same_meaning(&self, held: &str, formula: &str) -> bool {
        let full = |model: &ModelRoot, own: &str, text: &str| {
            let qualify = |written: &WrittenQualifier| {
                let book = match &written.book {
                    None => own.to_owned(),
                    Some(ExternalBookRef::Number(number)) => model.definitions().external_book(*number).and_then(|book| linked_name(book, own)).unwrap_or_default(),
                    Some(ExternalBookRef::File(name)) => model.definitions().external_book_named(name)
                        .and_then(|number| model.definitions().external_book(number)).and_then(|book| linked_name(book, own)).unwrap_or_else(|| name.clone()),
                };
                with_book(written, split(&book).1, false)
            };
            let text = text.strip_prefix('=').unwrap_or(text);
            folded(&calc_engine::name_for_workbook(model, text, NameScope::Workbook, None, &qualify).unwrap_or_else(|| text.to_owned()))
        };
        let localised = self.localised.borrow();
        full(self.to.model(), &self.to.full_name(), held) == full(self.to.model(), &self.to.full_name(), formula)
            && !words(formula).iter().any(|word| localised.iter().any(|own| workbook_names_equal(own, word)))
    }

    /// The text of a rule, a chart's series or a name of the copied worksheet, with or without `=`. The names it uses come
    /// along.
    pub(crate) fn text(&self, text: &str) -> Option<String> {
        self.bring_names(text);
        let (sign, body) = text.strip_prefix('=').map_or(("", text), |body| ("=", body));
        let cells = self.without_tables(body, None);
        let now = cells.as_deref().unwrap_or(body);
        calc_engine::name_for_workbook(self.source, now, NameScope::Sheet(self.from), None, &|written| self.qualified(written, true))
            .or(cells)
            .map(|text| format!("{sign}{text}"))
    }

    /// The cells of `area` are cut and go to `target`. A formula that reads another moved cell reads it where it went.
    pub(crate) fn cut(mut self, area: GridArea, target: CellKey) -> Self {
        let name = sheet_name(self.to.model(), target.sheet());
        let there = linked_sheet(self.source, self.source_name, &self.to.full_name(), &name).unwrap_or_else(unread_sheet);
        self.moving = CellKey::new(there, target.row(), target.column()).ok()
            .map(|to| moving(area, format!("[{}]{}", split(self.source_name).1, sheet_name(self.source, area.sheet())), to, name));
        self
    }

    /// A qualifier of the source's formula as the target writes it. With `local` the copied worksheet's name becomes the
    /// target's worksheet, as in a name of that worksheet that goes along.
    fn qualified(&self, written: &WrittenQualifier, local: bool) -> String {
        let definitions = self.source.definitions();
        let number = match &written.book {
            None if (local || self.whole.is_some()) && written.last.is_none() && workbook_names_equal(&written.sheet, &sheet_name(self.source, self.from)) => {
                return WrittenQualifier { sheet: self.whole.clone().unwrap_or_else(|| sheet_name(self.to.model(), self.sheet)), ..written.clone() }.written(None);
            }
            None => return with_book(written, self.source_name, false),
            Some(ExternalBookRef::Number(number)) => Some(*number),
            Some(ExternalBookRef::File(name)) => definitions.external_book_named(name),
        };
        let as_it_was = || written.written(match &written.book {
            Some(ExternalBookRef::File(name)) => Some(name.clone()),
            _ => number.map(|number| number.to_string()),
        }.as_deref());
        let Some(book) = number.and_then(|number| definitions.external_book(number)) else { return as_it_was() };
        let Some(full) = linked_name(book, self.source_name) else { return as_it_was() };
        if workbook_names_equal(&full, &self.to.full_name()) {
            return if written.sheet.is_empty() { String::new() } else { written.written(None) };
        }
        with_book(written, &full, book.folder.is_some())
    }

    /// The formula of the source's cell `at` as the target's worksheet holds it. The names it uses come along.
    pub(crate) fn formula(&self, formula: &FormulaText, at: CellKey) -> FormulaText {
        let text = formula.text().to_string_lossy();
        self.bring_names(&text);
        let formula = self.without_tables(&text, Some(at))
            .and_then(|text| formula.rewritten(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())).ok())
            .unwrap_or_else(|| formula.clone());
        calc_engine::formula_for_workbook(self.source, &formula, at, self.moving.as_ref(), &|written| self.qualified(written, false))
            .unwrap_or(formula)
    }

    /// References to a table of the source as the cells they stand for. Excel keeps the table's name, which our formulas
    /// can't read in another workbook yet.
    fn without_tables(&self, text: &str, at: Option<CellKey>) -> Option<String> {
        let mut next: Option<String> = None;
        for table in self.source.definitions().tables().iter().filter(|table| self.whole.is_none() || table.sheet != self.from) {
            let now = next.as_deref().unwrap_or(text);
            let folded = calc_value::fold_workbook_name(now);
            if !now.contains('[') && !folded.contains(&calc_value::fold_workbook_name(&table.display_name)) {
                continue;
            }
            let sheet = format!("{}!", calc_fml::reference::format_sheet_qualifier(&sheet_name(self.source, table.sheet)));
            if let Ok(Some(text)) = calc_fml::reference::table_as_range(now, &table_info(table), at, &sheet) {
                next = Some(text);
            }
        }
        next
    }

    /// Gives the target the names of the source that `text` uses and the target doesn't have.
    fn bring_names(&self, text: &str) {
        let (table, own) = (self.source.definitions().name_table(), self.to.model().definitions().name_table());
        let sheet = NameScope::Sheet(self.sheet);
        for word in words(text) {
            let Some(name) = table.lookup(NameScope::Sheet(self.from), &word).or_else(|| table.lookup(NameScope::Workbook, &word)) else {
                continue;
            };
            let name = name.definition();
            let key = (name.scope, calc_value::fold_defined_name(&name.name));
            let held = own.lookup(sheet, &word).or_else(|| own.lookup(NameScope::Workbook, &word));
            if held.is_some() && self.whole.is_none() || self.bringing.borrow().contains(&key) {
                continue;
            }
            self.bringing.borrow_mut().push(key);
            self.bring_names(&name.formula);
            let of_sheet = matches!(name.scope, NameScope::Sheet(_));
            if of_sheet && self.whole.is_some() {
                continue;
            }
            let formula = name.formula.strip_prefix('=').unwrap_or(&name.formula);
            let formula = self.without_tables(formula, None).unwrap_or_else(|| formula.to_owned());
            let qualify = |written: &WrittenQualifier| self.qualified(written, of_sheet && self.moving.is_none());
            let formula = calc_engine::name_for_workbook(self.source, &formula, name.scope, self.moving.as_ref(), &qualify).unwrap_or(formula);
            let formula = crate::sheet_copy::of_copied_tables(&formula, &self.tables).unwrap_or(formula);
            let scope = match held {
                // With several worksheets at once the workbook's own name stays the one that they read, whatever it means
                // (Excel 16.0.20729, 1 January 2027).
                Some(held) if !self.together.is_empty() || self.same_meaning(&held.definition().formula, &formula) => continue,
                // The worksheet has it for itself.
                Some(_) => {
                    self.localised.borrow_mut().push(name.name.clone());
                    sheet
                }
                None if of_sheet => sheet,
                None => NameScope::Workbook,
            };
            self.names.borrow_mut().push((name.name.clone(), scope, formula));
        }
    }

    /// The names that the formulas need.
    pub(crate) fn names(self) -> Vec<CellEdit> {
        let names = self.names.into_inner().into_iter();
        names.map(|(name, scope, formula)| CellEdit::SetName { name, scope, formula: Some(formula) }).collect()
    }
}

/// What reads the cut cells in the workbook `host` they come to reads them there, and what read the cells under them
/// reads nothing.
pub(crate) fn cut_arrives(host: &HostState, source: &ModelRoot, source_name: &str, area: GridArea, to: GridArea, edits: &mut Vec<CellEdit>) -> Result<(), CopyRefusal> {
    let name = sheet_name(source, area.sheet());
    let sheet = linked_sheet(host.model(), &host.full_name(), source_name, &name).unwrap_or_else(unread_sheet);
    let from = on_sheet(area, sheet)?;
    let edit = moving(from, format!("[{}]{name}", split(source_name).1), to.first(), sheet_name(host.model(), to.sheet()));
    crate::copy::move_outside_references(host, from, to, &edit, host.model().definitions(), edits).map_err(CopyRefusal::Chart)
}

/// What a cut leaves in the workbook `host` of the cut cells: they are empty, and what read them reads them in the
/// workbook `target` at `full`, from the cell `to` on.
pub(crate) fn cut_leaves(host: &HostState, area: GridArea, target: &ModelRoot, full: &str, to: CellKey) -> Result<Vec<CellEdit>, String> {
    let name = sheet_name(target, to.sheet());
    let sheet = linked_sheet(host.model(), &host.full_name(), full, &name).unwrap_or_else(unread_sheet);
    let to = on_sheet(crate::copy_metadata::map_area(area, area, to, false), sheet).map_err(|why| why.to_string())?;
    let edit = moving(area, sheet_name(host.model(), area.sheet()), to.first(), format!("[{}]{name}", split(full).1));
    let reference = calc_value::ReferenceLike::from_areas(vec![area]).map_err(|_| "The cut cells are not a range")?;
    let mut edits = crate::prepare_clear(host, &reference, crate::ClearWhat::All)?;
    let after = tables_leave(host, area, &edit, &mut edits)?;
    crate::copy::move_outside_references(host, area, to, &edit, host.model().definitions(), &mut edits)?;
    edits.extend(after);
    Ok(edits)
}

/// Whether one of the formulas `texts` of a validation or a conditional format names a worksheet that is not among `sheets`,
/// which go to another workbook together. Excel leaves such a rule behind, whether they are copied or moved and also where
/// it lost its cells before (16.0.20729, 28 December 2026 and 1 January 2027).
pub(crate) fn rule_stays_behind<'t>(model: &ModelRoot, sheets: &[SheetId], mut texts: impl Iterator<Item = &'t String>) -> bool {
    let found = std::cell::Cell::new(false);
    let qualify = |written: &WrittenQualifier| {
        let goes = written.book.is_none() && written.last.is_none()
            && sheets.iter().any(|sheet| workbook_names_equal(&written.sheet, &sheet_name(model, *sheet)));
        found.set(found.get() || !goes);
        written.written(None)
    };
    texts.any(|text| {
        let text = text.strip_prefix('=').unwrap_or(text);
        let _ = calc_engine::name_for_workbook(model, text, NameScope::Workbook, None, &qualify);
        found.get()
    })
}

/// The worksheets `gone` are in the workbook at `full` now, each under the name given with it: what reads them reads them
/// there. Only a validation or a conditional format loses the cells: `=Limits!$D$5` becomes `=[Book3]Limits!#REF!` (Excel
/// 16.0.20729, 1 January 2027).
pub(crate) fn sheets_leave(host: &HostState, gone: &[(SheetId, &str)], full: &str) -> Vec<CellEdit> {
    let model = host.model();
    let qualify = |written: &WrittenQualifier| match &written.book {
        Some(ExternalBookRef::Number(number)) => written.written(Some(&number.to_string())),
        Some(ExternalBookRef::File(name)) => written.written(Some(name)),
        None => {
            let to = gone.iter().find(|(own, _)| written.last.is_none() && workbook_names_equal(&written.sheet, &sheet_name(model, *own)));
            to.map_or_else(|| written.written(None), |(_, name)| with_book(&WrittenQualifier { sheet: (*name).to_owned(), ..written.clone() }, full, false))
        }
    };
    let tables: Vec<_> = model.definitions().tables().iter().filter_map(|table| {
        let (_, name) = gone.iter().find(|(own, _)| *own == table.sheet)?;
        let there = WrittenQualifier { sheet: (*name).to_owned(), last: None, book: None };
        Some((table, format!("{}!", with_book(&there, full, false))))
    }).collect();
    let stays = |sheet: SheetId| !gone.iter().any(|(own, _)| *own == sheet);
    let mut edits = rewritten(host, &stays, &tables, &qualify);
    let sheets: Vec<_> = model.sheets().iter().map(|sheet| sheet.id()).filter(|sheet| stays(*sheet)).collect();
    let without = |text: &str| {
        gone.iter().flat_map(|(sheet, _)| [(calc_fml::reference::EditAxis::Rows, calc_value::MAX_ROWS), (calc_fml::reference::EditAxis::Columns, calc_value::MAX_COLUMNS)].map(|(axis, count)| {
            StructuralEdit::Delete { sheet: *sheet, axis, first: 1, count }
        })).fold(None, |now: Option<String>, edit| {
            calc_engine::move_name(model, now.as_deref().unwrap_or(text), NameScope::Workbook, &edit).or(now)
        })
    };
    edits.extend(rules_rewritten(host, &sheets, &without, &qualify));
    edits
}

/// Whatever names the links `gone` names the link `kept` instead: formulas, names, rules, series, text boxes and controls.
pub(crate) fn links_join(host: &HostState, gone: &[u32], kept: u32) -> Vec<CellEdit> {
    let qualify = |written: &WrittenQualifier| match &written.book {
        None => written.written(None),
        Some(ExternalBookRef::Number(number)) => written.written(Some(&if gone.contains(number) { kept } else { *number }.to_string())),
        Some(ExternalBookRef::File(name)) => written.written(Some(name)),
    };
    let mut edits = rewritten(host, &|_| true, &[], &qualify);
    let model = host.model();
    let sheets: Vec<_> = model.sheets().iter().map(|sheet| sheet.id()).collect();
    edits.extend(rules_rewritten(host, &sheets, &|_| None, &qualify));
    for sheet in sheets {
        let mut controls = model.definitions().controls(sheet).to_vec();
        for reference in controls.iter_mut().flat_map(|control| [&mut control.link, &mut control.range]).flatten() {
            if let Some(next) = calc_engine::name_for_workbook(model, reference, NameScope::Workbook, None, &|written| qualify(written)) {
                *reference = next;
            }
        }
        if controls != model.definitions().controls(sheet) {
            edits.push(CellEdit::Controls { sheet, controls });
        }
    }
    edits
}

/// The worksheets of the workbook at `full` that `came` lists are here now, each under the name given with it: what the
/// worksheets `readers` read of them there they read here: their formulas, rules, text boxes and table columns.
pub(crate) fn sheets_came(host: &HostState, came: &[(String, String)], full: &str, readers: &dyn Fn(SheetId) -> bool) -> Vec<CellEdit> {
    let definitions = host.model().definitions();
    let own = host.full_name();
    let qualify = |written: &WrittenQualifier| {
        let number = match &written.book {
            None => return written.written(None),
            Some(ExternalBookRef::Number(number)) => Some(*number),
            Some(ExternalBookRef::File(name)) => definitions.external_book_named(name),
        };
        let there = match (number, &written.book) {
            // Only formulas and names make a link: a workbook that a rule or a text box alone reads has just its file's name.
            (None, Some(ExternalBookRef::File(name))) => workbook_names_equal(name, split(full).1).then(|| full.to_owned()),
            _ => number.and_then(|number| definitions.external_book(number)).and_then(|book| linked_name(book, &own)),
        };
        let here = came.iter().find(|(name, _)| written.last.is_none() && workbook_names_equal(&written.sheet, name))
            .filter(|_| there.is_some_and(|there| workbook_names_equal(&there, full)));
        match (here, &written.book) {
            (Some((_, name)), _) => WrittenQualifier { sheet: name.clone(), last: None, book: None }.written(None),
            (None, Some(ExternalBookRef::File(name))) => written.written(Some(name)),
            (None, _) => written.written(number.map(|number| number.to_string()).as_deref()),
        }
    };
    let mut edits = rewritten(host, readers, &[], &qualify);
    let sheets: Vec<_> = host.model().sheets().iter().map(|sheet| sheet.id()).filter(|sheet| readers(*sheet)).collect();
    edits.extend(rules_rewritten(host, &sheets, &|_| None, &qualify));
    edits
}

/// The validation rules, conditional formats, text boxes and table columns of `sheets` with each qualifier as `qualify` writes
/// it. `lost` gives the text of a rule or a format first without the cells that it loses, if it loses any.
fn rules_rewritten(host: &HostState, sheets: &[SheetId], lost: &dyn Fn(&str) -> Option<String>, qualify: &dyn Fn(&WrittenQualifier) -> String) -> Vec<CellEdit> {
    let model = host.model();
    let definitions = model.definitions();
    let written = |text: &mut String, lost: &dyn Fn(&str) -> Option<String>| {
        let (sign, body) = text.strip_prefix('=').map_or(("", text.as_str()), |body| ("=", body));
        let without = lost(body);
        let now = without.as_deref().unwrap_or(body);
        if let Some(next) = calc_engine::name_for_workbook(model, now, NameScope::Workbook, None, &|written| qualify(written)).or(without.clone()) {
            *text = format!("{sign}{next}");
        }
    };
    let follow = |text: &mut String| written(text, &|_| None);
    let rule_text = |text: &mut String| written(text, lost);
    let mut edits = Vec::new();
    for sheet in sheets.iter().copied() {
        let mut rules = definitions.validations(sheet).to_vec();
        rules.iter_mut().flat_map(|rule| [&mut rule.formula1, &mut rule.formula2]).flatten().for_each(rule_text);
        if rules != definitions.validations(sheet) {
            edits.push(CellEdit::Validations { sheet, rules });
        }
        let mut rules = definitions.conditional_rules(sheet).to_vec();
        rules.iter_mut().flat_map(|rule| rule.formulas.iter_mut().chain(&mut rule.threshold_formulas)).for_each(rule_text);
        if rules != definitions.conditional_rules(sheet) {
            edits.push(CellEdit::ConditionalRules { sheet, rules });
        }
        let mut shapes = definitions.shapes(sheet).to_vec();
        shapes.iter_mut().flat_map(calc_doc_model::Shape::text_links_mut).for_each(follow);
        if shapes != definitions.shapes(sheet) {
            edits.push(CellEdit::Shapes { sheet, shapes });
        }
    }
    let mut tables = definitions.tables().to_vec();
    tables.iter_mut().filter(|table| sheets.contains(&table.sheet))
        .flat_map(|table| table.column_formulas.iter_mut().chain(&mut table.totals_formulas)).flatten().for_each(follow);
    if tables != definitions.tables() {
        edits.push(CellEdit::Tables(tables));
    }
    edits
}

/// The formulas, series and names of the worksheets `readers`, and of the workbook, with each qualifier as `qualify` writes
/// it and references to `tables` as the cells these have, behind the qualifier given with each.
fn rewritten(
    host: &HostState, readers: &dyn Fn(SheetId) -> bool, tables: &[(&calc_doc_model::Table, String)], qualify: &dyn Fn(&WrittenQualifier) -> String,
) -> Vec<CellEdit> {
    let model = host.model();
    let cells = |text: &str, at: Option<CellKey>| {
        tables.iter().fold(None, |now: Option<String>, (table, there)| {
            calc_fml::reference::table_as_range(now.as_deref().unwrap_or(text), &table_info(table), at, there).ok().flatten().or(now)
        })
    };
    let mut edits = Vec::new();
    for sheet in model.sheets().iter().map(|sheet| sheet.id()).filter(|sheet| readers(*sheet)) {
        for (at, input) in model.sheet_cells(sheet).into_iter().flatten() {
            let calc_doc_model::CellInput::Formula(formula) = input else { continue };
            let without = cells(&formula.text().to_string_lossy(), Some(at))
                .and_then(|text| formula.rewritten(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())).ok());
            let held = without.as_ref().unwrap_or(formula);
            let Some(next) = calc_engine::formula_for_workbook(model, held, at, None, &|written| qualify(written)).or(without).filter(|next| next != formula) else { continue };
            let array = model.definitions().array_containing(at).filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy && array.anchor() == at);
            edits.push(match array {
                Some(array) => CellEdit::SetArray { array: calc_doc_model::ArrayFormula::new(array.area(), array.kind()), formula: next },
                None => CellEdit::Set { at, input: calc_doc_model::CellInput::Formula(next) },
            });
        }
        let mut charts = model.definitions().charts(sheet).to_vec();
        for text in charts.iter_mut().flat_map(calc_doc_model::Chart::formulas_mut) {
            if let Some(next) = calc_engine::name_for_workbook(model, text, NameScope::Workbook, None, &|written| qualify(written)) {
                *text = next;
            }
        }
        if charts != model.definitions().charts(sheet) {
            edits.push(CellEdit::Charts { sheet, charts });
        }
    }
    for name in model.definitions().names() {
        if matches!(name.scope, NameScope::Sheet(sheet) if !readers(sheet)) || name.function || name.vb_procedure || name.xlm {
            continue;
        }
        let without = cells(&name.formula, None);
        let held = without.as_deref().unwrap_or(&name.formula);
        if let Some(formula) = calc_engine::name_for_workbook(model, held, name.scope, None, &|written| qualify(written)).or(without).filter(|next| *next != name.formula) {
            edits.push(CellEdit::SetName { name: name.name.clone(), scope: name.scope, formula: Some(formula) });
        }
    }
    edits
}

/// The names of the workbook that nothing keeps when the worksheets `gone` go: they read no other worksheet, and no formula,
/// rule, series or name that stays uses them.
pub(crate) fn unused_names(host: &HostState, gone: &[SheetId]) -> Vec<String> {
    let model = host.model();
    let definitions = model.definitions();
    let stays: Vec<_> = model.sheets().iter().filter(|sheet| !gone.contains(&sheet.id())).map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy())).collect();
    let fold = |text: &str| calc_value::fold_defined_name(text);
    let shared: Vec<_> = definitions.names().iter().filter(|name| name.scope == NameScope::Workbook).collect();
    let mut used = std::collections::BTreeSet::new();
    let mut open: Vec<String> = Vec::new();
    for (sheet, _) in &stays {
        open.extend(model.sheet_cells(*sheet).into_iter().flatten().filter_map(|(_, input)| match input {
            calc_doc_model::CellInput::Formula(formula) => Some(formula.text().to_string_lossy()),
            _ => None,
        }));
        open.extend(definitions.conditional_rules(*sheet).iter().flat_map(|rule| rule.formulas.iter().chain(&rule.threshold_formulas).cloned()));
        open.extend(definitions.validations(*sheet).iter().flat_map(|rule| [&rule.formula1, &rule.formula2].into_iter().flatten().cloned()));
        open.extend(definitions.charts(*sheet).to_vec().iter_mut().flat_map(calc_doc_model::Chart::formulas_mut).map(|text| text.clone()));
    }
    open.extend(definitions.names().iter().filter(|name| matches!(name.scope, NameScope::Sheet(sheet) if !gone.contains(&sheet))).map(|name| name.formula.clone()));
    for name in &shared {
        let reads = std::cell::Cell::new(false);
        let _ = calc_engine::name_for_workbook(model, &name.formula, name.scope, None, &|written| {
            reads.set(reads.get() || written.book.is_none() && stays.iter().any(|(_, own)| workbook_names_equal(own, &written.sheet)));
            written.written(None)
        });
        if reads.get() || name.function || name.vb_procedure || name.xlm {
            open.push(name.name.clone());
        }
    }
    while let Some(text) = open.pop() {
        for word in words(&text) {
            if let Some(name) = shared.iter().find(|name| calc_value::defined_names_equal(&name.name, &word)).filter(|name| used.insert(fold(&name.name))) {
                open.push(name.formula.clone());
            }
        }
    }
    shared.iter().filter(|name| !used.contains(&fold(&name.name))).map(|name| name.name.clone()).collect()
}

/// The tables in `area` go with its cells. What reads them by their names reads their cells where these are now. Gives the
/// edits that stand after those of the other formulas.
fn tables_leave(host: &HostState, area: GridArea, moving: &StructuralEdit, edits: &mut Vec<CellEdit>) -> Result<Vec<CellEdit>, String> {
    let model = host.model();
    let (gone, kept): (Vec<_>, Vec<_>) = model.definitions().tables().iter().cloned().partition(|table| area.contains(table.area.first()));
    let mut after = Vec::new();
    if gone.is_empty() {
        return Ok(after);
    }
    for table in &gone {
        if table.axis_opaque || table.source.is_some() {
            return Err("This table can't be cut into another workbook. Copy it, and delete it afterwards.".to_owned());
        }
        after.extend(crate::tables::pivots_follow(host, table, None)?);
    }
    let cells = |text: &str, at: Option<CellKey>| {
        gone.iter().fold(None, |now: Option<String>, table| {
            let sheet = format!("{}!", calc_fml::reference::format_sheet_qualifier(&sheet_name(model, table.sheet)));
            calc_fml::reference::table_as_range(now.as_deref().unwrap_or(text), &table_info(table), at, &sheet).ok().flatten().or(now)
        })
    };
    for sheet in model.sheets() {
        for (at, input) in model.sheet_cells(sheet.id()).into_iter().flatten().filter(|(at, _)| !area.contains(*at)) {
            let calc_doc_model::CellInput::Formula(formula) = input else { continue };
            let Some(text) = cells(&formula.text().to_string_lossy(), Some(at)) else { continue };
            let formula = formula.rewritten(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())).map_err(|why| why.to_string())?;
            let formula = calc_engine::move_references(model, &formula, at, moving).unwrap_or(formula);
            match model.definitions().array_containing(at).filter(|array| array.anchor() == at) {
                Some(array) => after.push(CellEdit::SetArray { array: *array, formula }),
                None => edits.push(CellEdit::Set { at, input: calc_doc_model::CellInput::Formula(formula) }),
            }
        }
    }
    for name in model.definitions().names() {
        let Some(formula) = cells(&name.formula, None) else { continue };
        let formula = calc_engine::move_name(model, &formula, name.scope, moving).unwrap_or(formula);
        after.push(CellEdit::SetName { name: name.name.clone(), scope: name.scope, formula: Some(formula) });
    }
    after.push(CellEdit::Tables(kept));
    Ok(after)
}

fn table_info(table: &calc_doc_model::Table) -> calc_fml::reference::TableInfo {
    calc_fml::reference::TableInfo {
        name: table.display_name.clone(),
        sheet: table.sheet,
        area: table.area,
        header_rows: table.header_rows,
        totals_rows: table.totals_rows,
        columns: table.columns.clone(),
    }
}

/// What is left to do in the workbook of the cut cells once they have come to another one.
pub(crate) struct Leaving {
    source: OpenBook,
    edits: Vec<CellEdit>,
}

impl Leaving {
    /// Before the cells of `snapshot`, which were cut in another workbook, come to the cell `to` of `target`.
    pub(crate) fn new(runtime: &Rc<HostRuntime>, snapshot: &CopySnapshot, target: &HostState, to: CellKey) -> Result<Self, String> {
        let is_source = |open: &OpenBook| open.look(|session| snapshot.is_of(session.host())) == Some(true);
        let source = runtime.open_beside(None).into_iter().find(is_source).ok_or("The workbook with the cut cells was closed. Cut them again.")?;
        let edits = source.look(|session| {
            let host = session.host();
            if !snapshot.is_current(host) {
                return Err(CopyRefusal::SourceChanged.to_string());
            }
            let area = snapshot.named_area();
            if host.protection_refuses(area.sheet(), crate::ProtectedEdit::Cells(&[area])).unwrap_or(true) {
                return Err("The cut cells are on a protected sheet.".to_owned());
            }
            let part = |table: &calc_doc_model::Table| table.area.intersection(area).is_some_and(|held| held != table.area);
            if host.model().definitions().tables().iter().any(part) {
                return Err("Cut the whole table, with its headers, to move it to another workbook.".to_owned());
            }
            if crate::pivot::stands_in(host, area) {
                return Err("A PivotTable can't be cut into another workbook yet.".to_owned());
            }
            cut_leaves(host, area, target.model(), &target.full_name(), to)
        }).unwrap_or_else(|| Err("The workbook with the cut cells is busy.".to_owned()))?;
        Ok(Self { source, edits })
    }

    /// The cells have come: they leave the workbook they were cut in.
    pub(crate) fn finish(self, ingress: crate::CommandIngress) -> Result<(), String> {
        let Self { source, edits } = self;
        let receipt = source.change(|session| session.dispatch_from(ingress, SkinIntent::Edit { edits })).ok_or("The workbook with the cut cells is busy.")?;
        receipt.error.map_or(Ok(()), |error| Err(error.to_string()))
    }
}

impl HostRuntime {
    /// Moves the cells that are marked as cut in another workbook to the workbook `id`, from the first cell of `to` on. Each
    /// of the two gets a step of its own to undo.
    pub fn paste_cut_of_another(self: &Rc<Self>, id: u64, to: GridArea, history: calc_session_types::HistoryEntry) -> Result<crate::IntentReceipt, String> {
        let snapshots = self.app.clipboard.borrow().as_ref().filter(|clip| clip.is_cut()).map(|clip| clip.snapshots());
        let snapshots = snapshots.ok_or("The cells are not marked as cut any more. Cut them again.")?;
        let [snapshot] = snapshots.as_ref() else {
            return Err("Cells cut on several worksheets can't go to another workbook.".to_owned());
        };
        let target = self.session_of(id).ok_or("The workbook was closed.")?;
        let mut target = target.try_borrow_mut().map_err(|_| "The workbook is busy.")?;
        let at = GridArea::cell(to.first());
        let plan = target.host().prepare_range_transfer(snapshot, at, true, false, crate::PasteMode::All)?.with_target_selection();
        let written = plan.target();
        if target.host().protection_refuses(written.sheet(), crate::ProtectedEdit::Cells(&[written])).unwrap_or(true) {
            return Err(CopyRefusal::Protected.to_string());
        }
        let leaving = Leaving::new(self, snapshot, target.host(), at.first())?;
        let receipt = target.dispatch_skin_paste(plan, history);
        if let Some(error) = &receipt.error {
            return Err(error.to_string());
        }
        // The links that the moved formulas make read this workbook.
        drop(target);
        if let Err(why) = leaving.finish(crate::CommandIngress::UserInterface) {
            if let Some(target) = self.session_of(id) {
                target.borrow_mut().dispatch(SkinIntent::Undo);
            }
            return Err(why);
        }
        let _ = self.execute_app(crate::automation::Actor::User, crate::automation::AppCommand::ClearMark);
        Ok(receipt)
    }
}

fn on_sheet(area: GridArea, sheet: SheetId) -> Result<GridArea, CopyRefusal> {
    let at = |cell: CellKey| CellKey::new(sheet, cell.row(), cell.column());
    at(area.first()).and_then(|first| at(area.last()).map(|last| (first, last))).ok()
        .and_then(|(first, last)| GridArea::new(first, last).ok()).ok_or(CopyRefusal::PastTheGrid)
}

/// What a name refers to, with the numbers of the links in place of the files it names. `None` when it names none.
pub(crate) fn with_link_numbers(model: &ModelRoot, text: &str, scope: NameScope) -> Option<String> {
    if !text.contains('[') || calc_fml::array_form::named_books(&format!("={text}")).is_empty() {
        return None;
    }
    let number = |written: &WrittenQualifier| match &written.book {
        Some(ExternalBookRef::File(name)) => {
            let number = model.definitions().external_book_named(name).map(|number| number.to_string());
            written.written(Some(number.as_deref().unwrap_or(name)))
        }
        Some(ExternalBookRef::Number(number)) => written.written(Some(&number.to_string())),
        None => written.written(None),
    };
    calc_engine::name_for_workbook(model, text, scope, None, &number)
}

/// `formula` with its names, sheets and functions folded, which mean the same in capitals. Its texts are values, and stay
/// as they are.
fn folded(formula: &str) -> String {
    let fold = |token: &calc_fml::syntax::Token| match token.kind() {
        calc_fml::syntax::TokenKind::StringLiteral => token.text().to_owned(),
        _ => calc_value::fold_workbook_name(token.text()),
    };
    calc_fml::syntax::lex(formula).iter().map(fold).collect()
}

/// The words of a formula outside its texts and quoted sheet names, without what follows a `!`, other than
/// the `[0]!` of the workbook's own names: its names among them.
fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut quote = None;
    let mut qualified = false;
    let mut word = String::new();
    for (at, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        if let Some(end) = quote {
            if c == end {
                quote = None;
            }
            continue;
        }
        if c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?') {
            word.push(c);
            continue;
        }
        let whole = std::mem::take(&mut word);
        if !whole.is_empty() && !qualified && c != '!' && !words.contains(&whole) {
            words.push(whole);
        }
        qualified = c == '!' && !text[..at].ends_with("[0]");
        if matches!(c, '"' | '\'') {
            quote = Some(c);
        }
    }
    words
}

/// Whether a rule's text reads another worksheet; such a rule stays behind when its cells go to another workbook.
pub(crate) fn reads_another_sheet(text: &str) -> bool {
    text.split('"').step_by(2).any(|part| {
        ["#REF!", "#NULL!", "#NUM!", "#VALUE!", "#DIV/0!"].iter().fold(part.to_owned(), |part, error| part.replace(error, "")).contains('!')
    })
}
