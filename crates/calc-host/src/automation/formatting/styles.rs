//! `Range.Style` and the members of one `Style`: the Cell Styles gallery's apply command over named cell styles.
use super::*;

const STYLE_OWNER: &str = "dc-lj4j5";

impl WorkbookAutomation {
    /// Intern a stable handle for the style at position `pos` in `styles.cell_styles`.
    /// Keyed by `(xf_id, folded_name)`: `cell_style_formats` is append-only, so a deleted style's
    /// handle never aliases a later style even if the same name is added again.
    fn style_handle(
        &self,
        styles: &calc_doc_model::StyleTable,
        pos: usize,
    ) -> Result<u32, AutoError> {
        let style = styles.cell_styles.get(pos).ok_or_else(format_error)?;
        let key = (style.xf_id, style.name.to_lowercase());
        self.with_book_state(|state| {
            let handles = &mut state.style_handles;
            if let Some(existing) = handles.iter().position(|entry| *entry == key) {
                return Ok(existing as u32);
            }
            let id = u32::try_from(handles.len()).map_err(|_| format_error())?;
            handles.push(key);
            Ok(id)
        })
    }

    /// Resolve a stable `ObjectKey::Style { index: handle }` to its current position in `cell_styles`.
    pub(super) fn resolve_style_pos(
        &self,
        styles: &calc_doc_model::StyleTable,
        handle: u32,
    ) -> Result<usize, AutoError> {
        let (xf_id, name_lower) = self
            .with_book_state(|state| state.style_handles.get(handle as usize).cloned())
            .ok_or_else(|| AutoError::excel(424, "Object required"))?;
        styles
            .cell_styles
            .iter()
            .position(|s| s.xf_id == xf_id && s.name.to_lowercase() == name_lower)
            .ok_or_else(|| AutoError::excel(424, "Object required"))
    }

