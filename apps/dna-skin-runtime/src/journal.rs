//! The crash-recovery journal: what was committed since the workbook was opened, and the drafts
//! that were not.
//!
//! The journal stays on the person's machine, outside the workbook file. Each JSON record is
//! appended durably on its own line, so a torn last line costs that record alone. Periodic
//! compaction keeps the committed steps and the latest draft and selection records.
//!
//! After an abnormal exit, the journal is read back as a [`Recovered`]. Each committed step is
//! replayed once in its original order with its original command identity. Each reply must
//! report the revision the step produced the first time. Uncommitted text comes back as held
//! drafts.

use calc_skin::grid::Key;
use calc_skin::{Batch, Change, ModelChange, Operation, Selection, Stamp, WorkbookId};
use serde::{Deserialize, Serialize};

/// The record schema. A journal written by another schema is not replayed.
pub const SCHEMA: u32 = 1;

const STATE_RECORDS_BEFORE_COMPACTION: usize = 32;

/// The workbook the steps were made on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Base {
    /// The blank workbook a session starts with.
    Blank,
    /// A workbook file. Its bytes are kept by the store under `key`.
    File { name: String, bytes: u64, key: String },
}

/// The name the store keeps a workbook's bytes under: their length and FNV-1a hash, so the same
/// file opened twice is kept once.
pub fn base_key(bytes: &[u8]) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{}-{hash:016x}", bytes.len())
}

/// One change the workbook accepted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Commit(Batch),
    Run(Operation),
    /// An accepted change that cannot be sent again, such as a macro run. Recovery stops here.
    Unreplayable { what: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub step: Step,
    /// The stamp the workbook reported for the step.
    pub after: Stamp,
}

/// Text typed into a cell and not committed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub at: Key,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrap_on_commit: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub over: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_value: Option<calc_skin::RawValue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Record {
    Opened { schema: u32, base: Base, at: Stamp },
    Entry(Entry),
    /// Every draft at this moment. The last one read is the one restored.
    Drafts(Vec<Draft>),
    Selection(Box<Selection>),
}

/// The two journals a store keeps: the running session's, and the one an earlier session left
/// behind, set aside until the person restores or discards it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Current,
    Recovered,
}

/// Where a journal is kept: local storage and `OPFS` in a browser, the profile folder on a
/// desktop. Every call is best effort; a store that cannot write says so once and the session
/// carries on without recovery.
pub trait JournalStore {
    fn text(&self, slot: Slot) -> Option<String>;
    /// Replaces a journal atomically, or forgets it. A failed replacement leaves the old text.
    fn set_text(&self, slot: Slot, text: Option<&str>) -> Result<(), String>;
    /// Adds one line to the current journal.
    fn append(&self, line: &str) -> Result<(), String>;
    /// Keeps the bytes of an opened workbook under a key.
    fn keep_base(&self, key: &str, bytes: &[u8]) -> Result<(), String>;
    /// The kept workbook bytes, given to `then` when they have been read.
    fn base(&self, key: &str, then: Box<dyn FnOnce(Option<Vec<u8>>)>);
    fn drop_base(&self, key: &str);
    /// Starts the page again so that a fresh workbook service restores the recovered journal.
    /// `false` where the host cannot.
    fn restart(&self) -> bool {
        false
    }
    /// Whether this start is the one [`JournalStore::restart`] asked for. Read once.
    fn take_restart(&self) -> bool {
        false
    }
}

/// A desktop close was accepted after the page last wrote its journal. Consume only
/// that session's current slot. An earlier crash may still be awaiting a decision.
pub fn clean_close(store: &dyn JournalStore, current: Option<&str>, closed: Option<&str>) -> Result<(), String> {
    if current.is_none_or(str::is_empty) || current != closed {
        return Ok(());
    }
    let file = |slot| {
        let text = store.text(slot)?;
        match serde_json::from_str::<Record>(text.lines().next()?).ok()? {
            Record::Opened { base: Base::File { key, .. }, .. } => Some(key),
            _ => None,
        }
    };
    let base = file(Slot::Current);
    store.set_text(Slot::Current, None)?;
    if let Some(key) = base && file(Slot::Recovered).as_ref() != Some(&key) {
        store.drop_base(&key);
    }
    Ok(())
}

