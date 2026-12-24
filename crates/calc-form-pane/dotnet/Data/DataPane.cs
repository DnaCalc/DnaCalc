// The pane that writes the DB formulas for the person: choose a table and the rows, see the first of them, and put
// a reference and its rows in the sheet. The sheet holds everything: with a cell that has such a reference
// selected, the pane opens on what the cell says and changes that cell.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;
using DnaCalc.Forms;
using ExcelDna.Integration;

public static class Commands
{
    static DataPane s_pane;

    [ExcelCommand(Name = "DATA.PANE", MenuName = "Data", MenuText = "Database pane")]
    public static void ShowDataPane()
    {
        s_pane = s_pane ?? new DataPane();
        s_pane.TakeCell();
        s_pane.Show();
    }
}

public sealed class DataPane : FormPane
{
    sealed class Filter { public int Column; public int Comparison; public string Value = ""; }

    const int MostFilters = 5;
    // A look at a large table ends after this long, so that typing stays quick.
    const int LookMilliseconds = 40;
    static readonly string[] s_shapes = { "The rows", "Totals by group" };

    string _file = "", _asked = "", _most = "200", _said = "", _found = "";
    string[] _tables = new string[0], _columns = new string[0];
    int _table = -1, _shape, _group, _of;
    // One more than what is chosen: the last is empty and has no column yet.
    readonly List<Filter> _filters = new List<Filter>();
    List<string[]> _first = new List<string[]>();
    (int Row, int Column)? _cell;
    // Whether the formula below that cell is one of this pane's, so that Give speaks of it.
    bool _below;
    bool _wrong;

    public DataPane() : base("Data", "Database") { }

    // What the pane shows

    protected override void Draw(FormDrawing form)
    {
        double left = 8, wide = Math.Max(160, form.Width - 16), half = (wide - 6) / 2, y = 8;
        form.Label("file label", "Database", left, y, wide, 12);
        form.Field("file", _asked, left, y += 13, wide - 56, 17);
        form.Button("open", "Open", left + wide - 50, y - 1, 50, 19);
        form.Label("source", _file == "" ? "Without a file: sample data" : "", left, y += 19, wide, 11);
        form.Label("table label", "Table", left, y += 15, wide, 12);
        form.Drop("table", _tables, _table, left, y += 13, wide, 17);
        form.Label("filters label", "Only rows where", left, y += 23, wide, 12);
        y += 13;
        string[] columns = new[] { "(any)" }.Concat(_columns).ToArray();
        for (int i = 0; i < _filters.Count; i++, y += 20)
        {
            Filter filter = _filters[i];
            double first = wide * 0.38, second = wide * 0.27, third = wide - first - second - 8;
            form.Drop("column " + i, columns, filter.Column + 1, left, y, first, 17);
            form.Drop("comparison " + i, Reference.Comparisons, filter.Comparison, left + first + 4, y, second, 17, filter.Column >= 0);
            form.Field("value " + i, filter.Value, left + first + second + 8, y, third, 17, enabled: filter.Column >= 0);
        }
        form.Label("shape label", "Give", left, y += 3, half, 12);
        form.Label("most label", "Rows at most", left + half + 6, y, half, 12);
        bool gives = _cell == null || _below;
        form.Drop("shape", s_shapes, gives ? _shape : -1, left, y += 13, half, 17, gives);
        form.Field("most", gives ? _most : "", left + half + 6, y, half, 17, enabled: gives);
        y += 20;
        if (gives && _shape == 1)
        {
            form.Label("of label", "Total of", left, y, half, 12);
            form.Label("group label", "For each", left + half + 6, y, half, 12);
            form.Drop("of", _columns, _of, left, y += 13, half, 17);
            form.Drop("group", _columns, _group, left + half + 6, y, half, 17);
            y += 20;
        }
        bool ready = _table >= 0 && !_wrong && (!gives || int.TryParse(_most, out int most) && most > 0);
        form.Button("put", _cell is var (row, column) ? "Change " + Address(row, column) : "Put in the sheet", left, y += 5, 90, 20, isDefault: true, enabled: ready);
        if (_cell != null) form.Button("new", "New", left + 96, y, 44, 20);
        form.Label("said", _said, left, y += 24, wide, 24, bold: true, wrap: true);
        form.Label("found", _found, left, y += 26, wide, 12);
        double narrow = _columns.Length == 0 ? wide : Math.Max(56, (wide - 14) / _columns.Length);
        y += 13;
        form.Height = Math.Max(y + 100, form.Height);
        form.List("first", _columns.Select(_ => narrow).ToArray(), new[] { _columns }.Concat(_first), -1, left, y, wide, form.Height - y - 8);
    }

    // What the person does

