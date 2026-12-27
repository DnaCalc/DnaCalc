//! `Chart.ApplyLayout` (dc-3zb90): which parts a chart has after each of the ribbon's Quick Layouts, as Excel 16.0.20729
//! answered on 26 December 2026. A layout puts parts there or takes them away; what stays keeps its look.
use super::*;
use calc_object_model::Descriptor;
use InvokeKind::{Get, Method, Put};

const OWNER: &str = "dc-3zb90";

/// A line for each layout: the family of charts, the number, then the parts. `x` and `y` are the axes of the categories
/// and of the values, with `title`, `major` and `minor` gridlines, marks on the `out`side, and `plain` without a line.
/// `labels` have their place (XlDataLabelPosition) and what they show: value, category, percentage.
const LAYOUTS: &str = include_str!("chart_layouts.txt");

/// The parts of a layout of a family of charts.
pub(crate) fn parts_of(family: &str, number: i64) -> Option<Vec<&'static str>> {
    LAYOUTS.lines().find_map(|line| {
        let (name, rest) = line.split_once(' ')?;
        let (at, parts) = rest.split_once(' ').unwrap_or((rest, ""));
        (name == family && at.parse() == Ok(number)).then(|| parts.split_whitespace().collect())
    })
}

/// The family of an XlChartType.
fn family(kind: i64) -> Option<&'static str> {
    Some(match kind {
        51..=56 | -4100 | 92..=112 => "column",
        57..=62 => "bar",
        4 | 63..=67 | -4101 => "line",
        1 | 76..=79 | -4098 => "area",
        5 | 68..=71 | -4102 => "pie",
        -4120 | 80 => "doughnut",
        -4169 | 72..=75 => "scatter",
        -4151 | 81 | 82 => "radar",
        _ => return None,
    })
}

impl WorkbookAutomation {
    pub(super) fn register_chart_layouts(handlers: &mut Handlers<Self>) {
        let descriptor = Descriptor::get();
        if descriptor.id("Chart").is_some_and(|id| descriptor.member(descriptor.default_interface(id), "ApplyLayout", Method).is_some()) {
            handlers.on("Chart", "ApplyLayout", Method, Self::apply_layout);
        }
    }

