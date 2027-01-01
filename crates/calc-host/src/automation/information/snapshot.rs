//! What a calculation carries of the workbook and the program, so that the information functions can be asked from its
//! formulas while the workbook's own state is being calculated.
use super::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

/// The workbook without its calculation, with what the program around it shows. It is taken only for a workbook that
/// add-ins or macros gave functions, since no other formula can ask.
#[derive(Debug)]
pub(crate) struct Snapshot {
    loaded: calc_doc::LoadedWorkbook,
    model: Arc<ModelRoot>,
    options: crate::HostOptions,
    clock: Option<f64>,
    axis_edits: Vec<calc_doc_model::AxisEdit>,
    file: Option<calc_fml::WorkbookFile>,
    application: Option<calc_fml::ApplicationFacts>,
    views: BTreeMap<SheetId, crate::state::SheetViewOverride>,
    sheet_protection: BTreeMap<SheetId, Option<crate::sheet_protection::HeldProtection>>,
    book_protection: Option<Option<calc_doc::BookProtection>>,
    display_objects: Option<calc_doc::DisplayObjects>,
    properties: Option<Arc<calc_doc::DocumentProperties>>,
    active_x: Arc<calc_doc::ActiveXChanges>,
    /// The cells that arrays fill beyond their formulas.
    spills: Vec<GridArea>,
    program: ProgramView,
}

thread_local! {
    /// The workbook of the snapshot that this thread was last asked about.
    static BUILT: RefCell<Option<(Weak<Snapshot>, HostState)>> = const { RefCell::new(None) };
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        // The workbook built from it goes too. Another thread's goes when that thread is next asked.
        let own = std::ptr::from_ref(self);
        let _ = BUILT.try_with(|built| {
            let Ok(mut built) = built.try_borrow_mut() else { return };
            let gone = built.take_if(|(from, _)| std::ptr::eq(from.as_ptr(), own));
            drop(built);
            drop(gone);
        });
    }
}

impl Snapshot {
    /// The snapshot of `host` as it is now: `last` when that still is it.
    pub(crate) fn of(host: &HostState, last: Option<&Arc<Snapshot>>) -> Option<Arc<Snapshot>> {
        if !host.functions.asks_workbook() {
            return None;
        }
        let program = ProgramView::of(host);
        let spills: Vec<_> = host.engine.spills().chain(host.engine.cached_arrays()).map(|spill| spill.area()).collect();
        let views = host.overrides();
        let views = views.borrow();
        if let Some(last) = last
            && Arc::ptr_eq(&last.model, host.model())
            && Arc::ptr_eq(&last.loaded.shared_sheets(), &host.loaded().shared_sheets())
            && last.options == host.options
            && last.clock == host.clock
            && last.axis_edits == host.axis_edits
            && last.file == host.file
            && last.application == host.application
            && last.views == *views
            && last.sheet_protection == host.sheet_protection_saves
            && last.book_protection == host.book_protection
            && last.display_objects == host.display_objects
            && last.properties.as_ref().map(Arc::as_ptr) == host.document_properties.as_ref().map(Arc::as_ptr)
            && Arc::ptr_eq(&last.active_x, &host.active_x)
            && last.spills == spills
            && last.program == program
        {
            return Some(Arc::clone(last));
        }
        Some(Arc::new(Snapshot {
            loaded: host.loaded().clone(),
            model: Arc::clone(host.model()),
            options: host.options.clone(),
            clock: host.clock,
            axis_edits: host.axis_edits.clone(),
            file: host.file.clone(),
            application: host.application.clone(),
            views: views.clone(),
            sheet_protection: host.sheet_protection_saves.clone(),
            book_protection: host.book_protection.clone(),
            display_objects: host.display_objects,
            properties: host.document_properties.clone(),
            active_x: Arc::clone(&host.active_x),
            spills,
            program,
        }))
    }

    /// The workbook as the information functions read it. Its engine knows no cell: they ask it for no value.
    fn build(&self) -> HostState {
        let nothing = ModelRoot::new(self.model.revision(), Vec::new()).expect("a workbook without sheets has no faults");
        let engine = calc_engine::EngineState::new(&nothing);
        let mut host = HostState::from_parts(self.loaded.clone(), Arc::clone(&self.model), calc_doc_model::value::IdAllocator::new(), engine, self.options.clone());
        host.clock = self.clock;
        host.axis_edits = self.axis_edits.clone();
        host.file = self.file.clone();
        host.application = self.application.clone();
        *host.overrides().borrow_mut() = self.views.clone();
        host.sheet_protection_saves = self.sheet_protection.clone();
        host.book_protection = self.book_protection.clone();
        host.display_objects = self.display_objects;
        host.document_properties = self.properties.clone();
        host.active_x = Arc::clone(&self.active_x);
        host
    }

