//! "Macro security": what the macros of the open workbook may do, and what holds for every workbook and add-in the person
//! has not decided about. DNA Calc's own, not Excel's.
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{FileMacros, MacroReview, MacroSecurity, Operation, Refusal, WorkbookId};
use leptos::prelude::*;

pub const OPEN: &str = "macro.security";
const LEVEL: FieldId = "macro-security.level";
const OUTSIDE: FieldId = "macro-security.outside";
const WINDOWS: FieldId = "macro-security.windows";
const DEFAULT: FieldId = "macro-security.default";
const EVERY_TIME: FieldId = "macro-security.every-time";
const IN_PAGE: FieldId = "macro-security.in-page";
const WARNING: FieldId = "macro-security.warning";
const CODE: FieldId = "macro-security.code";
const CODE_WARNING: FieldId = "macro-security.code-warning";
const PINNED: FieldId = "macro-security.pinned";
/// What the dialog was told and has no control for: the file is one that the default never starts, an option of the
/// command line decides, and there is a choice of Windows compatibility.
const BLOCKED: FieldId = "macro-security.blocked";
const FIXED: FieldId = "macro-security.fixed";
/// The program is a web page, which never offers Unguarded.
const PAGE: FieldId = "macro-security.page";
const OFFERS_WINDOWS: FieldId = "macro-security.offers-windows";

const WORKBOOK: &str = "This workbook";
const OTHERS: &str = "Default for other workbooks and add-ins";
/// Excel's "Trust access to the VBA project object model".
const TOOLS: &str = "Macros that work on macros";
/// The choice of a workbook that has no level of its own.
const NONE: &str = "default";

pub static FAMILY: Family = Family {
    id: "macro-security",
    command: OPEN,
    label: "Macro security…",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "macro-security",
        title: "Macro security",
        accept: "OK",
        tabs: vec![Tab {
            id: "macro-security",
            label: "Macro security",
            fields: vec![
                Field::new(LEVEL, "", Kind::Options(Vec::new())).in_group(WORKBOOK),
                Field::new(
                    OUTSIDE,
                    "This file came from the internet or from a network folder. Choose Unguarded only if you know who made it \
                     and trust them.",
                    Kind::Note,
                )
                .in_group(WORKBOOK),
                Field::new(WINDOWS, "&Windows compatibility, for macros written for Windows", Kind::Check).in_group(WORKBOOK),
                Field::new(DEFAULT, "De&fault:", Kind::DropDown(Vec::new())).in_group(OTHERS),
                Field::new(
                    EVERY_TIME,
                    "It holds for each file until you choose a level for that file. DNA Calc remembers your choices.",
                    Kind::Note,
                )
                .in_group(OTHERS),
                Field::new(
                    IN_PAGE,
                    "This holds for add-ins, and for macros that you read and run one at a time. A workbook's own macros wait \
                     until you choose a level for that workbook. A web page remembers no choice after you leave it.",
                    Kind::Note,
                )
                .in_group(OTHERS),
                Field::new(WARNING, MacroSecurity::UNGUARDED_DEFAULT, Kind::Note).in_group("Warning: this trusts every file you open"),
                Field::new(CODE, "&Let Unguarded macros and add-ins read and change macro code", Kind::Check).in_group(TOOLS),
                Field::new(
                    CODE_WARNING,
                    "They can then write macros into any open workbook. Turn this on for tools that manage macros, and off again \
                     when you do not need them. In Excel it is called \"Trust access to the VBA project object model\".",
                    Kind::Note,
                )
                .in_group(TOOLS),
                Field::new(PINNED, "An option on the command line has set macro security for as long as DNA Calc runs.", Kind::Note),
            ],
        }],
    },
    begin: |session, _| {
        let answer = session.local::<Local>().0;
        answer.set(None);
        session.review_macro(None, move |result| {
            answer.try_set(Some(result));
        });
    },
    poll,
    end: |session| session.local::<Local>().0.set(None),
    enabled: |state, id| !(matches!(id, LEVEL | DEFAULT) && state.flag(FIXED) == Some(true)),
    shown,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

/// The program's answer about the default.
#[derive(Clone, Copy, Default)]
struct Local(RwSignal<Option<Result<MacroReview, Refusal>>>);

/// What OK changes. A part that stays as it is is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub workbook: WorkbookId,
    /// The workbook's own level, or `Some(None)` for the default.
    pub level: Option<Option<MacroSecurity>>,
    /// The person made a file from outside Unguarded, and read what the dialog said about that.
    pub unblock: bool,
    pub windows: Option<bool>,
    /// Whether macros may read and change macro code.
    pub code: Option<bool>,
    pub default: Option<MacroSecurity>,
    /// The new default allows less than the one before it.
    pub lowers: bool,
}

