//! What must hold of every state of a workbook and of every step, under manual calculation too, where a workbook
//! is out of date by right and comparing it with one calculated anew says nothing.

use super::explain::{Area, Moves};
use super::run::{SPILL, State};
use super::texts::areas_read;
use crate::scenario::{
    At, Standing, cell_name, key_at, parse_cell_ref, parse_range, parse_range_ref,
};
use calc_doc_model::CellInput;
use calc_host::{ArrayKind, CellEdit, HostSession};
use serde_json::{Value, json};

/// A kind of fault, and the cell it shows in.
pub(crate) type Found = (String, String);

/// A cell that shows a value and holds nothing, in no spill, array or data table: one a formula left behind.
pub(crate) fn unowned(state: &State) -> Option<Found> {
    for (index, sheet) in state.book.sheets.iter().enumerate() {
        for (at, cell) in &sheet.cells {
            let held = cell.holds_formula
                || cell.standing == Standing::Constant
                || cell.value.is_none()
                || (state.facts.fixed.iter()).any(|area| area.sheet == index && area.holds(*at));
            // The first cell of the spill, which must hold a formula whose spill reaches so far.
            let given = |from: At| {
                let anchor = sheet.cells.get(&from).filter(|cell| cell.holds_formula);
                let area = anchor.and_then(|cell| parse_range(cell.spill.as_deref()?));
                area.is_some_and(|(first, last)| {
                    (first.0..=last.0).contains(&at.0) && (first.1..=last.1).contains(&at.1)
                })
            };
            if !held && !cell.anchor.is_some_and(given) {
                return Some((
                    "a value no formula gives".to_owned(),
                    format!("{}!{} shows {:?}", sheet.name, cell_name(*at), cell.value),
                ));
            }
        }
    }
    None
}

/// A formula held for circular, or refused because its arrays never settle, where nothing can feed itself: no formula
/// reads, over any number of others, its own cell. An array counts as filling every cell below and to the right of
/// its first, and two of them on a sheet as in each other's way. Only for a state whose calculation ran to its end.
pub(crate) fn no_circle(state: &State) -> Option<Found> {
    let facts = &state.facts;
    let mut formulas = Vec::new();
    for (index, sheet) in state.book.sheets.iter().enumerate() {
        for (at, cell) in sheet.cells.iter().filter(|(_, cell)| cell.holds_formula) {
            let areas = areas_read(cell.formula.as_deref()?)?;
            let array = cell.spill.is_some()
                || (facts.filled.iter().chain(&facts.fixed))
                    .any(|area| area.sheet == index && area.holds(*at));
            formulas.push((index, *at, areas, array));
        }
    }
    let feeds = |from: usize, to: usize| {
        let ((index, at, _, array), (home, _, areas, other)) = (&formulas[from], &formulas[to]);
        let read = areas.iter().any(|(sheet, first, last)| {
            let on = sheet.as_ref().map_or(index == home, |sheet| {
                state.book.sheets[*index].name.eq_ignore_ascii_case(sheet)
            });
            let reach =
                |line: u32, first: u32, last: u32| line <= last && (*array || line >= first);
            on && reach(at.0, first.0, last.0) && reach(at.1, first.1, last.1)
        });
        read || from != to && *array && *other && index == home
    };
    // What no formula feeds any more is taken away until nothing is left, or only what feeds itself.
    let mut left: Vec<usize> = (0..formulas.len()).collect();
    loop {
        let fed: Vec<usize> = (left.iter().copied())
            .filter(|to| left.iter().any(|from| feeds(*from, *to)))
            .collect();
        if fed.is_empty() {
            break;
        }
        if fed.len() == left.len() {
            return None;
        }
        left = fed;
    }
    let refused = state.book.sheets.iter().find_map(|sheet| {
        let (at, cell) =
            (sheet.cells.iter()).find(|(_, cell)| matches!(cell.standing, Standing::Refused(_)))?;
        let text = cell.formula.as_deref().unwrap_or_default();
        Some(format!(
            "{}!{} {text} is {:?}",
            sheet.name,
            cell_name(*at),
            cell.standing
        ))
    });
    Some((
        "taken for circular where nothing feeds itself".to_owned(),
        refused.unwrap_or_else(|| "the workbook is said to hold a circular reference".to_owned()),
    ))
}

