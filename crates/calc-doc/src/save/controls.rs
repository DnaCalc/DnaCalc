//! New legacy form controls (dc-e7rzb, dc-yddnw): a sheet's scroll bars, spinners, buttons, check and option boxes, list
//! and combo boxes, group boxes and labels authored with
//! `SetControls`, written in the form Excel's files use: the worksheet's `controls` (a `control` with its
//! `controlPr` anchor, in the `x14` alternate content), one `ctrlProp` part per control (`formControlPr`), and the
//! legacy VML drawing (`legacyDrawing`) holding each control's shape. A sheet that already has a `controls` is not
//! written here (stored controls are edited in `controls_edit`); a sheet with a legacy drawing (notes) gets the
//! controls' shapes appended to it (dc-wgh7b).

use super::{SaveRefusal, author::Changes, parts, text::attribute_value};
use crate::{load::MAIN_NAMESPACE, opc::Package};
use calc_doc_model::{ChartAnchor, FormControl, file_macro};

pub(super) const REL_ATTR: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(super) const VML_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
const CTRL_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/ctrlProp";
pub(super) const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
pub(super) const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
pub(super) const XDR: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";

fn refuse(sheet: &str, detail: impl Into<String>) -> SaveRefusal {
    SaveRefusal::ChartNotModelled { part: sheet.into(), detail: detail.into(), owner: "dc-wgh7b" }
}

pub(super) fn quoted(value: &str) -> String {
    let mut out = Vec::new();
    attribute_value(value, &mut out);
    String::from_utf8(out).expect("attribute text is UTF-8")
}

pub(super) fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

const KINDS: [&str; 9] = ["Scroll", "Spin", "Button", "CheckBox", "Radio", "List", "Drop", "GBox", "Label"];

fn has_caption(kind: &str) -> bool {
    matches!(kind, "Button" | "CheckBox" | "Radio" | "GBox" | "Label")
}

/// The `x:ClientData ObjectType` of a kind.
fn vml_kind(kind: &str) -> &str {
    if kind == "CheckBox" { "Checkbox" } else { kind }
}

/// Whether `control` can be written. A stored control keeps the fields it was read with, whatever its kind holds; only
/// the fields changed from `stored` must belong to the kind.
pub(super) fn check(sheet: &str, control: &FormControl, stored: Option<&FormControl>) -> Result<(), SaveRefusal> {
    let mut probe = control.clone();
    if let Some(old) = stored {
        macro_rules! unchanged {
            ($($field:ident => $empty:expr),*) => {$( if old.$field == control.$field { probe.$field = $empty; } )*};
        }
        unchanged!(value => None, min => None, max => None, increment => None, page => None, horizontal => false,
            checked => None, range => None, selected => None, drop_lines => None, caption => None, link => None,
            look => Default::default(), list => Default::default());
    }
    check_fields(sheet, control, &probe)
}

