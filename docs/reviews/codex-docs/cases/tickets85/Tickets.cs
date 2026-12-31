using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string name in new[] {"rule", "direct", "text"}) {
    foreach (string tag in new[] {"ticket", "depot", "all"}) {
        using var engine = new DnaCalcEngine();
        var book = engine.OpenWorkbook(name + ".xlsx");
        book.Calculate(true);
        var data = book.Application().Range["A1:D5"];
        int[] columns = tag == "ticket" ? [1] : tag == "depot" ? [1, 2] : [1, 2, 3, 4];
        data.RemoveDuplicates(columns, Excel.XlYesNoGuess.xlYes);
        book.Calculate(true);
        Console.WriteLine($"{name} {tag} {book["D7"]}");
        book.Save($"cs-{name}-{tag}.xlsx");
    }
}
