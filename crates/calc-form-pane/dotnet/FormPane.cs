// A form of CalcForms in a task pane, for an Excel-DNA add-in. The same source shows it
//  - in Excel for Windows, in a custom task pane, by CalcFormsPane.dll (this folder's crate) beside the add-in;
//  - in DNA Calc, on each system it runs on, by the C API function xlDnaPane (DnaPane.cs).
// The form's text is FormText.cs.
// Derive a class from FormPane, draw the form from its fields, and change them when the person does something:
// what Draw gives is what the pane shows. calc-form-pane/dotnet/OrderPane is an example.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using ExcelDna.Integration;

namespace DnaCalc.Forms
{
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
