// Windows Forms in an Excel-DNA add-in, from one source for Excel and for DNA Calc. Compile this file into the add-in.
//  - The build for Windows (.NET Framework or net8.0-windows) keeps Microsoft's Windows Forms, and this adds what the
//    other build has under the same names: TaskPanes, FormHost.Run, ShowDialogAsync and MessageBox.ShowAsync.
//  - The build for DNA Calc on Linux and in a browser (net10.0) references DnaCalc.Forms.dll (Forms/ beside this
//    file), whose controls have the names of Windows Forms, and this connects them with DNA Calc's xlDnaPane.
// docs/architecture/PORTING_FORMS.md is the guide.

using System;
using System.Threading.Tasks;
using System.Windows.Forms;
using ExcelDna.Integration;
#if NETFRAMEWORK || WINDOWS
using ExcelDna.Integration.CustomUI;
#endif

namespace DnaCalc.Forms
{
    /// <summary>Puts a user control into a task pane.</summary>
    public static class TaskPanes
    {
        /// <summary>Make a pane that is not shown yet. Set its <see cref="TaskPane.Visible"/>, in a command.</summary>
        public static TaskPane Create(UserControl control, string title) => new TaskPane(control, title);
    }

#if NETFRAMEWORK || WINDOWS
    public sealed class TaskPane
    {
        readonly CustomTaskPane _pane;

        internal TaskPane(UserControl control, string title)
        {
            Control = control;
            _pane = CustomTaskPaneFactory.CreateCustomTaskPane(control, title);
            _pane.Width = control.Width;
            _pane.VisibleStateChange += _ => VisibleChanged?.Invoke(this, EventArgs.Empty);
        }

        public UserControl Control { get; }
        public bool Visible { get => _pane.Visible; set => _pane.Visible = value; }
        /// <summary>Also when the person has closed it.</summary>
        public event EventHandler VisibleChanged;
        public void Delete() => _pane.Delete();
    }

    public static class FormHost
    {
        /// <summary>Run what a command does with forms.</summary>
        public static void Run(Func<Task> action)
        {
            // Windows Forms' dialog boxes wait, so there is nothing left to do afterwards.
            Task done = action();
            if (done.IsFaulted) MessageBox.Show(ExcelWindow.Instance, done.Exception.GetBaseException().Message);
        }
    }

    /// <summary>Excel's window, as the owner of dialog boxes.</summary>
    sealed class ExcelWindow : IWin32Window
    {
        internal static readonly ExcelWindow Instance = new ExcelWindow();
        public IntPtr Handle => ExcelDnaUtil.WindowHandle;
    }

    /// <summary>The names under which DnaCalc.Forms shows dialog boxes, which it can't wait for.</summary>
    static class AwaitedBoxes
    {
        extension(Form form)
        {
            public Task<DialogResult> ShowDialogAsync() => Task.FromResult(form.ShowDialog(ExcelWindow.Instance));
        }

        extension(MessageBox)
        {
            public static Task<DialogResult> ShowAsync(string text, string caption = "", MessageBoxButtons buttons = MessageBoxButtons.OK,
                MessageBoxIcon icon = MessageBoxIcon.None, MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1) =>
                Task.FromResult(MessageBox.Show(ExcelWindow.Instance, text, caption, buttons, icon, defaultButton));

            public static Task<DialogResult> ShowAsync(IWin32Window owner, string text, string caption = "", MessageBoxButtons buttons = MessageBoxButtons.OK,
                MessageBoxIcon icon = MessageBoxIcon.None, MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1) =>
                Task.FromResult(MessageBox.Show(owner, text, caption, buttons, icon, defaultButton));
        }
    }
#else
    public sealed class TaskPane
    {
        readonly string _title;

        internal TaskPane(UserControl control, string title)
        {
            Control = control;
            _title = title;
            control.PaneClosed = () => VisibleChanged?.Invoke(this, EventArgs.Empty);
        }

        public UserControl Control { get; }
        public bool Visible
        {
            get => Control.IsInPane;
            set
            {
                if (value == Visible) return;
                if (value) Control.ShowInPane(_title);
                else Control.ClosePane();
                VisibleChanged?.Invoke(this, EventArgs.Empty);
            }
        }
        /// <summary>Also when the person has closed it.</summary>
        public event EventHandler VisibleChanged;
        public void Delete() => Control.Dispose();
    }

    public static class ExcelDnaForms
    {
        const string Command = "_DNA.FORMS.EVENT";

        /// <summary>DNA Calc runs this command after each thing the person does in a form.</summary>
        [ExcelCommand(Name = Command)]
        public static void FormsEvent() => FormHost.TakeEvents();

        // The first use of anything in the add-in runs it, so the add-in has nothing to call.
#pragma warning disable CA2255 // The file is compiled into the add-in itself.
        [System.Runtime.CompilerServices.ModuleInitializer]
#pragma warning restore CA2255
        internal static void Connect() => FormHost.Connect(
            (name, title, content) => DnaPane.Show(name, title, content, Command),
            DnaPane.NextEvent,
            // A page has no way to run a command soon.
            OperatingSystem.IsBrowser() ? null : action => ExcelAsyncUtil.QueueAsMacro(() => action()));
    }
#endif
}
