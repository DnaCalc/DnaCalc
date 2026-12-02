//! The caller context of a scoped object-model facade (HOST_LAYERS 5.4, dc-s5etu): who calls, what the call
//! may reach, and which cell it is calculating for.
//!
//! The grant (owner delegated, coordinator decision 2026-12-02): the level the scope was given (Off, Guarded or
//! Unguarded, CODE_EXECUTION_POLICY) checked against the file's origin. A file marked as downloaded from the
//! internet starts Guarded: an Unguarded level does not lift it until a person approves that file. Off stays Off.
//! Protected View is not modelled. `strict_file_provenance` is the refusal of cached cells (file projects).
use calc_object_model::policy::MacroSecurity;
use calc_value::CellKey;

use super::Actor;

/// Where a workbook file came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileOrigin {
    /// Made here, or opened from a place the person trusts.
    #[default]
    Local,
    /// Marked as downloaded from the internet (the Mark of the Web), or from the network.
    Internet,
}

/// What one caller may reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    /// The level the project or add-in was given.
    pub level: MacroSecurity,
    /// Where the file the code lives in came from.
    pub origin: FileOrigin,
    /// A person reviewed and approved this file, which lifts the cap on a downloaded file.
    pub approved: bool,
    /// Reading a cached or uncertified cell refuses explicitly (file projects, dc-snz.15).
    pub strict_file_provenance: bool,
}

impl Grant {
    /// A grant at `level` for a file that came from `origin`, not approved, lenient about provenance.
    pub fn new(level: MacroSecurity, origin: FileOrigin) -> Self {
        Self { level, origin, approved: false, strict_file_provenance: false }
    }
    /// The level the facade enforces: a downloaded file that nobody approved runs at most Guarded.
    pub fn effective(&self) -> MacroSecurity {
        match (self.level, self.origin, self.approved) {
            (MacroSecurity::Unguarded, FileOrigin::Internet, false) => MacroSecurity::Guarded,
            (level, _, _) => level,
        }
    }
}

impl Default for Grant {
    /// The trusted in-process caller of today: Unguarded, local, lenient.
    fn default() -> Self {
        Self::new(MacroSecurity::Unguarded, FileOrigin::Local)
    }
}

/// The calling context a scoped facade carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallerContext {
    /// Who issues the scope's commands.
    pub actor: Actor,
    /// What the scope may reach.
    pub grant: Grant,
    /// The cell the call is calculating for, when a cell's formula made it (`Application.Caller`, `ThisCell`).
    pub invocation: Option<CellKey>,
}

impl CallerContext {
    /// A caller `actor` with `grant` and no calling cell.
    pub fn new(actor: Actor, grant: Grant) -> Self {
        Self { actor, grant, invocation: None }
    }
    /// The same caller invoked from the formula in `cell`.
    pub fn invoked_from(mut self, cell: CellKey) -> Self {
        self.invocation = Some(cell);
        self
    }
}

impl Default for CallerContext {
    fn default() -> Self {
        Self::new(Actor::Face, Grant::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_downloaded_file_is_capped_at_guarded_until_approved() {
        let mut grant = Grant::new(MacroSecurity::Unguarded, FileOrigin::Internet);
        assert_eq!(grant.effective(), MacroSecurity::Guarded);
        grant.approved = true;
        assert_eq!(grant.effective(), MacroSecurity::Unguarded);
        assert_eq!(Grant::new(MacroSecurity::Off, FileOrigin::Internet).effective(), MacroSecurity::Off);
        assert_eq!(Grant::new(MacroSecurity::Guarded, FileOrigin::Local).effective(), MacroSecurity::Guarded);
    }
}
