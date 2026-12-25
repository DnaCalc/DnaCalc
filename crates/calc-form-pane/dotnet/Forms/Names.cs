// Enumerations and small types of Windows Forms with Microsoft's names and numbers.

using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Drawing;

namespace System.Windows.Forms
{
    public enum DialogResult { None, OK, Cancel, Abort, Retry, Ignore, Yes, No }
    public enum MessageBoxButtons { OK, OKCancel, AbortRetryIgnore, YesNoCancel, YesNo, RetryCancel }
    public enum MessageBoxIcon
    {
        None = 0, Hand = 16, Stop = 16, Error = 16, Question = 32, Exclamation = 48, Warning = 48, Asterisk = 64, Information = 64
    }
    public enum MessageBoxDefaultButton { Button1 = 0, Button2 = 256, Button3 = 512 }
    [Flags]
    public enum AnchorStyles { None = 0, Top = 1, Bottom = 2, Left = 4, Right = 8 }
    public enum DockStyle { None, Top, Bottom, Left, Right, Fill }
    public enum BorderStyle { None, FixedSingle, Fixed3D }
    public enum FormBorderStyle { None, FixedSingle, Fixed3D, FixedDialog, Sizable, FixedToolWindow, SizableToolWindow }
    public enum FormStartPosition { Manual, CenterScreen, WindowsDefaultLocation, WindowsDefaultBounds, CenterParent }
    public enum AutoScaleMode { None, Font, Dpi, Inherit }
    public enum AutoSizeMode { GrowAndShrink, GrowOnly }
    public enum HorizontalAlignment { Left, Right, Center }
    public enum ScrollBars { None, Horizontal, Vertical, Both }
    public enum CharacterCasing { Normal, Upper, Lower }
    public enum CheckState { Unchecked, Checked, Indeterminate }
    public enum ComboBoxStyle { Simple, DropDown, DropDownList }
    public enum SelectionMode { None, One, MultiSimple, MultiExtended }
    public enum FlatStyle { Flat, Popup, Standard, System }
    public enum Orientation { Horizontal, Vertical }
    public enum FlowDirection { LeftToRight, TopDown, RightToLeft, BottomUp }
    public enum SizeType { AutoSize, Absolute, Percent }
    public enum View { LargeIcon, Details, SmallIcon, List, Tile }
    public enum ColumnHeaderStyle { None, Nonclickable, Clickable }
    public enum SortOrder { None, Ascending, Descending }
    public enum DateTimePickerFormat { Long = 1, Short = 2, Time = 4, Custom = 8 }
    public enum PictureBoxSizeMode { Normal, StretchImage, AutoSize, CenterImage, Zoom }
    public enum ImageLayout { None, Tile, Center, Stretch, Zoom }
    public enum RightToLeft { No, Yes, Inherit }
    public enum ImeMode { NoControl = 0, On = 1, Off = 2, Disable = 3, Inherit = -1 }
    public enum CloseReason { None, WindowsShutDown, MdiFormClosing, UserClosing, TaskManagerClosing, FormOwnerClosing, ApplicationExitCall }
    public enum LeftRightAlignment { Left, Right }
    public enum ColorDepth { Depth4Bit = 4, Depth8Bit = 8, Depth16Bit = 16, Depth24Bit = 24, Depth32Bit = 32 }
    public enum TabAlignment { Top, Bottom, Left, Right }
    public enum DataGridViewSelectionMode { CellSelect, FullRowSelect, FullColumnSelect, RowHeaderSelect, ColumnHeaderSelect }
    public enum DataGridViewColumnHeadersHeightSizeMode { EnableResizing, DisableResizing, AutoSize }
    public enum DataGridViewAutoSizeColumnsMode
    {
        None = 1, ColumnHeader = 2, AllCellsExceptHeader = 4, AllCells = 6, DisplayedCellsExceptHeader = 8, DisplayedCells = 10, Fill = 16
    }
    public enum DataGridViewAutoSizeColumnMode
    {
        NotSet = 0, None = 1, ColumnHeader = 2, AllCellsExceptHeader = 4, AllCells = 6, DisplayedCellsExceptHeader = 8, DisplayedCells = 10, Fill = 16
    }
    public enum TextImageRelation { Overlay = 0, ImageAboveText = 1, TextAboveImage = 2, ImageBeforeText = 4, TextBeforeImage = 8 }

