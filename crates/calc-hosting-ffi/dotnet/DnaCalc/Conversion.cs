using System;
using System.Globalization;
using System.Linq;

namespace DnaCalc;

/// <summary>What a program's function gets for what a cell holds, by the type of its parameter, as in Excel-DNA.</summary>
static class Conversion
{
    public static object? Invoke(Delegate function, object?[] given)
    {
        System.Reflection.ParameterInfo[] parameters = function.Method.GetParameters().Skip(function.Method.IsStatic && function.Target != null ? 1 : 0).ToArray();
        bool open = parameters.Length > 0 && parameters[^1].IsDefined(typeof(ParamArrayAttribute), false);
        if (given.Length > parameters.Length && !open) return DnaCalcError.ExcelErrorValue;
        object?[] made = new object?[parameters.Length];
        for (int i = 0; i < made.Length; i++)
        {
            System.Reflection.ParameterInfo parameter = parameters[i];
            if (open && i == made.Length - 1)
            {
                Type one = parameter.ParameterType.GetElementType()!;
                Array rest = Array.CreateInstance(one, Math.Max(0, given.Length - i));
                for (int k = 0; k < rest.Length; k++) rest.SetValue(To(one, given[i + k]), k);
                made[i] = rest;
                continue;
            }
            object? value = i < given.Length ? given[i] : DnaCalcMissing.Value;
            made[i] = value is DnaCalcMissing && parameter.HasDefaultValue ? parameter.DefaultValue : To(parameter.ParameterType, value);
        }
        return function.DynamicInvoke(made);
    }

    static object? To(Type type, object? value)
    {
        if (type == typeof(object)) return value;
        if (type == typeof(object[,])) return value as object[,] ?? new object[,] { { value! } };
        if (type == typeof(object[])) return Line(value);
        if (type == typeof(double[])) return Line(value).Select(Number).ToArray();
        if (type == typeof(double[,]))
        {
            object[,] cells = value as object[,] ?? new object[,] { { value! } };
            var numbers = new double[cells.GetLength(0), cells.GetLength(1)];
            for (int row = 0; row < numbers.GetLength(0); row++)
                for (int column = 0; column < numbers.GetLength(1); column++) numbers[row, column] = Number(cells[row, column]);
            return numbers;
        }
        if (type == typeof(string)) return value switch
        {
            string text => text,
            double number => number.ToString("G15", CultureInfo.InvariantCulture),
            bool logical => logical ? "TRUE" : "FALSE",
            DnaCalcEmpty or DnaCalcMissing => "",
            _ => throw new InvalidCastException(),
        };
        double x = Number(value);
        return type == typeof(double) ? x
            : type == typeof(int) ? (int)Math.Round(x, MidpointRounding.ToEven)
            : type == typeof(long) ? (long)Math.Round(x, MidpointRounding.ToEven)
            : type == typeof(bool) ? x != 0
            : type == typeof(DateTime) ? DateTime.FromOADate(x)
            : type == typeof(decimal) ? (decimal)x
            : throw new InvalidCastException();
    }

    // The first row, or the only column.
    static object[] Line(object? value) => value is not object[,] cells ? [value!]
        : cells.GetLength(1) == 1 ? Enumerable.Range(0, cells.GetLength(0)).Select(row => cells[row, 0]).ToArray()
        : Enumerable.Range(0, cells.GetLength(1)).Select(column => cells[0, column]).ToArray();

    static double Number(object? value) => value switch
    {
        double number => number,
        bool logical => logical ? 1 : 0,
        DnaCalcEmpty or DnaCalcMissing => 0,
        string text => double.Parse(text, CultureInfo.InvariantCulture),
        _ => throw new InvalidCastException(),
    };
}
