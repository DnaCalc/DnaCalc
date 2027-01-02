//! The ways to make a case. Each is an arm with a path, `way/detail/FUNCTION`, so that what one function
//! teaches about a way passes to the others ([`smart_fuzz::Arms`]).

use super::case::{Case, rows};
use super::blocks;
use super::ordinary;
use crate::fuzz::known::recipe_arg_to_json;
use crate::fuzz::shapes::{self, FAMILIES};
use crate::fuzz::domain::{DomainSpec, mutate_case};
use crate::fuzz::spec_gen::GenericArgSpec;
use crate::fuzz::rng::{Rng, compact_to_f64, f64_to_compact, hex_f64, is_value2_exact, parse_hex_bits, step_ulps};
use calc_verdict::generator::Batch;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// Values that showed a fault somewhere, by the meaning of the argument they stood in.
pub type Taught = BTreeMap<String, Vec<Value>>;

/// The designed batches (`fuzz/batches/*.gen`): small grids and neighbourhoods where faults were found before.
pub fn designed(root: &Path) -> Result<Vec<Batch>, String> {
    let folder = root.join("tools/xtask-harness/fuzz/batches");
    let files = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut paths: Vec<_> = files.flatten().map(|file| file.path()).filter(|p| p.extension().is_some_and(|e| e == "gen")).collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.extend(calc_verdict::generator::parse(&text)?);
    }
    Ok(out)
}

/// The place of `function` among a batch's calls.
fn call_of(batch: &Batch, function: &str) -> Option<usize> {
    batch.calls.iter().position(|call| call.function.eq_ignore_ascii_case(function))
}

pub struct Maker<'a> {
    pub designed: &'a [Batch],
    pub spec: &'a DomainSpec,
    /// Numbers written in the function's own source file.
    pub constants: Vec<f64>,
    pub taught: &'a Taught,
}

/// The numbers a Rust source file writes: decimals with a point or an exponent, whole numbers of two digits or
/// more, and `from_bits(0x...)`. Test modules are left out.
pub fn constants(source: &str) -> Vec<f64> {
    let source = source.split("#[cfg(test)]").next().unwrap_or(source);
    let mut out = Vec::new();
    for line in source.lines().map(|line| line.split("//").next().unwrap_or("")) {
        for word in line.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-'))) {
            let word = word.replace('_', "");
            let word = word.trim_start_matches(['+', '-']);
            if let Some(hex) = word.strip_prefix("0x") {
                if line.contains("from_bits") && hex.len() == 16 {
                    out.extend(u64::from_str_radix(hex, 16).ok().map(f64::from_bits));
                }
                continue;
            }
            if !word.starts_with(|c: char| c.is_ascii_digit()) || word.contains("..") {
                continue;
            }
            // `1.0e-7*x` splits at the `*`; `3.5-y` leaves `3.5-` after its letters go.
            let word = word.trim_end_matches("f64").trim_end_matches(['.', '-', '+']);
            if let Ok(value) = word.parse::<f64>()
                && value >= 0.0
                && (word.contains('.') || value >= 10.0)
            {
                out.push(value);
            }
        }
    }
    out.retain(|x| is_value2_exact(*x) && *x != 0.0 && *x != 1.0);
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// The numbers of a case, each with the argument it stands in and its row and column there.
fn numbers(args: &[Value]) -> Vec<(usize, Option<(usize, usize)>)> {
    let mut out = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        if parse_hex_bits(arg).is_some() {
            out.push((i, None));
        }
        for (r, row) in rows(arg).into_iter().flatten().enumerate() {
            out.extend(row.iter().enumerate().filter(|(_, v)| parse_hex_bits(v).is_some()).map(|(c, _)| (i, Some((r, c)))));
        }
    }
    out
}