fn check_fields(sheet: &str, whole: &FormControl, control: &FormControl) -> Result<(), SaveRefusal> {
    let kind = control.kind.as_str();
    if !KINDS.contains(&kind) {
        return Err(refuse(sheet, format!("Authoring a {} form control is not modelled", control.kind)));
    }
    if !(1025..=u32::MAX - 1).contains(&control.id) {
        return Err(refuse(sheet, "A form control's shape id starts at 1025"));
    }
    let ranged = matches!(kind, "Scroll" | "Spin");
    let listed = matches!(kind, "List" | "Drop");
    if !ranged
        && (control.value.is_some()
            || control.min.is_some()
            || control.max.is_some()
            || control.increment.is_some()
            || control.page.is_some()
            || control.horizontal)
    {
        return Err(refuse(sheet, format!("A {kind} form control has no value, limits, steps or direction")));
    }
    if control.horizontal && kind != "Scroll" {
        return Err(refuse(sheet, "Only a scroll bar can be horizontal"));
    }
    if control.checked.is_some() && !matches!(kind, "CheckBox" | "Radio") {
        return Err(refuse(sheet, format!("A {kind} form control has no checked state")));
    }
    if control.checked.as_deref().is_some_and(|c| !matches!(c, "Checked" | "Mixed")) {
        return Err(refuse(sheet, "A checked state is Checked or Mixed (absent when unchecked)"));
    }
    if (control.range.is_some() || control.selected.is_some()) && !listed {
        return Err(refuse(sheet, format!("A {kind} form control has no input range or selection")));
    }
    if control.list != Default::default() && !listed || (control.list.choice.is_some() || !control.list.chosen.is_empty()) && kind != "List" {
        return Err(refuse(sheet, format!("A {kind} form control has no such list of items")));
    }
    if control.drop_lines.is_some() && kind != "Drop" {
        return Err(refuse(sheet, "Only a combo box has drop-down lines"));
    }
    if control.caption.is_some() && !has_caption(kind) {
        return Err(refuse(sheet, format!("A {kind} form control has no caption")));
    }
    if control.link.is_some() && matches!(kind, "Button" | "GBox" | "Label") {
        return Err(refuse(sheet, format!("A {kind} form control has no linked cell")));
    }
    if control.look.font.is_some() && kind != "Button" {
        return Err(refuse(sheet, format!("The caption of a {kind} form control has no font of its own")));
    }
    if control.look.font.as_ref().is_some_and(|font| !(100..=40_900).contains(&font.size) || font.face.is_empty()) {
        return Err(refuse(sheet, "A form control's font has a name and 1 to 409 points"));
    }
    if [&control.look.across, &control.look.down].into_iter().flatten().any(|side| {
        !matches!(side.as_str(), "left" | "right" | "top" | "bottom" | "center" | "justify" | "distributed")
    }) {
        return Err(refuse(sheet, "A form control's caption stands at a side no file has"));
    }
    let control = whole;
    if !matches!(control.anchor, ChartAnchor::TwoCell { .. }) {
        return Err(refuse(sheet, "A form control is anchored between two cells"));
    }
    for text in [Some(&control.name), control.caption.as_ref(), control.link.as_ref(), control.range.as_ref(), control.macro_name.as_ref(), control.look.font.as_ref().map(|font| &font.face)]
        .into_iter()
        .flatten()
        .chain(&control.list.items)
    {
        if !super::shapes::valid_text(text) {
            return Err(refuse(sheet, "A form control's text holds a character a file cannot"));
        }
    }
    Ok(())
}

/// The radio buttons that start a group: the first of those inside each group box (by anchor), and of those in none.
pub(super) fn first_buttons(controls: &[FormControl]) -> Vec<u32> {
    let corners = |c: &FormControl| match &c.anchor {
        ChartAnchor::TwoCell { from, to } => ((from.column, from.row), (to.column, to.row)),
        _ => unreachable!("checked"),
    };
    let container = |radio: &FormControl| {
        let ((c0, r0), (c1, r1)) = corners(radio);
        controls
            .iter()
            .filter(|g| g.kind == "GBox")
            .filter(|g| {
                let ((gc0, gr0), (gc1, gr1)) = corners(g);
                gc0 <= c0 && gr0 <= r0 && gc1 >= c1 && gr1 >= r1
            })
            .map(|g| g.id)
            .last()
    };
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for radio in controls.iter().filter(|c| c.kind == "Radio") {
        let group = container(radio);
        if !seen.contains(&group) {
            seen.push(group);
            out.push(radio.id);
        }
    }
    out
}

