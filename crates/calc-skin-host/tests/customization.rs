//! A person's ribbon settings file through the contract (UI_PLAN U2.06, dc-8fl4w): the host reads it, keeps it
//! whole, says what it holds, and writes it back with a page's edits and nothing else changed.
//!
//! The first files here are written by hand from [MS-CUSTOMUI2]. The last test reads the files Excel 16.0.20625
//! wrote (crates/calc-doc/tests/fixtures/office_ui/README.md).

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost};
use std::sync::Arc;

/// The sample of the plan: Draw is hidden and nothing else is said.
const HIDES_DRAW: &str = r#"<mso:customUI xmlns:mso="http://schemas.microsoft.com/office/2009/07/customui"><mso:ribbon><mso:qat/><mso:tabs><mso:tab idQ="mso:TabDrawInk" visible="false"/></mso:tabs></mso:ribbon></mso:customUI>"#;

/// A hidden tab, a custom tab with a custom group of built-ins, a renamed group, a changed toolbar with a
/// macro button, a tab in a contextual set, and things a reader does not know.
const WHOLE: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<mso:customUI xmlns:x1=\"http://schemas.microsoft.com/office/2009/07/customui/macro\" xmlns:mso=\"http://schemas.microsoft.com/office/2009/07/customui\" xmlns:own=\"urn:example:own\">\r\n  <mso:commands><mso:command idMso=\"Bold\" enabled=\"false\"/></mso:commands>\r\n  <mso:ribbon startFromScratch=\"false\">\r\n    <mso:qat>\r\n      <mso:sharedControls>\r\n        <mso:control idQ=\"mso:FileSave\" visible=\"true\"/>\r\n        <mso:control idQ=\"mso:Undo\" visible=\"false\"/>\r\n        <mso:button idQ=\"x1:Book1_Tidy_0\" visible=\"true\" label=\"Tidy\" imageMso=\"ListMacros\" onAction=\"Tidy\"/>\r\n      </mso:sharedControls>\r\n      <mso:documentControls>\r\n        <mso:control idQ=\"mso:PasteValues\" visible=\"true\"/>\r\n      </mso:documentControls>\r\n    </mso:qat>\r\n    <mso:tabs>\r\n      <mso:tab idQ=\"mso:TabDrawInk\" visible=\"false\"/>\r\n      <mso:tab id=\"mso_c1.A1B2\" label=\"Mine\" insertBeforeQ=\"mso:TabInsert\">\r\n        <mso:group id=\"mso_c2.A1B3\" label=\"Often\" autoScaleLayout=\"true\">\r\n          <mso:control idQ=\"mso:PasteValues\" visible=\"true\"/>\r\n          <own:note>kept</own:note>\r\n        </mso:group>\r\n      </mso:tab>\r\n      <mso:tab idQ=\"mso:TabHome\">\r\n        <mso:group idQ=\"mso:GroupFont\" label=\"Letters\" keytip=\"ZL\"/>\r\n      </mso:tab>\r\n    </mso:tabs>\r\n    <mso:contextualTabs>\r\n      <mso:tabSet idMso=\"TabSetChartTools\">\r\n        <mso:tab idQ=\"mso:TabChartToolsDesignNew\" visible=\"false\"/>\r\n      </mso:tabSet>\r\n    </mso:contextualTabs>\r\n  </mso:ribbon>\r\n</mso:customUI>\r\n";

struct Page {
    _host: SkinHost,
    port: Connection,
}

impl Page {
    fn new() -> Self {
        let book = HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let host = SkinHost::new(book);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let welcome = port.handle(Packet { envelope: Envelope::hello(1), bytes: None });
        assert!(matches!(welcome.envelope.message, Message::WorkbookReply(WorkbookReply::Welcome { minor, .. }) if minor >= 18));
        Self { _host: host, port }
    }

