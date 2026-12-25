// Lists, tables and trees.

using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Data;
using System.Drawing;
using System.Globalization;
using System.Linq;
using DnaCalc.Forms;

namespace System.Windows.Forms
{
    /// <summary>Reads what a list shows from the add-in's own objects.</summary>
    static class Bound
    {
        internal static IList List(object source)
        {
            switch (source)
            {
                case null: return null;
                case DataTable table: return table.DefaultView;
                case IListSource list: return list.GetList();
                case IList list: return list;
                case IEnumerable some: return some.Cast<object>().ToList();
                default: throw new ArgumentException("A DataSource is a list, a sequence or a DataTable.");
            }
        }

        internal static object Member(object item, string name)
        {
            if (item == null || string.IsNullOrEmpty(name)) return item;
            if (item is DataRowView row) return row[name];
            PropertyDescriptor property = TypeDescriptor.GetProperties(item).Find(name, true);
            return property == null ? item : property.GetValue(item);
        }

        internal static string Text(object value) => value == null || value is DBNull ? "" : Convert.ToString(value, CultureInfo.CurrentCulture);

        internal static List<(string Name, string Header)> Columns(IList source)
        {
            if (source is ITypedList typed) return typed.GetItemProperties(null).Cast<PropertyDescriptor>().Select(Named).ToList();
            object first = source.Cast<object>().FirstOrDefault(item => item != null);
            if (first == null) return new List<(string, string)>();
            return TypeDescriptor.GetProperties(first).Cast<PropertyDescriptor>().Where(property => property.IsBrowsable).Select(Named).ToList();
        }

        static (string, string) Named(PropertyDescriptor property) => (property.Name, property.DisplayName);
    }

    public abstract class ListControl : Control
    {
        object _source;
        string _display = "";
        public bool FormattingEnabled { get; set; }
        public string FormatString { get; set; } = "";
        public string ValueMember { get; set; } = "";
        public string DisplayMember { get => _display; set { _display = value ?? ""; Changed(); } }

        /// <summary>A list, a sequence or a DataTable. It is read when it is given.</summary>
        public object DataSource
        {
            get => _source;
            set
            {
                _source = value;
                Fill(Bound.List(value));
            }
        }

        private protected abstract void Fill(IList items);
        private protected abstract object Chosen { get; }
        private protected abstract void Choose(object value);
        public abstract int SelectedIndex { get; set; }
        public event EventHandler SelectedIndexChanged;
        public event EventHandler SelectedValueChanged;
        private protected void Told()
        {
            SelectedIndexChanged?.Invoke(this, EventArgs.Empty);
            SelectedValueChanged?.Invoke(this, EventArgs.Empty);
            Changed();
        }

        public object SelectedValue { get => Bound.Member(Chosen, ValueMember); set => Choose(value); }

        public string GetItemText(object item)
        {
            object shown = Bound.Member(item, DisplayMember);
            return FormatString != "" && shown is IFormattable number ? number.ToString(FormatString, CultureInfo.CurrentCulture) : Bound.Text(shown);
        }

        public class ObjectCollection : OwnedList<object>
        {
            private protected readonly ListControl Owner;
            internal ObjectCollection(ListControl owner) => Owner = owner;
            internal bool Sorted;

            public int Add(object item)
            {
                AddItem(item);
                return IndexOf(item);
            }
            public void AddRange(params object[] items) => AddItems(items);
            internal void Set(IEnumerable<object> items)
            {
                Items.Clear();
                AddItems(items);
            }

            private protected override void Changed()
            {
                if (Sorted)
                {
                    var sorted = Items.OrderBy(Owner.GetItemText, StringComparer.CurrentCulture).ToArray();
                    Items.Clear();
                    Items.AddRange(sorted);
                }
                Owner.ItemsChanged();
            }
        }

        private protected abstract void ItemsChanged();
    }

    public class ComboBox : ListControl
    {
        int _chosen = -1;
        public ComboBox() => Items = new ObjectCollection(this);
        protected override Size DefaultSize => new Size(121, 23);
        public ObjectCollection Items { get; }
        public ComboBoxStyle DropDownStyle { get; set; } = ComboBoxStyle.DropDown;
        public bool Sorted { get => Items.Sorted; set => Items.Sorted = value; }
        public int DropDownWidth { get; set; }
        public int DropDownHeight { get; set; }
        public int MaxDropDownItems { get; set; }
        public int ItemHeight { get; set; }
        public int MaxLength { get; set; }
        public bool IntegralHeight { get; set; }
        public FlatStyle FlatStyle { get; set; }

        public override int SelectedIndex
        {
            get => _chosen;
            set
            {
                if (value < -1 || value >= Items.Count) throw new ArgumentOutOfRangeException(nameof(value));
                if (value == _chosen) return;
                _chosen = value;
                base.Text = value < 0 ? "" : GetItemText(Items[value]);
                Told();
            }
        }

        /// <summary>The person has chosen an item, not the add-in.</summary>
        public event EventHandler SelectionChangeCommitted;

        public object SelectedItem { get => Chosen; set => SelectedIndex = Items.IndexOf(value); }
        public string SelectedText => Text;
        private protected override object Chosen => _chosen < 0 ? null : Items[_chosen];
        private protected override void Choose(object value) => SelectedIndex = Items.ToList().FindIndex(item => Equals(Bound.Member(item, ValueMember), value));