/// The hidden shape of a control in the sheet's drawing, as Excel writes it: its place there is the control's place in the
/// order of all the sheet's objects.
pub(super) fn twin(control: &FormControl) -> Vec<u8> {
    let ChartAnchor::TwoCell { from, to } = &control.anchor else { return Vec::new() };
    let point = |tag: &str, p: &calc_doc_model::DrawingPoint| {
        format!(
            "<xdr:{tag}><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:{tag}>",
            p.column, p.column_offset, p.row, p.row_offset
        )
    };
    let edit_as = control.edit_as.as_deref().map_or_else(String::new, |how| format!(" editAs={}", quoted(how)));
    let print = if control.prints { "" } else { " fPrintsWithSheet=\"0\"" };
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\">\
         <xdr:twoCellAnchor xmlns:xdr=\"{XDR}\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"{edit_as}>{}{}\
         <xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name={} hidden=\"1\"><a:extLst>\
         <a:ext uri=\"{{63B3BB69-23CF-44E3-9099-C40C66FF867C}}\"><a14:compatExt spid=\"_x0000_s{id}\"/></a:ext></a:extLst></xdr:cNvPr>\
         <xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData{print}/></xdr:twoCellAnchor></mc:Choice>\
         <mc:Fallback/></mc:AlternateContent>",
        point("from", from), point("to", to), quoted(&control.name), id = control.id,
    ).into_bytes()
}

fn anchor(control: &FormControl) -> (String, String) {
    let ChartAnchor::TwoCell { from, to } = &control.anchor else { unreachable!("checked") };
    (sheet_anchor(from, to, control.edit_as.as_deref()), vml_points(from, to))
}

/// The `anchor` of a worksheet's `controlPr`.
pub(super) fn sheet_anchor(from: &calc_doc_model::DrawingPoint, to: &calc_doc_model::DrawingPoint, edit_as: Option<&str>) -> String {
    let point = |p: &calc_doc_model::DrawingPoint| {
        format!(
            "<xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff>",
            p.column, p.column_offset, p.row, p.row_offset
        )
    };
    // The marker children are in the spreadsheetDrawing namespace (Excel 16.0.20625 refuses the file when they are in the
    // worksheet namespace), so the prefix is declared where it is used.
    format!(
        "<anchor{}><from xmlns:xdr=\"{XDR}\">{}</from><to xmlns:xdr=\"{XDR}\">{}</to></anchor>",
        match edit_as {
            None => " moveWithCells=\"1\" sizeWithCells=\"1\"",
            Some("oneCell") => " moveWithCells=\"1\"",
            Some(_) => "",
        },
        point(from),
        point(to)
    )
}

/// VML's x:Anchor: left column, offset, top row, offset, right column, offset, bottom row, offset (in pixels).
pub(super) fn vml_points(from: &calc_doc_model::DrawingPoint, to: &calc_doc_model::DrawingPoint) -> String {
    let pixels = |emu: i64| emu / 9525;
    format!(
        "{}, {}, {}, {}, {}, {}, {}, {}",
        from.column,
        pixels(from.column_offset),
        from.row,
        pixels(from.row_offset),
        to.column,
        pixels(to.column_offset),
        to.row,
        pixels(to.row_offset)
    )
}

pub(super) fn vml_anchor(control: &FormControl) -> String {
    anchor(control).1
}

pub(crate) fn control_prop(control: &FormControl, first: bool) -> String {
    let mut out = format!("<formControlPr xmlns=\"{X14}\" objectType=\"{}\"", control.kind);
    for (name, value) in [
        ("val", control.value),
        ("min", control.min),
        ("max", control.max),
        ("inc", control.increment),
        ("page", control.page),
    ] {
        if let Some(value) = value {
            out.push_str(&format!(" {name}=\"{value}\""));
        }
    }
    for (name, value) in [("sel", control.selected), ("dropLines", control.drop_lines)] {
        if let Some(value) = value {
            out.push_str(&format!(" {name}=\"{value}\""));
        }
    }
    if let Some(checked) = &control.checked {
        out.push_str(&format!(" checked={}", quoted(checked)));
    }
    if first {
        out.push_str(" firstButton=\"1\"");
    }
    if control.flat {
        out.push_str(" noThreeD=\"1\"");
    }
    if control.horizontal {
        out.push_str(" horiz=\"1\"");
    }
    if let Some(link) = &control.link {
        out.push_str(&format!(" fmlaLink={}", quoted(link)));
    }
    if let Some(range) = &control.range {
        out.push_str(&format!(" fmlaRange={}", quoted(range)));
    }
    for (name, side) in [("textHAlign", &control.look.across), ("textVAlign", &control.look.down)] {
        if let Some(side) = side {
            out.push_str(&format!(" {name}={}", quoted(side)));
        }
    }
    if let Some(choice) = &control.list.choice {
        out.push_str(&format!(" seltype={}", quoted(choice)));
    }
    if !control.list.chosen.is_empty() {
        out.push_str(&format!(" multiSel=\"{}\"", chosen(control)));
    }
    if control.list.items.is_empty() {
        out.push_str("/>");
    } else {
        out.push_str(&format!(">{}</formControlPr>", item_list(control)));
    }
    out
}

