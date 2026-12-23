// Classes.cs, Enumerations.cs and ExcelObject.cs are what `cargo xtask object-library` writes for add-ins. They ask for
// one function that carries a member call; this gives them that function over dna_member.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace DnaCalc;

public static class DnaCalcObjectModel
{
    static readonly Dictionary<ulong, (DnaCalcWorkbook Workbook, ulong Number)> s_held = new();
    static DnaCalcWorkbook s_book;
    static ulong s_last;

    /// <summary>Excel's Application with this workbook active, typed as in Microsoft.Office.Interop.Excel.</summary>
    public static Microsoft.Office.Interop.Excel.Application Application(this DnaCalcWorkbook book)
    {
        s_book = book;
        return Microsoft.Office.Interop.Excel.Application.Connect(Carry);
    }

    static object Carry(int _, object[] operands)
    {
        ulong target = (ulong)(double)operands[0];
        string how = (string)operands[2];
        if (how == "release")
        {
            foreach (object number in operands.Skip(4))
                if (s_held.Remove((ulong)(double)number, out var gone)) gone.Workbook.Release(gone.Number);
            return null;
        }
        (DnaCalcWorkbook book, ulong held) = target == 0 ? (s_book, 0) : s_held[target];
        string[] types = ((string)operands[3]).Split(' ', StringSplitOptions.RemoveEmptyEntries);
        object[] arguments = operands.Skip(4).Select((value, i) => Argument(types[i], value)).ToArray();
        object answer;
        try { answer = book.Member(held, (string)operands[1], how switch { "get" => 0, "put" => 1, _ => 2 }, arguments); }
        catch (DnaCalcException why) { return new object[,] { { "x", (double)Number(why.Message) }, { null, why.Message } }; }
        if (answer is object[,] array)
        {
            string letters = string.Concat(array.Cast<object>().Select(Letter));
            var table = new object[array.GetLength(0) + 1, array.GetLength(1)];
            table[0, 0] = letters.All(letter => letter == 'v') ? "a1,1" : "a1,1:" + letters;
            for (int row = 0; row < array.GetLength(0); row++)
                for (int column = 0; column < array.GetLength(1); column++) table[row + 1, column] = Cell(array[row, column]);
            return table;
        }
        if (answer is ObjectNumber made)
        {
            s_held[++s_last] = (book, made.Number);
            return new object[,] { { "o:" + book.Class(made.Number), (double)s_last } };
        }
        return new object[,] { { Letter(answer).ToString(), Cell(answer) } };
    }

    // "... (1004)", as dna_last_error ends for the object model.
    static int Number(string message) =>
        int.TryParse(message[(message.LastIndexOf('(') + 1)..].TrimEnd(')'), CultureInfo.InvariantCulture, out int number) ? number : 1004;

    static object Argument(string type, object value) => type[0] switch
    {
        'n' or 'l' => null,
        'm' => DnaCalcMissing.Value,
        'i' => (int)(double)value,
        'd' => DateTime.FromOADate((double)value),
        'e' => (DnaCalcError)(short)((double)value - 2000),
        'o' => new ObjectNumber(s_held[(ulong)(double)value].Number),
        _ => value,
    };

    static char Letter(object value) => value switch { int => 'i', DateTime => 'd', decimal => 'c', DnaCalcError => 'e', _ => 'v' };

    static object Cell(object value) => value switch
    {
        int x => (double)x,
        DateTime x => x.ToOADate(),
        decimal x => ((long)(x * 10000)).ToString(CultureInfo.InvariantCulture),
        DnaCalcError x => 2000.0 + (short)x,
        DnaCalcEmpty => null,
        _ => value,
    };
}