    public interface IWin32Window
    {
        IntPtr Handle { get; }
    }

    public interface IButtonControl
    {
        DialogResult DialogResult { get; set; }
        void NotifyDefault(bool value);
        void PerformClick();
    }

    public struct Padding
    {
        public Padding(int all) : this(all, all, all, all) { }

        public Padding(int left, int top, int right, int bottom)
        {
            Left = left;
            Top = top;
            Right = right;
            Bottom = bottom;
        }

        public int Left { get; set; }
        public int Top { get; set; }
        public int Right { get; set; }
        public int Bottom { get; set; }
        public int All => Left == Top && Left == Right && Left == Bottom ? Left : -1;
        public readonly int Horizontal => Left + Right;
        public readonly int Vertical => Top + Bottom;
        public static readonly Padding Empty = new Padding(0);
    }

    /// <summary>A message of a window of Windows. None comes.</summary>
    public struct Message
    {
        public IntPtr HWnd { get; set; }
        public int Msg { get; set; }
        public IntPtr WParam { get; set; }
        public IntPtr LParam { get; set; }
        public IntPtr Result { get; set; }
    }

    /// <summary>The pointer's shape stays the program's own.</summary>
    public sealed class Cursor
    {
        public static Cursor Current { get; set; }
    }

    public static class Cursors
    {
        public static Cursor Default { get; } = new Cursor();
        public static Cursor WaitCursor { get; } = new Cursor();
        public static Cursor AppStarting { get; } = new Cursor();
        public static Cursor Hand { get; } = new Cursor();
        public static Cursor Arrow { get; } = new Cursor();
        public static Cursor IBeam { get; } = new Cursor();
    }

    public delegate void FormClosingEventHandler(object sender, FormClosingEventArgs e);
    public delegate void FormClosedEventHandler(object sender, FormClosedEventArgs e);
    public delegate void LinkLabelLinkClickedEventHandler(object sender, LinkLabelLinkClickedEventArgs e);
    public delegate void ItemCheckEventHandler(object sender, ItemCheckEventArgs e);
    public delegate void ItemCheckedEventHandler(object sender, ItemCheckedEventArgs e);
    public delegate void ColumnClickEventHandler(object sender, ColumnClickEventArgs e);
    public delegate void ListViewItemSelectionChangedEventHandler(object sender, ListViewItemSelectionChangedEventArgs e);
    public delegate void TreeViewEventHandler(object sender, TreeViewEventArgs e);
    public delegate void DataGridViewCellEventHandler(object sender, DataGridViewCellEventArgs e);

    public class FormClosingEventArgs : CancelEventArgs
    {
        public FormClosingEventArgs(CloseReason closeReason, bool cancel) : base(cancel) => CloseReason = closeReason;
        public CloseReason CloseReason { get; }
    }

    public class FormClosedEventArgs : EventArgs
    {
        public FormClosedEventArgs(CloseReason closeReason) => CloseReason = closeReason;
        public CloseReason CloseReason { get; }
    }

    public class LinkLabelLinkClickedEventArgs : EventArgs { }

    public class ItemCheckEventArgs : EventArgs
    {
        public ItemCheckEventArgs(int index, CheckState newCheckValue, CheckState currentValue)
        {
            Index = index;
            NewValue = newCheckValue;
            CurrentValue = currentValue;
        }

        public int Index { get; }
        public CheckState NewValue { get; set; }
        public CheckState CurrentValue { get; }
    }

