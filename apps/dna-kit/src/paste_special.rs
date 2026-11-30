//! Classic's workbook clipboard commands and Paste Special on the shared dialog frame.

use crate::dialog::{
    self, Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value,
};
use crate::{Live, Session, ViewCommand};
use calc_skin::grid::Area;
use calc_skin::{
    Batch, ModelChange, Operation, PasteArithmetic, PasteContents, PastePart, Refusal, SourceRef,
    ViewId, WorkbookId,
};
use leptos::prelude::*;

pub const OPEN: &str = "classic.paste-special";
pub const SELECT_VALUES: &str = "classic.select-paste-special-values";
pub const LINK: &str = "classic.paste-link";

const PART: FieldId = "paste.part";
const ARITHMETIC: FieldId = "paste.operation";
const SKIP_BLANKS: FieldId = "paste.skip-blanks";
const TRANSPOSE: FieldId = "paste.transpose";
const LINK_BUTTON: FieldId = "paste.link";
const LINK_REQUESTED: FieldId = "paste.link-requested";
const COPY: FieldId = "paste.copy";
const PASTE_ALL: PasteContents = PasteContents::Special {
    part: PastePart::All,
    transpose: false,
    skip_blanks: false,
    arithmetic: None,
};

struct Destination {
    target: Target,
    copy: u64,
}

impl Destination {
    fn batch(&self, label: &str, contents: PasteContents) -> Batch {
        paste_batch(&self.target, self.copy, label, contents)
    }
}

#[derive(Clone, Copy, Default)]
struct Clipboard(RwSignal<ClipboardState>);

#[derive(Clone, Copy, PartialEq, Eq)]
struct CopySource {
    workbook: WorkbookId,
    id: u64,
    area: Area,
}

#[derive(Clone, Copy, Default)]
struct ClipboardState {
    sequence: u64,
    pending: Option<CopySource>,
    copied: Option<CopySource>,
    outline: Option<CopySource>,
}

impl Clipboard {
    fn copy_for(self, workbook: WorkbookId) -> Result<u64, String> {
        self.0.with_untracked(|state| {
            [state.pending, state.copied].into_iter().flatten()
                .find(|copy| copy.workbook == workbook).map(|copy| copy.id)
        })
            .ok_or_else(|| "Copy worksheet cells before pasting.".into())
    }

    fn destination(self, session: Session) -> Result<Destination, String> {
        let target = Target::selection(session)?;
        let copy = self.copy_for(target.workbook)?;
        if target.areas.len() != 1 {
            return Err("Select one rectangular range of worksheet cells.".into());
        }
        Ok(Destination { target, copy })
    }

    fn copy(self, session: Session, workbook: WorkbookId, area: Area) -> Result<(), String> {
        let id = self.0.with_untracked(|state| state.sequence.checked_add(1))
            .ok_or("The workbook clipboard has no available copy identity.")?;
        let copy = CopySource { workbook, id, area };
        self.0.update(|state| {
            state.sequence = id;
            state.pending = Some(copy);
            state.outline = Some(copy);
        });
        session.operate_then(
            Operation::CopyCells { workbook, copy: id, from: area },
            Some("Copied worksheet cells.".into()),
            move |result| self.0.update(|state| {
                let accepted = result.is_ok_and(|stamp| stamp.workbook == workbook);
                if accepted && state.copied.is_none_or(|older| older.id < id) {
                    state.copied = Some(copy);
                }
                if state.pending == Some(copy) {
                    state.pending = None;
                }
                if !accepted && state.outline == Some(copy) {
                    state.outline = None;
                }
            }),
        );
        Ok(())
    }
}

/// The current copy outline, once the workbook has accepted the snapshot.
pub fn copy_outline(session: Session) -> Option<Area> {
    let workbook = session.stamp()?.workbook;
    session.local::<Clipboard>().0.with(|state| {
        let outline = state.outline?;
        (outline.workbook == workbook && state.copied == Some(outline)).then_some(outline.area)
    })
}

/// Clear the active copy outline. The accepted clipboard contents remain available.
pub fn cancel_copy(session: Session) -> bool {
    let clipboard = session.local::<Clipboard>();
    let workbook = session.stamp().map(|stamp| stamp.workbook);
    clipboard.0.try_update(|state| {
        if workbook.is_some_and(|book| state.outline.is_some_and(|copy| copy.workbook == book)) {
            state.outline = None;
            true
        } else {
            false
        }
    }).unwrap_or(false)
}