/// The numbers of the chosen items as a file lists them.
pub(super) fn chosen(control: &FormControl) -> String {
    control.list.chosen.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// The `itemLst` of a control's own items; nothing without any.
pub(super) fn item_list(control: &FormControl) -> String {
    if control.list.items.is_empty() {
        return String::new();
    }
    let items: String = control.list.items.iter().map(|item| format!("<item val={}/>", quoted(item))).collect();
    format!("<itemLst xmlns=\"{X14}\">{items}</itemLst>")
}

/// How a control follows its cells, in its client data: what is there says what it does not do.
pub(super) fn vml_follows(edit_as: Option<&str>) -> &'static str {
    match edit_as {
        None => "",
        Some("oneCell") => "<x:SizeWithCells/>",
        Some(_) => "<x:MoveWithCells/><x:SizeWithCells/>",
    }
}

pub(crate) fn vml_shape(control: &FormControl, first: bool) -> String {
    let (_, vml_anchor) = anchor(control);
    // These elements say that it does not move or size with its cells.
    let mut data = String::from(vml_follows(control.edit_as.as_deref()));
    data.push_str(&format!("<x:Anchor>{vml_anchor}</x:Anchor>{}", if control.locked { "" } else { "<x:Locked>False</x:Locked>" }));
    if let Some(macro_name) = &control.macro_name {
        data.push_str(&format!("<x:FmlaMacro>{}</x:FmlaMacro>", escape(&file_macro(macro_name))));
    }
    if let Some(link) = &control.link {
        data.push_str(&format!("<x:FmlaLink>{}</x:FmlaLink>", escape(link)));
    }
    for (tag, value) in [
        ("Val", control.value),
        ("Min", control.min),
        ("Max", control.max),
        ("Inc", control.increment),
        ("Page", control.page),
    ] {
        if let Some(value) = value {
            data.push_str(&format!("<x:{tag}>{value}</x:{tag}>"));
        }
    }
    if let Some(range) = &control.range {
        data.push_str(&format!("<x:FmlaRange>{}</x:FmlaRange>", escape(range)));
    }
    if let Some(selected) = control.selected {
        data.push_str(&format!("<x:Sel>{selected}</x:Sel>"));
    }
    for item in &control.list.items {
        data.push_str(&format!("<x:ListItem>{}</x:ListItem>", escape(item)));
    }
    if !control.list.chosen.is_empty() {
        data.push_str(&format!("<x:MultiSel>{}</x:MultiSel>", chosen(control)));
    }
    if control.selected.is_some() || control.list.choice.is_some() {
        data.push_str(&format!("<x:SelType>{}</x:SelType>", vml_side(control.list.choice.as_deref().unwrap_or("single"))));
    }
    if control.disabled {
        data.push_str("<x:Disabled/>");
    }
    if control.kind == "Drop" {
        data.push_str("<x:DropStyle>Combo</x:DropStyle>");
    }
    if let Some(lines) = control.drop_lines {
        data.push_str(&format!("<x:DropLines>{lines}</x:DropLines>"));
    }
    match control.checked.as_deref() {
        Some("Checked") => data.push_str("<x:Checked>1</x:Checked>"),
        Some("Mixed") => data.push_str("<x:Checked>2</x:Checked>"),
        _ => {}
    }
    if first {
        data.push_str("<x:FirstButton/>");
    }
    if control.horizontal {
        data.push_str("<x:Horiz/>");
    }
    if control.flat {
        data.push_str("<x:NoThreeD/>");
    }
    for (name, side) in [("TextHAlign", &control.look.across), ("TextVAlign", &control.look.down)] {
        if let Some(side) = side {
            data.push_str(&format!("<x:{name}>{}</x:{name}>", vml_side(side)));
        }
    }
    let text = match &control.caption {
        Some(_) if has_caption(&control.kind) => {
            format!("<v:textbox style=\"mso-direction-alt:auto\" o:singleclick=\"f\">{}</v:textbox>", vml_text(control))
        }
        _ => String::new(),
    };
    let (fill, stroke) = if matches!(control.kind.as_str(), "Button" | "GBox") { ("", "") } else { (" filled=\"f\" fillcolor=\"window [65]\"", " stroked=\"f\" strokecolor=\"windowText [64]\"") };
    let visibility = if control.hidden { ";visibility:hidden" } else { "" };
    format!(
        "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t201\"{alt} style=\"position:absolute;margin-left:0;margin-top:0;width:15pt;height:60pt;z-index:1;mso-wrap-style:tight{visibility}\" o:insetmode=\"auto\"{fill}{stroke} o:preferrelative=\"t\"><v:path o:connecttype=\"none\"/>{text}<o:lock v:ext=\"edit\" rotation=\"t\"{shape}/><x:ClientData ObjectType=\"{kind}\">{data}</x:ClientData></v:shape>",
        id = control.id,
        kind = vml_kind(&control.kind),
        shape = if control.lock_aspect { " aspectratio=\"t\"" } else { "" },
        alt = control.description.as_ref().map(|text| format!(" alt={}", quoted(text))).unwrap_or_default(),
    )
}

