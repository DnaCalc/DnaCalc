//! The report objects a macro builds (dc-piw0): tables (`ListObjects`), charts (`ChartObjects`,
//! `Chart`) and drawings (`Shapes`, `Shape`, `TextFrame2`, `FillFormat`, `LineFormat`,
//! `ConnectorFormat`), as members of the one object model. Reads use the snapshot of the session;
//! writes go through the session's commands in the command and event contexts only (the one
//! `with_write` ingress), so a worksheet invocation gets Excel's 1004. Each member is one handler
//! registered from the descriptor; a member whose interface the descriptor does not hold is not
//! registered and answers the uniform refusal: see [`WorkbookAutomation::report_members_pending`].
//!
//! Defaults and errors are Excel's recorded ones (`~/codex-runs/eng1/excel-answers.md`); the tests
//! `dc_piw0__excel_answers_*` pin them and name the question of each.

use super::*;
use crate::{SessionCommand, TableChange, WorkbookCommand};
use calc_object_model::{Descriptor, Handler, ReportItem};

const TABLES: &str = "dc-piw0";

const XL_SRC_RANGE: i64 = 1;
const XL_YES: i64 = 1;
const XL_NO: i64 = 2;
const XL_GUESS: i64 = 0;

pub(super) fn report(
    workbook: u64,
    sheet: SheetId,
    interface: &str,
    item: ReportItem,
) -> AutoValue {
    AutoValue::Object(object(
        interface,
        ObjectKey::Report {
            workbook,
            sheet,
            item,
        },
    ))
}

pub(super) fn text_arg(value: &AutoValue) -> Result<String, AutoError> {
    value.as_text().ok_or_else(geometry::type_mismatch)
}

