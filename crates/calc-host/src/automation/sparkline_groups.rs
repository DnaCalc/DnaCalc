//! Sparklines (dc-3zb90): `Range.SparklineGroups`, the groups and what is in them. Each change is one of
//! [`crate::SparklineChange`], which the Sparkline tab uses too. A group is held by one of its cells, so it stays the same
//! object while others come and go.
use super::chart_parts::one;
use super::report::report;
use super::report_draw::number;
use super::*;
use crate::SparklineChange;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{SparklineGroup, StyleColor};
use calc_object_model::{Handler, ReportItem, SparkPart, SparkPlace};

/// `XlSparkType` and the group's `type`.
const KINDS: [(i64, &str); 3] = [(1, "line"), (2, "column"), (3, "stacked")];
/// `XlDisplayBlanksAs` and the group's `displayEmptyCellsAs`.
const BLANKS: [(i64, &str); 3] = [(1, "gap"), (2, "zero"), (3, "span")];

/// The colors of a group that a macro makes; those of the Insert tab are of the theme (Excel 16.0.20729).
const MACRO_COLORS: [(&str, &str); 8] = [
    ("series", "FF376092"), ("negative", "FFD00000"), ("axis", "FF000000"), ("markers", "FFD00000"),
    ("first", "FFD00000"), ("last", "FFD00000"), ("high", "FFD00000"), ("low", "FFD00000"),
];

fn failed(call: &Call<'_>, why: impl std::fmt::Display) -> AutoError {
    AutoError::excel(1004, format!("{} failed: {why}", call.label()))
}

pub(super) fn area_of(target: crate::ReferenceTarget) -> Option<GridArea> {
    if let crate::ReferenceTarget::Area(area) = target { Some(area) } else { None }
}

fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

/// What a color belongs to: its name in a change, whether the group shows it, and its name in the file.
fn part(group: &SparklineGroup, part: SparkPart) -> (&'static str, bool, &'static str) {
    match part {
        SparkPart::Series => ("series", true, "colorSeries"),
        SparkPart::Axis => ("axis", group.axis, "colorAxis"),
        SparkPart::Negative => ("negative", group.negative, "colorNegative"),
        SparkPart::Markers => ("markers", group.markers, "colorMarkers"),
        SparkPart::High => ("high", group.high, "colorHigh"),
        SparkPart::Low => ("low", group.low, "colorLow"),
        SparkPart::First => ("first", group.first, "colorFirst"),
        SparkPart::Last => ("last", group.last, "colorLast"),
    }
}

fn place_of(target: &ObjectRef) -> Result<SparkPlace, AutoError> {
    match &target.key {
        ObjectKey::Report { item: ReportItem::Sparklines(place), .. } => Ok(*place),
        _ => Err(gone()),
    }
}

/// The group with a sparkline in `cell`.
fn group_at(session: &HostSession, cell: CellKey) -> Result<SparklineGroup, AutoError> {
    let host = session.host();
    host.model().definitions().sparklines(cell.sheet()).iter()
        .find(|group| group.sparklines.iter().any(|line| host.sparkline_cell(cell.sheet(), &line.cell) == Some(cell)))
        .cloned().ok_or_else(gone)
}

/// The cells of a group's sparklines, in its order.
fn cells(session: &HostSession, sheet: SheetId, group: &SparklineGroup) -> Vec<CellKey> {
    group.sparklines.iter().filter_map(|line| session.host().sparkline_cell(sheet, &line.cell)).collect()
}

fn index(value: &AutoValue, count: usize) -> Result<usize, AutoError> {
    usize::try_from(geometry::integer(value)? - 1).ok().filter(|at| *at < count)
        .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))
}

impl WorkbookAutomation {
    pub(super) fn register_sparklines(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };

        on("Range", "SparklineGroups", Get, |m, t, c| {
            no_args(c)?;
            // It lives longer than the range it was asked of.
            m.with_range(t, |access, _, range, _| Ok(AutoValue::Object(object("SparklineGroups", ObjectKey::RangeFormat(m.retain_range(access, range)?)))))
        });
        on("SparklineGroups", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.groups_in(t)?.1.len() as i32))
        });
        for member in ["Item", "_Default"] {
            on("SparklineGroups", member, Get, |m, t, c| {
                let (workbook, groups) = m.groups_in(t)?;
                let cell = groups[index(one(c)?, groups.len())?];
                Ok(report(workbook, cell.sheet(), "SparklineGroup", ReportItem::Sparklines(SparkPlace::Group(cell))))
            });
        }
        on("SparklineGroups", "Add", Method, |m, t, c| {
            if c.args.len() != 2 {
                return Err(geometry::bad_count());
            }
            let kind = Self::spark_kind(c.arg(0))?;
            let data = c.arg(1).as_text().ok_or_else(geometry::type_mismatch)?;
            let (workbook, areas) = m.spark_areas(t)?;
            let [area] = areas.as_slice() else { return Err(failed(c, "several areas")) };
            m.change_sparklines(c, area.sheet(), |session| {
                let group = SparklineChange::AddGroup { data: Self::spark_data(session, area.sheet(), &data)?, cells: *area, kind: kind.clone() };
                let paint = |(part, rgb): &(&str, &str)| SparklineChange::Paint {
                    cell: area.first(), part: (*part).to_owned(), color: StyleColor { rgb: Some((*rgb).to_owned()), ..StyleColor::default() },
                };
                Ok(SparklineChange::Several(std::iter::once(group).chain(MACRO_COLORS.iter().map(paint)).collect()))
            })?;
            Ok(report(workbook, area.sheet(), "SparklineGroup", ReportItem::Sparklines(SparkPlace::Group(area.first()))))
        });
        on("SparklineGroups", "Clear", Method, |m, t, c| m.change_selected(t, c, |cell| SparklineChange::Delete { cell }));
        on("SparklineGroups", "ClearGroups", Method, |m, t, c| m.change_selected(t, c, |cell| SparklineChange::DeleteGroup { cell }));
        on("SparklineGroups", "Ungroup", Method, |m, t, c| m.change_selected(t, c, |cell| SparklineChange::Ungroup { cell }));
        on("SparklineGroups", "Group", Method, |m, t, c| {
            // The cell whose group gives the settings.
            let cell = m.spark_cells(one(c)?)?.first();
            m.group_selected(t, c, cell)
        });

        // One group.
        on("SparklineGroup", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.spark_group(t, |_, group| Ok(AutoValue::I4(group.sparklines.len() as i32)))
        });
        on("SparklineGroup", "Item", Get, |m, t, c| {
            let asked = one(c)?.clone();
            let (workbook, sheet, _) = Self::report_key(t)?;
            m.spark_group(t, |session, group| {
                let cells = cells(session, sheet, group);
                let cell = cells[index(&asked, cells.len())?];
                Ok(report(workbook, sheet, "Sparkline", ReportItem::Sparklines(SparkPlace::One(cell))))
            })
        });
        on("SparklineGroup", "Location", Get, |m, t, c| {
            no_args(c)?;
            let sheet = Self::report_key(t)?.1;
            let mut areas = Vec::new();
            m.spark_group(t, |session, group| {
                areas = crate::special_cells::rectangles(sheet, &cells(session, sheet, group).iter().map(|cell| (cell.row(), cell.column())).collect());
                Ok(AutoValue::Empty)
            })?;
            m.range_of(t, areas)
        });
        on("Sparkline", "Location", Get, |m, t, c| {
            no_args(c)?;
            let SparkPlace::One(cell) = place_of(t)? else { return Err(gone()) };
            m.spark_group(t, |_, _| Ok(AutoValue::Empty))?;
            m.range_of(t, vec![GridArea::cell(cell)])
        });
        on("SparklineGroup", "SourceData", Get, |m, t, c| m.spark_source(t, c, |source| source.group_data.or(source.group_list).or(source.data)));
        on("Sparkline", "SourceData", Get, |m, t, c| m.spark_source(t, c, |source| source.data));
        on("SparklineGroup", "DateRange", Get, |m, t, c| m.spark_source(t, c, |source| Some(source.dates.unwrap_or_default())));
        for (member, kind) in [("DateRange", Put), ("ModifyDateRange", Method)] {
            on("SparklineGroup", member, kind, |m, t, c| {
                let dates = one(c)?.as_text().ok_or_else(geometry::type_mismatch)?;
                m.spark_option(t, c, "dates", dates)
            });
        }
        for (member, kind) in [("SourceData", Put), ("ModifySourceData", Method)] {
            on("Sparkline", member, kind, |m, t, c| {
                let data = one(c)?.as_text().ok_or_else(geometry::type_mismatch)?;
                m.change_spark_group(t, c, |session, cell| Ok(SparklineChange::Data { cell, data: Self::spark_data(session, cell.sheet(), &data)? }))
            });
            on("SparklineGroup", member, kind, |m, t, c| {
                let data = one(c)?.as_text().ok_or_else(geometry::type_mismatch)?;
                m.place_group(t, c, None, Some(&data))
            });
        }
        for (member, kind) in [("ModifyLocation", Method), ("Location", InvokeKind::Putref)] {
            on("SparklineGroup", member, kind, |m, t, c| {
                let area = m.spark_cells(one(c)?)?;
                m.place_group(t, c, Some(area), None)
            });
        }
        on("SparklineGroup", "Modify", Method, |m, t, c| {
            if c.args.len() != 2 {
                return Err(geometry::bad_count());
            }
            let area = m.spark_cells(c.arg(0))?;
            let data = c.arg(1).as_text().ok_or_else(geometry::type_mismatch)?;
            m.place_group(t, c, Some(area), Some(&data))
        });
        on("SparklineGroup", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.change_spark_group(t, c, |_, cell| Ok(SparklineChange::DeleteGroup { cell }))
        });
        on("SparklineGroup", "Type", Get, |m, t, c| {
            no_args(c)?;
            m.spark_group(t, |_, group| {
                let kind = group.kind.as_deref().unwrap_or("line");
                Ok(AutoValue::I4(KINDS.iter().find(|(_, name)| *name == kind).map_or(1, |(number, _)| *number) as i32))
            })
        });
        on("SparklineGroup", "Type", Put, |m, t, c| {
            let kind = Self::spark_kind(one(c)?)?;
            m.change_spark_group(t, c, |_, cell| Ok(SparklineChange::Kind { cell, kind: kind.clone() }))
        });
        on("SparklineGroup", "DisplayBlanksAs", Get, |m, t, c| {
            no_args(c)?;
            m.spark_group(t, |_, group| {
                let how = group.empty_cells.as_deref().unwrap_or("zero");
                Ok(AutoValue::I4(BLANKS.iter().find(|(_, name)| *name == how).map_or(2, |(number, _)| *number) as i32))
            })
        });
        on("SparklineGroup", "DisplayBlanksAs", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            let (_, how) = BLANKS.iter().find(|(number, _)| *number == value).ok_or_else(|| failed(c, "the value is out of range"))?;
            m.spark_option(t, c, "empty", (*how).to_owned())
        });
        on("SparklineGroup", "DisplayHidden", Get, |m, t, c| {
            no_args(c)?;
            m.spark_group(t, |_, group| Ok(AutoValue::Bool(group.hidden)))
        });
        on("SparklineGroup", "DisplayHidden", Put, |m, t, c| m.spark_switch(t, c, "hidden"));
        on("SparklineGroup", "LineWeight", Get, |m, t, c| {
            no_args(c)?;
            m.spark_group(t, |_, group| {
                Ok(AutoValue::R8(group.line_weight.as_deref().and_then(|text| text.trim().parse().ok()).unwrap_or(0.75)))
            })
        });
        on("SparklineGroup", "LineWeight", Put, |m, t, c| {
            let weight = number(one(c)?)?;
            m.spark_option(t, c, "weight", weight.to_string())
        });
        on("SparklineGroup", "PlotBy", Get, |m, t, c| {
            no_args(c)?;
            // Only where the data has as many rows as columns is there a choice.
            m.with_spark_place(t, |session, cell| {
                let source = session.host().sparkline_sources(cell).ok_or_else(gone)?;
                if !source.square {
                    return Ok(AutoValue::I4(0));
                }
                let first = source.data.as_deref().and_then(|text| area_of(session.host().resolve_reference_text(cell, text)));
                Ok(AutoValue::I4(if first.is_none_or(|area| area.row_count() == 1) { 1 } else { 2 }))
            })
        });
        on("SparklineGroup", "PlotBy", Put, |m, t, c| {
            let wanted = geometry::integer(one(c)?)?;
            let now = geometry::integer(&m.invoke_named(t, "PlotBy", Get, &[])?)?;
            match (now, wanted) {
                _ if now == wanted => Ok(AutoValue::Empty),
                (1, 2) | (2, 1) => m.change_spark_group(t, c, |_, cell| Ok(SparklineChange::Switch { cell })),
                _ => Err(failed(c, "the data does not have as many rows as columns")),
            }
        });

        // The parts of a group.
        for (class, member) in [("SparklineGroup", "Points"), ("SparklineGroup", "Axes"), ("SparkAxes", "Horizontal"), ("SparkAxes", "Vertical")] {
            on(class, member, Get, |m, t, c| {
                no_args(c)?;
                m.spark_part(t, match c.member.name.as_str() {
                    "Points" => ("SparkPoints", SparkPlace::Points),
                    "Axes" => ("SparkAxes", SparkPlace::Axes),
                    "Horizontal" => ("SparkHorizontalAxis", SparkPlace::Horizontal),
                    _ => ("SparkVerticalAxis", SparkPlace::Vertical),
                })
            });
        }
        on("SparklineGroup", "SeriesColor", Get, |m, t, c| {
            no_args(c)?;
            m.spark_part(t, ("FormatColor", |cell| SparkPlace::Paint(cell, SparkPart::Series)))
        });
        for member in ["Negative", "Markers", "Highpoint", "Lowpoint", "Firstpoint", "Lastpoint"] {
            on("SparkPoints", member, Get, |m, t, c| {
                no_args(c)?;
                m.spark_part(t, ("SparkColor", match c.member.name.as_str() {
                    "Negative" => |cell| SparkPlace::Color(cell, SparkPart::Negative),
                    "Markers" => |cell| SparkPlace::Color(cell, SparkPart::Markers),
                    "Highpoint" => |cell| SparkPlace::Color(cell, SparkPart::High),
                    "Lowpoint" => |cell| SparkPlace::Color(cell, SparkPart::Low),
                    "Firstpoint" => |cell| SparkPlace::Color(cell, SparkPart::First),
                    _ => |cell| SparkPlace::Color(cell, SparkPart::Last),
                }))
            });
        }
        on("SparkHorizontalAxis", "Axis", Get, |m, t, c| {
            no_args(c)?;
            m.spark_part(t, ("SparkColor", |cell| SparkPlace::Color(cell, SparkPart::Axis)))
        });
        on("SparkHorizontalAxis", "IsDateAxis", Get, |m, t, c| {
            no_args(c)?;
            m.spark_group(t, |_, group| Ok(AutoValue::Bool(group.date_axis)))
        });
        on("SparkHorizontalAxis", "RightToLeftPlotOrder", Get, |m, t, c| {
            no_args(c)?;
            m.spark_group(t, |_, group| Ok(AutoValue::Bool(group.right_to_left)))
        });
        on("SparkHorizontalAxis", "RightToLeftPlotOrder", Put, |m, t, c| m.spark_switch(t, c, "rightToLeft"));
        for member in ["MinScaleType", "MaxScaleType", "CustomMinScaleValue", "CustomMaxScaleValue"] {
            on("SparkVerticalAxis", member, Get, |m, t, c| {
                no_args(c)?;
                m.spark_group(t, |_, group| {
                    let low = c.member.name.contains("Min");
                    let (kind, held) = if low { (&group.min_axis, &group.manual_min) } else { (&group.max_axis, &group.manual_max) };
                    if c.member.name.starts_with("Custom") {
                        let value = held.as_deref().and_then(|text| text.trim().parse::<f64>().ok());
                        return Ok(AutoValue::R8(value.unwrap_or(0.0)));
                    }
                    // XlSparkScale.
                    Ok(AutoValue::I4(match kind.as_deref() { Some("group") => 1, Some("custom") => 3, _ => 2 }))
                })
            });
            on("SparkVerticalAxis", member, Put, |m, t, c| {
                let side = if c.member.name.contains("Min") { "min" } else { "max" };
                if c.member.name.starts_with("Custom") {
                    return m.spark_option(t, c, &format!("{side}Value"), number(one(c)?)?.to_string());
                }
                let kind = match geometry::integer(one(c)?)? {
                    1 => "group",
                    2 => "individual",
                    3 => "custom",
                    _ => return Err(failed(c, "the value is out of range")),
                };
                m.spark_option(t, c, &format!("{side}Kind"), kind.to_owned())
            });
        }
        on("SparkColor", "Visible", Get, |m, t, c| {
            no_args(c)?;
            let SparkPlace::Color(_, own) = place_of(t)? else { return Err(gone()) };
            m.spark_group(t, |_, group| Ok(AutoValue::Bool(part(group, own).1)))
        });
        on("SparkColor", "Visible", Put, |m, t, c| {
            let SparkPlace::Color(_, own) = place_of(t)? else { return Err(gone()) };
            if own == SparkPart::Axis {
                return m.spark_switch(t, c, "axis");
            }
            let on = geometry::boolean(one(c)?)?;
            m.change_spark_group(t, c, |_, cell| {
                Ok(SparklineChange::Show { cell, point: part(&SparklineGroup::default(), own).0.to_owned(), on })
            })
        });
        on("SparkColor", "Color", Get, |m, t, c| {
            no_args(c)?;
            let SparkPlace::Color(cell, own) = place_of(t)? else { return Err(gone()) };
            let (workbook, sheet, _) = Self::report_key(t)?;
            m.spark_group(t, |_, _| Ok(report(workbook, sheet, "FormatColor", ReportItem::Sparklines(SparkPlace::Paint(cell, own)))))
        });
        for kind in [Get, Put] {
            on("FormatColor", "ThemeColor", kind, |m, t, c| m.spark_paint(t, c));
        }
    }

    fn spark_kind(value: &AutoValue) -> Result<Option<String>, AutoError> {
        let value = geometry::integer(value)?;
        KINDS.iter().find(|(number, _)| *number == value).map(|(_, name)| Some((*name).to_owned()))
            .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))
    }

    /// The cells that `text` names, as a formula on `sheet` reads it.
    fn spark_data(session: &HostSession, sheet: SheetId, text: &str) -> Result<GridArea, AutoError> {
        let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
        area_of(session.host().resolve_reference_text(origin, text.trim().trim_start_matches('=')))
            .ok_or_else(|| AutoError::excel(1004, "The reference is not valid"))
    }

    /// The areas of a `SparklineGroups`, with its workbook.
    pub(super) fn spark_areas(&self, target: &ObjectRef) -> Result<(u64, Vec<GridArea>), AutoError> {
        let mut found = (0, Vec::new());
        self.with_range(target, |_, _, range, _| {
            found = (self.workbook_identity()?, range.areas().to_vec());
            Ok(AutoValue::Empty)
        })?;
        Ok(found)
    }

    /// The groups with a sparkline in the range: the first such cell of each.
    fn groups_in(&self, target: &ObjectRef) -> Result<(u64, Vec<CellKey>), AutoError> {
        let (workbook, areas) = self.spark_areas(target)?;
        let mut found = Vec::new();
        self.with_range(target, |access, _, _, _| {
            let Access::Session(session, _) = access else { return Err(gone()) };
            let sheet = areas[0].sheet();
            for group in session.host().model().definitions().sparklines(sheet) {
                found.extend(cells(session, sheet, group).into_iter().find(|cell| areas.iter().any(|area| area.contains(*cell))));
            }
            Ok(AutoValue::Empty)
        })?;
        Ok((workbook, found))
    }

    fn change_sparklines(
        &self, call: &Call<'_>, sheet: SheetId, make: impl Fn(&HostSession) -> Result<SparklineChange, AutoError>,
    ) -> Reply {
        self.drawing_edits(call, |session| {
            self.guard_drawing_objects(session, sheet)?;
            let change = make(session)?;
            crate::sparklines::prepare(session.host(), sheet, session.host().revision().get(), change).map_err(|why| failed(call, why))
        })
    }

    /// The change made to the sparklines in the range; a range without any is left as it is.
    fn change_selected(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(CellKey) -> SparklineChange) -> Reply {
        no_args(call)?;
        let (_, areas) = self.spark_areas(target)?;
        let (_, groups) = self.groups_in(target)?;
        let Some(&cell) = groups.first() else { return Ok(AutoValue::Empty) };
        self.change_sparklines(call, cell.sheet(), |_| {
            Ok(SparklineChange::Selected { areas: areas.clone(), change: Box::new(change(cell)) })
        })
    }

    fn group_selected(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey) -> Reply {
        let (_, areas) = self.spark_areas(target)?;
        self.change_sparklines(call, cell.sheet(), |_| {
            Ok(SparklineChange::Selected { areas: areas.clone(), change: Box::new(SparklineChange::Group { cell }) })
        })
    }

    /// `use_it` with the session and the cell that holds the object's group.
    fn with_spark_place(&self, target: &ObjectRef, mut use_it: impl FnMut(&HostSession, CellKey) -> Reply) -> Reply {
        let cell = place_of(target)?.cell();
        self.read_host(target, |session, _, _| use_it(session, cell))
    }

    fn spark_group(&self, target: &ObjectRef, mut read: impl FnMut(&HostSession, &SparklineGroup) -> Reply) -> Reply {
        self.with_spark_place(target, |session, cell| read(session, &group_at(session, cell)?))
    }

    fn spark_source(&self, target: &ObjectRef, call: &Call<'_>, take: impl Fn(crate::SparklineSources) -> Option<String>) -> Reply {
        no_args(call)?;
        self.with_spark_place(target, |session, cell| {
            let source = session.host().sparkline_sources(cell).ok_or_else(gone)?;
            take(source).map(|text| AutoValue::text(&text)).ok_or_else(|| failed(call, "the data is no one range"))
        })
    }

    fn spark_part(&self, target: &ObjectRef, (class, place): (&str, fn(CellKey) -> SparkPlace)) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        self.with_spark_place(target, |session, cell| {
            group_at(session, cell)?;
            Ok(report(workbook, sheet, class, ReportItem::Sparklines(place(cell))))
        })
    }

    fn change_spark_group(
        &self, target: &ObjectRef, call: &Call<'_>, make: impl Fn(&HostSession, CellKey) -> Result<SparklineChange, AutoError>,
    ) -> Reply {
        let cell = place_of(target)?.cell();
        self.change_sparklines(call, cell.sheet(), |session| make(session, cell))
    }

    fn spark_option(&self, target: &ObjectRef, call: &Call<'_>, name: &str, value: String) -> Reply {
        self.change_spark_group(target, call, |_, cell| Ok(SparklineChange::Option { cell, name: name.to_owned(), value: value.clone() }))
    }

    fn spark_switch(&self, target: &ObjectRef, call: &Call<'_>, name: &str) -> Reply {
        let on = geometry::boolean(one(call)?)?;
        self.spark_option(target, call, name, if on { "on" } else { "off" }.to_owned())
    }

    /// Other cells for a group, other data, or both.
    fn place_group(&self, target: &ObjectRef, call: &Call<'_>, area: Option<GridArea>, data: Option<&str>) -> Reply {
        self.change_spark_group(target, call, |session, cell| {
            let sheet = cell.sheet();
            let held = session.host().sparkline_sources(cell).ok_or_else(gone)?;
            let data = data.or(held.group_data.as_deref()).or(held.group_list.as_deref()).ok_or_else(|| failed(call, "the data is no one range"))?;
            let own = held.cells.as_deref().and_then(|text| area_of(session.host().resolve_reference_text(cell, text)));
            let area = area.or(own).ok_or_else(|| failed(call, "the sparklines are in no one row or column"))?;
            Ok(SparklineChange::Place { cell, data: Self::spark_data(session, sheet, data)?, cells: area })
        })
    }

    fn spark_cells(&self, value: &AutoValue) -> Result<GridArea, AutoError> {
        let AutoValue::Object(cells) = value else { return Err(geometry::type_mismatch()) };
        let mut found = None;
        self.with_range(cells, |_, _, range, _| {
            found = Some(range.areas()[0]);
            Ok(AutoValue::Empty)
        })?;
        found.ok_or_else(geometry::type_mismatch)
    }

    fn range_of(&self, target: &ObjectRef, areas: Vec<GridArea>) -> Reply {
        let reference = ReferenceLike::from_areas(areas).map_err(|_| gone())?;
        self.with_target(target, |access, _| self.acquire(access, &reference, RangeAxis::Cells))
    }

    /// `FormatColor` of a sparkline group: its color, theme color and tint. `None` where the object is another's.
    pub(super) fn spark_paint(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let Ok(SparkPlace::Paint(_, own)) = place_of(target) else {
            return Err(AutoError::not_modelled(call.label(), super::range_facts::RANGES));
        };
        let member = call.member.name.as_str();
        if call.member.invoke == Get {
            no_args(call)?;
            return self.spark_group(target, |session, group| {
                let held = group.colour(part(group, own).2);
                Ok(match member {
                    "Color" => {
                        let look = held.and_then(|color| session.host().sparkline_colour(color));
                        let rgb = match &look {
                            // The last six digits, without the opacity.
                            Some(crate::LookColor::Rgb(text)) => text.get(text.len().saturating_sub(6)..).and_then(|rgb| u32::from_str_radix(rgb, 16).ok()),
                            _ => None,
                        };
                        let [_, red, green, blue] = rgb.unwrap_or(0).to_be_bytes();
                        AutoValue::I4(i32::from(red) | i32::from(green) << 8 | i32::from(blue) << 16)
                    }
                    "TintAndShade" => AutoValue::R8(held.and_then(|color| color.tint.as_deref()?.trim().parse().ok()).unwrap_or(0.0)),
                    _ => held.and_then(|color| color.theme.as_deref()?.trim().parse::<i32>().ok()).map_or(AutoValue::I4(0), |index| AutoValue::I4(index + 1)),
                })
            });
        }
        let value = one(call)?;
        let wrong = || AutoError::excel(1004, "Application-defined or object-defined error");
        let color = |held: Option<&StyleColor>| -> Result<StyleColor, AutoError> {
            let mut new = StyleColor::default();
            match member {
                "Color" => {
                    let rgb = u32::try_from(geometry::integer(value)?).ok().filter(|rgb| *rgb <= 0x00FF_FFFF).ok_or_else(wrong)?;
                    let [red, green, blue, _] = rgb.to_le_bytes();
                    new.rgb = Some(format!("FF{red:02X}{green:02X}{blue:02X}"));
                }
                "TintAndShade" => {
                    let tint = number(value)?;
                    if !(-1.0..=1.0).contains(&tint) {
                        return Err(wrong());
                    }
                    new = held.cloned().unwrap_or_default();
                    new.tint = (tint != 0.0).then(|| tint.to_string());
                }
                _ => {
                    let index = geometry::integer(value)?;
                    if !(1..=12).contains(&index) {
                        return Err(AutoError::excel(9, "Subscript out of range"));
                    }
                    new.theme = Some((index - 1).to_string());
                }
            }
            Ok(new)
        };
        self.change_spark_group(target, call, |session, cell| {
            let group = group_at(session, cell)?;
            let (name, _, stored) = part(&group, own);
            Ok(SparklineChange::Paint { cell, part: name.to_owned(), color: color(group.colour(stored))? })
        })
    }
}