/// A side of `textHAlign` or `textVAlign` as the legacy drawing writes it: with a capital.
pub(super) fn vml_side(side: &str) -> String {
    let mut letters = side.chars();
    letters.next().map(|first| first.to_ascii_uppercase().to_string() + letters.as_str()).unwrap_or_default()
}

/// How the text of the legacy drawing's `div` stands.
pub(super) fn div_side(control: &FormControl) -> &str {
    match control.look.across.as_deref() {
        Some("distributed") => "justify",
        Some(side) => side,
        None if control.kind == "Button" => "center",
        None => "left",
    }
}

/// The caption of `control` as the text of a legacy drawing, which is HTML: a line ends with `<br>`, as Excel writes it.
/// HTML takes several spaces for one, and those at an end of a line for none. Excel writes them in a `span` of their own,
/// all but the last one nonbreaking, and one space at the start as a nonbreaking one; a plain one there would be lost.
pub(super) fn vml_caption(control: &FormControl) -> String {
    let caption = escape(control.caption.as_deref().unwrap_or_default()).replace("\r\n", "\n");
    let count_lines = caption.split('\n').count();
    let lines = caption.split('\n').enumerate().map(|(number, line)| {
        let mut text = String::new();
        let mut rest = line;
        while let Some(at) = rest.find(' ') {
            let count = rest[at..].bytes().take_while(|byte| *byte == b' ').count();
            let after = &rest[at + count..];
            text.push_str(&rest[..at]);
            let ends_line = after.is_empty() && number + 1 < count_lines;
            if count > 1 || text.is_empty() || ends_line {
                let (nonbreaking, plain) = if count > 1 { (count - 1, " ") } else { (1, "") };
                let nonbreaking = "\u{a0}".repeat(nonbreaking);
                text.push_str(&format!("<span style=\"mso-spacerun:yes\">{nonbreaking}{plain}</span>"));
            } else {
                text.push(' ');
            }
            rest = after;
        }
        text + rest
    });
    lines.collect::<Vec<_>>().join("<br>\r\n")
}

