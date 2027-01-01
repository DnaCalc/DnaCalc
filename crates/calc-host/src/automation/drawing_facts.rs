//! What ordinary macros ask of drawing objects beyond `report_draw.rs` (dc-zjsg): the text and font of a shape, its macro,
//! its place in the drawing order, several shapes at once, Forms controls (`Shapes.AddFormControl`, `Worksheet.Buttons`
//! and the other old collections) and a selected shape. A Forms control and a shape have the same handlers under each of
//! the interfaces Excel gives them; the object's interface says which member set the macro sees.

use super::report::{report, text_arg};
use super::report_draw::{Side, number};
use super::shape_looks::{style_fill, text_colour};
use super::*;
use crate::{CellEdit, ControlUse, Points, SessionCommand, ShapeChange, ShapeOrder, WorkbookCommand};
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{ChartAnchor, ControlFont, ControlList, ControlLook, DrawnObject, FormControl, Shape, ShapeBody, ShapeColour, ShapeFit, ShapeKind};
use calc_object_model::{ControlClass, Handler, ReportItem};

const SHAPES: &str = "dc-zjsg";
const EMU: f64 = 12_700.0;

/// The old drawing classes a macro gets from `Buttons`, `Selection` and the like. Each has the common members.
pub(super) const DRAWING_CLASSES: [&str; 18] = [
    "Button", "CheckBox", "OptionButton", "DropDown", "ListBox", "Label", "GroupBox", "ScrollBar", "Spinner", "Rectangle", "TextBox",
    "Picture", "GroupObject", "Oval", "Line", "Arc", "Drawing", "ChartObject",
];

/// `Shapes.AddShape`: MsoAutoShapeType, the DrawingML preset and the words the name of the new shape begins with, each as
/// Excel 16.0.20625 answered (138 gives an error). They are the names of Office before 2016.
/// Two numbers may make the same preset: `AutoShapeType` gives the first.
pub(super) const AUTO_SHAPES: &[(i64, &str, &str)] = &[
    (1, "rect", "Rectangle"),
    (2, "parallelogram", "Parallelogram"),
    (3, "trapezoid", "Trapezoid"),
    (4, "diamond", "Diamond"),
    (5, "roundRect", "Rounded Rectangle"),
    (6, "octagon", "Octagon"),
    (7, "triangle", "Isosceles Triangle"),
    (8, "rtTriangle", "Right Triangle"),
    (9, "ellipse", "Oval"),
    (10, "hexagon", "Hexagon"),
    (11, "plus", "Cross"),
    (12, "pentagon", "Regular Pentagon"),
    (13, "can", "Can"),
    (14, "cube", "Cube"),
    (15, "bevel", "Bevel"),
    (16, "foldedCorner", "Folded Corner"),
    (17, "smileyFace", "Smiley Face"),
    (18, "donut", "Donut"),
    (19, "noSmoking", "\"No\" Symbol"),
    (20, "blockArc", "Block Arc"),
    (21, "heart", "Heart"),
    (22, "lightningBolt", "Lightning Bolt"),
    (23, "sun", "Sun"),
    (24, "moon", "Moon"),
    (25, "arc", "Arc"),
    (26, "bracketPair", "Double Bracket"),
    (27, "bracePair", "Double Brace"),
    (28, "plaque", "Plaque"),
    (29, "leftBracket", "Left Bracket"),
    (30, "rightBracket", "Right Bracket"),
    (31, "leftBrace", "Left Brace"),
    (32, "rightBrace", "Right Brace"),
    (33, "rightArrow", "Right Arrow"),
    (34, "leftArrow", "Left Arrow"),
    (35, "upArrow", "Up Arrow"),
    (36, "downArrow", "Down Arrow"),
    (37, "leftRightArrow", "Left-Right Arrow"),
    (38, "upDownArrow", "Up-Down Arrow"),
    (39, "quadArrow", "Quad Arrow"),
    (40, "leftRightUpArrow", "Left-Right-Up Arrow"),
    (41, "bentArrow", "Bent Arrow"),
    (42, "uturnArrow", "U-Turn Arrow"),
    (43, "leftUpArrow", "Left-Up Arrow"),
    (44, "bentUpArrow", "Bent-Up Arrow"),
    (45, "curvedRightArrow", "Curved Right Arrow"),
    (46, "curvedLeftArrow", "Curved Left Arrow"),
    (47, "curvedUpArrow", "Curved Up Arrow"),
    (48, "curvedDownArrow", "Curved Down Arrow"),
    (49, "stripedRightArrow", "Striped Right Arrow"),
    (50, "notchedRightArrow", "Notched Right Arrow"),
    (51, "homePlate", "Pentagon"),
    (52, "chevron", "Chevron"),
    (53, "rightArrowCallout", "Right Arrow Callout"),
    (54, "leftArrowCallout", "Left Arrow Callout"),
    (55, "upArrowCallout", "Up Arrow Callout"),
    (56, "downArrowCallout", "Down Arrow Callout"),
    (57, "leftRightArrowCallout", "Left-Right Arrow Callout"),
    (58, "upDownArrowCallout", "Up-Down Arrow Callout"),
    (59, "quadArrowCallout", "Quad Arrow Callout"),
    (60, "circularArrow", "Circular Arrow"),
    (61, "flowChartProcess", "Flowchart: Process"),
    (62, "flowChartAlternateProcess", "Flowchart: Alternate Process"),
    (63, "flowChartDecision", "Flowchart: Decision"),
    (64, "flowChartInputOutput", "Flowchart: Data"),
    (65, "flowChartPredefinedProcess", "Flowchart: Predefined Process"),
    (66, "flowChartInternalStorage", "Flowchart: Internal Storage"),
    (67, "flowChartDocument", "Flowchart: Document"),
    (68, "flowChartMultidocument", "Flowchart: Multidocument"),
    (69, "flowChartTerminator", "Flowchart: Terminator"),
    (70, "flowChartPreparation", "Flowchart: Preparation"),
    (71, "flowChartManualInput", "Flowchart: Manual Input"),
    (72, "flowChartManualOperation", "Flowchart: Manual Operation"),
    (73, "flowChartConnector", "Flowchart: Connector"),
    (74, "flowChartOffpageConnector", "Flowchart: Off-page Connector"),
    (75, "flowChartPunchedCard", "Flowchart: Card"),
    (76, "flowChartPunchedTape", "Flowchart: Punched Tape"),
    (77, "flowChartSummingJunction", "Flowchart: Summing Junction"),
    (78, "flowChartOr", "Flowchart: Or"),
    (79, "flowChartCollate", "Flowchart: Collate"),
    (80, "flowChartSort", "Flowchart: Sort"),
    (81, "flowChartExtract", "Flowchart: Extract"),
    (82, "flowChartMerge", "Flowchart: Merge"),
    (83, "flowChartOnlineStorage", "Flowchart: Stored Data"),
    (84, "flowChartDelay", "Flowchart: Delay"),
    (85, "flowChartMagneticTape", "Flowchart: Sequential Access Storage"),
    (86, "flowChartMagneticDisk", "Flowchart: Magnetic Disk"),
    (87, "flowChartMagneticDrum", "Flowchart: Direct Access Storage"),
    (88, "flowChartDisplay", "Flowchart: Display"),
    (89, "irregularSeal1", "Explosion 1"),
    (90, "irregularSeal2", "Explosion 2"),
    (91, "star4", "4-Point Star"),
    (92, "star5", "5-Point Star"),
    (93, "star8", "8-Point Star"),
    (94, "star16", "16-Point Star"),
    (95, "star24", "24-Point Star"),
    (96, "star32", "32-Point Star"),
    (97, "ribbon2", "Up Ribbon"),
    (98, "ribbon", "Down Ribbon"),
    (99, "ellipseRibbon2", "Curved Up Ribbon"),
    (100, "ellipseRibbon", "Curved Down Ribbon"),
    (101, "verticalScroll", "Vertical Scroll"),
    (102, "horizontalScroll", "Horizontal Scroll"),
    (103, "wave", "Wave"),
    (104, "doubleWave", "Double Wave"),
    (105, "wedgeRectCallout", "Rectangular Callout"),
    (106, "wedgeRoundRectCallout", "Rounded Rectangular Callout"),
    (107, "wedgeEllipseCallout", "Oval Callout"),
    (108, "cloudCallout", "Cloud Callout"),
    (109, "borderCallout1", "Line Callout 1"),
    (110, "borderCallout1", "Line Callout 1"),
    (111, "borderCallout2", "Line Callout 2"),
    (112, "borderCallout3", "Line Callout 3"),
    (113, "callout1", "Line Callout 1 (No Border)"),
    (114, "accentCallout1", "Line Callout 1 (Accent Bar)"),
    (115, "accentCallout2", "Line Callout 2 (Accent Bar)"),
    (116, "accentCallout3", "Line Callout 3 (Accent Bar)"),
    (117, "callout1", "Line Callout 1 (No Border)"),
    (118, "callout1", "Line Callout 1 (No Border)"),
    (119, "callout2", "Line Callout 2 (No Border)"),
    (120, "callout3", "Line Callout 3 (No Border)"),
    (121, "borderCallout1", "Line Callout 1"),
    (122, "accentBorderCallout1", "Line Callout 1 (Border and Accent Bar)"),
    (123, "accentBorderCallout2", "Line Callout 2 (Border and Accent Bar)"),
    (124, "accentBorderCallout3", "Line Callout 3 (Border and Accent Bar)"),
    (125, "actionButtonBlank", "Action Button: Custom"),
    (126, "actionButtonHome", "Action Button: Home"),
    (127, "actionButtonHelp", "Action Button: Help"),
    (128, "actionButtonInformation", "Action Button: Information"),
    (129, "actionButtonBackPrevious", "Action Button: Back or Previous"),
    (130, "actionButtonForwardNext", "Action Button: Forward or Next"),
    (131, "actionButtonBeginning", "Action Button: Beginning"),
    (132, "actionButtonEnd", "Action Button: End"),
    (133, "actionButtonReturn", "Action Button: Return"),
    (134, "actionButtonDocument", "Action Button: Document"),
    (135, "actionButtonSound", "Action Button: Sound"),
    (136, "actionButtonMovie", "Action Button: Movie"),
    (137, "wedgeRoundRectCallout", "Rounded Rectangular Callout"),
    (139, "flowChartOfflineStorage", ""),
    (140, "leftRightRibbon", "Shape"),
    (141, "diagStripe", "Diagonal Stripe"),
    (142, "pie", "Pie"),
    (143, "nonIsoscelesTrapezoid", "Shape"),
    (144, "decagon", "Decagon"),
    (145, "heptagon", "Heptagon"),
    (146, "dodecagon", "Dodecagon"),
    (147, "star6", "6-Point Star"),
    (148, "star7", "7-Point Star"),
    (149, "star10", "10-Point Star"),
    (150, "star12", "12-Point Star"),
    (151, "round1Rect", "Round Single Corner Rectangle"),
    (152, "round2SameRect", "Round Same Side Corner Rectangle"),
    (153, "round2DiagRect", "Round Diagonal Corner Rectangle"),
    (154, "snipRoundRect", "Snip and Round Single Corner Rectangle"),
    (155, "snip1Rect", "Snip Single Corner Rectangle"),
    (156, "snip2SameRect", "Snip Same Side Corner Rectangle"),
    (157, "snip2DiagRect", "Snip Diagonal Corner Rectangle"),
    (158, "frame", "Frame"),
    (159, "halfFrame", "Half Frame"),
    (160, "teardrop", "Teardrop"),
    (161, "chord", "Chord"),
    (162, "corner", "L-Shape"),
    (163, "mathPlus", "Plus"),
    (164, "mathMinus", "Minus"),
    (165, "mathMultiply", "Multiply"),
    (166, "mathDivide", "Division"),
    (167, "mathEqual", "Equal"),
    (168, "mathNotEqual", "Not Equal"),
    (169, "cornerTabs", ""),
    (170, "squareTabs", ""),
    (171, "plaqueTabs", ""),
    (172, "gear6", "Shape"),
    (173, "gear9", "Shape"),
    (174, "funnel", "Shape"),
    (175, "pieWedge", "Pie"),
    (176, "leftCircularArrow", "Shape"),
    (177, "leftRightCircularArrow", "Shape"),
    (178, "swooshArrow", "Shape"),
    (179, "cloud", "Cloud"),
    (180, "chartX", ""),
    (181, "chartStar", ""),
    (182, "chartPlus", ""),
    (183, "lineInv", "Straight Connector"),
];

/// The words that begin the name of a shape that a person draws, where Office since 2016 has another name than a macro
/// gets.
const DRAWN_NAMES: &[(&str, &str)] = &[
    ("roundRect", "Rectangle: Rounded Corners"),
    ("can", "Cylinder"),
    ("bevel", "Rectangle: Beveled"),
    ("foldedCorner", "Rectangle: Folded Corner"),
    ("donut", "Circle: Hollow"),
    ("rightArrow", "Arrow: Right"),
    ("leftArrow", "Arrow: Left"),
    ("upArrow", "Arrow: Up"),
    ("downArrow", "Arrow: Down"),
    ("leftRightArrow", "Arrow: Left-Right"),
    ("upDownArrow", "Arrow: Up-Down"),
    ("homePlate", "Arrow: Pentagon"),
    ("chevron", "Arrow: Chevron"),
    ("star4", "Star: 4 Points"),
    ("star5", "Star: 5 Points"),
    ("star8", "Star: 8 Points"),
    ("wedgeRectCallout", "Speech Bubble: Rectangle"),
    ("wedgeRoundRectCallout", "Speech Bubble: Rectangle with Corners Rounded"),
    ("wedgeEllipseCallout", "Speech Bubble: Oval"),
    ("cloudCallout", "Thought Bubble: Cloud"),
    ("borderCallout1", "Callout: Line"),
];

/// The words Excel begins the name of a new shape with.
pub(crate) fn auto_shape_name(preset: &str) -> &'static str {
    let drawn = DRAWN_NAMES.iter().find(|(held, _)| *held == preset).map(|(_, name)| *name);
    drawn.or_else(|| AUTO_SHAPES.iter().find(|(_, held, _)| *held == preset).map(|(_, _, name)| *name)).unwrap_or("Rectangle")
}

/// The name that a shape has when a macro has made another kind of it, where `name` is one that Excel gave it as `was`.
pub(crate) fn name_of_kind(name: &str, was: Option<&str>, preset: &str) -> Option<String> {
    let words = |preset: &str| AUTO_SHAPES.iter().find(|(_, held, _)| *held == preset).map(|(_, _, name)| *name);
    let was = match was {
        Some(was) => [Some(auto_shape_name(was)), words(was)],
        None => [Some("Freeform"), None],
    };
    let number = was.into_iter().flatten().find_map(|words| name.strip_prefix(words)?.strip_prefix(' '))?;
    let given = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    Some(format!("{} {number}", words(preset)?)).filter(|_| given)
}

/// The class, the kind the file states and the first words of the name of each Forms control, by its XlFormControl number.
fn control_class(number: i64) -> Option<(ControlClass, &'static str, &'static str)> {
    Some(match number {
        0 => (ControlClass::Button, "Button", "Button"),
        1 => (ControlClass::CheckBox, "CheckBox", "Check Box"),
        2 => (ControlClass::DropDown, "Drop", "Drop Down"),
        4 => (ControlClass::GroupBox, "GBox", "Group Box"),
        5 => (ControlClass::Label, "Label", "Label"),
        6 => (ControlClass::ListBox, "List", "List Box"),
        7 => (ControlClass::OptionButton, "Radio", "Option Button"),
        8 => (ControlClass::ScrollBar, "Scroll", "Scroll Bar"),
        9 => (ControlClass::Spinner, "Spin", "Spinner"),
        _ => return None,
    })
}

fn class_number(class: ControlClass) -> i64 {
    match class {
        ControlClass::Button => 0,
        ControlClass::CheckBox => 1,
        ControlClass::DropDown => 2,
        ControlClass::GroupBox => 4,
        ControlClass::Label => 5,
        ControlClass::ListBox => 6,
        ControlClass::OptionButton => 7,
        ControlClass::ScrollBar => 8,
        ControlClass::Spinner => 9,
    }
}

