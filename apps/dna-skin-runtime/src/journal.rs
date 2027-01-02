//! The crash-recovery journal: what was committed since the workbook was opened, and the drafts
//! that were not.
//!
//! The journal stays on the person's machine, outside the workbook file. Each JSON record is
//! appended durably on its own line, so a torn last line costs that record alone. Periodic
//! compaction keeps the committed steps and the latest draft and selection records.
//!
//! A window shows one of several open workbooks, and one journal holds the steps of them all: a
//! record says when the ones after it belong to another workbook.
//!
//! After an abnormal exit, the journal is read back as a [`Recovery`], one [`Recovered`] for each
//! workbook that changed. Each committed step is replayed once in its original order with its
//! original command identity. Each reply must report the revision the step produced the first
//! time. Uncommitted text comes back as held drafts.

use calc_skin::grid::Key;
use calc_skin::{Batch, Change, ModelChange, Operation, Revision, Selection, Stamp, WorkbookId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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
    /// A workbook opened, or a copy of it was kept. The records after it are its own.
    Opened {
        schema: u32,
        base: Base,
        at: Stamp,
        /// The base is a copy that holds changes the file has not.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        changed: bool,
        /// A restore could not open it: it goes on waiting beside what the session does.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// The records after it belong to this workbook, which opened before.
    On(WorkbookId),
    /// This workbook closed: nothing of it is to be recovered.
    Closed(WorkbookId),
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
    /// There is nothing to restore, or the person discarded it.
    fn settled(&self) {}
    /// The workbook on show came back from a copy with changes that its file has not.
    fn restored(&self) {}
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
    let kept = keys(store.text(Slot::Recovered).as_deref());
    let own = keys(store.text(Slot::Current).as_deref());
    store.set_text(Slot::Current, None)?;
    own.difference(&kept).for_each(|key| store.drop_base(key));
    Ok(())
}

/// The names of the workbook bytes that a journal's workbooks were opened from.
fn keys(text: Option<&str>) -> BTreeSet<String> {
    let records = text.into_iter().flat_map(str::lines).map_while(|line| serde_json::from_str::<Record>(line).ok());
    records.filter_map(|record| match record {
        Record::Opened { base: Base::File { key, .. }, .. } => Some(key),
        _ => None,
    }).collect()
}

/// At the start of a session: sets the journal of the session before aside and returns what it
/// holds. A journal with nothing to recover is dropped; an older one that was set aside and
/// never decided stays unless newer work replaces it. The workbooks that a restore could not open stay beside newer work.
pub fn park(store: &dyn JournalStore) -> Option<Recovery> {
    let older = store.text(Slot::Recovered);
    let mut last = store.text(Slot::Current);
    let named: BTreeSet<_> = keys(older.as_deref()).into_iter().chain(keys(last.as_deref())).collect();
    let mut recovery = last.as_deref().and_then(Recovery::read);
    if recovery.is_some()
        && let Some(older) = older.as_deref().and_then(Recovery::read)
        && older.waits()
    {
        last = last.map(|last| together(last, older));
        recovery = last.as_deref().and_then(Recovery::read);
    }
    match recovery {
        Some(recovery) => {
            // Set aside before the running one is forgotten: an exit between the two loses nothing.
            if store.set_text(Slot::Recovered, last.as_deref()).is_ok() {
                named.difference(&recovery.keys()).for_each(|key| store.drop_base(key));
            }
            let _ = store.set_text(Slot::Current, None);
            Some(recovery)
        }
        None => {
            let _ = store.set_text(Slot::Current, None);
            // The headers alone name the bytes of workbooks that were opened and not changed.
            keys(last.as_deref()).difference(&keys(older.as_deref())).for_each(|key| store.drop_base(key));
            older.as_deref().and_then(Recovery::read)
        }
    }
}

/// The journal of a session, after the workbooks that waited beside it. Two sessions can have given their workbooks the same
/// identity, so one that is taken gets another.
fn together(session: String, waiting: Recovery) -> String {
    let own: BTreeSet<_> = sections(&session).iter().map(|book| book.opened.workbook).collect();
    let mut taken: BTreeSet<_> = own.iter().copied().chain(waiting.books.iter().map(|book| book.opened.workbook)).collect();
    let mut text = String::new();
    for book in waiting.books {
        let mut opened = book.opened;
        if own.contains(&opened.workbook) {
            opened.workbook = WorkbookId(taken.last().map_or(0, |id| id.0) + 1);
            taken.insert(opened.workbook);
        }
        text.push_str(&book.rewritten(opened, book.entries.len()));
    }
    text + &session
}

/// Forgets the journal that was set aside, and the workbook bytes only it names.
pub fn discard(store: &dyn JournalStore) {
    let used = keys(store.text(Slot::Current).as_deref());
    keys(store.text(Slot::Recovered).as_deref()).difference(&used).for_each(|key| store.drop_base(key));
    let _ = store.set_text(Slot::Recovered, None);
}

/// Writes the journal of the running session.
pub struct Writer {
    store: std::rc::Rc<dyn JournalStore>,
    /// Why the journal stopped, said once.
    failed: Option<String>,
    /// The workbook the session began with, which is blank until a file opens.
    start: Option<WorkbookId>,
    /// The workbooks the journal holds.
    books: BTreeMap<WorkbookId, Book>,
    /// The workbook that the next line belongs to.
    on: Option<WorkbookId>,
    /// The open workbooks the session last knew of.
    open: BTreeSet<WorkbookId>,
    /// The selection to record with the next entry or drafts: a move alone writes nothing.
    selection: Option<(WorkbookId, Selection)>,
    /// Lines written. Zero until a blank workbook first records work.
    lines: usize,
    state_records: usize,
}

#[derive(Default)]
struct Book {
    /// The name and key of the file it was opened from.
    file: Option<(String, String)>,
    drafts: Vec<Draft>,
    /// Whether the journal has steps of it.
    steps: bool,
}

impl Writer {
    pub fn new(store: std::rc::Rc<dyn JournalStore>) -> Self {
        Self {
            store,
            failed: None,
            start: None,
            books: BTreeMap::new(),
            on: None,
            open: BTreeSet::new(),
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

    /// Whether a recovery brings back the changes of this workbook.
    pub fn covers(&self, workbook: WorkbookId) -> bool {
        self.failed.is_none() && self.books.get(&workbook).is_some_and(|book| book.steps)
    }

    /// Whether the session has recorded nothing yet.
    pub fn pristine(&self) -> bool {
        self.lines == 0
    }

    /// The session shows this workbook. The first one is the blank workbook a session begins with.
    pub fn shows(&mut self, workbook: WorkbookId) {
        self.start.get_or_insert(workbook);
    }

    /// Adds `lines` to the journal, or starts it with them.
    fn write(&mut self, text: &str) -> bool {
        let written = match self.lines {
            0 => self.store.set_text(Slot::Current, Some(text)),
            _ => self.store.append(text),
        };
        match written {
            Ok(()) => self.lines += text.lines().count(),
            Err(reason) => self.fail(reason),
        }
        self.failed.is_none()
    }

    fn begin(&mut self, base: Base, at: Stamp, changed: bool) {
        let file = match &base {
            Base::Blank => None,
            Base::File { name, key, .. } => Some((name.clone(), key.clone())),
        };
        let Some(line) = Self::line(&Record::Opened { schema: SCHEMA, base, at, changed, waits: false }) else { return };
        if self.write(&format!("{line}\n")) {
            self.books.insert(at.workbook, Book { file, ..Book::default() });
            self.on = Some(at.workbook);
        }
    }

    /// A workbook file was opened: `beside` the others that are open, or in place of them all.
    pub fn opened(&mut self, name: &str, bytes: &[u8], at: Stamp, beside: bool) {
        self.start.get_or_insert(at.workbook);
        if beside {
            // The same file read again: no two open workbooks have one name.
            let same = |book: &Book| book.file.as_ref().is_some_and(|(open, _)| open.eq_ignore_ascii_case(name));
            let again = self.books.iter().find(|(_, book)| same(book)).map(|(id, _)| *id);
            if let Some(id) = again {
                self.closed(id);
            }
            if self.failed.is_some() {
                return;
            }
        } else {
            self.failed = None;
            self.books.clear();
            self.on = None;
            self.lines = 0;
            self.state_records = 0;
            self.selection = None;
        }
        let key = base_key(bytes);
        if let Err(reason) = self.store.keep_base(&key, bytes) {
            self.fail(reason);
            return;
        }
        self.begin(Base::File { name: name.into(), bytes: bytes.len() as u64, key }, at, false);
    }

    /// The program kept a copy of the workbook as it was at `at`, with changes that no recorded step makes: a macro's or
    /// an add-in's. Its recovery starts there.
    pub fn kept(&mut self, name: &str, bytes: &[u8], at: Stamp) {
        if self.failed.is_some() {
            return;
        }
        self.start.get_or_insert(at.workbook);
        let key = base_key(bytes);
        if let Err(reason) = self.store.keep_base(&key, bytes) {
            return self.fail(reason);
        }
        let before = self.books.remove(&at.workbook);
        self.begin(Base::File { name: name.into(), bytes: bytes.len() as u64, key: key.clone() }, at, true);
        let Some(book) = self.books.get_mut(&at.workbook) else { return };
        book.steps = true;
        let Some(before) = before else { return };
        if !before.drafts.is_empty() {
            self.drafts(before.drafts, at);
        }
        if let Some((_, old)) = before.file.filter(|(_, old)| *old != key) {
            self.drop_unused_base(&old);
        }
        // Without the steps that the copy holds.
        self.compact();
    }

    fn drop_unused_base(&self, key: &str) {
        if !self.books.values().any(|book| book.file.as_ref().is_some_and(|(_, used)| used == key))
            && !keys(self.store.text(Slot::Recovered).as_deref()).contains(key)
        {
            self.store.drop_base(key);
        }
    }

    /// The workbook closed: nothing of it is recovered from here on.
    fn closed(&mut self, id: WorkbookId) {
        let Some(book) = self.books.remove(&id) else { return };
        self.on = self.on.filter(|on| *on != id);
        if self.failed.is_none() && let Some(line) = Self::line(&Record::Closed(id)) {
            self.write(&format!("{line}\n"));
        }
        if let Some((_, key)) = book.file {
            self.drop_unused_base(&key);
        }
    }

    /// These workbooks are open. The ones that were and are not any more have closed.
    pub fn open_now(&mut self, open: impl IntoIterator<Item = WorkbookId>) {
        let open: BTreeSet<_> = open.into_iter().collect();
        for id in std::mem::replace(&mut self.open, open.clone()).difference(&open) {
            self.closed(*id);
        }
    }

    /// The journal continues the one that a recovery wrote in the store.
    pub fn adopt(&mut self) {
        let text = self.store.text(Slot::Current).unwrap_or_default();
        self.failed = None;
        self.lines = text.lines().count();
        self.state_records = 0;
        self.selection = None;
        let sections = sections(&text);
        self.on = sections.last().map(|section| section.opened.workbook);
        self.books = sections.into_iter().map(|section| {
            let file = match section.base {
                Base::Blank => None,
                Base::File { name, key, .. } => Some((name, key)),
            };
            (section.opened.workbook, Book { file, drafts: section.drafts, steps: section.changed || !section.entries.is_empty() })
        }).collect();
    }

    /// Writes the journal again without its obsolete records.
    fn compact(&mut self) {
        self.state_records = 0;
        let Some(text) = self.store.text(Slot::Current) else {
            return;
        };
        let compacted: String = sections(&text).iter().map(|section| section.records()).collect();
        // The append already succeeded, so recovery can use the old text if replacement fails.
        if !compacted.is_empty()
            && compacted.len() < text.len()
            && self.store.set_text(Slot::Current, Some(&compacted)).is_ok()
        {
            self.lines = compacted.lines().count();
            // The workbook of the last record comes last, unless it has closed.
            self.on = sections(&compacted).last().map(|section| section.opened.workbook);
        }
    }

    fn append(&mut self, record: &Record, at: Stamp) {
        if self.failed.is_some() {
            return;
        }
        let id = at.workbook;
        if !self.books.contains_key(&id) {
            // Nobody opened it: the steps are on the blank workbook the session began with. What a macro made or
            // opened cannot be opened again.
            if *self.start.get_or_insert(id) != id {
                return;
            }
            let blank = Stamp { model: calc_skin::Revision(0), view: calc_skin::Revision(0), calc: calc_skin::CalcGeneration(0), ..at };
            self.begin(Base::Blank, blank, false);
            if self.failed.is_some() {
                return;
            }
        }
        let on = (self.on != Some(id)).then_some(Record::On(id));
        let selection = self.selection.take().filter(|(of, _)| *of == id)
            .map(|(_, selection)| Record::Selection(Box::new(selection)));
        self.state_records += usize::from(selection.is_some()) + usize::from(matches!(record, Record::Drafts(_)));
        let mut text = String::new();
        for record in on.iter().chain(&selection).chain([record]) {
            let Some(line) = Self::line(record) else { return };
            text.push_str(&line);
            text.push('\n');
        }
        self.on = Some(id);
        if let Some(book) = self.books.get_mut(&id) {
            book.steps |= matches!(record, Record::Entry(_));
        }
        if self.write(&text) && self.state_records >= STATE_RECORDS_BEFORE_COMPACTION {
            self.compact();
        }
    }

    /// The workbook accepted a batch.
    pub fn committed(&mut self, batch: &Batch, after: Stamp) {
        self.append(&Record::Entry(Entry { step: Step::Commit(batch.clone()), after }), after);
    }

    /// The workbook accepted an operation.
    pub fn ran(&mut self, operation: &Operation, after: Stamp) {
        if let Operation::CloseWorkbook { workbook } = operation {
            // With the only one closed, an empty one takes its place, as when the session began.
            if !self.open.contains(&after.workbook) && !self.books.contains_key(&after.workbook) {
                self.start = Some(after.workbook);
            }
            return self.closed(*workbook);
        }
        let step = match operation.replays() {
            Some(true) => Step::Run(operation.clone()),
            Some(false) => Step::Unreplayable { what: operation_label(operation).into() },
            None => return,
        };
        self.append(&Record::Entry(Entry { step, after }), after);
    }

    /// The drafts of the workbook on show changed: the active one and the held ones.
    pub fn drafts(&mut self, drafts: Vec<Draft>, at: Stamp) {
        if self.books.get(&at.workbook).map_or(&[][..], |book| &book.drafts) != drafts {
            self.append(&Record::Drafts(drafts.clone()), at);
            if let Some(book) = self.books.get_mut(&at.workbook) {
                book.drafts = drafts;
            }
        }
    }

    /// The selection moved in this workbook. It is written with the next step or draft.
    pub fn selected(&mut self, workbook: WorkbookId, selection: &Selection) {
        self.selection = Some((workbook, selection.clone()));
    }
}

/// What a journal holds of each workbook that is open at its end. The one of the last record comes last.
fn sections(text: &str) -> Vec<Recovered> {
    let mut open: Vec<Recovered> = Vec::new();
    for line in text.lines() {
        // A line torn by the exit ends the journal: what follows it was never durable.
        let Ok(record) = serde_json::from_str::<Record>(line) else { break };
        if let Record::Opened { schema, base, at, changed, waits } = record {
            if schema != SCHEMA {
                break;
            }
            open.retain(|book| book.opened.workbook != at.workbook);
            open.push(Recovered { base, opened: at, changed, waits, entries: Vec::new(), drafts: Vec::new(), selection: None });
            continue;
        }
        if let Record::On(id) | Record::Closed(id) = record {
            let Some(place) = open.iter().position(|book| book.opened.workbook == id) else { break };
            let book = open.remove(place);
            if matches!(record, Record::On(_)) {
                open.push(book);
            }
            continue;
        }
        let Some(book) = open.last_mut() else { break };
        match record {
            Record::Entry(entry) => book.entries.push(entry),
            Record::Drafts(drafts) => book.drafts = drafts,
            Record::Selection(selection) => book.selection = Some(*selection),
            Record::Opened { .. } | Record::On(_) | Record::Closed(_) => {}
        }
    }
    open
}

fn a1(at: Key) -> String {
    format!("{}{}", calc_skin::address::column_letters(at.3), at.2)
}

fn operation_label(operation: &Operation) -> &'static str {
    match operation {
        Operation::Undo => "Undo",
        Operation::Redo => "Redo",
        Operation::Revert(_) => "Revert",
        Operation::SetMacroSecurity(_) | Operation::SetMacroCodeAccess(_) => "Macro security",
        Operation::EnableFileMacros { .. } | Operation::SetWorkbookMacros { .. } => "Enable file macros",
        Operation::SetWindowsCompatibility { .. } => "Windows compatibility",
        Operation::SwitchWorkbook { .. } => "Switch Windows",
        Operation::CloseWorkbook { .. } => "Close",
        Operation::RunMacro { .. } => "Macro run",
        Operation::PressMacroKey { .. } => "Macro",
        Operation::ControlInput { .. } | Operation::UseObject { .. } => "Control",
        Operation::RestoreCheckpoint { .. } => "Restore workbook",
        Operation::Propose(_) => "Proposal",
        Operation::Decide { .. } => "Proposal decision",
        Operation::Say { .. } => "Chat",
        Operation::AdmitAgent { .. } => "Agent connection",
        Operation::SetAgentRules { .. } => "What an agent may read",
        Operation::CloseAgentPage => "Close the agent's page",
        Operation::TryOn { .. } => "Try on",
        Operation::Calculate { .. }
        | Operation::CalculateFull
        | Operation::CalculateRebuild
        | Operation::CalculateObserved => "Calculate",
        Operation::SetCalculation(_) => "Calculation options",
        Operation::SetProcessor(_) => "Processor",
        Operation::SetExcelVersion(_) => "Excel version",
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
        Operation::PasteCut { .. } => "Paste",
        Operation::Protect { .. } => "Protection",
        Operation::Unprotect { .. } => "Unprotect",
        Operation::CheckStructurePassword { .. } => "Password",
        Operation::ChangeEditRange { .. } => "Allow Edit Ranges",
        Operation::UnlockRange { .. } => "Unlock Range",
        Operation::WroteCopy { .. } => "Clipboard",
        Operation::ClearCopyMark { .. } => "Clear copy mark",
        Operation::Addin(_) => "Add-ins",
        Operation::PinBaseline { .. } => "Baseline",
    }
}

/// What a journal holds, read back after an abnormal exit: the workbooks that changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Recovery {
    /// The one that was worked on last comes last.
    pub books: Vec<Recovered>,
}

impl Recovery {
    /// Reads a journal. `None` when it holds nothing to recover: no journal, another schema,
    /// or workbooks that were opened and never changed.
    pub fn read(text: &str) -> Option<Self> {
        let mut books = sections(text);
        books.iter_mut().for_each(|book| book.drafts.retain(|draft| !draft.text.is_empty()));
        // A calculation or a copy alone leaves nothing to restore.
        books.retain(|book| book.changed || book.committed() > 0 || !book.drafts.is_empty());
        (!books.is_empty()).then_some(Self { books })
    }

    /// The names of the workbook bytes to restore it from.
    fn keys(&self) -> BTreeSet<String> {
        self.books.iter().filter_map(|book| match &book.base {
            Base::File { key, .. } => Some(key.clone()),
            Base::Blank => None,
        }).collect()
    }

    /// Whether a restore could not open its workbooks.
    pub fn waits(&self) -> bool {
        self.books.iter().any(|book| book.waits)
    }

    pub fn committed(&self) -> usize {
        self.books.iter().map(Recovered::committed).sum()
    }

    pub fn drafts(&self) -> usize {
        self.books.iter().map(|book| book.drafts.len()).sum()
    }

    /// The recovery bar's text, as the design book words it.
    pub fn summary(&self) -> String {
        let plural = |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
        let kept = match self.books.iter().filter(|book| book.changed).count() {
            0 => String::new(),
            _ if self.books.len() == 1 => "a copy with the changes until then, ".into(),
            copies => plural(copies, "copy with the changes until then, ", "copies with the changes until then, "),
        };
        let counts = format!(
            "{kept}{}, {}",
            plural(self.committed(), "committed change", "committed changes"),
            plural(self.drafts(), "held draft", "held drafts"),
        );
        match self.books.len() {
            1 => match &self.books[0].base {
                Base::Blank => format!("Unsaved edits recovered ({counts})"),
                Base::File { name, .. } => format!("Unsaved edits recovered in {name} ({counts})"),
            },
            several => format!("Unsaved edits recovered in {several} workbooks ({counts})"),
        }
    }

    /// One line per entry and draft, for Inspect diff. With several workbooks each line names its own.
    pub fn lines(&self) -> Vec<String> {
        let named = |book: &Recovered, line: String| match self.books.len() {
            1 => line,
            _ => format!("{}: {line}", book.name()),
        };
        self.books.iter().flat_map(|book| book.lines().into_iter().map(move |line| named(book, line))).collect()
    }

    /// The highest command serial the journal used, so new commands continue after it.
    pub fn last_command(&self) -> u64 {
        self.books.iter().map(Recovered::last_command).max().unwrap_or(0)
    }
}

/// What a journal holds of one workbook.
#[derive(Clone, Debug, PartialEq)]
pub struct Recovered {
    pub base: Base,
    /// The stamp of the workbook when the journal began.
    pub opened: Stamp,
    /// The base is a copy with changes of its own; see [`Writer::kept`].
    pub changed: bool,
    /// A restore could not open it, and newer work does not take its place.
    pub waits: bool,
    pub entries: Vec<Entry>,
    pub drafts: Vec<Draft>,
    pub selection: Option<Selection>,
}

impl Recovered {
    pub fn name(&self) -> &str {
        match &self.base {
            Base::Blank => "Book1",
            Base::File { name, .. } => name,
        }
    }

    /// Its journal records, one on each line.
    fn records(&self) -> String {
        let records = [Record::Opened { schema: SCHEMA, base: self.base.clone(), at: self.opened, changed: self.changed, waits: self.waits }].into_iter()
            .chain(self.entries.iter().cloned().map(Record::Entry))
            .chain(self.selection.clone().map(|selection| Record::Selection(Box::new(selection))))
            .chain((!self.drafts.is_empty()).then(|| Record::Drafts(self.drafts.clone())));
        records.filter_map(|record| Some(serde_json::to_string(&record).ok()? + "\n")).collect()
    }

    /// The committed changes that count for the person: every entry that changed the workbook.
    pub fn committed(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| !matches!(entry.step, Step::Run(Operation::CopyCells { .. } | Operation::CopyAreas { .. } | Operation::CopyObjects { .. } | Operation::TakeMarkedCopy { .. } | Operation::Calculate { .. }
                | Operation::CalculateFull | Operation::CalculateRebuild | Operation::CalculateObserved)))
            .count()
    }

    /// One line per entry and draft, for Inspect diff.
    pub fn lines(&self) -> Vec<String> {
        let copy = self.changed.then(|| "The changes until DNA Calc kept a copy, those of macros among them".to_owned());
        let mut lines: Vec<String> = copy.into_iter().chain(self.entries.iter().map(|entry| match &entry.step {
            Step::Commit(batch) => batch.label.clone().unwrap_or_else(|| match batch.changes.as_slice() {
                [Change::Model(ModelChange::Enter { at, text, .. })] => {
                    format!("Enter {} at {}", text, a1(*at))
                }
                changes => format!("{} workbook changes", changes.len()),
            }),
            Step::Run(operation) => operation_label(operation).into(),
            Step::Unreplayable { what } => format!("{what} (cannot be replayed)"),
        })).collect();
        lines.extend(self.drafts.iter().map(|draft| {
            format!("Draft at {}: {}", a1(draft.at), draft.text)
        }));
        lines
    }

    /// The steps to send to a workbook freshly opened as `now`, in order. The workbook's new
    /// identity replaces the one the steps were recorded against, and a step's check against
    /// the selection sequence is dropped: the selection is not replayed. The revisions count from
    /// the one that the workbook had as it opened: a macro can have changed it before.
    pub fn plan(&self, now: Stamp) -> Vec<Planned> {
        let rebase = |workbook: WorkbookId| if workbook == self.opened.workbook { now.workbook } else { workbook };
        let from_now = |at: Revision, opened: Revision, now: Revision| Revision(at.0.saturating_sub(opened.0) + now.0);
        let model = |at: Revision| from_now(at, self.opened.model, now.model);
        let view = |at: Revision| from_now(at, self.opened.view, now.view);
        let mut plan = Vec::new();
        for entry in &self.entries {
            let step = match entry.step.clone() {
                Step::Commit(mut batch) => {
                    batch.workbook = batch.workbook.map(rebase);
                    batch.base = batch.base.map(model);
                    batch.selection_seq = None;
                    for change in &mut batch.changes {
                        if let Change::Model(
                            ModelChange::MoveSpillCell { expected, .. } | ModelChange::RefreshPivot { expected, .. },
                        ) = change
                        {
                            expected.workbook = rebase(expected.workbook);
                            expected.model = model(expected.model);
                        }
                    }
                    Step::Commit(batch)
                }
                Step::Run(mut operation) => {
                    // Whoever marked the cells is not there in a recovered workbook: the page copies them itself.
                    if let Operation::TakeMarkedCopy { workbook, copy, from, .. } = operation {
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
                after: Stamp {
                    workbook: rebase(entry.after.workbook),
                    model: model(entry.after.model),
                    view: view(entry.after.view),
                    ..entry.after
                },
            });
        }
        plan
    }

    /// What the journal of the restored session holds of it: the first `replayed` steps as they
    /// were sent to the workbook opened as `now`, then the drafts. A later recovery reads this one.
    pub fn rewritten(&self, now: Stamp, replayed: usize) -> String {
        let steps = self.plan(now).into_iter().take(replayed);
        let entries = steps.map(|planned| Entry { step: planned.step, after: planned.after }).collect();
        let selection = None;
        Self { base: self.base.clone(), opened: now, changed: self.changed, waits: false, entries, drafts: self.drafts.clone(), selection }.records()
    }

    /// Its journal as it was, for a workbook that could not be restored.
    pub fn unchanged(&self) -> String {
        self.records()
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
    Exact { copies: usize, committed: usize, drafts: usize },
    /// The replay stopped: the workbook holds the first `replayed` steps and no more.
    Stopped { replayed: usize, of: usize, why: String },
}

impl Outcome {
    pub fn text(&self) -> String {
        let count = |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
        match self {
            Outcome::Exact { copies, committed, drafts } => format!(
                "Restored {}{} and {}.",
                if *copies == 0 { String::new() } else { count(*copies, "kept copy, ", "kept copies, ") },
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
#[allow(non_snake_case)]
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

    /// The one workbook that a journal holds changes of.
    fn only(text: &str) -> Option<Recovered> {
        let mut recovery = Recovery::read(text)?;
        assert_eq!(recovery.books.len(), 1);
        recovery.books.pop()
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
        writer.selected(WorkbookId(1), &selection);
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
        let recovered = only(&text).unwrap();
        assert_eq!(recovered.base, Base::Blank);
        assert_eq!(recovered.opened, Stamp { calc: CalcGeneration(0), ..stamp(1, 0) });
        assert_eq!(recovered.entries.len(), 4);
        assert_eq!(recovered.committed(), 3, "Copy is replayed and is not a change to count");
        assert_eq!(recovered.drafts, vec![Draft { at, text: "=SUM(".into(), wrap_on_commit: false, over: false, copied_value: None }]);
        assert_eq!(recovered.selection, Some(selection));
        let summary = |text: &str| Recovery::read(text).unwrap().summary();
        assert_eq!(summary(&text), "Unsaved edits recovered (3 committed changes, 1 held draft)");
        assert_eq!(recovered.lines(), ["Enter 5 at B2", "Copy", "Enter =B2*2 at B3", "Undo", "Draft at B2: =SUM("]);
        assert_eq!(recovered.last_command(), 2);
        // A draft alone is worth recovering; a draft emptied again is not.
        let store = Rc::new(MemoryStore::default());
        let mut writer = Writer::new(store.clone());
        let draft = Draft { at, text: "North\nSouth".into(), wrap_on_commit: true, over: false, copied_value: None };
        writer.drafts(vec![draft.clone()], stamp(1, 0));
        let recovered = only(&current(&store)).unwrap();
        assert_eq!(summary(&current(&store)), "Unsaved edits recovered (0 committed changes, 1 held draft)");
        assert_eq!(recovered.drafts, vec![draft]);
        writer.drafts(Vec::new(), stamp(1, 0));
        assert_eq!(only(&current(&store)), None);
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
            writer.selected(WorkbookId(1), &Selection {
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
        let recovered = only(&text).unwrap();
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
        writer.opened("Budget.xlsx", &[1, 2, 3], stamp(4, 0), false);
        assert_eq!(only(&current(&store)), None, "an opened, unchanged workbook has nothing to recover");
        writer.ran(&Operation::CalculateFull, stamp(4, 0));
        assert_eq!(only(&current(&store)), None, "a calculation changes nothing that is kept (dc-ipxn1)");
        writer.opened("Budget.xlsx", &[1, 2, 3], stamp(4, 0), false);
        writer.committed(&enter(1, 4, 0, at, "5"), stamp(4, 1));
        writer.ran(&Operation::ToggleGridlines { workbook: WorkbookId(4), sheet: Sheet(0, 1) }, stamp(4, 1));
        writer.ran(&Operation::RunMacro { approval: 7 }, stamp(4, 2));
        let recovered = only(&current(&store)).unwrap();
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
        let text = recovered.rewritten(stamp(2, 0), 2);
        assert_eq!(text.lines().count(), 3);
        let again = only(&text).unwrap();
        assert_eq!((again.opened, again.entries.len()), (stamp(2, 0), 2));
        assert_eq!(again.plan(stamp(7, 0))[0].after, stamp(7, 1));
        // A macro had changed the workbook twice before the person's window opened on it.
        writer.opened("Changed.xlsx", &[4], stamp(9, 2), false);
        writer.committed(&enter(1, 9, 2, at, "5"), stamp(9, 3));
        let plan = only(&current(&store)).unwrap().plan(stamp(2, 0));
        let Step::Commit(batch) = &plan[0].step else { panic!("a commit") };
        assert_eq!((batch.base, plan[0].after.model), (Some(Revision(0)), Revision(1)));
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
        assert_eq!(only(torn).unwrap().entries.len(), 1, "the torn record alone is lost");
        assert_eq!(only("{\"Opened\":{\"schema\":99"), None);
        assert_eq!(only(""), None);
        store.full.set(true);
        writer.committed(&enter(3, 1, 2, at, "7"), stamp(1, 3));
        writer.committed(&enter(4, 1, 3, at, "8"), stamp(1, 4));
        assert_eq!(writer.failure(), Some("The store is full"));
        assert_eq!(only(&current(&store)).unwrap().entries.len(), 2);
        assert_eq!(Outcome::Exact { copies: 0, committed: 2, drafts: 1 }.text(), "Restored 2 committed changes and 1 held draft.");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_new_session_sets_the_last_journal_aside_and_keeps_only_bytes_still_named() {
        let store = Rc::new(MemoryStore::default());
        let at = Key(0, 1, 1, 1);
        assert_eq!(park(store.as_ref()), None);
        // A session on a file ends abnormally with one change.
        let mut first = Writer::new(store.clone());
        first.opened("Budget.xlsx", b"budget", stamp(2, 0), false);
        first.committed(&enter(1, 2, 0, at, "5"), stamp(2, 1));
        let recovered = park(store.as_ref()).unwrap();
        assert_eq!(recovered.books[0].entries.len(), 1);
        assert_eq!(store.text(Slot::Current), None);
        assert!(store.text(Slot::Recovered).is_some());
        // The next session ignores the offer, opens another file and changes nothing: its
        // bytes go, the offer and its bytes stay.
        let mut second = Writer::new(store.clone());
        second.opened("Other.xlsx", b"other", stamp(2, 0), false);
        assert_eq!(store.bases().len(), 2);
        assert_eq!(park(store.as_ref()), Some(recovered.clone()));
        assert_eq!(store.bases(), vec![base_key(b"budget")]);
        // Newer lost work replaces an offer that was never decided.
        let mut third = Writer::new(store.clone());
        third.committed(&enter(1, 1, 0, at, "9"), stamp(1, 1));
        let newer = park(store.as_ref()).unwrap();
        assert_eq!(newer.books[0].base, Base::Blank);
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
            writer.opened("Book.xlsx", bytes, stamp(1, 0), false);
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

    /// Steps go to the workbook they were made in, in whatever order the person worked. What closed is forgotten with its
    /// bytes, and what a macro made is left out.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_o1yy3__one_journal_keeps_the_changes_of_several_open_workbooks() {
        let store = Rc::new(MemoryStore::default());
        let mut writer = Writer::new(store.clone());
        let at = Key(0, 1, 1, 1);
        let draft = |text: &str| Draft { at, text: text.into(), wrap_on_commit: false, over: false, copied_value: None };
        writer.shows(WorkbookId(1));
        writer.committed(&enter(1, 1, 0, at, "blank"), stamp(1, 1));
        writer.opened("Sales.xlsx", b"sales", stamp(2, 0), true);
        writer.open_now([WorkbookId(1), WorkbookId(2)]);
        writer.committed(&enter(2, 2, 0, at, "5"), stamp(2, 1));
        writer.drafts(vec![draft("=SU")], stamp(2, 1));
        writer.opened("Costs.xlsx", b"costs", stamp(3, 0), true);
        writer.committed(&enter(3, 3, 0, at, "7"), stamp(3, 1));
        writer.committed(&enter(4, 9, 0, at, "made by a macro"), stamp(9, 1));
        writer.committed(&enter(5, 1, 1, at, "again"), stamp(1, 2));
        writer.committed(&enter(6, 2, 1, at, "6"), stamp(2, 2));
        let read = |store: &MemoryStore| Recovery::read(&current(store)).unwrap();
        let held = |recovery: &Recovery| -> Vec<_> {
            recovery.books.iter().map(|book| (book.name().to_owned(), book.entries.len(), book.drafts.len())).collect()
        };
        let all = [("Costs.xlsx".to_owned(), 1, 0), ("Book1".into(), 2, 0), ("Sales.xlsx".into(), 2, 1)];
        assert_eq!(held(&read(&store)), all, "the one of the last change comes last");
        assert_eq!(read(&store).summary(), "Unsaved edits recovered in 3 workbooks (5 committed changes, 1 held draft)");
        assert_eq!(read(&store).lines()[0], "Costs.xlsx: Enter 7 at A1");
        writer.compact();
        assert_eq!(held(&read(&store)), all);
        assert_eq!([1, 2, 3, 9].map(|id| writer.covers(WorkbookId(id))), [true, true, true, false]);
        writer.committed(&enter(7, 2, 2, at, "8"), stamp(2, 3));
        assert_eq!(read(&store).books[2].entries.len(), 3);

        // The restored session goes on in the journal that the recovery wrote.
        writer.adopt();
        writer.drafts(vec![draft("=SU")], stamp(2, 3));
        writer.committed(&enter(8, 3, 1, at, "9"), stamp(3, 2));
        assert_eq!(held(&read(&store)), [("Book1".into(), 2, 0), ("Sales.xlsx".into(), 3, 1), ("Costs.xlsx".into(), 2, 0)]);

        writer.ran(&Operation::CloseWorkbook { workbook: WorkbookId(2) }, stamp(3, 2));
        assert_eq!(store.bases(), [base_key(b"costs")]);
        writer.open_now([WorkbookId(1)]);
        assert_eq!(held(&read(&store)).len(), 2, "one that was never known as open has not closed");
        writer.open_now([WorkbookId(1), WorkbookId(3)]);
        writer.open_now([WorkbookId(3)]);
        assert_eq!(held(&read(&store)), [("Costs.xlsx".to_owned(), 2, 0)]);
        // An empty workbook is there once the last one is closed.
        writer.ran(&Operation::CloseWorkbook { workbook: WorkbookId(3) }, stamp(5, 0));
        writer.committed(&enter(9, 5, 0, at, "new"), stamp(5, 1));
        assert_eq!(held(&read(&store)), [("Book1".to_owned(), 1, 0)]);
        writer.ran(&Operation::CloseWorkbook { workbook: WorkbookId(5) }, stamp(6, 0));
        writer.opened("costs.xlsx", b"costs", stamp(3, 0), true);
        writer.committed(&enter(10, 3, 0, at, "3"), stamp(3, 1));
        writer.opened("costs.xlsx", b"costs again", stamp(4, 0), true);
        assert_eq!(Recovery::read(&current(&store)), None, "read again without changes");
        assert_eq!(store.bases(), [base_key(b"costs again")]);
    }
}