        public override string Text
        {
            get => DropDownStyle == ComboBoxStyle.DropDownList ? _chosen < 0 ? "" : GetItemText(Items[_chosen]) : base.Text;
            set
            {
                int at = Items.ToList().FindIndex(item => string.Equals(GetItemText(item), value, StringComparison.CurrentCultureIgnoreCase));
                if (at >= 0) SelectedIndex = at;
                if (DropDownStyle == ComboBoxStyle.DropDownList) return;
                if (at < 0 && _chosen >= 0)
                {
                    _chosen = -1;
                    base.Text = value;
                    Told();
                }
                else base.Text = value;
            }
        }

        private protected override void Fill(IList items)
        {
            _chosen = -1;
            Items.Set(items == null ? Array.Empty<object>() : items.Cast<object>());
            if (Items.Count > 0) SelectedIndex = 0;
        }

        private protected override void ItemsChanged()
        {
            if (_chosen >= Items.Count) _chosen = -1;
            Changed();
        }

        protected internal override void Draw(FormWriter form)
        {
            string[] items = Items.Select(GetItemText).ToArray();
            // Windows gives the field its own height, whatever the Designer file says.
            var place = new Rectangle(0, 0, Width, Math.Min(Height, 25));
            if (DropDownStyle == ComboBoxStyle.DropDownList) form.Add("drop", "", place, ("items", items), ("value", _chosen < 0 ? null : (object)_chosen));
            else form.Add("combo", "", place, ("items", items), ("value", Text));
        }

        protected internal override void Happened(FormEvent what)
        {
            int before = _chosen;
            if (what.Rows.Length > 0) SelectedIndex = what.Row;
            else Text = what.Text;
            if (_chosen != before && _chosen >= 0) SelectionChangeCommitted?.Invoke(this, EventArgs.Empty);
        }
    }

    public class ListBox : ListControl
    {
        readonly SortedSet<int> _chosen = new SortedSet<int>();
        public ListBox() => Items = new ObjectCollection(this);
        protected override Size DefaultSize => new Size(120, 96);
        public ObjectCollection Items { get; }
        public virtual SelectionMode SelectionMode { get; set; } = SelectionMode.One;
        public bool Sorted { get => Items.Sorted; set => Items.Sorted = value; }
        public BorderStyle BorderStyle { get; set; }
        public int ItemHeight { get; set; }
        public bool IntegralHeight { get; set; }
        public bool HorizontalScrollbar { get; set; }
        public bool ScrollAlwaysVisible { get; set; }
        public bool MultiColumn { get; set; }
        public int ColumnWidth { get; set; }

        public override int SelectedIndex
        {
            get => _chosen.Count == 0 ? -1 : _chosen.Min;
            set
            {
                if (value < -1 || value >= Items.Count) throw new ArgumentOutOfRangeException(nameof(value));
                Set(value < 0 ? Array.Empty<int>() : new[] { value });
            }
        }

        public object SelectedItem { get => Chosen; set => SelectedIndex = Items.IndexOf(value); }
        public IReadOnlyList<int> SelectedIndices => _chosen.ToArray();
        public IReadOnlyList<object> SelectedItems => _chosen.Select(row => Items[row]).ToArray();
        public bool GetSelected(int index) => _chosen.Contains(index);
        public void SetSelected(int index, bool value)
        {
            var rows = new HashSet<int>(_chosen);
            if (SelectionMode == SelectionMode.One && value) rows.Clear();
            if (value) rows.Add(index); else rows.Remove(index);
            Set(rows);
        }
        public void ClearSelected() => SelectedIndex = -1;
        public void BeginUpdate() { }
        public void EndUpdate() { }
        public event EventHandler DoubleClick;

        private protected override object Chosen => _chosen.Count == 0 ? null : Items[_chosen.Min];
        private protected override void Choose(object value) => SelectedIndex = Items.ToList().FindIndex(item => Equals(Bound.Member(item, ValueMember), value));

        void Set(ICollection<int> rows)
        {
            if (_chosen.SetEquals(rows)) return;
            _chosen.Clear();
            foreach (int row in rows) _chosen.Add(row);
            Told();
        }

        private protected override void Fill(IList items)
        {
            _chosen.Clear();
            Items.Set(items == null ? Array.Empty<object>() : items.Cast<object>());
            if (Items.Count > 0) SelectedIndex = 0;
        }

        private protected override void ItemsChanged()
        {
            _chosen.RemoveWhere(row => row >= Items.Count);
            Changed();
        }

        protected internal override void Draw(FormWriter form) => form.Add("list", "", ClientRectangle,
            ("items", Items.Select(GetItemText).ToArray()), ("value", _chosen.ToArray()),
            ("choose", SelectionMode == SelectionMode.MultiSimple ? "many" : SelectionMode == SelectionMode.MultiExtended ? "extended" : "one"));

        protected internal override void Happened(FormEvent what)
        {
            if (what.Kind == "opened") DoubleClick?.Invoke(this, EventArgs.Empty);
            else if (SelectionMode != SelectionMode.None) Set(what.Rows.Where(row => row < Items.Count).ToArray());
            else Changed();
        }
    }

    /// <summary>A list with a check box before each row. A row is chosen by its box.</summary>
    public class CheckedListBox : ListBox
    {
        readonly HashSet<object> _checked = new HashSet<object>();
        int _last = -1;
        public bool CheckOnClick { get; set; }
        public bool ThreeDCheckBoxes { get; set; }
        public new CheckedCollection Items => new CheckedCollection(this, base.Items);
        public IReadOnlyList<object> CheckedItems => base.Items.Where(_checked.Contains).ToArray();
        public IReadOnlyList<int> CheckedIndices => Enumerable.Range(0, base.Items.Count).Where(GetItemChecked).ToArray();
        public event ItemCheckEventHandler ItemCheck;
        public bool GetItemChecked(int index) => _checked.Contains(base.Items[index]);
        public CheckState GetItemCheckState(int index) => GetItemChecked(index) ? CheckState.Checked : CheckState.Unchecked;
        public void SetItemCheckState(int index, CheckState value) => SetItemChecked(index, value != CheckState.Unchecked);