/// One line for a level in the list of the open workbook.
fn says(level: MacroSecurity) -> &'static str {
    match level {
        MacroSecurity::Off => "&Off. Its macros do not run.",
        MacroSecurity::Guarded => "&Guarded. Its macros can work on this workbook and reach nothing else.",
        MacroSecurity::Unguarded => "&Unguarded. Its macros can do anything you can do on this computer.",
    }
}

fn poll(session: Session, _: &Target, state: &mut State) -> Live<()> {
    let review = match session.local::<Local>().0.get() {
        Some(Ok(review)) => review,
        Some(Err(why)) => return Live::Refused(why),
        None => return Live::Loading,
    };
    let default = review.policy.default_level();
    let fixed = review.policy.pinned().is_some();
    state.set_flag(FIXED, fixed);
    if let Some(FileMacros { policy, levels, blocked, windows_compatibility, .. }) = session.summary().and_then(|book| book.file_macros) {
        if !levels.is_empty() {
            // A file from outside does not get the default, unless that is Off.
            let held = if blocked.is_some() { MacroSecurity::Off } else { default };
            let mut choices = vec![Choice::new(NONE, format!("Use the &default, now {}.", held.label()))];
            choices.extend(levels.iter().map(|&level| Choice::new(level.key(), says(level))));
            state.set_choices(LEVEL, choices);
            state.set_choice(LEVEL, policy.own().map_or(NONE, MacroSecurity::key));
        }
        state.set_flag(BLOCKED, blocked.is_some());
        if let Some(on) = windows_compatibility {
            state.set_flag(WINDOWS, on);
            state.set_flag(OFFERS_WINDOWS, true);
        }
    }
    state.set_flag(PAGE, !fixed && !review.available_modes.contains(&MacroSecurity::Unguarded));
    let offered = if fixed { vec![default] } else { review.available_modes };
    state.set_choices(DEFAULT, offered.into_iter().map(|level| Choice::new(level.key(), level.label())).collect());
    state.set_choice(DEFAULT, default.key());
    if let Some(allowed) = review.code_access {
        state.set_flag(CODE, allowed);
    }
    Live::Ready(())
}

fn shown(state: &State, id: FieldId) -> bool {
    let unguarded = |id| state.choice(id) == Some(MacroSecurity::Unguarded.key());
    match id {
        LEVEL => state.choice(LEVEL).is_some(),
        OUTSIDE => state.flag(BLOCKED) == Some(true) && unguarded(LEVEL),
        WINDOWS => state.flag(OFFERS_WINDOWS) == Some(true),
        CODE => state.flag(CODE).is_some(),
        CODE_WARNING => state.flag(CODE) == Some(true),
        WARNING => unguarded(DEFAULT) && state.flag(FIXED) != Some(true),
        EVERY_TIME => state.flag(PAGE) != Some(true),
        IN_PAGE => state.flag(PAGE) == Some(true),
        PINNED => state.flag(FIXED) == Some(true),
        _ => true,
    }
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let chosen = |id| state.changed(id).then(|| state.choice(id)).flatten();
    let level = chosen(LEVEL).map(MacroSecurity::parse);
    let default = chosen(DEFAULT).and_then(MacroSecurity::parse);
    let windows = state.changed(WINDOWS).then(|| state.flag(WINDOWS)).flatten();
    let code = state.changed(CODE).then(|| state.flag(CODE)).flatten();
    if level.is_none() && default.is_none() && windows.is_none() && code.is_none() {
        return Ok(Commit::Nothing);
    }
    Ok(Commit::MacroSecurity(Change {
        workbook: target.workbook,
        level,
        unblock: state.flag(BLOCKED) == Some(true) && level == Some(Some(MacroSecurity::Unguarded)),
        windows,
        code,
        lowers: default == Some(MacroSecurity::Off) || state.opened_choice(DEFAULT) == Some(MacroSecurity::Unguarded.key()),
        default,
    }))
}

/// Tells the program one change after another, and stops where it refuses one.
pub(crate) fn apply(session: Session, change: Change) {
    let Change { workbook, level, unblock, windows, code, default, lowers } = change;
    // Windows compatibility comes first, so that macros that start now find it. A default that allows less comes before
    // the workbook's level and one that allows more after it, so the workbook never runs at a level nobody chose.
    let own = level.map(|level| Operation::SetWorkbookMacros { workbook, level, unblock });
    let default = default.map(Operation::SetMacroSecurity);
    let (first, last) = if lowers { (default, own) } else { (own, default) };
    let windows = windows.map(|on| Operation::SetWindowsCompatibility { workbook, on });
    let code = code.map(Operation::SetMacroCodeAccess);
    run(session, [windows, code, first, last].into_iter().flatten().collect());
}

fn run(session: Session, mut steps: std::collections::VecDeque<Operation>) {
    let Some(step) = steps.pop_front() else { return };
    session.operate_then(step, None, move |result| match result {
        Ok(_) => run(session, steps),
        Err(why) => session.refuse(why),
    });
}
