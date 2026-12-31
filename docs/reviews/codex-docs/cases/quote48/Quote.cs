using System;
using DnaCalc;

foreach (string trial in new[] { "number", "formula", "range", "input" })
{
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("loan.xlsx");
    string target = trial == "input" ? "B1" : "B4";
    var cell = book.Application().Range[target];
    Console.WriteLine($"{trial} {target} {cell.Locked}");
    try
    {
        if (trial == "range") cell.Formula = "=250000+25000";
        else if (trial == "number") book[target] = 275000;
        else book[target] = "=250000+25000";
    }
    catch (Exception why) when (why is DnaCalcException or System.Runtime.InteropServices.COMException)
    {
        Console.WriteLine(why.Message);
    }
    book.Calculate(true);
    Console.WriteLine($"{book["B1"]} {book.Formula("B4")} {book["B4"]} {book["B5"]}");
    book.Save("cs-" + trial + ".xlsx");
}
