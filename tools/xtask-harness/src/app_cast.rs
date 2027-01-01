//! Workbook inputs shared by the Design Book scenes. Generation writes ordinary Excel data.

use calc_doc::model::value::{CellKey, ExcelText, GridArea, NameScope, SheetId};
use calc_doc::model::{
    ArrayFormula, ArrayKind, CachedValue, CellInput, CellText, FiniteNumber, FormulaForm,
    FormulaText, IterationSettings, ModelRoot, OpBatch, SheetEdit, SheetVisibility, Table,
    TableStyle, Validation, WorkbookOp,
};
use calc_skin::{AnchorId, Bound, DocId, InputPolicy, Page, PageNode, PageSchema};
use std::collections::BTreeMap;
use std::path::Path;
use std::num::{NonZeroU8, NonZeroU128};
use std::sync::Arc;

pub(super) fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let [flag, out] = args else {
        return Err("expected app cast classic-preview --out <directory>".into());
    };
    if flag != "--out" {
        return Err("expected app cast classic-preview --out <directory>".into());
    }
    let out = Path::new(out);
    std::fs::create_dir_all(out)?;
    for (name, generate) in FIXTURES {
        let (bytes, formulas) = generate()?;
        let extension = if name == "InheritedVba" { "xlsm" } else { "xlsx" };
        std::fs::write(out.join(format!("{name}.{extension}")), &bytes)?;
        println!("Cast {name}: {formulas} formulas, {} bytes", bytes.len());
    }
    Ok(())
}

pub(super) fn fixture(name: &str) -> Result<Vec<u8>, String> {
    let (_, generate) = FIXTURES.iter().find(|(key, _)| *key == name)
        .ok_or_else(|| format!("Unknown cast workbook {name}"))?;
    let (bytes, _) = generate().map_err(|error| error.to_string())?;
    Ok(bytes)
}

type BuildResult = Result<(Vec<u8>, usize), Box<dyn std::error::Error>>;

const FIXTURES: [(&str, fn() -> BuildResult); 22] = [
    ("Budget", budget),
    ("ClassicTable", classic_table),
    ("ClassicNotes", classic_notes),
    ("ClassicThreads", classic_threads),
    ("ClassicLinks", classic_links),
    ("ClassicCharts", || classic_charts(calc_doc::DisplayObjects::All)),
    ("ClassicChartsHidden", || classic_charts(calc_doc::DisplayObjects::Hidden)),
    ("ClassicChartOnly", classic_chart_only),
    ("ClassicSavedChartTab", classic_saved_chart_tab),
    ("ClassicPivot", classic_pivot),
    ("ClassicPivotColumns", classic_pivot_columns),
    ("Sales", sales),
    ("SalesNotebook", sales_notebook),
    ("SalesBlocked", sales_blocked),
    ("Loan", loan),
    ("MissingExtension", missing_extension),
    ("Stock", stock),
    ("StockTicked", stock_ticked),
    ("StockLinks", stock_links),
    ("Inherited", inherited),
    ("InheritedLinks", inherited_links),
    ("InheritedVba", inherited_vba),
];

struct Fixture {
    workbook: calc_doc::LoadedWorkbook,
    edits: Vec<WorkbookOp>,
    caches: BTreeMap<CellKey, CachedValue>,
    formulas: usize,
    active_sheet: Option<SheetId>,
}

impl Fixture {
    fn new(sheets: &[&str]) -> Result<Self, Box<dyn std::error::Error>> {
        Self::from_package(calc_doc::blank_package_for_sheets(sheets)?)
    }

    /// A workbook that carries a VBA project: its source modules are authored, never run.
    fn with_vba(
        sheets: &[&str],
        modules: &[calc_doc::SourceModule<'_>],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::from_package(calc_doc::source_vba_package_for_sheets(sheets, modules)?)
    }

    fn from_package(bytes: Vec<u8>) -> Result<Self, Box<dyn std::error::Error>> {
        let package = calc_doc::open(
            Arc::new(calc_doc::MemorySource::new(bytes)),
            &calc_doc::OpenPolicy::default(),
        )?;
        let workbook = calc_doc::load(&package, &mut Default::default())?;
        Ok(Self {
            workbook,
            edits: Vec::new(),
            caches: BTreeMap::new(),
            formulas: 0,
            active_sheet: None,
        })
    }

    fn model(&self) -> &Arc<ModelRoot> {
        self.workbook.model()
    }

    fn at(&self, sheet: usize, row: u32, col: u32) -> CellKey {
        CellKey::new(self.model().sheets()[sheet].id(), row, col)
            .expect("cast coordinates fit Excel")
    }

    fn input(&mut self, sheet: usize, row: u32, col: u32, input: CellInput) {
        self.edits.push(WorkbookOp::SetCell {
            at: self.at(sheet, row, col),
            input,
        });
    }

    fn text(&mut self, sheet: usize, row: u32, col: u32, text: impl AsRef<str>) {
        self.input(
            sheet,
            row,
            col,
            CellInput::Text(CellText::new(excel_text(text.as_ref())).unwrap()),
        );
    }

    fn number(&mut self, sheet: usize, row: u32, col: u32, number: f64) {
        self.input(
            sheet,
            row,
            col,
            CellInput::Number(FiniteNumber::new(number).unwrap()),
        );
    }

    fn formula(&mut self, sheet: usize, row: u32, col: u32, formula: impl AsRef<str>) {
        self.formulas += 1;
        self.input(
            sheet,
            row,
            col,
            CellInput::Formula(FormulaText::new(excel_text(formula.as_ref())).unwrap()),
        );
    }

    fn spill(&mut self, sheet: usize, row: u32, column: u32, formula: &str) {
        self.formulas += 1;
        self.edits.push(WorkbookOp::SetArray {
            array: ArrayFormula::new(
                GridArea::cell(self.at(sheet, row, column)),
                ArrayKind::Dynamic { collapsed: false },
            ),
            input: CellInput::Formula(
                FormulaText::with_form(excel_text(formula), FormulaForm::Dynamic).unwrap(),
            ),
        });
    }

    fn row(&mut self, sheet: usize, row: u32, columns: &[&str]) {
        for (i, label) in columns.iter().enumerate() {
            self.text(sheet, row, i as u32 + 1, label);
        }
    }

    fn finish(self) -> BuildResult {
        let model = self.workbook.model();
        let (sheets, cells): (Vec<_>, _) = self
            .edits
            .into_iter()
            .partition(|op| matches!(op, WorkbookOp::EditSheet(_)));
        let mut model = calc_doc::prepare_edit(
            model,
            &OpBatch {
                base: model.revision(),
                operations: cells,
            },
        )?
        .into_model();
        if !sheets.is_empty() {
            model = calc_doc::prepare_sheet_edit(
                &model,
                &OpBatch {
                    base: model.revision(),
                    operations: sheets,
                },
                &calc_engine::ReferenceRewriter,
                &mut || unreachable!("cast sheets are already issued"),
            )?
            .into_model();
        }
        let snapshot = self.workbook.snapshot_with_values(&model, self.caches);
        let policy = calc_doc::SavePolicy {
            views: self.active_sheet.map(|sheet| Arc::new(calc_doc::SaveViews {
                revision: model.revision().get(),
                active_sheet: Some(sheet),
                display_objects: None,
                sheets: BTreeMap::new(),
                protections: BTreeMap::new(), edit_ranges: Default::default(),
                // The cast states no workbook protection: what the file has stays.
                book_protection: None,
            })),
            ..Default::default()
        };
        let mut bytes = Vec::new();
        calc_doc::write(
            calc_doc::prepare_save(&snapshot, &policy)?,
            &mut bytes,
        )?;
        Ok((bytes, self.formulas))
    }

    fn finish_with(
        self,
        author: impl FnOnce(&mut calc_host::HostSession) -> Result<(), Box<dyn std::error::Error>>,
    ) -> BuildResult {
        let (bytes, formulas) = self.finish()?;
        let mut book = calc_host::HostSession::open(
            Arc::new(calc_host::MemorySource::new(bytes)),
            &calc_host::OpenPolicy::default(),
            calc_host::HostOptions::default(),
        )?;
        author(&mut book)?;
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes)?;
        Ok((bytes, formulas))
    }
}

fn excel_text(text: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(text.encode_utf16().collect())
}

/// A PivotTable with two fields on the columns, one item open, as Excel saved it (dc-b4k8c).
fn classic_pivot_columns() -> BuildResult {
    let saved = include_bytes!("../../../crates/calc-host/tests/fixtures/pivot/show-details/column-label-region.xlsx");
    Ok((saved.to_vec(), 0))
}

