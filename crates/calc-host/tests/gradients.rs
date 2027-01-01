//! Slopes of results, forward and backward, against whole trials and derivatives known from calculus
//! (docs/design/fast-calc/SPEC.md, 6).

use super::trials::{at, open, send, settle, typed};
use calc_host::value::{CalcValue, CellKey, ExcelText, GridArea};
use calc_host::*;
use std::collections::BTreeMap;

fn number(value: f64) -> CalcValue {
    CalcValue::number(value)
}

/// What `ask` gets of a point with numbers in some cells.
fn point<T>(book: &HostSession, inputs: &[(&str, f64)], results: &[&str], ask: impl FnOnce(&Point<'_, '_>) -> T) -> T {
    let (cells, values): (Vec<_>, Vec<_>) = inputs.iter().map(|(cell, value)| (Input { cell: at(book, cell), may_be: Domain::Number }, number(*value))).unzip();
    let results: Vec<_> = results.iter().map(|cell| at(book, cell)).collect();
    book.host().with_fast_calc(|fast| ask(&fast.point(&cells, &values, &results))).unwrap()
}

fn slope(slope: &Slope) -> f64 {
    match slope {
        Slope::By { slope, .. } => *slope,
        other => panic!("{other:?}"),
    }
}

fn near(a: f64, b: f64, part: f64) -> bool {
    (a - b).abs() <= part * a.abs().max(b.abs()).max(1e-9)
}

#[test]
fn slopes_by_rules_and_sums_are_the_derivatives() {
    let book = typed(&[
        ("A1", "2"), ("A2", "3"), ("A3", "0.5"),
        ("B1", "=A1*A2+A3"), ("B2", "=A1/A2"), ("B3", "=A1^A2"), ("B4", "=EXP(A3)"), ("B5", "=LN(A1)*SQRT(A2)"), ("B6", "=-A1+50%*A2"),
        ("B7", "=IF(A1>1,A1*A1,A2)"), ("B8", "=MAX(A1,A2)"), ("B9", "=ABS(A1-A2)"), ("C1", "=SUM(A1:A3)"), ("C2", "=SUMPRODUCT(A1:A3,B1:B3)"),
        ("C3", "=AVERAGE(A1:A5)"), ("C4", "=B1*B1"), ("C5", "=NORM.S.DIST(A3,TRUE)"), ("C6", "=SIN(A1)+COS(A2)"),
    ]);
    let (x, y, z) = (2.0_f64, 3.0_f64, 0.5_f64);
    let root = (2.0 * std::f64::consts::PI).sqrt();
    let (b1, b2, b3) = (x * y + z, x / y, x.powf(y));
    let rows: [(&str, [f64; 3]); 15] = [
        ("B1", [y, x, 1.0]), ("B2", [1.0 / y, -x / y / y, 0.0]), ("B3", [y * x.powf(y - 1.0), b3 * x.ln(), 0.0]), ("B4", [0.0, 0.0, z.exp()]),
        ("B5", [y.sqrt() / x, x.ln() / 2.0 / y.sqrt(), 0.0]), ("B6", [-1.0, 0.5, 0.0]), ("B7", [2.0 * x, 0.0, 0.0]), ("B8", [0.0, 1.0, 0.0]),
        ("B9", [-1.0, 1.0, 0.0]), ("C1", [1.0; 3]),
        ("C2", [b1 + x * y + y / y + z * y * x.powf(y - 1.0), x * x + b2 - x / y + z * b3 * x.ln(), x + b3]),
        ("C3", [1.0 / 3.0; 3]), ("C4", [2.0 * b1 * y, 2.0 * b1 * x, 2.0 * b1]), ("C5", [0.0, 0.0, (-z * z / 2.0).exp() / root]),
        ("C6", [x.cos(), -y.sin(), 0.0]),
    ];
    let names = rows.map(|(cell, _)| cell);
    point(&book, &[("A1", x), ("A2", y), ("A3", z)], &names, |point| {
        for (result, (cell, expected)) in rows.iter().enumerate() {
            let mut weights = vec![0.0; rows.len()];
            weights[result] = 1.0;
            let back = point.backward(&weights);
            for (input, expected) in expected.iter().enumerate() {
                let mut direction = [0.0; 3];
                direction[input] = 1.0;
                let forward = &point.forward(&direction)[result];
                assert!(matches!(back[input], Slope::By { from: Source::Rules, .. }), "{cell} {:?}", back[input]);
                assert!(near(slope(&back[input]), *expected, 1e-12), "{cell} by input {input}: {:?}, {expected}", back[input]);
                assert!(near(slope(forward), *expected, 1e-12), "{cell} by input {input}: {forward:?}, {expected}");
            }
        }
        assert!(matches!(point.backward(&[0., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., 0., 0., 0.])[0], Slope::By { warning: Some(Warning::Branch), .. }));
        let linear: Vec<_> = (0..names.len()).filter(|result| point.is_linear(*result)).map(|result| names[result]).collect();
        assert_eq!(linear, ["B6", "C1", "C3"]);
    });
    assert!(point(&book, &[("A1", x), ("A3", z)], &["B1", "C1", "B6", "C3"], |point| (0..4).all(|result| point.is_linear(result))));
    assert!(!point(&book, &[("A1", x), ("A2", y)], &["B1"], |point| point.is_linear(0)));
}

