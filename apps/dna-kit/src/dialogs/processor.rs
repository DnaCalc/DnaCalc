//! "Calculate as": whose processor's last digits the workbooks have, and which version of Excel's answers. DNA
//! Calc's own, not Excel's.
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, processor};
use calc_skin::{Processor, ProcessorFacts};

pub const OPEN: &str = "classic.processor";
const AS: FieldId = "processor.as";
const WHY: FieldId = "processor.why";
const VERSION: FieldId = "processor.excel-version";
const WHY_VERSION: FieldId = "processor.why-version";

/// What the choice is about. Intel is the default only on a Mac with an Apple processor.
fn why(facts: &ProcessorFacts) -> String {
    let mut text = "Excel's results on Intel and AMD computers can differ in the last digit, in functions such as LN and \
                    TAN."
        .to_owned();
    if facts.default == Some(Processor::Intel) && !facts.this_available {
        text.push_str(
            " This Mac's processor is neither, so DNA Calc emulates Excel for Windows on one of them. Excel for Mac \
             calculates in its own way, and its last digits can differ from both.",
        );
    }
    text
}

pub static FAMILY: Family = Family {
    id: "processor",
    command: OPEN,
    label: "Processor and Excel Version",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "processor",
        title: "Processor and Excel Version",
        accept: "OK",
        tabs: vec![Tab {
            id: "processor",
            label: "Processor",
            fields: vec![
                Field::new(AS, "&Calculate as:", Kind::DropDown(Vec::new())),
                Field::new(WHY, "", Kind::Note),
                Field::new(VERSION, "&Excel version:", Kind::DropDown(Vec::new())),
                Field::new(
                    WHY_VERSION,
                    "A few functions give another result in a newer version of Excel. In Excel, File > Account shows \
                     which version it is. Both choices are for all your workbooks, and no file keeps them.",
                    Kind::Note,
                ),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some(summary) = session.summary() else { return Live::Loading };
        let Some(facts) = summary.processor else {
            return Live::Refused(calc_skin::Refusal::Excel { reason: "The processor cannot be chosen here.".into() });
        };
        let offered = [
            (Processor::This, "This computer's processor"),
            (Processor::Amd, "AMD"),
            (Processor::Intel, "Intel"),
        ];
        let choices = offered
            .into_iter()
            .filter(|(processor, _)| *processor != Processor::This || facts.this_available)
            .map(|(processor, label)| {
                let default = if facts.default == Some(processor) { " (default)" } else { "" };
                Choice::new(processor::name(processor), format!("{label}{default}"))
            });
        state.set_choices(AS, choices.collect());
        state.set_choice(AS, processor::name(facts.in_use));
        state.set_text(WHY, why(&facts));
        if let Some(excel) = summary.excel_version {
            let label = |at, version| if at == 0 { format!("{version} (newest)") } else { format!("{version}") };
            let versions = excel.known.iter().enumerate();
            state.set_choices(VERSION, versions.map(|(at, version)| Choice::new(version.to_string(), label(at, version))).collect());
            state.set_choice(VERSION, excel.in_use.to_string());
        }
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state: &State, _| {
        let processor = match state.changed(AS) {
            true => Some(state.choice(AS).and_then(processor::named).ok_or("Choose a processor.")?),
            false => None,
        };
        let excel = match state.changed(VERSION) {
            true => Some(state.choice(VERSION).and_then(|name| name.parse().ok()).ok_or("Choose a version.")?),
            false => None,
        };
        Ok(Commit::CalculateAs { processor, excel })
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_mac_is_told_that_its_processor_is_emulated() {
        let facts = |this_available, default| ProcessorFacts { in_use: default, this_available, default: Some(default) };
        assert!(why(&facts(false, Processor::Intel)).contains("Excel for Mac"));
        assert!(!why(&facts(false, Processor::Amd)).contains("Mac"));
        assert!(!why(&facts(true, Processor::This)).contains("Mac"));
    }
}
