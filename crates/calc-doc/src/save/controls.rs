//! New legacy form controls (dc-e7rzb): a sheet's scroll bars, spinners and buttons authored with
//! `SetControls`, written in the form Excel's files use: the worksheet's `controls` (a `control` with its
//! `controlPr` anchor, in the `x14` alternate content), one `ctrlProp` part per control (`formControlPr`), and the
//! legacy VML drawing (`legacyDrawing`) holding each control's shape. A sheet that already has a `controls` or a
//! `legacyDrawing` (stored controls, notes) is not edited here (dc-yddnw).

use super::{SaveRefusal, author::Changes, parts, text::attribute_value};
use crate::{load::MAIN_NAMESPACE, opc::Package};
use calc_doc_model::{ChartAnchor, FormControl};

const REL_ATTR: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const VML_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
const CTRL_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/ctrlProp";
const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

fn refuse(sheet: &str, detail: impl Into<String>) -> SaveRefusal {
    SaveRefusal::ChartNotModelled { part: sheet.into(), detail: detail.into(), owner: "dc-yddnw" }
}

fn quoted(value: &str) -> String {
    let mut out = Vec::new();
    attribute_value(value, &mut out);
    String::from_utf8(out).expect("attribute text is UTF-8")
}

fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn check(sheet: &str, control: &FormControl) -> Result<(), SaveRefusal> {
    if !matches!(control.kind.as_str(), "Scroll" | "Spin" | "Button") {
        return Err(refuse(sheet, format!("Authoring a {} form control is not modelled", control.kind)));
    }
    if !(1025..=u32::MAX - 1).contains(&control.id) {
        return Err(refuse(sheet, "A form control's shape id starts at 1025"));
    }
    if control.checked.is_some() || control.range.is_some() || control.selected.is_some() || control.drop_lines.is_some() {
        return Err(refuse(sheet, "A scroll bar, spinner or button has no checked state, input range or selection"));
    }
    if !matches!(control.anchor, ChartAnchor::TwoCell { .. }) {
        return Err(refuse(sheet, "A form control is anchored between two cells"));
    }
    for text in [Some(&control.name), control.caption.as_ref(), control.link.as_ref(), control.macro_name.as_ref()].into_iter().flatten() {
        if !super::shapes::valid_text(text) {
            return Err(refuse(sheet, "A form control's text holds a character a file cannot"));
        }
    }
    Ok(())
}

fn anchor(control: &FormControl) -> (String, String) {
    let ChartAnchor::TwoCell { from, to } = &control.anchor else { unreachable!("checked") };
    let point = |p: &calc_doc_model::DrawingPoint| {
        format!("<col>{}</col><colOff>{}</colOff><row>{}</row><rowOff>{}</rowOff>", p.column, p.column_offset, p.row, p.row_offset)
    };
    let sheet = format!("<anchor moveWithCells=\"1\"><from>{}</from><to>{}</to></anchor>", point(from), point(to));
    // VML's x:Anchor: left column, offset, top row, offset, right column, offset, bottom row, offset (in pixels).
    let pixels = |emu: i64| emu / 9525;
    let vml = format!(
        "{}, {}, {}, {}, {}, {}, {}, {}",
        from.column,
        pixels(from.column_offset),
        from.row,
        pixels(from.row_offset),
        to.column,
        pixels(to.column_offset),
        to.row,
        pixels(to.row_offset)
    );
    (sheet, vml)
}

fn control_prop(control: &FormControl) -> String {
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
    if control.flat {
        out.push_str(" noThreeD=\"1\"");
    }
    if control.horizontal {
        out.push_str(" horiz=\"1\"");
    }
    if let Some(link) = &control.link {
        out.push_str(&format!(" fmlaLink={}", quoted(link)));
    }
    out.push_str("/>");
    out
}