/// At the start of a session: sets the journal of the session before aside and returns what it
/// holds. A journal with nothing to recover is dropped; an older one that was set aside and
/// never decided stays unless newer work replaces it.
pub fn park(store: &dyn JournalStore) -> Option<Recovered> {
    let key = |text: &str| match Recovered::read(text).map(|recovered| recovered.base) {
        Some(Base::File { key, .. }) => Some(key),
        _ => None,
    };
    let older = store.text(Slot::Recovered);
    let last = store.text(Slot::Current);
    let _ = store.set_text(Slot::Current, None);
    match last.as_deref().and_then(Recovered::read) {
        Some(recovered) => {
            if let Some(dropped) = older.as_deref().and_then(key).filter(|dropped| Some(dropped) != key(last.as_deref().unwrap_or_default()).as_ref()) {
                store.drop_base(&dropped);
            }
            let _ = store.set_text(Slot::Recovered, last.as_deref());
            Some(recovered)
        }
        None => {
            // The header alone names the bytes of a workbook that was opened and not changed.
            if let Some(Ok(Record::Opened { base: Base::File { key: unused, .. }, .. })) =
                last.as_deref().and_then(|text| text.lines().next()).map(serde_json::from_str::<Record>)
                && older.as_deref().and_then(key).as_ref() != Some(&unused)
            {
                store.drop_base(&unused);
            }
            older.as_deref().and_then(Recovered::read)
        }
    }
}

/// Forgets the journal that was set aside, and the workbook bytes only it names.
pub fn discard(store: &dyn JournalStore) {
    if let Some(Base::File { key, .. }) = store.text(Slot::Recovered).as_deref().and_then(Recovered::read).map(|r| r.base) {
        store.drop_base(&key);
    }
    let _ = store.set_text(Slot::Recovered, None);
}

/// Which accepted operations a recovery sends again.
fn replays(operation: &Operation) -> Option<bool> {
    Some(match operation {
        Operation::Undo
        | Operation::Redo
        | Operation::Revert(_)
        | Operation::Calculate { .. }
        | Operation::CalculateFull
        | Operation::CalculateRebuild
        | Operation::CalculateObserved
        | Operation::SetCalculation(_)
        | Operation::RefreshAll { .. }
        | Operation::ToggleGridlines { .. }
        | Operation::ToggleHeadings { .. }
        | Operation::ToggleFormulas { .. }
        | Operation::ToggleOutlineSymbols { .. }
        | Operation::SetSheetView { .. }
        | Operation::StepWorksheetZoom { .. }
        | Operation::SetWorksheetZoom { .. }
        | Operation::ToggleFreezePanes { .. }
        | Operation::FreezeLeadingBand { .. }
        | Operation::CopyCells { .. }
        | Operation::CopyAreas { .. }
        | Operation::CopyObjects { .. }
        | Operation::TakeMarkedCopy { .. } => true,
        // These change the workbook in ways a second run would not repeat exactly.
        Operation::EnableFileMacros { .. } | Operation::SetWorkbookMacros { .. } | Operation::RunMacro { .. } | Operation::PressMacroKey { .. } | Operation::ControlInput { .. } | Operation::UseObject { .. } | Operation::Protect { .. } | Operation::Unprotect { .. } | Operation::ChangeEditRange { .. } | Operation::UnlockRange { .. } | Operation::RestoreCheckpoint { .. } | Operation::Decide { .. } => false,
        // These leave the workbook as it is.
        Operation::SetMacroSecurity(_)
        | Operation::SetWindowsCompatibility { .. }
        | Operation::SwitchWorkbook { .. }
        | Operation::SetProcessor(_)
        | Operation::SetTableTyping(_)
        | Operation::Propose(_)
        | Operation::Say { .. }
        | Operation::AdmitAgent { .. }
        | Operation::TryOn { .. }
        | Operation::CancelCalculation
        | Operation::CutCells { .. }
        | Operation::ClearCopyMark { .. }
        | Operation::Addin(_)
        | Operation::PinBaseline { .. } => return None,
    })
}

/// Writes the journal of the running session.
pub struct Writer {
    store: std::rc::Rc<dyn JournalStore>,
    /// Why the journal stopped, said once.
    failed: Option<String>,
    drafts: Vec<Draft>,
    /// The selection to record with the next entry or drafts: a move alone writes nothing.
    selection: Option<Selection>,
    /// Lines written. Zero until a blank workbook first records work.
    lines: usize,
    state_records: usize,
}

impl Writer {
    pub fn new(store: std::rc::Rc<dyn JournalStore>) -> Self {
        Self {
            store,
            failed: None,
            drafts: Vec::new(),
            selection: None,
            lines: 0,
            state_records: 0,
        }
    }

    pub fn store(&self) -> std::rc::Rc<dyn JournalStore> {
        self.store.clone()
    }

    fn line(record: &Record) -> Option<String> {
        serde_json::to_string(record).ok()
    }

    fn fail(&mut self, reason: String) {
        if self.failed.is_none() {
            self.failed = Some(reason);
        }
    }

