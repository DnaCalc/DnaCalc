//! Object identities. An [`ObjectRef`] names what an object is; it holds no workbook state.
//! Projections wrap it, one wrapper per acquisition. Which wrappers are one object to VBA's `Is` is
//! [`ObjectKey::is_one_object`].

use crate::descriptor::InterfaceId;
use calc_func::StoredReference;
use calc_value::{CellKey, NameId, SheetId};

/// An object of the model: the interface it answers as, and what it denotes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObjectRef {
    /// The default interface (for example `_Application`, `Range`, `COMAddIns`).
    pub interface: InterfaceId,
    /// Session identity or projection handle that the interface addresses.
    pub key: ObjectKey,
}

/// A part of the look of a shape that is an object of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShapeLook {
    /// `Shape.Shadow` (`ShadowFormat`).
    Shadow,
    /// `Shape.Shadow.ForeColor` (`ColorFormat`).
    ShadowColour,
    /// `Shape.Glow` (`GlowFormat`).
    Glow,
    /// `Shape.Glow.Color` (`ColorFormat`).
    GlowColour,
    /// `Shape.SoftEdge` (`SoftEdgeFormat`).
    SoftEdge,
    /// `Shape.Reflection` (`ReflectionFormat`).
    Reflection,
    /// `Shape.Fill.BackColor` (`ColorFormat`).
    BackColour,
    /// `Shape.Fill.GradientStops`.
    Stops,
    /// One of them, counted from 1.
    Stop(u32),
    /// Its colour (`ColorFormat`).
    StopColour(u32),
    /// `Shape.PictureFormat`.
    Picture,
    /// `Shape.GroupItems` (`GroupShapes`).
    Group,
    /// `Shape.Nodes` (`ShapeNodes`).
    Nodes,
    /// One of them, counted from 1.
    Node(u32),
}

/// A part of a sparkline group that has a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SparkPart {
    Series,
    Axis,
    Negative,
    Markers,
    High,
    Low,
    First,
    Last,
}

/// A sparkline group and what is in it, by the cell of one of its sparklines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SparkPlace {
    /// `SparklineGroup`.
    Group(CellKey),
    /// The `Sparkline` in the cell.
    One(CellKey),
    /// `SparkPoints`.
    Points(CellKey),
    /// `SparkAxes`.
    Axes(CellKey),
    /// `SparkHorizontalAxis`.
    Horizontal(CellKey),
    /// `SparkVerticalAxis`.
    Vertical(CellKey),
    /// `SparkColor`: whether the part is shown, and its color.
    Color(CellKey, SparkPart),
    /// The `FormatColor` of the part.
    Paint(CellKey, SparkPart),
}

impl SparkPlace {
    /// The cell that holds the group.
    pub fn cell(self) -> CellKey {
        match self {
            Self::Group(cell) | Self::One(cell) | Self::Points(cell) | Self::Axes(cell) | Self::Horizontal(cell)
            | Self::Vertical(cell) | Self::Color(cell, _) | Self::Paint(cell, _) => cell,
        }
    }
}

/// A part of a `CellFormat`. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoughtPart {
    /// The `CellFormat`.
    Itself,
    /// Its `Font`.
    Font,
    /// Its `Interior`.
    Interior,
    /// Its `Borders`.
    Borders,
    /// One `Border`, by its `XlBordersIndex`.
    Border(i32),
}

/// A threaded comment, one of its replies by its number from 1, or all of them. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThreadPart {
    /// `CommentThreaded`.
    Comment,
    /// One of its `Replies`.
    Reply(u32),
    /// Its `Replies`.
    Replies,
}

/// The box of a note (`Comment.Shape`) or a part of it. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotePart {
    /// `Shape`.
    Box,
    /// `Shape.Fill`.
    Fill,
    /// `Shape.Fill.ForeColor`.
    Colour,
    /// `Shape.Line`.
    Line,
    /// `Shape.Line.ForeColor`.
    LineColour,
    /// `Shape.Shadow`.
    Shadow,
    /// `Shape.TextFrame`.
    Frame,
    /// `TextFrame.Characters`: the first character from zero and how many.
    Characters(u32, u32),
    /// Their `Font`.
    Font(u32, u32),
}

