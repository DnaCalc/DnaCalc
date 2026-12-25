using System;
using System.Runtime.InteropServices;
using ExcelDna.Integration;
using Microsoft.Office.Interop.Excel;
using Range = Microsoft.Office.Interop.Excel.Range;

public static class Probe
{
    [ExcelFunction(Description = "Plain")] public static double ProbeAdd(double a, double b) => a + b;

    // The way most Windows add-ins write a report.
    [ExcelCommand(Name = "ProbeReport", MenuName = "Probe", MenuText = "Report")]
    public static void ProbeReport()
    {
        Application app = (Application)ExcelDnaUtil.Application;
        Worksheet sheet = (Worksheet)app.ActiveSheet;
        Workbook book = app.ActiveWorkbook;
        Range freed = sheet.Range["A1"]; Marshal.ReleaseComObject(freed);
        sheet.Range["A1"].Value2 = "Item";
        sheet.Range["B1"].Value2 = "Price";
        sheet.Cells[2, 1] = "Tea";
        ((Range)sheet.Cells[2, 2]).Value2 = 12.5;
        sheet.Range["A3", "B4"].Value2 = new object[,] { { "Coffee", 30.0 }, { "Milk", 7.5 } };
        sheet.Range["B5"].Formula = "=SUM(B2:B4)";
        Range head = sheet.Range["A1:B1"];
        head.Font.Bold = true;
        head.HorizontalAlignment = XlHAlign.xlHAlignCenter;
        head.Interior.Color = 0x00FFFF;
        sheet.Range["B2:B5"].NumberFormat = "0.00";
        sheet.Range["D1"].Value2 = app.WorksheetFunction.Sum(sheet.Range["B2:B4"]);
        double total = 0; int cells = 0;
        foreach (Range cell in sheet.Range["B2:B4"].Cells) { total += (double)cell.Value2; cells++; }
        sheet.Range["D2"].Value2 = total;
        sheet.Range["D3"].Value2 = cells;
        object[,] all = (object[,])sheet.UsedRange.Value2;
        sheet.Range["D4"].Value2 = all.GetLowerBound(0) + "," + all.GetLowerBound(1) + ":" + all.GetLength(0) + "x" + all.GetLength(1);
        sheet.Range["D5"].Value2 = sheet.Name + " of " + book.Worksheets.Count;
        Worksheet second = (Worksheet)book.Worksheets.Add(After: sheet);
        second.Name = "Made";
        second.Range["A1"].Value2 = "by the add-in";
        sheet.Activate();
        dynamic late = app;
        late.Range["D6"].Value = "late " + (string)late.ActiveSheet.Name;
        Marshal.ReleaseComObject(second);
    }
}