/// What the `textbox` of the control's shape in the legacy drawing holds.
pub(super) fn vml_text(control: &FormControl) -> String {
    let mut text = vml_caption(control);
    let font = match &control.look.font {
        Some(font) => {
            for (on, name) in [(font.strike, "s"), (font.underline, "u"), (font.italic, "i"), (font.bold, "b")] {
                if on {
                    text = format!("<{name}>{text}</{name}>");
                }
            }
            format!("face={} size=\"{}\" color=\"#{:06X}\"", quoted(&font.face), font.size / 5, font.colour)
        }
        // A control that states no font; `auto` is what tells it from one that states this font.
        None => "face=\"Calibri\" size=\"220\" color=\"auto\"".to_owned(),
    };
    format!("<div style=\"text-align:{}\"><font {font}>{text}</font></div>", div_side(control))
}

/// Write `controls` as the Forms controls of `sheet`, a worksheet part with none stored; it may hold ActiveX controls.
pub(super) fn write(
    package: &Package,
    workbook: &str,
    sheet: &str,
    controls: &[FormControl],
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    for (index, control) in controls.iter().enumerate() {
        check(sheet, control, None)?;
        if controls[..index].iter().any(|c| c.id == control.id) {
            return Err(refuse(sheet, "Two form controls share a shape id"));
        }
    }
    if controls.is_empty() {
        return Err(refuse(sheet, "Removing a sheet's form controls is not modelled"));
    }
    let original = super::sheets::read_sheet(package, sheet)?;
    let xml = parts::current_part(package, out, sheet, original.bytes())?;
    let mut reader = super::reader::Reader::new(&xml);
    let mut has_legacy = false;
    while let Some((event, _)) = reader.next()? {
        if let crate::xml::XmlEvent::Start(e) = event {
            has_legacy |= e.name.is(MAIN_NAMESPACE, "legacyDrawing");
        }
    }
    let firsts = first_buttons(controls);
    let mut blocks: Vec<u32> = controls.iter().map(|control| control.id / 1024).collect();
    blocks.sort_unstable();
    blocks.dedup();
    // The legacy drawing: the sheet's own (notes) gets the shapes appended, otherwise a new one is written.
    let existing = if has_legacy { super::controls_edit::relationship_target(package, sheet, "/vmlDrawing") } else { None };
    if has_legacy && existing.is_none() {
        return Err(refuse(sheet, "The sheet's legacy drawing is not a stored VML part"));
    }
    let legacy = if let Some((_, vml_name)) = &existing {
        let part = parts::current_part(package, out, vml_name, b"")?;
        let root = super::controls_edit::parse(vml_name, &part)?;
        let source = part.bytes();
        let mut additions = String::new();
        let shapetypes = super::controls_edit::all(&root, "shapetype");
        if !shapetypes.iter().any(|t| t.element.attribute("id") == Some("_x0000_t201")) {
            additions.push_str(SHAPETYPE);
        }
        let shapes = super::controls_edit::all(&root, "shape");
        for control in controls {
            let shape_id = format!("_x0000_s{}", control.id);
            if shapes.iter().any(|shape| shape.element.attribute("id") == Some(shape_id.as_str())) {
                return Err(refuse(vml_name, "A form control's shape id is already in the sheet's legacy drawing"));
            }
            additions.push_str(&vml_shape(control, firsts.contains(&control.id)));
        }
        let mut splice = super::text::Splice::new(source);
        super::controls_new::hold_blocks(&root, source, &blocks, &mut splice);
        splice.replace((root.end_tag.0, root.end_tag.0), additions.as_bytes());
        parts::put_part(package, out, vml_name, splice.finish());
        None
    } else {
        let vml_name = super::author::available_part_name(
            package,
            workbook,
            "drawings/vmlDrawing",
            "vml",
            &out.added.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
        );
        let mut vml = format!(
            "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout>",
            super::controls_new::block_list(&blocks),
        );
        vml.push_str(SHAPETYPE);
        for control in controls {
            vml.push_str(&vml_shape(control, firsts.contains(&control.id)));
        }
        vml.push_str("</xml>");
        parts::put_part(package, out, &vml_name, vml.into_bytes());
        parts::ensure_content_type(package, out, &vml_name, "application/vnd.openxmlformats-officedocument.vmlDrawing")?;
        Some(parts::ensure_relationship(package, out, sheet, VML_REL, &vml_name)?)
    };
    // One ctrlProp per control, and the sheet's `controls`.
    let mut units = String::new();
    for control in controls {
        units.push_str(&control_unit(package, workbook, sheet, control, firsts.contains(&control.id), out)?);
    }
    let xml = parts::current_part(package, out, sheet, original.bytes())?;
    let xml = match legacy {
        Some(legacy) => {
            let with_legacy = parts::worksheet_child(
                &xml,
                "legacyDrawing",
                format!("<legacyDrawing xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL_ATTR}\" r:id=\"{legacy}\"/>").as_bytes(),
                &["legacyDrawingHF", "drawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst"],
            )?;
            xml.with_bytes(with_legacy)
        }
        None => xml,
    };
    let with_controls = with_units(sheet, &xml, &units)?;
    parts::put_part(package, out, sheet, with_controls);
    Ok(())
}

