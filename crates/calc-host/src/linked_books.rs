//! Links to other workbooks (dc-z273c, dc-3zb90). A formula that names one (`='[Prices.xlsx]Sheet1'!A1`) makes the link, and
//! while the other workbook is open here, its values follow: they are read each time after that workbook changed. While it
//! is closed the link keeps the last ones, as a file does. A link that came with a file follows an open workbook only
//! where the workbook's formulas may reach outside.
use crate::runtime::exec::OpenBook;
use crate::{HostSession, HostState, ProjectionRequest, SkinIntent, conditional};
use calc_doc_model::{AuthoredRevision, CachedValue, CellInput, CellText, ExternalBook, ExternalSheet, FiniteNumber};
use calc_value::{CellKey, CoreRef, GridArea, SheetId, workbook_names_equal};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

/// Reads the file with that path, where the caller may.
pub(crate) type FileReader<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

thread_local! {
    /// What a macro that enters formulas may read of closed workbooks.
    static READER: RefCell<Option<Rc<dyn Fn(&str) -> Option<Vec<u8>>>>> = const { RefCell::new(None) };
}

/// Runs `enter`; the workbooks that its formulas name are read with `reader` when they are not open.
pub(crate) fn with_file_reader<T>(reader: Rc<dyn Fn(&str) -> Option<Vec<u8>>>, enter: impl FnOnce() -> T) -> T {
    struct Back(Option<Rc<dyn Fn(&str) -> Option<Vec<u8>>>>);
    impl Drop for Back {
        fn drop(&mut self) {
            READER.set(self.0.take());
        }
    }
    let _back = Back(READER.replace(Some(reader)));
    enter()
}

/// What the session keeps of its links.
#[derive(Debug, Default)]
pub(crate) struct Followed {
    /// The open workbook that each link's values came from, and its state then.
    taken: BTreeMap<u32, (u64, AuthoredRevision, calc_engine::contract::ReadViewId)>,
    /// What each of those links named then. One that names another workbook since has left the one it came from.
    named: BTreeMap<u32, Option<String>>,
    /// The links that formulas entered here made.
    made: BTreeSet<u32>,
    /// The states of the open workbooks that the formulas are written for.
    pub(crate) positions: crate::link_positions::Positions,
    /// The workbooks that were open at the last look, with their names.
    open: Vec<(u64, String)>,
    /// The open workbooks, for a workbook that the runtime was not given: a macro's own.
    register: RefCell<Option<(Rc<crate::open_books::OpenProviders>, u64)>>,
    /// The command under way is a person's.
    pub(crate) by_person: bool,
    /// The edits come from an agent, which doesn't read the person's files with them.
    by_agent: bool,
    /// The closed workbook that the last formulas name and that could not be read.
    unread: Option<String>,
}

/// The most cells of one area that are marked as not read.
const MARKED: u64 = 10_000;

fn overlaps(one: &GridArea, other: &GridArea) -> bool {
    one.sheet() == other.sheet()
        && one.first().row() <= other.last().row()
        && other.first().row() <= one.last().row()
        && one.first().column() <= other.last().column()
        && other.first().column() <= one.last().column()
}

/// The server of a path in a network.
fn server(path: &str) -> Option<&str> {
    path.strip_prefix(r"\\")?.split('\\').next()
}

/// The workbook that a link names, as it is written.
fn written_target(book: &ExternalBook) -> Option<&String> {
    book.target.as_ref().or(book.absolute_target.as_ref())
}

fn drive(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic())
}

/// `path` up to its last separator, and what follows.
pub(crate) fn split(path: &str) -> (&str, &str) {
    path.split_at(path.rfind(['/', '\\']).map_or(0, |at| at + 1))
}

/// `%20` and the like, as they were before.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%').then(|| text.get(at + 1..at + 3)).flatten().and_then(|digits| u8::from_str_radix(digits, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The full path of a link's `target` in the workbook `own`. `None` for an address that is no file, and for a file beside
/// a workbook that has no folder.
pub(crate) fn full_path(target: &str, own: &str) -> Option<String> {
    let url = target.get(..8).is_some_and(|start| start.eq_ignore_ascii_case("file:///"));
    if !url && target.contains("://") || target.is_empty() || target.chars().any(char::is_control) {
        return None;
    }
    let path = if url { decoded(&target[8..]) } else { decoded(target) };
    if drive(&path) || path.starts_with(r"\\") {
        return Some(path.replace('/', "\\"));
    }
    // A workbook that was never saved has no folder to tell by.
    let windows = !own.starts_with('/') && (!split(own).0.is_empty() || !(url || path.starts_with('/')));
    if url || path.starts_with(['/', '\\']) {
        let rest = path.trim_start_matches(['/', '\\']);
        return Some(match own.get(..2).filter(|_| drive(own)) {
            Some(drive) => format!("{drive}\\{}", rest.replace('/', "\\")),
            None if windows => format!("\\{}", rest.replace('/', "\\")),
            None => format!("/{}", rest.replace('\\', "/")),
        });
    }
    let (mut folder, mut rest) = (split(own).0, path.as_str());
    if folder.is_empty() {
        return None;
    }
    while let Some(above) = rest.strip_prefix("../").or_else(|| rest.strip_prefix("..\\")) {
        rest = above;
        folder = split(&folder[..folder.len() - 1]).0;
    }
    let path = format!("{folder}{rest}");
    Some(if windows { path.replace('/', "\\") } else { path.replace('\\', "/") })
}

/// The address that a link to the workbook `path` gets in a file.
fn address(path: &str) -> String {
    match path {
        path if drive(path) => format!("file:///{path}"),
        path if path.starts_with('/') => format!("file://{path}"),
        path => path.to_owned(),
    }
}

fn same_name(one: &str, other: &str) -> bool {
    one.chars().flat_map(char::to_uppercase).eq(other.chars().flat_map(char::to_uppercase))
}