/// A sum over a range with more around it has its slopes without a step, and is linear where nothing that moves is
/// multiplied with another. What stands behind one result says nothing about the others.
#[test]
fn a_result_is_linear_whatever_stands_behind_the_others() {
    let formulas = [
        "=SUM(A1:A2)-C1", "=C1-SUM(A1:A2)", "=SUM(A1:A2)*D1", "=SUM(A1:A2)+SUM(B1:B2)", "=SUMPRODUCT(A1:A2,D1:D2)+C1", "=-AVERAGE(A1:A3)/D2+50%*C1",
        "=SUM(A1:A2,C1)-D1", "=D1*D2", "=SUM(F1:F2)-SUM(F3:F4)", "=SUM(A1:A2)*D9-SUM(A1:A2)",
        // Not these.
        "=SUM(A1:A2)*A1", "=C1/SUM(A1:A2)", "=SUMPRODUCT(A1:A2,A1:A2)+C1", "=IF(A1>-100,A1,0)", "=SUM(F11:F12)-C1", "=1/(SUM(A1:A2)-5)", "=A1&\"x\"",
    ];
    let mut cells = vec![("A1", "2"), ("A2", "3"), ("A3", "text"), ("B1", "=A1*D1"), ("B2", "=A2-7"), ("C1", "5"), ("D1", "4"), ("D2", "0.25"), ("D9", "0")];
    let names: Vec<String> = (1..=formulas.len()).map(|row| format!("F{row}")).collect();
    cells.extend(names.iter().map(String::as_str).zip(formulas));
    let book = typed(&cells);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let inputs = [("A1", 2.0), ("A2", 3.0), ("C1", 5.0)];
    point(&book, &inputs, &names, |here| {
        for (result, formula) in formulas.iter().enumerate() {
            assert_eq!(here.is_linear(result), result < 10, "{formula}");
            let Ok(before) = here.value(result) else { continue };
            for input in 0..if result < 10 { 3 } else { 0 } {
                let mut direction = [0.0; 3];
                direction[input] = 1.0;
                let forward = here.forward(&direction)[result].clone();
                assert!(matches!(forward, Slope::By { from: Source::Rules, .. }), "{formula} {forward:?}");
                let mut weights = vec![0.0; formulas.len()];
                weights[result] = 1.0;
                assert!(near(slope(&here.backward(&weights)[input]), slope(&forward), 1e-12), "{formula}");
                // The slope holds far away.
                let mut far = inputs;
                far[input].1 += 1000.0;
                let after = point(&book, &far, &[names[result]], |far| far.value(0).clone()).unwrap().as_number().unwrap();
                let by = (after - before.as_number().unwrap()) / 1000.0;
                assert!(near(by, slope(&forward), 1e-9) || (by - slope(&forward)).abs() < 1e-9, "{formula} by input {input}: {by}, {forward:?}");
            }
        }
    });
}

