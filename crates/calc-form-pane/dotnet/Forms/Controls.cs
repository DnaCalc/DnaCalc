// The plain controls, the containers and what a Designer file adds to them.

using System.Collections.Generic;
using System.ComponentModel;
using System.Drawing;
using System.Globalization;
using System.Linq;
using DnaCalc.Forms;

namespace System.Windows.Forms
{
    public class Label : Control
    {
        public ContentAlignment TextAlign { get; set; } = ContentAlignment.TopLeft;
        public BorderStyle BorderStyle { get; set; }
        public FlatStyle FlatStyle { get; set; }
        public Image Image { get; set; }
        public ContentAlignment ImageAlign { get; set; }
        public bool UseMnemonic { get; set; } = true;
        public bool UseCompatibleTextRendering { get; set; }
        public bool AutoEllipsis { get; set; }
        protected override Size DefaultSize => new Size(100, 23);

        public override Size PreferredSize
        {
            get
            {
                Size text = FormWriter.MeasureLines(Text, Font.Bold);
                return new Size(Math.Max(text.Width, 1), Math.Max(text.Height, 13));
            }
        }

        protected internal override void Draw(FormWriter form)
        {
            var caption = UseMnemonic ? FormWriter.Caption(Text) : new[] { ("caption", (object)Text) };
            form.Add("label", "", ClientRectangle, caption.Append(("wrap", !AutoSize || Text.Contains('\n'))).ToArray());
        }
    }

    /// <summary>A button, since a text can't be clicked.</summary>
    public class LinkLabel : Label
    {
        public event LinkLabelLinkClickedEventHandler LinkClicked;
        public Color LinkColor { get; set; }
        public Color ActiveLinkColor { get; set; }
        public Color VisitedLinkColor { get; set; }
        public bool LinkVisited { get; set; }
        public override Size PreferredSize => base.PreferredSize + new Size(10, 6);
        protected internal override void Draw(FormWriter form) => form.Add("button", "", ClientRectangle, FormWriter.Caption(Text));
        protected internal override void Happened(FormEvent what) => LinkClicked?.Invoke(this, new LinkLabelLinkClickedEventArgs());
    }

    public abstract class ButtonBase : Control
    {
        public bool UseVisualStyleBackColor { get; set; }
        public bool UseMnemonic { get; set; } = true;
        public bool UseCompatibleTextRendering { get; set; }
        public bool AutoEllipsis { get; set; }
        public virtual ContentAlignment TextAlign { get; set; } = ContentAlignment.MiddleCenter;
        public Image Image { get; set; }
        public ContentAlignment ImageAlign { get; set; }
        public ImageList ImageList { get; set; }
        public int ImageIndex { get; set; } = -1;
        public string ImageKey { get; set; } = "";
        public TextImageRelation TextImageRelation { get; set; }
        public FlatStyle FlatStyle { get; set; }
        public AutoSizeMode AutoSizeMode { get; set; }

        /// <summary>The Designer gives a check box 17 pixels, which cuts letters such as y off in the program's font.</summary>
        private protected Rectangle Line => Height >= 20 ? ClientRectangle : new Rectangle(0, (Height - 20) / 2, Width, 20);

        public event EventHandler Click;
        protected virtual void OnClick(EventArgs e) => Click?.Invoke(this, e);
    }

    public class Button : ButtonBase, IButtonControl
    {
        protected override Size DefaultSize => new Size(75, 23);
        public DialogResult DialogResult { get; set; }
        public void NotifyDefault(bool value) { }
        public override Size PreferredSize
        {
            get
            {
                Size text = FormWriter.MeasureLines(Text, Font.Bold);
                return new Size(Math.Max(Width, text.Width + 12), Math.Max(Height, text.Height + 8));
            }
        }

        public void PerformClick()
        {
            if (Enabled) OnClick(EventArgs.Empty);
        }

