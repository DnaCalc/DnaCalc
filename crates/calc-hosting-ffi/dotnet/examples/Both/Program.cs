// One open workbook, seen both ways: Excel-DNA's values through DnaCalc, and COM's values and classes through
// Microsoft.Office.Interop.Excel's names. In an Excel-DNA add-in a function has the first and ExcelDnaUtil.Application
// gives the second.
using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

using DnaCalcEngine engine = new();
engine.Define("DOUBLE_OR_NA", (object x) => x is double number ? 2 * number : (object)DnaCalcError.ExcelErrorNA);
engine.Define("ADD_DAYS", (DateTime start, int days) => start.AddDays(days));

DnaCalcWorkbook book = engine.NewWorkbook();
Excel.Application excel = book.Application();
book["A1"] = 21.0;
book["A2"] = "=1/0";
book["A4"] = "=DOUBLE_OR_NA(A1)";
book["A5"] = "=DOUBLE_OR_NA(\"x\")";
book["A6"] = "=ADD_DAYS(DATE(2026,12,24), 7)";
excel.Range["A6"].NumberFormat = "d mmm yyyy";
excel.Range["A7"].Value = 12.5m;

foreach (string cell in new[] { "A1", "A2", "A3", "A4", "A5", "A6", "A7" })
    Console.WriteLine($"{cell}  Excel-DNA: {Show(book[cell]),-40} COM: {Show(excel.Range[cell].Value)}");

object[,] values = (object[,])book["A1:A2"];
Array range = (Array)excel.Range["A1:A2"].Value;
Console.WriteLine($"arrays start at {values.GetLowerBound(0)} and {range.GetLowerBound(0)}");

static string Show(object value) => value == null ? "null" : $"{value.GetType().Name} {value}";
