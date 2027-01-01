//! `Range.RemoveDuplicates`, `Range.Subtotal`, `Range.RemoveSubtotal`, `Range.TextToColumns` and
//! `Sheets.FillAcrossSheets`: the ribbon's commands of the same names, prepared by [`crate::duplicates`],
//! [`crate::subtotals`], [`crate::split_text`] and [`crate::fill_across`]. Arguments and
//! defaults are those of Excel's type library and Microsoft's pages on the members. Columns count from 1 here.
use super::*;
use crate::{SessionCommand, Subtotals};
use calc_session_types::{DateOrder, FillAcross, SplitColumn, SubtotalFunction, TextSplit};

const XL_GUESS: i64 = 0;
const XL_YES: i64 = 1;
const XL_NO: i64 = 2;
const XL_SUMMARY_ABOVE: i64 = 0;
const XL_SUMMARY_BELOW: i64 = 1;
const XL_DELIMITED: i64 = 1;
const XL_FIXED_WIDTH: i64 = 2;
const XL_DOUBLE_QUOTE: i64 = 1;
const XL_SINGLE_QUOTE: i64 = 2;
const XL_NO_QUALIFIER: i64 = -4142;
const XL_ALL: i64 = -4104;
const XL_CONTENTS: i64 = 2;
const XL_FORMATS: i64 = -4122;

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

/// `XlColumnDataType`, without the Taiwanese date.
fn split_column(value: i64) -> Option<SplitColumn> {
    Some(match value {
        1 => SplitColumn::General,
        2 => SplitColumn::Text,
        3 => SplitColumn::Date(DateOrder::Mdy),
        4 => SplitColumn::Date(DateOrder::Dmy),
        5 => SplitColumn::Date(DateOrder::Ymd),
        6 => SplitColumn::Date(DateOrder::Myd),
        7 => SplitColumn::Date(DateOrder::Dym),
        8 => SplitColumn::Date(DateOrder::Ydm),
        9 => SplitColumn::Skip,
        _ => return None,
    })
}

/// `FieldInfo`: pairs of a column's number, or of the character it starts at, and its data type. They come as an array
/// of arrays, as a matrix of two columns, or as one pair.
fn field_info(value: &AutoValue) -> Result<Vec<(i64, i64)>, AutoError> {
    let AutoValue::Array(array) = value else {
        return if matches!(value, AutoValue::Missing | AutoValue::Empty) { Ok(Vec::new()) } else { Err(geometry::type_mismatch()) };
    };
    let pair = |values: &[AutoValue]| match values {
        [place, kind] => Ok((geometry::integer(place)?, geometry::integer(kind)?)),
        _ => Err(geometry::type_mismatch()),
    };
    if array.values.iter().any(|value| matches!(value, AutoValue::Array(_))) {
        return array.values.iter().map(|value| match value {
            AutoValue::Array(one) => pair(&one.values),
            _ => Err(geometry::type_mismatch()),
        }).collect();
    }
    array.values.chunks(2).map(pair).collect()
}

