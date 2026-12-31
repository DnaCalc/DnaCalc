using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var trial in new[] {"missing","division","priced"})
{
    using var engine = new DnaCalcEngine();
    var b = engine.OpenWorkbook(trial + ".xlsx");
    Excel.Application app = b.Application();
    object price = b["A3"];
    app.Range["B3"].Value2 = price;
    app.Range["D2:D4"].Value2 = b["A2:A4"];
    b.Calculate(true);
    Console.WriteLine($"{trial} from {price} gave B3 {b["B3"]}, D3 {b["D3"]}. Bills {b["A5"]}, {b["B5"]}, {b["C5"]}, {b["D5"]}");
    b.Save("transfer-" + trial + ".xlsx");
}