/// The interface of one control of a class.
fn class_interface(class: ControlClass) -> &'static str {
    match class {
        ControlClass::Button => "Button",
        ControlClass::CheckBox => "CheckBox",
        ControlClass::DropDown => "DropDown",
        ControlClass::GroupBox => "GroupBox",
        ControlClass::Label => "Label",
        ControlClass::ListBox => "ListBox",
        ControlClass::OptionButton => "OptionButton",
        ControlClass::ScrollBar => "ScrollBar",
        ControlClass::Spinner => "Spinner",
    }
}

/// The collections of `Worksheet` with the interface each gives.
pub(super) const COLLECTIONS: [(&str, ControlClass); 9] = [
    ("Buttons", ControlClass::Button),
    ("CheckBoxes", ControlClass::CheckBox),
    ("DropDowns", ControlClass::DropDown),
    ("GroupBoxes", ControlClass::GroupBox),
    ("Labels", ControlClass::Label),
    ("ListBoxes", ControlClass::ListBox),
    ("OptionButtons", ControlClass::OptionButton),
    ("ScrollBars", ControlClass::ScrollBar),
    ("Spinners", ControlClass::Spinner),
];

fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

pub(super) fn out_of_range() -> AutoError {
    AutoError::excel(-2147024809, "The specified value is out of range.")
}

pub(super) fn tri(on: bool) -> AutoValue {
    AutoValue::I4(if on { -1 } else { 0 })
}

pub(super) fn truth(value: &AutoValue) -> Result<bool, AutoError> {
    match value {
        AutoValue::Bool(on) => Ok(*on),
        other => Ok(number(other)? != 0.0),
    }
}

fn one<'a>(call: &'a Call<'_>) -> Result<&'a AutoValue, AutoError> {
    match call.args.as_slice() {
        [value] => Ok(value),
        _ => Err(geometry::bad_count()),
    }
}

/// A name alone stays as it is given (Excel 16.0.20625); the file states it as `[0]!Name`, a macro of this workbook,
/// and so is one that names this workbook. `None` for an empty name.
fn stored_macro(name: &str, book: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let (Some(home), own) = calc_doc_model::split_macro(name) else { return Some(name.to_owned()) };
    let home = home.strip_prefix('\'').and_then(|home| home.strip_suffix('\'')).map_or_else(|| home.to_owned(), |home| home.replace("''", "'"));
    Some(match home.eq_ignore_ascii_case(book) {
        true => format!("[0]!{own}"),
        false => qualified_macro(&home, own),
    })
}

/// `Book1!Name`, or `'Sales 2026.xlsm'!Name` where the workbook's name needs the quotes.
fn qualified_macro(book: &str, name: &str) -> String {
    match book.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '[' | ']')) {
        true => format!("{book}!{name}"),
        false => format!("'{}'!{name}", book.replace('\'', "''")),
    }
}

/// The macro as `OnAction` gives it: with the name of the workbook it belongs to.
pub(super) fn shown_macro(stored: Option<&str>, book: &str) -> String {
    match stored {
        None => String::new(),
        Some(name) => name.strip_prefix("[0]!").map_or_else(|| name.to_owned(), |own| qualified_macro(book, own)),
    }
}

/// The kind of drawing object a handler was called on.
enum Drawn {
    Shape(u32),
    Control(u32),
    Chart(String),
}

impl HostRuntime {
    /// A person selected these drawing objects of the sheet, so that `Selection` and `ActiveChart` are what they see. A chart is
    /// open by then, as after a click in Excel: its area is the selection.
    pub fn select_objects(&self, session: &mut HostSession, workbook: u64, sheet: SheetId, names: &[String]) {
        let mut found: Vec<_> = names.iter().filter_map(|name| WorkbookAutomation::drawing_named(session, sheet, name)).collect();
        let (class, item) = match found.len() {
            0 => return,
            1 => found.remove(0),
            _ => ("DrawingObjects", ReportItem::ShapeRange(found.into_iter().map(|(_, item)| match item {
                ReportItem::ChartArea(part) => ReportItem::ChartShape(part),
                item => item,
            }).collect())),
        };
        session.set_selected_chart(match &item {
            ReportItem::ChartArea(part) => Some((sheet, part.clone())),
            _ => None,
        });
        if let AutoValue::Object(chosen) = report(workbook, sheet, class, item) {
            *self.app.selected_drawing.borrow_mut() = Some((workbook, sheet, chosen));
        }
        session.notify_active_chart(None, false);
    }

    /// A person went back to the cells.
    pub fn select_no_object(&self, session: &mut HostSession) {
        session.set_selected_chart(None);
        self.app.selected_drawing.borrow_mut().take();
        session.notify_active_chart(None, false);
    }

    /// The names of the drawing objects that are selected on the sheet in front, by a person or a macro.
    pub fn selected_objects(&self, session: &HostSession, workbook: u64) -> Option<(SheetId, Vec<String>)> {
        if let Some((sheet, part)) = session.selected_chart() {
            return Some((sheet, vec![WorkbookAutomation::name_of_drawing(session, sheet, &ReportItem::ChartShape(part))?]));
        }
        let ObjectKey::Report { sheet, item, .. } = WorkbookAutomation::chosen_drawing(self, session, workbook)?.key else { return None };
        let items = match item {
            ReportItem::ShapeRange(items) => items,
            item => vec![item],
        };
        let names = items.iter().map(|item| WorkbookAutomation::name_of_drawing(session, sheet, item)).collect::<Option<Vec<_>>>()?;
        (!names.is_empty()).then_some((sheet, names))
    }
}

