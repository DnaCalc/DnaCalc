using DnaCalc;

foreach (var locale in new[] {"de-DE", "en-GB", "nl-NL", "fr-FR", "en-US", "en-ZA", "es-ES", "it-IT"})
{
    using var engine = new DnaCalcEngine(locale: locale);
    var book = engine.OpenWorkbook(locale + ".xlsx");
    book.Calculate(true);
    for (int r = 2; r <= 5; r++)
    {
        string label = (string)book[$"C{r}"];
        var forward = engine.Call("COUNTIFS", book["C2:C5"], book[$"B{r}"]);
        var reverse = engine.Call("COUNTIFS", book["B2:B5"], label);
        Console.WriteLine($"{locale} {label} {engine.VALUE(label)} {forward} {reverse} {book[$"D{r}"]} {book[$"E{r}"]} {book[$"F{r}"]}");
    }
    book.Save("cs-" + locale + ".xlsx");
}