    protected override void Happened(FormEvent what)
    {
        string[] words = what.Id.Split(' ');
        int at = words.Length == 2 && int.TryParse(words[1], out int number) ? number : -1;
        _said = "";
        switch (words[0])
        {
            case "file": _asked = what.Text; return;
            case "open": InCommand(OpenFile); return;
            case "table": _table = what.Row; TakeTable(); break;
            case "column":
                if (what.Row == 0) _filters.RemoveAt(at);
                else _filters[at].Column = what.Row - 1;
                break;
            case "comparison": _filters[at].Comparison = what.Row; break;
            case "value": _filters[at].Value = what.Text; break;
            case "shape": _shape = what.Row; return;
            case "of": _of = what.Row; return;
            case "group": _group = what.Row; return;
            case "most": _most = what.Text; return;
            case "new": _cell = null; return;
            case "put": InCommand(Put); return;
            default: return;
        }
        Look();
    }

    void OpenFile()
    {
#if NETFRAMEWORK
        if (_asked.Trim() == "" && ((dynamic)ExcelDnaUtil.Application).GetOpenFilename("SQLite databases (*.db;*.sqlite;*.sqlite3),*.db;*.sqlite;*.sqlite3") is string chosen) _asked = chosen;
#endif
        Open(_asked, null);
        Look();
    }

    void Open(string file, string table)
    {
        _filters.Clear();
        _file = file.Trim().Trim('"');
        _asked = _file;
        _table = -1;
        _tables = _columns = new string[0];
        Try(() =>
        {
            _tables = Database.At(_file).Tables();
            _table = table == null ? (_tables.Length > 0 ? 0 : -1) : Array.IndexOf(_tables, table);
            if (_table < 0) _said = table == null ? "This database has no tables." : "This database has no table " + table + ".";
        });
        TakeTable();
    }

    void TakeTable()
    {
        _filters.Clear();
        _columns = new string[0];
        _group = _of = 0;
        if (_table < 0) return;
        Try(() =>
        {
            _columns = Reference.Columns(Reference.To(_file, "select * from " + Reference.Name(_tables[_table])));
            _of = _columns.Length - 1;
        });
    }

    static object ValueOf(string text) =>
        double.TryParse(text, NumberStyles.Float | NumberStyles.AllowThousands, CultureInfo.CurrentCulture, out double number) ? (object)number : text;

    IEnumerable<Filter> Chosen => _filters.Where(filter => filter.Column >= 0);

    /// <summary>The first rows that fit, and how many there are as far as a short look tells.</summary>
    void Look()
    {
        if (_filters.Count < MostFilters && _filters.All(filter => filter.Column >= 0)) _filters.Add(new Filter { Column = -1 });
        _first = new List<string[]>();
        _found = "";
        _wrong = false;
        if (_table < 0 || _columns.Length == 0) return;
        Try(() =>
        {
            string conditions = string.Join(" and ", Chosen.Select(filter =>
                "(" + Reference.Condition(_columns[filter.Column], Reference.Comparisons[filter.Comparison], ValueOf(filter.Value)) + ")"));
            var first = new List<object[]>();
            var (seen, fit, all) = Database.At(_file).Look(Reference.Name(_tables[_table]), conditions == "" ? "1" : conditions, LookMilliseconds, 8, first);
            _first = first.Select(row => row.Select(value => Convert.ToString(value, CultureInfo.CurrentCulture)).ToArray()).ToList();
            _found = all ? $"{fit:N0} of {seen:N0} rows fit" : conditions == "" ? "The first rows" : $"{fit:N0} of the first {seen:N0} rows fit";
        });
    }

    void Try(Action what)
    {
        try { what(); }
        catch (Exception why) { _said = why.Message; _wrong = true; }
    }

    // The sheet

    static string Plain(Group part) => part.Value.Replace("\"\"", "\"");

    static string Quoted(string text) => "\"" + text.Replace("\"", "\"\"") + "\"";

    static string Written(object value) => value is double number ? number.ToString("R", CultureInfo.InvariantCulture) : Quoted((string)value);

    string Formula()
    {
        string formula = "DB.TABLE(" + Quoted(_tables[_table]) + (_file == "" ? "" : "," + Quoted(_file)) + ")";
        foreach (Filter filter in Chosen)
        {
            string comparison = Reference.Comparisons[filter.Comparison];
            formula = $"DB.WHERE({formula},{Quoted(_columns[filter.Column])},{Written(ValueOf(filter.Value))}{(comparison == "=" ? "" : "," + Quoted(comparison))})";
        }
        return "=" + formula;
    }

    /// <summary>The formula for the cell below the reference, which stands at `at`.</summary>
    string Rows(string at)
    {
        string from = _shape == 0 ? at : $"DB.GROUP({at},{Quoted(_columns[_group])},{Quoted(_columns[_of])})";
        return $"=DB.ROWS({from},1,{int.Parse(_most)})";
    }