/// The cells of `sheet` that hold or show something: what is entered, spilled or a PivotTable's.
fn occupied(host: &HostState, sheet: SheetId) -> BTreeSet<CellKey> {
    let mut cells: BTreeSet<CellKey> = host.model().sheet_cells(sheet).into_iter().flatten().map(|(at, _)| at).collect();
    let corner = |row, column| CellKey::new(sheet, row, column).expect("a cell of the grid");
    let whole = GridArea::new(corner(1, 1), corner(calc_value::MAX_ROWS, calc_value::MAX_COLUMNS)).expect("a whole sheet");
    cells.extend(host.filled_cells(whole));
    cells
}

/// What a link keeps of the values that the cells show, and the cells that have none because DNA Calc cannot calculate them.
fn shown(host: &HostState, cells: Vec<CellKey>) -> (BTreeMap<(u32, u32), CachedValue>, BTreeSet<(u32, u32)>) {
    let (mut values, mut unsupported) = (BTreeMap::new(), BTreeSet::new());
    let Ok(page) = crate::project(host, &ProjectionRequest { cells }) else { return (values, unsupported) };
    for cell in page.cells() {
        if matches!(cell.value(), crate::ProjectedValue::NotModeled { .. }) {
            unsupported.insert((cell.at().row(), cell.at().column()));
        }
        let value = conditional::projected_value(cell.value());
        let kept = value.as_ref().and_then(|value| match value.core_ref() {
            CoreRef::Number(number) => FiniteNumber::new(number).map(CachedValue::Number),
            CoreRef::Text(text) => CellText::new(text.clone()).map(CachedValue::Text),
            CoreRef::Logical(on) => Some(CachedValue::Logical(on)),
            CoreRef::Error(code) => Some(CachedValue::Error(code)),
            _ => None,
        });
        if let Some(kept) = kept {
            values.insert((cell.at().row(), cell.at().column()), kept);
        }
    }
    (values, unsupported)
}

/// What SUBTOTAL leaves out of the sheet.
fn left_out(host: &HostState, sheet: SheetId) -> calc_doc_model::LeftOutOfSubtotals {
    let Some(left_out) = host.used_area(sheet).map(|used| host.subtotal_exclusions(used)) else { return Default::default() };
    calc_doc_model::LeftOutOfSubtotals {
        subtotals: left_out.nested_subtotals.iter().map(|at| (at.row(), at.column())).collect(),
        hidden: left_out.hidden_rows.into_iter().collect(),
        filtered: left_out.filtered_rows.into_iter().collect(),
    }
}

/// The areas of other workbooks' sheets whose values the formulas of `host` need: what they read, and what they say, through their
/// names too. A lookup reads one price of the list it names, and the next product needs another.
fn areas_to_take(host: &HostState) -> Vec<GridArea> {
    let own: BTreeSet<SheetId> = host.model().sheets().iter().map(|sheet| sheet.id()).collect();
    let named = host.model().definitions().names().iter().any(|name| name.formula.contains('['));
    let written = |at: CellKey| {
        let linked = named || matches!(host.model().cell(at), Some(CellInput::Formula(formula)) if formula.text().utf16_code_units().contains(&u16::from(b'[')));
        if linked { host.written_link_areas(at) } else { Vec::new() }
    };
    let mut areas: Vec<GridArea> = own
        .iter()
        .flat_map(|sheet| host.formula_cells(*sheet))
        .flat_map(|at| host.precedents(at).into_iter().flatten().chain(written(at)))
        .chain(host.linked_control_areas())
        .filter(|area| !own.contains(&area.sheet()))
        .collect();
    areas.sort_unstable_by_key(|area| (area.first(), area.last()));
    areas.dedup();
    areas
}

/// The sheets of the link `book` with the values that `source` shows.
fn taken(book: &ExternalBook, areas: &[GridArea], source: &HostState) -> Vec<ExternalSheet> {
    let renew = |sheet: &ExternalSheet| {
        if !sheet.cached && !sheet.id.is_some_and(|id| areas.iter().any(|area| area.sheet() == id)) {
            return sheet.clone();
        }
        let mut empty = ExternalSheet { cached: true, ..new_sheet(sheet.name.clone(), sheet.id) };
        let Some(from) = source.model().sheets().iter().find(|own| same_name(&own.name().text().to_string_lossy(), &sheet.name)) else {
            return ExternalSheet { refresh_error: true, ..empty };
        };
        empty.left_out = left_out(source, from.id());
        let mut cells = occupied(source, from.id());
        if book.whole {
            let (cells, unsupported) = shown(source, cells.into_iter().collect());
            return ExternalSheet { cells, unsupported, ..empty };
        }
        let held: BTreeSet<(u32, u32)> = sheet.cells.keys().chain(&sheet.blanks).copied().collect();
        let read = |at: &CellKey| {
            held.contains(&(at.row(), at.column()))
                || areas.iter().any(|area| {
                    Some(area.sheet()) == sheet.id
                        && (area.first().row()..=area.last().row()).contains(&at.row())
                        && (area.first().column()..=area.last().column()).contains(&at.column())
                })
        };
        cells.retain(read);
        let (cells, unsupported) = shown(source, cells.into_iter().collect());
        let blanks = held.into_iter().filter(|at| !cells.contains_key(at) && !unsupported.contains(at)).collect();
        ExternalSheet { cells, blanks, unsupported, ..empty }
    };
    book.sheets.iter().map(renew).collect()
}

pub(crate) fn new_sheet(name: String, id: Option<SheetId>) -> ExternalSheet {
    ExternalSheet { name, id, cached: false, refresh_error: false, cells: BTreeMap::new(), blanks: BTreeSet::new(), unsupported: BTreeSet::new(), left_out: Default::default() }
}