/// What an object denotes. Workbook objects name session identities; they are resolved again on
/// every call, so a structural edit or a closed workbook is seen, never a stale copy.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ObjectKey {
    /// The application's root object.
    Application,
    /// The workbook window the host answers WM_GETOBJECT for.
    Window,
    /// The application's Workbooks collection.
    Workbooks,
    /// An add-in of `AddIns` or `AddIns2`, by its file in full (dc-m990x).
    AddIn(String),
    /// A file of `RecentFiles`, by its path. (dc-3zb90)
    RecentFile(String),
    /// A toolbar of `Application.Toolbars`: the command bar of that name, or one of Excel's that has no name. (dc-3zb90)
    Toolbar(String),
    /// The ribbon control that an add-in of its own program passes on to a macro, as its callback got it.
    RibbonControl { id: String, tag: String },
    /// A workbook of the session, by the host's workbook identity.
    Workbook(u64),
    /// A workbook pivot cache, shared by every report that uses it.
    PivotCache {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// The cache ID in the workbook’s pivot state.
        cache: u32,
    },
    /// The Sheets/Worksheets collection of a workbook.
    Sheets(u64),
    /// The Worksheets collection of a workbook: its worksheets, not its chart or dialog sheets.
    Worksheets(u64),
    /// The Charts collection of a workbook: its chart sheets.
    Charts(u64),
    /// The DialogSheets collection of a workbook, containing its loaded dialog sheets.
    DialogSheets(u64),
    /// The macro sheets of a workbook in the language of Excel 4 (`Excel4MacroSheets`).
    MacroSheets(u64),
    /// Some sheets of a workbook chosen together, as `Worksheets(Array("A", "B"))` gives (dc-oxh8w.43).
    SheetGroup {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// The chosen sheets.
        sheets: Vec<SheetId>,
        /// The `Window.SelectedSheets` snapshot retains its slots after a tab is removed.
        selection_snapshot: bool,
    },
    /// One worksheet in an open workbook.
    Worksheet {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// Session identity of the worksheet.
        sheet: SheetId,
    },
    /// A range: a handle of the session's reference tracker (calc-fml `ReferenceTracker`), so it
    /// follows structural edits and fails typed when its cells are deleted.
    Range(StoredReference),
    /// A formatting object over a tracked range. Its interface names the formatting component.
    RangeFormat(StoredReference),
    /// The note of a cell (`Comment`): the cell it stood on when the program took it, which follows structural edits, and
    /// the note's serial number, which finds it where a sort has moved it since.
    Note {
        /// Tracked source reference.
        reference: StoredReference,
        /// The serial number of the note.
        serial: u32,
    },
    /// The interior or font of cells as they show, with their conditional formats (`Range.DisplayFormat`).
    ShownFormat(StoredReference),
    /// A `Borders` collection (edge 0) or one `Border` (an `XlBordersIndex` from 5 through 12) of a tracked range.
    RangeEdge {
        /// Tracked source reference.
        reference: StoredReference,
        /// The border index, or 0 for the whole collection.
        edge: i32,
    },
    /// One cell style (`Style`) of a workbook, by its position in the style table's named styles.
    Style {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// Position among the workbook's named cell styles.
        index: u32,
    },
    /// The borders of a cell style, or one of them (`Style.Borders`): as [`ObjectKey::Style`], with the border's index as
    /// `Range.Borders` has it, 0 for all.
    StyleEdge { workbook: u64, index: u32, edge: i32 },
    /// A window showing a workbook (`Window`): `number` is `Window.WindowNumber`, 1 until `NewWindow`
    /// (dc-oxh8w.50, dc-r4or6).
    BookWindow {
        /// The workbook identity.
        workbook: u64,
        /// The window number within the workbook.
        number: u32,
    },
    /// The `Windows` collection of a workbook: its one window. (dc-oxh8w.50)
    Windows(u64),
    /// The `Styles` collection of a workbook (dc-orxz0).
    Styles(u64),
    /// Areas owns one acquisition of the original tracked range, preserving area order.
    Areas(StoredReference),
    /// Some characters of the text of a cell (`Range.Characters`).
    Characters {
        /// Tracked source reference.
        reference: StoredReference,
        /// The first of them, from 1.
        start: u32,
        /// How many, or all that follow.
        length: Option<u32>,
    },
    /// Rows/Columns preserve the range's areas; Count uses the first area's axis length.
    RangeView {
        /// Tracked source reference for this view.
        reference: StoredReference,
        /// Whether the view exposes cells, rows or columns.
        axis: crate::geometry::RangeAxis,
        /// A grouped Selection or ActiveCell belongs to the window it came from. An explicit
        /// worksheet range can share its tracked cells without acquiring its write scope.
        selection_window: Option<u32>,
    },
    /// The defined names collection of the identified workbook.
    Names(u64),
    /// The names scoped to one worksheet (`Worksheet.Names`).
    SheetNames {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// The worksheet whose scoped names it lists.
        sheet: SheetId,
    },
    /// One defined name in an open workbook.
    Name {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// Session identity of the defined name.
        id: NameId,
    },
    /// A small part of a workbook, by what it is and where it stands in its collection (dc-jiaqa).
    BookPart {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// Which part.
        part: BookPart,
    },
    /// `Application.FindFormat` (`false`) or `ReplaceFormat` (`true`), or a part of it. (dc-3zb90)
    SoughtFormat(bool, SoughtPart),
    /// The application's WorksheetFunction object.
    WorksheetFunction,
    /// The application's MultiThreadedCalculation object.
    MultiThreadedCalculation,
    /// An object of the report layer of one worksheet (tables, charts, drawings: dc-piw0). It
    /// names a table by its part, a chart by its part (or the token of a chart still waiting for
    /// its source data), a shape by its drawing id; resolved again on every call.
    Report {
        /// Host identity of the containing workbook.
        workbook: u64,
        /// Session identity of the worksheet owning this report object.
        sheet: SheetId,
        /// Identity of the table, chart, shape or related object on the worksheet.
        item: ReportItem,
    },
    /// An object a projection owns by nature (COMAddIns, CommandBars, ribbon objects): the
    /// projection's own handle.
    Host(u64),
}

