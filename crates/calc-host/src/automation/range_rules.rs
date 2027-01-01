//! What is attached to cells beside their value and format: data validation, notes (`Comment`) and hyperlinks
//! (dc-jiaqa). A validation, note or link is named by its cells, so it stays with them when rows are inserted.
use super::range_edits::{optional_bool, optional_number};
use super::range_facts::RANGES;
use super::report::{report, text_arg};
use super::*;
use crate::{CellEdit, ReviewNote};
use calc_doc_model::{ReviewLink, Validation};
use calc_object_model::{NotePart, ReportItem};

/// In the order of XlDVType, XlFormatConditionOperator (from 1) and XlDVAlertStyle (from 1).
const KINDS: [&str; 8] = ["none", "whole", "decimal", "list", "date", "time", "textLength", "custom"];
const OPERATORS: [&str; 8] = [
    "between", "notBetween", "equal", "notEqual", "greaterThan", "lessThan", "greaterThanOrEqual", "lessThanOrEqual",
];
const ALERTS: [&str; 3] = ["stop", "warning", "information"];

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn choice(value: &AutoValue, default: &str, choices: &[&str], from: i64) -> Result<String, AutoError> {
    if matches!(value, AutoValue::Missing | AutoValue::Empty) {
        return Ok(default.to_owned());
    }
    let index = usize::try_from(geometry::integer(value)? - from).map_err(|_| refused())?;
    choices.get(index).map(|name| (*name).to_owned()).ok_or_else(refused)
}

fn position(choices: &[&str], held: &str, from: i32) -> AutoValue {
    AutoValue::I4(choices.iter().position(|name| *name == held).map_or(from, |index| index as i32 + from))
}

fn tuple(area: &GridArea) -> (u32, u32, u32, u32) {
    (area.first().row(), area.first().column(), area.last().row(), area.last().column())
}

fn stands_on(rule: &Validation, area: &GridArea) -> Vec<GridArea> {
    rule.areas.iter()
        .filter_map(|&(top, left, bottom, right)| {
            let corner = |row, column| CellKey::new(area.sheet(), row, column).ok();
            GridArea::new(corner(top, left)?, corner(bottom, right)?).ok()?.intersection(*area)
        })
        .collect()
}

/// Whether a comment of the object model: a note. Threaded comments are `CommentsThreaded`.
pub(super) fn is_note(note: &ReviewNote) -> bool {
    !note.compatibility && !note.source.as_ref().is_some_and(|source| source.threaded())
}

/// XlIMEMode, by the names a file has.
const INPUT_METHODS: [&str; 11] = [
    "noControl", "on", "off", "disabled", "hiragana", "fullKatakana", "halfKatakana", "fullAlpha", "halfAlpha", "fullHangul", "halfHangul",
];

/// A rule is neither made nor changed on a sheet with protected contents, also in open cells and with UserInterfaceOnly;
/// deleting it is free (Excel 16.0.20729).
fn validation_open(session: &HostSession, range: &ReferenceLike) -> Result<(), AutoError> {
    let held = session.host().held_protection(range.sheet()).is_some_and(|held| held.contents);
    if held { Err(refused()) } else { Ok(()) }
}

