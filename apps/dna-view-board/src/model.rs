//! The rules of a board: which lists a workbook has, what their columns hold, which values make the lanes, and the
//! formulas that ask the engine for counts, totals and rows. The view works out no number itself.

pub(crate) use dna_kit::array_text::{typed, values};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{RawValue, SourceRef, TableInfo, TablePart, WorkbookCell, address::column_letters};
use std::collections::BTreeMap;

/// The most lanes drawn without being asked for. The rest stand together in one more.
pub const LANES: usize = 12;
/// A column with more different values than this makes no lanes.
pub const VALUES: u32 = 200;
/// The most groups of rows across the lanes.
pub const BANDS: usize = 12;
/// The cards of one lane at first, and with bands across the lanes.
pub const CARDS: u32 = 20;
pub const BAND_CARDS: u32 = 6;
/// The columns of a list that are looked at. A wider list has the rest in the Row panel.
pub const COLUMNS: usize = 60;
/// The rows at the top of a worksheet in which a list can begin.
pub const HEAD: u32 = 40;
/// How many fields a card shows until the person chooses.
const FIELDS: usize = 4;

/// What the rows come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Table,
    /// A name that stands for a list, also one that a formula spills.
    Named,
    /// A header row with rows under it on a worksheet, with no table made of it.
    Plain,
}

/// A list of the workbook: rows under a row of headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub kind: Kind,
    /// The name of its worksheet, as a formula writes it before an address.
    pub sheet: String,
    pub area: Area,
    pub headers: u32,
    pub totals: u32,
    pub columns: Vec<String>,
    /// For each column of a table, whether a new row calculates it.
    pub calculated: Vec<bool>,
}

impl Source {
    /// What the workbook knows this list by when its name changes: the table, or the first cell.
    pub fn place(&self) -> Option<SourceRef> {
        let at = self.area.0;
        match self.kind {
            Kind::Table => Some(SourceRef::Table { name: self.name.clone(), part: TablePart::All }),
            Kind::Plain | Kind::Named => Some(SourceRef::Cells { sheet: Sheet(at.0, at.1), areas: vec![Area(at, at)] }),
        }
    }

    pub fn table(table: TableInfo) -> Self {
        Self { name: table.name, kind: Kind::Table, sheet: String::new(), area: table.area, headers: table.headers, totals: table.totals, columns: table.columns, calculated: table.calculated }
    }

    /// The rows between the headers and the totals.
    pub fn body(&self) -> Option<Area> {
        let Area(first, last) = self.area;
        let (top, bottom) = (first.2 + self.headers, last.2.checked_sub(self.totals)?);
        (top <= bottom).then_some(Area(Key(first.0, first.1, top, first.3), Key(last.0, last.1, bottom, last.3)))
    }

    pub fn rows(&self) -> u32 {
        self.body().map_or(0, |body| body.1.2 - body.0.2 + 1)
    }

    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.eq_ignore_ascii_case(name))
    }

    /// The cell of a column in a row of the worksheet.
    pub fn cell(&self, row: u32, column: usize) -> Key {
        let first = self.area.0;
        Key(first.0, first.1, row, first.3 + column as u32)
    }

    fn address(&self, from: usize, to: usize) -> String {
        let Some(body) = self.body() else { return "#REF!".into() };
        let at = |column: usize, row: u32| format!("${}${row}", column_letters(self.area.0.3 + column as u32));
        format!("{}{}:{}", self.sheet, at(from, body.0.2), at(to, body.1.2))
    }

    /// A column's cells without its header, as a formula reads them.
    pub fn reads(&self, column: usize) -> String {
        match self.kind {
            Kind::Table => {
                let name: String = self.columns[column].chars()
                    .flat_map(|letter| matches!(letter, '[' | ']' | '#' | '\'' | '@').then_some('\'').into_iter().chain([letter]))
                    .collect();
                format!("{}[{name}]", self.name)
            }
            Kind::Named => format!("INDEX(DROP({},1),0,{})", self.name, column + 1),
            Kind::Plain => self.address(column, column),
        }
    }

    /// All rows of the list, no wider than is looked at.
    fn whole(&self) -> String {
        let (all, wide) = match self.kind {
            Kind::Table => (self.name.clone(), self.columns.len()),
            Kind::Named => (format!("DROP({},1)", self.name), self.columns.len()),
            Kind::Plain => return self.address(0, self.columns.len().clamp(1, COLUMNS) - 1),
        };
        if wide > COLUMNS { format!("TAKE({all},,{COLUMNS})") } else { all }
    }
}

/// How a worksheet's name stands before an address.
pub fn sheet_prefix(name: &str) -> String {
    format!("'{}'!", name.replace('\'', "''"))
}

