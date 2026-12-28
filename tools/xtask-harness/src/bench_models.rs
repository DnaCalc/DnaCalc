//! `cargo xtask bench --models --save <dir> [--models-only <a,b,..>] [--sizes <s,m,l>]`: workbooks of the kinds people
//! build, each with a `<case>.drive.json` that says how a program drives it. `tools/model-drive` runs them in DNA Calc
//! and in Excel (its README has the format and the routes).
//!
//! The growth ladders beside this file ask how time grows with one repeated formula. These ask what a person's or a
//! program's own workbook costs, so each has inputs, work of several kinds between, and results that are read. No value
//! is stated here: the formulas carry none, Excel's answers are the measure, and the two runs are compared bit by bit.
//!
//! | model | what it is | what a repetition does |
//! |---|---|---|
//! | loan | some 40 financial formulas on one sheet | changes rate and term, reads the results |
//! | cashflow | monthly projections of several products, and a summary with NPV and IRR | changes growth, reads the summary |
//! | ledger | constants by the thousand under 60 conditional sums | changes one amount, reads the report |
//! | ledger-load | the same workbook | writes 1,000 rows at once under manual calculation, calculates, reads |
//! | orders | order lines that look up product, price and discount | changes one price, reads the totals |
//! | options | option prices row by row, independent of each other | changes the volatility, reads the totals |
//! | simulation | paths from written shocks, and their statistics | writes all shocks, calculates, reads |
//! | text | names and codes taken apart and put together | changes a prefix, reads the end |
//! | report | dynamic arrays: filter, sort, unique, sums of a spill | changes the threshold, reads the report |
//! | matrix | products, an inverse and a regression | changes one element, reads the result |
//! | sparse | a large workbook of small independent parts | changes an input that three formulas read |
//! | chain | a balance carried from row to row | changes the opening balance, reads the closing one |
//! | volatile | a dashboard over OFFSET, INDIRECT and NOW beside a still part | changes one number, reads it |
//! | circular | interest on the average balance, with iteration on | changes the rate, reads the result |
//! | cells | next to no formulas | writes and reads 200 cells one by one |
//! | entry | the ledger's rows | enters a formula anew, reads it |
//! | manual | the sparse workbook under manual calculation, with one input changed | enters 25 formulas one by one, as a macro does, calculates, reads them |
//! | udf | order lines priced by a macro's functions, one of cells and one of a range | changes a rate, reads the totals |
//! | macro | a macro that runs scenarios over a cashflow: writes, calculates, reads, keeps | runs the macro |
//! | events | a workbook whose macros watch every change and calculation | changes one line, reads what they noted |
//! | watch | a class that watches the application's events, as an add-in does, over many lines | changes one line, reads what it noted |
//! | table | order lines in a table, with structured references in its rows and in a report | changes one quantity, reads the report |
//! | whatif | a loan's schedule under two what-if tables | changes the fee, reads both tables |
//! | xll | an XLL's functions: numbers, a range, a reference, a call back into the program, some on every thread | changes a rate, reads the totals |

use super::growth::{Content, Generated, Sheet, Table, a1};
use calc_doc::{SourceModule, SourceModuleKind, document_project};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: cargo xtask bench --models --save <dir> [--models-only <a,b,..>] [--sizes <s,m,l>]";

/// A sheet while it is filled, in any order.
#[derive(Default)]
struct Filling(BTreeMap<(u32, u32), Content>);

