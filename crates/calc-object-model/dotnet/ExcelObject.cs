// Excel's objects for a .NET add-in without COM: rebuilt for Linux, or for a browser (dc-4oxcr).
// The classes beside this file are generated from DNA Calc's description of the object model by
// `cargo xtask object-library`. Every member goes through one C API function of DNA Calc, xlDnaObject, which
// crates/calc-object-model/src/addin_calls.rs describes.

using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Dynamic;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

namespace Microsoft.Office.Interop.Excel
{
    /// <summary>An object of the workbook program. It can be used while a command (a macro) of the add-in runs,
    /// on the thread that the macro runs on. A `dynamic` variable first finds the class's own members in C#,
    /// and then asks the workbook program by name, as with COM: `application.Range("A1").Value`.</summary>
    public class ExcelObject : DynamicObject
    {
        const int XlDnaObject = 0x4000 | 0x0D4E;
        static readonly ConcurrentQueue<double> s_unused = new ConcurrentQueue<double>();
        static readonly object[] s_none = new object[0];
        static Func<int, object[], object> s_excel;

        // 0 is the Application.
        readonly double _number;

        // The class of an object that this library has none for, as Office's have here.
        readonly string _kind;

        internal ExcelObject(double number, string kind = null)
        {
            _number = number;
            _kind = kind;
        }

        /// <summary>The name of the object's class in its library: `Range`.</summary>
        internal string Kind => _kind ?? GetType().Name;

#if WINDOWS_COMPATIBILITY
        // Keeps the number while the face of the object is in use.
        readonly ExcelObject _held;

        protected private ExcelObject(ExcelObject held)
        {
            _held = held;
            _number = held._number;
            _kind = held.Kind;
            GC.SuppressFinalize(this);
        }

#endif

        // The number is given back by the next call, because only a macro's own thread can call.
        ~ExcelObject()
        {
            if (_number != 0) s_unused.Enqueue(_number);
        }

        // The command that takes events, and the handlers by the number of the object and the event.
        private protected static string s_eventCommand;
        static readonly Dictionary<(double, string), (ExcelObject Source, Delegate Handlers)> s_handlers =
            new Dictionary<(double, string), (ExcelObject, Delegate)>();

        internal void Listen(string name, Delegate handler)
        {
            if (string.IsNullOrEmpty(s_eventCommand))
                throw new InvalidOperationException("Set Application.EventCommand to a command that calls Application.RaiseEvents before listening to events.");
            bool first = !s_handlers.TryGetValue((_number, name), out var held);
            if (first) Send(_number, name, "listen", new object[] { s_eventCommand });
            // This also keeps the object and its number.
            s_handlers[(_number, name)] = (this, Delegate.Combine(held.Handlers, handler));
        }

        internal void Ignore(string name, Delegate handler)
        {
            if (!s_handlers.TryGetValue((_number, name), out var held)) return;
            Delegate left = Delegate.Remove(held.Handlers, handler);
            if (left != null)
            {
                s_handlers[(_number, name)] = (held.Source, left);
                return;
            }
            Send(_number, name, "listen", new object[] { "" });
            s_handlers.Remove((_number, name));
        }

        internal static void TakeEvents()
        {
            while (true)
            {
                object[,] told = (object[,])s_excel(XlDnaObject, new object[] { 0.0, "", "event", "" });
                if ((string)told[0, 0] != "s") return;
                object[] arguments = new object[told.GetLength(0) - 2];
                for (int i = 0; i < arguments.Length; i++)
                {
                    string type = (string)told[2 + i, 0];
                    arguments[i] = type[0] == 'o' ? Classes.Make(type.Substring(2), (double)told[2 + i, 1]) : Value(type[0], told[2 + i, 1]);
                }
                if (!s_handlers.TryGetValue(((double)told[0, 1], (string)told[1, 0]), out var held)) continue;
                foreach (Delegate handler in held.Handlers.GetInvocationList())
                {
                    // Excel goes on after an exception in a handler too.
#if WINDOWS_COMPATIBILITY
                    try { ComFace.Tell(handler, arguments); }
#else
                    try { handler.DynamicInvoke(arguments); }
#endif
                    catch (System.Reflection.TargetInvocationException why) { Console.Error.WriteLine(why.InnerException); }
                }
                // The last argument of an event that asks whether to go on is `ref bool Cancel`.
                if (((string)told[1, 0]).Contains("Before") && arguments[arguments.Length - 1] is bool cancel)
                    Send(0, "", "cancel", new object[] { cancel });
            }
        }