        public void SetItemChecked(int index, bool value)
        {
            if (value == GetItemChecked(index)) return;
            var told = new ItemCheckEventArgs(index, value ? CheckState.Checked : CheckState.Unchecked, GetItemCheckState(index));
            ItemCheck?.Invoke(this, told);
            if (told.NewValue != CheckState.Unchecked) _checked.Add(base.Items[index]); else _checked.Remove(base.Items[index]);
            Changed();
        }

        public override int SelectedIndex
        {
            get => _last < base.Items.Count ? _last : -1;
            set
            {
                if (value == _last) return;
                _last = value;
                Told();
            }
        }
        private protected override object Chosen => SelectedIndex < 0 ? null : base.Items[_last];

        protected internal override void Draw(FormWriter form) => form.Add("list", "", ClientRectangle,
            ("items", base.Items.Select(GetItemText).ToArray()), ("value", CheckedIndices), ("choose", "many"), ("marks", true));

        protected internal override void Happened(FormEvent what)
        {
            if (what.Kind == "opened") return;
            for (int row = 0; row < base.Items.Count; row++)
            {
                if (GetItemChecked(row) == what.Rows.Contains(row)) continue;
                SelectedIndex = row;
                SetItemChecked(row, what.Rows.Contains(row));
            }
            Changed();
        }

        public sealed class CheckedCollection : IEnumerable<object>
        {
            readonly CheckedListBox _owner;
            readonly ObjectCollection _items;
            internal CheckedCollection(CheckedListBox owner, ObjectCollection items) => (_owner, _items) = (owner, items);
            public int Count => _items.Count;
            public object this[int index] { get => _items[index]; set => _items[index] = value; }
            public int Add(object item) => _items.Add(item);
            public int Add(object item, bool isChecked)
            {
                int at = _items.Add(item);
                if (isChecked) _owner.SetItemChecked(at, true);
                return at;
            }
            public void AddRange(params object[] items) => _items.AddRange(items);
            public void Insert(int index, object item) => _items.Insert(index, item);
            public void Remove(object item) { _owner._checked.Remove(item); _items.Remove(item); }
            public void RemoveAt(int index) => Remove(_items[index]);
            public void Clear() { _owner._checked.Clear(); _items.Clear(); }
            public int IndexOf(object item) => _items.IndexOf(item);
            public bool Contains(object item) => _items.Contains(item);
            public IEnumerator<object> GetEnumerator() => _items.GetEnumerator();
            IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
        }
    }

    // A list with several columns below a line of headings

    static class Table
    {
        const int Heading = 20;

        internal static void Draw(FormWriter form, Rectangle place, IReadOnlyList<(string Text, int Width)> columns, bool headings, bool clickable,
            IEnumerable<string[]> rows, IEnumerable<int> chosen, string choose, bool marks)
        {
            // A width can be what is left over, and the list's own scroll bar takes some room.
            int fixedRoom = columns.Where(column => column.Width > 0).Sum(column => column.Width);
            int others = Math.Max(1, columns.Count(column => column.Width <= 0));
            int[] widths = columns.Select(column => column.Width > 0 ? column.Width : Math.Max(30, (place.Width - 20 - fixedRoom) / others)).ToArray();
            if (headings)
            {
                int left = marks ? 16 : 2;
                for (int at = 0; at < widths.Length && left < place.Width; at++)
                {
                    var one = new Rectangle(place.X + left, place.Y, Math.Min(widths[at], place.Width - left), Heading);
                    if (columns[at].Text != "") form.Add(clickable ? "button" : "label", "heading" + at, one, ("caption", columns[at].Text), ("bold", !clickable));
                    left += widths[at];
                }
                place = new Rectangle(place.X, place.Y + Heading, place.Width, Math.Max(0, place.Height - Heading));
            }
            form.Add("list", "", place, ("items", rows), ("value", chosen.ToArray()), ("choose", choose), ("marks", marks),
                ("columns", widths.Length < 2 ? new double[0] : widths.Select(form.Points).ToArray()));
        }

        /// <summary>The column whose heading was pressed, or -1.</summary>
        internal static int Pressed(FormEvent what)
        {
            int part = what.Id.IndexOf(".heading", StringComparison.Ordinal);
            return part < 0 ? -1 : int.Parse(what.Id.Substring(part + 8), CultureInfo.InvariantCulture);
        }
    }

    public class ColumnHeader : Component
    {
        string _text = "ColumnHeader";
        int _width = 60;
        internal ListView Owner;
        public string Name { get; set; } = "";
        public string Text { get => _text; set { _text = value ?? ""; Owner?.Changed(); } }
        /// <summary>-1 and -2, which fit the text in Windows, share the room that is left.</summary>
        public int Width { get => _width; set { _width = value; Owner?.Changed(); } }
        public HorizontalAlignment TextAlign { get; set; }
        public int DisplayIndex { get; set; }
        public object Tag { get; set; }
        public int Index => Owner == null ? -1 : Owner.Columns.IndexOf(this);
    }

    public class ListViewItem
    {
        ListView _owner;
        bool _selected, _checked;