        protected override void OnClick(EventArgs e)
        {
            // The handler can still take the answer back.
            Form form = FindForm();
            if (form != null && DialogResult != DialogResult.None && form.Modal) form.Answer(DialogResult, () => base.OnClick(e));
            else base.OnClick(e);
        }

        protected internal override void Draw(FormWriter form) =>
            form.Add("button", "", ClientRectangle, FormWriter.Caption(Text).Append(("default", ReferenceEquals(FindForm()?.AcceptButton, this))).ToArray());
        protected internal override void Happened(FormEvent what) => PerformClick();
    }

    public class CheckBox : ButtonBase
    {
        CheckState _state;
        protected override Size DefaultSize => new Size(104, 24);
        public ContentAlignment CheckAlign { get; set; } = ContentAlignment.MiddleLeft;
        public bool AutoCheck { get; set; } = true;
        /// <summary>The person sees a third state as a cleared box.</summary>
        public bool ThreeState { get; set; }
        public override Size PreferredSize => FormWriter.MeasureLines(Text, Font.Bold) + new Size(20, 4);

        public bool Checked { get => _state != CheckState.Unchecked; set => CheckState = value ? CheckState.Checked : CheckState.Unchecked; }
        public CheckState CheckState
        {
            get => _state;
            set
            {
                if (value == _state) return;
                bool before = Checked;
                _state = value;
                if (before != Checked) CheckedChanged?.Invoke(this, EventArgs.Empty);
                CheckStateChanged?.Invoke(this, EventArgs.Empty);
                Changed();
            }
        }

        public event EventHandler CheckedChanged;
        public event EventHandler CheckStateChanged;

        protected internal override void Draw(FormWriter form) =>
            form.Add("check", "", Line, FormWriter.Caption(Text).Append(("value", _state == CheckState.Checked)).ToArray());
        protected internal override void Happened(FormEvent what)
        {
            if (AutoCheck) Checked = what.On;
            OnClick(EventArgs.Empty);
        }
    }

    public class RadioButton : ButtonBase
    {
        bool _checked;
        protected override Size DefaultSize => new Size(104, 24);
        public ContentAlignment CheckAlign { get; set; } = ContentAlignment.MiddleLeft;
        public bool AutoCheck { get; set; } = true;
        public override Size PreferredSize => FormWriter.MeasureLines(Text, Font.Bold) + new Size(20, 4);

        public bool Checked
        {
            get => _checked;
            set
            {
                if (value == _checked) return;
                _checked = value;
                if (value && AutoCheck && Parent != null)
                    foreach (RadioButton other in Parent.Controls.OfType<RadioButton>()) if (other != this && other.AutoCheck) other.Checked = false;
                CheckedChanged?.Invoke(this, EventArgs.Empty);
                Changed();
            }
        }

        public event EventHandler CheckedChanged;

        protected internal override void Draw(FormWriter form) =>
            form.Add("choice", "", Line, FormWriter.Caption(Text).Concat(new[] { ("group", (object)("in " + (Parent?.WireId ?? ""))), ("value", _checked) }).ToArray());
        protected internal override void Happened(FormEvent what)
        {
            if (!what.On) return;
            Checked = true;
            OnClick(EventArgs.Empty);
        }
    }

    public class TextBox : Control
    {
        protected override Size DefaultSize => new Size(100, 23);
        public bool Multiline { get; set; }
        public bool ReadOnly { get => _readOnly; set { _readOnly = value; Changed(); } }
        bool _readOnly;
        public char PasswordChar { get; set; }
        public bool UseSystemPasswordChar { get; set; }
        public int MaxLength { get; set; } = 32767;
        public bool AcceptsReturn { get; set; }
        public bool AcceptsTab { get; set; }
        public bool WordWrap { get; set; } = true;
        public bool HideSelection { get; set; } = true;
        public ScrollBars ScrollBars { get; set; }
        public BorderStyle BorderStyle { get; set; } = BorderStyle.Fixed3D;
        public HorizontalAlignment TextAlign { get; set; }
        public CharacterCasing CharacterCasing { get; set; }
        /// <summary>Shown when the pointer rests on the box.</summary>
        public string PlaceholderText { get; set; } = "";
        public bool Modified { get; set; }
        public int TextLength => Text.Length;