    fn send(&self, request: WorkbookRequest, bytes: Option<Vec<u8>>) -> (Message, Option<Vec<u8>>) {
        let reply = self.port.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(request)), bytes });
        (reply.envelope.message, reply.bytes)
    }

    fn read(&self, file: &str) -> Result<UiCustomization, String> {
        match self.send(WorkbookRequest::ReadCustomization { format: CustomizationFormat::OfficeUi }, Some(file.as_bytes().to_vec())) {
            (Message::WorkbookReply(WorkbookReply::Customization(said)), None) => Ok(said),
            (Message::Failure(Refusal::Invalid { reason }), None) => Err(reason),
            other => panic!("{other:?}"),
        }
    }

    fn write(&self, base: &str, edits: Vec<UiEdit>, format: CustomizationFormat) -> Result<(String, String, String), String> {
        match self.send(WorkbookRequest::WriteCustomization { base: base.to_owned(), edits, format }, None) {
            (Message::WorkbookReply(WorkbookReply::CustomizationFile { name, revision }), Some(bytes)) => Ok((name, revision, String::from_utf8(bytes).unwrap())),
            (Message::Failure(Refusal::Invalid { reason }), None) => Err(reason),
            other => panic!("{other:?}"),
        }
    }
}

fn built_in(name: &str) -> Option<UiName> {
    Some(UiName::BuiltIn(name.to_owned()))
}

fn set(path: &[u32], attribute: &str, value: Option<&str>) -> UiEdit {
    UiEdit::Set { path: path.to_vec(), attribute: attribute.to_owned(), value: value.map(str::to_owned) }
}

/// Native-only: the host opens a workbook package from memory through calc-host's native session.
#[test]
#[allow(non_snake_case)]
fn dc_8fl4w__the_sample_hides_draw_alone_and_comes_back_byte_for_byte() {
    let page = Page::new();
    let said = page.read(HIDES_DRAW).unwrap();
    assert_eq!(said.tabs.len(), 1);
    let draw = &said.tabs[0];
    assert_eq!((draw.path.as_slice(), draw.element.as_str(), &draw.id, draw.visible, draw.children.len()), ([0, 1, 0].as_slice(), "tab", &built_in("TabDrawInk"), Some(false), 0));
    // An empty toolbar element is said as an empty toolbar, not as none.
    assert_eq!(said.toolbar, Some(UiToolbar::default()));
    assert_eq!((said.from_scratch, said.contextual.len(), said.diagnostics.len()), (false, 0, 0));
    // The same with another prefix says the same, under another revision.
    let other = HIDES_DRAW.replace("mso:", "q7:").replace("xmlns:mso", "xmlns:q7");
    let again = page.read(&other).unwrap();
    assert_eq!((&again.tabs, &again.toolbar), (&said.tabs, &said.toolbar));
    assert_ne!(again.revision, said.revision);
    // Written with no edit, in both formats: the bytes that were read.
    let (name, revision, file) = page.write(&again.revision, Vec::new(), CustomizationFormat::OfficeUi).unwrap();
    assert_eq!((name.as_str(), &revision, file.as_str()), ("Excel.officeUI", &again.revision, other.as_str()));
    // As an export it begins with the command element Excel puts there, with the file's own prefix.
    let (name, exported, file) = page.write(&again.revision, Vec::new(), CustomizationFormat::ExportedUi).unwrap();
    assert_eq!((name.as_str(), file), ("Excel Customizations.exportedUI", format!("<q7:cmd app=\"Excel\" dt=\"1\" />{other}")));
    // The export is the kept file now; as the settings file it loses the element again.
    assert_eq!(page.write(&exported, Vec::new(), CustomizationFormat::OfficeUi).unwrap().2, other);
    // Without the toolbar element there is no toolbar.
    assert_eq!(page.read(&HIDES_DRAW.replace("<mso:qat/>", "")).unwrap().toolbar, None);
}