impl HostState {
    /// What SUBTOTAL and AGGREGATE leave out of `area`: cells with a subtotal of their own, and hidden rows.
    pub(crate) fn subtotal_exclusions(&self, area: GridArea) -> calc_func::SubtotalExclusions {
        let mut left_out = calc_func::SubtotalExclusions {
            nested_subtotals: self.engine.subtotal_cells_in(area),
            ..Default::default()
        };
        let rows = (area.first().row(), area.last().row());
        for (row, why) in self.model().definitions().hidden_rows(area.sheet(), rows.0, rows.1) {
            match why {
                crate::RowHidden::Manual => left_out.hidden_rows.push(row),
                crate::RowHidden::Filtered => left_out.filtered_rows.push(row),
            }
        }
        left_out.hidden_rows.extend(self.engine.rows_hidden_by_default(self.model(), area));
        if self.model().definitions().hidden_rows_count_as_filtered(area.sheet()) {
            left_out.filtered_rows.append(&mut left_out.hidden_rows);
            left_out.filtered_rows.sort_unstable();
        }
        left_out
    }
}

impl HostSession {
    fn open_register(&self) -> Option<(Rc<crate::open_books::OpenProviders>, u64)> {
        self.host.open_books.borrow().clone().or_else(|| self.followed.register.borrow().clone())
    }

    /// Tells the session of a running macro which workbooks are open beside it.
    pub(crate) fn share_open_books(&self, register: &Rc<crate::open_books::OpenProviders>, own: u64) {
        if self.host.open_books.borrow().is_none() && self.followed.register.borrow().is_none() {
            register.set_links(own, self.host.model.definitions().external_books().next().is_some());
            self.followed.register.replace(Some((register.clone(), own)));
        }
    }

    /// The other open workbooks, each with its identity.
    fn open_beside(&self) -> Vec<OpenBook> {
        let Some((register, own)) = self.open_register() else { return Vec::new() };
        let Some(runtime) = register.runtime.get().and_then(std::rc::Weak::upgrade) else { return Vec::new() };
        runtime.open_beside(Some(own))
    }

    /// The numbers of the links that formulas entered here made.
    pub(crate) fn links_made(&self) -> impl Iterator<Item = &u32> {
        self.followed.made.iter()
    }

    pub(crate) fn set_external_books(&mut self, books: Vec<Option<ExternalBook>>, changed: &BTreeSet<SheetId>) {
        if !changed.is_empty() {
            self.stop_calculation_for_new_context();
        }
        if let Some((register, own)) = self.open_register() {
            register.set_links(own, books.iter().any(Option::is_some));
        }
        self.host.model = self.host.model.with_external_books(books);
        let model = self.host.model.clone();
        self.host.engine.external_books_changed(&model, changed);
        self.host.published = None;
        self.host.last_failure = None;
        if !changed.is_empty() {
            let revision = self.host.revision();
            self.deliver_changes(crate::DeltaCause::ExternalInputsChanged { revision }, false);
        }
    }

    /// Makes the links that the formulas of `intent` need and the workbook does not have.
    pub(crate) fn link_entered(&mut self, intent: &SkinIntent) {
        let mut named = Vec::new();
        let mut numbered = Vec::new();
        let mut text = |text: &str| {
            if text.starts_with('=') && text.contains('[') {
                named.extend(calc_fml::array_form::named_books(text));
                numbered.extend(calc_fml::array_form::numbered_books(text));
            }
        };
        let mut read = |edits: &[crate::CellEdit]| {
            for edit in edits {
                match edit {
                    crate::CellEdit::Set { input: CellInput::Formula(formula), .. } | crate::CellEdit::SetArray { formula, .. } => {
                        text(&format!("={}", formula.text().to_string_lossy()));
                    }
                    crate::CellEdit::SetName { formula: Some(formula), .. } => text(&format!("={}", formula.trim_start_matches('='))),
                    crate::CellEdit::Controls { controls, .. } => {
                        for reference in controls.iter().flat_map(|control| [&control.link, &control.range]).flatten() {
                            text(&format!("={reference}"));
                        }
                    }
                    // A name with a comment, or one that is there already.
                    crate::CellEdit::RestoreNames(names) => {
                        for record in names.iter().flat_map(|name| &name.records) {
                            text(&format!("={}", record.definition.formula.trim_start_matches('=')));
                        }
                    }
                    _ => {}
                }
            }
        };
        match intent {
            SkinIntent::Edit { edits } => read(edits),
            SkinIntent::Command(crate::WorkbookCommand::Name(crate::NameEdit { formula: Some(formula), .. })) => {
                text(&format!("={}", formula.trim_start_matches('=')));
            }
            SkinIntent::Command(crate::WorkbookCommand::Paste(plan)) => read(plan.edits()),
            SkinIntent::EnterCell { text: entry, .. } | SkinIntent::EnterCellAndLayout { text: entry, .. } => text(entry),
            SkinIntent::EnterEntries { entries, .. } => entries.iter().for_each(|(_, entry)| text(&entry.text)),
            _ => {}
        }
        named.sort();
        named.dedup();
        // A sheet of a workbook that is linked already, of which the link holds nothing or just what was read before.
        let books = self.host.model.definitions();
        numbered.retain(|(number, sheet)| {
            books.external_book(*number).is_some_and(|book| book.sheets.iter().any(|own| !(own.cached && book.whole && !own.refresh_error) && same_name(&own.name, sheet)))
        });
        numbered.sort();
        numbered.dedup();
        // What is entered is written for the workbooks as they are now, as the rest is from here on.
        if !(named.is_empty() && numbered.is_empty()) && self.links_behind() {
            self.follow_links();
        }
        for (number, sheet) in numbered {
            self.link_sheet(number, &sheet);
        }
        for (folder, file, sheet) in named {
            if !self.host.model.definitions().workbook_name().is_some_and(|own| same_name(split(own).1, &file)) {
                self.link_book(&folder, &file, &sheet);
            }
        }
    }

