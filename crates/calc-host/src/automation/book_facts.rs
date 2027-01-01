//! What a program asks about the application, a workbook and a worksheet beside their cells (dc-jiaqa): `Evaluate`,
//! the regional settings, code names, the sheet beside this one, the tab's color, the outline, what protection allows.
use super::formatting::{color_bgr, color_index};
use super::range_facts::{RANGES, cannot_get};
use super::*;
use crate::{Allow, CellEdit, OutlineChange, SessionCommand, WorkbookCommand};
use crate::runtime::separators::SeparatorChange;
use calc_object_model::ReportItem;

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn separator(call: &Call<'_>) -> Result<String, AutoError> {
    match call.arg(0) {
        AutoValue::Bool(true) => Ok("True".into()),
        AutoValue::Bool(false) => Ok("False".into()),
        value => value.as_text().or_else(|| super::report_draw::number(value).ok().map(|number| number.to_string())).ok_or_else(geometry::type_mismatch),
    }
}

/// The regional settings of the workbook's session: US English where it has none.
fn profile_of(meta: &BookView) -> calc_func::locale::FormatProfile {
    meta.formats.profile.clone().unwrap_or_else(|| calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs))
}

/// `xlCountrySetting`: the country of Windows' regional settings, as its telephone code (Excel in South Africa: 27).
fn country_of(id: calc_func::locale::LocaleId) -> Option<i32> {
    use calc_func::locale::LocaleId as L;
    Some(match id {
        L::EnUs | L::EnCa => 1,
        L::EnGb => 44,
        L::EnIe => 353,
        L::EnAu => 61,
        L::EnNz => 64,
        L::EnZa => 27,
        L::EnIn => 91,
        L::EnPh => 63,
        L::DeDe => 49,
        L::DeCh => 41,
        L::TrTr => 90,
        L::RuRu => 7,
        L::FiFi => 358,
        L::EtEe => 372,
        L::LvLv => 371,
        L::LtLt => 370,
        L::SkSk => 421,
        L::CsCz => 420,
        L::NbNo | L::NnNo => 47,
        L::FrFr => 33,
        L::EsEs => 34,
        L::PtPt => 351,
        L::ItIt => 39,
        L::NlNl => 31,
        L::PlPl => 48,
        L::PtBr => 55,
        L::JaJp => 81,
        L::KoKr => 82,
        L::ZhCn => 86,
        L::HuHu => 36,
        L::SvSe => 46,
        L::DaDk => 45,
        L::EsMx => 52,
        L::EsCo => 57,
        L::EsCl => 56,
        L::EsAr => 54,
        L::ZhTw => 886,
        L::RoRo => 40,
        L::ElGr => 30,
        L::HrHr => 385,
        L::SlSi => 386,
        L::UkUa => 380,
        L::BgBg => 359,
        L::CurrentExcelHost => return None,
    })
}

/// The Allow* properties of `Protection`, which are the arguments of `Worksheet.Protect`.
const ALLOWED: [(&str, Allow); 11] = [
    ("AllowFormattingCells", Allow::FormattingCells),
    ("AllowFormattingColumns", Allow::FormattingColumns),
    ("AllowFormattingRows", Allow::FormattingRows),
    ("AllowInsertingColumns", Allow::InsertingColumns),
    ("AllowInsertingRows", Allow::InsertingRows),
    ("AllowInsertingHyperlinks", Allow::InsertingHyperlinks),
    ("AllowDeletingColumns", Allow::DeletingColumns),
    ("AllowDeletingRows", Allow::DeletingRows),
    ("AllowSorting", Allow::Sorting),
    ("AllowFiltering", Allow::Filtering),
    ("AllowUsingPivotTables", Allow::UsingPivotTables),
];

