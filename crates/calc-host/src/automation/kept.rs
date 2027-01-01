//! Properties of the application and of worksheets that only a window would show (dc-jiaqa): whether the formula bar is
//! visible, whether an entry moves the selection. A program that sets one reads its value back, and nothing about the
//! workbook changes. A property that changes results or files is never listed here.
use super::range_facts::RANGES;
use super::*;

#[derive(Clone, Copy)]
enum Initial {
    Flag(bool),
    Number(i32),
    Points(f64),
    Text(&'static str),
}
use Initial::{Flag, Number, Points, Text};

/// The Application properties, with the value Excel starts with. The window is one of 1280 by 960 pixels at 96 dpi.
const APPLICATION: &[(&str, Initial)] = &[
    ("ActivePrinter", Text("Microsoft Print to PDF on Ne00:")),
    ("AltStartupPath", Text("")),
    ("DataEntryMode", Number(-4146)),
    ("CanPlaySounds", Flag(false)),
    ("CanRecordSounds", Flag(false)),
    ("ChartDataPointTrack", Flag(true)),
    ("CursorMovement", Number(1)),
    ("DisplayExcel4Menus", Flag(false)),
    ("EnableMacroAnimations", Flag(false)),
    ("FlashFill", Flag(true)),
    ("FlashFillMode", Flag(false)),
    ("IsSandboxed", Flag(false)),
    ("MathCoprocessorAvailable", Flag(true)),
    ("MeasurementUnit", Number(0)),
    ("MergeInstances", Flag(true)),
    ("MouseAvailable", Flag(true)),
    ("RecordRelative", Flag(false)),
    ("ShowQuickAnalysis", Flag(true)),
    ("StandardFont", Text("Aptos Narrow")),
    ("StandardFontSize", Points(11.0)),
    ("TransitionMenuKey", Text("/")),
    ("TransitionMenuKeyAction", Number(1)),
    ("TransitionNavigKeys", Flag(false)),
    ("WindowState", Number(-4143)),
    ("WindowsForPens", Flag(false)),
    ("AlertBeforeOverwriting", Flag(true)),
    ("AlwaysUseClearType", Flag(false)),
    ("CalculationInterruptKey", Number(2)),
    ("CommandUnderlines", Number(-4105)),
    ("ConstrainNumeric", Flag(false)),
    ("ControlCharacters", Flag(false)),
    ("FixedDecimalPlaces", Number(2)),
    ("AskToUpdateLinks", Flag(true)),
    ("AutoFormatAsYouTypeReplaceHyperlinks", Flag(true)),
    ("AutoPercentEntry", Flag(true)),
    ("CellDragAndDrop", Flag(true)),
    ("ColorButtons", Flag(true)),
    ("CopyObjectsWithCells", Flag(true)),
    ("DeferAsyncQueries", Flag(false)),
    ("DisplayClipboardWindow", Flag(false)),
    ("DisplayCommentIndicator", Number(-1)),
    ("DisplayDocumentActionTaskPane", Flag(false)),
    ("DisplayDocumentInformationPanel", Flag(false)),
    ("DisplayFormulaAutoComplete", Flag(true)),
    ("DisplayFormulaBar", Flag(true)),
    ("DisplayFullScreen", Flag(false)),
    ("DisplayFunctionToolTips", Flag(true)),
    ("DisplayInfoWindow", Flag(false)),
    ("DisplayInsertOptions", Flag(true)),
    ("DisplayNoteIndicator", Flag(true)),
    ("DisplayPasteOptions", Flag(true)),
    ("DisplayRecentFiles", Flag(true)),
    ("DisplayScrollBars", Flag(true)),
    ("DisplayStatusBar", Flag(true)),
    ("EditDirectlyInCell", Flag(true)),
    ("EnableAnimations", Flag(true)),
    ("EnableAutoComplete", Flag(true)),
    ("EnableLargeOperationAlert", Flag(true)),
    ("EnableLivePreview", Flag(true)),
    ("EnableSound", Flag(false)),
    ("ExtendList", Flag(true)),
    ("FormulaBarHeight", Number(1)),
    ("GenerateTableRefs", Number(1)),
    ("GenerateGetPivotData", Flag(true)),
    ("HighQualityModeForGraphics", Flag(false)),
    ("IgnoreRemoteRequests", Flag(false)),
    ("Interactive", Flag(true)),
    ("LargeButtons", Flag(false)),
    ("LargeOperationCellThousandCount", Number(33554)),
    ("MapPaperSize", Flag(true)),
    ("MoveAfterReturn", Flag(true)),
    ("MoveAfterReturnDirection", Number(-4121)),
    ("ODBCTimeout", Number(45)),
    ("PivotTableSelection", Flag(false)),
    ("PrintCommunication", Flag(true)),
    ("PromptForSummaryInfo", Flag(false)),
    ("RollZoom", Flag(false)),
    ("SheetsInNewWorkbook", Number(1)),
    ("ShowChartTipNames", Flag(true)),
    ("ShowChartTipValues", Flag(true)),
    ("ShowDevTools", Flag(true)),
    ("ShowMenuFloaties", Flag(false)),
    ("ShowSelectionFloaties", Flag(false)),
    ("ShowStartupDialog", Flag(false)),
    ("ShowToolTips", Flag(true)),
    ("ShowWindowsInTaskbar", Flag(true)),
    ("UserControl", Flag(true)),
    ("WarnOnFunctionNameConflict", Flag(true)),
    ("EnableCheckFileExtensions", Flag(true)),
    ("FileValidation", Number(0)),
    ("FileValidationPivot", Number(0)),
    ("FormatStaleValues", Flag(false)),
    ("Left", Points(0.0)),
    ("Top", Points(0.0)),
    ("Width", Points(960.0)),
    ("Height", Points(720.0)),
    ("UsableWidth", Points(942.0)),
    ("UsableHeight", Points(573.0)),
];

/// The Worksheet properties; Excel saves none of them with the file.
const WORKSHEET: &[(&str, Initial)] = &[
    ("DisplayPageBreaks", Flag(false)),
    ("EnableAutoFilter", Flag(false)),
    ("EnableOutlining", Flag(false)),
    ("EnablePivotTable", Flag(false)),
    ("EnableSelection", Number(0)),
    ("EnableFormatConditionsCalculation", Flag(true)),
    ("ScrollArea", Text("")),
];

/// Settings of a workbook for shared editing, recovery and questions to the person, which nothing here asks for.
const WORKBOOK: &[(&str, Initial)] = &[
    ("ChartDataPointTrack", Flag(true)),
    ("ConflictResolution", Number(1)),
    ("DoNotPromptForConvert", Flag(false)),
    ("EnableAutoRecover", Flag(true)),
    ("KeepChangeHistory", Flag(true)),
    ("PersonalViewListSettings", Flag(true)),
    ("PersonalViewPrintSettings", Flag(true)),
];

/// The Window properties a file does not need either: where the window stands and how wide its tab bar is.
const WINDOW: &[(&str, Initial)] = &[
    ("AutoFilterDateGrouping", Flag(true)),
    ("DisplayDataTypeIcons", Flag(true)),
    ("DisplayRuler", Flag(true)),
    ("DisplayWhitespace", Flag(true)),
    ("EnableResize", Flag(true)),
    ("Height", Points(600.0)),
    ("Left", Points(0.0)),
    ("TabRatio", Points(0.6)),
    ("UsableHeight", Points(573.0)),
    ("UsableWidth", Points(942.0)),
    ("Top", Points(0.0)),
    ("Width", Points(960.0)),
];

/// What Excel corrects while a person types. Entries of a macro are never corrected.
const AUTO_CORRECT: &[(&str, Initial)] = &[
    ("CapitalizeNamesOfDays", Flag(true)),
    ("ConvertNumbersWithECharacter", Flag(true)),
    ("CorrectCapsLock", Flag(true)),
    ("CorrectSentenceCap", Flag(true)),
    ("DisplayAutoCorrectOptions", Flag(true)),
    ("ReplaceText", Flag(true)),
    ("TruncateLargeNumbers", Flag(true)),
    ("TruncateLeadingZeros", Flag(true)),
    ("TwoInitialCapitals", Flag(true)),
];

/// The green triangles in the corners of cells.
const ERROR_CHECKING: &[(&str, Initial)] = &[
    ("BackgroundChecking", Flag(true)),
    ("EmptyCellReferences", Flag(false)),
    ("EvaluateToError", Flag(true)),
    ("InconsistentFormula", Flag(true)),
    ("InconsistentTableFormula", Flag(true)),
    ("IndicatorColorIndex", Number(-4105)),
    ("ListDataValidation", Flag(true)),
    ("MisleadingNumberFormats", Flag(true)),
    ("NumberAsText", Flag(true)),
    ("OmittedCells", Flag(true)),
    ("TextDate", Flag(true)),
    ("UnlockedFormulaCells", Flag(true)),
];

/// How often Excel keeps a copy for a crash, in minutes.
const AUTO_RECOVER: &[(&str, Initial)] = &[("Enabled", Flag(true)), ("Time", Number(10))];

/// How long Excel waits between two updates of real-time data, in milliseconds. Here they are shown as they come.
const RTD: &[(&str, Initial)] = &[("ThrottleInterval", Number(2000))];

/// How Excel writes web pages. Nothing here depends on them, because a published page holds only cells.
const WEB_OPTIONS: &[(&str, Initial)] = &[
    ("AllowPNG", Flag(true)),
    ("DownloadComponents", Flag(false)),
    ("Encoding", Number(1252)),
    ("LocationOfComponents", Text("")),
    ("OrganizeInFolder", Flag(true)),
    ("PixelsPerInch", Number(96)),
    ("RelyOnCSS", Flag(true)),
    ("RelyOnVML", Flag(false)),
    ("ScreenSize", Number(4)),
    ("TargetBrowser", Number(4)),
    ("UseLongFileNames", Flag(true)),
];

/// The same for new workbooks, with the settings that only the application has.
const DEFAULT_WEB_OPTIONS: &[(&str, Initial)] = &[
    ("AllowPNG", Flag(true)),
    ("AlwaysSaveInDefaultEncoding", Flag(false)),
    ("CheckIfOfficeIsHTMLEditor", Flag(true)),
    ("DownloadComponents", Flag(false)),
    ("Encoding", Number(1252)),
    ("LoadPictures", Flag(true)),
    ("LocationOfComponents", Text("")),
    ("OrganizeInFolder", Flag(true)),
    ("PixelsPerInch", Number(96)),
    ("RelyOnCSS", Flag(true)),
    ("RelyOnVML", Flag(false)),
    ("SaveHiddenData", Flag(true)),
    ("SaveNewWebPagesAsWebArchives", Flag(true)),
    ("ScreenSize", Number(4)),
    ("TargetBrowser", Number(4)),
    ("UpdateLinksOnSave", Flag(true)),
    ("UseLongFileNames", Flag(true)),
];

const KEPT: [(&str, &[(&str, Initial)]); 10] = [
    ("Application", APPLICATION), ("Workbook", WORKBOOK), ("Worksheet", WORKSHEET), ("Window", WINDOW), ("AutoCorrect", AUTO_CORRECT),
    ("ErrorCheckingOptions", ERROR_CHECKING), ("AutoRecover", AUTO_RECOVER), ("RTD", RTD),
    ("WebOptions", WEB_OPTIONS), ("DefaultWebOptions", DEFAULT_WEB_OPTIONS),
];

/// Where a property of an object is kept: the workbook and sheet, or neither for the application.
pub(crate) type KeptKey = (u64, Option<SheetId>, String);

fn initial(target: &ObjectRef, call: &Call<'_>) -> Option<(KeptKey, Initial)> {
    let member = call.member.name.as_str();
    let (interface, key) = match target.key {
        ObjectKey::Worksheet { workbook, sheet } => ("Worksheet", (workbook, Some(sheet), member.to_owned())),
        ObjectKey::Workbook(workbook) => ("Workbook", (workbook, None, member.to_owned())),
        ObjectKey::BookPart { workbook, .. } => ("WebOptions", (workbook, None, format!("WebOptions {member}"))),
        ObjectKey::BookWindow { workbook, number } => ("Window", (workbook, None, format!("Window {number} {member}"))),
        _ => match Descriptor::get().ty(call.interface).name.as_str() {
            class @ ("AutoCorrect" | "ErrorCheckingOptions" | "AutoRecover" | "RTD" | "DefaultWebOptions") => (class, (0, None, format!("{class} {member}"))),
            _ => ("Application", (0, None, member.to_owned())),
        },
    };
    let (_, list) = KEPT.iter().find(|(name, _)| *name == interface)?;
    list.iter().find(|(name, _)| *name == member).map(|(_, initial)| (key, *initial))
}

/// The value Excel starts with for a property of a list, as a cell holds it.
fn default_of(list: &[(&str, Initial)], member: &str) -> Option<CalcValue> {
    list.iter().find(|(name, _)| *name == member).map(|(_, initial)| match *initial {
        Flag(on) => CalcValue::logical(on),
        Number(number) => CalcValue::number(f64::from(number)),
        Points(points) => CalcValue::number(points),
        Text(text) => CalcValue::text(calc_value::ExcelText::from_interop_assignment(text)),
    })
}

pub(super) fn application_default(member: &str) -> Option<CalcValue> {
    default_of(APPLICATION, member)
}

pub(super) fn window_default(member: &str) -> Option<CalcValue> {
    default_of(WINDOW, member)
}

impl WorkbookAutomation {
    pub(super) fn register_kept(handlers: &mut Handlers<Self>) {
        // These two change what a table does after an entry, so they are no mere values.
        for member in ["AutoExpandListRange", "AutoFillFormulasInLists"] {
            handlers.on("AutoCorrect", member, InvokeKind::Get, Self::table_typing);
            handlers.on("AutoCorrect", member, InvokeKind::Put, Self::put_table_typing);
        }
        for (interface, list) in KEPT {
            for (member, _) in list {
                handlers.on(interface, member, InvokeKind::Get, Self::kept);
                let descriptor = Descriptor::get();
                if descriptor.id(interface).is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, InvokeKind::Put).is_some()) {
                    handlers.on(interface, member, InvokeKind::Put, Self::put_kept);
                }
            }
        }
    }

    fn table_typing(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_app_target(target, |_| {
            let typing = self.runtime().app.table_typing.get();
            Ok(AutoValue::Bool(if call.member.name == "AutoExpandListRange" { typing.grow } else { typing.fill }))
        })
    }

    fn put_table_typing(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let on = geometry::boolean(value)?;
        self.with_app_target(target, |_| {
            let shared = &self.runtime().app.table_typing;
            let typing = shared.get();
            shared.set(if call.member.name == "AutoExpandListRange" {
                crate::TableTyping { grow: on, ..typing }
            } else {
                crate::TableTyping { fill: on, ..typing }
            });
            Ok(AutoValue::Empty)
        })
    }

    fn kept(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_app_target(target, |_| {
            let (key, initial) = initial(target, call).ok_or_else(geometry::type_mismatch)?;
            Ok(self.runtime().app.kept.borrow().get(&key).cloned().unwrap_or(match initial {
                Flag(on) => AutoValue::Bool(on),
                Number(number) => AutoValue::I4(number),
                Points(points) => AutoValue::R8(points),
                Text(text) => AutoValue::text(text),
            }))
        })
    }

    fn put_kept(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let (key, initial) = initial(target, call).ok_or_else(geometry::type_mismatch)?;
        let value = match initial {
            Flag(_) => AutoValue::Bool(geometry::boolean(value)?),
            Number(_) => AutoValue::I4(i32::try_from(geometry::integer(value)?).map_err(|_| geometry::type_mismatch())?),
            Points(_) => AutoValue::R8(super::report_draw::number(value)?),
            Text(_) => AutoValue::text(&value.as_text().unwrap_or_default()),
        };
        if call.member.name == "GenerateTableRefs" && !matches!(value, AutoValue::I4(0 | 1)) {
            return Err(AutoError::excel(5, "Invalid procedure call or argument"));
        }
        // Excel answers a scroll area with an absolute address, whatever it was given.
        let value = match (call.member.name.as_str(), value.as_text()) {
            ("ScrollArea", Some(text)) if !text.is_empty() => {
                let range = self.invoke_named(target, "Range", InvokeKind::Get, &[AutoValue::text(&text)])?;
                let AutoValue::Object(range) = range else { return Err(geometry::type_mismatch()) };
                self.invoke_named(&range, "Address", InvokeKind::Get, &[])?
            }
            _ => value,
        };
        // xlNormal, xlMaximized and xlMinimized.
        if call.member.name == "WindowState" && !matches!(value, AutoValue::I4(-4143 | -4137 | -4140)) {
            return Err(AutoError::excel(1004, "Method 'WindowState' of object '_Application' failed"));
        }
        if call.member.name == "SheetsInNewWorkbook" && !matches!(value, AutoValue::I4(1..=255)) {
            return Err(AutoError::excel(1004, "Unable to set the SheetsInNewWorkbook property of the Application class"));
        }
        if call.member.name == "EnableSelection" && let (Some(sheet), AutoValue::I4(which)) = (key.1, &value) {
            self.with_target(target, |access, _| {
                if let super::Access::Session(session, _) = access {
                    session.host().enable_selection(sheet, *which);
                }
                Ok(AutoValue::Empty)
            })?;
        }
        self.with_app_target(target, |_| {
            self.runtime().app.kept.borrow_mut().insert(key, value);
            Ok(AutoValue::Empty)
        })
    }
}
