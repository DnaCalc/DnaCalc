// Events of the workbook in an Excel-DNA add-in: a workbook without a title is not saved, and a new sheet starts with one.
// The same source runs in Excel for Windows and in DNA Calc on Linux, which both wait for the answer in `cancel`.

using ExcelDna.Integration;
using Microsoft.Office.Interop.Excel;

namespace SaveCheck
{
    public class AddIn : IExcelAddIn
    {
        static Application s_excel;

        // Excel's objects are there in a macro, and not yet while the add-in opens.
        public void AutoOpen() => ExcelAsyncUtil.QueueAsMacro(() =>
        {
            s_excel = (Application)ExcelDnaUtil.Application;
            s_excel.WorkbookBeforeSave += BeforeSave;
            s_excel.WorkbookNewSheet += NewSheet;
        });

        public void AutoClose() { }

        static void BeforeSave(Workbook workbook, bool saveAsUI, ref bool cancel)
        {
            var first = (Worksheet)workbook.Worksheets[1];
            if (first.Range["A1"].Value2 != null) return;
            first.Range["B1"].Value2 = "Write a title in A1, then save";
            cancel = true;
        }

        static void NewSheet(Workbook workbook, object sheet)
        {
            // A chart sheet has no cells.
            if (sheet is Worksheet worksheet) worksheet.Range["A1"].Value2 = "Title of " + worksheet.Name;
        }
    }
}
