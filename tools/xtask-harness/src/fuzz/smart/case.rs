//! One question: a function and its arguments, and which of them stand in the formula itself. The rest stand
//! in cells. The same case is asked beside others on one sheet, or alone, as a person would type it.

use crate::cell_context::{argument_cell, column_letters};
use crate::fuzz::rng::parse_hex_bits;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The rows a probe on a sheet of many has to itself: its arguments' and those its answer may spill over.
/// The service reads back at most 64 rows and 64 columns of a spill.
pub const BAND: usize = 70;

const LAST_COLUMN: u32 = 16_384;

/// The service bounds each axis. We also limit the total cost of reading a spill.
pub(super) fn too_many_cells(rows: usize, columns: usize) -> bool {
    rows > 64 || columns > 64 || rows * columns > 2000
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Case {
    pub function: String,
    /// As the `witness` route takes them: a number by its bits (`0x` and 16 digits), text, a logical, null for
    /// an empty cell, `{"error"}`, `{"range": rows}`, or rows for an array.
    /// A named aggregate is stored as text in its function argument.
    /// A range may also say which branch passes it on, e.g. `"via":"IFNA"` for IFNA(#N/A,B1:B3).
    /// `"via":"UNION"` gives a stack or a scan the same cells in two areas.
    /// `"check_blank":true` on a selected result puts ISBLANK around the call and its direct control.
    /// For a summary, `"total":true` on the first range puts SUM around the call.
    /// INDIRECT stores the target range and the separator between its endpoints in `join`.
    pub args: Vec<Value>,
    /// One bit for each argument written in the formula. Null there is an argument left out.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub typed: u32,
    /// The last range ends at the sheet's last column. What a function reads beyond it is then off the sheet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edge: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(bits: &u32) -> bool {
    *bits == 0
}

/// The rows of a range or an array argument.
pub fn rows(arg: &Value) -> Option<Vec<Vec<Value>>> {
    let rows = arg.get("range").unwrap_or(arg).as_array()?;
    Some(if rows.iter().all(Value::is_array) {
        rows.iter().filter_map(|row| row.as_array().cloned()).collect()
    } else {
        vec![rows.clone()]
    })
}

/// A number as a formula has it; `None` when 15 digits do not give the same number back.
fn typed_number(value: f64) -> Option<String> {
    let text = format!("{value:.14e}");
    if value.to_bits() != text.parse::<f64>().ok()?.to_bits() || value.to_bits() == (-0.0_f64).to_bits() {
        return None;
    }
    let (digits, power) = text.split_once('e')?;
    let digits = digits.trim_end_matches('0').trim_end_matches('.');
    let power: i32 = power.parse().ok()?;
    if (-5..15).contains(&power) {
        // `{value}` writes the shortest digits that read back, without an exponent.
        return Some(format!("{value}"));
    }
    Some(format!("{digits}E{power:+}"))
}

/// A single value as a formula has it.
fn typed(value: &Value) -> Option<String> {
    if let Some(bits) = parse_hex_bits(value) {
        return typed_number(f64::from_bits(bits));
    }
    match value {
        Value::Bool(b) => Some(if *b { "TRUE" } else { "FALSE" }.to_owned()),
        // A formula takes at most 255 characters of text between quotes.
        Value::String(text) if text.encode_utf16().count() <= 255 && !text.contains(['\r', '\n']) => {
            Some(format!("\"{}\"", text.replace('"', "\"\"")))
        }
        Value::Object(_) => argument_cell(value).ok()??.strip_prefix('=').map(str::to_owned),
        _ => None,
    }
}

fn typed_argument(arg: &Value) -> Option<String> {
    if arg.is_null() {
        return Some(String::new());
    }
    if arg.get("range").is_some() {
        return None;
    }
    let Some(rows) = rows(arg) else {
        return typed(arg);
    };
    if rows.iter().map(Vec::len).sum::<usize>() > 40 {
        return None;
    }
    let row = |row: &Vec<Value>| Some(row.iter().map(typed).collect::<Option<Vec<_>>>()?.join(","));
    Some(format!("{{{}}}", rows.iter().map(row).collect::<Option<Vec<_>>>()?.join(";")))
}

impl Case {
    /// A refused array has no result size to check. Look at explicit counts
    /// before building it or asking a confirmation. Keep invalid counts for
    /// error tests. A missing count or a text such as "2.5" cannot make
    /// the other axis shorter. Use one as a lower bound if a spill exists.
    pub(super) fn asks_for_large_array(&self) -> bool {
        let first = match self.function.as_str() {
            "SEQUENCE" => 0,
            "EXPAND" => 1,
            _ => return false,
        };
        let count = |index: usize| {
            let n = self.args.get(index).and_then(parse_hex_bits).map_or(1.0, f64::from_bits).trunc();
            (1.0..=1_048_576.0).contains(&n).then_some(n as usize)
        };
        count(first).zip(count(first + 1)).is_some_and(|(r, c)| too_many_cells(r, c))
    }

    pub fn key(&self) -> u64 {
        smart_fuzz::hash64(format!("{}|{}|{}{}", self.function, Value::from(self.args.clone()), self.typed, if self.edge { "|edge" } else { "" }).as_bytes())
    }

    pub fn has_branch(&self) -> bool {
        self.args.iter().any(|arg| arg.get("via").is_some()) || self.checks_blank()
    }

    fn checks_blank(&self) -> bool {
        super::blocks::selects_result(&self.function)
            && self.args.iter().any(|arg| arg.get("check_blank").and_then(Value::as_bool) == Some(true))
    }

    pub fn has_total(&self) -> bool {
        matches!(self.function.as_str(), "GROUPBY" | "TRIMRANGE")
            && self.args.first().is_some_and(|first| first.get("total").and_then(Value::as_bool) == Some(true))
    }

    /// The cells its arguments take at most.
    pub fn size(&self) -> usize {
        self.args.iter().map(|arg| rows(arg).map_or(1, |rows| rows.iter().map(Vec::len).sum())).sum()
    }

    /// Puts the arguments in `cells` from row `top` and column B on, and gives the formula. `sheet` goes before
    /// each reference.
    pub fn place(&self, sheet: &str, top: usize, cells: &mut Map<String, Value>) -> Result<String, String> {
        let mut column = 2;
        let named = super::named::operand(self)?;
        if super::named::reads_formulas(&self.function)
            && (self.args.len() != 1 || self.args[0].get("range").is_none() || self.size() > 64)
        {
            return Err("a formula reader needs one small range".to_owned());
        }
        if self.function == "INDIRECT"
            && (self.edge || self.size() > 64 || !matches!(self.args.as_slice(),
                [target] | [target, Value::Bool(_)] if target.get("range").is_some()))
        {
            return Err("INDIRECT needs a small target and an optional reference style".to_owned());
        }
        // Even TOCOL on a mutated input must fit the 64 rows read back.
        if self.has_branch()
            && (self.edge || self.size() > 64
                || !super::blocks::reads_selected(&self.function) && super::blocks::reshape_settings(&self.function).is_none())
        {
            return Err("a branch needs a small range and a supported reader".to_owned());
        }
        let mut parts = Vec::with_capacity(self.args.len());
        let last_range = self.args.iter().rposition(|arg| arg.get("range").is_some()).filter(|_| self.edge);
        for (i, arg) in self.args.iter().enumerate() {
            if let Some((at, name)) = named && at == i {
                parts.push(name.to_owned());
                continue;
            }
            // An array has no other form than typed, unless it holds what a formula cannot spell.
            let in_formula = self.typed >> i & 1 == 1 || arg.is_array();
            if let Some(text) = in_formula.then(|| typed_argument(arg)).flatten() {
                parts.push(text);
                continue;
            }
            let rows = rows(arg).unwrap_or_else(|| vec![vec![arg.clone()]]);
            let width = rows.first().map_or(0, Vec::len);
            if width == 0 || rows.iter().any(|row| row.len() != width) {
                return Err("an argument is not a rectangle".to_owned());
            }
            let next = column;
            if last_range == Some(i) {
                column = LAST_COLUMN + 1 - width as u32;
            }
            for (r, row) in rows.iter().enumerate() {
                for (c, value) in row.iter().enumerate() {
                    let input = if (r, c) == (0, 0) && let Some(call) = arg.get("call") {
                        Some(super::named::input_formula(&self.function, call, value)?)
                    } else {
                        argument_cell(value)?
                    };
                    if let Some(form) = input {
                        cells.insert(format!("{}{}", column_letters(column + c as u32), top + r), form.into());
                    }
                }
            }
            let last = column + width as u32 - 1;
            if self.function == "INDIRECT" && i == 0 {
                // Derive both endpoints from the cells just placed. A change
                // or cut must never direct a read into another question.
                let join = match arg["join"].as_str() {
                    Some(s @ (":" | " : " | ".." | " .. " | "." | "...")) => s,
                    _ => return Err("unknown INDIRECT separator".to_owned()),
                };
                let address = |row: usize, col: u32| match self.args.get(1) {
                    Some(Value::Bool(false)) => format!("R{row}C{col}"),
                    _ => format!("{}{row}", column_letters(col)),
                };
                let from = address(top, column);
                let to = address(top + rows.len() - 1, last);
                let text = format!("{sheet}{from}{join}{to}");
                column = last + 1;
                if in_formula {
                    parts.push(format!("\"{text}\""));
                } else {
                    let cell = format!("{}{top}", column_letters(column));
                    cells.insert(cell.clone(), format!("text:{text}").into());
                    parts.push(format!("{sheet}{cell}"));
                    column += 1;
                }
                continue;
            }
            let mut text = format!("{sheet}{}{top}", column_letters(column));
            if rows.len() * width > 1 {
                text += &format!(":{}{}", column_letters(last), top + rows.len() - 1);
            }
            // Do this after laying out the range, so the branch reads the
            // same cells in a batch, alone and after a change of size.
            parts.push(match arg.get("via") {
                None => text,
                Some(via) => match via.as_str() {
                    Some("UNION") if i == 0 && width >= 2 && rows.len() >= 2 => {
                        // Give one column or row separately. Both references need
                        // the sheet name when the result is on a different sheet.
                        let left = column_letters(column);
                        let right = column_letters(last);
                        let bottom = top + rows.len() - 1;
                        let (end, start) = match self.function.as_str() {
                            "VSTACK" | "TOCOL" => (format!("{left}{bottom}"), format!("{}{top}", column_letters(column + 1))),
                            "HSTACK" | "TOROW" => (format!("{right}{top}"), format!("{left}{}", top + 1)),
                            _ => return Err("this call does not take a split range".to_owned()),
                        };
                        format!("({sheet}{left}{top}:{end},{sheet}{start}:{right}{bottom})")
                    }
                    Some("IFNA") => format!("IFNA(#N/A,{text})"),
                    Some("IFERROR") => format!("IFERROR(#N/A,{text})"),
                    Some("IF") => format!("IF(TRUE,{text},0)"),
                    Some("CHOOSE") => format!("CHOOSE(1,{text},0)"),
                    _ => return Err("unknown range selection".to_owned()),
                },
            });
            column = if last_range == Some(i) { next } else { last + 1 };
        }
        if self.has_total() {
            return Ok(format!("=SUM({}({}))", self.function, parts.join(",")));
        }
        if self.checks_blank() {
            return Ok(format!("=ISBLANK({}({}))", self.function, parts.join(",")));
        }
        Ok(format!("={}({})", self.function, parts.join(",")))
    }

    /// The case alone: the cells of its sheet and its formula.
    pub fn alone(&self) -> Result<(Map<String, Value>, String), String> {
        self.alone_at(1)
    }

    /// The same with its cells from row `top` on: another question to the service, the same one to Excel.
    pub fn alone_at(&self, top: usize) -> Result<(Map<String, Value>, String), String> {
        let mut cells = Map::new();
        let formula = self.place("", top, &mut cells)?;
        Ok((cells, formula))
    }

    /// As a person reads it: the formula, and the cells it reads.
    pub fn shown(&self) -> String {
        let Ok((cells, formula)) = self.alone() else {
            return format!("{}{}", self.function, Value::from(self.args.clone()));
        };
        let plain = |form: &Value| match parse_hex_bits(form) {
            Some(bits) => format!("{:?}", f64::from_bits(bits)).trim_end_matches(".0").to_owned(),
            None => form.as_str().unwrap_or("").to_owned(),
        };
        let held: Vec<String> = cells.iter().map(|(at, form)| format!("{at} {}", plain(form))).collect();
        if held.is_empty() { formula } else { format!("{formula} with {}", held.join(", ")) }
    }

    /// Whether a person could well have typed every number of it: at most 12 digits, and neither huge nor tiny.
    pub fn ordinary(&self) -> bool {
        fn plain(value: &Value) -> bool {
            match value {
                Value::Array(items) => items.iter().all(plain),
                Value::Object(map) => map.get("range").is_none_or(plain),
                Value::String(text) => match parse_hex_bits(value).map(f64::from_bits) {
                    Some(0.0) => true,
                    Some(x) => {
                        (1e-6..1e12).contains(&x.abs()) && format!("{x:.11e}").parse() == Ok(x)
                    }
                    None => text.len() <= 100,
                },
                _ => true,
            }
        }
        // A few items plus their tags easily take more than 100 bytes. Count
        // a short document with a path as everyday up to one Excel literal.
        if !self.edge && self.function == "FILTERXML"
            && let [Value::String(xml), Value::String(path)] = self.args.as_slice()
            && xml.starts_with('<') && xml.ends_with('>') && path.starts_with('/')
        {
            return xml.encode_utf16().take(256).count() <= 255 && path.len() <= 100;
        }
        !self.edge && self.args.iter().all(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::rng::hex_f64;
    use serde_json::json;

    #[test]
    fn indirect_reads_its_own_rows_on_a_shared_sheet_and_alone() {
        use crate::fuzz::smart::{excel, explore, functions, visit};
        assert!(functions(&crate::fuzz::hints::load_default_hints().unwrap()).iter().any(|f| f == "INDIRECT"));
        let prices = json!([[hex_f64(15.0)], [hex_f64(35.0)]]);
        let mut case = Case {
            function: "INDIRECT".into(),
            args: vec![json!({"range": prices, "join": ":"})],
            typed: 0,
            edge: false,
        };
        let mut cells = Map::new();
        assert_eq!(case.place("D!", 71, &mut cells).unwrap(), "=INDIRECT(D!C71)");
        assert_eq!(cells["C71"], "text:D!B71:B72");
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        assert!(explore::look(&case, &context).answer.starts_with("array:"));
        let mut other = case.clone();
        other.typed = 3;
        other.args.push(json!(false));
        other.args[0]["range"] = json!([[hex_f64(8.0), hex_f64(12.0)]]);
        assert_eq!(other.alone().unwrap().1, "=INDIRECT(\"R1C2:R1C3\",FALSE)");
        let answers = excel::ours(&[case.clone(), other], &settings);
        assert_eq!(answers[0]["spill"], prices);
        assert_eq!(answers[1]["spill"], json!([[hex_f64(8.0), hex_f64(12.0)]]));
        case.args[0]["join"] = json!("..");
        case.typed = 1;
        assert_eq!(case.alone_at(5).unwrap().1, "=INDIRECT(\"B5..B6\")");
        case.args[0]["join"] = json!(":Z500");
        assert!(visit::held_back(&case).is_some());
        case.args[0] = json!("A1");
        assert!(visit::held_back(&case).is_some());
        case.args[0] = json!({"range": vec![vec![Value::Null]; 65], "join": ":"});
        assert!(visit::held_back(&case).is_some());
    }

    #[test]
    fn at_the_edge_the_last_range_ends_at_the_last_column() {
        let line = json!({"range": [[hex_f64(1.0), hex_f64(2.0), hex_f64(3.0)]]});
        let case = Case { function: "SUMIF".to_owned(), args: vec![line, json!(">1"), json!({"range": [[hex_f64(4.0)]]})], typed: 0b10, edge: true };
        let (cells, formula) = case.alone().unwrap();
        assert_eq!(formula, "=SUMIF(B1:D1,\">1\",XFD1)");
        assert_eq!((cells.len(), cells.contains_key("XFD1")), (4, true));
        assert!(!case.ordinary());
    }

    #[test]
    fn a_small_document_and_its_path_count_as_everyday() {
        let mut case = Case {
            function: "FILTERXML".into(),
            args: vec![json!(format!("<list>{}</list>", "<order id='3'>Book</order>".repeat(5))), json!("//order")],
            typed: 0,
            edge: false,
        };
        assert!(case.ordinary());
        case.args[1] = Value::Null;
        assert!(!case.ordinary());
        case.args[1] = json!("//order");
        case.args[0] = json!(format!("<list>{}</list>", "📦".repeat(125)));
        assert!(!case.ordinary());
    }

    #[test]
    fn a_case_reads_as_a_person_would_type_it() {
        let mut case = Case {
            function: "SUM".to_owned(),
            args: vec![hex_f64(0.1), json!({"range": [[hex_f64(2.0)], [null], ["a"]]}), json!(null), json!("x\"y")],
            typed: 0b1101,
            edge: false,
        };
        let (cells, formula) = case.alone().unwrap();
        assert_eq!(formula, "=SUM(0.1,B1:B3,,\"x\"\"y\")");
        assert_eq!(cells.len(), 2);
        assert_eq!(cells["B3"], "text:a");
        case.typed = 0;
        assert_eq!(case.alone().unwrap().1, "=SUM(B1,C1:C3,D1,E1)");
        assert!(case.ordinary());
        case.args[0] = hex_f64(0.1 + 0.2);
        case.typed = 1;
        assert!(case.alone().unwrap().1.starts_with("=SUM(B1,"), "17 digits do not fit a formula");
        assert!(!case.ordinary());
        assert_eq!(case.shown(), format!("{} with B1 0.30000000000000004, C1 2, C3 text:a, E1 text:x\"y", case.alone().unwrap().1));
        let mut cells = Map::new();
        case.args = vec![json!([[hex_f64(1.0), hex_f64(-2.5e20)], [{"error": "NA"}, true]])];
        assert_eq!(case.place("D!", 71, &mut cells).unwrap(), "=SUM({1,-2.5E+20;#N/A,TRUE})");
        assert!(cells.is_empty());
        case.args = vec![hex_f64(5e-324), hex_f64(1e15), hex_f64(1e-7)];
        case.typed = 7;
        assert_eq!(case.alone().unwrap().1.contains("1E+15,1E-7"), true);
    }
}