/// Functions without a rule, arrays, texts on the way and an address that is worked out.
#[test]
fn slopes_by_steps_are_those_of_whole_trials() {
    let book = typed(&[
        ("A1", "2.5"), ("A2", "3.5"), ("A3", "0.07"),
        ("B1", "=PMT(A3/12,120,1000*A1)"), ("B2", "=A1^2*GAMMALN(A2)"), ("B3", "=STDEV.S(A1:A3)"), ("D1", "=A1:A3*A2"), ("B4", "=SUM(D1#)"),
        ("B5", "=LET(x,A1*A2,x+x^2)"), ("B6", "=REDUCE(0,A1:A3,LAMBDA(a,b,a+b*b))"), ("B7", "=SUM(OFFSET(A1,0,0,2))"), ("B8", "=MMULT(TRANSPOSE(A1:A3),A1:A3)"),
        ("B9", "=D2+1"),
    ]);
    let inputs = [("A1", 2.5), ("A2", 3.5), ("A3", 0.07)];
    let results = ["B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8", "B9"];
    let cells: Vec<CellKey> = results.iter().map(|cell| at(&book, cell)).collect();
    point(&book, &inputs, &results, |point| {
        for result in 0..results.len() {
            let mut weights = vec![0.0; results.len()];
            weights[result] = 1.0;
            for (input, found) in point.backward(&weights).iter().enumerate() {
                let by = inputs[input].1 * 1e-5;
                let moved = |by: f64| -> f64 {
                    let changed = inputs.iter().enumerate().map(|(place, (cell, value))| (at(&book, cell), number(if place == input { value + by } else { *value })));
                    book.host().fast_calc([changed.collect()], &cells[result..=result], || true).unwrap()[0][0].as_ref().unwrap().as_number().unwrap()
                };
                let whole = (moved(by) - moved(-by)) / (2.0 * by);
                assert!((slope(found) - whole).abs() <= 1e-5 * whole.abs().max(1.0), "{} by {}: {found:?}, whole trials {whole}", results[result], inputs[input].0);
            }
        }
    });
}

#[test]
fn a_kink_a_jump_and_what_is_no_number_are_told() {
    let book = typed(&[
        ("A1", "3"), ("A2", "3"), ("B1", "=MAX(A1,A2)"), ("B2", "=ABS(A1-A2)"), ("B3", "=ROUND(A1,0)*A2"), ("B4", "=INDEX(D1:D5,A1)"), ("D1", "7"), ("D2", "8"),
        ("D3", "9"), ("D4", "10"), ("D5", "11"), ("B5", "=A1&\"x\""), ("B6", "=LEN(B5)+A2"), ("B7", "=(A1-3)^2+GAMMALN(5)*0"), ("B8", "=IF(A1>=A2,1,2)*A1"), ("B9", "=1/(A1-3)"),
    ]);
    let results = ["B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8", "B9"];
    let ask = |result: usize| {
        point(&book, &[("A1", 3.0), ("A2", 3.0)], &results, |point| {
            let mut weights = vec![0.0; results.len()];
            weights[result] = 1.0;
            point.backward(&weights)
        })
    };
    let doubtful = |slope: &Slope, cell: &str| matches!(slope, Slope::Doubtful { at: found, .. } if *found == at(&book, cell));
    for (result, cell) in [(0, "B1"), (1, "B2"), (3, "B4"), (7, "B8")] {
        assert!(doubtful(&ask(result)[0], cell), "{cell} {:?}", ask(result));
    }
    assert!(matches!(ask(2)[0], Slope::By { slope: 0.0, warning: Some(Warning::Rounding), .. }), "{:?}", ask(2));
    assert!(matches!(ask(2)[1], Slope::By { slope, .. } if near(slope, 3.0, 1e-6)), "{:?}", ask(2));
    assert!(matches!(&ask(4)[0], Slope::None(why) if why.at == at(&book, "B5")), "{:?}", ask(4));
    // The text gets longer with the smallest step.
    assert!(doubtful(&ask(5)[0], "B5"), "{:?}", ask(5));
    // At the bottom of a square both sides differ, because it is curved.
    assert!(matches!(ask(6)[0], Slope::By { slope, .. } if slope.abs() < 1e-6), "{:?}", ask(6));
    assert!(matches!(&ask(8)[0], Slope::None(_)), "{:?}", ask(8));
}

