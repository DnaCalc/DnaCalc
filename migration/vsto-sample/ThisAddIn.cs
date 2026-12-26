using System;
using System.Windows.Forms;
using Excel = Microsoft.Office.Interop.Excel;

namespace DnaCalcVstoSample
{
    public partial class ThisAddIn
    {
        private SamplePane pane;

        internal Microsoft.Office.Tools.CustomTaskPane TaskPane { get; private set; }

        private void ThisAddIn_Startup(object sender, System.EventArgs e)
        {
            // Two attempts, so that a failure of the pane doesn't hide one of the event.
            Try("Startup, task pane", () =>
            {
                pane = new SamplePane();
                TaskPane = this.CustomTaskPanes.Add(pane, "VSTO Sample pane");
            });
            Try("Startup, SheetChange", () =>
                this.Application.SheetChange += new Excel.AppEvents_SheetChangeEventHandler(Application_SheetChange));
        }

        private void ThisAddIn_Shutdown(object sender, System.EventArgs e)
        {
        }

        private void Application_SheetChange(object sheet, Excel.Range target)
        {
            Try("SheetChange", () => pane.ShowText("Changed: " + target.Address));
        }

        /// <summary>Runs one handler. A failure comes out as a message box with the exception's text.</summary>
        internal static void Try(string what, Action action)
        {
            try
            {
                action();
            }
            catch (Exception error)
            {
                MessageBox.Show(what + " failed: " + error, "VSTO Sample");
            }
        }

        #region VSTO generated code

        /// <summary>
        /// Required method for Designer support - do not modify
        /// the contents of this method with the code editor.
        /// </summary>
        private void InternalStartup()
        {
            this.Startup += new System.EventHandler(ThisAddIn_Startup);
            this.Shutdown += new System.EventHandler(ThisAddIn_Shutdown);
        }

        #endregion
    }
}
