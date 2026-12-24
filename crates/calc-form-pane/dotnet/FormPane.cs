// A form of CalcForms in a task pane, for an Excel-DNA add-in. The same source shows it
//  - in Excel for Windows, in a custom task pane, by CalcFormsPane.dll (this folder's crate) beside the add-in;
//  - in DNA Calc, on each system it runs on, by the C API function xlDnaPane (DnaPane.cs).
// Derive a class from FormPane, draw the form from its fields, and change them when the person does something:
// what Draw gives is what the pane shows. calc-form-pane/dotnet/OrderPane is an example.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using ExcelDna.Integration;

namespace DnaCalc.Forms
{
    /// <summary>What the person did.</summary>
    public sealed class FormEvent
    {
        /// <summary>"changed", "pressed", "stepped", "opened" or "resized".</summary>
        public string Kind { get; internal set; }
        /// <summary>The control's id.</summary>
        public string Id { get; internal set; } = "";
        /// <summary>The new text of a field or a combo box.</summary>
        public string Text { get; internal set; } = "";
        /// <summary>Whether a check box, a toggle or a choice is on; for "stepped", whether it went up.</summary>
        public bool On { get; internal set; }
        /// <summary>The chosen rows of a list, a drop-down or tabs, from 0; for "opened", the row.</summary>
        public int[] Rows { get; internal set; } = new int[0];
        public int Row => Rows.Length > 0 ? Rows[0] : -1;
        internal double Width, Height;

        // The form's library writes these texts, always flat and with the same few members.
        internal static FormEvent Read(string json)
        {
            var read = new FormEvent();
            int at = 1;
            while (at < json.Length && json[at] == '"')
            {
                string name = ReadText(json, ref at);
                at++;
                if (json[at] == '"')
                {
                    string text = ReadText(json, ref at);
                    if (name == "event") read.Kind = text;
                    else if (name == "id") read.Id = text;
                    else read.Text = text;
                }
                else
                {
                    int end = json[at] == '[' ? json.IndexOf(']', at) + 1 : json.IndexOfAny(new[] { ',', '}' }, at);
                    string word = json.Substring(at, end - at);
                    at = end;
                    if (name == "width") read.Width = Number(word);
                    else if (name == "height") read.Height = Number(word);
                    else if (word == "true" || word == "false" || word == "null") read.On = word == "true";
                    else read.Rows = word.Trim('[', ']').Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries).Select(row => (int)Number(row)).ToArray();
                }
                at++;
            }
            return read;
        }

        static double Number(string word) => double.Parse(word, CultureInfo.InvariantCulture);

