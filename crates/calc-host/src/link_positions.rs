//! Links follow what moves in another open workbook: a sheet renamed there, rows, columns and cells inserted, deleted or
//! moved (Excel 16.0.20729, 26 December 2026, dc-c2k3y). `ExternalBook::positions` names the state of that workbook for
//! which the formulas of this one are written, so that a revision brought back by Undo follows from where it stood.
use crate::{CellEdit, HostSession, HostState};
use calc_doc_model::{CellInput, Chart, ExternalBook, FormControl, FormulaText, ModelRoot, NameScope};
use calc_fml::reference::{ExternalBookRef, StructuralEdit, WrittenQualifier};
use calc_value::{CellKey, ExcelText, GridArea, SheetId, workbook_names_equal};
use std::collections::{BTreeMap, BTreeSet, HashMap};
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
    /// The links that the look under way has come to, with the states that the formulas are written for since.
    pub(crate) come_to: BTreeMap<u32, u64>,
    origins: HashMap<Place, Vec<Origin>>,
}

/// A formula or name as it was written for an earlier state of the workbooks that it reads. Once a row is deleted there,
/// what follows from it no longer tells where the row was, so when Undo brings the row back the formula is written
/// anew from here.
#[derive(Debug)]
struct Origin {
    /// The states of all the links that it reads.
    positions: BTreeMap<u32, Rc<Position>>,
    formula: FormulaText,
    /// What it became. When the place holds something else, a person or program changed it since.
    now: FormulaText,
    /// What had moved in this workbook when the place, `formula` and `now` were written down.
    own: Rc<Vec<StructuralEdit>>,
}

impl Origin {
    /// The same after `moves` of this workbook, with its place then; `None` once the place is gone.
    fn moved(&self, place: &Place, model: &ModelRoot, moves: &[StructuralEdit], own: &Rc<Vec<StructuralEdit>>) -> Option<(Place, Self)> {
        let (mut place, mut formula, mut now) = (place.clone(), self.formula.clone(), self.now.clone());
        for change in moves {
            for text in [&mut formula, &mut now] {
                *text = place.moved_text(model, text, change).unwrap_or_else(|| text.clone());
            }
            if let Place::Cell(at) = &mut place {
                *at = change.cell(*at)?;
            }
        }
        Some((place, Self { positions: self.positions.clone(), formula, now, own: own.clone() }))
    }
}

/// The most formulas that are kept for that. With more, those of the oldest states are dropped.
const MOST_ORIGINS: usize = 100_000;

/// What holds a formula that reads another workbook.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    Cell(CellKey),
    Name(String, NameScope),
    /// A formula of the chart with this part, by its place among [`calc_doc_model::Chart::formulas`].
    Chart(SheetId, String, usize),
    /// The cell that a form control is linked to, or with `true` the cells of its list.
    Control(SheetId, u32, bool),
}

impl Place {
    fn formula(&self, model: &ModelRoot) -> Option<FormulaText> {
        match self {
            Self::Cell(at) => match model.cell(*at)? {
                CellInput::Formula(formula) => Some(formula.clone()),
                _ => None,
            },
            Self::Name(name, scope) => {
                let held = model.definitions().names().iter().find(|held| held.name == *name && held.scope == *scope)?;
                text_of(&held.formula)
            }
            Self::Chart(sheet, part, at) => {
                let chart = model.definitions().charts(*sheet).iter().find(|chart| chart.part == *part)?;
                text_of(chart.formulas().nth(*at)?)
            }
            Self::Control(sheet, id, range) => {
                let control = model.definitions().controls(*sheet).iter().find(|control| control.id == *id)?;
                text_of((if *range { &control.range } else { &control.link }).as_deref()?)
            }
        }
    }

    /// Its text after cells of this workbook moved; `None` when it stays as it is.
    fn moved_text(&self, model: &ModelRoot, formula: &FormulaText, change: &StructuralEdit) -> Option<FormulaText> {
        let scope = match self {
            Self::Cell(at) => return calc_engine::move_references(model, formula, *at, change),
            Self::Name(_, scope) => *scope,
            Self::Chart(sheet, ..) | Self::Control(sheet, ..) => NameScope::Sheet(*sheet),
        };
        text_of(&calc_engine::move_name(model, &formula.text().to_string_lossy(), scope, change)?)
    }