/// The lists on a worksheet that nobody made a table of, from its top cells: a row of texts side by side with rows under
/// it. Cells of the lists `taken` are left out. Without one of those the widest row of headers comes first, however it
/// stands; any other list has to stand apart, with empty cells around its headers. A formula can have made the headers,
/// the rows or both. Where each list ends is not known yet.
pub fn plains(used: Area, cells: &[WorkbookCell], taken: &[Area]) -> Vec<(Area, Vec<String>)> {
    let mut rows = BTreeMap::<u32, BTreeMap<u32, &WorkbookCell>>::new();
    for cell in cells.iter().filter(|cell| !cell.text.is_empty() && !taken.iter().any(|area| within(*area, cell.at))) {
        rows.entry(cell.at.2).or_default().insert(cell.at.3, cell);
    }
    let count = |row: u32, first: u32, last: u32| rows.get(&row).map_or(0, |held| held.range(first..=last).count() as u32);
    let mut heads: Vec<(u32, u32, u32)> = Vec::new();
    for (row, held) in &rows {
        let mut run = None;
        let mut best: Option<(u32, u32, u32)> = None;
        for (column, cell) in held {
            let start = match (matches!(cell.shown.value, RawValue::Text(_)), run) {
                (false, _) => { run = None; continue }
                (true, Some((start, last))) if last + 1 == *column => start,
                (true, _) => { heads.extend(best.take()); *column }
            };
            run = Some((start, *column));
            let wide = column - start + 1;
            if wide >= 2 && count(row + 1, start, *column) * 2 >= wide && count(row + 2, start, *column) > 0 {
                best = Some((*row, start, *column));
            }
        }
        heads.extend(best);
    }
    heads.sort_by_key(|(row, first, last)| (std::cmp::Reverse(last - first), *row));
    let mut found: Vec<(u32, u32, u32, u32)> = Vec::new();
    for (row, first, last) in heads {
        let apart = count(row, first.saturating_sub(1), last + 1) == last - first + 1 && row.checked_sub(1).is_none_or(|above| count(above, first, last) <= 1);
        let bottom = (row + 1..).take_while(|below| count(*below, first, last) > 0).last().unwrap_or(row);
        let meets = found.iter().any(|(top, end, left, right)| row <= *end && *top <= bottom && first <= *right && *left <= last);
        if !meets && (apart || found.is_empty() && taken.is_empty()) {
            found.push((row, bottom, first, last));
        }
    }
    let at = |row, column| Key(used.0.0, used.0.1, row, column);
    found.into_iter().map(|(row, _, first, last)| {
        (Area(at(row, first), at(used.1.2, last)), titles(first, (first..=last).map(|column| rows[&row][&column].text.clone()).collect()))
    }).collect()
}

pub(crate) fn within(Area(first, last): Area, at: Key) -> bool {
    (first.0, first.1) == (at.0, at.1) && (first.2..=last.2).contains(&at.2) && (first.3..=last.3).contains(&at.3)
}

/// Headers as the columns are called: two alike are told apart by their letters, and an empty one is called by its own.
pub(crate) fn titles(first: u32, mut columns: Vec<String>) -> Vec<String> {
    for index in 0..columns.len() {
        let letters = || column_letters(first + index as u32);
        if columns[index].trim().is_empty() {
            columns[index] = letters();
        } else if columns[..index].iter().any(|before| before.eq_ignore_ascii_case(&columns[index])) {
            columns[index] = format!("{} ({})", columns[index], letters());
        }
    }
    columns
}

/// The columns of a list, from the cells of its first row.
pub fn headers(area: Area, cells: &[WorkbookCell]) -> Vec<String> {
    let Area(first, last) = area;
    titles(first.3, (first.3..=last.3)
        .map(|column| cells.iter().find(|cell| cell.at == Key(first.0, first.1, first.2, column)).map_or_else(String::new, |cell| cell.text.clone()))
        .collect())
}

/// Asks how many rows each of these lists has before the first empty row, for lists that reach to the end of what is
/// used on their worksheet.
pub fn lengths(lists: &[Source]) -> String {
    let one = |list: &Source| {
        let all = list.whole();
        format!("IFERROR(MATCH(0,BYROW({all},LAMBDA(r,COUNTA(r))),0)-1,ROWS({all}))")
    };
    format!("=HSTACK({})", lists.iter().map(one).collect::<Vec<_>>().join(","))
}

/// What a column holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fact {
    pub different: u32,
    pub numbers: u32,
    pub blanks: u32,
    pub rows: u32,
    /// The lowest and highest number, and the same as dates.
    pub range: (String, String),
    pub days: (String, String),
    pub date: bool,
    pub formula: bool,
}

impl Fact {
    fn filled(&self) -> u32 {
        self.rows.saturating_sub(self.blanks)
    }

    /// Whether its sum says something: it is for numbers, also when one of them is missing or an error.
    pub fn adds(&self) -> bool {
        !self.date && self.numbers > 0 && self.numbers * 2 >= self.filled()
    }

    pub fn number(&self) -> bool {
        self.numbers > 0 && self.numbers == self.filled()
    }

    /// Whether each of its values can be a lane.
    pub fn lanes(&self) -> bool {
        self.filled() > 0 && self.different <= VALUES
    }

    /// Whether its largest values say something: dates and measures have a range instead.
    fn few(&self) -> bool {
        (1..=DRAWN).contains(&self.different) && self.filled() > 0 && !self.date && (!self.number() || self.different <= 12)
    }

    pub fn told(&self) -> String {
        let blank = match self.blanks {
            0 => String::new(),
            count => format!(", {} blank", grouped(count)),
        };
        if self.filled() == 0 {
            return "Empty".into();
        }
        let what = if self.date && self.number() {
            format!("Dates from {} to {}", self.days.0, self.days.1)
        } else if self.number() && self.different > 12 {
            format!("Numbers from {} to {}", self.range.0, self.range.1)
        } else {
            let values = self.different - u32::from(self.blanks > 0).min(self.different);
            if values == 1 { "One value".into() } else { format!("{} different values", grouped(values)) }
        };
        what + &blank
    }
}