/// In copy mode, Enter pastes through the workbook seam and clears that outline on success.
pub fn paste_once(session: Session) -> Result<bool, String> {
    let clipboard = session.local::<Clipboard>();
    let Some(workbook) = session.stamp().map(|stamp| stamp.workbook) else { return Ok(false) };
    let Some(outline) = clipboard.0.with_untracked(|state| state.outline)
        .filter(|copy| copy.workbook == workbook)
    else {
        return Ok(false);
    };
    let to = clipboard.destination(session)?;
    session.submit_then(to.batch("Paste", PASTE_ALL), move || {
        clipboard.0.update(|state| {
            if state.outline == Some(outline) {
                state.outline = None;
            }
        });
    });
    Ok(true)
}

fn paste_batch(target: &Target, copy: u64, label: &str, contents: PasteContents) -> Batch {
    target.batch(
        label,
        ModelChange::PasteCopied {
            copy,
            to: target.areas[0],
            contents,
        },
    )
}

fn single_range(session: Session) -> Result<Area, String> {
    if let Some(selection) = session.selection()
        && let SourceRef::Cells { areas, .. } = selection.target
        && let [area] = areas.as_slice()
    {
        return Ok(*area);
    }
    Err("Select one rectangular range of worksheet cells.".into())
}

pub fn commands(view: &ViewId, session: Session) -> [ViewCommand; 11] {
    let clipboard = session.local::<Clipboard>();
    let paste = |id, label, chords: &[&'static str], contents| {
        ViewCommand::new(view, id, label, chords, move |_| {
            if dialog::open(session) == Some(FAMILY.id) {
                let target = dialog::target(session).ok_or("Open Paste Special first.")?;
                let copy =
                    dialog::read(session, copied_snapshot).ok_or("Open Paste Special first.")??;
                return dialog::complete(
                    session,
                    Commit::Edit(paste_batch(&target, copy, label, contents)),
                );
            }
            let to = clipboard.destination(session)?;
            session.submit(to.batch(label, contents));
            Ok(())
        })
        .when("mode:ready && writable")
    };
    let special = |part| PasteContents::Special {
        part,
        transpose: false,
        skip_blanks: false,
        arithmetic: None,
    };
    [
        ViewCommand::new(
            view,
            "classic.copy-cells",
            "Copy cells",
            &["Ctrl+C"],
            move |_| {
                let workbook = session
                    .stamp()
                    .ok_or("The workbook is unavailable.")?
                    .workbook;
                let from = single_range(session)?;
                clipboard.copy(session, workbook, from)
            },
        )
        .when("mode:ready"),
        paste(
            "classic.paste-values",
            "Paste Values",
            &["Ctrl+Shift+V"],
            PasteContents::Values,
        ),
        paste(
            "classic.paste-formulas",
            "Paste Formulas",
            &[],
            PasteContents::Formulas,
        ),
        paste(
            "classic.paste-transpose",
            "Paste Transpose",
            &[],
            PasteContents::AllTransposed,
        ),
        paste("classic.paste-all", "Paste", &["Ctrl+V"], PASTE_ALL),
        paste(
            "classic.paste-values-number-formats",
            "Paste Values and Number Formatting",
            &[],
            special(PastePart::ValuesAndNumberFormats),
        ),
        paste(
            "classic.paste-formulas-number-formats",
            "Paste Formulas and Number Formatting",
            &[],
            special(PastePart::FormulasAndNumberFormats),
        ),
        paste(
            "classic.paste-formatting",
            "Paste Formatting",
            &[],
            special(PastePart::Formats),
        ),
        paste(
            "classic.paste-no-borders",
            "Paste No Borders",
            &[],
            special(PastePart::AllExceptBorders),
        ),
        ViewCommand::new(
            view,
            SELECT_VALUES,
            "Select Values in Paste Special",
            &[],
            move |_| {
                if dialog::open(session) != Some(FAMILY.id) {
                    return Err("Open Paste Special first.".into());
                }
                dialog::change(session, PART, Value::Choice(Some("values".into())));
                Ok(())
            },
        )
        .when("mode:ready && writable"),
        paste(LINK, "Paste Link", &[], PasteContents::Link),
    ]
}

const PARTS: &[(PastePart, &str, &str)] = &[
    (PastePart::All, "all", "&All"),
    (PastePart::Formulas, "formulas", "&Formulas"),
    (PastePart::Values, "values", "&Values"),
    (PastePart::Formats, "formats", "Forma&ts"),
    (PastePart::Comments, "comments", "&Comments and notes"),
    (PastePart::Validation, "validation", "Validatio&n"),
    (
        PastePart::AllUsingSourceTheme,
        "source-theme",
        "All using source t&heme",
    ),
    (
        PastePart::AllExceptBorders,
        "no-borders",
        "All e&xcept borders",
    ),
    (PastePart::ColumnWidths, "column-widths", "Column &widths"),
    (
        PastePart::FormulasAndNumberFormats,
        "formula-formats",
        "Fo&rmulas and number formats",
    ),
    (
        PastePart::ValuesAndNumberFormats,
        "value-formats",
        "Val&ues and number formats",
    ),
    (
        PastePart::AllMergingConditionalFormats,
        "merge-formats",
        "All merging conditional formats",
    ),
];