impl WorkbookAutomation {
    pub(super) fn register_range_rules(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        for (member, interface) in [("Validation", "Validation"), ("Hyperlinks", "Hyperlinks")] {
            let handler: calc_object_model::Handler<Self> = match interface {
                "Validation" => |m, t, c| m.component(t, c, "Validation"),
                _ => |m, t, c| m.component(t, c, "Hyperlinks"),
            };
            handlers.on("Range", member, Get, handler);
        }
        handlers.on("Validation", "Add", Method, Self::validation_add);
        handlers.on("Validation", "Modify", Method, Self::validation_modify);
        handlers.on("Validation", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.edit_range(t, c, |_, session, range| {
                crate::copy_metadata::prepare_clear_validations(session.host(), range)
                    .map_err(|why| AutoError::not_modelled(format!("Validation.Delete: {why}"), RANGES))
            })
        });
        handlers.on("Validation", "Type", Get, |m, t, c| m.validation(t, c, |rule| position(&KINDS, &rule.kind, 0)));
        handlers.on("Validation", "Operator", Get, |m, t, c| m.validation(t, c, |rule| position(&OPERATORS, &rule.operator, 1)));
        handlers.on("Validation", "AlertStyle", Get, |m, t, c| m.validation(t, c, |rule| position(&ALERTS, &rule.error_style, 1)));
        handlers.on("Validation", "Formula1", Get, |m, t, c| m.validation(t, c, |rule| shown(rule, rule.formula1.as_deref())));
        handlers.on("Validation", "Formula2", Get, |m, t, c| m.validation(t, c, |rule| shown(rule, rule.formula2.as_deref())));
        handlers.on("Validation", "Value", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let host = Self::session_of(access, c)?.host();
                // Only the upper left cell counts, also where the others have another rule (Microsoft's remarks on
                // Validation.Value).
                let valid = range.areas().first().map_or(Ok(true), |area| host.shows_valid(area.first()));
                valid.map(AutoValue::Bool).map_err(|why| AutoError::not_modelled(format!("Validation.Value: {why}"), RANGES))
            })
        });
        macro_rules! flags { ($($member:literal, $field:ident);*) => {$(
            handlers.on("Validation", $member, Get, |m, t, c| m.validation(t, c, |rule| AutoValue::Bool(rule.$field)));
            handlers.on("Validation", $member, Put, |m, t, c| {
                let on = geometry::boolean(c.arg(0))?;
                m.change_validation(t, c, |_, _, rule| { rule.$field = on; Ok(()) })
            });
        )*} }
        flags!("IgnoreBlank", allow_blank; "InCellDropdown", in_cell_dropdown; "ShowError", show_error; "ShowInput", show_input);
        macro_rules! texts { ($($member:literal, $field:ident, $most:literal);*) => {$(
            handlers.on("Validation", $member, Get, |m, t, c| {
                // Empty where no rule stands (Excel 16.0.20729).
                match m.validation(t, c, |rule| AutoValue::text(rule.$field.as_deref().unwrap_or_default())) {
                    Err(error) if error == refused() => Ok(AutoValue::text("")),
                    answer => answer,
                }
            });
            handlers.on("Validation", $member, Put, |m, t, c| {
                let text = text_arg(c.arg(0))?;
                if text.encode_utf16().count() > $most {
                    return Err(refused());
                }
                m.change_validation(t, c, |_, _, rule| { rule.$field = (!text.is_empty()).then(|| text.clone()); Ok(()) })
            });
        )*} }
        handlers.on("Validation", "IMEMode", Get, |m, t, c| {
            m.validation(t, c, |rule| AutoValue::I4(rule.ime_mode.as_ref().and_then(|mode| INPUT_METHODS.iter().position(|held| held == mode)).unwrap_or(0) as i32))
        });
        handlers.on("Validation", "IMEMode", Put, |m, t, c| {
            let mode = usize::try_from(geometry::integer(c.arg(0))?).ok().and_then(|mode| INPUT_METHODS.get(mode));
            let Some(mode) = mode else { return Ok(AutoValue::Empty) };
            m.change_validation(t, c, |_, _, rule| { rule.ime_mode = (*mode != "noControl").then(|| (*mode).to_owned()); Ok(()) })
        });
        texts!("ErrorTitle", error_title, 32; "ErrorMessage", error, 255; "InputTitle", prompt_title, 32; "InputMessage", prompt, 255);

        handlers.on("Range", "AddComment", Method, Self::add_comment);
        handlers.on("Range", "Comment", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let at = range.areas()[0].first();
                let host = Self::session_of(access, c)?.host();
                let held = host.model().definitions().review_notes(at.sheet()).iter().any(|note| note.at == at && is_note(note));
                if held { m.comment_at(access, at) } else { Ok(AutoValue::Empty) }
            })
        });
        handlers.on("Range", "NoteText", Method, Self::note_text);
        handlers.on("Worksheet", "Comments", Get, |m, t, c| m.sheet_part(t, c, "Comments", ReportItem::Comments));
        handlers.on("Comments", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, _| Ok(AutoValue::I4(comment_cells(session.host(), sheet).len() as i32)))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("Comments", member, kind, |m, t, c| {
                let index = geometry::integer(c.arg(0))?;
                let at = m.read_host(t, |session, sheet, _| {
                    usize::try_from(index - 1).ok()
                        .and_then(|index| comment_cells(session.host(), sheet).get(index).copied())
                        .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))
                })?;
                m.with_target(t, |access, _| m.comment_at(access, at))
            });
        }
        handlers.on("Comment", "Text", Method, Self::comment_text);
        handlers.on("Comment", "Author", Get, |m, t, c| m.comment(t, c, |note| AutoValue::text(&note.author)));
        handlers.on("Comment", "Visible", Get, |m, t, c| m.comment(t, c, |note| AutoValue::Bool(note.shown)));
        handlers.on("Comment", "Visible", Put, |m, t, c| {
            let shown = geometry::boolean(c.arg(0))?;
            m.change_comment(t, c, |_, note| {
                note.shown = shown;
                Ok(())
            })
        });
        handlers.on("Comment", "Shape", Get, |m, t, c| {
            no_args(c)?;
            let workbook = m.workbook_identity()?;
            m.with_range(t, |access, _, range, _| {
                let at = Self::noted_cell(Self::session_of(access, c)?, t, range)?;
                Ok(report(workbook, at.sheet(), "Shape", ReportItem::Note(at, NotePart::Box)))
            })
        });
        handlers.on("Comment", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.edit_range(t, c, |_, session, range| {
                let at = Self::noted_cell(session, t, range)?;
                crate::prepare_clear(session.host(), &ReferenceLike::cell(at), crate::ClearWhat::Notes)
                    .map_err(|why| AutoError::not_modelled(format!("Comment.Delete: {why}"), RANGES))
            })
        });
        handlers.on("Comment", "Parent", Get, |m, t, c| m.found_range(t, c, |_, _, range| Ok(range.clone())));
        handlers.on("Comment", "Next", Method, |m, t, c| m.comment_beside(t, c, 1));
        handlers.on("Comment", "Previous", Method, |m, t, c| m.comment_beside(t, c, -1));

        handlers.on("Worksheet", "Hyperlinks", Get, |m, t, c| m.sheet_part(t, c, "Hyperlinks", ReportItem::Hyperlinks));
        handlers.on("Hyperlinks", "Add", Method, Self::add_hyperlink);
        handlers.on("Hyperlinks", "Count", Get, |m, t, c| {
            no_args(c)?;
            let cells = m.with_target(t, |access, _| Ok(AutoValue::I4(m.link_areas(access, t, c)?.len() as i32)))?;
            Ok(AutoValue::I4(geometry::integer(&cells)? as i32 + m.linked_shapes(t)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("Hyperlinks", member, Get, |m, t, c| {
                let shapes = m.linked_shapes(t)?;
                m.with_target(t, |access, _| {
                    let index = geometry::integer(c.arg(0))?;
                    let areas = m.link_areas(access, t, c)?;
                    // The links of the shapes come after those of the cells.
                    if let Some(shape) = usize::try_from(index - 1).ok().and_then(|at| shapes.get(at.checked_sub(areas.len())?)) {
                        return Ok(shape.clone());
                    }
                    let area = usize::try_from(index - 1).ok().and_then(|index| areas.get(index))
                        .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                    m.component_at(access, &ReferenceLike::area(*area), "Hyperlink")
                })
            });
        }
        handlers.on("Hyperlinks", "Delete", Method, Self::delete_hyperlinks);
        handlers.on("Hyperlink", "Delete", Method, Self::delete_hyperlinks);
        handlers.on("Hyperlink", "Range", Get, |m, t, c| m.found_range(t, c, |_, _, range| Ok(range.clone())));
        handlers.on("Hyperlink", "Parent", Get, |m, t, c| m.found_range(t, c, |_, _, range| Ok(range.clone())));
        handlers.on("Hyperlink", "Type", Get, |_, _, c| no_args(c).map(|()| AutoValue::I4(0)));
        handlers.on("Hyperlink", "Address", Get, |m, t, c| m.link(t, c, |link| link.target.clone()));
        handlers.on("Hyperlink", "SubAddress", Get, |m, t, c| m.link(t, c, |link| link.location.clone()));
        handlers.on("Hyperlink", "ScreenTip", Get, |m, t, c| m.link(t, c, |link| link.tooltip.clone()));
        handlers.on("Hyperlink", "Name", Get, |m, t, c| m.link(t, c, |link| link.display.clone().or_else(|| link.target.clone())));
        handlers.on("Hyperlink", "TextToDisplay", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let at = range.areas()[0].first();
                let host = Self::session_of(access, c)?.host();
                // Only a text has one: a number and the text of a formula give an empty text (Excel 16.0.20729).
                if !matches!(host.model().cell(at), Some(calc_doc_model::CellInput::Text(_))) {
                    return Ok(AutoValue::text(""));
                }
                let page = crate::project(host, &ProjectionRequest { cells: vec![at] })
                    .map_err(|why| AutoError::not_modelled(format!("Hyperlink.TextToDisplay: {why}"), RANGES))?;
                Ok(AutoValue::text(&Self::text_in_width(host, &page.cells()[0], at, None)?))
            })
        });
        handlers.on("Hyperlink", "TextToDisplay", Put, |m, t, c| {
            let text = text_arg(c.arg(0))?;
            m.edit_range(t, c, |_, session, range| {
                // A locked cell keeps its content without an error, with UserInterfaceOnly too (Excel 16.0.20729).
                if locked_in_place(session, range)? {
                    return Ok(Vec::new());
                }
                cell_text(session, range.areas()[0].first(), &text)
            })
        });
        handlers.on("Hyperlink", "Address", Put, |m, t, c| m.change_hyperlink(t, c, |link, text| link.target = text));
        handlers.on("Hyperlink", "SubAddress", Put, |m, t, c| m.change_hyperlink(t, c, |link, text| link.location = text));
        handlers.on("Hyperlink", "ScreenTip", Put, |m, t, c| m.change_hyperlink(t, c, |link, text| link.tooltip = text));
    }

    /// An object that is about the cells of the range.
    fn component(&self, target: &ObjectRef, call: &Call<'_>, interface: &str) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| self.component_at(access, range, interface))
    }

    pub(super) fn component_at(&self, access: &mut Access<'_>, range: &ReferenceLike, interface: &str) -> Reply {
        Ok(AutoValue::Object(object(interface, ObjectKey::RangeFormat(self.retain_range(access, range)?))))
    }

    /// The link of the cell `at`, for the handlers of an event.
    pub fn event_hyperlink(&self, session: &HostSession, at: CellKey) -> Result<ObjectRef, AutoError> {
        self.context_changed(session);
        let link = session.host().model().definitions().review_links(at.sheet()).iter().find(|link| link.area.contains(at)).ok_or_else(refused)?;
        match self.component_at(&mut Access::Session(session, false), &ReferenceLike::area(link.area), "Hyperlink")? {
            AutoValue::Object(link) => Ok(link),
            _ => unreachable!("a component is an object"),
        }
    }

    /// An object a worksheet has one of.
    pub(super) fn sheet_part(&self, target: &ObjectRef, call: &Call<'_>, interface: &str, item: ReportItem) -> Reply {
        no_args(call)?;
        self.with_target(target, |_, meta| {
            let ObjectKey::Worksheet { sheet, .. } = target.key else { return Err(geometry::type_mismatch()) };
            Ok(report(meta.workbook, sheet, interface, item.clone()))
        })
    }

    /// The validation of the range: the one that covers it all. Without one every member but the texts is 1004.
    fn validation(&self, target: &ObjectRef, call: &Call<'_>, read: impl Fn(&Validation) -> AutoValue) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| {
            let host = Self::session_of(access, call)?.host();
            let first = range.areas()[0].first();
            let rule = host.model().definitions().validations(range.sheet()).iter()
                .find(|rule| !stands_on(rule, &GridArea::cell(first)).is_empty())
                .ok_or_else(refused)?;
            // The formulas as they read from the range's first cell, whatever the active cell is (Excel 16.0.20625).
            let from = CellKey::new(range.sheet(), rule.areas[0].0, rule.areas[0].1).map_err(|_| refused())?;
            if from == first {
                return Ok(read(rule));
            }
            let mut rule = rule.clone();
            rebase(host, &mut rule, from, first)?;
            Ok(read(&rule))
        })
    }

    /// Change the rule of the range's cells, on those cells.
    fn change_validation(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        change: impl Fn(&HostSession, SheetId, &mut Validation) -> Result<(), AutoError>,
    ) -> Reply {
        self.edit_range(target, call, |_, session, range| {
            validation_open(session, range)?;
            let sheet = range.sheet();
            let rules = session.host().model().definitions().validations(sheet);
            let index = rules.iter()
                .position(|rule| {
                    range.areas().iter().all(|area| {
                        stands_on(rule, area).iter().map(|part| part.cell_count()).sum::<u64>() >= area.cell_count()
                    })
                })
                .ok_or_else(refused)?;
            if !crate::validation_editable(&rules[index]) {
                return Err(AutoError::not_modelled("Changing this validation rule of the file", RANGES));
            }
            let areas: Vec<_> = range.areas().iter().map(tuple).collect();
            let mut rule = rules[index].clone();
            if rule.areas == areas {
                change(session, sheet, &mut rule)?;
                let mut rules = rules.to_vec();
                rules[index] = rule;
                return Ok(vec![CellEdit::Validations { sheet, rules }]);
            }
            let from = CellKey::new(sheet, rule.areas[0].0, rule.areas[0].1).map_err(|_| refused())?;
            rule.areas = areas;
            // The formulas it keeps, before the change: those that the macro gives count from the range's first cell already.
            rebase(session.host(), &mut rule, from, range.areas()[0].first())?;
            change(session, sheet, &mut rule)?;
            let rule = calc_doc::copied_validation_source(&rule)
                .map_err(|_| AutoError::not_modelled("Changing part of this validation rule of the file", RANGES))?;
            validation_beside(session.host(), range, rule, call)
        })
    }

    /// The formula of `Validation.Add` as the file keeps it, relative to the first cell of the range.
    fn validation_formula(session: &HostSession, sheet: SheetId, value: &AutoValue, list: bool) -> Result<Option<String>, AutoError> {
        let text = match value {
            AutoValue::Missing | AutoValue::Empty => return Ok(None),
            AutoValue::Text(_) => value.as_text().unwrap_or_default(),
            AutoValue::Date(serial) => return Ok(Some(serial.to_string())),
            value => return Ok(Some(super::report_draw::number(value)?.to_string())),
        };
        if text.is_empty() {
            return Ok(None);
        }
        if text.encode_utf16().count() > 255 {
            return Err(refused());
        }
        if let Some(formula) = text.strip_prefix('=') {
            return Ok(Some(session.host().validation_formula_filed(sheet, formula)));
        }
        if list {
            return Ok(Some(format!("\"{}\"", text.replace('"', "\"\""))));
        }
        // A number, date or time typed as text is its value.
        Ok(Some(match crate::entry::program_entry(&text, &session.host().entry_environment()) {
            Ok((Some(crate::CellInput::Number(number)), _)) => number.get().to_string(),
            _ => text,
        }))
    }

    /// The rule as the call's arguments give it. A formula that is left out stays as `rule` has it.
    fn fill_validation(session: &HostSession, sheet: SheetId, call: &Call<'_>, rule: &mut Validation) -> Result<(), AutoError> {
        rule.kind = choice(call.arg(0), &rule.kind, &KINDS, 0)?;
        rule.error_style = choice(call.arg(1), &rule.error_style, &ALERTS, 1)?;
        rule.operator = choice(call.arg(2), &rule.operator, &OPERATORS, 1)?;
        let list = rule.kind == "list";
        let two = matches!(rule.operator.as_str(), "between" | "notBetween") && !matches!(rule.kind.as_str(), "none" | "list" | "custom");
        let formula = |index, held: Option<String>, list| match call.arg(index) {
            given if given.is_missing() => Ok(held),
            given => Self::validation_formula(session, sheet, given, list),
        };
        rule.formula1 = if rule.kind == "none" { None } else { formula(3, rule.formula1.take(), list)? };
        rule.formula2 = if two { formula(4, rule.formula2.take(), false)? } else { None };
        if (rule.kind != "none" && rule.formula1.is_none()) || (two && rule.formula2.is_none()) {
            return Err(refused());
        }
        // Unlike a conditional rule, a validation takes no formula in R1C1 notation (Excel 16.0.20729).
        if [&rule.formula1, &rule.formula2].into_iter().flatten().any(|formula| crate::entry::reads_in_r1c1_only(&format!("={}", formula.trim_start_matches('=')))) {
            return Err(refused());
        }
        let bounds = !matches!(rule.kind.as_str(), "none" | "list" | "custom");
        if bounds && [&rule.formula1, &rule.formula2].into_iter().flatten().any(|formula| session.host().names_several_cells(formula)) {
            return Err(refused());
        }
        Ok(())
    }

    /// `Validation.Add(Type, AlertStyle, Operator, Formula1, Formula2)`: 1004 where a cell already has a validation.
    /// Relative references in the formulas count from the range's first cell, wherever the active cell is
    /// (Excel 16.0.20625).
    fn validation_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 5 {
            return Err(geometry::bad_count());
        }
        self.edit_range(target, call, |_, session, range| {
            validation_open(session, range)?;
            let held = session.host().model().definitions().validations(range.sheet());
            if held.iter().any(|rule| range.areas().iter().any(|area| !stands_on(rule, area).is_empty())) {
                return Err(refused());
            }
            let mut rule = Validation {
                authored_copy: false,
                source: None,
                areas: range.areas().iter().map(tuple).collect(),
                kind: "none".into(),
                operator: "between".into(),
                allow_blank: true,
                show_input: true,
                show_error: true,
                in_cell_dropdown: true,
                error_style: "stop".into(),
                error_title: None,
                error: None,
                prompt_title: None,
                prompt: None,
                ime_mode: None,
                formula1: None,
                formula2: None,
            };
            Self::fill_validation(session, range.sheet(), call, &mut rule)?;
            if session.host().custom_rule_gives_an_error(&rule, range.areas()[0].first()) {
                return Err(refused());
            }
            validation_beside(session.host(), range, rule, call)
        })
    }

    fn validation_modify(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 5 {
            return Err(geometry::bad_count());
        }
        self.change_validation(target, call, |session, sheet, rule| {
            if call.arg(3).is_missing() && call.arg(4).is_missing() {
                rule.kind = choice(call.arg(0), &rule.kind, &KINDS, 0)?;
                rule.error_style = choice(call.arg(1), &rule.error_style, &ALERTS, 1)?;
                rule.operator = choice(call.arg(2), &rule.operator, &OPERATORS, 1)?;
                return Ok(());
            }
            Self::fill_validation(session, sheet, call, rule)
        })
    }

    /// The note of the cell `at` as an object.
    pub(super) fn comment_at(&self, access: &mut Access<'_>, at: CellKey) -> Reply {
        let Access::Session(session, _) = access else {
            return Err(AutoError::not_modelled("Comment inside a worksheet function", RANGES));
        };
        let serial = session.host().model().definitions().review_notes(at.sheet()).iter()
            .find(|note| note.at == at && is_note(note)).ok_or_else(refused)?.serial.get();
        let reference = self.retain_range(access, &ReferenceLike::cell(at))?;
        Ok(AutoValue::Object(object("Comment", ObjectKey::Note { reference, serial })))
    }

    /// The cell of the note that `target` is about: a `Comment` finds its note where a sort has moved it, any other object
    /// has that of the first cell of its `range`.
    fn noted_cell(session: &HostSession, target: &ObjectRef, range: &ReferenceLike) -> Result<CellKey, AutoError> {
        let at = range.areas()[0].first();
        session.host().model().definitions().review_notes(at.sheet()).iter()
            .find(|note| is_note(note) && match &target.key {
                ObjectKey::Note { serial, .. } => note.serial.get() == *serial,
                _ => note.at == at,
            })
            .map(|note| note.at).ok_or_else(refused)
    }

    fn comment(&self, target: &ObjectRef, call: &Call<'_>, read: impl Fn(&ReviewNote) -> AutoValue) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| {
            let session = Self::session_of(access, call)?;
            let at = Self::noted_cell(session, target, range)?;
            session.host().model().definitions().review_notes(at.sheet()).iter()
                .find(|note| note.at == at && is_note(note)).map(&read).ok_or_else(refused)
        })
    }

    pub(super) fn change_comment(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        change: impl Fn(&crate::HostState, &mut ReviewNote) -> Result<(), AutoError>,
    ) -> Reply {
        self.edit_range(target, call, |_, session, range| {
            let at = Self::noted_cell(session, target, range)?;
            let mut notes = session.host().model().definitions().review_notes(at.sheet()).to_vec();
            let note = notes.iter_mut().find(|note| note.at == at && is_note(note)).ok_or_else(refused)?;
            if !note.editable {
                return Err(AutoError::not_modelled("Changing a note with annotations", RANGES));
            }
            change(session.host(), note)?;
            if note.frame.as_ref().is_some_and(|frame| frame.auto_size) {
                crate::review::fit_note(session.host(), note);
            }
            Ok(vec![CellEdit::ReviewNotes { sheet: at.sheet(), notes }])
        })
    }

    /// A new note. A macro may change and take away one of a protected sheet, but add none (mvf1).
    fn put_note(&self, target: &ObjectRef, call: &Call<'_>, text: &str) -> Reply {
        let author = self.runtime().app.user_name.borrow().clone();
        self.edit_range(target, call, |model, session, range| {
            let at = range.areas()[0].first();
            model.guard_edit_as(session, at.sheet(), crate::ProtectedEdit::Objects, || match call.member.name.as_str() {
                "NoteText" => AutoError::excel(1004, "NoteText method of Range class failed"),
                _ => super::protection::protected_sheet(),
            })?;
            crate::review::new_note(session.host(), at, &author, text)
                .map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), RANGES))
        })
    }

    /// `Range.AddComment(Text)`: 1004 for more than one cell or a cell that has a note.
    fn add_comment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let text = match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => String::new(),
            value => Self::entry_of(value)?,
        };
        self.with_range(target, |access, _, range, _| {
            let at = range.areas()[0].first();
            let host = Self::session_of(access, call)?.host();
            let notes = host.model().definitions().review_notes(at.sheet());
            if range.area_count() != 1 || range.areas()[0].cell_count() != 1 || notes.iter().any(|note| note.at == at) {
                return Err(refused());
            }
            Ok(AutoValue::Empty)
        })?;
        self.put_note(target, call, &text)?;
        self.with_range(target, |access, _, range, _| self.comment_at(access, range.areas()[0].first()))
    }

    /// `Comment.Text(Text, Start, Overwrite)`: the note's text after the change, if any.
    fn comment_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 3 {
            return Err(geometry::bad_count());
        }
        if !call.arg(0).is_missing() {
            let text = Self::entry_of(call.arg(0))?;
            let start = match call.arg(1) {
                AutoValue::Missing | AutoValue::Empty => None,
                value => Some(usize::try_from(geometry::integer(value)?.max(1) - 1).unwrap_or(0)),
            };
            let overwrite = optional_bool(call.arg(2), true)?;
            let mut held = false;
            self.with_range(target, |access, _, range, _| {
                held = notes_held(Self::session_of(access, call)?, range.sheet());
                Ok(AutoValue::Empty)
            })?;
            if held {
                return self.comment(target, &call.with(Vec::new()), |note| AutoValue::text(&note.text));
            }
            self.change_comment(target, call, |_, note| {
                let next = match start {
                    None => text.clone(),
                    Some(start) => {
                        let held: Vec<char> = note.text.chars().collect();
                        let start = start.min(held.len());
                        let kept: String = held[..start].iter().collect();
                        let rest: String = if overwrite { String::new() } else { held[start..].iter().collect() };
                        format!("{kept}{text}{rest}")
                    }
                };
                note.replace_text(next);
                Ok(())
            })?;
        }
        self.comment(target, &call.with(Vec::new()), |note| AutoValue::text(&note.text))
    }

    /// `Range.NoteText(Text, Start, Length)`: reads the note, or writes one.
    fn note_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 3 {
            return Err(geometry::bad_count());
        }
        let held = self.with_range(target, |access, _, range, _| {
            let at = range.areas()[0].first();
            let host = Self::session_of(access, call)?.host();
            let note = host.model().definitions().review_notes(at.sheet()).iter().find(|note| note.at == at && is_note(note));
            Ok(note.map_or(AutoValue::Empty, |note| AutoValue::text(&note.text)))
        })?;
        let held = held.as_text();
        let start = usize::try_from(optional_number(call.arg(1), 1)?.max(1) - 1).unwrap_or(0);
        let length = usize::try_from(optional_number(call.arg(2), i64::from(i32::MAX))?.max(0)).unwrap_or(0);
        let characters: Vec<char> = held.as_deref().unwrap_or_default().chars().collect();
        if call.arg(0).is_missing() {
            return Ok(AutoValue::text(&characters.iter().skip(start).take(length).collect::<String>()));
        }
        let text = Self::entry_of(call.arg(0))?;
        let kept: String = characters.iter().take(start).collect();
        let rest: String = characters.iter().skip(start.saturating_add(length)).collect();
        let text = format!("{kept}{text}{rest}");
        self.with_range(target, |access, _, range, _| {
            if notes_held(Self::session_of(access, call)?, range.sheet()) { Err(AutoError::excel(1004, "NoteText method of Range class failed")) } else { Ok(AutoValue::Empty) }
        })?;
        if held.is_some() {
            self.change_comment(target, call, |_, note| {
                note.replace_text(text.clone());
                Ok(())
            })?;
        } else {
            self.put_note(target, call, &text)?;
        }
        Ok(AutoValue::text(&text))
    }

    fn comment_beside(&self, target: &ObjectRef, call: &Call<'_>, step: isize) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| {
            let session = Self::session_of(access, call)?;
            let at = Self::noted_cell(session, target, range)?;
            let cells = comment_cells(session.host(), at.sheet());
            let next = cells.iter().position(|cell| *cell == at)
                .and_then(|index| index.checked_add_signed(step)).and_then(|index| cells.get(index).copied());
            match next {
                Some(at) => self.comment_at(access, at),
                None => Ok(AutoValue::Empty),
            }
        })
    }

    /// The links a `Hyperlinks` or `Hyperlink` is about.
    fn link_areas(&self, access: &mut Access<'_>, target: &ObjectRef, call: &Call<'_>) -> Result<Vec<GridArea>, AutoError> {
        let (sheet, within) = match &target.key {
            ObjectKey::Report { sheet, .. } => (*sheet, vec![GridArea::full_sheet(*sheet)]),
            ObjectKey::RangeFormat(held) => {
                let range = self.resolve(access, held)?;
                (range.sheet(), range.areas().to_vec())
            }
            _ => return Err(geometry::type_mismatch()),
        };
        let host = Self::session_of(access, call)?.host();
        Ok(host.model().definitions().review_links(sheet).iter().map(|link| link.area)
            .filter(|area| within.iter().any(|part| part.intersection(*area).is_some())).collect())
    }

    fn link(&self, target: &ObjectRef, call: &Call<'_>, read: impl Fn(&ReviewLink) -> Option<String>) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| {
            let host = Self::session_of(access, call)?.host();
            let link = host.model().definitions().review_links(range.sheet()).iter()
                .find(|link| link.area.contains(range.areas()[0].first())).ok_or_else(refused)?;
            Ok(AutoValue::text(&read(link).unwrap_or_default()))
        })
    }

    /// Address, SubAddress and ScreenTip change on a protected sheet too (Excel 16.0.20729).
    fn change_hyperlink(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ReviewLink, Option<String>)) -> Reply {
        let text = Some(text_arg(call.arg(0))?).filter(|text| !text.is_empty());
        self.edit_range(target, call, |_, session, range| {
            let sheet = range.sheet();
            let mut links = session.host().model().definitions().review_links(sheet).to_vec();
            let link = links.iter_mut().find(|link| link.area.contains(range.areas()[0].first())).ok_or_else(refused)?;
            change(link, text.clone());
            Ok(vec![CellEdit::ReviewLinks { sheet, links }])
        })
    }

    /// `Hyperlinks.Add(Anchor, Address, SubAddress, ScreenTip, TextToDisplay)`: the cells take the Hyperlink style.
    fn add_hyperlink(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() < 2 || call.args.len() > 5 {
            return Err(geometry::bad_count());
        }
        let anchor = match call.arg(0) {
            AutoValue::Object(anchor @ ObjectRef { key: ObjectKey::Range(_) | ObjectKey::RangeView { .. }, .. }) => anchor.clone(),
            AutoValue::Object(shape @ ObjectRef { key: ObjectKey::Report { item: ReportItem::Shape(_), .. }, .. }) => {
                return self.add_shape_link(shape, call);
            }
            _ => return Err(geometry::type_mismatch()),
        };
        let optional = Self::link_text;
        let (mut address, mut location) = (optional(call.arg(1))?, optional(call.arg(2))?);
        if let Some(inside) = address.as_deref().and_then(|address| address.strip_prefix('#')).map(str::to_owned) {
            address = None;
            location = location.or(Some(inside));
        }
        if address.is_none() && location.is_none() {
            return Err(refused());
        }
        let tip = optional(call.arg(3))?;
        let display = optional(call.arg(4))?;
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        self.edit_range(&anchor, call, |model, session, range| {
            guard_links(model, session, range)?;
            // With AllowInsertingHyperlinks open cells take links (Excel 16.0.20729).
            if Self::protects_from_macros(session, range.sheet()) && locked_in_place(session, range)? {
                return Err(refused());
            }
            let host = session.host();
            let sheet = range.sheet();
            let mut links = crate::copy_metadata::prepare_clear_links(host, range)
                .map_err(|why| AutoError::not_modelled(format!("Hyperlinks.Add: {why}"), RANGES))?
                .into_iter()
                .find_map(|edit| match edit { CellEdit::ReviewLinks { links, .. } => Some(links), _ => None })
                .unwrap_or_else(|| host.model().definitions().review_links(sheet).to_vec());
            let first = range.areas()[0].first();
            let mut edits = Vec::new();
            let shown = display.clone().or_else(|| {
                let empty = host.model().cell(first).is_none();
                empty.then(|| match (&address, &location) {
                    (Some(address), Some(location)) => format!("{address} - {location}"),
                    (one, other) => one.clone().or_else(|| other.clone()).unwrap_or_default(),
                })
            });
            if let Some(text) = &shown
                && takes_link_text(session, first)?
            {
                edits.extend(cell_text(session, first, text)?);
            }
            links.extend(range.areas().iter().map(|area| ReviewLink {
                area: *area,
                source: None,
                target: address.clone(),
                location: location.clone(),
                display: shown.clone(),
                tooltip: tip.clone(),
            }));
            edits.push(CellEdit::ReviewLinks { sheet, links });
            Ok(edits)
        })?;
        self.put_named_style(&anchor, call, "Hyperlink")?;
        self.component(&anchor, &call.with(Vec::new()), "Hyperlink")
    }

    pub(super) fn link_text(value: &AutoValue) -> Result<Option<String>, AutoError> {
        match value {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            value => Self::entry_of(value).map(|text| Some(text).filter(|text| !text.is_empty())),
        }
    }

    /// `Hyperlinks.Delete` and `Hyperlink.Delete` take the link and the cells' format away; the text stays.
    fn delete_hyperlinks(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        for shape in self.linked_shapes(target)? {
            if let AutoValue::Object(shape) = shape {
                self.invoke_named(&shape, "Delete", InvokeKind::Method, &[])?;
            }
        }
        let mut areas = Vec::new();
        self.with_target(target, |access, _| {
            areas = self.link_areas(access, target, call)?;
            Ok(AutoValue::Empty)
        })?;
        let Ok(range) = ReferenceLike::from_areas(areas) else { return Ok(AutoValue::Empty) };
        let cells = self.with_access(|mut access| self.acquire(&mut access, &range, RangeAxis::Cells))?;
        let AutoValue::Object(cells) = cells else { return Err(geometry::type_mismatch()) };
        self.edit_range(&cells, call, |_, session, range| {
            // Open cells give theirs away; locked ones keep them, with UserInterfaceOnly too (Excel 16.0.20729).
            if locked_in_place(session, range)? {
                return Err(super::protection::protected_sheet());
            }
            crate::prepare_clear(session.host(), range, crate::ClearWhat::LinksAndFormats)
                .map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), RANGES))
        })
    }
}