    /// Why recovery is off for this session, when the store refused a write.
    pub fn failure(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// Whether the session has recorded nothing yet.
    pub fn pristine(&self) -> bool {
        self.lines == 0
    }

    fn begin(&mut self, base: Base, at: Stamp) {
        self.lines = 0;
        self.state_records = 0;
        let Some(line) = Self::line(&Record::Opened { schema: SCHEMA, base, at }) else { return };
        match self.store.set_text(Slot::Current, Some(&format!("{line}\n"))) {
            Ok(()) => self.lines = 1,
            Err(reason) => self.fail(reason),
        }
    }

    /// A workbook file was opened: a new journal starts on it.
    pub fn opened(&mut self, name: &str, bytes: &[u8], at: Stamp) {
        self.failed = None;
        self.drafts.clear();
        self.selection = None;
        let key = base_key(bytes);
        if let Err(reason) = self.store.keep_base(&key, bytes) {
            self.lines = 0;
            self.fail(reason);
            return;
        }
        self.begin(Base::File { name: name.into(), bytes: bytes.len() as u64, key }, at);
    }

    /// The journal continues one that was restored: `lines` are already written.
    pub fn adopt(&mut self, lines: usize, drafts: Vec<Draft>) {
        self.failed = None;
        self.lines = lines;
        self.state_records = 0;
        self.drafts = drafts;
        self.selection = None;
    }

    fn compact(&mut self) {
        self.state_records = 0;
        let Some(text) = self.store.text(Slot::Current) else {
            return;
        };
        let mut lines = text.lines();
        let Some(header) = lines.next() else {
            return;
        };
        if !matches!(
            serde_json::from_str::<Record>(header),
            Ok(Record::Opened { schema: SCHEMA, .. })
        ) {
            return;
        }
        let mut compacted = format!("{header}\n");
        let mut latest_drafts = None;
        let mut latest_selection = None;
        for line in lines {
            match serde_json::from_str::<Record>(line) {
                Ok(Record::Drafts(_)) => latest_drafts = Some(line),
                Ok(Record::Selection(_)) => latest_selection = Some(line),
                Ok(Record::Entry(_)) => {
                    compacted.push_str(line);
                    compacted.push('\n');
                }
                _ => return,
            }
        }
        for line in [latest_selection, latest_drafts].into_iter().flatten() {
            compacted.push_str(line);
            compacted.push('\n');
        }
        // The append already succeeded, so recovery can use the old text if replacement fails.
        if compacted.len() < text.len()
            && self.store.set_text(Slot::Current, Some(&compacted)).is_ok()
        {
            self.lines = compacted.lines().count();
        }
    }

    fn append(&mut self, record: &Record, at: Stamp) {
        if self.failed.is_some() {
            return;
        }
        if self.lines == 0 {
            // Nothing was opened: the steps are on the blank workbook the session began with.
            let blank = Stamp { model: calc_skin::Revision(0), view: calc_skin::Revision(0), calc: calc_skin::CalcGeneration(0), ..at };
            self.begin(Base::Blank, blank);
            if self.lines == 0 {
                return;
            }
        }
        let mut text = String::new();
        let mut selection_lines = 0;
        if let Some(selection) = self.selection.take()
            && let Some(line) = Self::line(&Record::Selection(Box::new(selection)))
        {
            text.push_str(&line);
            text.push('\n');
            selection_lines = 1;
        }
        let Some(line) = Self::line(record) else { return };
        text.push_str(&line);
        text.push('\n');
        match self.store.append(&text) {
            Ok(()) => {
                self.lines += selection_lines + 1;
                self.state_records +=
                    selection_lines + usize::from(matches!(record, Record::Drafts(_)));
                if self.state_records >= STATE_RECORDS_BEFORE_COMPACTION {
                    self.compact();
                }
            }
            Err(reason) => self.fail(reason),
        }
    }

    /// The workbook accepted a batch.
    pub fn committed(&mut self, batch: &Batch, after: Stamp) {
        self.append(&Record::Entry(Entry { step: Step::Commit(batch.clone()), after }), after);
    }

    /// The workbook accepted an operation.
    pub fn ran(&mut self, operation: &Operation, after: Stamp) {
        let step = match replays(operation) {
            Some(true) => Step::Run(operation.clone()),
            Some(false) => Step::Unreplayable { what: operation_label(operation).into() },
            None => return,
        };
        self.append(&Record::Entry(Entry { step, after }), after);
    }

    /// The drafts changed: the active one and the held ones.
    pub fn drafts(&mut self, drafts: Vec<Draft>, at: Stamp) {
        if drafts != self.drafts {
            self.drafts = drafts.clone();
            self.append(&Record::Drafts(drafts), at);
        }
    }

    /// The selection moved. It is written with the next step or draft.
    pub fn selected(&mut self, selection: &Selection) {
        self.selection = Some(selection.clone());
    }
}

fn a1(at: Key) -> String {
    format!("{}{}", calc_skin::address::column_letters(at.3), at.2)
}

fn operation_label(operation: &Operation) -> &'static str {
    match operation {
        Operation::Undo => "Undo",
        Operation::Redo => "Redo",
        Operation::Revert(_) => "Revert",
        Operation::SetMacroSecurity(_) => "Macro security",
        Operation::EnableFileMacros { .. } | Operation::SetWorkbookMacros { .. } => "Enable file macros",
        Operation::SetWindowsCompatibility { .. } => "Windows compatibility",
        Operation::SwitchWorkbook { .. } => "Switch Windows",
        Operation::RunMacro { .. } => "Macro run",
        Operation::PressMacroKey { .. } => "Macro",
        Operation::ControlInput { .. } | Operation::UseObject { .. } => "Control",
        Operation::RestoreCheckpoint { .. } => "Restore workbook",
        Operation::Propose(_) => "Proposal",
        Operation::Decide { .. } => "Proposal decision",
        Operation::Say { .. } => "Chat",
        Operation::AdmitAgent { .. } => "Agent connection",
        Operation::TryOn { .. } => "Try on",
        Operation::Calculate { .. }
        | Operation::CalculateFull
        | Operation::CalculateRebuild
        | Operation::CalculateObserved => "Calculate",
        Operation::SetCalculation(_) => "Calculation options",
        Operation::SetProcessor(_) => "Processor",
        Operation::SetTableTyping(_) => "AutoCorrect Options",
        Operation::RefreshAll { .. } => "Refresh All",
        Operation::CancelCalculation => "Cancel calculation",
        Operation::ToggleGridlines { .. } => "Gridlines",
        Operation::ToggleHeadings { .. } => "Headings",
        Operation::ToggleFormulas { .. } => "Show Formulas",
        Operation::ToggleOutlineSymbols { .. } => "Outline symbols",
        Operation::SetSheetView { .. } => "Sheet view",
        Operation::StepWorksheetZoom { .. } | Operation::SetWorksheetZoom { .. } => "Worksheet zoom",
        Operation::ToggleFreezePanes { .. } | Operation::FreezeLeadingBand { .. } => "Freeze Panes",
        Operation::CopyCells { .. } | Operation::CopyAreas { .. } | Operation::CopyObjects { .. } | Operation::TakeMarkedCopy { .. } => "Copy",
        Operation::CutCells { .. } => "Cut",
        Operation::Protect { .. } => "Protection",
        Operation::Unprotect { .. } => "Unprotect",
        Operation::ChangeEditRange { .. } => "Allow Edit Ranges",
        Operation::UnlockRange { .. } => "Unlock Range",
        Operation::ClearCopyMark { .. } => "Clear copy mark",
        Operation::Addin(_) => "Add-ins",
        Operation::PinBaseline { .. } => "Baseline",
    }
}