/// Native-only: the host opens a workbook package from memory through calc-host's native session.
#[test]
#[allow(non_snake_case)]
fn dc_8fl4w__a_whole_file_says_its_tabs_groups_toolbar_and_what_is_kept_unread() {
    let page = Page::new();
    let said = page.read(WHOLE).unwrap();
    let toolbar = said.toolbar.as_ref().unwrap();
    let shared: Vec<_> = toolbar.shared.iter().map(|item| (item.element.as_str(), item.id.clone().unwrap(), item.visible, item.label.as_deref(), item.image.as_deref())).collect();
    assert_eq!(shared, [
        ("control", UiName::BuiltIn("FileSave".into()), Some(true), None, None),
        ("control", UiName::BuiltIn("Undo".into()), Some(false), None, None),
        ("button", UiName::Qualified { namespace: "http://schemas.microsoft.com/office/2009/07/customui/macro".into(), name: "Book1_Tidy_0".into() }, Some(true), Some("Tidy"), Some("ListMacros")),
    ]);
    assert_eq!(toolbar.document.iter().map(|item| item.id.clone()).collect::<Vec<_>>(), [built_in("PasteValues")]);
    assert_eq!(toolbar.document[0].path, [1, 0, 1, 0]);

    assert_eq!(said.tabs.iter().map(|tab| tab.id.clone().unwrap()).collect::<Vec<_>>(), [UiName::BuiltIn("TabDrawInk".into()), UiName::Custom("mso_c1.A1B2".into()), UiName::BuiltIn("TabHome".into())]);
    let mine = &said.tabs[1];
    assert_eq!((mine.label.as_deref(), &mine.at), (Some("Mine"), &Some(UiAnchor::Before(UiName::BuiltIn("TabInsert".into())))));
    let often = &mine.children[0];
    assert_eq!((often.element.as_str(), &often.id, often.label.as_deref()), ("group", &Some(UiName::Custom("mso_c2.A1B3".into())), Some("Often")));
    // The group's own:note is not an item; the control beside it is.
    assert_eq!(often.children.iter().map(|item| (item.element.as_str(), item.id.clone())).collect::<Vec<_>>(), [("control", built_in("PasteValues"))]);
    let font = &said.tabs[2].children[0];
    assert_eq!((&font.id, font.label.as_deref(), font.keytip.as_deref(), font.path.as_slice()), (&built_in("GroupFont"), Some("Letters"), Some("ZL"), [1, 1, 2, 0].as_slice()));
    assert_eq!(said.contextual.keys().collect::<Vec<_>>(), ["TabSetChartTools"]);
    assert_eq!(said.contextual["TabSetChartTools"][0].id, built_in("TabChartToolsDesignNew"));
    assert_eq!(said.diagnostics, [
        "customUI/0: commands is kept and not read",
        "customUI/1/0/0/2: onAction names a callback; it is kept and not run",
        "customUI/1/1/1/0/1: the element note of urn:example:own is kept and not read",
    ]);
}

