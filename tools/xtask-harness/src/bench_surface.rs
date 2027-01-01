//! A single measured point of tools/scale-suite. The parent bounds time and
//! memory, and repeats each point in a fresh process. No clocks in the engine.
use super::growth::{Content, Generated, Sheet};
use calc_host::value::{CalcValue, CellKey};
use calc_host::{
    CellEdit, CellInput, FiniteNumber, HostCommand, HostState, ProjectedValue, ProjectionRequest,
    calculate_full, data_edge, dispatch, project,
};
use calc_skin::grid::Direction;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub const USAGE: &str = "bench --surface <grid|spill|strips|resize|direct|index|hash> <rows> <cols> <threads> <new.xlsx>";

#[derive(Clone, Copy)]
struct Point {
    shape: Shape,
    rows: u32,
    cols: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Grid,
    Spill,
    Strips,
    Resize,
    Direct,
    Index,
    Hash,
}

impl Point {
    fn new(name: &str, rows: u32, cols: u32) -> Result<Self, String> {
        let shape = match name {
            "grid" => Shape::Grid,
            "spill" => Shape::Spill,
            "strips" => Shape::Strips,
            "resize" => Shape::Resize,
            "direct" => Shape::Direct,
            "index" => Shape::Index,
            "hash" => Shape::Hash,
            _ => return Err(USAGE.into()),
        };
        if !(4..=1_000_000).contains(&rows)
            || !(1..=1024).contains(&cols)
            || rows * cols > 1_000_000
            || (matches!(shape, Shape::Direct | Shape::Index | Shape::Hash) && cols < 2)
        {
            return Err("need 4..1000000 rows, 1..1024 columns (at least two for readers), <= 1000000 outputs".into());
        }
        Ok(Self { shape, rows, cols })
    }

    fn initial(self) -> u32 {
        if self.shape == Shape::Resize {
            self.rows
        } else {
            1
        }
    }

    fn book(self) -> Generated {
        use Content::{Dynamic, Number, Uncalculated};
        let Self { rows, cols, shape } = self;
        let mut cells = vec![
            (1, 1, Number(self.initial().into())),
            (1, 2, Uncalculated("A2*2".into())),
            (2, 1, Number(1.0)),
        ];
        match shape {
            Shape::Spill => {
                cells.push((3, 2, Dynamic(format!("_xlfn.SEQUENCE({rows},{cols},$A$1)"))))
            }
            Shape::Resize => cells.push((3, 2, Dynamic(format!("_xlfn.SEQUENCE($A$1,{cols},1)")))),
            Shape::Strips => {
                for i in 0..rows {
                    cells.push((
                        i + 3,
                        2,
                        Dynamic(format!("_xlfn.SEQUENCE(1,{cols},$A$1+{})", i * cols)),
                    ))
                }
            }
            Shape::Grid => {
                for i in 0..rows {
                    for j in 0..cols {
                        cells.push((i + 3, j + 2, Uncalculated(format!("$A$1+{}", i * cols + j))))
                    }
                }
            }
            Shape::Direct | Shape::Index | Shape::Hash => {
                cells.push((3, 2, Dynamic(format!("_xlfn.SEQUENCE({rows},1,$A$1)"))));
                for i in 0..rows {
                    let source = match shape {
                        Shape::Direct => format!("B{}", i + 3),
                        Shape::Index => format!("INDEX($B$3:$B${},{})", rows + 2, i + 1),
                        _ => format!("INDEX(_xlfn.ANCHORARRAY($B$3),{})", i + 1),
                    };
                    for j in 1..cols {
                        cells.push((i + 3, j + 2, Uncalculated(format!("{source}+{}", j * rows))))
                    }
                }
            }
        }
        Generated {
            sheets: vec![Sheet {
                name: "Grid".into(),
                cells,
                table: None,
            }],
            edit: (0, 1, 1),
            iterate: false,
            macros: None,
        }
    }

    // All answers are small positive integers, exactly representable in binary64.
    fn check(self, host: &HostState, input: u32, local: u32) -> Result<(), String> {
        let id = host.sheets()[0].id();
        let at = |i, j| CellKey::new(id, i, j).unwrap();
        let rows = if self.shape == Shape::Resize {
            input
        } else {
            self.rows
        };
        let start = if self.shape == Shape::Resize {
            1
        } else {
            input
        };
        let column_first = matches!(self.shape, Shape::Direct | Shape::Index | Shape::Hash);
        let mut cells = vec![(at(1, 2), local * 2)];
        let verify = |pairs: &[(CellKey, u32)]| -> Result<(), String> {
            let request = ProjectionRequest {
                cells: pairs.iter().map(|p| p.0).collect(),
            };
            let page = project(host, &request).map_err(|e| format!("project: {e}"))?;
            if page.cells().len() != pairs.len() {
                return Err("incomplete projection".into());
            }
            for ((key, n), cell) in pairs.iter().zip(page.cells()) {
                match cell.value() {
                    ProjectedValue::Empty if *n == 0 => (),
                    ProjectedValue::Calculated { value, calculation }
                        if *n != 0
                            && *value == CalcValue::number((*n).into())
                            && !calculation.held_by_circular_rule()
                            && !calculation.reads_external_links() =>
                    {
                        ()
                    }
                    v => {
                        return Err(format!(
                            "{} expected {n}, got {v:?}",
                            super::growth::a1(key.row(), key.column())
                        ));
                    }
                }
            }
            Ok(())
        };
        for i in 0..self.rows {
            for j in 0..self.cols {
                let delta = if column_first {
                    j * self.rows + i
                } else {
                    i * self.cols + j
                };
                // Zero is a sentinel for the cleared tail of a shrunken spill.
                cells.push((at(i + 3, j + 2), if i < rows { start + delta } else { 0 }));
                if cells.len() == 4096 {
                    verify(&cells)?;
                    cells.clear()
                }
            }
        }
        if !cells.is_empty() {
            verify(&cells)?
        }
        for (key, dir, want) in [
            (at(1, 1), Direction::Down, at(2, 1)),
            (at(3, 2), Direction::Down, at(rows + 2, 2)),
            (at(rows + 2, 2), Direction::Up, at(3, 2)),
        ] {
            let got = data_edge(host, key, dir);
            if got != want {
                return Err(format!("data edge from {key:?}: {got:?} expected {want:?}"));
            }
        }
        Ok(())
    }
}