    /// Writes what a control here puts into the cells of other workbooks there, and takes it out of `edits`. A workbook that
    /// isn't open, one that is calculating and a locked cell stay as they are.
    pub fn write_to_linked(&self, edits: &mut Vec<crate::CellEdit>, editor: crate::Editor) {
        let guarded = self.host.guarded_code;
        edits.retain(|edit| {
            let crate::CellEdit::Set { at, input } = edit else { return true };
            let definitions = self.host.model.definitions();
            let Some((number, name)) = definitions.external_books().find_map(|(number, book)| {
                Some((number, book.sheets.iter().find(|sheet| sheet.id == Some(at.sheet()))?.name.clone()))
            }) else { return true };
            let source = self.followed.taken.get(&number).map(|(source, ..)| *source);
            if let Some(open) = self.open_beside().into_iter().find(|open| source == Some(open.id)) {
                open.change(|session| {
                    let sheet = session.host.model().sheets().iter().find(|own| same_name(&own.name().text().to_string_lossy(), &name))?.id();
                    let at = CellKey::new(sheet, at.row(), at.column()).ok()?;
                    let locked = session.host.protection_refuses_for(sheet, editor, crate::ProtectedEdit::Cells(&[GridArea::cell(at)]));
                    if locked == Ok(false) {
                        let edits = vec![crate::CellEdit::Set { at, input: input.clone() }];
                        let before = std::mem::replace(&mut session.host.guarded_code, guarded);
                        session.dispatch_from(crate::CommandIngress::Automation, SkinIntent::Edit { edits });
                        session.host.guarded_code = before;
                        // A macro reads what follows from it at once.
                        if editor == crate::Editor::Program {
                            crate::automation::link_values::calculate_to_the_end(session);
                        }
                    }
                    Some(())
                });
            }
            false
        });
    }

    /// Takes in a sheet of the workbook that the link `number` goes to, as it is open or as its file holds it.
    fn link_sheet(&mut self, number: u32, sheet: &str) {
        let mut books = self.host.model.definitions().all_external_books().to_vec();
        let Some(book) = books[number as usize - 1].as_ref() else { return };
        let path = written_target(book).and_then(|target| full_path(target, self.file_full_name()));
        let taken = self.followed.taken.get(&number).map(|(source, ..)| *source);
        let beside = self.open_beside();
        let named = |open: &OpenBook| path.as_ref().is_some_and(|path| open.look(|source| workbook_names_equal(source.file_full_name(), path)) == Some(true));
        let sheets = match beside.iter().find(|open| taken == Some(open.id)) {
            Some(open) => open.look(|source| self.link_sheets(Some(number), &books, &source.host, sheet)).unwrap_or_default(),
            // One that is open and was not taken from is one that this workbook may not read.
            None if beside.iter().any(named) => return,
            None => path.and_then(|path| self.read_closed(&path, Some(number))).map(|source| self.link_sheets(Some(number), &books, &source, sheet)).unwrap_or_default(),
        };
        let Some(book) = books[number as usize - 1].as_mut().filter(|_| !sheets.is_empty()) else { return };
        let changed = sheets.iter().filter(|own| own.cached && !book.sheets.contains(own)).filter_map(|own| own.id).collect();
        book.sheets = sheets;
        book.whole = true;
        self.set_external_books(books, &changed);
    }

    fn link_book(&mut self, folder: &str, file: &str, sheet: &str) {
        let mut books = self.host.model.definitions().all_external_books().to_vec();
        let own = self.file_full_name().to_owned();
        let mut path = full_path(&format!("{folder}{file}"), &own).unwrap_or_else(|| file.to_owned());
        let held = self.host.model.definitions().external_book_named(file);
        // A file with the same name in another folder is another workbook.
        let elsewhere = |book: &ExternalBook| {
            let mut held = [&book.target, &book.absolute_target].into_iter().flatten().filter_map(|target| full_path(target, &own)).peekable();
            held.peek().is_some() && !held.any(|held| workbook_names_equal(&held, &path))
        };
        let held = held.filter(|number| folder.is_empty() || !books[*number as usize - 1].as_ref().is_some_and(&elsewhere)).or_else(|| {
            let mut same = books.iter().enumerate().filter_map(|(index, book)| Some((index as u32 + 1, book.as_ref()?)));
            (!folder.is_empty()).then(|| same.find(|(_, book)| {
                book.file_name.as_deref().is_some_and(|name| same_name(name, file)) && !elsewhere(book)
            }))?.map(|(number, _)| number)
        });
        if let Some(book) = held.and_then(|number| books[number as usize - 1].as_ref())
            && let Some(own) = book.sheets.iter().find(|own| own.cached && same_name(&own.name, sheet))
        {
            if !book.whole || own.refresh_error {
                self.link_sheet(held.expect("its number"), sheet);
            }
            return;
        }
        let open = self.open_beside().into_iter().find(|open| {
            open.look(|session| {
                let (place, name) = split(session.file_full_name());
                same_name(name, file) && (folder.is_empty() || workbook_names_equal(place, folder))
            }) == Some(true)
        });
        let mut fresh = None;
        let mut stamp = None;
        let mut sheets = Vec::new();
        if let Some(open) = &open {
            open.look(|source| {
                path = source.file_full_name().to_owned();
                stamp = Some((open.id, source.host.revision(), source.host.engine.result_view()));
                sheets = self.link_sheets(held, &books, &source.host, sheet);
            });
        } else if let Some(source) = self.read_closed(&path, held) {
            sheets = self.link_sheets(held, &books, &source, sheet);
        }
        let whole = !sheets.is_empty();
        if sheets.is_empty() && held.is_none() {
            // A formula that was copied from an open workbook brings what that one knows of the closed one.
            sheets = self.sheets_known_beside(&path, sheet);
        }
        if sheets.is_empty() {
            // Nothing is known of it: #REF!, as in Excel once the person has not pointed out the file.
            let known = held.and_then(|number| books[number as usize - 1].as_ref());
            sheets = known.map(|book| book.sheets.clone()).unwrap_or_default();
            sheets.push(ExternalSheet { cached: true, refresh_error: true, ..new_sheet(sheet.to_owned(), self.host.sheet_ids.issue().ok()) });
        }
        let changed = sheets.iter().filter(|sheet| sheet.cached).filter_map(|sheet| sheet.id).collect();
        let number = held.unwrap_or_else(|| {
            fresh = Some(ExternalBook { target: Some(address(&path)), file_name: Some(split(&path).1.to_owned()), whole: true, ..ExternalBook::default() });
            books.push(None);
            books.len() as u32
        });
        let mut book = fresh.or_else(|| books[number as usize - 1].take()).expect("the link");
        book.sheets = sheets;
        book.whole |= whole;
        if let Some(open) = open.filter(|_| held.is_none() || book.positions == 0) {
            open.look(|source| self.position_now(number, &mut book, open.id, &source.host));
        }
        book.folder = stamp.is_none().then(|| split(&path).0.to_owned());
        self.followed.named.insert(number, written_target(&book).cloned());
        books[number as usize - 1] = Some(book);
        if held.is_none() {
            self.followed.made.insert(number);
        }
        if let Some(stamp) = stamp {
            self.followed.taken.insert(number, stamp);
        }
        self.set_external_books(books, &changed);
    }

