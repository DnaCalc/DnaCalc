//! Excel's protection matrix as a test bank (dc-irelq): vbe2 ran 156 macro edits under 37 kinds of sheet protection
//! in Excel 16.0.20625 (docs/plan/windows-evidence/mvf1/protection-matrix.tsv, rules in mvf1-protection.md). Each
//! mapped edit runs here through the same object model a macro calls, on a fresh book set up as vbe2's: A1:C6 a list,
//! E1 a formula, every cell locked, or A1:C9 unlocked. An outcome is "ok" or the error number; a typed refusal is a
//! difference. The differences still open are listed in [`KNOWN`], each with its bead; the test fails on any other
//! difference, and on a listed one that no longer differs.
use super::*;

const MATRIX: &str =
    include_str!("../../../../docs/plan/windows-evidence/mvf1/protection-matrix.tsv");

/// Differences from Excel not fixed yet: (edit, column, bead). Each is a typed refusal: the object model does not have
/// the member yet (Worksheet.EnableSelection, EnableAutoFilter and EnableOutlining; Range.AddComment, NoteText,
/// ClearFormats, FillDown, FormulaHidden, Validation, SpecialCells other than the last cell; Worksheet.Hyperlinks
/// and Tab), so the edit or the fixture it needs is refused under every protection.
const KNOWN: &[(&str, &str, &str)] = &[
    ("*", "EnableAutoFilter, cells locked", "dc-oxh8w"),
    ("*", "EnableOutlining, cells locked", "dc-oxh8w"),
    ("*", "EnableSelection none, cells locked", "dc-oxh8w"),
    ("AddComment", "*", "dc-oxh8w"),
    ("ClearComments@comment", "*", "dc-oxh8w"),
    ("ClearFormats", "*", "dc-oxh8w"),
    ("ClearHyperlinks@link", "*", "dc-oxh8w"),
    ("ClearNotes@comment", "*", "dc-oxh8w"),
    ("FillDown A2:A4", "*", "dc-oxh8w"),
    ("FormulaHidden", "*", "dc-oxh8w"),
    ("Hyperlinks.Add", "*", "dc-oxh8w"),
    ("Hyperlinks.Delete@link", "*", "dc-oxh8w"),
    ("NoteText", "*", "dc-oxh8w"),
    ("SpecialCells(xlCellTypeConstants)", "*", "dc-oxh8w"),
    ("SpecialCells(xlCellTypeVisible)", "*", "dc-oxh8w"),
    ("Tab.Color", "*", "dc-oxh8w"),
    ("Validation.Add", "*", "dc-oxh8w"),
    ("Validation.Delete@validation", "*", "dc-oxh8w"),
];

struct Bank {
    model: Rc<WorkbookAutomation>,
    sheet: ObjectRef,
}

impl Bank {
    fn new() -> Self {
        let (host, model, sheet) = blank_report();
        fill(
            &host,
            (1, 1),
            &[
                &["Name", "Qty", "Price"],
                &["d", "4", "40"],
                &["b", "2", "20"],
                &["e", "5", "50"],
                &["a", "1", "10"],
                &["c", "3", "30"],
            ],
        );
        fill(&host, (1, 5), &[&["=SUM(B2:B6)"]]);
        Self { model, sheet }
    }
    fn range(&self, address: &str) -> ObjectRef {
        range(&self.model, address)
    }
    fn get(&self, target: &ObjectRef, name: &str, args: Vec<AutoValue>) -> Reply {
        invoke_kind(&self.model, target, name, InvokeKind::Get, args)
    }
    fn child(&self, target: &ObjectRef, name: &str) -> Result<ObjectRef, AutoError> {
        self.get(target, name, vec![]).map(obj)
    }
    fn put(&self, target: &ObjectRef, name: &str, value: AutoValue) -> Reply {
        invoke_kind(&self.model, target, name, InvokeKind::Put, vec![value])
    }
    fn call(&self, target: &ObjectRef, name: &str, args: Vec<AutoValue>) -> Reply {
        invoke_kind(&self.model, target, name, InvokeKind::Method, args)
    }
    fn put_at(&self, address: &str, name: &str, value: AutoValue) -> Reply {
        self.put(&self.range(address), name, value)
    }
    fn put_in(&self, address: &str, child: &str, name: &str, value: AutoValue) -> Reply {
        self.put(&self.child(&self.range(address), child)?, name, value)
    }
    fn call_at(&self, address: &str, name: &str, args: Vec<AutoValue>) -> Reply {
        self.call(&self.range(address), name, args)
    }
    fn rows(&self, address: &str) -> ObjectRef {
        self.range(&format!("{address}:{address}"))
    }
    fn columns(&self, address: &str) -> ObjectRef {
        self.range(&format!("{address}:{address}"))
    }
    fn args(count: usize, given: &[(usize, AutoValue)]) -> Vec<AutoValue> {
        let mut args = vec![AutoValue::Missing; count];
        for (at, value) in given {
            args[*at] = value.clone();
        }
        args
    }
}