const OPERATIONS: &[(Option<PasteArithmetic>, &str, &str)] = &[
    (None, "none", "None"),
    (Some(PasteArithmetic::Add), "add", "A&dd"),
    (Some(PasteArithmetic::Subtract), "subtract", "&Subtract"),
    (Some(PasteArithmetic::Multiply), "multiply", "&Multiply"),
    (Some(PasteArithmetic::Divide), "divide", "D&ivide"),
];

pub static FAMILY: Family = Family {
    id: "paste-special",
    command: OPEN,
    label: "Paste Special",
    chords: &["Ctrl+Alt+V"],
    when: "mode:ready && writable",
    target: |session| {
        session
            .local::<Clipboard>()
            .destination(session)
            .map(|destination| destination.target)
    },
    spec,
    begin: Family::no_read,
    poll: read_copy,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: paste_link,
    custom: Family::no_custom,
    commit: paste_special,
    done: Family::no_done,
    modal: true,
};

fn spec(_: &Target) -> Spec {
    Spec {
        id: FAMILY.id,
        title: FAMILY.label,
        accept: "OK",
        tabs: vec![Tab {
            id: "paste",
            label: "Paste Special",
            fields: vec![
                Field::new(
                    PART,
                    "Paste",
                    Kind::Options(
                        PARTS
                            .iter()
                            .map(|(_, id, label)| Choice::new(*id, *label))
                            .collect(),
                    ),
                ),
                Field::new(SKIP_BLANKS, "&Skip blanks", Kind::Check),
                Field::new(
                    ARITHMETIC,
                    "Operation",
                    Kind::Options(
                        OPERATIONS
                            .iter()
                            .map(|(_, id, label)| Choice::new(*id, *label))
                            .collect(),
                    ),
                ),
                Field::new(TRANSPOSE, "Transpos&e", Kind::Check),
                Field::new(LINK_BUTTON, "Paste Link", Kind::Button),
            ],
        }],
    }
}

fn read_copy(session: Session, target: &Target, state: &mut State) -> Live<()> {
    match session.local::<Clipboard>().copy_for(target.workbook) {
        Ok(copy) => {
            state.set_text(COPY, copy.to_string());
            state.set_choice(PART, "all");
            state.set_choice(ARITHMETIC, "none");
            Live::Ready(())
        }
        Err(reason) => Live::Refused(Refusal::Invalid { reason }),
    }
}

fn paste_link(session: Session, _: &State, field: FieldId) {
    if field != LINK_BUTTON {
        return;
    }
    dialog::change(session, LINK_REQUESTED, Value::Flag(Some(true)));
    if let Err(message) = dialog::accept(session) {
        dialog::change(session, LINK_REQUESTED, Value::Flag(Some(false)));
        dialog::say(session, message);
    }
}

fn copied_snapshot(state: &State) -> Result<u64, String> {
    state
        .text(COPY)
        .parse()
        .map_err(|_| "Copy worksheet cells before pasting.".into())
}

fn paste_special(state: &State, target: &Target) -> Result<Commit, String> {
    let copy = copied_snapshot(state)?;
    if state.flag(LINK_REQUESTED) == Some(true) {
        return Ok(Commit::Edit(paste_batch(
            target,
            copy,
            "Paste Link",
            PasteContents::Link,
        )));
    }
    let part = state.choice(PART).ok_or("Choose what to paste.")?;
    let (part, _, _) = PARTS
        .iter()
        .find(|(_, id, _)| *id == part)
        .ok_or("Choose what to paste.")?;
    let operation = state
        .choice(ARITHMETIC)
        .ok_or("Choose a paste operation.")?;
    let (arithmetic, _, _) = OPERATIONS
        .iter()
        .find(|(_, id, _)| *id == operation)
        .ok_or("Choose a paste operation.")?;
    let contents = PasteContents::Special {
        part: *part,
        transpose: state.flag(TRANSPOSE) == Some(true),
        skip_blanks: state.flag(SKIP_BLANKS) == Some(true),
        arithmetic: *arithmetic,
    };
    Ok(Commit::Edit(paste_batch(
        target,
        copy,
        FAMILY.label,
        contents,
    )))
}