    /// The workbook at `path` that isn't open, where the running macro or the person who enters a formula may read it.
    fn read_closed(&self, path: &str, number: Option<u32>) -> Option<HostState> {
        let reader = match READER.with_borrow(Clone::clone) {
            Some(reader) => reader,
            None if self.followed.by_person && !self.followed.by_agent => {
                let reader = self.open_register()?.0.runtime.get()?.upgrade()?.linked_files.borrow().clone()?;
                // A link that came with a file names a server that the person may never have heard of.
                let foreign = server(path).is_some_and(|server| {
                    !self::server(self.file_full_name()).is_some_and(|own| own.eq_ignore_ascii_case(server))
                });
                if foreign && number.is_some_and(|number| !self.followed.made.contains(&number)) {
                    let capability = crate::formula_policy::external_link_capability(path);
                    if !self.host.formula_policy.borrow_mut().decide_and_audit(capability, "ExternalLink", path.to_owned()) {
                        return None;
                    }
                }
                reader
            }
            None => return None,
        };
        HostState::open(Arc::new(crate::MemorySource::new(reader(path)?)), &crate::OpenPolicy::default(), crate::HostOptions::default()).ok()
    }

    /// Whether the edits that follow are an agent's.
    pub fn set_agent_edits(&mut self, agent: bool) {
        self.followed.by_agent = agent;
    }

    /// What to tell the person about the closed workbook that the formulas they entered name and that could not be read.
    pub fn take_unread_link(&mut self) -> Option<String> {
        let name = self.followed.unread.take()?;
        Some(format!("Open {name} to get its values. Until then, cells that need them show #REF!."))
    }

    /// Gives the cells of closed workbooks that the formulas of `edits` read, and that nothing is known of, #REF! for a value:
    /// what a link does not hold would read as an empty cell. They get their values once the workbook is open.
    pub(crate) fn mark_unread(&mut self, edits: &[crate::CellEdit]) {
        let definitions = self.host.model.definitions();
        let partial = |book: &ExternalBook| !book.whole || book.sheets.iter().any(|sheet| sheet.refresh_error);
        if !definitions.external_books().any(|(_, book)| partial(book)) {
            return;
        }
        let Some(corner) = self.host.model.sheets().first().and_then(|sheet| CellKey::new(sheet.id(), 1, 1).ok()) else { return };
        let mut formulas = Vec::new();
        for edit in edits {
            match edit {
                crate::CellEdit::Set { at, input: CellInput::Formula(formula) } => formulas.push((*at, formula.text().to_string_lossy())),
                crate::CellEdit::SetArray { array, formula } => formulas.push((array.anchor(), formula.text().to_string_lossy())),
                crate::CellEdit::SetName { formula: Some(formula), .. } => formulas.push((corner, formula.clone())),
                crate::CellEdit::RestoreNames(names) => {
                    formulas.extend(names.iter().flat_map(|name| &name.records).map(|record| (corner, record.definition.formula.clone())));
                }
                _ => {}
            }
        }
        if !definitions.names().iter().any(|name| name.formula.contains('[')) {
            formulas.retain(|(_, text)| {
                let text = format!("={}", text.trim_start_matches('='));
                text.contains('[')
                    && !(calc_fml::array_form::numbered_books(&text).is_empty() && calc_fml::array_form::named_books(&text).is_empty())
            });
        }
        if formulas.is_empty() {
            return;
        }
        let bindings = self.host.user_function_bindings();
        let mut needed: Vec<GridArea> = formulas
            .iter()
            .flat_map(|(at, text)| calc_engine::DetachedFormula::link_areas_of(&self.host.model, text, *at, Some(&bindings)))
            .collect();
        needed.sort_unstable_by_key(|area| (area.first(), area.last()));
        needed.dedup();
        // One that a name brings in was not looked at yet.
        let mut sheets: Vec<SheetId> = needed.iter().map(|area| area.sheet()).collect();
        sheets.dedup();
        for id in sheets {
            let found = self.host.model.definitions().external_books().find_map(|(number, book)| {
                let sheet = book.sheets.iter().find(|sheet| sheet.id == Some(id))?;
                (!(book.whole && sheet.cached) || sheet.refresh_error).then(|| (number, sheet.name.clone()))
            });
            if let Some((number, name)) = found {
                self.link_sheet(number, &name);
            }
        }
        let mut known = None;
        let mut books = self.host.model.definitions().all_external_books().to_vec();
        let mut marked = false;
        for book in books.iter_mut().flatten().filter(|book| partial(book)) {
            let whole = book.whole;
            let mut unread = false;
            for sheet in &mut book.sheets {
                let Some(id) = sheet.id else { continue };
                let needed: Vec<_> = needed.iter().filter(|area| area.sheet() == id).collect();
                if needed.is_empty() {
                    continue;
                }
                if !sheet.cached {
                    (sheet.cached, sheet.refresh_error, marked) = (true, true, true);
                }
                if sheet.refresh_error {
                    unread = true;
                    continue;
                }
                if whole {
                    continue;
                }
                let missing = |sheet: &ExternalSheet, area: &GridArea| {
                    let corners = (area.first().row(), area.last().row(), area.first().column(), area.last().column());
                    sheet.cells.range((corners.0, 0)..=(corners.1, u32::MAX)).any(|(at, value)| {
                        (corners.2..=corners.3).contains(&at.1) && *value == CachedValue::Error(calc_value::WorksheetErrorCode::Ref)
                    })
                };
                // A large area in which cells are marked was not read before.
                let known: Vec<&GridArea> = known
                    .get_or_insert_with(|| areas_to_take(&self.host))
                    .iter()
                    .filter(|area| area.sheet() == id && !(area.cell_count() > MARKED && missing(sheet, area)))
                    .collect();
                let mut marks = Vec::new();
                for area in &needed {
                    if known.iter().any(|known| known.contains(area.first()) && known.contains(area.last())) {
                        continue;
                    }
                    let near: Vec<_> = known.iter().filter(|known| overlaps(known, area)).collect();
                    let cells = (area.first().row()..=area.last().row())
                        .flat_map(|row| (area.first().column()..=area.last().column()).map(move |column| (row, column)));
                    let unknown = cells.filter(|at| {
                        !(sheet.cells.contains_key(at) || sheet.blanks.contains(at) || sheet.unsupported.contains(at))
                            && !CellKey::new(id, at.0, at.1).is_ok_and(|at| near.iter().any(|known| known.contains(at)))
                    });
                    marks.extend(unknown.take(MARKED as usize));
                }
                unread |= !marks.is_empty() || needed.iter().any(|area| missing(sheet, area));
                marked |= !marks.is_empty();
                sheet.cells.extend(marks.into_iter().map(|at| (at, CachedValue::Error(calc_value::WorksheetErrorCode::Ref))));
            }
            if unread && self.followed.by_person {
                self.followed.unread = book.file_name.clone().or_else(|| written_target(book).map(|target| split(target).1.to_owned()));
            }
        }
        if marked {
            self.set_external_books(books, &BTreeSet::new());
        }
    }

