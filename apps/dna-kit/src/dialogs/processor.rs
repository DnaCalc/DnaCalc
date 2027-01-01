//! "Calculate as": whose processor's last digits the workbooks have, and which version of Excel's answers. DNA
//! Calc's own, not Excel's.
use crate::dialog::{Choice, Field, FieldId, Kind, State, Tab};
use crate::{Session, processor};
use calc_skin::{Processor, ProcessorFacts};

/// Opens the dialog on this tab.
pub const OPEN: &str = "classic.processor";
pub(super) const TAB: &str = "calculation";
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

/// The tab of the Compatibility dialog.
pub(super) fn tab() -> Tab {
    Tab {
        id: TAB,
        label: "Calculation",
        fields: vec![
            Field::new(AS, "&Calculate as:", Kind::DropDown(Vec::new())),
            Field::new(WHY, "", Kind::Note),
            Field::new(VERSION, "&Excel version:", Kind::DropDown(Vec::new())),
            Field::new(
                WHY_VERSION,
                "A few functions give another result in a newer version of Excel. In Excel, File > Account shows which \
                 version it is. Both choices are for all your workbooks, and no file keeps them.",
                Kind::Note,
            ),
        ],
    }
}

/// Fills the tab. Gives whether the workbook has answered.
pub(super) fn poll(session: Session, state: &mut State) -> bool {
    let Some(summary) = session.summary() else { return false };
    let Some(facts) = summary.processor else {
        state.set_text(WHY, "The processor cannot be chosen here.".to_owned());
        return true;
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
    true
}

/// Whether the field has anything to choose.
pub(super) fn enabled(state: &State, field: FieldId) -> bool {
    !matches!(field, AS | VERSION) || state.choice(field).is_some()
}

/// What was chosen anew: the processor and the version of Excel.
pub(super) fn chosen(state: &State) -> Result<(Option<Processor>, Option<u32>), String> {
    let processor = match state.changed(AS) {
        true => Some(state.choice(AS).and_then(processor::named).ok_or("Choose a processor.")?),
        false => None,
    };
    let excel = match state.changed(VERSION) {
        true => Some(state.choice(VERSION).and_then(|name| name.parse().ok()).ok_or("Choose a version.")?),
        false => None,
    };
    Ok((processor, excel))
}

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
