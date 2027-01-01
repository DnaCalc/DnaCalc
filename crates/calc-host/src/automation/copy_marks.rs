//! What a macro does while cells are marked by Copy or Cut (Excel 16.0.20729, real-macros-11 and -13): which members end the
//! marks, and that a paste takes the marked cells as they are by then.
use super::*;
use crate::CopySnapshot;
use crate::runtime::AppCommand;

/// The `Range` methods that end the marks. Values, formulas, sizes, colours, notes and rules leave them.
const ENDING_METHODS: &[&str] = &[
    "AdvancedFilter", "AutoFill", "AutoFilter", "AutoOutline", "BorderAround", "Clear", "ClearContents", "ClearFormats", "ClearHyperlinks",
    "ClearOutline", "Delete", "FillDown", "FillLeft", "FillRight", "FillUp", "GoalSeek", "Group", "Merge", "RemoveDuplicates",
    "RemoveSubtotal", "Sort", "Subtotal", "TextToColumns", "UnMerge", "Ungroup",
];

/// The `Range` properties whose change ends them.
const ENDING_PROPERTIES: &[&str] = &[
    "FormulaArray", "FormulaHidden", "HorizontalAlignment", "IndentLevel", "Locked", "MergeCells", "NumberFormat", "NumberFormatLocal",
    "Orientation", "ShrinkToFit", "Style", "VerticalAlignment", "WrapText",
];

impl WorkbookAutomation {
    /// Ends the marks after `call`, which was carried out, where Excel does.
    pub(super) fn end_marks_after(&self, target: &ObjectRef, call: &Call<'_>) {
        if call.member.invoke == InvokeKind::Get || !self.runtime().app.clipboard.borrow().as_ref().is_some_and(|clip| clip.marked().is_some()) {
            return;
        }
        let method = call.member.invoke == InvokeKind::Method;
        let member = call.member.name.as_str();
        let interface = calc_object_model::Descriptor::get().ty(call.interface).name.trim_start_matches('_');
        let ends = match (interface, method) {
            ("Range", true) => {
                ENDING_METHODS.contains(&member) || matches!(member, "Copy" | "Cut") && !matches!(call.arg(0), AutoValue::Missing | AutoValue::Empty)
            }
            ("Range", false) => ENDING_PROPERTIES.contains(&member),
            // The colour of a text leaves them, unlike its other looks.
            ("Font", false) if member == "Color" => false,
            ("Font" | "Borders" | "Border", false) => {
                matches!(target.key, ObjectKey::Range(_) | ObjectKey::RangeFormat(_) | ObjectKey::RangeEdge { .. } | ObjectKey::Characters { .. })
            }
            ("PageSetup", false) => member != "PrintArea",
            ("Application", true) => matches!(member, "Calculate" | "CalculateFull" | "CalculateFullRebuild"),
            ("Application", false) => matches!(member, "Calculation" | "Iteration" | "ReferenceStyle"),
            ("Window", false) => matches!(member, "DisplayGridlines" | "DisplayHeadings" | "DisplayZeros"),
            ("Worksheet" | "Chart", true) => matches!(member, "Calculate" | "Copy" | "Delete" | "Move" | "Protect" | "ShowAllData" | "Unprotect"),
            ("Workbook", true) => matches!(member, "Protect" | "Save" | "SaveAs" | "SaveCopyAs" | "Unprotect"),
            ("ListRows" | "Styles", true) => member == "Add",
            _ => false,
        };
        if ends {
            let _ = self.runtime().execute_app(self.actor(), AppCommand::Unmark);
        }
    }

    /// The marked cells as they are now, here or in another open workbook, which is what a paste takes (Excel 16.0.20729,
    /// 1 January 2027). `None` where the cells taken at Copy are all there is: those of a workbook that closed since, or of
    /// several areas.
    pub(super) fn marked_now(&self, session: &HostSession, clip: &clipboard::Clip) -> Option<CopySnapshot> {
        let snapshots = clip.snapshots();
        let ([taken], Some(marked)) = (&*snapshots, clip.marked()) else { return None };
        if !taken.is_of(session.host()) {
            return match clip.is_cut() {
                true => None,
                false => self.runtime().marked_beside(marked, taken),
            };
        }
        let area = marked.area();
        if clip.cut { CopySnapshot::capture(session.host(), area) } else { CopySnapshot::capture_copy(session.host(), &[area]) }.ok().map(|now| now.of_copy(taken))
    }
}
