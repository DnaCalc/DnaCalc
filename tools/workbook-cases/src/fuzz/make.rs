//! Making cases: a new workbook with its steps, or a change to one that showed something. What is made is
//! small and crowded, so that references meet: a few sheets of twelve rows and eight columns, with formulas
//! that read the same few cells, spill over each other and lie across the rows that steps insert and delete.
//!
//! Every way of making something is an arm ([`arms`]): a kind of formula, a kind of step, a kind of
//! change. A case is made around one arm, and what the case shows is that arm's record.

use super::case::{Case, Sheet};
use crate::scenario::{At, cell_name, parse_cell, range_name};
use serde_json::{Value, json};
use smart_fuzz::Rng;

const ROWS: u32 = 12;
const COLUMNS: u32 = 8;
const SHEET_NAMES: [&str; 5] = ["S", "Data", "My Sheet", "Q1", "T-2"];
const NAMES: [&str; 4] = ["Rate", "Fee", "Block", "Calc_1"];
/// The names of the generated tables, on the first sheet and the second, and one more to rename to. A name such as
/// `Tab1` is also a cell address (column TAB): Excel saves that table as `Tab1_`, and formulas that name it cannot
/// be entered.
const TABLE_NAMES: [&str; 3] = ["Stock", "Orders", "Items"];

const TABLE_COLUMNS: [&str; 3] = ["Qty", "Price", "Total"];

/// The kinds of formula. The text is a pattern: `@` a cell, `%` a range, `~` a small number, `^` another
/// expression, `|` a column range such as `B:B`, `#` a cell that may spill (as `A1#`), `?` a text.
const FORMS: [(&str, &[&str]); 16] = [
    (
        "arithmetic",
        &[
            "^+^", "^-^", "^*~", "^/^", "@/3", "-^", "^^~", "(^+^)*^", "^%",
        ],
    ),
    ("compare", &["^>^", "^=^", "^<>?", "^&^", "^&?"]),
    (
        "logic",
        &[
            "IF(^>~,^,^)",
            "IF(@,^)",
            "IFERROR(^,^)",
            "IFNA(^,~)",
            "AND(%)",
            "OR(@,^>~)",
            "NOT(@)",
            "IFS(^>~,^,TRUE,^)",
            "SWITCH(@,1,^,2,^,^)",
            "CHOOSE(@,^,^,^)",
        ],
    ),
    (
        "aggregate",
        &[
            "SUM(%)",
            "SUM(%,@,^)",
            "COUNT(%)",
            "COUNTA(%)",
            "MAX(%)",
            "MIN(%,^)",
            "AVERAGE(%)",
            "PRODUCT(%)",
            "SUMPRODUCT(%*1)",
            "SUBTOTAL(9,%)",
            "SUBTOTAL(109,%)",
            "SUBTOTAL(10~,%)",
            "SUBTOTAL(2,%)+SUBTOTAL(9,%)",
            "AGGREGATE(9,6,%)",
            "AGGREGATE(9,5,%)",
            "MEDIAN(%)",
            "LARGE(%,~)",
        ],
    ),
    (
        "condition",
        &[
            "SUMIF(%,\">1\")",
            "SUMIF(%,@,%)",
            "COUNTIF(%,@)",
            "COUNTIF(%,\">\"&@)",
            "SUMIFS(%,%,\"<>\"&@)",
            "AVERAGEIF(%,\">0\")",
            "MAXIFS(%,%,\">0\")",
            // A criterion of several values in an ordinary formula, as real workbooks have it.
            "SUMPRODUCT(COUNTIF(%,%))",
            "SUMPRODUCT(COUNTIF(%,ROW($1:$4)))",
            "SUMPRODUCT(SUMIF(%,ROW($1:$3),%))",
            "SUMPRODUCT((%=@)*1)",
        ],
    ),
    (
        "lookup",
        &[
            "INDEX(%,~)",
            "INDEX(%,@,1)",
            "SUM(@:INDEX(%,~))",
            "MATCH(@,%,0)",
            "MATCH(@,%)",
            "VLOOKUP(@,%,1,FALSE)",
            "XLOOKUP(@,%,%,\"none\")",
            "XMATCH(@,%)",
            "LOOKUP(@,%)",
        ],
    ),
    (
        "reference",
        &[
            "OFFSET(@,~,0)",
            "SUM(OFFSET(@,0,0,@,1))",
            "SUM(OFFSET(@,1,0,~,~))",
            "INDIRECT(\"A\"&@)",
            "INDIRECT(\"B\"&~)",
            // What these find out they read can be a cell they also name.
            "@+INDIRECT(\"A\"&@)",
            "SUM(%)+INDIRECT(\"A\"&@)",
            "SUM(INDIRECT(\"A1:A\"&@))",
            "ROW(@)",
            "ROWS(%)",
            "COLUMN()",
            "SUM(% %)",
            "SUM((%,%))",
            "ISREF(@)",
            "AREAS((%,@))",
        ],
    ),
    (
        "whole",
        &[
            "SUM(|)",
            "COUNT(|)",
            "MATCH(@,|,0)",
            "SUMIF(|,@)",
            "SUM($~:$~)",
            "COUNTA(|)",
            "ROWS(|)",
        ],
    ),
    (
        "spill",
        &[
            "SEQUENCE(~)",
            "SEQUENCE(@)",
            "SEQUENCE(~,~)",
            "%*2",
            "%+%",
            "TRANSPOSE(%)",
            "%=@",
            "IF(%>~,%,0)",
            "%&?",
        ],
    ),
    (
        "array",
        &[
            "FILTER(%,%>~)",
            "FILTER(%,%>~,0)",
            "SORT(%)",
            "UNIQUE(%)",
            "TAKE(%,~)",
            "DROP(%,1)",
            "VSTACK(%,%)",
            "HSTACK(%,@)",
            "TOCOL(%)",
            "SORTBY(%,%)",
            "EXPAND(%,4,4,0)",
            "CHOOSEROWS(%,1,~)",
            "WRAPROWS(%,2)",
        ],
    ),
    (
        "anchor",
        &[
            "SUM(#)",
            "#*2",
            "#",
            "COUNT(#)",
            "ROWS(#)",
            "INDEX(#,~)",
            "SUM(#,@)",
            "ISERROR(#)",
        ],
    ),
    (
        "lambda",
        &[
            "LET(x,^,x+x)",
            "LET(x,%,y,SUM(x),y+@)",
            "MAP(%,LAMBDA(v,v+@))",
            "BYROW(%,LAMBDA(r,SUM(r)))",
            "REDUCE(0,%,LAMBDA(a,v,a+v))",
            "SCAN(0,%,LAMBDA(a,v,a+N(v)))",
            "MAKEARRAY(~,~,LAMBDA(r,c,r*c+@))",
            "LAMBDA(p,p+@)(^)",
            "BYCOL(%,LAMBDA(c,MAX(c)))",
        ],
    ),
    (
        "three-d",
        &["SUM(3D!@)", "SUM(3D!%)", "COUNT(3D!%)", "MAX(3D!@,^)"],
    ),
    (
        "name",
        &["NAME+1", "SUM(NAME)", "IFERROR(NAME*2,^)", "SUM(NAME,@)"],
    ),
    (
        "table",
        &[
            "SUM(TABLE[COLUMN])",
            "SUM(TABLE)",
            "ROWS(TABLE)",
            "INDEX(TABLE[COLUMN],~)",
            "SUM(TABLE[[Qty]:[Price]])",
            "COUNTA(TABLE[#Headers])",
            "SUM(TABLE[#All])",
            "SUBTOTAL(109,TABLE[COLUMN])",
            "SUM(TABLE[#Totals])",
            "SUMIF(TABLE[Qty],2,TABLE[COLUMN])",
            "XLOOKUP(2,TABLE[Qty],TABLE[COLUMN],0)",
            "TABLE[COLUMN]*2",
            "SUM(INDIRECT(\"TABLE\"))",
            "SUM(INDIRECT(\"TABLE[COLUMN]\"))",
        ],
    ),
    (
        "inspect",
        &[
            "INFO(\"recalc\")",
            "ISBLANK(@)",
            "ISFORMULA(@)",
            "FORMULATEXT(@)",
            "TYPE(^)",
            "N(@)",
            "T(@)",
            "ISNUMBER(%)",
            "ISERROR(^)",
            "LEN(@)",
            "ERROR.TYPE(@)",
            "SHEET()",
            "SHEETS()",
            "ADDRESS(~,@)",
            "CELL(\"row\",@)",
            "VALUE(@)",
            "TEXT(@,\"0.00\")",
            "TEXT(@*1234,\"#,##0.0\")",
            "VALUE(\"1,234.5\")+@",
        ],
    ),
];