    /// The sheets of the workbook at `path` as another open workbook's link to it holds them, when it has the one that is
    /// named `sheet`.
    fn sheets_known_beside(&mut self, path: &str, sheet: &str) -> Vec<ExternalSheet> {
        let known = self.open_beside().iter().find_map(|open| {
            open.look(|source| {
                let own = source.file_full_name();
                let known = source.host.model.definitions().external_books().map(|(_, book)| book).find(|book| {
                    let target = book.target.as_deref().or(book.absolute_target.as_deref());
                    target.and_then(|target| full_path(target, own)).is_some_and(|full| workbook_names_equal(&full, path))
                        && book.sheets.iter().any(|held| held.cached && same_name(&held.name, sheet))
                });
                known.map(|book| book.sheets.clone())
            }).flatten()
        });
        let known = known.unwrap_or_default();
        known.into_iter().map(|held| ExternalSheet { id: self.host.sheet_ids.issue().ok(), ..held }).collect()
    }

    /// The sheets of a link to `source`, with all values of the one that is named `sheet` and of those that the link holds a
    /// part of; none when it has no such sheet.
    fn link_sheets(&mut self, held: Option<u32>, books: &[Option<ExternalBook>], source: &HostState, sheet: &str) -> Vec<ExternalSheet> {
        let mut sheets = held.and_then(|number| books[number as usize - 1].as_ref()).map(|book| book.sheets.clone()).unwrap_or_default();
        for own in source.model().sheets() {
            let name = own.name().text().to_string_lossy();
            if !sheets.iter().any(|sheet| same_name(&sheet.name, &name)) {
                sheets.push(new_sheet(name, self.host.sheet_ids.issue().ok()));
            }
        }
        let whole = held.and_then(|number| books[number as usize - 1].as_ref()).is_some_and(|book| book.whole);
        let mut found = false;
        for own in &mut sheets {
            let named = same_name(&own.name, sheet);
            if !named && (whole || !own.cached) {
                continue;
            }
            let book = ExternalBook { sheets: vec![ExternalSheet { cached: true, ..own.clone() }], whole: true, ..ExternalBook::default() };
            let filled = taken(&book, &[], source).pop().expect("one sheet");
            if !filled.refresh_error {
                *own = filled;
                found |= named;
            }
        }
        if found { sheets } else { Vec::new() }
    }

    /// Whether an open workbook that this one is linked to changed since its values were taken, or one was opened or closed.
    pub fn links_behind(&self) -> bool {
        if self.host.model.definitions().external_books().next().is_none() {
            return false;
        }
        let mut books = self.host.model.definitions().external_books();
        // Of a workbook that isn't open, or that this one may not read, there is nothing to take in.
        if books.any(|(number, book)| {
            self.followed.taken.contains_key(&number) && (self.followed.positions.behind(number, book) || !self.names_as_then(number, book))
        }) {
            return true;
        }
        let open = self.open_beside();
        open.len() != self.followed.open.len()
            || open.iter().zip(&self.followed.open).any(|(open, (held, name))| {
                open.id != *held
                    || open.look(|session| {
                        session.file_full_name() != name
                            || self.followed.taken.values().any(|(source, revision, results)| {
                                *source == open.id && (*revision, *results) != (session.host.revision(), session.host.engine.result_view())
                            })
                    }) == Some(true)
            })
    }