/// What a journal holds, read back after an abnormal exit.
#[derive(Clone, Debug, PartialEq)]
pub struct Recovered {
    pub base: Base,
    /// The stamp of the workbook when the journal began.
    pub opened: Stamp,
    pub entries: Vec<Entry>,
    pub drafts: Vec<Draft>,
    pub selection: Option<Selection>,
}

impl Recovered {
    /// Reads a journal. `None` when it holds nothing to recover: no journal, another schema,
    /// or a workbook that was opened and never changed.
    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let Record::Opened { schema: SCHEMA, base, at } = serde_json::from_str(lines.next()?).ok()? else {
            return None;
        };
        let mut recovered = Self {
            base,
            opened: at,
            entries: Vec::new(),
            drafts: Vec::new(),
            selection: None,
        };
        for line in lines {
            // A line torn by the exit ends the journal: what follows it was never durable.
            let Ok(record) = serde_json::from_str::<Record>(line) else { break };
            match record {
                Record::Opened { .. } => break,
                Record::Entry(entry) => recovered.entries.push(entry),
                Record::Drafts(drafts) => recovered.drafts = drafts,
                Record::Selection(selection) => recovered.selection = Some(*selection),
            }
        }
        recovered.drafts.retain(|draft| !draft.text.is_empty());
        // A calculation or a copy alone leaves nothing to restore.
        (recovered.committed() > 0 || !recovered.drafts.is_empty()).then_some(recovered)
    }

    /// The committed changes that count for the person: every entry that changed the workbook.
    pub fn committed(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| !matches!(entry.step, Step::Run(Operation::CopyCells { .. } | Operation::CopyAreas { .. } | Operation::CopyObjects { .. } | Operation::TakeMarkedCopy { .. } | Operation::Calculate { .. }
                | Operation::CalculateFull | Operation::CalculateRebuild | Operation::CalculateObserved)))
            .count()
    }

    /// The recovery bar's text, as the design book words it.
    pub fn summary(&self) -> String {
        let plural = |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
        format!(
            "Unsaved edits recovered ({}, {})",
            plural(self.committed(), "committed change", "committed changes"),
            plural(self.drafts.len(), "held draft", "held drafts"),
        )
    }

    /// One line per entry and draft, for Inspect diff.
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.entries.iter().map(|entry| match &entry.step {
            Step::Commit(batch) => batch.label.clone().unwrap_or_else(|| match batch.changes.as_slice() {
                [Change::Model(ModelChange::Enter { at, text, .. })] => {
                    format!("Enter {} at {}", text, a1(*at))
                }
                changes => format!("{} workbook changes", changes.len()),
            }),
            Step::Run(operation) => operation_label(operation).into(),
            Step::Unreplayable { what } => format!("{what} (cannot be replayed)"),
        }).collect();
        lines.extend(self.drafts.iter().map(|draft| {
            format!("Draft at {}: {}", a1(draft.at), draft.text)
        }));
        lines
    }

    /// The steps to send to a workbook freshly opened as `now`, in order. The workbook's new
    /// identity replaces the one the steps were recorded against, and a step's check against
    /// the selection sequence is dropped: the selection is not replayed.
    pub fn plan(&self, now: Stamp) -> Vec<Planned> {
        let rebase = |workbook: WorkbookId| if workbook == self.opened.workbook { now.workbook } else { workbook };
        let mut plan = Vec::new();
        for entry in &self.entries {
            let step = match entry.step.clone() {
                Step::Commit(mut batch) => {
                    batch.workbook = batch.workbook.map(rebase);
                    batch.selection_seq = None;
                    for change in &mut batch.changes {
                        if let Change::Model(
                            ModelChange::MoveSpillCell { expected, .. } | ModelChange::RefreshPivot { expected, .. },
                        ) = change
                        {
                            expected.workbook = rebase(expected.workbook);
                        }
                    }
                    Step::Commit(batch)
                }
                Step::Run(mut operation) => {
                    // Whoever marked the cells is not there in a recovered workbook: the page copies them itself.
                    if let Operation::TakeMarkedCopy { workbook, copy, from } = operation {
                        operation = Operation::CopyCells { workbook, copy, from };
                    }
                    match &mut operation {
                        Operation::ToggleGridlines { workbook, .. }
                        | Operation::RefreshAll { workbook }
                        | Operation::ToggleHeadings { workbook, .. }
                        | Operation::ToggleFormulas { workbook, .. }
                        | Operation::ToggleOutlineSymbols { workbook, .. }
                        | Operation::SetSheetView { workbook, .. }
                        | Operation::StepWorksheetZoom { workbook, .. }
                        | Operation::SetWorksheetZoom { workbook, .. }
                        | Operation::ToggleFreezePanes { workbook, .. }
                        | Operation::FreezeLeadingBand { workbook, .. }
                        | Operation::CopyCells { workbook, .. }
                        | Operation::CopyAreas { workbook, .. }
                        | Operation::CopyObjects { workbook, .. } => *workbook = rebase(*workbook),
                        _ => {}
                    }
                    Step::Run(operation)
                }
                unreplayable @ Step::Unreplayable { .. } => unreplayable,
            };
            plan.push(Planned {
                step,
                after: Stamp { workbook: rebase(entry.after.workbook), ..entry.after },
            });
        }
        plan
    }

    /// The journal of the restored session: the first `replayed` steps as they were sent to
    /// the workbook opened as `now`, then the drafts. A later recovery reads this one.
    pub fn rewritten(&self, now: Stamp, replayed: usize) -> (String, usize) {
        let mut records = vec![Record::Opened { schema: SCHEMA, base: self.base.clone(), at: now }];
        records.extend(self.plan(now).into_iter().take(replayed).map(|planned| {
            Record::Entry(Entry { step: planned.step, after: planned.after })
        }));
        if !self.drafts.is_empty() {
            records.push(Record::Drafts(self.drafts.clone()));
        }
        let lines: Vec<String> = records.iter().filter_map(|record| serde_json::to_string(record).ok()).collect();
        (lines.iter().map(|line| format!("{line}\n")).collect(), lines.len())
    }

    /// The highest command serial the journal used, so new commands continue after it.
    pub fn last_command(&self) -> u64 {
        self.entries
            .iter()
            .filter_map(|entry| match &entry.step {
                Step::Commit(batch) => batch.id.parse().ok(),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }
}

/// One step of a recovery, with the stamp its reply must report.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub step: Step,
    pub after: Stamp,
}