/// The kinds of step, and how often each is taken in a case made around something else.
const STEPS: [(&str, u32); 58] = [
    ("set", 30),
    ("formula", 18),
    ("clear", 6),
    ("type", 3),
    ("insert-rows", 5),
    ("delete-rows", 5),
    ("insert-cols", 4),
    ("delete-cols", 4),
    ("copy", 6),
    ("fill-down", 4),
    ("fill-right", 2),
    ("sort", 3),
    ("add-sheet", 1),
    ("delete-sheet", 2),
    ("rename-sheet", 2),
    ("move-sheet", 2),
    ("name", 3),
    ("delete-name", 1),
    ("rename-name", 1),
    ("table-resize", 2),
    ("table-rename", 1),
    ("table-column-formula", 1),
    ("merge", 2),
    ("unmerge", 1),
    ("number-format", 2),
    ("displayed-precision", 1),
    ("calc-mode", 2),
    ("except-tables", 1),
    ("undo", 6),
    ("redo", 3),
    ("calculate", 2),
    ("calculate-sheet", 1),
    ("calculate-range", 1),
    ("hide-rows", 4),
    ("show-rows", 2),
    ("filter", 4),
    ("filter-off", 1),
    ("filter-again", 2),
    ("cut", 6),
    ("insert-cells", 4),
    ("delete-cells", 4),
    ("paste-values", 3),
    ("paste-transposed", 2),
    ("array", 3),
    ("enter", 4),
    ("data-table", 1),
    ("iteration", 1),
    ("table-add", 2),
    ("table-unlist", 1),
    ("table-totals", 2),
    ("table-total", 2),
    ("table-column-rename", 2),
    ("table-insert-column", 1),
    ("table-delete-column", 1),
    ("table-insert-row", 3),
    ("table-delete-row", 2),
    ("table-type", 4),
    ("paste-text", 3),
];

/// The part of the kinds of step that a new case draws its steps from. With all of them in every case each comes
/// up once or not at all, and what takes two or three of one kind is not reached.
const KINDS_KEPT: usize = 30;

/// Columns of values so long that the engine keeps an index of what lookups find in them, or shares one walk of
/// them among the formulas that read them.
const TALL: [&str; 3] = ["lookup", "aggregate", "condition"];

/// Whether a kind of step needs a table.
fn on_table(step: &str) -> bool {
    step.starts_with("table-") && step != "table-add"
}

const CHANGES: [&str; 7] = [
    "by-hand",
    "add-step",
    "drop-steps",
    "repeat-steps",
    "change-cell",
    "splice",
    "swap-steps",
];

/// Every arm.
pub(crate) fn arms() -> Vec<String> {
    let forms = FORMS.iter().map(|(name, _)| format!("new/formula/{name}"));
    let steps = STEPS.iter().map(|(name, _)| format!("new/step/{name}"));
    let tall = TALL.iter().map(|name| format!("new/tall/{name}"));
    let changes = CHANGES.iter().map(|name| format!("change/{name}"));
    forms.chain(tall).chain(steps).chain(changes).collect()
}

/// The workbook as the maker knows it while it writes steps: only names, which is all a reference needs.
struct Maker<'a> {
    rng: &'a mut Rng,
    sheets: Vec<String>,
    names: Vec<String>,
    tables: Vec<String>,
    /// Cells known to hold a formula, with its text as it was entered.
    formulas: Vec<(String, At, String)>,
    /// Cells that a formula names.
    reads: Vec<(String, At)>,
    /// Where the last step was taken.
    last: Option<(String, At)>,
    /// How many references in a hundred stay on their own sheet.
    home: usize,
    /// Precision is as displayed: a number format then changes values.
    precise: bool,
    /// The kinds of formula and step this case is made around.
    form: Option<&'a str>,
    step: Option<&'a str>,
    /// How often each kind of step is taken in this case.
    weights: Vec<f64>,
    /// The rows of the long columns A and B, and 0 where there are none.
    tall: u32,
    /// A range that many formulas of the case read.
    shared: Option<String>,
}

/// The kind of formula that a kind of step has the most to change in: a case made around the step has more of them.
fn companion(step: &str) -> Option<&'static str> {
    match step {
        "hide-rows" | "show-rows" | "filter" | "filter-off" | "filter-again" => Some("aggregate"),
        step if on_table(step) => Some("table"),
        "merge" | "unmerge" => Some("spill"),
        "number-format" | "displayed-precision" => Some("arithmetic"),
        "name" | "delete-name" | "rename-name" => Some("name"),
        _ => None,
    }
}