    /// The formulas of `edit` that read other workbooks.
    fn all_of(edit: &CellEdit) -> Vec<(Self, FormulaText)> {
        let mut all = match edit {
            CellEdit::Set { at, input: CellInput::Formula(formula) } => vec![(Self::Cell(*at), formula.clone())],
            CellEdit::SetArray { array, formula } => vec![(Self::Cell(array.anchor()), formula.clone())],
            CellEdit::SetName { name, scope, formula: Some(formula) } if formula.contains('[') => {
                text_of(formula).map(|formula| (Self::Name(name.clone(), *scope), formula)).into_iter().collect()
            }
            CellEdit::Charts { sheet, charts } => charts.iter()
                .flat_map(|chart| chart.formulas().enumerate().map(move |(at, formula)| (chart, at, formula)))
                .filter(|(.., formula)| formula.contains('['))
                .filter_map(|(chart, at, formula)| Some((Self::Chart(*sheet, chart.part.clone(), at), text_of(formula)?)))
                .collect(),
            CellEdit::Controls { sheet, controls } => of_controls(*sheet, controls).collect(),
            _ => Vec::new(),
        };
        all.retain(|(_, formula)| formula.text().utf16_code_units().contains(&u16::from(b'[')));
        all
    }

    /// Writes `text` in `edit`, which has a formula here.
    fn put(&self, edit: &mut CellEdit, text: FormulaText) {
        match (self, edit) {
            (Self::Cell(_), CellEdit::Set { input: CellInput::Formula(formula), .. } | CellEdit::SetArray { formula, .. }) => *formula = text,
            (Self::Name(..), CellEdit::SetName { formula, .. }) => *formula = Some(text.text().to_string_lossy()),
            (Self::Chart(_, part, at), CellEdit::Charts { charts, .. }) => {
                let chart = charts.iter_mut().find(|chart| chart.part == *part);
                if let Some(held) = chart.and_then(|chart| chart.formulas_mut().nth(*at)) {
                    *held = text.text().to_string_lossy();
                }
            }
            (Self::Control(_, id, range), CellEdit::Controls { controls, .. }) => put_in_control(controls, *id, *range, &text),
            _ => {}
        }
    }
}

/// What the controls of a sheet read in other workbooks.
fn of_controls(sheet: SheetId, controls: &[FormControl]) -> impl Iterator<Item = (Place, FormulaText)> {
    controls.iter().flat_map(move |control| {
        [(&control.link, false), (&control.range, true)].into_iter().filter_map(move |(text, range)| {
            let text = text.as_deref().filter(|text| text.contains('['))?;
            Some((Place::Control(sheet, control.id, range), text_of(text)?))
        })
    })
}

fn put_in_control(controls: &mut [FormControl], id: u32, range: bool, text: &FormulaText) {
    if let Some(control) = controls.iter_mut().find(|control| control.id == id) {
        *(if range { &mut control.range } else { &mut control.link }) = Some(text.text().to_string_lossy());
    }
}

/// Whether the workbooks are the same and called their sheets so at `positions` and at `now`, and with `onward` whether
/// `now` comes after `positions` without anything undone.
fn follows(positions: &BTreeMap<u32, Rc<Position>>, now: &BTreeMap<u32, Rc<Position>>, onward: bool) -> bool {
    positions.iter().all(|(link, then)| {
        now.get(link).is_some_and(|now| {
            then.workbook == now.workbook && if onward { now.moves.starts_with(&then.moves) } else { then.sheets == now.sheets }
        })
    })
}

/// How late a state is.
fn steps_in(positions: &BTreeMap<u32, Rc<Position>>) -> usize {
    positions.values().map(|position| position.moves.len()).sum()
}

/// What `formula` in `place`, written for `positions`, is at `now`. `own` is the link that is changing, as it is known now.
fn rebuilt(
    model: &ModelRoot, positions: &BTreeMap<u32, Rc<Position>>, place: &Place, formula: &FormulaText, own: Option<(u32, &ExternalBook)>,
    now: &BTreeMap<u32, Rc<Position>>,
) -> FormulaText {
    let mut next = formula.clone();
    for (link, position) in positions {
        let held = own.filter(|(number, _)| number == link).map(|(_, book)| book);
        let Some(book) = held.or_else(|| model.definitions().external_book(*link)) else { continue };
        next = Way::between(*link, book, position, &now[link]).at(model, place, &next).unwrap_or(next);
    }
    next
}

