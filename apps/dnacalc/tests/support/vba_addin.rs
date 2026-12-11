use calc_doc::{
    MemorySource, OpenPolicy, SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SourceRibbon,
    SpreadsheetFormat,
};
use std::sync::Arc;

pub fn workbook() -> Vec<u8> {
    let bytes = calc_doc::source_vba_package_with_ribbon(&[
        SourceModule {
            name: "ThisWorkbook",
            kind: SourceModuleKind::Workbook,
            source: "Private Sub Workbook_Open()\n\
                       RecordWorkbookNames\n\
                       PlaceLegacyMenu\n\
                       Application.OnKey \"+^H\", \"MarkShortcut\"\n\
                       Application.OnKey \"^+k\", \"MarkShortcut\"\n\
                     End Sub\n\
                     Private Sub Workbook_Activate()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"E1\").Value2 = \"Activate\"\n\
                     End Sub\n\
                     Private Sub Workbook_WindowActivate(ByVal Wn As Window)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"E2\").Value2 = \"WindowActivate\"\n\
                     End Sub\n\
                     Private Sub Workbook_AddinInstall()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"B2\").Value2 = 43\n\
                     End Sub\n\
                     Private Sub Workbook_AddinUninstall()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"B2\").Value2 = 44\n\
                     End Sub\n",
        },
        SourceModule {
            name: "AddinFunctions",
            kind: SourceModuleKind::Standard,
            source: "Private opened As String\n\
                     Private savedRibbon As Office.IRibbonUI\n\
                     Private ribbonClicks As Long\n\
                     Public Sub Auto_Open()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"E3\").Value2 = \"Auto_Open\"\n\
                     End Sub\n\
                     Public Sub RecordWorkbookNames()\n\
                       If ThisWorkbook.IsAddin Then\n\
                         opened = ThisWorkbook.Name & \"|\" & ActiveWorkbook.Name & \"|\" & Workbooks.Count\n\
                         ActiveWorkbook.Worksheets(1).Range(\"B1\").Value2 = 42\n\
                         ActiveWorkbook.Worksheets(1).Range(\"D6\").Value2 = CDbl(Now)\n\
                       End If\n\
                     End Sub\n\
                     Public Sub ShowEditingSheet()\n\
                       ThisWorkbook.IsAddin = False\n\
                       ThisWorkbook.Activate\n\
                       ActiveWorkbook.Worksheets(1).Range(\"D1\").Value2 = Workbooks.Count\n\
                     End Sub\n\
                     Public Sub HideEditingSheet()\n\
                       ThisWorkbook.IsAddin = True\n\
                       ActiveWorkbook.Worksheets(1).Range(\"D2\").Value2 = Workbooks.Count\n\
                     End Sub\n\
                     Public Function AddinOpenState() As String\n\
                       AddinOpenState = opened & \"|\" & ActiveWorkbook.Name\n\
                     End Function\n\
                     Public Sub MarkShortcut()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"B3\").Value2 = 45\n\
                       Application.OnKey \"^+j\", \"\"\n\
                       Application.OnKey \"^+h\"\n\
                       ActiveWorkbook.Worksheets(1).Range(\"E4\").Value2 = Application.WorksheetFunction.Match(45, _\n\
                         ActiveWorkbook.Worksheets(1).Range(\"B1:B3\"), 0)\n\
                     End Sub\n\
                     Public Sub InitializeRibbon(ByVal ribbon As Office.IRibbonUI)\n\
                       Set savedRibbon = ribbon\n\
                       If Not savedRibbon Is Nothing Then\n\
                         ActiveWorkbook.Worksheets(1).Range(\"C1\").Value2 = 109\n\
                       End If\n\
                     End Sub\n\
                     Public Sub MarkRibbon(ByVal control As Office.IRibbonControl)\n\
                       ribbonClicks = ribbonClicks + 1\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C2\").Value2 = control.Id & \":\" & control.Tag\n\
                       savedRibbon.InvalidateControl control.Id\n\
                       savedRibbon.InvalidateControl \"dynamicChoice\"\n\
                       savedRibbon.InvalidateControl \"dynamicCombo\"\n\
                     End Sub\n\
                     Public Sub LabelRibbon(ByVal control As Office.IRibbonControl, ByRef label As Variant)\n\
                       label = \"Mark \" & CStr(ribbonClicks)\n\
                     End Sub\n\
                     Public Sub ToggleRibbon(ByVal control As Office.IRibbonControl, ByVal pressed As Boolean)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C3\").Value2 = pressed\n\
                     End Sub\n\
                     Public Sub ChangeRibbonText(ByVal control As Office.IRibbonControl, ByVal text As String)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C4\").Value2 = text\n\
                     End Sub\n\
                     Public Sub ChoiceCount(ByVal control As Office.IRibbonControl, ByRef count As Variant)\n\
                       count = 2 + ribbonClicks\n\
                     End Sub\n\
                     Public Sub ChoiceLabel(ByVal control As Office.IRibbonControl, ByVal index As Long, ByRef label As Variant)\n\
                       label = \"Item \" & CStr(index + 1)\n\
                     End Sub\n\
                     Public Sub ChoiceId(ByVal control As Office.IRibbonControl, ByVal index As Long, ByRef id As Variant)\n\
                       id = \"choice-\" & CStr(index)\n\
                     End Sub\n\
                     Public Sub WhichChoice(ByVal control As Office.IRibbonControl, ByRef selected As Variant)\n\
                       selected = 1\n\
                     End Sub\n\
                     Public Sub MarkChoice(ByVal control As Office.IRibbonControl, ByVal id As String, ByVal index As Long)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C9\").Value2 = id & \":\" & CStr(index)\n\
                     End Sub\n\
                     Public Sub PlaceLegacyMenu()\n\
                       Dim toolbar As Office.CommandBar\n\
                       Dim menu As Office.CommandBarPopup\n\
                       Dim button As Office.CommandBarButton\n\
                       Set toolbar = Application.CommandBars.Item(\"Worksheet Menu Bar\")\n\
                       Set menu = toolbar.Controls.Add(Type:=10, Temporary:=True)\n\
                       menu.Caption = \"Legacy Witness\"\n\
                       Set button = menu.Controls.Add(Type:=1, Temporary:=True)\n\
                       button.Caption = \"Record Menu\"\n\
                       button.OnAction = \"'\" & ThisWorkbook.Name & \"'!MarkLegacyMenu\"\n\
                       Set button = menu.Controls.Add(Type:=1, Temporary:=True)\n\
                       button.Caption = \"Disabled Command\"\n\
                       button.OnAction = \"'\" & ThisWorkbook.Name & \"'!MarkLegacyMenu\"\n\
                       button.Enabled = False\n\
                     End Sub\n\
                     Public Sub MarkLegacyMenu()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C5\").Value2 = 111\n\
                     End Sub\n\
                     Public Sub MarkSavedToolbar()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C6\").Value2 = 117\n\
                     End Sub\n\
                     Public Sub MarkSavedToolbarControl(ByVal control As Office.IRibbonControl)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C7\").Value2 = control.Id & \":\" & control.Tag\n\
                     End Sub\n\
                     Public Sub MarkWorksheetMenu(ByVal control As Office.IRibbonControl)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C8\").Value2 = control.Id & \":\" & control.Tag\n\
                     End Sub\n\
                     Public Sub InitializeOlderRibbon(ByVal ribbon As Object)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C1\").Value2 = 103\n\
                     End Sub\n",
        },
    ], SourceRibbon {
        office_2007: Some(br#"<customUI xmlns="http://schemas.microsoft.com/office/2006/01/customui" onLoad="InitializeOlderRibbon"/>"#),
        office_2010: Some(br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" onLoad="InitializeRibbon">
          <ribbon><tabs><tab idMso="TabFormulas">
            <group id="Witness" label="Witness">
              <button id="mark" tag="witness" getLabel="LabelRibbon" onAction="MarkRibbon"/>
              <menu id="more" label="More">
                <button id="child" tag="menu" label="Run" onAction="MarkRibbon"/>
                <button id="badSignature" label="Requires Ribbon control" onAction="MarkSavedToolbar"/>
              </menu>
              <toggleButton id="toggle" label="Toggle" onAction="ToggleRibbon"/>
              <comboBox id="choice" label="Choice" onChange="ChangeRibbonText"><item id="itemTwo" label="Two"/></comboBox>
              <dropDown id="dynamicChoice" label="Dynamic choices" getItemCount="ChoiceCount"
                getItemLabel="ChoiceLabel" getItemID="ChoiceId" getSelectedItemIndex="WhichChoice" onAction="MarkChoice"/>
              <comboBox id="dynamicCombo" label="Suggestions" getItemCount="ChoiceCount"
                getItemLabel="ChoiceLabel" onChange="ChangeRibbonText"/>
            </group>
            <group id="Hidden" label="Hidden" visible="false">
              <button id="hidden" label="Hidden" onAction="MarkRibbon"/>
            </group>
          </tab></tabs></ribbon>
          <backstage>
            <button id="markFile" label="Mark file" tag="file" onAction="MarkWorksheetMenu"/>
            <button id="finishFile" label="Finish file command" tag="finish" isDefinitive="true" onAction="MarkWorksheetMenu"/>
            <button id="disabledFile" label="Disabled file command" enabled="false" onAction="MarkWorksheetMenu"/>
            <button id="hiddenFile" label="Hidden file command" visible="false" onAction="MarkWorksheetMenu"/>
          </backstage>
          <contextMenus>
            <contextMenu idMso="ContextMenuCell">
              <menuSeparator id="cellSeparator"/>
              <button id="markCell" label="Mark cell" tag="cell" onAction="MarkWorksheetMenu"/>
              <button id="hiddenCell" visible="false" onAction="MarkWorksheetMenu"/>
              <button id="disabledCell" enabled="false" onAction="MarkWorksheetMenu"/>
            </contextMenu>
            <contextMenu idMso="ContextMenuColumn">
              <button id="markColumn" label="Mark column" onAction="MarkWorksheetMenu"/>
            </contextMenu>
            <contextMenu idMso="ContextMenuListRange">
              <button id="markTable" label="Mark table cell" onAction="MarkWorksheetMenu"/>
            </contextMenu>
          </contextMenus>
        </customUI>"#),
        saved_toolbar: Some(br#"<customUI xmlns="http://schemas.microsoft.com/office/2006/01/customui"
            xmlns:w="PageFunctions.xlam">
          <ribbon><qat><documentControls>
            <button idQ="w:saveMacro" label="Saved macro" onAction="AddinFunctions.MarkSavedToolbar"/>
            <button id="saveControl" label="Saved control callback" tag="toolbar" onAction="MarkSavedToolbarControl"/>
            <button idQ="w:showEditor" label="Show editing sheet" onAction="AddinFunctions.ShowEditingSheet"/>
            <button idQ="w:hideEditor" label="Hide editing sheet" onAction="AddinFunctions.HideEditingSheet"/>
          </documentControls></qat></ribbon>
        </customUI>"#),
    }).unwrap();
    as_addin(bytes)
}

pub(crate) fn as_addin(bytes: Vec<u8>) -> Vec<u8> {
    let source = Arc::new(MemorySource::new(bytes));
    let doc = calc_doc::open(source, &OpenPolicy::default()).unwrap();
    let plan = calc_doc::prepare_save(&doc.snapshot(), &SavePolicy {
        format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam),
        ..Default::default()
    }).unwrap();
    let mut addin = Vec::new();
    calc_doc::write(plan, &mut addin).unwrap();
    addin
}
