using System;
using System.Linq;
using System.Threading.Tasks;
using ExcelDna.Integration;
using Microsoft.Office.Interop.Excel;

public static class Functions
{
    [ExcelFunction(Description = "The numbers of a range, each divided by their sum")]
    public static object SHARES(double[,] numbers)
    {
        var total = numbers.Cast<double>().Sum();
        if (total == 0) return ExcelError.ExcelErrorDiv0;
        var shares = new object[numbers.GetLength(0), numbers.GetLength(1)];
        for (var row = 0; row < shares.GetLength(0); row++)
            for (var column = 0; column < shares.GetLength(1); column++)
                shares[row, column] = numbers[row, column] / total;
        return shares;
    }

    [ExcelFunction(Description = "Twice the number, after a second in which the workbook stays usable")]
    public static object SLOW_TWICE(double number) =>
        ExcelAsyncUtil.Run(nameof(SLOW_TWICE), number, () =>
        {
            Task.Delay(1000).Wait();
            return number * 2;
        });

    [ExcelCommand(MenuName = "First add-in", MenuText = "Write a small report")]
    public static void WriteReport()
    {
        var excel = (Application)ExcelDnaUtil.Application;
        var sheet = (Worksheet)excel.ActiveSheet;
        sheet.Range["A1:B1"].Value2 = new object[,] { { "Item", "Price" } };
        sheet.Range["A1:B1"].Font.Bold = true;
        sheet.Range["A2:B3"].Value2 = new object[,] { { "Tea", 2.5 }, { "Coffee", 4.0 } };
        sheet.Range["B4"].Formula = "=SUM(B2:B3)";
    }
}