impl WorkbookAutomation {
    pub(super) fn register_drawing_facts(handlers: &mut Handlers<Self>) {
        let descriptor = Descriptor::get();
        let mut on = |interface: &str, member: &str, kind: InvokeKind, handler: Handler<Self>| {
            let described = descriptor.id(interface).is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, kind).is_some());
            if described {
                handlers.on(interface, member, kind, handler);
            }
        };

        for class in DRAWING_CLASSES.into_iter().filter(|class| *class != "ChartObject") {
            for (member, side) in [("Left", Side::Left), ("Top", Side::Top), ("Width", Side::Width), ("Height", Side::Height)] {
                let get: Handler<Self> = match side {
                    Side::Left => |m, t, c| m.drawing_side(t, c, Side::Left),
                    Side::Top => |m, t, c| m.drawing_side(t, c, Side::Top),
                    Side::Width => |m, t, c| m.drawing_side(t, c, Side::Width),
                    Side::Height => |m, t, c| m.drawing_side(t, c, Side::Height),
                };
                on(class, member, Get, get);
                on(class, member, Put, |m, t, c| m.forward_to_shape(t, c));
            }
            on(class, "Name", Get, Self::shape_name);
            on(class, "Name", Put, Self::shape_put_name);
            on(class, "Visible", Get, |m, t, c| Ok(AutoValue::Bool(truth(&m.shape_visible(t, c)?)?)));
            on(class, "Visible", Put, Self::shape_put_visible);
            on(class, "TopLeftCell", Get, Self::shape_top_left_cell);
            on(class, "ZOrder", Get, Self::shape_z_order_position);
            on(class, "Delete", Method, Self::shape_delete);
            on(class, "ShapeRange", Get, |m, t, c| {
                no_args(c)?;
                let (workbook, sheet, item) = Self::report_key(t)?;
                m.read_host(t, |_, _, _| Ok(()))?;
                Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(vec![item])))
            });
            for member in ["Caption", "Text"] {
                on(class, member, Get, Self::drawing_text);
                on(class, member, Put, Self::drawing_put_text);
            }
            on(class, "Characters", Get, Self::drawing_characters);
            if matches!(class, "Rectangle" | "TextBox" | "Oval") {
                on(class, "Formula", Get, |m, t, c| {
                    no_args(c)?;
                    let id = Self::shape_only(t)?;
                    m.read_host(t, |session, sheet, _| {
                        let link = session.host().shape_text_link(sheet, &Self::shape_of(session, sheet, id)?);
                        // As Excel 16.0.20729 gives it: without the equals sign, and with a blank behind it.
                        Ok(AutoValue::text(&link.map(|link| format!("{link} ")).unwrap_or_default()))
                    })
                });
                on(class, "Formula", Put, |m, t, c| {
                    let id = Self::shape_only(t)?;
                    let text = text_arg(one(c)?)?;
                    let refused = |_| AutoError::excel(1004, format!("Unable to set the Formula property of the {} class", super::ownership::class_name(t)));
                    let link = if text.is_empty() { None } else { Some(m.linked_cell(&text).map_err(refused)?.0) };
                    m.shape_command(t, c, ShapeChange::TextLink { id, link })
                });
            }
            on(class, "Font", Get, |m, t, c| m.drawing_part(t, c, "Font"));
            on(class, "Display3DShading", Get, |m, t, c| {
                no_args(c)?;
                let id = m.control_only(t)?;
                m.read_host(t, |session, sheet, _| Ok(AutoValue::Bool(!Self::control_of(session, sheet, id)?.flat)))
            });
            on(class, "Display3DShading", Put, |m, t, c| {
                let (id, on) = (m.control_only(t)?, truth(one(c)?)?);
                m.change_control(t, c, id, |control| {
                    control.flat = !on;
                    Ok(())
                })
            });
            on(class, "Index", Get, |m, t, c| {
                no_args(c)?;
                let id = m.control_only(t)?;
                m.read_host(t, |session, sheet, _| {
                    let controls = session.host().model().definitions().controls(sheet);
                    let kind = &Self::control_of(session, sheet, id)?.kind;
                    let at = controls.iter().filter(|control| control.kind == *kind).position(|control| control.id == id);
                    Ok(AutoValue::I4(at.ok_or_else(gone)? as i32 + 1))
                })
            });
            for member in ["HorizontalAlignment", "VerticalAlignment"] {
                on(class, member, Get, Self::frame_alignment);
                on(class, member, Put, Self::frame_put_alignment);
            }
            for member in ["BringToFront", "SendToBack"] {
                on(class, member, Method, |m, t, c| {
                    no_args(c)?;
                    m.order(t, c, if c.member.name == "BringToFront" { ShapeOrder::Front } else { ShapeOrder::Back })
                });
            }
        }
        for class in DRAWING_CLASSES.into_iter().chain(["Shape"]) {
            on(class, "BottomRightCell", Get, Self::shape_bottom_right_cell);
            on(class, "OnAction", Get, Self::drawing_macro);
            on(class, "OnAction", Put, Self::drawing_put_macro);
            on(class, "Placement", Get, Self::drawing_placement);
            on(class, "Placement", Put, Self::drawing_put_placement);
            // A cell's shape has no `PrintObject`; the older classes have.
            for member in ["Locked", "PrintObject"].into_iter().take(if class == "Shape" { 1 } else { 2 }) {
                on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let lock = c.member.name == "Locked";
                    match Self::drawn(t)? {
                        Drawn::Shape(id) => m.read_host(t, |session, sheet, _| {
                            let shape = Self::shape_of(session, sheet, id)?;
                            Ok(AutoValue::Bool(if lock { shape.locked } else { shape.prints }))
                        }),
                        Drawn::Chart(_) => m.real_chart(t, |chart| AutoValue::Bool(if lock { chart.locked } else { chart.prints })),
                        Drawn::Control(id) => m.read_host(t, |session, sheet, _| {
                            let control = Self::control_of(session, sheet, id)?;
                            Ok(AutoValue::Bool(if lock { control.locked } else { control.prints }))
                        }),
                    }
                });
                on(class, member, Put, |m, t, c| {
                    let on = truth(one(c)?)?;
                    let lock = c.member.name == "Locked";
                    match Self::drawn(t)? {
                        Drawn::Shape(id) => m.shape_command(t, c, ShapeChange::Follows { id, locked: lock.then_some(on), prints: (!lock).then_some(on), text: None }),
                        Drawn::Chart(_) => m.change_chart(t, c, |chart| {
                            *(if lock { &mut chart.locked } else { &mut chart.prints }) = on;
                            Ok(())
                        }),
                        Drawn::Control(id) => m.change_control(t, c, id, |control| {
                            *(if lock { &mut control.locked } else { &mut control.prints }) = on;
                            Ok(())
                        }),
                    }
                });
            }
            if matches!(class, "Rectangle" | "TextBox" | "Oval" | "Arc" | "Drawing") {
                on(class, "LockedText", Get, |m, t, c| {
                    no_args(c)?;
                    let Drawn::Shape(id) = Self::drawn(t)? else { return Err(gone()) };
                    m.read_host(t, |session, sheet, _| Ok(AutoValue::Bool(Self::shape_of(session, sheet, id)?.locks_text)))
                });
                on(class, "LockedText", Put, |m, t, c| {
                    let text = truth(one(c)?)?;
                    let Drawn::Shape(id) = Self::drawn(t)? else { return Err(gone()) };
                    m.shape_command(t, c, ShapeChange::Follows { id, locked: None, prints: None, text: Some(text) })
                });
            }
            if class != "ChartObject" {
                on(class, "Select", Method, Self::drawing_select);
            }
        }
        on("ChartObject", "TopLeftCell", Get, |m, t, c| {
            let (workbook, sheet, _) = Self::report_key(t)?;
            let AutoValue::Object(shape) = report(workbook, sheet, "Shape", ReportItem::ChartShape(Self::chart_token(t)?)) else { return Err(gone()) };
            m.shape_top_left_cell(&shape, c)
        });

        // Shape.
        on("Shape", "HasChart", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |_, _, item| Ok(tri(matches!(item, ReportItem::ChartShape(_)))))
        });
        on("Shape", "ZOrder", Method, |m, t, c| {
            // MsoZOrderCmd.
            let order = match geometry::integer(one(c)?)? {
                0 => ShapeOrder::Front,
                1 => ShapeOrder::Back,
                2 => ShapeOrder::Forward,
                3 => ShapeOrder::Backward,
                _ => return Err(out_of_range()),
            };
            m.order(t, c, order)
        });
        on("Shape", "AlternativeText", Get, |m, t, c| {
            no_args(c)?;
            let text = match Self::drawn(t)? {
                Drawn::Shape(id) => m.read_host(t, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.description))?,
                Drawn::Control(id) => m.read_host(t, |session, sheet, _| {
                    let control = Self::control_of(session, sheet, id)?;
                    // A check box without one is told by its caption (Excel 16.0.20729).
                    Ok(control.description.clone().or_else(|| control.caption.clone().filter(|_| control.kind == "CheckBox")))
                })?,
                Drawn::Chart(_) => m.real_chart(t, |chart| chart.description.clone())?,
            };
            Ok(AutoValue::text(text.as_deref().unwrap_or_default()))
        });
        on("Shape", "AlternativeText", Put, |m, t, c| {
            let text = Some(text_arg(one(c)?)?).filter(|text| !text.is_empty());
            match Self::drawn(t)? {
                Drawn::Shape(id) => m.shape_command(t, c, ShapeChange::Description { id, text }),
                Drawn::Control(id) => m.change_control(t, c, id, |control| {
                    control.description.clone_from(&text);
                    Ok(())
                }),
                Drawn::Chart(_) => m.change_chart(t, c, |chart| {
                    chart.description.clone_from(&text);
                    Ok(())
                }),
            }
        });
        on("Shape", "Rotation", Get, |m, t, c| {
            no_args(c)?;
            let id = Self::shape_only(t)?;
            m.read_host(t, |session, sheet, _| Ok(AutoValue::R4(Self::shape_of(session, sheet, id)?.rotation as f32 / 60_000.0)))
        });
        for (member, kind) in [("Rotation", Put), ("IncrementRotation", Method)] {
            on("Shape", member, kind, |m, t, c| {
                let (id, by) = (Self::shape_only(t)?, number(one(c)?)?);
                let from = if c.member.name == "Rotation" { 0 } else { m.read_host(t, |s, sheet, _| Ok(Self::shape_of(s, sheet, id)?.rotation))? };
                let rotation = (from + (by * 60_000.0).round() as i64).rem_euclid(21_600_000);
                m.shape_command(t, c, ShapeChange::Rotate { id, rotation })
            });
        }
        on("Shape", "Flip", Method, |m, t, c| {
            let (id, horizontal) = (Self::shape_only(t)?, match geometry::integer(one(c)?)? {
                0 => true,
                1 => false,
                _ => return Err(out_of_range()),
            });
            m.shape_command(t, c, ShapeChange::Flip { id, horizontal })
        });
        for member in ["IncrementLeft", "IncrementTop"] {
            on("Shape", member, Method, |m, t, c| {
                let by = number(one(c)?)?;
                let side = &c.member.name["Increment".len()..];
                let now = number(&m.invoke_named(t, side, Get, &[])?)?;
                m.invoke_named(t, side, Put, &[AutoValue::R4((now + by) as f32)])
            });
        }
        on("Shape", "Duplicate", Method, |m, t, c| {
            no_args(c)?;
            let id = Self::shape_only(t)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let new = m.read_host(t, |session, sheet, _| {
                Self::shape_of(session, sheet, id)?;
                Self::next_beside(session, sheet, id)
            })?;
            // Ctrl+D's step (docs/design/front-end).
            m.shape_command(t, c, ShapeChange::Duplicate { id, dx: Points::new(12.0), dy: Points::new(12.0) })?;
            // Declared as a `ShapeRange`, and yet a `Shape` (Excel 16.0.20729).
            Ok(report(workbook, sheet, "Shape", ReportItem::Shape(new)))
        });
        on("Shape", "Ungroup", Method, |m, t, c| {
            no_args(c)?;
            let id = Self::shape_only(t)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let children = m.read_host(t, |session, sheet, _| {
                let group = Self::shape_of(session, sheet, id)?;
                if group.kind != ShapeKind::Group {
                    return Err(AutoError::excel(-2147024891, "This member can only be accessed for a group."));
                }
                Ok(group.children.iter().map(|child| ReportItem::Shape(child.id)).collect::<Vec<_>>())
            })?;
            m.shape_command(t, c, ShapeChange::Ungroup { id })?;
            Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(children)))
        });
        on("Shape", "LockAspectRatio", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, item| {
                Ok(tri(match item {
                    ReportItem::Shape(id) => Self::shape_of(session, sheet, *id)?.lock_aspect,
                    // A control keeps its proportions when it is told to, and never says so (Excel 16.0.20729).
                    _ => false,
                }))
            })
        });
        on("Shape", "LockAspectRatio", Put, |m, t, c| {
            let on = truth(one(c)?)?;
            if !matches!(Self::drawn(t)?, Drawn::Control(_)) && truth(&m.invoke_named(t, "LockAspectRatio", Get, &[])?)? == on {
                return Ok(AutoValue::Empty);
            }
            if let Drawn::Control(id) = Self::drawn(t)? {
                return m.change_control(t, c, id, |control| {
                    control.lock_aspect = on;
                    Ok(())
                });
            }
            let id = Self::shape_only(t)?;
            m.shape_command(t, c, ShapeChange::LockAspect { id, on })
        });
        for member in ["ScaleWidth", "ScaleHeight"] {
            on("Shape", member, Method, |m, t, c| {
                let factor = number(c.arg(0))?;
                let (side, corner) = if c.member.name == "ScaleWidth" { ("Width", "Left") } else { ("Height", "Top") };
                let now = number(&m.invoke_named(t, side, Get, &[])?)?;
                let whole = if truth(c.arg(1))? { m.original_size(t)?[usize::from(side == "Height")] } else { now };
                // MsoScaleFrom: the corner, the middle or the far corner stays where it is.
                let share = match c.arg(2) {
                    AutoValue::Missing => 0.0,
                    from => match geometry::integer(from)? { 0 => 0.0, 1 => 0.5, 2 => 1.0, _ => return Err(out_of_range()) },
                };
                let at = number(&m.invoke_named(t, corner, Get, &[])?)?;
                // A control's other side stays, also where it keeps its proportions (Excel 16.0.20729).
                let kept = match Self::drawn(t)? {
                    Drawn::Control(id) => m.read_host(t, |session, sheet, _| Ok(Self::control_of(session, sheet, id)?.lock_aspect))?,
                    _ => false,
                };
                if kept {
                    m.invoke_named(t, "LockAspectRatio", Put, &[AutoValue::Bool(false)])?;
                }
                m.invoke_named(t, side, Put, &[AutoValue::R4((whole * factor) as f32)])?;
                if kept {
                    m.invoke_named(t, "LockAspectRatio", Put, &[AutoValue::Bool(true)])?;
                }
                if share > 0.0 {
                    let then = number(&m.invoke_named(t, side, Get, &[])?)?;
                    m.invoke_named(t, corner, Put, &[AutoValue::R4((at + (now - then) * share) as f32)])?;
                }
                Ok(AutoValue::Empty)
            });
        }
        on("Shape", "TextFrame", Get, |m, t, c| {
            if let Drawn::Chart(_) = Self::drawn(t)? {
                return Err(AutoError::not_modelled("Shape.TextFrame of a chart", SHAPES));
            }
            m.drawing_part(t, c, "TextFrame")
        });
        on("Shape", "ControlFormat", Get, |m, t, c| {
            m.control_only(t)?;
            m.drawing_part(t, c, "ControlFormat")
        });
        // `TextEffect`: the shape's text as the older WordArt members see it. DNA Calc does not keep whether the
        // text is bent, so `PresetShape` stays refused.
        on("Shape", "TextEffect", Get, |m, t, c| m.drawing_part(t, c, "TextEffectFormat"));
        for member in ["Text", "FontName", "FontSize", "FontBold", "FontItalic"] {
            for kind in [Get, Put] {
                on("TextEffectFormat", member, kind, |m, t, c| {
                    let text = m.text_of_effect(t)?;
                    let (object, member) = match c.member.name.as_str() {
                        "Text" => (text, "Text"),
                        font => {
                            let AutoValue::Object(own) = m.invoke_named(&text, "Font", Get, &[])? else { return Err(gone()) };
                            (own, font.trim_start_matches("Font"))
                        }
                    };
                    m.invoke_named(&object, member, c.member.invoke, &c.args)
                });
            }
        }
        for kind in [Get, Put] {
            on("TextEffectFormat", "Alignment", kind, |m, t, c| {
                // `MsoTextEffectAlignment` and the `MsoParagraphAlignment` of the paragraphs have the same first three.
                if c.member.invoke == Put && !matches!(geometry::integer(one(c)?)?, 1..=3) {
                    return Err(AutoError::not_modelled(c.label(), SHAPES));
                }
                let AutoValue::Object(paragraphs) = m.invoke_named(&m.text_of_effect(t)?, "ParagraphFormat", Get, &[])? else { return Err(gone()) };
                m.invoke_named(&paragraphs, "Alignment", c.member.invoke, &c.args)
            });
        }
        on("TextEffectFormat", "Tracking", Get, |m, t, c| no_args(c).and_then(|()| m.text_of_effect(t)).map(|_| AutoValue::R4(1.0)));
        for member in ["KernedPairs", "NormalizedHeight", "RotatedChars"] {
            on("TextEffectFormat", member, Get, |m, t, c| no_args(c).and_then(|()| m.text_of_effect(t)).map(|_| AutoValue::I4(0)));
        }
        on("TextEffectFormat", "PresetTextEffect", Get, |m, t, c| no_args(c).and_then(|()| m.text_of_effect(t)).map(|_| AutoValue::I4(-2)));
        // TextFrame and its Characters; TextFrame2 with TextRange2, Font2 and ParagraphFormat2.
        on("TextFrame", "Characters", Method, Self::drawing_characters);
        for frame in ["TextFrame", "TextFrame2"] {
            for member in ["MarginLeft", "MarginTop", "MarginRight", "MarginBottom"] {
                on(frame, member, Get, |m, t, c| {
                    no_args(c)?;
                    m.shape_body(t, |_, body| {
                        let (held, otherwise) = match c.member.name.as_str() {
                            "MarginLeft" => (body.left_inset, 91_440),
                            "MarginRight" => (body.right_inset, 91_440),
                            "MarginTop" => (body.top_inset, 45_720),
                            _ => (body.bottom_inset, 45_720),
                        };
                        Ok(AutoValue::R4((held.unwrap_or(otherwise) as f64 / EMU) as f32))
                    })
                });
                on(frame, member, Put, |m, t, c| {
                    let points = number(one(c)?)?;
                    if !(0.0..=1584.0).contains(&points) {
                        return Err(out_of_range());
                    }
                    let held = Some((points * EMU).round() as i64);
                    m.change_body(t, c, |_, body| {
                        match c.member.name.as_str() {
                            "MarginLeft" => body.left_inset = held,
                            "MarginRight" => body.right_inset = held,
                            "MarginTop" => body.top_inset = held,
                            _ => body.bottom_inset = held,
                        }
                        Ok(())
                    })
                });
            }
            on(frame, "Orientation", Get, |m, t, c| {
                no_args(c)?;
                if let Drawn::Control(id) = Self::drawn(t)? {
                    return m.read_host(t, |session, sheet, _| Self::control_of(session, sheet, id).map(|_| AutoValue::I4(1)));
                }
                m.shape_body(t, |_, _| Ok(AutoValue::I4(1)))
            });
            // msoAutoSizeNone, msoAutoSizeShapeToFitText and msoAutoSizeTextToFitShape; the older frame knows the first two.
            on(frame, "AutoSize", Get, |m, t, c| {
                no_args(c)?;
                if let Drawn::Control(id) = Self::drawn(t)? {
                    return m.read_host(t, |session, sheet, _| Self::control_of(session, sheet, id).map(|_| AutoValue::Bool(false)));
                }
                let older = t.interface == Descriptor::get().id("TextFrame").unwrap_or(t.interface);
                m.shape_body(t, |shape, body| Ok(match body.fit {
                    ShapeFit::Shape if older && shape.kind == ShapeKind::Shape && shape.text.is_none() => return Err(AutoError::excel(1004, "")),
                    fit if older => AutoValue::Bool(fit == ShapeFit::Shape),
                    ShapeFit::None => AutoValue::I4(0),
                    ShapeFit::Shape => AutoValue::I4(1),
                    ShapeFit::Text => AutoValue::I4(2),
                }))
            });
            on(frame, "AutoSize", Put, |m, t, c| {
                let older = t.interface == Descriptor::get().id("TextFrame").unwrap_or(t.interface);
                let fit = if older {
                    if truth(one(c)?)? { ShapeFit::Shape } else { ShapeFit::None }
                } else {
                    match geometry::integer(one(c)?)? {
                        0 => ShapeFit::None,
                        1 => ShapeFit::Shape,
                        2 => ShapeFit::Text,
                        _ => return Err(out_of_range()),
                    }
                };
                if let Drawn::Control(id) = Self::drawn(t)? {
                    if fit != ShapeFit::None {
                        return Err(AutoError::not_modelled(format!("{} of a control that fits the text", c.label()), SHAPES));
                    }
                    return m.read_host(t, |session, sheet, _| Self::control_of(session, sheet, id).map(|_| AutoValue::Empty));
                }
                m.change_body(t, c, |_, body| {
                    // The older frame also stops breaking the lines, and breaks them again (Excel 16.0.20729).
                    if older && (fit == ShapeFit::Shape || fit != body.fit) {
                        body.wrap = Some(if fit == ShapeFit::Shape { "none" } else { "square" }.into());
                    }
                    body.fit = fit;
                    Ok(())
                })
            });
        }
        on("TextFrame", "AutoMargins", Get, |m, t, c| {
            no_args(c)?;
            m.shape_body(t, |_, body| {
                Ok(AutoValue::Bool([body.left_inset, body.top_inset, body.right_inset, body.bottom_inset].iter().all(Option::is_none)))
            })
        });
        on("TextFrame", "AutoMargins", Put, |m, t, c| {
            let usual = truth(one(c)?)?;
            m.change_body(t, c, |_, body| {
                if usual {
                    (body.left_inset, body.top_inset, body.right_inset, body.bottom_inset) = (None, None, None, None);
                }
                Ok(())
            })
        });
        for member in ["HorizontalAlignment", "VerticalAlignment"] {
            on("TextFrame", member, Get, Self::frame_alignment);
            on("TextFrame", member, Put, Self::frame_put_alignment);
        }
        on("TextFrame2", "HasText", Get, |m, t, c| {
            no_args(c)?;
            m.shape_body(t, |shape, _| Ok(tri(shape.text.as_ref().is_some_and(|text| text.iter().any(|line| !line.is_empty())))))
        });
        on("TextFrame2", "DeleteText", Method, |m, t, c| {
            no_args(c)?;
            m.shape_command(t, c, ShapeChange::Text { id: Self::shape_only(t)?, text: String::new() })
        });
        on("TextFrame2", "VerticalAnchor", Get, |m, t, c| {
            no_args(c)?;
            m.shape_body(t, |_, body| Ok(AutoValue::I4(match body.anchor.as_deref() { Some("ctr") => 3, Some("b") => 4, _ => 1 })))
        });
        on("TextFrame2", "VerticalAnchor", Put, |m, t, c| {
            let anchor = match geometry::integer(one(c)?)? { 1 => "t", 3 => "ctr", 4 => "b", _ => return Err(out_of_range()) };
            m.change_body(t, c, |_, body| {
                body.anchor = Some(anchor.to_owned());
                Ok(())
            })
        });
        on("TextFrame2", "HorizontalAnchor", Get, |m, t, c| {
            no_args(c)?;
            m.shape_body(t, |_, body| Ok(AutoValue::I4(if body.anchor_centre { 2 } else { 1 })))
        });
        on("TextFrame2", "HorizontalAnchor", Put, |m, t, c| {
            let centre = match geometry::integer(one(c)?)? { 1 => false, 2 => true, _ => return Err(out_of_range()) };
            m.change_body(t, c, |_, body| {
                body.anchor_centre = centre;
                Ok(())
            })
        });
        on("TextFrame2", "WordWrap", Get, |m, t, c| {
            no_args(c)?;
            m.shape_body(t, |_, body| Ok(tri(body.wrap.as_deref() != Some("none"))))
        });
        on("TextFrame2", "WordWrap", Put, |m, t, c| {
            let wrap = if truth(one(c)?)? { "square" } else { "none" };
            m.change_body(t, c, |_, body| {
                body.wrap = Some(wrap.to_owned());
                Ok(())
            })
        });
        on("TextRange2", "Font", Get, |m, t, c| m.drawing_part(t, c, "Font2"));
        on("TextRange2", "ParagraphFormat", Get, |m, t, c| m.drawing_part(t, c, "ParagraphFormat2"));
        // In a shape Excel has no fields of charts.
        on("TextRange2", "InsertChartField", Method, |_, _, c| Err(AutoError::not_modelled(c.label(), "dc-3zb90")));
        for member in ["Bold", "Italic", "Size", "Name", "UnderlineStyle"] {
            on("Font2", member, Get, Self::drawing_font_get);
            on("Font2", member, Put, Self::drawing_font_put);
        }
        on("Font2", "Fill", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            m.shape_body(t, |shape, _| Ok(report(workbook, sheet, "FillFormat", ReportItem::ShapeTextColour(shape.id, Self::part_of_text(t)))))
        });

        // FillFormat and LineFormat.
        on("FillFormat", "Visible", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, item| match item {
                ReportItem::FillFormat(id) => Ok(tri(super::shape_looks::filled(&Self::shape_of(session, sheet, *id)?))),
                _ => Ok(tri(true)),
            })
        });
        on("FillFormat", "Visible", Put, |m, t, c| {
            let on = truth(one(c)?)?;
            let (_, _, item) = Self::report_key(t)?;
            let ReportItem::FillFormat(id) = item else {
                return if on { Ok(AutoValue::Empty) } else { Err(AutoError::not_modelled("FillFormat.Visible = msoFalse of text or of a chart", SHAPES)) };
            };
            let (filled, styled) = m.read_host(t, |session, sheet, _| {
                let shape = Self::shape_of(session, sheet, id)?;
                Ok((super::shape_looks::filled(&shape), shape.style.as_ref().is_none_or(|style| style.fill.index != 0)))
            })?;
            let none = calc_doc_model::ShapeFill::None;
            let fill = match (on, !filled) {
                (true, true) if styled => calc_doc_model::ShapeFill::Style,
                (true, true) => calc_doc_model::ShapeFill::Solid(calc_doc_model::ShapeColour::Scheme("lt1".into())),
                (false, false) => none,
                _ => return Ok(AutoValue::Empty),
            };
            m.shape_command(t, c, ShapeChange::Fill { id, fill })
        });
        on("FillFormat", "Solid", Method, |m, t, c| {
            no_args(c)?;
            let (_, _, item) = Self::report_key(t)?;
            let ReportItem::FillFormat(id) = item else { return Ok(AutoValue::Empty) };
            let fill = m.read_host(t, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.fill))?;
            let colour = match fill {
                calc_doc_model::ShapeFill::Style | calc_doc_model::ShapeFill::Solid(_) => return Ok(AutoValue::Empty),
                calc_doc_model::ShapeFill::Gradient(held) => held.stops.first().map(|(_, colour)| colour.clone()),
                calc_doc_model::ShapeFill::Pattern(held) => Some(held.foreground.unwrap_or(ShapeColour::Rgb(0))),
                calc_doc_model::ShapeFill::Picture(_) => Some(ShapeColour::Rgb(0xffffff)),
                _ => None,
            };
            let colour = colour.ok_or_else(|| AutoError::not_modelled("FillFormat.Solid of a picture or no fill", SHAPES))?;
            m.shape_command(t, c, ShapeChange::Fill { id, fill: calc_doc_model::ShapeFill::Solid(colour) })
        });
        on("FillFormat", "Transparency", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, item| {
                let ReportItem::FillFormat(id) = item else { return Ok(AutoValue::R4(0.0)) };
                let shape = Self::shape_of(session, sheet, *id)?;
                if !super::shape_looks::filled(&shape) {
                    return Ok(AutoValue::R4(1.0));
                }
                Ok(AutoValue::R4(match shape.fill {
                    calc_doc_model::ShapeFill::Solid(colour) => transparency(&colour) as f32,
                    _ => 0.0,
                }))
            })
        });
        on("FillFormat", "Transparency", Put, |m, t, c| {
            let clear = number(one(c)?)?;
            if !(0.0..=1.0).contains(&clear) {
                return Err(out_of_range());
            }
            let (_, _, item) = Self::report_key(t)?;
            let ReportItem::FillFormat(id) = item else {
                return if clear == 0.0 { Ok(AutoValue::Empty) } else { Err(AutoError::not_modelled("FillFormat.Transparency of text or of a chart", SHAPES)) };
            };
            let fill = m.read_host(t, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.fill))?;
            match fill {
                calc_doc_model::ShapeFill::Solid(colour) => {
                    m.shape_command(t, c, ShapeChange::Fill { id, fill: calc_doc_model::ShapeFill::Solid(with_transparency(colour, clear)) })
                }
                _ if clear == 0.0 => Ok(AutoValue::Empty),
                calc_doc_model::ShapeFill::Style => {
                    let colour = m.read_host(t, |session, sheet, _| Ok(style_fill(&Self::shape_of(session, sheet, id)?)))?;
                    m.shape_command(t, c, ShapeChange::Fill { id, fill: calc_doc_model::ShapeFill::Solid(with_transparency(colour, clear)) })
                }
                _ => Err(AutoError::not_modelled("FillFormat.Transparency of a fill that is not one stated colour", SHAPES)),
            }
        });
        on("LineFormat", "DashStyle", Get, |m, t, c| {
            if Self::chart_paint_of(t).is_some() {
                return m.chart_line_get(t, c);
            }
            no_args(c)?;
            m.look_read(t, |shape| {
                let line = &shape.line;
                if line.hidden && line.dash.is_none() {
                    return Ok(AutoValue::I4(-2));
                }
                let dash = line.dash.as_deref().unwrap_or("solid");
                DASHES.iter().find(|(_, name)| *name == dash).map(|(number, _)| AutoValue::I4(*number))
                    .ok_or_else(|| AutoError::not_modelled(format!("LineFormat.DashStyle {dash}"), SHAPES))
            })
        });
        on("LineFormat", "DashStyle", Put, |m, t, c| {
            if Self::chart_paint_of(t).is_some() {
                return m.chart_line_put(t, c);
            }
            let asked = geometry::integer(one(c)?)?;
            let dash = DASHES.iter().find(|(number, _)| i64::from(*number) == asked).ok_or_else(out_of_range)?.1;
            m.change_line(t, c, |line| line.dash = Some(dash.to_owned()))
        });
        for member in ["BeginArrowheadStyle", "EndArrowheadStyle"] {
            on("LineFormat", member, Get, |m, t, c| {
                no_args(c)?;
                m.read_host(t, |session, sheet, _| {
                    let line = Self::shape_of(session, sheet, Self::shape_id_of(t)?)?.line;
                    let end = if c.member.name.starts_with("Begin") { line.head } else { line.tail };
                    let kind = end.map_or("none".to_owned(), |end| end.kind);
                    Ok(AutoValue::I4(ARROWS.iter().find(|(_, name)| *name == kind).map_or(1, |(number, _)| *number)))
                })
            });
            on("LineFormat", member, Put, |m, t, c| {
                let asked = geometry::integer(one(c)?)?;
                let kind = ARROWS.iter().find(|(number, _)| i64::from(*number) == asked).ok_or_else(out_of_range)?.1;
                m.change_line(t, c, |line| {
                    let end = if c.member.name.starts_with("Begin") { &mut line.head } else { &mut line.tail };
                    let held = end.take().unwrap_or_default();
                    *end = Some(calc_doc_model::LineEnd { kind: kind.to_owned(), ..held });
                })
            });
        }

        // Several shapes at once.
        on("Shapes", "Range", Get, |m, t, c| {
            let (workbook, sheet, _) = Self::report_key(t)?;
            let asked: Vec<AutoValue> = match one(c)? {
                AutoValue::Array(array) => array.values.iter().cloned().collect(),
                other => vec![other.clone()],
            };
            let mut items = Vec::new();
            for one in asked {
                let AutoValue::Object(shape) = m.invoke_named(t, "Item", Method, &[one])? else { return Err(gone()) };
                items.push(Self::report_key(&shape)?.2);
            }
            Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(items)))
        });
        on("ShapeRange", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.ranged(t)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            on("ShapeRange", member, Method, |m, t, c| {
                let shapes = m.ranged(t)?;
                let found = match one(c)? {
                    AutoValue::Text(name) => {
                        let name = name.to_string_lossy();
                        let mut found = None;
                        for shape in &shapes {
                            if m.invoke_named(shape, "Name", Get, &[])?.as_text().is_some_and(|held| held.eq_ignore_ascii_case(&name)) {
                                found = Some(shape.clone());
                                break;
                            }
                        }
                        found
                    }
                    other => usize::try_from(geometry::integer(other)? - 1).ok().and_then(|at| shapes.get(at).cloned()),
                };
                found.map(AutoValue::Object).ok_or_else(|| AutoError::excel(-2147024809, "The index into the specified collection is out of bounds."))
            });
        }
        on("ShapeRange", "Group", Method, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, item) = Self::report_key(t)?;
            let ReportItem::ShapeRange(items) = item else { return Err(gone()) };
            let ids = items.iter().map(|item| match item {
                ReportItem::Shape(id) => Ok(*id),
                _ => Err(AutoError::not_modelled("ShapeRange.Group with a chart or a control", SHAPES)),
            }).collect::<Result<Vec<_>, _>>()?;
            if ids.len() < 2 {
                return Err(AutoError::excel(-2147024891, "Grouping is disabled for the selected shapes."));
            }
            let id = m.read_host(t, |session, sheet, _| Self::next_beside(session, sheet, ids[0]))?;
            m.shape_command(t, c, ShapeChange::Group { ids })?;
            Ok(report(workbook, sheet, "Shape", ReportItem::Shape(id)))
        });
        for member in [
            "Fill", "Line", "TextFrame", "TextFrame2", "ConnectorFormat", "Adjustments", "Chart", "Shadow", "PictureFormat", "GroupItems", "ParentGroup", "TextEffect",
        ] {
            on("ShapeRange", member, Get, |m, t, c| {
                no_args(c)?;
                match m.ranged(t)?.as_slice() {
                    [shape] => m.invoke_named(shape, &c.member.name, Get, &[]),
                    [_, ..] if matches!(c.member.name.as_str(), "Fill" | "Line" | "TextFrame" | "TextFrame2" | "TextEffect" | "Shadow" | "PictureFormat") => {
                        m.part_of_shapes(t, &c.member.name)
                    }
                    _ => Err(AutoError::not_modelled(format!("{} of several shapes", c.label()), SHAPES)),
                }
            });
        }
        for (member, kind) in [
            ("Name", Get), ("Left", Get), ("Top", Get), ("Width", Get), ("Height", Get), ("Visible", Get), ("Rotation", Get), ("Type", Get),
            ("AutoShapeType", Get), ("AlternativeText", Get), ("LockAspectRatio", Get), ("Decorative", Get), ("BlackWhiteMode", Get), ("ZOrderPosition", Get), ("ID", Get),
            ("HorizontalFlip", Get), ("VerticalFlip", Get), ("HasChart", Get), ("Connector", Get), ("Title", Get), ("Child", Get),
        ] {
            on("ShapeRange", member, kind, |m, t, c| {
                no_args(c)?;
                let mut held: Option<AutoValue> = None;
                for shape in m.ranged(t)? {
                    let value = m.invoke_named(&shape, &c.member.name, Get, &[])?;
                    match &held {
                        Some(first) if format!("{first:?}") != format!("{value:?}") => {
                            return super::object_sets::mixed(&value);
                        }
                        _ => held = Some(value),
                    }
                }
                held.ok_or_else(gone)
            });
        }
        for (member, kind) in [
            ("Name", Put), ("AutoShapeType", Put), ("Left", Put), ("Top", Put), ("Width", Put), ("Height", Put), ("Visible", Put), ("Rotation", Put), ("AlternativeText", Put), ("Title", Put),
            ("LockAspectRatio", Put), ("Decorative", Put), ("BlackWhiteMode", Put), ("Delete", Method), ("IncrementLeft", Method), ("IncrementTop", Method), ("IncrementRotation", Method),
            ("Flip", Method), ("ScaleWidth", Method), ("ScaleHeight", Method),
        ] {
            on("ShapeRange", member, kind, |m, t, c| {
                for shape in m.ranged(t)? {
                    m.invoke_named(&shape, &c.member.name, c.member.invoke, &c.args)?;
                }
                Ok(AutoValue::Empty)
            });
        }
        on("ShapeRange", "ZOrder", Method, |m, t, c| {
            // One after the other, so that they keep their order among each other, as the commands of the ribbon do.
            let mut shapes = Vec::new();
            for shape in m.ranged(t)? {
                shapes.push((geometry::integer(&m.invoke_named(&shape, "ZOrderPosition", Get, &[])?)?, shape));
            }
            shapes.sort_by_key(|(position, _)| *position);
            if matches!(geometry::integer(one(c)?)?, 1 | 2) {
                shapes.reverse();
            }
            for (_, shape) in shapes {
                m.invoke_named(&shape, "ZOrder", Method, &c.args)?;
            }
            Ok(AutoValue::Empty)
        });
        on("ShapeRange", "Select", Method, |m, t, c| {
            let shapes = m.ranged(t)?;
            if let [shape] = shapes.as_slice() {
                return m.invoke_named(shape, "Select", Method, &c.args);
            }
            let mut items = if c.args.is_empty() || c.arg(0).is_missing() || truth(c.arg(0))? { Vec::new() } else { m.selected_items(t)? };
            for shape in &shapes {
                let item = Self::report_key(shape)?.2.clone();
                if !items.contains(&item) {
                    items.push(item);
                }
            }
            m.select_objects(t, items)?;
            Ok(AutoValue::Empty)
        });

        // Forms controls.
        on("Shapes", "AddFormControl", Method, |m, t, c| {
            if c.args.len() != 5 {
                return Err(geometry::bad_count());
            }
            let (class, _, _) = control_class(geometry::integer(c.arg(0))?).ok_or_else(|| {
                // Edit boxes belong to dialog sheets; a worksheet takes none.
                AutoError::excel(1004, "Application-defined or object-defined error")
            })?;
            let mut place = [0.0; 4];
            for (at, slot) in place.iter_mut().enumerate() {
                *slot = geometry::integer(c.arg(at + 1))? as f64;
            }
            let id = m.add_control(t, c, class, place)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            Ok(report(workbook, sheet, "Shape", ReportItem::FormControl(id)))
        });
        on("Shapes", "AddChart", Method, Self::shapes_add_chart2);
        for (collection, _) in COLLECTIONS {
            on("Worksheet", collection, Method, |m, t, c| {
                let (workbook, sheet, _) = Self::report_key(t)?;
                let (interface, class) = *COLLECTIONS.iter().find(|(name, _)| *name == c.member.name).expect("a registered collection");
                m.read_host(t, |_, _, _| Ok(()))?;
                let AutoValue::Object(collection) = report(workbook, sheet, interface, ReportItem::Controls(class)) else { return Err(gone()) };
                match c.args.as_slice() {
                    [] | [AutoValue::Missing] => Ok(AutoValue::Object(collection)),
                    [index] => m.invoke_named(&collection, "Item", Method, std::slice::from_ref(index))
                        .map_err(|error| super::object_sets::of_the_sheet(error, &c.member.name)),
                    _ => Err(geometry::bad_count()),
                }
            });
            on(collection, "Count", Get, |m, t, c| {
                no_args(c)?;
                Ok(AutoValue::I4(m.controls_of_class(t)?.len() as i32))
            });
            on(collection, "Item", Method, |m, t, c| {
                let (workbook, sheet, item) = Self::report_key(t)?;
                let ReportItem::Controls(class) = item else { return Err(gone()) };
                if let [AutoValue::Array(names)] = c.args.as_slice() {
                    return m.several_objects(t, names);
                }
                let held = m.controls_of_class(t)?;
                let found = match one(c)? {
                    AutoValue::Text(name) => {
                        let name = name.to_string_lossy();
                        held.iter().find(|control| Self::control_matches(control, &name))
                    }
                    other => usize::try_from(geometry::integer(other)? - 1).ok().and_then(|at| held.get(at)),
                };
                let id = found.ok_or_else(|| AutoError::excel(1004, format!("Unable to get the {} property of the {} class", c.member.name, collection_name(class))))?.id;
                Ok(report(workbook, sheet, class_interface(class), ReportItem::FormControl(id)))
            });
            on(collection, "Add", Method, |m, t, c| {
                let (workbook, sheet, item) = Self::report_key(t)?;
                let ReportItem::Controls(class) = item else { return Err(gone()) };
                if c.args.len() < 4 {
                    return Err(geometry::bad_count());
                }
                let mut place = [0.0; 4];
                for (at, slot) in place.iter_mut().enumerate() {
                    *slot = number(c.arg(at))?;
                }
                let id = m.add_control(t, c, class, place)?;
                Ok(report(workbook, sheet, class_interface(class), ReportItem::FormControl(id)))
            });
            on(collection, "Delete", Method, |m, t, c| {
                no_args(c)?;
                let ids: Vec<u32> = m.controls_of_class(t)?.iter().map(|control| control.id).collect();
                m.change_controls(t, c, |controls| {
                    controls.retain(|control| !ids.contains(&control.id));
                    Ok(())
                })
            });
        }
        for class in ["ControlFormat", "CheckBox", "OptionButton", "DropDown", "ListBox", "ScrollBar", "Spinner"] {
            for member in [
                "Value", "_Default", "LinkedCell", "ListFillRange", "ListIndex", "Min", "Max", "SmallChange", "LargeChange", "DropDownLines",
            ] {
                on(class, member, Get, Self::control_fact);
                on(class, member, Put, Self::control_put_fact);
            }
            on(class, "ListCount", Get, Self::control_fact);
            for kind in [Get, Method] {
                on(class, "List", kind, |m, t, c| {
                    let items = m.control_items(t)?;
                    if c.arg(0).is_missing() {
                        return Ok(AutoValue::Array(Box::new(AutoArray::vector(1, items.iter().map(|item| AutoValue::text(item)).collect()))));
                    }
                    let at = usize::try_from(geometry::integer(c.arg(0))? - 1).ok();
                    at.and_then(|at| items.get(at)).map(|item| AutoValue::text(item))
                        .ok_or_else(|| Self::list_failed(c))
                });
            }
            on(class, "List", Put, |m, t, c| m.control_put_items(t, c));
            on(class, "AddItem", Method, |m, t, c| {
                if !(1..=2).contains(&c.args.len()) {
                    return Err(geometry::bad_count());
                }
                let text = text_arg(c.arg(0))?;
                let at = if c.arg(1).is_missing() { None } else { Some(geometry::integer(c.arg(1))?) };
                m.change_items(t, c, |items| {
                    let at = match at {
                        None => items.len(),
                        Some(at) => usize::try_from(at - 1).ok().filter(|at| *at <= items.len()).ok_or_else(|| Self::list_failed(c))?,
                    };
                    items.insert(at, text.clone());
                    Ok(())
                })
            });
            on(class, "RemoveItem", Method, |m, t, c| {
                if !(1..=2).contains(&c.args.len()) {
                    return Err(geometry::bad_count());
                }
                let at = geometry::integer(c.arg(0))?;
                let count = if c.arg(1).is_missing() { 1 } else { geometry::integer(c.arg(1))? };
                let id = m.control_only(t)?;
                m.read_host(t, |session, sheet, _| match Self::control_of(session, sheet, id)?.range {
                    Some(_) => Err(Self::list_failed(c)),
                    None => Ok(()),
                })?;
                m.change_items(t, c, |items| {
                    let first = usize::try_from(at - 1).ok().filter(|at| *at < items.len()).ok_or_else(|| Self::list_failed(c))?;
                    let count = usize::try_from(count).ok().filter(|count| *count > 0).ok_or_else(|| Self::list_failed(c))?;
                    items.drain(first..(first + count).min(items.len()));
                    Ok(())
                })
            });
            if matches!(class, "ControlFormat" | "ListBox") {
                on(class, "MultiSelect", Get, |m, t, c| {
                    no_args(c)?;
                    let id = m.control_only(t)?;
                    // xlNone, xlSimple and xlExtended.
                    m.read_host(t, |session, sheet, _| Ok(AutoValue::I4(match Self::control_of(session, sheet, id)?.list.choice.as_deref() {
                        Some("multi") => -4154,
                        Some(_) => 3,
                        None => -4142,
                    })))
                });
                on(class, "MultiSelect", Put, |m, t, c| {
                    let choice = match geometry::integer(one(c)?)? {
                        -4142 => None,
                        -4154 => Some("multi".to_owned()),
                        3 => Some("extended".to_owned()),
                        _ => return Err(Self::list_failed(c)),
                    };
                    let id = m.control_only(t)?;
                    m.change_control(t, c, id, |control| {
                        if control.kind != "List" {
                            return Err(Self::list_failed(c));
                        }
                        if control.list.choice.is_none() != choice.is_none() {
                            (control.selected, control.list.chosen) = (None, Vec::new());
                        }
                        control.list.choice.clone_from(&choice);
                        Ok(())
                    })
                });
            }
            for kind in [Get, Method] {
                on(class, "Selected", kind, |m, t, c| {
                    let chosen = m.control_chosen(t)?;
                    if c.arg(0).is_missing() {
                        return Ok(AutoValue::Array(Box::new(AutoArray::vector(1, chosen.into_iter().map(AutoValue::Bool).collect()))));
                    }
                    let at = usize::try_from(geometry::integer(c.arg(0))? - 1).ok();
                    at.and_then(|at| chosen.get(at)).map(|on| AutoValue::Bool(*on)).ok_or_else(|| Self::list_failed(c))
                });
            }
            on(class, "Selected", Put, |m, t, c| {
                let chosen = m.control_chosen(t)?;
                let (at, on) = match c.args.as_slice() {
                    [at, on] => (geometry::integer(at)?, truth(on)?),
                    _ => return Err(AutoError::not_modelled(format!("{} of every item at once", c.label()), SHAPES)),
                };
                let at = u32::try_from(at).ok().filter(|at| (1..=chosen.len()).contains(&(*at as usize))).ok_or_else(|| Self::list_failed(c))?;
                let id = m.control_only(t)?;
                let several = m.read_host(t, |session, sheet, _| Ok(Self::control_of(session, sheet, id)?.list.choice.is_some()))?;
                if !several {
                    return match on {
                        true => m.control_put_value(t, c, id, &AutoValue::I4(at as i32)),
                        false if chosen[at as usize - 1] => Err(AutoError::not_modelled(format!("{} = False of a list of one choice", c.label()), SHAPES)),
                        false => Ok(AutoValue::Empty),
                    };
                }
                m.change_control(t, c, id, |control| {
                    control.list.chosen.retain(|chosen| *chosen != at);
                    if on {
                        control.list.chosen.push(at);
                        control.list.chosen.sort_unstable();
                    }
                    Ok(())
                })
            });
            on(class, "RemoveAllItems", Method, |m, t, c| {
                no_args(c)?;
                let id = m.control_only(t)?;
                m.change_control(t, c, id, |control| {
                    (control.range, control.selected) = (None, None);
                    (control.list.items, control.list.chosen) = (Vec::new(), Vec::new());
                    Ok(())
                })
            });
        }
        for class in DRAWING_CLASSES.into_iter().filter(|class| *class != "ChartObject").chain(["ControlFormat"]) {
            on(class, "Enabled", Get, |m, t, c| {
                no_args(c)?;
                match Self::drawn(t)? {
                    Drawn::Control(id) => m.read_host(t, |session, sheet, _| Ok(AutoValue::Bool(!Self::control_of(session, sheet, id)?.disabled))),
                    // A drawn shape's class has the member and refuses it (Excel 16.0.20729).
                    _ => Err(Self::list_failed(c)),
                }
            });
            on(class, "Enabled", Put, |m, t, c| {
                let on = truth(one(c)?)?;
                match Self::drawn(t)? {
                    Drawn::Control(id) => m.change_control(t, c, id, |control| {
                        control.disabled = !on;
                        Ok(())
                    }),
                    _ if on => Ok(AutoValue::Empty),
                    _ => Err(AutoError::not_modelled(format!("{} = False of a drawing object", c.label()), SHAPES)),
                }
            });
        }
        on("ControlFormat", "PrintObject", Get, |m, t, c| {
            no_args(c)?;
            let id = m.control_only(t)?;
            m.read_host(t, |session, sheet, _| Ok(AutoValue::Bool(Self::control_of(session, sheet, id)?.prints)))
        });
        on("ControlFormat", "PrintObject", Put, |m, t, c| {
            let (id, on) = (m.control_only(t)?, truth(one(c)?)?);
            m.change_control(t, c, id, |control| {
                control.prints = on;
                Ok(())
            })
        });
    }

    fn drawn(target: &ObjectRef) -> Result<Drawn, AutoError> {
        Ok(match Self::report_key(target)?.2 {
            ReportItem::Shape(id) | ReportItem::TextFrame2(id) | ReportItem::TextRange2(id) | ReportItem::ShapeTextPart(id, _) => Drawn::Shape(id),
            ReportItem::FormControl(id) => Drawn::Control(id),
            ReportItem::ChartShape(part) | ReportItem::ChartObject(part) => Drawn::Chart(part),
            _ => return Err(geometry::type_mismatch()),
        })
    }

    pub(super) fn shape_only(target: &ObjectRef) -> Result<u32, AutoError> {
        match Self::drawn(target)? {
            Drawn::Shape(id) => Ok(id),
            _ => Err(AutoError::not_modelled("This member of a chart or Forms control in Shapes", SHAPES)),
        }
    }

    fn control_only(&self, target: &ObjectRef) -> Result<u32, AutoError> {
        match Self::drawn(target)? {
            Drawn::Control(id) => Ok(id),
            _ => Err(AutoError::excel(1004, "Application-defined or object-defined error")),
        }
    }

    /// The text behind a `TextEffect`.
    fn text_of_effect(&self, target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let AutoValue::Object(shape) = report(workbook, sheet, "Shape", ReportItem::Shape(Self::shape_id_of(target)?)) else { return Err(gone()) };
        let AutoValue::Object(frame) = self.invoke_named(&shape, "TextFrame2", Get, &[])? else { return Err(gone()) };
        match self.invoke_named(&frame, "TextRange", Get, &[])? {
            AutoValue::Object(text) => Ok(text),
            _ => Err(gone()),
        }
    }

    /// Another face of the same object: its `TextFrame`, `Characters`, `Font` or `ControlFormat`.
    fn drawing_part(&self, target: &ObjectRef, call: &Call<'_>, interface: &str) -> Reply {
        no_args(call)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let item = match (Self::drawn(target)?, Self::part_of_text(target)) {
            (Drawn::Shape(id), Some(part)) => ReportItem::ShapeTextPart(id, part),
            (Drawn::Shape(id), None) => ReportItem::Shape(id),
            (Drawn::Control(id), _) => ReportItem::FormControl(id),
            (Drawn::Chart(_), _) => return Err(AutoError::not_modelled(call.label(), SHAPES)),
        };
        self.read_host(target, |session, sheet, _| match &item {
            ReportItem::Shape(id) => Self::shape_of(session, sheet, *id).map(|_| ()),
            ReportItem::FormControl(id) => Self::control_of(session, sheet, *id).map(|_| ()),
            _ => Ok(()),
        })?;
        Ok(report(workbook, sheet, interface, item))
    }

    /// The same object as `Shape`.
    fn as_shape(target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let (workbook, sheet, item) = Self::report_key(target)?;
        let item = match item {
            ReportItem::ChartObject(part) => ReportItem::ChartShape(part),
            other => other,
        };
        match report(workbook, sheet, "Shape", item) {
            AutoValue::Object(shape) => Ok(shape),
            _ => Err(gone()),
        }
    }

    fn forward_to_shape(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.invoke_named(&Self::as_shape(target)?, &call.member.name, call.member.invoke, &call.args)
    }

    /// The older classes give Double where `Shape` gives Single.
    fn drawing_side(&self, target: &ObjectRef, call: &Call<'_>, side: Side) -> Reply {
        no_args(call)?;
        self.read_host(target, |session, sheet, _| Ok(AutoValue::R8(Self::shape_rectangle(session, sheet, target)?[side as usize])))
    }

    fn shape_bottom_right_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let shape = Self::as_shape(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        // The file has no cells for an object that moves with none, and Excel 16.0.20729 counts the cell its edge touches.
        let free = matches!(self.invoke_named(target, "Placement", Get, &[]), Ok(AutoValue::I4(3)));
        let moved = self.moved_control(&shape)?;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("Shape.BottomRightCell inside a worksheet invocation", SHAPES));
            };
            let [left, top, width, height] = moved.map_or_else(|| Self::shape_rectangle(session, sheet, &shape), Ok)?;
            if left + width < 0.0 || top + height < 0.0 {
                return Err(AutoError::not_modelled("Shape.BottomRightCell outside the worksheet", SHAPES));
            }
            let point = session.host().point_at(sheet, left + width, top + height);
            // An edge on a cell's border belongs to the cell the object covers.
            let back = |offset: i64, at: u32, size: f64| if offset == 0 && at > 0 && size > 0.0 && !free { at - 1 } else { at };
            let (row, column) = (back(point.row_offset, point.row, height), back(point.column_offset, point.column, width));
            let cell = CellKey::new(sheet, row + 1, column + 1).map_err(|_| geometry::type_mismatch())?;
            self.acquire(access, &ReferenceLike::area(GridArea::cell(cell)), RangeAxis::Cells)
        })
    }

    fn order(&self, target: &ObjectRef, call: &Call<'_>, order: ShapeOrder) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        let drawn = Self::drawn(target)?;
        if let Drawn::Shape(id) = drawn {
            let (there, alone) = self.read_host(target, |session, sheet, _| {
                let host = session.host();
                let shapes = host.shapes_beside(sheet, id);
                let there = match order {
                    ShapeOrder::Front | ShapeOrder::Forward => shapes.last(),
                    ShapeOrder::Back | ShapeOrder::Backward => shapes.first(),
                }.is_some_and(|shape| shape.id == id);
                let inside = !host.shapes(sheet).iter().any(|shape| shape.id == id);
                Ok((there, inside || host.drawing_order(sheet).iter().all(|item| matches!(item, crate::DrawingItem::Shape(_)))))
            })?;
            // Among shapes alone, or inside a group.
            if alone {
                return if there { Ok(AutoValue::Empty) } else { self.shape_command(target, call, ShapeChange::Order { id, order }) };
            }
        }
        // An object that is there already stays. Objects move on a protected sheet too (Excel 16.0.20729).
        let moved = match drawn {
            Drawn::Shape(id) => DrawnObject::Shape(id),
            Drawn::Control(id) => DrawnObject::Control(id),
            Drawn::Chart(part) => DrawnObject::Chart(part),
        };
        self.drawing_edits(call, |session| Ok(session.host().restack(sheet, &moved, order)))
    }

    fn book_name(&self) -> Result<String, AutoError> {
        let AutoValue::Text(name) = self.invoke_named(&object("Workbook", ObjectKey::Workbook(self.workbook_identity()?)), "Name", Get, &[])? else {
            return Ok(String::new());
        };
        Ok(name.to_string_lossy())
    }

    fn drawing_macro(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let stored = match Self::drawn(target)? {
            Drawn::Shape(id) => self.read_host(target, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.macro_name))?,
            Drawn::Control(id) => self.read_host(target, |session, sheet, _| Ok(Self::control_of(session, sheet, id)?.macro_name.clone()))?,
            Drawn::Chart(_) => self.real_chart(target, |chart| chart.settings.get("frame/macro").cloned())?,
        };
        let stored = stored.filter(|name| !name.is_empty());
        // A name that no macro of the workbook has comes back alone (Excel 16.0.20625).
        if let Some(own) = stored.as_deref().and_then(|name| name.strip_prefix("[0]!")) {
            let (workbook, _, _) = Self::report_key(target)?;
            let known = match self.runtime().macro_runner(workbook) {
                Some(runner) => runner.knows(own),
                None => self.read_host(target, |session, _, _| {
                    Ok(!matches!(session.host().vba_project(&calc_doc::VbaReadPolicy::default()), Ok(None)))
                })?,
            };
            if !known {
                return Ok(AutoValue::text(own));
            }
        }
        Ok(AutoValue::text(&shown_macro(stored.as_deref(), &self.book_name()?)))
    }

    fn drawing_put_macro(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let name = stored_macro(&text_arg(one(call)?)?, &self.book_name()?);
        match Self::drawn(target)? {
            Drawn::Shape(id) => self.shape_command(target, call, ShapeChange::Macro { id, name }),
            Drawn::Control(id) => self.change_control(target, call, id, |control| {
                control.macro_name.clone_from(&name);
                Ok(())
            }),
            Drawn::Chart(_) => Err(AutoError::not_modelled(call.label(), SHAPES)),
        }
    }

    /// XlPlacement: move and size with cells 1, move 2, free floating 3.
    fn drawing_placement(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let placement = |anchor: &ChartAnchor, edit_as: Option<&str>| AutoValue::I4(match (anchor, edit_as) {
            (ChartAnchor::Absolute { .. }, _) | (_, Some("absolute")) => 3,
            (ChartAnchor::OneCell { .. }, _) | (_, Some("oneCell")) => 2,
            _ => 1,
        });
        match Self::drawn(target)? {
            Drawn::Shape(id) => self.read_host(target, |session, sheet, _| {
                let shape = Self::shape_of(session, sheet, id)?;
                Ok(placement(&shape.anchor, shape.edit_as.as_deref()))
            }),
            Drawn::Chart(_) => self.real_chart(target, |chart| placement(&chart.anchor, chart.edit_as.as_deref())),
            Drawn::Control(id) => self.read_host(target, |session, sheet, _| {
                let control = Self::control_of(session, sheet, id)?;
                Ok(placement(&control.anchor, control.edit_as.as_deref()))
            }),
        }
    }

    fn drawing_put_placement(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let edit_as = match geometry::integer(one(call)?)? {
            1 => None,
            2 => Some("oneCell".to_owned()),
            3 => Some("absolute".to_owned()),
            _ => return Err(out_of_range()),
        };
        let id = match Self::drawn(target)? {
            Drawn::Shape(id) => id,
            Drawn::Chart(_) => return self.place_chart(target, call, edit_as),
            Drawn::Control(id) => return self.place_control(target, call, id, edit_as),
        };
        let (now, wanted) = (self.drawing_placement(target, &call.with(Vec::new()))?, one(call)?);
        if matches!(now, AutoValue::I4(now) if geometry::integer(wanted)? == i64::from(now)) {
            return Ok(AutoValue::Empty);
        }
        let done = self.shape_command(target, call, ShapeChange::EditAs { id, edit_as: edit_as.clone() })?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_write(|session| {
            let host = session.host();
            if host.active_x_controls(sheet).iter().any(|control| control.id == id) {
                let place = calc_doc::ActiveXPlace { edit_as: Some(edit_as.clone()), ..host.active_x_place(sheet, id).cloned().unwrap_or_default() };
                session.set_active_x_place(sheet, id, place);
            }
            Ok(AutoValue::Empty)
        })?;
        Ok(done)
    }

    /// How a Forms control follows its cells, from where it is now.
    fn place_control(&self, target: &ObjectRef, call: &Call<'_>, id: u32, edit_as: Option<String>) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        self.drawing_edits(call, |session| {
            let mut controls = session.host().model().definitions().controls(sheet).to_vec();
            let control = controls.iter_mut().find(|control| control.id == id).ok_or_else(gone)?;
            if control.edit_as == edit_as {
                return Ok(Vec::new());
            }
            let (left, top, width, height) = session.host().control_rectangle(sheet, control);
            control.anchor = control_anchor(session, sheet, [left, top, width, height], edit_as.as_deref())?;
            control.edit_as.clone_from(&edit_as);
            Ok(vec![CellEdit::Controls { sheet, controls }])
        })
    }

    /// How a chart follows its cells. One that stands by its first cell gets its second one, where it is now.
    fn place_chart(&self, target: &ObjectRef, call: &Call<'_>, edit_as: Option<String>) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        let corners = self.read_host(target, |session, _, _| {
            let part = Self::chart_token(target)?;
            Ok(session.host().rectangle_anchor(sheet, Self::chart_rectangle(session, sheet, &part)?))
        })?;
        self.change_chart(target, call, |chart| {
            match (&chart.anchor, edit_as.as_deref()) {
                (ChartAnchor::TwoCell { .. }, _) => {}
                (ChartAnchor::OneCell { .. }, Some("oneCell")) | (ChartAnchor::Absolute { .. }, Some("absolute")) => return Ok(()),
                (ChartAnchor::OneCell { .. }, _) if chart.made => chart.anchor = corners,
                _ => return Err(AutoError::not_modelled(format!("{} of a chart with this anchor", call.label()), SHAPES)),
            }
            chart.edit_as.clone_from(&edit_as);
            Ok(())
        })
    }

    /// The class of the drawing object a shape or control is, as `TypeName(Selection)` gives it.
    pub(super) fn drawing_class(session: &HostSession, sheet: SheetId, item: &ReportItem) -> Result<&'static str, AutoError> {
        Ok(match item {
            ReportItem::FormControl(id) => {
                let kind = &Self::control_of(session, sheet, *id)?.kind;
                (0..10).filter_map(control_class).find(|(_, held, _)| held == kind).map_or("Button", |(class, _, _)| class_interface(class))
            }
            ReportItem::Shape(id) => match Self::shape_of(session, sheet, *id)?.kind {
                ShapeKind::TextBox => "TextBox",
                ShapeKind::Picture => "Picture",
                ShapeKind::Group => "GroupObject",
                ShapeKind::Connector => "Line",
                _ => match Self::shape_of(session, sheet, *id)?.geometry.as_deref() {
                    Some("line") => "Line",
                    Some("ellipse") => "Oval",
                    Some("arc") => "Arc",
                    None => "Drawing",
                    _ => "Rectangle",
                },
            },
            _ => "ChartObject",
        })
    }

    /// `Shape.Select`: `Application.Selection` is the object until something else is selected.
    fn drawing_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        if !call.arg(0).is_missing() && !truth(call.arg(0))? {
            let mut items = self.selected_items(target)?;
            if !items.is_empty() {
                let own = match Self::report_key(target)?.2 {
                    ReportItem::ChartObject(part) => ReportItem::ChartShape(part),
                    item => item,
                };
                if !items.contains(&own) {
                    items.push(own);
                }
                self.select_objects(target, items)?;
                return Ok(AutoValue::Empty);
            }
        }
        let (workbook, sheet, item) = Self::report_key(target)?;
        let interface = self.read_host(target, |session, sheet, item| {
            if Self::session_active_sheet(session) != Some(sheet) {
                return Err(AutoError::excel(1004, "Select method of Shape class failed"));
            }
            Self::drawing_class(session, sheet, item)
        })?;
        // A selected chart gives its chart area.
        let (interface, chosen) = match &item {
            ReportItem::ChartShape(part) => {
                self.chart_object_select(target, call)?;
                ("ChartArea", ReportItem::ChartArea(part.clone()))
            }
            _ => {
                let AutoValue::Object(chosen) = report(workbook, sheet, interface, item.clone()) else { return Err(gone()) };
                *self.runtime().app.selected_drawing.borrow_mut() = Some((workbook, sheet, chosen));
                let chart = Self::shape_id_of(target).ok().and_then(crate::chart_shapes::place_of).map(|(part, _)| (sheet, part));
                self.with_write(|session| {
                    session.set_selected_chart(chart.clone());
                    session.notify_active_chart(None, false);
                    Ok(AutoValue::Empty)
                })?;
                (interface, item)
            }
        };
        let AutoValue::Object(chosen) = report(workbook, sheet, interface, chosen) else { return Err(gone()) };
        *self.runtime().app.selected_drawing.borrow_mut() = Some((workbook, sheet, chosen));
        Ok(AutoValue::Empty)
    }

    /// The objects a macro selected on the sheet of `target`.
    pub(super) fn selected_items(&self, target: &ObjectRef) -> Result<Vec<ReportItem>, AutoError> {
        let (workbook, _, _) = Self::report_key(target)?;
        self.read_host(target, |session, _, _| {
            let chosen = self.selected_drawing(session, workbook);
            Ok(match chosen.map(|object| object.key) {
                Some(ObjectKey::Report { item: ReportItem::ShapeRange(items), .. }) => items,
                Some(ObjectKey::Report { item: item @ (ReportItem::Shape(_) | ReportItem::FormControl(_)), .. }) => vec![item],
                Some(ObjectKey::Report { item: ReportItem::ChartArea(part), .. }) => vec![ReportItem::ChartShape(part)],
                _ => Vec::new(),
            })
        })
    }

    /// The drawing object a macro selected, while its sheet is the active one.
    pub(super) fn selected_drawing(&self, session: &HostSession, workbook: u64) -> Option<ObjectRef> {
        Self::chosen_drawing(&self.runtime(), session, workbook)
    }

    fn chosen_drawing(runtime: &HostRuntime, session: &HostSession, workbook: u64) -> Option<ObjectRef> {
        let held = runtime.app.selected_drawing.borrow().clone();
        let (book, sheet, object) = held?;
        let there = match &object.key {
            ObjectKey::Report { item: ReportItem::Shape(id), .. } => session.host().shapes_beside(sheet, *id).iter().any(|shape| shape.id == *id),
            ObjectKey::Report { item: ReportItem::FormControl(id), .. } => Self::control_of(session, sheet, *id).is_ok(),
            ObjectKey::Report { item: ReportItem::OleObject(name), .. } => session.host().shapes(sheet).iter().any(|shape| shape.name == *name),
            ObjectKey::Report { item: ReportItem::ShapeRange(items), .. } => items.iter().all(|item| Self::drawing_class(session, sheet, item).is_ok()),
            ObjectKey::Report { item: ReportItem::ChartArea(part), .. } => {
                session.selected_chart().is_some_and(|(at, selected)| at == sheet && selected == *part)
            }
            // A part of a chart, while the chart is the selected one.
            ObjectKey::Report { .. } => Self::chart_token(&object).is_ok_and(|part| {
                session.selected_chart().is_some_and(|(at, selected)| at == sheet && selected == part)
                    && session.host().charts(sheet).0.iter().any(|chart| chart.part == part)
            }),
            _ => false,
        };
        (book == workbook && there && Self::session_active_sheet(session) == Some(sheet)).then_some(object)
    }

    /// The object of a macro that the drawing object `name` of the sheet is, and the interface it has when it is selected.
    fn drawing_named(session: &HostSession, sheet: SheetId, name: &str) -> Option<(&'static str, ReportItem)> {
        let definitions = session.host().model().definitions();
        if let Some(chart) = definitions.charts(sheet).iter().find(|chart| chart.name == name) {
            return Some(("ChartArea", ReportItem::ChartArea(chart.part.clone())));
        }
        if let Some(shape) = session.host().shapes(sheet).iter().find(|shape| shape.name == name) {
            if matches!(shape.kept.as_deref(), Some("ActiveX control" | "OLE object")) {
                return Some(("OLEObject", ReportItem::OleObject(name.to_owned())));
            }
            let item = ReportItem::Shape(shape.id);
            return Some((Self::drawing_class(session, sheet, &item).ok()?, item));
        }
        let item = ReportItem::FormControl(definitions.controls(sheet).iter().find(|control| control.name == name)?.id);
        Some((Self::drawing_class(session, sheet, &item).ok()?, item))
    }

    fn name_of_drawing(session: &HostSession, sheet: SheetId, item: &ReportItem) -> Option<String> {
        let definitions = session.host().model().definitions();
        let name = match item {
            ReportItem::Shape(id) => session.host().shapes(sheet).iter().find(|shape| shape.id == *id)?.name.clone(),
            ReportItem::FormControl(id) => definitions.controls(sheet).iter().find(|control| control.id == *id)?.name.clone(),
            ReportItem::ChartShape(part) => definitions.charts(sheet).iter().find(|chart| chart.part == *part)?.name.clone(),
            ReportItem::OleObject(name) => name.clone(),
            _ => return None,
        };
        (!name.is_empty()).then_some(name)
    }

    pub(super) fn ranged(&self, target: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        let (workbook, sheet, item) = Self::report_key(target)?;
        let ReportItem::ShapeRange(items) = item else { return Err(gone()) };
        items.into_iter().map(|item| match report(workbook, sheet, "Shape", item) {
            AutoValue::Object(shape) => Ok(shape),
            _ => Err(gone()),
        }).collect()
    }

    // --- text -------------------------------------------------------------------------------------

    fn shape_body<T>(&self, target: &ObjectRef, read: impl Fn(&Shape, &ShapeBody) -> Result<T, AutoError>) -> Result<T, AutoError> {
        let id = Self::shape_only(target)?;
        self.read_host(target, |session, sheet, _| {
            let shape = Self::shape_of(session, sheet, id)?;
            read(&shape, &shape.body)
        })
    }

    pub(in crate::automation) fn change_body(
        &self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&Shape, &mut ShapeBody) -> Result<(), AutoError>,
    ) -> Reply {
        let id = Self::shape_only(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |session| {
            let shape = Self::shape_of(session, sheet, id)?;
            Self::holds_text(&shape)?;
            let mut body = shape.body.clone();
            change(&shape, &mut body)?;
            Ok(WorkbookCommand::Shape { sheet, revision: session.host().revision().get(), change: ShapeChange::Body { id, body: Box::new(body) } })
        })
    }

    fn change_line(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut calc_doc_model::ShapeLine)) -> Reply {
        let id = Self::shape_id_of(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |session| {
            let mut line = Self::shape_of(session, sheet, id)?.line;
            change(&mut line);
            Ok(WorkbookCommand::Shape { sheet, revision: session.host().revision().get(), change: ShapeChange::Line { id, line } })
        })
    }

    fn shape_text(&self, target: &ObjectRef) -> Result<String, AutoError> {
        let id = Self::shape_only(target)?;
        self.read_host(target, |session, sheet, _| {
            let shape = Self::shape_of(session, sheet, id)?;
            Ok(session.host().shown_shape(sheet, &shape).text.clone().unwrap_or_default().join("\n"))
        })
    }

    fn drawing_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        // A list of the older classes has the member and refuses it, also with an item chosen (Excel 16.0.20729).
        if matches!(super::ownership::class_name(target), "DropDown" | "ListBox") {
            return Err(Self::list_failed(call));
        }
        match Self::drawn(target)? {
            Drawn::Control(id) => self.read_host(target, |session, sheet, _| {
                Ok(AutoValue::text(Self::control_of(session, sheet, id)?.caption.as_deref().unwrap_or_default()))
            }),
            _ => self.part_text(target).unwrap_or_else(|| Ok(AutoValue::text(&self.shape_text(target)?))),
        }
    }

    fn drawing_put_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = text_arg(one(call)?)?;
        match Self::drawn(target)? {
            Drawn::Control(id) => self.change_control(target, call, id, |control| {
                if !matches!(control.kind.as_str(), "Button" | "CheckBox" | "Radio" | "GBox" | "Label") {
                    return Err(AutoError::excel(1004, "Unable to set the Text property of the Characters class"));
                }
                control.caption = Some(text.clone());
                Ok(())
            }),
            _ if Self::part_of_text(target).is_some() => self.put_part_text(target, call, &text.replace("\r\n", "\r").replace('\n', "\r")),
            // A line feed, too, starts a paragraph in the older frame's text.
            _ => self.shape_command(target, call, ShapeChange::Text { id: Self::shape_only(target)?, text: text.replace("\r\n", "\r").replace('\n', "\r") }),
        }
    }

    /// `Characters(Start, Length)`: the whole text.
    fn drawing_characters(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let AutoValue::Text(text) = self.drawing_text(target, &call.with(Vec::new()))? else { return Err(gone()) };
        let start = if call.arg(0).is_missing() { 1 } else { geometry::integer(call.arg(0))? };
        let length = text.utf16_code_units().len() as i64;
        let wanted = if call.arg(1).is_missing() { None } else { Some(geometry::integer(call.arg(1))?) };
        if start > 1 || wanted.is_some_and(|wanted| wanted < length) {
            if let Drawn::Control(_) = Self::drawn(target)? {
                return Err(AutoError::not_modelled(format!("{} of a part of a control's text", call.label()), SHAPES));
            }
            return self.older_characters(target, Some(start), wanted);
        }
        self.drawing_part(target, &call.with(Vec::new()), "Characters")
    }

    /// Whether `Characters` or a `Font` belongs to a drawing object and not to cells.
    pub(super) fn of_drawing(target: &ObjectRef) -> bool {
        matches!(&target.key, ObjectKey::Report { item: ReportItem::Shape(_) | ReportItem::FormControl(_) | ReportItem::ShapeTextPart(..), .. })
    }

    /// `Characters` of a drawing object.
    pub(super) fn drawing_characters_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        match (call.member.name.as_str(), call.member.invoke) {
            ("Text" | "Caption", Get) => self.drawing_text(target, call),
            ("Text" | "Caption", Put) | ("Insert", Method) => self.drawing_put_text(target, call),
            ("Delete", Method) => self.drawing_put_text(target, &call.with(vec![AutoValue::text("")])),
            ("Count", Get) => {
                let AutoValue::Text(text) = self.drawing_text(target, call)? else { return Err(gone()) };
                Ok(AutoValue::I4(text.utf16_code_units().len() as i32))
            }
            ("Font", Get) => self.drawing_part(target, call, "Font"),
            _ => Err(AutoError::not_modelled(call.label(), SHAPES)),
        }
    }

    pub(super) fn drawing_font_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let two = call.label().starts_with("Font2");
        if let Drawn::Control(id) = Self::drawn(target)? {
            return self.button_font_get(target, call, id);
        }
        let (default_face, theme, heading) = self.read_host(target, |session, _, _| {
            Ok((session.host().default_font_name().map(str::to_owned), session.host().theme_colours().to_vec(), session.host().theme_typeface(Some("+mj-lt"))))
        })?;
        let shown = |face: Option<&str>| match face {
            Some(face) if face.starts_with("+mj") => heading.clone(),
            Some(face) if !face.starts_with('+') => face.to_owned(),
            _ => default_face.clone().unwrap_or_default(),
        };
        let fonts = self.text_fonts(target)?;
        let member = call.member.name.as_str();
        if two && let Some(value) = super::shape_text::font2_value(&fonts, member, &shown) {
            return Ok(value);
        }
        // Where the parts differ, a typeface has no name, the older font says no and the newer a number for undefined; a
        // size is that of the first part (Excel 16.0.20729).
        let differs = fonts.iter().any(|font| match member {
            "Bold" => font.bold != fonts[0].bold,
            "Italic" => font.italic != fonts[0].italic,
            "Name" => font.face != fonts[0].face,
            "Color" | "ColorIndex" => font.colour != fonts[0].colour,
            _ => false,
        });
        if differs {
            return Ok(match member {
                "Name" => AutoValue::text(""),
                "Color" | "ColorIndex" => AutoValue::I4(i32::MIN),
                _ if two => AutoValue::I4(-2),
                _ => AutoValue::Bool(false),
            });
        }
        let all = |on: fn(&calc_doc_model::ShapeTextRun) -> bool| fonts.iter().all(on);
        let (bold, italic) = (all(|font| font.bold), all(|font| font.italic));
        self.shape_body(target, |shape, body| {
          let mut shape = shape.clone();
          let mut body = body.clone();
          body.take_font(&fonts[0]);
          shape.body = body.clone();
          let (shape, baseline) = (&shape, body.look.baseline.unwrap_or(0));
          Ok(match member {
            "Bold" if two => tri(body.bold),
            "Italic" if two => tri(body.italic),
            "Strikethrough" => AutoValue::Bool(body.look.strike.as_deref().is_some_and(|strike| strike != "noStrike")),
            "Superscript" => AutoValue::Bool(baseline > 0),
            "Subscript" => AutoValue::Bool(baseline < 0),
            "Bold" => AutoValue::Bool(body.bold),
            "Italic" => AutoValue::Bool(body.italic),
            "Size" if two => AutoValue::R4(body.size.unwrap_or(1100) as f32 / 100.0),
            "Size" => AutoValue::R8(body.size.unwrap_or(1100) as f64 / 100.0),
            "Name" => AutoValue::text(&shown(body.face.as_deref())),
            // Excel for Windows draws neither of these two in a shape.
            "OutlineFont" | "Shadow" if !two => AutoValue::Bool(false),
            "Underline" => AutoValue::I4(if body.underline { 2 } else { -4142 }),
            "FontStyle" => AutoValue::text(match (bold, italic) {
                (true, true) => "Bold Italic",
                (true, false) => "Bold",
                (false, true) => "Italic",
                _ => "Regular",
            }),
            "Color" => match (&body.colour, shape.kind) {
                (Some(ShapeColour::Rgb(rgb)), _) => AutoValue::I4(swapped(*rgb) as i32),
                (None, ShapeKind::TextBox) => AutoValue::I4(0),
                _ => {
                    let shown = crate::shape_colour::resolve(&text_colour(shape), &theme);
                    let shown = shown.ok_or_else(|| AutoError::not_modelled("Font.Color of a colour no theme gives", SHAPES))?;
                    AutoValue::I4(swapped(shown.rgb) as i32)
                }
            },
            "ColorIndex" => {
                let shown = crate::shape_colour::resolve(&text_colour(shape), &theme);
                let shown = shown.ok_or_else(|| AutoError::not_modelled("Font.ColorIndex of a colour no theme gives", SHAPES))?;
                AutoValue::I4(super::chart_format::palette_index(&format!("{:06X}", shown.rgb & 0xff_ffff))?)
            }
            _ => return Err(AutoError::not_modelled(format!("{} of a shape's text", call.label()), SHAPES)),
          })
        })
    }

    /// A Forms button's font. The other controls draw their captions in the system's font.
    fn button_font_get(&self, target: &ObjectRef, call: &Call<'_>, id: u32) -> Reply {
        self.read_host(target, |session, sheet, _| {
            let control = Self::control_of(session, sheet, id)?;
            if control.kind != "Button" {
                // Its name is empty (Excel 16.0.20729).
                return if call.member.name == "Name" { Ok(AutoValue::text("")) } else { Err(Self::list_failed(call)) };
            }
            let font = control.look.font.clone().unwrap_or_else(|| plain_font(session.host().default_font_name()));
            Ok(match call.member.name.as_str() {
                "Bold" => AutoValue::Bool(font.bold),
                "Italic" => AutoValue::Bool(font.italic),
                "Strikethrough" => AutoValue::Bool(font.strike),
                "Size" => AutoValue::R8(font.size as f64 / 100.0),
                "Name" => AutoValue::text(&font.face),
                "Underline" => AutoValue::I4(if font.underline { 2 } else { -4142 }),
                "FontStyle" => AutoValue::text(match (font.bold, font.italic) {
                    (true, true) => "Bold Italic",
                    (true, false) => "Bold",
                    (false, true) => "Italic",
                    _ => "Regular",
                }),
                "Color" => AutoValue::R8(f64::from(swapped(font.colour))),
                "ColorIndex" => AutoValue::I4(super::chart_format::palette_index(&format!("{:06X}", font.colour))?),
                "Superscript" | "Subscript" | "OutlineFont" | "Shadow" => AutoValue::Bool(false),
                _ => return Err(AutoError::not_modelled(format!("{} of a Forms control", call.label()), SHAPES)),
            })
        })
    }

    fn button_font_put(&self, target: &ObjectRef, call: &Call<'_>, id: u32, value: &AutoValue) -> Reply {
        let face = self.read_host(target, |session, _, _| Ok(session.host().default_font_name().map(str::to_owned)))?;
        self.change_control(target, call, id, |control| {
            if control.kind != "Button" {
                return Err(Self::list_failed(call));
            }
            let font = control.look.font.get_or_insert_with(|| plain_font(face.as_deref()));
            match call.member.name.as_str() {
                "Bold" => font.bold = truth(value)?,
                "Italic" => font.italic = truth(value)?,
                "Strikethrough" => font.strike = truth(value)?,
                "Underline" => font.underline = match value {
                    AutoValue::Bool(on) => *on,
                    other => match geometry::integer(other)? {
                        -4142 => false,
                        2 => true,
                        _ => return Err(AutoError::not_modelled("Font.Underline of a button other than single", SHAPES)),
                    },
                },
                "Size" => {
                    let points = number(value)?;
                    if !(1.0..=409.0).contains(&points) {
                        return Err(AutoError::excel(1004, "Unable to set the Size property of the Font class"));
                    }
                    // A file holds twentieths of a point.
                    font.size = (points * 20.0).round() as i64 * 5;
                }
                "Name" => font.face = text_arg(value)?,
                "FontStyle" => {
                    let style = text_arg(value)?.to_ascii_lowercase();
                    (font.bold, font.italic) = (style.contains("bold"), style.contains("italic"));
                }
                "Color" => {
                    font.colour = swapped(u32::try_from(geometry::integer(value)?).ok().filter(|bgr| *bgr <= 0xff_ffff).ok_or_else(out_of_range)?);
                }
                "ColorIndex" => font.colour = match geometry::integer(value)? {
                    -4105 => 0,
                    index => super::chart_elements::palette_color(index).and_then(|rgb| u32::from_str_radix(&rgb, 16).ok())
                        .ok_or_else(|| AutoError::excel(1004, "Unable to set the ColorIndex property of the Font class"))?,
                },
                "OutlineFont" | "Shadow" | "Superscript" | "Subscript" if !truth(value)? => {}
                _ => return Err(AutoError::not_modelled(format!("{} of a Forms control", call.label()), SHAPES)),
            }
            Ok(())
        })
    }

    pub(super) fn drawing_font_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let value = one(call)?;
        if let Drawn::Control(id) = Self::drawn(target)? {
            return self.button_font_put(target, call, id, value);
        }
        let two = call.label().starts_with("Font2");
        self.change_fonts(target, call, |body| {
            let member = call.member.name.as_str();
            if two && super::shape_text::put_font2(body, member, value)? {
                return Ok(());
            }
            match member {
                "Bold" => body.bold = truth(value)?,
                "Italic" => body.italic = truth(value)?,
                "Strikethrough" => body.look.strike = Some(if truth(value)? { "sngStrike" } else { "noStrike" }.to_owned()),
                "Superscript" => body.look.baseline = Some(if truth(value)? { 30_000 } else { 0 }),
                "Subscript" => body.look.baseline = Some(if truth(value)? { -25_000 } else { 0 }),
                "Underline" => body.underline = match value {
                    // Only the numbers of XlUnderlineStyle (Excel 16.0.20729).
                    AutoValue::Bool(_) => return Err(AutoError::excel(1004, "Application-defined or object-defined error")),
                    other => match geometry::integer(other)? {
                        -4142 => false,
                        2 => true,
                        _ => return Err(AutoError::not_modelled("Font.Underline of a shape's text other than single", SHAPES)),
                    },
                },
                "Size" => {
                    let points = number(value)?;
                    if !(1.0..=4000.0).contains(&points) {
                        return Err(out_of_range());
                    }
                    body.size = (points * 100.0).round() as i64;
                }
                "Name" => body.face = super::shape_text::face(value)?,
                "FontStyle" => {
                    let style = text_arg(value)?.to_ascii_lowercase();
                    (body.bold, body.italic) = (style.contains("bold"), style.contains("italic"));
                }
                "Color" => {
                    let bgr = u32::try_from(geometry::integer(value)?).ok().filter(|bgr| *bgr <= 0xff_ffff).ok_or_else(out_of_range)?;
                    body.colour = Some(ShapeColour::Rgb(swapped(bgr)));
                }
                "ColorIndex" => match geometry::integer(value)? {
                    -4105 | -4142 => body.colour = None,
                    index => {
                        let colour = super::chart_elements::palette_color(index).and_then(|text| u32::from_str_radix(&text, 16).ok());
                        body.colour = Some(ShapeColour::Rgb(colour.ok_or_else(out_of_range)?));
                    }
                },
                // The macro recorder writes both as False.
                "OutlineFont" | "Shadow" if !two && !truth(value)? => {}
                _ => return Err(AutoError::not_modelled(format!("{} of a shape's text", call.label()), SHAPES)),
            }
            Ok(())
        })
    }

    /// `ColorFormat.RGB` of a shape's text.
    pub(super) fn text_colour_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { workbook, sheet, item: ReportItem::ShapeTextColour(id, part) } = &target.key else { return None };
        let item = part.map_or(ReportItem::Shape(*id), |part| ReportItem::ShapeTextPart(*id, part));
        let AutoValue::Object(font) = report(*workbook, *sheet, "Font", item) else { return None };
        Some(self.invoke_named(&font, "Color", call.member.invoke, &call.args))
    }

    /// XlHAlign and XlVAlign of a shape's text.
    fn frame_alignment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let across = call.member.name == "HorizontalAlignment";
        if let Drawn::Control(id) = Self::drawn(target)? {
            return self.read_host(target, |session, sheet, _| {
                let control = Self::control_of(session, sheet, id)?;
                // A check box has none (Excel 16.0.20729).
                if matches!(control.kind.as_str(), "CheckBox" | "Radio") {
                    return Err(AutoError::excel(1004, format!("Unable to get the {} property of the {} class", call.member.name, super::ownership::class_name(target))));
                }
                let look = &control.look;
                Ok(AutoValue::I4(match if across { &look.across } else { &look.down }.as_deref() {
                    Some("center") => -4108,
                    Some("right") => -4152,
                    Some("bottom") => -4107,
                    Some("justify") => -4130,
                    Some("distributed") => -4117,
                    _ if across => -4131,
                    _ => -4160,
                }))
            });
        }
        self.shape_body(target, |shape, body| Ok(AutoValue::I4(if across {
            let own = |held: &Option<String>| held.as_deref().unwrap_or("l").to_owned();
            if body.alignment.windows(2).any(|two| own(&two[0]) != own(&two[1])) {
                return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
            }
            match alignment(shape, body) { "ctr" => -4108, "r" => -4152, "just" => -4130, "dist" => -4117, _ => -4131 }
        } else {
            match body.anchor.as_deref() { Some("ctr") => -4108, Some("b") => -4107, Some("just") => -4130, Some("dist") => -4117, _ => -4160 }
        })))
    }

    fn frame_put_alignment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let across = call.member.name == "HorizontalAlignment";
        let asked = match (across, geometry::integer(one(call)?)?) {
            (_, -4108) => "ctr",
            (_, -4130) => "just",
            (_, -4117) => "dist",
            (true, -4131) => "l",
            (true, -4152) => "r",
            (false, -4160) => "t",
            (false, -4107) => "b",
            _ => return Err(out_of_range()),
        };
        if let Drawn::Control(id) = Self::drawn(target)? {
            return self.change_control(target, call, id, |control| {
                let side = match asked { "ctr" => "center", "just" => "justify", "dist" => "distributed", "l" => "left", "r" => "right", "t" => "top", _ => "bottom" };
                *(if across { &mut control.look.across } else { &mut control.look.down }) = Some(side.to_owned());
                Ok(())
            });
        }
        self.change_body(target, call, |shape, body| {
            if across {
                body.alignment = vec![Some(asked.to_owned()); shape.text.as_ref().map_or(1, |text| text.len().max(1))];
            } else {
                body.anchor = Some(asked.to_owned());
            }
            Ok(())
        })
    }

    // --- Forms controls -----------------------------------------------------------------------------

    fn controls_of_class(&self, target: &ObjectRef) -> Result<Vec<FormControl>, AutoError> {
        let ReportItem::Controls(class) = Self::report_key(target)?.2 else { return Err(gone()) };
        let kind = control_class(class_number(class)).expect("a class has a kind").1;
        self.read_host(target, |session, sheet, _| {
            Ok(session.host().model().definitions().controls(sheet).iter().filter(|control| control.kind == kind).cloned().collect())
        })
    }

    /// One edit of the sheet's controls.
    fn change_controls(
        &self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut Vec<FormControl>) -> Result<(), AutoError>,
    ) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        self.drawing_edits(call, |session| {
            let held = session.host().model().definitions().controls(sheet);
            let mut controls = held.to_vec();
            change(&mut controls)?;
            Ok(if controls == held { Vec::new() } else { vec![CellEdit::Controls { sheet, controls }] })
        })
    }

    pub(super) fn change_control(
        &self, target: &ObjectRef, call: &Call<'_>, id: u32, change: impl Fn(&mut FormControl) -> Result<(), AutoError>,
    ) -> Reply {
        self.change_controls(target, call, |controls| change(controls.iter_mut().find(|control| control.id == id).ok_or_else(gone)?))
    }

    pub(super) fn drawing_edits(&self, call: &Call<'_>, mut make: impl FnMut(&HostSession) -> Result<Vec<CellEdit>, AutoError>) -> Reply {
        self.with_write(|session| {
            let edits = make(session)?;
            if edits.is_empty() {
                return Ok(AutoValue::Empty);
            }
            let receipt = session.execute(SessionCommand::Edit { edits });
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(format!("{}: {error}", call.label()), SHAPES));
            }
            Self::settle(session, receipt.recalc, call)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// A chart taken off the sheet, by its name.
    pub(super) fn delete_drawing(&self, target: &ObjectRef, call: &Call<'_>, name: &AutoValue) -> Reply {
        let (name, (_, sheet, _)) = (text_arg(name)?, Self::report_key(target)?);
        self.drawing_edits(call, |session| {
            session.prepare_objects(sheet, &crate::ObjectsChange::Delete(vec![name.clone()]))
                .map_err(|error| AutoError::not_modelled(format!("{}: {error}", call.label()), SHAPES))
        })
    }

    pub(super) fn drop_control(&self, target: &ObjectRef, call: &Call<'_>, id: u32) -> Reply {
        self.change_controls(target, call, |controls| {
            let at = controls.iter().position(|control| control.id == id).ok_or_else(gone)?;
            controls.remove(at);
            Ok(())
        })
    }

    /// A Forms control moved or sized.
    pub(super) fn control_put_side(&self, target: &ObjectRef, call: &Call<'_>, side: Side) -> Reply {
        let id = self.control_only(target)?;
        let value = number(one(call)?)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.drawing_edits(call, |session| {
            let mut controls = session.host().model().definitions().controls(sheet).to_vec();
            let control = controls.iter_mut().find(|control| control.id == id).ok_or_else(gone)?;
            let (left, top, width, height) = session.host().control_rectangle(sheet, control);
            let mut place = [left, top, width, height];
            // One that keeps its proportions takes its other side along.
            let (own, other) = (place[side as usize], side as usize ^ 1);
            if control.lock_aspect && matches!(side, Side::Width | Side::Height) && own > 0.0 {
                place[other] *= value / own;
            }
            place[side as usize] = value;
            control.anchor = control_anchor(session, sheet, place, control.edit_as.as_deref())?;
            Ok(vec![CellEdit::Controls { sheet, controls }])
        })
    }

    fn add_control(&self, target: &ObjectRef, call: &Call<'_>, class: ControlClass, place: [f64; 4]) -> Result<u32, AutoError> {
        let (_, sheet, _) = Self::report_key(target)?;
        let (_, kind, words) = control_class(class_number(class)).expect("a class has a kind");
        let place = turned(place);
        let mut added = None;
        self.drawing_edits(call, |session| {
            self.guard_drawing_objects(session, sheet)?;
            let definitions = session.host().model().definitions();
            let mut controls = definitions.controls(sheet).to_vec();
            let id = session.host().next_control_id(sheet);
            added = Some(id);
            let name = format!("{words} {}", id % 1024);
            // A new button, label or spinner grows with its cells, the others only move (Excel 16.0.20729).
            let follows = if matches!(kind, "Button" | "Label" | "Spin") { "twoCell" } else { "oneCell" };
            controls.push(FormControl {
                id,
                name: name.clone(),
                anchor: control_anchor(session, sheet, place, Some(follows))?,
                edit_as: Some(follows.into()),
                kind: kind.to_owned(),
                caption: matches!(kind, "Button" | "CheckBox" | "Radio" | "GBox" | "Label").then_some(name),
                hidden: false,
                checked: None,
                link: None,
                range: None,
                value: None,
                min: None,
                max: (kind == "Spin").then_some(30_000),
                increment: None,
                page: None,
                selected: None,
                drop_lines: None,
                horizontal: kind == "Scroll" && place[2] > place[3],
                flat: false,
                macro_name: None,
                prints: kind != "Button",
                locked: true,
                lock_aspect: false,
                look: if kind == "Button" {
                    ControlLook {
                        font: Some(plain_font(session.host().default_font_name())),
                        across: Some("center".into()),
                        down: Some("center".into()),
                    }
                } else {
                    ControlLook::default()
                },
                disabled: false,
                description: None,
                list: ControlList::default(),
            });
            // It lies over all the others.
            let host = session.host();
            let order = host.drawing_order(sheet).into_iter().map(|item| host.drawn_object(sheet, item));
            let order = order.chain([DrawnObject::Control(id)]).collect();
            Ok(vec![CellEdit::Controls { sheet, controls }, CellEdit::Stacking { sheet, order }])
        })?;
        added.ok_or_else(gone)
    }

    /// A list's member that Excel refuses.
    fn list_failed(call: &Call<'_>) -> AutoError {
        let class = &Descriptor::get().ty(call.interface).name;
        AutoError::excel(1004, match call.member.invoke {
            Method if call.member.name != "List" && call.member.name != "Selected" => format!("{} method of {class} class failed", call.member.name),
            Put => format!("Unable to set the {} property of the {class} class", call.member.name),
            _ => format!("Unable to get the {} property of the {class} class", call.member.name),
        })
    }

    /// Which items of a list are chosen.
    fn control_chosen(&self, target: &ObjectRef) -> Result<Vec<bool>, AutoError> {
        let id = self.control_only(target)?;
        self.read_host(target, |session, sheet, _| {
            let shown = session.host().displayed_form_control(sheet, id).ok_or_else(gone)?;
            let list = &shown.view.control.list;
            Ok((0..shown.view.items.len()).map(|at| match list.choice {
                Some(_) => list.chosen.contains(&(at as u32 + 1)),
                None => shown.selected == Some(at),
            }).collect())
        })
    }

    /// A change to the items of a list or combo box. One that had an input range loses it, and starts without items.
    fn change_items(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut Vec<String>) -> Result<(), AutoError>) -> Reply {
        let id = self.control_only(target)?;
        self.change_control(target, call, id, |control| {
            if !matches!(control.kind.as_str(), "List" | "Drop") {
                return Err(Self::list_failed(call));
            }
            control.range = None;
            change(&mut control.list.items)?;
            let count = control.list.items.len();
            control.selected = control.selected.filter(|at| usize::try_from(*at).is_ok_and(|at| at <= count));
            control.list.chosen.retain(|at| *at as usize <= count);
            Ok(())
        })
    }

    /// `List = Array(...)`, or `List(3) = "x"`.
    fn control_put_items(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        match call.args.as_slice() {
            [AutoValue::Array(array)] => {
                let items = array.values.iter().map(text_arg).collect::<Result<Vec<_>, _>>()?;
                self.change_items(target, call, |held| {
                    held.clone_from(&items);
                    Ok(())
                })
            }
            [value] => {
                let text = text_arg(value)?;
                self.change_items(target, call, |held| {
                    *held = vec![text.clone()];
                    Ok(())
                })
            }
            [at, value] => {
                let (at, text) = (geometry::integer(at)?, text_arg(value)?);
                self.change_items(target, call, |held| {
                    let item = usize::try_from(at - 1).ok().and_then(|at| held.get_mut(at)).ok_or_else(|| Self::list_failed(call))?;
                    item.clone_from(&text);
                    Ok(())
                })
            }
            _ => Err(geometry::bad_count()),
        }
    }

    fn control_items(&self, target: &ObjectRef) -> Result<Vec<String>, AutoError> {
        let id = self.control_only(target)?;
        self.read_host(target, |session, sheet, _| {
            session.host().displayed_form_control(sheet, id).map(|shown| shown.view.items).ok_or_else(gone)
        })
    }

    fn control_fact(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let id = self.control_only(target)?;
        self.read_host(target, |session, sheet, _| {
            let control = Self::control_of(session, sheet, id)?.clone();
            // What the file states of a control needs no cell.
            let shown = matches!(call.member.name.as_str(), "Value" | "_Default" | "ListIndex" | "ListCount")
                .then(|| session.host().displayed_form_control(sheet, id))
                .flatten();
            let list = matches!(control.kind.as_str(), "List" | "Drop");
            let refused = || Self::list_failed(call);
            let whole = |value: i64| AutoValue::I4(i32::try_from(value).unwrap_or(i32::MAX));
            let selected = shown.as_ref().map_or(control.selected.unwrap_or(0), |shown| shown.selected.map_or(0, |at| at as i64 + 1));
            Ok(match call.member.name.as_str() {
                "Value" | "_Default" => match control.kind.as_str() {
                    // xlOn 1, xlOff -4146, xlMixed 2.
                    "CheckBox" | "Radio" => AutoValue::I4(match shown.as_ref().map_or(control.checked.as_deref().unwrap_or("Unchecked"), |shown| &shown.checked) {
                        "Checked" => 1,
                        "Mixed" => 2,
                        _ => -4146,
                    }),
                    "Scroll" | "Spin" => whole(shown.map_or(control.value.unwrap_or(0), |shown| shown.value)),
                    _ if list => whole(selected),
                    _ => return Err(refused()),
                },
                // A list of several choices has no one place (Excel 16.0.20729).
                "ListIndex" if list && control.list.choice.is_some() => return Err(refused()),
                "ListIndex" if list => whole(selected),
                "ListCount" if list => whole(shown.map_or(0, |shown| shown.view.items.len() as i64)),
                "LinkedCell" => AutoValue::text(&control.link.as_deref().map_or_else(String::new, |text| session.host().shown_control_reference(text, sheet))),
                "ListFillRange" if list => AutoValue::text(&control.range.as_deref().map_or_else(String::new, |text| session.host().shown_control_reference(text, sheet))),
                "Min" => whole(control.min.unwrap_or(0)),
                "Max" => whole(control.max.unwrap_or(100)),
                "SmallChange" => whole(control.increment.unwrap_or(1)),
                "LargeChange" => whole(control.page.unwrap_or(10)),
                "DropDownLines" if control.kind == "Drop" => whole(control.drop_lines.unwrap_or(8)),
                _ => return Err(refused()),
            })
        })
    }

    fn control_put_fact(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let id = self.control_only(target)?;
        let value = one(call)?;
        let member = call.member.name.as_str();
        let refused = || Self::list_failed(call);
        if matches!(member, "Value" | "_Default" | "ListIndex") {
            return self.control_put_value(target, call, id, value);
        }
        let mut cells = None;
        if matches!(member, "LinkedCell" | "ListFillRange") {
            let text = text_arg(value)?.trim_start_matches('=').to_owned();
            self.read_host(target, |session, sheet, _| {
                if !text.is_empty() {
                    cells = Some(session.host().stored_reference(&text, sheet).ok_or_else(|| {
                        AutoError::not_modelled(format!("{} with cells inserted since the workbook was opened", call.label()), "dc-3zb90")
                    })?);
                }
                Ok(AutoValue::Empty)
            })?;
        }
        self.change_control(target, call, id, |control| {
            let ranged = matches!(control.kind.as_str(), "Scroll" | "Spin");
            let list = matches!(control.kind.as_str(), "List" | "Drop");
            let whole = || geometry::integer(value).and_then(|number| if (0..=30_000).contains(&number) { Ok(Some(number)) } else { Err(refused()) });
            match member {
                "LinkedCell" if !matches!(control.kind.as_str(), "Button" | "GBox" | "Label") => control.link = cells.clone(),
                "ListFillRange" if list => {
                    control.range = cells.clone();
                    control.list.items.clear();
                }
                "Min" if ranged => control.min = whole()?,
                "Max" if ranged => control.max = whole()?,
                "SmallChange" if ranged => control.increment = whole()?,
                "LargeChange" if control.kind == "Scroll" => control.page = whole()?,
                "DropDownLines" if control.kind == "Drop" => control.drop_lines = whole()?,
                _ => return Err(refused()),
            }
            Ok(())
        })
    }

    /// The value a person would give it: into the linked cell where there is one.
    fn control_put_value(&self, target: &ObjectRef, call: &Call<'_>, id: u32, value: &AutoValue) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        let asked = match value {
            AutoValue::Bool(on) => i64::from(*on),
            other => geometry::integer(other)?,
        };
        self.drawing_edits(call, |session| {
            let host = session.host();
            let kind = Self::control_of(session, sheet, id)?.kind.clone();
            let shown = host.displayed_form_control(sheet, id).ok_or_else(gone)?;
            let used = match kind.as_str() {
                "CheckBox" | "Radio" => {
                    let on = match asked { 1 | -1 => true, 0 | -4146 => false, _ => return Err(out_of_range()) };
                    if (shown.checked == "Checked") == on {
                        return Ok(Vec::new());
                    }
                    if kind == "Radio" && !on {
                        return Err(AutoError::not_modelled("OptionButton.Value = xlOff", SHAPES));
                    }
                    ControlUse::Press
                }
                "List" | "Drop" => {
                    // 0 takes the choice away.
                    let item = u32::try_from(asked).ok().filter(|item| *item as usize <= shown.view.items.len());
                    ControlUse::Choose(item.ok_or_else(|| Self::list_failed(call))?)
                }
                "Scroll" => ControlUse::Value(asked),
                "Spin" if shown.link.is_none() => {
                    let mut controls = host.model().definitions().controls(sheet).to_vec();
                    let control = controls.iter_mut().find(|control| control.id == id).ok_or_else(gone)?;
                    let (least, most) = (control.min.unwrap_or(0), control.max.unwrap_or(100));
                    control.value = Some(asked.clamp(least, most.max(least)));
                    return Ok(vec![CellEdit::Controls { sheet, controls }]);
                }
                _ => return Err(AutoError::not_modelled(call.label(), SHAPES)),
            };
            // A locked cell of a protected sheet stays as it is, without an error.
            let mut edits = host.set_form_control(sheet, id, used).ok_or_else(gone)?;
            session.write_to_linked(&mut edits, crate::Editor::Program);
            edits.retain(|edit| !matches!(edit, CellEdit::Set { at, .. } if self.guard_locked(session, &ReferenceLike::cell(*at)).is_err()));
            Ok(edits)
        })
    }
}

