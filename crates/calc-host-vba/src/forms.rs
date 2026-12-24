//! The design of a workbook's UserForm: what CalcForms reads from the designer's storage, and the
//! caption and the place that stand beside it in the module's `VBFrame` stream (MS-OVBA 2.3.5).

use calc_vba::calcforms::FormDesign;
use std::io::{Cursor, Read};

/// The saved form `module` of the VBA project `project`.
pub fn design_of(project: &[u8], module: &str, code_page: u16) -> FormDesign {
    let mut design = FormDesign::read(project, module);
    if let Some(frame) = frame_text(project, module, code_page) {
        if let Some(position) = start_up_position(&frame) {
            design.start_up_position = position;
        }
        if let Some(caption) = frame_caption(&frame) {
            design.caption = caption;
        }
    }
    design
}

fn frame_text(project: &[u8], module: &str, code_page: u16) -> Option<String> {
    let mut bytes = Vec::new();
    let mut compound = cfb::CompoundFile::open(Cursor::new(project)).ok()?;
    compound.open_stream(format!("/{module}/\u{3}VBFrame")).ok()?.read_to_end(&mut bytes).ok()?;
    calcvba_ovba::directory::decode(&bytes, code_page).ok()
}

/// The value of the property `name` in the text of a form's VBFrame stream.
fn frame_property<'a>(frame: &'a str, name: &str) -> Option<&'a str> {
    let (_, value) = frame
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(property, _)| property.trim().eq_ignore_ascii_case(name))?;
    Some(value.trim())
}

/// `StartUpPosition =   1  'CenterOwner`. Excel leaves the line out for 0 (cvmem1 windows/place-0.frm).
fn start_up_position(frame: &str) -> Option<i16> {
    let Some(value) = frame_property(frame, "StartUpPosition") else {
        return Some(0);
    };
    value.split('\'').next()?.trim().parse().ok().filter(|value| (0..=3).contains(value))
}

/// `Caption =   "Say ""yes"""`: the title Excel gives the window. The designer's own stream mostly has none.
fn frame_caption(frame: &str) -> Option<String> {
    let value = frame_property(frame, "Caption")?.strip_prefix('"')?.strip_suffix('"')?;
    Some(value.replace("\"\"", "\""))
}

#[cfg(test)]
#[path = "../tests/support/form_stream.rs"]
mod form_stream;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_saved_form_has_the_caption_and_the_place_of_its_frame_and_the_names_of_its_controls() {
        use std::io::Write;
        let controls = form_stream::form_stream(&[("Calendar1", true)], form_stream::Font::StdFont);
        let frame = b"VERSION 5.00\r\nBegin {C62A69F0-16DC-11CE-9E98-00AA00574A4F} OrderForm \r\n   \
              Caption         =   \"The \"\"new\"\" order \x96 1\"\r\n   StartUpPosition =   2  'CenterScreen\r\nEnd\r\n";
        let mut compound = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        for (form, stream) in [("OrderForm", &controls[..]), ("Damaged", &controls[..controls.len() - 1])] {
            compound.create_storage(format!("/{form}")).unwrap();
            compound.create_stream(format!("/{form}/f")).unwrap().write_all(stream).unwrap();
            compound.create_stream(format!("/{form}/\u{3}VBFrame")).unwrap().write_all(frame).unwrap();
        }
        let project = compound.into_inner().into_inner();
        for (form, names) in [("OrderForm", &["Calendar1"][..]), ("Damaged", &[])] {
            let design = design_of(&project, form, 1252);
            assert_eq!((&*design.caption, design.start_up_position), ("The \"new\" order – 1", 2), "{form}");
            assert_eq!(design.members().collect::<Vec<_>>(), names, "{form}");
        }
        // A new form's own place and size, where the project has no storage for it.
        assert_eq!(design_of(&project, "Other", 1252), FormDesign::default());
    }
}
