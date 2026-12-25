using System.Threading.Tasks;
using System.Windows.Forms;
using COMAddinTaskPaneExampleCS4;
using DnaCalc.Forms;
using ExcelDna.Integration;

namespace PortedForms
{
    public static class Commands
    {
        static TaskPane s_customers;

        [ExcelCommand(Name = "CUSTOMER.PANE", MenuName = "Ported forms", MenuText = "Customers")]
        public static void Customers()
        {
            s_customers ??= TaskPanes.Create(new SampleControl(), "Customers");
            s_customers.Visible = !s_customers.Visible;
        }

        [ExcelCommand(Name = "NEW.ORDER", MenuName = "Ported forms", MenuText = "New order...")]
        public static void NewOrder() => FormHost.Run(NewOrderAsync);

        static async Task NewOrderAsync()
        {
            using (var form = new OrderForm())
            {
                if (await form.ShowDialogAsync() != DialogResult.OK) return;
                object[] order = form.Order;
                ExcelReference at = (ExcelReference)XlCall.Excel(XlCall.xlfActiveCell);
                new ExcelReference(at.RowFirst, at.RowFirst, at.ColumnFirst, at.ColumnFirst + order.Length - 1, at.SheetId).SetValue(order);
            }
        }
    }
}
