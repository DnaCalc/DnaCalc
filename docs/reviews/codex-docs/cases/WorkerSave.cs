using System;
using System.Threading;
using DnaCalc;

static string Attempt(Action action)
{
    try { action(); return "returned"; }
    catch (Exception error) { return error.Message; }
}

foreach (string close in new[] {"neither", "book", "engine"})
{
    string name = close + ".xlsx";
    using (var engine = new DnaCalcEngine())
    {
        var book = engine.NewWorkbook();
        book["A1"] = 100;
        book.Save(name);
        book["A1"] = 250;
        var worker = new Thread(() => {
            Console.WriteLine($"{close} worker save {Attempt(() => book.Save(name))}");
            if (close == "book") Console.WriteLine($"worker Close {Attempt(book.Close)}");
            if (close == "engine") Console.WriteLine($"worker Dispose {Attempt(engine.Dispose)}");
        });
        worker.Start();
        worker.Join();
        Console.WriteLine($"owner save {Attempt(() => book.Save(name))}");
    }
    using var check = new DnaCalcEngine();
    Console.WriteLine($"on disk {check.OpenWorkbook(name)["A1"]}");
}
