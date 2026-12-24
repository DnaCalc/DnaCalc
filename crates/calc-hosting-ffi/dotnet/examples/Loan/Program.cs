// A workbook as the model, a function of ours in it, its formula looked into, and Excel's own object model for the
// looks. The same as loan.c and loan.py.
using System;
using DnaCalc;
using Microsoft.Office.Interop.Excel;

using DnaCalcEngine engine = new();
engine.Define("RATE_FOR", (double score) => score >= 700 ? 0.0925 : 0.115);

DnaCalcWorkbook book = engine.NewWorkbook();
book["A1:B3"] = new object[,] { { "Amount", 250_000 }, { "Months", 240 }, { "Score", 712 } };
book["A4"] = "Payment";
book["B4"] = "=PMT(RATE_FOR(B3)/12, B2, -B1)";
Console.WriteLine($"payment at 712: {book["B4"]:F2}");
book["B3"] = 640;
Console.WriteLine($"payment at 640: {book["B4"]:F2}");

book["B5"] = "=B4*B2-B1";
foreach (DnaCalcFormulaStep step in book.Steps("B5")) Console.WriteLine($"  {step.Text} = {step.Value:F2}");

// The classes and names of Microsoft.Office.Interop.Excel, without COM and without Excel.
Application excel = book.Application();
excel.Range["A1:A4"].Font.Bold = true;
excel.Range["B1:B4"].NumberFormat = "#,##0.00";
Worksheet notes = (Worksheet)excel.ActiveWorkbook.Worksheets.Add();
notes.Name = "Notes";
notes.Range["A1:B2"].Value2 = new object[,] { { "Made by", "DNA Calc" }, { "Sheets", excel.ActiveWorkbook.Worksheets.Count } };
Console.WriteLine($"sheets: {excel.ActiveWorkbook.Worksheets.Count}, active: {((Worksheet)excel.ActiveSheet).Name}");
book.Save("loan-from-dotnet.xlsx");
