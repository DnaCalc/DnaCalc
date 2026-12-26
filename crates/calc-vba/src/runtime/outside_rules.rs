//! Every rule by which DNA Calc itself refuses a request about an outside object (dc-w80or;
//! docs/architecture/OBJECT_MODEL.md 8a). CalcVBA answers everything else on that route, and the
//! COM server answers for its own objects.
//!
//! `docs/generated/vba-outside-rules.md` is this list; the test below fails when they differ and
//! writes the file when `DNACALC_WRITE_GENERATED` is set.
use super::spreadsheet::fault;
use calcvba_hal::HalError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutsideRule {
    NoSuchClass,
    NoRunningObject,
    NoFileObject,
    NoNativeObject,
    NoOutsideEvents,
    NoTypeLibrary,
    NotOurObject,
    NoNativeDispatch,
    NotATypedReceiver,
}

/// What a rule says. `text` is the diagnostic text of the record; VBA shows `number`'s own text.
pub(crate) struct Rule {
    pub(crate) id: &'static str,
    pub(crate) number: i32,
    pub(crate) text: &'static str,
    pub(crate) refuses: &'static str,
    pub(crate) why: &'static str,
    pub(crate) excel: &'static str,
    pub(crate) owner: &'static str,
}

impl OutsideRule {
    pub(crate) const ALL: [Self; 9] = [
        Self::NoSuchClass,
        Self::NoRunningObject,
        Self::NoFileObject,
        Self::NoNativeObject,
        Self::NoOutsideEvents,
        Self::NoTypeLibrary,
        Self::NotOurObject,
        Self::NoNativeDispatch,
        Self::NotATypedReceiver,
    ];

    pub(crate) fn rule(self) -> Rule {
        let platform = "Platform: Linux, macOS and the browser have no system COM";
        match self {
            Self::NoSuchClass => Rule {
                id: "no-such-class",
                number: 429,
                text: "this platform has no such class",
                refuses: "`New` or `CreateObject` of a class that is neither DNA Calc's nor a portable class",
                why: platform,
                excel: "The same error for a class that is not registered",
                owner: "dc-loed5",
            },
            Self::NoRunningObject => Rule {
                id: "no-running-object",
                number: 429,
                text: "GetObject finds no running object on this platform",
                refuses: "`GetObject(, class)`",
                why: platform,
                excel: "The same error when no instance runs",
                owner: "dc-dhaui",
            },
            Self::NoFileObject => Rule {
                id: "no-file-object",
                number: 432,
                text: "GetObject cannot open a file as an object on this platform",
                refuses: "`GetObject(path)`",
                why: platform,
                excel: "The same error for a file no class opens",
                owner: "dc-dhaui",
            },
            Self::NoNativeObject => Rule {
                id: "no-native-object",
                number: 429,
                text: "this platform has no native COM objects",
                refuses: "Taking over an `IDispatch` pointer, such as one a `Declare` returned",
                why: platform,
                excel: "Takes it",
                owner: "dc-jhrky",
            },
            Self::NoOutsideEvents => Rule {
                id: "no-outside-events",
                number: 438,
                text: "events are unavailable",
                refuses: "Reading or ending an event subscription on an outside object",
                why: platform,
                excel: "Delivers the event",
                owner: "dc-o1mu7",
            },
            Self::NoTypeLibrary => Rule {
                id: "no-type-library",
                number: 438,
                text: "external type libraries are unavailable",
                refuses: "Reading a registered type library while the program runs",
                why: platform,
                excel: "Reads it",
                owner: "dc-gzua2",
            },
            Self::NotOurObject => Rule {
                id: "not-our-object",
                number: 438,
                text: "foreign or expired spreadsheet object",
                refuses: "A call on an object that is not DNA Calc's where no system COM could own it, or on one of ours \
                          whose workbook has closed",
                why: "Safety: DNA Calc answers only for its own live objects",
                excel: "Does not meet the first; raises an Automation error for the second",
                owner: "dc-jhrky",
            },
            Self::NoNativeDispatch => Rule {
                id: "no-native-dispatch",
                number: 438,
                text: "a DNA object has no native IDispatch",
                refuses: "Passing one of DNA Calc's objects to a native function as an `IDispatch` pointer",
                why: "Not built yet for native functions. Outside COM objects do get our objects, and can call their members",
                excel: "Passes it",
                owner: "dc-jhrky",
            },
            Self::NotATypedReceiver => Rule {
                id: "not-a-typed-receiver",
                number: 429,
                text: "only an admitted DNA object can enter a typed activation",
                refuses: "An outside object as the receiver of a call on the typed worksheet-function route",
                why: "Internal: a project that uses outside objects runs on the general route",
                excel: "Has one route",
                owner: "dc-jhrky",
            },
        }
    }

    pub(crate) fn refuse(self) -> HalError {
        let rule = self.rule();
        fault(rule.number, rule.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> String {
        let mut text = String::from(
            "# Rules by which DNA Calc refuses an outside object\n\n\
             Generated from `crates/calc-vba/src/runtime/outside_rules.rs`; do not edit. Run\n\
             `DNACALC_WRITE_GENERATED=1 cargo test -p calc-vba outside_rules` to write it.\n\n\
             The contract is [OBJECT_MODEL.md](../architecture/OBJECT_MODEL.md) 8a. The Guarded level's denials are\n\
             the policy's, listed there. Everything else on this route is answered by CalcVBA or the COM server.\n\n\
             | Rule | Error | Refuses | Why | Excel | Bead |\n|---|---|---|---|---|---|\n",
        );
        for rule in OutsideRule::ALL.map(OutsideRule::rule) {
            text += &format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                rule.id, rule.number, rule.refuses, rule.why, rule.excel, rule.owner
            );
        }
        text
    }

    /// Native-only: reads, and on request writes, the generated document.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_generated_list_of_outside_rules_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/generated/vba-outside-rules.md");
        if std::env::var_os("DNACALC_WRITE_GENERATED").is_some() {
            std::fs::write(path, table()).unwrap();
        }
        let written = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        assert_eq!(written, table(), "run with DNACALC_WRITE_GENERATED=1");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_outside_rule_has_its_own_id_a_reason_and_a_bead() {
        let rules = OutsideRule::ALL.map(OutsideRule::rule);
        let ids: std::collections::BTreeSet<_> = rules.iter().map(|rule| rule.id).collect();
        assert_eq!(ids.len(), rules.len());
        for rule in rules {
            assert!(!rule.why.is_empty() && !rule.excel.is_empty() && rule.owner.starts_with("dc-"), "{}", rule.id);
        }
    }
}