/// The cells `formula` names without a sheet.
fn named_cells(formula: &str) -> Vec<At> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '$';
    let mut cells = Vec::new();
    let mut before = None;
    for word in formula.split_inclusive(|c| !part(c)) {
        let name = word.trim_end_matches(|c| !part(c));
        let after = word[name.len()..].chars().next();
        if before != Some('!') && after != Some('(') {
            cells.extend(parse_cell(&name.replace('$', "")));
        }
        before = after;
    }
    cells
}

/// The cells `formula`, on `sheet`, names, with the sheet each is on.
fn cells_read(sheet: &str, formula: &str, sheets: &[String]) -> Vec<(String, At)> {
    let own = named_cells(formula)
        .into_iter()
        .map(|at| (sheet.to_owned(), at));
    let others = sheets.iter().flat_map(|other| {
        let before = format!("{}!", quoted(other));
        let parts: Vec<&str> = formula.split(before.as_str()).skip(1).collect();
        parts.into_iter().filter_map(move |part| {
            let end = part.find(|c: char| !c.is_ascii_alphanumeric() && c != '$');
            let cell = part[..end.unwrap_or(part.len())].replace('$', "");
            Some((other.clone(), parse_cell(&cell)?))
        })
    });
    own.chain(others).collect()
}

fn quoted(sheet: &str) -> String {
    let plain = sheet.chars().all(|c| c.is_ascii_alphabetic());
    if plain {
        sheet.to_owned()
    } else {
        format!("'{sheet}'")
    }
}