/// The cells a step puts something in, when they can be read from the step alone; `None` for a step that may
/// change what others show. A calculation, a sort, an undo and a merge, which
/// grows by the merges it meets, are of that kind.
pub(crate) fn entered(step: &[Value], state: &State) -> Option<Vec<Area>> {
    let text = |place: usize| step.get(place).and_then(Value::as_str).unwrap_or_default();
    let area = |place: usize| {
        let (name, first, last) = match parse_range_ref(text(place)) {
            Ok(range) => (range.sheet, range.first, range.last),
            Err(_) => {
                let cell = parse_cell_ref(text(place)).ok()?;
                (cell.sheet, cell.at, cell.at)
            }
        };
        let sheet =
            (state.book.sheets.iter()).position(|sheet| sheet.name.eq_ignore_ascii_case(&name))?;
        Some(Area { sheet, first, last })
    };
    match text(0) {
        "set" | "type" | "formula" | "enter" | "array" | "clear" | "fill-down" | "fill-right" => {
            Some(vec![area(1)?])
        }
        "copy" | "paste-values" | "paste-transposed" => {
            let (from, to) = (area(1)?, area(2)?);
            let (rows, columns) = (from.rows() as u32, from.columns() as u32);
            let longest = rows.max(columns);
            // A copy fills its target a whole number of times, or once from its first cell; turned, the other way.
            let last = (
                to.last.0.max(to.first.0 + longest - 1),
                to.last.1.max(to.first.1 + longest - 1),
            );
            Some(vec![Area { last, ..to }])
        }
        "number-format"
        | "unmerge"
        | "hide-rows"
        | "show-rows"
        | "rename-sheet"
        | "rename-name"
        | "table-rename"
        | "table-column-rename"
        | "add-sheet"
        | "move-sheet"
        | "insert-rows"
        | "delete-rows"
        | "insert-cols"
        | "delete-cols" => Some(Vec::new()),
        _ => None,
    }
}

/// A formula that shows another value after a step under manual calculation that neither entered it nor calculated.
/// The number of formulas judged comes first. `moves` tells where the step put each cell.
pub(crate) fn unasked(
    step: &[Value],
    before: &State,
    after: &State,
    moves: &Moves,
) -> (usize, Option<Found>) {
    let mut judged = 0;
    let calm = |state: &State| state.book.manual && !state.unvalued() && !state.displayed_precision;
    let Some(entered) = entered(step, before).filter(|_| calm(before) && calm(after)) else {
        return (0, None);
    };
    for (index, sheet) in before.book.sheets.iter().enumerate() {
        for (at, cell) in sheet.cells.iter().filter(|(_, cell)| cell.holds_formula) {
            let own = (cell.spill.as_deref().and_then(parse_range)).unwrap_or((*at, *at));
            let own = Area {
                sheet: index,
                first: own.0,
                last: own.1,
            };
            let now = moves(index, *at).and_then(|(sheet, at)| {
                let sheet = after.book.sheets.get(sheet)?;
                Some((sheet, at, sheet.cells.get(&at)?))
            });
            let Some((there, place, now)) = now.filter(|now| now.2.holds_formula) else {
                continue;
            };
            // What was entered there, or in the way of its spill, has the formula calculated.
            if entered.iter().any(|area| area.meets(&own)) || cell.value.is_none() {
                continue;
            }
            // What a step moved into the way of the spill collapses it.
            let blocked = cell.spill.is_some()
                && now.value.as_deref() == Some(SPILL)
                && there.cells.iter().any(|(at, held)| {
                    let within = |line: u32, first: u32, own: usize| {
                        (first..first + own as u32).contains(&line)
                    };
                    *at != place
                        && (held.holds_formula || held.standing == Standing::Constant)
                        && within(at.0, place.0, own.rows())
                        && within(at.1, place.1, own.columns())
                });
            if blocked {
                continue;
            }
            judged += 1;
            if now.value != cell.value {
                let detail = format!(
                    "{}!{} {} shows {:?}, and before the step {:?}",
                    there.name,
                    cell_name(place),
                    now.formula.as_deref().unwrap_or_default(),
                    now.value,
                    cell.value
                );
                return (
                    judged,
                    Some(("a value changed uncalculated".to_owned(), detail)),
                );
            }
        }
    }
    (judged, None)
}