impl Filling {
    fn number(&mut self, row: u32, column: u32, number: f64) {
        self.0.insert((row, column), Content::Number(number));
    }
    fn text(&mut self, row: u32, column: u32, text: impl Into<String>) {
        self.0.insert((row, column), Content::Text(text.into()));
    }
    fn formula(&mut self, row: u32, column: u32, text: impl AsRef<str>) {
        self.0.insert((row, column), Content::Uncalculated(escaped(text.as_ref())));
    }
    fn dynamic(&mut self, row: u32, column: u32, text: impl AsRef<str>) {
        self.0.insert((row, column), Content::Dynamic(escaped(text.as_ref())));
    }
    fn sheet(self, name: impl Into<String>) -> Sheet {
        Sheet { name: name.into(), cells: self.0.into_iter().map(|((row, column), content)| (row, column, content)).collect(), table: None }
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

struct Model {
    sheets: Vec<Sheet>,
    iterate: bool,
    macros: Vec<SourceModule<'static>>,
    drive: Value,
}

impl Model {
    fn generated(self) -> (Generated, Value) {
        let codes: Vec<String> = (1..=self.sheets.len()).map(|sheet| format!("Sheet{sheet}")).collect();
        let macros = (!self.macros.is_empty()).then(|| document_project(&codes, &self.macros).expect("our own macros"));
        (Generated { sheets: self.sheets, edit: (0, 1, 1), iterate: self.iterate, macros }, self.drive)
    }
}

/// A number between 0 and 1 that is the same in every run, for data that must not be regular.
fn scattered(seed: u32, row: u32) -> f64 {
    let mut mixed = (u64::from(seed) << 32 | u64::from(row)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ (mixed >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (mixed >> 44) as f64 / f64::from(1 << 20)
}

fn whole(sheets: &[Sheet]) -> Vec<String> {
    let mut ranges = Vec::new();
    for sheet in sheets {
        let last = sheet.cells.iter().fold((1, 1), |(row, column), cell| (row.max(cell.0), column.max(cell.1)));
        // Room for what spills below and beside what was written.
        let spills = sheet.cells.iter().any(|cell| matches!(cell.2, Content::Dynamic(_)));
        let last = if spills { (last.0 + 1100, last.1 + 12) } else { last };
        let mut top = 1;
        while top <= last.0 {
            let bottom = last.0.min(top + 9_999);
            ranges.push(format!("{}!{}:{}", sheet.name, a1(top, 1), a1(bottom, last.1)));
            top = bottom + 1;
        }
    }
    ranges
}

fn loan() -> Model {
    let mut s = Filling::default();
    for (row, (label, value)) in
        [("Amount", 250_000.0), ("Rate", 0.0925), ("Years", 20.0), ("Fee", 1_250.0), ("Residual", 10_000.0), ("Inflation", 0.045)].into_iter().enumerate()
    {
        s.text(row as u32 + 1, 1, label);
        s.number(row as u32 + 1, 2, value);
    }
    let results = [
        "B2/12", "B3*12", "PMT(B8,B9,-B1,B5)", "PMT(B8,B9,-B1,B5,1)", "B10*B9", "B12-B1+B5", "EFFECT(B2,12)", "RATE(B9,B10,-(B1-B4),B5)*12", "PV(B8,B9/2,-B10,-B5)",
        "FV(B8,60,B10,-B1)", "NPER(B8,B10*1.1,-B1,B5)", "CUMIPMT(B8,INT(B9),B1,1,12,0)", "CUMPRINC(B8,INT(B9),B1,1,12,0)", "IPMT(B8,13,B9,-B1,B5)", "PPMT(B8,13,B9,-B1,B5)",
        "NPV(B6,B10,B10,B10,B10,B10,B10)", "B10/(1+B6)^B3", "ROUND(B10,2)", "IF(B10>2500,\"high\",\"low\")", "SLN(B1,B5,B3)", "SYD(B1,B5,B3,3)", "DB(B1,B5,B3,3)",
        "DDB(B1,B5,B3,3)", "ISPMT(B8,12,B9,B1)", "LN(1+B8)*12", "EXP(B32)-1",
    ];
    for (at, text) in results.iter().enumerate() {
        s.formula(at as u32 + 8, 2, text);
    }
    for row in 1..=12 {
        s.number(row, 4, f64::from(row));
        s.formula(row, 5, format!("IPMT($B$8,D{row},$B$9,-$B$1,$B$5)"));
        s.formula(row, 6, format!("$B$10-E{row}"));
    }
    s.formula(13, 5, "SUM(E1:E12)");
    s.formula(13, 6, "SUM(F1:F12)");
    Model {
        sheets: vec![s.sheet("Loan")],
        iterate: false, macros: Vec::new(),
        drive: json!({"repeat": 2000, "each": [["ramp", "Loan!B2", 0.05, 0.000125, 400], ["ramp", "Loan!B3", 5, 1, 26], ["read", "Loan!B8:B33"]]}),
    }
}

fn cashflow(products: u32, months: u32) -> Model {
    let mut inputs = Filling::default();
    for (row, (label, value)) in
        [("Growth", 0.01), ("Cost share", 0.62), ("Tax", 0.27), ("Discount", 0.11), ("Overhead", 900.0), ("Price index", 0.004)].into_iter().enumerate()
    {
        inputs.text(row as u32 + 1, 1, label);
        inputs.number(row as u32 + 1, 2, value);
    }
    let mut sheets = Vec::new();
    let last = a1(1, months + 1).trim_end_matches('1').to_owned();
    for product in 1..=products {
        let mut s = Filling::default();
        for (row, label) in ["Month", "Units", "Price", "Revenue", "Direct cost", "Gross", "Overhead", "Before tax", "Loss carried", "Tax", "Net", "Total", "Factor", "Present value"]
            .into_iter()
            .enumerate()
        {
            s.text(row as u32 + 1, 1, label);
        }
        for month in 1..=months {
            let column = month + 1;
            let c = a1(1, column).trim_end_matches('1').to_owned();
            let p = a1(1, column - 1).trim_end_matches('1').to_owned();
            s.number(1, column, f64::from(month));
            if month == 1 {
                s.number(2, column, (scattered(product, 1) * 400.0).round() + 50.0);
                s.number(3, column, (scattered(product, 2) * 4000.0).round() / 100.0 + 10.0);
                s.formula(9, column, "MIN(0,B8)");
                s.formula(12, column, "B11");
            } else {
                s.formula(2, column, format!("{p}2*(1+Inputs!$B$1)"));
                s.formula(3, column, format!("{p}3*(1+Inputs!$B$6)"));
                s.formula(9, column, format!("MIN(0,{p}9+{c}8)"));
                s.formula(12, column, format!("{p}12+{c}11"));
            }
            s.formula(4, column, format!("{c}2*{c}3"));
            s.formula(5, column, format!("{c}4*Inputs!$B$2"));
            s.formula(6, column, format!("{c}4-{c}5"));
            s.formula(7, column, format!("IF({c}4>0,Inputs!$B$5*(1+Inputs!$B$6)^{c}1,0)"));
            s.formula(8, column, format!("{c}6-{c}7"));
            s.formula(10, column, format!("IF({c}9<0,0,ROUND({c}8*Inputs!$B$3,2))"));
            s.formula(11, column, format!("{c}8-{c}10"));
            s.formula(13, column, format!("1/(1+Inputs!$B$4)^({c}1/12)"));
            s.formula(14, column, format!("{c}11*{c}13"));
        }
        sheets.push(s.sheet(format!("P{product}")));
    }
    let mut summary = Filling::default();
    summary.number(1, 1, 0.0);
    for product in 1..=products {
        let row = product + 1;
        summary.text(row, 1, format!("P{product}"));
        summary.formula(row, 2, format!("SUM('P{product}'!B4:{last}4)"));
        summary.formula(row, 3, format!("SUM('P{product}'!B11:{last}11)"));
        summary.formula(row, 4, format!("SUM('P{product}'!B14:{last}14)"));
        summary.formula(row, 5, format!("NPV(Inputs!$B$4/12,'P{product}'!B11:{last}11)"));
        summary.formula(row, 6, format!("IFERROR(C{row}/B{row},0)"));
    }
    let end = products + 1;
    for (column, c) in ["B", "C", "D", "E"].into_iter().enumerate() {
        summary.formula(products + 2, column as u32 + 2, format!("SUM({c}2:{c}{end})"));
    }
    summary.formula(products + 2, 6, format!("MAX(F2:F{end})"));
    summary.formula(products + 3, 2, format!("INDEX(A2:A{end},MATCH(MAX(D2:D{end}),D2:D{end},0))"));
    let read = format!("Summary!B{}:F{}", products + 2, products + 3);
    let mut all = vec![inputs.sheet("Inputs")];
    all.append(&mut sheets);
    all.push(summary.sheet("Summary"));
    let repeat = (300_000 / (products * months)).clamp(20, 500);
    Model { sheets: all, iterate: false, macros: Vec::new(), drive: json!({"repeat": repeat, "each": [["ramp", "Inputs!B1", 0.002, 0.00025, 60], ["read", read]]}) }
}

fn ledger(rows: u32, load: bool) -> Model {
    let mut data = Filling::default();
    for row in 1..=rows {
        data.number(row, 1, f64::from(45_000 + row * 700 / rows.max(700)));
        data.text(row, 2, format!("A-{:04}", (scattered(1, row) * 300.0) as u32));
        data.text(row, 3, ["North", "South", "East", "West"][(scattered(2, row) * 4.0) as usize]);
        data.number(row, 4, (scattered(3, row) * 100.0).round());
        data.number(row, 5, (scattered(4, row) * 100_000.0).round() / 100.0);
    }
    let mut report = Filling::default();
    for at in 1..=15u32 {
        report.text(at, 1, format!("A-{:04}", at * 17));
        report.text(at, 2, ["North", "South", "East", "West"][at as usize % 4]);
        report.formula(at, 3, format!("SUMIFS(Data!$E$1:$E${rows},Data!$B$1:$B${rows},A{at})"));
        report.formula(at, 4, format!("SUMIFS(Data!$E$1:$E${rows},Data!$C$1:$C${rows},B{at},Data!$D$1:$D${rows},\">=\"&{})", at * 5));
        report.formula(at, 5, format!("COUNTIFS(Data!$C$1:$C${rows},B{at},Data!$A$1:$A${rows},\"<\"&{})", 45_000 + at * 40));
        report.formula(at, 6, format!("IFERROR(AVERAGEIFS(Data!$E$1:$E${rows},Data!$B$1:$B${rows},A{at},Data!$C$1:$C${rows},B{at}),0)"));
    }
    report.formula(16, 3, format!("SUM(Data!$E$1:$E${rows})"));
    report.formula(16, 4, format!("SUMPRODUCT(Data!$D$1:$D${rows},Data!$E$1:$E${rows})"));
    report.formula(16, 5, format!("MAX(Data!$E$1:$E${rows})"));
    report.formula(16, 6, "SUM(C1:F15)");
    let repeat = (2_000_000 / rows).clamp(20, 300);
    let drive = if load {
        let block = format!("Data!D1:E{}", rows.min(1000));
        json!({"repeat": repeat, "setup": [["manual", true]], "each": [["block", block, 7], ["calculate"], ["read", "Report!C1:F16"]]})
    } else {
        json!({"repeat": repeat, "each": [["ramp", format!("Data!E{}", rows / 2), 10, 0.25, 500], ["read", "Report!C1:F16"]]})
    };
    Model { sheets: vec![data.sheet("Data"), report.sheet("Report")], iterate: false, macros: Vec::new(), drive }
}

fn orders(rows: u32) -> Model {
    const PRODUCTS: u32 = 500;
    let mut products = Filling::default();
    for row in 1..=PRODUCTS {
        products.text(row, 1, format!("SKU-{:05}", row * 37));
        products.number(row, 2, (scattered(5, row) * 50_000.0).round() / 100.0 + 1.0);
        products.text(row, 3, ["A", "B", "C"][row as usize % 3]);
    }
    for (row, (quantity, discount)) in [(0.0, 0.0), (10.0, 0.02), (50.0, 0.05), (100.0, 0.08), (500.0, 0.125)].into_iter().enumerate() {
        products.number(row as u32 + 1, 5, quantity);
        products.number(row as u32 + 1, 6, discount);
    }
    let mut lines = Filling::default();
    for row in 1..=rows {
        lines.text(row, 1, format!("SKU-{:05}", ((scattered(6, row) * f64::from(PRODUCTS)) as u32 + 1) * 37));
        lines.number(row, 2, (scattered(7, row) * 600.0).round());
        lines.formula(row, 3, format!("VLOOKUP(A{row},Products!$A$1:$C${PRODUCTS},2,FALSE)"));
        lines.formula(row, 4, format!("INDEX(Products!$C$1:$C${PRODUCTS},MATCH(A{row},Products!$A$1:$A${PRODUCTS},0))"));
        lines.formula(row, 5, format!("LOOKUP(B{row},Products!$E$1:$E$5,Products!$F$1:$F$5)"));
        lines.formula(row, 6, format!("ROUND(B{row}*C{row}*(1-E{row}),2)"));
        lines.formula(row, 7, format!("IF(D{row}=\"A\",F{row}*0.15,IF(D{row}=\"B\",F{row}*0.1,0))"));
    }
    let mut totals = Filling::default();
    for (row, group) in ["A", "B", "C"].into_iter().enumerate() {
        let row = row as u32 + 1;
        totals.text(row, 1, group);
        totals.formula(row, 2, format!("SUMIF(Lines!$D$1:$D${rows},A{row},Lines!$F$1:$F${rows})"));
        totals.formula(row, 3, format!("COUNTIF(Lines!$D$1:$D${rows},A{row})"));
    }
    totals.formula(4, 2, format!("SUM(Lines!F1:F{rows})"));
    totals.formula(4, 3, format!("SUM(Lines!G1:G{rows})"));
    let repeat = (1_000_000 / rows).clamp(20, 300);
    Model {
        sheets: vec![products.sheet("Products"), lines.sheet("Lines"), totals.sheet("Totals")],
        iterate: false, macros: Vec::new(),
        drive: json!({"repeat": repeat, "each": [["ramp", "Products!B7", 20, 0.25, 200], ["read", "Totals!B1:C4"]]}),
    }
}

fn options(rows: u32) -> Model {
    let mut s = Filling::default();
    s.text(1, 1, "Volatility");
    s.number(1, 2, 0.25);
    s.text(2, 1, "Rate");
    s.number(2, 2, 0.045);
    for at in 1..=rows {
        let row = at + 4;
        s.number(row, 1, 80.0 + (scattered(8, at) * 4000.0).round() / 100.0);
        s.number(row, 2, 80.0 + (scattered(9, at) * 40.0).round());
        s.number(row, 3, (scattered(10, at) * 24.0).ceil().max(1.0) / 12.0);
        s.formula(row, 4, format!("(LN(A{row}/B{row})+($B$2+$B$1^2/2)*C{row})/($B$1*SQRT(C{row}))"));
        s.formula(row, 5, format!("D{row}-$B$1*SQRT(C{row})"));
        s.formula(row, 6, format!("A{row}*NORM.S.DIST(D{row},TRUE)-B{row}*EXP(-$B$2*C{row})*NORM.S.DIST(E{row},TRUE)"));
        s.formula(row, 7, format!("F{row}-A{row}+B{row}*EXP(-$B$2*C{row})"));
        s.formula(row, 8, format!("A{row}*NORM.S.DIST(D{row},FALSE)*SQRT(C{row})"));
    }
    let last = rows + 4;
    for (column, c) in ["F", "G", "H"].into_iter().enumerate() {
        s.formula(3, column as u32 + 6, format!("SUM({c}5:{c}{last})"));
    }
    let repeat = (500_000 / rows).clamp(20, 500);
    let mut sheet = s.sheet("Options");
    for (_, _, content) in &mut sheet.cells {
        if let Content::Uncalculated(text) = content {
            *text = text.replace("NORM.S.DIST", "_xlfn.NORM.S.DIST");
        }
    }
    Model { sheets: vec![sheet], iterate: false, macros: Vec::new(), drive: json!({"repeat": repeat, "each": [["ramp", "Options!B1", 0.1, 0.0025, 150], ["read", "Options!F3:H3"]]}) }
}

fn simulation(rows: u32) -> Model {
    let mut s = Filling::default();
    s.number(1, 6, 100.0);
    s.number(2, 6, 0.07);
    s.number(3, 6, 0.2);
    for row in 1..=rows {
        s.number(row, 1, (scattered(11, row) * 4000.0).round());
        s.formula(row, 2, format!("_xlfn.NORM.S.INV((A{row}+0.5)/4097)"));
        s.formula(row, 3, format!("$F$1*EXP(($F$2-$F$3^2/2)+$F$3*B{row})"));
        s.formula(row, 4, format!("MAX(0,C{row}-105)"));
    }
    let results = [
        format!("AVERAGE(C1:C{rows})"),
        format!("_xlfn.STDEV.S(C1:C{rows})"),
        format!("_xlfn.PERCENTILE.INC(C1:C{rows},0.05)"),
        format!("SMALL(C1:C{rows},{})", rows / 100 + 1),
        format!("COUNTIF(C1:C{rows},\">\"&F1)/COUNT(C1:C{rows})"),
        format!("EXP(-F2)*AVERAGE(D1:D{rows})"),
        format!("MEDIAN(C1:C{rows})"),
        format!("SKEW(C1:C{rows})"),
    ];
    for (row, text) in results.iter().enumerate() {
        s.formula(row as u32 + 1, 8, text);
    }
    let repeat = (500_000 / rows).clamp(20, 200);
    Model {
        sheets: vec![s.sheet("Paths")],
        iterate: false, macros: Vec::new(),
        drive: json!({"repeat": repeat, "setup": [["manual", true]], "each": [["block", format!("Paths!A1:A{rows}"), 11], ["calculate"], ["read", "Paths!H1:H8"]]}),
    }
}

fn text(rows: u32) -> Model {
    let mut s = Filling::default();
    s.text(1, 8, "Ref 1");
    for row in 1..=rows {
        let person = (scattered(12, row) * 900.0) as u32;
        s.text(row, 1, format!("van der Berg {person}, Anna-{}", person % 17));
        s.formula(row, 2, format!("TRIM(LEFT(A{row},FIND(\",\",A{row})-1))"));
        s.formula(row, 3, format!("MID(A{row},FIND(\",\",A{row})+2,50)"));
        s.formula(row, 4, format!("$H$1&\"/\"&UPPER(C{row})&\" \"&PROPER(B{row})"));
        s.formula(row, 5, format!("SUBSTITUTE(D{row},\" \",\"_\")&\"-\"&TEXT(LEN(D{row}),\"000\")"));
        s.formula(row, 6, format!("IF(ISNUMBER(SEARCH(\"anna-1\",D{row})),VALUE(RIGHT(E{row},3)),0)"));
    }
    s.formula(2, 8, format!("SUM(F1:F{rows})"));
    s.formula(3, 8, format!("E{rows}"));
    s.formula(4, 8, format!("COUNTIF(B1:B{rows},\"*berg 1*\")"));
    let repeat = (500_000 / rows).clamp(20, 300);
    Model { sheets: vec![s.sheet("Names")], iterate: false, macros: Vec::new(), drive: json!({"repeat": repeat, "each": [["label", "Names!H1", "Ref ", 120], ["read", "Names!H2:H4"]]}) }
}

fn report(rows: u32) -> Model {
    let mut data = Filling::default();
    for row in 1..=rows {
        data.text(row, 1, format!("Client {:03}", (scattered(13, row) * 200.0) as u32));
        data.number(row, 2, (scattered(14, row) * 100_000.0).round() / 100.0);
        data.number(row, 3, f64::from(45_000 + (scattered(15, row) * 365.0) as u32));
    }
    let mut s = Filling::default();
    s.number(1, 1, 990.0);
    s.dynamic(3, 1, format!("_xlfn._xlws.SORT(_xlfn.UNIQUE(Data!A1:A{rows}))"));
    s.dynamic(3, 2, format!("SUMIFS(Data!B1:B{rows},Data!A1:A{rows},_xlfn.ANCHORARRAY(A3))"));
    s.dynamic(3, 4, format!("_xlfn._xlws.SORT(_xlfn._xlws.FILTER(Data!A1:C{rows},Data!B1:B{rows}>=A1,\"none\"),2,-1)"));
    s.formula(1, 2, "ROWS(_xlfn.ANCHORARRAY(D3))");
    s.formula(1, 3, "SUM(_xlfn.ANCHORARRAY(B3))");
    s.dynamic(1, 4, format!("_xlfn.LET(_xlpm.x,_xlfn._xlws.FILTER(Data!B1:B{rows},Data!B1:B{rows}>=A1,0),SUM(_xlpm.x)/COUNT(_xlpm.x))"));
    s.formula(1, 5, "_xlfn.XLOOKUP(MAX(_xlfn.ANCHORARRAY(B3)),_xlfn.ANCHORARRAY(B3),_xlfn.ANCHORARRAY(A3))");
    let repeat = (400_000 / rows).clamp(20, 200);
    Model {
        sheets: vec![data.sheet("Data"), s.sheet("Report")],
        iterate: false, macros: Vec::new(),
        drive: json!({"repeat": repeat, "each": [["ramp", "Report!A1", 900, 0.5, 190], ["read", "Report!B1:E1"], ["read", "Report!A3:F20"]]}),
    }
}

fn matrix(size: u32) -> Model {
    let mut s = Filling::default();
    for row in 1..=size {
        for column in 1..=size {
            let diagonal = if row == column { f64::from(size) } else { 0.0 };
            s.number(row, column, (scattered(16, row * 1000 + column) * 64.0).round() / 16.0 + diagonal);
        }
        s.number(row, size + 2, (scattered(17, row) * 256.0).round() / 4.0);
    }
    let block = format!("Data!A1:{}", a1(size, size));
    let side = format!("Data!{}:{}", a1(1, size + 2), a1(size, size + 2));
    let mut r = Filling::default();
    r.formula(1, 1, format!("MDETERM({block})"));
    r.formula(1, 2, format!("SUMPRODUCT(MMULT({block},{side})*{side})"));
    r.formula(1, 3, format!("SUMSQ(MMULT(MINVERSE({block}),{side}))"));
    r.formula(1, 4, format!("INDEX(LINEST({side},Data!A1:{},TRUE,TRUE),3,1)", a1(size, 2)));
    r.dynamic(3, 1, format!("MMULT(MINVERSE({block}),{side})"));
    r.dynamic(3, 3, format!("MMULT({block},TRANSPOSE({block}))"));
    let repeat = (400_000 / (size * size)).clamp(20, 300);
    Model { sheets: vec![s.sheet("Data"), r.sheet("Result")], iterate: false, macros: Vec::new(), drive: json!({"repeat": repeat, "each": [["ramp", "Data!B2", 20, 0.125, 100], ["read", "Result!A1:D1"], ["read", "Result!A3:A12"]]}) }
}

fn sparse(rows: u32) -> Model {
    let mut s = Filling::default();
    for row in 1..=rows {
        s.number(row, 1, (scattered(18, row) * 1000.0).round());
        s.number(row, 2, (scattered(19, row) * 100.0).round() / 100.0);
        s.formula(row, 3, format!("A{row}*B{row}"));
        s.formula(row, 4, format!("ROUND(C{row}*1.15,2)"));
        s.formula(row, 5, format!("IF(D{row}>500,D{row}-500,0)"));
    }
    Model {
        sheets: vec![s.sheet("Rows")],
        iterate: false, macros: Vec::new(),
        drive: json!({"repeat": 300, "each": [["ramp", format!("Rows!A{}", rows / 2), 100, 1, 900], ["read", format!("Rows!C{0}:E{0}", rows / 2)]]}),
    }
}

/// Under manual calculation Excel calculates each formula as it is entered, and nothing else.
fn manual(rows: u32) -> Model {
    let mut model = sparse(rows);
    let mut each = vec![json!(["ramp", format!("Rows!A{}", rows / 3), 100, 1, 900])];
    for row in 1..=25u32 {
        each.push(json!(["enter", format!("Rows!H{row}"), format!("=E{row}+A{row}*{{i}}+SUM(C{row}:D{})", row + 5), 50]));
    }
    each.extend([json!(["calculate"]), json!(["read", "Rows!H1:H25"])]);
    model.drive = json!({"repeat": 40, "setup": [["manual", true]], "each": each});
    model
}

fn chain(rows: u32) -> Model {
    let mut s = Filling::default();
    s.number(1, 3, 1000.0);
    for row in 2..=rows + 1 {
        s.number(row, 1, (scattered(20, row) * 200.0).round());
        s.number(row, 2, (scattered(21, row) * 200.0).round());
        s.formula(row, 3, format!("MAX(0,C{}+A{row}-B{row})", row - 1));
    }
    let repeat = (1_000_000 / rows).clamp(20, 500);
    Model { sheets: vec![s.sheet("Balance")], iterate: false, macros: Vec::new(), drive: json!({"repeat": repeat, "each": [["ramp", "Balance!C1", 1000000, 250, 100], ["read", format!("Balance!C{}", rows + 1)]]}) }
}

fn volatile(rows: u32) -> Model {
    let mut s = Filling::default();
    for row in 1..=rows {
        s.number(row, 1, (scattered(22, row) * 1000.0).round() / 8.0);
        s.formula(row, 2, format!("A{row}*2+1"));
    }
    let mut d = Filling::default();
    d.number(1, 1, 3.0);
    for row in 1..=50u32 {
        d.formula(row, 2, format!("SUM(OFFSET(Data!$A$1,{row}+$A$1,0,12,1))"));
        d.formula(row, 3, format!("INDIRECT(\"Data!B\"&{row}+$A$1)"));
        d.formula(row, 4, format!("B{row}/12-C{row}"));
    }
    d.formula(51, 4, "SUM(D1:D50)");
    d.formula(52, 4, "IF(NOW()>40000,1,0)");
    Model { sheets: vec![s.sheet("Data"), d.sheet("Dashboard")], iterate: false, macros: Vec::new(), drive: json!({"repeat": 300, "each": [["ramp", "Dashboard!A1", 1, 1, 40], ["read", "Dashboard!D45:D52"]]}) }
}

fn circular(years: u32) -> Model {
    let mut s = Filling::default();
    s.number(1, 1, 0.08);
    s.number(2, 2, 5000.0);
    for column in 3..years + 3 {
        let (c, p) = (a1(1, column).trim_end_matches('1').to_owned(), a1(1, column - 1).trim_end_matches('1').to_owned());
        s.number(3, column, 1200.0);
        // With a stored 0, as Excel writes: from a cell without a value the loop would be #VALUE! for ever.
        for (row, text) in [(4, format!("AVERAGE({p}2,{c}2)*$A$1")), (2, format!("{p}2+{c}4-{c}3"))] {
            s.0.insert((row, column), Content::Formula(text, 0.0));
        }
    }
    let last = a1(2, years + 2);
    Model { sheets: vec![s.sheet("Debt")], iterate: true, macros: Vec::new(), drive: json!({"repeat": 200, "each": [["ramp", "Debt!A1", 0.05, 0.0005, 80], ["read", format!("Debt!C2:{last}")]]}) }
}

fn cells() -> Model {
    let mut s = Filling::default();
    for row in 1..=200 {
        s.number(row, 1, 1.0);
    }
    s.formula(1, 3, "SUM(A1:A200)");
    Model { sheets: vec![s.sheet("Cells")], iterate: false, macros: Vec::new(), drive: json!({"repeat": 20, "each": [["cells", "Cells!A1:A200", 5], ["read-cells", "Cells!A1:A200"], ["read", "Cells!C1"]]}) }
}

fn entry() -> Model {
    let mut model = ledger(1000, false);
    model.drive = json!({"repeat": 500, "each": [["enter", "Report!H1", "=SUM(Data!E1:E{i})*{i}+LEN(Report!A1)", 400], ["read", "Report!H1"]]});
    model
}

fn module(name: &'static str, kind: SourceModuleKind, source: &'static str) -> SourceModule<'static> {
    SourceModule { name, kind, source }
}

fn udf(rows: u32) -> Model {
    let mut s = Filling::default();
    s.number(1, 7, 0.02);
    for row in 1..=rows {
        s.number(row, 1, (scattered(23, row) * 100_000.0).round() / 100.0);
        s.number(row, 2, 1.0 + (scattered(24, row) * 12.0).floor());
        s.formula(row, 3, format!("Fee(A{row},B{row},$G$1)"));
        if row % 10 == 0 {
            s.formula(row, 4, format!("Weighted(C{}:C{row},B{}:B{row})", row - 9, row - 9));
        }
    }
    s.formula(2, 7, format!("SUM(C1:C{rows})"));
    s.formula(3, 7, format!("SUM(D1:D{rows})"));
    let repeat = (40_000 / rows).clamp(5, 200);
    Model {
        sheets: vec![s.sheet("Orders")],
        iterate: false,
        macros: vec![module("Pricing", SourceModuleKind::Standard, "\
Public Function Fee(amount As Double, months As Double, rate As Double) As Double
    Dim month As Long, held As Double
    held = amount
    For month = 1 To CLng(months)
        held = held * (1 + rate)
        If held > 2 * amount Then Exit For
    Next month
    Fee = held - amount
End Function

Public Function Weighted(values As Range, weights As Range) As Double
    Dim v As Variant, w As Variant, row As Long, total As Double, weight As Double
    v = values.Value
    w = weights.Value
    For row = 1 To UBound(v, 1)
        total = total + v(row, 1) * w(row, 1)
        weight = weight + w(row, 1)
    Next row
    Weighted = total / weight
End Function
")],
        drive: json!({"repeat": repeat, "each": [["ramp", "Orders!G1", 0.02, 0.0005, 100], ["read", "Orders!G2:G3"]]}),
    }
}

fn scenarios(products: u32) -> Model {
    let mut model = cashflow(products, 120);
    model.macros = vec![module("Scenarios", SourceModuleKind::Standard, SCENARIOS)];
    let mut kept = Filling::default();
    kept.text(1, 1, "Growth");
    kept.text(1, 2, "Value");
    model.sheets.push(kept.sheet("Kept"));
    model.drive = json!({"repeat": 5, "each": [["run", "RunScenarios"], ["read", "Kept!A2:B51"]]});
    model
}

fn events(rows: u32) -> Model {
    let mut s = Filling::default();
    for row in 1..=rows {
        s.number(row, 1, 1.0 + (scattered(25, row) * 50.0).floor());
        s.number(row, 2, (scattered(26, row) * 10_000.0).round() / 100.0);
        s.formula(row, 3, format!("A{row}*B{row}"));
    }
    let mut n = Filling::default();
    n.formula(1, 1, format!("SUM(Lines!C1:C{rows})"));
    n.number(2, 1, 0.0);
    n.number(3, 1, 0.0);
    n.number(4, 1, 0.0);
    Model {
        sheets: vec![s.sheet("Lines"), n.sheet("Notes")],
        iterate: false,
        macros: vec![
            module("Sheet1", SourceModuleKind::Worksheet, "\
Private Sub Worksheet_Change(ByVal Target As Range)
    If Target.Column <> 1 Then Exit Sub
    Application.EnableEvents = False
    Worksheets(\"Notes\").Range(\"A2\").Value = Worksheets(\"Notes\").Range(\"A2\").Value + 1
    Worksheets(\"Notes\").Range(\"A4\").Value = Target.Row * 1000 + Target.Value
    Application.EnableEvents = True
End Sub
"),
            module("Counts", SourceModuleKind::Standard, "Public Calculated As Long\n"),
            module("ThisWorkbook", SourceModuleKind::Workbook, "\
Private Sub Workbook_SheetCalculate(ByVal Sh As Object)
    Counts.Calculated = Counts.Calculated + 1
End Sub

Private Sub Workbook_SheetChange(ByVal Sh As Object, ByVal Target As Range)
    If Sh.Name <> \"Lines\" Then Exit Sub
    Application.EnableEvents = False
    Worksheets(\"Notes\").Range(\"A3\").Value = Counts.Calculated
    Application.EnableEvents = True
End Sub
"),
        ],
        drive: json!({"repeat": 200, "each": [["ramp", "Lines!A5", 1, 1, 90], ["read", "Notes!A1:A4"]]}),
    }
}

fn watch(rows: u32) -> Model {
    let mut model = events(rows);
    model.macros = vec![
        module("Watching", SourceModuleKind::Standard, "\
Private Watcher As Watch

Public Sub StartWatching()
    Set Watcher = New Watch
    Set Watcher.App = Application
End Sub
"),
        module("Watch", SourceModuleKind::Class, "\
Public WithEvents App As Application
Private Calculated As Long, Changed As Double

Private Sub App_SheetCalculate(ByVal Sh As Object)
    Calculated = Calculated + 1
End Sub

Private Sub App_SheetChange(ByVal Sh As Object, ByVal Target As Range)
    If Sh.Name <> \"Lines\" Then Exit Sub
    Changed = Changed + 1
    App.EnableEvents = False
    With Sh.Parent.Worksheets(\"Notes\")
        .Range(\"A2\").Value = Changed
        .Range(\"A3\").Value = Calculated
        .Range(\"A4\").Value = Target.Row * 1000 + Target.Value
    End With
    App.EnableEvents = True
End Sub
"),
    ];
    model.drive["setup"] = json!([["run", "StartWatching"]]);
    model
}

fn table(rows: u32) -> Model {
    const PRODUCTS: u32 = 12;
    let (mut s, mut r) = (Filling::default(), Filling::default());
    let headers = &["Product", "Quantity", "Price", "Discount", "Amount", "Share"];
    for (column, header) in (1..).zip(headers) {
        s.text(1, column, *header);
    }
    for row in 2..=rows + 1 {
        s.text(row, 1, format!("Product {}", 1 + (scattered(29, row) * f64::from(PRODUCTS)) as u32));
        s.number(row, 2, 1.0 + (scattered(30, row) * 50.0).floor());
        s.number(row, 3, (scattered(31, row) * 10_000.0).round() / 100.0);
        s.number(row, 4, (scattered(32, row) * 20.0).floor() / 100.0);
        s.formula(row, 5, "Lines[[#This Row],[Quantity]]*Lines[[#This Row],[Price]]*(1-Lines[[#This Row],[Discount]])");
        s.formula(row, 6, "Lines[[#This Row],[Amount]]/Report!$B$1");
    }
    r.formula(1, 2, "SUM(Lines[Amount])");
    r.formula(2, 2, "SUBTOTAL(101,Lines[Price])");
    r.formula(3, 2, "INDEX(Lines[Product],MATCH(MAX(Lines[Amount]),Lines[Amount],0))");
    r.formula(4, 2, "ROWS(Lines[#Data])+COLUMNS(Lines[[#Headers],[Quantity]:[Amount]])");
    for product in 1..=PRODUCTS {
        let row = product + 5;
        r.text(row, 1, format!("Product {product}"));
        r.formula(row, 2, format!("SUMIFS(Lines[Amount],Lines[Product],A{row})"));
        r.formula(row, 3, format!("SUMIFS(Lines[Share],Lines[Product],A{row},Lines[Quantity],\">10\")"));
        r.formula(row, 4, format!("COUNTIFS(Lines[Product],A{row})"));
    }
    let mut lines = s.sheet("Lines");
    lines.table = Some(Table { name: "Lines", headers, last: rows + 1 });
    let repeat = (400_000 / rows).clamp(10, 200);
    Model {
        sheets: vec![lines, r.sheet("Report")],
        iterate: false,
        macros: Vec::new(),
        drive: json!({"repeat": repeat, "each": [["ramp", "Lines!B5", 1, 1, 90], ["read", format!("Report!B1:D{}", PRODUCTS + 5)]]}),
    }
}

fn whatif(rows: u32) -> Model {
    const MONTHS: u32 = 120;
    let mut s = Filling::default();
    for (row, (name, value)) in (1..).zip([("Amount", 250_000.0), ("Rate", 0.06), ("Fee", 12.5)]) {
        s.text(row, 1, name);
        s.number(row, 2, value);
    }
    s.formula(4, 2, format!("-PMT(B2/12,{MONTHS},B1)"));
    for month in 1..=MONTHS {
        let row = month + 5;
        let before = if month == 1 { "$B$1".to_owned() } else { format!("C{}", row - 1) };
        s.number(row, 1, f64::from(month));
        s.formula(row, 2, format!("{before}*$B$2/12"));
        s.formula(row, 3, format!("{before}+B{row}+$B$3-$B$4"));
    }
    s.formula(5, 2, format!("SUM(B6:B{})", MONTHS + 5));
    // Rates down and amounts across; beside it, rates down with two results.
    let filled = |s: &mut Filling, top: u32, left: u32, right: u32, attributes: &str| {
        for row in top..top + rows {
            for column in left..=right {
                let first = (row, column) == (top, left);
                let attributes = format!("ref=\"{}:{}\" {attributes}", a1(top, left), a1(top + rows - 1, right));
                s.0.insert((row, column), if first { Content::Table(attributes, 0.0) } else { Content::Member(0.0) });
            }
        }
    };
    s.formula(1, 5, "B5");
    for column in 6..=10 {
        s.number(1, column, 100_000.0 * f64::from(column - 5));
    }
    s.formula(1, 13, "B5+B3");
    s.formula(1, 14, format!("ROUND(C{},2)", MONTHS + 5));
    for row in 2..=rows + 1 {
        s.number(row, 5, 0.01 + f64::from(row) / 1_024.0);
        s.number(row, 12, 0.02 + f64::from(row) / 1_024.0);
    }
    filled(&mut s, 2, 6, 10, "dt2D=\"1\" dtr=\"1\" r1=\"B1\" r2=\"B2\"");
    filled(&mut s, 2, 13, 14, "r1=\"B2\"");
    let read = format!("Loan!F2:N{}", rows + 1);
    Model {
        sheets: vec![s.sheet("Loan")],
        iterate: false,
        macros: Vec::new(),
        drive: json!({"repeat": (600 / rows).clamp(10, 100), "each": [["ramp", "Loan!B3", 12.5, 0.25, 60], ["read", read]]}),
    }
}

/// The functions are those of crates/calc-xll-fixture.
fn xll(rows: u32) -> Model {
    let mut s = Filling::default();
    s.number(1, 8, 0.02);
    for row in 1..=rows {
        s.number(row, 1, (scattered(27, row) * 100_000.0).round() / 100.0);
        s.number(row, 2, (scattered(28, row) * 1_000.0).round() / 8.0);
        s.formula(row, 3, format!("_xll.MyAdd(A{row}*$H$1,B{row})"));
        s.formula(row, 4, format!("_xll.MyThreadSafe(C{row})"));
        if row % 10 == 0 {
            s.formula(row, 5, format!("_xll.MyFpSum(C{}:D{row})", row - 9));
            s.formula(row, 6, format!("_xll.MyCallbacks(C{row},D{row})"));
            s.formula(row, 7, format!("_xll.MyReference(C{row})"));
        }
    }
    for (row, column) in (2..).zip(["C", "D", "E", "F", "G"]) {
        s.formula(row, 8, format!("SUM({column}1:{column}{rows})"));
    }
    let repeat = (40_000 / rows).clamp(5, 200);
    Model {
        sheets: vec![s.sheet("Calls")],
        iterate: false,
        macros: Vec::new(),
        drive: json!({"repeat": repeat, "addins": ["fixture.xll"], "each": [["ramp", "Calls!H1", 0.02, 0.0005, 100], ["read", "Calls!H2:H6"]]}),
    }
}

const SCENARIOS: &str = "\
Public Sub RunScenarios()
    Dim inputs As Worksheet, summary As Worksheet, kept As Worksheet
    Dim last As Long, scenario As Long, best As Double, values(1 To 50, 1 To 2) As Variant
    Set inputs = Worksheets(\"Inputs\")
    Set summary = Worksheets(\"Summary\")
    Set kept = Worksheets(\"Kept\")
    last = summary.Cells(summary.Rows.Count, 1).End(xlUp).Row + 1
    Application.ScreenUpdating = False
    For scenario = 1 To 50
        inputs.Range(\"B1\").Value = 0.002 + scenario * 0.00025
        If inputs.Range(\"B2\").Value > 0.6 Then inputs.Range(\"B2\").Value = 0.55 Else inputs.Range(\"B2\").Value = 0.62
        values(scenario, 1) = inputs.Range(\"B1\").Value
        values(scenario, 2) = summary.Cells(last, 4).Value
        If values(scenario, 2) > best Then best = values(scenario, 2)
    Next scenario
    kept.Range(\"A2\").Resize(50, 2).Value = values
    kept.Range(\"D1\").Value = best
    Application.ScreenUpdating = True
End Sub
";

type Make = fn(u32) -> Model;

/// Each model with its sizes: small, middle and large. A size of 0 is left out.
const MODELS: [(&str, Make, [u32; 3]); 24] = [
    ("loan", |_| loan(), [1, 0, 0]),
    ("cashflow", |n| cashflow(n, 120), [1, 8, 60]),
    ("ledger", |n| ledger(n, false), [1_000, 20_000, 200_000]),
    ("ledger-load", |n| ledger(n, true), [1_000, 20_000, 200_000]),
    ("orders", orders, [200, 5_000, 50_000]),
    ("options", options, [100, 5_000, 50_000]),
    ("simulation", simulation, [1_000, 10_000, 100_000]),
    ("text", text, [200, 5_000, 50_000]),
    ("report", report, [200, 5_000, 50_000]),
    ("matrix", matrix, [6, 30, 100]),
    ("sparse", sparse, [1_000, 20_000, 250_000]),
    ("chain", chain, [1_000, 20_000, 250_000]),
    ("volatile", volatile, [200, 20_000, 200_000]),
    ("circular", circular, [10, 0, 0]),
    ("cells", |_| cells(), [1, 0, 0]),
    ("entry", |_| entry(), [1, 0, 0]),
    ("manual", manual, [1_000, 20_000, 200_000]),
    ("udf", udf, [200, 5_000, 50_000]),
    ("macro", scenarios, [1, 8, 0]),
    ("events", events, [200, 20_000, 0]),
    ("watch", watch, [200, 20_000, 0]),
    ("table", table, [200, 5_000, 50_000]),
    ("whatif", whatif, [5, 40, 0]),
    ("xll", xll, [200, 5_000, 50_000]),
];
const SIZES: [&str; 3] = ["s", "m", "l"];

pub fn main(args: &[String]) -> Result<(), String> {
    let (mut save, mut only, mut sizes) = (None, None, SIZES.map(str::to_owned).to_vec());
    let mut args = args.iter();
    let list = |text: &String| text.split(',').map(str::to_owned).collect::<Vec<_>>();
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--save", Some(dir)) => save = Some(PathBuf::from(dir)),
            ("--models-only", Some(names)) => only = Some(list(names)),
            ("--sizes", Some(names)) => sizes = list(names),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let save = save.ok_or(USAGE)?;
    let known = |name: &String| MODELS.iter().any(|(model, ..)| model == name);
    if only.iter().flatten().any(|name| !known(name)) || sizes.iter().any(|size| !SIZES.contains(&size.as_str())) {
        return Err(USAGE.to_owned());
    }
    std::fs::create_dir_all(&save).map_err(|why| format!("{}: {why}", save.display()))?;
    for (name, make, scales) in MODELS {
        if only.as_ref().is_some_and(|only| !only.iter().any(|one| one == name)) {
            continue;
        }
        for (size, scale) in SIZES.into_iter().zip(scales) {
            if scale > 0 && sizes.iter().any(|one| one == size) {
                write(&save, &format!("{name}-{size}"), make(scale))?;
            }
        }
    }
    Ok(())
}

fn write(dir: &Path, case: &str, model: Model) -> Result<(), String> {
    let whole = whole(&model.sheets);
    let (generated, mut drive) = model.generated();
    if generated.macros.is_some() {
        drive["macros"] = json!(true);
    }
    let workbook = format!("{case}.{}", if generated.macros.is_some() { "xlsm" } else { "xlsx" });
    let formulas = generated.formulas();
    let cells: usize = generated.sheets.iter().map(|sheet| sheet.cells.len()).sum();
    for (key, value) in [
        ("format", json!("dnacalc-drive/1")),
        ("case", json!(case)),
        ("workbook", json!(workbook)),
        ("formulas", json!(formulas)),
        ("constants", json!(cells - formulas)),
        ("whole", json!(whole)),
    ] {
        drive[key] = value;
    }
    let put = |name: String, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).map_err(|why| format!("{}: {why}", path.display()))
    };
    put(workbook, &generated.package())?;
    put(format!("{case}.drive.json"), format!("{drive:#}\n").as_bytes())?;
    println!("{case}\t{formulas} formulas\t{} constants", cells - formulas);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_host::{HostOptions, HostProgress, HostState, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, project, step};
    use calc_host::{Unobserved, WorkBudget};
    use std::sync::Arc;

    /// Every formula of every small model has a value that DNA Calc worked out, and none is an error: a model that
    /// Excel reads otherwise than we wrote it would time nothing.
    #[test]
    fn small_models_calculate_without_an_error() {
        for (name, make, scales) in MODELS {
            let (generated, drive) = make(scales[0]).generated();
            if generated.macros.is_some() || drive.get("addins").is_some() {
                // This program has no macros and no XLL: `model-drive` runs these.
                continue;
            }
            let mut host = HostState::open(Arc::new(MemorySource::new(generated.package())), &OpenPolicy::default(), HostOptions::default()).expect(name);
            host.set_clock(Some(46_000.5));
            while let HostProgress::Calculating { .. } | HostProgress::Published(_) = step(&mut host, WorkBudget::UNLIMITED, &mut Unobserved) {}
            let ids: Vec<_> = host.sheets().iter().map(|sheet| sheet.id()).collect();
            let mut cells = Vec::new();
            for (at, sheet) in generated.sheets.iter().enumerate() {
                for (row, column, content) in &sheet.cells {
                    if !matches!(content, Content::Number(_) | Content::Text(_)) {
                        cells.push(calc_host::value::CellKey::new(ids[at], *row, *column).unwrap());
                    }
                }
            }
            assert!(!cells.is_empty(), "{name}");
            for cell in project(&host, &ProjectionRequest { cells: cells.clone() }).expect(name).cells() {
                match cell.value() {
                    ProjectedValue::Calculated { value, .. } => assert!(value.as_error().is_none(), "{name}: {value:?}"),
                    other => panic!("{name}: {other:?}"),
                }
            }
        }
    }
}