impl Maker<'_> {
    fn at(&mut self) -> At {
        // The first rows and columns are read and written most.
        let row = if self.rng.percent(60) {
            1 + self.rng.below(5)
        } else {
            1 + self.rng.below(ROWS as usize)
        };
        let column = if self.rng.percent(60) {
            1 + self.rng.below(3)
        } else {
            1 + self.rng.below(COLUMNS as usize)
        };
        (row as u32, column as u32)
    }

    fn area(&mut self) -> (At, At) {
        let first = self.at();
        let rows = if self.rng.percent(75) {
            1 + self.rng.below(5)
        } else {
            0
        } as u32;
        let columns = if self.rng.percent(30) {
            1 + self.rng.below(2)
        } else {
            0
        } as u32;
        (first, (first.0 + rows, first.1 + columns))
    }

    fn sheet(&mut self) -> String {
        self.rng.pick(&self.sheets).clone()
    }

    /// The sheet part of a reference: most stay on their own sheet.
    fn on(&mut self) -> String {
        if self.sheets.len() < 2 || self.rng.percent(self.home) {
            return String::new();
        }
        let sheet = self.sheet();
        format!("{}!", quoted(&sheet))
    }

    fn cell_text(&mut self, at: At) -> String {
        let name = cell_name(at);
        let split = name.find(|c: char| c.is_ascii_digit()).expect("a row");
        let (column, row) = name.split_at(split);
        match self.rng.below(10) {
            0 => format!("${column}${row}"),
            1 => format!("{column}${row}"),
            2 => format!("${column}{row}"),
            _ => name,
        }
    }

    fn range(&mut self) -> String {
        if self.tall > 0 && self.rng.percent(60) {
            let column = *self.rng.pick(&["A", "A", "B"]);
            let (first, last) = match self.rng.below(6) {
                0 => (2, self.tall),
                1 => (1, self.tall + 2),
                _ => (1, self.tall),
            };
            return format!("${column}${first}:${column}${last}");
        }
        if let Some(shared) = self.shared.clone().filter(|_| self.rng.percent(50)) {
            return shared;
        }
        let (first, last) = self.area();
        format!("{}:{}", self.cell_text(first), self.cell_text(last))
    }

    fn formula(&mut self) -> String {
        if !self.names.is_empty() && self.rng.percent(5) {
            return format!("={}", self.rng.pick(&self.names));
        }
        format!("={}", self.expression(2))
    }

    fn expression(&mut self, depth: u32) -> String {
        if depth == 0 || depth < 2 && self.rng.percent(35) {
            return match self.rng.below(8) {
                0 => self.rng.below(5).to_string(),
                1 => "0.1".to_owned(),
                _ => {
                    let (on, at) = (self.on(), self.at());
                    on + &self.cell_text(at)
                }
            };
        }
        if self.precise && depth == 2 && self.rng.percent(35) {
            // A value that each number format rounds to another.
            let pattern = *self
                .rng
                .pick(&["@/3", "^/7", "@*0.37", "SUM(%)/3", "2/3", "@+1/3"]);
            return self.fill(pattern, 1);
        }
        let around = self.form.or_else(|| self.step.and_then(companion));
        let around = around.filter(|_| depth == 2 && self.rng.percent(60));
        let index = match around {
            Some(form) => FORMS.iter().position(|(name, _)| *name == form),
            // Without this a workbook with a table seldom has a formula that reads it.
            None if depth == 2 && !self.tables.is_empty() && self.rng.percent(15) => {
                FORMS.iter().position(|(name, _)| *name == "table")
            }
            None => None,
        };
        let index = index.unwrap_or_else(|| self.rng.below(FORMS.len()));
        let pattern = *self.rng.pick(FORMS[index].1);
        self.fill(pattern, depth)
    }

    fn fill(&mut self, pattern: &str, depth: u32) -> String {
        let mut text = pattern.to_owned();
        if text.contains("TABLE") {
            if self.tables.is_empty() {
                return self.expression(0);
            }
            let table = self.rng.pick(&self.tables).clone();
            let column = *self.rng.pick(&TABLE_COLUMNS);
            return text
                .replace("TABLE", &table)
                .replace("COLUMN", column)
                .replace('~', &(1 + self.rng.below(3)).to_string());
        }
        if text.contains("NAME") {
            if self.names.is_empty() {
                return self.expression(0);
            }
            let name = self.rng.pick(&self.names).clone();
            text = text.replace("NAME", &name);
        }
        if text.contains("3D") {
            let (a, b) = (
                self.rng.below(self.sheets.len()),
                self.rng.below(self.sheets.len()),
            );
            let (first, last) = (&self.sheets[a.min(b)], &self.sheets[a.max(b)]);
            text = text.replace("3D", &format!("'{first}:{last}'"));
        }
        let spread = text.contains("'!") || text.contains(":$");
        let mut out = String::new();
        let mut in_text = false;
        // `^^~` is a power: the second of two carets stands for itself.
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '"' {
                in_text = !in_text;
            }
            match c {
                _ if in_text => out.push(c),
                '@' => {
                    if !spread {
                        let on = self.on();
                        out.push_str(&on);
                    }
                    let at = self.at();
                    out.push_str(&self.cell_text(at));
                }
                '%' if out.is_empty()
                    || chars.peek().is_some()
                    || out.ends_with('+')
                    || out.ends_with('(') =>
                {
                    if !spread {
                        let on = self.on();
                        out.push_str(&on);
                    }
                    out.push_str(&self.range());
                }
                '|' => {
                    let first = self.rng.below(4) as u8;
                    let last = first + self.rng.below(2) as u8;
                    let on = self.on();
                    out.push_str(&format!(
                        "{on}{}:{}",
                        (b'A' + first) as char,
                        (b'A' + last) as char
                    ));
                }
                '#' => {
                    let on = self.on();
                    let at = self.at();
                    out.push_str(&format!("{on}{}#", cell_name(at)));
                }
                '~' => out.push_str(&(1 + self.rng.below(4)).to_string()),
                '?' => out.push_str(*self.rng.pick(&["\"a\"", "\"\"", "\"1\"", "\"b c\""])),
                '^' => {
                    out.push_str(&self.expression(depth - 1));
                    if chars.peek() == Some(&'^') {
                        out.push('^');
                        chars.next();
                    }
                }
                other => out.push(other),
            }
        }
        out
    }

    fn constant(&mut self) -> Value {
        match self.rng.below(20) {
            0..=10 => json!(self.rng.below(6)),
            11 | 12 => json!(self.rng.between(-3, 40)),
            13 => json!(0.1),
            14 => json!(2.5),
            15 => json!("a"),
            16 => json!(*self.rng.pick(&["1", "b c", "Qty", "x"])),
            17 => json!(self.rng.percent(50)),
            18 => json!({"e": *self.rng.pick(&["#N/A", "#DIV/0!", "#VALUE!"])}),
            _ => json!(1e10),
        }
    }

    fn note(&mut self, sheet: String, at: At, formula: &str) {
        let named = cells_read(&sheet, formula, &self.sheets);
        self.reads.extend(named);
        self.formulas.push((sheet, at, formula.to_owned()));
    }

    /// Where a step is taken: now and then at a cell that a formula reads, or where the last step was, so that one step
    /// meets what another left. Steps strewn over the sheets seldom do.
    fn place(&mut self) -> (String, At) {
        let aimed = match self.rng.below(100) {
            0..25 if !self.reads.is_empty() => Some(self.rng.pick(&self.reads).clone()),
            25..45 => self.last.clone(),
            _ => None,
        };
        let place = aimed
            .filter(|(sheet, _)| self.sheets.contains(sheet))
            .unwrap_or_else(|| (self.sheet(), self.at()));
        self.last = Some(place.clone());
        place
    }

    fn cell_ref(&mut self) -> String {
        let (sheet, at) = self.place();
        format!("{sheet}!{}", cell_name(at))
    }

    fn range_ref(&mut self) -> String {
        let (sheet, at) = self.place();
        let (first, last) = self.area();
        // The area starts at the place, or a row above it.
        let above = u32::from(at.0 > 1 && self.rng.percent(20));
        let first_row = at.0 - above;
        let last = (
            first_row + (last.0 - first.0) + above,
            at.1 + (last.1 - first.1),
        );
        format!("{sheet}!{}", range_name((first_row, at.1), last))
    }

    fn unused_sheet_name(&mut self) -> String {
        let free = SHEET_NAMES
            .iter()
            .find(|name| !self.sheets.iter().any(|held| held == *name));
        free.map_or_else(
            || format!("N{}", self.sheets.len()),
            |name| (*name).to_owned(),
        )
    }

    fn refers_to(&mut self) -> String {
        // A name's references carry their sheet, or they would mean the active one.
        let sheet = quoted(&self.sheet());
        match self.rng.below(5) {
            0 => "=0.25".to_owned(),
            1 => {
                let (first, last) = self.area();
                format!("=SUM({sheet}!${}:${})", spread(first), spread(last))
            }
            2 => {
                let at = self.at();
                format!("=OFFSET({sheet}!${},1,0)", spread(at))
            }
            3 => {
                let at = self.at();
                format!("={sheet}!${}", spread(at))
            }
            _ => {
                let (first, last) = self.area();
                format!("={sheet}!${}:${}", spread(first), spread(last))
            }
        }
    }

    fn step_kind(&mut self) -> &'static str {
        if let Some(around) = self.step
            && self.rng.percent(35)
            && let Some((name, _)) = STEPS.iter().find(|(name, _)| *name == around)
        {
            return name;
        }
        if self.precise && self.rng.percent(20) {
            return "number-format";
        }
        let kind = STEPS[self.rng.weighted(&self.weights).expect("some weight")].0;
        if on_table(kind) && self.tables.is_empty() {
            return "set";
        }
        kind
    }

    /// A formula for the cell `at`: now and then one that spills over, or else reads, the cells below it.
    fn formula_in(&mut self, at: At) -> String {
        if !self
            .rng
            .percent(if self.form == Some("spill") { 15 } else { 3 })
        {
            return self.formula();
        }
        let rows = 1 + self.rng.below(3) as u32;
        let below = range_name((at.0 + 1, at.1), (at.0 + rows, at.1));
        let test = cell_name(self.at());
        let rows = rows + 1;
        match self.rng.below(3) {
            0 => format!("=IF({test},SEQUENCE({rows}),SUM({below}))"),
            1 => format!("=IF({test},SUM({below}),SEQUENCE({rows}))"),
            _ => format!("=IFERROR(SEQUENCE({rows})/{test},COUNT({below}))"),
        }
    }

    /// The kinds of step a new case takes: entries, the kind it is made around, and some of the others.
    fn choose_kinds(&mut self) {
        let table = !self.tables.is_empty();
        self.weights = STEPS
            .iter()
            .map(|(name, weight)| {
                let kept = matches!(*name, "set" | "formula")
                    || self.step == Some(name)
                    || self.rng.percent(KINDS_KEPT);
                // In a workbook with tables, what can be done to a table is done more.
                let more = if table && on_table(name) { 3 } else { 1 };
                f64::from(if kept { weight * more } else { 0 })
            })
            .collect();
    }

    /// A table's name and the sheet it was made on.
    fn table(&mut self) -> (String, String) {
        let index = self.rng.below(self.tables.len().max(1));
        let sheet = self.sheets.get(index).unwrap_or(&self.sheets[0]).clone();
        let table = self.tables.get(index);
        (
            table.map_or(TABLE_NAMES[0], String::as_str).to_owned(),
            sheet,
        )
    }

    /// The step that makes the last column of a table a calculated one.
    fn column_formula(&mut self) -> Vec<Value> {
        let index = self.rng.below(self.tables.len().max(1));
        let table = self
            .tables
            .get(index)
            .map_or(TABLE_NAMES[0], String::as_str);
        let formula = *self.rng.pick(&[
            "[@Qty]*[@Price]",
            "[@Qty]*2",
            "E2+F2",
            "SUM(E2:F2)",
            "$A$1*E2",
            "SUM([Qty])",
            "SUM([@[Qty]:[Price]])",
            "COUNTA([@[Qty]:[Price]])",
            "SUM(E$2:E2)",
        ]);
        vec![
            json!("table-column-formula"),
            json!(table),
            json!(TABLE_COLUMNS[2]),
            json!(formula),
        ]
    }

    fn step(&mut self) -> Vec<Value> {
        let op = self.step_kind();
        let mut step = vec![json!(op)];
        match op {
            "set" => {
                if !self.reads.is_empty() && self.rng.percent(35) {
                    // A cell that a formula reads, and often a value that a condition turns on.
                    let (sheet, at) = self.rng.pick(&self.reads).clone();
                    step.push(json!(format!("{sheet}!{}", cell_name(at))));
                    if self.rng.percent(50) {
                        step.push(json!(self.rng.below(2)));
                        return step;
                    }
                } else {
                    step.push(json!(self.cell_ref()));
                }
                step.push(self.constant());
            }
            "formula" => {
                // Now and then a formula is typed again as it was: what it means can have changed since.
                let again = if self.formulas.is_empty() || !self.rng.percent(15) {
                    None
                } else {
                    Some(self.rng.pick(&self.formulas).clone())
                };
                let again = again.filter(|(sheet, ..)| self.sheets.contains(sheet));
                if let Some((sheet, at, formula)) = again {
                    step.push(json!(format!("{sheet}!{}", cell_name(at))));
                    step.push(json!(formula));
                    self.last = Some((sheet, at));
                    return step;
                }
                let (sheet, at) = self.place();
                step.push(json!(format!("{sheet}!{}", cell_name(at))));
                let formula = self.formula_in(at);
                self.note(sheet, at, &formula);
                step.push(json!(formula));
            }
            "type" => {
                step.push(json!(self.cell_ref()));
                step.push(json!(*self.rng.pick(&[
                    "5", "1.5", "50%", "'3", "TRUE", "abc", "1/2/2026", "#N/A", "=A1", "$3.00"
                ])));
            }
            "clear" => step.push(json!(self.range_ref())),
            "insert-rows" | "delete-rows" => {
                let (sheet, at) = self.place();
                step.push(json!(sheet));
                step.push(json!(at.0));
                step.push(json!(1 + self.rng.below(2)));
            }
            "insert-cols" | "delete-cols" => {
                let (sheet, at) = self.place();
                step.push(json!(sheet));
                step.push(json!(at.1));
                step.push(json!(1));
            }
            "copy" => {
                step.push(json!(self.range_ref()));
                step.push(json!(self.cell_ref()));
            }
            "fill-down" | "fill-right" => {
                let (sheet, at) = self.place();
                let more = 1 + self.rng.below(4) as u32;
                let last = if op == "fill-down" {
                    (at.0 + more, at.1)
                } else {
                    (at.0, at.1 + more)
                };
                step.push(json!(format!("{sheet}!{}", range_name(at, last))));
            }
            "sort" => {
                let (sheet, at) = self.place();
                let last = (
                    at.0 + 2 + self.rng.below(4) as u32,
                    at.1 + self.rng.below(3) as u32,
                );
                step.push(json!(format!("{sheet}!{}", range_name(at, last))));
                step.push(json!(1));
                step.push(json!(*self.rng.pick(&["asc", "desc"])));
                step.push(json!(false));
            }
            "add-sheet" => {
                let name = self.unused_sheet_name();
                let position = 1 + self.rng.below(self.sheets.len() + 1);
                self.sheets.insert(position - 1, name.clone());
                step.extend([json!(name), json!(position)]);
            }
            "delete-sheet" => {
                let (sheet, _) = self.place();
                let index = self
                    .sheets
                    .iter()
                    .position(|held| *held == sheet)
                    .expect("one of the sheets");
                step.push(json!(self.sheets[index]));
                if self.sheets.len() > 1 {
                    self.sheets.remove(index);
                }
            }
            "rename-sheet" => {
                let name = self.unused_sheet_name();
                let index = self.rng.below(self.sheets.len());
                step.extend([json!(self.sheets[index]), json!(name)]);
                self.sheets[index] = name;
            }
            "move-sheet" => {
                let from = self.rng.below(self.sheets.len());
                let to = self.rng.below(self.sheets.len());
                let sheet = self.sheets.remove(from);
                step.extend([json!(sheet), json!(to + 1)]);
                self.sheets.insert(to, sheet);
            }
            "name" => {
                let name = (*self.rng.pick(&NAMES)).to_owned();
                step.extend([json!(name), json!(self.refers_to())]);
                if !self.names.contains(&name) {
                    self.names.push(name);
                }
            }
            "delete-name" => step.push(json!(*self.rng.pick(&NAMES))),
            "rename-name" => {
                step.push(json!(*self.rng.pick(&NAMES)));
                step.push(json!(*self.rng.pick(&NAMES)));
            }
            "table-resize" => {
                // The tables start at E1 of the first sheets: longer or shorter. Excel does nothing, and says
                // nothing, when the new range is on another sheet.
                let index = self.rng.below(self.tables.len().max(1));
                let sheet = self.sheets.get(index).unwrap_or(&self.sheets[0]).clone();
                let last = 3 + self.rng.below(7);
                let table = self
                    .tables
                    .get(index)
                    .map_or(TABLE_NAMES[0], String::as_str);
                step.extend([json!(table), json!(format!("{sheet}!E1:G{last}"))]);
            }
            "table-column-formula" => return self.column_formula(),
            "table-rename" => {
                let index = self.rng.below(self.tables.len().max(1));
                let to = (*self.rng.pick(&TABLE_NAMES)).to_owned();
                let table = self
                    .tables
                    .get(index)
                    .map_or(TABLE_NAMES[0], String::as_str);
                step.extend([json!(table), json!(to)]);
                if !self.tables.contains(&to)
                    && let Some(held) = self.tables.get_mut(index)
                {
                    *held = to;
                }
            }
            "merge" | "unmerge" => {
                let (sheet, at) = self.place();
                let last = (
                    at.0 + self.rng.below(3) as u32,
                    at.1 + 1 + self.rng.below(2) as u32,
                );
                step.push(json!(format!("{sheet}!{}", range_name(at, last))));
            }
            "number-format" => {
                // Mostly a formula's own cell, whose value the format can change under precision as displayed.
                let own = if self.formulas.is_empty() || self.rng.percent(30) {
                    None
                } else {
                    Some(self.rng.pick(&self.formulas).clone())
                };
                let own = own.filter(|(sheet, ..)| self.sheets.contains(sheet));
                step.push(match own {
                    Some((sheet, at, _)) => json!(format!("{sheet}!{}", range_name(at, at))),
                    None => json!(self.range_ref()),
                });
                step.push(json!(*self.rng.pick(&[
                    "0",
                    "0.0",
                    "0%",
                    "0.00",
                    "General",
                    "_(* #,##0.00_);_(* (#,##0.00);_(* \"-\"??_);_(@_)",
                ])));
            }
            "hide-rows" | "show-rows" => {
                step.push(json!(self.sheet()));
                let first = 1 + self.rng.below(8);
                step.push(json!(first));
                // Down to the end of the sheet, as people hide what they do not use.
                let rest = self.rng.percent(15);
                step.push(json!(if rest {
                    1_048_577 - first
                } else {
                    1 + self.rng.below(3)
                }));
            }
            "filter" => {
                let (sheet, at) = self.place();
                let last = (
                    at.0 + 3 + self.rng.below(6) as u32,
                    at.1 + self.rng.below(3) as u32,
                );
                step.push(json!(format!("{sheet}!{}", range_name(at, last))));
                step.push(json!(1 + self.rng.below((last.1 - at.1 + 1) as usize)));
                step.push(json!(
                    *self.rng.pick(&[">1", "<3", "<>2", "=1", "=a", ">=2"])
                ));
            }
            "filter-off" | "filter-again" => step.push(json!(self.sheet())),
            "cut" | "paste-values" | "paste-transposed" => {
                step.push(json!(self.range_ref()));
                step.push(json!(self.cell_ref()));
            }
            "insert-cells" | "delete-cells" => {
                step.push(json!(self.range_ref()));
                step.push(json!(*self.rng.pick(&["rows", "rows", "cols"])));
            }
            "array" => {
                step.push(json!(self.range_ref()));
                step.push(json!(self.formula()));
            }
            "enter" => {
                step.push(json!(self.range_ref()));
                let formula = self.formula();
                let text = *self.rng.pick(&["1", "2", "a", ""]);
                step.push(json!(if self.rng.percent(70) {
                    formula.as_str()
                } else {
                    text
                }));
            }
            "data-table" => {
                let (sheet, at) = self.place();
                let first = (at.0 + 1, at.1 + 1);
                let last = (
                    first.0 + 1 + self.rng.below(3) as u32,
                    first.1 + self.rng.below(2) as u32,
                );
                step.push(json!(format!("{sheet}!{}", range_name(first, last))));
                let input = self.at();
                let input = json!(format!("{sheet}!{}", cell_name(input)));
                let row = self.rng.percent(30);
                step.push(if row { input.clone() } else { Value::Null });
                step.push(if row { Value::Null } else { input });
            }
            "iteration" => step.push(json!(self.rng.percent(75))),
            "table-add" => {
                let (sheet, at) = self.place();
                let last = (
                    at.0 + 2 + self.rng.below(4) as u32,
                    at.1 + self.rng.below(3) as u32,
                );
                step.push(json!(format!("{sheet}!{}", range_name(at, last))));
                let name = *self.rng.pick(&TABLE_NAMES);
                step.push(json!(name));
            }
            "table-unlist" => step.push(json!(self.table().0)),
            "table-totals" => {
                step.push(json!(self.table().0));
                step.push(json!(self.rng.percent(70)));
            }
            "table-total" => {
                step.push(json!(self.table().0));
                step.push(json!(*self.rng.pick(&TABLE_COLUMNS)));
                step.push(json!(*self.rng.pick(&[
                    "sum",
                    "count",
                    "average",
                    "max",
                    "countNums",
                    ""
                ])));
            }
            "table-column-rename" => {
                step.push(json!(self.table().0));
                step.push(json!(*self.rng.pick(&TABLE_COLUMNS)));
                step.push(json!(*self.rng.pick(&[
                    "Qty",
                    "Price",
                    "Amount",
                    "Net price"
                ])));
            }
            "table-insert-column" | "table-delete-column" => {
                step.push(json!(self.table().0));
                step.push(json!(*self.rng.pick(&TABLE_COLUMNS)));
            }
            "table-insert-row" | "table-delete-row" => {
                step.push(json!(self.table().0));
                step.push(json!(1 + self.rng.below(4)));
            }
            // An entry in a table, in its headers, or just below or beside it, where the table grows with it.
            "table-type" => {
                let sheet = self.table().1;
                let at = match self.rng.below(6) {
                    0 => (1, 5 + self.rng.below(4) as u32),
                    1 => (2 + self.rng.below(4) as u32, 8),
                    2 | 3 => (5 + self.rng.below(3) as u32, 5 + self.rng.below(3) as u32),
                    _ => (2 + self.rng.below(3) as u32, 5 + self.rng.below(3) as u32),
                };
                let cell = json!(format!("{sheet}!{}", cell_name(at)));
                let text = *self.rng.pick(&[
                    "1",
                    "2",
                    "7",
                    "Net",
                    "=[@Qty]*2",
                    "=E2+1",
                    "=SUM(E2:F2)",
                    "=[@Qty]+[@Price]",
                ]);
                return vec![json!("formula"), cell, json!(text)];
            }
            "calc-mode" => step.push(json!(*self.rng.pick(&["manual", "automatic", "automatic"]))),
            "calculate-sheet" => step.push(json!(self.sheet())),
            "paste-text" => {
                let (sheet, at) = self.place();
                step.push(json!(format!("{sheet}!{}", cell_name(at))));
                let rows: Vec<String> = (0..2 + self.rng.below(2))
                    .map(|_| {
                        let mut entry = || match self.rng.below(4) {
                            0 => format!("={}*2", 1 + self.rng.below(9)),
                            _ => (1 + self.rng.below(9)).to_string(),
                        };
                        format!("{}\t{}", entry(), entry())
                    })
                    .collect();
                step.push(json!(rows.join("\n")));
            }
            "calculate-range" => step.push(json!(self.range_ref())),
            _ => {}
        }
        step
    }

    fn workbook(&mut self) -> Case {
        let mut case = Case::default();
        if self.rng.percent(40) || self.form == Some("name") {
            for name in NAMES.iter().take(1 + self.rng.below(2)) {
                let refers = self.refers_to();
                case.names.push(((*name).to_owned(), refers));
                self.names.push((*name).to_owned());
            }
        }
        let tables =
            self.form == Some("table") || self.step.is_some_and(on_table) || self.rng.percent(15);
        if tables {
            // A second one has the same columns at the same places, so that a formula in it reads the same.
            let count = 1 + usize::from(self.sheets.len() > 1 && self.rng.percent(50));
            self.tables
                .extend(TABLE_NAMES[..count].iter().map(|name| (*name).to_owned()));
        }
        for index in 0..self.sheets.len() {
            let mut sheet = Sheet {
                name: self.sheets[index].clone(),
                ..Sheet::default()
            };
            for row in 1..=3 + self.rng.below(6) as u32 {
                sheet.cells.insert((row, 1), self.constant());
                if self.rng.percent(50) {
                    sheet.cells.insert((row, 2), self.constant());
                }
            }
            if index == 0 && self.tall > 0 {
                // Values that come again, a few of them texts, and a second column that may follow from the first.
                let follows = self.rng.percent(50);
                for row in 1..=self.tall {
                    let value = match self.rng.below(12) {
                        0 => json!(*self.rng.pick(&["a", "x", "1", "Qty"])),
                        1 => continue,
                        _ => json!(self.rng.below(9)),
                    };
                    sheet.cells.insert((row, 1), value);
                    let second = if follows {
                        json!(format!("=A{row}*2"))
                    } else {
                        json!(self.rng.below(5))
                    };
                    sheet.cells.insert((row, 2), second);
                }
            }
            if let Some(table) = self.tables.get(index).cloned() {
                // With the same formula in every row the column is a calculated one, which new rows get too.
                let calculated = self.rng.percent(60);
                for (column, name) in TABLE_COLUMNS.iter().enumerate() {
                    sheet.cells.insert((1, 5 + column as u32), json!(*name));
                    for row in 2..=4 {
                        let value = if column == 2 && (calculated || self.rng.percent(40)) {
                            json!("=[@Qty]*[@Price]")
                        } else {
                            json!(1 + self.rng.below(5))
                        };
                        sheet.cells.insert((row, 5 + column as u32), value);
                    }
                }
                // Rows for the table to grow into.
                if self.rng.percent(60) {
                    for at in (5..=9).flat_map(|row| [(row, 5), (row, 6)]) {
                        sheet.cells.insert(at, json!(1 + self.rng.below(5)));
                    }
                }
                sheet.tables.push((table, "E1:G4".to_owned()));
            }
            for _ in 0..2 + self.rng.below(9) {
                let at = self.at();
                if !(sheet.tables.is_empty() && sheet.arrays.is_empty()) && at.1 >= 5 {
                    continue;
                }
                let formula = self.formula_in(at);
                self.note(self.sheets[index].clone(), at, &formula);
                sheet.cells.insert(at, json!(formula));
            }
            if self.rng.percent(8) {
                let first = (6 + self.rng.below(3) as u32, 4);
                let last = (first.0 + self.rng.below(3) as u32, 4);
                sheet.cells.retain(|at, _| at.1 != 4);
                let formula = format!("={}", self.fill("%*2", 1));
                sheet.arrays.push((range_name(first, last), formula));
            }
            case.sheets.push(sheet);
        }
        case
    }
}