/// A count with its thousands apart.
pub fn grouped(count: u32) -> String {
    let digits = count.to_string();
    digits.char_indices().flat_map(|(at, digit)| (at > 0 && (digits.len() - at) % 3 == 0).then_some(',').into_iter().chain([digit])).collect()
}

/// Asks the engine about every column at once.
pub fn facts_of(source: &Source) -> String {
    let whole = source.whole();
    let day = "\"d mmm yyyy\"";
    let number = "\"#,##0.##\"";
    let each = |body: &str| format!("BYCOL(all,LAMBDA(c,IFERROR({body},0)))");
    format!(
        "=LET(all,{whole},VSTACK({}))",
        [
            each("ROWS(UNIQUE(c))"), each("COUNT(c)"), each("SUM(--IF(ISERROR(c),FALSE,c=\"\"))"),
            each(&format!("TEXT(MIN(c),{number})")), each(&format!("TEXT(MAX(c),{number})")),
            each(&format!("TEXT(MIN(c),{day})")), each(&format!("TEXT(MAX(c),{day})")),
        ].join(",")
    )
}

/// Reads the answer to [`facts_of`]. The first cells of the list say which columns are dates and which are formulas.
pub fn facts(source: &Source, literal: &str, sample: &[Card]) -> Vec<Fact> {
    let values = values(literal);
    let wide = source.columns.len().min(COLUMNS);
    if values.len() != wide * 7 {
        return Vec::new();
    }
    let count = |row: usize, column: usize| values[row * wide + column].parse::<f64>().unwrap_or(0.0) as u32;
    let text = |row: usize, column: usize| values[row * wide + column].trim_end_matches('.').to_owned();
    (0..wide).map(|column| Fact {
        different: count(0, column),
        numbers: count(1, column),
        blanks: count(2, column),
        rows: source.rows(),
        range: (text(3, column), text(4, column)),
        days: (text(5, column), text(6, column)),
        date: sample.iter().any(|card| card.fields[column].date),
        formula: sample.iter().any(|card| card.fields[column].formula),
    }).collect()
}

/// What a column is called whose values are steps.
const STEPS: [&str; 9] = ["status", "stage", "state", "phase", "step", "progress", "priority", "done", "outcome"];

/// The column that makes the best lanes: a few values that repeat, typed rather than worked out. `None` leaves the
/// choice to the person.
pub fn suggested(source: &Source, facts: &[Fact]) -> Option<usize> {
    let step = |column: usize| {
        let name = source.columns[column].to_lowercase();
        STEPS.iter().position(|step| name.split(|letter: char| !letter.is_alphabetic()).any(|word| word == *step)).unwrap_or(STEPS.len())
    };
    // A list that was just made has no value yet, so its headers have to say it.
    if facts.iter().all(|fact| fact.filled() == 0) {
        return (0..facts.len()).filter(|column| step(*column) < STEPS.len()).min_by_key(|column| step(*column));
    }
    facts.iter().enumerate()
        .filter(|(_, fact)| source.kind != Kind::Table || !fact.formula)
        .filter(|(_, fact)| fact.numbers == 0 && (2..=LANES as u32).contains(&fact.different))
        .filter(|(_, fact)| fact.different < fact.rows && fact.blanks * 2 <= fact.rows)
        // A step is usually written after what it is about, so the later of two equal columns.
        .min_by_key(|(column, fact)| (step(*column), fact.different.abs_diff(5), std::cmp::Reverse(*column)))
        .map(|(column, _)| column)
        // A list that has only begun repeats nothing yet, and its headers still say it.
        .or_else(|| facts.iter().enumerate()
            .filter(|(column, fact)| step(*column) < STEPS.len() && !fact.formula && fact.numbers == 0 && fact.different <= LANES as u32)
            .min_by_key(|(column, _)| step(*column)).map(|(column, _)| column))
}

/// What a list is worth as a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// A column says how far each row is.
    Steps,
    /// A column has a few values that repeat.
    Groups,
    Poor(&'static str),
}

/// Whether the name of a column says that its values are steps.
pub fn is_step(name: &str) -> bool {
    name.to_lowercase().split(|letter: char| !letter.is_alphabetic()).any(|word| STEPS.contains(&word))
}

/// The columns that could make lanes, the best first: typed values that repeat, then formulas that do, then months.
pub fn choices(source: &Source, facts: &[Fact]) -> Vec<Axis> {
    let value = |column: usize| Axis { column, month: false };
    let mut all: Vec<Axis> = suggested(source, facts).map(value).into_iter().collect();
    let mut add = |more: &dyn Fn(usize, &Fact) -> bool, month: bool| for (column, fact) in facts.iter().enumerate() {
        if more(column, fact) && !all.iter().any(|axis| axis.column == column) {
            all.push(Axis { column, month });
        }
    };
    let repeats = |fact: &Fact| (2..=LANES as u32).contains(&fact.different) && fact.different < fact.rows && fact.blanks * 2 <= fact.rows && !fact.date;
    add(&|column, fact| repeats(fact) && !fact.formula && (fact.numbers == 0 || is_step(&source.columns[column])), false);
    add(&|_, fact| repeats(fact) && fact.formula && fact.numbers == 0, false);
    add(&|_, fact| fact.date && fact.number() && fact.rows > 1, true);
    all
}