/// Native-only: the host opens a workbook package from memory through calc-host's native session.
#[test]
#[allow(non_snake_case)]
fn dc_8fl4w__edits_change_their_own_tags_and_a_refused_edit_or_file_changes_nothing() {
    let page = Page::new();
    assert_eq!(page.write("none", Vec::new(), CustomizationFormat::OfficeUi).unwrap_err(), "No settings file has been read on this connection");
    let said = page.read(WHOLE).unwrap();

    // Show Draw, rename the Font group, add Redo to the toolbar and take Undo out.
    let edits = vec![
        set(&[1, 1, 0], "visible", Some("true")),
        set(&[1, 1, 2, 0], "label", Some("Type")),
        UiEdit::Insert { parent: vec![1, 0, 0], index: 9, element: "control".into(), attributes: vec![("idQ".into(), "mso:Redo".into()), ("visible".into(), "true".into())] },
        UiEdit::Remove { path: vec![1, 0, 0, 1] },
    ];
    let (_, revision, file) = page.write(&said.revision, edits, CustomizationFormat::OfficeUi).unwrap();
    let expected = WHOLE
        .replace("<mso:tab idQ=\"mso:TabDrawInk\" visible=\"false\"/>", "<mso:tab idQ=\"mso:TabDrawInk\" visible=\"true\"/>")
        .replace("label=\"Letters\"", "label=\"Type\"")
        .replace("<mso:control idQ=\"mso:Undo\" visible=\"false\"/>", "")
        .replace("onAction=\"Tidy\"/>\r\n", "onAction=\"Tidy\"/><mso:control idQ=\"mso:Redo\" visible=\"true\"/>\r\n");
    assert_eq!(file, expected);
    assert_ne!(revision, said.revision);
    // The written file is the kept one: the old revision is no longer written, the new one is.
    assert_eq!(page.write(&said.revision, Vec::new(), CustomizationFormat::OfficeUi).unwrap_err(), format!("The settings file kept is revision {revision}, not {}", said.revision));
    assert_eq!(page.write(&revision, Vec::new(), CustomizationFormat::OfficeUi).unwrap().2, expected);
    let again = page.read(&expected).unwrap();
    assert_eq!(again.revision, revision);
    assert_eq!(again.toolbar.unwrap().shared.iter().map(|item| item.id.clone().unwrap()).collect::<Vec<_>>(), [
        UiName::BuiltIn("FileSave".into()),
        UiName::Qualified { namespace: "http://schemas.microsoft.com/office/2009/07/customui/macro".into(), name: "Book1_Tidy_0".into() },
        UiName::BuiltIn("Redo".into()),
    ]);

    // One refused edit refuses them all: the first would have applied.
    let refused = |edits: Vec<UiEdit>| page.write(&revision, edits, CustomizationFormat::OfficeUi).unwrap_err();
    assert_eq!(refused(vec![set(&[1, 1, 0], "visible", Some("false")), set(&[1, 1, 0], "onAction", Some("Evil"))]),
        "Edit 2 of the settings file is refused: onAction names a callback and cannot be set");
    assert_eq!(refused(vec![UiEdit::Insert { parent: vec![1, 0, 0], index: 0, element: "button".into(), attributes: vec![("id".into(), "b".into()), ("getLabel".into(), "Evil".into())] }]),
        "Edit 1 of the settings file is refused: getLabel names a callback and cannot be set");
    assert_eq!(refused(vec![set(&[1, 1, 0], "idMso", Some("TabDrawInk"))]), "Edit 1 of the settings file is refused: mso:tab has more than one of id, idQ and idMso");
    assert_eq!(refused(vec![UiEdit::Remove { path: vec![9] }]), "Edit 1 of the settings file is refused: there is no element at [9]");
    assert_eq!(page.write(&revision, Vec::new(), CustomizationFormat::OfficeUi).unwrap().2, expected);

    // A file that is refused leaves the kept one in place.
    for bad in [WHOLE.replace("</mso:tabs>", ""), format!("<!DOCTYPE a [<!ENTITY e \"x\">]>{HIDES_DRAW}"), HIDES_DRAW.replace("customUI", "other"), String::new()] {
        let why = page.read(&bad).unwrap_err();
        assert!(why.starts_with("The settings file is refused: "), "{why}");
    }
    assert_eq!(page.write(&revision, Vec::new(), CustomizationFormat::OfficeUi).unwrap().2, expected);
    // Without its bytes a read is refused.
    let (reply, _) = page.send(WorkbookRequest::ReadCustomization { format: CustomizationFormat::OfficeUi }, None);
    assert_eq!(reply, Message::Failure(Refusal::Invalid { reason: "The settings file is missing".into() }));
}