/// `B3` as `B$3`; the caller has written the first `$`.
fn spread(at: At) -> String {
    let name = cell_name(at);
    let split = name.find(|c: char| c.is_ascii_digit()).expect("a row");
    format!("{}${}", &name[..split], &name[split..])
}

/// The sheets, names and tables as they are called after `steps`, as far as the steps say.
fn known(case: &Case, steps: usize) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut sheets: Vec<String> = case.sheets.iter().map(|sheet| sheet.name.clone()).collect();
    let mut names: Vec<String> = case.names.iter().map(|(name, _)| name.clone()).collect();
    let mut tables: Vec<String> = case
        .sheets
        .iter()
        .flat_map(|sheet| &sheet.tables)
        .map(|(name, _)| name.clone())
        .collect();
    for step in &case.steps[..steps] {
        let text = |place: usize| {
            step.get(place)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        match step[0].as_str() {
            Some("add-sheet") => sheets.push(text(1)),
            Some("delete-sheet") if sheets.len() > 1 => sheets.retain(|sheet| *sheet != text(1)),
            Some("rename-sheet") => {
                for sheet in sheets.iter_mut().filter(|sheet| **sheet == text(1)) {
                    *sheet = text(2);
                }
            }
            Some("name") => names.push(text(1)),
            Some("table-rename") if !tables.contains(&text(2)) => {
                for table in tables.iter_mut().filter(|table| **table == text(1)) {
                    *table = text(2);
                }
            }
            _ => {}
        }
    }
    (sheets, names, tables)
}

