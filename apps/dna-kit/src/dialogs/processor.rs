//! "Calculate as": whose processor's last digits the workbooks have. DNA Calc's own, not Excel's.
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, processor};
use calc_skin::Processor;

pub const OPEN: &str = "classic.processor";
const AS: FieldId = "processor.as";
const WHY: FieldId = "processor.why";

pub static FAMILY: Family = Family {
    id: "processor",
    command: OPEN,
    label: "Processor",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "processor",
        title: "Processor",
        accept: "OK",
        tabs: vec![Tab {
            id: "processor",
            label: "Processor",
            fields: vec![
                Field::new(AS, "&Calculate as:", Kind::DropDown(Vec::new())),
                Field::new(
                    WHY,
                    "Excel's results on Intel and AMD computers can differ in the last digit, in functions such as LN \
                     and TAN. The choice is for all your workbooks, and no file keeps it.",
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
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state: &State, _| {
        if !state.changed(AS) {
            return Ok(Commit::Nothing);
        }
        let chosen = state.choice(AS).and_then(processor::named).ok_or("Choose a processor.")?;
        Ok(Commit::Processor(chosen))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};