/// A column of the matrix: how the sheet is protected, and whether A1:C9 is unlocked. `Some(Err)` when the object model
/// refuses a step of the protection itself.
fn protect(bank: &Bank, column: &str) -> Option<Reply> {
    let (kind, cells) = column.split_once(", cells ")?;
    if cells == "unlocked" {
        bank.put_at("A1:C9", "Locked", AutoValue::Bool(false))
            .unwrap();
    }
    let password = (0, AutoValue::text("pw"));
    let t = AutoValue::Bool(true);
    let f = AutoValue::Bool(false);
    let allow = |at: usize| vec![password.clone(), (at, t.clone())];
    let given: Vec<(usize, AutoValue)> = match kind {
        "none" => return Some(Ok(AutoValue::Empty)),
        "default" | "EnableSelection none" => vec![password.clone()],
        "unprotected again" => vec![password.clone()],
        "uio" | "EnableAutoFilter" | "EnableOutlining" => vec![password.clone(), (4, t.clone())],
        "all" => {
            let mut given = vec![password.clone()];
            given.extend((5..16).map(|at| (at, t.clone())));
            given
        }
        "no objects" => vec![password.clone(), (1, f.clone())],
        "no contents" => vec![password.clone(), (2, f.clone())],
        "no scenarios" => vec![password.clone(), (3, f.clone())],
        "FormattingCells" => allow(5),
        "FormattingColumns" => allow(6),
        "FormattingRows" => allow(7),
        "InsertingColumns" => allow(8),
        "InsertingRows" => allow(9),
        "InsertingHyperlinks" => allow(10),
        "DeletingColumns" => allow(11),
        "DeletingRows" => allow(12),
        "Sorting" => allow(13),
        "Filtering" => allow(14),
        "UsingPivotTables" => allow(15),
        _ => return None,
    };
    bank.call(&bank.sheet, "Protect", Bank::args(16, &given))
        .unwrap();
    Some(match kind {
        "unprotected again" => bank.call(&bank.sheet, "Unprotect", vec![AutoValue::text("pw")]),
        "EnableSelection none" => bank.put(&bank.sheet, "EnableSelection", AutoValue::I4(-4142)),
        "EnableAutoFilter" => bank.put(&bank.sheet, "EnableAutoFilter", AutoValue::Bool(true)),
        "EnableOutlining" => bank.put(&bank.sheet, "EnableOutlining", AutoValue::Bool(true)),
        _ => Ok(AutoValue::Empty),
    })
}

/// What a fixture named after `@` in the edit sets up before the sheet is protected.
fn fixture(bank: &Bank, name: &str) -> Reply {
    match name {
        "comment" => bank.call_at("A2", "AddComment", vec![AutoValue::text("note")]),
        "link" => {
            let links = bank.child(&bank.sheet, "Hyperlinks")?;
            bank.call(
                &links,
                "Add",
                vec![
                    AutoValue::Object(bank.range("A2")),
                    AutoValue::text("https://example.com/"),
                ],
            )
        }
        "validation" => {
            let validation = bank.child(&bank.range("A2"), "Validation")?;
            bank.call(
                &validation,
                "Add",
                vec![
                    AutoValue::I4(1),
                    AutoValue::Missing,
                    AutoValue::I4(1),
                    AutoValue::text("0"),
                ],
            )
        }
        "merge" => bank.call_at("A8:B9", "Merge", vec![]),
        "hiddenrow" => bank.put(&bank.rows("8"), "Hidden", AutoValue::Bool(true)),
        other => panic!("no fixture {other}"),
    }
}

