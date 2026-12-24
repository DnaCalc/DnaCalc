// A web page in a task pane, for an Excel-DNA add-in. The same source shows it
//  - in Excel for Windows, in a custom task pane, by Microsoft's WebView2 (package Microsoft.Web.WebView2);
//  - in DNA Calc, on each system it runs on, in a sandboxed frame, by the C API function xlDnaPane (DnaPane.cs).
// Page and add-in talk with the messages of WebView2, so a page made for WebView2 needs no change: its script calls
// chrome.webview.postMessage(value) and listens with chrome.webview.addEventListener("message", ...). DNA Calc has no
// host objects (AddHostObjectToScript), and its pane has no network: scripts, styles and pictures are in the page.
// Derive a class from HtmlPane. calc-form-pane/dotnet/HtmlPaneExample is an example.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using ExcelDna.Integration;

namespace DnaCalc.Forms
{
    public abstract class HtmlPane
    {
        static readonly Dictionary<string, HtmlPane> s_open = new Dictionary<string, HtmlPane>();
        readonly string _name, _title;
        Host _host;

        /// <param name="name">Tells the panes of one add-in apart.</param>
        protected HtmlPane(string name, string title)
        {
            _name = name;
            _title = title;
        }

        /// <summary>The web page, as HTML. In Excel it can be two million characters long.</summary>
        protected abstract string Page { get; }

        /// <summary>The page's script has posted a message, which is given as JSON. In DNA Calc this runs as a
        /// command of the add-in. In Excel it doesn't, so what works with the workbook goes through
        /// <see cref="InCommand"/>.</summary>
        protected abstract void MessageReceived(string json);

        /// <summary>The person has closed the pane. <see cref="Show"/> opens it again.</summary>
        protected virtual void Closed() { }

        public bool IsOpen => _host != null && _host.IsOpen;

        /// <summary>Show the pane, with its page as at the start if it was closed. Call it from a command.</summary>
        public void Show()
        {
            if (IsOpen) return;
            if (_host == null) _host = DnaPane.IsThere() ? new DnaCalcHost(this) : NewExcelHost();
            s_open[_name] = this;
            _host.Show(Page);
        }

        public void Close()
        {
            _host?.Close();
            _host = null;
            s_open.Remove(_name);
        }

        /// <summary>Post a message, given as JSON, to the page. Post the first in answer to one from the page,
        /// which is then there to hear it.</summary>
        public void PostJson(string json) => _host?.Post(json);

        /// <summary>Post a text to the page.</summary>
        public void PostText(string text) => PostJson(Quote(text));

        /// <summary>The text of a message that is a text, else null.</summary>
        protected static string TextOf(string json)
        {
            int at = 0;
            return json.StartsWith("\"") ? FormEvent.ReadText(json, ref at) : null;
        }

        /// <summary>A text as JSON.</summary>
        protected static string Quote(string text)
        {
            var json = new StringBuilder("\"");
            foreach (char letter in text)
            {
                if (letter == '"' || letter == '\\') json.Append('\\').Append(letter);
                else if (letter < ' ') json.Append("\\u").Append(((int)letter).ToString("x4"));
                else json.Append(letter);
            }
            return json.Append('"').ToString();
        }

        /// <summary>Work with the workbook, which the C API and the object model allow in commands only.</summary>
        protected void InCommand(Action work)
        {
            if (_host is DnaCalcHost) work();
            else ExcelAsyncUtil.QueueAsMacro(() => work());
        }

        /// <summary>Let the person undo what the add-in has just written. Excel empties its undo list when an add-in
        /// writes to the workbook; this puts one step there, which runs the add-in's command
        /// <paramref name="command"/>. Call it last in <see cref="InCommand"/>. DNA Calc undoes the writing itself.</summary>
        protected void OfferUndo(string text, string command)
        {
            if (_host is DnaCalcHost) return;
            object excel = ExcelDnaUtil.Application;
            excel.GetType().InvokeMember("OnUndo", System.Reflection.BindingFlags.InvokeMethod, null, excel, new object[] { text, command });
        }

        /// <summary>DNA Calc runs this command after each thing that happens in a pane.</summary>
        [ExcelCommand(Name = DnaCalcHost.Command)]
        public static void HtmlPaneEvent()
        {
            foreach (HtmlPane pane in s_open.Values.ToArray()) (pane._host as DnaCalcHost)?.TakeEvents();
        }

        abstract class Host
        {
            public abstract void Show(string page);
            public abstract void Post(string json);
            public abstract void Close();
            public abstract bool IsOpen { get; }
        }

        sealed class DnaCalcHost : Host
        {
            internal const string Command = "_HTML.PANE.EVENT";
            readonly HtmlPane _pane;
            bool _shown;

            internal DnaCalcHost(HtmlPane pane) => _pane = pane;

            public override bool IsOpen => _shown;

            public override void Show(string page)
            {
                Give("html:" + page);
                _shown = true;
            }

            public override void Post(string json) => Give("message:" + json);

            public override void Close() => Give("");

            void Give(string content) => DnaPane.Show(_pane._name, _pane._title, content, Command);