fn collection_name(class: ControlClass) -> &'static str {
    COLLECTIONS.iter().find(|(_, held)| *held == class).map_or("Buttons", |(name, _)| name)
}

/// The anchor that the file states for a control in this place: rows and columns of this session move it there.
/// A new chart or control of a negative size lies to the left of its place, or above it (Excel 16.0.20729).
pub(super) fn turned([left, top, width, height]: [f64; 4]) -> [f64; 4] {
    [left + width.min(0.0), top + height.min(0.0), width.abs(), height.abs()]
}

fn control_anchor(session: &HostSession, sheet: SheetId, [left, top, width, height]: [f64; 4], edit_as: Option<&str>) -> Result<ChartAnchor, AutoError> {
    if ![left, top, width, height].into_iter().all(|side| side.is_finite() && (0.0..=1.0e7).contains(&side)) {
        return Err(out_of_range());
    }
    let host = session.host();
    let now = ChartAnchor::TwoCell { from: host.point_at(sheet, left, top), to: host.point_at(sheet, left + width, top + height) };
    Ok(host.stored_anchor(sheet, &now, edit_as).unwrap_or(now))
}

/// The alignment of the first paragraph.
fn alignment<'a>(_: &Shape, body: &'a ShapeBody) -> &'a str {
    body.alignment.first().and_then(|held| held.as_deref()).unwrap_or("l")
}