/// A number that is zero decides as `<>0` does: the smallest move takes the other branch.
#[test]
fn a_number_as_a_condition_jumps_at_zero() {
    let book = typed(&[
        ("A1", "0"), ("A2", "0"), ("A3", "1"), ("B1", "=IF(A1<>0,12,A1*7+4)"), ("B2", "=IF(A1,12,A1*7+4)"), ("B3", "=IF(A3-1,12,A3)"), ("B4", "=IF(A1*A2,12,A1)"),
        ("B5", "=IF(A1+A2,12,4)"), ("B6", "=IF(MIN(A1,A3),12,A1)"), ("C1", "=IF(A3,A1*7,4)"), ("C2", "=IF((A1>1)*(A3>0),12,A1*7)"), ("C3", "=IF(IF(A1>1,1,0)*A3,12,A1*7)"),
        ("C4", "=IF(A4,12,A1*7)"),
    ]);
    let results = ["B1", "B2", "B3", "B4", "B5", "B6", "C1", "C2", "C3", "C4"];
    let inputs = [("A1", 0.0), ("A2", 0.0), ("A3", 1.0)];
    point(&book, &inputs, &results, |point| {
        for (result, cell) in results.iter().enumerate() {
            let mut weights = vec![0.0; results.len()];
            weights[result] = 1.0;
            let input = usize::from(*cell == "B3") * 2;
            let mut direction = [0.0; 3];
            direction[input] = 1.0;
            for slope in [point.backward(&weights).swap_remove(input), point.forward(&direction).swap_remove(result)] {
                if cell.starts_with('B') {
                    assert!(matches!(slope, Slope::Doubtful { at: found, .. } if found == at(&book, cell)), "{cell} {slope:?}");
                } else {
                    // Here a small move leaves the condition as it is.
                    assert!(matches!(slope, Slope::By { slope: 7.0, .. }), "{cell} {slope:?}");
                }
            }
        }
    });
}

#[test]
fn whole_numbers_and_choices_have_changes() {
    let mut book = typed(&[("A1", "2"), ("A2", "10"), ("B1", "=A1*A2"), ("B2", "=IF(ISBLANK(A3),0,LEN(A3))"), ("B3", "=B1+B2")]);
    let cell = at(&book, "A3");
    send(&mut book, SkinIntent::EnterCell { at: cell, text: "no".into() });
    let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
    let inputs = [
        Input { cell: at(&book, "A1"), may_be: Domain::Whole { from: 0.0, to: 2.0 } },
        Input { cell: at(&book, "A2"), may_be: Domain::Number },
        Input { cell, may_be: Domain::Choice(vec![text("no"), text("yes"), CalcValue::empty(), number(12345.0), CalcValue::logical(true)]) },
    ];
    let results = [at(&book, "B3")];
    book.host().with_fast_calc(|fast| {
        let point = fast.point(&inputs, &[number(2.0), number(10.0), text("no")], &results);
        assert_eq!(point.value(0), &Ok(number(22.0)));
        assert_eq!(point.changes(0), [Change { to: number(1.0), results: vec![Ok(number(12.0))] }]);
        assert_eq!(point.changes(1), []);
        let changes: Vec<_> = point.changes(2).into_iter().map(|change| change.results[0].clone().unwrap().as_number().unwrap()).collect();
        assert_eq!(changes, [23.0, 20.0, 25.0, 24.0]);
        let slopes = point.backward(&[1.0]);
        assert_eq!((slope(&slopes[0]), slope(&slopes[1])), (10.0, 2.0));
        assert!(matches!(&slopes[2], Slope::None(why) if why.at == cell && matches!(why.why, Why::NoSlope(_))));
        assert!(matches!(&point.forward(&[0.0, 0.0, 1.0])[0], Slope::None(_)));
        assert_eq!(slope(&point.forward(&[1.0, 0.5, 0.0])[0]), 11.0);
    }).unwrap();
}