/// The mapped edits: the matrix row name (before `@`) and the macro statement it ran.
fn edit(bank: &Bank, name: &str) -> Option<Reply> {
    let v = |n: f64| AutoValue::R8(n);
    let s = AutoValue::text;
    let sheet = &bank.sheet;
    let mapped = Cell::new(true);
    let reply = (|| -> Reply {
        match name {
            "Value" => bank.put_at("A2", "Value", v(5.0)),
            "Value same" => bank.put_at("A2", "Value", s("d")),
            "Value2 array A2:C3" => bank.put_at("A2:C3", "Value2", v(7.0)),
            "Value A2:E2 (E2 locked)" => bank.put_at("A2:E2", "Value", v(9.0)),
            "Formula" => bank.put_at("A2", "Formula", s("=1+1")),
            "FormulaR1C1" => bank.put_at("A2", "FormulaR1C1", s("=R1C2")),
            "Formula2" => bank.put_at("A2", "Formula2", s("=1+2")),
            "ClearContents" => bank.call_at("A2", "ClearContents", vec![]),
            "Clear" => bank.call_at("A2", "Clear", vec![]),
            "ClearFormats" => bank.call_at("A2", "ClearFormats", vec![]),
            "ClearComments" => bank.call_at("A2", "ClearComments", vec![]),
            "ClearNotes" => bank.call_at("A2", "ClearNotes", vec![]),
            "ClearHyperlinks" => bank.call_at("A2", "ClearHyperlinks", vec![]),
            "Cells.ClearContents (whole sheet)" => {
                bank.call(&bank.child(sheet, "Cells")?, "ClearContents", vec![])
            }
            "FillDown A2:A4" => bank.call_at("A2:A4", "FillDown", vec![]),
            "Insert cells A2 down" => bank.call_at("A2", "Insert", vec![AutoValue::I4(-4121)]),
            "Insert row 3" => bank.call(&bank.rows("3"), "Insert", vec![]),
            "Insert column B" => bank.call(&bank.columns("B"), "Insert", vec![]),
            "Delete cells A2 up" => bank.call_at("A2", "Delete", vec![AutoValue::I4(-4162)]),
            "Delete row 3" => bank.call(&bank.rows("3"), "Delete", vec![]),
            "Delete column B" => bank.call(&bank.columns("B"), "Delete", vec![]),
            "Interior.Color" => bank.put_in("A2", "Interior", "Color", AutoValue::I4(65535)),
            "Font.Bold" => bank.put_in("A2", "Font", "Bold", AutoValue::Bool(true)),
            "NumberFormat" => bank.put_at("A2", "NumberFormat", s("0.00")),
            "HorizontalAlignment" => bank.put_at("A2", "HorizontalAlignment", AutoValue::I4(-4108)),
            "WrapText" => bank.put_at("A2", "WrapText", AutoValue::Bool(true)),
            "Borders.LineStyle" => bank.put_in("A2", "Borders", "LineStyle", AutoValue::I4(1)),
            "Style" => bank.put_at("A2", "Style", s("Normal")),
            "Locked = False" => bank.put_at("A2", "Locked", AutoValue::Bool(false)),
            "Locked = True" => bank.put_at("A2", "Locked", AutoValue::Bool(true)),
            "FormulaHidden" => bank.put_at("A2", "FormulaHidden", AutoValue::Bool(true)),
            "Merge A8:B9" => bank.call_at("A8:B9", "Merge", vec![]),
            "UnMerge" => bank.call_at("A8:B9", "UnMerge", vec![]),
            "RowHeight" => bank.put(&bank.rows("3"), "RowHeight", v(30.0)),
            "ColumnWidth" => bank.put(&bank.columns("B"), "ColumnWidth", v(20.0)),
            "Rows.AutoFit" | "Columns.AutoFit" => {
                let target = if name == "Rows.AutoFit" {
                    bank.rows("3")
                } else {
                    bank.columns("B")
                };
                // Only protection is scored here. The page measures real samples in serve.
                calc_host::automation::with_autofit_measurement(
                    &|_, axis, _, _| match axis {
                        calc_host::Axis::Rows => Ok(vec![(3, 15.0_f64.to_bits())]),
                        calc_host::Axis::Columns => Ok(vec![(2, 8.0_f64.to_bits())]),
                    },
                    || bank.call(&target, "AutoFit", vec![]),
                )
            }
            "Rows.Hidden = True" => bank.put(&bank.rows("3"), "Hidden", AutoValue::Bool(true)),
            "Rows.Hidden = False" => bank.put(&bank.rows("8"), "Hidden", AutoValue::Bool(false)),
            "Columns.Hidden = True" => {
                bank.put(&bank.columns("B"), "Hidden", AutoValue::Bool(true))
            }
            "Validation.Add" => {
                let validation = bank.child(&bank.range("A2"), "Validation")?;
                bank.call(
                    &validation,
                    "Add",
                    vec![
                        AutoValue::I4(1),
                        AutoValue::Missing,
                        AutoValue::I4(1),
                        s("0"),
                    ],
                )
            }
            "Validation.Delete" => bank.call(
                &bank.child(&bank.range("A2"), "Validation")?,
                "Delete",
                vec![],
            ),
            "Tab.Color" => bank.put(&bank.child(sheet, "Tab")?, "Color", AutoValue::I4(255)),
            "AddComment" => bank.call_at("A2", "AddComment", vec![s("new")]),
            "NoteText" => bank.call_at("A2", "NoteText", vec![s("new")]),
            "Hyperlinks.Add" => {
                let links = bank.child(sheet, "Hyperlinks")?;
                bank.call(
                    &links,
                    "Add",
                    vec![
                        AutoValue::Object(bank.range("A2")),
                        s("https://example.com/"),
                    ],
                )
            }
            "Hyperlinks.Delete" => bank.call(
                &bank.child(&bank.range("A2"), "Hyperlinks")?,
                "Delete",
                vec![],
            ),
            "Range.Sort A2:C6" => bank.call_at(
                "A2:C6",
                "Sort",
                Bank::args(
                    8,
                    &[
                        (0, AutoValue::Object(bank.range("A2"))),
                        (7, AutoValue::I4(2)),
                    ],
                ),
            ),
            "Range.Sort A2:E6 (E locked)" => bank.call_at(
                "A2:E6",
                "Sort",
                Bank::args(
                    8,
                    &[
                        (0, AutoValue::Object(bank.range("A2"))),
                        (7, AutoValue::I4(2)),
                    ],
                ),
            ),
            "Name" => bank.put(sheet, "Name", s("Renamed")),
            "Formula read of E1" => bank.get(&bank.range("E1"), "Formula", vec![]),
            "Find in A2:A6" => bank.call_at("A2:A6", "Find", vec![s("b")]),
            "SpecialCells(xlCellTypeConstants)" => bank.call(
                &bank.child(sheet, "Cells")?,
                "SpecialCells",
                vec![AutoValue::I4(2)],
            ),
            "SpecialCells(xlCellTypeLastCell)" => bank.call(
                &bank.child(sheet, "Cells")?,
                "SpecialCells",
                vec![AutoValue::I4(11)],
            ),
            "SpecialCells(xlCellTypeVisible)" => bank.call(
                &bank.child(sheet, "Cells")?,
                "SpecialCells",
                vec![AutoValue::I4(12)],
            ),
            "Select A2" => bank.call_at("A2", "Select", vec![]),
            "Range.Calculate" => bank.call_at("A2:C6", "Calculate", vec![]),
            "Worksheet.Calculate" => bank.call(sheet, "Calculate", vec![]),
            _ => {
                mapped.set(false);
                Ok(AutoValue::Empty)
            }
        }
    })();
    mapped.get().then_some(reply)
}

