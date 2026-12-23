//! The painters on small lists written by hand.

use calc_grid_draw::{DrawingList, Item, Rect, pdf, picture};
use calc_skin::GradientShape;

fn list(items: Vec<Item>) -> DrawingList {
    DrawingList { width: 20., height: 10., dpi: 72., faces: Vec::new(), items }
}

fn pixel(list: &DrawingList, x: u32, y: u32) -> [u8; 3] {
    let pixel = picture::draw(list).unwrap().pixel(x, y).unwrap();
    [pixel.red(), pixel.green(), pixel.blue()]
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_picture_has_the_pixels_of_the_list() {
    let rect = Rect { x: 0., y: 2., w: 20., h: 1. };
    let dashes = list(vec![Item::Dashes { rect, down: false, dashes: vec![3., 2.], phase: 1., color: [0; 3] }]);
    let row: String = (0..12).map(|x| if pixel(&dashes, x, 2) == [0; 3] { '#' } else { '.' }).collect();
    assert_eq!(row, "##..###..###");
    assert_eq!(pixel(&dashes, 0, 3), [255; 3]);

    let rect = Rect { x: 4., y: 0., w: 8., h: 8. };
    let dots = list(vec![Item::Dots { rect, tile: &["#.", ".."], dot: 2., origin: (0., 0.), ink: [255, 0, 0], paper: Some([0, 0, 255]) }]);
    assert_eq!([3, 4, 5, 6, 8].map(|x| pixel(&dots, x, 1)), [[255; 3], [255, 0, 0], [255, 0, 0], [0, 0, 255], [255, 0, 0]]);
    assert_eq!(pixel(&dots, 4, 2), [0, 0, 255]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_blend_runs_from_its_first_colour_to_its_last() {
    let rect = Rect { x: 0., y: 0., w: 20., h: 10. };
    let blend = |shape| list(vec![Item::Blend { rect, shape, stops: vec![(0., [0; 3]), (1., [255; 3])] }]);
    let across = blend(GradientShape::Linear { degrees: 0. });
    assert!(pixel(&across, 0, 5)[0] < 12 && pixel(&across, 19, 5)[0] > 243);
    let out = blend(GradientShape::Path { left: 0.5, top: 0.5 });
    assert!(pixel(&out, 10, 5)[0] < 24 && pixel(&out, 0, 0)[0] > 225);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_pdf_stops_at_a_page_that_cannot_be_printed() {
    let fill = Item::Fill { rect: Rect { x: 1., y: 1., w: 5., h: 5. }, color: [1, 2, 3] };
    let written = pdf::write("Book1", [Ok(list(vec![fill.clone()])), Ok(list(vec![fill]))]).unwrap();
    assert!(written.starts_with(b"%PDF-"));
    assert_eq!(pdf::write("Book1", [Err("The object Chart 1 cannot be read.".to_owned())]).unwrap_err(), "The object Chart 1 cannot be read.");
}