        public string[] Lines
        {
            get => Text.Replace("\r\n", "\n").Split('\n');
            set => Text = string.Join(Environment.NewLine, value);
        }

        public void AppendText(string text) => Text += text;
        public void Clear() => Text = "";

        protected internal override void Draw(FormWriter form)
        {
            var members = new List<(string, object)>
            {
                ("value", Text.Replace("\r\n", "\n")), ("lines", Multiline), ("locked", ReadOnly),
                ("secret", PasswordChar != 0 || UseSystemPasswordChar),
            };
            if (MaxLength > 0 && MaxLength < 32767) members.Add(("most", MaxLength));
            if (PlaceholderText != "" && Tip == "") members.Add(("tip", PlaceholderText));
            form.Add("text", "", ClientRectangle, members.ToArray());
        }

        protected internal override void Happened(FormEvent what)
        {
            string text = what.Text.Replace("\r\n", "\n").Replace("\n", Environment.NewLine);
            if (CharacterCasing == CharacterCasing.Upper) text = text.ToUpper(CultureInfo.CurrentCulture);
            if (CharacterCasing == CharacterCasing.Lower) text = text.ToLower(CultureInfo.CurrentCulture);
            Modified = true;
            Text = text;
        }
    }

    /// <summary>A text field with two arrows beside it.</summary>
    public abstract class UpDownBase : Control, ISupportInitialize
    {
        const int Arrows = 17;
        public bool ReadOnly { get; set; }
        public BorderStyle BorderStyle { get; set; }
        public HorizontalAlignment TextAlign { get; set; }
        public LeftRightAlignment UpDownAlign { get; set; }
        protected override Size DefaultSize => new Size(120, 23);
        public void BeginInit() { }
        public void EndInit() { }

        // What the person has typed, until something else gives the value.
        private protected string Typed;
        private protected abstract string Written { get; }
        private protected abstract void Take(string text);
        private protected abstract void Step(bool up);
        public void UpButton() => Step(true);
        public void DownButton() => Step(false);

        protected internal override void Draw(FormWriter form)
        {
            form.Add("text", "", new Rectangle(0, 0, Width - Arrows, Height), ("value", Typed ?? Written), ("locked", ReadOnly));
            form.Add("spin", "arrows", new Rectangle(Width - Arrows, 0, Arrows, Height));
        }

        protected internal override void Happened(FormEvent what)
        {
            if (what.Kind == "stepped")
            {
                Typed = null;
                Step(what.On);
            }
            else
            {
                Take(what.Text);
                Typed = what.Text;
            }
            Changed();
        }
    }

    public class NumericUpDown : UpDownBase
    {
        decimal _value, _least, _most = 100;
        public decimal Increment { get; set; } = 1;
        public int DecimalPlaces { get; set; }
        public bool ThousandsSeparator { get; set; }
        public decimal Minimum { get => _least; set { _least = value; _most = Math.Max(_most, value); Value = Within(_value); } }
        public decimal Maximum { get => _most; set { _most = value; _least = Math.Min(_least, value); Value = Within(_value); } }

        /// <summary>The number. A typed one counts from its first key on, and one that is out of bounds as the nearest bound.</summary>
        public decimal Value
        {
            get => _value;
            set
            {
                if (value < _least || value > _most) throw new ArgumentOutOfRangeException(nameof(value), value, $"The value lies between {_least} and {_most}.");
                Typed = null;
                if (value == _value) return;
                _value = value;
                ValueChanged?.Invoke(this, EventArgs.Empty);
                Changed();
            }
        }