impl ObjectKey {
    /// Whether Excel has one object for what this key names, so that two routes to it give the same one and
    /// VBA's `Is` is True. The others are made anew at each call: two reads of `Range("A1")` are two objects.
    /// Measured in Excel 16.0.20625 (dc-23dqm). A kind nobody asked Excel about counts as made anew.
    pub fn is_one_object(&self) -> bool {
        match self {
            ObjectKey::Application | ObjectKey::Workbook(_) | ObjectKey::Worksheet { .. } | ObjectKey::Name { .. } => true,
            ObjectKey::Report { item, .. } => matches!(
                item,
                ReportItem::Chart(_)
                    | ReportItem::ChartSheet
                    | ReportItem::ListObject(_)
                    | ReportItem::ListColumn(..)
                    | ReportItem::Shapes
                    | ReportItem::ChartShapes(_)
                    | ReportItem::Shape(_)
            ),
            _ => false,
        }
    }
}

impl ObjectRef {
    /// Pair a descriptor interface with the identity it addresses.
    pub fn new(interface: InterfaceId, key: ObjectKey) -> ObjectRef {
        ObjectRef { interface, key }
    }
    /// What the range counts: rows for `Range.Rows` and what comes from it, else its cells.
    pub fn range_axis(&self) -> crate::geometry::RangeAxis {
        match self.key {
            ObjectKey::RangeView { axis, .. } => axis,
            _ => crate::geometry::RangeAxis::Cells,
        }
    }
    /// The member that makes each area of a range of several what the range itself counts.
    pub fn area_view(&self) -> Option<&'static str> {
        match self.range_axis() {
            crate::geometry::RangeAxis::Cells => None,
            crate::geometry::RangeAxis::Rows => Some("Rows"),
            crate::geometry::RangeAxis::Columns => Some("Columns"),
        }
    }
}

/// What a chart fill applies to. (dc-oxh8w.31)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    /// The chart area.
    Area,
    /// The plot area.
    Plot,
    /// A series, by its key (`WorkbookAutomation::series_key`: its number in the chart).
    Series(u32),
    /// One point of a series: the series' key and the point, from zero. (dc-3zb90)
    Point(u32, u32),
}

/// How far down `Format.Fill.ForeColor` a [`ReportItem::ChartPaint`] object is. (dc-oxh8w.31)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaintLevel {
    /// `Interior`.
    Interior,
    /// `Format` (`ChartFormat`).
    Format,
    /// `Format.Fill` (`FillFormat`).
    Fill,
    /// `Format.Fill.ForeColor` (`ColorFormat`).
    ForeColor,
    /// `Format.Line` (`LineFormat`). (dc-3zb90)
    Line,
    /// `Format.Line.ForeColor` (`ColorFormat`). (dc-3zb90)
    LineColor,
    /// `Format.Shadow` (`ShadowFormat`). (dc-3zb90)
    Shadow,
    /// `Format.Shadow.ForeColor` (`ColorFormat`). (dc-3zb90)
    ShadowColor,
    /// `Format.Fill.GradientStops`. (dc-3zb90)
    Stops,
}

/// A part of a chart that has a text or a look of its own. (dc-3zb90)
///
/// Axes are held by `XlAxisType` (1 category, 2 value, 3 series); 10 more is the axis of the secondary group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartElement {
    /// The chart area, whose font is that of all texts.
    Area,
    /// The title of the chart.
    Title,
    /// The legend.
    Legend,
    /// An entry of the legend, by the number the file knows it by.
    LegendEntry(u32),
    /// The line of an axis.
    Axis(u8),
    /// The labels along an axis.
    TickLabels(u8),
    /// The title of an axis.
    AxisTitle(u8),
    /// The gridlines of an axis, the minor ones where that is so.
    Gridlines(u8, bool),
    /// The data labels of a series, by its key.
    Labels(u32),
    /// The label of a point: the key of its series, and the point counted from 0.
    Label(u32, u32),
    /// A trendline of a series, by the key of that and its place, counted from 0.
    Trendline(u32, u32),
    /// The error bars of a series, by its key.
    ErrorBars(u32),
    /// The lines from the labels of a series to its points, by its key.
    LeaderLines(u32),
    /// Lines or bars that a chart group has besides its series, by the place of its plot.
    Group(GroupPart, u32),
    /// The data table under the plot.
    Table,
    /// The floor or the walls of a chart in space.
    Wall(Wall),
}

