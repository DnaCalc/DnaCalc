using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
foreach (var locale in new[]{"en-US","de-DE","en-ZA","fi-FI","fr-FR"}) {
    foreach (var name in new[]{"rule","direct"}) {
        using var engine = new DnaCalcEngine(locale: locale);
        var book = engine.OpenWorkbook(name+".xlsx");
        book.Calculate(true);
        Excel.Application app = book.Application();
        app.Range["A1:E3"].ColumnWidth = 16;
        book["D1:E1"] = new object[,] {{"Using local","Using standard"}};
        foreach (var row in new[]{"2","3"}) {
            Excel.Range price = app.Range["C"+row];
            var display = price.DisplayFormat;
            Excel.Range local = app.Range["D"+row];
            Excel.Range standard = app.Range["E"+row];
            local.Value2 = standard.Value2 = price.Value2;
            local.NumberFormatLocal = display.NumberFormatLocal;
            standard.NumberFormat = display.NumberFormat;
            Console.WriteLine($"{locale} {name} {row} {display.NumberFormatLocal} {display.NumberFormat} {local.Text} {standard.Text}");
        }
        book.Save($"cs-{name}-{locale}.xlsx");
    }
}
