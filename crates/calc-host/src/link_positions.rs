//! Links follow what moves in another open workbook: a sheet renamed there, rows, columns and cells inserted, deleted or
//! moved (Excel 16.0.20729, 26 December 2026, dc-c2k3y). `ExternalBook::positions` names the state of that workbook for
//! which the formulas of this one are written, so that a revision brought back by Undo follows from where it stood.
use crate::{CellEdit, HostSession, HostState};
use calc_doc_model::{CellInput, ExternalBook, FormulaText, ModelRoot, NameScope};
use calc_fml::reference::{ExternalBookRef, StructuralEdit, WrittenQualifier};
use calc_value::{CellKey, ExcelText, GridArea, SheetId, workbook_names_equal};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Where the cells of an open workbook had come, and what its sheets were called.
#[derive(Clone, Debug)]
pub(crate) struct Position {
    /// The open workbook.
    workbook: u64,
    moves: Vec<StructuralEdit>,
    sheets: Vec<(SheetId, String)>,
}

/// The states that links were written for, and the last one of each link.
#[derive(Debug, Default)]
pub(crate) struct Positions {
    held: BTreeMap<u64, Rc<Position>>,
    last: BTreeMap<u32, u64>,
}

impl Positions {
    fn of(&self, positions: u64) -> Option<&Rc<Position>> {
        self.held.get(&positions)
    }

    /// Whether the link `number` of a revision that Undo brought back is behind its workbook.
    pub(crate) fn behind(&self, number: u32, book: &ExternalBook) -> bool {
        self.last.get(&number).is_some_and(|last| *last != book.positions)
    }

    /// The link is written for the workbook as it is now. Gives the state's number.
    fn set(&mut self, number: u32, position: Rc<Position>) -> u64 {
        let next = self.held.last_key_value().map_or(1, |(last, _)| last + 1);
        self.held.insert(next, position);
        self.last.insert(number, next);
        next
    }
}

/// How the references of one link are written for the state of its workbook now.
struct Way {
    number: u32,
    moves: Vec<StructuralEdit>,
    /// The sheets that have another name, from the old one to the new.
    renamed: Vec<(String, String)>,
}

impl Way {
    fn between(number: u32, book: &ExternalBook, from: &Position, to: &Position) -> Self {
        let own = |sheet: SheetId| {
            let (_, name) = from.sheets.iter().find(|(id, _)| *id == sheet)?;
            let held = book.sheets.iter().find(|held| workbook_names_equal(&held.name, name))?;
            Some((held.id?, format!("[{number}]{}", held.name)))
        };
        let moves = crate::command::moves_between(&from.moves, &to.moves);
        let moves = moves.into_iter().filter_map(|change| in_link(change, &own)).collect();
        let renamed = from.sheets.iter().filter_map(|(id, old)| {
            let (_, new) = to.sheets.iter().find(|(held, _)| held == id)?;
            (old != new).then(|| (old.clone(), new.clone()))
        });
        Self { number, moves, renamed: renamed.collect() }
    }

    fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.renamed.is_empty()
    }

    fn names(&self, model: &ModelRoot, written: &WrittenQualifier) -> bool {
        match &written.book {
            Some(ExternalBookRef::Number(number)) => *number == self.number,
            Some(ExternalBookRef::File(name)) => model.definitions().external_book_named(name) == Some(self.number),
            None => false,
        }
    }

    /// A qualifier with the names that the sheets have now.
    fn qualified(&self, model: &ModelRoot, written: &WrittenQualifier) -> String {
        let book = match &written.book {
            Some(ExternalBookRef::Number(number)) => Some(number.to_string()),
            Some(ExternalBookRef::File(name)) => Some(name.clone()),
            None => None,
        };
        let now = |name: &String| {
            let renamed = self.renamed.iter().find(|(old, _)| workbook_names_equal(old, name));
            renamed.filter(|_| self.names(model, written)).map_or_else(|| name.clone(), |(_, new)| new.clone())
        };
        WrittenQualifier { sheet: now(&written.sheet), last: written.last.as_ref().map(now), ..written.clone() }.written(book.as_deref())
    }

    /// The formula in the cell `at` as it reads the same cells now; `None` when it stays as it is.
    fn formula(&self, model: &ModelRoot, formula: &FormulaText, at: CellKey) -> Option<FormulaText> {
        if !formula.text().utf16_code_units().contains(&u16::from(b'[')) {
            return None;
        }
        let mut next = None;
        for change in &self.moves {
            next = calc_engine::move_references(model, next.as_ref().unwrap_or(formula), at, change).or(next);
        }
        if !self.renamed.is_empty() {
            let qualify = |written: &WrittenQualifier| self.qualified(model, written);
            next = calc_engine::formula_for_workbook(model, next.as_ref().unwrap_or(formula), at, None, &qualify).or(next);
        }
        next.filter(|next| next != formula)
    }

    /// The same for what a name refers to.
    fn name(&self, model: &ModelRoot, formula: &str, scope: NameScope) -> Option<String> {
        if !formula.contains('[') {
            return None;
        }
        let mut next = None;
        for change in &self.moves {
            next = calc_engine::move_name(model, next.as_deref().unwrap_or(formula), scope, change).or(next);
        }
        if !self.renamed.is_empty() {
            let qualify = |written: &WrittenQualifier| self.qualified(model, written);
            next = calc_engine::name_for_workbook(model, next.as_deref().unwrap_or(formula), scope, None, &qualify).or(next);
        }
        next.filter(|next| next != formula)
    }

    fn edit(&self, model: &ModelRoot, edit: &mut CellEdit) {
        match edit {
            CellEdit::Set { at, input: CellInput::Formula(formula) } => {
                if let Some(next) = self.formula(model, formula, *at) {
                    *formula = next;
                }
            }
            CellEdit::SetArray { array, formula } => {
                if let Some(next) = self.formula(model, formula, array.anchor()) {
                    *formula = next;
                }
            }
            CellEdit::SetName { scope, formula: Some(formula), .. } => {
                if let Some(next) = self.name(model, formula, *scope) {
                    *formula = next;
                }
            }
            _ => {}
        }
    }

    /// What changes in the workbook `host`.
    fn edits(&self, host: &HostState) -> Vec<CellEdit> {
        let model = host.model();
        let mut edits = Vec::new();
        for sheet in model.sheets() {
            for (at, input) in model.sheet_cells(sheet.id()).into_iter().flatten() {
                let CellInput::Formula(formula) = input else { continue };
                let Some(formula) = self.formula(model, formula, at) else { continue };
                edits.push(match model.definitions().array_containing(at).filter(|array| array.anchor() == at) {
                    Some(array) => CellEdit::SetArray { array: *array, formula },
                    None => CellEdit::Set { at, input: CellInput::Formula(formula) },
                });
            }
        }
        for name in model.definitions().names() {
            if let Some(formula) = self.name(model, &name.formula, name.scope) {
                edits.push(CellEdit::SetName { name: name.name.clone(), scope: name.scope, formula: Some(formula) });
            }
        }
        edits
    }
}

/// `change` of the other workbook in terms of the sheets that the link knows by `own`.
fn in_link(change: StructuralEdit, own: &dyn Fn(SheetId) -> Option<(SheetId, String)>) -> Option<StructuralEdit> {
    let cell = |at: CellKey| CellKey::new(own(at.sheet())?.0, at.row(), at.column()).ok();
    let area = |area: GridArea| GridArea::new(cell(area.first())?, cell(area.last())?).ok();
    Some(match change {
        StructuralEdit::Insert { sheet, axis, first, count } => StructuralEdit::Insert { sheet: own(sheet)?.0, axis, first, count },
        StructuralEdit::Delete { sheet, axis, first, count } => StructuralEdit::Delete { sheet: own(sheet)?.0, axis, first, count },
        StructuralEdit::ShiftCells { area: cells, down, insert } => StructuralEdit::ShiftCells { area: area(cells)?, down, insert },
        StructuralEdit::MoveCells { area: cells, to, .. } => StructuralEdit::MoveCells {
            source_name: own(cells.sheet())?.1,
            target_name: own(to.sheet())?.1,
            area: area(cells)?,
            to: cell(to)?,
        },
        // A sheet that was moved keeps its cells and its name; a link to a deleted one reads #REF! by its name.
        _ => return None,
    })
}

/// The state of the open workbook `id`.
fn position(id: u64, source: &HostState) -> Position {
    let sheets = source.model().sheets().iter().map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy())).collect();
    Position { workbook: id, moves: source.moves.clone(), sheets }
}