/// What a chart group draws besides its series. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupPart {
    /// The lines from the points to the axis.
    DropLines,
    /// The lines from the highest to the lowest series.
    HiLoLines,
    /// The lines that join the parts of stacked bars, or a pie with the second one.
    SeriesLines,
    /// The bars where the last series is above the first.
    UpBars,
    /// The bars where it is below.
    DownBars,
}

/// The surfaces around a chart in space. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wall {
    /// The surface it stands on.
    Floor,
    /// The wall beside it.
    Side,
    /// The wall behind it.
    Back,
    /// Both walls: `Chart.Walls`.
    Both,
}

/// Which side of a [`ChartElement`] an object is, where its interface does not tell. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementFace {
    /// The element, its `Border`, `Interior`, `Format`, `Font`, `Characters` and `TextFrame2`.
    Itself,
    /// `Format.Fill` and its `ForeColor`.
    Fill,
    /// `Format.Line` and its `ForeColor`.
    Line,
    /// `Font2.Fill` and its `ForeColor`.
    Text,
    /// `Format.Shadow`.
    Shadow,
    /// `Format.Shadow.ForeColor`.
    ShadowColor,
    /// `Characters(Start, Length)` of a part of the text, from a character on, counted from 0, and its `Font`.
    /// `Characters` without either has `u32::MAX` characters.
    Part(u32, u32),
}

/// Which fields of a PivotTable a [`ReportItem::PivotFields`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names are Excel's")]
pub enum PivotFieldSet {
    All,
    Row,
    Column,
    Page,
    Data,
    Visible,
    Hidden,
    /// `PivotTable.CalculatedFields`.
    Calculated,
}

/// Which items of a field a list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names are Excel's")]
pub enum PivotItemSet {
    All,
    Visible,
    Hidden,
    /// `PivotField.CalculatedItems`.
    Calculated,
}

/// A field of a PivotTable, by its number from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PivotFieldKey {
    /// A column of the source.
    Source(u32),
    /// A value field.
    Data(u32),
    /// Values, which stands for the value fields where there are several.
    Values,
}

/// Something in a workbook's theme. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemePlace {
    /// `OfficeTheme`.
    Theme,
    /// `ThemeColorScheme`.
    Colors,
    /// One of its `ThemeColor`s, by `MsoThemeColorSchemeIndex`.
    Color(u8),
    /// `ThemeFontScheme`.
    Fonts,
    /// The `ThemeFonts` of headings (`true`) or of text.
    Faces(bool),
    /// One of them, by `MsoFontLanguageIndex`.
    Face(bool, u8),
}

/// A part of a workbook that an [`ObjectKey::BookPart`] denotes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BookPart {
    /// `Workbook.PivotCaches`.
    PivotCaches,
    /// What `PivotCaches.Create` gives: the records to come, before a PivotTable reads them, as the program named them,
    /// the worksheet that was active, and the number of the call, since each has a cache of its own.
    PivotRecords(String, SheetId, u32),
    /// `Workbook.Connections`.
    Connections,
    /// One of them, by its number in the file: `WorkbookConnection`, `TextConnection`.
    Connection(u32),
    /// A frozen pane of a window, by the window's number and its own (`Window.Panes(1)`).
    FrozenPane(u32, u8),
    /// `Workbook.CustomViews`.
    CustomViews,
    /// One of them, by its identity. (dc-yw6b7)
    CustomView(String),
    /// `Workbook.TableStyles`.
    TableStyles,
    /// One of them, by its name.
    TableStyle(String),
    /// `TableStyle.TableStyleElements`, by the style's name. (dc-3zb90)
    StyleElements(String),
    /// One of them, by its `XlTableStyleElementType` number, or a part of its format.
    StyleElement(String, u8, StylePart),
    /// `Workbook.Theme` or something in it. (dc-3zb90)
    Theme(ThemePlace),
    /// `BuiltinDocumentProperties` (`false`) or `CustomDocumentProperties`.
    Properties(bool),
    /// One of them, by its place from zero.
    Property(bool, u32),
    /// `Workbook.CustomXMLParts` or something in it (dc-3zb90).
    Xml(XmlPlace),
    /// `Workbook.SlicerCaches` or something in it. (dc-3zb90)
    Slicers(SlicerPlace),
    /// A list of that class with nothing in it, since DNA Calc makes none of what it would hold. (dc-3zb90)
    Nothing(&'static str),
    /// `Workbook.IconSets`.
    IconSets,
    /// One of them, by its `XlIconSet` number.
    IconSet(u8),
    /// One of its icons: the set, and the icon counted from one.
    Icon(u8, u8),
    /// `Workbook.PublishObjects`.
    AllPublished,
    /// One of them, by a number of its own.
    Published(u32),
    /// `Workbook.WebOptions`.
    WebOptions,
    /// `Workbook.VBProject` or something in it, or `Application.VBE`. (dc-oxh8w.41)
    Code(CodePlace),
    /// `Workbook.Queries`. (dc-3zb90)
    Queries,
    /// One of them, by a number of its own, because its name can change while a macro holds it.
    Query(u32),
}

