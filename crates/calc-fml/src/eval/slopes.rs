//! How much a formula's value changes for each cell it reads, where a rule says so (docs/design/fast-calc/SPEC.md, 6.2):
//! formulas over single numbers with functions whose derivative is known, and sums over whole ranges. Any other formula
//! is evaluated again with one cell moved a little, which needs nothing from here.

use super::{CompiledPlan, FormulaInstance, Instruction, Literal};
use calc_func::value::{CellKey, GridArea, NumericMode};

/// The most different cells such a formula reads.
const CELLS: usize = 8;

/// What the slopes don't show at the point itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// A condition, a lookup or a text stands on the way: further away another branch or another cell can count.
    Branch,
    /// A number is rounded on the way: the slope is that between two jumps.
    Rounding,
}

/// Where the slopes of a formula come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlopeSource {
    /// A derivative that is known for each operation in it.
    Rules,
    /// Sums over ranges, and what is added to them or multiplied with them.
    Sum,
    /// The formula itself, evaluated again with one cell moved a little.
    Steps,
}

/// A sum over whole ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SumOf {
    /// `=SUM(range)`.
    Cells,
    /// `=SUMPRODUCT(range,range)`.
    Products,
    /// `=AVERAGE(range)`.
    Mean,
}

/// The slopes of one formula by rules, for the cells in the order in which it reads them.
#[derive(Clone, Debug, Default)]
pub struct LocalSlopes {
    /// The formula's value, which must have the bits of the evaluation's.
    pub value: f64,
    /// Each cell that it reads and that moves, with the slope.
    pub cells: Vec<(CellKey, f64)>,
    /// Of `cells`, those that change the value when they move, also where the slope is zero just here.
    pub reach: Vec<bool>,
    /// At a tie the slope isn't the same to both sides.
    pub doubtful: bool,
    /// A condition decides what counts.
    pub warning: Option<Warning>,
    /// Every step is a sum, or a product with something that doesn't move.
    pub linear: bool,
}

/// How a sum answers to one cell.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub cell: CellKey,
    pub slope: f64,
    /// A text or an empty cell counts for nothing, until it is a number.
    pub counts: bool,
}

/// A number that is a sum of cells, each times something that doesn't move, and of what doesn't move.
#[derive(Clone, Debug, Default)]
pub struct Total {
    pub value: f64,
    /// The size of what was added up: how far the value's last digits can be off.
    pub size: f64,
    /// The cells that move.
    pub parts: Vec<Part>,
}

impl Total {
    fn still(value: f64) -> Self {
        Self { value, size: value.abs(), parts: Vec::new() }
    }

    fn times(mut self, by: f64) -> Self {
        self.value *= by;
        self.size *= by.abs();
        self.parts.iter_mut().for_each(|part| part.slope *= by);
        self
    }

    fn plus(mut self, other: Self) -> Self {
        self.value += other.value;
        self.size += other.size;
        self.parts.extend(other.parts);
        self
    }
}

/// A number on the way through the formula.
#[derive(Clone, Copy)]
struct Moving {
    value: f64,
    /// The cell to read it from when an operation takes it.
    cell: Option<CellKey>,
    slopes: [f64; CELLS],
    /// Whether it follows from a cell that moves.
    moves: bool,
    /// The cells that change it when they move, also those whose slope is zero just here. What a comparison answers
    /// stays as it is for a small move, and so does a product with such a zero.
    reach: [bool; CELLS],
}

impl Moving {
    fn still(value: f64) -> Self {
        Self { value, cell: None, slopes: [0.0; CELLS], moves: false, reach: [false; CELLS] }
    }
}

