//! `Workbook.UpdateLink` (dc-3zb90): the workbook a link names is read, from its file or as it is open here, and the cells
//! that this workbook's formulas read of it take the values they have there. See `linked_books.rs`.
use super::*;
use InvokeKind::Method;
use std::rc::Rc;

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// Takes in what the workbooks show that `session` is linked to, and calculates what reads it. Whether anything changed.
fn take_links_in(session: &mut HostSession) -> bool {
    // What its formulas read is known once they are calculated, as they may not be yet when it was only opened.
    let calculated = calculate_to_the_end(session);
    if !session.follow_links() {
        return calculated;
    }
    if session.host().calc_mode() != crate::CalcMode::Manual {
        let calculate = crate::SkinIntent::Calculate { scope: crate::CalcScope::Workbook, selection: crate::EvalSelection::DirtyAndVolatile };
        session.dispatch_from(crate::CommandIngress::Automation, calculate);
        calculate_to_the_end(session);
    }
    true
}

/// Calculates what waits, up to an answer from outside. Whether anything did.
pub(crate) fn calculate_to_the_end(session: &mut HostSession) -> bool {
    let waits = session.has_pending_calculation();
    while session.has_pending_calculation()
        && matches!(session.advance_calculation(), crate::HostProgress::Calculating { .. } | crate::HostProgress::Published(_))
    {}
    waits
}

impl WorkbookAutomation {
    pub(super) fn register_link_values(handlers: &mut Handlers<Self>) {
        handlers.on("Workbook", "UpdateLink", Method, |m, t, c| {
            if c.args.len() > 2 {
                return Err(geometry::bad_count());
            }
            match c.arg(1) {
                AutoValue::Missing | AutoValue::I2(1) | AutoValue::I4(1) | AutoValue::R4(1.0) | AutoValue::R8(1.0) => {}
                _ => return Err(AutoError::not_modelled("Workbook.UpdateLink of another kind of link than to a workbook", "dc-3zb90")),
            }
            let names: Vec<String> = match c.arg(0) {
                AutoValue::Missing => vec![],
                AutoValue::Array(names) => names.values.iter().map(|name| name.as_text().ok_or_else(geometry::type_mismatch)).collect::<Result<_, _>>()?,
                name => vec![name.as_text().ok_or_else(geometry::type_mismatch)?],
            };
            if names.is_empty() {
                m.take_link_values(t, c, &|_| true, None)
            } else {
                names.iter().try_fold(AutoValue::Empty, |_, name| m.take_link_values(t, c, &|path| calc_value::workbook_names_equal(path, name), None))
            }
        });
    }

    /// Takes in the values of the linked workbooks whose path is `wanted`, or of `other` in their place.
    pub(super) fn take_link_values(&self, target: &ObjectRef, call: &Call<'_>, wanted: &dyn Fn(&str) -> bool, other: Option<&str>) -> Reply {
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            session.refresh_links(wanted, other, &|path| self.read_file(path)?.ok()).ok_or_else(refused)?;
            session.set_saved(false);
            self.calculate_volatile(session, call)
        })
    }

    /// Calculates what waits and the volatile formulas, where the workbook calculates by itself.
    pub(super) fn calculate_volatile(&self, session: &mut HostSession, call: &Call<'_>) -> Reply {
        if session.host().calc_mode() == crate::CalcMode::Manual {
            return Ok(AutoValue::Empty);
        }
        let calculate = crate::SkinIntent::Calculate { scope: crate::CalcScope::Workbook, selection: crate::EvalSelection::DirtyAndVolatile };
        let receipt = session.dispatch_from(crate::CommandIngress::Automation, calculate);
        Self::settle(session, receipt.recalc, call)?;
        self.context_changed(session);
        Ok(AutoValue::Empty)
    }

    /// Takes in what the open workbooks show that this one is linked to, before a macro looks at this one.
    pub(super) fn follow_open_links(&self, call: &Call<'_>) {
        if self.links_behind() {
            // Where the workbook cannot be written now, as while it calculates, the next call finds it still behind.
            let _ = self.with_write(|session| {
                if session.follow_links() { self.calculate_volatile(session, call) } else { Ok(AutoValue::Empty) }
            });
        }
    }

    /// The same before a program looks at this workbook without the object model. Its formulas are calculated then.
    pub fn follow_open_workbooks(&self) {
        if self.links_behind() {
            let _ = self.with_write(|session| {
                take_links_in(session);
                Ok(AutoValue::Empty)
            });
        }
    }

    /// Whether an open workbook that this one is linked to changed since this one took its values in. The workbooks between
    /// the two have taken them in then.
    fn links_behind(&self) -> bool {
        let Ok(own) = self.workbook_identity() else { return false };
        if !self.runtime().open_providers.has_links(own) {
            return false;
        }
        // Not while a worksheet function runs: nothing can be taken in then.
        if !self.with_access(|access| Ok(matches!(access, Access::Session(..)))).is_ok_and(|open| open) {
            return false;
        }
        self.follow_links_beside(own);
        self.with_access(|access| Ok(matches!(access, Access::Session(session, _) if session.links_behind()))).unwrap_or(false)
    }

    /// The same for the other open workbooks: a link of workbook `own` can go through them, and through more than one.
    fn follow_links_beside(&self, own: u64) {
        let runtime = self.runtime();
        // A macro asks at each of its calls, and each workbook looks at all others: once is enough until one changes.
        let states = || -> Option<Vec<crate::open_books::BookState>> {
            let state = |session: &HostSession| (session.file_full_name().to_owned(), session.host().revision(), session.host().engine.result_view());
            runtime.open_beside(None).iter().map(|book| book.look(state).map(|(name, revision, results)| (book.id, name, revision, results))).collect()
        };
        let now = states();
        if now.is_some() && runtime.open_providers.settled.borrow().as_ref().is_some_and(|(of, then)| *of == own && Some(then) == now.as_ref()) {
            return;
        }
        let mut linked = runtime.open_beside(Some(own));
        linked.retain(|book| runtime.open_providers.has_links(book.id));
        // Each round takes a value one workbook further. Those that read each other end with the last round.
        for _ in 0..linked.len() {
            let mut any = false;
            for book in &linked {
                // One that is calculating now is left alone; a later call finds it still behind.
                if book.look(HostSession::links_behind) == Some(true) {
                    any |= book.change(take_links_in) == Some(true);
                }
            }
            if !any {
                break;
            }
        }
        let behind = linked.iter().any(|book| book.look(HostSession::links_behind) != Some(false));
        *runtime.open_providers.settled.borrow_mut() = if behind { None } else { states().map(|now| (own, now)) };
    }

    /// Runs `enter` with the files that this macro may read at hand, for the workbooks its formulas name.
    pub(super) fn with_linked_files<T>(&self, enter: impl FnOnce() -> T) -> T {
        let host = self.host.clone();
        crate::linked_books::with_file_reader(Rc::new(move |path: &str| host.workbook_files()?.read(path)?.ok()), enter)
    }
}
