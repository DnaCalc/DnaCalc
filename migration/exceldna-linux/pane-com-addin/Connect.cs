using System;
using System.Runtime.InteropServices;
using Extensibility;
using Microsoft.Office.Core;
using Excel = Microsoft.Office.Interop.Excel;

namespace PaneComAddIn
{
    [ComVisible(true), Guid("0A6F3A9E-52C5-4F0E-8E0B-7F1D6B7C2D11"), ProgId("PaneComAddIn.Connect")]
    public class Connect : IDTExtensibility2, IRibbonExtensibility, ICustomTaskPaneConsumer
    {
        internal static Excel.Application Excel;
        CustomTaskPane _pane;

        public void OnConnection(object Application, ext_ConnectMode ConnectMode, object AddInInst, ref Array custom) => Excel = (Excel.Application)Application;

        public void CTPFactoryAvailable(ICTPFactory CTPFactoryInst)
        {
            _pane = CTPFactoryInst.CreateCTP("PaneComAddIn.PriceControl", "Prices", Type.Missing);
            _pane.VisibleStateChange += pane => Cell(2).Value2 = "shown " + pane.Visible;
            _pane.DockPositionStateChange += pane => Cell(5).Value2 = $"moved {(int)pane.DockPosition} {pane.Width} {pane.Height}";
            string sizes = $"{_pane.Width} {_pane.Height}";
            _pane.Width = 50;
            sizes += $", {_pane.Width}";
            _pane.DockPosition = MsoCTPDockPosition.msoCTPDockPositionTop;
            sizes += $", {_pane.Width} {_pane.Height}";
            _pane.DockPosition = MsoCTPDockPosition.msoCTPDockPositionFloating;
            Cell(6).Value2 = $"sizes {sizes}, {_pane.Width} {_pane.Height}";
            _pane.DockPosition = MsoCTPDockPosition.msoCTPDockPositionLeft;
            _pane.DockPositionRestrict = MsoCTPDockPositionRestrict.msoCTPDockPositionRestrictNoHorizontal;
            _pane.Width = 300;
            Cell(1).Value2 = $"{_pane.Title} {(int)_pane.DockPosition} {_pane.Width} {_pane.Height} {_pane.Visible} {_pane.ContentControl.GetType().Name}";
            _pane.Visible = true;
            try { CTPFactoryInst.CreateCTP("Shell.Explorer.2", "Web", Type.Missing); }
            catch (COMException) { Cell(4).Value2 = "The ActiveX control Shell.Explorer.2 is refused."; }
        }

        internal static Excel.Range Cell(int row) => (Excel.Range)((Excel.Worksheet)Excel.ActiveSheet).Cells[row, 1];

        public string GetCustomUI(string RibbonID) =>
            "<customUI xmlns=\"http://schemas.microsoft.com/office/2009/07/customui\"><ribbon><tabs><tab id=\"tab\" label=\"Prices\">" +
            "<group id=\"group\" label=\"Prices\"><button id=\"pane\" label=\"Pane\" onAction=\"OnPane\" /></group></tab></tabs></ribbon></customUI>";

        public void OnPane(IRibbonControl control) => _pane.Visible = !_pane.Visible;

        public void OnStartupComplete(ref Array custom) { }
        public void OnAddInsUpdate(ref Array custom) { }
        public void OnBeginShutdown(ref Array custom) { }
        public void OnDisconnection(ext_DisconnectMode RemoveMode, ref Array custom) => Excel = null;
    }
}
