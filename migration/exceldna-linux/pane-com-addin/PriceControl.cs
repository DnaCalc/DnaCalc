using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace PaneComAddIn
{
    /// <summary>The pane's content, as an add-in for Windows writes it. Its UserControl is the one of DnaCalc.Forms.</summary>
    [ComVisible(true)]
    public class PriceControl : UserControl
    {
        public PriceControl()
        {
            Size = new Size(200, 300);
            var tea = new Button { Name = "tea", Text = "Tea", Location = new Point(10, 10), Size = new Size(80, 24) };
            tea.Click += (sender, e) => Connect.Cell(3).Value2 = "tea";
            Controls.Add(tea);
        }
    }
}