impl WorkbookAutomation {
    pub(super) fn register_book_facts(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        for interface in ["Application", "Worksheet"] {
            handlers.on(interface, "Evaluate", Method, Self::evaluate);
            handlers.on(interface, "_Evaluate", Method, Self::evaluate);
        }
        handlers.on("Application", "CentimetersToPoints", Method, |_, _, c| {
            Ok(AutoValue::R8(super::report_draw::number(c.arg(0))? * 72.0 / 2.54))
        });
        handlers.on("Application", "Ready", Get, |_, _, c| no_args(c).map(|()| AutoValue::Bool(true)));
        handlers.on("Application", "AutomationSecurity", Get, |m, _, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.runtime().app.automation_security.get()))
        });
        handlers.on("Application", "AutomationSecurity", Put, |m, _, c| {
            let [level] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let level = geometry::integer(level)?;
            if !(1..=3).contains(&level) {
                return Err(AutoError::excel(9, "Subscript out of range"));
            }
            m.runtime().app.automation_security.set(level as i32);
            Ok(AutoValue::Empty)
        });
        handlers.on("Application", "UserName", Get, |m, _, c| {
            no_args(c)?;
            Ok(AutoValue::text(&m.runtime().app.user_name.borrow()))
        });
        handlers.on("Application", "UserName", Put, |m, _, c| {
            *m.runtime().app.user_name.borrow_mut() = c.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
            Ok(AutoValue::Empty)
        });
        handlers.on("Application", "OrganizationName", Get, |_, _, c| no_args(c).map(|()| AutoValue::text("")));
        handlers.on("Application", "UseSystemSeparators", Get, |m, _, c| no_args(c).map(|()| AutoValue::Bool(m.runtime().separators().0)));
        handlers.on("Application", "DecimalSeparator", Get, |m, _, c| no_args(c).map(|()| AutoValue::text(&m.runtime().separators().1)));
        handlers.on("Application", "ThousandsSeparator", Get, |m, _, c| no_args(c).map(|()| AutoValue::text(&m.runtime().separators().2)));
        handlers.on("Application", "UseSystemSeparators", Put, |m, _, c| m.set_separators(c, SeparatorChange::System(crate::automation::geometry::boolean(c.arg(0))?)));
        handlers.on("Application", "DecimalSeparator", Put, |m, _, c| m.set_separators(c, SeparatorChange::Decimal(separator(c)?)));
        handlers.on("Application", "ThousandsSeparator", Put, |m, _, c| m.set_separators(c, SeparatorChange::Thousands(separator(c)?)));
        handlers.on("Application", "International", Get, Self::international);
        handlers.on("Application", "Charts", Get, Self::active_charts);

        handlers.on("Workbook", "CodeName", Get, |m, t, c| m.code_name(t, c, None));
        handlers.on("Worksheet", "CodeName", Get, |m, t, c| {
            let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
            m.code_name(t, c, Some(sheet))
        });
        handlers.on("Workbook", "HasVBProject", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, meta| Ok(AutoValue::Bool(meta.model.definitions().macro_enabled())))
        });

        handlers.on("Worksheet", "Type", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
            // xlExcel4MacroSheet and xlWorksheet.
            m.with_target(t, |_, meta| Ok(AutoValue::I4(if meta.macro_sheets.contains(&sheet) { 3 } else { -4167 })))
        });
        handlers.on("Worksheet", "Next", Get, |m, t, c| m.sheet_beside(t, c, 1));
        handlers.on("Worksheet", "Previous", Get, |m, t, c| m.sheet_beside(t, c, -1));
        handlers.on("Worksheet", "EnableCalculation", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::Bool(true)))
        });
        handlers.on("Worksheet", "EnableCalculation", Put, |m, t, c| {
            if !geometry::boolean(c.arg(0))? {
                return Err(AutoError::not_modelled("Worksheet.EnableCalculation = False", RANGES));
            }
            m.with_target(t, |_, _| Ok(AutoValue::Empty))
        });
        handlers.on("Worksheet", "StandardWidth", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |access, _| {
                let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
                let host = Self::session_of(access, c)?.host();
                host.standard_column_characters(sheet).map(AutoValue::R8).ok_or_else(refused)
            })
        });
        handlers.on("Worksheet", "StandardWidth", Put, |m, t, c| {
            let [width] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let width = super::report_draw::number(width)?;
            let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
            if !(0.0..=255.0).contains(&width) {
                return Err(AutoError::excel(1004, "Column width must be between 0 and 255 characters."));
            }
            m.mutate_with_owner(t, c, RANGES, |session, _| {
                if session.host().protection_refuses(sheet, crate::ProtectedEdit::Columns).map_err(|reason| AutoError::not_modelled(reason, RANGES))? {
                    return Err(AutoError::excel(1004, "Method 'StandardWidth' of object '_Worksheet' failed"));
                }
                let edits = crate::prepare_default_column_width(session.host(), sheet, width)
                    .map_err(|_| AutoError::excel(1004, "Unable to set the StandardWidth property of the Worksheet class"))?;
                Ok(crate::SessionCommand::Edit { edits })
            })?;
            Ok(AutoValue::Empty)
        });
        handlers.on("Worksheet", "Tab", Get, |m, t, c| m.sheet_part(t, c, "Tab", ReportItem::Tab));
        handlers.on("Tab", "Color", Get, |m, t, c| m.tab_color(t, c));
        handlers.on("Tab", "ColorIndex", Get, |m, t, c| m.tab_color(t, c));
        handlers.on("Tab", "Color", Put, |m, t, c| m.put_tab_color(t, c));
        handlers.on("Tab", "ColorIndex", Put, |m, t, c| m.put_tab_color(t, c));
        handlers.on("Tab", "ThemeColor", Put, |m, t, c| m.put_tab_color(t, c));
        handlers.on("Tab", "TintAndShade", Put, |m, t, c| m.put_tab_color(t, c));

        handlers.on("Worksheet", "Outline", Get, |m, t, c| m.sheet_part(t, c, "Outline", ReportItem::Outline));
        for (member, rows) in [("SummaryRow", true), ("SummaryColumn", false)] {
            let (get, put): (calc_object_model::Handler<Self>, calc_object_model::Handler<Self>) = if rows {
                (|m, t, c| m.summary_side(t, c, true), |m, t, c| m.put_summary_side(t, c, true))
            } else {
                (|m, t, c| m.summary_side(t, c, false), |m, t, c| m.put_summary_side(t, c, false))
            };
            handlers.on("Outline", member, Get, get);
            handlers.on("Outline", member, Put, put);
        }
        handlers.on("Outline", "ShowLevels", Method, |m, t, c| {
            for (index, rows) in [(0, true), (1, false)] {
                if let Some(level) = super::range_edits::optional_number(c.arg(index), 0).ok().filter(|level| *level != 0) {
                    let level = u8::try_from(level).ok().filter(|level| *level <= 8).ok_or_else(refused)?;
                    m.change_outline(t, c, rows, OutlineChange::ShowLevel(level))?;
                }
            }
            Ok(AutoValue::Empty)
        });

        handlers.on("Worksheet", "Protection", Get, |m, t, c| m.sheet_part(t, c, "Protection", ReportItem::Protection));
        for (member, _) in ALLOWED {
            handlers.on("Protection", member, Get, |m, t, c| {
                no_args(c)?;
                let (_, flag) = ALLOWED.iter().find(|(name, _)| *name == c.member.name).ok_or_else(geometry::type_mismatch)?;
                m.read_host(t, |session, sheet, _| {
                    Ok(AutoValue::Bool(session.host().sheet_protection(sheet).is_some_and(|held| held.allows(*flag))))
                })
            });
        }
    }

    /// `Evaluate("A1:B2")` and `[A1:B2]` are the range; any other formula is its value. The application's reads names
    /// and references as the active sheet does, a worksheet's as that sheet does.
    fn evaluate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let AutoValue::Text(text) = call.arg(0) else { return Ok(call.arg(0).clone()) };
        if matches!(target.key, ObjectKey::Application)
            && let Some(reply) = self.active_book_call(target, call)
        {
            return reply;
        }
        let text = text.to_string_lossy();
        let text = text.strip_prefix('=').unwrap_or(&text).trim().to_owned();
        if text.is_empty() || text.encode_utf16().count() > 255 {
            // CVErr(xlErrValue): Evaluate takes 255 characters.
            return Ok(AutoValue::Error(2015));
        }
        self.with_target(target, |access, _| {
            let session = Self::session_of(access, call)?;
            let sheet = match target.key {
                ObjectKey::Worksheet { sheet, .. } => sheet,
                _ => Self::session_active_sheet(session).ok_or_else(refused)?,
            };
            let anchor = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
            if let calc_fml::reference::TextReference::Area(area) = session.host().resolve_reference_text(anchor, &text) {
                return self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells);
            }
            use calc_engine::{InspectionRefusal, NotModeled};
            let open = session.host().inspect_formula(anchor).map_err(|why| AutoError::not_modelled(format!("Evaluate: {why}"), RANGES))?;
            // Excel calls what the formula calls: macros and the functions of add-ins.
            match open.with_calls_for_program().evaluate_reference(&format!("={text}")) {
                Ok(value) => match value.as_reference().cloned() {
                    Some(reference) => self.acquire(access, &reference, RangeAxis::Cells),
                    None => worksheet_function::function_result(&value),
                },
                // Text that is no formula is CVErr(xlErrValue).
                Err(InspectionRefusal::NotModeled(NotModeled::Compile(calc_fml::CompileError::Rejected { .. }))) => Ok(AutoValue::Error(2015)),
                Err(why) => Err(AutoError::not_modelled(format!("Evaluate: {}", crate::inspection_reason(&why)), RANGES)),
            }
        })
    }

    /// `Application.International(XlApplicationInternational)`.
    fn international(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        use calc_func::locale::{CurrencyNegativePattern, CurrencyPlacement, CurrencySpacing, DateComponentOrder};
        let index = geometry::integer(call.arg(0))?;
        let answer = self.with_target(target, |_, meta| {
            let profile = profile_of(meta);
            let text = |text: &str| Ok(AutoValue::text(text));
            let yes = |yes: bool| Ok(AutoValue::Bool(yes));
            let unknown = || AutoError::not_modelled(format!("Application.International({index}) under {:?}", profile.id), RANGES);
            let date = profile.short_date_pattern;
            // Every number under South Africa's settings is as Excel 16.0.20625 answered.
            match index {
                // The program's language, and that its functions have English names.
                1 => Ok(AutoValue::I4(1)),
                34 => yes(false),
                2 => country_of(profile.id).map(AutoValue::I4).ok_or_else(|| AutoError::not_modelled("Application.International(2)", RANGES)),
                3 => text(profile.decimal_separator),
                4 => text(profile.thousands_separator),
                5 => text(profile.list_separator),
                6 => text("R"),
                7 => text("C"),
                8 => text("r"),
                9 => text("c"),
                10 => text("["),
                11 => text("]"),
                12 => text("{"),
                13 => text("}"),
                14 => text(&super::local_text::column_separator(&profile).to_string()),
                15 => text(";"),
                16 => text("@"),
                17 => text(profile.date_separator),
                18 => text(profile.time_separator),
                19 => text("y"),
                20 | 23 => text("m"),
                21 => text("d"),
                22 => text("h"),
                24 => text("s"),
                25 => text(profile.currency_symbol),
                26 => text("General"),
                27 => Ok(AutoValue::I4(profile.currency_decimals)),
                32 => Ok(AutoValue::I4(match profile.short_date_order {
                    DateComponentOrder::Mdy => 0,
                    DateComponentOrder::Dmy => 1,
                    DateComponentOrder::Ymd => 2,
                })),
                // The numbers of Windows' LOCALE_INEGCURR.
                28 => {
                    use CurrencyNegativePattern::{LeadingMinus, MinusOnAmount, Parentheses, TrailingMinus};
                    let spaced = !matches!(profile.currency_spacing, CurrencySpacing::None);
                    let before = matches!(profile.currency_placement, CurrencyPlacement::Before);
                    Ok(AutoValue::I4(match (before, spaced, profile.currency_negative_pattern) {
                        (true, false, Parentheses) => 0,
                        (true, false, LeadingMinus) => 1,
                        (true, false, MinusOnAmount) => 2,
                        (true, false, TrailingMinus) => 3,
                        (false, false, Parentheses) => 4,
                        (false, false, LeadingMinus | MinusOnAmount) => 5,
                        (false, false, TrailingMinus) => 7,
                        (false, true, LeadingMinus | MinusOnAmount) => 8,
                        (true, true, LeadingMinus) => 9,
                        (false, true, TrailingMinus) => 10,
                        (true, true, TrailingMinus) => 11,
                        (true, true, MinusOnAmount) => 12,
                        (true, true, Parentheses) => 14,
                        (false, true, Parentheses) => 15,
                    }))
                }
                29 => Ok(AutoValue::I4(2)),
                // Names of months and days have three letters for compatibility, whatever the language.
                30 | 31 => Ok(AutoValue::I4(3)),
                33 => yes(!profile.system_time.ok_or_else(unknown)?.contains("AM/PM")),
                35 => yes(profile.id != calc_func::locale::LocaleId::EnUs),
                36 => yes(!matches!(profile.currency_spacing, CurrencySpacing::None)),
                38 => yes(!matches!(profile.currency_negative_pattern, CurrencyNegativePattern::Parentheses)),
                39 | 40 => yes(true),
                41 => yes(date.contains("MM")),
                42 => yes(date.contains("dd")),
                43 => yes(date.contains("yyyy")),
                44 => {
                    let long = profile.system_long_date.ok_or_else(unknown)?;
                    let day = long.match_indices('d').map(|(at, _)| at).last();
                    yes(long.contains("mmmm") && long.find('m') < day)
                }
                45 => yes(profile.system_time.ok_or_else(unknown)?.starts_with("hh")),
                37 => Ok(AutoValue::Bool(matches!(profile.currency_placement, CurrencyPlacement::Before))),
                _ => Err(cannot_get("Application", "International")),
            }
        })?;
        // Excel gives every number as a Double.
        Ok(if let AutoValue::I4(number) = answer { AutoValue::R8(f64::from(number)) } else { answer })
    }

    fn set_separators(&self, call: &Call<'_>, change: SeparatorChange) -> Reply {
        let own = self.metadata()?.workbook;
        let Some(region) = self.runtime().change_separators(own, change) else {
            return Err(AutoError::not_modelled(format!("Application.{} of a character that DNA Calc does not separate numbers with", call.member.name), "dc-3zb90"));
        };
        self.settle_setting("Application.DecimalSeparator", SessionCommand::SetRegion(region))?;
        Ok(AutoValue::Empty)
    }

    fn active_charts(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_target(target, |_, meta| {
            Ok(AutoValue::Object(object("Sheets", ObjectKey::Charts(self.active_book_id(meta.workbook)?))))
        })
    }

    /// The name of the module of the workbook or sheet: "" where the file has none, as for a sheet a macro added.
    fn code_name(&self, target: &ObjectRef, call: &Call<'_>, of: Option<SheetId>) -> Reply {
        no_args(call)?;
        self.with_target(target, |access, meta| {
            if let Some(name) = self.seen_code_name(meta.workbook, of) {
                return Ok(AutoValue::text(&name));
            }
            let names = Self::session_of(access, call)?.host().vba_document_names()
                .map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), RANGES))?;
            Ok(AutoValue::text(names.iter().find(|(_, sheet)| *sheet == of).map_or("", |(name, _)| name.as_str())))
        })
    }

    fn sheet_beside(&self, target: &ObjectRef, call: &Call<'_>, step: isize) -> Reply {
        no_args(call)?;
        self.with_target(target, |_, meta| {
            let ObjectKey::Worksheet { sheet, .. } = target.key else { return Err(geometry::type_mismatch()) };
            let sheets = meta.model.sheets();
            let beside = sheets.iter().position(|tab| tab.id() == sheet)
                .and_then(|index| index.checked_add_signed(step)).and_then(|index| sheets.get(index));
            beside.map_or(Ok(AutoValue::Empty), |tab| Self::project_sheet(meta, tab.id()))
        })
    }

    fn tab_color(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.read_host(target, |session, sheet, _| {
            let host = session.host();
            let color = host.model().definitions().tab_color(sheet);
            // A tab without a color: Color is False, ColorIndex is xlColorIndexNone.
            Ok(match (color, call.member.name.as_str()) {
                (None, "Color") => AutoValue::Bool(false),
                (None, _) => AutoValue::I4(-4142),
                (color, "Color") => AutoValue::I4(color_bgr(host, color, 0)?),
                (color, _) => AutoValue::I4(color_index(host, color)?),
            })
        })
    }

    fn put_tab_color(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let color = match call.member.name.as_str() {
            "Color" if matches!(call.arg(0), AutoValue::Bool(false)) => None,
            "Color" => {
                let crate::FillColor::Rgb(text) = super::formatting::color_of(call)? else { return Err(refused()) };
                crate::format::color(&text).map_err(|_| refused())?
            }
            "ColorIndex" => match geometry::integer(call.arg(0))? {
                -4142 => None,
                index @ 1..=56 => Some(calc_doc_model::StyleColor { indexed: Some((index + 7).to_string()), ..Default::default() }),
                _ => return Err(AutoError::excel(9, "Subscript out of range")),
            },
            // A tint of 0 leaves the color as it is, which is what the recorder writes.
            "TintAndShade" if super::report_draw::number(call.arg(0))? == 0.0 => {
                return self.read_host(target, |_, _, _| Ok(AutoValue::Empty));
            }
            _ => return Err(AutoError::not_modelled(format!("Tab.{}", call.member.name), RANGES)),
        };
        self.change_sheet(target, call, |sheet| CellEdit::TabColor { sheet, color: color.clone() })
    }

    fn change_sheet(&self, target: &ObjectRef, call: &Call<'_>, edit: impl Fn(SheetId) -> CellEdit) -> Reply {
        let ObjectKey::Report { sheet, .. } = target.key else { return Err(geometry::type_mismatch()) };
        // The tab of a protected sheet changes too (Excel 16.0.20729).
        self.mutate_with_owner(target, call, RANGES, |_, _| {
            Ok(SessionCommand::Edit { edits: vec![edit(sheet)] })
        })
    }

    fn change_outline(&self, target: &ObjectRef, call: &Call<'_>, rows: bool, change: OutlineChange) -> Reply {
        let ObjectKey::Report { sheet, .. } = target.key else { return Err(geometry::type_mismatch()) };
        self.mutate_with_owner(target, call, RANGES, |session, _| {
            // AllowFormattingRows lets rows close and open (Excel 16.0.20729).
            let edit = match (call.member.name.as_str(), rows) {
                ("ShowLevels", true) => crate::ProtectedEdit::Rows,
                ("ShowLevels", false) => crate::ProtectedEdit::Columns,
                _ => crate::ProtectedEdit::Sheet,
            };
            self.guard_edit_as(session, sheet, edit, || match call.member.name.as_str() {
                "ShowLevels" => super::protection::protected_command(),
                name => AutoError::excel(1004, format!("Unable to set the {name} property of the Outline class")),
            })?;
            let revision = session.host().revision().get();
            Ok(SessionCommand::Command(WorkbookCommand::Outline { sheet, rows, revision, change: change.clone() }))
        })
    }

    /// xlSummaryAbove 0 and xlSummaryBelow 1; xlSummaryOnLeft -4131 and xlSummaryOnRight -4152.
    fn summary_side(&self, target: &ObjectRef, call: &Call<'_>, rows: bool) -> Reply {
        no_args(call)?;
        self.read_host(target, |session, sheet, _| {
            let axis = if rows { crate::Axis::Rows } else { crate::Axis::Columns };
            let after = session.host().model().definitions().axis_layouts().summary_after(sheet, axis);
            Ok(AutoValue::I4(match (rows, after) {
                (true, true) => 1,
                (true, false) => 0,
                (false, true) => -4152,
                (false, false) => -4131,
            }))
        })
    }

    fn put_summary_side(&self, target: &ObjectRef, call: &Call<'_>, rows: bool) -> Reply {
        let after = match (rows, geometry::integer(call.arg(0))?) {
            (true, 1) | (false, -4152) => true,
            (true, 0) | (false, -4131) => false,
            _ => return Err(refused()),
        };
        let held = self.read_host(target, |session, sheet, _| {
            let axis = if rows { crate::Axis::Rows } else { crate::Axis::Columns };
            Ok(session.host().model().definitions().axis_layouts().summary_after(sheet, axis))
        })?;
        if held == after {
            return Ok(AutoValue::Empty);
        }
        self.change_outline(target, call, rows, OutlineChange::SummaryAfter(after))
    }
}
