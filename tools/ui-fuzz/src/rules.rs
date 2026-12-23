//! Runs steps through the host as a view does and checks the rules of docs/design/front-end/UI_RULES.md that need
//! no page: 2, 3, 5, 6, 7 and 9.

use crate::make::{Maker, Step};
use crate::state::{BUDGET, State, content, differs, queries, settle};
use calc_host::{FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::{Area, Sheet};
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost};
use serde_json::{Value, json};
use smart_fuzz::choices::Choices;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A broken rule.
#[derive(Clone, Debug)]
pub struct Broken {
    pub rule: &'static str,
    pub detail: String,
}

/// A second view, which reads nothing and only follows what it is sent.
struct Follower {
    port: Connection,
    watches: BTreeMap<String, WatchId>,
    held: BTreeMap<WatchId, Value>,
}

impl Follower {
    fn new(host: &SkinHost) -> Self {
        Self {
            port: connect(host, "notebook"),
            watches: BTreeMap::new(),
            held: BTreeMap::new(),
        }
    }

    /// Watches the sheets there are now, takes what has been sent and compares it with a fresh answer.
    fn check(&mut self, sheets: &[Sheet]) -> Option<String> {
        let queries = queries(sheets);
        for (name, query) in &queries {
            let name = format!("{name} {query:?}");
            if !self.watches.contains_key(&name)
                && let Ok(watch) = self.port.watch(query.clone(), BUDGET)
            {
                self.watches.insert(name, watch);
            }
        }
        while let Ok(Some(frame)) = self.port.next_frame() {
            for update in frame.updates {
                match update {
                    Update::Ready { watch, body, .. } => {
                        self.held.insert(watch, body);
                    }
                    Update::Refused { watch, .. } => {
                        self.held.remove(&watch);
                    }
                    _ => {}
                }
            }
        }
        queries.into_iter().find_map(|(name, query)| {
            let watch = self.watches.get(&format!("{name} {query:?}"))?;
            let held = content(&name, self.held.get(watch)?.clone());
            let fresh = content(&name, self.port.ask(query, BUDGET).ok()?.body);
            differs(&held, &fresh).map(|what| format!("{name}{what}"))
        })
    }
}

fn connect(host: &SkinHost, view: &str) -> Connection {
    host.connect(
        Origin::User {
            view: ViewId(view.into()),
        },
        WritePolicy::Commit,
    )
}

/// A step's changes as one edit; `None` as the base means whatever the workbook is now.
fn batch(id: usize, base: Revision, changes: &[Change]) -> Batch {
    Batch {
        id: id.to_string(),
        workbook: None,
        base: Some(base),
        expects: Vec::new(),
        selection_seq: None,
        label: None,
        changes: changes.to_vec(),
    }
}

/// One workbook under test.
pub struct Trial {
    host: SkinHost,
    port: Connection,
    follower: Follower,
    state: State,
    /// The revisions so far, the present one last.
    revisions: Vec<Revision>,
    sent: usize,
    pub accepted: usize,
}

impl Trial {
    pub fn new() -> Result<Self, Refusal> {
        let session = HostSession::open(
            Arc::new(MemorySource::new(blank_package())),
            &OpenPolicy::default(),
            HostOptions {
                locale: FormatProfile::for_culture("en-US"),
                ..HostOptions::default()
            },
        )
        .map_err(|why| Refusal::Excel {
            reason: format!("{why:?}"),
        })?;
        let host = SkinHost::new(session);
        let port = connect(&host, "classic");
        let follower = Follower::new(&host);
        settle(&host);
        let state = State::read(&port)?;
        Ok(Self {
            revisions: vec![state.model],
            host,
            port,
            follower,
            state,
            sent: 0,
            accepted: 0,
        })
    }

    pub fn sheets(&self) -> &[Sheet] {
        &self.state.sheets
    }

    fn read(&self) -> Result<State, Broken> {
        settle(&self.host);
        State::read(&self.port).map_err(|why| Broken {
            rule: "the workbook can be read",
            detail: format!("{why:?}"),
        })
    }

    fn run(&self, operation: Operation) -> Result<Stamp, Refusal> {
        let done = self.port.run(operation);
        settle(&self.host);
        done
    }