/// The slopes of one operation for its arguments, given these and its value; `None` where no rule holds.
fn rule(name: &str, given: &[f64], moves: &[bool], value: f64) -> Option<[f64; 2]> {
    const ROOT_OF_TAU: f64 = 2.506_628_274_631_000_2;
    let density = |x: f64| libm::exp(-0.5 * x * x) / ROOT_OF_TAU;
    let slopes = match (name, given) {
        ("+", [_, _]) => [1.0, 1.0],
        ("-", [_, _]) => [1.0, -1.0],
        ("-", [_]) => [-1.0, 0.0],
        ("+", [_]) => [1.0, 0.0],
        ("*", &[x, y]) => [y, x],
        ("/", &[_, y]) => [1.0 / y, -value / y],
        ("%", [_]) => [0.01, 0.0],
        ("^" | "POWER", &[x, y]) if x > 0.0 || x < 0.0 && !moves[1] => [y * value / x, if moves[1] { value * libm::log(x) } else { 0.0 }],
        ("EXP", [_]) => [value, 0.0],
        ("LN", &[x]) => [1.0 / x, 0.0],
        ("LOG10", &[x]) => [1.0 / (x * std::f64::consts::LN_10), 0.0],
        ("SQRT", [_]) => [0.5 / value, 0.0],
        ("ABS", &[x]) => [x.signum(), 0.0],
        ("SIN", &[x]) => [libm::cos(x), 0.0],
        ("COS", &[x]) => [-libm::sin(x), 0.0],
        ("NORM.S.DIST", &[x, whole]) if !moves[1] => [if whole != 0.0 { density(x) } else { -x * value }, 0.0],
        ("NORMSDIST", &[x]) => [density(x), 0.0],
        ("NORM.S.INV" | "NORMSINV", [_]) => [1.0 / density(value), 0.0],
        _ => return None,
    };
    slopes.iter().all(|slope| slope.is_finite()).then_some(slopes)
}

fn has_rule(name: &str) -> bool {
    matches!(
        name,
        "+" | "-" | "*" | "/" | "%" | "^" | "POWER" | "EXP" | "LN" | "LOG10" | "SQRT" | "ABS" | "SIN" | "COS" | "NORM.S.DIST"
            | "NORMSDIST" | "NORM.S.INV" | "NORMSINV" | "MAX" | "MIN"
    )
}

impl CompiledPlan {
    /// What a slope through this formula doesn't show, from the functions it calls.
    pub fn slope_warning(&self) -> Option<Warning> {
        let mut found = None;
        for instruction in self.blocks.iter().flatten() {
            let (Instruction::Call { target, .. } | Instruction::LazyCall { target, .. } | Instruction::Function(target)) = instruction else {
                continue;
            };
            let name = target.0.spelling();
            if target.0.is_comparison() {
                found = Some(Warning::Branch);
            }
            match name {
                "ROUND" | "ROUNDUP" | "ROUNDDOWN" | "INT" | "TRUNC" | "CEILING" | "CEILING.MATH" | "CEILING.PRECISE" | "ISO.CEILING"
                | "FLOOR" | "FLOOR.MATH" | "FLOOR.PRECISE" | "MROUND" | "EVEN" | "ODD" | "MOD" | "QUOTIENT" | "FIXED" | "DOLLAR"
                // These use whole numbers or whole days of what they are given.
                | "YEAR" | "MONTH" | "DAY" | "HOUR" | "MINUTE" | "SECOND" | "WEEKDAY" | "WEEKNUM" | "ISOWEEKNUM" | "DATE" | "EDATE"
                | "EOMONTH" | "DAYS" | "DAYS360" | "YEARFRAC" | "DATEDIF" | "NETWORKDAYS" | "NETWORKDAYS.INTL" | "WORKDAY"
                | "WORKDAY.INTL" | "TIME" | "SEQUENCE" | "FACT" | "FACTDOUBLE" | "COMBIN" | "COMBINA" | "PERMUT" | "PERMUTATIONA"
                | "GCD" | "LCM" => {
                    return Some(Warning::Rounding);
                }
                "IF" | "IFS" | "CHOOSE" | "SWITCH" | "IFERROR" | "IFNA" | "INDEX" | "MATCH" | "XMATCH" | "LOOKUP" | "VLOOKUP" | "HLOOKUP"
                | "XLOOKUP" | "OFFSET" | "INDIRECT" | "SUMIF" | "SUMIFS" | "COUNTIF" | "COUNTIFS" | "AVERAGEIF" | "AVERAGEIFS" | "MAXIFS"
                | "MINIFS" | "FILTER" | "SORT" | "SORTBY" | "UNIQUE" | "RANK" | "RANK.EQ" | "RANK.AVG" | "FREQUENCY" | "SIGN" => {
                    found = Some(Warning::Branch);
                }
                _ => {}
            }
        }
        if self.runs_criteria() { Some(Warning::Branch) } else { found }
    }

