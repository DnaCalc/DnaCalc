// An Excel-DNA add-in with a task pane that is a web page: a chart of the selected cells whose bars can be dragged.
// Dragging a bar changes its cell, and the chart follows whatever changes the cells. Select a column of
// labels and a column of numbers and run the command Chart pane.
using System.Globalization;
using System.IO;
using System.Linq;
using DnaCalc.Forms;
using ExcelDna.Integration;
using Microsoft.Office.Interop.Excel;

public static class Commands
{
    static ChartPane s_pane;

    [ExcelCommand(Name = "CHART.PANE", MenuName = "Chart", MenuText = "Chart pane")]
    public static void ShowChartPane() => (s_pane ??= new ChartPane()).Show();

    [ExcelCommand(Name = ChartPane.UndoCommand)]
    public static void UndoDrag() => s_pane?.TakeBack();
}

public sealed class ChartPane : HtmlPane
{
    internal const string UndoCommand = "CHART.UNDO";
    ExcelReference _cells, _dragged;
    object _before;
    string _drawn;
    bool _due;

    public ChartPane() : base("Chart", "Chart to drag")
    {
        // A person, a macro and Undo change cells, and the formulas then give other values.
        var excel = (Application)ExcelDnaUtil.Application;
        excel.SheetChange += (sheet, target) => Follow();
        excel.SheetCalculate += sheet => Follow();
    }

    void Follow()
    {
        if (_due || _cells == null || !IsOpen) return;
        _due = true;
        InCommand(() =>
        {
            _due = false;
            if (Bars() is string bars && bars != _drawn) PostJson(_drawn = bars);
        });
    }

    protected override string Page
    {
        get
        {
            using var file = new StreamReader(typeof(ChartPane).Assembly.GetManifestResourceStream("chart.html"));
            return file.ReadToEnd();
        }
    }

    // The page says "start" when it is new, "selection" for the cells that are selected now, or the number of a row
    // and its new value. A pane that is opened again shows the cells it had.
    protected override void MessageReceived(string json) => InCommand(() =>
    {
        string[] words = TextOf(json).Split(' ');
        if (words[0] == "selection" || (words[0] == "start" && _cells == null))
        {
            var chosen = (ExcelReference)XlCall.Excel(XlCall.xlfSelection);
            _cells = new ExcelReference(chosen.RowFirst, chosen.RowLast, chosen.ColumnFirst, chosen.ColumnFirst + 1, chosen.SheetId);
        }
        else if (words[0] != "start")
        {
            _dragged = Cell(int.Parse(words[0]), 1);
            _before = _dragged.GetValue();
            _dragged.SetValue(double.Parse(words[1], CultureInfo.InvariantCulture));
            OfferUndo("Drag in chart", UndoCommand);
        }
        Draw();
    });

    internal void TakeBack()
    {
        _dragged?.SetValue(_before);
        _dragged = null;
        Draw();
    }

    void Draw()
    {
        if (Bars() is string bars) PostJson(_drawn = bars);
    }

    string Bars() => _cells.GetValue() is object[,] values
        ? "[" + string.Join(",", Enumerable.Range(0, values.GetLength(0)).Select(row => Bar(values, row))) + "]"
        : null;

    string Bar(object[,] values, int row)
    {
        string label = values[row, 0] is ExcelEmpty ? "" : values[row, 0].ToString();
        string value = values[row, 1] is double number ? number.ToString("R", CultureInfo.InvariantCulture) : "null";
        // 48: whether the cell holds a formula, which a drag must not replace.
        bool formula = XlCall.Excel(XlCall.xlfGetCell, 48, Cell(row, 1)) is true;
        return "{\"label\":" + Quote(label) + ",\"value\":" + value + ",\"formula\":" + (formula ? "true" : "false") + "}";
    }

    ExcelReference Cell(int row, int column) =>
        new ExcelReference(_cells.RowFirst + row, _cells.RowFirst + row, _cells.ColumnFirst + column, _cells.ColumnFirst + column, _cells.SheetId);
}