/// The formulas whose own text, entered in their cell, would be stored as another formula: the first of them, with
/// how many were read. Nothing is entered, so this can be asked after every step. With `any_form`, some were entered as
/// array formulas that typing makes ordinary ones.
pub(crate) fn misread(
    session: &HostSession,
    state: &State,
    any_form: bool,
) -> (usize, Option<Found>) {
    let model = session.host().model();
    let definitions = model.definitions();
    let mut judged = 0;
    for (sheet, shown) in session.host().sheets().iter().zip(&state.book.sheets) {
        for (at, cell) in &shown.cells {
            let (Some(formula), Ok(key)) = (&cell.formula, key_at(sheet.id(), *at)) else {
                continue;
            };
            let array = definitions.array_containing(key).map(|array| array.kind());
            // A cell of an array entered over a range takes no entry of its own; a data table shows what cannot be
            // entered; and in a table's column an entry may fill the column.
            if array == Some(ArrayKind::Legacy)
                || formula.starts_with("=TABLE(")
                || (definitions.tables().iter()).any(|table| table.area.contains(key))
            {
                continue;
            }
            let Some(CellInput::Formula(stored)) = model.cell(key) else {
                continue;
            };
            let place = format!("{}!{} {formula}", shown.name, cell_name(*at));
            let Ok(edits) = session.prepare_cell_entry(key, formula) else {
                // The refusals of an entry are judged where one is made.
                continue;
            };
            let read = edits.iter().find_map(|edit| match edit {
                CellEdit::Set {
                    at,
                    input: CellInput::Formula(text),
                } if *at == key => Some((text, false)),
                CellEdit::SetArray { array, formula } if array.anchor() == key => {
                    Some((formula, true))
                }
                _ => None,
            });
            let Some((text, dynamic)) = read else {
                continue;
            };
            let (text, stored) = (
                text.text().to_string_lossy(),
                stored.text().to_string_lossy(),
            );
            // A minus directly before a zero is part of the number each time the text is read, so `=-0` typed again is `=0`
            // (Excel 20729, engine case signed-zeros). A table can get the name that a formula held for unknown.
            if calc_fml::eval::without_signed_zeros(formula).is_some() || text == format!("{stored}[]") {
                continue;
            }
            // =Rate is the function RATE where no name Rate is, and the name where one is.
            if text.contains("_xleta.") != stored.contains("_xleta.") {
                continue;
            }
            judged += 1;
            // What a name stands for decides the kind when a formula is entered, and later changes leave it.
            let by_name = |judge: fn(&str) -> bool| {
                (state.facts.names.iter())
                    .any(|(name, refers)| formula.contains(name.as_str()) && judge(refers))
            };
            // So does a cell deleted from under the formula.
            let excused = formula.contains("#REF!")
                || any_form
                || dynamic && by_name(|_| true)
                || !dynamic && (by_name(|refers| !refers.contains([':', '#', '('])));
            if dynamic != array.is_some() && !excused {
                let kind = |array: bool| {
                    if array {
                        "an array formula"
                    } else {
                        "an ordinary one"
                    }
                };
                return (
                    judged,
                    Some((
                        "entered again it is another kind of formula".to_owned(),
                        format!(
                            "{place} is {}, not {}",
                            kind(array.is_some()),
                            kind(dynamic)
                        ),
                    )),
                );
            }
            // A range over every row or column shows without its ends, which the formula keeps (Excel 16.0.20729, engine
            // cases wholelines-*). What it reads is compared where the text is entered again.
            let whole = |text: &str| calc_fml::reference::whole_lines(&format!("={text}")).unwrap_or_else(|| format!("={text}"));
            if whole(&text) != whole(&stored) && !(dynamic != array.is_some()) {
                return (
                    judged,
                    Some((
                        "entered again it is another formula".to_owned(),
                        format!("{place} is stored as ={stored}, not ={text}"),
                    )),
                );
            }
        }
    }
    (judged, None)
}