        public ListViewItem() : this("") { }
        public ListViewItem(string text)
        {
            SubItems = new ListViewSubItemCollection(this);
            SubItems.Add(text);
        }
        public ListViewItem(string text, int imageIndex) : this(text) => ImageIndex = imageIndex;
        public ListViewItem(string[] items, int imageIndex = -1) : this(items.Length > 0 ? items[0] : "")
        {
            ImageIndex = imageIndex;
            foreach (string item in items.Skip(1)) SubItems.Add(item);
        }

        public ListView ListView { get => _owner; internal set => _owner = value; }
        public ListViewSubItemCollection SubItems { get; }
        public string Text { get => SubItems[0].Text; set => SubItems[0].Text = value; }
        public string Name { get; set; } = "";
        public object Tag { get; set; }
        public string ToolTipText { get; set; } = "";
        public int ImageIndex { get; set; } = -1;
        public string ImageKey { get; set; } = "";
        public Color BackColor { get; set; }
        public Color ForeColor { get; set; }
        public Font Font { get; set; }
        public bool UseItemStyleForSubItems { get; set; } = true;
        public int Index => _owner == null ? -1 : _owner.Items.IndexOf(this);
        public bool Focused { get; set; }
        public void EnsureVisible() { }
        public void Remove() => _owner?.Items.Remove(this);

        public bool Selected
        {
            get => _selected;
            set
            {
                if (value == _selected) return;
                if (value && _owner != null && !_owner.MultiSelect) foreach (ListViewItem other in _owner.SelectedItems.ToArray()) other.Selected = false;
                _selected = value;
                _owner?.Selected(this, value);
            }
        }

        public bool Checked
        {
            get => _checked;
            set
            {
                if (value == _checked) return;
                _checked = value;
                _owner?.Checked(this);
            }
        }

        internal string[] Row(int columns) => Enumerable.Range(0, columns).Select(at => at < SubItems.Count ? SubItems[at].Text : "").ToArray();

        public class ListViewSubItem
        {
            string _text = "";
            internal ListViewItem Owner;
            public ListViewSubItem() { }
            public ListViewSubItem(ListViewItem owner, string text) => (Owner, _text) = (owner, text ?? "");
            public string Text { get => _text; set { _text = value ?? ""; Owner?.ListView?.Changed(); } }
            public string Name { get; set; } = "";
            public object Tag { get; set; }
            public Color BackColor { get; set; }
            public Color ForeColor { get; set; }
            public Font Font { get; set; }
        }

        public class ListViewSubItemCollection : OwnedList<ListViewSubItem>
        {
            readonly ListViewItem _owner;
            internal ListViewSubItemCollection(ListViewItem owner) => _owner = owner;
            public ListViewSubItem Add(string text) => Add(new ListViewSubItem(_owner, text));
            public ListViewSubItem Add(ListViewSubItem item)
            {
                AddItem(item);
                return item;
            }
            public void AddRange(string[] items) => AddItems(items.Select(text => new ListViewSubItem(_owner, text)));
            private protected override void Came(ListViewSubItem item) => item.Owner = _owner;
            private protected override void Changed() => _owner?.ListView?.Changed();
        }
    }

    /// <summary>A list with columns. In a view other than Details it shows the first text of each item.</summary>
    public class ListView : Control
    {
        bool _clearing;
        public ListView()
        {
            Items = new ListViewItemCollection(this);
            Columns = new ColumnHeaderCollection(this);
        }

        protected override Size DefaultSize => new Size(121, 97);
        public ListViewItemCollection Items { get; }
        public ColumnHeaderCollection Columns { get; }
        public View View { get => _view; set { _view = value; Changed(); } }
        View _view;
        public bool MultiSelect { get; set; } = true;
        public bool CheckBoxes { get; set; }
        public ColumnHeaderStyle HeaderStyle { get; set; } = ColumnHeaderStyle.Clickable;
        public SortOrder Sorting { get; set; }
        // The whole row is always chosen, and there are no lines, groups or pictures.
        public bool FullRowSelect { get; set; }
        public bool GridLines { get; set; }
        public bool HideSelection { get; set; }
        public bool ShowGroups { get; set; }
        public bool ShowItemToolTips { get; set; }
        public bool UseCompatibleStateImageBehavior { get; set; }
        public bool LabelWrap { get; set; }
        public BorderStyle BorderStyle { get; set; }
        public ImageList SmallImageList { get; set; }
        public ImageList LargeImageList { get; set; }
        public ImageList StateImageList { get; set; }

        public IReadOnlyList<ListViewItem> SelectedItems => Items.Where(item => item.Selected).ToArray();
        public IReadOnlyList<int> SelectedIndices => Enumerable.Range(0, Items.Count).Where(row => Items[row].Selected).ToArray();
        public IReadOnlyList<ListViewItem> CheckedItems => Items.Where(item => item.Checked).ToArray();
        public IReadOnlyList<int> CheckedIndices => Enumerable.Range(0, Items.Count).Where(row => Items[row].Checked).ToArray();
        public void Clear() { Items.Clear(); Columns.Clear(); }
        public void BeginUpdate() { }
        public void EndUpdate() { }
        public void EnsureVisible(int index) { }

        public event EventHandler SelectedIndexChanged;
        public event ListViewItemSelectionChangedEventHandler ItemSelectionChanged;
        public event ItemCheckedEventHandler ItemChecked;
        public event ColumnClickEventHandler ColumnClick;
        public event EventHandler ItemActivate;
        public event EventHandler DoubleClick;

        internal void Selected(ListViewItem item, bool selected)
        {
            if (_clearing) return;
            ItemSelectionChanged?.Invoke(this, new ListViewItemSelectionChangedEventArgs(item, item.Index, selected));
            SelectedIndexChanged?.Invoke(this, EventArgs.Empty);
            Changed();
        }

