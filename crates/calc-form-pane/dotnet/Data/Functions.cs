// Worksheet functions over a database. A cell holds a reference: the text of a query, never the rows. The other
// functions take it, and the database does the work.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using ExcelDna.Integration;

public static class Functions
{
    [ExcelFunction(Name = "DB.TABLE", Description = "A reference to a table or view of a SQLite database")]
    public static object Table(
        [ExcelArgument(Name = "table")] string table,
        [ExcelArgument(Name = "database", Description = "The database's file. Left out: sample data")] string database,
        [ExcelArgument(Name = "refresh", Description = "Any cell. A change of it reads the database again")] object refresh) =>
        Reference.To(database, "select * from " + Reference.Name(table));

    [ExcelFunction(Name = "DB.WHERE", Description = "The reference, for the rows that fit")]
    public static object Where(
        [ExcelArgument(Name = "from", Description = "A reference")] string from,
        [ExcelArgument(Name = "column")] string column,
        [ExcelArgument(Name = "value")] object value,
        [ExcelArgument(Name = "comparison", Description = "=, <>, <, <=, >, >=, contains or begins. Left out: =")] string comparison) =>
        Reference.Around(from, sql => $"select * from ({sql}) where {Reference.Condition(column, comparison, value)}");

    [ExcelFunction(Name = "DB.WITH", Description = "The reference with a list of changes laid over it. The database stays as it is")]
    public static object With(
        [ExcelArgument(Name = "from", Description = "A reference")] string from,
        [ExcelArgument(Name = "key", Description = "The column that tells the rows apart")] string key,
        [ExcelArgument(Name = "changes", Description = "Three columns: the row's key, the column, the new value")] object[,] changes)
    {
        if (changes.GetLength(1) != 3) return ExcelError.ExcelErrorValue;
        string[] columns = Reference.Columns(from);
        var cases = new Dictionary<string, Dictionary<string, string>>();
        for (int i = 0; i < changes.GetLength(0); i++)
        {
            object row = changes[i, 0], column = changes[i, 1];
            if (IsBlank(row) || IsBlank(column)) continue;
            if (!columns.Contains(column as string)) return ExcelError.ExcelErrorValue;
            if (!cases.TryGetValue((string)column, out var of)) cases[(string)column] = of = new Dictionary<string, string>();
            of[Reference.Value(row)] = Reference.Value(changes[i, 2]);
        }
        if (cases.Count == 0) return from;
        IEnumerable<string> list = columns.Select(column => !cases.TryGetValue(column, out var of) ? Reference.Name(column)
            : $"case {Reference.Name(key)}{string.Concat(of.Select(change => $" when {change.Key} then {change.Value}"))} else {Reference.Name(column)} end as {Reference.Name(column)}");
        return Reference.Around(from, sql => $"select {string.Join(", ", list)} from ({sql})");
    }

    static bool IsBlank(object value) => value is ExcelEmpty || value is ExcelMissing || value is string text && text == "";

    [ExcelFunction(Name = "DB.GROUP", Description = "The reference with one row for each value of a column: how many rows, and the total of another column")]
    public static object Group(string from, string column, string of) =>
        Reference.Around(from, sql => $"select {Reference.Name(column)}, count(*) as \"Rows\", sum({Reference.Name(of)}) as {Reference.Name("Total " + of)} from ({sql}) group by 1");

    [ExcelFunction(Name = "DB.COUNT", Description = "How many rows the reference stands for")]
    public static object Count(string from) => One(from, "count(*)");

    [ExcelFunction(Name = "DB.TOTAL", Description = "The sum of a column")]
    public static object Total(string from, string column) => One(from, $"sum({Reference.Name(column)})");

    static object One(string from, string what)
    {
        Reference.Open(from, out Database database, out string sql);
        return database.Rows($"select {what} from ({sql})", out _).First()[0];
    }

    [ExcelFunction(Name = "DB.ROWS", Description = "The rows themselves, under the names of their columns")]
    public static object Rows(
        [ExcelArgument(Name = "from", Description = "A reference")] string from,
        [ExcelArgument(Name = "first", Description = "The first row to give. Left out: 1")] object first,
        [ExcelArgument(Name = "count", Description = "How many rows to give at most. Left out: 200")] object count)
    {
        Reference.Open(from, out Database database, out string sql);
        long skip = Math.Max(1, Whole(first, 1)) - 1, take = Math.Max(0, Whole(count, 200));
        object[][] rows = database.Rows($"select * from ({sql}) limit {take} offset {skip}", out string[] columns).ToArray();
        var table = new object[rows.Length + 1, columns.Length];
        for (int column = 0; column < columns.Length; column++)
        {
            table[0, column] = columns[column];
            for (int row = 0; row < rows.Length; row++) table[row + 1, column] = rows[row][column];
        }
        return table;
    }

    static long Whole(object given, long otherwise) => given is double number ? (long)number : otherwise;
}

/// <summary>The text that stands for rows: a query, and before it the database's file in brackets if there is one.</summary>
public static class Reference
{
    public static readonly string[] Comparisons = { "=", "<>", "<", "<=", ">", ">=", "contains", "begins" };

    public static string To(string file, string sql) => string.IsNullOrWhiteSpace(file) ? sql : $"[{file.Trim()}] {sql}";

    static string Split(string reference, out string sql)
    {
        int end = reference.StartsWith("[") ? reference.IndexOf("] select ", StringComparison.Ordinal) : -1;
        sql = end < 0 ? reference : reference.Substring(end + 2);
        if (!sql.StartsWith("select ")) throw new ArgumentException("Give a reference made with DB.TABLE");
        return end < 0 ? "" : reference.Substring(1, end - 1);
    }

    public static string Around(string reference, Func<string, string> query)
    {
        string file = Split(reference, out string sql);
        return To(file, query(sql));
    }

    public static void Open(string reference, out Database database, out string sql) => database = Database.At(Split(reference, out sql));

    public static string[] Columns(string reference)
    {
        Open(reference, out Database database, out string sql);
        database.Rows($"select * from ({sql}) limit 0", out string[] columns).Count();
        return columns;
    }

    public static string Name(string name) => "\"" + name.Replace("\"", "\"\"") + "\"";

    public static string Value(object value)
    {
        switch (value)
        {
            case double number: return number.ToString("R", CultureInfo.InvariantCulture);
            case bool flag: return flag ? "1" : "0";
            case string text: return "'" + text.Replace("'", "''") + "'";
            case ExcelEmpty _: case ExcelMissing _: return "''";
            default: throw new ArgumentException("This value can't be compared");
        }
    }

    public static string Condition(string column, string comparison, object value)
    {
        string name = Name(column), text = Value(value);
        comparison = string.IsNullOrEmpty(comparison) ? "=" : comparison.ToLowerInvariant();
        if (!Comparisons.Contains(comparison)) throw new ArgumentException("There is no comparison " + comparison);
        if (comparison == "contains" || comparison == "begins")
        {
            string plain = (value is string given ? given : text.Trim('\'')).Replace("!", "!!").Replace("%", "!%").Replace("_", "!_");
            return $"{name} like {Value((comparison == "contains" ? "%" : "") + plain + "%")} escape '!'";
        }
        // An empty cell and an empty text are the same to a person.
        if (text == "''" && comparison == "=") return $"coalesce({name}, '') = ''";
        if (text == "''" && comparison == "<>") return $"coalesce({name}, '') <> ''";
        return $"{name} {comparison} {text}";
    }
}
