//! The add-in set, its RTD client and a workbook session over them, driven as dna-calc-desktop's engine harness drives
//! them (dc-5rwgm): shared by the Excel-DNA RTD test and the Excel-DNA samples run.
#![allow(dead_code)]
use calc_addin_host::{AddinHost, Document, RtdClient, RtdProvider};
use calc_host::{
    CalcMode, HostOptions, HostProgress, HostSession, MemorySource, OpenPolicy, ProjectedValue,
    ProjectionRequest, RtdDisposition, SkinIntent, project,
};
use calc_value::{CalcValue, CellKey, CoreRef, WorksheetErrorCode};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// The add-in set, its RTD client and a workbook session over them, driven as the engine harness drives them.
pub struct Live {
    pub book: HostSession,
    pub rtd: Rc<RtdClient>,
    pub providers: BTreeSet<RtdProvider>,
    pub cells: BTreeSet<CellKey>,
    pub addins: AddinHost,
    /// The cells an add-in's macro set with xlSet (Excel-DNA's CApiApplication Range.Value), in order; each turn
    /// enters them into the workbook after the queued macros ran (dc-vl3jc).
    pub sets: std::rc::Rc<std::cell::RefCell<Vec<(calc_value::ReferenceLike, Option<CalcValue>)>>>,
}