/// A search that goes down the slopes finds the least squares of a line through points.
/// What is multiplied by zero has no slope just there, but its jump counts as soon as the other factor moves.
#[test]
fn a_jump_is_told_where_the_other_factor_is_zero() {
    let book = typed(&[
        ("A1", "0"), ("A2", "3"), ("A3", "0"), ("A4", "1"), ("B1", "=IF(A1<>0,20,-3)"), ("B2", "7"), ("B3", "=IF(A4<>1,20,-3)"), ("D1", "20"), ("E1", "0"),
        ("C1", "=A1*B1"), ("C2", "=SUMPRODUCT(A1:A2,B1:B2)"), ("C3", "=A1/B1"), ("C4", "=PRODUCT(A1,B1)"), ("C5", "=2+A1*(B1+1)"), ("C6", "=MAX(5,B1)"),
        ("C7", "=A4^B3"), ("C8", "=C1+1"), ("C9", "=LET(x,A1,x*B1)"),
        ("F1", "=A1*D1"), ("F2", "=SUMPRODUCT(A1:A2,D1:D2)"), ("F3", "=E1*B1+A1*20"),
    ]);
    let results = ["C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8", "C9", "F1", "F2", "F3"];
    let inputs = [("A1", 0.0), ("A2", 3.0), ("A3", 0.0), ("A4", 1.0)];
    point(&book, &inputs, &results, |point| {
        for (result, cell) in results.iter().enumerate() {
            let mut weights = vec![0.0; results.len()];
            weights[result] = 1.0;
            let (input, jumps) = if *cell == "C7" { (3, "B3") } else { (0, "B1") };
            let mut direction = [0.0; 4];
            direction[input] = 1.0;
            for slope in [point.backward(&weights).swap_remove(input), point.forward(&direction).swap_remove(result)] {
                if cell.starts_with('C') {
                    assert!(matches!(slope, Slope::Doubtful { at: found, .. } if found == at(&book, jumps)), "{cell} {slope:?}");
                } else {
                    // Here the other factor stays zero, or nothing jumps.
                    assert!(matches!(slope, Slope::By { slope: 20.0, .. }), "{cell} {slope:?}");
                }
            }
        }
    });
}

#[test]
fn a_search_by_slopes_finds_a_known_answer() {
    let mut cells: Vec<(String, String)> = vec![("A1".into(), "0".into()), ("A2".into(), "0".into())];
    for (row, (x, y)) in [(1.0, 5.1), (2.0, 6.9), (3.0, 9.2), (4.0, 10.8)].into_iter().enumerate() {
        let row = row + 1;
        cells.extend([(format!("C{row}"), format!("{x}")), (format!("D{row}"), format!("{y}")), (format!("E{row}"), format!("=($A$1+$A$2*C{row}-D{row})^2"))]);
    }
    cells.push(("F1".into(), "=SUM(E1:E4)".into()));
    let book = typed(&cells.iter().map(|(cell, text)| (cell.as_str(), text.as_str())).collect::<Vec<_>>());
    let (mut x, inputs) = ([0.0_f64, 0.0], ["A1", "A2"].map(|cell| Input { cell: at(&book, cell), may_be: Domain::Number }));
    book.host().with_fast_calc(|fast| {
        let gradient = |x: [f64; 2]| {
            let found = fast.point(&inputs, &x.map(number), &[at(&book, "F1")]).backward(&[1.0]);
            [slope(&found[0]), slope(&found[1])]
        };
        // The slopes change by the same everywhere, so two of them give the way to the bottom.
        for _ in 0..3 {
            let (g, a, b) = (gradient(x), gradient([x[0] + 1.0, x[1]]), gradient([x[0], x[1] + 1.0]));
            let (h11, h12, h22) = (a[0] - g[0], a[1] - g[1], b[1] - g[1]);
            let determinant = h11 * h22 - h12 * h12;
            x = [x[0] - (h22 * g[0] - h12 * g[1]) / determinant, x[1] - (h11 * g[1] - h12 * g[0]) / determinant];
        }
    }).unwrap();
    assert!(near(x[0], 3.15, 1e-9) && near(x[1], 1.94, 1e-9), "{x:?}");
}

