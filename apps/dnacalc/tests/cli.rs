//! The `dnacalc` command on repository fixtures (dc-icq4.1), through the library entry the binary
//! calls (`dnacalc::run`), so the tests drive the route the command runs.
//!
//! Native-only: reads fixtures from the checkout, writes files and uses a large stack.
#![cfg(not(target_arch = "wasm32"))]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[path = "../../../crates/calc-doc/tests/xls_kit/mod.rs"]
mod xls_kit;
#[path = "support/vba_addin.rs"]
mod vba_addin_fixture;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn inbook(name: &str) -> String {
    root()
        .join("crates/calc-vba/tests/corpus/inbook")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// Runs the command on a big stack, as the binary does; the JSON document it printed (or null) and
/// its exit code.
fn dnacalc(args: &[&str]) -> (Value, u8, String) {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = dnacalc::run(&args, &mut out, &mut err);
            let out = String::from_utf8(out).unwrap();
            let json = serde_json::from_str(&out).unwrap_or(Value::Null);
            (json, code, out + &String::from_utf8(err).unwrap())
        })
        .unwrap()
        .join()
        .unwrap()
}

fn temp(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("dnacalc-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().into_owned()
}

fn count(report: &Value, key: &str) -> u64 {
    report[key].as_u64().unwrap_or_else(|| panic!("{key} in {report}"))
}

#[test]
fn legacy_save_as_rebases_relative_file_hyperlinks() {
    use calc_doc::model::value::{IdAllocator, SheetId};
    use std::sync::Arc;
    use xls_kit::{Sheet, hlink_file, hlink_location, hlink_url, xls};

    let root = PathBuf::from(temp("legacy-link-save-as"));
    let input = root.join("source/original.xls");
    let forward = "../targets/target-é-東.txt";
    let backslash = "..\\targets\\target-é-東.txt";
    let mut parent_moniker = hlink_file((1, 0), "relative.txt", Some("targets\\target-é-東.txt"), "Links!C3");
    parent_moniker[52..54].copy_from_slice(&1u16.to_le_bytes()); // FileMoniker.cAnti
    let links = [
        hlink_file((0, 0), "relative.txt", Some(forward), "Links!C2"),
        parent_moniker,
        hlink_location((2, 0), "Links!C4"),
        hlink_url((3, 0), "https://example.test/target", None, None),
    ]
    .concat();
    std::fs::create_dir_all(input.parent().unwrap()).unwrap();
    std::fs::write(&input, xls(false, &[], &[Sheet::worksheet("Links", links)])).unwrap();

    let mut actual = Vec::new();
    for name in ["source/same.xlsx", "sibling/saved.xlsx", "destination/more/deep/different.xlsx"] {
        let output = root.join(name);
        std::fs::create_dir_all(output.parent().unwrap()).unwrap();
        let (_, code, text) = dnacalc(&[
            "recalc", input.to_str().unwrap(), "--out", output.to_str().unwrap(), "--json",
        ]);
        assert_eq!(code, 0, "{text}");
        let saved = Arc::new(calc_doc::MemorySource::new(std::fs::read(output).unwrap()));
        let doc = calc_doc::open(saved, &calc_doc::OpenPolicy::default()).unwrap();
        let loaded = calc_doc::load(&doc, &mut IdAllocator::<SheetId>::new()).unwrap();
        let links = &loaded.sheets()[0].review().links;
        let locations: Vec<_> = links.iter().map(|link| link.location.as_deref()).collect();
        assert_eq!(locations, [Some("Links!C2"), Some("Links!C3"), Some("Links!C4"), None]);
        actual.push(links.iter().map(|link| link.target.clone()).collect::<Vec<_>>());
    }
    let deep = "../../../targets/target-é-東.txt";
    let expected = [[forward, backslash], [forward, backslash], [deep, deep]].map(|[a, b]| {
        vec![Some(a.to_owned()), Some(b.to_owned()), None, Some("https://example.test/target".into())]
    });
    assert_eq!(actual, expected);
}

#[test]
fn version_is_the_workspace_version() {
    let (_, code, text) = dnacalc(&["--version"]);
    assert_eq!(code, 0);
    assert_eq!(text.trim(), concat!("dnacalc ", env!("CARGO_PKG_VERSION")));
}

#[test]
fn portability_reports_source_procedures_for_all_host_profiles() {
    let book = inbook("dna-simple.xlsm");
    let (report, code, text) =
        dnacalc(&["portability", &book, "--host", "all", "--json"]);
    assert_eq!(code, 0, "{text}");
    let profiles = report["profiles"].as_array().expect("one report per profile");
    assert_eq!(profiles.len(), 7);
    let linux = profiles.iter().find(|entry| entry["host"] == "linux").unwrap();
    assert!(
        linux["vba"]["procedures"].as_array().unwrap().iter().any(|entry| {
            entry["module"] == "DnaSimple"
                && entry["procedure"] == "SimpleNeg"
                && entry["status"] == "runs"
        }),
        "{linux}"
    );
}

#[test]
fn portability_lists_dormant_references_without_blocking_independent_entries() {
    let book = root()
        .join("apps/dnacalc/tests/fixtures/dormant-references.xlsm");
    let book = book.to_str().unwrap();
    let (report, code, text) = dnacalc(&["portability", book, "--host", "all", "--json"]);
    assert_eq!(code, 0, "{text}");
    let profiles = report["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 7);
    for profile in profiles {
        assert_eq!(profile["review"], "unknown_references", "{profile}");
        let references = profile["unknown_references"].as_array().unwrap();
        assert_eq!(references.len(), 2, "{profile}");
        assert_eq!(references[0]["name"], "SyntheticDormantOne");
        assert_eq!(references[1]["name"], "SyntheticDormantTwo");
        assert!(profile["vba"]["procedures"].as_array().unwrap().iter().any(|entry| {
            entry["procedure"] == "StillRuns" && entry["status"] == "runs"
        }), "{profile}");
    }
    let (_, code, text) = dnacalc(&["portability", book, "--host", "server"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(text.lines().filter(|line| line.starts_with("  Dormant reference ")).count(), 2, "{text}");
}

#[test]
fn portability_joins_descriptor_needs_and_host_profiles_per_entry() {
    let book = dialog_workbook(
        "portability-descriptor-needs.xlsm",
        r#"Public Sub PureCell()
    Range("A1").Value = 42
End Sub

Public Sub AlwaysXll()
    Application.RegisterXLL "demo.xll"
End Sub

Public Sub MaybeXll(ByVal flag As Boolean)
    If flag Then
        Application.RegisterXLL "demo.xll"
    End If
End Sub

Public Sub CallsAlwaysXll()
    AlwaysXll
End Sub

Public Sub ShowsDialog()
    MsgBox "hello"
End Sub

Public Sub AsksForFile()
    Dim picked As Variant
    picked = Application.GetOpenFilename
End Sub
"#,
    );
    let (report, code, text) = dnacalc(&["portability", &book, "--host", "all", "--json"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        report["object_model_needs"].is_array(),
        "expected joined object_model_needs array, got: {report}"
    );
    let profiles = report["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 7);

    let status = |host: &str, proc_name: &str| -> String {
        let profile = profiles
            .iter()
            .find(|p| p["host"] == host)
            .unwrap_or_else(|| panic!("missing host {host}"));
        profile["vba"]["procedures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["procedure"] == proc_name)
            .unwrap_or_else(|| panic!("missing procedure {proc_name} on {host}: {profile}"))["status"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    for host in ["windows", "macos", "linux", "server", "web-hosted", "web-wasm", "wasi"] {
        assert_eq!(status(host, "PureCell"), "runs", "PureCell on {host}");
    }
    assert_eq!(status("windows", "AlwaysXll"), "runs");
    assert_eq!(status("windows", "MaybeXll"), "runs");
    assert_eq!(status("windows", "CallsAlwaysXll"), "runs");
    for host in ["macos", "linux", "server", "web-hosted", "web-wasm", "wasi"] {
        assert_eq!(status(host, "AlwaysXll"), "cannot_run", "AlwaysXll on {host}");
        assert_eq!(status(host, "MaybeXll"), "may_stop", "MaybeXll on {host}");
        assert_eq!(status(host, "CallsAlwaysXll"), "cannot_run", "CallsAlwaysXll on {host}");
    }
    for host in ["windows", "macos", "linux", "web-hosted"] {
        assert_eq!(status(host, "ShowsDialog"), "runs", "ShowsDialog on {host}");
        assert_eq!(status(host, "AsksForFile"), "runs", "AsksForFile on {host}");
    }
    assert_eq!(status("web-wasm", "AsksForFile"), "runs");
    for host in ["server", "wasi"] {
        assert_eq!(status(host, "ShowsDialog"), "cannot_run", "ShowsDialog on {host}");
        assert_eq!(status(host, "AsksForFile"), "cannot_run", "AsksForFile on {host}");
    }
    assert_eq!(status("web-wasm", "ShowsDialog"), "cannot_run");

    let windows = profiles.iter().find(|p| p["host"] == "windows").unwrap();
    let linux = profiles.iter().find(|p| p["host"] == "linux").unwrap();
    assert_eq!(windows["review"], "runs", "{windows}");
    assert_eq!(linux["review"], "some_cannot_run", "{linux}");
    assert!(
        linux["object_model_needs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|need| need["member"] == "_Application.RegisterXLL (Method)" && need["verdict"] == "reject"),
        "{linux}"
    );
}

#[test]
fn help_names_every_command_and_option() {
    let (_, code, text) = dnacalc(&["--help"]);
    assert_eq!(code, 0);
    for word in ["recalc", "diff", "get", "text", "set", "run", "--macro", "--macro-level", "--addin", "guarded", "--json", "--out"] {
        assert!(text.contains(word), "{word} in the help");
    }
}

/// The corpus runner's recorded count for the in-book dna-simple project (`baseline.json`, route
/// xlsm: 109 matched, nothing else) is reproduced by `diff` over the same workbook, whose cached
/// values Excel saved.
#[test]
fn diff_reproduces_the_vba_corpus_baseline_for_dna_simple() {
    let baseline: Value = serde_json::from_slice(
        &std::fs::read(root().join("crates/calc-vba/tests/corpus/baseline.json")).unwrap(),
    )
    .unwrap();
    let recorded = &baseline["common"]["dna-simple/xlsm"];
    let (report, code, _) = dnacalc(&["diff", &inbook("dna-simple.xlsm"), "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["macros"]["level"], "guarded");
    assert_eq!(report["macros"]["policy"], "guarded");
    for key in ["matched", "mismatched", "refused", "missing"] {
        assert_eq!(count(&report, key), recorded[key].as_u64().unwrap(), "{key}");
    }
    assert_eq!(count(&report, "formula_cells"), 109);
    assert_eq!(report["pass_rate"], 1.0);
    assert_eq!(report["cells"].as_array().unwrap().len(), 109);
}

/// With the macro level off (the default) the project does not run, so its functions are
/// unknown to the engine and every cell is a counted refusal, never a pass.
#[test]
fn diff_with_macros_off_refuses_every_project_function_cell() {
    let (report, code, _) = dnacalc(&["diff", &inbook("dna-simple.xlsm"), "--json"]);
    assert_eq!(code, 1);
    assert_eq!(count(&report, "matched"), 0);
    assert_eq!(count(&report, "refused"), 109);
    assert_eq!(report["macros"]["ran"], false);
    assert_eq!(report["pass_rate"], 0.0);
    assert_eq!(count(&report, "fail"), 109);
}

/// A differing cell is reported with both values and the comparison's class: dna-examples holds
/// `ThisWorkbook.Name`, which Excel cached as the name the file had when it was saved.
#[test]
fn diff_reports_a_differing_cell_with_both_values() {
    let (report, code, _) = dnacalc(&["diff", &inbook("dna-examples.xlsm"), "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 1);
    assert_eq!(count(&report, "mismatched"), 1);
    assert_eq!(count(&report, "matched") + count(&report, "mismatched"), count(&report, "formula_cells"));
    let row = report["cells"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["status"] == "mismatched")
        .unwrap();
    assert_eq!(row["cached"]["value"], "Book30");
    assert_eq!(row["calculated"]["value"], "dna-examples.xlsm");
    assert_eq!(row["detail"], "Text");
}

#[test]
fn run_calls_a_project_function_under_each_macro_level() {
    let book = inbook("dna-simple.xlsm");
    let (report, code, _) = dnacalc(&["run", &book, "--macro", "DnaSimple.SimpleNeg", "--arg", "4", "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["type"], "number");
    assert_eq!(report["result"]["value"], -4.0);
    assert_eq!(report["macros"]["level"], "guarded");
    assert_eq!(report["macros"]["policy"], "guarded");
    // The former name `safe` remains accepted as an alias for `guarded` (dc-8ovd).
    let (report, code, _) = dnacalc(&["run", &book, "--macro", "DnaSimple.SimpleNeg", "--arg", "4", "--macro-level", "safe", "--json"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["value"], -4.0);
    assert_eq!(report["macros"]["level"], "guarded");
    assert_eq!(report["macros"]["policy"], "guarded");
    let (report, code, _) = dnacalc(&["run", &book, "--macro", "DnaSimple.SimpleUpper", "--arg", "abc", "--macro-level", "unguarded", "--json"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["value"], "ABC");
    assert_eq!(report["macros"]["policy"], "full");
    // The default level is off: a typed refusal, exit 2, and nothing runs.
    let (report, code, _) = dnacalc(&["run", &book, "--macro", "DnaSimple.SimpleNeg", "--arg", "4", "--json"]);
    assert_eq!(code, 2);
    assert!(report["error"].as_str().unwrap().contains("macro security is Off"));
    // A function the project does not have is refused, not invented.
    let (report, code, _) = dnacalc(&["run", &book, "--macro", "DnaSimple.NoSuchProc", "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 2, "{report}");
}

fn dialog_workbook(file: &str, source: &str) -> String {
    let path = temp(file);
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Dialogs",
        kind: calc_doc::SourceModuleKind::Standard,
        source,
    }])
    .unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A saved file is of the kind that its name says, as Excel demands. One that holds no macros is written without them,
/// and the person is told.
#[test]
fn dc_1nzde__the_name_of_the_saved_file_says_its_format() {
    use calc_doc::model::value::{IdAllocator, SheetId};
    use std::sync::Arc;
    let book = dialog_workbook("named-format.xlsm", "Public Sub Fill()\r\nRange(\"B1\").Value = 5\r\nEnd Sub\r\n");
    let holds = |path: &str| {
        let bytes = std::fs::read(path).unwrap();
        let doc = calc_doc::open(Arc::new(calc_doc::MemorySource::new(bytes)), &calc_doc::OpenPolicy::default()).unwrap();
        let loaded = calc_doc::load(&doc, &mut IdAllocator::<SheetId>::new()).unwrap();
        let types = doc.package().parts().iter().filter(|part| part.content_type().is_some_and(|kind| kind.contains("vba"))).count();
        assert_eq!(types > 0, loaded.has_vba_project());
        (loaded.spreadsheet_format().extension(), loaded.has_vba_project())
    };
    for (name, kind, macros) in [
        ("named-format-out.xlsx", "xlsx", false),
        ("named-format-out.XLTX", "xltx", false),
        ("named-format-out.xlsm", "xlsm", true),
        ("named-format-out.xltm", "xltm", true),
        // No kind of workbook: the workbook's own.
        ("named-format-out.tmp", "xlsm", true),
    ] {
        let out = temp(name);
        for command in [
            &["recalc", &book, "--out", &out, "--json"][..],
            &["set", &book, "A1", "7", "--out", &out, "--json"],
            &["run", &book, "--macro", "Dialogs.Fill", "--macro-level", "guarded", "--out", &out, "--json"],
        ] {
            let _ = std::fs::remove_file(&out);
            let (report, code, text) = dnacalc(command);
            assert_eq!(code, 0, "{text}");
            assert_eq!(holds(&out), (kind, macros), "{command:?}");
            let told = if macros { Value::Null } else { json!(true) };
            assert_eq!(report["saved"]["macros_left_out"], told, "{command:?}");
        }
    }
    // A binary workbook stays one, and no other becomes one.
    let binary = root().join("crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsb");
    let out = temp("named-format-out.xlsb");
    let (report, code, text) = dnacalc(&["recalc", binary.to_str().unwrap(), "--out", &out, "--json"]);
    assert!(code < 2 && report["saved"]["bytes"].is_u64(), "{text}");
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.windows(15).any(|name| name == b"xl/workbook.bin"));
    let (_, code, text) = dnacalc(&["recalc", &book, "--out", &out, "--json"]);
    assert!(code != 0 && text.contains(".xlsb"), "{text}");
    assert_eq!(std::fs::read(&out).unwrap(), bytes, "a refused save leaves the file");
}

/// The PDFs that a macro writes with `ExportAsFixedFormat` (dc-3zb90): a sheet, a range and the workbook, of 3, 1 and 4
/// pages, two pages of the sheet, and an empty sheet.
#[test]
fn a_macro_writes_sheets_as_pdf_files() {
    let folder = PathBuf::from(temp("macro-pdf"));
    std::fs::create_dir_all(&folder).unwrap();
    let book = dialog_workbook(
        "macro-pdf.xlsm",
        r#"Public Function WritePdfs(ByVal folder As String) As String
 Dim other As Worksheet, own As Worksheet
 Set own = ActiveSheet
 own.Range("A1").Value = "First page"
 own.Range("A120").Value = "Last page"
 own.ExportAsFixedFormat Type:=xlTypePDF, Filename:=folder & "sheet"
 own.Range("A1:B4").ExportAsFixedFormat xlTypePDF, folder & "range.pdf"
 own.ExportAsFixedFormat Type:=xlTypePDF, Filename:=folder & "two.pdf", From:=2, To:=3
 Set other = Worksheets.Add
 other.Range("A1").Value = "Another sheet"
 ActiveWorkbook.ExportAsFixedFormat Type:=xlTypePDF, Filename:=folder & "book.pdf", OpenAfterPublish:=False
 other.Delete
 On Error Resume Next
 Worksheets.Add.ExportAsFixedFormat xlTypePDF, folder & "nothing.pdf"
 WritePdfs = Err.Number
End Function"#,
    );
    let (report, code, _) = dnacalc(&[
        "run", &book, "--macro", "WritePdfs", "--arg", &format!("{}/", folder.display()), "--macro-level", "unguarded", "--json",
    ]);
    assert_eq!((code, &report["result"]["value"]), (0, &serde_json::json!("0")), "{report}");
    let pages = |name: &str| {
        let bytes = std::fs::read(folder.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(bytes.starts_with(b"%PDF-"), "{name}");
        String::from_utf8_lossy(&bytes).split("/Type/Pages/Count ").nth(1).and_then(|rest| rest.split('/').next()?.parse::<u32>().ok())
    };
    assert_eq!((pages("sheet.pdf"), pages("range.pdf"), pages("two.pdf"), pages("book.pdf")), (Some(3), Some(1), Some(2), Some(4)));
    // An empty sheet is a file of one page (Excel 16.0.20729).
    assert_eq!(pages("nothing.pdf"), Some(1));
}

/// The usual macro for a range in a mail (dc-3zb90): the cells go into a workbook of their own, are published as a web
/// page, and the macro reads the page back as the body of the message.
#[test]
fn a_macro_turns_a_range_into_html() {
    let folder = PathBuf::from(temp("macro-html"));
    std::fs::create_dir_all(&folder).unwrap();
    let book = dialog_workbook(
        "macro-html.xlsm",
        r##"Public Function RangeAsHtml(ByVal folder As String) As String
 Dim cells As Range, book As Workbook, files As Object, stream As Object, page As String, text As String
 Set cells = ActiveSheet.Range("B2:E6")
 cells.Rows(1).Value = Array("Item", "Price", "Ready", "Day")
 cells.Rows(1).Font.Bold = True
 cells.Rows(1).Interior.Color = RGB(31, 78, 121)
 cells.Rows(1).Font.Color = vbWhite
 cells.Rows(2).Value = Array("Pears & <plums>", 1234.5, True, DateSerial(2026, 12, 26))
 cells.Rows(3).Value = Array("Hidden", 1, False, "")
 cells.Range("B2").NumberFormat = "#,##0.00"
 cells.Range("D2").NumberFormat = "yyyy-mm-dd"
 cells.Range("A4").Value = "Together"
 cells.Range("A4:B5").Merge
 cells.Range("C4").Value = "each " & ChrW(8364)
 cells.Range("D4").Value = -7.25
 cells.Range("D4").NumberFormat = "0.00;[Red]-0.00"
 cells.Range("A1:D5").Borders.LineStyle = xlContinuous
 page = folder & "range.htm"
 cells.Copy
 Set book = Workbooks.Add(1)
 With book.Sheets(1)
  .Cells(1).PasteSpecial Paste:=8
  .Cells(1).PasteSpecial xlPasteValues, , False, False
  .Cells(1).PasteSpecial xlPasteFormats, , False, False
  .Cells(1).Select
  Application.CutCopyMode = False
  .Rows(3).Hidden = True
 End With
 With book.PublishObjects.Add(SourceType:=xlSourceRange, Filename:=page, Sheet:=book.Sheets(1).Name, _
   Source:=book.Sheets(1).UsedRange.Address, HtmlType:=xlHtmlStatic)
  .Publish (True)
 End With
 Set files = CreateObject("Scripting.FileSystemObject")
 Set stream = files.GetFile(page).OpenAsTextStream(1, -2)
 text = stream.ReadAll
 stream.Close
 RangeAsHtml = Replace(text, "align=center x:publishsource=", "align=left x:publishsource=")
 book.Close SaveChanges:=False
End Function"##,
    );
    let (report, code, _) = dnacalc(&[
        "run", &book, "--macro", "RangeAsHtml", "--arg", &format!("{}/", folder.display()), "--macro-level", "unguarded", "--json",
    ]);
    let page = report["result"]["value"].as_str().unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(code, 0, "{report}");
    std::fs::write(folder.join("seen.htm"), &page).unwrap();
    for part in [
        "align=left x:publishsource=", ">Item</td>", ">Pears &amp; &lt;plums&gt;</td>", ">1,234.50</td>", ">TRUE</td>", ">2026-12-26</td>",
        ">each &#8364;</td>", "color:#FF0000;", " colspan=2 rowspan=2 ", " align=right", "background:#1F4E79;", "color:#FFFFFF;", "border-left:.5pt solid",
    ] {
        assert!(page.contains(part), "{part} is missing in\n{page}");
    }
    assert!(!page.contains(">Hidden<"), "a hidden row is left out");
}

/// `Workbook.PublishObjects` and `Workbook.WebOptions` as Excel answers them (dc-3zb90). Saving a workbook as a web page is
/// left out, because DNA Calc has no such format.
#[test]
fn published_objects_answer_as_in_excel() {
    let folder = PathBuf::from(temp("macro-publish"));
    std::fs::create_dir_all(&folder).unwrap();
    let code = include_str!("../../../crates/calc-host-vba/tests/fixtures/filter-sort/SmallMemberQuestions.bas").replace("\r\n", "\n");
    let code = code.split_once("Option Explicit").expect("the code follows its header").1;
    let code: String = code.lines().filter(|line| !line.contains("small-book.htm")).fold(String::new(), |all, line| all + line + "\n");
    let book = dialog_workbook("macro-publish.xlsm", &code.replace("ThisWorkbook.path & Application.PathSeparator", &format!("\"{}/\"", folder.display())));
    let (report, exit, _) = dnacalc(&["run", &book, "--macro", "AskPublish", "--macro-level", "unguarded", "--json"]);
    assert_eq!(exit, 0, "{report}");
    let ours = std::fs::read_to_string(folder.join("publish-questions.tsv")).unwrap().replace("\r\n", "\n");
    assert_eq!(ours, include_str!("../../../crates/calc-host-vba/tests/fixtures/filter-sort/publish.tsv").replace("\r\n", "\n"));
}

/// A picture of a turned shape, pasted into a chart and exported, and a chart as a page of its own (dc-3zb90).
#[test]
fn a_macro_takes_pictures_of_shapes_and_charts() {
    let folder = PathBuf::from(temp("macro-pictures"));
    std::fs::create_dir_all(&folder).unwrap();
    let book = dialog_workbook(
        "macro-pictures.xlsm",
        r#"Public Function TakePictures(ByVal folder As String) As String
 Dim sheet As Worksheet, box As Shape, chart As ChartObject
 Set sheet = ActiveSheet
 sheet.Range("A1:B4").Value = 3
 Set box = sheet.Shapes.AddShape(msoShapeRoundedRectangle, 40, 30, 120, 60)
 box.TextFrame.Characters.Text = "Hello there"
 box.Rotation = 20
 box.CopyPicture
 Set chart = sheet.ChartObjects.Add(200, 220, 240, 160)
 chart.Chart.Export folder & "before.png"
 chart.Chart.Paste
 chart.Chart.Export folder & "after.png"
 chart.Chart.SetSourceData sheet.Range("A1:B4")
 chart.Chart.ExportAsFixedFormat xlTypePDF, folder & "chart.pdf"
 TakePictures = chart.Chart.Shapes.Count
End Function"#,
    );
    let (report, code, _) = dnacalc(&[
        "run", &book, "--macro", "TakePictures", "--arg", &format!("{}/", folder.display()), "--macro-level", "unguarded", "--json",
    ]);
    assert_eq!((code, &report["result"]["value"]), (0, &serde_json::json!("1")), "{report}");
    let read = |name: &str| std::fs::read(folder.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
    assert!(read("after.png").starts_with(b"\x89PNG") && read("after.png").len() > read("before.png").len() + 2_000);
    let page = read("chart.pdf");
    assert!(page.starts_with(b"%PDF-") && String::from_utf8_lossy(&page).contains("/Type/Pages/Count 1/"));
}

/// A macro reaches macro code only in a run that allows it, and never at Guarded.
#[test]
fn a_macro_writes_macros_only_when_the_run_allows_it() {
    let book = dialog_workbook(
        "macro-code.xlsm",
        r#"Public Function Written() As String
 Dim part As Object
 On Error GoTo Refused
 Set part = ThisWorkbook.VBProject.VBComponents.Add(1)
 part.CodeModule.AddFromString "Public Function Seven() As Long" & vbCrLf & "Seven = 7" & vbCrLf & "End Function"
 Written = Application.Run("Seven")
 Exit Function
Refused:
 Written = Err.Number & " " & Err.Description
End Function"#,
    );
    let refused = "1004 Programmatic access to Visual Basic Project is not trusted";
    for (level, allowed, answer) in [("unguarded", true, "7"), ("unguarded", false, refused), ("guarded", true, refused)] {
        let mut run = vec!["run", &book, "--macro", "Written", "--macro-level", level, "--json"];
        run.extend(allowed.then_some("--macro-code-access"));
        let (report, code, _) = dnacalc(&run);
        assert_eq!((code, &report["result"]["value"]), (0, &serde_json::json!(answer)), "{level} {allowed}: {report}");
    }
}

/// Native-only: runs a Linux or Mac serve process with a disposable settings directory.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn served_vba_addins_share_the_linux_settings_store() {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
        sync::mpsc,
        time::Duration,
    };

    let directory = PathBuf::from(temp("served-vba-settings"));
    let assets = directory.join("assets");
    let settings = directory.join("config");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "<!doctype html><title>Settings witness</title>").unwrap();
    let book = dialog_workbook(
        "read-served-settings.xlsm",
        r#"
Public Function ReadSettings() As String
    ReadSettings = GetSetting("DnaCalc Settings Witness", "Session", "Value", "missing")
End Function
"#,
    );
    let addin = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "SettingsWitness",
        kind: calc_doc::SourceModuleKind::Standard,
        source: r#"
Public Sub Auto_Open()
    Dim oldValue As String
    oldValue = GetSetting("DnaCalc Settings Witness", "Session", "Value", "")
    SaveSetting "DnaCalc Settings Witness", "Session", "Value", oldValue & "served;"
End Sub
"#,
    }])
    .unwrap();
    let path = directory.join("SettingsWitness.xlam");
    std::fs::write(&path, vba_addin_fixture::as_addin(addin)).unwrap();

    let command = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dnacalc"));
        command.env("HOME", &directory).env("XDG_CONFIG_HOME", &settings);
        command
    };
    let start_serve = |level| {
        let mut child = command()
            .args(["serve", "--assets"])
            .arg(&assets)
            .arg("--addin")
            .arg(&path)
            .args(["--macro-level", level])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = child.stdout.take().unwrap();
        let (ready, wait) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let started = BufReader::new(output)
                .lines()
                .map_while(Result::ok)
                .any(|line| line.starts_with("Open http://127.0.0.1:"));
            let _ = ready.send(started);
        });
        // The wait runs from the spawn: a debug build of dnacalc starts, loads the add-in, compiles
        // its VBA and runs Auto_Open before it prints the address. That took 2 to 5 s per start under
        // strace at load average 28 (2026-12-20; the whole test 6 s without it); a 10 s wait failed
        // under six parallel workspace test runs (2026-12-20). The test checks the settings store,
        // not speed. A process that stops early closes its output and fails at once.
        let ready = wait.recv_timeout(Duration::from_secs(120));
        let _ = child.kill();
        child.wait().unwrap();
        reader.join().unwrap();
        assert_eq!(ready, Ok(true), "the {level} serve process did not start");
    };
    let read = || {
        let output = command()
            .args(["run", &book, "--macro", "ReadSettings", "--macro-level", "unguarded", "--json"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        report["result"]["value"].as_str().unwrap().to_owned()
    };

    start_serve("guarded");
    assert_eq!(read(), "missing");
    start_serve("unguarded");
    assert_eq!(read(), "served;");
    start_serve("guarded");
    start_serve("unguarded");
    assert_eq!(read(), "served;served;");
    std::fs::remove_dir_all(&directory).unwrap();
}

/// A Guarded project keeps settings of its own: it reads what it saved, and nothing reaches the person's settings.
#[test]
fn a_guarded_macro_has_settings_of_its_own() {
    let directory = PathBuf::from(temp("guarded-settings"));
    std::fs::create_dir_all(&directory).unwrap();
    let book = dialog_workbook(
        "guarded-settings.xlsm",
        r#"
Public Function KeepSettings() As String
    Dim All As Variant
    KeepSettings = GetSetting("DnaCalc Guarded", "Form", "Port", "1")
    SaveSetting "DnaCalc Guarded", "Form", "Port", "7"
    SaveSetting "DnaCalc Guarded", "Form", "Baud", "9600"
    All = GetAllSettings("DnaCalc Guarded", "Form")
    KeepSettings = KeepSettings & "," & GetSetting("DnaCalc Guarded", "Form", "Port", "1") & "," & UBound(All) & "," & All(1, 1)
    DeleteSetting "DnaCalc Guarded", "Form"
    KeepSettings = KeepSettings & "," & GetSetting("DnaCalc Guarded", "Form", "Port", "gone")
End Function
"#,
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
        .env("HOME", &directory).env("XDG_CONFIG_HOME", directory.join("config"))
        .args(["run", &book, "--macro", "KeepSettings", "--macro-level", "guarded", "--json"])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["result"]["value"], "1,7,1,9600,gone", "{report}");
    assert!(!directory.join("config").exists());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn office_custom_functions_run_recalculate_and_diff() {
    let book = dialog_workbook(
        "office-functions.xlsm",
        r#"Public Sub FillCell()
    Range("A1").Formula = "=Probe.DOUBLE(21)"
End Sub"#,
    );
    let addin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/office-addin");
    let script = addin.join("Probe.js");
    let manifest = addin.join("manifest.xml");
    let script = script.to_str().unwrap();
    let manifest = manifest.to_str().unwrap();
    let saved = temp("office-functions-saved.xlsm");
    let (_, code, text) = dnacalc(&[
        "run", &book, "--macro", "Dialogs.FillCell", "--addin", script,
        "--macro-level", "guarded", "--out", &saved,
    ]);
    assert_eq!(code, 0, "{text}");

    let (report, code, _) = dnacalc(&[
        "diff", &saved, "--addin", manifest, "--macro-level", "unguarded", "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["matched"], 1);
    assert_eq!(report["cells"][0]["calculated"]["value"], 42.0);
    let (report, code, _) = dnacalc(&[
        "recalc", &saved, "--addin", manifest, "--macro-level", "guarded", "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["calculated"], 1);

    // The same add-in as Excel's own manifests have it, by web addresses, and in the .zip that is given to others.
    let folder = PathBuf::from(temp("office-addin-web"));
    std::fs::create_dir_all(&folder).unwrap();
    for name in ["Probe.js", "Probe.json"] {
        std::fs::copy(addin.join(name), folder.join(name)).unwrap();
    }
    let local = std::fs::read_to_string(manifest).unwrap();
    let web = local.replace("DefaultValue=\"Probe.", "DefaultValue=\"https://localhost:3000/addin/Probe.");
    assert_ne!(local, web, "{local}");
    std::fs::write(folder.join("manifest.xml"), &web).unwrap();
    for source in [folder.join("manifest.xml"), addin.join("probe.zip")] {
        let (report, code, text) = dnacalc(&["recalc", &saved, "--addin", source.to_str().unwrap(), "--macro-level", "guarded", "--json"]);
        assert_eq!((code, &report["calculated"]), (0, &Value::from(1)), "{text}");
    }
    std::fs::remove_dir_all(&folder).unwrap();

    for args in [
        vec!["recalc", &saved, "--addin", "missing.js"],
        vec!["serve", "--addin", "missing.js"],
    ] {
        let (_, code, text) = dnacalc(&args);
        assert_eq!(code, 2, "{text}");
        assert!(text.contains("JavaScript add-in execution is off"), "{text}");
    }
}

#[test]
fn office_custom_functions_apply_the_quickjs_limits_during_load() {
    let book = dialog_workbook("office-limits.xlsm", "Public Sub RunProbe()\nEnd Sub");
    let script = temp("Limited.js");
    std::fs::write(
        temp("Limited.json"),
        include_bytes!("fixtures/office-addin/Probe.json"),
    ).unwrap();
    for (level, source, expected) in [
        ("guarded", "while (true) {}", "time limit"),
        (
            "unguarded",
            "new ArrayBuffer(64 * 1024 * 1024); CustomFunctions.associate('DOUBLE', n => n * 2);",
            "custom function registration",
        ),
    ] {
        std::fs::write(&script, source).unwrap();
        let (_, code, text) = dnacalc(&[
            "recalc", &book, "--addin", &script, "--macro-level", level,
        ]);
        assert_eq!(code, 2, "{text}");
        assert!(text.to_ascii_lowercase().contains(expected), "{text}");
    }
}

#[cfg(not(windows))]
#[test]
fn mounted_workbook_paths_round_trip_through_vba_file_io() {
    let path = dialog_workbook(
        "mount-persona.xlsm",
        r#"Public Function ReadPersona() As String
    Dim contents As String
    Open ThisWorkbook.Path & "\mount-persona.txt" For Input As #1
    Line Input #1, contents
    Close #1
    ReadPersona = ThisWorkbook.FullName & "|" & Application.PathSeparator & "|" & Application.DefaultFilePath & "|" & CurDir & "|" & contents
End Function

Public Function DeniedWrite() As String
    On Error Resume Next
    Open ThisWorkbook.Path & "\mount-persona-write.txt" For Output As #1
    DeniedWrite = CStr(Err.Number)
End Function
"#,
    );
    std::fs::write(temp("mount-persona.txt"), b"read through the mount\r\n").unwrap();
    let config = temp("mount-persona.toml");
    let folder = Path::new(&path).parent().unwrap();
    std::fs::write(
        &config,
        format!("[[mount]]\nwindows = 'D:\\Models'\nhost = '{}'\nmode = 'read'\n", folder.display()),
    )
    .unwrap();
    let (report, code, text) = dnacalc(&[
        "run", &path, "--mounts", &config, "--macro", "Dialogs.ReadPersona",
        "--macro-level", "guarded", "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        report["result"]["value"],
        r"D:\Models\mount-persona.xlsm|\|D:\Models|D:\Models|read through the mount",
    );
    let (report, code, text) = dnacalc(&[
        "run", &path, "--mounts", &config, "--macro", "Dialogs.DeniedWrite",
        "--macro-level", "guarded", "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["result"]["value"], "75");
    assert!(!folder.join("mount-persona-write.txt").exists());
    let (report, code, text) = dnacalc(&[
        "set", &path, "B1", r#"=CELL("filename",A1)"#, "C1", r#"=INFO("directory")"#,
        "--mounts", &config, "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    let cells = report["cells"].as_array().unwrap();
    assert_eq!(cells[0]["value"]["value"], r"D:\Models\[mount-persona.xlsm]Sheet1");
    assert_eq!(cells[1]["value"]["value"], r"D:\Models\");
}

/// Finder stores a name with its accents apart: `e` and U+0301 for `é`. A macro's text has `é` as one character, as the
/// names on Windows do, and the workbook must answer to it.
#[cfg(target_os = "macos")]
#[test]
fn a_workbook_whose_name_has_its_accents_apart_is_found_by_macros() {
    let made = dialog_workbook(
        "accents.xlsm",
        r#"Public Function Names() As String
    Names = Workbooks("Café.xlsm").Name & "|" & (ThisWorkbook.Name = "Café.xlsm") & "|" & Application.Run("'Café.xlsm'!Dialogs.Folder")
End Function
Public Function Folder() As String
    Folder = Mid(ThisWorkbook.Path, InStrRev(ThisWorkbook.Path, "/") + 1)
End Function
"#,
    );
    let folder = Path::new(&made).with_file_name("Bu\u{308}cher");
    std::fs::create_dir_all(&folder).unwrap();
    let book = folder.join("Cafe\u{301}.xlsm");
    std::fs::rename(&made, &book).unwrap();
    // The name as Finder or the shell passes it, and as a person types it.
    for book in [book.clone(), folder.with_file_name("Bücher").join("Café.xlsm")] {
        let (report, code, text) =
            dnacalc(&["run", book.to_str().unwrap(), "--macro", "Dialogs.Names", "--macro-level", "unguarded", "--json"]);
        assert_eq!(code, 0, "{text}");
        assert_eq!(report["result"]["value"], "Café.xlsm|True|Bücher", "{report}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// The two ways macros see this computer off Windows: its own paths and libraries, or Windows' with the setting on.
#[cfg(target_os = "linux")]
#[test]
fn windows_paths_and_calls_need_windows_compatibility() {
    let book = dialog_workbook(
        "two-ways.xlsm",
        r#"Private Declare PtrSafe Function GetTickCount Lib "kernel32" () As Long
Private Declare PtrSafe Function CAbs Lib "libc.so.6" Alias "abs" (ByVal value As Long) As Long
Public Function Files() As String
    Dim path As String, line As String
    path = ThisWorkbook.Path & Application.PathSeparator & "two-ways-note.txt"
    Open path For Output As #1
    Print #1, "kept"
    Close #1
    Open path For Input As #1
    Line Input #1, line
    Close #1
    Files = Application.PathSeparator & "|" & ThisWorkbook.FullName & "|" & Dir(path) & "|" & line
End Function
Public Function Fso() As Boolean
    Fso = CreateObject("Scripting.FileSystemObject").FileExists(ThisWorkbook.FullName)
End Function
Public Function Windows() As String
    On Error Resume Next
    Dim ticks As Long, shell As Object
    ticks = GetTickCount()
    Windows = Err.Number & "|" & Err.Description
    Err.Clear
    Set shell = CreateObject("WScript.Shell")
    Windows = Windows & "|" & Err.Number
    Err.Clear
    Windows = Windows & "|" & CAbs(-7) & "|" & Err.Number
End Function
Public Function CopyBook() As String
    Dim copied As Workbook
    ThisWorkbook.SaveCopyAs ThisWorkbook.Path & Application.PathSeparator & "two-ways-copy.xlsm"
    Set copied = Workbooks.Open(ThisWorkbook.Path & Application.PathSeparator & "two-ways-copy.xlsm")
    CopyBook = copied.FullName
End Function
"#,
    );
    let book = std::fs::canonicalize(book).unwrap();
    let (book, folder) = (book.to_str().unwrap(), book.parent().unwrap().to_str().unwrap());
    let run = |name: &str, level: &str, extra: &[&str]| {
        let name = format!("Dialogs.{name}");
        let mut args = vec!["run", book, "--macro", &name, "--macro-level", level, "--json"];
        args.extend(extra);
        dnacalc(&args).0
    };
    let windows: &[&str] = &["--windows-compatibility"];

    let plain = run("Files", "unguarded", &[]);
    assert_eq!(plain["result"]["value"], format!("/|{book}|two-ways-note.txt|kept"), "{plain}");
    let mapped = run("Files", "unguarded", windows);
    let mapped = mapped["result"]["value"].as_str().unwrap_or_else(|| panic!("{mapped}")).to_owned();
    assert!(mapped.starts_with("\\|") && mapped.contains(":\\") && mapped.ends_with("\\two-ways.xlsm|two-ways-note.txt|kept"), "{mapped}");

    for extra in [&[], windows] {
        assert_eq!(run("Fso", "unguarded", extra)["result"]["value"], true);
        // The setting gives no right.
        assert_eq!(run("Files", "guarded", extra)["invocation"]["outcome"]["number"], 70);
        let copied = run("CopyBook", "guarded", extra);
        assert_eq!(copied["invocation"]["outcome"]["number"], 1004, "{copied}");
        assert!(!Path::new(folder).join("two-ways-copy.xlsm").exists());
    }

    let plain = run("Windows", "unguarded", &[]);
    let plain = plain["result"]["value"].as_str().unwrap_or_else(|| panic!("{plain}")).to_owned();
    assert!(plain.starts_with("53|kernel32 is a part of Windows") && plain.ends_with("|429|7|0"), "{plain}");
    assert_eq!(run("Windows", "unguarded", windows)["result"]["value"], "0||0|7|0");

    let copied = run("CopyBook", "unguarded", &[]);
    assert_eq!(copied["result"]["value"], format!("{folder}/two-ways-copy.xlsm"), "{copied}");
    std::fs::remove_file(Path::new(folder).join("two-ways-copy.xlsm")).unwrap();
}

#[cfg(windows)]
#[test]
fn native_workbook_paths_use_the_windows_location() {
    let path = dialog_workbook("native-persona.xlsm", "Public Sub Unused()\r\nEnd Sub\r\n");
    let (report, code, text) = dnacalc(&[
        "set", &path, "B1", r#"=CELL("filename",A1)"#, "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    let directory = Path::new(&path).parent().unwrap().display();
    assert_eq!(
        report["cells"][0]["value"]["value"],
        format!(r"{directory}\[native-persona.xlsm]Sheet1"),
    );
    let (_, code, text) = dnacalc(&["get", &path, "A1", "--mounts", "unused.toml", "--json"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("mounted folders and Windows compatibility are for macOS and Linux"), "{text}");
}

#[test]
fn headless_dialogs_use_explicit_answers_and_record_each_call() {
    let book = dialog_workbook(
        "dialog-answers.xlsm",
        "Public Function Reply() As String\r\n\
         Reply = CStr(MsgBox(\"Continue?\", 4)) & \"/\" & InputBox(\"Name?\", , \"Default\")\r\n\
         End Function\r\n",
    );
    let answers = temp("dialog-answers.json");
    std::fs::write(&answers, r#"{"msgbox":{"Continue?":6},"inputbox":{"Name?":"Alice"}}"#).unwrap();
    let (report, code, text) = dnacalc(&[
        "run", &book, "--macro", "Dialogs.Reply", "--macro-level", "guarded", "--answers", &answers, "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["result"]["value"], "6/Alice");
    assert_eq!(report["invocation"]["allowed"], 2);
    assert_eq!(report["invocation"]["denials"], serde_json::json!([]));
    let dialogs = report["invocation"]["dialogs"].as_array().unwrap();
    assert_eq!(dialogs.len(), 2);
    assert_eq!(dialogs[0]["member"], "MsgBox");
    assert_eq!(dialogs[0]["answer"], 6);
    assert_eq!(dialogs[1]["member"], "InputBox");
    assert_eq!(dialogs[1]["answer"], "Alice");

    let (all, code, text) = dnacalc(&[
        "run", &book, "--all", "--macro-level", "guarded", "--answers", &answers, "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(all["success"], 1);
    assert_eq!(all["invocations"][0]["dialogs"], report["invocation"]["dialogs"]);
}

#[test]
fn guarded_macro_assigns_through_active_cells_default_member() {
    let book = dialog_workbook(
        "range-default-assignment.xlsm",
        "Public Function AssignActiveCell() As String\r\n\
         ActiveCell = 17\r\n\
         AssignActiveCell = CStr(ActiveCell.Value2)\r\n\
         Application.ActiveCell = 23\r\n\
         AssignActiveCell = AssignActiveCell & \"/\" & CStr(Application.ActiveCell.Value2)\r\n\
         End Function\r\n",
    );
    let (report, code, output) = dnacalc(&[
        "run",
        &book,
        "--macro",
        "Dialogs.AssignActiveCell",
        "--macro-level",
        "guarded",
        "--json",
    ]);
    assert_eq!(code, 0, "{output}");
    assert_eq!(report["result"]["value"], "17/23");
}

#[test]
fn headless_msgbox_answers_can_choose_the_default_button() {
    let book = dialog_workbook(
        "dialog-default-button.xlsm",
        "Public Function Reply() As String\r\n\
         Reply = CStr(MsgBox(\"Only OK\")) & \"/\" _\r\n\
          & CStr(MsgBox(\"Continue?\", vbYesNo Or vbDefaultButton2 Or vbQuestion)) & \"/\" _\r\n\
          & CStr(MsgBox(\"Save?\", vbYesNoCancel Or vbDefaultButton3)) & \"/\" _\r\n\
          & CStr(MsgBox(\"Override?\", vbYesNo Or vbDefaultButton2))\r\n\
         End Function\r\n\
         Public Sub NeedsInput()\r\n\
         Dim response As String\r\n\
         response = InputBox(\"Unanswered?\")\r\n\
         End Sub\r\n",
    );
    let answers = temp("dialog-default-button.json");
    std::fs::write(&answers, r#"{"msgbox_default_button":true,"msgbox":{"Override?":6}}"#).unwrap();
    let (report, code, text) = dnacalc(&[
        "run", &book, "--macro", "Dialogs.Reply", "--macro-level", "guarded", "--answers", &answers, "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["result"]["value"], "1/7/2/6");
    let dialogs = report["invocation"]["dialogs"].as_array().unwrap();
    assert_eq!(dialogs.len(), 4);
    for (call, button) in dialogs[..3].iter().zip([1, 7, 2]) {
        assert_eq!(call["answer"], button);
        assert_eq!(call["source"], "default-button");
    }
    assert_eq!(dialogs[3], serde_json::json!({"member": "MsgBox", "prompt": "Override?", "answer": 6}));

    let (all, code, text) = dnacalc(&[
        "run", &book, "--all", "--macro-level", "guarded", "--answers", &answers, "--json",
    ]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(all["success"], 1);
    let entries = all["invocations"].as_array().unwrap();
    let reply = entries.iter().find(|row| row["entry"] == "Dialogs.Reply").unwrap();
    let input = entries.iter().find(|row| row["entry"] == "Dialogs.NeedsInput").unwrap();
    assert_eq!(reply["dialogs"], report["invocation"]["dialogs"]);
    assert_eq!(input["outcome"]["kind"], "not-available-here");
    assert_eq!(input["dialogs"][0]["member"], "InputBox");
}

#[test]
fn headless_dialogs_report_an_unanswered_call_even_when_vba_handles_it() {
    let book = dialog_workbook(
        "dialog-unanswered.xlsm",
        "Public Function Reply() As String\r\n\
         On Error Resume Next\r\n\
         Reply = InputBox(\"Unanswered?\")\r\n\
         End Function\r\n",
    );
    let (report, code, text) = dnacalc(&[
        "run", &book, "--macro", "Dialogs.Reply", "--macro-level", "guarded", "--json",
    ]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(report["invocation"]["outcome"]["kind"], "not-available-here");
    assert_eq!(report["invocation"]["outcome"]["need"], "ui.dialog");
    assert_eq!(report["invocation"]["dialogs"][0]["member"], "InputBox");

    let (all, code, text) = dnacalc(&["run", &book, "--all", "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(all["success"], 0);
    assert_eq!(all["refused"], 1);
    assert_eq!(all["invocations"][0]["outcome"], report["invocation"]["outcome"]);
}

#[test]
fn set_recalculates_dependents_and_saves_a_file_diff_reads_back() {
    let book = inbook("dna-simple.xlsm");
    let out = temp("set.xlsm");
    let (report, code, _) = dnacalc(&["set", &book, "A1", "=SimpleNeg(10)", "--macro-level", "guarded", "--out", &out, "--json"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["cells"][0]["value"]["value"], -10.0);
    assert_eq!(report["cells"][0]["formula"], "SimpleNeg(10)");
    assert!(report["saved"]["bytes"].as_u64().unwrap() > 0);
    // The saved file carries the edited formula and its calculated value as the cache.
    let (read, code, _) = dnacalc(&["get", &out, "Sheet1!A1", "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 0, "{read}");
    assert_eq!(read["cells"][0]["cached"]["value"], -10.0);
    assert_eq!(read["cells"][0]["value"]["value"], -10.0);
}

#[test]
fn get_gives_formula_cached_and_calculated_values() {
    let (report, code, _) = dnacalc(&["get", &inbook("dna-simple.xlsm"), "A1", "Z99", "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 0);
    let a1 = &report["cells"][0];
    assert_eq!(a1["formula"], "SimpleNeg(2.5)");
    assert_eq!(a1["cached"]["value"], -2.5);
    assert_eq!(a1["value"]["value"], -2.5);
    assert_eq!(a1["provenance"], "calculated");
    assert_eq!(report["cells"][1]["provenance"], "empty");
    // A cell that could not be calculated is told by the exit code too, as by the commands that save.
    let book = temp("get-refused.xlsx");
    let (_, code, text) = dnacalc(&["set", &inbook("dna-simple.xlsm"), "B1", "=STOCKHISTORY(\"MSFT\",1)", "B2", "=1/0", "--out", &book]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(dnacalc(&["get", &book, "B2", "--json"]).1, 0, "an error of Excel's is a value");
    assert_eq!(dnacalc(&["get", &book, "B1", "B2", "--json"]).1, 1);
}

/// The lines `git diff` compares (dc-oknmw.2): what the file holds, with no calculation, and the module's code.
#[test]
fn text_shows_what_the_file_holds() {
    let (_, code, text) = dnacalc(&["text", &inbook("dna-simple.xlsm")]);
    assert_eq!(code, 0, "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "sheet Sheet1", "{text}");
    assert!(lines.contains(&"Sheet1!A1 =SimpleNeg(2.5)\t-2.5"), "{text}");
    assert!(lines.iter().any(|line| line.starts_with("module ")), "{text}");
    assert!(lines.iter().any(|line| line.starts_with("  ") && line.contains("Function SimpleNeg")), "{text}");
}

/// A workbook with a password on its VBA project still shows its cells.
#[test]
fn text_shows_the_cells_of_a_workbook_with_a_locked_project() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/locked-macros.xlsm");
    let (_, code, text) = dnacalc(&["text", file]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(text.lines().next(), Some("sheet Sheet1"), "{text}");
    assert!(text.lines().any(|line| line.starts_with("macros not shown: ") && line.contains("locked")), "{text}");
}

#[test]
fn text_gives_one_line_a_cell_and_changes_only_where_the_workbook_did() {
    let (before, after) = (temp("text-before.xlsm"), temp("text-after.xlsm"));
    let set = |from: &str, to: &str, entries: &[&str]| {
        let (report, code, _) = dnacalc(&[&["set", from][..], entries, &["--out", to, "--json"]].concat());
        assert!(code < 2, "{report}");
    };
    set(&inbook("dna-simple.xlsm"), &before, &["Z1", "2", "Z2", "=Z1*2", "Z3", "'12", "Z4", "=1/0", "Z5", "TRUE", "Z6", "one\ntwo"]);
    set(&before, &after, &["Z1", "5"]);
    let (old, new) = (dnacalc(&["text", &before]).2, dnacalc(&["text", &after]).2);
    for line in ["Sheet1!Z1 2", "Sheet1!Z2 =Z1*2\t4", "Sheet1!Z3 \"12\"", "Sheet1!Z4 =1/0\t#DIV/0!", "Sheet1!Z5 TRUE", "Sheet1!Z6 \"one\\ntwo\""] {
        assert!(old.lines().any(|held| held == line), "{line} in {old}");
    }
    let changed: Vec<(&str, &str)> = old.lines().zip(new.lines()).filter(|(old, new)| old != new).collect();
    assert_eq!(changed, [("Sheet1!Z1 2", "Sheet1!Z1 5"), ("Sheet1!Z2 =Z1*2\t4", "Sheet1!Z2 =Z1*2\t10")]);
}

/// Two files that differ only where a cell of its own would not show it: compare-after.xlsx changes the date system, a
/// hidden column, a filter, a spilled result, a formula from one that spills to one that does not, two texts, a data
/// table's result, a validation rule, a link and a scenario.
#[test]
fn text_shows_what_stands_outside_the_cells_with_an_input() {
    let fixture = |name: &str| format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let of = |name: &str| dnacalc(&["text", &fixture(name)]).2.lines().map(str::to_owned).collect::<Vec<_>>();
    let (old, new) = (of("compare-before.xlsx"), of("compare-after.xlsx"));
    let only = |held: &[String], other: &[String]| held.iter().filter(|line| !other.contains(line)).cloned().collect::<Vec<_>>();
    assert_eq!(only(&old, &new), [
        "hidden columns C:C",
        "  column A \"tea\" \"bread\" \"milk\"",
        "Bill!F2 (from E2) 100",
        "Bill!E3 =SUM(B2:B4*C2:C4)\t450",
        "Bill!A6 \"C:\\\\new\\\\tab\"",
        "Bill!B6 \"North\"",
        "Bill!I10 =TABLE(,B2)\t50",
        "validation Bill!B2:B4 whole lessThanOrEqual =6",
        "link Bill!A7 #Bill!B2",
        "scenario \"Low monthly\" B2=5",
    ]);
    assert_eq!(only(&new, &old), [
        "dates count from 1904",
        "  column A \"tea\" \"milk\"",
        "Bill!F2 (from E2) 125",
        "Bill!E3 =SUM(@B2:B4*@C2:C4)\t100",
        "Bill!A6 \"C:\\new\\tab\"",
        "Bill!B6 \"North\\u{7}\"",
        "Bill!I10 =TABLE(,B2)\t75",
        "validation Bill!B2:B4 whole lessThanOrEqual =9",
        "link Bill!A7 #Bill!B3",
        "scenario \"Low monthly\" B2=6",
    ]);
}

/// A formula matches when every cell it fills does, and one that cannot be calculated is refused with no value beside it too.
#[test]
fn diff_compares_every_cell_that_a_formula_fills() {
    let fixture = |name: &str| format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let (report, code, _) = dnacalc(&["diff", &fixture("compare-before.xlsx"), "--json"]);
    assert_eq!((code, &report["matched"]), (0, &report["formula_cells"]), "{report}");
    let (report, code, _) = dnacalc(&["diff", &fixture("compare-after.xlsx"), "--json"]);
    assert_eq!((code, &report["mismatched"]), (1, &serde_json::json!(2)), "{report}");
    let spilled = &report["cells"].as_array().unwrap().iter().find(|row| row["cell"] == "Bill!E2").unwrap()["spilled"];
    assert_eq!(spilled[0]["cell"], "Bill!F2", "{report}");
    assert_eq!((&spilled[0]["cached"]["value"], &spilled[0]["calculated"]["value"]), (&serde_json::json!(125.0), &serde_json::json!(100.0)));

    let made = temp("refused-without-value.xlsx");
    let unknown = "=STOCKHISTORY(\"MSFT\",1)";
    let (report, _, _) = dnacalc(&["set", &fixture("compare-before.xlsx"), "K1", unknown, "--out", &made, "--json"]);
    let (diff, code, _) = dnacalc(&["diff", &made, "--json"]);
    assert_eq!((code, &diff["refused"], &diff["missing"]), (1, &serde_json::json!(1), &serde_json::json!(0)), "{report} {diff}");
}

#[test]
fn recalc_counts_and_saves() {
    let out = temp("recalc.xlsx");
    let (report, code, _) = dnacalc(&["recalc", &inbook("dna-simple.xlsm"), "--macro-level", "guarded", "--out", &out, "--json"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(count(&report, "formula_cells"), 109);
    assert_eq!(count(&report, "calculated"), 109);
    assert!(Path::new(&out).metadata().unwrap().len() > 0);
}

#[test]
fn usage_errors_exit_two_and_text_mode_prints_lines() {
    assert_eq!(dnacalc(&["frobnicate", "x.xlsx"]).1, 2);
    assert_eq!(dnacalc(&["diff", "/nonexistent/book.xlsx"]).1, 2);
    assert_eq!(dnacalc(&["diff", &inbook("dna-simple.xlsm"), "--macro-level", "loud"]).1, 2);
    let (_, code, text) = dnacalc(&["diff", &inbook("dna-simple.xlsm"), "--macro-level", "guarded"]);
    assert_eq!(code, 0);
    assert!(text.contains("matched: 109"), "{text}");
}

/// The corpus oracle's verdict for these two workbooks (`cargo xtask compare` against the
/// committed Excel capture: every formula cell calculated and matched Excel's answer) is
/// reproduced by `diff`, which compares with the cached values Excel saved in the same files.
/// A workbook whose cache is not Excel's own recalculation (a generated file with no cache, or
/// dc_y2o, whose circular chain Excel iterated past the saved values) is not a sample: `diff`
/// reports its missing and differing cells as such.
#[test]
fn diff_reproduces_the_oracle_verdict_on_a_corpus_sample() {
    for (krate, case) in [("calc-engine", "dc_10y"), ("calc-engine", "l3")] {
        let fixtures = root().join("crates").join(krate).join("tests");
        let capture: Value = serde_json::from_slice(
            &std::fs::read(fixtures.join("captures").join(case).join("oracle.capture.json")).unwrap(),
        )
        .unwrap();
        let formulas = capture["formulas"].as_array().unwrap().len() as u64;
        let book = fixtures.join("fixtures").join(case).join("oracle.xlsx");
        let (report, code, _) = dnacalc(&["diff", book.to_str().unwrap(), "--json"]);
        assert_eq!(code, 0, "{case}: {}", report["mismatched"]);
        assert_eq!(count(&report, "formula_cells"), formulas, "{case}");
        assert_eq!(count(&report, "matched"), formulas, "{case}");
        for key in ["mismatched", "refused", "missing", "failed"] {
            assert_eq!(count(&report, key), 0, "{case} {key}");
        }
    }
}

#[test]
fn diff_counts_a_workbook_without_cached_values_as_missing_not_passed() {
    let book = root().join("crates/calc-engine/tests/fixtures/eng15-overflow/oracle.xlsx");
    let (report, code, _) = dnacalc(&["diff", book.to_str().unwrap(), "--json"]);
    assert_eq!(code, 1);
    assert_eq!(count(&report, "matched"), 0);
    assert_eq!(count(&report, "missing"), count(&report, "formula_cells"));
    assert_eq!(report["pass_rate"], 0.0);
}

/// `run --all` gives one outcome per public entry, each in its own session, with the counts.
#[test]
fn run_all_reports_one_outcome_per_entry() {
    let book = root().join("crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
    let book = book.to_str().unwrap();
    let (report, code, _) = dnacalc(&["run", book, "--all", "--macro-level", "guarded", "--json"]);
    assert!(code <= 1, "{report}");
    let rows = report["invocations"].as_array().unwrap();
    let my_func = rows.iter().find(|row| row["entry"] == "Module1.MyFunc").unwrap();
    assert_eq!(my_func["procedure"], "function");
    assert_eq!(my_func["outcome"], serde_json::json!({
        "kind": "success", "result": {"type": "number", "value": 101.0}
    }));
    assert!(!rows.iter().any(|row| row["entry"] == "Module1.SecretFunc"));
    assert_eq!(report["entries"].as_u64().unwrap(), rows.len() as u64);
    let counted = ["success", "runtime_error", "refused", "failed", "needs_arguments"]
        .iter()
        .map(|k| report[*k].as_u64().unwrap())
        .sum::<u64>();
    assert_eq!(counted, rows.len() as u64);
    assert!(rows.iter().all(|r| r["outcome"]["kind"].is_string() && r["invocation"] == "command"));
    // Without a macro level nothing runs.
    let (_, code, _) = dnacalc(&["run", book, "--all", "--json"]);
    assert_eq!(code, 2);
}

#[test]
fn run_all_isolates_cells_project_globals_and_open_event_state() {
    use calc_doc::{SourceModule, SourceModuleKind};
    let bytes = calc_doc::source_vba_package(&[
        SourceModule {
            name: "ThisWorkbook",
            kind: SourceModuleKind::Workbook,
            source: "Private Sub Workbook_Open()\n Application.StatusBar = \"opened\"\n\
                     ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = 7\nEnd Sub\n",
        },
        SourceModule {
            name: "Module1",
            kind: SourceModuleKind::Standard,
            source: "Private counter As Long\n\
                     Public Function ChangeStatus() As String\n ChangeStatus = ReadStatus()\n\
                     Application.StatusBar = \"changed by the entry\"\n\
                     ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = 99\n counter = 42\nEnd Function\n\
                     Public Function ReadStatus() As String\n\
                     ReadStatus = Application.StatusBar & \":\" & CStr(ThisWorkbook.Worksheets(1).Range(\"A1\").Value2) & \":\" & CStr(counter)\nEnd Function\n",
        },
    ])
    .unwrap();
    let path = temp("open-status-bar.xlsm");
    std::fs::write(&path, bytes).unwrap();
    let (report, code, text) = dnacalc(&["run", &path, "--all", "--fixtures", "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 0, "{text}");
    let rows = report["invocations"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row["outcome"]["result"]["value"], "opened:7:0", "{row}");
    }
}

#[test]
fn guarded_vba_addin_opens_behind_the_active_workbook_and_supplies_functions() {
    let addin_path = temp("HiddenFunctions.xlam");
    let book_path = temp("Consumer.xlsx");
    std::fs::write(&addin_path, vba_addin_fixture::workbook()).unwrap();
    std::fs::write(&book_path, calc_doc::blank_package()).unwrap();

    let args = ["run", &book_path, "--open", "A1", "B1", "B3", "C1", "E4", "--addin", &addin_path,
        "--enter", "A1", "=AddinOpenState()", "--key", "^+h", "--calculate", "--json"];
    let (off, code, _) = dnacalc(&args);
    assert_eq!(code, 2, "{off}");
    let mut guarded = args.to_vec();
    guarded.extend(["--macro-level", "guarded"]);
    let (report, code, text) = dnacalc(&guarded);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["cells"][0]["provenance"], "calculated", "{report}");
    assert_eq!(report["cells"][0]["value"]["value"], "HiddenFunctions.xlam|Consumer.xlsx|1|Consumer.xlsx");
    assert_eq!(report["cells"][1]["value"]["value"], 42.0);
    assert_eq!(report["cells"][2]["value"]["value"], 45.0);
    assert_eq!(report["cells"][3]["value"]["value"], 109.0);
    assert_eq!(report["cells"][4]["value"]["value"], 3.0);
}

#[cfg(not(windows))]
#[test]
fn mounted_vba_addin_supplies_workbook_qualified_functions() {
    use calc_doc::{SourceModule, SourceModuleKind};
    use calc_host::{CalcMode, CellEdit, HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy, SkinIntent};
    use std::sync::Arc;

    let addin = temp("MountedAddin.xlam");
    let book = temp("MountedAddinConsumer.xlsx");
    let config = temp("addin-mounts.toml");
    let dir = Path::new(&book).parent().unwrap();
    std::fs::write(
        &config,
        format!("[[mount]]\nwindows = 'D:\\Models'\nhost = '{}'\nmode = 'read'\n", dir.display()),
    ).unwrap();
    let source = calc_doc::source_vba_package(&[SourceModule {
        name: "LinkFunctions",
        kind: SourceModuleKind::Standard,
        source: "Public Function AddFunc(ByVal n As Double) As Double\n AddFunc = 4000 + n\nEnd Function\n",
    }]).unwrap();
    std::fs::write(&addin, vba_addin_fixture::as_addin(source)).unwrap();

    let input = include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/consumer.xlsx");
    let mut consumer = HostSession::open(
        Arc::new(MemorySource::new(input.to_vec())), &OpenPolicy::default(),
        HostOptions { calc_mode: Some(CalcMode::Manual), ..Default::default() },
    ).unwrap();
    let edit = CellEdit::RetargetExternalBook {
        number: 2,
        target: r"D:\Models\MountedAddin.xlam".into(),
    };
    assert!(consumer.dispatch(SkinIntent::Edit { edits: vec![edit] }).accepted());
    let mut output = Vec::new();
    consumer.save(&SavePolicy::default(), &mut output).unwrap();
    std::fs::write(&book, output).unwrap();

    for level in ["guarded", "unguarded"] {
        let (report, code, text) = dnacalc(&[
            "run", &book, "--open", "B6", "B10", "--macro-level", level, "--mounts", &config,
            "--addin", &addin, "--enter", "B10", "=AddFunc(2)", "--calculate", "--json",
        ]);
        assert_eq!(code, 0, "{level}: {text}");
        assert_eq!(report["cells"][0]["provenance"], "calculated", "{report}");
        assert_eq!(report["cells"][0]["value"], report["cells"][1]["value"], "{report}");
        assert_eq!(report["cells"][0]["value"]["value"], 4002.0, "{report}");
    }
}

#[test]
fn run_open_dispatches_a_due_vba_addin_callback() {
    use calc_doc::{SourceModule, SourceModuleKind};

    let bytes = calc_doc::source_vba_package(&[
        SourceModule {
            name: "ThisWorkbook",
            kind: SourceModuleKind::Workbook,
            source: r#"
Private Sub Workbook_Open()
    Dim prefix As String
    prefix = "'" & ThisWorkbook.Name & "'!"
    Application.OnTime Now - (2 / 86400), prefix & "MarkDue"
    Application.OnTime Now + (1 / 24), prefix & "MarkFuture"
End Sub
"#,
        },
        SourceModule {
            name: "TimerCommands",
            kind: SourceModuleKind::Standard,
            source: r#"
Public Sub MarkDue()
    With ActiveWorkbook.Worksheets(1).Range("A1")
        .Value2 = .Value2 + 1
    End With
End Sub

Public Sub MarkFuture()
    ActiveWorkbook.Worksheets(1).Range("A2").Value2 = "future timer ran"
End Sub
"#,
        },
    ])
    .unwrap();
    let addin = temp("TimerCommands.xlam");
    let book = temp("TimerConsumer.xlsx");
    std::fs::write(&addin, vba_addin_fixture::as_addin(bytes)).unwrap();
    std::fs::write(&book, calc_doc::blank_package()).unwrap();

    for level in ["guarded", "unguarded"] {
        let (report, code, text) = dnacalc(&[
            "run", &book, "--open", "A1", "A2", "A3", "--addin", &addin, "--macro-level", level,
            "--enter", "A3", "=A1+1", "--calculate", "--json",
        ]);
        assert_eq!(code, 0, "{level}: {text}");
        assert_eq!(report["addins"][0]["notes"], serde_json::json!([]));
        assert_eq!(report["event_failures"], serde_json::json!([]));
        assert_eq!(report["cells"][0]["value"]["value"], 1.0, "{report}");
        assert_eq!(report["cells"][1]["provenance"], "empty", "{report}");
        assert_eq!(report["cells"][2]["value"]["value"], 2.0, "{report}");
        assert_eq!(report["cells"][2]["provenance"], "calculated", "{report}");
    }
}

#[test]
fn run_open_reports_private_handler_effects_and_failures() {
    use calc_doc::{SourceModule, SourceModuleKind};

    for (name, trailing_code, expected_exit) in [
        ("open-event.xlsm", "", 0),
        ("open-event-error.xlsm", "Err.Raise 5\n", 1),
    ] {
        let source = format!(
            "Private Sub Workbook_Open()\n\
             With ThisWorkbook.Worksheets(1).Range(\"A1\")\n\
               .Value2 = .Value2 + 1\n\
             End With\n\
             {trailing_code}End Sub\n"
        );
        let bytes = calc_doc::source_vba_package(&[SourceModule {
            name: "ThisWorkbook",
            kind: SourceModuleKind::Workbook,
            source: &source,
        }])
        .unwrap();
        let path = temp(name);
        std::fs::write(&path, bytes).unwrap();
        let (report, code, text) = dnacalc(&[
            "run", &path, "--open", "A1", "--macro-level", "guarded", "--json",
        ]);
        assert_eq!(code, expected_exit, "{text}");
        assert_eq!(report["initial_sheet"], "Sheet1");
        assert_eq!(report["active_sheet"], "Sheet1");
        assert_eq!(report["cells"][0]["provenance"], "literal");
        assert_eq!(report["cells"][0]["value"]["value"], 1.0);
        let failures = report["event_failures"].as_array().unwrap();
        assert_eq!(failures.len(), usize::from(expected_exit));
        if let Some(failure) = failures.first() {
            assert_eq!(failure["event"], "Open");
            assert!(failure["reason"].as_str().is_some_and(|s| !s.is_empty()));
        }
    }
}

/// `--click` presses a button on the sheet, which gives its macro `Application.Caller`, or runs a macro by its name.
#[test]
fn run_open_clicks_a_shape_and_a_macro() {
    use calc_doc::{SourceModule, SourceModuleKind};

    let module = |name, kind, source| SourceModule { name, kind, source };
    let bytes = calc_doc::source_vba_package(&[
        module("ThisWorkbook", SourceModuleKind::Workbook,
            "Private Sub Workbook_Open()\n With Worksheets(1).Shapes.AddShape(1, 10, 10, 50, 20)\n .Name = \"Go\"\n .OnAction = \"'Named 2'\"\n End With\nEnd Sub\n"),
        module("Module1", SourceModuleKind::Standard,
            "Sub Named(ByVal Row As Long)\n Cells(Row, 1).Value = Application.Caller\nEnd Sub\nSub Fails()\n Err.Raise 1000\nEnd Sub\n"),
    ]).unwrap();
    let path = temp("click.xlsm");
    std::fs::write(&path, bytes).unwrap();
    let run = |click: &str| dnacalc(&["run", &path, "--open", "A2", "--click", click, "--macro-level", "guarded", "--json"]);
    let (report, code, text) = run("Sheet1!Go");
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["cells"][0]["value"]["value"], "Go");
    assert_eq!(report["clicks"][0]["entry"], "Module1.Named");
    let (report, code, _) = run("Module1.Fails");
    assert_eq!((code, &report["clicks"][0]["outcome"]["kind"]), (1, &serde_json::json!("runtime-error")));
}

/// On an ActiveX control `--click` is a press of the mouse: its value changes and its events run.
#[test]
fn run_open_presses_the_controls_of_a_sheet() {
    use calc_doc::{SourceModule, SourceModuleKind};

    let module = |name, kind, source| SourceModule { name, kind, source };
    let bytes = calc_doc::source_vba_package(&[
        module("Module1", SourceModuleKind::Standard,
            "Sub Make()\n With ActiveSheet.OLEObjects\n .Add(\"Forms.CheckBox.1\", Left:=10, Top:=10, Width:=80, Height:=20).Name = \"Tick\"\n .Add(\"Forms.CommandButton.1\", Left:=10, Top:=50, Width:=80, Height:=20).Name = \"Go\"\n End With\nEnd Sub\n"),
        module("Sheet1", SourceModuleKind::Worksheet,
            "Private Sub Tick_Click()\n Range(\"A2\").Value = \"ticked \" & Tick.Value\nEnd Sub\nPrivate Sub Go_Click()\n MsgBox \"Sure?\"\n Err.Raise 1000\nEnd Sub\n"),
    ]).unwrap();
    let path = temp("press.xlsm");
    std::fs::write(&path, bytes).unwrap();
    let made = temp("pressed.xlsm");
    let (_, code, text) = dnacalc(&["run", &path, "--macro", "Module1.Make", "--out", &made, "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 0, "{text}");
    let (report, _, text) = dnacalc(&["run", &made, "--open", "A2", "--click", "Tick", "--click", "Go", "--macro-level", "guarded", "--json"]);
    assert_eq!(report["cells"][0]["value"]["value"], "ticked True", "{text}");
    assert_eq!(report["clicks"][0]["entry"], "Sheet1.Tick_Click");
    assert_eq!(report["clicks"][0]["outcome"]["kind"], "success", "{text}");
    assert_eq!(report["clicks"][1]["outcome"]["kind"], "not-available-here", "a message box without an answer: {text}");
}

#[test]
fn run_open_drives_sheet_events_through_grid_actions() {
    use calc_doc::{SourceModule, SourceModuleKind};

    let bytes = calc_doc::source_vba_package_for_sheets(
        &["First", "Second"],
        &[SourceModule {
            name: "Sheet2",
            kind: SourceModuleKind::Worksheet,
            source: r#"
Private Sub Worksheet_Activate()
    Me.Range("D1").Value2 = 1
End Sub
Private Sub Worksheet_SelectionChange(ByVal Target As Excel.Range)
    Me.Range("A1").Value2 = Target.Row
End Sub
Private Sub Worksheet_Change(ByVal Target As Excel.Range)
    If Target.Column = 2 Then Me.Range("C1").Value2 = Target.Value2
End Sub
"#,
        }],
    )
    .unwrap();
    let path = temp("sheet-event-actions.xlsm");
    std::fs::write(&path, bytes).unwrap();
    let (report, code, text) = dnacalc(&[
        "run", &path, "--open",
        "--select", "Second!A1",
        "--select", "Second!B2",
        "--enter", "Second!B2", "17",
        "Second!A1", "Second!C1", "Second!D1",
        "--macro-level", "guarded", "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["initial_sheet"], "First");
    assert_eq!(report["active_sheet"], "Second");
    assert_eq!(report["event_failures"], serde_json::json!([]));
    let cells = report["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 3);
    for (row, value) in cells.iter().zip([2.0, 17.0, 1.0]) {
        assert_eq!(row["provenance"], "literal");
        assert_eq!(row["value"]["value"], value);
    }
}

/// `--steps <n>` sets the most steps one VBA call may take (default 50,000,000): a long Monte Carlo
/// entry finishes with a larger budget, and a small one ends the entry with the typed budget failure.
/// (dc-re3qu)
#[test]
fn run_all_takes_a_step_budget_per_entry() {
    let book = root().join("crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
    let book = book.to_str().unwrap();
    let (report, _, _) = dnacalc(&["run", book, "--all", "--steps", "1", "--macro-level", "guarded", "--json"]);
    let rows = report["invocations"].as_array().unwrap();
    let my_func = rows.iter().find(|row| row["entry"] == "Module1.MyFunc").unwrap();
    assert_eq!(my_func["outcome"], serde_json::json!({
        "kind": "failed", "reason": "the macro ran too long and was stopped (its step budget was exhausted)"
    }));
    let (report, _, _) = dnacalc(&["run", book, "--all", "--steps", "1000000", "--macro-level", "guarded", "--json"]);
    let rows = report["invocations"].as_array().unwrap();
    let my_func = rows.iter().find(|row| row["entry"] == "Module1.MyFunc").unwrap();
    assert_eq!(my_func["outcome"]["kind"], "success");
    let (_, code, _) = dnacalc(&["run", book, "--all", "--steps", "many", "--macro-level", "guarded", "--json"]);
    assert_eq!(code, 2);
}

#[test]
fn skin_validate_accepts_the_dark_audit_manifest_and_checks_contrast() {
    let path = temp("dark-audit.dnaskin.json");
    let mut manifest = serde_json::json!({
        "schema": "dna.skin/1", "id": "calm-dark-audit", "name": "Calm Dark Audit",
        "extends": "dna:default",
        "theme": {
            "base": "cockpit-dark", "density": "working",
            "overrides": {
                "ink.secondary": "#A4B8C2", "ink-3": "#A4B8C2",
                "surface.panel": "#22343C", "formula.font.size": "15.5px"
            }
        },
        "shell": { "deck": "compact", "panels": { "right": [{"id": "inspector.trace", "width_px": 320}] } },
        "keymap": { "profile": "excel-365-win-en-us", "bindings": [] }
    });
    let save = |manifest: &Value| std::fs::write(&path, serde_json::to_vec_pretty(manifest).unwrap()).unwrap();
    save(&manifest);
    let (result, code, text) = dnacalc(&["skin", "validate", &path, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(result["schema"], "dna.skin/1");
    assert_eq!(result["theme"], "cockpit-dark");
    assert_eq!(result["contrast_pairs"], 17);
    manifest["theme"]["overrides"]["ink.secondary"] = serde_json::json!("#7D97A0");
    save(&manifest);
    let (_, code, text) = dnacalc(&["skin", "validate", &path]);
    assert_eq!(code, 2);
    assert!(text.contains("ink-2 on paper-2"), "{text}");
    assert!(text.contains("contrast"), "{text}");
}

#[test]
fn skin_validate_checks_reserved_and_overlapping_keys_and_page_bindings() {
    let path = temp("manifest-key-or-bind.json");
    let mut manifest = serde_json::json!({
        "schema": "dna.skin/1", "id": "review", "name": "Review",
        "theme": { "base": "cockpit-light", "density": "working" },
        "keymap": {
            "profile": "excel-365-win-en-us",
            "bindings": [{"chord": "Escape", "when": "mode:ready", "command": "view.classic"}]
        }
    });
    let save = |manifest: &Value| std::fs::write(&path, serde_json::to_vec(manifest).unwrap()).unwrap();
    save(&manifest);
    let (_, code, text) = dnacalc(&["skin", "validate", &path]);
    assert_eq!(code, 2);
    assert!(text.contains("Escape is reserved"), "{text}");
    manifest["keymap"]["bindings"] = serde_json::json!([
        {"chord": "Ctrl+Shift+E", "when": "view:classic", "command": "view.classic"},
        {"chord": "Shift+Ctrl+E", "when": "mode:ready", "command": "view.app"}
    ]);
    save(&manifest);
    let (_, code, text) = dnacalc(&["skin", "validate", &path]);
    assert_eq!(code, 2);
    assert!(text.contains("Overlapping skin bindings for Ctrl+Shift+E"), "{text}");

    save(&serde_json::json!({
        "schema": "dna.page/1", "title": "Loan",
        "root": {"kind": "Part", "id": "rate", "component": "input", "bind": {
            "value": {"anchor": "00000000-0000-0000-0000-000000000001", "address": "Sheet1!B3"}
        }}
    }));
    // The published blocks are listed, and a page is checked against them: the message names the path.
    let (listed, code, text) = dnacalc(&["skin", "blocks", "--json"]);
    assert_eq!(code, 0, "{text}");
    let blocks = listed["blocks"].as_array().unwrap();
    let block = |id: &str| blocks.iter().find(|block| block["id"] == id).unwrap_or_else(|| panic!("{id}"));
    for id in [
        "action-button", "chart", "clock", "data-frame", "dnakode.live-tree", "entry-form", "input", "notebook-excerpt", "page-link", "range-chart",
        "rich-prose", "scenario-picker", "value", "grid", "page", "toolbar", "status-strip",
    ] {
        block(id);
    }
    assert_eq!(block("input")["slots"][0], serde_json::json!({
        "name": "value", "source_kind": "value", "direction": "read-write", "required": true, "many": false
    }));
    let bound = serde_json::json!({"anchor": "00000000-0000-0000-0000-000000000001", "address": "Sheet1!B3"});
    for (part, reason) in [
        (serde_json::json!({"bind": {"value": bound, "rows": bound}}),
            "root.children[0].bind.rows · Page part rate · input has no rows binding"),
        (serde_json::json!({"bind": {"value": bound}, "props": {"colour": "red"}}),
            "root.children[0].props.colour · Page part rate · input has no colour property"),
        (serde_json::json!({"bind": {}}), "root.children[0].bind · Page part rate needs the value binding"),
        (serde_json::json!({"component": "gauge"}),
            "root.children[0].component · Page part rate names the unknown component gauge"),
    ] {
        let mut node = serde_json::json!({"kind": "part", "id": "rate", "component": "input"});
        node.as_object_mut().unwrap().extend(part.as_object().unwrap().clone());
        save(&serde_json::json!({
            "schema": "dna.page/1", "title": "Loan", "root": {"kind": "stack", "children": [node]}
        }));
        let (_, code, text) = dnacalc(&["skin", "validate", &path]);
        assert_eq!(code, 2);
        assert!(text.contains(reason), "{text}");
    }
    save(&serde_json::json!({
        "schema": "dna.page/1", "title": "Loan",
        "root": {"kind": "Part", "id": "rate", "component": "input", "bind": {"value": bound}}
    }));
    let workbook = temp("skin-bindings.xlsx");
    std::fs::write(&workbook, calc_host::blank_package()).unwrap();
    let (result, code, text) = dnacalc(&["skin", "validate", &path, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(result["bindings"], 1);
    assert!(result["bindings_checked"].is_null());
    let (_, code, text) = dnacalc(&["skin", "validate", &path, "--workbook", &workbook]);
    assert_eq!(code, 2);
    assert!(text.contains("root.bind.value · Sheet1!B3: the workbook has no anchor 00000000-0000-0000-0000-000000000001. `dnacalc skin bind <book> Sheet1!B3 --out <file>`"), "{text}");
}

#[path = "../../dna-skin-runtime/tests/views/mod.rs"]
mod views;

/// Native-only: it runs the command line.
#[test]
fn dc_dyh4q__skin_validate_round_trips_a_view_and_refuses_a_bad_one_at_its_path() {
    let path = temp("view.json");
    let json = |source: &str| serde_json::from_str::<Value>(source).unwrap();
    for (source, bindings) in [(views::LEDGER, 0), (views::PAGE_ONLY, 1)] {
        std::fs::write(&path, source).unwrap();
        let (first, code, text) = dnacalc(&["skin", "validate", &path, "--json"]);
        assert_eq!(code, 0, "{text}");
        assert_eq!(first["schema"], "dna.view/1");
        assert_eq!(first["document"], json(source));
        assert_eq!(first["bindings"], bindings);
        std::fs::write(&path, first["document"].to_string()).unwrap();
        let (again, code, text) = dnacalc(&["skin", "validate", &path, "--json"]);
        assert_eq!(code, 0, "{text}");
        assert_eq!(again, first);
    }
    // The page's cell is not in a new workbook, and the message says which binding asked for it.
    let workbook = temp("view-bindings.xlsx");
    std::fs::write(&workbook, calc_host::blank_package()).unwrap();
    let (_, code, text) = dnacalc(&["skin", "validate", &path, "--workbook", &workbook]);
    assert_eq!(code, 2);
    assert!(text.contains("pages.loan.root.children[0].bind.value · Sheet1!B3: the workbook has no anchor 00000000-0000-0000-0000-000000000001. `dnacalc skin bind <book> Sheet1!B3 --out <file>`"), "{text}");
    for case in views::refused() {
        std::fs::write(&path, &case.source).unwrap();
        let (_, code, text) = dnacalc(&["skin", "validate", &path]);
        assert_eq!(code, 2, "{}: {text}", case.why);
        let message = text.split_once(&format!("{path}: ")).unwrap_or_else(|| panic!("{}: {text}", case.why)).1;
        case.assert(message.trim_end());
    }
}

/// Native-only: it runs the command line.
#[test]
#[allow(non_snake_case)]
fn dc_ceqxn__skin_validate_names_the_member_at_fault_and_the_schemas_and_catalogue_are_printed() {
    let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/guide/skinning/examples");
    let read = |name: &str| serde_json::from_str::<Value>(&std::fs::read_to_string(format!("{examples}/{name}")).unwrap()).unwrap();
    let catalogue = {
        let (catalogue, code, text) = dnacalc(&["skin", "catalogue"]);
        assert_eq!(code, 0, "{text}");
        catalogue
    };
    assert_eq!(catalogue["catalogue"], "dna.catalogue/1");
    assert_eq!(catalogue, serde_json::from_str::<Value>(&std::fs::read_to_string(format!("{examples}/../catalogue.json")).unwrap()).unwrap());
    // The catalogue's blocks are the ones the check runs against.
    let (listed, _, _) = dnacalc(&["skin", "blocks", "--json"]);
    assert_eq!(catalogue["blocks"], listed["blocks"]);
    for entry in catalogue["schemas"].as_array().unwrap() {
        let name = entry["schema"].as_str().unwrap();
        let (schema, code, text) = dnacalc(&["skin", "schema", name]);
        assert_eq!(code, 0, "{text}");
        assert_eq!(schema["title"], name);
        assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
    }
    let (_, code, text) = dnacalc(&["skin", "schema", "dna.deck/1"]);
    assert_eq!(code, 2);
    assert!(text.contains("Unknown schema dna.deck/1"), "{text}");
    // Every shipped document passes, and each one of a region is the catalogue's minimal document for it.
    let path = temp("catalogue-case.json");
    for example in catalogue["examples"].as_array().unwrap() {
        let file = format!("{examples}/../{}", example["file"].as_str().unwrap());
        let (report, code, text) = dnacalc(&["skin", "validate", &file, "--json"]);
        assert_eq!(code, 0, "{file}: {text}");
        assert_eq!(report["schema"], example["schema"]);
    }
    assert!(catalogue["examples"].as_array().unwrap().len() >= 11);
    // Every refusal the catalogue lists is what the command line says, with the path as data.
    let workbook = temp("catalogue-case.xlsx");
    std::fs::write(&workbook, calc_host::blank_package()).unwrap();
    let refusals = catalogue["refusals"].as_array().unwrap();
    for refusal in refusals {
        let mut document = read(refusal["of"].as_str().unwrap());
        for (pointer, value) in refusal["set"].as_object().unwrap() {
            let (parent, name) = pointer.rsplit_once('/').unwrap();
            match document.pointer_mut(parent).unwrap() {
                Value::Array(list) => list[name.parse::<usize>().unwrap()] = value.clone(),
                parent => parent[name] = value.clone(),
            }
        }
        std::fs::write(&path, document.to_string()).unwrap();
        let mut args = vec!["skin", "validate", path.as_str(), "--json"];
        // A case names the workbook it is checked against: an empty one, or one of the examples.
        let example = refusal["workbook"].as_str().filter(|name| *name != "blank").map(|name| format!("{examples}/{name}"));
        if refusal["needs_workbook"] == true {
            args.extend(["--workbook", example.as_deref().unwrap_or(workbook.as_str())]);
        }
        let (report, code, text) = dnacalc(&args);
        assert_eq!(code, 2, "{}: {text}", refusal["why"]);
        assert_eq!(report["faults"][0]["path"], refusal["path"], "{}", refusal["why"]);
        assert_eq!(report["faults"][0]["reason"], refusal["reason"], "{}", refusal["why"]);
        assert!(report["error"].as_str().unwrap().contains(refusal["reason"].as_str().unwrap()), "{text}");
    }
    for why in ["missing component", "bad prop", "invalid chord", "binding the workbook does not hold"] {
        assert!(refusals.iter().any(|refusal| refusal["why"].as_str().unwrap().starts_with(why)), "{why}");
    }
}

#[cfg(not(windows))]
#[test]
fn headless_file_dialogs_reverse_map_mounted_paths_and_support_cancel() {
    let book = dialog_workbook(
        "file-dialog-persona.xlsm",
        r#"Public Function PickAndSave() As String
    Dim openPath As Variant
    Dim savePath As Variant
    Dim cancelled As Variant
    Dim line As String
    Application.DefaultFilePath = "D:\Models\Out"
    openPath = Application.GetOpenFilename("Text,*.txt", , "Pick Source")
    cancelled = Application.GetOpenFilename("Text,*.txt", , "Skip Source")
    savePath = Application.GetSaveAsFilename("out.txt", "Text,*.txt", , "Pick Output")
    Open CStr(openPath) For Input As #1
    Line Input #1, line
    Close #1
    Open CStr(savePath) For Output As #2
    Print #2, line & "|saved"
    Close #2
    PickAndSave = Application.DefaultFilePath & "|" & CStr(openPath) & "|" & CStr(VarType(cancelled)) & "|" & CStr(cancelled) & "|" & CStr(savePath) & "|" & line
End Function

Public Function UnansweredPicker() As String
    On Error Resume Next
    UnansweredPicker = CStr(Application.GetOpenFilename(, , "NoAnswer"))
End Function
"#,
    );
    let folder = Path::new(&book).parent().unwrap();
    let input = folder.join("dialog-input.txt");
    let output = folder.join("dialog-output.txt");
    let _ = std::fs::remove_file(&output);
    std::fs::write(&input, b"from-host-file\r\n").unwrap();

    let config = temp("file-dialog-mounts.toml");
    std::fs::write(
        &config,
        format!("[[mount]]\nwindows = 'D:\\Models'\nhost = '{}'\nmode = 'read-write'\n", folder.display()),
    )
    .unwrap();
    let answers = temp("file-dialog-answers.json");
    std::fs::write(
        &answers,
        serde_json::json!({
            "file_open": {
                "Pick Source": input.to_str().unwrap(),
                "Skip Source": Value::Null,
            },
            "file_save": {
                "Pick Output": output.to_str().unwrap(),
            },
        })
        .to_string(),
    )
    .unwrap();

    let (report, code, text) = dnacalc(&[
        "run", &book, "--mounts", &config, "--answers", &answers,
        "--macro", "Dialogs.PickAndSave", "--macro-level", "guarded", "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        report["result"]["value"],
        r"D:\Models\Out|D:\Models\dialog-input.txt|11|False|D:\Models\dialog-output.txt|from-host-file",
    );
    assert_eq!(std::fs::read_to_string(&output).unwrap().trim(), "from-host-file|saved");
    let dialogs = report["invocation"]["dialogs"].as_array().unwrap();
    assert_eq!(dialogs.len(), 3);
    assert_eq!(dialogs[0]["member"], "GetOpenFilename");
    assert_eq!(dialogs[0]["answer"], r"D:\Models\dialog-input.txt");
    assert_eq!(dialogs[1]["member"], "GetOpenFilename");
    assert_eq!(dialogs[1]["answer"], false);
    assert_eq!(dialogs[2]["member"], "GetSaveAsFilename");
    assert_eq!(dialogs[2]["answer"], r"D:\Models\dialog-output.txt");

    let (report, code, text) = dnacalc(&[
        "run", &book, "--mounts", &config, "--macro", "Dialogs.UnansweredPicker",
        "--macro-level", "guarded", "--json",
    ]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(report["invocation"]["outcome"]["kind"], "not-available-here");
    assert_eq!(report["invocation"]["outcome"]["need"], "ui.filedialog");
}

#[cfg(not(windows))]
#[test]
fn picked_file_outside_mounts_creates_session_mount_and_multiselect_returns_array() {
    let book = dialog_workbook(
        "file-dialog-session-mount.xlsm",
        r#"Public Function UseSessionMounts() As String
    Dim picks As Variant
    Dim savePath As Variant
    Dim line As String
    Dim writeErr As Long
    Dim emptyPathErr As Long
    Application.DefaultFilePath = "D:\Book\Sub\"
    On Error Resume Next
    Application.DefaultFilePath = ""
    emptyPathErr = Err.Number
    Err.Clear
    On Error GoTo 0
    picks = Application.GetOpenFilename("Text,*.txt", , "External Read", , True)
    Open CStr(picks(1)) For Input As #1
    Line Input #1, line
    Close #1
    On Error Resume Next
    Open CStr(picks(1)) For Output As #2
    writeErr = Err.Number
    Err.Clear
    On Error GoTo 0
    savePath = Application.GetSaveAsFilename("out.txt", "Text,*.txt", , "External Save")
    Open CStr(savePath) For Output As #3
    Print #3, line & "|written"
    Close #3
    UseSessionMounts = Application.DefaultFilePath & "|" & CStr(emptyPathErr) & "|" & CStr(LBound(picks)) & ":" & CStr(UBound(picks)) & "|" & CStr(writeErr) & "|" & line
End Function
"#,
    );
    let folder = Path::new(&book).parent().unwrap();
    let read_dir = folder.join("picked-read-only");
    let write_dir = folder.join("picked-read-write");
    std::fs::create_dir_all(&read_dir).unwrap();
    std::fs::create_dir_all(&write_dir).unwrap();
    let read_file = read_dir.join("source.txt");
    let save_file = write_dir.join("target.txt");
    let _ = std::fs::remove_file(&save_file);
    std::fs::write(&read_file, b"session-grant\r\n").unwrap();

    // Only mount a private C: root and the workbook folder (not picked-read-only or picked-read-write).
    let book_dir = folder.join("book-only");
    std::fs::create_dir_all(&book_dir).unwrap();
    let private_c = folder.join("private-c-session");
    std::fs::create_dir_all(&private_c).unwrap();
    let isolated_book = book_dir.join("isolated.xlsm");
    std::fs::copy(&book, &isolated_book).unwrap();

    let config = temp("file-dialog-session-mounts.toml");
    std::fs::write(
        &config,
        format!(
            "[[mount]]\nwindows = 'C:\\'\nhost = '{}'\nmode = 'read-write'\n[[mount]]\nwindows = 'D:\\Book'\nhost = '{}'\nmode = 'read'\n",
            private_c.display(),
            book_dir.display(),
        ),
    )
    .unwrap();
    let answers = temp("file-dialog-session-answers.json");
    std::fs::write(
        &answers,
        serde_json::json!({
            "file_open": {
                "External Read": read_file.to_str().unwrap(),
            },
            "file_save": {
                "External Save": save_file.to_str().unwrap(),
            },
        })
        .to_string(),
    )
    .unwrap();

    let (report, code, text) = dnacalc(&[
        "run",
        isolated_book.to_str().unwrap(),
        "--mounts",
        &config,
        "--answers",
        &answers,
        "--macro",
        "Dialogs.UseSessionMounts",
        "--macro-level",
        "guarded",
        "--json",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        report["result"]["value"],
        r"D:\Book\Sub|1004|1:1|75|session-grant",
    );
    assert_eq!(
        std::fs::read_to_string(&save_file).unwrap().trim(),
        "session-grant|written"
    );
}

/// Native-only: runs the CLI on an authored workbook.
/// dc-63dlo: `dnacalc run --json` names the class, the line and who decided when an outside object
/// fails, whether the error reached the caller or VBA caught it.
#[test]
fn a_failed_outside_object_is_explained_in_the_report() {
    let book = dialog_workbook(
        "outside-failure.xlsm",
        "Public Function Caught() As Long\n    On Error Resume Next\n    Dim o As Object\n    Set o = CreateObject(\"No.Such.Class\")\n    Caught = Err.Number\nEnd Function\nPublic Sub Uncaught()\n    Dim o As Object\n    Set o = CreateObject(\"No.Such.Class\")\nEnd Sub\n",
    );
    let run = |level: &str, name: &str| {
        dnacalc(&["run", &book, "--macro", name, "--macro-level", level, "--json"])
    };
    for (level, layer) in [("unguarded", None), ("guarded", Some("policy"))] {
        let (caught, code, text) = run(level, "Dialogs.Caught");
        assert_eq!(code, 0, "{text}");
        assert_eq!(caught["result"]["value"], 429.0, "{text}");
        let (uncaught, code, text) = run(level, "Dialogs.Uncaught");
        assert_eq!(code, 1, "{text}");
        assert_eq!(uncaught["invocation"]["outcome"]["kind"], "runtime-error", "{text}");
        assert_eq!(uncaught["invocation"]["outcome"]["number"], 429, "{text}");
        for (report, line) in [(caught, 4), (uncaught, 9)] {
            let failure = &report["invocation"]["outside_failure"];
            assert_eq!(failure["class"], "No.Such.Class", "{report}");
            assert_eq!(failure["binding"], "late");
            assert_eq!(failure["error"]["number"], 429);
            assert_eq!((&failure["module"], &failure["line"]), (&"Dialogs".into(), &line.into()));
            if let Some(layer) = layer {
                assert_eq!(failure["decided_by"], layer);
            }
        }
    }
    // dc-gzua2: without running it, the portability report says the same of both statements.
    let (report, code, text) = dnacalc(&["portability", &book, "--host", "all", "--json"]);
    assert_eq!(code, 0, "{text}");
    let here = if cfg!(windows) { "windows" } else { "linux" };
    let profile = report["profiles"].as_array().unwrap().iter().find(|p| p["host"] == here).unwrap();
    let [said] = &profile["vba"]["outside"].as_array().unwrap()[..] else {
        panic!("one request, made in two places: {}", profile["vba"]["outside"]);
    };
    assert_eq!((&said["request"], &said["class"]), (&"create".into(), &"No.Such.Class".into()));
    assert_eq!((&said["early"], &said["error"]), (&false.into(), &429.into()));
    let lines: Vec<_> = said["sites"].as_array().unwrap().iter()
        .map(|site| (site["module"].as_str().unwrap(), site["line"].as_u64().unwrap(), site["handles_errors"].as_bool().unwrap()))
        .collect();
    assert_eq!(lines, [("Dialogs", 4, true), ("Dialogs", 9, false)]);
    if cfg!(target_os = "linux") {
        let (_, _, text) = dnacalc(&["portability", &book, "--host", "linux"]);
        let line = "  Outside create No.Such.Class, late bound: error 429 (linux has no such class); Dialogs line 4, Dialogs line 9";
        assert!(text.lines().any(|found| found == line), "{text}");
    }
}

/// Native-only: runs the CLI on an authored workbook.
/// dc-jod42: the report names the engine that ran the project, and on request what the JIT would refuse. The macro
/// itself still runs.
#[test]
fn the_report_names_the_engine_and_why_the_jit_declines_a_project() {
    let plain = dialog_workbook(
        "engine-plain.xlsm",
        "Public Function Answer() As Long\n    Answer = 42\nEnd Function\n",
    );
    let path = temp("engine-events.xlsm");
    let bytes = calc_doc::source_vba_package(&[
        calc_doc::SourceModule {
            name: "Dialogs",
            kind: calc_doc::SourceModuleKind::Standard,
            source: "Public Function Answer() As Long\n    Answer = 42\nEnd Function\n",
        },
        calc_doc::SourceModule {
            name: "Listener",
            kind: calc_doc::SourceModuleKind::Class,
            source: "Public WithEvents App As Excel.Application\nPrivate Sub App_WorkbookOpen(ByVal Wb As Excel.Workbook)\nEnd Sub\n",
        },
    ])
    .unwrap();
    std::fs::write(&path, bytes).unwrap();
    let run = |book: &str, extra: &[&str]| {
        let mut args = vec!["run", book, "--macro", "Dialogs.Answer", "--macro-level", "guarded", "--json"];
        args.extend(extra);
        dnacalc(&args)
    };

    // The JIT where DNA Calc uses it, the interpreter elsewhere.
    let usual = if cfg!(any(target_arch = "x86_64", all(target_os = "macos", target_arch = "aarch64"))) { "jit" } else { "vm3" };
    let (report, code, text) = run(&plain, &[]);
    assert_eq!((code, &report["macros"]["engine"]), (0, &usual.into()), "{text}");
    assert!(report["macros"].get("jit_declines").is_none(), "{text}");
    let (report, code, text) = run(&plain, &["--vba-backend", "vm3", "--jit-report"]);
    assert_eq!((code, &report["macros"]["engine"]), (0, &"vm3".into()), "{text}");
    assert_eq!(report["macros"]["jit_declines"], serde_json::json!([]), "{text}");

    let (report, code, text) = run(&path, &["--jit-report"]);
    assert_eq!((code, &report["result"]["value"]), (0, &42.0.into()), "{text}");
    assert_eq!(report["macros"]["engine"], usual);
    assert_eq!(report["macros"]["jit_declines"], serde_json::json!([]), "{text}");

    // The same list without running anything, for a corpus.
    let (report, code, text) = dnacalc(&["portability", &path, "--jit-report", "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["jit"], serde_json::json!({"project": true, "declines": []}), "{text}");
}

/// Native-only: compiles a C library and runs it against an authored workbook.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn native_declare_runs_only_unguarded_and_guarded_audits_the_call() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native_policy.c");
    let file = format!("dnacalc_native_policy.{}", std::env::consts::DLL_EXTENSION);
    let library = temp(&file);
    let compile = std::process::Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args([
            "-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC",
        ])
        .arg(&source)
        .args(["-o", &library])
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let book = dialog_workbook(
        "native-policy.xlsm",
        r#"Private Declare PtrSafe Function Twice Lib "dnacalc_native_policy.dll" (ByVal value As Long) As Long
Public Function TryNative() As String
    Dim value As Long, osError As Long
    value = Twice(21)
    osError = Err.LastDllError
    TryNative = CStr(Err.Number) & ":" & CStr(value) & ":" & CStr(osError)
End Function
"#,
    );
    let run = |level| {
        dnacalc(&[
            "run",
            &book,
            "--macro",
            "Dialogs.TryNative",
            "--macro-level",
            level,
            "--json",
        ])
    };
    let (off, code, _) = run("off");
    assert_eq!(code, 2, "{off}");
    assert!(
        off["error"]
            .as_str()
            .unwrap()
            .contains("macro security is Off")
    );
    let (guarded, code, _) = run("guarded");
    assert_eq!(code, 1, "{guarded}");
    assert_eq!(guarded["invocation"]["outcome"]["number"], 53);
    let denials = guarded["invocation"]["denials"].as_array().unwrap();
    assert_eq!(denials.len(), 1, "{guarded}");
    assert_eq!(denials[0]["capability"], "ffi");
    assert!(
        denials[0]["subject"]
            .as_str()
            .is_some_and(|subject| subject.contains("dnacalc_native_policy.dll")),
        "{guarded}"
    );
    let (unguarded, code, _) = run("unguarded");
    assert_eq!(code, 0, "{unguarded}");
    assert_eq!(unguarded["result"]["value"], "0:42:1234");

    let (report, code, output) = dnacalc(&["portability", &book, "--host", "all", "--json"]);
    assert_eq!(code, 0, "{output}");
    let profiles = report["profiles"].as_array().unwrap();
    for (host, verdict, status) in [
        ("windows", "native", "runs"),
        ("macos", "native", "runs"),
        ("linux", "native", "runs"),
        ("server", "native", "runs"),
        ("web-hosted", "reject", "cannot_run"),
        ("web-wasm", "reject", "cannot_run"),
        ("wasi", "reject", "cannot_run"),
    ] {
        let vba = &profiles
            .iter()
            .find(|profile| profile["host"] == host)
            .unwrap()["vba"];
        assert!(
            vba["findings"].as_array().unwrap().iter().any(|finding| {
                finding["feature"] == "Declare" && finding["verdict"] == verdict
            }),
            "{host}: {vba}"
        );
        assert!(
            vba["procedures"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| { entry["procedure"] == "TryNative" && entry["status"] == status }),
            "{host}: {vba}"
        );
    }

    let configured = PathBuf::from(temp("configured-native-libraries"));
    std::fs::create_dir_all(&configured).unwrap();
    std::fs::rename(&library, configured.join(&file)).unwrap();
    let mount = temp("native-policy-mounts.toml");
    let workbook_directory = Path::new(&book).parent().unwrap();
    std::fs::write(
        &mount,
        format!(
            "native_library_dirs = ['configured-native-libraries']\n[[mount]]\nwindows = 'C:\\'\nhost = '{}'\n",
            workbook_directory.display(),
        ),
    )
    .unwrap();
    let (report, code, _) = dnacalc(&[
        "run",
        &book,
        "--macro",
        "Dialogs.TryNative",
        "--macro-level",
        "unguarded",
        "--mounts",
        &mount,
        "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["value"], "0:42:1234");

    // A library of the same name put beside the workbook does not replace the configured one:
    // the configured folders come first (dc-psyfa).
    let planted = Path::new(&book).with_file_name(&file);
    let compile = std::process::Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-DFACTOR=3"])
        .arg(&source)
        .arg("-o")
        .arg(&planted)
        .output()
        .unwrap();
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let (report, code, _) = dnacalc(&[
        "run",
        &book,
        "--macro",
        "Dialogs.TryNative",
        "--macro-level",
        "unguarded",
        "--mounts",
        &mount,
        "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["value"], "0:42:1234");
    // With no configured folder, the workbook's folder is still searched.
    let (report, code, _) = run("unguarded");
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["value"], "0:63:1234");
    std::fs::remove_file(&planted).unwrap();
}

/// Native-only: a C library sorts an array in the order that a macro's procedure gives.
#[cfg(any(all(target_os = "linux", target_arch = "x86_64"), target_os = "macos"))]
#[test]
fn a_native_library_calls_back_an_unguarded_macro() {
    let folder = PathBuf::from(temp("native-callback"));
    std::fs::create_dir_all(&folder).unwrap();
    let library = folder.join(format!("libdnacalc_sort.{}", std::env::consts::DLL_EXTENSION));
    let compile = std::process::Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native_callback.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .unwrap();
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let book = dialog_workbook(
        "native-callback.xlsm",
        r#"Private Declare PtrSafe Function SortItems Lib "dnacalc_sort.dll" (ByRef first As Long, ByVal count As Long, ByVal compare As LongPtr) As Long

Private Function Largest(ByVal left As Long, ByVal right As Long) As Long
    Largest = right - left
End Function

Public Function TrySort() As String
    Dim items(1 To 4) As Long, asked As Long
    items(1) = 3: items(2) = -7: items(3) = 12: items(4) = 5
    On Error Resume Next
    asked = SortItems(items(1), 4, AddressOf Largest)
    TrySort = Err.Number & ":" & asked & ":" & items(1) & "," & items(2) & "," & items(3) & "," & items(4)
End Function
"#,
    );
    let mounts = temp("native-callback-mounts.toml");
    let text = format!(
        "native_library_dirs = ['native-callback']\n[[mount]]\nwindows = 'C:\\'\nhost = '{}'\n",
        Path::new(&book).parent().unwrap().display(),
    );
    std::fs::write(&mounts, text).unwrap();
    let run = |level| {
        dnacalc(&["run", &book, "--macro", "Dialogs.TrySort", "--macro-level", level, "--mounts", &mounts, "--json"])
    };
    // No list of functions is needed, as in Excel.
    let (report, code, output) = run("unguarded");
    assert_eq!(code, 0, "{output}");
    assert_eq!(report["result"]["value"], "0:6:12,5,3,-7");
    // The person's own file is read without --mounts and without Windows compatibility too.
    let settings = PathBuf::from(temp("native-callback-settings"));
    std::fs::create_dir_all(settings.join("dnacalc")).unwrap();
    std::fs::write(settings.join("dnacalc/mounts.toml"), format!("native_library_dirs = ['{}']\n", folder.display())).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
        .args(["run", &book, "--macro", "Dialogs.TrySort", "--macro-level", "unguarded", "--json"])
        .env("XDG_CONFIG_HOME", &settings)
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["result"]["value"], "0:6:12,5,3,-7", "{report}");
    // Guarded calls no native library.
    let (report, _, _) = run("guarded");
    assert_eq!(report["result"]["value"], "53:0:3,-7,12,5", "{report}");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "support/native_addin.rs"]
mod native_addin;

/// Native-only: compiles a C add-in and verifies a recalculated file cache.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn recalc_save_replaces_an_old_native_addin_cache() {
    use calc_doc::model::value::{CellKey, ExcelText, WorksheetErrorCode};
    use calc_doc::model::{CachedValue, CellInput, FormulaText, OpBatch, WorkbookOp};
    use std::sync::Arc;

    let library = native_addin::build();
    let stale = temp("recalc-addin-stale.xlsx");
    let saved = temp("recalc-addin-output.xlsx");
    let source = Arc::new(calc_doc::MemorySource::new(calc_doc::blank_package()));
    let document = calc_doc::open(source, &Default::default()).unwrap();
    let loaded = calc_doc::load(&document, &mut Default::default()).unwrap();
    let cells = [1, 2].map(|row| CellKey::new(loaded.sheets()[0].id(), row, 1).unwrap());
    let operations = cells.into_iter().zip(["DnaPortableAdd(19,23)", "A1+1"]).map(|(at, text)| {
        let text = ExcelText::from_utf16_code_units(text.encode_utf16().collect());
        WorkbookOp::SetCell { at, input: CellInput::Formula(FormulaText::new(text).unwrap()) }
    }).collect();
    let model = loaded.model();
    let edited = calc_doc::prepare_edit(model, &OpBatch { base: model.revision(), operations })
        .unwrap()
        .into_model();
    let old_caches = cells.into_iter().map(|at| (at, CachedValue::Error(WorksheetErrorCode::Name))).collect();
    let snapshot = loaded.snapshot_with_values(&edited, old_caches);
    let mut bytes = Vec::new();
    calc_doc::write(calc_doc::prepare_save(&snapshot, &Default::default()).unwrap(), &mut bytes).unwrap();
    std::fs::write(&stale, bytes).unwrap();
    let (before, code, _) = dnacalc(&["get", &stale, "A1", "A2", "--json"]);
    assert_eq!(code, 0, "{before}");
    for cell in before["cells"].as_array().unwrap() {
        assert_eq!(cell["cached"]["value"], "Name", "{cell}");
    }

    let (recalc, code, _) = dnacalc(&[
        "recalc", &stale, "--addin", library.to_str().unwrap(), "--macro-level", "unguarded",
        "--out", &saved, "--json",
    ]);
    assert_eq!(code, 0, "{recalc}");
    assert_eq!(recalc["calculated"], 2, "{recalc}");
    let (after, code, _) = dnacalc(&["get", &saved, "A1", "A2", "--json"]);
    assert_eq!(code, 0, "{after}");
    // Reopen without the add-in so the fresh result cannot mask an old saved cache.
    for (cell, value) in after["cells"].as_array().unwrap().iter().zip([42.0, 43.0]) {
        assert_eq!(cell["cached"]["value"], value, "{cell}");
    }
}

/// Native-only: compiles a C add-in and invokes it from an authored workbook.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn cli_loads_a_native_addin_only_unguarded() {
    let path = native_addin::build();
    let library = path.to_str().unwrap();
    let book = dialog_workbook(
        "portable-addin.xlsm",
        r#"Public Sub FillCell()
    Range("A1").Formula = "=DnaPortableHostSum(19,23)"
    Range("A2").Formula = "=Probe.DOUBLE(21)"
End Sub"#,
    );
    let saved = temp("portable-addin-saved.xlsm");
    let manifest =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/office-addin/manifest.xml");
    let office = manifest.to_str().unwrap();
    for level in ["off", "guarded"] {
        let (report, code, _) = dnacalc(&[
            "recalc",
            &book,
            "--addin",
            library,
            "--macro-level",
            level,
            "--json",
        ]);
        assert_eq!(code, 2, "{report}");
        let failure = report["error"].as_str().unwrap();
        assert!(
            failure.to_lowercase().contains(level) && failure.contains("unguarded"),
            "{failure}"
        );
    }
    let pe = path.with_file_name("windows.xll");
    std::fs::write(&pe, b"MZ\0\0").unwrap();
    let (report, code, _) = dnacalc(&[
        "recalc",
        &book,
        "--addin",
        pe.to_str().unwrap(),
        "--macro-level",
        "unguarded",
        "--json",
    ]);
    assert_eq!(code, 2, "{report}");
    assert!(
        report["error"]
            .as_str()
            .unwrap()
            .contains(if cfg!(target_os = "macos") { "built again for the Mac" } else { "built again for Linux" })
    );

    let (_, code, text) = dnacalc(&[
        "run",
        &book,
        "--macro",
        "Dialogs.FillCell",
        "--addin",
        library,
        "--macro-level",
        "unguarded",
        "--addin",
        office,
        "--out",
        &saved,
    ]);
    assert_eq!(code, 0, "{text}");
    let (report, code, _) = dnacalc(&[
        "diff",
        &saved,
        "--addin",
        library,
        "--addin",
        office,
        "--macro-level",
        "unguarded",
        "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["matched"], 2, "{report}");
    for cell in report["cells"].as_array().unwrap() {
        assert_eq!(cell["calculated"]["value"], 42.0, "{cell}");
    }
    let (report, code, _) = dnacalc(&[
        "recalc",
        &saved,
        "--addin",
        library,
        "--addin",
        office,
        "--macro-level",
        "unguarded",
        "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["calculated"], 2);
}

/// Native-only: runs a dnacalc subprocess and checks its kernel-enforced filesystem access.
#[cfg(target_os = "linux")]
#[test]
fn run_sandbox_limits_native_code_to_the_mounts() {
    let dir = PathBuf::from(temp("sandbox"));
    let mounted = dir.join("mounted");
    let read_only = dir.join("read-only");
    let outside = dir.join("outside");
    for path in [&mounted, &read_only, &outside] {
        std::fs::create_dir_all(path).unwrap();
    }
    let inside_file = read_only.join("read.txt");
    let output_file = mounted.join("created.txt");
    let outside_file = outside.join("outside.txt");
    std::fs::write(&inside_file, "readable").unwrap();
    std::fs::write(&outside_file, "outside").unwrap();
    let config = dir.join("mounts.toml");
    std::fs::write(
        &config,
        format!(
            "[[mount]]\nwindows = 'C:\\'\nhost = '{}'\nmode = 'read-write'\n\
             [[mount]]\nwindows = 'D:\\'\nhost = '{}'\nmode = 'read'\n",
            mounted.display(),
            read_only.display(),
        ),
    )
    .unwrap();

    let book = dialog_workbook(
        "sandbox.xlsm",
        r#"Private Declare PtrSafe Function ProbeMounts Lib "sandbox_policy.dll" (ByVal ro As String, ByVal rw As String, ByVal outside As String) As Long
Private Declare PtrSafe Function ProbeNetwork Lib "sandbox_policy.dll" (ByVal port As Long) As Long
Public Function TryNative(ByVal ro As String, ByVal rw As String, ByVal outside As String) As Long
    TryNative = ProbeMounts(ro, rw, outside)
End Function
Public Function TryNetwork(ByVal port As Variant) As Long
    TryNetwork = ProbeNetwork(CLng(port))
End Function
"#,
    );
    let local_book = mounted.join("sandbox.xlsm");
    std::fs::rename(book, &local_book).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sandbox_policy.c");
    let build = std::process::Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args([
            "-std=c11", "-Wall", "-Wextra", "-Werror", "-fPIC", "-shared",
        ])
        .arg(source)
        .arg("-o")
        .arg(mounted.join("sandbox_policy.so"))
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );

    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    // Something to reach over TCP: native code in the sandbox must not connect to it (mvf1).
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let run_macro = |level: &str, name: &str, args: &[&std::ffi::OsStr]| {
        let inherited = std::fs::File::open(&outside_file).unwrap();
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"));
        command
            .arg("run")
            .arg(&local_book)
            .args(["--sandbox", "--mounts"])
            .arg(&config)
            .args(["--macro", name, "--macro-level", level, "--json"]);
        for arg in args {
            command.arg("--arg").arg(arg);
        }
        // SAFETY: this pre-exec closure only calls async-signal-safe descriptor operations.
        unsafe {
            command.pre_exec(move || {
                if libc::dup2(inherited.as_raw_fd(), 254) < 0
                    || libc::fcntl(254, libc::F_SETFD, 0) < 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let run = command.output().unwrap();
        let reply: Value = serde_json::from_slice(&run.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&run.stderr)));
        (run.status.code(), reply)
    };
    let run = |level: &str| {
        run_macro(
            level,
            "Dialogs.TryNative",
            &[inside_file.as_os_str(), output_file.as_os_str(), outside_file.as_os_str()],
        )
    };
    // SAFETY: this is the kernel's read-only ABI query with a null buffer.
    let abi = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<u64>(),
            0usize,
            1u32,
        )
    };
    let (status, reply) = run("unguarded");
    if abi < 6 {
        assert_eq!(status, Some(2), "{reply}");
        assert!(
            reply["error"].as_str().unwrap().contains("Landlock"),
            "{reply}"
        );
        return;
    }
    assert_eq!(status, Some(0), "{reply}");
    assert_eq!(reply["result"]["value"], 5.0, "{reply}");
    assert_eq!(std::fs::read_to_string(&inside_file).unwrap(), "readable");
    assert!(output_file.is_file());
    assert_eq!(std::fs::read_to_string(&outside_file).unwrap(), "outside");
    // No TCP connection, UDP or UNIX socket, abstract socket or signal to the test process: bits 0 to 4 clear.
    let (status, reply) = run_macro("unguarded", "Dialogs.TryNetwork", &[std::ffi::OsStr::new(&port)]);
    assert_eq!(status, Some(0), "{reply}");
    assert_eq!(reply["result"]["value"], 0.0, "{reply}");
    drop(listener);
    let (status, reply) = run("guarded");
    assert_eq!(status, Some(1), "{reply}");
    assert_eq!(reply["invocation"]["outcome"]["number"], 53, "{reply}");
    let (status, reply) = run("off");
    assert_eq!(status, Some(2), "{reply}");
    assert!(
        reply["error"]
            .as_str()
            .unwrap()
            .contains("macro security is Off"),
        "{reply}"
    );
}

/// Native-only: loads the Excel-DNA and xlOil_Python Linux builds into the command line's one add-in route
/// (dc-53y8x): EXCELDNA_LINUX_BUILD (migration/exceldna-linux/build.sh), XLOIL_LINUX_BUILD and XLOIL_PYTHON_PACKAGE
/// (migration/xloil-linux). Run alone: `cargo test -p dnacalc --test cli recompiled -- --ignored`.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA and xlOil_Python Linux builds: EXCELDNA_LINUX_BUILD, XLOIL_LINUX_BUILD, XLOIL_PYTHON_PACKAGE"]
fn cli_calculates_recompiled_excel_dna_and_xloil_python_addins() {
    let exceldna = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("ExcelDnaTest.xll");
    let xloil = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("xloil_py_test.xll");
    let package = std::env::var("XLOIL_PYTHON_PACKAGE").expect("XLOIL_PYTHON_PACKAGE");
    // SAFETY: set before this process loads either add-in or starts a thread of its own for them.
    unsafe {
        std::env::set_var("PYTHONPATH", &package);
        if std::env::var_os("PYTHONEXECUTABLE").is_none() {
            std::env::set_var("PYTHONEXECUTABLE", "/usr/bin/python3");
        }
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/calc-doc/tests/fixtures/reader_tolerance/array-inner-formula-control.xlsx");
    let book = temp("recompiled-addins.xlsx");
    let (report, code, _) = dnacalc(&[
        "set",
        source.to_str().unwrap(),
        "Z1",
        "=DnaAdd(2,3)",
        "Z2",
        "=DnaGreet(\"Linux\")",
        "Z3",
        "=PyAdd(2,3)",
        "Z4",
        "=PyGreet(\"DNA\")",
        "--out",
        &book,
        "--json",
    ]);
    assert!(code <= 1, "{report}");
    for level in ["off", "guarded"] {
        let (report, code, _) = dnacalc(&["diff", &book, "--addin", exceldna.to_str().unwrap(), "--macro-level", level, "--json"]);
        assert_eq!(code, 2, "{level}: {report}");
    }
    let (report, _, _) = dnacalc(&[
        "diff",
        &book,
        "--addin",
        exceldna.to_str().unwrap(),
        "--addin",
        xloil.to_str().unwrap(),
        "--macro-level",
        "unguarded",
        "--json",
    ]);
    let calculated = |cell: &str| {
        report["cells"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["cell"].as_str().is_some_and(|name| name.ends_with(cell)))
            .unwrap_or_else(|| panic!("{cell} in {report}"))["calculated"]["value"]
            .clone()
    };
    assert_eq!(calculated("!Z1"), 5.0);
    assert_eq!(calculated("!Z2"), "Hello, Linux");
    assert_eq!(calculated("!Z3"), 5.0);
    assert_eq!(calculated("!Z4"), "Hello from Python, DNA");
}

/// Native-only: the folder that build-python.sh makes for authors: a Python file beside a copy of its .xll is an add-in,
/// with nothing set in the environment.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the xlOil_Python Linux build: XLOIL_LINUX_BUILD"]
fn a_python_file_in_the_xloil_folder_is_an_add_in() {
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    // A process of its own: an embedded Python starts once, with the environment of its first add-in.
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONEXECUTABLE")
        .args(["set", source.to_str().unwrap(), "Y1", "1", "Y2", "2", "Y3", "30"])
        .args(["Z1", "=TRIMMED(Y1:Y3,0.34)", "Z2", "=GREET(\"DNA\")", "Z3", "=SUM(SCALED(Y1:Y3))", "--json"])
        .args(["--macro-level", "unguarded", "--addin", kit.join("MyFunctions.xll").to_str().unwrap()])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&ran.stdout).unwrap();
    let value = |at: usize| report["cells"][at]["value"]["value"].clone();
    assert_eq!((value(3), value(4), value(5)), (2.0.into(), "Hello, DNA!".into(), 1.1.into()), "{report}");

    // Functions that answer later, live data that two cells share, the calling cell, and a command. A command's own
    // process again.
    let live = |arguments: &[&str]| -> Value {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .env_remove("PYTHONPATH")
            .env_remove("PYTHONEXECUTABLE")
            .args(arguments)
            .args(["--json", "--wait", "5", "--macro-level", "unguarded"])
            .args(["--addin", kit.join("LiveFunctions.xll").to_str().unwrap()])
            .output()
            .unwrap();
        serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
    };
    let report = live(&[
        "set", source.to_str().unwrap(), "Z1", "=TWICE_LATER(21)", "Z2", "=COUNT_TO(4)>0",
        "Z3", "=LEFT(SHARED_CLOCK(\"now\"),3)", "Z4", "=LEFT(SHARED_CLOCK(\"now\"),3)", "Z5", "=RIGHT(WHERE_AM_I(),2)",
    ]);
    let values: Vec<_> = (0..5).map(|at| report["cells"][at]["value"]["value"].clone()).collect();
    assert_eq!(json!(values), json!([42.0, true, "now", "now", "Z5"]), "{report}");
    let made = temp("python-command.xlsx");
    live(&["run", source.to_str().unwrap(), "--macro", "FillSheet", "--out", &made]);
    let (cells, _, text) = dnacalc(&["get", &made, "Report!B4", "A6", "--json"]);
    let value = |at: usize| cells["cells"][at]["value"]["value"].clone();
    assert_eq!((value(0), value(1)), (6.5.into(), "from another thread".into()), "{text}");
}

/// Native-only: the workbooks that xlOil tests itself with, against the values that Excel saved in them. What differs is
/// listed with its reason. `migration/linux-addins.sh test` runs it.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD, XLOIL_PYTHON_PACKAGE, and numpy, pandas and tzdata"]
fn xloils_own_test_workbooks_calculate_as_in_excel() {
    let build = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD"));
    let package = PathBuf::from(std::env::var("XLOIL_PYTHON_PACKAGE").expect("XLOIL_PYTHON_PACKAGE"));
    let tests = package.join("../../../tests");
    let at = PathBuf::from(temp("xloil-books"));
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(&at).unwrap();
    // Each in a process of its own: Python starts once in one.
    let run = |addin: &Path, arguments: &[&str]| -> Value {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .env_remove("PYTHONPATH")
            .env("XLOIL_SETTINGS_DIR", &at)
            .args(arguments)
            .args(["--json", "--macro-level", "unguarded", "--addin", addin.to_str().unwrap()])
            .output()
            .unwrap();
        serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
    };
    let different = |report: &Value| -> Vec<String> {
        let cells = report["cells"].as_array().unwrap().iter().filter(|cell| cell["status"] != "matched");
        cells.map(|cell| cell["cell"].as_str().unwrap().rsplit('!').next().unwrap().to_owned()).collect()
    };
    let compared = |book: &str, addin: &Path| {
        let own = at.join(Path::new(book).file_name().unwrap());
        std::fs::copy(tests.join(book), &own).unwrap();
        run(addin, &["diff", own.to_str().unwrap()])
    };

    // C++. The name of a kept database has the workbook's name in it.
    let sql = compared("AutoSheets/TestSQL.xlsx", &build.join("kit-cpp/xlOil.xll"));
    assert_eq!((sql["matched"].as_u64(), different(&sql)), (Some(57), vec!["E22".into(), "E23".into()]));
    // A sheet that sorts random numbers.
    let utils = compared("AutoSheets/TestUtils.xlsx", &build.join("kit-cpp/xlOil.xll"));
    let others = utils["cells"].as_array().unwrap().iter()
        .filter(|cell| cell["status"] != "matched" && !cell["cell"].as_str().unwrap().starts_with("Sort!")).count();
    assert_eq!((utils["matched"].as_u64(), others), (Some(453), 1), "one is the name of a kept value");
    // testTranspose: the saved values are not the transpose of its argument, ours are.
    let own = compared("TestAddin/TestTestAddin.xlsx", &build.join("TestAddin.xll"));
    assert_eq!((own["matched"].as_u64(), different(&own)), (Some(22), ["B11", "C11", "C12"].map(String::from).to_vec()));

    // Python: the workbook brings the file beside it.
    let python = std::env::var("PYTHONEXECUTABLE").unwrap_or_else(|_| "python3".into());
    if !std::process::Command::new(&python).args(["-c", "import pandas, tzdata"]).status().is_ok_and(|status| status.success()) {
        eprintln!("PythonTest.xlsx is left out: {python} has no pandas or no tzdata");
        return;
    }
    std::fs::write(at.join("xlOil.ini"), "[Addin]\nPlugins=[\"xlOil_Python\"]\n[xlOil_Python]\nWorkbookModule=\"*.py\"\n").unwrap();
    let sheets = tests.join("AutoSheets");
    let code = std::fs::read_to_string(sheets.join("PythonTest.py")).unwrap();
    let code = code.replace("ctypes.windll.kernel32.GetCurrentThreadId(None)", "__import__('threading').get_native_id()");
    std::fs::write(at.join("PythonTest.py"), code).unwrap();
    std::fs::copy(sheets.join("TestModule.py"), at.join("TestModule.py")).unwrap();
    let xloil = build.join("kit/xlOil.xll");
    let python = compared("AutoSheets/PythonTest.xlsx", &xloil);
    let expected = [
        ("B3", "all the checks"), 
        ("D19", "a file's name"), ("G42", "a file's name"), ("D43", "a file's name"), ("C53", "a file's name"),
        ("D53", "a file's name"), ("J60", "a file's name"), ("K63", "a file's name"), ("C129", "a file's name"),
        ("D129", "a file's name"),
        ("D91", "an older version saved it: xlOil 0.22.1 in Excel gives what this one gives"),
        ("E100", "a thread"), ("F100", "a thread"), ("G100", "a thread"),
        ("B103", "a Windows path, tried below"), ("D103", "a Windows path"), ("B104", "a Windows path"),
        ("D104", "a Windows path"), ("D105", "a Windows path"), ("D106", "a Windows path"),
        ("C117", "a fault of an older xlOil"), ("D117", "a fault of an older xlOil"), ("C127", "a fault of an older xlOil"),
        ("D127", "a fault of an older xlOil"),
    ];
    let unexpected: Vec<_> = different(&python).into_iter().filter(|cell| expected.iter().all(|(own, _)| own != cell)).collect();
    assert_eq!(unexpected, Vec::<String>::new());
    assert_eq!(python["matched"].as_u64(), Some(159));
    // A cell loads another file, and the functions of that file calculate at once.
    let book = at.join("PythonTest.xlsx");
    let import = "=xloImport(pyWbPath()&\"/TestModule.py\",\"*\")";
    let report = run(&xloil, &[
        "set", book.to_str().unwrap(), "Test 1!D103", import, "Test 1!AZ1", "=AND(B94,B103,B104)", "Test 1!AZ2", "=D106",
    ]);
    assert_eq!((&report["cells"][1]["value"]["value"], &report["cells"][2]["value"]["value"]), (&json!(true), &json!(16.0)), "{report}");
    // The button that runs xlOil's own test of commands: ranges, formulas, calculation and Application.Run.
    let report = run(&xloil, &["run", book.to_str().unwrap(), "--macro", "pyPressRunTests", "Test 1!G1", "Test 1!H1"]);
    let told: Vec<_> = (0..2).map(|cell| report["cells"][cell]["value"]["value"].clone()).collect();
    assert_eq!(json!(told), json!(["OK", "Pythian"]), "{report}");
}

/// Native-only: xlOil writes a VBA module into a workbook whose Python file has functions, so that only this workbook has them. Its
/// VBA calls xlOil's library back.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD"]
fn xloils_functions_of_one_workbook() {
    let addin = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit/xlOil.xll");
    let at = PathBuf::from(temp("xloil-one-workbook"));
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("xlOil.ini"), "[Addin]\nPlugins=[\"xlOil_Python\"]\n[xlOil_Python]\nWorkbookModule=\"*.py\"\n").unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migration/xloil-linux/tests/one_workbook.py");
    let book = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    for name in ["own", "saved"] {
        std::fs::copy(&source, at.join(name).with_extension("py")).unwrap();
    }
    std::fs::copy(book, at.join("own.xlsx")).unwrap();
    let run = |book: &str, more: &[&str]| -> Value {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .env_remove("PYTHONPATH")
            .env("XLOIL_SETTINGS_DIR", &at)
            .args(["run", at.join(book).to_str().unwrap(), "--macro", "fillCells"])
            .args(["Z1", "Z2", "Z3", "Z4", "Z5", "Z6", "Z7", "Z8"])
            .args(["--json", "--macro-level", "unguarded", "--addin", addin.to_str().unwrap()])
            .args(more)
            .output()
            .unwrap();
        serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
    };
    let shown = |report: &Value| -> (Vec<Value>, String) {
        let cells = report["cells"].as_array().unwrap_or_else(|| panic!("{report}"));
        (cells.iter().map(|cell| cell["value"]["value"].clone()).collect(), cells[0]["formula"].as_str().unwrap().to_owned())
    };
    let expected = |module: &str| json!([13.0, 47.0, "Hello Zo\u{eb}", 15.0, "$AB$1:$AC$2", "7.0", "no good", module]);
    let saved = at.join("saved.xlsm");
    let access = ["--macro-code-access", "--out", saved.to_str().unwrap()];
    // A saved workbook brings the module of its last session, which xlOil writes again.
    for book in ["own.xlsx", "saved.xlsm"] {
        let report = run(book, if book == "own.xlsx" { &access } else { &access[..1] });
        assert_eq!(report["invocation"]["entry"], "xlOil__linked__.fillCells", "{report}");
        let (values, formula) = shown(&report);
        assert_eq!((json!(values), formula.as_str()), (expected("xlOil__linked__"), "addUp(AB1:AC2)"), "{book}");
    }
    // Without the person's leave to write macro code they are the add-in's own.
    let (values, formula) = shown(&run("own.xlsx", &[]));
    assert_eq!((json!(values), formula.as_str()), (expected("no access"), "_xll.addUp(AB1:AC2)"));
}

/// Native-only: an add-in with xlOil that uses Excel's classes through `thisApp().com()` as on Windows, built by `xloil-c++` with clang.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD, and clang++"]
fn xloils_com_has_excels_classes() {
    if std::process::Command::new("clang++").arg("--version").output().is_err() {
        eprintln!("not tested: no clang++");
        return;
    }
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit-cpp");
    let addin = temp("ComTest.xll");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migration/xloil-linux/tests/ComTest.cpp");
    let built = std::process::Command::new(kit.join("xloil-c++")).env("CXX", "clang++").arg(source).args(["-o", &addin]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let book = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    let book = book.to_str().unwrap();
    let run = |arguments: &[&str]| -> Value {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .args(arguments)
            .args(["--json", "--macro-level", "unguarded", "--addin", &addin])
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"));
        report["cells"].as_array().unwrap().iter().map(|cell| cell["value"]["value"].clone()).collect()
    };
    assert_eq!(run(&["run", book, "--macro", "comReport", "Z1", "Z2", "Z3"]), json!([3.0, "format 0.00", "$Z$1:$Z$2"]));
    let values = run(&["set", book, "Z1", "=comError()"]);
    assert!(values[0].as_str().unwrap().contains("800A03EC"), "{values}");
}
/// Native-only: `xloil.insert_cell_image`, which puts matplotlib's and PIL's pictures beside a cell, and a command that opens another
/// workbook through Excel's objects. A picture follows the calculation, and a second calculation leaves one of it.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD and PYTHONEXECUTABLE"]
fn xloils_pictures_in_cells_and_other_workbooks() {
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit");
    let at = PathBuf::from(temp("xloil-pictures"));
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(&at).unwrap();
    let addin = kit.join("PicturesTest.xll");
    std::fs::copy(kit.join("MyFunctions.xll"), &addin).unwrap();
    std::fs::write(kit.join("PicturesTest.py"), r#"
import base64, os
import xloil as xlo

DOT = base64.b64decode("R0lGODlhAQABAIAAAP8AAAAAACwAAAAAAQABAAACAkQBADs=")

def write(path):
    with open(path, "wb") as file:
        file.write(DOT)

@xlo.func(macro=True)
def DOT_HERE(size, origin):
    return xlo.insert_cell_image(write, size=size, origin=origin)

@xlo.func(macro=True)
def BESIDE(value):
    xlo.excel_callback(lambda: xlo.active_worksheet().__setitem__("H1", value))
    return value

@xlo.func(command=True)
def ReadOther():
    app = xlo.app().to_com()
    other = app.Workbooks.Open(os.path.join(os.path.dirname(app.ActiveWorkbook.FullName), "other.xlsx"))
    found = other.Worksheets(1).Shapes.Count
    other.Close(False)
    app.ActiveSheet.Range("H2").Value = found
"#).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    let book = at.join("book.xlsx");
    std::fs::copy(source, &book).unwrap();
    let run = |arguments: &[&str]| -> Value {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .env_remove("PYTHONPATH").env("XLOIL_SETTINGS_DIR", &at)
            .args(arguments)
            .args(["--json", "--macro-level", "unguarded", "--addin", addin.to_str().unwrap()])
            .output().unwrap();
        serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
    };
    let (book, other) = (book.to_str().unwrap(), at.join("other.xlsx"));
    let set = run(&["set", book, "G5", "=DOT_HERE(\"cell\",\"top\")", "G9", "=DOT_HERE(\"img\",\"bottom\")", "G1", "=BESIDE(4)",
        "G2", "=H1", "--out", other.to_str().unwrap()]);
    let values: Vec<_> = (0..4).map(|cell| set["cells"][cell]["value"]["value"].clone()).collect();
    assert_eq!(json!(values), json!(["XLOIMG_G5", "XLOIMG_G9", 4.0, 4.0]), "{set}");
    let read = run(&["run", book, "--macro", "ReadOther", "H2"]);
    let _ = (std::fs::remove_file(&addin), std::fs::remove_file(kit.join("PicturesTest.py")));
    assert_eq!(read["cells"][0]["value"]["value"], json!(2.0), "{read}");
}

/// Native-only: xlOil's folder for authors in C++, as they use it: the script compiles the first example.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD"]
fn xloils_folder_for_cpp_authors_compiles_an_add_in() {
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit-cpp");
    let at = PathBuf::from(temp("xloil-cpp"));
    std::fs::create_dir_all(&at).unwrap();
    let addin = at.join("FirstAddin.xll");
    let compiled = std::process::Command::new(kit.join("xloil-c++"))
        .arg(kit.join("FirstAddin.cpp")).arg("-o").arg(&addin).output().unwrap();
    assert!(compiled.status.success(), "{compiled:?}");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
        .args(["set", source.to_str().unwrap(), "Z1", "=greetFrom(\"Linux\")", "Z2", "=meanAbove({1,5,7},4)"])
        .args(["--json", "--macro-level", "unguarded", "--addin", addin.to_str().unwrap()])
        .output().unwrap();
    let report: Value = serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"));
    assert_eq!((&report["cells"][0]["value"]["value"], &report["cells"][1]["value"]["value"]), (&json!("Hello from C++, Linux!"), &json!(6.0)), "{report}");
}

/// Native-only: the first add-ins of docs/architecture/LINUX_ADDINS.md, which `migration/linux-addins.sh test` built.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the add-ins of the guide: LINUX_ADDINS_GUIDE"]
fn the_first_addins_of_the_linux_guide() {
    let at = PathBuf::from(std::env::var("LINUX_ADDINS_GUIDE").expect("LINUX_ADDINS_GUIDE"));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    let source = source.to_str().unwrap();
    let run = |addin: &str, arguments: &[&str]| -> Vec<Value> {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .env_remove("PYTHONPATH")
            .env_remove("PYTHONEXECUTABLE")
            .args(arguments)
            .args(["--json", "--macro-level", "unguarded", "--addin", at.join(addin).to_str().unwrap()])
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"));
        report["cells"].as_array().unwrap().iter().map(|cell| cell["value"]["value"].clone()).collect()
    };
    let c = "first.xll";
    let values = run(c, &["set", source, "Z1", "=HYPOTENUSE_SQUARED(3,4)", "Z2", "=COUNT_TEXT({\"a\",1,\"b\"})"]);
    assert_eq!(json!(values), json!([25.0, 2.0]));
    let made = temp("guide.xlsx");
    run(c, &["run", source, "--macro", "GREET_HERE", "--out", &made]);
    let (_, _, text) = dnacalc(&["text", &made]);
    assert!(text.contains("Hello from C"), "{text}");
    // Built where clang is.
    if at.join("objects.xll").exists() {
        let objects = "objects.xll";
        let told = "A1:B5 Coffee=4 Tea=2.5 Milk=1.25 (1004)";
        assert_eq!(json!(run(objects, &["run", source, "--macro", "FILL_REPORT", "D1", "B5"])), json!([told, 7.75]));
        let values = run(objects, &["set", source, "Z1", "=SUM(1,2)", "Z2", "=FORMULA_OF(\"Z1\")", "Z3", "=FORMULA_OF(\"zz:y\")"]);
        assert_eq!(json!(values), json!([3.0, "=SUM(1,2)", "Value"]));
    }
    let csharp = "csharp/bin/Release/net10.0/packed/FirstAddIn.xll";
    let values = run(csharp, &["set", source, "Z1", "=SUM(SHARES({1,3}))", "Z2", "=SLOW_TWICE(21)"]);
    assert_eq!(json!(values), json!([1.0, 42.0]));
    // A formula that catches the #N/A which stands there until the value comes is waited for too.
    assert_eq!(json!(run(csharp, &["set", source, "Z2", "=IFERROR(SLOW_TWICE(21),0)"])), json!([42.0]));
    assert_eq!(json!(run(csharp, &["run", source, "--macro", "WriteReport", "B4"])), json!([6.5]));
    let python = "python/Prices.xll";
    let sorted = "=TEXTJOIN(\",\",FALSE,SORTED_COLUMNS({3;1;2}))";
    let values = run(python, &["set", source, "Z1", "=WITH_TAX(100,0.5)", "Z2", sorted, "Z3", "=COUNT_TO_THREE()>0"]);
    assert_eq!(json!(values), json!([150.0, "1,2,3", true]));
    assert_eq!(json!(run(python, &["run", source, "--macro", "PriceList", "C2"])), json!([2.5 * 1.15]));
}

/// U0.30 (dc-udmtf): an author binds cells from the command line, with no window and no source to read, and
/// the check says of each binding that does not hold whether its anchor is absent or stands somewhere else.
#[test]
#[allow(non_snake_case)]
fn dc_udmtf__skin_bind_gives_a_workbook_its_anchors_and_validate_says_what_is_missing() {
    let book = temp("bind.xlsx");
    let bound = temp("bind-bound.xlsx");
    std::fs::write(&book, calc_host::blank_package()).unwrap();
    let (listed, code, text) = dnacalc(&["skin", "anchors", &book, "--json"]);
    assert_eq!((code, &listed["anchors"]), (0, &json!([])), "{text}");

    let (report, code, text) = dnacalc(&["skin", "bind", &book, "Sheet1!B3", "Sheet1!A1:B2", "--out", &bound, "--json"]);
    assert_eq!(code, 0, "{text}");
    let pair = |anchor: &str, address: &str| json!({ "bind": { "anchor": anchor, "address": address } });
    let (first, second) = ("00000000-0000-0000-0000-000000000001", "00000000-0000-0000-0000-000000000002");
    assert_eq!(report["bound"], json!([pair(first, "Sheet1!B3"), pair(second, "Sheet1!A1:B2")]));
    assert_eq!(report["saved"]["path"], bound.as_str());
    // The source file is as it was, and the anchors are in the one that was written.
    assert_eq!(std::fs::read(&book).unwrap(), calc_host::blank_package());
    let (listed, _, _) = dnacalc(&["skin", "anchors", &bound, "--json"]);
    assert_eq!(listed["anchors"], json!([
        { "anchor": first, "address": "Sheet1!B3" }, { "anchor": second, "address": "Sheet1!A1:B2" }
    ]));
    // An address that is bound keeps its anchor; a new one takes the next.
    let (again, code, text) = dnacalc(&["skin", "bind", &bound, "Sheet1!A1:B2", "Sheet1!C5", "--out", &bound, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(again["bound"], json!([pair(second, "Sheet1!A1:B2"), pair("00000000-0000-0000-0000-000000000003", "Sheet1!C5")]));
    assert_eq!(again["anchors"].as_array().unwrap().len(), 3);

    let page = |anchor: &str, address: &str| json!({
        "schema": "dna.page/1", "title": "T",
        "root": { "kind": "part", "id": "rate", "component": "input", "bind": { "value": { "anchor": anchor, "address": address } } }
    });
    let path = temp("bind-page.json");
    let check = |document: Value, workbook: &str| {
        std::fs::write(&path, document.to_string()).unwrap();
        dnacalc(&["skin", "validate", &path, "--workbook", workbook, "--json"])
    };
    let (report, code, text) = check(page(first, "Sheet1!B3"), &bound);
    assert_eq!((code, &report["bindings_checked"]), (0, &json!(1)), "{text}");
    let (report, code, _) = check(page(first, "Sheet1!B3"), &book);
    assert_eq!(code, 2);
    assert_eq!(report["faults"], json!([{ "path": "root.bind.value", "reason":
        "Sheet1!B3: the workbook has no anchor 00000000-0000-0000-0000-000000000001. `dnacalc skin bind <book> Sheet1!B3 --out <file>` binds the address and prints the pair to write" }]));
    let (report, code, _) = check(page(second, "Sheet1!B3"), &bound);
    assert_eq!(code, 2);
    assert_eq!(report["faults"], json!([{ "path": "root.bind.value", "reason":
        "Sheet1!B3: anchor 00000000-0000-0000-0000-000000000002 is in the workbook and is not this address (Source missing). `dnacalc skin anchors <book>` lists each anchor with its address" }]));

    // A view that fixes its grid to a sheet the workbook does not have is refused at that property.
    let view = |sheet: &str| json!({
        "schema": "dna.view/1", "id": "custom.ledger", "name": "Ledger",
        "stage": { "id": "main", "block": "grid", "props": { "sheet": sheet } }
    });
    assert_eq!(check(view("Sheet1"), &bound).1, 0);
    let (report, code, _) = check(view("Ledger"), &bound);
    assert_eq!(code, 2);
    assert_eq!(report["faults"], json!([{ "path": "stage.props.sheet", "reason": "The workbook has no sheet called Ledger: it has Sheet1" }]));

    for (args, said) in [
        (vec!["skin", "bind", book.as_str(), "Sheet1!B3"], "skin bind writes a workbook: name it with --out <file>"),
        (vec!["skin", "bind", book.as_str(), "--out", bound.as_str()], "skin bind needs at least one address"),
        (vec!["skin", "bind", book.as_str(), "Ledger!B3", "--out", bound.as_str()], "Ledger!B3: not a cell, a range or a name of this workbook"),
        (vec!["skin", "anchors", book.as_str(), "Sheet1!B3"], "skin anchors takes a workbook alone"),
    ] {
        let (_, code, text) = dnacalc(&args);
        assert_eq!(code, 2, "{text}");
        assert!(text.contains(said), "{text}");
    }

    // The guide's sample workbook holds the anchors its examples name, and its own calculation mode.
    let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/guide/skinning/examples");
    let loan = format!("{examples}/Loan.xlsx");
    for (file, bindings) in [("loan-planner.dnapage.json", 5), ("calm-review.dnaskin.json", 2), ("loan-desk.dnaview.json", 5)] {
        let (report, code, text) = dnacalc(&["skin", "validate", &format!("{examples}/{file}"), "--workbook", &loan, "--json"]);
        assert_eq!((code, &report["bindings_checked"]), (0, &json!(bindings)), "{file}: {text}");
    }
    let (payment, code, text) = dnacalc(&["get", &loan, "Loan!B4", "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(payment["cells"][0]["value"]["value"], json!(1073.643246024278), "{payment}");
}

/// dc-1vsn6.7 items 2 and 10. Native-only: runs the command line on files.
#[test]
fn dc_1vsn6_7_skin_validate_checks_an_arrangement_against_the_view_files_beside_it() {
    let view = temp("ledger.dnaview.json");
    std::fs::write(&view, serde_json::json!({
        "schema": "dna.view/1", "id": "custom.ledger", "name": "Ledger", "stage": { "id": "main", "block": "grid" },
    }).to_string()).unwrap();
    let path = temp("desk.arrangement.json");
    let arrangement = |views: Value| serde_json::json!({
        "schema": "dna.arrangement/1", "id": "desk", "name": "Desk", "views": views, "first": "classic",
        "switch": true, "configure": false,
    }).to_string();

    // A mistyped custom id passes the document's own check, and is found with the view file beside it.
    std::fs::write(&path, arrangement(serde_json::json!(["classic", "custom.leger"]))).unwrap();
    let (_, code, text) = dnacalc(&["skin", "validate", &path]);
    assert_eq!(code, 0, "{text}");
    let (result, code, text) = dnacalc(&["skin", "validate", &path, "--views", &view, "--json"]);
    assert_eq!(code, 2, "{text}");
    assert_eq!(result["faults"][0]["path"], "views[1]");
    assert!(text.contains("There is no view custom.leger") && text.contains("the files give custom.ledger"), "{text}");

    std::fs::write(&path, arrangement(serde_json::json!(["classic", "custom.ledger"]))).unwrap();
    let (result, code, text) = dnacalc(&["skin", "validate", &path, "--views", &view, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(result["views_checked"], 2);

    // The option is for arrangements and for view files, and says so.
    let (_, code, text) = dnacalc(&["skin", "validate", &view, "--views", &view]);
    assert_eq!(code, 2);
    assert!(text.contains("--views goes with an arrangement"), "{text}");
    let (_, code, text) = dnacalc(&["skin", "validate", &path, "--views", &path]);
    assert_eq!(code, 2);
    assert!(text.contains("--views takes view documents"), "{text}");
    let (_, code, text) = dnacalc(&["skin", "validate", &path, "--views"]);
    assert_eq!(code, 2);
    assert!(text.contains("--views needs at least one view file"), "{text}");

    // The plain report of a view no longer prints the whole view on one line; --json still has it.
    let (_, code, text) = dnacalc(&["skin", "validate", &view]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("document:") && text.contains("schema: dna.view/1"), "{text}");
    let (result, _, _) = dnacalc(&["skin", "validate", &view, "--json"]);
    assert_eq!(result["document"]["id"], "custom.ledger");
}

/// dc-1vsn6.7 item 9. Native-only: runs the command line on files.
#[test]
fn dc_1vsn6_7_skin_validate_checks_a_deployment_with_the_views_it_brings() {
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/guide/skinning/examples/loan-desk.dnadeployment.json");
    let (result, code, text) = dnacalc(&["skin", "validate", example, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(result["schema"], "dna.deployment/1");
    assert_eq!(result["bundled_views"], serde_json::json!(["custom.loan-desk"]));
    assert_eq!(result["locked"], true);

    // An arrangement that names a view the deployment does not bring is refused at that name.
    let mut document: Value = serde_json::from_str(&std::fs::read_to_string(example).unwrap()).unwrap();
    document["arrangement"]["views"][1] = "custom.loan-dask".into();
    document["arrangement"]["first"] = "classic".into();
    let path = temp("desk.dnadeployment.json");
    std::fs::write(&path, document.to_string()).unwrap();
    let (result, code, text) = dnacalc(&["skin", "validate", &path, "--json"]);
    assert_eq!(code, 2, "{text}");
    assert_eq!(result["faults"][0]["path"], "arrangement.views[1]");
    assert!(text.contains("bundled_views gives custom.loan-desk"), "{text}");

    // A fault inside a bundled view is named under bundled_views.
    document["arrangement"]["views"][1] = "custom.loan-desk".into();
    document["bundled_views"][0]["stage"]["block"] = "gauge".into();
    std::fs::write(&path, document.to_string()).unwrap();
    let (result, code, text) = dnacalc(&["skin", "validate", &path, "--json"]);
    assert_eq!(code, 2, "{text}");
    assert_eq!(result["faults"][0]["path"], "bundled_views[0].stage.block", "{text}");

    let (_, code, text) = dnacalc(&["skin", "validate", example, "--workbook", example]);
    assert_eq!(code, 2);
    assert!(text.contains("--workbook and --views do not go with it"), "{text}");

    let (schema, code, _) = dnacalc(&["skin", "schema", "dna.deployment/1", "--json"]);
    assert_eq!(code, 0);
    assert_eq!(schema["title"], "dna.deployment/1");
}

/// The printed pages as a file for each kind, with real text in the PDF.
#[test]
fn print_writes_a_pdf_or_a_picture_of_each_page() {
    let book = root().join("crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_string_lossy().into_owned();
    let pdf = temp("printed.pdf");
    let (report, code, text) = dnacalc(&["print", &book, "--out", &pdf, "--json"]);
    assert_eq!((code, count(&report, "pages")), (0, 3), "{text}");
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF-") && bytes.windows(9).any(|part| part == b"/FontFile"), "no font in the PDF");

    let png = temp("printed.png");
    let (report, code, text) = dnacalc(&["print", &book, "--out", &png, "--dpi", "48", "--json"]);
    assert_eq!(code, 0, "{text}");
    let files: Vec<_> = report["files"].as_array().unwrap().iter().map(|file| file.as_str().unwrap().to_owned()).collect();
    assert_eq!(files, [1, 2, 3].map(|page| temp(&format!("printed-{page}.png"))));
    for file in files {
        // The size stands in the first part of a PNG: Letter at 48 pixels in an inch.
        assert_eq!(std::fs::read(&file).unwrap()[16..24], [0, 0, 1, 152, 0, 0, 2, 16], "{file}");
    }
}

#[test]
fn print_says_what_it_needs() {
    let book = root().join("crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_string_lossy().into_owned();
    let out = temp("refused.pdf");
    for (args, said) in [
        (vec!["print", &book], "name it with --out"),
        (vec!["print", &book, "--out", "pages.docx"], "print writes .pdf or .png"),
        (vec!["print", &book, "--out", &out, "--dpi", "300"], "--dpi is for pictures"),
        (vec!["print", &book, "--out", &out, "--sheet", "Nowhere"], "there is no sheet Nowhere"),
    ] {
        let (_, code, text) = dnacalc(&args);
        assert!(code == 2 && text.contains(said), "{args:?}: {text}");
    }
    assert!(!Path::new(&out).exists());
}

/// A conditional format whose formula cannot be calculated may leave out a color or a word, so the print says so.
#[test]
fn print_says_which_conditional_format_it_could_not_calculate() {
    let book = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/undecided-format.xlsx");
    let (report, code, text) = dnacalc(&["print", book, "--out", &temp("undecided.pdf"), "--json"]);
    assert_eq!((code, &report["conditional_formats_not_calculated"]), (1, &serde_json::json!(["Requests!A1"])), "{text}");
}

/// A sheet longer than the print preview takes (dc-bh2hz).
#[test]
fn print_goes_past_the_limits_of_the_preview() {
    let book = root().join("crates/calc-host/tests/fixtures/dc_6yw/conditional-formats.xlsx").to_string_lossy().into_owned();
    let (long, out) = (temp("long.xlsx"), temp("long.pdf"));
    let (_, code, text) = dnacalc(&["set", &book, "A12000", "1", "--out", &long]);
    assert_eq!(code, 0, "{text}");
    let (report, code, text) = dnacalc(&["print", &long, "--out", &out, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert!(count(&report, "pages") > 500, "{text}");
}

/// Native-only: compiles a C API add-in for Linux and runs its command by the program's own route.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_native_add_ins_command_writes_the_workbook_and_its_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let include = root.join("crates/calc-xll-abi/include");
    let library = temp("page_xll.so");
    let built = std::process::Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=gnu11", "-shared", "-fPIC", "-fshort-wchar", "-pthread", "-I"])
        .arg(&include)
        .arg(root.join("apps/dna-calc-preview/tests/fixtures/page_xll.c"))
        .arg(include.join("xlcall.c"))
        .args(["-lm", "-ldl", "-o", &library])
        .status()
        .expect("a C compiler (cc) is required");
    assert!(built.success());
    let source = root.join("apps/dna-calc-preview/tests/fixtures/diff.xlsx");
    let book = temp("commanded.xlsx");
    let run = |command: &str, more: &[&str]| {
        let args = [&["run", source.to_str().unwrap(), "--macro", command, "--addin", &library, "--macro-level", "unguarded", "--json"], more].concat();
        dnacalc(&args)
    };
    let (report, code, text) = run("fillsquares", &["G3", "H1", "--out", &book]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["macro"], "FillSquares");
    assert_eq!((&report["cells"][0]["value"]["value"], &report["cells"][1]["value"]["value"]), (&9.0.into(), &98.0.into()), "{report}");
    let (report, _, text) = dnacalc(&["get", &book, "H1", "--addin", &library, "--macro-level", "unguarded", "--json"]);
    assert_eq!(report["cells"][0]["value"]["value"], 98.0, "{text}");
    let (_, code, text) = run("NoSuch", &[]);
    assert!(code == 2 && text.contains("no add-in of --addin registered a command of that name"), "{text}");
}

/// Native-only: Excel-DNA's own samples, from the build that migration/exceldna-linux/samples makes. An asynchronous
/// function, a clock and a command whose task writes later give their values to a command that then ends.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build with its samples: EXCELDNA_LINUX_BUILD"]
fn cli_waits_for_what_recompiled_excel_dna_samples_answer_later() {
    let samples = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("samples");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    let run = |command: &str, sample: &str, more: &[&str]| {
        let addin = samples.join(sample).join(format!("bin/packed/{sample}.xll"));
        let own = [command, source.to_str().unwrap(), "--addin", addin.to_str().unwrap(), "--macro-level", "unguarded", "--json"];
        let (report, code, text) = dnacalc(&[&own, more].concat());
        assert!(code <= 1, "{sample}: {text}");
        report
    };
    let report = run("set", "AsyncHelloWorld", &["Z1", "=SayHelloAsync(\"DNA\")", "Z2", "=Z1&\"!\""]);
    assert_eq!(report["cells"][1]["value"]["value"], "Hello DNA!", "{report}");
    let report = run("set", "AsyncHelloWorld", &["Z1", "=SayHelloAsync(\"DNA\")", "--wait", "0"]);
    assert_eq!(report["waiting"], 1, "{report}");
    let report = run("set", "RtdClock-Rx", &["Z1", "=LEN(dnaRtdClock_Rx())"]);
    assert_eq!(report["cells"][0]["value"]["value"], 8.0, "{report}");
    let report = run("run", "AsyncAwaitMacro", &["--macro", "DumpDataSlowly", "A1", "--wait", "7"]);
    assert!(report["cells"][0]["value"]["value"].as_str().is_some_and(|text| text.starts_with("> ")), "{report}");
    // Visual Basic with Microsoft.Office.Interop.Excel's Application.
    let report = run("run", "Registration.Sample.VisualBasic", &["--macro", "dnaDumpData", "A5"]);
    assert_eq!(report["cells"][0]["value"]["value"], "Hello from the Registration sample add-in", "{report}");
}

/// Native-only: an Excel-DNA add-in as Windows has it (migration/exceldna-linux/windows-addin), for .NET Framework and for .NET,
/// with Excel's interop types in it or beside it, and also not packed.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build: EXCELDNA_LINUX_BUILD"]
fn cli_runs_windows_excel_dna_addins_with_windows_compatibility() {
    let build = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dna-calc-preview/tests/fixtures/diff.xlsx");
    let run = |file: &str, more: &[&str]| {
        let addin = build.join("windows-addin").join(file);
        // In a process of its own: each has another add-in of the same name.
        let done = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .args(["run", source.to_str().unwrap(), "--macro", "WinReport", "B5", "D3", "D5", "D6", "--json", "--addin"])
            .arg(addin)
            .args(["--macro-level", "unguarded"])
            .args(more)
            .env("DNACALC_EXCEL_DNA", build.join("excel-dna"))
            .output()
            .unwrap();
        (String::from_utf8(done.stdout).unwrap(), String::from_utf8(done.stderr).unwrap())
    };
    for (types, framework, file) in [
        ("embed-true", "net472", "publish/WindowsAddIn-AddIn64-packed.xll"),
        ("embed-false", "net472", "publish/WindowsAddIn-AddIn-packed.xll"),
        ("embed-true", "net6.0-windows", "publish/WindowsAddIn-AddIn64-packed.xll"),
        ("embed-false", "net6.0-windows", "publish/WindowsAddIn-AddIn64-packed.xll"),
        ("embed-true", "net472", "WindowsAddIn-AddIn64.xll"),
    ] {
        let file = format!("{types}/bin/Release/{framework}/{file}");
        let (report, said) = run(&file, &["--windows-compatibility"]);
        let report: serde_json::Value = serde_json::from_str(&report).unwrap_or_else(|_| panic!("{file}: {report} {said}"));
        let values: Vec<_> = report["cells"].as_array().unwrap().iter().map(|cell| cell["value"]["value"].clone()).collect();
        assert_eq!((&values[0], &values[1]), (&50.0.into(), &3.0.into()), "{file}: {report} {said}");
        assert!(values[3].as_str().unwrap().starts_with("late "), "{file}: {report}");
        assert_eq!(said, "", "{file}");
    }
    let (report, said) = run("embed-true/bin/Release/net472/publish/WindowsAddIn-AddIn64-packed.xll", &[]);
    assert!(format!("{report}{said}").contains("Windows compatibility can try it as it is"), "{report}{said}");
}

/// A house style for tables, a range that people may change and the texts about a table are in the saved file
/// (dc-3zb90).
#[test]
fn a_macro_s_table_style_is_saved() {
    let folder = PathBuf::from(temp("macro-table-style"));
    std::fs::create_dir_all(&folder).unwrap();
    let book = dialog_workbook(
        "macro-table-style.xlsm",
        r#"Public Function MakeAndRead(ByVal folder As String) As String
 Dim made As Workbook, again As Workbook, style As TableStyle, list As ListObject
 Set made = Workbooks.Add(1)
 Set style = made.TableStyles.Add("House")
 style.ShowAsAvailablePivotTableStyle = True
 With style.TableStyleElements(xlHeaderRow)
  .Interior.Color = RGB(31, 78, 121)
  .Font.Color = vbWhite
  .Font.Bold = True
  .Borders(xlEdgeBottom).LineStyle = xlContinuous
 End With
 With style.TableStyleElements(xlRowStripe1)
  .Interior.ThemeColor = xlThemeColorAccent1
  .Interior.TintAndShade = 0.8
  .StripeSize = 2
 End With
 With made.Sheets(1)
  .Range("A1:B5").Value = 3
  .Range("A1:B1").Value = Array("Item", "Price")
  Set list = .ListObjects.Add(xlSrcRange, .Range("A1:B5"), , xlYes)
  list.TableStyle = "House"
  list.Comment = "Prices"
  list.AlternativeText = "Fruit & <more>"
  list.Summary = "Two" & vbLf & "lines"
  .Protection.AllowEditRanges.Add "Prices", .Range("B2:B5,D1"), "key"
  .Protect "sheet"
 End With
 made.DefaultTableStyle = "House"
 made.SaveAs folder & "house.xlsx", xlOpenXMLWorkbook
 made.Close False
 Set again = Workbooks.Open(folder & "house.xlsx")
 Set style = again.TableStyles("House")
 Set list = again.Sheets(1).ListObjects(1)
 MakeAndRead = style.ShowAsAvailablePivotTableStyle & " " & again.DefaultTableStyle & " " & list.TableStyle & " " & list.Comment _
  & " " & list.AlternativeText & " " & Replace(list.Summary, vbLf, "|") & " " & Hex(style.TableStyleElements(xlHeaderRow).Interior.Color) _
  & " " & style.TableStyleElements(xlHeaderRow).Font.Bold & " " & style.TableStyleElements(xlRowStripe1).StripeSize _
  & " " & style.TableStyleElements(xlTotalRow).HasFormat & " " & Hex(again.Sheets(1).Range("A1").DisplayFormat.Interior.Color)
 With again.Sheets(1).Protection.AllowEditRanges(1)
  MakeAndRead = MakeAndRead & " " & .Title & " " & .Range.Address & " " & .Range.AllowEdit
  .Unprotect "key"
  MakeAndRead = MakeAndRead & " " & .Range.AllowEdit
 End With
 again.Close False
End Function"#,
    );
    let (report, code, _) = dnacalc(&[
        "run", &book, "--macro", "MakeAndRead", "--arg", &format!("{}/", folder.display()), "--macro-level", "unguarded", "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(
        report["result"]["value"].as_str().unwrap_or_default(),
        "True House House Prices Fruit & <more> Two|lines 794E1F True 2 False 794E1F Prices $B$2:$B$5,$D$1 False True",
    );
}

/// The points of a freeform shape changed by a macro are in the saved file, whether the shape is new or was read from a file.
#[test]
fn a_macro_s_points_of_a_shape_are_saved() {
    let folder = PathBuf::from(temp("macro-shape-points"));
    std::fs::create_dir_all(&folder).unwrap();
    let book = dialog_workbook(
        "macro-shape-points.xlsm",
        r#"Public Function MakeAndRead(ByVal folder As String) As String
 Dim made As Workbook, again As Workbook
 Set made = Workbooks.Add(1)
 With made.Sheets(1).Shapes.BuildFreeform(msoEditingAuto, 20, 30)
  .AddNodes msoSegmentLine, msoEditingAuto, 100, 30
  .AddNodes msoSegmentLine, msoEditingAuto, 100, 80
  .AddNodes msoSegmentLine, msoEditingAuto, 20, 30
  .ConvertToShape
 End With
 With made.Sheets(1).Shapes.AddConnector(msoConnectorStraight, 10, 10, 50, 60)
  .ConnectorFormat.Type = msoConnectorElbow
 End With
 made.Sheets(1).Shapes.AddShape msoShapeRectangle, 200, 100, 40, 20
 made.SaveAs folder & "one.xlsx", xlOpenXMLWorkbook
 made.Close False
 Set again = Workbooks.Open(folder & "one.xlsx")
 again.Sheets(1).Shapes(1).Nodes.SetPosition 2, 150, 20
 again.Sheets(1).Shapes(2).ConnectorFormat.Type = msoConnectorCurve
 again.Sheets(1).Shapes(2).ConnectorFormat.EndConnect again.Sheets(1).Shapes(3), 2
 again.SaveAs folder & "two.xlsx", xlOpenXMLWorkbook
 again.Close False
 Set again = Workbooks.Open(folder & "two.xlsx")
 Dim i As Long, at As Variant
 For i = 1 To again.Sheets(1).Shapes(1).Nodes.Count
  at = again.Sheets(1).Shapes(1).Nodes(i).Points
  MakeAndRead = MakeAndRead & Round(at(1, 1)) & "," & Round(at(1, 2)) & " "
 Next i
 With again.Sheets(1).Shapes(2)
  MakeAndRead = MakeAndRead & .ConnectorFormat.Type & " " & .ConnectorFormat.EndConnectionSite & " " & .Left & " " & .Width
 End With
 again.Close False
End Function"#,
    );
    let (report, code, _) = dnacalc(&[
        "run", &book, "--macro", "MakeAndRead", "--arg", &format!("{}/", folder.display()), "--macro-level", "unguarded", "--json",
    ]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["value"].as_str().unwrap_or_default(), "20,30 150,20 100,80 3 2 10 190");
}

/// A command calculates in automatic mode, and the file it saves keeps the mode that the workbook names. A macro meets
/// that mode and can change it.
#[test]
fn a_saved_file_keeps_the_calculation_mode() {
    let book = dialog_workbook(
        "own-mode.xlsm",
        "Public Sub Prepare()\r\n\
         Application.Calculation = xlCalculationManual\r\n\
         Range(\"A1\").Value = 2\r\nRange(\"A2\").Formula = \"=A1*10\"\r\n\
         End Sub\r\n\
         Public Function Mode() As Long\r\nMode = Application.Calculation\r\nEnd Function\r\n",
    );
    let manual = temp("own-mode-manual.xlsm");
    let (_, code, text) = dnacalc(&["run", &book, "--macro", "Dialogs.Prepare", "--macro-level", "guarded", "--out", &manual]);
    assert_eq!(code, 0, "{text}");
    let mode = |path: &str| {
        let (report, code, text) = dnacalc(&["run", path, "--macro", "Dialogs.Mode", "--macro-level", "guarded", "--json"]);
        assert_eq!(code, 0, "{text}");
        report["result"]["value"].as_f64().unwrap()
    };
    assert_eq!(mode(&manual), -4135.0);
    let out = temp("own-mode-out.xlsm");
    for (command, twenty) in [
        (vec!["set", &manual, "A1", "3", "--out", &out], 30.0),
        (vec!["recalc", &manual, "--out", &out], 20.0),
    ] {
        let (_, code, text) = dnacalc(&command);
        assert_eq!(code, 0, "{text}");
        assert_eq!(mode(&out), -4135.0, "{command:?}");
        let (report, ..) = dnacalc(&["get", &out, "A2", "--json"]);
        assert_eq!(report["cells"][0]["cached"]["value"], twenty, "{report}");
    }
}

/// A formula that reads its workbook's file name has the new file's name in the new file.
#[test]
fn a_saved_file_holds_its_own_name() {
    let source = root().join("crates/calc-host/tests/fixtures/dc_6yw/conditional-formats.xlsx").to_string_lossy().into_owned();
    let (january, february) = (temp("Jan.xlsx"), temp("Feb.xlsx"));
    for (from, to) in [(&source, &january), (&january, &february)] {
        let (_, code, text) = dnacalc(&["set", from, "Z1", "=CELL(\"filename\",A1)", "--out", to]);
        assert_eq!(code, 0, "{text}");
        let (report, _, text) = dnacalc(&["get", to, "Z1", "--json"]);
        let cell = &report["cells"][0];
        let name = format!("[{}]", Path::new(to).file_name().unwrap().to_string_lossy());
        assert!(cell["cached"]["value"].as_str().unwrap().contains(&name), "{text}");
        assert_eq!(cell["cached"], cell["value"], "{text}");
    }
}

/// What a macro did before it failed is not written over an earlier result.
#[test]
fn a_failed_macro_leaves_the_file_at_the_new_name() {
    let book = dialog_workbook("stopped.xlsm", "Public Sub Half()\r\nRange(\"A1\").Value = 1\r\nErr.Raise 1004\r\nEnd Sub\r\n");
    let out = temp("stopped-out.xlsm");
    std::fs::write(&out, "an earlier report").unwrap();
    for how in ["--macro", "--open"] {
        let mut args = vec!["run", &book, how];
        args.extend(if how == "--macro" { vec!["Dialogs.Half"] } else { vec!["--click", "Dialogs.Half"] });
        args.extend(["--macro-level", "guarded", "--out", &out, "--json"]);
        let (report, code, text) = dnacalc(&args);
        assert_ne!(code, 0, "{text}");
        assert!(report["saved"].is_null() && report["not_saved"].as_str().unwrap().contains(&out), "{text}");
        assert_eq!(std::fs::read(&out).unwrap(), b"an earlier report");
    }
}

/// Pages are printed with the functions that the other commands calculate with, and a cell that cannot be printed is named.
#[test]
fn print_calculates_with_macros_and_addins() {
    let book = dialog_workbook(
        "printed-tax.xlsm",
        "Public Function Gross(net)\r\nGross = net * 1.15\r\nEnd Function\r\n\
         Public Sub Fill()\r\nRange(\"A1\").Formula = \"=Gross(100)\"\r\nRange(\"A2\").Formula = \"=Probe.DOUBLE(21)\"\r\nEnd Sub\r\n",
    );
    let addin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/office-addin/manifest.xml");
    let addin = addin.to_str().unwrap();
    let (ready, out) = (temp("printed-tax-ready.xlsm"), temp("printed-tax.pdf"));
    let (_, code, text) = dnacalc(&["run", &book, "--macro", "Dialogs.Fill", "--addin", addin, "--macro-level", "guarded", "--out", &ready]);
    assert_eq!(code, 0, "{text}");
    let (report, code, text) = dnacalc(&["print", &ready, "--out", &out, "--addin", addin, "--macro-level", "guarded", "--json"]);
    assert_eq!((code, count(&report, "pages")), (0, 1), "{text}");
    // Without macros the function is not calculated, and the refusal says where.
    let (_, code, text) = dnacalc(&["print", &ready, "--out", &out, "--macro-level", "off"]);
    assert!(code == 2 && text.contains("!A1"), "{text}");
}

/// The worksheet and a macro have the same day, whatever the time zone. One of the two is a day ahead of, or behind, UTC.
#[cfg(unix)]
#[test]
fn now_is_the_local_time_in_cells_and_macros() {
    let book = dialog_workbook(
        "local-time.xlsm",
        "Public Function Both() As Double\r\nRange(\"A1\").Formula = \"=NOW()\"\r\nBoth = Abs(CDbl(Now) - Range(\"A1\").Value2)\r\nEnd Function\r\n",
    );
    for zone in ["AHEAD-14", "BEHIND12"] {
        let run = std::process::Command::new(env!("CARGO_BIN_EXE_dnacalc"))
            .env("TZ", zone)
            .args(["run", &book, "--macro", "Dialogs.Both", "--macro-level", "guarded", "--json"])
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&run.stdout).unwrap();
        assert!(report["result"]["value"].as_f64().unwrap() < 0.01, "{zone}: {report}");
    }
}

/// A formula that `set` enters on a new cell of a linked workbook reads that workbook's file. Without the file it gives
/// #REF! and says what to do, never the 0 of an empty cell.
#[test]
fn set_reads_a_linked_workbook_that_is_not_open() {
    let folder = PathBuf::from(temp("linked"));
    std::fs::create_dir_all(&folder).unwrap();
    let [source, own, next] = ["prices.xlsx", "summary.xlsx", "next.xlsx"].map(|name| folder.join(name).to_string_lossy().into_owned());
    std::fs::write(&source, calc_host::blank_package()).unwrap();
    std::fs::write(&own, calc_host::blank_package()).unwrap();
    let (report, code, text) = dnacalc(&["set", &source, "A1", "7", "A3", "31", "--out", &source, "--json"]);
    assert_eq!(code, 0, "{report} {text}");
    let (report, code, text) = dnacalc(&["set", &own, "A1", "=[prices.xlsx]Sheet1!A1", "--out", &next, "--json"]);
    assert_eq!((code, &report["cells"][0]["value"]["value"]), (0, &serde_json::json!(7.0)), "{text}");
    let (report, _, text) = dnacalc(&["set", &next, "B1", "=[prices.xlsx]Sheet1!A3", "--json"]);
    assert_eq!(report["cells"][0]["value"]["value"], serde_json::json!(31.0), "{text}");
    assert_eq!(report["notice"], Value::Null);
    std::fs::remove_file(&source).unwrap();
    let (report, _, text) = dnacalc(&["set", &next, "B1", "=[prices.xlsx]Sheet1!A3", "--json"]);
    assert!(report["cells"][0]["value"]["value"] == "Ref", "{text}");
    assert!(report["notice"].as_str().is_some_and(|notice| notice.contains("Open prices.xlsx")), "{text}");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Binding gives the file anchors and changes nothing else: the results of a manual workbook stay as they were saved
/// (B1 of North is out of date in this one). A name of one worksheet is bound by its sheet and name.
#[test]
fn bind_leaves_the_results_and_takes_a_name_of_one_sheet() {
    let book = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/manual-rates.xlsx");
    let bound = temp("bound-rates.xlsx");
    let (report, code, text) = dnacalc(&["skin", "bind", book, "South!Rate", "South!A1", "--out", &bound, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["bound"].as_array().map(Vec::len), Some(2), "{report}");
    let (_, _, before) = dnacalc(&["text", book]);
    let (_, _, after) = dnacalc(&["text", &bound]);
    assert!(before.contains("North!B1 =A1*10\t10"), "{before}");
    assert_eq!(before, after);
    let (_, code, text) = dnacalc(&["skin", "bind", book, "Rate", "--out", &bound]);
    assert!(code == 2 && text.contains("sheet"), "{text}");
}

/// A board that an agent wrote as JSON: it is put in, changed under its name, and the cells stay as they were.
#[test]
fn view_set_puts_a_board_in_a_workbook_and_changes_it() {
    let (book, out, file) = (root().join("docs/guide/skinning/examples/Loan.xlsx").to_string_lossy().into_owned(), temp("boards.xlsx"), temp("board.json"));
    let write = |given: Value| std::fs::write(&file, given.to_string()).unwrap();
    let board = |by: &str| json!({ "list": "Sheet1", "boards": { "Sheet1": { "lanes": { "column": by } } } });
    write(json!({ "view": "board", "name": "Jobs", "body": board("Status") }));
    let (report, code, text) = dnacalc(&["view", "set", &book, &file, "--out", &out, "--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(report["views"][0]["name"], "Jobs", "{text}");
    write(json!({ "view": "board", "name": "Jobs", "body": board("Owner") }));
    let (_, code, text) = dnacalc(&["view", "set", &out, &file, "--out", &out]);
    assert_eq!(code, 0, "{text}");
    write(json!({ "view": "board", "name": "Others", "body": board("Status") }));
    let (_, code, text) = dnacalc(&["view", "set", &out, &file, "--out", &out]);
    assert_eq!(code, 0, "{text}");
    let (listed, code, text) = dnacalc(&["view", "list", &out, "--json"]);
    assert_eq!(code, 0, "{text}");
    let held: Vec<_> = listed["views"].as_array().unwrap().iter().filter(|view| view["view"] == "board")
        .map(|view| (view["name"].clone(), view["body"]["boards"]["Sheet1"]["lanes"]["column"].clone())).collect();
    assert_eq!(held, [(json!("Jobs"), json!("Owner")), (json!("Others"), json!("Status"))], "{text}");
    let cells = |book: &str| dnacalc(&["text", book]).2;
    assert_eq!(cells(&book), cells(&out));

    for (given, reason) in [
        (json!({ "view": "notebook", "body": {} }), "must be one of board, map, what-if"),
        (json!({ "view": "board", "title": "Jobs", "body": {} }), "unknown member \"title\""),
        (json!({ "view": "board" }), "\"body\" must be an object"),
    ] {
        write(given);
        let (_, code, text) = dnacalc(&["view", "set", &book, &file, "--out", &out]);
        assert_eq!(code, 2, "{text}");
        assert!(text.contains(reason), "{text}");
    }
    let (_, code, text) = dnacalc(&["view", "set", &book, &file]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("name it with --out"), "{text}");
}
