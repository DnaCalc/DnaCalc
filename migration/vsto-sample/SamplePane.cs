using System.Drawing;
using System.Windows.Forms;
using Excel = Microsoft.Office.Interop.Excel;

namespace DnaCalcVstoSample
{
    /// <summary>The task pane: a label, and a button that puts A1's text into it.</summary>
    public class SamplePane : UserControl
    {
        private readonly Label text = new Label { AutoSize = true, Location = new Point(12, 12), Text = "Nothing read yet" };
        private readonly Button read = new Button { AutoSize = true, Location = new Point(12, 40), Text = "Read A1" };

        public SamplePane()
        {
            Controls.Add(text);
            Controls.Add(read);
            read.Click += (sender, e) => ThisAddIn.Try("Read A1", () =>
            {
                var sheet = (Excel.Worksheet)Globals.ThisAddIn.Application.ActiveSheet;
                ShowText("A1: " + sheet.Range["A1"].Text);
            });
        }

        internal void ShowText(string value)
        {
            text.Text = value;
        }
    }
}