        public event EventHandler ValueChanged;
        public override string Text { get => Typed ?? Written; set { Take(value); Typed = null; } }
        decimal Within(decimal value) => Math.Min(_most, Math.Max(_least, value));
        private protected override string Written => _value.ToString((ThousandsSeparator ? "N" : "F") + DecimalPlaces, CultureInfo.CurrentCulture);
        private protected override void Step(bool up) => Value = Within(_value + (up ? Increment : -Increment));
        private protected override void Take(string text)
        {
            if (decimal.TryParse(text, NumberStyles.Number, CultureInfo.CurrentCulture, out decimal value)) Value = Within(Math.Round(value, DecimalPlaces));
        }
    }

    /// <summary>A date as a text. The arrows go one day on or back.</summary>
    public class DateTimePicker : UpDownBase
    {
        DateTime _value = DateTime.Now;
        public DateTimePickerFormat Format { get; set; } = DateTimePickerFormat.Long;
        public string CustomFormat { get; set; }
        public bool ShowUpDown { get; set; }
        public DateTime MinDate { get; set; } = new DateTime(1753, 1, 1);
        public DateTime MaxDate { get; set; } = new DateTime(9998, 12, 31);

        public DateTime Value
        {
            get => _value;
            set
            {
                if (value < MinDate || value > MaxDate) throw new ArgumentOutOfRangeException(nameof(value), value, $"The date lies between {MinDate:d} and {MaxDate:d}.");
                Typed = null;
                if (value == _value) return;
                _value = value;
                ValueChanged?.Invoke(this, EventArgs.Empty);
                Changed();
            }
        }

        public event EventHandler ValueChanged;
        public override string Text { get => Typed ?? Written; set { Take(value); Typed = null; } }
        private protected override string Written => Format == DateTimePickerFormat.Custom && CustomFormat != null
            ? _value.ToString(CustomFormat, CultureInfo.CurrentCulture)
            : _value.ToString(Format == DateTimePickerFormat.Long ? "D" : Format == DateTimePickerFormat.Time ? "T" : "d", CultureInfo.CurrentCulture);
        private protected override void Step(bool up)
        {
            DateTime next = _value.AddDays(up ? 1 : -1);
            if (next >= MinDate && next <= MaxDate) Value = next;
        }
        private protected override void Take(string text)
        {
            if (DateTime.TryParse(text, CultureInfo.CurrentCulture, DateTimeStyles.None, out DateTime value) && value >= MinDate && value <= MaxDate) Value = value;
        }
    }

    /// <summary>Shows how far it is as a text.</summary>
    public class ProgressBar : Control
    {
        int _value;
        public int Minimum { get; set; }
        public int Maximum { get; set; } = 100;
        public int Step { get; set; } = 10;
        public int Value { get => _value; set { _value = Math.Min(Maximum, Math.Max(Minimum, value)); Changed(); } }
        public void PerformStep() => Value += Step;
        public void Increment(int value) => Value += value;
        protected internal override void Draw(FormWriter form) =>
            form.Add("label", "", ClientRectangle, ("caption", $"{(Maximum > Minimum ? 100L * (_value - Minimum) / (Maximum - Minimum) : 0)} %"));
    }

    /// <summary>Keeps its room. The picture is not shown.</summary>
    public class PictureBox : Control, ISupportInitialize
    {
        protected override Size DefaultSize => new Size(100, 50);
        public Image Image { get; set; }
        public Image InitialImage { get; set; }
        public Image ErrorImage { get; set; }
        public PictureBoxSizeMode SizeMode { get; set; }
        public BorderStyle BorderStyle { get; set; }
        public void BeginInit() { }
        public void EndInit() { }
    }

    public sealed class ImageListStreamer { }

    /// <summary>Pictures for other controls. They are kept and not shown.</summary>
    public class ImageList : Component
    {
        public ImageList() { }
        public ImageList(IContainer container) => container.Add(this);
        public ImageListStreamer ImageStream { get; set; }
        public Color TransparentColor { get; set; }
        public ColorDepth ColorDepth { get; set; }
        public Size ImageSize { get; set; } = new Size(16, 16);
        public ImageCollection Images { get; } = new ImageCollection();