        internal static string ReadText(string json, ref int at)
        {
            var text = new StringBuilder();
            for (at++; json[at] != '"'; at++)
            {
                if (json[at] != '\\') { text.Append(json[at]); continue; }
                switch (json[++at])
                {
                    case 'n': text.Append('\n'); break;
                    case 'r': text.Append('\r'); break;
                    case 't': text.Append('\t'); break;
                    case 'b': text.Append('\b'); break;
                    case 'f': text.Append('\f'); break;
                    case 'u': text.Append((char)Convert.ToInt32(json.Substring(at + 1, 4), 16)); at += 4; break;
                    default: text.Append(json[at]); break;
                }
            }
            at++;
            return text.ToString();
        }
    }

    /// <summary>A form that is being drawn. Places are in points from the form's left upper corner.</summary>
    public sealed class FormDrawing
    {
        readonly StringBuilder _controls = new StringBuilder();
        public double Width { get; internal set; }
        /// <summary>How much the pane shows without scrolling. The form can be higher.</summary>
        public double Height { get; set; }
        internal double Lowest { get; private set; }

        public void Label(string id, string caption, double x, double y, double w, double h, bool bold = false, bool wrap = false) =>
            Add("label", id, x, y, w, h, ("caption", caption), ("bold", bold), ("wrap", wrap));
        public void Field(string id, string text, double x, double y, double w, double h, bool lines = false, bool enabled = true) =>
            Add("text", id, x, y, w, h, ("value", text), ("lines", lines), ("enabled", enabled));
        public void Button(string id, string caption, double x, double y, double w, double h, bool isDefault = false, bool enabled = true) =>
            Add("button", id, x, y, w, h, ("caption", caption), ("default", isDefault), ("enabled", enabled));
        public void Check(string id, string caption, bool on, double x, double y, double w, double h, bool enabled = true) =>
            Add("check", id, x, y, w, h, ("caption", caption), ("value", on), ("enabled", enabled));
        public void Drop(string id, IEnumerable<string> items, int row, double x, double y, double w, double h, bool enabled = true) =>
            Add("drop", id, x, y, w, h, ("items", items), ("value", row < 0 ? null : (object)row), ("enabled", enabled));
        /// <summary>A list with columns as wide as `columns` says, in points.</summary>
        public void List(string id, double[] columns, IEnumerable<string[]> rows, int row, double x, double y, double w, double h) =>
            Add("list", id, x, y, w, h, ("columns", columns), ("items", rows), ("value", row < 0 ? null : (object)row));

        /// <summary>Any control that apps/dna-forms/src/wire.rs reads, with its own members.</summary>
        public void Add(string kind, string id, double x, double y, double w, double h, params (string Name, object Value)[] members)
        {
            Lowest = Math.Max(Lowest, y + h);
            if (_controls.Length > 0) _controls.Append(',');
            _controls.Append("{\"kind\":");
            Write(_controls, kind);
            _controls.Append(",\"id\":");
            Write(_controls, id);
            _controls.Append(",\"place\":");
            Write(_controls, new[] { x, y, w, h });
            foreach (var member in members)
            {
                _controls.Append(',');
                Write(_controls, member.Name);
                _controls.Append(':');
                Write(_controls, member.Value);
            }
            _controls.Append('}');
        }

        internal string Finish(string title)
        {
            var form = new StringBuilder("{\"title\":");
            Write(form, title);
            form.Append(FormattableString.Invariant($",\"width\":{Width:R},\"height\":{Height:R},\"controls\":["));
            return form.Append(_controls).Append("]}").ToString();
        }

        static void Write(StringBuilder to, object value)
        {
            switch (value)
            {
                case null: to.Append("null"); break;
                case bool flag: to.Append(flag ? "true" : "false"); break;
                case string text:
                    to.Append('"');
                    foreach (char c in text)
                    {
                        if (c == '"' || c == '\\') to.Append('\\').Append(c);
                        else if (c < ' ') to.Append("\\u").Append(((int)c).ToString("x4"));
                        else to.Append(c);
                    }
                    to.Append('"');
                    break;
                case System.Collections.IEnumerable items:
                    to.Append('[');
                    int count = 0;
                    foreach (object item in items)
                    {
                        if (count++ > 0) to.Append(',');
                        Write(to, item);
                    }
                    to.Append(']');
                    break;
                default: to.Append(Convert.ToString(value, CultureInfo.InvariantCulture)); break;
            }
        }
    }

    /// <summary>A task pane that shows a form.</summary>
    public abstract class FormPane
    {
        static readonly Dictionary<string, FormPane> s_open = new Dictionary<string, FormPane>();
        readonly string _name, _title;
        double _width = 220, _height = 400;
        Host _host;

        /// <param name="name">Tells the panes of one add-in apart.</param>
        protected FormPane(string name, string title)
        {
            _name = name;
            _title = title;
        }

        /// <summary>Whether the pane is on the screen.</summary>
        public bool IsOpen => _host != null && _host.IsOpen;

        /// <summary>Draw the form as it is now. It is asked for after each event.</summary>
        protected abstract void Draw(FormDrawing form);

        /// <summary>The person did something. In DNA Calc this runs as a command of the add-in. In Excel it doesn't,
        /// so what changes the workbook goes through <see cref="InCommand"/>.</summary>
        protected abstract void Happened(FormEvent what);

        /// <summary>Show the pane, or show it anew after something else has changed. Call it from a command.</summary>
        public void Show()
        {
            if (_host == null) _host = DnaPane.IsThere() ? new DnaCalcHost(this) : NewExcelHost();
            s_open[_name] = this;
            var form = new FormDrawing { Width = _width, Height = _height };
            Draw(form);
            _host.Show(form.Finish(_title));
        }

        /// <summary>How high the form is when the pane gives it no room to fill.</summary>
        double NeededHeight()
        {
            var form = new FormDrawing { Width = _width };
            Draw(form);
            return Math.Max(form.Height, form.Lowest);
        }

        public void Close()
        {
            _host?.Close();
            _host = null;
            s_open.Remove(_name);
        }

        /// <summary>The person has closed the pane. <see cref="Show"/> opens it again.</summary>
        protected virtual void Closed() { }

        /// <summary>Do something to the workbook, which the C API and the object model allow in commands only. The
        /// pane is shown anew afterwards.</summary>
        protected void InCommand(Action change)
        {
            if (_host is DnaCalcHost) change();
            else ExcelAsyncUtil.QueueAsMacro(() => { change(); if (_host != null) Show(); });
        }

        /// <summary>DNA Calc runs this command after each thing the person does in a pane.</summary>
        [ExcelCommand(Name = DnaCalcHost.Command)]
        public static void FormPaneEvent()
        {
            foreach (FormPane pane in s_open.Values.ToArray()) (pane._host as DnaCalcHost)?.TakeEvents();
        }

        void Take(string json)
        {
            FormEvent what = FormEvent.Read(json);
            if (what.Kind == "closed")
            {
                _host = null;
                s_open.Remove(_name);
                Closed();
            }
            else if (what.Kind == "resized")
            {
                _width = what.Width;
                _height = what.Height;
            }
            else Happened(what);
        }

        abstract class Host
        {
            public abstract void Show(string form);
            public abstract void Close();
            public virtual bool IsOpen => true;
        }

        sealed class DnaCalcHost : Host
        {
            internal const string Command = "_FORM.PANE.EVENT";
            readonly FormPane _pane;

            internal DnaCalcHost(FormPane pane) => _pane = pane;

            public override void Show(string form) => DnaPane.Show(_pane._name, _pane._title, form, Command);

            public override void Close() => DnaPane.Show(_pane._name, "", "", "");

            internal void TakeEvents()
            {
                bool any = false;
                while (DnaPane.NextEvent(_pane._name) is string json)
                {
                    any = true;
                    _pane.Take(json);
                }
                if (any && _pane._host == this) _pane.Show();
            }
        }

#if NETFRAMEWORK || WINDOWS
        Host NewExcelHost() => new ExcelHost(this);

        sealed class ExcelHost : Host
        {
            const string Library = "CalcFormsPane.dll";

            [UnmanagedFunctionPointer(CallingConvention.StdCall)]
            delegate void Told(IntPtr context, [MarshalAs(UnmanagedType.LPWStr)] string json);
            [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
            static extern IntPtr LoadLibraryW(string path);
            [DllImport(Library)]
            static extern int CalcFormsPaneCreate(Told told, IntPtr context, out IntPtr control);
            [DllImport(Library, CharSet = CharSet.Unicode)]
            static extern int CalcFormsPaneShow(IntPtr control, string form, [MarshalAs(UnmanagedType.BStr)] out string why);

            readonly FormPane _pane;
            // Excel's thread calls it as long as the control lives.
            readonly Told _told;
            readonly IntPtr _control;
            ExcelDna.Integration.CustomUI.CustomTaskPane _taskPane;
            bool _making;

            internal ExcelHost(FormPane pane)
            {
                _pane = pane;
                _told = (_, json) => Hear(json);
                string path = Path.Combine(Path.GetDirectoryName(ExcelDnaUtil.XllPath), IntPtr.Size == 8 ? "x64" : "x86", Library);
                if (LoadLibraryW(path) == IntPtr.Zero)
                    throw new DllNotFoundException($"{path} can't be loaded: {new System.ComponentModel.Win32Exception().Message}");
                Marshal.ThrowExceptionForHR(CalcFormsPaneCreate(_told, IntPtr.Zero, out _control));
            }

            public override void Show(string form)
            {
                if (CalcFormsPaneShow(_control, form, out string why) != 0) throw new InvalidOperationException(why);
                // The control hears its size, and is shown anew for it, while Excel is still making the pane.
                if (_making) return;
                if (_taskPane == null)
                {
                    _making = true;
                    object control = Marshal.GetObjectForIUnknown(_control);
                    _taskPane = ExcelDna.Integration.CustomUI.CustomTaskPaneFactory.CreateCustomTaskPane(control, _pane._title);
                    _making = false;
                    _taskPane.Width = OpenWidth;
                    // Excel hides a pane that the person closes.
                    _taskPane.VisibleStateChange += pane => { if (!pane.Visible) _pane.Closed(); };
                    // Excel floats a pane too small for most forms. The size can't change while Excel tells of it.
                    _taskPane.DockPositionStateChange += _ => ExcelAsyncUtil.QueueAsMacro(FitFloating);
                }
                if (!_taskPane.Visible) _taskPane.Visible = true;
            }

            // The task pane counts in pixels of 1/96 inch, with its title and borders.
            const int OpenWidth = 300, Title = 45, Highest = 700;

            void FitFloating()
            {
                if (_taskPane == null || _taskPane.DockPosition != ExcelDna.Integration.CustomUI.MsoCTPDockPosition.msoCTPDockPositionFloating) return;
                if (_taskPane.Width < OpenWidth) _taskPane.Width = OpenWidth;
                int height = Math.Min(Highest, (int)(_pane.NeededHeight() * 96 / 72) + Title);
                if (_taskPane.Height < height) _taskPane.Height = height;
            }

            public override bool IsOpen => _taskPane != null && _taskPane.Visible;

            public override void Close()
            {
                _taskPane?.Delete();
                _taskPane = null;
                Marshal.Release(_control);
            }

            void Hear(string json)
            {
                // An exception may not leave through the control's code.
                try
                {
                    _pane.Take(json);
                    if (_pane._host == this && (_making || IsOpen)) _pane.Show();
                }
                catch (Exception why) { System.Diagnostics.Trace.TraceError(why.ToString()); }
            }
        }
#else
        static Host NewExcelHost() => throw new PlatformNotSupportedException("This program shows no task panes of add-ins.");
#endif
    }
}