        internal static void Attach(Func<int, object[], object> excel) =>
            s_excel = excel ?? throw new ArgumentNullException(nameof(excel));

#if WINDOWS_COMPATIBILITY
        internal static object Tell(string text, string title, int buttons) => Send(0, "", "message", new object[] { text, title, buttons });
#endif
        internal object Get(string member, params object[] arguments) => Send(_number, member, "get", arguments);
        internal object Call(string member, params object[] arguments) => Send(_number, member, "call", arguments);
        /// <summary>The last argument is the value.</summary>
        internal void Put(string member, params object[] arguments) => Send(_number, member, "put", arguments);

#if WINDOWS_COMPATIBILITY
        public override bool TryConvert(ConvertBinder binder, out object result)
        {
            result = ComFace.Of(this);
            return binder.Type.IsInstanceOfType(result);
        }

#endif
        public override bool TryGetMember(GetMemberBinder binder, out object result)
        {
            result = Get(binder.Name);
            return true;
        }

        public override bool TrySetMember(SetMemberBinder binder, object value)
        {
            Put(binder.Name, value);
            return true;
        }

        public override bool TryInvokeMember(InvokeMemberBinder binder, object[] arguments, out object result)
        {
            result = null;
            // Only the class knows where an argument given by name belongs.
            if (binder.CallInfo.ArgumentNames.Count > 0) return false;
            result = Call(binder.Name, arguments);
            return true;
        }

        public override bool TryGetIndex(GetIndexBinder binder, object[] indexes, out object result)
        {
            result = Get("Item", indexes);
            return true;
        }

        static object Send(double target, string member, string how, object[] arguments)
        {
            if (s_excel == null)
                throw new InvalidOperationException("Call Application.Connect(XlCall.Excel) before using the object model.");
            GiveBack();
            int count = arguments.Length;
            // Arguments left out at the end are not sent. A property's value stays last, also with some left out.
            if (how != "put")
                while (count > 0 && arguments[count - 1] == Type.Missing) count--;
            object[] operands = new object[4 + count];
            StringBuilder types = new StringBuilder();
            for (int i = 0; i < count; i++)
            {
                if (i > 0) types.Append(' ');
                operands[4 + i] = Encode(arguments[i], types);
            }
            GC.KeepAlive(arguments);
            operands[0] = target;
            operands[1] = member;
            operands[2] = how;
            operands[3] = types.ToString();
            return Decode((object[,])s_excel(XlDnaObject, operands));
        }

        static void GiveBack()
        {
            if (s_unused.IsEmpty) return;
            List<object> operands = new List<object> { 0.0, "", "release", "" };
            while (operands.Count < 200 && s_unused.TryDequeue(out double number)) operands.Add(number);
            s_excel(XlDnaObject, operands.ToArray());
        }

        // A value as a worksheet has it, with the letter that says what it is.
        static object Simple(object value, out char letter)
        {
            letter = 'v';
            switch (value)
            {
                case null: letter = 'n'; return 0.0;
                case string _: case double _: case bool _: return value;
                case DBNull _: letter = 'l'; return 0.0;
                case ErrorWrapper error: letter = 'e'; return (double)(error.ErrorCode & 0xFFFF);
                case DateTime date: letter = 'd'; return date.ToOADate();
                case char character: return character.ToString();
                case Enum constant:
                    int number = Convert.ToInt32(constant, CultureInfo.InvariantCulture);
                    // Excel-DNA's own errors; every other enumeration is one of the object model's.
                    if (constant.GetType().Name == "ExcelError") { letter = 'e'; return 2000.0 + number; }
                    letter = 'i';
                    return (double)number;
                case int _: case short _: case byte _: case ushort _: case sbyte _:
                    letter = 'i';
                    return Convert.ToDouble(value, CultureInfo.InvariantCulture);
                case float _: case decimal _: case long _: case uint _: case ulong _:
                    return Convert.ToDouble(value, CultureInfo.InvariantCulture);
            }
            if (value == Type.Missing) { letter = 'm'; return 0.0; }
#if WINDOWS_COMPATIBILITY
            if (ComFace.Behind(value) is ExcelObject held) { letter = 'o'; return held._number; }
            if (ComFace.Control(value) is string control) { letter = 'k'; return control; }
#else
            if (value is ExcelObject held) { letter = 'o'; return held._number; }
#endif
            switch (value.GetType().Name)
            {
                case "ExcelEmpty": letter = 'n'; return 0.0;
                case "ExcelMissing": letter = 'm'; return 0.0;
            }
            throw new ArgumentException("A value of type " + value.GetType() + " cannot be given to the workbook.");
        }

