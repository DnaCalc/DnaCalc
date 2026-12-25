// What all controls have, how a container places what it holds, and how they are written as a form of CalcForms.
// A member that Windows Forms has and CalcForms has nothing for is missing here, so that the compiler finds each use of
// it. Members that only a Designer file sets, such as the colors, are kept and not shown.

using System.Collections.Generic;
using System.ComponentModel;
using System.Drawing;
using System.Linq;
using DnaCalc.Forms;

namespace System.Windows.Forms
{
    public class Control : Component, IWin32Window
    {
        Rectangle _bounds;
        // Where the Designer or the code put it, in a parent of which size: anchors count from there.
        Rectangle _placed;
        Size _placedIn;
        bool _held, _enabled = true, _visible = true;
        string _text = "";

        public Control()
        {
            Controls = CreateControls();
            _bounds.Size = DefaultSize;
        }

        private protected virtual ControlCollection CreateControls() => new ControlCollection(this);
        protected virtual Size DefaultSize => new Size(100, 23);

        public string Name { get; set; } = "";
        public object Tag { get; set; }
        public ControlCollection Controls { get; }
        public Control Parent { get; internal set; }
        public int TabIndex { get; set; }
        public bool TabStop { get; set; } = true;
        public IntPtr Handle => IntPtr.Zero;
        public bool IsDisposed { get; private set; }

        public virtual string Text
        {
            get => _text;
            set
            {
                value ??= "";
                if (value == _text) return;
                _text = value;
                OnTextChanged(EventArgs.Empty);
                Changed();
            }
        }

        public bool Enabled
        {
            get => _enabled && (Parent?.Enabled ?? true);
            set
            {
                if (value == _enabled) return;
                _enabled = value;
                EnabledChanged?.Invoke(this, EventArgs.Empty);
                Changed();
            }
        }

        public bool Visible
        {
            get => _visible && (Parent?.Visible ?? true);
            set
            {
                if (value == _visible) return;
                _visible = value;
                VisibleChanged?.Invoke(this, EventArgs.Empty);
                Changed();
            }
        }

        /// <summary>Its own setting, whatever its parent's is.</summary>
        internal bool IsShown => _visible;

        /// <summary>A tab control shows one of its pages, and nobody has to hear of it as of a change.</summary>
        internal void IsPage(bool shown) => _visible = shown;

        public Rectangle Bounds
        {
            get => _bounds;
            set
            {
                Size before = _bounds.Size;
                _bounds = value;
                _held = false;
                if (before != value.Size) OnResize(EventArgs.Empty);
                Changed();
            }
        }

        public Point Location { get => _bounds.Location; set => Bounds = new Rectangle(value, _bounds.Size); }
        public Size Size { get => _bounds.Size; set => Bounds = new Rectangle(_bounds.Location, value); }
        public Size ClientSize { get => Size; set => Size = value; }
        public Rectangle ClientRectangle => new Rectangle(Point.Empty, Size);
        public int Left { get => _bounds.X; set => Location = new Point(value, Top); }
        public int Top { get => _bounds.Y; set => Location = new Point(Left, value); }
        public int Width { get => _bounds.Width; set => Size = new Size(value, Height); }
        public int Height { get => _bounds.Height; set => Size = new Size(Width, value); }
        public int Right => _bounds.Right;
        public int Bottom => _bounds.Bottom;
        public void SetBounds(int x, int y, int width, int height) => Bounds = new Rectangle(x, y, width, height);

        public virtual AnchorStyles Anchor { get; set; } = AnchorStyles.Top | AnchorStyles.Left;
        public virtual DockStyle Dock { get; set; }
        public Padding Margin { get; set; } = new Padding(3);
        public Padding Padding { get; set; }
        public Size MinimumSize { get; set; }
        public Size MaximumSize { get; set; }
        public virtual bool AutoSize { get; set; }

