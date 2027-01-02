//! The work itself. A scenario does one kind of thing again and again and leaves everything as it found it, so what a
//! count gains from round to round was left behind.
use crate::page::Page;
use crate::program::{Program, Result, text};
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::System::Com::IDispatch;
use windows::Win32::System::Variant::VARIANT;

type Step = fn(&mut Program, u64) -> Result<()>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Addin {
    None,
    /// `--xll`: one without .NET.
    Native,
    /// `--dotnet-xll`: made with Excel-DNA, with an RTD server.
    Dotnet,
}

pub struct Scenario {
    pub name: &'static str,
    pub about: &'static str,
    pub addin: Addin,
    pub setup: fn(&mut Program) -> Result<()>,
    pub round: Step,
}

const fn plain(name: &'static str, about: &'static str, setup: fn(&mut Program) -> Result<()>, round: Step) -> Scenario {
    Scenario { name, about, addin: Addin::None, setup, round }
}

pub const SCENARIOS: &[Scenario] = &[
    plain("idle", "Nothing is asked of the program for a second: what its clock alone uses up", nothing, |_, _| {
        std::thread::sleep(Duration::from_secs(1));
        Ok(())
    }),
    plain("workbooks", "A new workbook in a window of its own, a few cells, closed without saving", nothing, workbooks),
    plain("files", "A workbook with data, formulas, a table and a chart is opened from its file, read and closed", a_file, files),
    plain("sheets", "A worksheet is added, filled, read by another sheet's formula and deleted", nothing, sheets),
    plain("large-data", "200,000 numbers and 20,000 formulas are written, calculated and cleared", nothing, large_data),
    plain("recalculation", "One input of 5,000 formulas changes", formulas, recalculation),
    plain("save", "A copy of the workbook is saved", rich, save),
    plain("charts", "A chart and a shape are put on the sheet, drawn and deleted", rich, charts),
    plain("typing", "A number is typed into a cell and undone", nothing, typing),
    plain("scrolling", "The sheet is scrolled 3,000 rows down and back", formulas, scrolling),
    plain("views", "Every view of the View menu shows in turn", rich, views),
    plain("dialogs", "Format Cells opens, draws and closes", nothing, dialogs),
    plain("window", "The window changes its size and goes to the taskbar and back", formulas, window),
    plain("live-data", "Ten RTD clocks start, tick 20 times a second and stop", nothing, live_data),
    plain("macros", "A macro changes a chart five times", macro_file, macros),
    plain("macro-files", "A workbook with macros is opened, its macro runs, and it closes", nothing, macro_files),
    plain("com-client", "Another program reads 200 cells, each as an object of its own", formulas, com_client),
    Scenario { name: "addin", about: "An XLL is loaded, calculates and is unloaded", addin: Addin::Native, setup: addin_window, round: native_addin },
    Scenario {
        name: "addin-rtd",
        about: "An Excel-DNA add-in is loaded, its RTD server starts, ticks and stops, and it is unloaded",
        addin: Addin::Dotnet,
        setup: addin_window,
        round: dotnet_addin,
    },
    plain("everything", "All of the above without an add-in, one after the other, in one program", everything_ready, everything),
];

fn nothing(program: &mut Program) -> Result<()> {
    // An untouched Book1 goes when another workbook opens, as in Excel.
    let sheet = program.top("ActiveSheet")?;
    program.put("Range", &program.range(&sheet, "A1")?, "Value2", VARIANT::from(1.0))?;
    let application = program.application()?;
    program.put("Application", &application, "DisplayAlerts", VARIANT::from(false))?;
    // A change from outside that the page hears of only while the first number is typed ends that edit.
    program.page()?.until("the 1 in A1", "document.querySelector('[data-cell=A1]')?.textContent.trim() === '1'", 20)
}

fn workbook(program: &Program) -> Result<IDispatch> {
    let books = program.top("Workbooks")?;
    program.of("Workbooks", &books, "Add", vec![])
}

fn first_sheet(program: &Program, book: &IDispatch) -> Result<IDispatch> {
    program.of("Workbook", book, "Worksheets", vec![VARIANT::from(1)])
}

fn close(program: &mut Program, book: IDispatch) -> Result<()> {
    program.doing("closing a workbook");
    program.call("Workbook", &book, "Close", vec![VARIANT::from(false)])?;
    drop(book);
    program.wait_for(1)
}