    static string Address(int row, int column)
    {
        string letters = "";
        for (; column > 0; column = (column - 1) / 26) letters = (char)('A' + (column - 1) % 26) + letters;
        return letters + row;
    }

    void Put()
    {
        Try(() =>
        {
            dynamic app = ExcelDnaUtil.Application;
            if (_cell is var (oldRow, oldColumn))
            {
                app.ActiveSheet.Cells[oldRow, oldColumn].Formula2 = Formula();
                if (_below) app.ActiveSheet.Cells[oldRow + 1, oldColumn].Formula2 = Rows(Address(oldRow, oldColumn));
                _said = Address(oldRow, oldColumn) + " changed.";
                return;
            }
            dynamic cell = app.ActiveCell;
            int row = (int)cell.Row, column = (int)cell.Column;
            dynamic below = app.ActiveSheet.Cells[row + 1, column];
            if ((string)cell.Formula != "" || (string)below.Formula != "")
            {
                _said = "Choose an empty cell with an empty one below it.";
                return;
            }
            cell.Formula2 = Formula();
            string at = Address(row, column);
            below.Formula2 = Rows(at);
            _cell = (row, column);
            _below = true;
            _said = $"{at} stands for the rows. They are below it.";
        });
        _wrong = false;
    }

    const string TextPart = "\"((?:[^\"]|\"\")*)\"";
    static readonly Regex s_table = new Regex($"^=(?:DB\\.WHERE\\()*DB\\.TABLE\\({TextPart}(?:,{TextPart})?\\)", RegexOptions.IgnoreCase);
    static readonly Regex s_where = new Regex($"\\G,{TextPart},(?:{TextPart}|(-?[0-9.]+(?:E[+-]?[0-9]+)?))(?:,{TextPart})?\\)", RegexOptions.IgnoreCase);

    static readonly Regex s_rows = new Regex($"^=DB\\.ROWS\\((?:([A-Z]+[0-9]+)|DB\\.GROUP\\(([A-Z]+[0-9]+),{TextPart},{TextPart}\\)),1,([0-9]{{1,9}})\\)$", RegexOptions.IgnoreCase);

    /// <summary>Take what the selected cell says, if it has a formula that this pane could have written.</summary>
    public void TakeCell()
    {
        _said = "";
        _cell = null;
        dynamic cell = ((dynamic)ExcelDnaUtil.Application).ActiveCell;
        string formula = cell == null ? "" : cell.Formula2 as string ?? "";
        Match table = s_table.Match(formula);
        var steps = new List<Match>();
        if (table.Success)
        {
            int at = table.Length;
            for (Match step = s_where.Match(formula, at); step.Success; step = s_where.Match(formula, at))
            {
                steps.Add(step);
                at += step.Length;
            }
            if (at != formula.Length || steps.Count > MostFilters) table = Match.Empty;
        }
        if (table.Success)
        {
            Open(Plain(table.Groups[2]), Plain(table.Groups[1]));
            foreach (Match step in steps)
            {
                int column = Array.IndexOf(_columns, Plain(step.Groups[1]));
                int comparison = step.Groups[4].Success ? Array.IndexOf(Reference.Comparisons, Plain(step.Groups[4]).ToLowerInvariant()) : 0;
                if (column < 0 || comparison < 0) { _said = "The table no longer fits this formula."; _filters.Clear(); break; }
                string value = step.Groups[3].Success ? double.Parse(step.Groups[3].Value, CultureInfo.InvariantCulture).ToString(CultureInfo.CurrentCulture) : Plain(step.Groups[2]);
                _filters.Add(new Filter { Column = column, Comparison = comparison, Value = value });
            }
            if (_said == "")
            {
                int row = (int)cell.Row, column = (int)cell.Column;
                _cell = (row, column);
                TakeBelow(((dynamic)ExcelDnaUtil.Application).ActiveSheet.Cells[row + 1, column].Formula2 as string ?? "", Address(row, column));
            }
        }
        else if (_table < 0) Open("", null);
        Look();
    }

    void TakeBelow(string formula, string at)
    {
        Match rows = s_rows.Match(formula);
        bool groups = rows.Groups[2].Success;
        int group = groups ? Array.IndexOf(_columns, Plain(rows.Groups[3])) : 0, of = groups ? Array.IndexOf(_columns, Plain(rows.Groups[4])) : _of;
        _below = rows.Success && string.Equals(rows.Groups[groups ? 2 : 1].Value, at, StringComparison.OrdinalIgnoreCase) && group >= 0 && of >= 0;
        if (!_below) return;
        (_shape, _group, _of, _most) = (groups ? 1 : 0, group, of, rows.Groups[5].Value);
    }
}
