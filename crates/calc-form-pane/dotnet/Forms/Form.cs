using System.ComponentModel;
using System.Drawing;
using System.Threading.Tasks;
using DnaCalc.Forms;

namespace System.Windows.Forms
{
    public class ContainerControl : Control
    {
        public SizeF AutoScaleDimensions { get; set; }
        public AutoScaleMode AutoScaleMode { get; set; }
        public bool AutoScroll { get; set; }
        public Size AutoScrollMinSize { get; set; }
        public Size AutoScrollMargin { get; set; }
        public AutoSizeMode AutoSizeMode { get; set; }
        public Control ActiveControl { get; set; }
        public override bool AutoSize { get => false; set { } }

        /// <summary>What a pixel of the Designer file is at 96 pixels to the inch: a form that was designed on a screen with
        /// larger text has larger numbers.</summary>
        internal double DesignScale
        {
            get
            {
                float width = AutoScaleDimensions.Width, height = AutoScaleDimensions.Height;
                if (AutoScaleMode == AutoScaleMode.Dpi && width > 0) return 96 / width;
                // Of the usual fonts a letter is 13, 15 or 16 high at 96 pixels, 20 at 120, 25 at 144 and 30 at 192.
                if (AutoScaleMode != AutoScaleMode.Font || height < 16 || height == 16 && width < 8) return 1;
                return height <= 20 ? 0.8 : height < 26 && width <= 10 ? 1 / 1.5 : 0.5;
            }
        }

        internal virtual void Accept() { }
        internal virtual void Cancel() { }
        internal virtual void AskedToClose() { }
        internal virtual void ClosedByPerson() { }

        public event EventHandler Load;
        protected virtual void OnLoad(EventArgs e) => Load?.Invoke(this, e);
        bool _loaded;

        internal void LoadOnce()
        {
            if (_loaded) return;
            _loaded = true;
            FormHost.Guarded(() => OnLoad(EventArgs.Empty));
        }
    }

    /// <summary>What a task pane shows. TaskPanes.Create puts it in one.</summary>
    public class UserControl : ContainerControl
    {
        Shown _shown;
        protected override Size DefaultSize => new Size(150, 150);
        public BorderStyle BorderStyle { get; set; }

        /// <summary>The name of its pane in the add-in.</summary>
        [Browsable(false)]
        public string PaneName { get; } = FormHost.NewName("pane");
        /// <summary>Called when the person has closed the pane.</summary>
        [Browsable(false)]
        public Action PaneClosed { get; set; }
        [Browsable(false)]
        public bool IsInPane => _shown != null;

        public void ShowInPane(string title)
        {
            if (_shown != null)
            {
                _shown.Title = title;
                return;
            }
            LoadOnce();
            _shown = new Shown(PaneName, this, false);
            _shown.Open(title);
        }

        public void ClosePane()
        {
            _shown?.Close();
            _shown = null;
        }

