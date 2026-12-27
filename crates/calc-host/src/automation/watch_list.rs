//! `Application.Watches` (dc-3zb90): the cells that Watch Window follows, of every open workbook. Excel 16.0.20729 answered
//! on 27 Dec 2026: the list counts from zero, and one call adds one cell.
use super::*;
use InvokeKind::{Get, Method};
use calc_object_model::ReportItem;

fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn cell_of(target: &ObjectRef) -> Result<(u64, CellKey), AutoError> {
    match &target.key {
        ObjectKey::Report { workbook, sheet, item: ReportItem::Watch(row, column) } => {
            Ok((*workbook, CellKey::new(*sheet, *row, *column).map_err(|_| gone())?))
        }
        _ => Err(geometry::type_mismatch()),
    }
}

fn watch(workbook: u64, at: CellKey) -> Reply {
    let item = ReportItem::Watch(at.row(), at.column());
    Ok(AutoValue::Object(object("Watch", ObjectKey::Report { workbook, sheet: at.sheet(), item })))
}

impl WorkbookAutomation {
    pub(super) fn register_watch_list(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "Watches", Get, |m, t, c| {
            let list = object("Watches", ObjectKey::Application);
            m.with_app_target(t, |_| if c.args.is_empty() { Ok(AutoValue::Object(list.clone())) } else { m.watch_item(&list, c) })
        });
        handlers.on("Watches", "Count", Get, |m, _, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.watched().len() as i32))
        });
        handlers.on("Watches", "Item", Get, Self::watch_item);
        handlers.on("Watches", "_Default", Get, Self::watch_item);
        handlers.on("Watches", "Add", Method, |m, _, c| {
            let [source] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let (workbook, at) = m.watch_source(source)?;
            let area = GridArea::new(at, at).expect("one cell");
            m.change_watches(Some(workbook), |host| crate::watches::change(host, &[area], &[]))?;
            watch(workbook, at)
        });
        handlers.on("Watches", "Delete", Method, |m, _, c| {
            no_args(c)?;
            m.change_watches(None, |host| crate::watches::change(host, &[], &crate::watches::cells(host)))?;
            Ok(AutoValue::Empty)
        });
        handlers.on("Watch", "Source", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, at) = cell_of(t)?;
            let sheet = object("Worksheet", ObjectKey::Worksheet { workbook, sheet: at.sheet() });
            let place = [AutoValue::I4(at.row() as i32), AutoValue::I4(at.column() as i32)];
            let AutoValue::Object(cells) = m.invoke_named(&sheet, "Cells", Get, &[])? else { return Err(gone()) };
            m.invoke_named(&cells, "Item", Get, &place)
        });
        handlers.on("Watch", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let (workbook, at) = cell_of(t)?;
            if !m.watched().contains(&(workbook, at)) {
                return Err(gone());
            }
            m.change_watches(Some(workbook), |host| crate::watches::change(host, &[], &[at]))?;
            Ok(AutoValue::Empty)
        });
    }

    /// The watched cells of the open workbooks.
    fn watched(&self) -> Vec<(u64, CellKey)> {
        self.runtime().open_beside(None).iter()
            .flat_map(|book| book.look(|session| crate::watches::cells(session.host())).unwrap_or_default().into_iter().map(|at| (book.id, at)))
            .collect()
    }

    fn change_watches(
        &self, only: Option<u64>, edits: impl Fn(&crate::HostState) -> Result<Vec<crate::CellEdit>, String>,
    ) -> Result<(), AutoError> {
        for book in self.runtime().open_beside(None).iter().filter(|book| only.is_none_or(|id| id == book.id)) {
            let changed = book.change(|session| {
                let edits = edits(session.host())?;
                if !edits.is_empty() {
                    let receipt = session.execute(crate::SessionCommand::Edit { edits });
                    if let Some(error) = receipt.error {
                        return Err(error.to_string());
                    }
                }
                Ok(())
            });
            changed.unwrap_or_else(|| Err("Application-defined or object-defined error".to_owned())).map_err(|why| AutoError::excel(1004, why))?;
        }
        Ok(())
    }

    fn watch_item(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [index] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let watched = self.watched();
        let found = match index {
            AutoValue::Object(_) => self.watch_source(index).ok().filter(|cell| watched.contains(cell)),
            _ => usize::try_from(geometry::integer(index)?).ok().and_then(|place| watched.get(place).copied()),
        };
        let (workbook, at) = found.ok_or_else(refused)?;
        watch(workbook, at)
    }

    /// The one cell that `Source` says, as a range or as text, which is read on the sheet that the active workbook got first.
    fn watch_source(&self, source: &AutoValue) -> Result<(u64, CellKey), AutoError> {
        let (workbook, area) = match source {
            AutoValue::Object(range) => {
                let sheet = self.invoke_named(range, "Worksheet", Get, &[])?;
                let AutoValue::Object(ObjectRef { key: ObjectKey::Worksheet { workbook, sheet }, .. }) = sheet else { return Err(refused()) };
                // The range may be another workbook's than the one that runs the macro.
                let number = |name| match self.invoke_named(range, name, Get, &[])? {
                    AutoValue::Object(_) => Err(refused()),
                    value => geometry::integer(&value),
                };
                if number("CountLarge")? != 1 {
                    return Err(refused());
                }
                let at = CellKey::new(sheet, number("Row")? as u32, number("Column")? as u32).map_err(|_| refused())?;
                return Ok((workbook, at));
            }
            AutoValue::Text(text) => {
                let active = self.active_book_id(self.workbook_identity()?)?;
                let books = self.runtime().open_beside(None);
                let book = books.iter().find(|book| book.id == active).ok_or_else(refused)?;
                let text = text.to_string_lossy();
                let area = book.look(|session| {
                    let sheet = session.host().sheets().iter().map(|sheet| sheet.id()).min()?;
                    super::sparkline_groups::area_of(session.host().resolve_reference_text(CellKey::new(sheet, 1, 1).ok()?, text.trim_start_matches('=')))
                });
                (active, area.flatten().ok_or_else(refused)?)
            }
            _ => return Err(refused()),
        };
        if area.first() == area.last() { Ok((workbook, area.first())) } else { Err(refused()) }
    }
}