        internal void Checked(ListViewItem item)
        {
            ItemChecked?.Invoke(this, new ItemCheckedEventArgs(item));
            Changed();
        }

        protected internal override void Draw(FormWriter form)
        {
            bool details = View == View.Details && Columns.Count > 0;
            var columns = details ? Columns.Select(column => (column.Text, column.Width)).ToArray() : new[] { ("", Width - 20) };
            Table.Draw(form, ClientRectangle, columns, details && HeaderStyle != ColumnHeaderStyle.None, HeaderStyle == ColumnHeaderStyle.Clickable && ColumnClick != null,
                Items.Select(item => item.Row(columns.Length)), CheckBoxes ? CheckedIndices : SelectedIndices, CheckBoxes ? "many" : MultiSelect ? "extended" : "one", CheckBoxes);
        }

        protected internal override void Happened(FormEvent what)
        {
            int heading = Table.Pressed(what);
            if (heading >= 0)
            {
                ColumnClick?.Invoke(this, new ColumnClickEventArgs(heading));
                return;
            }
            if (what.Kind == "opened")
            {
                DoubleClick?.Invoke(this, EventArgs.Empty);
                ItemActivate?.Invoke(this, EventArgs.Empty);
                return;
            }
            // The handlers can change the list.
            ListViewItem[] items = Items.ToArray();
            var rows = new HashSet<int>(what.Rows);
            if (CheckBoxes)
            {
                for (int row = 0; row < items.Length; row++) items[row].Checked = rows.Contains(row);
                return;
            }
            for (int row = 0; row < items.Length; row++) if (!rows.Contains(row)) items[row].Selected = false;
            for (int row = 0; row < items.Length; row++) if (rows.Contains(row)) items[row].Selected = true;
            Changed();
        }

        public class ListViewItemCollection : OwnedList<ListViewItem>
        {
            readonly ListView _owner;
            internal ListViewItemCollection(ListView owner) => _owner = owner;
            public ListViewItem Add(ListViewItem value)
            {
                AddItem(value);
                return value;
            }
            public ListViewItem Add(string text) => Add(new ListViewItem(text));
            public ListViewItem Add(string text, int imageIndex) => Add(new ListViewItem(text, imageIndex));
            public ListViewItem Add(string key, string text, int imageIndex) => Add(new ListViewItem(text, imageIndex) { Name = key });
            public void AddRange(params ListViewItem[] items) => AddItems(items);
            public ListViewItem Insert(int index, string text)
            {
                var item = new ListViewItem(text);
                Insert(index, item);
                return item;
            }
            public ListViewItem this[string key] => Items.FirstOrDefault(item => string.Equals(item.Name, key, StringComparison.OrdinalIgnoreCase));
            public bool ContainsKey(string key) => this[key] != null;
            private protected override void Came(ListViewItem item) => item.ListView = _owner;
            private protected override void Left(ListViewItem item)
            {
                // Windows Forms tells nobody when a chosen item is taken away.
                _owner._clearing = true;
                item.Selected = false;
                _owner._clearing = false;
                item.ListView = null;
            }
            private protected override void Changed()
            {
                if (_owner.Sorting != SortOrder.None)
                {
                    var sorted = Items.OrderBy(item => item.Text, StringComparer.CurrentCulture).ToList();
                    if (_owner.Sorting == SortOrder.Descending) sorted.Reverse();
                    Items.Clear();
                    Items.AddRange(sorted);
                }
                _owner.Changed();
            }
        }

        public class ColumnHeaderCollection : OwnedList<ColumnHeader>
        {
            readonly ListView _owner;
            internal ColumnHeaderCollection(ListView owner) => _owner = owner;
            public int Add(ColumnHeader value) => AddItem(value);
            public ColumnHeader Add(string text, int width = 60, HorizontalAlignment textAlign = HorizontalAlignment.Left)
            {
                var column = new ColumnHeader { Text = text, Width = width, TextAlign = textAlign };
                AddItem(column);
                return column;
            }
            public void AddRange(params ColumnHeader[] values) => AddItems(values);
            private protected override void Came(ColumnHeader item) => item.Owner = _owner;
            private protected override void Left(ColumnHeader item) => item.Owner = null;
            private protected override void Changed() => _owner.Changed();
        }
    }

    /// <summary>The properties of an object and their values, to look at.</summary>
    public class PropertyGrid : ContainerControl
    {
        object _selected;
        protected override Size DefaultSize => new Size(130, 130);
        public object SelectedObject { get => _selected; set { _selected = value; Changed(); } }
        public bool ToolbarVisible { get; set; }
        public bool HelpVisible { get; set; }
        public bool CommandsVisibleIfAvailable { get; set; }

        protected internal override void Draw(FormWriter form)
        {
            var rows = _selected == null ? Enumerable.Empty<string[]>()
                : Bound.Columns(new[] { _selected }).Select(column => new[] { column.Header, Bound.Text(Bound.Member(_selected, column.Name)) });
            Table.Draw(form, ClientRectangle, new[] { ("", Width * 2 / 5), ("", Width * 3 / 5 - 20) }, false, false, rows, new int[0], "one", false);
        }

        protected internal override void Happened(FormEvent what) => Changed();
    }

    // A grid to look at and choose from