    /// Sends `step` and checks every rule after it. The answer says whether it was accepted.
    pub fn step(&mut self, step: &Step) -> Result<Result<(), Refusal>, Broken> {
        self.sent += 1;
        let before = self.state.clone();
        let edits = matches!(step, Step::Commit(_) | Step::CommitLate { .. });
        let answer = match step {
            Step::Commit(changes) => self
                .port
                .commit(batch(self.sent, before.model, changes))
                .map(|_| ()),
            Step::CommitLate { changes, behind } => {
                let base = self.revisions[self.revisions.len().saturating_sub(behind + 1)];
                self.port
                    .commit(batch(self.sent, base, changes))
                    .map(|_| ())
            }
            Step::Preview(changes) => {
                let depth = PreviewDepth::WithEffects { budget: BUDGET };
                self.port
                    .preview(&batch(self.sent, before.model, changes), depth)
                    .map(|_| ())
            }
            Step::Run(operation) => self.port.run(operation.clone()).map(|_| ()),
            Step::Select(at) => {
                let selection = Selection {
                    seq: self.sent as u64,
                    target: SourceRef::Cells {
                        sheet: Sheet(at.0, at.1),
                        areas: vec![Area(*at, *at)],
                    },
                    active: Some(*at),
                    grouped: Vec::new(),
                    item: None,
                };
                self.port.select(selection, self.sent as u64)
            }
            Step::Look(query) => self.port.ask((**query).clone(), BUDGET).map(|_| ()),
        };
        let after = self.read()?;
        self.state = after.clone();
        if self.revisions.last() != Some(&after.model) {
            self.revisions.push(after.model);
        }
        let same = |rule: &'static str| {
            let what = if after.depth == before.depth {
                before.difference(&after)
            } else {
                Some(format!(
                    "the history had {} entries and has {}",
                    before.depth, after.depth
                ))
            };
            what.map_or(Ok(()), |detail| Err(Broken { rule, detail }))
        };
        if let Err(refusal) = &answer {
            same("5 refused means nothing changed").map_err(|broken| Broken {
                detail: format!("{} (refused: {refusal:?})", broken.detail),
                ..broken
            })?;
        } else {
            self.accepted += usize::from(edits);
            match step {
                Step::Preview(_) | Step::Select(_) | Step::Look(_) => {
                    same("3 looking changes nothing")?
                }
                Step::Commit(changes) => {
                    self.entered(changes)?;
                    self.undone(&before, &after)?;
                }
                Step::CommitLate { .. } => self.undone(&before, &after)?,
                Step::Run(_) => {}
            }
        }
        if let Some(detail) = self.follower.check(&self.state.sheets) {
            return Err(Broken {
                rule: "6 two views agree",
                detail,
            });
        }
        let fresh = State::read(&connect(&self.host, "classic")).map_err(|why| Broken {
            rule: "9 coming back finds the same",
            detail: format!("{why:?}"),
        })?;
        if let Some(detail) = self.state.difference(&fresh) {
            return Err(Broken {
                rule: "9 coming back finds the same",
                detail,
            });
        }
        Ok(answer)
    }

    /// Rule 5, the second half: a plain number or text that was accepted is in its cell.
    fn entered(&self, changes: &[Change]) -> Result<(), Broken> {
        let [Change::Model(ModelChange::Enter { at, text, .. })] = changes else {
            return Ok(());
        };
        if !["1", "2", "x", "2.5"].contains(&text.as_str()) {
            return Ok(());
        }
        let broken = |detail: String| Broken {
            rule: "5 accepted means done",
            detail,
        };
        let query = WorkbookQuery::Cells {
            interest: Interest::Area(Area(*at, *at)),
        };
        let answer = self
            .port
            .ask(query, BUDGET)
            .map_err(|why| broken(format!("{why:?}")))?;
        let value = &answer.body["cells"][0]["shown"]["value"];
        // The cell's own format may show 1 as 100% or as a date, or keep it as text: what was typed counts.
        let number = text
            .parse::<f64>()
            .is_ok_and(|n| value["Number"]["bits"].as_u64() == Some(n.to_bits()));
        if number || value["Text"] == json!(text.encode_utf16().collect::<Vec<_>>()) {
            Ok(())
        } else {
            Err(broken(format!(
                "{text} was entered in {at:?}, which holds {value}"
            )))
        }
    }

    /// Rule 2: an accepted edit is one step, Undo brings back what was, and Redo what the edit made.
    fn undone(&mut self, before: &State, after: &State) -> Result<(), Broken> {
        let rule = "2 one edit, one undo step";
        if after.depth == before.depth {
            // Nothing to undo: then nothing may have changed. A full history drops its oldest entry.
            return match before.difference(after) {
                Some(detail) if after.depth < 90 => Err(Broken {
                    rule,
                    detail: format!("no history entry for {detail}"),
                }),
                _ => Ok(()),
            };
        }
        if after.depth != before.depth + 1 {
            return Err(Broken {
                rule,
                detail: format!("{} history entries became {}", before.depth, after.depth),
            });
        }
        match self.run(Operation::Undo) {
            Ok(_) => {}
            Err(Refusal::Irreversible { .. }) => return Ok(()),
            Err(why) => {
                return Err(Broken {
                    rule: "2 undo is accepted",
                    detail: format!("{why:?}"),
                });
            }
        }
        let undone = self.read()?;
        if let Some(detail) = before.difference_of_edit(&undone) {
            return Err(Broken {
                rule: "2 undo brings back what was",
                detail,
            });
        }
        self.run(Operation::Redo).map_err(|why| Broken {
            rule: "2 redo is accepted",
            detail: format!("{why:?}"),
        })?;
        let redone = self.read()?;
        if let Some(detail) = after.difference_of_edit(&redone) {
            return Err(Broken {
                rule: "2 redo brings back the edit",
                detail,
            });
        }
        self.revisions.extend([undone.model, redone.model]);
        self.state = redone;
        Ok(())
    }
}