/// What a `TableStyleElement` holds. (dc-3zb90)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StylePart {
    Itself,
    Interior,
    Font,
    Borders,
    /// One of the borders, by its `XlBordersIndex`.
    Border(i32),
}

/// The macros of a workbook as macros see them (the library VBIDE). A module goes by a number of its own, because its name
/// can change while a macro holds it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CodePlace {
    /// `Application.VBE`.
    Editor,
    /// `VBE.VBProjects`.
    Projects,
    /// `Workbook.VBProject`.
    Project,
    /// `VBProject.VBComponents`.
    Components,
    /// A `VBComponent`.
    Component(u32),
    /// Its `CodeModule`.
    Module(u32),
    /// Its `Properties`.
    Properties(u32),
    /// One of them, by its name.
    Property(u32, String),
    /// The `Designer` of a UserForm.
    Design(u32),
    /// A control or a page on it, by the number that the design gives it.
    Control(u32, u32),
    /// The `Controls` of the form (`None`), or of a frame or page on it.
    Controls(u32, Option<u32>),
    /// The font of the form or of a control.
    DesignFont(u32, Option<u32>),
    /// The `Pages` or `Tabs` of a control.
    Tabs(u32, u32),
    /// A tab of a TabStrip, counted from 0.
    Tab(u32, u32, u32),
    /// `VBProject.References`.
    References,
    /// One of them, by its name.
    Reference(String),
    /// `VBE.CodePanes`.
    Panes,
    /// The `CodePane` of a module.
    Pane(u32),
    /// `VBE.Windows`.
    Windows,
    /// `VBE.Addins`.
    Tools,
    /// The editor's window, or that of a module.
    Window(Option<u32>),
    /// The window in which a UserForm is designed.
    DesignWindow(u32),
    /// The windows docked in the editor's window (`None`) or in a module's.
    LinkedWindows(Option<u32>),
    /// `VBE.Events`.
    Events,
    /// `Events.ReferencesEvents` of a project.
    ReferencesEvents,
    /// `Events.CommandBarEvents` of the control with this token. It is of no workbook.
    BarEvents(u64),
}

/// `SlicerCaches` and the objects in it. A cache goes by its name, and an item by its value: `None` is the empty cells'.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SlicerPlace {
    /// `Workbook.SlicerCaches`.
    Caches,
    /// A `SlicerCache`.
    Cache(String),
    /// Its `SlicerItems`, or only those that are chosen.
    Items(String, bool),
    /// A `SlicerItem`.
    Item(String, Option<String>),
    /// The `Slicers` of a cache.
    OfCache(String),
    /// The `Slicers` of the table with that number.
    OfTable(u32),
    /// The `Slicers` of the PivotTable with that part.
    OfPivot(String),
    /// The `SlicerPivotTables` of a cache.
    PivotTables(String),
    /// A `Slicer`, by its name.
    Slicer(String),
}

/// A part of a color scale, data bar or icon set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VisualPart {
    /// `ColorScaleCriteria` or `IconCriteria`.
    Criteria,
    /// One of them, from zero.
    Criterion(u8),
    /// The color of a color scale's criterion, from zero.
    Color(u8),
    /// The color of a data bar.
    BarColor,
    /// The shortest (`false`) or longest bar.
    BarPoint(bool),
    /// The line around a data bar.
    BarBorder,
    /// The color of that line.
    BorderColor,
    /// The color of a data bar's axis.
    AxisColor,
    /// How a data bar shows values below zero.
    Negative,
    /// The color of the bars below zero.
    NegativeColor,
    /// The color of the line around them.
    NegativeBorder,
}

/// The kinds of Forms control, each with a collection of its own on `Worksheet` (`Buttons`, `CheckBoxes`, …).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names are Excel's")]
pub enum ControlClass {
    Button,
    CheckBox,
    DropDown,
    GroupBox,
    Label,
    ListBox,
    OptionButton,
    ScrollBar,
    Spinner,
}

/// An object of the custom XML items of a workbook. An item is named by its ID, a node by its number in the item's tree,
/// which it keeps also after it is taken out.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum XmlPlace {
    /// Every item, or those whose document element is in the namespace (`SelectByNamespace`).
    Parts(Option<String>),
    /// One item.
    Part(String),
    /// Some of its nodes, as they were found.
    Nodes(String, Vec<u32>),
    /// One node.
    Node(String, u32),
    /// The prefixes its XPath expressions may use.
    Prefixes(String),
    /// One of them, from zero.
    Prefix(String, u32),
}

