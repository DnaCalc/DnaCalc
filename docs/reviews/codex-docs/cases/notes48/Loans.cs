using System;
using System.Runtime.InteropServices;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

string mode = args.Length == 0 ? "range" : args[0];
foreach (int amount in new[] { 250000, 275000, 300000 })
{
    using var engine = new DnaCalcEngine();
    var book = engine.NewWorkbook();
    book["A1:B3"] = new object[,] { { "Amount", amount }, { "Months", 240 }, { "Rate", 0.0925 } };
    book["A4"] = "Payment";
    book["B4"] = "=PMT(B3/12, B2, -B1)";
    Excel.Application app = book.Application();
    if (amount != 275000)
    {
        Excel.Worksheet notes = (Excel.Worksheet)app.ActiveWorkbook.Worksheets.Add();
        notes.Name = "Notes";
        book["Notes!A1"] = "Reviewed";
    }
    string note = "No note";
    Console.WriteLine($"Reading {amount}");
    try
    {
        if (mode == "book") note = (string)book["Notes!A1"];
        else note = (string)app.Range["Notes!A1"].Text;
    }
    catch (DnaCalcException why)
    {
        Console.WriteLine($"{why.GetType().Name} {why.Message}");
    }
    catch (COMException why) when (mode == "both")
    {
        Console.WriteLine($"{why.GetType().Name} {why.ErrorCode:X8} {why.Message}");
    }
    Console.WriteLine($"{note} {book["Sheet1!B4"]:F2}");
    book.Save($"{mode}-{amount}.xlsx");
}
