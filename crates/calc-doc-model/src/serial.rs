//! Which record of a list this is, for whoever keeps hold of one (a macro's `FormatCondition`, `Scenario`, `Comment`).
use std::sync::atomic::{AtomicU32, Ordering};

/// A number that a rule, scenario or note keeps while it is changed, renamed or moved in its list, also through Undo. It is no
/// part of the content: two records with the same content are equal, and no file holds it.
#[derive(Clone, Copy, Debug)]
pub struct Serial(u32);

impl Serial {
    /// One that no record has had before in this process.
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
    pub fn get(self) -> u32 {
        self.0
    }
}
impl Default for Serial {
    fn default() -> Self {
        Self::new()
    }
}
impl PartialEq for Serial {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Serial {}
impl std::hash::Hash for Serial {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}