    fn apply_layout(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let number = geometry::integer(call.arg(0))?;
        let own = geometry::integer(&self.invoke_named(target, "ChartType", Get, &[])?)?;
        let kind = if call.arg(1).is_missing() { own } else { geometry::integer(call.arg(1))? };
        let family = family(kind).ok_or_else(|| AutoError::not_modelled("Chart.ApplyLayout for this type of chart", OWNER))?;
        let parts = parts_of(family, number.into()).ok_or_else(|| AutoError::excel(5, "Invalid procedure call or argument"))?;
        let has = |part: &str| parts.contains(&part);
        let of = |name: &str| parts.iter().find_map(|part| part.strip_prefix(name)?.strip_prefix(':'));
        let on = AutoValue::Bool;
        let part = |of: &ObjectRef, member: &str, kind, args: &[AutoValue]| match self.invoke_named(of, member, kind, args)? {
            AutoValue::Object(part) => Ok(part),
            _ => Err(geometry::type_mismatch()),
        };
        // Only what changes is set: a title that is there keeps its text and place.
        let switch = |object: &ObjectRef, member: &str, args: &[AutoValue], wanted: bool| {
            let now = geometry::boolean(&self.invoke_named(object, member, Get, args)?)?;
            if now != wanted {
                self.invoke_named(object, member, Put, &args.iter().cloned().chain([on(wanted)]).collect::<Vec<_>>())?;
            }
            Ok::<_, AutoError>(())
        };
        switch(target, "HasTitle", &[], has("title"))?;
        switch(target, "HasLegend", &[], of("legend").is_some())?;
        if let Some(place) = of("legend") {
            let place = match place { "r" => -4152, "t" => -4160, _ => -4107 };
            self.invoke_named(&part(target, "Legend", Get, &[])?, "Position", Put, &[AutoValue::I4(place)])?;
        }
        if !matches!(family, "pie" | "doughnut") {
            if family != "scatter" && family != "radar" || has("table") {
                switch(target, "HasDataTable", &[], has("table"))?;
            }
            for (index, axis) in [(1, "x"), (2, "y")] {
                if family == "radar" && index == 1 {
                    continue;
                }
                switch(target, "HasAxis", &[AutoValue::I4(index)], has(axis))?;
                if !has(axis) {
                    continue;
                }
                let own = part(target, "Axes", Method, &[AutoValue::I4(index)])?;
                let has = |end: &str| has(&format!("{axis}{end}"));
                if family != "radar" {
                    switch(&own, "HasTitle", &[], has("title"))?;
                }
                switch(&own, "HasMajorGridlines", &[], has("major"))?;
                switch(&own, "HasMinorGridlines", &[], has("minor"))?;
                if index == 1 && family == "area" {
                    self.invoke_named(&own, "MajorTickMark", Put, &[AutoValue::I4(-4142)])?;
                }
                if has("out") {
                    self.invoke_named(&own, "MajorTickMark", Put, &[AutoValue::I4(3)])?;
                }
                if has("plain") {
                    let line = part(&part(&own, "Format", Get, &[])?, "Line", Get, &[])?;
                    self.invoke_named(&line, "Visible", Put, &[AutoValue::I4(0)])?;
                }
            }
        }
        let group = part(target, "ChartGroups", Method, &[AutoValue::I4(1)])?;
        let integer = |text: &str| text.parse::<i32>().map(AutoValue::I4).map_err(|_| geometry::type_mismatch());
        // The bars that stand beside each other; stacked ones stay stacked.
        if matches!(own, 51 | 57) {
            for (name, member) in [("gap", "GapWidth"), ("over", "Overlap")] {
                if let Some(value) = of(name) {
                    self.invoke_named(&group, member, Put, &[integer(value)?])?;
                }
            }
        } else if matches!(own, 52..=56 | 58..=62) && let Some(value) = of("gap") {
            self.invoke_named(&group, "GapWidth", Put, &[integer(value)?])?;
        }
        if let Some(hole) = of("hole") {
            self.invoke_named(&group, "DoughnutHoleSize", Put, &[integer(hole)?])?;
        }
        if matches!(own, 4 | 63..=67) {
            switch(&group, "HasDropLines", &[], has("drop"))?;
            switch(&group, "HasHiLoLines", &[], has("hilo"))?;
        } else if matches!(own, 1 | 76 | 77) {
            switch(&group, "HasDropLines", &[], has("drop"))?;
        }
        // Labels that a layout brings have lines to their points.
        let series = part(target, "SeriesCollection", Method, &[])?;
        let count = geometry::integer(&self.invoke_named(&series, "Count", Get, &[])?)? as i32;
        let labels = of("labels").map(|text| text.split(':').collect::<Vec<_>>());
        for index in 1..=count {
            let one = part(target, "SeriesCollection", Method, &[AutoValue::I4(index)])?;
            let wanted = labels.as_ref().filter(|labels| labels.get(2) != Some(&"last") || index == count);
            switch(&one, "HasDataLabels", &[], wanted.is_some())?;
            let Some([place, shown, ..]) = wanted.map(Vec::as_slice) else { continue };
            let own = part(&one, "DataLabels", Method, &[])?;
            self.invoke_named(&one, "HasLeaderLines", Put, &[AutoValue::Bool(true)])?;
            // First what they show, then what they don't: labels that show nothing are none.
            let all = [('v', "ShowValue"), ('c', "ShowCategoryName"), ('p', "ShowPercentage")];
            for wanted in [true, false] {
                for (_, member) in all.iter().filter(|(letter, _)| shown.contains(*letter) == wanted) {
                    switch(&own, member, &[], wanted)?;
                }
            }
            // The only place that an area, a radar or a doughnut has is not written.
            if !matches!(family, "area" | "radar" | "doughnut") {
                self.invoke_named(&own, "Position", Put, &[integer(place)?])?;
            }
        }
        Ok(AutoValue::Empty)
    }
}
