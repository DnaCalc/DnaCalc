//! Protect Sheet, Protect Workbook and their opposites (UI_PLAN U0.11, dc-7z17s), as Excel 16.0.20625 shows them
//! (docs/research/protection-2026-12-22). One command protects or unprotects, by what is protected now. A password
//! lives in the open dialog and in the confirmation that follows it, and goes to the host once.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, open_with_target};
use crate::{Live, Session, ViewCommand};
use calc_skin::grid::Sheet;
use calc_skin::{Operation, PASSWORD_LIMIT, ProtectionTarget, SheetAllowance, SheetSummary, WorkbookId, WorkbookSummary};
use leptos::prelude::*;

pub const SHEET: &str = "classic.protect-sheet";
pub const WORKBOOK: &str = "classic.protect-workbook";

const PASSWORD: FieldId = "protection.password";
const AGAIN: FieldId = "protection.again";
const CONTENTS: FieldId = "protection.contents";
const STRUCTURE: FieldId = "protection.structure";
const WINDOWS: FieldId = "protection.windows";
const NOTE: FieldId = "protection.note";

pub(crate) const NOT_IDENTICAL: &str = "Confirmation password is not identical.";

/// What a double-click on a tab says while the structure is protected.
pub const STRUCTURE_LOCKED: &str = "Workbook is protected and cannot be changed.";

/// The list of Protect Sheet: each field, its caption and its place in the allowance.
type Item = (FieldId, &'static str, fn(&mut SheetAllowance) -> &mut bool);
const ITEMS: [Item; 15] = [
    ("allow.select-locked", "Select &locked cells", |of| &mut of.select_locked),
    ("allow.select-unlocked", "Select &unlocked cells", |of| &mut of.select_unlocked),
    ("allow.format-cells", "&Format cells", |of| &mut of.format_cells),
    ("allow.format-columns", "For&mat columns", |of| &mut of.format_columns),
    ("allow.format-rows", "Format &rows", |of| &mut of.format_rows),
    ("allow.insert-columns", "&Insert columns", |of| &mut of.insert_columns),
    ("allow.insert-rows", "I&nsert rows", |of| &mut of.insert_rows),
    ("allow.insert-hyperlinks", "Insert &hyperlinks", |of| &mut of.insert_hyperlinks),
    ("allow.delete-columns", "&Delete columns", |of| &mut of.delete_columns),
    ("allow.delete-rows", "Delete ro&ws", |of| &mut of.delete_rows),
    ("allow.sort", "&Sort", |of| &mut of.sort),
    ("allow.filter", "Use &AutoFilter", |of| &mut of.filter),
    ("allow.pivot", "Use Pi&votTable and PivotChart", |of| &mut of.pivot),
    ("allow.objects", "Edit o&bjects", |of| &mut of.objects),
    ("allow.scenarios", "&Edit scenarios", |of| &mut of.scenarios),
];

/// A password in the page. It is never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    pub(crate) fn new(text: &str) -> Self {
        Self(text.to_owned())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn take(self) -> String {
        self.0
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password")
    }
}

/// What a protection dialog's OK asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Protect(Plan),
    /// The password typed a second time.
    Confirm(Password),
    Unprotect(ProtectionTarget, Password),
    /// The password of the file that waits to open.
    Open(Password),
    /// The password that shows the workbook behind an App.
    LookInside(Password),
}

/// A protection as its dialog holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    target: ProtectionTarget,
    allowed: SheetAllowance,
    password: Password,
}

#[derive(Clone, Copy)]
struct Held {
    /// The protection whose password is being confirmed, or whose dialog comes back after a different one.
    plan: StoredValue<Option<Plan>, LocalStorage>,
    /// What was last allowed on each sheet: its next Protect Sheet starts from there.
    allowed: StoredValue<Vec<((WorkbookId, Sheet), SheetAllowance)>, LocalStorage>,
    /// The file that needs a password to open: its name and bytes.
    file: StoredValue<Option<(String, Vec<u8>)>, LocalStorage>,
}

