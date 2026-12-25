using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using Extensibility;
using Microsoft.Office.Core;
using Excel = Microsoft.Office.Interop.Excel;

namespace ReportComAddIn
{
    [ComVisible(true), Guid("7D0C2C43-3B0B-4C5E-9B7C-5E2B5F2F1A10"), ProgId("ReportComAddIn.Connect"), ClassInterface(ClassInterfaceType.AutoDispatch)]
    public class Connect : IDTExtensibility2, IRibbonExtensibility
    {
        Excel.Application _excel;
        COMAddIn _self;
        IRibbonUI _ribbon;
        bool _watching;
        string _title = "Prices";
        int _reports;

        public void OnConnection(object Application, ext_ConnectMode ConnectMode, object AddInInst, ref Array custom)
        {
            _excel = (Excel.Application)Application;
            _self = (COMAddIn)AddInInst;
            _self.Object = this;
            _excel.WorkbookBeforeClose += OnBeforeClose;
        }

        public void OnStartupComplete(ref Array custom) => ((Excel.Worksheet)_excel.ActiveSheet).Range["H1"].Value2 = _self.ProgId + " " + _self.Connect;
        public void OnAddInsUpdate(ref Array custom) { }
        public void OnBeginShutdown(ref Array custom) { }

        public void OnDisconnection(ext_DisconnectMode RemoveMode, ref Array custom)
        {
            _excel.WorkbookBeforeClose -= OnBeforeClose;
            var sheet = (Excel.Worksheet)_excel.ActiveSheet;
            sheet.Range["H2"].Value2 = "ended at " + sheet.Range["A9"].Value2;
            _excel = null;
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }

        void OnBeforeClose(Excel.Workbook book, ref bool cancel) { }

        public string GetCustomUI(string RibbonID)
        {
            using (var reader = new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("Ribbon.xml"))) return reader.ReadToEnd();
        }

        public void Ribbon_Load(IRibbonUI ribbon) => _ribbon = ribbon;
        public string GetLabel(IRibbonControl control) => _reports == 0 ? "Report" : "Report again";
        public string GetTitle(IRibbonControl control) => _title;
        public void OnTitle(IRibbonControl control, string text) => _title = text;
        public bool GetWatching(IRibbonControl control) => _watching;

        public void OnReport(IRibbonControl control)
        {
            // The way most add-ins write a report.
            var sheet = (Excel.Worksheet)_excel.ActiveSheet;
            sheet.Range["A1"].Value2 = _title;
            sheet.Cells[2, 1] = "Tea";
            ((Excel.Range)sheet.Cells[2, 2]).Value2 = 12.5;
            sheet.Range["A3", "B4"].Value2 = new object[,] { { "Coffee", 30.0 }, { "Milk", 7.5 } };
            sheet.Range["B5"].Formula = "=SUM(B2:B4)";
            Excel.Range head = sheet.Range["A1:B1"];
            head.Font.Bold = true;
            head.HorizontalAlignment = Excel.XlHAlign.xlHAlignCenter;
            head.Interior.Color = 0x00FFFF;
            sheet.Range["B2:B5"].NumberFormat = "0.00";
            foreach (Excel.Range cell in sheet.Range["B2:B4"].Cells) if ((double)cell.Value2 > 20) cell.Font.Italic = true;
            // Late bound: by name through reflection, as add-ins do that have to work with several versions of Excel ...
            object app = _excel;
            object active = app.GetType().InvokeMember("ActiveSheet", BindingFlags.GetProperty, null, app, null);
            object range = active.GetType().InvokeMember("Range", BindingFlags.GetProperty, null, active, new object[] { "D1" });
            range.GetType().InvokeMember("Value2", BindingFlags.SetProperty, null, range, new object[] { "by name" });
            object cells = active.GetType().InvokeMember("Cells", BindingFlags.GetProperty, null, active, new object[] { 2, 4 });
            cells.GetType().InvokeMember("Value", BindingFlags.SetProperty, null, cells, new object[] { 2 });
            // ... and `dynamic`.
            dynamic late = active;
            late.Range["D3"].Value = "late " + (string)late.Name + " " + (string)late.Range["D3"].Address[false, false];
            late.Cells[4, 4] = late.Range["B5"].Value2 * 2;
            // The bars of Office's own library, which Excel gives to every add-in.
            sheet.Range["D5"].Value2 = _excel.CommandBars["Cell"].Name + " bar, " + control.Id;
            _reports++;
            _ribbon.InvalidateControl("btnReport");
        }

        public void OnAsk(IRibbonControl control)
        {
            var sheet = (Excel.Worksheet)_excel.ActiveSheet;
            sheet.Range["F1"].Value2 = _excel.Run("WhoAsked", control);
            sheet.Range["F2"].Value2 = System.Configuration.ConfigurationManager.AppSettings.Count + " settings";
        }

        public void OnWatch(IRibbonControl control, bool pressed)
        {
            _watching = pressed;
            if (pressed) _excel.SheetChange += OnChange;
            else _excel.SheetChange -= OnChange;
        }

        void OnChange(object sheet, Excel.Range changed)
        {
            if (changed.Column != 7) ((Excel.Worksheet)sheet).Range["G1"].Value2 = "changed " + changed.Address[false, false];
        }
    }
}
