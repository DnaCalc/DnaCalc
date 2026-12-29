//! Protecting sheets and the workbook's structure for a page (UI_PLAN U0.11). The rules and the hashes are
//! calc-host's, shared with the object model; here are the page's facts, its operations and the password it sends.

use crate::{Connection, State, invalid};
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{HostState, ProtectSheet, ProtectionRefusal, RangePassword};
use calc_skin::{
    EditRange, EditRangeChange, LimitedKey, Origin, PASSWORD_LIMIT, ProtectionTarget, Refusal, SecretHandle, SheetAllowance, SheetProtection, SourceRef, StructureProtection,
};

/// A password on its way to the operation that names it. It is never printed.
pub(crate) struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

impl Connection {
    /// Hold a password for the next operation of this connection, in place of any other.
    pub(crate) fn hold_secret(&self, bytes: Vec<u8>) -> Result<SecretHandle, Refusal> {
        let password = String::from_utf8(bytes).map_err(|_| invalid("A password is text"))?;
        if password.encode_utf16().count() > PASSWORD_LIMIT {
            return Err(invalid("A password has at most 255 characters"));
        }
        let mut local = self.local.borrow_mut();
        local.last_secret += 1;
        let handle = SecretHandle(local.last_secret);
        local.secret = Some((handle, Secret(password)));
        Ok(handle)
    }

    /// The password `credential` names. It is gone from the connection after this, whatever the operation does.
    pub(crate) fn take_secret(&self, credential: Option<SecretHandle>) -> Result<Option<Secret>, Refusal> {
        let Some(wanted) = credential else {
            return Ok(None);
        };
        match self.local.borrow_mut().secret.take() {
            Some((handle, secret)) if handle == wanted => Ok(Some(secret)),
            _ => Err(invalid("The password was used already. Enter it again.")),
        }
    }
}

impl Connection {
    /// The held password, whoever it was for: a file that opens has no operation to name it.
    pub(crate) fn take_open_password(&self) -> Option<String> {
        self.local.borrow_mut().secret.take().map(|(_, Secret(password))| password)
    }
}

impl Connection {
    /// Refuses a person cells that the protection of their sheet does not let them select.
    pub(crate) fn may_select(&self, state: &State, target: &SourceRef) -> Result<(), Refusal> {
        if !matches!(self.origin, Origin::User { .. }) || target.object_names().is_some() {
            return Ok(());
        }
        let areas = crate::query::source_areas(state, target)?;
        let refused = areas.first().is_some_and(|first| state.session().host().selecting_refused(first.sheet(), &areas));
        if refused { Err(Refusal::Protected(target.clone())) } else { Ok(()) }
    }
}

/// Where a key leads from the active cell of a protected sheet that limits selecting (Excel 16.0.20625,
/// docs/research/protection-2026-12-22). `None`: it does nothing.
pub(crate) fn key_destination(state: &State, key: LimitedKey) -> Result<Option<CellKey>, Refusal> {
    use LimitedKey as K;
    let active = state.selection.active.ok_or_else(|| invalid("No worksheet cell is selected"))?;
    let held = state.session();
    let host = held.host();
    let nothing = host.sheet_limits(active.sheet()).is_some_and(|limits| limits.no_select[1]);
    let forward = matches!(key, K::Right | K::Down | K::Tab | K::Enter);
    if nothing {
        match key {
            K::Left | K::Right | K::Up | K::Down => return Ok(None),
            // Enter goes one row down, also to a locked cell.
            K::Enter | K::BackEnter => {
                let row = if forward { active.row() + 1 } else { active.row() - 1 };
                return Ok(CellKey::new(active.sheet(), row, active.column()).ok());
            }
            K::Tab | K::BackTab => {}
        }
    }
    let by_column = matches!(key, K::Up | K::Down | K::Enter | K::BackEnter);
    let around = matches!(key, K::Tab | K::BackTab | K::Enter | K::BackEnter);
    let next = host.next_unlocked(active, by_column, forward);
    Ok(next.or_else(|| around.then(|| host.first_unlocked(active.sheet(), by_column, forward)).flatten()))
}

fn refusal(refused: ProtectionRefusal) -> Refusal {
    match refused {
        ProtectionRefusal::PasswordNeeded => Refusal::PasswordNeeded,
        ProtectionRefusal::WrongPassword => Refusal::WrongPassword,
        ProtectionRefusal::Unknown(what) => Refusal::NotModelled { owner: "dc-x8cb5".into(), what },
        ProtectionRefusal::NoSheet => invalid("The worksheet is unavailable"),
    }
}

/// The dialog's list as `Worksheet.Protect` takes it: objects and scenarios are protected unless editing is allowed.
fn to_host(allowed: SheetAllowance, password: Option<String>) -> ProtectSheet {
    ProtectSheet {
        password,
        contents: true,
        objects: !allowed.objects,
        scenarios: !allowed.scenarios,
        user_interface_only: false,
        allow: [
            allowed.format_cells,
            allowed.format_columns,
            allowed.format_rows,
            allowed.insert_columns,
            allowed.insert_rows,
            allowed.insert_hyperlinks,
            allowed.delete_columns,
            allowed.delete_rows,
            allowed.sort,
            allowed.filter,
            allowed.pivot,
        ],
        no_select: [!allowed.select_locked, !allowed.select_unlocked],
    }
}