/// The states of those links in `written` that `formula` reads, and of `number`.
fn states_read(model: &ModelRoot, formula: &FormulaText, number: u32, written: &BTreeMap<u32, Rc<Position>>) -> BTreeMap<u32, Rc<Position>> {
    let text = format!("={}", formula.text().to_string_lossy());
    let mut read: BTreeSet<u32> = calc_fml::array_form::numbered_books(&text).into_iter().map(|(link, _)| link).collect();
    read.extend(calc_fml::array_form::named_books(&text).iter().filter_map(|(_, file, _)| model.definitions().external_book_named(file)));
    read.insert(number);
    written.iter().filter(|(link, _)| read.contains(link)).map(|(link, position)| (*link, position.clone())).collect()
}

/// A formula in an edit of a step of Undo, as it was written for an earlier state of the workbooks that it reads. It is kept
/// where the change after it can't be taken back from the text alone.
#[derive(Clone, Debug)]
pub(crate) struct StepText {
    /// The edit: whether it is one of Redo, and its number there.
    edit: (bool, usize),
    place: Place,
    positions: BTreeMap<u32, Rc<Position>>,
    formula: FormulaText,
    now: FormulaText,
}

/// Has the formulas of `edit`, which is at `key` in its step, follow the link `number` from its state in `written` to that
/// in `next`.
fn rewrite_step(
    model: &ModelRoot, edit: &mut CellEdit, key: (bool, usize), texts: &mut Vec<StepText>, (number, book): (u32, &ExternalBook),
    written: &BTreeMap<u32, Rc<Position>>, next: &BTreeMap<u32, Rc<Position>>,
) {
    let way = Way::between(number, book, &written[&number], &next[&number]);
    for (place, formula) in Place::all_of(edit) {
        let own = |held: &StepText| held.edit == key && held.place == place;
        texts.retain(|held| !own(held) || held.now == formula && follows(&held.positions, written, false));
        let earlier = texts.iter().filter(|held| own(held) && held.positions.contains_key(&number) && follows(&held.positions, next, true));
        let after = match earlier.max_by_key(|held| steps_in(&held.positions)) {
            Some(held) => rebuilt(model, &held.positions, &place, &held.formula, Some((number, book)), next),
            None => way.at(model, &place, &formula).unwrap_or_else(|| formula.clone()),
        };
        if after == formula {
            continue;
        }
        texts.iter_mut().filter(|held| own(held)).for_each(|held| held.now.clone_from(&after));
        // From `written` on it follows again as it did, and back it may not.
        let back = Way::between(number, book, &next[&number], &written[&number]);
        if follows(written, next, true) && back.at(model, &place, &after).as_ref() != Some(&formula) {
            texts.push(StepText { edit: key, place: place.clone(), positions: states_read(model, &formula, number, written), formula, now: after.clone() });
        }
        place.put(edit, after);
    }
}

fn text_of(formula: &str) -> Option<FormulaText> {
    FormulaText::new(ExcelText::from_interop_assignment(formula)).ok()
}

