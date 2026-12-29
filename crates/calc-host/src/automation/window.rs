//! The `Window` of a workbook (dc-oxh8w.50, dc-p3rg9): `Application.ActiveWindow`, `Application.Windows`,
//! `Workbook.Windows` (one window per workbook), and its view members. `ActiveSheet`, `ActiveCell` and `Selection`
//! read the session's selection; `FreezePanes`, `Split` and `SplitRow`/`SplitColumn` read and write the sheet's
//! stored frozen panes through `WorkbookCommand::FreezePanes`. `Zoom`, `ScrollRow`, `ScrollColumn` and the five
//! worksheet `Display*` flags (`DisplayGridlines`, `DisplayHeadings`, `DisplayFormulas`, `DisplayZeros`,
//! `DisplayOutline`) update the host's sheet view and persist to `<sheetView>` on save. Workbook-level flags
//! (`DisplayHorizontalScrollBar`, `DisplayVerticalScrollBar`, `DisplayWorkbookTabs`), `Caption` and `WindowState`
//! are held in the runtime's window table (window_table.rs, one record per window; remainder: dc-p3rg9). Errors: out-of-range Zoom (10 to 400),
//! scroll positions, invalid WindowState and non-numeric values are 1004; a wrong type is a type mismatch.
use crate::runtime::window_table::WindowId;
use super::ViewCommand;
use super::*;
use calc_object_model::{Descriptor, Handler};

const REMAINDER: &str = "dc-p3rg9";
const XL_NORMAL: i32 = -4143;
const XL_MAXIMIZED: i32 = -4137;
const XL_MINIMIZED: i32 = -4140;

/// The flags `Window` exposes, with Excel's defaults for a fresh window.
const FLAGS: &[(&str, bool)] = &[
    ("DisplayGridlines", true),
    ("DisplayHeadings", true),
    ("DisplayFormulas", false),
    ("DisplayZeros", true),
    ("DisplayRightToLeft", false),
    ("DisplayOutline", true),
    ("DisplayHorizontalScrollBar", true),
    ("DisplayVerticalScrollBar", true),
    ("DisplayWorkbookTabs", true),
];

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// `Windows("Book7.xlsx")` where no such book is open.
fn missing() -> AutoError {
    AutoError::excel(9, "Subscript out of range")
}

impl WorkbookAutomation {
    pub(super) fn register_window(handlers: &mut Handlers<Self>) -> Vec<String> {
        let mut pending = Vec::new();
        let mut on = |interface: &str, member: &str, kind: InvokeKind, handler: Handler<Self>| {
            let descriptor = Descriptor::get();
            let present = descriptor.id(interface).is_some_and(|id| {
                let id = descriptor.default_interface(id);
                descriptor.member(id, member, kind).is_some()
            });
            if present {
                handlers.on(interface, member, kind, handler);
            } else {
                pending.push(format!("{interface}.{member} ({kind:?})"));
            }
        };
        use InvokeKind::{Get, Put};
        on("Application", "ActiveWindow", Get, Self::app_active_window);
        on("Application", "Windows", Get, Self::app_windows);
        on("Workbook", "Windows", Get, Self::book_windows);
        on("Windows", "Count", Get, Self::windows_count);
        on("Windows", "Item", Get, Self::windows_item);
        on("Windows", "_Default", Get, Self::windows_item);
        on("Window", "Application", Get, Self::delegate);
        on("Window", "ActiveSheet", Get, Self::window_active_sheet);
        on("Window", "ActiveCell", Get, Self::window_active_cell);
        on("Window", "Selection", Get, Self::window_selection);
        on("Window", "VisibleRange", Get, Self::window_visible_range);
        on("Window", "SelectedSheets", Get, Self::window_selected_sheets);
        on("Window", "Caption", Get, Self::window_book_member);
        on("Window", "Caption", Put, Self::window_put_caption);
        on("Window", "WindowState", Get, Self::window_get_state);
        on("Window", "WindowState", Put, Self::window_put_state);
        on("Window", "Type", Get, Self::window_book_member);
        on("Window", "WindowNumber", Get, Self::window_book_member);
        on("Workbook", "NewWindow", InvokeKind::Method, Self::book_new_window);
        on("Window", "NewWindow", InvokeKind::Method, Self::window_new_window);
        on("Window", "Close", InvokeKind::Method, Self::window_close);
        on("Window", "Visible", Get, Self::window_book_member);
        on(
            "Window",
            "Activate",
            InvokeKind::Method,
            Self::window_activate,
        );
        on("Window", "Index", Get, Self::window_index);
        on("Window", "Zoom", Get, Self::window_get);
        on("Window", "Zoom", Put, Self::window_put);
        on(
            "Window",
            "SmallScroll",
            InvokeKind::Method,
            Self::window_small_scroll,
        );
        for member in [
            "ScrollRow",
            "ScrollColumn",
            "FreezePanes",
            "Split",
            "SplitRow",
            "SplitColumn",
        ] {
            on("Window", member, Get, Self::window_get);
        }
        for member in ["ScrollRow", "ScrollColumn", "FreezePanes", "Split", "SplitRow", "SplitColumn", "View"] {
            on("Window", member, Put, Self::window_put);
        }
        on("Window", "View", Get, Self::window_get);
        on("Window", "LargeScroll", InvokeKind::Method, Self::window_large_scroll);
        on("Window", "RangeSelection", Get, |m, t, c| {
            // The selected cells also while a shape or chart is selected.
            no_args(c)?;
            m.with_target(t, |access, _| {
                let areas = ReferenceLike::from_areas(Self::session_of(access, c)?.selection().areas.clone()).map_err(|_| refused())?;
                m.acquire(access, &areas, RangeAxis::Cells)
            })
        });
        for (member, _) in FLAGS {
            on("Window", member, Get, Self::window_get);
            on("Window", member, Put, Self::window_put);
        }
        for member in ["GridlineColor", "GridlineColorIndex"] {
            on("Window", member, Get, Self::window_get);
            on("Window", member, Put, Self::window_put);
        }
        pending
    }

