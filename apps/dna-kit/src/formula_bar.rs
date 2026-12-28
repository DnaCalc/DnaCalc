//! The Bridge textarea and the active view's optional reference movement.

use crate::KeyInput;
use calc_skin::{SheetSummary, grid::Sheet};
use leptos::prelude::*;
use std::rc::Rc;

type PointKey = Rc<dyn Fn(&KeyInput) -> bool>;
type SheetPicker = Rc<dyn Fn(bool) -> bool>;

/// One reference drawn on the tab of its worksheet while that sheet is offscreen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceBadge {
    pub sheet: Sheet,
    pub slot: usize,
    pub label: &'static str,
    pub current: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct PointWorksheet {
    shown: Option<Sheet>,
    span: Option<(Sheet, Sheet)>,
}

/// The shell mounts the textarea. A worksheet view can attach the reference editor it uses.
#[derive(Clone, Copy)]
pub struct FormulaBar {
    pub field: NodeRef<leptos::html::Textarea>,
    point_key: StoredValue<Option<PointKey>, LocalStorage>,
    sheet_picker: StoredValue<Option<SheetPicker>, LocalStorage>,
    point_sheet: RwSignal<PointWorksheet>,
    caret: RwSignal<usize>,
    reference_badges: RwSignal<Vec<ReferenceBadge>>,
    shown: RwSignal<bool>,
    suffix: RwSignal<Option<&'static str>>,
    building: RwSignal<Option<String>>,
}

impl Default for FormulaBar {
    fn default() -> Self {
        Self {
            field: NodeRef::new(),
            point_key: StoredValue::new_local(None),
            sheet_picker: StoredValue::new_local(None),
            point_sheet: RwSignal::new(PointWorksheet::default()),
            caret: RwSignal::new(0),
            reference_badges: RwSignal::new(Vec::new()),
            shown: RwSignal::new(true),
            suffix: RwSignal::new(None),
            building: RwSignal::new(None),
        }
    }
}

impl FormulaBar {
    /// What the workbook adds behind the text typed in a cell, such as the percent sign of a percent cell. The bar
    /// shows it as part of the text.
    pub fn suffix(self) -> Option<&'static str> {
        self.suffix.get()
    }

    /// The worksheet says what its cell editor shows behind the draft.
    pub fn set_suffix(self, suffix: Option<&'static str>) {
        if self.suffix.try_get_untracked().is_some_and(|held| held != suffix) {
            self.suffix.set(suffix);
        }
    }

    /// The formula that a dialog is putting together for the active cell. The bar shows it in place of the entry.
    pub fn building(self) -> Option<String> {
        self.building.get()
    }

    pub fn set_building(self, formula: Option<String>) {
        if self.building.try_get_untracked().is_some_and(|held| held != formula) {
            self.building.set(formula);
        }
    }

    /// Whether the window shows the formula bar, with the name box beside it.
    pub fn shown(self) -> bool {
        self.shown.get()
    }

    pub fn toggle(self) {
        self.shown.update(|shown| *shown = !*shown);
    }

    pub fn caret(self) -> usize {
        self.caret.get()
    }

    pub fn update_caret(self) {
        if let Some(at) = self.field.get_untracked()
            .and_then(|field| field.selection_start().ok().flatten())
        {
            self.caret.set(at as usize);
        }
    }

    pub fn reference_badges(self, sheet: Sheet) -> Vec<ReferenceBadge> {
        self.reference_badges.with(|badges| badges.iter().copied().filter(|badge| badge.sheet == sheet).collect())
    }

    pub fn set_reference_badges(self, badges: Vec<ReferenceBadge>) {
        if self.reference_badges.get_untracked() != badges {
            self.reference_badges.set(badges);
        }
    }

    pub fn clear_reference_badges(self) {
        self.reference_badges.try_set(Vec::new());
    }

    pub fn set_point_key(self, point: impl Fn(&KeyInput) -> bool + 'static) {
        self.point_key.set_value(Some(Rc::new(point)));
    }

    pub fn clear_point_key(self) {
        self.point_key.try_set_value(None);
    }

    /// The view checks the focused editor, then hands it to the Bridge if `move_focus` is requested.
    pub fn set_sheet_picker(self, pick: impl Fn(bool) -> bool + 'static) {
        self.sheet_picker.set_value(Some(Rc::new(pick)));
    }

    pub fn clear_sheet_picker(self) {
        self.sheet_picker.try_set_value(None);
        self.point_sheet.try_set(PointWorksheet::default());
    }

    pub fn can_point_on_sheet(self) -> bool {
        self.sheet_picker.try_get_value().flatten().is_some_and(|pick| pick(false))
    }

    /// Prepare the focused editor to continue its draft on the reference worksheet.
    pub fn prepare_sheet_pick(self) -> bool {
        self.sheet_picker.try_get_value().flatten().is_some_and(|pick| pick(true))
    }

    /// The worksheet shown for picking a reference in an open draft.
    pub fn point_sheet(self) -> Option<Sheet> {
        self.point_sheet.get().shown
    }

    /// The anchor tab and endpoint tab of the current reference gesture.
    pub fn point_span(self) -> Option<(Sheet, Sheet)> {
        self.point_sheet.get().span
    }

    /// The tabs in that span, in workbook order, including hidden sheets between endpoints.
    pub fn point_sheet_extent(self, sheets: &[SheetSummary]) -> Option<&[SheetSummary]> {
        let (anchor, end) = self.point_span()?;
        let position = |target| sheets.iter().position(|sheet| sheet.sheet == target);
        let (first, last) = (position(anchor)?, position(end)?);
        Some(&sheets[first.min(last)..=first.max(last)])
    }

    /// Show a reference worksheet or span while leaving the draft's active cell in place.
    pub fn show_point_sheet(self, shown: Option<Sheet>, span: Option<(Sheet, Sheet)>) {
        let next = PointWorksheet { shown, span };
        if self.point_sheet.get_untracked() != next {
            self.point_sheet.set(next);
        }
    }

    /// Offers a key to the draft's reference picker.
    pub fn point(self, key: &KeyInput) -> bool {
        self.point_key.try_get_value().flatten().is_some_and(|point| point(key))
    }
}
