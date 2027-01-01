// What the .NET wrapper promises beyond the guide's examples: see tests/cases.py, whose names it shares. `cargo xtask libraries`
// runs it with the packages.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

Dictionary<string, Action<DnaCalcEngine>> cases = new()
{
    ["activated_workbook_and_sheet_last"] = engine =>
    {
        DnaCalcWorkbook first = engine.NewWorkbook(), second = engine.NewWorkbook();
        Excel.Application excel = first.Application();
        first["A1"] = "first"; second["A1"] = "second";
        ((Excel.Workbook)excel.Workbooks[2]).Activate();
        Same("second", excel.Range["A1"].Value);
        Same("first", first.Application().Range["A1"].Value);
        // The Application of another engine is another one.
        using DnaCalcEngine other = new();
        DnaCalcWorkbook elsewhere = other.NewWorkbook();
        elsewhere["A1"] = "elsewhere";
        Excel.Application strange = elsewhere.Application();
        Same("first", excel.Range["A1"].Value);
        Same("elsewhere", strange.Range["A1"].Value);
        Refused(() => excel.Union(strange.Range["A1"], strange.Range["A2"]), "released");
    },
    ["an_object_goes_to_every_workbook_of_its_engine"] = engine =>
    {
        DnaCalcWorkbook first = engine.NewWorkbook(), second = engine.NewWorkbook();
        first["A1"] = 5.0;
        Excel.Application excel = first.Application();
        excel.Range["A1"].Copy(second.Application().Range["B2"]);
        Same(5.0, second["B2"]);
        first.Close();
        Same(1, excel.Workbooks.Count);
        Refused(() => _ = first["A1"], "the workbook is closed");
    },
    ["a_refused_close_leaves_the_workbook_open"] = engine =>
    {
        DnaCalcWorkbook book = engine.NewWorkbook();
        int said = 0;
        engine.Define("CLOSING", () => { Refused(book.Close, "calculating"); Refused(engine.Dispose, "calculating"); said++; return 1.0; });
        book["A1"] = "=CLOSING()";
        Same(1.0, book["A1"]);
        Same(1, said);
        Exception? failed = null;
        Thread thread = new(() => { try { Refused(book.Close, "thread"); Refused(engine.Dispose, "thread"); } catch (Exception why) { failed = why; } });
        thread.Start(); thread.Join();
        if (failed != null) throw failed;
        Same(1.0, book["A1"]);
    },
    ["rows_must_have_the_shape_of_the_cells"] = engine =>
    {
        DnaCalcWorkbook book = engine.NewWorkbook();
        DnaCalcFormula formula = engine.Formula("=SUM(A1:B3)");
        Refused(() => book["A1:B3"] = new double[2, 3], "3 rows of 2 cells");
        Refused(() => formula["A1:B3"] = new double[2, 3], "3 rows of 2 cells");
        book["A1:B3"] = new double[3, 2];
        book["A1:A3"] = new[] { 1, 2, 3 };
        book["A3:B3"] = new object?[] { "x", null };
        Same("x", book["A3"]);
    },
    ["parameters_are_read_as_excel_reads_them"] = _ =>
    {
        using DnaCalcEngine engine = new("de-DE");
        object? seen = null;
        engine.Define("AMOUNT", (double x) => { seen = x; return 1.0; });
        engine.Define("FLAG", (bool x) => { seen = x; return 1.0; });
        engine.Define("DUE", (DateTime x) => { seen = x; return 1.0; });
        engine.Define("LABEL", (string x) => { seen = x; return 1.0; });
        engine.Define("MAYBE", (double? x) => { seen = x; return 1.0; });
        engine.Define("WHOLE", (int x) => { seen = x; return 1.0; });
        engine.Define("LONG", (long x) => { seen = x; return 1.0; });
        engine.Define("LINE", (double[] x) => { seen = x.Sum(); return 1.0; });
        DnaCalcWorkbook book = engine.NewWorkbook();
        book["A1:A5"] = new object?[] { "1.200,50", "FALSE", "31.12.2026", 0.5, null };
        foreach (var (formula, expected) in new (string, object?)[] {
            ("=AMOUNT(A1)", 1200.5), ("=AMOUNT(A5)", 0.0), ("=FLAG(A2)", false), ("=DUE(A3)", new DateTime(2026, 12, 31)), ("=LABEL(A4)", "0,5"),
            ("=LABEL(A5)", ""), ("=LABEL(TRUE)", "TRUE"), ("=MAYBE(A5)", null), ("=MAYBE()", null), ("=MAYBE(A1)", 1200.5), ("=WHOLE(2.5)", 2),
            ("=LONG(9007199254740992)", 9007199254740990), ("=LINE(A4:A5)", 0.5), ("=LINE({1,2,3})", 6.0) })
        {
            book["C1"] = formula;
            Same(1.0, book["C1"], formula);
            Same(expected, seen, formula);
        }
        foreach (string formula in new[] { "=AMOUNT(\"no\")", "=AMOUNT(1/0)", "=AMOUNT({1,2})", "=WHOLE(3000000000)", "=LONG(1E+30)" })
        {
            book["C1"] = formula;
            Same(DnaCalcError.ExcelErrorValue, book["C1"], formula);
        }
    },
    ["values_that_a_cell_cannot_hold_are_refused"] = engine =>
    {
        DnaCalcWorkbook book = engine.NewWorkbook();
        try { book["A1"] = 9007199254740993; throw new Exception("not refused"); } catch (ArgumentException why) { Same(true, why.Message.Contains("digits")); }
        book["A1"] = 1L << 60;
        Same((double)(1L << 60), book["A1"]);
    },
    ["an_array_of_the_object_model_keeps_its_empty_cells_errors_and_dates"] = engine =>
    {
        DnaCalcWorkbook book = engine.NewWorkbook();
        Excel.Application excel = book.Application();
        book["A1:D1"] = new object?[] { 120.0, null, DnaCalcError.ExcelErrorNA, new DateTime(2026, 12, 31) };
        excel.Range["A2:D2"].Value2 = excel.Range["A1:D1"].Value2;
        excel.Range["D1"].NumberFormat = "yyyy-mm-dd";
        excel.Range["A3:D3"].Value = excel.Range["A1:D1"].Value;
        foreach (int row in new[] { 2, 3 })
        {
            object[,] cells = (object[,])book[$"A{row}:D{row}"];
            Same("120 DnaCalcEmpty 46387", $"{cells[0, 0]} {cells[0, 1].GetType().Name} {cells[0, 3]}", $"row {row}");
        }
        Same(120.0, excel.WorksheetFunction.Average(excel.Range["A2:B2"].Value2));
        excel.Range["A2"].Value2 = null;
        Same(DnaCalcEmpty.Value, book["A2"]);
        excel.Range["A5:C5"].Value2 = new object[] { 1.0, 2.0, 3.0 };
        Same(3.0, book["C5"]);
    },
};

foreach (var (name, run) in cases)
{
    using DnaCalcEngine engine = new();
    try { run(engine); }
    catch (Exception why) { Console.WriteLine($"FAILED {name}: {why}"); Environment.ExitCode = 1; }
}
if (Environment.ExitCode == 0) Console.WriteLine("ok");

static void Same(object? expected, object? found, string what = "")
{
    if (!Equals(expected, found)) throw new Exception($"{what} expected {expected ?? "null"}, found {found ?? "null"}");
}

static void Refused(Action work, string words)
{
    try { work(); }
    catch (Exception why) when (why is DnaCalcException or System.Runtime.InteropServices.COMException)
    {
        if (why.Message.Contains(words)) return;
        throw;
    }
    throw new Exception($"not refused: {words}");
}