    public class DataGridViewCell
    {
        object _value;
        internal DataGridViewRow Row;
        internal string Bind;
        public object Tag { get; set; }
        public int RowIndex => Row?.Index ?? -1;
        public int ColumnIndex => Row == null ? -1 : Row.Cells.IndexOf(this);
        public object Value
        {
            get => Bind != null && Row?.DataBoundItem != null ? Bound.Member(Row.DataBoundItem, Bind) : _value;
            set
            {
                _value = value;
                if (Bind != null && Row?.DataBoundItem is object item)
                {
                    if (item is DataRowView row) row[Bind] = value ?? DBNull.Value;
                    else TypeDescriptor.GetProperties(item).Find(Bind, true)?.SetValue(item, value);
                }
                Row?.DataGridView?.Changed();
            }
        }
        public object FormattedValue => Bound.Text(Value);
    }

    public class DataGridViewTextBoxCell : DataGridViewCell { }

    public class DataGridViewRow
    {
        public DataGridViewRow() => Cells = new DataGridViewCellCollection(this);
        public DataGridView DataGridView { get; internal set; }
        public DataGridViewCellCollection Cells { get; }
        public object DataBoundItem { get; internal set; }
        public object Tag { get; set; }
        public bool IsNewRow => false;
        public int Index => DataGridView == null ? -1 : DataGridView.Rows.IndexOf(this);
        public bool Selected { get => DataGridView?.IsChosen(this) ?? false; set => DataGridView?.Choose(this, value); }
    }

    public class DataGridViewCellCollection : OwnedList<DataGridViewCell>
    {
        readonly DataGridViewRow _row;
        internal DataGridViewCellCollection(DataGridViewRow row) => _row = row;
        public int Add(DataGridViewCell cell) => AddItem(cell);
        public DataGridViewCell this[string columnName] => Items[_row.DataGridView.Columns.IndexOf(_row.DataGridView.Columns[columnName])];
        private protected override void Came(DataGridViewCell item) => item.Row = _row;
        private protected override void Changed() => _row.DataGridView?.Changed();
    }

    public class DataGridViewCellStyle
    {
        public string Format { get; set; } = "";
        public ContentAlignment Alignment { get; set; }
        public Color BackColor { get; set; }
        public Color ForeColor { get; set; }
        public Color SelectionBackColor { get; set; }
        public Color SelectionForeColor { get; set; }
        public Font Font { get; set; }
    }

    public class DataGridViewColumn : Component
    {
        string _header;
        internal DataGridView Owner;
        public string Name { get; set; } = "";
        public string HeaderText { get => _header ?? Name; set { _header = value; Owner?.Changed(); } }
        public string DataPropertyName { get; set; } = "";
        public int Width { get; set; } = 100;
        public int MinimumWidth { get; set; }
        public float FillWeight { get; set; } = 100;
        public bool ReadOnly { get; set; }
        public bool Visible { get; set; } = true;
        public object Tag { get; set; }
        public DataGridViewCellStyle DefaultCellStyle { get; set; } = new DataGridViewCellStyle();
        public DataGridViewAutoSizeColumnMode AutoSizeMode { get; set; }
        public int Index => Owner == null ? -1 : Owner.Columns.IndexOf(this);
    }

    public class DataGridViewTextBoxColumn : DataGridViewColumn { }

    /// <summary>A table to look at. Its cells can't be edited in place: put fields for the current row beside it.</summary>
    public class DataGridView : Control, ISupportInitialize
    {
        readonly HashSet<DataGridViewRow> _chosen = new HashSet<DataGridViewRow>();
        object _source;
        public DataGridView()
        {
            Rows = new DataGridViewRowCollection(this);
            Columns = new DataGridViewColumnCollection(this);
        }

        protected override Size DefaultSize => new Size(240, 150);
        public DataGridViewRowCollection Rows { get; }
        public DataGridViewColumnCollection Columns { get; }
        public int RowCount => Rows.Count;
        public int ColumnCount => Columns.Count;
        public bool ReadOnly { get; set; }
        public bool MultiSelect { get; set; } = true;
        public bool AutoGenerateColumns { get; set; } = true;
        public bool ColumnHeadersVisible { get; set; } = true;
        public bool RowHeadersVisible { get; set; } = true;
        public bool AllowUserToAddRows { get; set; } = true;
        public bool AllowUserToDeleteRows { get; set; } = true;
        public bool AllowUserToResizeRows { get; set; } = true;
        public bool AllowUserToResizeColumns { get; set; } = true;
        public bool AllowUserToOrderColumns { get; set; }
        public int RowHeadersWidth { get; set; }
        public int ColumnHeadersHeight { get; set; }
        public Color BackgroundColor { get; set; }
        public BorderStyle BorderStyle { get; set; }
        public DataGridViewSelectionMode SelectionMode { get; set; } = DataGridViewSelectionMode.RowHeaderSelect;
        public DataGridViewColumnHeadersHeightSizeMode ColumnHeadersHeightSizeMode { get; set; }
        public DataGridViewAutoSizeColumnsMode AutoSizeColumnsMode { get; set; } = DataGridViewAutoSizeColumnsMode.None;
        public DataGridViewCellStyle DefaultCellStyle { get; set; } = new DataGridViewCellStyle();
        public DataGridViewCellStyle ColumnHeadersDefaultCellStyle { get; set; } = new DataGridViewCellStyle();
        public void BeginInit() { }
        public void EndInit() { }

        public event EventHandler SelectionChanged;
        public event DataGridViewCellEventHandler CellDoubleClick;
        public event EventHandler DoubleClick;

        public IReadOnlyList<DataGridViewRow> SelectedRows => Rows.Where(_chosen.Contains).ToArray();
        public DataGridViewRow CurrentRow => Rows.FirstOrDefault(_chosen.Contains);
        public DataGridViewCell this[int columnIndex, int rowIndex] => Rows[rowIndex].Cells[columnIndex];
        public void ClearSelection() => Choose(Array.Empty<DataGridViewRow>());
        public void AutoResizeColumns() { }

