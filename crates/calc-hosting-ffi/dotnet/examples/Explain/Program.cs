// One formula, looked into: its value, its steps, what is wrong with it, and help while it is typed. The same as
// explain.c and explain.py.
using System;
using DnaCalc;

using DnaCalcFormulas excel = new();

DnaCalcFormula tax = excel.Formula("=IF(B1>Limit, (B1-Limit)*Rate, 0)");
tax["B1"] = 520_000.0;
tax["Rates!A1:B2"] = new object[,] { { "Limit", 370_500.0 }, { "Rate", 0.31 } };
tax.Name("Limit", "=Rates!$B$1");
tax.Name("Rate", "=Rates!$B$2");

Console.WriteLine($"{tax.Text} is {tax.Value}, shown as {tax.Shown("#,##0.00")}");
foreach (DnaCalcFormulaStep step in tax.Steps)
    Console.WriteLine($"{new string(' ', 2 * step.Depth + 2)}{step.Text} = {(step.Value is DnaCalcMissing ? "not needed" : step.Value)}");
Console.WriteLine($"F9 on B1-Limit: {tax.Part("B1-Limit")}");
Console.WriteLine($"it read: {string.Join(", ", tax.Reads)}");

tax.Text = "=SUM(B1, , (2)";
foreach (DnaCalcFormulaProblem problem in tax.Problems) Console.WriteLine($"at {problem.Start}: {problem.Message}");

foreach (DnaCalcCompletion one in excel.Complete("=XLO", 4)) Console.WriteLine($"{one.Label}: {one.Description}");
DnaCalcCallInfo call = excel.CallAt("=XLOOKUP(A1, B1:B9, ", 20)!;
Console.WriteLine($"{call.Signature}, argument {call.Argument + 1}");
