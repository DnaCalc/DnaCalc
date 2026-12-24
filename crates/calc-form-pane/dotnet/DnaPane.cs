// The C API function xlDnaPane of DNA Calc (calc-xll-abi/include/xlcall.h), for FormPane.cs and HtmlPane.cs.

using System;
using System.Linq;
using ExcelDna.Integration;

namespace DnaCalc.Forms
{
    static class DnaPane
    {
        const int XlDnaPane = 0x4000 | 0x0D4F;
        // The longest text of the C API is 32767 long.
        const int Piece = 32000;

        /// <summary>Excel has no such function, and says so.</summary>
        internal static bool IsThere() => XlCall.TryExcel(XlDnaPane, out _, "") == XlCall.XlReturn.XlReturnSuccess;

        /// <summary>Give the pane its content. Without any it closes.</summary>
        internal static void Show(string name, string title, string content, string command)
        {
            object pieces = content;
            if (content.Length > Piece)
            {
                var column = new object[(content.Length + Piece - 1) / Piece, 1];
                for (int i = 0; i < column.Length; i++) column[i, 0] = content.Substring(i * Piece, Math.Min(Piece, content.Length - i * Piece));
                pieces = column;
            }
            XlCall.Excel(XlDnaPane, name, title, pieces, command);
        }

        /// <summary>The next thing that happened in the pane, or null.</summary>
        internal static string NextEvent(string name)
        {
            object told = XlCall.Excel(XlDnaPane, name);
            string json = told is object[,] pieces ? string.Concat(pieces.Cast<object>()) : told as string;
            return string.IsNullOrEmpty(json) ? null : json;
        }
    }
}