        /// <summary>Of a font only its boldness is shown.</summary>
        public Font Font { get => _font ?? Parent?.Font ?? SystemFonts.DefaultFont; set { _font = value; Changed(); } }
        Font _font;

        // Kept, and not shown: a form has the colors of the program.
        public Color BackColor { get; set; } = SystemColors.Control;
        public Color ForeColor { get; set; } = SystemColors.ControlText;
        public Image BackgroundImage { get; set; }
        public ImageLayout BackgroundImageLayout { get; set; }
        public Cursor Cursor { get; set; }
        public bool UseWaitCursor { get; set; }
        public bool CausesValidation { get; set; }
        public ImeMode ImeMode { get; set; }
        public RightToLeft RightToLeft { get; set; }
        public string AccessibleName { get; set; }
        public string AccessibleDescription { get; set; }

        /// <summary>What a ToolTip says about it.</summary>
        internal string Tip = "";

        public event EventHandler TextChanged;
        public event EventHandler EnabledChanged;
        public event EventHandler VisibleChanged;
        public event EventHandler Resize;
        public event EventHandler SizeChanged;

        protected virtual void OnTextChanged(EventArgs e) => TextChanged?.Invoke(this, e);

        protected virtual void OnResize(EventArgs e)
        {
            Resize?.Invoke(this, e);
            SizeChanged?.Invoke(this, e);
        }

        public void SuspendLayout() { }
        public void ResumeLayout() { }
        public void ResumeLayout(bool performLayout) { }
        public void PerformLayout() { }
        public void Show() => Visible = true;
        public void Hide() => Visible = false;

        /// <summary>Show what has changed now, without waiting for the end of the add-in's command.</summary>
        public virtual void Refresh() => Shown.Of(this)?.Show(false);
        public void Invalidate() => Changed();
        public void Update() { }

        /// <summary>In front is what is docked last.</summary>
        public void BringToFront() => Parent?.Controls.SetChildIndex(this, 0);
        public void SendToBack() => Parent?.Controls.SetChildIndex(this, Parent.Controls.Count - 1);

        public Form FindForm() => Root as Form;
        internal Control Root => Parent == null ? this : Parent.Root;

        /// <summary>The program moves the focus, so this moves nothing and says so.</summary>
        public bool Focus() => false;
        public bool CanFocus => Visible && Enabled;

        /// <summary>There are no window messages here: it is never called.</summary>
        protected virtual void WndProc(ref Message m) { }

        /// <summary>The events come in the add-in's own thread, and forms belong to no other.</summary>
        public bool InvokeRequired => false;
        public object Invoke(Delegate method, params object[] args) => method.DynamicInvoke(args);
        public void Invoke(Action method) => method();

        /// <summary>Run it when the handler that runs now has ended.</summary>
        public IAsyncResult BeginInvoke(Delegate method, params object[] args)
        {
            var done = new System.Threading.Tasks.TaskCompletionSource<bool>();
            void Run()
            {
                try { method.DynamicInvoke(args); }
                finally { done.SetResult(true); }
            }
            if (FormHost.Telling) FormHost.Afterwards(Run);
            else FormHost.Later(Run);
            return done.Task;
        }

        protected override void Dispose(bool disposing)
        {
            if (IsDisposed) return;
            IsDisposed = true;
            if (disposing) foreach (Control child in Controls.ToArray()) child.Dispose();
            base.Dispose(disposing);
        }

        /// <summary>Something is shown differently now.</summary>
        protected internal void Changed() => Shown.Of(this)?.Stale();

        // The form of CalcForms

        /// <summary>Its id in the form, once it was shown.</summary>
        protected internal string WireId { get; internal set; }

        /// <summary>Whether it is in a pane or a dialog box that is open.</summary>
        protected internal bool IsOpen => Shown.Of(this) != null;

        /// <summary>Its pane or dialog box opens, or it comes to one that is open. What it sent to an earlier one is gone.</summary>
        protected internal virtual void Opened() { }