    /// Whether the link names the workbook that it named when its values were taken.
    fn names_as_then(&self, number: u32, book: &ExternalBook) -> bool {
        self.followed.named.get(&number).is_some_and(|named| named.as_ref() == written_target(book))
    }

    /// Gives each link the folder of its workbook, which formulas show while that one is closed.
    pub(crate) fn place_links(&mut self) {
        let mut books = self.host.model.definitions().all_external_books().to_vec();
        let mut placed = false;
        for (index, book) in books.iter_mut().enumerate() {
            let Some(book) = book.as_mut().filter(|book| book.folder.is_none()) else { continue };
            let target = book.target.as_deref().or(book.absolute_target.as_deref());
            let path = target.and_then(|target| full_path(target, self.file_full_name()));
            if let Some(path) = path.filter(|_| !self.followed.taken.contains_key(&(index as u32 + 1))) {
                book.folder = Some(split(&path).0.to_owned());
                placed = true;
            }
        }
        if placed {
            self.set_external_books(books, &BTreeSet::new());
        }
    }

    /// Takes in what the open workbooks that this one is linked to show since the last time. Whether values changed, so that
    /// formulas wait for a calculation.
    pub fn follow_links(&mut self) -> bool {
        if self.host.model.definitions().external_books().next().is_none() {
            return false;
        }
        let own = self.file_full_name().to_owned();
        let open = self.open_beside();
        let names = |open: &OpenBook| (open.id, open.look(|session| session.file_full_name().to_owned()).unwrap_or_default());
        self.followed.open = open.iter().map(names).collect();
        let mut books = self.host.model.definitions().all_external_books().to_vec();
        let mut changed = BTreeSet::new();
        let mut differs = false;
        let mut areas = None;
        let mut rewritten = false;
        self.followed.positions.come_to.clear();
        for (index, book) in books.iter_mut().enumerate() {
            let Some(book) = book else { continue };
            let number = index as u32 + 1;
            let Some(target) = book.target.clone().or_else(|| book.absolute_target.clone()) else { continue };
            let before = self.followed.taken.get(&number).copied();
            let path = full_path(&target, &own).unwrap_or(target);
            // The workbook it came from may have another name now, unless the link was given another workbook.
            let same = self.names_as_then(number, book);
            // Another one can have that name since, and stand before it in the list.
            let source = open.iter().find(|open| before.is_some_and(|(held, ..)| same && held == open.id)).or_else(|| {
                open.iter().find(|open| open.look(|session| workbook_names_equal(session.file_full_name(), &path)) == Some(true))
            });
            let Some(open) = source else {
                self.followed.taken.remove(&number);
                let folder = Some(split(&path).0.to_owned());
                if book.folder != folder {
                    book.folder = folder;
                    differs = true;
                }
                continue;
            };
            open.look(|source| {
                if !workbook_names_equal(source.file_full_name(), &path) {
                    // It was saved under another name since.
                    book.target = Some(address(source.file_full_name()));
                    book.absolute_target = None;
                    book.file_name = Some(split(source.file_full_name()).1.to_owned());
                    differs = true;
                }
                self.followed.named.insert(number, written_target(book).cloned());
                if book.folder.take().is_some() {
                    differs = true;
                }
                let stamp = (open.id, source.host.revision(), source.host.engine.result_view());
                if before == Some(stamp) && !self.followed.positions.behind(number, book) {
                    return;
                }
                if before.is_none() && !self.followed.made.contains(&number) {
                    let subject = path.clone();
                    if !self.host.formula_policy.borrow_mut().decide_open_workbook(subject) {
                        return;
                    }
                }
                if self.follow_positions(number, book, open.id, &source.host) {
                    rewritten = true;
                    areas = None;
                }
                differs = true;
                let areas = areas.get_or_insert_with(|| areas_to_take(&self.host));
                let sheets = taken(book, areas, &source.host);
                for (old, new) in book.sheets.iter().zip(&sheets) {
                    if old != new {
                        changed.extend(new.id);
                    }
                }
                book.sheets = sheets;
                self.followed.taken.insert(number, stamp);
            });
        }
        if differs || !changed.is_empty() {
            self.set_external_books(books, &changed);
        }
        rewritten || !changed.is_empty()
    }

    /// Reads the linked workbooks again whose full path is `wanted`, from the open one or else with `read`. `None` when there
    /// is no such link, or one of them cannot be read. With `other` the links are to that workbook from now on.
    pub(crate) fn refresh_links(&mut self, wanted: &dyn Fn(&str) -> bool, other: Option<&str>, read: FileReader<'_>) -> Option<()> {
        let own = self.file_full_name().to_owned();
        let open = self.open_beside();
        let mut books = self.host.model.definitions().all_external_books().to_vec();
        let areas = areas_to_take(&self.host);
        let mut changed = BTreeSet::new();
        let mut found = false;
        for book in books.iter_mut().flatten() {
            let targets = [book.target.as_deref(), book.absolute_target.as_deref()];
            let Some(path) = targets.into_iter().flatten().filter_map(|target| full_path(target, &own)).find(|path| wanted(path)) else { continue };
            found = true;
            let path = other.map_or(path, str::to_owned);
            let source = open.iter().find(|open| open.look(|session| workbook_names_equal(session.file_full_name(), &path)) == Some(true));
            let sheets = match source {
                Some(open) => open.look(|source| taken(book, &areas, &source.host))?,
                None => {
                    let source = Arc::new(crate::MemorySource::new(read(&path)?));
                    taken(book, &areas, &HostState::open(source, &crate::OpenPolicy::default(), crate::HostOptions::default()).ok()?)
                }
            };
            changed.extend(sheets.iter().filter_map(|sheet| sheet.id));
            book.sheets = sheets;
            if other.is_some() {
                book.target = Some(address(&path));
                book.absolute_target = None;
                book.file_name = Some(split(&path).1.to_owned());
            }
        }
        self.followed.open.clear();
        found.then(|| self.set_external_books(books, &changed))
    }
}