/// Whether the text of a new link comes into the cell: it does into an empty cell and over a text, but numbers, formulas,
/// logical values, errors and locked cells of a protected sheet stay (Excel 16.0.20729).
fn takes_link_text(session: &HostSession, at: CellKey) -> Result<bool, AutoError> {
    use calc_doc_model::CellInput;
    let free = session.host().model().cell(at).is_none_or(|cell| matches!(cell, CellInput::Text(_)));
    Ok(free && !locked_in_place(session, &ReferenceLike::cell(at))?)
}

/// Whether the sheet's protection holds one of the cells, whoever changes them.
pub(super) fn locked_in_place(session: &HostSession, range: &ReferenceLike) -> Result<bool, AutoError> {
    session.host().protection_refuses_for(range.sheet(), crate::Editor::Person, crate::ProtectedEdit::Cells(range.areas()))
        .map_err(|reason| AutoError::not_modelled(reason, RANGES))
}

/// Whether protection keeps the texts of the sheet's notes, which is no error and holds with UserInterfaceOnly too
/// (Excel 16.0.20729).
fn notes_held(session: &HostSession, sheet: SheetId) -> bool {
    session.host().held_protection(sheet).is_some_and(|held| held.objects)
}

fn guard_links(model: &WorkbookAutomation, session: &HostSession, range: &ReferenceLike) -> Result<(), AutoError> {
    model.guard_edit_as(session, range.sheet(), crate::ProtectedEdit::Links, refused)
}