pub fn fit(source: &Source, facts: &[Fact], choices: &[Axis]) -> Fit {
    let filled = || facts.iter().filter(|fact| fact.filled() > 0);
    match choices {
        // A list with one row for each step, such as the limits of the lanes, begins with that column.
        [first, ..] if first.column == 0 && !first.month && facts[0].rows > 1 && facts[0].different == facts[0].rows => Fit::Poor("Each row has a value of its own, so every lane would have one card."),
        [first, ..] if !first.month && is_step(&source.columns[first.column]) => Fit::Steps,
        [_, ..] => Fit::Groups,
        _ if source.rows() < 3 => Fit::Poor("It has too few rows to form groups."),
        _ if filled().filter(|fact| fact.number()).count() * 2 > filled().count() => Fit::Poor("It is mostly numbers, and no column says where a row belongs."),
        _ => Fit::Poor("No column has a few values that come back, so nothing makes lanes."),
    }
}

/// Whether the list is a header and one empty row, as a table is that was just made.
pub fn begins(facts: &[Fact]) -> bool {
    !facts.is_empty() && facts.iter().all(|fact| fact.rows == 1 && fact.blanks == 1)
}

/// How many rows a list has, in words.
pub fn rows_text(source: &Source, facts: &[Fact]) -> String {
    let rows = if begins(facts) { 0 } else { source.rows() };
    format!("{} {}", grouped(rows), if rows == 1 { "row" } else { "rows" })
}

/// The columns a group can add up.
pub fn numbers(facts: &[Fact]) -> Vec<usize> {
    facts.iter().enumerate().filter(|(_, fact)| fact.adds()).map(|(column, _)| column).collect()
}

/// The column a card is named by: the first text that tells the rows apart.
pub fn title(facts: &[Fact], taken: &[usize]) -> usize {
    let bare = facts.iter().all(|fact| fact.filled() == 0);
    let free = || facts.iter().enumerate().filter(|(column, fact)| !taken.contains(column) && (bare || fact.filled() > 0));
    free().find(|(_, fact)| fact.numbers == 0 && fact.different * 2 > fact.rows)
        .or_else(|| free().find(|(_, fact)| fact.numbers == 0))
        .or_else(|| free().next())
        .map_or(0, |(column, _)| column)
}

/// The fields of a card until the person chooses.
pub fn fields(facts: &[Fact], taken: &[usize]) -> Vec<usize> {
    let bare = facts.iter().all(|fact| fact.filled() == 0);
    facts.iter().enumerate().filter(|(column, fact)| !taken.contains(column) && (bare || fact.filled() > 0)).map(|(column, _)| column).take(FIELDS).collect()
}

/// Why a card keeps its value of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The workbook is open for reading only.
    Reading,
    /// The person wants it so for this board.
    Off,
    Month,
    Formula,
    /// A formula makes the whole list.
    Spilled,
    /// The worksheet is protected, and the cells are locked.
    Locked,
}

impl Hold {
    pub fn told(self, source: &Source, column: usize) -> String {
        let name = &source.columns[column];
        match self {
            Self::Reading => "This workbook is open for reading only, so the cards stay where they are.".into(),
            Self::Off => "Moving cards is switched off for this board. Cards, in the bar above, switches it on.".into(),
            Self::Month => format!("A month is no day, so a card can't be dropped on one. Change {name} in the card's row, and the card moves."),
            Self::Formula => format!("{name} is worked out by a formula, so the cards move by themselves when its inputs change."),
            Self::Spilled => "A formula makes these rows, so the cards move by themselves when its inputs change. To move cards by hand, make a board of the list that the formula reads.".into(),
            Self::Locked => format!("The worksheet is protected and {name} is locked, so the cards stay where they are. Unprotect the sheet or unlock that column to move them."),
        }
    }
}

/// What a board groups by: the values of a column, or the months of its dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    pub column: usize,
    pub month: bool,
}

/// The lanes of an error, and of what is no date where the lanes are months. Neither is a value that a card can be given.
const ERRORS: &str = "(Error)";
const NO_DATE: &str = "(No date)";

/// A text longer than this is compared by its two ends and its length: a formula holds no longer one.
pub(crate) const LONG_TEXT: usize = 240;

impl Axis {
    /// The value of each row: nothing for an empty cell, and a word for an error.
    fn value(self, source: &Source) -> String {
        let cells = source.reads(self.column);
        if self.month {
            format!("LET(v,{cells},IF(ISNUMBER(v),INT(v)-DAY(v)+1,IF(ISERROR(v),\"{ERRORS}\",IF(v=\"\",\"\",\"{NO_DATE}\"))))")
        } else {
            format!("LET(v,{cells},IFERROR(IF(v=\"\",\"\",v),\"{ERRORS}\"))")
        }
    }

    /// The same as it is compared.
    fn key(self, source: &Source) -> String {
        compared(&self.value(source))
    }
}

/// A value as it is compared with others. A number in a formula has 15 digits, and one that was worked out can have more:
/// 8:00 is a third of a day.
fn compared(value: &str) -> String {
    format!("LET(v,{value},IF(ISNUMBER(v),IFERROR(ROUND(v,14-INT(LOG10(ABS(v)+(v=0)))),v),IF(LEN(v)>{LONG_TEXT},LEFT(v,120)&\"…\"&RIGHT(v,100)&LEN(v),v)))")
}

