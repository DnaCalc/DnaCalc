using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var layout in new[] { "linked", "local" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(layout + ".xlsx");
    Excel.Application app = book.Application();
    ((Excel.Worksheet)app.ActiveWorkbook.Worksheets["Rates"]).Activate();
    book.Calculate(true);
    Console.WriteLine($"{layout} {((Excel.Worksheet)app.ActiveSheet).Name} {book["Rates!C2"]} {book["Rates!D2"]} {book["Rates!D4"]}");
    book["Rates!B2"] = 250;
    book.Calculate(true);
    Console.WriteLine($"{book["Rates!C2"]} {book["Rates!D2"]} {book["Rates!D4"]}");
    Console.WriteLine($"Direct {app.Range["B2"].DirectDependents.Address}");
    Console.WriteLine($"All {app.Range["B2"].Dependents.Address}");
    Console.WriteLine($"Total uses {app.Range["D4"].Precedents.Address}");
    book.Save(layout + "-cs.xlsx");
}