/// The elements that follow a worksheet's `controls`.
const AFTER_CONTROLS: &[&str] = &["webPublishItems", "tableParts", "extLst"];

/// The worksheet part with the entries `units` after those that its `controls` has.
pub(super) fn with_units(sheet: &str, xml: &crate::XmlPart, units: &str) -> Result<Vec<u8>, SaveRefusal> {
    let root = super::controls_edit::parse(sheet, xml)?;
    // Excel puts the element in a block of alternatives.
    match super::controls_edit::all(&root, "controls").first() {
        Some(controls) if !controls.children.is_empty() => {
            let mut splice = super::text::Splice::new(xml.bytes());
            splice.replace((controls.end_tag.0, controls.end_tag.0), units.as_bytes());
            Ok(splice.finish())
        }
        _ => {
            let element = format!("<controls xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL_ATTR}\">{units}</controls>");
            parts::worksheet_child(xml, "controls", element.as_bytes(), AFTER_CONTROLS)
        }
    }
}

/// A control's ctrlProp part (with its content type and the sheet's relationship to it) and the `controls` entry that
/// refers to it.
pub(super) fn control_unit(
    package: &Package,
    workbook: &str,
    sheet: &str,
    control: &FormControl,
    first: bool,
    out: &mut Changes,
) -> Result<String, SaveRefusal> {
    let name = super::author::available_part_name(
        package,
        workbook,
        "ctrlProps/ctrlProp",
        "xml",
        &out.added.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
    );
    parts::put_part(package, out, &name, control_prop(control, first).into_bytes());
    parts::ensure_content_type(package, out, &name, "application/vnd.ms-excel.controlproperties+xml")?;
    let id = parts::ensure_relationship(package, out, sheet, CTRL_REL, &name)?;
    Ok(control_markup(control, &id))
}

pub(crate) fn control_markup(control: &FormControl, id: &str) -> String {
    let (cell_anchor, _) = anchor(control);
    let print = if control.prints { "" } else { " print=\"0\"" };
    let locked = if control.locked { "" } else { " locked=\"0\"" };
    let disabled = if control.disabled { " disabled=\"1\"" } else { "" };
    let description = control.description.as_ref().map(|text| format!(" altText={}", quoted(text))).unwrap_or_default();
    let macro_attribute = control.macro_name.as_ref().map(|m| format!(" macro={}", quoted(&file_macro(m)))).unwrap_or_default();
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:x14=\"{X14}\" Requires=\"x14\"><control xmlns:r=\"{REL_ATTR}\" shapeId=\"{sid}\" r:id=\"{id}\" name={n}><controlPr defaultSize=\"0\" autoPict=\"0\"{macro_attribute}{print}{locked}{disabled}{description}>{cell_anchor}</controlPr></control></mc:Choice></mc:AlternateContent>",
        sid = control.id,
        n = quoted(&control.name),
    )
}

pub(crate) const SHAPETYPE: &str = "<v:shapetype id=\"_x0000_t201\" coordsize=\"21600,21600\" o:spt=\"201\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path shadowok=\"f\" o:extrusionok=\"f\" strokeok=\"f\" fillok=\"f\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" shapetype=\"t\"/></v:shapetype>";
