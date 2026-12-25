using System;
using System.Linq;
using System.Windows.Forms;
using DnaCalc.Forms;

namespace PortedForms
{
    /// <summary>A dialog box as the Designer makes them. Only what waits for an answer differs from Windows Forms.</summary>
    public partial class OrderForm : Form
    {
        bool _discard;

        public OrderForm()
        {
            InitializeComponent();
        }

        /// <summary>The order as a row of the sheet. The date is a text, as a number would need a number format too.</summary>
        public object[] Order => new object[]
        {
            customerBox.Text, (double)quantityBox.Value, unitCombo.Text, collectRadio.Checked ? "Collected" : datePicker.Value.ToString("yyyy-MM-dd"),
            string.Join(", ", extrasList.CheckedItems.Cast<object>()), notesBox.Text,
        };

        private void OrderForm_Load(object sender, EventArgs e)
        {
            unitCombo.SelectedIndex = 0;
            quantityBox.Value = 10;
        }

        private void customerBox_TextChanged(object sender, EventArgs e)
        {
            errors.SetError(customerBox, "");
        }

        private void collectRadio_CheckedChanged(object sender, EventArgs e)
        {
            datePicker.Enabled = !collectRadio.Checked;
        }

        private async void okButton_Click(object sender, EventArgs e)
        {
            if (customerBox.Text.Trim() == "")
            {
                errors.SetError(customerBox, "An order needs a customer.");
                tabs.SelectedIndex = 0;
                return;
            }
            // Windows Forms: MessageBox.Show(...) == DialogResult.Yes
            if (quantityBox.Value == 0 && await MessageBox.ShowAsync(this, "Order nothing at all?", Text, MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes) return;
            DialogResult = DialogResult.OK;
        }

        private async void OrderForm_FormClosing(object sender, FormClosingEventArgs e)
        {
            if (DialogResult == DialogResult.OK || _discard || customerBox.Text == "") return;
            // The form has to know at once, so it stays open and is closed again after the answer.
            e.Cancel = true;
            if (await MessageBox.ShowAsync(this, "Discard this order?", Text, MessageBoxButtons.OKCancel, MessageBoxIcon.Warning) != DialogResult.OK) return;
            _discard = true;
            // In Excel the answer is here while the form is still closing, and a Close() in that does nothing.
            BeginInvoke(new Action(Close));
        }
    }
}