fn open(program: &mut Program, path: &std::path::Path) -> Result<IDispatch> {
    program.doing("opening a workbook");
    let books = program.top("Workbooks")?;
    let book = program.of("Workbooks", &books, "Open", vec![text(&path.to_string_lossy())])?;
    program.wait_for(2)?;
    Ok(book)
}

fn expect(what: &str, found: f64, right: f64) -> Result<()> {
    if (found - right).abs() <= right.abs() * 1e-9 { Ok(()) } else { Err(format!("{what} is {found} and not {right}")) }
}

fn formula(program: &Program, sheet: &IDispatch, at: &str, is: &str) -> Result<IDispatch> {
    let range = program.range(sheet, at)?;
    program.put("Range", &range, "Formula", text(is))?;
    Ok(range)
}

fn workbooks(program: &mut Program, round: u64) -> Result<()> {
    program.doing("making a workbook");
    let book = workbook(program)?;
    let sheet = first_sheet(program, &book)?;
    program.fill(&sheet, 20, 5, round as f64)?;
    let sum = formula(program, &sheet, "G1", "=SUM(A1:A20)-SUM(A1:A20)+A1")?;
    program.wait_for(2)?;
    expect("G1", program.number(&sum)?, round as f64)?;
    close(program, book)
}

fn contents(program: &Program, sheet: &IDispatch) -> Result<()> {
    let data = program.fill(sheet, 200, 6, 1.0)?;
    formula(program, sheet, "H1:H200", "=SUM(A1:F1)*2")?;
    let bold = program.of("Range", &program.range(sheet, "A1:F1")?, "Font", vec![])?;
    program.put("Font", &bold, "Bold", VARIANT::from(true))?;
    let fill = program.of("Range", &program.range(sheet, "A2:C40")?, "Interior", vec![])?;
    program.put("Interior", &fill, "Color", VARIANT::from(0x00cc_eeff))?;
    add_chart(program, sheet, &program.range(sheet, "A1:B20")?)?;
    drop(data);
    Ok(())
}

fn add_chart(program: &Program, sheet: &IDispatch, source: &IDispatch) -> Result<IDispatch> {
    let charts = program.of("Worksheet", sheet, "ChartObjects", vec![])?;
    let place = [420.0, 20.0, 300.0, 200.0].map(VARIANT::from).to_vec();
    let frame = program.of("ChartObjects", &charts, "Add", place)?;
    let chart = program.of("ChartObject", &frame, "Chart", vec![])?;
    program.call("Chart", &chart, "SetSourceData", vec![VARIANT::from(source.clone())])?;
    Ok(frame)
}

fn rich(program: &mut Program) -> Result<()> {
    nothing(program)?;
    contents(program, &program.top("ActiveSheet")?)
}

fn rich_file(program: &Program) -> PathBuf {
    program.folder.join("files").join("rich.xlsx")
}

fn a_file(program: &mut Program) -> Result<()> {
    nothing(program)?;
    let book = workbook(program)?;
    let sheet = first_sheet(program, &book)?;
    contents(program, &sheet)?;
    let area = program.range(&sheet, "J1:K4")?;
    program.put("Range", &area, "Value2", VARIANT::from(3.0))?;
    let tables = program.of("Worksheet", &sheet, "ListObjects", vec![])?;
    program.call("ListObjects", &tables, "Add", vec![VARIANT::from(1), VARIANT::from(area)])?;
    program.wait_for(2)?;
    program.call("Workbook", &book, "SaveAs", vec![text(&rich_file(program).to_string_lossy()), VARIANT::from(51)])?;
    close(program, book)
}

fn files(program: &mut Program, _: u64) -> Result<()> {
    let path = rich_file(program);
    let book = open(program, &path)?;
    let cell = program.range(&first_sheet(program, &book)?, "H1")?;
    expect("H1", program.number(&cell)?, 23.1)?;
    close(program, book)
}

fn sheets(program: &mut Program, round: u64) -> Result<()> {
    program.doing("adding and deleting a worksheet");
    let first = program.top("ActiveSheet")?;
    let all = program.top("Worksheets")?;
    let added = program.of("Sheets", &all, "Add", vec![])?;
    program.put("Worksheet", &added, "Name", text("Passing"))?;
    program.fill(&added, 50, 5, round as f64)?;
    let reads = formula(program, &first, "C1", "=Passing!A1")?;
    expect("C1", program.number(&reads)?, round as f64)?;
    program.page()?.drawn()?;
    program.call("Range", &reads, "ClearContents", vec![])?;
    program.call("Worksheet", &added, "Delete", vec![])?;
    program.page()?.drawn()
}

