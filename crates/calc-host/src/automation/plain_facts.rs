//! What Excel 16.0.20729 answers for members of features that DNA Calc does not have (dc-3zb90): shared workbooks, mailers,
//! document servers, OLAP sources, lists of a SharePoint site. A program reads the same as in an Excel where nobody uses
//! them. Setting one to what it is already changes nothing; anything else is refused by name.
use super::range_facts::RANGES;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_object_model::{BookPart, Descriptor};

/// What a member answers.
#[derive(Clone, Copy)]
enum Fact {
    Flag(bool),
    Number(i32),
    Text(&'static str),
    /// No object, or a method without an answer.
    Empty,
    /// The error with that number.
    Error(i32),
}
use Fact::{Empty, Error, Flag, Number, Text};

/// What setting a member does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Set {
    /// There is no way to set it.
    Never,
    /// Only to the value it has.
    Same,
    /// Excel takes any value and keeps its own.
    Ignored,
    /// Excel gives error 1004.
    Refused,
}
use Set::{Ignored, Never, Refused, Same};

const PROPERTIES: &[(&str, &str, Fact, Set)] = &[
    ("Application", "_Default", Text("Microsoft Excel"), Never),
    ("Application", "Value", Text("Microsoft Excel"), Never),
    ("Application", "ArbitraryXMLSupportAvailable", Flag(true), Never),
    ("Application", "ClusterConnector", Text(""), Same),
    ("Application", "DDEAppReturnCode", Number(0), Never),
    ("Application", "MaxSupportedCompatibilityVersion", Number(2), Never),
    ("Application", "UseClusterConnector", Flag(false), Same),
    // The newest rules of calculation. The older ones are those of Excel 2007 and 2010.
    ("Workbook", "AccuracyVersion", Number(0), Same),
    ("Workbook", "CompatibilityVersion", Number(2), Same),
    ("Workbook", "ActiveSlicer", Empty, Never),
    ("Workbook", "AutoUpdateFrequency", Number(0), Refused),
    ("Workbook", "AutoUpdateSaveChanges", Error(1004), Refused),
    ("Workbook", "CaseSensitive", Flag(false), Never),
    ("Workbook", "ChangeHistoryDuration", Number(0), Ignored),
    ("Workbook", "CommandBars", Empty, Never),
    ("Workbook", "ConnectionsDisabled", Flag(false), Never),
    ("Workbook", "Container", Error(1004), Never),
    ("Workbook", "ContentTypeProperties", Error(440), Never),
    ("Workbook", "EncryptionProvider", Text(""), Same),
    ("Workbook", "EnvelopeVisible", Flag(false), Same),
    ("Workbook", "Excel8CompatibilityMode", Flag(false), Never),
    ("Workbook", "HasMailer", Flag(false), Same),
    ("Workbook", "HighlightChangesOnScreen", Flag(false), Refused),
    ("Workbook", "ListChangesOnNewSheet", Flag(false), Refused),
    ("Workbook", "Mailer", Error(1004), Never),
    ("Workbook", "PasswordEncryptionAlgorithm", Text(""), Never),
    ("Workbook", "PasswordEncryptionFileProperties", Flag(true), Never),
    ("Workbook", "PasswordEncryptionKeyLength", Number(0), Never),
    ("Workbook", "PasswordEncryptionProvider", Text(""), Never),
    ("Workbook", "ProtectWindows", Flag(false), Never),
    ("Workbook", "RevisionNumber", Number(0), Never),
    ("Workbook", "ServerPolicy", Error(440), Never),
    ("Workbook", "ServerViewableItems", Error(1004), Never),
    ("Workbook", "UseWholeCellCriteria", Flag(true), Never),
    ("Workbook", "UseWildcards", Flag(true), Never),
    ("Workbook", "WorkIdentity", Text(""), Same),
    // How the formulas and entries of Lotus 1-2-3 are read.
    ("Worksheet", "TransitionExpEval", Flag(false), Same),
    ("Worksheet", "TransitionFormEntry", Flag(false), Same),
    ("Sheets", "HPageBreaks", Error(450), Never),
    ("Sheets", "VPageBreaks", Error(450), Never),
    ("Windows", "SyncScrollingSideBySide", Flag(false), Same),
    ("Range", "HasRichDataType", Flag(false), Never),
    ("Range", "LinkedDataTypeState", Number(0), Never),
    ("Range", "MDX", Text(""), Never),
    ("Range", "Phonetics", Empty, Never),
    ("Range", "ServerActions", Error(1004), Never),
    ("Outline", "AutomaticStyles", Flag(false), Same),
    ("ListObject", "DisplayRightToLeft", Flag(false), Never),
    ("ListObject", "SharePointURL", Error(1004), Never),
    ("ListObject", "TableObject", Error(1004), Never),
    ("ListObject", "XmlMap", Empty, Never),
    // They belong to macros of Excel 4.0.
    ("Name", "Category", Error(1004), Refused),
    ("Name", "CategoryLocal", Error(1004), Refused),
    ("Name", "ShortcutKey", Error(1004), Refused),
    ("Chart", "ShowExpandCollapseEntireFieldButtons", Flag(false), Refused),
];