fn classic_pivot() -> BuildResult {
    use calc_host::{CellEdit, SkinIntent, WorkbookCommand};

    let mut w = Fixture::new(&["Src", "Out"])?;
    w.row(0, 1, &["Region", "Quarter", "Units", "Amount"]);
    for (index, (region, quarter, units, amount)) in [
        ("East", "Q1", 2.0, 12.0),
        ("West", "Q1", 3.0, 20.0),
        ("East", "Q2", 1.0, 8.0),
        ("West", "Q2", 4.0, 22.0),
    ]
    .into_iter()
    .enumerate()
    {
        let row = index as u32 + 2;
        w.text(0, row, 1, region);
        w.text(0, row, 2, quarter);
        w.number(0, row, 3, units);
        w.number(0, row, 4, amount);
    }
    w.finish_with(|book| {
        let sheet = book.host().sheets()[0].id();
        let source = GridArea::new(CellKey::new(sheet, 1, 1)?, CellKey::new(sheet, 5, 4)?)?;
        let outcome = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotCreateLayout {
            revision: book.host().revision().get(),
            source,
            destination: "Out!B2".into(),
            rows: vec![0],
            columns: vec![1],
            values: vec![(3, "sum".into())],
            pages: vec![],
        }));
        if !outcome.accepted() {
            return Err(format!("Could not create the Classic PivotTable: {outcome:?}").into());
        }
        let mut pivots = (**book.host().model().definitions().pivots()).clone();
        let cache = pivots
            .caches
            .caches
            .values_mut()
            .next()
            .ok_or("The new PivotTable cache is missing")?;
        Arc::make_mut(cache)
            .attributes
            .insert("refreshedDate".into(), "46245.5".into());
        let outcome = book.dispatch(SkinIntent::Edit {
            edits: vec![CellEdit::Pivots(Arc::new(pivots))],
        });
        if !outcome.accepted() {
            return Err(format!("Could not set the saved Classic PivotTable timestamp: {outcome:?}").into());
        }
        Ok(())
    })
}

fn classic_charts(display: calc_doc::DisplayObjects) -> BuildResult {
    use calc_host::{Points, SkinIntent, WorkbookCommand};

    let mut w = Fixture::new(&["Data"])?;
    w.row(0, 1, &["Batch", "Units"]);
    for (index, units) in [4.0, 9.0, 7.0].into_iter().enumerate() {
        let row = index as u32 + 2;
        w.number(0, row, 1, f64::from(row - 1));
        w.number(0, row, 2, units);
    }
    w.finish_with(|book| {
        if display == calc_doc::DisplayObjects::Hidden {
            book.set_display_objects(display);
        }
        let sheet = book.host().sheets()[0].id();
        let data = GridArea::new(CellKey::new(sheet, 1, 1)?, CellKey::new(sheet, 4, 2)?)?;
        for (index, kind) in ["column", "bar", "line", "area", "pie", "scatter"]
            .into_iter()
            .enumerate()
        {
            let outcome = book.dispatch(SkinIntent::Command(WorkbookCommand::ChartCreate {
                revision: book.host().revision().get(),
                area: data,
                kind: kind.into(),
                rows: false,
                headers: true,
                categories: true,
            }));
            if !outcome.accepted() {
                return Err(format!("Could not add the Classic {kind} chart: {outcome:?}").into());
            }
            let chart = book
                .host()
                .model()
                .definitions()
                .charts(sheet)
                .last()
                .ok_or("The new worksheet chart is missing")?;
            // Chart 1 spans the J8 freeze boundary even after the test scrolls the grid.
            let left = 285.0 + 300.0 * (index % 2) as f64;
            let top = 12.0 + 213.0 * (index / 2) as f64;
            let outcome = book.dispatch(SkinIntent::Command(WorkbookCommand::ChartFrame {
                sheet,
                revision: book.host().revision().get(),
                part: chart.part.clone(),
                name: Some(format!("Chart {}", index + 1)),
                place: Some([left, top, 260.0, 200.0].map(Points::new)),
            }));
            if !outcome.accepted() {
                return Err(format!("Could not place the Classic {kind} chart: {outcome:?}").into());
            }
        }
        Ok(())
    })
}

fn classic_chart_only() -> BuildResult {
    use calc_doc::model::{SheetEdit, SheetKind, SheetVisibility};

    let mut fixture = Fixture::from_package(include_bytes!(
        "../../../crates/calc-doc/tests/fixtures/preserved_sheets/chart-and-dialog-sheets.xlsx"
    ).to_vec())?;
    let hidden = fixture.model().sheets().iter()
        .filter(|sheet| sheet.kind() != SheetKind::Chart)
        .map(|sheet| WorkbookOp::EditSheet(SheetEdit::SetVisibility {
            sheet: sheet.id(),
            visibility: SheetVisibility::Hidden,
        }))
        .collect::<Vec<_>>();
    fixture.edits.extend(hidden);
    fixture.finish()
}

fn classic_saved_chart_tab() -> BuildResult {
    let mut fixture = Fixture::from_package(include_bytes!(
        "../../../crates/calc-doc/tests/fixtures/preserved_sheets/chart-and-dialog-sheets.xlsx"
    ).to_vec())?;
    fixture.active_sheet = Some(fixture.model().sheets()[1].id());
    fixture.finish()
}

fn classic_links() -> BuildResult {
    let mut workbook = Fixture::new(&["Source", "Details Sheet"])?;
    workbook.text(0, 2, 2, "Visit details");
    workbook.text(1, 4, 4, "Details reached");
    let at = workbook.at(0, 2, 2);
    workbook.edits.push(WorkbookOp::SetReviewLinks {
        sheet: at.sheet(),
        links: vec![calc_doc::model::ReviewLink {
            area: GridArea::cell(at),
            source: None,
            target: None,
            location: Some("'Details Sheet'!D4".into()),
            display: None,
            tooltip: Some("Go to details".into()),
        }],
    });
    workbook.finish()
}

fn classic_notes() -> BuildResult {
    use calc_host::{ReviewAction, SkinIntent, WorkbookCommand};

    let mut w = Fixture::new(&["Data"])?;
    w.text(0, 1, 1, "Quarter plan");
    w.text(0, 2, 2, "Totals");
    w.finish_with(|book| {
        let at = CellKey::new(book.host().sheets()[0].id(), 1, 1)?;
        let outcome = book.dispatch(SkinIntent::Command(WorkbookCommand::ReviewAction {
            at,
            revision: book.host().revision().get(),
            action: ReviewAction::Create {
                parent: None,
                threaded: false,
                author: "Analyst".into(),
                text: "Forecast approved".into(),
                timestamp: String::new(),
            },
        }));
        if !outcome.accepted() {
            return Err(format!("Could not add the Classic note: {outcome:?}").into());
        }
        Ok(())
    })
}

/// A thread with a reply in B2 and a note in D4, for the notes pages.
fn classic_threads() -> BuildResult {
    use calc_host::{ReviewAction, ReviewSource, SkinIntent, WorkbookCommand};

    let mut w = Fixture::new(&["Data"])?;
    w.text(0, 1, 1, "Quarter plan");
    w.number(0, 4, 4, 42.);
    w.finish_with(|book| {
        let sheet = book.host().sheets()[0].id();
        for (row, column, threaded, reply, author, text) in [
            (4, 4, false, false, "Analyst", "Forecast approved"),
            (2, 2, true, false, "Analyst", "Is this right?"),
            (2, 2, true, true, "Reviewer", "Yes."),
        ] {
            let parent = book.host().model().definitions().review_notes(sheet).iter()
                .position(|note| reply && note.source.as_ref().is_some_and(ReviewSource::threaded)).map(|index| index as u32);
            let outcome = book.dispatch(SkinIntent::Command(WorkbookCommand::ReviewAction {
                at: CellKey::new(sheet, row, column)?,
                revision: book.host().revision().get(),
                action: ReviewAction::Create {
                    parent,
                    threaded,
                    author: author.into(),
                    text: text.into(),
                    timestamp: if threaded { "2026-12-23T08:42:00Z".into() } else { String::new() },
                },
            }));
            if !outcome.accepted() {
                return Err(format!("Could not add the thread: {outcome:?}").into());
            }
        }
        Ok(())
    })
}

fn classic_table() -> BuildResult {
    let mut w = Fixture::new(&["Src"])?;
    let headers = ["Region", "Product", "Amount", "Units"];
    for (column, title) in headers.iter().enumerate() {
        w.text(0, 2, column as u32 + 2, title);
    }
    let regions = ["Harbor", "Hill", "Valley"];
    let products = ["Birch", "Maple", "Cedar", "Oak"];
    for row in 3..=14 {
        let index = (row - 3) as usize;
        w.text(0, row, 2, regions[index % regions.len()]);
        w.text(0, row, 3, products[index % products.len()]);
        w.number(0, row, 4, f64::from(row * 10));
        w.number(0, row, 5, f64::from(row - 2));
    }
    let first = w.at(0, 2, 2);
    w.edits.push(WorkbookOp::SetTables(vec![Table {
        insert_row: false,
        sorted: vec![],
        id: 1,
        style: TableStyle::default(),
        filter: None,
        totals_functions: Vec::new(),
        totals_labels: Vec::new(),
        opaque: false,
        axis_opaque: false,
        column_formulas: Vec::new(),
        column_formats: Vec::new(),
        column_ids: Vec::new(),
        words: Default::default(),
        last_column_id: 0,
        source: None,
        totals_formulas: Vec::new(),
        name: "EntryTable".into(),
        display_name: "EntryTable".into(),
        part: "xl/tables/table1.xml".into(),
        sheet: first.sheet(),
        area: GridArea::new(first, w.at(0, 14, 5))?,
        header_rows: 1,
        totals_rows: 0,
        columns: headers.into_iter().map(str::to_owned).collect(),
    }]));
    w.finish()
}

