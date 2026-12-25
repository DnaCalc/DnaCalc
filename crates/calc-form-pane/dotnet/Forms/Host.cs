// Where forms are shown, and what the person does in them comes back. FormHost.Connect gives the library DNA Calc's
// C API function xlDnaPane (calc-xll-abi/include/xlcall.h): ../ExcelDnaForms.cs for an Excel-DNA add-in. A COM
// add-in needs nothing, because DNA Calc's loader for those leaves the way in the program's AppContext.

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace DnaCalc.Forms
{
    public static class FormHost
    {
        static Action<string, string, string> s_show;
        static Func<string, string> s_next;
        static Action<Action> s_later;

        /// <summary>Whether forms can be shown, which they can in a program that has xlDnaPane.</summary>
        public static bool IsConnected => s_show != null || TryConnect();

        /// <param name="show">Shows (name, title, content), as xlDnaPane does, with a command that calls <see cref="TakeEvents"/>.</param>
        /// <param name="next">The next event of the pane of this name as JSON, or null.</param>
        /// <param name="later">Runs an action in a command, soon. Without it what an awaited task changes after its
        /// event has ended is shown with the next event.</param>
        public static void Connect(Action<string, string, string> show, Func<string, string> next, Action<Action> later = null)
        {
            s_show = show;
            s_next = next;
            s_later = later;
        }

        static bool TryConnect()
        {
            var connects = AppContext.GetData("DnaCalc.Forms.Connect") as ConditionalWeakTable<AssemblyLoadContext, Func<Action, object[]>>;
            AssemblyLoadContext own = AssemblyLoadContext.GetLoadContext(typeof(FormHost).Assembly);
            if (connects == null || own == null || !connects.TryGetValue(own, out var connect)) return false;
            object[] ways = connect(TakeEvents);
            Connect((Action<string, string, string>)ways[0], (Func<string, string>)ways[1], ways.Length > 2 ? ways[2] as Action<Action> : null);
            return true;
        }

        /// <summary>Tell the forms what the person has done. DNA Calc's command for them calls it.</summary>
        public static void TakeEvents()
        {
            Guarded(() =>
            {
                foreach (Shown shown in Shown.All.ToArray()) shown.TakeEvents();
                foreach (var question in s_questions.ToArray())
                {
                    while (s_next(question.Key) is string json)
                    {
                        s_questions.Remove(question.Key);
                        Answer(question.Value, (DialogResult)FormEvent.Read(json).Row);
                    }
                }
            });
        }

        /// <summary>Do something that shows forms, from a command of the add-in. It can await dialog boxes, and an exception is
        /// told to the person, which one of an `async void` command is not.</summary>
        public static void Run(Func<Task> action) => Guarded(async () => await action());

        /// <summary>Go on with the code that awaits a box, now, in this command.</summary>
        internal static void Answer(TaskCompletionSource<DialogResult> box, DialogResult answer)
        {
            // An await in a command had no context, and .NET would take it to another thread if there were one here.
            SynchronizationContext before = SynchronizationContext.Current;
            SynchronizationContext.SetSynchronizationContext(null);
            try
            {
                box.TrySetResult(answer);
            }
            finally
            {
                SynchronizationContext.SetSynchronizationContext(before);
            }
        }

        static readonly Dictionary<string, TaskCompletionSource<DialogResult>> s_questions = new Dictionary<string, TaskCompletionSource<DialogResult>>();
        // Several add-ins can each have their own copy of this library.
        static readonly string s_own = Guid.NewGuid().ToString("N").Substring(0, 8);
        static int s_names;

        internal static string NewName(string word) => $"{word} {s_own} {++s_names}";
        internal static string Next(string name) => s_next(name);

        internal static void Show(string name, string title, string content)
        {
            if (!IsConnected) throw new InvalidOperationException("There is no program to show the form in. Call FormHost.Connect when the add-in opens.");
            s_show(name, title, content);
        }

        internal static Task<DialogResult> Ask(string text, string caption, MessageBoxButtons buttons, MessageBoxIcon icon, MessageBoxDefaultButton first)
        {
            string name = NewName("box");
            string picture = icon switch
            {
                MessageBoxIcon.Error => "\"Critical\"",
                MessageBoxIcon.Question => "\"Question\"",
                MessageBoxIcon.Warning => "\"Exclamation\"",
                MessageBoxIcon.Information => "\"Information\"",
                _ => "null",
            };
            string box = $"{{\"text\":{FormDrawing.Text(text ?? "")},\"title\":{(string.IsNullOrEmpty(caption) ? "null" : FormDrawing.Text(caption))},\"buttons\":\"{(buttons == MessageBoxButtons.OK ? "Ok" : buttons == MessageBoxButtons.OKCancel ? "OkCancel" : buttons.ToString())}\",\"icon\":{picture},\"default\":{(int)first / 256 + 1}}}";
            Show(name, "", "box:" + box);
            var answer = new TaskCompletionSource<DialogResult>();
            s_questions[name] = answer;
            return answer.Task;
        }

        /// <summary>Do something soon, in a command where there can be one.</summary>
        internal static void Later(Action action)
        {
            if (s_later == null) Guarded(action);
            else s_later(() => Guarded(action));
        }

        internal static bool HasLater => s_later != null;

        static readonly Queue<Action> s_afterwards = new Queue<Action>();

        /// <summary>Do it when the handler that runs now has ended, as a form closes in Windows Forms.</summary>
        internal static void Afterwards(Action action)
        {
            if (Telling) s_afterwards.Enqueue(action);
            else Guarded(action);
        }

        // Whether an event is being told, after which everything is shown anew.
        static int s_telling, s_thread;
        internal static bool Telling => s_telling > 0 && s_thread == Environment.CurrentManagedThreadId;

        /// <summary>Run the add-in's code. An exception it doesn't catch is told to the person, as Windows Forms does.</summary>
        internal static void Guarded(Action action)
        {
            SynchronizationContext before = SynchronizationContext.Current;
            SynchronizationContext.SetSynchronizationContext(FormContext.Instance);
            s_telling++;
            s_thread = Environment.CurrentManagedThreadId;
            try
            {
                action();
                if (s_telling == 1) while (s_afterwards.Count > 0) s_afterwards.Dequeue()();
            }
            catch (Exception why)
            {
                while (why is System.Reflection.TargetInvocationException && why.InnerException != null) why = why.InnerException;
                Console.Error.WriteLine(why);
                Ask(why.Message, "", MessageBoxButtons.OK, MessageBoxIcon.Error, MessageBoxDefaultButton.Button1);
            }
            finally
            {
                SynchronizationContext.SetSynchronizationContext(before);
                if (s_telling == 1) foreach (Shown shown in Shown.All.ToArray()) shown.ShowIfStale();
                s_telling--;
            }
        }

        /// <summary>Brings what follows an await back into a command, and tells the person of an exception in an
        /// `async void` handler.</summary>
        sealed class FormContext : SynchronizationContext
        {
            internal static readonly FormContext Instance = new FormContext();
            public override void Post(SendOrPostCallback d, object state)
            {
                if (Telling) Guarded(() => d(state));
                else Later(() => d(state));
            }

            public override void Send(SendOrPostCallback d, object state) => d(state);
            public override SynchronizationContext CreateCopy() => this;
        }
    }

    /// <summary>A control that is on the screen: a user control in a pane, or a form in a dialog box.</summary>
    sealed class Shown
    {
        internal static readonly List<Shown> All = new List<Shown>();
        readonly string _name;
        readonly ContainerControl _root;
        readonly bool _dialog;
        readonly Dictionary<string, Control> _ids = new Dictionary<string, Control>();
        readonly double _scale;
        readonly List<string> _sends = new List<string>();
        string _title, _last;
        bool _stale, _asked;
        Size _designed;

        internal Shown(string name, ContainerControl root, bool dialog)
        {
            _name = name;
            _root = root;
            _dialog = dialog;
            _designed = root.Size;
            _scale = root.DesignScale;
        }

        internal static Shown Of(Control control)
        {
            if (All.Count == 0) return null;
            Control root = control.Root;
            foreach (Shown shown in All) if (shown._root == root) return shown;
            return null;
        }

        internal void Open(string title)
        {
            _title = title;
            All.Add(this);
            _root.OpenedWithChildren();
            Show(true);
        }

        internal string Title { set { _title = value; Stale(); } }

        internal void Close()
        {
            if (All.Remove(this)) FormHost.Show(_name, "", "");
        }

        /// <summary>It will be shown anew when the add-in's code has ended.</summary>
        internal void Stale()
        {
            _stale = true;
            if (FormHost.Telling || _asked || !FormHost.HasLater) return;
            _asked = true;
            FormHost.Later(() => _asked = false);
        }

        internal void ShowIfStale()
        {
            if (!_stale || !All.Contains(this)) return;
            try
            {
                Show(false);
            }
            catch (Exception why)
            {
                // Outside a command nothing can be shown. The next event shows it.
                Console.Error.WriteLine(why.Message);
            }
        }

        /// <param name="always">Even when it is the same as before, since the person may have changed what is shown.</param>
        internal void Show(bool always)
        {
            _root.Hold();
            _root.Lay(new Rectangle(Point.Empty, _root.Size));
            string form = new FormWriter(_ids, _scale).Write(_root, _title);
            if (always || form != _last) FormHost.Show(_name, _title, (_dialog ? "dialog:" : "") + form);
            _stale = false;
            _last = form;
            foreach (string content in _sends) FormHost.Show(_name, _title, content);
            _sends.Clear();
        }

        internal void Send(string content)
        {
            _sends.Add(content);
            Stale();
            if (!FormHost.Telling) Show(false);
        }

        internal void TakeEvents()
        {
            bool any = false;
            while (All.Contains(this) && FormHost.Next(_name) is string json)
            {
                FormEvent what = FormEvent.Read(json);
                any |= what.Kind != "closed";
                // One handler's exception does not keep the others from their events.
                FormHost.Guarded(() => Take(what));
            }
            if (any && All.Contains(this)) Show(true);
        }

        void Take(FormEvent what)
        {
            switch (what.Kind)
            {
                case "closed":
                    All.Remove(this);
                    _root.ClosedByPerson();
                    break;
                case "resized":
                    _root.Hold();
                    // A pane that is lower than the control was designed scrolls.
                    int least = _root.MinimumSize.Height > 0 ? _root.MinimumSize.Height : _designed.Height;
                    double pixels = 1 / (0.75 * _scale);
                    _root.Lay(new Rectangle(0, 0, (int)(what.Width * pixels), Math.Max((int)(what.Height * pixels), least)));
                    break;
                case "accept": _root.Accept(); break;
                case "cancel": _root.Cancel(); break;
                case "closing": _root.AskedToClose(); break;
                default:
                    int part = what.Id.IndexOf('.');
                    if (_ids.TryGetValue(part < 0 ? what.Id : what.Id.Substring(0, part), out Control control)) control.Happened(what);
                    break;
            }
        }
    }
}