/// The edits that write `changed`: names, cells, and the charts and the controls of each sheet together.
fn edits_of(model: &ModelRoot, changed: HashMap<Place, FormulaText>) -> Vec<CellEdit> {
    let (mut names, mut cells) = (BTreeMap::new(), BTreeMap::new());
    let (mut charts, mut controls) = (BTreeMap::<SheetId, Vec<Chart>>::new(), BTreeMap::<SheetId, Vec<FormControl>>::new());
    for (place, formula) in changed {
        match place {
            Place::Cell(at) => {
                cells.insert(at, match model.definitions().array_containing(at).filter(|array| array.anchor() == at) {
                    Some(array) => CellEdit::SetArray { array: *array, formula },
                    None => CellEdit::Set { at, input: CellInput::Formula(formula) },
                });
            }
            Place::Name(name, scope) => {
                let edit = CellEdit::SetName { name: name.clone(), scope, formula: Some(formula.text().to_string_lossy()) };
                names.insert((name, scope), edit);
            }
            Place::Control(sheet, id, range) => {
                let controls = controls.entry(sheet).or_insert_with(|| model.definitions().controls(sheet).to_vec());
                put_in_control(controls, id, range, &formula);
            }
            Place::Chart(sheet, part, at) => {
                let charts = charts.entry(sheet).or_insert_with(|| model.definitions().charts(sheet).to_vec());
                let chart = charts.iter_mut().find(|chart| chart.part == part);
                if let Some(held) = chart.and_then(|chart| chart.formulas_mut().nth(at)) {
                    *held = formula.text().to_string_lossy();
                }
            }
        }
    }
    let charts = charts.into_iter().map(|(sheet, charts)| CellEdit::Charts { sheet, charts });
    let controls = controls.into_iter().map(|(sheet, controls)| CellEdit::Controls { sheet, controls });
    names.into_values().chain(cells.into_values()).chain(charts).chain(controls).collect()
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

    /// What `formula`, held by `place`, becomes; `None` when it stays as it is.
    fn at(&self, model: &ModelRoot, place: &Place, formula: &FormulaText) -> Option<FormulaText> {
        let scope = match place {
            Place::Cell(at) => return self.formula(model, formula, *at),
            Place::Name(_, scope) => *scope,
            Place::Chart(sheet, ..) | Place::Control(sheet, ..) => NameScope::Sheet(*sheet),
        };
        text_of(&self.name(model, &formula.text().to_string_lossy(), scope)?)
    }

    /// What changes in the workbook `host`.
    fn changed(&self, host: &HostState) -> HashMap<Place, FormulaText> {
        let model = host.model();
        let mut changed = HashMap::new();
        for sheet in model.sheets() {
            for (at, input) in model.sheet_cells(sheet.id()).into_iter().flatten() {
                let CellInput::Formula(formula) = input else { continue };
                if let Some(formula) = self.formula(model, formula, at) {
                    changed.insert(Place::Cell(at), formula);
                }
            }
        }
        for name in model.definitions().names() {
            if let Some(formula) = self.name(model, &name.formula, name.scope).as_deref().and_then(text_of) {
                changed.insert(Place::Name(name.name.clone(), name.scope), formula);
            }
        }
        for (sheet, charts) in model.definitions().all_charts() {
            for chart in charts {
                for (at, formula) in chart.formulas().enumerate() {
                    if let Some(formula) = self.name(model, formula, NameScope::Sheet(sheet)).as_deref().and_then(text_of) {
                        changed.insert(Place::Chart(sheet, chart.part.clone(), at), formula);
                    }
                }
            }
        }
        for sheet in model.sheets() {
            for (place, formula) in of_controls(sheet.id(), model.definitions().controls(sheet.id())) {
                if let Some(formula) = self.at(model, &place, &formula) {
                    changed.insert(place, formula);
                }
            }
        }
        changed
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
                let edits = self.positions_edits(number, book, was.as_ref(), &now);
                book.positions = last;
                self.followed.positions.come_to.insert(number, last);
                return edits;
            }
            None => Rc::new(current),
        };
        if let Some(last) = last.filter(|last| last.workbook == id) {
            let last = self.with_sheets_moved_to(number, book, last, &now);
            let way = Way::between(number, book, &last, &now);
            if !way.is_empty() {
                let model = self.host.model.clone();
                let positions = &self.followed.positions;
                let mut written: BTreeMap<u32, Rc<Position>> = positions.last.iter().filter_map(|(link, last)| Some((*link, positions.of(*last)?.clone()))).collect();
                written.insert(number, last.clone());
                let mut next = written.clone();
                next.insert(number, now.clone());
                self.history.rewrite(&mut |edit, key, texts| rewrite_step(&model, edit, key, texts, (number, book), &written, &next));
            }
        }
        let changed = self.positions_edits(number, book, was.as_ref(), &now);
        book.positions = self.followed.positions.set(number, now);
        self.followed.positions.come_to.insert(number, book.positions);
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

    fn positions_edits(&mut self, number: u32, book: &mut ExternalBook, was: Option<&Rc<Position>>, now: &Rc<Position>) -> bool {
        let Some(was) = was.filter(|was| was.workbook == now.workbook) else { return false };
        let way = Way::between(number, book, was, now);
        if way.is_empty() {
            return false;
        }
        let mut changed = way.changed(&self.host);
        self.from_origins(number, book, was, now, &mut changed);
        let edits = edits_of(self.host.model(), changed);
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

    /// Puts right in `changed` what an earlier state of the workbooks, from which their states now follow without anything
    /// undone, tells better than `was`, and keeps what they change.
    fn from_origins(&mut self, number: u32, book: &ExternalBook, was: &Rc<Position>, now: &Rc<Position>, changed: &mut HashMap<Place, FormulaText>) {
        let model = self.host.model.clone();
        let positions = &mut self.followed.positions;
        if changed.is_empty() && positions.origins.is_empty() {
            return;
        }
        // The states that the formulas are written for, before this change.
        let mut written: BTreeMap<u32, Rc<Position>> = model.definitions().external_books()
            .filter_map(|(link, book)| Some((link, positions.of(*positions.come_to.get(&link).unwrap_or(&book.positions))?.clone())))
            .collect();
        written.insert(number, was.clone());
        let origins = &mut positions.origins;
        let own = origins.values().flatten().map(|held| &held.own).find(|own| ***own == self.host.moves).cloned();
        let own = own.unwrap_or_else(|| Rc::new(self.host.moves.clone()));
        if origins.values().flatten().any(|held| !Rc::ptr_eq(&held.own, &own)) {
            // Cells moved in this workbook, or moved back. What was deleted may come back too.
            let mut moves = HashMap::new();
            for (place, held) in std::mem::take(origins) {
                for held in held {
                    let moves = moves.entry(Rc::as_ptr(&held.own)).or_insert_with(|| crate::command::moves_between(&held.own, &own));
                    let (place, held) = if Rc::ptr_eq(&held.own, &own) { None } else { held.moved(&place, &model, moves, &own) }.unwrap_or((place.clone(), held));
                    origins.entry(place).or_default().push(held);
                }
            }
        }
        // Where the sheets were called or stood otherwise, the texts are written for other names.
        origins.retain(|place, held| {
            let holds = place.formula(&model);
            held.retain_mut(|held| {
                if !Rc::ptr_eq(&held.own, &own) {
                    return true;
                }
                let Some(holds) = holds.as_ref().filter(|_| follows(&held.positions, &written, false)) else { return false };
                // Undo here can bring back what it was in between.
                if *holds != held.now && follows(&held.positions, &written, true) && rebuilt(&model, &held.positions, place, &held.formula, None, &written) == *holds {
                    held.now.clone_from(holds);
                }
                *holds == held.now
            });
            !held.is_empty()
        });
        let mut next = written.clone();
        next.insert(number, now.clone());
        for (place, held) in origins.iter() {
            let earlier = held.iter().filter(|held| Rc::ptr_eq(&held.own, &own) && held.positions.contains_key(&number) && follows(&held.positions, &next, true));
            let Some(held) = earlier.max_by_key(|held| steps_in(&held.positions)) else { continue };
            let formula = rebuilt(&model, &held.positions, place, &held.formula, Some((number, book)), &next);
            if formula == held.now {
                changed.remove(place);
            } else {
                changed.insert(place.clone(), formula);
            }
        }
        for (place, formula) in &*changed {
            let Some(before) = place.formula(&model) else { continue };
            let positions = states_read(&model, &before, number, &written);
            let held = origins.entry(place.clone()).or_default();
            for held in held.iter_mut().filter(|held| Rc::ptr_eq(&held.own, &own)) {
                held.now = formula.clone();
            }
            let same = |held: &Origin| held.positions.len() == positions.len() && held.positions.iter().zip(&positions).all(|(one, other)| one.0 == other.0 && one.1.moves == other.1.moves);
            if !held.iter().any(|held| Rc::ptr_eq(&held.own, &own) && same(held)) {
                held.push(Origin { positions, formula: before, now: formula.clone(), own: own.clone() });
            }
        }
        while origins.values().map(Vec::len).sum::<usize>() > MOST_ORIGINS {
            origins.retain(|_, held| {
                held.remove(0);
                !held.is_empty()
            });
        }
    }

    /// The state that a link made now is written for.
    pub(crate) fn position_now(&mut self, number: u32, book: &mut ExternalBook, id: u64, source: &HostState) {
        let now = Rc::new(position(id, source));
        book.positions = self.followed.positions.set(number, now);
    }
}
