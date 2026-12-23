//! `Range.RemoveDuplicates`, `Range.Subtotal` and `Range.RemoveSubtotal`: the Data tab's commands of the same names,
//! prepared by [`crate::duplicates`] and [`crate::subtotals`]. Arguments and defaults are those of Excel's type library
//! and Microsoft's pages on the three members. Columns count from 1 here.
use super::*;
use crate::{SessionCommand, Subtotals};
use calc_session_types::SubtotalFunction;

const XL_GUESS: i64 = 0;
const XL_YES: i64 = 1;
const XL_NO: i64 = 2;
const XL_SUMMARY_ABOVE: i64 = 0;
const XL_SUMMARY_BELOW: i64 = 1;

fn refused(reason: String) -> AutoError {
    AutoError::excel(1004, reason)
}

/// One column number, or an array of them, each counted from 1.
fn columns(value: &AutoValue) -> Result<Vec<u32>, AutoError> {
    let one = |value: &AutoValue| {
        u32::try_from(geometry::integer(value)? - 1).map_err(|_| refused("Application-defined or object-defined error".into()))
    };
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(Vec::new()),
        AutoValue::Array(array) => array.values.iter().map(one).collect(),
        value => Ok(vec![one(value)?]),
    }
}

fn flag(value: &AutoValue, default: bool) -> Result<bool, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(default),
        AutoValue::Bool(value) => Ok(*value),
        _ => Err(geometry::type_mismatch()),
    }
}

/// An enum argument, or its default when it is left out.
fn choice(value: &AutoValue, default: i64) -> Result<i64, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(default),
        value => geometry::integer(value),
    }
}

/// `XlConsolidationFunction`.
fn function(value: i64) -> Option<SubtotalFunction> {
    Some(match value {
        -4157 => SubtotalFunction::Sum,
        -4112 => SubtotalFunction::Count,
        -4106 => SubtotalFunction::Average,
        -4136 => SubtotalFunction::Max,
        -4139 => SubtotalFunction::Min,
        -4149 => SubtotalFunction::Product,
        -4113 => SubtotalFunction::CountNumbers,
        -4155 => SubtotalFunction::StdDev,
        -4156 => SubtotalFunction::StdDevP,
        -4164 => SubtotalFunction::Var,
        -4165 => SubtotalFunction::VarP,
        _ => return None,
    })
}

impl WorkbookAutomation {
    pub(super) fn register_list_rows(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "RemoveDuplicates", InvokeKind::Method, Self::range_remove_duplicates);
        handlers.on("Range", "Subtotal", InvokeKind::Method, Self::range_subtotal);
        handlers.on("Range", "RemoveSubtotal", InvokeKind::Method, Self::range_remove_subtotal);
    }

    /// Commits what `plan` prepares for the range; nothing when there is nothing to change.
    fn change_list(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        plan: impl Fn(&HostSession, GridArea) -> Result<Vec<crate::CellEdit>, String>,
    ) -> Result<(), AutoError> {
        let unchanged = std::cell::Cell::new(false);
        let done = self.mutate_range(target, call, |session, range| {
            let edits = plan(session, range.areas()[0]).map_err(refused)?;
            if edits.is_empty() {
                unchanged.set(true);
                return Err(refused(String::new()));
            }
            Ok(SessionCommand::Edit { edits })
        });
        match done {
            Err(_) if unchanged.get() => Ok(()),
            done => done.map(|_| ()),
        }
    }

    fn range_remove_duplicates(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let columns = columns(call.arg(0))?;
        let header = match choice(call.arg(1), XL_NO)? {
            XL_GUESS => None,
            XL_YES => Some(true),
            XL_NO => Some(false),
            _ => return Err(refused("Application-defined or object-defined error".into())),
        };
        self.change_list(target, call, |session, area| {
            session.prepare_remove_duplicates(area, &columns, header).map(|(edits, _)| edits)
        })?;
        Ok(AutoValue::Empty)
    }

    fn range_subtotal(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() < 3 || call.args.len() > 6 {
            return Err(geometry::bad_count());
        }
        let wrong = || refused("Subtotal method of Range class failed".into());
        let below = match choice(call.arg(5), XL_SUMMARY_BELOW)? {
            XL_SUMMARY_BELOW => true,
            XL_SUMMARY_ABOVE => false,
            _ => return Err(wrong()),
        };
        let asked = Subtotals {
            by: columns(call.arg(0))?.first().copied().ok_or_else(wrong)?,
            function: function(geometry::integer(call.arg(1))?).ok_or_else(wrong)?,
            columns: columns(call.arg(2))?,
            replace: flag(call.arg(3), true)?,
            page_breaks: flag(call.arg(4), false)?,
            below,
        };
        self.change_list(target, call, |session, area| session.prepare_subtotals(area, &asked))?;
        Ok(AutoValue::Bool(true))
    }

    fn range_remove_subtotal(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !call.args.is_empty() {
            return Err(geometry::bad_count());
        }
        self.change_list(target, call, HostSession::prepare_subtotals_removed)?;
        Ok(AutoValue::Bool(true))
    }
}