/// What a run of steps came to.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub steps: Vec<Step>,
    pub refused: Vec<String>,
    pub accepted: usize,
    pub broken: Option<Broken>,
}

/// Makes steps from `choices` while running them, as what can be done next depends on the sheets there are.
pub fn make_and_run(choices: &mut Choices, longest: usize) -> Outcome {
    let mut outcome = Outcome::default();
    let Ok(mut trial) = Trial::new() else {
        return outcome;
    };
    while outcome.steps.len() < longest && choices.more(92) {
        let sheets = trial.sheets().to_vec();
        let step = Maker {
            choices,
            sheets: &sheets,
        }
        .step();
        if !take(&mut trial, step, &mut outcome) {
            break;
        }
    }
    outcome.accepted = trial.accepted;
    outcome
}

/// The steps of a kept case again.
pub fn run(steps: &[Step]) -> Outcome {
    let mut outcome = Outcome::default();
    if let Ok(mut trial) = Trial::new() {
        for step in steps {
            if !take(&mut trial, step.clone(), &mut outcome) {
                break;
            }
        }
        outcome.accepted = trial.accepted;
    }
    outcome
}

fn take(trial: &mut Trial, step: Step, outcome: &mut Outcome) -> bool {
    let done = trial.step(&step);
    outcome.steps.push(step);
    match done {
        Ok(Ok(())) => true,
        Ok(Err(refusal)) => {
            outcome.refused.push(format!("{refusal:?}"));
            true
        }
        Err(broken) => {
            outcome.broken = Some(broken);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(text: serde_json::Value) -> Vec<Step> {
        serde_json::from_value(text).expect("steps")
    }

    #[test]
    fn an_ordinary_session_keeps_the_rules() {
        let outcome = run(&steps(json!([
            {"Commit": [{"Model": {"Enter": {"at": [0, 0, 1, 1], "text": "2"}}}]},
            {"Commit": [{"Model": {"Enter": {"at": [0, 0, 1, 2], "text": "=A1*3"}}}]},
            {"Select": [0, 0, 1, 2]},
            {"Preview": [{"Model": {"Enter": {"at": [0, 0, 1, 1], "text": "x"}}}]},
            {"Commit": [{"Model": {"Enter": {"at": [0, 0, 1, 1], "text": "=IF("}}}]},
            {"Run": "Undo"},
            {"Run": "Redo"}
        ])));
        assert!(outcome.broken.is_none(), "{:?}", outcome.broken);
        assert_eq!(outcome.steps.len(), 7);
        assert!(outcome.accepted >= 2);
    }

    #[test]
    fn a_state_that_changed_is_told_from_one_that_did_not() {
        let mut trial = Trial::new().expect("a workbook");
        let before = trial.state.clone();
        assert_eq!(before.difference(&trial.state), None);
        let entry =
            steps(json!([{"Commit": [{"Model": {"Enter": {"at": [0, 0, 1, 1], "text": "2"}}}]}]));
        assert!(trial.step(&entry[0]).expect("no rule is broken").is_ok());
        let what = before
            .difference_of_edit(&trial.state)
            .expect("a difference");
        assert!(what.starts_with("cells of sheet 1.cells"), "{what}");
    }
}