/// The font of a button made by a macro, and of one whose file states none: the workbook's own, in 11 points.
fn plain_font(face: Option<&str>) -> ControlFont {
    ControlFont { face: face.unwrap_or("Calibri").to_owned(), size: 1100, bold: false, italic: false, underline: false, strike: false, colour: 0 }
}

/// `RRGGBB` and the BGR number VBA uses, each from the other.
fn swapped(colour: u32) -> u32 {
    (colour & 0xff) << 16 | colour & 0xff00 | colour >> 16 & 0xff
}

pub(super) fn transparency(colour: &ShapeColour) -> f64 {
    let ShapeColour::Modified(_, modifiers) = colour else { return 0.0 };
    modifiers.iter().find(|(name, _)| name == "alpha").map_or(0.0, |(_, alpha)| 1.0 - *alpha as f64 / 100_000.0)
}

pub(super) fn with_transparency(colour: ShapeColour, clear: f64) -> ShapeColour {
    let (base, mut modifiers) = match colour {
        ShapeColour::Modified(base, modifiers) => (base, modifiers),
        plain => (Box::new(plain), Vec::new()),
    };
    modifiers.retain(|(name, _)| name != "alpha");
    if clear > 0.0 {
        modifiers.push(("alpha".to_owned(), ((1.0 - clear) * 100_000.0).round() as i64));
    }
    if modifiers.is_empty() { *base } else { ShapeColour::Modified(base, modifiers) }
}

/// MsoLineDashStyle and DrawingML's preset dashes.
pub(super) const DASHES: &[(i32, &str)] = &[
    (1, "solid"), (10, "sysDash"), (11, "sysDot"), (12, "sysDashDot"), (4, "dash"), (5, "dashDot"), (6, "lgDashDotDot"), (7, "lgDash"), (8, "lgDashDot"),
    // The square and the round dots of older versions, which read as the ones above.
    (2, "sysDash"), (3, "sysDot"),
];

/// MsoArrowheadStyle and DrawingML's line ends.
const ARROWS: &[(i32, &str)] = &[(1, "none"), (2, "triangle"), (3, "arrow"), (4, "stealth"), (5, "diamond"), (6, "oval")];