impl Default for Held {
    fn default() -> Self {
        Self { plan: StoredValue::new_local(None), allowed: StoredValue::new_local(Vec::new()), file: StoredValue::new_local(None) }
    }
}

impl Held {
    fn of(session: Session) -> Self {
        session.local::<Self>()
    }

    fn take_plan(self) -> Option<Plan> {
        self.plan.try_update_value(Option::take).flatten()
    }

    fn remember(self, workbook: WorkbookId, target: ProtectionTarget, allowed: SheetAllowance) {
        let ProtectionTarget::Sheet(sheet) = target else { return };
        self.allowed.update_value(|all| {
            // The sheets of a workbook that was closed never come back under its number.
            all.retain(|((book, of), _)| *book == workbook && *of != sheet);
            all.push(((workbook, sheet), allowed));
        });
    }
}

fn password_field(id: FieldId, label: &'static str) -> Field {
    Field::new(id, label, Kind::Password { max_length: PASSWORD_LIMIT as u16 })
}

const fn family(
    id: &'static str,
    label: &'static str,
    spec: fn(&Target) -> Spec,
    poll: fn(Session, &Target, &mut State) -> Live<()>,
    commit: fn(&State, &Target) -> Result<Commit, String>,
) -> Family {
    Family {
        id,
        command: "",
        label,
        chords: &[],
        when: "mode:ready && writable",
        target: Target::sheet,
        spec,
        begin: Family::no_read,
        poll,
        end: Family::no_end,
        enabled: |_, id| id != WINDOWS,
        shown: Family::always,
        changed: follow,
        press: Family::unlinked,
        commit,
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

/// OK is grey with nothing to protect.
fn follow(state: &mut State, _: FieldId) {
    state.accepts = [CONTENTS, STRUCTURE].iter().all(|id| state.flag(id) != Some(false));
}

static PROTECT_SHEET: Family = family(
    "protect-sheet",
    "Protect Sheet",
    |_| {
        let mut fields = vec![
            password_field(PASSWORD, "&Password to unprotect sheet:"),
            Field::new(CONTENTS, "Protect worksheet and &contents of locked cells", Kind::Check),
        ];
        fields.extend(ITEMS.map(|(id, label, _)| {
            Field::new(id, label, Kind::Check).in_group("Allow all users of this worksheet to:")
        }));
        Spec {
            id: "protect-sheet",
            title: "Protect Sheet",
            accept: "OK",
            tabs: vec![Tab { id: "protect-sheet", label: "Protect Sheet", fields }],
        }
    },
    |session, target, state| {
        let held = Held::of(session);
        let back = held.take_plan();
        let mut allowed = back.as_ref().map(|plan| plan.allowed).or_else(|| held.allowed.with_value(|all| {
            all.iter().find(|(of, _)| *of == (target.workbook, target.sheet)).map(|(_, allowed)| *allowed)
        })).unwrap_or_default();
        state.set_flag(CONTENTS, true);
        for (id, _, of) in ITEMS {
            state.set_flag(id, *of(&mut allowed));
        }
        come_back(state, back);
        Live::Ready(())
    },
    |state, target| {
        let mut allowed = SheetAllowance::default();
        for (id, _, of) in ITEMS {
            *of(&mut allowed) = state.flag(id) == Some(true);
        }
        let password = Password(state.text(PASSWORD).to_owned());
        Ok(Commit::Protection(Step::Protect(Plan { target: ProtectionTarget::Sheet(target.sheet), allowed, password })))
    },
);

static PROTECT_WORKBOOK: Family = family(
    "protect-workbook",
    "Protect Workbook",
    |_| Spec {
        id: "protect-workbook",
        title: "Protect Structure and Windows",
        accept: "OK",
        tabs: vec![Tab {
            id: "protect-workbook",
            label: "Protect Workbook",
            fields: vec![
                password_field(PASSWORD, "&Password (optional):"),
                Field::new(STRUCTURE, "&Structure", Kind::Check).in_group("Protect workbook for"),
                Field::new(WINDOWS, "Windows", Kind::Check).in_group("Protect workbook for"),
            ],
        }],
    },
    |session, _, state| {
        state.set_flag(STRUCTURE, true);
        come_back(state, Held::of(session).take_plan());
        Live::Ready(())
    },
    |state, _| Ok(Commit::Protection(Step::Protect(Plan {
        target: ProtectionTarget::Structure,
        allowed: SheetAllowance::default(),
        password: Password(state.text(PASSWORD).to_owned()),
    }))),
);

/// The dialog returns with its password after a different confirmation.
fn come_back(state: &mut State, plan: Option<Plan>) {
    if let Some(plan) = plan {
        state.set_text(PASSWORD, plan.password.0);
        state.message = Some(NOT_IDENTICAL.into());
    }
}

const fn confirmation(id: &'static str, spec: fn(&Target) -> Spec) -> Family {
    let mut family = family(id, "Confirm Password", spec, Family::ready, |state, _| {
        Ok(Commit::Protection(Step::Confirm(Password(state.text(AGAIN).to_owned()))))
    });
    family.end = |session| {
        Held::of(session).take_plan();
    };
    family
}

fn confirm_spec(id: &'static str, note: &'static str) -> Spec {
    Spec {
        id,
        title: "Confirm Password",
        accept: "OK",
        tabs: vec![Tab {
            id,
            label: "Confirm Password",
            fields: vec![password_field(AGAIN, "&Reenter password to proceed."), Field::new(NOTE, note, Kind::Note)],
        }],
    }
}

static CONFIRM_SHEET: Family = confirmation("confirm-sheet-password", |_| {
    confirm_spec("confirm-sheet-password", "Sheet protection helps prevent accidental edits.")
});

static CONFIRM_WORKBOOK: Family = confirmation("confirm-workbook-password", |_| {
    confirm_spec(
        "confirm-workbook-password",
        "Caution: If you lose or forget the password, it cannot be recovered. It is advisable to keep a list of passwords \
         and their corresponding workbook and sheet names in a safe place.  (Remember that passwords are case-sensitive.)",
    )
});

fn unprotect_spec(id: &'static str, title: &'static str) -> Spec {
    Spec {
        id,
        title,
        accept: "OK",
        tabs: vec![Tab { id, label: title, fields: vec![password_field(PASSWORD, "&Password:")] }],
    }
}

static UNPROTECT_SHEET: Family = family(
    "unprotect-sheet",
    "Unprotect Sheet",
    |_| unprotect_spec("unprotect-sheet", "Unprotect Sheet"),
    Family::ready,
    |state, target| {
        let password = Password(state.text(PASSWORD).to_owned());
        Ok(Commit::Protection(Step::Unprotect(ProtectionTarget::Sheet(target.sheet), password)))
    },
);

static UNPROTECT_WORKBOOK: Family = family(
    "unprotect-workbook",
    "Unprotect Workbook",
    |_| unprotect_spec("unprotect-workbook", "Unprotect Workbook"),
    Family::ready,
    |state, _| {
        let password = Password(state.text(PASSWORD).to_owned());
        Ok(Commit::Protection(Step::Unprotect(ProtectionTarget::Structure, password)))
    },
);

static OPEN_FILE: Family = family(
    "open-password",
    "Password",
    |_| Spec {
        id: "open-password",
        title: "Password",
        accept: "OK",
        tabs: vec![Tab {
            id: "open-password",
            label: "Password",
            fields: vec![Field::new(NOTE, "This file is protected.", Kind::Note), password_field(PASSWORD, "&Password:")],
        }],
    },
    Family::ready,
    |state, _| Ok(Commit::Protection(Step::Open(Password(state.text(PASSWORD).to_owned())))),
);

static LOOK_INSIDE: Family = {
    let mut family = family(
        "show-workbook",
        "Show the workbook",
        |_| Spec {
            id: "show-workbook",
            title: "Show the workbook",
            accept: "OK",
            tabs: vec![Tab {
                id: "show-workbook",
                label: "Show the workbook",
                fields: vec![
                    Field::new(NOTE, "Its maker protected this workbook.", Kind::Note),
                    password_field(PASSWORD, "&Password:"),
                ],
            }],
        },
        Family::ready,
        |state, _| Ok(Commit::Protection(Step::LookInside(Password(state.text(PASSWORD).to_owned())))),
    );
    family.when = "mode:ready";
    family
};

/// Asks for the password of a workbook that shows only its App.
pub(crate) fn ask_to_look_inside(session: Session) -> Result<(), String> {
    open_with_target(session, &LOOK_INSIDE, || Target::sheet(session))
}

/// Asks for the password of a file that needs one to open.
pub(crate) fn ask_open_password(session: Session, name: String, bytes: Vec<u8>) {
    Held::of(session).file.set_value(Some((name, bytes)));
    if let Err(why) = open_with_target(session, &OPEN_FILE, || Target::sheet(session)) {
        Held::of(session).file.set_value(None);
        session.refuse(calc_skin::Refusal::Invalid { reason: why });
    }
}

fn families(target: ProtectionTarget) -> (&'static Family, &'static Family, &'static Family) {
    match target {
        ProtectionTarget::Sheet(_) => (&PROTECT_SHEET, &CONFIRM_SHEET, &UNPROTECT_SHEET),
        ProtectionTarget::Structure => (&PROTECT_WORKBOOK, &CONFIRM_WORKBOOK, &UNPROTECT_WORKBOOK),
    }
}

/// The protection an open confirmation is about. The frame takes it before the dialog closes, which forgets it.
pub(crate) fn confirmed(session: Session) -> Option<Plan> {
    Held::of(session).take_plan()
}

/// What follows the OK of a protection dialog, which has closed. `confirmed` is what [`confirmed`] gave.
pub(crate) fn proceed(session: Session, target: Target, step: Step, confirmed: Option<Plan>) -> Result<(), String> {
    match (step, confirmed) {
        (Step::Protect(plan), _) if plan.password.0.is_empty() => protect(session, target.workbook, plan),
        (Step::Protect(plan), _) => {
            let (_, confirm, _) = families(plan.target);
            open_with_target(session, confirm, || Ok(target))?;
            Held::of(session).plan.set_value(Some(plan));
        }
        (Step::Confirm(again), Some(plan)) if again == plan.password => protect(session, target.workbook, plan),
        (Step::Confirm(_), Some(plan)) => {
            let (dialog, ..) = families(plan.target);
            Held::of(session).plan.set_value(Some(plan));
            open_with_target(session, dialog, || Ok(target))?;
        }
        (Step::Confirm(_), None) => return Err("Protect it again.".into()),
        (Step::Open(password), _) => {
            let file = Held::of(session).file.try_update_value(Option::take).flatten();
            let (name, bytes) = file.ok_or("Choose the file again.")?;
            session.open_with_password(name, bytes, Some(password.take()));
        }
        (Step::LookInside(Password(password)), _) => crate::arrange::mini_app::give_password(session, target.workbook, password),
        (Step::Unprotect(of, Password(password)), _) => unprotect(session, target.workbook, of, Some(password)),
    }
    Ok(())
}

fn protect(session: Session, workbook: WorkbookId, plan: Plan) {
    let Plan { target, allowed, password: Password(password) } = plan;
    Held::of(session).remember(workbook, target, allowed);
    let password = (!password.is_empty()).then_some(password);
    session.operate_with_secret(password, move |credential| Operation::Protect { workbook, target, allowed, credential });
}

fn unprotect(session: Session, workbook: WorkbookId, target: ProtectionTarget, password: Option<String>) {
    if let ProtectionTarget::Sheet(sheet) = target
        && let Some(protection) = untrack(|| session.summary()).and_then(|book| entry(&book, sheet)?.protection)
    {
        Held::of(session).remember(workbook, target, protection.allowed);
    }
    session.operate_with_secret(password, move |credential| Operation::Unprotect { workbook, target, credential });
}

fn entry(book: &WorkbookSummary, sheet: Sheet) -> Option<&SheetSummary> {
    book.sheets.iter().find(|entry| entry.sheet == sheet)
}

/// Whether the active sheet is protected.
pub fn sheet_protected(session: Session) -> bool {
    sheet_allowance(session).is_some()
}

/// What the active sheet's protection allows; `None` while it is not protected.
pub fn sheet_allowance(session: Session) -> Option<SheetAllowance> {
    let sheet = session.active_sheet()?;
    Some(entry(&session.summary()?, sheet)?.protection?.allowed)
}

/// Whether the active sheet's protection keeps cells from being selected, so that the host decides where a key leads.
pub fn selecting_limited(session: Session) -> bool {
    untrack(|| {
        let allowed = sheet_allowance(session)?;
        Some(!allowed.select_locked || !allowed.select_unlocked)
    }).unwrap_or(false)
}

/// Whether the workbook's structure is protected.
pub fn structure_protected(session: Session) -> bool {
    session.summary().is_some_and(|book| book.structure.is_some())
}

/// What the Protect Sheet command is called now.
pub fn sheet_caption(session: Session) -> &'static str {
    if sheet_protected(session) { "Unprotect Sheet..." } else { "Protect Sheet..." }
}

/// Why protection keeps `command` from running now, in words for the person. Menus and buttons show it.
pub fn limit(session: Session, command: &str) -> Option<&'static str> {
    use super::sheet_tabs::{DELETE, HIDE, MOVE_COPY, TAB_COLOR, UNHIDE};
    Some(match command {
        DELETE | HIDE | MOVE_COPY | TAB_COLOR | UNHIDE | "sheet.rename" | "grid.insert-worksheet" | "grid.new-worksheet"
            if structure_protected(session) => STRUCTURE_LOCKED,
        super::edit_ranges::OPEN if sheet_protected(session) => "Unprotect the sheet first.",
        SHEET if session.selection().is_some_and(|selection| selection.grouped.len() > 1) => {
            "Ungroup the sheets first."
        }
        SHEET if session.summary().zip(session.active_sheet())
            .is_some_and(|(book, sheet)| entry(&book, sheet).is_some_and(|entry| !entry.worksheet)) =>
        {
            "Protecting a chart sheet is not available yet (dc-x8cb5)."
        }
        _ => return None,
    })
}