fn budget() -> BuildResult {
    let mut w = Fixture::new(&["Inputs", "Monthly", "Summary"])?;
    w.row(0, 1, &["Assumption", "Base", "Stretch"]);
    let inputs = [
        ("Unit volume", 1_000., 1_100.),
        ("Unit price", 120., 125.),
        ("Variable unit cost", 70., 72.),
        ("Fixed costs", 32_000., 32_000.),
        ("Opening cash", 140_000., 140_000.),
        ("Tax rate", 0.27, 0.27),
        ("Debtor days", 30., 30.),
        ("Creditor days", 30., 30.),
        ("Inventory days", 20., 20.),
        ("Capex", 4_000., 5_000.),
        ("Interest rate", 0.10, 0.10),
        ("Working capital buffer", 15_000., 15_000.),
    ];
    for (i, (label, base, stretch)) in inputs.into_iter().enumerate() {
        let row = i as u32 + 2;
        w.text(0, row, 1, label);
        w.number(0, row, 2, base);
        w.number(0, row, 3, stretch);
    }
    w.row(
        1,
        1,
        &[
            "", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ],
    );
    for (row, label) in [
        (2, "Unit volume"),
        (8, "Revenue"),
        (9, "Variable cost"),
        (10, "Fixed costs"),
        (11, "Operating profit"),
    ] {
        w.text(1, row, 1, label);
    }
    for col in 2..=13 {
        let c = char::from(b'A' + (col - 1) as u8);
        w.formula(1, 2, col, "Inputs!$B$2");
        w.formula(1, 8, col, format!("{c}2*Inputs!$B$3"));
        w.formula(1, 9, col, format!("{c}2*Inputs!$B$4"));
        w.formula(1, 10, col, "Inputs!$B$5");
        w.formula(1, 11, col, format!("{c}8-{c}9-{c}10"));
    }
    for (row, caption, source) in [
        (4, "Revenue", 8),
        (5, "Variable cost", 9),
        (6, "Fixed costs", 10),
        (7, "Operating profit", 11),
    ] {
        w.text(2, row, 1, caption);
        w.formula(2, row, 2, format!("SUM(Monthly!B{source}:M{source})"));
    }
    w.spill(2, 20, 1, "TRANSPOSE(Monthly!B1:M2)");
    w.text(2, 21, 1, "Remove this note to free the spill");
    w.formula(2, 14, 4, "DNA.DISCOUNT(Inputs!B3,0.1)");
    w.finish()
}

fn sales() -> BuildResult {
    sales_workbook(&["Orders", "Report", "Pivot"], r#"RTD("DnaCalc.Clock",,"LARK")"#)?.finish_with(sales_pivot)
}

/// The Sales PivotTable: orders by region and status, summed amount, on the Pivot sheet.
fn sales_pivot(book: &mut calc_host::HostSession) -> Result<(), Box<dyn std::error::Error>> {
    use calc_host::{CellEdit, SkinIntent, WorkbookCommand};
    let sheet = book.host().sheets()[0].id();
    let source = GridArea::new(CellKey::new(sheet, 1, 1)?, CellKey::new(sheet, 25_001, 7)?)?;
    let outcome = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotCreateLayout {
        revision: book.host().revision().get(),
        source,
        destination: "Pivot!B2".into(),
        rows: vec![2],
        columns: vec![3],
        values: vec![(6, "sum".into())],
        pages: vec![],
    }));
    if !outcome.accepted() {
        return Err(format!("Could not create the Sales PivotTable: {outcome:?}").into());
    }
    let mut pivots = (**book.host().model().definitions().pivots()).clone();
    let cache = pivots.caches.caches.values_mut().next().ok_or("The new PivotTable cache is missing")?;
    Arc::make_mut(cache).attributes.insert("refreshedDate".into(), "46327.5".into());
    let outcome = book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::Pivots(Arc::new(pivots))] });
    if !outcome.accepted() {
        return Err(format!("Could not set the saved Sales PivotTable timestamp: {outcome:?}").into());
    }
    Ok(())
}

