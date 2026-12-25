// An Excel-DNA add-in with Microsoft's WebView2 in a custom task pane, whose page and sheet talk both ways. One source for
// Excel on Windows and for DNA Calc on each system. The page shows the selected cells and follows them. Typing in the page
// changes the cells, and the formula box asks the workbook.
using System.Collections.Generic;
using ExcelDna.Integration;
using ExcelDna.Integration.CustomUI;
using Microsoft.Office.Interop.Excel;

public static class Commands
{
    // In Excel a task pane belongs to one window.
    static readonly Dictionary<int, CustomTaskPane> s_panes = new Dictionary<int, CustomTaskPane>();

    [ExcelCommand(Name = "WEBVIEW.PANE", MenuName = "Web page", MenuText = "Cells in a web page")]
    public static void ShowPane()
    {
        int window = ((Application)ExcelDnaUtil.Application).ActiveWindow.Hwnd;
        if (!s_panes.TryGetValue(window, out CustomTaskPane pane))
        {
            s_panes[window] = pane = CustomTaskPaneFactory.CreateCustomTaskPane(typeof(CellsControl), "Cells in a web page");
            pane.Width = 320;
        }
        pane.Visible = true;
    }
}