/// A jump that is as high to both sides looks like a steep line to one step, and is steeper still to a smaller one.
#[test]
fn a_jump_as_high_to_both_sides_is_told() {
    let book = typed(&[
        ("A1", "0"), ("A2", "0"), ("A3", "5"), ("B1", "=SIGN(A1)"), ("B2", "=IFS(A1<0,-1,A1>0,1,TRUE,0)"), ("B3", "=SIGN(A1)+A3*A1"), ("B4", "=SIGN(A3-5)/1000+100"),
        ("B20", "=SIGN(A1:A2)"), ("D1", "=A1*10"), ("B6", "=SIGN(D1)"), ("B7", "=CHOOSE(2+SIGN(A1),7,8,9)"),
        ("C1", "=SIGN(A1+1)+A1*7"), ("C2", "=SINH(A1*7)"), ("C3", "=TANH(A1*7000)/1000"), ("C4", "=ATAN(A1*7)+1000000"), ("C5", "=SUM(A1:A2*7)"), ("C6", "=PV(0,1,-7*A1)"),
    ]);
    let results = ["B1", "B2", "B3", "B4", "B20", "B6", "B7", "C1", "C2", "C3", "C4", "C5", "C6"];
    let inputs = [("A1", 0.0), ("A2", 0.0), ("A3", 5.0)];
    point(&book, &inputs, &results, |point| {
        for (result, cell) in results.iter().enumerate() {
            let mut weights = vec![0.0; results.len()];
            weights[result] = 1.0;
            let input = usize::from(*cell == "B4") * 2;
            let mut direction = [0.0; 3];
            direction[input] = 1.0;
            for slope in [point.backward(&weights).swap_remove(input), point.forward(&direction).swap_remove(result)] {
                if cell.starts_with('B') {
                    assert!(matches!(slope, Slope::Doubtful { at: found, .. } if found == at(&book, cell)), "{cell} {slope:?}");
                } else {
                    assert!(matches!(slope, Slope::By { slope, .. } if near(slope, 7.0, 1e-3)), "{cell} {slope:?}");
                }
            }
        }
    });
}

