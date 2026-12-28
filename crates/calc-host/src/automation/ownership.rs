//! `Application`, `Creator` and `Parent` of every object this profile gives out (dc-3zb90).
//!
//! `Application` and `Creator` answer alike on every object. `Parent` follows the object's place, which is not one rule: a
//! collection belongs to the object whose property gave it; a member belongs to the collection's owner (`Shape`,
//! `ListRow`, `PivotField`) or to the collection itself (`SortField`, `TableStyle`, `IconSet`, `Error`, `CustomXMLPart`).
//! Excel 16.0 build 20625 answered for 317 objects on 25 Dec 2026 (OwnerQuestions.bas and owners.tsv, dc-3zb90).
//!
//! Known to differ still: an object that is reached in two ways has two parents in Excel and one here. A conditional
//! format rule gives the cells it applies to, where Excel gives the range it was asked from; the font of a cell's
//! `Characters` or `DisplayFormat` gives the range. Refused: `Parent` of a `Series` (its `ChartGroup`) and of a
//! `DataLabel` (its `Point`), which are not modelled.
use super::formatting::condition_rule_class;
use super::report::report;
use super::*;
use calc_object_model::{BookPart, ElementFace, Handler, NotePart, ThreadPart, Paint, PaintLevel, PivotFieldKey, ReportItem, ShapeLook, SortPlace, SparkPart, SparkPlace, StylePart, VisualPart, XmlPlace};

const OWNERSHIP: &str = "dc-3zb90";

/// The class's own name: `_Chart` is `Chart`.
pub(super) fn class_name(target: &ObjectRef) -> &'static str {
    Descriptor::get().ty(target.interface).name.trim_start_matches('_')
}

impl WorkbookAutomation {
    /// Registers last: it fills in only the classes that already have a member of their own, and only what they lack.
    pub(super) fn register_ownership(handlers: &mut Handlers<Self>, inherited: &Handlers<ValuesOnly<Rc<dyn AutomationHost>>>) {
        let descriptor = Descriptor::get();
        for (id, class) in descriptor.types() {
            let library = descriptor.library(id).name.as_str();
            if !matches!(library, "Excel" | "Office")
                || !descriptor.members(id).iter().any(|member| handlers.implements(id, member))
            {
                continue;
            }
            for (name, handler) in [
                ("Application", Self::owned_application as Handler<Self>),
                ("Creator", Self::owned_creator),
                ("Parent", Self::owned_parent),
            ] {
                if let Some(member) = descriptor.member(id, name, InvokeKind::Get)
                    && !handlers.implements(id, member)
                    && !inherited.implements(id, member)
                {
                    handlers.on(&format!("{library}.{}", class.name), name, InvokeKind::Get, handler);
                }
            }
        }
    }