/// How a recovery ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every step was replayed and every reply matched.
    Exact { committed: usize, drafts: usize },
    /// The replay stopped: the workbook holds the first `replayed` steps and no more.
    Stopped { replayed: usize, of: usize, why: String },
}

impl Outcome {
    pub fn text(&self) -> String {
        let count = |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
        match self {
            Outcome::Exact { committed, drafts } => format!(
                "Restored {} and {}.",
                count(*committed, "committed change", "committed changes"),
                count(*drafts, "held draft", "held drafts"),
            ),
            Outcome::Stopped { replayed, of, why } => {
                format!("Restored {replayed} of {of} recorded steps, then stopped: {why}")
            }
        }
    }
}

/// A store in memory: for tests, and for a host with nowhere durable to write.
#[derive(Default)]
pub struct MemoryStore {
    current: std::cell::RefCell<Option<String>>,
    recovered: std::cell::RefCell<Option<String>>,
    bases: std::cell::RefCell<std::collections::BTreeMap<String, Vec<u8>>>,
    /// Appends fail while this is set, as a full store's do.
    pub full: std::cell::Cell<bool>,
    restart: std::cell::Cell<bool>,
}

impl MemoryStore {
    fn slot(&self, slot: Slot) -> &std::cell::RefCell<Option<String>> {
        match slot {
            Slot::Current => &self.current,
            Slot::Recovered => &self.recovered,
        }
    }

