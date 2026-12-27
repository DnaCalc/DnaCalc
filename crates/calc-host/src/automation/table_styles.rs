//! `Workbook.TableStyles` (dc-3zb90): the built-in styles of tables and PivotTables, and those that a workbook or a macro
//! brings. A style gives a differential format to each part of a table; what `Interior`, `Font` and `Borders` of a part
//! read and change is the same as in a conditional format (`formatting/conditions.rs`). A built-in style can only be read.
use super::range_facts::RANGES;
use super::*;
use crate::{CellEdit, SessionCommand};
use InvokeKind::{Get, Method, Put};
use calc_doc::table_style::{built_in_element, built_in_table_styles};
use calc_doc_model::{CustomTableStyle, DifferentialFormat, StyleTable, TableStyleElement, TableStyles};
use calc_object_model::{BookPart, StylePart};

/// `ST_TableStyleType` in the order of XlTableStyleElementType, from 0. The numbers that follow are for slicers and timelines.
const PARTS: [&str; 28] = [
    "wholeTable", "headerRow", "totalRow", "firstColumn", "lastColumn", "firstRowStripe", "secondRowStripe", "firstColumnStripe", "secondColumnStripe",
    "firstHeaderCell", "lastHeaderCell", "firstTotalCell", "lastTotalCell", "firstSubtotalColumn", "secondSubtotalColumn", "thirdSubtotalColumn",
    "firstSubtotalRow", "secondSubtotalRow", "thirdSubtotalRow", "blankRow", "firstColumnSubheading", "secondColumnSubheading", "thirdColumnSubheading",
    "firstRowSubheading", "secondRowSubheading", "thirdRowSubheading", "pageFieldLabels", "pageFieldValues",
];

fn failed() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// What Excel says of a name that is taken, and of a change to a built-in style.
fn invalid() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

/// A part without a format has no size, not even one to set.
fn no_size() -> AutoError {
    AutoError::excel(438, "Object doesn't support this property or method")
}

/// What Excel calls the default style of a workbook that has none.
const NO_STYLE: &str = "None";

/// The parts of all kinds of styles; those from 28 on are of slicers and timelines.
const ALL_PARTS: u8 = 43;

fn custom(styles: &StyleTable) -> &[CustomTableStyle] {
    styles.table_styles.as_ref().map_or(&[], |styles| &styles.custom)
}

fn own<'a>(styles: &'a StyleTable, name: &str) -> Option<&'a CustomTableStyle> {
    custom(styles).iter().find(|style| style.name.eq_ignore_ascii_case(name))
}

/// The built-in styles for tables, PivotTables, slicers and timelines, then the workbook's own.
fn names(styles: &StyleTable) -> Vec<String> {
    let built_in = built_in_table_styles().chain(calc_doc::pivot_style::built_in_pivot_styles());
    let slicers = super::slicer_objects::SLICER_STYLES.iter().map(|name| (*name).to_owned());
    let timelines = ["Light", "Dark"].into_iter().flat_map(|kind| (1..=6).map(move |number| format!("TimeSlicerStyle{kind}{number}")));
    built_in.map(str::to_owned).chain(slicers).chain(timelines).chain(custom(styles).iter().map(|style| style.name.clone())).collect()
}

fn element<'a>(styles: &'a StyleTable, name: &str, kind: u8) -> Option<&'a TableStyleElement> {
    own(styles, name)?.elements.iter().find(|element| Some(&element.region.as_str()) == PARTS.get(usize::from(kind)))
}

/// The format that a style gives one part, by its XlTableStyleElementType; `None` where it gives none.
pub(super) fn format_of(session: &HostSession, name: &str, kind: u8) -> Result<Option<DifferentialFormat>, AutoError> {
    let styles = session.host().styles();
    if own(styles, name).is_none() {
        if name.starts_with("SlicerStyle") || name.starts_with("TimeSlicerStyle") {
            return Err(AutoError::not_modelled("The formats of a style for slicers and timelines", RANGES));
        }
        // A solid fill of a built-in style has both its colors.
        return Ok(PARTS.get(usize::from(kind)).and_then(|part| built_in_element(name, part)).map(|mut format| {
            if let Some(fill) = format.fill.as_mut().filter(|fill| fill.pattern_type.as_deref() == Some("solid") && fill.fg_color.is_none()) {
                fill.fg_color = fill.bg_color.clone();
            }
            format
        }));
    }
    let Some(format) = element(styles, name, kind).and_then(|element| element.format) else { return Ok(None) };
    let format = styles.differential_formats.get(format as usize).cloned();
    format.map(Some).ok_or_else(|| AutoError::not_modelled("a table style whose format is missing from the workbook", RANGES))
}

