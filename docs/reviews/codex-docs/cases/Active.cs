using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var (file, addr) in new[] { ("play.xlsx", "B2"), ("selected.xlsx", "B3") }) {
    foreach (var explicitCell in new[] { false, true }) {
        string output = (explicitCell ? "control-" : "active-") + file;
        using (DnaCalcEngine engine = new()) {
            DnaCalcWorkbook book = engine.OpenWorkbook(file);
            Excel.Application app = book.Application();
            if (explicitCell) app.Range[addr].Select();
            Console.WriteLine($"{file} active {app.ActiveCell.Address}");
            app.ActiveCell.Value2 = "Hello from C";
            book.Save(output);
        }
        using (DnaCalcEngine engine = new()) {
            DnaCalcWorkbook book = engine.OpenWorkbook(output);
            Console.WriteLine($"{output} {book["A1"]} {book[addr]}");
        }
    }
}
