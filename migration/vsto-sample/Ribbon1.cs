using System;
using System.Globalization;
using System.Windows.Forms;
using Microsoft.Office.Tools.Ribbon;
using Excel = Microsoft.Office.Interop.Excel;

namespace DnaCalcVstoSample
{
    public partial class Ribbon1
    {
        private void writeButton_Click(object sender, RibbonControlEventArgs e)
        {
            ThisAddIn.Try("Write to cell", () =>
            {
                var sheet = (Excel.Worksheet)Globals.ThisAddIn.Application.ActiveSheet;
                sheet.Range["A1"].Value2 = "Written by VSTO";
                sheet.Range["A2"].Value2 = 21;
                sheet.Range["A3"].Formula = "=A2*2";
                sheet.Range["A4"].Value2 = Convert.ToString(sheet.Range["A3"].Value2, CultureInfo.InvariantCulture);
            });
        }

        private void paneButton_Click(object sender, RibbonControlEventArgs e)
        {
            ThisAddIn.Try("Show pane", () =>
            {
                var pane = Globals.ThisAddIn.TaskPane;
                pane.Visible = !pane.Visible;
            });
        }

        private void messageButton_Click(object sender, RibbonControlEventArgs e)
        {
            ThisAddIn.Try("Show message", () => MessageBox.Show("Hello from VSTO"));
        }
    }
}