/// Which rows the board is about: those with a text in them, and those with one value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Only {
    /// Rows with nothing in them are left out. Only a list where every column has an empty cell can have one.
    pub written: bool,
    pub search: String,
    pub value: Option<(usize, String)>,
}

impl Only {
    pub fn all(&self) -> bool {
        self.search.trim().is_empty() && self.value.is_none()
    }

    fn rows(&self, source: &Source) -> String {
        let mut tests = Vec::new();
        if self.written {
            tests.push(format!("BYROW({},LAMBDA(r,COUNTA(r)>0))", source.whole()));
        }
        if !self.search.trim().is_empty() {
            // What a person types is text to find, also when Excel's search gives it a meaning.
            let text: String = self.search.trim().chars().flat_map(|letter| matches!(letter, '*' | '?' | '~').then_some('~').into_iter().chain([letter])).collect();
            tests.push(format!("BYROW({},LAMBDA(r,OR(ISNUMBER(SEARCH({},r)))))", source.whole(), quoted(&text)));
        }
        if let Some((column, entry)) = &self.value {
            tests.push(format!("({}={})", Axis { column: *column, month: false }.key(source), compared(&constant(entry))));
        }
        if tests.is_empty() { format!("SEQUENCE(ROWS({}))>0", source.reads(0)) } else { format!("1*{}>0", tests.join("*")) }
    }
}

pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// A value as a formula writes it.
pub(crate) fn constant(entry: &str) -> String {
    let text = entry.strip_prefix('\'').unwrap_or(entry);
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() > LONG_TEXT {
        let part = |units: &[u16]| String::from_utf16_lossy(units);
        return quoted(&format!("{}…{}{}", part(&units[..120]), part(&units[units.len() - 100..]), units.len()));
    }
    if entry.starts_with('\'') {
        return quoted(text);
    }
    if entry.parse::<f64>().is_ok_and(f64::is_finite) || matches!(entry, "TRUE" | "FALSE") { entry.into() } else { quoted(entry) }
}

/// A value of a column, with the number of rows that have it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// As it is shown.
    pub text: String,
    /// As it is typed in a cell, with an apostrophe before a text that would be read as something else.
    pub entry: String,
    pub count: u32,
}

impl Group {
    /// Whether both are the same value. 11.6% and 12.4% can be shown as 12%, and the number 7 is another than the text 7.
    pub fn is(&self, other: &Self) -> bool {
        match (self.entry.parse::<f64>(), other.entry.parse::<f64>()) {
            (Ok(one), Ok(other)) => format!("{one:.14e}") == format!("{other:.14e}"),
            (Err(_), Err(_)) => same(&self.entry, &other.entry),
            _ => false,
        }
    }

    /// Whether a card can be given this value.
    pub fn open(&self) -> bool {
        ![ERRORS, NO_DATE].contains(&self.text.as_str())
    }
}

/// Tells groups apart that are shown alike.
fn told_apart(groups: &mut [Group]) {
    let alike: Vec<bool> = groups.iter().map(|group| groups.iter().filter(|own| same(&own.text, &group.text)).count() > 1).collect();
    for (group, _) in groups.iter_mut().zip(alike).filter(|(_, alike)| *alike) {
        if group.entry.parse::<f64>().is_err() {
            group.text += " (text)";
        } else if group.text != group.entry {
            group.text = format!("{} ({})", group.text, group.entry);
        }
    }
}

/// Asks for the values of a column with the text each is shown as and its number of rows, in the order of the list.
pub fn counts(source: &Source, axis: Axis, only: &Only, format: &str) -> String {
    let format = if axis.month { "mmm yyyy" } else { format };
    format!(
        "=LET(c,{},k,{},IF(SUM(--k)=0,\"\",LET(a,FILTER(c,k),n,{},u,UNIQUE(n),x,XMATCH(n,u),w,INDEX(a,XMATCH(u,n)),HSTACK(w,IF(ISTEXT(w),w,TEXT(w,{})),DROP(FREQUENCY(x,SEQUENCE(ROWS(u))),-1)))))",
        axis.value(source), only.rows(source), compared("a"), quoted(format)
    )
}

/// A text as it is typed so that a cell keeps it as text.
fn as_text(text: &str) -> String {
    let read = text.starts_with(|first: char| first.is_ascii_digit() || matches!(first, '=' | '+' | '-' | '@' | '\'' | '.' | '('))
        || ["TRUE", "FALSE"].iter().any(|word| word.eq_ignore_ascii_case(text));
    if read { format!("'{text}") } else { text.into() }
}

/// Reads the answer to [`counts`].
pub fn counted(literal: &str) -> Vec<Group> {
    typed(literal).chunks_exact(3)
        .filter_map(|row| Some(Group {
            entry: if row[0].1 { as_text(&row[0].0) } else { row[0].0.clone() },
            text: row[1].0.clone(),
            count: row[2].0.parse::<f64>().ok()? as u32,
        }))
        .collect()
}

/// The most different values of a column whose largest are drawn in the overview.
const DRAWN: u32 = VALUES;
const LARGEST: usize = 4;

