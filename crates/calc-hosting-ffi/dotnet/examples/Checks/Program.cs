// Measurements and hard cases of the .NET wrapper.
using System;
using System.Diagnostics;
using System.Threading;
using DnaCalc;

using DnaCalcEngine engine = new(seed: 7, now: new DateTime(2026, 12, 24, 9, 30, 0));
static double Time(int times, Action what)
{
    what();
    long start = Stopwatch.GetTimestamp();
    for (int i = 0; i < times; i++) what();
    return Stopwatch.GetElapsedTime(start).TotalMicroseconds / times;
}
Console.WriteLine($"NOW: {DateTime.FromOADate((double)engine.NOW()!)}, a fixed RAND: {engine.RAND()}");
foreach (double x in new[] { double.Epsilon, double.MaxValue, 0.1 + 0.2, 1e-300 })
    Console.WriteLine($"{x:R} through ABS: {BitConverter.DoubleToInt64Bits((double)engine.ABS(x)!) == BitConverter.DoubleToInt64Bits(x)}");
Console.WriteLine($"SUM(\"3\", TRUE): {engine.SUM("3", true)}, of cells: {engine.SUM(new DnaCalcCells(new object[] { "3", true, 2 }))}");
try { engine.Call("NOSUCH"); } catch (DnaCalcException why) { Console.WriteLine(why.Message); }
Exception? other = null;
Thread thread = new(() => { try { engine.PMT(0.1, 1, 1); } catch (Exception why) { other = why; } });
thread.Start(); thread.Join();
Console.WriteLine($"from another thread: {other?.GetType().Name}");

Console.WriteLine($"PMT: {Time(20000, () => engine.PMT(0.0075, 240, -250_000)):F2} us");
DnaCalcFormula formula = engine.Formula("=PMT(B1/12, B2, -B3)");
formula["B1:B3"] = new double[] { 0.09, 240, 250_000 };
Console.WriteLine($"a formula with one new input: {Time(20000, () => { formula["B1"] = 0.08; _ = formula.Value; }):F2} us");
DnaCalcWorkbook book = engine.NewWorkbook();
double[,] numbers = new double[10_000, 10];
for (int i = 0; i < 100_000; i++) numbers[i / 10, i % 10] = i * 0.5;
Console.WriteLine($"SUM of 100,000 as cells: {Time(3, () => engine.SUM(new DnaCalcCells(numbers))) / 1000:F1} ms, as an array: {Time(3, () => engine.SUM(numbers)) / 1000:F1} ms");
long start = Stopwatch.GetTimestamp();
book["J1:S10000"] = numbers;
Console.WriteLine($"100,000 into a workbook: {Stopwatch.GetElapsedTime(start).TotalMilliseconds:F0} ms");

string half = "a\ud83d", emoji = "ja \ud83d\ude00é";
Console.WriteLine($"half a pair kept: {(string)engine.Call("CONCAT", half) == half}, LEN {engine.LEN(emoji)} = {emoji.Length}, part after emoji: {engine.Formula("=\"" + emoji + "\"&1+2").Part("1+2")}");
object[,] words = new object[10_000, 10];
for (int i = 0; i < 100_000; i++) words[i / 10, i % 10] = "customer name " + i;
start = Stopwatch.GetTimestamp();
book["U1:AD10000"] = words;
long middle = Stopwatch.GetTimestamp();
object[,] back = (object[,])book["U1:AD10000"];
Console.WriteLine($"100,000 texts written {Stopwatch.GetElapsedTime(start, middle).TotalMilliseconds:F0} ms, read {Stopwatch.GetElapsedTime(middle).TotalMilliseconds:F0} ms, same: {(string)back[9_999, 9] == (string)words[9_999, 9]}");
