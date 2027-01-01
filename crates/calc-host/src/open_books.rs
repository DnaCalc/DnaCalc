//! What the workbooks open in one runtime publish to each other: their number of worksheets, and (dc-snz.9)
//! each workbook's own VBA project, under the workbook's full name. A workbook-qualified call names its provider by
//! the path its link saved (`[1]!OtherFunc(2)` with a link to `file:///C:\...\provider.xlsm`);
//! Excel ran it with provider.xlsm open at that path, gave #NAME? with it closed, and gave #NAME?
//! for a file of the same name open elsewhere (VBA_UDF_NAMES_IN_FILES.md section 2).
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// A workbook, its name and its state. While it keeps them, no other workbook has anything to take in from it.
pub(crate) type BookState = (u64, String, crate::AuthoredRevision, calc_engine::contract::ReadViewId);

/// The runtime's register of open workbooks' projects. Each member reads it when it next
/// calculates ([`crate::HostState`] keeps the generation it last applied).
#[derive(Debug, Default)]
pub(crate) struct OpenProviders {
    generation: Cell<u64>,
    /// The application whose workbooks these are.
    pub(crate) runtime: std::cell::OnceCell<std::rc::Weak<crate::automation::HostRuntime>>,
    books: RefCell<BTreeMap<u64, (String, calc_fml::CallableTable)>>,
    /// The open workbooks that have links to others.
    linked: RefCell<std::collections::BTreeSet<u64>>,
    /// Every open workbook as it was when all those but the first number had taken in what they are linked to.
    pub(crate) settled: RefCell<Option<(u64, Vec<BookState>)>>,
    /// Each open workbook's number of worksheets, which INFO("numfile") adds up.
    worksheets: RefCell<BTreeMap<u64, u32>>,
}

impl OpenProviders {
    /// Publish workbook `book`'s project under `full_name` (`None`: it publishes nothing).
    pub(crate) fn publish(&self, book: u64, full_name: &str, project: Option<&calc_fml::CallableTable>) {
        let mut books = self.books.borrow_mut();
        let changed = match project {
            Some(project) => books
                .insert(book, (full_name.to_owned(), project.clone()))
                .is_none_or(|(name, held)| name != full_name || held.identity() != project.identity()),
            None => books.remove(&book).is_some(),
        };
        if changed {
            self.generation.set(self.generation.get() + 1);
        }
    }

    /// Workbook `book` closed: what it published goes with it.
    pub(crate) fn withdraw(&self, book: u64) {
        self.publish(book, "", None);
        self.worksheets.borrow_mut().remove(&book);
        self.linked.borrow_mut().remove(&book);
    }

    /// Workbook `book` has `count` worksheets.
    pub(crate) fn set_worksheets(&self, book: u64, count: u32) {
        self.worksheets.borrow_mut().insert(book, count);
    }

    /// Whether workbook `book` has links to other workbooks.
    pub(crate) fn has_links(&self, book: u64) -> bool {
        self.linked.borrow().contains(&book)
    }

    pub(crate) fn set_links(&self, book: u64, links: bool) {
        let mut linked = self.linked.borrow_mut();
        if links { linked.insert(book); } else { linked.remove(&book); }
    }

    /// The worksheets of the workbooks other than `book`.
    pub(crate) fn other_worksheets(&self, book: u64) -> u32 {
        self.worksheets.borrow().iter().filter(|(id, _)| **id != book).map(|(_, count)| count).sum()
    }

    /// Advances whenever a publication changes.
    pub(crate) fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// The projects the workbooks other than `book` publish, by full name. Of two workbooks
    /// with one full name, the first opened publishes.
    pub(crate) fn others(&self, book: u64) -> BTreeMap<String, calc_fml::CallableTable> {
        let mut others = BTreeMap::new();
        for (id, (name, project)) in self.books.borrow().iter() {
            if *id != book {
                others.entry(name.clone()).or_insert_with(|| project.clone());
            }
        }
        others
    }
}
