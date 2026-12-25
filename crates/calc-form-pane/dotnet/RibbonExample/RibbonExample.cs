// A ribbon tab of an Excel-DNA add-in. The same source runs in Excel for Windows and in DNA Calc on Linux, where the ribbon
// comes without COM: a button, a toggle and a list whose labels and states the add-in decides, a menu that is filled when
// it is shown, and an [ExcelCommand] with a menu entry of its own.

using System;
using System.Runtime.InteropServices;
using ExcelDna.Integration;
using ExcelDna.Integration.CustomUI;

namespace RibbonExample
{
    [ComVisible(true)]
    public class Tab : ExcelRibbon
    {
        static readonly string[] Regions = { "North", "South", "West" };
        IRibbonUI _ribbon;
        int _presses;
        int _region;
        bool _bold;

        public override string GetCustomUI(string RibbonID) => @"
<customUI xmlns='http://schemas.microsoft.com/office/2009/07/customui' onLoad='OnLoad' loadImage='LoadImage'>
  <ribbon><tabs>
    <tab id='sales' label='Sales'>
      <group id='write' label='Write'>
        <button id='total' size='large' image='trend' getLabel='TotalLabel' onAction='OnTotal' screentip='Write the total' supertip='Writes the region and a number into the active cell.'/>
        <toggleButton id='shout' label='Capitals' imageMso='Bold' getPressed='IsShouting' onAction='OnShout'/>
        <dropDown id='region' label='Region' getItemCount='RegionCount' getItemLabel='RegionLabel' getSelectedItemIndex='Region' onAction='OnRegion'/>
        <editBox id='note' label='Note' onChange='OnNote'/>
      </group>
      <group id='more' label='More' getVisible='HasMore'>
        <dynamicMenu id='recent' label='Recent' getContent='Recent'/>
        <button id='macro' label='Run a macro' onAction='RunTagMacro' tag='ExampleMacro'/>
      </group>
    </tab>
  </tabs></ribbon>
</customUI>";

        public void OnLoad(IRibbonUI ribbon) => _ribbon = ribbon;

        public string TotalLabel(IRibbonControl control) => _presses == 0 ? "Total" : "Total (" + _presses + ")";
        public bool IsShouting(IRibbonControl control) => _bold;
        public int RegionCount(IRibbonControl control) => Regions.Length;
        public string RegionLabel(IRibbonControl control, int index) => Regions[index];
        public int Region(IRibbonControl control) => _region;
        public bool HasMore(IRibbonControl control) => true;

        public string Recent(IRibbonControl control) =>
            "<menu xmlns='http://schemas.microsoft.com/office/2009/07/customui'>"
            + "<button id='recent" + _presses + "' label='Press " + _presses + "' tag='" + _presses + "' onAction='OnRecent'/></menu>";

        public void OnTotal(IRibbonControl control)
        {
            _presses++;
            Write(Regions[_region] + " " + _presses);
            // The label and the menu are asked for again.
            _ribbon.InvalidateControl("total");
            _ribbon.InvalidateControl("recent");
        }

        public void OnShout(IRibbonControl control, bool pressed) => _bold = pressed;
        public void OnRegion(IRibbonControl control, string selectedId, int selectedIndex) => _region = selectedIndex;
        public void OnNote(IRibbonControl control, string text) => Write("Note: " + text);
        public void OnRecent(IRibbonControl control) => Write("Recent " + control.Tag);

        void Write(string text) => Commands.WriteActive(_bold ? text.ToUpperInvariant() : text);
    }

    public static class Commands
    {
        internal static void WriteActive(string text) =>
            ((ExcelReference)XlCall.Excel(XlCall.xlfActiveCell)).SetValue(text);

        [ExcelCommand(MenuName = "Sales &tools", MenuText = "&Example macro")]
        public static void ExampleMacro() => WriteActive("from a macro at " + DateTime.Now.Year);
    }
}