fn large_data(program: &mut Program, round: u64) -> Result<()> {
    program.doing("writing 200,000 numbers");
    let sheet = program.top("ActiveSheet")?;
    let data = program.fill(&sheet, 20_000, 10, round as f64)?;
    program.doing("calculating 20,000 formulas");
    let formulas = formula(program, &sheet, "L1:L20000", "=A1*2-B1")?;
    let sum = formula(program, &sheet, "M1", "=L1+SUM(L1:L20000)-SUM(L1:L20000)")?;
    let found = program.number(&sum)?;
    if (found - (round as f64 - 0.37)).abs() > 1e-3 {
        return Err(format!("M1 is {found} in round {round}"));
    }
    program.page()?.drawn()?;
    program.doing("clearing 220,000 cells");
    for range in [data, formulas, sum] {
        program.call("Range", &range, "Clear", vec![])?;
    }
    program.page()?.drawn()
}

fn formulas(program: &mut Program) -> Result<()> {
    nothing(program)?;
    let sheet = program.top("ActiveSheet")?;
    program.fill(&sheet, 5000, 12, 1.0)?;
    formula(program, &sheet, "N1", "=1")?;
    formula(program, &sheet, "O1:O5000", "=A1*0+$N$1").map(drop)
}

fn recalculation(program: &mut Program, round: u64) -> Result<()> {
    program.doing("calculating");
    let sheet = program.top("ActiveSheet")?;
    program.put("Range", &program.range(&sheet, "N1")?, "Value2", VARIANT::from(round as f64))?;
    expect("O5000", program.number(&program.range(&sheet, "O5000")?)?, round as f64)?;
    program.page()?.drawn()
}

fn save(program: &mut Program, _: u64) -> Result<()> {
    program.doing("saving a copy");
    let path = program.folder.join("files").join("copy.xlsx");
    program.call("Workbook", &program.top("ActiveWorkbook")?, "SaveCopyAs", vec![text(&path.to_string_lossy())])?;
    std::fs::remove_file(&path).map_err(|why| format!("the saved copy: {why}"))
}

fn charts(program: &mut Program, _: u64) -> Result<()> {
    program.doing("drawing a chart");
    let sheet = program.top("ActiveSheet")?;
    let frame = add_chart(program, &sheet, &program.range(&sheet, "A1:C30")?)?;
    let shapes = program.of("Worksheet", &sheet, "Shapes", vec![])?;
    let mut shape = vec![VARIANT::from(1)];
    shape.extend([60.0, 60.0, 120.0, 80.0].map(VARIANT::from));
    let shape = program.of("Shapes", &shapes, "AddShape", shape)?;
    program.page()?.drawn()?;
    program.call("ChartObject", &frame, "Delete", vec![])?;
    program.call("Shape", &shape, "Delete", vec![])?;
    program.page()?.drawn()
}

fn typing(program: &mut Program, round: u64) -> Result<()> {
    program.doing("typing");
    let number = round % 900 + 100;
    let page = program.page()?;
    page.press("[data-cell=C3]")?;
    page.write(&number.to_string())?;
    page.key("Enter", "Enter", 13, 0)?;
    page.until("the typed number", &format!("document.querySelector('[data-cell=C3]')?.textContent.trim() === '{number}'"), 20)?;
    page.key("z", "KeyZ", 90, 2)?;
    page.until("the cell empty again", "document.querySelector('[data-cell=C3]')?.textContent.trim() === ''", 20)
}

fn scrolling(program: &mut Program, _: u64) -> Result<()> {
    program.doing("scrolling");
    let page = program.page()?;
    for down in [6000.0, -6000.0] {
        for _ in 0..10 {
            page.wheel(500.0, 500.0, down, 0.0)?;
            page.drawn()?;
        }
    }
    page.until("row 1 again", "document.querySelector('[data-cell=A1]')", 20)
}

const VIEWS: &str = "[data-dnacalc=view-menu] [data-node='views']";