fn vml_shape(control: &FormControl) -> String {
    let (_, vml_anchor) = anchor(control);
    let mut data = String::from("<x:MoveWithCells/><x:SizeWithCells/>");
    data.push_str(&format!("<x:Anchor>{vml_anchor}</x:Anchor><x:Locked>False</x:Locked>"));
    if let Some(macro_name) = &control.macro_name {
        data.push_str(&format!("<x:FmlaMacro>{}</x:FmlaMacro>", escape(macro_name)));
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
    if control.horizontal {
        data.push_str("<x:Horiz/>");
    }
    if control.flat {
        data.push_str("<x:NoThreeD/>");
    }
    let text = match (&control.kind[..], &control.caption) {
        ("Button", Some(caption)) => format!(
            "<v:textbox style=\"mso-direction-alt:auto\" o:singleclick=\"f\"><div style=\"text-align:center\"><font face=\"Calibri\" size=\"220\" color=\"auto\">{}</font></div></v:textbox>",
            escape(caption)
        ),
        _ => String::new(),
    };
    let (fill, stroke) = if control.kind == "Button" { ("", "") } else { (" filled=\"f\" fillcolor=\"window [65]\"", " stroked=\"f\" strokecolor=\"windowText [64]\"") };
    format!(
        "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t201\" style=\"position:absolute;margin-left:0;margin-top:0;width:15pt;height:60pt;z-index:1;mso-wrap-style:tight\" o:insetmode=\"auto\"{fill}{stroke} o:preferrelative=\"t\"><v:path o:connecttype=\"none\"/>{text}<o:lock v:ext=\"edit\" rotation=\"t\"/><x:ClientData ObjectType=\"{kind}\">{data}</x:ClientData></v:shape>",
        id = control.id,
        kind = control.kind,
    )
}

/// Write `controls` as the controls of `sheet` (a worksheet part with none stored).
pub(super) fn write(
    package: &Package,
    workbook: &str,
    sheet: &str,
    controls: &[FormControl],
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    for (index, control) in controls.iter().enumerate() {
        check(sheet, control)?;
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
    while let Some((event, _)) = reader.next()? {
        if let crate::xml::XmlEvent::Start(e) = event
            && (e.name.is(MAIN_NAMESPACE, "controls") || e.name.is(MAIN_NAMESPACE, "legacyDrawing"))
        {
            return Err(refuse(sheet, "A sheet with stored controls, notes or a legacy drawing is not edited here"));
        }
    }
    // The legacy drawing.
    let vml_name = super::author::available_part_name(
        package,
        workbook,
        "drawings/vmlDrawing",
        "vml",
        &out.added.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
    );
    let mut vml = String::from(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">\
<o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/></o:shapelayout>\
<v:shapetype id=\"_x0000_t201\" coordsize=\"21600,21600\" o:spt=\"201\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path shadowok=\"f\" o:extrusionok=\"f\" strokeok=\"f\" fillok=\"f\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" shapetype=\"t\"/></v:shapetype>",
    );
    for control in controls {
        vml.push_str(&vml_shape(control));
    }
    vml.push_str("</xml>");
    parts::put_part(package, out, &vml_name, vml.into_bytes());
    parts::ensure_content_type(package, out, &vml_name, "application/vnd.openxmlformats-officedocument.vmlDrawing")?;
    let legacy = parts::ensure_relationship(package, out, sheet, VML_REL, &vml_name)?;
    // One ctrlProp per control, and the sheet's `controls`.
    let mut body = String::from("<controls>");
    for control in controls {
        let name = super::author::available_part_name(
            package,
            workbook,
            "ctrlProps/ctrlProp",
            "xml",
            &out.added.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
        );
        parts::put_part(package, out, &name, control_prop(control).into_bytes());
        parts::ensure_content_type(package, out, &name, "application/vnd.ms-excel.controlproperties+xml")?;
        let id = parts::ensure_relationship(package, out, sheet, CTRL_REL, &name)?;
        let (cell_anchor, _) = anchor(control);
        let print = if control.prints { "" } else { " print=\"0\"" };
        let macro_attribute = control.macro_name.as_ref().map(|m| format!(" macro={}", quoted(m))).unwrap_or_default();
        body.push_str(&format!(
            "<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:x14=\"{X14}\" Requires=\"x14\"><control shapeId=\"{sid}\" r:id=\"{id}\" name={n}><controlPr defaultSize=\"0\" autoPict=\"0\"{macro_attribute}{print}>{cell_anchor}</controlPr></control></mc:Choice></mc:AlternateContent>",
            sid = control.id,
            n = quoted(&control.name),
        ));
    }
    body.push_str("</controls>");
    let xml = parts::current_part(package, out, sheet, original.bytes())?;
    let with_legacy = parts::worksheet_child(
        &xml,
        "legacyDrawing",
        format!("<legacyDrawing xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL_ATTR}\" r:id=\"{legacy}\"/>").as_bytes(),
        &["legacyDrawingHF", "drawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst"],
    )?;
    let xml = xml.with_bytes(with_legacy);
    let with_controls = parts::worksheet_child(
        &xml,
        "controls",
        format!("<controls xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL_ATTR}\">{}", &body["<controls>".len()..]).as_bytes(),
        &["webPublishItems", "tableParts", "extLst"],
    )?;
    parts::put_part(package, out, sheet, with_controls);
    Ok(())
}
