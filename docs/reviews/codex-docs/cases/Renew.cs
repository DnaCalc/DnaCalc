using System;
using DnaCalc;

foreach (var source in new[] { "standard.xlsx", "epoch.xlsx" })
{
    using var engine = new DnaCalcEngine();
    engine.Define("RENEWAL", (DateTime end) => end < new DateTime(2026, 1, 1) ? "Renew" : "Current");
    engine.Define("END_DATE", (DateTime end) => end.ToString("yyyy-MM-dd"));
    var book = engine.OpenWorkbook(source);
    book["A2"] = "=DATE(2026,12,24)";
    book["B2"] = "=TEXT(A2,\"yyyy-mm-dd\")";
    book["C2"] = "=IF(A2<DATE(2026,1,1),\"Renew\",\"Current\")";
    book["D2"] = "=END_DATE(A2)";
    book["E2"] = "=RENEWAL(A2)";
    Console.WriteLine($"{source} {book["A2"]} {book["B2"]} {book["C2"]} {book["D2"]} {book["E2"]}");
    book.Save("cs-" + source);
}