fn views(program: &mut Program, _: u64) -> Result<()> {
    program.doing("switching views");
    let page = program.page()?;
    let listed = "[...document.querySelectorAll('[data-node]')].filter(e => e.getClientRects().length && /^views\\.(map|board|notebook|whatif|what-if|inspector|classic)$/.test(e.dataset.node)).map(e => e.dataset.node)";
    page.press(VIEWS)?;
    page.until("the menu of views", &format!("({listed}).length > 1"), 20)?;
    let mut all: Vec<String> = serde_json::from_value(page.script(listed)?).map_err(|why| why.to_string())?;
    // Back to the worksheet at the end.
    all.sort_by_key(|view| view == "views.classic");
    for (at, view) in all.iter().enumerate() {
        if at > 0 {
            page.press(VIEWS)?;
        }
        page.press(&format!("[data-node='{view}']"))?;
        page.drawn()?;
        std::thread::sleep(Duration::from_millis(150));
    }
    page.until("the worksheet again", "document.querySelector('[data-cell=A1]')?.getClientRects().length", 20)
}

fn dialogs(program: &mut Program, _: u64) -> Result<()> {
    program.doing("opening a dialog");
    let page = program.page()?;
    page.press("[data-cell=C3]")?;
    page.key("1", "Digit1", 49, 2)?;
    page.until("Format Cells", "document.querySelector(\"[data-dialog][data-dialog-ready='true']\")", 20)?;
    page.drawn()?;
    escape(page)
}

fn escape(page: &mut Page) -> Result<()> {
    page.key("Escape", "Escape", 27, 0)?;
    page.until("the dialog closed", "!document.querySelector('[data-dialog]')", 20)
}

fn window(program: &mut Program, round: u64) -> Result<()> {
    program.doing("changing the window");
    for step in [0, 90, 180] {
        program.resize(900 + step, 650 + step / 2)?;
        program.page()?.drawn()?;
    }
    if round % 5 == 0 {
        program.minimize(true)?;
        std::thread::sleep(Duration::from_millis(150));
        program.minimize(false)?;
        std::thread::sleep(Duration::from_millis(150));
    }
    program.resize(1280, 900)?;
    program.page()?.drawn()
}

fn live_data(program: &mut Program, round: u64) -> Result<()> {
    program.doing("live data");
    let sheet = program.top("ActiveSheet")?;
    let clocks = formula(program, &sheet, "D1:D10", &format!("=RTD(\"DnaCalc.Clock\",,\"run{round}-\"&ROW(),\"tick\",20,TRUE,0,0)"))?;
    let last = program.range(&sheet, "D10")?;
    ticks(program, &last)?;
    program.call("Range", &clocks, "ClearContents", vec![])?;
    program.page()?.drawn()
}

