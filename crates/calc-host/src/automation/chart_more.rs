//! Common members of charts beside their data and their looks (dc-3zb90): the data table, how empty cells are drawn, labels
//! for every series at once, a chart sheet as a sheet, and what a chart object shares with other drawings.

use super::chart_groups::OWNER;
use super::chart_parts::one;
use super::report::report;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{ChartBlanks, ChartDataTable};
use calc_object_model::{Handler, ReportItem};

/// `XlDisplayBlanksAs`.
const BLANKS: [(i64, ChartBlanks); 3] = [(1, ChartBlanks::Gap), (2, ChartBlanks::Zero), (3, ChartBlanks::Span)];

fn failed(call: &Call<'_>, class: &str) -> AutoError {
    let way = if call.member.invoke == Get { "get" } else { "set" };
    AutoError::excel(1004, format!("Unable to {way} the {} property of the {class} class", call.member.name))
}

/// The field of a data table that a member is.
fn border<'a>(table: &'a mut ChartDataTable, member: &str) -> &'a mut bool {
    match member {
        "HasBorderHorizontal" => &mut table.horizontal,
        "HasBorderVertical" => &mut table.vertical,
        "HasBorderOutline" => &mut table.outline,
        _ => &mut table.keys,
    }
}

impl WorkbookAutomation {
    pub(super) fn register_chart_more(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        on("Chart", "DisplayBlanksAs", Get, |m, t, c| {
            no_args(c)?;
            let held = m.real_chart(t, |chart| chart.looks.blanks)?;
            Ok(AutoValue::I4(BLANKS.iter().find(|(_, blanks)| *blanks == held).map_or(1, |(value, _)| *value as i32)))
        });
        on("Chart", "DisplayBlanksAs", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            let (_, blanks) = BLANKS.iter().find(|(known, _)| *known == value).ok_or_else(|| failed(c, "Chart"))?;
            m.change_chart(t, c, |chart| {
                chart.looks.blanks = *blanks;
                Ok(())
            })
        });
        on("Chart", "HasDataTable", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |chart| AutoValue::Bool(chart.data_table.is_some()))
        });
        on("Chart", "HasDataTable", Put, |m, t, c| {
            let shown = geometry::boolean(one(c)?)?;
            let (held, offered) = m.real_chart(t, |chart| (chart.data_table.is_some(), ChartDataTable::offered(&chart.plots)))?;
            if held == shown {
                return Ok(AutoValue::Empty);
            }
            if !offered {
                return Err(failed(c, "Chart"));
            }
            // A chart in Excel's older look has a table without settings of its own.
            if shown && m.real_chart(t, |chart| chart.looks.style <= 48 && !crate::chart::page_look(chart))? {
                return m.change_chart(t, c, |chart| {
                    let table = ChartDataTable { horizontal: true, vertical: true, outline: true, keys: true, ..Default::default() };
                    chart.data_table = Some(table);
                    Ok(())
                });
            }
            m.design_chart(t, c, &[crate::ChartDesign::DataTable(shown.then_some(true))])
        });
        on("Chart", "DataTable", Get, |m, t, c| {
            no_args(c)?;
            if m.real_chart(t, |chart| chart.data_table.is_none())? {
                return Err(failed(c, "Chart"));
            }
            let (part, (workbook, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
            Ok(report(workbook, sheet, "DataTable", ReportItem::Chart(part)))
        });
        for member in ["HasBorderHorizontal", "HasBorderVertical", "HasBorderOutline", "ShowLegendKey"] {
            on("DataTable", member, Get, |m, t, c| {
                no_args(c)?;
                let table = m.real_chart(t, |chart| chart.data_table.clone())?;
                let mut table = table.ok_or_else(|| AutoError::excel(424, "Object required"))?;
                Ok(AutoValue::Bool(*border(&mut table, &c.member.name)))
            });
            on("DataTable", member, Put, |m, t, c| {
                let on = geometry::boolean(one(c)?)?;
                m.change_chart(t, c, |chart| {
                    *border(chart.data_table.as_mut().ok_or_else(|| AutoError::excel(424, "Object required"))?, &c.member.name) = on;
                    Ok(())
                })
            });
        }
        on("DataTable", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.design_chart(t, c, &[crate::ChartDesign::DataTable(None)])?;
            Ok(AutoValue::Bool(true))
        });
        // The chart is drawn from its cells whenever it is shown.
        on("Chart", "Refresh", Method, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |_| AutoValue::Empty)
        });
        // The chart stays the active one, and Selection what it was (Excel 16.0.20729).
        on("Chart", "Deselect", Method, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |_| ())?;
            Ok(AutoValue::Empty)
        });
        on("Chart", "ApplyDataLabels", Method, |m, t, c| {
            for series in m.every_series(t)? {
                m.series_apply_labels(&series, c)?;
            }
            Ok(AutoValue::Empty)
        });
        on("Series", "ApplyDataLabels", Method, |m, t, c| {
            m.series_apply_labels(t, c)?;
            Ok(AutoValue::Bool(true))
        });

        // A chart sheet is a sheet of the workbook.
        for (member, kind) in [("Delete", Method), ("Move", Method), ("Copy", Method), ("Protect", Method), ("_Protect", Method), ("Unprotect", Method), ("Index", Get), ("Next", Get), ("Previous", Get), ("Tab", Get), ("CodeName", Get)] {
            on("Chart", member, kind, |m, t, c| {
                let (workbook, sheet, _) = Self::report_key(t)?;
                let own = m.with_target(t, |_, meta| Ok(AutoValue::Bool(meta.chart_sheets.contains(&sheet))))?;
                if !matches!(own, AutoValue::Bool(true)) {
                    return Err(AutoError::excel(1004, format!("Method '{}' of object '_Chart' failed", c.member.name)));
                }
                m.invoke_named(&object("Worksheet", ObjectKey::Worksheet { workbook, sheet }), c.member.name.trim_start_matches('_'), c.member.invoke, &c.args)
            });
        }
        for (member, kind) in [("PageSetup", Get), ("PrintPreview", Method), ("PrintOut", Method), ("_PrintOut", Method), ("__PrintOut", Method)] {
            on("Chart", member, kind, |m, t, c| {
                m.real_chart(t, |_| ())?;
                let (workbook, sheet, _) = Self::report_key(t)?;
                let own = m.with_target(t, |_, meta| Ok(AutoValue::Bool(meta.chart_sheets.contains(&sheet))))?;
                if !matches!(own, AutoValue::Bool(true)) {
                    if c.member.name == "PageSetup" {
                        no_args(c)?;
                        return Ok(report(workbook, sheet, "PageSetup", ReportItem::ChartPage(Self::chart_token(t)?)));
                    }
                    return Err(AutoError::not_modelled(format!("{} of a chart on a worksheet", c.label()), "dc-3zb90"));
                }
                if c.member.name == "PageSetup" {
                    no_args(c)?;
                    return Ok(report(workbook, sheet, "PageSetup", ReportItem::PageSetup));
                }
                let name = if c.member.name == "PrintPreview" { "PrintPreview" } else { "PrintOut" };
                m.invoke_named(&object("Worksheet", ObjectKey::Worksheet { workbook, sheet }), name, Method, &c.args)
            });
        }

        // What a chart object shares with the shape it also is.
        on("ChartObject", "ZOrder", Get, |m, t, c| {
            no_args(c)?;
            m.invoke_named(&Self::chart_shape(t)?, "ZOrderPosition", Get, &[])
        });
        on("ChartObject", "ShapeRange", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |_| ())?;
            let (part, (workbook, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
            Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(vec![ReportItem::ChartShape(part)])))
        });
        on("ChartObject", "Index", Get, |m, t, c| {
            no_args(c)?;
            let part = Self::chart_token(t)?;
            m.read_host(t, |session, sheet, _| {
                let place = session.host().model().definitions().charts(sheet).iter().position(|chart| chart.part == part);
                place.map(|place| AutoValue::I4(place as i32 + 1)).ok_or_else(|| AutoError::excel(424, "Object required"))
            })
        });
        for class in ["ChartObject", "ChartArea"] {
            on(class, "RoundedCorners", Get, |m, t, c| {
                no_args(c)?;
                m.real_chart(t, |chart| AutoValue::Bool(chart.looks.rounded))
            });
            on(class, "RoundedCorners", Put, |m, t, c| {
                let on = geometry::boolean(one(c)?)?;
                m.change_chart(t, c, |chart| {
                    chart.looks.rounded = on;
                    Ok(())
                })
            });
        }

        // The members of every chart object of a sheet at once.
        on("ChartObjects", "Delete", Method, |m, t, c| {
            no_args(c)?;
            // From the last: a chart is found by its number.
            for chart in m.every_chart(t)?.into_iter().rev() {
                m.invoke_named(&chart, "Delete", Method, &[])?;
            }
            Ok(AutoValue::Bool(true))
        });
        for member in ["Left", "Top", "Width", "Height", "Visible", "Placement", "PrintObject", "Locked"] {
            on("ChartObjects", member, Put, |m, t, c| {
                for chart in m.every_chart(t)? {
                    m.invoke_named(&chart, &c.member.name, Put, &c.args)?;
                }
                Ok(AutoValue::Empty)
            });
        }

        // The frame of a chart object is that of its chart area.
        for member in ["Border", "Interior"] {
            on("ChartObject", member, Get, |m, t, c| {
                no_args(c)?;
                let AutoValue::Object(chart) = m.invoke_named(t, "Chart", Get, &[])? else { return Err(AutoError::excel(424, "Object required")) };
                let AutoValue::Object(area) = m.invoke_named(&chart, "ChartArea", Get, &[])? else { return Err(AutoError::excel(424, "Object required")) };
                m.invoke_named(&area, &c.member.name, Get, &[])
            });
        }

        // Labels.
        for class in ["DataLabels", "DataLabel"] {
            on(class, "ShowLegendKey", Get, |m, t, c| m.flag_get(t, c, |labels| labels.legend_key));
            on(class, "ShowLegendKey", Put, |m, t, c| m.flag_put(t, c, |labels, on| labels.legend_key = on));
            on(class, "ShowBubbleSize", Get, |m, t, c| m.flag_get(t, c, |labels| labels.bubble_size));
            on(class, "ShowBubbleSize", Put, |m, t, c| {
                let place = m.series_at(t)?.0;
                let bubbles = m.real_chart(t, |chart| Self::series_location(chart, place).is_ok_and(|(plot, _)| chart.plots[plot].kind == "bubbleChart"))?;
                if !bubbles && geometry::boolean(one(c)?)? {
                    return Err(AutoError::excel(5, "Invalid procedure call or argument"));
                }
                m.flag_put(t, c, |labels, on| labels.bubble_size = on)
            });
            on(class, "ShowRange", Get, |m, t, c| m.flag_get(t, c, |labels| labels.cells));
            on(class, "ShowRange", Put, |m, t, c| m.flag_put(t, c, |labels, on| labels.cells = on));
            // Where the lines of a text of several lines stand.
            on(class, "HorizontalAlignment", Get, |m, t, c| {
                no_args(c)?;
                Ok(AutoValue::I4(match m.labels_read(t, |labels| labels.align.clone())?.as_deref() {
                    Some("l") => -4131,
                    Some("r") => -4152,
                    Some("just") => -4130,
                    Some("dist") => -4117,
                    _ => -4108,
                }))
            });
            on(class, "HorizontalAlignment", Put, |m, t, c| {
                let align = match geometry::integer(one(c)?)? {
                    -4131 | 1 => "l",
                    -4152 => "r",
                    -4108 => "ctr",
                    -4130 => "just",
                    -4117 => "dist",
                    _ => return Err(super::chart_elements::method_failed(c)),
                };
                m.labels_edit(t, c, |labels| {
                    labels.align = Some(align.to_owned()).filter(|align| align != "ctr" || labels.align.is_some());
                    labels.points.iter_mut().for_each(|(_, own)| own.align = None);
                })
            });
            // Excel takes one of these, and still says that the text is in the middle (16.0.20729).
            on(class, "VerticalAlignment", Get, |m, t, c| {
                no_args(c)?;
                m.labels_there(t)?;
                Ok(AutoValue::I4(-4108))
            });
            on(class, "VerticalAlignment", Put, |m, t, c| {
                m.labels_there(t)?;
                geometry::integer(one(c)?).map(|_| AutoValue::Empty)
            });
            for kind in [Get, Put] {
                on(class, "NumberFormatLocal", kind, |m, t, c| m.invoke_named(t, "NumberFormat", c.member.invoke, &c.args));
            }
        }
        on("DataLabel", "Caption", Get, |m, t, c| m.invoke_named(t, "Text", Get, &c.args));
        on("DataLabel", "Caption", Put, |m, t, c| m.invoke_named(t, "Text", Put, &c.args));

        // Series.
        on("Series", "PlotColorIndex", Get, |m, t, c| {
            no_args(c)?;
            let place = m.series_at(t)?.0;
            m.real_chart(t, |chart| chart.plots.iter().flat_map(|plot| &plot.series).nth(place).map(|series| series.index))?
                .map(|index| AutoValue::I4(index as i32 + 1)).ok_or_else(|| AutoError::excel(424, "Object required"))
        });
    }

    /// The shape that a chart object also is.
    fn chart_shape(target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        Ok(object("Shape", ObjectKey::Report { workbook, sheet, item: ReportItem::ChartShape(part) }))
    }

    /// The members of a collection, each with its number.
    fn each_of(&self, collection: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        let AutoValue::I4(count) = self.invoke_named(collection, "Count", Get, &[])? else { return Err(geometry::type_mismatch()) };
        (1..=count).map(|at| match self.invoke_named(collection, "Item", Method, &[AutoValue::I4(at)])? {
            AutoValue::Object(item) => Ok(item),
            _ => Err(geometry::type_mismatch()),
        }).collect()
    }

    fn every_series(&self, target: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        match self.invoke_named(target, "SeriesCollection", Method, &[])? {
            AutoValue::Object(all) => self.each_of(&all),
            _ => Err(geometry::type_mismatch()),
        }
    }

    pub(super) fn every_chart(&self, target: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        self.each_of(target)
    }

    /// Fails where the series or the point has no labels any more.
    fn labels_there(&self, target: &ObjectRef) -> Result<(), AutoError> {
        self.invoke_named(target, "ShowValue", Get, &[]).map(|_| ())
    }
}