    pub(super) fn register_range_styles(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "Style", InvokeKind::Get, Self::range_style);
        handlers.on("Range", "Style", InvokeKind::Put, Self::put_range_style);
        handlers.on("Workbook", "Styles", InvokeKind::Get, Self::workbook_styles);
        handlers.on("Styles", "Count", InvokeKind::Get, Self::styles_count);
        handlers.on("Styles", "Item", InvokeKind::Get, Self::styles_item);
        handlers.on("Styles", "_Default", InvokeKind::Get, Self::styles_item);
        handlers.on("Styles", "Add", InvokeKind::Method, Self::styles_add);
        handlers.on("Style", "Delete", InvokeKind::Method, Self::style_delete);
        handlers.on("Style", "Font", InvokeKind::Get, Self::style_font);
        handlers.on("Style", "Interior", InvokeKind::Get, Self::style_interior);
        handlers.on(
            "Style",
            "NumberFormat",
            InvokeKind::Put,
            Self::style_put_number_format,
        );
        handlers.on("Style", "Borders", InvokeKind::Get, |m, t, c| {
            let ObjectKey::Style { workbook, index } = t.key else { return Err(geometry::type_mismatch()) };
            let key = |edge| ObjectKey::StyleEdge { workbook, index, edge };
            m.with_target(t, |_, _| Ok(AutoValue::Empty))?;
            Ok(AutoValue::Object(match c.args.len() {
                0 => object("Borders", key(0)),
                _ => object("Border", key(Self::style_edge(integral_format_arg(c)?)?)),
            }))
        });
        for kind in [InvokeKind::Get, InvokeKind::Put] {
            handlers.on("Style", "NumberFormatLocal", kind, |m, t, c| {
                let mut profile = None;
                m.with_target(t, |_, meta| {
                    profile = meta.formats.profile;
                    Ok(AutoValue::Empty)
                })?;
                m.format_code_local(t, c, profile)
            });
        }
        for member in ["IncludeNumber", "IncludeFont", "IncludeAlignment", "IncludeBorder", "IncludePatterns", "IncludeProtection"] {
            handlers.on("Style", member, InvokeKind::Get, |m, t, c| {
                format_arity(c, 0)?;
                let ObjectKey::Style { index, .. } = t.key else { return Err(geometry::type_mismatch()) };
                m.with_write(|session| {
                    let styles = session.host().styles();
                    let xf = styles.cell_styles[m.resolve_style_pos(styles, index)?].xf_id;
                    let base = styles.cell_style_formats.get(xf as usize).ok_or_else(format_error)?;
                    Ok(AutoValue::Bool(match c.member.name.as_str() {
                        "IncludeNumber" => base.apply_number_format,
                        "IncludeFont" => base.apply_font,
                        "IncludeAlignment" => base.apply_alignment,
                        "IncludeBorder" => base.apply_border,
                        "IncludePatterns" => base.apply_fill,
                        _ => base.apply_protection,
                    }))
                })
            });
            handlers.on("Style", member, InvokeKind::Put, |m, t, c| {
                format_arity(c, 1)?;
                let ObjectKey::Style { index, .. } = t.key else { return Err(geometry::type_mismatch()) };
                let on = geometry::boolean(c.arg(0))?;
                m.change_style(c, index, |index| crate::StyleChange::Part { index, member: c.member.name.clone(), on })
            });
        }
        handlers.on("Style", "ReadingOrder", InvokeKind::Put, |m, t, c| {
            format_arity(c, 1)?;
            let ObjectKey::Style { index, .. } = t.key else { return Err(geometry::type_mismatch()) };
            let order = reading_order_arg(c)?;
            m.change_style(c, index, |index| crate::StyleChange::ReadingOrder { index, order })
        });
        // A style merges no cells: Excel can neither read nor set this one (Excel 16.0.20729).
        handlers.on("Style", "MergeCells", InvokeKind::Get, |_, _, _| Err(AutoError::excel(1004, "Unable to get the MergeCells property of the Style class")));
        handlers.on("Style", "MergeCells", InvokeKind::Put, |_, _, _| Err(AutoError::excel(1004, "Unable to set the MergeCells property of the Style class")));
        for member in ["WrapText", "ShrinkToFit", "Locked", "FormulaHidden", "AddIndent"] {
            handlers.on("Style", member, InvokeKind::Put, Self::style_put_flag);
        }
        for member in [
            "HorizontalAlignment",
            "VerticalAlignment",
            "IndentLevel",
            "Orientation",
        ] {
            handlers.on("Style", member, InvokeKind::Put, Self::style_put_alignment);
        }
        for member in [
            "Name",
            "NameLocal",
            "BuiltIn",
            "NumberFormat",
            "Value",
            "_Default",
            "HorizontalAlignment",
            "VerticalAlignment",
            "WrapText",
            "ShrinkToFit",
            "AddIndent",
            "ReadingOrder",
            "IndentLevel",
            "Orientation",
            "Locked",
            "FormulaHidden",
        ] {
            handlers.on("Style", member, InvokeKind::Get, Self::style_member);
        }
    }

    /// Changes a style, by its handle.
    pub(super) fn change_style(&self, call: &Call<'_>, index: u32, change: impl Fn(u32) -> crate::StyleChange) -> Reply {
        self.with_write(|session| {
            style_can_change(session, call)?;
            let place = self.resolve_style_pos(session.host().styles(), index)? as u32;
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable { change: change(place) }));
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(format!("{}: {error:?}", call.label()), STYLE_OWNER));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    fn range_style(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.with_range(target, |access, meta, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Range.Style inside a worksheet invocation",
                    OWNER,
                ));
            };
            let host = session.host();
            let samples = format_samples(host, range.areas())
                .map_err(|r| AutoError::not_modelled(r, OWNER))?;
            let styles = host.styles();
            let mut uniform = None;
            for at in samples {
                let parent = styles
                    .cell_formats
                    .get(host.cell_style(at) as usize)
                    .and_then(|xf| xf.xf_id)
                    .unwrap_or(0);
                let index = styles
                    .cell_styles
                    .iter()
                    .position(|s| s.xf_id == parent)
                    .ok_or_else(|| {
                        AutoError::not_modelled(
                            "Range.Style of a format without a named style",
                            OWNER,
                        )
                    })?;
                if uniform.is_some_and(|prior| prior != index) {
                    return Ok(AutoValue::Null);
                }
                uniform = Some(index);
            }
            let pos = uniform.ok_or_else(format_error)?;
            let index = self.style_handle(styles, pos)?;
            Ok(AutoValue::Object(object(
                "Style",
                ObjectKey::Style {
                    workbook: meta.workbook,
                    index,
                },
            )))
        })
    }

    /// Give the range the style of that name, as `Range.Style = "Name"` does.
    pub(in crate::automation) fn put_named_style(&self, target: &ObjectRef, call: &Call<'_>, name: &str) -> Reply {
        self.put_range_style(target, &call.with(vec![AutoValue::text(name)]))
    }

    fn put_range_style(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let named = match call.arg(0) {
            AutoValue::Text(text) => Some(text.to_string_lossy()),
            AutoValue::Object(style) if matches!(style.key, ObjectKey::Style { .. }) => None,
            _ => return Err(format_error()),
        };
        let given = match call.arg(0) {
            AutoValue::Object(ObjectRef {
                key: ObjectKey::Style { index, workbook },
                ..
            }) => Some((*index, *workbook)),
            _ => None,
        };
        let workbook = self.metadata()?.workbook;
        // Refused by protection, Range.Style is error 450 where other formats are 1004 (Excel 16.0.20625, mvf1
        // protection matrix; dc-irelq).
        let guard = |session: &HostSession, area: GridArea| {
            self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Format, || {
                AutoError::excel(450, "Wrong number of arguments or invalid property assignment")
            })
        };
        self.mutate_areas_guarded(target, call, OWNER, guard, |session, range| {
            let styles = session.host().styles();
            // A built-in style enters the workbook with its first use. (dc-jiaqa)
            if let Some(name) = &named
                && !styles.cell_styles.iter().any(|style| style.name.to_lowercase() == name.to_lowercase())
            {
                let edits = crate::prepare_cell_style(session.host(), range.areas(), name).map_err(|_| no_such_style())?;
                return Ok(SessionCommand::Edit { edits });
            }
            let index = match (&named, given) {
                (Some(name), _) => styles
                    .cell_styles
                    .iter()
                    .position(|s| s.name.to_lowercase() == name.to_lowercase())
                    .ok_or_else(no_such_style)?,
                (None, Some((handle, from))) if from == workbook => {
                    self.resolve_style_pos(styles, handle)?
                }
                _ => return Err(format_error()),
            };
            let xf_id = styles
                .cell_styles
                .get(index)
                .ok_or_else(format_error)?
                .xf_id;
            Ok(SessionCommand::Command(WorkbookCommand::FormatCells {
                areas: range.areas().to_vec(),
                patch: FormatPatch {
                    style: Some(xf_id),
                    ..Default::default()
                },
            }))
        })
    }

    fn style_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let ObjectKey::Style { index, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    format!("{} inside a worksheet invocation", call.label()),
                    OWNER,
                ));
            };
            let host = session.host();
            let styles = host.styles();
            let pos = self.resolve_style_pos(styles, index)?;
            let style = &styles.cell_styles[pos];
            Ok(match call.member.name.as_str() {
                "Name" | "NameLocal" | "Value" | "_Default" => AutoValue::text(&style.name),
                "HorizontalAlignment"
                | "VerticalAlignment"
                | "WrapText"
                | "ShrinkToFit"
                | "AddIndent"
                | "ReadingOrder"
                | "IndentLevel"
                | "Orientation"
                | "Locked"
                | "FormulaHidden" => {
                    let base = styles
                        .cell_style_formats
                        .get(style.xf_id as usize)
                        .ok_or_else(|| {
                            AutoError::not_modelled(
                                format!("{} of a missing style format", call.label()),
                                STYLE_OWNER,
                            )
                        })?;
                    let alignment = base.alignment.as_ref();
                    match call.member.name.as_str() {
                        "HorizontalAlignment" => AutoValue::I4(format_enum_value(
                            HORIZONTAL,
                            alignment.and_then(|a| a.horizontal.as_deref()),
                            call,
                        )?),
                        "VerticalAlignment" => AutoValue::I4(format_enum_value(
                            VERTICAL,
                            alignment.and_then(|a| a.vertical.as_deref()),
                            call,
                        )?),
                        "WrapText" => AutoValue::Bool(alignment.is_some_and(|a| a.wrap_text)),
                        "AddIndent" => AutoValue::Bool(alignment.is_some_and(|a| a.justify_last_line)),
                        "ReadingOrder" => AutoValue::I4(reading_order_value(alignment.and_then(|a| a.reading_order))),
                        // A style that sets no indentation answers Null (Excel 16.0.20729).
                        "IndentLevel" if alignment.is_none_or(|a| a.indent.is_none()) => AutoValue::Null,
                        "ShrinkToFit" => {
                            AutoValue::Bool(alignment.is_some_and(|a| a.shrink_to_fit))
                        }
                        "IndentLevel" => {
                            let indent = alignment.and_then(|a| a.indent.as_deref()).unwrap_or("0");
                            AutoValue::I4(indent.parse().map_err(|_| {
                                AutoError::not_modelled(
                                    format!("Style.IndentLevel stored as {indent}"),
                                    STYLE_OWNER,
                                )
                            })?)
                        }
                        "Orientation" => {
                            let rotation = alignment
                                .and_then(|a| a.text_rotation.as_deref())
                                .unwrap_or("0");
                            AutoValue::I4(match rotation.parse::<i32>() {
                                Ok(0) => -4128,
                                Ok(n @ 1..=90) => n,
                                Ok(n @ 91..=180) => 90 - n,
                                Ok(255) => XL_VERTICAL_TEXT,
                                _ => {
                                    return Err(AutoError::not_modelled(
                                        format!("Style.Orientation stored as {rotation}"),
                                        STYLE_OWNER,
                                    ));
                                }
                            })
                        }
                        "Locked" => AutoValue::Bool(
                            base.protection
                                .as_ref()
                                .and_then(|p| p.locked)
                                .unwrap_or(true),
                        ),
                        _ => AutoValue::Bool(
                            base.protection
                                .as_ref()
                                .and_then(|p| p.hidden)
                                .unwrap_or(false),
                        ),
                    }
                }
                "BuiltIn" => AutoValue::Bool(style.builtin_id.is_some()),
                _ => {
                    let base = styles
                        .cell_style_formats
                        .get(style.xf_id as usize)
                        .ok_or_else(|| {
                            AutoError::not_modelled(
                                "Style.NumberFormat of a missing style format",
                                OWNER,
                            )
                        })?;
                    let id = base.number_format_id.unwrap_or(0);
                    let code = styles
                        .number_formats
                        .iter()
                        .find(|n| n.id == id)
                        .map(|n| n.code.as_str())
                        .or_else(|| host.builtin_format(id))
                        .ok_or_else(|| {
                            AutoError::not_modelled(
                                "Style.NumberFormat for an unknown format ID",
                                OWNER,
                            )
                        })?;
                    AutoValue::text(code)
                }
            })
        })
    }

    fn workbook_styles(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.with_target(target, |_, meta| {
            Ok(AutoValue::Object(object(
                "Styles",
                ObjectKey::Styles(meta.workbook),
            )))
        })
    }

    fn styles_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Styles.Count inside a worksheet invocation",
                    STYLE_OWNER,
                ));
            };
            Ok(AutoValue::I4(listed_styles(session.host().styles()).len() as i32))
        })
    }

    /// `Styles(Index)`: a one-based position or a name (compared without regard to case).
    fn styles_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        // Excel lists every built-in style, in the order of the names. Here one enters the workbook when it is asked for.
        let name = self.with_write(|session| {
            let name = match call.arg(0) {
                AutoValue::Text(name) => name.to_string_lossy(),
                place => {
                    let place = geometry::integer(place).map_err(|_| format_error())?;
                    let names = listed_styles(session.host().styles());
                    usize::try_from(place - 1).ok().and_then(|place| names.get(place).cloned()).ok_or_else(format_error)?
                }
            };
            let table = session.host().styles();
            if !table.cell_styles.iter().any(|style| style.name.to_lowercase() == name.to_lowercase())
                && calc_doc::cell_styles::unused_cell_styles(table).any(|unused| unused.eq_ignore_ascii_case(&name))
            {
                let mut table = (**table).clone();
                crate::format::use_cell_style(session.host(), &mut table, &name);
                session.execute(SessionCommand::Edit { edits: vec![crate::CellEdit::Styles(std::sync::Arc::new(table))] });
                self.context_changed(session);
            }
            Ok(AutoValue::text(&name))
        })?;
        let AutoValue::Text(name) = name else { return Err(format_error()) };
        let name = name.to_string_lossy().to_lowercase();
        self.with_target(target, |access, meta| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Styles.Item inside a worksheet invocation",
                    STYLE_OWNER,
                ));
            };
            let styles = session.host().styles();
            let pos = styles.cell_styles.iter().position(|s| s.name.to_lowercase() == name)
                .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
            let index = self.style_handle(styles, pos)?;
            Ok(AutoValue::Object(object(
                "Style",
                ObjectKey::Style {
                    workbook: meta.workbook,
                    index,
                },
            )))
        })
    }

    /// `Styles.Add(Name, BasedOn)`: a new style with Normal's format, or `BasedOn`'s first cell's format.
    fn styles_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let AutoValue::Text(name) = call.arg(0) else {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        };
        let name = name.to_string_lossy();
        let based_on = match call.arg(1) {
            AutoValue::Missing | AutoValue::Empty => None,
            AutoValue::Object(ObjectRef {
                key:
                    ObjectKey::Range(held)
                    | ObjectKey::RangeView {
                        reference: held, ..
                    },
                ..
            }) => {
                let mut cell_style = None;
                self.with_access(|mut access| {
                    let resolved = self.resolve(&mut access, held)?;
                    let Access::Session(session, _) = access else {
                        return Err(AutoError::not_modelled(
                            "Styles.Add inside a worksheet invocation",
                            STYLE_OWNER,
                        ));
                    };
                    cell_style = Some(session.host().cell_style(resolved.areas()[0].first()));
                    Ok(AutoValue::Empty)
                })?;
                cell_style
            }
            _ => return Err(format_error()),
        };
        let workbook = self.metadata()?.workbook;
        let _ = target;
        let index = self.with_write(|session| {
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable {
                    change: crate::StyleChange::Add {
                        name: name.clone(),
                        based_on,
                        parts: None,
                    },
                }),
            );
            if receipt.error.is_some() {
                return Err(AutoError::excel(1004, "Add method of Styles class failed"));
            }
            self.context_changed(session);
            let styles = session.host().styles();
            let handle = self.style_handle(styles, styles.cell_styles.len() - 1)?;
            Ok(AutoValue::I4(handle as i32))
        })?;
        let AutoValue::I4(index) = index else {
            return Err(format_error());
        };
        Ok(AutoValue::Object(object(
            "Style",
            ObjectKey::Style {
                workbook,
                index: index as u32,
            },
        )))
    }

    fn style_font(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let ObjectKey::Style { workbook, index } = target.key else {
            return Err(geometry::type_mismatch());
        };
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Style.Font inside a worksheet invocation",
                    STYLE_OWNER,
                ));
            };
            self.resolve_style_pos(session.host().styles(), index)?;
            Ok(AutoValue::Object(object(
                "Font",
                ObjectKey::Style { workbook, index },
            )))
        })
    }

    fn style_interior(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let ObjectKey::Style { workbook, index } = target.key else {
            return Err(geometry::type_mismatch());
        };
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Style.Interior inside a worksheet invocation",
                    STYLE_OWNER,
                ));
            };
            self.resolve_style_pos(session.host().styles(), index)?;
            Ok(AutoValue::Object(object(
                "Interior",
                ObjectKey::Style { workbook, index },
            )))
        })
    }

    pub(super) fn style_font_get(&self, target: &ObjectRef, call: &Call<'_>, index: u32) -> Reply {
        format_arity(call, 0)?;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    format!("{} inside a worksheet invocation", call.label()),
                    STYLE_OWNER,
                ));
            };
            let host = session.host();
            let styles = host.styles();
            let pos = self.resolve_style_pos(styles, index)?;
            let style = &styles.cell_styles[pos];
            let base = styles
                .cell_style_formats
                .get(style.xf_id as usize)
                .ok_or_else(|| {
                    AutoError::not_modelled("Style.Font of a missing style format", STYLE_OWNER)
                })?;
            let font = match base.font_id {
                Some(id) => styles.fonts.get(id as usize),
                None => styles.fonts.first(),
            };
            super::font::read_font_member(host, font, call)
        })
    }

    pub(super) fn style_font_put(&self, target: &ObjectRef, call: &Call<'_>, index: u32) -> Reply {
        format_arity(call, 1)?;
        let patch = super::font::parse_font_patch(call)?;
        patch.validate().map_err(|_| format_error())?;
        let _ = target;
        // Bold and Italic do it for a style (Excel 16.0.20729).
        if call.member.name == "FontStyle" {
            return Err(AutoError::excel(1004, "Unable to set the FontStyle property of the Font class"));
        }
        let member = call.member.name.as_str();
        self.with_write(|session| {
            style_can_change(session, call)?;
            let pos = self.resolve_style_pos(session.host().styles(), index)? as u32;
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable {
                    change: crate::StyleChange::Font {
                        index: pos,
                        patch: Box::new(patch.clone()),
                    },
                }),
            );
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Style.Font.{member}: {error:?}"),
                    STYLE_OWNER,
                ));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    pub(super) fn style_interior_get(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        index: u32,
    ) -> Reply {
        format_arity(call, 0)?;
        let member = call.member.name.as_str();
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    format!("{} inside a worksheet invocation", call.label()),
                    STYLE_OWNER,
                ));
            };
            let host = session.host();
            let styles = host.styles();
            let pos = self.resolve_style_pos(styles, index)?;
            let style = &styles.cell_styles[pos];
            let base = styles
                .cell_style_formats
                .get(style.xf_id as usize)
                .ok_or_else(|| {
                    AutoError::not_modelled("Style.Interior of a missing style format", STYLE_OWNER)
                })?;
            let fill = match base.fill_id {
                Some(id) => styles.fills.get(id as usize),
                None => styles.fills.first(),
            };
            if member == "TintAndShade" {
                return super::interior::read_interior_tint(fill).map(AutoValue::R8);
            }
            if member == "PatternTintAndShade" {
                return super::interior::read_pattern_tint(fill).map(AutoValue::R8);
            }
            super::interior::read_interior_member(host, fill, member).map(|value| color_number(member, value))
        })
    }

    pub(super) fn style_interior_put(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        index: u32,
    ) -> Reply {
        format_arity(call, 1)?;
        let patch = super::interior::parse_interior_patch(call)?;
        let _ = target;
        let member = call.member.name.as_str();
        self.with_write(|session| {
            style_can_change(session, call)?;
            let pos = self.resolve_style_pos(session.host().styles(), index)? as u32;
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable {
                    change: crate::StyleChange::Interior {
                        index: pos,
                        patch: patch.clone(),
                    },
                }),
            );
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Style.Interior.{member}: {error:?}"),
                    STYLE_OWNER,
                ));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// `Style.HorizontalAlignment/VerticalAlignment/IndentLevel/Orientation = value` for an unused style (dc-lj4j5).
    fn style_put_alignment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let ObjectKey::Style { index, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        let member = call.member.name.as_str();
        let (mut horizontal, mut vertical, mut indent, mut rotation) = (None, None, None, None);
        match member {
            "HorizontalAlignment" => horizontal = Some(format_enum_keyword(HORIZONTAL, call)?),
            "VerticalAlignment" => vertical = Some(format_enum_keyword(VERTICAL, call)?),
            "IndentLevel" => {
                let level = integral_format_arg(call)?;
                if !(0..=15).contains(&level) {
                    return Err(format_error());
                }
                indent = Some(level as u16);
            }
            "Orientation" => {
                rotation = Some(match integral_format_arg(call)? {
                    n @ -90..=90 => n as i16,
                    -4128 => 0,
                    -4171 => 90,
                    -4170 => -90,
                    XL_VERTICAL_TEXT => 255,
                    _ => return Err(format_error()),
                });
            }
            _ => unreachable!("registered style alignment property"),
        }
        self.with_write(|session| {
            style_can_change(session, call)?;
            let pos = self.resolve_style_pos(session.host().styles(), index)? as u32;
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable {
                    change: crate::StyleChange::Alignment {
                        index: pos,
                        horizontal: horizontal.clone(),
                        vertical: vertical.clone(),
                        indent,
                        rotation,
                    },
                }),
            );
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Style.{member}: {error:?}"),
                    STYLE_OWNER,
                ));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// `Style.NumberFormat = code` for a style no cell format uses; one in use is refused (dc-lj4j5).
    fn style_put_number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let ObjectKey::Style { index, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        let AutoValue::Text(code) = call.arg(0) else {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        };
        let code = code.to_string_lossy();
        self.with_write(|session| {
            style_can_change(session, call)?;
            let pos = self.resolve_style_pos(session.host().styles(), index)? as u32;
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable {
                    change: crate::StyleChange::NumberFormat {
                        index: pos,
                        code: code.clone(),
                    },
                }),
            );
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Style.NumberFormat: {error:?}"),
                    STYLE_OWNER,
                ));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// `Style.WrapText/ShrinkToFit/Locked/FormulaHidden = bool` for a style no cell format uses (dc-lj4j5).
    fn style_put_flag(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let ObjectKey::Style { index, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        let AutoValue::Bool(value) = call.arg(0) else {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        };
        let member = call.member.name.clone();
        self.with_write(|session| {
            style_can_change(session, call)?;
            let pos = self.resolve_style_pos(session.host().styles(), index)? as u32;
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable {
                    change: crate::StyleChange::Flag {
                        index: pos,
                        member: member.clone(),
                        value: *value,
                    },
                }),
            );
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Style.{member}: {error:?}"),
                    STYLE_OWNER,
                ));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    fn style_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let ObjectKey::Style { index, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        self.with_write(|session| {
            let styles = session.host().styles();
            let pos = self.resolve_style_pos(styles, index)?;
            let style = &styles.cell_styles[pos];
            if style.name.eq_ignore_ascii_case("Normal") {
                return Err(AutoError::excel(1004, "Delete method of Style class failed"));
            }
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable {
                    change: crate::StyleChange::Remove { index: pos as u32 },
                }),
            );
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Style.Delete: {error:?}"),
                    STYLE_OWNER,
                ));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }
}

/// The names of a workbook's cell styles as Excel lists them: its own and the built-in ones, in alphabetical order.
fn listed_styles(styles: &calc_doc_model::StyleTable) -> Vec<String> {
    let unused = calc_doc::cell_styles::unused_cell_styles(styles).map(str::to_owned);
    let mut names: Vec<_> = styles.cell_styles.iter().map(|style| style.name.clone()).chain(unused).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// No style changes while the active sheet is protected (Excel 16.0.20729).
fn style_can_change(session: &HostSession, call: &Call<'_>) -> Result<(), AutoError> {
    let active = WorkbookAutomation::session_active_sheet(session);
    if !active.is_some_and(|sheet| session.host().sheet_contents_protected(sheet)) {
        return Ok(());
    }
    let label = call.label();
    let (class, member) = label.split_once('.').unwrap_or(("Style", &label));
    Err(AutoError::excel(1004, format!("Unable to set the {member} property of the {class} class")))
}

/// A style that the workbook does not have, or no longer has (Excel 16.0.20729).
fn no_such_style() -> AutoError {
    AutoError::excel(450, "Wrong number of arguments or invalid property assignment")
}
