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
                       Application.OnKey \"+^H\", \"MarkShortcut\"\n\
                       Application.OnKey \"^+k\", \"MarkShortcut\"\n\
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
                     Private savedRibbon As Object\n\
                     Public Sub RecordWorkbookNames()\n\
                       If ThisWorkbook.IsAddin Then\n\
                         opened = ThisWorkbook.Name & \"|\" & ActiveWorkbook.Name & \"|\" & Workbooks.Count\n\
                         ActiveWorkbook.Worksheets(1).Range(\"B1\").Value2 = 42\n\
                       End If\n\
                     End Sub\n\
                     Public Function AddinOpenState() As String\n\
                       AddinOpenState = opened & \"|\" & ActiveWorkbook.Name\n\
                     End Function\n\
                     Public Sub MarkShortcut()\n\
                       ActiveWorkbook.Worksheets(1).Range(\"B3\").Value2 = 45\n\
                       Application.OnKey \"^+j\", \"\"\n\
                       Application.OnKey \"^+h\"\n\
                     End Sub\n\
                     Public Sub InitializeRibbon(ByVal ribbon As Object)\n\
                       Set savedRibbon = ribbon\n\
                       If Not savedRibbon Is Nothing Then\n\
                         ActiveWorkbook.Worksheets(1).Range(\"C1\").Value2 = 109\n\
                       End If\n\
                     End Sub\n\
                     Public Sub InitializeOlderRibbon(ByVal ribbon As Object)\n\
                       ActiveWorkbook.Worksheets(1).Range(\"C1\").Value2 = 103\n\
                     End Sub\n",
        },
    ], SourceRibbon {
        office_2007: Some(br#"<customUI xmlns="http://schemas.microsoft.com/office/2006/01/customui" onLoad="InitializeOlderRibbon"/>"#),
        office_2010: Some(br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" onLoad="InitializeRibbon"/>"#),
    }).unwrap();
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
