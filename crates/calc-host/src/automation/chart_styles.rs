//! `Chart.ChartStyle`, `ChartColor`, `ClearToMatchStyle` and `Series.ClearFormats` (dc-3zb90). What each style is, see
//! [`crate::chart_styles`].
use super::*;
use crate::chart_styles::{clear, clear_series, is_color, is_style, plain, restyle, style_of};
use calc_object_model::Descriptor;
use InvokeKind::{Get, Method, Put};

impl WorkbookAutomation {
    pub(super) fn register_chart_styles(handlers: &mut Handlers<Self>) {
        let descriptor = Descriptor::get();
        let mut on = |class: &str, member: &str, kind: InvokeKind, handler: calc_object_model::Handler<Self>| {
            if descriptor.id(class).is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, kind).is_some()) {
                handlers.on(class, member, kind, handler);
            }
        };
        on("Chart", "ChartStyle", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |chart| AutoValue::I4(i32::from(style_of(chart).0)))
        });
        on("Chart", "ChartColor", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |chart| AutoValue::I4(i32::from(style_of(chart).1)))
        });
        on("Chart", "ChartStyle", Put, |m, t, c| {
            let [style] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let style = geometry::integer(style)?;
            if !m.real_chart(t, |chart| is_style(chart, style))? {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            m.change_chart(t, c, |chart| {
                restyle(chart, u16::try_from(style).ok(), None);
                Ok(())
            })
        });
        on("Chart", "ChartColor", Put, |m, t, c| {
            let [colors] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let colors = geometry::integer(colors)?;
            if !is_color(colors) {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            m.change_chart(t, c, |chart| {
                restyle(chart, None, u8::try_from(colors).ok());
                Ok(())
            })
        });
        on("Chart", "ClearToMatchStyle", Method, |m, t, c| {
            no_args(c)?;
            m.change_chart(t, c, |chart| {
                clear(chart);
                Ok(())
            })
        });
        on("ChartArea", "ClearFormats", Method, |m, t, c| {
            no_args(c)?;
            // The area alone: the plot, the series and the title keep their looks (Excel 16.0.20729).
            m.change_chart(t, c, |chart| {
                let plain = plain(chart);
                (chart.area_fill, chart.area_paint, chart.area_border) = (plain.area_fill, plain.area_paint, plain.area_border);
                Ok(())
            })
        });
        on("ChartArea", "ClearContents", Method, |m, t, c| {
            no_args(c)?;
            let AutoValue::Object(chart) = m.invoke_named(t, "Parent", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let AutoValue::Object(all) = m.invoke_named(&chart, "SeriesCollection", Method, &[])? else { return Err(geometry::type_mismatch()) };
            for _ in 0..geometry::integer(&m.invoke_named(&all, "Count", Get, &[])?)? {
                let AutoValue::Object(first) = m.invoke_named(&all, "Item", Method, &[AutoValue::I4(1)])? else { return Err(geometry::type_mismatch()) };
                m.invoke_named(&first, "Delete", Method, &[])?;
            }
            Ok(AutoValue::Empty)
        });
        on("ChartArea", "Clear", Method, |m, t, c| {
            no_args(c)?;
            m.invoke_named(t, "ClearContents", Method, &[])?;
            m.change_chart(t, c, |chart| {
                clear(chart);
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });
        on("PlotArea", "ClearFormats", Method, |m, t, c| {
            no_args(c)?;
            m.change_chart(t, c, |chart| {
                (chart.plot_fill, chart.plot_paint, chart.plot_border) = Default::default();
                Ok(())
            })
        });
        on("Series", "ClearFormats", Method, |m, t, c| {
            no_args(c)?;
            let place = m.series_at(t)?.0;
            m.change_chart(t, c, |chart| {
                clear_series(chart, place);
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });
    }

    /// The look of the style that `Shapes.AddChart2` was asked for, or of the type's own.
    pub(super) fn style_new_chart(&self, chart: &ObjectRef, call: &Call<'_>, style: i64) -> Reply {
        if style != -1 && !self.real_chart(chart, |chart| is_style(chart, style))? {
            return Err(AutoError::excel(-2147024809, "The specified value is out of range."));
        }
        self.change_chart(chart, call, |chart| {
            let style = if style == -1 { crate::chart_styles::first_style(chart) } else { u16::try_from(style).ok() };
            // The lines between the points of a new scatter chart are half as wide as those of the older ones.
            for series in chart.plots.iter_mut().filter(|plot| plot.kind == "scatterChart" && style.is_some_and(|style| style > 48)).flat_map(|plot| &mut plot.series) {
                if (series.line.width, series.paint.width) == (Some(38_100), Some(38_100)) {
                    (series.line.width, series.paint.width) = (Some(19_050), Some(19_050));
                }
            }
            if style.is_some() {
                restyle(chart, style, None);
            }
            let pie = chart.plots.iter().all(|plot| matches!(plot.kind.as_str(), "pieChart" | "doughnutChart"));
            if pie && chart.looks.style <= 48 && chart.title.is_none() {
                chart.auto_title_deleted = true;
            }
            // One series gives the chart its name.
            if chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>() == 1 && chart.title.is_some() {
                let modern = chart.looks.style > 48;
                (chart.title, chart.auto_title_deleted, chart.looks.titled) = (None, pie && !modern, modern);
            }
            Ok(())
        })
    }
}