impl WorkbookAutomation {
    pub(super) fn register_report(handlers: &mut Handlers<Self>) -> Vec<String> {
        let mut pending = Vec::new();
        let mut on = |interface: &str, member: &str, kind: InvokeKind, handler: Handler<Self>| {
            let descriptor = Descriptor::get();
            let present = descriptor.id(interface).is_some_and(|id| {
                let id = descriptor.default_interface(id);
                descriptor.member(id, member, kind).is_some()
            });
            if present {
                handlers.on(interface, member, kind, handler);
            } else {
                pending.push(format!("{interface}.{member} ({kind:?})"));
            }
        };
        use InvokeKind::{Get, Method, Put};
        // The worksheet's collections.
        on("Worksheet", "ListObjects", Get, Self::sheet_list_objects);
        on(
            "Worksheet",
            "ChartObjects",
            Method,
            Self::sheet_chart_objects,
        );
        on("Worksheet", "Shapes", Get, Self::sheet_shapes);
        // Tables.
        on("Range", "ListObject", Get, Self::range_list_object);
        on("ListObjects", "Count", Get, Self::tables_count);
        on("ListObjects", "Item", Get, Self::tables_item);
        on("ListObjects", "_Default", Get, Self::tables_item);
        on("ListObjects", "Add", Method, Self::tables_add);
        on("ListObject", "Name", Get, Self::table_name);
        on("ListObject", "Name", Put, Self::table_put_name);
        on("ListObject", "Delete", Method, Self::table_delete);
        on("ListObject", "Unlist", Method, Self::table_unlist);
        on("ListObject", "DisplayName", Get, Self::table_display_name);
        on(
            "ListObject",
            "DisplayName",
            Put,
            Self::table_put_display_name,
        );
        on("ListObject", "Range", Get, Self::table_range);
        on("ListObject", "DataBodyRange", Get, Self::table_body);
        on("ListObject", "HeaderRowRange", Get, Self::table_header);
        on("ListObject", "ShowTotals", Get, Self::table_show_totals);
        on("ListObject", "ShowAutoFilter", Get, Self::table_show_auto_filter);
        on("ListObject", "ShowTotals", Put, Self::table_put_show_totals);
        on("ListObject", "TableStyle", Get, Self::table_style);
        on("ListObject", "TableStyle", Put, Self::table_put_style);
        on("ListObject", "ListColumns", Get, Self::table_columns);
        on("ListObject", "ListRows", Get, Self::table_rows);
        on("ListColumns", "Add", Method, Self::columns_add);
        on("ListColumns", "Count", Get, Self::columns_count);
        on("ListColumns", "Item", Get, Self::columns_item);
        on("ListColumns", "_Default", Get, Self::columns_item);
        on("ListColumn", "DataBodyRange", Get, Self::column_body);
        on("ListColumn", "Delete", Method, Self::column_delete);
        on("ListColumn", "Name", Get, Self::column_name);
        on("ListColumn", "Name", Put, Self::column_put_name);
        on("ListRows", "Count", Get, Self::rows_count);
        on("ListRows", "Add", Method, Self::rows_add);
        on("ListRows", "Item", Get, Self::rows_item);
        on("ListRows", "_Default", Get, Self::rows_item);
        on("ListRow", "Range", Get, Self::row_range);
        on("ListRow", "Delete", Method, Self::row_delete);
        // Charts.
        on("ChartObjects", "Count", Get, Self::chart_objects_count);
        on("ChartObjects", "Item", Method, Self::chart_objects_item);
        on("ChartObjects", "_Default", Method, Self::chart_objects_item);
        on("ChartObjects", "Add", Method, Self::chart_objects_add);
        on("ChartObject", "Name", Get, Self::chart_object_name);
        on("ChartObject", "Name", Put, Self::chart_object_put_name);
        on("ChartObject", "Visible", Get, Self::chart_object_visible);
        on("ChartObject", "Visible", Put, Self::chart_object_put_visible);
        on("ChartObject", "Select", Method, Self::chart_object_select);
        on("ChartObject", "Activate", Method, Self::chart_object_activate);
        on("ChartObject", "Chart", Get, Self::chart_object_chart);
        for (member, index) in [("Left", 0), ("Top", 1), ("Width", 2), ("Height", 3)] {
            let (get, put): (Handler<Self>, Handler<Self>) = match index {
                0 => (Self::chart_object_left, Self::chart_object_put_left),
                1 => (Self::chart_object_top, Self::chart_object_put_top),
                2 => (Self::chart_object_width, Self::chart_object_put_width),
                _ => (Self::chart_object_height, Self::chart_object_put_height),
            };
            on("ChartObject", member, Get, get);
            on("ChartObject", member, Put, put);
        }
        on("Chart", "PlotBy", Get, Self::chart_plot_by);
        on("Chart", "PlotBy", Put, Self::chart_put_plot_by);
        on("Chart", "PlotVisibleOnly", Get, Self::chart_plot_visible_only);
        on("Chart", "PlotVisibleOnly", Put, Self::chart_put_plot_visible_only);
        on("Chart", "ChartType", Get, Self::chart_type);
        on("Chart", "ChartType", Put, Self::chart_put_type);
        on("Chart", "HasTitle", Get, Self::chart_has_title);
        on("Chart", "HasTitle", Put, Self::chart_put_has_title);
        on("Chart", "ChartTitle", Get, Self::chart_title);
        on("Chart", "HasLegend", Get, Self::chart_has_legend);
        on("Chart", "HasLegend", Put, Self::chart_put_has_legend);
        on("Chart", "SetSourceData", Method, Self::chart_set_source);
        on(
            "Chart",
            "SeriesCollection",
            Method,
            Self::chart_series_collection,
        );
        on(
            "Chart",
            "FullSeriesCollection",
            Method,
            Self::chart_full_series_collection,
        );
        on("Chart", "Select", Method, Self::chart_select);
        on("Chart", "Activate", Method, Self::chart_activate);
        on("SeriesCollection", "Count", Get, Self::series_count);
        on("SeriesCollection", "Item", Method, Self::series_item);
        on("SeriesCollection", "_Default", Method, Self::series_item);
        on("FullSeriesCollection", "Count", Get, Self::full_series_count);
        on("FullSeriesCollection", "Item", Method, Self::full_series_item);
        on("FullSeriesCollection", "_Default", Method, Self::full_series_item);
        on("Series", "Name", Get, Self::series_name_get);
        on("Series", "IsFiltered", Get, Self::series_is_filtered);
        on("Series", "IsFiltered", Put, Self::series_put_is_filtered);
        on("Series", "Interior", Get, Self::series_interior);
        on("Series", "Format", Get, Self::paint_format);
        on("Chart", "ChartArea", Get, Self::chart_area);
        on("Chart", "PlotArea", Get, Self::chart_plot_area);
        for area in ["ChartArea", "PlotArea"] {
            on(area, "Interior", Get, Self::area_interior);
            on(area, "Format", Get, Self::paint_format);
            on(area, "Border", Get, Self::area_border);
        }
        on("Series", "Border", Get, Self::series_border);
        on("ChartFormat", "Fill", Get, Self::paint_next);
        on("ChartFormat", "Line", Get, Self::paint_line);
        on("Interior", "Color", Get, Self::interior_color);
        on("Interior", "Color", Put, Self::interior_put_color);
        on("Series", "HasLeaderLines", Get, Self::series_leader_lines);
        on("Series", "HasLeaderLines", Put, Self::series_leader_lines);
        on("Series", "HasDataLabels", Get, Self::series_has_labels);
        on("Series", "HasDataLabels", Put, Self::series_put_has_labels);
        on(
            "Series",
            "ApplyDataLabels",
            Method,
            Self::series_apply_labels,
        );
        on("Series", "DataLabels", Method, Self::series_data_labels);
        on("DataLabels", "ShowValue", Get, Self::labels_show_value);
        on("DataLabels", "ShowValue", Put, Self::labels_put_show_value);
        on(
            "DataLabels",
            "ShowCategoryName",
            Get,
            Self::labels_show_category,
        );
        on(
            "DataLabels",
            "ShowCategoryName",
            Put,
            Self::labels_put_show_category,
        );
        on(
            "DataLabels",
            "ShowSeriesName",
            Get,
            Self::labels_show_series,
        );
        on(
            "DataLabels",
            "ShowSeriesName",
            Put,
            Self::labels_put_show_series,
        );
        on(
            "DataLabels",
            "ShowPercentage",
            Get,
            Self::labels_show_percent,
        );
        on(
            "DataLabels",
            "ShowPercentage",
            Put,
            Self::labels_put_show_percent,
        );
        on("DataLabels", "Position", Get, Self::labels_position);
        on("DataLabels", "Position", Put, Self::labels_put_position);
        on("DataLabels", "Separator", Get, Self::labels_separator);
        on("DataLabels", "Separator", Put, Self::labels_put_separator);
        on(
            "DataLabels",
            "NumberFormat",
            Get,
            Self::labels_number_format,
        );
        on(
            "DataLabels",
            "NumberFormat",
            Put,
            Self::labels_put_number_format,
        );
        on(
            "DataLabels",
            "NumberFormatLinked",
            Get,
            Self::labels_number_format_linked,
        );
        on(
            "DataLabels",
            "NumberFormatLinked",
            Put,
            Self::labels_put_number_format_linked,
        );
        on("DataLabels", "Count", Get, Self::labels_count);
        on("DataLabels", "Item", Method, Self::labels_item);
        on("DataLabels", "Delete", Method, Self::labels_delete);
        for label in ["DataLabel"] {
            on(label, "Text", Get, Self::label_text);
            on(label, "Text", Put, Self::label_put_text);
            on(label, "AutoText", Get, Self::label_auto_text);
            on(label, "AutoText", Put, Self::label_auto_text);
            on(label, "Characters", Get, |m, t, c| m.element_characters(t, c));
            on(label, "ShowValue", Get, Self::labels_show_value);
            on(label, "ShowValue", Put, Self::labels_put_show_value);
            on(label, "ShowCategoryName", Get, Self::labels_show_category);
            on(
                label,
                "ShowCategoryName",
                Put,
                Self::labels_put_show_category,
            );
            on(label, "ShowSeriesName", Get, Self::labels_show_series);
            on(label, "ShowSeriesName", Put, Self::labels_put_show_series);
            on(label, "ShowPercentage", Get, Self::labels_show_percent);
            on(label, "ShowPercentage", Put, Self::labels_put_show_percent);
            on(label, "Position", Get, Self::labels_position);
            on(label, "Position", Put, Self::labels_put_position);
            on(label, "NumberFormat", Get, Self::labels_number_format);
            on(label, "NumberFormat", Put, Self::labels_put_number_format);
            on(label, "NumberFormatLinked", Get, Self::labels_number_format_linked);
            on(label, "NumberFormatLinked", Put, Self::labels_put_number_format_linked);
            on(label, "Separator", Get, Self::labels_separator);
            on(label, "Separator", Put, Self::labels_put_separator);
            on(label, "Delete", Method, Self::labels_delete);
        }
        on("Series", "Formula", Get, Self::series_formula);
        on("Series", "PlotOrder", Get, Self::series_plot_order);
        on("Series", "PlotOrder", Put, Self::series_put_plot_order);
        on("Series", "Values", Get, Self::series_values_get);
        on("Series", "Values", Put, Self::series_values_put);
        on("Series", "XValues", Get, Self::series_xvalues_get);
        on("Series", "XValues", Put, Self::series_xvalues_put);
        on("Chart", "Axes", Method, Self::chart_axes);
        on("Chart", "HasAxis", Get, Self::chart_has_axis);
        on("Chart", "HasAxis", Put, Self::chart_put_has_axis);
        on("Chart", "Export", Method, Self::chart_export);
        for (member, kind) in [("MinimumScale", 0), ("MaximumScale", 1), ("MajorUnit", 2)] {
            let (get, put, auto_get, auto_put): (
                Handler<Self>,
                Handler<Self>,
                Handler<Self>,
                Handler<Self>,
            ) = match kind {
                0 => (
                    Self::axis_min,
                    Self::axis_put_min,
                    Self::axis_min_auto,
                    Self::axis_put_min_auto,
                ),
                1 => (
                    Self::axis_max,
                    Self::axis_put_max,
                    Self::axis_max_auto,
                    Self::axis_put_max_auto,
                ),
                _ => (
                    Self::axis_unit,
                    Self::axis_put_unit,
                    Self::axis_unit_auto,
                    Self::axis_put_unit_auto,
                ),
            };
            on("Axis", member, Get, get);
            on("Axis", member, Put, put);
            on("Axis", &format!("{member}IsAuto"), Get, auto_get);
            on("Axis", &format!("{member}IsAuto"), Put, auto_put);
        }
        on("Axis", "ReversePlotOrder", Get, Self::axis_reversed);
        on("Axis", "ReversePlotOrder", Put, Self::axis_put_reversed);
        on("Axis", "Type", Get, Self::axis_type);
        on("Axis", "HasTitle", Get, Self::axis_has_title);
        on("Axis", "HasTitle", Put, Self::axis_put_has_title);
        on("Axis", "AxisTitle", Get, Self::axis_title);
        on("AxisTitle", "Text", Get, Self::axis_title_text);
        on("AxisTitle", "Text", Put, Self::axis_title_put_text);
        on("AxisTitle", "Caption", Get, Self::axis_title_text);
        on("AxisTitle", "Caption", Put, Self::axis_title_put_text);
        on("Axis", "TickLabels", Get, Self::axis_tick_labels);
        on("TickLabels", "NumberFormat", Get, Self::tick_number_format);
        on(
            "TickLabels",
            "NumberFormat",
            Put,
            Self::tick_put_number_format,
        );
        on(
            "TickLabels",
            "NumberFormatLinked",
            Get,
            Self::tick_number_format_linked,
        );
        on(
            "TickLabels",
            "NumberFormatLinked",
            Put,
            Self::tick_put_number_format_linked,
        );
        on("ChartTitle", "Text", Get, Self::chart_title_text);
        on("ChartTitle", "Text", Put, Self::chart_title_put_text);
        // Drawings.
        on("Worksheet", "OLEObjects", Method, Self::sheet_ole_objects);
        on("OLEObjects", "Count", Get, Self::ole_objects_count);
        on("OLEObjects", "Item", Method, Self::ole_objects_item);
        on("OLEObject", "Name", Get, Self::ole_object_name);
        on("OLEObject", "Index", Get, Self::ole_object_index);
        on("OLEObject", "Visible", Get, Self::ole_object_visible);
        on("OLEObject", "TopLeftCell", Get, Self::ole_object_top_left_cell);
        on("OLEObject", "Left", Get, Self::ole_object_left);
        on("OLEObject", "Top", Get, Self::ole_object_top);
        on("OLEObject", "Width", Get, Self::ole_object_width);
        on("OLEObject", "Height", Get, Self::ole_object_height);
        on("Shapes", "Count", Get, Self::shapes_count);
        on("Chart", "Shapes", Get, |m, t, c| {
            no_args(c)?;
            let part = Self::chart_token(t)?;
            m.collection(t, "Shapes", ReportItem::ChartShapes(part))
        });
        on("Shapes", "Item", Method, Self::shapes_item);
        on("Shapes", "_Default", Method, Self::shapes_item);
        on("Shapes", "AddShape", Method, Self::shapes_add_shape);
        on("Shapes", "AddChart2", Method, Self::shapes_add_chart2);
        on("Shape", "Type", Get, Self::shape_type);
        on("Shape", "FormControlType", Get, Self::shape_form_control_type);
        on("Shape", "AutoShapeType", Get, Self::shape_auto_shape_type);
        on("Shape", "Connector", Get, Self::shape_connector);
        on("Shape", "HorizontalFlip", Get, Self::shape_horizontal_flip);
        on("Shape", "VerticalFlip", Get, Self::shape_vertical_flip);
        on("Shape", "ConnectionSiteCount", Get, Self::shape_site_count);
        on("Shape", "Chart", Get, Self::shape_chart);
        on("Shapes", "AddTextbox", Method, Self::shapes_add_textbox);
        on("Shapes", "AddLine", Method, Self::shapes_add_line);
        on("Shapes", "AddConnector", Method, Self::shapes_add_connector);
        on("Shape", "Name", Get, Self::shape_name);
        on("Shape", "Name", Put, Self::shape_put_name);
        on("Shape", "Visible", Get, Self::shape_visible);
        on("Shape", "Visible", Put, Self::shape_put_visible);
        on("Shape", "TopLeftCell", Get, Self::shape_top_left_cell);
        on("Shape", "ID", Get, Self::shape_id);
        on("Shape", "ZOrderPosition", Get, Self::shape_z_order_position);
        on("Shape", "Delete", Method, Self::shape_delete);
        on("Shape", "TextFrame2", Get, Self::shape_text_frame);
        on("Shape", "Fill", Get, Self::shape_fill);
        on("Shape", "Line", Get, Self::shape_line);
        on(
            "Shape",
            "ConnectorFormat",
            Get,
            Self::shape_connector_format,
        );
        for (member, index) in [("Left", 0), ("Top", 1), ("Width", 2), ("Height", 3)] {
            let (get, put): (Handler<Self>, Handler<Self>) = match index {
                0 => (Self::shape_left, Self::shape_put_left),
                1 => (Self::shape_top, Self::shape_put_top),
                2 => (Self::shape_width, Self::shape_put_width),
                _ => (Self::shape_height, Self::shape_put_height),
            };
            on("Shape", member, Get, get);
            on("Shape", member, Put, put);
        }
        on("TextFrame2", "TextRange", Get, Self::frame_text_range);
        on("TextRange2", "Text", Get, Self::range_text);
        on("TextRange2", "Text", Put, Self::range_put_text);
        on("Shape", "Adjustments", Get, Self::shape_adjustments);
        on("Adjustments", "Count", Get, Self::adjustments_count);
        on("Adjustments", "Item", Get, Self::adjustment_item);
        on("Adjustments", "Item", Put, Self::adjustment_put_item);
        on("FillFormat", "ForeColor", Get, Self::fill_colour);
        on("LineFormat", "ForeColor", Get, Self::line_colour);
        on("LineFormat", "Visible", Get, Self::line_visible);
        on("LineFormat", "Visible", Put, Self::line_put_visible);
        on("LineFormat", "Weight", Get, Self::line_weight);
        on("LineFormat", "Weight", Put, Self::line_put_weight);
        on("ColorFormat", "RGB", Get, Self::colour_rgb);
        on("ColorFormat", "RGB", Put, Self::colour_put_rgb);
        on(
            "ConnectorFormat",
            "BeginConnect",
            Method,
            Self::connector_begin,
        );
        on("ConnectorFormat", "EndConnect", Method, Self::connector_end);
        on(
            "ConnectorFormat",
            "BeginConnected",
            Get,
            Self::connector_begin_connected,
        );
        on(
            "ConnectorFormat",
            "EndConnected",
            Get,
            Self::connector_end_connected,
        );
        on(
            "ConnectorFormat",
            "BeginConnectionSite",
            Get,
            Self::connector_begin_site,
        );
        on(
            "ConnectorFormat",
            "EndConnectionSite",
            Get,
            Self::connector_end_site,
        );
        on(
            "ConnectorFormat",
            "BeginConnectedShape",
            Get,
            Self::connector_begin_shape,
        );
        on(
            "ConnectorFormat",
            "EndConnectedShape",
            Get,
            Self::connector_end_shape_get,
        );
        pending
    }

