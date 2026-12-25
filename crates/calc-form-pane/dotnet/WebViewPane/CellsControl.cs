using System;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;
using ExcelDna.Integration;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;
using Excel = Microsoft.Office.Interop.Excel;

[ComVisible(true)]
public interface ICellsControl { }

[ComVisible(true)]
[ComDefaultInterface(typeof(ICellsControl))]
public class CellsControl : UserControl, ICellsControl
{
    const int Rows = 12, Columns = 4;
    readonly WebView2 _view = new WebView2 { Name = "view", Dock = DockStyle.Fill };
    readonly Excel.Application _excel = (Excel.Application)ExcelDnaUtil.Application;
    Excel.Range _cells;

    public CellsControl()
    {
        Name = nameof(CellsControl);
        Controls.Add(_view);
        _excel.SheetSelectionChange += (sheet, target) => Take(target);
        _excel.SheetChange += (sheet, target) => Tell();
        _excel.SheetCalculate += sheet => Tell();
        Start();
    }

    async void Start()
    {
        try
        {
            // A folder of its own: two add-ins that share one get faults from each other's settings.
            string folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "WebViewPane");
            await _view.EnsureCoreWebView2Async(await CoreWebView2Environment.CreateAsync(null, folder));
            _view.CoreWebView2.AddHostObjectToScript("workbook", new WorkbookForPage(_excel));
            _view.WebMessageReceived += (_, message) => Heard(message.TryGetWebMessageAsString());
            _view.NavigationCompleted += (_, done) => InMacro(() => Take(_excel.Selection as Excel.Range));
            using (var page = new StreamReader(typeof(CellsControl).Assembly.GetManifestResourceStream("cells.html")))
                _view.NavigateToString(page.ReadToEnd());
        }
        catch (Exception why)
        {
            Controls.Clear();
            Controls.Add(new Label { Dock = DockStyle.Fill, Text = "The page can't be shown: " + why.Message });
        }
    }

    // The page says the row and the column of a cell, and what was typed there.
    void Heard(string text) => InMacro(() =>
    {
        string[] words = text.Split(new[] { ' ' }, 3);
        var cell = (Excel.Range)_cells.Cells[int.Parse(words[0]), int.Parse(words[1])];
        cell.Formula = words[2];
        Tell();
    });

    void Take(Excel.Range target)
    {
        if (target == null) return;
        _cells = target;
        Tell();
    }

    void Tell()
    {
        if (_cells == null || _view.CoreWebView2 == null) return;
        int rows = Math.Min(Rows, _cells.Rows.Count), columns = Math.Min(Columns, _cells.Columns.Count);
        var json = new StringBuilder("{\"address\":").Append(Quote(_cells.get_Address(false, false))).Append(",\"rows\":[");
        for (int row = 1; row <= rows; row++)
        {
            var cells = Enumerable.Range(1, columns).Select(column =>
            {
                var cell = (Excel.Range)_cells.Cells[row, column];
                return "{\"text\":" + Quote(cell.Text as string) + ",\"formula\":" + Quote(Convert.ToString(cell.Formula, CultureInfo.InvariantCulture)) + "}";
            });
            json.Append(row == 1 ? "[" : ",[").Append(string.Join(",", cells)).Append(']');
        }
        _view.CoreWebView2.PostWebMessageAsJson(json.Append("]}").ToString());
    }

    // Excel lets an add-in work with the workbook in a macro, not while the person types in a cell.
    static void InMacro(ExcelAction work) => ExcelAsyncUtil.QueueAsMacro(work);

    static string Quote(string text)
    {
        var json = new StringBuilder("\"");
        foreach (char letter in text ?? "")
        {
            if (letter == '"' || letter == '\\') json.Append('\\').Append(letter);
            else if (letter < ' ') json.Append("\\u").Append(((int)letter).ToString("x4"));
            else json.Append(letter);
        }
        return json.Append('"').ToString();
    }

#if NETFRAMEWORK
    // In Excel a click in the page doesn't bring the keyboard with it, so the control is given the focus here
    // (github.com/govert/BrowserPane, MicrosoftEdge/WebView2Feedback issue 951). DNA Calc needs nothing of this.
    protected override void WndProc(ref Message message)
    {
        base.WndProc(ref message);
        const int ParentNotify = 0x0210, LeftDown = 0x0201, RightDown = 0x0204, MiddleDown = 0x0207;
        int what = (int)(message.WParam.ToInt64() & 0xFFFF);
        if (message.Msg == ParentNotify && (what == LeftDown || what == RightDown || what == MiddleDown) && _view.CanFocus) _view.Focus();
    }
#endif
}

/// <summary>What the page's script calls: <c>await chrome.webview.hostObjects.workbook.Evaluate("SUM(A1:A3)")</c>.</summary>
[ComVisible(true)]
[ClassInterface(ClassInterfaceType.AutoDual)]
public class WorkbookForPage
{
    readonly Excel.Application _excel;

    internal WorkbookForPage(Excel.Application excel) => _excel = excel;

    public string Evaluate(string formula)
    {
        object value = _excel.Evaluate(formula);
        // Excel gives an error value as a number of its own.
        return value is int ? "error" : Convert.ToString(value is Excel.Range cell ? cell.Value2 : value, CultureInfo.CurrentCulture);
    }
}