/// Whose sort an [`ReportItem::Sort`] is.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SortPlace {
    /// `Worksheet.Sort`.
    Sheet,
    /// `Worksheet.AutoFilter.Sort`.
    Filter,
    /// `ListObject.Sort`, of the table with that part.
    Table(String),
}

/// A part of a text: its place in UTF-16 units, and what it counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextPart {
    pub start: u32,
    pub length: u32,
    pub unit: TextUnit,
}

/// What a range of text is made of for `Count` and `Item`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextUnit {
    /// It counts itself.
    Whole,
    Characters,
    Paragraphs,
    Runs,
}

/// Which report object of a worksheet an [`ObjectKey::Report`] denotes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReportItem {
    /// The notes of the sheet. (dc-jiaqa)
    Comments,
    /// The threaded comments of the sheet. (dc-3zb90)
    Threads,
    /// The threaded comment of that cell, or a part of it.
    Thread(CellKey, ThreadPart),
    /// The box of the note in that cell, or a part of it. (dc-3zb90)
    Note(CellKey, NotePart),
    /// The color of the sheet's tab.
    Tab,
    /// How the sheet's rows and columns are grouped.
    Outline,
    /// What the sheet's protection allows.
    Protection,
    /// The ranges of the sheet that people may change while it is protected. (dc-3zb90)
    EditRanges,
    /// One of them, by its title.
    EditRange(String),
    /// The hyperlinks of the sheet.
    Hyperlinks,
    /// The filter of the worksheet, or of the table with that part.
    AutoFilter(Option<String>),
    /// The filters of that filter's columns.
    Filters(Option<String>),
    /// The filter of one column, counted from zero.
    Filter(Option<String>, u32),
    /// How the workbook's window with that number shows the sheet (`Window.SheetViews`).
    View(u32),
    /// The `Sort` object of the worksheet, its filter or a table.
    Sort(SortPlace),
    /// The sort keys a program collects there.
    SortFields(SortPlace),
    /// One of them, by its number.
    SortField(SortPlace, u64),
    /// The query tables of the worksheet.
    QueryTables,
    /// The custom properties of the sheet. (dc-3zb90)
    CustomProperties,
    /// One of them, from zero.
    CustomProperty(u32),
    /// One of `QueryTables`, by its number while the workbook is open.
    QueryTable(u32),
    /// A sparkline group, held by the cell of one of its sparklines, or a part of it. (dc-3zb90)
    Sparklines(SparkPlace),
    /// The worksheet’s pivot table collection.
    PivotTables,
    /// A pivot table, identified by its part.
    PivotTable(String),
    /// Some of its fields (`PivotFields`, `RowFields`, `DataFields`).
    PivotFields(String, PivotFieldSet),
    /// One of its fields.
    PivotField(String, PivotFieldKey),
    /// The items of the source field with that number.
    /// All items of a field, or only those that show or that do not.
    PivotItems(String, u32, PivotItemSet),
    /// One of them, by its number in the cache, which it keeps when it moves. `None` is "(All)", which a report filter shows.
    PivotItem(String, u32, Option<u32>),
    /// `Range.PivotCell`: what the cell is in its PivotTable. (dc-3zb90)
    PivotCell(String, CellKey),
    /// Its `RowItems`, or its `ColumnItems` (`true`).
    PivotItemList(String, CellKey, bool),
    /// The line of the rows, or of the columns (`true`), that the cell is on: its place from zero, or `None` for the line
    /// with the names of the fields.
    PivotLine(String, bool, Option<u32>),
    /// The filters by labels, dates and values of the source field with that number.
    PivotFilters(String, u32),
    /// One of them, by its number in the table.
    PivotFilter(String, u32, u32),
    /// The worksheet's table collection.
    ListObjects,
    /// A table, by its table part.
    ListObject(String),
    /// Columns collection of the table identified by its part.
    ListColumns(String),
    /// One column of a table: the table part and the column's `Table::column_key`, which it keeps when others come or go.
    ListColumn(String, u32),
    /// Rows collection of the table identified by its part.
    ListRows(String),
    /// A data row of a table: the table part and the row's cells, which follow edits of the sheet as a range does.
    ListRow(String, StoredReference),
    /// The worksheet's embedded chart collection.
    ChartObjects,
    /// A chart frame, by chart part.
    ChartObject(String),
    /// The chart within a frame, identified by chart part or pending chart token.
    Chart(String),
    /// The page setup of a chart on a worksheet, by chart part. (dc-3zb90)
    ChartPage(String),
    /// A chart sheet retained from the workbook whose plot could not be loaded.
    ChartSheet,
    /// The title of the chart identified by chart part or pending chart token.
    ChartTitle(String),
    /// The series of a chart, by chart part.
    SeriesCollection(String),
    /// All series of a chart including filtered ones (`Chart.FullSeriesCollection`, dc-oxh8w.3), by chart part.
    FullSeriesCollection(String),
    /// One series of a chart (chart part, and the series' key: its number in the chart, which stays when it moves to
    /// another plot).
    Series(String, u32),
    /// The chart groups of a chart, those of the named kind or all (`Chart.ChartGroups`, `Chart.ColumnGroups`). (dc-3zb90)
    ChartGroups(String, Option<&'static str>),
    /// One chart group, or one of its lines and bars, which the interface tells (chart part, plot). (dc-3zb90)
    ChartGroup(String, u32),
    /// The points of a series (chart part, series' key). (dc-3zb90)
    Points(String, u32),
    /// One point (chart part, series' key, zero-based point). (dc-3zb90)
    Point(String, u32, u32),
    /// The trendlines of a series (chart part, series' key). (dc-3zb90)
    Trendlines(String, u32),
    /// One trendline (chart part, series' key, zero-based place). (dc-3zb90)
    Trendline(String, u32, u32),
    /// The error bars of a series (chart part, series' key). (dc-3zb90)
    ErrorBars(String, u32),
    /// The interior (fill) of one series (chart part, series' key). (dc-oxh8w.19)
    SeriesInterior(String, u32),
    /// The data labels of one series (chart part, series' key). (dc-oxh8w.18)
    DataLabels(String, u32),
    /// The label of one point of a series (chart part, series' key, zero-based point). (dc-oxh8w.29)
    DataLabel(String, u32, u32),
    /// The chart area of a chart (chart part). (dc-oxh8w.31)
    ChartArea(String),
    /// The plot area of a chart (chart part). (dc-oxh8w.31)
    PlotArea(String),
    /// The `Border` of the chart area (`false`) or the plot area (`true`) of a chart (chart part). (dc-oxh8w.61)
    ChartBorder(String, bool),
    /// The outline of a series (dc-oxh8w.67): the chart part and the series' key.
    SeriesBorder(String, u32),
    /// The `Interior`, `Format`, `Format.Fill` or `Format.Fill.ForeColor` of the chart area, the plot area or a series.
    /// (dc-oxh8w.31)
    ChartPaint(String, Paint, PaintLevel),
    /// One axis of a chart: chart part and `XlAxisType` (1 category, 2 value). (dc-oxh8w.11)
    Axis(String, u8),
    /// A part of a chart (chart part, which one, and the side of it). (dc-3zb90)
    ChartElement(String, ChartElement, ElementFace),
    /// One entry of a legend (chart part, the number the file gives it). (dc-3zb90)
    LegendEntry(String, u32),
    /// The title of one axis (chart part, axis type). (dc-oxh8w.12)
    AxisTitle(String, u8),
    /// The tick labels of one axis (chart part, axis type). (dc-oxh8w.12)
    TickLabels(String, u8),
    /// A chart as a member of `Shapes` (`Shapes.AddChart2`, `Shapes(n)`), by chart part.
    ChartShape(String),
    /// The worksheet's shapes collection.
    Shapes,
    /// The shapes that lie in a chart, by chart part. (dc-3zb90)
    ChartShapes(String),
    /// The hyperlink of the shape with that drawing ID.
    ShapeLink(u32),
    /// A worksheet shape identified by its drawing ID.
    Shape(u32),
    /// A Forms control as a member of the worksheet drawing collection, by shape ID.
    FormControl(u32),
    /// The worksheet's Forms controls of one kind (`Worksheet.Buttons`).
    Controls(ControlClass),
    /// Several members of `Shapes` at once (`Shapes.Range`, `Selection.ShapeRange`).
    ShapeRange(Vec<ReportItem>),
    /// What a member of several shapes gives for all of them (`Shapes.Range(...).Fill.ForeColor`): the shapes, and the
    /// members from a shape to it.
    ShapeRangePart(Vec<ReportItem>, Vec<String>),
    /// The colour of the text of the shape with that drawing ID (`Font2.Fill`).
    ShapeTextColour(u32, Option<TextPart>),
    /// A part of the text of the shape with that drawing ID (`TextRange2.Characters(1, 3)`), its font or its paragraphs.
    ShapeTextPart(u32, TextPart),
    /// A freeform being built (`Shapes.BuildFreeform`), by its number, and the drawing it is for.
    Freeform(u32, Box<ReportItem>),
    /// A cell of the worksheet that Watch Window follows, by its row and column. (dc-3zb90)
    Watch(u32, u32),
    /// The worksheet's scenarios, and one of them by its serial number, since its name can change.
    Scenarios,
    Scenario(u32),
    /// The worksheet's collection of ActiveX controls and embedded objects.
    OleObjects,
    /// An ActiveX control or embedded object of the worksheet, by its name.
    OleObject(String),
    /// The same for a control that an add-in put on the sheet, by the number of its shape: its name can change.
    PlacedControl(u32),
    /// The text frame of the shape identified by its drawing ID.
    TextFrame2(u32),
    /// The text range of the shape identified by its drawing ID.
    TextRange2(u32),
    /// The fill settings of the shape identified by its drawing ID.
    FillFormat(u32),
    /// The line settings of the shape identified by its drawing ID.
    LineFormat(u32),
    /// The connector settings of the shape identified by its drawing ID.
    ConnectorFormat(u32),
    /// The adjust values of the shape identified by its drawing ID.
    Adjustments(u32),
    /// A `ColorFormat` of a shape's fill (`false`) or line (`true`).
    ColorFormat(u32, bool),
    /// A part of the look of the shape with that drawing ID. (dc-3zb90)
    ShapeLook(u32, ShapeLook),
    /// The worksheet's `PageSetup` (dc-oxh8w.8).
    PageSetup,
    /// The `Pages` collection of the worksheet's `PageSetup` (dc-oxh8w.45).
    Pages,
    /// `PageSetup.FirstPage` (`true`) or `EvenPage` (`false`). (dc-3zb90)
    HeaderPage(bool),
    /// One of the six header and footer texts of that page, counted from zero.
    HeaderText(bool, u8),
    /// The picture of one of the six header and footer sections: of the first (`true`) or even pages, or of the ordinary
    /// ones (`None`).
    HeaderPicture(Option<bool>, u8),
    /// One page, identified by its one-based position in the worksheet's print plan.
    Page(u32),
    /// The worksheet's `HPageBreaks` (`true`) or `VPageBreaks` (`false`) collection.
    PageBreaks(bool),
    /// One conditional-format rule of the worksheet (`FormatCondition`): the serial number of the rule, since rules before
    /// it can go.
    /// (dc-tqcvu)
    FormatCondition(u32),
    /// The `Interior` of the `FormatCondition` with that number. (dc-tqcvu)
    ConditionInterior(u32),
    /// The `Font` of the `FormatCondition` with that number. (dc-tqcvu)
    ConditionFont(u32),
    /// The `Borders` collection of the `FormatCondition` with that number. (dc-jupjv)
    ConditionBorders(u32),
    /// One `Border` edge of the `FormatCondition` with that number (`XlBordersIndex`). (dc-jupjv)
    ConditionBorder(u32, i32),
    /// A part of the color scale, data bar or icon set of the rule with that number. (dc-jiaqa)
    ConditionVisual(u32, VisualPart),
    /// One page break: horizontal (`true`) or vertical, and the row or column after the break.
    PageBreak(bool, u32),
}