        static object Encode(object value, StringBuilder types)
        {
            if (!(value is Array array))
            {
                object simple = Simple(value, out char letter);
                types.Append(letter);
                return simple;
            }
            if (array.Rank > 2 || array.Length == 0)
                throw new ArgumentException("An array for the workbook has one or two dimensions, and at least one element.");
            bool flat = array.Rank == 1;
            int top = array.GetLowerBound(0), left = flat ? 0 : array.GetLowerBound(1);
            int rows = flat ? 1 : array.GetLength(0), columns = array.GetLength(flat ? 0 : 1);
            object[,] cells = new object[rows, columns];
            StringBuilder letters = new StringBuilder();
            char last = '\0';
            int run = 0;
            bool plain = true;
            for (int row = 0; row < rows; row++)
                for (int column = 0; column < columns; column++)
                {
                    cells[row, column] = Simple(flat ? array.GetValue(top + column) : array.GetValue(top + row, left + column), out char letter);
                    if (letter == 'o') throw new ArgumentException("An array for the workbook holds values, not objects.");
                    plain &= letter == 'v';
                    if (letter != last && run > 0) { letters.Append(last).Append(run); run = 0; }
                    last = letter;
                    run++;
                }
            if (flat) types.Append('r').Append(top); else types.Append('a').Append(top).Append(',').Append(left);
            if (!plain) types.Append(':').Append(letters).Append(last).Append(run);
            return cells;
        }

        static object Decode(object[,] answer)
        {
            string type = (string)answer[0, 0];
            int colon = type.IndexOf(':');
            string letters = colon < 0 ? "" : type.Substring(colon + 1);
            switch (type[0])
            {
                case 'x':
                    int number = (int)(double)answer[0, 1];
                    // The error as COM gives it: 1004 is 0x800A03EC.
                    throw new COMException((string)answer[1, 1], number > 0 && number < 0x10000 ? unchecked((int)0x800A0000) | number : number);
                case 'o': return Classes.Make(letters, (double)answer[0, 1]);
                case 'r': case 'a': break;
                default: return Value(type[0], answer[0, 1]);
            }
            string[] bounds = type.Substring(1, (colon < 0 ? type.Length : colon) - 1).Split(',');
            int top = int.Parse(bounds[0], CultureInfo.InvariantCulture);
            int rows = answer.GetLength(0) - 1, columns = answer.GetLength(1);
            if (rows == 0) return s_none;
            int at = 0, left = 0;
            char letter = 'v';
            object Next(int row, int column)
            {
                if (left == 0 && at < letters.Length)
                {
                    letter = letters[at++];
                    while (at < letters.Length && char.IsDigit(letters[at])) left = 10 * left + letters[at++] - '0';
                    if (left == 0) left = 1;
                }
                left--;
                return Value(letters.Length == 0 ? 'v' : letter, answer[1 + row, column]);
            }
            if (type[0] == 'r')
            {
                Array vector = top == 0 ? new object[columns] : Array.CreateInstance(typeof(object), new[] { columns }, new[] { top });
                for (int column = 0; column < columns; column++) vector.SetValue(Next(0, column), top + column);
                return vector;
            }
            int first = int.Parse(bounds[1], CultureInfo.InvariantCulture);
            object[,] cells = (object[,])Array.CreateInstance(typeof(object), new[] { rows, columns }, new[] { top, first });
            for (int row = 0; row < rows; row++)
                for (int column = 0; column < columns; column++)
                    cells[top + row, first + column] = Next(row, column);
            return cells;
        }

        static object Value(char letter, object cell)
        {
            switch (letter)
            {
                case 'n': return null;
                case 'l': return DBNull.Value;
                case 'm': return Type.Missing;
                case 'i': return (int)(double)cell;
                case 'd': return DateTime.FromOADate((double)cell);
                case 'c': return long.Parse((string)cell, CultureInfo.InvariantCulture) / 10000m;
                case 'e': return unchecked((int)0x800A0000) | (int)(double)cell;
            }
            switch (cell)
            {
                case string _: case double _: case bool _: return cell;
                // An error, as COM gives it to .NET: #N/A is -2146826246.
                case Enum error: return unchecked((int)0x800A0000) | (2000 + Convert.ToInt32(error, CultureInfo.InvariantCulture));
                default: return null;
            }
        }

        internal static T To<T>(object value)
        {
            if (value is T same) return same;
            if (value == null || value is DBNull) return default(T);
            Type wanted = typeof(T);
            if (wanted.IsEnum) return (T)Enum.ToObject(wanted, Convert.ToInt32(value, CultureInfo.InvariantCulture));
            return (T)Convert.ChangeType(value, wanted, CultureInfo.InvariantCulture);
        }

        // The members a `foreach` visits: a collection's items, or a range's cells, area by area.
        internal IEnumerator<object> Items()
        {
            if (Kind == "Range")
            {
                ExcelObject areas = (ExcelObject)Get("Areas");
                for (int area = 1, areaCount = To<int>(areas.Get("Count")); area <= areaCount; area++)
                {
                    ExcelObject one = (ExcelObject)areas.Get("Item", area);
                    for (int cell = 1, count = To<int>(one.Get("Count")); cell <= count; cell++) yield return one.Get("Item", cell);
                }
                yield break;
            }
            for (int item = 1, count = To<int>(Get("Count")); item <= count; item++) yield return Get("Item", item);
        }
    }
}