/// The name of a style as the workbook writes it, in whatever case `wanted` is.
pub(super) fn known(styles: &StyleTable, wanted: &str) -> Option<String> {
    names(styles).into_iter().find(|held| held.eq_ignore_ascii_case(wanted))
}

fn style_of(target: &ObjectRef) -> Result<(u64, &str), AutoError> {
    match &target.key {
        ObjectKey::BookPart { workbook, part: BookPart::TableStyle(name) | BookPart::StyleElements(name) | BookPart::StyleElement(name, ..) } => Ok((*workbook, name)),
        _ => Err(geometry::type_mismatch()),
    }
}

fn element_of(target: &ObjectRef) -> Result<(u64, &str, u8), AutoError> {
    match &target.key {
        ObjectKey::BookPart { workbook, part: BookPart::StyleElement(name, kind, _) } => Ok((*workbook, name, *kind)),
        _ => Err(geometry::type_mismatch()),
    }
}

fn part(class: &str, workbook: u64, part: BookPart) -> AutoValue {
    AutoValue::Object(object(class, ObjectKey::BookPart { workbook, part }))
}

impl WorkbookAutomation {
    pub(super) fn register_table_styles(handlers: &mut Handlers<Self>) {
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("TableStyles", member, kind, |m, t, c| {
                let [wanted] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                m.with_target(t, |access, meta| {
                    let mut names = names(Self::session_of(access, c)?.host().styles()).into_iter();
                    let found = match wanted {
                        AutoValue::Text(name) => {
                            let name = name.to_string_lossy();
                            names.find(|held| held.eq_ignore_ascii_case(&name))
                        }
                        index => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|at| names.nth(at)),
                    };
                    let name = found.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                    Ok(part("TableStyle", meta.workbook, BookPart::TableStyle(name)))
                })
            });
        }
        handlers.on("TableStyles", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |access, _| Ok(AutoValue::I4(names(Self::session_of(access, c)?.host().styles()).len() as i32)))
        });
        handlers.on("TableStyles", "Add", Method, |m, t, c| {
            let [name] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let name = name.as_text().ok_or_else(geometry::type_mismatch)?;
            m.add_table_style(t, c, CustomTableStyle { name, table: false, pivot: false, elements: Vec::new() })
        });
        for member in ["Name", "NameLocal", "_Default", "BuiltIn"] {
            handlers.on("TableStyle", member, Get, |m, t, c| {
                no_args(c)?;
                let (_, name) = style_of(t)?;
                m.with_target(t, |access, _| Ok(match c.member.name.as_str() {
                    "BuiltIn" => AutoValue::Bool(own(Self::session_of(access, c)?.host().styles(), name).is_none()),
                    _ => AutoValue::text(name),
                }))
            });
        }
        // A style for tables, for PivotTables, or for both. A built-in one is for the kind that its name says.
        for member in ["ShowAsAvailableTableStyle", "ShowAsAvailablePivotTableStyle", "ShowAsAvailableSlicerStyle", "ShowAsAvailableTimelineStyle"] {
            handlers.on("TableStyle", member, Get, |m, t, c| {
                no_args(c)?;
                let (_, name) = style_of(t)?;
                m.with_target(t, |access, _| {
                    let own = own(Self::session_of(access, c)?.host().styles(), name);
                    let starts = |word: &str| own.is_none() && name.starts_with(word);
                    Ok(AutoValue::Bool(match c.member.name.as_str() {
                        "ShowAsAvailableTableStyle" => own.map_or_else(|| starts("TableStyle"), |own| own.table),
                        "ShowAsAvailablePivotTableStyle" => own.map_or_else(|| starts("PivotStyle"), |own| own.pivot),
                        "ShowAsAvailableSlicerStyle" => starts("SlicerStyle"),
                        _ => starts("TimeSlicerStyle"),
                    }))
                })
            });
            handlers.on("TableStyle", member, Put, |m, t, c| {
                let [on] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let on = geometry::boolean(on)?;
                let table = match c.member.name.as_str() {
                    "ShowAsAvailableTableStyle" => true,
                    "ShowAsAvailablePivotTableStyle" => false,
                    _ if !on => return Ok(AutoValue::Empty),
                    _ => return Err(AutoError::not_modelled("Styles of one's own for slicers and timelines", RANGES)),
                };
                let (_, name) = style_of(t)?;
                m.change_table_styles(t, c, |styles| {
                    let style = styles.custom.iter_mut().find(|style| style.name.eq_ignore_ascii_case(name)).ok_or_else(invalid)?;
                    *(if table { &mut style.table } else { &mut style.pivot }) = on;
                    Ok(())
                })
            });
        }
        handlers.on("TableStyle", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let (_, name) = style_of(t)?;
            m.change_table_styles(t, c, |styles| {
                let at = styles.custom.iter().position(|style| style.name.eq_ignore_ascii_case(name)).ok_or_else(failed)?;
                styles.custom.remove(at);
                for default in [&mut styles.default_table_style, &mut styles.default_pivot_style] {
                    if default.as_deref().is_some_and(|held| held.eq_ignore_ascii_case(name)) {
                        *default = None;
                    }
                }
                Ok(())
            })?;
            // Its tables take the workbook's default style.
            let mut tables = Vec::new();
            let mut default = String::new();
            m.with_target(t, |access, _| {
                let host = Self::session_of(access, c)?.host();
                default = host.styles().table_styles.as_ref().and_then(|styles| styles.default_table_style.clone()).unwrap_or_else(|| "TableStyleMedium2".to_owned());
                tables = host.model().definitions().tables().iter()
                    .filter(|table| table.style.name.as_deref().is_some_and(|held| held.eq_ignore_ascii_case(name)))
                    .map(|table| table.part.clone()).collect();
                Ok(AutoValue::Empty)
            })?;
            for table in tables {
                m.table_options(c, &table, |options| options.style = default.clone())?;
            }
            Ok(AutoValue::Empty)
        });
        handlers.on("TableStyle", "Duplicate", Method, Self::duplicate_table_style);
        handlers.on("TableStyle", "TableStyleElements", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, name) = style_of(t)?;
            m.with_target(t, |_, _| Ok(part("TableStyleElements", workbook, BookPart::StyleElements(name.to_owned()))))
        });

        handlers.on("TableStyleElements", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::I4(i32::from(ALL_PARTS))))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("TableStyleElements", member, kind, |m, t, c| {
                let [kind] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let kind = u8::try_from(geometry::integer(kind)?).map_err(|_| failed())?;
                if kind >= ALL_PARTS {
                    return Err(failed());
                }
                let (workbook, name) = style_of(t)?;
                m.with_target(t, |_, _| Ok(part("TableStyleElement", workbook, BookPart::StyleElement(name.to_owned(), kind, StylePart::Itself))))
            });
        }

        handlers.on("TableStyleElement", "HasFormat", Get, |m, t, c| {
            no_args(c)?;
            let (_, name, kind) = element_of(t)?;
            m.with_target(t, |access, _| {
                let format = format_of(Self::session_of(access, c)?, name, kind)?;
                Ok(AutoValue::Bool(format.is_some_and(|format| format != DifferentialFormat::default())))
            })
        });
        for (member, inside) in [("Interior", StylePart::Interior), ("Font", StylePart::Font), ("Borders", StylePart::Borders)] {
            let _ = inside;
            handlers.on("TableStyleElement", member, Get, |m, t, c| {
                no_args(c)?;
                let (workbook, name, kind) = element_of(t)?;
                let inside = match c.member.name.as_str() {
                    "Interior" => StylePart::Interior,
                    "Font" => StylePart::Font,
                    _ => StylePart::Borders,
                };
                m.with_target(t, |_, _| Ok(part(&c.member.name, workbook, BookPart::StyleElement(name.to_owned(), kind, inside))))
            });
        }
        handlers.on("TableStyleElement", "StripeSize", Get, |m, t, c| {
            no_args(c)?;
            let (_, name, kind) = element_of(t)?;
            m.with_target(t, |access, _| {
                let session = Self::session_of(access, c)?;
                if format_of(session, name, kind)?.is_none_or(|format| format == DifferentialFormat::default()) {
                    return Err(no_size());
                }
                Ok(AutoValue::I4(element(session.host().styles(), name, kind).map_or(1, |element| element.size as i32)))
            })
        });
        handlers.on("TableStyleElement", "StripeSize", Put, |m, t, c| {
            let [size] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            // Only stripes have a size, of one to nine rows or columns.
            let (_, name, kind) = element_of(t)?;
            let size = geometry::integer(size)?;
            m.with_target(t, |access, _| match format_of(Self::session_of(access, c)?, name, kind)? {
                Some(format) if format != DifferentialFormat::default() => Ok(AutoValue::Empty),
                _ => Err(no_size()),
            })?;
            if !(5..=8).contains(&kind) {
                return Ok(AutoValue::Empty);
            }
            let size = u32::try_from(size).ok().filter(|size| *size <= 9).ok_or_else(invalid)?;
            m.change_element(t, c, name, kind, |element, _| {
                element.size = size;
                Ok(())
            })
        });
        handlers.on("TableStyleElement", "Clear", Method, |m, t, c| {
            no_args(c)?;
            let (_, name, kind) = element_of(t)?;
            m.change_table_styles(t, c, |styles| {
                let style = styles.custom.iter_mut().find(|style| style.name.eq_ignore_ascii_case(name)).ok_or_else(failed)?;
                style.elements.retain(|element| Some(&element.region.as_str()) != PARTS.get(usize::from(kind)));
                Ok(())
            })
        });

        for member in ["DefaultTableStyle", "DefaultPivotTableStyle"] {
            handlers.on("Workbook", member, Get, |m, t, c| {
                no_args(c)?;
                m.with_target(t, |access, meta| {
                    let held = Self::session_of(access, c)?.host().styles().table_styles.as_ref();
                    let (held, own) = if c.member.name == "DefaultTableStyle" {
                        (held.and_then(|held| held.default_table_style.as_deref()), "TableStyleMedium2")
                    } else {
                        (held.and_then(|held| held.default_pivot_style.as_deref()), "PivotStyleLight16")
                    };
                    Ok(part("TableStyle", meta.workbook, BookPart::TableStyle(held.unwrap_or(own).to_owned())))
                })
            });
            handlers.on("Workbook", member, Put, |m, t, c| {
                let [style] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let wanted = match style {
                    AutoValue::Object(ObjectRef { key: ObjectKey::BookPart { part: BookPart::TableStyle(name), .. }, .. }) => name.clone(),
                    other => other.as_text().ok_or_else(geometry::type_mismatch)?,
                };
                let mut known = None;
                m.with_target(t, |access, _| {
                    known = self::known(Self::session_of(access, c)?.host().styles(), &wanted);
                    Ok(AutoValue::Empty)
                })?;
                // A style that is not there is none.
                let name = known.unwrap_or_else(|| NO_STYLE.to_owned());
                m.change_table_styles(t, c, |styles| {
                    *(if c.member.name == "DefaultTableStyle" { &mut styles.default_table_style } else { &mut styles.default_pivot_style }) = Some(name.clone());
                    Ok(())
                })
            });
        }
    }

    fn change_styles(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut StyleTable) -> Result<(), AutoError>) -> Reply {
        self.mutate_with_owner(target, call, RANGES, |session, _| {
            let mut styles = (**session.host().styles()).clone();
            change(&mut styles)?;
            Ok(SessionCommand::Edit { edits: vec![CellEdit::Styles(std::sync::Arc::new(styles))] })
        })?;
        Ok(AutoValue::Empty)
    }

    fn change_table_styles(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut TableStyles) -> Result<(), AutoError>) -> Reply {
        self.change_styles(target, call, |styles| change(styles.table_styles.get_or_insert_with(Default::default)))
    }

    fn add_table_style(&self, target: &ObjectRef, call: &Call<'_>, style: CustomTableStyle) -> Reply {
        let ObjectKey::BookPart { workbook, .. } = target.key else { return Err(geometry::type_mismatch()) };
        if style.name.is_empty() || style.name.encode_utf16().count() > 255 {
            return Err(failed());
        }
        self.change_styles(target, call, |styles| {
            // The name of a built-in style is free.
            if own(styles, &style.name).is_some() {
                return Err(invalid());
            }
            styles.table_styles.get_or_insert_with(Default::default).custom.push(style.clone());
            Ok(())
        })?;
        Ok(part("TableStyle", workbook, BookPart::TableStyle(style.name)))
    }

    /// `Duplicate(NewTableStyleName)`: a style of one's own like this one. The type library lets the name be left out,
    /// and Excel then fails.
    fn duplicate_table_style(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let (_, name) = style_of(target)?;
        if call.arg(0).is_missing() {
            return Err(AutoError::excel(7, "Out of memory"));
        }
        let title = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
        let mut copy = None;
        self.with_target(target, |access, _| {
            let session = Self::session_of(access, call)?;
            let styles = session.host().styles();
            let title = title.clone();
            let formats = (0..PARTS.len() as u8).map(|kind| format_of(session, name, kind)).collect::<Result<Vec<_>, _>>()?;
            copy = Some(match own(styles, name) {
                Some(own) => (CustomTableStyle { name: title, ..own.clone() }, Vec::new()),
                None => {
                    let table = name.starts_with("TableStyle");
                    (CustomTableStyle { name: title, table, pivot: !table, elements: Vec::new() }, formats)
                }
            });
            Ok(AutoValue::Empty)
        })?;
        let (style, formats) = copy.ok_or_else(failed)?;
        let ObjectKey::BookPart { workbook, .. } = target.key else { return Err(geometry::type_mismatch()) };
        let title = style.name.clone();
        self.add_table_style(target, call, style)?;
        if formats.iter().any(Option::is_some) {
            self.change_styles(target, call, |styles| {
                for (at, format) in formats.iter().enumerate() {
                    let Some(format) = format else { continue };
                    let format = Some(format_number(styles, format));
                    let style = styles.table_styles.as_mut().and_then(|styles| styles.custom.iter_mut().find(|style| style.name == title)).ok_or_else(failed)?;
                    style.elements.push(TableStyleElement { region: PARTS[at].to_owned(), size: 1, format });
                }
                Ok(())
            })?;
        }
        Ok(part("TableStyle", workbook, BookPart::TableStyle(title)))
    }

    /// Changes one part of a style of the workbook's own, which gets its place there if it has none.
    fn change_element(
        &self, target: &ObjectRef, call: &Call<'_>, name: &str, kind: u8,
        change: impl Fn(&mut TableStyleElement, &mut StyleTable) -> Result<(), AutoError>,
    ) -> Reply {
        let Some(part) = PARTS.get(usize::from(kind)) else {
            return Err(AutoError::not_modelled("Styles of one's own for slicers and timelines", RANGES));
        };
        self.change_styles(target, call, |styles| {
            if own(styles, name).is_none() {
                return Err(invalid());
            }
            let mut element = element(styles, name, kind).cloned()
                .unwrap_or_else(|| TableStyleElement { region: (*part).to_owned(), size: 1, format: None });
            change(&mut element, styles)?;
            let style = styles.table_styles.as_mut().and_then(|styles| styles.custom.iter_mut().find(|style| style.name.eq_ignore_ascii_case(name))).ok_or_else(failed)?;
            match style.elements.iter_mut().find(|held| held.region == element.region) {
                Some(held) => *held = element,
                None => {
                    let place = |region: &str| PARTS.iter().position(|part| *part == region);
                    let at = style.elements.iter().position(|held| place(&held.region) > place(&element.region)).unwrap_or(style.elements.len());
                    style.elements.insert(at, element);
                }
            }
            Ok(())
        })
    }

    /// Changes the format that a style gives one part, for `Interior`, `Font` and `Borders`.
    pub(super) fn change_style_element(
        &self, target: &ObjectRef, name: &str, kind: u8, edit: impl Fn(&mut DifferentialFormat) -> Result<(), AutoError>,
    ) -> Reply {
        let descriptor = Descriptor::get();
        let interface = descriptor.default_interface(descriptor.id("TableStyleElement").ok_or_else(failed)?);
        let member = descriptor.member(interface, "Clear", Method).ok_or_else(failed)?;
        let call = Call { interface, member, args: Vec::new(), lcid: 0 };
        self.change_element(target, &call, name, kind, |element, styles| {
            let mut format = element.format.and_then(|at| styles.differential_formats.get(at as usize)).cloned().unwrap_or_default();
            edit(&mut format)?;
            element.format = Some(format_number(styles, &format));
            Ok(())
        })
    }
}

/// The place of `format` among the workbook's differential formats, where it is put if it is new.
fn format_number(styles: &mut StyleTable, format: &DifferentialFormat) -> u32 {
    let at = styles.differential_formats.iter().position(|held| held == format).unwrap_or_else(|| {
        styles.differential_formats.push(format.clone());
        styles.differential_formats.len() - 1
    });
    at as u32
}
