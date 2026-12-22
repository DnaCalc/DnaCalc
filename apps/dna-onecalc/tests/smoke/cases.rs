//! Browser smoke definitions consumed by xtask; not a standalone test target.
use super::*;

/// WebDriver's code for F1.
const F1: &str = "\u{E031}";
/// WebDriver's code for F9: Calculate Now in the formula with nothing selected (dc-scfr4).
const F9: &str = "\u{E039}";

/// DNA OneCalc's original case order; ONECALC_GROUPS marks fresh-page boundaries.
/// The formulas group starts with A1 = 1.5, A2 = 2, B1 = hello, B2 = TRUE, A3 blank.
pub(crate) const ONECALC_CASES: &[Case] = &[
    Case {
        name: "the page loads with the surface and an empty formula",
        actions: &[
            Action::Grid("A1", "1.5"),
            Action::Grid("A2", "2"),
            Action::Grid("B1", "hello"),
            Action::Grid("B2", "TRUE"),
        ],
        checks: &[
            Check::Text("result", "no formula"),
            Check::Text("formula-cell-status", "Sheet1!H1"),
        ],
    },
    Case {
        name: "arithmetic: =1+2 is the number 3",
        actions: &[Action::Formula("=1+2")],
        checks: &[
            Check::Text("result", "number 3"),
            Check::Text("result-type", "number"),
            Check::Text("result-value", "3"),
            Check::Starts(
                "provenance",
                "calculated in Sheet1!H1 by calc-fml's evaluator with calc-func's functions; no cells read",
            ),
            Check::Items("diagnostics", &[]),
        ],
    },
    Case {
        name: "a grid range with a blank cell: =SUM(A1:A3) is 3.5",
        actions: &[Action::Formula("=SUM(A1:A3)")],
        checks: &[
            Check::Text("result", "number 3.5"),
            Check::Items(
                "reads",
                &["Sheet1!A1:A3: Sheet1!A1 = number 1.5; Sheet1!A2 = number 2; Sheet1!A3 blank"],
            ),
            Check::Starts("provenance", "calculated in Sheet1!H1"),
            Check::Highlighted("function", "SUM"),
        ],
    },
    Case {
        name: "text from the grid: =B1&\" world\"",
        actions: &[Action::Formula("=B1&\" world\"")],
        checks: &[
            Check::Text("result-type", "text"),
            Check::Text("result-value", "hello world"),
        ],
    },
    Case {
        name: "a logical from the grid: =IF(B2,A1*10,0) is 15",
        actions: &[Action::Formula("=IF(B2,A1*10,0)")],
        checks: &[Check::Text("result", "number 15")],
    },
    Case {
        name: "an array constant times 10 is a 2 x 2 grid",
        actions: &[Action::Formula("={1,2;3,4}*10")],
        checks: &[
            Check::Text("result-type", "array"),
            Check::Starts("result-shape", "2 x 2 array"),
            Check::Array(&[&["10", "20"], &["30", "40"]]),
        ],
    },
    Case {
        name: "a grid range lifted: =A1:A2*2 is a 2 x 1 grid",
        actions: &[Action::Formula("=A1:A2*2")],
        checks: &[Check::Array(&[&["3"], &["4"]])],
    },
    Case {
        name: "an error value: =1/0 is #DIV/0!, shown with its meaning",
        actions: &[Action::Formula("=1/0")],
        checks: &[
            Check::Text("result-type", "error"),
            Check::Text("result-value", "#DIV/0!"),
            Check::Text("result-error", "division by zero"),
        ],
    },
    Case {
        name: "a syntax error is a diagnostic and no value",
        actions: &[Action::Formula("=A1*")],
        checks: &[
            Check::Text("result", "not calculated"),
            Check::Text("result-type", "no value"),
            Check::Contains("diagnostics", "syntax at 4..4: "),
        ],
    },
    Case {
        name: "the complete user-function registry gives an unknown name #NAME?",
        actions: &[Action::Formula("=NOSUCH(1)")],
        checks: &[
            Check::Text("result", "error #NAME?"),
            Check::Text("result-value", "#NAME?"),
            Check::Items("diagnostics", &[]),
        ],
    },
    Case {
        name: "completion: =SUM lists SUM first; Tab accepts it with its parenthesis",
        actions: &[Action::Formula("=SUM")],
        checks: &[
            Check::Text("completion-label", "SUM"),
            Check::Text("help-name", "SUM"),
        ],
    },
    Case {
        name: "completion accepted: signature help marks the first argument",
        actions: &[Action::Keys("formula", TAB)],
        checks: &[
            Check::Value("formula", "=SUM("),
            Check::Absent("completions"),
            Check::Text("active-parameter", "number1"),
            Check::Text("signature", "SUM(number1, [number2], ...)"),
            Check::Text("help-name", "SUM"),
            Check::Text("help-description", "Total of the numbers"),
            Check::Text(
                "help-source",
                "Microsoft's article: Read on support.microsoft.com",
            ),
        ],
    },
    Case {
        name: "the arguments typed after completion calculate",
        actions: &[Action::Keys("formula", "A1:A2,10)")],
        checks: &[
            Check::Value("formula", "=SUM(A1:A2,10)"),
            Check::Text("result", "number 13.5"),
        ],
    },
    Case {
        name: "signature help follows the argument the caret is in",
        actions: &[Action::Formula("=ROUND(A1,")],
        checks: &[
            Check::Text("active-parameter", "num_digits"),
            Check::Text("help-name", "ROUND"),
        ],
    },
    Case {
        name: "a number shows as a cell shows it, with the exact decimal beside",
        actions: &[Action::Formula("=0.1+0.2")],
        checks: &[
            Check::Text("result-value", "0.3"),
            Check::Text("result-exact", " exactly 0.30000000000000004"),
        ],
    },
    Case {
        name: "a date function reads the 1900 date system: =DATE(2024,1,31) is 45322",
        actions: &[Action::Formula("=DATE(2024,1,31)")],
        checks: &[Check::Text("result", "number 45322")],
    },
    Case {
        name: "a number format reads the en-US profile: =TEXT(1234.5,\"#,##0.00\")",
        actions: &[Action::Formula("=TEXT(1234.5,\"#,##0.00\")")],
        checks: &[Check::Text("result", "text \"1,234.50\"")],
    },
    Case {
        name: "NOW reads the browser's clock: =NOW()>45000 is TRUE",
        actions: &[Action::Formula("=NOW()>45000")],
        checks: &[Check::Text("result", "logical TRUE")],
    },
    Case {
        name: "Ctrl+Shift+Enter enters the legacy array form, which takes one value: ={1,2;3,4}*10 is 10, shown as {=...}",
        actions: &[
            Action::Formula("={1,2;3,4}*10"),
            Action::Keys("formula", CTRL_SHIFT_ENTER),
        ],
        checks: &[
            Check::Text("result", "number 10"),
            Check::Text("array-formula", "{={1,2;3,4}*10}"),
            Check::Rendered("array-formula", true),
        ],
    },
    Case {
        name: "editing the formula leaves the legacy form: the same text is a 2 x 2 array again",
        actions: &[Action::Formula("={1,2;3,4}*10")],
        checks: &[
            Check::Array(&[&["10", "20"], &["30", "40"]]),
            Check::Rendered("array-formula", false),
        ],
    },
    Case {
        name: "there is no form or numeric-mode selector on the page",
        actions: &[],
        checks: &[
            Check::Absent("[data-onecalc=formula-form]"),
            Check::Absent("[data-onecalc=numeric-mode]"),
        ],
    },
    Case {
        name: "the function list finds ROUND by name and MROUND too",
        actions: &[
            Action::Formula("=1+"),
            Action::Into("function-filter", "round"),
        ],
        checks: &[
            Check::Contains("functions", "ROUND(number, num_digits)"),
            Check::Contains("functions", "MROUND(number, multiple)"),
        ],
    },
    Case {
        name: "a click in the function list inserts the call at the caret",
        actions: &[Action::Click(
            "[data-onecalc=\"function-entry\"][data-name=\"ROUND\"]",
        )],
        checks: &[
            Check::Value("formula", "=1+ROUND("),
            Check::Text("active-parameter", "number"),
            Check::Text("help-name", "ROUND"),
        ],
    },
    Case {
        name: "Escape dismisses the completion list",
        actions: &[Action::Formula("=AVER"), Action::Keys("formula", ESCAPE)],
        checks: &[
            Check::Absent("completions"),
            Check::Value("formula", "=AVER"),
        ],
    },
    // dc-xib: Strand's themes and a narrow screen.
    Case {
        name: "the theme switch shows the dark theme on the workbench",
        actions: &[Action::Choose("theme", "cockpit-dark")],
        checks: &[Check::Computed(
            "surface",
            "background-color:#1A262B;color:#E2ECEF",
        )],
    },
    Case {
        name: "high contrast, then the system's theme",
        actions: &[
            Action::Choose("theme", "high-contrast"),
            Action::Wait(Check::Computed("surface", "background-color:#FFFFFF")),
            Action::Wait(Check::Computed(
                "[class~=\"oc-head\"]",
                "background-color:#0A171C",
            )),
            Action::Choose("theme", ""),
        ],
        checks: &[
            Check::Absent("[data-dna-theme]"),
            Check::Computed("surface", "background-color:var(--dna-paper)"),
        ],
    },
    Case {
        name: "on a 500-pixel screen (the narrowest a desktop Firefox window goes) the page fits its width",
        actions: &[Action::Window(500, 844)],
        checks: &[
            Check::Narrow(500),
            Check::Fits,
            Check::Text("formula-cell-status", "Sheet1!H1"),
        ],
    },
    Case {
        name: "back on a wide screen",
        actions: &[Action::Window(1280, 1000)],
        checks: &[Check::Fits],
    },
    // dc-snz.3: the shipped page uses the same registry and bounded interpreter as the controller.
    Case {
        name: "load a VBA module and evaluate Module1.Add2(A1,2)",
        actions: &[
            Action::Click("vba-tools"),
            Action::Grid("A1", "40"),
            Action::Click("[data-onecalc=\"vba-load\"]"),
            Action::Formula("=Module1.Add2(A1,2)"),
        ],
        checks: &[
            Check::Text("result", "number 42"),
            Check::Starts("vba-status", "Loaded:"),
            Check::Items("diagnostics", &[]),
        ],
    },
    Case {
        name: "reload the VBA module and replace its code",
        actions: &[
            Action::Into(
                "vba-source",
                "Public Function Add2(a, b)\n Add2 = a + b + 10\nEnd Function\n",
            ),
            Action::Click("[data-onecalc=\"vba-load\"]"),
        ],
        checks: &[Check::Text("result", "number 52")],
    },
    Case {
        name: "an infinite VBA loop stops with a worksheet error and diagnostic",
        actions: &[
            Action::Into(
                "vba-source",
                "Public Function Spin()\n On Error Resume Next\n Do\n Loop\nEnd Function\n",
            ),
            Action::Click("[data-onecalc=\"vba-load\"]"),
            Action::Formula("=Spin()"),
        ],
        checks: &[
            Check::Text("result-value", "#VALUE!"),
            Check::Contains("diagnostics", "SPIN: execution budget"),
        ],
    },
    Case {
        name: "unloading a VBA module removes its functions",
        actions: &[Action::Click("[data-onecalc=\"vba-clear\"]")],
        checks: &[
            Check::Text("result-value", "#NAME?"),
            Check::Text("vba-status", "No VBA module loaded."),
        ],
    },
    // The files group runs in the browsers and in the desktop exe's WebView2: a file reaches the
    // session through the page (the file input, as a drop does) and the link answers.
    Case {
        name: "files: a session workbook opens through the page: formula, calculation and file state",
        actions: &[
            Action::WriteSession("opened.xlsx", "SUM(1,2)+3"),
            Action::OpenDetails("file-controls"),
            Action::UploadDownload("opened.xlsx"),
            Action::Wait(Check::Text("result-state", "Calculated")),
        ],
        checks: &[
            Check::Value("formula", "=SUM(1,2)+3"),
            Check::Text("result", "number 6"),
            Check::Starts("file-status", "Opened opened.xlsx"),
            Check::Text("file-state", "Unchanged since opened or saved"),
        ],
    },
    Case {
        name: "files: opening over unsaved changes asks, and Escape keeps them",
        actions: &[
            Action::Formula("=1/0"),
            Action::WriteSession("second.xlsx", "LEN(\"abc\")"),
            Action::UploadDownload("second.xlsx"),
            Action::Wait(Check::Role("file-dialog", "dialog")),
            Action::Wait(Check::Rendered("file-dialog", true)),
            Action::Keys("file-keep", ESCAPE),
        ],
        checks: &[
            Check::Value("formula", "=1/0"),
            Check::Text("result-value", "#DIV/0!"),
            Check::Text("file-state", "Unsaved changes"),
        ],
    },
    Case {
        name: "files: Replace opens the file over the unsaved changes",
        actions: &[
            Action::UploadDownload("second.xlsx"),
            Action::Wait(Check::Rendered("file-dialog", true)),
            Action::Click("file-replace"),
        ],
        checks: &[
            Check::Value("formula", "=LEN(\"abc\")"),
            Check::Text("result", "number 3"),
            Check::Text("file-state", "Unchanged since opened or saved"),
        ],
    },
    Case {
        name: "files: a file outside the constraints is refused with the offer to open it in DNA Calc, and nothing changes",
        actions: &[
            Action::WriteDownload("not-a-session.txt", b"this is not a workbook"),
            Action::UploadDownload("not-a-session.txt"),
        ],
        checks: &[
            Check::Starts(
                "file-status",
                "This file is outside what a Formula Explorer session holds:",
            ),
            Check::TextContains("file-status", "Open in DNA Calc."),
            Check::Value("formula", "=LEN(\"abc\")"),
            Check::Text("result", "number 3"),
            Check::Absent("[data-onecalc=file-dialog][open]"),
        ],
    },
    Case {
        name: "sessions: replacing unsaved changes asks and Escape preserves them",
        actions: &[
            Action::OpenDetails("file-controls"),
            Action::Click("file-new"),
            Action::Wait(Check::Role("file-dialog", "dialog")),
            Action::Keys("file-keep", ESCAPE),
        ],
        checks: &[
            Check::Value("formula", "=Spin()"),
            Check::Focused("formula"),
            Check::Text("file-state", "Unsaved changes"),
        ],
    },
    Case {
        name: "workbench: a blank session offers a working SUM example with blank A3",
        actions: &[
            Action::Click("file-new"),
            Action::Click("file-replace"),
            Action::Wait(Check::Text("result-state", "Ready")),
            Action::Click("try-example"),
        ],
        checks: &[
            Check::Text("result-value", "3.5"),
            Check::Text("result-state", "Calculated"),
            Check::Value("[data-onecalc=grid-cell][data-cell=A3]", ""),
            Check::Absent("[data-onecalc=result-details][open]"),
            Check::Count(
                "[data-onecalc=primary-result] [data-onecalc=result-value]",
                1,
            ),
            Check::Reachable("result-value"),
        ],
    },
    Case {
        name: "workbench: format and locale controls render the real calculation through the shared formatter",
        actions: &[
            Action::Click("format-tools"),
            Action::Choose("locale", "de-DE"),
            Action::Into("number-format", "0,00"),
        ],
        checks: &[
            Check::Text("result-value", "3,50"),
            Check::Text("result", "number 3.5"),
            Check::Text("format-note", ""),
            Check::Text("file-state", "Unsaved changes"),
        ],
    },
    Case {
        name: "sessions: Save starts a real .xlsx download that the codec reads as the session, and records its snapshot",
        actions: &[Action::ClearDownloads, Action::Click("file-save")],
        checks: &[
            Check::Starts("file-status", "Download started: onecalc-session.xlsx."),
            Check::Text("file-state", "Unchanged since opened or saved"),
            Check::DownloadedSession("onecalc-session.xlsx", "/formula", "SUM(A1:A3)"),
            Check::DownloadedSession("onecalc-session.xlsx", "/sheet", "Sheet1"),
            Check::DownloadedSession("onecalc-session.xlsx", "/cell/A1", "1.5"),
            Check::DownloadedSession("onecalc-session.xlsx", "/cell/A2", "2"),
            Check::DownloadedSession("onecalc-session.xlsx", "/cell/A3", ""),
            Check::DownloadedSession("onecalc-session.xlsx", "/locale", "de-DE"),
            Check::DownloadedSession("onecalc-session.xlsx", "/number-format", "0,00"),
        ],
    },
    Case {
        name: "workbench: a worksheet error is a calculated error with its meaning",
        actions: &[Action::Formula("=1/0")],
        checks: &[
            Check::Text("result-state", "Worksheet error"),
            Check::Text("result-value", "#DIV/0!"),
            Check::Text("result-error", "division by zero"),
            Check::Text("file-state", "Unsaved changes"),
        ],
    },
    Case {
        name: "sessions: opening a file waits before discarding a changed formula",
        actions: &[
            Action::UploadDownload("onecalc-session.xlsx"),
            Action::Wait(Check::Role("file-dialog", "dialog")),
            Action::Wait(Check::Rendered("file-dialog", true)),
            Action::Click("file-keep"),
        ],
        checks: &[
            Check::Value("formula", "=1/0"),
            Check::Text("result-value", "#DIV/0!"),
        ],
    },
    Case {
        name: "sessions: opening the file restores grid constants, formula, locale and format and recalculates",
        actions: &[
            Action::UploadDownload("onecalc-session.xlsx"),
            Action::Wait(Check::Rendered("file-dialog", true)),
            Action::Click("file-replace"),
        ],
        checks: &[
            Check::Value("formula", "=SUM(A1:A3)"),
            Check::Value("locale", "de-DE"),
            Check::Value("number-format", "0,00"),
            Check::Value("[data-onecalc=grid-cell][data-cell=A1]", "1.5"),
            Check::Text("result-value", "3,50"),
            Check::Text("result-state", "Calculated"),
            Check::Text("file-state", "Unchanged since opened or saved"),
            Check::Starts("file-status", "Opened onecalc-session.xlsx"),
        ],
    },
    Case {
        name: "sessions: the formula's cell is saved with the file and restored from it",
        actions: &[
            Action::Into("formula-cell", "C7"),
            Action::ClearDownloads,
            Action::Click("file-save"),
            Action::Into("formula-cell", "B9"),
            Action::UploadDownload("onecalc-session.xlsx"),
            Action::Wait(Check::Rendered("file-dialog", true)),
            Action::Click("file-replace"),
        ],
        checks: &[
            Check::Value("formula-cell", "C7"),
            Check::Text("formula-cell-status", "Sheet1!C7"),
            Check::Text("file-state", "Unchanged since opened or saved"),
        ],
    },
    Case {
        name: "sessions: an invalid formula-cell draft keeps the effective anchor, and the file keeps it",
        actions: &[
            Action::Into("formula-cell", "invalid!"),
            Action::ClearDownloads,
            Action::Click("file-save"),
            Action::UploadDownload("onecalc-session.xlsx"),
            Action::Wait(Check::Value("formula-cell", "C7")),
        ],
        checks: &[
            Check::Value("formula-cell", "C7"),
            Check::Text("formula-cell-status", "Sheet1!C7"),
            Check::Text("result-value", "3,50"),
        ],
    },
    Case {
        name: "workbench: the array example uses the shared bounded result window",
        actions: &[
            Action::OpenDetails("file-controls"),
            Action::Click("example-array"),
        ],
        checks: &[
            Check::Array(&[&["1", "2"], &["3", "4"], &["5", "6"]]),
            Check::Text("result-state", "Calculated"),
        ],
    },
    Case {
        name: "workbench: the LAMBDA example executes with shared formula assistance",
        actions: &[
            Action::Click("example-lambda"),
            Action::Click("file-replace"),
        ],
        checks: &[
            Check::Text("result-value", "42"),
            Check::Text("result-state", "Calculated"),
            Check::Highlighted("function", "LAMBDA"),
        ],
    },
    Case {
        name: "workbench: a missing input names the cell that needs a value",
        actions: &[
            Action::Click("example-missing"),
            Action::Click("file-replace"),
        ],
        checks: &[
            Check::Text("result-state", "Missing input"),
            Check::Contains("diagnostics", "missing input: Sheet1!Z99 has no input"),
        ],
    },
    Case {
        name: "workbench: unknown names or calls, missing input and other worksheet errors remain distinct",
        actions: &[Action::Formula("=NO_SUCH_ONECALC_FUNCTION()")],
        checks: &[
            Check::Text("result-state", "Unknown name or function"),
            Check::Text("result-value", "#NAME?"),
            Check::Text("result-error", "a name that is not recognised"),
        ],
    },
    Case {
        name: "workbench: phone layout keeps the primary result and inputs ahead of the catalogue",
        actions: &[
            Action::Formula("=A1*2"),
            Action::Grid("A1", "21"),
            Action::OpenDetails("file-controls"),
            Action::Window(390, 844),
            Action::Click("result-value"),
        ],
        checks: &[
            Check::Narrow(390),
            Check::Fits,
            Check::Reachable("primary-result"),
            Check::Before("grid", "functions"),
            Check::Text("result-value", "42"),
        ],
    },
    Case {
        name: "workbench: restore desktop after the phone case",
        actions: &[Action::Window(1280, 1000)],
        checks: &[Check::Fits],
    },
    Case {
        name: "evaluation context: ROW and COLUMN use the formula instance in C7",
        actions: &[
            Action::OpenDetails("file-controls"),
            Action::Into("formula-cell", "C7"),
            Action::Formula("=ROW()*100+COLUMN()"),
        ],
        checks: &[
            Check::Text("formula-cell-status", "Sheet1!C7"),
            Check::Text("result-value", "703"),
            Check::Starts("provenance", "calculated in Sheet1!C7"),
        ],
    },
    Case {
        name: "friendly functions: an opened session keeps the file's call spelling while showing the entry spelling",
        actions: &[
            Action::WriteSession("friendly.xlsx", "_xlfn.SEQUENCE(2,2)"),
            Action::OpenDetails("file-controls"),
            Action::UploadDownload("friendly.xlsx"),
            Action::Wait(Check::Text("result-state", "Calculated")),
        ],
        checks: &[
            Check::Value("formula", "=SEQUENCE(2,2)"),
            Check::Array(&[&["1", "2"], &["3", "4"]]),
            Check::Text("file-state", "Unchanged since opened or saved"),
        ],
    },
    Case {
        name: "friendly functions: an unchanged field saves the file's spelling",
        actions: &[
            Action::Click("formula"),
            Action::Click("file-status"),
            Action::ClearDownloads,
            Action::Click("file-save"),
        ],
        checks: &[
            Check::DownloadedSession("onecalc-session.xlsx", "/formula", "_xlfn.SEQUENCE(2,2)"),
            Check::DownloadedSession("onecalc-session.xlsx", "/array", "Dynamic"),
            Check::Value("formula", "=SEQUENCE(2,2)"),
            Check::Text("file-state", "Unchanged since opened or saved"),
        ],
    },
    Case {
        name: "friendly functions: editing and saving writes the new entry with the file's prefix and the actual calculation",
        actions: &[
            Action::Formula("=SEQUENCE(1,3)"),
            Action::ClearDownloads,
            Action::Click("file-save"),
        ],
        checks: &[
            Check::DownloadedSession("onecalc-session.xlsx", "/formula", "_xlfn.SEQUENCE(1,3)"),
            Check::Value("formula", "=SEQUENCE(1,3)"),
            Check::Array(&[&["1", "2", "3"]]),
            Check::Text("file-state", "Unchanged since opened or saved"),
        ],
    },
    Case {
        name: "completion repair: an edited function name retains its argument list",
        actions: &[
            Action::Formula("=SUMX(4,5)"),
            Action::Keys(
                "formula",
                "\u{E011}\u{E014}\u{E014}\u{E014}\u{E014}\u{E004}",
            ),
        ],
        checks: &[
            Check::Value("formula", "=SUM(4,5)"),
            Check::Text("active-parameter", "number1"),
            Check::Text("result", "number 9"),
        ],
    },
    Case {
        name: "completion repair: accepting an existing function keeps one opening parenthesis",
        actions: &[
            Action::Formula("=SUM(6,7)"),
            Action::Keys(
                "formula",
                "\u{E011}\u{E014}\u{E014}\u{E014}\u{E014}\u{E004}",
            ),
        ],
        checks: &[
            Check::Value("formula", "=SUM(6,7)"),
            Check::Text("active-parameter", "number1"),
            Check::Text("result", "number 13"),
        ],
    },
    // Milestone 3, formula work: completion over names, locals and registered functions, function
    // status, F9 on a part, the evaluation trace and point mode.
    Case {
        name: "completion: a LET name is offered in the body and accepted without a parenthesis",
        actions: &[Action::Formula("=LET(alpha,1,al")],
        checks: &[Check::Contains("completions", "alpha")],
    },
    Case {
        name: "completion accepted: the LET name replaces the prefix",
        actions: &[Action::Keys("formula", TAB)],
        checks: &[
            Check::Value("formula", "=LET(alpha,1,alpha"),
            Check::Absent("completions"),
        ],
    },
    Case {
        name: "completion: a LAMBDA parameter is offered in its body, not after the call",
        actions: &[Action::Formula("=LAMBDA(width,wi")],
        checks: &[Check::Contains("completions", "width")],
    },
    Case {
        name: "completion: a registered function is offered beside the catalogue's",
        actions: &[
            Action::Click("vba-tools"),
            Action::Click("[data-onecalc=\"vba-load\"]"),
            Action::Formula("=Module1.Ad"),
        ],
        checks: &[Check::Text("completion-label", "Module1.Add2")],
    },
    Case {
        name: "function status: a function DNA Calc calculates needs no status line (dc-404gp)",
        actions: &[Action::Formula("=SUM")],
        checks: &[
            Check::Text("help-arity", "SUM takes 1 to 255 arguments."),
            Check::Absent("help-status"),
        ],
    },
    Case {
        name: "function status: a function DNA Calc does not calculate says so in reader words (dc-404gp)",
        actions: &[Action::Formula("=CALL")],
        checks: &[Check::Starts("help-status", "DNA Calc does not calculate CALL yet")],
    },
    Case {
        name: "F9: the selected part is replaced by its value, selected, and the result follows",
        actions: &[
            Action::Formula("=SUM(1,2)+3"),
            Action::Keys(
                "formula",
                "\u{E011}\u{E014}\u{E008}\u{E014}\u{E014}\u{E014}\u{E014}\u{E014}\u{E014}\u{E014}\u{E014}\u{E000}\u{E039}",
            ),
        ],
        checks: &[
            Check::Value("formula", "=3+3"),
            Check::SelectedText("formula", "3"),
            Check::Text("result", "number 6"),
            Check::TextContains("part-status", "SUM(1,2) evaluated to 3"),
        ],
    },
    Case {
        name: "F9: Escape restores the formula and selects the part again",
        actions: &[Action::Keys("formula", ESCAPE)],
        checks: &[
            Check::Value("formula", "=SUM(1,2)+3"),
            Check::SelectedText("formula", "SUM(1,2)"),
            Check::Text("part-status", "Formula restored."),
            Check::Text("result", "number 6"),
        ],
    },
    Case {
        name: "F9: with nothing selected the page says to select a part, and the formula is unchanged",
        actions: &[
            Action::Formula("=1+1/0"),
            Action::Keys("formula", "\u{E039}"),
        ],
        checks: &[
            Check::Value("formula", "=1+1/0"),
            Check::TextContains("part-status", "Select the part"),
        ],
    },
    Case {
        name: "F9: a part inside LET sees the bindings before it",
        actions: &[
            Action::Formula("=LET(a,2,b,a*10,b+a)"),
            Action::Keys(
                "formula",
                "\u{E012}\u{E008}\u{E012}\u{E012}\u{E012}\u{E000}\u{E039}",
            ),
        ],
        checks: &[
            Check::Value("formula", "=LET(a,2,b,a*10,22)"),
            Check::Text("result", "number 22"),
        ],
    },
    Case {
        name: "trace: every part of the formula is a step, innermost first, with its value",
        actions: &[
            Action::Grid("A1", "1.5"),
            Action::Grid("A2", "2"),
            Action::Formula("=SUM(A1:A2)*2"),
            Action::Click("trace-start"),
        ],
        checks: &[
            Check::Items(
                "trace-steps",
                &["A1:A2 = {1.5;2}", "SUM(A1:A2) = 3.5", "SUM(A1:A2)*2 = 7"],
            ),
            Check::Text("trace-status", "Step 1 of 3"),
            Check::Count("[data-onecalc=highlight] .oc-focus", 3),
        ],
    },
    Case {
        name: "trace: Next step moves the formula's highlight to the part and its value",
        actions: &[Action::Click("trace-next")],
        checks: &[
            Check::Text("trace-status", "Step 2 of 3"),
            Check::Count("[data-onecalc=highlight] .oc-trace-current", 0),
            Check::Count("[data-onecalc=trace-steps] .oc-trace-current", 1),
        ],
    },
    Case {
        name: "trace: editing the formula marks the trace stale",
        actions: &[Action::Formula("=1+2")],
        checks: &[
            Check::TextContains("trace-status", "changed since this trace"),
            Check::Count("[data-onecalc=trace-step]", 0),
            Check::Count("[data-onecalc=highlight] .oc-focus", 0),
        ],
    },
    Case {
        name: "point mode: arrow keys after = insert the cell next to the formula's cell, and keep moving it",
        actions: &[Action::Formula("="), Action::Keys("formula", "\u{E012}")],
        checks: &[
            Check::Value("formula", "=G1"),
            Check::Count("[data-onecalc=grid] td.oc-pointed", 1),
        ],
    },
    Case {
        name: "point mode: Down moves it, Shift+Down extends it to a range, and the grid marks the cells",
        actions: &[
            Action::Keys("formula", "\u{E015}"),
            Action::Keys("formula", "\u{E008}\u{E015}\u{E000}"),
        ],
        checks: &[
            Check::Value("formula", "=G2:G3"),
            Check::Count("[data-onecalc=grid] td.oc-pointed", 2),
        ],
    },
    Case {
        name: "point mode: typing an operator ends it, and a click on a grid cell then adds that cell",
        actions: &[
            Action::Keys("formula", "+"),
            Action::Click("[data-onecalc=grid-cell][data-cell=B3]"),
        ],
        checks: &[
            Check::Value("formula", "=G2:G3+B3"),
            Check::Focused("formula"),
            Check::Value("[data-onecalc=grid-cell][data-cell=B3]", ""),
        ],
    },
    Case {
        name: "point mode: a second click replaces the pointed cell, and Shift+click extends it",
        actions: &[Action::Click("[data-onecalc=grid-cell][data-cell=C2]")],
        checks: &[
            Check::Value("formula", "=G2:G3+C2"),
            Check::Count("[data-onecalc=grid] td.oc-pointed", 1),
        ],
    },
    Case {
        name: "point mode: a click on a cell where no reference belongs edits the cell",
        actions: &[
            Action::Formula("=1"),
            Action::Into("[data-onecalc=grid-cell][data-cell=A1]", "7"),
        ],
        checks: &[
            Check::Value("formula", "=1"),
            Check::Value("[data-onecalc=grid-cell][data-cell=A1]", "7"),
        ],
    },
    Case {
        name: "entry: a formula Excel refuses on entry is refused with the reason, and one it takes is not",
        actions: &[Action::Formula("=ABS(3)(1)")],
        checks: &[
            Check::Contains("diagnostics", "Excel refuses this formula at"),
            Check::Text("result", "not calculated"),
        ],
    },
    // Format picker and date system.
    Case {
        name: "format picker: choosing a format sets the format box and the result shows it",
        actions: &[
            Action::Formula("=1234.5678"),
            Action::Click("format-tools"),
            Action::Choose("format-picker", "#,##0.00"),
        ],
        checks: &[
            Check::Value("number-format", "#,##0.00"),
            Check::Text("result-value", "1,234.57"),
            Check::Value("format-picker", "#,##0.00"),
        ],
    },
    Case {
        name: "format picker: another locale offers its own separators",
        actions: &[Action::Choose("locale", "de-DE")],
        checks: &[Check::Value("format-picker", "custom")],
    },
    Case {
        name: "format picker: the German choice formats with its own separators; the date system moves the date",
        actions: &[
            Action::Choose("format-picker", "#.##0,00"),
            Action::Formula("=DATE(2024,1,31)"),
            Action::Choose("format-picker", "yyyy-mm-dd"),
            Action::Choose("date-system", "1904"),
        ],
        checks: &[
            Check::Value("number-format", "yyyy-mm-dd"),
            Check::Text("result", "number 43860"),
            Check::Text("result-value", "2024-01-31"),
            Check::Value("date-system", "1904"),
        ],
    },
    // A plain <f> in a file is the legacy form (implicit intersection).
    Case {
        name: "files: a plain formula of a file is the legacy form, shown without braces and calculated by implicit intersection",
        actions: &[
            Action::WritePlainSession("plain.xlsx", "A1:A2*2"),
            Action::OpenDetails("file-controls"),
            Action::UploadDownload("plain.xlsx"),
            Action::Wait(Check::Rendered("file-dialog", true)),
            Action::Click("file-replace"),
            Action::Wait(Check::Text("result-state", "Calculated")),
        ],
        checks: &[
            Check::Value("formula", "=A1:A2*2"),
            Check::Text("result", "number 6"),
            Check::Rendered("plain-formula", true),
            Check::Rendered("array-formula", false),
        ],
    },
    Case {
        name: "files: editing a plain file formula enters it in the dynamic form, which spills",
        actions: &[Action::Formula("=A1:A2*2")],
        checks: &[
            Check::Array(&[&["6"], &["8"]]),
            Check::Rendered("plain-formula", false),
        ],
    },
    Case {
        name: "format files: Save keeps the 1904 date system and the format in the workbook",
        actions: &[
            Action::Click("format-tools"),
            Action::Choose("date-system", "1904"),
            Action::Formula("=DATE(2024,1,31)"),
            Action::Into("number-format", "yyyy-mm-dd"),
            Action::OpenDetails("file-controls"),
            Action::ClearDownloads,
            Action::Click("file-save"),
        ],
        checks: &[
            Check::DownloadedSession("onecalc-session.xlsx", "/date-system", "1904"),
            Check::DownloadedSession("onecalc-session.xlsx", "/number-format", "yyyy-mm-dd"),
            Check::DownloadedSession("onecalc-session.xlsx", "/formula", "DATE(2024,1,31)"),
        ],
    },
    Case {
        name: "format files: opening that workbook restores the 1904 date system",
        actions: &[
            Action::Choose("date-system", "1900"),
            Action::UploadDownload("onecalc-session.xlsx"),
            Action::Wait(Check::Rendered("file-dialog", true)),
            Action::Click("file-replace"),
        ],
        checks: &[
            Check::Value("date-system", "1904"),
            Check::Text("result", "number 43860"),
            Check::Text("result-value", "2024-01-31"),
        ],
    },
    Case {
        name: "add-ins: the panel lists none until one is loaded",
        actions: &[Action::OpenDetails("addin-controls")],
        checks: &[
            Check::Text("addin-count", "0 loaded"),
            Check::Items("addins-loaded", &[]),
            Check::Items("addins-offered", &[]),
        ],
    },
    // dc-0f1k.9: the page's wasm stack is 8 MiB (xtask's PAGE_STACK_BYTES) and its mount may spend
    // half of it.
    Case {
        name: "the wasm shadow stack is 8 MiB and the mount spent at most half of it (dc-0f1k.9)",
        actions: &[],
        checks: &[Check::StackMargin("__onecalcMemory", 8_000_000)],
    },
    // dc-0f1k (onecalc-web-1): the Inputs area, the array result that scrolls, the completion pop-up
    // at the caret, and the Formatting and Conditional Formatting panels.
    Case {
        name: "inputs: the scratch grid is a compact Inputs area, closed, with a one-line explanation",
        actions: &[],
        checks: &[
            Check::Rendered("grid", false),
            Check::Text("inputs-count", "no values entered"),
            Check::TextContains(
                "inputs-note",
                "Type constants here, then refer to them, for example =SUM(A1:A3)",
            ),
        ],
    },
    Case {
        name: "inputs: a formula that reads cells opens the Inputs area",
        actions: &[Action::Formula("=A1+1")],
        checks: &[
            Check::Rendered("grid", true),
            Check::Text("result", "number 1"),
        ],
    },
    Case {
        name: "inputs: a click closes it",
        actions: &[Action::Click("inputs-tools")],
        checks: &[Check::Rendered("grid", false)],
    },
    Case {
        name: "inputs: a click opens it again, a value typed there is counted and the formula reads it",
        actions: &[Action::Click("inputs-tools"), Action::Grid("A1", "41")],
        checks: &[
            Check::Rendered("grid", true),
            Check::Text("inputs-count", "1 cell(s) with values"),
            Check::Text("result-value", "42"),
        ],
    },
    Case {
        name: "inputs: closed by hand, an edit that still reads cells leaves it closed",
        actions: &[Action::Click("inputs-tools"), Action::Keys("formula", "+1")],
        checks: &[
            Check::Rendered("grid", false),
            Check::Text("result-value", "43"),
        ],
    },
    Case {
        name: "inputs: point mode opens it when the formula takes a reference",
        actions: &[Action::Formula("=")],
        checks: &[Check::Rendered("grid", false)],
    },
    Case {
        name: "inputs: an arrow key in the formula field puts a reference in and opens the Inputs area",
        actions: &[Action::Keys("formula", "\u{E012}")],
        checks: &[
            Check::Value("formula", "=G1"),
            Check::Rendered("grid", true),
        ],
    },
    Case {
        name: "array result: a long spill draws only the rows in view, under fixed headers",
        actions: &[Action::Formula("=SEQUENCE(5000,3)")],
        checks: &[
            Check::Starts("result-shape", "5000 x 3 array"),
            Check::Bounded("[data-onecalc=result-array] tbody tr", 90),
            Check::Computed("[data-onecalc=result-array] thead th", "position:sticky"),
            Check::Computed("[data-onecalc=result-array] tbody th", "position:sticky"),
            Check::Text("[data-onecalc=result-array] tbody th", "1"),
            Check::Js(
                "the panel is a scroll region of its own, no taller than 360px",
                "(function(){var p=document.querySelector('[data-onecalc=\"result-scroll\"]');var s=getComputedStyle(p);return p.clientHeight<=361&&(s.overflowY==='auto'||s.overflowY==='scroll')&&s.overscrollBehaviorY==='contain';})()",
            ),
        ],
    },
    Case {
        name: "array result: scrolling to row 2,500 draws those rows, keeps the headers in view and does not move the page",
        actions: &[Action::ScrollTo("result-scroll", 60_000, 0)],
        checks: &[
            Check::Text(
                "[data-onecalc=result-array] tbody tr:not([aria-hidden=true]) th",
                "2489",
            ),
            Check::Bounded("[data-onecalc=result-array] tbody tr", 90),
            Check::ScrollTop("body", 0),
            Check::Js(
                "the column headers stay at the top of the panel",
                "(function(){var p=document.querySelector('[data-onecalc=\"result-scroll\"]').getBoundingClientRect(),h=document.querySelector('[data-onecalc=\"result-array\"] thead th:nth-child(2)').getBoundingClientRect();return h.top>=p.top-1&&h.top<=p.top+2;})()",
            ),
            Check::Js(
                "rows near 2,500 are drawn at the scroll position",
                "(function(){var p=document.querySelector('[data-onecalc=\"result-scroll\"]').getBoundingClientRect(),r=Array.from(document.querySelectorAll('[data-onecalc=\"result-array\"] tbody th')).find(function(t){return t.textContent==='2501';});if(!r)return false;var b=r.getBoundingClientRect();return b.top>=p.top&&b.bottom<=p.bottom+1;})()",
            ),
        ],
    },
    Case {
        name: "array result: editing the formula keeps the place in the result",
        actions: &[Action::Keys("formula", "+0")],
        checks: &[
            Check::Value("formula", "=SEQUENCE(5000,3)+0"),
            Check::Text(
                "[data-onecalc=result-array] tbody tr:not([aria-hidden=true]) th",
                "2489",
            ),
            Check::ScrollTop("result-scroll", 60_000),
        ],
    },
    Case {
        name: "array result: a wide result scrolls sideways with the row numbers fixed at the left",
        actions: &[
            Action::Formula("=SEQUENCE(4,60)"),
            Action::ScrollTo("result-scroll", 0, 500),
        ],
        checks: &[
            Check::Fits,
            Check::Js(
                "the row numbers stay at the left edge of the panel",
                "(function(){var p=document.querySelector('[data-onecalc=\"result-scroll\"]').getBoundingClientRect(),h=document.querySelector('[data-onecalc=\"result-array\"] tbody th').getBoundingClientRect();return Math.abs(h.left-p.left)<=2;})()",
            ),
            Check::Js(
                "the panel scrolled sideways, not the page",
                "document.querySelector('[data-onecalc=\"result-scroll\"]').scrollLeft>=400&&document.documentElement.scrollWidth<=innerWidth+1",
            ),
        ],
    },
    Case {
        name: "array result: on a phone the result panel still scrolls inside the page",
        actions: &[
            Action::Window(390, 844),
            Action::ScrollTo("result-scroll", 0, 300),
        ],
        checks: &[
            Check::Narrow(390),
            Check::Fits,
            Check::Js(
                "the result panel fits the phone's width and scrolled by itself",
                "(function(){var p=document.querySelector('[data-onecalc=\"result-scroll\"]'),r=p.getBoundingClientRect();return r.right<=innerWidth+1&&p.scrollLeft>=250;})()",
            ),
        ],
    },
    Case {
        name: "array result: restore desktop after the phone case",
        actions: &[Action::Window(1280, 1000)],
        checks: &[Check::Fits],
    },
    Case {
        name: "pop-up: the completion list opens under the caret inside the formula field, not as a panel beside it",
        actions: &[Action::Formula("=1+1+1+1+1+SUM")],
        checks: &[
            Check::Text("completion-label", "SUM"),
            Check::Count(
                "[data-onecalc=\"caret-overlay\"] [data-onecalc=\"completions\"]",
                1,
            ),
            Check::Count("[data-onecalc=\"completions\"]", 1),
            Check::Js(
                "the list is anchored at the caret: right of the field's left edge, within its bottom",
                "(function(){var p=document.querySelector('[data-onecalc=\"completions\"]').getBoundingClientRect(),e=document.querySelector('.oc-editor').getBoundingClientRect();return p.left>e.left+60&&p.top>=e.top+10&&p.top<=e.bottom+8;})()",
            ),
        ],
    },
    Case {
        name: "pop-up: Down chooses the next proposal and Enter accepts it with its parenthesis",
        actions: &[
            Action::Formula("=SUM"),
            Action::Keys("formula", "\u{E015}"),
            Action::Keys("formula", "\u{E007}"),
        ],
        checks: &[
            Check::Absent("completions"),
            Check::Value("formula", "=SUMIF("),
        ],
    },
    Case {
        name: "pop-up: Tab accepts the first proposal and the signature help is a pop-up at the caret",
        actions: &[Action::Formula("=SUM"), Action::Keys("formula", TAB)],
        checks: &[
            Check::Value("formula", "=SUM("),
            Check::Count(
                "[data-onecalc=\"caret-overlay\"] [data-onecalc=\"signature\"]",
                1,
            ),
            Check::Text("active-parameter", "number1"),
            Check::Js(
                "the signature sits just above the caret line of the field",
                "(function(){var s=document.querySelector('[data-onecalc=\"signature\"]').getBoundingClientRect(),e=document.querySelector('.oc-editor').getBoundingClientRect();return s.bottom<=e.top+40&&s.left>=e.left;})()",
            ),
        ],
    },
    Case {
        name: "pop-up: Escape closes the list and the text stays",
        actions: &[Action::Formula("=SU"), Action::Keys("formula", ESCAPE)],
        checks: &[Check::Absent("completions"), Check::Value("formula", "=SU")],
    },
    Case {
        name: "pop-up: function help is closed until asked for",
        actions: &[Action::Formula("=ROUND(A1,")],
        checks: &[
            Check::Rendered("help-name", false),
            Check::Text("help-name", "ROUND"),
        ],
    },
    Case {
        name: "pop-up: F1 opens the function help panel",
        actions: &[Action::Keys("formula", F1)],
        checks: &[
            Check::Rendered("help-name", true),
            Check::Text("help-name", "ROUND"),
        ],
    },
    Case {
        name: "pop-up: on a phone the list fits the screen",
        actions: &[Action::Window(390, 844), Action::Formula("=SU")],
        checks: &[
            Check::Fits,
            Check::Js(
                "the list is inside the phone's width",
                "(function(){var p=document.querySelector('[data-onecalc=\"completions\"]').getBoundingClientRect();return p.left>=0&&p.right<=innerWidth+1;})()",
            ),
        ],
    },
    Case {
        name: "pop-up: restore desktop after the phone case",
        actions: &[Action::Window(1280, 1000)],
        checks: &[Check::Fits],
    },
    Case {
        name: "formatting: the Formatting panel draws the result, and the effective display says how",
        actions: &[
            Action::Formula("=1234.5"),
            Action::OpenDetails("formatting-panel"),
            Action::Into("style-fill", "#ffeb9c"),
            Action::Click("style-bold"),
            Action::Choose("style-align", "right"),
            Action::OpenDetails("effective-controls"),
        ],
        checks: &[
            Check::Value("style-align", "right"),
            Check::Style(
                "result-value",
                "background-color:#ffeb9c;font-weight:700;text-align:right",
            ),
            Check::Contains("effective-display", "Fill: #ffeb9c"),
            Check::Contains("effective-display", "Font: bold"),
            Check::Contains("effective-display", "Alignment: right"),
            Check::Contains("effective-display", "Number format: General"),
        ],
    },
    Case {
        name: "formatting: the number format's colour token is the result's text colour",
        actions: &[
            Action::Formula("=-5"),
            Action::OpenDetails("format-controls"),
            Action::Into("number-format", "0;[Red]-0"),
        ],
        checks: &[
            Check::Text("result-value", "-5"),
            Check::Attr("result-value", "data-color", "#ff0000"),
        ],
    },
    Case {
        name: "conditional formatting: a Cell value rule colours the result cell as Excel's preset does",
        actions: &[
            Action::Formula("=1234.5"),
            Action::Into("number-format", "General"),
            Action::OpenDetails("cf-panel"),
            Action::Choose("cf-new-kind", "cellIs"),
            Action::Click("cf-add"),
            Action::Into("cf-operand1", "1000"),
        ],
        checks: &[
            Check::Text("cf-count", "1 rule(s)"),
            Check::Attr("result-value", "data-fill", "#ffc7ce"),
            Check::Attr("result-value", "data-color", "#9c0006"),
            Check::Contains(
                "effective-display",
                "1. Cell value > 1000: holds for 1 of 1 cell(s)",
            ),
        ],
    },
    Case {
        name: "conditional formatting: a rule that does not hold leaves the result as it is",
        actions: &[Action::Into("cf-operand1", "5000")],
        checks: &[
            Check::Attr("result-value", "data-fill", ""),
            Check::Contains(
                "effective-display",
                "1. Cell value > 5000: holds for 0 of 1 cell(s)",
            ),
        ],
    },
    Case {
        name: "conditional formatting: over an array result the rule is tested at each cell",
        actions: &[
            Action::Formula("=SEQUENCE(3,2)"),
            Action::Into("cf-operand1", "3"),
        ],
        checks: &[
            Check::Array(&[&["1", "2"], &["3", "4"], &["5", "6"]]),
            Check::Js(
                "exactly the cells 4, 5 and 6 are filled light red",
                "Array.from(document.querySelectorAll('[data-onecalc=\"result-array\"] td[data-fill=\"#ffc7ce\"]')).map(function(c){return c.textContent;}).join()==='4,5,6'",
            ),
            Check::Contains(
                "effective-display",
                "1. Cell value > 3: holds for 3 of 6 cell(s)",
            ),
        ],
    },
    Case {
        name: "conditional formatting: a rule's number format shows the cell's text",
        actions: &[
            Action::Into("cf-operand1", "4"),
            Action::Into("cf-number-format", "0.0%"),
        ],
        checks: &[Check::Array(&[
            &["1", "2"],
            &["3", "4"],
            &["500.0%", "600.0%"],
        ])],
    },
    Case {
        name: "conditional formatting: a formula rule reads the cell and its row, as Excel's formula rules do",
        actions: &[
            Action::Click("cf-clear"),
            Action::Choose("cf-new-kind", "expression"),
            Action::Click("cf-add"),
            Action::Into("cf-operand1", "MOD(ROW(),2)=0"),
        ],
        checks: &[Check::Js(
            "the cells of row 2 only are filled",
            "Array.from(document.querySelectorAll('[data-onecalc=\"result-array\"] td[data-fill=\"#ffc7ce\"]')).map(function(c){return c.textContent;}).join()==='3,4'",
        )],
    },
    Case {
        name: "conditional formatting: a colour scale colours the array from its lowest to its highest value",
        actions: &[
            Action::Click("cf-clear"),
            Action::Choose("cf-new-kind", "colorScale"),
            Action::Click("cf-add"),
        ],
        checks: &[Check::Js(
            "the first cell is Excel's red, the last its green",
            "(function(){var c=document.querySelectorAll('[data-onecalc=\"result-array\"] td');return c[0].getAttribute('data-fill')==='#f8696b'&&c[5].getAttribute('data-fill')==='#63be7b';})()",
        )],
    },
    Case {
        name: "conditional formatting: a data bar fills each cell by its share of the range",
        actions: &[
            Action::Click("cf-clear"),
            Action::Choose("cf-new-kind", "dataBar"),
            Action::Click("cf-add"),
        ],
        checks: &[Check::Js(
            "the lowest cell has no bar and the highest a whole one",
            "(function(){var c=document.querySelectorAll('[data-onecalc=\"result-array\"] td');return c[0].getAttribute('data-bar')==='0'&&c[5].getAttribute('data-bar')==='100'&&c[5].style.backgroundImage.indexOf('linear-gradient')===0;})()",
        )],
    },
    Case {
        name: "conditional formatting: an icon set puts an icon in each cell",
        actions: &[
            Action::Click("cf-clear"),
            Action::Choose("cf-new-kind", "iconSet"),
            Action::Click("cf-add"),
        ],
        checks: &[
            Check::Count("[data-onecalc=\"result-array\"] td[data-icon]", 6),
            Check::Js(
                "the lowest cell has the first icon of the set and the highest the third",
                "(function(){var c=document.querySelectorAll('[data-onecalc=\"result-array\"] td');return c[0].getAttribute('data-icon')==='3Arrows:1'&&c[5].getAttribute('data-icon')==='3Arrows:3';})()",
            ),
        ],
    },
    Case {
        name: "conditional formatting: a Dates rule reads the page's clock",
        actions: &[
            Action::Click("cf-clear"),
            Action::Formula("=TODAY()"),
            Action::Choose("cf-new-kind", "dates"),
            Action::Click("cf-add"),
        ],
        checks: &[Check::Attr("result-value", "data-fill", "#ffc7ce")],
    },
    Case {
        name: "conditional formatting: a rule missing its value is named and not applied",
        actions: &[
            Action::Click("cf-clear"),
            Action::Formula("=7"),
            Action::Choose("cf-new-kind", "cellIs"),
            Action::Click("cf-add"),
        ],
        checks: &[
            Check::Text("result-value", "7"),
            Check::TextContains("effective-display", "needs a value"),
            Check::Attr("result-value", "data-fill", ""),
        ],
    },
    Case {
        name: "conditional formatting: the rule list removes a rule",
        actions: &[Action::Click("cf-remove")],
        checks: &[
            Check::Count("[data-onecalc=\"cf-rule\"]", 0),
            Check::Text("cf-count", "0 rule(s)"),
        ],
    },
    Case {
        name: "conditional formatting: on a phone the panels fit the screen",
        actions: &[
            Action::Window(390, 844),
            Action::Choose("cf-new-kind", "cellIs"),
            Action::Click("cf-add"),
        ],
        checks: &[Check::Fits, Check::Reachable("cf-tools")],
    },
    Case {
        name: "conditional formatting: restore desktop after the phone case",
        actions: &[Action::Window(1280, 1000)],
        checks: &[Check::Fits],
    },
    Case {
        name: "skin 0 opens and calculates an exact formula link without a grid",
        actions: &[],
        checks: &[
            Check::Text("[data-skin0=raw]", "3"),
            Check::Absent("grid"),
            Check::Absent("[data-command='explorer.apply']"),
        ],
    },
    Case {
        name: "skin 0 preserves raw numbers when applying a format",
        actions: &[
            Action::SetChecked("[data-skin0=date-1904]", false),
            Action::SetChecked("[data-skin0=legacy-form]", false),
            Action::Formula("=1/3"),
            Action::Into("[data-skin0=format]", "0.00"),
            Action::Keys("formula", F9),
        ],
        checks: &[
            Check::Text("[data-skin0=raw]", "0.3333333333333333"),
            Check::Text("[data-skin0=formatted]", "0.33"),
        ],
    },
    Case {
        name: "skin 0 selects the 1904 date system: DATE(1904,1,2) is 1, not 1463 (dc-ydvz8)",
        actions: &[
            Action::SetChecked("[data-skin0=legacy-form]", false),
            Action::Formula("=DATE(1904,1,2)"),
            Action::SetChecked("[data-skin0=date-1904]", true),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "1")],
    },
    Case {
        name: "skin 0 enters the legacy form: ={7,8} is 7 by implicit intersection (dc-ydvz8)",
        actions: &[
            Action::Formula("={7,8}"),
            Action::SetChecked("[data-skin0=date-1904]", false),
            Action::SetChecked("[data-skin0=legacy-form]", true),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "7")],
    },
    Case {
        name: "skin 0 microscope: 0.1+0.2 shows 0.3, stores 3.0000000000000004e-1 with its bits and neighbours (dc-bl3q2)",
        actions: &[
            // The microscope shows the cell as formatted: ask for General, under both date
            // systems' default and the dynamic form.
            Action::SetChecked("[data-skin0=date-1904]", false),
            Action::SetChecked("[data-skin0=legacy-form]", false),
            Action::Into("[data-skin0=format]", "General"),
            Action::Formula("=0.1+0.2"),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=raw]", "0.30000000000000004")),
            Action::Click("[data-skin0=look-closer]"),
        ],
        checks: &[
            Check::Text("[data-skin0=scope-shown]", "0.3"),
            Check::Text("[data-skin0=scope-17]", "3.0000000000000004e-1"),
            Check::Text("[data-skin0=scope-bits]", "3FD3333333333334"),
            Check::Text("[data-skin0=above]", "3.0000000000000010e-1 (3FD3333333333335)"),
        ],
    },
    Case {
        name: "skin 0 microscope compare: 0.1+0.2 against 0.3 is different, 1 ulp apart; allowed 1 ulp makes it equal within (dc-bl3q2)",
        actions: &[
            Action::SetChecked("[data-skin0=date-1904]", false),
            Action::SetChecked("[data-skin0=legacy-form]", false),
            Action::Into("[data-skin0=format]", "General"),
            Action::Formula("=0.1+0.2"),
            Action::OpenDetails("[data-skin0=compare-tool]"),
            Action::Into("[data-skin0=compare-formula]", "=0.3"),
            Action::Click("[data-skin0=compare]"),
        ],
        checks: &[Check::Text("[data-skin0=compare-verdict]", "Different: 1 ulp apart")],
    },
    Case {
        name: "skin 0 microscope compare with one allowed ulp (dc-bl3q2)",
        actions: &[
            Action::Into("[data-skin0=compare-ulps]", "1"),
            Action::Click("[data-skin0=compare]"),
        ],
        checks: &[Check::Text("[data-skin0=compare-verdict]", "Equal within 1 ulp: 1 ulp apart")],
    },
    Case {
        name: "skin 0 microscope: =0.5-0.4-0.1 stores 0 (Excel's near-zero snap) (dc-bl3q2)",
        actions: &[
            Action::SetChecked("[data-skin0=date-1904]", false),
            Action::SetChecked("[data-skin0=legacy-form]", false),
            Action::Into("[data-skin0=format]", "General"),
            Action::Formula("=0.5-0.4-0.1"),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Text("[data-skin0=scope-bits]", "0000000000000000")],
    },
    Case {
        name: "skin 0 microscope: parentheses defeat the snap, =(0.5-0.4-0.1) stores -2.7755575615628914e-17 (dc-bl3q2)",
        actions: &[
            Action::SetChecked("[data-skin0=date-1904]", false),
            Action::SetChecked("[data-skin0=legacy-form]", false),
            Action::Into("[data-skin0=format]", "General"),
            Action::Formula("=(0.5-0.4-0.1)"),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Text("[data-skin0=scope-17]", "-2.7755575615628914e-17")],
    },
    Case {
        name: "skin 0 refuses a workbook-dependent formula without publishing a cell value",
        actions: &[
            Action::Formula("=ROW()"),
            Action::Keys("formula", F9),
        ],
        checks: &[
            Check::Absent("[data-skin0=raw]"),
            Check::Starts("[data-skin0=workbook-required]", "Needs a workbook."),
            Check::Rendered("[data-skin0=copy-formula]", true),
            // Never a named input for a cell: the offer is for undefined names only.
            Check::Absent("[data-skin0=give-value]"),
        ],
    },
    Case {
        name: "skin 0 uses literal named inputs and presents a bounded array",
        actions: &[
            Action::Into("[data-skin0=format]", "0.00"),
            // Implicit intersection would reduce the array.
            Action::SetChecked("[data-skin0=legacy-form]", false),
            Action::SetChecked("[data-skin0=date-1904]", false),
            // dc-5z659: the Inputs form opens with Add.
            Action::Click("[data-skin0=add-input]"),
            Action::Into("[placeholder=TaxRate]", "Figures"),
            Action::Into("[placeholder='0.065']", "{1,2;3,4}"),
            Action::Formula("=Figures*2"),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Js(
            "the named array retains its shape and the last cell is formatted",
            "document.querySelector('[data-skin0=array] tbody tr:last-child td:last-child span')?.textContent === '8.00'",
        )],
    },
    Case {
        name: "skin 0 is the default workbench on the bare route",
        actions: &[],
        checks: &[
            Check::Count("[data-skin0=frame]", 1),
            Check::Js(
                "no skin query parameter is needed",
                "!new URLSearchParams(location.search).has('skin')",
            ),
            Check::Absent("grid"),
        ],
    },
    Case {
        name: "skin 0 pages both dimensions of a large array",
        actions: &[
            Action::Formula("=SEQUENCE(35,18)"),
            Action::Keys("formula", F9),
            Action::Click("[data-skin0=next-rows]"),
            Action::Click("[data-skin0=next-columns]"),
        ],
        checks: &[
            Check::Text(
                "[data-skin0=array-more-text]",
                "Rows 33–35 of 35, columns 17–18 of 18",
            ),
            Check::Text(
                "[data-skin0=array] tbody tr:last-child td:last-child span",
                "630",
            ),
            Check::Count("[data-skin0=array] tbody td", 6),
        ],
    },
    Case {
        name: "skin 0 evaluates a relative conditional formula on the visible array page",
        actions: &[
            Action::Click("[data-skin0=display-toggle]"),
            Action::Choose("[data-skin0=rule]", "formula"),
            Action::Into("[data-skin0=rule-operand]", "=A1>600"),
            Action::Click("[data-skin0=apply-rule]"),
        ],
        checks: &[Check::Count("[data-skin0=rule-match]", 4)],
    },
    Case {
        name: "skin 0 removes conditional marks without recalculation",
        actions: &[Action::Click("[data-skin0=undo-rule]")],
        checks: &[
            Check::Count("[data-skin0=rule-match]", 0),
            Check::Text(
                "[data-skin0=array] tbody tr:last-child td:last-child span",
                "630",
            ),
        ],
    },
    Case {
        name: "skin 0 loads a VBA provider and evaluates it on explicit request",
        actions: &[
            Action::Click("[data-skin0=more]"),
            Action::OpenDetails("[data-skin0=vba]"),
            Action::Into(
                "[data-skin0=vba-source]",
                "Public Function Twice(ByVal x As Double) As Double\nTwice = x * 2\nEnd Function",
            ),
            Action::Click("[data-skin0=load-vba]"),
            Action::Wait(Check::Js(
                "provider loaded",
                "!document.querySelector('[data-skin0=unload-vba]')?.disabled",
            )),
            Action::Formula("=Twice(3)"),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "6")],
    },
    Case {
        name: "skin 0 cabinet shows the VBA function's origin and the stage says native calls are not available here",
        actions: &[
            Action::Click("[data-skin0=stage]"),
            Action::Wait(Check::Js(
                "stage answered",
                "!!document.querySelector('[data-skin0=stage-view] p')",
            )),
        ],
        checks: &[
            Check::Text("[data-skin0=cabinet-count]", "2 functions"),
            Check::Js(
                "the cabinet's words are the VBA function's two names, neither native",
                "(() => { const words = Array.from(document.querySelectorAll('[data-skin0=cabinet-word]')); return words.map(w => w.dataset.function.toUpperCase()).join() === 'MODULE1.TWICE,TWICE' && words.every(w => w.dataset.native === 'false'); })()",
            ),
            Check::Js(
                "the word says it has no native registration and crosses as values",
                "document.querySelector('[data-skin0=cabinet-registration]')?.textContent === 'from VBA module Module1: no native registration, its arguments and result cross as values.'",
            ),
            Check::Starts("[data-skin0=stage-unavailable]", "Not available here: no native add-in loads in this page"),
            Check::Absent("[data-skin0=stage-call]"),
        ],
    },
    Case {
        name: "skin 0 cabinet card inserts its function at the caret of the formula",
        actions: &[
            Action::Formula("=1+"),
            Action::Click("[data-skin0=cabinet-word][data-function=TWICE] [data-skin0=cabinet-insert]"),
        ],
        checks: &[Check::Value("formula", "=1+Twice(")],
    },
    Case {
        name: "skin 0 removes a VBA provider from the callable table",
        actions: &[
            Action::Formula("=Twice(3)"),
            Action::Click("[data-skin0=unload-vba]"),
            Action::Wait(Check::Js(
                "provider unloaded",
                "document.querySelector('[data-skin0=unload-vba]')?.disabled === true",
            )),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "#NAME?")],
    },
    Case {
        name: "skin 0 restores the scratchpad, and Automatic calculation answers it",
        actions: &[Action::Formula("=7+9"), Action::Reload],
        checks: &[
            Check::Value("formula", "=7+9"),
            Check::Text("[data-skin0=raw]", "16"),
        ],
    },
    Case {
        name: "skin 0 exports named inputs as workbook cells and opens the downloaded workbook",
        actions: &[
            Action::ClearDownloads,
            Action::Click("[data-skin0=new-draft]"),
            Action::Click("[data-skin0=add-input]"),
            Action::Into("[placeholder=TaxRate]", "Figures"),
            Action::Into("[placeholder='0.065']", "{1,2;3,4}"),
            Action::Formula("=SUM(Figures)"),
            Action::Click("[data-skin0=export-workbook]"),
            Action::Click("[data-skin0=new-draft]"),
            Action::UploadDownloadTo("formula-explorer.xlsx", "[data-skin0=open-workbook]"),
            Action::Wait(Check::Value("formula", "=SUM(Figures)")),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "10")],
    },
    Case {
        name: "skin 0 matches a worksheet error and round-trips the test suite file",
        actions: &[
            Action::Formula("=1/0"),
            Action::Click("[data-skin0=add-case]"),
            Action::Into("[data-skin0=expected]", "#DIV/0!"),
            Action::Click("[data-skin0=run-suite]"),
            Action::Wait(Check::Text("[data-skin0=suite-status]", "1 of 1 matched")),
            Action::Click("[data-skin0=save-suite]"),
            Action::Reload,
            Action::UploadDownloadTo("formula-explorer.dnafe.json", "[data-skin0=open-suite]"),
            Action::Wait(Check::Value("[data-skin0=expected]", "#DIV/0!")),
            Action::Click("[data-skin0=run-suite]"),
        ],
        checks: &[Check::Text("[data-skin0=suite-status]", "1 of 1 matched")],
    },
    Case {
        name: "format lab: one value through many codes, the applied section lit and its colour drawn",
        actions: &[
            Action::Formula("=-1234.5"),
            Action::OpenDetails("specimen-panel"),
            Action::Into("specimen-codes", "#,##0.0\n#,##0;[Red]-#,##0;[Blue]0"),
        ],
        checks: &[
            Check::TextContains("specimen-rows", "-1,234.5"),
            Check::Js(
                "the second section of the second code is lit and its text is red",
                "(function(){var rows=document.querySelectorAll('[data-onecalc=\"specimen-row\"]');return rows.length===2&&rows[1].querySelector('.oc-section.lit').getAttribute('data-section-index')==='1'&&rows[1].querySelector('.oc-specimen-text').style.color==='rgb(255, 0, 0)';})()",
            ),
        ],
    },
    Case {
        name: "format lab: challenge mode marks the code that shows the target look",
        actions: &[
            Action::Formula("=1234567"),
            Action::Into("specimen-codes", "0.0,,\"M\"\n0.00E+00"),
            Action::Into("specimen-target", "1.2M"),
        ],
        checks: &[
            Check::Js(
                "only the 1.2M row is marked as a hit",
                "(function(){var rows=document.querySelectorAll('[data-onecalc=\"specimen-row\"]');return rows.length===2&&rows[0].getAttribute('data-hit')==='true'&&rows[1].getAttribute('data-hit')==='false';})()",
            ),
        ],
    },
    Case {
        name: "rule lab: over a spill, a held rule with Stop if true cuts off the later rule",
        actions: &[
            Action::Formula("={1,8}"),
            Action::OpenDetails("cf-panel"),
            Action::Click("cf-clear"),
            Action::Choose("cf-new-kind", "cellIs"),
            Action::Click("cf-add"),
            Action::Into("cf-operand1", "5"),
            Action::Click("cf-stop"),
            Action::Choose("cf-new-kind", "average"),
            Action::Click("cf-add"),
            Action::OpenDetails("rule-lab"),
        ],
        checks: &[Check::Js(
            "neither rule holds at A1; B1 holds rule 1 and rule 2 is stopped",
            "(function(){var rows=document.querySelectorAll('[data-onecalc=\"rule-lab-row\"]');if(rows.length!==2)return false;var v=function(r){return Array.prototype.map.call(r.querySelectorAll('.oc-rule-step'),function(e){return e.getAttribute('data-verdict');}).join(',');};return v(rows[0])==='not-held,not-held'&&v(rows[1])==='held,stopped';})()",
        )],
    },
    Case {
        name: "detach: pasting a formula that reads outside the grid offers a named-input rewrite, and apply enters it",
        actions: &[Action::Formula("=XLOOKUP(F2,$A$2:$A$99,$D$2:$D$99)")],
        checks: &[
            Check::Rendered("detach-offer", true),
            Check::Rendered("detach-refused", false),
            Check::Js(
                "the rewrite is a LET with three named inputs, shown before it is applied",
                "(function(){var r=document.querySelector('[data-onecalc=\"detach-rewrite\"]');var l=document.querySelectorAll('[data-onecalc=\"detach-inputs\"] li');return !!r&&r.textContent.indexOf('LET(')>=0&&l.length===3;})()",
            ),
        ],
    },
    Case {
        name: "detach: apply puts the rewrite in the formula field and the offer goes away",
        actions: &[Action::Click("detach-apply")],
        checks: &[
            Check::Js(
                "the formula field holds the LET rewrite",
                "(function(){var f=document.querySelector('[data-onecalc=\"formula\"]');return !!f&&(f.value||f.textContent).indexOf('LET(')>=0;})()",
            ),
            Check::Rendered("detach-offer", false),
        ],
    },
    Case {
        name: "detach: =ROW(A99) cannot be detached and says why",
        actions: &[Action::Formula("=ROW(A99)")],
        checks: &[
            Check::Rendered("detach-refused", true),
            Check::Rendered("detach-offer", false),
        ],
    },
    Case {
        name: "detach: =SUM(A1:A3) reads inside the grid and gets no offer",
        actions: &[Action::Formula("=SUM(A1:A3)")],
        checks: &[
            Check::Rendered("detach-offer", false),
            Check::Rendered("detach-refused", false),
        ],
    },
    Case {
        name: "ribbon: each part of =IF(TRUE,{1,2;3,4},1/0) sits over its value, an array as a table, the untaken branch greyed",
        actions: &[Action::Formula("=IF(TRUE,{1,2;3,4},1/0)"), Action::Click("trace-start")],
        checks: &[
            Check::Count("[data-onecalc=ribbon-table]", 2),
            Check::Js(
                "the 1/0 part is skipped and shows no value, and nothing is an error origin",
                "(function(){var p=document.querySelectorAll('[data-onecalc=\"ribbon-part\"]');var s=document.querySelectorAll('[data-onecalc=\"ribbon-part\"][data-skipped=\"true\"]');return p.length>=3&&s.length===1&&s[0].querySelector('[data-onecalc=\"ribbon-text\"]').textContent==='1/0'&&document.querySelectorAll('[data-origin=\"true\"]').length===0;})()",
            ),
            Check::Text("ribbon-flow", ""),
        ],
    },
    Case {
        name: "ribbon: =1+IF(TRUE,1/0,2*3) draws the line back to 1/0, and the 2*3 branch is greyed",
        actions: &[Action::Formula("=1+IF(TRUE,1/0,2*3)"), Action::Click("trace-start")],
        checks: &[
            Check::Text(
                "ribbon-flow",
                "#DIV/0! came from 1/0 and flows through IF(TRUE,1/0,2*3), then 1+IF(TRUE,1/0,2*3)",
            ),
            Check::Js(
                "the origin is 1/0 and the skipped part is 2*3",
                "(function(){var o=document.querySelectorAll('[data-origin=\"true\"]');var s=document.querySelectorAll('[data-skipped=\"true\"]');return o.length===1&&o[0].querySelector('[data-onecalc=\"ribbon-text\"]').textContent==='1/0'&&s.length===1&&s[0].querySelector('[data-onecalc=\"ribbon-text\"]').textContent==='2*3';})()",
            ),
        ],
    },
    Case {
        name: "ribbon: Next step marks one part current, and editing the formula empties the ribbon",
        actions: &[Action::Click("trace-next")],
        checks: &[
            Check::Count("[data-onecalc=ribbon-part][data-current=true]", 1),
        ],
    },
    Case {
        name: "ribbon: editing the formula clears the ribbon and its flow line",
        actions: &[Action::Formula("=1+2")],
        checks: &[
            Check::Count("[data-onecalc=ribbon-part]", 0),
            Check::Text("ribbon-flow", ""),
        ],
    },
    // dc-zr6e1: the Explorer's array answer is a plain array (headers are a Display option and the
    // link key hdr), Copy sits beside every answer, an array downloads as CSV, and a large array
    // pages inside its own area. Groups skin-0-array and skin-0-array-browser.
    Case {
        name: "explorer array: plain by default, no row or column numbers, values lined up by type, its size stated",
        actions: &[
            Action::Window(1280, 1000),
            Action::Formula("={1,\"text\";TRUE,#N/A}"),
            Action::Keys("formula", F9),
        ],
        checks: &[
            Check::Text("[data-skin0=array-size]", "Array 2 × 2"),
            Check::Attr("[data-skin0=array]", "data-headers", "false"),
            Check::Count("[data-skin0=array] thead", 0),
            Check::Count("[data-skin0=array] th", 0),
            Check::Count("[data-skin0=array] tbody td", 4),
            Check::Absent("[data-skin0=array-more]"),
            Check::Absent("[data-skin0=next-rows]"),
            Check::Js(
                "numbers right, text left, logicals and errors centred, the error in the error colour, no cell borders",
                "(function(){var c=document.querySelectorAll('[data-skin0=array] tbody td'),a=function(i){return getComputedStyle(c[i]).textAlign;};var e=getComputedStyle(c[3]),n=getComputedStyle(c[0]);return c.length===4&&['end','right'].indexOf(a(0))>=0&&['start','left'].indexOf(a(1))>=0&&a(2)==='center'&&a(3)==='center'&&e.color!==n.color&&Array.prototype.every.call(c,function(t){var s=getComputedStyle(t);return s.borderTopStyle==='none'&&s.borderLeftStyle==='none';});})()",
            ),
            Check::Rendered("[data-skin0=copy]", true),
            Check::Rendered("[data-skin0=download-csv]", true),
        ],
    },
    Case {
        name: "explorer array: the Display option shows row and column numbers and puts hdr=1 in the link",
        actions: &[
            Action::Click("[data-skin0=display-toggle]"),
            Action::SetChecked("[data-skin0=array-headers]", true),
        ],
        checks: &[
            Check::Attr("[data-skin0=array]", "data-headers", "true"),
            Check::Count("[data-skin0=array] thead th", 2),
            Check::Text("[data-skin0=array] tbody tr:last-child th", "2"),
            Check::Starts("[data-skin0=display-toggle]", "Display & settings · General"),
            Check::TextContains("[data-skin0=display-toggle]", "array headers"),
            Check::Js(
                "the page's link (what Share copies) holds hdr=1",
                "location.hash.indexOf('&hdr=1')>0",
            ),
        ],
    },
    Case {
        name: "explorer array: a link with hdr=1 opens with the row and column numbers shown",
        actions: &[
            Action::FormulaLink("#f=%3DSEQUENCE%282%2C3%29&hdr=1"),
            Action::Wait(Check::Text("[data-skin0=array-size]", "Array 2 × 3")),
        ],
        checks: &[
            Check::Attr("[data-skin0=array]", "data-headers", "true"),
            Check::Count("[data-skin0=array] thead th", 3),
            Check::Value("[data-skin0=array-headers]", "true"),
        ],
    },
    Case {
        name: "explorer array: a link without hdr opens plain; Copy puts the array on the clipboard as tab-separated rows",
        actions: &[
            // An array constant takes literals only, so CHOOSE makes the 2 x 2 with 0.1+0.2 in it.
            Action::FormulaLink("#f=%3DCHOOSE%28%7B1%2C2%3B3%2C4%7D%2C1%2C%22a%22%2CTRUE%2C0.1%2B0.2%29"),
            Action::Wait(Check::Text("[data-skin0=array-size]", "Array 2 × 2")),
            Action::Click("[data-skin0=copy]"),
        ],
        checks: &[
            Check::Attr("[data-skin0=array]", "data-headers", "false"),
            Check::Text("[data-skin0=copy-note]", "Copied the 2 × 2 array."),
            Check::Clipboard("1\ta\r\nTRUE\t0.30000000000000004\r\n"),
        ],
    },
    Case {
        name: "explorer answer: Copy beside a single value copies it whole, 17 digits and not the 15 shown",
        actions: &[
            Action::Formula("=0.1+0.2"),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=answer-type]", "Number")),
            Action::Click("[data-skin0=copy]"),
        ],
        checks: &[
            Check::Text("[data-skin0=copy-note]", "Copied."),
            Check::Clipboard("0.30000000000000004"),
            Check::Absent("[data-skin0=download-csv]"),
        ],
    },
    Case {
        name: "explorer array: a long value ends in an ellipsis and shows whole on hover and focus",
        actions: &[
            Action::Formula("=REPT(\"long words \",6)&{1,2}"),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=array-size]", "Array 1 × 2")),
            Action::Click("[data-skin0=array] td"),
        ],
        checks: &[
            Check::Attr(
                "[data-skin0=array] td",
                "title",
                "long words long words long words long words long words long words 1",
            ),
            Check::Attr("[data-skin0=array] td", "tabindex", "0"),
            Check::Js(
                "the second cell is cut short with an ellipsis",
                "(function(){var s=document.querySelectorAll('[data-skin0=array] td .dna-fe-cell')[1];return getComputedStyle(s).textOverflow==='ellipsis'&&s.scrollWidth>s.clientWidth;})()",
            ),
            Check::Computed("[data-skin0=array] td:focus .dna-fe-cell", "white-space:pre-wrap"),
        ],
    },
    Case {
        name: "explorer array: Copy above the stated cell limit says so and copies nothing",
        actions: &[
            Action::Formula("=SEQUENCE(501,500)"),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=array-size]", "Array 501 × 500")),
            Action::Click("[data-skin0=copy]"),
        ],
        checks: &[Check::Text(
            "[data-skin0=copy-note]",
            "This array has 250,500 cells; Copy and Download take up to 250,000.",
        )],
    },
    Case {
        name: "explorer array: a 1000 x 20 array shows a first page and a quiet line, and pages",
        actions: &[
            Action::Window(1280, 900),
            Action::Formula("=SEQUENCE(1000,20)"),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=array-size]", "Array 1,000 × 20")),
        ],
        checks: &[
            Check::Count("[data-skin0=array] tbody tr", 32),
            Check::Count("[data-skin0=array] tbody tr:first-child td", 16),
            Check::Text("[data-skin0=array-more-text]", "and 968 more rows · 4 more columns"),
            Check::Rendered("[data-skin0=next-rows]", true),
            Check::Rendered("[data-skin0=next-columns]", true),
            Check::Fits,
            Check::Js(
                "the array scrolls inside its own area",
                "(function(){var s=document.querySelector('[data-skin0=array-scroll]'),r=s.getBoundingClientRect();return s.scrollHeight>s.clientHeight&&getComputedStyle(s).overflowY==='auto'&&r.right<=innerWidth;})()",
            ),
        ],
    },
    Case {
        name: "explorer array: Next rows shows the next page and says where it is",
        actions: &[Action::Click("[data-skin0=next-rows]")],
        checks: &[
            Check::Text("[data-skin0=array] tbody tr:first-child td span", "641"),
            Check::Text(
                "[data-skin0=array-more-text]",
                "Rows 33–64 of 1,000, columns 1–16 of 20 · and 936 more rows · 4 more columns",
            ),
            Check::Fits,
        ],
    },
    Case {
        name: "explorer array: on a 390 px phone the array scrolls inside its area and the page does not scroll sideways",
        actions: &[Action::Window(390, 844)],
        checks: &[
            Check::Narrow(400),
            Check::Fits,
            Check::Js(
                "the array area fits the phone and scrolls sideways inside itself",
                "(function(){var s=document.querySelector('[data-skin0=array-scroll]'),r=s.getBoundingClientRect();return r.right<=innerWidth+1&&s.scrollWidth>s.clientWidth;})()",
            ),
            Check::Rendered("[data-skin0=next-rows]", true),
        ],
    },
    Case {
        name: "explorer array: restore the desktop window after the phone case",
        actions: &[Action::Window(1280, 1000)],
        checks: &[Check::Fits],
    },
    Case {
        name: "explorer array: Download CSV saves the whole 1000 x 20 array, not the page on screen",
        actions: &[
            Action::Formula("=SEQUENCE(1000,20)"),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=array-size]", "Array 1,000 × 20")),
            Action::ClearDownloads,
            Action::Click("[data-skin0=download-csv]"),
        ],
        checks: &[
            Check::Text("[data-skin0=copy-note]", "Download started: formula-result-1000x20.csv."),
            Check::DownloadedText("formula-result-1000x20.csv", "\u{feff}1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20\r\n21,"),
            Check::DownloadedText("formula-result-1000x20.csv", "\r\n19981,19982,"),
            Check::DownloadedText("formula-result-1000x20.csv", ",19999,20000\r\n"),
        ],
    },
    Case {
        name: "explorer array: Download TSV saves the same values with tabs",
        actions: &[Action::Click("[data-skin0=download-tsv]")],
        checks: &[
            Check::Text("[data-skin0=copy-note]", "Download started: formula-result-1000x20.tsv."),
            Check::DownloadedText("formula-result-1000x20.tsv", "\u{feff}1\t2\t3\t"),
            Check::DownloadedText("formula-result-1000x20.tsv", "\t19999\t20000\r\n"),
        ],
    },
    Case {
        name: "skin 0 keeps the primary array pageable after a Compare evaluation",
        actions: &[
            Action::Formula("=SEQUENCE(33)"),
            Action::Keys("formula", F9),
            Action::OpenDetails("[data-skin0=compare-tool]"),
            Action::Into("[data-skin0=compare-formula]", "=1+2"),
            Action::Click("[data-skin0=compare]"),
            Action::Wait(Check::Text(
                "[data-skin0=compare-verdict]",
                "Compare needs two numbers: both formulas must give a single number.",
            )),
            Action::Click("[data-skin0=next-rows]"),
            Action::Wait(Check::Text("[data-skin0=array] tbody td span", "33")),
            Action::Click("[data-skin0=prev-rows]"),
        ],
        checks: &[Check::Text("[data-skin0=array] tbody td span", "1")],
    },
    Case {
        name: "skin 0 asks before New scratchpad discards an edited formula",
        actions: &[
            Action::Formula("=6*7"),
            Action::Click("[data-skin0=new-draft]"),
            Action::Wait(Check::Rendered("[data-skin0=draft-replacement][open]", true)),
            Action::Keys("[data-skin0=keep-draft]", ESCAPE),
            Action::Wait(Check::Absent("[data-skin0=draft-replacement][open]")),
            Action::Wait(Check::Value("formula", "=6*7")),
            Action::Click("[data-skin0=new-draft]"),
            Action::Wait(Check::Rendered("[data-skin0=draft-replacement][open]", true)),
            Action::Click("[data-skin0=replace-draft]"),
        ],
        checks: &[Check::Value("formula", ""), Check::Absent("[data-skin0=draft-replacement][open]")],
    },
    Case {
        name: "skin 0 asks before opening a workbook over an edited formula",
        actions: &[
            Action::Formula("=6*7"),
            Action::Click("[data-skin0=export-workbook]"),
            Action::Wait(Check::Text("[aria-labelledby=dna-fe-files-heading] [aria-live]", "Workbook exported")),
            Action::Formula("=5"),
            Action::UploadDownloadTo("formula-explorer.xlsx", "[data-skin0=open-workbook]"),
            Action::Wait(Check::Rendered("[data-skin0=draft-replacement][open]", true)),
            Action::Click("[data-skin0=keep-draft]"),
            Action::Wait(Check::Value("formula", "=5")),
            Action::UploadDownloadTo("formula-explorer.xlsx", "[data-skin0=open-workbook]"),
            Action::Wait(Check::Rendered("[data-skin0=draft-replacement][open]", true)),
            Action::Click("[data-skin0=replace-draft]"),
            Action::Keys("formula", F9),
        ],
        checks: &[Check::Value("formula", "=6*7"), Check::Text("[data-skin0=raw]", "42")],
    },
    Case {
        name: "skin 0 shows function completion and first-argument help in the editor",
        actions: &[
            Action::Formula("=SUM"),
            Action::Wait(Check::Rendered("[data-onecalc=caret-overlay] [data-onecalc=completions]", true)),
            Action::Wait(Check::Text("completion-label", "SUM")),
            Action::Keys("formula", TAB),
            Action::Wait(Check::Value("formula", "=SUM(")),
            Action::Wait(Check::Text("active-parameter", "number1")),
            Action::Keys("formula", "1,2,3)"),
            Action::Keys("formula", F9),
        ],
        checks: &[
            Check::Value("formula", "=SUM(1,2,3)"),
            Check::Text("[data-skin0=raw]", "6"),
        ],
    },
    Case {
        name: "skin 0 starts a new scratchpad after adding an empty input row",
        actions: &[
            Action::Reload,
            Action::Wait(Check::Rendered("[data-skin0=more]", true)),
            Action::Click("[data-skin0=more]"),
            Action::Click("[data-skin0=new-draft]"),
            Action::Wait(Check::Value("formula", "")),
            // dc-5z659: the first Add opens the form on one empty row, the second adds a row.
            Action::Click("[data-skin0=add-input]"),
            Action::Wait(Check::Count("[aria-labelledby=dna-fe-inputs-heading] .dna-fe-input-row", 1)),
            Action::Click("[data-skin0=add-input]"),
            Action::Wait(Check::Count("[aria-labelledby=dna-fe-inputs-heading] .dna-fe-input-row", 2)),
            Action::Click("[data-skin0=new-draft]"),
        ],
        checks: &[
            Check::Absent("[data-skin0=draft-replacement][open]"),
            // The new scratchpad is a cold page again: Inputs · none.
            Check::Count("[aria-labelledby=dna-fe-inputs-heading] .dna-fe-input-row", 0),
            Check::Rendered("[data-skin0=inputs-none]", true),
        ],
    },
    // fxi1: the first screen (picks 3-5). On the bundle's own page (the mast, not the site header)
    // the editor, the answer and Start here are on the first screen at each size.
    Case {
        name: "skin 0 first screen at 1518x980: the formula, its answer and Start here",
        actions: &[Action::Window(1518, 980), Action::Wait(Check::Text("[data-skin0=raw]", "1580.1700587324092"))],
        checks: &[
            Check::Value("formula", "=PMT(6.5%/12, 30*12, -250000)"),
            Check::Starts("[data-skin0=caption]", "Monthly payment on a 250,000 loan"),
            Check::Js(
                "editor top <= 200, answer bottom <= 420, Start here on the first screen, rail level with the editor",
                "(function(){var r=function(s){return document.querySelector(s).getBoundingClientRect();};var e=r('[data-onecalc=formula]'),a=r('[data-skin0=answer]'),s=r('[data-skin0=start]'),l=r('.fx-rail');return e.top<=200&&a.bottom<=420&&s.bottom<=innerHeight&&Math.abs(l.top-e.top)<140&&l.left>e.right;})()",
            ),
            Check::Fits,
        ],
    },
    Case {
        name: "skin 0 first screen at 1280x720: Start here is above the fold",
        actions: &[Action::Window(1280, 720)],
        checks: &[
            Check::Js(
                "editor top <= 200, answer bottom <= 420, Start here bottom within 720",
                "(function(){var r=function(s){return document.querySelector(s).getBoundingClientRect();};var e=r('[data-onecalc=formula]'),a=r('[data-skin0=answer]'),s=r('[data-skin0=start]');return e.top<=200&&a.bottom<=420&&s.bottom<=innerHeight;})()",
            ),
            Check::Fits,
        ],
    },
    Case {
        name: "skin 0 first screen at 390x844: the rail folds into tabs directly under the answer",
        actions: &[Action::Window(390, 844)],
        checks: &[
            Check::Narrow(400),
            Check::Fits,
            Check::Js(
                "editor top <= 260, answer and the tabs on the first screen, tabs above Steps",
                "(function(){var r=function(s){return document.querySelector(s).getBoundingClientRect();};var e=r('[data-onecalc=formula]'),a=r('[data-skin0=answer]'),t=r('.fx-tabs'),st=r('[data-skin0=steps]');return e.top<=260&&a.bottom<=innerHeight&&t.height>0&&t.bottom<=innerHeight&&t.top>=a.bottom&&(st.height===0||st.top>=t.bottom);})()",
            ),
            Check::Js("the rail is not a column beside the formula", "getComputedStyle(document.querySelector('.fx-rail')).display==='contents'"),
        ],
    },
    // dc-klu6o: at 390 px the five starters wrap onto two lines, each whole inside the row, with
    // nothing scrolled out of sight.
    Case {
        name: "skin 0 at 390x844: Start here wraps onto two lines with every starter whole",
        actions: &[],
        checks: &[Check::Js(
            "five starters, inside the row, no sideways scroll, on two lines",
            "(function(){var o=document.querySelector('.fx-starters'),b=o.getBoundingClientRect(),s=[].slice.call(o.querySelectorAll('[data-skin0=starter]')),tops={};s.forEach(function(e){tops[Math.round(e.getBoundingClientRect().top)]=1;});return s.length===5&&o.scrollWidth<=o.clientWidth&&s.every(function(e){var r=e.getBoundingClientRect();return r.width>0&&r.left>=b.left-0.5&&r.right<=b.right+0.5;})&&Object.keys(tops).length===2;})()",
        )],
    },
    Case {
        name: "skin 0 at 390x844: the Inputs tab shows Inputs · none and Add, Steps hides",
        actions: &[Action::Click("[data-skin0=tab-inputs]")],
        checks: &[
            Check::Rendered("[data-skin0=inputs-none]", true),
            Check::Rendered("[data-skin0=add-input]", true),
            Check::Absent("[placeholder=TaxRate]"),
            Check::Rendered("[data-skin0=steps]", false),
            Check::Attr("[data-skin0=tab-inputs]", "aria-selected", "true"),
        ],
    },
    Case {
        name: "skin 0 at 390x844: the key bar shows only while editing, with ; and Calculate",
        actions: &[Action::Click("formula")],
        checks: &[
            Check::Rendered("[data-skin0=keybar]", true),
            Check::Js(
                "the key bar has ; and its fx and Calculate keys sit inside the screen",
                "(function(){var k=document.querySelector('[data-skin0=keybar]');var b=Array.prototype.slice.call(k.querySelectorAll('button'));var semi=b.some(function(x){return x.textContent===';';});var fixed=k.querySelectorAll('.fx-keybar-fixed');return semi&&fixed.length===2&&Array.prototype.every.call(fixed,function(f){var r=f.getBoundingClientRect();return r.right<=innerWidth&&r.left>=0;});})()",
            ),
        ],
    },
    // fxi1 pick 6: Automatic calculation, the slow-formula pause, Manual, and the Enter keys.
    Case {
        name: "skin 0 Automatic: typing =1+2 shows 3 with no key pressed, and no time for a fast formula",
        actions: &[Action::Window(1280, 900), Action::Formula("=1+2")],
        // dc-rgudu: the time shows only above 100 ms (the next case keeps the slow path's time).
        // dc-scfr4: the band is straight under the formula, tinted, with no line; the actions
        // follow it on the Display & settings row; Automatic shows no Calculate button; the band
        // glowed for the new answer. The phone key bar sits between the editor and the band in
        // the page but is not rendered at 1280 px, so the check takes the next rendered sibling.
        // The stored value, when it is the value shown, stays in the page inside a 1 px clipped
        // note (.fx-same): the check measures that note, not the value inside it.
        checks: &[
            Check::Text("[data-skin0=raw]", "3"),
            Check::Text("[data-skin0=answer-state]", "calculated"),
            Check::Absent("[data-skin0=evaluate]"),
            Check::Absent("[data-skin0=calc-mode]"),
            Check::Text("#fx-start-heading", "Formula Examples - Start Here"),
            Check::Js(
                "formula, then the band, then the action row holding Display & settings, Calculation Options, Share and Add-ins",
                "(function(){var q=function(s){return document.querySelector(s);};var ed=q('.fx-card .dna-fe-editor'),b=q('[data-skin0=answer]'),row=q('[data-skin0=action-row]');var n=ed.nextElementSibling;while(n&&n!==b&&n.getClientRects().length===0){n=n.nextElementSibling;}var under=n===b;var r=function(e){return e.getBoundingClientRect();};var inRow=['[data-skin0=display-toggle]','[data-skin0=calc-options]','[data-skin0=share]','[data-skin0=more]'].every(function(s){return row.contains(q(s));});return under&&inRow&&!q('.fx-card').contains(row)&&r(row).top>=r(b).bottom&&r(b).top>=r(ed).bottom;})()",
            ),
            Check::Js(
                "the band is tinted, about 20 px of space above and below the value, no border, and the value is monospace in the strongest ink",
                "(function(){var b=document.querySelector('[data-skin0=answer]'),c=getComputedStyle(b),v=getComputedStyle(document.querySelector('[data-skin0=formatted]'));var tint=c.backgroundColor!=='rgba(0, 0, 0, 0)'&&c.backgroundColor!=='transparent';var pad=Math.abs(parseFloat(c.paddingTop)-20)<=4&&Math.abs(parseFloat(c.paddingBottom)-20)<=4;var line=['Top','Right','Bottom','Left'].some(function(k){return c['border'+k+'Style']!=='none'&&parseFloat(c['border'+k+'Width'])>0;});return tint&&pad&&!line&&c.boxShadow==='none'&&/mono|Consolas/i.test(v.fontFamily)&&parseFloat(v.fontSize)>=27;})()",
            ),
            Check::Js(
                "the type is a small note on the line under the value, and the stored value is not shown when it is the value shown",
                "(function(){var q=function(s){return document.querySelector(s);};var n=q('[data-skin0=answer-notes]'),v=q('[data-skin0=formatted]').getBoundingClientRect(),t=q('[data-skin0=answer-type]');return n.contains(t)&&n.contains(q('[data-skin0=answer-state]'))&&t.getBoundingClientRect().top>=v.bottom-1&&parseFloat(getComputedStyle(t).fontSize)<14&&q('[data-skin0=raw]').parentElement.getBoundingClientRect().width<=1;})()",
            ),
            Check::Js("the band glowed for the new answer", "/^fx-glow-[ab]$/.test(getComputedStyle(document.querySelector('[data-skin0=answer]')).animationName)"),
        ],
    },
    Case {
        name: "skin 0 Automatic pauses after a slow calculation and keeps the last answer",
        actions: &[
            Action::Wait(Check::Js("a test's slow calculation", "(window.__onecalcSlowMs=400, true)")),
            Action::Formula("=2+2"),
            Action::Wait(Check::Js(
                "the 400 ms calculation is reported as slow",
                "/^calculated · 4\\d\\d ms \\(slow\\)$/.test(document.querySelector('[data-skin0=answer-state]').textContent)",
            )),
            Action::Keys("formula", "+1"),
            Action::PauseMillis(700),
        ],
        checks: &[
            Check::Text("[data-skin0=answer-state]", "Slow formula: Automatic calculation paused. Press Calculate."),
            Check::Text("[data-skin0=raw]", "4"),
            Check::Count("[data-skin0=answer] .fx-dim", 1),
            // dc-scfr4: Automatic shows Calculate when it will not run the formula itself.
            Check::Text("[data-skin0=evaluate]", "Calculate"),
        ],
    },
    Case {
        name: "skin 0 Calculate runs the paused formula and Automatic resumes",
        actions: &[
            Action::Wait(Check::Js("no slow calculation", "(delete window.__onecalcSlowMs, true)")),
            Action::Click("[data-skin0=evaluate]"),
            Action::Wait(Check::Text("[data-skin0=raw]", "5")),
            Action::Formula("=3*3"),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "9")],
    },
    // dc-scfr4: Calculation Options, as on Excel's Formulas tab: Automatic and Manual, the current
    // one checked; Manual puts Calculate Now beside it and shows an edited answer as out of date.
    Case {
        name: "skin 0 Manual: Calculation Options checks the mode, and an edit leaves the answer out of date",
        actions: &[
            Action::Click("[data-skin0=calc-options]"),
            Action::Wait(Check::Rendered("[data-skin0=calc-menu]", true)),
            Action::Wait(Check::Attr("[data-skin0=calc-auto]", "aria-checked", "true")),
            Action::Wait(Check::Attr("[data-skin0=calc-manual]", "aria-checked", "false")),
            Action::Click("[data-skin0=calc-manual]"),
            Action::Formula("=5*5"),
            Action::PauseMillis(600),
        ],
        checks: &[
            Check::Rendered("[data-skin0=calc-menu]", false),
            Check::Attr("[data-skin0=calc-manual]", "aria-checked", "true"),
            Check::Text("[data-skin0=evaluate]", "Calculate Now"),
            Check::Attr("[data-skin0=answer]", "data-phase", "stale"),
            Check::Text("[data-skin0=answer-state]", "Out of date: Manual calculation. Press F9 or Calculate Now."),
            Check::Text("[data-skin0=raw]", "9"),
            Check::Count("[data-skin0=answer] .fx-dim", 1),
            // dc-1oo1j: Format Stale Values is on unless turned off, so the stale answer is
            // struck through, as Excel draws a stale cell.
            Check::Attr("[data-skin0=calc-format-stale]", "aria-checked", "true"),
            Check::Attr("[data-skin0=answer]", "data-struck", "true"),
            Check::Computed("[data-skin0=formatted]", "text-decoration-line:line-through"),
        ],
    },
    Case {
        name: "skin 0 Manual: Enter calculates and writes the link",
        actions: &[Action::Keys("formula", "\u{E007}")],
        checks: &[
            Check::Text("[data-skin0=raw]", "25"),
            Check::Computed("[data-skin0=formatted]", "text-decoration-line:none"),
            Check::Value("formula", "=5*5"),
            Check::Js("the address holds the formula and the mode", "location.hash.indexOf('f=%3D5%2A5')===1&&location.hash.indexOf('calc=enter')>0"),
        ],
    },
    Case {
        name: "skin 0 Alt+Enter and Shift+Enter put a line break in the formula",
        actions: &[
            Action::Formula("=1+"),
            Action::KeyChord("\u{E00A}", "\u{E007}"),
            Action::Keys("formula", "2"),
            Action::KeyChord("\u{E008}", "\u{E007}"),
            Action::Keys("formula", "+3"),
        ],
        checks: &[Check::Value("formula", "=1+\n2\n+3")],
    },
    Case {
        name: "skin 0 remembers Manual in this browser; F9 and Calculate Now calculate",
        actions: &[
            Action::Reload,
            Action::Wait(Check::Attr("[data-skin0=calc-manual]", "aria-checked", "true")),
            Action::Formula("=6*6"),
            Action::PauseMillis(400),
            Action::Wait(Check::Attr("[data-skin0=answer]", "data-phase", "stale")),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=raw]", "36")),
            Action::Formula("=6*7"),
            Action::Wait(Check::Attr("[data-skin0=answer]", "data-phase", "stale")),
            Action::Click("[data-skin0=evaluate]"),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "42"), Check::Attr("[data-skin0=answer]", "data-phase", "settled")],
    },
    // dc-1oo1j (owner 2026-12-07): Format Stale Values, the check under the modes in Calculation
    // Options as in Excel, on unless turned off: a stale answer is struck through and F9 clears it;
    // off stops the drawing while the note still says the answer is out of date.
    Case {
        name: "skin 0 Manual: Format Stale Values strikes a stale answer through, F9 clears it, off draws none",
        actions: &[
            Action::Formula("=7*7"),
            Action::Wait(Check::Attr("[data-skin0=answer]", "data-phase", "stale")),
            Action::Wait(Check::Computed("[data-skin0=formatted]", "text-decoration-line:line-through")),
            Action::Keys("formula", F9),
            Action::Wait(Check::Text("[data-skin0=raw]", "49")),
            Action::Wait(Check::Computed("[data-skin0=formatted]", "text-decoration-line:none")),
            Action::Formula("=7*8"),
            Action::Wait(Check::Computed("[data-skin0=formatted]", "text-decoration-line:line-through")),
            Action::Click("[data-skin0=calc-options]"),
            Action::Wait(Check::Attr("[data-skin0=calc-format-stale]", "aria-checked", "true")),
            Action::Click("[data-skin0=calc-format-stale]"),
        ],
        checks: &[
            Check::Rendered("[data-skin0=calc-menu]", false),
            Check::Attr("[data-skin0=calc-format-stale]", "aria-checked", "false"),
            Check::Attr("[data-skin0=answer]", "data-phase", "stale"),
            Check::Text("[data-skin0=answer-state]", "Out of date: Manual calculation. Press F9 or Calculate Now."),
            Check::Text("[data-skin0=raw]", "49"),
            Check::Computed("[data-skin0=formatted]", "text-decoration-line:none"),
        ],
    },
    Case {
        name: "skin 0 remembers Format Stale Values off in this browser, and turns it back on",
        actions: &[
            Action::Reload,
            Action::Wait(Check::Attr("[data-skin0=calc-format-stale]", "aria-checked", "false")),
            Action::Keys("formula", F9),
            Action::Wait(Check::Attr("[data-skin0=answer]", "data-phase", "settled")),
            Action::Formula("=8*8"),
            Action::Wait(Check::Attr("[data-skin0=answer]", "data-phase", "stale")),
            Action::Wait(Check::Computed("[data-skin0=formatted]", "text-decoration-line:none")),
            Action::Click("[data-skin0=calc-options]"),
            Action::Click("[data-skin0=calc-format-stale]"),
        ],
        checks: &[
            Check::Attr("[data-skin0=calc-format-stale]", "aria-checked", "true"),
            Check::Attr("[data-skin0=answer]", "data-phase", "stale"),
            Check::Computed("[data-skin0=formatted]", "text-decoration-line:line-through"),
        ],
    },
    Case {
        name: "skin 0 switches back to Automatic",
        actions: &[
            Action::Click("[data-skin0=calc-options]"),
            Action::Click("[data-skin0=calc-auto]"),
            Action::Formula("=4+4"),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "8"), Check::Absent("[data-skin0=evaluate]")],
    },
    // fxi1 picks 7, 8: the steps come from the pass that gave the answer.
    Case {
        name: "skin 0 steps: =IF(TRUE,1,RAND()) answers 1 and RAND is not evaluated",
        actions: &[
            Action::Click("[data-skin0=calc-options]"),
            Action::Click("[data-skin0=calc-auto]"),
            Action::Formula("=IF(TRUE,1,RAND())"),
            Action::Click("[data-skin0=steps-toggle]"),
            Action::Wait(Check::Rendered("[data-skin0=outline]", true)),
        ],
        checks: &[
            Check::Text("[data-skin0=raw]", "1"),
            Check::Js(
                "the RAND() step is marked not evaluated and has no value",
                "(function(){var s=Array.prototype.filter.call(document.querySelectorAll('[data-skin0=step]'),function(li){return li.querySelector('.fx-step-text').textContent==='RAND()';});return s.length===1&&s[0].getAttribute('data-skipped')==='true'&&s[0].querySelector('[data-skin0=step-value]').textContent==='—';})()",
            ),
            Check::Js("the steps say they are the pass that gave the answer", "document.querySelector('[data-skin0=steps-note]').textContent.indexOf('It is the evaluation that gave the result shown')>=0"),
        ],
    },
    Case {
        name: "skin 0 steps: =IFERROR(1/0,0)+NA() is #N/A and nothing claims where the error came from",
        actions: &[Action::Formula("=IFERROR(1/0,0)+NA()"), Action::Wait(Check::Text("[data-skin0=raw]", "#N/A"))],
        checks: &[
            Check::Js(
                "no causal arrow or 'came from' line in the answer or the steps",
                "document.querySelector('[data-skin0=steps]').textContent.indexOf('came from')<0&&document.querySelector('[data-skin0=answer]').textContent.indexOf('came from')<0&&!document.querySelector('[data-origin]')",
            ),
            Check::Js(
                "the 1/0 step shows #DIV/0! and IFERROR's step shows 0",
                "(function(){var v=function(t){var li=Array.prototype.find.call(document.querySelectorAll('[data-skin0=step]'),function(li){return li.querySelector('.fx-step-text').textContent===t;});return li?li.querySelector('[data-skin0=step-value]').textContent:null;};return v('1/0')==='#DIV/0!'&&v('IFERROR(1/0,0)')==='0'&&v('NA()')==='#N/A';})()",
            ),
        ],
    },
    Case {
        name: "skin 0 steps: =IFERROR(1/0,7) is 7, and =IFERROR(NA(),0)+NA() lists both NA() calls",
        actions: &[
            Action::Formula("=IFERROR(1/0,7)"),
            Action::Wait(Check::Text("[data-skin0=raw]", "7")),
            Action::Formula("=IFERROR(NA(),0)+NA()"),
            Action::Wait(Check::Text("[data-skin0=raw]", "#N/A")),
        ],
        checks: &[
            Check::Js("two NA() steps, each #N/A", "Array.prototype.filter.call(document.querySelectorAll('[data-skin0=step]'),function(li){return li.querySelector('.fx-step-text').textContent==='NA()'&&li.querySelector('[data-skin0=step-value]').textContent==='#N/A';}).length===2"),
            Check::Js("no 'came from' line", "document.querySelector('[data-skin0=steps]').textContent.indexOf('came from')<0"),
        ],
    },
    Case {
        name: "skin 0 steps: Next and the arrow keys move the current step and light it in the formula",
        actions: &[
            Action::Formula("=1+2*3"),
            Action::Wait(Check::Text("[data-skin0=raw]", "7")),
            Action::Click("[data-skin0=step-next]"),
            Action::Wait(Check::Text("[data-skin0=step-position]", "2 of 2")),
            Action::Keys("[data-skin0=step][data-current=true] button", "\u{E013}"),
        ],
        checks: &[
            // 2*3 runs first, then 1+2*3; the arrow went back to 2*3, lit in the formula.
            Check::Text("[data-skin0=step-position]", "1 of 2"),
            Check::Count("[data-skin0=step][data-current=true]", 1),
            Check::Js("the lit part is 2*3", "Array.prototype.map.call(document.querySelectorAll('[data-onecalc=highlight] .oc-focus'),function(e){return e.textContent;}).join('')==='2*3'"),
            Check::Focused("[data-skin0=step][data-current=true] button"),
        ],
    },
    // fxi1 pick 12: the link grammar round trip.
    Case {
        name: "skin 0 link: inputs, format and 1904 dates travel in the link",
        actions: &[Action::FormulaLink("#f=%3D2%2AX&in.X=21&fmt=0.00&d1904=1")],
        checks: &[
            Check::Value("formula", "=2*X"),
            Check::Text("[data-skin0=formatted]", "42.00"),
            Check::Value("[placeholder=TaxRate]", "X"),
            Check::Value("[placeholder='0.065']", "21"),
            Check::Rendered("[data-skin0=marker-date-1904]", true),
        ],
    },
    Case {
        name: "skin 0 link: Share writes the visible formula, inputs and changed settings back",
        actions: &[Action::Keys("formula", "+1"), Action::Click("[data-skin0=share]")],
        checks: &[Check::Js(
            "the address holds f, in.X, fmt and d1904, and leaves the default locale out",
            "(function(){var h=location.hash;return h.indexOf('#f=%3D2%2AX%2B1')===0&&h.indexOf('in.X=21')>0&&h.indexOf('fmt=0.00')>0&&h.indexOf('d1904=1')>0&&h.indexOf('loc=')<0;})()",
        )],
    },
    Case {
        name: "skin 0 link: a second link in the same tab opens its formula",
        actions: &[
            Action::Wait(Check::Js("a later link in the same tab", "(location.hash='#f=%3D6%2A7', true)")),
            Action::Wait(Check::Value("formula", "=6*7")),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "42")],
    },
    // fxi1 pick 13: from the daily puzzle, guess first.
    Case {
        name: "skin 0 daily: guess=1 holds the answer back and offers the four choices",
        actions: &[Action::FormulaLink("#f=%3D1%2BTRUE&from=daily:newcomer-01&guess=1")],
        checks: &[
            Check::Rendered("[data-skin0=answer-held]", true),
            Check::Absent("[data-skin0=raw]"),
            Check::Count("[data-skin0=daily-choice]", 4),
            Check::Text("[data-skin0=announce]", ""),
            Check::Attr("[data-skin0=back-to-puzzle]", "href", "/daily/#p=newcomer-01"),
        ],
    },
    Case {
        name: "skin 0 daily: an edit is calculated and labelled as such; Restore puzzle holds it back again",
        actions: &[
            Action::Formula("=1+FALSE"),
            Action::Wait(Check::Text("[data-skin0=raw]", "1")),
        ],
        checks: &[Check::Rendered("[data-skin0=daily-edited]", true), Check::Rendered("[data-skin0=restore-puzzle]", true)],
    },
    Case {
        name: "skin 0 daily: after Restore puzzle and a guess, Excel's recorded answer sits beside the calculated one",
        actions: &[
            Action::Click("[data-skin0=restore-puzzle]"),
            Action::Wait(Check::Rendered("[data-skin0=answer-held]", true)),
            Action::Click("[data-skin0=daily-choice]"),
        ],
        checks: &[
            Check::Text("[data-skin0=daily-recorded]", "2"),
            Check::Text("[data-skin0=raw]", "2"),
            Check::Js("the address records the choice", "location.hash.indexOf('g=0')>0&&location.hash.indexOf('guess=1')<0"),
        ],
    },
    Case {
        name: "skin 0 daily: Try next waits for the guess",
        actions: &[Action::FormulaLink("#f=%3D%22abc%22%3D%22ABC%22&from=daily:newcomer-03&guess=1")],
        checks: &[
            Check::Count("[data-skin0=daily-choice]", 4),
            Check::Absent("[data-skin0=try-next]"),
        ],
    },
    Case {
        name: "skin 0 daily: after the guess, Try next offers a follow-up formula",
        actions: &[Action::Click("[data-skin0=daily-choice]")],
        checks: &[
            Check::Text("[data-skin0=try-next]", "=EXACT(\"abc\",\"ABC\")"),
            Check::Text("[data-skin0=daily-recorded]", "TRUE"),
        ],
    },
    // fxi1 pick 14: from the Handbook and back.
    Case {
        name: "skin 0 Handbook: the link back to the function's Try it, and each function's Handbook page",
        actions: &[Action::FormulaLink("#f=%3DROUND%28-7.25%2C1%29&from=handbook:ROUND")],
        checks: &[
            Check::Text("[data-skin0=raw]", "-7.3"),
            Check::Attr("[data-skin0=back-to-handbook]", "href", "https://handbook.dnacalc.com/functions/ROUND.html#try-it"),
            Check::Attr("[data-skin0=used-function][data-function=ROUND] a", "href", "https://handbook.dnacalc.com/functions/ROUND.html"),
        ],
    },
    Case {
        name: "skin 0 Handbook: the function under the caret links to its page",
        actions: &[Action::Formula("=PMT(0.05/12,360,"), Action::Wait(Check::Text("active-parameter", "pv"))],
        checks: &[Check::Attr("[data-skin0=handbook-link]", "href", "https://handbook.dnacalc.com/functions/PMT.html")],
    },
    // fxi1 pick 11: a syntax problem, #NAME? and a workbook refusal are three states.
    Case {
        name: "skin 0 states: a syntax problem has its own words",
        actions: &[Action::Formula("=1+"), Action::Keys("formula", F9)],
        checks: &[Check::Starts("[data-skin0=syntax]", "This formula has a problem."), Check::Absent("[data-skin0=raw]")],
    },
    Case {
        name: "skin 0 states: an unknown name is #NAME? with an offer to give it a value",
        actions: &[Action::Formula("=TaxRate*100"), Action::Wait(Check::Text("[data-skin0=raw]", "#NAME?"))],
        checks: &[
            Check::Text("[data-skin0=give-value]", "Give TaxRate a value"),
            Check::Text("[data-skin0=error-meaning]", "a name or function Excel does not know"),
        ],
    },
    Case {
        name: "skin 0 states: an unknown function is #NAME? with no offer",
        actions: &[Action::Formula("=MISPLED(1)"), Action::Wait(Check::Text("[data-skin0=raw]", "#NAME?"))],
        checks: &[Check::Absent("[data-skin0=give-value]")],
    },
    Case {
        name: "skin 0 states: a cell reference needs a workbook, with Copy formula and no named input for A1",
        actions: &[Action::Formula("=A1*2"), Action::Keys("formula", F9)],
        checks: &[
            Check::Starts("[data-skin0=workbook-required]", "Needs a workbook."),
            Check::Absent("[data-skin0=give-value]"),
            Check::Absent("[data-skin0=raw]"),
        ],
    },
    Case {
        name: "skin 0 states: an empty formula asks for one",
        actions: &[Action::Formula("="), Action::Keys("formula", "\u{E003}")],
        checks: &[Check::Text("[data-skin0=answer-state]", "Type a formula, starting with =")],
    },
    Case {
        name: "skin 0 states: Give a value adds the name to Inputs and the answer follows",
        actions: &[
            Action::Formula("=TaxRate*100"),
            Action::Wait(Check::Text("[data-skin0=give-value]", "Give TaxRate a value")),
            Action::Click("[data-skin0=give-value]"),
            Action::Into("[data-skin0=input-row]:last-of-type [placeholder='0.065']", "0.5"),
        ],
        checks: &[Check::Text("[data-skin0=raw]", "50")],
    },
    // fxi1 pick 22: accessibility.
    Case {
        name: "skin 0 accessibility: one h1, one main, the editor is a textbox with an id",
        actions: &[],
        checks: &[
            Check::Js("one h1 and one main landmark", "document.querySelectorAll('h1').length===1&&document.querySelectorAll('main').length===1"),
            Check::Role("formula", "textbox"),
            Check::Attr("formula", "id", "formula"),
        ],
    },
    Case {
        name: "skin 0 accessibility: the completion list is named by aria-controls and its option by aria-activedescendant",
        actions: &[Action::Formula("=ROU"), Action::Wait(Check::Rendered("[data-onecalc=completions]", true))],
        checks: &[
            Check::Attr("formula", "aria-controls", "formula-completions"),
            Check::Attr("formula", "aria-activedescendant", "formula-completion-0"),
            Check::Count("#formula-completions #formula-completion-0", 1),
        ],
    },
    Case {
        name: "skin 0 accessibility: Display opens with its state in its label",
        actions: &[Action::Keys("formula", ESCAPE), Action::Formula("=1"), Action::Click("[data-skin0=display-toggle]")],
        checks: &[
            Check::Starts("[data-skin0=display-toggle]", "Display & settings · General · English (US) · 1900 dates"),
            Check::Attr("[data-skin0=display-toggle]", "aria-expanded", "true"),
            Check::Rendered("[data-skin0=locale]", true),
        ],
    },
    // dc-4lz0c: every context bar closes, with its × button or Escape; the address, Share and a
    // reload then carry the formula without the puzzle, Handbook or plate context.
    Case {
        name: "skin 0 close: the puzzle bar names its level and has a close button named for it",
        actions: &[Action::FormulaLink("#f=%3D1%2BTRUE&from=daily:newcomer-01&guess=1")],
        checks: &[
            Check::Rendered("[data-skin0=answer-held]", true),
            // dc-vmsqt: the level in words; 'Puzzle of the day' only on the day daily.js shows it.
            Check::Js(
                "the bar says 'Newcomer level · Coercion'",
                "/^(Puzzle of the day|Puzzle) · Newcomer level · Coercion$/.test(document.querySelector('[data-skin0=daily-meta]').textContent)",
            ),
            Check::Text("[data-skin0=daily-question]", "Can you add TRUE to a number?"),
            Check::Name("[data-skin0=close-context]", "Close the puzzle"),
            Check::Text("[data-skin0=close-context]", "×"),
        ],
    },
    Case {
        name: "skin 0 close: closing the puzzle before a guess shows the answer and drops the puzzle from the address",
        actions: &[Action::Click("[data-skin0=close-context]")],
        checks: &[
            Check::Absent("[data-skin0=context-daily]"),
            Check::Text("[data-skin0=raw]", "2"),
            Check::Js("the address holds the formula only", "location.hash==='#f=%3D1%2BTRUE'"),
        ],
    },
    Case {
        name: "skin 0 close: Share after closing carries no from=",
        actions: &[Action::Keys("formula", "+1"), Action::Click("[data-skin0=share]")],
        checks: &[Check::Js(
            "the shared address has the edited formula and no puzzle",
            "location.hash==='#f=%3D1%2BTRUE%2B1'",
        )],
    },
    Case {
        name: "skin 0 close: a reload after closing shows no bar",
        actions: &[
            // A real reload: navigating to the same address with a fragment would only scroll.
            Action::Wait(Check::Js(
                "the page reloads",
                "(window.__beforeReload=1, setTimeout(function(){location.reload();}, 0), true)",
            )),
            Action::Wait(Check::Js(
                "the reloaded page is ready",
                "!window.__beforeReload&&document.documentElement.getAttribute('data-onecalc-ready')==='true'",
            )),
        ],
        checks: &[
            Check::Value("formula", "=1+TRUE+1"),
            Check::Text("[data-skin0=raw]", "3"),
            Check::Absent("[data-skin0=context-daily]"),
        ],
    },
    Case {
        name: "skin 0 close: closing the puzzle after a guess drops the guess from the address",
        actions: &[
            Action::FormulaLink("#f=%3D1%2BTRUE&from=daily:newcomer-01&guess=1"),
            Action::Click("[data-skin0=daily-choice]"),
            Action::Wait(Check::Rendered("[data-skin0=daily-verdict]", true)),
            Action::Click("[data-skin0=close-context]"),
        ],
        checks: &[
            Check::Absent("[data-skin0=context-daily]"),
            Check::Text("[data-skin0=raw]", "2"),
            Check::Js("the address holds the formula only", "location.hash==='#f=%3D1%2BTRUE'"),
        ],
    },
    Case {
        name: "skin 0 close: Escape in the puzzle bar closes it and puts focus in the formula",
        actions: &[
            Action::FormulaLink("#f=%3D1%2BTRUE&from=daily:newcomer-01&guess=1"),
            Action::Keys("[data-skin0=daily-choice]", ESCAPE),
        ],
        checks: &[
            Check::Absent("[data-skin0=context-daily]"),
            Check::Text("[data-skin0=raw]", "2"),
            Check::Js("the address holds the formula only", "location.hash==='#f=%3D1%2BTRUE'"),
            Check::Focused("formula"),
        ],
    },
    Case {
        name: "skin 0 close: the Handbook bar closes and the address keeps the formula only",
        actions: &[
            Action::FormulaLink("#f=%3DROUND%28-7.25%2C1%29&from=handbook:ROUND"),
            Action::Wait(Check::Name("[data-skin0=close-context]", "Close the Handbook example")),
            Action::Click("[data-skin0=close-context]"),
        ],
        checks: &[
            Check::Absent("[data-skin0=context-handbook]"),
            Check::Text("[data-skin0=raw]", "-7.3"),
            Check::Js("the address holds the formula only", "location.hash==='#f=%3DROUND%28-7.25%2C1%29'"),
        ],
    },
    Case {
        name: "skin 0 close: the gallery plate bar closes the same way",
        actions: &[
            Action::FormulaLink("#f=%3D1&from=plate:lambda-factorial"),
            Action::Wait(Check::Name("[data-skin0=close-context]", "Close the gallery plate")),
            Action::Click("[data-skin0=close-context]"),
        ],
        checks: &[
            Check::Absent("[data-skin0=context-plate]"),
            Check::Js("the address holds the formula only", "location.hash==='#f=%3D1'"),
        ],
    },
    // dc-cj2p5: content is set apart by space, type and a background shift, not by lines. Lines
    // stay where they mean something: the formula field and text inputs (and grid cells, focus
    // rings). Button text keeps 4.5:1 on its own fill in the light and the dark theme.
    Case {
        name: "skin 0 draws no borders on panels, cards, shelves or buttons; inputs keep theirs (dc-cj2p5)",
        actions: &[
            Action::Wait(Check::Rendered("[data-skin0=start]", true)),
            Action::Click("[data-skin0=display-toggle]"),
            Action::Wait(Check::Rendered("[data-skin0=format]", true)),
        ],
        checks: &[
            Check::Js(
                "no border or shadow on the card, answer, rail, function card, Display shelf, starters or buttons; the formula field and text inputs keep a line",
                "(function(){var side=['Top','Right','Bottom','Left'];var drawn=function(e){var c=getComputedStyle(e);return side.some(function(k){return c['border'+k+'Style']!=='none'&&parseFloat(c['border'+k+'Width'])>0&&c['border'+k+'Color']!=='rgba(0, 0, 0, 0)';});};var q=function(s){return [].slice.call(document.querySelectorAll(s));};var plain=['.fx-card','.fx-answer','.fx-answer-body','.fx-rail','.fx-fncard','.fx-display','[data-skin0=starter]','[data-skin0=display-toggle]','[data-skin0=add-input]','.fx-toolbar button','[data-skin0=format-preset]'];var lined=['.oc-editor','[data-skin0=find-function]','[data-skin0=format]'];return plain.every(function(s){var l=q(s);return l.length>0&&l.every(function(e){return !drawn(e)&&getComputedStyle(e).boxShadow==='none';});})&&lined.every(function(s){var l=q(s);return l.length>0&&l.every(drawn);});})()",
            ),
            Check::Js(
                "button text is at least 4.5:1 on its background in the light and the dark theme",
                "(function(){var lum=function(s){var m=s.match(/[\\d.]+/g).map(Number);var f=function(v){v/=255;return v<=0.03928?v/12.92:Math.pow((v+0.055)/1.055,2.4);};return 0.2126*f(m[0])+0.7152*f(m[1])+0.0722*f(m[2]);};var opaque=function(s){var m=s.match(/[\\d.]+/g);return m&&(m.length<4||Number(m[3])>0);};var bg=function(e){while(e&&!opaque(getComputedStyle(e).backgroundColor)){e=e.parentElement;}return e?getComputedStyle(e).backgroundColor:'rgb(255, 255, 255)';};var ratio=function(a,b){var x=lum(a),y=lum(b);return (Math.max(x,y)+0.05)/(Math.min(x,y)+0.05);};var root=document.documentElement,old=root.getAttribute('data-dna-theme'),ok=true;['cockpit-light','cockpit-dark'].forEach(function(t){root.setAttribute('data-dna-theme',t);['[data-skin0=starter]','[data-skin0=display-toggle]','[data-skin0=add-input]','.fx-toolbar button','[data-skin0=format-preset]'].forEach(function(s){[].slice.call(document.querySelectorAll(s)).forEach(function(e){if(ratio(getComputedStyle(e).color,bg(e))<4.5)ok=false;});});});if(old===null)root.removeAttribute('data-dna-theme');else root.setAttribute('data-dna-theme',old);return ok;})()",
            ),
        ],
    },
];

