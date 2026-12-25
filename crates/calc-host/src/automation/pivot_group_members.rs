//! Group and Ungroup of a PivotTable's items from macros (dc-2y7n7): `Range.Group` and `Range.Ungroup` on its labels, and
//! `ParentField`, `ChildField` and `AutoGroup` of a PivotField. What they answer is compared with Excel in
//! `calc-host-vba/tests/pivot_answers.rs`.
use super::pivot_macros::{refused, unable};
use super::range_facts::failed;
use super::*;
use crate::pivot_groups::{self, PivotGroupEdit, PivotRanges};
use crate::SessionCommand;
use calc_doc_model::pivot_groups::GroupUnit;
use calc_object_model::PivotFieldKey;

/// A bound or a step: `True`, or nothing, leaves it to the records.
fn bound(value: &AutoValue) -> Result<Option<f64>, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty | AutoValue::Bool(true) => Ok(None),
        AutoValue::Date(date) => Ok(Some(*date)),
        value => super::report_draw::number(value).map(Some),
    }
}

/// The seven Booleans of `Periods`, from seconds to years.
fn periods(value: &AutoValue) -> Result<Option<Vec<GroupUnit>>, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(None),
        AutoValue::Array(asked) => {
            let mut chosen = Vec::new();
            for (unit, asked) in GroupUnit::PERIODS.into_iter().zip(&asked.values) {
                if geometry::boolean(asked)? {
                    chosen.push(unit);
                }
            }
            Ok(Some(chosen))
        }
        _ => Err(failed("Range", "Group")),
    }
}

/// Excel's own message where it has one, and otherwise what is not modelled.
fn told(call: &Call<'_>, reason: String) -> AutoError {
    match pivot_groups::MESSAGES.contains(&reason.as_str()) {
        true => AutoError::excel(1004, reason),
        false => refused(call)(reason),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_groups(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method};
        handlers.on("PivotField", "ParentField", Get, |m, t, c| m.related_field(t, c, |cache, field| {
            cache.fields.get(field)?.group.as_ref()?.parent()
        }));
        // The periods of dates name no child, only a group of chosen items does.
        handlers.on("PivotField", "ChildField", Get, |m, t, c| m.related_field(t, c, |cache, field| {
            cache.fields.get(field)?.group.as_ref().filter(|group| group.range().is_none())?;
            cache.fields.iter().position(|below| below.group.as_ref().and_then(|group| group.parent()) == Some(field))
        }));
        handlers.on("PivotField", "AutoGroup", Method, |m, t, c| {
            no_args(c)?;
            m.edit_field(t, c, |host, table, _, key| {
                let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                pivot_groups::auto_group(host, table, field as usize).map(Option::unwrap_or_default).map_err(|reason| told(c, reason))
            })
        });
    }

    fn related_field(
        &self, target: &ObjectRef, call: &Call<'_>, find: impl Fn(&calc_doc_model::pivot::PivotCache, usize) -> Option<usize>,
    ) -> Reply {
        no_args(call)?;
        let calc_object_model::ReportItem::PivotField(_, PivotFieldKey::Source(field)) = Self::report_key(target)?.2 else {
            return Err(unable(call, "PivotField"));
        };
        self.field_reply(target, |_, cache| {
            find(cache, field as usize).map(|found| PivotFieldKey::Source(found as u32)).ok_or_else(|| unable(call, "PivotField"))
        })
    }

    /// `Range.Group(Start, End, By, Periods)` and `Range.Ungroup` where the range starts in a PivotTable. `None` elsewhere:
    /// then they are the outline's.
    pub(super) fn group_pivot_items(&self, target: &ObjectRef, call: &Call<'_>, group: bool) -> Result<Option<AutoValue>, AutoError> {
        let (ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, axis: RangeAxis::Cells, .. }) = &target.key else {
            return Ok(None);
        };
        let reply = self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let range = self.resolve(&mut Access::Session(session, false), held)?;
            let areas = range.areas();
            let at = areas[0].first();
            let host = session.host();
            let whole = areas.iter().any(|area| area.row_count() == calc_value::MAX_ROWS || area.column_count() == calc_value::MAX_COLUMNS);
            if whole || !host.model().definitions().pivots().contains(at) {
                return Ok(AutoValue::Missing);
            }
            let fails = || failed("Range", &call.member.name);
            if !pivot_groups::is_item_cell(host, at) {
                return Err(fails());
            }
            let asked = PivotRanges { start: bound(call.arg(0))?, end: bound(call.arg(1))?, step: bound(call.arg(2))?, periods: periods(call.arg(3))? };
            if asked.periods.as_ref().is_some_and(Vec::is_empty) {
                return Err(fails());
            }
            let several = areas.len() > 1 || areas[0].cell_count() > 1;
            let edit = match group {
                false => PivotGroupEdit::Ungroup,
                true if several && call.args.iter().all(AutoValue::is_missing) => PivotGroupEdit::Items,
                true => PivotGroupEdit::Ranges(asked),
            };
            let edits = crate::prepare_pivot_group(host, areas, &edit).map_err(|reason| told(call, reason))?;
            if !edits.is_empty() {
                let receipt = session.execute(SessionCommand::Edit { edits });
                if let Some(error) = receipt.error {
                    return Err(refused(call)(error.to_string()));
                }
                Self::settle(session, receipt.recalc, call)?;
                self.context_changed(session);
            }
            Ok(AutoValue::Bool(true))
        })?;
        Ok((!reply.is_missing()).then_some(reply))
    }
}