    fn app_active_window(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_target(target, |_, meta| {
            let id = self.active_book_id(meta.workbook)?;
            let number = self.runtime().windows.active(id);
            Ok(AutoValue::Object(object(
                "Window",
                ObjectKey::BookWindow { workbook: id, number },
            )))
        })
    }

    fn app_windows(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_app_target(target, |_| {
            Ok(AutoValue::Object(object("Windows", ObjectKey::Windows(0))))
        })
    }

    fn book_windows(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_target(target, |_, meta| {
            Ok(AutoValue::Object(object(
                "Windows",
                ObjectKey::Windows(meta.workbook),
            )))
        })
    }

    fn windows_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if target.key == ObjectKey::Windows(0) {
            return self.with_app_target(target, |_| Ok(AutoValue::I4(self.all_windows()?.len() as i32)));
        }
        self.with_target(target, |_, meta| {
            Ok(AutoValue::I4(self.runtime().windows.numbers(meta.workbook).len() as i32))
        })
    }

    /// The caption of a window: what a macro set, else the workbook's name, with `:number` once the
    /// workbook has more than one window (`Book1:2`).
    fn window_caption_for(&self, window: WindowId, full_name: &str) -> String {
        let runtime = self.runtime();
        runtime.windows.get(window).and_then(|held| held.caption).unwrap_or_else(|| {
            if runtime.windows.numbers(window.workbook).len() > 1 {
                format!("{}:{}", book_name(full_name), window.number)
            } else {
                book_name(full_name).to_string()
            }
        })
    }

    /// Application.Windows lists its active window first.
    fn all_windows(&self) -> Result<Vec<(WindowId, String)>, AutoError> {
        let runtime = self.runtime();
        let mut windows: Vec<_> = self
            .open_books()?
            .into_iter()
            .flat_map(|book| {
                runtime
                    .windows
                    .numbers(book.id)
                    .into_iter()
                    .map(move |number| (WindowId { workbook: book.id, number }, book.full_name.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        windows.sort_by_key(|(id, _)| {
            !runtime.workbook_is_active(id.workbook) || runtime.windows.active(id.workbook) != id.number
        });
        Ok(windows)
    }

    /// The window a `Window` object names, when it is still open.
    fn live_window(&self, target: &ObjectRef) -> Result<WindowId, AutoError> {
        let ObjectKey::BookWindow { workbook, number } = target.key else {
            return Err(geometry::type_mismatch());
        };
        let id = WindowId { workbook, number };
        if !self.runtime().windows.exists(id) {
            return Err(refused());
        }
        Ok(id)
    }

    fn window_object(id: WindowId) -> AutoValue {
        AutoValue::Object(object("Window", ObjectKey::BookWindow { workbook: id.workbook, number: id.number }))
    }

    fn book_new_window(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let number = self.runtime().open_window_in(meta.workbook, session);
            Ok(Self::window_object(WindowId { workbook: meta.workbook, number }))
        })
    }
    fn window_new_window(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let window = self.live_window(target)?;
        self.book_new_window(&object("Workbook", ObjectKey::Workbook(window.workbook)), call)
    }

    fn window_activate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let window = self.live_window(target)?;
        self.switching(false, || {
            self.with_write(|session| {
                let meta = self.metadata()?;
                self.validate(target, &meta)?;
                self.runtime().activate_window_in(window, session);
                Ok(AutoValue::Empty)
            })
        })
    }
    /// `Window.Close`: closes one of a workbook's windows. Closing its last window closes the workbook, with the same arguments.
    fn window_close(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let window = self.live_window(target)?;
        let mut closed = false;
        self.with_target(target, |_, _| {
            closed = self.runtime().windows.close(window);
            Ok(AutoValue::Empty)
        })?;
        if !closed {
            self.invoke_named(&object("Workbook", ObjectKey::Workbook(window.workbook)), "Close", InvokeKind::Method, &call.args)?;
        }
        Ok(AutoValue::Bool(true))
    }

    /// Index the application's or workbook's windows by active-first position or by caption.
    fn windows_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        if target.key == ObjectKey::Windows(0) {
            return self.with_target(target, |_, _| {
                let windows = self.all_windows()?;
                let found = match call.arg(0) {
                    AutoValue::Text(name) => {
                        let wanted = name.to_string_lossy();
                        windows.iter().find(|(w, full)| {
                            calc_value::workbook_names_equal(&self.window_caption_for(*w, full), &wanted)
                                || calc_value::workbook_names_equal(book_name(full), &wanted)
                        })
                    }
                    other => {
                        let i = geometry::integer(other).map_err(|_| missing())?;
                        let idx = usize::try_from(i.checked_sub(1).ok_or_else(missing)?).map_err(|_| missing())?;
                        windows.get(idx)
                    }
                };
                Ok(Self::window_object(found.ok_or_else(missing)?.0))
            });
        }
        self.with_target(target, |_, meta| {
            let runtime = self.runtime();
            let mut numbers = runtime.windows.numbers(meta.workbook);
            let active = runtime.windows.active(meta.workbook);
            numbers.sort_by_key(|number| *number != active);
            let found = match call.arg(0) {
                AutoValue::Text(name) => {
                    let wanted = name.to_string_lossy();
                    numbers.iter().copied().find(|number| {
                        let cap = self.window_caption_for(WindowId { workbook: meta.workbook, number: *number }, &self.book_full_name(&meta));
                        calc_value::workbook_names_equal(&cap, &wanted)
                            || (numbers.len() == 1 && calc_value::workbook_names_equal(book_name(&self.book_full_name(&meta)), &wanted))
                    })
                }
                other => {
                    let i = geometry::integer(other).map_err(|_| missing())?;
                    usize::try_from(i.checked_sub(1).ok_or_else(missing)?)
                        .ok()
                        .and_then(|idx| numbers.get(idx).copied())
                }
            };
            let number = found.ok_or_else(missing)?;
            Ok(Self::window_object(WindowId { workbook: meta.workbook, number }))
        })
    }

    fn window_active_sheet(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.get_active_sheet(target, call)
    }
    fn window_active_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.own_active_cell(target, call)
    }
    fn window_selected_sheets(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let window = self.live_window(target)?;
        let cell = self.runtime().windows.selection_cell(window);
        let selected = cell.borrow().sheet();
        let sheet = match selected {
            Some(sheet) => sheet,
            None => match self.window_active_sheet(target, call)? {
                AutoValue::Object(ObjectRef {
                    key: ObjectKey::Worksheet { sheet, .. } | ObjectKey::Report { sheet, .. },
                    ..
                }) => sheet,
                _ => return Err(refused()),
            },
        };
        Ok(AutoValue::Object(object("Sheets", ObjectKey::SheetGroup {
            workbook: window.workbook,
            sheets: cell.borrow().selected_tabs(sheet, &self.metadata()?.model),
            selection_snapshot: true,
        })))
    }

    fn window_selection(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.own_selection(target, call)
    }

    fn window_visible_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.pane_cells(target, call, (true, true))
    }

    /// The cells that a window shows, or one of its panes: `scrolled` says for rows and columns whether they are those that
    /// scroll or the frozen ones.
    pub(super) fn pane_cells(&self, target: &ObjectRef, call: &Call<'_>, scrolled: (bool, bool)) -> Reply {
        let (window, sheet) = self.window_sheet(target)?;
        let read = |member: &str| -> Result<f64, AutoError> { super::report_draw::number(&self.invoke_named(target, member, InvokeKind::Get, &[])?) };
        let first = (read("ScrollRow")? as u32, read("ScrollColumn")? as u32);
        let frozen = (read("SplitRow")? as u32, read("SplitColumn")? as u32);
        let room = (read("UsableHeight")? - super::everyday::HEADINGS.1 * 0.75, read("UsableWidth")? - super::everyday::HEADINGS.0 * 0.75);
        let unavailable = || {
            AutoError::not_modelled("Window.VisibleRange without a displayed worksheet viewport", REMAINDER)
        };
        let area = self.runtime().windows
            .get(window)
            .and_then(|record| record.visible_range)
            .filter(|area| area.sheet() == sheet)
            // What the page said before the window was scrolled is no longer true.
            .filter(|area| (area.first().row(), area.first().column()) == first);
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(unavailable());
            };
            let cell = self.window_view_cell(window, session);
            let view = session.host().sheet_view_with(sheet, &cell).ok_or_else(unavailable)?;
            if view.frozen.is_none() && view.split.is_some() {
                return Err(AutoError::not_modelled("Window.VisibleRange with split panes", REMAINDER));
            }
            // Without a page that says what it shows: as many cells as the window has room for.
            let last = area.map_or_else(|| {
                let host = session.host();
                let (left, top) = host.cell_corner(sheet, first.0, first.1);
                let frozen = host.cell_corner(sheet, frozen.0 + 1, frozen.1 + 1);
                let point = host.point_at(sheet, left + (room.1 - frozen.0).max(0.0), top + (room.0 - frozen.1).max(0.0));
                (point.row + 1, point.column + 1)
            }, |area| (area.last().row(), area.last().column()));
            let rows = if scrolled.0 { (first.0, last.0.max(first.0)) } else { (1, frozen.0.max(1)) };
            let columns = if scrolled.1 { (first.1, last.1.max(first.1)) } else { (1, frozen.1.max(1)) };
            let corner = |row, column| CellKey::new(sheet, row, column).map_err(|_| refused());
            let area = GridArea::new(corner(rows.0, columns.0)?, corner(rows.1, columns.1)?).map_err(|_| refused())?;
            let reference = ReferenceLike::from_areas(vec![area]).map_err(|_| refused())?;
            self.acquire(access, &reference, RangeAxis::Cells)
        })
    }

    /// Caption, Type (xlWorkbook), WindowNumber and Visible.
    fn window_book_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let window = self.live_window(target)?;
        let workbook = window.workbook;
        match call.member.name.as_str() {
            "Caption" => self.with_target(target, |_, meta| {
                Ok(AutoValue::text(&self.window_caption_for(window, &self.book_full_name(&meta))))
            }),
            "Type" => self.with_target(target, |_, _| Ok(AutoValue::I4(1))),
            "WindowNumber" => self.with_target(target, |_, _| Ok(AutoValue::I4(window.number as i32))),
            "Visible" => self.with_target(target, |_, _| Ok(AutoValue::Bool(!self.runtime().is_addin(workbook)))),
            _ => unreachable!("registered window member"),
        }
    }
    /// `Window.Caption = value`: text, numbers, booleans and Empty coerce to text (ww21: 12 -> "12", "" and Empty
    /// clear caption to ""); objects and other types are 1004. The workbook's name is unchanged (dc-p3rg9).
    fn window_put_caption(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let window = self.live_window(target)?;
        let caption = match call.arg(0) {
            AutoValue::Text(s) => s.to_string_lossy(),
            AutoValue::Empty => String::new(),
            AutoValue::I2(n) => n.to_string(),
            AutoValue::I4(n) => n.to_string(),
            AutoValue::R4(n) if n.is_finite() => n.to_string(),
            AutoValue::R8(n) if n.is_finite() => n.to_string(),
            AutoValue::Bool(b) => if *b { "True" } else { "False" }.to_string(),
            _ => return Err(refused()),
        };
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        self.runtime()
            .windows
            .update(window, |w| w.caption = Some(caption));
        Ok(AutoValue::Empty)
    }

    /// `Window.WindowState`: defaults to `xlNormal` (-4143, ww21); accepts `xlNormal`, `xlMaximized`, `xlMinimized`.
    fn window_get_state(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let window = self.live_window(target)?;
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        let state = self
            .runtime()
            .windows
            .get(window)
            .and_then(|held| held.state)
            .unwrap_or(XL_NORMAL);
        Ok(AutoValue::I4(state))
    }

    fn window_put_state(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let window = self.live_window(target)?;
        let state = i32::try_from(geometry::integer(call.arg(0)).map_err(|_| refused())?)
            .map_err(|_| refused())?;
        if !matches!(state, XL_NORMAL | XL_MAXIMIZED | XL_MINIMIZED) {
            return Err(refused());
        }
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        self.runtime()
            .windows
            .update(window, |w| w.state = Some(state));
        Ok(AutoValue::Empty)
    }

    fn window_index(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let window = self.live_window(target)?;
        self.with_target(target, |_, _| {
            let index = self.all_windows()?.iter().position(|(w, _)| *w == window).ok_or_else(refused)?;
            Ok(AutoValue::I4(index as i32 + 1))
        })
    }

    /// The workbook's active worksheet and the stored view of it.
    fn window_sheet(&self, target: &ObjectRef) -> Result<(WindowId, SheetId), AutoError> {
        // The view of a sheet stands for the window with that sheet in it.
        if let ObjectKey::Report { workbook, sheet, item: calc_object_model::ReportItem::View(number) } = target.key {
            let window = self.live_window(&object("Window", ObjectKey::BookWindow { workbook, number }))?;
            return Ok((window, sheet));
        }
        let window = self.live_window(target)?;
        let mut found = None;
        self.with_target(target, |access, meta| {
            let sheet = match access {
                Access::Session(session, _) => session.selection().active.map(|at| at.sheet()),
                Access::Invocation(_) => None,
            }
            .or_else(|| self.book_active(&meta).map(|at| at.sheet()))
            .ok_or_else(|| {
                AutoError::not_modelled("Window of a workbook without an active sheet", REMAINDER)
            })?;
            found = Some(sheet);
            Ok(AutoValue::Empty)
        })?;
        Ok((window, found.ok_or_else(refused)?))
    }

    /// The per-sheet view cell of `window`: the session's own for the workbook's first window (the one a save
    /// writes), the window table's for any other.
    fn window_view_cell(&self, window: WindowId, session: &crate::HostSession) -> crate::runtime::window_table::ViewCell {
        if window.number == 1 {
            session.host().overrides()
        } else {
            self.runtime().windows.view_cell(window)
        }
    }

    fn set_window_scroll(
        &self,
        session: &mut HostSession,
        window: WindowId,
        sheet: SheetId,
        frozen: bool,
        position: (u32, u32),
    ) -> Result<(), AutoError> {
        self.runtime().publish(self.actor(), RuntimeEvent::Scroll { workbook: window.workbook, window: window.number, sheet });
        if frozen {
            self.window_view_cell(window, session)
                .borrow_mut()
                .entry(sheet)
                .or_default()
                .pane_top_left = Some(position);
            return Ok(());
        }
        let (row, column) = position;
        if window.number == 1 {
            HostRuntime::apply_view(
                self.actor(),
                session,
                &ViewCommand::Scroll {
                    workbook: window.workbook,
                    window: 1,
                    sheet,
                    row,
                    column,
                },
            )
        } else {
            self.window_view_cell(window, session)
                .borrow_mut()
                .entry(sheet)
                .or_default()
                .top_left = Some(position);
            Ok(())
        }
    }

    /// Window.ScrollRow and ScrollColumn describe the scrollable pane when bands are frozen.
    fn window_scroll_origin(view: calc_doc::SheetView) -> (u32, u32) {
        match view.frozen {
            Some(panes) => view.pane_top_left.unwrap_or((panes.rows() + 1, panes.columns() + 1)),
            None => view.top_left.unwrap_or((1, 1)),
        }
    }

    /// Excel's SmallScroll subtracts Up from Down and ToLeft from ToRight.
    fn window_small_scroll(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let unsupported = |detail| AutoError::not_modelled(detail, REMAINDER);
        let steps = |index| match call.arg(index) {
            AutoValue::Missing => Ok(0),
            value => geometry::integer(value),
        };
        let down = steps(0)? - steps(1)?;
        let right = steps(2)? - steps(3)?;
        let (window, sheet) = self.window_sheet(target)?;
        self.with_write(|session| {
            if session.active_chart().is_some() {
                return Err(unsupported("Window.SmallScroll of a chart sheet"));
            }
            let cell = self.window_view_cell(window, session);
            let view = session
                .host()
                .sheet_view_with(sheet, &cell)
                .unwrap_or_default();
            if view.split.is_some() && view.frozen.is_none() {
                return Err(unsupported("Window.SmallScroll with panes split without freezing"));
            }
            let (old_row, old_column) = Self::window_scroll_origin(view);
            let (first_row, first_column) = view.frozen.map_or((1, 1), |panes| {
                (panes.rows() + 1, panes.columns() + 1)
            });
            let shifted = |origin: u32, delta: i64, first: u32, last: u32| {
                (i64::from(origin) + delta).clamp(i64::from(first), i64::from(last)) as u32
            };
            let mut row = shifted(old_row, down, first_row, calc_value::MAX_ROWS);
            let mut column = shifted(old_column, right, first_column, calc_value::MAX_COLUMNS);
            if (row, column) != (old_row, old_column) {
                use calc_doc_model::Axis;
                let layouts = session.host().model().definitions().visible_axis_layouts_for(sheet);
                let skip_hidden = |axis, origin: u32, mut target: u32, first, last| {
                    if origin == target {
                        return target;
                    }
                    let step = (i64::from(target) - i64::from(origin)).signum();
                    let hidden: Vec<_> = layouts
                        .bands(sheet, axis)
                        .filter_map(|(index, format)| format.hidden().then_some(index))
                        .collect();
                    let mut bands = hidden.into_iter();
                    // Hidden bands reached in this direction do not consume a scroll step.
                    while let Some(index) = if step > 0 { bands.next() } else { bands.next_back() } {
                        if (i64::from(index) - i64::from(origin)) * step <= 0 {
                            continue;
                        }
                        if (i64::from(index) - i64::from(target)) * step > 0 {
                            break;
                        }
                        target = shifted(target, step, first, last);
                    }
                    while target != origin && layouts.get(sheet, axis, target).hidden() {
                        target = target.saturating_add_signed(-step as i32);
                    }
                    target
                };
                row = skip_hidden(Axis::Rows, old_row, row, first_row, calc_value::MAX_ROWS);
                column = skip_hidden(
                    Axis::Columns, old_column, column, first_column, calc_value::MAX_COLUMNS,
                );
                if (row, column) != (old_row, old_column) {
                    self.set_window_scroll(session, window, sheet, view.frozen.is_some(), (row, column))?;
                }
            }
            Ok(AutoValue::Bool(true))
        })
    }

    fn window_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (window, sheet) = self.window_sheet(target)?;
        let member = call.member.name.as_str();
        let held = self.runtime().windows.get(window).ok_or_else(refused)?;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Window members inside a worksheet invocation",
                    REMAINDER,
                ));
            };
            let cell = self.window_view_cell(window, session);
            let stored = session.host().sheet_view_with(sheet, &cell).unwrap_or_default();
            Ok(match member {
                "Zoom" => AutoValue::I4(i32::from(stored.display_zoom())),
                "ScrollRow" => AutoValue::I4(Self::window_scroll_origin(stored).0 as i32),
                "ScrollColumn" => AutoValue::I4(Self::window_scroll_origin(stored).1 as i32),
                "FreezePanes" => AutoValue::Bool(stored.frozen.is_some()),
                "Split" => AutoValue::Bool(stored.frozen.is_some() || stored.split.is_some() || self.asked_split(window, sheet) != (0, 0)),
                "View" => AutoValue::I4(match stored.active_mode() {
                    crate::SheetViewMode::Normal => 1,
                    crate::SheetViewMode::PageBreakPreview => 2,
                    crate::SheetViewMode::PageLayout => 3,
                }),
                "SplitRow" | "SplitColumn" if stored.frozen.is_none() && stored.split.is_none() => {
                    let asked = self.asked_split(window, sheet);
                    AutoValue::I4(if member == "SplitRow" { asked.0 } else { asked.1 } as i32)
                }
                "SplitRow" | "SplitColumn" => {
                    if stored.split.is_some() {
                        return Err(AutoError::not_modelled(
                            "Window.SplitRow of a split that is not frozen",
                            REMAINDER,
                        ));
                    }
                    let panes = stored.frozen;
                    let (rows, columns) = panes.map_or((0, 0), |p| (p.rows(), p.columns()));
                    AutoValue::I4(if member == "SplitRow" { rows } else { columns } as i32)
                }
                "DisplayGridlines" => AutoValue::Bool(stored.show_grid_lines.unwrap_or(true)),
                // The file keeps an index of the workbook's colors; an automatic color is black here (Excel 16.0.20729).
                "GridlineColorIndex" => AutoValue::I4(match stored.grid_color.filter(|own| *own < 64) {
                    Some(own) => i32::from(if own < 8 { own + 1 } else { own - 7 }),
                    None => -4105,
                }),
                "GridlineColor" => {
                    let hex = stored.grid_color.filter(|own| *own < 64).and_then(|own| session.host().indexed_color(u32::from(own)));
                    let hex = hex.as_deref().and_then(|hex| hex.get(hex.len().checked_sub(6)?..)).unwrap_or("000000");
                    AutoValue::R8(f64::from(super::chart_format::bgr(hex).unwrap_or(0)))
                }
                "DisplayHeadings" => AutoValue::Bool(stored.show_row_col_headers.unwrap_or(true)),
                "DisplayFormulas" => AutoValue::Bool(stored.show_formulas.unwrap_or(false)),
                "DisplayZeros" => AutoValue::Bool(stored.show_zeros.unwrap_or(true)),
                "DisplayRightToLeft" => AutoValue::Bool(stored.right_to_left.unwrap_or(false)),
                "DisplayOutline" => AutoValue::Bool(stored.show_outline_symbols.unwrap_or(true)),
                flag => {
                    let default = FLAGS
                        .iter()
                        .find(|(n, _)| *n == flag)
                        .map(|(_, d)| *d)
                        .ok_or_else(refused)?;
                    AutoValue::Bool(
                        held.flags
                            .iter()
                            .find(|(n, _)| *n == flag)
                            .map_or(default, |(_, v)| *v),
                    )
                }
            })
        })
    }

    fn window_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (window, sheet) = self.window_sheet(target)?;
        let workbook = window.workbook;
        let member = call.member.name.as_str();
        let value = call.arg(0);
        match member {
            "Zoom" => {
                // True fits the selected cells in the window, as Zoom to Selection does.
                let fits = matches!(value, AutoValue::Bool(true));
                let area = fits.then(|| self.runtime().windows.selection_cell(window).borrow().current.areas.first().copied()).flatten();
                let zoom = if fits { 100 } else { geometry::integer(value)? };
                if !(10..=400).contains(&zoom) || fits && area.is_none_or(|area| area.sheet() != sheet) {
                    return Err(refused());
                }
                return self.with_write(|session| {
                    let zoom = area.map_or(zoom as u16, |area| fitting_zoom(session.host(), &area));
                    let cell = self.window_view_cell(window, session);
                    if window.number == 1 {
                        HostRuntime::apply_view(self.actor(), session, &ViewCommand::Zoom { workbook, window: 1, sheet, percent: zoom })?;
                    } else {
                        let mode = session.host().sheet_view_with(sheet, &cell).unwrap_or_default().active_mode();
                        cell.borrow_mut().entry(sheet).or_default().zooms.set(mode, zoom);
                    }
                    if let Some(area) = area
                        && session.host().sheet_view_with(sheet, &cell).unwrap_or_default().frozen.is_none()
                    {
                        self.set_window_scroll(session, window, sheet, false, (area.first().row(), area.first().column()))?;
                    }
                    Ok(AutoValue::Empty)
                });
            }
            "ScrollRow" | "ScrollColumn" => {
                let n = geometry::integer(value)?;
                let limit = if member == "ScrollRow" {
                    1_048_576
                } else {
                    16_384
                };
                if !(1..=limit).contains(&n) {
                    return Err(refused());
                }
                let n = n as u32;
                let row = member == "ScrollRow";
                return self.with_write(|session| {
                    let cell = self.window_view_cell(window, session);
                    let view = session
                        .host()
                        .sheet_view_with(sheet, &cell)
                        .unwrap_or_default();
                    let (r, c) = Self::window_scroll_origin(view);
                    let (row, column) = if row { (n, c) } else { (r, n) };
                    // The frozen rows and columns stay: `ScrollRow = 1` goes to the first one after them.
                    let (row, column) = view.frozen.map_or((row, column), |panes| (row.max(panes.rows() + 1), column.max(panes.columns() + 1)));
                    self.set_window_scroll(session, window, sheet, view.frozen.is_some(), (row, column))?;
                    Ok(AutoValue::Empty)
                });
            }
            "View" => {
                use crate::SheetViewMode::{Normal, PageBreakPreview, PageLayout};
                let mode = match geometry::integer(value)? {
                    1 => Normal,
                    2 => PageBreakPreview,
                    3 => PageLayout,
                    _ => return Err(refused()),
                };
                return self.with_write(|session| {
                    session.set_sheet_view_mode(sheet, mode)
                        .map_err(|why| AutoError::not_modelled(format!("Window.View: {why:?}"), REMAINDER))?;
                    self.context_changed(session);
                    Ok(AutoValue::Empty)
                });
            }
            // The recorder freezes panes with SplitColumn = 0, SplitRow = 1, FreezePanes = True: the split waits for that.
            "SplitRow" | "SplitColumn" => {
                let limit = if member == "SplitRow" { 1_048_575 } else { 16_383 };
                let count = u32::try_from(geometry::integer(value)?).ok().filter(|count| *count <= limit).ok_or_else(refused)?;
                let row = member == "SplitRow";
                let mut frozen = None;
                self.with_target(target, |access, _| {
                    let session = Self::session_of(access, call)?;
                    let cell = self.window_view_cell(window, session);
                    frozen = session.host().sheet_view_with(sheet, &cell).unwrap_or_default().frozen.map(|panes| (panes.rows(), panes.columns()));
                    Ok(AutoValue::Empty)
                })?;
                let mut split = frozen.unwrap_or_else(|| self.asked_split(window, sheet));
                if row { split.0 = count } else { split.1 = count }
                if frozen.is_some() {
                    return self.freeze_at(sheet, split);
                }
                self.runtime().app.asked_splits.borrow_mut().insert((window.workbook, window.number, sheet), split);
                return Ok(AutoValue::Empty);
            }
            "FreezePanes" => {
                let freeze = geometry::boolean(value).map_err(|_| geometry::type_mismatch())?;
                let key = (window.workbook, window.number, sheet);
                let split = self.runtime().app.asked_splits.borrow().get(&key).copied();
                if let Some(split @ (rows, columns)) = split
                    && freeze && (rows, columns) != (0, 0)
                {
                    return self.freeze_at(sheet, split);
                }
                let held = |member: &str| Ok::<_, AutoError>(geometry::integer(&self.invoke_named(target, member, InvokeKind::Get, &[])?)? as u32);
                let kept = if freeze { None } else { split.map(|_| Ok::<_, AutoError>((held("SplitRow")?, held("SplitColumn")?))).transpose()? };
                let done = self.freeze_panes(target, sheet, freeze)?;
                // Panes that a split was frozen from stay split (Excel 16.0.20729).
                match kept {
                    Some(split) => self.runtime().app.asked_splits.borrow_mut().insert(key, split),
                    None => self.runtime().app.asked_splits.borrow_mut().remove(&key),
                };
                return Ok(done);
            }
            "Split" => {
                let split = geometry::boolean(value).map_err(|_| geometry::type_mismatch())?;
                if split {
                    return Err(AutoError::not_modelled("Window.Split = True", REMAINDER));
                }
                self.runtime().app.asked_splits.borrow_mut().remove(&(window.workbook, window.number, sheet));
                let mut state = (false, false);
                self.with_target(target, |access, _| {
                    let Access::Session(session, _) = access else {
                        return Err(AutoError::not_modelled(
                            "Window members inside a worksheet invocation",
                            REMAINDER,
                        ));
                    };
                    let cell = self.window_view_cell(window, session);
            let stored = session.host().sheet_view_with(sheet, &cell).unwrap_or_default();
                    state = (stored.frozen.is_some(), stored.split.is_some());
                    Ok(AutoValue::Empty)
                })?;
                if state.1 {
                    return Err(AutoError::not_modelled(
                        "Window.Split = False on a non-frozen split",
                        REMAINDER,
                    ));
                }
                if state.0 {
                    return self.freeze_panes(target, sheet, false);
                }
                return Ok(AutoValue::Empty);
            }
            "DisplayGridlines" | "DisplayFormulas" | "DisplayHeadings" => {
                let on = geometry::boolean(value).map_err(|_| geometry::type_mismatch())?;
                return self.with_write(|session| {
                    if window.number != 1 {
                        let cell = self.window_view_cell(window, session);
                        let mut cells = cell.borrow_mut();
                        let entry = cells.entry(sheet).or_default();
                        match member {
                            "DisplayGridlines" => entry.show_grid_lines = Some(on),
                            "DisplayHeadings" => entry.show_row_col_headers = Some(on),
                            _ => entry.show_formulas = Some(on),
                        }
                    } else if member == "DisplayGridlines" {
                        session.host.set_sheet_grid_lines(sheet, on);
                    } else if member == "DisplayHeadings" {
                        session.host.set_sheet_headings(sheet, on);
                    } else {
                        session.host.set_sheet_formulas(sheet, on);
                    }
                    Ok(AutoValue::Empty)
                });
            }
            "GridlineColor" | "GridlineColorIndex" => {
                let number = geometry::integer(value)?;
                let index = if member == "GridlineColor" {
                    i64::from(super::chart_format::palette_index(&super::chart_elements::color_text(value)?)?)
                } else {
                    number
                };
                let own = match index {
                    -4105 | 0 => 64,
                    1..=56 => index as u8 + 7,
                    _ => return Err(refused()),
                };
                return self.with_write(|session| {
                    let cell = self.window_view_cell(window, session);
                    cell.borrow_mut().entry(sheet).or_default().grid_color = Some(own);
                    Ok(AutoValue::Empty)
                });
            }
            "DisplayZeros" | "DisplayOutline" | "DisplayRightToLeft" => {
                let on = geometry::boolean(value).map_err(|_| geometry::type_mismatch())?;
                return self.with_write(|session| {
                    let cell = self.window_view_cell(window, session);
                    let mut cells = cell.borrow_mut();
                    let entry = cells.entry(sheet).or_default();
                    match member {
                        "DisplayZeros" => entry.show_zeros = Some(on),
                        "DisplayRightToLeft" => entry.right_to_left = Some(on),
                        "DisplayOutline" => entry.show_outline_symbols = Some(on),
                        _ => unreachable!(),
                    }
                    Ok(AutoValue::Empty)
                });
            }
            flag => {
                let name = FLAGS
                    .iter()
                    .find(|(n, _)| *n == flag)
                    .map(|(n, _)| *n)
                    .ok_or_else(refused)?;
                let on = geometry::boolean(value).map_err(|_| geometry::type_mismatch())?;
                self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
                self.runtime().windows.update(window, |window| {
                    match window.flags.iter_mut().find(|(n, _)| *n == name) {
                        Some(slot) => slot.1 = on,
                        None => window.flags.push((name, on)),
                    }
                });
                Ok(AutoValue::Empty)
            }
        }
    }

    /// `Window.FreezePanes = True` freezes above and left of the active cell (relative to the scroll position);
    /// `False` removes the freeze. Freezing at the first cell (Excel splits the window at its middle) is refused.
    /// The split a program asked for and has not frozen: rows and columns.
    fn asked_split(&self, window: crate::runtime::window_table::WindowId, sheet: SheetId) -> (u32, u32) {
        self.runtime().app.asked_splits.borrow().get(&(window.workbook, window.number, sheet)).copied().unwrap_or_default()
    }

    fn freeze_at(&self, sheet: SheetId, (rows, columns): (u32, u32)) -> Reply {
        self.with_write(|session| {
            let workbook = self.workbook_identity().unwrap_or_default();
            HostRuntime::apply_view(self.actor(), session, &ViewCommand::Freeze { workbook, sheet, rows, columns })?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// `LargeScroll`: by whole windows of cells, the ones `VisibleRange` counts.
    fn window_large_scroll(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let steps = |index| match call.arg(index) {
            AutoValue::Missing => Ok(0),
            value => geometry::integer(value),
        };
        let (down, right) = (steps(0)? - steps(1)?, steps(2)? - steps(3)?);
        // Without a window on the screen, the size a new one has.
        let mut size = (28, 15);
        if let Ok(AutoValue::Object(shown)) = self.invoke_named(target, "VisibleRange", InvokeKind::Get, &[]) {
            self.with_range(&shown, |_, _, range, _| {
                size = (i64::from(range.areas()[0].row_count()), i64::from(range.areas()[0].column_count()));
                Ok(AutoValue::Empty)
            })?;
        }
        let cells = |pages: i64, size: i64| AutoValue::R8((pages * size) as f64);
        self.invoke_named(target, "SmallScroll", InvokeKind::Method, &[cells(down, size.0), AutoValue::Missing, cells(right, size.1)])
    }

    fn freeze_panes(&self, target: &ObjectRef, sheet: SheetId, freeze: bool) -> Reply {
        let mut shown = (28, 15);
        if freeze && let Ok(AutoValue::Object(range)) = self.invoke_named(target, "VisibleRange", InvokeKind::Get, &[]) {
            self.with_range(&range, |_, _, range, _| {
                shown = (range.areas()[0].row_count(), range.areas()[0].column_count());
                Ok(AutoValue::Empty)
            })?;
        }
        self.with_write(|session| {
            let (rows, columns) = if freeze {
                let active = session.selection().active.ok_or_else(|| {
                    AutoError::not_modelled("Window.FreezePanes without an active cell", REMAINDER)
                })?;
                let stored = session.host().sheet_view(sheet).unwrap_or_default();
                let (top, left) = stored.top_left.unwrap_or((1, 1));
                match (active.row().saturating_sub(top), active.column().saturating_sub(left)) {
                    // At the first cell shown Excel freezes in the middle of the window.
                    (0, 0) => (shown.0 / 2, shown.1 / 2),
                    steps => steps,
                }
            } else {
                (0, 0)
            };
            let workbook = self.workbook_identity().unwrap_or_default();
            HostRuntime::apply_view(self.actor(), session, &ViewCommand::Freeze { workbook, sheet, rows, columns })?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }
}

/// The zoom at which `area` fits in the window. No page tells the host how large its window is, so this takes the size that
/// `Window.UsableWidth` and `UsableHeight` answer, less the headings and scroll bars.
fn fitting_zoom(host: &crate::HostState, area: &calc_value::GridArea) -> u16 {
    const HEADINGS_AND_BARS: (f64, f64) = (36.0, 30.0);
    let room = |member, taken| kept::window_default(member).and_then(|size| size.as_number()).unwrap_or(0.0) - taken;
    let size = |axis, first, last| super::range_facts::run_points(host, area.sheet(), axis, first, last);
    let (first, last) = (area.first(), area.last());
    let across = room("UsableWidth", HEADINGS_AND_BARS.0) / size(crate::Axis::Columns, first.column(), last.column());
    let down = room("UsableHeight", HEADINGS_AND_BARS.1) / size(crate::Axis::Rows, first.row(), last.row());
    (across.min(down) * 100.0).floor().clamp(10.0, 400.0) as u16
}