impl WorkbookAutomation {
    pub(super) fn register_list_rows(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "RemoveDuplicates", InvokeKind::Method, Self::range_remove_duplicates);
        handlers.on("Range", "Subtotal", InvokeKind::Method, Self::range_subtotal);
        handlers.on("Range", "RemoveSubtotal", InvokeKind::Method, Self::range_remove_subtotal);
        handlers.on("Range", "TextToColumns", InvokeKind::Method, Self::range_text_to_columns);
        handlers.on("Sheets", "FillAcrossSheets", InvokeKind::Method, Self::sheets_fill_across);
    }

    /// Commits what `plan` prepares for the range; nothing when there is nothing to change.
    fn change_list(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        plan: impl Fn(&HostSession, GridArea) -> Result<Vec<crate::CellEdit>, AutoError>,
    ) -> Result<(), AutoError> {
        self.change_list_from(target, call, |session, area| Ok((plan(session, area)?, None)))
    }

    /// [`Self::change_list`], with where the formulas of the edits come from.
    fn change_list_from(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        plan: impl Fn(&HostSession, GridArea) -> Result<(Vec<crate::CellEdit>, Option<crate::ShownFrom>), AutoError>,
    ) -> Result<(), AutoError> {
        let unchanged = std::cell::Cell::new(false);
        let guard = |session: &HostSession, area: GridArea| {
            self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Sheet, || match call.member.name.as_str() {
                "RemoveDuplicates" => refused("Application-defined or object-defined error".into()),
                _ => super::protection::protected_command(),
            })
        };
        let done = self.mutate_range_guarded(target, call, super::OWNER, guard, |session, range| {
            let (edits, from) = plan(session, range.areas()[0])?;
            if edits.is_empty() {
                unchanged.set(true);
                return Err(refused(String::new()));
            }
            Ok(match from {
                Some(from) => SessionCommand::EditFrom { edits, sources: vec![from] },
                None => SessionCommand::Edit { edits },
            })
        });
        match done {
            Err(_) if unchanged.get() => Ok(()),
            done => done.map(|_| ()),
        }
    }

    /// The range must be on a worksheet of the collection.
    fn sheets_fill_across(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let wrong = || refused("FillAcrossSheets method of Sheets class failed".into());
        let AutoValue::Object(range) = call.arg(0) else { return Err(geometry::type_mismatch()) };
        let what = match choice(call.arg(1), XL_ALL)? {
            XL_ALL => FillAcross::All,
            XL_CONTENTS => FillAcross::Contents,
            XL_FORMATS => FillAcross::Formats,
            _ => return Err(wrong()),
        };
        let sheets: Vec<_> = {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let listed = self.listed(target, &meta);
            listed.iter().map(|sheet| sheet.id()).filter(|sheet| !meta.chart_sheets.contains(sheet)).collect()
        };
        self.change_list(range, call, |session, area| {
            let locked = |sheet: &SheetId| *sheet != area.sheet() && session.host().sheet_contents_protected(*sheet);
            if !sheets.contains(&area.sheet()) || sheets.iter().any(locked) {
                return Err(wrong());
            }
            crate::prepare_fill_across(session.host(), &[area], &sheets, what).map_err(refused)
        })?;
        Ok(AutoValue::Empty)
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
        self.change_list_from(target, call, |session, area| {
            session.prepare_remove_duplicates(area, &columns, header).map(|(edits, _, from)| (edits, from)).map_err(refused)
        })?;
        Ok(AutoValue::Empty)
    }

    fn range_subtotal(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() < 3 || call.args.len() > 6 {
            return Err(geometry::bad_count());
        }
        let wrong = || refused("Subtotal method of Range class failed".into());
        let below = match choice(call.arg(5), XL_SUMMARY_BELOW)? {
            // Excel's macro recorder writes True.
            XL_SUMMARY_BELOW | -1 => true,
            XL_SUMMARY_ABOVE => false,
            _ => return Err(wrong()),
        };
        let asked = Subtotals {
            by: columns(call.arg(0))?.first().copied().ok_or_else(wrong)?,
            function: function(geometry::integer(call.arg(1))?).ok_or_else(wrong)?,
            columns: columns(call.arg(2))?,
            replace: geometry::flag(call.arg(3), true)?,
            page_breaks: geometry::flag(call.arg(4), false)?,
            below,
        };
        self.change_list(target, call, |session, area| session.prepare_subtotals(area, &asked).map_err(refused))?;
        Ok(AutoValue::Bool(true))
    }

    fn range_remove_subtotal(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !call.args.is_empty() {
            return Err(geometry::bad_count());
        }
        self.change_list(target, call, |session, area| session.prepare_subtotals_removed(area).map_err(refused))?;
        Ok(AutoValue::Bool(true))
    }

    /// Cells that hold something are written over: a program gets no question.
    fn range_text_to_columns(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let wrong = || refused("TextToColumns method of Range class failed".into());
        if call.args.len() > 14 {
            return Err(geometry::bad_count());
        }
        // DecimalSeparator and ThousandsSeparator: the first character counts.
        let separator = |index: usize| match call.arg(index) {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            AutoValue::Text(text) => Ok(text.to_string_lossy().chars().next()),
            _ => Err(wrong()),
        };
        let (decimal, thousands) = (separator(11)?, separator(12)?);
        let trailing_minus = geometry::flag(call.arg(13), false)?;
        let to = match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => None,
            AutoValue::Object(ObjectRef { key: ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. }, .. })
                if self.owns_range(held) => Some(held.clone()),
            _ => return Err(wrong()),
        };
        let info = field_info(call.arg(10))?;
        let kind = |value: i64| split_column(value).ok_or_else(wrong);
        let mut reads = Vec::new();
        let split = match choice(call.arg(1), XL_DELIMITED)? {
            XL_DELIMITED => {
                let mut delimiters = String::new();
                for (index, delimiter) in [(4, "\t"), (5, ";"), (6, ","), (7, " ")] {
                    if geometry::flag(call.arg(index), false)? {
                        delimiters.push_str(delimiter);
                    }
                }
                if geometry::flag(call.arg(8), false)? {
                    let AutoValue::Text(other) = call.arg(9) else { return Err(wrong()) };
                    delimiters.extend(other.to_string_lossy().chars().next());
                }
                for (column, read) in info {
                    let index = usize::try_from(column - 1).ok().filter(|index| *index < 16_384).ok_or_else(wrong)?;
                    if reads.len() <= index {
                        reads.resize(index + 1, SplitColumn::General);
                    }
                    reads[index] = kind(read)?;
                }
                let qualifier = match choice(call.arg(2), XL_DOUBLE_QUOTE)? {
                    XL_DOUBLE_QUOTE => Some('"'),
                    XL_SINGLE_QUOTE => Some('\''),
                    XL_NO_QUALIFIER => None,
                    _ => return Err(wrong()),
                };
                TextSplit::Delimited { delimiters, join: geometry::flag(call.arg(3), false)?, qualifier }
            }
            XL_FIXED_WIDTH => {
                let mut fields = info;
                fields.sort_unstable();
                let mut breaks = Vec::new();
                for (index, (start, read)) in fields.into_iter().enumerate() {
                    let start = u16::try_from(start).map_err(|_| wrong())?;
                    if index == 0 && start > 0 {
                        // The characters before the first column that is named are a column too.
                        reads.push(SplitColumn::General);
                    }
                    if start > 0 {
                        breaks.push(start);
                    }
                    reads.push(kind(read)?);
                }
                TextSplit::Fixed { breaks }
            }
            _ => return Err(wrong()),
        };
        self.change_list(target, call, |session, area| {
            let to = match &to {
                Some(held) => self.resolve(&mut Access::Session(session, false), held)?.areas()[0].first(),
                None => area.first(),
            };
            let mut fields = session.split_fields(area, to, &split, &reads, true).map_err(refused)?;
            if let Some(profile) = session.host().entry_environment().profile {
                let of = |text: &str| text.chars().next();
                let from = (
                    decimal.or_else(|| of(profile.decimal_separator)).unwrap_or('.'),
                    thousands.or_else(|| of(profile.thousands_separator)).unwrap_or(','),
                );
                for field in fields.iter_mut().filter(|field| !field.as_text) {
                    let minus = trailing_minus && crate::text_file::has_trailing_minus(&field.text);
                    if (minus || decimal.is_some() || thousands.is_some())
                        && let Some(number) = crate::text_file::number_text(
                            &field.text, from, minus, (profile.decimal_separator, profile.thousands_separator),
                        )
                    {
                        field.text = number;
                    } else if (decimal.is_some() || thousands.is_some())
                        && !field.as_date
                        && field.text.contains(|c: char| c.is_ascii_digit())
                        && field.text.chars().all(|c| c.is_ascii_digit() || ".,-+ ".contains(c))
                    {
                        // No number with these separators, so none at all (Excel 16.0.20729).
                        field.as_text = true;
                    }
                }
            }
            for field in &fields {
                self.guard_area(session, GridArea::cell(field.at))?;
            }
            session.prepare_split_text(&fields).map_err(refused)
        })?;
        Ok(AutoValue::Bool(true))
    }
}