        /// <summary>A DataTable or a list of objects. It is read when it is given; a changed cell is shown after a Refresh.</summary>
        public object DataSource
        {
            get => _source;
            set
            {
                _source = value;
                IList items = Bound.List(value);
                Rows.Clear();
                if (items == null)
                {
                    if (AutoGenerateColumns) Columns.Clear();
                    return;
                }
                if (AutoGenerateColumns)
                {
                    foreach (var (name, header) in Bound.Columns(items))
                        if (!Columns.Any(column => column.DataPropertyName == name))
                            Columns.Add(new DataGridViewTextBoxColumn { Name = name, HeaderText = header, DataPropertyName = name });
                }
                foreach (object item in items) Rows.AddBound(item);
                if (Rows.Count > 0) Choose(new[] { Rows[0] });
            }
        }

        internal bool IsChosen(DataGridViewRow row) => _chosen.Contains(row);
        internal void Choose(DataGridViewRow row, bool chosen)
        {
            var rows = new HashSet<DataGridViewRow>(MultiSelect || !chosen ? _chosen : Enumerable.Empty<DataGridViewRow>());
            if (chosen) rows.Add(row); else rows.Remove(row);
            Choose(rows);
        }

        void Choose(IReadOnlyCollection<DataGridViewRow> rows)
        {
            if (_chosen.SetEquals(rows)) return;
            _chosen.Clear();
            _chosen.UnionWith(rows);
            SelectionChanged?.Invoke(this, EventArgs.Empty);
            Changed();
        }

        string Shown(DataGridViewCell cell, DataGridViewColumn column)
        {
            string format = column.DefaultCellStyle?.Format is { Length: > 0 } own ? own : DefaultCellStyle?.Format;
            return !string.IsNullOrEmpty(format) && cell.Value is IFormattable value ? value.ToString(format, CultureInfo.CurrentCulture) : Bound.Text(cell.Value);
        }

        protected internal override void Draw(FormWriter form)
        {
            DataGridViewColumn[] columns = Columns.Where(column => column.Visible).ToArray();
            bool fill = AutoSizeColumnsMode == DataGridViewAutoSizeColumnsMode.Fill;
            Table.Draw(form, ClientRectangle,
                columns.Select(column => (column.HeaderText, fill || column.AutoSizeMode == DataGridViewAutoSizeColumnMode.Fill ? 0 : column.Width)).ToArray(),
                ColumnHeadersVisible, false,
                Rows.Select(row => columns.Select(column => column.Index < row.Cells.Count ? Shown(row.Cells[column.Index], column) : "").ToArray()),
                Enumerable.Range(0, Rows.Count).Where(at => _chosen.Contains(Rows[at])), MultiSelect ? "extended" : "one", false);
        }

        protected internal override void Happened(FormEvent what)
        {
            if (what.Kind == "opened")
            {
                DoubleClick?.Invoke(this, EventArgs.Empty);
                CellDoubleClick?.Invoke(this, new DataGridViewCellEventArgs(0, what.Row));
            }
            else Choose(what.Rows.Where(row => row < Rows.Count).Select(row => Rows[row]).ToArray());
        }

        public class DataGridViewRowCollection : OwnedList<DataGridViewRow>
        {
            readonly DataGridView _owner;
            internal DataGridViewRowCollection(DataGridView owner) => _owner = owner;
            public int Add(params object[] values)
            {
                var row = new DataGridViewRow();
                for (int at = 0; at < Math.Max(values.Length, _owner.Columns.Count); at++) row.Cells.Add(new DataGridViewTextBoxCell { Value = at < values.Length ? values[at] : null });
                return AddItem(row);
            }
            public int Add() => Add(Array.Empty<object>());
            public int Add(DataGridViewRow row) => AddItem(row);
            internal void AddBound(object item)
            {
                var row = new DataGridViewRow { DataBoundItem = item };
                foreach (DataGridViewColumn column in _owner.Columns)
                    row.Cells.Add(new DataGridViewTextBoxCell { Bind = column.DataPropertyName == "" ? null : column.DataPropertyName });
                AddItem(row);
            }
            private protected override void Came(DataGridViewRow item) => item.DataGridView = _owner;
            private protected override void Left(DataGridViewRow item)
            {
                _owner._chosen.Remove(item);
                item.DataGridView = null;
            }
            private protected override void Changed() => _owner.Changed();
        }

        public class DataGridViewColumnCollection : OwnedList<DataGridViewColumn>
        {
            readonly DataGridView _owner;
            internal DataGridViewColumnCollection(DataGridView owner) => _owner = owner;
            public int Add(DataGridViewColumn column) => AddItem(column);
            public int Add(string columnName, string headerText) => AddItem(new DataGridViewTextBoxColumn { Name = columnName, HeaderText = headerText });
            public void AddRange(params DataGridViewColumn[] columns) => AddItems(columns);
            public DataGridViewColumn this[string columnName] => Items.FirstOrDefault(column => string.Equals(column.Name, columnName, StringComparison.OrdinalIgnoreCase));
            public bool Contains(string columnName) => this[columnName] != null;
            private protected override void Came(DataGridViewColumn item) => item.Owner = _owner;
            private protected override void Left(DataGridViewColumn item) => item.Owner = null;
            private protected override void Changed() => _owner.Changed();
        }
    }

    // A tree, as a list of the rows that are open