        internal void OpenedWithChildren()
        {
            Opened();
            foreach (Control child in Controls.ToArray()) child.OpenedWithChildren();
        }

        /// <summary>Write what it shows. A container's children follow by themselves.</summary>
        protected internal virtual void Draw(FormWriter form) { }

        /// <summary>Whether it is written while it can't be seen too, because it would lose what it shows.</summary>
        protected internal virtual bool DrawsHidden => false;

        /// <summary>The person did something with what it has written.</summary>
        protected internal virtual void Happened(FormEvent what) { }

        /// <summary>Give its pane something other than a form, such as a message for a web page in it.</summary>
        protected void SendToPane(string content) => Shown.Of(this)?.Send(content);

        /// <summary>Whether what it holds is drawn, and whether as a part of a control of its own.</summary>
        internal virtual bool DrawsChildren => true;
        internal virtual bool IsBox => false;

        // Places

        /// <summary>Remember where the children stand in a parent of this size, before it gets another one.</summary>
        internal void Hold()
        {
            foreach (Control child in Controls)
            {
                if (!child._held)
                {
                    child._held = true;
                    child._placed = child._bounds;
                    child._placedIn = Size;
                }
                child.Hold();
            }
        }

        /// <summary>The layout's own way to move it, which leaves its anchors as they are.</summary>
        internal void Lay(Rectangle bounds)
        {
            if (MinimumSize.Width > bounds.Width) bounds.Width = MinimumSize.Width;
            if (MinimumSize.Height > bounds.Height) bounds.Height = MinimumSize.Height;
            if (MaximumSize.Width > 0) bounds.Width = Math.Min(bounds.Width, MaximumSize.Width);
            if (MaximumSize.Height > 0) bounds.Height = Math.Min(bounds.Height, MaximumSize.Height);
            bounds.Width = Math.Max(bounds.Width, 0);
            bounds.Height = Math.Max(bounds.Height, 0);
            bool resized = bounds.Size != _bounds.Size;
            _bounds = bounds;
            if (AutoSize) _bounds.Size = new Size(Math.Max(_bounds.Width, PreferredSize.Width), Math.Max(_bounds.Height, PreferredSize.Height));
            if (Controls.Count > 0) LayChildren();
            if (resized) OnResize(EventArgs.Empty);
        }

        /// <summary>The size it wants where nothing else gives it one.</summary>
        public virtual Size PreferredSize => _bounds.Size;

        internal virtual void LayChildren()
        {
            Rectangle room = DisplayRectangle;
            // The last one is docked first.
            foreach (Control child in Controls.Reverse())
            {
                if (child.Dock == DockStyle.None || !child.IsShown) continue;
                Rectangle place = room;
                switch (child.Dock)
                {
                    case DockStyle.Top: place.Height = child.Height; break;
                    case DockStyle.Bottom: place.Height = child.Height; place.Y = room.Bottom - child.Height; break;
                    case DockStyle.Left: place.Width = child.Width; break;
                    case DockStyle.Right: place.Width = child.Width; place.X = room.Right - child.Width; break;
                }
                child.Lay(place);
                switch (child.Dock)
                {
                    case DockStyle.Top: room.Y += child.Height; room.Height -= child.Height; break;
                    case DockStyle.Bottom: room.Height -= child.Height; break;
                    case DockStyle.Left: room.X += child.Width; room.Width -= child.Width; break;
                    case DockStyle.Right: room.Width -= child.Width; break;
                }
            }
            foreach (Control child in Controls) if (child.Dock == DockStyle.None) child.Lay(child.Anchored(Size));
        }

        Rectangle Anchored(Size parent)
        {
            if (!_held) return _bounds;
            Rectangle place = _placed;
            int wider = parent.Width - _placedIn.Width, higher = parent.Height - _placedIn.Height;
            bool left = Anchor.HasFlag(AnchorStyles.Left), right = Anchor.HasFlag(AnchorStyles.Right);
            bool top = Anchor.HasFlag(AnchorStyles.Top), bottom = Anchor.HasFlag(AnchorStyles.Bottom);
            if (left && right) place.Width += wider;
            else if (right) place.X += wider;
            else if (!left) place.X += wider / 2;
            if (top && bottom) place.Height += higher;
            else if (bottom) place.Y += higher;
            else if (!top) place.Y += higher / 2;
            return place;
        }