    pub(super) fn owned_application(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| self.fallback.application_member(target, call))
    }

    /// The creator code of every object of Excel, "XCEL".
    pub(super) fn owned_creator(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| {
            no_args(call)?;
            Ok(AutoValue::I4(0x5843_454C))
        })
    }

    fn owned_parent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        match &target.key {
            ObjectKey::Report { workbook, sheet, item } => self.report_parent(target, call, *workbook, *sheet, item),
            ObjectKey::BookPart { workbook, part } if !matches!(part, BookPart::Xml(XmlPlace::Parts(_))) => {
                let (class, collection) = match part {
                    BookPart::Xml(XmlPlace::Part(_)) => ("CustomXMLParts", BookPart::Xml(XmlPlace::Parts(None))),
                    BookPart::Xml(_) => return self.xml_parent(target),
                    BookPart::Connection(_) if matches!(class_name(target), "TextConnection" | "OLEDBConnection" | "ODBCConnection" | "Ranges") => ("WorkbookConnection", part.clone()),
                    BookPart::FrozenPane(number, _) => {
                        return Ok(AutoValue::Object(object("Panes", ObjectKey::BookWindow { workbook: *workbook, number: *number })));
                    }
                    BookPart::TableStyle(_) => ("TableStyles", BookPart::TableStyles),
                    BookPart::StyleElements(name) => ("TableStyle", BookPart::TableStyle(name.clone())),
                    BookPart::StyleElement(name, _, StylePart::Itself) => ("TableStyleElements", BookPart::StyleElements(name.clone())),
                    BookPart::StyleElement(name, kind, StylePart::Border(_)) => ("Borders", BookPart::StyleElement(name.clone(), *kind, StylePart::Borders)),
                    BookPart::StyleElement(name, kind, _) => ("TableStyleElement", BookPart::StyleElement(name.clone(), *kind, StylePart::Itself)),
                    BookPart::Slicers(place) => match super::slicer_objects::parent_of(place) {
                        Some((class, place)) => (class, BookPart::Slicers(place)),
                        None => return self.slicer_parent(target, call),
                    },
                    BookPart::Theme(place) => match super::themes::parent_of(place) {
                        Some((class, place)) => (class, BookPart::Theme(place)),
                        None => return self.book_parent(target, *workbook),
                    },
                    BookPart::IconSet(_) => ("IconSets", BookPart::IconSets),
                    BookPart::Icon(set, _) => ("IconSet", BookPart::IconSet(*set)),
                    BookPart::CustomView(_) => ("CustomViews", BookPart::CustomViews),
                    BookPart::Query(_) => ("Queries", BookPart::Queries),
                    _ => return self.book_parent(target, *workbook),
                };
                let key = ObjectKey::BookPart { workbook: *workbook, part: collection };
                self.with_target(target, |_, _| Ok(AutoValue::Object(object(class, key.clone()))))
            }
            // The page breaks of several sheets.
            _ if matches!(class_name(target), "HPageBreaks" | "VPageBreaks") && !matches!(target.key, ObjectKey::Report { .. }) => {
                self.with_target(target, |_, _| Ok(AutoValue::Object(object("Sheets", target.key.clone()))))
            }
            ObjectKey::Worksheet { workbook, .. }
            | ObjectKey::PivotCache { workbook, .. }
            | ObjectKey::Styles(workbook)
            | ObjectKey::BookPart { workbook, .. } => self.book_parent(target, *workbook),
            ObjectKey::Windows(workbook) if *workbook != 0 => self.book_parent(target, *workbook),
            ObjectKey::StyleEdge { workbook, index, .. } => {
                let style = object("Style", ObjectKey::Style { workbook: *workbook, index: *index });
                self.with_target(target, |_, _| Ok(AutoValue::Object(style.clone())))
            }
            ObjectKey::Style { workbook, .. } => match class_name(target) {
                "Style" => self.book_parent(target, *workbook),
                // The font, interior or borders of the style.
                _ => self.with_target(target, |_, _| Ok(AutoValue::Object(object("Style", target.key.clone())))),
            },
            ObjectKey::RangeEdge { reference, .. } if class_name(target) == "Error" => self.with_range(target, |_, _, _, _| {
                Ok(AutoValue::Object(object("Errors", ObjectKey::RangeEdge { reference: reference.clone(), edge: 0 })))
            }),
            // A color stop belongs to the stops, those to the gradient, and that to the interior.
            ObjectKey::RangeEdge { reference, .. } if matches!(class_name(target), "ColorStop" | "ColorStops" | "LinearGradient" | "RectangularGradient") => {
                let interior = object("Interior", ObjectKey::RangeFormat(reference.clone()));
                match class_name(target) {
                    "ColorStop" => self.with_range(target, |_, _, _, _| {
                        Ok(AutoValue::Object(object("ColorStops", ObjectKey::RangeEdge { reference: reference.clone(), edge: 0 })))
                    }),
                    "ColorStops" => self.invoke_named(&interior, "Gradient", InvokeKind::Get, &[]),
                    _ => self.with_range(target, |_, _, _, _| Ok(AutoValue::Object(interior.clone()))),
                }
            }
            ObjectKey::RangeFormat(reference) if class_name(target) == "Hyperlinks" => {
                self.invoke_named(&object("Range", ObjectKey::Range(reference.clone())), "Worksheet", InvokeKind::Get, &[])
            }
            // The panes and the view of a window.
            ObjectKey::BookWindow { .. } => self.with_target(target, |_, _| Ok(AutoValue::Object(object("Window", target.key.clone())))),
            // Formats, characters, validation and errors of cells.
            ObjectKey::RangeFormat(_) | ObjectKey::ShownFormat(_) | ObjectKey::RangeEdge { .. } | ObjectKey::Characters { .. } => {
                self.with_range(target, |access, _, range, _| self.acquire(access, range, RangeAxis::Cells))
            }
            ObjectKey::Host(_) if class_name(target).starts_with("FileDialog") && class_name(target) != "FileDialog" => {
                small_objects::picker_owner(target)
            }
            ObjectKey::Application | ObjectKey::AddIn(_) | ObjectKey::RecentFile(_) | ObjectKey::Windows(_) | ObjectKey::MultiThreadedCalculation | ObjectKey::Host(_) => {
                self.owned_application(target, call)
            }
            _ => Err(AutoError::not_modelled(call.label(), OWNERSHIP)),
        }
    }

    pub(super) fn book_parent(&self, target: &ObjectRef, workbook: u64) -> Reply {
        self.with_target(target, |_, _| Ok(AutoValue::Object(object("Workbook", ObjectKey::Workbook(workbook)))))
    }

    /// The owner of an object on a sheet.
    fn report_parent(&self, target: &ObjectRef, call: &Call<'_>, workbook: u64, sheet: SheetId, item: &ReportItem) -> Reply {
        use ReportItem as Item;
        let class = class_name(target);
        // A deleted object has no parent: its own name fails.
        if matches!(class, "Shape" | "ChartObject" | "ListObject" | "PivotTable") {
            self.invoke_named(target, "Name", InvokeKind::Get, &[])?;
        }
        let painted = |part: &String, paint: &Paint| match paint {
            Paint::Area => ("ChartArea", Item::ChartArea(part.clone())),
            Paint::Plot => ("PlotArea", Item::PlotArea(part.clone())),
            Paint::Series(place) => ("Series", Item::Series(part.clone(), *place)),
            Paint::Point(series, point) => ("Point", Item::Point(part.clone(), *series, *point)),
        };
        let sorted = |place: &SortPlace| ("Sort", Item::Sort(place.clone()));
        if matches!(item, Item::Watch(..)) {
            return Ok(AutoValue::Object(self.application()));
        }
        let (class, owner) = match item {
            // Charts. A legend is held by its chart's key.
            Item::Chart(_) | Item::ChartSheet if class == "Chart" => {
                return self.with_target(target, |_, meta| {
                    Ok(match item {
                        Item::Chart(part) if !meta.chart_sheets.contains(&sheet) => {
                            report(workbook, sheet, "ChartObject", Item::ChartObject(part.clone()))
                        }
                        _ => AutoValue::Object(object("Workbook", ObjectKey::Workbook(workbook))),
                    })
                });
            }
            Item::Chart(_) if class == "LegendEntries" => ("Legend", item.clone()),
            Item::Chart(part)
            | Item::ChartTitle(part)
            | Item::ChartArea(part)
            | Item::PlotArea(part)
            | Item::ChartGroups(part, _)
            | Item::SeriesCollection(part)
            | Item::FullSeriesCollection(part) => ("Chart", Item::Chart(part.clone())),
            Item::Axis(part, _) if matches!(class, "Axis" | "Axes") => ("Chart", Item::Chart(part.clone())),
            Item::Axis(part, kind) | Item::AxisTitle(part, kind) | Item::TickLabels(part, kind) => {
                ("Axis", Item::Axis(part.clone(), *kind))
            }
            Item::LegendEntry(part, _) => ("Legend", Item::Chart(part.clone())),
            Item::ChartElement(part, element, face) => {
                let of = |face: ElementFace| Item::ChartElement(part.clone(), *element, face);
                match class {
                    "Font" if matches!(face, ElementFace::Part(..)) => ("Characters", of(*face)),
                    "TextFrame2" => ("ChartFormat", of(ElementFace::Itself)),
                    "TextRange2" => ("TextFrame2", of(ElementFace::Itself)),
                    "Font2" => ("TextRange2", of(ElementFace::Itself)),
                    "FillFormat" if *face == ElementFace::Text => ("Font2", of(ElementFace::Itself)),
                    "FillFormat" | "LineFormat" | "ShadowFormat" => ("ChartFormat", of(ElementFace::Itself)),
                    "ColorFormat" if *face == ElementFace::ShadowColor => ("ShadowFormat", of(ElementFace::Shadow)),
                    "ColorFormat" if *face == ElementFace::Line => ("LineFormat", of(*face)),
                    "ColorFormat" => ("FillFormat", of(*face)),
                    _ => Self::element_owner(part, *element, class),
                }
            }
            Item::SeriesInterior(part, place)
            | Item::SeriesBorder(part, place)
            | Item::DataLabels(part, place)
            | Item::Points(part, place)
            | Item::Point(part, place, _)
            | Item::Trendlines(part, place)
            | Item::Trendline(part, place, _)
            | Item::ErrorBars(part, place) => ("Series", Item::Series(part.clone(), *place)),
            Item::DataLabel(part, series, point) => ("Point", Item::Point(part.clone(), *series, *point)),
            Item::Series(part, _) => ("ChartGroup", Item::ChartGroup(part.clone(), self.series_plot(target)?.0 as u32)),
            Item::ChartGroup(part, _) if matches!(class, "ChartGroup" | "SeriesCollection") => ("Chart", Item::Chart(part.clone())),
            Item::ChartGroup(..) => ("ChartGroup", item.clone()),
            Item::ChartBorder(part, plot) => painted(part, if *plot { &Paint::Plot } else { &Paint::Area }),
            Item::ChartPaint(part, paint, level) => match level {
                PaintLevel::Interior | PaintLevel::Format => painted(part, paint),
                PaintLevel::Line if class == "Border" => painted(part, paint),
                PaintLevel::Fill | PaintLevel::Line | PaintLevel::Shadow => ("ChartFormat", Item::ChartPaint(part.clone(), *paint, PaintLevel::Format)),
                PaintLevel::ForeColor | PaintLevel::Stops => ("FillFormat", Item::ChartPaint(part.clone(), *paint, PaintLevel::Fill)),
                PaintLevel::ShadowColor => ("ShadowFormat", Item::ChartPaint(part.clone(), *paint, PaintLevel::Shadow)),
                PaintLevel::LineColor => ("LineFormat", Item::ChartPaint(part.clone(), *paint, PaintLevel::Line)),
            },

            // Drawings. A shape's frames and formats are held by the shape's key or its number.
            Item::Shape(id) | Item::FormControl(id) => match class {
                "TextFrame" | "TextFrame2" | "TextEffectFormat" | "OLEFormat" => ("Shape", item.clone()),
                "Font" if matches!(item, Item::Shape(_)) => ("Characters", item.clone()),
                "Characters" | "Font" | "Interior" | "Border" => {
                    (self.read_host(target, |session, sheet, item| Self::drawing_class(session, sheet, item))?, item.clone())
                }
                "Font2" | "ParagraphFormat2" => ("TextRange2", Item::TextRange2(*id)),
                _ if crate::chart_shapes::place_of(*id).is_some() => {
                    let (part, _) = crate::chart_shapes::place_of(*id).expect("asked above");
                    ("Chart", Item::Chart(part))
                }
                _ => return self.sheet_parent(target, sheet),
            },
            Item::TextFrame2(id) | Item::FillFormat(id) | Item::LineFormat(id) | Item::ConnectorFormat(id) | Item::Adjustments(id) => {
                ("Shape", Item::Shape(*id))
            }
            Item::ShapeTextPart(id, _) => match class {
                "TextRange2" => ("TextFrame2", Item::TextFrame2(*id)),
                "Font" => ("Characters", item.clone()),
                "Characters" => (self.read_host(target, |session, sheet, _| Self::drawing_class(session, sheet, &Item::Shape(*id)))?, Item::Shape(*id)),
                _ => ("TextRange2", item.clone()),
            },
            Item::TextRange2(id) => ("TextFrame2", Item::TextFrame2(*id)),
            Item::ColorFormat(id, false) => ("FillFormat", Item::FillFormat(*id)),
            Item::ColorFormat(id, true) => ("LineFormat", Item::LineFormat(*id)),
            Item::ShapeLook(id, part) => match part {
                ShapeLook::Shadow | ShapeLook::Glow | ShapeLook::SoftEdge | ShapeLook::Reflection | ShapeLook::Picture | ShapeLook::Group | ShapeLook::Nodes => ("Shape", Item::Shape(*id)),
                ShapeLook::ShadowColour => ("ShadowFormat", Item::ShapeLook(*id, ShapeLook::Shadow)),
                ShapeLook::GlowColour => ("GlowFormat", Item::ShapeLook(*id, ShapeLook::Glow)),
                ShapeLook::BackColour | ShapeLook::Stops => ("FillFormat", Item::FillFormat(*id)),
                ShapeLook::Node(_) => ("ShapeNodes", Item::ShapeLook(*id, ShapeLook::Nodes)),
                ShapeLook::Stop(_) => ("GradientStops", Item::ShapeLook(*id, ShapeLook::Stops)),
                ShapeLook::StopColour(at) => ("GradientStop", Item::ShapeLook(*id, ShapeLook::Stop(*at))),
            },
            Item::ShapeTextColour(id, part) => match class {
                "FillFormat" => ("Font2", part.map_or(Item::Shape(*id), |part| Item::ShapeTextPart(*id, part))),
                _ => ("FillFormat", item.clone()),
            },

            // Tables, filters and sorting.
            Item::ListColumns(part) | Item::ListColumn(part, _) | Item::ListRows(part) | Item::ListRow(part, _)
            | Item::AutoFilter(Some(part)) | Item::Sort(SortPlace::Table(part)) => ("ListObject", Item::ListObject(part.clone())),
            // The color a filter or a sort key looks for.
            Item::Filter(..) if class != "Filter" => ("Filter", item.clone()),
            Item::SortField(..) if class != "SortField" => ("SortField", item.clone()),
            Item::Filters(of) | Item::Filter(of, _) => ("AutoFilter", Item::AutoFilter(of.clone())),
            Item::Sort(SortPlace::Filter) => ("AutoFilter", Item::AutoFilter(None)),
            Item::SortFields(place) => sorted(place),
            Item::SortField(place, _) => ("SortFields", Item::SortFields(place.clone())),

            // PivotTables.
            Item::PivotFields(part, _) | Item::PivotField(part, _) => ("PivotTable", Item::PivotTable(part.clone())),
            Item::PivotCell(part, _) => ("PivotTable", Item::PivotTable(part.clone())),
            Item::PivotItemList(part, at, _) => ("PivotCell", Item::PivotCell(part.clone(), *at)),
            Item::PivotLine(part, ..) => ("PivotTable", Item::PivotTable(part.clone())),
            Item::PivotItem(part, super::pivot_macros::VALUE_ITEMS, _) => ("PivotField", Item::PivotField(part.clone(), PivotFieldKey::Values)),
            Item::PivotItems(part, field, _) | Item::PivotItem(part, field, _) | Item::PivotFilters(part, field) | Item::PivotFilter(part, field, _) => {
                ("PivotField", Item::PivotField(part.clone(), PivotFieldKey::Source(*field)))
            }

            Item::HeaderPage(_) => ("PageSetup", Item::PageSetup),
            Item::HeaderText(first, _) => ("Page", Item::HeaderPage(*first)),
            Item::HeaderPicture(None, _) => ("PageSetup", Item::PageSetup),
            Item::HeaderPicture(Some(first), at) => ("HeaderFooter", Item::HeaderText(*first, *at)),

            Item::ChartShapes(part) | Item::ChartPage(part) => ("Chart", Item::Chart(part.clone())),
            Item::ShapeLink(id) => ("Shape", Item::Shape(*id)),

            // Threaded comments.
            Item::Thread(cell, ThreadPart::Comment) => {
                return self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::cell(*cell), RangeAxis::Cells));
            }
            Item::Thread(cell, _) => ("CommentThreaded", Item::Thread(*cell, ThreadPart::Comment)),

            // The box of a note.
            Item::Note(cell, part) => match *part {
                NotePart::Box => return self.with_target(target, |access, _| self.comment_at(access, *cell)),
                NotePart::Fill | NotePart::Frame | NotePart::Line | NotePart::Shadow => ("Shape", Item::Note(*cell, NotePart::Box)),
                NotePart::LineColour => ("LineFormat", Item::Note(*cell, NotePart::Line)),
                NotePart::Colour => ("FillFormat", Item::Note(*cell, NotePart::Fill)),
                NotePart::Characters(..) => ("TextBox", Item::Note(*cell, NotePart::Box)),
                NotePart::Font(from, count) => ("Characters", Item::Note(*cell, NotePart::Characters(from, count))),
            },

            // Sparklines.
            Item::Sparklines(place) => {
                let of = |place| Item::Sparklines(place);
                match *place {
                    SparkPlace::One(cell) | SparkPlace::Points(cell) | SparkPlace::Axes(cell) | SparkPlace::Paint(cell, SparkPart::Series) => {
                        ("SparklineGroup", of(SparkPlace::Group(cell)))
                    }
                    SparkPlace::Horizontal(cell) | SparkPlace::Vertical(cell) => ("SparkAxes", of(SparkPlace::Axes(cell))),
                    SparkPlace::Color(cell, SparkPart::Axis) => ("SparkHorizontalAxis", of(SparkPlace::Horizontal(cell))),
                    SparkPlace::Color(cell, _) => ("SparkPoints", of(SparkPlace::Points(cell))),
                    SparkPlace::Paint(cell, part) => ("SparkColor", of(SparkPlace::Color(cell, part))),
                    SparkPlace::Group(cell) => {
                        return self.with_target(target, |access, _| {
                            let reference = self.retain_range(access, &ReferenceLike::cell(cell))?;
                            Ok(AutoValue::Object(object("SparklineGroups", ObjectKey::RangeFormat(reference))))
                        });
                    }
                }
            }

            Item::QueryTables | Item::QueryTable(_) => return self.sheet_parent(target, sheet),

            // Conditional formats: the parts of a rule belong to the rule.
            Item::ConditionVisual(rule, VisualPart::Color(at)) => {
                ("ColorScaleCriterion", Item::ConditionVisual(*rule, VisualPart::Criterion(*at)))
            }
            Item::ConditionVisual(rule, VisualPart::BorderColor) => ("DataBarBorder", Item::ConditionVisual(*rule, VisualPart::BarBorder)),
            Item::ConditionVisual(rule, VisualPart::NegativeColor | VisualPart::NegativeBorder) => {
                ("NegativeBarFormat", Item::ConditionVisual(*rule, VisualPart::Negative))
            }
            Item::ConditionInterior(rule) | Item::ConditionFont(rule) | Item::ConditionBorders(rule)
            | Item::ConditionBorder(rule, _) | Item::ConditionVisual(rule, _) => {
                let class = self.read_host(target, |session, sheet, _| condition_rule_class(session, sheet, *rule))?;
                (class, Item::FormatCondition(*rule))
            }
            Item::FormatCondition(_) => return self.invoke_named(target, "AppliesTo", InvokeKind::Get, &[]),

            _ => return self.sheet_parent(target, sheet),
        };
        self.with_target(target, |_, _| Ok(report(workbook, sheet, class, owner.clone())))
    }

    /// The worksheet, dialog sheet or chart sheet the object is on.
    pub(super) fn sheet_parent(&self, target: &ObjectRef, sheet: SheetId) -> Reply {
        self.with_target(target, |_, meta| Self::project_sheet(meta, sheet))
    }
}
