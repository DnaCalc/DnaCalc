using DnaCalc;

foreach (var locale in new[] {"de-DE", "en-GB"})
{
    using var engine = new DnaCalcEngine(locale: locale);
    var book = engine.OpenWorkbook(locale + ".xlsx");
    book.Calculate(true);
    for (int r = 2; r <= 13; r++)
    {
        string label = (string)book[$"C{r}"];
        var sum = engine.Call("SUMIF", book["A2:A13"], "<=" + label, book["B2:B13"]);
        Console.WriteLine($"{locale} {label} {engine.DATEVALUE(label)} {book[$"D{r}"]} {book[$"E{r}"]} {book[$"F{r}"]} {book[$"G{r}"]} {sum}");
    }
    book.Save("cs-" + locale + ".xlsx");
}