    /// The report members the committed descriptor does not describe yet, so they refuse with the
    /// uniform rule. Empty once the descriptor is regenerated with the report interfaces.
    pub fn report_members_pending(&self) -> Vec<String> {
        Self::register_report(&mut Handlers::new())
    }

    /// The range a Source argument names, resolved against the session.
    pub(super) fn source_range(
        &self,
        target: &ObjectRef,
        value: &AutoValue,
        sheet: SheetId,
    ) -> Result<ReferenceLike, AutoError> {
        self.with_access(|mut access| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            self.range_argument(&mut access, &meta, value, Some(sheet))
        })
    }

    pub(super) fn report_key(target: &ObjectRef) -> Result<(u64, SheetId, ReportItem), AutoError> {
        match &target.key {
            ObjectKey::Worksheet { workbook, sheet } => {
                Ok((*workbook, *sheet, ReportItem::ListObjects))
            }
            ObjectKey::Report {
                workbook,
                sheet,
                item,
            } => Ok((*workbook, *sheet, item.clone())),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// A read of the session's current state: the snapshot model is the session's last published
    /// model, so a table made a moment ago is seen.
    pub(super) fn read_host<T>(
        &self,
        target: &ObjectRef,
        mut read: impl FnMut(&HostSession, SheetId, &ReportItem) -> Result<T, AutoError>,
    ) -> Result<T, AutoError> {
        let (_, sheet, item) = Self::report_key(target)?;
        let mut out = None;
        let reply = self.with_target(target, |access, _| match access {
            Access::Session(session, _) => {
                out = Some(read(session, sheet, &item)?);
                Ok(AutoValue::Empty)
            }
            Access::Invocation(_) => Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            )),
        });
        match (reply, out) {
            (Ok(_), Some(value)) => Ok(value),
            (Err(error), _) => Err(error),
            _ => Err(busy()),
        }
    }

    pub(super) fn command(
        &self,
        call: &Call<'_>,
        mut make: impl FnMut(&HostSession) -> Result<WorkbookCommand, AutoError>,
    ) -> Reply {
        self.with_write(|session| {
            let command = make(session)?;
            let receipt =
                session.execute(SessionCommand::Command(command));
            if let Some(error) = receipt.error {
                return Err(super::mutation::refused_edit(format!("{}: {error:?}", call.label()), OWNER));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    // --- the worksheet's collections ---------------------------------------------------------

    pub(super) fn collection(
        &self,
        target: &ObjectRef,
        interface: &str,
        item: ReportItem,
    ) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        self.with_target(target, |_, _| {
            Ok(report(workbook, sheet, interface, item.clone()))
        })
    }
    fn sheet_list_objects(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.collection(target, "ListObjects", ReportItem::ListObjects)
    }
    fn sheet_shapes(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.collection(target, "Shapes", ReportItem::Shapes)
    }
    /// `Worksheet.ChartObjects(Index)`: the collection without an index, a chart with one.
    fn sheet_chart_objects(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let collection = self.collection(target, "ChartObjects", ReportItem::ChartObjects)?;
        if call.arg(0).is_missing() {
            return Ok(collection);
        }
        let AutoValue::Object(collection) = collection else {
            return Err(geometry::type_mismatch());
        };
        self.chart_objects_item(&collection, call)
    }

    /// `Worksheet.OLEObjects(Index)`: the collection without an index, an object with one.
    fn sheet_ole_objects(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let collection = self.collection(target, "OLEObjects", ReportItem::OleObjects)?;
        if call.arg(0).is_missing() {
            return Ok(collection);
        }
        let AutoValue::Object(collection) = collection else {
            return Err(geometry::type_mismatch());
        };
        self.ole_objects_item(&collection, call)
    }

    // --- tables --------------------------------------------------------------------------------

    fn range_list_object(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_range(target, |_, meta, range, _| {
            // The first table that any cell of the range is in (Excel 16.0.20729).
            let at = range.areas()[0].first();
            let table = meta
                .model
                .definitions()
                .tables()
                .iter()
                .find(|table| range.areas().iter().any(|area| table.area.intersection(*area).is_some()));
            Ok(table.map_or(AutoValue::Empty, |table| {
                report(
                    meta.workbook,
                    at.sheet(),
                    "ListObject",
                    ReportItem::ListObject(table.part.clone()),
                )
            }))
        })
    }

    pub(super) fn tables_of(session: &HostSession, sheet: SheetId) -> Vec<calc_doc_model::Table> {
        session
            .host()
            .model()
            .definitions()
            .tables()
            .iter()
            .filter(|t| t.sheet == sheet)
            .cloned()
            .collect()
    }
    pub(super) fn table_of(
        session: &HostSession,
        sheet: SheetId,
        part: &str,
    ) -> Result<calc_doc_model::Table, AutoError> {
        Self::tables_of(session, sheet)
            .into_iter()
            .find(|t| t.part == part)
            .map(|mut table| {
                table.insert_row = session.host().model().table_is_empty(&table);
                table
            })
            .ok_or_else(|| AutoError::excel(424, "Object required"))
    }
    pub(super) fn table_part(target: &ObjectRef) -> Result<String, AutoError> {
        match Self::report_key(target)?.2 {
            ReportItem::ListObject(part)
            | ReportItem::ListColumns(part)
            | ReportItem::ListColumn(part, _)
            | ReportItem::ListRows(part)
            | ReportItem::ListRow(part, _) => Ok(part),
            _ => Err(geometry::type_mismatch()),
        }
    }
    fn tables_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::I4(Self::tables_of(s, sheet).len() as i32))
        })
    }
    fn tables_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (workbook, _, _) = Self::report_key(target)?;
        self.read_host(target, |s, sheet, _| {
            let tables = Self::tables_of(s, sheet);
            let table = match call.arg(0) {
                // Excel (dc-piw0.10 Q11): a table is found by its Name; its DisplayName is 9.
                AutoValue::Text(name) => tables
                    .iter()
                    .find(|t| calc_value::workbook_names_equal(&t.name, &name.to_string_lossy())),
                other => usize::try_from(geometry::integer(other)? - 1)
                    .ok()
                    .and_then(|n| tables.get(n)),
            }
            .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
            Ok(report(
                workbook,
                sheet,
                "ListObject",
                ReportItem::ListObject(table.part.clone()),
            ))
        })
    }
    /// The list that Excel looks for when no range is named: the selected cells, or the cells around a single one.
    fn list_range(&self, sheet: SheetId) -> Result<ReferenceLike, AutoError> {
        let mut selected = self.xl_selected(true)?;
        if selected.sheet() != sheet {
            // Another sheet is in front: what was selected on this one last counts (Excel 16.0.20729).
            self.with_access(|access| {
                if let Access::Session(session, _) = access {
                    selected = ReferenceLike::from_areas(session.selection_on(sheet).areas).map_err(|_| AutoError::excel(1004, ""))?;
                }
                Ok(())
            })?;
        }
        // Of several areas Excel takes the first.
        if selected.areas()[0].cell_count() > 1 {
            return ReferenceLike::from_areas(vec![selected.areas()[0]]).map_err(|_| AutoError::excel(1004, ""));
        }
        let mut around = None;
        self.with_access(|access| {
            if let Access::Session(session, _) = access {
                around = Some(crate::filter::current_region_of(session.host(), selected.areas()[0].first()));
            }
            Ok(())
        })?;
        ReferenceLike::from_areas(around.into_iter().collect()).map_err(|_| AutoError::excel(1004, ""))
    }

    /// `ListObjects.Add(SourceType, Source, LinkSource, XlListObjectHasHeaders, Destination,
    /// TableStyleName)`: a range source with headers (xlYes). The first table gets Excel's default
    /// name `Table1`, the next free one after it (excel-answers.md Q1: table names are workbook-wide).
    fn tables_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        if !matches!(call.arg(0), AutoValue::Missing)
            && geometry::integer(call.arg(0))? != XL_SRC_RANGE
        {
            return Err(AutoError::not_modelled(
                "ListObjects.Add SourceType other than xlSrcRange",
                TABLES,
            ));
        }
        // PyXLL gives an Empty LinkSource.
        if !matches!(call.arg(2), AutoValue::Missing | AutoValue::Empty) || !call.arg(4).is_missing() {
            return Err(AutoError::not_modelled(
                "ListObjects.Add LinkSource and Destination",
                TABLES,
            ));
        }
        let headers = match call.arg(3) {
            AutoValue::Missing => XL_GUESS,
            other => geometry::integer(other)?,
        };
        let range = if call.arg(1).is_missing() {
            self.list_range(sheet)?
        } else {
            self.source_range(target, call.arg(1), sheet)?
        };
        if range.area_count() != 1 {
            return Err(AutoError::excel(1004, ""));
        }
        let area = range.areas()[0];
        // Excel (dc-piw0 Q3, Q4, dc-piw0.10 Q12): a source that overlaps a table is 1004; xlNo, and
        // xlGuess over a first row that is not all text, insert a header row (Column1, Column2, ...)
        // at the top row of the source and move the data down.
        let mut insert_header = headers == XL_NO;
        self.read_host(target, |s, sheet, _| {
            self.guard_table_features(s, sheet, 3000)?;
            if Self::tables_of(s, sheet)
                .iter()
                .any(|t| t.area.intersection(area).is_some())
            {
                return Err(AutoError::excel(
                    1004,
                    "A table can't overlap another table. ",
                ));
            }
            if headers != XL_YES {
                let model = s.host().model();
                let text_first_row = (0..area.column_count()).all(|c| {
                    CellKey::new(sheet, area.first().row(), area.first().column() + c)
                        .ok()
                        .and_then(|at| model.cell(at))
                        .is_some_and(|cell| matches!(cell, crate::CellInput::Text(_)))
                });
                // Text above nothing but text is no heading.
                let other_below = (area.first().row() + 1..=area.last().row().min(area.first().row() + 50)).any(|row| {
                    (area.first().column()..=area.last().column()).any(|column| {
                        CellKey::new(sheet, row, column).ok().and_then(|at| model.cell(at))
                            .is_some_and(|cell| !matches!(cell, crate::CellInput::Text(_)))
                    })
                });
                let one_kind = area.column_count() == 1 && area.row_count() > 1 && !other_below;
                if headers == XL_GUESS && (!text_first_row || one_kind) {
                    insert_header = true;
                }
            }
            Ok(())
        })?;
        let mut area = area;
        let bottom = |area: GridArea, rows: u32| {
            CellKey::new(area.sheet(), area.last().row() + rows, area.last().column())
                .map_err(|_| AutoError::excel(1004, ""))
        };
        let filter = self.read_host(target, |s, _, _| {
            crate::tables::sheet_filter(s.host(), area, insert_header).map_err(|reason| AutoError::excel(1004, &reason))
        })?;
        if insert_header {
            let top_row = GridArea::new(
                area.first(),
                CellKey::new(area.sheet(), area.first().row(), area.last().column())
                    .map_err(|_| AutoError::excel(1004, ""))?,
            )
            .unwrap();
            if filter == crate::tables::SheetFilter::Goes {
                self.command(call, |s| {
                    Ok(WorkbookCommand::AutoFilter { sheet: area.sheet(), revision: s.host().revision().get(), change: crate::FilterChange::Remove })
                })?;
            }
            self.command(call, |_| {
                Ok(WorkbookCommand::ShiftCells {
                    area: top_row,
                    down: true,
                    insert: true,
                    from_after: false,
                })
            })?;
            area = GridArea::new(area.first(), bottom(area, 1)?).unwrap();
        }
        let style = match call.arg(5) {
            AutoValue::Missing => None,
            other => Some(text_arg(other)?),
        };
        let mut created = None;
        let reply = self.command(call, |s| {
            let name = s
                .host()
                .next_table_name(s.host().model().definitions().tables());
            created = Some(name.clone());
            Ok(WorkbookCommand::Table {
                revision: s.host().revision().get(),
                change: TableChange::Create { area, name },
            })
        })?;
        let _ = reply;
        let name = created.ok_or_else(busy)?;
        if let Some(style) = style {
            let part = self.table_by_name(target, &name)?;
            self.table_options(call, &part, |o| o.style = style.clone())?;
        }
        let part = self.table_by_name(target, &name)?;
        Ok(report(
            workbook,
            sheet,
            "ListObject",
            ReportItem::ListObject(part),
        ))
    }
    fn table_by_name(&self, target: &ObjectRef, name: &str) -> Result<String, AutoError> {
        self.read_host(target, |s, sheet, _| {
            Self::tables_of(s, sheet)
                .into_iter()
                .find(|t| t.display_name == name)
                .map(|t| t.part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))
        })
    }
    fn table_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::text(&Self::table_of(s, sheet, &part)?.name))
        })
    }
    /// `ListObject.Unlist`: the table goes, its cells stay (dc-piw0.10 Q14).
    fn table_unlist(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let part = Self::table_part(target)?;
        self.table_goes(call, TableChange::Convert { part })
    }
    fn table_goes(&self, call: &Call<'_>, change: TableChange) -> Reply {
        no_args(call)?;
        self.command(call, |s| Ok(WorkbookCommand::Table { revision: s.host().revision().get(), change: change.clone() }))
    }
    /// `ListObject.Delete`: the table and the cells of its range go.
    fn table_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        let area = self.read_host(target, |s, sheet, _| {
            self.guard_table_features(s, sheet, 1004)?;
            Ok(Self::table_of(s, sheet, &part)?.area)
        })?;
        self.table_goes(call, TableChange::Unlist { part: Self::table_part(target)? })?;
        self.with_write(|session| {
            let receipt = session.execute(SessionCommand::Edit {
                    edits: vec![crate::CellEdit::Clear { area }],
                },
            );
            match receipt.error {
                Some(error) => Err(AutoError::not_modelled(
                    format!("{}: {error}", call.label()),
                    TABLES,
                )),
                None => Ok(AutoValue::Empty),
            }
        })
    }
    fn table_display_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::text(
                &Self::table_of(s, sheet, &part)?.display_name,
            ))
        })
    }
    /// `ListObject.DisplayName = x` (dc-piw0.10 Q11): only a defined-name-shaped name is accepted
    /// (1004 otherwise), and the Name follows it.
    fn table_put_display_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let name = text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
        if !calc_engine::valid_defined_name(&name) {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        }
        self.table_put_name(target, call)
    }
    fn table_put_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let part = Self::table_part(target)?;
        let name = text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
        // Excel (dc-piw0 Q3): an empty name is 1004, over 255 characters is error 5, another
        // table's name (any case) is 1004; a case-only change is accepted.
        if name.is_empty() {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        }
        if name.chars().count() > 255 {
            return Err(AutoError::excel(5, "Invalid procedure call or argument"));
        }
        self.read_host(target, |s, sheet, _| {
            self.guard_table_features(s, sheet, 1004)?;
            let clash = s.host().model().definitions().tables().iter().any(|t| {
                t.part != part
                    && (calc_value::workbook_names_equal(&t.name, &name)
                        || calc_value::workbook_names_equal(&t.display_name, &name))
            });
            if clash {
                return Err(AutoError::excel(
                    1004,
                    "Application-defined or object-defined error",
                ));
            }
            Ok(())
        })?;
        self.command(call, |s| {
            Ok(WorkbookCommand::Table {
                revision: s.host().revision().get(),
                change: TableChange::Rename {
                    part: part.clone(),
                    name: name.clone(),
                },
            })
        })
    }
    pub(super) fn table_area_reply(
        &self,
        target: &ObjectRef,
        pick: impl Fn(&calc_doc_model::Table) -> Option<GridArea>,
    ) -> Reply {
        let part = Self::table_part(target)?;
        let mut area = None;
        self.read_host(target, |s, sheet, _| {
            area = pick(&Self::table_of(s, sheet, &part)?);
            Ok(())
        })?;
        match area {
            Some(area) => self.with_target(target, |access, _| {
                self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells)
            }),
            // Excel: DataBodyRange and the like are Nothing when the part is absent.
            None => Ok(AutoValue::Empty),
        }
    }
    fn table_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.table_area_reply(target, |t| Some(t.area))
    }
    fn table_header(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.table_area_reply(target, |t| {
            (t.header_rows > 0).then(|| {
                GridArea::new(
                    t.area.first(),
                    CellKey::new(t.sheet, t.area.first().row(), t.area.last().column()).unwrap(),
                )
                .unwrap()
            })
        })
    }
    fn table_body(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.table_area_reply(target, |table| {
            Self::data_body_area(table, table.area.first().column(), table.area.last().column())
        })
    }
    pub(super) fn data_body_area(table: &calc_doc_model::Table, left: u32, right: u32) -> Option<GridArea> {
        let first = table.area.first().row() + table.header_rows;
        let last = table.area.last().row().checked_sub(table.totals_rows)?;
        if first > last || table.insert_row || right > table.area.last().column() {
            return None;
        }
        GridArea::new(
            CellKey::new(table.sheet, first, left).ok()?,
            CellKey::new(table.sheet, last, right).ok()?,
        ).ok()
    }
    fn table_show_auto_filter(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |session, sheet, _| {
            let table = Self::table_of(session, sheet, &part)?;
            Ok(AutoValue::Bool(table.filter.is_some()))
        })
    }
    fn table_show_totals(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::Bool(
                Self::table_of(s, sheet, &part)?.totals_rows > 0,
            ))
        })
    }
    fn table_style(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        let ObjectKey::Report { workbook, .. } = target.key else { return Err(geometry::type_mismatch()) };
        self.read_host(target, |s, sheet, _| {
            let table = Self::table_of(s, sheet, &part)?;
            // "Read/write Variant": the TableStyle object, whose default member is its name.
            Ok(table.style.name.as_deref().map_or(AutoValue::Empty, |name| {
                let part = calc_object_model::BookPart::TableStyle(name.to_owned());
                AutoValue::Object(object("TableStyle", ObjectKey::BookPart { workbook, part }))
            }))
        })
    }
    pub(super) fn table_options(
        &self,
        call: &Call<'_>,
        part: &str,
        change: impl Fn(&mut TableOptions),
    ) -> Reply {
        let part = part.to_owned();
        self.command(call, |s| {
            let table = s
                .host()
                .model()
                .definitions()
                .tables()
                .iter()
                .find(|t| t.part == part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            // Excel 16.0.20729 answers a put of TableStyle with 450.
            self.guard_table_features(s, table.sheet, 1004).map_err(|error| match call.member.name.as_str() {
                "TableStyle" => AutoError::excel(450, "Wrong number of arguments or invalid property assignment"),
                _ => error,
            })?;
            let mut options = TableOptions {
                headers: table.header_rows > 0,
                totals: table.totals_rows > 0,
                style: table.style.name.clone().unwrap_or_default(),
                row_stripes: table.style.row_stripes,
                column_stripes: table.style.column_stripes,
                first_column: table.style.first_column,
                last_column: table.style.last_column,
            };
            change(&mut options);
            Ok(WorkbookCommand::Table {
                revision: s.host().revision().get(),
                change: TableChange::Options {
                    part: part.clone(),
                    headers: options.headers,
                    totals: options.totals,
                    style: options.style,
                    row_stripes: options.row_stripes,
                    column_stripes: options.column_stripes,
                    first_column: options.first_column,
                    last_column: options.last_column,
                },
            })
        })
    }
    fn table_put_show_totals(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let part = Self::table_part(target)?;
        let on = geometry::boolean(call.args.last().ok_or_else(geometry::bad_count)?)?;
        self.table_options(call, &part, |o| o.totals = on)
    }
    fn table_put_style(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let part = Self::table_part(target)?;
        let style = match call.args.last().ok_or_else(geometry::bad_count)? {
            AutoValue::Object(ObjectRef { key: ObjectKey::BookPart { part: calc_object_model::BookPart::TableStyle(name), .. }, .. }) => name.clone(),
            other => text_arg(other)?,
        };
        let mut known = style.is_empty().then(String::new);
        self.read_host(target, |session, _, _| {
            known = known.take().or_else(|| super::table_styles::known(session.host().styles(), &style).filter(|style| session.host().has_table_style(style)));
            Ok(AutoValue::Empty)
        })?;
        let style = known.ok_or_else(|| AutoError::excel(450, "Wrong number of arguments or invalid property assignment"))?;
        self.table_options(call, &part, |o| o.style = style.clone())
    }
    fn table_child(
        &self,
        target: &ObjectRef,
        interface: &str,
        make: fn(String) -> ReportItem,
    ) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |s, sheet, _| {
            Self::table_of(s, sheet, &part).map(|_| ())
        })?;
        Ok(report(workbook, sheet, interface, make(part)))
    }
    fn table_columns(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.table_child(target, "ListColumns", ReportItem::ListColumns)
    }
    fn table_rows(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.table_child(target, "ListRows", ReportItem::ListRows)
    }
    fn columns_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let position = call.arg(0);
        let (workbook, sheet, _) = Self::report_key(target)?;
        let part = Self::table_part(target)?;
        let mut index = 0;
        self.command(call, |session| {
            let table = Self::table_of(session, sheet, &part)?;
            self.guard_table_features(session, sheet, 1004)?;
            let count = table.columns.len() as i64;
            let position = if position.is_missing() {
                count + 1
            } else {
                geometry::integer(position)?
            };
            if !(1..=count + 1).contains(&position) {
                return Err(AutoError::excel(1004, "The table column position is outside the table"));
            }
            index = (position - 1) as u32;
            let first = table.area.first();
            let last = table.area.last();
            CellKey::new(sheet, last.row(), last.column() + 1)
                .map_err(|_| AutoError::excel(1004, "There is no room to add a column"))?;
            let column = first.column() + index;
            let cells = GridArea::new(
                CellKey::new(sheet, first.row(), column).unwrap(),
                CellKey::new(sheet, last.row(), column).unwrap(),
            ).unwrap();
            Ok(WorkbookCommand::Table {
                revision: session.host().revision().get(),
                change: TableChange::InsertColumn { part: part.clone(), cells },
            })
        })?;
        let key = self.read_host(target, |session, sheet, _| Ok(Self::table_of(session, sheet, &part)?.column_key(index)))?;
        Ok(report(workbook, sheet, "ListColumn", ReportItem::ListColumn(part, key)))
    }
    fn columns_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::I4(
                Self::table_of(s, sheet, &part)?.columns.len() as i32,
            ))
        })
    }
    fn columns_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (workbook, _, _) = Self::report_key(target)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |s, sheet, _| {
            let table = Self::table_of(s, sheet, &part)?;
            let index = match call.arg(0) {
                AutoValue::Text(name) => table
                    .columns
                    .iter()
                    .position(|c| calc_value::workbook_names_equal(c, &name.to_string_lossy())),
                other => usize::try_from(geometry::integer(other)? - 1)
                    .ok()
                    .filter(|n| *n < table.columns.len()),
            }
            .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
            Ok(report(
                workbook,
                sheet,
                "ListColumn",
                ReportItem::ListColumn(part.clone(), table.column_key(index as u32)),
            ))
        })
    }
    fn column_body(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let index = self.column_of(target)?;
        self.table_area_reply(target, |table| {
            let column = table.area.first().column() + index;
            Self::data_body_area(table, column, column)
        })
    }
    fn column_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let (part, index) = (Self::table_part(target)?, self.column_of(target)?);
        self.command(call, |session| {
            let table = Self::table_of(session, sheet, &part)?;
            self.guard_table_features(session, sheet, 1004)?;
            if index as usize >= table.columns.len() {
                return Err(AutoError::excel(424, "Object required"));
            }
            if table.columns.len() == 1 {
                return Err(AutoError::not_modelled("ListColumn.Delete of the only column", "dc-7f3k6"));
            }
            let column = table.area.first().column() + index;
            let cells = GridArea::new(
                CellKey::new(sheet, table.area.first().row(), column).unwrap(),
                CellKey::new(sheet, table.area.last().row(), column).unwrap(),
            ).unwrap();
            Ok(WorkbookCommand::Table {
                revision: session.host().revision().get(),
                change: TableChange::DeleteColumn { part: part.clone(), cells },
            })
        })
    }
    fn column_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (part, index) = (Self::table_part(target)?, self.column_of(target)?);
        self.read_host(target, |s, sheet, _| {
            let table = Self::table_of(s, sheet, &part)?;
            table
                .columns
                .get(index as usize)
                .map(|c| AutoValue::text(c))
                .ok_or_else(|| AutoError::excel(424, "Object required"))
        })
    }
    fn column_put_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (part, index) = (Self::table_part(target)?, self.column_of(target)?);
        // A number is stored as its text; an empty name becomes `Column<n>`; a name another column
        // has is silently ignored, the name unchanged (dc-piw0 Q3).
        let name = match call.args.last().ok_or_else(geometry::bad_count)? {
            AutoValue::I2(v) => v.to_string(),
            AutoValue::I4(v) => v.to_string(),
            other => text_arg(other)?,
        };
        let mut ignored = false;
        let table = self.read_host(target, |s, sheet, _| Self::table_of(s, sheet, &part))?;
        let name = if name.is_empty() {
            let taken: Vec<String> = table.columns.clone();
            calc_doc_model::free_column_name(&taken)
        } else {
            name
        };
        if table
            .columns
            .iter()
            .enumerate()
            .any(|(j, c)| j != index as usize && calc_value::workbook_names_equal(c, &name))
        {
            ignored = true;
        }
        if ignored {
            return Ok(AutoValue::Empty);
        }
        self.command(call, |s| {
            let table = s
                .host()
                .model()
                .definitions()
                .tables()
                .iter()
                .find(|t| t.part == part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            Ok(WorkbookCommand::Table {
                revision: s.host().revision().get(),
                change: TableChange::RenameColumn {
                    part: part.clone(),
                    column: table.area.first().column() + index,
                    name: name.clone(),
                },
            })
        })
    }
    fn rows_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |s, sheet, _| {
            let t = Self::table_of(s, sheet, &part)?;
            Ok(AutoValue::I4(
                Self::data_rows(&t) as i32,
            ))
        })
    }
    fn rows_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let requested = geometry::integer(call.arg(0))?;
        let (workbook, _, _) = Self::report_key(target)?;
        let part = Self::table_part(target)?;
        self.read_host(target, |session, sheet, _| {
            let table = Self::table_of(session, sheet, &part)?;
            if !(1..=i64::from(Self::data_rows(&table))).contains(&requested) {
                return Err(AutoError::excel(9, "Subscript out of range"));
            }
            Ok(())
        })?;
        self.row_object(target, part, (requested - 1) as u32)
    }
    /// The `ListRow` for a data row, held by its cells.
    fn row_object(&self, target: &ObjectRef, part: String, index: u32) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let cells = self.read_host(target, |session, sheet, _| {
            Self::table_row_cells(&Self::table_of(session, sheet, &part)?, index).ok_or_else(|| AutoError::excel(9, "Subscript out of range"))
        })?;
        self.with_target(target, |access, _| {
            let held = self.retain_range(access, &ReferenceLike::area(cells))?;
            Ok(report(workbook, sheet, "ListRow", ReportItem::ListRow(part.clone(), held)))
        })
    }
    /// The place among the table's columns, from zero, of the one that `target` is.
    pub(super) fn column_of(&self, target: &ObjectRef) -> Result<u32, AutoError> {
        self.read_host(target, |session, sheet, item| {
            let ReportItem::ListColumn(part, key) = item else { return Err(geometry::type_mismatch()) };
            Self::table_of(session, sheet, part)?.column_place(*key).ok_or_else(|| AutoError::excel(424, "Object required"))
        })
    }
    /// The place among the table's data rows, from zero, of the one that `target` is.
    pub(super) fn row_of(&self, target: &ObjectRef) -> Result<u32, AutoError> {
        let gone = || AutoError::excel(424, "Object required");
        let (_, _, ReportItem::ListRow(part, held)) = Self::report_key(target)? else { return Err(geometry::type_mismatch()) };
        let mut row = None;
        self.with_target(target, |access, _| {
            row = Some(self.resolve(access, &held)?.areas()[0].first().row());
            Ok(AutoValue::Empty)
        })?;
        let row = row.ok_or_else(gone)?;
        self.read_host(target, |session, sheet, _| {
            let table = Self::table_of(session, sheet, &part)?;
            row.checked_sub(table.area.first().row() + table.header_rows).filter(|index| *index < Self::data_rows(&table)).ok_or_else(gone)
        })
    }
    fn data_rows(table: &calc_doc_model::Table) -> u32 {
        if table.insert_row { 0 } else { table.area.row_count().saturating_sub(table.header_rows + table.totals_rows) }
    }
    pub(super) fn table_row_cells(table: &calc_doc_model::Table, index: u32) -> Option<GridArea> {
        let row = table.area.first().row() + table.header_rows + index;
        GridArea::new(
            CellKey::new(table.sheet, row, table.area.first().column()).ok()?,
            CellKey::new(table.sheet, row, table.area.last().column()).ok()?,
        ).ok()
    }
    fn row_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let index = self.row_of(target)?;
        self.table_area_reply(target, |table| {
            if index >= Self::data_rows(table) {
                return None;
            }
            Self::table_row_cells(table, index)
        })
    }
    fn row_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let (part, index) = (Self::table_part(target)?, self.row_of(target)?);
        self.command(call, |session| {
            let table = Self::table_of(session, sheet, &part)?;
            self.guard_table_features(session, sheet, 1004)?;
            let count = Self::data_rows(&table);
            if index >= count {
                return Err(AutoError::excel(424, "Object required"));
            }
            Ok(WorkbookCommand::Table {
                revision: session.host().revision().get(),
                change: TableChange::ShiftRow {
                    part: part.clone(), cells: Self::table_row_cells(&table, index).unwrap(), insert: false,
                },
            })
        })
    }
    fn rows_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let position = call.arg(0);
        let always_insert = call.arg(1).is_missing() || geometry::boolean(call.arg(1))?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let part = Self::table_part(target)?;
        let mut index = 0;
        self.command(call, |session| {
            let table = Self::table_of(session, sheet, &part)?;
            self.guard_table_features(session, sheet, 1004)?;
            let count = Self::data_rows(&table);
            let position = if position.is_missing() { i64::from(count) + 1 } else { geometry::integer(position)? };
            if !(1..=i64::from(count) + 1).contains(&position) {
                return Err(AutoError::excel(1004, "The row position is outside the table"));
            }
            index = (position - 1) as u32;
            let next_row = table.area.last().row() + 1;
            let below = GridArea::new(
                CellKey::new(sheet, next_row, table.area.first().column())
                    .map_err(|_| AutoError::excel(1004, "There is no room to add a row"))?,
                CellKey::new(sheet, next_row, table.area.last().column()).unwrap(),
            ).unwrap();
            let empty_below = !always_insert && !session.host().occupied_areas(sheet).iter()
                .any(|area| area.intersection(below).is_some());
            let change = if empty_below && !table.insert_row {
                if index != count || table.totals_rows != 0 {
                    return Err(AutoError::not_modelled(
                        "ListRows.Add with AlwaysInsert false inside the table or above totals", "dc-7f3k6",
                    ));
                }
                TableChange::Resize {
                    part: part.clone(), area: GridArea::new(table.area.first(), below.last()).unwrap(),
                }
            } else {
                TableChange::ShiftRow {
                    part: part.clone(), cells: Self::table_row_cells(&table, index).unwrap(), insert: true,
                }
            };
            Ok(WorkbookCommand::Table { revision: session.host().revision().get(), change })
        })?;
        self.row_object(target, part, index)
    }
}

/// The table options a member changes; the rest of the table's options are kept.
pub(super) struct TableOptions {
    pub headers: bool,
    pub totals: bool,
    pub style: String,
    pub row_stripes: bool,
    pub column_stripes: bool,
    pub first_column: bool,
    pub last_column: bool,
}