fn to_page(held: ProtectSheet) -> SheetAllowance {
    let [
        format_cells,
        format_columns,
        format_rows,
        insert_columns,
        insert_rows,
        insert_hyperlinks,
        delete_columns,
        delete_rows,
        sort,
        filter,
        pivot,
    ] = held.allow;
    SheetAllowance {
        select_locked: !held.no_select[0],
        select_unlocked: !held.no_select[1],
        format_cells,
        format_columns,
        format_rows,
        insert_columns,
        insert_rows,
        insert_hyperlinks,
        delete_columns,
        delete_rows,
        sort,
        filter,
        pivot,
        objects: !held.objects,
        scenarios: !held.scenarios,
    }
}

/// How the contents of `sheet` are protected now.
pub(crate) fn sheet(host: &HostState, sheet: SheetId) -> Option<SheetProtection> {
    let held = host.sheet_limits(sheet)?;
    Some(SheetProtection { password: host.sheet_password(sheet), allowed: to_page(held) })
}

/// The ranges of `sheet` that may be changed while it is protected.
pub(crate) fn edit_ranges(host: &HostState, sheet: SheetId) -> Vec<EditRange> {
    host.edit_ranges(sheet).into_iter().map(|range| EditRange {
        areas: range.areas.iter().map(|area| calc_skin::grid::Area::of(*area)).collect(),
        password: !range.password.is_empty(),
        open: host.range_is_open(sheet, &range),
        name: range.name,
    }).collect()
}

/// Adds, changes or removes a range that may be changed while its sheet is protected.
pub(crate) fn change_edit_range(
    state: &mut State,
    at: calc_skin::grid::Sheet,
    range: Option<String>,
    to: Option<EditRangeChange>,
    secret: Option<Secret>,
) -> Result<(), Refusal> {
    let id = crate::query::checked_sheet(state.session().host(), at)?;
    let to = match to {
        Some(to) => Some(calc_host::EditRangeTo {
            areas: to.areas.iter().map(|area| crate::grid_area(*area)).collect::<Result<_, _>>()?,
            password: if to.keep_password { RangePassword::Kept } else { RangePassword::Set(secret.map(|secret| secret.0)) },
            name: to.name,
        }),
        None => None,
    };
    state.session_mut().change_edit_range(id, range.as_deref(), to).map_err(invalid)
}

/// Gives the password of a range.
pub(crate) fn unlock_range(state: &mut State, at: calc_skin::grid::Sheet, range: &str, secret: &Secret) -> Result<(), Refusal> {
    let id = crate::query::checked_sheet(state.session().host(), at)?;
    state.session_mut().unlock_range(id, range, &secret.0).map_err(refusal)
}

/// How the workbook's structure is protected now.
pub(crate) fn structure(host: &HostState) -> Option<StructureProtection> {
    let held = host.book_protection().filter(|held| held.structure)?;
    Some(StructureProtection { password: !held.password.is_empty() })
}

/// Protects, and says which cell the selection has to move to.
pub(crate) fn protect(
    state: &mut State,
    target: ProtectionTarget,
    allowed: SheetAllowance,
    secret: Option<Secret>,
) -> Result<Option<CellKey>, Refusal> {
    let password = secret.map(|secret| secret.0);
    match target {
        ProtectionTarget::Sheet(at) => {
            let id = crate::query::checked_sheet(state.session().host(), at)?;
            if sheet(state.session().host(), id).is_some() {
                return Err(invalid("The sheet is protected already"));
            }
            state.session_mut().protect_sheet(id, &to_host(allowed, password)).map_err(refusal)?;
            // The selection leaves a locked cell for the first unlocked one, when only those can be selected.
            let active = state.selection.active.filter(|at| at.sheet() == id);
            let first = active.filter(|_| allowed.select_unlocked).and_then(|at| {
                let held = state.session();
                let host = held.host();
                host.selecting_refused(id, &[GridArea::cell(at)]).then(|| host.first_unlocked(id, false, true)).flatten()
            });
            Ok(first)
        }
        ProtectionTarget::Structure => {
            if structure(state.session().host()).is_some() {
                return Err(invalid("The workbook is protected already"));
            }
            state.session_mut().protect_workbook(password.as_deref(), Some(true)).map_err(refusal)?;
            Ok(None)
        }
    }
}

pub(crate) fn unprotect(state: &mut State, target: ProtectionTarget, secret: Option<Secret>) -> Result<(), Refusal> {
    let password = secret.as_ref().map(|secret| secret.0.as_str());
    match target {
        ProtectionTarget::Sheet(at) => {
            let id = crate::query::checked_sheet(state.session().host(), at)?;
            state.session_mut().unprotect_sheet(id, password).map_err(refusal)
        }
        ProtectionTarget::Structure => state.session_mut().unprotect_workbook(password).map_err(refusal),
    }
}

/// Whether the password is the one of the workbook's protected structure.
pub(crate) fn check_structure(state: &State, secret: Option<&Secret>) -> Result<(), Refusal> {
    state.session().host().check_workbook_password(secret.map(|secret| secret.0.as_str())).map_err(refusal)
}