    public class ItemCheckedEventArgs : EventArgs
    {
        public ItemCheckedEventArgs(ListViewItem item) => Item = item;
        public ListViewItem Item { get; }
    }

    public class ColumnClickEventArgs : EventArgs
    {
        public ColumnClickEventArgs(int column) => Column = column;
        public int Column { get; }
    }

    public class ListViewItemSelectionChangedEventArgs : EventArgs
    {
        public ListViewItemSelectionChangedEventArgs(ListViewItem item, int itemIndex, bool isSelected)
        {
            Item = item;
            ItemIndex = itemIndex;
            IsSelected = isSelected;
        }

        public ListViewItem Item { get; }
        public int ItemIndex { get; }
        public bool IsSelected { get; }
    }

    public class TreeViewEventArgs : EventArgs
    {
        public TreeViewEventArgs(TreeNode node) => Node = node;
        public TreeNode Node { get; }
    }

    public class DataGridViewCellEventArgs : EventArgs
    {
        public DataGridViewCellEventArgs(int columnIndex, int rowIndex)
        {
            ColumnIndex = columnIndex;
            RowIndex = rowIndex;
        }

        public int ColumnIndex { get; }
        public int RowIndex { get; }
    }

    /// <summary>A list that tells its owner of each change.</summary>
    public abstract class OwnedList<T> : IList<T>, IList
    {
        private protected readonly List<T> Items = new List<T>();

        /// <summary>`item` came to or left the list. For a list that is sorted or cleared it is told once for each.</summary>
        private protected virtual void Came(T item) { }
        private protected virtual void Left(T item) { }
        private protected abstract void Changed();

        public int Count => Items.Count;
        public bool IsReadOnly => false;
        public virtual T this[int index]
        {
            get => Items[index];
            set
            {
                T before = Items[index];
                Items[index] = value;
                Left(before);
                Came(value);
                Changed();
            }
        }

        private protected int AddItem(T item)
        {
            Items.Add(item);
            Came(item);
            Changed();
            return Items.LastIndexOf(item);
        }

        private protected void AddItems(IEnumerable<T> items)
        {
            foreach (T item in new List<T>(items))
            {
                Items.Add(item);
                Came(item);
            }
            Changed();
        }

        void ICollection<T>.Add(T item) => AddItem(item);

        public virtual void Insert(int index, T item)
        {
            Items.Insert(index, item);
            Came(item);
            Changed();
        }

        public virtual void Clear()
        {
            T[] before = Items.ToArray();
            Items.Clear();
            foreach (T item in before) Left(item);
            Changed();
        }

        public bool Remove(T item)
        {
            int at = Items.IndexOf(item);
            if (at >= 0) RemoveAt(at);
            return at >= 0;
        }

        public virtual void RemoveAt(int index)
        {
            T item = Items[index];
            Items.RemoveAt(index);
            Left(item);
            Changed();
        }

        public bool Contains(T item) => Items.Contains(item);
        public int IndexOf(T item) => Items.IndexOf(item);
        public void CopyTo(T[] array, int arrayIndex) => Items.CopyTo(array, arrayIndex);
        public IEnumerator<T> GetEnumerator() => Items.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => Items.GetEnumerator();

        bool IList.IsFixedSize => false;
        bool ICollection.IsSynchronized => false;
        object ICollection.SyncRoot => this;
        object IList.this[int index] { get => this[index]; set => this[index] = (T)value; }
        int IList.Add(object value) => AddItem((T)value);
        bool IList.Contains(object value) => value is T item && Contains(item);
        int IList.IndexOf(object value) => value is T item ? IndexOf(item) : -1;
        void IList.Insert(int index, object value) => Insert(index, (T)value);
        void IList.Remove(object value) { if (value is T item) Remove(item); }
        void ICollection.CopyTo(Array array, int index) => ((ICollection)Items).CopyTo(array, index);
    }
}