impl Live {
    /// The test add-in of the Excel-DNA Linux build (EXCELDNA_LINUX_BUILD).
    pub fn start() -> Self {
        let dir =
            PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
        Self::load(&dir.join("ExcelDnaTest.xll"))
    }
    /// Loads `library` into a new add-in set and opens a blank workbook over it.
    pub fn load(library: &std::path::Path) -> Self {
        assert!(
            library.exists(),
            "{} is missing: run migration/exceldna-linux/build.sh",
            library.display()
        );
        let document = Document {
            workbook: "Book1",
            active_sheet: Some("Sheet1"),
            sheets: &[],
        };
        let mut addins = AddinHost::new(&document).unwrap();
        addins
            .load_compatibly(library)
            .unwrap_or_else(|e| panic!("{e}: {:?}", addins.native().diagnostics()));
        let rtd = addins.enable_rtd().unwrap();
        let sets = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let queue = sets.clone();
        addins
            .native()
            .set_xl_set_handler(std::rc::Rc::new(move |destination: &calc_value::ReferenceLike, value: Option<&CalcValue>| {
                queue.borrow_mut().push((destination.clone(), value.cloned()));
                Ok(())
            }))
            .unwrap();
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Automatic),
                ..Default::default()
            },
        )
        .unwrap();
        book.set_rtd_connector(rtd.clone());
        // The add-in's C API sees the workbook's one sheet, as the active sheet.
        let sheet = book.host().sheets()[0].id();
        addins.bind_sheet(sheet, "Sheet1");
        book.set_user_functions(addins.callables().unwrap());
        // The providers are the handles the session's table gives the registrations: what each call (and so each RTD
        // declaration) carries.
        let bindings = book.host().user_function_bindings();
        let providers = addins
            .registrations()
            .iter()
            .filter_map(|r| bindings.bind(None, &r.name))
            .collect();
        Self {
            book,
            rtd,
            providers,
            cells: BTreeSet::new(),
            addins,
            sets,
        }
    }
    pub fn at(&self, row: u32, column: u32) -> CellKey {
        CellKey::new(self.book.host().sheets()[0].id(), row, column).unwrap()
    }
    /// Enters a cell. The replaced formula's connections are retired from the session's ledger before the new formula is
    /// calculated (the entry calculates it at once), as OneCalc's harness does; they are disconnected once it has been
    /// calculated (finish_replacement in `turn`), so a topic the new formula still reads can connect first.
    pub fn enter(&mut self, row: u32, column: u32, text: &str) {
        self.enter_only(row, column, text);
        self.turn();
    }
    /// [`Self::enter`] without the owner turn after it.
    pub fn enter_only(&mut self, row: u32, column: u32, text: &str) {
        let at = self.at(row, column);
        for (topic, lease) in self.rtd.begin_replacement(&self.providers, at).unwrap() {
            assert_eq!(self.book.retire_rtd(topic, lease), RtdDisposition::Accepted);
        }
        let receipt = self.book.dispatch(SkinIntent::EnterCell {
            at,
            text: text.into(),
        });
        assert!(receipt.accepted(), "{:?}", receipt.error);
        self.cells.insert(at);
    }
    /// One owner turn: admit the RTD inputs that arrived (one RefreshData batch is one admission), recalculate what
    /// read them, and when calculation is quiet reconcile each cell's declarations so that a topic no formula still
    /// asks for is disconnected at the next idle poll.
    pub fn turn(&mut self) {
        self.try_turn().unwrap_or_else(|why| panic!("{why}"));
    }
    pub fn try_turn(&mut self) -> Result<(), String> {
        // Macros an add-in thread queued (Excel-DNA's QueueAsMacro) run between calculations, as Excel runs them when idle;
        // what they set is entered then.
        if !self.book.has_pending_calculation() {
            self.addins.native().run_queued_macros()?;
            let sets: Vec<_> = self.sets.borrow_mut().drain(..).collect();
            for (destination, value) in sets {
                for area in destination.areas() {
                    for row in area.first().row()..=area.last().row() {
                        for column in area.first().column()..=area.last().column() {
                            let at = CellKey::new(area.sheet(), row, column).map_err(|e| format!("{e:?}"))?;
                            let text = match value.as_ref().map(|v| v.core_ref()) {
                                None | Some(CoreRef::Empty) => String::new(),
                                Some(CoreRef::Number(n)) => n.to_string(),
                                Some(CoreRef::Text(t)) => format!("'{}", String::from_utf16_lossy(t.utf16_code_units())),
                                Some(CoreRef::Logical(b)) => (if b { "TRUE" } else { "FALSE" }).into(),
                                Some(other) => return Err(format!("xlSet of {other:?} is not entered by this harness")),
                            };
                            let receipt = self.book.dispatch(SkinIntent::EnterCell { at, text });
                            if !receipt.accepted() {
                                return Err(format!("xlSet entry refused: {:?}", receipt.error));
                            }
                            self.cells.insert(at);
                        }
                    }
                }
            }
        }
        let evaluating = self.book.has_pending_calculation();
        let inputs = self.addins.poll_rtd(evaluating)?;
        let mut admitted = false;
        for input in inputs {
            match self.book.update_rtd(
                input.topic.clone(),
                input.lease,
                input.sequence,
                input.value.clone(),
            ) {
                RtdDisposition::Duplicate => continue,
                RtdDisposition::Accepted => admitted = true,
                other => panic!("RTD input was not admitted: {other:?}"),
            }
        }
        if admitted {
            self.book.dispatch(SkinIntent::Recalculate);
        }
        while self.book.has_pending_calculation() {
            if let HostProgress::Failed(why) = self.book.advance_calculation() {
                panic!("{why}");
            }
        }
        if !self.rtd.has_pending_inputs() {
            self.reconcile();
        }
        Ok(())
    }
    pub fn reconcile(&self) {
        let page = project(
            self.book.host(),
            &ProjectionRequest {
                cells: self.cells.iter().copied().collect(),
            },
        )
        .unwrap();
        for cell in page.cells() {
            self.rtd
                .finish_replacement(&self.providers, cell.at())
                .unwrap();
            if let ProjectedValue::Calculated { calculation, .. } = cell.value() {
                let stamp = calculation.stamp().expect("a producing stamp");
                let invocations = stamp
                    .reads
                    .invocations
                    .iter()
                    .map(|call| call.runtime)
                    .collect();
                self.rtd
                    .reconcile_evaluation(&self.providers, cell.at(), &invocations)
                    .unwrap();
            }
        }
    }
    pub fn value(&self, row: u32, column: u32) -> Option<CalcValue> {
        let at = self.at(row, column);
        match project(self.book.host(), &ProjectionRequest { cells: vec![at] })
            .unwrap()
            .cells()[0]
            .value()
        {
            ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => {
                Some(value.clone())
            }
            _ => None,
        }
    }
    pub fn number(&self, row: u32, column: u32) -> Option<f64> {
        self.value(row, column).and_then(|v| v.as_number())
    }
    pub fn text(&self, row: u32, column: u32) -> String {
        match self.value(row, column).expect("a value").core_ref() {
            CoreRef::Text(t) => String::from_utf16_lossy(t.utf16_code_units()),
            other => format!("{other:?}"),
        }
    }
    /// Turns until `done` holds; the values each turn showed for (row, column) are recorded.
    pub fn until(
        &mut self,
        what: &str,
        limit: Duration,
        watch: (u32, u32),
        done: impl Fn(&Self) -> bool,
    ) -> Vec<CalcValue> {
        let deadline = Instant::now() + limit;
        let mut seen: Vec<CalcValue> = Vec::new();
        loop {
            self.turn();
            if let Some(value) = self.value(watch.0, watch.1)
                && seen.last() != Some(&value)
            {
                seen.push(value);
            }
            if done(self) {
                return seen;
            }
            assert!(
                Instant::now() < deadline,
                "{what}: not reached in {limit:?}; saw {seen:?}; {:?}",
                self.addins.native().diagnostics()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Turns for `time` (the owner idles: the client disconnects what no formula asks for).
    pub fn idle(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.turn();
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    pub fn close(mut self) {
        self.book
            .set_user_functions(calc_host::CallableTable::new());
        self.addins.close_addins().unwrap();
    }
}

pub fn is_na(value: &Option<CalcValue>) -> bool {
    matches!(
        value.as_ref().map(|v| v.core_ref()),
        Some(CoreRef::Error(WorksheetErrorCode::NA))
    )
}
pub fn is_error(value: &Option<CalcValue>, code: WorksheetErrorCode) -> bool {
    matches!(value.as_ref().map(|v| v.core_ref()), Some(CoreRef::Error(c)) if c == code)
}
