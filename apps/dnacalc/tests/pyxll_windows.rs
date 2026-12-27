//! PyXLL, a commercial add-in for Python, unmodified in the engine on Windows. It is not a part of this repository: the
//! test takes the one that is installed. `PYXLL_XLL` is its pyxll.xll, and `PYXLL_PYTHON` a pythonw.exe that suits it and
//! has the packages pyxll, numpy, pandas and pywin32. `DNACALC_EXE` names the engine for a test that was built on Linux.
#![cfg(windows)]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const SAMPLE: &str = r#"
import asyncio
import pandas
from pyxll import RTD, Formatter, XLCell, xl_app, xl_event, xl_func, xl_macro

changed = []

@xl_func("float a, float b: float")
def dna_area(a, b):
    return a * b

@xl_func("float[][] rows: float[][]", auto_resize=True)
def dna_turned(rows):
    return [list(row) for row in zip(*rows)]

@xl_func("dataframe<index=False> table: dataframe<index=False>", auto_resize=True)
def dna_totals(table):
    return table.groupby("who", as_index=False).sum()

@xl_func("str name: object")
def dna_kept(name):
    return {"name": name}

@xl_func("object kept: str")
def dna_name(kept):
    return kept["name"]

@xl_func("float x: float")
async def dna_later(x):
    await asyncio.sleep(0.2)
    return x * 2

@xl_func(": float", formatter=Formatter(bold=True))
def dna_bold():
    return 7

@xl_macro
def dna_look():
    sheet = xl_app().ActiveSheet
    sheet.Range("H6").Value = str(sheet.Range("AD8").Font.Bold)

class Answer(RTD):
    def connect(self):
        self.value = "live"
    def disconnect(self):
        pass

@xl_func(": rtd")
def dna_live():
    return Answer(value="waiting")

@xl_func("float x: float")
def dna_wrong(x):
    raise ValueError("no")

@xl_event.sheet_change
def dna_heard(sheet, cells):
    changed.append(cells.Address)

@xl_macro
def dna_fill():
    sheet = xl_app().ActiveSheet
    sheet.Range("H1:I2").Value = ((1, "a"), (2.5, True))
    sheet.Range("H3").Formula = "=SUM(H1:H2)"
    sheet.Range("H4").Value = str(sheet.Range("H3").Value)
    XLCell.from_range("K1").options(type="int[][]", auto_resize=True).value = [[1, 2], [3, 4]]
    sheet.Range("H5").Value = ",".join(changed[:3])
"#;

fn installed(name: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set")));
    assert!(path.is_file(), "{name}: no file {}", path.display());
    path
}

/// The engine with PyXLL and the sample in `folder`, in a process of its own: PyXLL starts one Python in each.
fn engine(folder: &Path, arguments: &[&str]) -> Value {
    let engine = std::env::var("DNACALC_EXE").unwrap_or_else(|_| env!("CARGO_BIN_EXE_dnacalc").into());
    let ran = std::process::Command::new(engine)
        .env("PYXLL_CONFIG_FILE", folder.join("pyxll.cfg"))
        .args(arguments)
        .args(["--json", "--macro-level", "unguarded", "--addin", installed("PYXLL_XLL").to_str().unwrap()])
        .output()
        .unwrap();
    serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
}

fn values(report: &Value) -> Vec<Value> {
    report["cells"].as_array().unwrap_or_else(|| panic!("{report}")).iter().map(|cell| cell["value"]["value"].clone()).collect()
}

#[test]
#[ignore = "needs PyXLL and a Python for it: PYXLL_XLL, PYXLL_PYTHON"]
fn pyxll_functions_and_macros_run_in_the_engine() {
    let folder = std::env::temp_dir().join(format!("dnacalc-pyxll-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("dna_sample.py"), SAMPLE).unwrap();
    let settings = format!(
        "[PYXLL]\nmodules = dna_sample\nquiet = 1\n[PYTHON]\nexecutable = {}\npythonpath = {at}\n[LOG]\npath = {at}\nfile = pyxll.log\n",
        installed("PYXLL_PYTHON").display(),
        at = folder.display(),
    );
    std::fs::write(folder.join("pyxll.cfg"), settings).unwrap();
    // Cargo starts a test in the folder of its package.
    let source = "../dna-calc-preview/tests/fixtures/diff.xlsx";

    let made = folder.join("made.xlsx");
    let made = made.to_str().unwrap();
    let report = engine(&folder, &[
        "set", source, "--wait", "10", "--out", made, "AD8", "=dna_bold()",
        "AA1", "who", "AB1", "what", "AA2", "ann", "AB2", "1", "AA3", "bo", "AB3", "2", "AA4", "ann", "AB4", "4",
        "AD1", "=dna_area(6,7)", "AD2", "=SUM(INDEX(dna_turned(AB2:AB4),1,0))", "AD3", "=INDEX(dna_totals(AA1:AB4),2,2)",
        "AD4", "=dna_name(dna_kept(\"Ann\"))", "AD5", "=dna_later(21)", "AD6", "=dna_live()", "AD7", "=ERROR.TYPE(dna_wrong(1))",
    ]);
    assert_eq!(json!(values(&report)[9..]), json!([42.0, 7.0, 5.0, "Ann", 42.0, "live", 3.0]), "{report}");

    // PyXLL formats a cell of its own after the calculation, and the file has that.
    let report = engine(&folder, &["run", made, "--macro", "dna_look", "H6"]);
    assert_eq!(json!(values(&report)), json!([true]), "{report}");

    // Excel's objects over COM, the C API's cells, and an event that the macro's own changes raise.
    let report = engine(&folder, &["run", source, "--macro", "dna_fill", "H3", "H4", "I2", "L2", "H5"]);
    assert_eq!(json!(values(&report)), json!([3.5, 3.5, true, 4.0, "$H$1:$I$2,$H$3,$H$4"]), "{report}");
    std::fs::remove_dir_all(&folder).unwrap();
}