const METHODS: &[(&str, &str, Fact)] = &[
    ("Application", "GetPhonetic", Text("")),
    ("Workbook", "AcceptAllChanges", Error(1004)),
    ("Workbook", "EnableConnections", Empty),
    ("Workbook", "CanCheckIn", Flag(false)),
    ("Workbooks", "CanCheckOut", Error(1004)),
    ("Windows", "BreakSideBySide", Flag(false)),
    ("Windows", "ResetPositionsSideBySide", Empty),
    ("ListObject", "Refresh", Error(1004)),
    ("ListObject", "UpdateChanges", Error(1004)),
    ("Workbook", "ExclusiveAccess", Error(1004)),
    ("Workbook", "PurgeChangeHistoryNow", Error(1004)),
    ("Workbook", "RejectAllChanges", Error(1004)),
    ("Workbook", "ReloadAs", Error(1004)),
    ("Workbook", "RemoveUser", Error(1004)),
    ("Workbook", "UnprotectSharing", Empty),
    ("Range", "AllocateChanges", Error(1004)),
    ("Range", "DataTypeToText", Error(1004)),
    ("Range", "DiscardChanges", Error(1004)),
    ("Range", "SetPhonetic", Empty),
    // As Speech.Speak: nothing is read aloud here.
    ("Range", "Speak", Empty),
];

/// Lists that are empty where nothing went wrong and nobody made anything for them.
const LISTS: &[(&str, &str, &str)] = &[
    ("Application", "ODBCErrors", "ODBCErrors"),
    ("Application", "OLEDBErrors", "OLEDBErrors"),
    ("Workbook", "XmlMaps", "XmlMaps"),
    ("Workbook", "XmlNamespaces", "XmlNamespaces"),
];

fn failure(number: i32) -> AutoError {
    AutoError::excel(number, match number {
        440 => "Automation error",
        450 => "Wrong number of arguments or invalid property assignment",
        _ => "Application-defined or object-defined error",
    })
}

fn answer(fact: Fact) -> Reply {
    Ok(match fact {
        Flag(on) => AutoValue::Bool(on),
        Number(number) => AutoValue::I4(number),
        Text(text) => AutoValue::text(text),
        Empty => AutoValue::Empty,
        Error(number) => return Err(failure(number)),
    })
}

fn class_of(call: &Call<'_>) -> &'static str {
    Descriptor::get().ty(call.interface).name.trim_start_matches('_')
}

impl WorkbookAutomation {
    pub(super) fn register_plain_facts(handlers: &mut Handlers<Self>) {
        for (class, member, _, set) in PROPERTIES {
            handlers.on(class, member, Get, |m, t, c| {
                no_args(c)?;
                let (.., fact, _) = PROPERTIES.iter().find(|(class, member, ..)| *class == class_of(c) && *member == c.member.name).ok_or_else(geometry::type_mismatch)?;
                m.of_living(t, || answer(*fact))
            });
            if *set != Never {
                handlers.on(class, member, Put, Self::put_plain_fact);
            }
        }
        for (class, member, _) in METHODS {
            handlers.on(class, member, Method, |m, t, c| {
                let (.., fact) = METHODS.iter().find(|(class, member, _)| *class == class_of(c) && *member == c.member.name).ok_or_else(geometry::type_mismatch)?;
                m.of_living(t, || answer(*fact))
            });
        }
        for (class, member, list) in LISTS {
            handlers.on(class, member, Get, |m, t, c| {
                no_args(c)?;
                let (.., list) = LISTS.iter().find(|(class, member, _)| *class == class_of(c) && *member == c.member.name).ok_or_else(geometry::type_mismatch)?;
                let ObjectKey::Workbook(workbook) = t.key else {
                    return m.with_app_target(t, |_| Ok(AutoValue::Object(object(list, ObjectKey::BookPart { workbook: 0, part: BookPart::Nothing(list) }))));
                };
                m.with_target(t, |access, _| {
                    if Self::session_of(access, c)?.host().loaded().has_part("xl/xmlMaps.xml") {
                        return Err(AutoError::not_modelled(format!("{} of a file that has some", c.label()), RANGES));
                    }
                    Ok(AutoValue::Object(object(list, ObjectKey::BookPart { workbook, part: BookPart::Nothing(list) })))
                })
            });
            handlers.on(list, "Count", Get, |_, _, c| no_args(c).map(|()| AutoValue::I4(0)));
        }
    }

    /// The answer for an object that is still there: Excel gives error 424 or 1004 for one of a closed workbook.
    pub(super) fn of_living(&self, target: &ObjectRef, read: impl Fn() -> Reply) -> Reply {
        match target.key {
            ObjectKey::Application => self.with_app_target(target, |_| read()),
            _ => self.with_target(target, |_, _| read()),
        }
    }

    fn put_plain_fact(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let (.., fact, set) = PROPERTIES.iter().find(|(class, member, ..)| *class == class_of(call) && *member == call.member.name).ok_or_else(geometry::type_mismatch)?;
        let same = match *fact {
            Flag(on) => geometry::boolean(value)? == on,
            Number(number) => geometry::integer(value)? == i64::from(number),
            Text(text) => value.as_text().is_some_and(|held| held == text),
            _ => false,
        };
        self.of_living(target, || match set {
            Refused => Err(failure(1004)),
            Ignored => Ok(AutoValue::Empty),
            _ if same => Ok(AutoValue::Empty),
            _ => Err(AutoError::not_modelled(format!("Setting {} to another value", call.label()), RANGES)),
        })
    }
}
