//! A composed view as the `views` check accepts it: imports from the kit, constants, one install function.

use dna_kit::{Composition, Contribution, Registry, StripContents as Strip, ViewLayout};

pub const ID: &str = "ledger";
const CONTRIBUTIONS: &[Contribution] = &[Contribution { command: dna_kit::files::PAGE, label: "File" }];

pub const COMPOSITION: Composition = Composition {
    id: ID,
    title: "Ledger",
    profile: "excel-365-win-en-us",
    layout: ViewLayout { stage: &["grid"], strip: Strip::Excel, contributions: CONTRIBUTIONS, ribbon_groups: &[] },
    key_tips: None,
    panel: Some("selection-pane"),
};

pub fn install(registry: &mut Registry) {
    registry.compose(COMPOSITION);
}

#[cfg(test)]
mod tests {
    // Test code is outside the check.
    fn helper() -> String {
        format!("{}", std::env::consts::OS)
    }
}
