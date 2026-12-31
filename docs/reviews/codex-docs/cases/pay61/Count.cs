using DnaCalc;

using DnaCalcFormulas excel = new();
foreach (var approved in new[] { false, true })
foreach (var count in new[] { "IF(D1,D2,)", "IF(D1,D2,0)" })
{
    var total = excel.Formula($"=IFERROR(SUM(TAKE(B2:B4,{count},1)),0)");
    total["B2:B4"] = new double[] { 75, 250, 330 };
    total["D1"] = approved;
    total["D2"] = 2;
    Console.WriteLine($"{total.Text} is {total.Value}");
    foreach (DnaCalcFormulaStep step in total.Steps)
        Console.WriteLine($"{step.Text} = {(step.Value is DnaCalcMissing ? "not needed" : step.Value)}");
    Console.WriteLine($"F9 on {count} gives {total.Part(count)}");
}