fn micros(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e6
}

fn measure(mut check: impl FnMut() -> bool) -> Result<f64, String> {
    let start = Instant::now();
    for n in 1..=10000 {
        if !check() {
            return Err("navigation changed destination".into());
        }
        if n == 10000 || start.elapsed() >= Duration::from_millis(12) {
            return Ok(micros(start) / f64::from(n));
        }
    }
    unreachable!()
}

pub(super) fn run(args: &[String]) -> Result<Value, String> {
    let [shape, rows, cols, threads, path] = args else {
        return Err(USAGE.into());
    };
    let parse = |n: &str| n.parse::<u32>().map_err(|_| USAGE.to_string());
    let p = Point::new(shape, parse(rows)?, parse(cols)?)?;
    let threads = parse(threads)?;
    if !(1..=64).contains(&threads) {
        return Err(USAGE.into());
    }
    let bytes = p.book().package();
    use std::io::Write;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(|e| format!("{path}: {e}"))?;
    evaluate(p, shape, bytes, threads)
}

fn evaluate(p: Point, shape: &str, bytes: Vec<u8>, threads: u32) -> Result<Value, String> {
    let start = Instant::now();
    let mut host = super::growth::open(bytes)?;
    host.set_threads(threads as usize);
    let open = micros(start);
    let mut phases = json!({});
    let mut input = p.initial();
    let mut local = 1;
    let id = host.sheets()[0].id();
    let at = |i, j| CellKey::new(id, i, j).unwrap();
    for phase in ["first", "full", "local", "edit", "restore"] {
        let start = Instant::now();
        match phase {
            "first" => (),
            "full" => {
                calculate_full(&mut host);
            }
            _ => {
                let (row, v) = if phase == "local" {
                    local = 2;
                    (2, local)
                } else {
                    input = if phase == "restore" {
                        p.initial()
                    } else if p.shape == Shape::Resize {
                        p.rows / 2
                    } else {
                        2
                    };
                    (1, input)
                };
                let base = host.revision();
                dispatch(
                    &mut host,
                    HostCommand {
                        base,
                        edits: vec![CellEdit::Set {
                            at: at(row, 1),
                            input: CellInput::Number(FiniteNumber::new(v.into()).unwrap()),
                        }],
                    },
                )
                .map_err(|e| format!("{phase} dispatch: {e}"))?;
            }
        }
        let request = micros(start);
        let done = super::recalculate(&mut host, |_| {}).map_err(|e| format!("{phase}: {e}"))?;
        phases[phase] = json!(micros(start));
        phases[format!("{phase}_request")] = json!(request);
        phases[format!("{phase}_order")] = json!(done.order.0 * 1e6);
        phases[format!("{phase}_evaluate")] = json!(done.evaluate.0 * 1e6);
        phases[format!("{phase}_published")] = json!(done.published);
        p.check(&host, input, local)
            .map_err(|e| format!("{phase}: {e}"))?;
    }
    let last = p.rows + 2;
    let near = measure(|| data_edge(&host, at(1, 1), Direction::Down) == at(2, 1))?;
    let down = measure(|| data_edge(&host, at(3, 2), Direction::Down) == at(last, 2))?;
    let up = measure(|| data_edge(&host, at(last, 2), Direction::Up) == at(3, 2))?;
    let used_end = measure(|| host.used_end(id) == Some(at(last, p.cols + 1)))?;
    let read_four = |first| {
        let request = ProjectionRequest {
            cells: (first..first + 4).map(|row| at(row, 2)).collect(),
        };
        measure(|| {
            project(&host, &request).is_ok_and(|page| std::hint::black_box(page.cells()).len() == 4)
        })
    };
    let head4 = read_four(3)?;
    let tail4 = read_four(last - 3)?;
    let (rss, private) = super::peak_memory().unzip();
    Ok(
        json!({"shape":shape,"rows":p.rows,"cols":p.cols,"threads":threads,
        "open":open,"used_end":used_end,"head4":head4,"tail4":tail4,"near":near,"down":down,"up":up,"peak_ws_bytes":rss,"peak_private_bytes":private,"phases":phases}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangular_outputs_and_navigation_survive_both_edits() {
        for shape in [
            "grid", "strips", "resize", "spill", "hash", "direct", "index",
        ] {
            let p = Point::new(shape, 9, 3).unwrap();
            let value = evaluate(p, shape, p.book().package(), 1)
                .unwrap_or_else(|e| panic!("{shape}: {e}"));
            assert_eq!(value["rows"], 9);
            assert_eq!(value["cols"], 3);
            assert!(value["phases"]["restore"].is_number());
        }
    }

    #[test]
    fn invalid_dimensions_are_rejected_before_allocation() {
        for (name, n, c) in [
            ("hash", 8, 1),
            ("grid", u32::MAX, 500),
            ("spill", 10000, 101),
            ("unknown", 10, 10),
        ] {
            assert!(Point::new(name, n, c).is_err());
        }
    }
}