impl HostSession {
    /// Writes what this workbook reads through the link `number` for the state of the open workbook `id` now, before its
    /// values are taken in. Whether formulas changed. The steps of Undo are written for it too.
    pub(crate) fn follow_positions(&mut self, number: u32, book: &mut ExternalBook, id: u64, source: &HostState) -> bool {
        let positions = &self.followed.positions;
        let was = positions.of(book.positions).cloned();
        let last = positions.last.get(&number).and_then(|last| positions.of(*last)).cloned();
        let same = |held: &Position| {
            held.workbook == id && held.moves == source.moves && held.sheets.len() == source.model().sheets().len()
                && source.model().sheets().iter().zip(&held.sheets).all(|(sheet, (held, name))| sheet.id() == *held && sheet.name().text().to_string_lossy() == *name)
        };
        if was.as_deref().is_some_and(same) {
            return false;
        }
        let current = position(id, source);
        let was = was.map(|was| self.with_sheets_moved_to(number, book, was, &current));
        let now = match last.clone().filter(|last| same(last)) {
            // Undo brought back a revision from before the workbook changed.
            Some(_) => {
                let last = self.followed.positions.last[&number];
                let now = self.followed.positions.held[&last].clone();
                let edits = self.positions_edits(number, book, was.as_deref(), &now);
                book.positions = last;
                return edits;
            }
            None => Rc::new(current),
        };
        if let Some(last) = last.filter(|last| last.workbook == id) {
            let last = self.with_sheets_moved_to(number, book, last, &now);
            let way = Way::between(number, book, &last, &now);
            if !way.is_empty() {
                let model = self.host.model.clone();
                self.history.rewrite(&mut |edit| way.edit(&model, edit));
            }
        }
        let changed = self.positions_edits(number, book, was.as_deref(), &now);
        book.positions = self.followed.positions.set(number, now);
        changed
    }

    /// `from` with the sheets that cells moved to or from until `to`, which may have been added since, and the link `book` with
    /// them too.
    fn with_sheets_moved_to(&mut self, number: u32, book: &mut ExternalBook, from: Rc<Position>, to: &Position) -> Rc<Position> {
        if from.workbook != to.workbook {
            return from;
        }
        let mut next = Position::clone(&from);
        let mut learned = false;
        for change in crate::command::moves_between(&from.moves, &to.moves) {
            let StructuralEdit::MoveCells { area, to: target, .. } = change else { continue };
            for sheet in [area.sheet(), target.sheet()] {
                let known = |sheets: &[(SheetId, String)]| sheets.iter().find(|(id, _)| *id == sheet).map(|(_, name)| name.clone());
                let name = match known(&next.sheets) {
                    Some(name) => name,
                    None => {
                        let Some(name) = known(&to.sheets) else { continue };
                        // Another sheet may have had this name. Then it gets it with the other new names.
                        let had = |name: &str| next.sheets.iter().any(|(_, held)| workbook_names_equal(held, name));
                        let free = (2u32..).map(|count| format!("{name} ({count})"));
                        let name = std::iter::once(name.clone()).chain(free).find(|name| !had(name)).expect("a free name");
                        next.sheets.push((sheet, name.clone()));
                        name
                    }
                };
                if !book.sheets.iter().any(|held| workbook_names_equal(&held.name, &name)) {
                    book.sheets.push(crate::linked_books::new_sheet(name, self.host.sheet_ids.issue().ok()));
                    learned = true;
                }
            }
        }
        if learned {
            // The formulas find the sheets by their names.
            self.set_link(number, book);
        }
        Rc::new(next)
    }

    fn set_link(&mut self, number: u32, book: &ExternalBook) {
        let mut books = self.host.model().definitions().all_external_books().to_vec();
        books[number as usize - 1] = Some(book.clone());
        self.set_external_books(books, &BTreeSet::new());
    }

    fn positions_edits(&mut self, number: u32, book: &mut ExternalBook, was: Option<&Position>, now: &Position) -> bool {
        let Some(was) = was.filter(|was| was.workbook == now.workbook) else { return false };
        let way = Way::between(number, book, was, now);
        if way.is_empty() {
            return false;
        }
        let edits = way.edits(&self.host);
        for sheet in &mut book.sheets {
            if let Some((_, new)) = way.renamed.iter().find(|(old, _)| workbook_names_equal(old, &sheet.name)) {
                sheet.name.clone_from(new);
            }
        }
        if !way.renamed.is_empty() {
            // The formulas find the sheets by their new names.
            self.set_link(number, book);
        }
        !edits.is_empty() && self.commit_unrecorded(&edits)
    }

    /// The state that a link made now is written for.
    pub(crate) fn position_now(&mut self, number: u32, book: &mut ExternalBook, id: u64, source: &HostState) {
        let now = Rc::new(position(id, source));
        book.positions = self.followed.positions.set(number, now);
    }
}