            internal void TakeEvents()
            {
                while (DnaPane.NextEvent(_pane._name) is string json)
                {
                    FormEvent what = FormEvent.Read(json);
                    if (what.Kind == "message")
                    {
                        // Nothing else tells of an exception in a command that nobody started by hand.
                        try { _pane.MessageReceived(what.Text); }
                        catch (Exception why) { Console.Error.WriteLine(why); }
                    }
                    else if (what.Kind == "closed")
                    {
                        _shown = false;
                        _pane.Closed();
                    }
                }
            }
        }

#if NETFRAMEWORK || WINDOWS
        Host NewExcelHost() => new ExcelHost(this);

        sealed class ExcelHost : Host
        {
            readonly HtmlPane _pane;
            ExcelDna.Integration.CustomUI.CustomTaskPane _taskPane;
            WebViewControl _control;

            internal ExcelHost(HtmlPane pane) => _pane = pane;

            public override bool IsOpen => _taskPane != null && _taskPane.Visible;

            public override void Show(string page)
            {
                if (_taskPane == null)
                {
                    _control = new WebViewControl(Hear);
                    _taskPane = ExcelDna.Integration.CustomUI.CustomTaskPaneFactory.CreateCustomTaskPane(_control, _pane._title);
                    _taskPane.Width = 300;
                    // Excel hides a pane that the person closes.
                    _taskPane.VisibleStateChange += pane => { if (!pane.Visible) _pane.Closed(); };
                }
                _control.Open(page);
                _taskPane.Visible = true;
            }

            public override void Post(string json) => _control.Post(json);

            public override void Close()
            {
                _taskPane?.Delete();
                _taskPane = null;
                _control?.Dispose();
            }

            void Hear(string json)
            {
                // An exception may not leave through the browser's code.
                try { _pane.MessageReceived(json); }
                catch (Exception why) { System.Diagnostics.Trace.TraceError(why.ToString()); }
            }
        }
#else
        static Host NewExcelHost() => throw new PlatformNotSupportedException("This program shows no task panes of add-ins.");
#endif
    }

#if NETFRAMEWORK || WINDOWS
    [System.Runtime.InteropServices.ComVisible(true)]
    public interface IWebViewControl { }

    /// <summary>The control that Excel's task pane holds. .NET needs the interface to be named for that.</summary>
    [System.Runtime.InteropServices.ComVisible(true)]
    [System.Runtime.InteropServices.ComDefaultInterface(typeof(IWebViewControl))]
    public sealed class WebViewControl : System.Windows.Forms.UserControl, IWebViewControl
    {
        readonly Microsoft.Web.WebView2.WinForms.WebView2 _view = new Microsoft.Web.WebView2.WinForms.WebView2();
        readonly System.Threading.Tasks.Task _ready;

        internal WebViewControl(Action<string> hear)
        {
            _view.Dock = System.Windows.Forms.DockStyle.Fill;
            Controls.Add(_view);
            _view.WebMessageReceived += (_, message) => hear(message.WebMessageAsJson);
            _ready = Start();
        }

        async System.Threading.Tasks.Task Start()
        {
            // Beside Excel's program, where WebView2 would keep its files, nothing may be written.
            string folder = System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "DnaCalc", "HtmlPane");
            // The native loader lies where the build puts it: runtimes\win-x64\native beside the .xll.
            string system = Environment.Is64BitProcess ? "win-x64" : "win-x86";
            string loader = System.IO.Path.Combine(System.IO.Path.GetDirectoryName(ExcelDnaUtil.XllPath), "runtimes", system, "native");
            if (System.IO.Directory.Exists(loader)) Microsoft.Web.WebView2.Core.CoreWebView2Environment.SetLoaderDllFolderPath(loader);
            var environment = await Microsoft.Web.WebView2.Core.CoreWebView2Environment.CreateAsync(null, folder);
            await _view.EnsureCoreWebView2Async(environment);
        }

        internal async void Open(string page)
        {
            try
            {
                await _ready;
                _view.NavigateToString(page);
            }
            catch (Exception why)
            {
                _view.Visible = false;
                Controls.Add(new System.Windows.Forms.Label { Dock = System.Windows.Forms.DockStyle.Fill, Text = "The page can't be shown: " + why.Message });
            }
        }

        internal void Post(string json) => _view.CoreWebView2?.PostWebMessageAsJson(json);

        // WebView2 in Excel gets the keyboard only when it is given the focus itself on a click
        // (github.com/govert/BrowserPane, MicrosoftEdge/WebView2Feedback issue 951).
        protected override void WndProc(ref System.Windows.Forms.Message message)
        {
            base.WndProc(ref message);
            const int ParentNotify = 0x0210, LeftDown = 0x0201, RightDown = 0x0204, MiddleDown = 0x0207;
            int what = (int)(message.WParam.ToInt64() & 0xFFFF);
            if (message.Msg == ParentNotify && (what == LeftDown || what == RightDown || what == MiddleDown) && _view.CanFocus) _view.Focus();
        }
    }
#endif
}
