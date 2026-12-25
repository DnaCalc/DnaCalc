// `System.Windows.Forms.MessageBox` and what its calls name, and nothing else of Windows Forms. Most add-ins with macros have a
// message box somewhere, often only for an error. Without the library .NET can't even start the method that has the call.
using System.Linq;
using System.Reflection;
using System.Runtime.Loader;

namespace System.Windows.Forms
{
    public enum DialogResult { None, OK, Cancel, Abort, Retry, Ignore, Yes, No, TryAgain = 10, Continue }
    public enum MessageBoxButtons { OK, OKCancel, AbortRetryIgnore, YesNoCancel, YesNo, RetryCancel, CancelTryContinue }
    public enum MessageBoxDefaultButton { Button1, Button2 = 0x100, Button3 = 0x200, Button4 = 0x300 }

    public enum MessageBoxIcon
    {
        None, Hand = 0x10, Stop = Hand, Error = Hand, Question = 0x20, Exclamation = 0x30, Warning = Exclamation, Asterisk = 0x40, Information = Asterisk,
    }

    [Flags]
    public enum MessageBoxOptions { ServiceNotification = 0x200000, DefaultDesktopOnly = 0x20000, RightAlign = 0x80000, RtlReading = 0x100000 }

    public interface IWin32Window { IntPtr Handle { get; } }

    public class MessageBox
    {
        MessageBox() { }

        public static DialogResult Show(string text) => Ask(text, "", 0);
        public static DialogResult Show(string text, string caption) => Ask(text, caption, 0);
        public static DialogResult Show(string text, string caption, MessageBoxButtons buttons) => Ask(text, caption, (int)buttons);
        public static DialogResult Show(string text, string caption, MessageBoxButtons buttons, MessageBoxIcon icon) =>
            Ask(text, caption, (int)buttons | (int)icon);
        public static DialogResult Show(string text, string caption, MessageBoxButtons buttons, MessageBoxIcon icon, MessageBoxDefaultButton defaultButton) =>
            Ask(text, caption, (int)buttons | (int)icon | (int)defaultButton);
        public static DialogResult Show(string text, string caption, MessageBoxButtons buttons, MessageBoxIcon icon, MessageBoxDefaultButton defaultButton, MessageBoxOptions options) =>
            Ask(text, caption, (int)buttons | (int)icon | (int)defaultButton);
        public static DialogResult Show(IWin32Window owner, string text) => Ask(text, "", 0);
        public static DialogResult Show(IWin32Window owner, string text, string caption) => Ask(text, caption, 0);
        public static DialogResult Show(IWin32Window owner, string text, string caption, MessageBoxButtons buttons) => Ask(text, caption, (int)buttons);
        public static DialogResult Show(IWin32Window owner, string text, string caption, MessageBoxButtons buttons, MessageBoxIcon icon) =>
            Ask(text, caption, (int)buttons | (int)icon);
        public static DialogResult Show(IWin32Window owner, string text, string caption, MessageBoxButtons buttons, MessageBoxIcon icon, MessageBoxDefaultButton defaultButton) =>
            Ask(text, caption, (int)buttons | (int)icon | (int)defaultButton);

        static DialogResult Ask(string text, string caption, int buttons)
        {
            Type objects = AssemblyLoadContext.GetLoadContext(typeof(MessageBox).Assembly).Assemblies
                .FirstOrDefault(one => one.GetName().Name == "DnaCalc.Excel")?.GetType("Microsoft.Office.Interop.Excel.ComFace");
            object answer = objects?.GetMethod("Message", BindingFlags.Public | BindingFlags.Static)?.Invoke(null, new object[] { text ?? "", caption ?? "", buttons });
            return answer is int number ? (DialogResult)number : DialogResult.OK;
        }
    }
}