        public sealed class ImageCollection
        {
            readonly List<(string Key, Image Image)> _images = new List<(string, Image)>();
            public int Count => _images.Count;
            public void Add(Image value) => _images.Add(("", value));
            public void Add(string key, Image image) => _images.Add((key, image));
            public void SetKeyName(int index, string name) { }
            public void Clear() => _images.Clear();
        }
    }

    // Containers

    public class Panel : Control
    {
        protected override Size DefaultSize => new Size(200, 100);
        public BorderStyle BorderStyle { get; set; }
        public bool AutoScroll { get; set; }
        public Size AutoScrollMinSize { get; set; }
        public AutoSizeMode AutoSizeMode { get; set; }
        public override bool AutoSize { get => false; set { } }
    }

    public class GroupBox : Control
    {
        protected override Size DefaultSize => new Size(200, 100);
        public FlatStyle FlatStyle { get; set; }
        public AutoSizeMode AutoSizeMode { get; set; }
        public override bool AutoSize { get => false; set { } }
        internal override bool IsBox => true;
        public override Rectangle DisplayRectangle =>
            new Rectangle(3 + Padding.Left, 16 + Padding.Top, Math.Max(0, Width - 6 - Padding.Horizontal), Math.Max(0, Height - 19 - Padding.Vertical));
        protected internal override void Draw(FormWriter form) => form.Add("group", "", ClientRectangle, FormWriter.Caption(Text));
    }

    public class SplitterPanel : Panel { }

    /// <summary>Two panels side by side or one above the other. The person can't move the line between them.</summary>
    public class SplitContainer : ContainerControl, ISupportInitialize
    {
        int _distance = 50;
        public SplitContainer()
        {
            Controls.Add(Panel1);
            Controls.Add(Panel2);
        }

        protected override Size DefaultSize => new Size(150, 100);
        public SplitterPanel Panel1 { get; } = new SplitterPanel();
        public SplitterPanel Panel2 { get; } = new SplitterPanel { TabIndex = 1 };
        public Orientation Orientation { get; set; } = Orientation.Vertical;
        public int SplitterDistance { get => _distance; set { _distance = value; LayChildren(); Changed(); } }
        public int SplitterWidth { get; set; } = 4;
        public int Panel1MinSize { get; set; } = 25;
        public int Panel2MinSize { get; set; } = 25;
        public bool IsSplitterFixed { get; set; }
        public bool Panel1Collapsed { get => !Panel1.IsShown; set { Panel1.Visible = !value; Changed(); } }
        public bool Panel2Collapsed { get => !Panel2.IsShown; set { Panel2.Visible = !value; Changed(); } }
        public BorderStyle BorderStyle { get; set; }
        public void BeginInit() { }
        public void EndInit() { }

        internal override void LayChildren()
        {
            if (Panel1Collapsed || Panel2Collapsed)
            {
                (Panel1Collapsed ? Panel2 : Panel1).Lay(ClientRectangle);
                return;
            }
            int second = _distance + SplitterWidth;
            bool beside = Orientation == Orientation.Vertical;
            Panel1.Lay(beside ? new Rectangle(0, 0, _distance, Height) : new Rectangle(0, 0, Width, _distance));
            Panel2.Lay(beside ? new Rectangle(second, 0, Width - second, Height) : new Rectangle(0, second, Width, Height - second));
        }
    }

    public class FlowLayoutPanel : Panel
    {
        readonly HashSet<Control> _breaks = new HashSet<Control>();
        public FlowDirection FlowDirection { get; set; }
        public bool WrapContents { get; set; } = true;
        public void SetFlowBreak(Control control, bool value) { if (value) _breaks.Add(control); else _breaks.Remove(control); }

