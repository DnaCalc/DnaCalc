// Excel's functions alone: a mortgage, and a price list looked up. The same as mortgage.c and mortgage.py.
using System;
using DnaCalc;

using DnaCalcFunctions excel = new();

Console.WriteLine($"payment: {excel.PMT(0.0925 / 12, 240, -250_000):F2}");

// An array of rates gives an array of payments, as in a formula.
double[] rates = { 0.08 / 12, 0.09 / 12, 0.10 / 12 };
var payments = (object[,])excel.PMT(rates, 240, -250_000);
Console.WriteLine($"at 8%, 9%, 10%: {payments[0, 0]:F2} {payments[0, 1]:F2} {payments[0, 2]:F2}");

// COUNTIF takes only cells, so the array goes in cells there.
string[] items = { "bread", "milk", "rice" };
double[] prices = { 18.5, 21.99, 34 };
Console.WriteLine($"milk: {excel.XLOOKUP("MILK", items, prices)}");
Console.WriteLine($"over 20: {excel.COUNTIF(prices, ">20")}");
Console.WriteLine($"no such item: {excel.XLOOKUP("tea", items, prices)}");
Console.WriteLine($"in words: {excel.TEXT(46380, "dddd d mmmm yyyy")}");