/// The outcome as the matrix writes it ("ok" or "error N"), and what our error said.
fn outcome(reply: &Reply) -> (String, String) {
    match reply {
        Ok(_) => ("ok".to_owned(), String::new()),
        Err(AutoError::Excel {
            number,
            description,
        }) => (format!("error {number}"), description.clone()),
        Err(other) => (format!("refused {other:?}"), String::new()),
    }
}

/// The rows of the matrix that `lines` holds: the differences not in [`KNOWN`], which of its entries covered one, and
/// the number of cases.
fn compare_rows(header: &[&str], lines: &[&str]) -> (Vec<String>, Vec<bool>, usize) {
    let mut differences = Vec::new();
    let mut used = vec![false; KNOWN.len()];
    let mut checked = 0;
    for line in lines {
        let cells: Vec<&str> = line.split('\t').collect();
        let (name, setup) = cells[0]
            .split_once('@')
            .map_or((cells[0], None), |(name, setup)| (name, Some(setup)));
        if edit(&Bank::new(), name).is_none() {
            continue;
        }
        for (at, column) in header.iter().enumerate().skip(1) {
            let Some(excel) = cells.get(at).filter(|text| !text.is_empty()) else {
                continue;
            };
            if !column.contains(", cells ") {
                continue;
            }
            let bank = Bank::new();
            let (ours, said) =
                match setup.map_or(Ok(AutoValue::Empty), |setup| fixture(&bank, setup)) {
                    Err(refused) => (format!("fixture refused {refused:?}"), String::new()),
                    Ok(_) => match protect(&bank, column)
                        .unwrap_or_else(|| panic!("column {column}"))
                    {
                        Ok(_) => outcome(&edit(&bank, name).unwrap()),
                        Err(refused) => (format!("protection refused {refused:?}"), String::new()),
                    },
                };
            let excel = excel.split(',').next().unwrap();
            // The last column holds Excel's text under the default protection; an error there must say it too.
            let text = cells
                .last()
                .filter(|_| *column == "default, cells locked" && excel.starts_with("error"));
            let ours = match text {
                Some(text) if !text.is_empty() && ours.starts_with("error") && said != *text => {
                    format!("{ours} (text)")
                }
                _ => ours,
            };
            checked += 1;
            let known = KNOWN.iter().position(|(edit, known_column, _)| {
                (*edit == "*" || *edit == cells[0])
                    && (*known_column == "*" || known_column == column)
            });
            let wildcard = known.is_some_and(|at| KNOWN[at].0 == "*" || KNOWN[at].1 == "*");
            let differs = ours != excel;
            if let Some(at) = known {
                used[at] |= differs;
            }
            if differs != known.is_some() && !(wildcard && !differs) {
                differences.push(format!(
                    "{}\t{column}\texcel {excel}\tours {ours} {said}{}",
                    cells[0],
                    if known.is_some() {
                        "\t(listed as known)"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
    (differences, used, checked)
}

/// Every mapped edit under every column matches Excel, apart from the differences listed in [`KNOWN`] (`*` stands for
/// every edit or every column; such an entry must still cover at least one difference). Every case has a book of its
/// own, so the rows run on a few threads (on one in a browser).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_irelq_protection_matrix_bank() {
    let mut lines = MATRIX.lines();
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let lines: Vec<&str> = lines.collect();
    let parts: Vec<_> = if cfg!(target_arch = "wasm32") {
        vec![compare_rows(&header, &lines)]
    } else {
        let header = &header;
        std::thread::scope(|scope| {
            let running: Vec<_> = lines
                .chunks(lines.len().div_ceil(6))
                .map(|rows| scope.spawn(move || compare_rows(header, rows)))
                .collect();
            running.into_iter().map(|part| part.join().expect("the rows are compared")).collect()
        })
    };
    let mut differences = Vec::new();
    let mut used = vec![false; KNOWN.len()];
    let mut checked = 0;
    for (found, covered, cases) in parts {
        differences.extend(found);
        used.iter_mut().zip(covered).for_each(|(used, covered)| *used |= covered);
        checked += cases;
    }
    for (at, entry) in KNOWN.iter().enumerate() {
        if !used[at] {
            differences.push(format!("{entry:?}: listed as known, matches Excel now"));
        }
    }
    assert!(checked > 0);
    assert!(
        differences.is_empty(),
        "{} of {checked} cases differ from KNOWN:\n{}",
        differences.len(),
        differences.join("\n")
    );
}