fn comment_cells(host: &crate::HostState, sheet: SheetId) -> Vec<CellKey> {
    let mut cells: Vec<_> = host.model().definitions().review_notes(sheet).iter()
        .filter(|note| is_note(note)).map(|note| note.at).collect();
    cells.sort_by_key(|at| (at.row(), at.column()));
    cells
}

fn cell_text(session: &HostSession, at: CellKey, text: &str) -> Result<Vec<CellEdit>, AutoError> {
    session.prepare_program_entries(&[GridArea::cell(at)], text)
        .map_err(|why| AutoError::not_modelled(format!("the text of a hyperlink: {why}"), RANGES))
}

/// A formula of a rule as a program reads it: a typed list as it was typed, a number as it is, else a formula.
fn shown(rule: &Validation, formula: Option<&str>) -> AutoValue {
    let Some(formula) = formula else { return AutoValue::text("") };
    if rule.kind == "list"
        && let Some(list) = formula.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'))
    {
        return AutoValue::text(&list.replace("\"\"", "\""));
    }
    if formula.parse::<f64>().is_ok() { AutoValue::text(formula) } else { AutoValue::text(&crate::validation_formula_shown(formula)) }
}

fn rebase(host: &crate::HostState, rule: &mut Validation, from: CellKey, to: CellKey) -> Result<(), AutoError> {
    for formula in [&mut rule.formula1, &mut rule.formula2].into_iter().flatten() {
        *formula = crate::copy_metadata::relocate(host.model(), formula, from, to)
            .map_err(|_| AutoError::not_modelled("a validation formula with a reference off the sheet", RANGES))?;
    }
    Ok(())
}

/// The sheet's rules with `rule` in place of what the range had.
fn validation_beside(host: &crate::HostState, range: &ReferenceLike, rule: Validation, call: &Call<'_>) -> Result<Vec<CellEdit>, AutoError> {
    let sheet = range.sheet();
    let mut rules = crate::copy_metadata::prepare_clear_validations(host, range)
        .map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), RANGES))?
        .into_iter()
        .find_map(|edit| match edit { CellEdit::Validations { rules, .. } => Some(rules), _ => None })
        .unwrap_or_else(|| host.model().definitions().validations(sheet).to_vec());
    rules.push(rule);
    Ok(vec![CellEdit::Validations { sheet, rules }])
}