        internal override void LayChildren()
        {
            Rectangle room = DisplayRectangle;
            bool down = FlowDirection == FlowDirection.TopDown || FlowDirection == FlowDirection.BottomUp;
            bool back = FlowDirection == FlowDirection.RightToLeft || FlowDirection == FlowDirection.BottomUp;
            int length = down ? room.Height : room.Width;
            // How far along the line, where the line is, and how thick it is.
            int along = 0, across = 0, thick = 0;
            foreach (Control child in Controls)
            {
                if (!child.IsShown) continue;
                Size size = child.AutoSize ? child.PreferredSize : child.Size;
                int own = down ? size.Height + child.Margin.Vertical : size.Width + child.Margin.Horizontal;
                if (WrapContents && along > 0 && along + own > length) (along, across, thick) = (0, across + thick, 0);
                int at = back ? length - along - own : along;
                child.Lay(new Rectangle(new Point(room.X + child.Margin.Left + (down ? across : at), room.Y + child.Margin.Top + (down ? at : across)), size));
                along += own;
                thick = Math.Max(thick, down ? size.Width + child.Margin.Horizontal : size.Height + child.Margin.Vertical);
                if (_breaks.Contains(child)) (along, across, thick) = (0, across + thick, 0);
            }
        }
    }

    public abstract class TableLayoutStyle
    {
        public SizeType SizeType { get; set; }
        internal float Amount;
    }

    public class ColumnStyle : TableLayoutStyle
    {
        public ColumnStyle() { }
        public ColumnStyle(SizeType sizeType, float width = 0) => (SizeType, Amount) = (sizeType, width);
        public float Width { get => Amount; set => Amount = value; }
    }

    public class RowStyle : TableLayoutStyle
    {
        public RowStyle() { }
        public RowStyle(SizeType sizeType, float height = 0) => (SizeType, Amount) = (sizeType, height);
        public float Height { get => Amount; set => Amount = value; }
    }

    public class TableLayoutControlCollection : Control.ControlCollection
    {
        readonly TableLayoutPanel _panel;
        internal TableLayoutControlCollection(TableLayoutPanel panel) : base(panel) => _panel = panel;
        public void Add(Control control, int column, int row)
        {
            Add(control);
            _panel.SetCellPosition(control, column, row);
        }
    }

    public class TableLayoutPanel : Panel
    {
        readonly Dictionary<Control, (int Column, int Row)> _cells = new Dictionary<Control, (int, int)>();
        readonly Dictionary<Control, (int Columns, int Rows)> _spans = new Dictionary<Control, (int, int)>();
        private protected override ControlCollection CreateControls() => new TableLayoutControlCollection(this);
        public new TableLayoutControlCollection Controls => (TableLayoutControlCollection)base.Controls;
        public int ColumnCount { get; set; }
        public int RowCount { get; set; }
        public List<ColumnStyle> ColumnStyles { get; } = new List<ColumnStyle>();
        public List<RowStyle> RowStyles { get; } = new List<RowStyle>();

        internal void SetCellPosition(Control control, int column, int row) => _cells[control] = (column, row);
        (int Columns, int Rows) Span(Control control) => _spans.TryGetValue(control, out var span) ? span : (1, 1);
        public void SetColumn(Control control, int column) => _cells[control] = (column, _cells.TryGetValue(control, out var cell) ? cell.Row : 0);
        public void SetRow(Control control, int row) => _cells[control] = (_cells.TryGetValue(control, out var cell) ? cell.Column : 0, row);
        public void SetColumnSpan(Control control, int value) => _spans[control] = (value, Span(control).Rows);
        public void SetRowSpan(Control control, int value) => _spans[control] = (Span(control).Columns, value);