        /// <summary>Where its children can stand.</summary>
        public virtual Rectangle DisplayRectangle =>
            new Rectangle(Padding.Left, Padding.Top, Math.Max(0, Width - Padding.Horizontal), Math.Max(0, Height - Padding.Vertical));

        /// <summary>The place the layout panel gives a child: its size where the anchors leave it, else the whole cell.</summary>
        internal Rectangle InCell(Rectangle cell)
        {
            cell = new Rectangle(cell.X + Margin.Left, cell.Y + Margin.Top, Math.Max(0, cell.Width - Margin.Horizontal), Math.Max(0, cell.Height - Margin.Vertical));
            if (Dock == DockStyle.Fill) return cell;
            Size size = AutoSize ? PreferredSize : _held ? _placed.Size : Size;
            bool left = Anchor.HasFlag(AnchorStyles.Left), right = Anchor.HasFlag(AnchorStyles.Right);
            bool top = Anchor.HasFlag(AnchorStyles.Top), bottom = Anchor.HasFlag(AnchorStyles.Bottom);
            if (Dock == DockStyle.Top || Dock == DockStyle.Bottom || left && right) size.Width = cell.Width;
            if (Dock == DockStyle.Left || Dock == DockStyle.Right || top && bottom) size.Height = cell.Height;
            int x = left ? cell.X : right ? cell.Right - size.Width : cell.X + (cell.Width - size.Width) / 2;
            int y = top ? cell.Y : bottom ? cell.Bottom - size.Height : cell.Y + (cell.Height - size.Height) / 2;
            return new Rectangle(x, y, size.Width, size.Height);
        }

        public class ControlCollection : OwnedList<Control>
        {
            readonly Control _owner;
            public ControlCollection(Control owner) => _owner = owner;
            public virtual void Add(Control value)
            {
                value.Parent?.Controls.Remove(value);
                AddItem(value);
            }
            public void AddRange(params Control[] controls) { foreach (Control control in controls) Add(control); }
            public Control this[string key] => Items.FirstOrDefault(control => string.Equals(control.Name, key, StringComparison.OrdinalIgnoreCase));
            public bool ContainsKey(string key) => this[key] != null;
            public Control[] Find(string key, bool searchAllChildren)
            {
                var found = Items.Where(control => string.Equals(control.Name, key, StringComparison.OrdinalIgnoreCase));
                return (searchAllChildren ? found.Concat(Items.SelectMany(control => control.Controls.Find(key, true))) : found).ToArray();
            }
            public int GetChildIndex(Control child) => Items.IndexOf(child);
            public void SetChildIndex(Control child, int newIndex)
            {
                if (!Items.Remove(child)) return;
                Items.Insert(Math.Min(newIndex, Items.Count), child);
                Changed();
            }
            private protected override void Came(Control item)
            {
                item.Parent = _owner;
                if (item.IsOpen) item.OpenedWithChildren();
            }
            private protected override void Left(Control item) => item.Parent = null;
            private protected override void Changed() => _owner.Changed();
        }
    }

    /// <summary>Writes the controls of one form. Places are in pixels at 96 to the inch, as a Designer file has them.</summary>
    public sealed class FormWriter
    {
        const double Point = 0.75;
        readonly FormDrawing _drawing = new FormDrawing();
        readonly Dictionary<string, Control> _ids;
        readonly double _scale;
        Control _control;
        string _box;
        // Where the control stands in its box, in pixels.
        int _x, _y;
        bool _hidden;

        internal FormWriter(Dictionary<string, Control> ids, double scale)
        {
            _ids = ids;
            _scale = scale * Point;
        }