    /// Whether it calculates with sums over ranges, and only adds, subtracts, multiplies and divides besides.
    fn has_totals(&self) -> bool {
        let sums = |instruction: &Instruction| matches!(instruction, Instruction::Call { target, .. } if matches!(target.0.spelling(), "SUM" | "SUMPRODUCT" | "AVERAGE"));
        let [block] = &self.blocks[..] else { return false };
        block.iter().any(sums) && block.iter().all(|instruction| match instruction {
            Instruction::Call { target, .. } => sums(instruction) || matches!(target.0.spelling(), "+" | "-" | "%" | "*" | "/"),
            Instruction::Reference(_) | Instruction::Literal(Literal::Number(_)) | Instruction::NearZeroGuard { .. } => true,
            // The check of a final sum stands behind its guard.
            Instruction::Copy(_) | Instruction::NearZeroCheck => true,
            _ => false,
        })
    }

    /// Whether the formula solves an equation by getting nearer step by step, so that its last digits don't answer to a
    /// small move.
    pub fn stops_when_near(&self) -> bool {
        self.blocks.iter().flatten().any(|instruction| {
            matches!(instruction, Instruction::Call { target, .. } | Instruction::LazyCall { target, .. }
                if matches!(target.0.spelling(), "IRR" | "RATE" | "XIRR" | "YIELD" | "ODDFYIELD"))
        })
    }
}

impl FormulaInstance {
    /// Where its slopes come from, as far as the formula tells; at a point that no rule covers it is stepped.
    pub fn slope_source(&self) -> SlopeSource {
        if self.whole_sum().is_some() || self.plan.has_totals() {
            return SlopeSource::Sum;
        }
        let known = |instruction: &Instruction| match instruction {
            Instruction::Call { target, .. } => target.0.is_comparison() || has_rule(target.0.spelling()),
            _ => true,
        };
        if self.plan.over_numbers && self.plan.blocks.iter().flatten().all(known) { SlopeSource::Rules } else { SlopeSource::Steps }
    }

    /// The formula's value and its slopes by rules. `number` gives the number in a cell and whether it moves.
    pub fn slopes_by_rule(&self, mode: &NumericMode, mut number: impl FnMut(CellKey) -> Option<(f64, bool)>) -> Option<LocalSlopes> {
        if !self.plan.over_numbers {
            return None;
        }
        let mut found = LocalSlopes { linear: true, ..LocalSlopes::default() };
        let mut held = Vec::with_capacity(CELLS);
        self.block_of_slopes(0, mode, &mut held, &mut number, &mut found)?;
        read(&mut held, 1, &mut number, &mut found)?;
        let last = held.last()?;
        // A comparison's answer jumps and has no slope.
        found.value = last.value;
        for (slot, cell) in found.cells.iter_mut().enumerate() {
            cell.1 = last.slopes[slot];
        }
        found.reach = last.reach[..found.cells.len()].to_vec();
        Some(found)
    }

    fn block_of_slopes(
        &self,
        block: usize,
        mode: &NumericMode,
        held: &mut Vec<Moving>,
        number: &mut impl FnMut(CellKey) -> Option<(f64, bool)>,
        found: &mut LocalSlopes,
    ) -> Option<()> {
        let block = &self.plan.blocks[block];
        let mut at = 0;
        while let Some(instruction) = block.get(at) {
            at += 1;
            match instruction {
                Instruction::Reference(reference) => {
                    let area = self.areas[*reference].ok().filter(|area| area.first() == area.last())?;
                    held.push(Moving { cell: Some(area.first()), ..Moving::still(0.0) });
                }
                Instruction::Literal(Literal::Number(bits)) => held.push(Moving::still(f64::from_bits(*bits))),
                Instruction::Literal(Literal::Logical(truth)) => held.push(Moving::still(f64::from(u8::from(*truth)))),
                Instruction::Call { target, argc, retain, .. } => {
                    read(held, *argc, number, found)?;
                    let first = held.len() - argc;
                    let given: Vec<f64> = held[first..].iter().map(|one| one.value).collect();
                    let value = match target.0.of_ordinary_numbers(&given, mode) {
                        Some(value) => value,
                        None if target.0.is_comparison() => {
                            f64::from(u8::from(target.0.compares_ordinary_numbers(*given.first()?, *given.get(1)?, mode)?))
                        }
                        None => target.0.kernel_of_ordinary_numbers(&given, mode)?,
                    };
                    let answer = after(target.0.spelling(), target.0.is_comparison(), &given, &held[first..], value, found)?;
                    if !retain {
                        held.truncate(first);
                    }
                    held.push(answer);
                }
                Instruction::LazyCall { first_block, .. } => {
                    self.block_of_slopes(*first_block, mode, held, number, found)?;
                    read(held, 1, number, found)?;
                    let condition = held.pop()?;
                    if condition.moves {
                        found.warning = Some(Warning::Branch);
                        found.linear = false;
                        // At zero the smallest move takes the other branch.
                        found.doubtful |= condition.value == 0.0 && condition.reach.contains(&true);
                    }
                    let taken = if condition.value != 0.0 { 1 } else { 2 };
                    self.block_of_slopes(first_block + taken, mode, held, number, found)?;
                }
                Instruction::NearZeroGuard { skip } => {
                    let (sum, _, left) = (held.pop()?, held.pop()?, held.pop()?);
                    held.push(Moving { value: calc_func::adjust_final_sum(left.value, sum.value), ..sum });
                    at += skip;
                }
                _ => return None,
            }
        }
        Some(())
    }

