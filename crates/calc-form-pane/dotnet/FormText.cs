// The JSON text of a form and of what the person does in it (apps/dna-forms/src/wire.rs), for FormPane.cs and for
// the controls in Forms/.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;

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

        /// <summary>A text as JSON.</summary>
        internal static string Text(string text)
        {
            var json = new StringBuilder();
            Write(json, text);
            return json.ToString();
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
}
