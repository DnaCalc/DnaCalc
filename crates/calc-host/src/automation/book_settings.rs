//! What a macro sets on a workbook or a sheet as a whole and no cell depends on (dc-3zb90): the custom properties of a
//! sheet, the settings of `workbookPr`, breaking the links to other workbooks, and following a hyperlink.
use super::range_facts::RANGES;
use super::report::report;
use super::*;
use crate::{CopySnapshot, PasteMode, PasteSource, SessionCommand, WorkbookCommand};
use calc_doc_model::CellInput;
use calc_object_model::ReportItem;
use InvokeKind::{Get, Method, Put};

/// Yes or no in `workbookPr`: the member, the attribute, its value where the file says nothing, and whether the member says the
/// opposite of the attribute.
const FLAGS: [(&str, &str, bool, bool); 7] = [
    ("SaveLinkValues", "saveExternalLinkValues", true, false),
    ("CreateBackup", "backupFile", false, false),
    ("RemovePersonalInformation", "filterPrivacy", false, false),
    ("InactiveListBorderVisible", "showBorderUnselectedTables", true, false),
    ("DisplayInkComments", "showInkAnnotation", true, false),
    ("ShowPivotTableFieldList", "hidePivotFieldList", false, true),
    ("ShowPivotChartActiveFields", "showPivotChartFilter", false, false),
];

/// `XlUpdateLinks`, and `workbookPr updateLinks`.
const UPDATE_LINKS: [(i64, &str); 3] = [(1, "userSet"), (2, "never"), (3, "always")];

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn flag(text: &str) -> bool {
    matches!(text, "1" | "true")
}

/// The value of a custom property, which the file holds as text.
fn property_text(value: &AutoValue) -> Result<String, AutoError> {
    match value {
        AutoValue::Bool(on) => Ok(if *on { "-1" } else { "0" }.to_owned()),
        value => value.as_text().or_else(|| super::report_draw::number(value).ok().map(|number| number.to_string())).ok_or_else(geometry::type_mismatch),
    }
}

/// The place of the property that `target` stands for.
fn property_at(target: &ObjectRef) -> Result<usize, AutoError> {
    match target.key {
        ObjectKey::Report { item: ReportItem::CustomProperty(at), .. } => Ok(at as usize),
        _ => Err(geometry::type_mismatch()),
    }
}

/// Whether a formula of the workbook names the other workbook with that number: in a cell, a name, a rule or a chart.
fn names_book(model: &ModelRoot, number: u32) -> bool {
    let named = |text: &str| calc_doc::names_book(text, number);
    let definitions = model.definitions();
    definitions.names().iter().any(|name| named(&name.formula))
        || model.sheets().iter().any(|sheet| {
            let id = sheet.id();
            !cells_of_book(model, id, number).is_empty()
                || definitions.validations(id).iter().any(|rule| rule.formula1.iter().chain(&rule.formula2).any(|text| named(text)))
                || definitions.conditional_rules(id).iter().any(|rule| rule.formulas.iter().chain(&rule.threshold_formulas).any(|text| named(text)))
                || definitions.charts(id).iter().any(|chart| chart.formulas().any(|text| named(text)))
        })
}

/// The cells of a sheet whose formulas name that workbook; the whole area of an array formula.
fn cells_of_book(model: &ModelRoot, sheet: SheetId, number: u32) -> Vec<GridArea> {
    let mut found: Vec<GridArea> = Vec::new();
    for (at, input) in model.sheet_cells(sheet).into_iter().flatten() {
        if let CellInput::Formula(formula) = input
            && calc_doc::names_book(&formula.text().to_string_lossy(), number)
        {
            let area = model.definitions().array_containing(at).map_or(GridArea::cell(at), |array| array.area());
            if !found.contains(&area) {
                found.push(area);
            }
        }
    }
    found
}