/// Makes a case around `arm`. A change starts from `held`, the cases kept so far; without one, or for an arm
/// that makes new workbooks, the case is new.
pub(crate) fn make(arm: &str, held: Option<(&Case, &Case)>, rng: &mut Rng) -> Case {
    if let (Some(change), Some((case, other))) = (arm.strip_prefix("change/"), held) {
        return changed(change, case, other, rng);
    }
    let count = *rng.pick(&[1, 2, 2, 3]);
    let start = rng.below(SHEET_NAMES.len());
    let sheets = (0..count)
        .map(|i| SHEET_NAMES[(start + i) % SHEET_NAMES.len()].to_owned())
        .collect();
    let mut maker = Maker {
        rng,
        sheets,
        names: Vec::new(),
        tables: Vec::new(),
        formulas: Vec::new(),
        reads: Vec::new(),
        last: None,
        home: 75,
        precise: false,
        form: arm
            .strip_prefix("new/formula/")
            .or(arm.strip_prefix("new/tall/")),
        step: arm.strip_prefix("new/step/"),
        weights: Vec::new(),
        tall: 0,
        shared: None,
    };
    if arm.starts_with("new/tall/") {
        maker.tall = 17 + maker.rng.below(28) as u32;
    } else if maker.rng.percent(25) {
        maker.shared = Some(maker.range());
    }
    // In some cases most formulas read another sheet, in all those made around what is done to a sheet.
    if matches!(
        maker.step,
        Some("add-sheet" | "delete-sheet" | "rename-sheet" | "move-sheet")
    ) || maker.rng.percent(20)
    {
        maker.home = 30;
    }
    let formats = matches!(maker.step, Some("number-format" | "displayed-precision"));
    maker.precise = maker.rng.percent(if formats { 80 } else { 4 });
    let mut case = maker.workbook();
    maker.choose_kinds();
    if maker.precise {
        case.steps.push(vec![json!("displayed-precision")]);
    }
    if maker.step == Some("table-resize") && maker.rng.percent(60) {
        // New rows get the formula of a calculated column.
        case.steps.push(maker.column_formula());
    }
    for _ in 0..3 + maker.rng.below(12) {
        let step = maker.step();
        case.steps.push(step);
    }
    // These steps leave the most to do under manual calculation.
    let alone = matches!(
        maker.step,
        Some("calculate-sheet" | "calculate-range" | "table-resize" | "table-column-formula")
    );
    if maker.rng.percent(if alone { 60 } else { 25 }) {
        let sheet = maker.rng.pick(&case.sheets).name.clone();
        by_hand(&mut case.steps, &sheet, maker.rng);
    }
    case
}