    /// The formula as a sum of its cells, if it is one at this point: sums over ranges and single numbers, added,
    /// subtracted, and multiplied or divided by what doesn't move. `number` gives the number in a cell and whether it
    /// moves, `sum` a sum over ranges.
    pub fn total(&self, mut number: impl FnMut(CellKey) -> Option<(f64, bool)>, mut sum: impl FnMut(SumOf, &[GridArea]) -> Option<Total>) -> Option<Total> {
        enum Held {
            Cells(GridArea),
            Total(Total),
        }
        if !self.plan.has_totals() {
            return None;
        }
        let mut one = |held: Held| match held {
            Held::Total(total) => Some(total),
            Held::Cells(area) => {
                let cell = Some(area.first()).filter(|cell| *cell == area.last())?;
                let (value, moves) = number(cell)?;
                let parts = if moves { vec![Part { cell, slope: 1.0, counts: true }] } else { Vec::new() };
                Some(Total { parts, ..Total::still(value) })
            }
        };
        let block = self.plan.blocks.first()?;
        let mut held: Vec<Held> = Vec::new();
        let mut at = 0;
        while let Some(instruction) = block.get(at) {
            at += 1;
            match instruction {
                Instruction::Reference(reference) => held.push(Held::Cells(self.areas[*reference].ok()?)),
                Instruction::Literal(Literal::Number(bits)) => held.push(Held::Total(Total::still(f64::from_bits(*bits)))),
                Instruction::Call { target, argc, retain, .. } => {
                    let first = held.len() - argc;
                    let given: Vec<Held> = held.split_off(first);
                    if *retain {
                        // Only what they are worth is asked for later, by the guard below.
                        for given in &given {
                            held.push(match given {
                                Held::Cells(area) => Held::Cells(*area),
                                Held::Total(total) => Held::Total(Total::still(total.value)),
                            });
                        }
                    }
                    let answer = match (target.0.spelling(), given.len()) {
                        ("SUM", _) => given.into_iter().try_fold(Total::default(), |so_far, given| {
                            Some(so_far.plus(match given {
                                Held::Cells(area) => sum(SumOf::Cells, &[area])?,
                                Held::Total(total) => total,
                            }))
                        })?,
                        ("AVERAGE", 1) | ("SUMPRODUCT", 2) => {
                            let areas: Vec<GridArea> = given.iter().map(|given| match given {
                                Held::Cells(area) => Some(*area),
                                Held::Total(_) => None,
                            }).collect::<Option<_>>()?;
                            sum(if areas.len() == 1 { SumOf::Mean } else { SumOf::Products }, &areas)?
                        }
                        (name, 1 | 2) => {
                            let mut given = given.into_iter();
                            let left = one(given.next()?)?;
                            match (name, given.next()) {
                                ("+", None) => left,
                                ("-", None) => left.times(-1.0),
                                ("%", None) => left.times(0.01),
                                ("+", Some(right)) => left.plus(one(right)?),
                                ("-", Some(right)) => left.plus(one(right)?.times(-1.0)),
                                ("*", Some(right)) => match one(right)? {
                                    right if right.parts.is_empty() => left.times(right.value),
                                    right if left.parts.is_empty() => right.times(left.value),
                                    _ => return None,
                                },
                                ("/", Some(right)) => {
                                    let right = one(right)?;
                                    if !right.parts.is_empty() || right.value == 0.0 {
                                        return None;
                                    }
                                    left.times(1.0 / right.value)
                                }
                                _ => return None,
                            }
                        }
                        _ => return None,
                    };
                    held.push(Held::Total(answer));
                }
                Instruction::NearZeroGuard { skip } => {
                    let sum = held.pop()?;
                    held.truncate(held.len().checked_sub(2)?);
                    held.push(sum);
                    at += skip;
                }
                _ => return None,
            }
        }
        let total = one(held.pop()?)?;
        (total.value.is_finite() && total.parts.iter().all(|part| part.slope.is_finite())).then_some(total)
    }