impl WorkbookAutomation {
    pub(super) fn register_book_settings(handlers: &mut Handlers<Self>) {
        Self::register_custom_properties(handlers);
        for (member, ..) in FLAGS {
            handlers.on("Workbook", member, Get, |m, t, c| {
                no_args(c)?;
                let (_, attribute, default, opposite) = *FLAGS.iter().find(|(name, ..)| *name == c.member.name).ok_or_else(geometry::type_mismatch)?;
                m.with_target(t, |access, _| {
                    let held = Self::session_of(access, c)?.host().workbook_setting(attribute);
                    Ok(AutoValue::Bool(held.map_or(default, |text| flag(&text)) != opposite))
                })
            });
            if member != "CreateBackup" {
                handlers.on("Workbook", member, Put, |m, t, c| {
                    let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                    let (_, attribute, default, opposite) = *FLAGS.iter().find(|(name, ..)| *name == c.member.name).ok_or_else(geometry::type_mismatch)?;
                    let on = geometry::boolean(value)? != opposite;
                    m.set_attribute(t, attribute, (on != default).then(|| if on { "1" } else { "0" }.to_owned()))
                });
            }
        }
        handlers.on("Workbook", "UpdateLinks", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |access, _| {
                let held = Self::session_of(access, c)?.host().workbook_setting("updateLinks");
                let number = UPDATE_LINKS.iter().find(|(_, name)| Some(*name) == held.as_deref()).map_or(1, |(number, _)| *number);
                Ok(AutoValue::I4(number as i32))
            })
        });
        handlers.on("Workbook", "UpdateLinks", Put, |m, t, c| {
            let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let wanted = geometry::integer(value)?;
            let (_, name) = UPDATE_LINKS.iter().find(|(number, _)| *number == wanted).ok_or_else(refused)?;
            m.set_attribute(t, "updateLinks", (wanted != 1).then(|| (*name).to_owned()))
        });
        handlers.on("Workbook", "ReadOnlyRecommended", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |access, _| {
                let host = Self::session_of(access, c)?.host();
                let file = || host.loaded().workbook_attribute("fileSharing", "readOnlyRecommended").is_some_and(|text| flag(&text));
                Ok(AutoValue::Bool(host.settings.read_only_recommended.unwrap_or_else(file)))
            })
        });
        handlers.on("Workbook", "ReadOnlyRecommended", Put, |m, t, c| {
            let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let on = geometry::boolean(value)?;
            m.set_settings(t, |settings| settings.read_only_recommended = Some(on))
        });
        handlers.on("Workbook", "HasPassword", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |access, _| {
                let host = Self::session_of(access, c)?.host();
                Ok(AutoValue::Bool(host.settings.password.as_ref().map_or_else(|| host.loaded().has_password(), |own| !own.0.is_empty())))
            })
        });
        // Excel never tells a password, nor whether there is one.
        for member in ["Password", "WritePassword"] {
            handlers.on("Workbook", member, Get, |m, t, c| {
                no_args(c)?;
                m.of_living(t, || Ok(AutoValue::text("********")))
            });
        }
        handlers.on("Workbook", "Password", Put, |m, t, c| {
            let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let password = value.as_text().ok_or_else(geometry::type_mismatch)?;
            m.set_settings(t, |settings| settings.password = Some(calc_doc::BookPassword(password.clone())))
        });
        handlers.on("Workbook", "FullNameURLEncoded", Get, |m, t, c| m.invoke_named(t, "FullName", Get, &c.args));
        // The number of Excel's calculation engine, which `calcPr calcId` has too.
        handlers.on("Workbook", "CalculationVersion", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::I4(191_029)))
        });

        handlers.on("Workbook", "BreakLink", Method, Self::break_link);
        // Excel's older names for five of the file's properties.
        for member in ["Title", "Subject", "Author", "Keywords", "Comments"] {
            for kind in [InvokeKind::Get, InvokeKind::Put] {
                handlers.on("Workbook", member, kind, |m, t, c| {
                    let AutoValue::Object(property) = m.invoke_named(t, "BuiltinDocumentProperties", InvokeKind::Get, &[AutoValue::text(&c.member.name)])? else {
                        return Err(geometry::type_mismatch());
                    };
                    // One that isn't set is an empty text here, `Empty` as a document property (Excel 16.0.20729).
                    Ok(match m.invoke_named(&property, "Value", c.member.invoke, &c.args)? {
                        AutoValue::Empty if c.member.invoke == InvokeKind::Get => AutoValue::text(""),
                        value => value,
                    })
                });
            }
        }
        handlers.on("Workbook", "OpenLinks", Method, |m, t, c| {
            if !(1..=3).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            m.invoke_named(t, "Name", Get, &[])?;
            let AutoValue::Object(books) = m.invoke_named(&m.application(), "Workbooks", Get, &[])? else { return Err(geometry::type_mismatch()) };
            m.invoke_named(&books, "Open", Method, &[c.arg(0).clone(), AutoValue::I4(0), c.arg(1).clone()]).map(|_| AutoValue::Empty)
        });
        handlers.on("Workbook", "FollowHyperlink", Method, |m, t, c| {
            let address = c.arg(0).as_text().unwrap_or_default();
            let place = c.arg(1).as_text().unwrap_or_default();
            m.follow(t, &address, &place)
        });
        handlers.on("Hyperlink", "Follow", Method, |m, t, c| {
            let part = |member: &str| Ok::<_, AutoError>(m.invoke_named(t, member, Get, &[])?.as_text().unwrap_or_default());
            let (address, place) = (part("Address")?, part("SubAddress")?);
            let AutoValue::Object(cells) = m.invoke_named(t, "Range", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let AutoValue::Object(sheet) = m.invoke_named(&cells, "Worksheet", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let AutoValue::Object(book) = m.invoke_named(&sheet, "Parent", Get, &[])? else { return Err(geometry::type_mismatch()) };
            // Known before the link is followed: the sheet and the cell of the link itself.
            let at = std::cell::Cell::new(None);
            m.with_range(t, |_, _, range, _| {
                at.set(Some(range.areas()[0].first()));
                Ok(AutoValue::Empty)
            })?;
            let followed = m.follow(&book, &address, &place)?;
            m.with_write(|session| {
                if let Some(at) = at.get() {
                    session.notify_hyperlink_followed(at);
                }
                Ok(AutoValue::Empty)
            })?;
            Ok(followed)
        });
    }

    fn register_custom_properties(handlers: &mut Handlers<Self>) {
        handlers.on("Worksheet", "CustomProperties", Get, |m, t, c| m.sheet_part(t, c, "CustomProperties", ReportItem::CustomProperties));
        handlers.on("CustomProperties", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.custom_properties(t)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("CustomProperties", member, Get, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let held = m.custom_properties(t)?;
                // Excel takes the number alone, also for a property whose name it knows.
                let at = usize::try_from(geometry::integer(index)? - 1).ok().filter(|at| *at < held.len());
                Self::custom_property(t, at.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?)
            });
        }
        handlers.on("CustomProperties", "Add", Method, |m, t, c| {
            let [name, value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let name = name.as_text().filter(|name| !name.is_empty()).ok_or_else(refused)?;
            let value = property_text(value)?;
            // A second property of that name takes the place of the first.
            let held = m.custom_properties(t)?;
            let at = held.iter().position(|(own, _)| own.eq_ignore_ascii_case(&name)).unwrap_or(held.len());
            m.change_custom_properties(t, |held| match held.get_mut(at) {
                Some(own) => own.1.clone_from(&value),
                None => held.push((name.clone(), value.clone())),
            })?;
            Self::custom_property(t, at)
        });
        for (member, kind) in [("Name", Get), ("Value", Get), ("_Default", Get)] {
            handlers.on("CustomProperty", member, kind, |m, t, c| {
                no_args(c)?;
                let held = m.custom_properties(t)?;
                let (name, value) = held.get(property_at(t)?).ok_or_else(refused)?;
                Ok(AutoValue::text(if c.member.name == "Name" { name } else { value }))
            });
        }
        for member in ["Name", "Value"] {
            handlers.on("CustomProperty", member, Put, |m, t, c| {
                let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let (at, text) = (property_at(t)?, property_text(value)?);
                m.custom_properties(t)?.get(at).ok_or_else(refused)?;
                m.change_custom_properties(t, |held| {
                    let own = &mut held[at];
                    *(if c.member.name == "Name" { &mut own.0 } else { &mut own.1 }) = text.clone();
                })
            });
        }
        handlers.on("CustomProperty", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let at = property_at(t)?;
            m.custom_properties(t)?.get(at).ok_or_else(refused)?;
            m.change_custom_properties(t, |held| {
                held.remove(at);
            })
        });
    }

    fn custom_property(target: &ObjectRef, at: usize) -> Reply {
        let ObjectKey::Report { workbook, sheet, .. } = target.key else { return Err(geometry::type_mismatch()) };
        Ok(report(workbook, sheet, "CustomProperty", ReportItem::CustomProperty(at as u32)))
    }

    fn custom_properties(&self, target: &ObjectRef) -> Result<Vec<(String, String)>, AutoError> {
        self.read_host(target, |session, sheet, _| {
            session.host().sheet_custom_properties(sheet)
                .map_err(|why| AutoError::not_modelled(format!("The custom properties of this sheet: {why}"), RANGES))
        })
    }

    fn change_custom_properties(&self, target: &ObjectRef, change: impl Fn(&mut Vec<(String, String)>)) -> Reply {
        let ObjectKey::Report { sheet, .. } = target.key else { return Err(geometry::type_mismatch()) };
        let mut held = self.custom_properties(target)?;
        change(&mut held);
        self.set_settings(target, |settings| {
            settings.sheets.insert(sheet, held.clone());
        })
    }

    fn set_attribute(&self, target: &ObjectRef, name: &'static str, value: Option<String>) -> Reply {
        self.set_settings(target, |settings| {
            settings.attributes.insert(name, value.clone());
        })
    }

    pub(super) fn set_settings(&self, target: &ObjectRef, change: impl Fn(&mut calc_doc::BookSettings)) -> Reply {
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            session.change_book_settings(&change);
            Ok(AutoValue::Empty)
        })
    }

    /// The links that a program broke and that nothing names any more, so that `LinkSources` leaves them out.
    pub(super) fn broken_links(session: &HostSession) -> Vec<u32> {
        // One that a formula entered here made lasts only as long as something names it.
        let links = session.host().settings.broken_links.iter().chain(session.links_made());
        links.copied().filter(|number| !names_book(session.host().model(), *number)).collect()
    }

    /// `Workbook.BreakLink(Name, Type)`: the formulas that read the other workbook become their values. Names and rules keep
    /// theirs, and with them the link.
    fn break_link(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [name, kind] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let name = name.as_text().ok_or_else(geometry::type_mismatch)?;
        // xlLinkTypeExcelLinks. There are no links to OLE servers here.
        if geometry::integer(kind)? != 1 {
            return Err(AutoError::not_modelled("Workbook.BreakLink of an OLE link", RANGES));
        }
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let full_name = self.book_full_name(&meta);
            let source = windows_link_path(&name, &full_name).unwrap_or_else(|| name.clone());
            let numbers: Vec<u32> = meta.model.definitions().external_books()
                .filter(|(_, book)| external_book_path(book, &full_name).is_some_and(|own| {
                    calc_value::workbook_names_equal(&source, &own) || calc_value::workbook_names_equal(&name, &own)
                }))
                .map(|(number, _)| number).collect();
            if numbers.is_empty() {
                return Err(AutoError::excel(1004, "Method 'BreakLink' of object '_Workbook' failed"));
            }
            for number in &numbers {
                let model = session.host().model().clone();
                let areas: Vec<_> = model.sheets().iter().flat_map(|sheet| cells_of_book(&model, sheet.id(), *number)).collect();
                for area in areas {
                    self.guard_area(session, area)?;
                    // A formula that fills cells beside its own leaves the values in all of them.
                    let whole = session.host().spill_area(area.first()).unwrap_or(area);
                    let snapshot = CopySnapshot::capture(session.host(), whole).map_err(|why| AutoError::excel(1004, why.to_string()))?;
                    let source = PasteSource::Snapshot { snapshot: &snapshot, cut: false };
                    let plan = crate::prepare_paste(session.host(), source, whole, PasteMode::Values).map_err(|why| AutoError::excel(1004, why))?;
                    let receipt = session.execute(SessionCommand::Command(WorkbookCommand::Paste(plan)));
                    if let Some(why) = receipt.error {
                        return Err(AutoError::excel(1004, why.to_string()));
                    }
                    Self::settle(session, receipt.recalc, call)?;
                }
            }
            session.change_book_settings(|settings| settings.broken_links.extend(&numbers));
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// Goes to a place in this workbook, or opens another workbook there.
    pub(super) fn follow(&self, book: &ObjectRef, address: &str, place: &str) -> Reply {
        let (address, place) = match address.split_once('#') {
            Some((address, inside)) if place.is_empty() => (address, inside),
            _ => (address, place),
        };
        let on_the_web = address.split_once(':').is_some_and(|(kind, _)| ["http", "https", "mailto"].iter().any(|own| kind.eq_ignore_ascii_case(own)))
            && !address.chars().any(char::is_control);
        if on_the_web {
            let whole = if place.is_empty() { address.to_owned() } else { format!("{address}#{place}") };
            return self.host.open_address(&whole).unwrap_or(Err(AutoError::NotAvailableHere {
                capability: calc_object_model::descriptor::Need::OpenExternal,
                route: Some("DNA Calc in a browser or on the desktop"),
                subject: "_Workbook.FollowHyperlink".into(),
            })).map(|()| AutoValue::Empty);
        }
        let mut shown = book.clone();
        if !address.is_empty() {
            let file = std::path::Path::new(address).extension().and_then(|end| end.to_str())
                .is_some_and(|end| ["xlsx", "xlsm", "xlsb", "xls", "xltx", "xltm", "xlam", "csv", "txt"].iter().any(|own| end.eq_ignore_ascii_case(own)));
            if !file || address.contains("://") && !address.starts_with("file:///") {
                return Err(AutoError::not_modelled("Following a hyperlink to something other than a workbook", "dc-7e5b6"));
            }
            let address = address.trim_start_matches("file:///");
            let folder = self.invoke_named(book, "Path", Get, &[])?.as_text().unwrap_or_default();
            let rooted = address.starts_with(['/', '\\']) || address.as_bytes().get(1) == Some(&b':');
            let separator = if folder.contains('\\') { '\\' } else { '/' };
            let path = if rooted || folder.is_empty() { address.to_owned() } else { format!("{folder}{separator}{address}") };
            let AutoValue::Object(books) = self.invoke_named(&self.application(), "Workbooks", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let AutoValue::Object(opened) = self.invoke_named(&books, "Open", Method, &[AutoValue::text(&path)])
                .map_err(|_| AutoError::excel(-2_147_221_014, "Cannot open the specified file."))? else { return Err(geometry::type_mismatch()) };
            shown = opened;
        }
        if place.is_empty() {
            return Ok(AutoValue::Empty);
        }
        self.invoke_named(&shown, "Activate", Method, &[])?;
        let read = self.invoke_named(&self.application(), "Range", Get, &[AutoValue::text(place)]);
        let Ok(cells @ AutoValue::Object(_)) = read else { return Err(AutoError::excel(5, "Reference isn't valid.")) };
        self.invoke_named(&self.application(), "Goto", Method, &[cells]).map(|_| AutoValue::Empty)
    }
}