/// The value at a place in an argument.
pub fn at_mut(args: &mut [Value], place: (usize, Option<(usize, usize)>)) -> &mut Value {
    let arg = &mut args[place.0];
    let Some((r, c)) = place.1 else { return arg };
    let grid = if arg.get("range").is_some() { &mut arg["range"] } else { arg };
    if grid[0].is_array() { &mut grid[r][c] } else { &mut grid[c] }
}

/// A place in `args` that holds a number. A single argument is taken as often as all cells of the ranges.
pub fn a_number(args: &[Value], rng: &mut Rng) -> Option<(usize, Option<(usize, usize)>)> {
    let all = numbers(args);
    let single: Vec<_> = all.iter().copied().filter(|(_, at)| at.is_none()).collect();
    let from = if !single.is_empty() && rng.chance(0.6) { &single } else { &all };
    (!from.is_empty()).then(|| *rng.pick(from))
}

impl Maker<'_> {
    pub fn arms(&self) -> Vec<String> {
        let function = &self.spec.function;
        let mut out = vec![format!("ordinary/plain/{function}"), format!("change/kept/{function}")];
        out.extend(self.spec.regions.iter().map(|r| format!("region/{}/{function}", r.name)));
        let families = FAMILIES.iter().filter(|(family, _)| shapes::family_has(family, function));
        out.extend(families.map(|(family, _)| format!("shape/{family}/{function}")));
        let designed = self.designed.iter().filter(|batch| call_of(batch, function).is_some());
        out.extend(designed.map(|batch| format!("designed/{}/{function}", batch.name.replace('/', "-"))));
        // Keep the ISBLANK checks in the paired everyday sample. Counting
        // their outer call during exploration crowds out the selector itself.
        if blocks::reads_selected(function) && !blocks::selects_result(function) {
            out.push(format!("branch/range/{function}"));
        }
        if blocks::reshape_settings(function).is_some() {
            out.push(format!("branch/settings/{function}"));
        }
        if blocks::takes_blocks(&self.spec.merged) {
            out.extend(blocks::KINDS.iter().map(|kind| format!("block/{kind}/{function}")));
        }
        if self.spec.merged.args.iter().any(GenericArgSpec::is_reference_only) {
            out.push(format!("edge/column/{function}"));
        }
        if self.spec.max_arity > 0 {
            out.push(format!("left-out/one/{function}"));
            out.push(format!("border/kept/{function}"));
            if !self.constants.is_empty() {
                out.push(format!("constant/source/{function}"));
            }
            if self.spec.merged.args.iter().any(|a| self.taught.contains_key(a.semantic_tag)) {
                out.push(format!("related/value/{function}"));
            }
        }
        out
    }

    /// A case made the way `arm` says; `kept` gives a case to start from. The `border` arm is the explorer's.
    pub fn make(&self, arm: &str, kept: Option<&Case>, rng: &mut Rng) -> Option<Case> {
        let mut parts = arm.split('/');
        let (way, detail) = (parts.next()?, parts.next()?);
        let spec = self.spec;
        let args = match way {
            "ordinary" => ordinary::arguments(&spec.merged, rng),
            "region" => {
                let region = spec.regions.iter().find(|r| r.name == detail)?;
                spec.generate(region.kind, rng)
            }
            "branch" if detail == "settings" => blocks::selected_with_settings(blocks::reshape_settings(&spec.function)?, rng),
            "branch" => blocks::selected(&spec.function, rng),
            "block" => blocks::arguments(&spec.merged, detail, rng),
            "shape" => shapes::generate(detail, &spec.function, rng),
            "designed" => {
                let batch = self.designed.iter().find(|b| b.name.replace('/', "-") == detail)?;
                let (row, mut args) = (rng.next_u64() % batch.len().max(1), Vec::new());
                let taken = batch.visit(row..row + 1, call_of(batch, &spec.function)?, |_, given| {
                    args = given.iter().map(recipe_arg_to_json).collect();
                    Ok(())
                });
                taken.ok().map(|_| args)?
            }
            "left-out" | "edge" => self.start(kept, rng),
            "constant" => self.with_constant(kept, rng)?,
            "related" => self.with_taught(kept, rng)?,
            _ => self.changed(kept?, rng),
        };
        let typed = match rng.gen_range(4) {
            0 => u32::MAX,
            1 => rng.next_u64() as u32,
            _ => 0,
        };
        let mut case = Case { function: spec.function.clone(), args, typed, edge: false };
        if way == "edge" {
            at_the_edge(&mut case, rng);
        }
        if way == "left-out" && !case.args.is_empty() {
            let i = rng.gen_range(case.args.len());
            case.args[i] = Value::Null;
            case.typed |= 1 << i.min(31);
        }
        // An array has no cells of its own, and a bit past the arguments says nothing.
        case.typed &= (1u32 << case.args.len().min(31)) - 1;
        Some(case)
    }

    fn start(&self, kept: Option<&Case>, rng: &mut Rng) -> Vec<Value> {
        match kept {
            Some(case) if rng.chance(0.7) => case.args.clone(),
            _ => ordinary::arguments(&self.spec.merged, rng),
        }
    }

    fn with_constant(&self, kept: Option<&Case>, rng: &mut Rng) -> Option<Vec<Value>> {
        let mut args = self.start(kept, rng);
        let place = a_number(&args, rng)?;
        let value = *rng.pick(&self.constants);
        let near = match rng.gen_range(6) {
            0 | 1 => value,
            2 => step_ulps(value, *rng.pick(&[-1, 1, -2, 2]), true)?,
            3 => -value,
            4 => value + *rng.pick(&[-1.0, 1.0, -0.5, 0.5]),
            _ => value * *rng.pick(&[0.999, 1.001, 0.5, 2.0]),
        };
        *at_mut(&mut args, place) = hex_f64(if is_value2_exact(near) { near } else { value });
        Some(args)
    }

    fn with_taught(&self, kept: Option<&Case>, rng: &mut Rng) -> Option<Vec<Value>> {
        let mut args = self.start(kept, rng);
        let known: Vec<usize> = (0..args.len().min(self.spec.merged.args.len()))
            .filter(|i| self.taught.contains_key(self.spec.merged.args[*i].semantic_tag))
            .collect();
        if known.is_empty() {
            return None;
        }
        let at = *rng.pick(&known);
        args[at] = rng.pick(&self.taught[self.spec.merged.args[at].semantic_tag]).clone();
        Some(args)
    }

    /// A kept case with one thing changed: a number, the kind of a value, an argument more or less, a row.
    fn changed(&self, kept: &Case, rng: &mut Rng) -> Vec<Value> {
        let mut args = kept.args.clone();
        for _ in 0..=rng.gen_range(2) {
            if args.is_empty() {
                break;
            }
            let i = rng.gen_range(args.len());
            match rng.gen_range(10) {
                0..=4 => args = mutate_case(self.spec, &args, rng),
                5 => {
                    let fresh = ordinary::arguments(&self.spec.merged, rng);
                    if let Some(value) = fresh.get(i) {
                        args[i] = value.clone();
                    }
                }
                6 if self.spec.merged.is_valid_arity(args.len() - 1) => {
                    args.pop();
                }
                7 => {
                    // Another kind of value where a single one stands, a range's cell included.
                    let all: Vec<_> = numbers(&args);
                    let place = if all.is_empty() { (i, None) } else { *rng.pick(&all) };
                    let reference = self.spec.merged.args.get(place.0).is_some_and(|a| a.is_reference_only());
                    if place.1.is_some() || args[i].get("range").is_none() && !reference {
                        *at_mut(&mut args, place) = rng
                            .pick(&[json!(null), json!(""), json!("5"), json!("abc"), json!(true), json!({"error": "NA"}), hex_f64(0.0)])
                            .clone();
                    }
                }
                _ => {
                    // The same row of every range left out, or written twice.
                    let height = args.iter().filter_map(|a| a["range"].as_array()).map(Vec::len).max().unwrap_or(0);
                    let (row, twice) = (rng.gen_range(height), rng.chance(0.5));
                    for arg in &mut args {
                        if let Some(rows) = arg.get_mut("range").and_then(Value::as_array_mut)
                            && rows.len() == height
                            && height > 1
                        {
                            if twice && height < 60 {
                                rows.insert(row, rows[row].clone());
                            } else {
                                rows.remove(row);
                            }
                        }
                    }
                }
            }
        }
        args
    }
}