/// Asks for the largest groups of every column that has few enough values, for the overview of the columns. An
/// apostrophe stands before a text, and characters that no cell has part the values.
pub fn largest_of(source: &Source, facts: &[Fact]) -> Option<String> {
    let columns: Vec<String> = facts.iter().enumerate()
        .map(|(column, fact)| if fact.few() { format!(
            "LET(c,{},u,UNIQUE(c),n,DROP(FREQUENCY(XMATCH(c,u),SEQUENCE(ROWS(u))),-1),TEXTJOIN(CHAR(30),FALSE,TAKE(SORTBY(IF(ISTEXT(u),\"'\",\"\")&u&CHAR(31)&n,-n),{LARGEST})))",
            Axis { column, month: false }.key(source)
        ) } else { "\"\"".into() })
        .collect();
    facts.iter().any(Fact::few).then(|| format!("=HSTACK({})", columns.join(",")))
}

/// Reads the answer to [`largest_of`]: for each column its largest values.
pub fn largest(literal: &str) -> Vec<Vec<Group>> {
    values(literal).iter().map(|text| text.split('\u{1e}').filter_map(|one| {
        let (value, count) = one.rsplit_once('\u{1f}')?;
        let (text, entry) = match value.strip_prefix('\'') {
            Some(text) => (text, as_text(text)),
            None => (value, value.into()),
        };
        Some(Group { text: text.into(), entry, count: count.parse::<f64>().ok()? as u32 })
    }).collect()).collect()
}

/// Excel compares text without regard to case, and so does a board.
pub fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// The groups in the order they are drawn, and those that stand together in one more at the end. First come the
/// values `known`: the column's own list of values, in the order of its author, and what the person added. Dates and
/// numbers go up. A group without a value is the last.
pub fn arranged(counted: &[Group], known: &[String], most: usize, hide_empty: bool) -> (Vec<Group>, Vec<Group>) {
    let mut groups: Vec<Group> = Vec::new();
    for text in known {
        if groups.iter().any(|group| same(&group.text, text)) {
            continue;
        }
        let found = counted.iter().find(|group| same(&group.text, text));
        groups.push(found.cloned().unwrap_or_else(|| Group { text: text.clone(), entry: text.clone(), count: 0 }));
    }
    let mut others: Vec<Group> = counted.iter().filter(|group| !known.iter().any(|text| same(text, &group.text))).cloned().collect();
    if others.iter().all(|group| group.entry.is_empty() || group.entry.parse::<f64>().is_ok()) {
        others.sort_by(|one, other| one.entry.parse::<f64>().unwrap_or(f64::MAX).total_cmp(&other.entry.parse::<f64>().unwrap_or(f64::MAX)));
    }
    groups.extend(others);
    told_apart(&mut groups);
    if let Some(at) = groups.iter().position(|group| group.text.is_empty()) {
        let blank = groups.remove(at);
        groups.push(blank);
    }
    if hide_empty {
        groups.retain(|group| group.count > 0);
    }
    if groups.len() <= most {
        return (groups, Vec::new());
    }
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(groups[*at].count));
    let drawn: std::collections::BTreeSet<usize> = order.into_iter().take(most).collect();
    let (shown, rest): (Vec<_>, Vec<_>) = groups.into_iter().enumerate().partition(|(at, _)| drawn.contains(at));
    (shown.into_iter().map(|(_, group)| group).collect(), rest.into_iter().map(|(_, group)| group).collect())
}

/// What the engine is asked for one drawing of the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask<'a> {
    pub source: &'a Source,
    pub lanes: (Axis, &'a [Group]),
    pub bands: Option<(Axis, &'a [Group])>,
    pub only: &'a Only,
    /// The column that is added up, with the number format it has.
    pub total: Option<(usize, String)>,
    /// How many cards each lane has, with one more for the rows of the other values.
    pub most: &'a [u32],
}

/// Where a lane and a band meet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub count: u32,
    pub total: String,
    /// The first of its rows, on the worksheet.
    pub rows: Vec<u32>,
}

/// Asks for the count, the total and the first rows of every lane in every band, in one formula. The last lane and
/// the last band have the rows of all other values.
pub fn places_of(ask: &Ask) -> String {
    let list = |groups: &[Group]| format!("{{{}}}", groups.iter().map(|group| constant(&group.entry)).collect::<Vec<_>>().join(";"));
    let at = |(axis, groups): (Axis, &[Group])| {
        let other = groups.len() + 1;
        if groups.is_empty() { format!("SEQUENCE(ROWS(k))^0*{other}") } else { format!("IFERROR(XMATCH({},{}),{other})", axis.key(ask.source), compared(&list(groups))) }
    };
    let bands = ask.bands.map_or("1".into(), at);
    let (total, value) = match &ask.total {
        // A sum that leaves an error out says so.
        Some((column, format)) => (
            format!("TEXT(SUM(IF(m,t)),{})&IF(SUM(m*e)=0,\"\",\" without \"&SUM(m*e)&IF(SUM(m*e)=1,\" error\",\" errors\"))", quoted(format)),
            format!("t,IFERROR(--({0}),0),e,--ISERROR({0}),", ask.source.reads(*column)),
        ),
        None => ("\"\"".into(), String::new()),
    };
    let most = ask.most.iter().map(u32::to_string).collect::<Vec<_>>().join(";");
    let wide = ask.lanes.1.len() + 1;
    // With bands one more lane and one more band stand for all of them, so that both have a count and a total too.
    let (over, high, hit) = match ask.bands {
        Some((_, groups)) => (wide + 1, groups.len() + 2, format!("(g>0)*IF(a>{wide},1,INT(g/1000)=a)*IF(b>{},1,MOD(g,1000)=b)", groups.len() + 1)),
        None => (wide, 1, "--(g=a*1000+b)".into()),
    };
    format!(
        "=LET(k,{keep},g,IF(k,{lanes}*1000+{bands},0),r,SEQUENCE(ROWS(k)),q,{{{most}}},{value}MAKEARRAY({over},{high},LAMBDA(a,b,LET(m,{hit},n,SUM(m),n&\"|\"&{total}&\"|\"&IF((n=0)+(a>{wide})+(b>{last}),\"\",TEXTJOIN(\",\",,TAKE(FILTER(r,m),MAX(INDEX(q,a)))))))))",
        keep = ask.only.rows(ask.source), lanes = at(ask.lanes), last = ask.bands.map_or(1, |(_, groups)| groups.len() + 1),
    )
}