/// Whether a refusal gives a reason that Excel has too and that holds of the workbook, or names the bead of what is
/// still to be built.
pub(crate) fn reasoned(step: &[Value], before: &State, why: &str) -> bool {
    let op = step.first().and_then(Value::as_str).unwrap_or_default();
    let facts = &before.facts;
    let missing = |kind: &str, there: &dyn Fn(&str) -> bool| {
        (why.split_once(&format!("holds no {kind} \"")))
            .and_then(|(_, rest)| rest.split_once('"'))
            .is_some_and(|(name, _)| !there(name))
    };
    let same = |name: &str, other: &str| name.eq_ignore_ascii_case(other);
    let sheets = &before.book.sheets;
    missing("sheet", &|name| sheets.iter().any(|sheet| same(&sheet.name, name)))
        || missing("name", &|name| facts.names.iter().any(|held| same(&held.0, name)))
        || missing("table", &|name| facts.tables.iter().any(|table| same(&table.name, name)))
        || why.contains("(dc-")
        || why.contains("there is nothing to ")
        || why.contains("at least one visible worksheet") && sheets.len() == 1
        || why.contains("already exists")
        || (why.contains("part of the array") || why.contains("part of a data table")
            || why.contains("changes part of the array formula"))
            && (why.contains("data table") || cuts_an_array(step, before) != Some(false))
        || why.contains("calculate part of an array") && calculates_a_part(step, before)
        || why.contains("columns of the table") && !facts.tables.is_empty()
        || no_such_part(before, why)
        // Excel has no formula without a value, so what it would do with one cannot be asked. That one has none is
        // judged by itself, under manual calculation too.
        || why.contains("no current calculated value")
            && (before.unvalued() || before.valueless() || !facts.fixed.is_empty())
        // A sheet moved to a place that a sheet deleted before left empty.
        || why.contains("Choose a worksheet position") && matches!(op, "move-sheet" | "add-sheet")
            && step.get(2).and_then(Value::as_u64).is_some_and(|place| place as usize > sheets.len())
        || why.contains("move cells in a table") && facts.tables.len() > 1
        || why.contains("enable AutoFilter first") && op == "filter-again"
        || why.contains("please remove AutoFilters") && op == "table-add"
        || op == "data-table"
            && (why.contains("Input cell reference is not valid") || why.contains("the cells to fill"))
        || why.contains("copy and paste areas don't overlap") && never_taken(step, before).is_some()
        || why.contains("merge")
        // What is typed can be no formula at all.
        || why.contains("the parser reads with a diagnostic") && matches!(op, "formula" | "enter" | "array")
}

/// Whether a step calculates a range that holds a part of an array formula entered over a range, and not the rest.
pub(crate) fn calculates_a_part(step: &[Value], before: &State) -> bool {
    step[0] == "calculate-range"
        && entered(&[json!("clear"), step[1].clone()], before).is_some_and(|cells| {
            (before.facts.arrays.iter()).any(|area| {
                cells.iter().any(|cells| {
                    area.meets(cells) && !(cells.holds(area.first) && cells.holds(area.last))
                })
            })
        })
}