    public class TreeNode
    {
        string _text = "";
        public TreeNode() => Nodes = new TreeNodeCollection(this, null);
        public TreeNode(string text) : this() => _text = text ?? "";
        public TreeNode(string text, TreeNode[] children) : this(text) => Nodes.AddRange(children);
        public string Name { get; set; } = "";
        public string Text { get => _text; set { _text = value ?? ""; TreeView?.Changed(); } }
        public object Tag { get; set; }
        public string ToolTipText { get; set; } = "";
        public int ImageIndex { get; set; } = -1;
        public int SelectedImageIndex { get; set; } = -1;
        public TreeNodeCollection Nodes { get; }
        public TreeNode Parent { get; internal set; }
        internal TreeView Tree;
        public TreeView TreeView => Parent == null ? Tree : Parent.TreeView;
        public bool IsExpanded { get; private set; }
        public bool IsSelected => TreeView?.SelectedNode == this;
        public int Level => Parent == null ? 0 : Parent.Level + 1;
        public int Index => (Parent?.Nodes ?? Tree?.Nodes)?.IndexOf(this) ?? -1;
        public string FullPath => Parent == null ? Text : Parent.FullPath + "\\" + Text;
        public void Expand() => Set(true);
        public void Collapse() => Set(false);
        public void Toggle() => Set(!IsExpanded);
        public void ExpandAll() { Expand(); foreach (TreeNode node in Nodes) node.ExpandAll(); }
        public void Remove() => (Parent?.Nodes ?? Tree?.Nodes)?.Remove(this);
        void Set(bool open)
        {
            IsExpanded = open;
            TreeView?.Changed();
        }
    }

    public class TreeNodeCollection : OwnedList<TreeNode>
    {
        readonly TreeNode _parent;
        readonly TreeView _tree;
        internal TreeNodeCollection(TreeNode parent, TreeView tree) => (_parent, _tree) = (parent, tree);
        public int Add(TreeNode node) => AddItem(node);
        public TreeNode Add(string text)
        {
            var node = new TreeNode(text);
            AddItem(node);
            return node;
        }
        public TreeNode Add(string key, string text)
        {
            TreeNode node = Add(text);
            node.Name = key;
            return node;
        }
        public void AddRange(params TreeNode[] nodes) => AddItems(nodes);
        public TreeNode this[string key] => Items.FirstOrDefault(node => string.Equals(node.Name, key, StringComparison.OrdinalIgnoreCase));
        public bool ContainsKey(string key) => this[key] != null;
        private protected override void Came(TreeNode item) => (item.Parent, item.Tree) = (_parent, _tree);
        private protected override void Left(TreeNode item) => (item.Parent, item.Tree) = (null, null);
        private protected override void Changed() => (_tree ?? _parent?.TreeView)?.Changed();
    }

    /// <summary>A double click or Enter opens and closes a node.</summary>
    public class TreeView : Control
    {
        TreeNode _selected;
        public TreeView() => Nodes = new TreeNodeCollection(null, this);
        protected override Size DefaultSize => new Size(121, 97);
        public TreeNodeCollection Nodes { get; }
        public ImageList ImageList { get; set; }
        public bool HideSelection { get; set; }
        public bool ShowLines { get; set; }
        public bool ShowPlusMinus { get; set; }
        public bool ShowRootLines { get; set; }
        public bool FullRowSelect { get; set; }
        public int Indent { get; set; }
        public int ItemHeight { get; set; }
        public BorderStyle BorderStyle { get; set; }
        public void BeginUpdate() { }
        public void EndUpdate() { }
        public void ExpandAll() { foreach (TreeNode node in Nodes) node.ExpandAll(); }
        public void CollapseAll() { foreach (TreeNode node in Nodes) node.Collapse(); }

        public event TreeViewEventHandler AfterSelect;
        public event TreeViewEventHandler AfterExpand;
        public event TreeViewEventHandler AfterCollapse;
        public event EventHandler DoubleClick;

        public TreeNode SelectedNode
        {
            get => _selected?.TreeView == this ? _selected : null;
            set
            {
                if (value == SelectedNode) return;
                _selected = value;
                for (TreeNode above = value?.Parent; above != null; above = above.Parent) above.Expand();
                AfterSelect?.Invoke(this, new TreeViewEventArgs(value));
                Changed();
            }
        }

        static IEnumerable<TreeNode> Open(TreeNodeCollection nodes) =>
            nodes.SelectMany(node => new[] { node }.Concat(node.IsExpanded ? Open(node.Nodes) : Enumerable.Empty<TreeNode>()));

        protected internal override void Draw(FormWriter form)
        {
            TreeNode[] rows = Open(Nodes).ToArray();
            int chosen = Array.IndexOf(rows, SelectedNode);
            form.Add("list", "", ClientRectangle, ("value", chosen < 0 ? null : (object)chosen),
                ("items", rows.Select(node => new string('\u00a0', 4 * node.Level) + (node.Nodes.Count == 0 ? "\u00a0\u00a0\u00a0" : node.IsExpanded ? "− " : "+ ") + node.Text).ToArray()));
        }

        protected internal override void Happened(FormEvent what)
        {
            TreeNode[] rows = Open(Nodes).ToArray();
            if (what.Row < 0 || what.Row >= rows.Length) return;
            TreeNode node = rows[what.Row];
            if (what.Kind != "opened")
            {
                SelectedNode = node;
                return;
            }
            if (node.Nodes.Count > 0)
            {
                node.Toggle();
                (node.IsExpanded ? AfterExpand : AfterCollapse)?.Invoke(this, new TreeViewEventArgs(node));
            }
            DoubleClick?.Invoke(this, EventArgs.Empty);
        }
    }
}