/// Reads the answer to [`places_of`]: for each lane its places from the first band to the last.
/// With bands the last lane and the last place of each lane are all of them.
pub fn places(source: &Source, literal: &str, bands: usize) -> Vec<Vec<Place>> {
    let first = source.body().map_or(0, |body| body.0.2);
    values(literal).chunks_exact(bands).map(|lane| lane.iter().map(|text| {
        let (count, rest) = text.split_once('|').unwrap_or(("0", ""));
        let (total, rows) = rest.rsplit_once('|').unwrap_or((rest, ""));
        Place {
            count: count.parse::<f64>().unwrap_or(0.0) as u32,
            total: total.into(),
            rows: rows.split(',').filter_map(|row| Some(first + row.parse::<f64>().ok()? as u32 - 1)).collect(),
        }
    }).collect()).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub text: String,
    /// What gives the same value when it is entered in another row.
    pub entry: String,
    pub formula: bool,
    /// The formula fills more cells than this one.
    pub spilled: bool,
    pub date: bool,
    pub fill: Option<[u8; 3]>,
    /// What the worksheet's conditional formatting makes of the cell.
    pub rule: Option<Box<Rule>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule {
    pub fill: Option<[u8; 3]>,
    pub ink: Option<[u8; 3]>,
    pub bar: Option<calc_skin::DataBar>,
    pub icon: Option<calc_skin::CellIcon>,
    pub hides_text: bool,
}

impl Rule {
    fn of(cell: &WorkbookCell) -> Option<Box<Self>> {
        let mark = cell.mark.as_deref().filter(|mark| mark.bar.is_some() || mark.icon.is_some());
        (cell.conditional_fill.is_some() || mark.is_some()).then(|| Box::new(Self {
            fill: cell.conditional_fill,
            ink: cell.font_color.filter(|_| cell.conditional_fill.is_some()),
            bar: mark.and_then(|mark| mark.bar.clone()),
            icon: mark.and_then(|mark| mark.icon.clone()),
            hides_text: mark.is_some_and(|mark| mark.hides_text),
        }))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub row: u32,
    pub fields: Vec<Field>,
}

/// The rows of a list that these cells hold.
pub fn cards(source: &Source, cells: &[WorkbookCell]) -> Vec<Card> {
    let first = source.area.0.3;
    let mut rows = BTreeMap::<u32, Vec<Field>>::new();
    for cell in cells {
        let Some(column) = cell.at.3.checked_sub(first).map(|at| at as usize).filter(|at| *at < source.columns.len()) else {
            continue;
        };
        rows.entry(cell.at.2).or_insert_with(|| vec![Field::default(); source.columns.len()])[column] = Field {
            text: cell.text.clone(),
            entry: cell.input.clone(),
            formula: cell.input.starts_with('=') || cell.spill.is_some(),
            spilled: cell.spill.is_some(),
            date: cell.entered_date,
            fill: cell.conditional_fill.or(cell.solid_fill),
            rule: Rule::of(cell),
        };
    }
    rows.into_iter().map(|(row, fields)| Card { row, fields }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(row: u32, column: u32) -> Key {
        Key(0, 1, row, column)
    }

    fn jobs() -> Source {
        Source {
            name: "Jobs".into(), kind: Kind::Table, sheet: String::new(), area: Area(at(4, 1), at(7, 3)), headers: 1, totals: 0,
            columns: vec!["Job".into(), "Status".into(), "Value [R]".into()], calculated: vec![false; 3],
        }
    }

    fn group(text: &str, count: u32) -> Group {
        Group { text: text.into(), entry: text.into(), count }
    }

    fn fact(different: u32, numbers: u32) -> Fact {
        Fact { different, numbers, rows: 100, ..Fact::default() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_answer_is_read_value_by_value() {
        assert_eq!(values(r#"{"Won","Say ""no"", or; so";46023,TRUE}"#), ["Won", "Say \"no\", or; so", "46023", "TRUE"]);
        assert_eq!((values("12"), values("\"\""), values("#VALUE!")), (vec!["12".into()], vec![String::new()], vec![]));
        let seen = counted(r#"{"Won","Won",7;46023,"Jan 2026",3}"#);
        assert_eq!(counted(r#"{"007","007",1}"#)[0].entry, "'007", "a text of digits stays a text");
        assert_eq!(largest("{\"\",\"'Won\u{1f}7\u{1e}'Lost\nand gone\u{1f}1\"}"), [vec![], vec![group("Won", 7), group("Lost\nand gone", 1)]]);
        assert_eq!(largest("\"'007\u{1f}2\u{1e}7\u{1f}1\"")[0].iter().map(|one| one.entry.clone()).collect::<Vec<_>>(), ["'007", "7"]);
        assert_eq!(seen, [group("Won", 7), Group { text: "Jan 2026".into(), entry: "46023".into(), count: 3 }]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_columns_own_list_comes_first_and_the_smallest_groups_stand_together() {
        let counted = [group("Won", 7), group("", 2), group("quoted", 3), group("Lost", 1)];
        let known = ["Quoted".to_owned(), "Invoiced".into()];
        let texts = |groups: &[Group]| groups.iter().map(|group| group.text.clone()).collect::<Vec<_>>();
        let (all, rest) = arranged(&counted, &known, 12, false);
        assert_eq!((texts(&all), rest.len()), (vec!["quoted".into(), "Invoiced".into(), "Won".into(), "Lost".into(), String::new()], 0));
        assert_eq!(texts(&arranged(&counted, &known, 12, true).0), ["quoted", "Won", "Lost", ""]);
        let (some, rest) = arranged(&counted, &[], 2, false);
        assert_eq!((texts(&some), texts(&rest)), (vec!["Won".into(), "quoted".into()], vec!["Lost".into(), String::new()]));
        // Two rates that are shown as 12%, and a number beside the same digits as text.
        let valued = |text: &str, entry: &str| Group { text: text.into(), entry: entry.into(), count: 1 };
        let alike = [valued("12%", "0.1156"), valued("12%", "0.1249"), valued("7", "7"), valued("7", "'7")];
        assert_eq!(texts(&arranged(&alike, &[], 12, false).0), ["12% (0.1156)", "12% (0.1249)", "7", "7 (text)"]);
        assert!(!alike[0].is(&alike[1]) && !alike[2].is(&alike[3]) && valued("8:00", "0.33333333333333331").is(&valued("8:00", "0.333333333333333")));
        // Months go up, however the list is sorted.
        let months = [Group { text: "Mar".into(), entry: "46082".into(), count: 1 }, group("", 1), Group { text: "Jan".into(), entry: "46023".into(), count: 1 }];
        assert_eq!(texts(&arranged(&months, &[], 12, false).0), ["Jan", "Mar", ""]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_suggested_column_repeats_and_is_typed() {
        let mut source = jobs();
        source.columns = ["Order", "Region", "Status", "Amount", "Paid"].map(str::to_owned).to_vec();
        let mut facts = vec![fact(100, 0), fact(5, 0), fact(7, 0), fact(6, 100), fact(2, 0)];
        assert_eq!(suggested(&source, &facts), Some(2), "a column that is called a step wins");
        source.columns[2] = "Agent".into();
        assert_eq!(suggested(&source, &facts), Some(1));
        facts[1].formula = true;
        assert_eq!(suggested(&source, &facts), Some(2), "a formula gives no lanes to move cards between");
        assert_eq!(suggested(&source, &[fact(100, 0), fact(6, 100)]), None, "names all differ, and numbers are measures");
        let begun = Fact { rows: 1, different: 1, ..fact(1, 0) };
        assert_eq!(suggested(&Source { columns: ["Deal", "Stage"].map(str::to_owned).to_vec(), ..source }, &[begun.clone(), begun]), Some(1), "one card in");
        assert_eq!((title(&facts, &[2]), fields(&facts, &[2, 0]), super::numbers(&facts)), (0, vec![1, 3, 4], vec![3]));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_formula_names_the_list_as_a_person_would() {
        let source = jobs();
        assert_eq!(source.reads(2), "Jobs[Value '[R']]");
        let plain = Source { kind: Kind::Plain, sheet: sheet_prefix("Jan's"), ..source.clone() };
        assert_eq!((plain.reads(1), plain.whole()), ("'Jan''s'!$B$5:$B$7".into(), "'Jan''s'!$A$5:$C$7".into()));
        let only = Only { written: false, search: "50%*".into(), value: Some((1, "Won".into())) };
        assert!(only.rows(&source).contains("SEARCH(\"50%~*\",r)") && only.rows(&source).contains("\"Won\""));
        assert_eq!(places(&source, r#"{"2|1,200 | R|1,3";"0||"}"#, 1), [
            [Place { count: 2, total: "1,200 | R".into(), rows: vec![5, 7] }], [Place::default()],
        ]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn what_a_column_holds_is_told_in_words() {
        let dates = Fact { date: true, days: ("1 Jan 2026".into(), "3 Mar 2026".into()), blanks: 2, numbers: 98, different: 60, ..fact(0, 0) };
        assert_eq!(dates.told(), "Dates from 1 Jan 2026 to 3 Mar 2026, 2 blank");
        assert_eq!((fact(7, 0).told(), fact(1, 0).told()), ("7 different values".into(), "One value".into()));
        assert_eq!((grouped(20_000), grouped(999), grouped(1_234_567)), ("20,000".into(), "999".into(), "1,234,567".into()));
    }
}