/// Groups whose name ends in `-browser` need the browser's own download (Save writes a file the
/// page offers); the desktop exe's Save is a native dialog, which needs a person, so the
/// WebView2 run leaves those groups out.
pub(crate) const ONECALC_GROUPS: &[CaseGroup] = &[
    CaseGroup {
        name: "formulas",
        start: 0,
        end: 28,
        core: 5,
        setup: &[],
    },
    CaseGroup {
        name: "vba",
        start: 28,
        end: 32,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "files",
        start: 32,
        end: 36,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "sessions-browser",
        start: 36,
        end: 51,
        core: 3,
        setup: &[Action::Formula("=Spin()")],
    },
    CaseGroup {
        name: "evaluation-context",
        start: 51,
        end: 52,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "friendly-functions-browser",
        start: 52,
        end: 55,
        core: 3,
        setup: &[],
    },
    CaseGroup {
        name: "completion-repair",
        start: 55,
        end: 57,
        core: 2,
        setup: &[],
    },
    CaseGroup {
        name: "formula-work",
        start: 57,
        end: 76,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "format-work",
        start: 76,
        end: 79,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "file-forms",
        start: 79,
        end: 81,
        core: 0,
        setup: &[Action::Grid("A1", "7")],
    },
    CaseGroup {
        name: "format-files-browser",
        start: 81,
        end: 83,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "addins",
        start: 83,
        end: 84,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "stack-margin",
        start: 84,
        end: 85,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "inputs-area",
        start: 85,
        end: 92,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "array-scroll",
        start: 92,
        end: 98,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "caret-popup",
        start: 98,
        end: 106,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "formatting-panels",
        start: 106,
        end: 121,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0",
        start: 121,
        end: 132,
        core: 4,
        setup: &[
            Action::FormulaLink("#f=%3D1%2B2"),
            Action::Click("[data-skin0=display-toggle]"),
            Action::Click("[data-skin0=more]"),
        ],
    },
    CaseGroup {
        name: "skin-0-default",
        start: 132,
        end: 141,
        core: 7,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-files-browser",
        start: 141,
        end: 143,
        core: 2,
        setup: &[Action::Click("[data-skin0=more]")],
    },
    CaseGroup {
        name: "format-lab",
        start: 143,
        end: 146,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "detach",
        start: 146,
        end: 150,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "ribbon",
        start: 150,
        end: ONECALC_CASES.len() - 66,
        core: 0,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-array",
        start: ONECALC_CASES.len() - 66,
        end: ONECALC_CASES.len() - 55,
        core: 2,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-array-browser",
        start: ONECALC_CASES.len() - 55,
        end: ONECALC_CASES.len() - 53,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-pinned-array",
        start: ONECALC_CASES.len() - 53,
        end: ONECALC_CASES.len() - 52,
        core: 1,
        setup: &[Action::Click("[data-skin0=more]")],
    },
    CaseGroup {
        name: "skin-0-new-draft",
        start: ONECALC_CASES.len() - 52,
        end: ONECALC_CASES.len() - 51,
        core: 1,
        setup: &[Action::Click("[data-skin0=more]")],
    },
    CaseGroup {
        name: "skin-0-replace-workbook-browser",
        start: ONECALC_CASES.len() - 51,
        end: ONECALC_CASES.len() - 50,
        core: 1,
        setup: &[Action::Click("[data-skin0=more]")],
    },
    CaseGroup {
        name: "skin-0-completion",
        start: ONECALC_CASES.len() - 50,
        end: ONECALC_CASES.len() - 49,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-empty-draft-inputs",
        start: ONECALC_CASES.len() - 49,
        end: ONECALC_CASES.len() - 48,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-first-screen",
        start: ONECALC_CASES.len() - 48,
        end: ONECALC_CASES.len() - 42,
        core: 2,
        // A first visit: no saved draft and no remembered mode from an earlier group.
        setup: &[Action::Wait(Check::Js("a first visit", "(localStorage.clear(), true)")), Action::Reload],
    },
    CaseGroup {
        name: "skin-0-calc-mode",
        start: ONECALC_CASES.len() - 42,
        end: ONECALC_CASES.len() - 32,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-steps",
        start: ONECALC_CASES.len() - 32,
        end: ONECALC_CASES.len() - 28,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-link",
        start: ONECALC_CASES.len() - 28,
        end: ONECALC_CASES.len() - 25,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-daily",
        start: ONECALC_CASES.len() - 25,
        end: ONECALC_CASES.len() - 20,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-handbook",
        start: ONECALC_CASES.len() - 20,
        end: ONECALC_CASES.len() - 18,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-states",
        start: ONECALC_CASES.len() - 18,
        end: ONECALC_CASES.len() - 12,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-accessibility",
        start: ONECALC_CASES.len() - 12,
        end: ONECALC_CASES.len() - 9,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-close",
        start: ONECALC_CASES.len() - 9,
        end: ONECALC_CASES.len() - 5,
        core: 2,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-close-guess",
        start: ONECALC_CASES.len() - 5,
        end: ONECALC_CASES.len() - 3,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-close-links",
        start: ONECALC_CASES.len() - 3,
        end: ONECALC_CASES.len() - 1,
        core: 1,
        setup: &[],
    },
    CaseGroup {
        name: "skin-0-no-borders",
        start: ONECALC_CASES.len() - 1,
        end: ONECALC_CASES.len(),
        core: 1,
        setup: &[],
    },
];