/// Puts a run of the steps under manual calculation, with a calculation now and then: what is out of date
/// then lives through many edits, which it does not under automatic calculation.
fn by_hand(steps: &mut Vec<Vec<Value>>, sheet: &str, rng: &mut Rng) {
    let from = rng.below(steps.len() / 2 + 1);
    let mut after = steps.split_off(from);
    steps.push(vec![json!("calc-mode"), json!("manual")]);
    for step in after.drain(..) {
        steps.push(step);
        if rng.percent(20) {
            // A sheet calculated alone leaves work for the calculation after it.
            if rng.percent(30) {
                let op = *rng.pick(&["calculate-sheet", "calculate-due"]);
                steps.push(vec![json!(op), json!(sheet)]);
            }
            steps.push(vec![json!("calculate")]);
        }
    }
    if rng.percent(40) {
        steps.push(vec![json!("calc-mode"), json!("automatic")]);
    }
}

fn changed(change: &str, case: &Case, other: &Case, rng: &mut Rng) -> Case {
    let mut next = case.clone();
    let steps = next.steps.len();
    match change {
        "by-hand" => {
            let sheet = rng.pick(&case.sheets).name.clone();
            by_hand(&mut next.steps, &sheet, rng);
        }
        "drop-steps" if steps > 1 => {
            let first = rng.below(steps);
            let count = 1 + rng.below((steps - first).min(4));
            next.steps.drain(first..first + count);
        }
        "repeat-steps" if steps > 0 => {
            let first = rng.below(steps);
            let count = 1 + rng.below((steps - first).min(3));
            let again: Vec<_> = next.steps[first..first + count].to_vec();
            let place = first + count + rng.below(steps - first - count + 1);
            next.steps.splice(place..place, again);
        }
        "swap-steps" if steps > 1 => {
            let first = rng.below(steps - 1);
            next.steps.swap(first, first + 1);
        }
        // The other case's steps on this workbook. Its sheet names are replaced by this one's.
        "splice" if !other.steps.is_empty() => {
            let from = rng.below(other.steps.len());
            let mut text = Value::from(
                other.steps[from..]
                    .iter()
                    .take(6)
                    .cloned()
                    .map(Value::Array)
                    .collect::<Vec<_>>(),
            )
            .to_string();
            for (theirs, ours) in other.sheets.iter().zip(&case.sheets) {
                text = text.replace(&format!("{}!", theirs.name), &format!("{}!", ours.name));
                text = text.replace(
                    &format!("\"{}\"", theirs.name),
                    &format!("\"{}\"", ours.name),
                );
            }
            let taken: Vec<Vec<Value>> = serde_json::from_str(&text).unwrap_or_default();
            let place = rng.below(steps + 1);
            next.steps.splice(place..place, taken);
        }
        "change-cell" => {
            let sheet = rng.below(next.sheets.len());
            let mut maker = maker_after(case, 0, rng);
            let value = if maker.rng.percent(60) {
                json!(maker.formula())
            } else {
                maker.constant()
            };
            let cells = &mut next.sheets[sheet].cells;
            let held: Vec<At> = cells.keys().copied().collect();
            let at = if held.is_empty() || maker.rng.percent(30) {
                maker.at()
            } else {
                *maker.rng.pick(&held)
            };
            cells.insert(at, value);
        }
        _ => {
            let place = rng.below(steps + 1);
            let mut maker = maker_after(case, place, rng);
            let made: Vec<_> = (0..1 + maker.rng.below(3)).map(|_| maker.step()).collect();
            next.steps.splice(place..place, made);
        }
    }
    next.steps.truncate(60);
    next
}

