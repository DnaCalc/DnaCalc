using System;
using DnaCalc;

foreach (string file in new[] {"number.xlsx", "text.xlsx", "short.xlsx"}) {
    foreach (string pass in new[] {"first", "again"}) {
        using var engine = new DnaCalcEngine();
        engine.Define("LABEL_FOR", (string code) => "Box-" + code);
        string name = pass == "first" ? file : "cs-" + file;
        var book = engine.OpenWorkbook(name);
        book.Calculate(true);
        Console.WriteLine($"{name} {book["A2"]} {book["B2"]} {book["A3"]} {book["B3"]} {book["B5"]} {book["C5"]}");
        if (pass == "first") book.Save("cs-" + file);
    }
}