/// Native-only: the host opens a workbook package from memory through calc-host's native session.
///
/// Excel's own export, changed through the contract and written back as an export for Excel to import. With
/// `DNACALC_WRITE_EXPORT=<path>` the written file is also put there, to be handed to Excel.
#[test]
#[allow(non_snake_case)]
fn dc_8fl4w__excels_own_export_is_said_changed_and_written_in_both_formats() {
    const EXCEL_CHANGED: &str = include_str!("../../calc-doc/tests/fixtures/office_ui/excel-changed.officeUI");
    const EXCEL_EXPORTED: &str = include_str!("../../calc-doc/tests/fixtures/office_ui/excel-exported.exportedUI");
    let page = Page::new();
    let said = page.read(EXCEL_EXPORTED).unwrap();
    assert_eq!(said.diagnostics, Vec::<String>::new());
    // The same is said of the export and of the settings file.
    let settings = Page::new().read(EXCEL_CHANGED).unwrap();
    assert_eq!((&said.tabs, &said.toolbar, said.from_scratch), (&settings.tabs, &settings.toolbar, false));
    let toolbar = said.toolbar.as_ref().unwrap();
    assert_eq!((toolbar.shared.len(), toolbar.document.len()), (15, 0));
    let shown: Vec<_> = toolbar.shared.iter().filter(|control| control.visible == Some(true)).map(|control| control.id.clone()).collect();
    assert_eq!(shown, ["AutoSaveSwitch", "FileSave", "Undo", "Redo", "BordersGallery", "CalculateNow"].map(built_in));
    let own = &said.tabs[0];
    assert_eq!((own.path.as_slice(), &own.id, &own.at, own.label.as_deref()),
        ([0, 1, 0].as_slice(), &Some(UiName::Custom("mso_c1.1BEB695D".into())), &Some(UiAnchor::Before(UiName::BuiltIn("TabInsert".into()))), Some("Own tab")));
    assert_eq!(own.children[0].children.iter().map(|control| control.label.as_deref()).collect::<Vec<_>>(), [Some("Recalculate"), None, None]);
    assert_eq!((&said.tabs[1].id, said.tabs[1].label.as_deref()), (&built_in("TabInsert"), Some("Put in")));
    assert_eq!((&said.tabs[2].id, said.tabs[2].visible, said.tabs[2].children[0].visible), (&built_in("TabDrawInk"), Some(false), Some(false)));

    // Rename the own tab and its first control, show Spelling on the toolbar, and add Bold to the own group.
    let edits = vec![
        set(&[0, 1, 0], "label", Some("DNA Calc tab")),
        set(&[0, 1, 0, 0, 0], "label", Some("Compute")),
        set(&[0, 0, 0, 7], "visible", Some("true")),
        UiEdit::Insert { parent: vec![0, 1, 0, 0], index: 3, element: "control".into(), attributes: vec![("idQ".into(), "mso:Bold".into()), ("visible".into(), "true".into())] },
    ];
    let (name, revision, file) = page.write(&said.revision, edits, CustomizationFormat::ExportedUi).unwrap();
    let expected = EXCEL_EXPORTED
        .replace("label=\"Own tab\"", "label=\"DNA Calc tab\"")
        .replace("label=\"Recalculate\"", "label=\"Compute\"")
        .replace("<mso:control idQ=\"mso:Spelling\" visible=\"false\"/>", "<mso:control idQ=\"mso:Spelling\" visible=\"true\"/>")
        .replace("<mso:control idQ=\"mso:ConditionalFormattingMenu\" visible=\"true\"/>", "<mso:control idQ=\"mso:ConditionalFormattingMenu\" visible=\"true\"/><mso:control idQ=\"mso:Bold\" visible=\"true\"/>");
    assert_eq!((name.as_str(), file.as_str()), ("Excel Customizations.exportedUI", expected.as_str()));
    assert!(file.starts_with("<mso:cmd app=\"Excel\" dt=\"1\" /><mso:customUI "));
    if let Ok(path) = std::env::var("DNACALC_WRITE_EXPORT") {
        std::fs::write(path, &file).unwrap();
    }
    // The settings file Excel would keep after importing it: the same without the command element.
    let (name, _, kept) = page.write(&revision, Vec::new(), CustomizationFormat::OfficeUi).unwrap();
    assert_eq!((name.as_str(), kept.as_str()), ("Excel.officeUI", expected.strip_prefix("<mso:cmd app=\"Excel\" dt=\"1\" />").unwrap()));
    // Excel imported the written export and stored exactly that.
    assert_eq!(kept, include_str!("../../calc-doc/tests/fixtures/office_ui/excel-stored-ours.officeUI"));
}