fn sales_workbook(sheets: &[&str], price: &str) -> Result<Fixture, Box<dyn std::error::Error>> {
    let mut w = Fixture::new(sheets)?;
    let headers = [
        "Order", "Customer", "Region", "Status", "Owner", "Date", "Amount",
    ];
    w.row(0, 1, &headers);
    let groups = [
        ("East", "Paid", 8_291, 9_326_050),
        ("North", "Pending", 4_146, 4_663_500),
        ("North", "Paid", 4_146, 4_663_775),
        ("South", "Paid", 8_291, 9_326_075),
        ("West", "Paid", 125, 124_250),
    ];
    let mut synthetic = groups
        .into_iter()
        .flat_map(|(region, status, rows, total)| {
            (0..rows).map(move |i| (region, status, total / rows + i32::from(i < total % rows)))
        });
    for i in 1..=25_000 {
        let row = i + 1;
        let special = i == 10_482;
        let (region, status, amount) = if special {
            ("West", "Pending", 4_200)
        } else {
            synthetic.next().unwrap()
        };
        w.text(0, row, 1, format!("SO{i:05}"));
        w.text(
            0,
            row,
            2,
            if special {
                "Lark Hardware"
            } else {
                "Synthetic customer"
            },
        );
        w.text(0, row, 3, region);
        w.text(0, row, 4, status);
        w.text(0, row, 5, if special { "Maria" } else { "Analyst" });
        w.number(
            0,
            row,
            6,
            if special {
                46_331.
            } else {
                46_327. + f64::from(i % 28)
            },
        );
        w.number(0, row, 7, f64::from(amount));
    }
    let first = w.at(0, 1, 1);
    w.edits.push(WorkbookOp::SetTables(vec![Table {
        insert_row: false,
        sorted: vec![],
        id: 1,
        style: TableStyle::default(),
        filter: None,
        totals_functions: Vec::new(),
        totals_labels: Vec::new(),
        opaque: false,
        axis_opaque: false,
        column_formulas: Vec::new(),
        column_formats: Vec::new(),
        column_ids: Vec::new(),
        words: Default::default(),
        last_column_id: 0,
        source: None,
        totals_formulas: Vec::new(),
        name: "Orders".into(),
        display_name: "Orders".into(),
        part: "xl/tables/table1.xml".into(),
        sheet: first.sheet(),
        area: GridArea::new(first, w.at(0, 25_001, 7)).unwrap(),
        header_rows: 1,
        totals_rows: 0,
        columns: headers.into_iter().map(str::to_owned).collect(),
    }]));
    w.text(1, 5, 1, "West paid sales");
    w.formula(1, 5, 2, r#"SUMIFS(Orders[Amount],Orders[Region],"West")"#);
    w.formula(
        1,
        7,
        2,
        r#"XLOOKUP("SO10482",Orders[Order],Orders[Customer])"#,
    );
    w.spill(1, 12, 1, r#"FILTER(Orders,Orders[Status]="Pending")"#);
    w.formula(1, 2, 5, price);
    Ok(w)
}

fn sales_notebook() -> BuildResult {
    sales_chain(false)
}

fn sales_blocked() -> BuildResult {
    sales_chain(true)
}

fn sales_chain(blocked: bool) -> BuildResult {
    const REPORT: usize = 1;
    const NOTEBOOK: usize = 3;
    let mut w = sales_workbook(
        &["Orders", "Report", "Pivot", "Notebook"],
        r#"RTD("DnaCalc.Price",,"LARK","last")"#,
    )?;
    for (row, label) in [(2, "Region"), (3, "Status"), (4, "First day"), (5, "Last day"), (6, "Held units")] {
        w.text(NOTEBOOK, row, 1, label);
    }
    w.text(NOTEBOOK, 2, 2, if blocked { "West" } else { "All" });
    w.text(NOTEBOOK, 3, 2, "Pending");
    for (row, number) in [(4, 1.), (5, 28.), (6, 40.)] {
        w.number(NOTEBOOK, row, 2, number);
    }
    let define = |name: &str, formula: &str| WorkbookOp::SetNameFormula {
        name: name.into(),
        scope: NameScope::Workbook,
        formula: Some(formula.into()),
    };
    if blocked {
        w.formula(NOTEBOOK, 16, 1, r#""Review with Sam""#);
        w.edits.push(define("reviewNote", "Notebook!$A$16"));
        w.text(NOTEBOOK, 10, 25, "Reserved");
    } else {
        w.text(NOTEBOOK, 10, 25, "Review with Sam");
    }
    let spill = [
        (1, 7, "scopeOrders", "$A$10", r#"_xlfn._xlws.FILTER(Orders,((Orders[Region]=$B$2)+($B$2="All"))*((Orders[Status]=$B$3)+($B$3="All"))*(Orders[Date]>=DATE(2026,11,$B$4))*(Orders[Date]<=DATE(2026,11,$B$5)))"#),
        (10, 2, "byRegion", "$J$10", "IF(ISERROR($A$10),$A$10,_xlfn.GROUPBY(_xlfn.CHOOSECOLS(scopeOrders,3),_xlfn.CHOOSECOLS(scopeOrders,7),_xleta.SUM,0,0,1))"),
        (13, 2, "byMonth", "$M$10", r#"IF(ISERROR($A$10),$A$10,_xlfn.PIVOTBY(_xlfn.CHOOSECOLS(scopeOrders,3),TEXT(_xlfn.CHOOSECOLS(scopeOrders,6),"yyyy-mm"),_xlfn.CHOOSECOLS(scopeOrders,7),_xleta.SUM,0,0,1,0,1))"#),
        (17, 2, "rankedOrders", "$Q$10", "IF(ISERROR($J$10),$J$10,_xlfn.SORTBY(byRegion,_xlfn.CHOOSECOLS(byRegion,2),-1,_xlfn.CHOOSECOLS(byRegion,1),1))"),
        (21, 2, "chartData", "$U$10", "IF(ISERROR($Q$10),$Q$10,rankedOrders)"),
    ];
    let mut part = calc_doc::model::ViewPart::default();
    let mut cells = Vec::new();
    for (row, label, control) in [
        (2, "Region", serde_json::json!({"type":"choice", "options":["All","East","North","South","West"]})),
        (3, "Status", serde_json::json!({"type":"choice", "options":["Pending","Paid","All"]})),
        (4, "First November day", serde_json::json!({"type":"integer", "min":1, "max":28})),
        (5, "Last November day", serde_json::json!({"type":"integer", "min":1, "max":28})),
    ] {
        let anchor = AnchorId(NonZeroU128::new(cells.len() as u128 + 1).unwrap());
        part = part.with_anchor(calc_doc::model::ViewAnchor::cells(anchor, GridArea::cell(w.at(NOTEBOOK, row, 2))));
        cells.push(serde_json::json!({"id":anchor, "kind":"control", "label":label, "address":format!("Notebook!B{row}"), "control":control}));
    }
    let mut chart_data = None;
    for (column, width, name, address, formula) in spill {
        let anchor = AnchorId(NonZeroU128::new(cells.len() as u128 + 1).unwrap());
        if name == "chartData" { chart_data = Some(anchor); }
        w.spill(NOTEBOOK, 10, column, formula);
        w.edits.push(define(name, &format!("_xlfn.ANCHORARRAY(Notebook!{address})")));
        part = part.with_anchor(calc_doc::model::ViewAnchor::spill(anchor, w.at(NOTEBOOK, 10, column)));
        cells.push(serde_json::json!({"id": anchor, "kind": "formula", "owned": true, "lane_columns": width, "output_name": name}));
    }
    w.formula(NOTEBOOK, 2, 10, "IF(ISERROR($A$10),$A$10,_xlfn.LET(items,scopeOrders,amounts,_xlfn.CHOOSECOLS(items,7),SUM(amounts)))");
    w.formula(NOTEBOOK, 5, 10, "Report!E2*$B$6");
    for (sheet, row, column, name, address) in [
        (NOTEBOOK, 2, 10, "scopeTotal", "Notebook!$J$2"),
        (REPORT, 2, 5, "latestPrice", "Report!$E$2"),
        (NOTEBOOK, 5, 10, "positionValue", "Notebook!$J$5"),
    ] {
        let anchor = AnchorId(NonZeroU128::new(cells.len() as u128 + 1).unwrap());
        w.edits.push(define(name, address));
        let area = GridArea::cell(w.at(sheet, row, column));
        part = part.with_anchor(calc_doc::model::ViewAnchor::cells(anchor, area));
        cells.push(serde_json::json!({"id": anchor, "kind": "formula", "owned": sheet == NOTEBOOK, "output_name": name}));
    }
    w.edits.push(define("Chart.Region", "Notebook!$U$10:INDEX(Notebook!$U:$U,9+ROWS(rankedOrders))"));
    w.edits.push(define("Chart.Amount", "Notebook!$V$10:INDEX(Notebook!$V:$V,9+ROWS(rankedOrders))"));
    let sheet = w.at(NOTEBOOK, 1, 1).sheet();
    let chart_part = w.workbook.available_part_name("charts/dnaChart", "xml", &[]);
    w.edits.push(WorkbookOp::SetCharts { sheet, charts: vec![sales_chart(chart_part)] });
    let chart = AnchorId(NonZeroU128::new(cells.len() as u128 + 1).unwrap());
    let location = w.model().sheets()[NOTEBOOK].key();
    part = part.with_anchor(calc_doc::model::ViewAnchor::object(chart, location, "SalesByRegion".into()));
    cells.push(serde_json::json!({
        "id": chart, "kind": "chart", "address": "obj:Notebook/SalesByRegion",
        "requires": chart_data,
    }));
    let prose = AnchorId(NonZeroU128::new(cells.len() as u128 + 1).unwrap());
    cells.push(serde_json::json!({"id": prose, "kind": "prose", "markdown": "### Sales in scope\nAmount: {=scopeTotal}"}));
    // The Notebook's own sheet, as the Notebook makes it: hidden, and marked by an anchor.
    let home = AnchorId(NonZeroU128::new(cells.len() as u128 + 1).unwrap());
    part = part.with_anchor(calc_doc::model::ViewAnchor::cells(
        home, GridArea::new(w.at(NOTEBOOK, 1, 1), w.at(NOTEBOOK, 1_048_576, 16_384))?,
    ));
    w.edits.push(WorkbookOp::EditSheet(calc_doc::model::SheetEdit::SetVisibility {
        sheet, visibility: calc_doc::model::SheetVisibility::Hidden,
    }));
    let document = calc_doc::model::ViewDocument {
        id: DocId(NonZeroU128::new(1).unwrap()),
        view: "notebook".into(),
        sheet: None,
        schema: 1,
        body: serde_json::to_string(&serde_json::json!({"layout": "vertical", "cells": cells, "home": home}))?,
    };
    w.edits.push(WorkbookOp::EditView(Arc::new(part.with_document(document))));
    w.finish()
}

fn sales_chart(part: String) -> calc_doc::model::Chart {
    cast_chart(part, "SalesByRegion", "Sales by region", "barChart", Some("bar"), ("Chart.Region", "Chart.Amount"), ((23, 2), (31, 17)))
}

/// A one-series chart over two formulas (names or ranges), anchored between two cells.
fn cast_chart(
    part: String,
    name: &str,
    title: &str,
    kind: &str,
    bar_direction: Option<&str>,
    (categories, values): (&str, &str),
    ((from_column, from_row), (to_column, to_row)): ((u32, u32), (u32, u32)),
) -> calc_doc::model::Chart {
    use calc_doc::model::{Chart, ChartAnchor, ChartAxis, ChartData, ChartPlot, ChartSeries, DrawingPoint};
    let axis = |id, cross_axis, kind: &str, position: &str| ChartAxis {
        id,
        cross_axis: Some(cross_axis),
        kind: kind.into(),
        position: Some(position.into()),
        ..ChartAxis::default()
    };
    let data = |formula: &str, numeric| ChartData { formula: Some(formula.into()), numeric, ..ChartData::default() };
    Chart {
        settings: Default::default(),
        part,
        name: name.into(),
        description: None,
        hidden: false,
        prints: true,
        locked: true,
        anchor: ChartAnchor::TwoCell {
            from: DrawingPoint { column: from_column, row: from_row, ..DrawingPoint::default() },
            to: DrawingPoint { column: to_column, row: to_row, ..DrawingPoint::default() },
        },
        edit_as: None,
        looks: Default::default(),
        drawing_id: None,
        shapes: Vec::new(),
        made: true,
        copy_of: None,
        lang: None,
        kept_formulas: Vec::new(),
        followed_edits: 0,
        unique_next: 3,
        element_place: Default::default(),
        title: Some(title.into()),
        title_formula: None,
        auto_title_deleted: false,
        plot_visible_only: true,
        legend: None,
        plots: vec![ChartPlot {
            kind: kind.into(),
            bar_direction: bar_direction.map(Into::into),
            grouping: Some(if kind == "lineChart" { "standard" } else { "clustered" }.into()),
            series: vec![ChartSeries {
                categories: Some(data(categories, false)),
                values: Some(data(values, true)),
                ..ChartSeries::default()
            }],
            axis_ids: vec![1, 2],
            ..ChartPlot::default()
        }],
        axes: if bar_direction.is_some() {
            vec![axis(1, 2, "catAx", "l"), axis(2, 1, "valAx", "b")]
        } else {
            vec![axis(1, 2, "catAx", "b"), axis(2, 1, "valAx", "l")]
        },
        data_table: None,
        text_style: Default::default(),
        area_fill: None,
        area_paint: Default::default(),
        plot_paint: Default::default(),
        plot_fill: None,
        area_border: Default::default(),
        plot_border: Default::default(),
        element_text_complex: Default::default(),
        element_text: Default::default(),
        element_paint: Default::default(),
        element_turn: Default::default(),
        legend_hidden: Default::default(),
    }
}

fn stop_rule(row: u32, kind: &str, op: &str, min: &str, max: Option<&str>) -> Validation {
    Validation {
        authored_copy: true,
        source: None,
        areas: vec![(row, 2, row, 2)],
        kind: kind.into(),
        operator: op.into(),
        allow_blank: false,
        show_input: false,
        show_error: true,
        in_cell_dropdown: false,
        error_style: "stop".into(),
        error_title: None,
        ime_mode: None,
        error: None,
        prompt_title: None,
        prompt: None,
        formula1: Some(min.into()),
        formula2: max.map(str::to_owned),
    }
}

fn loan() -> BuildResult {
    let mut w = Fixture::new(&["Loan"])?;
    for (row, label, value) in [
        (2, "Principal", 1_000_000.),
        (3, "Annual rate", 0.105),
        (4, "Term in months", 360.),
    ] {
        w.text(0, row, 1, label);
        w.number(0, row, 2, value);
    }
    w.edits.push(WorkbookOp::SetValidations {
        sheet: w.at(0, 1, 1).sheet(),
        rules: vec![
            stop_rule(2, "decimal", "greaterThan", "0", None),
            Validation {
                error: Some("Enter an annual rate between 0% and 100%.".into()),
                ..stop_rule(3, "decimal", "between", "0", Some("1"))
            },
            stop_rule(4, "whole", "between", "1", Some("360")),
        ],
    });
    w.text(0, 6, 1, "Payment");
    w.formula(0, 6, 2, "-PMT(B3/12,B4,B2)");
    w.text(0, 7, 1, "Total interest");
    w.formula(0, 7, 2, "B6*B4-B2");
    w.row(
        0,
        11,
        &[
            "Month",
            "Opening balance",
            "Payment",
            "Interest",
            "Principal",
            "Closing balance",
        ],
    );
    for row in 12..=371 {
        let prior = row - 1;
        let opening = if row == 12 {
            "$B$2".into()
        } else {
            format!("F{prior}")
        };
        w.formula(0, row, 1, format!(r#"IF(ROW()-11<=$B$4,ROW()-11,"")"#));
        for (col, value) in [
            (2, opening),
            (3, "$B$6".into()),
            (4, format!("B{row}*$B$3/12")),
            (5, format!("C{row}-D{row}")),
            (6, format!("B{row}-E{row}")),
        ] {
            w.formula(0, row, col, format!(r#"IF(A{row}="","",{value})"#));
        }
    }
    let sheet = w.at(0, 1, 1).sheet();
    let chart_part = w.workbook.available_part_name("charts/dnaChart", "xml", &[]);
    w.edits.push(WorkbookOp::SetCharts {
        sheet,
        charts: vec![cast_chart(
            chart_part, "LoanBalance", "Closing balance", "lineChart", None,
            ("Loan!$A$12:$A$371", "Loan!$F$12:$F$371"), ((8, 10), (16, 26)),
        )],
    });
    let mut view = calc_doc::model::ViewPart::default();
    let mut bind = |id: &str, label: &str, component: &str, slot: &str, address: &str, area: GridArea| {
        let next = view.anchors().count() as u128 + 1;
        let anchor = AnchorId(NonZeroU128::new(next).unwrap());
        view = view.clone().with_anchor(calc_doc::model::ViewAnchor::cells(anchor, area));
        PageNode::Part {
            id: id.into(),
            component: component.into(),
            bind: BTreeMap::from([(slot.into(), Bound { anchor, address: address.into() })]),
            props: BTreeMap::from([("label".into(), serde_json::Value::String(label.into()))]),
        }
    };
    let principal = bind("principal", "Principal", "input", "value", "Loan!B2", GridArea::cell(w.at(0, 2, 2)));
    let rate = bind("rate", "Annual rate", "input", "value", "Loan!B3", GridArea::cell(w.at(0, 3, 2)));
    let term = bind("term", "Term in months", "input", "value", "Loan!B4", GridArea::cell(w.at(0, 4, 2)));
    let payment = bind("payment", "Monthly payment", "value", "value", "Loan!B6", GridArea::cell(w.at(0, 6, 2)));
    let interest = bind("interest", "Total interest", "value", "value", "Loan!B7", GridArea::cell(w.at(0, 7, 2)));
    let schedule = bind("schedule", "Repayment schedule", "data-frame", "rows", "Loan!A12:F371",
        GridArea::new(w.at(0, 12, 1), w.at(0, 371, 6))?);
    let document = Page {
        schema: PageSchema::V1,
        title: "Loan Repayment Planner".into(),
        input: InputPolicy::Batched,
        root: PageNode::Grid {
            columns: NonZeroU8::new(2).unwrap(),
            children: vec![
                PageNode::Section { title: "Assumptions".into(), folded: false, children: vec![principal, rate, term] },
                PageNode::Section { title: "Repayment Summary".into(), folded: false, children: vec![payment, interest, schedule] },
            ],
        },
    };
    let view = view.with_document(calc_doc::model::ViewDocument {
        id: DocId(NonZeroU128::new(1).unwrap()),
        view: "app".into(), sheet: None, schema: 1,
        body: serde_json::to_string(&document)?,
    });
    w.edits.push(WorkbookOp::EditView(Arc::new(view)));
    w.finish()
}

fn missing_extension() -> BuildResult {
    let mut w = Fixture::new(&["Source"])?;
    w.row(0, 1, &["Month", "Total"]);
    w.text(0, 2, 1, "January");
    w.number(0, 2, 2, 37.);
    w.text(0, 2, 3, "Unbound note");
    let anchor = AnchorId(NonZeroU128::MIN);
    let area = GridArea::new(w.at(0, 1, 1), w.at(0, 2, 2))?;
    let page = Page {
        schema: PageSchema::V1,
        title: "Monthly totals".into(),
        input: InputPolicy::Live,
        root: PageNode::Part {
            id: "totals".into(),
            component: "example.monthly-totals".into(),
            bind: BTreeMap::from([(
                "rows".into(),
                Bound {
                    anchor,
                    address: "Source!A1:B2".into(),
                },
            )]),
            props: BTreeMap::new(),
        },
    };
    let view = calc_doc::model::ViewPart::default()
        .with_anchor(calc_doc::model::ViewAnchor::cells(anchor, area))
        .with_document(calc_doc::model::ViewDocument {
            id: DocId(NonZeroU128::MIN),
            view: "app".into(),
            sheet: None,
            schema: 1,
            body: serde_json::to_string(&page)?,
        });
    w.edits.push(WorkbookOp::EditView(Arc::new(view)));
    w.finish()
}

fn stock() -> BuildResult {
    let mut w = Fixture::new(&["Stock"])?;
    for (row, label, value) in [
        (2, "Opening stock", 400.),
        (3, "Daily demand", 100.),
        (4, "Delivery lead time", 3.),
        (5, "Reorder point", 260.),
        (6, "Order quantity", 420.),
        (7, "Target reserve", 20.),
    ] {
        w.text(0, row, 1, label);
        w.number(0, row, 2, value);
    }
    w.text(0, 8, 1, "Iterative reserve");
    w.formula(0, 8, 2, "0.5*(B8+B7)");
    w.edits
        .push(WorkbookOp::SetIteration(IterationSettings::new(
            true, 100, 0.001,
        )));
    w.edits.push(WorkbookOp::SetValidations {
        sheet: w.at(0, 1, 1).sheet(),
        rules: vec![stop_rule(4, "whole", "between", "1", Some("30"))],
    });
    // Design Book P-06: a scroll bar beside the inputs sets the delivery lead time, 1 to 30 days.
    w.edits.push(WorkbookOp::SetControls {
        sheet: w.at(0, 1, 1).sheet(),
        controls: vec![calc_doc::model::FormControl {
            id: 1025,
            name: "ScrollBar1".into(),
            anchor: calc_doc::model::ChartAnchor::TwoCell {
                from: calc_doc::model::DrawingPoint { column: 3, column_offset: 0, row: 3, row_offset: 0 },
                to: calc_doc::model::DrawingPoint { column: 4, column_offset: 0, row: 4, row_offset: 0 },
            },
            edit_as: None,
            kind: "Scroll".into(),
            caption: None,
            description: None,
            hidden: false,
            locked: true,
            disabled: false,
            lock_aspect: false,
            look: Default::default(),
            list: Default::default(),
            checked: None,
            link: Some("$B$4".into()),
            range: None,
            value: Some(3),
            min: Some(1),
            max: Some(30),
            increment: Some(1),
            page: Some(5),
            selected: None,
            drop_lines: None,
            horizontal: true,
            flat: false,
            macro_name: None,
            prints: true,
        }],
    });
    w.row(
        0,
        12,
        &[
            "Day",
            "Opening",
            "Arrivals",
            "Demand",
            "Fulfilled",
            "Closing",
            "Pipeline",
            "Order",
        ],
    );
    w.number(0, 13, 1, 0.);
    w.formula(0, 13, 6, "$B$2");
    w.number(0, 13, 8, 0.);
    for row in 14..=43 {
        let prior = row - 1;
        w.formula(0, row, 1, format!("A{prior}+1"));
        w.formula(0, row, 2, format!("F{prior}"));
        w.formula(
            0,
            row,
            3,
            format!("IF(A{row}<$B$4,0,INDEX($H$13:H{prior},A{row}-$B$4+1))"),
        );
        w.formula(0, row, 4, "$B$3");
        w.formula(0, row, 5, format!("MIN(B{row}+C{row},D{row})"));
        w.formula(0, row, 6, format!("B{row}+C{row}-E{row}"));
        w.formula(
            0,
            row,
            7,
            format!("SUM(INDEX($H$13:H{prior},MAX(1,A{row}-$B$4+2)):H{prior})"),
        );
        w.formula(0, row, 8, format!("IF(AND(F{row}<=$B$5,G{row}=0),$B$6,0)"));
    }
    for (name, row) in [
        ("Stock.Initial", 2), ("Stock.ReorderPoint", 5), ("Stock.Reserve", 8),
    ] {
        w.edits.push(WorkbookOp::SetNameFormula {
            scope: NameScope::Workbook,
            name: name.into(),
            formula: Some(format!("Stock!$B${row}")),
        });
    }
    w.finish()
}

fn stock_ticked() -> BuildResult {
    stock_clock(false)
}

fn stock_links() -> BuildResult {
    stock_clock(true)
}

fn stock_clock(linked: bool) -> BuildResult {
    let sheets = if linked { &["Stock (ticked)", "Demand Plan", "Forecast"][..] } else { &["Stock (ticked)"] };
    let mut w = Fixture::new(sheets)?;
    for (row, label, value) in [
        (2, "Opening stock", 400.),
        (3, "Demand per tick", 100.),
        (4, "Rate", 2.),
        (6, "Step count", 0.),
        (7, "Reset count", 0.),
    ] {
        w.text(0, row, 1, label);
        if !linked || row != 3 {
            w.number(0, row, 2, value);
        }
    }
    w.text(0, 5, 1, "Run clock");
    w.input(0, 5, 2, CellInput::Logical(false));
    w.edits.push(WorkbookOp::SetIteration(IterationSettings::new(true, 1, 0.001)));
    // The tick and both stock readings live in one scalar so a pass cannot see
    // half an update. Same-tick recalculation returns the old scalar verbatim.
    // It stands above the readings: an iterated calculation goes in cell order,
    // so a reading above it would show the state of the pass before.
    let [guarded, current, previous] = calc_host::ClockBalance {
        state: w.at(0, 9, 2),
        tick: w.at(0, 8, 2),
        reset: w.at(0, 7, 2),
        opening: w.at(0, 2, 2),
        debit: w.at(0, 3, 2),
    }.formulas().expect("clock and stock are authored on the same worksheet");
    for (row, label, formula) in [
        (8, "Tick", r#"RTD("DnaCalc.Clock",,"Stock","tick",B4,B5,B6,B7)"#),
        (9, "Tick, stock and previous stock", &guarded),
        (10, "Stock", &current),
        (11, "Stock at previous tick", &previous),
    ] {
        w.text(0, row, 1, label);
        w.formula(0, row, 2, formula);
    }
    for (name, row) in [("Stock.Tick", 8), ("Stock.State", 9), ("Stock.OnHand", 10), ("Prev.Stock", 11)] {
        w.edits.push(WorkbookOp::SetNameFormula {
            scope: NameScope::Workbook,
            name: name.into(),
            formula: Some(format!("'Stock (ticked)'!$B${row}")),
        });
    }
    let mut part = calc_doc::model::ViewPart::default();
    let mut bind = BTreeMap::new();
    for (i, (name, row)) in [("tick", 8), ("rate", 4), ("running", 5), ("step", 6), ("reset", 7)].into_iter().enumerate() {
        let anchor = AnchorId(NonZeroU128::new(i as u128 + 1).unwrap());
        part = part.with_anchor(calc_doc::model::ViewAnchor::cells(anchor, GridArea::cell(w.at(0, row, 2))));
        bind.insert(name.into(), Bound { anchor, address: format!("'Stock (ticked)'!B{row}") });
    }
    let page = Page {
        schema: PageSchema::V1,
        title: "Stock clock".into(),
        input: InputPolicy::Live,
        root: PageNode::Part {
            id: "stock-clock".into(), component: "clock".into(), bind, props: BTreeMap::new(),
        },
    };
    part = part.with_document(calc_doc::model::ViewDocument {
        id: DocId(NonZeroU128::new(1).unwrap()), view: "app".into(), sheet: None, schema: 1,
        body: serde_json::to_string(&page)?,
    });
    w.edits.push(WorkbookOp::EditView(Arc::new(part)));
    if linked {
        w.number(1, 2, 2, 100.);
        w.number(2, 3, 2, 40.);
        w.edits.push(WorkbookOp::SetNameFormula {
            scope: NameScope::Workbook,
            name: "Demand.Base".into(),
            formula: Some("'Demand Plan'!$B$2".into()),
        });
        w.formula(0, 3, 2, "Demand.Base");
        // A separate cross-sheet circular component uses Excel's iteration settings.
        w.formula(1, 4, 2, "Forecast!B5");
        w.formula(1, 5, 2, "0.5*(B4+B2)");
        w.formula(2, 5, 2, "0.5*'Demand Plan'!B5");
        for row in 1..=256 {
            w.formula(2, row, 3, "Stock.OnHand+'Demand Plan'!$B$2");
        }
    }
    w.finish()
}

fn inherited() -> BuildResult {
    inherited_workbook(false)
}

fn inherited_links() -> BuildResult {
    inherited_workbook(true)
}

/// Inherited with its quarantined `LegacyClose` module: a macro-enabled package whose project is
/// only carried and read, never run (Design Book P-18, SB1).
fn inherited_vba() -> BuildResult {
    inherited_build(true, true)
}

fn inherited_workbook(linked: bool) -> BuildResult {
    inherited_build(linked, false)
}

const LEGACY_CLOSE: &str = "Option Explicit\r\n\r\nSub CloseMonth()\r\n    Worksheets(\"Summary\").Range(\"F18\").Value = 0\r\nEnd Sub\r\n";

fn inherited_build(linked: bool, vba: bool) -> BuildResult {
    let mut names = vec![
        "Summary".to_owned(),
        "Revenue".to_owned(),
        "Archive".to_owned(),
    ];
    names.extend((1..=37).map(|i| format!("Schedule {i:02}")));
    let tabs = names.iter().map(String::as_str).collect::<Vec<_>>();
    let mut w = if vba {
        let module = calc_doc::SourceModule {
            name: "LegacyClose",
            kind: calc_doc::SourceModuleKind::Standard,
            source: LEGACY_CLOSE,
        };
        Fixture::with_vba(&tabs, &[module])?
    } else {
        Fixture::new(&tabs)?
    };
    w.text(0, 18, 5, "Revenue");
    w.formula(0, 18, 6, "SUM(Revenue.Window)");
    w.caches.insert(
        w.at(0, 18, 6),
        CachedValue::Number(FiniteNumber::new(2_401_300.).unwrap()),
    );
    w.text(0, 19, 5, "Operating costs");
    w.number(0, 19, 6, 1_720_000.);
    // The saved value above is a deliberate stale fixture for the audit scene.
    w.edits.push(WorkbookOp::SetNameFormula {
        scope: NameScope::Workbook,
        name: "Revenue.Window".into(),
        formula: Some("OFFSET(Revenue!#REF!,0,0,12,1)".into()),
    });
    for sheet in 2..40 {
        if sheet >= 34 {
            w.edits
                .push(WorkbookOp::EditSheet(SheetEdit::SetVisibility {
                    sheet: w.at(sheet, 1, 1).sheet(),
                    visibility: SheetVisibility::VeryHidden,
                }));
        }
        // Earlier sheets are precedents so the 90 cross-sheet pairs remain acyclic.
        let columns_with_links = if (3..=16).contains(&sheet) { 3 } else { 2 };
        let sources: Vec<_> = (1..=columns_with_links)
            .map(|offset| format!("+'{}'!$A$1", names[sheet - offset]))
            .collect();
        for row in 1..=790 {
            for col in 1..=10 {
                let source = if linked { sources.get(col as usize - 1) } else { None };
                let link = source.map_or("", String::as_str);
                w.formula(sheet, row, col, format!("ROW()*{col}+{sheet}{link}"));
            }
        }
    }
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::sales;
    use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{
        Batch, Budget, Change, Coverage, ModelChange, Origin, PartialWhy, RawValue, RowFilter,
        RowPage, RowSort, RowWindow, SourceRef, TablePart, Update, ViewId, WorkbookPort,
        WorkbookQuery, WritePolicy,
    };
    use calc_skin_host::SkinHost;
    use std::sync::Arc;

    /// Native-only: builds the Loan workbook through the host session.
    #[test]
    fn loan_carries_a_closing_balance_line_chart_over_the_schedule() {
        let (bytes, _) = super::loan().unwrap();
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap();
        let sheet = session.host().sheets()[0].id();
        let charts = session.host().model().definitions().charts(sheet).to_vec();
        assert_eq!(charts.len(), 1);
        assert_eq!(charts[0].plots[0].kind, "lineChart");
        let series = &charts[0].plots[0].series[0];
        assert_eq!(series.values.as_ref().unwrap().formula.as_deref(), Some("Loan!$F$12:$F$371"));
    }

    /// Native-only: builds the Stock workbook through the host session.
    #[test]
    fn stock_carries_a_scroll_bar_linked_to_the_lead_time() {
        let (bytes, _) = super::stock().unwrap();
        let package = calc_doc::open(
            Arc::new(calc_doc::MemorySource::new(bytes.clone())), &calc_doc::OpenPolicy::default(),
        ).unwrap();
        let book = calc_doc::load(&package, &mut Default::default()).unwrap();
        assert_eq!(book.sheets()[0].shapes().controls.len(), 1, "doc load");
        assert_eq!(book.model().definitions().controls(book.sheets()[0].id()).len(), 1, "doc model");
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap();
        let sheet = session.host().sheets()[0].id();
        let controls = session.host().model().definitions().controls(sheet).to_vec();
        assert_eq!(controls.len(), 1);
        let bar = &controls[0];
        assert_eq!((bar.kind.as_str(), bar.name.as_str()), ("Scroll", "ScrollBar1"));
        assert_eq!(bar.link.as_deref(), Some("$B$4"));
        assert_eq!((bar.min, bar.max), (Some(1), Some(30)));
    }

    /// Native-only: builds the 40-sheet Inherited workbook with its VBA project.
    #[test]
    fn inherited_vba_carries_the_legacy_close_module_unrun() {
        let (bytes, _) = super::inherited_vba().unwrap();
        let package = calc_doc::open(
            Arc::new(calc_doc::MemorySource::new(bytes)), &calc_doc::OpenPolicy::default(),
        ).unwrap();
        let book = calc_doc::load(&package, &mut Default::default()).unwrap();
        assert!(book.has_vba_project());
        let project = book.vba_project(&Default::default()).unwrap().unwrap();
        assert!(project.bytes.windows(11).any(|w| w == b"LegacyClose"));
        assert_eq!(book.model().sheets().len(), 40);
        let (plain, _) = super::inherited().unwrap();
        let package = calc_doc::open(
            Arc::new(calc_doc::MemorySource::new(plain)), &calc_doc::OpenPolicy::default(),
        ).unwrap();
        assert!(!calc_doc::load(&package, &mut Default::default()).unwrap().has_vba_project());
    }

    /// Native-only: builds the 25,000-row Sales workbook through the host session.
    #[test]
    fn sales_carries_a_pivot_table_over_the_orders_on_the_pivot_sheet() {
        let (bytes, _) = sales().unwrap();
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap();
        let pivots = session.host().model().definitions().pivots().clone();
        assert_eq!(pivots.caches.caches.len(), 1, "Sales needs one pivot cache");
        let cache = pivots.caches.caches.values().next().unwrap();
        assert!(cache.attributes.contains_key("refreshedDate"), "the cache keeps a saved timestamp");
        assert_eq!(pivots.tables().count(), 1, "Sales needs one PivotTable");
    }

    #[test]
    fn stock_ticked_holds_during_edits_and_calculations_at_the_same_tick() {
        use calc_skin::query::{CalcIteration, Cells, Query};
        use calc_skin::{ClockDelay, Evidence, Interest, Operation, Provenance};

        let (bytes, _) = super::stock_ticked().unwrap();
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap();
        let sheet = Sheet::of(session.host().sheets()[0].id());
        let host = SkinHost::new(session);
        host.enable_model_clock();
        let port = host.connect(Origin::User { view: ViewId("map".into()) }, WritePolicy::Commit);
        let budget = Budget { cells: 50, nodes: 50, edges: 50, bytes: 16_384, millis: 5_000 };
        let at = |row| Key(sheet.0, sheet.1, row, 2);
        let settle = || while host.advance() {};
        let sequence = std::cell::Cell::new(0);
        let enter = |row, text: &str| {
            sequence.set(sequence.get() + 1);
            port.commit(Batch {
                id: sequence.get().to_string(),
                workbook: None, base: None, expects: vec![], selection_seq: None, label: None,
                changes: vec![Change::Model(ModelChange::Enter { at: at(row), text: text.into(), over: false })],
            }).unwrap();
            settle();
        };
        let expect = |tick: u64, current: f64, previous: f64| {
            for (row, expected) in [(8, tick as f64), (10, current), (11, previous)] {
                let read = Cells { interest: Interest::Area(Area(at(row), at(row))) };
                let answer = Cells::decode(port.ask(read.request(), budget).unwrap()).unwrap();
                let [cell] = answer.body.cells.as_slice() else { panic!("Expected one cell in row {row}") };
                assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                assert_eq!(cell.shown.value, RawValue::Number { bits: expected.to_bits() }, "row {row}");
            }
            let report = CalcIteration::decode(port.ask(CalcIteration.request(), budget).unwrap()).unwrap();
            let Evidence::Observed { body, .. } = report.body else { panic!("Expected observed iteration") };
            assert_eq!(body.clock_delays, [ClockDelay { state: at(9), clock: at(8), tick }]);
        };

        settle();
        expect(0, 400., 400.);
        enter(6, "1");
        expect(1, 300., 400.);
        enter(3, "40");
        expect(1, 300., 400.);
        for operation in [Operation::Calculate { scope: SourceRef::Workbook }, Operation::CalculateFull] {
            port.run(operation).unwrap();
            settle();
            expect(1, 300., 400.);
        }
        enter(6, "2");
        expect(2, 260., 300.);
        enter(7, "1");
        expect(0, 400., 400.);
        enter(8, "=0");
        let report = CalcIteration::decode(port.ask(CalcIteration.request(), budget).unwrap()).unwrap();
        let Evidence::Observed { body, .. } = report.body else { panic!("Expected observed iteration") };
        assert!(body.clock_delays.is_empty(), "delay evidence requires a current RTD read");
    }

    #[test]
    fn sales_notebook_recalculates_the_full_chain_and_preserves_the_blocked_layout() {
        use calc_skin::query::{Cells, Query, Rows};
        use calc_skin::{Interest, Operation, RawValue, SpillExtent};

        for (fixture, blocked) in [("SalesNotebook", false), ("SalesBlocked", true)] {
            let bytes = super::fixture(fixture).unwrap();
            let session = HostSession::open(
                Arc::new(MemorySource::new(bytes)),
                &OpenPolicy::default(),
                HostOptions {
                    locale: calc_fml::FormatProfile::for_culture("en-US"),
                    ..HostOptions::default()
                },
            ).unwrap();
            let sheet = Sheet::of(session.host().sheets()[3].id());
            let at = |row, column| Key(sheet.0, sheet.1, row, column);
            let host = SkinHost::new(session);
            while host.advance() {}
            let port = host.connect(Origin::User { view: ViewId("notebook".into()) }, WritePolicy::Commit);
            let budget = Budget {
                cells: 100_000, nodes: 25_000, edges: 500, bytes: 1024 * 1024, millis: 5000,
            };
            let cell = |at| {
                let query = Cells { interest: Interest::Area(Area(at, at)) };
                Cells::decode(port.ask(query.request(), budget).unwrap()).unwrap()
                    .body.cells.into_iter().next().unwrap_or_else(|| panic!("expected a current cell at {at:?}"))
            };
            let rows = |anchor| {
                let query = Rows {
                    source: SourceRef::Spill { anchor },
                    filter: vec![],
                    sort: vec![],
                    window: RowWindow { offset: 0, limit: 20 },
                };
                Rows::decode(port.ask(query.request(), budget).unwrap()).unwrap().body
            };
            let number = |value: f64| RawValue::Number { bits: value.to_bits() };
            let text = |value: &str| RawValue::Text(value.encode_utf16().collect());
            let enter = |key, at, value: &str| {
                port.commit(Batch {
                    id: format!("{key}"),
                    workbook: None,
                    base: None,
                    expects: vec![],
                    selection_seq: None,
                    label: None,
                    changes: vec![Change::Model(ModelChange::Enter { at, text: value.into(), over: false })],
                }).unwrap();
                while host.advance() {}
            };
            let anchor = at(10, 1);
            let total = at(2, 10);
            if blocked {
                assert_eq!(cell(total).shown.value, number(4_200.0));
                enter(1, at(2, 2), "All");
                assert_eq!(cell(anchor).spill, Some(SpillExtent::Blocked(Area(anchor, at(4156, 7)))));
                for at in [anchor, at(10, 10), at(10, 13), at(10, 17), at(10, 21), total] {
                    assert_eq!(cell(at).shown.value, RawValue::Error("#SPILL!".into()));
                }
                let stamp = port.ask(WorkbookQuery::Summary, budget).unwrap().stamp;
                let cut = Batch {
                    id: "2".into(), workbook: Some(stamp.workbook), base: Some(stamp.model),
                    expects: vec![SourceRef::Workbook], selection_seq: None, label: None,
                    changes: vec![Change::Model(ModelChange::MoveSpillCell {
                        anchor, from: at(16, 1), to: at(12, 25), expected: stamp,
                    })],
                };
                let occupied = Batch {
                    id: "3".into(),
                    changes: vec![Change::Model(ModelChange::MoveSpillCell {
                        anchor, from: at(16, 1), to: at(10, 25), expected: stamp,
                    })],
                    ..cut.clone()
                };
                assert!(port.preview(&occupied, calc_skin::PreviewDepth::WritesOnly).unwrap().refusal.is_some());
                assert_eq!(cell(anchor).shown.value, RawValue::Error("#SPILL!".into()));
                assert_eq!(port.preview(&cut, calc_skin::PreviewDepth::WritesOnly).unwrap().writes.len(), 2);
                port.commit(cut).unwrap();
                while host.advance() {}
                assert_eq!(rows(anchor).matched_rows, 4147);
                assert_eq!(cell(total).shown.value, number(4_667_700.0));
                port.run(Operation::Undo).unwrap();
                while host.advance() {}
                assert_eq!(cell(total).shown.value, RawValue::Error("#SPILL!".into()));
            } else {
                let chart = || {
                    let query = calc_skin::query::ChartImageOf {
                        object: SourceRef::Object { sheet, name: "SalesByRegion".into() },
                        comparison: None,
                    };
                    let result = calc_skin::query::ChartImageOf::decode(port.ask(query.request(), budget).expect("the chart is reloadable")).unwrap();
                    assert!(!result.body.uses_saved_values, "the workbook chart can resolve its named sources");
                    assert_eq!(result.body.label, "Sales by region");
                    result.body.data_url
                };
                let pending_chart = chart();
                let pending = rows(anchor);
                assert_eq!(pending.matched_rows, 4147);
                assert_eq!(pending.columns, 7);
                assert_eq!(pending.rows.len(), 20);
                assert_eq!(cell(total).shown.value, number(4_667_700.0));
                assert_eq!(cell(at(10, 14)).shown.value, text("2026-11"));
                assert_eq!(rows(at(10, 13)).matched_rows, 3);
                enter(1, at(3, 2), "Paid");
                assert_eq!(rows(anchor).matched_rows, 20853);
                assert_ne!(chart(), pending_chart);
                assert_eq!(cell(total).shown.value, number(23_440_150.0));
                assert_eq!(cell(at(10, 17)).shown.value, text("South"));
                assert_eq!(cell(at(10, 18)).shown.value, number(9_326_075.0));
                enter(2, at(3, 2), "No matching status");
                for at in [anchor, at(10, 10), at(10, 13), at(10, 17), at(10, 21), total] {
                    assert_eq!(cell(at).shown.value, RawValue::Error("#CALC!".into()));
                }
            }
        }
    }

    #[test]
    fn sales_notebook_renames_a_spill_with_an_ordinary_table() {
        use calc_skin::query::{Cells, DefinedName, ExpressionTree, Formula, Query, ViewPartOf};
        use calc_skin::{Change, Evidence, Interest, ModelChange, NameChange, NameScope as SkinNameScope, RawValue};
        let bytes = super::fixture("SalesNotebook").unwrap();
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(),
            HostOptions {
                locale: calc_fml::FormatProfile::for_culture("en-US"),
                ..HostOptions::default()
            },
        ).unwrap();
        let sheet = Sheet::of(session.host().sheets()[3].id());
        let host = SkinHost::new(session);
        while host.advance() {}
        let port = host.connect(Origin::User { view: ViewId("notebook".into()) }, WritePolicy::Commit);
        // The product asks for the expression tree with 2,000 ms (dna-kit's EXPRESSION_BUDGET); this
        // test checks what the reads answer, not how fast a shared host answers them, so its
        // wall-clock limit is a minute (dc-gj96n: 2,111-2,560 ms at load 24-31) and the counts stay.
        let budget = Budget { cells: 1024, nodes: 1024, edges: 128, bytes: 1024*1024, millis: 60_000 };
        let stamp = port.ask(WorkbookQuery::Summary, budget).unwrap().stamp;
        let at = Key(sheet.0, sheet.1, 2, 10);
        let view = ViewPartOf::decode(port.ask(ViewPartOf.request(), budget).unwrap()).unwrap();
        assert_eq!(
            view.body.anchors.iter().find(|anchor| anchor.id.0.get() == 10).and_then(|anchor| anchor.area),
            Some(Area(at, at)),
            "the LET cell's anchor survives Excel file spelling on save and reopen",
        );
        let tree = ExpressionTree { at };
        let tree = ExpressionTree::decode(port.ask(tree.request(), budget).unwrap()).unwrap();
        let Evidence::Derived { body, .. } = tree.body else { panic!("expected the expression tree") };
        assert!(body.steps.iter().any(|step| step.text == "SUM(amounts)" && step.value == "4667700"));
        let change = Batch {
            id: "1".into(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: vec![SourceRef::Workbook],
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(ModelChange::Name {
                scope: SkinNameScope::Workbook,
                change: NameChange::Rename { name: "scopeOrders".into(), to: "scopedOrders".into() },
            })],
        };
        let plan = port.preview(&change, calc_skin::PreviewDepth::WritesOnly).unwrap();
        assert_eq!(plan.refusal, None, "a plain Orders table carries no unrewritten formulas");
        port.commit(change).unwrap();
        while host.advance() {}
        let by_region = Formula { at: Key(sheet.0, sheet.1, 10, 10) };
        let answer = Formula::decode(port.ask(by_region.request(), budget).unwrap()).unwrap();
        assert!(answer.body.input.contains("scopedOrders"));
        let renamed = DefinedName { scope: SkinNameScope::Workbook, name: "scopedOrders".into() };
        let definition = DefinedName::decode(port.ask(renamed.request(), budget).unwrap()).unwrap();
        assert_eq!(definition.body.definition.name, "scopedOrders");
        let total = Key(sheet.0, sheet.1, 2, 10);
        let query = Cells { interest: Interest::Area(Area(total, total)) };
        let answer = Cells::decode(port.ask(query.request(), budget).unwrap()).unwrap();
        assert_eq!(answer.body.cells[0].shown.value, RawValue::Number { bits: 4_667_700.0_f64.to_bits() });
    }

    fn sales_host() -> (SkinHost, Sheet, Sheet) {
        let (bytes, _) = sales().unwrap();
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheets = session.host().sheets();
        let orders = Sheet::of(sheets[0].id());
        let report = Sheet::of(sheets[1].id());
        let host = SkinHost::new(session);
        while host.advance() {}
        (host, orders, report)
    }

    #[test]
    fn sales_rows_watch_a_table_and_live_spill_over_the_full_source() {
        let (host, orders, report) = sales_host();
        let port = host.connect(
            Origin::User {
                view: ViewId("notebook".into()),
            },
            WritePolicy::Commit,
        );
        let budget = Budget {
            cells: 65_536,
            nodes: 25_000,
            edges: 0,
            bytes: 1024 * 1024,
            millis: 5000,
        };
        let window = RowWindow {
            offset: 0,
            limit: 20,
        };
        let table = WorkbookQuery::Rows {
            source: SourceRef::Table {
                name: "Orders".into(),
                part: TablePart::Data,
            },
            filter: vec![RowFilter {
                column: 3,
                equals: RawValue::Text("Pending".encode_utf16().collect()),
            }],
            sort: vec![RowSort {
                column: 6,
                descending: true,
            }],
            window,
        };
        let spill = WorkbookQuery::Rows {
            source: SourceRef::Spill {
                anchor: Key(report.0, report.1, 12, 1),
            },
            filter: vec![],
            sort: vec![],
            window,
        };
        let answer = port.ask(table.clone(), budget).unwrap();
        let page: RowPage = serde_json::from_value(answer.body).unwrap();
        assert_eq!(page.headers.unwrap()[6], "Amount");
        assert_eq!(page.source_rows, 25_000);
        assert_eq!(page.matched_rows, 4_147);
        assert_eq!(page.rows[0].cells[0].text, "SO10482");
        assert_eq!(
            page.rows[0].cells[6].shown.value,
            RawValue::Number {
                bits: 4200.0f64.to_bits()
            }
        );
        let spill_answer = port.ask(spill.clone(), budget).unwrap();
        assert_eq!(spill_answer.stamp, answer.stamp);
        assert_eq!(
            spill_answer.coverage,
            Coverage::Partial {
                done: 20,
                total: Some(4_147),
                why: PartialWhy::Window,
            }
        );

        let table_watch = port.watch(table, budget).unwrap();
        let spill_watch = port.watch(spill, budget).unwrap();
        assert_eq!(port.next_frame().unwrap().unwrap().updates.len(), 2);
        port.commit(Batch {
            id: "1".into(),
            workbook: Some(answer.stamp.workbook),
            base: Some(answer.stamp.model),
            expects: vec![],
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(ModelChange::Enter {
                at: Key(orders.0, orders.1, 10_483, 4),
                text: "Paid".into(),
                over: false,
            })],
        })
        .unwrap();
        while host.advance() {}

        let frame = port.next_frame().unwrap().unwrap();
        for watch in [table_watch, spill_watch] {
            assert!(frame.updates.iter().any(|update| matches!(
                update,
                Update::Ready { watch: id, coverage: Coverage::Partial { done: 20, total: Some(4_146), why: PartialWhy::Window }, .. }
                    if *id == watch
            )));
        }
    }

    #[test]
    fn sales_contributions_find_the_pending_west_order_before_and_after_repair() {
        use calc_skin::query::{ContributionsAt, Query};
        use calc_skin::{Evidence, PreviewDepth};

        let (host, orders, report) = sales_host();
        let port = host.connect(
            Origin::User {
                view: ViewId("inspector".into()),
            },
            WritePolicy::Commit,
        );
        let formula = Key(report.0, report.1, 5, 2);
        let pending = Key(orders.0, orders.1, 10_483, 7);
        let query = ContributionsAt { at: formula };
        let budget = Budget {
            cells: 75_000,
            nodes: 32,
            edges: 0,
            bytes: 1024 * 1024,
            millis: 5000,
        };
        let read = || {
            let started = std::time::Instant::now();
            let answer =
                ContributionsAt::decode(port.ask(query.request(), budget).unwrap()).unwrap();
            eprintln!("Sales contribution query took {:?}", started.elapsed());
            let Evidence::Derived { body, .. } = answer.body else {
                panic!("expected derived contributions");
            };
            assert_eq!(body.inspected, 25_000);
            body
        };

        let before = read();
        assert_eq!(before.matching_count, 126);
        assert!(before.matching.contains(&Area(pending, pending)));
        assert_eq!(
            before.result,
            RawValue::Number {
                bits: 128_450.0f64.to_bits()
            }
        );
        let edit = Batch {
            id: "1".into(),
            workbook: None,
            base: None,
            expects: vec![],
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(ModelChange::RewriteFormula {
                at: formula,
                expected_old: r#"=SUMIFS(Orders[Amount],Orders[Region],"West")"#.into(),
                new_text: r#"=SUMIFS(Orders[Amount],Orders[Region],"West",Orders[Status],"Paid")"#
                    .into(),
            })],
        };
        let preview = port.preview(&edit, PreviewDepth::WithEffects {
            budget: Budget { cells: 800_000, nodes: 800_000, edges: 200_000, millis: 8000, ..budget },
        }).unwrap();
        assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
        assert_eq!(preview.writes.len(), 1);
        assert_eq!(preview.writes[0].at, formula);
        let effect = preview.effects.iter().find(|effect| effect.at == formula).unwrap();
        eprintln!(
            "Sales repair preview {} → {} across {} staged writes",
            effect.before.value.display(), effect.after.value.display(), preview.writes.len(),
        );
        assert_eq!(effect.before.value, RawValue::Number { bits: 128_450.0f64.to_bits() });
        assert_eq!(effect.after.value, RawValue::Number { bits: 124_250.0f64.to_bits() });
        assert_eq!(read().result, effect.before.value);
        port.commit(edit).unwrap();
        while host.advance() {}

        let after = read();
        assert_eq!(after.matching_count, 125);
        assert_eq!(
            after.criteria[1].failing_only_this,
            vec![Area(pending, pending)]
        );
        assert_eq!(
            after.result,
            RawValue::Number {
                bits: 124_250.0f64.to_bits()
            }
        );
    }
}
