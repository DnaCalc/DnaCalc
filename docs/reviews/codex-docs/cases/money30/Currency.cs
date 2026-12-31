using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string region in new[] { "en-GB", "ja-JP", "en-ZA", "en-US" }) {
    foreach (string mode in new[] { "untouched", "payment", "copies", "local" }) {
        string file = $"cs-{region}-{mode}.xlsx";
        Console.WriteLine(file);
        using (var engine = new DnaCalcEngine(locale: region)) {
            var book = engine.OpenWorkbook("base.xlsx");
            book.Calculate(true);
            Excel.Application app = book.Application();
            for (int row = 4; row <= 6; row++) {
                Excel.Range cell = app.Range["B" + row];
                Console.Write($"{row} {cell.Text} {cell.NumberFormat} -> ");
                if ((mode == "payment" && row == 4) || (mode == "copies" && row > 4))
                    cell.NumberFormat = cell.NumberFormat;
                if (mode == "local") cell.NumberFormatLocal = cell.NumberFormatLocal;
                Console.WriteLine($"{cell.Text} {cell.NumberFormat}");
            }
            book.Save(file);
        }
        using var verify = new DnaCalcEngine(locale: region);
        var saved = verify.OpenWorkbook(file);
        saved.Calculate(true);
        for (int row = 4; row <= 6; row++)
            Console.WriteLine(saved.Application().Range["B" + row].Text);
    }
}