fn run(session: Session, of: fn(Sheet) -> ProtectionTarget) -> Result<(), String> {
    let target = Target::sheet(session)?;
    let of = of(target.sheet);
    let book = session.summary().ok_or("The workbook is unavailable.")?;
    let guarded = match of {
        ProtectionTarget::Sheet(sheet) => entry(&book, sheet).and_then(|entry| entry.protection).map(|held| held.password),
        ProtectionTarget::Structure => book.structure.map(|held| held.password),
    };
    let (dialog, _, password) = families(of);
    match guarded {
        None => open_with_target(session, dialog, || Ok(target)),
        Some(true) => open_with_target(session, password, || Ok(target)),
        Some(false) => {
            unprotect(session, target.workbook, of, None);
            Ok(())
        }
    }
}

/// Protects the workbook's structure, or unprotects it, from a view without the worksheet.
pub(crate) fn protect_workbook(session: Session) -> Result<(), String> {
    run(session, |_| ProtectionTarget::Structure)
}

pub fn commands(view: &crate::view::Scope, session: Session) -> Vec<ViewCommand> {
    use dna_skin_runtime::commands::StateBinding;
    vec![
        ViewCommand::new(view, SHEET, "Protect Sheet", &[], move |_| run(session, ProtectionTarget::Sheet))
            .when("mode:ready && writable")
            .state(StateBinding::SheetProtected),
        ViewCommand::new(view, WORKBOOK, "Protect Workbook", &[], move |_| run(session, |_| ProtectionTarget::Structure))
            .when("mode:ready && writable")
            .state(StateBinding::StructureProtected),
    ]
}
