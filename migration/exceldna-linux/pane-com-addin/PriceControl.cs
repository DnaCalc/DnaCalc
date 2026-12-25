using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;

namespace PaneComAddIn
{
    /// <summary>The pane's content. An ordinary add-in derives it from the UserControl of DnaCalc.Forms. This one does by hand what the
    /// add-in starter (crates/calc-addin-host/dotnet/TaskPanes.cs) asks of that class.</summary>
    [ComVisible(true)]
    public class PriceControl
    {
        const string Form = "{\"title\":\"Prices\",\"width\":200,\"height\":300,\"controls\":[" +
            "{\"kind\":\"button\",\"id\":\"tea\",\"place\":[10,10,80,20],\"caption\":\"Tea\"}]}";
        readonly Action<string, string, string> _show;
        readonly Func<string, string> _next;

        public PriceControl()
        {
            var all = (ConditionalWeakTable<AssemblyLoadContext, Func<Action, object[]>>)AppContext.GetData("DnaCalc.Forms.Connect");
            all.TryGetValue(AssemblyLoadContext.GetLoadContext(typeof(PriceControl).Assembly), out Func<Action, object[]> connect);
            object[] host = connect(TakeEvents);
            _show = (Action<string, string, string>)host[0];
            _next = (Func<string, string>)host[1];
        }

        public string PaneName => "prices";
        public Action PaneClosed { get; set; }
        public void ShowInPane(string title) => _show(PaneName, title, Form);
        public void ClosePane() => _show(PaneName, "", "");

        void TakeEvents()
        {
            while (_next(PaneName) is string happened)
            {
                if (happened.Contains("\"closed\"")) PaneClosed();
                else if (happened.Contains("\"tea\"")) Connect.Cell(3).Value2 = "tea";
            }
        }
    }
}
