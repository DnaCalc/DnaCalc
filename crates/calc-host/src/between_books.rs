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
}

impl<'a> Between<'a> {
    pub(crate) fn new(to: &'a HostState, sheet: SheetId, source: &'a ModelRoot, source_name: &'a str, from: SheetId) -> Self {
        Self { to, sheet, source, source_name, from, moving: None, names: RefCell::default(), bringing: RefCell::default() }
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
            None if local && written.last.is_none() && workbook_names_equal(&written.sheet, &sheet_name(self.source, self.from)) => {
                return WrittenQualifier { sheet: sheet_name(self.to.model(), self.sheet), ..written.clone() }.written(None);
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
        for table in self.source.definitions().tables() {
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
            let key = (name.scope, calc_value::fold_workbook_name(&name.name));
            if own.lookup(sheet, &word).or_else(|| own.lookup(NameScope::Workbook, &word)).is_some() || self.bringing.borrow().contains(&key) {
                continue;
            }
            self.bringing.borrow_mut().push(key);
            self.bring_names(&name.formula);
            let of_sheet = matches!(name.scope, NameScope::Sheet(_));
            let formula = name.formula.strip_prefix('=').unwrap_or(&name.formula);
            let formula = self.without_tables(formula, None).unwrap_or_else(|| formula.to_owned());
            let qualify = |written: &WrittenQualifier| self.qualified(written, of_sheet && self.moving.is_none());
            let formula = calc_engine::name_for_workbook(self.source, &formula, name.scope, self.moving.as_ref(), &qualify).unwrap_or(formula);
            self.names.borrow_mut().push((name.name.clone(), if of_sheet { sheet } else { NameScope::Workbook }, formula));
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

/// The words of a formula outside its texts and quoted sheet names, without what follows a `!`: its names among them.
fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut quote = None;
    let mut qualified = false;
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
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
        qualified = c == '!';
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