    /// The keys of the workbook bytes it keeps.
    pub fn bases(&self) -> Vec<String> {
        self.bases.borrow().keys().cloned().collect()
    }
}

impl JournalStore for MemoryStore {
    fn text(&self, slot: Slot) -> Option<String> {
        self.slot(slot).borrow().clone()
    }
    fn set_text(&self, slot: Slot, text: Option<&str>) -> Result<(), String> {
        *self.slot(slot).borrow_mut() = text.map(str::to_owned);
        Ok(())
    }
    fn append(&self, line: &str) -> Result<(), String> {
        if self.full.get() {
            return Err("The store is full".into());
        }
        self.current.borrow_mut().get_or_insert_default().push_str(line);
        Ok(())
    }
    fn keep_base(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        self.bases.borrow_mut().insert(key.into(), bytes.to_vec());
        Ok(())
    }
    fn base(&self, key: &str, then: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        let bytes = self.bases.borrow().get(key).cloned();
        then(bytes);
    }
    fn drop_base(&self, key: &str) {
        self.bases.borrow_mut().remove(key);
    }
    fn restart(&self) -> bool {
        self.restart.set(true);
        true
    }
    fn take_restart(&self) -> bool {
        self.restart.replace(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Sheet};
    use calc_skin::{CalcGeneration, Revision, SourceRef};
    use std::rc::Rc;

    fn stamp(workbook: u64, model: u64) -> Stamp {
        Stamp {
            workbook: WorkbookId(workbook),
            model: Revision(model),
            view: Revision(0),
            calc: CalcGeneration(model),
        }
    }

    fn enter(id: u64, workbook: u64, base: u64, at: Key, text: &str) -> Batch {
        Batch {
            id: id.to_string(),
            workbook: Some(WorkbookId(workbook)),
            base: Some(Revision(base)),
            expects: Vec::new(),
            selection_seq: Some(9),
            label: None,
            changes: vec![Change::Model(ModelChange::Enter { at, text: text.into(), over: false })],
        }
    }

    fn current(store: &MemoryStore) -> String {
        store.text(Slot::Current).unwrap_or_default()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_journal_reads_back_its_steps_its_last_drafts_and_its_selection() {
        let store = Rc::new(MemoryStore::default());
        let mut writer = Writer::new(store.clone());
        let at = Key(0, 1, 2, 2);
        assert!(writer.pristine());
        let selection = Selection {
            seq: 4,
            target: SourceRef::Cells { sheet: Sheet(0, 1), areas: vec![Area(at, at)] },
            active: Some(at),
            grouped: Vec::new(),
            item: None,
        };
        writer.selected(&selection);
        assert_eq!(store.text(Slot::Current), None, "moving the selection alone writes nothing");
        writer.committed(&enter(1, 1, 0, at, "5"), stamp(1, 1));
        assert!(!writer.pristine());
        writer.ran(&Operation::CopyCells { workbook: WorkbookId(1), copy: 1, from: Area(at, at) }, stamp(1, 1));
        writer.ran(&Operation::SetMacroSecurity(calc_skin::MacroSecurity::Off), stamp(1, 1));
        writer.committed(&enter(2, 1, 1, Key(0, 1, 3, 2), "=B2*2"), stamp(1, 2));
        writer.ran(&Operation::Undo, stamp(1, 3));
        writer.drafts(vec![Draft { at, text: "=SU".into(), wrap_on_commit: false, over: false, copied_value: None }], stamp(1, 3));
        writer.drafts(vec![Draft { at, text: "=SUM(".into(), wrap_on_commit: false, over: false, copied_value: None }], stamp(1, 3));
        writer.drafts(vec![Draft { at, text: "=SUM(".into(), wrap_on_commit: false, over: false, copied_value: None }], stamp(1, 3));
        let text = current(&store);
        assert_eq!(text.lines().count(), 8, "a header, the selection, four steps and two draft records");
        let recovered = Recovered::read(&text).unwrap();
        assert_eq!(recovered.base, Base::Blank);
        assert_eq!(recovered.opened, Stamp { calc: CalcGeneration(0), ..stamp(1, 0) });
        assert_eq!(recovered.entries.len(), 4);
        assert_eq!(recovered.committed(), 3, "Copy is replayed and is not a change to count");
        assert_eq!(recovered.drafts, vec![Draft { at, text: "=SUM(".into(), wrap_on_commit: false, over: false, copied_value: None }]);
        assert_eq!(recovered.selection, Some(selection));
        assert_eq!(recovered.summary(), "Unsaved edits recovered (3 committed changes, 1 held draft)");
        assert_eq!(recovered.lines(), ["Enter 5 at B2", "Copy", "Enter =B2*2 at B3", "Undo", "Draft at B2: =SUM("]);
        assert_eq!(recovered.last_command(), 2);
        // A draft alone is worth recovering; a draft emptied again is not.
        let store = Rc::new(MemoryStore::default());
        let mut writer = Writer::new(store.clone());
        let draft = Draft { at, text: "North\nSouth".into(), wrap_on_commit: true, over: false, copied_value: None };
        writer.drafts(vec![draft.clone()], stamp(1, 0));
        let recovered = Recovered::read(&current(&store)).unwrap();
        assert_eq!(recovered.summary(), "Unsaved edits recovered (0 committed changes, 1 held draft)");
        assert_eq!(recovered.drafts, vec![draft]);
        writer.drafts(Vec::new(), stamp(1, 0));
        assert_eq!(Recovered::read(&current(&store)), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn editing_a_draft_does_not_accumulate_obsolete_journal_state() {
        let store = Rc::new(MemoryStore::default());
        let mut writer = Writer::new(store.clone());
        let committed = Key(0, 1, 1, 1);
        let held = Key(0, 1, 2, 1);
        let editing = Key(0, 1, 3, 1);
        let first = enter(1, 1, 0, committed, "41");
        let second = enter(2, 1, 1, committed, "42");
        writer.committed(&first, stamp(1, 1));
        let held = Draft { at: held, text: "=A1+1".into(), wrap_on_commit: false, over: false, copied_value: None };
        for i in 1..=256 {
            let model = if i <= 128 { 1 } else { 2 };
            writer.selected(&Selection {
                seq: i,
                target: SourceRef::Cells {
                    sheet: Sheet(0, 1),
                    areas: vec![Area(editing, editing)],
                },
                active: Some(editing),
                grouped: Vec::new(),
                item: None,
            });
            writer.drafts(
                vec![
                    held.clone(),
                    Draft { at: editing, text: format!("=A1+{i}"), wrap_on_commit: false, over: false, copied_value: None },
                ],
                stamp(1, model),
            );
            if i == 128 {
                writer.committed(&second, stamp(1, 2));
            }
        }
        let text = current(&store);
        let recovered = Recovered::read(&text).unwrap();
        assert_eq!(
            recovered.entries,
            [
                Entry { step: Step::Commit(first), after: stamp(1, 1) },
                Entry { step: Step::Commit(second), after: stamp(1, 2) },
            ],
        );
        assert_eq!(recovered.drafts, [held, Draft { at: editing, text: "=A1+256".into(), wrap_on_commit: false, over: false, copied_value: None }]);
        assert_eq!(recovered.selection.unwrap().seq, 256);
        let lines = text.lines().count();
        assert!(lines <= 40, "obsolete draft and selection records accumulated: {lines} lines");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_plan_moves_the_steps_to_the_reopened_workbook_and_keeps_their_revisions() {
        let store = Rc::new(MemoryStore::default());
        let mut writer = Writer::new(store.clone());
        let at = Key(0, 1, 1, 1);
        writer.opened("Budget.xlsx", &[1, 2, 3], stamp(4, 0));
        assert_eq!(Recovered::read(&current(&store)), None, "an opened, unchanged workbook has nothing to recover");
        writer.ran(&Operation::CalculateFull, stamp(4, 0));
        assert_eq!(Recovered::read(&current(&store)), None, "a calculation changes nothing that is kept (dc-ipxn1)");
        writer.opened("Budget.xlsx", &[1, 2, 3], stamp(4, 0));
        writer.committed(&enter(1, 4, 0, at, "5"), stamp(4, 1));
        writer.ran(&Operation::ToggleGridlines { workbook: WorkbookId(4), sheet: Sheet(0, 1) }, stamp(4, 1));
        writer.ran(&Operation::RunMacro { approval: 7 }, stamp(4, 2));
        let recovered = Recovered::read(&current(&store)).unwrap();
        let Base::File { name, bytes: 3, key } = &recovered.base else { panic!("a file base") };
        assert_eq!((name.as_str(), key.as_str()), ("Budget.xlsx", base_key(&[1, 2, 3]).as_str()));
        assert_eq!(store.bases(), vec![key.clone()]);
        let plan = recovered.plan(stamp(2, 0));
        let Step::Commit(batch) = &plan[0].step else { panic!("a commit") };
        assert_eq!((batch.workbook, batch.base, batch.selection_seq), (Some(WorkbookId(2)), Some(Revision(0)), None));
        assert_eq!(batch.id, "1", "the command keeps its identity, so it is applied once");
        assert_eq!(plan[0].after, stamp(2, 1));
        assert_eq!(plan[1].step, Step::Run(Operation::ToggleGridlines { workbook: WorkbookId(2), sheet: Sheet(0, 1) }));
        assert_eq!(plan[2].step, Step::Unreplayable { what: "Macro run".into() });
        assert_eq!(recovered.lines()[2], "Macro run (cannot be replayed)");
        // The restored session's journal holds the replayed steps on the reopened workbook.
        let (text, lines) = recovered.rewritten(stamp(2, 0), 2);
        assert_eq!(lines, 3);
        let again = Recovered::read(&text).unwrap();
        assert_eq!((again.opened, again.entries.len()), (stamp(2, 0), 2));
        assert_eq!(again.plan(stamp(7, 0))[0].after, stamp(7, 1));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_torn_line_ends_the_journal_and_a_full_store_stops_it_once() {
        let store = Rc::new(MemoryStore::default());
        let mut writer = Writer::new(store.clone());
        let at = Key(0, 1, 1, 1);
        writer.committed(&enter(1, 1, 0, at, "5"), stamp(1, 1));
        writer.committed(&enter(2, 1, 1, at, "6"), stamp(1, 2));
        let text = current(&store);
        let torn = &text[..text.len() - 20];
        assert_eq!(Recovered::read(torn).unwrap().entries.len(), 1, "the torn record alone is lost");
        assert_eq!(Recovered::read("{\"Opened\":{\"schema\":99"), None);
        assert_eq!(Recovered::read(""), None);
        store.full.set(true);
        writer.committed(&enter(3, 1, 2, at, "7"), stamp(1, 3));
        writer.committed(&enter(4, 1, 3, at, "8"), stamp(1, 4));
        assert_eq!(writer.failure(), Some("The store is full"));
        assert_eq!(Recovered::read(&current(&store)).unwrap().entries.len(), 2);
        assert_eq!(Outcome::Exact { committed: 2, drafts: 1 }.text(), "Restored 2 committed changes and 1 held draft.");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_new_session_sets_the_last_journal_aside_and_keeps_only_bytes_still_named() {
        let store = Rc::new(MemoryStore::default());
        let at = Key(0, 1, 1, 1);
        assert_eq!(park(store.as_ref()), None);
        // A session on a file ends abnormally with one change.
        let mut first = Writer::new(store.clone());
        first.opened("Budget.xlsx", b"budget", stamp(2, 0));
        first.committed(&enter(1, 2, 0, at, "5"), stamp(2, 1));
        let recovered = park(store.as_ref()).unwrap();
        assert_eq!(recovered.entries.len(), 1);
        assert_eq!(store.text(Slot::Current), None);
        assert!(store.text(Slot::Recovered).is_some());
        // The next session ignores the offer, opens another file and changes nothing: its
        // bytes go, the offer and its bytes stay.
        let mut second = Writer::new(store.clone());
        second.opened("Other.xlsx", b"other", stamp(2, 0));
        assert_eq!(store.bases().len(), 2);
        assert_eq!(park(store.as_ref()), Some(recovered.clone()));
        assert_eq!(store.bases(), vec![base_key(b"budget")]);
        // Newer lost work replaces an offer that was never decided.
        let mut third = Writer::new(store.clone());
        third.committed(&enter(1, 1, 0, at, "9"), stamp(1, 1));
        let newer = park(store.as_ref()).unwrap();
        assert_eq!(newer.base, Base::Blank);
        assert!(store.bases().is_empty());
        discard(store.as_ref());
        assert_eq!(park(store.as_ref()), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_clean_close_removes_only_the_matching_desktop_sessions_changes() {
        let store = Rc::new(MemoryStore::default());
        let at = Key(0, 1, 1, 1);
        let write = |bytes: &[u8]| {
            let mut writer = Writer::new(store.clone());
            writer.opened("Book.xlsx", bytes, stamp(1, 0));
            writer.committed(&enter(1, 1, 0, at, "5"), stamp(1, 1));
        };
        write(b"discarded");
        clean_close(store.as_ref(), Some("first"), Some("first")).unwrap();
        assert_eq!(park(store.as_ref()), None);
        assert!(store.bases().is_empty());

        write(b"crashed");
        clean_close(store.as_ref(), Some("second"), Some("first")).unwrap();
        let recovered = park(store.as_ref()).unwrap();
        assert_eq!(recovered.committed(), 1);
        for bytes in [b"new".as_slice(), b"crashed"] {
            write(bytes);
            clean_close(store.as_ref(), Some("third"), Some("third")).unwrap();
            assert_eq!(park(store.as_ref()).as_ref(), Some(&recovered));
            assert_eq!(store.bases(), vec![base_key(b"crashed")]);
        }
        write(b"browser");
        clean_close(store.as_ref(), None, None).unwrap();
        assert_eq!(park(store.as_ref()).unwrap().committed(), 1);
        assert_eq!(store.bases(), vec![base_key(b"browser")]);
    }
}