/// Waits until the cell has counted to 3 at least.
fn ticks(program: &Program, cell: &IDispatch) -> Result<()> {
    for _ in 0..600 {
        if program.number(cell).is_ok_and(|ticks| ticks >= 3.0) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err("the live cell does not tick".into())
}

const MACRO_BOOK: &[u8] = include_bytes!("../../../apps/dna-calc-preview/tests/fixtures/chart-button.xlsm");

fn macro_path(program: &Program) -> Result<PathBuf> {
    let path = program.folder.join("files").join("chart-button.xlsm");
    if !path.exists() {
        std::fs::write(&path, MACRO_BOOK).map_err(|why| why.to_string())?;
    }
    Ok(path)
}

fn run_macro(program: &Program) -> Result<()> {
    program.doing("running a macro");
    let application = program.application()?;
    program.call("Application", &application, "Run", vec![text("'chart-button.xlsm'!ShowNextRegion")]).map(drop)
}

fn macro_file(program: &mut Program) -> Result<()> {
    nothing(program)?;
    let path = macro_path(program)?;
    open(program, &path)?;
    Ok(())
}

fn macros(program: &mut Program, _: u64) -> Result<()> {
    for _ in 0..5 {
        run_macro(program)?;
        program.page()?.drawn()?;
    }
    Ok(())
}

fn macro_files(program: &mut Program, _: u64) -> Result<()> {
    let path = macro_path(program)?;
    let book = open(program, &path)?;
    run_macro(program)?;
    close(program, book)
}

fn com_client(program: &mut Program, _: u64) -> Result<()> {
    program.doing("reading cells one by one");
    let sheet = program.top("ActiveSheet")?;
    for row in 1..=200 {
        let cell = program.of("Worksheet", &sheet, "Range", vec![text(&format!("A{row}"))])?;
        program.number(&cell)?;
    }
    Ok(())
}

/// Whether the Add-ins window says `state` of the add-in of this run. A computer can have others.
fn listed(name: &str, state: &str) -> String {
    format!("document.querySelector('[data-add-in=\"{name}\"][data-state={state}]')")
}

const LOAD: &str = "[data-dnacalc=add-in-load]";

/// The Add-ins window stays open: COM reaches the workbook behind it.
fn addin_window(program: &mut Program) -> Result<()> {
    nothing(program)?;
    program.doing("opening the Add-ins window");
    let name = program.addin.clone();
    let page = program.page()?;
    page.press("[data-command='file.page']")?;
    page.press("[data-dnacalc=file-page] [data-command='file.options']")?;
    page.press("[data-dnacalc=file-page] [data-command='classic.add-ins']")?;
    page.until("the add-in in the Add-ins window", &listed(&name, "Loaded"), 90)
}

fn load(program: &mut Program, loaded: bool) -> Result<()> {
    program.doing(if loaded { "loading an add-in" } else { "unloading an add-in" });
    let state = if loaded { "Loaded" } else { "NotLoaded" };
    let name = program.addin.clone();
    let page = program.page()?;
    page.press(LOAD)?;
    page.until(&format!("the add-in {state}"), &listed(&name, state), 60)
}

fn native_addin(program: &mut Program, _: u64) -> Result<()> {
    let sheet = program.top("ActiveSheet")?;
    let call = formula(program, &sheet, "B2", "=SUM(DnaColourParts(\"#102030\"))*0+LEN(DnaSparkline(A1:A4))*0+7")?;
    expect("B2", program.number(&call)?, 7.0)?;
    program.call("Range", &call, "ClearContents", vec![])?;
    load(program, false)?;
    load(program, true)
}

fn dotnet_addin(program: &mut Program, round: u64) -> Result<()> {
    program.doing("the add-in's functions");
    let sheet = program.top("ActiveSheet")?;
    let call = formula(program, &sheet, "B2", "=LongRunTwice(21)")?;
    let live = formula(program, &sheet, "B3:B7", &format!("=LongRunTicks(\"t{round}-\"&ROW())"))?;
    ticks(program, &program.range(&sheet, "B7")?)?;
    expect("B2", program.number(&call)?, 42.0)?;
    for range in [call, live] {
        program.call("Range", &range, "ClearContents", vec![])?;
    }
    load(program, false)?;
    load(program, true)
}

fn everything_ready(program: &mut Program) -> Result<()> {
    a_file(program)?;
    rich(program)
}

/// Each step finds the first workbook as the one before it did.
fn everything(program: &mut Program, round: u64) -> Result<()> {
    let steps: [Step; 14] = [
        workbooks, files, sheets, recalculation_of_rich, save, charts, typing_away, scrolling, views, dialogs, window, live_data, macro_files, com_client,
    ];
    steps.iter().try_for_each(|step| step(program, round))?;
    if round % 4 == 0 { large_sheet(program, round) } else { Ok(()) }
}

fn recalculation_of_rich(program: &mut Program, round: u64) -> Result<()> {
    let sheet = program.top("ActiveSheet")?;
    program.put("Range", &program.range(&sheet, "A1")?, "Value2", VARIANT::from(round as f64))?;
    program.page()?.drawn()
}

fn typing_away(program: &mut Program, round: u64) -> Result<()> {
    program.call("Range", &program.range(&program.top("ActiveSheet")?, "C3")?, "ClearContents", vec![])?;
    // As a person waits: a change from outside that arrives after the first key ends the edit.
    program.page()?.until("C3 empty", "document.querySelector('[data-cell=C3]')?.textContent.trim() === ''", 20)?;
    typing(program, round)
}

/// The large data on a sheet of its own, which then goes.
fn large_sheet(program: &mut Program, round: u64) -> Result<()> {
    let all = program.top("Worksheets")?;
    let added = program.of("Sheets", &all, "Add", vec![])?;
    large_data(program, round)?;
    program.call("Worksheet", &added, "Delete", vec![]).map(drop)
}