/// Puts the last range at the sheet's last column, most often lying along a row and shorter than the others: what
/// SUMIF adds up is as long as the range it tests, whatever is given.
fn at_the_edge(case: &mut Case, rng: &mut Rng) {
    let ranges: Vec<usize> = (0..case.args.len()).filter(|i| case.args[*i].get("range").is_some()).collect();
    let Some(last) = ranges.last() else { return };
    case.edge = true;
    if rng.chance(0.7) {
        for i in &ranges {
            let rows = rows(&case.args[*i]).unwrap_or_default();
            let width = rows.first().map_or(0, Vec::len);
            if width < rows.len() {
                let turned: Vec<Vec<&Value>> = (0..width).map(|c| rows.iter().filter_map(|row| row.get(c)).collect()).collect();
                case.args[*i] = json!({ "range": turned });
            }
        }
    }
    if ranges.len() > 1 && rng.chance(0.7) {
        let short: Vec<Vec<Value>> = rows(&case.args[*last]).unwrap_or_default().into_iter().map(|row| row.into_iter().take(1).collect()).collect();
        case.args[*last] = json!({ "range": short });
    }
}

/// The number halfway between two, counted in the numbers a cell can hold; `None` between neighbours.
pub fn halfway(a: f64, b: f64) -> Option<f64> {
    let (low, high) = (f64_to_compact(a.min(b)), f64_to_compact(a.max(b)));
    (high - low >= 2).then(|| compact_to_f64(low + (high - low) / 2)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_code_unit_changes_the_lookup_or_one_of_two_results() {
        use crate::fuzz::smart::{excel, visit};
        let mut rng = Rng::from_seed(701);
        let settings = excel::usual_settings();
        let taught = Taught::new();
        for function in ["MATCH", "VLOOKUP", "HLOOKUP", "COUNTIF", "SUMIF", "AVERAGEIF", "ERROR.TYPE"] {
            let spec = DomainSpec::for_function(function).unwrap();
            let maker = Maker { spec: &spec, designed: &[], constants: Vec::new(), taught: &taught };
            let arm = format!("ordinary/plain/{function}");
            let case = (0..512).filter_map(|_| maker.make(&arm, None, &mut rng)).find(|c| {
                c.args.iter().filter_map(|arg| arg.get("range")?.as_array()).flatten()
                    .filter_map(Value::as_array).flatten().filter_map(Value::as_str)
                    .any(|s| s.encode_utf16().count() == 256)
            }).unwrap();
            assert!(visit::held_back(&case).is_none());
            let mut control = case.clone();
            for grid in control.args.iter_mut().filter_map(|arg| arg.get_mut("range")?.as_array_mut()) {
                for cell in grid.iter_mut().flat_map(|row| row.as_array_mut().unwrap()) {
                    if let Some(s) = cell.as_str() && s.encode_utf16().count() == 256 {
                        let last = s.chars().next_back().unwrap();
                        let mut shorter = s[..s.len() - last.len_utf8()].to_owned();
                        if last.len_utf16() == 2 {
                            shorter.push('A');
                        }
                        *cell = json!(shorter);
                    }
                }
            }
            let answers = excel::ours(&[case, control], &settings);
            if matches!(function, "MATCH" | "VLOOKUP" | "HLOOKUP") {
                assert!(answers.iter().all(|a| parse_hex_bits(&a["value"]).is_some()), "{function}");
                assert_ne!(answers[0]["value"], answers[1]["value"], "{function}");
            } else {
                assert_eq!(answers[0]["spill"][0], answers[1]["spill"][0], "{function}");
                assert_ne!(answers[0]["spill"][1], answers[1]["spill"][1], "{function}");
            }
        }
    }

    #[test]
    fn a_blank_fallback_keeps_every_setting_on_the_sheet() {
        use crate::fuzz::smart::{excel, visit};
        let mut rng = Rng::from_seed(47);
        let settings = excel::usual_settings();
        for function in ["TOCOL", "TOROW", "TAKE", "DROP", "WRAPROWS", "WRAPCOLS"] {
            let spec = DomainSpec::for_function(function).unwrap();
            let taught = Taught::new();
            let maker = Maker { spec: &spec, designed: &[], constants: Vec::new(), taught: &taught };
            let arm = format!("branch/settings/{function}");
            assert!(maker.arms().contains(&arm));
            let mut cases = Vec::new();
            for _ in 0..32 {
                let case = maker.make(&arm, None, &mut rng).unwrap();
                assert!(visit::held_back(&case).is_none(), "{}", case.shown());
                if case.args[0]["range"] == serde_json::json!([[null]]) {
                    cases.push(case);
                }
            }
            assert!(!cases.is_empty());
            let answers = excel::ours(&cases, &settings);
            for (case, answer) in cases.iter().zip(answers) {
                let expected = rows(&case.args[1]).unwrap();
                assert!((2..=4).contains(&(expected.len() * expected[0].len())));
                let errors = vec![vec!["error:Value"; expected[0].len()]; expected.len()];
                assert_eq!(answer["spill"], serde_json::json!(errors), "{}", case.shown());
            }
        }
    }

    #[test]
    fn a_source_file_gives_its_numbers() {
        let source = "const A: f64 = 0.000_001; // 77.5\nif x > 1.5e-7*y && n < 200 { z[3] = f64::from_bits(0x4005bf0a8b145769) }\nfor i in 0..50 {}\n#[cfg(test)] 99.5";
        assert_eq!(constants(source), [1.5e-7, 1e-6, std::f64::consts::E, 200.0]);
    }

    #[test]
    fn a_designed_batch_gives_its_rows_to_each_function_it_calls() {
        let designed = designed(&crate::corpus::repository_root()).unwrap();
        let spec = DomainSpec::for_function("ROUNDUP").unwrap();
        let taught = Taught::new();
        let maker = Maker { spec: &spec, designed: &designed, constants: Vec::new(), taught: &taught };
        let arm = "designed/round-typed-grid/ROUNDUP";
        assert!(maker.arms().iter().any(|a| a == arm));
        let mut rng = Rng::from_seed(1);
        for _ in 0..50 {
            let case = maker.make(arm, None, &mut rng).unwrap();
            assert!(case.args.len() == 2 && case.ordinary(), "{}", case.shown());
        }
    }

    #[test]
    fn halving_ends_at_neighbours() {
        let (mut low, mut high, mut steps) = (-3.0, 1e10, 0);
        while let Some(middle) = halfway(low, high) {
            if middle < 0.1 { low = middle } else { high = middle }
            steps += 1;
        }
        assert_eq!(high, 0.1);
        assert!(low < 0.1 && steps < 70, "{low} {steps}");
        let mut args = vec![json!({"range": [[hex_f64(1.0), "a"], [null, hex_f64(2.0)]]}), hex_f64(3.0)];
        assert_eq!(numbers(&args), [(0, Some((0, 0))), (0, Some((1, 1))), (1, None)]);
        *at_mut(&mut args, (0, Some((1, 1)))) = json!("b");
        assert_eq!(args[0]["range"][1][1], "b");
    }
}
