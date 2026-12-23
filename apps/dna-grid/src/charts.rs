//! Insert > Charts: a new chart over the selected cells.

use calc_skin::{ChartChoice, ModelChange};
use dna_kit::commands::Args;
use dna_kit::{Session, ViewCommand};
use serde_json::json;

use super::{model_batch, paging, selected_areas};

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::new(view, "grid.insert-chart", "Insert Chart", &[], move |invocation| {
            let chart = serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose one of the charts.")?;
            insert(session, chart)
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string", "minLength": 1 }))),
        // Excel's default chart, clustered columns.
        ViewCommand::new(view, "grid.insert-default-chart", "Create Chart of the Current Range", &["Alt+F1"], move |_| {
            insert(session, ChartChoice::Column)
        })
        .when("mode:ready && writable"),
    ]
}

fn insert(session: Session, chart: ChartChoice) -> Result<(), String> {
    let areas = selected_areas(session);
    let [selected] = areas[..] else { return Err("Select one range of cells for the chart.".into()) };
    let stamp = session.stamp().ok_or("Select the cells for the chart.")?;
    let shown = paging::in_view(session).ok_or("The worksheet is still loading.")?;
    session.submit(model_batch(stamp, "Insert Chart", ModelChange::InsertChart { selected, chart, shown }));
    Ok(())
}