impl ReportItem {
    /// The part of the chart that this is, or belongs to.
    pub fn chart_part(&self) -> Option<&str> {
        match self {
            Self::ChartObject(part)
            | Self::Chart(part)
            | Self::ChartPage(part)
            | Self::ChartTitle(part)
            | Self::ChartShape(part)
            | Self::ChartShapes(part)
            | Self::SeriesCollection(part)
            | Self::FullSeriesCollection(part)
            | Self::Series(part, _)
            | Self::DataLabels(part, _)
            | Self::DataLabel(part, ..)
            | Self::ChartGroups(part, _)
            | Self::ChartGroup(part, _)
            | Self::Points(part, _)
            | Self::Point(part, ..)
            | Self::Trendlines(part, _)
            | Self::Trendline(part, ..)
            | Self::ErrorBars(part, _)
            | Self::ChartArea(part)
            | Self::PlotArea(part)
            | Self::ChartPaint(part, ..)
            | Self::ChartBorder(part, _)
            | Self::SeriesInterior(part, _)
            | Self::SeriesBorder(part, _)
            | Self::Axis(part, _)
            | Self::AxisTitle(part, _)
            | Self::TickLabels(part, _)
            | Self::ChartElement(part, ..)
            | Self::LegendEntry(part, _) => Some(part),
            _ => None,
        }
    }
    /// [`Self::chart_part`], to put another in its place.
    pub fn chart_part_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::ChartObject(part)
            | Self::Chart(part)
            | Self::ChartPage(part)
            | Self::ChartTitle(part)
            | Self::ChartShape(part)
            | Self::ChartShapes(part)
            | Self::SeriesCollection(part)
            | Self::FullSeriesCollection(part)
            | Self::Series(part, _)
            | Self::DataLabels(part, _)
            | Self::DataLabel(part, ..)
            | Self::ChartGroups(part, _)
            | Self::ChartGroup(part, _)
            | Self::Points(part, _)
            | Self::Point(part, ..)
            | Self::Trendlines(part, _)
            | Self::Trendline(part, ..)
            | Self::ErrorBars(part, _)
            | Self::ChartArea(part)
            | Self::PlotArea(part)
            | Self::ChartPaint(part, ..)
            | Self::ChartBorder(part, _)
            | Self::SeriesInterior(part, _)
            | Self::SeriesBorder(part, _)
            | Self::Axis(part, _)
            | Self::AxisTitle(part, _)
            | Self::TickLabels(part, _)
            | Self::ChartElement(part, ..)
            | Self::LegendEntry(part, _) => Some(part),
            _ => None,
        }
    }
}