    /// The ranges of a formula that is `=SUM(range)`, `=SUMPRODUCT(range,range)` or `=AVERAGE(range)` alone.
    pub fn whole_sum(&self) -> Option<(SumOf, Vec<GridArea>)> {
        let (Instruction::Call { target, argc, .. }, given) = self.plan.blocks.first()?.split_last()? else { return None };
        let of = match (target.0.spelling(), argc) {
            ("SUM", 1) => SumOf::Cells,
            ("SUMPRODUCT", 2) => SumOf::Products,
            ("AVERAGE", 1) => SumOf::Mean,
            _ => return None,
        };
        let area = |given: &Instruction| match given {
            Instruction::Reference(reference) => self.areas[*reference].ok(),
            _ => None,
        };
        let areas = given.iter().map(area).collect::<Option<Vec<_>>>()?;
        (areas.len() == *argc && areas.iter().all(|area| area.cell_count() == areas[0].cell_count())).then_some((of, areas))
    }
}

/// Reads the cells that the last `count` operands name.
fn read(held: &mut [Moving], count: usize, number: &mut impl FnMut(CellKey) -> Option<(f64, bool)>, found: &mut LocalSlopes) -> Option<()> {
    let from = held.len() - count;
    for one in &mut held[from..] {
        let Some(cell) = one.cell.take() else { continue };
        (one.value, one.moves) = number(cell)?;
        if one.moves {
            let slot = found.cells.iter().position(|(seen, _)| *seen == cell).unwrap_or_else(|| {
                found.cells.push((cell, 0.0));
                found.cells.len() - 1
            });
            *one.slopes.get_mut(slot)? = 1.0;
            one.reach[slot] = true;
        }
    }
    Some(())
}

/// The value of an operation with its slopes, from those of what it was given.
fn after(name: &str, compares: bool, given: &[f64], held: &[Moving], value: f64, found: &mut LocalSlopes) -> Option<Moving> {
    let moves = held.iter().any(|one| one.moves);
    let mut answer = Moving { moves, ..Moving::still(value) };
    if !moves {
        return Some(answer);
    }
    if compares {
        found.warning = Some(Warning::Branch);
        found.linear = false;
        // Exactly at the border the smallest move decides.
        found.doubtful |= given[0] == given[1] && held[0].slopes != held[1].slopes;
        return Some(answer);
    }
    for (place, one) in held.iter().enumerate() {
        let zero = |other: &Moving| other.value == 0.0 && !other.reach.contains(&true);
        if name != "*" || !zero(&held[1 - place]) {
            for (whole, own) in answer.reach.iter_mut().zip(&one.reach) {
                *whole |= own;
            }
        }
    }
    if matches!(name, "MAX" | "MIN") {
        found.linear = false;
        let mut winners = held.iter().filter(|one| one.value == value);
        answer.slopes = winners.next()?.slopes;
        found.doubtful |= winners.any(|other| other.slopes != answer.slopes);
        return Some(answer);
    }
    let is_moving: Vec<bool> = held.iter().map(|one| one.moves).collect();
    found.linear &= match name {
        "+" | "-" | "%" => true,
        "*" => !(held[0].moves && held[1].moves),
        "/" => !held[1].moves,
        _ => false,
    };
    found.doubtful |= name == "ABS" && given[0] == 0.0;
    for (one, slope) in held.iter().zip(rule(name, given, &is_moving, value)?) {
        if one.moves && slope != 0.0 {
            for (sum, own) in answer.slopes.iter_mut().zip(&one.slopes) {
                *sum += slope * own;
            }
        }
    }
    Some(answer)
}