    /// The answer of an information function in a formula of this workbook.
    pub(crate) fn answer(
        self: &Arc<Self>,
        function: i32,
        operands: &[CalcValue],
        home: Option<SheetId>,
        view: Option<UserView>,
        read: &mut dyn FnMut(CellKey) -> Result<CalcValue, String>,
    ) -> Result<CalcValue, (i32, String)> {
        // It is taken out while it answers, because reading a cell can ask another such question.
        let built = BUILT.with(|built| built.borrow_mut().take());
        let host = match built {
            Some((from, host)) if std::ptr::eq(from.as_ptr(), Arc::as_ptr(self)) => host,
            _ => self.build(),
        };
        let answered = answer(&mut Asking { host: &host, home, view, program: &self.program, spills: &self.spills, read }, function, operands);
        let before = BUILT.with(|built| built.borrow_mut().replace((Arc::downgrade(self), host)));
        drop(before);
        answered
    }
}

impl ProgramView {
    /// The program around a workbook. A workbook that is open in none has what Excel starts with.
    pub(crate) fn of(host: &HostState) -> ProgramView {
        let mut own = ProgramView { saved: Some(host.is_saved()), circular: host.circular_cells().to_vec(), circular_named: host.circular_reported(), ..Default::default() };
        own.xll_functions = host.functions.xll_functions().map(str::to_lowercase).collect();
        let joined = host.open_books.borrow();
        let Some((books, id)) = joined.as_ref() else { return own };
        let Some(runtime) = books.runtime.get().and_then(std::rc::Weak::upgrade) else { return own };
        let id = *id;
        let app = &runtime.app;
        own.r1c1 = app.reference_style.get() == calc_object_model::geometry::ReferenceStyle::R1C1;
        own.user_name = Some(app.user_name.borrow().clone());
        own.default_file_path = app.default_file_path.borrow().clone();
        own.screen_updating = app.screen_updating.get();
        own.mark = match app.clipboard.borrow().as_ref().filter(|clip| clip.marked().is_some()) {
            None => 0,
            Some(clip) => if clip.is_cut() { 3 } else { 2 },
        };
        own.read_only = runtime.is_read_only(id);
        let edits = |sheet: SheetId| host.axis_edits.iter().filter(|edit| edit.sheet() == sheet).count();
        own.advanced_filter = runtime.with_book(id, |book| {
            book.in_place.iter().filter(|(sheet, (counted, _))| edits(**sheet) == *counted).map(|(sheet, _)| *sheet).collect::<BTreeSet<_>>()
        });
        let first = crate::runtime::window_table::WindowId::first(id);
        let shown = crate::runtime::window_table::WindowId { workbook: id, number: runtime.windows.active(id) };
        let selection = runtime.windows.selection_cell(shown);
        if let Ok(selection) = selection.try_borrow()
            && let Some(active) = selection.sheet()
        {
            own.selected_sheets = selection.selected_tabs(active, host.model());
        }
        let mut ids = runtime.held_workbook_ids();
        if !ids.contains(&id) {
            ids.push(id);
        }
        let mut windows = Vec::new();
        for book in ids {
            let full_name = runtime.with_book(book, |state| state.full_name.clone());
            let name = book_name(&full_name).to_owned();
            if book == id && !name.is_empty() {
                own.book = name.clone();
            }
            let addin = runtime.is_addin(book);
            let numbers = runtime.windows.numbers(book);
            for number in &numbers {
                let record = runtime.windows.get(crate::runtime::window_table::WindowId { workbook: book, number: *number }).unwrap_or_default();
                let title = if numbers.len() > 1 { format!("{name}:{number}") } else { name.clone() };
                let active = runtime.workbook_is_active(book) && runtime.windows.active(book) == *number;
                windows.push((!active, WindowView {
                    caption: record.caption.unwrap_or(title),
                    book: name.clone(),
                    addin,
                    own: book == id,
                    number: *number,
                    state: record.state,
                    flags: record.flags,
                }));
            }
            own.books.push((name, addin));
        }
        windows.sort_by_key(|(later, _)| *later);
        own.windows = windows.into_iter().map(|(_, window)| window).collect();
        for ((book, sheet, member), value) in app.kept.borrow().iter() {
            // A worksheet's own settings are not among what these functions tell, but for its page breaks.
            if (*book == 0 && sheet.is_none() || *book == first.workbook)
                && let Ok(value) = calc_object_model::profile::worksheet_function::to_calc(value)
            {
                let member = match sheet {
                    Some(sheet) => format!("{sheet:?} {member}"),
                    None => member.clone(),
                };
                own.kept.insert(member, value);
            }
        }
        own
    }
}