        internal override void LayChildren()
        {
            // A control without a cell of its own takes the next free one.
            var taken = new HashSet<(int, int)>();
            var cells = new Dictionary<Control, (int Column, int Row)>();
            int columns = Math.Max(1, ColumnCount), next = 0;
            void Take(Control child, (int Column, int Row) cell)
            {
                cells[child] = cell;
                for (int c = 0; c < Span(child).Columns; c++) for (int r = 0; r < Span(child).Rows; r++) taken.Add((cell.Column + c, cell.Row + r));
            }
            foreach (Control child in Controls) if (_cells.TryGetValue(child, out var cell)) Take(child, cell);
            foreach (Control child in Controls)
            {
                if (cells.ContainsKey(child)) continue;
                while (taken.Contains((next % columns, next / columns))) next++;
                Take(child, (next % columns, next / columns));
            }
            int rows = Math.Max(Math.Max(1, RowCount), cells.Count == 0 ? 0 : cells.Max(cell => cell.Value.Row + Span(cell.Key).Rows));
            Rectangle room = DisplayRectangle;
            int[] x = Lines(columns, ColumnStyles, room.Width, at => cells.Where(cell => cell.Value.Column == at && Span(cell.Key).Columns == 1)
                .Select(cell => cell.Key.PreferredSize.Width + cell.Key.Margin.Horizontal));
            int[] y = Lines(rows, RowStyles, room.Height, at => cells.Where(cell => cell.Value.Row == at && Span(cell.Key).Rows == 1)
                .Select(cell => cell.Key.PreferredSize.Height + cell.Key.Margin.Vertical));
            foreach (var (child, cell) in cells)
            {
                int right = Math.Min(columns, cell.Column + Span(child).Columns), bottom = Math.Min(rows, cell.Row + Span(child).Rows);
                child.Lay(child.InCell(new Rectangle(room.X + x[cell.Column], room.Y + y[cell.Row], x[right] - x[cell.Column], y[bottom] - y[cell.Row])));
            }
        }

        static int[] Lines(int count, IReadOnlyList<TableLayoutStyle> styles, int room, Func<int, IEnumerable<int>> wants)
        {
            var sizes = new double[count];
            double percent = 0, left = room;
            for (int at = 0; at < count; at++)
            {
                TableLayoutStyle style = at < styles.Count ? styles[at] : null;
                if (style?.SizeType == SizeType.Percent)
                {
                    percent += style.Amount;
                    continue;
                }
                sizes[at] = style?.SizeType == SizeType.Absolute ? style.Amount : wants(at).DefaultIfEmpty(0).Max();
                left -= sizes[at];
            }
            for (int at = 0; at < count; at++)
                if (at < styles.Count && styles[at].SizeType == SizeType.Percent && percent > 0) sizes[at] = Math.Max(0, left) * styles[at].Amount / percent;
            // Without a share for each the last one takes what is left.
            if (percent == 0 && left > 0) sizes[count - 1] += left;
            var lines = new int[count + 1];
            double sum = 0;
            for (int at = 0; at < count; at++) lines[at + 1] = (int)Math.Round(sum += sizes[at]);
            return lines;
        }
    }

    public class TabPage : Panel
    {
        public TabPage() { }
        public TabPage(string text) => Text = text;
        public bool UseVisualStyleBackColor { get; set; }
        public string ToolTipText { get; set; } = "";
        public int ImageIndex { get; set; } = -1;
        public string ImageKey { get; set; } = "";
    }

    public class TabControl : Control
    {
        const int Strip = 22, Edge = 4;
        int _chosen = -1;
        public TabControl() => TabPages = new TabPageCollection(this);
        protected override Size DefaultSize => new Size(200, 100);
        public TabPageCollection TabPages { get; }
        public ImageList ImageList { get; set; }
        public TabAlignment Alignment { get; set; }
        public bool Multiline { get; set; }
        public int TabCount => TabPages.Count;

        public int SelectedIndex
        {
            get => _chosen >= TabPages.Count ? TabPages.Count - 1 : _chosen < 0 && TabPages.Count > 0 ? 0 : _chosen;
            set
            {
                if (value == SelectedIndex) return;
                _chosen = value;
                SelectedIndexChanged?.Invoke(this, EventArgs.Empty);
                Changed();
            }
        }

        public TabPage SelectedTab { get => SelectedIndex < 0 ? null : TabPages[SelectedIndex]; set => SelectedIndex = TabPages.IndexOf(value); }
        public void SelectTab(int index) => SelectedIndex = index;
        public event EventHandler SelectedIndexChanged;

