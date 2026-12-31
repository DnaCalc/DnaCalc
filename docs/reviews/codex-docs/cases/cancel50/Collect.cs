using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string name in new[]{"visible","flag"}) {
    foreach (string step in new[]{"application","book","full","application-full"}) {
        using var engine = new DnaCalcEngine();
        var book = engine.OpenWorkbook(name+".xlsx");
        book.Calculate(true);
        Excel.Application app = book.Application();
        if (name == "flag") book["B6"] = false;
        if ((double)book["C4"] != 225) throw new Exception("Wrong opening bill");
        if (name == "flag") book["B6"] = true;
        else app.Range["B3"].Font.Strikethrough = true;
        if (step == "application") app.Calculate();
        else if (step == "application-full") app.CalculateFull();
        else book.Calculate(step == "full");
        var amount = book["C4"];
        Console.WriteLine($"{name} {step} {amount}");
        book["A7:B7"] = new object[,] {{"To collect",amount}};
        book.Save($"cs-{name}-{step}.xlsx");
    }
}