        /// <summary>Write one control of CalcForms (apps/dna-forms/src/wire.rs). `part` tells several of one control
        /// apart and is empty for its only one; `place` counts from the control's own corner.</summary>
        public void Add(string kind, string part, Rectangle place, params (string Name, object Value)[] members)
        {
            var all = new List<(string, object)>(members);
            if (_box != null) all.Add(("parent", _box));
            if (_hidden) all.Add(("shown", false));
            if (!_control.Enabled) all.Add(("enabled", false));
            if (_control.Tip != "") all.Add(("tip", _control.Tip));
            if (_control.Font.Bold && !members.Any(member => member.Name == "bold")) all.Add(("bold", true));
            string id = part == "" ? _control.WireId : _control.WireId + "." + part;
            _drawing.Add(kind, id, (_x + place.X) * _scale, (_y + place.Y) * _scale, place.Width * _scale, place.Height * _scale, all.ToArray());
        }

        /// <summary>Write a web page over the whole of `control`, which the pane shows in a frame.</summary>
        public void Web(Control control) => Add("web", "", control.ClientRectangle);

        /// <summary>Pixels as the points of the form, for the widths of columns.</summary>
        public double Points(int pixels) => pixels * _scale;

        /// <summary>A caption's text and access key, from a text with `&amp;` before the key.</summary>
        internal static (string Name, object Value)[] Caption(string text)
        {
            string key = "";
            var caption = new System.Text.StringBuilder();
            for (int i = 0; i < text.Length; i++)
            {
                if (text[i] == '&' && i + 1 < text.Length)
                {
                    i++;
                    if (text[i] != '&' && key == "") key = text[i].ToString();
                }
                caption.Append(text[i]);
            }
            return new[] { ("caption", (object)caption.ToString()), ("key", key) };
        }

        internal string Write(Control root, string title)
        {
            _drawing.Width = root.Width * _scale;
            _drawing.Height = root.Height * _scale;
            Children(root, 0, 0);
            return _drawing.Finish(title);
        }

        void Children(Control parent, int x, int y)
        {
            if (!parent.DrawsChildren) return;
            // The form's order is that of the Tab key.
            foreach (Control child in parent.Controls.OrderBy(child => child.TabIndex))
            {
                bool hidden = _hidden;
                _hidden |= !child.IsShown;
                if (!_hidden || child.DrawsHidden)
                {
                    child.WireId ??= NewId(child);
                    _ids[child.WireId] = child;
                    (_control, _x, _y) = (child, x + child.Left, y + child.Top);
                    child.Draw(this);
                }
                string box = _box;
                // A box that is not there holds nothing.
                if (_hidden) _box = null;
                if (child.IsBox && !_hidden)
                {
                    _box = child.WireId;
                    Children(child, 0, 0);
                }
                else Children(child, x + child.Left, y + child.Top);
                (_box, _hidden) = (box, hidden);
            }
        }

        string NewId(Control control)
        {
            string name = control.Name.Replace(".", "").Replace("#", "");
            if (name == "") name = control.GetType().Name;
            string id = name;
            for (int again = 2; _ids.ContainsKey(id); again++) id = name + again;
            return id;
        }

        /// <summary>About how wide a line is, in pixels: only the page that shows the form knows its font.</summary>
        internal static int Measure(string text, bool bold = false)
        {
            double width = 0;
            foreach (char c in text)
                width += "iIl.,:;'|!jtf()[] ".IndexOf(c) >= 0 ? 3.6 : "mwMW@%".IndexOf(c) >= 0 ? 10 : char.IsUpper(c) ? 7.6 : 6.2;
            return (int)Math.Ceiling(bold ? width * 1.08 : width);
        }

        internal static Size MeasureLines(string text, bool bold)
        {
            string[] lines = text.Replace("\r", "").Split('\n');
            return new Size(lines.Max(line => Measure(line, bold)) + 4, 15 * lines.Length);
        }
    }
}