        internal override void LayChildren()
        {
            foreach (Control page in Controls) page.Lay(new Rectangle(Edge, Strip, Math.Max(0, Width - 2 * Edge), Math.Max(0, Height - Strip - Edge)));
        }

        protected internal override void Draw(FormWriter form)
        {
            for (int at = 0; at < Controls.Count; at++) Controls[at].IsPage(at == SelectedIndex);
            form.Add("tabs", "", new Rectangle(0, 0, Width, Strip - 2), ("items", TabPages.Select(page => page.Text).ToArray()), ("value", SelectedIndex));
        }

        protected internal override void Happened(FormEvent what)
        {
            if (what.Row >= 0) SelectedIndex = what.Row;
        }

        public sealed class TabPageCollection : IEnumerable<TabPage>
        {
            readonly TabControl _owner;
            internal TabPageCollection(TabControl owner) => _owner = owner;
            public int Count => _owner.Controls.Count;
            public TabPage this[int index] => (TabPage)_owner.Controls[index];
            public TabPage this[string key] => (TabPage)_owner.Controls[key];
            public void Add(TabPage page) => _owner.Controls.Add(page);
            public void Add(string text) => Add(new TabPage(text));
            public void AddRange(TabPage[] pages) { foreach (TabPage page in pages) Add(page); }
            public void Remove(TabPage page) => _owner.Controls.Remove(page);
            public void Clear() => _owner.Controls.Clear();
            public int IndexOf(TabPage page) => _owner.Controls.IndexOf(page);
            public IEnumerator<TabPage> GetEnumerator() => _owner.Controls.Cast<TabPage>().GetEnumerator();
            Collections.IEnumerator Collections.IEnumerable.GetEnumerator() => GetEnumerator();
        }
    }

    public class ToolTip : Component
    {
        public ToolTip() { }
        public ToolTip(IContainer container) => container.Add(this);
        public bool Active { get; set; } = true;
        public int AutoPopDelay { get; set; }
        public int InitialDelay { get; set; }
        public int ReshowDelay { get; set; }
        public bool ShowAlways { get; set; }
        public string ToolTipTitle { get; set; } = "";
        public string GetToolTip(Control control) => control.Tip;
        public void SetToolTip(Control control, string caption)
        {
            control.Tip = caption ?? "";
            control.Changed();
        }
    }

    /// <summary>Shows what is wrong with a control as a sign beside it, whose tip has the text.</summary>
    public class ErrorProvider : Component, ISupportInitialize
    {
        readonly Dictionary<Control, Label> _signs = new Dictionary<Control, Label>();
        public ErrorProvider() { }
        public ErrorProvider(IContainer container) => container.Add(this);
        public ErrorProvider(ContainerControl parentControl) => ContainerControl = parentControl;
        public ContainerControl ContainerControl { get; set; }
        public Icon Icon { get; set; }
        public string GetError(Control control) => _signs.TryGetValue(control, out Label sign) ? sign.Tip : "";

        public void SetError(Control control, string value)
        {
            if (_signs.Remove(control, out Label before)) before.Parent?.Controls.Remove(before);
            if (string.IsNullOrEmpty(value) || control.Parent == null) return;
            var sign = new Label
            {
                Text = "!", Tip = value, Font = new Font(control.Font, FontStyle.Bold), Bounds = new Rectangle(control.Right + 3, control.Top + 3, 10, 16),
                Anchor = control.Anchor.HasFlag(AnchorStyles.Right) ? control.Anchor & ~AnchorStyles.Left : control.Anchor, TabIndex = control.TabIndex,
            };
            _signs[control] = sign;
            control.Parent.Controls.Add(sign);
        }

        public void Clear() { foreach (Control control in _signs.Keys.ToArray()) SetError(control, ""); }
        public void BeginInit() { }
        public void EndInit() { }
    }
}