        internal override void ClosedByPerson()
        {
            _shown = null;
            PaneClosed?.Invoke();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) ClosePane();
            base.Dispose(disposing);
        }
    }

    public class Form : ContainerControl
    {
        DnaCalc.Forms.Shown _shown;
        TaskCompletionSource<DialogResult> _answer;
        DialogResult _result;
        protected override Size DefaultSize => new Size(300, 300);

        public IButtonControl AcceptButton { get; set; }
        public IButtonControl CancelButton { get; set; }

        // Kept, and not shown: a dialog box stands in the middle of the window and has one button to close it.
        public FormBorderStyle FormBorderStyle { get; set; } = FormBorderStyle.Sizable;
        public FormStartPosition StartPosition { get; set; }
        public bool MaximizeBox { get; set; } = true;
        public bool MinimizeBox { get; set; } = true;
        public bool ControlBox { get; set; } = true;
        public bool ShowIcon { get; set; } = true;
        public bool ShowInTaskbar { get; set; } = true;
        public bool HelpButton { get; set; }
        public bool TopMost { get; set; }
        public Icon Icon { get; set; }

        public event FormClosingEventHandler FormClosing;
        public event FormClosedEventHandler FormClosed;
        public event EventHandler Shown;
        protected virtual void OnFormClosing(FormClosingEventArgs e) => FormClosing?.Invoke(this, e);
        protected virtual void OnFormClosed(FormClosedEventArgs e) => FormClosed?.Invoke(this, e);
        protected virtual void OnShown(EventArgs e) => Shown?.Invoke(this, e);
        /// <summary>The button that closes a dialog box, as the person sees it, answers Cancel.</summary>
        public bool Modal => _answer != null;

        /// <summary>The answer of a dialog box. Setting it closes the box when the handler has ended.</summary>
        public DialogResult DialogResult
        {
            get => _result;
            set
            {
                _result = value;
                if (_answer != null && value != DialogResult.None) CloseSoon(CloseReason.None);
            }
        }

        /// <summary>A button with an answer was pressed: the box closes with it after `click`, unless that sets None.</summary>
        internal void Answer(DialogResult answer, Action click)
        {
            DialogResult = answer;
            click();
        }

        public override string Text
        {
            get => base.Text;
            set { base.Text = value; if (_shown != null) _shown.Title = base.Text; }
        }

        /// <summary>Show it as a dialog box, and give its answer when it is closed.</summary>
        public Task<DialogResult> ShowDialogAsync()
        {
            if (_shown != null) throw new InvalidOperationException("The form is on the screen already.");
            _result = DialogResult.None;
            _answer = new TaskCompletionSource<DialogResult>();
            Task<DialogResult> answer = _answer.Task;
            Open(true);
            return answer;
        }

        public Task<DialogResult> ShowDialogAsync(IWin32Window owner) => ShowDialogAsync();

        const string Wait = "DNA Calc can't stop an add-in's code while a dialog box is open. Write `await form.ShowDialogAsync()` in an async method.";
        [Obsolete(Wait, true)]
        public DialogResult ShowDialog() => throw new NotSupportedException(Wait);
        [Obsolete(Wait, true)]
        public DialogResult ShowDialog(IWin32Window owner) => throw new NotSupportedException(Wait);

        /// <summary>Show it beside the sheet, which stays in use: DNA Calc has no loose windows for add-ins.</summary>
        public new void Show()
        {
            if (_shown == null) Open(false);
        }
        public void Show(IWin32Window owner) => Show();
        public void Activate() { }

        void Open(bool dialog)
        {
            LoadOnce();
            _shown = new DnaCalc.Forms.Shown(FormHost.NewName("form"), this, dialog);
            try
            {
                _shown.Open(Text);
            }
            catch
            {
                DnaCalc.Forms.Shown.All.Remove(_shown);
                _shown = null;
                _answer = null;
                throw;
            }
            FormHost.Guarded(() => OnShown(EventArgs.Empty));
        }

        public void Close()
        {
            if (_shown == null) return;
            if (_result == DialogResult.None && _answer != null) _result = DialogResult.Cancel;
            CloseSoon(CloseReason.UserClosing);
        }

        void CloseSoon(CloseReason reason)
        {
            var shown = _shown;
            FormHost.Afterwards(() =>
            {
                // A handler can have changed its mind, or closed it already.
                if (_shown == shown && (_answer == null || _result != DialogResult.None)) Closing(reason);
            });
        }

        public new void Hide() => Close();

        void Closing(CloseReason reason)
        {
            if (_shown == null) return;
            if (_result == DialogResult.None && _answer != null) _result = DialogResult.Cancel;
            var asked = new FormClosingEventArgs(reason, false);
            OnFormClosing(asked);
            if (asked.Cancel)
            {
                _result = DialogResult.None;
                return;
            }
            _shown?.Close();
            Gone(reason);
        }

        void Gone(CloseReason reason)
        {
            _shown = null;
            OnFormClosed(new FormClosedEventArgs(reason));
            TaskCompletionSource<DialogResult> answer = _answer;
            _answer = null;
            if (answer != null) FormHost.Answer(answer, _result);
        }

        internal override void Accept() => Press(AcceptButton);
        internal override void Cancel() => Press(CancelButton);
        static void Press(IButtonControl button)
        {
            if (button is Control control && control.Enabled && control.Visible) button.PerformClick();
        }
        internal override void AskedToClose() => Closing(CloseReason.UserClosing);
        internal override void ClosedByPerson()
        {
            if (_answer != null) _result = DialogResult.Cancel;
            Gone(CloseReason.UserClosing);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && _shown != null)
            {
                _shown.Close();
                Gone(CloseReason.None);
            }
            base.Dispose(disposing);
        }
    }

    public static class MessageBox
    {
        /// <summary>Show a message and go on. The person sees it when the add-in's command has ended. For its answer
        /// await <see cref="ShowAsync(string, string, MessageBoxButtons, MessageBoxIcon, MessageBoxDefaultButton)"/>.</summary>
        public static void Show(string text, string caption = "", MessageBoxButtons buttons = MessageBoxButtons.OK, MessageBoxIcon icon = MessageBoxIcon.None,
            MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1) => FormHost.Ask(text, caption, buttons, icon, defaultButton);

        public static void Show(IWin32Window owner, string text, string caption = "", MessageBoxButtons buttons = MessageBoxButtons.OK, MessageBoxIcon icon = MessageBoxIcon.None,
            MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1) => FormHost.Ask(text, caption, buttons, icon, defaultButton);

        public static Task<DialogResult> ShowAsync(string text, string caption = "", MessageBoxButtons buttons = MessageBoxButtons.OK, MessageBoxIcon icon = MessageBoxIcon.None,
            MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1) => FormHost.Ask(text, caption, buttons, icon, defaultButton);

        public static Task<DialogResult> ShowAsync(IWin32Window owner, string text, string caption = "", MessageBoxButtons buttons = MessageBoxButtons.OK, MessageBoxIcon icon = MessageBoxIcon.None,
            MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1) => FormHost.Ask(text, caption, buttons, icon, defaultButton);
    }
}
