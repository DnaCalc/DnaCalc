using System;
using System.Linq;

namespace DnaCalc;

/// <summary>What a program's function gets for what a cell holds, by the type of its parameter, as in Excel-DNA. The library
/// converts, so a text is read in the engine's locale and a date counts as the calling workbook's do.</summary>
readonly unsafe struct Conversion(nint call)
{
    public object? Invoke(Delegate function, Value* given, int count)
    {
        System.Reflection.ParameterInfo[] parameters = function.Method.GetParameters().Skip(function.Method.IsStatic && function.Target != null ? 1 : 0).ToArray();
        bool open = parameters.Length > 0 && parameters[^1].IsDefined(typeof(ParamArrayAttribute), false);
        if (count > parameters.Length && !open) return DnaCalcError.ExcelErrorValue;
        Value missing = new() { Kind = Kind.Missing };
        object?[] made = new object?[parameters.Length];
        for (int i = 0; i < made.Length; i++)
        {
            System.Reflection.ParameterInfo parameter = parameters[i];
            if (open && i == made.Length - 1)
            {
                Type one = parameter.ParameterType.GetElementType()!;
                Array rest = Array.CreateInstance(one, Math.Max(0, count - i));
                for (int k = 0; k < rest.Length; k++) rest.SetValue(To(one, given + i + k), k);
                made[i] = rest;
                continue;
            }
            Value* value = i < count ? given + i : &missing;
            made[i] = value->Kind == Kind.Missing && parameter.HasDefaultValue ? parameter.DefaultValue : To(parameter.ParameterType, value);
        }
        return function.DynamicInvoke(made);
    }

    object? To(Type type, Value* value)
    {
        if (type == typeof(object)) return Unpack.One(*value);
        if (Nullable.GetUnderlyingType(type) is Type inner) return value->Kind is Kind.Empty or Kind.Missing ? null : To(inner, value);
        if (type.IsArray)
        {
            Table one = new() { Rows = 1, Columns = 1, Cells = value };
            Table cells = value->Kind is Kind.Array or Kind.Range ? *value->Array : one;
            int rows = (int)cells.Rows, columns = (int)cells.Columns;
            if (type == typeof(object[,])) return Unpack.Cells(&cells);
            if (type == typeof(double[,]))
            {
                var numbers = new double[rows, columns];
                for (int i = 0; i < rows * columns; i++) numbers[i / columns, i % columns] = Number(cells.Cells + i);
                return numbers;
            }
            // The only column, or the first row.
            int length = columns == 1 ? rows : columns;
            if (type == typeof(object[]))
            {
                var line = new object[length];
                for (int i = 0; i < length; i++) line[i] = Unpack.One(cells.Cells[i]);
                return line;
            }
            if (type != typeof(double[])) throw new InvalidCastException();
            var given = new double[length];
            for (int i = 0; i < length; i++) given[i] = Number(cells.Cells + i);
            return given;
        }
        if (type == typeof(string)) return Unpack.One(Convert(value, Kind.Text)) as string ?? "";
        if (type == typeof(bool)) return Convert(value, Kind.Bool).Integer != 0;
        if (type == typeof(DateTime)) return DateTime.FromOADate(Convert(value, Kind.Date).Number);
        double x = Number(value);
        if (type == typeof(double)) return x;
        if (type == typeof(int)) return checked((int)Math.Round(x, MidpointRounding.ToEven));
        if (type == typeof(long)) return checked((long)Math.Round(x, MidpointRounding.ToEven));
        if (type == typeof(decimal)) return (decimal)x;
        throw new InvalidCastException();
    }

    double Number(Value* value) => Convert(value, Kind.Number).Number;

    Value Convert(Value* value, Kind kind)
    {
        Value made;
        return Native.dna_convert(call, value, (uint)kind, &made) == 0 ? made : throw new InvalidCastException();
    }
}