/// In made and real workbooks every slope agrees with whole trials or is marked. `GRADIENT_FOLDER` takes another folder,
/// `GRADIENT_BOOKS=4:1` one in four from the second.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn slopes_in_workbooks_agree_with_whole_trials() {
    let books = std::env::var("GRADIENT_BOOKS").ok();
    let (step, first) = books.as_deref().and_then(|books| books.split_once(':')).map_or((25, 3), |(step, first)| (step.parse().unwrap(), first.parse().unwrap()));
    let mut folders = vec![std::env::var_os("GRADIENT_FOLDER").map_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures").into(), std::path::PathBuf::from)];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() { folders.push(path) } else if path.extension().is_some_and(|kind| kind == "xlsx" || kind == "xls") { files.push(path) }
        }
    }
    // Their results are the last digits of large numbers, or a regression over columns that depend on each other. In the
    // last one COUNT reads cells of an array that ends just there (SPEC.md, 6.7).
    let left_out = ["ms-fp-ties", "other-fc-tiny-rate", "ms-linest-rank", "manualentry-readers"];
    files.retain(|path| path.components().all(|part| !left_out.iter().any(|name| part.as_os_str() == *name)));
    files.sort();
    let (mut told, mut wrong): (BTreeMap<&str, usize>, Vec<String>) = Default::default();
    // By its name, so that a new workbook doesn't change which others are taken.
    let taken = |path: &&std::path::PathBuf| {
        let name: usize = path.components().rev().take(2).flat_map(|part| part.as_os_str().as_encoded_bytes()).fold(0, |sum, byte| (sum * 31 + usize::from(*byte)) % 1_000_003);
        name % step == first
    };
    for path in files.iter().filter(taken) {
        let package = std::fs::read(path).unwrap();
        if package.len() > 400_000 { continue }
        let Some(mut book) = open(package) else { continue };
        if !book.dispatch(SkinIntent::Recalculate).accepted() { continue }
        settle(&mut book);
        let host = book.host();
        let (mut inputs, mut results) = (Vec::new(), Vec::new());
        for at in host.sheets().iter().flat_map(|sheet| host.input_cells(sheet.id())) {
            match host.model().cell(at) {
                Some(calc_doc_model::CellInput::Number(value)) if inputs.len() < 3 && host.dependency_readers(GridArea::cell(at)).next().is_some() => inputs.push((at, value.get())),
                Some(calc_doc_model::CellInput::Formula(_)) if results.len() < 40 && host.shows_number(at) => results.push(at),
                _ => {}
            }
        }
        if inputs.is_empty() || results.is_empty() { continue }
        host.with_fast_calc(|fast| {
            let cells: Vec<_> = inputs.iter().map(|(cell, _)| Input { cell: *cell, may_be: Domain::Number }).collect();
            let values: Vec<_> = inputs.iter().map(|(_, value)| number(*value)).collect();
            if fast.survey(&inputs.iter().map(|(cell, _)| *cell).collect::<Vec<_>>(), &results).work.cells_read > 200_000 { return }
            let point = fast.point(&cells, &values, &results);
            let plain = fast.trial(inputs.iter().map(|(cell, value)| (*cell, number(*value))).collect(), &results);
            assert!((0..results.len()).all(|result| point.value(result) == &plain[result]), "{}", path.display());
            for (input, (cell, value)) in inputs.iter().enumerate() {
                let mut direction = vec![0.0; inputs.len()];
                direction[input] = 1.0;
                let forward = point.forward(&direction);
                let by = if *value == 0.0 { 1e-5 } else { value.abs() * 1e-5 };
                let moved = |by: f64| {
                    let mut changed: BTreeMap<_, _> = inputs.iter().map(|(cell, value)| (*cell, number(*value))).collect();
                    changed.insert(*cell, number(value + by));
                    fast.trial(changed, &results)
                };
                let (up, down) = (moved(by), moved(-by));
                // Beside a very large number a small move is lost in the whole trials.
                let large = 4096.0;
                let (far_up, far_down) = (moved(large), moved(-large));
                for (result, slope) in forward.iter().enumerate() {
                    let mut weights = vec![0.0; results.len()];
                    weights[result] = 1.0;
                    let back = point.backward(&weights).swap_remove(input);
                    // A step of a rounded value can lie between the two trials: such a slope says so.
                    if let Slope::By { warning: Some(_), .. } = slope { *told.entry("with a warning").or_default() += 1; continue }
                    let own = match (slope, &back) {
                        // Terms that nearly cancel leave the last digits to the order in which they are added.
                        (Slope::By { slope: a, .. }, Slope::By { slope: b, .. }) if near(*a, *b, 1e-9) || (a - b).abs() < 1e-13 => *a,
                        (Slope::By { .. }, _) => { wrong.push(format!("{} {:?}: forward {slope:?}, backward {back:?}", path.display(), results[result])); continue }
                        (Slope::Doubtful { .. }, _) => { *told.entry("doubtful").or_default() += 1; continue }
                        (Slope::None(_), _) => { *told.entry("none").or_default() += 1; continue }
                    };
                    let (Some(up), Some(down), Ok(now)) = (up[result].as_ref().ok().and_then(CalcValue::as_number), down[result].as_ref().ok().and_then(CalcValue::as_number), &plain[result]) else {
                        *told.entry("no whole trial").or_default() += 1;
                        continue;
                    };
                    let whole = (up - down) / ((value + by) - (value - by));
                    // What the last digits of the results allow.
                    let noise = 1e-13 * now.as_number().unwrap_or(0.0).abs() / by;
                    let far = |side: &[Result<CalcValue, calc_host::Obstacle>]| side[result].as_ref().ok().and_then(CalcValue::as_number);
                    let agrees_far = || far(&far_up).zip(far(&far_down)).is_some_and(|(up, down)| near(own, (up - down) / (2.0 * large), 1e-3));
                    if (own - whole).abs() > 1e-3 * whole.abs() + noise + 1e-9 && !agrees_far() {
                        wrong.push(format!("{} {:?} by {cell:?}: {slope:?}, whole trials {whole} (at {value}, {down} {now:?} {up})", path.display(), results[result]));
                    }
                    *told.entry(if own == 0.0 { "still" } else { "slopes" }).or_default() += 1;
                }
            }
        }).unwrap();
    }
    println!("{told:?}, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{}", wrong[..wrong.len().min(20)].join("\n"));
}