/// Whether `why` says that a table has no column of a name, or no data row on a line, and that is so.
fn no_such_part(before: &State, why: &str) -> bool {
    let said = why
        .split_once("table ")
        .and_then(|(_, rest)| rest.split_once(" has no "));
    let Some((table, what)) = said.and_then(|(name, what)| {
        let tables = &before.facts.tables;
        Some((
            tables
                .iter()
                .find(|table| table.name.eq_ignore_ascii_case(name))?,
            what,
        ))
    }) else {
        return false;
    };
    if let Some(column) = what
        .strip_prefix("column \"")
        .and_then(|rest| rest.split('"').next())
    {
        return !table
            .columns
            .iter()
            .any(|held| held.eq_ignore_ascii_case(column));
    }
    let row = what
        .strip_prefix("data row at worksheet row ")
        .and_then(|row| row.parse().ok());
    row.is_some_and(|row: u32| {
        !(table.area.first.0 + table.headers..=table.area.last.0 - table.totals).contains(&row)
    })
}

/// Whether a step changes a part of an array formula entered over a range, or of a data table, and leaves the rest,
/// which Excel refuses. `None` where the step alone does not say.
pub(crate) fn cuts_an_array(step: &[Value], before: &State) -> Option<bool> {
    let text = |place: usize| step.get(place).and_then(Value::as_str).unwrap_or_default();
    let number = |place: usize| step.get(place).and_then(Value::as_u64).unwrap_or(0) as u32;
    let fixed = &before.facts.fixed;
    match text(0) {
        "set" | "type" | "formula" | "clear" => {
            let cells = entered(step, before)?;
            let within =
                |cells: &Area, area: &Area| cells.holds(area.first) && cells.holds(area.last);
            Some(
                cells.iter().any(|cells| {
                    (fixed.iter()).any(|area| area.meets(cells) && !within(cells, area))
                }),
            )
        }
        op @ ("insert-rows" | "delete-rows" | "insert-cols" | "delete-cols") => {
            let sheet = (before.book.sheets.iter())
                .position(|sheet| sheet.name.eq_ignore_ascii_case(text(1)))?;
            let (from, count) = (number(2), number(3));
            Some(fixed.iter().filter(|area| area.sheet == sheet).any(|area| {
                let (first, last) = if op.ends_with("rows") {
                    (area.first.0, area.last.0)
                } else {
                    (area.first.1, area.last.1)
                };
                // The line of a data table's values and formulas, before its results, belongs to it.
                let table = !before.facts.arrays.contains(area);
                let first_held = first - u32::from(table);
                if op.starts_with("insert") {
                    first_held < from && from <= last
                } else {
                    let to = from + count - 1;
                    from <= last && first_held <= to && !(from <= first && last <= to)
                }
            }))
        }
        _ => None,
    }
}

/// Why Excel never takes a step, whatever the cells hold (Excel 16.0.20625).
pub(crate) fn never_taken(step: &[Value], before: &State) -> Option<&'static str> {
    let area = |place: usize| {
        let range = json!("clear");
        entered(&[range, step.get(place)?.clone()], before)?
            .into_iter()
            .next()
    };
    match step.first()?.as_str()? {
        "data-table" => {
            let whole = area(1)?;
            (whole.rows() < 2 || whole.columns() < 2)
                .then_some("Excel makes no data table of one line")
        }
        "paste-transposed" => {
            let (from, to) = (area(1)?, area(2)?);
            let turned = Area {
                last: (
                    to.last.0.max(to.first.0 + from.columns() as u32 - 1),
                    to.last.1.max(to.first.1 + from.rows() as u32 - 1),
                ),
                ..to
            };
            (from.rows() * from.columns() > 1 && from.meets(&turned))
                .then_some("Excel never pastes cells transposed over themselves")
        }
        _ => None,
    }
}
