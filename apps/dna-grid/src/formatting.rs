//! Formatting commands that take a value or step one: what a menu, a toolbar box or a ribbon group runs.
//! No view has its own. The value travels as the command's argument.

use calc_skin::grid::Sheet;
use calc_skin::{HorizontalAlignment, Operation, TextOrientation, VerticalAlignment};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::{Live, Session, ViewCommand, edits};
use serde_json::{Value, json};

use super::{number_format_of, selected_areas};

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let ready = |command: ViewCommand| command.when("mode:ready && writable");
    let edit = |id, label| edits::command(view, session, id, label, &[]);
    let typed = |id, label, takes: Value| edit(id, label).args(Args::Schema(takes));
    // One of Excel's galleries, whose choice travels by its name.
    let gallery = |id, label| typed(id, label, json!({ "type": "string", "enum": edits::choices(id).expect("a gallery") }));
    let align = |id, label, to: HorizontalAlignment| edit(id, label).state(StateBinding::Horizontal(to));
    let vertical = |id, label, to: VerticalAlignment| edit(id, label).state(StateBinding::Vertical(to));
    let turn = |id, label, to: TextOrientation| edit(id, label).state(StateBinding::Orientation(to));
    let code = |id, label| edit(id, label).state(StateBinding::NumberFormat(number_format_of(id).number_format.map(Into::into)));
    vec![
        typed("grid.font-name", "Font", json!({ "type": "string" })).state(StateBinding::FontName),
        typed("grid.font-size", "Font Size", json!({ "type": ["string", "number"] }))
            .state(StateBinding::FontSize),
        edit("grid.increase-font-size", "Increase Font Size"),
        edit("grid.decrease-font-size", "Decrease Font Size"),
        edit("grid.double-underline", "Double Underline"),
        typed("grid.font-color", "Font Color", json!({ "type": "string" })),
        typed("grid.fill-color", "Fill Color", json!({ "type": "string" })),
        align("grid.align-left", "Align Left", HorizontalAlignment::Left),
        align("grid.align-center", "Center", HorizontalAlignment::Center),
        align("grid.align-right", "Align Right", HorizontalAlignment::Right),
        align("grid.center-across-selection", "Center Across Selection", HorizontalAlignment::CenterAcrossSelection),
        vertical("grid.align-top", "Top Align", VerticalAlignment::Top),
        vertical("grid.align-middle", "Middle Align", VerticalAlignment::Center),
        vertical("grid.align-bottom", "Bottom Align", VerticalAlignment::Bottom),
        turn("grid.angle-counterclockwise", "Angle Counterclockwise", TextOrientation::Degrees(45)),
        turn("grid.angle-clockwise", "Angle Clockwise", TextOrientation::Degrees(-45)),
        turn("grid.vertical-text", "Vertical Text", TextOrientation::Stacked),
        turn("grid.rotate-text-up", "Rotate Text Up", TextOrientation::Degrees(90)),
        turn("grid.rotate-text-down", "Rotate Text Down", TextOrientation::Degrees(-90)),
        edit("grid.lock-cell", "Lock Cell").state(StateBinding::Locked),
        typed("grid.number-format", "Number Format", json!({ "type": "string" })).state(StateBinding::NumberFormat(None)),
        gallery("grid.data-bar", "Data Bars"),
        gallery("grid.color-scale", "Color Scales"),
        gallery("grid.icon-set", "Icon Sets"),
        edit("grid.increase-indent", "Increase Indent"),
        edit("grid.decrease-indent", "Decrease Indent"),
        edit("grid.increase-decimal", "Increase Decimal"),
        edit("grid.decrease-decimal", "Decrease Decimal"),
        code("grid.currency-style", "Currency Style"),
        code("grid.comma-style", "Comma Style"),
        typed("grid.zoom", "Zoom", json!({ "type": ["string", "number"] })).state(StateBinding::Zoom),
        ready(ViewCommand::new(view, "grid.zoom-to-selection", "Zoom to Selection", &[], move |_| {
            let (Some(at), Some(stamp)) = (session.active(), session.stamp()) else {
                return Err("No worksheet is selected.".into());
            };
            let Live::Ready(geometry) = session.worksheet_geometry() else {
                return Err("The worksheet is still being read.".into());
            };
            let area = *selected_areas(session).first().ok_or("Select the cells to fit in the window.")?;
            let fit = super::paging::room_for(session, area).ok_or("The worksheet is still being read.")?;
            let percent = (f64::from(geometry.body.zoom) * fit).floor().clamp(10.0, 400.0) as u16;
            session.operate(
                Operation::SetWorksheetZoom { workbook: stamp.workbook, sheet: Sheet(at.0, at.1), percent },
                None,
            );
            super::paging::show_at_zoom(session, area, percent);
            Ok(())
        })),
    ]
}
