//! "Calculate as": whose processor's last digits the workbooks have, and which version of Excel's answers. DNA
//! Calc's own, not Excel's.
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, processor};
use calc_skin::Processor;

pub const OPEN: &str = "classic.processor";
const AS: FieldId = "processor.as";
const WHY: FieldId = "processor.why";
const VERSION: FieldId = "processor.excel-version";
const WHY_VERSION: FieldId = "processor.why-version";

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
                Field::new(
                    WHY,
                    "Excel's results on Intel and AMD computers can differ in the last digit, in functions such as LN \
                     and TAN.",
                    Kind::Note,
                ),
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
            .map(|(processor, label)| Choice::new(processor::name(processor), label));
        state.set_choices(AS, choices.collect());
        state.set_choice(AS, processor::name(facts.in_use));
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