impl HostSession {
    /// Makes one link of those that go to the workbook at `path` by now: Excel leaves one (16.0.20729, 1 January 2027).
    pub(crate) fn join_links(&mut self, path: &str) -> Option<crate::IntentReceipt> {
        let own = self.file_full_name().to_owned();
        let mut books = self.host.model.definitions().all_external_books().to_vec();
        let broken = self.host.settings.broken_links.clone();
        let goes_there = |book: &ExternalBook| {
            written_target(book).and_then(|target| full_path(target, &own)).is_some_and(|full| workbook_names_equal(&full, path))
        };
        let numbers: Vec<u32> = (1..).zip(&books)
            .filter(|(number, book)| !broken.contains(number) && book.as_ref().is_some_and(goes_there))
            .map(|(number, _)| number).collect();
        let (&kept, gone) = numbers.split_first().filter(|(_, gone)| !gone.is_empty())?;
        let mut whole = books[kept as usize - 1].clone().expect("a link");
        for number in gone {
            let other = books[*number as usize - 1].as_ref().expect("a link");
            for sheet in &other.sheets {
                match whole.sheets.iter_mut().find(|held| same_name(&held.name, &sheet.name)) {
                    Some(held) if held.cached && sheet.cached && !held.refresh_error && !sheet.refresh_error => {
                        for (at, value) in &sheet.cells {
                            held.cells.entry(*at).or_insert_with(|| value.clone());
                        }
                        held.blanks.extend(&sheet.blanks);
                        held.unsupported.extend(&sheet.unsupported);
                    }
                    Some(held) if sheet.cached && (!held.cached || held.refresh_error) => *held = ExternalSheet { id: held.id, ..sheet.clone() },
                    Some(_) => {}
                    None => whole.sheets.push(ExternalSheet { id: self.host.sheet_ids.issue().ok(), ..sheet.clone() }),
                }
            }
            for name in &other.defined_names {
                // A name of one worksheet says which by its place in the list.
                let sheet = name.sheet.and_then(|sheet| {
                    let sheet = other.sheets.get(sheet)?;
                    whole.sheets.iter().position(|held| same_name(&held.name, &sheet.name))
                });
                if !whole.defined_names.iter().any(|held| held.sheet == sheet && same_name(&held.name, &name.name)) {
                    whole.defined_names.push(calc_doc_model::ExternalName { sheet, ..name.clone() });
                }
            }
            whole.whole &= other.whole;
        }
        let changed = whole.sheets.iter().filter_map(|sheet| sheet.id).collect();
        books[kept as usize - 1] = Some(whole);
        self.set_external_books(books, &changed);
        let edits = crate::between_books::links_join(&self.host, gone, kept);
        let gone = gone.to_vec();
        let receipt = self.dispatch_from(crate::CommandIngress::Automation, SkinIntent::Edit { edits });
        if receipt.error.is_none() {
            self.change_book_settings(|settings| settings.broken_links.extend(&gone));
        }
        Some(receipt)
    }
}

/// The workbook as a file gets it: a link that holds whole sheets keeps what formulas read and what the file says already. The
/// session goes on with the whole ones, for what is entered once the other workbook is closed.
pub(crate) fn to_save(host: &HostState) -> Arc<calc_doc_model::ModelRoot> {
    let definitions = host.model.definitions();
    if !definitions.external_books().any(|(_, book)| book.whole) {
        return host.model.clone();
    }
    let areas = areas_to_take(host);
    let mut books = definitions.all_external_books().to_vec();
    for (index, book) in books.iter_mut().enumerate() {
        let Some(book) = book.as_mut().filter(|book| book.whole) else { continue };
        let file = host.loaded.model().definitions().external_book(index as u32 + 1);
        for sheet in &mut book.sheets {
            let Some(id) = sheet.id else { continue };
            let read: Vec<_> = areas.iter().filter(|area| area.sheet() == id).collect();
            let had = file.and_then(|file| file.sheets.iter().find(|held| held.cached && held.id == Some(id)));
            sheet.cells.retain(|at, value| {
                had.is_some_and(|had| had.cells.get(at) == Some(&*value))
                    || CellKey::new(id, at.0, at.1).is_ok_and(|at| read.iter().any(|area| area.contains(at)))
            });
            sheet.unsupported.retain(|at| CellKey::new(id, at.0, at.1).is_ok_and(|at| read.iter().any(|area| area.contains(at))));
            sheet.cached &= !read.is_empty() || had.is_some();
        }
    }
    host.model.with_external_books(books)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_paths_of_links() {
        for (target, own, path) in [
            ("file:///C:\\Data\\a b.xlsx", "D:\\x\\y.xlsx", Some("C:\\Data\\a b.xlsx")),
            ("file:///C:/Data/a%20b.xlsx", "D:\\x\\y.xlsx", Some("C:\\Data\\a b.xlsx")),
            ("Prices.xlsx", "D:\\x\\y.xlsx", Some("D:\\x\\Prices.xlsx")),
            ("../z/Prices.xlsx", "D:\\x\\y.xlsx", Some("D:\\z\\Prices.xlsx")),
            ("/Work/p.xlsx", "D:\\x\\y.xlsx", Some("D:\\Work\\p.xlsx")),
            ("Prices.xlsx", "/home/me/y.xlsx", Some("/home/me/Prices.xlsx")),
            ("file:///home/me/p.xlsx", "/home/me/y.xlsx", Some("/home/me/p.xlsx")),
            ("Prices.xlsx", "Book1", None),
            ("/home/me/p.xlsx", "Book1", Some("/home/me/p.xlsx")),
            ("file:///home/me/p.xlsx", "Book1", Some("/home/me/p.xlsx")),
            ("https://example.com/p.xlsx", "D:\\x\\y.xlsx", None),
        ] {
            assert_eq!(full_path(target, own).as_deref(), path, "{target} in {own}");
        }
    }
}
