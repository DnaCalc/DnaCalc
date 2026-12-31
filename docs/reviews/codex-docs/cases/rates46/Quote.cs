using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string locale in new[] { "de-DE", "en-ZA", "fr-FR", "en-US" })
{
    using var engine = new DnaCalcEngine(locale: locale);
    string path = locale + ".xlsx";
    var book = engine.OpenWorkbook(path);
    Excel.Application app = book.Application();
    foreach (int row in new[] { 4, 7 })
    {
        app.Range[$"C{row}:E{row}"].ClearContents();
        string shown = app.Range["B"+row].Text;
        app.Range["C"+row].Value2 = shown;
        book.Enter("D"+row, shown);
        app.Range["E"+row].Value2 = app.Range["B"+row].Value2;
        book.Calculate(true);
        Console.WriteLine($"{locale} {shown}");
        for (int i=row; i<=row+2; i++)
            Console.WriteLine($"{book["B"+i]} {book["C"+i]} {book["D"+i]} {book["E"+i]}");
    }
    book.Save("dotnet-"+path);
}