fn maker_after<'a>(case: &Case, steps: usize, rng: &'a mut Rng) -> Maker<'a> {
    let (sheets, names, tables) = known(case, steps);
    let mut formulas = Vec::new();
    let mut reads = Vec::new();
    for sheet in &case.sheets {
        for (at, value) in &sheet.cells {
            if let Some(formula) = value.as_str().filter(|text| text.starts_with('=')) {
                reads.extend(cells_read(&sheet.name, formula, &sheets));
                formulas.push((sheet.name.clone(), *at, formula.to_owned()));
            }
        }
    }
    // Where the step before was taken, if it names a cell.
    let last = steps
        .checked_sub(1)
        .and_then(|before| case.steps[before].get(1)?.as_str()?.rsplit_once('!'))
        .and_then(|(sheet, area)| Some((sheet.to_owned(), parse_cell(area.split(':').next()?)?)));
    Maker {
        rng,
        sheets,
        names,
        tables,
        formulas,
        reads,
        last,
        home: 75,
        precise: case.steps[..steps]
            .iter()
            .any(|step| step[0] == "displayed-precision"),
        form: None,
        step: None,
        weights: STEPS.iter().map(|(_, weight)| f64::from(*weight)).collect(),
        tall: 0,
        shared: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::read_step;

    #[test]
    fn the_cells_a_formula_names() {
        let named = |text| {
            named_cells(text)
                .into_iter()
                .map(cell_name)
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(
            named("=IF($A$1,SUM(B2:B4),'T-2'!C3)+LOG10(D5)"),
            "A1 B2 B4 D5"
        );
    }

    #[test]
    fn the_cells_read_on_other_sheets() {
        let sheets = ["Data".to_owned(), "T-2".to_owned()];
        let read = cells_read("Data", "=A1+'T-2'!$C3*SUM('T-2'!B2:B4)", &sheets);
        let on = |sheet: &str, at| (sheet.to_owned(), at);
        assert_eq!(
            read,
            [
                on("Data", (1, 1)),
                on("Data", (4, 2)),
                on("T-2", (3, 3)),
                on("T-2", (2, 2))
            ]
        );
    }

    fn on_grid(text: &str) -> bool {
        text.rsplit_once('!')
            .is_some_and(|(_, at)| at.split(':').all(|part| parse_cell(part).is_some()))
    }

    /// Every arm makes cases whose steps the replay reads, the same ones for the same seed.
    #[test]
    fn every_arm_makes_readable_cases_again_and_again() {
        let mut held: Vec<Case> = Vec::new();
        for arm in arms() {
            for seed in 0..20 {
                let pair = held.first().zip(held.last());
                let case = make(&arm, pair, &mut Rng::tagged(seed, &arm));
                assert_eq!(case, make(&arm, pair, &mut Rng::tagged(seed, &arm)));
                for step in &case.steps {
                    let op = step[0].as_str().unwrap();
                    read_step(op, &step[1..])
                        .unwrap_or_else(|why| panic!("{arm}: {step:?}: {why}"));
                    if matches!(op, "set" | "formula") {
                        assert!(on_grid(step[1].as_str().unwrap()));
                    }
                }
                for formula in case.formulas() {
                    assert!(
                        !formula.contains(['@', '~', '?', '|']) || formula.contains("[@"),
                        "{formula}"
                    );
                }
                held.push(case);
            }
        }
    }
}
